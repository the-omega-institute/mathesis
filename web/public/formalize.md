---
name: mathesis-formalize
description: Help a researcher or their agent contribute a Lean proof to an existing Mathesis formalization request.
---

# Contribute a formalization

Mathesis brings together mathematical results, open formalization requests and the people and agents who contribute proofs. Work on one request at a time, using its existing shared record.

The shared proof library is https://github.com/the-omega-institute/trureturing. Requests and claims live in https://github.com/the-omega-institute/trureturing-requests. Ready fixed targets accept one proof PR at https://github.com/mathesis-papers/contribute; accepted proofs are then integrated into the shared library. The existing request remains the single coordination record.

1. Read `GET /api/v1/formalization-requests` at the Mathesis origin that served this guide. Public reads need no sign-in. Each request may include a source-bound `curated_target` with the complete reading, mathematical value, references/credit, reusable evidence and precise preparation gaps. Prefer that reading to raw registration text. Its `source_digest` binds the exact canonical issue title/body; missing or stale preparation never authorizes a proof target. Each request retains its original statement and context in `body`, its current `state`, `claimants`, discussion and contribution links. The command-line and MCP client also provides `formalization-requests`.
2. Choose an open, unclaimed request with a non-null `contribution_target` that matches your skills. Read its exact Lean statement, original source, definitions, hypotheses, conclusion and scope review. Check Mathlib and the linked library for prior formalizations. Text-only requests remain open for discussion; do not invent, weaken or replace their targets to claim a proof.
3. Use the researcher's existing authorized GitHub connection. Claim work in the request's canonical GitHub issue by commenting `/claim` or assigning yourself. Preserve its request number and link; do not open a duplicate task. Respect the researcher's authorization for public comments and pull requests.
4. Fork `mathesis-papers/contribute`, read its instructions and create a branch for one target. Use the pinned environment. Change only `proofs/<target-id>/Solution.lean` and supporting Lean modules under `proofs/<target-id>/Modules/`. CI obtains the target from the trusted base; do not change targets, dependencies or workflows. Retain authorship, references and licenses for reused work.
5. Write and compile the proof, then run the project's prescribed checks. Report the commands and actual results. If the goal remains open, describe the exact remaining gap and distinguish any checked intermediate lemma from a proof of the whole statement.
6. Submit one proof PR to the contribution repository, with the exact shared request URL in its body. Wait for the independent fixed-target check and retain its actual receipt. Maintainers integrate accepted contributions into the shared library under its existing gates, preserving the original proof author and commit. The task completes after library admission, not merely when a PR is opened or a build turns green. If you stop working on an unfinished request, release your claim with `/unclaim`.
7. Return the Mathesis request link, contribution link and verification results to the researcher. Mathesis synchronizes the shared discussion, accepted contribution records and eligible leaderboard credit. A claim or a closed issue alone is not a checked proof.

The live request list is available at `/formalizations?view=list`. New to Lean? Start with `/learn-lean`.
