import { screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import { RequestDiscussion } from './RequestDiscussion';
import { fakeApi, renderWithApp } from '../test/render';
import { contributor } from '../test/fixtures';
import { setLocale } from '../i18n/locale';
import type { RequestDiscussionComment, SharedFormalizationRequest } from '../api/types';
const row = {
  number: 563,
  comments: [
    {
      id: 1,
      body: '/claim',
      author: { login: 'old-user', url: 'https://github.com/old-user', agent: false },
      created_at: '2026-11-29T00:00:00Z',
    },
    {
      id: 2,
      body: '/unclaim',
      author: { login: 'old-user', url: 'https://github.com/old-user', agent: false },
      created_at: '2026-11-29T00:00:00Z',
    },
    {
      id: 3,
      body: '/claim\nThe **composite case** also follows.',
      author: { login: 'mathematician', url: 'https://github.com/mathematician', agent: false },
      created_at: '2026-11-29T00:00:00Z',
    },
  ],
} as SharedFormalizationRequest;
it('invites visitors and keeps mixed GitHub mathematics', async () => {
  const api = fakeApi();
  renderWithApp(<RequestDiscussion row={row} />, api);
  expect(await screen.findByText('Discussion (1)')).toBeVisible();
  expect(screen.getByText('composite case')).toBeVisible();
  expect(screen.queryByText('/unclaim')).not.toBeInTheDocument();
  expect(screen.getByRole('link', { name: 'mathematician' })).toHaveAttribute(
    'href',
    'https://github.com/mathematician',
  );
  expect(screen.getByRole('button', { name: 'Sign in to join the discussion' })).toBeVisible();
  expect(api.requestDiscussion).toHaveBeenCalledTimes(1);
});
it('posts safely with a true local profile, retries the same nonce, and survives remount', async () => {
  const saved: RequestDiscussionComment[] = [];
  let loseResponse = true;
  const post = vi.fn(async (request: number, input: { nonce: string; body: string }) => {
    if (!saved.length)
      saved.push({
        id: '019aaaac-0123-7123-8123-0123456789ab',
        request,
        author: { person: contributor.id, display_name: contributor.display_name },
        body: input.body,
        created_at: '2026-11-29T00:00:00Z',
      });
    if (loseResponse) {
      loseResponse = false;
      throw new Error('Connection interrupted. Please retry.');
    }
    return saved[0]!;
  });
  const api = fakeApi(
    {
      requestDiscussion: vi.fn(async () => ({ items: [...saved], next_before: null })),
      postRequestDiscussion: post,
    },
    contributor,
  );
  const view = renderWithApp(<RequestDiscussion row={{ ...row, comments: [] }} />, api);
  const user = userEvent.setup();
  await screen.findByText('No mathematical comments yet. Start the discussion.');
  const textarea = screen.getByRole('textbox', { name: 'Your mathematical comment' });
  await user.type(
    textarea,
    'For $m=25$, check the **boundary**. <script>alert(1)</script> [unsafe](javascript:alert)',
  );
  expect(api.requestDiscussion).toHaveBeenCalledTimes(1);
  await user.click(screen.getByRole('button', { name: 'Post comment' }));
  expect(await screen.findByRole('alert')).toHaveTextContent('Connection interrupted');
  expect(textarea).not.toHaveValue('');
  await user.click(screen.getByRole('button', { name: 'Post comment' }));
  expect(await screen.findByText('Comment posted.')).toBeVisible();
  expect(post.mock.calls[0]).toEqual(post.mock.calls[1]);
  expect(Object.keys(post.mock.calls[0]![1]).sort()).toEqual(['body', 'nonce']);
  expect(screen.getByRole('link', { name: contributor.display_name })).toHaveAttribute(
    'href',
    '/entrants/nyx%7Ccontrib-1',
  );
  expect(document.querySelector('script')).toBeNull();
  expect(document.querySelector('a[href^="javascript:"]')).toBeNull();
  expect(screen.getByText('boundary')).toBeVisible();
  expect(document.querySelector('.katex')).not.toBeNull();
  expect(textarea).toHaveValue('');
  view.unmount();
  renderWithApp(<RequestDiscussion row={{ ...row, comments: [] }} />, api);
  expect(await screen.findByText('boundary')).toBeVisible();
  expect(saved).toHaveLength(1);
});
it('rejects operation-only text before posting and uses Chinese', async () => {
  setLocale('zh');
  const api = fakeApi({}, contributor);
  renderWithApp(<RequestDiscussion row={{ ...row, comments: [] }} />, api);
  const user = userEvent.setup();
  const input = await screen.findByRole('textbox', { name: '你的数学评论' });
  await user.type(input, '/claim');
  await user.click(screen.getByRole('button', { name: '发表评论' }));
  expect(await screen.findByRole('alert')).toHaveTextContent('请撰写');
  expect(api.postRequestDiscussion).not.toHaveBeenCalled();
});
