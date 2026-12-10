import { useCallback } from 'react';
import { useApi } from '../api/context';
import { useAsync } from '../api/useAsync';
import type { ExternalProgress } from '../api/exploration';
import { t, useLocale } from '../i18n/locale';
import { Link } from '../routing/router';
import { InlineLatex } from './Markdown';
import { DateText, ExternalLink } from './ui';

const STATUS: Record<string, string> = {
  unproved: 'Receiver public report: unproved',
  proved: 'Receiver public report: proved',
  disproved: 'Receiver public report: disproved',
};
const VERDICT: Record<string, string> = { proved: 'Proved', disproved: 'Disproved' };

/** Interface copy for the two receiver verdicts; any other value is shown as reported. */
function verdict(reported: string): string {
  const label = VERDICT[reported];
  return label ? t(label) : reported;
}

/** The producer reports its last read in Unix seconds. */
function checkedAt(seconds: number): string | null {
  const date = new Date(seconds * 1000);
  return Number.isNaN(date.getTime()) ? null : date.toISOString();
}

/**
 * Matched original deliveries as the receiver reports them. Every value is read from
 * the saved public report; nothing here is a Mathesis proof admission or credit.
 * `showTarget` names each delivered target and links to its preparation.
 */
export function Lean4HumanProgressReport({
  rows,
  showTarget = false,
}: {
  rows: ExternalProgress[];
  showTarget?: boolean;
}) {
  const locale = useLocale();
  if (!rows.length) return null;
  return (
    <section className="lean4human-progress" aria-labelledby="lean4human-progress-h">
      <h2 id="lean4human-progress-h">{t('Lean4Human progress')}</h2>
      <p className="small muted">
        {t(
          'Status and proofs below are public reports from Lean4Human. No archived kernel receipt, Mathesis proof admission or Mathesis credit is supplied by this report.',
        )}
      </p>
      {rows.map((row) => {
        const { origin, receiver, reported_status: status } = row.observation;
        const title = origin.target?.reading?.[locale === 'zh' ? 'zh' : 'en']?.title;
        const proofs = row.proof_reports?.map((report) => report.proof) ?? row.observation.proofs;
        const checked = checkedAt(row.last_checked_at);
        const statusKey = STATUS[status];
        return (
          <article key={row.observation_sha256}>
            {showTarget && origin.identity ? (
              <h3>
                <Link to={{ kind: 'formalizations', view: 'list', prepared: origin.identity }}>
                  {title ? <InlineLatex source={title} /> : (origin.target?.id ?? origin.identity)}
                </Link>
              </h3>
            ) : null}
            <p>
              {receiver.problem_id ? `${t('Lean4Human problem')} ${receiver.problem_id} · ` : null}
              <ExternalLink href={receiver.repository_url}>
                {t('Original Lean4Human repository')}
              </ExternalLink>
            </p>
            <p>
              {t('Version {version}', { version: origin.version })}
              {' · '}
              {statusKey ? t(statusKey) : t('Receiver public report: {status}', { status })}
            </p>
            {proofs.length ? (
              <ul>
                {proofs.map((proof) => (
                  <li key={proof.proofSha}>
                    <ExternalLink href={proof.proofUrl}>
                      {verdict(proof.verdict)}
                      {' · '}
                      {t('commit {sha}', { sha: proof.proofSha.slice(0, 7) })}
                    </ExternalLink>
                    {' · '}
                    {proof.author
                      ? `${proof.author.login} (GitHub ${proof.author.githubId})`
                      : t('Attribution unavailable')}
                    {proof.pullRequestUrl ? (
                      <>
                        {' · '}
                        <ExternalLink href={proof.pullRequestUrl}>
                          {proof.pullRequestNumber
                            ? t('Pull request #{number}', { number: proof.pullRequestNumber })
                            : t('Pull request')}
                        </ExternalLink>
                      </>
                    ) : null}
                    {proof.runUrl ? (
                      <>
                        {' · '}
                        <ExternalLink href={proof.runUrl}>{t('Reported run')}</ExternalLink>
                      </>
                    ) : null}
                  </li>
                ))}
              </ul>
            ) : null}
            <p className="small muted">
              {checked ? (
                <>
                  {t('Last checked')} <DateText iso={checked} withTime />
                </>
              ) : null}
              {row.last_read_state === 'complete'
                ? null
                : `${checked ? ' · ' : ''}${t('The latest read was unavailable or mismatched; the status shown is the last complete report.')}`}
            </p>
          </article>
        );
      })}
    </section>
  );
}

/**
 * Lean4Human progress of one publicly readable prepared source work. `identity`
 * narrows it to one prepared target. Nothing is shown without a matched delivery,
 * or when the source has no public progress read.
 */
export function SourceLean4HumanProgress({ work, identity }: { work: string; identity?: string }) {
  const api = useApi();
  const result = useAsync(
    useCallback((signal: AbortSignal) => api.preparedSourceProgress(work, { signal }), [api, work]),
  );
  const rows = (result.value ?? []).filter(
    (row) => !identity || row.observation.origin.identity === identity,
  );
  return <Lean4HumanProgressReport rows={rows} showTarget={!identity} />;
}
