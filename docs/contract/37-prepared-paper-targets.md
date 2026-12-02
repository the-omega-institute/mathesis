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
fragment, a 30-second timeout, an 8 MiB response cap and five-minute refreshes.
The index has at most 10,000 strictly typed entries. Invalid envelopes, duplicate
identities, cycles, incorrect Lean hashes and unexpected fields fail the whole
refresh and retain the last complete Mongo snapshot. Replacement is atomic and
revision fenced; identical retries are inert. Saved protocol IDs and original
source/target/proposal/audit hashes are retained.

The public entry whitelist contains `identity` (`origin-repository/target-id`),
`status: prepared`, `work`, `version`, exact `archive_sha256`; provider repository
identity and source pin; source member path, revision, SHA-256, byte size, locator,
authors and prior credit; exact proposed Lean source and hash, pinned environment,
bilingual title, statement, motivation, credit and contribution; reviewed priority,
rationale and dependencies; original preparation keys and evidence hashes; and a
safe public package path and hash. It has no raw audit, private review, provider
log, owner-admission, elaboration, proof or score field. The parser checks hashes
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
Author names must match the source record. Every public read repeats the live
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
