# Research workspaces

> Delivery status (2026-12-08): this document describes the historical branch, not the latest `develop`. See [scope and integration status](RESEARCH_WORKSPACE_DELIVERY_STATUS.md).

Product direction update (2026-12-03): Mathesis manages a public GitHub repository
for each published paper. The intended services are seed-based ongoing exploration
and independent preprint publication; see the [implementation design](RESEARCH_SERVICE_PLAN.md)
and the [historical candidate](EXPLORATION_AND_PREPRINT.md). The design incorporates the
prior sshx thinking conclusions; its proposed product defaults are not user approvals.
This document describes the `e199fb1` implementation: a submission-bound private
workspace, repository URL and archive exports. It is an incremental foundation,
not the completed exploration/preprint or automatic repository integration.
Private research remains on the platform; only explicitly authorized publication
snapshots belong in the platform's public repositories. No directory, Git branch
or `.gitignore` can make content private within a public repository.

Open **Research workspace** on a manuscript page, or visit
`/submissions/{id}/research`. Literature, mathematical notes, experiments, media
links and formalization resources live with the submission in MongoDB and survive
source revisions. Every resource revision preserves its creator, editor, source
version, statement revision and server time. Editing resources does not revise
mathematical claims, start a review or produce a proof receipt.

## Identity and permissions

NyxID sign-in through GitHub establishes identity; it does not supply a GitHub
installation token or grant repository write access. Saving a repository URL
links it without provisioning repositories, changing GitHub access or syncing files.

The submitting author invites existing Mathesis accounts using the member ID
shown on **My work**, then shares the workspace URL. Removing a grant prevents
subsequent access. Workspace membership does not add a manuscript co-author.
Invitations share the current mathematical statements, labelled as draft until
author confirmation. Full manuscript files, evidence and private reviews retain
their author/staff access rules.

| Account | Shared resources | Edit resources | Private manuscript/review | Manage grants |
|---|---|---|---|---|
| Submitter | Read history | Create and revise any | Yes | Yes |
| Linked co-author | Read history | Create and revise any | Yes | No |
| Viewer | Read history | No | No | No |
| Contributor | Read history | Create; revise own | No | No |
| Workspace editor | Read history | Create; revise any, retaining creator | No | No |
| Review staff | Read history | Requires explicit contribution grant | Author-safe export; existing staff APIs retain their rules | No |
| Other / anonymous | No | No | Existing public publication projection only | No |

Public acceptance does not publish a workspace. Volunteer opt-in, publication
visibility, workspace grants and GitHub access are separate controls. Only the
submitting author revises and confirms manuscript source, as before. Every invited
member can read all shared resource history; keep author-only material outside it.

For these legacy manual exports, a full dossier needs a private destination;
an optional private repository is not the platform's paper-repository workflow.
The planned service keeps private research on Mathesis and sends authorized versions
to its managed public repository. Give public write access to maintainers and
configure branch protection; ordinary author edits need no second approver.
[GitHub PR controls](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/disabling-pull-requests)
can disable pull requests entirely or restrict them to collaborators. In an
organization, that setting means Write/Maintain/Admin, not Mathesis workspace
membership. Issues/discussions have separate settings. Integration must read back
actual organization/API support and configuration. Public files can still be read
and forked when contributions are closed; access controls cannot restore secrecy.

Automatic sync is a separate GitHub App integration requiring explicit repository
selection, installation-scoped contents/PR permissions, protected-branch handling,
signed webhooks and durable delivery keys. Never infer ownership from an OIDC
display name or export private reviews to a public repository. These provider
operations are not implemented by the repository link.

## Conjecture composition and automation

Choose **Conjecture** in Submit. Typed entry is the default, with TeX preview,
background, origin and attachments. Describe what each image, audio/video, dataset
or source contributes. Local previews use object URLs; saved previews require
authenticated evidence access and matching passive-media magic bytes. HTML/SVG
and other files remain downloads. Binary media is inventoried, not automatically
watched, transcribed, OCRed or independently verified. Include essential mathematics
in the statement/background or accompanying text.

The server generates canonical `conjecture.tex` and stores typed fields on the
version. Optional supplement ZIPs contain only `evidence/`,
`mathesis-evidence.json` and an optional empty `conjecture.tex` placeholder;
supplements cannot replace the generated main source. Existing limits apply:
30 MB compressed, 64 MB expanded, 2,000 files and 100 evidence descriptors.

**Edit conjecture** creates a revision with a change note and fresh AI consent.
Text-only typed edits retain previous supplements. Selecting new attachments
replaces that version's attachment set; old versions retain their bytes. Arbitrary
LaTeX revisions supply their own evidence set. Each revision returns to draft and
voids current Lean confirmation.

The existing durable pipeline remains: upload/compile → author confirms claims →
literature referee → source audit → publication policy and private feedback →
accepted conjecture target and faithfulness check → author confirms exact digest →
independent proof/disproof verification. The workspace displays actual progress,
reported literature and next steps. Existing Oracle/CMA/Lean configuration is
required; a workspace does not provision compute. Jobs retain their existing
version fences, leases, restart behavior and payer attribution.

Automatic reviews remain author/staff-only. **Prepare for team library** opens a
draft of a selected literature item or suggestion; saving it explicitly shares
that text. Historical rounds retain source labels. Citations remain reported
opened sources, not independently authenticated bibliographic claims.

## Repository archives

**Export shared research** includes `README.md`, `.gitignore`,
`research/workspace.json` and `research/resources/{id}/v{revision}.md`. It excludes
member grants, manuscript archives and reviews. Shared notes may themselves be
unpublished: select the repository audience deliberately.

**Export private dossier** adds every source archive under `private/source/vN/`,
author-safe reviews in `private/review.json` and `private/review.md`, and available
targets under `private/formalization/`. Staff-only advice and proof-probe files
are excluded even for staff callers. Review data never appears in
`research/workspace.json`. `.gitignore` excludes `private/`; the ZIP itself needs
a private destination. Exports are bounded to 64 MB expanded; download large
source histories individually when needed.

## API and agents

All routes require authentication. Uninvited callers receive 404.

| Route | Operation |
|---|---|
| `GET /api/v1/submissions/{id}/research` | Role-filtered workspace; author-safe review for authors/staff |
| `PUT /api/v1/submissions/{id}/research` | Submitter saves `{expected_revision, settings: {repository, members}}` |
| `POST /api/v1/submissions/{id}/research/resources` | Save `{id, kind, title, body, url, expected_revision}` |
| `GET /api/v1/submissions/{id}/research/shared.zip` | Shared resources |
| `GET /api/v1/submissions/{id}/research/private.zip` | Author/staff private dossier |
| `POST /api/v1/submissions/{id}/versions/typed` | Multipart JSON `metadata`, `note`, `processing_consent`, optional supplement `source` |
| `GET /api/v1/submissions/{id}/evidence?version=N&path=...&preview=true` | Private passive-media preview |

Settings use the submission revision; stale saves require reload. Resources use
their latest revision (0 to create) and stable IDs for idempotent exact retries.
Limits: 50 members, 500 total resource revisions, 20,000 characters per body and
2 MB of resource-history text. Older revisions remain readable.

CLI and MCP expose `research`, `research-resource` and `research-settings`:

```sh
mathesis-contribute research SUBMISSION_ID
mathesis-contribute research-resource SUBMISSION_ID resource.json
mathesis-contribute research-settings SUBMISSION_ID settings.json
```

Resource/settings files are the complete POST/PUT bodies. Agents use the same
Layer 2 rules under their owner's explicit grants. These requests carry no GitHub
credential.
