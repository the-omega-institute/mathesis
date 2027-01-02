//! Private exchange between the leased submission worker and the venue's
//! operator. The bridge can neither enqueue a prompt nor settle a review.
use super::App;
use crate::{
    CoreError, CoreResult,
    ids::SubmissionId,
    model::{AgentStep, Caller, RefereeFile, Role, StepState, Submission, SubmissionStatus},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OnpremTicket {
    pub submission: SubmissionId,
    pub key: String,
    pub input: String,
    pub model: String,
    pub deadline: i64,
    pub job: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnpremExchange {
    pub ticket: OnpremTicket,
    pub uid: String,
    /// Missing for a claim. A claimed job cannot claim the prompt twice.
    pub answer: Option<String>,
    #[serde(default)]
    pub interrupted: bool,
}

fn pending(s: &AgentStep) -> Option<i64> {
    let p = &s.progress;
    if !s.cma_attempts.is_empty()
        || p["carrier"] != "onprem-v1"
        || !p["prompt"].is_string()
        || p["receipt"].is_string()
        || p["interrupted"] == true
        || p["answer"].is_string()
        || p["failure"].is_string()
    {
        return None;
    }
    p["deadline"].as_i64()
}

impl RefereeFile {
    pub fn onprem_until(&self) -> i64 {
        self.agent_steps
            .values()
            .filter_map(pending)
            .max()
            .unwrap_or_default()
    }

    fn ticket(&self, paper: &Submission, key: &str, now: i64) -> Option<OnpremTicket> {
        let s = self.agent_steps.get(key)?;
        let deadline = pending(s)?;
        let version = paper.current_version()?;
        if deadline <= now
            || paper.id != self.id
            || version.number != s.version
            || paper.claims_revision != s.claims_revision
            || matches!(
                paper.status,
                SubmissionStatus::Draft | SubmissionStatus::Withdrawn
            )
        {
            return None;
        }
        let p = &s.progress;
        let step = p["step"].as_str()?;
        let active = if let Some(g) = step.strip_prefix("explanation:") {
            matches!(paper.status, SubmissionStatus::Accepted { .. })
                && g.parse::<u32>().ok() == Some(version.explanation_generation)
                && !version.plain_language.as_ref().is_some_and(|e| {
                    e.claims_revision == s.claims_revision
                        && e.source_sha256 == version.archive.sha256
                })
        } else if let Some(target) = step.strip_prefix("target:") {
            let (claim, tail) = target.rsplit_once(":a")?;
            let previous = paper
                .lean_statements
                .iter()
                .filter(|a| a.claim.as_str() == claim)
                .count();
            let suffix = tail.strip_prefix(&format!("{previous}:pass"))?;
            matches!(suffix, "0" | "1" | "0:faithfulness" | "1:faithfulness")
                && matches!(paper.status, SubmissionStatus::Accepted { .. })
                && paper.claims.iter().any(|c| {
                    c.id.as_str() == claim
                        && (paper.approved_statement(&c.id)
                            || c.kind.is_open()
                                && paper.analysis_visibility == crate::model::Visibility::Public)
                })
        } else if step.starts_with("problem:") {
            matches!(paper.status, SubmissionStatus::Accepted { .. })
                && paper.analysis_visibility == crate::model::Visibility::Public
        } else {
            let r = self.current()?;
            if r.version != s.version
                || r.claims_revision != s.claims_revision
                || (!r.source_sha256.is_empty() && r.source_sha256 != version.archive.sha256)
            {
                return None;
            }
            let stage = step.strip_prefix(&format!("r{}:", r.number))?;
            macro_rules! running {
                ($s:expr) => {
                    matches!($s.state, StepState::Running { .. })
                        && $s
                            .engine
                            .as_deref()
                            .is_some_and(|v| v == "onprem-codex" || v == "onprem-codex+lean")
                        && $s.model.as_deref() == p["model"].as_str()
                };
            }
            match stage {
                "referee" => running!(r.referee),
                "audit" | "knowledge-followup:audit" => running!(r.audit),
                "advice" => running!(r.advice),
                "letter" => running!(r.letter),
                "formal" => running!(r.formal),
                _ => false,
            }
        };
        active.then_some(OnpremTicket {
            submission: self.id.clone(),
            key: key.into(),
            input: p["input"].as_str()?.into(),
            model: p["model"].as_str()?.into(),
            deadline,
            job: p["job"].as_str().map(str::to_owned),
        })
    }
}

impl App {
    pub fn enable_onprem(&mut self) {
        self.onprem = true
    }
    fn onprem_admin(&self, caller: &Caller) -> CoreResult<()> {
        caller.require(Role::Admin)?;
        if !self.onprem {
            return Err(CoreError::conflict("on-prem review disabled"));
        }
        Ok(())
    }
    pub async fn onprem_reviews(&self, caller: &Caller) -> CoreResult<Vec<OnpremTicket>> {
        self.onprem_admin(caller)?;
        let now = self.ports.clock.now().timestamp();
        let mut out = vec![];
        for id in self.ports.referees.onprem_candidates(now).await? {
            let Some(paper) = self.ports.submissions.get(&id).await? else {
                continue;
            };
            let (file, _) = self.referee_file(&id).await?;
            out.extend(
                file.agent_steps
                    .keys()
                    .filter_map(|k| file.ticket(&paper, k, now)),
            );
        }
        out.sort_by_key(|t| t.deadline);
        Ok(out)
    }

    /// The Job UID is bound before releasing any manuscript. A lost claim
    /// reply is ambiguous and never authorizes a second execution.
    pub async fn onprem_exchange(
        &self,
        caller: &Caller,
        request: OnpremExchange,
    ) -> CoreResult<Value> {
        self.onprem_admin(caller)?;
        let OnpremExchange {
            ticket,
            uid,
            answer,
            interrupted,
        } = request;
        if uuid::Uuid::parse_str(&uid).is_err()
            || (interrupted && answer.is_some())
            || answer
                .as_ref()
                .is_some_and(|v| v.trim().is_empty() || v.len() > 2_000_000)
        {
            return Err(CoreError::invalid("invalid execution receipt"));
        }
        let id = &ticket.submission;
        let (mut file, stored) = self.referee_file(id).await?;
        let paper = self.load(id).await?;
        if file
            .ticket(&paper, &ticket.key, self.ports.clock.now().timestamp())
            .as_ref()
            != Some(&ticket)
        {
            return Err(CoreError::conflict("review ticket expired or superseded"));
        }
        let state = &mut file.agent_steps.get_mut(&ticket.key).unwrap().progress;
        let response = match (&ticket.job, answer, interrupted) {
            (None, None, false) => {
                state["job"] = json!(uid);
                json!({"prompt":state["prompt"]})
            }
            (Some(job), Some(text), false) if job == &uid => {
                state["prompt"] = Value::Null;
                state["receipt"] = json!(text);
                if state.to_string().len() > 4_100_000 {
                    return Err(CoreError::invalid("receipt too large"));
                }
                json!({"received":true})
            }
            (Some(job), None, true) if job == &uid => {
                state["prompt"] = Value::Null;
                state["interrupted"] = json!(true);
                json!({"received":true})
            }
            _ => {
                return Err(CoreError::conflict(
                    "job already admitted or identity changed",
                ));
            }
        };
        self.store_referee_file(&mut file, stored).await?;
        Ok(response)
    }
}
