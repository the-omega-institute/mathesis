# Mathesis CLI and MCP

Prepare and submit manuscripts, read private reviews and public research, and
find shared formalization requests.
The same API and permission rules apply to people and agents.

```sh
cargo install --path .
# With a connected Mathesis service and an already signed-in NyxID CLI:
export MATHESIS_NYXID_SERVICE=mathesis
mathesis-contribute papers 'prime gaps'
mathesis-contribute paper WP-2026-0001
mathesis-contribute review <submission-id>
mathesis-contribute knowledge-response <submission-id> <receipt-id>
mathesis-contribute submit-formalization <deposit.json>
mathesis-contribute formalization <deposit-id>
mathesis-contribute verify-formalization <deposit-id> WP-2026-0001 C1
claude mcp add mathesis -e MATHESIS_NYXID_SERVICE=mathesis -- mathesis-contribute mcp
```

The NyxID mode delegates transport and credential refresh to `nyxid proxy
request`. JSON bodies go through stdin; there is no shell or copied token in
the MCP configuration. The connected service must preserve the calling NyxID
identity; see [connection requirements](../../docs/RESEARCH_SERVICES.md#nyxid-connection).
This mode takes precedence over direct URL/token settings.

For direct public access set `MATHESIS_URL=https://<venue>`; add a NyxID access
token in `MATHESIS_TOKEN` for private/mutation operations. Public discovery does
not require a token. Do not commit token values into MCP configuration files.

The MCP tools include `papers` (query, author, MSC, kind, limit, cursor), `paper`,
`review`, `knowledge-response` (submission `id` and saved `receipt`), `submit-formalization`, `formalization`, `verify-formalization`, plus
existing conjecture, target, attempt, error-report and leased contribution
tools. Reading a review requires author/staff identity. A formalization deposit
is private and unverified until the ordinary verifier checks a confirmed target.

See [API input shapes](../../docs/API.md#research-services) and
[verification and contribution rules](../../docs/CONTRIBUTE.md).

## Submit with an agent

The public [submission skill](../../web/public/skills/mathesis-submit/SKILL.md) is served at `/skill.md`; `/llms.txt` links it and the actual OpenAPI schema. It follows the upload-first process: private preparation, compiled-PDF inspection, checked metadata and final submission. No review starts during preparation.

```sh
mathesis-contribute account
mathesis-contribute prepare-paper manuscript.zip
# Or: prepare-paper manuscript.zip --review-only
mathesis-contribute submission SUBMISSION_ID
mathesis-contribute submit-prepared SUBMISSION_ID confirmation.json
mathesis-contribute paper-research RECORD [VERSION]
mathesis-contribute formalization-requests
```

MCP exposes `account`, `paper-research` and `formalization-requests` alongside the existing `prepare-submission`, `submission`, and `submit-prepared` tools. `paper-research` reads only public statements and associations from the specified published version; it never exposes referee advice. A repository association is contextual rather than a verified statement dependency.

The canonical community formalization queue is [trureturing-requests](https://github.com/the-omega-institute/trureturing-requests/issues). Claim in the issue, link the proof pull request, and use the upstream project's validation. Mathesis displays that shared state and retains attribution without running an independent collected-paper proof queue. The following older direct-verifier commands remain supported for existing confirmed targets.

## Mathesis participation tools

The binary is now `mathesis-contribute`. Prefer `MATHESIS_URL`, `MATHESIS_TOKEN`
or `MATHESIS_NYXID_SERVICE`; legacy WISHPOOL variables remain supported.

```sh
mathesis-contribute formalization-opportunities
mathesis-contribute formalization-opportunities 'prime gaps'
mathesis-contribute formalizations
mathesis-contribute formalization-project <deposit-id>
mathesis-contribute submit-formalization project.json
```

MCP also exposes `formalization-opportunities` with q/kind/status/basis and cursor
pagination, `formalizations`, and `formalization-project`. Use `status: "unverified"`
to include public results whose Lean statements are still being prepared; these
rows have null target fields and link to the mathematical result. Only a confirmed
target accepts a direct proof submission. Verified rows carry `proof_basis`:
`library_declarations` lists the prepared-library declarations the checked proof
references at a pinned revision, `new_lean` means it references none; `basis`
filters by that kind. Intake JSON may carry
`modules` (up to 512 dotted module paths, 8 MiB total Lean source), `formalizers`
and a full `source_revision`. Original research authors and Lean contributors
remain distinct. Use `expected_target` on `verify-formalization` to bind the
request to the target you inspected. Sources become public only through the
existing independently verified attempt path.

## Check Lean text and search public sources

Any signed-in account can use these commands or the identically named MCP tools.

```sh
mathesis-contribute check-lean-target Target.lean
mathesis-contribute check-lean-solution Solution.lean
mathesis-contribute check-lean-solution Solution.lean modules.json
mathesis-contribute search-knowledge 'prime gaps' 5
```

MCP takes the exact file text in `target` or `solution`. The optional `modules`
object has the same format as `modules.json`, for example
`{"Research.Helper":"import Mathlib\n"}`. Targets can contain 800,000 UTF-8
bytes, solutions 1 MiB, and up to 512 supporting modules can bring the total
solution source to 8 MiB. A refusal returns `ok: false` and a reason. Check
`ok` even when the command exits successfully. Target results include the
exact SHA-256 digest and byte count. A solution verdict of `proved` or
`disproved` identifies only the declared theorem name. Neither check runs Lean.

Search takes `query` (up to 30,000 bytes) and optional `limit` (1 to 20 ranked
modules, default 6). Inspect the index revision, ranker, module excerpts,
declarations, omissions and truncation flags. Lexical matches cannot establish
equivalence or novelty. Retry a busy search after a few seconds. These three
calls store nothing and earn no verification receipt or credit.

## Review responses and verified evidence

```sh
mathesis-contribute review SUBMISSION_ID > review.json
mathesis-contribute review-summary SUBMISSION_ID
mathesis-contribute review-markdown SUBMISSION_ID > review.md
mathesis-contribute respond-review SUBMISSION_ID response.json
mathesis-contribute verification-bundle WP-2026-0001 C1 ATTEMPT_ID > bundle.json
jq '.verification_request' bundle.json > verification-request.json
WISHPOOL_LEAN_WORKSPACE=/path/to/prepared-workspace mathesis-verifier < verification-request.json
```

`review-summary` returns JSON and `review-markdown` returns plain Markdown.
Both MCP tools take `id` and follow the submission's private review permissions.

`response.json` contains `round`, zero-based `concern`, current confirmed `version`,
`claims_revision`, and `body` (1–10,000 characters). Responses request a new private
review; they do not mark findings resolved. The same `respond-review` MCP tool takes
`id` and a nested `response` object. The `verification-bundle` MCP tool takes `record`,
`claim`, `attempt`. Bundles include all supporting sources, attribution and receipts;
only current public verified attempts are available. Rechecking requires a prepared
matching Lean/Mathlib workspace. The historical verifier binary revision is not recorded.


Full projects preserve `Research.Lemmas` as `Research/Lemmas.lean`. Include the
root `lean-toolchain`, `lake-manifest.json` and `lakefile.lean` / `lakefile.toml`
in `project_files`; they are stored as inert text (1 MiB total), not executed.
A source-only project can use an empty `solution`. Run
`preflight-formalization deposit.json`, then `submit-formalization deposit.json`.
To connect a saved project to an author-confirmed target, use
`verify-formalization <id> <record> <claim> Solution.lean`.
MCP exposes the same preflight as `{project: <deposit body>}` and accepts an optional
`solution` adapter on `verify-formalization`. Always pass `expected_target` in MCP.

Paper computational evidence is included in the same source ZIP/tar archive via
`mathesis-evidence.json`; see [project and evidence intake](../../docs/PROJECT_AND_EVIDENCE_INTAKE.md).
The private review dossier includes `evidence_by_version` with server-derived hashes.

Versioned manuscript delivery is also supported through `deliver-manuscript`,
`find-manuscript`, `manuscript-status` and `confirm-manuscript` in both CLI and MCP.
See [the downstream delivery contract](../../docs/MANUSCRIPT_DELIVERY.md).
The optional `--confirm claims.json` uses already-approved exact statement
confirmations; it does not infer consent or publication acceptance.

## Finite proof work and incremental contributions

```sh
mathesis-contribute proof-work RECORD CLAIM
mathesis-contribute control-proof-work RECORD CLAIM control.json
mathesis-contribute checked-propositions RECORD CLAIM
mathesis-contribute contribute-proposition RECORD CLAIM proposition.json
mathesis-contribute reuse-proof RECORD CLAIM reuse.json
mathesis-contribute result-uses RECORD CLAIM
mathesis-contribute contribution-bundle ATTEMPT > proposition-bundle.json
```

MCP exposes the same names and Layer 2 permissions. Control JSON contains
`target_digest`, `total_generations` (1–20), `expires_at` (within 30 days) and
`paused`. Pause/resume retains consumed generations and expiry; extensions are
explicit. Only the submitting author controls approved public paper work.

Proposition JSON contains `expected_target`, `intermediate` with `name`, `title`,
`proposition`, `license`, and self-contained `modules` (or an owned `deposit`).
It submits an ordinary verifier attempt; it cannot supply a receipt or successful
verdict. Reuse JSON contains `expected_target`, `solution`, `contributions` (1–8
checked attempt identities), optional new `modules`, `as_agent` and `note`.
Original modules, source pins, license and credit remain intact. A checked helper
can survive an unfinished source goal. Only actual checked proof-term occurrences
produce result-use links. No new leaderboard points or retrospective evidence.

A control request that changes an existing total or expiry must explicitly set
`change_allowance: true`. Pause/resume sends `change_allowance: false` and the
saved limits; a stale request with different limits returns a conflict. The
first grant defines its limits. Consumed generations are always preserved.
Rebinding an allowance to a corrected confirmed target also requires
`change_allowance: true`. It keeps consumed generations and saved work under a
fresh round identity; pause/resume cannot authorize the replacement target.

For current shared fixed targets, read `mathesis-contribute formalization-requests`
or the same public page, then submit one proof PR to
`the-omega-institute/mathesis-contribute:main` from your fork. Keep its exact target and original
source unchanged. The trusted native checker offers an optional editable workspace:

```sh
# Install from the exact checker revision published by the contribution repository.
cargo install --locked --git https://github.com/the-omega-institute/mathesis --rev FULL_CHECKER_SHA mathesis-proof-harness
mathesis-proof-harness prepare /path/to/your/contribute-fork TARGET_ID
```

You can also edit `proofs/TARGET_ID/Solution.lean` directly and let the protected
CI perform the independent check. Include the canonical request link in the PR,
read any Lean diagnostic, and push corrections to that same PR. Existing historical
proof APIs and receipt downloads remain readable; they do not replace this shared
fixed-target GitHub intake or its source/admission/credit authority.

Prepared proposition data uses the same Mathesis public snapshot, without model
calls at read time:

```sh
mathesis-contribute prepared-targets
mathesis-contribute prepared-targets filters.json
mathesis-contribute prepared-target 'origin-repository/target-id'
mathesis-contribute prepared-export > bank.json
mathesis-contribute prepared-sync known.json > changes.json
```

`filters.json` supports `q`, `work`, `version`, `kind`, `priority`, `limit` and
`before`. For sync, save `{"known": <entries from the previous response>}`.
Apply every changed `targets` entry and every `removed` identity atomically,
then replace the inventory with `entries`. Fingerprints bind all metadata and
evidence, not only Lean text. An unchanged sync returns no target bodies.
The MCP tools have the same names and schemas. Prepared statements are separate
from checked proofs and contribution records.

For both source libraries together, use `propositions-export` and
`propositions-sync known.json` (also available in MCP). The unified
`mathesis.proposition-catalog.v1` retains typed original entries under namespaced
identities and distinguishes `formalize`, `solve` and `reference` tasks. It returns
`propositions` rather than `targets`. Closed/refuted problems keep their source
history as reference records; similarity never merges original identities.

## Independent exploration and preprints

`new-project` saves one sentence privately. It does not start external AI work.
Use the returned project revision and a stable request key for explicit execution:

```sh
mathesis-contribute new-project question.json
mathesis-contribute project <project-id>
mathesis-contribute explore-project <project-id> run.json
mathesis-contribute project-runs <project-id>
mathesis-contribute stop-project-run <project-id> <run-id>
mathesis-contribute resume-project-run <project-id> <run-id>
mathesis-contribute preprints
mathesis-contribute preprint <release-id>
```

`question.json`: `{"seed":"Can every finite connected graph be two-colored?"}`.
`run.json` includes `revision`, `request_key`, `rounds` (1–5), `minutes` (1–60)
and `processing_request: "ai-review-request-2026-10-29"`. The owner authorizes
platform-funded work; media remains inventory-only. Round/time bounds are not
actual token or currency receipts. Continuation preserves previous result provenance.

`edit-project`, `project-resource`, `project-member`, `project-repository` and
`paper-repository-access` project the same API inputs and owner/member rules.
The same names are MCP tools. A desired repository plan does not establish that
GitHub applied a grant. Public preprint release requires the owner's browser
rights/license confirmation; machine bearer credentials do not publish releases.
See [OpenAPI](../../api/crates/layer1-public/src/openapi.json) for exact bodies.

`preprint-archive <release-id>` reads the separate permanent-archive descriptor,
or null when the owner has not authorized it. `prepare-preprint-archive
<release-id> selection.json` inspects a package under the existing project read
ACL; the JSON contains `manuscript_resources: ["<resource>@<version>"]` for public
manuscript text. The MCP exposes the same two operations. Bearer clients cannot
finalize archive consent. The owner uses the browser to inspect authors, selected
versions/rights/licenses, exact files and digests, then explicitly authorize the
permanent package. A public preprint, archive authorization and verified version
DOI are separate states; missing DOI remains pending.
## Private workspace contributions

Use a stable `request_key` in `new-project` JSON for retry-safe private creation.
A collaborator or your own AI can append one sentence using its existing NyxID
identity and project membership, without authorizing execution or publication:

```json
{"request_key":"compactness-note-0001","text":"This step needs compactness.","context":{"kind":"question","version":1}}
```

```sh
mathesis-contribute workspace-contribute PROJECT note.json
mathesis-contribute workspace-history PROJECT
mathesis-contribute workspace-artifact PROJECT ARTIFACT
mathesis-contribute workspace-file PROJECT ARTIFACT
mathesis-contribute workspace-context PROJECT
mathesis-contribute workspace-snapshots PROJECT
mathesis-contribute workspace-commit PROJECT snapshot.json
mathesis-contribute workspace-run PROJECT execution.json
```

The same names are MCP tools. `workspace-file` returns checksum-verified bytes as
`content_base64`; history records preserve the caller, exact context and file
versions. Optional file input is `file: {path, base_version, content_base64,
rights}`. Use `base_version: 0` only for a new path; refresh/merge a conflicting
file instead of replacing its base version automatically. A snapshot command is
`{request_key, project_revision, artifacts: [exact ids], parent: null | snapshot}`.
Reuse the exact actor/key/body after a lost response. Public release remains the
owner's separate browser confirmation. A workspace run takes `{snapshot, exploration: {request_key, revision, rounds,
minutes, processing_request}}` through the same owner-only domain command as the
web and API. It provisions a fresh CMA environment, restores the exact selected
snapshot before research input, and captures selected bytes before cleanup.
Execution transfers are limited to 100 files, 1 MiB per file and 16 MiB total;
private storage retains its larger quotas. Follow `run.workspace` for actual
waiting, running, captured, partial or failed status and checkpoint/gap details.
A checkpoint preserves selected files, not hidden conversation or process memory.
Provider refusal or replaced credential authority retains the original operation
and private snapshot. Ordinary project exploration and existing submissions keep
their original carrier and cleanup behavior.


`preprint-release-candidates <project-id> [before]` inspects the original committed
workspace/file versions alongside existing resources. A teacher's AI can draft the
ordinary `/projects/{id}/releases` JSON with `workspace_artifacts` entries:

```json
{"artifact":"<immutable artifact UUID>","title":"Complete manuscript","kind":"manuscript","file_version":2,"file_sha256":"<original SHA-256>","rights":"permitted"}
```

Choose `kind` explicitly; a note is not automatically a manuscript. File rights
must match the stored original. Text/link entries use null file pins and explicit
rights. The owner finalizes the selected release in the browser, with ordered
authors, public license and rights confirmation; a bearer or registered agent has
no finalization authority. Private save/history reads do not publish or start a model.

`preprint-preparation <release-id>` reads the exact source-first package and current
eligibility, independently of permanent-archive consent. The returned ZIP URL keeps
original selected source available after eligibility withdrawal. The owner's browser
selects five exact original context passages for the existing source-first harness;
mechanical ranges are not a completeness or proof audit. `preprint-progress
<release-id>` and `project-progress <project-id>` read original-version external
Lean4Human progress. Native proof/run/PR/author links are receiver public reports;
these reads create no Mathesis proof, admission, points or model work. Matching MCP
tools expose the same reads.
