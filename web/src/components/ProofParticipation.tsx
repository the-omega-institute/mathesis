import { useState } from 'react';
import type { PaperProofTarget, SharedFormalizationRequest } from '../api/types';
import { t, useLocale } from '../i18n/locale';
import { ExternalLink } from './ui';

const REPOSITORY = 'https://github.com/mathesis-papers/contribute';

function paperBranch(target: PaperProofTarget): string {
  const tree = `${target.repository_url}/tree/`;
  const workspace = target.contribution_url ?? '';
  return workspace.startsWith(tree) && workspace.endsWith('/lean')
    ? workspace.slice(tree.length, -'/lean'.length)
    : '';
}

function paperProofAction(target: PaperProofTarget): string {
  const branch = paperBranch(target);
  if (!branch) return target.contribution_url!;
  const editor = new URL(`${target.repository_url}/new/${branch}`);
  editor.searchParams.set('filename', target.solution_path!);
  return editor.href;
}

function paperContributionGuide(target: PaperProofTarget): string {
  const branch = paperBranch(target);
  return branch
    ? `${target.repository_url}/blob/${branch}/lean/README.md`
    : target.contribution_url!;
}

function paperContributionPrompt(target: PaperProofTarget, origin: string, locale: string) {
  const branch = paperBranch(target);
  const repository = target.repository_url.replace('https://github.com/', '');
  const guide = paperContributionGuide(target);
  const fixedTarget = target.target_url ?? target.contribution_url;
  const link = `${origin}/formalizations?view=list&target=${encodeURIComponent(target.identity)}`;
  if (locale === 'zh') {
    return `请帮助我完成 Mathesis 论文证明目标：${link}。
阅读 ${guide}、固定命题 ${fixedTarget} 及其完整定义、假设和结论。数学原文：${target.source_url}（${target.source_location}）。
开始前检查论文仓库 ${target.contribution_url}，确认目标仍开放且没有已接纳的证明。Fork ${repository}，仅修改 ${target.solution_path} 及同目录下允许的 Modules/**/*.lean。导入 Target，证明 theorem wishpool_solution : wishpool_target_prop；反证使用 wishpool_disproof : ¬ wishpool_target_prop。不得使用 sorry 或新增公理。保留固定命题、环境、CI、许可证和原始署名。
向 ${repository}${branch ? `:${branch}` : ''} 提交一个仅针对该目标的证明 PR，并附上目标链接。在该论文 PR 的 Checks 中查看 Mathesis paper proof 的实际结果；失败时根据 Lean 错误修改同一个 PR。报告 PR 和实际核验结果，没有原始独立核验凭证时不要声称成功。符合规则的贡献按全站排行榜资格计入；共享库导出可选，无需共享请求登记或认领。`;
  }
  return `Help me contribute a Lean proof for this Mathesis paper target: ${link}.
Read ${guide} and the complete fixed statement, definitions, hypotheses and conclusion at ${fixedTarget}. Mathematical source: ${target.source_url} (${target.source_location}).
Check the current paper workspace ${target.contribution_url} before starting; stop if the target is no longer open or already has an accepted proof. Fork ${repository} and change only ${target.solution_path} and its allowed Modules/**/*.lean helpers. Import Target and prove theorem wishpool_solution : wishpool_target_prop. A refutation uses wishpool_disproof : ¬ wishpool_target_prop. Do not use sorry or add axioms. Preserve the fixed statement, environment, CI, licenses and prior credit.
Open one proof-only PR against ${repository}${branch ? `:${branch}` : ''}, linking the target. Read the actual Mathesis paper proof result in that paper PR's Checks and correct Lean errors in the same PR. Report the PR and actual verification outcome; do not claim success without the original independent verification receipt. Eligible contributions enter the global leaderboard under its eligibility rules. Shared-library export is optional; shared-request registration and claims are not required.`;
}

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
export function ProofParticipation({
  row,
  paperTarget,
}:
  | { row: SharedFormalizationRequest; paperTarget?: never }
  | { row?: never; paperTarget: PaperProofTarget }) {
  const locale = useLocale();
  const target = row?.contribution_target;
  const [copyState, setCopyState] = useState<'idle' | 'copied' | 'failed'>('idle');
  const path = paperTarget ? paperTarget.solution_path! : `proofs/${target!.id}/Solution.lean`;
  const starter =
    'import Target\n\ntheorem wishpool_solution : wishpool_target_prop := by\n  -- Write your proof here.\n';
  const create = new URL(`${REPOSITORY}/new/main`);
  create.searchParams.set('filename', path);
  create.searchParams.set('value', starter);
  const action = paperTarget ? paperProofAction(paperTarget) : create.href;
  const prompt = paperTarget
    ? paperContributionPrompt(paperTarget, window.location.origin, locale)
    : proofContributionPrompt(row!, window.location.origin);
  const id = `participate-${paperTarget?.identity ?? row!.number}`;
  const repository = paperTarget
    ? paperTarget.repository_url.replace('https://github.com/', '')
    : 'mathesis-papers/contribute';
  const branch = paperTarget ? paperBranch(paperTarget) : 'main';
  async function copyPrompt() {
    try {
      await navigator.clipboard.writeText(prompt);
      setCopyState('copied');
    } catch {
      setCopyState('failed');
    }
  }
  return (
    <section className="proof-participation" aria-labelledby={id}>
      <h3 id={id}>{t('How to contribute this proof')}</h3>
      {row ? (
        <p>
          <ExternalLink href={`${row.url}#new_comment_field`}>
            {t(row.claimants.length ? 'Coordinate with the contributors' : 'Claim this target')}
          </ExternalLink>
          {' — '}
          {row.claimants.length ? (
            t(
              'Someone is working on this target. Discuss how to help before starting another proof.',
            )
          ) : (
            <>
              {t('Post')} <code>/claim</code> {t('to let others know you are working on it.')}
            </>
          )}
        </p>
      ) : (
        <p>
          {t(
            'Edit the proof in {repository}, then submit a PR there and read its Mathesis paper proof check.',
            { repository },
          )}{' '}
          <code>{path}</code>
        </p>
      )}
      <div className="proof-participation-actions">
        <a href={action} className="button" target="_blank" rel="noopener noreferrer">
          {t(paperTarget ? 'Contribute in the paper repository' : 'Write a proof on GitHub')}
        </a>
      </div>
      {paperTarget?.kind === 'open_question' ? (
        <p>{t('You can submit a proof or a disproof.')}</p>
      ) : null}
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
                paperTarget
                  ? 'Open the paper proof file, fork the paper repository when prompted, and write your proof. Change only this target’s proof and allowed helpers.'
                  : '“Write a proof on GitHub” opens the correct file. Fork the repository when prompted, then replace the comment with your proof.',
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
              <code>
                {repository}
                {branch ? `:${branch}` : ''}
              </code>
              . {t('Include the task link. Change only this target’s proof and helper files.')}
            </p>
            <p>
              {t(
                paperTarget
                  ? 'In this paper PR, open Checks → Mathesis paper proof. Read the actual result and update the same PR to correct any Lean errors.'
                  : 'The checks run automatically. Open the PR’s checks to see the result; if a proof fails, read the Lean error and update the same PR.',
              )}
            </p>
          </li>
        </ol>
        <p className="proof-participation-outcome">
          {t(
            paperTarget
              ? 'The original paper CI receipt preserves your proof and authorship. Eligible contributions enter the global leaderboard under its eligibility rules. Shared-library export is optional; no shared-request registration or claim is required.'
              : 'Your proof and authorship are preserved after verification. Once admitted to the shared library, it appears in the knowledge graph and eligible contributions enter the leaderboard.',
          )}
        </p>
        <p className="small">
          <ExternalLink
            href={
              paperTarget
                ? paperContributionGuide(paperTarget)
                : `${REPOSITORY}/blob/${target!.revision}/CONTRIBUTING.md`
            }
          >
            {t('Contribution guide')}
          </ExternalLink>
          {' · '}
          <ExternalLink
            href={
              paperTarget
                ? (paperTarget.target_url ?? paperTarget.contribution_url!)
                : `${REPOSITORY}/tree/${target!.revision}/targets/${target!.id}`
            }
          >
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
