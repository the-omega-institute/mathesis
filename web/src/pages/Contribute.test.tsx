import { act, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { App } from '../App';
import { ApiError } from '../api/client';
import { donor, grant } from '../test/fixtures';
import { fakeApi, renderWithApp } from '../test/render';
import { ContributePage, GrantView } from './Contribute';

describe('ContributePage', () => {
  it('gives a public GitHub proof route alongside manuscript review', async () => {
    window.history.replaceState(null, '', '/contribute');
    renderWithApp(<App />, fakeApi());
    expect(screen.getByText(/A GitHub account is sufficient for this proof route/)).toBeVisible();
    expect(screen.getByText(/Use your editor or your own AI/)).toBeVisible();
    expect(screen.getByText(/edit only its proof and allowed helpers/)).toBeVisible();
    expect(screen.getByText(/read the trusted check for that revision/)).toBeVisible();
    expect(
      screen.getByText(/Paper targets need no shared-request registration or claim/),
    ).toBeVisible();
    expect(
      screen.getByText(/Original proof evidence and authorship support eligible Mathesis credit/),
    ).toBeVisible();
    expect(
      screen.getByText(
        /Existing shared requests retain their coordination and library-admission rules/,
      ),
    ).toBeVisible();
    expect(screen.queryByText(/claim the canonical task/)).not.toBeInTheDocument();
    expect(screen.getByText('Pick an open problem or a ready proof target.')).toBeVisible();
    expect(
      screen.getByText(/follow the target’s proof instructions in its repository/),
    ).toBeVisible();
    for (const link of screen.getAllByRole('link', { name: 'Find a request to contribute to' })) {
      expect(link).toHaveAttribute('href', '/formalizations?view=list');
    }
    expect(screen.getByRole('link', { name: 'Submit a paper or note' })).toHaveAttribute(
      'href',
      '/submit',
    );
    expect(screen.getByRole('link', { name: 'Propose a conjecture' })).toHaveAttribute(
      'href',
      '/submit?type=conjecture',
    );
    await userEvent.click(screen.getByRole('button', { name: '中文' }));
    expect(screen.getByText(/使用自己的编辑器或 AI/)).toBeVisible();
    expect(screen.getByText(/仅修改该目标的证明和允许的辅助文件/)).toBeVisible();
    expect(screen.getByText(/查看本次提交的可信核验结果/)).toBeVisible();
    expect(screen.getByText(/论文目标无需登记或认领共享请求/)).toBeVisible();
    expect(screen.getByText(/已有共享请求保留原协作和共享库收录规则/)).toBeVisible();
    expect(screen.getByText(/按目标的证明指引在其仓库中参与/)).toBeVisible();
  });
  it('shows the MCP setup for this origin and the four task kinds', async () => {
    renderWithApp(<ContributePage />, fakeApi());
    const tools = screen
      .getByText('Tools for developers and automated contributors')
      .closest('details')!;
    expect(tools).not.toHaveAttribute('open');
    await userEvent.click(screen.getByText('Tools for developers and automated contributors'));
    const mcp = screen.getByLabelText('MCP setup command');
    expect(mcp).toHaveTextContent(
      'claude mcp add mathesis -e MATHESIS_NYXID_SERVICE=mathesis -- mathesis-contribute mcp',
    );
    const cli = screen.getByLabelText('Command-line usage');
    for (const cmd of [
      'prepare-paper manuscript.zip',
      'submission <submission-id>',
      'submit-prepared <submission-id> confirmation.json',
      'paper-research <record> [version]',
      'formalization-requests',
      'tasks',
      'show <task>',
      'lease <task>',
      'submit <task> <result.json>',
    ]) {
      expect(cli).toHaveTextContent(`mathesis-contribute ${cmd}`);
    }
    expect(screen.getByText('Escape judgement')).toBeInTheDocument();
    expect(screen.getByText('Conjecture probe')).toBeInTheDocument();
    expect(
      screen.getByText(
        /Accepted contributions remain linked to the problem, proof and contributor/,
      ),
    ).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/trureturing/i);
    expect(screen.getByRole('heading', { name: 'Researcher access' })).toBeVisible();
    expect(screen.queryByRole('heading', { name: 'Support model access' })).toBeNull();
  });

  it('meters the current grant and pauses it', async () => {
    const updateDonation = vi.fn(async () => ({ ...grant, status: 'paused' as const }));
    // Keep this test about the current-month meter even when the calendar moves on.
    const currentPeriod = new Date().toISOString().slice(0, 7);
    const api = fakeApi(
      { getDonation: vi.fn(async () => ({ ...grant, period: currentPeriod })), updateDonation },
      donor,
    );
    renderWithApp(<ContributePage />, api);

    const meter = await screen.findByLabelText('Used this month');
    expect(meter.tagName).toBe('METER');
    expect(meter).toHaveAttribute('max', '200000');
    expect(meter).toHaveAttribute('aria-valuetext', '50,000 of 200,000 tokens');
    expect(screen.getByText('claude-opus-5-5')).toBeInTheDocument();
    expect(screen.getByText('Active')).toBeInTheDocument();

    await userEvent.click(screen.getByRole('button', { name: 'Pause' }));
    expect(updateDonation).toHaveBeenCalledWith({ status: 'paused' });
    expect(await screen.findByRole('button', { name: 'Resume' })).toBeInTheDocument();
    expect(screen.getByText('Paused')).toBeInTheDocument();
  });

  it('offers the donate form when there is no grant', async () => {
    const api = fakeApi({ getDonation: vi.fn(async () => null) }, donor);
    renderWithApp(<ContributePage />, api);
    expect(await screen.findByRole('form', { name: 'Donate quota' })).toBeInTheDocument();
    expect(screen.getByLabelText('Monthly cap (tokens)')).toHaveValue('200000');
  });

  it('hides quota support when the deployment disables it', async () => {
    const getDonation = vi.fn();
    renderWithApp(
      <ContributePage />,
      fakeApi(
        {
          session: vi.fn(async () => ({
            authenticated: true,
            person: donor,
            donations_enabled: false,
          })),
          getDonation,
        },
        donor,
      ),
    );
    expect(await screen.findByRole('heading', { name: 'Researcher access' })).toBeVisible();
    expect(screen.queryByRole('heading', { name: 'Support model access' })).toBeNull();
    expect(getDonation).not.toHaveBeenCalled();
  });

  it('says when donations are not enabled', async () => {
    const api = fakeApi(
      {
        getDonation: vi.fn(async () => {
          throw new ApiError({ status: 403, code: 'forbidden', detail: 'disabled' });
        }),
      },
      donor,
    );
    renderWithApp(<ContributePage />, api);
    expect(
      await screen.findByText('Donations are not enabled on this deployment.'),
    ).toBeInTheDocument();
  });
});

describe('GrantView', () => {
  it('shows zero used when the counter is from an earlier month', async () => {
    renderWithApp(
      <GrantView
        grant={{ ...grant, period: '2026-09', used: 190_000 }}
        onChange={() => undefined}
        now={new Date('2026-10-08T00:00:00Z')}
      />,
      fakeApi(),
    );
    expect(screen.getByLabelText('Used this month')).toHaveAttribute(
      'aria-valuetext',
      '0 of 200,000 tokens',
    );
    expect(screen.getByText(/last metered use was in 2026-09/)).toBeInTheDocument();
    // Let the session and policy providers settle inside the test.
    expect(await screen.findByRole('button', { name: 'Pause' })).toBeInTheDocument();
    await act(async () => undefined);
  });
});
