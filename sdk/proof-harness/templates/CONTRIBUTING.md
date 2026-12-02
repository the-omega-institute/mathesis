# Submit a Lean proof

**[Pick a ready target](https://mathesis-omega-research.apps.chrono-ai.fun/formalizations?view=list)
→ write the fixed proof yourself or with your own AI → open a PR → read CI.**
Local Lean is optional. This GitHub route requires no Mathesis account, CMA access
or paid model. Start with the [short overview](README.md) for a mathematical example.

## Fork, write and submit

1. In the Mathesis pool, choose **Ready to contribute**, read the statement,
   mathematical value and original source, and follow its repository link.
   These instructions apply to targets hosted at **`mathesis-papers/contribute`**.
   Paper-owned targets use the paths and PR destination in their own repository.
2. Fork [this repository](https://github.com/mathesis-papers/contribute/fork).
   Clone your fork and create a branch. Replace `YOUR-USERNAME` and `TARGET_ID`
   below with your GitHub name and the selected ID, for example `request-97`:

   ```sh
   git clone https://github.com/YOUR-USERNAME/contribute.git
   cd contribute
   git switch -c proof/TARGET_ID
   ```

3. Read `targets/TARGET_ID/Target.lean`, the target guide where present, and
   its `review` and `source_url` in [targets.json](targets.json). Use current
   `main`: the target must be `ready`, its canonical request still open, and
   `proofs/TARGET_ID/Solution.lean` must have no accepted solution on `main`.
   Follow the [existing request coordination rule](#coordinate-an-existing-shared-request).
4. Create `proofs/TARGET_ID/Solution.lean` in your editor or with your own AI:

   ```lean
   import Target

   theorem wishpool_solution : wishpool_target_prop := by
     -- Write the complete proof here.
   ```

   Replace the unfinished body with a full proof; do not submit a placeholder
   or `sorry`. A counterexample must prove the exact negation using
   `wishpool_disproof : ¬ wishpool_target_prop`. Keep all original definitions,
   quantifiers, assumptions and conclusions. Put any helper modules under
   `proofs/TARGET_ID/Modules/`; for example, import
   `Modules/Helpers/Bounds.lean` as `Helpers.Bounds`.
5. Review the diff, commit only that target's proof files and push your branch:

   ```sh
   git diff --check
   git status --short
   git add proofs/TARGET_ID/Solution.lean
   # If you added helpers, also run: git add proofs/TARGET_ID/Modules
   git diff --cached
   git commit -m "Prove TARGET_ID"
   git push -u origin proof/TARGET_ID
   ```

6. Open a PR against **`mathesis-papers/contribute`, base `main`**, with the
   [body below](#copyable-pr-body). If you use GitHub CLI, run:

   ```sh
   gh pr create --repo mathesis-papers/contribute --base main
   ```

   Otherwise open your fork's branch on GitHub and choose **Compare & pull
   request**. Read the **Mathesis contribution** check and its linked workflow
   logs. Push corrections to the same branch/PR. Local compilation helps you
   iterate but never replaces the independent CI receipt.

Proof PRs may change only `proofs/TARGET_ID/Solution.lean` and
`proofs/TARGET_ID/Modules/**/*.lean`, for one target. Do not edit the target,
registry, environment, workflows, build scripts or axiom policy. The supported
profile includes declarative proofs, Mathlib tactics and self-contained helpers;
executable commands, new axioms and custom elaborators are outside it.

## Give the task to your own AI

Copy this task to your own coding agent after cloning your fork. Replace
`TARGET_ID` with your selected ID. The agent can write a proof without local
Lean; use the actual PR check to test it if local tooling is unavailable.

```text
Work in my fork of https://github.com/mathesis-papers/contribute, based on main.
Target: TARGET_ID.

Read AGENTS.md, README.md, CONTRIBUTING.md, targets/TARGET_ID/Target.lean,
the target's review/source_url in targets.json and the cited original source.
Explain the exact proposition, why this formalization is useful and the proof
plan. Confirm it is ready, its existing shared request is open, and no accepted
proofs/TARGET_ID/Solution.lean exists on main. If unavailable, report that and
stop rather than overwrite an accepted proof. Retain the existing shared request
identity and its required coordination; do not create a duplicate task.

Write the complete proof in proofs/TARGET_ID/Solution.lean, importing Target and
declaring theorem wishpool_solution : wishpool_target_prop := by ... .
For a disproof, prove wishpool_disproof : ¬ wishpool_target_prop instead.
Use only proofs/TARGET_ID/Modules/**/*.lean for helpers. Prove every clause;
do not weaken or redefine the statement, add assumptions/axioms, use sorry,
change targets/environment/CI, or submit generated build artifacts.
Preserve authorship, citations, licenses and all prior mathematical credit.

Use the pinned optional local setup only if available and wanted; do not upgrade
dependencies or install Lean/Mathlib just to prepare a PR. Report which checks
actually ran, with their results and any gaps. Return a proof-only diff and a
PR description for mathesis-papers/contribute:main using this guide's checklist.
Do not claim verification until the original independent CI receipt confirms it.
```

## Copyable PR body

Replace every capitalized placeholder. This supplements the existing PR template;
it creates no new submission format or extra admission gate.

```markdown
Shared request: https://github.com/the-omega-institute/trureturing-requests/issues/NUMBER
Target: TARGET_ID

Proof summary: EXPLAIN THE ARGUMENT AND MAIN HELPER LEMMAS.
Source and credit: ORIGINAL SOURCE, AUTHORS AND REUSED RESULTS/LICENSES.
Local checks: EXACT COMMANDS/RESULTS, OR "Not run; using the trusted PR CI."
CI evidence: LINK TO THE ACTUAL RUN/RECEIPT WHEN AVAILABLE; OTHERWISE "Pending."

- [ ] The target is ready, its existing shared request is open, and no accepted Solution exists on main.
- [ ] I read the original source and the fixed target/review, including boundary cases.
- [ ] This PR changes only this target's Solution.lean and optional Modules/**/*.lean.
- [ ] The proof covers the entire proposition (or its exact negation), with no sorry or new axioms.
- [ ] Original authorship, citations, prior credit and licenses are preserved.
```

A failed or stale check cannot admit a proof. Inspect the actual
[trusted workflow](.github/workflows/proof.yml) output, correct the reported
problem and update the same PR. CI compares the exact statement and definitions,
then requires Lean kernel replay and NanoDa. A green maintenance/elaboration run
checks target well-formedness and issues no proof receipt. Verified non-draft
proof PRs can be admitted automatically only while their exact checked head,
trusted base, open canonical request and existing repository gates remain valid.

## Optional local checking

Install the pinned Rust checker with the command in
[README's optional local setup](README.md#optional-local-setup), then run from
the repository root:

```sh
sh tools/prepare-proof.sh TARGET_ID
```

Preparation creates/links `.proof-work/TARGET_ID` without running Lean or issuing
a proof receipt. README explains the pinned environment, editor setup, helper
links and local build commands. You can skip all local setup and use the PR CI.

## Coordinate an existing shared request

Targets in this repository retain the existing canonical shared-request rules:
claim and discuss the request linked by your target, using `/claim`, and use
`/unclaim` if you stop. Read existing discussion before starting and coordinate
if another contributor has claimed it. Keep the same request ID; do not open a
duplicate task. A claim is coordination, not a proof check or credit award.

The global Mathesis pool also includes paper-owned targets. Follow their own
repository's instructions; they do not require a new upstream request merely
because this existing intake uses one.

## Integration and credit

The check binds the original PR author, target/source, solution/helpers,
environment, checker revision and independent result. After merge, the
[receipt workflow](.github/workflows/publish-receipt.yml) retains the original
plan, receipt and kernel report in a permanent
[proof release](https://github.com/mathesis-papers/contribute/releases), with
the original workflow execution provenance.

For these existing request-backed targets, successful intake checking and
shared-library admission are separate. The shared request is completed after
library admission, and Mathesis synchronizes eligible leaderboard contributions.
The library integration PR must reference the canonical request and include:

```text
Mathesis proof contribution: https://github.com/mathesis-papers/contribute/pull/NUMBER
Mathesis proof revision: FULL_ORIGINAL_PR_HEAD_SHA
```

Preserve the original proof author's identity when porting; the integrator is
not automatically the proof author. Platform agents, internal work and authors
formalizing their own papers retain attribution without ranking. Intake and
library integration never earn duplicate points. A claim, green catalog check,
closed issue, submitted source or self-reported success alone grants no proof
credit. See [LICENSE](LICENSE): code contributions are Apache-2.0, with original
authorship, upstream licenses and citations retained.

## Maintaining targets and source evidence

This section is for separately authorized maintenance, not a proof PR. Changes
to targets, dependencies, CI and policy require maintainer review. Accepted
Solutions and their original statements stay immutable; a revised statement
requires a new target. Preserve source and verification history in Git.

Use the existing [canonical queue](https://github.com/the-omega-institute/trureturing-requests/issues),
including open and closed history, for existing request-backed work. The
[versioned request convention](https://github.com/mathesis-papers/catalog/blob/main/docs/REQUEST_CURATION.md)
specifies complete source/version/hash and credit, definitions, domains,
quantifiers, hypotheses, every conclusion, mathematical use, reusable evidence
and remaining gaps. Its prefilled request route does not create a new repository
or duplicate queue.

`curation/` records the whole queue and preparation gaps; it is a source-bound
reading, not proof evidence. `preparation/` retains candidate propositions,
complete immutable sources and separate clause-level source audits. Candidates
accept no proof submissions until protected maintainer admission and actual
pinned elaboration. A ready target needs the complete original statement,
citations, exact Lean bytes/digest and substantive correspondence review.
Inline Lean and `targets/<id>/Target.lean` must be byte-identical.

Make every object, domain, variable, quantifier, hypothesis, definition and
conclusion explicit. Review boundary/equality/empty/zero cases, strictness,
arithmetic conventions, nonvacuity, dependency scope and prior credit. Explain
what the proof adds and why it is useful in both English and Chinese; unresolved
interpretations stay preparing, outside the ready registry. Do not fill audit
fields or use compilation to simulate a mathematical source review. A changed
unproved ready statement requires a refreshed review.

CI elaborates registered targets in isolation and requires a closed `Prop`
without hidden term parameters. That checks well-formedness; separate source
reading establishes correspondence. Mark targets `integrated` only after
shared-library admission. Maintenance creates no proof receipt or credit.

`source-bindings.json` protects later source-association evidence for unchanged
admitted targets predating embedded canonical-input digests. Each review retains
the complete canonical title/body and checks the exact admitted statement,
review, environment and opened mathematical sources. Existing entries are
immutable. Missing evidence or an edited request leaves a preparation gap while
preserving original targets, proofs, credit and receipts; current-scope
compatibility is not inferred. A later association review grants no proof
receipt or new target admission. The versioned convention defines the shared
Rust validator and evidence format.

For machine readers, the [public task API](https://mathesis-omega-research.apps.chrono-ai.fun/api/v1/formalization-requests)
exposes the pool. For this intake use a row with `contribution_target` and take
its `id` as the target ID. Read current readiness and repository identity as well
as the exact statement, assumptions and pinned environment before preparing work.
