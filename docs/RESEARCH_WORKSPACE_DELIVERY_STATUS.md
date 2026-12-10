# Research services delivery and integration

## ARCH-1: durable original capture across ordinary edits, 2026-12-10

The second and final repair terminal starts from clean HEAD
`d4514ec180b10516e68b15b83a7dfb1ed10e18bf`. Its changes are staged and
uncommitted. The first repair's matching candidate adoption, uncertain header
acknowledgement reconciliation, candidate retention and unavailable-storage
persistence fence remain in place. The caller owns the mandatory fresh independent
review triplet and any later integration or deployment.

Core now admits the complete artifact and checkpoint metadata as one immutable
`WorkspaceRuntime.capture_commit` before inserting any capture candidate. Both
constructors share this plan: artifact identities, keys, request digests, actor,
context, text, rights, creator, exact blob references, file versions and provenance;
and checkpoint identity, project/question revisions, parent, selected artifacts,
files, digest, actor and timestamp. Replay checks the complete plan against the
original run, round, authorization generation, source snapshot and validated byte
receipts. It appends those exact payloads against the current history revision,
preserving the intervening history. Ordinary runtime updates cannot create,
replace or remove this internal plan. The worker rejoins the persisted runtime
before acknowledging its checkpoint.

The existing workspace header additionally holds internal per-path version high
water marks. Mongo atomically reserves numbers, seeded by visible history; the
memory adapter follows the same contract. Ordinary App file saves still require
the exact latest visible base version. An interrupted capture may reserve version
2 while a later human save from visible version 1 receives version 3. Committing
the retained capture then preserves both immutable versions and leaves the human
save as the latest version. Gaps and later visibility of earlier reservations are
valid; duplicate committed path/version pairs are refused. Header CAS updates
preserve concurrent reservations, and uncertain header acknowledgement comparison
still checks the exact requested visible header. An interruption before plan
admission can consume numbers but creates no capture candidate; after admission,
new leases replay the saved complete metadata without deriving it from live
project or file state.

These are optional private persistence fields in the existing runtime/header,
with absent-field compatibility. No public request, SDK projection, published
source/target/result format, digest algorithm, provider/credential configuration,
permission authority, queue, credit or cookie boundary changes. The existing
256 KiB runtime bound applies independently of the bounded 768 KiB internal plan;
selected file/transfer and ordinary history quotas remain unchanged.

The real-Mongo runtime suite now covers sixteen append-boundary cases in six
regressions, including the first repair's twelve cases. The four added cases pause
after actual artifact/checkpoint insertion, execute an ordinary authorized App
command, then either interrupt/reclaim the original lease or resume immediately.
The file case saves different bytes to the same path as the project owner, a
different actor from the capture worker, against the visible base version. The
project case calls `edit_research_project`, advancing project and question history
without revoking the run. Each produces one usable complete checkpoint under the
original identity, exact captured bytes/rights/provenance, preserved human edits,
unique immutable versions and ordinary cleanup. Replacement-lease cases also
restore that checkpoint in the next already-authorized round. Recovery itself
creates no additional paid turn. Negative tests cover all candidate metadata
families, including foreign project/actor, keys, source provenance, rights,
creator, file/blob identity, hashes, lengths, versions, context and snapshot
revision/parent/selection/digest. Existing orphan invisibility, stale-lease/no-I/O,
revocation and interruption/acknowledgement/CAS cases remain tested.

| Check on the final repair | Actual result |
| --- | --- |
| API format and locked strict all-target/all-feature Clippy; two build jobs, debug info off, incremental off | Passed |
| Locked full API workspace tests with MongoDB/GridFS and `/Library/TeX/texbin`; two test threads | **822 passed, 0 failed, 8 existing ignores**: binary 282, Core 323/1 ignored, LaTeX 36, public 34, review 123/1 ignored, verifier 24/6 ignored |
| Workspace runtime suite, including ordinary same-path save/project edit, exact capture and next-round restore | **15 passed**, also included in the full API suite |
| API `cargo deny check` under the unchanged policy | Passed; existing duplicate-version warnings |
| Exact working registration inventory, ownership/execution declarations, symlink targets and pinned native tool checksums | **1,196 paths**, no additions, omissions or duplicates; passed, no registration edit needed |
| Exact Catalog `5267758c059288770496f8612e3a179a455acae2` source tests with current Core/SDK and existing bridge | **7 passed**, including the direct current-Core/current-SDK/native-consumer bridge |
| Exact pinned native result tests; current SDK public-preprint tests; operations registration tests | **10 + 4 + 2 passed**, respectively; fixture/loopback checks only |
| Staged secret scan and whitespace | Passed; no new ignores |

Native compatibility validation uses a disposable source export with test-only
path dependencies and the existing bridge fixture. The admitted Catalog checkout
and its immutable Core/SDK pin `766fcbd2202f6e90c293e60238fffcee10d1747e`
remain untouched. No full web/proof-harness suite or provider investigation was
repeated. No live CMA/research, publication, DOI, receiver, credential, login,
provider configuration, commit, push, PR/merge or deployment operation was made.
Image builds and real Lean checks are outside this bounded repair.

Cleanup dropped the two owned databases from the failed immediate-resume test
helper iteration after preserving the corrected regressions and validation results,
reclaiming **2,195,456 bytes** of Mongo-reported allocated storage and indexes.
Successful cases drop their own databases. After checking live processes, cleanup
removed **446,230,528 allocated filesystem bytes** of temporary validation sources,
logs, the owned native test executable and its fingerprints. Combined measured
cleanup is **448,425,984 bytes**. Shared API/SDK dependency caches, active work and
required reusable sources remain. Validation results are preserved in this record
and the required runner result envelope.

## Fourth terminal: bounded NyxID caller adapter, 2026-12-10

Starting branch `codex/research-workspaces` and HEAD
`d1ba9d051b6ea1349947d13bb908d0bc226abe4b` were clean. This terminal adds staged,
uncommitted Mathesis binary authentication and configuration only, on the combined
executable baseline `766fcbd2202f6e90c293e60238fffcee10d1747e`. No Core/SDK wire
contract, Catalog tree/pin/sender, source-preparation/proof artifact, proof-harness,
web, upstream source/policy or shared CI changed. This section supersedes earlier
claims that full caller access-token forwarding is required; it does not claim
deployment, native connection configuration or full original-agent integration.

The actual provider contract is NyxID's published v0.79.0 release
`976a8c137b713be16973e4b78268e1a634361b83` (2026-12-07): a 60-second signed
`X-NyxID-Identity-Token` and a separate 300-second service-origin
`X-NyxID-Delegation-Token`. The inspected signer, middleware, connection/profile
readers and delegation documentation match current main
`da9b64f44200438fdd24899d83d44d327c019745`. Public OIDC discovery independently
reported issuer `https://nyx-api.chrono-ai.fun` and JWKS/OAuth endpoints at
`https://api.nyxid.ai`; the adapter preserves that existing discovery trust and
uses the configured provider origin for its live reads. No published Rust downstream
JWT validator SDK was found in those trees. `nyxid-crypto` is a credential-envelope
crate, not that validator. The existing Mathesis Rust JWT/JWKS implementation is
reused. Lean4Human's matching Rust downstream pattern was read at immutable dev
source `4775b724d7d67f3995d40f36b3df332a0917ff24`; it supplies source evidence,
not a released SDK or live Mathesis acceptance. Exact links and wire/configuration
details are in [Research services](RESEARCH_SERVICES.md#nyxid-connection).

The adapter is disabled by default and admits one exact organization/service/slug.
It verifies signature, issuer, scalar audience/origin, service, original subject,
token kind, actor, exact `account:read` scope and bounded time, then uses that
request-local delegation for read-only NyxID connection and active-person readback.
The current organization owner, caller access, endpoint/audience, inactive/revoked
connection, node/catalog/credential modes and delegation configuration are checked.
Live refusals fail authentication; outages/redirects/invalid responses fail closed
as temporary unavailability. No credentials/provider response are saved, logged,
refreshed or sent to models. There is no second permission authority or route patch
series: the original subject enters existing Layer 2 access and provenance logic.
Provider roles and plain identity/name headers confer no Mathesis permission.

Proxy requests retain Bearer provenance even with a valid browser cookie. Existing
owner-cookie publication, permanent archiving and target/source confirmations stay
denied. Direct user/service-account Bearer, PKCE cookie, CSRF and anonymous public
behavior remain covered by the old tests. The new HTTP tests use genuine runtime
RSA signatures and JWKS with the published JSON wire fields, not invented identity
types or mocked caller extensions. They cover original-account/private-workspace
creation and actor/key/body replay/conflict, unauthorized private reads, separate
personas and no inferred agent owner, wrong service/audience/owner/signature/time/
scope, live refusal/outage, forged/duplicate/mixed headers and cookie-only gates.
These are local contract fixtures, not a provider-signed production receipt.

| Check on the final staged code | Actual result |
| --- | --- |
| API format and `cargo clippy --locked --all-targets --all-features -j 2 -- -D warnings` | Passed |
| API `cargo test --locked --workspace -j 2 --quiet -- --test-threads=2`, `WISHPOOL_TEST_MONGODB_URI=mongodb://127.0.0.1:27017`, `WISHPOOL_TEST_TEX_BIN=/Library/TeX/texbin` | **816 passed, 0 failed, 8 existing ignores**: binary 276, Core 323/1 ignored, LaTeX 36, public 34, review 123/1 ignored, verifier 24/6 ignored |
| API `cargo deny check` | Passed under the unchanged policy; existing duplicate-version warnings; no dependency/lockfile changes |
| Exact staged registration inventory; owners, project/test edges, symlink targets | **1,196 paths**, no duplicates or missing/extra paths |
| Checksum-verified pinned native registration snapshot/execution declarations and new-file API test selections | Passed; clean committed-candidate verification remains caller-owned because this delivery intentionally has no commit |
| Root/layer rules and all configuration declarations | Passed; all **79** configuration keys declared in infra, including the three disabled proxy pins |
| Checksum-verified kubeconform 0.6.7 strict validation | **11 valid resources in nine files**, zero invalid/errors/skips; tarball SHA-256 `cbb47d938a8d18eb5f79cb33663b2cecdee0c8ac0bf562ebcfca903df5f0802f` |
| Staged gitleaks, whitespace and edited local documentation links | Passed without new ignores |

SDK/web and proof-harness sources and lockfiles are unchanged and their suites
were not rerun for this binary-only auth addition. Docker/image checks, prepared
Lean and opt-in real CMA tests were not run; the eight existing ignores are not
passes. There was no live credential use, login/environment mutation, native
connection activation, research turn, publication, DOI, grant, deployment or agent
spawn. Existing #261 remote API/SDK/web status and caller-owned image/verifier
checks are separate evidence, not rerun or changed here.

Caller prerequisites are concrete. After independent review and the caller's
integration/deployment gates, set the three documented Mathesis pins for native
service `a418f605-2b0d-45e5-b474-051e6952fc4d`, slug `mathesis`, organization
`58116a9d-3426-4b90-9e25-2154e34788e9`, and exact venue origin
`https://mathesis-omega-research.apps.chrono-ai.fun`. Configure that existing native
service for JWT identity, the exact origin audience, injected `account:read` service
delegation, forwarding off, no shared credential and no node binding. The caller
then owns a real original-person `/api/v1/me` and private read/write check on the
deployed app. The earlier 403 forwarding refusal remains a platform boundary;
this terminal neither changed it nor activated the connection. Caller-reported
restoration to forwarding-off/inactive was not independently read back here.

Two protocol limits remain explicit. The published proxy delegation signer drops
service-account kind; its active-user read path cannot validate an SA subject.
No service account, connection owner, supplied persona or model agent is converted
to the human owner. The existing Mathesis agent-registration lookup is preserved,
but these provider bytes do not authenticate a distinct originating agent/key/
agent-owner relationship. They also omit the originating key/session revocation
handle: live checks cover current account/connection/membership and token expiry,
not immediate originating-key/session revocation or a method/body-bound request
proof. NyxID's separate resource-request proof is restricted to admitted NyxBot
GET/HEAD reads and is not a write/agent substitute. Broader native-agent or stronger
revocation semantics therefore remain an actual capability gap, not implemented
by invented claims or a broader trust set.

The original CMA reservation `7945180e-ce8c-4b03-abf8-2a2975e81301` remains an
unknown-create prerequisite reported in CMA #3805; this assignment did not query,
retry or create environments/turns. The independently resolved Lean4Human original
pilot and pending source admission below were not mutated or duplicated.

Validation reused only `/private/tmp/mathesis-workspace-runtime-target`, debug
information and incremental compilation disabled, two build jobs/two test threads.
Measured system free memory was 41–43%; basename checks found no Lean/Lake process.
No unrelated Cargo/Mongo process was stopped. After preserving source references,
fixtures and these results, cleanup checked no live handles on the owned temporary
exports/tools and removed **234,123,264 allocated bytes** (nine paths). Both shared
API/SDK caches, existing dependencies, original workspace and active Catalog work
were retained. No new worktree or disposable local branch was created.

## Integration checkpoint, 2026-12-10

The combined implementation below is committed and remotely preserved at
`766fcbd2202f6e90c293e60238fffcee10d1747e` on Mathesis #261. The native
committed-candidate registration command passed at that exact commit, including
checksums for all three published registration tools. Catalog #213 is integrating
that compatible source pin with its latest source-form and bounded-sender changes.
Final runtime review, current remote CI and Chrono CD rollout/readback are still
pending; this checkpoint does not claim deployment.

The earlier Lean4Human authentication limitation is superseded by
[the existing #600 resolution](https://github.com/the-omega-institute/lean4human/issues/600#issuecomment-7557502001).
The same Lexa account delivered the original request and idempotency key through
the existing registered organization connection. An independent read of original
publication `6b197b8ed6ca220dba87b425` succeeded and returned `awaiting_target`
without a provisioning error. Its public `Target.lean` at original revision
`d73fc41bcbebec4242c2c0ef9c0ee88953e2f37c` has 1,337 bytes and the original SHA-256
`5f65feb4d978ea63aa075cfe5744c1e6bc7d9a4d2a8e0b6a2f488e1d62af9fed`.
Independent source admission remains pending; this is neither a ready problem nor
a proof receipt. No duplicate publication was sent. The principal-scoped CMA
prerequisite below remains unresolved and was reported to CMA #3805.

The terminal records below retain their evidence as of each handoff; this
checkpoint supersedes their commit, registration and authentication status.

## Third terminal: combined Core validation, 2026-12-10

The same staged source now combines `7ff9102` (D1/D2, D3 runtime and develop
`7c4d354`, including #275) with publication/source/results parent `6643f29`.
All seven conflicts are resolved without dropping either feature set. The merge
is intentionally **uncommitted and undeployed**. This section supersedes the
remaining-work statements of the earlier terminal records below; their original
evidence remains historical.

The combined Rust implementation retains private actor/key/body idempotence,
Mongo/GridFS artifact/file/snapshot history, the production fresh-CMA
restore/readback/capture-before-cleanup lane and its original owner/run/round/
authorization/lease/credential fences, and the old report-only cleanup behavior.
The same source also retains exact owner-selected workspace artifacts in the
original preprint release/repository flow, independent permanent-archive consent
and verified DOI sidecars, complete original source preparation, the unified
prepared-target branch, and bounded independently source-joined receiver public
reports, quarantine and immutable history. Legacy requests, digests, releases
and source identities retain their existing contracts. No second proof queue,
acceptance, kernel receipt or local proof credit was introduced.

A new real-Mongo regression joins the two sides directly: the leased worker
captures an original manuscript before cleanup, a reopened store retains its
file creator/rights/version and run provenance, and owner-cookie publication
selects those exact captured bytes. It rejects bearer publication and publication
of newly generated reference-only output. Whole-source ZIP preparation preserves
the selected source and does not imply archive consent, DOI, external proof
progress or another model turn. The existing real-Mongo tests independently
exercise interrupted capture/restart/replacement restoration and the source/
prepared-target/native-result joins, quarantine, withdrawal and late attribution.
Provider activity in these tests is a stateful protocol fixture, not live CMA.

The registration inventory was repaired for the three D3 runtime files omitted
by the earlier source-publication inventory. It now exactly covers **1,194 tracked
paths**, with no duplicates, missing/extra paths, invalid project/test edge
references or incorrect symlink targets. Existing owners and test dependencies
are preserved. The native committed-candidate command still requires the caller's
subsequent compatible clean commit and is not claimed for this staged merge.
The independently maintained proof-harness/template tree is byte-identical to
develop `7c4d354`; only its existing validation commands were run.

| Gate on this combined source | Actual result |
| --- | --- |
| API format; `cargo clippy --locked --all-targets --all-features -- -D warnings` | Passed after a fresh source rebuild |
| API `cargo test --locked --workspace -- --test-threads=2`, real MongoDB 8.0.26/GridFS and `/Library/TeX/texbin` | **809 passed, 0 failed, 8 existing ignores**: binary 269, Core 323/1 ignored, LaTeX 36, public 34, review 123/1 ignored, verifier 24/6 ignored |
| API `cargo deny check` | Passed under unchanged policy; existing duplicate-version warnings |
| Every `sdk/*` package and standalone `sdk/catalog/projection`: format, `clippy --locked --workspace --all-targets -- -D warnings`, `test --locked --workspace` | Passed: Catalog **58/1 ignored**, Contributor **6**, Operations **28**, proof-harness workspace **84/2 ignored** including fork-gate, projection **1** |
| Existing proof-harness publication-selection jq and Release-cache tests | Passed; **6** cache tests; no harness/template edits |
| Web install, format, lint, types, full tests, production/showcase builds, high-severity audit | Passed: **784 tests, 1 existing live integration skip**; nine moderate audit findings, no high-severity failure |
| Pinned Catalog `666663232d1dc30c9bfe185cd1a6166137304a5e` native source tests against current Core/SDK | **7 passed**, including the retained `native_preprint_bridge.rs` test; actual library test filters selected nonzero tests |
| Same pin's native receiver-result tests | **10 passed**, including byte tampering, origin/environment/target mismatch, pagination, late attribution and no fabricated credit |
| Staged gitleaks scan; OpenAPI JSON/local schema references; whitespace | Passed without new ignores; all 119 paths and 196 schemas parsed, no unresolved local schema reference |
| Kubeconform 0.6.7, checksum-verified download, strict validation | **11 valid resources, 0 invalid, 0 errors, 0 skipped**, across nine files |

All SDK lockfiles resolve unchanged under `--locked`; the Catalog/Operations
Core `base64` dependency closure fixes the reported #261 locked-build failure.
The repaired Catalog/Contributor serde 1.0.230, URL 2.5.9 and pin-project-lite
0.2.19 versions, Contributor Rustls/root support and Catalog's dev-only Saphyr
remain intact. Unrelated package versions and ZIP 2.6.1 remain unchanged. No
shared CI, lint, lock, runner, ignore or audit policy was weakened.

The native checks used a disposable export of the exact admitted Catalog commit,
the original fixture bytes and current Core/SDK path dependencies, with
`MATHESIS_CATALOG_CONTROL_REVISION` set to that exact exported revision. The
source fixture SHA-256 is
`68acd1b1ec570035b78dec5618d24d3b0bdb3e1f490de64cf5bb45b4181a98a3`;
the decoded original receiver-result fixture SHA-256 is
`cf85981b20319e10b6d86bf53ffeb606b1184b0b3ce7a5b5e2341adfa8741ebf`.
The read-only Catalog checkout and its production Core source pin were not edited.

An initial API test build linked stale shared-cache review artifacts despite the
newer methods existing on disk. Refreshing API source timestamps forced the
actual rebuild; both the complete tests and final strict Clippy pass above
consumed current source. Validation used only the requested API and SDK shared
targets, debug information disabled, incremental compilation disabled, two build
jobs and two test threads. Measured system free memory was about 43–44 percent.
No unrelated process or shared cache was stopped or deleted.

After preserving this evidence and the reusable source fixtures/tests, cleanup
removed **393,863,168 allocated bytes** from this turn's disposable Catalog export,
checksum-verified validation executable and web production/showcase output. No
live process retained those paths. One newly created disposable test database left
after the suite was dropped (Mongo-reported total storage/index size 647,168 bytes,
reported separately from filesystem reclamation); all pre-existing databases and
both requested shared Cargo caches were retained. No disposable export, rendering
or additional worktree remains from this turn.

Live prerequisites remain concrete. The personal CMA probe previously received
409 `cma_sandbox_account_slot_occupied`; original reservation
`7945180e-ce8c-4b03-abf8-2a2975e81301` has been `creation_in_progress` since
`2026-11-19T14:22:20.526Z`. Its owner GET at `2026-12-09T15:31:30Z` returned
403 `browser_signature_banned` / Cloudflare 1010. The caller already posted this
exact evidence to existing open [CMA #3805](https://github.com/ChronoAIProject/cma/issues/3805#issuecomment-7559033453).
This is a principal-scoped limitation; production operator credentials were not
tested and no platform-wide outage is inferred. No new environment, recovery
mutation or real CMA research turn occurred here. The earlier personal
Lean4Human pilot remains 401 `invalid_identity` with existing issue #600;
no duplicate pilot, identity change or upstream contact occurred.

The caller still owns the compatible combined commit, final Catalog source pin,
committed-candidate registration, final independent review, PR integration and
image/deployment gates. Docker/browser attachment and prepared live Lean/CMA
acceptance were unavailable here. Real GitHub publication/grants, permanent
archive/DOI operations and external proof delivery/readback require their actual
authority and exact author consent; none was performed or represented by fixture
success. No commit, push, PR merge, deployment, upstream/Lean4Human/proof-harness/
template edit or agent spawning occurred. Prior sshx logs/results and the caller
transcript were not opened.


## Second terminal runtime implementation, 2026-12-09

The private file execution path is now wired through the real leased application
worker. This candidate remains uncommitted and undeployed for caller consolidation.
The first terminal's storage/API/web/SDK implementation and its historical evidence
below are preserved. Live CMA isolation/capture/restore acceptance is **gated**, not
claimed as a pass.

- The owner-only existing workspace-run command admits an exact committed snapshot.
  The worker uses `POST /api/v1/agents` without selecting an existing sandbox or
  workspace, pins the original creation body/key and credential namespace, reads
  its lifecycle, and checks Agent → Workspace → Sandbox lineage. An immutable
  owner/sandbox claim prevents another project/run/round from admitting that
  environment, including after a credential namespace changes. Arbitrary provider
  agent ids are not an API authority.
- The worker materializes only the selected known bytes under its generated root,
  with size/hash readback before research input. Explicit ancestor directories
  and unknown file writes are read back before replay. It persists restore and
  capture intents separately from the original CMA response state. Unknown
  creation/turn recovery retains the original key/body/namespace; no replacement
  environment or second paid turn is admitted on uncertainty.
- A terminal response selects a bounded output manifest. The production CaptureStore
  verifies each selected file while the agent still exists, saves bytes in GridFS,
  and commits private immutable artifacts plus a complete snapshot. Each artifact
  and snapshot carries run, round, authorization generation and exact source
  snapshot/digest provenance; original file creators and rights survive. New
  generated files begin as reference-only for publication rights. Partial capture
  retains its admitted receipts and the previous checkpoint, and cleans up the
  owned environment. Domain checks reject a partial or foreign checkpoint pointer.
- Completed snapshots restore in the next fresh admitted environment. A confirmed
  environment loss during a later capture records a partial result; the next
  authorized round restores the last successful checkpoint. An unresolved
  in-flight result is never silently replaced. These are selected-file checkpoints,
  not hidden conversation, process-memory or full-machine restoration.
- Every transition checks the current run/round/deadline and job lease. Revocation
  prevents new input, capture promotion and research continuation while allowing
  cleanup under the original identity. Agent cleanup precedes retirement of the
  freshly created sandbox; retirement is read back and pending cleanup retains
  the same durable job/handles. Report/referee/advice/letter paths keep their
  default no-file hooks and original persisted identities.
- Transfer admission explicitly allows at most 100 files, 1 MiB per file and
  16 MiB total. Storage still allows 30 MiB files and 64 MiB snapshots; the new
  regression stores a 30 MiB file and rejects its execution before any job/payment
  authorization. Large private storage is not advertised as transferable.
- HTTP transport reuses trusted operator custody. Refresh rotation preserves a
  stored delegation generation; reauthorization changes it. Mounted token changes
  stop uncertain operations instead of replaying them with replacement authority.
  Legacy delegated slots without generation metadata need renewed owner
  authorization for this new file path; ordinary report execution is unchanged.
  No credential enters a project, prompt, public view or model result.
- REST, web, CLI and MCP use the same domain command. The web adds an explicit
  one-round/five-minute snapshot authorization and retains the exact retry body.
  Run projections show waiting/running/captured/partial/failed state, checkpoint
  identity and a sanitized gap, without provider identifiers. Saving stays private
  and does not authorize paid execution or publication.

The final source check consumed CMA commit
`6b1ec7c596199959036c0c611e40332461025bb1` and the actual Agent Manager schema.
Current Agent detail uses nested `workspace.id` and `sandbox.id`; the adapter
accepts legacy flat ids only when they do not contradict those contexts.
Published profile revision fields (`thinking_effort`, `permission_level`, skill
source) are mapped to inline lifecycle fields (`reasoning_effort`,
`permission_mode`, inline skills), retaining the source pin. A published
`isolated_agent: true` setting cannot be represented by this inline interface and
is explicitly refused, rather than silently dropped.

The exact owner recovery interface was inspected in NyxID source (HEAD readback
`c58b9d33d127001638e47d7d2677a96531bfd2eb`):
`GET /api/v1/assistant/nyxagent/sandboxes/{local-reservation-id}` and
`POST .../{id}/commands` with `generation` / `recover_creation`. The management
handler requires a first-party human; recovery is fenced to the original
creation identity. The CMA source also exposes an owner-authorized creation
outcome lookup, whose identity includes deployment, wire digest and original key;
those underlying November-19 request facts are not supplied here.

Only the exact reservation readback was attempted. At `2026-12-09T15:31:30Z`,
GET for `7945180e-ce8c-4b03-abf8-2a2975e81301` returned HTTP 403 Cloudflare error
1010, `browser_signature_banned`, `owner_action_required: true`, ray
`a6750ea13aee4d5f`, explicitly instructing no retry. No new creation, recovery
command, cancellation, reset or retirement was sent. The known rejected probe
`mathesis-workspace-runtime-isolation-probe-20261209-1` was not resubmitted.
The held reservation remains preserved: age is not absence or retirement proof.

This terminal supplied no `WISHPOOL_*`/CMA operator configuration. The personal
NyxID CLI connection is not asserted to be the production Mathesis operator.
The remaining live prerequisite is a working first-party owner recovery/readback
path (including resolution of the observed access-layer denial), authoritative
original-request absence or actual sandbox-retirement evidence for the held
allocation, and the intended HTTP operator credential/delegation namespace for
the bounded acceptance run. This is not evidence of platform-wide Agent API
unavailability. No live file execution, capture, restore or same-principal
cross-project isolation pass is fabricated.

Final candidate checks completed at approximately 2026-12-09 16:07 UTC
(2026-12-10 Singapore time). All Rust execution reused
`/private/tmp/mathesis-workspace-runtime-target`, with debug information disabled,
incremental compilation disabled and one build job. Cargo locking was respected;
API tests used two test threads. Measured system memory free remained about
45–51 percent during validation. No unrelated process was killed.

| Check executed in this terminal | Final result |
| --- | --- |
| API `cargo fmt --all --check`; strict all-target/all-feature Clippy | Passed |
| API `cargo test --workspace -j 1 --quiet -- --test-threads=2`, `WISHPOOL_TEST_MONGODB_URI=mongodb://127.0.0.1:27017`, `WISHPOOL_TEST_TEX_BIN=/Library/TeX/texbin` | **796 passed, 0 failed, 8 ignored**. Includes eight new leased-worker runtime tests, the real Mongo restart/restore test, source-shaped profile/lineage mapping, credential-generation custody and the 30 MiB negative transfer admission. The ignored real-CMA/prepared-Lean checks are not claimed as passes |
| API `cargo deny check` | Passed; existing duplicate-version warnings |
| Contribution SDK format, strict all-target/all-feature Clippy and workspace tests | Passed; **5 passed, 0 failed, 0 ignored** |
| Web `npm ci`, format, lint, types, tests with two workers, production build, showcase build and high-severity audit threshold | Passed; **781 passed, 0 failed, 1 skipped**. Audit retains nine moderate findings and no high-severity failure |
| OpenAPI JSON and local references; whitespace; redacted changed/new-file gitleaks scan | Passed; **348 local references** validated; no secret detected |
| Actual owner reservation readback | HTTP 403 / Cloudflare 1010; original held creation remains unresolved and untouched |
| Actual fresh CMA file execution/capture/restore/isolation | **Gated, not performed**; zero new live environments and zero live research/test turns in this terminal |
| Image builds and kubeconform | Not run: Docker and kubeconform executables unavailable here. No infrastructure or shared CI settings changed |

The runtime tests are stateful provider protocol fixtures plus real local
MongoDB, not live CMA receipts. They exercise unknown create/directory/file/turn
outcomes, capture checksum failure, lost lease, revocation, credential replacement,
foreign agent/run/snapshot binding, selected-file quotas, two Mathesis owners on
one operator, checkpoint restoration and confirmed environment loss. A forged or
partial checkpoint is rejected before promotion. Ordinary report exploration and
referee/advice/letter cleanup regressions pass in the full suite.

Caller-owned independent review, Git/PR lifecycle, deployment and live acceptance
remain outside this terminal's allowed effects. No prior worker logs/results or
caller transcript were opened; only the expressly permitted saved probe intent
was read. No agents were spawned. The separate preprint-core worktree and archive
DOI features were not edited. Temporary source/probe reads and reproducible web
build outputs were removed after verification; cleanup reclaimed 19709952
allocated bytes across two passes. The shared 2.6 GiB Cargo target and required
dependencies remain intact; isolated runtime-test databases were dropped.

The sections below are historical handoff records. Their remaining-work lists
are superseded by this terminal's implementation and explicitly gated evidence.

## First terminal storage continuation, 2026-12-09

This implementation adds the private storage and contribution slice on the existing
`codex/research-workspaces` branch. It is **not a claim that D1–D4 live workspace
execution is complete**. No commit, push, merge, deployment, public repository,
DOI or proof/credit lifecycle was performed by the implementation worker.

- Project creation accepts an optional actor-scoped stable `request_key`; exact
  retries return the original project identity and changed bodies conflict.
  Legacy requests without a key retain their original behavior.
- `/projects/{id}/workspace/artifacts` accepts text and an exact context with one
  stable command key, optional link and optional versioned file. It records the
  actual caller, registered agent owner (when present), context and server time.
  Registered ownership grants no project, execution or publication authority.
  Independent appends survive CAS contention; same-path edits require the exact
  previous file version. Files remain private downloads with verified bytes.
- Workspace metadata is immutable in separate Mongo collections; GridFS retains
  file bytes. A bounded reference header commits visibility by revision CAS.
  Pagination queries only committed ids and cannot expose losing candidates.
  This avoids copying an entire history blob on every append. Existing inline
  project resources/question history remain readable through their original
  routes and retain their limits; this is an additive path, not a destructive
  migration or a claim that old resource APIs now accept unlimited histories.
- Snapshots select at most 100 exact artifacts and 64 MiB of files, with parent,
  question/project revisions and a versioned manifest digest. New snapshot
  selections express rename/deletion by their exact file manifest. Workspace
  quotas are 10,000 artifacts, 1,000 snapshots, 1 GiB of versioned file bytes and
  100 MiB of history metadata. The bounded context route selects at most 20 recent
  artifacts/128 KiB and names omissions; original history remains accessible.
- Web, REST/OpenAPI and the Mathesis contribution CLI/MCP project these operations.
  The web has a private save action, a contextual contribution/file editor,
  paginated originals and exact snapshot selection. Own-AI calls use the caller's
  existing bearer and ACL. Ordinary collaborators gain no execution/publication
  rights; owner-cookie publication gates remain unchanged.
- The Rust CMA carrier has an opt-in pre-cleanup completion seam and selected-file
  capture/restore primitives. The transfer adapter currently permits 1 MiB per
  file and 16 MiB per transfer under the existing bounded JSON transport. It
  validates exact size/hash, captures before deletion, preserves the original
  response on a lost persistence fence and reads restored bytes back. These are
  tested adapter primitives, **not a production CaptureStore or live restoration
  receipt**. Ordinary referee/advice/letter/report-only callers retain cleanup
  and issue no file calls.
- Owner workspace-run requests pin a committed snapshot/digest before queue
  admission and return `waiting_isolation`. The leased worker pauses them before
  bibliography, model or file calls. Two private projects using one configured
  operator client are a required negative-admission regression; a path prefix or
  different credentials is not treated as isolation evidence. There is no route
  that accepts a user-selected provider agent as execution authority.

The live schema was read through `nyxid proxy request cma
/agent-manager/openapi.json`: fresh-environment creation is `POST /api/v1/agents`
without `workspace_id`/`sandbox_id`; an existing workspace reuses its Sandbox.
The pinned CMA filesystem service delegates access to that Sandbox's runtime and
exposes the mounted home. The existing published-profile report path therefore
cannot establish private project isolation merely by selecting a new agent.

A non-sensitive owned creation probe with stable key
`mathesis-workspace-runtime-isolation-probe-20261209-1` was actually submitted.
After correcting the request's missing JSON Content-Type (HTTP 415, no admission),
CMA rejected it with HTTP 409 `cma_sandbox_account_slot_occupied`, holding
`creation_in_progress`, created
`2026-11-19T14:22:20.526Z`. CMA's stated release condition is confirmation that the
original request created nothing, or confirmation that its sandbox is retired.
This unrelated reservation was not modified. This is evidence for the probe's
principal; it does not establish production operator readiness or a platform-wide
outage. No live file transfer or mathematical result was obtained.

Remaining D3/D4 work after an authorized provider owner resolves that reservation
or supplies eligible disposable isolated environments: persist provider-account/
credential-generation/lineage admission, wire a lease-fenced durable CaptureStore
and restore preparation into the worker, enforce transfer bounds before admission,
and run the opt-in same-token two-sandbox probe plus revoked-authority, unknown
creation/response and lost-environment cases. The current waiting gate must remain
closed until that work and actual readback pass. Its public API is deliberately
truthful while private saving/reading continues to work.

Runtime validation on this local Mac used the single task cache
`/private/tmp/mathesis-workspace-runtime-target`, `debug=0`, `incremental=false`,
one Rust build job and two test threads for the final full API run. The final
web run used two workers. These are local execution choices, not shared CI changes.

| Check actually run | Result |
|---|---|
| API `cargo fmt --all --check`; `cargo clippy --all-targets --all-features -j 1 -- -D warnings` | Passed |
| API `cargo test --workspace -j 1 --quiet -- --test-threads=2`, with real local MongoDB and `WISHPOOL_TEST_TEX_BIN=/Library/TeX/texbin` | 785 passed; eight ignored (including opt-in real CMA and prepared Lean checks). First invocation supplied the TeX executable instead of its bin directory; corrected full run passed |
| API `cargo deny check` | Passed; existing duplicate-version warnings |
| `sdk/contribute` format, strict all-target Clippy and locked workspace tests | Passed; five tests. Tool-list expectation updated for the new MCP tools |
| Web `npm ci`, format, lint, typecheck, `npm run test -- --maxWorkers=2`, production build, showcase build, high-severity audit threshold | Passed; 779 tests passed, one skipped. Audit reports nine moderate issues; no high-severity failure |
| OpenAPI JSON/reference validation, `git diff --check`, changed/new source gitleaks scan | Passed; no secrets detected |
| Existing `sdk/proof-harness` source | Unchanged from the merged starting branch |
| Actual fresh owned CMA environment probe | HTTP 409 account reservation refusal; no live capture/restore/isolation pass |

The persistent-store regression checks restart byte readback, revision CAS,
immutable metadata, and exclusion of uncommitted candidates from pagination.
Core regressions cover concurrent append/file conflicts, retry identities,
authority, exact selected snapshots, history beyond 500 entries/2 MiB, and bounded
context with originals retained. Adapter tests cover capture before cleanup,
lost-fence continuation, failed capture cleanup, exact restore readback and
separate operation keys for two equal-content paths. The actual leased-worker
regression refuses both private projects on the same operator client before any
search/model/file call. Provider fixtures establish control flow, not live CMA
isolation or a portable sandbox receipt.

The caller still owns independent runtime review, commits/PR/merge/deployment,
full-history `gitleaks git --redact --verbose .`, image builds, kubeconform and
remaining cross-package CI gates. Exact existing image/schema commands remain
`docker build -f infra/api/Dockerfile -t mathesis-api:ci .`,
`docker build -f infra/web/Dockerfile -t mathesis-web:ci .`, and
`kubeconform -strict -summary infra/api/*.yaml infra/web/*.yaml infra/worker/*.yaml infra/verifier/*.yaml`.
They were not run or bypassed by this worker. The design reviews below retain
their original scope and do not certify this runtime candidate.

## Design baseline, 2026-12-09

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

## 2026-12-10 Core/SDK source-publication integration

The uncommitted integration of D1/D2 commit `c5c2587` preserves D5 commit `3dda44f`
and SDK repair `7d5fc07`. All eight source conflicts retain both features. This
continuation implements the file-to-release bridge in the existing owner-cookie
release flow: exact committed artifacts/file pins, explicit manuscript vs note
classification, original creator/editor/agent ownership and rights, selected bytes,
and no private contexts, parents or unselected history. Workspace-only projects
retain their actual zero project revision and positive committed workspace revision.

Core now serves `mathesis.preprint-preparation-state.v1` and the frozen original
source ZIP; author-selected context and source eligibility are separate from
permanent-archive consent. Withdrawal preserves the immutable selected downloads.
The existing SDK paper repository snapshot retains the original preparation and
all members. `PreparedSourceKind::Preprint` has a strict original release/preparation
binding with current live source gates; record/collected gates and old manifests,
request/release digests and archive/DOI behavior keep their representation. See
§37 and §38 for exact fields, routes and the complete-source/unsupported-source limits.

The separate optional `WISHPOOL_LEAN4HUMAN_RESULTS_INDEX_URL` worker replays native
public response evidence, rejoins retained original preparation/source/target/
environment and explicit producer/machine/delivery/baseline admission, quarantines
unknown/mismatched reports, and stores revision-fenced GridFS history. Public and
private original-release views display actual external progress and proof/run/PR/
author links. Duplicate observations and proof commits do not duplicate records;
late attribution keeps its actual observation reference. These are receiver public
reports with null kernel receipt and no Mathesis proof admission or credit.

Since 2026-12-11 the explicit staff step above is no longer required for a first
binding: the configured producer's first validated report for an exactly matching
retained preparation creates the immutable delivery binding, and
`GET /prepared-targets/sources/{work}/external-progress` reads the progress of one
prepared source work. Mismatched and unknown reports are quarantined as before.
See §37 for the exact rule.

Local acceptance uses real MongoDB 8/GridFS and TeX, exact Catalog commit
`666663232d1dc30c9bfe185cd1a6166137304a5e` fixtures, the pinned native source/result
tests, and a direct current-Core → current-SDK → pinned-native source snapshot test.
The latter's reusable fixture is in `sdk/catalog/tests/fixtures/`; the Catalog
worktree and its production SDK pin are unchanged. Engineering registration includes
all new D1/D2/D5/D6 paths with their existing owners and test dependencies.

This is local integrated Core/SDK delivery. The independent CMA runtime handoff
remains in its original tree for caller integration. Production source-pin alignment,
independent review, clean committed-candidate registration, image CI, deployment
and real authorized GitHub/Zenodo/Lean4Human readback remain caller-owned. The local
Docker/browser attachment and prepared live Lean/CMA environments were unavailable;
no production publication, DOI, grant, proof admission or deployment is claimed.

The final merged local checks passed: API fmt/strict all-target/all-feature Clippy,
797 tests with real Mongo/GridFS and TeX enabled (eight existing environment-gated
ignores), and cargo-deny under the unchanged policy. SDK tests passed 58/1 ignored
for Catalog, 6 for Contributor, 28 for Operations and 1 for the bundled projection,
with their format/strict Clippy gates. Web passed format/lint/typecheck, 782 tests
with one existing opt-in live-discussion integration skip, production/showcase builds
and the high-severity audit threshold (nine moderate findings). Native pinned source
and result tests passed 6 and 10; the direct current-Core/SDK native-consumer bridge
passed 1. Kubeconform validated 11 resources with zero errors. The exact working
registration inventory contains 1,191 paths; the native committed-candidate check
requires the caller's subsequent clean commit and is not claimed for this intentionally
uncommitted merge. Docker images, browser attachment and live remote operations
remain outside these local results.

The staged secret scan passes without a new ignore. The fixed native result JSON
is base64-wrapped for test transport and decoded byte-for-byte before validation;
its deterministic idempotency UUID, all public response bytes and all hashes are
unchanged. The post-encoding pure replay and real Mongo bridge tests also pass.
Cleanup removed 393,871,360 allocated bytes of disposable native-source exports,
validation tooling and web build output, plus two owned databases left by failed
fixture iterations. The specified shared API/SDK caches and useful dependencies
were retained. Source and required reusable acceptance fixtures remain staged.
