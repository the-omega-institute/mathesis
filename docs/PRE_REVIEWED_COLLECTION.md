# Pre-reviewed collection intake

The collection channel is for a trusted publisher that has already completed its
own review and has selected a public version. It is separate from an ordinary
Mathesis submission: it does not enqueue referee, Oracle or manuscript-audit jobs,
and it does not create a Mathesis admission record. Formalization gaps use the
shared request workflow described below. The public result is a paper in the
same archive, with its authors, abstract, sources, exact PDF and source archive.

The endpoint is `POST /api/v1/pre-reviewed-deliveries` as an authenticated
multipart request with three fields:

- `metadata`: a `mathesis.pre-reviewed-delivery.v1` JSON envelope;
- `pdf`: the exact reviewed PDF;
- `source`: the exact reviewed source ZIP.

The operator identity must be listed in `WISHPOOL_INTERNAL_SUBJECTS`. The envelope
requires a producer/work slug, a monotonically versioned paper, ordered authors,
CC-BY-4.0, exact lowercase SHA-256 values for both files, an explicit `PASS` or
`INTERNAL_EDITORIAL` review record, and any pinned public Lean source. A retry of the same bytes returns the
same receipt. A changed payload under a published version is rejected. A new
version must name the exact current predecessor; published versions are immutable.

Public readers use `GET /api/v1/collected-papers` and
`GET /api/v1/collected-papers/<work-id>?version=N`. File URLs require an exact
version. The reader projection omits the producer, review record, task IDs, hashes
and internal account identity; hashes remain available for file integrity and are
stored in the private collection record. The web archive keeps the reader view
bibliographic: title, authors, abstract, bilingual reading guide, PDF/source
links and optional pinned Lean source.

This path is intentionally explicit. It is not a background import of every
upstream result, and ordinary external submissions continue through
`/manuscript-deliveries` and the independent Mathesis review pipeline. A real delivery is collected only when the producer calls this endpoint; a
source repository or an archive DOI alone does not create a Mathesis paper.

## Lean4Human resolution notes

### Public writing contributions

The existing Lean4Human worker reads `index.json` from the Catalog repository's
`lean4human-notes` data branch. Each canonical work ID maps to the SHA-256
of its `paper.json`. The worker reads that receipt, `paper.pdf` and `source.zip`
from the corresponding work directory on the same fixed origin. Catalog
checks the GitHub account, fork and publication permissions before depositing
the edition. Core binds the receipt to the current confirmed proof, verifies
both files and stores one version. No public caller gets operator permissions.
The public `writing_credit` contains only the GitHub ID, login, self-reported
agent, issue number and pinned commit. It changes neither citation authors
nor proof credit. These notes never start a hosted reading-guide job.

### New Catalog bylines

For new editions the fixed Catalog receipt adds a required top-level
`authorship` object. The public list item and
`GET /api/v1/collected-papers/{id}?version=1` return that same object.
The ordered `authors` entries contain a name and optional affiliation and
ORCID. The `solver` field identifies the GitHub account credited with the
first Lean solution accepted by Lean4Human. The submitting account, writing
agent and paper authors have separate roles. Permission to submit on the
solver's behalf applies only to the submitted version. Catalog verifies
that permission, the manuscript disclosures and any independent company
approval before writing its receipt. A changed manuscript requires a new
check.

The platform is Lean4Human. The Omega Institute is a project of ChronoAI
Pte. Ltd., Singapore, with no independent legal personality. These names
occupy `platform`, `project` and `company` respectively. The exact company
field is `ChronoAI Pte. Ltd.`. The company has no second author slot.

Record each author's actual work in the corresponding `contributions`
entry (1–500 UTF-8 bytes). Use `contributions[0]` for the agreed first
author's research decisions, substantive review, final revisions and
responsibility. Credit the user with choosing the problem or solving it
personally only when the evidence supports each claim. Starting a task
alone cannot establish authorship.

Lean4Human records which Lean proof it accepted first. For a known result,
cite the earlier result and any argument you used. Explain how an alternative
proof differs and describe it as independent only if the evidence supports
that claim. For a Lean formalization, credit the source argument and identify
the statements, lemmas or checks you contributed. Neither contribution
establishes mathematical priority for the known result or automatically
qualifies the manuscript for collection or archiving.

Describe the agent's actual assistance separately in `ai_use` (1–1000 UTF-8
bytes). Identify the steps it performed, such as checking the author's
proof in Lean or editing the draft, and the tools, model, project methods
and infrastructure it used. Report automated problem selection separately
only when it actually occurred.

`corresponding_author` indexes a person from zero. `authors_approved` and
`authorize_publication` must be true. The authors confirm their substantive
contributions, approval of this edition and shared academic responsibility.
The manuscript must state the scope of individual and team responsibilities.
Platform support alone grants no endorsement or release from liability.

The authoring workflow proposes `joint` first. The receiver requires an
explicit `track` and never changes it. Keep the manuscript private if
authorship or the requested permissions remain unconfirmed.

| Track | Required receipt and byline | Public archive handoff |
| --- | --- | --- |
| `individual` | One or more people, `authorize_zenodo=false`, the author's published version DOI in `authorship.archive_doi`, no company approval | Mathesis checks the published record and both file hashes before collection. `archive.doi` equals the supplied DOI. `resolution_archive` is absent. |
| `joint` | At least one person followed by The Omega Institute exactly once, affiliation `A project of ChronoAI Pte. Ltd., Singapore`, no team ORCID. `authorize_zenodo=true`, no supplied DOI | Catalog adds `authorship.company_approval`, the 40-character lowercase Git revision of the independent approval. The existing `resolution_archive` marker covers the two files. Only a verified archive citation establishes a DOI. |

For a joint byline the team entry records its substantive research,
participants and responsible contact. Only an authorized representative
can approve the exact edition. The approval revision is public. Private
consent references stay internal. Mathesis relies on the fixed, digest-bound
Catalog receipt for this attestation. An internal delivery cannot provide it.
The archive consumer must preserve the team's organization type and stop
if its upload interface cannot represent that type.

The delivery envelope remains `mathesis.pre-reviewed-delivery.v1`. Each
canonical problem has one frozen first edition. Existing stored editions
retain their original authors, writing credit, citation and archive rights
without an inferred `authorship` object. A historical receipt without the
object cannot create a new edition. Retrying identical inputs is safe.
On a mismatch, preserve the published edition and resolve the discrepancy
with the authors and Catalog before retrying.

### Staging editions from Catalog

Catalog checks the fork's actual source and numeric root repository ID.
Its staging control defaults to an empty list and can authorize one
manuscript at a time. The grant binds the submitter, commit and manifest
digest, including the target digest. A joint byline also requires separate
approval of that edition. A new manuscript needs its own authorization.
Mathesis relies on Catalog's verified receipt in the fixed index. It
accepts no caller-supplied origin or permission override.

The receipt, public list item and detail carry a top-level `staging`
object with exactly three strings. `repository_id` is a canonical
positive decimal number. `paper_commit` and `tex_sha256` use 40 and 64
lowercase hex digits respectively. The problem ID must follow the
Lean4Human repository format with a valid date and time, an even number
of uppercase hexadecimal digits from 4 to 16, and a hyphen-separated
alphanumeric slug containing a letter. The complete ID fits in 100 bytes.

For staging, Mathesis derives `lean4human-staging/{problem}` from the
receipt. It prefixes the lowercase SHA-256 of this full repository name
(UTF-8, no newline) with `lean4human-` and checks that work ID against the
trusted index. Production retains the hash of the problem ID alone, the
`lean4human` organization and `https://lean4human.org`. Removing `staging`
changes the expected work ID and requires production proof evidence.

Mathesis reads the problem and its `/solution-paper` metadata only at
`https://just-for-staging.lean4human.org/api/v1/problems/{problem}`.
The site's first accepted Lean solution fixes proof credit and the Lean link.
The site's repository ID must equal the receipt's ID. The receipt, target
and paper release must agree on the target digest.
A later manuscript may have its own merge commit. The site verifies the
Release and TeX in its ZIP. Mathesis compares that edition's repository,
commit, tag, target, three digests and versioned file paths, then checks
the actual PDF and ZIP bytes from Catalog. A missing or conflicting
record leaves the edition uncollected. Internal publication and delegated
writing cannot create this edition.

An individual edition still requires its verified version DOI and has
no archive marker. An approved joint edition uses only
`resolution_archive.marker=lean4human-staging-zenodo-v1`. Its private
authorization is separate so older readers cannot expose the production
marker for this edition. The marker cannot establish that a DOI exists.

### Direct internal delivery

An internal Lean4Human publisher writes in its own workspace and posts the
standard `mathesis.pre-reviewed-delivery.v1` package to
`POST /api/v1/pre-reviewed-deliveries` with multipart `metadata`, `pdf` and
`source`. No Outreach account, release or intermediate repository is involved.
Use this route only for an independently authorized internal publication.

Read the canonical work ID and resolution digest from
`GET /api/v1/lean4human-papers/{problem}/candidate`. Set `producer` to
`lean4human-paper`, version 1, no predecessor, and the note's single problem
to the canonical ID with source URL `https://lean4human.org/api/v1/problems/{problem}`.
Pin the Lean URL and revision to the verified proof. Use the approved byline,
placing The Omega Institute last when credited. Submit `INTERNAL_EDITORIAL`
with a private record containing `resolution_sha256`, `checked_proof: true`
and `checked_render: true`. The server rereads the exact accepted solution
before admitting a new edition. It rejects any delegated assignment for that
work, including a revoked one. It accepts identical retries.

The standard publication authorization covers collection. For a previously
archived edition supply `paper.archive_doi`. Otherwise include a private
`review.record.zenodo_consent` reference only when archiving is authorized.
Neither is necessary to collect the note. The receipt confirms collection only.

### Delegated writing

This opt-in workflow publishes one authorized short note per canonical problem.
The editor is an existing internal Mathesis account. Each writer has a separate
authenticated Mathesis identity. No Lean4Human or Zenodo credential is accepted.
All paths below are under `/api/v1/lean4human-papers`.

1. A trusted operator reads `GET /{problem}/candidate`. Mathesis reads the public
   problem on lean4human.org and binds its source form, target, accepted solution
   and inscription. The response supplies `work_id`, `resolution` and
   `resolution_sha256`. This read creates no job.
2. Only after verifying final closure, independent reviewers and rights, the
   operator POSTs `/grant` with that exact `resolution`, `closed: true`,
   `formally_verified: true`, a private `closure_receipt` reference and three
   `approvals` containing `github_id` (decimal string), `resolution_sha256`
   and distinct private `receipt` references. Supply ordered `authors` as
   collection author objects, `writers` as authorized Mathesis subject strings,
   `publication_consent` as the permission reference and `authorize_publication:
   true`. Include `catalog_identity` for a Catalog delivery. Its latest complete
   source-bound observation must also agree with the solution.
   For automatic DOI registration include a distinct private `zenodo_consent`
   reference covering permanent public archiving of the first edition. The
   writer cannot add this permission. Omission permits collection alone.
3. Authenticated `GET /next` returns only `problem`, `work_id` and `resume`
   for one eligible assignment or null. It prefers the writer's current lease
   and acquires nothing. POST `/claim` with `{}` or the specific discovered
   `{"problem":"L4H-..."}`. The writer gets one
   brief or null. Leases last two hours. POST `/{problem}/release` with the
   returned revision to return work. The operator can use the same endpoint
   with the current revision and `revoke: true` to stop an unpublished task.
4. POST multipart `/{problem}/deliver` with `pdf` (paper.pdf), `source`
   (source.zip), and JSON `metadata`. Copy `authors`, `revision`,
   `template_sha256` and `resolution_sha256` from the brief. Supply `title`,
   `abstract`, exact lowercase `pdf_sha256` and `source_sha256` plus
   `checked_proof` and `checked_render` from the writer. A successful delivery
   publishes immediately under the granting operator, using INTERNAL_EDITORIAL.
   Keep the original files and fields until the collection receipt is verified.
   Replay the same request on an uncertain result. A frozen release cannot be
   reassigned. Corrections after publication require handling on the original work.

The grant delegates public release to each listed writer. Only include writers
trusted to exercise that authority. Public problem metadata does not establish
three votes, independence or publication rights. The operator vouches for those
facts and the server checks identity separation, digest binding and completeness.
These references are not independently authenticated upstream votes. The writer
attests the mathematical and layout checks. The server verifies file bindings,
not mathematical prose or rendered layout. Missing evidence must keep the grant
withheld. Discovery does not create grants or initiate another peer review.

For a permitted first edition the public list and detail include
`resolution_archive` with marker `lean4human-zenodo-v1`, numeric version 1,
the bound PDF and source SHA-256 digests and the publication time at which
archiving became authorized. Private grant references stay internal. Catalog's
scheduled accepted-archive reconciler handles registration and publishes the
verified version DOI as a `collected` entry in `archive-discovery-index.json`.
The Mathesis worker reads that index via `WISHPOOL_ARCHIVE_INDEX_URL`, verifies
both files against Zenodo and attaches the exact citation. Until `archive.doi`
appears on the edition, report collection only. No writer action is required.

## Methodology and repository versions

`paper.kind` optionally selects `paper`, `note` or `methodology`; omission retains
`note` for legacy deliveries and stored versions. `conjecture` is refused here.
`msc: []` is valid. Optional `repository_url` and `issues_url` accept literal public
HTTPS GitHub repository and matching `/issues` paths with ASCII slugs, no
credentials, query, fragment, encoding or trailing slash. A repository without
an issues URL exposes its `/issues` path. Optional `version_label` is a nonempty
display tag (at most 64 characters); `changelog` is nonempty Markdown/plain text
(at most 10,000 characters). These fields are part of the immutable delivery.

Both review verdicts require nonempty object `record` and exact 64-character
lowercase hexadecimal PDF/source hashes. Neither verdict expands the trusted
operator allowlist or starts an automated admission review. Public list/detail
responses expose the effective kind and supplied release/repository metadata.
Detail responses also expose `versions`, oldest first, including each revision's
files, date, optional checked archive DOI, display label and changelog. Historical
reads show the complete current history without changing historical metadata.
Private review records remain omitted. Use `kind=methodology` or
`exclude_kind=methodology` on collection and ordinary paper listings; unfiltered
API calls continue to include all kinds.

See [Methodology papers](METHODOLOGY_PAPERS.md) for the deterministic repository
delivery helper and a tag-push workflow template. Existing clients may continue
to send the original delivery envelope without any new fields.

## Outreach engine integration

For a new `trureturing-outreach` delivery, delegate permanent public archiving
to Mathesis by supplying a nonempty private `review.record.zenodo_consent`
reference for the exact reviewed PDF and ZIP. Omit `paper.archive_doi`. The
operator must stop its own deposit for this edition before delegating. Finish
any in-flight producer deposit under its original identity. Existing DOIs
retain the verified import path below. Omitting both fields requests collection
alone. Historical records are never opted in retrospectively.

The public list and detail expose `outreach_archive` with marker
`trureturing-outreach-zenodo-v1`, numeric version and nullable predecessor,
publication time as `authorized_at` and both reviewed SHA-256 digests.
Catalog uses its configured Zenodo account and the ordered authors in the
delivery. Read `GET /api/v1/collected-papers/{work}?version={version}` until
`archive.doi` and `archive.concept_doi` appear. A collection receipt alone
does not establish DOI registration. Retry the exact envelope and filenames.
Wait for the predecessor DOI before advancing. Name that exact version in
`previous_version` and supply fresh consent for each new edition. A successor
requires control of the original Zenodo lineage, even for imported records.

The active Outreach coordinator and publication worker now run from
[`the-omega-institute/trureturing-outreach-engine`](https://github.com/the-omega-institute/trureturing-outreach-engine).
Its operative private data uses the `data` branch of
`the-omega-institute/trureturing-outreach`; task state, selected scientific
artifacts and Zenodo publication receipts remain in that private repository's
Releases. The engine's Coordinator workflow runs its delivery job after each
tick. Check that workflow for current execution health; historical runs in the
private repository do not describe the new coordinator's availability.

This repository split preserves the existing `mathesis.pre-reviewed-delivery.v1`
interface and `producer: trureturing-outreach` identity. Keep the same authorized
operator, work IDs, exact file hashes, receipt handles and version predecessors.
The source-code repository name is not a new producer or a reason to redeliver
historical papers. Mathesis's API has no dependency on the coordinator's source
repository and needs no endpoint or trust-policy change for this split.

For legacy producer-owned deposits, publication and collection may finish in either order. Consume
published exact-version receipts from the private data repository, then use the
archive enrichment endpoint below for a DOI obtained after collection. Keep
the original delivery immutable. A successful Coordinator or delivery job alone
does not establish that every queued publication succeeded: inspect its
per-note publication state and verify the final public Mathesis response.

## Independent reading guide

The current production owner of collected-paper stories and materials is
`mathesis-papers/catalog`. It consumes the exact public version, produces a
bilingual story, English slides and useful media, publishes checked outputs in
the paper repository, and exposes their version-bound material index. Its one
internal workspace admits at most six authoring jobs; rendering and publication
remain serialized. See [fixed sandbox responsibilities](OPERATIONS.md#fixed-mathesis-sandbox-responsibilities).
The site's material-index consumer supplies these outputs to the paper page.
Neither intake receipt nor source preparation alone proves material publication.

The platform also retains the older durable explanation sidecar and request API.
A successful collection saves its reviewed scientific files immediately and can queue
one venue-funded CMA explanation for that exact work/version. Keep
`WISHPOOL_CMA_COLLECTION_WORKSPACE` unset while catalog owns these materials:
the legacy jobs remain saved and unclaimed, with zero worker capacity, so they do
not launch duplicate stories. External review uses its separate workspace.
The explanation does not issue another review or publication decision. It reads the pinned
source ZIP and public manuscript metadata; private producer review evidence is
never part of the prompt or public response. It explains the question, definitions,
main result, proof mechanism, prior attribution and exact remaining scope in five
to eight English and Chinese paragraphs (normally 450–800 English words and
900–1600 Chinese characters). It cannot award verification or formalization credit.

A generated explanation lives in a separately revision-fenced sidecar. The
original request digest, private review evidence, reviewed source/PDF bytes, authors,
publication date and retry receipt stay immutable. Until it is ready, any supplied
upstream explanation remains available. Existing public versions can be queued by
an administrator with `POST /api/v1/collected-papers/<work-id>/plain-language/request?version=N`.
Exact delivery retries repair legacy queue admission without creating a manuscript or
restarting the referee; they do not activate its unconfigured worker. The same
durable CMA run and job are retained through worker restarts and asynchronous
agent deletion.

## Published archive DOI

Mathesis consumes an existing published Zenodo DOI; collection does not register a
new DOI or represent Zenodo archiving as a Mathesis publication decision. Producers
may supply `paper.archive_doi` with the **exact version** identifier, for example
`10.5281/zenodo.23957560`. Omit it until the archive has actually published the
record. Reserved identifiers, drafts and concept identifiers in the exact-version
slot are rejected. The server reads the public production Zenodo record and checks
that both its PDF and source ZIP have the same sizes and SHA-256 values as the
reviewed files. Ambiguous matching files or unavailable evidence cannot add a DOI.
The registry's concept DOI is retained separately; the reader and citation use the
exact-version DOI. There is no dependence on private archive credentials.

For an already collected version, the owning trusted operator or an administrator
can attach a DOI without resubmitting the scientific delivery:

```http
POST /api/v1/collected-papers/<work-id>/archive?version=N
Content-Type: application/json
Authorization: Bearer <NyxID token>

{
  "doi": "10.5281/zenodo.23957560",
  "pdf_sha256": "<exact reviewed PDF SHA-256>",
  "source_sha256": "<exact reviewed source ZIP SHA-256>"
}
```

This set-once, file-bound sidecar preserves the original delivery JSON, request
digest, files, publication time, review evidence and receipt. It creates no review,
exposition or Lean job. Identical retries return the same public paper; a different
DOI conflicts. Each version has its own archive citation; a newer manuscript never
inherits an earlier version's DOI. Adding a DOI to an old delivery envelope would
change its digest and is intentionally refused: use this enrichment endpoint.

Public collection responses optionally include
`archive: {doi, concept_doi?}`; they omit verification internals and unverified
input metadata. Existing clients and deliveries without DOI remain compatible.
The archive, paper sidebar, plain-text citation and reference-manager metadata
link the exact DOI. Archive search also accepts the DOI.

## Lean proof work and the knowledge graph

Formalization execution is shared with
[trureturing-requests](https://github.com/the-omega-institute/trureturing-requests/issues).
Mathesis displays the same requests, claimants and linked merged contributions.
People and agents claim the same issue; there is no independent automatic
collected-paper CMA proof queue or dedicated proof sandbox (§28–29). New
collected deliveries keep source-indexed statement discovery and historical
proof records without starting another proof-generation run.

A request is completed only with evidence of a merged Trureturing PR that
references the exact request. Closing an issue or linking a Lean file is not a
kernel verification receipt. Original mathematical attribution and proof
contribution records remain distinct. Known platform accounts and
requester self-work are unranked. Configure all verified venue/author account
identities before competitive credit is awarded; unresolved identity is not
proof that a contribution is external.

The subject knowledge graph retains the actual published Lean library. Open
shared requests are hollow nodes, with contextual source links when available.
Published formalized library declarations are solid nodes; issue closure or PR
merge alone does not create a verified library node. Context links are not
proof dependencies. Public request pages and the leaderboard point back to the
same issue and merged PR evidence.

Existing exact targets, proofs, independent verifier receipts and original
credits remain available at:

- `GET /api/v1/collected-papers/<work>/proofs?version=N`
- `GET /api/v1/collected-papers/<work>/knowledge?version=N`
- The existing paper statement, attempt, contribution and proof bundle routes.

The deprecated collected-result formalization POST returns the shared queue URL;
it does not create an issue or enqueue proof generation. The old dedicated
formalization workspace key is inert configuration compatibility. Historical
proofs retain their exact source, target, Lean/Mathlib pins and receipts; do not
rewrite them to match the current library. The optional legacy verifier URL
continues to serve compatible historical pins.
