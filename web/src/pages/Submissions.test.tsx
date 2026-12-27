import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import { author, submission, editor } from '../test/fixtures';
import { fakeApi, renderWithApp } from '../test/render';
import { SubmissionsPage } from './Submissions';
const delivered = {
  round: 3,
  version: 1,
  claims_revision: 1,
  delivered_at: '2026-10-27T21:00:00Z',
  in_progress: false,
  interrupted: false,
  has_execution_limits: false,
};
const paper = {
  ...submission,
  purpose: 'review_only' as const,
  status: { state: 'review_complete' as const },
};
it('shows an interrupted review in My work while the submission remains in review', async () => {
  const api = fakeApi(
    {
      listSubmissions: vi.fn(async () => ({ items: [submission], next_before: null })),
      reviewSummary: vi.fn(async () => ({ ...delivered, delivered_at: null, interrupted: true })),
    },
    author,
  );
  renderWithApp(<SubmissionsPage scope="mine" />, api);
  expect(await screen.findByText('Review interrupted')).toBeVisible();
  expect(screen.queryByText('In review')).toBeNull();
  expect(api.referee).not.toHaveBeenCalled();
});

it('shows a pending preflight delay in My work from the summary alone', async () => {
  const api = fakeApi(
    {
      listSubmissions: vi.fn(async () => ({ items: [submission], next_before: null })),
      reviewSummary: vi.fn(async () => ({
        ...delivered,
        delivered_at: null,
        in_progress: true,
        waiting_since: '2026-11-19T01:00:00Z',
      })),
    },
    author,
  );
  renderWithApp(<SubmissionsPage scope="mine" />, api);
  expect(await screen.findByText('Review temporarily delayed')).toBeVisible();
  expect(screen.queryByText('Review interrupted')).toBeNull();
  expect(api.referee).not.toHaveBeenCalled();
});

it('loads only the small current summary and shows a delivered report', async () => {
  const reviewSummary = vi.fn(async () => delivered);
  const api = fakeApi(
    { listSubmissions: vi.fn(async () => ({ items: [paper], next_before: null })), reviewSummary },
    author,
  );
  renderWithApp(<SubmissionsPage scope="mine" />, api);
  expect(await screen.findByText('Report ready')).toBeVisible();
  expect(screen.queryByText(/Review progress unavailable/)).toBeNull();
  expect(api.referee).not.toHaveBeenCalled();
  expect(reviewSummary).toHaveBeenCalledOnce();
  window.dispatchEvent(new Event('focus'));
  expect(reviewSummary).toHaveBeenCalledOnce();
});
it('distinguishes loading and network failures from failed reviews, and supports retry', async () => {
  let reject!: (error: Error) => void;
  const reviewSummary = vi
    .fn()
    .mockImplementationOnce(
      () =>
        new Promise((_resolve, no) => {
          reject = no;
        }),
    )
    .mockResolvedValue(delivered);
  renderWithApp(
    <SubmissionsPage scope="mine" />,
    fakeApi(
      {
        listSubmissions: vi.fn(async () => ({ items: [paper], next_before: null })),
        reviewSummary,
      },
      author,
    ),
  );
  expect(await screen.findByText('Loading review status…')).toBeVisible();
  await waitFor(() => expect(reviewSummary).toHaveBeenCalledOnce());
  await act(async () => reject(new Error('Network unavailable')));
  expect(await screen.findByText('Review status could not be loaded')).toBeVisible();
  expect(screen.queryByText('Review interrupted')).toBeNull();
  await userEvent.click(screen.getByRole('button', { name: 'Retry status' }));
  expect(await screen.findByText('Report ready')).toBeVisible();
});
it('uses the staff route and qualifies delivered reports with limits', async () => {
  renderWithApp(
    <SubmissionsPage scope="queue" />,
    fakeApi(
      {
        listSubmissions: vi.fn(async () => ({ items: [paper], next_before: null })),
        reviewSummary: vi.fn(async () => ({ ...delivered, has_execution_limits: true })),
      },
      editor,
    ),
  );
  const row = (await screen.findByRole('link', { name: paper.title })).closest('li')!;
  expect(within(row).getByRole('link')).toHaveAttribute('href', `/staff/submissions/${paper.id}`);
  expect(await within(row).findByText('Report ready')).toBeVisible();
  expect(row).toHaveTextContent('checks remain incomplete');
});

it.each(['publication', 'review_only'] as const)(
  'keeps a delivered internal %s letter pending in My work',
  async (purpose) => {
    const reviewSummary = vi.fn(async () => delivered);
    renderWithApp(
      <SubmissionsPage scope="mine" />,
      fakeApi(
        {
          listSubmissions: vi.fn(async () => ({
            items: [{ ...submission, purpose }],
            next_before: null,
          })),
          reviewSummary,
        },
        author,
      ),
    );
    expect(
      await screen.findByText(purpose === 'review_only' ? 'In review' : 'Awaiting decision'),
    ).toBeVisible();
    expect(screen.queryByText('Report ready')).toBeNull();
    expect(screen.queryByText('The final report is ready to read.')).toBeNull();
    expect(screen.queryByText(/new results?/)).toBeNull();
  },
);

it('removes only the submitter’s withdrawn work and lets them restore it', async () => {
  const withdrawn = { ...submission, status: { state: 'withdrawn' as const } };
  const removed = { ...withdrawn, removed_from_work_at: '2026-11-19T07:00:00Z' };
  let isRemoved = false;
  const api = fakeApi(
    {
      listSubmissions: vi.fn(async (scope) => ({
        items: scope === 'removed' ? (isRemoved ? [removed] : []) : isRemoved ? [] : [withdrawn],
        next_before: null,
      })),
      removeSubmission: vi.fn(async () => {
        isRemoved = true;
        return removed;
      }),
      restoreSubmission: vi.fn(async () => {
        isRemoved = false;
        return withdrawn;
      }),
    },
    author,
  );
  renderWithApp(<SubmissionsPage scope="mine" />, api);
  await userEvent.click(await screen.findByRole('button', { name: 'Remove from my work' }));
  expect(await screen.findByText('You have not submitted work yet.')).toBeVisible();
  await userEvent.click(screen.getByRole('button', { name: 'Removed submissions' }));
  await userEvent.click(await screen.findByRole('button', { name: 'Restore to my work' }));
  expect(await screen.findByText('No removed submissions.')).toBeVisible();
  await userEvent.click(screen.getByRole('button', { name: 'Back to my work' }));
  expect(await screen.findByRole('link', { name: withdrawn.title })).toBeVisible();
  expect(api.removeSubmission).toHaveBeenCalledWith(submission.id);
  expect(api.restoreSubmission).toHaveBeenCalledWith(submission.id);
});

it('shows interrupted reviews to staff and links to recovery without starting it', async () => {
  const api = fakeApi({}, editor);
  const failedAt = '2026-11-19T01:00:00Z';
  vi.mocked(api.interruptedReviews).mockResolvedValueOnce([
    {
      submission: 's-42',
      kind: 'paper',
      purpose: 'review_only',
      status: 'review_complete',
      round: 3,
      stage: 'advice',
      failed_at: failedAt,
      retryable: false,
      restartable: true,
    },
  ]);
  renderWithApp(<SubmissionsPage scope="queue" />, api);
  const section = await screen.findByRole('region', { name: 'Interrupted reviews' });
  const link = await within(section).findByRole('link', { name: 's-42' });
  expect(link).toHaveAttribute('href', '/staff/submissions/s-42');
  const row = link.closest('tr')!;
  expect(row).toHaveTextContent('Private review');
  expect(row).toHaveTextContent('Review complete');
  expect(row.querySelector('time')).toHaveAttribute('datetime', failedAt);
  const cells = within(row)
    .getAllByRole('cell')
    .map((cell) => cell.textContent);
  expect(cells.slice(1, 3)).toEqual(['3', 'Advice']);
  expect(cells.slice(-2)).toEqual(['No', 'Yes']);
  await userEvent.click(
    within(section).getByRole('button', { name: 'Refresh interrupted reviews' }),
  );
  expect(await within(section).findByText('No interrupted reviews.')).toBeVisible();
  expect(api.interruptedReviews).toHaveBeenCalledTimes(2);
  expect(api.processingStatus).not.toHaveBeenCalled();
  expect(api.restartReferee).not.toHaveBeenCalled();
});

it('distinguishes automatic, manual and Oracle-blocked recovery for retryable steps', async () => {
  const api = fakeApi({}, editor);
  const failure = {
    kind: 'paper',
    purpose: 'publication',
    status: 'in_review',
    round: 1,
    stage: 'referee',
    failed_at: '2026-11-19T01:00:00Z',
    retryable: true,
    restartable: true,
  } as const;
  vi.mocked(api.interruptedReviews).mockResolvedValueOnce([
    { ...failure, submission: 'automatic', automatic: true },
    { ...failure, submission: 'manual' },
    { ...failure, submission: 'blocked', oracle_blocked: true },
    { ...failure, submission: 'unsettled', restartable: false },
  ]);
  renderWithApp(<SubmissionsPage scope="queue" />, api);
  const section = await screen.findByRole('region', { name: 'Interrupted reviews' });
  expect(await within(section).findByRole('columnheader', { name: 'Recovery' })).toBeVisible();
  for (const [id, label] of [
    ['automatic', 'Automatic retry'],
    ['manual', 'Manual restart'],
    ['blocked', 'Manual restart (Oracle blocked)'],
    ['unsettled', 'No automatic retry'],
  ] as const) {
    const row = within(section).getByRole('link', { name: id }).closest('tr')!;
    expect(within(row).getByRole('cell', { name: label })).toBeVisible();
  }
  expect(api.restartReferee).not.toHaveBeenCalled();
});

it('shows independent internal capacity only to administrators', async () => {
  const processingStatus = vi.fn(async () => [
    {
      lane: 'collection' as const,
      queued: 8,
      running: 1,
      failed: 0,
      retries: 2,
      oldest_queued_at: '2026-11-19T01:00:00Z',
      last_success: null,
      last_failure: {
        submission: 'collected:example:1',
        stage: 'collected_explanation',
        at: '2026-11-19T02:00:00Z',
        reason: 'sandbox_not_ready',
      },
      workers: [
        {
          worker: 'worker',
          capacity: 1,
          workspace: 'wks_internal',
          observed_at: '2026-11-19T02:00:00Z',
          expires_at: '2026-11-19T02:01:30Z',
        },
      ],
    },
  ]);
  const api = fakeApi({ processingStatus }, { ...editor, roles: ['admin'] });
  renderWithApp(<SubmissionsPage scope="queue" />, api);
  await userEvent.click(await screen.findByText('Processing queues'));
  expect(await screen.findByText('Internal paper production')).toBeVisible();
  expect(screen.getByText(/sandbox_not_ready/)).toBeVisible();
  expect(processingStatus).toHaveBeenCalledOnce();
});

it('does not request processing observations for authors', async () => {
  const api = fakeApi({}, author);
  renderWithApp(<SubmissionsPage scope="mine" />, api);
  expect(await screen.findByText('Research submissions')).toBeVisible();
  expect(screen.queryByText('Processing queues')).toBeNull();
  expect(api.processingStatus).not.toHaveBeenCalled();
  expect(api.interruptedReviews).not.toHaveBeenCalled();
});
