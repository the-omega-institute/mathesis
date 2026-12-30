# Mathesis web

The browser front end for wishpool: React 19, Vite 7, TypeScript (strict). It
talks only to the public HTTP API described in [`../docs/API.md`](../docs/API.md).

`showcase/` is a separate static project site for GitHub Pages, with no API or
authentication dependency. Use `npm run dev:showcase`, `build:showcase` and
`preview:showcase`. See [Pages setup](../docs/GITHUB_PAGES.md) for publishing and
optional custom-domain configuration. The main application's routing and build
remain separate.

## Scripts

| Command                | What it does                               |
| ---------------------- | ------------------------------------------ |
| `npm ci`               | Install the locked dependencies            |
| `npm run dev`          | Vite dev server on http://localhost:5173   |
| `npm run build`        | Production bundle in `dist/`               |
| `npm run typecheck`    | `tsc --noEmit`                             |
| `npm run lint`         | ESLint, zero warnings allowed              |
| `npm run format:check` | Prettier check (`npm run format` rewrites) |
| `npm run test`         | Vitest + Testing Library (jsdom)           |

## Public page analytics

GA4 接入代码已准备，当前默认关闭，不加载 Google 代码或发送统计请求。启用后的预期范围是允许的公开路由，GPC 或 DNT 开启时跳过。投稿、工作区和私密链接不计入浏览量。仅修改筛选条件不重复计数。

The GA4 integration is prepared but disabled by default: it loads no Google code and sends no analytics requests. When enabled, it is scoped to allowlisted routes on the production origin. GPC and DNT opt out. Submissions, workspaces, private links and filter-only changes do not generate page views.

当前实现始终拒绝统计存储和广告授权。请求发送成功、未产生 GA Cookie，不代表 GA4 报表可用；Google 的行为建模需要足够的授权流量。启用前必须确认统计与同意方案，并以实际报表验收页面浏览及来源。参见 [Google 行为建模条件](https://support.google.com/analytics/answer/11161109?hl=en)。

This implementation always denies analytics storage and advertising consent. Successful cookieless requests do not establish usable GA4 reports; Google's behavioral modeling requires sufficient consented traffic. Before enabling, confirm the measurement and consent approach and verify actual page-view and referrer reports. See [Google's modeling eligibility criteria](https://support.google.com/analytics/answer/11161109?hl=en).

保持数据流的增强型衡量关闭。`src/analytics.config.ts` 中的 `enabled` 控制是否加载统计；修改后需重新构建发布。

Keep enhanced measurement off for this stream. `enabled` in `src/analytics.config.ts` controls whether analytics loads; changes require rebuilding and deployment.

## Dev proxy

`npm run dev` forwards `/api` and `/auth` to the API binary at
`http://127.0.0.1:8080`, so the `wp_session` cookie stays same-origin. Start
the API first; sign-in goes through `/auth/login?return_to=…`.

## Pages

| Path                    | Who                | What                                                             |
| ----------------------- | ------------------ | ---------------------------------------------------------------- |
| `/`                     | anyone             | What the venue does; recently accepted papers                    |
| `/papers`               | anyone             | Accepted papers                                                  |
| `/papers/{record}`      | anyone             | Public page: statements, PDF, Lean badges, analysis if public    |
| `/policy`               | anyone             | Stages S0–S3 and the threshold                                   |
| `/submit`               | signed in          | Upload LaTeX source with the AI disclosure                       |
| `/submissions`          | signed in          | My papers                                                        |
| `/submissions/{id}`     | authors, staff     | Workspace: confirm statements, stages, decision, analysis, tools |
| `/queue`                | editors, reviewers | Review queue                                                     |
| `/people`               | admins             | Roles                                                            |
| `/contribute`           | anyone             | Donating tokens, CLI/MCP setup, credit rules                     |
| `/tasks`, `/tasks/{id}` | signed in          | Contributor tasks; lease, submit                                 |
| `/contributors`         | anyone             | Credit per contributor                                           |

## Layout

- `src/api` — wire types (`types.ts`, copied from `docs/API.md`), the typed
  `fetch` client with `ApiError` problem parsing and multipart uploads, and
  data hooks.
- `src/lib` — pure logic with unit tests: LaTeX statements to Markdown with
  KaTeX math (`latex.ts`), upload checks and metadata (`upload.ts`), the
  statement confirmation body (`confirm.ts`), editor report, judgement,
  verification and conjecture bodies (`editorForms.ts`), contribution bodies
  per task kind (`tasks.ts`), current vs superseded reports (`reports.ts`),
  labels, links, the donation meter, exact escape-rate fractions.
- `src/components`, `src/pages` — UI; `src/components/workspace` holds the
  author and editor panels of the paper workspace. `src/styles` — tokens and
  one stylesheet (light and dark via `prefers-color-scheme`).
- `src/routing` — a small History-API router. Production serving must fall
  back to `index.html` for unknown paths (nginx: `try_files $uri $uri/ /index.html;`).
