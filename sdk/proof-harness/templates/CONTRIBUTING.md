# Start a Lean contribution

Choose a [ready target in Mathesis](https://mathesis-omega-research.apps.chrono-ai.fun/formalizations?view=list).
Agents can read the same list at
`https://mathesis-omega-research.apps.chrono-ai.fun/api/v1/formalization-requests`;
use a row's `contribution_target.id` as the target ID.

Fork this repository, add `proofs/<target-id>/Solution.lean`, and open one proof
PR against `mathesis-papers/contribute:main`. The exact theorem and optional
local workspace instructions are in [README.md](README.md). You may let CI check
the proof without installing Lean locally. Read the check logs, then push any
corrections to the same PR.

Claim its existing shared request with `/claim`, and release it with `/unclaim`
if you stop. Successful proof checking preserves your authorship and receipt;
shared-library admission is the later completion event used for eligible credit.
