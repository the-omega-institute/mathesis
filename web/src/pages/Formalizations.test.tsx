import { act, screen } from '@testing-library/react';
import { setLocale } from '../i18n/locale';
import userEvent from '@testing-library/user-event';
import { beforeEach, it, expect, vi } from 'vitest';
import { SharedRequestLeaderboard } from '../components/SharedRequests';
import { fakeApi, renderWithApp } from '../test/render';
import { FormalizationsPage } from './Formalizations';
import { SubmitPage } from './Submit';
import type { PaperProofTarget, SharedFormalizationRequest } from '../api/types';
import { coefficientRequest } from '../test/priorityFixtures';

beforeEach(() => {
  // RouterProvider reads the real URL; a detail test must not select the next test's target.
  window.history.replaceState(null, '', '/formalizations?view=list&source=requests');
});

const url = 'https://github.com/the-omega-institute/trureturing-requests/issues/575';
const request: SharedFormalizationRequest = {
  number: 575,
  title: 'A sharp density bound',
  body: 'The target is **available in Mathesis**.\n\n$$d(x,y) \\leq 1$$\n\n<!-- hidden-source-marker -->',
  comments: [
    {
      id: 123,
      author: { login: 'contributor', url: 'https://github.com/contributor', agent: false },
      body: 'I have checked the **boundary case**.',
      created_at: '2026-11-24T01:00:00Z',
      updated_at: '2026-11-24T01:00:00Z',
    },
  ],
  url,
  state: 'claimed',
  updated_at: '2026-11-24T00:00:00Z',
  requested_by: 'researcher',
  claimants: [{ login: 'contributor', url: 'https://github.com/contributor', agent: false }],
  completions: [],
  paper_repository: 'https://github.com/mathesis-papers/paper',
  lean_source: null,
};

it('opens the paper target list by default and loads the shared queue only when selected', async () => {
  window.history.replaceState(null, '', '/formalizations');
  const api = fakeApi();
  renderWithApp(<FormalizationsPage />, api);
  expect(await screen.findByRole('heading', { name: 'Paper formalization targets' })).toBeVisible();
  expect(api.sharedFormalizationRequests).not.toHaveBeenCalled();
  expect(screen.getByRole('link', { name: 'Existing DAG' })).toHaveAttribute(
    'href',
    '/formalizations?view=graph',
  );
  await userEvent.click(screen.getByRole('link', { name: 'Shared requests' }));
  expect(await screen.findByLabelText('Search requests')).toBeVisible();
  expect(api.sharedFormalizationRequests).toHaveBeenCalledTimes(1);
  expect(
    screen.queryByRole('heading', { name: 'Paper formalization targets' }),
  ).not.toBeInTheDocument();
});

it('omits curated administrative requester attribution while preserving mathematical and proof credit', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list&request=563');
  const row: SharedFormalizationRequest = {
    ...coefficientRequest,
    requested_by: 'AlyciaBHZ',
    state: 'merged',
    contribution_target: null,
    curated_target: {
      request: 563,
      request_kind: 'formalization',
      source_digest: coefficientRequest.source_digest!,
      statement: 'The source coefficient congruence.',
      motivation: 'This lemma supplies the integral construction.',
      known_evidence: '',
      credit: 'Written result by Haobo Ma and Wenlin Zhang; sequence question by Paul D. Hanna.',
      references: [coefficientRequest.contribution_target!.source_url],
      state: 'fixed_target',
      basis: 'existing_admitted_target',
      gaps: [],
      translations: {},
    },
    completions: [
      {
        url: 'https://github.com/example/library/pull/3',
        revision: 'a'.repeat(40),
        merged_at: request.updated_at,
        contributor: { login: 'AlyciaBHZ', url: 'https://github.com/AlyciaBHZ', agent: false },
        ranked: false,
      },
    ],
  };
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request.updated_at,
        requests: [row],
      }),
    }),
  );
  expect(await screen.findByRole('heading', { name: coefficientRequest.title })).toBeVisible();
  expect(screen.queryByText('Proposed by')).not.toBeInTheDocument();
  expect(screen.queryByText('Requested by')).not.toBeInTheDocument();
  expect(screen.getByRole('link', { name: 'AlyciaBHZ' })).toHaveAttribute(
    'href',
    'https://github.com/AlyciaBHZ',
  );
  await userEvent.click(screen.getByText('References and credit'));
  expect(screen.getByText(/Written result by Haobo Ma and Wenlin Zhang/)).toBeVisible();
  expect(screen.getByRole('link', { name: row.curated_target!.references[0] })).toBeVisible();
});

it('labels an uncurated request submitter without implying mathematical authorship', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list&request=575');
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request.updated_at,
        requests: [request],
      }),
    }),
  );
  expect(await screen.findByText('Requested by')).toBeVisible();
  expect(screen.getByText('researcher')).toBeVisible();
  expect(screen.queryByText('Proposed by')).not.toBeInTheDocument();
});

it('opens a paper-owned target from the same ready pool and keeps paper evidence at target scope', async () => {
  const repo = 'https://github.com/example/paper';
  const revision = 'a'.repeat(40);
  const sourceLocation = [
    'Theorem 2, source correspondence: definitions at bytes 120–294;',
    'domain and quantifiers at bytes 306–488; hypotheses at bytes 490–726;',
    'conclusion at bytes 728–914; boundary cases at bytes 930–1155;',
    'nonvacuity at bytes 1160–1380; dependency scope at bytes 1400–1620;',
    'source SHA-256 1111111111111111111111111111111111111111111111111111111111111111;',
    'target SHA-256 2222222222222222222222222222222222222222222222222222222222222222;',
    'the complete source audit retains each exact clause and its manuscript anchor.',
  ].join(' ');
  const target: PaperProofTarget = {
    identity: 'example/paper:finite-bound',
    id: 'finite-bound',
    work: 'a-note',
    version: 1,
    paper_title: 'Fixture paper',
    authors: ['Original Author'],
    source_authors: ['Original Author'],
    prior_credit: 'Fixture-only attribution.',
    primary: true,
    kind: 'written_result',
    state: 'ready',
    reading: {
      title: 'The finite bound',
      statement: 'Define aₙ = [xⁿ⁻¹](F′/F) for every n ≥ 1.',
      value: 'Use [xⁿ⁻¹](F′/F) for the later estimate.',
    },
    translations: {
      zh: {
        title: '有限界',
        statement: '对任意 n ≥ 1，令 aₙ = [xⁿ⁻¹](F′/F)。',
        value: '用于后续估计。',
      },
    },
    source_url: `${repo}/blob/${revision}/note.tex`,
    source_location: sourceLocation,
    repository_url: repo,
    target_url: `${repo}/blob/${revision}/lean/targets/finite-bound/Target.lean`,
    solution_path: 'lean/proofs/finite-bound/Solution.lean',
    contribution_url: `${repo}/tree/main/lean`,
  };
  const conflict: PaperProofTarget = {
    ...target,
    identity: 'example/paper:second',
    id: 'second',
    primary: false,
    state: 'source_conflict',
    reading: { ...target.reading, title: 'The second bound' },
    proofs: [
      {
        contributor: { login: 'external', url: 'https://github.com/external', agent: false },
        pull_url: `${repo}/pull/2`,
        proof_url: `${repo}/blob/${revision}/lean/proofs/second/Solution.lean`,
        receipt_url: `${repo}/releases/download/proof/receipt.json`,
        run_url: `${repo}/actions/runs/7`,
        outcome: 'disproved',
      },
    ],
  };
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request.updated_at,
        requests: [coefficientRequest],
        paper_targets: [target, conflict],
      }),
    }),
  );
  expect(await screen.findByRole('link', { name: coefficientRequest.title })).toBeVisible();
  expect(screen.queryByRole('link', { name: 'The second bound' })).toBeNull();
  const detail = screen.getByRole('link', { name: 'The finite bound' });
  expect(screen.getByText(target.reading.value)).toBeVisible();
  expect(screen.queryByRole('link', { name: 'How to contribute this proof' })).toBeNull();
  expect(
    new URL(detail.getAttribute('href')!, window.location.origin).searchParams.has('request'),
  ).toBe(false);
  await userEvent.click(detail);
  expect(screen.getByRole('link', { name: 'Contribute in the paper repository' })).toHaveAttribute(
    'href',
    target.contribution_url,
  );
  expect(screen.getByText(/Written result · Main target/)).toBeVisible();
  expect(screen.getByRole('link', { name: 'Fixture paper' })).toHaveAttribute(
    'href',
    target.source_url,
  );
  const statement = screen.getByText(target.reading.statement);
  expect(statement).toBeVisible();
  const jump = screen.getByRole('link', { name: 'How to contribute this proof' });
  const contributionHeading = screen.getByRole('heading', { name: 'How to contribute this proof' });
  expect(jump).toHaveAttribute('href', `#${contributionHeading.id}`);
  expect(jump.compareDocumentPosition(statement)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  expect(screen.getByText(target.reading.value)).toBeVisible();
  expect(screen.getByText(target.solution_path!)).toBeVisible();
  expect(screen.getByRole('link', { name: 'Fixed Lean target' })).toBeVisible();
  const sourceEvidence = screen.getByText(sourceLocation, { exact: true });
  expect(sourceEvidence).not.toBeVisible();
  const references = screen.getByText('References and credit').closest('details')!;
  expect(references).toContainElement(sourceEvidence);
  expect(references).not.toHaveAttribute('open');
  await userEvent.click(screen.getByText('References and credit'));
  expect(sourceEvidence).toBeVisible();
  expect(sourceEvidence).toHaveTextContent(sourceLocation);
  expect(screen.getByRole('link', { name: 'Contribute in the paper repository' })).toBeVisible();
  act(() => setLocale('zh'));
  expect(screen.getByRole('heading', { name: '有限界' })).toBeVisible();
  expect(screen.getByText(target.translations!.zh!.statement)).toBeVisible();
  expect(screen.getByRole('link', { name: '如何贡献这条证明' })).toHaveAttribute(
    'href',
    `#${contributionHeading.id}`,
  );
  expect(screen.getByRole('link', { name: '在论文仓库提交证明' })).toBeVisible();
  act(() => setLocale('en'));
  await userEvent.click(screen.getByRole('link', { name: 'Back to awaiting formalization' }));
  await userEvent.selectOptions(screen.getByLabelText('Status'), 'checked');
  await userEvent.click(screen.getByRole('link', { name: 'The second bound' }));
  expect(screen.getByText(/Lean checked the negation · source conflict/)).toBeVisible();
  expect(screen.getByRole('link', { name: 'Original verification receipt' })).toHaveAttribute(
    'href',
    conflict.proofs![0]!.receipt_url,
  );
  expect(screen.queryByRole('link', { name: 'Contribute in the paper repository' })).toBeNull();
  expect(screen.queryByRole('link', { name: 'How to contribute this proof' })).toBeNull();
});

it('joins explicit paper aliases to the existing request and counts each ready target once', async () => {
  const repo = 'https://github.com/example/paper';
  const target: PaperProofTarget = {
    identity: 'example/paper/low-coefficients',
    id: 'low-coefficients',
    request_alias: {
      request: coefficientRequest.number,
      request_source_digest: coefficientRequest.source_digest!,
      target_digest: coefficientRequest.contribution_target!.target_digest,
    },
    target_sha256: coefficientRequest.contribution_target!.target_digest,
    work: 'a-note',
    version: 2,
    paper_title: 'Fixture paper',
    authors: ['Original Author'],
    source_authors: ['Original Author'],
    prior_credit: 'Fixture attribution.',
    primary: false,
    kind: 'written_result',
    state: 'ready',
    reading: {
      title: 'Paper coefficient target',
      statement: 'The original coefficient statement.',
      value: 'The paper route uses the fixed statement.',
    },
    source_url: `${repo}/blob/${'a'.repeat(40)}/note.tex`,
    source_location: 'Lemma 1',
    repository_url: repo,
    target_url: `${repo}/blob/${'a'.repeat(40)}/lean/targets/low-coefficients/Target.lean`,
    solution_path: 'lean/proofs/low-coefficients/Solution.lean',
    contribution_url: `${repo}/tree/main/lean`,
  };
  const proof = {
    contributor: { login: 'external', url: 'https://github.com/external', agent: false },
    pull_url: `${repo}/pull/2`,
    proof_url: `${repo}/blob/${'a'.repeat(40)}/lean/proofs/checked/Solution.lean`,
    receipt_url: `${repo}/releases/tag/paper-proof-pr-2-${'a'.repeat(40)}`,
    run_url: `${repo}/actions/runs/7`,
    outcome: 'disproved' as const,
  };
  const checkedRequest = {
    ...coefficientRequest,
    number: 565,
    title: 'Coprime schedules',
  };
  const conflict: PaperProofTarget = {
    ...target,
    identity: 'example/paper/checked',
    id: 'checked',
    request_alias: { ...target.request_alias!, request: checkedRequest.number },
    state: 'source_conflict',
    proofs: [proof],
  };
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request.updated_at,
        requests: [coefficientRequest, checkedRequest],
        paper_targets: [target, conflict],
      }),
    }),
  );
  const canonical = await screen.findByRole('link', { name: coefficientRequest.title });
  expect(screen.getByText(/1 ready targets · 0 preparing/)).toBeVisible();
  expect(screen.queryByRole('link', { name: target.reading.title })).toBeNull();
  expect(screen.queryByRole('link', { name: checkedRequest.title })).toBeNull();
  await userEvent.type(
    screen.getByRole('searchbox', { name: 'Search requests' }),
    target.reading.title,
  );
  expect(canonical).toBeVisible();
  await userEvent.click(canonical);
  expect(screen.queryByRole('link', { name: 'Open proof workspace' })).toBeNull();
  expect(screen.getByRole('link', { name: 'Contribute in the paper repository' })).toHaveAttribute(
    'href',
    target.contribution_url,
  );
  expect(screen.getAllByRole('region', { name: 'How to contribute this proof' })).toHaveLength(1);
  expect(screen.getByRole('link', { name: 'How to contribute this proof' })).toHaveAttribute(
    'href',
    `#participate-${target.identity}`,
  );
  expect(screen.queryByRole('link', { name: 'Claim this target' })).toBeNull();
  const user = userEvent.setup();
  await user.click(screen.getByText('Proof rules and local setup'));
  expect(screen.getByText('example/paper:main')).toBeVisible();
  expect(screen.getByText(/Checks → Mathesis paper proof/)).toBeVisible();
  expect(screen.getByRole('link', { name: 'Contribution guide' })).toHaveAttribute(
    'href',
    `${repo}/blob/main/lean/README.md`,
  );
  expect(screen.getByRole('link', { name: 'Target files' })).toHaveAttribute(
    'href',
    target.target_url,
  );
  expect(screen.queryByText('mathesis-papers/contribute:main')).toBeNull();
  await user.click(screen.getByText('Read instructions for your AI'));
  await user.click(screen.getByRole('button', { name: 'Copy instructions for your AI' }));
  const prompt = await navigator.clipboard.readText();
  expect(prompt).toContain('example/paper:main');
  expect(prompt).toContain(target.solution_path);
  expect(prompt).toContain(target.target_url);
  expect(prompt).toContain(target.source_url);
  expect(prompt).toContain('Mathesis paper proof');
  expect(prompt).not.toContain('mathesis-papers/contribute');
  expect(prompt).not.toContain('/claim');
  act(() => setLocale('zh'));
  expect(screen.getByRole('link', { name: '在论文仓库提交证明' })).toBeVisible();
  expect(screen.getByText(/在 Checks → Mathesis paper proof/)).toBeVisible();
  await user.click(screen.getByRole('button', { name: '复制给自己 AI 的指令' }));
  expect(await navigator.clipboard.readText()).toContain('向 example/paper:main 提交');
  act(() => setLocale('en'));
  act(() => {
    window.history.pushState(
      null,
      '',
      `/formalizations?view=list&target=${encodeURIComponent(target.identity)}`,
    );
    window.dispatchEvent(new PopStateEvent('popstate'));
  });
  expect(screen.getByRole('heading', { name: coefficientRequest.title, level: 1 })).toBeVisible();
  expect(screen.getByRole('link', { name: 'Contribute in the paper repository' })).toBeVisible();
  await userEvent.click(screen.getByRole('link', { name: 'Back to awaiting formalization' }));
  await userEvent.clear(screen.getByRole('searchbox', { name: 'Search requests' }));
  await userEvent.selectOptions(screen.getByLabelText('Status'), 'checked');
  await userEvent.click(screen.getByRole('link', { name: checkedRequest.title }));
  expect(screen.getByRole('link', { name: 'Original verification receipt' })).toHaveAttribute(
    'href',
    proof.receipt_url,
  );
  expect(screen.queryByRole('link', { name: 'Open proof workspace' })).toBeNull();
  expect(screen.queryByRole('link', { name: 'Contribute in the paper repository' })).toBeNull();
});

it.each(['source', 'target', 'preparing', 'missing-path'] as const)(
  'keeps the legacy proof route when a paper alias has a %s gap',
  async (gap) => {
    const repo = 'https://github.com/example/paper';
    const target: PaperProofTarget = {
      identity: 'example/paper/fixture',
      id: 'fixture',
      work: 'fixture',
      version: 1,
      paper_title: 'Fixture paper',
      authors: [],
      source_authors: [],
      prior_credit: '',
      primary: false,
      kind: 'written_result',
      state: gap === 'preparing' ? 'preparing' : 'ready',
      reading: {
        title: 'Fixture paper target',
        statement: 'Fixture statement',
        value: 'Fixture value',
      },
      source_url: `${repo}/blob/${'a'.repeat(40)}/note.tex`,
      source_location: 'Lemma 1',
      repository_url: repo,
      target_url: `${repo}/blob/${'a'.repeat(40)}/lean/targets/fixture/Target.lean`,
      solution_path: gap === 'missing-path' ? undefined : 'lean/proofs/fixture/Solution.lean',
      contribution_url: `${repo}/tree/main/lean`,
      target_sha256: coefficientRequest.contribution_target!.target_digest,
      request_alias: {
        request: coefficientRequest.number,
        request_source_digest:
          gap === 'source' ? '0'.repeat(64) : coefficientRequest.source_digest!,
        target_digest:
          gap === 'target' ? '0'.repeat(64) : coefficientRequest.contribution_target!.target_digest,
      },
    };
    window.history.replaceState(null, '', '/formalizations?view=list&request=563');
    renderWithApp(
      <FormalizationsPage view="list" />,
      fakeApi({
        sharedFormalizationRequests: async () => ({
          revision: 1,
          observed_at: request.updated_at,
          requests: [coefficientRequest],
          paper_targets: [target],
        }),
      }),
    );
    const action = await screen.findByRole('link', { name: 'Open proof workspace' });
    const url = new URL(action.getAttribute('href')!);
    expect(url.origin + url.pathname).toBe(
      'https://github.com/mathesis-papers/contribute/tree/main',
    );
    expect(screen.getByText('proofs/request-563/Solution.lean')).toBeVisible();
    expect(screen.queryByRole('link', { name: 'Contribute in the paper repository' })).toBeNull();
    await userEvent.click(screen.getByText('Shared-request coordination'));
    expect(
      screen.getByRole('link', { name: 'Coordinate on the original request' }),
    ).toHaveAttribute('href', `${coefficientRequest.url}#new_comment_field`);
  },
);

it('starts with prioritized ready targets and exposes source-specific guidance without a site login', async () => {
  const deep = structuredClone(coefficientRequest);
  deep.number = 97;
  deep.title = 'A finite arithmetic certificate';
  deep.contribution_target!.id = 'request-97';
  deep.priority!.target_id = 'request-97';
  deep.priority!.group = 'deep';
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request.updated_at,
        requests: [request, deep, coefficientRequest],
      }),
    }),
  );
  await screen.findByRole('link', { name: coefficientRequest.title });
  expect(screen.getByLabelText('Status')).toHaveValue('ready');
  expect(screen.queryByRole('link', { name: request.title })).not.toBeInTheDocument();
  const targetLinks = screen.getAllByRole('link', {
    name: /Low-degree coefficient congruence|A finite arithmetic certificate/,
  });
  expect(targetLinks.map((link) => link.textContent)).toEqual([
    coefficientRequest.title,
    deep.title,
  ]);
  await userEvent.type(
    screen.getByRole('searchbox', { name: 'Search requests' }),
    'formal power series',
  );
  await userEvent.click(screen.getByRole('link', { name: coefficientRequest.title }));
  expect(screen.getByRole('link', { name: 'Open proof workspace' })).toBeVisible();
  expect(screen.getByText(/supplies the integral construction in request 565/)).toBeVisible();
  expect(screen.getByRole('heading', { name: 'Prerequisites', hidden: true })).not.toBeVisible();
  await userEvent.click(screen.getByText('Prerequisites and proof plan'));
  expect(screen.getByText(/supplies the integral construction in request 565/)).toBeVisible();
  expect(screen.getByRole('heading', { name: 'Prerequisites' })).toBeVisible();
  expect(screen.getByText(/retain m = 1, composite m and j = N/)).toBeVisible();
  expect(screen.getByRole('link', { name: 'Open proof workspace' })).toHaveAttribute(
    'href',
    'https://github.com/mathesis-papers/contribute/tree/main',
  );
  expect(screen.queryByText('Sign in to submit a Lean solution')).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Submit for verification' })).not.toBeInTheDocument();
});

it.each([
  {
    name: 'current request 622 without a DOI',
    // Exact canonical issue title, including its existing ellipsis and trailing space.
    title:
      '[Formalization] Let F=N/D be a rational formal power series over Q, with N,D coprime and D(0)=1. If a homogeneous constant-coefficient recurren… | No DOI | A229532 revision 8, Formula field, line 8, is the application; the general rational-series argument ',
    display:
      'Let F=N/D be a rational formal power series over Q, with N,D coprime and D(0)=1. If a homogeneous constant-coefficient recurren…',
  },
  {
    name: 'existing request 563 with a DOI',
    title:
      '[Formalization] Low coefficients of a power with a coprime exponent | DOI:10.5281/zenodo.24406600 | Lemma 1, Section 2',
    display: 'Low coefficients of a power with a coprime exponent',
  },
  {
    name: 'mathematical bars before registration metadata',
    title:
      '[Formalization] For real x and y, | x + y | ≤ | x | + | y | | No DOI | Source theorem 1',
    display: 'For real x and y, | x + y | ≤ | x | + | y |',
  },
  {
    name: 'mathematical bars and arbitrary text without registration metadata',
    title: '[Formalization] For real x, | x | ≥ 0 | equality case | No DOI assumption needed',
    display: 'For real x, | x | ≥ 0 | equality case | No DOI assumption needed',
  },
  {
    name: 'a terminal No DOI marker',
    title: '[Formalization] A complete theorem title | No DOI',
    display: 'A complete theorem title',
  },
])(
  'presents $name consistently in the ready list and target heading',
  async ({ title, display }) => {
    // Reuse the UI-only ready target; these title fixtures do not assert new target admission.
    const row = { ...coefficientRequest, title };
    const canonical = structuredClone(row);
    renderWithApp(
      <FormalizationsPage view="list" />,
      fakeApi({
        sharedFormalizationRequests: async () => ({
          revision: 1,
          observed_at: row.updated_at,
          requests: [row],
        }),
      }),
    );

    const link = await screen.findByRole('link', { name: display });
    expect(link).toHaveTextContent(display);
    await userEvent.click(link);
    expect(await screen.findByRole('heading', { name: display, level: 1 })).toBeVisible();
    expect(screen.getByRole('link', { name: 'Original on GitHub' })).toHaveAttribute(
      'href',
      row.url,
    );
    expect(row).toEqual(canonical);
  },
);

it('shows reviewed Chinese in the fixed target panel while preserving source title and Lean bytes', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list&request=563');
  const row: SharedFormalizationRequest = {
    ...coefficientRequest,
    curated_target: {
      request: 563,
      request_kind: 'formalization',
      source_digest: coefficientRequest.source_digest!,
      statement: 'An English reading.',
      motivation: 'The coefficient congruence supplies the next construction.',
      contribution: 'A complete coefficient proof.',
      known_evidence: '',
      credit: 'Original source authors.',
      references: [],
      state: 'fixed_target',
      basis: 'existing_admitted_target',
      gaps: [],
      translations: {
        zh: {
          statement: '这是经审阅的完整系数同余陈述，包含所有端点。',
          motivation: '该同余供应后续整系数构造。',
          credit: '保留原始来源署名。',
        },
      },
    },
  };
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request.updated_at,
        requests: [row],
      }),
    }),
  );
  await screen.findByRole('heading', { name: row.title });
  act(() => setLocale('zh'));
  expect(screen.getByText('这是经审阅的完整系数同余陈述，包含所有端点。')).toBeVisible();
  expect(
    screen.queryByText(row.contribution_target!.review.source_statement),
  ).not.toBeInTheDocument();
  expect(screen.getByRole('heading', { name: row.title })).toBeVisible();
  expect(screen.getByText(/它直接供应565的整系数构造/)).not.toBeVisible();
  await userEvent.click(screen.getByText('预备知识与证明思路'));
  expect(screen.getByText(/它直接供应565的整系数构造/)).toBeVisible();
  await userEvent.click(screen.getByText('完整 Lean 命题与假设'));
  expect(screen.getByText(row.contribution_target!.lean)).toBeVisible();
});
it('takes requests and their claimants from the shared queue, without calling the legacy target pool', async () => {
  const old = vi.fn();
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      formalizationOpportunities: old,
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: '2026-11-24T00:00:00Z',
        requests: [request],
      }),
    }),
  );
  const user = userEvent.setup();
  await user.selectOptions(screen.getByLabelText('Status'), 'active');
  await screen.findByRole('link', { name: /A sharp density bound/ });
  expect(screen.getByLabelText('Status')).toHaveValue('active');
  expect(screen.getByText(/Choose a ready target for its exact statement/)).not.toBeVisible();
  await user.click(screen.getByText('About the queue and priorities'));
  expect(screen.getByText(/Choose a ready target for its exact statement/)).toBeVisible();
  expect(
    screen.getByText(/For requests still being prepared, discuss the mathematics/),
  ).toBeVisible();
  await user.selectOptions(screen.getByLabelText('Status'), 'preparing');
  expect(await screen.findByRole('link', { name: /A sharp density bound/ })).toHaveAttribute(
    'href',
    '/formalizations?view=list&request=575',
  );
  await user.click(screen.getByRole('link', { name: /A sharp density bound/ }));
  expect(screen.getByRole('heading', { name: 'This statement is being prepared' })).toBeVisible();
  expect(screen.getByRole('link', { name: 'Choose a ready target' })).toBeVisible();
  await user.click(screen.getByText('Curated target'));
  expect(screen.getByText('available in Mathesis')).toBeVisible();
  expect(await screen.findByText('Discussion (1)')).toBeVisible();
  expect(screen.getAllByRole('link', { name: 'contributor' })[0]).toHaveAttribute(
    'href',
    'https://github.com/contributor',
  );
  expect(screen.getByText('boundary case')).toBeVisible();
  expect(screen.getByRole('link', { name: 'Original on GitHub' })).toHaveAttribute('href', url);
  expect(document.querySelector('.katex')).not.toBeNull();
  expect(document.body).not.toHaveTextContent('hidden-source-marker');
  await user.click(screen.getByRole('link', { name: 'Back to awaiting formalization' }));
  expect(old).not.toHaveBeenCalled();
  expect(screen.queryByRole('link', { name: 'Contribute a proof' })).not.toBeInTheDocument();
  await user.selectOptions(screen.getByLabelText('Status'), 'merged');
  expect(await screen.findByText('No requests match these filters.')).toBeVisible();
});
it('keeps pending synchronization inside Mathesis', async () => {
  renderWithApp(<FormalizationsPage view="list" />, fakeApi());
  expect(
    await screen.findByText(
      'Formalization requests are being synchronized. Please check again shortly.',
    ),
  ).toBeVisible();
  expect(
    screen.queryByRole('link', { name: 'Open the shared request queue' }),
  ).not.toBeInTheDocument();
});

it('offers the complete fixed statement only for a prepared target and filters text-only work', async () => {
  const prepared = {
    id: 'request-575',
    revision: 'a'.repeat(40),
    lean: 'import Mathlib\ndef wishpool_target_prop : Prop := True\n',
    target_digest: 'b'.repeat(64),
    toolchain: 'Pinned Lean and Mathlib',
    source_url: 'https://example.invalid/source',
    review: {
      reviewer: 'maintainer',
      source_statement: 'A complete mathematical statement.',
      definitions: 'The domain is specified.',
      hypotheses: 'All assumptions are explicit.',
      conclusion: 'The complete conclusion.',
      correspondence: 'Checked against the source.',
      scope: 'Full stated scope.',
    },
  };
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request.updated_at,
        requests: [
          { ...request, contribution_target: prepared },
          { ...request, number: 576, title: 'Text-only request' },
        ],
      }),
    }),
  );
  const user = userEvent.setup();
  await screen.findByRole('link', { name: /A sharp density bound/ });
  expect(screen.getByLabelText('Status')).toHaveValue('ready');
  expect(screen.queryByRole('link', { name: /Text-only request/ })).not.toBeInTheDocument();
  await user.selectOptions(screen.getByLabelText('Status'), 'ready');
  expect(screen.queryByRole('link', { name: /Text-only request/ })).not.toBeInTheDocument();
  await user.click(screen.getByRole('link', { name: /A sharp density bound/ }));
  expect(await screen.findByText('A complete mathematical statement.')).toBeVisible();
  const submit = new URL(
    screen.getByRole('link', { name: 'Open proof workspace' }).getAttribute('href')!,
  );
  expect(submit.origin + submit.pathname).toBe(
    'https://github.com/mathesis-papers/contribute/tree/main',
  );
  expect(screen.getByText('proofs/request-575/Solution.lean')).toBeVisible();
  expect(screen.getByText('proofs/request-575/Modules/**/*.lean')).toBeVisible();
  await user.click(screen.getByText('Shared-request coordination'));
  expect(screen.getByRole('link', { name: 'Coordinate on the original request' })).toHaveAttribute(
    'href',
    url + '#new_comment_field',
  );
  expect(screen.getByText('mathesis-papers/contribute:main')).toBeVisible();
  await user.click(screen.getByText('Proof rules and local setup'));
  expect(screen.getByText('mathesis-papers/contribute:main')).toBeVisible();
  expect(
    screen.getByText(/Include this target link. Read Checks → Mathesis contribution/),
  ).toBeVisible();
  await user.click(screen.getByText('Read instructions for your AI'));
  await user.click(screen.getByRole('button', { name: 'Copy instructions for your AI' }));
  const prompt = await navigator.clipboard.readText();
  expect(prompt).toContain('request-575');
  expect(prompt).toContain(prepared.revision);
  expect(prompt).toContain(url);
  expect(prompt).toContain('proofs/request-575/Solution.lean');
  expect(prompt).toContain('Do not claim success without the independent verification receipt');
  await user.click(screen.getByText('Complete Lean statement and assumptions'));
  expect(screen.getByText(/def wishpool_target_prop/)).toBeVisible();
  expect(screen.getByText('All assumptions are explicit.')).toBeVisible();
  await user.click(screen.getByRole('link', { name: 'Back to awaiting formalization' }));
  await user.selectOptions(screen.getByLabelText('Status'), 'preparing');
  await user.type(screen.getByRole('searchbox', { name: 'Search requests' }), 'Text-only');
  await user.click(screen.getByRole('link', { name: 'Text-only request' }));
  await user.click(screen.getByRole('link', { name: 'Choose a ready target' }));
  expect(screen.getByLabelText('Status')).toHaveValue('ready');
  expect(screen.getByRole('searchbox', { name: 'Search requests' })).toHaveValue('');
  expect(screen.getByRole('link', { name: /A sharp density bound/ })).toBeVisible();
  expect(screen.queryByRole('link', { name: 'Text-only request' })).not.toBeInTheDocument();
});
it('lean entry presents the combined public target pool instead of creating another local proof job', async () => {
  const create = vi.fn();
  renderWithApp(<SubmitPage initialIntake="lean" />, fakeApi({ submitFormalization: create }));
  expect(
    screen.getByText(/Choose a ready target from paper repositories and shared requests/),
  ).toBeVisible();
  expect(
    screen.queryByText(/contribute through its discussion and linked pull request/),
  ).not.toBeInTheDocument();
  expect(
    await screen.findByText(
      'Formalization requests are being synchronized. Please check again shortly.',
    ),
  ).toBeVisible();
  expect(
    screen.queryByRole('link', { name: 'Open the shared request queue' }),
  ).not.toBeInTheDocument();
  expect(screen.queryByRole('form', { name: 'Submit Lean formalization' })).not.toBeInTheDocument();
  expect(create).not.toHaveBeenCalled();
});

it('shows a contributed proof awaiting library review without reopening it as a new target', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list&request=575');
  const source = `https://github.com/mathesis-papers/contribute/blob/${'a'.repeat(40)}/proofs/request-575/Solution.lean`;
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request.updated_at,
        requests: [{ ...request, lean_source: source }],
      }),
    }),
  );
  expect(await screen.findByText(/Proof contributed · awaiting library review/)).toBeVisible();
  expect(screen.getByText(/Proof contributed · awaiting library review/)).not.toHaveTextContent(
    'contributor',
  );
  expect(screen.getByRole('link', { name: 'Read the contributed proof' })).toHaveAttribute(
    'href',
    source,
  );
  expect(screen.queryByRole('link', { name: 'Start this proof' })).not.toBeInTheDocument();
  expect(screen.queryByText(/The exact Lean target is being prepared/)).not.toBeInTheDocument();
  expect(screen.getByText('Curated target')).toBeVisible();
  expect(screen.getByText('available in Mathesis')).not.toBeVisible();
});

it('links leaderboard requests to their in-site reader', () => {
  renderWithApp(
    <SharedRequestLeaderboard
      rows={[{ rank: 1, contributor: request.claimants[0]!, completed: 1, requests: [575] }]}
    />,
    fakeApi(),
  );
  expect(screen.getByRole('link', { name: '#575' })).toHaveAttribute(
    'href',
    '/formalizations?view=list&request=575',
  );
});

it('opens a completed request from a direct link even though the default list is open work', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list&request=575');
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request.updated_at,
        requests: [{ ...request, state: 'merged' }],
      }),
    }),
  );
  await userEvent.click(await screen.findByText('Curated target'));
  expect(screen.getByText('available in Mathesis')).toBeVisible();
  expect(await screen.findByText('Discussion (1)')).toBeVisible();
  expect(screen.getByText('boundary case')).toBeVisible();
});

it('keeps a legacy request readable while its description is backfilled', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list&request=575');
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request.updated_at,
        requests: [{ ...request, body: undefined, comments: undefined }],
      }),
    }),
  );
  expect(await screen.findByText('The request description is being synchronized.')).toBeVisible();
});

it('gives an unclaimed target the exact claim command and a usable browser proof entry', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list&request=575');
  const prepared = {
    id: 'request-575',
    revision: 'a'.repeat(40),
    lean: 'import Mathlib\ndef wishpool_target_prop : Prop := True\n',
    target_digest: 'b'.repeat(64),
    toolchain: 'Pinned Lean and Mathlib',
    source_url: 'https://example.invalid/source',
    review: {
      reviewer: 'maintainer',
      source_statement: 'The exact result.',
      definitions: 'Definitions.',
      hypotheses: 'No additional assumptions.',
      conclusion: 'The complete conclusion.',
      correspondence: 'Compared with source.',
      scope: 'Scope and prior credit.',
    },
  };
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request.updated_at,
        requests: [{ ...request, state: 'open', claimants: [], contribution_target: prepared }],
      }),
    }),
  );
  expect(
    await screen.findByRole('heading', { name: 'How to contribute this proof' }),
  ).toBeVisible();
  expect(screen.queryByText('/claim')).not.toBeInTheDocument();
  expect(screen.getByText(/Local Lean checking is optional/)).not.toBeVisible();
  await userEvent.click(screen.getByText('Proof rules and local setup'));
  expect(screen.getByText(/Local Lean checking is optional/)).toBeVisible();
  expect(screen.queryByText('Statement being prepared')).not.toBeInTheDocument();
  expect(screen.getByRole('link', { name: 'Open proof workspace' })).toBeVisible();
  expect(screen.getByRole('link', { name: 'How to contribute this proof' })).toHaveAttribute(
    'href',
    '#participate-575',
  );
  const user = userEvent.setup();
  await user.click(screen.getByText('Read instructions for your AI'));
  vi.spyOn(navigator.clipboard, 'writeText').mockRejectedValueOnce(new Error('denied'));
  await user.click(screen.getByRole('button', { name: 'Copy instructions for your AI' }));
  expect(await screen.findByRole('status')).toHaveTextContent(
    'Select and copy the instruction below.',
  );
});

it('shows target-specific value and preparation gaps while hiding registration machinery', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list&request=575');
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 2,
        observed_at: request.updated_at,
        requests: [
          {
            ...request,
            body: 'Consumer registrations internal-only-sentinel',
            curated_target: {
              request: 575,
              request_kind: 'formalization',
              source_digest: 'a'.repeat(64),
              statement:
                'For all positive coprime exponents, the stated coefficients are divisible.',
              motivation: 'This exact coefficient lemma supplies the integral series construction.',
              known_evidence: 'The existing prime-only lemma omits composite exponents.',
              credit:
                'Original sequence question by its credited author; the paper supplies the proof.',
              references: ['https://example.invalid/original-source'],
              state: 'preparing',
              basis: 'canonical_issue_text',
              gaps: [
                {
                  code: 'source_audit',
                  detail: 'Review the full constant-term condition and composite boundary.',
                },
              ],
              translations: {
                zh: {
                  statement: '所有互素正整数指数都满足指定的系数整除结论。',
                  motivation: '这个系数引理保证生成函数递推构造的整系数性。',
                  credit: '原问题与书面证明的贡献者保留各自署名。',
                  contribution: '形式化需要覆盖合数指数以及指数为一的边界情况。',
                },
              },
            },
          },
        ],
      }),
    }),
  );
  expect(await screen.findByRole('heading', { name: 'Curated target' })).toBeVisible();
  expect(screen.getByText(/supplies the integral series construction/)).toBeVisible();
  expect(screen.getByText(/Review the full constant-term condition/)).toBeVisible();
  expect(
    screen.queryByText('The request description is being synchronized.'),
  ).not.toBeInTheDocument();
  expect(screen.queryByText(/internal-only-sentinel/)).not.toBeInTheDocument();
  expect(screen.queryByRole('link', { name: 'Open proof workspace' })).not.toBeInTheDocument();
  await userEvent.click(screen.getByText('Reusable evidence and its limits'));
  expect(screen.getByText(/prime-only lemma omits composite/)).toBeVisible();
  act(() => setLocale('zh'));
  expect(screen.getByRole('heading', { name: '整理后的目标' })).toBeVisible();
  expect(screen.getByText('这个系数引理保证生成函数递推构造的整系数性。')).toBeVisible();
  expect(screen.queryByText('请求正文正在同步。')).not.toBeInTheDocument();
});

it('invites Chinese readers to ready proof submission and preparation discussion separately', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list&source=requests');
  act(() => setLocale('zh'));
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 1,
        observed_at: request.updated_at,
        requests: [request],
      }),
    }),
  );
  await userEvent.selectOptions(screen.getByLabelText('状态'), 'active');
  await screen.findByRole('link', { name: 'A sharp density bound' });
  expect(screen.getByText(/选择已就绪的目标，阅读精确陈述和证明提交指引/)).not.toBeVisible();
  await userEvent.click(screen.getByText('任务状态与优先次序'));
  expect(screen.getByText(/选择已就绪的目标，阅读精确陈述和证明提交指引/)).toBeVisible();
  expect(screen.getByText(/对于仍在准备的请求，可以参与数学讨论/)).toBeVisible();
});

it('retains historical proof links while requiring scope review for a changed submitted request', async () => {
  window.history.replaceState(null, '', '/formalizations?view=list&request=575');
  renderWithApp(
    <FormalizationsPage view="list" />,
    fakeApi({
      sharedFormalizationRequests: async () => ({
        revision: 2,
        observed_at: request.updated_at,
        requests: [
          {
            ...request,
            lean_source:
              'https://github.com/mathesis-papers/contribute/blob/' +
              'a'.repeat(40) +
              '/proofs/request-575/Solution.lean',
            curated_target: {
              request: 575,
              request_kind: 'fixed_target_revision',
              source_digest: 'b'.repeat(64),
              statement: '',
              motivation: '',
              contribution: '',
              known_evidence: 'Historical admitted statement and original proof.',
              credit: 'Original authors and formalizer.',
              references: [],
              state: 'preparing',
              basis: 'unassociated_historical_target',
              gaps: [
                {
                  code: 'target_revision',
                  detail: 'Review the changed request scope against the historical statement.',
                },
              ],
              translations: {},
            },
          },
        ],
      }),
    }),
  );
  expect(
    await screen.findByRole('heading', { name: 'This statement is being prepared' }),
  ).toBeVisible();
  expect(
    screen.getByText(/Review the changed request scope against the historical statement\./),
  ).toBeVisible();
  expect(screen.queryByText('Proof contributed · awaiting library review')).not.toBeInTheDocument();
  expect(screen.queryByRole('link', { name: 'Open proof workspace' })).not.toBeInTheDocument();
  expect(screen.getByRole('link', { name: 'Open source' })).toHaveAttribute(
    'href',
    expect.stringContaining('/proofs/request-575/Solution.lean'),
  );
  expect(screen.getByRole('link', { name: 'Discuss this result' })).toBeVisible();
});

it.each(['attribution_review', 'verification_maintenance'])(
  'keeps %s participation in its existing review discussion',
  async (kind) => {
    window.history.replaceState(null, '', '/formalizations?view=list&request=575');
    renderWithApp(
      <FormalizationsPage view="list" />,
      fakeApi({
        sharedFormalizationRequests: async () => ({
          revision: 2,
          observed_at: request.updated_at,
          requests: [
            {
              ...request,
              curated_target: {
                request: 575,
                request_kind: kind,
                source_digest: 'a'.repeat(64),
                statement: 'Review the exact existing evidence.',
                motivation: 'Preserve the actual contribution and its original scope.',
                known_evidence: '',
                credit: 'Original source authors.',
                references: [],
                state: 'preparing',
                basis: 'canonical_issue_text',
                gaps: [],
                translations: {},
              },
            },
          ],
        }),
      }),
    );
    expect(await screen.findByRole('heading', { name: 'Help review this request' })).toBeVisible();
    expect(screen.getByRole('link', { name: 'Discuss this result' })).toHaveAttribute(
      'href',
      '#request-discussion-575',
    );
    expect(screen.queryByText(/The exact Lean target is being prepared/)).not.toBeInTheDocument();
    expect(screen.queryByRole('link', { name: 'Open proof workspace' })).not.toBeInTheDocument();
  },
);
