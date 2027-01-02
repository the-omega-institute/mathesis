//! Application services: the complete set of operations any interface may
//! project. Authorization is decided here, never in an interface.

mod onprem;
pub use onprem::*;
mod callable;
pub use callable::*;
mod cma;
mod deposits;
mod explanations;
mod formalization_directory;
mod processing;
pub use formalization_directory::{FormalizationOpportunity, FormalizationQuery};
mod donations;
mod error_reports;
mod finding_responses;
mod formalization;
mod knowledge;
mod lean_statements;
mod manuscripts;
mod materials;
mod problem_library;
mod shared_requests;
pub use problem_library::*;
mod paper_research;
mod paper_targets;
mod prepared_targets;
mod source_readings;
pub use prepared_targets::{
    PreparedPaperSource, PreparedTargetFingerprint, PreparedTargetsExport, PreparedTargetsQuery,
    PreparedTargetsSync, PropositionCatalog, PropositionData, PropositionPacket, PropositionTask,
};
mod papers;
pub use paper_research::{PaperRequest, PaperResearch, ResearchResult};
mod preparation;
pub use manuscripts::ManuscriptReceipt;
mod people;
mod records;
mod referee;
mod research;
mod review;
mod review_report;
pub use review_report::ReviewReport;
mod proof_contributions;
mod solving;
pub use proof_contributions::{CheckedContribution, ResultUse};
mod formalization_control;
pub use formalization_control::FormalizationWork;
mod verification_bundle;
pub use verification_bundle::VerificationBundle;
mod tasks;

use std::{collections::BTreeSet, sync::Arc};

pub use papers::{MAX_UPLOAD_BYTES, PaperFile, SubmissionScope, Upload};
pub use records::{ConjectureSummary, PaperSummary, PublicClaim, PublicPaper};
pub use referee::InterruptedReview;
pub use review::FiledBy;
pub use tasks::{MAX_ACTIVE_LEASES, Reconciliation, TaskContext, TaskGeneration};

use crate::{
    CoreError, CoreResult,
    ids::{PersonId, SubmissionId},
    model::{Caller, PaperCreditIdentities, Role, Submission},
    policy::Policy,
    ports::Ports,
};

pub const MAX_PAGE: u32 = 100;

pub struct App {
    pub(crate) ports: Ports,
    pub(crate) policy: Policy,
    pub(crate) attempts_per_day: usize,
    /// Subjects granted Admin on sign-in, from deployment configuration.
    pub(crate) bootstrap_admins: BTreeSet<PersonId>,
    /// Explicit venue preparation accounts; independent of administrative roles.
    internal_accounts: BTreeSet<PersonId>,
    onprem: bool,
    /// Operator-verified GitHub numeric account IDs bound to existing entrant IDs.
    paper_credit_identities: PaperCreditIdentities,
    paper_credit_excluded_logins: BTreeSet<String>,
}

impl App {
    pub fn new(ports: Ports, policy: Policy, bootstrap_admins: BTreeSet<PersonId>) -> Arc<Self> {
        Arc::new(Self {
            ports,
            policy,
            attempts_per_day: 20,
            bootstrap_admins,
            internal_accounts: BTreeSet::new(),
            onprem: false,
            paper_credit_identities: PaperCreditIdentities::default(),
            paper_credit_excluded_logins: BTreeSet::new(),
        })
    }

    pub fn with_attempt_limit(
        ports: Ports,
        policy: Policy,
        admins: BTreeSet<PersonId>,
        limit: usize,
    ) -> Arc<Self> {
        Self::with_internal_accounts(ports, policy, admins, limit, BTreeSet::new())
    }

    pub fn with_internal_accounts(
        ports: Ports,
        policy: Policy,
        admins: BTreeSet<PersonId>,
        limit: usize,
        internal_accounts: BTreeSet<PersonId>,
    ) -> Arc<Self> {
        Self::with_paper_credit_identities(
            ports,
            policy,
            admins,
            limit,
            internal_accounts,
            PaperCreditIdentities::default(),
            BTreeSet::new(),
        )
    }

    pub fn with_paper_credit_identities(
        ports: Ports,
        policy: Policy,
        admins: BTreeSet<PersonId>,
        limit: usize,
        internal_accounts: BTreeSet<PersonId>,
        paper_credit_identities: PaperCreditIdentities,
        paper_credit_excluded_logins: BTreeSet<String>,
    ) -> Arc<Self> {
        Arc::new(Self {
            ports,
            policy,
            bootstrap_admins: admins,
            attempts_per_day: limit.max(1),
            internal_accounts,
            onprem: false,
            paper_credit_identities,
            paper_credit_excluded_logins,
        })
    }

    pub fn is_internal_account(&self, person: &PersonId) -> bool {
        self.internal_accounts.contains(person)
    }

    pub fn policy(&self) -> &Policy {
        &self.policy
    }

    /// Editors, reviewers and admins see every paper under review.
    pub(crate) fn is_staff(caller: &Caller) -> bool {
        [Role::Editor, Role::Reviewer, Role::Admin]
            .iter()
            .any(|r| caller.has(*r))
    }

    pub(crate) async fn load(&self, id: &SubmissionId) -> CoreResult<Submission> {
        self.ports
            .submissions
            .get(id)
            .await?
            .ok_or_else(|| CoreError::not_found("paper", id.as_str()))
    }

    /// Store `submission` over the revision it was read at.
    pub(crate) async fn save(&self, submission: &mut Submission) -> CoreResult<()> {
        let expected = submission.revision;
        submission.updated_at = self.ports.clock.now();
        submission.revision = expected + 1;
        self.ports.submissions.replace(submission, expected).await
    }
}

pub(crate) fn clamp(limit: Option<u32>) -> u32 {
    limit.unwrap_or(25).clamp(1, MAX_PAGE)
}

#[cfg(test)]
mod tests;

mod computation;

mod bindings;

mod feedback;

mod research_graph;
pub use research_graph::*;

mod collected;
mod collected_problems;
mod collected_proofs;
pub mod resolution;
pub use collected::{CollectionReceipt, PublicCollectedPaper};
pub use collected_problems::{
    CollectedProblemReceipt, PublicCuratedProblem, PublicCuratedTarget, PublicTargetState,
};
pub use collected_proofs::CollectedProofView;

mod exploration;
mod workspace;
mod workspace_runtime;
pub use exploration::{exploration_authorized, exploration_job_id, passive_media_type};

mod repository_access;

mod preprint_archive;

mod preprint_preparation;

mod lean4human_results;
