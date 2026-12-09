import { useCallback, useRef, useState, type FormEvent } from 'react';
import { useApi } from '../api/context';
import { ApiError } from '../api/client';
import { usePaged } from '../api/usePaged';
import type {
  ResearchProject,
  WorkspaceContribution,
  WorkspaceContext,
  ResourceRights,
} from '../api/exploration';
import { Field, InlineError } from './ui';
import { Pager } from './Pager';
import { t } from '../i18n/locale';
import { PROCESSING_REQUEST_VERSION } from '../api/types';

export function WorkspacePanel({
  project,
  person,
  onRun,
}: {
  project: ResearchProject;
  person: string;
  onRun?: () => void;
}) {
  const api = useApi();
  const [text, setText] = useState('');
  const [file, setFile] = useState<File | null>(null);
  const [path, setPath] = useState('');
  const [base, setBase] = useState(0);
  const [rights, setRights] = useState<ResourceRights>('owned');
  const [context, setContext] = useState<WorkspaceContext>({
    kind: 'question',
    version: project.seed_revision,
  });
  const [selected, setSelected] = useState<string[]>([]);
  const execution = useRef<{
    snapshot: string;
    exploration: import('../api/exploration').StartExploration;
  } | null>(null);
  const [pendingExecution, setPendingExecution] = useState<string | null>(null);
  const [executionStatus, setExecutionStatus] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const key = useRef(crypto.randomUUID());
  const pending = useRef<WorkspaceContribution | null>(null);
  const [hasPending, setHasPending] = useState(false);
  const pendingSnapshot = useRef<Parameters<typeof api.projects.commitWorkspace>[1] | null>(null);
  const [hasPendingSnapshot, setHasPendingSnapshot] = useState(false);
  const snapshotKey = useRef(crypto.randomUUID());
  const fetch = useCallback(
    (before: string | null, signal: AbortSignal) =>
      api.projects.workspaceHistory(project.id, { before, limit: 20 }, { signal }),
    [api, project.id],
  );
  const history = usePaged(fetch);
  const snapshots = usePaged(
    useCallback(
      (before: string | null, signal: AbortSignal) =>
        api.projects.workspaceSnapshots(project.id, { before, limit: 10 }, { signal }),
      [api, project.id],
    ),
  );
  const canEdit = project.owner === person || project.members[person] === 'editor';
  const canAdd = canEdit || project.members[person] === 'contributor';
  async function append(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      if (!pending.current) {
        const input: WorkspaceContribution = {
          request_key: key.current,
          text,
          context,
        };
        if (file) {
          if (file.size > 30 * 1024 * 1024) throw new Error(t('Files are limited to 30 MiB.'));
          const bytes = new Uint8Array(await file.arrayBuffer());
          let binary = '';
          for (let i = 0; i < bytes.length; i += 8192)
            binary += String.fromCharCode(...bytes.subarray(i, i + 8192));
          input.file = {
            path: path || file.name,
            base_version: base,
            content_base64: btoa(binary),
            rights,
          };
        }
        pending.current = input;
        setHasPending(true);
      }
      await api.projects.contribute(project.id, pending.current);
      pending.current = null;
      setHasPending(false);
      key.current = crypto.randomUUID();
      setText('');
      setFile(null);
      setPath('');
      setBase(0);
      history.reload();
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        // A definite conflict can be edited as a new command; retain the user's input.
        pending.current = null;
        setHasPending(false);
        key.current = crypto.randomUUID();
      }
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  async function commit() {
    setBusy(true);
    setError(null);
    try {
      pendingSnapshot.current ??= {
        request_key: snapshotKey.current,
        project_revision: project.revision,
        artifacts: selected,
        parent: snapshots.value?.items[0]?.id ?? null,
      };
      setHasPendingSnapshot(true);
      await api.projects.commitWorkspace(project.id, pendingSnapshot.current);
      pendingSnapshot.current = null;
      setHasPendingSnapshot(false);
      snapshotKey.current = crypto.randomUUID();
      snapshots.reload();
      setSelected([]);
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        pendingSnapshot.current = null;
        setHasPendingSnapshot(false);
        snapshotKey.current = crypto.randomUUID();
      }
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  async function execute(snapshot: string) {
    setBusy(true);
    setError(null);
    try {
      execution.current ??= {
        snapshot,
        exploration: {
          revision: project.revision,
          request_key: crypto.randomUUID(),
          rounds: 1,
          minutes: 5,
          processing_request: PROCESSING_REQUEST_VERSION,
        },
      };
      setPendingExecution(execution.current.snapshot);
      const result = await api.projects.workspaceRun(project.id, execution.current);
      setExecutionStatus(result.status);
      execution.current = null;
      setPendingExecution(null);
      onRun?.();
    } catch (e) {
      setError(e);
      if (e instanceof ApiError && e.status === 409) {
        execution.current = null;
        setPendingExecution(null);
      }
    } finally {
      setBusy(false);
    }
  }
  return (
    <section className="research-section">
      <h2>{t('Private workspace')}</h2>
      <p>
        {t(
          'Keep contributions and exact file versions here. Saving does not start AI work or publish your research. Older versions remain available in history.',
        )}
      </p>
      {canAdd ? (
        <form onSubmit={append}>
          <p>
            {t('Context')}:{' '}
            {context.kind === 'artifact'
              ? context.id
              : `${t('Question version')} ${context.kind === 'question' ? context.version : project.seed_revision}`}
          </p>
          <button
            type="button"
            disabled={busy || hasPending}
            onClick={() => setContext({ kind: 'question', version: project.seed_revision })}
          >
            {t('Use current question')}
          </button>
          <Field label={t('Add a thought')} htmlFor="workspace-thought">
            <textarea
              id="workspace-thought"
              value={text}
              maxLength={100000}
              disabled={busy || hasPending}
              onChange={(e) => setText(e.target.value)}
            />
          </Field>
          <Field label={t('Optional file you own or may store')} htmlFor="workspace-file">
            <input
              id="workspace-file"
              type="file"
              disabled={busy || hasPending}
              onChange={(e) => setFile(e.target.files?.[0] ?? null)}
            />
          </Field>
          {file ? (
            <>
              <Field label={t('File rights')} htmlFor="workspace-rights">
                <select
                  id="workspace-rights"
                  value={rights}
                  disabled={busy || hasPending}
                  onChange={(e) => setRights(e.target.value as ResourceRights)}
                >
                  <option value="owned">{t('My original file')}</option>
                  <option value="permitted">{t('I have permission to store it')}</option>
                  <option value="reference_only">{t('Reference only')}</option>
                </select>
              </Field>
              <Field label={t('File path')} htmlFor="workspace-path">
                <input
                  id="workspace-path"
                  value={path}
                  placeholder={file.name}
                  disabled={busy || hasPending}
                  onChange={(e) => setPath(e.target.value)}
                />
              </Field>
              <Field label={t('Previous file version (0 for a new file)')} htmlFor="workspace-base">
                <input
                  id="workspace-base"
                  type="number"
                  min="0"
                  value={base}
                  disabled={busy || hasPending}
                  onChange={(e) => setBase(Number(e.target.value))}
                />
              </Field>
            </>
          ) : null}
          <button disabled={busy || (!text.trim() && !file)}>
            {hasPending ? t('Retry saved contribution') : t('Save contribution privately')}
          </button>
        </form>
      ) : null}
      {error ? <InlineError error={error} /> : null}
      {history.state.status === 'error' ? <InlineError error={history.state.error} /> : null}
      {history.value?.items.map((a) => (
        <article key={a.id}>
          {canEdit ? (
            <label>
              <input
                type="checkbox"
                disabled={busy || hasPendingSnapshot}
                checked={selected.includes(a.id)}
                onChange={(e) =>
                  setSelected((ids) =>
                    e.target.checked ? [...ids, a.id] : ids.filter((id) => id !== a.id),
                  )
                }
              />{' '}
              {t('Select for snapshot')}
            </label>
          ) : null}
          {canAdd ? (
            <button
              type="button"
              disabled={busy || hasPending}
              onClick={() => setContext({ kind: 'artifact', id: a.id })}
            >
              {t('Comment on this version')}
            </button>
          ) : null}
          <p>{a.text}</p>
          <small>
            {a.actor} · {new Date(a.created_at).toLocaleString()}
          </small>
          {a.file ? (
            <p>
              <a
                href={`/api/v1/projects/${encodeURIComponent(project.id)}/workspace/artifacts/${encodeURIComponent(a.id)}/file`}
              >
                {a.file.path} · v{a.file.version}
              </a>{' '}
              · SHA-256 {a.file.blob.sha256}
            </p>
          ) : null}
          {a.url ? (
            <p>
              <a href={a.url} rel="noreferrer">
                {a.url}
              </a>
            </p>
          ) : null}
        </article>
      ))}
      <Pager paged={history} />
      {canEdit ? (
        <button disabled={busy || selected.length === 0} onClick={commit}>
          {t('Commit selected snapshot')}
        </button>
      ) : null}
      <p>
        {t(
          'Snapshots preserve only selected files. A workspace run restores this exact snapshot in a fresh private environment and saves selected output before cleanup. Execution permits at most 1 MiB per file and 16 MiB total; larger files remain stored here.',
        )}
      </p>
      {executionStatus ? (
        <p role="status">
          {t('Workspace execution')}: {t(executionStatus)}
        </p>
      ) : null}
      {snapshots.value?.items.map((s) => (
        <div key={s.id}>
          <p>
            {s.id} · {s.files.length} {t('files')} · SHA-256 {s.digest}
          </p>
          {project.owner === person ? (
            <button
              disabled={busy || (pendingExecution !== null && pendingExecution !== s.id)}
              onClick={() => execute(s.id)}
            >
              {t('Authorize 1 workspace round (5 minutes)')}
            </button>
          ) : null}
        </div>
      ))}
      <Pager paged={snapshots} />
    </section>
  );
}
