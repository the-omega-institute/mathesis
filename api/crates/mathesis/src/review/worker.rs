use std::{sync::Arc, time::Duration};

use mathesis_core::{
    CoreError,
    app::{App, FiledBy},
    model::{
        ArchiveIndexEntry, ArchiveIndexKind, Caller, ReviewerIdentity, Stage, Submission,
        SubmissionStatus, zenodo_record_id,
    },
    ports::{JobKind, JobLane},
};
use mathesis_review::{Document, ReviewModel};
use serde::Deserialize;
use tokio::sync::watch;
use tracing::Instrument;

use super::{JobLease, LeasedJob, kind_key, mapping};
use crate::latex::{self, Compile};

const IDLE_POLL: Duration = Duration::from_secs(3);
const RECONCILE_INTERVAL: Duration = Duration::from_secs(60);
const LEASE_HEARTBEAT: Duration = Duration::from_secs(5 * 60);
const ARCHIVE_INDEX_MAX_BYTES: usize = 1024 * 1024;
const ARCHIVE_INDEX_TIMEOUT: Duration = Duration::from_secs(30);

pub struct Worker {
    pub literature: Arc<dyn mathesis_review::exploration::BibliographicSearch>,
    pub knowledge: Option<Arc<dyn crate::knowledge::KnowledgeSource>>,
    pub review_concurrency: usize,
    pub collection_concurrency: usize,
    pub collection_advisor: Option<Arc<dyn mathesis_review::advisor::Advisor>>,
    pub cma_factory: Option<Arc<crate::cma_tokens::CmaFactory>>,
    pub app: Arc<App>,
    pub jobs: Arc<dyn JobLease>,
    pub compile: Compile,
    pub model: Option<Arc<dyn ReviewModel>>,
    pub reviewer: Caller,
    pub referee_account: Caller,
    pub auditor_account: Caller,
    pub referee_model: String,
    pub oracle: Option<Arc<dyn mathesis_review::oracle::Oracle>>,
    pub advisor: Option<Arc<dyn mathesis_review::advisor::Advisor>>,
    pub formalizer: Option<Arc<dyn mathesis_review::lean::Formalizer>>,
    pub oracle_poll: Duration,
    pub advisor_work_dir: std::path::PathBuf,
    pub audit_budget: Duration,
    pub formal_budget: Duration,
}

/// Whether a failure is worth retrying.
#[derive(Debug)]
pub(super) enum Failure {
    Transient(String),
    Permanent(String),
    LeaseLost,
}

impl From<CoreError> for Failure {
    fn from(error: CoreError) -> Self {
        match error {
            CoreError::Unavailable(_) | CoreError::StaleRevision { .. } => {
                Self::Transient(error.to_string())
            }
            other => Self::Permanent(other.to_string()),
        }
    }
}

pub(super) fn model_failure(error: mathesis_review::ReviewError) -> Failure {
    match error {
        mathesis_review::ReviewError::PersistenceFence => Failure::Transient(error.to_string()),
        mathesis_review::ReviewError::Transport(e) => Failure::Transient(e),
        mathesis_review::ReviewError::Provider { status, body }
            if status == 429 || status >= 500 =>
        {
            Failure::Transient(format!("{status}: {body}"))
        }
        other => Failure::Permanent(other.to_string()),
    }
}

impl Worker {
    pub async fn run(self, shutdown: watch::Receiver<bool>) {
        let lanes = std::iter::once(JobLane::Compile)
            .chain(std::iter::once(JobLane::Verify))
            .chain(std::iter::repeat_n(
                JobLane::Review,
                self.review_concurrency,
            ))
            .chain(std::iter::repeat_n(
                JobLane::Collection,
                self.collection_concurrency,
            ));
        let loops =
            futures::future::join_all(lanes.map(|lane| self.run_lane(lane, shutdown.clone())));
        tokio::join!(loops, self.observe_capacity(shutdown));
    }

    /// New admissions must resolve to separate live sandboxes. Saved provider
    /// intents resume without rebinding their workspace or request bytes.
    pub(super) async fn collection_admission(
        &self,
        client: &mathesis_review::cma::Client,
        store: &dyn mathesis_review::cma::RunStore,
    ) -> Result<(), Failure> {
        if store.load().await.map_err(model_failure)?.is_some() {
            return Ok(());
        }
        client.preflight().await.map_err(|e| {
            Failure::Transient(format!("Internal CMA environment unavailable: {e}"))
        })?;
        if let Some(external) = self.advisor.as_ref().and_then(|a| a.managed_client()) {
            let internal = mathesis_review::cma::resources::workspace_facts(
                client.transport.as_ref(),
                &client.workspace,
            )
            .await
            .map_err(model_failure)?;
            let external = mathesis_review::cma::resources::workspace_facts(
                external.transport.as_ref(),
                &external.workspace,
            )
            .await
            .map_err(model_failure)?;
            if internal.sandbox_id == external.sandbox_id {
                return Err(Failure::Transient("Internal and external CMA lanes resolve to the same sandbox; internal admission paused".into()));
            }
        }
        Ok(())
    }

    async fn observe_capacity(&self, mut shutdown: watch::Receiver<bool>) {
        let worker = crate::auth::random_token();
        loop {
            if *shutdown.borrow() {
                break;
            }
            let now = chrono::Utc::now();
            for (lane, capacity, advisor) in [
                (JobLane::Review, self.review_concurrency, &self.advisor),
                (
                    JobLane::Collection,
                    self.collection_concurrency,
                    &self.collection_advisor,
                ),
            ] {
                let observation = mathesis_core::ports::ProcessingWorker {
                    worker: worker.clone(),
                    lane,
                    capacity: if advisor.is_some() {
                        capacity as u32
                    } else {
                        0
                    },
                    workspace: advisor
                        .as_ref()
                        .and_then(|a| a.managed_client())
                        .map(|c| c.workspace.clone()),
                    observed_at: now,
                    expires_at: now + chrono::Duration::seconds(90),
                };
                if let Err(error) = self.jobs.observe_worker(&observation).await {
                    tracing::warn!(%error, "could not record processing capacity");
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(30)) => {},
                _ = shutdown.changed() => {},
            }
        }
    }

    async fn run_lane(&self, lane: JobLane, mut shutdown: watch::Receiver<bool>) {
        if lane == JobLane::Collection && self.collection_advisor.is_none() {
            // Capacity is reported as zero. Claiming these jobs anyway spends
            // attempts and rewrites the same unavailable-provider error every
            // few seconds. Preserve queued identities until a configured worker
            // can resume them. Other lanes and capacity heartbeats keep running.
            tracing::info!("collection worker disabled: no internal CMA advisor configured");
            let _ = shutdown.wait_for(|requested| *requested).await;
            return;
        }
        tracing::info!(
            model = self.model.as_ref().map(|m| m.model()),
            "paper worker started"
        );
        loop {
            if *shutdown.borrow() {
                break;
            }
            match self.jobs.claim_in(Some(lane)).await {
                Ok(Some(job)) => self.handle_until_shutdown(job, &mut shutdown).await,
                Ok(None) => {
                    tokio::select! {
                        _ = tokio::time::sleep(IDLE_POLL) => {}
                        _ = shutdown.changed() => {}
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, "could not claim a job");
                    tokio::time::sleep(IDLE_POLL).await;
                }
            }
        }
        tracing::info!("paper worker stopped");
    }

    pub(super) async fn handle_until_shutdown(
        &self,
        job: LeasedJob,
        shutdown: &mut watch::Receiver<bool>,
    ) {
        // Drop the local operation and its heartbeat before releasing ownership.
        // Provider work keeps its durable IDs and resumes under the next lease.
        let interrupted = tokio::select! {
            biased;
            _ = shutdown.wait_for(|requested| *requested) => true,
            _ = self.handle(job.clone()) => false,
        };
        if interrupted {
            if let Err(error) = self.jobs.defer(&job, Duration::ZERO).await {
                tracing::warn!(%error, "could not release job on shutdown; lease expiry will recover it");
            } else {
                tracing::info!(submission = %job.submission, "job released on shutdown; admitted work retained");
            }
        }
    }

    pub(super) async fn handle(&self, job: LeasedJob) {
        let span = tracing::info_span!("paper_job", submission = %job.submission, kind = kind_key(job.kind), attempt = job.attempts);
        // The process future is cancelled before it can persist a result when
        // renewal loses ownership (or cannot establish it). No detached
        // heartbeat remains after a job completes or defers.
        let result = async {
            if !self.jobs.renew(&job).await? {
                return Err(Failure::LeaseLost);
            }
            let process = self.process(&job);
            tokio::pin!(process);
            loop {
                tokio::select! {
                    biased;
                    _ = tokio::time::sleep(LEASE_HEARTBEAT) => {
                        if !self.jobs.renew(&job).await? {
                            break Err(Failure::LeaseLost);
                        }
                    }
                    result = &mut process => break result,
                }
            }
        }
        .instrument(span)
        .await;
        // Public proof jobs own admitted provider work through authorization changes,
        // failures and asynchronous cleanup. Deferral retains the original lease job
        // without spending its retry budget or admitting a replacement generation.
        if job.kind == JobKind::AgentAttempt
            && !matches!(result, Ok(true) | Err(Failure::LeaseLost))
        {
            match self.cleanup_agents(&job).await {
                Ok(false) => {}
                pending => {
                    if let Err(error) = pending {
                        tracing::warn!(?error, "proof work cleanup will be resumed");
                    }
                    if let Err(error) = self.jobs.defer(&job, Duration::from_secs(30)).await {
                        tracing::error!(%error, "could not defer proof cleanup; lease expiry will recover it");
                    }
                    return;
                }
            }
        }
        let settled = match result {
            Ok(true) => Ok(()),
            Ok(false) => {
                // A delivered review can still own an asynchronously stopping agent.
                // Keep its original job without consuming retry attempts or rerunning review.
                if matches!(
                    job.kind,
                    JobKind::Referee
                        | JobKind::PaperExplanation
                        | JobKind::ResearchTarget
                        | JobKind::BindingAudit
                ) {
                    match self.cleanup_agents(&job).await {
                        Ok(true) => self.jobs.defer(&job, Duration::from_secs(30)).await,
                        Ok(false) => self.jobs.complete(&job).await,
                        Err(Failure::Permanent(reason)) => {
                            tracing::warn!(reason, "review cleanup cannot continue");
                            self.jobs.complete(&job).await
                        }
                        Err(error) => {
                            tracing::warn!(?error, "review cleanup will be resumed");
                            self.jobs.defer(&job, Duration::from_secs(30)).await
                        }
                    }
                } else {
                    self.jobs.complete(&job).await
                }
            }
            Err(Failure::Permanent(reason)) => {
                tracing::warn!(reason, "job abandoned");
                self.jobs.fail(&job, &reason).await
            }
            Err(Failure::Transient(reason)) => {
                tracing::warn!(reason, "job will be retried");
                if matches!(
                    job.kind,
                    JobKind::Exploration
                        | JobKind::CollectedFormalization
                        | JobKind::CollectedExplanation
                        | JobKind::CollectedProblemTarget
                ) {
                    // Provider recovery is an ordinary wait, not a failed proof
                    // generation. Keep the same durable job and remote handles.
                    // A curated target likewise waits for the verifier: its check
                    // is idempotent and writes at most once.
                    self.jobs.wait(&job, Duration::from_secs(60), &reason).await
                } else {
                    self.jobs.retry(&job, &reason).await
                }
            }
            Err(Failure::LeaseLost) => {
                tracing::warn!("job lease lost; pending result discarded");
                Ok(())
            }
        };
        if let Err(error) = settled {
            tracing::error!(%error, "could not settle job; its lease will expire and it will be retried");
        }
    }

    async fn process(&self, job: &LeasedJob) -> Result<bool, Failure> {
        if job.kind == JobKind::Exploration {
            return self.exploration_job(job).await;
        }
        if job.kind == JobKind::CollectedExplanation {
            return self.collected_explanation_job(job).await;
        }
        if job.kind == JobKind::CollectedFormalization {
            // Historical queue identities remain readable but never start proof agents.
            return Ok(false);
        }
        if job.kind == JobKind::VerifyResearch {
            self.app
                .verify_research_leased(&self.reviewer, job, self.jobs.as_ref())
                .await?;
            return Ok(false);
        }
        if job.kind == JobKind::CollectedProblemTarget {
            // A curated problem is no submission: the job names its version.
            self.ensure_lease(job).await?;
            self.app
                .check_collected_problem_target_leased(&self.reviewer, job, self.jobs.as_ref())
                .await?;
            return Ok(false);
        }
        if job.kind == JobKind::VerifyAttempt {
            self.ensure_lease(job).await?;
            self.app
                .verify_attempt_leased(&self.reviewer, job, self.jobs.as_ref())
                .await?;
            return Ok(false);
        }
        if job.kind == JobKind::FeedbackReadback {
            return self.feedback_readback_job(job).await;
        }
        if job.kind.lane() == JobLane::Review {
            self.cleanup_agents(job).await?;
        }
        if job.kind == JobKind::PaperExplanation {
            return self.paper_explanation_job(job).await;
        }
        if job.kind == JobKind::ErrorReports {
            return self.error_reports_job(job).await;
        }
        if job.kind == JobKind::AgentAttempt {
            return self.agent_attempt_job(job).await;
        }
        if job.kind == JobKind::OpenProblems {
            return self.open_problems_job(job).await;
        }
        if job.kind == JobKind::BindingAudit {
            return self.binding_audit_job(job).await;
        }
        if job.kind == JobKind::ResearchTarget {
            return self.research_target_job(job).await;
        }
        if job.kind == JobKind::LeanStatement {
            return self.lean_statement_job(job).await;
        }
        if job.kind == JobKind::Referee {
            return self.referee_job(job).await;
        }
        let submission = match self.app.submission(&self.reviewer, &job.submission).await {
            Ok(submission) => submission,
            Err(CoreError::NotFound { .. }) => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        match job.kind {
            JobKind::Exploration
            | JobKind::CollectedFormalization
            | JobKind::CollectedExplanation
            | JobKind::CollectedProblemTarget
            | JobKind::PaperExplanation
            | JobKind::ErrorReports
            | JobKind::AgentAttempt
            | JobKind::OpenProblems
            | JobKind::VerifyAttempt
            | JobKind::FeedbackReadback
            | JobKind::BindingAudit
            | JobKind::ResearchTarget
            | JobKind::VerifyResearch
            | JobKind::LeanStatement
            | JobKind::Referee => unreachable!("referee handled above"),
            JobKind::Compile => self.compile(job, &submission).await,
            // Literature is supplied by the networked referee and durable CMA audit.
            JobKind::Stage(Stage::Literature) => Ok(()),
            JobKind::Stage(Stage::Escape) => self.escape(job, &submission).await,
            // The compile job files S0; the author confirms S1.
            JobKind::Stage(Stage::Hygiene | Stage::Claims) => Ok(()),
        }?;
        Ok(false)
    }

    /// Recheck ownership immediately before writing a result, including a
    /// lease lost between periodic heartbeat ticks.
    pub(super) async fn ensure_lease(&self, job: &LeasedJob) -> Result<(), Failure> {
        if self.jobs.renew(job).await? {
            Ok(())
        } else {
            Err(Failure::LeaseLost)
        }
    }

    async fn source(&self, submission: &Submission) -> Result<(Vec<u8>, String), Failure> {
        let version = submission
            .current_version()
            .ok_or_else(|| Failure::Permanent("the paper has no version".into()))?;
        let file = self
            .app
            .paper_file(
                Some(&self.reviewer),
                &submission.id,
                Some(version.number),
                false,
            )
            .await?;
        Ok((file.bytes, version.filename.clone()))
    }

    async fn compile(&self, job: &LeasedJob, submission: &Submission) -> Result<(), Failure> {
        if submission.status == SubmissionStatus::Withdrawn {
            return Ok(());
        }
        let Some(version) = submission.current_version() else {
            return Ok(());
        };
        if version.pdf.is_some() || version.compile_error.is_some() {
            return Ok(());
        }
        let number = version.number;
        let (bytes, filename) = self.source(submission).await?;
        let outcome = self.compile.pdf(bytes, filename).await;
        if let Err(message) = &outcome {
            tracing::info!(version = number, message = %message.lines().last().unwrap_or_default(), "source did not compile");
        }
        self.ensure_lease(job).await?;
        self.app
            .record_compilation(&self.reviewer, &submission.id, number, outcome)
            .await?;
        Ok(())
    }

    fn filed_by(&self, model: &dyn ReviewModel) -> FiledBy {
        FiledBy {
            engine: model.engine().to_owned(),
            model: Some(model.model().to_owned()),
        }
    }

    async fn escape(&self, job: &LeasedJob, submission: &Submission) -> Result<(), Failure> {
        let Some(model) = &self.model else {
            return Ok(());
        };
        if !submission.is_open() {
            return Ok(());
        }
        // Once per claim set: skip when this account already judged it.
        let judged = self
            .app
            .judgements(&self.reviewer, &submission.id)
            .await?
            .iter()
            .any(|j| matches!(&j.reviewer, ReviewerIdentity::Machine { account, .. } if account == &self.reviewer.person));
        if judged {
            return Ok(());
        }
        let (bytes, filename) = self.source(submission).await?;
        let document = Document {
            title: submission.title.clone(),
            abstract_text: submission.abstract_text.clone(),
            text: latex::source_text(&bytes, &filename).ok(),
        };
        let (proposals, _usage) = model
            .assess_escape(&document, &mapping::statements(&submission.claims))
            .await
            .map_err(model_failure)?;
        let (kept, skipped) = mapping::proposals(&proposals, &submission.claims);
        if !skipped.is_empty() {
            tracing::info!(skipped = skipped.join(", "), "escape proposals dropped");
        }
        for (claim, output) in kept {
            self.ensure_lease(job).await?;
            self.app
                .file_machine_judgement(
                    &self.reviewer,
                    &submission.id,
                    &claim,
                    output,
                    self.filed_by(model.as_ref()),
                )
                .await?;
        }
        Ok(())
    }
}

/// Return expired task leases to the pool.
#[derive(Debug, Deserialize)]
struct ArchiveIndexDocument {
    schema: String,
    generated_at: String,
    entries: Vec<serde_json::Value>,
}

fn parse_archive_index(bytes: &[u8]) -> Result<Vec<ArchiveIndexEntry>, String> {
    if bytes.len() > ARCHIVE_INDEX_MAX_BYTES {
        return Err("archive index exceeds its size bound".into());
    }
    let document: ArchiveIndexDocument =
        serde_json::from_slice(bytes).map_err(|_| "archive index is not valid JSON".to_owned())?;
    if document.schema != "mathesis.archive-index.v1"
        || chrono::DateTime::parse_from_rfc3339(&document.generated_at).is_err()
    {
        return Err("archive index schema or generated_at is invalid".into());
    }
    let mut entries = Vec::new();
    for value in document.entries {
        let Ok(entry) = serde_json::from_value::<ArchiveIndexEntry>(value) else {
            continue;
        };
        if entry.id.trim().is_empty()
            || entry.version == 0
            || zenodo_record_id(&entry.doi).is_err()
            || (matches!(entry.kind, ArchiveIndexKind::Record) && !entry.id.starts_with("WP-"))
        {
            continue;
        }
        entries.push(entry);
    }
    Ok(entries)
}

async fn fetch_archive_index_bytes(url: &str) -> Result<Vec<u8>, String> {
    let parsed = url::Url::parse(url).map_err(|_| "archive index URL is invalid".to_owned())?;
    if parsed.scheme() != "https" {
        return Err("archive index URL must use HTTPS".into());
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(ARCHIVE_INDEX_TIMEOUT)
        .user_agent("Mathesis/1.0 (archive index)")
        .build()
        .map_err(|_| "archive index client unavailable".to_owned())?;
    let response = client
        .get(parsed)
        .send()
        .await
        .map_err(|_| "archive index could not be reached".to_owned())?;
    if !response.status().is_success() {
        return Err(format!("archive index returned HTTP {}", response.status()));
    }
    if response
        .content_length()
        .is_some_and(|length| length > ARCHIVE_INDEX_MAX_BYTES as u64)
    {
        return Err("archive index exceeds its size bound".into());
    }
    let mut body = Vec::new();
    let mut response = response;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "archive index download interrupted".to_owned())?
    {
        if body.len().saturating_add(chunk.len()) > ARCHIVE_INDEX_MAX_BYTES {
            return Err("archive index exceeds its size bound".into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}
async fn fetch_archive_index(url: &str) -> Result<Vec<ArchiveIndexEntry>, String> {
    parse_archive_index(&fetch_archive_index_bytes(url).await?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreprintArchiveIndex {
    schema: String,
    entries: Vec<mathesis_core::model::PreprintArchiveIndexEntry>,
}
fn parse_preprint_archive_index(
    bytes: &[u8],
) -> Result<Vec<mathesis_core::model::PreprintArchiveIndexEntry>, String> {
    if bytes.len() > ARCHIVE_INDEX_MAX_BYTES {
        return Err("preprint archive index exceeds its bound".into());
    }
    let index: PreprintArchiveIndex =
        serde_json::from_slice(bytes).map_err(|_| "invalid preprint archive index".to_owned())?;
    if index.schema != "mathesis.preprint-archive-index.v1" || index.entries.len() > 10_000 {
        return Err("invalid preprint archive index schema or count".into());
    }
    Ok(index.entries)
}

pub async fn run_reconciler(
    app: Arc<App>,
    mut shutdown: watch::Receiver<bool>,
    archive_index_url: Option<String>,
    preprint_archive_index_url: Option<String>,
    materials_index_url: Option<String>,
) {
    loop {
        match app.reconcile().await {
            Ok(outcome) if outcome.leases_expired > 0 => {
                tracing::info!(expired = outcome.leases_expired, "task leases expired");
            }
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, "reconcile failed"),
        }
        if let Some(url) = archive_index_url.as_deref() {
            match fetch_archive_index(url).await {
                Ok(entries) => {
                    for entry in entries {
                        match app.discover_archive_entry(&entry).await {
                            Ok(true) => {
                                tracing::info!(kind = ?entry.kind, id = %entry.id, version = entry.version, doi = %entry.doi, "attached verified archive DOI")
                            }
                            Ok(false) => {}
                            Err(error) => {
                                tracing::warn!(kind = ?entry.kind, id = %entry.id, version = entry.version, doi = %entry.doi, %error, "archive index entry was not attached; retrying")
                            }
                        }
                    }
                }
                Err(error) => tracing::warn!(%error, "archive index fetch failed"),
            }
        }
        if let Some(url) = preprint_archive_index_url.as_deref() {
            match fetch_archive_index_bytes(url)
                .await
                .and_then(|bytes| parse_preprint_archive_index(&bytes))
            {
                Ok(entries) => {
                    for entry in entries {
                        if let Err(error) = app.discover_preprint_archive(&entry).await {
                            tracing::warn!(id=%entry.id,%error,"preprint archive citation was not attached; retrying");
                        }
                    }
                }
                Err(error) => tracing::warn!(%error,"preprint archive index fetch failed"),
            }
        }
        if let Some(url) = materials_index_url.as_deref() {
            match super::materials::fetch_materials_index(url).await {
                Ok(bytes) => match app.reconcile_materials_index(&bytes).await {
                    Ok(count) => tracing::debug!(count, "reconciled public paper materials"),
                    Err(error) => tracing::warn!(%error, "materials index was not applied"),
                },
                Err(error) => tracing::warn!(%error, "materials index fetch failed"),
            }
        }
        tokio::select! {
            _ = tokio::time::sleep(RECONCILE_INTERVAL) => {}
            _ = shutdown.changed() => break,
        }
    }
}

#[cfg(test)]
mod archive_index_tests {
    #[test]
    fn preprint_archive_feed_never_accepts_the_accepted_index_or_unknown_fields() {
        let good = serde_json::json!({"schema":"mathesis.preprint-archive-index.v1","entries":[]});
        assert!(
            super::parse_preprint_archive_index(&serde_json::to_vec(&good).unwrap())
                .unwrap()
                .is_empty()
        );
        for bad in [
            serde_json::json!({"schema":"mathesis.archive-index.v1","generated_at":"2026-12-09T00:00:00Z","entries":[]}),
            serde_json::json!({"schema":"mathesis.preprint-archive-index.v1","entries":[],"private":true}),
        ] {
            assert!(
                super::parse_preprint_archive_index(&serde_json::to_vec(&bad).unwrap()).is_err()
            );
        }
    }

    use super::*;

    fn document(entries: &str) -> Vec<u8> {
        format!(
            r#"{{"schema":"mathesis.archive-index.v1","generated_at":"2026-11-12T00:00:00Z","entries":[{entries}]}}"#
        )
        .into_bytes()
    }

    #[test]
    fn archive_index_skips_bad_entries_but_keeps_valid_entries() {
        let bytes = document(
            r#"{"kind":"record","id":"WP-2026-0001","version":1,"doi":"10.5281/zenodo.123","unknown":true},
            {"kind":"record","id":"","version":1,"doi":"10.5281/zenodo.124"},
            {"kind":"record","id":"WP-2026-0002","version":0,"doi":"10.5281/zenodo.125"},
            {"kind":"record","id":"WP-2026-0003","version":1,"doi":"10.5281/zenodo.126 extra"},
            {"kind":"collected","id":"work","version":2,"doi":"10.5281/zenodo.127"}"#,
        );
        let entries = parse_archive_index(&bytes).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, "WP-2026-0001");
        assert_eq!(entries[1].kind, ArchiveIndexKind::Collected);
    }

    #[tokio::test]
    async fn archive_index_rejects_wrong_schema_and_oversized_body() {
        let wrong = br#"{"schema":"other","generated_at":"2026-11-12T00:00:00Z","entries":[]}"#;
        assert!(parse_archive_index(wrong).is_err());
        assert!(parse_archive_index(&vec![b' '; ARCHIVE_INDEX_MAX_BYTES + 1]).is_err());
        assert!(
            fetch_archive_index("http://example.test/index.json")
                .await
                .is_err()
        );
    }
}
