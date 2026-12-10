import type { Listing } from './types';
import type { PageParams, RequestOptions } from './client';

export type ProjectRole = 'viewer' | 'contributor' | 'editor';
export type ResourceRights = 'owned' | 'permitted' | 'reference_only';
export interface ProjectResource {
  workspace?: { artifact: string; path: string | null; actor: string; agent_owner: string | null };

  id: string;
  version: number;
  title: string;
  kind: string;
  text: string;
  url: string | null;
  rights: ResourceRights;
  media: { filename: string; content_type: string; blob: { bytes: number; sha256: string } } | null;
  creator: string;
  editor: string;
  created_at: string;
}
export interface ResearchProject {
  id: string;
  owner: string;
  revision: number;
  title: string;
  seed: string;
  seed_revision: number;
  seed_history: {
    version: number;
    title: string;
    seed: string;
    editor: string;
    created_at: string;
  }[];
  members: Record<string, ProjectRole>;
  resources: ProjectResource[];
  repository_maintainers: string[];
  processing_allowed: boolean;
  active_run: string | null;
  created_at: string;
  updated_at: string;
}
export interface ResearchRound {
  summary: string;
  assumptions: string[];
  findings: string[];
  next_steps: string[];
  limits: string[];
}
export interface ExplorationRun {
  workspace?: {
    status: string;
    checkpoint: string | null;
    source_snapshot: string;
    gap: string | null;
  };
  id: string;
  project: string;
  input_digest: string;
  seed_revision: number;
  state: 'queued' | 'running' | 'paused' | 'stopped' | 'completed' | 'failed';
  reason: string | null;
  max_rounds: number;
  deadline: string;
  rounds: ResearchRound[];
  evidence: null | {
    query: string;
    observed_at: string;
    literature: {
      status: string;
      sources?: { id: string; title: string; url: string; abstract: string }[];
    };
    formalization: {
      status: string;
      result?: { hits: { module_path: string; source_excerpt: string }[] };
    };
  };
  created_at: string;
}
export interface PreprintRelease {
  id: string;
  paper: string;
  version: number;
  title: string;
  authors: string[];
  abstract_text: string;
  statement: string;
  resources: ProjectResource[];
  license: string;
  digest: string;
  published_at: string;
  source_revision: number;
}
export interface ResourceInput {
  revision: number;
  id: string | null;
  title: string;
  kind: string;
  text: string;
  url: string | null;
  rights: ResourceRights;
}
export interface StartExploration {
  revision: number;
  request_key: string;
  rounds: number;
  minutes: number;
  processing_request: string;
}
export interface PublishWorkspaceVersion {
  artifact: string;
  title: string;
  kind: string;
  file_version: number | null;
  file_sha256: string | null;
  rights: ResourceRights;
}
export interface PreprintPreparationState {
  schema: 'mathesis.preprint-preparation-state.v1';
  eligible: boolean;
  input: {
    schema: 'mathesis.preprint-preparation-input.v1';
    kind: 'manuscript';
    release: { id: string; paper: string; version: number; sha256: string };
    source: ArchiveFile;
    manuscript: ArchiveFile;
    media: { resource: string; version: number; file: ArchiveFile }[];
    context: Record<string, { start: number; end: number }>;
    selection: { marker: string; time: string; release_sha256: string; package_sha256: string };
  };
}
export interface ExternalProgress {
  proof_reports?: {
    proof: ExternalProgress['observation']['proofs'][number];
    observation_sha256: string;
  }[];
  /** How the immutable delivery binding was created. Never a proof admission. */
  delivery_binding?:
    | { admission: 'automatic'; observation_sha256: string; bound_at: string }
    | { admission: 'staff' };
  observation_sha256: string;
  last_read_state: string;
  /** Unix seconds of the producer's last read. */
  last_checked_at: number;
  observation: {
    origin: {
      work: string;
      version: number;
      /** The prepared target identity this delivery was made for. */
      identity?: string;
      target?: { id: string; reading?: Partial<Record<'en' | 'zh', { title: string }>> };
    };
    reported_status: string;
    evidence_kind: 'receiver_public_report';
    kernel_receipt: null;
    mathesis_proof_admission: false;
    mathesis_credit: false;
    receiver: { repository_url: string; problem_id?: string };
    proofs: {
      proofSha: string;
      proofUrl: string;
      verdict: string;
      runUrl: string | null;
      pullRequestNumber?: string | null;
      pullRequestUrl: string | null;
      author: { githubId: string; login: string } | null;
    }[];
  };
}
export interface PublishPreprint {
  revision: number;
  request_key: string;
  authors: string[];
  abstract_text: string;
  resource_versions: string[];
  workspace_artifacts?: PublishWorkspaceVersion[];
  research_rounds?: string[];
  rights_confirmed: boolean;
  license: string;
}
export const PREPRINT_ARCHIVE_CONSENT = 'preprint-permanent-archive-2026-12-09';
export interface ArchiveFile {
  url: string;
  sha256: string;
  bytes: number;
  license: string;
}
export interface PreprintArchivePackage {
  schema: 'mathesis.preprint-archive-input.v1';
  kind: 'manuscript';
  release: { id: string; paper: string; version: number; sha256: string };
  manuscript: ArchiveFile;
  media: { resource: string; version: number; file: ArchiveFile }[];
}
export interface ArchiveSelection {
  manuscript_resources: string[];
}
export interface ArchivePreview {
  package: PreprintArchivePackage;
  package_sha256: string;
  selection: ArchiveSelection;
  title: string;
  authors: string[];
}
export interface PreprintArchive extends PreprintArchivePackage {
  consent: { marker: string; time: string; release_sha256: string; package_sha256: string };
  doi: string | null;
  concept_doi: string | null;
}
export interface ConfirmArchive {
  request_key: string;
  selection: ArchiveSelection;
  release_sha256: string;
  package_sha256: string;
  marker: string;
  self_contained: boolean;
  rights_confirmed: boolean;
  license: string;
}
export type WorkspaceContext =
  | { kind: 'project' }
  | { kind: 'question'; version: number }
  | { kind: 'artifact'; id: string; selection?: string }
  | { kind: 'resource'; id: string; version: number };
export interface WorkspaceFile {
  path: string;
  version: number;
  blob: { id: string; bytes: number; sha256: string };
  rights: ResourceRights;
  creator: string;
}
export interface WorkspaceArtifact {
  id: string;
  project: string;
  text: string;
  context: WorkspaceContext;
  file: WorkspaceFile | null;
  url: string | null;
  actor: string;
  agent_owner: string | null;
  created_at: string;
}
export interface WorkspaceContribution {
  request_key: string;
  text: string;
  context: WorkspaceContext;
  url?: string;
  file?: { path: string; base_version: number; content_base64: string; rights: ResourceRights };
}
export interface WorkspaceSnapshot {
  id: string;
  project: string;
  project_revision: number;
  question_revision: number;
  artifacts: string[];
  files: WorkspaceFile[];
  digest: string;
  parent: string | null;
  created_at: string;
}
export interface ResearchApi {
  preparation(id: string, options?: RequestOptions): Promise<PreprintPreparationState | null>;
  selectPreparation(
    id: string,
    input: {
      request_key: string;
      release_sha256: string;
      marker: string;
      context: Record<string, { start: number; end: number }>;
      self_contained: boolean;
      rights_confirmed: boolean;
      license: string;
    },
  ): Promise<PreprintPreparationState>;
  setPreparation(
    id: string,
    input: { eligible: boolean; package_sha256: string },
  ): Promise<PreprintPreparationState>;
  preprintProgress(id: string, options?: RequestOptions): Promise<ExternalProgress[]>;
  projectProgress(id: string, options?: RequestOptions): Promise<ExternalProgress[]>;

  archive(id: string, options?: RequestOptions): Promise<PreprintArchive | null>;
  prepareArchive(id: string, selection: ArchiveSelection): Promise<ArchivePreview>;
  confirmArchive(id: string, input: ConfirmArchive): Promise<PreprintArchive>;
  workspaceHistory(
    id: string,
    query?: PageParams,
    options?: RequestOptions,
  ): Promise<Listing<WorkspaceArtifact>>;
  contribute(id: string, input: WorkspaceContribution): Promise<WorkspaceArtifact>;
  workspaceSnapshots(
    id: string,
    query?: PageParams,
    options?: RequestOptions,
  ): Promise<Listing<WorkspaceSnapshot>>;
  commitWorkspace(
    id: string,
    input: {
      request_key: string;
      project_revision: number;
      artifacts: string[];
      parent: string | null;
    },
  ): Promise<WorkspaceSnapshot>;
  workspaceContext(
    id: string,
  ): Promise<{ artifacts: WorkspaceArtifact[]; omitted_artifacts: number; limits: string[] }>;
  workspaceRun(
    id: string,
    input: { snapshot: string; exploration: StartExploration },
  ): Promise<{ run: ExplorationRun; snapshot: string; status: string; prerequisite: string }>;

  list(query?: PageParams, options?: RequestOptions): Promise<Listing<ResearchProject>>;
  create(input: { seed: string; title?: string; request_key?: string }): Promise<ResearchProject>;
  get(id: string, options?: RequestOptions): Promise<ResearchProject>;
  edit(
    id: string,
    input: { revision: number; title: string; seed: string },
  ): Promise<ResearchProject>;
  member(
    id: string,
    person: string,
    revision: number,
    role: ProjectRole | null,
  ): Promise<ResearchProject>;
  repository(id: string, revision: number, maintainers: string[]): Promise<ResearchProject>;
  resource(id: string, input: ResourceInput): Promise<ResearchProject>;
  media(id: string, input: ResourceInput, file: File): Promise<ResearchProject>;
  start(id: string, input: StartExploration): Promise<ExplorationRun>;
  runs(id: string, query?: PageParams, options?: RequestOptions): Promise<Listing<ExplorationRun>>;
  control(id: string, run: string, resume: boolean): Promise<ExplorationRun>;
  publish(id: string, input: PublishPreprint): Promise<PreprintRelease>;
  releases(
    query?: PageParams & { paper?: string },
    options?: RequestOptions,
  ): Promise<Listing<PreprintRelease>>;
  materials(
    id: string,
    options?: RequestOptions,
  ): Promise<{ repository_url: string; site_url: string } | null>;
  release(id: string, options?: RequestOptions): Promise<PreprintRelease>;
}
type Request = <T>(
  method: 'GET' | 'POST' | 'PUT',
  path: string,
  body?: unknown,
  options?: RequestOptions,
) => Promise<T>;
export function researchApi(request: Request, api: (path: string) => string): ResearchApi {
  const path = (id: string, rest = '') => api(`/projects/${encodeURIComponent(id)}${rest}`);
  const query = (q: Record<string, string | number | null | undefined>) => {
    const params = new URLSearchParams();
    Object.entries(q).forEach(([key, value]) => {
      if (value != null) params.set(key, String(value));
    });
    return params.size ? `?${params}` : '';
  };
  return {
    preparation: (id, o) =>
      request('GET', api(`/preprints/${encodeURIComponent(id)}/preparation`), undefined, o),
    selectPreparation: (id, input) =>
      request('POST', api(`/preprints/${encodeURIComponent(id)}/preparation`), input),
    setPreparation: (id, input) =>
      request('PUT', api(`/preprints/${encodeURIComponent(id)}/preparation`), input),
    preprintProgress: (id, o) =>
      request('GET', api(`/preprints/${encodeURIComponent(id)}/external-progress`), undefined, o),
    projectProgress: (id, o) => request('GET', path(id, '/external-progress'), undefined, o),
    archive: (id, o) =>
      request('GET', api(`/preprints/${encodeURIComponent(id)}/archive`), undefined, o),
    prepareArchive: (id, selection) =>
      request('POST', api(`/preprints/${encodeURIComponent(id)}/archive/prepare`), selection),
    confirmArchive: (id, input) =>
      request('POST', api(`/preprints/${encodeURIComponent(id)}/archive`), input),
    workspaceHistory: (id, q = {}, o) =>
      request('GET', path(id, `/workspace/artifacts${query({ ...q })}`), undefined, o),
    contribute: (id, input) => request('POST', path(id, '/workspace/artifacts'), input),
    workspaceSnapshots: (id, q = {}, o) =>
      request('GET', path(id, `/workspace/snapshots${query({ ...q })}`), undefined, o),
    commitWorkspace: (id, input) => request('POST', path(id, '/workspace/snapshots'), input),
    workspaceContext: (id) => request('GET', path(id, '/workspace/context')),
    workspaceRun: (id, input) => request('POST', path(id, '/workspace/runs'), input),
    list: (q = {}, o) => request('GET', api(`/projects${query({ ...q })}`), undefined, o),
    create: (input) => request('POST', api('/projects'), input),
    get: (id, o) => request('GET', path(id), undefined, o),
    edit: (id, input) => request('PUT', path(id), input),
    member: (id, person, revision, role) =>
      request('PUT', path(id, `/members/${encodeURIComponent(person)}`), { revision, role }),
    repository: (id, revision, maintainers) =>
      request('PUT', path(id, '/repository'), { revision, maintainers }),
    resource: (id, input) => request('POST', path(id, '/resources'), input),
    media: (id, input, file) => {
      const body = new FormData();
      body.append('metadata', JSON.stringify(input));
      body.append('file', file);
      return request('POST', path(id, '/media'), body);
    },
    start: (id, input) => request('POST', path(id, '/runs'), input),
    runs: (id, q = {}, o) => request('GET', path(id, `/runs${query({ ...q })}`), undefined, o),
    control: (id, run, resume) =>
      request('POST', path(id, `/runs/${encodeURIComponent(run)}/control`), { resume }),
    publish: (id, input) => request('POST', path(id, '/releases'), input),
    releases: (q = {}, o) => request('GET', api(`/preprints${query({ ...q })}`), undefined, o),
    materials: (id, o) =>
      request('GET', api(`/preprints/${encodeURIComponent(id)}/materials`), undefined, o),
    release: (id, o) => request('GET', api(`/preprints/${encodeURIComponent(id)}`), undefined, o),
  };
}
export const projectMediaUrl = (p: string, r: ProjectResource) =>
  `/api/v1/projects/${encodeURIComponent(p)}/resources/${encodeURIComponent(r.id)}/${r.version}/file`;
export const preprintMediaUrl = (p: string, r: ProjectResource) =>
  `/api/v1/preprints/${encodeURIComponent(p)}/resources/${encodeURIComponent(r.id)}/${r.version}/file`;
