import { screen, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { fakeApi, renderWithApp } from '../test/render';
import { ConjecturesPage } from './Conjectures';

describe('public conjectures', () => {
  it('separates dated collected open cases from reviewed conjectures and excludes settled or related notes', async () => {
    renderWithApp(
      <ConjecturesPage />,
      fakeApi({
        listResearchProblems: async () => ({
          items: [
            {
              id: 'open',
              source_id: 'one',
              title: 'A source open question',
              status: 'curated_open',
              status_as_of: '2026-11-29',
              notes: 0,
              updated_at: '2026-11-29T00:00:00Z',
            },
            {
              id: 'remaining',
              source_id: 'two',
              title: 'The remaining cases',
              status: 'curated_partially_resolved',
              status_as_of: '2026-11-29',
              notes: 1,
              updated_at: '2026-11-29T00:00:00Z',
            },
            ...(['settled', 'related_research', 'partial'] as const).map((status) => ({
              id: status,
              source_id: status,
              title: `A ${status} note`,
              status,
              notes: 1,
              updated_at: '2026-11-29T00:00:00Z',
            })),
          ],
          next_before: null,
        }),
        listConjectures: async () => ({
          items: [
            {
              record: 'WP-2026-0001',
              claim: 'C1',
              title: 'A reviewed conjecture',
              statement: 'An exact conjecture.',
              source: 'submitted',
              status: 'open',
              attempts: 0,
              solver: null,
              lean_statement_status: 'awaiting_author',
            },
          ],
          next_before: null,
        }),
      }),
    );
    const collected = screen.getByRole('region', { name: 'Collected open questions' });
    expect(
      await within(collected).findByRole('link', { name: 'A source open question' }),
    ).toBeVisible();
    expect(within(collected).getByRole('link', { name: 'The remaining cases' })).toBeVisible();
    expect(
      within(collected).queryByText(/A settled note|A related_research note|A partial note/),
    ).not.toBeInTheDocument();
    expect(collected).toHaveTextContent('Collection is not a Mathesis acceptance decision');
    const reviewed = screen.getByRole('region', { name: 'Reviewed Mathesis conjectures' });
    expect(
      await within(reviewed).findByRole('link', { name: 'A reviewed conjecture' }),
    ).toBeVisible();
    expect(within(reviewed).getByText(/Target awaiting author confirmation$/)).toBeVisible();
    expect(
      within(collected).queryByRole('link', { name: 'A reviewed conjecture' }),
    ).not.toBeInTheDocument();
  });
  it('lists open statements and Lean statement status for anonymous readers', async () => {
    const listConjectures = vi.fn(async () => ({
      items: [
        {
          claim: 'C1',
          source: 'submitted',
          status: 'open' as const,
          attempts: 0,
          solver: null,
          record: 'WP-2026-0003',
          title: 'An open estimate',
          statement: 'For all $n > 1$ ...',
          lean_statement_status: 'confirmed' as const,
        },
        {
          claim: 'C1',
          source: 'submitted',
          status: 'open' as const,
          attempts: 0,
          solver: null,
          record: 'WP-2026-0002',
          title: 'A new question',
          statement: 'Is $x$ finite?',
          lean_statement_status: 'awaiting_author' as const,
        },
      ],
      next_before: null,
    }));
    renderWithApp(<ConjecturesPage />, fakeApi({ listConjectures }));
    expect(await screen.findByRole('link', { name: 'An open estimate' })).toHaveAttribute(
      'href',
      '/conjectures/WP-2026-0003/C1',
    );
    expect(screen.getByText(/Target confirmed by author/)).toBeInTheDocument();
    expect(screen.getByText(/Target awaiting author confirmation/)).toBeInTheDocument();
    expect(screen.queryByText('Lean verified')).not.toBeInTheDocument();
    expect(listConjectures).toHaveBeenCalledWith(
      { before: null, limit: 25, status: 'open' },
      expect.anything(),
    );
  });
});
