# §36. Paper-owned proof targets

A paper owner can add the Mathesis Rust proof harness to an existing GitHub
repository. Keep one protected `lean/targets.json` registry per repository.
Mathesis aggregates opted-in repositories and the existing shared queue in one
task pool and leaderboard. The repository owns the mathematical source,
statements, proof and original verification evidence. Existing request-backed
contributions continue to follow [§35](35-fixed-target-contributions.md).

## Native protocol

The registry schema is `mathesis.paper-targets.v1`. It contains `repository`
(GitHub owner/name), `branch` (the protected default branch), `harness_revision`
(full Mathesis commit), `auto_merge` (boolean), `environment` (the existing
verifier Environment), optional `primary` (a target ID), and the `targets` map.
A registry can be empty. The primary reference is presentation metadata. Each
stable target ID names a separate Lean project.

Each target contains `kind` (`written-result` or `open-question`), `state`
(`preparing` or `ready`), `source`, `target_digest`, and bilingual `reading`
(`en` and `zh` with `title`, `statement`, and `value`). The source object
contains `revision`, `path`, `sha256`, `locator`, `authors`, and
`prior_credit`. The path and full commit identify the precise source blob in
the paper repository. The commit must be in the trusted base history. Each
ready target includes a `review` at the exact statement and source digests.
The review records independent mathematical correspondence, including the
domains, definitions, hypotheses, conclusion, boundary cases, nonvacuity,
and dependency scope. The machine checks the bindings; the protected owner
reviews the mathematical argument and pinned elaboration before admission.
Review actor fields name the original preparation and audit operations; they
are not authenticated identities. A ready label or successful elaboration
alone does not admit mathematical correspondence. Preserve the original
`lean/preparation/<id>/proposal.json` and `audit.json` bytes. The review's
`evidence` contains their `proposal_sha256`, `audit_sha256`, and the actual
`owner_pull_request` that admits both files through the existing protected
repository maintenance path. This is a paper-repository PR, never a mandatory
shared-request issue. The packet schemas are
`mathesis.paper-target-proposal.v1` and `mathesis.paper-target-audit.v1`.
They reuse the Rust source-preparation validator's clause, completeness,
nonvacuity, separate-operation and exact-byte checks. They bind repository,
target ID, kind, full source descriptor, Lean bytes, pinned environment and
the entire review scope (excluding the evidence descriptor itself). Paper
packets contain no invented canonical request number. Packet operation IDs
are original provenance, not GitHub or human reviewer identities.

Admission is the actual merged protected owner maintenance PR containing
those exact packets and registry scope. The publisher and catalog verify the
provider's merged PR, exact head and merge revision, changed packet paths,
actual `merged_by` account and, for a human merger, their `admin`/`maintain`
permission in that paper repository. For a publication App, the publisher
checks that its numeric GitHub account both submitted and merged the
same-repository admission PR. GitHub activity must bind the same App to the
default branch from its creation through the exact frozen source revision.
Each push must introduce one verified commit whose sole parent is the preceding
tip. Direct publication requires the App as author and actor throughout.
For Lean4Human generated topics, the organization-specific App pushes only
`problem.json`, bound to the repository and previous tip. GitHub Actions
then signs the manuscript with only the template's publication paths.
Only a registry-only Actions push followed by an App input referencing
that manuscript may start a correction. The frozen revision must be a
manuscript and the signed input's Lean bytes must match the admitted digest.
Later activity is outside the frozen source.
Catalog can also establish a personal repository owner's exact
provider account ID from public repository metadata; comparing owner names
does not suffice. The merge must precede the original proof base (or current
discovery base). This is authenticated owner acceptance of the preserved
independent source audit; it does not pretend that the merger authored the
audit. Missing/stale packets, unresolved permission evidence or an unrelated
merge keep a target preparing with a repair action. New proof planning also
checks the original packets. Once admitted, ordinary conforming proof CI
preserves evidence automatically; it requires no further mathematical approval.
An optional `request_alias` binds an existing shared request number, its
canonical source digest, and the identical Lean target digest. Mathesis joins
that alias with one current canonical snapshot before showing a single global
task, including on the exact-version paper reader without a materials link.
The canonical binding retains the already-validated verifier Environment label
(`toolchain`, optional for historical snapshots), even after an accepted solution
removes `contribution_target`. Alias admission requires the current canonical
source digest, identical canonical and paper target digests, and identical
validated Lean/Mathlib pins in the default Mathlib environment. Missing historic
pins, stale identities and unsupported proof-helper profiles fail closed until
ordinary refresh or supported admission. This grants no general profile
compatibility. Each genuine source URL remains unchanged: the canonical source
may define a motivating question while the paper proves the same exact formal
proposition. Their independent source correspondence, archive/version, owner
admission and elaboration gates remain necessary. URL equality is not required
for an explicit validated alias; unaliased export retains its strict source
check. Neither equal hashes nor equal English statements establishes semantic
correspondence. Independent paper targets omit the alias.

A previously validated submitted canonical proof reserves its request against
duplicate competitive credit before ranking and period filters, even while the
canonical issue remains open without completions. A paper port/replay adds zero
points and never reopens proof intake. The canonical awaiting-library status
and action reservation stay primary alongside the original paper proof receipt;
paper verification never fabricates upstream library completion. API projections
reuse their already-read canonical snapshot; Web folding checks the alias's
current source and target digests for consistency and does not repeat source
admission policy. SDK clients consume the authoritative API task pool and board.

Place the statement at `lean/targets/<id>/Target.lean`. By default a proof PR changes
only `lean/proofs/<id>/Solution.lean` and optional
`lean/proofs/<id>/Modules/**/*.lean`. Use one target per PR. The solution
imports `Target` and declares `wishpool_solution` for the exact proposition
or `wishpool_disproof` for its negation.

A fixed open-question target may opt in to
[named answers](../../sdk/proof-harness/README.md#named-answers-to-open-questions)
with the `-- mathesis-named-answer-v1:` directive on line two of `Target.lean`.
Source review covers the fixed answer type, correctness specification and
the forbidden declaration names listed on that line. The solution defines
`wishpool_answer` and proves `wishpool_answer_spec wishpool_answer` as
`wishpool_solution`. Trusted Lean code checks both declarations in the
submitted module and compares their elaborated types with the fixed target.
The answer dependency check follows declaration types, values, inductive
constructors and recursor dependencies transitively within a fixed limit.
The generated checks use fully qualified Lean references. Aggregation requires a
proved verdict for this frozen target mode. Lean checks the trusted witness
built from the exact answer and proof. Optional replay uses that same witness.
The receipt retains the original source digests.

By default, a target with a preserved `Solution.lean` is closed to new proof
contributions. A host that controls who may revise its proofs can enable
`allow_solution_updates` in `lean/targets.json` through protected maintenance.
Revisions must start from the current protected base. Mathesis sends the entire
solution and all its Lean helpers through the same verifier for the fixed
target and preserves the original run evidence. The host's required merge
check decides which contributor may revise the proof.

With exactly one registered target, ready and opted in to solution updates,
the sole additional contribution file is `paper/note.tex`. Use the current
protected tip for a first proof with a note or for a note-only PR. A supplement
requires the existing solution on that base and changes only the manuscript.
Later solution or helper revisions require a separate PR. The host checks its verified
merge and original owner before admitting an update. The existing first
solution and its attribution remain intact.

The planner reads a nonblank UTF-8 Git blob (mode `100644`, at most 262144
bytes, no NUL). Deletion, a different manuscript path, replacement of the
registered source and extra files fail. The author supplies one self-contained
document. Only the host's isolated build can establish that it compiles on its
own. The harness never runs TeX or adds it to the Lean workspace.

Fork prechecks, same-repository PRs and historical replay select the same
target and all solution and helper bytes. The usual one-shard compiler or
replay receipt binds the actual PR author, base and head. A note-only PR
rechecks the existing Lean project and cannot establish first-solver credit.
Install both checker-pinned workflows together. Historical Lean-only replay
also recognizes the previous fork pair. New checks require the current pair.

The Rust CLI exports this layout with `paper-init`, prepares a local editor
workspace with `paper-prepare`, and implements the trusted workflow with
`paper-plan`, `paper-targets`, `paper-foundation`, `paper-verify`,
`paper-elaborate`, `paper-aggregate`, `paper-self-test`, and
`paper-publish`. The strict native wire types are in
`sdk/proof-harness/src/paper.rs`. The harness fixtures under
`sdk/proof-harness/tests/fixtures/paper/` are synthetic.

## Start a paper repository

Two concrete standards ship with the native installer:

- [`PROPOSITION.md`](../../sdk/proof-harness/templates/paper/PROPOSITION.md)
  supplies a per-target worksheet for definitions, domains and full quantifiers,
  all assumptions/conclusions, boundary and equality cases, nonvacuity, exact
  source correspondence, credit and a specific mathematical use. It maps that
  reasoning to the existing strict registry, original proposal and separate
  clause-level audit. No automatic importance finding or extra schema is added.
- [`PROOF_SUBMISSION.md`](../../sdk/proof-harness/templates/paper/PROOF_SUBMISSION.md)
  supplies ordinary fork/clone/Git/PR steps, an own-AI task, a PR description and
  checklist, a complete synthetic proof and meaningful rejection examples. Its
  trusted-CI standard binds the fixed base target, proof-only scope, environment,
  kernel/escape checks and original proof/credit evidence.

`paper-init` installs these files and the entry README in `lean/`.
`paper-prepare` also creates them in the ignored local target workspace, without
overwriting existing local guide notes or following a guide symlink. These are
directly usable instructions; they create no parallel statement/admission/credit
authority. Reinstalling over different owner-authored guide bytes requires an
explicit owner-reviewed update, as for the existing template files.

From an existing repository, run the CLI from the Mathesis commit you want
the two GitHub workflows to use.

```sh
mathesis-proof-harness paper-init . OWNER/REPOSITORY main HARNESS_SHA mathlib
mathesis-proof-harness paper-prepare . TARGET_ID
```

The first command installs an empty registry and pinned environment files.
Run the second command after admitting the target. It creates an editable
solution and a local Lean workspace with the standards in
`lean/.proof-work/<id>/`. Contributors may instead create the proof files with
their own editor/AI, fork/clone and open an ordinary PR without building the
native CLI locally. GitHub's browser editor is optional. The default
`mathlib` profile is independent of the shared request queue and uses pinned
Lean and Mathlib. The optional `trureturing` profile adds the pinned
Trureturing smoke module and its compiled imports to the proof environment.
Proof and helper files may import a module available in that prepared
library. Target statements use the fixed Mathlib proposition language in
both profiles.

### Upstream revision for a proof submission

A paper admits its target over the registered Lean and Mathlib environment. A new proof uses Mathlib by default. To enable the official `the-omega-institute/trureturing` dependency for that submission, put `-- trureturing-ref: dev` on the first line of `Solution.lean`. The value can also name an official branch, tag or full commit. A solution and its helpers can import modules provided by that revision and the packages in its Lake lock. The checker builds the imported modules and their dependency closure.

Paper and fork builds first check the promoted Trureturing compiler Release for the locked source. An exact index covering every requested root supplies those modules and their imports directly. For other commits the runner examines up to three recent compiler indexes across two pages of 20 Releases. The pinned Trureturing tools package reads the imports from the locked Linux source image and computes transitive input keys in each publisher environment. Older indexes supply that environment through their published compiler plan. The runner selects the index with the most matching modules and downloads only the shards containing them. Equal coverage retains the first selection, starting with the locked source.

The offline Lake build checks the portable outputs against the actual imports and compiles missing modules. The preparation log records downloaded bytes, selection and conversion times. To seed a local paper image, run `python3 sdk/proof-harness/templates/paper/release_cache.py <image-context>` with Python 3.12+, authenticated gh, Docker and the prepared Mathlib foundation tagged `mathesis-proof-environment`.

The fork precheck records the mode for the topic base and the resolved SHA when enabled. Formal verification reads that original run and attempt. It checks the same mode and verifies its selected revision against the official repository. The one-shard plan stores `upstream_mode`, the environment file digests and, when enabled, the selected `upstream.revision`, package revisions and build modules. The original contribution receipt records that SHA in `upstream_revision`. A disabled proof performs zero trureturing lookups, uses the Mathlib image and omits the SHA. The compiler's `receipt.library_use` reports imported packages with their own URL and revision and identifies referenced declarations. A later enabled submission resolves its ref again. To reconstruct a run with its original package selections, pass its archived `plan.json` as the last argument of `paper-history-plan`.

## Verification and publication

`paper-plan <git-repo> <event.json> <harness-sha> <plan.json>` reads the
candidate Git objects as data. It binds the original GitHub author, PR,
base and head commits, protected source, exact Lean proposition and proof
project to one input digest. Maintenance plans carry zero proof shards.
The default paper checker compiles the frozen target, solution, helpers and
trusted check module with Lean. It verifies the exact theorem type and
permitted axioms. The Docker task runs with no credentials, a read-only root
and bounded resources. Network isolation and bubblewrap are optional.
The default `comparison.backend` is `lean-compiler.v1` for propositions and
`lean-compiler.named-answer.v1` for named answers. This path runs no
Comparator. It records `sandboxed`, `lean_kernel` and `nanoda` as false.
Those flags describe the inner sandbox and additional kernel replays.

An owner can build the installer with Cargo feature `enable_lean_replay`
to require Comparator and its sandboxed Lean kernel replay. The feature
`enable_nanoda` also requires NanoDa. Both retain the original Comparator
backend names. Earlier successful replay receipts remain readable with
their original flags and evidence. The generated proof, fork and publication
workflows build the checker with the same feature.
Use the matching build for local replay and self-tests. The protected
workflow pair binds this choice. Proof sources and receipts cannot select it.
Review of mathematical correspondence is recorded during admission of the
exact statement.

`paper-verify <plan.json> <prepared-workspace> <receipt.json>` writes a
`mathesis.paper-contribution.v1` receipt. The original trusted check output,
or the Comparator log when replay is enabled, is bound by `report_digest`.
`paper-aggregate <plan.json> <receipt.json>` reports `proved`, `disproved`
or `source-conflict` for a verified negation of a written result. A source
conflict flags the precise statement for review.
Both commands fail when verification rejects the submission. A rejection bound
to the original contribution, target, solution and toolchain reports the
verification failure with the checker's bounded diagnostic. Missing or
mismatched evidence still fails the check. Neither case permits publication.

The trusted workflow publishes the check on the actual PR revision. After
success the publisher preserves `plan.json`, `receipt.json`, `kernel.log`
and a `mathesis.paper-accepted-proof.v1` record at
`paper-proof-pr-<number>-<head>`. Publication works for open ready PRs.
The record names the GitHub run, attempt, workflow and original artifact
digest. A dispatch by PR number can recover the same receipt. Mathesis
projects the paper evidence and applies its existing contribution policy.
Shared-library export is optional.

The generated paper workflow restores exact foundation caches only on
default-branch `push` and `workflow_dispatch` runs. Only default-branch pushes
save foundation caches. For a fresh workspace the paper proof and fork precheck
use the shared Linux amd64 Mathlib foundation if the checker pins an image
digest for the exact Dockerfile, toolchain and Lake configuration and lock.
A missing pin or unreadable image uses the same local foundation build.
The runner reports the foundation digest or cold build, elapsed seconds and
runner network ingress measured during this step. Trureturing preparation and
proof verification use the selected paper profile.

The Mathesis `Publish paper proof base` workflow takes the merged `develop` commit
with successful push CI, builds the native `paper-base-context` with an empty
Docker build cache, and exercises offline proof acceptance and rejection.
It publishes to `ghcr.io/the-omega-institute/mathesis-paper-base` and records the
manifest digest, exact input hashes, runner time and ingress and compressed layer
bytes in its run artifact. The reviewed `sdk/proof-harness/paper-base-images.json`
lock pins entries from the artifact's `paper-base-image.json`. Downstream
`paper-init` installations select the Mathesis commit containing the reviewed lock.

Every source path denotes a manuscript **member** of the exact published
ZIP edition, including preparing rows. `source_sha256` is the archive hash;
`source_blob_sha256` is the manuscript-member hash. Even equal declared
hashes require extraction and comparison of the named member. There is no
whole-archive source type or digest-equality bypass. `manuscript/` and the
matching `versions/vN/manuscript/` prefix map to the member path; an explicit
different edition is refused. The catalog producer and core consumer apply
this same contract.

Historical proof validation reads the original base registry, source,
target, environment, checker, candidate, run/attempt and original artifact
assets. It never joins historical evidence to current bilingual readings or
checker pins. `paper-history-plan` reconstructs the supported v1 original
input, including registries predating packet admission, and grants no new
readiness or proof credit. The historical checker must be admitted and the
installed native harness must reproduce the exact original plan and accept
the original pinned profile and receipt. This supplies no blanket compatibility
for arbitrary environments or checker protocols. Current source/proposition
and kind must still match. Original evidence remains visible and the exact
target stays checked even when current environment readiness differs.

Mathesis #306, #333, #356, #372 and #382 register twelve merged executions for recovery. The topic
repository owner renders the workflow with
`paper-recovery-workflow <reviewed-publisher-sha>` and installs its output at
`.github/workflows/paper-proof-recovery.yml` through protected maintenance on
`main`. This separate workflow preserves the installed proof/publish pair and
pins the Mathesis publisher independently. Dispatch it on protected `main` with
exactly three string inputs `pull_request`, `proof_run` and `proof_attempt`.
The [registration](../../sdk/proof-harness/src/publisher/recovery.rs) specifies
the reviewed coordinates. Elaboration inputs belong to the ordinary publisher.

For the following original attempts, the protected topic owns the workflow,
job and artifact. The head belongs to the registered fork.

| Topic | PR | Run | Attempt |
| --- | --- | --- | --- |
| 6285 | 3 | 50094357943 | 1 |
| BDE6 | 3 | 50544140354 | 1 |
| EC25 | 2 | 50548220423 | 1 |
| AFE0 | 2 | 50551403450 | 1 |
| 3660 | 3 | 50555419118 | 1 |
| 5C7C (staging) | 2 | 51451263977 | 1 |

Even when the author and branch are identical across topics, the fork's
numeric repository ID, full name, owner ID and branch must agree across the
provider views that carry those fields. The PR author and head owner must
match the registered contributor. The other six entries require same-repository
heads. All twelve original workflows used the offline sandbox step at position
16 followed by the receipt upload at 18.

Before pausing publication, the owner can run
`paper-recovery-inspect <bare-repo> <owner/topic> <run-id>` with the same
fetched Git objects and read access to the original GitHub evidence.
It prints the prospective record after validating the original inputs.
It performs no release operations. The protected dispatch independently
revalidates those inputs and checks any existing tag and release.

The registration records the reviewed Git inputs, repository and PR identities,
checker and proof-workflow digest, actual merge, original workflow ID, run,
attempt, check suite and job, and the provider artifact ID and ZIP digest.
GitHub omits the PR association for these attempts. The registration supplies
the base and workflow binding for these exact archives. A supplied provider PR
association must agree with it. Run creation time does not establish an
execution base. Executions outside the registration fail closed.

Recovery fetches the original Git objects into a bare repository. It replays the
original plan from the registered base and head, checks the regular workflow blob
and verifies the original receipt, kernel log and source admission. The successful
GitHub Actions job and upload window corroborate the unique, unexpired artifact.
The actual provider merge must be in protected `main` history. Its target proof
directory must preserve the verified file set and contents, and the target,
source, correspondence packets, pinned workflows and foundation must agree
with the checked inputs. Other paths may advance. Recovery performs no merge.

The recovery workflow serializes its dispatches in the repository. Before writing,
it requires the legacy publisher to be manually disabled and its active runs to
have finished. Keep it disabled through the recovery write, then re-enable it.
This maintenance window serializes writes with the legacy completion, PR close
and manual publish triggers while retaining their installed workflow bytes.
A matching draft can resume missing assets and remove a zero-byte GitHub upload
starter through the ordinary repair path. The publisher reads back all four
assets before making it public. Repeating a complete public recovery checks the
original record, assets and tag without requiring a publisher pause.

The producer supplies actual `github_user` facts and original registry,
checker and environment references on each proof. Display names, review
labels, repository owner names and GitHub `OWNER`/`MEMBER` associations do not
decide competitive eligibility. Core's established identity/agent-owner and
ranking policy remains the authority; unresolved eligibility retains attribution
without a ranked point. Original receipt bytes and their source/checker pins
are never rewritten to look current.

After an owner admits the correspondence review, the protected default-branch
workflow runs the pinned closed-Prop elaboration. The existing publisher
preserves the original `elaboration.json` with `admission.json` at
`paper-elaboration-<revision>`. The record binds the exact registry commit,
pinned checker and original Actions run attempt. Mathesis opens the public
proof action after validating that release and the published archive edition.
A parentless generated repository can still carry its template's empty registry.
When GitHub identifies that template as its source, the publisher validates the
original empty elaboration and finishes without a release. With fork prechecks enabled,
the initial push first checks the original commit and generating template. An
empty copy skips the Lean job. A successful maintenance PR keeps its original
workflow artifact. The completion publisher starts building the Rust publisher
for a PR after the exact proof step and artifact upload both succeed. A merged
maintenance PR with a complete proof-free file list skips the publisher build.
A foreign registry
with targets or at a later commit requires admitted location continuity.
Maintenance elaboration carries zero proof credit. The original run and attempt
can recover an interrupted release via the `elaboration_run` and
`elaboration_attempt` workflow dispatch inputs.

A reader such as Lean4Human can use the optional `paper-formulas` command
for an already fixed target. It reads a `paper-targets` directory and the same
pinned environment used for target elaboration. The separate
`mathesis.target-formulas.v1` JSON contains the environment and per-target entries
with the exact Lean SHA-256 and a LaTeX string, or `null` for an unsupported
expression. The command checks the closed proposition before rendering and
fails if the input or environment fails elaboration. The formula is display
data. Literal newlines mark recommended display breaks between logical
parts. The original Lean proposition and admission assets govern verification.

Configure the **Mathesis paper proof** check on the protected default
branch. Set `auto_merge` to enable squash merge for eligible proofs when
GitHub confirms the strict required check and all configured gates pass.
An active strict branch ruleset exposes this status to Actions. Classic
branch protection also works when the publishing credential can read the
required status check settings. The workflow preserves evidence before
attempting the merge. A checked source conflict is available for owner
investigation.

The installation checks the pinned workflow and environment bytes. Owner
maintenance can update those pins using a reviewed template revision.
When a new profile changes the checker-pinned foundation, the owner
validates the new foundation and statements with the corresponding
checker before admitting the coordinated update.

## Finite same-repository location continuity

`Registry.repository` is immutable semantic origin. A DOI/title repository name
is navigation, not a new mathematical identity. The optional protected file
`lean/repository-continuity.json` has schema
`mathesis.paper-repository-continuity.v1` and the Core-owned Rust type
`PaperRepositoryContinuity` in `layer2-core/src/model/paper_origin.rs`. The
independent SDK compiles that same I/O-free source module; it does not implement
another alias policy or depend on the API runtime. The fields are:

- `provider`: exactly `github.com`;
- `repository_id`: the positive immutable GitHub repository ID;
- `origin_repository`: the exact historical registry owner/name;
- `current_repository`: one exact admitted destination owner/name;
- `anchor_revision` and `anchor_registry_sha256`: the full original base commit
  and SHA-256 of its exact `lean/targets.json` bytes;
- `owner_pull_request`: the actual protected maintenance PR admitting this file.

This v1 contract supports one rename within the same exact GitHub owner. It
admits neither transfers, replacement repositories, generic aliases, provider
changes nor another rename. Ordinary title edits do not change it. No DOI value
in this contract creates or verifies an archive DOI; the existing DOI owner and
naming planner retain that responsibility.

First adopt the compatible checker/workflow pin through ordinary owner
maintenance. Before a physical rename, use a separate protected maintenance PR
that adds only this file. Its base is the anchor, its number is the recorded PR,
and both authenticated event repository IDs must equal `repository_id`. The
provider event must still name the original registry repository. This produces
zero proof shards and no proof credit. It cannot change source, registry,
environment, policy or proofs. Once admitted, the exact continuity bytes remain
immutable; proof PRs cannot add, edit or remove them. The trusted base/event
check accepts only the origin or the one destination with the same provider ID.
Repositories without this file retain the original exact-name behavior and
original input-digest/serialization format.

`publisher::authenticate_paper_location` uses the existing `Github` port for
read-only provider authentication. It reads current repository metadata, the
actual merged owner PR and its base repository ID/default-branch binding, the
actual human merger and current admin/maintain permission, the exact changed
file list, the original anchor registry, the head registry and continuity at
head/merge/current revision. It requires identical original registry bytes,
identical continuity bytes and merge ancestry at the checked current revision.
The original PR head and merge revision remain in the returned evidence. New
proof publication authenticates this admission separately from the existing
source admission; ordinary proof, kernel, release and auto-merge gates remain.
Target elaboration at a new location uses the same authenticated origin. New
plans bind the continuity record into their input digest. Historical v1 plans
without a record retain their exact digest, source packets and receipt format.

The existing Rust CLI exposes these interfaces:

```text
paper-location <current-owner/name> <full-current-revision> <location.json>
paper-init-at-location <destination> <location.json> <branch> <harness-sha> <mathlib|trureturing>
```

The first command retrieves and validates `PaperRepositoryLocation` through the
existing authenticated GitHub transport. It performs GETs only. The second
consumes that trusted packet and the exact locally installed continuity bytes,
then runs the ordinary installer against the original registry origin. It
preserves the registry and all original preparation/proof bytes. The ordinary
`paper-init` remains strict. JSON from a contributor is not authenticated
provider evidence: the caller must obtain the packet through this read-only
adapter or the same verified GitHub port. There is no signature or new provider
fact service implicit in serialization.

The additive optional feed field `repository_location` transports that same
packet to the API. It contains `continuity`, raw `repository`, `owner_pr`,
`owner_permission`, `changed_files` and `comparison` provider facts; the exact
UTF-8 `head_continuity`, `merged_continuity`, `anchor_registry`, `head_registry`
bytes; and `checked_revision`. The producer must fetch compare/{merge}...{revision}
for that exact revision; an unrelated comparison response cannot be relabelled.
Core validates these bindings at the feed's `registry_revision` before source
extraction. Its transport authority remains the configured catalog importer;
the packet is preserved provider evidence, not a self-authenticating credential.

The bounded transport also accepts `mathesis.paper-targets-index.v2`. Its
`repository_locations` object stores each complete packet under the SHA-256 of
its recursively key-sorted, compact UTF-8 JSON bytes with no trailing newline.
Rows use `repository_location_ref`; their origin, current repository and checked
revision must match the referenced packet. Mixed inline/reference rows, missing,
corrupt or unused packets and migrated rows without their reference are refused.
Hydration preserves all original provider evidence and registry strings and runs
the same source, owner, elaboration and proof checks as v1. The 8 MiB body limit,
original receipt identities and credit remain unchanged.

A migrated feed keeps `identity` as `<origin_repository>/<target-id>` and uses
`repository_url` for the current navigation location. Original source/target,
proposal/audit/owner PR, elaboration, proof, receipt, release, run and credit
references retain their actual names, bytes, IDs and revisions. Source/target
links may use only the origin or exact admitted destination. Each original
proof's links must still match its own receipt repository exactly, and each
elaboration's links its own record repository exactly. Old proofs are never
rewritten to the new address. Repeated targets and repeated provider PR evidence
are rejected; ranking, identity/author exclusions, optional export matching and
canonical shared-request reservation remain unchanged. Source URLs remain exact,
so historical library export comparisons and original credit deduplication do
not acquire a new spelling.

Route words such as `blob`, `tree` and `pull` are valid repository/owner names.
Read source and target routes only after the exact current or admitted origin
repository boundary, retaining the complete revision and deep source path.
Participation stays on the current repository; original proof and elaboration
links stay bound to their own receipt/record repository. Optional proof-export
references read the terminal `/pull/<number>` route and retain exact receipt
matching. A repository prefix or a copied foreign source is not admitted.

Location `checked_revision` and active elaboration `registry_revision` must refer
to the genuinely checked post-enrollment revision. An older elaboration at R
cannot be relabelled as M to satisfy enrollment or cutover; preserve its original
packet and obtain the required current elaboration through the existing path.

### Separate catalog adaptation and cutover

The catalog consumer and ordinary publisher remain strict until they explicitly
adopt this contract. In that downstream repository, the required existing
interfaces are:

1. `src/paper_targets.rs::validate_repository_origin` and `inspect`: obtain the
   current provider ID/full name, authenticate the installed continuity through
   the owning Rust interface, retain the original registry/source admission and
   historical checker/environment/plan/receipt validation, then emit the optional
   packet and stable origin identity above. A mapping/DOI/alias alone grants no
   compatibility. An archive's explicit repository association still needs
   authentic provider resolution; changing a generated mapping is insufficient.
2. The ordinary `publish apply` pre-write origin guard: consume the same exact
   admitted contract before any write to a renamed enrolled paper. Preserve the
   original registry and all scientific, Git/provider, CI/release and credit
   artifacts. It must not rewrite `Registry.repository` or source packets.
3. Historical proof inspection: reconstruct the original event/name with
   `paper-history-plan`, the original base/target/environment/checker and exact
   original assets. Preserve original run URLs and provider operation packets.
   This change does not reinterpret a saved pending publisher operation or
   republish an old receipt under a new provider identity. Complete/reconcile
   active operations at the existing safe terminal boundary before cutover.
4. Apply the separately reviewed name/mapping/alias and Pages redirect change
   only after provider-ID before/after checks, current native CI, original
   receipt/credit readback, repeats and meaningful failure/recovery checks. In
   particular Hanna's three ready targets and the McCormack–Zelinsky verified
   proof remain on their existing names until that downstream gate passes.

This core implementation performs no rename, mapping change, archive deposit,
GitHub/settings/App update or external operation. Native compilation, the new
behavior tests and real proof CI remain required caller gates; formatting and
metadata checks alone establish no proof or migration acceptance.

### Source-first preparation

The existing native `preparation-check` interface also supports
`paper-preparation-profile`. Its `profile` is `mathlib` or `trureturing`,
and the response contains the environment and exact corresponding pinned
profile file bytes and SHA-256 digests used by owner installation. This
operation reads bundled inputs without installing a workspace or registry.

`paper-validate-independent` takes `repository`, `target_id`, the exact
returned `profile`, the original `source` text, the `proposal` and the separate
source `audit`. It uses the existing target identity, restricted Lean source,
source digest, exact clause, independent correspondence and bilingual reading
checks. A complete supported packet returns `state: prepared`, its target
digest, and `admitted: false` and `proof_credit: false`. An audit requesting
revision retains its rejection. The response contains no registry. A later
owner operation still requires the existing authenticated registry maintenance,
protected review, pinned elaboration and publication evidence. Proof credit
requires the existing independent verification and admission receipts.

The Catalog caller owns the published edition and complete source package
binding, priority selection, durable preparation operations and their recovery.
Before adopting the new actions at its production pin, it must pass its
existing native tests and admission gates with the corresponding SDK revision.

### Fork proof precheck

An owner may enable fork prechecks at installation. The fork's push and manual
workflows bind the candidate commit to the source paper's current default
branch commit and use the same solution parser, pinned environment and
verification options as a proof PR. Fork feedback carries no PR identity, proof
credit or publication receipt.

Before compiling a formal external PR, an opted-in paper checks the original
fork run for the current head, the installed workflow and the successful proof
step for its current base. An unavailable, stale, skipped or failed result keeps
the PR open with recovery instructions. A contributor can mark a draft ready or
add the successful run link to the existing PR description to request a fresh
lookup. The subsequent formal run provides the original paper receipt. A topic
maintainer's same-repository maintenance still follows the ordinary workflow.

### Checking the paper policy with Verus

Run `mise run verify-paper-policy` from the repository root. The fork gate,
paper proof harness and publisher compile the Rust functions imported by
`sdk/proof-harness/verification.rs`. Verus checks their postconditions for all
inputs with assumptions and external proof bodies disabled. The gate checks
the fork, head, branch, workflow, original run and attempt, completed Lean
step for the topic base, PR action, and reuse of an existing formal result.
Opening or reopening a PR with matching evidence can start the formal check
without a body link. An edited PR needs the matching newly added recovery link.

The paper-side proofs cover receipt matching, library-pin order, fixed-target
updates, proof versus disproof outcomes, source-publication activity and
signed-parent acceptance, registered topic and fork IDs across the PR, run
and ZIP, optional PR association cardinality, and original PR/run/attempt
conditions used by publication. GitHub authentication, JSON and Git decoding, hashes,
Lean kernel and applicable NanoDa evidence, event delivery, uploaded bytes and repository
writes supply inputs or effects at the boundary. The provider fixtures and
real fork runs exercise those interfaces. The product's active checker is the
revision selected by the downstream paper.
