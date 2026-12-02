import { screen } from '@testing-library/react';
import { expect, it } from 'vitest';
import { fakeApi, renderWithApp } from '../test/render';
import { coefficientRequest } from '../test/priorityFixtures';
import { LeaderboardPage } from './Leaderboard';

it('invites eligible participation while preserving pending proof sources without making ranks', async () => {
  renderWithApp(
    <LeaderboardPage initialCategory="formalization" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: '2026-11-29T17:21:52Z',
        requests: [735, 737, 999].map((number) => ({
          ...coefficientRequest,
          source_digest: 'a'.repeat(64),
          number,
          state: number === 999 ? ('merged' as const) : ('open' as const),
          title: `Contributed proof ${number}`,
          contribution_target: null,
          priority: null,
          lean_source: `https://github.com/mathesis-papers/contribute/blob/2a04a166e0387f2a0b485da08aa7fc31f90fedc5/proofs/request-${number}/Solution.lean`,
          curated_target: {
            request: number,
            request_kind: 'formalization',
            source_digest: 'a'.repeat(64),
            statement: 'Read the complete source.',
            motivation: 'A precise finite result.',
            known_evidence: 'The submitted proof remains available.',
            credit: 'Original authors and formalizers.',
            references: [],
            state: 'proof_submitted',
            basis: 'existing_admitted_target',
            gaps: [],
            translations: {},
          },
        })),
      }),
    }),
  );
  expect(await screen.findByRole('heading', { name: 'Start a contribution' })).toBeVisible();
  expect(
    await screen.findByRole('heading', { name: 'Proof examples awaiting library review' }),
  ).toBeVisible();
  const proofs = screen.getAllByRole('link', { name: 'Read the contributed proof' });
  expect(proofs).toHaveLength(2);
  expect(screen.queryByRole('link', { name: 'Contributed proof 999' })).not.toBeInTheDocument();
  expect(proofs[0]).toHaveAttribute(
    'href',
    expect.stringContaining('/proofs/request-735/Solution.lean'),
  );
  expect(
    screen.getByText(/This leaderboard has no eligible completed contributions yet/),
  ).toBeVisible();
  expect(screen.queryByRole('table')).not.toBeInTheDocument();
  expect(screen.queryByText(/first contributor/)).not.toBeInTheDocument();
  expect(screen.getByRole('link', { name: 'Explore formalization targets' })).toHaveAttribute(
    'href',
    '/formalizations?view=list',
  );
});
