# Help formalize mathematics in Lean

Turn a useful mathematical statement into a checked Lean proof. Pick a ready
target, write the proof yourself or with your own AI, and submit a pull request.
GitHub CI checks your proof against the exact fixed statement.

**[Pick a ready target →](https://mathesis-omega-research.apps.chrono-ai.fun/formalizations?view=list)**

**Pick a target → write a proof → submit a PR → read the CI result.**
You need a GitHub account. Local Lean is optional; this GitHub proof route needs
no Mathesis account, CMA access, paid model or donated quota.

## 1. Pick a target you understand

In the [Mathesis task pool](https://mathesis-omega-research.apps.chrono-ai.fun/formalizations?view=list),
choose **Ready to contribute**. Read what the statement says, why it matters,
the original source and the remaining proof task. Follow that target's repository
link: the pool includes paper repositories as well as this shared-request intake.

For a target hosted **here**, use
**[`mathesis-papers/contribute`](https://github.com/mathesis-papers/contribute), base branch `main`**.
Check the current target is ready and has no accepted
`proofs/<target-id>/Solution.lean` on `main`. Accepted solutions stay available
for reading and integration; choose another target instead of replacing one.
The [registry](targets.json) holds exact statements and source reviews for tools.

For example, [request-97](https://github.com/mathesis-papers/contribute/blob/main/targets/request-97/README.md) asks you to prove that
`1310719` is a proper factor of `r₆₅₅₃₆`, where `r₀ = 1`, `r₁ = 2` and
`rₙ₊₂ = 4rₙ₊₁ − rₙ`, and hence that this term is composite. The
[written proof and residue certificate](https://github.com/mathesis-papers/a320043-square-values-refutation/blob/21752c11f028c2b5e224b10ee9406c9286b48fe9/books/a320043-square-values-refutation/en/statements.md#candidate-factor)
give a starting argument. Your contribution connects the finite calculation to
the original recurrence in Lean and proves all four clauses of
[Target.lean](https://github.com/mathesis-papers/contribute/blob/main/targets/request-97/Target.lean). Preserve Haobo Ma and Wenlin Zhang's note attribution,
Greathouse's stronger exclusion (2016) and Andrews's explicit factor (2019).
This checks one exclusion; it does not settle whether the sequence has infinitely
many prime terms. Check availability in the live pool before starting this example.

## 2. Write the proof yourself or with your own AI

Fork and clone this repository, create a branch, and read
`targets/<target-id>/Target.lean` and its source review. Use your editor or your
own AI to create **`proofs/<target-id>/Solution.lean`** with this declaration:

```lean
import Target

theorem wishpool_solution : wishpool_target_prop := by
  -- Write the complete proof here.
```

This is a starter, not a finished proof. Prove the entire fixed proposition,
including every hypothesis and conclusion. A disproof instead declares
`theorem wishpool_disproof : ¬ wishpool_target_prop := by` with a complete proof.
Optional helpers go in **`proofs/<target-id>/Modules/**/*.lean`**;
`Modules/Helpers/Bounds.lean` is imported as `Helpers.Bounds`.

Change only that solution and its helpers. Keep the statement, definitions,
environment and checks fixed; `sorry`, new axioms and executable commands cannot
complete a submission. Read [the proof guide](CONTRIBUTING.md) for copyable Git
steps, an **[own-AI task](CONTRIBUTING.md#give-the-task-to-your-own-ai)** and an
optional local Lean workspace. Existing request-backed targets also retain their
[shared-request coordination rules](CONTRIBUTING.md#coordinate-an-existing-shared-request).

## 3. Submit one proof PR and read the result

Open a pull request from your fork to **`mathesis-papers/contribute:main`**.
Use the **[PR body and checklist](CONTRIBUTING.md#copyable-pr-body)** and keep
one target per PR. No local Lean installation or local checker run is required.

| CI outcome | What to do |
| --- | --- |
| **Verified proof** | The **Mathesis contribution** check confirms the exact statement, Lean kernel replay and NanoDa check. The admission workflow can merge a non-draft proof PR when its checked revision, trusted base, open shared request and repository gates remain current. It preserves the original receipt after merge. |
| **Rejected or stale** | Open the check's linked **Fixed-target contribution** run. Read its Lean/comparison error or stale-input failure, correct the proof or refresh the PR as needed, and push to the **same PR** for another check. |
| **Maintenance checked** | Target or policy maintenance produces no proof receipt. A green maintenance/catalog run does not verify a proof. |

CI uses the trusted base statement and pinned environment, checks one target
independently, and records the original PR author and exact proof inputs.
Successful compilation alone is insufficient. Original plans, receipts and
kernel reports are available in workflow artifacts; merged proofs retain their
evidence in the repository's [proof releases](https://github.com/mathesis-papers/contribute/releases).

## Authorship, completion and credit

Your proof keeps its original authorship and verification evidence. For this
repository's existing shared-request targets, shared-library admission is the
later request-completion event used for eligible leaderboard credit. A verified
intake PR alone does not promise an immediate ranked point. Platform/internal
work and authors formalizing their own papers retain attribution without ranking;
the intake and library port do not earn duplicate credit. See
[integration and credit](CONTRIBUTING.md#integration-and-credit) for the required
original-PR provenance.

Code contributions use [Apache-2.0](LICENSE). Preserve original authors, upstream
licenses and citations. [Mathesis](https://mathesis-omega-research.apps.chrono-ai.fun/formalizations?view=list)
provides the global task pool, mathematical discussion, knowledge graph and
contribution presentation. For source/target preparation rather than a proof,
read the separate [maintainer guidance](CONTRIBUTING.md#maintaining-targets-and-source-evidence).

## Optional local setup

<details>
<summary>Prepare an editor workspace with the pinned Rust checker and Lean</summary>

With Rust/Cargo installed, run these commands from your fork's root. Replace
`TARGET_ID` with the selected ID:

```sh
cargo install --locked --git https://github.com/the-omega-institute/mathesis --rev __HARNESS_REVISION__ mathesis-proof-harness
sh tools/prepare-proof.sh TARGET_ID
```

If that pinned binary is already installed elsewhere, set
`MATHESIS_PROOF_HARNESS=/path/to/mathesis-proof-harness` when running preparation.
The command creates a starter if needed and links your proof/helpers into
`.proof-work/TARGET_ID`; it does not run Lean or issue a receipt. With Lean tooling
installed, follow the printed commands:

```sh
cd .proof-work/TARGET_ID
lake exe cache get
lake build Solution
```

Use the exact toolchain and dependency locks in [environment/](environment/).
Open this workspace in VS Code with the Lean 4 extension, replace the generated
`sorry` with your proof, and rerun preparation from the repository root after
adding a helper root. Workspaces and compiled files are ignored by Git. Submit
only the original solution and helper sources; local compilation does not replace
the independent CI check. See the
[verifier contract](https://github.com/the-omega-institute/mathesis/blob/__HARNESS_REVISION__/docs/contract/12-solving.md)
for the supported proof profile.

</details>
