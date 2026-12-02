# Formalization delivery to Lean4Human

Proposed integration design for review. The current Mathesis contracts in
§§12, 17, 18, 28, 29, 35 and 36 continue to govern existing operations until
both venues adopt and validate the delivery interface.

## Responsibility and scope

Mathesis owns manuscript collection, versioning, mathematical review, source
preparation, correspondence audit, publication records and paper reading.
Lean4Human owns the public participation route for delivered waiting targets,
its permanent problem numbers, individual generated proof repositories,
contribution workflow, and the proof outcomes it accepts. Its prover template
uses the existing native Mathesis proof harness. The same exact proposition
and independently checked receipt can support both a paper reading and a
Lean4Human contribution record through authenticated references to the original
evidence.

Begin with a source-bound, independently audited waiting formalization of a
written result. Extend the delivery scope to open questions once the receiving
venue supports the required outcome semantics. A public collected paper alone
supplies neither a complete proposition nor authority to export unpublished
review material. Resolve the current publication visibility, source licence,
author/owner authorization and exact target correspondence using the existing
venue rules. Preserve original authorship, cited results and contributor
attribution. The original source audit remains the authority for source
correspondence, and the destination repository's owner admission and actual
pinned elaboration must bind its own repository and target identity.

## Immutable task package

Generate a package from the native source preparation inventory and its
original per-target proposal and independent audit. §36 defines their exact
byte and source correspondence checks. The proposed package includes the
following fields and artifacts. A receiving contract can choose its own wire
encoding once both sides agree on these identities.

| Field | Required binding |
|---|---|
| Source identity | Producer Mathesis, stable work/record ID, exact public source version, claims revision where applicable, existing claim ID or curated stable target ID, and source kind. Preserve the original canonical shared request number and its exact source/target digests if a validated alias exists. |
| Provenance | Original manuscript URL, exact archive SHA-256, source member path, member SHA-256, immutable source/registry revision, exact locator and bound source excerpts. Include the full necessary source member or authorised immutable retrieval reference. |
| Mathematical task | Title and complete readable statement, definitions, domains, all quantifiers, assumptions, conclusion, equality and boundary cases, nonvacuity, prerequisites and the specific mathematical use. Preserve both language readings where available. |
| Credit | Original authors, problem attribution, relevant work and prior proof references, licences and any verified contribution identities. |
| Fixed Lean proposition | Complete verbatim `Target.lean`, its digest, explicit Lean/Mathlib/library environment and dependency locks, source checker revision, original target kind and exact target ID. |
| Preparation and admission | Original proposal and independent audit digests, producer/auditor operation identities, original registry, source/version/target binding, and authenticated owner admission and elaboration evidence when present. Retain the exact proposal/audit bytes at their authorized origin and include transferable evidence or an authorized immutable retrieval reference. Include original non-results and outstanding compatibility requirements accurately. |

The complete mathematical task retains the source-supported claim. If a source
requires missing definitions or multiple inaccessible members, preparation keeps
the gap explicit. Source-covered results and aliases reuse original identities.
A target revision pins the corrected source and content and retains the previous
identity and receipts. A provider receipt can enter history only after the
existing verification and admission requirements for its exact input.

Transport the task package only when its contents are authorised for the public
destination. Private referee reports and author-only evidence remain under their
existing access policy. The publication licence and original attribution travel
with exportable source content. Reuse currently available permissions and
source/version fences from §17 and §18 where applicable.

## Durable delivery and receiving identity

A future accepted contract must give the receiver a unique external identity
for `(producer, work, source version, claims revision when applicable, claim or
target ID)` and allow exact lookup and replay. The frozen package has a
deterministic versioned SHA-256 request digest binding all exact artifacts and
environment pins. Record the
request and its digest before the first external effect. Repeating an exact
request returns the existing destination identity and receipt. Different
payloads under the same admitted identity conflict. A subsequent correction
uses a new explicit revision linked to the previous one. The receiver must
preserve the previous original references and confirm its current target state.

Persist the accepted mapping of the external identity and digest to the
Lean4Human permanent problem number, provider repository ID and current URL,
protected default branch/baseline revision, native target ID and digest,
receiving environment, and admission/elaboration evidence. A remote rename is
navigation through authenticated repository identity and continuity, as in §36.
If a response is lost, recover by the same external identity/request digest
before permitting another repository creation. Keep the original operation and
unknown status until exact readback establishes its result.

Rust owns delivery intent, durable state, recovery and receipt validation under
the normal revision/lease fences. The existing manuscript delivery precedent in
§18 uses an immutable request digest, predecessor and exact retry receipt.
The future receiving interface must provide authenticated least-privilege
machine authority and readback of the external identity. The receiving venue's
existing administrator publication controls continue to govern approval and
initialisation. Delivery is disabled until the two-sided contract has an actual
implemented and tested consumer.

## State and projection

Keep preparation state, delivery state, mathematical outcome and library
integration evidence individually observable. The deliverable's current
milestones have the following meaning.

| Milestone | Required evidence |
|---|---|
| Awaiting downstream | Exact authorised task package retained locally, delivery queued or reconciliation pending. A still unknown delivery keeps its original operation key and error. |
| Accepted | Authenticated receiver has durably accepted the exact task identity and package digest. Readback distinguishes queued or ongoing preparation, failed initialization and ready. The public proof action requires the permanent problem and provider repository identities, exact owner admission and successful elaboration. |
| Verified | Independently verified outcome of the exact target, with original receipt, actual GitHub PR and head/base, environment, checker, run/attempt, kernel evidence and author. An independently verified negation resolves an open question as `disproved` or flags a written result as `source_conflict`. |
| Integrated | Optional separately observed upstream library admission with original declaration/source identity, precise ancestry and proof linkage. Integration is a separate milestone associated with the verified evidence. |

Archive prior mappings, deliveries and proofs append-only. A new source version
or withdrawal closes stale actions using the existing visibility and source
fences. The receiver must support notification and authenticated readback of
withdrawal or supersession of the exact delivered version, preserving permanent
problem identity and historical receipt references. A delayed result retains its
original source and target references and is eligible on a current reader only
under the applicable current evidence rule.
Never replace a successful original receipt because a later attempt fails or a
repository changes its public navigation name.

Mathesis readers retain their existing paper/claim IDs and exact-version
mathematics, and can link to the accepted Lean4Human problem and its public
proof action. Legacy routes and old contributions remain readable with original
GitHub URLs and receipts. A transferred exact target appears once in the
participation pool after a tested coordinated cutover. Existing shared-request
aliases, claims, open attempts, active leases and uncertain provider operations
must first reach a safe terminal or reconciled boundary, with their original
canonical request and attribution preserved. Receiving readiness and credit
must be established before replacing a live proof action.

Each accepted result refers back to the original independent receipt and
proof author, using the numeric GitHub identity and verified account binding
where available. Imported evidence and a port/replay of an already checked
proof leave the original proof's attribution and receipt intact. Existing
Mathesis competitive eligibility and shared-library credit remain governed by
§§5, 12, 29, 35 and 36. The receiving venue may display its own contribution
history. Any joint ranking must explicitly resolve duplicate credit by the
original evidence and the canonical claim mapping before enabling it. A
verified proof that already reserves a canonical request retains that
reservation when replayed in another venue, including while the corresponding
library admission is pending.

## Existing receiver and integration gap

Lean4Human dev `0ae00934b53cd35ef9c27e29e0fbcee541b39308` is the observed
receiver source. Its administrator creates a draft using `title`, `statement`,
`source`, `assumptions`, `leanStatement`, `leanInputKind`, `subjects` and
`references`. File mode retains full Lean bytes. Proposition mode wraps an
expression in a deterministic Mathlib module. The permanent number is reserved
on publishing a specific draft ID and revision, and recovery continues that
same draft's generated repository and initialization. The administrator
endpoints use a NyxID browser session and organisation admin role. The code
explicitly rejects machine bearer and delegated identity-token headers.
Creation assigns a new Mongo ObjectId each time. There is currently no external
producer/claim key or machine-authenticated idempotent creation/readback
contract. [Publishing interface](https://github.com/the-omega-institute/lean4human/blob/0ae00934b53cd35ef9c27e29e0fbcee541b39308/api/src/publishing.rs)
[Authorization](https://github.com/the-omega-institute/lean4human/blob/0ae00934b53cd35ef9c27e29e0fbcee541b39308/api/src/auth.rs)

The receiving verifier pins checker `55048672a6a06975ea8b588e2d4e93f374581cda`
and independent required workflow source `f5b1fd587d89d5092e2698ada59e0aab38637fac`
in its proof and target adapters. Original source packets bind repository,
claim and review scope. Copying a paper-owned Lean file into a generated repo
requires exact environment compatibility and destination-native admission with
original provenance. Existing paper targets may use other historical pins or
prepared libraries, and those require individual compatibility and verification.
[Target admission](https://github.com/the-omega-institute/lean4human/blob/0ae00934b53cd35ef9c27e29e0fbcee541b39308/api/src/provisioning/target.rs)
[Proof verification](https://github.com/the-omega-institute/lean4human/blob/0ae00934b53cd35ef9c27e29e0fbcee541b39308/api/src/proofs/receipt.rs)

Its public proof catalog admits the first checked `proved` receipt even on an
open PR. `disproved` remains a private inbox outcome and the public status stays
`unproved`. A receiver change or explicit jointly supported mapping is required
before delivering open questions that require public refutation, or using
those outcomes in Mathesis displays. The original evidence link, separate
library integration and credit policies must be preserved when comparing the
venues' contribution history. [Receipt contract](https://github.com/the-omega-institute/lean4human/blob/0ae00934b53cd35ef9c27e29e0fbcee541b39308/api/proofs.md)

Real example repositories have original positive and negative native proof
receipts. The initial production numbered problem and end-to-end external
fork PR attribution remain tracked in Lean4Human #11. Public catalog readback
on 2026-12-02 returned zero problems. [Example disproof](https://github.com/the-omega-institute/lean4human-prover-example-a008365/releases/tag/paper-proof-pr-4-bf0d8f8e5c27235e68877a78d4a7d2500accb6fd)
[Example proof](https://github.com/the-omega-institute/lean4human-prover-example-a008365-counterexample/releases/tag/paper-proof-pr-2-00e771ef69145c1ac29712c76ff76d143b51c760)
[Production pilot](https://github.com/the-omega-institute/lean4human/issues/11)

## Acceptance and migration order

1. Agree on the receiver's machine-authenticated external identity and exact
   package/receipt contract. Verify stable lookup, authorisation, repeated
   creation and publication, response loss, conflicts, version correction and
   failed/repeated webhook readback with the existing native code.
2. Compose one real authorised pending Mathesis target through the receiver's
   generated repository, exact source/Lean import, destination owner admission
   and independent elaboration. Read back the permanent problem, verify every
   original/cross-venue reference and show one public proof action.
3. Obtain a real independent fixed-target proof receipt. Verify presentation,
   duplicate delivery, later failure and original attribution on both venues.
   Exercise public refutation and library-integration distinctions before
   enabling those task classes.
4. Migrate waiting targets selectively after exact original scope and live
   operations reconcile. Preserve all historical IDs, source and receipt
   evidence. Apply the same source/current visibility fences to projected
   public actions and counts across the API, SDK and Web.
