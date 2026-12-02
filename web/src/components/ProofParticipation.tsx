import { useState } from 'react';
import type { PaperProofTarget, SharedFormalizationRequest } from '../api/types';
import { t, useLocale, type Locale } from '../i18n/locale';
import { ExternalLink } from './ui';

const REPOSITORY = 'https://github.com/mathesis-papers/contribute';

function paperBranch(target: PaperProofTarget): string {
  const tree = `${target.repository_url}/tree/`;
  const workspace = target.contribution_url ?? '';
  return workspace.startsWith(tree) && workspace.endsWith('/lean')
    ? workspace.slice(tree.length, -'/lean'.length)
    : '';
}

function paperContributionGuide(target: PaperProofTarget): string {
  const branch = paperBranch(target);
  return branch
    ? `${target.repository_url}/blob/${branch}/lean/README.md`
    : target.contribution_url!;
}

function paperContributionPrompt(target: PaperProofTarget, origin: string, locale: Locale) {
  const branch = paperBranch(target);
  const repository = target.repository_url.replace('https://github.com/', '');
  const guide = paperContributionGuide(target);
  const fixedTarget = target.target_url ?? target.contribution_url;
  const link = `${origin}/formalizations?view=list&target=${encodeURIComponent(target.identity)}`;
  if (locale === 'zh') {
    return `请帮助我完成 Mathesis 论文证明目标：${link}。
阅读 ${guide}、固定命题 ${fixedTarget} 及其完整定义、假设和结论。数学原文：${target.source_url}（${target.source_location}）。
开始前检查论文工作区 ${target.contribution_url}，确认目标仍开放且没有已接纳的证明。Fork 并克隆 ${repository}，在自己的编辑器或 AI 中完成证明。仅修改 ${target.solution_path} 及 ${target.solution_path!.replace(/Solution\.lean$/, 'Modules/**/*.lean')}。导入 Target，证明 theorem wishpool_solution : wishpool_target_prop；反证使用 wishpool_disproof : ¬ wishpool_target_prop。不得使用 sorry 或新增公理。保留固定命题、登记、依赖、环境、CI、许可证和原始署名。
向 ${repository}${branch ? `:${branch}` : ''} 提交一个仅针对该目标的证明 PR，并附上目标链接。在该论文 PR 的 Checks 中查看 Mathesis paper proof 对本次提交的实际结果；失败时根据 Lean 错误修改同一个 PR。报告目标、PR、检查链接及原始结果（证明、反证、拒绝或待完成），并保留原始独立核验凭证链接。没有凭证时不要声称成功；维护、命题编译或其他目标的绿灯不能接纳这条证明。符合资格的贡献依全站规则计入排行榜；共享库导出可选，无需共享请求登记或认领。`;
  }
  return `Help me contribute a Lean proof for this Mathesis paper target: ${link}.
Read ${guide} and the complete fixed statement, definitions, hypotheses and conclusion at ${fixedTarget}. Mathematical source: ${target.source_url} (${target.source_location}).
Check the current paper workspace ${target.contribution_url} before starting; stop if the target is no longer open or already has an accepted proof. Fork and clone ${repository}, then work in your editor or with your own AI. Change only ${target.solution_path} and ${target.solution_path!.replace(/Solution\.lean$/, 'Modules/**/*.lean')}. Import Target and prove theorem wishpool_solution : wishpool_target_prop. A refutation uses wishpool_disproof : ¬ wishpool_target_prop. Do not use sorry or add axioms. Preserve the fixed statement, registry, dependencies, environment, CI, licenses and prior credit.
Open one proof-only PR against ${repository}${branch ? `:${branch}` : ''}, linking the target. Read the actual Mathesis paper proof result for this revision in that paper PR's Checks and correct Lean errors in the same PR. Report the target, PR, check link and original outcome (proved, disproved, rejected or pending), retaining the original independent verification receipt link. Do not claim success without that receipt; a green maintenance, elaboration or unrelated-target check does not accept this proof. Eligible contributions enter the global leaderboard under its eligibility rules. Shared-library export is optional; shared-request registration and claims are not required.`;
}

export function proofContributionPrompt(
  row: SharedFormalizationRequest,
  origin: string,
  locale: Locale = 'en',
): string {
  const target = row.contribution_target!;
  if (locale === 'zh') {
    return `请帮助我为 Mathesis 目标 ${target.id} 贡献 Lean 证明：${origin}/formalizations?view=list&request=${row.number}。
在 Mathesis 阅读完整命题、数学价值与原始署名，并阅读 ${REPOSITORY}/blob/${target.revision}/CONTRIBUTING.md。固定命题：${REPOSITORY}/blob/${target.revision}/targets/${target.id}/Target.lean。完整定义、假设、结论及范围在同版本 targets.json 中；数学原文：${target.source_url}。
开始前核对原请求 ${row.url} 与受保护的 main 分支；目标不再开放或已有接纳的 Solution 时停止。遵守原请求的协作规则、尊重现有认领者，不要新建重复请求。认领只用于协调，不代表证明已接纳。
Fork 并克隆 mathesis-papers/contribute，在自己的编辑器或 AI 中完成证明。只修改 proofs/${target.id}/Solution.lean 及 proofs/${target.id}/Modules/**/*.lean。导入 Target，证明 theorem wishpool_solution : wishpool_target_prop；反证使用 wishpool_disproof : ¬ wishpool_target_prop。不得使用 sorry 或新增公理；保留固定命题、登记、依赖、环境、CI、许可证和原始署名。
向 mathesis-papers/contribute:main 提交一个证明 PR，附上 ${row.url}。在该 PR 的 Checks → Mathesis contribution 中查看本次提交的实际结果，在同一个 PR 中修复失败。报告目标、PR、检查链接及原始结果（证明、反证、拒绝或待完成），保留原始独立核验凭证链接。没有凭证时不要声称成功；维护、命题编译或其他目标的绿灯不能接纳这条证明。共享请求完成及排行榜资格仍依原共享库收录规则。若未完成，说明确切数学缺口，并依原请求规则释放自己的认领。`;
  }
  return `Help me contribute a Lean proof for Mathesis request #${row.number}: ${origin}/formalizations?view=list&request=${row.number}.
Read the complete statement, mathematical value and source credit in Mathesis, and ${REPOSITORY}/blob/${target.revision}/CONTRIBUTING.md.
Use the fixed target ${target.id} at revision ${target.revision}: ${REPOSITORY}/blob/${target.revision}/targets/${target.id}/Target.lean.
Read its complete statement, definitions, hypotheses, mathematical source and scope in targets.json at that revision. Mathematical source: ${target.source_url}.
Check the current request ${row.url} and protected repository main before starting; stop if this target is no longer available or already has an accepted Solution. Follow the original request's coordination rules and respect existing claimants; do not create a duplicate request. A claim coordinates work, never proof acceptance.
Fork and clone mathesis-papers/contribute and change only proofs/${target.id}/Solution.lean and, if needed, proofs/${target.id}/Modules/**/*.lean. Import Target and prove theorem wishpool_solution : wishpool_target_prop. A refutation uses wishpool_disproof : ¬ wishpool_target_prop. Do not use sorry or add axioms. Preserve the fixed statement, registry, dependencies, environment, checks, licenses and prior credit.
Open one proof-only PR against mathesis-papers/contribute:main, linking ${row.url}. Read Checks → Mathesis contribution for this revision and correct failures in the same PR. Do not claim success without the independent verification receipt. Report the target, PR, check link and original outcome (proved, disproved, rejected or pending), retaining the original receipt link. A green maintenance, elaboration or unrelated-target check does not accept this proof. Shared request completion and eligible ranking retain their shared-library admission rules. If incomplete, explain the remaining mathematical gap and release your own claim under the original request's rules.`;
}

function participationId(target: string | number) {
  return `participate-${target}`;
}

export function ProofParticipationLink({ target }: { target: string | number }) {
  return <a href={`#${participationId(target)}`}>{t('How to contribute this proof')}</a>;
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
  const helpers = path.replace(/Solution\.lean$/, 'Modules/**/*.lean');
  const starter =
    'import Target\n\ntheorem wishpool_solution : wishpool_target_prop := by\n  -- Write your proof here.\n';
  const action = paperTarget ? paperTarget.contribution_url! : `${REPOSITORY}/tree/main`;
  const prompt = paperTarget
    ? paperContributionPrompt(paperTarget, window.location.origin, locale)
    : proofContributionPrompt(row!, window.location.origin, locale);
  const id = participationId(paperTarget?.identity ?? row!.number);
  const repository = paperTarget
    ? paperTarget.repository_url.replace('https://github.com/', '')
    : 'mathesis-papers/contribute';
  const branch = paperTarget ? paperBranch(paperTarget) : 'main';
  const check = paperTarget ? 'Mathesis paper proof' : 'Mathesis contribution';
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
      <p>{t('Work in your editor or let your own AI help with this exact target.')}</p>
      <div className="proof-participation-actions">
        <a href={action} className="button" target="_blank" rel="noopener noreferrer">
          {t(paperTarget ? 'Contribute in the paper repository' : 'Open proof workspace')}
        </a>
        <button type="button" className="button" onClick={copyPrompt}>
          {t('Copy instructions for your AI')}
        </button>
      </div>
      <ol className="proof-participation-steps">
        <li>
          {t('Fork and clone the repository. Edit only this proof and its allowed Lean helpers:')}
          <code className="proof-edit-path">{path}</code>
          <code className="proof-edit-path">{helpers}</code>
        </li>
        <li>
          {t('Open one proof PR to')}{' '}
          <code>
            {repository}
            {branch ? `:${branch}` : ''}
          </code>
          .{' '}
          {t(
            'Include this target link. Read Checks → {check} for your PR revision; fix failures in the same PR.',
            { check },
          )}
        </li>
      </ol>
      {paperTarget?.kind === 'open_question' ? (
        <p>{t('You can submit a proof or a disproof.')}</p>
      ) : null}
      <p role="status" aria-live="polite">
        {copyState === 'failed'
          ? t('Copy is unavailable. Select and copy the instruction below.')
          : copyState === 'copied'
            ? t('Copied')
            : ''}
      </p>
      <p className="proof-participation-outcome">
        {t(
          paperTarget
            ? 'A successful proof check records the original proof outcome and authorship for eligible Mathesis credit. Shared-library export is optional; no shared-request registration or claim is required.'
            : 'The independent proof check preserves the original outcome and authorship. Shared-request completion and eligible ranking still follow shared-library admission.',
        )}
      </p>
      <details className="proof-submission-guide">
        <summary>{t('Proof rules and local setup')}</summary>
        <p>
          {t(
            'Keep the fixed target, registry, dependencies and CI unchanged. Do not use sorry or add axioms. A maintenance or unrelated green check is not a verified proof.',
          )}
        </p>
        <p>
          {t(
            'Use a GitHub account to submit the PR. Local Lean checking is optional; the trusted PR check is required.',
          )}
        </p>
        <pre className="lean-source">
          <code>{starter}</code>
        </pre>
        <p>
          {t(
            'With the native proof harness already available at the repository’s pinned revision, prepare an optional local workspace:',
          )}
        </p>
        <pre className="lean-source">
          <code>{`mathesis-proof-harness ${paperTarget ? 'paper-prepare' : 'prepare'} . ${paperTarget?.id ?? target!.id}`}</code>
        </pre>
        <p>
          {t(
            'Preparation preserves authored proof files and does not verify a proof. Follow the repository guide for tool setup and pinned dependencies.',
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
        <summary>{t('Read instructions for your AI')}</summary>
        <p>{t('Give this instruction to your coding agent with access to your GitHub account.')}</p>
        <pre className="community-agent-prompt">{prompt}</pre>
      </details>
      {row ? (
        <details className="proof-coordination-guide">
          <summary>{t('Shared-request coordination')}</summary>
          <p>
            {t(
              'Follow the original request’s coordination rules and respect existing claimants. A claim coordinates work; it does not verify a proof.',
            )}
          </p>
          <ExternalLink href={`${row.url}#new_comment_field`}>
            {t('Coordinate on the original request')}
          </ExternalLink>
        </details>
      ) : null}
    </section>
  );
}
