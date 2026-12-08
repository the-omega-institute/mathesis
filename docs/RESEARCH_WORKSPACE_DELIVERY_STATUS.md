# Research services delivery and integration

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
