# Prove a result from this paper

1. Choose a ready target in `lean/targets.json`. Read its statement, mathematical value and source.
2. From the repository root, run `mathesis-proof-harness paper-prepare . TARGET_ID` using the pinned Mathesis checker. Edit `lean/proofs/TARGET_ID/Solution.lean`. Put supporting Lean files under `Modules/` in that target's proof directory.
3. Open a pull request with only those changes. The **Mathesis paper proof** check reports the result for that revision.

Use `wishpool_solution` for a proof and `wishpool_disproof` for a proof of the negation. For an open question either can resolve the target. A verified negation of a written result flags a source conflict.

## Maintain the targets

Bind each target to the source commit, path, SHA-256 and exact location. Review the source correspondence independently and run pinned elaboration before marking it ready. A primary target is optional. Dependency, source, target and workflow updates go through the owner's maintenance review.

Configure the protected default branch with the **Mathesis paper proof** required check. Successful proof CI preserves its original assets as a release. To enable automatic squash merge, set `auto_merge` in the protected registry and require the check in the repository's strict, up-to-date branch rules. The Actions token must be able to read the applicable settings and merge through the configured gates. Use the receipt workflow's manual recovery input to retry publication for the same PR.
