import type { PaperProofTarget, SharedFormalizationRequest } from '../api/types';

/** Consistency of an API-admitted alias with this response's canonical row.
 * Mathematical correspondence and environment admission remain server-owned. */
export function currentPaperAlias(target: PaperProofTarget, request: SharedFormalizationRequest) {
  const alias = target.request_alias;
  const binding = request.admitted_target ?? request.contribution_target;
  return (
    !!alias &&
    !!binding &&
    alias.request === request.number &&
    alias.request_source_digest === request.source_digest &&
    alias.request_source_digest === binding.request_source_digest &&
    alias.target_digest === binding.target_digest &&
    alias.target_digest === target.target_sha256
  );
}

export function submittedProof(row: SharedFormalizationRequest): boolean {
  return (
    ['open', 'claimed'].includes(row.state) &&
    row.curated_target?.request_kind !== 'fixed_target_revision' &&
    !row.contribution_target &&
    !!row.lean_source?.startsWith('https://github.com/mathesis-papers/contribute/blob/')
  );
}
