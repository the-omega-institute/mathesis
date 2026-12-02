import actual from '../../../api/fixtures/request-737-alias.json';
import type { PaperProofTarget, SharedFormalizationRequest } from '../api/types';

// Actual immutable identities only. The owner input is preparing; these fixtures
// do not assert a new paper admission, verification receipt or research credit.
export const request737 = actual.canonical as SharedFormalizationRequest;
// The list renderer uses only these actual identity/priority fields. This
// excerpt omits Lean/review bytes and cannot serve as an admission fixture.
export const legacyReadyRequests =
  actual.legacy_ready_render_rows as unknown as SharedFormalizationRequest[];
export const paper737: PaperProofTarget = {
  ...actual.paper_source,
  identity: 'mathesis-papers/mccormack-zelinsky-2023-question-38/sharp-start-exclusions',
  id: 'sharp-start-exclusions',
  request_alias: {
    request: 737,
    request_source_digest: request737.source_digest!,
    target_digest: actual.prepared_target.target_digest,
  },
  primary: false,
  kind: 'written_result',
  state: 'preparing',
  source_authors: ['Tim McCormack', 'Joshua Zelinsky', 'Haobo Ma', 'Wenlin Zhang'],
  prior_credit: actual.prepared_target.review.scope,
};
export const originalProof737 = {
  contributor: {
    id: 50111876,
    login: 'AlyciaBHZ',
    url: 'https://github.com/AlyciaBHZ',
    agent: false,
  },
  ...actual.original_proof,
  outcome: 'proved' as const,
};
