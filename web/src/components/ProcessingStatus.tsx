import { useCallback } from 'react';
import { useApi } from '../api/context';
import type { InterruptedReview } from '../api/types';
import { useAsync } from '../api/useAsync';
import { Async, DateText } from './ui';
import { t } from '../i18n/locale';
import { SUBMISSION_KIND_LABELS, SUBMISSION_STATE_LABELS } from '../lib/labels';
import { Link } from '../routing/router';

const STAGE_LABELS = { referee: 'Referee', audit: 'Audit', advice: 'Advice', letter: 'Letter' };

function recoveryLabel(row: InterruptedReview) {
  if (row.oracle_blocked) return t('Manual restart (Oracle blocked)');
  if (row.automatic) return t('Automatic retry');
  return t(row.restartable ? 'Manual restart' : 'No automatic retry');
}

export function InterruptedReviews() {
  const api = useApi();
  const load = useCallback((signal: AbortSignal) => api.interruptedReviews({ signal }), [api]);
  const reviews = useAsync(load);
  return (
    <section className="section" aria-labelledby="interrupted-reviews">
      <h2 id="interrupted-reviews">{t('Interrupted reviews')}</h2>
      <Async state={reviews.state} onRetry={reviews.reload}>
        {(rows) =>
          rows.length ? (
            <div className="table-wrap">
              <table className="data-table">
                <thead>
                  <tr>
                    <th>{t('Submission')}</th>
                    <th>{t('Status')}</th>
                    <th>{t('Round')}</th>
                    <th>{t('Failed stage')}</th>
                    <th>{t('Failed at')}</th>
                    <th>{t('Recovery')}</th>
                    <th>{t('Step retryable')}</th>
                    <th>{t('Review restartable')}</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((row) => (
                    <tr key={row.submission}>
                      <th scope="row">
                        <Link to={{ kind: 'submission', id: row.submission, staff: true }}>
                          {row.submission}
                        </Link>
                        <p className="small">
                          {t(SUBMISSION_KIND_LABELS[row.kind])} ·{' '}
                          {t(row.purpose === 'review_only' ? 'Private review' : 'Publication')}
                        </p>
                      </th>
                      <td>
                        {t(
                          row.status === 'review_complete'
                            ? 'Review complete'
                            : SUBMISSION_STATE_LABELS[row.status],
                        )}
                      </td>
                      <td>{row.round}</td>
                      <td>{t(STAGE_LABELS[row.stage])}</td>
                      <td>
                        <DateText iso={row.failed_at} withTime />
                      </td>
                      <td>{recoveryLabel(row)}</td>
                      <td>{t(row.retryable ? 'Yes' : 'No')}</td>
                      <td>{t(row.restartable ? 'Yes' : 'No')}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <p className="muted">{t('No interrupted reviews.')}</p>
          )
        }
      </Async>
      <button type="button" className="button button-quiet button-small" onClick={reviews.reload}>
        {t('Refresh interrupted reviews')}
      </button>
    </section>
  );
}

/** Mounted only in the administrator queue, never the author interface. */
export function ProcessingStatus() {
  const api = useApi();
  const load = useCallback((signal: AbortSignal) => api.processingStatus({ signal }), [api]);
  const status = useAsync(load);
  return (
    <details className="section">
      <summary>{t('Processing queues')}</summary>
      <p>
        {t(
          'Internal paper production and external submissions have separate capacity. Waiting for a service does not change a paper’s decision.',
        )}
      </p>
      <button type="button" className="button button-quiet button-small" onClick={status.reload}>
        {t('Refresh')}
      </button>
      <Async state={status.state} onRetry={status.reload}>
        {(lanes) => (
          <div className="table-wrap">
            <table className="data-table">
              <thead>
                <tr>
                  <th>{t('Queue')}</th>
                  <th>{t('Capacity')}</th>
                  <th>{t('Running')}</th>
                  <th>{t('Waiting')}</th>
                  <th>{t('Failed')}</th>
                  <th>{t('Recent work')}</th>
                </tr>
              </thead>
              <tbody>
                {lanes
                  .filter((lane) => lane.lane === 'review' || lane.lane === 'collection')
                  .map((lane) => (
                    <tr key={lane.lane}>
                      <th>
                        {t(
                          lane.lane === 'collection'
                            ? 'Internal paper production'
                            : 'External submissions',
                        )}
                      </th>
                      <td>{lane.workers.reduce((n, worker) => n + worker.capacity, 0)}</td>
                      <td>{lane.running}</td>
                      <td>
                        {lane.queued}
                        {lane.oldest_queued_at ? (
                          <p className="small">
                            {t('Oldest waiting:')} <DateText iso={lane.oldest_queued_at} />
                          </p>
                        ) : null}
                      </td>
                      <td>
                        {lane.failed}
                        <p className="small">
                          {t('Retries:')} {lane.retries}
                        </p>
                      </td>
                      <td>
                        {lane.last_success ? (
                          <p>
                            {t('Last completed:')} {lane.last_success.submission} ·{' '}
                            {lane.last_success.stage} · <DateText iso={lane.last_success.at} />
                          </p>
                        ) : (
                          <p>{t('No completed work recorded yet.')}</p>
                        )}
                        {lane.last_failure ? (
                          <p>
                            {t('Needs attention:')} {lane.last_failure.submission} ·{' '}
                            {lane.last_failure.stage}: {lane.last_failure.reason}
                          </p>
                        ) : null}
                      </td>
                    </tr>
                  ))}
              </tbody>
            </table>
          </div>
        )}
      </Async>
    </details>
  );
}
