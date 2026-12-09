# Research services delivery and integration

## Current scope, 2026-12-09

**The branch implements bounded report exploration and selected public preprints.
The requested durable, editable cloud research workspace is the next implementation
delta.** The current decisions and acceptance plan are in
[design §§13–19](RESEARCH_SERVICE_PLAN.md#workspace-delta).
They supersede historical adapter-unknown, undecided-public-default and new private
proof-engine guidance. The original R01–R12/C01–C12 rows and earlier review results
remain historical evidence; they have not been rewritten as new runtime passes.

Source baselines are Mathesis #261
`4e9322dd89fe51243dfafd134f6e02ddf3664d4d` and Catalog #213
`db5ee182dbd8085dea2bb9068f40a1c96bfeb24c`. Caller-reported status at research
intake: #261 open/mergeable; #213 open with conflicts against current main. No
mergeability refresh, merge, deployment or production enablement occurred in this
documentation assignment.

| Area | Source-supported current behavior | Remaining delivery / design decision |
|---|---|---|
| Start and contribute | One sentence creates a private project, without CMA, TeX, review or GitHub. Resource edits retain attribution | Add a minimal contextual contribution command for a teacher or the user's own AI: text, project/question/file context and retry key, with optional files/links. Current resource input still requires structured fields; project creation has no stable retry key |
| Durable research | Mongo/GridFS, resource revisions, leased Rust jobs, saved rounds and pinned provider progress exist | Add selected editable file versions, committed workspace manifests and capture/restore. Current project history is inline, capped at 2 MiB/500 resource revisions; it is not unlimited storage |
| Continuation | 1–5 rounds and 1–60 minutes; at most two useful prior runs and 512 KiB input, with context omissions recorded | Separate durable complete history from bounded model context and derived summaries; retain old originals and their question/input identity |
| Research evidence | Actual bounded Crossref metadata and admitted source-index queries precede the model | Full-text opening, calculations and Lean checks require their own actual evidence; model reports do not supply independent receipts |
| Files and recovery | Pinned CMA source and advertised API expose file tree/content/download/write/rename/delete, lifecycle and Responses v2 recovery | Disconnected response recovery reuses response/cursor; lost-sandbox recovery reconstructs only last committed selected files in a newly authorized environment. Neither events nor internal checkpoints prove portable full-sandbox restore |
| Completion | The current CMA carrier persists a terminal answer and then stops/deletes the agent before returning | A workspace capture must happen before cleanup. Add a durable capture outcome and checkpoint commit, preserving ordinary referee/advice/letter/report-only cleanup. No global long-lived-agent change |
| Authority and isolation | NyxID supplies human/service identity and service scopes; Mathesis Layer2 owns project ACL/revision; jobs fence progress by lease | Own-AI identity/owner linkage is not membership, payment or publishing authority. Recheck live scope/generation/lease; bind an expected project/run agent and isolated sandbox, not arbitrary IDs or an entire shared `/home`. Real two-project isolation and revocation remain untested |
| Publication | Owner cookie sessions select exact immutable preprint contents and rights/license; Catalog has actual repo creation, Git CAS and numeric permission readback | Private by default is now decided. An AI may prepare under its ACL; it cannot publish under current bearer rules. Only the exact authorized public package can go to GitHub/archive/L4H |
| Repo and DOI | One continuing public `paper-<project-uuid>` repository retains releases and unrelated drafts; the accepted-paper Zenodo producer has durable intents and version lineage | Preprint publishing does not register DOI. Add separate preprint manuscript eligibility, exact permanent-archive consent, package hashes and sidecar/lineage. Preserve immutable version DOIs plus one owned concept lineage; do not weaken accepted-WP eligibility or issue DOI for every commit |
| Targets and proofs | Catalog already has source preparation and a separate L4H source-delivery adapter with request identity and original receiver receipt | Mathesis prepares source-bound targets/data; L4H owns new proof participation, verification/admission and credit. Add preprint eligibility/mapping and an exact release/target-bound result consumer. Existing private submission obligations and historical verifier routes remain unchanged |

The source-pinned capability map, observed tool failures and candidate decisions
are in [design §14](RESEARCH_SERVICE_PLAN.md#workspace-evidence).
Casbin 2.20.0 is available; inspected manifests do not establish current adoption,
and Mongo adapter compatibility is unverified. Stateright is optional model
verification, while statig/smlang provide state notation, not durable queues.
Chrono worktree/runner/judge tools serve actual Git/process/check consumers; none
replaces the research database or CMA. Summer 0.7.2 and its official SpringBoot-style
Axum/sqlx/SeaORM README were found, but identification with “summerst” and Chrono
adoption remain unconfirmed. Existing Axum composition gives no reason to force a
framework migration. No dependency was added. Existing sorted-key serde release
digests must not silently change to `serde_jcs`.

## Next finite implementation and acceptance

[D1–D7 in design §19](RESEARCH_SERVICE_PLAN.md#workspace-acceptance)
are the implementation order and falsifiable scenarios, all **unperformed runtime
checks** in this assignment:

1. Add private contextual contributions and missing create-command idempotency;
   reject same-key/different-body retries, preserve concurrent edits and enforce
   teacher/AI role limits through the same Layer2 API/CLI/MCP operations.
2. Page immutable history and file versions through existing Mongo/GridFS with a
   compatible inline migration; retain old hashes/attribution and bound model
   context separately from stored history.
3. Capture selected CMA files before cleanup, persist snapshot/outcome under the
   current lease, and recover each crash boundary without duplicate artifacts;
   preserve ordinary review cleanup with no new file calls.
4. Exercise real response reconnect, unknown creation, selected-file restoration
   after sandbox loss, cross-project isolation and revocation. A schema response
   is insufficient evidence for these operations.
5. Extend Catalog's existing path for preprint archive eligibility/consent and
   immutable DOI/concept lineage; verify injected unknown-create/new-version
   recovery before any separately authorized real registry action.
6. Extend source preparation and the existing L4H delivery/result readback for an
   exact public release. Preserve original proof, author and credit receipts;
   reject mismatched identities/digests/environment and late-result promotion.
7. Complete old submission/review/archive/verifier/digest compatibility and native
   package gates as each runtime area changes; integrate Catalog's actual source
   pin and conflicts without altering shared CI or downstream-owned systems.

No runtime source, dependencies, infra, provider execution, grant, public release,
DOI registration or deployment changed in this delivery. The delegated author did
not commit or push; subsequent review recording and authorized PR preservation
belong to the caller. Documentation checks cover local links, unchanged historical
R/C rows and whitespace only; they establish no production recovery, tenant
isolation, quota, throughput, DOI or proof correctness. The fresh independent
architecture/quality/tests triplet has **three approve results** for the frozen
design candidate, with the two future-acceptance advisories and actual carrier
references in [the review record](RESEARCH_SERVICE_DESIGN_REVIEW.md). These are
new design reviews; neither they nor the earlier approvals below certify runtime.

## Historical delivery record, 2026-12-08

The following text and verification claims describe the earlier implementation.
They are retained with their original baseline and have not been rerun here.

Updated 2026-12-08. This branch now implements independent exploration and preprints
on `develop` baseline `f0c88c658fb3cb16df4702fd03a051cd5d419c7e`.
The original checkout and other upgrade work remain separate. The historical
prototype is retained in Git ancestry; its conflicting submission-bound research
API was not carried over the current research-obligation API.

## Delivered code

- `/explore` accepts one sentence and optional media without a manuscript or TeX.
  Private projects retain question history, attributed resource revisions and
  viewer/contributor/editor memberships. Owners control execution and release.
- Durable exploration uses the existing leased Rust queue and CMA carrier.
  Requests pin exact inputs, earlier findings, processing authorization, provider
  workspace, idempotency key, deadline and round count. Restart reuses uncertain
  remote operations; stopping revokes new work. New explicit requests continue
  from saved findings without rewriting their original question or evidence.
- The worker actually searches bounded Crossref metadata and the admitted
  formalization index. Saved results identify query, observation time, response
  digest and source pin. Missing search remains a gap. Media is saved/previewed;
  automatic OCR, transcription and video interpretation are not implemented.
- Owner browser sessions can publish independent immutable preprints: ordered
  authors, abstract, exact selected resources/rounds, rights confirmation, license,
  server publication time, source version, citation and canonical SHA-256.
  Selected rounds carry citation metadata and formalization identities, excluding
  external abstracts/source excerpts. Unselected project material stays private.
- Verified NyxID browser sign-in can bind a numeric GitHub identity through the
  existing GitHub connection. Ordinary profile names cannot confer access.
  Owners select maintainers from verified project editors or linked paper authors.
  Live binding/membership is rechecked; old authorized IDs remain available for
  revocation. Public permission plans expose no private manuscript or review.
- The catalog SDK snapshots all public releases, verifies manifests/media and
  emits one public repository per project/paper, retaining every exact version.
  Its preprint pages and material links join the existing generated hash inventory.
  The existing catalog publisher implements actual GitHub creation, Git CAS sync,
  permission/invitation readback and revocation. It preserves unrelated drafts and
  existing branch rules; no second publisher credential store enters the server.
- REST/OpenAPI, Chinese/English web, CLI and MCP share Layer 2 operations.
  The existing submission, private review, accepted-record and proof-credit
  workflows retain their established authorization and evidence rules.

## Requirements and evidence

The original [R01–R12 and C01–C12](RESEARCH_SERVICE_REQUIREMENTS.md) remain the
requirements baseline. The following describes the current implementation.

| Requirements | Implementation | Relevant verification |
|---|---|---|
| R01, R02 | Project, immutable run snapshot, saved findings, bounded continuation | Core exploration tests; real carrier restart and multi-round tests; web flows |
| R03, R04 | Crossref metadata and pinned admitted source-index query before model rounds | Metadata projection test; worker lifecycle fixtures; selected citation export regression |
| R05, R06 | Initial attachments, media previews/downloads, editable questions/resources with attributed history | REST media/auth test; resource revision tests; web flows; Mongo/GridFS test |
| R07, R12 | Project resource and research history; exact selections in public release; repository package | Selection/privacy tests; snapshot media/manifest tests; generated material links |
| R08 | Independent release, rights/license decision, frozen version, canonical digest and citation | Owner session, immutable version and digest tests; persistent-store release uniqueness |
| R09 | Existing publisher plus deterministic `paper-<project-id>` preprint allocation | Publisher stage ownership/history checks; catalog projection tests |
| R10, R11 | Verified numeric GitHub bindings, owner-selected grants, protected default branch, actual readback | Identity/membership/rebinding tests; original-paper access tests; publisher grant/revocation tests |
| C01, C04, C11 | Private by default; external-processing request; explicit selected public package; rights gates | Outsider 404; bearer release refusal; reference-only rejection; public-only SDK fixture |
| C02, C03, C06, C08 | Attributed history, ordered authors and explicit limited evidence labels | Release/source/version assertions; original verifier path remains independent |
| C05, C09 | Core owns releases; GitHub drafts coexist; immutable versions and non-force Git CAS | Staged digests/history validation; numeric-ID permissions and pending-invitation revocation |
| C07 | Operator-funded 1–5 rounds, 1–60 minutes, rolling attempt cap, durable retries/stop/resume | Budget/idempotency/revocation and worker recovery tests |
| C10 | Corrections create a later version; old public releases and licenses remain public | Immutable release regression; visible public-copy/license notice |
| C12 | New independent routes and collections; backward-compatible optional paper permissions | Existing API/SDK/web regression suites; registration checks |

## Ownership and operational limits

A public timestamp and content fingerprint document a particular publication;
they do not adjudicate ownership, authorship disputes, patentability, novelty or
mathematical correctness. Public disclosure may affect patent rights. The owner
confirms authorization from listed authors/contributors; Mathesis does not
fabricate their individual signatures. Rights disputes require the venue's human
process; this change does not introduce an automated legal adjudicator.

Public copies, forks and an already granted license cannot be recalled by removing
project access. Correct by publishing a new version with an explicit correction
note. GitHub permits public proposals; write/merge authority remains with selected
maintainers and existing organization/platform administrators. Removing a
Mathesis grant cannot remove authority inherited independently from an organization.

Core remains the authority for frozen public releases. Editing repository drafts
preserves those drafts but does not silently rewrite a release or import arbitrary
GitHub content into a private project. A new manuscript follows the existing
submission/review route; a preprint does not automatically become an accepted
`WP` record or a verified public proof target.

## Integration and verification records

The companion change belongs to
[the existing catalog publisher](https://github.com/the-omega-institute/mathesis-catalog).
Deploy the Core API/worker first, then apply the publisher PR with its exact Core
source pin. The publisher's existing GitHub App needs repository administration
and member permission sufficient for its selected repositories. Pending GitHub
invitations require acceptance by their recipients. The materials-index worker
must consume the actual published index before the UI advertises repository links.

Local validation and final PR status are recorded in the PR descriptions. Tests
using injected search/provider responses establish control flow and persistence,
not a live mathematical result or a production CMA/Lean receipt. No production
publishing workflow, real user grant or deployment was executed for this change.

The [sshx design review](RESEARCH_SERVICE_DESIGN_REVIEW.md) remains historical
and covers its recorded design baseline. This engineering continuation does not
claim a new sshx runtime review.
