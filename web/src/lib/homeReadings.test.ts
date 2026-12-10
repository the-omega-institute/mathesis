import { expect, it } from 'vitest';
import type { PaperProofTarget, SharedFormalizationRequest } from '../api/types';
import { coefficientRequest } from '../test/priorityFixtures';
import { homeReadings } from './homeReadings';

// Synthetic UI data; these counts issue no proof receipt or research credit.
function completion(login: string) {
  return {
    url: `https://github.com/example/library/pull/${login}`,
    revision: 'a'.repeat(40),
    merged_at: '2026-11-24T00:00:00Z',
    contributor: { login, url: `https://github.com/${login}`, agent: false },
    ranked: false,
  };
}
function request(patch: Partial<SharedFormalizationRequest>): SharedFormalizationRequest {
  return { ...structuredClone(coefficientRequest), priority: undefined, ...patch };
}
function paperTarget(patch: Partial<PaperProofTarget>): PaperProofTarget {
  return {
    identity: 'example/paper:target',
    id: 'target',
    work: 'paper',
    version: 1,
    paper_title: 'A paper',
    authors: ['Source Author'],
    source_authors: ['Source Author'],
    prior_credit: '',
    primary: true,
    kind: 'written_result',
    state: 'ready',
    reading: { title: 'A result', statement: 'A fixed proposition.', value: 'A use.' },
    source_url: 'https://github.com/example/paper/blob/main/note.tex',
    source_location: 'Theorem 1',
    repository_url: 'https://github.com/example/paper',
    solution_path: 'lean/proofs/target/Solution.lean',
    contribution_url: 'https://github.com/example/paper/tree/main/lean',
    ...patch,
  };
}

it('counts one snapshot exactly, without counting an aliased target or its proof twice', () => {
  const alias = {
    request: 563,
    request_source_digest: 'a'.repeat(64),
    target_digest: 'b'.repeat(64),
  };
  const readings = homeReadings({
    revision: 7,
    observed_at: '2026-12-10T00:00:00Z',
    requests: [
      request({ number: 97, state: 'claimed', claimants: [completion('first').contributor] }),
      coefficientRequest,
      request({ number: 3, contribution_target: null }),
      request({
        number: 4,
        state: 'merged',
        contribution_target: null,
        completions: [completion('first'), completion('second')],
      }),
      request({ number: 5, state: 'closed' }),
    ],
    paper_targets: [
      paperTarget({ identity: 'a', request_alias: alias }),
      paperTarget({ identity: 'b' }),
      paperTarget({ identity: 'c', state: 'preparing', solution_path: undefined }),
      paperTarget({
        identity: 'd',
        state: 'verified',
        proofs: [
          {
            contributor: completion('second').contributor,
            pull_url: 'https://github.com/example/paper/pull/1',
            proof_url: 'https://github.com/example/paper/blob/main/lean/proofs/d/Solution.lean',
            receipt_url: 'https://github.com/example/paper/actions/runs/1',
            run_url: 'https://github.com/example/paper/actions/runs/1',
            outcome: 'proved',
          },
        ],
      }),
    ],
  });
  expect(readings).toMatchObject({
    openRequests: 3,
    readyTargets: 3,
    mergedProofs: 3,
    contributors: 2,
    observedAt: '2026-12-10T00:00:00Z',
  });
  expect(readings.featured?.number).toBe(563);
});

it('features no target when every fixed target is claimed or absent', () => {
  const readings = homeReadings({
    revision: 1,
    observed_at: null,
    requests: [request({ state: 'claimed', claimants: [completion('first').contributor] })],
  });
  expect(readings).toMatchObject({ readyTargets: 1, mergedProofs: 0, contributors: 0 });
  expect(readings.featured).toBeNull();
});
