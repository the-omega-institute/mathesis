# Operations and recovery

## Local use and CMA identity

The application runs locally with memory storage and development sign-in as
shown in the README. Use MongoDB when work needs to survive restart. TeX Live
must be available to compile manuscripts. Reviews require both Oracle and an
auditor; Lean work needs a prepared matching workspace or verifier deployment.

NyxID CLI mode uses the operator's local login to access a remote CMA workspace.
It does not register Mathesis as a permanent service inside CMA. Mathesis
creates temporary agents for individual steps and retains their identities for
recovery and cleanup. A session expiry needs a new `nyxid login`. Production
uses HTTP through the NyxID proxy and a dedicated operator API key scoped to CMA,
or the explicitly connected author's
ordinary NyxID credential, with the existing durable payer selection.
Keep the operator key in `WISHPOOL_CMA_TOKEN_FILE`; a copied local access token
expires without renewal. Key acceptance through the proxy does not imply that
direct CMA origins accept the same key. Verify the deployed route with resource
reads, then a complete Agent response before declaring review execution ready.

Current CMA execution uses `WISHPOOL_CMA_AGENT_PROFILE` with the explicit inline
profile `{"model":"gpt-6.1-sol","reasoning_effort":"high","permission_mode":"autonomous"}`.
New tasks use `POST /api/v1/agents` with the owned workspace and this exact profile;
the durable lifecycle receipt is saved and polled until it yields an Agent.
Legacy `{id,revision}` configuration and already saved creation intents retain
their original route and bytes for historical servers and recovery. Do not send
a profile ID to the current lifecycle endpoint. BYOK also requires the author's
owned, ready workspace in an active sandbox using `own_credentials`.

For company-managed execution, use an operator workspace whose sandbox profile
selects `chronoai_managed` and leave `WISHPOOL_CMA_BYOK_ENABLED=false`. A personal
NyxID sign-in identifies the person; it does not by itself mean a personal Codex
subscription supplies the model. Model access, resource ownership and usage/quota
attribution are separate facts. Confirm the company's actual resources and
quota configuration before claiming the complete review service is available.

Current CMA cleanup first requests lifecycle DELETE and waits for observed
deletion. If the deployment explicitly requires a stopped Agent, it persists that
prerequisite, calls the documented `/stop`, and waits for a terminal read before
deleting with a distinct post-stop key; the earlier rejection can be cached.
Legacy CMA cleanup
retains each Agent until deletion is observed. A fresh `stopped`
or `failed` Agent state permits the existing deletion request; a stop acknowledgement
alone does not. Failed startup Agents can refuse stop with `agent_not_ready` but
remain eligible for deletion. Cleanup preserves their recorded failure and task
identity, and never interprets cleanup as a successful review or a new attempt.
When an uncertain creation returns HTTP 404 during cleanup, keep the original
intent, payer and request key. Save the next lookup time with the run, starting
at five minutes and doubling up to six hours. A missing creation receipt alone
never establishes deletion. Known Agent deletion checks keep their normal cadence.

## Readiness and admission

Deploy the API and workers from the same revision when introducing review
contract 3. Gracefully stop old workers before admitting new rounds; preserve
their durable remote task identities so contracts 0–2 resume with their existing
prompts. New binaries read historical records, but old binaries do not understand
`undetermined` proof shapes or the new rejection variants. A rollback needs a
reader compatible with contract 3 and the GridFS history format; do not rewrite
or delete settled rounds to make an older binary load them. See
[REVIEW_METHODOLOGY.md](REVIEW_METHODOLOGY.md).

Run `cargo run -p mathesis -- --check` from `api/`, with the same environment as
the intended process. It prints JSON to stdout, logs to stderr, and exits nonzero
if configured dependencies are unavailable. Composition may initialize service
accounts; the command creates no CMA agent and requests no model execution.

- `/healthz` is process liveness. It does not contact providers.
- `/readyz` checks MongoDB. Worker/all roles also check the TeX executable,
  CMA workspace/sandbox resource state and the configured verifier. Local Codex
  and Oracle CLI executables are checked when configured.
- API-only readiness does not depend on CMA, so a provider outage does not remove
  access to existing papers and reports. Check the worker endpoint or use
  `WISHPOOL_ROLE=worker` for execution diagnostics.
- On startup the worker logs its own CMA resource and Oracle configuration
  status once through the same read-only readiness check. This neither admits a
  review nor changes liveness. A ready workspace does not establish model access.
- Runtime observations are cached for 30 seconds. CMA checks have an eight-second
  deadline; remote verifier checks have five seconds. Probe timeout is 20 seconds.
- `disabled` means not configured; it is not the same as `unavailable`.
  `provider_execution_verified` is always false: these checks cannot prove
  model credentials, profile readability, quota, Oracle pool availability or
  mathematical quality. `automatic_review` describes the basic execution
  prerequisites, not a completed end-to-end test.

Before a new Oracle or direct CMA manuscript reading, the worker checks
the eligible CMA account's resources with a 15-second overall deadline.
Transient failures defer that job for up to 30 minutes. A permanent refusal
such as HTTP 404 interrupts the round before any request or cleanup intent.
After repairing the resource, an editor can restart a settled interrupted
review. Check the staff queue for automatic recovery first. A persisted
request identity bypasses this new admission
check, preserving replay keys and the existing payer contract. Read-only
preflight itself never admits a payer or creates an agent.

## Worker capacity

Keep one worker replica for the TeX cache volume. Each process runs one compile
lane, one verification lane and `WISHPOOL_REVIEW_CONCURRENCY` remote review lanes
(default two, range one to eight). Every job has its own lease, heartbeat,
cancellation and revision fences. Compilation skips remote agent cleanup.
Long CMA work cannot hold the compile or verification lane. This is bounded
concurrency, not automatic scaling; model quotas, CPU and memory still constrain
throughput. Start with the default and measure provider failures and job latency.

The internal collection lane reports zero capacity and leaves its durable jobs
unclaimed when `WISHPOOL_CMA_COLLECTION_WORKSPACE` has no configured advisor.
This does not consume retries or repeatedly overwrite the same provider error.
Ordinary review, compilation, verification and capacity observations continue.
After configuring a valid internal workspace, restart the worker to resume the
same queued paper/version jobs. This does not provision a sandbox or change the
separate catalog material-production queue or shared formalization requests.

## Fixed Mathesis sandbox responsibilities

The operator allocation is two sandboxes, with one fixed purpose per sandbox.
Independent jobs run concurrently inside their assigned sandbox; one admitted
job retains its original workspace and provider identity across restarts.

| Responsibility | Sandbox | Workspace | Concurrent model jobs |
| --- | --- | --- | --- |
| Internal collected-paper materials, through `mathesis-papers/catalog` | `sbx_f62ac11bfe7c4fffb57921ade11b5271` | `wks_194616ce9af14633981515b6f557578c` | At most 6 authoring agents |
| External submission review and further research | `sbx_d13f0b6ba767486ca93474b5c84af6de` | `wks_f5b364b780ab47608282887d2a4b2399` | At most 6 review jobs |

Both allocations report 2000 CPU millis, 8192 MiB memory and 64 GiB disk.
The internal setup check read the actual 8 GiB cgroup memory limit; its idle
memory use was approximately 367 MiB. Six jobs follows Outreach's operating
limit for the same allocation. This is a memory budget selected by the
operator, not an automatic memory controller or a six-job load-test result.
Heavy computational work needs a lower per-sandbox limit.

Catalog's existing `authoring_concurrency: 6` is the sole internal material
production scheduler. Its `CMA_COLLECTION_WORKSPACE` selects the internal
workspace above; `CMA_EXTERNAL_WORKSPACE` identifies the review workspace.
The platform worker's `WISHPOOL_REVIEW_CONCURRENCY` is six. Keep
`WISHPOOL_CMA_COLLECTION_WORKSPACE` unset while catalog owns internal stories
and materials, so the legacy exposition queue cannot launch a second copy.
Catalog materials are consumed through the existing versioned material index.
Saved older catalog operations retain their original workspace until their
work and checked cleanup finish; changing the assignment affects new jobs.
Formalization execution remains in the shared request workflow and consumes
no additional dedicated Mathesis sandbox.

The internal sandbox was created through CMA's authenticated public lifecycle
API. The NyxID proxy's new-sandbox route still returns
`cma_sandbox_account_slot_occupied` for the held historical reservation tracked
in ChronoAIProject/NyxID#2590; using the public CMA API did not alter or release
that reservation. Existing workspace observations and execution use their
ordinary supported interfaces.

## Review history and storage recovery

Referee aggregates larger than 512 KiB of JSON are saved as complete GridFS
snapshots. MongoDB retains a small header with format, revision and blob digest.
Reads verify size, checksum, identity and revision. Inline legacy documents
remain readable and migrate on their next large write. A failed revision compare
discards only its own definitively unreferenced new snapshot. Ambiguous database
write outcomes retain data for recovery.

The snapshot is the full aggregate, so frequent updates to a long review add
storage and I/O costs. Replaced snapshots remain available until offline
collection to avoid deleting data under concurrent readers. Monitor GridFS
growth and plan maintenance; this is not an incremental per-round event store.

Back up the complete database, including `papers.files` and `papers.chunks`, as
one consistent unit. Test restoration before upgrading production. Older server
versions do not understand the new snapshot header: a binary-only downgrade is
not supported after migration. Restore a compatible backup or keep the new
reader during rollback.

With the normal MongoDB configuration loaded:

```sh
mathesis --storage-audit
```

The audit reports unreferenced completed files older than seven days, missing
referenced files, and aged chunks left by interrupted uploads. Chunk age must
be established for the whole file group from ObjectIds; unknown or recent ages
are retained. The audit is read-only. Under live writes its result can be a
transient observation, so repeat offline before acting.

To reclaim storage:

1. Take and verify a consistent backup.
2. Stop **all API and worker instances**, and prevent automatic restart.
3. Let active leases expire (or finish graceful shutdown), then run the audit.
4. Resolve missing referenced files before any collection.
5. Run `mathesis --storage-gc --offline`, inspect its JSON report, then restart.

The audit and collector also read and verify every GridFS review snapshot using
the normal reader, including its checksum, format, submission identity and revision.
An unreadable history aborts collection before any deletion; restore that history
first. References inside a decoded snapshot are retained alongside its header.

The collector refuses active job leases and missing referenced files. `--offline`
is the operator's assertion that every writer is stopped; it is not a distributed
maintenance lock and cannot detect a concurrent upload from a live API. Never
schedule it against a running deployment. The seven-day minimum is a safety
margin, not a substitute for stopping writers.

## Prepared Lean verifier

The verifier runs without credentials and does not install submitted dependencies.
The checked-in reference base pins stable Lean 4.35.0 and matching Mathlib
`56a005855ea17e0b0958f73ec801ae140b0a1679`. For Linux amd64:

```sh
docker build --platform linux/amd64 -f infra/verifier/Lean.Dockerfile -t mathesis-lean:local .
docker build --build-arg LEAN_IMAGE=mathesis-lean:local \
  -f infra/verifier/Dockerfile -t mathesis-verifier:local .
```

The second build runs the real Lean proof, disproof, wrong-type, forbidden-axiom
and multiple-module cases against the base. Production should publish the
prepared base and pass its immutable registry digest as `LEAN_IMAGE`; the local
tag is for build validation. Preserve old pins when historical verification
bundles must remain reproducible. Download/build requires network access and
substantial disk space; runtime verification has no egress.

`/readyz` checks the pinned manifest, installed Lean executable and built Mathlib
artifact. `/environment` returns those resolved pins only after that readiness
check succeeds. Historical Mathesis proof checks retain their original pins;
new formalization execution uses shared Trureturing requests (§28–29). Keep the
previous service available through `WISHPOOL_VERIFIER_LEGACY_URL` before changing
the primary verifier; historical targets and active conversations keep their
original environment. `/healthz` only checks that the process is serving. Ordinary Rust tests
explicitly mark real Lean cases ignored; selecting them without
`WISHPOOL_TEST_LEAN_WORKSPACE` fails instead of silently passing. CI builds the
verifier image and validates its Kubernetes manifests alongside API/web/worker.

A workspace may declare further prepared libraries in `mathesis-libraries.json`;
readiness then also requires their built artifacts and `/environment` lists them.
The reference image declares `trureturing` with root `D5`, compiled from source
at the revision pinned in `infra/verifier/lakefile.toml` for the modules of
`library-modules.txt` and their imports. Deploy the API and worker before a
verifier that lists libraries. See [LIBRARY_BINDING.md](LIBRARY_BINDING.md).

## Scope that still needs product or infrastructure work

- No automatic provisioning of a CMA workspace/profile/model connection is
  implemented. An operator or author prepares those resources.
- CMA quota attribution is retained, but metered donation totals require a
  NyxID usage receipt that the current transport does not provide.
- Deposited Lean projects are preserved and can target existing confirmed
  public statements. Arbitrary project execution is outside the verifier.
- Computational attachments are evidence delivered to reviewers. An explicit
  `mathesis.rational-projection-amgm.v1` declaration requests the bounded exact
  arithmetic replay described in [COMPUTATION_REPLAY.md](COMPUTATION_REPLAY.md).
  Other attachments are not executed; no upload alone establishes manuscript
  correspondence, formal coverage or a Lean verification receipt.
- Confirmed public error reports are highlighted; a complete editorial
  correction/retraction lifecycle and mathematical quality benchmark remain
  future product work. Private postpublication audits do not silently rewrite
  published inputs or expose private findings.
- GitHub Pages is a static showcase. A working hosted service still needs its
  API, MongoDB, worker, verifier, authentication and external model resources.

### Automatic image publication

After a push to `develop` or `main` passes the required `CI` workflow, `Publish images after CI` checks out that exact tested commit and publishes digest-addressable `mathesis-web`, `mathesis-api`, `mathesis-lean` and `mathesis-verifier` packages to GHCR. It also publishes a branch tag for operator use and stores immutable image receipts as workflow artifacts. The workflow never publishes a commit whose CI run failed; a manual dispatch is available for an explicitly selected ref.


## Shared request synchronization

The Rust worker reads canonical `trureturing-requests` hourly and keeps the last
complete snapshot on failure. Bootstrap/import routes and the read-only CLI are
in [API.md](API.md#shared-formalization-requests). The transport defaults to
`WISHPOOL_REQUESTS_GITHUB_API_BASE=https://api.github.com` and anonymous access
unless `WISHPOOL_REQUESTS_GITHUB_TOKEN_FILE` names a mounted Bearer credential.
That file may contain a direct public-read GitHub token or the credential for
an operator-selected proxy base; it is never sent to a source-provided URL.

Readers accept inline snapshots and both GridFS formats. Upgrade all API readers
before the worker. Once a v2 manifest is live, keep readers on a v2-capable build
even if rolling back the worker. The worker groups requests from the oldest end
in blocks of 128 rows, checks immutable bytes before reuse and publishes one
revision-fenced header with the ordered block digest and request index. Limits
are 64 MiB per block, 256 MiB in total and 50,000 requests. A failed refresh
leaves the previous complete revision readable. Offline collection validates
the current manifest and all its blocks before reclaiming unreferenced files.

To reuse the existing authenticated NyxID GitHub connection, configure:

```text
WISHPOOL_REQUESTS_GITHUB_API_BASE=https://api.nyxid.ai/api/v1/proxy/s/api-github
WISHPOOL_REQUESTS_GITHUB_TOKEN_FILE=/run/secrets/github-requests-proxy
```

The caller provisions the service-scoped proxy credential and read-only file
mount out of band. Keep it separate from CMA credentials. Mathesis does not
create keys, change NyxID providers, or obtain the underlying GitHub token.
The same `/repos/...` paths and complete pagination queries are appended to the
configured service prefix. Bases require HTTPS without user information, query,
fragment, escaped paths or dot segments. All redirects are refused, including
within the selected origin, and errors trigger no origin or anonymous fallback.
A configured missing, empty or invalid credential fails closed and preserves
the prior snapshot. Original GitHub URLs and source/proof checks are unchanged.

All merged contributors keep attribution. A fixed-target contribution becomes
rank-eligible after shared-library admission verifies its original contribution
PR, immutable proof revision, permanent receipt and actual successful checking
run. Credit belongs to the original proof author, even when another account ports
the proof. Intake acceptance alone does not complete the request or award points.

Historical direct shared-library imports still require a verified external
identity in `WISHPOOL_REQUESTS_RANKED_LOGINS`. For CLI bootstrap the corresponding
variable is `MATHESIS_REQUESTS_RANKED_LOGINS`; it defaults to empty. Both routes
exclude request authors and `WISHPOOL_REQUESTS_UNRANKED_LOGINS`, including platform
accounts. Review source authorship before adding an identity; do not equate the
issue creator with every author. An administrator importing a curated snapshot
is responsible for the same rule. See [the contribution contract](contract/35-fixed-target-contributions.md)
for the exact admission and provenance requirements.

There is no dedicated collected-proof CMA sandbox or proof-generation queue.
Startup supersedes only obsolete `collected_formalization` jobs that are waiting,
failed or whose leases expired; proofs, receipts, active leases, exposition and
review histories are retained.

## Native SDK pipeline controls and caller inventory

Build the exact reviewed Mathesis revision with the existing locked SDK checks:

```sh
cargo build --locked --release --manifest-path sdk/proof-harness/Cargo.toml
cargo build --locked --release --manifest-path sdk/operations/Cargo.toml --bin mathesis-ops
cargo test --locked --manifest-path sdk/proof-harness/Cargo.toml
cargo test --locked --manifest-path sdk/catalog/Cargo.toml
```

`mathesis-contribute` and `mathesis-catalog` keep their existing Rust commands.
The `mathesis-ops` binary is built independently from `sdk/operations`;
`mathesis-catalog` owns public projection and does not compile operator controls.
Both consume the venue domain contract where needed; neither executes the other.
The operations SDK adds no service, ledger, scheduler, paid operation or publication authority.
Image publication and the methodology delivery template build `mathesis-ops`
from the selected source revision. Reviewed revisions before the extraction
use `sdk/catalog/Cargo.toml` and its native operations binary. Revisions with
neither native layout require selecting a ref or reviewed helper pin that
contains `mathesis-ops`.
All owned Python production paths and their runtime callers are replaced below.
Removed Python tests are carried forward as native transport/evidence fixtures;
they are not a second production policy engine.

| Former production path | Native replacement | Actual caller and boundary |
|---|---|---|
| `sdk/proof-harness/templates/prepare-proof.py`, generated `tools/prepare-proof.py` | `mathesis-proof-harness prepare REPO ID`, generated `tools/prepare-proof.sh` | Scaffold README/contributor workspace; preserves existing authored Solution and links, no proof receipt |
| `sdk/proof-harness/templates/publish-receipt.py` | `mathesis-proof-harness publish-receipt EVENT.json` | Pinned generated `publish-receipt.yml`; trusted workflow/run/artifact/exact-head intake, protected merge, immutable release and recovery |
| `sdk/catalog/template/formalization/scripts/check.py` | Generated `sh scripts/check.sh`, bundled locked `mathesis-projection check ROOT` | Generated projection CI and producer consumers; offline exact sources/index/hash checks only |
| `sdk/catalog/template/formalization/scripts/build.py` | Generated `sh scripts/build.sh UNIT [--workspace PATH]` | Generated projection CI and clone operators; separately compiled units using existing Lean/Lake, no verification or credit |
| `sdk/catalog/scripts/refresh-verifier-pins.py` | `mathesis-ops refresh-verifier-pins --root .` | Explicit verifier-input maintenance; published JSON/config GETs at exact revisions only |
| `sdk/collection/deliver_collected_paper.py` | `mathesis-ops deliver REPO [existing delivery options]` | `docs/templates/deliver-methodology-paper.yml` and operator delivery; server/domain validation and existing trusted account authority |
| `docs/operations/import_project_notes.py` | `mathesis-ops import-project-notes --selections PATH --artifacts PATH --published-on DATE --authorize-publication [--web web]` | Explicit selected-package import; complete batch checked before public writes, original credit and immutable artifacts retained |
| `docs/operations/update_theory_catalog.py` | `mathesis-ops update-theory-catalog --root . --tree TREE.json` | Explicit read-only upstream tree consumption; validates full exact Mathlib tree and area coverage before updating downstream data |
| `.github/scripts/deploy_display.py` | `mathesis-ops display-prepare --run-id ID --plan PLAN`, `display-apply --plan PLAN [--dry-run]` | `display-rollout.yml`; exact CI/image/source receipts, Web-only delta, one optimistic write and actual readiness/public readback |
| Embedded Python image-receipt snippets | `mathesis-ops image-receipts --kind app\|verifier --output PATH` | Existing `publish-images.yml` app/verifier jobs; same exact source/image/run fields and artifact names |

The proof scaffold and generated formalization tree emit native controls only.
A projection includes its Rust tool sources, manifest and lockfile inside the
existing generated hash manifest; `scripts/check.sh` and `scripts/build.sh` invoke
that exact local source. Bundle validation is shared with the catalog producer,
not independently reimplemented in a generated Python policy. Dependency caches
and toolchain installation remain the existing CI's execution details.

The canonical pure priority validator lives in `api/crates/verifier/src/priority.rs`,
beside its existing canonical source-binding resolver. Protected maintenance uses
the SDK's compatibility re-export; API refresh uses the verifier directly. The API
workspace and API/worker image retain their existing verifier dependency and need
no SDK source, templates or operational dependency in their build context.

The workflow blast radius is limited to existing SDK callers: the SDK CI job
formats/lints/tests every `sdk/*` Cargo package and the independently bundled
`sdk/catalog/projection` on SDK-changing Mathesis PRs and pushes to `develop`/`main`;
PR changes in the shared `api/crates/verifier/` dependency also select that SDK
job so verifier/priority interface changes check the existing harness caller;
the existing proof scaffold changes only consumer proof/receipt jobs; generated
projection CI retains integrity and actual pinned target compilation; the optional
collection template builds/tests its exact reviewed Rust helper; image publication
adds native receipt generation after its existing source/CI gate; display rollout
builds/tests its Rust control and retains the existing scoped CD credential.
No required check, branch protection, runner default, upstream workflow or automatic
API/worker deployment authority changes. A source delta outside Web/display
maintenance still needs the existing explicit operator deployment path.

Proof receipt recovery retains the original `proof-pr-N-HEAD` identity and exact
plan/receipt/kernel assets. HTTP 404 alone establishes release absence; a failed
lookup or lost publication result stays uncertain and must recover under the same
tag. Python-era record formatting does not require rewriting old releases. Each required
release asset is read back against its original bytes (record JSON is compared
semantically). A partial original release receives only missing original assets,
without clobbering existing assets or changing its notes; an interrupted draft
is published only after complete evidence readback.
ZIP receipts are bounded before and after decompression, and duplicate original
central entries fail even if an archive library indexes names uniquely. Ordinary
maintenance never auto-merges as a proof or produces proof credit.

Collection packaging retains the legacy ZIP_STORED timestamp, mode, filename order
and header bytes, preserving source digests and immutable version retries. Its
local envelope validation calls the existing API domain implementation. The server
continues to authenticate the operator and enforce predecessor/version identity.
No redirect or blind POST retry forwards private credentials or duplicates work.

For source preparation, use the harness `preparation-check` contract and
`prepare-candidate PACKET AUDIT CURRENT_ISSUE ENVIRONMENT OUTPUT` described in
[sdk/proof-harness](../sdk/proof-harness/README.md). The output feeds the existing
pinned `elaborate` path and its closed-Prop guard. It does not issue a proof or
admit a target. Fresh canonical inputs, independent whole-source review, actual
pinned elaboration and protected owner admission remain separate necessary gates.
The priority wire contract is [§29](contract/29-formalization-pool.md); it binds
editorial metadata to existing target/source identities without editing historical
records. Existing proof/environment/source-binding and release bytes stay intact.

Downstream catalog/template publishers and already installed contribution controls
must pin this reviewed SDK revision and regenerate/synchronize their owned callers
before cutover. Their release order belongs to the caller; no removed Python
entrypoint is retained as an automatic fallback. External Lean, Lake, tbook, TeX,
media engines, GitHub, NyxID and CD remain their existing interfaces.
