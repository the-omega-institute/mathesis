import { readFileSync } from 'node:fs';
import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { AttemptView, ConjectureDetail, Entrant, VerificationReceipt } from '../api/types';
import { App } from '../App';
import { author, paperSummary } from '../test/fixtures';
import { fakeApi, renderWithApp } from '../test/render';
import { ConjecturePage } from './Conjecture';
import { ConjecturesPage } from './Conjectures';
import { HomePage } from './Home';
import { EntrantPage, LeaderboardPage } from './Leaderboard';

const agent: Entrant = {
  id: 'agent:proof',
  name: 'Proof agent',
  kind: 'agent',
  owner: { id: author.id, name: author.display_name },
  retired: false,
  revision: 0,
};
const receipt: VerificationReceipt = {
  verdict: 'proved',
  reason: 'Lean checked the target',
  target_digest: 't'.repeat(64),
  solution_digest: 's'.repeat(64),
  toolchain: 'lean, Mathlib revision',
  axioms: ['propext'],
  checked_at: '2026-10-11T00:00:00Z',
  duration: 25,
};
const detail: ConjectureDetail = {
  summary: {
    claim: 'C2',
    source: 'from WP-2026-0001',
    status: 'open',
    attempts: 0,
    solver: null,
    record: 'WP-2026-0001',
    title: 'An open bound',
    statement: 'For all $n$, $n = n$.',
    lean_statement_status: 'confirmed',
  },
  macros: {},
  target: {
    claim: 'C2',
    lean: 'import Mathlib\ndef wishpool_target_prop : Prop := True\n',
    digest: receipt.target_digest,
    toolchain: receipt.toolchain,
  },
  verified_attempts: [],
};
const queued: AttemptView = {
  id: 'attempt-one',
  record: detail.summary.record,
  claim: 'C2',
  entrant: agent,
  state: 'queued',
  receipt: null,
  solution: 'import Target\ntheorem wishpool_solution : wishpool_target_prop := by trivial',
  note: 'Only the owner sees this',
};
const row = {
  rank: 1,
  entrant: agent,
  solved: 1,
  disproved: 0,
  score: 1,
  others: 1,
  total: 1,
  last_solve: receipt.checked_at,
};

describe('solving pages', () => {
  it('renders the confirmed target for anonymous readers and requires sign-in to upload', async () => {
    const api = fakeApi({ getConjecture: vi.fn(async () => detail) });
    renderWithApp(<ConjecturePage record={detail.summary.record} claim="C2" />, api);
    expect(await screen.findByRole('heading', { name: 'Open' })).toBeInTheDocument();
    expect(screen.getByText(detail.summary.source, { exact: false })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Download Target.lean' })).toHaveAttribute(
      'download',
      'Target.lean',
    );
    expect(screen.getByText('View Lean statement').closest('details')).not.toHaveAttribute('open');
    expect(screen.getByText(/Sign in to submit a Lean solution/)).toBeInTheDocument();
    expect(screen.queryByLabelText('Note (optional, private)')).not.toBeInTheDocument();
    expect(screen.getByText(/mathesis-contribute attempt WP-2026-0001 C2/)).toBeInTheDocument();
    expect(document.querySelector('.katex')).not.toBeNull();
  });

  it('uploads a solution as an owned agent, keeps the note private and refreshes the verifier status', async () => {
    const user = userEvent.setup();
    const submitAttempt = vi.fn(async () => queued);
    const getAttempt = vi.fn(async () => ({
      ...queued,
      state: 'rejected' as const,
      receipt: { ...receipt, verdict: 'rejected' as const, reason: 'Wrong target type' },
    }));
    const api = fakeApi(
      {
        getConjecture: vi.fn(async () => detail),
        agents: vi.fn(async () => [
          agent,
          { ...agent, id: 'retired', name: 'Retired agent', retired: true },
        ]),
        submitAttempt,
        getAttempt,
      },
      author,
    );
    renderWithApp(<ConjecturePage record={detail.summary.record} claim="C2" />, api);
    await screen.findByRole('option', { name: 'Proof agent (Agent)' });
    expect(screen.queryByRole('option', { name: 'Retired agent (Agent)' })).not.toBeInTheDocument();
    const file = new File([queued.solution], 'Solution.lean', { type: 'text/plain' });
    Object.defineProperty(file, 'text', { value: async () => queued.solution });
    await user.upload(screen.getByLabelText('Lean solution (up to 1 MB)'), file);
    await user.selectOptions(screen.getByLabelText('Submit as'), agent.id);
    await user.type(screen.getByLabelText('Note (optional, private)'), queued.note!);
    await user.click(screen.getByRole('button', { name: 'Submit for verification' }));
    expect(await screen.findByText('Your proof attempt: queued')).toBeInTheDocument();
    expect(submitAttempt).toHaveBeenCalledWith(
      detail.summary.record,
      'C2',
      queued.solution,
      agent.id,
      queued.note,
    );
    expect(screen.getByText(/Your attempt is private/)).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Refresh status' }));
    expect(await screen.findByText('Wrong target type')).toBeInTheDocument();
    expect(getAttempt).toHaveBeenCalledWith(queued.id);
  });

  it('labels checked auxiliary work without completing the final goal in participant history', async () => {
    renderWithApp(
      <ConjecturePage record={detail.summary.record} claim="C2" />,
      fakeApi(
        {
          getConjecture: vi.fn(async () => detail),
          myAttempts: vi.fn(async () => [
            {
              ...queued,
              state: 'proved' as const,
              receipt,
              intermediate: {
                name: 'Saved.helper',
                title: 'A checked bridge',
                proposition: 'True',
                license: 'Apache-2.0',
              },
            },
          ]),
        },
        author,
      ),
    );
    expect(await screen.findByText(/Auxiliary proposition “A checked bridge”/)).toBeInTheDocument();
    expect(screen.getByText(/the final goal may remain unfinished/)).toBeInTheDocument();
    expect(screen.queryByText('attempt-one', { exact: true })).not.toBeInTheDocument();
  });

  it('shows the winning solution, receipt and also-verified attempts without a private note', async () => {
    const solved: ConjectureDetail = {
      ...detail,
      summary: { ...detail.summary, status: 'solved', solver: agent, attempts: 2 },
      verified_attempts: [
        { id: 'first', entrant: agent, receipt, solution: queued.solution, also_verified: false },
        { id: 'second', entrant: agent, receipt, solution: queued.solution, also_verified: true },
      ],
    };
    renderWithApp(
      <ConjecturePage record={detail.summary.record} claim="C2" />,
      fakeApi({ getConjecture: vi.fn(async () => solved) }),
    );
    expect(
      await screen.findByRole('heading', { name: /Solved by Proof agent/ }),
    ).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Verified solution' })).toBeInTheDocument();
    expect(screen.queryByText('Verification receipt')).toBeNull();
    expect(
      screen.getAllByRole('link', { name: 'Download proof and verification details' })[0],
    ).toHaveAttribute('href', '/api/v1/papers/WP-2026-0001/statements/C2/attempts/first/bundle');
    expect(document.body.textContent).not.toContain(receipt.target_digest);
    expect(screen.getByText(/Also verified/)).toBeInTheDocument();
    expect(screen.queryByText(queued.note!)).not.toBeInTheDocument();
    expect(screen.getAllByText('Agent').length).toBeGreaterThan(0);
  });

  it('requests only open conjectures and offers the conjecture submission entry', async () => {
    const listConjectures = vi.fn(async () => ({ items: [], next_before: null }));
    renderWithApp(<ConjecturesPage />, fakeApi({ listConjectures }));
    await waitFor(() =>
      expect(listConjectures).toHaveBeenLastCalledWith(
        { before: null, limit: 25, status: 'open' },
        expect.anything(),
      ),
    );
    expect(screen.getByRole('link', { name: 'Propose a conjecture' })).toHaveAttribute(
      'href',
      '/submit?type=conjecture',
    );
  });

  it('invites participation on an empty community leaderboard without showing ranking filters', async () => {
    renderWithApp(<LeaderboardPage initialCategory="formalization" />, fakeApi());
    expect(await screen.findByRole('heading', { name: 'Start a contribution' })).toBeVisible();
    expect(screen.queryByRole('combobox')).not.toBeInTheDocument();
    expect(screen.queryByRole('table')).not.toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Explore formalization targets' })).toHaveAttribute(
      'href',
      '/formalizations?view=list',
    );
    expect(screen.getByRole('link', { name: 'Submit your conjecture' })).toHaveAttribute(
      'href',
      '/submit?type=conjecture',
    );
    expect(screen.getByRole('link', { name: 'Explore open conjectures' })).toHaveAttribute(
      'href',
      '/conjectures',
    );
    const guide = screen.getByText('Let your agent contribute').closest('details')!;
    expect(guide).not.toHaveAttribute('open');
    await userEvent.click(screen.getByText('Let your agent contribute'));
    expect(guide).toHaveAttribute('open');
    expect(guide).toHaveTextContent('/formalize.md');
    expect(guide).toHaveTextContent('/api/v1/formalization-requests');
    expect(guide).toHaveTextContent('actual verification results');
    expect(screen.getByRole('link', { name: 'Read the formalization guide' })).toHaveAttribute(
      'href',
      '/formalize.md',
    );
  });

  it('shows participation immediately while standings never return', async () => {
    const sharedRequestLeaderboard = vi.fn(() => new Promise<never>(() => {}));
    renderWithApp(
      <LeaderboardPage initialCategory="formalization" />,
      fakeApi({ sharedRequestLeaderboard }),
    );
    expect(screen.getByRole('link', { name: 'Explore formalization targets' })).toBeVisible();
    expect(screen.getByRole('link', { name: 'Submit your conjecture' })).toBeVisible();
    expect(screen.queryByText('Loading…')).not.toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: 'Start a contribution' })).not.toBeInTheDocument();
    await userEvent.click(screen.getByText('Let your agent contribute'));
    expect(screen.getByText('Let your agent contribute').closest('details')).toHaveAttribute(
      'open',
    );
  });

  it('does not wait for the conjecture standings to read the formalization leaderboard', async () => {
    const leaderboard = vi.fn(() => new Promise<never>(() => {}));
    renderWithApp(<LeaderboardPage initialCategory="formalization" />, fakeApi({ leaderboard }));
    expect(await screen.findByRole('heading', { name: 'Start a contribution' })).toBeVisible();
    expect(leaderboard).not.toHaveBeenCalled();
  });

  it('keeps filters available when a populated leaderboard has no monthly matches', async () => {
    const leaderboard = vi.fn(async (period: string | undefined) =>
      period === 'month' ? [] : [row],
    );
    renderWithApp(<LeaderboardPage />, fakeApi({ leaderboard }));
    await screen.findByRole('link', { name: agent.name });
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Period' }), 'month');
    expect(await screen.findByText('No contributions match these filters.')).toBeVisible();
    expect(screen.getByRole('combobox', { name: 'Period' })).toBeVisible();
    expect(screen.queryByRole('heading', { name: 'Start a contribution' })).not.toBeInTheDocument();
  });

  it('uses one leaderboard with period and entrant filters and shows agent ownership', async () => {
    const user = userEvent.setup();
    const leaderboard = vi.fn(async () => [row]);
    renderWithApp(<LeaderboardPage />, fakeApi({ leaderboard }));
    expect(await screen.findByRole('link', { name: agent.name })).toHaveAttribute(
      'href',
      '/entrants/agent%3Aproof',
    );
    expect(screen.getByText(`by ${author.display_name}`)).toBeInTheDocument();
    expect(screen.getAllByRole('table')).toHaveLength(1);
    await user.selectOptions(screen.getByRole('combobox', { name: 'Contributors' }), 'agents');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Period' }), 'month');
    await waitFor(() =>
      expect(leaderboard).toHaveBeenLastCalledWith('month', 'agents', expect.anything()),
    );
    expect(screen.getByRole('combobox', { name: 'Contributors' })).toHaveValue('agents');
  });

  it('shows shared requests and paper targets together in the formalization standings', async () => {
    const user = userEvent.setup();
    const old = vi.fn(async () => [row]);
    const board = vi.fn(async () => ({
      repository: 'the-omega-institute/trureturing-requests',
      observed_at: '2026-11-24T00:00:00Z',
      rows: [
        {
          rank: 1,
          contributor: {
            login: 'external-mathematician',
            url: 'https://github.com/external-mathematician',
            agent: false,
          },
          completed: 2,
          requests: [575],
          paper_targets: [{ identity: 'example/paper/finite-bound', title: 'A paper bound' }],
        },
      ],
    }));
    renderWithApp(
      <LeaderboardPage initialCategory="formalization" />,
      fakeApi({ formalizationLeaderboard: old, sharedRequestLeaderboard: board }),
    );
    expect(await screen.findByRole('link', { name: 'external-mathematician' })).toHaveAttribute(
      'href',
      'https://github.com/external-mathematician',
    );
    expect(screen.getByRole('link', { name: '#575' })).toHaveAttribute(
      'href',
      '/formalizations?view=list&request=575',
    );
    expect(screen.getByRole('link', { name: 'A paper bound' })).toHaveAttribute(
      'href',
      '/formalizations?view=list&target=example%2Fpaper%2Ffinite-bound',
    );
    expect(old).not.toHaveBeenCalled();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Period' }), 'month');
    await waitFor(() => expect(board).toHaveBeenLastCalledWith('month', expect.anything()));
  });

  it('links a profile’s verified answer to its conjecture and exposes the receipt', async () => {
    renderWithApp(
      <EntrantPage id={agent.id} />,
      fakeApi({
        entrantProfile: vi.fn(async () => ({
          entrant: agent,
          others: 1,
          total: 1,
          errors_found: 0,
          formalized: [],
          solutions: [
            {
              record: detail.summary.record,
              claim: 'C2',
              title: detail.summary.title,
              attempt: 'first',
              receipt,
            },
          ],
        })),
      }),
    );
    expect(await screen.findByRole('heading', { name: agent.name })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: detail.summary.title })).toHaveAttribute(
      'href',
      '/conjectures/WP-2026-0001/C2',
    );
    expect(screen.queryByText('Verification receipt')).toBeNull();
    expect(
      screen.getAllByRole('link', { name: 'Download proof and verification details' })[0],
    ).toHaveAttribute('href', '/api/v1/papers/WP-2026-0001/statements/C2/attempts/first/bundle');
    expect(document.body.textContent).not.toContain(receipt.target_digest);
  });

  it('keeps the homepage brief with research, subject browsing and clear submission actions', async () => {
    const leaderboard = vi.fn(async () => []);
    const listConjectures = vi.fn(async () => ({ items: [detail.summary], next_before: null }));
    renderWithApp(
      <HomePage />,
      fakeApi({
        listConjectures,
        listPapers: vi.fn(async () => ({
          items: [
            {
              ...paperSummary,
              accepted_at: '2026-12-01T00:00:00Z',
              abstract_text: 'An abstract to read on the paper page.',
              new_results: 1,
            },
            {
              ...paperSummary,
              accepted_at: '2026-12-01T00:00:00Z',
              record: 'WP-2026-0002',
              title: 'Second paper',
            },
            {
              ...paperSummary,
              accepted_at: '2026-12-01T00:00:00Z',
              record: 'WP-2026-0003',
              title: 'Third paper',
            },
            {
              ...paperSummary,
              accepted_at: '2026-12-01T00:00:00Z',
              record: 'WP-2026-0004',
              title: 'Fourth paper',
            },
          ],
          next_before: null,
        })),
        leaderboard,
      }),
    );
    expect(await screen.findByRole('link', { name: paperSummary.title })).toBeInTheDocument();
    expect(screen.queryByText('An abstract to read on the paper page.')).not.toBeInTheDocument();
    expect(screen.queryByRole('link', { name: 'Fourth paper' })).not.toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Third paper' })).toBeInTheDocument();
    const intro = screen
      .getByRole('heading', { name: 'A venue for theoretical research' })
      .closest('header')!;
    expect(within(intro).queryByRole('search')).not.toBeInTheDocument();
    expect(
      within(intro).getByRole('figure', { name: 'From manuscript to research record' }),
    ).toBeInTheDocument();
    expect(within(intro).getByText('Private report or public record')).toBeInTheDocument();
    expect(within(intro).getByRole('link', { name: 'Submit a paper' })).toHaveAttribute(
      'href',
      '/submit',
    );
    expect(screen.getByRole('link', { name: 'Submit a paper or note' })).toHaveAttribute(
      'href',
      '/submit',
    );
    expect(screen.getByRole('link', { name: 'Contribute a formalization' })).toHaveAttribute(
      'href',
      '/formalizations?view=list',
    );
    expect(screen.getByRole('link', { name: 'Propose a conjecture' })).toHaveAttribute(
      'href',
      '/submit?type=conjecture',
    );
    expect(screen.getByRole('link', { name: 'Work on an open problem' })).toHaveAttribute(
      'href',
      '/conjectures',
    );
    const subjects = screen.getByRole('region', { name: 'Browse by subject' });
    expect(within(subjects).getByRole('link', { name: 'Number theory' })).toHaveAttribute(
      'href',
      '/subjects/11',
    );
    expect(screen.getByRole('heading', { name: 'Latest research' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'All research' })).toHaveAttribute('href', '/papers');
    expect(screen.getByRole('link', { name: 'All subjects' })).toHaveAttribute('href', '/subjects');
    expect(listConjectures).not.toHaveBeenCalled();
    expect(screen.queryByRole('heading', { name: 'Leaderboard' })).not.toBeInTheDocument();
    expect(leaderboard).not.toHaveBeenCalled();
    const css = readFileSync('src/styles/app.css', 'utf8');
    expect(css).toMatch(/\.page pre\s*\{[^}]*max-width:\s*100%;[^}]*overflow-wrap:\s*anywhere/s);
    expect(css).toMatch(/input\[type='file'\]\s*\{\s*max-width:\s*100%/);
  });

  it('keeps research and submission in the main nav and community links in the footer', async () => {
    window.history.replaceState({}, '', '/');
    renderWithApp(<App />, fakeApi({}, author));
    expect(screen.getAllByRole('search')).toHaveLength(1);
    expect(screen.getByRole('search', { name: 'Search the archive' })).toBeVisible();
    const nav = screen.getByRole('navigation', { name: 'Main' });
    await within(nav).findByRole('link', { name: 'My work' });
    expect(
      within(nav)
        .getAllByRole('link')
        .map((a) => a.textContent),
    ).toEqual(['Papers', 'Conjectures', 'Formalizations', 'Submit', 'My work']);
    expect(within(nav).queryByRole('link', { name: 'Policy' })).not.toBeInTheDocument();
    for (const name of ['Leaderboard', 'Contribute', 'Learn Lean']) {
      expect(within(nav).queryByRole('link', { name })).not.toBeInTheDocument();
      expect(
        within(screen.getByRole('navigation', { name: 'Footer' })).getByRole('link', { name }),
      ).toBeInTheDocument();
    }
    expect(
      within(screen.getByRole('contentinfo')).getByRole('link', { name: 'Policy' }),
    ).toHaveAttribute('href', '/policy');
  });
});
