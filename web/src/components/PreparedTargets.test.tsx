import { screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { PreparedTargetDetail, PreparedTargets } from './PreparedTargets';
import { fakeApi, renderWithApp } from '../test/render';
import type { PreparedPaperTarget } from '../api/types';

const row: PreparedPaperTarget = {
  identity: 'mathesis-papers/example/window',
  status: 'prepared',
  work: 'example-paper',
  version: 2,
  archive_sha256: 'a'.repeat(64),
  repository: {
    id: 1,
    origin: 'mathesis-papers/example',
    current: 'mathesis-papers/example',
    revision: 'b'.repeat(40),
    tree: 'c'.repeat(40),
  },
  source: {
    kind: 'collected',
    url: 'https://github.com/mathesis-papers/example/blob/' + 'b'.repeat(40) + '/note.tex',
    path: 'note.tex',
    revision: 'b'.repeat(40),
    sha256: 'd'.repeat(64),
    bytes: 10,
    locator: 'Theorem 2',
    authors: ['Original Author'],
    prior_credit: 'Original source contribution.',
  },
  target: {
    id: 'window',
    kind: 'written-result',
    lean: 'import Mathlib\ndef wishpool_target_prop : Prop := True\n',
    sha256: 'e'.repeat(64),
    environment: { lean_toolchain: 'leanprover/lean4:v4.35.0', mathlib_revision: 'f'.repeat(40) },
    reading: {
      zh: {
        title: '条件窗口界',
        statement: '在完整窗口假设下，端点分离。',
        motivation: '给出指定区间的界限。',
        credit: '原始证明给出了不等式。',
        contribution: '整理可重用命题。',
      },
      en: {
        title: 'A conditional window bound',
        statement: 'Under the complete window hypotheses, the endpoints are separated.',
        motivation: 'This bound gives a useful estimate for a specified interval.',
        credit: 'The original proof supplies the inequalities.',
        contribution: 'Give the interval criterion its own reusable formal statement.',
      },
    },
  },
  selection: {
    priority: 'start_here',
    reason: { en: 'A useful first independent target.', zh: '适合首先处理的独立目标。' },
    dependencies: [],
  },
  provenance: {},
  package: { path: `prepared-paper-targets/${'0'.repeat(64)}.json`, sha256: '0'.repeat(64) },
};

afterEach(() => vi.unstubAllGlobals());

it('links a prepared mathematical target to its exact paper version and stable detail', async () => {
  const list = vi.fn(async () => ({ items: [row], next_before: null }));
  renderWithApp(
    <PreparedTargets work={row.work} version={2} />,
    fakeApi({ preparedTargets: list }),
  );
  expect(await screen.findByRole('link', { name: 'A conditional window bound' })).toHaveAttribute(
    'href',
    '/formalizations?view=list&prepared=mathesis-papers%2Fexample%2Fwindow',
  );
  expect(screen.getByRole('link', { name: 'Source paper' })).toHaveAttribute(
    'href',
    '/papers/example-paper?version=2',
  );
  expect(screen.getByText('Check pending')).toBeVisible();
  expect(list).toHaveBeenCalledWith(
    expect.objectContaining({ work: row.work, version: 2 }),
    expect.anything(),
  );
  expect(screen.queryByText('Verified')).not.toBeInTheDocument();
});

it('shows the complete fixed Lean target and attribution without a shared-request dependency', async () => {
  renderWithApp(
    <PreparedTargetDetail identity={row.identity} />,
    fakeApi({ preparedTarget: async () => row }),
  );
  expect(await screen.findByRole('heading', { name: 'A conditional window bound' })).toBeVisible();
  expect(document.querySelector('pre.lean-source code')?.textContent).toBe(row.target.lean);
  expect(screen.getByRole('button', { name: 'Download Lean target' })).toBeVisible();
  expect(screen.getByText(row.target.reading.en.credit)).toBeInTheDocument();
  expect(screen.queryByRole('link', { name: /claim|issue/i })).not.toBeInTheDocument();
});

it('shows the Lean4Human delivery of this exact target on its detail page', async () => {
  const delivered = (identity: string, problem: string) => ({
    observation_sha256: `observation-${problem}`,
    last_read_state: 'complete',
    last_checked_at: 1796908314,
    observation: {
      origin: { work: row.work, version: row.version, identity },
      reported_status: 'unproved',
      evidence_kind: 'receiver_public_report' as const,
      kernel_receipt: null,
      mathesis_proof_admission: false as const,
      mathesis_credit: false as const,
      receiver: { repository_url: `https://github.com/lean4human/${problem}`, problem_id: problem },
      proofs: [],
    },
  });
  const progress = vi.fn(async () => [
    delivered(row.identity, 'L4H-20261209-175553-765C-Window'),
    delivered('mathesis-papers/example/other', 'L4H-20261209-175553-765C-Other'),
  ]);
  renderWithApp(
    <PreparedTargetDetail identity={row.identity} />,
    fakeApi({ preparedTarget: async () => row, preparedSourceProgress: progress }),
  );
  expect(await screen.findByRole('heading', { name: 'Lean4Human progress' })).toBeVisible();
  expect(progress).toHaveBeenCalledWith(row.work, expect.anything());
  expect(screen.getByText(/Lean4Human problem L4H-20261209-175553-765C-Window/)).toBeVisible();
  expect(screen.getByRole('link', { name: 'Original Lean4Human repository' })).toHaveAttribute(
    'href',
    'https://github.com/lean4human/L4H-20261209-175553-765C-Window',
  );
  expect(screen.getByText(/Receiver public report: unproved/)).toBeVisible();
  expect(screen.queryByText(/765C-Other/)).toBeNull();
});

it('refuses a downloaded package that differs from the target version digest', async () => {
  const fetchPackage = vi.fn(async () => new Response('{}', { status: 200 }));
  vi.stubGlobal('fetch', fetchPackage);
  vi.stubGlobal('crypto', { subtle: { digest: async () => new Uint8Array(32).fill(255).buffer } });
  renderWithApp(
    <PreparedTargetDetail identity={row.identity} />,
    fakeApi({ preparedTarget: async () => row }),
  );
  const button = await screen.findByRole('button', { name: 'Download target package' });
  await userEvent.click(button);
  expect(await screen.findByRole('alert')).toHaveTextContent(
    'The target package could not be verified.',
  );
  expect(fetchPackage).toHaveBeenCalledWith(`https://papers.trureturing.org/${row.package.path}`, {
    credentials: 'omit',
    redirect: 'error',
  });
});

it('opens the version-bound original PDF when the target source is derived text', async () => {
  const pdf = '/api/v1/prepared-targets/sources/example-paper/pdf?version=2';
  const derived: PreparedPaperTarget = {
    ...row,
    source: {
      ...row.source,
      reading: {
        protocol: 'mathesis.published-pdf-text.v1',
        receipt_sha256: '1'.repeat(64),
        pdf_sha256: '2'.repeat(64),
        pdf_url: pdf,
      },
    },
  };
  renderWithApp(
    <PreparedTargetDetail identity={row.identity} />,
    fakeApi({ preparedTarget: async () => derived }),
  );
  await screen.findByRole('heading', { name: 'A conditional window bound' });
  await userEvent.click(screen.getByText('Mathematical source and prior work'));
  expect(screen.getByRole('link', { name: 'Read the original manuscript' })).toHaveAttribute(
    'href',
    pdf,
  );
});

it('can return to the first page after a source refresh invalidates its cursor', async () => {
  const list = vi.fn(async ({ before }: { before?: string }) => {
    if (before) throw new Error('prepared target cursor vanished; refresh the first page');
    return { items: [row], next_before: row.identity };
  });
  renderWithApp(
    <PreparedTargets work={row.work} version={2} />,
    fakeApi({ preparedTargets: list }),
  );
  await userEvent.click(await screen.findByRole('button', { name: 'More targets' }));
  expect(await screen.findByRole('alert')).toBeVisible();
  await userEvent.click(screen.getByRole('button', { name: 'First page' }));
  expect(await screen.findByRole('link', { name: 'A conditional window bound' })).toBeVisible();
  expect(list).toHaveBeenLastCalledWith(
    expect.objectContaining({ before: undefined }),
    expect.anything(),
  );
});

const template: NonNullable<PreparedPaperTarget['template']> = {
  schema: 'mathesis.formalization-target-template.v1',
  role: 'main_result',
  status: 'awaiting_formalization',
  fields: {
    definitions: 'Defs text',
    domains: 'Domains text',
    quantifiers: 'Quantifiers text',
    assumptions: 'Assumptions text',
    conclusions: 'Conclusions text',
    boundaries: 'Boundaries text',
    nonvacuity: 'Nonvacuity text',
    why_useful: 'Useful text',
    prerequisites: 'Prerequisites text',
  },
  coverage: { state: 'new', checked: ['paper_repository_targets'], external: 'not_checked' },
  lean_check: {
    state: 'passed',
    checker: 'mathesis.target-elaboration.v1',
    target_sha256: row.target.sha256,
    closed_prop_guard: true,
    checked_at: '2026-12-01T00:00:00Z',
  },
};

it('filters before pagination and resets the cursor when the kind or priority changes', async () => {
  const list = vi.fn(async () => ({ items: [{ ...row, template }], next_before: row.identity }));
  renderWithApp(<PreparedTargets />, fakeApi({ preparedTargets: list }));
  expect(await screen.findByText('Compiles')).toBeVisible();
  expect(screen.queryByText('Defs text')).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'More targets' }));
  expect(list).toHaveBeenLastCalledWith(
    expect.objectContaining({ before: row.identity, limit: 25 }),
    expect.anything(),
  );
  await userEvent.selectOptions(screen.getByLabelText('Statement kind'), 'open-question');
  expect(list).toHaveBeenLastCalledWith(
    expect.objectContaining({ before: undefined, kind: 'open-question' }),
    expect.anything(),
  );
  await userEvent.selectOptions(screen.getByLabelText('Priority'), 'deep');
  expect(list).toHaveBeenLastCalledWith(
    expect.objectContaining({ before: undefined, kind: 'open-question', priority: 'deep' }),
    expect.anything(),
  );
  const calls = list.mock.calls.length;
  await userEvent.type(screen.getByRole('searchbox', { name: 'Search targets' }), 'window');
  expect(list).toHaveBeenCalledTimes(calls);
  await userEvent.click(screen.getByRole('button', { name: 'Search' }));
  expect(list).toHaveBeenLastCalledWith(
    expect.objectContaining({ q: 'window', before: undefined }),
    expect.anything(),
  );
});

it('keeps unresolved prerequisites visible and links prepared dependencies by stable identity', async () => {
  const dependencies = [
    { entry_id: 'lemma-1', target_identity: 'mathesis-papers/example/lemma-1' },
    { entry_id: 'lemma-2', target_identity: null },
  ];
  renderWithApp(
    <PreparedTargetDetail identity={row.identity} />,
    fakeApi({
      preparedTarget: async () => ({
        ...row,
        template,
        selection: { ...row.selection, dependencies },
      }),
    }),
  );
  expect(await screen.findByRole('heading', { name: 'Results to build on' })).toBeVisible();
  expect(screen.getByRole('link', { name: 'lemma-1' })).toHaveAttribute(
    'href',
    '/formalizations?view=list&prepared=mathesis-papers%2Fexample%2Flemma-1',
  );
  expect(screen.getByText(/Target preparation pending/)).toBeVisible();
  expect(screen.getByText('lemma-2')).toBeVisible();
  expect(
    screen.getByText(/Verified Lean proof dependencies are recorded separately/),
  ).toBeVisible();
});

it('shows the optional template with a statement check that is not a proof', async () => {
  renderWithApp(
    <PreparedTargetDetail identity={row.identity} />,
    fakeApi({ preparedTarget: async () => ({ ...row, template }) }),
  );
  expect(await screen.findByText(/Lean statement check passed/)).toBeVisible();
  expect(screen.getByText(/2026-12-01/)).toBeVisible();
  expect(screen.getByText('Awaiting formalization')).toBeVisible();
  expect(screen.getByText(/external libraries not yet checked/)).toBeVisible();
  expect(screen.getByText('Boundary cases')).toBeInTheDocument();
  expect(screen.getByText('Boundaries text')).toBeInTheDocument();
  expect(screen.queryByText('Verified')).not.toBeInTheDocument();
});

it('shows a pending statement check and renders no template section without one', async () => {
  const { unmount } = renderWithApp(
    <PreparedTargetDetail identity={row.identity} />,
    fakeApi({
      preparedTarget: async () => ({
        ...row,
        template: { ...template, lean_check: { state: 'pending' } },
      }),
    }),
  );
  expect(await screen.findByText('Lean statement check pending')).toBeVisible();
  unmount();
  renderWithApp(
    <PreparedTargetDetail identity={row.identity} />,
    fakeApi({ preparedTarget: async () => row }),
  );
  await screen.findByRole('heading', { name: 'A conditional window bound' });
  expect(screen.queryByText(/Lean statement check/)).not.toBeInTheDocument();
  expect(screen.queryByText('Statement template')).not.toBeInTheDocument();
});

it('shows scoped existing coverage separately from the original paper role and proof verification', async () => {
  const url = `https://github.com/fixture/library/blob/${'c'.repeat(40)}/Number.lean`;
  renderWithApp(
    <PreparedTargetDetail identity={row.identity} />,
    fakeApi({
      preparedTarget: async () => ({
        ...row,
        template: {
          ...template,
          coverage: {
            ...template.coverage,
            external: 'checked',
            comparison: {
              relation: 'covered',
              query_receipt_sha256: 'a'.repeat(64),
              review_sha256: 'b'.repeat(64),
              checked_at: '2026-12-06T00:00:00Z',
              sources: [
                {
                  name: 'mathlib',
                  repository: 'fixture/library',
                  revision: 'c'.repeat(40),
                  source_url: 'https://github.com/fixture/library',
                  license: 'Apache-2.0',
                },
              ],
              declarations: [{ name: 'Nat.add_zero', url, source_sha256: 'd'.repeat(64) }],
              limits: ['Bounded source comparison; not a compiled coverage certificate.'],
            },
          },
        },
      }),
    }),
  );
  expect(await screen.findByText('Existing coverage found')).toBeVisible();
  expect(screen.getByRole('link', { name: 'Nat.add_zero' })).toHaveAttribute('href', url);
  expect(
    screen.getByText('Bounded source comparison; not a compiled coverage certificate.'),
  ).toBeVisible();
  expect(screen.queryByText('Awaiting formalization')).not.toBeInTheDocument();
  expect(screen.queryByText('Verified')).not.toBeInTheDocument();
});
