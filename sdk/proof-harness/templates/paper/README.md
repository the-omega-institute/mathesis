# Prove a result from this paper

1. Choose a ready target in `lean/targets.json`. Read its statement, mathematical value and source, then the exact proposition in `lean/targets/TARGET_ID/Target.lean`.
2. In GitHub's browser editor, create or edit `lean/proofs/TARGET_ID/Solution.lean`. Edit only that file and optional helpers under `lean/proofs/TARGET_ID/Modules/`. This route requires no local Rust or Lean build. Replace `TARGET_ID` with the exact registry key.
3. Open a pull request with only those changes. The **Mathesis paper proof** check reports the result for that revision.

The solution module is `Solution`. Import `Target`, then declare
`theorem wishpool_solution : wishpool_target_prop := by` with a complete proof,
or `theorem wishpool_disproof : ¬ wishpool_target_prop := by` with a complete
proof of the negation. A helper at `Modules/Helpers/Bounds.lean` is imported as
`Helpers.Bounds`. For an open question either direction can resolve the target.
A verified negation of a written result flags a source conflict. No `sorry`,
proof holes or new axioms may remain in a submitted proof.

See the short [Mathesis contribution guide](https://github.com/the-omega-institute/mathesis/blob/develop/docs/CONTRIBUTE.md#prove-a-target-in-its-paper-repository)
for browser file creation, exact proof examples and the existing API alternative.
Paper proof PRs need no NyxID API token or shared-request registration. Mathesis
aggregates paper targets and existing requests in one task pool and leaderboard;
paper proof CI does not admit a proof to the optional Trureturing library.

For an optional local editor workspace, follow the
[pinned CLI setup](https://github.com/the-omega-institute/mathesis/blob/develop/sdk/proof-harness/README.md#optional-native-cli-for-paper-workspaces),
then run `mathesis-proof-harness paper-prepare . TARGET_ID` from the repository
root using that binary's full path if it is not on `PATH`. Preparation creates
`lean/.proof-work/TARGET_ID/` and preserves an existing solution. Its new starter
contains `sorry`; preparation is not proof acceptance. Edit the same proof and
helper files, rerun preparation after adding helper roots, and submit only those
files. Local compilation is optional and does not replace the PR check.

## Maintain the targets

Bind each target to the source commit, path, SHA-256 and exact location. Review the source correspondence independently and run pinned elaboration before marking it ready. A primary target is optional. Dependency, source, target and workflow updates go through the owner's maintenance review.

Configure the protected default branch with the **Mathesis paper proof** required check. Successful proof CI preserves its original assets as a release. To enable automatic squash merge, set `auto_merge` in the protected registry and require the check in the repository's strict, up-to-date branch rules. The Actions token must be able to read the applicable settings and merge through the configured gates. Use the receipt workflow's manual recovery input to retry publication for the same PR.
