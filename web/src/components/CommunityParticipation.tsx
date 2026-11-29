import { useCallback, useState } from 'react';
import { t } from '../i18n/locale';
import { Link } from '../routing/router';
import { useApi } from '../api/context';
import { useAsync } from '../api/useAsync';
import { InlineLatex } from './Markdown';
import { ExternalLink } from './ui';

export function formalizationPrompt(origin: string): string {
  return `Help me contribute a Lean formalization to Mathesis at ${origin}. Read ${origin}/formalize.md, then choose one open, unclaimed request with a contribution_target from ${origin}/api/v1/formalization-requests. Read its fixed complete statement, definitions, hypotheses, sources and scope. Use my existing GitHub connection to claim the shared request and open one proof PR in mathesis-papers/contribute. Change only that target's solution and helpers; preserve the target, dependencies and checks. Use the pinned Lean environment. Preserve authorship and licenses. Return the request link, proof contribution and actual verification results. A passing proof check and admission to the shared library are separate. If no ready target is available or the proof remains incomplete, explain the exact remaining gap.`;
}

export function CommunityParticipation({ pending = false }: { pending?: boolean }) {
  const api = useApi();
  const examples = useAsync(
    useCallback((signal: AbortSignal) => api.sharedFormalizationRequests({ signal }), [api]),
  );
  const submitted = (examples.value?.requests ?? [])
    .filter(
      (row) =>
        ['open', 'claimed'].includes(row.state) &&
        row.completions.length === 0 &&
        !row.contribution_target &&
        row.curated_target?.state === 'proof_submitted' &&
        row.curated_target.source_digest === row.source_digest &&
        /^https:\/\/github\.com\/mathesis-papers\/contribute\/blob\/[a-f0-9]{40}\/proofs\/[^/]+\/Solution\.lean$/.test(
          row.lean_source ?? '',
        ),
    )
    .slice(0, 2);
  const [copied, setCopied] = useState(false);
  const prompt = formalizationPrompt(window.location.origin);
  return (
    <section className="community-participation" aria-labelledby="community-invitation">
      <header>
        <h2 id="community-invitation">
          {t(pending ? 'Take part in the research' : 'Start a contribution')}
        </h2>
        <p className="community-introduction">
          {t(
            pending
              ? 'Help formalize a result, share a conjecture, or work on an open problem.'
              : 'This leaderboard has no eligible completed contributions yet. Choose a ready proof target, share a conjecture, or work on an open problem. Verification, library admission and leaderboard eligibility are separate steps.',
          )}
        </p>
      </header>
      <div className="community-paths">
        <section>
          <h3>{t('Help formalize a result')}</h3>
          <p>
            {t(
              'Turn a mathematical argument into a proof that Lean can check. Choose a target and work on it yourself or with your agent.',
            )}
          </p>
          <Link to={{ kind: 'formalizations', view: 'list' }}>
            {t('Explore formalization targets')}
          </Link>
        </section>
        <section>
          <h3>{t('Propose a conjecture')}</h3>
          <p>
            {t(
              'Share a precise question and the ideas behind it. Give others a new problem to explore.',
            )}
          </p>
          <Link to={{ kind: 'submit', intake: 'conjecture' }}>{t('Submit your conjecture')}</Link>
        </section>
        <section>
          <h3>{t('Work on an open problem')}</h3>
          <p>
            {t(
              'Find a conjecture that interests you and contribute a proof, a counterexample, or a useful step toward a solution.',
            )}
          </p>
          <Link to={{ kind: 'conjectures' }}>{t('Explore open conjectures')}</Link>
        </section>
      </div>
      {submitted.length ? (
        <section>
          <h3>{t('Proof examples awaiting library review')}</h3>
          <p>
            {t(
              'Read submitted proof sources to learn the route. They are not open proof targets or leaderboard entries.',
            )}
          </p>
          <ul>
            {submitted.map((row) => (
              <li key={row.number}>
                <Link to={{ kind: 'formalizations', view: 'list', request: row.number }}>
                  <InlineLatex source={row.title} />
                </Link>
                {' · '}
                <ExternalLink href={row.lean_source!}>
                  {t('Read the contributed proof')}
                </ExternalLink>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
      <details className="community-agent-guide">
        <summary>{t('Let your agent contribute')}</summary>
        <p>
          {t(
            'Give this instruction to your coding or research agent. It can find a target, prepare a Lean proof and submit its contribution using your GitHub connection.',
          )}
        </p>
        <pre className="community-agent-prompt">{prompt}</pre>
        <div className="community-agent-actions">
          <button
            type="button"
            className="text-button"
            onClick={() => {
              void navigator.clipboard?.writeText(prompt).then(
                () => setCopied(true),
                () => setCopied(false),
              );
            }}
          >
            {t(copied ? 'Copied' : 'Copy agent instruction')}
          </button>
          <a href="/formalize.md">{t('Read the formalization guide')}</a>
        </div>
      </details>
    </section>
  );
}
