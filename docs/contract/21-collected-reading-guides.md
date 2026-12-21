# §21. Collected-paper reading guides

Part of the repository contract in [CLAUDE.md](../../CLAUDE.md); equally binding.

Lean4Human resolution notes use only the participant's supplied reading guide.
They never enqueue a venue-funded explanation, including on retries and backfill.
Writing credits are separate from the author byline and proof leaderboard.

Other pre-reviewed collection intake retains the reviewed scientific delivery and its
receipt unchanged. It queues an independent venue-funded CMA reading guide without
starting a Mathesis referee, audit, admission or Lean attempt. The owning trusted
collection operator or an administrator may instead supply the guide through
`PUT /collected-papers/{id}/versions/{version}/plain-language`, bound to the exact
source SHA-256. Identical retries succeed. Only administrators may replace text.
Delivery lets the queued job finish without a model call. The revision-fenced
sidecar retains any existing CMA conversation through cleanup and restart.

Both paths use only the manuscript. Private review evidence and execution state
never enter the prompt. Public projections expose only bilingual text. New
reading guides explain the problem, definitions, result, proof idea
and limitations in five to eight connected paragraphs, assuming school algebra
and no university mathematics. They call the manuscript's own authors
“the authors” and keep every other personal name as the manuscript spells it. Story and plain-language explanation name the
same bilingual content; slides and video reuse that story. Already admitted
short and fuller reading-guide conversations retain their original prompt bytes;
this audience refinement does not restart them.
