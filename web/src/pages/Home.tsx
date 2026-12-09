import { t } from '../i18n/locale';
import { useCallback } from 'react';
import { useApi } from '../api/context';
import { useAsync } from '../api/useAsync';
import { DateText, ExternalLink } from '../components/ui';
import { InlineLatex } from '../components/Markdown';
import { ResearchCycle } from '../components/ResearchCycle';
import { mergeCollectedNotes } from '../lib/projectNotes';
import { researchEntries } from '../lib/researchEntries';
import { homeSubjects } from '../lib/subjects';
import { PaperDirectoryEntry } from '../components/PaperDirectoryEntry';
import { Link } from '../routing/router';
import '../styles/home.css';
import '../styles/subjects.css';

export function HomePage() {
  const api = useApi();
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
  const recent = researchEntries(
    papers.value?.items ?? [],
    mergeCollectedNotes(collected.value?.items ?? []),
  ).slice(0, contribution ? 2 : 3);
  return (
    <div className="page home">
      <header className="home-hero">
        <div className="home-introduction">
          <p className="eyebrow">{t('Human questions. Shared mathematical knowledge.')}</p>
          <h1>{t('Mathematics and theoretical science, carried forward.')}</h1>
          <p className="lede">
            {t(
              'Bring a paper, a short note or a conjecture in mathematics and the theoretical sciences. Receive research review, or choose a precise result and contribute a Lean proof with your own GitHub account.',
            )}
          </p>
          <p className="home-primary-action">
            <Link className="button home-submit" to={{ kind: 'explore' }}>
              {t('Explore a question')}
            </Link>{' '}
            <Link className="button home-submit" to={{ kind: 'submit' }}>
              {t('Submit a paper')}
            </Link>
          </p>
          <p className="home-reading">
            {t(
              'Papers and written conjectures are compared with existing knowledge. Accepted work receives credit and a path toward formalization; reusable Lean proofs become foundations for what comes next.',
            )}
          </p>
          <nav className="home-actions" aria-label={t('About Mathesis')}>
            <Link to={{ kind: 'learn_lean' }}>{t('Get familiar with Lean formalization')}</Link>
            <Link to={{ kind: 'research_graph' }}>{t('Explore the knowledge graph')}</Link>
            <Link to={{ kind: 'policy' }}>{t('How review works')}</Link>
            <a href="/skill.md">{t('Agent submission guide')}</a>
          </nav>
        </div>
        <ResearchCycle />
      </header>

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
                  <InlineLatex source={contribution.request.title} />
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
