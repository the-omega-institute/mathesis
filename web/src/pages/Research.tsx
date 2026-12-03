import { useCallback, useEffect, useState, type FormEvent } from 'react';
import '../styles/research.css';
import { useApi } from '../api/context';
import { useAsync } from '../api/useAsync';
import type {
  ResearchView,
  ResearchSettings,
  ResearchResource,
  ResearchResourceInput,
  ResearchMember,
} from '../api/types';
import { useSession } from '../auth/session';
import { InlineLatex, LatexText, Markdown, MacrosProvider } from '../components/Markdown';
import { ReviewProgress } from '../components/ReviewProgress';
import {
  Async,
  DateText,
  ExternalLink,
  Field,
  Fold,
  InlineError,
  Loading,
  SignInPrompt,
} from '../components/ui';
import { safeHttpUrl } from '../lib/links';
import { Link } from '../routing/router';

export function ResearchPage({ id }: { id: string }) {
  const api = useApi();
  const { session, person } = useSession();
  const load = useCallback(
    (signal: AbortSignal) => api.researchWorkspace(id, { signal }),
    [api, id],
  );
  const resource = useAsync(person ? load : null);
  // Keep progress fresh without remounting forms or discarding unsaved edits.
  useEffect(() => {
    if (!person) return;
    const controller = new AbortController();
    const refresh = () => {
      void load(controller.signal)
        .then(resource.replace)
        .catch(() => {
          /* Keep the last successful view. */
        });
    };
    const timer = window.setInterval(refresh, 30_000);
    window.addEventListener('focus', refresh);
    return () => {
      controller.abort();
      window.clearInterval(timer);
      window.removeEventListener('focus', refresh);
    };
  }, [person, load, resource.replace]);
  return (
    <div className="page research-page">
      {session.status === 'loading' ? (
        <Loading />
      ) : !person ? (
        <SignInPrompt what="open a research workspace" />
      ) : null}
      <Async state={resource.state} onRetry={resource.reload}>
        {(view) => <ResearchWorkspace view={view} onChange={resource.replace} />}
      </Async>
    </div>
  );
}

export function ResearchWorkspace({
  view,
  onChange,
}: {
  view: ResearchView;
  onChange: (v: ResearchView) => void;
}) {
  const { person } = useSession();
  const [editing, setEditing] = useState<ResearchResourceInput | null>(null);
  const latest = [...new Map(view.workspace.resources.map((r) => [r.id, r])).values()].reverse();
  const prefix = `/api/v1/submissions/${encodeURIComponent(view.submission)}/research`;
  const round = view.review?.review.rounds
    .filter((r) => r.version === view.version && r.claims_revision === view.claims_revision)
    .at(-1);
  return (
    <MacrosProvider macros={view.macros}>
      <article>
        <header className="page-head">
          <div>
            <p className="eyebrow">Private research workspace · version {view.version}</p>
            <h1>
              <InlineLatex source={view.title} />
            </h1>
            <p className="lede">
              Bring the question, literature, experiments and formalization resources together.
              Invite the people who can help move it forward.
            </p>
            <div className="button-row">
              {view.review ? (
                <Link className="button" to={{ kind: 'submission', id: view.submission }}>
                  Manuscript & review
                </Link>
              ) : null}
              <a className="button button-quiet" href={`${prefix}/shared.zip`}>
                Export shared research
              </a>
              {view.review ? (
                <a className="button button-quiet" href={`${prefix}/private.zip`}>
                  Export private dossier
                </a>
              ) : null}
            </div>
          </div>
        </header>
        <div className="notice notice-info">
          <strong>Shared only with your team</strong>
          <p>
            Publication visibility and workspace access are separate. Members can read all shared
            resources and their history. Private reviews and manuscripts are available to authors
            and review staff.
          </p>
        </div>
        <div className="research-layout">
          <div className="research-main">
            <section className="research-section" aria-labelledby="research-question">
              <h2 id="research-question">The mathematical question</h2>
              <p className="hint">
                Source version {view.version} ·{' '}
                {view.statements_confirmed
                  ? 'Author-confirmed statements'
                  : 'Draft statements awaiting author confirmation'}
                . Invited members can read these statements; manuscript files and reviews retain
                their own access rules.
              </p>
              {view.statements.map((claim) => (
                <div key={claim.id}>
                  <h3>{claim.label}</h3>
                  <LatexText source={claim.statement} />
                  {claim.depends_on.length ? (
                    <p className="small">Depends on: {claim.depends_on.join(', ')}</p>
                  ) : null}
                </div>
              ))}
            </section>
            {view.review ? (
              <section className="research-section" aria-labelledby="research-progress">
                <h2 id="research-progress">Research progress</h2>
                {round ? (
                  <ReviewProgress round={round} includeFormal={true} />
                ) : (
                  <p>
                    {view.review.status.state === 'draft'
                      ? 'Confirm the mathematical statements on the manuscript page to start literature research and the source audit.'
                      : 'Waiting for a review round for this source version. Earlier results remain in the private dossier.'}
                  </p>
                )}
                <p className="hint">
                  After review and acceptance, a conjecture receives a Lean target and faithfulness
                  check. Confirm the exact target before proof attempts enter independent
                  verification.
                </p>
                <ReviewLibrary view={view} onShare={view.can_contribute ? setEditing : undefined} />
              </section>
            ) : null}
            <section className="research-section" aria-labelledby="research-library">
              <div className="research-section-head">
                <div>
                  <p className="eyebrow">Team library</p>
                  <h2 id="research-library">Resources & research notes</h2>
                </div>
                {view.can_contribute ? (
                  <button
                    className="button"
                    onClick={() =>
                      setEditing({
                        id: crypto.randomUUID(),
                        kind: 'note',
                        title: '',
                        body: '',
                        url: null,
                        expected_revision: 0,
                      })
                    }
                  >
                    Add resource
                  </button>
                ) : null}
              </div>
              {editing ? (
                <ResourceForm
                  key={`${editing.id}-${editing.expected_revision}`}
                  submission={view.submission}
                  initial={editing}
                  onCancel={() => setEditing(null)}
                  onSaved={(updated) => {
                    onChange(updated);
                    setEditing(null);
                  }}
                />
              ) : null}
              {latest.length ? (
                <ul className="research-resource-list">
                  {latest.map((r) => (
                    <li key={r.id} className="research-resource">
                      <p className="eyebrow">
                        {r.kind} · source v{r.version}
                        {r.version !== view.version ? ' · earlier source' : ''}
                      </p>
                      <h3>{r.title}</h3>
                      <Markdown text={r.body} />
                      {r.url && safeHttpUrl(r.url) ? (
                        <ExternalLink href={r.url}>Open resource</ExternalLink>
                      ) : null}
                      <p className="small muted">
                        By {r.creator} · revision {r.revision} · <DateText iso={r.at} />
                      </p>
                      {view.can_edit_all || (view.can_contribute && r.creator === person?.id) ? (
                        <button
                          className="button button-quiet button-small"
                          onClick={() =>
                            setEditing({
                              id: r.id,
                              kind: r.kind,
                              title: r.title,
                              body: r.body,
                              url: r.url,
                              expected_revision: r.revision,
                            })
                          }
                        >
                          Edit {r.title}
                        </button>
                      ) : null}
                      <ResourceHistory
                        resources={view.workspace.resources.filter((item) => item.id === r.id)}
                      />
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="muted">
                  Build a reading list, record an experiment, link a Mathlib lemma or add a media
                  resource. Each revision retains its author and source version.
                </p>
              )}
            </section>
          </div>
          <aside className="research-sidebar">
            <section className="research-section">
              <h2>Repository & access</h2>
              {view.workspace.settings.repository ? (
                <p>
                  <ExternalLink href={view.workspace.settings.repository}>
                    Open GitHub repository
                  </ExternalLink>
                </p>
              ) : (
                <p className="muted">
                  Connect a repository URL to keep your source and exported research in one place.
                </p>
              )}
              <p className="small">
                NyxID sign-in identifies your Mathesis account. GitHub permissions are managed
                separately in the repository’s settings.
              </p>
              <ul className="small">
                <li>Use a private repository for unpublished work.</li>
                <li>
                  In a public repository, keep direct write access with maintainers and review
                  outside changes through pull requests.
                </li>
                <li>Protect the default branch and require review before merging.</li>
              </ul>
              <p className="hint">
                A public repository can be read and forked. Private material belongs in a private
                repository. Saving a URL here does not grant GitHub access or sync files.
              </p>
              {view.can_manage ? <AccessForm view={view} onChange={onChange} /> : null}
            </section>
            <section className="research-section">
              <h2>Source binding</h2>
              <p>
                Version {view.version} · statements revision {view.claims_revision}
              </p>
              <code className="evidence-hash">SHA-256 {view.source_sha256}</code>
              <p className="hint">
                Exports retain the original resource history and source fingerprints. The private
                dossier also includes manuscript archives and available author-safe review results.
              </p>
            </section>
            {person ? (
              <p className="small">
                Your member ID: <code>{person.id}</code>
              </p>
            ) : null}
          </aside>
        </div>
      </article>
    </MacrosProvider>
  );
}

function ResourceForm({
  submission,
  initial,
  onSaved,
  onCancel,
}: {
  submission: string;
  initial: ResearchResourceInput;
  onSaved: (v: ResearchView) => void;
  onCancel: () => void;
}) {
  const api = useApi();
  const [input, setInput] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  async function save(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      onSaved(await api.saveResearchResource(submission, input));
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  return (
    <form
      className="tool-form"
      aria-label="Research resource"
      onSubmit={(event) => void save(event)}
    >
      <Field label="Resource type" htmlFor="resource-kind">
        <select
          id="resource-kind"
          value={input.kind}
          onChange={(e) =>
            setInput({ ...input, kind: e.target.value as ResearchResourceInput['kind'] })
          }
        >
          {['literature', 'note', 'formalization', 'media', 'data'].map((kind) => (
            <option key={kind}>{kind}</option>
          ))}
        </select>
      </Field>
      <Field label="Resource title" htmlFor="resource-title">
        <input
          id="resource-title"
          required
          maxLength={1000}
          value={input.title}
          onChange={(e) => setInput({ ...input, title: e.target.value })}
        />
      </Field>
      <Field
        label="Notes"
        htmlFor="resource-body"
        hint="Markdown, links and $TeX$ math are supported. Explain relevance, assumptions and what to try next."
      >
        <textarea
          id="resource-body"
          rows={6}
          required
          maxLength={20000}
          value={input.body}
          onChange={(e) => setInput({ ...input, body: e.target.value })}
        />
      </Field>
      {input.body ? (
        <div className="typed-statement-preview" aria-label="Resource preview">
          <Markdown text={input.body} />
        </div>
      ) : null}
      <Field label="Resource URL (optional)" htmlFor="resource-url">
        <input
          id="resource-url"
          type="url"
          value={input.url ?? ''}
          onChange={(e) => setInput({ ...input, url: e.target.value || null })}
        />
      </Field>
      <p className="hint">
        Everyone invited to this workspace can read this resource and its revision history.
      </p>
      <div className="button-row">
        <button className="button" disabled={busy}>
          {busy ? 'Saving…' : 'Save resource'}
        </button>
        <button type="button" className="button button-quiet" onClick={onCancel}>
          Cancel
        </button>
      </div>
      <InlineError error={error} />
    </form>
  );
}

function AccessForm({
  view,
  onChange,
}: {
  view: ResearchView;
  onChange: (v: ResearchView) => void;
}) {
  const api = useApi();
  const [settings, setSettings] = useState<ResearchSettings>(view.workspace.settings);
  // Keep the version read with these settings; background refresh must not
  // silently overwrite a concurrent membership change.
  const [expectedRevision, setExpectedRevision] = useState(view.revision);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const [saved, setSaved] = useState(false);
  const change = (next: ResearchSettings) => {
    setSettings(next);
    setSaved(false);
  };
  async function save(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const updated = await api.setResearchSettings(view.submission, expectedRevision, settings);
      onChange(updated);
      setExpectedRevision(updated.revision);
      setSaved(true);
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  return (
    <form className="form" aria-label="Workspace access" onSubmit={(event) => void save(event)}>
      <Field label="GitHub repository URL" htmlFor="research-repository">
        <input
          id="research-repository"
          type="url"
          placeholder="https://github.com/owner/repository"
          value={settings.repository ?? ''}
          onChange={(e) => change({ ...settings, repository: e.target.value || null })}
        />
      </Field>
      <p className="hint">
        Invite an existing Mathesis member by their account ID. Share this page’s URL with them.
        Workspace roles apply to shared resources.
      </p>
      {settings.members.map((m, i) => (
        <div className="research-member" key={i}>
          <Field label={`Member ${i + 1} account ID`} htmlFor={`member-${i}`}>
            <input
              id={`member-${i}`}
              required
              value={m.person}
              onChange={(e) =>
                change({
                  ...settings,
                  members: settings.members.map((item, n) =>
                    n === i ? { ...item, person: e.target.value } : item,
                  ),
                })
              }
            />
          </Field>
          <Field label={`Member ${i + 1} role`} htmlFor={`member-role-${i}`}>
            <select
              id={`member-role-${i}`}
              value={m.role}
              onChange={(e) =>
                change({
                  ...settings,
                  members: settings.members.map((item, n) =>
                    n === i ? { ...item, role: e.target.value as ResearchMember['role'] } : item,
                  ),
                })
              }
            >
              <option value="viewer">Viewer</option>
              <option value="contributor">Contributor · own resources</option>
              <option value="editor">Editor · all resources</option>
            </select>
          </Field>
          <button
            type="button"
            className="button button-quiet button-small"
            onClick={() =>
              change({ ...settings, members: settings.members.filter((_, n) => n !== i) })
            }
          >
            Remove member {i + 1}
          </button>
        </div>
      ))}
      <button
        type="button"
        className="button button-quiet"
        disabled={settings.members.length >= 50}
        onClick={() =>
          change({ ...settings, members: [...settings.members, { person: '', role: 'viewer' }] })
        }
      >
        Add member
      </button>
      <button className="button" disabled={busy}>
        {busy ? 'Saving…' : 'Save access settings'}
      </button>
      {saved ? <p role="status">Access settings saved.</p> : null}
      <InlineError error={error} />
      {error ? (
        <button
          type="button"
          className="button button-quiet"
          onClick={() => {
            setSettings(view.workspace.settings);
            setExpectedRevision(view.revision);
            setError(null);
          }}
        >
          Load current settings
        </button>
      ) : null}
    </form>
  );
}

function ResourceHistory({ resources }: { resources: ResearchResource[] }) {
  if (resources.length < 2) return null;
  return (
    <details>
      <summary>Revision history ({resources.length})</summary>
      {[...resources].reverse().map((r) => (
        <div key={r.revision}>
          <p className="small">
            Revision {r.revision} · {r.updated_by} · source v{r.version} · <DateText iso={r.at} />
          </p>
          <strong>{r.title}</strong>
          <Markdown text={r.body} />
          {r.url ? <p>{r.url}</p> : null}
        </div>
      ))}
    </details>
  );
}

function ReviewLibrary({
  view,
  onShare,
}: {
  view: ResearchView;
  onShare?: (input: ResearchResourceInput) => void;
}) {
  const rounds = view.review?.review.rounds ?? [];
  const entries = rounds.flatMap((round) => {
    const report = round.referee.state.state === 'done' ? round.referee.state.result : undefined;
    const audit = round.audit?.state.state === 'done' ? round.audit.state.result : undefined;
    const claims = audit?.claims ?? report?.claims ?? [];
    return claims.flatMap((claim) => {
      const works = [
        ...new Set([
          ...(claim.conjecture?.named_works ?? []),
          ...(claim.known ? [claim.known] : []),
        ]),
      ];
      return [
        ...works.map((body, i) => ({
          id: `review-${round.number}-${claim.claim}-${i}`,
          kind: 'literature' as const,
          body,
          round: round.number,
          version: round.version,
          claim: claim.claim,
        })),
        ...(claim.conjecture?.suggestions ?? []).map((body, i) => ({
          id: `plan-${round.number}-${claim.claim}-${i}`,
          kind: 'note' as const,
          body,
          round: round.number,
          version: round.version,
          claim: claim.claim,
        })),
      ];
    });
  });
  return (
    <Fold
      id="research-review-library"
      title="Literature & next steps from automatic review"
      hint={entries.length}
    >
      <p className="hint">
        Reported opened sources from completed review rounds. These remain private until an author
        explicitly saves a selected item to the team library. A reported citation is not
        independently authenticated.
      </p>
      {entries.length ? (
        <ul className="entry-list">
          {entries.map((entry) => (
            <li key={entry.id}>
              <p className="small muted">
                Round {entry.round} · source v{entry.version} · {entry.claim}
              </p>
              <Markdown text={entry.body} />
              {onShare ? (
                <button
                  className="button button-quiet button-small"
                  onClick={() =>
                    onShare({
                      id: crypto.randomUUID(),
                      kind: entry.kind,
                      title: `${entry.kind === 'literature' ? 'Related work' : 'Research next steps'} for ${entry.claim}`,
                      body: `${entry.body}\n\nReported by automatic review, round ${entry.round}, source version ${entry.version}.`,
                      url: null,
                      expected_revision: 0,
                    })
                  }
                >
                  Prepare for team library
                </button>
              ) : null}
            </li>
          ))}
        </ul>
      ) : (
        <p className="muted">Reported literature will appear here as review results arrive.</p>
      )}
      <a href={`/api/v1/submissions/${encodeURIComponent(view.submission)}/review.md`}>
        Download complete private review
      </a>
    </Fold>
  );
}
