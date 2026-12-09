import type { TaskKind } from '../api/types';
import { findSubject } from '../lib/subjects';
import { normaliseDoi } from '../lib/links';

export type Route =
  | { kind: 'home' }
  | { kind: 'explore'; id?: string }
  | { kind: 'preprints'; id?: string }
  | { kind: 'subjects' }
  | { kind: 'subject'; msc: string }
  | { kind: 'research_graph'; focus?: string; q?: string; before?: string }
  | { kind: 'bindings' }
  | { kind: 'feedback'; id: string; key: string }
  | { kind: 'binding_profile'; person: string }
  | { kind: 'binding'; id: string; key: string }
  | {
      kind: 'papers';
      q?: string;
      author?: string;
      msc?: string;
      work?: 'paper' | 'note' | 'conjecture' | 'methodology';
    }
  | { kind: 'research_problem'; id: string; before?: string }
  | { kind: 'conjectures' }
  | {
      kind: 'formalizations';
      msc?: string;
      focus?: string;
      q?: string;
      before?: string;
      view?: 'list' | 'graph';
      source?: 'requests';
      request?: number;
      target?: string;
      prepared?: string;
    }
  | { kind: 'learn_lean' }
  | { kind: 'conjecture'; record: string; claim: string }
  | { kind: 'leaderboard'; category?: 'formalization' }
  | { kind: 'supporters' }
  | { kind: 'statement'; record: string; claim: string }
  | { kind: 'entrant'; id: string }
  | { kind: 'paper'; record: string; version?: string }
  | { kind: 'result'; record: string; claim: string; version?: string }
  | { kind: 'policy' }
  | {
      kind: 'submit';
      intake?: 'lean' | 'review' | 'conjecture';
      origin?: string;
      record?: string;
      claim?: string;
      version?: string;
      /** A curated problem whose statement and posers prefill the Lean intake. */
      problem?: string;
    }
  | { kind: 'submissions' }
  | { kind: 'queue' }
  | { kind: 'submission'; id: string; staff?: boolean }
  | { kind: 'people' }
  | { kind: 'authors' }
  | { kind: 'author'; name: string }
  | { kind: 'contribute' }
  | { kind: 'tasks'; submission?: string; taskKind?: TaskKind }
  | { kind: 'task'; id: string }
  | { kind: 'contributors' }
  | { kind: 'not_found'; path: string };

const TASK_KIND_VALUES: readonly string[] = ['judge_escape', 'literature_check', 'probe'];

function decodeSegment(value: string): string | null {
  if (value === '') return null;
  try {
    const decoded = decodeURIComponent(value);
    return decoded === '' || decoded === '.' || decoded === '..' || decoded.includes('/')
      ? null
      : decoded;
  } catch {
    return null;
  }
}

/** Parse a location (`pathname` plus optional `search`) into a route. */
export function parseRoute(pathname: string, search = ''): Route {
  const path = pathname.length > 1 ? pathname.replace(/\/+$/, '') : pathname;
  if (path === '/' || path === '') return { kind: 'home' };
  const notFound: Route = { kind: 'not_found', path: pathname };
  if (!path.startsWith('/')) return notFound;
  const segments = path.slice(1).split('/').map(decodeSegment);
  if (segments.some((s) => s === null)) return notFound;
  const [first, second] = segments as string[];
  if (segments.length <= 2 && (first === 'explore' || first === 'preprints'))
    return { kind: first, ...(second ? { id: second } : {}) };
  if (first === 'papers' && second === 'doi' && segments.length >= 4) {
    const doi = segments.slice(2).join('/');
    if (!/^10\.\d{4,9}\/[^\s]+$/.test(doi)) return notFound;
    const version = new URLSearchParams(search).get('version');
    return { kind: 'paper', record: 'doi:' + doi, ...(version ? { version } : {}) };
  }

  // Previously shared collection URLs remain readable as ordinary paper/archive links.
  if (path === '/projects/trureturing') return { kind: 'papers' };
  if (
    segments.length === 4 &&
    first === 'projects' &&
    second === 'trureturing' &&
    segments[2] === 'notes'
  ) {
    const version = new URLSearchParams(search).get('version');
    return { kind: 'paper', record: segments[3] as string, ...(version ? { version } : {}) };
  }

  if (segments.length === 1) {
    switch (first) {
      case 'subjects':
        return { kind: 'subjects' };
      case 'projects':
        return { kind: 'papers' };
      case 'research-graph': {
        const params = new URLSearchParams(search);
        return {
          kind: 'research_graph',
          ...(params.get('focus') ? { focus: params.get('focus')! } : {}),
          ...(params.get('q') ? { q: params.get('q')! } : {}),
          ...(params.get('before') ? { before: params.get('before')! } : {}),
        };
      }
      case 'bindings':
        return { kind: 'bindings' };
      case 'supporters':
        return { kind: 'supporters' };
      case 'leaderboard':
        return {
          kind: 'leaderboard',
          ...(new URLSearchParams(search).get('category') === 'formalization'
            ? { category: 'formalization' as const }
            : {}),
        };
      case 'conjectures':
        return { kind: 'conjectures' };
      case 'papers': {
        const params = new URLSearchParams(search);
        const q = params.get('q')?.trim();
        const author = params.get('author')?.trim();
        const msc = params.get('msc')?.trim();
        const work = params.get('type');
        return {
          kind: 'papers',
          ...(q ? { q } : {}),
          ...(author ? { author } : {}),
          ...(msc ? { msc } : {}),
          ...(work === 'paper' || work === 'note' || work === 'conjecture' || work === 'methodology'
            ? { work }
            : {}),
        };
      }
      case 'policy':
        return { kind: 'policy' };
      case 'learn-lean':
        return { kind: 'learn_lean' };
      case 'formalizations': {
        const params = new URLSearchParams(search);
        const request = Number(params.get('request'));
        const target = params.get('target');
        const prepared = params.get('prepared');
        const selectedRequest = Number.isSafeInteger(request) && request > 0;
        const selectedTarget = !selectedRequest && target && target.length <= 320;
        const msc = params.get('msc');
        if (msc && !findSubject(msc)) return notFound;
        return {
          kind: 'formalizations',
          ...(msc ? { msc } : {}),
          ...(params.get('focus') ? { focus: params.get('focus')! } : {}),
          ...(params.get('q') ? { q: params.get('q')! } : {}),
          ...(params.get('before') ? { before: params.get('before')! } : {}),
          ...(params.get('view') === 'graph' ? { view: 'graph' as const } : {}),
          ...(params.get('view') === 'list' || selectedRequest || selectedTarget
            ? { view: 'list' as const }
            : {}),
          ...(params.get('source') === 'requests' ? { source: 'requests' as const } : {}),
          ...(selectedRequest ? { request } : {}),
          ...(selectedTarget ? { target } : {}),
          ...(prepared && prepared.length <= 320 ? { prepared, view: 'list' as const } : {}),
        };
      }
      case 'submit': {
        const params = new URLSearchParams(search);
        return {
          kind: 'submit',
          ...(params.get('origin') ? { origin: params.get('origin')!.slice(0, 2000) } : {}),
          ...(params.get('type') === 'lean'
            ? { intake: 'lean' as const }
            : params.get('type') === 'review'
              ? { intake: 'review' as const }
              : params.get('type') === 'conjecture'
                ? { intake: 'conjecture' as const }
                : {}),
          ...(params.get('record') && params.get('claim')
            ? {
                intake: 'lean' as const,
                record: params.get('record')!,
                claim: params.get('claim')!,
                ...(params.get('version') ? { version: params.get('version')! } : {}),
              }
            : params.get('problem')
              ? { intake: 'lean' as const, problem: params.get('problem')! }
              : {}),
        };
      }
      case 'submissions':
        return { kind: 'submissions' };
      case 'queue':
        return { kind: 'queue' };
      case 'people':
        return { kind: 'people' };
      case 'authors':
        return { kind: 'authors' };
      case 'contribute':
        return { kind: 'contribute' };
      case 'tasks': {
        const params = new URLSearchParams(search);
        const route: Route = { kind: 'tasks' };
        const submission = params.get('submission');
        const kind = params.get('kind');
        if (submission) route.submission = submission;
        if (kind && TASK_KIND_VALUES.includes(kind)) route.taskKind = kind as TaskKind;
        return route;
      }
      case 'contributors':
        return { kind: 'contributors' };
    }
    return notFound;
  }
  if (segments.length === 3 && first === 'staff' && second === 'submissions')
    return { kind: 'submission', id: segments[2] as string, staff: true };
  if (segments.length === 4 && first === 'papers' && segments[2] === 'results') {
    const version = new URLSearchParams(search).get('version');
    return {
      kind: 'result',
      record: second as string,
      claim: segments[3] as string,
      ...(version ? { version } : {}),
    };
  }
  if (segments.length === 4 && first === 'papers' && segments[2] === 'statements')
    return { kind: 'statement', record: second as string, claim: segments[3] as string };
  if (segments.length === 3 && first === 'feedback')
    return { kind: 'feedback', id: second as string, key: segments[2] as string };
  if (segments.length === 3 && first === 'bindings')
    return { kind: 'binding', id: second as string, key: segments[2] as string };
  if (segments.length === 3 && first === 'conjectures')
    return { kind: 'conjecture', record: second as string, claim: segments[2] as string };
  if (segments.length === 2 && second !== undefined) {
    switch (first) {
      case 'subjects':
        return findSubject(second) ? { kind: 'subject', msc: second } : notFound;
      case 'binding-contributors':
        return { kind: 'binding_profile', person: second };
      case 'problems':
        return {
          kind: 'research_problem',
          id: second,
          ...(new URLSearchParams(search).get('before')
            ? { before: new URLSearchParams(search).get('before')! }
            : {}),
        };
      case 'authors':
        return { kind: 'author', name: second };
      case 'entrants':
        return { kind: 'entrant', id: second };
      case 'papers': {
        const version = new URLSearchParams(search).get('version');
        return { kind: 'paper', record: second, ...(version ? { version } : {}) };
      }
      case 'submissions':
        return { kind: 'submission', id: second };
      case 'tasks':
        return { kind: 'task', id: second };
    }
  }
  return notFound;
}

const seg = encodeURIComponent;

export function routePath(route: Route): string {
  switch (route.kind) {
    case 'explore':
    case 'preprints':
      return `/${route.kind}${route.id ? `/${seg(route.id)}` : ''}`;
    case 'subjects':
      return '/subjects';
    case 'subject':
      return `/subjects/${seg(route.msc)}`;
    case 'research_graph': {
      const params = new URLSearchParams();
      if (route.focus) params.set('focus', route.focus);
      if (route.q) params.set('q', route.q);
      if (route.before) params.set('before', route.before);
      return `/formalizations${params.size ? `?${params}` : ''}`;
    }
    case 'feedback':
      return `/feedback/${seg(route.id)}/${seg(route.key)}`;
    case 'binding_profile':
      return `/binding-contributors/${seg(route.person)}`;
    case 'bindings':
      return '/bindings';
    case 'binding':
      return `/bindings/${seg(route.id)}/${seg(route.key)}`;
    case 'supporters':
      return '/supporters';
    case 'result':
      return (
        `/papers/${seg(route.record)}/results/${seg(route.claim)}` +
        (route.version ? `?version=${seg(route.version)}` : '')
      );
    case 'statement':
      return `/papers/${seg(route.record)}/statements/${seg(route.claim)}`;
    case 'home':
      return '/';
    case 'leaderboard':
      return route.category ? '/leaderboard?category=' + route.category : '/leaderboard';
    case 'entrant':
      return `/entrants/${seg(route.id)}`;
    case 'conjecture':
      return `/conjectures/${seg(route.record)}/${seg(route.claim)}`;
    case 'research_problem':
      return `/problems/${seg(route.id)}${route.before ? `?before=${seg(route.before)}` : ''}`;
    case 'conjectures':
      return '/conjectures';
    case 'papers': {
      const params = new URLSearchParams();
      if (route.q) params.set('q', route.q);
      if (route.author) params.set('author', route.author);
      if (route.msc) params.set('msc', route.msc);
      if (route.work) params.set('type', route.work);
      return `/papers${params.size ? `?${params}` : ''}`;
    }
    case 'paper':
      return (
        (route.record.startsWith('doi:')
          ? '/papers/doi/' + route.record.slice(4).split('/').map(seg).join('/')
          : `/papers/${seg(route.record)}`) +
        (route.version ? `?version=${seg(route.version)}` : '')
      );
    case 'policy':
      return '/policy';
    case 'learn_lean':
      return '/learn-lean';
    case 'formalizations': {
      const params = new URLSearchParams();
      if (route.msc) params.set('msc', route.msc);
      if (route.focus) params.set('focus', route.focus);
      if (route.q) params.set('q', route.q);
      if (route.before) params.set('before', route.before);
      if (route.view) params.set('view', route.view);
      if (route.source) params.set('source', route.source);
      if (route.request) params.set('request', String(route.request));
      else if (route.target) params.set('target', route.target);
      if (route.prepared) params.set('prepared', route.prepared);
      return `/formalizations${params.size ? `?${params}` : ''}`;
    }
    case 'submit': {
      const params = new URLSearchParams();
      if (route.intake) params.set('type', route.intake);
      if (route.origin) params.set('origin', route.origin);
      if (route.record && route.claim) {
        params.set('record', route.record);
        params.set('claim', route.claim);
        if (route.version) params.set('version', route.version);
      } else if (route.problem) params.set('problem', route.problem);
      return `/submit${params.size ? `?${params}` : ''}`;
    }
    case 'submissions':
      return '/submissions';
    case 'queue':
      return '/queue';
    case 'submission':
      return `${route.staff ? '/staff' : ''}/submissions/${seg(route.id)}`;
    case 'people':
      return '/people';
    case 'authors':
      return '/authors';
    case 'author':
      return `/authors/${seg(route.name)}`;
    case 'contribute':
      return '/contribute';
    case 'tasks': {
      const params = new URLSearchParams();
      if (route.submission) params.set('submission', route.submission);
      if (route.taskKind) params.set('kind', route.taskKind);
      const q = params.toString();
      return q === '' ? '/tasks' : `/tasks?${q}`;
    }
    case 'task':
      return `/tasks/${seg(route.id)}`;
    case 'contributors':
      return '/contributors';
    case 'not_found':
      return route.path;
  }
}

export function paperRoute(
  record: string,
  doi?: string,
  version?: string,
): Extract<Route, { kind: 'paper' }> {
  const bare = doi ? normaliseDoi(doi) : '';
  return {
    kind: 'paper',
    record: /^10\.\d{4,9}\/\S+$/.test(bare) ? 'doi:' + bare : record,
    ...(version ? { version } : {}),
  };
}
