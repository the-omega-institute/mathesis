import {
  PreprintSourcePreparation,
  ExternalResearchProgress,
} from '../components/PreprintSourcePreparation';
import { WorkspacePanel } from '../components/WorkspacePanel';
import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';
import { useApi } from '../api/context';
import { useAsync } from '../api/useAsync';
import { usePaged } from '../api/usePaged';
import { PROCESSING_REQUEST_VERSION } from '../api/types';
import type {
  ExplorationRun,
  ProjectResource,
  ProjectRole,
  ResearchProject,
  ResourceInput,
  ResourceRights,
  PublishPreprint,
  PreprintRelease,
  PublishWorkspaceVersion,
  ArchivePreview,
  PreprintArchive,
} from '../api/exploration';
import { PREPRINT_ARCHIVE_CONSENT, projectMediaUrl, preprintMediaUrl } from '../api/exploration';
import { useSession } from '../auth/session';
import { Markdown } from '../components/Markdown';
import { DateText, Field, InlineError, Loading, SignInPrompt } from '../components/ui';
import { Pager } from '../components/Pager';
import { Link, useRouter } from '../routing/router';
import { t } from '../i18n/locale';
import '../styles/exploration.css';

function requestKey() {
  return crypto.randomUUID();
}
function latestResources(resources: ProjectResource[]) {
  const latest = new Map<string, ProjectResource>();
  resources.forEach((resource) => latest.set(resource.id, resource));
  return [...latest.values()];
}
export function Media({ resource, url }: { resource: ProjectResource; url: string }) {
  const media = resource.media;
  if (!media) return null;
  return (
    <figure className="research-media">
      {media.content_type.startsWith('image/') ? (
        <img src={url} alt={resource.title} loading="lazy" />
      ) : media.content_type.startsWith('audio/') ? (
        <audio src={url} controls preload="metadata" />
      ) : media.content_type.startsWith('video/') ? (
        <video src={url} controls preload="metadata" />
      ) : null}
      <figcaption>
        <a href={url} download={media.filename}>
          {media.filename}
        </a>{' '}
        · {Math.ceil(media.blob.bytes / 1024)} KiB
      </figcaption>
    </figure>
  );
}

export function ExplorePage() {
  const { person, session } = useSession();
  const api = useApi();
  const { navigate } = useRouter();
  const [seed, setSeed] = useState('');
  const [files, setFiles] = useState<File[]>([]);
  const [description, setDescription] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const [saved, setSaved] = useState<ResearchProject | null>(null);
  const key = useRef(requestKey());
  const fetchPage = useCallback(
    (before: string | null, signal: AbortSignal) =>
      api.projects.list({ before, limit: 20 }, { signal }),
    [api],
  );
  const projects = usePaged(person ? fetchPage : null);
  async function start(event: { preventDefault(): void }, explore = true) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      let project = saved ?? (await api.projects.create({ seed, request_key: key.current }));
      setSaved(project);
      for (const file of files) {
        project = await api.projects.media(
          project.id,
          {
            revision: project.revision,
            id: null,
            title: file.name,
            kind: 'media',
            text: description,
            url: null,
            rights: 'owned',
          },
          file,
        );
        setSaved(project);
        setFiles((remaining) => remaining.filter((value) => value !== file));
      }
      if (explore)
        await api.projects.start(project.id, {
          revision: project.revision,
          request_key: key.current,
          rounds: 1,
          minutes: 15,
          processing_request: PROCESSING_REQUEST_VERSION,
        });
      navigate({ kind: 'explore', id: project.id });
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="page research-page">
      <header className="page-head">
        <h1>{t('Explore a question')}</h1>
        <p>
          {t(
            'Start with one sentence. Keep the literature, mathematical notes and next steps together as your question develops.',
          )}
        </p>
      </header>
      <p>
        <Link to={{ kind: 'preprints' }}>{t('Read preprints')}</Link> ·{' '}
        <Link to={{ kind: 'submit' }}>{t('Submit a manuscript for review')}</Link>
      </p>
      {session.status === 'loading' ? (
        <Loading />
      ) : !person ? (
        <SignInPrompt what="explore a question" />
      ) : (
        <>
          <form onSubmit={(event) => start(event)} className="research-composer">
            <Field
              htmlFor="research-seed"
              label="What would you like to explore?"
              hint={t(
                'A rough conjecture or question is enough. Add optional attachments here and invite collaborators in the project.',
              )}
            >
              <textarea
                id="research-seed"
                value={seed}
                onChange={(e) => setSeed(e.target.value)}
                required
                maxLength={20000}
                rows={5}
                disabled={busy || saved !== null}
                placeholder={t(
                  'For example: Can every finite connected graph be colored with two colors?',
                )}
              />
            </Field>
            <details>
              <summary>{t('Add images, audio, video or documents (optional)')}</summary>
              <Field
                label="Research attachments"
                htmlFor="research-files"
                hint={t(
                  'Up to 30 MiB per file. Describe the essential mathematics in text; automatic transcription, OCR and video understanding are not enabled.',
                )}
              >
                <input
                  id="research-files"
                  type="file"
                  multiple
                  disabled={busy}
                  onChange={(e) => setFiles(Array.from(e.target.files ?? []))}
                />
              </Field>
              <Field
                label="How do these attachments relate to your question?"
                htmlFor="research-description"
              >
                <textarea
                  id="research-description"
                  value={description}
                  onChange={(e) => setDescription(e.target.value)}
                  rows={3}
                  maxLength={100000}
                />
              </Field>
              {files.length ? (
                <ul>
                  {files.map((file, index) => (
                    <li key={`${file.name}-${index}`}>{file.name}</li>
                  ))}
                </ul>
              ) : null}
            </details>
            <p className="hint">
              {t(
                'Start exploring requests one AI research round, up to 15 minutes, using the platform research service. The question and shared resource text may be sent to CMA and bibliographic search providers. No manuscript, public release or paid account connection is required.',
              )}
            </p>
            <InlineError error={error} />
            <button className="button" disabled={busy || !seed.trim()}>
              {busy ? t('Starting…') : saved ? t('Retry exploration') : t('Start exploring')}
            </button>
            <button
              type="button"
              disabled={busy || !seed.trim()}
              onClick={(event) => start(event, false)}
            >
              {t('Save privately')}
            </button>
            {saved ? (
              <p>
                <Link to={{ kind: 'explore', id: saved.id }}>
                  {t('Your question is saved. Open the project.')}
                </Link>
              </p>
            ) : null}
          </form>
          <section>
            <h2>{t('Your research projects')}</h2>
            <details>
              <summary>{t('Your collaboration ID')}</summary>
              <p>{t('Share this ID with a project owner to receive access.')}</p>
              <code>{person.id}</code>
            </details>
            {projects.state.status === 'loading' ? <Loading /> : null}
            {projects.state.status === 'error' ? (
              <InlineError error={projects.state.error} />
            ) : null}
            <ul className="research-list">
              {projects.value?.items.map((p) => (
                <li key={p.id}>
                  <Link to={{ kind: 'explore', id: p.id }}>{p.title}</Link>
                  <p className="muted">
                    <DateText iso={p.updated_at} /> ·{' '}
                    {p.owner === person.id ? t('Owner') : t('Collaborator')}
                  </p>
                </li>
              ))}
            </ul>
            <Pager paged={projects} />
          </section>
        </>
      )}
    </div>
  );
}

export function ProjectPage({ id }: { id: string }) {
  const api = useApi();
  const { person, session } = useSession();
  const load = useCallback((signal: AbortSignal) => api.projects.get(id, { signal }), [api, id]);
  const project = useAsync(person ? load : null);
  const fetchRuns = useCallback(
    (before: string | null, signal: AbortSignal) =>
      api.projects.runs(id, { before, limit: 10 }, { signal }),
    [api, id],
  );
  const runs = usePaged(person ? fetchRuns : null);
  const active = runs.value?.items.some((r) => r.state === 'queued' || r.state === 'running');
  const reloadRuns = runs.reload;
  const reloadProject = project.reload;
  useEffect(() => {
    if (!active) return;
    const timer = window.setInterval(() => {
      reloadRuns();
      reloadProject();
    }, 30000);
    return () => window.clearInterval(timer);
  }, [active, reloadRuns, reloadProject]);
  return (
    <div className="page research-page">
      <p>
        <Link to={{ kind: 'explore' }}>{t('Your research projects')}</Link>
      </p>
      {session.status === 'loading' || project.state.status === 'loading' ? (
        <Loading />
      ) : !person ? (
        <SignInPrompt what="open this research project" />
      ) : null}
      {project.state.status === 'error' ? <InlineError error={project.state.error} /> : null}
      {project.value && person ? (
        <>
          <ProjectEditor
            key={project.value.revision}
            project={project.value}
            person={person.id}
            runs={runs.value?.items ?? []}
            onSaved={project.replace}
            onRun={() => {
              runs.reload();
              project.reload();
            }}
          />
          <WorkspacePanel
            project={project.value}
            person={person.id}
            onRun={() => {
              runs.reload();
              project.reload();
            }}
          />
          <section className="research-section">
            <h2>{t('Exploration history')}</h2>
            <button
              className="text-button"
              onClick={() => {
                runs.reload();
                project.reload();
              }}
            >
              {t('Refresh results')}
            </button>
            {runs.state.status === 'error' ? <InlineError error={runs.state.error} /> : null}
            {runs.value?.items.map((r) => (
              <Run
                key={r.id}
                run={r}
                owner={project.value?.owner === person.id}
                onChanged={() => {
                  runs.reload();
                  project.reload();
                }}
              />
            ))}
            {runs.value?.items.length === 0 ? (
              <p>
                {t('No exploration has run yet. Your question and materials are saved privately.')}
              </p>
            ) : null}
            <Pager paged={runs} />
          </section>
        </>
      ) : null}
    </div>
  );
}

function ProjectEditor({
  project: p,
  person,
  runs,
  onSaved,
  onRun,
}: {
  project: ResearchProject;
  person: string;
  runs: ExplorationRun[];
  onSaved: (p: ResearchProject) => void;
  onRun: () => void;
}) {
  const api = useApi();
  const [title, setTitle] = useState(p.title);
  const [seed, setSeed] = useState(p.seed);
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [editResource, setEditResource] = useState<ProjectResource | null>(null);
  const owner = p.owner === person;
  const editor = owner || p.members[person] === 'editor';
  const contributor = editor || p.members[person] === 'contributor';
  const resources = latestResources(p.resources);
  async function change(action: () => Promise<ResearchProject>) {
    setBusy(true);
    setError(null);
    try {
      onSaved(await action());
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      <header className="page-head">
        <h1>{p.title}</h1>
        <p>
          {t('Private research project')} · {t('Question version')} {p.seed_revision}
        </p>
      </header>
      <InlineError error={error} />
      {editor ? (
        <details>
          <summary>{t('Edit the question')}</summary>
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void change(() => api.projects.edit(p.id, { revision: p.revision, title, seed }));
            }}
          >
            <Field label="Title" htmlFor="project-title">
              <input
                id="project-title"
                required
                maxLength={500}
                value={title}
                onChange={(e) => setTitle(e.target.value)}
              />
            </Field>
            <Field label="Research question" htmlFor="project-seed">
              <textarea
                id="project-seed"
                required
                rows={5}
                maxLength={20000}
                value={seed}
                onChange={(e) => setSeed(e.target.value)}
              />
            </Field>
            <button className="button" disabled={busy}>
              {t('Save question')}
            </button>
          </form>
        </details>
      ) : null}
      <Markdown text={p.seed} />
      <details>
        <summary>{t('Question history')}</summary>
        {p.seed_history.map((old) => (
          <section key={old.version}>
            <h3>
              {t('Question version')} {old.version}: {old.title}
            </h3>
            <DateText iso={old.created_at} />
            <Markdown text={old.seed} />
          </section>
        ))}
      </details>
      {owner ? <RunForm project={p} onChanged={onRun} /> : null}
      <section className="research-section">
        <h2>{t('Research materials')}</h2>
        <p>
          {t(
            'Keep references, analyses, experiments and formalization resources here. Members can read the shared history. A public preprint includes only the versions you select.',
          )}
        </p>
        {resources.map((r) => (
          <article key={r.id} className="research-resource">
            <h3>{r.title}</h3>
            <Markdown text={r.text} />
            {r.url ? (
              <p>
                <a href={r.url} target="_blank" rel="noopener noreferrer">
                  {r.url}
                </a>
              </p>
            ) : null}
            <Media resource={r} url={projectMediaUrl(p.id, r)} />
            <p className="muted small">
              {t('Version')} {r.version} · <DateText iso={r.created_at} /> ·{' '}
              {r.creator === person ? t('Added by you') : t('Shared contribution')}
            </p>
            <details>
              <summary>{t('Revision history and attribution')}</summary>
              {p.resources
                .filter((old) => old.id === r.id && old.version !== r.version)
                .map((old) => (
                  <div key={old.version}>
                    <p>
                      {t('Version')} {old.version} · {old.editor} ·{' '}
                      <DateText iso={old.created_at} />
                    </p>
                    <Markdown text={old.text} />
                    <Media resource={old} url={projectMediaUrl(p.id, old)} />
                  </div>
                ))}
            </details>
            {contributor && (editor || r.creator === person) ? (
              <button className="text-button" onClick={() => setEditResource(r)}>
                {t('Edit resource')}
              </button>
            ) : null}
          </article>
        ))}
        {contributor ? (
          <ResourceForm
            key={`${editResource?.id ?? 'new'}-${editResource?.version ?? 0}`}
            project={p}
            resource={editResource}
            onSaved={(value) => {
              setEditResource(null);
              onSaved(value);
            }}
            onCancel={() => setEditResource(null)}
          />
        ) : null}
      </section>
      {owner ? (
        <>
          <Members project={p} onSaved={onSaved} />
          <RepositoryAccess project={p} onSaved={onSaved} />
          <PublishForm project={p} runs={runs} />
        </>
      ) : null}
      <ExternalResearchProgress project={p.id} />
    </>
  );
}

function RunForm({ project, onChanged }: { project: ResearchProject; onChanged: () => void }) {
  const api = useApi();
  const [rounds, setRounds] = useState(1);
  const [minutes, setMinutes] = useState(15);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const key = useRef(requestKey());
  async function start(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await api.projects.start(project.id, {
        revision: project.revision,
        request_key: key.current,
        rounds,
        minutes,
        processing_request: PROCESSING_REQUEST_VERSION,
      });
      key.current = requestKey();
      onChanged();
    } catch (err) {
      setError(err);
    } finally {
      setBusy(false);
    }
  }
  return (
    <form className="research-run-form" onSubmit={start}>
      <div className="research-fields">
        <Field label="Research rounds" htmlFor="run-rounds">
          <input
            id="run-rounds"
            type="number"
            min={1}
            max={5}
            value={rounds}
            onChange={(e) => setRounds(Number(e.target.value))}
            required
          />
        </Field>
        <Field label="Time limit (minutes)" htmlFor="run-minutes">
          <input
            id="run-minutes"
            type="number"
            min={1}
            max={60}
            value={minutes}
            onChange={(e) => setMinutes(Number(e.target.value))}
            required
          />
        </Field>
      </div>
      <p className="hint">
        {t(
          'Continue from saved findings with this question and the latest shared materials. The platform funds at most the selected number of AI rounds within this time limit; retries reuse the same task. This is a task limit, not a token or currency receipt. Media is stored and previewed; automatic transcription or video understanding is not enabled.',
        )}
      </p>
      <p className="hint">
        {t(
          'Requesting exploration authorizes sending the question and shared resource text to the configured AI and search services. Stop closes new work; cancellation of an in-flight task may finish later.',
        )}
      </p>
      <InlineError error={error} />
      <button className="button" disabled={busy}>
        {busy ? t('Starting…') : t('Request exploration')}
      </button>
    </form>
  );
}

function ResourceForm({
  project,
  resource,
  onSaved,
  onCancel,
}: {
  project: ResearchProject;
  resource: ProjectResource | null;
  onSaved: (p: ResearchProject) => void;
  onCancel: () => void;
}) {
  const api = useApi();
  const [title, setTitle] = useState(resource?.title ?? '');
  const [text, setText] = useState(resource?.text ?? '');
  const [url, setUrl] = useState(resource?.url ?? '');
  const [kind, setKind] = useState(resource?.kind ?? 'note');
  const [rights, setRights] = useState<ResourceRights>(resource?.rights ?? 'owned');
  const [file, setFile] = useState<File | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  async function save(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    const input: ResourceInput = {
      revision: project.revision,
      id: resource?.id ?? null,
      title,
      kind: file ? 'media' : kind,
      text,
      url: url.trim() || null,
      rights,
    };
    try {
      onSaved(
        await (file
          ? api.projects.media(project.id, input, file)
          : api.projects.resource(project.id, input)),
      );
    } catch (err) {
      setError(err);
    } finally {
      setBusy(false);
    }
  }
  return (
    <details open={resource !== null}>
      <summary>{resource ? t('Edit resource') : t('Add a resource or attachment')}</summary>
      <form onSubmit={save} className="research-composer">
        <Field label="Resource title" htmlFor="resource-title">
          <input
            id="resource-title"
            required
            value={title}
            maxLength={500}
            onChange={(e) => setTitle(e.target.value)}
          />
        </Field>
        <Field label="Resource type" htmlFor="resource-kind">
          <select id="resource-kind" value={kind} onChange={(e) => setKind(e.target.value)}>
            {['note', 'manuscript', 'literature', 'formalization', 'experiment', 'media'].map(
              (k) => (
                <option key={k} value={k}>
                  {t(k)}
                </option>
              ),
            )}
          </select>
        </Field>
        <Field
          label="Notes, mathematics or a description of the attachment"
          htmlFor="resource-text"
        >
          <textarea
            id="resource-text"
            rows={5}
            value={text}
            maxLength={100000}
            onChange={(e) => setText(e.target.value)}
          />
        </Field>
        <Field label="Source URL (optional)" htmlFor="resource-url">
          <input
            id="resource-url"
            type="url"
            value={url}
            onChange={(e) => setUrl(e.target.value)}
          />
        </Field>
        <Field
          label="Image, audio, video or document (optional)"
          htmlFor="resource-file"
          hint={t(
            'Up to 30 MiB. Passive media previews are supported; other files remain downloads. A text-only edit retains the previous attachment.',
          )}
        >
          <input
            id="resource-file"
            type="file"
            onChange={(e) => setFile(e.target.files?.[0] ?? null)}
          />
        </Field>
        <Field label="Reuse rights" htmlFor="resource-rights">
          <select
            id="resource-rights"
            value={rights}
            onChange={(e) => setRights(e.target.value as ResourceRights)}
          >
            <option value="owned">{t('My own material')}</option>
            <option value="permitted">{t('I have permission to share it')}</option>
            <option value="reference_only">
              {t('Citation only; do not republish the contents')}
            </option>
          </select>
        </Field>
        <InlineError error={error} />
        <button className="button" disabled={busy}>
          {t('Save resource')}
        </button>
        {resource ? (
          <button type="button" className="text-button" onClick={onCancel}>
            {t('Cancel')}
          </button>
        ) : null}
      </form>
    </details>
  );
}

function Members({
  project,
  onSaved,
}: {
  project: ResearchProject;
  onSaved: (p: ResearchProject) => void;
}) {
  const api = useApi();
  const [person, setPerson] = useState('');
  const [role, setRole] = useState<ProjectRole>('contributor');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  async function update(person: string, role: ProjectRole | null) {
    setBusy(true);
    setError(null);
    try {
      onSaved(await api.projects.member(project.id, person, project.revision, role));
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  return (
    <details className="research-section">
      <summary>{t('Collaborators and access')}</summary>
      <p>
        {t(
          'Viewers read shared resources and research results. Contributors add resources and revise their own. Editors revise the question and all resources. Only the owner starts AI work, manages access or publishes. Project access grants no private manuscript review or GitHub write permission.',
        )}
      </p>
      <ul>
        {Object.entries(project.members).map(([id, r]) => (
          <li key={id}>
            {id} · {t(r)}{' '}
            <button className="text-button" disabled={busy} onClick={() => void update(id, null)}>
              {t('Remove access')}
            </button>
          </li>
        ))}
      </ul>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void update(person, role);
        }}
      >
        <Field label="Mathesis account ID" htmlFor="member-id">
          <input
            id="member-id"
            value={person}
            onChange={(e) => setPerson(e.target.value)}
            required
          />
        </Field>
        <Field label="Access" htmlFor="member-role">
          <select
            id="member-role"
            value={role}
            onChange={(e) => setRole(e.target.value as ProjectRole)}
          >
            {['viewer', 'contributor', 'editor'].map((r) => (
              <option key={r} value={r}>
                {t(r)}
              </option>
            ))}
          </select>
        </Field>
        <InlineError error={error} />
        <button className="button" disabled={busy}>
          {t('Save access')}
        </button>
      </form>
    </details>
  );
}

function Run({
  run: r,
  owner,
  onChanged,
}: {
  run: ExplorationRun;
  owner: boolean;
  onChanged: () => void;
}) {
  const api = useApi();
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  async function control(resume: boolean) {
    setBusy(true);
    setError(null);
    try {
      await api.projects.control(r.project, r.id, resume);
      onChanged();
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  const evidence = r.evidence;
  return (
    <article className="research-run">
      <h3>
        <DateText iso={r.created_at} withTime /> · {t(r.state)}
      </h3>
      <p className="muted">
        {t('Question version')} {r.seed_revision} · {r.rounds.length}/{r.max_rounds}{' '}
        {t('research rounds')}
      </p>
      {r.reason ? <p role="status">{t(r.reason)}</p> : null}
      {r.workspace ? (
        <div role="status">
          <p>
            {t('Workspace execution')}: {t(r.workspace.status)}
          </p>
          {r.workspace.checkpoint ? (
            <p>
              {t('Saved checkpoint')}: {r.workspace.checkpoint}
            </p>
          ) : null}
          {r.workspace.gap ? <p>{r.workspace.gap}</p> : null}
        </div>
      ) : null}
      {r.rounds.map((round, i) => (
        <section key={i}>
          <h4>
            {t('Round')} {i + 1}
          </h4>
          <Markdown text={round.summary} />
          {(
            [
              ['Assumptions', round.assumptions],
              ['Findings', round.findings],
              ['Next steps', round.next_steps],
              ['Limits', round.limits],
            ] as const
          ).map(([label, items]) =>
            items.length ? (
              <div key={label}>
                <h5>{t(label)}</h5>
                {items.map((item, j) => (
                  <Markdown key={j} text={item} />
                ))}
              </div>
            ) : null,
          )}
        </section>
      ))}
      {evidence ? (
        <details>
          <summary>{t('Search sources and scope')}</summary>
          <p>
            {evidence.query} · <DateText iso={evidence.observed_at} />
          </p>
          <h4>{t('Literature')}</h4>
          <p>{t('Bibliographic metadata; full text has not been opened by this search.')}</p>
          {evidence.literature.status === 'unavailable' ? (
            <p>{t('Literature search was unavailable for this run.')}</p>
          ) : (
            <ul>
              {evidence.literature.sources?.map((s) => (
                <li key={s.id}>
                  <a href={s.url} target="_blank" rel="noopener noreferrer">
                    {s.title || s.id}
                  </a>
                </li>
              ))}
            </ul>
          )}
          <h4>{t('Formalization resources')}</h4>
          {evidence.formalization.status === 'unavailable' ? (
            <p>
              {t(
                'No formalization source query completed. The model must treat this as a search gap.',
              )}
            </p>
          ) : (
            evidence.formalization.result?.hits.map((hit) => (
              <details key={hit.module_path}>
                <summary>{hit.module_path}</summary>
                <pre>{hit.source_excerpt}</pre>
              </details>
            ))
          )}
        </details>
      ) : null}
      <p className="hint">
        {t(
          'Research findings are model-assisted work. Search records, proposed mathematics and independent proof verification establish different things; this run does not issue a proof certificate.',
        )}
      </p>
      {owner && ['queued', 'running', 'paused'].includes(r.state) ? (
        <>
          <InlineError error={error} />
          {r.state === 'paused' ? (
            <button className="text-button" disabled={busy} onClick={() => void control(true)}>
              {t('Resume within the original limits')}
            </button>
          ) : null}
          <button className="text-button" disabled={busy} onClick={() => void control(false)}>
            {t('Stop exploration')}
          </button>
        </>
      ) : null}
    </article>
  );
}

function PublishForm({ project: p, runs }: { project: ResearchProject; runs: ExplorationRun[] }) {
  const api = useApi();
  const { navigate } = useRouter();
  const [authors, setAuthors] = useState('');
  const [abstract, setAbstract] = useState('');
  const [rounds, setRounds] = useState<string[]>([]);
  const [workspaceSelected, setWorkspaceSelected] = useState<PublishWorkspaceVersion[]>([]);
  const loadWorkspace = useCallback(
    (before: string | null, signal: AbortSignal) =>
      api.projects.workspaceHistory(p.id, { before, limit: 25 }, { signal }),
    [api, p.id],
  );
  const workspace = usePaged(loadWorkspace);
  const [selected, setSelected] = useState<string[]>([]);
  const [license, setLicense] = useState('CC-BY-4.0');
  const [rights, setRights] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const key = useRef(requestKey());
  async function publish(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    const input: PublishPreprint = {
      revision: p.revision,
      request_key: key.current,
      authors: authors
        .split('\n')
        .map((s) => s.trim())
        .filter(Boolean),
      abstract_text: abstract,
      resource_versions: selected,
      workspace_artifacts: workspaceSelected,
      research_rounds: rounds,
      rights_confirmed: rights,
      license,
    };
    try {
      const release = await api.projects.publish(p.id, input);
      navigate({ kind: 'preprints', id: release.id });
    } catch (err) {
      setError(err);
    } finally {
      setBusy(false);
    }
  }
  return (
    <details className="research-section">
      <summary>{t('Publish a preprint')}</summary>
      <form onSubmit={publish}>
        <p>
          {t(
            'Publish this exact question and selected materials with a permanent version link, timestamp and content fingerprint. This can document when this version was made public; it does not determine ownership, patent rights, originality or mathematical correctness. Public copies and the selected license cannot be recalled by hiding the research project.',
          )}
        </p>
        <Field label="Authors (one name per line, in order)" htmlFor="release-authors">
          <textarea
            id="release-authors"
            value={authors}
            onChange={(e) => setAuthors(e.target.value)}
            required
            rows={3}
          />
        </Field>
        <Field label="Abstract" htmlFor="release-abstract">
          <textarea
            id="release-abstract"
            value={abstract}
            onChange={(e) => setAbstract(e.target.value)}
            required
            maxLength={20000}
            rows={4}
          />
        </Field>
        <fieldset>
          <legend>{t('Select the exact resource versions to publish')}</legend>
          {latestResources(p.resources).map((r) => {
            const id = `${r.id}@${r.version}`;
            return (
              <label className="research-check" key={id}>
                <input
                  type="checkbox"
                  checked={selected.includes(id)}
                  onChange={(e) =>
                    setSelected(
                      e.target.checked ? [...selected, id] : selected.filter((v) => v !== id),
                    )
                  }
                />
                {r.title} · {t('Version')} {r.version}
              </label>
            );
          })}
        </fieldset>
        <fieldset>
          <legend>Select exact saved workspace versions</legend>
          <p>
            Select each version explicitly and classify a complete manuscript as “manuscript”.
            Supporting notes keep their own type.
          </p>
          {workspace.value?.items.map((a) => {
            const selected = workspaceSelected.find((s) => s.artifact === a.id);
            return (
              <div key={a.id}>
                <label>
                  <input
                    type="checkbox"
                    checked={!!selected}
                    disabled={a.file?.rights === 'reference_only'}
                    onChange={(e) =>
                      setWorkspaceSelected(
                        e.target.checked
                          ? [
                              ...workspaceSelected,
                              {
                                artifact: a.id,
                                title: a.file?.path ?? a.text.slice(0, 100),
                                kind: 'note',
                                file_version: a.file?.version ?? null,
                                file_sha256: a.file?.blob.sha256 ?? null,
                                rights: a.file?.rights ?? 'owned',
                              },
                            ]
                          : workspaceSelected.filter((s) => s.artifact !== a.id),
                      )
                    }
                  />
                  {a.file?.path ?? a.text.slice(0, 100)} ·{' '}
                  {a.file ? `v${a.file.version} · SHA-256 ${a.file.blob.sha256}` : a.id}
                </label>
                <p>
                  Creator: {a.file?.creator ?? a.actor} · Editor: {a.actor}
                  {a.agent_owner ? ` · Agent owner: ${a.agent_owner}` : ''}
                </p>
                <a
                  href={`/api/v1/projects/${encodeURIComponent(p.id)}/workspace/artifacts/${encodeURIComponent(a.id)}/file`}
                >
                  Inspect selected file
                </a>
                {selected ? (
                  <>
                    <label>
                      Public title
                      <input
                        aria-label={`Public title ${a.id}`}
                        value={selected.title}
                        required
                        onChange={(e) =>
                          setWorkspaceSelected(
                            workspaceSelected.map((s) =>
                              s.artifact === a.id ? { ...s, title: e.target.value } : s,
                            ),
                          )
                        }
                      />
                    </label>
                    <label>
                      Publication type
                      <select
                        aria-label={`Publication type ${a.id}`}
                        value={selected.kind}
                        onChange={(e) =>
                          setWorkspaceSelected(
                            workspaceSelected.map((s) =>
                              s.artifact === a.id ? { ...s, kind: e.target.value } : s,
                            ),
                          )
                        }
                      >
                        {[
                          'note',
                          'manuscript',
                          'literature',
                          'formalization',
                          'experiment',
                          'media',
                        ].map((k) => (
                          <option key={k}>{k}</option>
                        ))}
                      </select>
                    </label>
                    {!a.file ? (
                      <label>
                        Rights
                        <select
                          aria-label={`Publication rights ${a.id}`}
                          value={selected.rights}
                          onChange={(e) =>
                            setWorkspaceSelected(
                              workspaceSelected.map((s) =>
                                s.artifact === a.id
                                  ? { ...s, rights: e.target.value as ResourceRights }
                                  : s,
                              ),
                            )
                          }
                        >
                          <option value="owned">Owned</option>
                          <option value="permitted">Permission granted</option>
                        </select>
                      </label>
                    ) : (
                      <p>Original file rights: {a.file.rights}</p>
                    )}
                  </>
                ) : null}
              </div>
            );
          })}
          {workspace.state.status === 'error' ? (
            <InlineError error={workspace.state.error} />
          ) : null}
          <Pager paged={workspace} />
        </fieldset>
        <fieldset>
          <legend>{t('Select saved research rounds to include')}</legend>
          {runs.flatMap((run) =>
            run.rounds.map((round, index) => {
              const key = `${run.id}@${index + 1}`;
              return (
                <label className="research-check" key={key}>
                  <input
                    type="checkbox"
                    checked={rounds.includes(key)}
                    onChange={(e) =>
                      setRounds(
                        e.target.checked ? [...rounds, key] : rounds.filter((v) => v !== key),
                      )
                    }
                  />
                  {t('Question version')} {run.seed_revision} · {t('Round')} {index + 1}:{' '}
                  {round.summary.slice(0, 160)}
                </label>
              );
            }),
          )}
        </fieldset>
        <Field label="Public license" htmlFor="release-license">
          <select id="release-license" value={license} onChange={(e) => setLicense(e.target.value)}>
            <option value="CC-BY-4.0">Creative Commons Attribution 4.0</option>
            <option value="CC0-1.0">CC0 1.0</option>
          </select>
        </Field>
        <label className="research-check">
          <input
            type="checkbox"
            checked={rights}
            onChange={(e) => setRights(e.target.checked)}
            required
          />
          {t(
            'I am authorized by the listed authors and contributors to publish this selected material under this license, including in the platform-managed public paper repository.',
          )}
        </label>
        <InlineError error={error} />
        <button className="button" disabled={busy || !rights}>
          {t('Publish this version publicly')}
        </button>
      </form>
    </details>
  );
}

export function PreprintsPage({ id }: { id?: string }) {
  const api = useApi();
  const load = useCallback(
    (signal: AbortSignal) =>
      id ? api.projects.release(id, { signal }) : Promise.reject(new Error('No release selected')),
    [api, id],
  );
  const release = useAsync(id ? load : null);
  const fetchReleases = useCallback(
    (before: string | null, signal: AbortSignal) =>
      api.projects.releases({ before, limit: 20 }, { signal }),
    [api],
  );
  const list = usePaged(id ? null : fetchReleases);
  const loadMaterials = useCallback(
    (signal: AbortSignal) => (id ? api.projects.materials(id, { signal }) : Promise.resolve(null)),
    [api, id],
  );
  const materials = useAsync(id ? loadMaterials : null);
  const r = release.value;
  return (
    <div className="page research-page">
      <p>
        <Link to={{ kind: 'explore' }}>{t('Explore a question')}</Link> ·{' '}
        <Link to={{ kind: 'preprints' }}>{t('Preprints')}</Link>
      </p>
      {!id ? (
        <>
          <h1>{t('Preprints')}</h1>
          <p>
            {t(
              'Author-published research versions. Publication here does not imply editorial acceptance or proof verification.',
            )}
          </p>
          {list.state.status === 'loading' ? <Loading /> : null}
          {list.state.status === 'error' ? <InlineError error={list.state.error} /> : null}
          <ul className="research-list">
            {list.value?.items.map((p) => (
              <li key={p.id}>
                <Link to={{ kind: 'preprints', id: p.id }}>{p.title}</Link>
                <p>
                  {p.authors.join(', ')} · v{p.version} · <DateText iso={p.published_at} />
                </p>
              </li>
            ))}
          </ul>
          <Pager paged={list} />
        </>
      ) : (
        <>
          {release.state.status === 'loading' ? <Loading /> : null}
          {release.state.status === 'error' ? <InlineError error={release.state.error} /> : null}
          {r ? (
            <article>
              <header className="page-head">
                <p className="eyebrow">
                  {t('Preprint')} · v{r.version}
                </p>
                <h1>{r.title}</h1>
                <p>{r.authors.join(', ')}</p>
                <p>
                  <DateText iso={r.published_at} withTime /> · {r.license}
                </p>
              </header>
              <p>{t('Author-published; not an editorial acceptance or proof receipt.')}</p>
              <h2>{t('Abstract')}</h2>
              <Markdown text={r.abstract_text} />
              <h2>{t('Research statement')}</h2>
              <Markdown text={r.statement} />
              {r.resources.map((resource) => (
                <section key={`${resource.id}-${resource.version}`}>
                  <h2>{resource.title}</h2>
                  <Markdown text={resource.text} />
                  {resource.url ? (
                    <a href={resource.url} target="_blank" rel="noopener noreferrer">
                      {resource.url}
                    </a>
                  ) : null}
                  <Media resource={resource} url={preprintMediaUrl(r.id, resource)} />
                  {resource.workspace ? (
                    <p className="muted small">
                      Original contributor: {resource.creator} · Editor: {resource.editor} · Version{' '}
                      {resource.version}
                      {resource.workspace.agent_owner
                        ? ` · Agent owner: ${resource.workspace.agent_owner}`
                        : ''}
                      {resource.media ? ` · SHA-256 ${resource.media.blob.sha256}` : ''}
                    </p>
                  ) : null}
                </section>
              ))}
              {materials.value ? (
                <p>
                  <a
                    href={materials.value.repository_url}
                    target="_blank"
                    rel="noopener noreferrer"
                  >
                    {t('Public paper repository')}
                  </a>
                </p>
              ) : null}
              <p>
                <a href={`/api/v1/preprints/${encodeURIComponent(r.id)}/source.md`}>
                  {t('Download this version')}
                </a>
              </p>
              <PreprintArchiving release={r} />
              <ExternalResearchProgress release={r.id} />
              <details>
                <summary>{t('Cite this version')}</summary>
                <p>
                  {r.authors.join('; ')}. {r.title}. Mathesis preprint, v{r.version},{' '}
                  {new Date(r.published_at).getUTCFullYear()}. {window.location.origin}/preprints/
                  {r.id}.
                </p>
                <p className="research-digest">SHA-256: {r.digest}</p>
              </details>
            </article>
          ) : null}
        </>
      )}
    </div>
  );
}

function PreprintArchiving({ release }: { release: PreprintRelease }) {
  const api = useApi();
  const { person } = useSession();
  const [descriptor, setDescriptor] = useState<PreprintArchive | null>(null);
  const [owner, setOwner] = useState(false);
  const [selected, setSelected] = useState<string[]>([]);
  const [preview, setPreview] = useState<ArchivePreview | null>(null);
  const [rights, setRights] = useState(false);
  const [selfContained, setSelfContained] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const key = useRef(requestKey());
  useEffect(() => {
    const controller = new AbortController();
    void api.projects
      .archive(release.id, { signal: controller.signal })
      .then(setDescriptor)
      .catch((e: unknown) => {
        if (!controller.signal.aborted) setError(e);
      });
    if (person)
      void api.projects
        .get(release.paper, { signal: controller.signal })
        .then((p) => {
          if (!controller.signal.aborted) setOwner(p.owner === person.id);
        })
        .catch(() => {});
    return () => controller.abort();
  }, [api, release.id, release.paper, person]);
  async function prepare(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      setPreview(await api.projects.prepareArchive(release.id, { manuscript_resources: selected }));
      key.current = requestKey();
      setRights(false);
      setSelfContained(false);
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  async function confirm(e: FormEvent) {
    e.preventDefault();
    if (!preview) return;
    setBusy(true);
    setError(null);
    try {
      setDescriptor(
        await api.projects.confirmArchive(release.id, {
          request_key: key.current,
          selection: preview.selection,
          release_sha256: preview.package.release.sha256,
          package_sha256: preview.package_sha256,
          marker: PREPRINT_ARCHIVE_CONSENT,
          self_contained: selfContained,
          rights_confirmed: rights,
          license: preview.package.manuscript.license,
        }),
      );
      setPreview(null);
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  return (
    <section>
      <PreprintSourcePreparation release={release} owner={owner} />
      <h2>{t('Permanent archive')}</h2>
      <p>
        {t(
          'This public release is separate from a permanent archive deposit. A DOI appears only after the published archive and every file have been independently checked.',
        )}
      </p>
      {descriptor ? (
        <>
          <p>
            {t('Permanent archiving authorized')} ·{' '}
            <DateText iso={descriptor.consent.time} withTime /> · {descriptor.manuscript.license}
          </p>
          {descriptor.doi ? (
            <p>
              {t('Verified version DOI')}:{' '}
              <a href={`https://doi.org/${descriptor.doi}`}>{descriptor.doi}</a>
              {descriptor.concept_doi ? (
                <>
                  {' '}
                  · {t('All versions')}:{' '}
                  <a href={`https://doi.org/${descriptor.concept_doi}`}>{descriptor.concept_doi}</a>
                </>
              ) : null}
            </p>
          ) : (
            <p>
              {t('Archive DOI pending. Authorization does not mean that a deposit has completed.')}
            </p>
          )}
          <a href={`/api/v1/preprints/${encodeURIComponent(release.id)}/archive`}>
            {t('Exact archive descriptor')}
          </a>
        </>
      ) : (
        <p>{t('Permanent archiving has not been authorized for this release.')}</p>
      )}
      {error ? <InlineError error={error} /> : null}
      {owner && !descriptor ? (
        <details>
          <summary>{t('Authorize permanent archiving')}</summary>
          <p>
            {t(
              'Choose the manuscript text already included in this public release. Notes without a self-contained manuscript are ineligible. This author classification does not establish mathematical correctness or editorial acceptance.',
            )}
          </p>
          <form onSubmit={(e) => void prepare(e)}>
            {release.resources
              .filter((r) => r.kind === 'manuscript' && r.text.trim())
              .map((r) => {
                const pin = `${r.id}@${r.version}`;
                return (
                  <label key={pin}>
                    <input
                      type="checkbox"
                      checked={selected.includes(pin)}
                      onChange={(e) => {
                        setSelected(
                          e.target.checked ? [...selected, pin] : selected.filter((s) => s !== pin),
                        );
                        setPreview(null);
                      }}
                    />
                    {r.title} · v{r.version}
                  </label>
                );
              })}
            <button disabled={busy || selected.length === 0}>
              {t('Inspect exact archive package')}
            </button>
          </form>
          {preview ? (
            <form onSubmit={(e) => void confirm(e)}>
              <p>
                {preview.title} · {preview.authors.join(', ')}
              </p>
              <p>
                {t(
                  'Author order and every selected public resource remain as shown in this release. All archive files use',
                )}{' '}
                {preview.package.manuscript.license}.
              </p>
              <ul>
                {[preview.package.manuscript, ...preview.package.media.map((m) => m.file)].map(
                  (file) => (
                    <li key={file.url}>
                      <a href={file.url}>
                        {file.url.endsWith('/source.md')
                          ? 'source.md'
                          : file.url.split('/').slice(-4, -1).join('/')}
                      </a>{' '}
                      · {file.bytes} bytes · {file.license}
                      <p className="research-digest">SHA-256: {file.sha256}</p>
                    </li>
                  ),
                )}
              </ul>
              <p>
                {t(
                  'The archive also preserves release.json and mathesis-archive.json with the original release facts, contributors, package and consent.',
                )}
              </p>
              <h3>{t('Included public resources')}</h3>
              <ul>
                {release.resources.map((r) => (
                  <li key={`${r.id}@${r.version}`}>
                    {r.title} · {r.id}@{r.version} · {r.rights} · {release.license}
                    <p>
                      {t('Original contributor')}: {r.creator} · {t('Version editor')}: {r.editor}
                    </p>
                  </li>
                ))}
              </ul>
              <p className="research-digest">Release SHA-256: {preview.package.release.sha256}</p>
              <p className="research-digest">Package SHA-256: {preview.package_sha256}</p>
              <label>
                <input
                  type="checkbox"
                  checked={selfContained}
                  onChange={(e) => setSelfContained(e.target.checked)}
                />
                {t('I confirm that the selected manuscript is self-contained.')}
              </label>
              <label>
                <input
                  type="checkbox"
                  checked={rights}
                  onChange={(e) => setRights(e.target.checked)}
                />
                {t(
                  'I own or have permission for every selected text and media file under this license, and explicitly authorize this exact package for permanent public archiving. A permanent deposit cannot be recalled by making the project private.',
                )}
              </label>
              <button disabled={busy || !rights || !selfContained}>
                {t('Confirm permanent public archive')}
              </button>
            </form>
          ) : null}
        </details>
      ) : null}
    </section>
  );
}

function RepositoryAccess({
  project: p,
  onSaved,
}: {
  project: ResearchProject;
  onSaved: (p: ResearchProject) => void;
}) {
  const api = useApi();
  const [selected, setSelected] = useState(p.repository_maintainers);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  async function save(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      onSaved(await api.projects.repository(p.id, p.revision, selected));
    } catch (err) {
      setError(err);
    } finally {
      setBusy(false);
    }
  }
  const eligible = [
    p.owner,
    ...Object.entries(p.members)
      .filter(([, role]) => role === 'editor')
      .map(([person]) => person),
  ];
  return (
    <details className="research-section">
      <summary>{t('Public repository permissions')}</summary>
      <form onSubmit={save}>
        <p>
          {t(
            'The platform manages one public repository for this paper. Public readers can read, fork and propose changes; that grants no write or merge rights. Select the owner and editors who may maintain it through protected branches. A GitHub account must be connected in NyxID and verified when signing in. This saves requested access; the publisher applies and checks actual GitHub permissions.',
          )}
        </p>
        {eligible.map((person) => (
          <label className="research-check" key={person}>
            <input
              type="checkbox"
              checked={selected.includes(person)}
              onChange={(e) =>
                setSelected(
                  e.target.checked ? [...selected, person] : selected.filter((v) => v !== person),
                )
              }
            />
            {person === p.owner ? t('Project owner') : person}
          </label>
        ))}
        <InlineError error={error} />
        <button className="button" disabled={busy}>
          {t('Save repository access')}
        </button>
      </form>
    </details>
  );
}
