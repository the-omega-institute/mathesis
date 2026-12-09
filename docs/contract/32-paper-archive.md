# §32. Accepted author-paper archive

Part of the repository contract in [CLAUDE.md](../../CLAUDE.md); equally binding.

The one ordinary public-submission checkbox records an exact
`public-archive-2026-11-12` marker and server time only when the final confirmation
sends it. The marker is bound to the confirmed source version and source digest.
Its absence preserves legacy and review-only behaviour. The submitting author may
grant the same one-way consent later in a cookie session for the current
publication-purpose version. A new version needs a new consent marker.

Consent means that an accepted version is displayed on Mathesis, licensed under CC
BY 4.0, copied by the publisher to its public repository and deposited in a
permanent public archive. The server stores no repository or archive credentials and
performs no external write.

An accepted public version with consent projects a licence, consent marker and time,
verified exact and concept DOIs when attached, and byte size, SHA-256 and download
URLs for its frozen PDF and source. The source download is public only in this state.
The public listing carries the current-version consent fact. Visibility changes do not
remove a stored citation.

An administrator attaches a DOI only after the shared `ArchiveRegistry::verify`
port checks the public archive record and both stored file hashes. The sidecar is
set once and bound to the accepted version. A public HTTPS archive-index file may
also request this same verification for accepted author records with consent and for
collected works; malformed entries are skipped and no unverified citation is stored.

The organization publisher may retain the original source bytes under the fixed
Zenodo key `source.archive`, including single-file TeX or PDF intake. Historical
ZIP source keys remain supported. File selection requires one matching source
candidate, and the downloaded length and SHA-256 must match the accepted source
blob exactly; the neutral archive name establishes no format or proof claim.

Independent preprints use a separate `mathesis.preprint-archive-input.v1` descriptor
and `preprint-permanent-archive-2026-12-09` owner-cookie consent; they do not pass
or relax the accepted-paper gate above. The optional HTTPS
`WISHPOOL_PREPRINT_ARCHIVE_INDEX_URL` reads Catalog's separate
`mathesis.preprint-archive-index.v1`. The same read-only registry verification port
independently checks exact metadata, concept/version and all files including both
manifests. Per-paper CAS preserves a single concept lineage and set-once citations;
no accepted-record identity, archive index schema or publication/credit authority
changes. See `docs/EXPLORATION_AND_PREPRINT.md`.
