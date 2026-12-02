import { screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it } from 'vitest';
import { createApiClient } from '../api/client';
import type { SharedFormalizationRequest } from '../api/types';
import { renderWithApp } from '../test/render';
import { RequestDiscussion } from './RequestDiscussion';

// Explicit opt-in, disposable loopback API/Mongo only. Never post public tests.
const origin = process.env.MATHESIS_DISCUSSION_TEST_ORIGIN;
it.skipIf(!origin)(
  'posts from the real UI client through cookie auth to Mongo and survives imported replacement',
  async () => {
    const base = new URL(origin!);
    expect(base.protocol).toBe('http:');
    expect(['127.0.0.1', 'localhost', '[::1]']).toContain(base.hostname);
    const before = await fetch(new URL('/auth/session', base));
    expect((await before.json()).dev_sign_in).toBe(true);
    const name = `DiscussionIntegration-${crypto.randomUUID()}`;
    const login = await fetch(new URL(`/auth/login?as=${name}&return_to=/`, base), {
      redirect: 'manual',
    });
    expect(login.status).toBe(303);
    const cookie = login.headers.get('set-cookie')!.split(';')[0]!;
    const now = new Date().toISOString();
    const row: SharedFormalizationRequest = {
      number: 563,
      title: 'Local integration fixture: coprime coefficients',
      body: 'For coprime positive exponents, check every coefficient through degree N.',
      url: 'https://github.com/the-omega-institute/trureturing-requests/issues/563',
      state: 'open',
      updated_at: now,
      requested_by: 'fixture-source',
      claimants: [],
      completions: [],
      paper_repository: null,
      lean_source: null,
      comments: ['/claim', '/unclaim'].map((body, i) => ({
        id: i + 1,
        body,
        author: { login: 'fixture-user', url: 'https://github.com/fixture-user', agent: false },
        created_at: now,
        updated_at: now,
      })),
    };
    const replace = async (value: SharedFormalizationRequest) => {
      const existing = await (await fetch(new URL('/api/v1/formalization-requests', base))).json();
      const response = await fetch(new URL('/api/v1/staff/formalization-requests/snapshot', base), {
        method: 'PUT',
        headers: {
          Authorization: 'Bearer dev:FixtureMaintainer',
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({
          revision: existing.revision + 1,
          observed_at: new Date().toISOString(),
          requests: [value],
        }),
      });
      expect(response.status).toBe(200);
    };
    await replace(row);
    let loseResponse = true;
    const client = createApiClient(async (input, init) => {
      const response = await fetch(new URL(String(input), base), {
        ...init,
        headers: { ...init?.headers, Cookie: cookie, Origin: 'http://127.0.0.1:5173' },
      });
      if (init?.method === 'POST' && String(input).endsWith('/discussion') && loseResponse) {
        loseResponse = false;
        expect(response.status).toBe(200);
        await response.text();
        throw new TypeError('simulated lost response after real durable write');
      }
      return response;
    });
    const view = renderWithApp(<RequestDiscussion row={row} />, client);
    const user = userEvent.setup();
    const input = await screen.findByRole('textbox', { name: 'Your mathematical comment' });
    await screen.findByText('No mathematical comments yet. Start the discussion.');
    expect(screen.getByText('Discussion (0)')).toBeVisible();
    await user.type(input, 'For $m=25$ and $N=4$, the **endpoint** $j=N$ is included.');
    await user.click(screen.getByRole('button', { name: 'Post comment' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('request could not be confirmed');
    await user.click(screen.getByRole('button', { name: 'Post comment' }));
    expect(await screen.findByText('Comment posted.')).toBeVisible();
    expect(screen.getByRole('link', { name })).toHaveAttribute('href', `/entrants/dev%3A${name}`);
    const saved = await client.requestDiscussion(563);
    expect(saved.items).toHaveLength(1);
    expect(saved.items[0]!.author).toEqual({ person: `dev:${name}`, display_name: name });
    await replace({ ...row, comments: [] });
    view.unmount();
    renderWithApp(<RequestDiscussion row={{ ...row, comments: [] }} />, client);
    expect(await screen.findByText('endpoint')).toBeVisible();
    expect(await client.requestDiscussion(563)).toEqual(saved);
  },
  30000,
);
