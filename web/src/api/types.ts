/*
 * Wire types for the wishpool HTTP API v3, copied from `docs/API.md`.
 * Keep this file in step with that document; the frontend calls no route
 * the document does not list.
 */

// ── Errors and listings ──────────────────────────────────────────────────

export type ProblemCode =
  | 'not_authenticated'
  | 'forbidden'
  | 'not_found'
  | 'invalid'
  | 'conflict'
  | 'stale_revision'
  | 'unavailable';

/** An `application/problem+json` body, read defensively. */
export interface Problem {
  type?: string;
  title?: string;
  status?: number;
  detail?: string;
  code?: string;
}

export type Listing<T> = { items: T[]; next_before: string | null };

export type PreparedPaperTarget = {
  identity: string;
  status: 'prepared';
  work: string;
  version: number;
  archive_sha256: string;
  repository: { id: number; origin: string; current: string; revision: string; tree: string };
  source: {
    reading?: {
      protocol: string;
      receipt_sha256: string;
      pdf_sha256: string;
      pdf_url: string;
    };
    kind: 'collected' | 'record';
    url: string;
    path: string;
    revision: string;
    sha256: string;
    bytes: number;
    locator: string;
    authors: string[];
    prior_credit: string;
  };
  target: {
    id: string;
    kind: 'written-result' | 'open-question';
    lean: string;
    sha256: string;
    environment: { lean_toolchain: string; mathlib_revision: string };
    reading: Record<
      'en' | 'zh',
      {
        title: string;
        statement: string;
        motivation: string;
        credit: string;
        contribution: string;
      }
    >;
  };
  selection: {
    priority: 'start_here' | 'next' | 'deep';
    reason: { en: string; zh: string };
    dependencies: { entry_id: string; target_identity: string | null }[];
  };
  provenance: Record<string, string>;
  package: { path: string; sha256: string };
  template?: PreparedTargetTemplate;
};

export type PreparedTargetTemplate = {
  schema: 'mathesis.formalization-target-template.v1';
  role: 'main_result' | 'key_lemma' | 'other_result' | 'open_question';
  status: 'awaiting_formalization' | 'open';
  fields: {
    definitions: string;
    domains: string;
    quantifiers: string;
    assumptions: string;
    conclusions: string;
    boundaries: string;
    nonvacuity: string;
    why_useful: string;
    prerequisites: string;
  };
  coverage: {
    state: 'new';
    checked: 'paper_repository_targets'[];
    external: 'not_checked' | 'checked';
    comparison?: {
      relation: 'covered' | 'partial' | 'not_found_in_scope' | 'undetermined';
      query_receipt_sha256: string;
      review_sha256: string;
      checked_at: string;
      sources: {
        name: string;
        repository: string;
        revision: string;
        source_url: string;
        license: string;
      }[];
      declarations: { name: string; url: string; source_sha256: string }[];
      limits: string[];
    };
  };
  lean_check:
    | {
        state: 'passed';
        checker: 'mathesis.target-elaboration.v1';
        target_sha256: string;
        closed_prop_guard: true;
        checked_at: string;
      }
    | { state: 'pending' };
};

// ── Referee rounds and editorial feedback ────────────────────────────────

export type Recommendation = 'accept' | 'minor_revision' | 'major_revision' | 'reject';
export type Severity = 'major' | 'minor';
export type Correctness = 'correct' | 'gap' | 'error' | 'not_checked';
export type AuditedClaim = {
  coverage?: ClaimCoverage;
  methodology?: MethodologyReading;
  conjecture?: ConjectureReading;
  claim: string;
  correctness: Correctness;
  comment: string;
  shape?: ProofShape | null;
  witnesses: string[];
  known?: string | null;
  referee_agreed: boolean;
};
export type RefereeAudit = {
  response_assessments?: {
    response_id: string;
    status: 'addressed' | 'unresolved' | 'not_checkable';
    explanation: string;
    evidence: { path: string; sha256: string }[];
  }[];
  verdict: Recommendation;
  agrees_with_referee: boolean;
  summary: string;
  claims: AuditedClaim[];
  concerns: {
    concern: string;
    status: 'confirmed' | 'refuted' | 'not_checkable';
    note: string;
    evidence?: string;
    basis?: string;
    location?: string;
  }[];
};

export type ImprovementKind =
  'gap' | 'strengthen' | 'generalize' | 'computation' | 'literature' | 'exposition';
export type Effort = 'small' | 'medium' | 'large';
export type ImprovementEvidence = 'checked' | 'proposed';
export type Feasibility = 'ready' | 'needs_library' | 'hard';

export type RefereeConcern = { claim?: string; severity: Severity; issue: string };
export type RefereeClaim = {
  conjecture?: ConjectureReading;
  claim: string;
  shape: ProofShape;
  witnesses: string[];
  known?: string;
  note: string;
};
export type RefereeReport = {
  recommendation?: Recommendation;
  summary: string;
  strengths: string[];
  concerns: RefereeConcern[];
  claims: RefereeClaim[];
  limits: string[];
  text: string;
};
export type TargetPriorWork = {
  verdict: 'known' | 'specialization_of' | 'related' | 'not_located';
  source?: string;
  location?: string;
  note: string;
};
export type ImprovementTarget = {
  rank?: number;
  target_statement?: string;
  feasibility?: string;
  risk?: string;
  prior_work?: TargetPriorWork;
};
export type Improvement = ImprovementTarget & {
  claim?: string;
  kind: ImprovementKind;
  suggestion: string;
  how_we_help: string;
  effort: Effort;
  status: ImprovementEvidence;
  evidence: string;
};
export type FormalizationCandidate = {
  claim: string;
  feasibility: Feasibility;
  mathlib: string[];
  missing: string[];
  lean_sketch: string;
  plan: string;
  effort: Effort;
};
export type Advice = {
  summary: string;
  value?: {
    significance: string;
    weakest_point: { text: string; claim: string | null };
  };
  improvements: Improvement[];
  formalization: FormalizationCandidate[];
};
export type LetterDraft = { subject: string; body: string; note: string };
export type ProbeOutcome = 'compiled' | 'failed';
export type FormalAttempt = {
  claim: string;
  outcome: ProbeOutcome;
  theorem?: string;
  lean?: string;
  axioms?: string[];
  note?: string;
  log?: string;
};
/** A private, staff-only formalization probe; never a recorded formalization. */
export type FormalProbe = { toolchain?: string; attempts: FormalAttempt[]; summary?: string };

export type StepState<T> =
  | { state: 'pending' }
  | { state: 'running'; task?: string; queue_position?: number; since: string }
  | { state: 'done'; result: T; at: string }
  | { state: 'failed'; reason: string; detail?: string; retryable: boolean; at: string }
  | { state: 'skipped'; reason: string };
export type Step<T> = {
  engine?: string;
  model?: string;
  attempts: number;
  client_ref?: string;
  input_digest?: string;
  state: StepState<T>;
};
export type FormalizationSuggestion = {
  excerpt?: boolean;
  claim: string;
  target_statement?: string;
  source_location?: string;
  feasibility: Feasibility;
  plan: string;
};
export type RefereeRound = {
  /** Server-projected recovery for a settled interruption, including private reviews. */
  interruption?: { automatic: boolean; detail: string };
  waiting_since?: string;
  letter_contract?: number;
  formalization_suggestions?: FormalizationSuggestion[];
  research_suggestions?: (ImprovementTarget & {
    claim?: string;
    kind: ImprovementKind;
    suggestion: string;
    progress?: string;
    status?: ImprovementEvidence;
    excerpt: boolean;
  })[];
  computation_contract?: number;
  computation_receipts?: ComputationReceipt[];
  knowledge_contract?: number;
  knowledge_events?: KnowledgeEvent[];
  review_contract?: number;
  review_method?: string;
  /** Safe lifecycle projection; older servers may omit it. */
  progress?: Record<'referee' | 'audit' | 'advice' | 'letter' | 'formal', StageProgress>;
  source_sha256?: string;
  response_ids?: string[];
  number: number;
  version: number;
  claims_revision: number;
  started_at: string;
  referee: Step<RefereeReport>;
  audit?: Step<RefereeAudit>;
  /** Omitted from the author projection. */
  advice?: Step<Advice>;
  /** Absent on rounds stored before the probe existed. */
  formal?: Step<FormalProbe>;
  /** Drafts are staff-only; authors read sent letters. */
  letter?: Step<LetterDraft>;
};
export type StageProgress =
  | { state: 'pending' | 'skipped' }
  | { state: 'running'; since: string }
  | { state: 'done'; at: string }
  | { state: 'failed'; at: string; retryable: boolean };
export type FeedbackLetter = {
  round?: number;
  assessment?: Recommendation | null;
  subject: string;
  body: string;
  note: string;
  edited: boolean;
  sent_by: string;
  sent_at: string;
};
export type FindingResponse = {
  id: string;
  round: number;
  concern: number;
  version: number;
  claims_revision: number;
  body: string;
  author: string;
  at: string;
};
export type NewFindingResponse = Pick<
  FindingResponse,
  'round' | 'concern' | 'version' | 'claims_revision' | 'body'
>;
export type RefereeFile = {
  finding_responses?: FindingResponse[];
  cma_attempts?: CmaAttemptView[];
  id: string;
  rounds: RefereeRound[];
  letters: FeedbackLetter[];
  revision: number;
};
export type SendFeedback = {
  subject: string;
  body: string;
  note?: string;
  assessment?: Recommendation;
};

// ── People and sign-in ───────────────────────────────────────────────────

export type Role = 'editor' | 'endorser' | 'reviewer' | 'admin';
export type Person = {
  github?: { id: number; login: string; verified_at: string };
  id: string;
  display_name: string;
  email?: string;
  picture?: string;
  orcid?: string;
  affiliation?: string;
  roles: Role[];
  created_at: string;
  last_seen_at: string;
};

/** `GET /auth/session`. */
export type Session =
  | { authenticated: false; donations_enabled?: boolean; dev_sign_in?: boolean }
  | { authenticated: true; person: Person; donations_enabled?: boolean; dev_sign_in?: boolean };

// ── Policy ───────────────────────────────────────────────────────────────

export type Stage = 'hygiene' | 'claims' | 'literature' | 'escape';
/** Stages an editor or reviewer account files reports on (`claims` is the author's). */
export type ReportedStage = Exclude<Stage, 'claims'>;

export type Policy = {
  human_judgement: Stage[];
  required_endorsements: number;
  max_active_per_author: number;
};
export type PolicyStage = { stage: Stage; code: string; title: string; description: string };
/** `GET /policy`. */
export type PolicyDocument = { policy: Policy; stages: PolicyStage[] };

// ── Papers ───────────────────────────────────────────────────────────────

export type AiUseLevel = 'none' | 'assisted' | 'substantial' | 'primarily';
export type AiDisclosure = { level: AiUseLevel; statement: string };

export type SubmissionKind = 'paper' | 'note' | 'conjecture' | 'methodology';
export type TypedConjecture = {
  title: string;
  statement: string;
  background?: string;
  origin?: string;
};
export type NewPaper = {
  title?: string;
  abstract_text?: string;
  purpose?: 'publication' | 'review_only';
  review_scope?: string;
  processing_consent?: string;
  archive_consent?: string;
  kind?: SubmissionKind;
  make_public_after_acceptance?: boolean;
  typed_conjecture?: TypedConjecture;
  ai_disclosure: AiDisclosure;
  /** Overrides `\author`. */
  authors?: Author[];
  /** e.g. "11B83". */
  msc?: string[];
  /** The paper's persistent identifier, when it already has one. */
  doi?: string | null;
  open_to_contributors?: boolean;
};
export type Author = {
  /**
   * Reader projections write the name as "Given Family": a stored single-comma
   * "Family, Given" is shown reordered; every other name is as stored.
   */
  name: string;
  person?: string;
  orcid?: string;
  affiliation?: string;
  google_scholar?: string;
  website?: string;
};

export type SourceKind =
  'doi' | 'arxiv' | 'hexagon' | 'zenodo' | 'oeis' | 'url' | 'personal' | 'named_work';
export type Source = { kind: SourceKind; locator: string; year?: number };

export type ClaimKind =
  | 'contribution'
  | 'theorem'
  | 'proposition'
  | 'lemma'
  | 'corollary'
  | 'claim'
  | 'conjecture'
  | 'question';
export type ClaimRole = 'main' | 'supporting';
export type Settles = { name: string; source: Source };
export type Claim = {
  /** C1, C2, … */
  id: string;
  kind: ClaimKind;
  label: string;
  latex_label?: string;
  /** LaTeX. */
  statement: string;
  role: ClaimRole;
  has_proof: boolean;
  section?: string;
  depends_on: string[];
  settles?: Settles;
};
export type ClaimConfirmation = {
  depends_on_conjectures?: { record: string; claim: string }[];
  id: string;
  kind: ClaimKind;
  role: ClaimRole;
  depends_on?: string[];
  settles?: Settles | null;
  excluded?: boolean;
};

export type Blob = { id: string; bytes: number; sha256: string };
export type PlainLanguageText = { en: string; zh: string };
export type PaperExplanation = {
  version: number;
  claims_revision: number;
  source_sha256: string;
  text: PlainLanguageText;
  prepared_at: string;
};
export type PaperVersion = {
  plain_language?: PaperExplanation;
  explanation_generation?: number;
  evidence?: EvidenceAttachment[];
  number: number;
  archive: Blob;
  filename: string;
  main_file: string;
  pdf?: Blob;
  compile_error?: string;
  parse_warnings: string[];
  /** Preamble math macros, KaTeX syntax (`"\\rep": "\\operatorname{rep}"`). */
  macros: Record<string, string>;
  note: string;
  uploaded_at: string;
  archive_consent?: {
    marker: string;
    at: string;
    version: number;
    source_sha256: string;
  };
  archive_record?: {
    citation: { doi: string; concept_doi?: string };
    pdf_sha256: string;
    source_sha256: string;
    checked_at: string;
  };
};

export type SubmissionStatus =
  | { state: 'draft' }
  | { state: 'in_review' }
  | { state: 'review_complete' }
  | { state: 'accepted'; record: string }
  | { state: 'not_accepted' }
  | { state: 'withdrawn' };
export type AnalysisVisibility = 'undecided' | 'public' | 'private';

export type Submission = {
  repository_access?: {
    generation: number;
    maintainers: string[];
    bindings: Record<string, { id: number; login: string; verified_at: string }>;
    history: { id: number; login: string; verified_at: string }[];
  };
  removed_from_work_at?: string;
  intake?: { confirmed_request: string | null };
  purpose?: 'publication' | 'review_only';
  review_scope?: string;
  conjecture_dependencies?: {
    from: string;
    target: { record: string; claim: string };
    target_version: number;
    target_claims_revision: number;
  }[];
  kind: SubmissionKind;
  lean_statements: LeanStatementAttempt[];
  id: string;
  submitter: string;
  title: string;
  abstract_text: string;
  authors: Author[];
  ai_disclosure: AiDisclosure;
  msc: string[];
  doi?: string;
  /** The last is current. */
  versions: PaperVersion[];
  /** Read from the current version, awaiting confirmation. */
  extracted: Claim[];
  /** Confirmed. */
  claims: Claim[];
  claims_revision: number;
  /** Append-only; the latest per stage for the current claims counts. */
  reports: StageReport[];
  status: SubmissionStatus;
  decision?: Decision;
  open_to_contributors: boolean;
  analysis_visibility: AnalysisVisibility;
  formalization: { repository?: string; items: FormalizationItem[] };
  conjectures: ConjectureFollowUp[];
  created_at: string;
  updated_at: string;
  revision: number;
};

// ── Review ───────────────────────────────────────────────────────────────

export type Evidence = { kind: string; locator: string; note: string };
export type Ratio = { numerator: number; denominator: number };

export type RejectReason =
  | { reason: 'hygiene'; detail: string }
  | { reason: 'known_result'; claim: string; prior: Source }
  | { reason: 'bind_only' }
  | { reason: 'no_main_result' }
  | { reason: 'incorrect_result'; claim: string }
  | { reason: 'unchecked_result'; claim: string }
  | { reason: 'insufficient_evidence' | 'insufficient_utility'; claim: string; detail: string }
  | { reason: 'conjecture'; detail: string }
  | { reason: 'out_of_scope'; detail: string };

export type Outcome =
  | { outcome: 'pass' }
  | { outcome: 'fail'; reason: RejectReason }
  | { outcome: 'needs_human'; question: string };

export type Reviewer =
  | { kind: 'human'; person: string }
  | { kind: 'machine'; account: string; engine: string; model?: string };

export type HygieneCheck = { name: string; passed: boolean; detail: string };
export type PriorRelation = 'same' | 'implies' | 'related';
export type PriorWork = { claim: string; source: Source; relation: PriorRelation; note: string };
export type ProofShape = 'bind_only' | 'content' | 'undetermined';
export type EvidenceStatus = 'supported' | 'unsupported' | 'insufficient';
export type MethodologyReading = {
  knowledge?: {
    receipt_ids: string[];
    complete: boolean;
    audited_relation: CoverageRelation | null;
  };
  baseline: { statement: string; location: string; source: string | null }[];
  searched: string[];
  literature: EvidenceStatus;
  binding_analysis: string;
  delta: string;
  escape: ProofShape;
  witnesses: {
    kind: 'intermediate' | 'conclusion';
    statement: string;
    location: string;
    non_binding_step: string;
    live_use: string;
  }[];
  utility: {
    kind:
      | 'methodology'
      | 'general_theorem'
      | 'theoretical_model'
      | 'finite_enumeration'
      | 'checker'
      | 'numeric_reduction'
      | 'certified_instance'
      | 'counterexample';
    status: EvidenceStatus;
    rationale: string;
    problem: string;
    progress: string;
    prerequisites: string;
    discharge: string;
  };
  settlement: {
    status: EvidenceStatus;
    problem: Settles;
    statement: string;
    assumptions: string;
    prior_status: string;
    resolution: string;
    matching_argument: string;
    opened_source: string;
  } | null;
  information_gain: {
    model: string;
    readout: string;
    task: string;
    correspondence: string;
    evidence: string;
    status: EvidenceStatus;
  } | null;
  limits: string[];
};
export type EscapeRate = { arena: string; before: Ratio; after: Ratio; artifact: string };
export type EscapeAssessment = {
  methodology?: MethodologyReading;
  conjecture?: ConjectureReading;
  claim: string;
  shape: ProofShape;
  witnesses: string[];
  rationale: string;
  correctness?: Correctness;
  escape_rate?: EscapeRate;
};

export type StagePayload =
  | { stage: 'hygiene'; checks: HygieneCheck[] }
  | { stage: 'claims'; claims: Claim[] }
  | { stage: 'literature'; prior: PriorWork[]; searched: string[] }
  | { stage: 'escape'; assessments: EscapeAssessment[] };

export type StageReport = {
  stage: Stage;
  outcome: Outcome;
  summary: string;
  payload: StagePayload;
  evidence: Evidence[];
  reviewer: Reviewer;
  claims_revision: number;
  filed_at: string;
};
export type ReportDraft = {
  outcome: Outcome;
  summary: string;
  payload: StagePayload;
  evidence?: Evidence[];
};
/** `POST /submissions/{id}/stages/{stage}/reports`. */
export type FileReport = { report: ReportDraft; filed_by?: { engine: string; model?: string } };

export type AdmissionBasis = 'escape_witness' | 'open_problem_settlement' | 'open_conjecture';
export type Decision =
  | { decision: 'pending'; awaiting: Stage; detail: string }
  | { decision: 'accept'; basis: AdmissionBasis }
  | { decision: 'not_accepted'; reasons: RejectReason[] };

export type NewJudgement = { shape: ProofShape; witnesses: string[]; rationale: string };
export type ClaimJudgement = {
  id: string;
  submission: string;
  claim: string;
  claims_revision: number;
  shape: ProofShape;
  witnesses: string[];
  rationale: string;
  reviewer: Reviewer;
  task?: string;
  filed_at: string;
};

export type JudgementStanding = 'confirmed' | 'corroborated' | 'proposed' | 'disputed';
export type ClaimAnalysis = {
  claim: string;
  kind: ClaimKind;
  role: ClaimRole;
  label: string;
  prior: PriorWork[];
  known: boolean;
  assessment?: EscapeAssessment;
  judgement?: {
    shape?: ProofShape;
    standing: JudgementStanding;
    witnesses: string[];
    judgements: number;
  };
  formalization?: ItemState;
};
export type PaperAnalysis = {
  submission: string;
  main_results: number;
  main_with_content: number;
  main_known: number;
  open_statements: number;
  formalized: number;
  claims: ClaimAnalysis[];
};

// ── After acceptance ─────────────────────────────────────────────────────

export type FormalArtifact = {
  repository: string;
  /** 40 hex. */
  commit: string;
  declarations: string[];
};
export type ItemState =
  | { state: 'proposed' }
  | { state: 'approved' }
  | { state: 'declined'; reason: string }
  | { state: 'in_progress' }
  | { state: 'verified'; artifact: FormalArtifact; axioms: string[]; contribution?: string };
export type FormalizationProgressState =
  | 'target_preparing'
  | 'awaiting_author'
  | 'proof_queued'
  | 'in_progress'
  | 'partial'
  | 'verified'
  | 'blocked';
export type FormalizationProgress = {
  state: FormalizationProgressState;
  target_digest?: string;
  toolchain?: string;
  attempts: number;
  completed_lemmas: string[];
  remaining_obligations: string[];
  next_step?: string;
  note?: string;
  updated_at: string;
};
export type FormalizationItem = {
  claim: string;
  reason: string;
  state: ItemState;
  progress?: FormalizationProgress;
  updated_at: string;
};
export type FormalVerification = {
  artifact: FormalArtifact;
  axioms: string[];
  contribution?: string;
};

export type SettlementOutcome = 'proved' | 'disproved' | 'partial';
export type ConjectureState =
  | { state: 'screening' }
  | { state: 'taken_up' }
  | { state: 'not_pursued'; reason: string }
  | { state: 'settled'; outcome: SettlementOutcome; summary: string; evidence: Evidence[] };
export type ConjectureFollowUp = { claim: string; state: ConjectureState; updated_at: string };

export type ConjectureReading = {
  well_posed: boolean;
  well_posed_reason: string;
  status: 'open' | 'known_true' | 'known_false' | 'special_case_of_known' | 'unclear';
  status_reason: string;
  named_works: string[];
  escape: ProofShape;
  escape_reason: string;
  suggestions: string[];
};
export type LeanStatementAttempt = {
  faithfulness?: {
    verdict: 'faithful' | 'weaker' | 'stronger' | 'different' | 'trivial';
    reason: string;
    mismatch: string;
    regenerated: boolean;
  } | null;
  claim: string;
  version: number;
  claims_revision: number;
  lean: string;
  digest: string;
  toolchain: string;
  reading: string;
  created_at: string;
  response:
    | { state: 'awaiting_author' }
    | { state: 'confirmed'; author: string; at: string }
    | { state: 'rejected'; comment: string; at: string };
};
export type ConjectureSummary = {
  kind?: SubmissionKind;
  authors?: Author[];
  accepted_at?: string;
  new_results?: number;
  lean_verified?: number;
  claim: string;
  source: string;
  status: 'open' | 'solved' | 'disproved';
  attempts: number;
  solver: Entrant | null;
  record: string;
  title: string;
  statement: string;
  lean_statement_status: 'none' | 'awaiting_author' | 'confirmed';
};

// ── Public papers ────────────────────────────────────────────────────────

export type PaperSummary = {
  record: string;
  kind: SubmissionKind;
  title: string;
  authors: Author[];
  submission?: string;
  abstract_text?: string;
  msc?: string[];
  doi?: string;
  archive_consent?: boolean;
  basis?: AdmissionBasis;
  accepted_at?: string;
  main_results?: number;
  new_results?: number;
  lean_verified?: number;
};
export type PaperMaterials = {
  version: number;
  repository_url: string;
  site_url: string;
  reading: Record<string, string>;
  slides: { id: string; language: string; pdf_url?: string | null; notes_url?: string | null }[];
  visualizations: { id: string; url: string }[];
  videos?: {
    id: string;
    title: string;
    url: string;
    mp4_url: string;
    poster_url?: string | null;
  }[];
  formalization_requests?: { label: string; url: string }[];
};
export type CollectedVersion = {
  revision: string;
  published_on: string;
  version_label?: string;
  changelog?: string;
  archive?: { doi: string; concept_doi?: string };
  pdf: { url: string };
  source: { url: string };
};
export type CollectedPaper = {
  writing_credit?: {
    github_id: number;
    login: string;
    agent: string;
    issue: number;
    commit: string;
  };
  kind?: SubmissionKind;
  repository_url?: string;
  issues_url?: string;
  version_label?: string;
  changelog?: string;
  versions?: CollectedVersion[];
  materials?: PaperMaterials;
  archive?: { doi: string; concept_doi?: string };
  id: string;
  revision: string;
  previous_version?: string;
  title: string;
  abstract: string;
  authors: Author[];
  license: string;
  msc: string[];
  problems: Settles[];
  /** One entry per `problems` entry, in order; null when that problem has no page. */
  problem_links?: (ResearchProblemLink | null)[];
  published_on: string;
  plain_language?: PlainLanguageText;
  lean?: { url: string; revision: string };
  pdf: { url: string; bytes: number; sha256: string };
  source: { url: string; bytes: number; sha256: string };
};
export type CollectedProof = {
  claim: string;
  version: number;
  state: 'verified' | 'disproved' | 'open' | 'preparing' | 'needs_attention';
  target_digest?: string | null;
  reading?: string | null;
  next_step: string;
  proofs: VerifiedAttempt[];
};
export type CollectedKnowledge = {
  formalizations?: CollectedProof[];
  work: string;
  version: number;
  statements: {
    id: string;
    kind: ClaimKind;
    name: string;
    title?: string | null;
    statement: string;
    section?: string | null;
  }[];
  connections: { from: string; to: string; relation: 'references_in_manuscript' }[];
  macros: Record<string, string>;
  limitations: string[];
};
export type PublicClaim = {
  latex_label?: string;
  verified?: VerifiedAttempt | null;
  id: string;
  kind: ClaimKind;
  role: ClaimRole;
  label: string;
  statement: string;
  section?: string;
  depends_on: string[];
  lean?: FormalArtifact | null;
};
export type PublicPaper = {
  materials?: PaperMaterials;
  plain_language?: PlainLanguageText;
  problems?: ResearchProblemLink[];
  bibliography?: PublicBibliography;
  publication?: { version: number; claims_revision: number };
  origin?: ManuscriptOrigin;
  summary: PaperSummary;
  archive?: {
    licence: 'CC-BY-4.0' | string;
    consent_time: string;
    marker: string;
    doi?: string | null;
    concept_doi?: string | null;
    pdf: { bytes: number; sha256: string; url: string };
    source: { bytes: number; sha256: string; url: string };
  };
  confirmed_error_reports?: number;
  versions?: { number: number; uploaded_at: string; has_pdf: boolean; source_is_pdf?: boolean }[];
  claims?: PublicClaim[];
  formalization_repository?: string;
  macros?: Record<string, string>;
  new_content?: { claim: string; lemmas: string[] }[];
  lean_statements?: { claim: string; lean: string; digest: string; toolchain: string }[];
};

export type SourceContribution = {
  id: string;
  claim_label: string;
  role: 'problem' | 'mathematical_proof' | 'exposition' | 'formalization' | 'correction';
  contributors: { name: string; profile_url?: string }[];
  evidence_url: string;
  scope: string;
  source_revision?: string;
  depends_on?: string[];
};

export type ManuscriptOrigin = {
  problems?: ManuscriptProblem[];
  contributions?: SourceContribution[];
  problem_ids: string[];
  source_url: string;
  license: string;
  evidence: {
    claim_label: string;
    kind: 'written_proof' | 'finite_computation' | 'lean_source';
    url: string;
    scope: string;
    source_revision?: string;
  }[];
};

// ── Contributors ─────────────────────────────────────────────────────────

export type TaskKind = 'judge_escape' | 'literature_check' | 'formalize' | 'probe';
export type ContributionMode = 'own_agent' | 'hosted';
export type TaskStatus =
  | { state: 'open' }
  | { state: 'leased'; lease: { holder: string; mode: ContributionMode; until: string } }
  | { state: 'submitted'; contribution: string }
  | { state: 'done'; contribution: string }
  | { state: 'closed'; reason: string };
export type TaskState = TaskStatus['state'];
export type Task = {
  id: string;
  kind: TaskKind;
  target: { submission: string; claim: string };
  dedupe_key: string;
  title: string;
  contributors: string[];
  status: TaskStatus;
  created_by: string;
  created_at: string;
  updated_at: string;
  revision: number;
};
export type TaskContext = {
  task: Task;
  paper_title: string;
  abstract_text: string;
  claim: Claim;
  dependencies: Claim[];
  repository?: string;
  pdf_public: boolean;
  nature: string;
  macros: Record<string, string>;
};
/** `POST /submissions/{id}/tasks`. */
export type TaskGeneration = { created: number; existing: number };

export type ContributionOutput =
  | { output: 'judgement'; shape: ProofShape; witnesses: string[]; rationale: string }
  | { output: 'literature'; prior: PriorWork[]; searched: string[]; summary: string }
  | { output: 'probe_note'; note: string }
  | { output: 'pull_request'; url: string };
export type NewContribution = {
  agent: { tool: string; model: string };
  output: ContributionOutput;
  tokens?: { input: number; output: number };
};
export type ContributionStatus =
  | { state: 'submitted' }
  | { state: 'verified'; detail: string }
  | { state: 'rejected'; reason: string };
export type Contribution = {
  id: string;
  task: string;
  kind: TaskKind;
  contributor: string;
  mode: ContributionMode;
  agent: { tool: string; model: string };
  output: ContributionOutput;
  tokens?: { input: number; output: number; metered: boolean };
  status: ContributionStatus;
  submitted_at: string;
  updated_at: string;
  revision: number;
};
/** `POST /tasks/{id}/contributions`. */
export type SubmittedContribution = { contribution: Contribution; nature: unknown };
export type ContributionReview = { accept: boolean; note: string };

export type Credit = {
  contributor: string;
  verified: number;
  submitted: number;
  rejected: number;
  verified_formalizations: number;
  metered_tokens: number;
  reported_tokens: number;
};

export type GrantStatus = 'active' | 'paused' | 'revoked';
export type DonationGrant = {
  donor: string;
  monthly_cap: number;
  model: string;
  period: string;
  used: number;
  status: GrantStatus;
  created_at: string;
  updated_at: string;
  revision: number;
};
export type DonationPatch = { monthly_cap?: number; status?: GrantStatus };

export type Entrant = {
  id: string;
  name: string;
  kind: 'person' | 'agent';
  owner?: { id: string; name: string };
  retired: boolean;
  revision: number;
};
/** Library declarations that a checked proof references directly, at pinned revisions. */
export type LibraryUse = {
  libraries: LibraryPin[];
  /** Sorted; at most 64 are listed, `total` counts all of them. */
  declarations: { library: string; module: string; name: string }[];
  total: number;
  /** False when the bounded inspection stopped early. */
  complete: boolean;
};
export type LibraryPin = { name: string; revision: string; url?: string };
/**
 * Reading of a verified receipt: the checked proof references declarations of a
 * prepared library, or is new Lean. A record of references, not a comparison of meaning.
 */
export type ProofBasis =
  | {
      kind: 'library_declarations';
      libraries: LibraryPin[];
      declarations: { library: string; module: string; name: string; source?: string }[];
      total: number;
      complete: boolean;
    }
  | { kind: 'new_lean' };
export type VerificationReceipt = {
  used_constants?: string[];
  /** Present only when the checked project imported a prepared library. */
  library_use?: LibraryUse;
  verdict: 'proved' | 'disproved' | 'rejected';
  reason: string;
  target_digest: string;
  solution_digest: string;
  toolchain: string;
  axioms: string[];
  checked_at: string;
  duration: number;
};
export type VerifiedAttempt = {
  reuses?: ProofReuse[];
  modules?: Record<string, string>;
  attribution?: FormalizationAttribution;
  id: string;
  entrant: Entrant;
  receipt: VerificationReceipt;
  proof_basis?: ProofBasis;
  solution: string;
  also_verified: boolean;
};
export type AttemptView = {
  intermediate?: IntermediateProposition;
  reuses?: ProofReuse[];
  modules?: Record<string, string>;
  attribution?: FormalizationAttribution;
  id: string;
  record: string;
  claim: string;
  entrant: Entrant;
  state: 'queued' | 'proved' | 'disproved' | 'rejected' | 'superseded';
  reason?: string | null;
  receipt: VerificationReceipt | null;
  proof_basis?: ProofBasis;
  solution: string;
  note?: string;
};
export type ConjectureDetail = {
  summary: ConjectureSummary;
  macros: Record<string, string>;
  target: { claim: string; lean: string; digest: string; toolchain: string } | null;
  verified_attempts: VerifiedAttempt[];
};
export type LeaderboardRow = {
  rank: number;
  entrant: Entrant;
  solved: number;
  disproved: number;
  score: number;
  others: number;
  total: number;
  last_solve: string;
};
export type EntrantProfile = {
  contributions?: {
    origin: ProofReuse;
    intermediate: IntermediateProposition;
    source_title: string;
    source_authors: Author[];
    attribution: FormalizationAttribution | null;
    receipt: VerificationReceipt;
  }[];
  others: number;
  total: number;
  errors_found: number;
  formalized: {
    record: string;
    claim: string;
    title: string;
    attempt: string;
    receipt: VerificationReceipt;
  }[];
  entrant: Entrant;
  solutions: {
    record: string;
    claim: string;
    title: string;
    attempt: string;
    receipt: VerificationReceipt;
  }[];
};
export type SolveNotification = {
  attempt: string;
  record: string;
  claim: string;
  entrant: Entrant;
  at: string;
};

export type CmaBinding = {
  person: string;
  subject: string;
  revision: number;
  generation: number;
  status: 'disconnected' | 'setup_needed' | 'ready' | 'unusable';
  reason: string;
  workspace_id: string | null;
  sandbox_id: string | null;
  sandbox_profile: { id: string; revision: number } | null;
  checked_at: string | null;
  created_at: string;
  updated_at: string;
};
export type MyCmaStatus = { enabled: boolean; binding: CmaBinding; setup_url: string };
export type CmaAttemptView = {
  kind?:
    | 'audit'
    | 'advice'
    | 'letter'
    | 'referee'
    | 'problem_referee'
    | 'lean_probe'
    | 'conjecture_target'
    | 'research_target'
    | 'research_faithfulness'
    | 'problem_audit'
    | 'target_faithfulness'
    | 'error_report_audit'
    | 'binding_audit'
    | 'venue_attempt'
    | 'paper_explanation'
    | 'legacy_unknown';
  round?: number | null;
  claim?: string | null;
  target_generation?: number | null;
  step: string;
  attempt: number;
  payer: 'author' | 'operator';
  reason: string;
  status: 'running' | 'succeeded' | 'failed';
  admitted_at: string | null;
  finished_at: string | null;
};

export const PROCESSING_CONSENT_VERSION = 'ai-review-2026-10-11';
/** Upload/submit action, not a separate AI-processing acknowledgement. */
export const PROCESSING_REQUEST_VERSION = 'ai-review-request-2026-10-29';
export const PROCESSING_CONSENT_TEXT =
  'I agree that the source and statements may be processed by external AI systems for mathematical review.';
export type ErrorSubject =
  | { kind: 'statement'; claim: string }
  | { kind: 'target'; claim: string; digest: string }
  | { kind: 'review' };
export type NewErrorReport = {
  subject: ErrorSubject;
  text: string;
  solution?: string;
  as_agent?: string;
};
export type ErrorReport = {
  id: string;
  record: string;
  reporter: Entrant;
  subject: ErrorSubject;
  text: string;
  created_at: string;
  resolution: {
    verdict: 'confirmed' | 'refuted' | 'unclear';
    reason: string;
    evidence: string;
    at: string;
  } | null;
  solution?: string;
  receipt?: VerificationReceipt;
};
export type Supporter = { name: string; tokens: number };
export type StatementDetail = {
  publication?: { version: number; claims_revision: number } | null;
  record: string;
  title: string;
  claim: PublicClaim;
  target: ConjectureDetail['target'];
  verified_attempts: VerifiedAttempt[];
  macros: Record<string, string>;
};

export interface NewLeanDeposit {
  project_files?: Record<string, string>;
  modules?: Record<string, string>;
  formalizers?: string[];
  source_revision?: string;
  title: string;
  authors: string[];
  statement: string;
  source_reference: Source;
  toolchain: string;
  license: string;
  solution: string;
}
export interface LeanDeposit extends Omit<NewLeanDeposit, 'solution' | 'modules'> {
  id: string;
  owner: string;
  modules?: Record<string, { id: string; bytes: number; sha256: string }>;
  source: { id: string; bytes: number; sha256: string };
  submitted_at: string;
  attempts: string[];
  revision: number;
}

export interface FormalizationAttribution {
  formalizers?: string[];
  source_revision?: string;
  deposit: string;
  authors: string[];
  source_reference: Source;
  license: string;
}

export interface FormalizationOpportunity {
  record: string;
  claim: string;
  version?: number;
  title: string;
  label: string;
  statement: string;
  authors: Author[];
  kind: 'paper' | 'conjecture';
  status: 'preparing' | 'open' | 'verified' | 'disproved';
  macros?: Record<string, string>;
  target_digest: string | null;
  toolchain: string | null;
  verified_count: number;
  contributor: Entrant | null;
  attribution: FormalizationAttribution | null;
  receipt: VerificationReceipt | null;
  /** Absent until a proof is verified. */
  proof_basis?: ProofBasis | null;
}

export interface LeanPreflight {
  modules: number;
  source_bytes: number;
  errors: string[];
  warnings: string[];
  dependencies: string[];
  requires_adapter: boolean;
}
export interface EvidenceAttachment {
  replay_protocol?: string;
  path: string;
  kind: 'certificate' | 'computation' | 'source' | 'data' | 'supplement';
  description: string;
  claims: string[];
  source_url?: string;
  source_revision?: string;
  bytes: number;
  sha256: string;
}

// Private knowledge evidence; a query hit is a candidate, not an entailment proof.
export type CoverageRelation = 'unknown' | 'candidate' | 'covered' | 'refuted';
export type CoverageSubject = {
  submission: string;
  version: number;
  claims_revision: number;
  round: number;
  claim: string;
  source_digest: string;
  claim_digest: string;
};
export type KnowledgeDeclarationRef = {
  snapshot: string;
  module_path: string;
  declaration_name_key: string;
  statement_id: string;
  type_digest: string;
};
export type KnowledgeQueryIntent = {
  id: string;
  subject: CoverageSubject;
  snapshot: string | null;
  index_revision: string | null;
  request_digest: string;
  query: string;
  scopes: string[];
  admitted_at: string;
};
export type KnowledgeQueryReceipt = Omit<KnowledgeQueryIntent, 'admitted_at'> & {
  protocol: string;
  state: 'complete' | 'partial' | 'timeout' | 'unavailable' | 'invalid_publication';
  response?: { id: string; bytes: number; sha256: string };
  returned: KnowledgeDeclarationRef[];
  limits: string[];
  retryable: boolean;
  started_at: string;
  completed_at: string;
};
export type ClaimCoverage = {
  subject: CoverageSubject;
  receipt_ids: string[];
  relation: CoverageRelation;
  qualification:
    | { level: 'candidate' }
    | { level: 'source_audited'; auditor: string; audit_id: string }
    | { level: 'certificate_claim'; protocol: string; artifact_digest: string };
  summary: string;
  limits: string[];
  binding: null | {
    premises: KnowledgeDeclarationRef[];
    relation: 'equivalent' | 'instance' | 'implies' | 'refutes' | 'proof_use';
    parameters: { parameter: string; expression: string }[];
    hypotheses: { hypothesis: string; argument: string }[];
    argument: string;
    unresolved: string[];
    source_lineage: string[];
  };
};
export type KnowledgeEvent =
  | { event: 'query_admitted'; intent: KnowledgeQueryIntent }
  | { event: 'query_completed'; receipt: KnowledgeQueryReceipt }
  | { event: 'coverage_assessed'; assessment: ClaimCoverage; at: string };

export interface ComputationReceipt {
  protocol: string;
  round: number;
  version: number;
  claims_revision: number;
  source_sha256: string;
  attachment: EvidenceAttachment;
  state: 'counterexample' | 'not_counterexample' | 'invalid_input' | 'arithmetic_limit';
  dimension: number | null;
  numerator: string | null;
  denominator: string | null;
  explanation: string;
  checked_at: string;
}

export type ResearchCandidate = {
  digest: string;
  subject: CoverageSubject;
  gap: { kind: 'hypothesis' | 'bridge'; index: number };
  unresolved_text: string;
  original_statement: string;
  receipt_ids: string[];
  binding: NonNullable<ClaimCoverage['binding']>;
};
export type ResearchGoal = {
  definitions: string[];
  hypotheses: string[];
  quantifiers: string;
  conclusion: string;
  correspondence: string;
};
export type NewResearchObligation = {
  round: number;
  claim: string;
  gap: ResearchCandidate['gap'];
  candidate_digest: string;
  goal: ResearchGoal;
  budget: { max_attempts: number; expires_at: string };
  consent: string;
};
export type ResearchAttempt = {
  id: string;
  target_digest: string;
  solution_digest: string;
  submitted_at: string;
  note: string;
  receipt: VerificationReceipt | null;
  invalidated: string | null;
};
export type ResearchAttemptInput = {
  target_digest: string;
  solution: string;
  modules?: Record<string, string>;
  note?: string;
};
export type ResearchView = {
  candidates: ResearchCandidate[];
  obligations: {
    state: string;
    target: LeanStatementAttempt | null;
    attempts: ResearchAttempt[];
    obligation: {
      id: string;
      candidate: ResearchCandidate;
      goal: ResearchGoal;
      budget: NewResearchObligation['budget'];
      authorized_at: string;
      authorized_by: string;
      consent: string;
    };
  }[];
};

export type KnowledgeCapabilities = {
  source_query_protocol: string;
  default_source_ranker: string;
  coverage_certificates: {
    supported: boolean;
    recognized_protocols: string[];
    reason_code: string;
    reason: string;
    required_bindings: string[];
    ordinary_lean_establishes_coverage: boolean;
  };
};

export type KnowledgeBinding = NonNullable<ClaimCoverage['binding']>;
export type RequestContributor = { id?: number | null; login: string; url: string; agent: boolean };
export type RequestPriorityReading = {
  label: string;
  why: string;
  prerequisites: string[];
  effort: string;
};
export type RequestPriority = {
  target_id: string;
  target_digest: string;
  source_digest: string;
  group: string;
  dependencies: string[];
  reading: RequestPriorityReading;
  translations: Record<string, RequestPriorityReading>;
};
export type SharedFormalizationRequest = {
  priority?: RequestPriority | null;
  source_digest?: string;
  number: number;
  title: string;
  body?: string;
  comments?: {
    id: number;
    author: RequestContributor;
    body: string;
    created_at: string;
    updated_at: string;
  }[];
  url: string;
  state: 'open' | 'claimed' | 'merged' | 'closed';
  updated_at: string;
  requested_by: string;
  claimants: RequestContributor[];
  completions: {
    url: string;
    revision: string;
    merged_at: string;
    contributor: RequestContributor;
    ranked: boolean;
    proof_origin?: {
      url: string;
      revision: string;
      receipt_url: string;
      integrator: RequestContributor;
    } | null;
  }[];
  paper_repository: string | null;
  lean_source: string | null;
  curated_target?: {
    request: number;
    request_kind: string;
    source_digest: string;
    statement: string;
    motivation: string;
    contribution?: string;
    known_evidence: string;
    credit: string;
    references: string[];
    state: string;
    basis: string;
    gaps: { code: string; detail: string }[];
    translations: Record<
      string,
      { statement: string; motivation: string; credit: string; contribution?: string }
    >;
  } | null;
  contribution_target?: {
    request_source_digest?: string | null;
    id: string;
    revision: string;
    lean: string;
    target_digest: string;
    toolchain: string;
    source_url: string;
    review: {
      reviewer: string;
      source_statement: string;
      definitions: string;
      hypotheses: string;
      conclusion: string;
      correspondence: string;
      scope: string;
    };
  } | null;
  admitted_target?: {
    request_source_digest: string;
    target_digest: string;
    source_url: string;
    toolchain?: string | null;
  } | null;
};
export type SharedRequestsSnapshot = {
  revision: number;
  observed_at: string | null;
  requests: SharedFormalizationRequest[];
  paper_targets?: PaperProofTarget[];
};
export type PaperProofTarget = {
  identity: string;
  request_alias?: { request: number; request_source_digest: string; target_digest: string };
  id: string;
  work: string;
  version: number;
  paper_title: string;
  authors: string[];
  source_authors: string[];
  prior_credit: string;
  primary: boolean;
  kind: 'written_result' | 'open_question';
  state: 'preparing' | 'ready' | 'verified' | 'disproved' | 'source_conflict';
  reading: PaperTargetReading;
  translations?: Record<string, PaperTargetReading>;
  source_url: string;
  source_location: string;
  repository_url: string;
  target_url?: string;
  target_sha256?: string;
  solution_path?: string;
  contribution_url?: string;
  proofs?: {
    contributor: RequestContributor;
    pull_url: string;
    proof_url: string;
    receipt_url: string;
    receipt_sha256?: string;
    run_url: string;
    outcome: 'proved' | 'disproved';
    library_url?: string;
  }[];
};
export type PaperTargetReading = { title: string; statement: string; value: string };
export type SharedRequestBoard = {
  repository: string;
  observed_at: string | null;
  rows: {
    rank: number;
    contributor: RequestContributor;
    completed: number;
    requests: number[];
    paper_targets?: { identity: string; title: string }[];
  }[];
};
export type BindingTarget = {
  subject: CoverageSubject;
  statement: string;
  sources: KnowledgeDeclarationRef[];
};
export type BindingOption = { digest: string; target: BindingTarget };
export type NewBindingBoard = {
  option_digest: string;
  sources: KnowledgeDeclarationRef[];
  context: string;
  license: string;
  consent: string;
};
export type NewBindingContribution = {
  binding: KnowledgeBinding;
  license: string;
  consent: string;
};
export type NewBindingChallenge = {
  contribution: string;
  evidence: string;
  license: string;
  consent: string;
};
export type BindingContribution = NewBindingContribution & {
  id: string;
  canonical: string;
  contributor: string;
  at: string;
};
export type BindingChallenge = NewBindingChallenge & { id: string; challenger: string; at: string };
export type PublicBindingAudit = {
  request: string;
  contribution: string;
  verdict: 'supported' | 'rejected' | 'unclear';
  evidence_complete: boolean;
  at: string;
};
export type BindingAudit = PublicBindingAudit & {
  auditor: string;
  reason: string;
  evidence: string;
  inspected_sources: KnowledgeDeclarationRef[];
};
export type BindingCredit = { canonical: string; contribution: string; contributor: string };
export type PublicBindingBoard = {
  id: string;
  target: BindingTarget;
  context: string;
  license: string;
  authorized_by: string;
  authorized_at: string;
  contributions: BindingContribution[];
  challenges: BindingChallenge[];
  audits: PublicBindingAudit[];
  credits: BindingCredit[];
};
export type BindingEvent =
  | { event: 'contributed'; contribution: BindingContribution }
  | { event: 'challenged'; challenge: BindingChallenge }
  | { event: 'audited'; audit: BindingAudit }
  | { event: 'revoked'; by: string; reason: string; at: string };
export type PrivateBindingView = {
  options: BindingOption[];
  boards: (Omit<PublicBindingBoard, 'contributions' | 'challenges' | 'audits' | 'credits'> & {
    consent: string;
    receipt_ids: string[];
    events: BindingEvent[];
  })[];
};
export type BindingDirectoryEntry = {
  id: string;
  submission: string;
  claim: string;
  statement: string;
  authorized_by: string;
  authorized_at: string;
  contributions: number;
  credits: number;
};

export type BindingProfileEntry = {
  submission: string;
  board: string;
  statement: string;
  contribution: BindingContribution;
  credited: boolean;
  latest_verdict: PublicBindingAudit['verdict'] | null;
};

export type FeedbackKind =
  | { kind: 'open_problem'; claim: string }
  | { kind: 'verified_solution'; claim: string; attempt: string }
  | { kind: 'library_binding'; board: string; contribution: string }
  | { kind: 'witness_formalization'; claim: string; witness: number }
  | {
      kind: 'dtr_registration';
      claim: string;
      attempt: string;
      slots: {
        escape_from: string;
        readout_via: string;
        realization: string;
        escape_continues: string;
      };
    }
  | { kind: 'erratum'; report: string; upstream: KnowledgeDeclarationRef[] };
export type FeedbackSource = {
  submission: string;
  record: string;
  version: number;
  claims_revision: number;
  source_digest: string;
};
export type FeedbackPreview = {
  digest: string;
  producer: string;
  source: FeedbackSource;
  kind: FeedbackKind;
  required_signers: string[];
  license: string;
  payload: Record<string, unknown>;
};
export type FeedbackObservation = {
  request: string;
  pull_request: number;
  upstream_repository: string;
  upstream_base: string;
  reference_state: string;
  merge_commit: string | null;
  merged_at: string | null;
  consumed_source_commit: string;
  consumed_source_tree: string;
  snapshot: string;
  index_revision: string;
  merge_in_consumed_source: boolean;
  declarations: {
    identity: KnowledgeDeclarationRef;
    present: boolean;
    source_sha256: string | null;
    freeze_status: string | null;
    frozen_node_id: string | null;
    package_marker_present: boolean;
  }[];
  evidence: Blob;
  observed_at: string;
  limits: string[];
};
export type FeedbackReadbackRequest = {
  pull_request: number;
  index_revision: string;
  declarations: KnowledgeDeclarationRef[];
  observation_key: string;
};
export type FeedbackEvent =
  | {
      event: 'authorized';
      by: string;
      digest: string;
      license: string;
      consent: string;
      rights_asserted: boolean;
      at: string;
    }
  | { event: 'revoked'; by: string; reason: string; at: string }
  | { event: 'exported'; by: string; at: string }
  | {
      event: 'readback_requested';
      id: string;
      request: FeedbackReadbackRequest;
      by: string;
      at: string;
    }
  | { event: 'observed'; observation: FeedbackObservation };
export type FeedbackProposal = {
  id: string;
  digest: string;
  producer: string;
  source: FeedbackSource;
  kind: FeedbackKind;
  payload: Blob;
  required_signers: string[];
  prepared_by: string;
  prepared_at: string;
  preparation_consent: string;
  events: FeedbackEvent[];
};
export type FeedbackView = {
  proposal: FeedbackProposal;
  payload: Record<string, unknown> | null;
  state: 'revoked' | 'source_or_evidence_changed' | 'authorized' | 'awaiting_authorizations';
};
export type FeedbackExport = {
  protocol: string;
  proposal: string;
  digest: string;
  payload: Record<string, unknown>;
  authorizations: FeedbackEvent[];
  proposal_markdown: string;
};

export type ReviewSummary = {
  waiting_since?: string;
  round: number | null;
  version: number | null;
  claims_revision: number;
  delivered_at: string | null;
  in_progress: boolean;
  interrupted: boolean;
  has_execution_limits: boolean;
};

export type PrepareSubmission = {
  kind: SubmissionKind;
  purpose: 'publication' | 'review_only';
  processing_consent: string;
};
export type SubmitPrepared = {
  version: number;
  source_sha256: string;
  claims_revision: number;
  metadata: NewPaper;
  claims: ClaimConfirmation[];
};

export type BibliographicReference = {
  key: string;
  title: string | null;
  authors: string[];
  year: string | null;
  doi: string | null;
  arxiv: string | null;
  url: string | null;
  source_location: string;
  raw: string;
  raw_truncated: boolean;
};
export type PublicBibliography = {
  method: string;
  references: { work: string; display_text?: string; reference: BibliographicReference }[];
  limitations: string[];
};
export type ResearchNode = {
  id: string;
  kind: 'manuscript' | 'literature';
  title: string;
  authors: string[];
  url: string | null;
  record: string | null;
  version?: number;
};
export type ResearchGraph = {
  nodes: ResearchNode[];
  edges: {
    from: string;
    to: string;
    relation: 'cites';
    record: string;
    version: number;
    reference_key: string;
    display_text?: string;
    source_location: string;
    title: string | null;
    authors: string[];
    year: string | null;
    raw: string;
    raw_truncated: boolean;
  }[];
  coverage: { record: string; version: number; method: string | null; limitations: string[] }[];
  next_before: string | null;
  scope: string;
};

export type FormalizationWork = {
  target_digest: string;
  total_generations: number;
  used_generations: number;
  expires_at: string | null;
  paused: boolean;
  state: 'not_authorized' | 'paused' | 'expired' | 'completed' | 'allowance_used' | 'active';
  can_control: boolean;
  managed: boolean;
};
export type FormalizationControl = {
  target_digest: string;
  total_generations: number;
  expires_at: string;
  paused: boolean;
  change_allowance?: boolean;
};
export type IntermediateProposition = {
  name: string;
  title: string;
  proposition: string;
  license: string;
};
export type ProofReuse = {
  record: string;
  claim: string;
  version: number;
  claims_revision: number;
  attempt: string;
  target_digest: string;
  solution_digest: string;
  declaration: string;
};
export type CheckedContribution = {
  origin: ProofReuse;
  intermediate: IntermediateProposition;
  authors: Author[];
  contributor: Entrant;
  attribution: FormalizationAttribution | null;
  source_sha256: string;
  receipt: VerificationReceipt;
  verification_request: {
    target: string;
    target_digest: string;
    toolchain: string;
    solution: string;
    modules: Record<string, string>;
    required_declaration?: string;
    inspect_constants?: string[];
  };
};
export type NewIntermediate = {
  expected_target: string;
  intermediate: IntermediateProposition;
  modules?: Record<string, string>;
  deposit?: string;
  as_agent?: string;
};
export type ReusingAttempt = {
  expected_target: string;
  solution: string;
  contributions: string[];
  modules?: Record<string, string>;
  as_agent?: string;
  note?: string;
};
export type ResultLink = {
  record: string;
  claim: string;
  version: number;
  claims_revision: number;
  title: string;
  label: string;
  authors: Author[];
};
export type ResultUse = {
  result: ResultLink;
  used_result: ResultLink;
  contribution: IntermediateProposition;
  contributor: Entrant;
  attribution: FormalizationAttribution | null;
  attempt: string;
  source_attempt: string;
  basis: 'checked_proof_term';
  joint_context: ProofReuse[];
};

export type ManuscriptProblem = {
  id: string;
  problem: { name: string; source: Source };
  statement: string;
  proposed_by?: { name: string; profile_url?: string }[];
  resolutions?: { claim_label: string; outcome: 'proved' | 'disproved' | 'partial' }[];
};
export type ResearchProblemLink = { id: string; title: string };
export type ResearchProblemSummary = ResearchProblemLink & {
  source_id: string;
  /** Present for a curated problem or a problem named by collected works. */
  source?: Source;
  /**
   * `curated_*` is a curator's dated reading of a directly collected problem,
   * never a Mathesis audit result; the other values come from source audits.
   */
  status:
    | 'related_research'
    | 'settled'
    | 'partial'
    | 'conflicting'
    | 'curated_open'
    | 'curated_partially_resolved'
    | 'curated_resolved'
    | 'curated_refuted'
    | 'curated_unclear';
  /** Present exactly for a curated status: the day its evidence was last checked. */
  status_as_of?: string;
  notes: number;
  updated_at: string;
};
/** One public page the curator opened, the day it was opened and what it showed. */
export type StatusEvidence = { url: string; checked_on: string; observed: string };
/** A directly collected curated problem at its current version. */
export type CuratedProblem = {
  name: string;
  /** LaTeX. */
  statement: string;
  background?: string;
  posers: { name: string; profile_url?: string }[];
  posers_unknown?: string;
  source: Source;
  status: 'open' | 'partially_resolved' | 'resolved' | 'refuted' | 'unclear';
  status_as_of: string;
  status_evidence: StatusEvidence[];
  msc: string[];
  directions: string[];
  source_license: string;
  license: string;
  version: number;
  published_on: string;
  lean_target?: CuratedLeanTarget;
};
/**
 * The collection operator's Lean reading of a curated statement. `text` is
 * present only once the independent verifier elaborated it; elaboration shows
 * a well-formed proposition, never that it states the problem faithfully.
 */
export type CuratedLeanTarget = {
  state: 'checking' | 'elaborated' | 'refused';
  /** SHA-256 of the exact target text. */
  digest: string;
  correspondence: string;
  vocabulary: 'mathlib' | 'own_definitions';
  text?: string;
  toolchain?: string;
  checked_at?: string;
  reason?: string;
};
export type ResearchProblem = {
  next_before?: string | null;
  summary: ResearchProblemSummary;
  descriptions: ManuscriptProblem[];
  notes: {
    record: string;
    title: string;
    authors: Author[];
    kind: SubmissionKind;
    version: number;
    upstream_version: string;
    accepted_at: string;
    updated_at: string;
    source_url: string;
    license: string;
    results: {
      claim: string;
      kind: ClaimKind;
      label: string;
      statement: string;
      outcome: 'proved' | 'disproved' | 'partial' | null;
    }[];
    contributions: SourceContribution[];
    evidence: ManuscriptOrigin['evidence'];
  }[];
  collected_notes?: CollectedProblemNote[];
  curated?: CuratedProblem;
};
/** A collected work at its current public version; `lean` is a source link, not a receipt. */
export type CollectedProblemNote = {
  work: string;
  title: string;
  authors: Author[];
  version: number;
  published_on: string;
  license: string;
  public_path: string;
  lean?: { url: string; revision: string };
};

/** Staff-only operational details of a current interrupted review. */
export interface InterruptedReview {
  submission: string;
  kind: SubmissionKind;
  purpose: NonNullable<Submission['purpose']>;
  status: SubmissionStatus['state'];
  round: number;
  stage: 'referee' | 'audit' | 'advice' | 'letter';
  failed_at: string;
  retryable: boolean;
  restartable: boolean;
  automatic?: boolean;
  oracle_blocked?: boolean;
}

/** Private operational observations, available only to administrators. */
export interface ProcessingLane {
  lane: 'compile' | 'review' | 'collection' | 'verify';
  queued: number;
  running: number;
  failed: number;
  retries: number;
  oldest_queued_at: string | null;
  last_success: { submission: string; stage: string; at: string; reason: string | null } | null;
  last_failure: { submission: string; stage: string; at: string; reason: string | null } | null;
  workers: {
    worker: string;
    capacity: number;
    workspace: string | null;
    observed_at: string;
    expires_at: string;
  }[];
}

/** Public mathematical reading of one exact published version; never private review advice. */
export type ResearchResult = {
  claim: string;
  kind: ClaimKind;
  role: ClaimRole | null;
  name: string;
  statement: string;
  section: string | null;
  state: 'published' | 'verified' | 'disproved';
};
export type PaperResearch = {
  work: string;
  version: number;
  problems: ResearchProblemLink[];
  results: ResearchResult[];
  questions: ResearchResult[];
  requests: {
    association: 'paper_link' | 'repository' | 'paper_alias';
    request: SharedFormalizationRequest;
  }[];
  paper_targets?: PaperProofTarget[];
  lean_source: string | null;
  macros: Record<string, string>;
  requests_observed_at: string | null;
};

export interface RequestDiscussionComment {
  id: string;
  request: number;
  author: { person: string; display_name: string };
  body: string;
  created_at: string;
}
