//! Ports implemented outside Layer 2. Stores are the only authority for
//! state: a write that replaces an aggregate names the revision it read, and
//! a store refuses it if that revision has moved.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    CoreResult,
    ids::{PersonId, RecordId, SubmissionId},
    judgement::ClaimJudgement,
    model::{
        BlobRef, ClaimKind, Contribution, DonationGrant, Endorsement, Person, Record, RefereeFile,
        Role, Stage, Submission, Task, TaskKind, VerifiedIdentity,
    },
};

pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// A page of results, newest first, with the cursor for the next page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listing<T> {
    pub items: Vec<T>,
    pub next_before: Option<String>,
}

#[async_trait]
pub trait PersonStore: Send + Sync {
    async fn bind_verified_github(
        &self,
        _id: &PersonId,
        _github: &crate::model::GithubIdentity,
    ) -> CoreResult<()> {
        Err(crate::CoreError::Unavailable(
            "verified GitHub identity storage unavailable".into(),
        ))
    }
    async fn upsert_sign_in(
        &self,
        identity: &VerifiedIdentity,
        at: DateTime<Utc>,
    ) -> CoreResult<Person>;
    async fn get(&self, id: &PersonId) -> CoreResult<Option<Person>>;
    async fn list(&self, limit: u32, before: Option<String>) -> CoreResult<Listing<Person>>;
    async fn set_roles(&self, id: &PersonId, roles: &[Role]) -> CoreResult<Person>;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubmissionFilter {
    pub involving: Option<PersonId>,
    pub status: Option<String>,
    /// None includes both; Some selects before cursor pagination.
    pub removed_from_work: Option<bool>,
}

#[async_trait]
pub trait SubmissionStore: Send + Sync {
    async fn insert(&self, submission: &Submission) -> CoreResult<()>;
    /// Unique owner/producer/work/purpose identity for resumable manuscript delivery.
    async fn manuscript(&self, key: &str) -> CoreResult<Option<Submission>>;
    async fn get(&self, id: &SubmissionId) -> CoreResult<Option<Submission>>;
    async fn list(
        &self,
        filter: &SubmissionFilter,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<Submission>>;
    async fn replace(&self, submission: &Submission, expected: u64) -> CoreResult<()>;
    /// Draft and in-review papers submitted by `person`.
    async fn active_count(&self, person: &PersonId) -> CoreResult<u32>;
}

#[async_trait]
pub trait EndorsementStore: Send + Sync {
    async fn insert(&self, endorsement: &Endorsement) -> CoreResult<()>;
    async fn for_submission(&self, submission: &SubmissionId) -> CoreResult<Vec<Endorsement>>;
}

#[async_trait]
pub trait RecordStore: Send + Sync {
    /// Select matching immutable inputs under live public visibility BEFORE
    /// pagination. No unrelated source prefix may limit discovery. Implementations
    /// bound output and execution time; a deadline is an error, not empty coverage.
    async fn search_research(
        &self,
        search: &crate::model::ResearchSearch,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<Record>>;
    async fn search(
        &self,
        search: &crate::model::PaperSearch,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<Record>>;
    async fn for_submission(&self, id: &SubmissionId) -> CoreResult<Option<Record>>;
    async fn next_sequence(&self, year: i32) -> CoreResult<u64>;
    async fn insert(&self, record: &Record) -> CoreResult<()>;
    async fn get(&self, id: &RecordId) -> CoreResult<Option<Record>>;
    async fn list(&self, limit: u32, before: Option<String>) -> CoreResult<Listing<Record>>;
}

/// Opaque file storage for source archives and PDFs.
#[async_trait]
pub trait BlobStore: Send + Sync {
    /// Each write allocates a fresh id, including writes of identical bytes.
    async fn put(&self, bytes: &[u8], content_type: &str) -> CoreResult<BlobRef>;
    async fn get(&self, id: &str) -> CoreResult<Option<Vec<u8>>>;
    /// Discard a write only after the caller establishes that no saved object references it.
    async fn discard(&self, id: &str) -> CoreResult<()>;
}

/// One statement environment read from the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadStatement {
    pub references: Vec<String>,
    pub kind: ClaimKind,
    pub display_name: String,
    pub title: Option<String>,
    pub latex_label: Option<String>,
    pub body: String,
    pub has_proof: bool,
    pub section: Option<String>,
}

/// What reading an uploaded LaTeX source yields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadPaper {
    pub bibliography: Option<crate::model::Bibliography>,
    pub evidence: Vec<crate::model::EvidenceAttachment>,
    pub main_file: String,
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub abstract_text: Option<String>,
    pub statements: Vec<ReadStatement>,
    /// Math macros the preamble defines, name → body.
    pub macros: std::collections::BTreeMap<String, String>,
    pub warnings: Vec<String>,
}

/// Reads LaTeX sources (a `.tex`, `.zip` or `.tar.gz`).
#[async_trait]
pub trait PaperReader: Send + Sync {
    /// Deterministic bounded source ZIP creation. No filesystem or ZIP I/O in Core.
    fn source_zip(
        &self,
        _members: &std::collections::BTreeMap<String, Vec<u8>>,
    ) -> Result<Vec<u8>, String> {
        Err("source ZIP creation unavailable".into())
    }

    /// Complete bounded UTF-8 source members, preserving their raw archive paths.
    /// This does not apply intake's legacy filename/path normalization.
    fn complete_text_members(
        &self,
        _bytes: &[u8],
    ) -> Result<std::collections::BTreeMap<String, Vec<u8>>, String> {
        Err("complete source member reading is unavailable".into())
    }
    /// Mechanical reading of a frozen PDF. Public GET routes never call this.
    async fn public_pdf_text(
        &self,
        _bytes: Vec<u8>,
    ) -> Result<crate::model::PdfTextExtraction, String> {
        Err("public PDF text reading is unavailable".into())
    }
    fn files(
        &self,
        _bytes: &[u8],
        _filename: &str,
    ) -> Result<std::collections::BTreeMap<String, Vec<u8>>, String> {
        Err("archive extraction is unavailable".into())
    }
    /// Read the structure; `Err` carries the reason for the author.
    fn read(&self, bytes: &[u8], filename: &str) -> Result<ReadPaper, String>;
}

/// Durable machine work: a review stage, compiling a version's PDF, or
/// advancing the current referee round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Stage(Stage),
    Compile,
    Referee,
    PaperExplanation,
    CollectedExplanation,
    Exploration,
    CollectedFormalization,
    /// The independent verifier reads a curated problem's Lean target.
    CollectedProblemTarget,
    LeanStatement,
    ResearchTarget,
    BindingAudit,
    FeedbackReadback,
    VerifyResearch,
    OpenProblems,
    VerifyAttempt,
    ErrorReports,
    AgentAttempt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobLane {
    Compile,
    Review,
    Collection,
    Verify,
}

/// Staff-only observations of durable work, not manuscript decisions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingWorker {
    pub worker: String,
    pub lane: JobLane,
    pub capacity: u32,
    pub workspace: Option<String>,
    pub observed_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobObservation {
    pub submission: SubmissionId,
    pub stage: String,
    pub at: DateTime<Utc>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingLane {
    pub lane: JobLane,
    pub queued: u64,
    pub running: u64,
    pub failed: u64,
    pub retries: u64,
    pub oldest_queued_at: Option<DateTime<Utc>>,
    pub last_success: Option<JobObservation>,
    pub last_failure: Option<JobObservation>,
    pub workers: Vec<ProcessingWorker>,
}

impl JobKind {
    pub fn lane(self) -> JobLane {
        match self {
            Self::Compile => JobLane::Compile,
            Self::CollectedExplanation | Self::CollectedFormalization => JobLane::Collection,
            Self::VerifyAttempt | Self::VerifyResearch | Self::CollectedProblemTarget => {
                JobLane::Verify
            }
            _ => JobLane::Review,
        }
    }
}

/// A job together with the opaque lease token that fences its worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeasedJob {
    pub submission: SubmissionId,
    pub kind: JobKind,
    pub attempts: u32,
    /// Fences completion and renewal against a lease that has since been
    /// re-issued to another worker.
    pub lease: String,
}

/// Durable review-job lease operations. Implementations must match the lease
/// token on every mutation; a stale worker may never renew or settle a job.
#[async_trait]
pub trait JobLease: Send + Sync {
    /// Lease the oldest available job.
    async fn claim(&self) -> CoreResult<Option<LeasedJob>> {
        self.claim_in(None).await
    }
    async fn claim_in(&self, lane: Option<JobLane>) -> CoreResult<Option<LeasedJob>>;
    /// Without collection capacity, lease only guides that need no provider work.
    async fn claim_delivered_explanation(&self) -> CoreResult<Option<LeasedJob>> {
        Ok(None)
    }
    /// Renew the lease for another lease length. `false` means the token no
    /// longer owns the job and the worker must discard any pending result.
    async fn renew(&self, job: &LeasedJob) -> CoreResult<bool>;
    async fn complete(&self, job: &LeasedJob) -> CoreResult<()>;
    /// Release a waiting job without recording a failure or consuming an attempt.
    async fn defer(&self, job: &LeasedJob, delay: std::time::Duration) -> CoreResult<()>;
    /// Return the job for a later retry, or park it as failed after the
    /// implementation's retry limit.
    async fn retry(&self, job: &LeasedJob, error: &str) -> CoreResult<()>;
    /// Preserve a terminal operational failure; it is not a successful result.
    async fn fail(&self, job: &LeasedJob, _error: &str) -> CoreResult<()> {
        self.complete(job).await
    }
    async fn wait(
        &self,
        job: &LeasedJob,
        delay: std::time::Duration,
        _reason: &str,
    ) -> CoreResult<()> {
        self.defer(job, delay).await
    }
    /// Short-lived worker heartbeat. Capacity expires if its worker disappears.
    async fn observe_worker(&self, _worker: &ProcessingWorker) -> CoreResult<()> {
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewJob {
    pub submission: SubmissionId,
    pub kind: JobKind,
    pub attempts: u32,
}

#[async_trait]
pub trait ReviewQueue: Send + Sync {
    /// Enqueue unless an unfinished job of the same kind exists.
    async fn enqueue(&self, submission: &SubmissionId, kind: JobKind) -> CoreResult<()>;
    async fn processing_status(&self) -> CoreResult<Vec<ProcessingLane>> {
        Err(crate::CoreError::Unavailable(
            "processing observations unavailable".into(),
        ))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskFilter {
    pub kind: Option<TaskKind>,
    pub status: Option<String>,
    pub submission: Option<SubmissionId>,
    pub holder: Option<PersonId>,
}

#[async_trait]
pub trait TaskStore: Send + Sync {
    async fn insert_if_absent(&self, task: &Task) -> CoreResult<bool>;
    async fn get(&self, id: &str) -> CoreResult<Option<Task>>;
    async fn list(
        &self,
        filter: &TaskFilter,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<Task>>;
    async fn replace(&self, task: &Task, expected: u64) -> CoreResult<()>;
    async fn active_leases(&self, holder: &PersonId, now: DateTime<Utc>) -> CoreResult<u32>;
    async fn expired_leases(&self, now: DateTime<Utc>, limit: u32) -> CoreResult<Vec<Task>>;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContributionFilter {
    pub task: Option<String>,
    pub contributor: Option<PersonId>,
    pub status: Option<String>,
    pub kind: Option<TaskKind>,
}

#[async_trait]
pub trait ContributionStore: Send + Sync {
    async fn insert(&self, contribution: &Contribution) -> CoreResult<()>;
    async fn get(&self, id: &str) -> CoreResult<Option<Contribution>>;
    async fn list(
        &self,
        filter: &ContributionFilter,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<Contribution>>;
    async fn replace(&self, contribution: &Contribution, expected: u64) -> CoreResult<()>;
    async fn all_by(&self, contributor: Option<&PersonId>) -> CoreResult<Vec<Contribution>>;
}

#[async_trait]
pub trait JudgementStore: Send + Sync {
    async fn insert(&self, judgement: &ClaimJudgement) -> CoreResult<()>;
    async fn for_submission(&self, submission: &SubmissionId) -> CoreResult<Vec<ClaimJudgement>>;
}

#[async_trait]
pub trait RefereeStore: Send + Sync {
    /// Atomic, idempotent admission shared across all binding discussions: five
    /// contribution/challenge requests per person in a rolling 24-hour window.
    async fn admit_binding_submission(
        &self,
        person: &PersonId,
        request: &str,
        at: DateTime<Utc>,
    ) -> CoreResult<()>;
    /// Small directory of histories with binding boards, including revoked boards
    /// for cleanup. The application rechecks current authorization on every read.
    async fn binding_sources(
        &self,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<SubmissionId>>;
    /// Small private proposal directory for recovering saved observation intents.
    async fn feedback_sources(
        &self,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<SubmissionId>>;
    /// Private dispatch index only. The application rechecks the full history.
    async fn onprem_candidates(&self, _now: i64) -> CoreResult<Vec<SubmissionId>> {
        Ok(vec![])
    }
    /// Bounded candidates in submission ID order, including histories without a
    /// current index. The application checks the exact source and claims revision.
    async fn interrupted_candidates(&self, limit: u32) -> CoreResult<Vec<SubmissionId>>;
    /// Small read projection; stores may derive and persist it under the history revision.
    async fn summary(
        &self,
        id: &SubmissionId,
        version: Option<u32>,
        claims_revision: u64,
    ) -> CoreResult<crate::model::ReviewSummary> {
        Ok(self
            .get(id)
            .await?
            .unwrap_or_else(|| RefereeFile::new(id.clone()))
            .summary_for(version, claims_revision))
    }
    async fn get(&self, submission: &SubmissionId) -> CoreResult<Option<RefereeFile>>;
    async fn insert(&self, file: &RefereeFile) -> CoreResult<()>;
    async fn replace(&self, file: &RefereeFile, expected: u64) -> CoreResult<()>;
}

#[async_trait]
pub trait GrantStore: Send + Sync {
    async fn all_grants(&self) -> CoreResult<Vec<DonationGrant>>;
    async fn get(&self, donor: &PersonId) -> CoreResult<Option<DonationGrant>>;
    async fn insert(&self, grant: &DonationGrant) -> CoreResult<()>;
    async fn replace(&self, grant: &DonationGrant, expected: u64) -> CoreResult<()>;
    async fn active(&self) -> CoreResult<Vec<DonationGrant>>;
}

/// Everything Layer 2 needs, bundled for composition.
#[async_trait]
pub trait MaterialsStore: Send + Sync {
    async fn load_lean4human_results(&self) -> CoreResult<crate::model::Lean4HumanResults>;
    async fn replace_lean4human_results(
        &self,
        state: &crate::model::Lean4HumanResults,
        expected: u64,
    ) -> CoreResult<()>;

    async fn source_reading(
        &self,
        key: &str,
    ) -> CoreResult<Option<crate::model::SourceReadingCache>>;
    /// Immutable insert-or-return. The caller discards a losing unreferenced blob.
    async fn insert_source_reading(
        &self,
        reading: &crate::model::SourceReadingCache,
    ) -> CoreResult<crate::model::SourceReadingCache>;
    async fn has_shared_request(&self, request: u64) -> CoreResult<bool>;
    async fn request_discussion(
        &self,
        request: u64,
        before: Option<String>,
    ) -> CoreResult<Listing<crate::model::RequestDiscussionComment>>;
    /// Atomic insert-or-return by request/person/nonce; changed retry bodies conflict.
    async fn post_request_discussion(
        &self,
        key: &str,
        comment: &crate::model::RequestDiscussionComment,
    ) -> CoreResult<crate::model::RequestDiscussionComment>;

    async fn load_shared_requests(&self) -> CoreResult<crate::model::SharedRequestsSnapshot>;
    async fn load_paper_targets(&self) -> CoreResult<crate::model::PaperTargetsSnapshot>;
    async fn load_prepared_targets(&self) -> CoreResult<crate::model::PreparedTargetsSnapshot>;
    async fn replace_prepared_targets(
        &self,
        snapshot: &crate::model::PreparedTargetsSnapshot,
        expected: u64,
    ) -> CoreResult<()>;
    async fn replace_paper_targets(
        &self,
        snapshot: &crate::model::PaperTargetsSnapshot,
        expected: u64,
    ) -> CoreResult<()>;
    async fn replace_shared_requests(
        &self,
        snapshot: &crate::model::SharedRequestsSnapshot,
        expected: u64,
    ) -> CoreResult<()>;
    async fn load_materials(&self) -> CoreResult<crate::model::MaterialsSidecar>;
    async fn replace_materials(
        &self,
        sidecar: &crate::model::MaterialsSidecar,
        expected: u64,
    ) -> CoreResult<()>;
}

/// Synchronous source diagnostics. Implementations never invoke Lean.
pub trait LeanTextRules: Send + Sync {
    fn target(&self, text: &str) -> (String, Result<(), String>);
    fn solution(
        &self,
        text: &str,
        modules: &std::collections::BTreeMap<String, String>,
    ) -> Result<crate::app::DeclaredTheorem, String>;
}

/// Read-only access to a single admitted public source index.
#[async_trait]
pub trait KnowledgeSearch: Send + Sync {
    async fn search(&self, query: &str, limit: usize) -> CoreResult<crate::app::KnowledgeMatches>;
}

pub struct Ports {
    pub resolution_source: Option<Arc<dyn crate::app::resolution::ResolutionSource>>,
    pub lean_text: Option<Arc<dyn LeanTextRules>>,
    pub knowledge_search: Option<Arc<dyn KnowledgeSearch>>,
    pub exploration: Arc<dyn ExplorationStore>,
    pub materials: Arc<dyn MaterialsStore>,
    pub archives: Arc<dyn ArchiveRegistry>,
    pub collected: Arc<dyn CollectedPaperStore>,
    pub collected_problems: Arc<dyn CollectedProblemStore>,
    pub deposits: Arc<dyn LeanDepositStore>,
    pub cma_bindings: Arc<dyn CmaBindingStore>,
    pub cma_setup: Arc<dyn CmaSetup>,
    pub solving: Arc<dyn SolvingStore>,
    pub verifier: Arc<dyn Verifier>,
    pub clock: Arc<dyn Clock>,
    pub people: Arc<dyn PersonStore>,
    pub submissions: Arc<dyn SubmissionStore>,
    pub endorsements: Arc<dyn EndorsementStore>,
    pub records: Arc<dyn RecordStore>,
    pub blobs: Arc<dyn BlobStore>,
    pub reader: Arc<dyn PaperReader>,
    pub queue: Arc<dyn ReviewQueue>,
    pub tasks: Arc<dyn TaskStore>,
    pub contributions: Arc<dyn ContributionStore>,
    pub judgements: Arc<dyn JudgementStore>,
    pub grants: Arc<dyn GrantStore>,
    pub referees: Arc<dyn RefereeStore>,
}

#[async_trait]
pub trait SolvingStore: Send + Sync {
    /// Candidate discovery only. Composition rechecks public source and target validity.
    async fn list_formalization_candidates(
        &self,
        limit: u32,
        before: Option<String>,
        include_preparing: bool,
    ) -> CoreResult<Listing<crate::model::SolveFile>>;
    async fn report_files(&self) -> CoreResult<Vec<crate::model::ErrorReportFile>>;
    async fn insert_report_file(&self, file: &crate::model::ErrorReportFile) -> CoreResult<()>;
    async fn replace_report_file(
        &self,
        file: &crate::model::ErrorReportFile,
        expected: u64,
    ) -> CoreResult<()>;

    async fn get(&self, id: &str) -> CoreResult<Option<crate::model::SolveFile>>;
    async fn all(&self) -> CoreResult<Vec<crate::model::SolveFile>>;
    async fn insert(&self, file: &crate::model::SolveFile) -> CoreResult<()>;
    async fn replace(&self, file: &crate::model::SolveFile, expected: u64) -> CoreResult<()>;
    async fn agents(&self) -> CoreResult<Vec<crate::model::Entrant>>;
    async fn insert_agent(&self, agent: &crate::model::Entrant) -> CoreResult<()>;
    async fn replace_agent(&self, agent: &crate::model::Entrant, expected: u64) -> CoreResult<()>;
}
#[async_trait]
pub trait Verifier: Send + Sync {
    async fn toolchain(&self) -> CoreResult<String> {
        Err(crate::CoreError::Unavailable(
            "verifier environment is unavailable".into(),
        ))
    }
    /// Libraries beyond Mathlib prepared in the verifier workspace, which
    /// solutions and supporting modules may import. Default: none.
    async fn libraries(&self) -> CoreResult<Vec<crate::model::PreparedLibrary>> {
        Ok(vec![])
    }
    async fn verify(
        &self,
        request: &crate::model::VerificationRequest,
    ) -> CoreResult<crate::model::VerificationReceipt>;
}
pub struct UnavailableVerifier;
#[async_trait]
impl Verifier for UnavailableVerifier {
    async fn verify(
        &self,
        _: &crate::model::VerificationRequest,
    ) -> CoreResult<crate::model::VerificationReceipt> {
        Err(crate::CoreError::Unavailable(
            "verifier is not configured".into(),
        ))
    }
}

#[async_trait]
pub trait CmaBindingStore: Send + Sync {
    async fn get(&self, person: &PersonId) -> CoreResult<Option<crate::model::CmaBinding>>;
    async fn replace(&self, binding: &crate::model::CmaBinding, expected: u64) -> CoreResult<()>;
}
#[async_trait]
pub trait CmaSetup: Send + Sync {
    async fn revoke(&self, _: &PersonId, _: u64) -> CoreResult<()> {
        Ok(())
    }
    fn enabled(&self) -> bool {
        false
    }
    fn setup_url(&self) -> String {
        String::new()
    }
    async fn validate(
        &self,
        binding: &crate::model::CmaBinding,
        workspace: &str,
    ) -> CoreResult<crate::model::CmaWorkspaceCheck>;
}
pub struct UnavailableCmaSetup;
#[async_trait]
impl CmaSetup for UnavailableCmaSetup {
    async fn validate(
        &self,
        _: &crate::model::CmaBinding,
        _: &str,
    ) -> CoreResult<crate::model::CmaWorkspaceCheck> {
        Err(crate::CoreError::Unavailable(
            "CMA connection is disabled".into(),
        ))
    }
}

#[async_trait]
pub trait LeanDepositStore: Send + Sync {
    async fn get(&self, id: &str) -> CoreResult<Option<crate::model::LeanDeposit>>;
    async fn insert(&self, value: &crate::model::LeanDeposit) -> CoreResult<()>;
    async fn replace(&self, value: &crate::model::LeanDeposit, expected: u64) -> CoreResult<()>;
    async fn list(
        &self,
        owner: &PersonId,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<crate::model::LeanDeposit>>;
}

/// Immutable reviewed publication versions. Implementations enforce unique work/version
/// and work/predecessor pairs atomically; list filters only the latest version.
#[async_trait]
pub trait CollectedPaperStore: Send + Sync {
    async fn resolution(&self, key: &str) -> CoreResult<Option<crate::app::resolution::Task>>;
    async fn resolution_candidate(
        &self,
        person: &crate::ids::PersonId,
        now: i64,
        resume: bool,
    ) -> CoreResult<Option<crate::app::resolution::Task>>;
    async fn save_resolution(
        &self,
        task: &crate::app::resolution::Task,
        expected: u32,
    ) -> CoreResult<bool>;
    /// Set once for this exact version; concurrent identical retries are idempotent.
    async fn attach_archive(
        &self,
        work: &str,
        version: u32,
        archive: &crate::model::CollectedArchive,
    ) -> CoreResult<()>;
    async fn save_source_index(
        &self,
        work: &str,
        version: u32,
        index: &crate::model::CollectedSourceIndex,
        expected: u64,
    ) -> CoreResult<()>;
    async fn search_research(
        &self,
        search: &crate::model::ResearchSearch,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<crate::model::CollectedVersion>>;
    async fn save_explanation(
        &self,
        work: &str,
        version: u32,
        explanation: &crate::model::CollectedExplanation,
        expected: u64,
    ) -> CoreResult<()>;
    async fn get(
        &self,
        work: &str,
        version: Option<u32>,
    ) -> CoreResult<Option<crate::model::CollectedVersion>>;
    async fn insert(&self, version: &crate::model::CollectedVersion) -> CoreResult<()>;
    async fn list(
        &self,
        search: &crate::model::PaperSearch,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<crate::model::CollectedVersion>>;
}

/// Immutable curated problem versions. Implementations enforce unique
/// problem/version, problem/predecessor and key/predecessor pairs atomically, so
/// one slug has one unforked chain and one library entry has one slug.
#[async_trait]
pub trait CollectedProblemStore: Send + Sync {
    /// This exact version, or the problem's current one.
    async fn get(
        &self,
        problem: &str,
        version: Option<u32>,
    ) -> CoreResult<Option<crate::model::CollectedProblemVersion>>;
    /// The current version of the library entry with this key.
    async fn get_by_key(
        &self,
        key: &str,
    ) -> CoreResult<Option<crate::model::CollectedProblemVersion>>;
    async fn insert(&self, version: &crate::model::CollectedProblemVersion) -> CoreResult<()>;
    /// Attaches the target check of this exact version once. A version that
    /// already carries a check keeps it.
    async fn attach_target_check(
        &self,
        problem: &str,
        version: u32,
        check: &crate::model::CuratedTargetCheck,
    ) -> CoreResult<()>;
    /// Every problem at its current version, in descending key order; the cursor is a key.
    async fn list(
        &self,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<crate::model::CollectedProblemVersion>>;
}

/// Reads a public published record and checks its archived file bytes against this version.
#[async_trait]
pub trait ArchiveRegistry: Send + Sync {
    async fn verify_preprint(
        &self,
        _: &crate::model::PreprintArchiveVerification,
    ) -> CoreResult<crate::model::ArchiveCitation> {
        Err(crate::CoreError::Unavailable(
            "preprint archive verification is unavailable".into(),
        ))
    }
    async fn verify(
        &self,
        doi: &str,
        pdf: &BlobRef,
        source: &BlobRef,
    ) -> CoreResult<crate::model::ArchiveCitation>;
}

pub struct UnavailableArchiveRegistry;
#[async_trait]
impl ArchiveRegistry for UnavailableArchiveRegistry {
    async fn verify(
        &self,
        _: &str,
        _: &BlobRef,
        _: &BlobRef,
    ) -> CoreResult<crate::model::ArchiveCitation> {
        Err(crate::CoreError::Unavailable(
            "archive registry is unavailable".into(),
        ))
    }
}

/// Independent projects/runs/releases; none requires a Submission record.
#[async_trait]
pub trait ExplorationStore: Send + Sync {
    /// Permanently reserve each provider sandbox for one Mathesis run/round.
    async fn claim_workspace_environment(
        &self,
        project: &str,
        run: &str,
        round: usize,
        environment: &crate::model::WorkspaceEnvironment,
    ) -> CoreResult<()>;
    async fn preprint_preparation(
        &self,
        release: &str,
    ) -> CoreResult<Option<crate::model::PreprintPreparationRecord>>;
    async fn save_preprint_preparation(
        &self,
        record: &crate::model::PreprintPreparationRecord,
        expected: u64,
    ) -> CoreResult<()>;

    async fn preprint_archives(&self, paper: &str) -> CoreResult<crate::model::PreprintArchives>;
    async fn save_preprint_archives(
        &self,
        state: &crate::model::PreprintArchives,
        expected: u64,
    ) -> CoreResult<()>;
    async fn workspace_revision(&self, project: &str) -> CoreResult<u64> {
        Ok(self.workspace(project).await?.revision)
    }
    async fn workspace_artifact_count(&self, project: &str) -> CoreResult<usize> {
        Ok(self.workspace(project).await?.artifacts.len())
    }
    async fn workspace_artifact(
        &self,
        project: &str,
        id: &str,
    ) -> CoreResult<Option<crate::model::WorkspaceArtifact>> {
        Ok(self
            .workspace(project)
            .await?
            .artifacts
            .into_iter()
            .find(|a| a.id == id))
    }
    async fn workspace_artifacts(
        &self,
        project: &str,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<crate::model::WorkspaceArtifact>> {
        Ok(crate::model::workspace_page(
            &self.workspace(project).await?.artifacts,
            limit,
            before,
            |a| &a.id,
        ))
    }
    async fn workspace_checkpoints(
        &self,
        project: &str,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<crate::model::WorkspaceSnapshot>> {
        Ok(crate::model::workspace_page(
            &self.workspace(project).await?.snapshots,
            limit,
            before,
            |a| &a.id,
        ))
    }
    async fn workspace(&self, project: &str) -> CoreResult<crate::model::WorkspaceHistory>;
    /// Reserve a unique number without publishing an artifact. A failed or
    /// interrupted admission can leave a gap; numbers are never reused.
    async fn reserve_workspace_file_version(
        &self,
        project: &str,
        path: &str,
        visible_version: u32,
    ) -> CoreResult<u32>;
    /// Atomic revision CAS, including creation at expected revision zero.
    async fn save_workspace(
        &self,
        history: &crate::model::WorkspaceHistory,
        expected: u64,
    ) -> CoreResult<()>;
    async fn run_count(&self, owner: &PersonId, since: DateTime<Utc>) -> CoreResult<u64>;
    async fn project(&self, id: &str) -> CoreResult<Option<ResearchProject>>;
    async fn insert_project(&self, p: &ResearchProject) -> CoreResult<()>;
    async fn replace_project(&self, p: &ResearchProject, expected: u64) -> CoreResult<()>;
    async fn projects(
        &self,
        person: &PersonId,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<ResearchProject>>;
    async fn run(&self, id: &str) -> CoreResult<Option<ExplorationRun>>;
    async fn run_request(&self, project: &str, key: &str) -> CoreResult<Option<ExplorationRun>>;
    async fn insert_run(&self, r: &ExplorationRun) -> CoreResult<()>;
    async fn replace_run(&self, r: &ExplorationRun, expected: u64) -> CoreResult<()>;
    async fn runs(
        &self,
        project: &str,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<ExplorationRun>>;
    async fn pending_runs(
        &self,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<ExplorationRun>>;
    async fn release(&self, id: &str) -> CoreResult<Option<PreprintRelease>>;
    async fn release_request(&self, paper: &str, key: &str) -> CoreResult<Option<PreprintRelease>>;
    async fn insert_release(&self, r: &PreprintRelease) -> CoreResult<()>;
    async fn releases(
        &self,
        paper: Option<&str>,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<PreprintRelease>>;
}

use crate::model::{ExplorationRun, PreprintRelease, ResearchProject};
