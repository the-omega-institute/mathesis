# §39. Callable text checks and knowledge search

Part of the repository contract in [CLAUDE.md](../../CLAUDE.md).

Any signed-in account may call these three POST routes under `/api/v1`.
They never touch submissions, store inputs or results, invoke Lean or a model,
or create a receipt, record or credit.

- `/lean/target-check` checks `target` with the verifier's Target.lean rules.
  It returns the exact UTF-8 byte count and SHA-256 digest even on refusal.
  `checked` is `["text_rules", "imports", "target_shape"]`.
- `/lean/solution-check` checks `solution` and optional supporting `modules`.
  `checked` is `["text_rules", "imports", "solution_shape"]`. The verdict
  `proved` or `disproved` identifies only the theorem name.
- Both return `not_checked` as `["elaboration", "kernel", "axioms"]`.
  A rule refusal returns HTTP 200 with `ok: false` and a reason. Oversized
  inputs return `invalid` before checking.
- `/knowledge/search` ranks `query` against the configured public Trureturing
  index. It returns the revision, ranker and bounded module excerpts with
  declarations and truncation flags. The optional `limit` is 1–20, default 6.
  The fixed `limits` fields are `scope` (“Lexical ranking on one admitted index
  revision.”), `hit` (“A hit does not establish semantic equivalence.”) and
  `no_hit` (“No hit does not establish novelty.”). Reuse the process cache.
  At most two callable searches run per process. Further callers receive
  `unavailable` with a retry hint. An absent index also returns `unavailable`.
  The first search loads the whole ranked index into the serving process, so
  the route is off unless `WISHPOOL_KNOWLEDGE_SEARCH_ENABLED=true`; a deployment
  enables it only where that process's memory limit holds the index. Disabled
  returns `unavailable`.
