import { useCallback, useState, type ReactNode } from 'react';
import { useApi } from '../api/context';
import type { SharedFormalizationRequest, SharedRequestBoard } from '../api/types';
import { useAsync } from '../api/useAsync';
import { Async, DateText, ExternalLink } from './ui';
import { InlineLatex, Markdown } from './Markdown';
import { t, useLocale } from '../i18n/locale';
import { Link, useRouter } from '../routing/router';
import { ProofParticipation } from './ProofParticipation';
import { RequestDiscussion } from './RequestDiscussion';
import {
  compareRequests,
  currentPriority,
  requestSearchText,
  requestStatement,
} from '../lib/requestPriority';

function requestDisplayTitle(title: string): string {
  return title.replace(/^\[Formalization\]\s*/, '').replace(/ \| (?:DOI:|No DOI(?= \||$)).*$/, '');
}

function PriorityReading({ row }: { row: SharedFormalizationRequest }) {
  const locale = useLocale();
  const priority = currentPriority(row);
  if (!priority) return null;
  const reading = priority.translations[locale] || priority.reading;
  const motivation =
    row.curated_target?.translations[locale]?.motivation || row.curated_target?.motivation;
  return (
    <div className="target-guidance">
      {motivation && motivation !== reading.why ? <Markdown text={reading.why} skipHtml /> : null}
      <h4>{t('Prerequisites')}</h4>
      <ul>
        {reading.prerequisites.map((item) => (
          <li key={item}>{item}</li>
        ))}
      </ul>
      <h4>{t('What the work involves')}</h4>
      <Markdown text={reading.effort} skipHtml />
      {priority.dependencies.length ? (
        <>
          <h4>{t('Results to build on')}</h4>
          <ul>
            {priority.dependencies.map((id) => (
              <li key={id}>
                {/^request-[1-9]\d*$/.test(id) ? (
                  <Link to={{ kind: 'formalizations', view: 'list', request: Number(id.slice(8)) }}>
                    {id}
                  </Link>
                ) : (
                  id
                )}
              </li>
            ))}
          </ul>
        </>
      ) : null}
      <p className="small muted">
        {t('Submit a proof of the complete fixed target, including its boundary cases.')}
      </p>
    </div>
  );
}

function RequestValue({ row }: { row: SharedFormalizationRequest }) {
  const locale = useLocale();
  const curated = row.curated_target;
  const priority = currentPriority(row);
  const value =
    curated?.translations[locale]?.motivation ||
    curated?.motivation ||
    (priority?.translations[locale] || priority?.reading)?.why;
  return value ? <Markdown text={value} skipHtml /> : null;
}

function CuratedReading({
  row,
  children,
}: {
  row: SharedFormalizationRequest;
  children?: ReactNode;
}) {
  const locale = useLocale();
  const curated = row.curated_target;
  const target = row.contribution_target;
  if (!curated && !target) return <>{children}</>;
  const translation = curated?.translations[locale];
  const statement = translation?.statement || curated?.statement;
  const credit = translation?.credit || curated?.credit;
  const contribution = translation?.contribution || curated?.contribution || target?.review.scope;
  const historicalPreparation = !!target || submittedProof(row);
  return (
    <section aria-label={t('Curated target')}>
      {!target ? <h3>{t('Curated target')}</h3> : null}
      {curated?.request_kind === 'attribution_review' ? (
        <p>{t('Prior-work and attribution review')}</p>
      ) : null}
      {!target && statement ? (
        <>
          <h4>{t('The result to formalize')}</h4>
          <Markdown text={statement} skipHtml />
        </>
      ) : null}
      <h3>{t('Why this result matters')}</h3>
      {curated?.motivation || currentPriority(row) ? (
        <RequestValue row={row} />
      ) : (
        <p>{t('The specific mathematical use still needs source review.')}</p>
      )}
      {children}
      {contribution || currentPriority(row) ? (
        <details className="formalization-proof-plan">
          <summary>{t('Prerequisites and proof plan')}</summary>
          <PriorityReading row={row} />
          {contribution ? (
            <>
              <h4>{t('What your proof contributes')}</h4>
              <Markdown text={contribution} skipHtml />
            </>
          ) : null}
        </details>
      ) : null}
      {curated?.gaps.length ? (
        <>
          <h4>{t('Remaining preparation')}</h4>
          <ul>
            {curated.gaps.map((gap) => (
              <li key={gap.code}>
                <strong>{t(preparationLabel(gap.code))}</strong>
                {' — '}
                {t(gap.detail)}
              </li>
            ))}
          </ul>
          <p>
            {t(
              'Help by supplying the missing definitions, source argument or precise comparison in the existing task discussion.',
            )}
          </p>
        </>
      ) : null}
      {curated?.known_evidence ? (
        <details>
          <summary>{t('Reusable evidence and its limits')}</summary>
          {historicalPreparation ? (
            <>
              <p>
                {t(
                  target
                    ? 'This fixed statement has been independently reviewed and admitted for proof contributions. A verified Lean proof is still needed.'
                    : 'A proof has been contributed; shared-library review is still pending.',
                )}
              </p>
              <details>
                <summary>{t('Earlier preparation notes')}</summary>
                <p>
                  {t(
                    'These notes record the earlier preparation stage. Any checks described as pending refer to that stage.',
                  )}
                </p>
                <Markdown text={curated.known_evidence} skipHtml />
              </details>
            </>
          ) : (
            <Markdown text={curated.known_evidence} skipHtml />
          )}
          <p>{t('A source link alone does not establish complete formal coverage.')}</p>
        </details>
      ) : null}
      {credit || target || curated?.references.length ? (
        <details>
          <summary>{t('References and credit')}</summary>
          {credit ? (
            <Markdown text={credit} skipHtml />
          ) : (
            <p>{t('Source attribution still needs review.')}</p>
          )}
          {target ? (
            <p>
              <ExternalLink href={target.source_url}>{t('Mathematical source')}</ExternalLink>
            </p>
          ) : curated?.references.length ? (
            <ul>
              {curated.references.map((url) => (
                <li key={url}>
                  <ExternalLink href={url}>{url}</ExternalLink>
                </li>
              ))}
            </ul>
          ) : null}
          {target && curated?.references.some((url) => url !== target.source_url) ? (
            <p>
              <ExternalLink href={row.url}>
                {t('Earlier references in the original request')}
              </ExternalLink>
            </p>
          ) : null}
        </details>
      ) : null}
    </section>
  );
}

function preparationLabel(code: string): string {
  return (
    (
      {
        statement: 'Complete statement',
        value: 'Mathematical value',
        source: 'Exact source',
        source_audit: 'Source correspondence',
        coverage: 'Existing coverage',
        target: 'Lean proposition',
        independent_review: 'Independent review and admission',
        credit_review: 'Prior credit',
        dependency_profile: 'Specialized dependency preparation',
        result_source: 'Written proof source',
        dependency_search: 'Prerequisite declaration search',
        credit: 'Original source credit',
        review_revision: 'Source review corrections',
        target_revision: 'Changed request scope',
        source_binding: 'Canonical source review',
      } as Record<string, string>
    )[code] || code
  );
}

function submittedProof(row: SharedFormalizationRequest): boolean {
  return (
    ['open', 'claimed'].includes(row.state) &&
    row.curated_target?.request_kind !== 'fixed_target_revision' &&
    !row.contribution_target &&
    !!row.lean_source?.startsWith('https://github.com/mathesis-papers/contribute/blob/')
  );
}

export function SharedRequests({ initialQuery = '' }: { initialQuery?: string }) {
  const api = useApi();
  const locale = useLocale();
  const { route } = useRouter();
  const selected = route.kind === 'formalizations' ? route.request : undefined;
  const data = useAsync(
    useCallback((signal: AbortSignal) => api.sharedFormalizationRequests({ signal }), [api]),
  );
  const [query, setQuery] = useState(initialQuery);
  const [status, setStatus] = useState('ready');
  const [limit, setLimit] = useState(30);
  const chooseReady = () => {
    setStatus('ready');
    setQuery('');
    setLimit(30);
  };
  return (
    <section className="formalization-requests" aria-label={t('Shared formalization requests')}>
      {selected ? (
        <p>
          <Link to={{ kind: 'formalizations', view: 'list' }}>
            {t('Back to awaiting formalization')}
          </Link>
        </p>
      ) : (
        <>
          <h2>{t('Choose a target')}</h2>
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
                <option value="active">{t('All awaiting formalization')}</option>
                <option value="ready">{t('Ready to contribute')}</option>
                <option value="preparing">{t('Statements being prepared')}</option>
                <option value="contributed">{t('Proofs awaiting library review')}</option>
                <option value="merged">{t('Merged contributions')}</option>
                <option value="all">{t('All')}</option>
              </select>
            </label>
          </div>
        </>
      )}
      <Async state={data.state} onRetry={data.reload}>
        {(snapshot) => {
          const rows = snapshot.requests
            .filter((row) =>
              selected
                ? row.number === selected
                : (status === 'all' ||
                    (status === 'active'
                      ? ['open', 'claimed'].includes(row.state)
                      : status === 'ready'
                        ? ['open', 'claimed'].includes(row.state) && !!row.contribution_target
                        : status === 'preparing'
                          ? ['open', 'claimed'].includes(row.state) &&
                            !row.contribution_target &&
                            !submittedProof(row)
                          : status === 'contributed'
                            ? submittedProof(row)
                            : row.state === status)) &&
                  requestSearchText(row).toLowerCase().includes(query.trim().toLowerCase()),
            )
            .sort(compareRequests);
          return (
            <>
              {!snapshot.observed_at ? (
                <p>
                  {t('Formalization requests are being synchronized. Please check again shortly.')}
                </p>
              ) : null}
              {!selected ? (
                <>
                  <p className="small muted formalization-queue-counts">
                    {t(
                      '{ready} ready targets · {preparing} preparing · {contributed} proofs awaiting library review',
                      {
                        ready: snapshot.requests.filter(
                          (r) => ['open', 'claimed'].includes(r.state) && !!r.contribution_target,
                        ).length,
                        preparing: snapshot.requests.filter(
                          (r) =>
                            ['open', 'claimed'].includes(r.state) &&
                            !r.contribution_target &&
                            !submittedProof(r),
                        ).length,
                        contributed: snapshot.requests.filter(submittedProof).length,
                      },
                    )}
                  </p>
                  <details className="small muted formalization-queue-notes">
                    <summary>{t('About the queue and priorities')}</summary>
                    <p>
                      {t(
                        'The full queue includes ready targets and statements still being prepared. Only ready targets accept proof submissions.',
                      )}
                    </p>
                    <p>
                      {t(
                        'Choose a ready target for its exact statement and guided proof submission, yourself or with an agent. For requests still being prepared, discuss the mathematics and help resolve the listed gaps.',
                      )}
                    </p>
                    <p>
                      {t(
                        'Recommendations explain source use and prerequisites. Choose by your background; the order is not a ranking of mathematical importance.',
                      )}
                    </p>
                    {snapshot.observed_at ? (
                      <p>
                        {t('Updated')} <DateText iso={snapshot.observed_at} />
                      </p>
                    ) : null}
                  </details>
                </>
              ) : null}
              <div className="formalization-request-list">
                {rows.slice(0, limit).map((row) => (
                  <article className="formalization-request-card" key={row.number}>
                    {selected === row.number ? (
                      <h1 className="formalization-request-heading">
                        <InlineLatex source={requestDisplayTitle(row.title)} />
                      </h1>
                    ) : (
                      <Link
                        to={{ kind: 'formalizations', view: 'list', request: row.number }}
                        className="formalization-request-heading"
                      >
                        <InlineLatex source={requestDisplayTitle(row.title)} />
                      </Link>
                    )}
                    <p className="entry-meta">
                      <span>
                        {t(
                          row.contribution_target && row.state !== 'claimed'
                            ? 'Ready for a Lean proof'
                            : submittedProof(row)
                              ? 'Proof contributed · awaiting library review'
                              : row.curated_target?.request_kind === 'attribution_review'
                                ? 'Prior-work and attribution review'
                                : row.curated_target?.request_kind === 'verification_maintenance'
                                  ? 'Verifier maintenance'
                                  : row.state === 'claimed'
                                    ? 'Claimed'
                                    : row.state === 'merged'
                                      ? 'Merged contribution'
                                      : row.state === 'closed'
                                        ? 'Closed request'
                                        : 'Statement being prepared',
                        )}
                      </span>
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
                      {currentPriority(row) ? (
                        <>
                          {' · '}
                          {
                            (
                              currentPriority(row)!.translations[locale] ||
                              currentPriority(row)!.reading
                            ).label
                          }
                        </>
                      ) : null}
                    </p>
                    {!selected ? (
                      <div className="formalization-request-value">
                        <RequestValue row={row} />
                      </div>
                    ) : null}
                    {selected === row.number ? (
                      <div className="formalization-request-detail">
                        {row.contribution_target ? (
                          <section aria-label={t('Fixed proof target')}>
                            <h3>{t('The result to formalize')}</h3>
                            <Markdown text={requestStatement(row, locale)} skipHtml />
                            <p>
                              <ExternalLink href={row.contribution_target.source_url}>
                                {t('Mathematical source')}
                              </ExternalLink>
                            </p>
                          </section>
                        ) : null}
                        <CuratedReading row={row}>
                          {row.contribution_target ? (
                            <ProofParticipation key={row.contribution_target.id} row={row} />
                          ) : submittedProof(row) ? (
                            <div>
                              <p>
                                {t(
                                  'A proof has been contributed. You can read it while it is reviewed for the shared library.',
                                )}
                              </p>
                              <p>
                                <a href={`#request-discussion-${row.number}`}>
                                  {t('Discuss this result')}
                                </a>
                                {' · '}
                                <Link
                                  to={{ kind: 'formalizations', view: 'list' }}
                                  onClick={chooseReady}
                                >
                                  {t('Choose a ready target')}
                                </Link>
                              </p>
                            </div>
                          ) : ['attribution_review', 'verification_maintenance'].includes(
                              row.curated_target?.request_kind ?? '',
                            ) ? (
                            <div className="formalization-preparing">
                              <h3>{t('Help review this request')}</h3>
                              <p>
                                {t(
                                  row.curated_target?.request_kind === 'attribution_review'
                                    ? 'Compare the cited earlier work and its exact scope, and preserve the original mathematical credit in the existing discussion.'
                                    : 'This request concerns the existing verifier. Discuss its evidence and validation requirements with the responsible maintainers in the original task.',
                                )}
                              </p>
                              <a href={`#request-discussion-${row.number}`}>
                                {t('Discuss this result')}
                              </a>
                            </div>
                          ) : ['open', 'claimed'].includes(row.state) ? (
                            <div className="formalization-preparing">
                              <h3>{t('This statement is being prepared')}</h3>
                              <p>
                                {t(
                                  'The exact Lean target is being prepared. You can discuss the mathematics here; proof submissions open when the statement is ready.',
                                )}
                              </p>
                              <p>
                                <a href={`#request-discussion-${row.number}`}>
                                  {t('Discuss this result')}
                                </a>
                                {' · '}
                                <Link
                                  to={{ kind: 'formalizations', view: 'list' }}
                                  onClick={chooseReady}
                                >
                                  {t('Choose a ready target')}
                                </Link>
                              </p>
                            </div>
                          ) : null}
                        </CuratedReading>
                        {row.contribution_target ? (
                          <details>
                            <summary>{t('Complete Lean statement and assumptions')}</summary>
                            <p>{row.contribution_target.review.definitions}</p>
                            <p>{row.contribution_target.review.hypotheses}</p>
                            <p>{row.contribution_target.review.scope}</p>
                            <pre className="lean-source">
                              <code>{row.contribution_target.lean}</code>
                            </pre>
                            <p className="small muted">{row.contribution_target.toolchain}</p>
                          </details>
                        ) : null}
                        {row.body && !row.curated_target ? (
                          <details>
                            <summary>{t('Curated target')}</summary>
                            <Markdown text={row.body} skipHtml />
                          </details>
                        ) : !row.curated_target && !row.contribution_target ? (
                          <p className="muted">
                            {t('The request description is being synchronized.')}
                          </p>
                        ) : null}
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
                        <RequestDiscussion key={row.number} row={row} />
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
                  {!selected && status === 'ready' ? (
                    <>
                      {' '}
                      <button className="text-button" onClick={() => setStatus('preparing')}>
                        {t('Browse statements being prepared')}
                      </button>
                    </>
                  ) : null}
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
