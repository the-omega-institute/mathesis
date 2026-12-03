import { screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import type { Submission } from '../../api/types';
import { author, draft } from '../../test/fixtures';
import { fakeApi, renderWithApp } from '../../test/render';
import { ConjectureRevision } from './ConjectureRevision';

it('edits a conjecture as a new source version with fresh consent and a change note', async () => {
  const initial = {
    title: 'A question',
    statement: 'For every $n$, $n=n$.',
    background: 'A diagram.',
    origin: 'An experiment',
  };
  const submission: Submission = {
    ...draft,
    kind: 'conjecture',
    versions: [{ ...draft.versions[0]!, typed_conjecture: initial }],
  };
  const uploadConjectureVersion = vi.fn(async () => submission);
  const changed = vi.fn();
  renderWithApp(
    <ConjectureRevision submission={submission} onChange={changed} />,
    fakeApi({ uploadConjectureVersion }, author),
  );
  const user = userEvent.setup();
  expect(screen.getByLabelText('Statement')).toHaveValue(initial.statement);
  await user.clear(screen.getByLabelText('Statement'));
  await user.type(screen.getByLabelText('Statement'), 'For every $n$, $n+0=n$.');
  await user.type(screen.getByLabelText('What changed'), 'Clarify the operation.');
  expect(screen.getByRole('checkbox', { name: /I agree that the source/ })).not.toBeChecked();
  await user.click(screen.getByRole('checkbox', { name: /I agree that the source/ }));
  await user.click(screen.getByRole('button', { name: 'Save conjecture version' }));
  expect(uploadConjectureVersion).toHaveBeenCalledWith(
    submission.id,
    { ...initial, statement: 'For every $n$, $n+0=n$.' },
    undefined,
    'Clarify the operation.',
    'ai-review-2026-10-11',
  );
  expect(changed).toHaveBeenCalledWith(submission);
});
