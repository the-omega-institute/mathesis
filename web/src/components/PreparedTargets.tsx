import { useCallback, useState } from 'react';
import { useApi } from '../api/context';
import { useAsync } from '../api/useAsync';
import type { PreparedPaperTarget, PreparedTargetTemplate } from '../api/types';
import { t, useLocale } from '../i18n/locale';
import { Link } from '../routing/router';
import { Async, ExternalLink } from './ui';
import { InlineLatex, Markdown } from './Markdown';

function targetReading(row: PreparedPaperTarget, locale: string) {
  return row.target.reading[locale === 'zh' ? 'zh' : 'en'];
}

function downloadTarget(row: PreparedPaperTarget) {
  const url = URL.createObjectURL(
    new Blob([row.target.lean], { type: 'text/plain;charset=utf-8' }),
  );
  const link = document.createElement('a');
  link.href = url;
  link.download = 'Target.lean';
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

const TEMPLATE_ROLES: Record<PreparedTargetTemplate['role'], string> = {
  main_result: 'Main result',
  key_lemma: 'Key lemma',
  other_result: 'Other result',
  open_question: 'Open problem',
};

function TemplateSummary({
  template,
  detail,
}: {
  template: PreparedTargetTemplate;
  detail: boolean;
}) {
  const check = template.lean_check;
  const fields: [keyof PreparedTargetTemplate['fields'], string][] = [
    ['definitions', 'Definitions'],
    ['domains', 'Domains'],
    ['quantifiers', 'Quantifiers'],
    ['assumptions', 'Hypotheses'],
    ['conclusions', 'Conclusion'],
    ['boundaries', 'Boundary cases'],
    ['nonvacuity', 'Non-vacuity'],
    ['why_useful', 'Why formalize'],
    ['prerequisites', 'Prerequisites'],
  ];
  const checkedAt = check.state === 'passed' ? check.checked_at.slice(0, 10) : '';
  return (
    <div className="formalization-template">
      <p className="badge-row">
        <span className="badge badge-muted">{t(TEMPLATE_ROLES[template.role])}</span>{' '}
        <span className="badge badge-muted">
          {template.coverage.comparison?.relation === 'covered'
            ? t('Existing coverage found')
            : template.status === 'open'
              ? t('Open problem')
              : t('Awaiting formalization')}
        </span>{' '}
        <span
          className={check.state === 'passed' ? 'badge badge-good' : 'badge badge-warn'}
          title={t(
            'This checks that the statement elaborates as a closed proposition. It is not a proof.',
          )}
        >
          {check.state === 'passed'
            ? `${t('Lean statement check passed')} (${t('checked on {date}', { date: checkedAt })})`
            : t('Lean statement check pending')}
        </span>
      </p>
      <p className="muted">
        {template.coverage.external === 'not_checked'
          ? t(
              "New relative to this paper repository's targets; external libraries not yet checked.",
            )
          : t("New relative to this paper repository's targets; external libraries checked.")}
      </p>
      {template.coverage.comparison ? (
        <div>
          <p>
            {t(
              {
                covered: 'Covered by the inspected declarations',
                partial: 'Partially covered by the inspected declarations',
                not_found_in_scope: 'No coverage found in the inspected sources',
                undetermined: 'Coverage undetermined in the inspected sources',
              }[template.coverage.comparison.relation],
            )}
          </p>
          {template.coverage.comparison.declarations.map((declaration) => (
            <p key={`${declaration.url}:${declaration.name}`}>
              <ExternalLink href={declaration.url}>{declaration.name}</ExternalLink>
            </p>
          ))}
          {detail
            ? template.coverage.comparison.limits.map((limit) => (
                <p className="muted" key={limit}>
                  {limit}
                </p>
              ))
            : null}
        </div>
      ) : null}
      {detail ? (
        <details>
          <summary>{t('Statement template')}</summary>
          <dl>
            {fields.map(([key, label]) => (
              <div key={key}>
                <dt>{t(label)}</dt>
                <dd>
                  <Markdown text={template.fields[key]} skipHtml literalRelativeLinks />
                </dd>
              </div>
            ))}
          </dl>
        </details>
      ) : null}
    </div>
  );
}

function Entry({ row, detail = false }: { row: PreparedPaperTarget; detail?: boolean }) {
  const locale = useLocale();
  const [packageError, setPackageError] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const reading = targetReading(row, locale);
  const packagePath = /^prepared-paper-targets\/[a-f0-9]{64}\.json$/.test(row.package.path)
    ? row.package.path
    : undefined;
  const downloadPackage = async () => {
    if (!packagePath) return;
    setDownloading(true);
    setPackageError(false);
    try {
      const response = await fetch(`https://papers.trureturing.org/${packagePath}`, {
        credentials: 'omit',
        redirect: 'error',
      });
      if (!response.ok) throw new Error('package unavailable');
      const contentLength = response.headers.get('content-length');
      if (contentLength && Number(contentLength) > 8 * 1024 * 1024)
        throw new Error('package too large');
      const bytes = await response.arrayBuffer();
      if (bytes.byteLength > 8 * 1024 * 1024) throw new Error('package too large');
      const hash = Array.from(
        new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)),
        (byte) => byte.toString(16).padStart(2, '0'),
      ).join('');
      if (hash !== row.package.sha256) throw new Error('package changed');
      const url = URL.createObjectURL(new Blob([bytes], { type: 'application/json' }));
      const link = document.createElement('a');
      link.href = url;
      link.download = `${row.target.id}.json`;
      link.click();
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch {
      setPackageError(true);
    } finally {
      setDownloading(false);
    }
  };
  const path = { kind: 'formalizations' as const, view: 'list' as const, prepared: row.identity };
  return (
    <article className="formalization-request-card">
      {detail ? (
        <h1>
          <InlineLatex source={reading.title} />
        </h1>
      ) : (
        <Link className="formalization-request-heading" to={path}>
          <InlineLatex source={reading.title} />
        </Link>
      )}
      <p className="entry-meta">
        {t(
          row.target.kind === 'open-question' ? 'Open mathematical question' : 'Statement prepared',
        )}
        {' · '}
        <Link to={{ kind: 'paper', record: row.work, version: String(row.version) }}>
          {t('Source paper')}
        </Link>
      </p>
      {row.template ? <TemplateSummary template={row.template} detail={detail} /> : null}
      <Markdown text={reading.motivation} skipHtml literalRelativeLinks />
      {detail ? (
        <div className="formalization-request-detail">
          <h2>{t('The result to formalize')}</h2>
          <Markdown text={reading.statement} skipHtml literalRelativeLinks />
          <h2>{t('Why formalize this result')}</h2>
          <Markdown text={reading.contribution} skipHtml literalRelativeLinks />
          <p>
            {t(
              'You can read or download this proposed statement. Proof submissions open once its Lean statement has been checked.',
            )}
          </p>
          <p>
            <button type="button" className="text-button" onClick={() => downloadTarget(row)}>
              {t('Download Lean target')}
            </button>
            {' · '}
            {packagePath ? (
              <>
                <button
                  type="button"
                  className="text-button"
                  disabled={downloading}
                  onClick={downloadPackage}
                >
                  {t('Download target package')}
                </button>
                {' · '}
              </>
            ) : null}
            <Link to={{ kind: 'learn_lean' }}>{t('Learn Lean')}</Link>
          </p>
          {packageError ? (
            <p role="alert">{t('The target package could not be verified. Please try again.')}</p>
          ) : null}
          <p>
            {t(
              'Use the fixed statement with your editor or AI. Its Lean environment and complete source are included below.',
            )}
          </p>
          <details>
            <summary>{t('Complete Lean statement and assumptions')}</summary>
            <pre className="lean-source">
              <code>{row.target.lean}</code>
            </pre>
            <p>{row.target.environment.lean_toolchain}</p>
            <p>
              Mathlib <code>{row.target.environment.mathlib_revision}</code>
            </p>
          </details>
          <details>
            <summary>{t('Mathematical source and prior work')}</summary>
            <p>
              <ExternalLink href={row.source.reading?.pdf_url ?? row.source.url}>
                {t('Read the original manuscript')}
              </ExternalLink>
            </p>
            <Markdown text={reading.credit} skipHtml literalRelativeLinks />
          </details>
          {row.selection.dependencies.length ? (
            <details>
              <summary>{t('Results to build on')}</summary>
              <ul>
                {row.selection.dependencies.map((dependency) => (
                  <li key={dependency.entry_id}>
                    {dependency.target_identity ? (
                      <Link
                        to={{
                          kind: 'formalizations',
                          view: 'list',
                          prepared: dependency.target_identity,
                        }}
                      >
                        {dependency.entry_id}
                      </Link>
                    ) : (
                      dependency.entry_id
                    )}
                  </li>
                ))}
              </ul>
            </details>
          ) : null}
        </div>
      ) : null}
    </article>
  );
}

export function PreparedTargetDetail({ identity }: { identity: string }) {
  const api = useApi();
  const data = useAsync(
    useCallback((signal: AbortSignal) => api.preparedTarget(identity, { signal }), [api, identity]),
  );
  return (
    <section className="formalization-requests">
      <p>
        <Link to={{ kind: 'formalizations', view: 'list' }}>
          {t('Back to awaiting formalization')}
        </Link>
      </p>
      <Async state={data.state} onRetry={data.reload}>
        {(row) => <Entry row={row} detail />}
      </Async>
    </section>
  );
}

export function PreparedTargets({
  work,
  version,
  initialQuery = '',
}: {
  work?: string;
  version?: number;
  initialQuery?: string;
}) {
  const api = useApi();
  const [query, setQuery] = useState(initialQuery);
  const [before, setBefore] = useState<string>();
  const data = useAsync(
    useCallback(
      (signal: AbortSignal) =>
        api.preparedTargets(
          { work, version, q: query || undefined, limit: 100, before },
          { signal },
        ),
      [api, work, version, query, before],
    ),
  );
  if (work && !before && data.state.status === 'ok' && !data.state.value.items.length) return null;
  return (
    <section className="formalization-requests" aria-label={t('Paper formalization targets')}>
      <h2>{t('Paper formalization targets')}</h2>
      {!work ? (
        <label>
          {t('Search targets')}{' '}
          <input
            type="search"
            value={query}
            onChange={(event) => {
              setQuery(event.target.value);
              setBefore(undefined);
            }}
          />
        </label>
      ) : null}
      <Async state={data.state} onRetry={data.reload}>
        {(page) => {
          const rows = page.items;
          return (
            <>
              {rows.map((row) => (
                <Entry key={row.identity} row={row} />
              ))}
              {!rows.length ? (
                <p className="muted">{t('No prepared targets match this selection.')}</p>
              ) : null}
              {page.next_before ? (
                <button type="button" onClick={() => setBefore(page.next_before!)}>
                  {t('More targets')}
                </button>
              ) : null}
            </>
          );
        }}
      </Async>
      {before ? (
        <button type="button" onClick={() => setBefore(undefined)}>
          {t('First page')}
        </button>
      ) : null}
    </section>
  );
}
