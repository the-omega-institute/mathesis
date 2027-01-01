import { t } from '../i18n/locale';
import { useEffect, useState } from 'react';
import type { RefereeFile, Submission } from '../api/types';
import { authorStanding, awaitingDecision, decisionWaitingMessage } from '../lib/authorStanding';
import { publicationReason } from '../lib/authorReport';
import { sourceHref } from '../lib/links';
import { Markdown } from './Markdown';
export { publicationReason } from '../lib/authorReport';

export function PaperStanding({
  submission,
  file,
  onRevise,
  showExecutionDetails = false,
}: {
  submission: Submission;
  file?: RefereeFile;
  onRevise?: () => void;
  showExecutionDetails?: boolean;
}) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!showExecutionDetails) return;
    const timer = window.setInterval(() => setNow(Date.now()), 60_000);
    return () => window.clearInterval(timer);
  }, [showExecutionDetails]);
  const standing = authorStanding(submission, file, now);
  const status = submission.status;
  const compileFailure = status.state === 'draft' && !!submission.versions.at(-1)?.compile_error;
  const mayRevise =
    compileFailure || ['accepted', 'not_accepted', 'review_complete'].includes(status.state);
  const tone =
    status.state === 'accepted'
      ? 'good'
      : status.state === 'not_accepted'
        ? 'bad'
        : status.state === 'withdrawn'
          ? 'muted'
          : 'accent';
  const authorMessage =
    status.state === 'draft'
      ? compileFailure
        ? 'The PDF could not be prepared. Upload corrected files to continue.'
        : !submission.versions.at(-1)?.pdf
          ? 'Your manuscript PDF is being prepared.'
          : 'Check the manuscript PDF, then submit for review.'
      : status.state === 'withdrawn'
        ? 'This submission has been withdrawn.'
        : awaitingDecision(submission, standing.delivered)
          ? decisionWaitingMessage(submission)
          : standing.headline.startsWith('Your response')
            ? 'Your response is saved. A follow-up review will address it.'
            : standing.waitingForService || standing.headline === 'Review interrupted'
              ? standing.doing
              : standing.headline === 'Review could not finish'
                ? 'Your manuscript is saved. The review needs attention before it can continue.'
                : standing.delivered
                  ? status.state === 'in_review'
                    ? 'Your manuscript is under review. The final report will appear here when it is ready.'
                    : 'Your review report is ready below.'
                  : status.state === 'in_review'
                    ? 'Your manuscript is under review. The final report will appear here when the review is complete.'
                    : !standing.round
                      ? 'Review details are currently unavailable. Your manuscript is saved.'
                      : 'Your final review report is being prepared.';
  return (
    <section className={`standing standing-${tone}`} aria-label={t('Paper standing')}>
      <div className="standing-head">
        <h2 className="standing-title">{t(standing.headline)}</h2>
        {status.state === 'accepted' ? (
          <span className="standing-record">{status.record}</span>
        ) : null}
      </div>
      {submission.decision?.decision === 'accept' ? (
        <p>
          {submission.decision.basis === 'escape_witness'
            ? t('The review found new mathematical content in a main result.')
            : submission.decision.basis === 'open_problem_settlement'
              ? t('The review found that a main result settles a named open problem.')
              : t(
                  'The review found a well-posed open conjecture whose resolution would carry new mathematical content.',
                )}
        </p>
      ) : null}
      {status.state === 'not_accepted' && submission.decision?.decision === 'not_accepted' ? (
        <ul className="standing-reasons">
          {submission.decision.reasons.map((reason, i) => (
            <li key={i}>
              {reason.reason === 'known_result' &&
              reason.prior.kind === 'named_work' &&
              sourceHref(reason.prior) ? (
                <Markdown text={publicationReason(reason, submission, 'markdown')} texDelimiters />
              ) : (
                publicationReason(reason, submission)
              )}
            </li>
          ))}
        </ul>
      ) : null}
      <p role="status">{t(showExecutionDetails ? standing.doing : authorMessage)}</p>
      {showExecutionDetails ? (
        <>
          <p className="standing-next">{t(standing.nextAction)}</p>
          <p className="small">{t(standing.timing)}</p>
        </>
      ) : null}
      {mayRevise && onRevise ? (
        <div className="standing-next">
          <button
            type="button"
            className="button button-small"
            aria-controls="standing-revision-form"
            onClick={onRevise}
          >
            {compileFailure ? t('Upload a corrected version') : t('Upload a revised version')}
          </button>
        </div>
      ) : null}
    </section>
  );
}
