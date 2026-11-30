import type { PaperProofTarget } from '../api/types';
import { t, useLocale } from '../i18n/locale';
import { Link } from '../routing/router';
import { InlineLatex, Markdown } from './Markdown';
import { ExternalLink } from './ui';

const states = {
  preparing: 'Statement being prepared',
  ready: 'Ready for a Lean proof',
  verified: 'Verified in Lean',
  disproved: 'Disproved in Lean',
  source_conflict: 'Lean checked the negation · source conflict',
};

export function paperTargetRoute(identity: string) {
  return { kind: 'formalizations', view: 'list', target: identity } as const;
}

export function paperTargetStatus(target: PaperProofTarget) {
  return t(states[target.state]);
}

function paperProofAction(repository: string, workspace: string, solution: string) {
  const tree = `${repository}/tree/`;
  const branch =
    workspace.startsWith(tree) && workspace.endsWith('/lean')
      ? workspace.slice(tree.length, -'/lean'.length)
      : '';
  if (!branch) return workspace;
  const editor = new URL(`${repository}/new/${branch}`);
  editor.searchParams.set('filename', solution);
  return editor.href;
}

export function PaperProofTargetEntry({
  target,
  selected,
}: {
  target: PaperProofTarget;
  selected: boolean;
}) {
  const locale = useLocale();
  const reading = target.translations?.[locale] ?? target.reading;
  return (
    <article className="formalization-request-card">
      {selected ? (
        <h1 className="formalization-request-heading">
          <InlineLatex source={reading.title} />
        </h1>
      ) : (
        <Link className="formalization-request-heading" to={paperTargetRoute(target.identity)}>
          <InlineLatex source={reading.title} />
        </Link>
      )}
      <p className="entry-meta">
        {paperTargetStatus(target)} ·{' '}
        {t(target.kind === 'written_result' ? 'Written result' : 'Open question in the source')}
        {target.primary ? ` · ${t('Main target')}` : null}
        {!selected ? (
          <>
            {' '}
            · <InlineLatex source={target.paper_title} />
          </>
        ) : null}
      </p>
      {selected ? (
        <div className="formalization-request-detail">
          <Markdown text={reading.statement} skipHtml />
          <Markdown text={reading.value} skipHtml />
          <PaperProofTargetDetails target={target} />
        </div>
      ) : (
        <div className="formalization-request-value">
          <Markdown text={reading.value} skipHtml />
        </div>
      )}
    </article>
  );
}

export function PaperProofTargetDetails({
  target,
  allowContribution = true,
}: {
  target: PaperProofTarget;
  allowContribution?: boolean;
}) {
  return (
    <>
      {allowContribution &&
      target.state === 'ready' &&
      target.solution_path &&
      target.contribution_url ? (
        <div className="formalization-preparing">
          <p>
            {t(
              'Edit {path} and its allowed helpers, then submit a proof PR to the paper repository. The fixed target CI checks your submission.',
              { path: target.solution_path },
            )}
          </p>
          {target.kind === 'open_question' ? (
            <p>{t('You can submit a proof or a disproof.')}</p>
          ) : null}
          <ExternalLink
            href={paperProofAction(
              target.repository_url,
              target.contribution_url,
              target.solution_path,
            )}
          >
            {t('Contribute in the paper repository')}
          </ExternalLink>
        </div>
      ) : null}
      {target.state === 'preparing' ? (
        <p>{t('Proof submissions open when the statement is ready.')}</p>
      ) : null}
      <PaperProofTargetProofs target={target} />
      <p className="small">
        <ExternalLink href={target.source_url}>
          <InlineLatex source={target.paper_title} />
        </ExternalLink>
        {' · '}
        {target.source_location}
        {' · '}
        {target.authors.join(', ')}
        {target.target_url && target.state !== 'preparing' ? (
          <>
            {' '}
            · <ExternalLink href={target.target_url}>{t('Fixed Lean target')}</ExternalLink>
          </>
        ) : null}
      </p>
      <details>
        <summary>{t('References and credit')}</summary>
        <p>{target.source_authors.join(', ')}</p>
        <Markdown text={target.prior_credit} skipHtml />
      </details>
    </>
  );
}

export function PaperProofTargetProofs({ target }: { target: PaperProofTarget }) {
  return (
    <>
      {target.proofs?.map((proof) => (
        <p key={`${proof.receipt_url}/${proof.receipt_sha256 ?? ''}`}>
          <ExternalLink href={proof.proof_url}>
            {t(proof.outcome === 'proved' ? 'Read the checked proof' : 'Read the checked negation')}
          </ExternalLink>
          {' · '}
          <ExternalLink href={proof.contributor.url}>{proof.contributor.login}</ExternalLink>
          {' · '}
          <ExternalLink href={proof.receipt_url}>{t('Original verification receipt')}</ExternalLink>
          {' · '}
          <ExternalLink href={proof.run_url}>{t('CI run')}</ExternalLink>
          {' · '}
          <ExternalLink href={proof.pull_url}>{t('Original proof contribution')}</ExternalLink>
          {proof.library_url ? (
            <>
              {' '}
              ·{' '}
              <ExternalLink href={proof.library_url}>{t('Shared-library admission')}</ExternalLink>
            </>
          ) : null}
        </p>
      ))}
    </>
  );
}
