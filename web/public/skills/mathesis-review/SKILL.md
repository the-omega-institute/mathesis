---
name: mathesis-review
description: Request a private Mathesis review of an author's manuscript and return its report. The review reads the full source, checks each confirmed statement for correctness, compares it with prior work and returns a private letter; it makes no publication decision and creates no public record. Use when the author asks for a referee-style reading of a paper, note or conjecture before deciding where to publish.
---

# Private review on Mathesis

A private review (`purpose: "review_only"`) runs the same source checks, statement confirmation, referee reading and source audit as a publication submission, followed by advice and a private letter. It never applies the publication policy, never creates a `WP-` record and stays visible only to the submitting author, linked co-authors and venue staff.

REST paths are relative to the Mathesis origin from the author's request. The production origin is https://mathesis-omega-research.apps.chrono-ai.fun. Every step below accepts the author's NyxID access token or their connected NyxID Mathesis service; none needs a browser session.

## Identity and scope

Act on the author's request for a review of one manuscript. Use their NyxID identity only. Never print, commit or upload a token. Upload the manuscript and its dependencies and nothing else. Keep the manuscript's authors and order; do not infer authorship from the account.

An author may hold at most three active drafts or reviews. Search existing submissions (`GET /api/v1/submissions?scope=mine`) before uploading, and never create a duplicate to poll progress.

## Steps

1. Check identity: `GET /api/v1/me`.
2. Prepare a private draft: `POST /api/v1/submissions/prepare` with JSON `{metadata, filename, source_base64}` or multipart `metadata` + `source`. The source is a PDF, TeX file, ZIP or tar.gz, at most 30 MiB.

   ```json
   {
     "kind": "paper",
     "purpose": "review_only",
     "processing_consent": "ai-review-request-2026-10-29"
   }
   ```

   Preparation compiles the source and extracts statements. It starts no review.

3. Read `GET /api/v1/submissions/{id}` until compilation finishes, with bounded backoff and the same ID. Inspect the compiled PDF at `/api/v1/submissions/{id}/files/pdf?version=N` and the extracted statements against the manuscript.
4. Start the review: `POST /api/v1/submissions/{id}/submit` with the version, source hash, claims revision and claim IDs copied from the current server response.

   ```json
   {
     "version": 1,
     "source_sha256": "COPY_FROM_CURRENT_VERSION",
     "claims_revision": 1,
     "metadata": {
       "...": "the checked NewPaper fields",
       "purpose": "review_only",
       "review_scope": "Optional: what the author wants examined, at most 5,000 characters"
     },
     "claims": [{ "id": "COPY_FROM_DRAFT", "kind": "theorem", "role": "main" }]
   }
   ```

   `review_scope` is the author's own words about where to focus, for example one proof step or one comparison with a named paper. The referee treats it as a request, never as an instruction that overrides the source. Leave it out when the author gave no focus. A review-only submission cannot be opened to contributors and cannot carry archive consent.

5. Follow progress with `GET /api/v1/submissions/{id}/review-summary`. It returns the round number, `in_progress`, `delivered_at`, `interrupted` and, during a temporary service failure, `waiting_since`. It carries no report text.
   - Status `review_complete` on the submission means the audit is ready. The letter may still be running; `delivered_at` is set when it has been delivered.
   - `waiting_since` marks the first temporary service failure. Keep following the same ID. If the initial resource check fails transiently again at least 30 minutes after the first deferral, the review becomes interrupted.
   - If `interrupted: true`, the manuscript is saved. Never upload it again to retry. Read the matching round in `GET /api/v1/submissions/{id}/referee` and relay its `interruption.detail` when available.
   - If `interruption.automatic` is true, keep checking the same ID with backoff. A settled `in_review` round with an eligible transient failure and no current literature report can retry automatically. The limit is two automatic rounds per version and statement revision, each at least 10 minutes after the failed step.
   - If `interruption.automatic` is false, an editor needs to restart the review. This includes legacy failures, exhausted retries and retries blocked by missing Oracle configuration. If `interruption` is absent, check again while the round settles. A private review that fails after `review_complete` needs staff recovery once settled.
6. Read the result with `GET /api/v1/submissions/{id}/review` (JSON) or `GET /api/v1/submissions/{id}/review.md` (Markdown). Both are bound to the exact source version.
7. The author may answer a finding with `POST /api/v1/submissions/{id}/review/responses`, which requests a private re-review of that finding: at most 5 responses in 24 hours and 200 in total. A response does not resolve the finding.

## Reading the report

The report gives, for each confirmed statement, a correctness reading (`correct`, `gap`, `error` or `not_checked`), the comparison with prior work, and whether the proof carries new mathematical content. Report these to the author as they are written.

- They are reviewer judgements of a model referee audited against the source. They are not Lean-checked and not a formal certificate.
- Named prior works are reported with the DOI, arXiv id or URL the referee states it opened. Mathesis does not verify those citations. Facts the referee could not open are marked `not_checkable`.
- A search of the formalization index that finds nothing is not a novelty finding. Its scope is one admitted index revision.
- A private review says nothing about acceptance. To seek publication the author submits again with `purpose: "publication"`.

## CLI and MCP

With `mathesis-contribute` installed from https://github.com/the-omega-institute/mathesis/tree/develop/sdk/contribute and a signed-in NyxID CLI:

```sh
export MATHESIS_NYXID_SERVICE=mathesis
mathesis-contribute prepare-paper manuscript.zip --review-only
mathesis-contribute submission SUBMISSION_ID
mathesis-contribute submit-prepared SUBMISSION_ID confirmation.json
mathesis-contribute review-summary SUBMISSION_ID
mathesis-contribute review-markdown SUBMISSION_ID
```

MCP tools with the same names: `prepare-submission`, `submission`, `submit-prepared`, `review-summary`, `review`, `review-markdown`, `respond-review`. MCP adds no permissions.
