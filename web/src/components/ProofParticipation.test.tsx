import { act, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import type { PaperProofTarget } from '../api/types';
import { setLocale } from '../i18n/locale';
import { coefficientRequest } from '../test/priorityFixtures';
import { fakeApi, renderWithApp } from '../test/render';
import { ProofParticipation } from './ProofParticipation';

// Synthetic UI data; these tests issue no proof receipt or research credit.
const repository = 'https://github.com/example/finite-bound';
const target: PaperProofTarget = {
  identity: 'example/finite-bound:bound',
  id: 'bound',
  work: 'finite-bound',
  version: 1,
  paper_title: 'A finite bound',
  authors: ['Source Author'],
  source_authors: ['Source Author'],
  prior_credit: 'The original argument is in Theorem 1.',
  primary: true,
  kind: 'open_question',
  state: 'ready',
  reading: {
    title: 'The bound',
    statement: 'An exact fixed proposition.',
    value: 'A reusable estimate.',
  },
  source_url: `${repository}/blob/${'a'.repeat(40)}/note.tex`,
  source_location: 'Theorem 1',
  repository_url: repository,
  target_url: `${repository}/blob/${'b'.repeat(40)}/lean/targets/bound/Target.lean`,
  solution_path: 'lean/proofs/bound/Solution.lean',
  contribution_url: `${repository}/tree/research/next/lean`,
};

it('lets a newcomer use their own AI from the visible paper route, with exact scope and outcome evidence', async () => {
  const user = userEvent.setup();
  const api = fakeApi();
  renderWithApp(<ProofParticipation paperTarget={target} />, api);
  expect(screen.getByRole('link', { name: 'Contribute in the paper repository' })).toHaveAttribute(
    'href',
    target.contribution_url,
  );
  expect(screen.getByText(target.solution_path!)).toBeVisible();
  expect(screen.getByText('lean/proofs/bound/Modules/**/*.lean')).toBeVisible();
  expect(screen.getByText('example/finite-bound:research/next')).toBeVisible();
  expect(screen.getByText(/Read Checks → Mathesis paper proof/)).toBeVisible();
  expect(screen.getByText('You can submit a proof or a disproof.')).toBeVisible();
  expect(screen.queryByText('Shared-request coordination')).not.toBeInTheDocument();
  await user.click(screen.getByRole('button', { name: 'Copy instructions for your AI' }));
  expect(screen.getByRole('status')).toHaveTextContent('Copied');
  const prompt = await navigator.clipboard.readText();
  expect(prompt).toContain(encodeURIComponent(target.identity));
  expect(prompt).toContain(target.source_url);
  expect(prompt).toContain(target.target_url);
  expect(prompt).toContain('lean/proofs/bound/Solution.lean');
  expect(prompt).toContain('lean/proofs/bound/Modules/**/*.lean');
  expect(prompt).toContain('against example/finite-bound:research/next');
  expect(prompt).toContain('Mathesis paper proof result for this revision');
  expect(prompt).toContain('original outcome (proved, disproved, rejected or pending)');
  expect(prompt).toContain('original independent verification receipt link');
  expect(prompt).toContain('green maintenance, elaboration or unrelated-target check');
  expect(prompt).toContain('Do not use sorry or add axioms');
  expect(prompt).toContain(
    'Preserve the fixed statement, registry, dependencies, environment, CI, licenses and prior credit',
  );
  expect(prompt).toContain(
    'Eligible contributions enter the global leaderboard under its eligibility rules',
  );
  expect(prompt).not.toMatch(/\/new\/|\/claim|trureturing-requests|mathesis-papers\/contribute/);
  expect(api.submitAttempt).not.toHaveBeenCalled();
  expect(api.submitFormalization).not.toHaveBeenCalled();
});

it('provides accessible clipboard failure recovery in Chinese without hiding the paper submission route', async () => {
  const user = userEvent.setup();
  renderWithApp(<ProofParticipation paperTarget={target} />, fakeApi());
  act(() => setLocale('zh'));
  vi.spyOn(navigator.clipboard, 'writeText').mockRejectedValueOnce(new Error('clipboard denied'));
  await user.click(screen.getByRole('button', { name: '复制给自己 AI 的指令' }));
  expect(screen.getByRole('status')).toHaveTextContent('暂时无法自动复制');
  const instructions = screen.getByText('查看给自己 AI 的指令').parentElement!;
  expect(instructions).toHaveAttribute('open');
  expect(instructions.querySelector('pre')).toBeVisible();
  expect(instructions).toHaveTextContent('向 example/finite-bound:research/next 提交');
  expect(instructions).toHaveTextContent('本次提交的实际结果');
  expect(instructions).toHaveTextContent('原始独立核验凭证链接');
  expect(screen.getByRole('link', { name: '在论文仓库提交证明' })).toBeVisible();
  await user.click(screen.getByText('证明规则与本地准备'));
  expect(screen.getByText('mathesis-proof-harness paper-prepare . bound')).toBeVisible();
  expect(screen.getByText(/若已安装与仓库固定版本一致/)).toBeVisible();
});

it('keeps canonical shared coordination separate from exact proof acceptance, including Chinese AI instructions', async () => {
  const user = userEvent.setup();
  renderWithApp(<ProofParticipation row={coefficientRequest} />, fakeApi());
  expect(screen.getByRole('link', { name: 'Open proof workspace' })).toHaveAttribute(
    'href',
    'https://github.com/mathesis-papers/contribute/tree/main',
  );
  expect(
    screen.getByText(/Include this target link. Read Checks → Mathesis contribution/),
  ).toBeVisible();
  expect(
    screen.getByText(/Shared-request completion and eligible ranking still follow/),
  ).toBeVisible();
  expect(
    screen.getByRole('link', { name: 'Coordinate on the original request' }),
  ).not.toBeVisible();
  await user.click(screen.getByText('Shared-request coordination'));
  expect(screen.getByRole('link', { name: 'Coordinate on the original request' })).toHaveAttribute(
    'href',
    `${coefficientRequest.url}#new_comment_field`,
  );
  expect(screen.getByText(/A claim coordinates work; it does not verify a proof/)).toBeVisible();
  await user.click(screen.getByRole('button', { name: 'Copy instructions for your AI' }));
  const englishPrompt = await navigator.clipboard.readText();
  const fixed = coefficientRequest.contribution_target!;
  expect(englishPrompt).toContain(
    `https://github.com/mathesis-papers/contribute/blob/${fixed.revision}/targets/${fixed.id}/Target.lean`,
  );
  expect(englishPrompt).toContain(
    `https://github.com/mathesis-papers/contribute/blob/${fixed.revision}/CONTRIBUTING.md`,
  );
  expect(englishPrompt).toContain(fixed.source_url);
  expect(englishPrompt).toContain(`proofs/${fixed.id}/Solution.lean`);
  expect(englishPrompt).toContain(`proofs/${fixed.id}/Modules/**/*.lean`);
  expect(englishPrompt).toContain(
    'Preserve the fixed statement, registry, dependencies, environment, checks, licenses and prior credit',
  );
  expect(englishPrompt).toContain('Do not use sorry or add axioms');
  expect(englishPrompt).toContain('Checks → Mathesis contribution for this revision');
  expect(englishPrompt).toContain('retaining the original receipt link');
  expect(englishPrompt).toContain('green maintenance, elaboration or unrelated-target check');
  expect(englishPrompt).not.toMatch(/\/new\//);
  act(() => setLocale('zh'));
  await user.click(screen.getByRole('button', { name: '复制给自己 AI 的指令' }));
  const prompt = await navigator.clipboard.readText();
  expect(prompt).toContain(coefficientRequest.url);
  expect(prompt).toContain(coefficientRequest.contribution_target!.revision);
  expect(prompt).toContain('proofs/request-563/Modules/**/*.lean');
  expect(prompt).toContain('向 mathesis-papers/contribute:main 提交');
  expect(prompt).toContain('Checks → Mathesis contribution');
  expect(prompt).toContain('认领只用于协调，不代表证明已接纳');
  expect(prompt).toContain('共享库收录规则');
  await user.click(screen.getByText('证明规则与本地准备'));
  expect(screen.getByText('mathesis-proof-harness prepare . request-563')).toBeVisible();
});
