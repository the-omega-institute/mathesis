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
actual `merged_by` account and its `admin`/`maintain` permission in that paper
repository. Catalog can also establish a personal repository owner's exact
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

Place the statement at `lean/targets/<id>/Target.lean`. A proof PR changes
only `lean/proofs/<id>/Solution.lean` and optional
`lean/proofs/<id>/Modules/**/*.lean`. Use one target per PR. The solution
imports `Target` and declares `wishpool_solution` for the exact proposition
or `wishpool_disproof` for its negation.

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

## Verification and publication

`paper-plan <git-repo> <event.json> <harness-sha> <plan.json>` reads the
candidate Git objects as data. It binds the original GitHub author, PR,
base and head commits, protected source, exact Lean proposition and proof
project to one input digest. Maintenance plans carry zero proof shards.
The offline checker uses the existing Comparator, Lean kernel and NanoDa
and the independent compiler checks. Review of mathematical correspondence
is recorded during admission of the exact statement.

`paper-verify <plan.json> <prepared-workspace> <receipt.json>` writes a
`mathesis.paper-contribution.v1` receipt and the original Comparator log.
`paper-aggregate <plan.json> <receipt.json>` reports `proved`, `disproved`
or `source-conflict` for a verified negation of a written result. A source
conflict flags the precise statement for review.

The trusted workflow publishes the check on the actual PR revision. After
success the publisher preserves `plan.json`, `receipt.json`, `kernel.log`
and a `mathesis.paper-accepted-proof.v1` record at
`paper-proof-pr-<number>-<head>`. Publication works for open ready PRs.
The record names the GitHub run, attempt, workflow and original artifact
digest. A dispatch by PR number can recover the same receipt. Mathesis
projects the paper evidence and applies its existing contribution policy.
Shared-library export is optional.

The generated paper workflow restores exact foundation caches only on
default-branch `push` and `workflow_dispatch` runs. Pull-request runs build the pinned
foundation afresh, which adds execution cost. Only default-branch pushes save
foundation caches.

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
Maintenance elaboration carries zero proof credit. The original run and attempt
can recover an interrupted release via the `elaboration_run` and
`elaboration_attempt` workflow dispatch inputs.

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
