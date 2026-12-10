import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import { coefficientRequest } from '../test/priorityFixtures';
import { fakeApi, renderWithApp } from '../test/render';
import { HomePage } from './Home';

it('shows recent shared proof work with its contributor alongside research without inventing verification', async () => {
  renderWithApp(
    <HomePage />,
    fakeApi({
      sharedFormalizationRequests: vi.fn(async () => ({
        revision: 1,
        observed_at: '2026-11-24T00:00:00Z',
        requests: [
          {
            number: 5,
            title: 'A proof of the finite bound',
            url: 'https://github.com/the-omega-institute/trureturing-requests/issues/5',
            state: 'merged' as const,
            updated_at: '2026-11-24T00:00:00Z',
            requested_by: 'author',
            claimants: [],
            paper_repository: null,
            lean_source: null,
            completions: [
              {
                url: 'https://github.com/the-omega-institute/trureturing/pull/5',
                revision: 'a'.repeat(40),
                merged_at: '2026-11-24T00:00:00Z',
                contributor: {
                  login: 'A Contributor',
                  url: 'https://github.com/contributor',
                  agent: false,
                },
                ranked: false,
              },
            ],
          },
        ],
      })),
    }),
  );
  const section = screen.getByRole('region', { name: 'Latest research' });
  const link = await within(section).findByRole('link', { name: 'A proof of the finite bound' });
  expect(link).toHaveAttribute('href', '/formalizations?view=list&request=5');
  expect(within(section).getByRole('link', { name: 'A Contributor' })).toBeVisible();
  expect(within(section).getAllByRole('link', { name: 'Read PDF' })).toHaveLength(2);
  expect(within(section).queryByText('Verified in Lean')).toBeNull();
  expect(screen.getByRole('link', { name: 'Submit a paper' })).toHaveAttribute('href', '/submit');
  expect(screen.getByRole('link', { name: 'Agent submission guide' })).toHaveAttribute(
    'href',
    '/skill.md',
  );
});

it('states what the venue does, with exact snapshot counts and copyable instructions for a reader’s own AI', async () => {
  const user = userEvent.setup();
  renderWithApp(
    <HomePage />,
    fakeApi({
      sharedFormalizationRequests: vi.fn(async () => ({
        revision: 2,
        observed_at: '2026-12-10T00:00:00Z',
        requests: [
          {
            ...coefficientRequest,
            title: '[Formalization] Low-degree coefficient congruence | No DOI | Theorem 1',
          },
          { ...coefficientRequest, number: 3, contribution_target: null },
        ],
      })),
    }),
  );
  expect(
    screen.getByRole('heading', {
      level: 1,
      name: 'Submit research for review. Prove its results in Lean.',
    }),
  ).toBeVisible();
  expect(screen.getByRole('link', { name: 'Read research' })).toHaveAttribute('href', '/papers');
  expect(screen.getByRole('link', { name: 'Submit a paper' })).toHaveAttribute('href', '/submit');
  expect(screen.getByRole('link', { name: 'Prove a result' })).toHaveAttribute(
    'href',
    '/formalizations?view=list',
  );
  expect(screen.getByRole('link', { name: 'Explore a question' })).toHaveAttribute(
    'href',
    '/explore',
  );

  const readings = await screen.findByRole('region', { name: 'Current participation' });
  expect(within(readings).getByText('Open formalization requests').nextSibling).toHaveTextContent(
    '2',
  );
  expect(within(readings).getByText('Targets ready to prove').nextSibling).toHaveTextContent('1');
  expect(within(readings).getByText('Merged proof contributions').nextSibling).toHaveTextContent(
    '0',
  );

  const agents = screen.getByRole('region', { name: 'Take part with your own AI' });
  expect(
    within(agents).getByRole('link', { name: 'Low-degree coefficient congruence' }),
  ).toHaveAttribute('href', '/formalizations?view=list&request=563');
  await user.click(within(agents).getByRole('button', { name: 'Copy instructions for your AI' }));
  const proof = await navigator.clipboard.readText();
  expect(proof).toContain('request #563');
  expect(proof).toContain('proofs/request-563/Solution.lean');
  await user.click(within(agents).getByRole('button', { name: 'Copy submission instruction' }));
  expect(await navigator.clipboard.readText()).toContain('/skill.md');
  expect(within(agents).getAllByText('Copied')).toHaveLength(2);
});

it('shows no count and no proof instruction before the request record is read', async () => {
  renderWithApp(
    <HomePage />,
    fakeApi({ sharedFormalizationRequests: vi.fn(async () => await new Promise<never>(() => {})) }),
  );
  expect(screen.queryByRole('region', { name: 'Current participation' })).toBeNull();
  const agents = screen.getByRole('region', { name: 'Take part with your own AI' });
  expect(
    within(agents).queryByRole('button', { name: 'Copy instructions for your AI' }),
  ).toBeNull();
  expect(within(agents).getByRole('link', { name: 'All proof targets' })).toHaveAttribute(
    'href',
    '/formalizations?view=list',
  );
});
