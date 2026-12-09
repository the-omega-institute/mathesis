import { useCallback, useRef, useState, type FormEvent } from 'react';
import { useApi } from '../api/context';
import { useAsync } from '../api/useAsync';
import type { PreprintRelease, PreprintPreparationState } from '../api/exploration';
import { InlineError } from './ui';
const fields = ['question', 'main_result', 'argument', 'boundary_cases', 'references'] as const;
export function PreprintSourcePreparation({
  release,
  owner,
}: {
  release: PreprintRelease;
  owner: boolean;
}) {
  const api = useApi();
  const load = useCallback(
    (signal: AbortSignal) => api.projects.preparation(release.id, { signal }),
    [api, release.id],
  );
  const state = useAsync(load);
  const [saved, setSaved] = useState<PreprintPreparationState | null>(null);
  const [source, setSource] = useState('');
  const [excerpts, setExcerpts] = useState<Record<string, string>>({});
  const [complete, setComplete] = useState(false);
  const [rights, setRights] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const key = useRef(crypto.randomUUID());
  const current = saved ?? state.value;
  async function readSource() {
    try {
      const response = await fetch(`/api/v1/preprints/${encodeURIComponent(release.id)}/source.md`);
      if (!response.ok) throw new Error('The exact public source could not be read.');
      setSource(await response.text());
    } catch (e) {
      setError(e);
    }
  }
  async function select(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const context: Record<string, { start: number; end: number }> = {};
      for (const field of fields) {
        const excerpt = excerpts[field] ?? '';
        const offset = source.indexOf(excerpt);
        if (!excerpt.trim() || offset < 0 || source.indexOf(excerpt, offset + 1) >= 0)
          throw new Error(`Copy one unique original ${field} passage from this source.`);
        const start = new TextEncoder().encode(source.slice(0, offset)).length;
        context[field] = { start, end: start + new TextEncoder().encode(excerpt).length };
      }
      setSaved(
        await api.projects.selectPreparation(release.id, {
          request_key: key.current,
          release_sha256: release.digest,
          marker: 'preprint-source-preparation-2026-12-09',
          context,
          self_contained: complete,
          rights_confirmed: rights,
          license: release.license,
        }),
      );
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  async function toggle() {
    if (!current) return;
    setBusy(true);
    setError(null);
    try {
      setSaved(
        await api.projects.setPreparation(release.id, {
          eligible: !current.eligible,
          package_sha256: current.input.selection.package_sha256,
        }),
      );
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  return (
    <section>
      <h2>Source preparation</h2>
      {current ? (
        <>
          <p>
            {current.eligible ? 'Eligible for source preparation' : 'Source preparation withdrawn'}{' '}
            · {current.input.selection.package_sha256}
          </p>
          <a href={current.input.source.url}>Download frozen original source ZIP</a>
          {owner ? (
            <button disabled={busy} onClick={() => void toggle()}>
              {current.eligible
                ? 'Withdraw source preparation'
                : 'Restore source preparation eligibility'}
            </button>
          ) : null}
        </>
      ) : (
        <p>No manuscript source has been selected for preparation.</p>
      )}
      {owner && !current ? (
        <details>
          <summary>Select this manuscript for source preparation</summary>
          <p>
            Read the full source and copy the five corresponding passages below. These ranges locate
            author-selected context; an independent source audit must assess completeness and
            mathematical correspondence.
          </p>
          <button type="button" onClick={() => void readSource()}>
            Inspect original manuscript bytes
          </button>
          {source ? (
            <>
              <pre style={{ whiteSpace: 'pre-wrap' }}>{source}</pre>
              <form onSubmit={(e) => void select(e)}>
                {fields.map((field) => (
                  <label key={field}>
                    {field.replaceAll('_', ' ')}
                    <textarea
                      aria-label={`Original ${field} passage`}
                      value={excerpts[field] ?? ''}
                      onChange={(e) => setExcerpts({ ...excerpts, [field]: e.target.value })}
                      required
                    />
                  </label>
                ))}
                <label>
                  <input
                    type="checkbox"
                    checked={complete}
                    onChange={(e) => setComplete(e.target.checked)}
                  />
                  I confirm that this is the complete manuscript, including its argument, boundary
                  cases and references.
                </label>
                <label>
                  <input
                    type="checkbox"
                    checked={rights}
                    onChange={(e) => setRights(e.target.checked)}
                  />
                  I authorize source preparation of these exact public bytes under {release.license}
                  .
                </label>
                <p>
                  This selection is separate from permanent archive consent and proof admission.
                </p>
                <button disabled={busy || !complete || !rights}>Confirm source preparation</button>
              </form>
            </>
          ) : null}
        </details>
      ) : null}
      <InlineError error={error ?? (state.state.status === 'error' ? state.state.error : null)} />
    </section>
  );
}
export function ExternalResearchProgress({
  release,
  project,
}: {
  release?: string;
  project?: string;
}) {
  const api = useApi();
  const load = useCallback(
    (signal: AbortSignal) =>
      release
        ? api.projects.preprintProgress(release, { signal })
        : api.projects.projectProgress(project ?? '', { signal }),
    [api, release, project],
  );
  const result = useAsync(load);
  if (!result.value?.length) return null;
  return (
    <section>
      <h2>Lean4Human progress</h2>
      {result.value.map((row) => (
        <article key={row.observation_sha256}>
          <p>
            Original release v{row.observation.origin.version} · Receiver public report:{' '}
            {row.observation.reported_status}
          </p>
          <p>
            Latest read: {row.last_read_state}. No archived kernel receipt, Mathesis proof admission
            or Mathesis credit is supplied by this report.
          </p>
          <a href={row.observation.receiver.repository_url}>Original Lean4Human repository</a>
          <ul>
            {(row.proof_reports?.map((r) => r.proof) ?? row.observation.proofs).map((proof) => (
              <li key={proof.proofSha}>
                <a href={proof.proofUrl}>
                  {proof.verdict} · {proof.proofSha}
                </a>
                {proof.author
                  ? ` · ${proof.author.login} (GitHub ${proof.author.githubId})`
                  : ' · Attribution unavailable'}
                {proof.runUrl ? (
                  <>
                    {' '}
                    · <a href={proof.runUrl}>Reported run</a>
                  </>
                ) : null}
                {proof.pullRequestUrl ? (
                  <>
                    {' '}
                    · <a href={proof.pullRequestUrl}>Pull request</a>
                  </>
                ) : null}
              </li>
            ))}
          </ul>
        </article>
      ))}
    </section>
  );
}
