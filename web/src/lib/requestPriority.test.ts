import { describe, expect, it } from 'vitest';
import { compareRequests, currentPriority, requestStatement } from './requestPriority';

import { coefficientRequest } from '../test/priorityFixtures';

describe('bound editorial target guidance', () => {
  it('orders ready work by the explanatory group and then stable request identity', () => {
    const deep = structuredClone(coefficientRequest);
    deep.number = 97;
    deep.contribution_target!.id = 'request-97';
    deep.priority!.target_id = 'request-97';
    deep.priority!.group = 'deep';
    const noGuidance = { ...coefficientRequest, number: 2, priority: undefined };
    const preparing = {
      ...coefficientRequest,
      number: 1,
      priority: undefined,
      contribution_target: undefined,
    };
    expect(
      [preparing, noGuidance, deep, coefficientRequest].sort(compareRequests).map((r) => r.number),
    ).toEqual([563, 97, 2, 1]);
    expect(
      [{ ...noGuidance, number: 9 }, noGuidance].sort(compareRequests).map((r) => r.number),
    ).toEqual([2, 9]);
  });

  it.each(['source', 'target', 'id', 'submitted', 'closed'])(
    'withholds %s drift without changing the fixed target or completion record',
    (variant) => {
      const row = structuredClone(coefficientRequest);
      if (variant === 'source') row.source_digest = 'e'.repeat(64);
      if (variant === 'target') row.priority!.target_digest = 'e'.repeat(64);
      if (variant === 'id') row.priority!.target_id = 'request-97';
      if (variant === 'submitted') row.contribution_target = null;
      if (variant === 'closed') row.state = 'closed';
      const before = structuredClone(row);
      expect(currentPriority(row)).toBeNull();
      expect(row).toEqual(before);
    },
  );

  it('uses reviewed reading in the requested language and an honest source fallback', () => {
    const row = {
      ...coefficientRequest,
      curated_target: {
        request: 563,
        request_kind: 'formalization',
        source_digest: coefficientRequest.source_digest!,
        statement: 'Original reading.',
        motivation: 'An integral construction.',
        known_evidence: '',
        credit: 'Original source authors.',
        references: [],
        state: 'fixed_target',
        basis: 'existing_admitted_target',
        gaps: [],
        translations: {
          zh: {
            statement: '经审阅的完整系数同余陈述。',
            motivation: '整系数构造。',
            credit: '原作者。',
          },
        },
      },
    };
    expect(requestStatement(row, 'zh')).toBe('经审阅的完整系数同余陈述。');
    expect(requestStatement(row, 'fr')).toBe(
      coefficientRequest.contribution_target!.review.source_statement,
    );
    expect(row.title).toBe(coefficientRequest.title);
    expect(
      requestStatement(
        { ...row, curated_target: { ...row.curated_target, source_digest: 'e'.repeat(64) } },
        'zh',
      ),
    ).toBe(coefficientRequest.contribution_target!.review.source_statement);
  });
});
