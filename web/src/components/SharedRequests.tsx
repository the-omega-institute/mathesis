import { useCallback, useState } from 'react';
import { useApi } from '../api/context';
import type { SharedFormalizationRequest, SharedRequestBoard } from '../api/types';
import { useAsync } from '../api/useAsync';
import { Async, DateText, ExternalLink } from './ui';
import { InlineLatex, Markdown } from './Markdown';
import { t } from '../i18n/locale';
import { Link, useRouter } from '../routing/router';

function submittedProof(row: SharedFormalizationRequest): boolean {
  return (
    ['open', 'claimed'].includes(row.state) &&
    !row.contribution_target &&
    !!row.lean_source?.startsWith('https://github.com/mathesis-papers/contribute/blob/')
  );
}

export function SharedRequests({ initialQuery = '' }: { initialQuery?: string }) {
  const api = useApi();
  const { route } = useRouter();
  const selected = route.kind === 'formalizations' ? route.request : undefined;
  const data = useAsync(
    useCallback((signal: AbortSignal) => api.sharedFormalizationRequests({ signal }), [api]),
  );
  const [query, setQuery] = useState(initialQuery);
  const [status, setStatus] = useState('open');
  const [limit, setLimit] = useState(30);
  return (
    <section aria-label={t('Shared formalization requests')}>
      <p>
        {t(
          'Choose a ready target, contribute a Lean proof, and help build the shared mathematical library.',
        )}
      </p>
      {selected ? (
        <p>
          <Link to={{ kind: 'formalizations', view: 'list' }}>
            {t('Back to awaiting formalization')}
          </Link>
        </p>
      ) : (
        <div className="filter-row">
          <label>
            {t('Search requests')}{' '}
            <input
              type="search"
              value={query}
              onChange={(event) => {
                setQuery(event.target.value);
                setLimit(30);
              }}
            />
          </label>
          <label>
            {t('Status')}{' '}
            <select
              value={status}
              onChange={(event) => {
                setStatus(event.target.value);
                setLimit(30);
              }}
            >
              <option value="open">{t('Open requests')}</option>
              <option value="ready">{t('Ready to contribute')}</option>
              <option value="claimed">{t('Claimed')}</option>
              <option value="merged">{t('Merged contributions')}</option>
              <option value="all">{t('All')}</option>
            </select>
          </label>
        </div>
      )}
      <Async state={data.state} onRetry={data.reload}>
        {(snapshot) => {
          const rows = snapshot.requests
            .filter((row) =>
              selected
                ? row.number === selected
                : (status === 'all' ||
                    (status === 'open'
                      ? ['open', 'claimed'].includes(row.state)
                      : status === 'ready'
                        ? ['open', 'claimed'].includes(row.state) && !!row.contribution_target
                        : row.state === status)) &&
                  `${row.title}\n${row.body ?? ''}`
                    .toLowerCase()
                    .includes(query.trim().toLowerCase()),
            )
            .sort((a, b) => Number(!!b.contribution_target) - Number(!!a.contribution_target));
          return (
            <>
              {snapshot.observed_at ? (
                <p className="small muted">
                  {t('Updated')} <DateText iso={snapshot.observed_at} />
                </p>
              ) : (
                <p>
                  {t('Formalization requests are being synchronized. Please check again shortly.')}
                </p>
              )}
              <div className="formalization-request-list">
                {rows.slice(0, limit).map((row) => (
                  <article className="formalization-request-card" key={row.number}>
                    {selected === row.number ? (
                      <h2 className="formalization-request-heading">
                        <span className="formalization-request-number">#{row.number}</span>
                        <InlineLatex source={row.title} />
                      </h2>
                    ) : (
                      <Link
                        to={{ kind: 'formalizations', view: 'list', request: row.number }}
                        className="formalization-request-heading"
                      >
                        <span className="formalization-request-number">#{row.number}</span>
                        <InlineLatex source={row.title} />
                      </Link>
                    )}
                    <p className="entry-meta">
                      {row.contribution_target ? (
                        <>
                          {t('Ready for a Lean proof')}
                          {' · '}
                        </>
                      ) : null}
                      {t(
                        submittedProof(row)
                          ? 'Proof contributed · awaiting library review'
                          : row.state === 'claimed'
                            ? 'Claimed'
                            : row.state === 'merged'
                              ? 'Merged contribution'
                              : row.state === 'closed'
                                ? 'Closed request'
                                : 'Open request',
                      )}
                      {row.state === 'claimed' && !submittedProof(row) && row.claimants.length ? (
                        <>
                          {' '}
                          ·{' '}
                          {row.claimants.map((person, index) => (
                            <span key={person.login}>
                              {index ? ', ' : ''}
                              <ExternalLink href={person.url}>{person.login}</ExternalLink>
                            </span>
                          ))}
                        </>
                      ) : null}
                    </p>
                    {selected === row.number ? (
                      <div className="formalization-request-detail">
                        {row.contribution_target ? (
                          <section aria-label={t('Fixed proof target')}>
                            <h3>{t('The result to formalize')}</h3>
                            <Markdown
                              text={row.contribution_target.review.source_statement}
                              skipHtml
                            />
                            <p>{row.contribution_target.review.scope}</p>
                            <p>
                              {t(
                                'Fork the contribution repository and submit one proof for this target. The statement and checking environment are already fixed.',
                              )}
                            </p>
                            <p>
                              <ExternalLink
                                href={`https://github.com/mathesis-papers/contribute/tree/${row.contribution_target.revision}/targets/${row.contribution_target.id}`}
                              >
                                {t('Start this proof')}
                              </ExternalLink>
                              {' · '}
                              <ExternalLink href={row.contribution_target.source_url}>
                                {t('Mathematical source')}
                              </ExternalLink>
                            </p>
                            <details>
                              <summary>{t('Complete Lean statement and assumptions')}</summary>
                              <p>{row.contribution_target.review.definitions}</p>
                              <p>{row.contribution_target.review.hypotheses}</p>
                              <pre className="lean-source">
                                <code>{row.contribution_target.lean}</code>
                              </pre>
                              <p className="small muted">{row.contribution_target.toolchain}</p>
                            </details>
                          </section>
                        ) : submittedProof(row) ? (
                          <p>
                            {t(
                              'A proof has been contributed. You can read it while it is reviewed for the shared library.',
                            )}
                          </p>
                        ) : ['open', 'claimed'].includes(row.state) ? (
                          <p>
                            {t(
                              'The exact Lean target is being prepared. You can discuss the mathematics here; proof submissions open when the statement is ready.',
                            )}
                          </p>
                        ) : null}
                        {row.body ? (
                          row.contribution_target || submittedProof(row) ? (
                            <details>
                              <summary>{t('Source context')}</summary>
                              <Markdown text={row.body} skipHtml />
                            </details>
                          ) : (
                            <Markdown text={row.body} skipHtml />
                          )
                        ) : (
                          <p className="muted">
                            {t('The request description is being synchronized.')}
                          </p>
                        )}
                        <dl className="formalization-request-meta">
                          <div>
                            <dt>{t('Proposed by')}</dt>
                            <dd>{row.requested_by}</dd>
                          </div>
                          {row.paper_repository ? (
                            <div>
                              <dt>{t('Source paper')}</dt>
                              <dd>
                                <ExternalLink href={row.paper_repository}>
                                  {row.paper_repository.split('/').pop()}
                                </ExternalLink>
                              </dd>
                            </div>
                          ) : null}
                          {row.lean_source ? (
                            <div>
                              <dt>{t('Existing Lean source')}</dt>
                              <dd>
                                <ExternalLink href={row.lean_source}>
                                  {t(
                                    submittedProof(row)
                                      ? 'Read the contributed proof'
                                      : 'Open source',
                                  )}
                                </ExternalLink>
                              </dd>
                            </div>
                          ) : null}
                        </dl>
                        {row.completions.length ? (
                          <div>
                            <h3>{t('Merged proof contributions')}</h3>
                            {row.completions.map((done) => (
                              <p key={done.url}>
                                <ExternalLink href={done.url}>
                                  {t('Read the merged contribution')}
                                </ExternalLink>
                                {' · '}
                                <ExternalLink href={done.contributor.url}>
                                  {done.contributor.login}
                                </ExternalLink>
                                {' · '}
                                <code>{done.revision.slice(0, 8)}</code>
                                {done.proof_origin ? (
                                  <>
                                    {' · '}
                                    <ExternalLink href={done.proof_origin.url}>
                                      {t('Original proof contribution')}
                                    </ExternalLink>
                                  </>
                                ) : null}
                              </p>
                            ))}
                          </div>
                        ) : null}
                        {row.comments?.length ? (
                          <section
                            className="formalization-request-discussion"
                            aria-label={t('Discussion')}
                          >
                            <h3>{t('Discussion')}</h3>
                            {row.comments.map((comment) => (
                              <article className="formalization-request-comment" key={comment.id}>
                                <p className="entry-meta">
                                  <ExternalLink href={comment.author.url}>
                                    {comment.author.login}
                                  </ExternalLink>
                                  {' · '}
                                  <DateText iso={comment.created_at} withTime />
                                </p>
                                <Markdown text={comment.body} skipHtml />
                              </article>
                            ))}
                          </section>
                        ) : null}
                        <p className="small formalization-request-source">
                          <ExternalLink href={row.url}>{t('Original on GitHub')}</ExternalLink>
                        </p>
                      </div>
                    ) : null}
                  </article>
                ))}
              </div>
              {rows.length > limit ? (
                <button className="text-button" onClick={() => setLimit(limit + 30)}>
                  {t('Show more')}
                </button>
              ) : null}
              {snapshot.observed_at && !rows.length ? (
                <p>
                  {t(
                    selected
                      ? 'This request is not in the latest synchronized list.'
                      : 'No requests match these filters.',
                  )}
                </p>
              ) : null}
            </>
          );
        }}
      </Async>
    </section>
  );
}

/** The canonical contribution records, with task links opening the in-site reader. */
export function SharedRequestLeaderboard({ rows }: { rows: SharedRequestBoard['rows'] }) {
  return (
    <div className="table-wrap">
      <table className="data-table leaderboard-table">
        <thead>
          <tr>
            <th scope="col">{t('Rank')}</th>
            <th scope="col">{t('Contributor')}</th>
            <th scope="col">{t('Completed requests')}</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row.contributor.login}>
              <td>{row.rank}</td>
              <th scope="row">
                <ExternalLink href={row.contributor.url}>{row.contributor.login}</ExternalLink>
              </th>
              <td>
                {row.completed}{' '}
                <span className="small">
                  {row.requests.map((number) => (
                    <span key={number}>
                      {' '}
                      <Link to={{ kind: 'formalizations', view: 'list', request: number }}>
                        #{number}
                      </Link>
                    </span>
                  ))}
                </span>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
