# §37. Mathesis source preparations

Mathesis maintains its own source-bound preparation snapshot, independent of the
shared request queue, paper-owned proof registries and Lean4Human. Catalog prepares
public manuscripts through its Rust source-first pipeline and preserves original
source selection, proposal and independent audit identities. A prepared target is
awaiting Lean elaboration and owner admission. It is never a proved statement,
verified library node, contribution receipt or competitive credit.

The configured optional `WISHPOOL_PREPARED_TARGETS_INDEX_URL` supplies
`mathesis.prepared-paper-targets-index.v1`: RFC3339 `generated_at` and `targets`.
The native worker fetches anonymous HTTPS with no redirects, credential, query or
fragment, a 30-second timeout, a 32 MiB response cap and five-minute refreshes.
The index has at most 10,000 strictly typed entries. Invalid envelopes, duplicate
identities, cycles, incorrect Lean hashes and unexpected fields fail the whole
refresh and retain the last complete Mongo snapshot. Replacement is atomic and
revision fenced; the snapshot is a revision-fenced Mongo header with a checksummed
GridFS JSON blob, and legacy inline snapshots remain readable and upgrade on the
next replacement; identical retries are inert. Saved protocol IDs and original
source/target/proposal/audit hashes are retained.

The public entry whitelist contains `identity` (`origin-repository/target-id`),
`status: prepared`, `work`, `version`, exact `archive_sha256`; provider repository
identity and source pin; source member path, revision, SHA-256, byte size, locator,
authors and prior credit; exact proposed Lean source and hash, pinned environment,
bilingual title, statement, motivation, credit and contribution; reviewed priority,
rationale and dependencies; original preparation keys and evidence hashes; and a
safe public package path and hash. It has no raw audit, private review, provider
log, owner-admission, proof or score field; the only elaboration information is the
optional template statement check below. An entry may carry an optional `template`
(`mathesis.formalization-target-template.v1`) holding the audited unified field set
(definitions, domains, quantifiers, assumptions, conclusions, boundaries,
nonvacuity, why_useful, prerequisites), role, formalization status, coverage scope
and a Lean statement-elaboration check (closed-Prop guard, exact target hash, or
`pending`). Role and status must agree with the target kind. A passed statement
check is not a proof, admission, receipt or credit, and the API does not itself
elaborate; entries without `template` are unchanged. The parser checks hashes
and shape; the Catalog source-first validator owns mathematical correspondence.
The API does not independently certify the candidate's mathematics or elaborate
Lean during index import.

Import joins the exact source archive and its actual readable member, including
byte size and hash. A standalone TeX upload uses `main.tex` for new published
targets. The importer also recognizes the historical `manuscript.tex` alias
only when the single extracted text is byte-identical to the original upload.
Archive containers continue to use their exact original member paths.
An accepted author paper requires current publication status,
public visibility, the same current and accepted edition and source digest, and
the genuine exact-version public archive-consent marker. A collected paper requires
its current published edition, publication authorization and CC BY 4.0 license.
Author names match the ordered source record using the existing conservative `canonical_author_name` spelling rule; only an unambiguous Family, Given spelling is reordered. Initials, substrings, changed author order and extra names never establish a binding. Stored source credit is preserved. Every public read repeats the live
edition, visibility, consent and digest gates. A later revision, withdrawal or
private visibility hides stale preparation while retaining the durable snapshot.
Legacy proof and request routes retain their existing policy.

`GET /prepared-targets` returns a normal `Listing<PreparedPaperTarget>`, filtered by
optional `work`, `version` and bounded `q` (at most 200 characters), sorted by
reviewed `start_here`, `next`, `deep`, then
stable identity. It supports bounded `limit` and `before`; a vanished cursor asks
the client to refresh. Search matches bilingual title, statement and motivation
after the live source gate and before pagination. `GET /prepared-targets/{identity}` accepts the URL-encoded
whole identity. `GET /prepared-targets/sources/{work}?version=N` reads eligible
source metadata directly by work ID. Missing/private/stale identities return
`not_found`. These are read-only projections: they create no review, CMA, proof,
claim or credit task and grant no downstream contribution authority.

An eligible paper whose original source package is PDF-only or cannot be consumed
as complete bounded UTF-8 members may use a mechanical reading of its frozen public
PDF. One sequential worker prepares this local cache without a model, TeX, review
or remote publication request. The existing MaterialsStore holds an immutable
identity keyed by work, edition, raw archive digest, frozen PDF digest and
`mathesis.published-pdf-text.v1`; its exact UTF-8 text is in GridFS. Normal readable
source packages retain the original member path and do not invoke PDF extraction.
Missing compiled PDFs do not hide otherwise eligible original text sources.

`GET /prepared-targets/sources/{work}/reading?version=N` serves cached bytes only.
`GET /prepared-targets/sources/{work}/pdf?version=N` always serves the gated frozen
published PDF, including to signed-in authors whose working PDF was recompiled.
The public source metadata may include the cached receipt. Both repeat the current
edition, visibility, consent and raw/PDF digest gates. The receipt records the
actual Poppler identity/options, text size/hash and page byte anchors from form-feed
boundaries, with limits of 20 seconds, 4 MiB and 500 pages for text extraction.
Missing, scanned, oversized or ambiguous inputs remain preparation gaps; private
review data is never an extraction input. Immutable retries retain their original
extractor fingerprint; only confirmed losing blob writes are discarded.

Catalog keeps raw archive and PDF bytes intact and publishes the official reading
separately at `derived/vN/<receipt-sha256>/source-reading.{txt,json}`. The receipt is
canonical sorted-key JSON without a trailing newline; its file hash is the receipt
identity. An optional `source.reading` binds protocol, receipt hash, frozen PDF hash
and exact-version public PDF URL. Core imports a derived target only after joining
its own cached receipt and exact text; arbitrary model text cannot replace it.
Transient cache/blob failures preserve the previous complete target snapshot.
Public target reads repeat that binding. The original-manuscript link opens the
frozen PDF while the source URL still identifies the pinned Git derivative.
Extraction is text-layer evidence, not OCR, an original source member or a proof;
the preparation retains its packet-only rule and reports a source gap when symbols,
figures or tables cannot be resolved from the supplied text. A PDF pin does not
establish visual consultation. SDK staging puts the two files in a separate
`source-readings/<work>/` output subtree, covered by the output seal, so paper
metadata, per-paper manifests and immutable collection editions stay unchanged.

The read-only listing also filters `kind` (`written-result`, `open-question`) and
`priority` (`start_here`, `next`, `deep`) before pagination.
`GET /prepared-targets/export` returns `mathesis.prepared-targets-export.v1`:
`snapshot_sha256`, the complete ordered `entries` inventory (`identity`, SHA-256
of the complete public entry), all current `targets`, and an empty `removed` list.
`POST /prepared-targets/sync` accepts at most 10,000 distinct `known` fingerprints
and returns the complete new inventory, only new/changed targets, and all removed
identities. Clients apply the complete response atomically, removing those
identities and replacing their inventory. Visibility and source-version changes
are checked on every export; metadata and evidence changes alter fingerprints.
This POST performs no write, queue admission, model invocation or proof operation.
An unavailable source read fails the response rather than instructing cache deletion.
The SDK CLI and MCP expose these same domain reads.

`GET /propositions/export` and `POST /propositions/sync` supply the common
`mathesis.proposition-catalog.v1` consumption contract for paper preparations and
the lasting research-problem library. Namespaced `prepared:` and `research:`
identities preserve original authority; similar statements never merge by text.
Each packet retains the typed original public entry and its actual source version
(null when that source has no version), plus `formalize`, `solve` or `reference`.
Written paper results are formalization tasks; paper open questions and currently
curated open/partially resolved problems are solving tasks. Closed, unclear and
related-history records remain reference data. Existing status, compilation and
comparison limitations remain visible; task kind grants no proof or credit authority.
Sync accepts at most 20,000 fingerprints, returns the complete new inventory and
only changed `propositions`, and reports removed identities. It uses the same live
visibility, consent and source gates and starts no model or job. CLI/MCP project
these reads; no downstream contribution platform or repository is modified.
`GET /propositions/openapi.json` projects only these public data operations and
the existing prepared-target/research-problem reads, with complete `/api/v1` paths
relative to the public origin. NyxID data connections can discover this surface
without advertising authenticated submission, proof or administrative operations.

The optional `coverage.comparison` is a bounded source-reading result, separate
from a compiled coverage certificate or a Lean verification receipt. It retains
`covered`, `partial`, `not_found_in_scope` or `undetermined`, actual source/library
pins, exact declaration links and source hashes, query/review digests, the check
date and explicit search limits. It requires `external: checked`; covered/partial
readings require actual returned declarations. Raw comparison arguments, private
review and provider logs remain outside the public projection. Catalog joins the
original saved query receipt before emitting this block. Complete source coverage
moves a unified packet to reference data, preserving its original paper role and
statement; it does not create or reassign proof credit.
