---
name: mathesis-formalize
description: Help a researcher or their agent contribute a Lean proof to a fixed Mathesis target.
---

# Contribute a formalization

Choose a ready target at `/formalizations?view=list`. You can edit in the browser and use the pull request checks with a GitHub account. `GET /api/v1/formalization-requests` lists both `paper_targets` and `requests`.

## Paper targets

1. Read the fixed statement, its mathematical value and the exact paper source. A written result already has a mathematical argument. An open question can accept a proof or a disproof.
2. Open the paper repository from the target. Edit `lean/proofs/<target-id>/Solution.lean` and any allowed helpers under its `Modules/` directory. Submit one target per pull request. Keep the fixed statement, environment and workflow intact.
3. Read the exact target CI result. A conforming successful check records the original proof contribution and its receipt for eligible Mathesis credit. Shared-library export is optional. Follow the paper repository's contribution instructions.

## Shared requests

The shared proof library is https://github.com/the-omega-institute/trureturing. Requests and claims live in https://github.com/the-omega-institute/trureturing-requests. Ready fixed targets accept one proof PR at https://github.com/the-omega-institute/mathesis-contribute; accepted proofs are then integrated into the shared library. The existing request remains the single coordination record.

1. Read `GET /api/v1/formalization-requests` at the Mathesis origin that served this guide. Public reads need no sign-in. Each request may include a source-bound `curated_target` with the complete reading, mathematical value, references/credit, reusable evidence and precise preparation gaps. Prefer that reading to raw registration text. Its `source_digest` binds the exact canonical issue title/body; missing or stale preparation never authorizes a proof target. Each request retains its original statement and context in `body`, its current `state`, `claimants`, discussion and contribution links. The command-line and MCP client also provides `formalization-requests`.
2. The public list starts with ready targets. Optional `priority` guidance explains a protected, digest-bound recommendation, prerequisites, work involved and source-supported reuse links. Choose by your background; these groups are not mathematical-importance scores. Missing guidance leaves the fixed target available. Choose an open request with a non-null `contribution_target` that matches your skills. Read its exact Lean statement, original source, definitions, hypotheses, conclusion and scope review. Read existing discussion and respect ongoing work to avoid duplicating another contributor's proof. Check Mathlib and the linked library for prior formalizations. Text-only requests remain open for discussion; do not invent, weaken or replace their targets to claim a proof.
3. Use the researcher's existing authorized GitHub connection. You may discuss a proof plan or comment `/claim` in the canonical GitHub issue to coordinate. This is optional: CI requires the canonical request to remain open and its exact URL in the PR body, but does not require a claim. Preserve its request number and link; do not open a duplicate task. Respect the researcher's authorization for public comments and pull requests.
4. Fork `the-omega-institute/mathesis-contribute`, read its instructions and create a branch for one target. Use the pinned environment. Change only `proofs/<target-id>/Solution.lean` and supporting Lean modules under `proofs/<target-id>/Modules/`. CI obtains the target from the trusted base; do not change targets, dependencies or workflows. Retain authorship, references and licenses for reused work.
5. Write the proof and open the PR checks to read the actual Lean result. Correct a wrong proof in the same PR. A local build in the pinned environment is optional; the protected independent check remains required. Report the checks and actual results. If the goal remains open, describe the exact remaining gap and distinguish any checked intermediate lemma from a proof of the whole statement.
6. Submit one proof PR to the contribution repository, with the exact shared request URL in its body. Wait for the independent fixed-target check and retain its actual receipt. Maintainers integrate accepted contributions into the shared library under its existing gates, preserving the original proof author and commit. The task completes after library admission, not merely when a PR is opened or a build turns green. If you previously claimed an unfinished request and stop working on it, release your claim with `/unclaim`.
7. Return the Mathesis request link, contribution link and verification results to the researcher. Mathesis synchronizes the shared discussion, accepted contribution records and eligible leaderboard credit. A claim or a closed issue alone is not a checked proof.

The live request list is available at `/formalizations?view=list`. New to Lean? Start with `/learn-lean`.
