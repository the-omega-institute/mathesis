import { t } from '../i18n/locale';
import { PaperExplanation } from '../components/PaperExplanation';
import { SubmitPage } from './Submit';
import { FeedbackWorkspace } from '../components/FeedbackWorkspace';
import { BindingWorkspace } from '../components/BindingWorkspace';
import { InlineLatex } from '../components/Markdown';
import { EvidenceInventory } from '../components/EvidenceFiles';
import { MyCma, CmaHistory } from '../components/MyCma';
import { useCallback, useEffect, useState } from 'react';
import { pdfHref, sourceFileHref } from '../api/client';
import { useApi } from '../api/context';
import { usePolicy } from '../api/policy';
import { useAsync } from '../api/useAsync';
import { useReferee } from '../api/useReferee';
import { authorStanding } from '../lib/authorStanding';
import type { Decision, PolicyDocument, RejectReason, Submission } from '../api/types';
import { hasRole, useSession } from '../auth/session';
import { AnalysisView, ConjectureList } from '../components/Analysis';
import { AuthorLine } from '../components/AuthorLine';
import { BasisBadge, SubmissionStatusBadge } from '../components/badges';
import { StatementList } from '../components/claims';
import { LatexText, MacrosProvider } from '../components/Markdown';
import { StageTimeline } from '../components/StageTimeline';
import { StatementSummary } from '../components/StatementSummary';
import { PaperStanding } from '../components/PaperStanding';
import { ResearchWorkspace } from '../components/ResearchWorkspace';
import { RefereeWorkspace } from '../components/referee';
import { Async, Badge, DateText, ExternalLink, Fold, Loading } from '../components/ui';
import {
  ContributorsToggle,
  PaperRepositoryAccess,
  FormalizationForAuthor,
  NewVersionForm,
  VisibilityChoice,
  LeanStatementCard,
  WithdrawPanel,
} from '../components/workspace/AuthorPanels';
import { ConfirmStatements } from '../components/workspace/ConfirmStatements';
import { EditorTools } from '../components/workspace/EditorTools';
import {
  AI_USE_LABELS,
  decisionHeadline,
  formatBytes,
  rejectReasonText,
  SUBMISSION_KIND_LABELS,
} from '../lib/labels';
import { sourceHref } from '../lib/links';
import { currentMacros } from '../lib/macros';
import { stageName } from '../lib/stages';
import { Link } from '../routing/router';

export function SubmissionDetailPage({
  id,
  staffView = false,
}: {
  id: string;
  staffView?: boolean;
}) {
  const api = useApi();
  const { session, person } = useSession();
  const load = useCallback((signal: AbortSignal) => api.getSubmission(id, { signal }), [api, id]);
  const submission = useAsync(session.status === 'loading' ? null : load);
  return (
    <div className="page">
      {session.status === 'loading' ? <Loading /> : null}
      <Async state={submission.state} onRetry={submission.reload}>
        {(s) =>
          s.intake &&
          !s.intake.confirmed_request &&
          s.status.state === 'draft' &&
          s.submitter === person?.id &&
          !staffView ? (
            <SubmitPage initialSubmission={s} onSubmitted={submission.replace} />
          ) : (
            <Workspace submission={s} onChange={submission.replace} staffView={staffView} />
          )
        }
      </Async>
    </div>
  );
}

function isAuthorOf(s: Submission, personId: string | undefined): boolean {
  if (personId === undefined) return false;
  return s.submitter === personId || s.authors.some((a) => a.person === personId);
}

export function Workspace({
  submission: s,
  onChange,
  staffView = false,
}: {
  staffView?: boolean;
  submission: Submission;
  onChange: (s: Submission) => void;
}) {
  const api = useApi();
  const policy = usePolicy();
  const { person } = useSession();
  const isAuthor = isAuthorOf(s, person?.id);
  const isEditor = staffView && hasRole(person, 'editor', 'admin');
  const isStaff = staffView && hasRole(person, 'editor', 'reviewer', 'admin');
  const canInspect = hasRole(person, 'editor', 'reviewer', 'admin');
  const state = s.status.state;
  const reviewed = state !== 'draft' && s.claims.length > 0;
  const referee = useReferee(s, isStaff, canInspect || isAuthor);
  const reviewRevision = referee.value?.revision;
  const pendingDetail = s.decision?.decision === 'pending' ? s.decision.detail : undefined;
  useEffect(() => {
    if (reviewRevision === undefined) return;
    const controller = new AbortController();
    void api
      .getSubmission(s.id, { signal: controller.signal })
      .then((current) => {
        // A settled failure or a fresh round changes the projected pending
        // detail without rewriting the submission.
        const detailChanged =
          current.revision === s.revision &&
          current.decision?.decision === 'pending' &&
          current.decision.detail !== pendingDetail;
        if (!controller.signal.aborted && (current.revision > s.revision || detailChanged))
          onChange(current);
      })
      .catch(() => {
        /* The existing paper and referee fetches handle visible errors. */
      });
    return () => controller.abort();
  }, [api, s.id, s.revision, pendingDetail, reviewRevision, onChange]);
  useEffect(() => {
    if (s.status.state !== 'accepted' || !isAuthor) return;
    const controller = new AbortController();
    const refresh = () => {
      void api
        .getSubmission(s.id, { signal: controller.signal })
        .then((updated) => {
          if (!controller.signal.aborted && updated.revision > s.revision) onChange(updated);
        })
        .catch(() => {
          /* The existing view remains available during a temporary failure. */
        });
    };
    const timer = window.setInterval(refresh, 30_000);
    window.addEventListener('focus', refresh);
    return () => {
      controller.abort();
      window.clearInterval(timer);
      window.removeEventListener('focus', refresh);
    };
  }, [api, s.id, s.kind, s.status.state, s.revision, isAuthor, onChange]);
  const [revising, setRevising] = useState(false);
  const showRevisionForm =
    revising &&
    ((state === 'draft' && !!s.versions.at(-1)?.compile_error) ||
      state === 'accepted' ||
      state === 'not_accepted' ||
      state === 'review_complete') &&
    isAuthor;
  useEffect(() => {
    if (showRevisionForm) document.getElementById('version-file')?.focus();
  }, [showRevisionForm]);

  // The preview also follows changes in the referee's pending explanation.
  const revision = s.revision;
  const loadDecision = useCallback(
    (signal: AbortSignal) => {
      void revision;
      void pendingDetail;
      return api.previewDecision(s.id, { signal });
    },
    [api, s.id, revision, pendingDetail],
  );
  const decision = useAsync(
    !isStaff || state === 'withdrawn' || s.purpose === 'review_only' ? null : loadDecision,
  );
  const loadAnalysis = useCallback(
    (signal: AbortSignal) => {
      void revision;
      return api.getAnalysis(s.id, { signal });
    },
    [api, s.id, revision],
  );
  const analysis = useAsync(reviewed && isStaff ? loadAnalysis : null);
  const preview = decision.value ?? s.decision ?? null;
  const current = s.versions[s.versions.length - 1];
  const standing = authorStanding(s, referee.value);
  const currentReview = standing.round;
  const awaitingReview = state === 'in_review' && !isStaff;
  const acceptedPublic =
    state === 'accepted' && s.purpose !== 'review_only' && s.analysis_visibility === 'public';

  return (
    <MacrosProvider macros={currentMacros(s.versions)}>
      <article className={`workspace${!isStaff ? ' workspace-author' : ''}`}>
        <header className="record-head">
          <h1>
            <InlineLatex source={s.title || 'Untitled paper'} />
          </h1>
          <AuthorLine authors={s.authors} />
          {canInspect ? (
            <p className="small">
              <Link to={{ kind: 'submission', id: s.id, ...(!staffView ? { staff: true } : {}) }}>
                {staffView ? t('Author view') : t('Execution records')}
              </Link>
            </p>
          ) : null}
          <p className="entry-meta">
            <span>{t(SUBMISSION_KIND_LABELS[s.kind])}</span>
            <SubmissionStatusBadge status={s.status} label={standing.headline} />
            <span>
              {t('Version ')}
              {current?.number ?? 1} · <DateText iso={s.created_at} />
            </span>
            {s.doi ? <DoiLink doi={s.doi} /> : null}
          </p>
          <div className="button-row">
            {current?.pdf ? (
              <a
                className="button"
                href={pdfHref(s.id, current.number)}
                target="_blank"
                rel="noopener noreferrer"
              >
                {t('View PDF')}
              </a>
            ) : null}
            {current ? (
              <a className="button button-quiet" href={sourceFileHref(s.id, current.number)}>
                {t('Download source')}
              </a>
            ) : null}
            {s.status.state === 'accepted' ? (
              <Link className="button button-quiet" to={{ kind: 'paper', record: s.status.record }}>
                {t('Public page ')}
                {s.status.record}
              </Link>
            ) : null}
          </div>
        </header>

        <PaperExplanation
          text={
            s.status.state === 'accepted' &&
            current?.plain_language?.claims_revision === s.claims_revision &&
            current.plain_language.source_sha256 === current.archive.sha256 &&
            current.plain_language.version === current.number
              ? current.plain_language.text
              : undefined
          }
        />
        {!isStaff && s.abstract_text ? (
          <section aria-labelledby="manuscript-abstract-h">
            <h2 id="manuscript-abstract-h">{t('Abstract')}</h2>
            <LatexText source={s.abstract_text} className="abstract" />
          </section>
        ) : null}

        {isAuthor || canInspect ? (
          <PaperStanding
            submission={s}
            file={referee.value}
            showExecutionDetails={isStaff}
            onRevise={isAuthor && !showRevisionForm ? () => setRevising(true) : undefined}
          />
        ) : null}
        {showRevisionForm ? (
          <div id="standing-revision-form">
            <NewVersionForm
              submission={s}
              onChange={(updated) => {
                setRevising(false);
                onChange(updated);
              }}
            />
          </div>
        ) : null}

        {!awaitingReview && (state !== 'draft' || isStaff) && (canInspect || isAuthor) ? (
          <RefereeWorkspace
            key={`${s.id}-${isStaff}`}
            submission={s}
            isStaff={isStaff}
            isEditor={isEditor}
            resource={referee}
            onChange={onChange}
            presentation="primary"
          />
        ) : null}
        {!awaitingReview &&
        reviewed &&
        standing.delivered &&
        !isStaff &&
        (isAuthor || canInspect) ? (
          <details className="history">
            <summary>{t('Results in this manuscript')}</summary>
            <StatementSummary submission={s} round={currentReview} />
          </details>
        ) : null}
        {state === 'accepted' && isAuthor ? (
          <section className="post-acceptance" id="formalization" aria-labelledby="accepted-h">
            <h2 id="accepted-h">{t('After acceptance')}</h2>
            <p>
              {t('Record ')}
              <code>{s.status.state === 'accepted' ? s.status.record : ''}</code>
              {s.decision?.decision === 'accept' ? (
                <>
                  {' '}
                  · <BasisBadge basis={s.decision.basis} />
                </>
              ) : null}
            </p>
            <VisibilityChoice submission={s} onChange={onChange} />
            <PaperRepositoryAccess
              key={s.repository_access?.generation ?? 0}
              submission={s}
              onChange={onChange}
            />
            {s.kind === 'conjecture' || s.lean_statements.length > 0 ? (
              <LeanStatementCard submission={s} onChange={onChange} />
            ) : null}
            {s.kind !== 'conjecture' ? (
              <>
                <h3>{t('Formalization in Lean')}</h3>
                <FormalizationForAuthor submission={s} round={currentReview} onChange={onChange} />
              </>
            ) : null}
          </section>
        ) : null}
        {state === 'draft' ? <DraftNotice submission={s} /> : null}
        {state === 'draft' && isAuthor ? (
          <section aria-labelledby="confirm-h">
            <h2 id="confirm-h">{t('Check your manuscript')}</h2>
            <p className="lede">
              {t(
                'Open the PDF to check your manuscript. You can inspect the identified results below before starting the review.',
              )}
            </p>
            <ConfirmStatements
              key={`${s.id}-${s.versions.length}`}
              submission={s}
              onChange={onChange}
            />
          </section>
        ) : null}

        {awaitingReview && isAuthor ? (
          <details className="history">
            <summary>{t('Withdraw submission')}</summary>
            <WithdrawPanel submission={s} onChange={onChange} />
          </details>
        ) : null}

        {!awaitingReview ? (
          <details className="history author-details">
            <summary>
              {isStaff ? t('Details: evidence, history and settings') : t('Manuscript details')}
            </summary>
            {!isStaff && state !== 'draft' && isAuthor ? (
              <RefereeWorkspace
                submission={s}
                isStaff={false}
                isEditor={false}
                resource={referee}
                onChange={onChange}
                presentation="details"
              />
            ) : null}
            {isStaff ? (
              <>
                {acceptedPublic && s.open_to_contributors ? (
                  <BindingWorkspace submission={s} />
                ) : null}
                {acceptedPublic ? <FeedbackWorkspace submission={s} /> : null}
                {standing.delivered ? <ResearchWorkspace submission={s} /> : null}
              </>
            ) : null}
            <div className="folds">
              {reviewed && isStaff ? (
                <Fold id="statements-h" title={t('Statements')} hint={s.claims.length} open>
                  <StatementList claims={s.claims} scope="ws" />
                </Fold>
              ) : null}

              {reviewed && isStaff ? (
                <Fold id="analysis-h" title={t('Analysis')} open>
                  <Async state={analysis.state} onRetry={analysis.reload}>
                    {(a) => <AnalysisView analysis={a} claims={s.claims} scope="ws" />}
                  </Async>
                  {state === 'accepted' ? (
                    <>
                      <h3>{t('Conjecture follow-ups')}</h3>
                      <ConjectureList conjectures={s.conjectures} claims={s.claims} scope="ws" />
                    </>
                  ) : null}
                </Fold>
              ) : null}

              {isStaff && s.purpose !== 'review_only' ? (
                <Fold id="stages-h" title={t('Publication decision')} open>
                  {state === 'in_review' && isStaff && preview ? (
                    <DecisionView decision={preview} policy={policy} />
                  ) : null}
                  <StageTimeline submission={s} policy={policy} decision={preview} />
                </Fold>
              ) : null}

              {current && isStaff ? (
                <EvidenceInventory
                  files={current.evidence}
                  submission={s.id}
                  version={current.number}
                  technicalDetails
                />
              ) : null}
              <Fold id="abstract-h" title={isStaff ? t('Abstract') : t('Author disclosure')} open>
                {isStaff && s.abstract_text ? (
                  <LatexText source={s.abstract_text} className="abstract" />
                ) : null}
                <p className="small">
                  <strong>{t('AI disclosure:')}</strong> {t(AI_USE_LABELS[s.ai_disclosure.level])} —{' '}
                  {s.ai_disclosure.statement}
                </p>
              </Fold>

              <VersionsSection submission={s} technicalDetails={isStaff} />
              {isStaff ? (
                <Fold id="compute-h" title={t('Advanced: compute settings and history')}>
                  {s.submitter === person?.id ? <MyCma /> : null}
                  <CmaHistory
                    attempts={referee.value?.cma_attempts ?? []}
                    currentRound={currentReview?.number}
                  />
                </Fold>
              ) : null}

              {isAuthor ? (
                <Fold id="settings-h" title={t('Settings')}>
                  {s.purpose !== 'review_only' &&
                  state !== 'withdrawn' &&
                  state !== 'not_accepted' ? (
                    <ContributorsToggle submission={s} onChange={onChange} />
                  ) : null}
                  {state === 'draft' && !showRevisionForm ? (
                    <NewVersionForm submission={s} onChange={onChange} />
                  ) : null}
                  {state === 'draft' || state === 'in_review' ? (
                    <WithdrawPanel submission={s} onChange={onChange} />
                  ) : null}
                </Fold>
              ) : null}

              {isEditor ? (
                <EditorTools
                  submission={s}
                  decision={preview}
                  person={person}
                  onChange={onChange}
                />
              ) : null}
            </div>
          </details>
        ) : null}
      </article>
    </MacrosProvider>
  );
}

function DoiLink({ doi }: { doi: string }) {
  const href = sourceHref({ kind: 'doi', locator: doi });
  return href ? (
    <ExternalLink href={href}>
      {t('doi:')}
      {doi}
    </ExternalLink>
  ) : (
    <span>
      {t('doi:')}
      {doi}
    </span>
  );
}

function DraftNotice({ submission }: { submission: Submission }) {
  const current = submission.versions[submission.versions.length - 1];
  if (!current) return null;
  const warnings = current.parse_warnings;
  if (!current.compile_error && warnings.length === 0 && current.pdf) return null;
  return (
    <section aria-label={t('Reading the source')} className="notices">
      {current.compile_error ? (
        <div className="notice notice-error" role="alert">
          <p>
            <strong>{t('The PDF did not compile.')}</strong>
          </p>
          <details>
            <summary>{t('Compilation details')}</summary>
            <pre className="compile-log">{current.compile_error}</pre>
          </details>
        </div>
      ) : current.pdf ? null : (
        <p className="notice notice-info">{t('The PDF is being compiled.')}</p>
      )}
      {warnings.length > 0 ? (
        <div className="notice notice-info">
          <p>
            <strong>
              {t('Reading the source raised ')}
              {warnings.length} {t(' warning')}
              {warnings.length === 1 ? '' : 's'}:
            </strong>
          </p>
          <ul>
            {warnings.map((w, i) => (
              <li key={i}>{w}</li>
            ))}
          </ul>
        </div>
      ) : null}
    </section>
  );
}

function DecisionView({ decision, policy }: { decision: Decision; policy: PolicyDocument | null }) {
  const headline = decisionHeadline(decision, (stage) => stageName(stage, policy));
  const tone =
    decision.decision === 'accept'
      ? 'decision-accept'
      : decision.decision === 'not_accepted'
        ? 'decision-reject'
        : 'decision-pending';
  return (
    <div className={`decision ${tone}`}>
      <p className="decision-head">
        <strong>{headline}</strong>
      </p>
      {decision.decision === 'pending' ? <p className="small">{decision.detail}</p> : null}
      {decision.decision === 'accept' ? (
        <p className="small">
          <BasisBadge basis={decision.basis} />
        </p>
      ) : null}
      {decision.decision === 'not_accepted' ? <ReasonList reasons={decision.reasons} /> : null}
    </div>
  );
}

export function ReasonList({ reasons }: { reasons: readonly RejectReason[] }) {
  return (
    <ul className="reason-list">
      {reasons.map((r, i) => (
        <li key={i}>{rejectReasonText(r)}</li>
      ))}
    </ul>
  );
}

function VersionsSection({
  submission,
  technicalDetails = false,
}: {
  submission: Submission;
  technicalDetails?: boolean;
}) {
  return (
    <Fold id="versions-h" title={t('Versions')} hint={submission.versions.length} open>
      <ul className="version-list">
        {[...submission.versions].reverse().map((v) => (
          <li key={v.number}>
            <strong>
              {t('Version ')}
              {v.number}
            </strong>{' '}
            · <DateText iso={v.uploaded_at} withTime /> · <span>{v.filename}</span> (
            {formatBytes(v.archive.bytes)})
            {technicalDetails ? (
              <>
                {' '}
                {t('· main file ')}
                <code>{v.main_file}</code>
              </>
            ) : null}
            {v.pdf ? (
              <>
                {' '}
                · <a href={pdfHref(submission.id, v.number)}>{t('PDF')}</a>
              </>
            ) : v.compile_error ? (
              <>
                {' '}
                <Badge tone="bad">{t('PDF failed')}</Badge>
              </>
            ) : null}{' '}
            · <a href={sourceFileHref(submission.id, v.number)}>{t('source')}</a>
            <EvidenceInventory
              files={v.evidence}
              submission={submission.id}
              version={v.number}
              technicalDetails={technicalDetails}
            />
            {v.note ? <span className="muted"> — {v.note}</span> : null}
          </li>
        ))}
      </ul>
    </Fold>
  );
}
