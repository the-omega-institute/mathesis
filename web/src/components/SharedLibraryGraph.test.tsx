import { beforeEach, expect, it, vi } from 'vitest';
import { act, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { fakeApi, renderWithApp } from '../test/render';
import type { CollectedPaper } from '../api/types';
import type { SharedLibrary } from '../lib/sharedLibrary';
import { loadSharedLibrary } from '../lib/sharedLibrary';
import { SharedLibraryGraph } from './SharedLibraryGraph';
import { FormalizationsPage } from '../pages/Formalizations';
import { paper737, request737, originalProof737 } from '../test/paper737Fixture';
import { setLocale } from '../i18n/locale';

vi.mock('../lib/sharedLibrary', async (original) => ({
  ...(await original<typeof import('../lib/sharedLibrary')>()),
  loadSharedLibrary: vi.fn(),
}));
const commit = 'b'.repeat(40);
const source = (module: string) =>
  `https://github.com/the-omega-institute/trureturing/blob/${commit}/${module}.lean`;
const papers = [
  {
    id: 'quantum-paper',
    revision: '1',
    title: 'Projection bounds',
    msc: ['81P15'],
    lean: { url: source('Quantum/Bound'), revision: commit },
  },
  {
    id: 'integer-paper',
    revision: '1',
    title: 'Integer identities',
    msc: ['11A41'],
    lean: { url: source('Arith/Identity'), revision: commit },
  },
] as CollectedPaper[];
const library: SharedLibrary = {
  sourceCommit: commit,
  digest: 'sha256:' + 'a'.repeat(64),
  nodes: ['Quantum/Bound', 'Arith/Identity', 'Algebra/Base'].map((id) => ({
    id,
    title: id,
    abstract: '',
    domain: id.split('/')[0]!,
    source: source(id),
    formalized: true,
    x: 0,
    y: 0,
  })),
  edges: [{ from: 'Algebra/Base', to: 'Quantum/Bound' }],
};
beforeEach(() => {
  window.history.replaceState(null, '', '/formalizations');
  vi.mocked(loadSharedLibrary).mockReset().mockResolvedValue(library);
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      disconnect() {}
    },
  );
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
});
it('opens the existing knowledge graph independently of the paper archive', async () => {
  const api = fakeApi({
    listCollectedPapers: vi.fn(async () => ({ items: papers, next_before: null })),
  });
  renderWithApp(<FormalizationsPage focus="library:all" />, api);
  expect(await screen.findByRole('heading', { name: 'Number theory' })).toBeInTheDocument();
  expect(screen.getByRole('img', { name: /Mathematical dependency graph/ })).toBeInTheDocument();
  expect(screen.getByRole('option', { name: 'Quantum theory' })).toBeInTheDocument();
  expect(loadSharedLibrary).toHaveBeenCalled();
  expect(api.listCollectedPapers).not.toHaveBeenCalled();
  expect(api.collectedKnowledge).not.toHaveBeenCalled();
  expect(screen.queryByText('Papers in this graph')).not.toBeInTheDocument();
});
it('loads only the selected subject and keeps a cross-subject prerequisite inside that graph', async () => {
  const api = fakeApi({
    listCollectedPapers: vi.fn(async () => ({ items: papers, next_before: null })),
  });
  renderWithApp(<SharedLibraryGraph msc="81" focus="Quantum/Bound" />, api);
  expect(await screen.findByRole('heading', { name: 'Quantum theory' })).toBeInTheDocument();
  expect(api.collectedKnowledge).not.toHaveBeenCalled();
  expect(api.listCollectedPapers).not.toHaveBeenCalled();
  expect(screen.getByRole('heading', { name: 'Builds on (1)' })).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'Algebra/Base' }));
  expect(screen.getByText('Prerequisite from another subject')).toBeInTheDocument();
  expect(screen.getByRole('heading', { name: 'Quantum theory' })).toBeInTheDocument();
  expect(screen.queryByText('Integer identities')).not.toBeInTheDocument();
  await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Subject' }), '11');
  await waitFor(() => expect(window.location.search).toBe('?msc=11'));
});
it('preserves old paper-to-module links by resolving them into the matching subject URL', async () => {
  const api = fakeApi({
    listCollectedPapers: vi.fn(async () => ({ items: papers, next_before: null })),
  });
  renderWithApp(<SharedLibraryGraph focus="Quantum/Bound" />, api);
  await waitFor(() => expect(new URLSearchParams(window.location.search).get('msc')).toBe('81'));
  expect(new URLSearchParams(window.location.search).get('focus')).toBe('module:Quantum/Bound');
});

it('keeps the published library available when the shared request feed is unavailable', async () => {
  const api = fakeApi({
    sharedFormalizationRequests: vi.fn(async () => {
      throw new Error('temporarily unavailable');
    }),
  });
  renderWithApp(<SharedLibraryGraph msc="81" />, api);
  expect(await screen.findByRole('heading', { name: 'Quantum theory' })).toBeInTheDocument();
  expect(screen.getByRole('img', { name: /Mathematical dependency graph/ })).toBeInTheDocument();
  expect(api.sharedFormalizationRequests).toHaveBeenCalled();
});

it('opens a ready paper target from the graph with its purpose and the same in-site proof route', async () => {
  const user = userEvent.setup();
  const coefficientStatement = 'Define aₙ = [xⁿ⁻¹](F′/F) for every n ≥ 1.';
  const target = {
    ...paper737,
    identity: 'example/paper/ready',
    request_alias: undefined,
    work: 'hanna-a381355',
    state: 'ready' as const,
    reading: {
      ...paper737.reading,
      statement: `${coefficientStatement}\n\n${String.raw`The constant coefficient is \(1\).

\[F(0)=1\]`}`,
      value: 'Use [xⁿ⁻¹](F′/F) in the divisibility argument.',
    },
  };
  const api = fakeApi({
    sharedFormalizationRequests: vi.fn(async () => ({
      revision: 1,
      observed_at: '2026-12-01T19:08:22Z',
      requests: [],
      paper_targets: [target],
    })),
  });
  const { container } = renderWithApp(<SharedLibraryGraph msc="11" />, api);
  await user.click(await screen.findByRole('button', { name: target.reading.title }));
  expect(screen.getByText(/Ready for a Lean proof/)).toBeVisible();
  expect(screen.getByRole('heading', { name: 'Why this result matters' })).toBeVisible();
  expect(screen.getByText(coefficientStatement)).toBeVisible();
  expect(container.querySelectorAll('.katex')).toHaveLength(2);
  expect(container.querySelector('.katex annotation')).toHaveTextContent('1');
  expect(container.querySelector('.katex-display annotation')).toHaveTextContent('F(0)=1');
  expect(screen.getByText(target.reading.value)).toBeVisible();
  expect(screen.queryByRole('link', { name: 'xⁿ⁻¹' })).not.toBeInTheDocument();
  expect(screen.getByRole('link', { name: 'Contribute a Lean proof' })).toHaveAttribute(
    'href',
    `/formalizations?view=list&target=${encodeURIComponent(target.identity)}`,
  );
  expect(api.listCollectedPapers).not.toHaveBeenCalled();
  await user.click(screen.getByRole('button', { name: 'Refresh library' }));
  await waitFor(() => expect(api.sharedFormalizationRequests).toHaveBeenCalledTimes(2));
});

it('shows the original checked paper proof and contributor without offering duplicate proof intake', async () => {
  const user = userEvent.setup();
  const target = { ...paper737, state: 'verified' as const, proofs: [originalProof737] };
  const api = fakeApi({
    sharedFormalizationRequests: async () => ({
      revision: 1,
      observed_at: '2026-12-01T19:08:22Z',
      requests: [request737],
      paper_targets: [target],
    }),
  });
  renderWithApp(<SharedLibraryGraph msc="11" />, api);
  await user.click(await screen.findByRole('button', { name: target.reading.title }));
  expect(screen.getByText(/Verified in Lean/)).toBeVisible();
  expect(screen.getByText(/Proof contributed · awaiting library review/)).toBeVisible();
  expect(screen.getByRole('link', { name: 'Read the contributed proof' })).toHaveAttribute(
    'href',
    request737.lean_source,
  );
  expect(screen.getByRole('link', { name: 'Original verification receipt' })).toHaveAttribute(
    'href',
    originalProof737.receipt_url,
  );
  expect(screen.getByRole('link', { name: originalProof737.contributor.login })).toHaveAttribute(
    'href',
    originalProof737.contributor.url,
  );
  expect(screen.queryByRole('link', { name: 'Contribute a Lean proof' })).not.toBeInTheDocument();
  expect(screen.getByRole('link', { name: 'Open formalization target' })).toHaveAttribute(
    'href',
    `/formalizations?view=list&target=${encodeURIComponent(target.identity)}`,
  );
});

it('keeps a canonical contributed proof reserved even while a paper alias remains ready', async () => {
  const user = userEvent.setup();
  const target = { ...paper737, state: 'ready' as const };
  const api = fakeApi({
    sharedFormalizationRequests: async () => ({
      revision: 1,
      observed_at: '2026-12-01T19:08:22Z',
      requests: [request737],
      paper_targets: [target],
    }),
  });
  renderWithApp(<SharedLibraryGraph msc="11" />, api);
  await user.click(await screen.findByRole('button', { name: target.reading.title }));
  expect(screen.getByText(/Proof contributed · awaiting library review/)).toBeVisible();
  expect(screen.queryByRole('link', { name: 'Contribute a Lean proof' })).not.toBeInTheDocument();
  expect(screen.getByRole('link', { name: 'Read the contributed proof' })).toHaveAttribute(
    'href',
    request737.lean_source,
  );
});

it('uses the global language for paper target names, reading and participation links', async () => {
  const user = userEvent.setup();
  const target = {
    ...paper737,
    request_alias: undefined,
    state: 'ready' as const,
    translations: {
      zh: {
        title: '两个起点的排除',
        statement: '对任意 n ≥ 1，令 aₙ = [xⁿ⁻¹](F′/F)。',
        value: '整除性论证中使用 [xⁿ⁻¹](F′/F)。',
      },
    },
  };
  const api = fakeApi({
    sharedFormalizationRequests: async () => ({
      revision: 1,
      observed_at: '2026-12-01T19:08:22Z',
      requests: [],
      paper_targets: [target],
    }),
  });
  renderWithApp(<SharedLibraryGraph msc="11" />, api);
  act(() => setLocale('zh'));
  await user.click(await screen.findByRole('button', { name: target.translations.zh.title }));
  expect(screen.getByRole('heading', { name: target.translations.zh.title })).toBeVisible();
  expect(screen.getByText(target.translations.zh.statement)).toBeVisible();
  expect(screen.getByText(target.translations.zh.value)).toBeVisible();
  expect(screen.queryByRole('link', { name: 'xⁿ⁻¹' })).not.toBeInTheDocument();
  expect(screen.getByRole('link', { name: '贡献 Lean 证明' })).toHaveAttribute(
    'href',
    `/formalizations?view=list&target=${encodeURIComponent(target.identity)}`,
  );
});
