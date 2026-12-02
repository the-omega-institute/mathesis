import type { SharedFormalizationRequest } from '../api/types';

// Editorial text and identities from the source-audited 2026-11-30 priority plan.
// These are UI fixtures, not target-admission or proof-verification evidence.
export const coefficientRequest: SharedFormalizationRequest = {
  number: 563,
  title: 'Low-degree coefficient congruence',
  source_digest: 'bcdbce5a579b1d02b652d024985509dd8256b605e059085e2a8f91803c411045',
  url: 'https://github.com/the-omega-institute/trureturing-requests/issues/563',
  state: 'open',
  updated_at: '2026-11-23T21:02:36Z',
  requested_by: 'source-author',
  claimants: [],
  completions: [],
  paper_repository: null,
  lean_source: null,
  contribution_target: {
    request_source_digest: 'bcdbce5a579b1d02b652d024985509dd8256b605e059085e2a8f91803c411045',
    id: 'request-563',
    revision: '2a04a166e0387f2a0b485da08aa7fc31f90fedc5',
    target_digest: '669eec3f275db0c5fcff5dd1107741693a47cf2a30ed2ed8c32ab70cd910f2a3',
    lean: '-- UI fixture: real source is the pinned Target.lean link.',
    toolchain: 'Pinned Lean and Mathlib',
    source_url:
      'https://github.com/mathesis-papers/hanna-a381355/blob/2a3346045b10b69a52bb55af331d6c54b3f68ec0/versions/v2/manuscript/note.tex#L67',
    review: {
      reviewer: 'maintainer',
      source_statement: 'The complete coefficient congruence.',
      definitions: 'Read the pinned complete target.',
      hypotheses: 'Read every quantified hypothesis.',
      conclusion: 'The full coefficient conclusion.',
      correspondence: 'Reviewed source reading.',
      scope: 'Composite exponents and endpoint coefficients remain included.',
    },
  },
  priority: {
    target_id: 'request-563',
    target_digest: '669eec3f275db0c5fcff5dd1107741693a47cf2a30ed2ed8c32ab70cd910f2a3',
    source_digest: 'bcdbce5a579b1d02b652d024985509dd8256b605e059085e2a8f91803c411045',
    group: 'start_here',
    dependencies: [],
    reading: {
      label: 'Start here',
      why: 'The coefficient congruence supplies the integral construction in request 565 and its construction method supports request 570.',
      prerequisites: ['Binomial coefficients, coprime cancellation and formal power series'],
      effort:
        'Integer/natural-number conversion and coefficient truncation; retain m = 1, composite m and j = N.',
    },
    translations: {
      zh: {
        label: '建议从这里开始',
        why: '固定目标已开放，书面证明入口清楚：先做二项式系数整除，再处理B=1+U的低次项。它直接供应565的整系数构造，并通过构造方法支持570。',
        prerequisites: ['二项式系数恒等式', '互素消去与阶乘整除', '形式幂级数的次数截断'],
        effort: '书面证明较短，Lean工作集中在整数/自然数转换及系数截断；必须覆盖m=1、合数m和j=N。',
      },
    },
  },
};
