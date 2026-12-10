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

The additive `source.kind: preprint` uses immutable release UUID as `work`, the
original release version, and `source.preprint={release,preparation}`. The binding
is required only for this branch and rejected for record/collected sources.
Preprints cannot use `source.reading` or a PDF-derived fallback. Import and every
public prepared-entry read rejoin the exact release manifest/ordered authors,
license, original ZIP/member bytes, resource/version/digests, current eligibility,
and `paper-{paper UUID}` repository lineage/revision. Existing target, environment,
proposal, independent-audit and elaboration contracts still apply. A withdrawn
selection hides fresh prepared entries while preserving its source bytes and
historical source-bound preparations for late result attribution.

Optional HTTPS `WISHPOOL_LEAN4HUMAN_RESULTS_INDEX_URL` independently refreshes the
32-MiB `mathesis.lean4human-results-index.v1` through the existing anonymous bounded
Rust worker transport every five minutes. The shared pure Core validator replays
original request/publication and ordered native public GET evidence bytes with
exact length/SHA-256, target/ready registry/environment, status, pagination and
proof/run/PR/author checks. Native contract/fixture provenance is Catalog commit
`66666323`; a source-query or current target never substitutes for the original
release/version. Invalid envelope/transport retains prior observations.

The receiver may revise a publication's editorial metadata after it is created:
title, source note, value, further tags and translated titles or notes. The
validator therefore compares the saved original request with the receipt by the
producer's own rule. Statement, assumptions, Lean input kind, Lean statement and
target registration are equal; every translated statement or assumptions the
request carried is equal; and exactly the request's source-form tag remains
among the receipt's form tags. A difference in any of these rejects the index.

Source-joined preparations are retained by their original full-entry fingerprint.
The producer is the operator-configured index URL the worker fetched. Its first
validated entry whose `origin` equals a retained preparation exactly (identity,
work, version, archive digest, source, repository, target, package digest and
full-entry fingerprint) creates that identity's delivery binding of `producer`,
`origin` and `receiver` in the same revision-fenced write. No staff action is
required. The history records the binding as automatic with the SHA-256 of the
entry that created it and the server time; progress reads return this as
`delivery_binding`. Histories saved before the marker load unchanged, and a
binding without a marker is a staff admission. The marker is written only together
with a new binding and is never added to or removed from a saved one.

The first binding of an identity is immutable, whichever way it was created. A
later entry naming another producer, origin or receiver for a bound identity is
quarantined with its exact evidence and never replaces the binding. An origin
with no retained preparation, or differing from it in any compared field, is
quarantined and creates no binding; so is a known origin reported by a producer
that is not a credential-free HTTPS index without query or fragment. Quarantine is
append-only: rows saved before a binding existed remain. Staff can inspect
`GET /staff/lean4human-results/quarantine`. Owner-independent admin-cookie
`POST /staff/lean4human-deliveries` remains: a binding equal to the saved one is
accepted without change, including one created automatically; a differing one
conflicts; a new one must match a retained preparation and a validated quarantined
report. A binding is an external-delivery identity, not proof admission: automatic
binding relies on the configured producer and the byte replay above, and Core does
not itself read the receiver. Repeated original
identity/observation hashes create no duplicate observation. Late reports and late
native author attribution remain attached to that original version even after
eligibility withdrawal. Latest read uncertainty is separate from the last complete
receiver status; no missing source or transport failure implies proof regression.
Mongo's revision-fenced result header references a checksummed GridFS snapshot;
append-only observations/history are bounded to 128 MiB, with no truncation on overflow.

Public `/preprints/{id}/external-progress` and authorized private
`/projects/{id}/external-progress` project only matched original deliveries and
retain actual receiver proof/commit/run/PR/author links and evidence. Public
`GET /prepared-targets/sources/{work}/external-progress?version=N` returns the same
rows for one prepared source work of any kind, including collected papers. It
repeats the live gate of `GET /prepared-targets/sources/{work}`: a missing,
private, unconsented, withdrawn or otherwise ineligible source, or a `version`
other than its current one, returns `not_found`. With `version` only deliveries
of that version are returned; without it every matched delivery of the work is
returned with its original version. The collected-paper page and the prepared
target page show these rows as Lean4Human progress and show nothing without a
matched delivery. The label is
`receiver_public_report`; `kernel_receipt` is null and both
`mathesis_proof_admission` and `mathesis_credit` are false. A traversal is not an
atomic receiver snapshot. No receiver mutation, model call, Attempt, proof admission
or contribution point is created by a refresh, a binding or a read. Catalog and
Lean4Human keep their existing sender, verification and credit authority.
