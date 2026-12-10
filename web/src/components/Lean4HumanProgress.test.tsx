import { screen, waitFor, within } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { ApiError } from '../api/client';
import type { ExternalProgress } from '../api/exploration';
import { setLocale } from '../i18n/locale';
import { projectNotes } from '../lib/projectNotes';
import { PublishedNotePage } from '../pages/PublishedNote';
import { fakeApi, renderWithApp } from '../test/render';
import { SourceLean4HumanProgress } from './Lean4HumanProgress';

const repository = (problem: string) => `https://github.com/lean4human/${problem}`;

function delivery(
  target: string,
  problem: string,
  status: 'unproved' | 'proved' | 'disproved',
  proofs: ExternalProgress['observation']['proofs'] = [],
): ExternalProgress {
  return {
    observation_sha256: `observation-${target}`,
    delivery_binding: {
      admission: 'automatic',
      observation_sha256: `observation-${target}`,
      bound_at: '2026-12-10T00:00:00Z',
    },
    last_read_state: 'complete',
    last_checked_at: 1796908314,
    observation: {
      origin: {
        work: 'collected-work',
        version: 2,
        identity: `mathesis-papers/collected/${target}`,
        target: {
          id: target,
          reading: { en: { title: `Result ${target}` }, zh: { title: `结果 ${target}` } },
        },
      },
      reported_status: status,
      evidence_kind: 'receiver_public_report',
      kernel_receipt: null,
      mathesis_proof_admission: false,
      mathesis_credit: false,
      receiver: { repository_url: repository(problem), problem_id: problem },
      proofs,
    },
  };
}

const proved = delivery('second', 'L4H-20261209-175553-765C-Second', 'proved', [
  {
    proofSha: '9'.repeat(40),
    proofUrl: `${repository('L4H-20261209-175553-765C-Second')}/commit/${'9'.repeat(40)}`,
    verdict: 'proved',
    runUrl: `${repository('L4H-20261209-175553-765C-Second')}/actions/runs/42/attempts/1`,
    pullRequestNumber: '7',
    pullRequestUrl: `${repository('L4H-20261209-175553-765C-Second')}/pull/7`,
    author: { githubId: '1234', login: 'OriginalSolver' },
  },
]);
const rows = [
  delivery('first', 'L4H-20261209-175553-765C-First', 'unproved'),
  proved,
  delivery('third', 'L4H-20261209-175553-765C-Third', 'disproved', [
    {
      proofSha: 'a'.repeat(40),
      proofUrl: `${repository('L4H-20261209-175553-765C-Third')}/commit/${'a'.repeat(40)}`,
      verdict: 'disproved',
      runUrl: null,
      pullRequestNumber: null,
      pullRequestUrl: null,
      author: null,
    },
  ]),
];

afterEach(() => setLocale('en'));

it('shows each delivered target with its problem, repository, reported status, proofs and last check', async () => {
  const progress = vi.fn(async () => rows);
  renderWithApp(
    <SourceLean4HumanProgress work="collected-work" />,
    fakeApi({ preparedSourceProgress: progress }),
  );
  expect(await screen.findByRole('heading', { name: 'Lean4Human progress' })).toBeVisible();
  expect(progress).toHaveBeenCalledWith('collected-work', expect.anything());
  expect(
    screen.getByText(/No archived kernel receipt, Mathesis proof admission or Mathesis credit/),
  ).toBeVisible();

  const first = screen.getByRole('heading', { name: 'Result first' }).closest('article')!;
  expect(within(first).getByRole('link', { name: 'Result first' })).toHaveAttribute(
    'href',
    '/formalizations?view=list&prepared=mathesis-papers%2Fcollected%2Ffirst',
  );
  expect(
    within(first).getByText(/Lean4Human problem L4H-20261209-175553-765C-First/),
  ).toBeVisible();
  expect(
    within(first).getByRole('link', { name: 'Original Lean4Human repository' }),
  ).toHaveAttribute('href', repository('L4H-20261209-175553-765C-First'));
  expect(within(first).getByText(/Version 2 · Receiver public report: unproved/)).toBeVisible();
  expect(within(first).queryByRole('list')).toBeNull();
  expect(within(first).getByText(/Last checked/)).toHaveTextContent('10 Dec 2026, 13:11 UTC');

  const second = screen.getByRole('heading', { name: 'Result second' }).closest('article')!;
  expect(within(second).getByText(/Receiver public report: proved/)).toBeVisible();
  expect(within(second).getByRole('link', { name: 'Proved · commit 9999999' })).toHaveAttribute(
    'href',
    proved.observation.proofs[0]!.proofUrl,
  );
  expect(within(second).getByText(/OriginalSolver \(GitHub 1234\)/)).toBeVisible();
  expect(within(second).getByRole('link', { name: 'Pull request #7' })).toHaveAttribute(
    'href',
    `${repository('L4H-20261209-175553-765C-Second')}/pull/7`,
  );
  expect(within(second).getByRole('link', { name: 'Reported run' })).toHaveAttribute(
    'href',
    `${repository('L4H-20261209-175553-765C-Second')}/actions/runs/42/attempts/1`,
  );

  const third = screen.getByRole('heading', { name: 'Result third' }).closest('article')!;
  expect(within(third).getByText(/Receiver public report: disproved/)).toBeVisible();
  expect(within(third).getByText(/Attribution unavailable/)).toBeVisible();
  expect(within(third).queryByRole('link', { name: /Pull request/ })).toBeNull();
});

it('keeps the earlier attributed proof report and marks an incomplete latest read', async () => {
  const late: ExternalProgress = {
    ...proved,
    last_read_state: 'unavailable_or_mismatched',
    observation: {
      ...proved.observation,
      proofs: [{ ...proved.observation.proofs[0]!, author: null }],
    },
    proof_reports: [
      { proof: proved.observation.proofs[0]!, observation_sha256: 'observation-earlier' },
    ],
  };
  renderWithApp(
    <SourceLean4HumanProgress work="collected-work" />,
    fakeApi({ preparedSourceProgress: vi.fn(async () => [late]) }),
  );
  expect(await screen.findByText(/OriginalSolver \(GitHub 1234\)/)).toBeVisible();
  expect(screen.queryByText(/Attribution unavailable/)).toBeNull();
  expect(
    screen.getByText(/The latest read was unavailable or mismatched; the status shown is the last/),
  ).toBeVisible();
});

it('narrows the progress of a work to one prepared target', async () => {
  renderWithApp(
    <SourceLean4HumanProgress work="collected-work" identity="mathesis-papers/collected/second" />,
    fakeApi({ preparedSourceProgress: vi.fn(async () => rows) }),
  );
  expect(await screen.findByText(/Receiver public report: proved/)).toBeVisible();
  expect(screen.getAllByRole('article')).toHaveLength(1);
  expect(screen.queryByRole('heading', { name: 'Result second' })).toBeNull();
  expect(screen.queryByText(/765C-First/)).toBeNull();
});

it('shows nothing without a matched delivery or a publicly readable source', async () => {
  const empty = vi.fn(async () => []);
  const first = renderWithApp(
    <SourceLean4HumanProgress work="collected-work" />,
    fakeApi({ preparedSourceProgress: empty }),
  );
  await waitFor(() => expect(empty).toHaveBeenCalled());
  expect(first.container).toBeEmptyDOMElement();
  first.unmount();

  const missing = vi.fn(() =>
    Promise.reject(new ApiError({ status: 404, code: 'not_found', detail: 'no public source' })),
  );
  const second = renderWithApp(
    <SourceLean4HumanProgress work="private-work" />,
    fakeApi({ preparedSourceProgress: missing }),
  );
  await waitFor(() => expect(missing).toHaveBeenCalled());
  expect(second.container).toBeEmptyDOMElement();
  second.unmount();

  const other = renderWithApp(
    <SourceLean4HumanProgress work="collected-work" identity="mathesis-papers/collected/absent" />,
    fakeApi({ preparedSourceProgress: vi.fn(async () => rows) }),
  );
  await waitFor(() => expect(other.container).toBeEmptyDOMElement());
});

it('uses Simplified Chinese interface copy and the Chinese target title', async () => {
  setLocale('zh');
  renderWithApp(
    <SourceLean4HumanProgress work="collected-work" />,
    fakeApi({ preparedSourceProgress: vi.fn(async () => rows) }),
  );
  expect(await screen.findByRole('heading', { name: 'Lean4Human 进展' })).toBeVisible();
  const second = screen.getByRole('heading', { name: '结果 second' }).closest('article')!;
  expect(within(second).getByText(/第 2 版 · 接收方公开报告：已证明/)).toBeVisible();
  expect(within(second).getByRole('link', { name: '已证明 · 提交 9999999' })).toBeVisible();
  expect(within(second).getByRole('link', { name: '合并请求 #7' })).toBeVisible();
  expect(within(second).getByRole('link', { name: 'Lean4Human 原始仓库' })).toBeVisible();
  expect(within(second).getByText(/最近检查于/)).toBeVisible();
});

it('shows the progress of a collected paper on its paper page', async () => {
  const note = projectNotes[0]!;
  const progress = vi.fn(async () => [proved]);
  renderWithApp(<PublishedNotePage id={note.id} />, fakeApi({ preparedSourceProgress: progress }));
  expect(await screen.findByRole('heading', { name: 'Lean4Human progress' })).toBeVisible();
  expect(progress).toHaveBeenCalledWith(note.id, expect.anything());
  expect(screen.getByText(/Lean4Human problem L4H-20261209-175553-765C-Second/)).toBeVisible();
  expect(screen.getByRole('link', { name: 'Pull request #7' })).toBeVisible();
});
