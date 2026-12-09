import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import { author } from '../test/fixtures';
import { fakeApi, renderWithApp } from '../test/render';
import { PROCESSING_REQUEST_VERSION } from '../api/types';
import type {
  ExplorationRun,
  PreprintRelease,
  ProjectResource,
  ResearchProject,
} from '../api/exploration';
import { ExplorePage, ProjectPage, PreprintsPage } from './Explore';

const project: ResearchProject = {
  id: '019b0000-0000-7000-8000-000000000001',
  owner: author.id,
  revision: 2,
  title: 'Graph coloring',
  seed: 'Can every finite connected simple graph be colored with two colors?',
  seed_revision: 1,
  seed_history: [
    {
      version: 1,
      title: 'Graph coloring',
      seed: 'Can every finite connected simple graph be colored with two colors?',
      editor: author.id,
      created_at: '2026-12-08T00:00:00Z',
    },
  ],
  members: {},
  resources: [],
  repository_maintainers: [],
  processing_allowed: false,
  active_run: null,
  created_at: '2026-12-08T00:00:00Z',
  updated_at: '2026-12-08T00:00:00Z',
};
const resource: ProjectResource = {
  id: 'resource-1',
  version: 2,
  title: 'Triangle figure',
  kind: 'media',
  text: 'Consider an odd cycle.',
  url: null,
  rights: 'owned',
  media: {
    filename: 'triangle.png',
    content_type: 'image/png',
    blob: { bytes: 100, sha256: 'hash' },
  },
  creator: author.id,
  editor: author.id,
  created_at: project.created_at,
};
const run: ExplorationRun = {
  id: 'run-1',
  project: project.id,
  input_digest: 'input-hash',
  seed_revision: 1,
  state: 'completed',
  reason: null,
  max_rounds: 1,
  deadline: '2026-12-08T00:15:00Z',
  rounds: [],
  evidence: null,
  created_at: project.created_at,
};

it('starts from one sentence with bounded explicit execution and no manuscript upload', async () => {
  const api = fakeApi({}, author);
  api.projects.create = vi.fn(async () => project);
  api.projects.start = vi.fn(async () => run);
  renderWithApp(<ExplorePage />, api);
  const user = userEvent.setup();
  await user.type(
    await screen.findByLabelText('What would you like to explore?'),
    'Are finite trees bipartite?',
  );
  await user.click(screen.getByRole('button', { name: 'Start exploring' }));
  await waitFor(() =>
    expect(api.projects.start).toHaveBeenCalledWith(
      project.id,
      expect.objectContaining({
        revision: 2,
        rounds: 1,
        minutes: 15,
        processing_request: PROCESSING_REQUEST_VERSION,
        request_key: expect.any(String),
      }),
    ),
  );
  expect(api.projects.create).toHaveBeenCalledWith({
    seed: 'Are finite trees bipartite?',
    request_key: expect.any(String),
  });
  expect(api.createSubmission).not.toHaveBeenCalled();
  expect(api.prepareSubmission).not.toHaveBeenCalled();
});
it('a project viewer reads media and history without execution, editing or publication controls', async () => {
  const api = fakeApi({}, author);
  api.projects.get = vi.fn(async () => ({
    ...project,
    owner: 'another-owner',
    members: { [author.id]: 'viewer' as const },
    resources: [resource],
  }));
  renderWithApp(<ProjectPage id={project.id} />, api);
  expect(await screen.findByRole('heading', { name: 'Triangle figure' })).toBeVisible();
  expect(screen.getByRole('img', { name: 'Triangle figure' })).toHaveAttribute(
    'src',
    expect.stringContaining('/resources/resource-1/2/file'),
  );
  expect(screen.queryByRole('button', { name: 'Request exploration' })).not.toBeInTheDocument();
  expect(screen.queryByText('Publish a preprint')).not.toBeInTheDocument();
  expect(screen.queryByText('Edit resource')).not.toBeInTheDocument();
  expect(api.research).not.toHaveBeenCalled();
});
it('a text-only resource revision keeps the existing media and does not publish or start AI work', async () => {
  const api = fakeApi({}, author);
  const p = { ...project, resources: [resource] };
  api.projects.get = vi.fn(async () => p);
  api.projects.resource = vi.fn(async () => ({ ...p, revision: 3 }));
  renderWithApp(<ProjectPage id={p.id} />, api);
  const user = userEvent.setup();
  await user.click(await screen.findByRole('button', { name: 'Edit resource' }));
  const notes = screen.getByLabelText('Notes, mathematics or a description of the attachment');
  await user.clear(notes);
  await user.type(notes, 'Check a tree next.');
  await user.click(screen.getByRole('button', { name: 'Save resource' }));
  await waitFor(() =>
    expect(api.projects.resource).toHaveBeenCalledWith(
      p.id,
      expect.objectContaining({ revision: 2, id: 'resource-1', text: 'Check a tree next.' }),
    ),
  );
  expect(api.projects.media).not.toHaveBeenCalled();
  expect(api.projects.start).not.toHaveBeenCalled();
  expect(api.projects.publish).not.toHaveBeenCalled();
});
it('preprint publication requires explicit rights and sends only the selected exact resources', async () => {
  const api = fakeApi({}, author);
  const privateResource = {
    ...resource,
    id: 'private',
    title: 'Private analysis',
    text: 'Keep this private',
    media: null,
  };
  const p = { ...project, resources: [resource, privateResource] };
  api.projects.get = vi.fn(async () => p);
  api.projects.publish = vi.fn(async () => ({ id: 'release-1' }) as PreprintRelease);
  renderWithApp(<ProjectPage id={p.id} />, api);
  const user = userEvent.setup();
  await user.click(await screen.findByText('Publish a preprint'));
  const publish = screen.getByRole('button', { name: 'Publish this version publicly' });
  expect(publish).toBeDisabled();
  await user.type(screen.getByLabelText('Authors (one name per line, in order)'), 'Ada Example');
  await user.type(screen.getByLabelText('Abstract'), 'An exploratory graph question.');
  await user.click(screen.getByLabelText('Triangle figure · Version 2'));
  await user.click(
    screen.getByLabelText(
      'I am authorized by the listed authors and contributors to publish this selected material under this license, including in the platform-managed public paper repository.',
    ),
  );
  await user.click(publish);
  await waitFor(() =>
    expect(api.projects.publish).toHaveBeenCalledWith(
      p.id,
      expect.objectContaining({
        resource_versions: ['resource-1@2'],
        rights_confirmed: true,
        authors: ['Ada Example'],
      }),
    ),
  );
});
it('public preprints remain distinct from editorial acceptance and never fetch private project material', async () => {
  const api = fakeApi();
  api.projects.release = vi.fn(async () => ({
    id: 'release-1',
    paper: project.id,
    version: 1,
    title: 'Graph coloring',
    authors: ['Ada Example'],
    abstract_text: 'A research question.',
    statement: project.seed,
    resources: [],
    license: 'CC-BY-4.0',
    digest: 'exact-content-hash',
    published_at: project.created_at,
    source_revision: 2,
  }));
  renderWithApp(<PreprintsPage id="release-1" />, api);
  expect(await screen.findByRole('heading', { name: 'Graph coloring' })).toBeVisible();
  expect(
    screen.getByText('Author-published; not an editorial acceptance or proof receipt.'),
  ).toBeVisible();
  expect(api.projects.get).not.toHaveBeenCalled();
  expect(api.projects.runs).not.toHaveBeenCalled();
  expect(api.getSubmission).not.toHaveBeenCalled();
  expect(screen.queryByText('Public paper repository')).not.toBeInTheDocument();
});

it('owner inspects the exact public package and must explicitly confirm permanent deposit rights', async () => {
  const api = fakeApi({}, author);
  const manuscript = { ...resource, kind: 'manuscript', title: 'Complete manuscript', media: null };
  const release: PreprintRelease = {
    id: 'release-1',
    paper: project.id,
    version: 1,
    title: 'Graph coloring',
    authors: ['First Author', 'Second Author'],
    abstract_text: 'A complete argument.',
    statement: project.seed,
    resources: [manuscript],
    license: 'CC-BY-4.0',
    digest: 'a'.repeat(64),
    published_at: project.created_at,
    source_revision: 2,
  };
  const preview = {
    package: {
      schema: 'mathesis.preprint-archive-input.v1' as const,
      kind: 'manuscript' as const,
      release: { id: release.id, paper: release.paper, version: 1, sha256: release.digest },
      manuscript: {
        url: '/api/v1/preprints/release-1/source.md',
        bytes: 250,
        sha256: 'b'.repeat(64),
        license: release.license,
      },
      media: [],
    },
    package_sha256: 'c'.repeat(64),
    selection: { manuscript_resources: [`${manuscript.id}@${manuscript.version}`] },
    title: release.title,
    authors: release.authors,
  };
  api.projects.release = vi.fn(async () => release);
  api.projects.get = vi.fn(async () => project);
  api.projects.prepareArchive = vi.fn(async () => preview);
  api.projects.confirmArchive = vi.fn(async () => ({
    ...preview.package,
    consent: {
      marker: 'preprint-permanent-archive-2026-12-09',
      time: project.created_at,
      release_sha256: release.digest,
      package_sha256: preview.package_sha256,
    },
    doi: null,
    concept_doi: null,
  }));
  const user = userEvent.setup();
  renderWithApp(<PreprintsPage id={release.id} />, api);
  await user.click(await screen.findByText('Authorize permanent archiving'));
  await user.click(screen.getByRole('checkbox', { name: /Complete manuscript/ }));
  await user.click(screen.getByRole('button', { name: 'Inspect exact archive package' }));
  expect(await screen.findByText(`Package SHA-256: ${preview.package_sha256}`)).toBeVisible();
  expect(api.projects.prepareArchive).toHaveBeenCalledWith(release.id, preview.selection);
  expect(screen.getByText(/Original contributor/)).toHaveTextContent(manuscript.creator);
  const confirm = screen.getByRole('button', { name: 'Confirm permanent public archive' });
  expect(confirm).toBeDisabled();
  expect(api.projects.confirmArchive).not.toHaveBeenCalled();
  await user.click(
    screen.getByRole('checkbox', {
      name: 'I confirm that the selected manuscript is self-contained.',
    }),
  );
  expect(confirm).toBeDisabled();
  await user.click(screen.getByRole('checkbox', { name: /I own or have permission/ }));
  await user.click(confirm);
  await waitFor(() =>
    expect(api.projects.confirmArchive).toHaveBeenCalledWith(
      release.id,
      expect.objectContaining({
        selection: preview.selection,
        marker: 'preprint-permanent-archive-2026-12-09',
        release_sha256: release.digest,
        package_sha256: preview.package_sha256,
        self_contained: true,
        rights_confirmed: true,
        license: release.license,
      }),
    ),
  );
  expect(
    await screen.findByText(
      'Archive DOI pending. Authorization does not mean that a deposit has completed.',
    ),
  ).toBeVisible();
  expect(screen.queryByText('Verified version DOI')).not.toBeInTheDocument();
});

it('saves a one sentence project privately without requesting external execution', async () => {
  const user = userEvent.setup();
  const api = fakeApi({}, author);
  api.projects.create = vi.fn(async () => project);
  renderWithApp(<ExplorePage />, api);
  await user.type(
    await screen.findByLabelText('What would you like to explore?'),
    'Does compactness suffice?',
  );
  await user.click(screen.getByRole('button', { name: 'Save privately' }));
  await waitFor(() =>
    expect(api.projects.create).toHaveBeenCalledWith({
      seed: 'Does compactness suffice?',
      request_key: expect.any(String),
    }),
  );
  expect(api.projects.start).not.toHaveBeenCalled();
  expect(api.projects.publish).not.toHaveBeenCalled();
});

it('retries a contextual contribution with its original key and body after a lost response', async () => {
  const user = userEvent.setup();
  const api = fakeApi({}, author);
  api.projects.get = vi.fn(async () => project);
  api.projects.contribute = vi
    .fn()
    .mockRejectedValueOnce(new Error('connection lost'))
    .mockResolvedValueOnce({ id: 'artifact-saved' });
  renderWithApp(<ProjectPage id={project.id} />, api);
  await user.type(await screen.findByLabelText('Add a thought'), 'Compactness is needed here.');
  await user.click(screen.getByRole('button', { name: 'Save contribution privately' }));
  await user.click(await screen.findByRole('button', { name: 'Retry saved contribution' }));
  await waitFor(() => expect(api.projects.contribute).toHaveBeenCalledTimes(2));
  const calls = vi.mocked(api.projects.contribute).mock.calls;
  expect(calls[1]).toEqual(calls[0]);
  expect(calls[0]?.[1]).toMatchObject({
    text: 'Compactness is needed here.',
    context: { kind: 'question', version: project.seed_revision },
    request_key: expect.any(String),
  });
  expect(api.projects.start).not.toHaveBeenCalled();
  expect(api.projects.publish).not.toHaveBeenCalled();
});

it('attaches a teacher comment to the exact selected artifact version', async () => {
  const user = userEvent.setup();
  const api = fakeApi({}, author);
  api.projects.get = vi.fn(async () => project);
  api.projects.workspaceHistory = vi.fn(async () => ({
    items: [
      {
        id: 'artifact-version-1',
        project: project.id,
        text: 'Earlier argument',
        context: { kind: 'question' as const, version: 1 },
        file: null,
        url: null,
        actor: author.id,
        agent_owner: null,
        created_at: project.created_at,
      },
    ],
    next_before: null,
  }));
  api.projects.contribute = vi.fn().mockResolvedValue({ id: 'new-comment' });
  renderWithApp(<ProjectPage id={project.id} />, api);
  await user.click(await screen.findByRole('button', { name: 'Comment on this version' }));
  await user.type(
    screen.getByLabelText('Add a thought'),
    'This version needs a closedness hypothesis.',
  );
  await user.click(screen.getByRole('button', { name: 'Save contribution privately' }));
  await waitFor(() =>
    expect(api.projects.contribute).toHaveBeenCalledWith(
      project.id,
      expect.objectContaining({
        context: { kind: 'artifact', id: 'artifact-version-1' },
        text: 'This version needs a closedness hypothesis.',
      }),
    ),
  );
  expect(api.projects.start).not.toHaveBeenCalled();
  expect(api.projects.publish).not.toHaveBeenCalled();
});

it('authorizes only the exact selected snapshot and retries the same workspace execution command', async () => {
  const user = userEvent.setup();
  const api = fakeApi({}, author);
  api.projects.get = vi.fn(async () => project);
  api.projects.workspaceSnapshots = vi.fn().mockResolvedValue({
    items: [{ id: 'exact-snapshot', files: [], digest: 'selected-digest' }],
    next_before: null,
  });
  api.projects.workspaceRun = vi
    .fn()
    .mockRejectedValueOnce(new Error('lost acceptance'))
    .mockResolvedValueOnce({ run, snapshot: 'exact-snapshot', status: 'queued', prerequisite: '' });
  renderWithApp(<ProjectPage id={project.id} />, api);
  const button = await screen.findByRole('button', {
    name: 'Authorize 1 workspace round (5 minutes)',
  });
  expect(api.projects.workspaceRun).not.toHaveBeenCalled();
  await user.click(button);
  await user.click(button);
  await waitFor(() => expect(api.projects.workspaceRun).toHaveBeenCalledTimes(2));
  const calls = vi.mocked(api.projects.workspaceRun).mock.calls;
  expect(calls[1]).toEqual(calls[0]);
  expect(calls[0]?.[1]).toMatchObject({
    snapshot: 'exact-snapshot',
    exploration: {
      rounds: 1,
      minutes: 5,
      revision: project.revision,
      request_key: expect.any(String),
    },
  });
  expect(api.projects.start).not.toHaveBeenCalled();
  expect(api.projects.publish).not.toHaveBeenCalled();
});

it('shows partial capture and its gap without claiming that a checkpoint was saved', async () => {
  const api = fakeApi({}, author);
  api.projects.get = vi.fn(async () => project);
  api.projects.runs = vi.fn().mockResolvedValue({
    items: [
      {
        ...run,
        workspace: {
          status: 'partial',
          checkpoint: null,
          source_snapshot: 'original-snapshot',
          gap: 'Selected output capture did not complete.',
        },
      },
    ],
    next_before: null,
  });
  renderWithApp(<ProjectPage id={project.id} />, api);
  expect(await screen.findByText('Selected output capture did not complete.')).toBeInTheDocument();
  expect(screen.getByText(/Workspace execution: partial/)).toBeInTheDocument();
  expect(screen.queryByText(/Saved checkpoint/)).not.toBeInTheDocument();
});

it('selects exact workspace file pins and keeps notes distinct from a manuscript', async () => {
  const user = userEvent.setup();
  const api = fakeApi({}, author);
  api.projects.get = vi.fn(async () => project);
  api.projects.workspaceHistory = vi.fn(async () => ({
    items: [
      {
        id: 'artifact-exact',
        project: project.id,
        text: 'A saved note',
        context: { kind: 'project' as const },
        file: {
          path: 'draft/source.md',
          version: 3,
          blob: { id: 'private-blob', bytes: 350, sha256: 'd'.repeat(64) },
          creator: 'original-author',
          rights: 'permitted' as const,
        },
        url: null,
        actor: 'actual-editor',
        agent_owner: 'teacher',
        created_at: project.created_at,
      },
    ],
    next_before: null,
  }));
  api.projects.publish = vi.fn().mockRejectedValue(new Error('Fixture stops before publication'));
  renderWithApp(<ProjectPage id={project.id} />, api);
  await user.click(await screen.findByText('Publish a preprint'));
  await user.click(await screen.findByRole('checkbox', { name: /draft\/source.md · v3/ }));
  expect(screen.getByLabelText('Publication type artifact-exact')).toHaveValue('note');
  expect(screen.getByText(/Creator: original-author · Editor: actual-editor/)).toBeVisible();
  await user.selectOptions(screen.getByLabelText('Publication type artifact-exact'), 'manuscript');
  await user.type(
    screen.getByLabelText('Authors (one name per line, in order)'),
    'Original Author',
  );
  await user.type(screen.getByLabelText('Abstract'), 'An exact source version.');
  await user.click(screen.getByRole('checkbox', { name: /I am authorized by the listed authors/ }));
  await user.click(screen.getByRole('button', { name: 'Publish this version publicly' }));
  await waitFor(() =>
    expect(api.projects.publish).toHaveBeenCalledWith(
      project.id,
      expect.objectContaining({
        workspace_artifacts: [
          {
            artifact: 'artifact-exact',
            title: 'draft/source.md',
            kind: 'manuscript',
            file_version: 3,
            file_sha256: 'd'.repeat(64),
            rights: 'permitted',
          },
        ],
      }),
    ),
  );
});

it('shows withdrawn preparation downloads and labels external proof reports without local credit', async () => {
  const api = fakeApi();
  const release: PreprintRelease = {
    id: 'release-1',
    paper: project.id,
    version: 1,
    title: project.title,
    authors: ['Original Author'],
    abstract_text: 'Exact source',
    statement: project.seed,
    resources: [],
    license: 'CC-BY-4.0',
    digest: 'a'.repeat(64),
    published_at: project.created_at,
    source_revision: 2,
  };
  api.projects.release = vi.fn(async () => release);
  api.projects.preparation = vi.fn().mockResolvedValue({
    schema: 'mathesis.preprint-preparation-state.v1',
    eligible: false,
    input: {
      source: { url: '/api/v1/preprints/release-1/preparation/source' },
      selection: { package_sha256: 'frozen-package' },
    },
  });
  api.projects.preprintProgress = vi.fn().mockResolvedValue([
    {
      observation_sha256: 'observation-1',
      last_read_state: 'unavailable_or_mismatched',
      last_checked_at: 1000,
      observation: {
        origin: { work: 'release-1', version: 1 },
        reported_status: 'proved',
        evidence_kind: 'receiver_public_report',
        kernel_receipt: null,
        mathesis_proof_admission: false,
        mathesis_credit: false,
        receiver: { repository_url: 'https://github.com/lean4human/original' },
        proofs: [
          {
            proofSha: 'proof-commit',
            proofUrl: 'https://github.com/lean4human/original/commit/proof-commit',
            verdict: 'proved',
            runUrl: null,
            pullRequestUrl: null,
            author: { githubId: '1234', login: 'OriginalSolver' },
          },
        ],
      },
    },
  ]);
  renderWithApp(<PreprintsPage id={release.id} />, api);
  expect(await screen.findByText(/Source preparation withdrawn/)).toBeVisible();
  expect(screen.getByRole('link', { name: 'Download frozen original source ZIP' })).toHaveAttribute(
    'href',
    '/api/v1/preprints/release-1/preparation/source',
  );
  expect(await screen.findByText(/Receiver public report: proved/)).toBeVisible();
  expect(
    screen.getByText(/No archived kernel receipt, Mathesis proof admission or Mathesis credit/),
  ).toBeVisible();
  expect(screen.getByText(/OriginalSolver/)).toBeVisible();
  expect(api.projects.get).not.toHaveBeenCalled();
});
