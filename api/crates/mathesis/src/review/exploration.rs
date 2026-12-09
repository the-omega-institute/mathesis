use super::{
    LeasedJob,
    worker::{Failure, Worker, model_failure},
};
use async_trait::async_trait;
use mathesis_core::{
    app::{App, exploration_authorized},
    model::*,
    ports::JobLease,
};
use mathesis_review::{
    ReviewError, ReviewResult,
    cma::{Client, RunStore},
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

struct ExplorationStore {
    app: Arc<App>,
    jobs: Arc<dyn JobLease>,
    job: LeasedJob,
    caller: Caller,
    run: String,
    round: usize,
    key: String,
    loaded: tokio::sync::Mutex<Value>,
}
impl ExplorationStore {
    async fn read(&self) -> ReviewResult<(ResearchProject, ExplorationRun)> {
        if !self
            .jobs
            .renew(&self.job)
            .await
            .map_err(|_| ReviewError::PersistenceFence)?
        {
            return Err(ReviewError::PersistenceFence);
        }
        self.app
            .exploration_execution(&self.caller, &self.run)
            .await
            .map_err(|_| ReviewError::PersistenceFence)
    }
}
#[async_trait]
impl RunStore for ExplorationStore {
    fn key(&self) -> &str {
        &self.key
    }
    fn retain_pending(&self) -> bool {
        true
    }
    async fn active(&self) -> ReviewResult<bool> {
        let (p, r) = self.read().await?;
        Ok(exploration_authorized(&p, &r, chrono::Utc::now()) && r.rounds.len() == self.round)
    }
    async fn load(&self) -> ReviewResult<Option<Value>> {
        let (_, r) = self.read().await?;
        if r.rounds.len() != self.round {
            return Err(ReviewError::PersistenceFence);
        }
        *self.loaded.lock().await = r.progress.clone();
        Ok((!r.progress.is_null()).then_some(r.progress))
    }
    async fn save(&self, progress: Value) -> ReviewResult<()> {
        self.read().await?;
        let mut previous = self.loaded.lock().await;
        self.app
            .save_exploration_progress(
                &self.caller,
                &self.run,
                self.round,
                &previous,
                progress.clone(),
            )
            .await
            .map_err(|_| ReviewError::PersistenceFence)?;
        *previous = progress;
        Ok(())
    }
}

impl Worker {
    pub(super) async fn exploration_job(&self, job: &LeasedJob) -> Result<bool, Failure> {
        let id = job
            .submission
            .as_str()
            .strip_prefix("exploration:")
            .ok_or_else(|| Failure::Permanent("invalid exploration job identity".into()))?;
        let (project, mut run) = self.app.exploration_execution(&self.reviewer, id).await?;
        let store = ExplorationStore {
            app: self.app.clone(),
            jobs: self.jobs.clone(),
            job: job.clone(),
            caller: self.reviewer.clone(),
            run: id.into(),
            round: run.rounds.len(),
            key: format!(
                "mathesis:exploration:{id}:{}:{}",
                run.input_digest,
                run.rounds.len()
            ),
            loaded: tokio::sync::Mutex::new(Value::Null),
        };
        if run
            .provider_binding
            .as_ref()
            .is_some_and(|b| b["workspace_contract"] == 1)
        {
            self.ensure_lease(job).await?;
            self.app.pause_exploration(&self.reviewer,id,"Workspace files are saved privately. Execution is waiting for a project-isolated CMA environment, renewable scoped authority and verified capture/restore capability. The shared operator report workspace is not admitted for private files.").await?;
            return Ok(false);
        }
        let authorized = exploration_authorized(&project, &run, chrono::Utc::now());
        if !authorized && run.progress.is_null() {
            if run.state == ExplorationState::Queued || run.state == ExplorationState::Running {
                self.app.pause_exploration(&self.reviewer,id,"The authorized time has ended or execution was revoked. Start a new bounded run to continue.").await?;
            }
            return Ok(false);
        }
        let Some(configured) = self.advisor.as_ref().and_then(|a| a.managed_client()) else {
            self.app.pause_exploration(&self.reviewer,id,"Research execution is unavailable. Saved inputs are retained; resume when the service is configured.").await?;
            return if run.progress.is_null() {
                Ok(false)
            } else {
                Err(Failure::Transient(
                    "exploration cleanup awaits its configured carrier".into(),
                ))
            };
        };
        if run.provider_binding.is_none() {
            self.app.bind_exploration_provider(&self.reviewer,id,json!({"workspace":configured.workspace,"profile":configured.profile,"payer":"operator","authorization":"bounded_exploration"})).await?;
            run = self.app.exploration_execution(&self.reviewer, id).await?.1;
        }
        let binding = run
            .provider_binding
            .as_ref()
            .ok_or_else(|| Failure::Permanent("missing exploration carrier pin".into()))?;
        let client = Client {
            transport: configured.transport.clone(),
            workspace: binding["workspace"]
                .as_str()
                .ok_or_else(|| Failure::Permanent("invalid exploration carrier pin".into()))?
                .into(),
            profile: binding.get("profile").filter(|v| !v.is_null()).cloned(),
            poll: configured.poll,
        };
        if !authorized {
            client.cancel(&store).await.map_err(model_failure)?;
            let progress = self
                .app
                .exploration_execution(&self.reviewer, id)
                .await?
                .1
                .progress;
            if !progress.is_null() && progress["deleted"] != true {
                return Err(Failure::Transient("exploration cleanup is pending".into()));
            }
            self.app.pause_exploration(&self.reviewer,id,"The authorized time has ended or execution was revoked. Saved results are retained.").await?;
            return Ok(false);
        }
        if run.evidence.is_none() {
            let query: String = run.input.seed.chars().take(500).collect();
            let literature=self.literature.search(&query).await.unwrap_or_else(|_|json!({"status":"unavailable","provider":"Crossref","query":query,"sources":[],"limits":["Bibliographic retrieval did not complete; no full text was opened."]}));
            self.ensure_lease(job).await?;
            let formalization = if let Some(source) = &self.knowledge {
                match source.pin().await {
                    Ok(pin) => match source
                        .query(
                            &pin.revision,
                            &query,
                            crate::knowledge::SourceRanking::IdentifierPaths,
                        )
                        .await
                    {
                        Ok(mut result) => {
                            let raw = serde_json::to_vec(&result).map_err(|_| {
                                Failure::Permanent("invalid formalization response".into())
                            })?;
                            use sha2::{Digest, Sha256};
                            let response_sha256 = format!("{:x}", Sha256::digest(&raw));
                            if result.hits.len() > 6 {
                                result.hits.truncate(6);
                                result.result_truncated = true;
                            }
                            for hit in &mut result.hits {
                                if hit.source_excerpt.len() > 8000 {
                                    hit.source_excerpt =
                                        hit.source_excerpt.chars().take(2000).collect();
                                    hit.excerpt_truncated = true;
                                }
                                if hit.declarations.len() > 6 {
                                    hit.declarations.truncate(6);
                                    hit.declarations_truncated = true;
                                }
                            }
                            json!({"status":"retrieved","query":query,"publication":pin.publication,"index_revision":pin.revision,"response_sha256":response_sha256,"result":result,"scope":"admitted source index; candidates are not semantic equivalence or proof receipts"})
                        }
                        Err(_) => {
                            json!({"status":"unavailable","query":query,"limits":["The formalization source query did not complete."]})
                        }
                    },
                    Err(_) => {
                        json!({"status":"unavailable","query":query,"limits":["No admitted formalization index is currently available."]})
                    }
                }
            } else {
                json!({"status":"unavailable","query":query,"limits":["No admitted formalization index is configured."]})
            };
            self.ensure_lease(job).await?;
            self.app
                .save_exploration_evidence(
                    &self.reviewer,
                    id,
                    ExplorationEvidence {
                        query,
                        observed_at: chrono::Utc::now(),
                        literature,
                        formalization,
                    },
                )
                .await?;
            run = self.app.exploration_execution(&self.reviewer, id).await?.1;
        }
        if run.progress.is_null() {
            client.preflight().await.map_err(model_failure)?;
        }
        let evidence = serde_json::to_value(&run.evidence)
            .map_err(|_| Failure::Permanent("invalid exploration evidence".into()))?;
        let input = serde_json::to_value(&run.input)
            .map_err(|_| Failure::Permanent("invalid exploration snapshot".into()))?;
        let previous = serde_json::to_value(&run.rounds)
            .map_err(|_| Failure::Permanent("invalid exploration history".into()))?;
        let prompt = mathesis_review::exploration::prompt(
            &input,
            &evidence,
            &previous,
            run.rounds.len() + 1,
        );
        let remaining = (run.deadline - chrono::Utc::now()).num_seconds().max(1) as u64;
        let answer = client
            .answer(&store, prompt, Duration::from_secs(remaining.min(3600)))
            .await
            .map_err(model_failure)?;
        self.ensure_lease(job).await?;
        if answer.len() > 100_000 {
            self.app.pause_exploration(&self.reviewer,id,"The research response exceeded its limit. Start a new run with a narrower goal.").await?;
            return Ok(false);
        }
        let round = match mathesis_review::referee_prompts::parse_answer::<ExplorationRound>(
            &answer,
        ) {
            Ok(round) => round,
            Err(_) => {
                self.app.pause_exploration(&self.reviewer,id,"The research response could not be read. Saved searches are retained; start a new run to continue.").await?;
                return Ok(false);
            }
        };
        let more = self
            .app
            .finish_exploration_round(&self.reviewer, id, run.rounds.len(), round)
            .await?;
        if more {
            self.jobs.defer(job, Duration::from_secs(1)).await?;
        }
        Ok(more)
    }
}
