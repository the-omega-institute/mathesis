import { useCallback, useRef, useState } from 'react';
import { errorMessage } from '../api/client';
import { useApi } from '../api/context';
import type { RequestDiscussionComment, SharedFormalizationRequest } from '../api/types';
import { useAsync } from '../api/useAsync';
import { useSession } from '../auth/session';
import { t } from '../i18n/locale';
import { Link } from '../routing/router';
import { Markdown } from './Markdown';
import { Async, DateText, ExternalLink } from './ui';

// Keep mixed mathematical comments, even when they contain an operation line.
export function commandOnly(body: string): boolean {
  const lines = body
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  return (
    lines.length > 0 && lines.every((line) => ['/claim', '/unclaim', '/release'].includes(line))
  );
}

export function RequestDiscussion({ row }: { row: SharedFormalizationRequest }) {
  const api = useApi();
  const { person, signIn } = useSession();
  const comments = useAsync(
    useCallback(
      (signal: AbortSignal) => api.requestDiscussion(row.number, undefined, { signal }),
      [api, row.number],
    ),
  );
  const [extra, setExtra] = useState<RequestDiscussionComment[]>([]);
  const [before, setBefore] = useState<string | null | undefined>(undefined);
  const [body, setBody] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [posted, setPosted] = useState(false);
  const retry = useRef<{ nonce: string; body: string } | null>(null);
  const imported = (row.comments ?? []).filter((c) => !commandOnly(c.body));
  const post = async () => {
    if (busy) return;
    const text = body.trim();
    if (!text || new TextEncoder().encode(text).length > 20000 || commandOnly(text)) {
      setError(t('Write a mathematical comment of 1–20000 UTF-8 bytes.'));
      return;
    }
    if (retry.current?.body !== text) retry.current = { nonce: crypto.randomUUID(), body: text };
    setBusy(true);
    setError('');
    setPosted(false);
    try {
      const comment = await api.postRequestDiscussion(row.number, retry.current);
      setExtra((rows) => [comment, ...rows.filter((r) => r.id !== comment.id)]);
      setBody('');
      retry.current = null;
      setPosted(true);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const older = async (cursor: string) => {
    setBusy(true);
    setError('');
    try {
      const page = await api.requestDiscussion(row.number, cursor);
      setExtra((rows) => [...rows, ...page.items]);
      setBefore(page.next_before);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <section
      id={`request-discussion-${row.number}`}
      className="formalization-request-discussion"
      aria-label={t('Discussion')}
    >
      <h3>{t('Discussion')}</h3>
      <p>{t('Share a mathematical question, argument or useful reference.')}</p>
      <Async state={comments.state} onRetry={comments.reload}>
        {(page) => {
          const local = [...new Map([...extra, ...page.items].map((c) => [c.id, c])).values()].sort(
            (a, b) => a.id.localeCompare(b.id),
          );
          const cursor = before === undefined ? page.next_before : before;
          return (
            <>
              {!local.length && !imported.length ? (
                <p>{t('No mathematical comments yet. Start the discussion.')}</p>
              ) : null}
              <details open>
                <summary>
                  {t('Discussion')} ({local.length + imported.length}
                  {cursor ? '+' : ''})
                </summary>
                {imported.map((c) => (
                  <article key={`github:${c.id}`} className="formalization-request-comment">
                    <p className="entry-meta">
                      <ExternalLink href={c.author.url}>{c.author.login}</ExternalLink>
                      {' · GitHub · '}
                      <DateText iso={c.created_at} withTime />
                    </p>
                    <Markdown text={c.body} skipHtml />
                  </article>
                ))}
                {local.map((c) => (
                  <article key={c.id} className="formalization-request-comment">
                    <p className="entry-meta">
                      <Link to={{ kind: 'entrant', id: c.author.person }}>
                        {c.author.display_name}
                      </Link>
                      {' · Mathesis · '}
                      <DateText iso={c.created_at} withTime />
                    </p>
                    <Markdown text={c.body} skipHtml />
                  </article>
                ))}
              </details>
              {cursor ? (
                <button type="button" disabled={busy} onClick={() => void older(cursor)}>
                  {t('Older comments')}
                </button>
              ) : null}
            </>
          );
        }}
      </Async>
      {person ? (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void post();
          }}
        >
          <label>
            {t('Your mathematical comment')}
            <textarea
              value={body}
              maxLength={20000}
              disabled={busy}
              onChange={(e) => {
                setBody(e.target.value);
                setPosted(false);
              }}
            />
          </label>
          <p className="small muted">
            {t('Markdown and LaTeX supported. Your Mathesis profile is shown with your comment.')}
          </p>
          <button type="submit" disabled={busy || !body.trim()}>
            {t(busy ? 'Posting…' : 'Post comment')}
          </button>
        </form>
      ) : (
        <button type="button" onClick={() => signIn()}>
          {t('Sign in to join the discussion')}
        </button>
      )}
      {error ? <p role="alert">{error}</p> : null}
      {posted ? <p role="status">{t('Comment posted.')}</p> : null}
    </section>
  );
}
