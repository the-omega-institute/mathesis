# §27. Published collected-paper DOI

Part of the repository contract in [CLAUDE.md](../../CLAUDE.md); equally binding.

Collection optionally consumes an existing published exact-version Zenodo DOI.
A fixed public registry adapter verifies publication and both archived file hashes;
reserved or concept identifiers cannot occupy the version DOI slot. A set-once
version-bound sidecar allows the owning trusted operator or admin to add a late DOI
without changing delivery digests, files, receipts, publication dates or queues.
Public citation/search projections expose the checked exact DOI and a separate
concept DOI, never raw verification data. Collection does not register a DOI or
imply Mathesis acceptance. A verified public archive-index entry is a third way to
attach a late DOI, beside the owning operator and an admin. See
docs/PRE_REVIEWED_COLLECTION.md.

New trusted Outreach editions can delegate registration to Catalog by
explicit private archive consent. Expose the version, predecessor, permission
marker, time and file bindings only. Keep the previous edition current until
its DOI is verified. Both index and operator attachment require a new version
DOI under the predecessor's concept. Preserve exact retries and legacy imports.

For new Lean4Human notes the fixed Catalog importer alone accepts
`authorship`. An individual edition requires a verified existing version DOI
and forbids delegated archiving. A joint edition requires the Catalog-attested
company approval revision, personal contact and final project author before
emitting the existing archive marker. A personal DOI and an archive mandate
cannot coexist. Public list and detail expose the same edition-bound statement.
Frozen editions keep their original bylines, citations and rights. The
[collection contract](../PRE_REVIEWED_COLLECTION.md#new-catalog-bylines)
defines the two receipt formats and the roles of the author and writing agent.

Each [staging edition](../PRE_REVIEWED_COLLECTION.md#staging-editions-from-catalog)
requires Catalog's authorization for that manuscript. Derive the repository
and work ID from the indexed receipt. Check its source, target, accepted
proof and exact release against the fixed staging site. Production keeps
its own work IDs and proof origin. Only an approved joint staging edition
can emit `lean4human-staging-zenodo-v1`. Keep the production authorization
field absent, even when older readers share the same stored record.
