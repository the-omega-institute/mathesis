# Exact-target proof submission: human and AI template

Choose one ready target from this paper. Read its complete statement, source and
mathematical value in `lean/targets.json` and the exact proposition in
`lean/targets/TARGET_ID/Target.lean`. Work with your editor, your own AI, or both;
submit an ordinary Git pull request to this paper repository. Shared-request
registration and Trureturing-library export are optional for independent paper
targets. Mathesis discovers paper targets and original proof evidence in its
global task pool and contribution leaderboard.

## Prepare and submit

Fork the paper repository if needed, clone your fork, and branch from the current
protected default branch. Replace the capitalized values below with the actual
repository, branch and target ID. Run Git commands from the repository root.

```sh
git clone YOUR_FORK_URL paper-proof
cd paper-proof
git remote add upstream PAPER_REPOSITORY_URL
git fetch upstream
git switch -c prove-TARGET_ID upstream/DEFAULT_BRANCH
```

With the paper's pinned native CLI already available, run:

```sh
mathesis-proof-harness paper-prepare . TARGET_ID
```

Preparation creates a linked editor workspace at `lean/.proof-work/TARGET_ID/`
with this guide, the proposition worksheet and the local environment files.
Edit `lean/proofs/TARGET_ID/Solution.lean`; the workspace's `Solution.lean` links
to that same file. Rerun preparation after adding helper roots. Optional local
Lean commands are printed by preparation; local compilation issues no CI receipt.

The CLI is optional. Without it, create `lean/proofs/TARGET_ID/Solution.lean`
directly with your editor or AI and use the trusted PR check. The
[native CLI setup](https://github.com/the-omega-institute/mathesis/blob/develop/sdk/proof-harness/README.md#optional-native-cli-for-paper-workspaces)
explains how to build at the paper's exact `harness_revision`. GitHub's browser
editor is another optional way to edit these same files.

If line two of `Target.lean` starts with `-- mathesis-named-answer-v1:`, fill
in `def wishpool_answer : wishpool_answer_type` and
`theorem wishpool_solution : wishpool_answer_spec wishpool_answer`. The answer
definition must avoid the listed dependencies, including through helpers.
See the [named-answer contract](https://github.com/the-omega-institute/mathesis/blob/develop/sdk/proof-harness/README.md#named-answers-to-open-questions).

```lean
import Target

theorem wishpool_solution : wishpool_target_prop := by
  -- Replace this unfinished body with the complete proof.
  sorry
```

Proofs use Mathlib by default. To enable trureturing for your proof, put `-- trureturing-ref: dev` on the first line of `Solution.lean`. You can replace `dev` with an official branch, tag or full commit. Import the modules you need from that revision of trureturing or its locked dependencies in your solution or helpers. The fork precheck fixes the commit for formal verification. The run's `plan.json` and `proof-output/receipt.json` record the upstream revision and any packages and declarations used by your proof.

For a disproof, declare `wishpool_disproof : ¬ wishpool_target_prop` instead.
Helpers belong under `lean/proofs/TARGET_ID/Modules/`; a helper at
`Modules/Helpers/Bounds.lean` is imported as `Helpers.Bounds`. Submit one target
per PR, including all helpers needed by the proof. Do not leave `sorry`, proof
holes or new axioms. Keep source, target, registry, dependencies and workflow
policy fixed. Changes to those require the owner's separate maintenance route.

**Optional TeX note.** If the protected registry has exactly one target, it
is ready and `allow_solution_updates` is true, start at the current default
branch tip. You may include `paper/note.tex` with the first solution. After a
verified solution lands, submit any note in a PR changing only that file.
Keep later Lean revisions in separate PRs. Use one
self-contained, nonblank UTF-8 document of at most 256 KiB. Stage a regular
non-executable file without extra images, inputs or scripts. Keep the frozen
source intact. Both routes recheck the complete Lean project. The original
solver keeps their credit and the host still checks who may merge an update.

Review the diff, stage only the intended files, then push your branch and
open a PR against the paper's registered default branch:

```sh
git diff -- lean/proofs/TARGET_ID/
git add lean/proofs/TARGET_ID/Solution.lean
# If used, also stage the intended .lean files under this target's Modules/.
git diff --cached --stat
git diff --cached
git commit -m "Prove TARGET_ID"
git push -u origin prove-TARGET_ID
```

Read **Mathesis paper proof** on the PR's current head. A rejection is actionable:
read its linked workflow and original receipt/log, fix the proof in the same PR,
and read the new head's check. If the base target or policy changed, update from
the protected branch before retrying. A previous head's green check is insufficient.

## Text rules checked before Lean runs

Before Lean starts, the checker reads `Solution.lean` and every helper as plain
text. A match fails the proof even when Lean accepts the file. The scan does not
parse Lean, so comments, doc comments and strings count too. The feedback reads
`forbidden construct: <word>`, `commands and quoted identifiers are forbidden`
or `imports must be a single allowed module per line`.

In `Solution.lean`:

- None of these may appear as a whole word: `axiom`, `constant`, `opaque`,
  `sorry`, `sorryAx`, `admit`, `implemented_by`, `extern`, `unsafe`, `macro`,
  `macro_rules`, `notation`, `syntax`, `elab`, `elab_rules`, `initialize`,
  `init`, `builtin_init`, `builtin_initialize`, `set_option`, `run_cmd`,
  `run_tac`, `run_elab`, `run_meta`, `by_elab`, `eval_expr`, `attribute`,
  `declare_syntax_cat`, `export`, `namespace`, `section`, `end`. No word may
  contain `skipKernelTC`. A word is a run of letters, digits and underscores, so
  `Fin.init` matches `init` and “a constant function” in a comment matches
  `constant`, while `initial` and `append` match nothing.
- The characters `#`, `«` and `»` and the text `eval%` may not appear anywhere.
  A Markdown heading in a doc comment or a mention of `#print axioms` fails.
- Every line that contains the letters `import` must be exactly
  `import Module.Name` for an allowed module. The word “important” in a comment
  fails.
- The file has `import Target` on its own line, declares exactly one of
  `theorem wishpool_solution` and `theorem wishpool_disproof`, and is at most
  1 MB.

Helpers under `Modules/` may use `namespace`, `section` and `end`, and may
contain `#` inside comments as long as the file has no string literal. The rest
of the word list, the `«`, `»` and `eval%` rule and the import-line rule apply
to them, comments included. A helper may not contain the names
`wishpool_solution`, `wishpool_disproof` or `wishpool_target_prop`.

To keep helper names apart in `Solution.lean`, give them dotted names such as
`theorem Bounds.upper …`, or move them to a helper module. Because `set_option`
is rejected, each declaration has to elaborate under Lean's default limits,
including the default `maxHeartbeats`. Split a heavy computation into smaller
lemmas.

## Copy to your own AI

> Work only on TARGET_ID in this paper repository. Read lean/targets.json, its
> source locator, lean/targets/TARGET_ID/Target.lean and the installed standards.
> Explain what must be proved and which admitted facts may be used. Complete
> lean/proofs/TARGET_ID/Solution.lean and optional helpers in that target's Modules
> directory. Preserve the exact target, source, environment and trusted CI. Use
> wishpool_solution for the exact proposition or wishpool_disproof for its
> negation. Submit no sorry, proof holes or new axioms. Review the complete Git
> diff and report actual checks and remaining failures. A local check or an AI's
> statement of success is not a trusted proof receipt. Open an ordinary proof PR
> only when authorized by the contributor.

## Copy to the proof PR description

```text
Target ID:
Direction: proof / disproof
Exact target digest (lean/targets.json):
Proof idea and helper files:
Checks actually run (or "trusted CI pending"):
Source/target/environment/workflow changes: none
Remaining limitations, if any:
```

- [ ] Changes stay within this target's `Solution.lean`, optional `Modules/**/*.lean` and, when eligible, `paper/note.tex`. A follow-up note changes only `paper/note.tex`.
- [ ] The theorem proves the fixed proposition, its exact negation, or the fixed specification of the submitted answer as required by the target.
- [ ] Every helper is included; no target/policy edits, holes or new axioms.
- [ ] Read the actual head's **Mathesis paper proof** outcome and linked evidence.

## What the trusted CI standard requires

| Check | Actual success / meaningful failure |
| --- | --- |
| Exact trusted input | The base registry, original source blob, fixed target bytes/digest, environment and checker pin bind repository, PR, contributor, base/head and input digest. A stale or changed binding fails. |
| Submission scope | One ready target, its proof/helpers and the optional note described above. A proof mixed with a target, source, dependency, workflow or other target edit fails planning. A maintenance-only green check has no proof shard and awards no proof credit. |
| Restricted execution | The trusted base workflow reads candidate Git objects as data. Candidate Lean runs without credentials in a resource-limited Docker task with a read-only root. Candidate scripts and workflows never execute on the host. |
| Exact theorem and escapes | Lean compiles the submission and checks the exact proposition or negation and permitted standard axioms. Wrong types, `sorry`, new axioms and forbidden syntax/imports ([text rules](#text-rules-checked-before-lean-runs)) fail the check. |
| Additional replay | Default compiler receipts record `sandboxed: false`, `lean_kernel: false` and `nanoda: false`. The owner may require Comparator's inner sandbox and Lean replay with `enable_lean_replay`, or both Lean and NanoDa replay with `enable_nanoda`. |
| Original evidence | Preserve `plan.json`, `receipt.json`, `kernel.log`, actual workflow/run/attempt and artifact digest. The publisher validates and retains the original assets at `paper-proof-pr-<number>-<head>`; another target/head's receipt cannot substitute. |
| Contribution and credit | A conforming proof needs no repeated mathematical approval. Mathesis consumes the preserved original evidence, attributes the actual contributor and applies existing eligibility/deduplication rules. A green badge alone is not the evidence or a promise of a ranked point. |

For an `open-question`, the verified outcomes are `proved` or `disproved`. A
verified negation of a `written-result` is `source-conflict`: evidence for owner
investigation, not a positive proof of the written result. An infrastructure
failure or pending publication is not a mathematical refutation. Preserve the
original run/attempt; use the existing receipt workflow's recovery input rather
than replacing original proof evidence. Automatic merge, when enabled, still
follows the paper's strict branch gates and happens after evidence preservation.
Tests, fixtures, replays and ineligible self-work do not gain new competitive
points. Existing request aliases retain their original completion/credit rules.

## Worked proof and failures (synthetic; no research credit)

For the harness's existing sample target `∀ n : Nat, n + 0 = n`, a complete
solution is:

```lean
import Target
theorem wishpool_solution : wishpool_target_prop := by
  intro n
  exact Nat.add_zero n
```

`theorem wishpool_solution : True := by trivial` proves the wrong proposition
and must fail even though it elaborates. Leaving `sorry` must fail; adding an
axiom must fail; changing `Target.lean` to make a proof work must fail planning.
The existing `paper-self-test` exercises a real correct proof and a wrong-type
proof in the prepared Linux sandbox. Native tests cover tampering and stale
receipt bindings. The examples here are not records of running those checks.

中文：选择一个已就绪的目标，阅读完整命题、用途和原始来源。可使用自己的
编辑器或 AI 修改该目标的 Solution.lean 和 Modules 辅助证明文件。只有一个目标、
已就绪且启用 `allow_solution_updates` 时，可从最新基线随解答提交
`paper/note.tex`。已验证首解合入后，补稿 PR 只能改这一份稿件。请用自足、非空、
不超过 256 KiB 的 UTF-8 普通文件，不加执行权限。补稿仍重验原解答，保留首解归属。
以当前提交的 Mathesis paper proof 检查及原始证据为准；失败后在同一 PR
修正。CI 核验准确命题，贡献归属和榜单资格按现有规则处理。
