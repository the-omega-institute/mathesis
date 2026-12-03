import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { ResearchView } from '../api/types';
import { ApiError } from '../api/client';
import { author, contributor } from '../test/fixtures';
import { fakeApi, renderWithApp } from '../test/render';
import { ResearchWorkspace } from './Research';

function workspace(): ResearchView {
  return {
    statements: [],
    statements_confirmed: false,
    submission: 'sub-1',
    title: 'A conjecture',
    revision: 5,
    version: 2,
    claims_revision: 3,
    source_sha256: 'a'.repeat(64),
    can_manage: true,
    can_contribute: true,
    can_edit_all: true,
    workspace: { settings: { repository: null, members: [] }, resources: [] },
    review: {
      version: 2,
      claims_revision: 3,
      source_sha256: 'a'.repeat(64),
      status: { state: 'draft' },
      review: { id: 'sub-1', rounds: [], letters: [], revision: 0 },
    },
  };
}

describe('research workspace', () => {
  it('keeps a viewer out of private review and edit controls', async () => {
    const view = workspace();
    delete view.review;
    view.can_manage = false;
    view.can_contribute = false;
    view.can_edit_all = false;
    renderWithApp(<ResearchWorkspace view={view} onChange={vi.fn()} />, fakeApi({}, contributor));
    expect(await screen.findByRole('heading', { name: 'A conjecture' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Export shared research' })).toHaveAttribute(
      'href',
      '/api/v1/submissions/sub-1/research/shared.zip',
    );
    expect(screen.queryByRole('link', { name: 'Export private dossier' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Add resource' })).toBeNull();
    expect(screen.queryByRole('form', { name: 'Workspace access' })).toBeNull();
    expect(screen.queryByRole('heading', { name: 'Research progress' })).toBeNull();
  });

  it('saves team notes with stable identity and source revision fencing', async () => {
    const view = workspace();
    const saveResearchResource = vi.fn(async () => view);
    const changed = vi.fn();
    renderWithApp(
      <ResearchWorkspace view={view} onChange={changed} />,
      fakeApi({ saveResearchResource }, author),
    );
    const user = userEvent.setup();
    await user.click(await screen.findByRole('button', { name: 'Add resource' }));
    await user.type(screen.getByLabelText('Resource title'), 'Mathlib starting points');
    await user.type(screen.getByLabelText('Notes'), 'Check the definitions of $n$.');
    await user.type(
      screen.getByLabelText('Resource URL (optional)'),
      'https://leanprover-community.github.io/mathlib4_docs/',
    );
    await user.click(screen.getByRole('button', { name: 'Save resource' }));
    expect(saveResearchResource).toHaveBeenCalledWith(
      'sub-1',
      expect.objectContaining({
        kind: 'note',
        title: 'Mathlib starting points',
        expected_revision: 0,
        body: 'Check the definitions of $n$.',
      }),
    );
    expect(changed).toHaveBeenCalledWith(view);
  });

  it('sends explicit member roles and preserves edits on a concurrent settings conflict', async () => {
    const view = workspace();
    const setResearchSettings = vi.fn(async () => {
      throw new ApiError({
        status: 409,
        code: 'conflict',
        detail: 'Workspace changed; reload before saving',
      });
    });
    renderWithApp(
      <ResearchWorkspace view={view} onChange={vi.fn()} />,
      fakeApi({ setResearchSettings }, author),
    );
    const user = userEvent.setup();
    await user.click(await screen.findByRole('button', { name: 'Add member' }));
    await user.type(screen.getByLabelText('Member 1 account ID'), contributor.id);
    await user.selectOptions(screen.getByLabelText('Member 1 role'), 'contributor');
    await user.click(screen.getByRole('button', { name: 'Save access settings' }));
    expect(setResearchSettings).toHaveBeenCalledWith('sub-1', 5, {
      repository: null,
      members: [{ person: contributor.id, role: 'contributor' }],
    });
    expect(await screen.findByRole('alert')).toHaveTextContent('Workspace changed');
    expect(screen.getByLabelText('Member 1 account ID')).toHaveValue(contributor.id);
  });

  it('lets a contributor edit only resources they created and shows the original attribution', async () => {
    const view = workspace();
    delete view.review;
    view.can_manage = false;
    view.can_edit_all = false;
    view.workspace.resources = [author, contributor].map((p, i) => ({
      id: `note-${i}`,
      kind: 'note',
      title: `Note ${i}`,
      body: 'Notes',
      url: null,
      revision: 1,
      creator: p.id,
      updated_by: p.id,
      version: 1,
      claims_revision: 1,
      at: '2026-11-01T00:00:00Z',
    }));
    renderWithApp(<ResearchWorkspace view={view} onChange={vi.fn()} />, fakeApi({}, contributor));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Edit Note 1' })).toBeInTheDocument(),
    );
    expect(screen.queryByRole('button', { name: 'Edit Note 0' })).toBeNull();
    expect(screen.getAllByText(/earlier source/)).toHaveLength(2);
  });
});
