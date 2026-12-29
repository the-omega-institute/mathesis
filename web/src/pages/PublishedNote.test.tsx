import { act, screen, within, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { setLocale, useLocale } from '../i18n/locale';
import snapshot from '../data/project-notes.json';
import { findProjectNotes, projectNotes, projectNoteVersions } from '../lib/projectNotes';
import { fakeApi, renderWithApp } from '../test/render';
import { PublishedNotePage } from './PublishedNote';
import { paperSummary, paperMaterials } from '../test/fixtures';
import userEvent from '@testing-library/user-event';
import { PaperPage, PapersPage } from './Papers';
import { HomePage } from './Home';
import type { CollectedPaper } from '../api/types';

function liveVersion(note = projectNotes[0]!): CollectedPaper {
  return {
    ...note,
    revision: String(Number(note.revision) + 1),
    title: 'The updated published result',
    msc: [],
    pdf: {
      url: '/api/v1/collected-papers/updated/files/pdf?version=5',
      bytes: 1,
      sha256: 'a'.repeat(64),
    },
    source: {
      url: '/api/v1/collected-papers/updated/files/source?version=5',
      bytes: 1,
      sha256: 'b'.repeat(64),
    },
  };
}

it('keeps writing credits linked to their Catalog receipt and outside citation authors', async () => {
  const live = liveVersion();
  live.writing_credit = {
    github_id: 14,
    login: 'writer',
    agent: 'Writing Agent',
    issue: 42,
    commit: 'd'.repeat(40),
  };
  renderWithApp(
    <PaperPage record={live.id} />,
    fakeApi({ getCollectedPaper: vi.fn(async () => live) }),
  );
  expect(await screen.findByRole('link', { name: '@writer' })).toHaveAttribute(
    'href',
    'https://github.com/the-omega-institute/mathesis-catalog/issues/42',
  );
  expect(screen.getByText(/Agent \(self-reported\) Writing Agent/)).toBeInTheDocument();
  expect(
    document.querySelector('meta[name="citation_author"][content="Writing Agent"]'),
  ).toBeNull();
});

it('shows the live successor of a migrated manuscript once in the archive and on its paper page', async () => {
  const old = projectNotes[0]!;
  const live = liveVersion(old);
  const api = fakeApi({
    listCollectedPapers: vi.fn(async () => ({ items: [live], next_before: null })),
    getCollectedPaper: vi.fn(async () => live),
  });
  const archive = renderWithApp(<PapersPage />, api);
  await screen.findByRole('link', { name: live.title });
  expect(screen.queryByRole('link', { name: old.title })).toBeNull();
  expect(screen.getAllByRole('link', { name: 'Read PDF' })).toHaveLength(10);
  archive.unmount();
  renderWithApp(<PaperPage record={old.id} />, api);
  await screen.findByRole('heading', { name: live.title });
  expect(screen.getByRole('link', { name: 'Read PDF' })).toHaveAttribute('href', live.pdf.url);
  expect(api.getPaper).not.toHaveBeenCalled();
});

it('shows a live successor on the home page while a pinned historical URL keeps its version', async () => {
  const old = projectNotes[0]!;
  const live = { ...liveVersion(old), published_on: '2026-12-01T00:00:00Z' };
  const api = fakeApi({
    listCollectedPapers: vi.fn(async () => ({ items: [live], next_before: null })),
  });
  const home = renderWithApp(<HomePage />, api);
  await screen.findByRole('link', { name: live.title });
  expect(screen.queryByRole('link', { name: old.title })).toBeNull();
  home.unmount();
  renderWithApp(<PaperPage record={old.id} version={old.revision} />, api);
  await waitFor(() => expect(api.getCollectedPaper).toHaveBeenCalled());
  expect(screen.getByRole('link', { name: 'Read PDF' })).toHaveAttribute('href', old.pdf.url);
});

describe('published manuscripts', () => {
  it('ships the exact reviewed PDF and source bytes for every version', () => {
    expect(projectNotes).toHaveLength(10);
    for (const note of projectNoteVersions) {
      expect(note.lean!.url).toMatch(/\/blob\/[a-f0-9]{40}\/.+\.lean(?:#L\d+)?$/);
      expect(note.review.basis).toBe('upstream_manuscript_review');
      for (const asset of [note.pdf, note.source]) {
        expect(asset.url).toMatch(
          new RegExp(`^/collections/trureturing/${note.id}/v${note.revision}/[^/]+$`),
        );
        const bytes = readFileSync(resolve('public', asset.url.slice(1)));
        expect(createHash('sha256').update(bytes).digest('hex')).toBe(asset.sha256);
      }
      expect(
        readFileSync(resolve('public', note.pdf.url.slice(1)))
          .subarray(0, 5)
          .toString(),
      ).toBe('%PDF-');
      expect(
        readFileSync(resolve('public', note.source.url.slice(1)))
          .subarray(0, 2)
          .toString(),
      ).toBe('PK');
      // The public snapshot contains scientific metadata, never coordinator receipts.
      expect(JSON.stringify(note)).not.toMatch(
        /task_id|workflow_hash|private_account|signature|bearer|github_token/iu,
      );
    }
  });

  it('keeps original problem sources separate from the note identity and Mathesis decisions', () => {
    const note = projectNotes.find((note) => note.id === 'wang-conjecture326')!;
    const { container } = renderWithApp(<PublishedNotePage id={note.id} />, fakeApi());
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent(note.title);
    expect(container).not.toHaveTextContent(/Trureturing|upstream manuscript review|Included from/);
    expect(screen.getByRole('link', { name: 'Read PDF' })).toHaveAttribute('href', note.pdf.url);
    expect(screen.getByRole('link', { name: 'Download source' })).toHaveAttribute(
      'href',
      note.source.url,
    );
    const questions = screen
      .getByText('Sources and related questions', { selector: 'summary' })
      .closest('details')!;
    expect(
      within(questions).getAllByRole('link', { name: 'arXiv:2509.18724v1', hidden: true }),
    ).toHaveLength(2);
    expect(screen.getByRole('link', { name: 'Lean source' })).toHaveAttribute(
      'href',
      note.lean!.url,
    );
    expect(container.querySelector('.badge')).toBeNull();
    expect(screen.getByRole('heading', { name: 'In plain language' })).toBeInTheDocument();
  });

  it('opens sources and the exact-version citation from the paper navigation', async () => {
    const note = projectNotes.find((note) => note.id === 'wang-conjecture326')!;
    renderWithApp(<PublishedNotePage id={note.id} />, fakeApi());
    const navigation = screen.getByRole('navigation', { name: 'On this page' });
    await userEvent.click(
      within(navigation).getByRole('link', { name: 'Sources and related questions' }),
    );
    expect(
      screen.getByText('Sources and related questions', { selector: 'summary' }).closest('details'),
    ).toHaveAttribute('open');
    await userEvent.click(within(navigation).getByRole('link', { name: 'Citation and versions' }));
    expect(document.getElementById('citation')).toHaveAttribute('open');
    expect(document.getElementById('citation')).toHaveTextContent(
      `/papers/${note.id}?version=${note.revision}`,
    );
  });

  it('links the preceding version and marks the current version', () => {
    const note = {
      ...projectNotes.find((item) => item.id === 'wang-conjecture326')!,
      previous_version: '1',
    };
    renderWithApp(<PublishedNotePage id={note.id} note={note} />, fakeApi());
    const history = screen.getByRole('region', { name: 'Version history' });
    expect(history.querySelector('[aria-current="page"]')).toHaveTextContent('Version 2');
    expect(within(history).getByRole('link', { name: 'Version 1' })).toHaveAttribute(
      'href',
      '/papers/wang-conjecture326?version=1',
    );
  });

  it('does not fall back to a newer version when the requested version is absent', () => {
    renderWithApp(<PublishedNotePage id="wang-conjecture326" version="999" />, fakeApi());
    expect(screen.queryByRole('link', { name: 'Read PDF' })).toBeNull();
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Page not found');
  });

  it('finds works by author, title and original source through the shared archive', async () => {
    const matches = findProjectNotes({ q: '2509.18724v1' });
    expect(matches.map((note) => note.id)).toEqual(['wang-conjecture326']);
    expect(findProjectNotes({ author: projectNotes[0]!.authors[0]!.name }).length).toBeGreaterThan(
      0,
    );
    expect(findProjectNotes({ q: 'not-a-matching-scientific-query' })).toEqual([]);
    expect(findProjectNotes({ msc: '11' }).map((note) => note.id)).toContain('b164660-chebfloor');
    expect(findProjectNotes({ msc: '81', q: 'A164660' })).toEqual([]);
    renderWithApp(<PapersPage initialQuery="2509.18724v1" />, fakeApi());
    expect(await screen.findByRole('link', { name: matches[0]!.title })).toHaveAttribute(
      'href',
      '/papers/wang-conjecture326',
    );
    expect(screen.queryByText(/No papers match/)).toBeNull();
  });

  it('shows real research on the home page and follows the global language setting', async () => {
    function LocalizedHome() {
      useLocale();
      return <HomePage />;
    }
    renderWithApp(<LocalizedHome />, fakeApi());
    expect(await screen.findByRole('link', { name: projectNotes[0]!.title })).toBeInTheDocument();
    expect(screen.getAllByRole('link', { name: 'Read PDF' })).toHaveLength(3);
    act(() => setLocale('zh'));
    expect(screen.getByRole('heading', { name: '最新研究' })).toBeInTheDocument();
    expect(screen.queryByText(/Trureturing/)).toBeNull();
    expect(screen.getAllByRole('link', { name: '阅读 PDF' })).toHaveLength(3);
  });

  it('lists all manuscripts in a single bibliography without project branding or review badges', async () => {
    const { container } = renderWithApp(<PapersPage />, fakeApi());
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    expect(screen.getAllByRole('link', { name: 'Read PDF' })).toHaveLength(10);
    expect(screen.queryByRole('link', { name: 'Source files' })).toBeNull();
    expect(screen.queryByRole('link', { name: 'Lean source' })).toBeNull();
    expect(container.querySelector('.research-archive-list')?.tagName).toBe('UL');
    for (const [index, note] of projectNotes.entries()) {
      const entry = container.querySelectorAll('.paper-entry')[index]!;
      expect(entry.querySelector('.prose')).toBeNull();
      expect(entry).not.toHaveTextContent(note.authors[0]!.name);
      expect(within(entry as HTMLElement).getByRole('list', { name: 'Subjects' })).toBeVisible();
      expect(entry).not.toHaveTextContent(`Version ${note.revision}`);
      expect(entry.querySelector('.research-entry-sources')).toBeNull();
    }
    expect(container.querySelector('.badge')).toBeNull();
    expect(container).not.toHaveTextContent(/Trureturing|collection|upstream/);
    expect(container.querySelectorAll('.research-archive-list')).toHaveLength(1);
  });
});

it('opens a published manuscript through the ordinary paper route without calling the review API', () => {
  const api = fakeApi();
  renderWithApp(<PaperPage record="wang-conjecture326" version="2" />, api);
  expect(screen.getByRole('link', { name: 'Read PDF' })).toHaveAttribute(
    'href',
    projectNotes.find((note) => note.id === 'wang-conjecture326')!.pdf.url,
  );
  expect(api.getPaper).not.toHaveBeenCalled();
  expect(screen.getByRole('link', { name: 'Research archive' })).toHaveAttribute('href', '/papers');
  expect(screen.getByText(/2026\. http/)).not.toHaveTextContent('Trureturing');
});

it('combines intake paths by date and does not repeat local publications on later pages', async () => {
  const newer = { ...paperSummary, accepted_at: '2026-12-01T00:00:00Z' };
  const older = { ...paperSummary, record: 'older', title: 'An older paper' };
  const listPapers = vi.fn(async (query) =>
    query?.before
      ? { items: [older], next_before: null }
      : { items: [newer], next_before: 'next-cursor' },
  );
  const { container } = renderWithApp(<PapersPage />, fakeApi({ listPapers }));
  await screen.findByRole('link', { name: newer.title });
  expect(container.querySelectorAll('.research-archive-list > li')).toHaveLength(11);
  expect(container.querySelector('.research-archive-list > li')).toHaveTextContent(newer.title);
  await userEvent.click(screen.getByRole('button', { name: 'Older →' }));
  await screen.findByRole('link', { name: older.title });
  expect(container.querySelectorAll('.research-archive-list > li')).toHaveLength(1);
  expect(listPapers).toHaveBeenLastCalledWith(
    expect.objectContaining({ before: 'next-cursor', limit: 25 }),
    expect.anything(),
  );
  await userEvent.click(screen.getByRole('button', { name: '← Newer' }));
  await screen.findByRole('link', { name: newer.title });
  expect(container.querySelectorAll('.research-archive-list > li')).toHaveLength(11);
});

it('preserves a live exact-version DOI through archive, paper citation and reference-manager metadata', async () => {
  const old = projectNotes[0]!;
  const live = {
    ...liveVersion(old),
    archive: { doi: '10.5281/zenodo.23957560', concept_doi: '10.5281/zenodo.23957559' },
  };
  const api = fakeApi({
    listCollectedPapers: vi.fn(async () => ({ items: [live], next_before: null })),
    getCollectedPaper: vi.fn(async () => live),
  });
  const archive = renderWithApp(<PapersPage initialQuery={live.archive.doi} />, api);
  expect(await screen.findByRole('link', { name: live.archive.doi })).toHaveAttribute(
    'href',
    'https://doi.org/' + live.archive.doi,
  );
  archive.unmount();
  const paper = renderWithApp(<PaperPage record={live.id} />, api);
  expect(await screen.findByRole('link', { name: live.archive.doi })).toHaveAttribute(
    'href',
    'https://doi.org/' + live.archive.doi,
  );
  expect(document.getElementById('citation')).toHaveTextContent(
    'https://doi.org/' + live.archive.doi,
  );
  expect(document.getElementById('citation')).not.toHaveTextContent(live.archive.concept_doi);
  expect(document.querySelector('meta[name="citation_doi"]')).toHaveAttribute(
    'content',
    live.archive.doi,
  );
  expect(document.querySelector('meta[name="citation_pdf_url"]')).toHaveAttribute(
    'content',
    new URL(live.pdf.url, window.location.origin).href,
  );
  expect(document.querySelector('link[rel="canonical"]')).toHaveAttribute(
    'href',
    `${window.location.origin}/papers/doi/${live.archive.doi}`,
  );
  expect(document.querySelector('meta[name="citation_journal_title"]')).toBeNull();
  await waitFor(() => expect(document.title).toBe('The updated published result · Mathesis'));
  expect(document.querySelectorAll('title')).toHaveLength(1);
  paper.unmount();
  renderWithApp(<PublishedNotePage id={old.id} note={old} />, fakeApi());
  expect(document.querySelector('meta[name="citation_doi"]')).toBeNull();
  expect(document.getElementById('citation')).toHaveTextContent(
    `/papers/${old.id}?version=${old.revision}`,
  );
});

describe('author names delivered in two written forms', () => {
  const delivered = (id: string) =>
    snapshot.works.find((work) => work.id === id)!.authors.map((a) => a.name);

  it('finds and lists every manuscript under one name, whichever form is asked for', async () => {
    // The shipped snapshot keeps the names exactly as each producer delivered them.
    expect(new Set(snapshot.works.flatMap((work) => work.authors.map((a) => a.name)))).toEqual(
      new Set(['Ma, Haobo', 'Zhang, Wenlin', 'Haobo Ma', 'Wenlin Zhang']),
    );
    expect(new Set(projectNoteVersions.flatMap((n) => n.authors.map((a) => a.name)))).toEqual(
      new Set(['Haobo Ma', 'Wenlin Zhang']),
    );
    const all = projectNotes.map((note) => note.id).sort();
    for (const author of ['Haobo Ma', 'Ma, Haobo', 'haobo ma', 'Wenlin Zhang', 'Zhang, Wenlin']) {
      expect(
        findProjectNotes({ author })
          .map((note) => note.id)
          .sort(),
        author,
      ).toEqual(all);
    }
    // A name is neither reordered without its comma nor matched across two authors.
    expect(findProjectNotes({ author: 'Ma Haobo' })).toEqual([]);
    expect(findProjectNotes({ author: 'Haobo Ma Wenlin' })).toEqual([]);
    // The search box takes a name in either form as well.
    for (const q of ['Haobo Ma', 'Ma, Haobo']) {
      expect(
        findProjectNotes({ q })
          .map((note) => note.id)
          .sort(),
        q,
      ).toEqual(all);
    }

    const { container } = renderWithApp(
      <PapersPage initialFilters={{ author: 'Ma, Haobo' }} />,
      fakeApi(),
    );
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    expect(container.querySelectorAll('.paper-entry')).toHaveLength(10);
    expect(container.querySelector('.paper-entry .author-name')).toBeNull();
  });

  it('cites a manuscript and describes it to reference managers in the canonical form', () => {
    const note = projectNotes.find((note) => delivered(note.id)[0] === 'Ma, Haobo')!;
    expect(delivered(note.id)).toEqual(['Ma, Haobo', 'Zhang, Wenlin']);
    renderWithApp(<PublishedNotePage id={note.id} />, fakeApi());
    expect(document.getElementById('citation')).toHaveTextContent(
      `Haobo Ma; Wenlin Zhang. ${note.title}`,
    );
    expect(
      [...document.querySelectorAll('meta[name="citation_author"]')].map((meta) =>
        meta.getAttribute('content'),
      ),
    ).toEqual(['Haobo Ma', 'Wenlin Zhang']);
  });
});

it('links each named problem of a live collected work to its lasting problem page', async () => {
  const old = projectNotes.find((note) => note.id === 'wang-conjecture326')!;
  const [first, second] = old.problems;
  const live: CollectedPaper = {
    ...liveVersion(old),
    // The second problem has no page: an earlier version whose work no longer names it.
    problem_links: [{ id: 'first-problem', title: first!.name }, null],
  };
  const api = fakeApi({ getCollectedPaper: vi.fn(async () => live) });
  renderWithApp(<PaperPage record={live.id} />, api);
  await screen.findByRole('heading', { name: live.title });
  const questions = screen
    .getByText('Sources and related questions', { selector: 'summary' })
    .closest('details')!;
  expect(within(questions).getByRole('link', { name: first!.name, hidden: true })).toHaveAttribute(
    'href',
    '/problems/first-problem',
  );
  expect(within(questions).queryByRole('link', { name: second!.name, hidden: true })).toBeNull();
  expect(within(questions).getByText(second!.name)).toBeInTheDocument();
  expect(
    within(questions).getAllByRole('link', { name: 'arXiv:2509.18724v1', hidden: true }),
  ).toHaveLength(2);
});

it('carries live collected materials through the paper adapter and omits them on an earlier version', async () => {
  const live = { ...liveVersion(), materials: paperMaterials };
  const page = renderWithApp(
    <PaperPage record={live.id} />,
    fakeApi({
      getCollectedPaper: vi.fn(async () => live),
    }),
  );
  await screen.findByRole('region', { name: 'Materials' });
  expect(screen.getByRole('link', { name: 'Repository' })).toHaveAttribute(
    'href',
    paperMaterials.repository_url,
  );
  expect(screen.getAllByRole('heading', { name: 'In plain language' })).toHaveLength(1);
  expect(screen.getByRole('link', { name: 'Visualizations' })).toHaveAttribute(
    'href',
    '#visualizations',
  );
  expect(screen.getByRole('region', { name: 'Visualizations' })).toContainElement(
    screen.getByTitle('Interactive explanation 1'),
  );
  page.unmount();
  renderWithApp(
    <PaperPage record={live.id} version="1" />,
    fakeApi({
      getCollectedPaper: vi.fn(async () => ({ ...live, revision: '1', materials: undefined })),
    }),
  );
  await screen.findByRole('heading', { level: 1, name: live.title });
  expect(screen.queryByRole('region', { name: 'Materials' })).not.toBeInTheDocument();
});

it('shows methodology, repository issues and complete release history on collected versions', async () => {
  const live: CollectedPaper = {
    ...liveVersion(),
    id: 'human-in-the-loop-automated-research',
    kind: 'methodology',
    repository_url: 'https://github.com/mathesis-papers/human-in-the-loop-automated-research',
    issues_url: 'https://github.com/mathesis-papers/human-in-the-loop-automated-research/issues',
    version_label: 'v2.0',
    changelog: 'Add **causal ablation**.',
    revision: '2',
    previous_version: '1',
    versions: [
      {
        revision: '1',
        published_on: '2026-11-20T00:00:00Z',
        version_label: 'v1.0',
        changelog: 'Initial protocol.',
        archive: { doi: '10.5281/zenodo.100' },
        pdf: { url: '/v1.pdf' },
        source: { url: '/v1.zip' },
      },
      {
        revision: '2',
        published_on: '2026-11-27T00:00:00Z',
        version_label: 'v2.0',
        changelog: 'Add **causal ablation**.',
        pdf: { url: '/v2.pdf' },
        source: { url: '/v2.zip' },
      },
    ],
  };
  const api = fakeApi({ getCollectedPaper: vi.fn(async () => live) });
  function LocalizedPaper() {
    useLocale();
    return <PaperPage record={live.id} />;
  }
  renderWithApp(<LocalizedPaper />, api);
  await screen.findByRole('heading', { name: live.title });
  expect(screen.getByText('Methodology')).toBeVisible();
  expect(screen.getByRole('link', { name: 'View source repository' })).toHaveAttribute(
    'href',
    live.repository_url,
  );
  expect(screen.getByRole('link', { name: 'Open issue / suggest revision' })).toHaveAttribute(
    'href',
    live.issues_url,
  );
  const history = screen.getByRole('region', { name: 'Version history' });
  expect(within(history).getByText('Initial protocol.')).toBeVisible();
  expect(within(history).getByText('causal ablation')).toBeVisible();
  expect(within(history).getByRole('link', { name: 'Version 1' })).toHaveAttribute(
    'href',
    `/papers/${live.id}?version=1`,
  );
  expect(within(history).getByRole('link', { name: 'PDF' })).toHaveAttribute('href', '/v1.pdf');
  act(() => setLocale('zh'));
  expect(screen.getByText('方法论')).toBeVisible();
  expect(screen.getByRole('link', { name: '提出问题或修订建议' })).toBeVisible();
});

it('includes methodology in the archive and supports an explicit methodology filter', async () => {
  const live = {
    ...liveVersion(),
    id: 'methodology-protocol',
    title: 'Methodology protocol',
    kind: 'methodology' as const,
  };
  const api = fakeApi({
    listCollectedPapers: vi.fn(async () => ({ items: [live], next_before: null })),
  });
  const math = renderWithApp(<PapersPage />, api);
  await waitFor(() => expect(api.listCollectedPapers).toHaveBeenCalled());
  expect(await screen.findByRole('link', { name: live.title })).toBeVisible();
  expect(api.listPapers).toHaveBeenCalledWith(
    expect.not.objectContaining({ exclude_kind: 'methodology' }),
    expect.anything(),
  );
  math.unmount();
  renderWithApp(<PapersPage initialFilters={{ kind: 'methodology' }} />, api);
  await screen.findByRole('link', { name: live.title });
  expect(api.listPapers).toHaveBeenLastCalledWith(
    expect.objectContaining({ kind: 'methodology' }),
    expect.anything(),
  );
  expect(api.listCollectedPapers).toHaveBeenLastCalledWith(
    expect.objectContaining({ kind: 'methodology' }),
    expect.anything(),
  );
  expect(screen.getByRole('option', { name: 'Methodology' })).toHaveValue('methodology');
});

it('keeps explicit collected-version reads pinned when that version has an archive DOI', async () => {
  const live = { ...projectNotes[0]!, archive: { doi: '10.5281/zenodo.100' } };
  window.history.pushState(null, '', `/papers/${live.id}?version=${live.revision}`);
  const page = renderWithApp(
    <PublishedNotePage id={live.id} version={live.revision} note={live} />,
    fakeApi(),
  );
  expect(screen.getByRole('heading', { level: 1, name: live.title })).toBeVisible();
  expect(window.location.pathname).toBe(`/papers/${live.id}`);
  expect(window.location.search).toBe(`?version=${live.revision}`);
  page.unmount();
  renderWithApp(<PublishedNotePage id={live.id} version="999" note={live} />, fakeApi());
  expect(screen.getByRole('heading', { level: 1, name: 'Page not found' })).toBeVisible();
});

describe('Human-in-the-Loop programme edition', () => {
  const note = liveVersion();
  const edition: CollectedPaper = {
    ...note,
    title: 'Human-in-the-Loop Automated Research: Verification-Centered Scientific Discovery',
    id: 'human-in-the-loop-automated-research',
    kind: 'methodology',
    revision: '2',
    pdf: {
      ...note.pdf,
      sha256: '442a2947b57863bfd0c1c3a4737583d34fcf2ee0ac450bb7e7d6f285a03d9d46',
    },
    authors: Array.from({ length: 16 }, (_, i) => ({ name: 'Researcher ' + (i + 1) })),
    archive: undefined,
    problems: [],
  };

  const v13: CollectedPaper = {
    ...edition,
    revision: '3',
    version_label: 'v1.3',
    pdf: {
      url: `/api/v1/collected-papers/${edition.id}/files/pdf?version=3`,
      bytes: 4725545,
      sha256: 'cdf7f63e478bfcbe7bdc2beb9beb2668665348d765c43c9b3682b594085762b9',
    },
  };

  const v14: CollectedPaper = {
    ...edition,
    revision: '4',
    version_label: 'v1.4',
    pdf: {
      url: `/api/v1/collected-papers/${edition.id}/files/pdf?version=4`,
      bytes: 4725160,
      sha256: 'acb9027dbc7b696e8407fe50b5a94c2cd2e082ddadfe89403d792b7e57be4ebf',
    },
  };

  it.each([
    { id: 'another-methodology' },
    { revision: '1' },
    { revision: '3' },
    { pdf: note.pdf },
    { pdf: v13.pdf },
    { ...v13, revision: '4' },
    { ...v14, revision: '3' },
    { ...v14, revision: '5' },
    { ...v13, kind: 'paper' as const },
    { ...v13, id: 'another-methodology' },
  ])('preserves the usual reader for a different work, version or PDF %j', async (change) => {
    const live = { ...edition, ...change };
    renderWithApp(<PaperPage record={live.id} />, fakeApi({ getCollectedPaper: async () => live }));
    expect(await screen.findByRole('link', { name: 'Researcher 1' })).toBeVisible();
    expect(screen.queryByText('Research programme')).toBeNull();
    expect(screen.queryByText('Lean4Human · Open research programme')).toBeNull();
  });

  it.each([
    { live: v13, version: undefined },
    { live: v13, version: '3' },
    { live: v14, version: undefined },
    { live: v14, version: '4' },
  ])(
    'shows the matching cover and project credit for $live.version_label (version=$version)',
    async ({ live, version }) => {
      renderWithApp(
        <PaperPage record={live.id} version={version} />,
        fakeApi({ getCollectedPaper: async () => live }),
      );
      expect(await screen.findByText('Lean4Human · Open research programme')).toBeVisible();
      expect(screen.getByRole('heading', { level: 1, name: live.title })).toBeVisible();
      const credit =
        live === v14 ? 'Lean4Human (The Omega Institute)' : 'Omega · A Chrono AI project';
      expect(screen.getByText('29 December 2026').parentElement).toHaveTextContent(
        `${credit} · 29 December 2026`,
      );
      expect(screen.getByText(/5,176 results in mathematics and physics/)).toBeVisible();
      expect(screen.getByText(/38 countries and regions/)).toBeVisible();
      expect(
        screen.getByRole('group', { name: 'Lean4Human programme cover' }).querySelector('a'),
      ).toHaveAttribute('href', live.pdf.url);
      expect(screen.getByRole('link', { name: 'Read the paper' })).toHaveAttribute(
        'href',
        live.pdf.url,
      );
      expect(screen.getByRole('link', { name: 'Explore problems on Lean4Human' })).toHaveAttribute(
        'href',
        'https://lean4human.org/en/problems',
      );
      const authors = document.querySelectorAll('meta[name="citation_author"]');
      expect(Array.from(authors, (tag) => tag.getAttribute('content'))).toEqual(
        live.authors.map(({ name }) => name),
      );
      const byline = screen.getByText(/Authors and affiliations/).closest('details');
      expect(byline).not.toHaveAttribute('open');
      expect(byline).not.toHaveTextContent('The Omega Institute');
    },
  );

  it.each([v13, v14])('searches the $version_label directory in both languages', async (live) => {
    const user = userEvent.setup();
    function LocalizedPaper() {
      useLocale();
      return <PaperPage record={live.id} version={live.revision} />;
    }
    renderWithApp(<LocalizedPaper />, fakeApi({ getCollectedPaper: async () => live }));
    expect(
      await screen.findByRole('heading', { level: 2, name: /349 institutions/ }),
    ).toBeVisible();
    const featured = within(screen.getByRole('list', { name: 'Selected institutions' }))
      .getAllByRole('listitem')
      .map((row) => row.textContent);
    expect(new Set(featured).size).toBe(48);
    const berkeley = 'University of California, Berkeley';
    const washington = 'University of Washington';
    expect(featured).toEqual(expect.arrayContaining([berkeley, washington]));
    await user.click(screen.getByText(/Explore all 700 institutions/));
    const search = await screen.findByRole('searchbox', { name: 'Search institutions' });
    const names = (group: string) =>
      Array.from(
        screen.getByRole('region', { name: group }).querySelectorAll('li'),
        (item) => item.textContent,
      );
    const joint = names('Joint preprints');
    const exchanges = names('Research correspondence');
    const outreach = names('Further outreach');
    expect([joint.length, exchanges.length, outreach.length]).toEqual([18, 331, 351]);
    expect(new Set([...joint, ...exchanges, ...outreach]).size).toBe(700);
    expect(exchanges).toEqual(expect.arrayContaining([berkeley, washington]));
    expect(outreach).toContain('University of Washington Bothell');
    expect(featured.every((name) => joint.includes(name) || exchanges.includes(name))).toBe(true);
    await user.type(search, 'berkeley');
    act(() => setLocale('zh'));
    const credit = live === v14 ? 'Lean4Human (The Omega Institute)' : 'Omega · Chrono AI 旗下项目';
    expect(screen.getByText('2026 年 12 月 29 日').parentElement).toHaveTextContent(credit);
    expect(screen.getByText(/5,176 项数学与物理成果/)).toBeVisible();
    expect(screen.getByText(/38 个国家和地区/)).toBeVisible();
    expect(screen.getByRole('searchbox', { name: '搜索机构' })).toHaveValue('berkeley');
    expect(screen.getByRole('region', { name: '科研邮件往来' })).toHaveTextContent(berkeley);
    expect(screen.getByText('共 700 家机构，匹配 1 家')).toBeVisible();
  });

  it('presents the directory alongside the verified edition and preserves the paper metadata', async () => {
    const user = userEvent.setup();
    function LocalizedPaper() {
      useLocale();
      return <PaperPage record={edition.id} version="2" />;
    }
    renderWithApp(<LocalizedPaper />, fakeApi({ getCollectedPaper: async () => edition }));
    await screen.findByText('Research programme');
    expect(screen.getByRole('heading', { level: 1, name: edition.title })).toBeVisible();
    expect(screen.getByRole('heading', { level: 2, name: /348 institutions/ })).toBeVisible();
    expect(screen.getByRole('link', { name: 'Read the paper' })).toHaveAttribute(
      'href',
      edition.pdf.url,
    );
    expect(screen.getByRole('heading', { name: 'Abstract' })).toBeVisible();
    expect(document.querySelectorAll('meta[name="citation_author"]')).toHaveLength(16);
    const byline = screen.getByText(/Authors and affiliations/);
    expect(byline.closest('details')).not.toHaveAttribute('open');
    await user.click(byline);
    expect(screen.getByRole('link', { name: 'Researcher 16' })).toBeVisible();
    const selected = within(screen.getByRole('list', { name: 'Selected institutions' }));
    const featured = selected.getAllByRole('listitem').map((row) => row.textContent);
    expect(new Set(featured).size).toBe(46);
    expect(featured).toContain('University of Michigan');
    expect(featured).not.toContain('University of California, Berkeley');
    expect(featured).not.toContain('University of Washington');
    const summary = screen.getByText(/Explore all 700 institutions/);
    await user.click(summary);
    const search = await screen.findByRole('searchbox', { name: 'Search institutions' });
    const directory = summary.closest('details')!;
    const all = Array.from(directory.querySelectorAll('li'), (item) => item.textContent);
    expect(all).toHaveLength(700);
    expect(new Set(all).size).toBe(700);
    const names = (group: string) =>
      Array.from(
        screen.getByRole('region', { name: group }).querySelectorAll('li'),
        (item) => item.textContent,
      );
    const joint = names('Joint preprints');
    const exchanges = names('Research correspondence');
    const outreach = names('Further outreach');
    expect([joint.length, exchanges.length, outreach.length]).toEqual([18, 330, 352]);
    expect(outreach).toContain('University of California, Berkeley');
    expect(featured.every((name) => joint.includes(name) || exchanges.includes(name))).toBe(true);
    const active = within(directory);
    expect(active.getByText('University of Michigan')).toHaveAttribute(
      'href',
      'https://arxiv.org/abs/2612.34816v1',
    );
    expect(all.join('')).not.toContain('@');
    await user.type(search, 'sao paulo');
    expect(active.getByText('University of São Paulo')).toBeVisible();
    act(() => setLocale('zh'));
    expect(screen.getByRole('searchbox', { name: '搜索机构' })).toHaveValue('sao paulo');
    await user.type(search, 'zz');
    expect(active.getByText('没有匹配的机构')).toBeVisible();
    expect(document.querySelector('meta[name="citation_title"]')).toHaveAttribute(
      'content',
      edition.title,
    );
  });
});
