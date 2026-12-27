//! Domain aggregates. Every aggregate with a lifecycle carries a `revision`
//! used for optimistic concurrency; stores must reject a write whose expected
//! revision is not the stored one.

mod author_name;
pub(crate) mod claim;
mod cma;
mod common;
mod conjecture;
mod coverage;
mod deposit;
mod donation;
mod endorsement;
mod formalization;
mod manuscript;
mod methodology;
mod paper;
pub mod paper_origin;
mod paper_targets;
mod prepared_targets;
pub use paper_origin::*;
pub use prepared_targets::*;
mod person;
mod record;
pub use deposit::*;
pub mod referee;
mod review;
mod search;
mod solving;
mod task;

pub use author_name::*;
pub use claim::*;
pub use cma::*;
pub use common::*;
pub use conjecture::*;
pub use coverage::*;
pub use donation::*;
pub use endorsement::*;
pub use formalization::*;
pub use manuscript::*;
pub use methodology::*;
pub use paper::*;
pub use paper_targets::*;
pub use person::*;
pub use record::*;
pub use referee::{
    Advice, AdviceValue, AgentStep, AgentStepUpdate, AuditedClaim, AuditedConcern, ConcernStatus,
    Correctness, Effort, Evidence as ImprovementEvidence, Feasibility, FeedbackLetter,
    FindingResponse, FormalAttempt, FormalProbe, FormalProbeView, FormalizationCandidate,
    Improvement, ImprovementKind, LetterDraft, MAX_LETTER_CHARS, NewFindingResponse, NewLetter,
    ProbeOutcome, ProbeOutcomeView, Recommendation, RefereeAudit, RefereeBackend, RefereeClaim,
    RefereeConcern, RefereeFile, RefereeReport, RefereeRound, RefereeRoundView, RefereeView,
    ResearchSuggestion, ResponseAssessment, ResponseDisposition, ReviewEvidenceReference,
    ReviewInterruption, ReviewSummary, RoundProgress, RoundUpdate, Severity, StageProgress, Step,
    StepState, TargetPriorWork, TargetPriorWorkVerdict, WeakestPoint,
};
pub use review::*;
pub use search::*;
pub use solving::*;
pub use task::*;

mod error_report;
pub use error_report::*;

mod project;
pub use project::*;

mod attachment;
pub use attachment::*;

mod computation;
pub use computation::*;

mod research;
pub use research::*;

mod knowledge_capabilities;
pub use knowledge_capabilities::*;

mod binding;
pub use binding::*;

mod feedback;
pub use feedback::*;

mod provenance;
pub use provenance::*;

mod problem;
pub use problem::*;

mod bibliography;
pub use bibliography::*;

mod explanation;
pub use explanation::*;

mod collected;
pub use collected::*;

mod collected_problem;
pub use collected_problem::*;

mod materials;
pub use materials::*;
pub mod shared_proof_origin;
pub use shared_proof_origin::*;
mod shared_requests;
pub use shared_requests::*;
mod source_reading;
pub use source_reading::*;

mod exploration;
pub use exploration::*;

mod preprint_archive;
pub use preprint_archive::*;
mod workspace;
pub use workspace::*;

mod preprint_preparation;
pub use preprint_preparation::*;

mod lean4human_results;
pub use lean4human_results::*;
