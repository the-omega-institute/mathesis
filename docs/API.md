# Mathesis HTTP API

The browser and every other client use the same public routes. The web app is
served from the same origin as the API; there is no private route.

- Base path: `/api/v1`. JSON request and response bodies, except the two
  upload routes (`multipart/form-data`) and file downloads. Papers, notes and
  conjectures share the submission endpoint and record sequence.
- Authentication: the `wp_session` cookie (set by the NyxID sign-in flow) or
  `Authorization: Bearer <NyxID access token>` for machine clients.
- Cookie-authenticated `POST`/`PUT`/`PATCH`/`DELETE` requests must carry an
  `Origin` header equal to the deployment's public origin (browsers do this).
- Errors are `application/problem+json`:

```json
{ "type": "urn:wishpool:problem:conflict", "title": "conflict", "status": 409,
  "detail": "awaiting S2: S2 needs a human report", "code": "conflict" }
```

| `code` | status |
|---|---|
| `not_authenticated` | 401 |
| `forbidden` | 403 |
| `not_found` | 404 (also returned for papers the caller may not see) |
| `invalid` | 422 |
| `conflict`, `stale_revision` | 409 |
| `unavailable` | 503 |

- Listings return `{ "items": [...], "next_before": "<cursor>" | null }`, newest
  first. Pass `?before=<cursor>&limit=<1..100>` for the next page.
- Absent optional fields may be omitted or `null`.
- Contract 3 review rounds expose `review_contract: 3` and
  `review_method: "trureturing-content-2026-10-15"`. Audited claims and S3 escape
  assessments carry private structured `methodology` evidence. `ProofShape` now
  includes `undetermined`; decision reasons include `insufficient_evidence` and
  `insufficient_utility`, each with `claim` and `detail`. Dossier schema 2 remains
  additive. Historical rounds omit methodology and retain their original meaning.
  See [REVIEW_METHODOLOGY.md](REVIEW_METHODOLOGY.md) for fields and policy.
- Timestamps are RFC 3339 UTC strings. Enums are `snake_case` strings; tagged
  unions carry their tag in the field named below (`state`, `outcome`,
  `decision`, `stage`, `kind`, `output`, `reason`).

## Sign-in (`/auth`, served by the binary)

| Method | Path | Behaviour |
|---|---|---|
| GET | `/auth/login?return_to=/path` | 302 to NyxID (authorization code + PKCE). `return_to` must be a same-origin path. |
| GET | `/auth/callback` | NyxID redirect target. Sets `wp_session`, 302 to `return_to`. |
| GET | `/auth/session` | `{ "authenticated": false, "donations_enabled": bool, "dev_sign_in": bool }` or `{ "authenticated": true, "person": Person, "donations_enabled": bool, "dev_sign_in": bool }`. `dev_sign_in` is true only in local development mode, where `/auth/login?as=<name>` signs in as `dev:<name>` without a provider. |
| POST | `/auth/logout` | 204; clears the session. |
| GET | `/auth/donate?cap=<tokens>&model=<name>` | Signed in, same-site navigation only. Incremental NyxID consent for delegated model access; 302 back to `/contribute`. |

## The life of a paper

Problem-centred discovery uses two public read routes:

| Method | Route | Result |
|---|---|---|
| GET | `/research-problems?limit=25&before=...` | Stable source problem summaries, the count of public accepted and collected works, and independently scoped resolution status. A curated problem or a problem named by collected works carries `source: {kind, locator, year?}`. A curated problem has `status` `curated_open` or `curated_partially_resolved` with `status_as_of` (a date): the curator's dated reading, never a Mathesis audit result. |
| GET | `/research-problems/{id}?before=...` | Original problem descriptions and a page of up to 25 public works: accepted papers/notes in `notes`, with named results, source evidence and contribution credit, and collected works in `collected_notes`, each `{work, title, authors, version, published_on, license, public_path, lean?}` at its current public version. `next_before` continues the page. A directly collected problem adds `curated`: `{name, statement, background?, posers, posers_unknown?, source, status, status_as_of, status_evidence: [{url, checked_on, observed}], msc, directions, source_license, license, version, published_on, lean_target?}`. `lean_target` is the collection operator's Lean statement, `{state: checking\|elaborated\|refused, digest, correspondence, vocabulary: mathlib\|own_definitions, text?, toolchain?, checked_at?, reason?}`: `text` only once the independent verifier elaborated it, never a statement confirmed by the original poser or a proof. |
| POST | `/collected-problems` | Trusted collection operators (`WISHPOOL_INTERNAL_SUBJECTS`) only; others receive `403`. Body: a `mathesis.collected-problem.v1` envelope. Returns `{schema, status: "collected", problem_id, version, research_problem, public_path, request_digest}`. The same content returns the same receipt; changed content under a published version, a stale predecessor or a changed name/source is `409`. No review, record, proof job or credit. An optional `problem.lean_target: {text, correspondence}` is the curator's own Lean statement; a worker job has the independent verifier elaborate it. |

Public paper responses optionally include `problems: [{id,title}]` for backlinks.
Public collected-paper responses (`GET /collected-papers`,
`GET /collected-papers/{work}?version=N`) include `problem_links` when the work
names problems: one `{id,title}` or `null` per `problems` entry, in order. Their
`pdf` and `source` objects each contain `{url, bytes, sha256}` for the exact stored
file; the byte size and digest are additive public descriptors.
Problem IDs persist across note revisions. Private drafts and private reviews do
not enter this directory. Existing `/conjectures` and proof-attempt routes retain
their Lean target/verification semantics. See [PROBLEMS_AND_NOTES.md](PROBLEMS_AND_NOTES.md)
for identity, optional source descriptions, version snapshots and credit, and
[COLLECTED_PROBLEMS.md](COLLECTED_PROBLEMS.md) for the curated problem envelope,
its limits and the meaning of a curated status.

1. **Upload** (`POST /submissions`): the author sends the LaTeX source (`.tex`,
   `.zip` or `.tar.gz`, at most 30 MB) and metadata. The server reads the title,
   authors, abstract and every theorem-like environment. The paper is a
   `draft`; its statements are in `extracted`. The PDF compiles in the
   background and S0 (source) is filed.
2. **Confirm** (`POST /submissions/{id}/claims`): the author confirms each
   extracted statement (kind, main result or supporting, dependencies) or
   excludes it. Papers/notes require a proved main result; conjectures require
   a main conjecture/question. Typed conjectures are generated `.tex` sources,
   with a single main conjecture, and still require this author confirmation.
   The submission goes `in_review`; confirmed statements are `claims`.
3. **Review**: GPT Pro referees the confirmed version; Codex audits its report
   against the source. Layer 2 files machine S2/S3 from the audit and applies
   `Policy::decide` automatically, then advice and a letter follow. The letter is
   delivered automatically in-app. Lean probes follow only accepted letters;
   publishing files still requires author agreement. Editors remain optional.

4. **Decision** (`POST /submissions/{id}/decision`): the threshold is applied.
   Accepted papers get a record `WP-<year>-NNNN` and a public page; others are
   `not_accepted` with reasons, kept private, and may upload a new version.
5. **After acceptance**: the upload checkbox already selected public/private
   (default public). Public mathematical details appear at the decision, before
   the letter and Lean. The author may change visibility with `PUT /visibility`.
   Papers/notes retain approved proof formalization. Conjectures receive an
   independently elaborated Lean target after the delivered letter; the submitting
   author confirms its exact digest in a cookie session or rejects with a correction
   for regeneration. A new version voids target confirmation. Attempts use only the confirmed Target.lean.

The final confirmation may include `archive_consent: "public-archive-2026-11-12"`.
Layer 2 stores this exact marker, the server time, the source version and its
SHA-256. The field is optional, so legacy clients, manuscript deliveries and
private reviews keep their existing behaviour. The submitting author may grant
the same one-way consent later in a cookie session. A new manuscript version
starts without consent.

**Threshold** (`GET /policy`, `api/crates/layer2-core/src/policy.rs`): accept
when some main result carries an escape witness (judged `content`) and the
literature check found no work that states it (`same`) or directly implies it
(`implies`); or when a main result settles a named, sourced open problem that
the literature had not settled. Short notes use the identical rule. Conjectures
are accepted for `open_conjecture` iff at least one main open claim has an audited
well-posed, open, content reading. Human-stage and endorsement gates are unchanged.

## Routes

| Method | Path | Who | Body → Response |
|---|---|---|---|
| GET | `/policy` | anyone | → `{ policy, stages: [{stage, code, title, description}] }` |
| GET | `/me` | signed in | → `Person` |
| GET | `/people` | admin | → `Listing<Person>` |
| PUT | `/people/{id}/roles` | admin | `{ roles: Role[] }` → `Person` |
| POST | `/submissions` | signed in | multipart: `metadata` (JSON `NewPaper`), `source` (file; omitted for typed conjecture) → 201 `Submission` |
| GET | `/submissions?scope=mine\|removed\|queue\|all` | signed in; `queue`: staff; `all`: admins only | → `Listing<Submission>`; `mine` excludes removed work, `removed` lists the caller's removed withdrawn work |
| GET | `/submissions/{id}` | authors, staff | → `Submission` |
| POST | `/submissions/{id}/claims` | submitting author | `{ claims: ClaimConfirmation[] }` → `Submission` |
| POST | `/submissions/{id}/lean-statement/response` | submitting author, cookie session only | `{ digest, confirm: bool, comment?: string }` → `Submission`; reject requires comment and queues a new attempt |
| POST | `/submissions/{id}/versions` | submitting author (draft, in review, not accepted, accepted with pinned publication) | multipart: `source` (file), `note` (text), `processing_consent` (current version string) → `Submission` (back to `draft`) |
| POST | `/submissions/{id}/withdraw` | submitting author (draft, in review) | → `Submission` |
| DELETE | `/submissions/{id}` | submitting author, withdrawn only | → `Submission`; reversibly removes it from My work without changing source, delivery receipt or withdrawal state |
| POST | `/submissions/{id}/restore` | submitting author, withdrawn only | → `Submission`; restores the same record to My work |
| PUT | `/submissions/{id}/contributors` | submitting author | `{ open: bool }` → `Submission` |
| PUT | `/submissions/{id}/visibility` | submitting author, accepted | `{ visibility: "public"\|"private" }` → `Submission` |
| GET | `/submissions/{id}/review-summary` | authors, staff | → `ReviewSummary`: current round/version/claims revision, delivered_at, in_progress, interrupted, has_execution_limits; no report bodies |
| GET | `/submissions/{id}/referee` | authors, staff | → `RefereeView`; authors receive report/audit/probe projections plus sent letters; no advice, drafts or files |
| POST | `/submissions/{id}/referee/restart` | editors, in review | → `RefereeFile`; 409 while the current round is unsettled |
| POST | `/submissions/{id}/referee/letters` | editors, any status except withdrawn | `{ subject, body, note?, assessment? }` → 201 `FeedbackLetter` (in-app delivery) |
| GET | `/submissions/{id}/analysis` | authors, staff | → `PaperAnalysis` |
| GET | `/submissions/{id}/files/pdf?version=` | authors, staff; anyone for accepted public publication inputs | → `application/pdf` (inline) |
| GET | `/submissions/{id}/files/source?version=` | authors, staff | → the uploaded archive (attachment) |
| POST | `/submissions/{id}/stages/{stage}/reports` | editors (human), reviewer accounts (machine, with `filed_by`) | `{ report: ReportDraft, filed_by?: {engine, model?} }` → `Submission` |
| POST | `/submissions/{id}/claims/{claim}/judgements` | editors | `{ shape, witnesses, rationale }` → 201 `ClaimJudgement` |
| POST | `/submissions/{id}/escape/adopt` | editors | → `Submission` (S3 filed from settled judgements) |
| GET | `/submissions/{id}/decision` | authors, staff | → `Decision` (preview) |
| POST | `/submissions/{id}/decision` | editors | → `Submission` |
| GET, POST | `/submissions/{id}/endorsements` | GET authors, staff; POST endorsers | `NewEndorsement` → 201 `Endorsement` |
| POST | `/submissions/{id}/formalization/items` | editors, accepted | `{ claim, reason }` → `Submission` |
| POST | `/submissions/{id}/formalization/items/{claim}/response` | submitting author | `{ approve: bool, reason?: string }` → `Submission` |
After an author approves an item, Mathesis prepares an exact Lean target. Once
the author confirms that target, proof work is resumable: each CMA continuation
round reuses the saved Lean target and the independent verifier's latest result.
Only a verifier receipt can expose a proof publicly; a model response is never
treated as a proof.
| PUT | `/submissions/{id}/conjectures/{claim}` | editors, accepted | `{ state: ConjectureState }` → `Submission` |
| POST | `/submissions/{id}/tasks` | editors; the author opted in | → `{ created, existing }` |
| GET | `/papers` | anyone | → `Listing<PaperSummary>` |
| GET | `/papers/{record}` | anyone | → `PublicPaper` |
| GET | `/papers/{record}/landing.html` | anyone | Stable HTML landing page with Scholar citation metadata and abstract |
| GET | `/papers/{record}/pdf` | anyone | Stable latest public PDF URL for the record |
| GET | `/papers/{record}/source` | anyone, only for an accepted public version with archive consent | Exact frozen manuscript source bytes |
| POST | `/papers/{record}/archive` | administrators | `{ doi, pdf_sha256, source_sha256 }` → `PublicPaper`; verifies both stored files and attaches the DOI once |
| POST | `/submissions/{id}/archive-consent` | submitting author, cookie session only | `{ marker: "public-archive-2026-11-12" }` → `Submission`; grants one-way consent for the current publication version |
| GET | `/sitemap.xml` | anyone | XML sitemap containing public paper landing pages |
| GET | `/conjectures?limit=&before=&status=open\|solved\|disproved` | anyone | → `Listing<ConjectureSummary>`; submitted conjectures and audited paper problems, newest record/claim first |
| GET | `/tasks?kind=&status=&submission=&holder=` | signed in | → `Listing<Task>` |
| GET | `/tasks/{id}` | staff; contributors while the author keeps the paper open | → `TaskContext` |
| POST | `/tasks/{id}/lease` | signed in, not an author | optional `{ mode: "own_agent" }` (legacy hosted leases cannot be created) → `Task` |
| DELETE | `/tasks/{id}/lease` | lease holder | → `Task` |
| POST | `/tasks/{id}/contributions` | lease holder | `NewContribution` → 201 `{ contribution, nature }` |
| GET | `/contributions?task=&contributor=&status=&kind=` | signed in | → `Listing<Contribution>` |
| POST | `/contributions/{id}/review` | editors | `{ accept: bool, note }` → `Contribution` (literature checks and probes) |
| GET | `/contributors?contributor=` | anyone | → `Credit[]` |
| GET, PATCH | `/donation` | signed in | PATCH `{ monthly_cap?, status?: "active"\|"paused"\|"revoked" }` → `DonationGrant \| null` |

`stage` in paths is `hygiene`, `literature` or `escape` (`claims` belongs to
the author's confirm route). Stage codes: S0 hygiene (source), S1 claims
(statements), S2 literature, S3 escape.

## Types

The optional paper `doi` is its existing persistent identifier, for example
`10.48550/arXiv.2609.33421` or a journal DOI. Uploads accept a bare DOI, a DOI
resolver URL, or a `doi:` prefix. Layer 2 trims surrounding whitespace and
strips the prefix; an empty value is absent. The bare DOI must start with
`10.`, have a slash with a non-empty suffix, contain no whitespace, and be at
most 256 characters. Invalid values return `invalid` with `"<value>" is not a DOI`.

```ts
type Role = "editor" | "endorser" | "reviewer" | "admin";
type Person = { id: string; display_name: string; email?: string; picture?: string;
  orcid?: string; affiliation?: string; roles: Role[]; created_at: string; last_seen_at: string };

type SubmissionKind = "paper" | "note" | "conjecture" | "methodology";
type TypedConjecture = { title: string; statement: string; background?: string; origin?: string };
type NewPaper = {
  title?: string;              // supplied title; required for PDF (max 1,000 characters)
  abstract_text?: string;      // overrides source abstract (max 20,000 characters)
  processing_consent: "ai-review-2026-10-11"; // required explicit agreement
  archive_consent?: "public-archive-2026-11-12"; // explicit publication/archive consent
  kind?: SubmissionKind;          // default paper; also defaults on stored submissions/records
  make_public_after_acceptance?: boolean; // default true, maps to public/private
  typed_conjecture?: TypedConjecture | null; // conjecture only, mutually exclusive with source file
  ai_disclosure: { level: "none" | "assisted" | "substantial" | "primarily"; statement: string };
  authors?: Author[];          // overrides \author
  msc?: string[];              // e.g. "11B83"
  doi?: string | null;         // persistent identifier, when the paper already has one
  open_to_contributors?: boolean;
};
// Reader projections write `name` as "Given Family": a stored single-comma "Family, Given"
// is shown reordered; every other name, and every stored or submitted value, is unchanged.
type Author = { name: string; person?: string; orcid?: string; affiliation?: string; google_scholar?: string; website?: string };

type ClaimKind = "contribution" | "theorem" | "proposition" | "lemma" | "corollary" | "claim" | "conjecture" | "question";
type Claim = { id: string /* C1, C2, … */; kind: ClaimKind; label: string; latex_label?: string;
  statement: string /* LaTeX */; role: "main" | "supporting"; has_proof: boolean; section?: string;
  depends_on: string[]; settles?: { name: string; source: Source } };
type ClaimConfirmation = { id: string; kind: ClaimKind; role: "main" | "supporting";
  depends_on_conjectures?: { record: string; claim: string }[];
  depends_on?: string[]; settles?: { name: string; source: Source } | null; excluded?: boolean };
type Source = { kind: "doi" | "arxiv" | "hexagon" | "zenodo" | "oeis" | "url" | "personal" | "named_work"; locator: string; year?: number };

type Submission = {
  processing_consent?: {version: string; at: string} | null; // private; absent on legacy records
  kind: SubmissionKind;
  lean_statements: LeanStatementAttempt[]; // defaults empty on older documents
  id: string; submitter: string; title: string; abstract_text: string; authors: Author[];
  ai_disclosure: NewPaper["ai_disclosure"]; msc: string[]; doi?: string;
  versions: PaperVersion[];   // the last is current
  extracted: Claim[];         // read from the current version, awaiting confirmation
  claims: Claim[];            // confirmed
  claims_revision: number;
  reports: StageReport[];     // append-only; the latest per stage for the current claims counts
  status: { state: "draft" } | { state: "in_review" } | { state: "accepted"; record: string }
        | { state: "not_accepted" } | { state: "withdrawn" };
  decision?: Decision;
  open_to_contributors: boolean;
  analysis_visibility: "undecided" | "public" | "private";
  formalization: { repository?: string; items: FormalizationItem[] };
  conjectures: ConjectureFollowUp[];
  published_progress?: { version: number; claims_revision: number;
    formalization: Submission["formalization"]; conjectures: ConjectureFollowUp[];
    publication?: Submission /* pinned inputs for a legacy record, captured on revision */ };
  created_at: string; updated_at: string; revision: number };
type PaperVersion = { number: number; archive: Blob; filename: string; main_file: string;
  archive_consent?: { marker: "public-archive-2026-11-12"; at: string; version: number; source_sha256: string };
  archive_record?: { citation: { doi: string; concept_doi?: string }; pdf_sha256: string; source_sha256: string; checked_at: string };
  pdf?: Blob; compile_error?: string; parse_warnings: string[];
  macros: Record<string, string>;   // preamble math macros, KaTeX syntax ("\\rep": "\\operatorname{rep}")
  note: string; uploaded_at: string };
type Blob = { id: string; bytes: number; sha256: string };

type PublicArchive = {
  licence: "CC-BY-4.0";
  consent_time: string;
  marker: "public-archive-2026-11-12";
  doi?: string | null;
  concept_doi?: string | null;
  pdf: { bytes: number; sha256: string; url: string };
  source: { bytes: number; sha256: string; url: string };
};

type StageReport = { stage: "hygiene" | "claims" | "literature" | "escape";
  outcome: { outcome: "pass" } | { outcome: "fail"; reason: RejectReason } | { outcome: "needs_human"; question: string };
  summary: string; payload: StagePayload; evidence: Evidence[];
  reviewer: { kind: "human"; person: string } | { kind: "machine"; account: string; engine: string; model?: string };
  claims_revision: number; filed_at: string };
type StagePayload =
  | { stage: "hygiene"; checks: { name: string; passed: boolean; detail: string }[] }
  | { stage: "claims"; claims: Claim[] }
  | { stage: "literature"; prior: PriorWork[]; searched: string[] }
  | { stage: "escape"; assessments: EscapeAssessment[] };
type ReportDraft = { outcome: StageReport["outcome"]; summary: string; payload: StagePayload; evidence?: Evidence[] };
type PriorWork = { claim: string; source: Source; relation: "same" | "implies" | "related"; note: string };
type EscapeAssessment = { claim: string; shape: "bind_only" | "content"; witnesses: string[]; rationale: string;
  correctness?: "correct" | "gap" | "error" | "not_checked";
  conjecture?: ConjectureReading | null;
  escape_rate?: { arena: string; before: Ratio; after: Ratio; artifact: string } };
type RejectReason = { reason: "hygiene"; detail: string } | { reason: "known_result"; claim: string; prior: Source }
  | { reason: "bind_only" } | { reason: "no_main_result" }
  | { reason: "incorrect_result"; claim: string } | { reason: "unchecked_result"; claim: string }
  | { reason: "conjecture"; detail: string } | { reason: "out_of_scope"; detail: string };
type Decision = { decision: "pending"; awaiting: StageReport["stage"]; detail: string }
  | { decision: "accept"; basis: "escape_witness" | "open_problem_settlement" | "open_conjecture" }
  | { decision: "not_accepted"; reasons: RejectReason[] };

type ClaimJudgement = { id: string; submission: string; claim: string; claims_revision: number;
  shape: "bind_only" | "content"; witnesses: string[]; rationale: string;
  reviewer: StageReport["reviewer"]; task?: string; filed_at: string };
type PaperAnalysis = { submission: string; main_results: number; main_with_content: number;
  main_known: number; open_statements: number; formalized: number;
  claims: { claim: string; kind: ClaimKind; role: "main" | "supporting"; label: string;
    prior: PriorWork[]; known: boolean; assessment?: EscapeAssessment;
    judgement?: { shape?: "bind_only" | "content"; standing: "confirmed" | "corroborated" | "proposed" | "disputed";
                  witnesses: string[]; judgements: number };
    formalization?: ItemState }[] };

type FormalArtifact = { repository: string; commit: string /* 40 hex */; declarations: string[] };
type ItemState = { state: "proposed" } | { state: "approved" } | { state: "declined"; reason: string }
  | { state: "in_progress" } | { state: "verified"; artifact: FormalArtifact; axioms: string[]; contribution?: string };
type FormalizationProgress = {
  state: "target_preparing" | "awaiting_author" | "proof_queued" | "in_progress" |
    "partial" | "verified" | "blocked";
  target_digest?: string; toolchain?: string; attempts: number;
  completed_lemmas: string[]; remaining_obligations: string[];
  next_step?: string; note?: string; updated_at: string;
};
type FormalizationItem = {
  claim: string; reason: string; state: ItemState;
  progress?: FormalizationProgress; updated_at: string
};
// Once an author confirms a target, the service keeps proof work resumable.
// CMA output is private working material; only an independent verifier can
// produce the public proof receipt. `progress` is a compact author-facing
// summary and does not expose provider, token, run or workspace details.
type ConjectureState = { state: "screening" } | { state: "taken_up" } | { state: "not_pursued"; reason: string }
  | { state: "settled"; outcome: "proved" | "disproved" | "partial"; summary: string; evidence: Evidence[] };
type ConjectureFollowUp = { claim: string; state: ConjectureState; updated_at: string };

// Only record/title/authors/kind are present for private or undecided records.
type PaperSummary = { record: string; title: string; authors: Author[]; kind: SubmissionKind;
  submission?: string; abstract_text?: string; msc?: string[]; doi?: string | null;
  archive_consent?: boolean;
  basis?: "escape_witness" | "open_problem_settlement" | "open_conjecture";
  accepted_at?: string; main_results?: number; lean_verified?: number };
type PublicPaper = { summary: PaperSummary; archive?: PublicArchive; materials?: PaperMaterials;
  publication?: { version: number; claims_revision: number }; // immutable accepted inputs, public only
  confirmed_error_reports?: number;
  versions?: { number: number; uploaded_at: string; has_pdf: boolean; source_is_pdf?: boolean }[];
  claims?: { id: string; kind: ClaimKind; role: "main" | "supporting"; label: string; statement: string;
    section?: string | null; depends_on: string[]; lean?: FormalArtifact | null }[];
  formalization_repository?: string;
  macros?: Record<string, string>;
  new_content?: { claim: string; lemmas: string[] }[];
  lean_statements?: { claim: string; lean: string; digest: string; toolchain: string }[] };
type ConjectureSummary = { record: string; claim: string; title: string; statement: string;
  source: string; status: "open" | "solved" | "disproved"; attempts: number; solver: Entrant | null; // whitespace-folded to one line
  lean_statement_status: "none" | "awaiting_author" | "confirmed" };
type ConjectureReading = {
  well_posed: boolean; well_posed_reason: string;
  status: "open" | "known_true" | "known_false" | "special_case_of_known" | "unclear";
  status_reason: string;
  named_works: string[]; // names reported by the referee/auditor, never verified bibliography
  escape: "content" | "bind_only"; escape_reason: string; suggestions: string[];
};
type LeanStatementAttempt = { claim: string; version: number; claims_revision: number;
  lean: string; digest: string; // SHA-256 over the exact Lean UTF-8 source, lowercase hex
  toolchain: string; reading: string; created_at: string;
  response: { state: "awaiting_author" }
    | { state: "confirmed"; author: string; at: string }
    | { state: "rejected"; comment: string; at: string } };

type TaskKind = "judge_escape" | "literature_check" | "probe"; // legacy stored "formalize" remains readable, cannot be leased/submitted
type Task = { id: string; kind: TaskKind; target: { submission: string; claim: string };
  dedupe_key: string; title: string; contributors: string[];
  status: { state: "open" } | { state: "leased"; lease: { holder: string; mode: "own_agent" | "hosted"; until: string } }
        | { state: "submitted"; contribution: string } | { state: "done"; contribution: string } | { state: "closed"; reason: string };
  created_by: string; created_at: string; updated_at: string; revision: number };
type TaskContext = { task: Task; paper_title: string; abstract_text: string; claim: Claim;
  dependencies: Claim[]; repository?: string; pdf_public: boolean; nature: string;
  macros: Record<string, string> };
type NewContribution = { agent: { tool: string; model: string };
  output: { output: "judgement"; shape: "bind_only" | "content"; witnesses: string[]; rationale: string }
        | { output: "literature"; prior: PriorWork[]; searched: string[]; summary: string }
        | { output: "probe_note"; note: string };
  tokens?: { input: number; output: number } };
type Contribution = { id: string; task: string; kind: TaskKind; contributor: string; mode: "own_agent" | "hosted";
  agent: { tool: string; model: string }; output: NewContribution["output"] | { output: "pull_request"; url: string }; // historical output only
  tokens?: { input: number; output: number; metered: boolean };
  status: { state: "submitted" } | { state: "verified"; detail: string } | { state: "rejected"; reason: string };
  submitted_at: string; updated_at: string; revision: number };
type Credit = { contributor: string; verified: number; submitted: number; rejected: number;
  verified_formalizations: number; metered_tokens: number; reported_tokens: number };
type DonationGrant = { donor: string; monthly_cap: number; model: string; period: string; used: number;
  status: "active" | "paused" | "revoked"; created_at: string; updated_at: string; revision: number };
```

## Visibility

- A paper in draft, in review, not accepted or withdrawn is visible to its
  authors and to staff (editors, reviewer accounts, admins) only.
- When the author sets `open_to_contributors`, signed-in contributors can read
  each statement, its dependencies, and the paper's title and abstract through
  the task routes, while the paper is in review. Closing it closes the tasks.
- The upload checkbox defaults to public for all kinds; authors may change it
  later. Accepted public records expose mathematical statements/dependencies,
  audited-correct main-content witness lemmas, verified Lean proof artifacts and
  author-confirmed conjecture target text. A target does not earn a Lean ✓ proof
  badge. Reviews, correctness labels, per-statement comments, rationale, audit
  summaries, full reports, letters, advice and follow-up text are never public.
- Accepted private and legacy undecided records serialize only a summary with
  record, title, authors and kind. Statements, abstract, DOI, version metadata,
  mathematical details and PDF remain private.


Public list cards include `new_results` (audited correct main content results,
excluding known results) and `lean_verified`. Conjecture summaries also carry
kind, authors, acceptance date, source record/claim, status, attempt count and
current solver. `lean_verified` there counts successful solution checks of the
current confirmed target; elaborating a target alone adds no proof count.

Public paper details include `confirmed_error_reports`, counting confirmed reports
for the immutable published version and claims revision. Private records omit
the field. The notice does not expose a private audit or change historical acceptance.
An explicit main-result audit of `gap`/`error` gives `incorrect_result`;
`not_checked` gives `unchecked_result`. Both block a new publication decision
even if another main result has new content. Historical assessments without a
correctness field keep their legacy editor-policy interpretation.

The binary serves `/healthz` for liveness and `/readyz` for readiness. API-only
readiness checks storage; worker/all roles also check configured execution
dependencies. Read-only resource checks do not prove model execution. See
[operations](OPERATIONS.md) for diagnostics and status meanings.

## Referee rounds and sent feedback

A referee round binds one `version` and `claims_revision`. Layer 2 enforces
referee → audit → applied decision → advice → delivered letter → accepted-only
formal ordering. Settled steps (`done`, `failed`, `skipped`) are immutable.
Editors may restart settled reviews while the paper is in review; the internal
worker services begin idempotently, fence revisions, and resume durable work.
The audit recommendation is feedback, never a publication decision.

Codex on CMA checks inline source and the referee's JSON/full text, with network access. Layer 2
appends audit-derived S2 prior works and S3 main-result assessments together under
the submission fence, then applies the same `Policy::decide` path as editors.
Named prior works use source kind `named_work`, retaining the reported name
without creating a DOI/URL. Only `correct` main results can carry escape witnesses or ground a named open
problem settlement. Default human stages are `{Claims}`; the configurable human
requirement remains. Report replay and decision application are idempotent,
including a restart after immutable record insertion but before status saving.
Advice runs for every audited paper after the decision, regardless of verdict.
The letter states acceptance with record id, or non-acceptance with published
reasons, then audited feedback and suggestions. It contains no Lean results.
A completed letter step atomically stores a sent letter: `round` set, assessment
= audited verdict, sender = auditor, `edited=false`. No SMTP email is sent.
Formal probes run after delivery only for accepted papers/notes. Accepted
conjectures use durable `lean_statement` jobs and the same configured Lean
workspace/formal timeout. The binary elaborates `Target.lean`: `import Mathlib`,
confirmed definitions, and `def wishpool_target_prop : Prop := <statement>`,
with no proof holes and an independent compiler/axiom receipt. Source, digest, toolchain and interpretation
are stored; cookie-only author responses bind the current digest and version.
Bearer authentication (even alongside a cookie) cannot confirm or reject a target;
missing provenance also refuses confirmation. Wrong/stale digests return 409,
Bearer returns 403, and blank rejection corrections return 422. A rejection queues
regeneration with the author's comment. An admitted problem from an accepted public
paper uses its own independent referee/audit report to prepare a target, including
older papers without a primary delivered letter. Only author-confirmed targets may be
solved through verifier attempts; editorial `taken_up`/`settled` follow-ups remain private and do not award solve points. No second letter is
required; publishing proof files still needs author agreement.

Staff receive the full file. Submitter and linked co-authors receive rounds with
`referee`, `audit`, and `formal` states, and sent letters. Their projection omits
`advice` and `letter` drafts, provider/admission metadata and failure details.
A done formal result is only `{attempts: [{claim, outcome, theorem?}]}`: no Lean
source, axioms, notes, compiler logs or toolchain. Other callers get 404, including
contributors and readers of an accepted public paper. Older stored rounds
without `audit` read as skipped with reason `not part of this round`.

After an actual letter for the same round has been delivered, authors and staff
also receive `formalization_suggestions` when both audit and advice are complete.
It selects at most ten distinct candidates whose same-round audit marked the
claim correct, with a nonempty plan. The projection includes only the claim,
feasibility and at most 3,000 Unicode characters of the mathematical plan;
`excerpt` records truncation. It excludes sketches, library inventories and
provider fields. No letter means no suggestions projection. These are
recommendations, not author-approved work, proof receipts or public credit.
The client matches candidates to proved claims of the current source version.

After same-round letter delivery and completed audit/advice, `research_suggestions`
projects each nonempty improvement as `{claim?, kind, suggestion, progress, status, excerpt}`,
plus optional `rank`, `target_statement`, `feasibility`, `risk` and `prior_work` below.
Suggestion and bounded completed-progress text are limited to 6,000 Unicode characters
per item; `excerpt` records suggestion truncation. New target fields are preserved whole
from sanitized advice (oversized fields are dropped before storage). The projection
omits the internal summary, staff-only `value` reading, execution evidence, sketches
and provider metadata. Its delivery and selection rules are unchanged. The detailed
author report and Markdown download include the target fields in rank order; the short
preview keeps its existing whole-sentence limits. No storage migration or re-review is required.

New rounds pin `letter_contract: 4`: mathematical sections use Review analysis,
Suggestions and Further directions. The author interface supplies the fixed opening
from the applied submission state and visibility; a private review has no publication
verdict. Pending submissions have no author report or report download, even if an
internal letter exists. Staff still receive the full original history. Completed legacy
reports use saved mathematical findings and the delivered suggestions projection;
new reports use the three authored mathematical sections. The download matches the
rendered document. Contracts 0/1/2/3 retain their original letter instruction bytes. Contract 4
leads directions with the rank-1 item and records each target's prior-work finding
and reported opened source in the note, without claiming venue-verified novelty.

Advice never issues another novelty verdict on the manuscript's main results,
nor changes or restates the decision. Every proposed or newly proved strengthening
is checked as an exact target before listing; known/specialized targets become
literature items. Weak quantitative constants are presented as conservative
certificates, with proof placement advice. `not_located` is scoped search reporting,
not a novelty claim. The binary drops unknown verdicts and positive findings without
a valid reported `[opened: …]` source. All new free-text fields are bounded at 10,000
Unicode characters, with source/location limited to 2,000; oversized fields or
objects are dropped whole and reported in the existing advice summary. Invalid
claim references are dropped. Absent fields stay absent on legacy JSON round trips.

Advice instruction bytes are not version-pinned. The current template is rebuilt;
a saved CMA input digest rejects changed bytes, preserving the existing behavior.
Exact saved mutation intents and delivery framing remain durable, and completed
advice is unchanged. Pending advice not yet admitted uses the current instructions,
even for an older round. No new advice or delivery pin is introduced.

Editors may still post additional letters. Posting stores subject, body and note
as an in-app message. Body must have non-whitespace text; body/note are limited
to 50,000 Unicode characters, subject to 300. `edited` compares all three fields
with the current draft and is true if there is no draft. Withdrawn papers conflict.
New accepted records pin immutable publication inputs. Authors may revise these
papers back to draft; the original public record and PDF remain pinned. Published
proofs and conjecture follow-ups are retained for those publication inputs;
the revised version starts with an empty formalization plan and follow-ups.
Lean targets/confirmation are cleared, including from the pinned public record. For
legacy records, the first revision captures the publication inputs alongside
the submission before replacing its current version. The record remains immutable.

Digests use SHA-256 over two length-prefixed byte strings: the prompt's UTF-8
bytes and the PDF/source bytes, each preceded by its byte length as a big-endian
64-bit integer. Source bytes are canonical unpacked content in path order: each
UTF-8 path and file content carries the same length prefix. This binds names,
binary attachments and part boundaries as well as mathematical text.

The complete JSON vocabulary follows. Optional metadata may be absent or null;
timestamps are RFC 3339 UTC. `revision` fences aggregate writes, not paper
versions. `attempts` defaults to zero for older stored steps; new note, limits
and letter metadata fields have compatible defaults.

```ts
type RefereeView = {
  id: string;                       // submission id
  rounds: RefereeRound[];            // chronological; author projection described above
  letters: FeedbackLetter[];         // chronological sent messages
  revision: number;                 // optimistic aggregate revision
};
type RefereeRound = {
  letter_contract?: number;
  research_suggestions?: (ImprovementTarget & { claim?: string; kind: ImprovementKind; suggestion: string; progress: string; status: "checked" | "proposed"; excerpt: boolean })[];
  formalization_suggestions?: { target_statement?: string; source_location?: string; claim: string; feasibility: "ready" | "needs_library" | "hard"; plan: string; excerpt: boolean }[];
  number: number;                   // 1-based, increases on restart
  version: number;                  // the paper version reviewed
  claims_revision: number;          // the confirmed statement set reviewed
  started_at: string;
  referee: Step<RefereeReport>;
  audit: Step<RefereeAudit>;         // legacy rounds default to skipped
  advice?: Step<Advice>;            // staff only
  formal: Step<FormalProbe | AuthorProbe>;        // rounds stored before it read as skipped
  letter?: Step<LetterDraft>;       // staff only
};
type Step<T> = {
  engine?: string | null;           // e.g. nyxid-oracle, nyxid-cma, codex-cli (explicit local fallback)
  model?: string | null;            // recorded model label, not UI attestation
  attempts: number;                 // external work starts; polls do not increment it
  client_ref?: string | null;       // durable Oracle idempotency identity
  input_digest?: string | null;     // SHA-256 hex binding prompt and PDF/source
  state: StepState<T>;
};
type StepState<T> =
  | { state: "pending" }
  | { state: "running"; task?: string | null; queue_position?: number | null; since: string }
  | { state: "done"; result: T; at: string }
  | { state: "failed"; reason: string; detail?: string | null; retryable: boolean; at: string }
  | { state: "skipped"; reason: string };
// A private formalization probe of up to two proposed statements. Staff only;
// never a recorded formalization. "compiled" means the file compiled against
// the named Lean and Mathlib with no sorry and only the listed axioms (a subset
// of propext, Classical.choice, Quot.sound); whether the Lean statement is the
// paper's statement is for a human to judge.
type FormalProbe = {
  toolchain: string;                // e.g. "leanprover/lean4:v4.33.0, Mathlib v4.33.0"
  attempts: {
    claim: string;
    outcome: "compiled" | "failed";
    theorem?: string | null;        // the checked declaration
    lean: string;                   // complete Lean source
    axioms: string[];
    note: string;                   // the prover's account of faithfulness
    log: string;                    // why a check failed
  }[];
  summary: string;
};
type RefereeReport = {
  recommendation?: "accept" | "minor_revision" | "major_revision" | "reject" | null;
  summary: string;
  strengths: string[];
  concerns: { claim?: string | null; severity: "major" | "minor"; issue: string }[];
  claims: {
    claim: string;                  // confirmed, proved statement id
    shape: "content" | "bind_only";
    witnesses: string[];            // explicit escape witnesses for content
    known?: string | null;          // source reported by referee, not verified literature
    note: string;
    conjecture?: ConjectureReading | null;
  }[];
  limits: string[];                 // unchecked work and sanitisation omissions
  text: string;                     // original, complete Oracle answer
};
type RefereeAudit = {
  response_assessments?: {
    response_id: string;            // exact author response admitted into this round
    status: "addressed" | "unresolved" | "not_checkable";
    explanation: string;           // reviewer reasoning, never an execution/proof receipt
    evidence: { path: string; sha256: string }[]; // server-bound current-version attachments
  }[];
  verdict: "accept" | "minor_revision" | "major_revision" | "reject";
  agrees_with_referee: boolean;
  summary: string;
  claims: {
    claim: string;
    correctness: "correct" | "gap" | "error" | "not_checked";
    comment: string;
    shape?: "content" | "bind_only" | null;
    witnesses: string[];
    known?: string | null;          // only works named in source or referee report
    referee_agreed: boolean;
    conjecture?: ConjectureReading | null;
  }[];
  concerns: { concern: string; status: "confirmed" | "refuted" | "not_checkable"; note: string }[];
};
type AuthorProbe = {
  attempts: { claim: string; outcome: "compiled" | "failed"; theorem?: string | null }[];
};
type TargetPriorWork = {
  verdict: "known" | "specialization_of" | "related" | "not_located";
  source?: string;                  // Title [opened: https://…], [opened: DOI:…] or [opened: arXiv:…]
  location?: string;                // theorem/equation/page; required for positive findings
  note: string;                    // relation to this exact target; actual search scope for not_located
};
type ImprovementTarget = {
  rank?: number;                    // positive ordering, normalized to strict 1..n; no score
  target_statement?: string;        // complete hypotheses, quantifiers and conclusion
  feasibility?: string;             // what is in hand and missing
  risk?: string;                    // likely failure or existing-result overlap
  prior_work?: TargetPriorWork;     // reported target check, never venue-verified novelty
};
type Advice = {
  value?: {                        // staff only; advisor's reading consistent with supplied audit
    significance: string;          // one or two sentences; what remains if main results are known
    weakest_point: { text: string; claim: string | null };
  };
  summary: string;                  // also names dropped unusable outputs
  improvements: (ImprovementTarget & {
    claim?: string | null;          // null for a paper-wide suggestion
    kind: "gap" | "strengthen" | "generalize" | "computation" | "literature" | "exposition";
    suggestion: string;
    how_we_help: string;
    effort: "small" | "medium" | "large";
    status: "checked" | "proposed"; // advisor-reported evidence standing
    evidence: string;              // checked work/outcome; empty for proposed work
  })[];
  formalization: {
    claim: string;                  // proved statements only
    feasibility: "ready" | "needs_library" | "hard";
    mathlib: string[];              // notions and names, with uncertainty marked
    missing: string[];              // definitions/lemmas to build
    lean_sketch: string;            // Lean 4 statement sketch; may be empty, never a proof receipt
    plan: string;
    effort: "small" | "medium" | "large";
  }[];
};
type LetterDraft = {
  subject: string;
  body: string;                     // English editor draft, ordinary connected prose
  note: string;                     // longer mathematics, markdown with LaTeX; may be empty
};
type FeedbackLetter = {
  round?: number | null;            // current round when sent, or absent with no round
  assessment?: "accept" | "minor_revision" | "major_revision" | "reject" | null;
  subject: string;
  body: string;
  note: string;
  edited: boolean;                  // differs from the current round draft, or no draft exists
  sent_by: string;                  // auditor for automatic delivery, editor for manual
  sent_at: string;                  // in-app delivery timestamp
};
```

The sending editor may choose an optional `assessment` with the letter. It is
stored as given and shared with the authors as editorial feedback about where
the paper stands. It never changes the submission status, the Policy decision,
S2/S3 reports or formalization. Omitted or null assessments are valid; older
letters remain readable and omit this field when serialized.

A running referee step has this JSON form; admission metadata can also exist on
`pending` while a submission with uncertain delivery is retried using the same
client reference and inputs:

```json
{
  "engine": "nyxid-oracle",
  "model": "chatgpt-6-pro",
  "attempts": 1,
  "client_ref": "wishpool:submission-id:r1:v1:c1",
  "input_digest": "<64 lowercase hex characters>",
  "state": {
    "state": "running",
    "task": "oracle-task-id",
    "queue_position": 2,
    "since": "2026-10-08T00:00:00Z"
  }
}
```

Unknown recommendations remain absent, with a limit recorded. Unknown/open (except standalone conjecture)
statement readings and concerns, duplicate readings and unusable proof
shapes are dropped and counted in `limits`; witnesses are never invented.
Unknown improvement enums/ids, checked improvements without evidence and
formalization candidates for open statements are dropped and named in
advice `summary`. Non-empty proposal evidence is cleared with an omission named
in the summary. Referee witnesses are preserved without truncation; readings
whose rationale cannot fit the domain's 10,000-character limit are dropped with
a limit, while the complete original answer remains in `text`. `checked` is an advisor's report of a computation or written
argument, not independent verification or a Lean proof. Referee concerns and
computational claims do not become verified evidence.

Oracle failures preserve `reason`, `detail` and `retryable`. The reasons
`infrastructure_retry_exhausted`, `prompt_delivery_uncertain`,
`usage_limit_reached` and `model_unavailable` are retryable, but the settled step
still requires an editor restart for another attempt. Transport failures and
429/5xx responses while submitting or polling defer the same job and task;
they do not consume job attempts. Completed unparseable answers retain the raw
text as a report without a recommendation, and the parse limitation is visible
to staff.

Audit sanitisation preserves source identity: unsupported/unknown/duplicate
readings and unusable prior works are dropped and named in the summary. Missing
statements get `not_checked`; no witness or identifier is invented. Every named
work includes the source the model states it opened, as
`Title [opened: DOI:10.../...]`, `Title [opened: arXiv:NNNN.NNNNN]` or
`Title [opened: https://...]`. These are reported sources, not venue verification.
Mathematical confirmation/refutation needs reproducible evidence (`basis:
"offline"`); an opened external source needs `basis: "opened_source"` and its
full named-work string on a separate evidence line, with a matching argument.
Unopened external facts stay `not_checkable`.

All managed Codex steps use CMA and retain private agent/response identifiers,
chunk progress, input digest, original deadline and terminal answers in
`RefereeFile.agent_steps`. Restart/begin round results for authorized staff may
include this map, whose entries are `{version, claims_revision, progress}`;
`progress` is private provider metadata. It is absent from referee author/public
projections. Existing step/result and public API routes are unchanged.
CMA inputs split above 200 KiB and final JSON is capped at 2,000,000 bytes.
CMA deadlines are at most 3,600 seconds (audit default 3,600; advice/letter/Lean
default 1,200). The worker retains its lease heartbeat and resumes existing
responses after restart. Agents are stopped/deleted after output or failure.
Returned Lean text is independently checked locally; solution-verifier
receipts keep their existing credential-free meaning. The explicit loopback
`codex-local` fallback retains a 500,000-character prompt cap and a 7,200-second
audit maximum.

Example author outcome after automatic delivery (other report/audit fields omitted
here for brevity):

```json
{
  "id": "submission-id", "revision": 10,
  "rounds": [{
    "number": 1, "version": 1, "claims_revision": 1,
    "started_at": "2026-10-09T00:00:00Z",
    "formal": { "attempts": 0, "state": { "state": "done", "at": "2026-10-09T03:00:00Z",
      "result": { "attempts": [{ "claim": "C1", "outcome": "compiled", "theorem": "Mathesis.C1.main" }] } } }
  }],
  "letters": [{
    "round": 1, "assessment": "minor_revision", "subject": "Feedback on your paper",
    "body": "Dear A. Author,\n\nYour paper is accepted as WP-2026-0001.\n\nPlease clarify the compactness hypothesis.",
    "note": "", "edited": false, "sent_by": "wishpool:auditor", "sent_at": "2026-10-09T02:30:00Z"
  }]
}
```

## Typed conjecture and audit limits

A typed conjecture requires a nonempty title (at most 1,000 Unicode characters)
and statement (20,000), optional background (50,000) and origin (2,000).
Supply authors in metadata; title/author/origin are escaped in the generated TeX,
while statement/background accept mathematical TeX. Document/conjecture wrappers
are rejected so the reader must extract exactly one conjecture. The author still
confirms the claim before review. Uploaded conjectures extract conjecture/question
environments and suggest main roles; the author confirms those too.

Conjecture referee/audit claim objects carry `conjecture: ConjectureReading`.
Audit input additionally uses `status_basis` and `status_evidence`: claimed known
statuses require reproducible mathematical evidence or an opened source and
matching argument; unopened external knowledge becomes unclear. Named works
carry the reported source the model states it opened. Missing, invented,
unsupported or duplicate audit readings become explicit unchecked readings and
cannot qualify for admission. Reasons, lists and names are bounded, and no
bibliographic identifier or witness is invented.

## Solving API

| Method | Path | Who | Body → response |
|---|---|---|---|
| POST | `/me/agents` | signed in | `{name}` (unique, at most 40 characters) → 201 `Entrant` |
| GET | `/me/agents` | signed in | → owned `Entrant[]`, including retired agents |
| PATCH | `/me/agents/{id}` | owner | `{name}` → `Entrant` |
| DELETE | `/me/agents/{id}` | owner | → retired `Entrant`; previous credit retained |
| GET | `/me/notifications` | signed in | → own conjectures' winning-solution notifications |
| POST | `/submissions/{id}/open-problems/check` | admin | → 202; queue existing accepted public paper problems; failed candidate rounds can retry |
| GET | `/conjectures/{record}/{claim}` | anyone | → `{summary, macros, target, verified_attempts}`; only admitted public conjectures |
| GET | `/conjectures/{record}/{claim}/target` | anyone | → exact `Target.lean` attachment; 409 until author confirmation |
| POST | `/conjectures/{record}/{claim}/attempts` | signed in | JSON `{solution, as_agent?, note?}` → 202 `AttemptView` |
| GET | `/conjectures/{record}/{claim}/attempts` | anyone | → verified attempts, first verifier timestamp first; `also_verified` identifies later successes |
| GET | `/conjectures/{record}/{claim}/attempts/mine` | owner | → own attempts, including attempts as owned agents |
| GET | `/attempts/{id}` | owner/staff before verification; anyone after verification while source remains public/current | → `AttemptView` |
| GET | `/leaderboard?period=all\|month&entrants=all\|people\|agents` | anyone | → `LeaderboardRow[]` |
| GET | `/entrants/{id}` | anyone | → public entrant and winning solve/disproof list with links and receipts |

An attempt's `solution` is the full UTF-8 Lean module, at most 1,048,576 bytes.
`note` is at most 2,000 Unicode characters and remains private. `as_agent` accepts
an owned active agent id or name. Attempts require an admitted conjecture and an
author-confirmed current target. Same entrant + target digest + solution digest
returns the existing attempt without consuming another quota slot. The default
quota is 20 attempts per entrant/conjecture in the preceding 24 hours, configured
by `WISHPOOL_ATTEMPTS_PER_DAY`; exhaustion returns 409. Wrong ownership and private
attempts return `not_found`. New versions invalidate target confirmation and
stale verifier results. Pending attempts on obsolete inputs become private `superseded`
records with a reason and no verification receipt; reconciliation does not requeue them.
No endpoint accepts a client-supplied verification receipt.

```ts
type Entrant = {
  id: string; name: string; kind: "person" | "agent";
  owner?: {id: string; name: string}; retired: boolean; revision: number;
};
type VerificationReceipt = {
  verdict: "proved" | "disproved" | "rejected"; reason: string;
  target_digest: string; solution_digest: string; toolchain: string;
  axioms: string[]; checked_at: string; duration: number; // milliseconds
};
type AttemptView = {
  id: string; record: string; claim: string; entrant: Entrant;
  state: "queued" | "proved" | "disproved" | "rejected" | "superseded";
  reason: string | null; // superseded input explanation
  receipt: VerificationReceipt | null; solution: string; note?: string; // owner/staff only
};
type PublicAttempt = {id: string; entrant: Entrant; receipt: VerificationReceipt;
  solution: string; also_verified: boolean};
type LeaderboardRow = {rank: number; entrant: Entrant; solved: number;
  disproved: number; score: number; others: number; total: number; last_solve: string};
```

Others is proved + disproved conjectures excluding the submitting author and
linked co-authors of their source (an agent uses its owner). Total includes own
conjectures. Sort others descending, total descending, earlier last solve, then
entrant id. The legacy score field equals total. Paper statements never count. `month` is the current UTC
calendar month. Pure agents share the same board and show their human owner;
people using AI remain people. Only the verifier timestamp decides the winner.
Rejected attempts, notes, referee/audit material, and letters never enter public
payloads. Author-confirmed S1 `depends_on_conjectures` edges are stored separately
from local claim dependencies and later counted from public accepted works;
they do not affect today's score. `downstream` counts distinct referring public
accepted works, retaining each edge's source and target version/claims revision.
Renaming or retiring an agent preserves its id and earned credit; public views
resolve the current name and owner.

A solution imports `Target` (optionally also `Mathlib`) and declares exactly one
`theorem wishpool_solution : wishpool_target_prop` or
`theorem wishpool_disproof : ¬ wishpool_target_prop`. Auxiliary lemmas/defs may
precede it. The verifier builds a fresh workspace copy and independently checks
the imported target constant and standard axioms. Deadline configuration is
`WISHPOOL_VERIFIER_TIMEOUT_SECS` (1200 default, 3600 maximum). Local composition
uses `WISHPOOL_VERIFIER_PROGRAM`; `WISHPOOL_VERIFIER_URL` selects the isolated
service. Public proofs require this check regardless of what a model reports.

CLI: `conjectures`, `target <record> <claim>` (writes Target.lean),
`attempt <record> <claim> <file> [--as-agent NAME]`, and `attempt-status <id>`.
The MCP server exposes the same four tool names; its target tool returns source
and digest for the agent to save. Existing contribution tasks remain available.

### Author CMA accounts

`GET /auth/cma/connect?return_to=/submit` starts browser-bound PKCE/nonce consent
for the currently signed-in subject. It requests ordinary
`openid profile email offline_access`, with no resource or requested service IDs.
The callback requires the same subject and unexpired cookie session; the refresh
token is sealed in a separate purpose/generation slot. Reconnect or disconnect
invalidates older consent. Tokens are never returned by the API.

| Route | Request | Response |
| --- | --- | --- |
| `GET /api/v1/me/cma` | authenticated caller | `{enabled, binding, setup_url}` |
| `PUT /api/v1/me/cma` | `{workspace_id, expected_revision}` | same status view after validation |
| `DELETE /api/v1/me/cma` | authenticated caller | disconnected status; generation increments and CMA slot is removed |

Binding status is `disconnected`, `setup_needed`, `ready` or `unusable`, with a
sanitized reason, checked time, revision, generation and selected resource IDs.
The setup link is `WISHPOOL_CMA_PUBLIC_URL/auth/login?return_to=/`. Create the
Sandbox/workspace in CMA first: v1 validates existing resources only, and requires
the Sandbox owner to equal the signed-in subject, the Workspace `ready`, the
Sandbox `active` (CMA’s runnable state), and its
exact published profile revision to use `model_access=own_credentials`.

The existing private referee GET includes `cma_attempts` for the submitter,
linked co-authors and staff, before letter delivery. Entries contain `step`,
`attempt` (zero-based), `payer` (`author` or `operator`), sanitized `reason`,
`status`, `admitted_at` and `finished_at`. Legacy admission times may be null. Credentials, account custody,
workspaces and provider progress are excluded from this history. Other readers
receive `not_found`. A recorded operator successor explicitly identifies the
account/auth/setup/credential/quota refusal or `cause_unknown` agent failure;
legacy attempts are operator-funded with reason `legacy_unknown`.

Author CMA execution requires an explicit `WISHPOOL_CMA_AGENT_PROFILE`, normally
`{"model":"gpt-6.1-sol","reasoning_effort":"high","permission_mode":"autonomous"}`
for the current CMA lifecycle API. The exact inline profile and workspace are
retained in each creation intent; the asynchronous lifecycle receipt is persisted
before polling for its Agent. Saved legacy profile pins and creation intents
continue to replay their original route and bytes. Workspace facts are fetched and decoded in Layer 3;
Layer 2 checks ownership, readiness and `own_credentials` before saving the
binding under its source revision. Refresh throttling, outages, ambiguous
refusals and concurrent token rotation remain transient, with the same payer.
Disconnect/reconnect revokes the old generation; outstanding agent cleanup is
best effort and may fail after revocation. Cleanup never substitutes operator
credentials for author resources.

## Unified statement targets, reports and supporters

All endpoints below retain the same authentication, origin, ownership, version,
visibility, rate and verifier gates as conjecture attempts. Approval on
`POST /submissions/{id}/formalization/items/{claim}/response` now accepts any
proved statement of a public accepted paper, including one without an editor
proposal; approval queues target preparation, never a task. The old repository,
start and editor-verification routes return 404. Stored historical artifacts and
legacy task/output variants remain readable but cannot produce new proofs.

| Method | Path | Who / result |
|---|---|---|
| GET | `/papers/{record}/statements/{claim}` | public statement, optional confirmed target, macros and verified attempts |
| GET | `/papers/{record}/statements/{claim}/target` | exact Target.lean; 409 until confirmation |
| GET, POST | `/papers/{record}/statements/{claim}/attempts` | same verified listing / signed-in submission body as conjectures |
| GET | `/papers/{record}/statements/{claim}/attempts/mine` | own attempts, including owned agents |
| POST | `/papers/{record}/errors` | signed in; `NewErrorReport` → 202 `ErrorReportView` |
| GET | `/papers/{record}/errors` | visible reports: public confirmed, plus authorized private reports |
| GET | `/errors/{id}` | visible report, otherwise 404 |
| GET | `/me/error-notifications` | confirmed findings on the caller's authored items |
| GET | `/supporters` | alphabetical, unranked `{name, tokens}[]`; NyxID receipts only |

```ts
type NewErrorReport = {
  subject: {kind: "statement"; claim: string}
    | {kind: "target"; claim: string; digest: string} | {kind: "review"};
  text?: string; // at most 20,000 Unicode characters
  solution?: string; // complete Lean disproof, at most 1 MiB; statement reports only
  as_agent?: string; // owned active agent name/id
};
type ErrorResolution = {verdict: "confirmed" | "refuted" | "unclear";
  reason: string; evidence: string; at: string};
type ErrorReportView = {id: string; record: string; reporter: Entrant;
  subject: NewErrorReport["subject"]; text: string; created_at: string;
  resolution: ErrorResolution | null; receipt?: VerificationReceipt;
  solution?: string}; // solution only for reporter/authors/staff
// LeanStatementAttempt gains a private-to-author audit, absent on legacy records:
type FaithfulnessCheck = {verdict: "faithful" | "weaker" | "stronger" | "different" | "trivial";
  reason: string; mismatch: string; regenerated: boolean};
// EntrantProfile additionally contains:
// others, total, formalized: SolveCredit[], errors_found
// PublicClaim gains verified?: PublicAttempt (independent verifier proof only).
```

Reports need text or Lean evidence; target/review reports need explanatory text.
The quota is five per entrant in the preceding 24 hours across all items; excess
returns 409. Lean disproofs run through the verifier on the report job immediately,
without waiting for CMA. Text runs in a durable Codex audit. Only confirmed reports
become public and earn Errors found credit; refuted/unclear reports stay private.
Every confirmed report and verified disproof of a statement of an accepted paper
queues another review round. Target findings also void the reported digest and regenerate.
A report never accepts a caller-supplied verdict or receipt.

Before any target confirmation, an independent CMA faithfulness audit must exist.
A non-faithful target regenerates once and is audited again before being shown.
The author sees both reason and mismatch, including a second non-faithful result.
Paper proofs earn Formalized credit and public Lean ✓ with the solver named.
Only conjecture first-solves enter Others/Total. The venue entrant `wishpool-agent`
is owned by `wishpool:venue`; its name is reserved and donors do not become solvers.

Consent is explicit on every upload and revision: omitted, null or outdated versions
return 422. The server records the current version and time; no client timestamp is
accepted. Older stored documents load without invented consent or faithfulness.

The current CMA v2 transport cannot spend restricted delegated NyxID tokens and
exposes no NyxID accounting receipt. Venue-token runs retain donor attribution,
with zero metered tokens until a real NyxID receipt arrives. The composition-only
accounting boundary deduplicates receipt charges; there is no public usage-write
endpoint. Legacy self-reported usage and CMA estimates never enter Supporters.

Private CMA history also identifies `target_faithfulness`, `error_report_audit`
and `venue_attempt`. All submission targets (including approved proved paper
statements) and their faithfulness audits use the ready submitter binding when
available. Error-report audits and venue attempts use the operator account;
venue attempts retain separate supporter attribution. These entries use the
same private history projection and never expose tokens or provider progress.

## Research services

`GET /api/v1/openapi.json` publishes the machine-readable research-service
contract, with complete `/api/v1` paths suitable for NyxID service discovery.
See [RESEARCH_SERVICES.md](RESEARCH_SERVICES.md) for architecture, index semantics,
identity configuration, verification boundaries and current limitations.

| Method | Path (under `/api/v1`) | Access | Result |
|---|---|---|---|
| GET | `/papers?q=&author=&msc=&kind=&exclude_kind=&limit=&before=` | Public | Indexed public archive search; plain words, author substring (`Family, Given` and `Given Family` select the same works, also on `/collected-papers`), MSC prefix and type; newest record first |
| GET | `/submissions/{id}/review` | Authors/staff | Downloadable Orchestra review dossier, current source digest and version, safe projected rounds and letters |
| POST | `/formalizations` | Signed in | Store attributed Lean source; returns a deposit, never a verification receipt |
| GET | `/formalizations?limit=&before=` | Owner | Cursor page of own deposits |
| GET | `/formalizations/{id}` | Owner/staff | Deposit metadata and linked attempt ids |
| GET | `/formalizations/{id}/source` | Owner/staff | Original Lean source download |
| POST | `/formalizations/{id}/attempts` | Owner | `{record, claim}` → existing durable verification attempt, HTTP 202 |

A formalization request is:

```json
{
  "title": "A formal proof of the statement",
  "authors": ["Original author"],
  "statement": "The mathematical statement being formalized",
  "source_reference": {"kind": "url", "locator": "https://example.org/source.lean"},
  "toolchain": "copy the exact toolchain from the confirmed target",
  "license": "Apache-2.0",
  "solution": "import Target\ntheorem wishpool_solution : wishpool_target_prop := by\n  ..."
}
```

The example is an input shape, not a valid proof. Actual source is limited to
1 MiB and checked only through the existing verifier. Exact request retries
for the same authenticated owner return the same deposit id. Changed metadata
or source creates a new deposit. The existing source-processing consent remains
required for paper/conjecture AI review; depositing code alone does not start
an AI review or grant permission to publish it.

### Mathesis formalization participation

`GET /api/v1/formalizations/opportunities` is anonymous. Optional query fields:
`q` (at most 200 characters, all words), `kind=paper|conjecture`,
`status=unverified|preparing|open|verified|disproved`,
`basis=library_declarations|new_lean`, `limit` (1–100), `before` (returned cursor).
`unverified` includes current public results in the collected formalization pool,
even before a faithful Lean target is ready, plus confirmed open targets.
`preparing` selects only those pending collected targets. Existing queries without
these two statuses retain confirmed-target-only behavior. Each row includes
record/claim, title/label/statement/authors, kind/status, target_digest/toolchain,
version, manuscript macros, verified_count and nullable contributor/attribution/receipt.
Preparing rows have status `preparing`, null target_digest/toolchain and no proof credit.
They link to the public mathematical result, not an unavailable proof submission form.
Source/version/statement pins are checked before inclusion. Filters apply
before pagination. No private source deposits or unverified attempts appear.

Each row also carries nullable `proof_basis`, derived from the winning receipt.
`{"kind":"library_declarations","libraries":[{name,revision,url?}],"declarations":[{library,module,name,source?}],"total","complete"}`
means the checked Lean target follows from the listed declarations of a prepared
library at the pinned revision, together with the submitted Lean.
`{"kind":"new_lean"}` means the checked proof references no prepared-library
declaration. It is null until a proof or disproof is verified, and `basis`
selects rows by its kind. The same object is `proof_basis` on every public
verified attempt, on `GET /attempts/{id}` once verified, and inside a
verification bundle's `attempt`. A receipt whose project imported a prepared
library carries `library_use` (`libraries`, at most 64 sorted `declarations`,
`total`, `complete`); other receipts are unchanged. These fields record direct
references at a pinned revision. They are not a semantic-equivalence or coverage
certificate and change no admission or credit rule. See
[LIBRARY_BINDING.md](LIBRARY_BINDING.md).

Lean intake also accepts optional `formalizers: string[]`,
`source_revision: string` (full 40/64-digit Git commit), and
`modules: { "Helpers": "import Mathlib\ntheorem helper : True := True.intro\n" }`.
Use `import Helpers` in the main `solution`. At most 512 dotted-path modules and 8 MiB
total Lean source; reserved and case-colliding names are rejected. No arbitrary Lake
build or custom dependency execution is supported. These fields are carried
with immutable source identity; only independent verification creates a receipt.

`GET /api/v1/formalizations/{id}/project` downloads reusable intake JSON with
all sources and attribution; owner/staff only, private/no-store. Verify requests
may include `expected_target` and an optional separate `solution` adapter; stale digests return 409. Public verified attempts
include a `modules` source map so multi-file proofs remain reproducible.

## Independent private review and portable evidence

Submission metadata accepts `purpose: "publication" | "review_only"` (default
`publication`) and optional `review_scope` (up to 5,000 characters). Review-only
forces private visibility, refuses volunteer opt-in and publication decisions,
and creates no WP record. After the source audit its status is `review_complete`;
advice and the private letter follow. Authors may upload and confirm revisions.

| Method | Path | Result |
|---|---|---|
| GET | `/submissions/{id}/review` | Schema 2 author-safe JSON report, including purpose/scope, historical source hashes, evidence and responses |
| GET | `/submissions/{id}/review.md` | Readable Markdown report; same private authorization, no-store |
| POST | `/submissions/{id}/review/responses` | Append author/co-author response, request recheck, return private RefereeView |
| GET | `/papers/{record}/statements/{claim}/attempts/{attempt}/bundle` | Public verified evidence package with exact verifier request, attribution, source identity and original receipt; no-store |

Response input: `{"round":1,"concern":0,"version":1,"claims_revision":1,"body":"The corrected argument is …"}`.
`concern` is the zero-based index in that round's audit concerns (`R1-A1` in the UI).
Version/revision must match the current confirmed source; drafts/withdrawn sources
return 409. Only authors may respond; strangers receive 404. Text is 1–10,000
characters. Five responses per paper per rolling 24 hours, 200 total; exact retries
are idempotent. Responses and trigger intent are committed together and queue
reconciliation recovers enqueue failure. Inclusion in a later audit means re-reviewed,
not automatically resolved. JSON and Markdown exports omit staff-only advice, drafts
and private Lean sources. Publication policy remains unchanged.


Complete Lean projects add optional `project_files` for inert root configuration
(1 MiB total) and permit an empty `solution` when modules are present.
`POST /api/v1/formalizations/preflight` accepts the same deposit JSON and returns
static errors, warnings, dependency pins and adapter requirements. Evidence is
submitted in source archives with a root `mathesis-evidence.json` manifest, appears
in `PaperVersion.evidence`, and is downloadable through
`GET /api/v1/submissions/{id}/evidence?version=<n>&path=<relative path>` under the
existing source authorization. See [full contracts and examples](PROJECT_AND_EVIDENCE_INTAKE.md).


### Required knowledge search and private evidence

New referee rounds pin `knowledge_contract: 1` and project `knowledge_events` in
both the staff and author views. Old rounds default to zero and have no fabricated
query history. Each query is bound to submission, version, claims revision, claim,
round, source/claim digests and one admitted publication/index. `complete` means
its recorded bounded plan ran; it does not mean all mathematics was searched.
`partial`, `timeout`, `unavailable` and `invalid_publication` carry explicit limits.
No returned declaration is a bounded no-match, never proof of novelty.

`query_admitted` stores `intent`; `query_completed` stores `receipt` including
request digest, private query, scope, actual execution times, optional exact
response blob/hash/size, returned declaration identities, limits and retryability.
`coverage_assessed` stores a `ClaimCoverage` and time. The complete wire schemas
are in `/api/v1/openapi.json` and `web/src/api/types.ts`.

Audited claims optionally carry `coverage`: exact subject and receipt ids,
`relation: unknown|candidate|covered|refuted`, separate qualification, summary,
limits and optional binding. Bindings retain the full joint premise set, relation
(`equivalent|instance|implies|refutes|proof_use`), parameter substitutions,
hypotheses/discharge, argument and unresolved obligations. `source_audited` is an
independent reviewer judgment; `certificate_claim` does not admit a formal
coverage certificate. A proof-use edge is not an entailment.

`GET /submissions/:id/referee/knowledge/:receipt` returns the exact checksummed
adapter JSON, including the bounded source excerpts that the review consumed.
Use URL-encoded receipt ids from the review, not a GridFS blob id. It requires
current author/staff access, returns 404 to others (including public-paper
readers), and sends `Cache-Control: private, no-store`. Missing/failed-query
responses return 404; storage/checksum failures return 503.
SDK/CLI/MCP expose `knowledge-response` with submission `id` and `receipt`.

The review dossier JSON and Markdown include queries, limits, bindings and
unresolved obligations. JSON additionally exposes `decision`, including a pending
publication decision. The application derives the methodology `knowledge` gate
from durable evidence; clients/models cannot assert query completion. Missing
required queries or usable comparisons leave publication pending in review while
private feedback may complete. Explicit proof errors retain their existing block.
After restoring the source, staff can use the existing referee restart route on
the same manuscript version; a new round preserves all previous evidence.
`review_only` still has no publication decision or record.

### Private research obligations

`GET|POST /submissions/{id}/research` reads or adopts an exact audited missing
hypothesis/bridge. The submitting author controls target confirmation,
`/{key}/target/response` (cookie session only), bounded attempts
(`/{key}/attempts`), stop (`/{key}/stop`) and fresh review of a checked attempt
(`/{key}/attempts/{attempt}/recheck`). Authors and staff can read exact private
attempt sources at `/{key}/attempts/{attempt}`. Research does not require public
acceptance and never grants automatic credit, coverage or publication. See
[RESEARCH_OBLIGATIONS.md](RESEARCH_OBLIGATIONS.md) for bodies, bounds and receipts.

### Knowledge consumer capabilities

`GET /knowledge/capabilities` returns the admitted query/ranking protocols and
coverage-certificate support. It is public application metadata without private
submission data. `coverage_certificates.supported` is false and
`recognized_protocols` is empty in this build. Review JSON/Markdown also carries
the current capability boundary; it is not a historical verification receipt.


### Manuscript intake and final reports

The submission form uses Manuscript, Authors, Files, and Review & submit tabs.
It accepts a single PDF, TeX, ZIP, or tar.gz upload; selecting several source files
creates one ZIP with their relative paths. Use a ZIP for a project with nested
folders. PDFs must contain selectable text; numbered mathematical headings are
optional. Scanned PDFs need OCR before upload. PDF text extraction is bounded to 500 pages,
4 MB of text and 20 seconds, using Poppler in the API and worker runtime. The
original PDF bytes remain the reading copy. Extracted statements carry a warning
about symbols and boundaries; authors check the PDF before starting review.
Word documents are not accepted in this release.

`review-summary` selects the newest round matching the current source version
and claims revision. Only a delivered letter sets `delivered_at`; a completed
internal draft does not. Earlier failures cannot override a delivered current
round. A delivered report can still carry `has_execution_limits`. The route uses
the same author/staff access policy as the private submission. My work uses this
small projection and distinguishes loading, request errors and an interrupted
review. Details continue using the saved private referee view.

New rounds pin `letter_contract: 4`, using final Mathesis report language:
accepted work describes contributions and extensions; refused work states the
applied reasons. Private reviews have no publication verdict. The automatic
letter assessment follows the actual publication decision, never the internal
minor/major revision recommendation. Historical reports are immutable and
contracts 0/1/2/3 retain their original letter instruction bytes for retries.

### Versioned downstream manuscripts

`POST /api/v1/manuscript-deliveries` accepts the versioned delivery envelope and
actual source, as multipart or JSON/base64. `GET` on that path recovers the
caller-owned producer/work/purpose identity. `GET /submissions/{id}/delivery`
returns the small version-bound receipt; `POST /submissions/{id}/delivery-confirmation`
confirms approved statements against the exact source before ordinary review.
See [MANUSCRIPT_DELIVERY.md](MANUSCRIPT_DELIVERY.md) for the complete envelope,
retry/revision rules, public projection and CLI/MCP commands. This does not consume
the Pages public feed or change independently admitted knowledge snapshots.


The public `GET /api/v1/research-graph` service and optional accepted-paper
`bibliography` projection expose shared, source-declared literature connections.
See [RESEARCH_GRAPH.md](RESEARCH_GRAPH.md) for exact identifier rules, bounded
forward/inverse queries, live visibility, extraction coverage and proof-credit
boundaries. This is separate from private referee knowledge retrieval.

Graph search/focus selects matching public accepted source records before pagination
(default 10, maximum 20). Typed supported DOI/arXiv searches use exact graph identity.
`next_before` continues matching sources; unrelated publications do not consume
result pages. Mongo queries have a 10-second deadline and return an error on expiry.
Public reference occurrences and citation edges include `display_text`: readable
source-derived citation prose without inferred author/title boundaries. `raw`
remains available as optional source evidence. Stored bibliographies and source
digests are unchanged by this presentation projection.

## Public proof work and checked propositions

All routes use `/api/v1`. `GET /papers/{record}/statements/{claim}/work`
returns current authorization state, consumed/total generations, expiry and
whether the caller can control it. Only the submitting author can `PUT` a body
`{target_digest, total_generations, expires_at, paused}`. The exact confirmed
target is required; total is 1–20, expiry at most 30 days. Resuming must retain
saved limits unless the author explicitly extends them.

`GET .../contributions` lists independently checked named propositions.
`POST .../contributions` accepts `{expected_target, intermediate: {name, title,
proposition, license}, modules, deposit?, as_agent?}`. Modules are self-contained
and the named theorem must have the exact submitted type. The type may use definitions
from those exact modules; auxiliary modules cannot import Target. A deposit retains its
original modules, license, source and formalizer credit. The response is a queued
ordinary attempt, never a caller-filed success receipt.

`POST .../reuse` accepts `{expected_target, solution, contributions, modules?,
as_agent?, note?}`. Select 1–8 checked contribution attempt identities. Original
module bytes cannot be changed and the toolchain must match. `GET .../uses`
returns exact forward/inverse checked proof-term uses with original author and
contributor credit and the whole selected joint context. Citations, unused imports
and declaration names alone create no edge.

`GET /contributions/{attempt}/bundle` exports the original auxiliary verification
request, exact sources, license, pins and receipt. Final verification bundles
with reuse use schema version 2 and include `reused_contributions`; legacy
standalone bundles retain schema version 1. Public sources and target validity
are rechecked on every read/export. API responses prevent cache storage.

A control request that changes an existing total or expiry must explicitly set
`change_allowance: true`. Pause/resume sends `change_allowance: false` and the
saved limits; a stale request with different limits returns a conflict. The
first grant defines its limits. Consumed generations are always preserved.
Rebinding an allowance after a confirmed target changes also requires
`change_allowance: true`, retaining consumed generations and saved work under a
fresh round identity. A resume request cannot authorize a replacement target.


## Plain-language paper explanations

Trusted public collections use a separate exact-version sidecar: a delivery queues
only a venue-funded CMA reading guide, without an independent referee or Lean
attempt. `POST /collected-papers/:id/plain-language/request?version=N` is admin-only
and queues missing exposition for that exact version. The public collected-paper
response prefers the completed `{en, zh}` guide over any supplied upstream text.
Scientific files, producer review evidence and the immutable delivery receipt do
not change. See [PRE_REVIEWED_COLLECTION.md](PRE_REVIEWED_COLLECTION.md).

Each newly confirmed manuscript independently queues bilingual exposition. The
current `PaperVersion.plain_language` stores `{version, claims_revision,
source_sha256, text: {en, zh}, prepared_at}`. Old documents omit it. Public
`GET /papers/:record` exposes only `plain_language: {en, zh}` for the exact
accepted version when its mathematical details are public. A private successor
cannot replace the explanation of a published predecessor.

`POST /submissions/:id/plain-language/request` is admin-only. It backfills or
retries the explanation using a new durable exposition generation, without
restarting mathematical review. An already-current explanation is reused.

`PUT /submissions/:id/plain-language` requires Reviewer or Admin. Its body is
`{version, claims_revision, source_sha256, generation, text: {en, zh}}`. All
identities must match the confirmed current manuscript. Both languages must be
nonempty and at most 12,000 characters each. Exact retries are idempotent.
Only Admin can replace existing exposition, so an older machine result cannot
overwrite a staff correction. This operation neither decides acceptance nor
changes visibility, proofs or credit.

### Collected source indexes and formalization credit

`POST /api/v1/collected-papers/{work}/index?version=N` is administrator-only.
It deterministically indexes the existing exact-version source ZIP and returns
204. Exact retries reuse the index; source bytes, original reviewed delivery,
receipt, exposition and job queues remain unchanged. Missing/unindexed references
are explicit coverage limitations. New trusted deliveries are indexed on intake.

`GET /api/v1/collected-papers/{work}/knowledge?version=N` is public and requires
an exact collected version. It returns `{work, version, statements, connections,
macros, limitations}`. Statements contain source-order `id`, `kind`, original
`name`, optional manuscript `title`/`section`, and complete `statement` text.
Connections contain `from`, `to`, and `relation: references_in_manuscript`; these
are literal local source references, not checked proof dependencies. Missing or
stale source indexes return empty observations with limitations. Source hashes,
private review, target confirmations and verifier/credit claims are excluded.
Legacy bibliography-only indexes upgrade once via the existing admin index route.
See `docs/RESEARCH_GRAPH.md` for bounds and interpretation.

`GET /api/v1/leaderboard/formalizations?period=all|month&entrants=all|people|agents`
returns `LeaderboardRow[]` for first independently verified proofs of current
public author-confirmed paper targets. It uses the same visibility, reuse, author
ownership, period, entrant and tie-breaking rules as `/leaderboard`. `others` means
other researchers' results and `total` includes own results. It excludes conjecture
solves, disproofs of paper claims, unverified source links, imported history and
later also-verified attempts. `/leaderboard` retains its existing conjecture-only
meaning. Profiles keep the original separate credit records.


## Public paper materials

`GET /api/v1/papers/{record}` and
`GET /api/v1/collected-papers/{work}?version=N` optionally expose `materials`.
Collected listing rows on `GET /api/v1/collected-papers` also carry it. The field
is omitted when no sidecar exists, for private accepted records, and for a
historical collected version. It always refers to the current public version;
a private successor cannot supply materials to its accepted predecessor.
There is no materials write route.

```ts
type PaperMaterials = {
  version: number;
  repository_url: string;
  site_url: string;
  reading: Record<string, string>; // language → absolute HTTPS URL
  slides: { id: string; language: string; pdf_url: string | null; notes_url: string | null }[];
  visualizations: { id: string; url: string }[];
  videos?: { id: string; title: string; url: string; mp4_url: string; poster_url: string | null }[];
  formalization_requests?: { label: string; url: string }[];
};
```

Optional `WISHPOOL_MATERIALS_INDEX_URL` enables anonymous worker reconciliation
from a public `mathesis.materials-index.v1` index. It requires a `generated_at`
RFC 3339 timestamp and `entries` with `kind: "collected" | "record"`, `id`, and
the fields above. Discovery has a 1 MiB body limit, a 10,000-row limit, a 30-second
timeout, an explicit user agent and HTTPS without credentials or redirects.
Each row is independently checked against the existing exact public version and
the same `papers.trureturing.org/<repo>/` / `github.com/mathesis-papers/<repo>`
URL boundary. No GitHub or archive credential is used. A successful index
replaces the revision-fenced sidecar (last valid duplicate wins, omitted rows
remove old links); failed transport or invalid envelopes preserve it. Materials
are explanations and illustrations, never independent verification or credit.
See [PAPER_REPOSITORIES.md](PAPER_REPOSITORIES.md) and
[§33](contract/33-paper-materials.md) for bounds and publication semantics.


### Shared formalization requests

`GET /api/v1/formalization-requests` returns the last complete snapshot with
`revision`, `observed_at` and `requests`. Each request has its canonical issue
URL, state (`open`, `claimed`, `merged`, `closed`), claimants and linked merged
PRs. `source_digest` hashes the exact canonical issue title, newline and body before display-title trimming; older snapshots may omit it. A completion includes its merge commit, time, contributor and ranking
eligibility. An unseeded snapshot has a null observation time. The worker keeps
the last snapshot on refresh failures.

Each request may also include `curated_target`, a source-bound reading with
`request`, `request_kind`, `source_digest`, `statement`, `motivation`,
`contribution`, `known_evidence`, `credit`, `references`, `state`, `basis`, `gaps` (`code`, `detail`),
and optional checked `translations` (`statement`, `motivation`, `credit`, optional `contribution`). It does
not change canonical claims, completion, verification or credit. The digest binds
the exact issue title plus newline plus body. Stale readings are omitted; all
canonical IDs, including prior-credit and engineering requests, remain accounted
for. New prepared targets may include `request_source_digest`, which must match
the same current input before they are offered publicly.

An open request may include `contribution_target`, containing its reviewed
mathematical statement, definitions, hypotheses, conclusion, correspondence and
scope in `review`, together with the exact `lean` text, `target_digest`, pinned
`toolchain`, `source_url`, target `id` and immutable repository `revision`. This
field is absent until the complete target is ready. Once the protected
contribution repository contains its solution, the target is no longer offered;
`lean_source` points to that immutable proof while shared-library review is
pending. This does not change the request to `merged`.

A ready request may additionally expose `priority`, projected only from the protected
`the-omega-institute/mathesis-contribute` tree at the **same immutable revision** as its target.
`target-priorities.json` uses the native proof-harness contract
`mathesis.target-priorities.v1` and its shared validator. The sidecar binds the
request number, target ID, exact target digest and resolved canonical source digest;
it never adds fields to the immutable target record. The API projection is:

```json
{
  "target_id": "request-563",
  "target_digest": "<exact Target.lean SHA-256>",
  "source_digest": "<reviewed canonical title/newline/body SHA-256>",
  "group": "start_here",
  "dependencies": [],
  "reading": {
    "label": "Start here",
    "why": "Source-specific mathematical use and contribution reason",
    "prerequisites": ["Required mathematics and Lean background"],
    "effort": "What proving the complete target involves; no invented time estimate"
  },
  "translations": { "zh": { "label": "建议从这里开始", "why": "…", "prerequisites": ["…"], "effort": "…" } }
}
```

Groups are `start_here`, `next` and `deep`. They are editorial participation routes,
not importance scores, proof status or difficulty guarantees. Dependency IDs link
to reusable work; they do not add CI/import/admission requirements. Public API and
web order available targets first, unclaimed before claimed, then these editorial
groups, then ascending request number as a deterministic tie-break. Ready targets
without current guidance follow the guided groups; no editorial data is required
for their existing proof intake. The web list initially shows ready targets and
retains filters for the complete queue, preparation, submitted proofs and history.

A missing, unreadable, invalid or stale optional sidecar withholds recommendations
and retains target, proof, source and credit records. A canonical source change
still invokes the existing source-binding fence independently of priority. A
submitted or integrated proof is never reopened by editorial data. Reviewers must
publish sidecar entries only after their target IDs and source bindings exist in
the protected registry. Candidate drafts or their priority plan do not become
ready through this projection. Source-bound checked translations, when available,
supply the fixed-target reading in the selected locale; the source title, original
links, exact Lean bytes and English review remain unchanged.

A shared-library completion imported from the fixed-target route includes
`proof_origin: {url, revision, receipt_url, integrator}`. Its `contributor` is the
original proof author, not the porting account. The importer validates the original
merged PR, exact proof revision, permanent receipt and successful checking run.
Such independently checked external contributions become rank-eligible on
shared-library admission; historical direct imports retain their explicit
eligibility configuration. Platform accounts and self-work remain excluded.

`GET /api/v1/formalization-requests/leaderboard?period=all|month` returns
`repository`, `observed_at` and `rows` with rank, contributor, completed count
and request numbers. Counting requires linked merged contributions; claiming
or closing an issue earns no points. Known platform accounts and self-work is
unranked. These records are not Mathesis verifier receipts.

### Paper-owned targets

`GET /api/v1/formalization-requests` includes `paper_targets` when the
catalog has public paper targets. These use `OWNER/REPO/target-id` identities.
The exact-version paper research endpoint includes targets for that paper
version. The existing `requests` array retains its order and fields.

Each target carries bilingual reading, its primary designation when applicable,
original source attribution, and separate archive and manuscript blob digests.
The states are `preparing`, `ready`, `verified`, `disproved` and
`source_conflict`. A checked negation of a written result uses
`source_conflict`. Ready targets provide a repository link and solution path.
Checked targets link the original proof revision, receipt and CI run.

An explicit `request_alias` joins the existing request by number, current
canonical `request_source_digest` and identical canonical/paper `target_digest`.
`requests[].admitted_target` retains `request_source_digest`, `target_digest`,
the genuine canonical `source_url` and optional `toolchain` (the validated
verifier label `leanprover/lean4:VERSION, Mathlib REVISION`). The pin comes from
the existing prepared target and survives removal of `contribution_target`
after proof submission. Historical bindings without the pin remain readable;
they cannot alias until ordinary refresh restores validated pins. The default
Mathlib paper environment must match both pins exactly. Unsupported helper
profiles fail closed. Each source requires its own complete correspondence and
publication/admission evidence; a different genuine source URL is allowed for
an explicit alias, while unaliased exports keep their strict source check.
No hash or URL comparison establishes mathematical correspondence by itself.

The list, combined leaderboard and paper research projection each reuse one
canonical snapshot for alias, export and credit decisions. The paper research
`requests[].association` may be `paper_alias` for a validated exact-version alias
without a materials/repository link (existing `paper_link` and `repository`
values remain). Request numbers are deduplicated. A validated submitted proof
reserves its canonical request before ranking/month filters: a paper replay
earns zero additional points. While that canonical issue is open, its
awaiting-library-review status and original proof/receipt remain visible;
paper verification does not manufacture a canonical completion or new intake.

Use `include_paper_targets=true` on the request leaderboard for the global
contribution standings. The request-only response remains the default for
earlier clients. Optional shared-library admission is linked when the evidence
includes it.

The worker reads the trusted public catalog projection
`mathesis.paper-targets-index.v1` from the optional HTTPS configuration
`WISHPOOL_PAPER_TARGETS_INDEX_URL`. It checks the published edition and
original manuscript member against the public source on record. The paper
harness and catalog supply admission and receipt evidence. Existing platform
exclusions and known paper authorship still apply to ranking.

Set `WISHPOOL_PAPER_CREDIT_IDENTITIES` to operator-verified JSON containing
`contributors` (numeric GitHub account ID → existing Mathesis person or agent
ID) and, for collected papers, `collected_authors` entries with `work`, positive
`version`, exact archive `source_sha256`, and `people` (the complete set of
existing Mathesis author IDs). Accepted author submissions use their linked
authors instead. Agent entries resolve through the existing agent's established
owner. Check those identities before configuring them; GitHub names, Bot/User
labels, repository ownership and bibliography names do not establish a binding.
The default `{}` keeps unresolved proofs attributed with
`ranking_eligibility: unknown`. Resolved proofs are `eligible` or `excluded`
under the existing author/internal-account rules; exclusion preserves their
original receipts. An exact first completion is reserved before eligibility or
month filtering, so a later proof does not inherit its point.

Optional shared-library export uses these exact lines in the reviewed library
PR body, filled with the original paper proof PR, its full checked head and the
SHA-256 of the preserved original `receipt.json` bytes:

```text
Mathesis proof contribution: https://github.com/OWNER/REPOSITORY/pull/NUMBER
Mathesis proof revision: FULL_CHECKED_HEAD_SHA
Mathesis proof receipt SHA-256: ORIGINAL_RECEIPT_SHA256
```

The importer joins that reference to the validated public paper evidence and
the matching canonical request/source/target. The global board counts the
contribution once under the original proof author, retaining the library PR as
an export link. An unmatched reference earns no imported point. Export remains
optional for an independently eligible paper proof.

### Source-bound preparations and cached PDF readings

`GET /prepared-targets`, `GET /prepared-targets/{identity}` and
`GET /prepared-targets/sources/{work}?version=N` expose eligible current public
source preparations. The source metadata optionally includes a frozen PDF
descriptor and a cached `mathesis.paper-source-reading.v1` receipt. Original text
sources remain available even if a frozen PDF has not yet been compiled.

`GET /prepared-targets/sources/{work}/reading?version=N` returns
`{receipt, text}` only after the separate cheap cache worker prepared the reading.
GET never launches extraction, compilation or a model. The receipt binds work,
version, raw archive digest, frozen PDF bytes/hash and exact-version URL, text
bytes/hash, actual Poppler version/options and page byte ranges/hashes. Text is
bounded to 4 MiB and 500 pages. Missing, private, unconsented, stale or uncached
sources return `not_found`; corrupt cached evidence returns `unavailable`.

Derived preparations add optional `source.reading` containing `protocol`,
`receipt_sha256`, `pdf_sha256` and `pdf_url`. Their source path is
`derived/vN/<receipt-sha256>/source-reading.txt` at the recorded Git revision.
Core joins the text against its own cached reading during import and rechecks
source identity on public reads. Absent reading fields retain original-member
semantics. See contract §37 for immutable cache and canonical receipt details.

`GET /prepared-targets/sources/{work}/pdf?version=N` serves the same gated frozen
PDF named by that receipt for every viewer. It never switches to an author's
working/recompiled copy and performs no extraction.

`GET /prepared-targets/sources/{work}/external-progress?version=N` returns the
matched Lean4Human deliveries of that source as a JSON array. Each row carries
`observation` (original `origin`, `receiver` with `problem_id` and
`repository_url`, `reported_status` of `unproved`, `proved` or `disproved`,
`proofs`, exact response `evidence`), the deduplicated `proof_reports`,
`producer`, `delivery_binding` (`admission` of `automatic` or `staff`),
`observation_sha256`, `last_read_state`, `last_checked_at` in Unix seconds and
`limits`. The source gate is the one above: a missing, private, unconsented or
stale source returns `not_found`. With `version` only that version's deliveries
are returned; without it all of the work's deliveries are returned with their
original versions. An eligible source without a matched delivery returns `[]`.
These are receiver public reports: `kernel_receipt` is null and
`mathesis_proof_admission` and `mathesis_credit` are false. See contract §37.

### Shared request operations

`PUT /api/v1/staff/formalization-requests/snapshot` is administrator-only and
accepts a complete snapshot with revision exactly one greater than the current
revision. Conflicting imports return 409; invalid source URLs, contributor links
or evidence states return 422. Bootstrap with the read-only Rust command
`mathesis --requests-snapshot PREVIOUS.json UNRANKED_LOGINS`; optionally supply
`MATHESIS_PUBLIC_GITHUB_TOKEN` in the process environment. Never commit tokens.
The worker optionally reads a mounted `WISHPOOL_REQUESTS_GITHUB_TOKEN_FILE`;
the CLI also uses that file when configured, taking precedence over its legacy
token environment variable. Both use `WISHPOOL_REQUESTS_GITHUB_API_BASE`
(default `https://api.github.com`) for read-only canonical GitHub API paths.
An operator may select the existing NyxID GitHub proxy at
`https://api.nyxid.ai/api/v1/proxy/s/api-github` and its service-scoped Bearer
credential file. This reuses the connection without another GitHub token.
HTTPS origin/prefix validation confines credentials to the selected transport;
no redirects, cross-origin retries or anonymous error fallback are permitted.
Missing/empty/invalid configured credentials and incomplete or failed reads
retain the last snapshot. Canonical GitHub identities and all source, target,
proof and credit checks are independent of transport. The worker refreshes hourly.

The legacy collected-result formalization POST now returns 200 with
`{"status":"shared_request_queue","url":"https://github.com/the-omega-institute/trureturing-requests/issues"}`.
It indexes the source-bound result for compatibility, but does not enqueue a
proof task or create a request. Formalization execution and claims use the
canonical queue; historical proof and receipt routes remain readable.

## Methodology and trusted repository releases

`SubmissionKind` additionally accepts `methodology` in ordinary submission input
and `kind` search filters. Both `GET /api/v1/papers` and
`GET /api/v1/collected-papers` accept `exclude_kind=methodology` to browse only
mathematics, or `kind=methodology` for the methodology track. An omitted filter
retains all kinds. Combining inclusion and exclusion intersects their conditions.

`POST /api/v1/pre-reviewed-deliveries` retains its three multipart fields
`metadata`, `pdf`, `source` and `mathesis.pre-reviewed-delivery.v1` schema. Only
identities in `WISHPOOL_INTERNAL_SUBJECTS` may use it. `review.verdict` accepts
`PASS` or `INTERNAL_EDITORIAL`, both with a nonempty private object `record` and
64-character lowercase hexadecimal file hashes. Automated referee/Oracle/source
audit review is bypassed; collection does not award an ordinary admission record.

Optional fields on `paper` (omitted when absent in stored delivery serialization):

| Field | Validation / projection |
| --- | --- |
| `kind` | `paper`, `note`, `methodology`; absent means `note`; `conjecture` is refused |
| `repository_url` | Literal `https://github.com/<owner>/<repo>` with bounded ASCII slugs |
| `issues_url` | Literal GitHub `<owner>/<repo>/issues`; must match a supplied repository; otherwise projected as `<repository_url>/issues` when available |
| `version_label` | Nonempty display string, at most 64 characters, no control characters |
| `changelog` | Nonempty Markdown/plain text, at most 10,000 characters |

Repository URLs forbid credentials, query/fragment, encoding and trailing slash.
MSC codes remain optional, including `msc: []` for methodology. Public collection
list/detail responses expose the effective kind and these optional fields. Detail
`GET /api/v1/collected-papers/<work-id>?version=N` additionally exposes full current
`versions` history, oldest first, even when an older version is selected:

```json
{"versions":[{"revision":"1","published_on":"2026-11-27T00:00:00Z","version_label":"v1.0","changelog":"Initial protocol.","pdf":{"url":"/api/v1/collected-papers/protocol/files/pdf?version=1","bytes":1,"sha256":"<exact hash>"},"source":{"url":"/api/v1/collected-papers/protocol/files/source?version=1","bytes":1,"sha256":"<exact hash>"}}]}
```

Each history entry may also expose its checked `archive` citation. Private review
records and producer/operator identities remain omitted. Existing exact-retry,
changed-payload conflict and exact-current-predecessor rules are unchanged. See
[Methodology papers](METHODOLOGY_PAPERS.md) for delivery CLI and workflow usage.

Prose theoretical manuscripts need no numbered theorem/lemma structure. Intake
uses `kind: "contribution"` for a source-bound whole-manuscript review scope, with
`has_proof: false`; the audit must read the full manuscript. It is not a formal
proposition. An upload-first draft may change between `paper` and `methodology`
in final metadata under the usual source/revision fence. Theory-model utility
may use `kind: "theoretical_model"`, with supported problem, progress, prerequisites
and discharge. Formalization candidates for prose scopes require an exact
`target_statement` (at most 20,000 characters) and `source_location` (at most
1,000); missing or oversized values cannot ground a probe.

`GET /formalization-requests/{number}/discussion?before=<comment-id>` returns
`{items,next_before}` with at most 50 durable first-party comments, newest first.
Each author has only `person` (Mathesis profile identity) and `display_name`.
Imported GitHub comments remain in the shared snapshot with their original author;
command-only activity is filtered from that public discussion projection.
`POST` on the same route requires sign-in and `{nonce:<UUID>,body:<text>}`.
Identity/time/id come from the server. Exact retries return the original comment;
a changed body with that nonce returns 409. Empty, operation-only, control text,
more than 20,000 UTF-8 bytes or additional input fields return 422. The existing
cookie-origin rule applies. Unknown canonical request IDs return 404. Comments
survive imported snapshot replacement, carry no proof credit and need no model quota.

The local integration test `RequestDiscussion.integration.test.tsx` is opt-in:
with a disposable Mongo database and loopback API in development sign-in mode
(`WISHPOOL_ADMIN_SUBJECTS=dev:FixtureMaintainer`, public origin
`http://127.0.0.1:5173`, API role only), run
`MATHESIS_DISCUSSION_TEST_ORIGIN=http://127.0.0.1:8080 npm test -- src/components/RequestDiscussion.integration.test.tsx --maxWorkers=1`.
It refuses non-loopback/non-development destinations. The real UI component and
HTTP client sign in with an actual server cookie, post to the real API/Mongo,
retry after a lost response, and reload after imported snapshot replacement.
Use only the disposable test database; the test replaces its imported fixture.
