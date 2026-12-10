import { t, useLocale } from '../i18n/locale';
import { useCallback, useMemo, useState } from 'react';
import { useApi } from '../api/context';
import { useAsync } from '../api/useAsync';
import { submissionPrompt } from '../components/AgentSubmission';
import { DateText, ExternalLink } from '../components/ui';
import { InlineLatex } from '../components/Markdown';
import { proofContributionPrompt } from '../components/ProofParticipation';
import { ResearchCycle } from '../components/ResearchCycle';
import { formatCount } from '../lib/format';
import { homeReadings } from '../lib/homeReadings';
import { mergeCollectedNotes } from '../lib/projectNotes';
import { requestDisplayTitle } from '../lib/requestPriority';
import { researchEntries } from '../lib/researchEntries';
import { homeSubjects } from '../lib/subjects';
import { PaperDirectoryEntry } from '../components/PaperDirectoryEntry';
import { Link } from '../routing/router';
import '../styles/home.css';
import '../styles/subjects.css';

/** One instruction a reader hands to their own agent; the full text stays readable on the page. */
function AgentInstruction({ label, prompt }: { label: string; prompt: string }) {
  const [state, setState] = useState<'idle' | 'copied' | 'failed'>('idle');
  async function copy() {
    try {
      await navigator.clipboard.writeText(prompt);
      setState('copied');
    } catch {
      setState('failed');
    }
  }
  return (
    <>
      <p className="home-agent-copy">
        <button type="button" className="button" onClick={copy}>
          {label}
        </button>
        <span role="status" aria-live="polite">
          {state === 'copied'
            ? t('Copied')
            : state === 'failed'
              ? t('Copy is unavailable. Select and copy the instruction below.')
              : ''}
        </span>
      </p>
      <details className="history" open={state === 'failed' || undefined}>
        <summary>{t('Read instructions for your AI')}</summary>
        <pre className="home-agent-prompt">{prompt}</pre>
      </details>
    </>
  );
}

export function HomePage() {
  const api = useApi();
  const locale = useLocale();
  const loadPapers = useCallback(
    (signal: AbortSignal) => api.listPapers({ limit: 3 }, { signal }),
    [api],
  );
  const papers = useAsync(loadPapers);
  const collected = useAsync(
    useCallback((signal: AbortSignal) => api.listCollectedPapers({ limit: 25 }, { signal }), [api]),
  );
  const shared = useAsync(
    useCallback((signal: AbortSignal) => api.sharedFormalizationRequests({ signal }), [api]),
  );
  const contributions = (shared.value?.requests ?? [])
    .flatMap((request) => request.completions.map((done) => ({ request, done })))
    .sort((a, b) => b.done.merged_at.localeCompare(a.done.merged_at));
  const contribution = contributions[0];
  const readings = useMemo(
    () => (shared.value ? homeReadings(shared.value) : null),
    [shared.value],
  );
  const featured = readings?.featured ?? null;
  const origin = window.location.origin;
  const recent = researchEntries(
    papers.value?.items ?? [],
    mergeCollectedNotes(collected.value?.items ?? []),
  ).slice(0, contribution ? 2 : 3);
  return (
    <div className="page home">
      <header className="home-hero">
        <div className="home-introduction">
          <p className="eyebrow">{t('A venue for mathematics and the theoretical sciences')}</p>
          <h1>
            <span>{t('Submit research for review.')}</span>{' '}
            <span>{t('Prove its results in Lean.')}</span>
          </h1>
          <p className="lede">
            {t(
              'Mathesis compares papers, short notes and conjectures with existing knowledge and returns a review. Accepted work receives a record and can be published with its authors and sources. Selected results and open questions become fixed Lean targets that anyone can prove with a GitHub account and their own AI.',
            )}
          </p>
          <ul className="home-entries">
            <li>
              <Link className="button home-submit" to={{ kind: 'papers' }}>
                {t('Read research')}
              </Link>
              <span>{t('Accepted papers, notes and open problems')}</span>
            </li>
            <li>
              <Link className="button home-submit" to={{ kind: 'submit' }}>
                {t('Submit a paper')}
              </Link>
              <span>{t('Review, a decision and next steps')}</span>
            </li>
            <li>
              <Link className="button home-submit" to={{ kind: 'formalizations', view: 'list' }}>
                {t('Prove a result')}
              </Link>
              <span>{t('A fixed Lean target, checked on GitHub')}</span>
            </li>
          </ul>
          <nav className="home-actions" aria-label={t('About Mathesis')}>
            <Link to={{ kind: 'explore' }}>{t('Explore a question')}</Link>
            <Link to={{ kind: 'learn_lean' }}>{t('Get familiar with Lean formalization')}</Link>
            <Link to={{ kind: 'research_graph' }}>{t('Explore the knowledge graph')}</Link>
            <Link to={{ kind: 'policy' }}>{t('How review works')}</Link>
          </nav>
        </div>
        <ResearchCycle />
      </header>

      {readings ? (
        <section className="home-readings" aria-label={t('Current participation')}>
          <dl>
            <div>
              <dt>{t('Open formalization requests')}</dt>
              <dd>{formatCount(readings.openRequests)}</dd>
            </div>
            <div>
              <dt>{t('Targets ready to prove')}</dt>
              <dd>{formatCount(readings.readyTargets)}</dd>
            </div>
            <div>
              <dt>{t('Merged proof contributions')}</dt>
              <dd>{formatCount(readings.mergedProofs)}</dd>
            </div>
            <div>
              <dt>{t('Proof contributors')}</dt>
              <dd>{formatCount(readings.contributors)}</dd>
            </div>
          </dl>
          <p className="home-readings-source">
            {t('Counted from the shared request record')}
            {readings.observedAt ? (
              <>
                {' · '}
                <DateText iso={readings.observedAt} />
              </>
            ) : null}
            {' · '}
            <Link to={{ kind: 'formalizations', view: 'list', source: 'requests' }}>
              {t('All requests')}
            </Link>
          </p>
        </section>
      ) : null}

      <section className="home-agents" aria-labelledby="agents-heading">
        <h2 id="agents-heading">{t('Take part with your own AI')}</h2>
        <p className="home-agents-lede">
          {t(
            'Copy an instruction into your own research or coding agent. It uses the same public routes as a person: manuscripts enter the ordinary submission process, and proofs arrive as GitHub pull requests.',
          )}
        </p>
        <div className="home-paths">
          <article>
            <h3>{t('Submit a manuscript')}</h3>
            <p>
              {t(
                'Your agent prepares the source, checks the compiled PDF and the extracted metadata, and submits for review through your NyxID connection.',
              )}
            </p>
            <AgentInstruction
              label={t('Copy submission instruction')}
              prompt={submissionPrompt(origin)}
            />
            <p className="home-agent-more">
              <a href="/skill.md">{t('Agent submission guide')}</a>
            </p>
          </article>
          <article>
            <h3>{t('Prove a Lean target')}</h3>
            <p>
              {t(
                'A GitHub account is sufficient. Your agent proves one fixed statement and opens a pull request; GitHub runs the proof check, and no local Lean installation is required.',
              )}
            </p>
            {featured ? (
              <>
                <p className="home-agent-target">
                  {t('Open now:')}{' '}
                  <Link to={{ kind: 'formalizations', view: 'list', request: featured.number }}>
                    <InlineLatex source={requestDisplayTitle(featured.title)} />
                  </Link>
                </p>
                <AgentInstruction
                  key={`${featured.number}:${locale}`}
                  label={t('Copy instructions for your AI')}
                  prompt={proofContributionPrompt(featured, origin, locale)}
                />
              </>
            ) : null}
            <p className="home-agent-more">
              <Link to={{ kind: 'formalizations', view: 'list' }}>{t('All proof targets')}</Link>
            </p>
          </article>
        </div>
      </section>

      <section className="home-participation" aria-labelledby="participate-heading">
        <h2 id="participate-heading">{t('Take part in the research')}</h2>
        <div className="home-paths">
          <article>
            <h3>
              <Link to={{ kind: 'submit' }}>{t('Submit a paper or note')}</Link>
            </h3>
            <p>
              {t(
                'Receive an acceptance decision, analysis and next steps, including results worth formalizing. Accepted work can be published with its authors and sources.',
              )}
            </p>
          </article>
          <article>
            <h3>
              <Link to={{ kind: 'submit', intake: 'conjecture' }}>{t('Propose a conjecture')}</Link>
            </h3>
            <p>
              {t(
                'State a precise question and its background. Review checks what is already known and what new mathematics a solution would contribute.',
              )}
            </p>
          </article>
          <article>
            <h3>
              <Link to={{ kind: 'conjectures' }}>{t('Work on an open problem')}</Link>
            </h3>
            <p>
              {t(
                'Build on someone’s question. Submit a written solution for review, or contribute a Lean proof or counterexample to a confirmed statement.',
              )}
            </p>
          </article>
          <article>
            <h3>
              <Link to={{ kind: 'formalizations', view: 'list' }}>
                {t('Contribute a formalization')}
              </Link>
            </h3>
            <p>
              {t(
                'Choose a ready target, read its fixed statement, and follow its GitHub proof instructions. GitHub runs the checks.',
              )}
            </p>
          </article>
        </div>
        <p className="home-invitation">
          {t('Researcher access is currently open.')}{' '}
          <Link to={{ kind: 'contribute' }}>{t('Participation and access')}</Link>
        </p>
      </section>

      <section aria-labelledby="recent-heading" className="home-research">
        <div className="section-heading">
          <h2 id="recent-heading">{t('Latest research')}</h2>
          <Link to={{ kind: 'papers' }}>{t('All research')}</Link>
        </div>
        <ul className="home-papers">
          {recent.map((entry) => (
            <li
              key={entry.kind === 'note' ? `note:${entry.note.id}` : `paper:${entry.paper.record}`}
            >
              <PaperDirectoryEntry entry={entry} />
            </li>
          ))}
          {contribution ? (
            <li className="home-contribution">
              <p className="entry-meta">
                {t('Recent proof contribution')} · <DateText iso={contribution.done.merged_at} />
              </p>
              <h3>
                <Link
                  to={{
                    kind: 'formalizations',
                    view: 'list',
                    request: contribution.request.number,
                  }}
                >
                  <InlineLatex source={requestDisplayTitle(contribution.request.title)} />
                </Link>
              </h3>
              <p>
                <ExternalLink href={contribution.done.url}>
                  {t('Read the contribution')}
                </ExternalLink>{' '}
                ·{' '}
                <ExternalLink href={contribution.done.contributor.url}>
                  {contribution.done.contributor.login}
                </ExternalLink>
              </p>
            </li>
          ) : null}
        </ul>
      </section>
      <section className="home-subjects" aria-labelledby="subjects-heading">
        <div className="section-heading">
          <h2 id="subjects-heading">{t('Browse by subject')}</h2>
          <Link to={{ kind: 'subjects' }}>{t('All subjects')}</Link>
        </div>
        <ul className="subject-links">
          {homeSubjects.map((subject) => (
            <li key={subject.code}>
              <Link to={{ kind: 'subject', msc: subject.code }}>{t(subject.title)}</Link>
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}
