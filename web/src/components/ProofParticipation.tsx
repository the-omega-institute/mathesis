import { useState } from 'react';
import type { SharedFormalizationRequest } from '../api/types';
import { t } from '../i18n/locale';
import { ExternalLink } from './ui';

const REPOSITORY = 'https://github.com/mathesis-papers/contribute';

export function proofContributionPrompt(row: SharedFormalizationRequest, origin: string): string {
  const target = row.contribution_target!;
  return `Help me contribute a Lean proof for Mathesis request #${row.number}: ${origin}/formalizations?view=list&request=${row.number}.
Read ${origin}/formalize.md and ${REPOSITORY}/blob/${target.revision}/CONTRIBUTING.md.
Use the fixed target ${target.id} at revision ${target.revision}: ${REPOSITORY}/blob/${target.revision}/targets/${target.id}/Target.lean.
Read its complete statement, definitions, hypotheses, mathematical source and scope in targets.json at that revision. Mathematical source: ${target.source_url}.
Check the current request ${row.url} and protected repository main before starting; stop if this target is no longer available or already has an accepted Solution. Coordinate with existing claimants; otherwise post /claim using my GitHub connection.
Fork mathesis-papers/contribute and change only proofs/${target.id}/Solution.lean and, if needed, proofs/${target.id}/Modules/**/*.lean. Import Target and prove theorem wishpool_solution : wishpool_target_prop. A refutation uses wishpool_disproof : ¬ wishpool_target_prop. Preserve the fixed statement, environment, checks, licenses and prior credit.
Open one PR against mathesis-papers/contribute:main, linking ${row.url}. Read the actual CI result and correct failures in the same PR. Do not claim success without the independent verification receipt. Report the request, PR and actual verification outcome; shared-library admission is a separate step. If incomplete, explain the remaining mathematical gap and release the claim with /unclaim.`;
}

/** The same fixed-target contribution route for a person or their coding agent. */
export function ProofParticipation({ row }: { row: SharedFormalizationRequest }) {
  const target = row.contribution_target!;
  const [copyState, setCopyState] = useState<'idle' | 'copied' | 'failed'>('idle');
  const path = `proofs/${target.id}/Solution.lean`;
  const starter =
    'import Target\n\ntheorem wishpool_solution : wishpool_target_prop := by\n  -- Write your proof here.\n';
  const create = new URL(`${REPOSITORY}/new/main`);
  create.searchParams.set('filename', path);
  create.searchParams.set('value', starter);
  const prompt = proofContributionPrompt(row, window.location.origin);
  async function copyPrompt() {
    try {
      await navigator.clipboard.writeText(prompt);
      setCopyState('copied');
    } catch {
      setCopyState('failed');
    }
  }
  return (
    <section className="proof-participation" aria-labelledby={`participate-${row.number}`}>
      <h3 id={`participate-${row.number}`}>{t('How to contribute this proof')}</h3>
      <p>
        <ExternalLink href={`${row.url}#new_comment_field`}>
          {t(row.claimants.length ? 'Coordinate with the contributors' : 'Claim this target')}
        </ExternalLink>
        {' — '}
        {row.claimants.length ? (
          t('Someone is working on this target. Discuss how to help before starting another proof.')
        ) : (
          <>
            {t('Post')} <code>/claim</code> {t('to let others know you are working on it.')}
          </>
        )}
      </p>
      <div className="proof-participation-actions">
        <a href={create.href} className="button" target="_blank" rel="noopener noreferrer">
          {t('Write a proof on GitHub')}
        </a>
      </div>
      <p role="status">
        {copyState === 'failed'
          ? t('Copy is unavailable. Select and copy the instruction below.')
          : ''}
      </p>
      <details className="proof-submission-guide">
        <summary>{t('Proof submission steps')}</summary>
        <p>
          {t(
            'You need a GitHub account. You can write the proof in your browser; installing Lean locally is optional.',
          )}
        </p>
        <ol className="proof-participation-steps">
          <li>
            <strong>{t('Write the Lean proof')}</strong>
            <p>
              {t(
                '“Write a proof on GitHub” opens the correct file. Fork the repository when prompted, then replace the comment with your proof.',
              )}
            </p>
            <p>
              <code>{path}</code>
            </p>
            <details>
              <summary>{t('Proof starter code')}</summary>
              <pre className="lean-source">
                <code>{starter}</code>
              </pre>
            </details>
          </li>
          <li>
            <strong>{t('Open a pull request')}</strong>
            <p>
              {t('Save your changes and open a pull request to')}{' '}
              <code>mathesis-papers/contribute:main</code>.{' '}
              {t('Include the task link. Change only this target’s proof and helper files.')}
            </p>
            <p>
              {t(
                'The checks run automatically. Open the PR’s checks to see the result; if a proof fails, read the Lean error and update the same PR.',
              )}
            </p>
          </li>
        </ol>
        <p className="proof-participation-outcome">
          {t(
            'Your proof and authorship are preserved after verification. Once admitted to the shared library, it appears in the knowledge graph and eligible contributions enter the leaderboard.',
          )}
        </p>
        <p className="small">
          <ExternalLink href={`${REPOSITORY}/blob/${target.revision}/CONTRIBUTING.md`}>
            {t('Contribution guide')}
          </ExternalLink>
          {' · '}
          <ExternalLink href={`${REPOSITORY}/tree/${target.revision}/targets/${target.id}`}>
            {t('Target files')}
          </ExternalLink>
        </p>
      </details>
      <details className="proof-agent-guide" open={copyState === 'failed' || undefined}>
        <summary>{t('Let your agent work on this target')}</summary>
        <p>{t('Give this instruction to your coding agent with access to your GitHub account.')}</p>
        <button type="button" className="text-button" onClick={copyPrompt}>
          {t(copyState === 'copied' ? 'Copied' : 'Copy instructions for this target')}
        </button>
        <pre className="community-agent-prompt">{prompt}</pre>
      </details>
    </section>
  );
}
