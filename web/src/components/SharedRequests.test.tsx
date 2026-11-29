import { act, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it } from 'vitest';
import type { SharedFormalizationRequest } from '../api/types';
import { setLocale } from '../i18n/locale';
import production from '../test/participationRequests.json';
import { fakeApi, renderWithApp } from '../test/render';
import { SharedRequests } from './SharedRequests';

// Public response observed 2026-11-29: source/admission evidence remains upstream.
// Retain the exact curation, target and source identities; omit issue bodies/comments.
const requests = production.requests as SharedFormalizationRequest[];

function openRequest(number: number) {
  window.history.replaceState(null, '', `/formalizations?view=list&request=${number}`);
  renderWithApp(
    <SharedRequests />,
    fakeApi({
      sharedFormalizationRequests: async () => ({ revision: 140, ...production, requests }),
    }),
  );
}

it('separates current ready status and its exact source from historical preparation and the known 404', async () => {
  const ready = requests.find((row) => row.number === 563)!;
  openRequest(563);
  expect(await screen.findByText('Ready for a Lean proof')).toBeVisible();
  expect(screen.getByRole('link', { name: 'Write a proof on GitHub' })).toBeVisible();
  const user = userEvent.setup();
  await user.click(screen.getByText('Reusable evidence and its limits'));
  const readiness = screen.getByText(
    'This fixed statement has been independently reviewed and admitted for proof contributions. A verified Lean proof is still needed.',
  );
  expect(readiness).toBeVisible();
  const earlier = screen.getByText(/This is an author-side preparation, awaiting/);
  expect(earlier).not.toBeVisible();
  expect(screen.queryByText('Remaining preparation')).not.toBeInTheDocument();

  await user.click(screen.getByText('References and credit'));
  const references = within(screen.getByText('References and credit').closest('details')!);
  expect(references.getByRole('link', { name: 'Mathematical source' })).toHaveAttribute(
    'href',
    ready.contribution_target!.source_url,
  );
  expect(references.getByText(ready.curated_target!.credit)).toBeVisible();
  expect(
    references.getByRole('link', { name: 'Earlier references in the original request' }),
  ).toHaveAttribute('href', ready.url);
  // This recorded secondary reference really returns 404. Do not endorse it or
  // synthesize a replacement route; the admitted source already resolves exactly.
  expect(ready.curated_target!.references).toContain(
    'https://papers.trureturing.org/hanna-a381355/en/README.html',
  );
  expect(
    document.querySelector('a[href="https://papers.trureturing.org/hanna-a381355/en/README.html"]'),
  ).toBeNull();

  await user.click(screen.getByText('Earlier preparation notes'));
  expect(earlier).toBeVisible();
  expect(
    screen.getByText(
      'These notes record the earlier preparation stage. Any checks described as pending refer to that stage.',
    ),
  ).toBeVisible();
  act(() => setLocale('zh'));
  expect(
    screen.getByText('这个固定命题已经独立核查并获准开放证明投稿，仍需贡献并验证 Lean 证明。'),
  ).toBeVisible();
  expect(screen.getByText('早期准备记录')).toBeVisible();
  expect(screen.getByRole('link', { name: '原始请求中的早期参考来源' })).toHaveAttribute(
    'href',
    ready.url,
  );
});

it('keeps current preparing evidence and audit gaps actionable without claiming admission', async () => {
  openRequest(7);
  expect(
    await screen.findByRole('heading', { name: 'This statement is being prepared' }),
  ).toBeVisible();
  expect(screen.getByRole('heading', { name: 'Remaining preparation' })).toBeVisible();
  expect(
    screen.getByText(/Obtain a separate source-correspondence and nonvacuity audit/),
  ).toBeVisible();
  await userEvent.click(screen.getByText('Reusable evidence and its limits'));
  expect(screen.getByText(/A keyword search does not exclude/)).toBeVisible();
  expect(screen.queryByText('Earlier preparation notes')).not.toBeInTheDocument();
  expect(screen.queryByText(/admitted for proof contributions/)).not.toBeInTheDocument();
  expect(screen.queryByRole('link', { name: 'Write a proof on GitHub' })).not.toBeInTheDocument();
  expect(screen.getByRole('link', { name: 'Discuss this result' })).toBeVisible();
});

it('keeps a current contributed proof awaiting library review while preserving its earlier evidence', async () => {
  const contributed = requests.find((row) => row.number === 735)!;
  openRequest(735);
  expect(await screen.findByText('Proof contributed · awaiting library review')).toBeVisible();
  expect(screen.getByRole('link', { name: 'Read the contributed proof' })).toHaveAttribute(
    'href',
    contributed.lean_source,
  );
  await userEvent.click(screen.getByText('Reusable evidence and its limits'));
  expect(
    screen.getByText('A proof has been contributed; shared-library review is still pending.'),
  ).toBeVisible();
  const earlier = screen.getByText(/Compared against canonical shared request #735/);
  expect(earlier).not.toBeVisible();
  await userEvent.click(screen.getByText('Earlier preparation notes'));
  expect(earlier).toBeVisible();
  expect(screen.queryByText(/admitted for proof contributions/)).not.toBeInTheDocument();
  expect(screen.queryByText(/A verified Lean proof is still needed/)).not.toBeInTheDocument();
  expect(screen.queryByRole('link', { name: 'Write a proof on GitHub' })).not.toBeInTheDocument();
  expect(screen.queryByText(/The exact Lean target is being prepared/)).not.toBeInTheDocument();
});
