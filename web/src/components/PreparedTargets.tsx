import { useCallback, useState } from 'react';
import { useApi } from '../api/context';
import { useAsync } from '../api/useAsync';
import type { PreparedPaperTarget, PreparedTargetTemplate } from '../api/types';
import { t, useLocale } from '../i18n/locale';
import { Link } from '../routing/router';
import { Async, ExternalLink } from './ui';
import { InlineLatex, Markdown } from './Markdown';
import { SourceLean4HumanProgress } from './Lean4HumanProgress';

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
const PRIORITIES: Record<PreparedPaperTarget['selection']['priority'], string> = {
  start_here: 'Start here',
  next: 'Build on earlier results',
  deep: 'Larger undertaking',
};

function TargetRow({ row }: { row: PreparedPaperTarget }) {
  const locale = useLocale();
  const reading = targetReading(row, locale);
  const check = row.template?.lean_check;
  const dependencies = row.selection.dependencies;
  const unresolved = dependencies.filter((dependency) => !dependency.target_identity).length;
  return (
    <li className="prepared-target-row">
      <div className="prepared-target-main">
        <p className="prepared-target-kind">
          {t(row.target.kind === 'open-question' ? 'Open problem' : 'Written result')}
          {row.template ? ` · ${t(TEMPLATE_ROLES[row.template.role])}` : ''}
        </p>
        <Link
          className="formalization-request-heading"
          to={{ kind: 'formalizations', view: 'list', prepared: row.identity }}
        >
          <InlineLatex source={reading.title} />
        </Link>
        <div className="formalization-request-value">
          <Markdown text={reading.motivation} skipHtml literalRelativeLinks />
        </div>
        <p className="prepared-target-source">
          <Link to={{ kind: 'paper', record: row.work, version: String(row.version) }}>
            {t('Source paper')}
          </Link>
          {' · '}
          {t('Version {version}', { version: row.version })}
          <span className="prepared-target-authors">
            {' · '}
            {row.source.authors.join(', ')}
          </span>
        </p>
      </div>
      <dl className="prepared-target-facts">
        <div>
          <dt>{t('Priority')}</dt>
          <dd>{t(PRIORITIES[row.selection.priority])}</dd>
        </div>
        <div>
          <dt>{t('Lean statement')}</dt>
          <dd
            className={check?.state === 'passed' ? 'prepared-check-passed' : 'muted'}
            title={
              check?.state === 'passed'
                ? t('checked on {date}', { date: check.checked_at.slice(0, 10) })
                : undefined
            }
          >
            {t(check?.state === 'passed' ? 'Compiles' : 'Check pending')}
          </dd>
        </div>
        <div>
          <dt>{t('Dependencies')}</dt>
          <dd>
            {dependencies.length
              ? t('{count} prerequisites', { count: dependencies.length })
              : t('None listed')}
            {unresolved ? (
              <span className="muted">
                {' '}
                · {t('{count} not yet prepared', { count: unresolved })}
              </span>
            ) : null}
          </dd>
        </div>
      </dl>
      {row.template?.coverage.comparison ? (
        <p className="prepared-target-coverage">
          {t(
            {
              covered: 'Covered by the inspected declarations',
              partial: 'Partially covered by the inspected declarations',
              not_found_in_scope: 'No coverage found in the inspected sources',
              undetermined: 'Coverage undetermined in the inspected sources',
            }[row.template.coverage.comparison.relation],
          )}
        </p>
      ) : null}
    </li>
  );
}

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
      {!template.coverage.comparison ? (
        <p className="muted">
          {template.coverage.external === 'not_checked'
            ? t(
                "New relative to this paper repository's targets; external libraries not yet checked.",
              )
            : t("New relative to this paper repository's targets; external libraries checked.")}
        </p>
      ) : null}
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

function Entry({ row }: { row: PreparedPaperTarget }) {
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
  return (
    <article className="formalization-request-card">
      <h1>
        <InlineLatex source={reading.title} />
      </h1>
      <p className="entry-meta">
        {t(
          row.target.kind === 'open-question' ? 'Open mathematical question' : 'Statement prepared',
        )}
        {' · '}
        <Link to={{ kind: 'paper', record: row.work, version: String(row.version) }}>
          {t('Source paper')}
        </Link>
        {' · '}
        {t('Version {version}', { version: row.version })}
      </p>
      {row.template ? <TemplateSummary template={row.template} detail /> : null}
      <Markdown text={reading.motivation} skipHtml literalRelativeLinks />
      <div className="formalization-request-detail">
        <h2>
          {t(
            row.target.kind === 'open-question'
              ? 'The problem to solve'
              : 'The result to formalize',
          )}
        </h2>
        <Markdown text={reading.statement} skipHtml literalRelativeLinks />
        <h2>
          {t(
            row.target.kind === 'open-question'
              ? 'Why solve this problem'
              : 'Why formalize this result',
          )}
        </h2>
        <Markdown text={reading.contribution} skipHtml literalRelativeLinks />
        <p>
          {t(
            'Download this target for your Lean project or downstream proof service. Compilation checks the statement; a complete proof is a separate step.',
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
        <section className="prepared-target-dependencies">
          <h2>{t('Results to build on')}</h2>
          <p className="entry-meta">{t(PRIORITIES[row.selection.priority])}</p>
          <Markdown
            text={row.selection.reason[locale === 'zh' ? 'zh' : 'en']}
            skipHtml
            literalRelativeLinks
          />
          {row.selection.dependencies.length ? (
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
                    <>
                      {dependency.entry_id}{' '}
                      <span className="muted">· {t('Target preparation pending')}</span>
                    </>
                  )}
                </li>
              ))}
            </ul>
          ) : (
            <p className="muted">
              {t(
                'No target dependencies are listed. See the template for mathematical prerequisites.',
              )}
            </p>
          )}
          <p className="small muted">
            {t(
              'These are preparation prerequisites. Verified Lean proof dependencies are recorded separately.',
            )}
          </p>
        </section>
        <SourceLean4HumanProgress work={row.work} identity={row.identity} />
      </div>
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
        {(row) => <Entry row={row} />}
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
  const [draft, setDraft] = useState(initialQuery);
  const [kind, setKind] = useState<PreparedPaperTarget['target']['kind'] | ''>('');
  const [priority, setPriority] = useState<PreparedPaperTarget['selection']['priority'] | ''>('');
  const [cursors, setCursors] = useState<(string | undefined)[]>([undefined]);
  const before = cursors[cursors.length - 1];
  const data = useAsync(
    useCallback(
      (signal: AbortSignal) =>
        api.preparedTargets(
          {
            work,
            version,
            q: query || undefined,
            kind: kind || undefined,
            priority: priority || undefined,
            limit: 25,
            before,
          },
          { signal },
        ),
      [api, work, version, query, kind, priority, before],
    ),
  );
  if (work && !before && data.state.status === 'ok' && !data.state.value.items.length) return null;
  return (
    <section className="formalization-requests" aria-label={t('Paper formalization targets')}>
      <h2 className={!work ? 'visually-hidden' : undefined}>{t('Paper formalization targets')}</h2>
      {!work ? (
        <>
          <form
            className="prepared-target-filters"
            onSubmit={(event) => {
              event.preventDefault();
              setQuery(draft.trim());
              setCursors([undefined]);
            }}
          >
            <label className="prepared-target-search">
              {t('Search targets')}{' '}
              <input
                type="search"
                value={draft}
                onChange={(event) => setDraft(event.target.value)}
              />
            </label>
            <label>
              {t('Statement kind')}
              <select
                aria-label={t('Statement kind')}
                value={kind}
                onChange={(event) => {
                  setKind(event.target.value as typeof kind);
                  setCursors([undefined]);
                }}
              >
                <option value="">{t('All statements')}</option>
                <option value="written-result">{t('Written results')}</option>
                <option value="open-question">{t('Open problems')}</option>
              </select>
            </label>
            <label>
              {t('Priority')}
              <select
                aria-label={t('Priority')}
                value={priority}
                onChange={(event) => {
                  setPriority(event.target.value as typeof priority);
                  setCursors([undefined]);
                }}
              >
                <option value="">{t('All priorities')}</option>
                {Object.entries(PRIORITIES).map(([value, label]) => (
                  <option key={value} value={value}>
                    {t(label)}
                  </option>
                ))}
              </select>
            </label>
            <button type="submit">{t('Search')}</button>
          </form>
          <p className="small muted prepared-target-note">
            {t('Statement compilation and proof completion are recorded separately.')}
          </p>
        </>
      ) : null}
      <Async state={data.state} onRetry={data.reload}>
        {(page) => {
          const rows = page.items;
          return (
            <>
              {rows.length ? (
                <>
                  <p className="small muted prepared-target-page-count">
                    {t('{count} targets on this page', { count: rows.length })}
                  </p>
                  <ul className="prepared-target-list">
                    {rows.map((row) => (
                      <TargetRow key={row.identity} row={row} />
                    ))}
                  </ul>
                </>
              ) : null}
              {!rows.length ? (
                <p className="muted">{t('No prepared targets match this selection.')}</p>
              ) : null}
              <div className="prepared-target-pagination">
                {before ? (
                  <button type="button" onClick={() => setCursors(cursors.slice(0, -1))}>
                    {t('Previous page')}
                  </button>
                ) : null}
                {page.next_before ? (
                  <button type="button" onClick={() => setCursors([...cursors, page.next_before!])}>
                    {t('More targets')}
                  </button>
                ) : null}
              </div>
            </>
          );
        }}
      </Async>
      {before ? (
        <button type="button" className="text-button" onClick={() => setCursors([undefined])}>
          {t('First page')}
        </button>
      ) : null}
      {!work ? (
        <div className="small prepared-target-data">
          <details>
            <summary>{t('About these targets')}</summary>
            <p>
              {t(
                'Each entry includes its source version, full statement, motivation, dependencies and Lean target. Open problems and written results keep their own status.',
              )}
            </p>
          </details>
          <p>
            <a href="/api/v1/propositions/export" download="mathesis-propositions.json">
              {t('Download proposition data')}
            </a>
            {' · '}
            <a href="/api/v1/propositions/openapi.json">{t('Data API')}</a>
          </p>
        </div>
      ) : null}
    </section>
  );
}
