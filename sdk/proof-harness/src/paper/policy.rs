//! Decisions shared by paper planning, compiler receipt checks and publication.
//! The adapters supply checked Git objects, hashes and provider observations.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) enum Contribution {
    Empty,
    StaleMaintenance,
    Maintenance,
    Proof,
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    (r is Empty) == (changed == 0),
    (r is Proof) == (changed > 0 && proof_path),
    (r is Maintenance) == (changed > 0 && !proof_path && current),
    (r is StaleMaintenance) == (changed > 0 && !proof_path && !current),
))]
pub(crate) fn contribution(changed: usize, proof_path: bool, current: bool) -> Contribution {
    if changed == 0 {
        Contribution::Empty
    } else if proof_path {
        Contribution::Proof
    } else if current {
        Contribution::Maintenance
    } else {
        Contribution::StaleMaintenance
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) enum SolutionUpdate {
    Verify,
    Preserved,
    Stale,
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    (r is Verify) == (!preserved_solution || (allow && current)),
    (r is Preserved) == (preserved_solution && !allow),
    (r is Stale) == (preserved_solution && allow && !current),
))]
pub(crate) fn solution_update(
    preserved_solution: bool,
    allow: bool,
    current: bool,
) -> SolutionUpdate {
    if preserved_solution && !allow {
        SolutionUpdate::Preserved
    } else if preserved_solution && !current {
        SolutionUpdate::Stale
    } else {
        SolutionUpdate::Verify
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (!preserved || (present && same_statement)),
))]
pub(crate) fn keeps_statement(preserved: bool, present: bool, same_statement: bool) -> bool {
    !preserved || (present && same_statement)
}

/// The compiler receipt and its independent kernel evidence must refer to
/// these exact original inputs. Cargo and Verus use String::eq on the same fields.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct ProofInputs<'a> {
    pub target: &'a String,
    pub solution: &'a String,
    pub toolchain: &'a String,
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (expected.target@ == reported.target@ && expected.solution@ == reported.solution@
        && expected.toolchain@ == reported.toolchain@ && conclusive && standard_axioms && kernel),
))]
pub(crate) fn compiler_receipt(
    expected: ProofInputs<'_>,
    reported: ProofInputs<'_>,
    conclusive: bool,
    standard_axioms: bool,
    kernel: bool,
) -> bool {
    expected.target.eq(reported.target)
        && expected.solution.eq(reported.solution)
        && expected.toolchain.eq(reported.toolchain)
        && conclusive
        && standard_axioms
        && kernel
}

/// Ordered pins in the formal compiler receipt must match every imported registry library.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct LibraryPin<'a> {
    pub name: &'a String,
    pub revision: &'a String,
    pub url: &'a Option<String>,
}
#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn same_pin(a: LibraryPin, b: LibraryPin) -> bool {
    &&& a.name@ == b.name@
    &&& a.revision@ == b.revision@
    &&& match (a.url, b.url) {
        (Some(x), Some(y)) => x@ == y@,
        (None, None) => true,
        _ => false,
    }
}
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == same_pin(*a,*b)))]
fn pin_matches(a: &LibraryPin, b: &LibraryPin) -> bool {
    a.name.eq(b.name)
        && a.revision.eq(b.revision)
        && match (a.url, b.url) {
            (Some(x), Some(y)) => x.eq(y),
            (None, None) => true,
            _ => false,
        }
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == match reported {
    None => expected.len() == 0,
    Some(pins) => expected.len() > 0 && expected.len() == pins.len()
        && forall|i:int| 0 <= i < expected.len() ==> #[trigger] same_pin(expected@[i],pins@[i]),
}))]
pub(crate) fn library_receipt(expected: &[LibraryPin], reported: Option<&[LibraryPin]>) -> bool {
    let Some(pins) = reported else {
        return expected.is_empty();
    };
    if expected.is_empty() || expected.len() != pins.len() {
        return false;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(invariant
        reported == Some(pins), 0 < expected.len(), i <= expected.len(), expected.len() == pins.len(),
        forall|k:int| 0 <= k < i ==> #[trigger] same_pin(expected@[k], pins@[k]),
        decreases expected.len()-i,
    ))]
    while i < expected.len() {
        if !pin_matches(&expected[i], &pins[i]) {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(!same_pin(expected@[i as int], pins@[i as int]));
            }
            return false;
        }
        i += 1;
    }
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(not(verus_keep_ghost), serde(rename_all = "kebab-case"))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Outcome {
    Proved,
    Disproved,
    SourceConflict,
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    (r == Some(Outcome::Proved)) == (proof && !disproof),
    (r == Some(Outcome::Disproved)) == (!proof && disproof && open_question),
    (r == Some(Outcome::SourceConflict)) == (!proof && disproof && !open_question),
    (r is None) == (proof == disproof),
))]
pub(crate) fn outcome(proof: bool, disproof: bool, open_question: bool) -> Option<Outcome> {
    match (proof, disproof) {
        (true, false) => Some(Outcome::Proved),
        (false, true) if open_question => Some(Outcome::Disproved),
        (false, true) => Some(Outcome::SourceConflict),
        _ => None,
    }
}

/// All identity and successful execution checks apply before opening an artifact.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Producer {
    pub workflow_id: Option<u64>,
    pub run_id: Option<u64>,
    pub observed_workflow: Option<u64>,
    pub pr_event: bool,
    pub exact_workflow_path: bool,
    pub repository: bool,
    pub success: bool,
    pub completed_if_required: bool,
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (p.workflow_id is Some && p.workflow_id.unwrap() > 0 && p.run_id is Some
        && p.run_id.unwrap() > 0 && p.workflow_id == p.observed_workflow && p.pr_event
        && p.exact_workflow_path && p.repository && p.success && p.completed_if_required),
))]
pub(crate) fn trusted_producer(p: Producer) -> bool {
    match (p.workflow_id, p.run_id, p.observed_workflow) {
        (Some(expected), Some(run), Some(observed)) => {
            expected > 0
                && run > 0
                && expected == observed
                && p.pr_event
                && p.exact_workflow_path
                && p.repository
                && p.success
                && p.completed_if_required
        }
        _ => false,
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) enum Publication {
    PublishAttempt,
    RecoverOriginal,
    KeepOriginal,
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    (r is PublishAttempt) == (candidate_run == Some(original_run) && candidate_attempt == Some(original_attempt)),
    (r is KeepOriginal) == (complete && (candidate_run != Some(original_run) || candidate_attempt != Some(original_attempt))),
    (r is RecoverOriginal) == (!complete && (candidate_run != Some(original_run) || candidate_attempt != Some(original_attempt))),
))]
pub(crate) fn existing_publication(
    candidate_run: Option<u64>,
    candidate_attempt: Option<u64>,
    original_run: u64,
    original_attempt: u64,
    complete: bool,
) -> Publication {
    let same_attempt = match (candidate_run, candidate_attempt) {
        (Some(id), Some(attempt)) => id == original_run && attempt == original_attempt,
        _ => false,
    };
    if same_attempt {
        Publication::PublishAttempt
    } else if complete {
        Publication::KeepOriginal
    } else {
        Publication::RecoverOriginal
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (!merged && enabled && !source_conflict && base_is_current),
))]
pub(crate) fn try_auto_merge(
    merged: bool,
    enabled: bool,
    source_conflict: bool,
    base_is_current: bool,
) -> bool {
    !merged && enabled && !source_conflict && base_is_current
}

/// The aggregate requires the original target, source, execution identity and
/// verifier input. A matching Lean statement alone cannot bind an author or PR.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct ReceiptOrigin<'a> {
    pub target: &'a String,
    pub input_digest: &'a String,
    pub identity_digest: &'a String,
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (schema && expected.target@ == received.target@
        && expected.identity_digest@ == received.identity_digest@
        && expected.input_digest@ == received.input_digest@ && kind && source && direction),
))]
pub(crate) fn same_contribution(
    expected: ReceiptOrigin<'_>,
    received: ReceiptOrigin<'_>,
    schema: bool,
    kind: bool,
    source: bool,
    direction: bool,
) -> bool {
    schema
        && expected.target.eq(received.target)
        && expected.input_digest.eq(received.input_digest)
        && expected.identity_digest.eq(received.identity_digest)
        && kind
        && source
        && direction
}

/// Both live publication and replay use this filter before trusting ZIP bytes.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (exact_name && unexpired && size is Some && size.unwrap() <= maximum),
))]
pub(crate) fn artifact_available(
    exact_name: bool,
    unexpired: bool,
    size: Option<u64>,
    maximum: u64,
) -> bool {
    exact_name
        && unexpired
        && match size {
            Some(n) => n <= maximum,
            None => false,
        }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct PaperArtifact {
    pub repository: bool,
    pub pr_number: bool,
    pub current_head: bool,
    pub contributor: bool,
    pub run_head: bool,
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (p.repository && p.pr_number && p.current_head && p.contributor && p.run_head),
))]
pub(crate) fn original_pr(p: PaperArtifact) -> bool {
    p.repository && p.pr_number && p.current_head && p.contributor && p.run_head
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (checker && branch && pr && artifact_run),
))]
pub(crate) fn original_execution(
    checker: bool,
    branch: bool,
    pr: bool,
    artifact_run: bool,
) -> bool {
    checker && branch && pr && artifact_run
}

/// The registry at the contributor's merge base must still describe the same
/// execution policy as the protected topic. File and source reads follow it.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct BasePolicy<'a> {
    pub checker: &'a String,
    pub auto_merge: bool,
    pub allow_updates: bool,
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (same_target && same_continuity && same_environment && before.checker@ == current.checker@
      && before.auto_merge == current.auto_merge && before.allow_updates == current.allow_updates),
))]
pub(crate) fn compatible_base(
    before: BasePolicy<'_>,
    current: BasePolicy<'_>,
    same_target: bool,
    same_continuity: bool,
    same_environment: bool,
) -> bool {
    same_target
        && same_continuity
        && same_environment
        && before.checker.eq(current.checker)
        && before.auto_merge == current.auto_merge
        && before.allow_updates == current.allow_updates
}
