import { describe, expect, it } from 'vitest';
import { parseRoute, routePath, paperRoute, type Route } from './routes';

const ROUTES: Route[] = [
  { kind: 'home' },
  { kind: 'subjects' },
  { kind: 'subject', msc: '11' },
  { kind: 'paper', record: 'a-note', version: '2' },
  { kind: 'paper', record: 'doi:10.5281/zenodo.24212412' },
  { kind: 'paper', record: 'doi:10.1000/a/b(with)?query#fragment' },
  { kind: 'papers' },
  { kind: 'papers', q: 'Ada Example' },
  { kind: 'submission', id: 'sub-1', staff: true },
  { kind: 'formalizations' },
  { kind: 'formalizations', view: 'graph' },
  { kind: 'formalizations', view: 'list', source: 'requests' },
  { kind: 'formalizations', msc: '81', focus: 'module:Quantum/Base' },
  { kind: 'learn_lean' },
  { kind: 'formalizations', view: 'list', q: 'gaps' },
  { kind: 'formalizations', view: 'list', request: 575 },
  { kind: 'formalizations', view: 'list', prepared: 'mathesis-papers/doi-title/window-separation' },
  { kind: 'leaderboard', category: 'formalization' },
  { kind: 'result', record: 'a-note', claim: 's1', version: '2' },
  { kind: 'submit', intake: 'lean', record: 'a-note', claim: 's1', version: '2' },
  { kind: 'submit', intake: 'lean' },
  { kind: 'submit', intake: 'review' },
  { kind: 'submit', intake: 'conjecture' },
  { kind: 'submit', intake: 'lean', record: 'WP-2026-0001', claim: 'C1' },
  { kind: 'submit', intake: 'lean', problem: 'a-curated-problem' },
  { kind: 'paper', record: 'WP-2026-0001' },
  { kind: 'policy' },
  { kind: 'submit' },
  { kind: 'submissions' },
  { kind: 'queue' },
  { kind: 'submission', id: 'sub-1' },
  { kind: 'people' },
  { kind: 'authors' },
  { kind: 'author', name: 'Ada Lovelace' },
  { kind: 'contribute' },
  { kind: 'tasks' },
  { kind: 'tasks', submission: 'sub 1' },
  { kind: 'tasks', submission: 'sub-1', taskKind: 'literature_check' },
  { kind: 'task', id: 'task-1' },
  { kind: 'contributors' },
];

describe('routes', () => {
  it.each(ROUTES)('round-trips %o', (route) => {
    const path = routePath(route);
    const [pathname, search = ''] = path.split('?');
    expect(parseRoute(pathname ?? '', search ? `?${search}` : '')).toEqual(route);
  });

  it('tolerates a trailing slash', () => {
    expect(parseRoute('/papers/')).toEqual({ kind: 'papers' });
  });

  it('rejects unrecognized formalization subjects instead of showing a combined graph', () => {
    expect(parseRoute('/formalizations', '?msc=99')).toEqual({
      kind: 'not_found',
      path: '/formalizations',
    });
  });

  it('ignores an unknown task kind in the query', () => {
    expect(parseRoute('/tasks', '?kind=wish')).toEqual({ kind: 'tasks' });
  });

  it.each([
    '/nope',
    '/subjects/99',
    '/subjects/Number%20theory',
    '/papers/a/b',
    '/papers/%',
    '/papers/doi/not-a-doi/a-title',
    '/papers/doi/10.5281/..',
    '/submissions/..',
    '/wishes',
    '/ledger',
    '/records',
  ])('rejects %s', (p) => {
    expect(parseRoute(p)).toEqual({ kind: 'not_found', path: p });
  });
});

it('uses the recorded DOI for public paper addresses and retains an identifier without a DOI', () => {
  expect(
    routePath(paperRoute('a-long-paper-title', 'https://doi.org/10.5281/zenodo.24212412')),
  ).toBe('/papers/doi/10.5281/zenodo.24212412');
  expect(routePath(paperRoute('no-doi'))).toBe('/papers/no-doi');
});

it('round-trips a shareable academic search and a permanent result link', () => {
  const route = {
    kind: 'papers' as const,
    q: 'prime gaps',
    author: 'A. Author',
    msc: '11',
    work: 'paper' as const,
  };
  const url = new URL(routePath(route), 'https://mathesis.example');
  expect(parseRoute(url.pathname, url.search)).toEqual(route);
  const result = { kind: 'result' as const, record: 'WP-2026-0001', claim: 'C1' };
  expect(parseRoute(routePath(result))).toEqual(result);
});

it('keeps shared collection URLs readable without a separate project page', () => {
  expect(parseRoute('/projects')).toEqual({ kind: 'papers' });
  expect(parseRoute('/projects/trureturing')).toEqual({ kind: 'papers' });
  const paper = parseRoute('/projects/trureturing/notes/a-note', '?version=2');
  expect(paper).toEqual({ kind: 'paper', record: 'a-note', version: '2' });
  expect(routePath(paper)).toBe('/papers/a-note?version=2');
});
