//! GitHub supplies the facts below. The gate uses these predicates both to
//! select records from the provider response and to authorize a formal run.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct SourceRun {
    pub fork: u64,
    pub run_repo: u64,
    pub head_repo: u64,
    pub same_head: bool,
    pub same_branch: bool,
    pub same_workflow: bool,
    pub push_or_dispatch: bool,
}

impl SourceRun {
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures result == (self.run_repo == self.fork && self.head_repo == self.fork
            && self.same_head && self.same_branch && self.same_workflow && self.push_or_dispatch)))]
    pub fn matches(&self) -> bool {
        self.run_repo == self.fork
            && self.head_repo == self.fork
            && self.same_head
            && self.same_branch
            && self.same_workflow
            && self.push_or_dispatch
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Job {
    pub expected_run: u64,
    pub actual_run: u64,
    pub expected_attempt: u64,
    pub actual_attempt: u64,
    pub same_head: bool,
    pub named_precheck: bool,
    pub completed: bool,
    pub success: bool,
    pub current_base_step_passed: bool,
}

impl Job {
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures result == (self.expected_run == self.actual_run &&
            self.expected_attempt == self.actual_attempt && self.same_head && self.named_precheck
            && self.completed && self.success && self.current_base_step_passed)))]
    pub fn matches(&self) -> bool {
        self.expected_run == self.actual_run
            && self.expected_attempt == self.actual_attempt
            && self.same_head
            && self.named_precheck
            && self.completed
            && self.success
            && self.current_base_step_passed
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result == (same_base_marker && completed && success)))]
pub fn base_step_passed(same_base_marker: bool, completed: bool, success: bool) -> bool {
    same_base_marker && completed && success
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum PrAction {
    Opened,
    Reopened,
    Edited,
    Other,
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result == (!(action is Edited) || added_matching_link)))]
pub fn recovery_allowed(action: &PrAction, added_matching_link: bool) -> bool {
    !matches!(action, PrAction::Edited) || added_matching_link
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result == (open && base_repo == topic && source_repo != base_repo)))]
pub fn external_pr(open: bool, topic: u64, base_repo: u64, source_repo: u64) -> bool {
    open && base_repo == topic && source_repo != base_repo
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Evidence {
    pub external_open_pr: bool,
    pub recovery_allowed: bool,
    pub selected_source_run: bool,
    pub run_completed: bool,
    pub run_succeeded: bool,
    pub trusted_workflow_bytes: bool,
    pub matching_job: bool,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Dispatch {
    pub start: bool,
    pub reuse: bool,
}

impl Evidence {
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures
            result.start == (self.external_open_pr && self.recovery_allowed && self.selected_source_run
                && self.run_completed && self.run_succeeded && self.trusted_workflow_bytes
                && self.matching_job && !previous_formal),
            result.reuse == (self.external_open_pr && self.recovery_allowed && self.selected_source_run
                && self.run_completed && self.run_succeeded && self.trusted_workflow_bytes
                && self.matching_job && previous_formal),
            !(result.start && result.reuse),
    ))]
    pub fn dispatch(&self, previous_formal: bool) -> Dispatch {
        let verified = self.external_open_pr
            && self.recovery_allowed
            && self.selected_source_run
            && self.run_completed
            && self.run_succeeded
            && self.trusted_workflow_bytes
            && self.matching_job;
        Dispatch {
            start: verified && !previous_formal,
            reuse: verified && previous_formal,
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result == (run_active || (run_completed && run_success && check_completed && check_success))))]
pub fn reusable_run(
    run_active: bool,
    run_completed: bool,
    run_success: bool,
    check_completed: bool,
    check_success: bool,
) -> bool {
    run_active || (run_completed && run_success && check_completed && check_success)
}
