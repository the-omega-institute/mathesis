//! Decisions shared by paper planning, compiler receipt checks and publication.
//! The adapters supply checked Git objects, hashes and provider observations.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (matches || (!supported && gap))))]
pub(crate) fn audit_verdict(supported: bool, matches: bool, gap: bool) -> bool {
    matches || (!supported && gap)
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (trimmed_bytes >= 30 && reviewed)))]
pub(crate) fn audit_reason(trimmed_bytes: usize, reviewed: bool) -> bool {
    trimmed_bytes >= 30 && reviewed
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (bytes >= 100)))]
pub(crate) fn audit_completeness(bytes: usize) -> bool {
    bytes >= 100
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn lower_hex(byte: u8) -> bool {
    0x30 <= byte <= 0x39 || 0x61 <= byte <= 0x66
}

pub(crate) open spec fn sha256_bytes(bytes: &[u8]) -> bool {
    bytes.len() == 64 && forall|i: int| 0 <= i < bytes.len() ==> #[trigger] lower_hex(bytes@[i])
}
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == sha256_bytes(bytes)))]
pub(crate) fn hex_digest(bytes: &[u8]) -> bool {
    if bytes.len() != 64 {
        return false;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(invariant
        bytes.len() == 64, i <= bytes.len(),
        forall|j: int| 0 <= j < i ==> #[trigger] lower_hex(bytes@[j]),
        decreases bytes.len() - i,
    ))]
    while i < bytes.len() {
        let byte = bytes[i];
        if !((0x30..=0x39).contains(&byte) || (0x61..=0x66).contains(&byte)) {
            #[cfg(verus_keep_ghost)]
            proof! { assert(!lower_hex(bytes@[i as int])); }
            return false;
        }
        i += 1;
    }
    true
}

/// Called after matching the environment and stripping the registered package prefix.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (!duplicate && match suffix {
    Some(bytes) => sha256_bytes(bytes),
    None => false,
})))]
pub(crate) fn base_image_pin(duplicate: bool, suffix: Option<&[u8]>) -> bool {
    match suffix {
        Some(bytes) => !duplicate && hex_digest(bytes),
        None => false,
    }
}

/// Each activity must match the actor authorized for this publication step.
#[cfg_attr(verus_keep_ghost, verus_spec(accepted => ensures
    accepted == (same_app_and_branch && if first { creation_from_zero } else { push_from_previous }),
))]
pub(crate) fn source_publication_activity(
    first: bool,
    same_app_and_branch: bool,
    creation_from_zero: bool,
    push_from_previous: bool,
) -> bool {
    same_app_and_branch
        && if first {
            creation_from_zero
        } else {
            push_from_previous
        }
}

/// Each push must introduce exactly the commit signed by the expected publisher.
#[cfg_attr(verus_keep_ghost, verus_spec(accepted => ensures
    accepted == (exact_sha && single_parent_matches && verified && bot_author
        && publisher_id > 0 && author_id == Some(publisher_id)),
))]
pub(crate) fn source_publication_commit(
    publisher_id: u64,
    author_id: Option<u64>,
    bot_author: bool,
    verified: bool,
    exact_sha: bool,
    single_parent_matches: bool,
) -> bool {
    exact_sha
        && single_parent_matches
        && verified
        && bot_author
        && publisher_id > 0
        && author_id == Some(publisher_id)
}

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

/// The first solution can include a note. Once a solution lands, a note
/// must leave that entire proof project unchanged.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (targets == 1 && updates && current &&
        ((proof_changes && !preserved_solution) || (!proof_changes && preserved_solution))),
))]
pub(crate) fn note_allowed(
    targets: usize,
    updates: bool,
    current: bool,
    proof_changes: bool,
    preserved_solution: bool,
) -> bool {
    targets == 1 && updates && current && proof_changes != preserved_solution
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

#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) enum CompilerReceipt {
    Mismatched,
    Rejected,
    Verified,
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (status is Verified && same_direction),
))]
pub(crate) fn confirms_direction(status: CompilerReceipt, same_direction: bool) -> bool {
    matches!(status, CompilerReceipt::Verified) && same_direction
}

// A failed Comparator can issue a bound rejection without a successful kernel check.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    (r is Rejected) == (expected.target@ == reported.target@ && expected.solution@ == reported.solution@
        && expected.toolchain@ == reported.toolchain@ && !conclusive),
    (r is Verified) == (expected.target@ == reported.target@ && expected.solution@ == reported.solution@
        && expected.toolchain@ == reported.toolchain@ && conclusive && standard_axioms && kernel),
))]
pub(crate) fn compiler_receipt(
    expected: ProofInputs<'_>,
    reported: ProofInputs<'_>,
    conclusive: bool,
    standard_axioms: bool,
    kernel: bool,
) -> CompilerReceipt {
    if !expected.target.eq(reported.target)
        || !expected.solution.eq(reported.solution)
        || !expected.toolchain.eq(reported.toolchain)
    {
        CompilerReceipt::Mismatched
    } else if !conclusive {
        CompilerReceipt::Rejected
    } else if standard_axioms && kernel {
        CompilerReceipt::Verified
    } else {
        CompilerReceipt::Mismatched
    }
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

/// Only the registered fork may differ from the repository that ran the job.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct RecoveryOrigin {
    pub topic: u64,
    pub head: u64,
    pub fork: bool,
    pub pull_head: Option<u64>,
    pub run_topic: Option<u64>,
    pub run_head: Option<u64>,
    pub zip_topic: Option<u64>,
    pub zip_head: Option<u64>,
    pub association_count: usize,
    pub association_matches: bool,
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (p.topic > 0 && p.head > 0 && (p.fork == (p.topic != p.head))
        && p.pull_head == Some(p.head) && p.run_head == Some(p.head)
        && p.zip_head == Some(p.head) && p.run_topic == Some(p.topic)
        && p.zip_topic == Some(p.topic)
        && (p.association_count == 0 || (p.association_count == 1 && p.association_matches))),
))]
pub(crate) fn recovery_origin(p: RecoveryOrigin) -> bool {
    p.topic > 0
        && p.head > 0
        && p.fork == (p.topic != p.head)
        && p.pull_head == Some(p.head)
        && p.run_head == Some(p.head)
        && p.zip_head == Some(p.head)
        && p.run_topic == Some(p.topic)
        && p.zip_topic == Some(p.topic)
        && (p.association_count == 0 || (p.association_count == 1 && p.association_matches))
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
        && expected.input_digest@ == received.input_digest@ && kind && source),
))]
pub(crate) fn same_contribution(
    expected: ReceiptOrigin<'_>,
    received: ReceiptOrigin<'_>,
    schema: bool,
    kind: bool,
    source: bool,
) -> bool {
    schema
        && expected.target.eq(received.target)
        && expected.input_digest.eq(received.input_digest)
        && expected.identity_digest.eq(received.identity_digest)
        && kind
        && source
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
