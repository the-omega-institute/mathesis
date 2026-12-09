# §38. Independent exploration and preprints

Part of the repository contract in [CLAUDE.md](../../CLAUDE.md); equally binding.

- `/projects` creates a private, standalone research question from one sentence.
  It neither allocates a Submission nor invokes TeX intake, review, publication,
  public target admission or proof credit. Question revisions retain their text,
  editor and server time. Existing submission research obligations keep their
  `/submissions/{id}/research` contract and meaning.
- A project owner manages viewer/contributor/editor access. All members read the
  shared resource history and exploration results. Contributors revise their own
  resources; editors revise shared resources and the question. Membership grants
  no manuscript/referee access, execution authority or publication authority.
  Only the owner authorizes external research, stops/resumes it or publishes.
- A resource revision retains its original contributor and current editor.
  Text-only edits retain media. GridFS holds bytes; byte-derived passive types
  may be previewed, while active/unknown formats remain downloads with nosniff.
  Media understanding is inventory-only. Limits are 30 MiB per file, 500 resource
  revisions, 100 members and 2 MiB for the project aggregate. Public releases
  select at most 100 resources and 64 MiB of media. Sharing a project is not
  permission to copy an external work into a public repository.
- Request exploration explicitly authorizes the configured processing for an
  exact project snapshot, with 1–5 model rounds and a 1–60 minute deadline.
  The current processing marker, owner, input digest, authorization generation,
  stable request key and server time are durable. The existing rolling daily
  attempt limit applies to new exploration requests; an exact retry grants no
  new rounds or time. Execution is operator-funded and never silently selects an
  author's connected CMA account. Round/time limits are not metered currency or
  token receipts.
- Reuse the durable leased queue and CMA carrier. Exploration jobs explicitly
  name an independent run with `exploration:<run-id>` in the legacy queue subject
  carrier, dispatch before manuscript loading, preserve uncertain remote handles,
  and never create a fabricated Submission. A lease fences every provider-state
  write. The provider workspace/profile is pinned before creation. Saved round
  receipts and provider history survive continuation; HTTP views omit provider
  state and credentials. A new question version never relabels an old result.
- The worker actually queries Crossref metadata and the admitted formalization
  source index before model work, saving the query, access time, response digest,
  exact pin and bounded result. Crossref metadata is not opened full text or an
  authenticated relevance/novelty claim. Search failure and omitted results stay
  explicit. Model mathematics and reported calculations are suggestions/readings,
  not an independent computation or Lean receipt. The ordinary verifier and
  public contribution gates remain authoritative for checked proofs and credit.
- Each requested round uses prior saved findings with their original question,
  revision, run and input digest. Stop revokes new work before updating the run;
  in-flight cancellation/cleanup may finish later. Resume retains the original
  input, authorization generation, deadline and round budget. Expired/revoked
  work needs a new explicit request. Saved-but-not-enqueued work is reconciled;
  exact author retry can recover a saved creation before its project CAS.
- Preprints are independent public author releases, without editorial acceptance
  or proof verification. Publishing requires the owner's browser session, a
  current project revision, ordered author names, explicit rights confirmation,
  selected exact resource/research-round versions and an offered public license.
  Private project history, unselected resources and provider state never enter
  the package. Reference-only contents cannot be copied. Source records remain
  immutable after publication and retain stable paper/version identity, public
  time, rights confirmation and a canonical content-manifest SHA-256. This is a
  record of publication, not an ownership, patent, novelty or correctness ruling.
  Do not invent a DOI or imply that later hiding a private project recalls public
  copies or an already granted license.
- A trusted NyxID GitHub connection may project a numeric GitHub ID and login
  during verified browser sign-in. Ordinary OIDC names are not a binding.
  Unavailable connections do not block ordinary sign-in or fabricate an account.
  A GitHub ID binds to at most one Mathesis identity. Only the owner may select
  the owner/project editors as repository maintainers; each needs that verified
  binding. Losing editor access removes the user from the live publisher plan.
- Paper repositories remain public and platform-managed. Public read/fork or a
  proposal gives no write, merge, publication or proof authority. Repository
  access plans are desired state; actual GitHub grants, invitations, protection
  and commit receipts belong to the existing external publisher. Existing
  organization administrators retain their authority. Do not call a requested
  grant applied before provider readback. Keep private research/referee material
  outside public Git, including branches and history.
- REST/OpenAPI, web and CLI/MCP project these same Layer 2 operations. The catalog
  SDK stages all public preprint pages, rechecks exact releases, independently
  verifies canonical manifests and actual media bytes, and publishes only the
  selected immutable package through the existing publisher. It executes no
  uploaded code and neither replaces current paper publication/verification nor
  creates another GitHub credential store in the server.

- Existing accepted-paper repositories retain their original allocator and mapping.
  The submitter selects only linked authors through
  `/submissions/{id}/repository-access`; the public GitHub-only plan at
  `/papers/{record}/repository-access` may survive source privacy to revoke old
  grants. The publisher must check the original `paper.json` record binding and
  cannot allocate a new repository or copy private paper bytes from this plan.
- Selected research rounds export actual citation URLs/DOIs, query/time and exact
  formalization identities/pins. Provider abstracts, source excerpts and arbitrary
  provider fields are omitted from that citation export. Public package limits
  are enforced in Core before persistence, independently of SDK validation.
- `/preprints/{id}/materials` consumes the existing exact-version materials sidecar.
  A repository link appears only after actual publisher discovery, under the same
  public URL boundary and last-valid-index replacement contract as §33.

## Private workspace runtime

- New project clients supply an actor-scoped stable creation key; legacy omitted
  keys remain compatible. Same actor/key/exact body returns the original project
  identity; a changed body conflicts. Creating/saving never grants execution or
  public release rights.
- Native NyxID proxy authentication is opt-in for one exact organization/service
  pin. The binary validates the published signed identity assertion and matching
  short-lived service `account:read` delegation, then reads current provider
  connection/account authority. It retains the signed subject and Bearer method;
  plain headers, connection owners and model-supplied identities grant no access.
  Layer 2 retains all roles, resource access and cookie-only release/archive/target
  confirmation rules. Unsupported native service-account or missing agent-owner
  evidence is not converted into a human owner. See `docs/RESEARCH_SERVICES.md`
  for exact provider/configuration and revocation-window limits.
- `/projects/{id}/workspace/artifacts` appends private contextual contributions
  with immutable attribution and optional versioned files. Context identifies an
  exact project/question/resource/artifact version, never another project's
  authority. A registered agent owner is provenance only. Same-file edits fence
  on the previous file version; independent additions use revision CAS without
  overwriting another addition.
- New workspace history uses immutable Mongo metadata, a bounded committed-id
  header and GridFS bytes. Readers page only committed entries and check project
  access. Legacy inline resources/question history and their digest/wire behavior
  remain readable without migration. New limits are 10,000 artifacts, 1,000
  snapshots, 1 GiB of versioned file bytes, 100 MiB of history metadata and 30 MiB
  per stored file. Selected snapshots contain at most 100 artifacts/64 MiB files.
  Model context remains distinct: at most 20 recent artifacts/128 KiB, with
  explicit omissions and access to original history.
- Snapshot commits preserve exact artifacts, file versions/hash/length, parent,
  question/project revision and `mathesis.workspace-snapshot.v1` digest. They are
  private checkpoints, not public releases, process-memory backups or proof
  receipts. No public selection, archive consent, repository or DOI is inferred.
- Workspace-run requests are owner-only and pin the committed snapshot before
  queue admission. The leased worker provisions a fresh inline CMA environment,
  checks Agent → Workspace → Sandbox lineage, and permanently claims the actual
  owner/sandbox for that run/round before file access. The ordinary operator
  report workspace cannot be admitted from a path name, a fresh agent id or
  different credentials alone. Missing lifecycle/profile/credential authority
  retains the exact original operation and an explicit prerequisite.
- The CMA pre-cleanup completion hook is opt-in. Ordinary report/referee callers
  retain their original terminal-answer persistence and cleanup, without file
  reads. The production workspace lane restores selected bytes with independent
  length/hash readback before research input, captures selected outputs into
  GridFS and a complete private checkpoint before agent cleanup, then retires
  only its freshly created sandbox with readback. Every transition preserves the
  original owner/run/round/authorization generation, credential namespace and
  live lease. Partial capture retains receipts and the last complete checkpoint;
  an uncertain turn never creates a replacement paid turn. Transfer bounds are
  100 files, 1 MiB/file and 16 MiB/transfer. Live provider acceptance remains a
  separate requirement from local protocol-fixture and real MongoDB validation;
  an account refusal is not a successful cloud execution receipt.

## Selected workspace files and source preparations

The existing owner-cookie `/projects/{id}/releases` accepts additive
`workspace_artifacts` alongside legacy `resource_versions` and research rounds.
Each entry names `artifact`, explicit `title`/`kind`, original `rights`, and the
exact `file_version`/`file_sha256` (null for a text/link artifact). The committed
project-local artifact must exist; a file's version, checksum and original rights
must match. Reference-only files, duplicate artifacts and multiple versions of one
file path are refused. Public resources retain original file creator, actual editor,
registered agent owner, exact file version/hash and selected path. Context, parent,
request keys, private history and provider state are excluded. `source_revision`
uses the committed workspace revision on this additive branch; its provenance also
retains the actual project revision. Legacy release/request/manifests stay unchanged.
`GET /projects/{id}/release-candidates` pages the same authorized original versions;
CLI/MCP expose that inspection, with no bearer publication operation.

A workspace manuscript file must be explicitly classified as `manuscript` and
contain complete UTF-8 source. Its exact bytes become `source.md`; the decorated
SDK `preprint.md` remains a separate reading. Supporting notes are not reclassified.
Publication itself does not request source preparation, a model or permanent
archiving. The owner separately selects the exact public manuscript through
`POST /preprints/{id}/preparation`, under a cookie session, with the release digest,
license, rights/completeness confirmation, stable key and marker
`preprint-source-preparation-2026-12-09`. The author supplies nonoverlapping UTF-8
byte ranges for `question`, `main_result`, `argument`, `boundary_cases`, `references`;
mechanical bounds do not establish mathematical completeness. The web copies exact
unique author-selected passages rather than inventing anchors. Binary/PDF members,
incomplete text and unsupported packages return a source gap before any model work.

`GET /preprints/{id}/preparation` returns null when absent, otherwise exactly
`{schema:"mathesis.preprint-preparation-state.v1",input,eligible}`. The immutable
`mathesis.preprint-preparation-input.v1` contains `kind: manuscript`, release pin,
source ZIP and manuscript descriptors, every selected media descriptor, five context
ranges, and the server-time selection receipt. The package hash is sorted compact
JSON excluding `selection`; the release/content, descriptor and member hashes are
rejoined. ZIP creation/parsing is through the existing reader's Layer 3 adapter;
Core performs no filesystem, transport or ZIP I/O. Original ZIP bytes live in GridFS.
The complete readable package uses the existing 16-member/2-MiB source bound and
32-MiB archive cap; each context passage is at least 16 bytes and the manuscript
has at least 256 bytes/eight nonempty lines. These are eligibility bounds, not an
independent source audit, elaboration or proof.

`PUT /preprints/{id}/preparation` changes only eligibility after owner-cookie and
exact package-hash confirmation. `GET .../preparation/source`, original `source.md`
and selected media remain frozen and downloadable after withdrawal. The SDK stores
`preprints/vN/preparation.json={release,preparation}` (no mutable flag), `source.archive`
and the complete ZIP members under `manuscript/`, in the same `paper-{paper UUID}`
repository and inventory. Old snapshots without preparation remain readable and
supply no new preprint candidate. Permanent-archive consent/DOI and accepted-WP
publication retain their independent contracts.
