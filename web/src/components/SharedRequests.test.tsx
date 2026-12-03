import { act, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it } from 'vitest';
import type { SharedFormalizationRequest } from '../api/types';
import { setLocale } from '../i18n/locale';
import production from '../test/participationRequests.json';
import { fakeApi, renderWithApp } from '../test/render';
import { SharedRequests } from './SharedRequests';
import {
  request737,
  paper737,
  originalProof737,
  legacyReadyRequests,
} from '../test/paper737Fixture';

// Public response observed 2026-11-29: source/admission evidence remains upstream.
// Retain the exact curation, target and source identities; omit issue bodies/comments.
const requests = production.requests as SharedFormalizationRequest[];

function openRequest(number: number, rows = requests) {
  window.history.replaceState(null, '', `/formalizations?view=list&request=${number}`);
  renderWithApp(
    <SharedRequests />,
    fakeApi({
      sharedFormalizationRequests: async () => ({ revision: 140, ...production, requests: rows }),
    }),
  );
}

const historicalPreparation =
  'The reviewer component identifies the original author preparation operation, not an independent approval. The preserved audit covers the original proposal; independent audit of this compatibility revision is pending.';
const transferScope =
  'A short useful next target after #274 is available: spectral decomposition and multilinearity transfer the whole bound.';
const oldPreparation =
  'It remains preparing until the projection supplier or an independent complete proof is actually admitted, not just cited.';
const draftLine =
  '/- Author-side closed statement draft; NOT elaborated, audited, admitted, or ready.';
const leanPreview = [
  'import Mathlib',
  '/-',
  '   Complete note.tex at 27ffa42e81db48a2904e1560f6b1c6dd4a105566.',
  '   Index r represents the positive measurement length n=r+1. -/',
  '/-- doubled counts keep the odd r*x case exact. -/',
  '/-- Glaisher (1900). -/',
  '/-- Independent sharpness remains open. -/',
  'def wishpool_target_prop : Prop := ∀ r : ℕ, r < r + 1',
].join('\n');
const savedLean = leanPreview
  .replace('\n/-\n', '\n' + draftLine + '\n')
  .replace('/-- doubled counts', '/-- Author-side draft only; doubled counts')
  .replace('Glaisher (1900).', 'Glaisher (1900): author-side unelaborated fixed-statement draft.');

function readyReaderRow(number: number, scope: string): SharedFormalizationRequest {
  const ready = requests.find((row) => row.number === 563)!;
  const curated = ready.curated_target!;
  const target = ready.contribution_target!;
  return {
    ...ready,
    number,
    curated_target: {
      ...curated,
      contribution: undefined,
      translations: {},
    },
    contribution_target: { ...target, lean: savedLean, review: { ...target.review, scope } },
  };
}

it.each([
  ['escaped line breaks', '\\n\\n'],
  ['literal line breaks', '\n\n'],
])('omits the exact legacy readiness notes with %s in both ready readers', async (_, separator) => {
  const row = readyReaderRow(
    275,
    transferScope + ' ' + oldPreparation + separator + historicalPreparation,
  );
  const original = structuredClone(row);
  openRequest(275, [row]);
  expect(await screen.findByText('Ready for a Lean proof')).toBeVisible();

  const user = userEvent.setup();
  await user.click(screen.getByText('Prerequisites and proof plan'));
  const plan = within(screen.getByText('Prerequisites and proof plan').closest('details')!);
  expect(plan.getByText(transferScope)).toBeVisible();

  await user.click(screen.getByText('Complete Lean statement and assumptions'));
  const complete = screen.getByText('Complete Lean statement and assumptions').closest('details')!;
  expect(within(complete).getByText(transferScope)).toBeVisible();
  expect(complete.querySelector('code')?.textContent).toBe(leanPreview);
  expect(
    screen.queryByText(/It remains preparing|independent audit of this compatibility/),
  ).toBeNull();

  await user.click(screen.getByText('References and credit'));
  const references = within(screen.getByText('References and credit').closest('details')!);
  expect(references.getByText(row.curated_target!.credit)).toBeVisible();
  expect(references.getByRole('link', { name: 'Mathematical source' })).toHaveAttribute(
    'href',
    original.contribution_target!.source_url,
  );
  expect(row).toEqual(original);
});

it('keeps unfamiliar audit qualifications and their Lean source preview verbatim', async () => {
  const scope =
    transferScope +
    ' ' +
    oldPreparation +
    '\\n\\nIndependent verification of the endpoint remains pending.';
  openRequest(275, [readyReaderRow(275, scope)]);
  await screen.findByText('Ready for a Lean proof');
  await userEvent.click(screen.getByText('Complete Lean statement and assumptions'));
  const complete = screen.getByText('Complete Lean statement and assumptions').closest('details')!;
  expect(within(complete).getByText(scope)).toBeVisible();
  expect(complete.querySelector('code')?.textContent).toBe(savedLean);
});

it('separates current ready status and its exact source from historical preparation and the known 404', async () => {
  const ready = requests.find((row) => row.number === 563)!;
  openRequest(563);
  expect(await screen.findByText('Ready for a Lean proof')).toBeVisible();
  expect(screen.getByRole('link', { name: 'Open proof workspace' })).toHaveAttribute(
    'href',
    'https://github.com/mathesis-papers/contribute/tree/main',
  );
  expect(screen.getByText(`proofs/${ready.contribution_target!.id}/Solution.lean`)).toBeVisible();
  expect(
    screen.getByText(`proofs/${ready.contribution_target!.id}/Modules/**/*.lean`),
  ).toBeVisible();
  expect(screen.getByRole('button', { name: 'Copy instructions for your AI' })).toBeVisible();
  expect(screen.queryByText('Requested by')).not.toBeInTheDocument();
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
  expect(screen.queryByRole('link', { name: 'Open proof workspace' })).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: 'Copy instructions for your AI' }),
  ).not.toBeInTheDocument();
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
  expect(screen.queryByRole('link', { name: 'Open proof workspace' })).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: 'Copy instructions for your AI' }),
  ).not.toBeInTheDocument();
  expect(screen.queryByText(/The exact Lean target is being prepared/)).not.toBeInTheDocument();
});

it('keeps actual 737 awaiting library review primary beside a checked paper replay with zero new intake', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list&request=737');
  const canonical = { ...requests.find((row) => row.number === 737)!, ...request737 };
  renderWithApp(
    <SharedRequests />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: canonical.updated_at,
        requests: [canonical],
        paper_targets: [{ ...paper737, state: 'verified', proofs: [originalProof737] }],
      }),
    }),
  );
  expect(await screen.findByText('Proof contributed · awaiting library review')).toBeVisible();
  expect(screen.getByText('Verified in Lean')).toBeVisible();
  expect(screen.getByRole('link', { name: 'Original verification receipt' })).toHaveAttribute(
    'href',
    originalProof737.receipt_url,
  );
  expect(screen.getByRole('link', { name: 'Original proof contribution' })).toHaveAttribute(
    'href',
    originalProof737.pull_url,
  );
  expect(screen.getByRole('link', { name: 'Read the checked proof' })).toHaveAttribute(
    'href',
    originalProof737.proof_url,
  );
  expect(screen.getByRole('link', { name: 'CI run' })).toHaveAttribute(
    'href',
    originalProof737.run_url,
  );
  expect(screen.getByRole('link', { name: originalProof737.contributor.login })).toHaveAttribute(
    'href',
    originalProof737.contributor.url,
  );
  expect(screen.getByRole('link', { name: 'Read the contributed proof' })).toHaveAttribute(
    'href',
    request737.lean_source,
  );
  expect(screen.queryByText('Ready for a Lean proof')).toBeNull();
  expect(screen.queryByText('Merged contribution')).toBeNull();
  expect(screen.queryByRole('link', { name: 'Open proof workspace' })).toBeNull();
  expect(screen.queryByRole('link', { name: 'Contribute in the paper repository' })).toBeNull();
  expect(screen.queryByRole('button', { name: 'Copy instructions for your AI' })).toBeNull();
  act(() => setLocale('zh'));
  expect(screen.getByText('已贡献证明 · 等待知识库收录')).toBeVisible();
  expect(screen.getByRole('link', { name: '原始核验凭证' })).toHaveAttribute(
    'href',
    originalProof737.receipt_url,
  );
});

it('retains all 22 legacy ready targets and order when the actual preparing alias is added', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list');
  const rows = [...legacyReadyRequests, request737];
  renderWithApp(
    <SharedRequests />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request737.updated_at,
        requests: rows,
        paper_targets: [paper737],
      }),
    }),
  );
  expect(await screen.findByText(/22 ready targets/)).toBeVisible();
  const expected = rows.filter((row) => row.contribution_target).map((row) => row.number);
  const links = [...document.querySelectorAll('.formalization-request-heading')];
  expect(
    links.map((link) =>
      Number(new URL((link as HTMLAnchorElement).href).searchParams.get('request')),
    ),
  ).toEqual(expected);
  expect(screen.queryByRole('link', { name: paper737.reading.title })).toBeNull();
});

it('does not turn a stale explicit alias into an independent ready or checked task', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list');
  renderWithApp(
    <SharedRequests />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 2,
        observed_at: request737.updated_at,
        requests: [{ ...request737, source_digest: 'e'.repeat(64) }],
        paper_targets: [{ ...paper737, state: 'verified', proofs: [originalProof737] }],
      }),
    }),
  );
  expect(await screen.findByText(/0 ready targets/)).toBeVisible();
  await userEvent.selectOptions(screen.getByLabelText('Status'), 'checked');
  expect(screen.queryByRole('link', { name: paper737.reading.title })).toBeNull();
  expect(screen.queryByText('Verified in Lean')).toBeNull();
});
