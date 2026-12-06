#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "src/paper/policy.rs"]
mod paper_policy;
#[path = "fork-gate/src/policy.rs"]
mod gate;

use gate::{Evidence, Job, PrAction, SourceRun};
use vstd::prelude::*;

verus! {

// The same run may be referenced by either PR event with arbitrary body text.
// Only an edited event consults the extracted link; Actions supplies the action.
fn open_and_reopen_with_current_proof(link: bool, previous: bool) {
    let open = gate::recovery_allowed(&PrAction::Opened, link);
    let reopen = gate::recovery_allowed(&PrAction::Reopened, link);
    assert(open && reopen);
    let source = SourceRun {
        fork: 8, run_repo: 8, head_repo: 8, same_head: true, same_branch: true,
        same_workflow: true, push_or_dispatch: true,
    };
    let job = Job {
        expected_run: 23, actual_run: 23, expected_attempt: 2, actual_attempt: 2,
        same_head: true, named_precheck: true, completed: true, success: true,
        current_base_step_passed: gate::base_step_passed(true, true, true),
    };
    let decision = Evidence {
        external_open_pr: gate::external_pr(true, 5, 5, 8), recovery_allowed: reopen,
        selected_source_run: source.matches(), run_completed: true, run_succeeded: true,
        trusted_workflow_bytes: true, matching_job: job.matches(),
    }.dispatch(previous);
    assert(decision.start == !previous);
    assert(decision.reuse == previous);
}

// The base/attempt mismatch alone blocks both dispatch and reuse, including
// when all other provider observations or an earlier run happen to be green.
fn stale_attempt_or_base(input: Job, pr: bool, recovery: bool, source: bool,
                         done: bool, green: bool, bytes: bool, previous: bool)
    requires input.expected_attempt != input.actual_attempt || !input.current_base_step_passed,
{
    let decision = Evidence {
        external_open_pr: pr, recovery_allowed: recovery, selected_source_run: source,
        run_completed: done, run_succeeded: green, trusted_workflow_bytes: bytes,
        matching_job: input.matches(),
    }.dispatch(previous);
    assert(!decision.start && !decision.reuse);
}

}
