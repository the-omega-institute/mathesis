//! One editorially selected, delegated first edition per canonical Lean4Human problem.
use super::{App, CollectionReceipt, Upload};
use crate::{CoreError, CoreResult, ids::PersonId, model::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub const TEMPLATE: &str = "1aee298674a84b818c1fc1a496e623d6978b470098c3b33f3b57edd9e9c3aaef";
mod catalog;
pub use catalog::{Authorship, CatalogNote, Staging, WritingCredit, staging_problem_url};
pub(super) const CATALOG: &str = "catalog:lean4human-notes";

#[async_trait::async_trait]
pub trait ResolutionSource: Send + Sync {
    async fn problem(&self, id: &str) -> CoreResult<Value>;

    /// Only the Catalog receiver can request this fixed pair of public records.
    async fn staging_edition(&self) -> CoreResult<(Value, Value)> {
        Err(CoreError::Unavailable("staging edition unavailable".into()))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Resolution {
    pub problem: String,
    pub form: String,
    pub target_sha256: String,
    pub proof_sha: String,
    pub merge_sha: String,
    pub verdict: String,
    pub solver: String,
    pub pull_request: u32,
    pub run_id: String,
    pub run_attempt: u32,
    pub proof_path: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub github_id: String,
    pub resolution_sha256: String,
    pub receipt: String,
}
/// An authenticated publisher attests the evidence it checked. Public reports alone never grant rights.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub resolution: Resolution,
    pub closed: bool,
    pub formally_verified: bool,
    pub closure_receipt: String,
    pub approvals: Vec<Approval>,
    pub authors: Vec<Author>,
    pub publication_consent: String,
    /// Private reference to independent permission to permanently archive this work's first edition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zenodo_consent: Option<String>,
    pub writers: Vec<PersonId>,
    pub authorize_publication: bool,
    pub catalog_identity: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    #[serde(rename = "_id")]
    pub key: String,
    pub revision: u32,
    pub owner: PersonId,
    pub grant: Grant,
    pub active: bool,
    pub writer: Option<PersonId>,
    pub until: i64,
    pub package: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manuscript {
    pub revision: u32,
    pub title: String,
    #[serde(rename = "abstract")]
    pub abstract_text: String,
    pub authors: Vec<Author>,
    pub resolution_sha256: String,
    pub template_sha256: String,
    pub pdf_sha256: String,
    pub source_sha256: String,
    pub checked_proof: bool,
    pub checked_render: bool,
}
fn numeric(s: &str) -> bool {
    s.parse::<u64>().is_ok_and(|n| n > 0 && n.to_string() == s)
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn key(id: &str) -> CoreResult<String> {
    if !id.starts_with("L4H-")
        || id.len() <= 4
        || id.len() > 100
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return Err(CoreError::invalid(
            "expected a canonical Lean4Human problem ID",
        ));
    }
    Ok(format!("lean4human-{:x}", Sha256::digest(id.as_bytes())))
}
impl Resolution {
    pub fn read(problem: &str, detail: &Value) -> CoreResult<Self> {
        Self::read_from(
            problem,
            detail,
            &format!("https://github.com/lean4human/{problem}"),
        )
    }
    fn read_from(problem: &str, detail: &Value, repo: &str) -> CoreResult<Self> {
        let value = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let a = &detail["acceptedSolution"];
        let i = &detail["inscription"];
        let forms = detail["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|tag| tag["category"] == "form")
            .collect::<Vec<_>>();
        if detail["problemId"] != problem
            || forms.len() != 1
            || detail["repository"]["url"] != repo
            || i["verdict"] != detail["status"]
            || i["author"]["githubId"] != a["githubId"]
            || i["pullRequestNumber"] != a["pullRequestNumber"]
            || value(&i["verifiedAt"]).is_empty()
            || i["commitUrl"] != format!("{repo}/commit/{}", value(&i["proofSha"]))
        {
            return Err(CoreError::conflict(
                "missing or inconsistent accepted solution and verification receipt",
            ));
        }
        let r = Self {
            problem: problem.into(),
            form: value(&forms[0]["key"]),
            target_sha256: value(&detail["target"]["digest"]),
            proof_sha: value(&i["proofSha"]),
            merge_sha: value(&a["mergeSha"]),
            verdict: value(&i["verdict"]),
            solver: value(&a["githubId"]),
            pull_request: value(&a["pullRequestNumber"]).parse().unwrap_or_default(),
            run_id: value(&i["runId"]),
            run_attempt: serde_json::from_value(i["runAttempt"].clone()).unwrap_or_default(),
            proof_path: value(&detail["target"]["proofPath"]),
        };
        r.validate()?;
        Ok(r)
    }
    pub fn digest(&self) -> String {
        canonical_research_digest(&json!(self))
    }
    fn url(&self) -> String {
        format!(
            "https://github.com/lean4human/{}/blob/{}/{}",
            self.problem, self.proof_sha, self.proof_path
        )
    }
    fn validate(&self) -> CoreResult<()> {
        key(&self.problem)?;
        if !matches!(self.form.as_str(), "conjecture" | "open-question")
            || !matches!(self.verdict.as_str(), "proved" | "disproved")
            || !hex(&self.target_sha256, 64)
            || !hex(&self.proof_sha, 40)
            || !hex(&self.merge_sha, 40)
            || !numeric(&self.solver)
            || !numeric(&self.run_id)
            || self.run_attempt == 0
            || self.pull_request == 0
            || !self.proof_path.ends_with(".lean")
            || self.proof_path.split('/').any(|p| {
                matches!(p, "" | "." | "..")
                    || !p
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            })
        {
            return Err(CoreError::invalid(
                "incomplete resolution or ineligible original form",
            ));
        }
        Ok(())
    }
}
impl Grant {
    pub fn validate(&self) -> CoreResult<()> {
        let r = &self.resolution;
        r.validate()?;
        crate::model::validate_authors(&self.authors)?;
        let hash = r.digest();
        let mut persons = BTreeSet::from([&r.solver]);
        let mut receipts = BTreeSet::new();
        if !self.closed
            || !self.formally_verified
            || self.closure_receipt.trim().is_empty()
            || self.approvals.len() != 3
            || self.approvals.iter().any(|a| {
                !numeric(&a.github_id)
                    || !persons.insert(&a.github_id)
                    || a.resolution_sha256 != hash
                    || a.receipt.trim().is_empty()
                    || !receipts.insert(a.receipt.trim())
            })
        {
            return Err(CoreError::invalid(
                "require final closure and three independent approvals of this formal resolution",
            ));
        }
        if !self.authorize_publication
            || self.publication_consent.trim().is_empty()
            || self
                .zenodo_consent
                .as_ref()
                .is_some_and(|s| s.trim().is_empty() || s.trim() == self.publication_consent.trim())
            || self.writers.is_empty()
            || self.writers.len() > 100
            || self.writers.iter().any(|w| w.as_str().trim().is_empty())
            || self.authors.is_empty()
            || self.authors.iter().enumerate().any(|(i, a)| {
                a.person.is_some()
                    || (a.name.trim().eq_ignore_ascii_case("The Omega Institute")
                        && i + 1 != self.authors.len())
            })
            || serde_json::to_vec(self).expect("grant").len() > 64 * 1024
        {
            return Err(CoreError::invalid(
                "require authorized writers, ordered authors and publication rights",
            ));
        }
        Ok(())
    }
}
impl Task {
    pub fn available(&self, p: &PersonId, now: i64, resume: bool) -> bool {
        self.active
            && self.package.is_none()
            && self.grant.writers.contains(p)
            && if resume {
                self.writer.as_ref() == Some(p) && self.until > now
            } else {
                self.until <= now
            }
    }
    fn brief(&self) -> Value {
        let r = &self.grant.resolution;
        json!({"work_id":self.key,"revision":self.revision,"until":self.until,
            "resolution":r,"resolution_sha256":r.digest(),"lean_url":r.url(),
            "authors":self.grant.authors,"license":"CC-BY-4.0","template_sha256":TEMPLATE})
    }
}

impl App {
    /// Direct delivery by an internal publisher is independent of delegated writing.
    /// A grant, including a revoked one, keeps exclusive control of its own work.
    pub(super) async fn check_internal_resolution(
        &self,
        d: &PreReviewedDelivery,
    ) -> CoreResult<()> {
        let [problem] = d.paper.problems.as_slice() else {
            return Err(CoreError::invalid("one Lean4Human problem required"));
        };
        let record = &d.review.record;
        if d.work_id != key(&problem.name)?
            || d.version != 1
            || d.previous_version.is_some()
            || d.paper.effective_kind() != SubmissionKind::Note
            || problem.source.kind != SourceKind::Url
            || problem.source.locator
                != format!("https://lean4human.org/api/v1/problems/{}", problem.name)
            || d.review.verdict != "INTERNAL_EDITORIAL"
            || record["checked_proof"] != true
            || record["checked_render"] != true
            || d.paper.authors.iter().enumerate().any(|(i, a)| {
                a.name.trim().eq_ignore_ascii_case("The Omega Institute")
                    && i + 1 != d.paper.authors.len()
            })
        {
            return Err(CoreError::invalid(
                "expected a checked canonical first resolution note",
            ));
        }
        if let Some(consent) = record.get("zenodo_consent")
            && (d.paper.archive_doi.is_some()
                || consent.as_str().is_none_or(|s| s.trim().is_empty()))
        {
            return Err(CoreError::invalid(
                "supply either an existing DOI or a private archive authorization",
            ));
        }
        if self.ports.collected.resolution(&d.work_id).await?.is_some() {
            return Err(CoreError::conflict(
                "this problem already has a delegated assignment",
            ));
        }
        // Existing editions are checked for owner and exact byte replay by collect_edition.
        if self
            .ports
            .collected
            .get(&d.work_id, Some(1))
            .await?
            .is_some()
        {
            return Ok(());
        }
        let r = self.read_resolution(&problem.name).await?;
        if record["resolution_sha256"] != r.digest()
            || !d
                .paper
                .lean
                .as_ref()
                .is_some_and(|l| l.url == r.url() && l.revision == r.proof_sha)
        {
            return Err(CoreError::conflict(
                "note differs from the accepted Lean4Human solution",
            ));
        }
        Ok(())
    }

    pub async fn deliver_resolution(
        &self,
        c: &Caller,
        problem: &str,
        m: Manuscript,
        pdf: Upload,
        source: Upload,
    ) -> CoreResult<CollectionReceipt> {
        let mut task = self
            .ports
            .collected
            .resolution(&key(problem)?)
            .await?
            .ok_or_else(|| CoreError::not_found("paper task", problem))?;
        if task.writer.as_ref() != Some(&c.person)
            || !task.active
            || !self.is_internal_account(&task.owner)
        {
            return Err(CoreError::forbidden("authorized writer required"));
        }
        let g = &task.grant;
        let r = &g.resolution;
        if !m.checked_proof
            || !m.checked_render
            || m.template_sha256 != TEMPLATE
            || m.resolution_sha256 != r.digest()
            || m.authors != g.authors
            || m.pdf_sha256 != format!("{:x}", Sha256::digest(&pdf.bytes))
            || m.source_sha256 != format!("{:x}", Sha256::digest(&source.bytes))
            || pdf.filename != "paper.pdf"
            || source.filename != "source.zip"
            || !pdf.bytes.starts_with(b"%PDF-")
            || !source.bytes.starts_with(b"PK\x03\x04")
            || pdf.bytes.len() > super::MAX_UPLOAD_BYTES
            || source.bytes.len() > super::MAX_UPLOAD_BYTES
        {
            return Err(CoreError::invalid(
                "check the authorized edition, files, evidence and writer checks",
            ));
        }
        let mut delivery = PreReviewedDelivery {
            schema: "mathesis.pre-reviewed-delivery.v1".into(),
            producer: "lean4human-paper".into(),
            work_id: task.key.clone(),
            version: 1,
            previous_version: None,
            authorize_publication: g.authorize_publication,
            paper: CollectedMetadata {
                kind: Some(SubmissionKind::Note),
                title: m.title,
                abstract_text: m.abstract_text,
                authors: g.authors.clone(),
                license: "CC-BY-4.0".into(),
                lean: Some(CollectedLean {
                    url: r.url(),
                    revision: r.proof_sha.clone(),
                }),
                problems: vec![CollectedProblem {
                    name: problem.into(),
                    source: Source {
                        kind: SourceKind::Url,
                        locator: format!("https://lean4human.org/api/v1/problems/{problem}"),
                        year: None,
                    },
                }],
                archive_doi: None,
                repository_url: None,
                issues_url: None,
                version_label: None,
                changelog: None,
                msc: vec![],
                plain_language: None,
            },
            review: CollectionReview {
                verdict: "INTERNAL_EDITORIAL".into(),
                pdf_sha256: m.pdf_sha256,
                source_sha256: m.source_sha256,
                record: json!({"resolution":r,"approvals":g.approvals,"closure":g.closure_receipt,"publication_consent":g.publication_consent,
                "writer":c.person,"lease_revision":m.revision,"template":TEMPLATE,"checked_proof":true,"checked_render":true}),
            },
        };
        // Preserve the original package digest for retries without archive permission.
        if let Some(reference) = &g.zenodo_consent {
            delivery.review.record["zenodo_consent"] = json!(reference);
        }
        delivery.validate()?;
        let digest = canonical_research_digest(&json!(delivery));
        if let Some(saved) = &task.package {
            if saved != &digest {
                return Err(CoreError::conflict("immutable first edition"));
            }
        } else {
            self.check_resolution_origin(g).await?;
            if task.revision != m.revision
                || !task.available(&c.person, self.ports.clock.now().timestamp(), true)
            {
                return Err(CoreError::conflict("expired or stale lease"));
            }
            task.package = Some(digest);
            self.store_task(&mut task).await?;
        }
        self.collect_edition(&task.owner, delivery, pdf, source)
            .await
    }

    async fn check_resolution_origin(&self, g: &Grant) -> CoreResult<()> {
        if self.read_resolution(&g.resolution.problem).await? != g.resolution {
            return Err(CoreError::conflict("public solution changed"));
        }
        if let Some(id) = &g.catalog_identity {
            let state = self.ports.materials.load_lean4human_results().await?;
            let current = state
                .latest
                .get(id)
                .filter(|s| s.last_read_state == "complete")
                .and_then(|s| {
                    state
                        .observations
                        .get(&format!("{id}/{}", s.observation_sha256))
                })
                .ok_or_else(|| CoreError::conflict("no current bound Catalog observation"))?;
            let r = &g.resolution;
            let t = &current["receiver"];
            if !state.deliveries.contains_key(id)
                || current["origin"]["target"]["kind"] != "open-question"
                || t["problem_id"] != r.problem
                || t["target_sha256"] != r.target_sha256
                || t["repository_url"] != format!("https://github.com/lean4human/{}", r.problem)
                || t["proof_path"] != r.proof_path
                || current["reported_status"] != r.verdict
                || !current["proofs"].as_array().is_some_and(|ps| {
                    ps.iter().any(|p| {
                        p["proofSha"] == r.proof_sha
                            && p["verdict"] == r.verdict
                            && p["author"]["githubId"] == r.solver
                            && p["runId"] == r.run_id
                            && p["runAttempt"] == r.run_attempt
                            && p["pullRequestNumber"]
                                .as_str()
                                .and_then(|s| s.parse::<u32>().ok())
                                == Some(r.pull_request)
                    })
                })
            {
                return Err(CoreError::conflict(
                    "resolution differs from Catalog evidence",
                ));
            }
        }
        Ok(())
    }

    async fn read_resolution(&self, id: &str) -> CoreResult<Resolution> {
        key(id)?;
        if id == catalog::STAGING_PROBLEM {
            return Err(CoreError::invalid(
                "this staging problem requires the fixed Catalog receipt",
            ));
        }
        let source = self
            .ports
            .resolution_source
            .as_ref()
            .ok_or_else(|| CoreError::Unavailable("resolution source unavailable".into()))?;
        Resolution::read(id, &source.problem(id).await?)
    }
    pub async fn resolution_candidate(&self, c: &Caller, id: &str) -> CoreResult<Value> {
        if !self.is_internal_account(&c.person) {
            return Err(CoreError::forbidden("collection operator required"));
        }
        let r = self.read_resolution(id).await?;
        Ok(json!({"resolution":r,"resolution_sha256":r.digest(),"work_id":key(id)?}))
    }

    async fn store_task(&self, t: &mut Task) -> CoreResult<()> {
        let old = t.revision;
        t.revision = old
            .checked_add(1)
            .ok_or_else(|| CoreError::conflict("revision exhausted"))?;
        if self.ports.collected.save_resolution(t, old).await? {
            Ok(())
        } else {
            Err(CoreError::conflict(
                "assignment changed; recover the same problem",
            ))
        }
    }

    pub async fn grant_resolution(&self, c: &Caller, g: Grant) -> CoreResult<Value> {
        if !self.is_internal_account(&c.person) {
            return Err(CoreError::forbidden("collection operator required"));
        }
        g.validate()?;
        self.check_resolution_origin(&g).await?;
        let key = key(&g.resolution.problem)?;
        let mut t = Task {
            key: key.clone(),
            revision: 0,
            owner: c.person.clone(),
            grant: g,
            active: true,
            writer: None,
            until: 0,
            package: None,
        };
        if let Some(old) = self.ports.collected.resolution(&key).await? {
            if old.owner != c.person || old.grant != t.grant || !old.active {
                return Err(CoreError::conflict("canonical work already registered"));
            }
            t = old;
        } else {
            if self.ports.collected.get(&key, None).await?.is_some() {
                return Err(CoreError::conflict("already collected"));
            }
            self.store_task(&mut t).await?;
        }
        Ok(t.brief())
    }

    /// Only expose an eligible task to an assigned account. No lease or public network request.
    pub async fn next_resolution(&self, c: &Caller) -> CoreResult<Option<Value>> {
        let now = self.ports.clock.now().timestamp();
        for resume in [true, false] {
            if let Some(t) = self
                .ports
                .collected
                .resolution_candidate(&c.person, now, resume)
                .await?
                && self.is_internal_account(&t.owner)
                && t.available(&c.person, now, resume)
            {
                return Ok(Some(
                    json!({"problem":t.grant.resolution.problem,"work_id":t.key,"resume":resume}),
                ));
            }
        }
        Ok(None)
    }
    pub async fn claim_resolution(
        &self,
        c: &Caller,
        problem: Option<&str>,
    ) -> CoreResult<Option<Value>> {
        let now = self.ports.clock.now().timestamp();
        let store = &self.ports.collected;
        let task = if let Some(id) = problem {
            store.resolution(&key(id)?).await?
        } else if let Some(t) = store.resolution_candidate(&c.person, now, true).await? {
            Some(t)
        } else {
            store.resolution_candidate(&c.person, now, false).await?
        };
        let Some(mut t) = task else { return Ok(None) };
        if !self.is_internal_account(&t.owner)
            || !t.grant.writers.contains(&c.person)
            || !t.active
            || t.package.is_some()
        {
            return Ok(None);
        }
        self.check_resolution_origin(&t.grant).await?;
        if t.available(&c.person, now, true) {
            return Ok(Some(t.brief()));
        }
        if !t.available(&c.person, now, false) {
            return Ok(None);
        }
        t.writer = Some(c.person.clone());
        t.until = now + 7200;
        self.store_task(&mut t).await?;
        Ok(Some(t.brief()))
    }

    pub async fn release_resolution(
        &self,
        c: &Caller,
        problem: &str,
        revision: u32,
        revoke: bool,
    ) -> CoreResult<()> {
        let mut t = self
            .ports
            .collected
            .resolution(&key(problem)?)
            .await?
            .ok_or_else(|| CoreError::not_found("paper task", problem))?;
        if revoke {
            if c.person != t.owner || !self.is_internal_account(&c.person) {
                return Err(CoreError::forbidden("publisher required"));
            }
        } else if !t.available(&c.person, self.ports.clock.now().timestamp(), true) {
            return Err(CoreError::forbidden("active writer required"));
        }
        if t.revision != revision || t.package.is_some() {
            return Err(CoreError::conflict("stale or frozen task"));
        }
        t.active = !revoke;
        t.writer = None;
        t.until = 0;
        self.store_task(&mut t).await
    }
}
