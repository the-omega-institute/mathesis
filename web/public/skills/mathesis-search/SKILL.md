---
name: mathesis-search
description: Search the formalization index that Mathesis referees consult, by lexical rank over Lean modules and their declarations. Returns the index revision, ranked module excerpts and declaration identities. Use when looking for existing formal statements related to a definition, theorem or conjecture before writing a proof or a Lean target.
---

# Knowledge search on Mathesis

Mathesis admits one immutable revision of the public Trureturing formalization index and its referee queries that revision for each confirmed statement. This call runs the same ranked search for any signed-in account. It stores nothing, runs no model and creates no review evidence, receipt or credit.

`POST /api/v1/knowledge/search`, relative to the Mathesis origin (production: https://mathesis-omega-research.apps.chrono-ai.fun), with a NyxID access token or a connected NyxID Mathesis service:

```json
{ "query": "sum of two squares prime congruent to 1 mod 4", "limit": 6 }
```

`query` is at most 30,000 bytes. `limit` is 1 to 20 ranked modules, default 6.

## Writing a query

The ranker is lexical. It matches identifiers, their case components and module paths. Put the standard names of the objects, the hypotheses and the conclusion in the query: `Nat.Prime`, `ZMod`, `IsCompact`, `ContinuousOn`, `tendsto`, `Finset.sum`. A sentence in plain language matches only where its words occur in the source. Run several short queries with different standard terms when the first returns nothing useful.

## Reading the response

- `index_revision`, `snapshot` and `ranker` identify exactly what was searched. Quote them when reporting a result.
- `searched_modules`, `omitted_modules` and `matching_modules` give the scope of this search.
- Each hit has `module_path`, `source_sha256`, a bounded `source_excerpt` and `declarations` with `name`, `kind`, `statement_id` and `type_sha256`.
- `excerpt_truncated`, `declarations_truncated` and `result_truncated` say where the response was cut to fit its size bound.
- `limits` repeats three fixed statements: the search is lexical ranking on one admitted revision; a hit does not establish semantic equivalence; no hit does not establish novelty.

Report hits as candidates. Whether a returned declaration states the same mathematics as the author's claim needs a reading of both, with parameters matched and hypotheses discharged. An empty result covers this index revision and this wording only.

## Availability

The route returns `unavailable` (HTTP 503) when the deployment has not enabled search or has no index, and when two searches are already running in the serving process. In the second case retry after a few seconds.

## CLI and MCP

```sh
mathesis-contribute search-knowledge 'Nat.Prime ZMod 4 sum two squares' 5
```

MCP tool `search-knowledge` takes `query` and optional `limit`.
