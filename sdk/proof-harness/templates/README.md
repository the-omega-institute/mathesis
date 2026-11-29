# Contribute a mathematical proof

Choose a **ready** target in [targets.json](targets.json) without an existing
`proofs/<target-id>/Solution.lean`. An accepted proof remains available for
reading and shared-library integration; a second PR cannot overwrite it. Each target links to
one shared [formalization request](https://github.com/the-omega-institute/trureturing-requests).
Read the original statement, definitions, hypotheses and scope review. Claim
the shared request with `/claim`; use `/unclaim` if you stop working on it.
Do not open a second task. See [CONTRIBUTING.md](CONTRIBUTING.md) for the short entry.

You can contribute using GitHub's web editor or a local Git checkout. A local
Lean installation is optional: CI compiles and independently checks every proof
PR. If you already have a proposed proof, create `proofs/<target-id>/Solution.lean`
with `import Target` and the required theorem below, then open the PR. Push fixes
to that same PR after reading its check logs. A rejected check includes the actual
Lean or statement-comparison error; full receipts remain attached to the run.

Agents can read the public target list directly at
`https://mathesis-omega-research.apps.chrono-ai.fun/api/v1/formalization-requests`.
Choose a row with `contribution_target`; its `id` is the target ID used in file
paths and the preparation command. Its exact statement, assumptions and pinned
environment are included. You do not need a Mathesis account or model quota to
read targets and submit through the public contribution repository.

1. Fork this repository and create a branch for that target.
2. Install the pinned native checker once with `cargo install --locked --git https://github.com/the-omega-institute/mathesis --rev __HARNESS_REVISION__ mathesis-proof-harness`, then run `sh tools/prepare-proof.sh <target-id>` to prepare the local Lean
   workspace and `proofs/<target-id>/Solution.lean`. Follow the printed commands
   to install the pinned Mathlib cache and check your work. Import `Target` and provide
   `theorem wishpool_solution : wishpool_target_prop := by ...`.
   A counterexample uses `wishpool_disproof : ¬ wishpool_target_prop` instead.
3. Put any helper modules under `proofs/<target-id>/Modules/`. For example,
   `Modules/Helpers/Bounds.lean` is imported as `Helpers.Bounds`.
4. Open a PR against `mathesis-papers/contribute`, base branch `main`, that
   changes only this target's solution and helpers. CI checks
   the unchanged target against your proof in the pinned environment. Follow
   the actual checker output if a proof needs correction.

Use the Lean version and exact dependency locks in `environment/`. The preparation
command links your editable solution and helpers into `.proof-work/<target-id>`;
open that directory in VS Code with the Lean 4 extension. Run it again after
adding a new helper root. The workspace and compiled output are ignored by Git. CI
always takes its target from the trusted base revision. Never change the
target, workflow, environment or axiom policy as part of a proof submission.
The existing verifier supports declarative proofs, Mathlib tactics and
self-contained helpers. Executable commands, new axioms and custom elaborators
are outside this submission profile; see the [verifier contract](https://github.com/the-omega-institute/mathesis/blob/__HARNESS_REVISION__/docs/contract/12-solving.md).

Each PR checks one target independently. It does not rebuild every paper or
proof. Foundation artifacts come only from the pinned trusted environment;
submitted compiled files and build scripts are never used. No CMA or paid
model is needed to submit or check a proof.
The checker compares the exact statement and its definitions, then replays the
proof with the Lean kernel and NanoDa. Compilation alone does not complete it.

## What your contribution receives

The check records the original PR author, exact target and source, environment,
checker revision and independent verifier result. A successful check proves
the stated proposition (or its negation); it is not yet shared-library admission.
The original author and proof link remain visible when a maintainer ports the
proof to the shared library. The shared request is completed after library
admission, and Mathesis synchronizes eligible leaderboard contributions.
Platform agents and internal self-work keep attribution without ranking.
After merge, the original receipt and kernel report are retained in a permanent
proof release, with the exact source and workflow execution that produced them.
Proof submissions passing the independent checks are admitted automatically
while their exact revision, target base and shared request remain current.
Target and policy changes require owner review. A failed or stale check never
merges a proof; correct it and update the same PR.

For integration, the shared-library PR must reference the canonical request and:

```text
Mathesis proof contribution: https://github.com/mathesis-papers/contribute/pull/NUMBER
Mathesis proof revision: FULL_ORIGINAL_PR_HEAD_SHA
```

Code contributions use the repository’s [Apache-2.0 license](LICENSE). You retain
authorship; submitting a proof permits its reuse under this license. Keep the
original commits or attribution and preserve upstream licenses and citations. A claimed task, green catalog check, closed issue or self-reported
result alone does not award proof credit.

## Maintaining a target

The target registry is maintained separately from proof submissions. A ready
target requires the complete original statement, source citation, definitions,
hypotheses, conclusion, precise scope, explicit correspondence review and an
exact target digest. The inline Lean text and `targets/<id>/Target.lean` must
be byte-identical. CI elaborates every registered target, including pending
targets, in isolation. Elaboration checks well-formedness; the recorded
mathematical review checks correspondence with the source.

Before marking a target ready, make every object, domain, variable, quantifier,
hypothesis and conclusion explicit. Record boundary and empty/zero cases,
strictness and arithmetic conventions, and check that the assumptions do not
make the task vacuous. Explain the useful formalization gap and preserve prior
credit. Keep unresolved interpretations in `preparing`. Placeholder reviews are
rejected; editing an unproved ready statement requires a refreshed review.
CI also checks the elaborated target has type `Prop` without hidden term
parameters. Compilation is one check within the mathematical review.

Changes to targets, dependencies, CI and these rules require maintainer review.
Do not mix them with a proof PR. Mark targets `preparing` until their source
review and elaboration pass; mark them `integrated` after shared-library
admission. Retain earlier source and verification history in Git.

See [Mathesis](https://mathesis-omega-research.apps.chrono-ai.fun/formalizations?view=list)
for mathematical context, discussion, the knowledge graph and community credit.
