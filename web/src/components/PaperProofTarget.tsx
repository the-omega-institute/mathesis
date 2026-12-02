import type { PaperProofTarget } from '../api/types';
import { t, useLocale } from '../i18n/locale';
import { Link } from '../routing/router';
import { InlineLatex, Markdown } from './Markdown';
import { ExternalLink } from './ui';
import { ProofParticipation, ProofParticipationLink } from './ProofParticipation';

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

export function canContributePaperProof(target: PaperProofTarget) {
  return target.state === 'ready' && !!target.solution_path && !!target.contribution_url;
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
        {selected && canContributePaperProof(target) ? (
          <>
            {' · '}
            <ProofParticipationLink target={target.identity} />
          </>
        ) : null}
        {!selected ? (
          <>
            {' '}
            · <InlineLatex source={target.paper_title} />
          </>
        ) : null}
      </p>
      {selected ? (
        <div className="formalization-request-detail">
          <h3>{t('The result to formalize')}</h3>
          <Markdown text={reading.statement} skipHtml literalRelativeLinks />
          <h3>{t('Why this result matters')}</h3>
          <Markdown text={reading.value} skipHtml literalRelativeLinks />
          <PaperProofTargetDetails target={target} />
        </div>
      ) : (
        <div className="formalization-request-value">
          <Markdown text={reading.value} skipHtml literalRelativeLinks />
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
      {allowContribution && canContributePaperProof(target) ? (
        <ProofParticipation paperTarget={target} />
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
        <p>{target.source_location}</p>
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
