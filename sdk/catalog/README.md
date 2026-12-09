# Mathesis public catalog generator

`mathesis-catalog` reads only anonymous public Mathesis GET routes. It never
writes GitHub or Zenodo. A snapshot is a complete, immutable input for the
offline renderer.

```sh
# Collect every page and every formalization-directory status.
mathesis-catalog snapshot \
  --api-base https://mathesis-omega-research.apps.chrono-ai.fun \
  --output /tmp/mathesis-snapshot

# Download frozen public files, checking every hash supplied by the projection.
mathesis-catalog fetch --snapshot /tmp/mathesis-snapshot

# Render the catalog, profile, paper trees, formalization tree and static template.
mathesis-catalog render --snapshot /tmp/mathesis-snapshot \
  --output /tmp/mathesis-output --organization example-mathesis \
  --site-base https://mathesis.example

# Recompute stats and fail if a generated catalog was changed.
mathesis-catalog check --output /tmp/mathesis-output
```

Use `--mapping repositories.json` on `render` for a durable JSON object mapping
work ids to repository names. `--organization` is the GitHub login used in
links; `--display-name` (default `Mathesis`) is the profile title. `--organization` and `--site-base` are explicit
render inputs; the renderer reads no current time. `--api-base` may be either
the public site root or its `/api/v1` root.

`fetch` is deliberately separate from `render`. Rendering is deterministic and
offline: it reads the snapshot and any files downloaded below
`snapshot/files/`. A public file descriptor without a SHA-256 is retained and
marked `hash_verified: false`; a supplied hash is mandatory evidence and a
mismatch aborts the work. Source archives are unpacked with bounded size/count
and path checks, and links are never followed.

The output has `catalog/works.json`, `nodes.json`, `stats.json`,
`snapshot.json` and `README.md`, the organization `profile/README.md`, one
`papers/<repository-name>/` tree per CC-BY-4.0 collected work or consented
accepted author paper, and the static `template/` tree. Author papers require
the exact public archive consent marker and frozen-file descriptors from their
current public details. A listing flag or licence alone is insufficient.
Unconsented and legacy records stay `requires_author_consent`, without copied
files or material links. A concurrent change aborts snapshot replacement.
Original source bytes are retained in `source.archive`, with the public hash
and size checked; extracted archives, single TeX files and PDF-only uploads
remain readable in `manuscript/`. Paper manifests identify their own content,
so refreshing the catalog time does not rebuild unchanged papers.

`src/msc_labels.json` is a copied, package-local projection of the English
MSC labels used by `web/src/data/theory-areas.json` at package creation time.
The SDK does not read `web/` at build time. Source builds now use the full
Mathesis checkout to cross-check the generated verifier pins against `infra/verifier/`.

The renderer additionally produces `site/` for `papers.trureturing.org`,
`catalog/archive-index.json` in the exact `mathesis.archive-index.v1` schema,
`catalog/repositories.json`, `catalog/materials/<work>/materials.json`, and
`site/materials-index.json` (`mathesis.materials-index.v1`).
The org site has scoped counts, the snapshot time, paper links and exact-version
DOI redirects; its CNAME is always preserved in publisher synchronization.
Repository links require a durable mapping entry. Prospective repository names
in `works.json` continue to identify renderable paper trees.

Use `--materials /tmp/repository-manifests` to consume locally downloaded
`<repository>.json` manifests (`mathesis.materials.v1`). The renderer performs no
fetch itself. Missing manifests produce empty material lists; malformed or
wrong-version manifests fail rendering without replacing the prior output.
Manifest identity, site URL boundaries and exact versions are checked; DOI comes
from Mathesis. See [PAPER_REPOSITORIES.md](../../docs/PAPER_REPOSITORIES.md) for
all fields and the publisher contract. `check` now also checks the complete
rendered file list/hashes, including site, archive index and materials; it still
recomputes statistics independently. The render hash manifest is
`.mathesis/rendered.json` and is not itself a source of mathematical verification.

The publisher workflow and fake-API tests live in `mathesis-papers/catalog`.
This SDK remains an anonymous-read-only generator; it never creates repositories,
issues, GitHub commits, Zenodo deposits or DOI registrations.

## Generated paper guides

`src/render.rs` is the producer for each public paper tree's `README.md`,
`CONTRIBUTING.md`. The generated guide is the
short paper-owned route: read an exact target, edit only its proof and allowed
helpers, open a pull request, and read the **Mathesis paper proof** check. It
also keeps the existing shared-request and API routes scoped to those targets,
and leaves source, target, metadata, dependency and workflow changes to paper
owner maintenance. A paper PR does not silently become a shared-library
admission; the global task pool and leaderboard retain the existing credit
rules.

For current guide refreshes, stage new output with `snapshot`, `fetch`, `render`
and `check` from this README. The `mathesis-papers/catalog` publisher's
`prepare`/`apply` stages refresh collection projections after checking their
previous ownership inventory. Existing authored books preserve their frozen
catalog README prefix: the native layer's `front` command regenerates only the
guide after that prefix and refuses a prefix hash mismatch. Replacing an old
root guide there requires an owner-reviewed publisher repair using checked
generator output and the matching ownership inventory; ordinary template/front
refresh does not replace it. `catalog/repositories.json`, each
`.mathesis/generated.json`, the publisher factory inventory and the saved
snapshot/fetch hashes are the review evidence. Rendering is deterministic and
offline; a failed traversal, proof cross-check, hash check or render check
leaves the previous output in place. Published versions and their frozen
source/verification files remain immutable.

## Material queue decisions

`mathesis-catalog material-plan` additionally reads one JSON request from stdin
(at most 8 MiB) and returns one JSON decision. It performs no network or ledger
writes. Schema `mathesis.material-policy.v1` supports `admission`, `resume_build`,
`resume_source_restore`, `resume_host_preflight` and `adapt_template`. The hosted Rust publisher uses this
exact pinned binary for these decisions and owns transports, source import,
template adaptation, host QA and optimistic persistence.

Admission validates all phases before provider calls and bounds active authoring
and saved-source backlog separately. Build recovery requires an explicit operation
id, matching source archive and toolchain, and the host-build failure stage; an
operation can be consumed once. Running jobs and provider failures cannot be
restarted through build recovery. Template upgrades reuse saved source and retain
the original mathematical identity, provider handles and publication history.
Unknown phases and malformed requests fail with nonzero exit and no decision.
The caller persists an accepted transition through its existing optimistic ledger
write before proceeding. These decisions confer no review, DOI or Lean credit.

`resume_source_restore` permits one host recovery of an original saved material
operation parked at `needs_attention` with `blocked_stage: source_restore`.
It cannot resume authoring, provider provisioning, `restore_checked_inputs`, host
QA failures or an uncertain publication. It leaves every original field intact
except `phase` (becomes `sources_saved`) and `blocked_stage` (removed), and adds
one `source_restore_recovery` evidence object. Any existing field of that name,
including null or malformed historical data, consumes the capability for the
entire original operation. A different stage, template, source digest, remote
revision or caller-selected ID cannot request another attempt. The old build
recovery IDs, failure evidence, provider handles, request bytes, publication
receipts and credit remain unchanged. Host QA still has to run; a later host QA
failure follows the existing `resume_build` gate.

The request uses the existing schema with `action: resume_source_restore`, the
complete original `state`, RFC3339 `observed_at`, and optional `recovery`. An absent
or null recovery returns the original state with `changed: false`. The recovery
object accepts exactly these fields:

| Field | Binding |
| --- | --- |
| `publisher_stage` | Existing `mathesis.saved-source-publisher-stage.v1` packet: original key, identity, archive and source revision; immutable stage seal/plan, template/manifest/production pins, toolchain and renderer input hashes |
| `handoff_json` | Exact saved UTF-8 handoff bytes, including their whitespace; the SDK parses and hashes them without reserializing |
| `checked_remote_revision` | Exact Git commit checked by the caller's ordinary book deployment guard |
| `checked_remote_tree` | Exact Git tree checked by that guard |
| `retained_originals_sha256` | Hash of the caller's import-time inventory of retained original Git files |
| `restored_source_inventory_sha256` | Hash of the fully restored source inventory checked before host QA |

The SDK checks the original material schema, source-restore stage, exact source
and identity, pinned stage fields, original handoff schema and nonempty bounded
inventory. The v1 renderer-input map requires exactly `requirements.txt`,
`package.json`, `package-lock.json`, `theme/film/requirements.txt`,
`theme/film/setup.sh`, `tools/fetch-fonts.sh`, `theme/typst/fonts.sha256`, and
`tools/install-tectonic.sh`, each with its SHA-256; missing or additional entries
are refused. It records the original handoff SHA-256 with the other supplied
bindings and the observation time. The raw handoff stays in the caller's existing
source ledger. This pure function cannot establish facts about disk, archives,
GitHub or a rendering image. Before calling it, the native publisher must load
and verify the complete original archive against the handoff inventory, check
the sealed stage and actual admitted template/renderer inputs, preserve the
original source inventory, and validate the exact current remote deployment.
The publisher persists the accepted transition with its existing CAS fence
before scheduling host QA. The capability authorizes no provider request,
source rewrite, mathematical finding, DOI operation or proof credit.

The read-only native replay test
`material_policy::source_restore::tests::caller_checked_original_source_packet_preserves_all_state_and_raw_handoff_evidence`
can consume a complete request saved by that caller preflight. Select its existing
file with `MATHESIS_SOURCE_RESTORE_REQUEST` and run the exact test with
`cargo test --lib <test-name> -- --ignored --exact`. It checks the complete v1
packet, exact handoff hash and preservation of all original state fields without
writing the ledger, calling a provider or running Lean. Without that operator
input the test stays explicitly ignored; synthetic policy tests do not establish
that actual caller preflight or remote state.

```sh
echo '{"schema":"mathesis.material-policy.v1","action":"admission","capacity":6,"jobs":[{"phase":"authoring"}]}' \
  | mathesis-catalog material-plan
```


`resume_host_preflight` migrates one specific legacy failure after source restore
was consumed: a later consumed build grant was followed by the saved exact
`citation immutable history differs` host-preparation error, parked again at
`needs_attention / source_restore`. It does not renew `resume_source_restore` or
change `resume_build`. Its optional `recovery` contains an explicit operator `id`,
original `key`, `source_archive_sha256`, `toolchain_image`,
`source_restore_recovery_sha256`, `source_template_adaptation_sha256`,
`failure_sha256`, exact `failure_observed_at`, and the last consumed
`previous_build_recovery_id`. Those three JSON pins use recursively key-sorted
compact UTF-8 JSON with no trailing newline; the existing spaced restore-binding
digests retain their earlier encoding. The request also supplies exact original
`handoff_json` bytes, configured `toolchain_image` and RFC3339 `observed_at`.

The pure gate inspects the complete original v1 marker, handoff, prior adaptation,
native scope, error and ordered build/restore observations. It appends exactly one
`host_preflight_recovery_history` entry containing the original failure and intent,
changes only `phase` to `sources_saved`, and removes `blocked_stage`. Every other
field, including the original error, consumed source marker, adaptation and build
history, stays unchanged. Any existing new history field, including null or an
empty/old-format value, permanently consumes this migration for the original
operation; a different ID cannot renew it. Absent recovery leaves state unchanged.
The owning caller must check the original complete archive and handoff inventory,
then use this SDK-authorized candidate for its existing fresh sealed-stage and
full remote-tree preflight before the sole optimistic ledger save. A failed
preflight or CAS preserves the parked state and consumes no migration. Host QA,
publication and readback still have to complete through their ordinary gates.
There are no provider, manuscript, mathematical, DOI or proof effects in this
decision. Default production controls do not activate it.

The public `materials-index.json` sets `generated_at` to the snapshot's `captured_at` and
sorted entries of `kind`, `id`, `version`, `repository_url`, `site_url`, `reading`,
`slides` and `visualizations`. Entries require a durable mapping; mapped papers
without a manifest still link their repository. The file is included in
`.mathesis/rendered.json`. The Mathesis worker optionally consumes it through
`WISHPOOL_MATERIALS_INDEX_URL` and exposes only the current public version's
materials on the existing paper routes.

When the API has public paper-owned targets, snapshots also capture the target
pool and the global contribution leaderboard. The renderer copies these
projections to `formalization/index/paper-targets.json` and
`formalization/index/contribution-leaderboard.json`, retaining the original
proof and receipt links and exact source identities.


## Formalization content repository

The renderer also emits `formalization/`, the content for the organization's
`formalization` repository. It is a projection; Mathesis records, independent
verifier receipts and public leaderboards remain the authority. Repository PRs
and CI confer no verification or credit.

Snapshot additionally traverses research-problem pages and public curated
details, downloads confirmed exact target text and all public verified attempts'
bundles, and reads both all-time/all-entrants leaderboards. It validates source
hashes, bundle identity, receipt/toolchain binding and extracted module names
before atomic replacement. `raw/formalization.json` is mandatory for this
renderer; take a new snapshot when upgrading from an older SDK.

The tree has separate `targets/`, `curated/`, `proofs/` and `disproofs/` areas,
`index/nodes.json`, `index/papers/<work>.json`, `index/curated.json`,
`index/modules.json`, both leaderboard representations, build scripts and CI.
Covered/new/open/no-target splits retain public declarations, exact pins and
API reasons. Request-queue URL is defined; write-back request/state/revision
remain null until public authority supplies them. Curator targets are explicitly
not open for submission. Empty source areas still have explanatory READMEs.

`verifier-pins.json` is generated, never edited by hand. After changing verifier
inputs, run `mathesis-ops refresh-verifier-pins --root .` from the
Mathesis root. It obtains only small dependency locks/config metadata via
anonymous GET and never downloads Mathlib sources. The SDK checks these pins
against the source verifier files, and renders both a complete root Lake
workspace and a Mathlib-only target workspace from them.

From a generated clone, `sh scripts/check.sh` checks integrity without
Lean. Prepare `ci/mathlib` with `lake exe cache get`, then use
`sh scripts/build.sh targets` for compatible targets, separately.
`sh scripts/build.sh <bundle-path> --workspace <prepared-workspace>`
compiles one exact proof/disproof bundle with its recorded library pins. No
aggregate import exists. CI checks integrity and compiles compatible targets;
it does not build the prepared library, compile bundles or run the independent
Mathesis verifier. Historical pin skips and check limits are explicit.

The complete formalization tree is covered by `.mathesis/rendered.json` and
`check`, which independently recomputes its counts/source bindings. See
[FORMALIZATION_REPOSITORY.md](../../docs/FORMALIZATION_REPOSITORY.md) for the
schemas, anonymous image probe, real snapshot, commands, publisher handoff and
the design-only next package splitting SolveFile stores.

## Author-published preprints

```sh
mathesis-catalog preprints --api-base https://mathesis.example --output /tmp/preprints-stage
mathesis-catalog render --snapshot /tmp/mathesis-snapshot \
  --output /tmp/mathesis-output --organization mathesis-papers \
  --site-base https://mathesis.example --preprints /tmp/preprints-stage
mathesis-catalog check --output /tmp/mathesis-output
```

Preprint collection traverses every public page, rereads each exact release,
verifies its canonical manifest and downloads only selected media with byte-size
and SHA-256 validation. Failure never promotes a partial stage. No private project
or manuscript endpoint is read. Versions share `paper-<project-id>` and preserve
ordered authors, explicit license, server time and selected research citations.

The projection owns `PREPRINTS.md`, `preprints/` and `.mathesis/preprints.json`;
unrelated repository drafts coexist. Preprints join the existing site material
index and generated hashes, without inflating accepted-paper/proof statistics.
The existing external publisher holds GitHub credentials, performs CAS writes,
preserves frozen versions and reconciles Core's numeric GitHub access plans.
A Core preprint or desired access plan alone is not a GitHub publication receipt.

The library's `preprints::archive_input(api_base, release_id)` returns the typed,
additive `mathesis.preprint-archive-input.v1` descriptor or `None` when absent.
It rejects unknown fields and a mismatched release/package digest. This read is
separate from preprint snapshot identity and performs no publication. Catalog's
existing archive producer, rather than this generator, packages consented
manuscripts and supplies `mathesis.preprint-archive-index.v1` for Core's independent
registry/file readback. See `docs/EXPLORATION_AND_PREPRINT.md` in the source tree.

Public preprint snapshots now retain the independently selected source preparation
in the existing `preprints/index.json` / `paper-{paper UUID}` flow. Each selected
`preprints/vN/` has immutable `preparation.json={release,preparation}`, the exact
`source.archive` ZIP, and all original ZIP members under `manuscript/`. The SDK
rejoins the canonical release/package, ordered authors, original descriptors,
member hashes and public routes before sealing this same repository inventory.
The mutable `eligible` flag is read live and never replaces frozen Git input;
withdrawn selections retain their files. Old snapshots without a preparation stay
readable and yield no source-first preprint candidates. The decorated `preprint.md`
is separate from the original manuscript. Core's strict `source.kind: preprint`
branch retains `source.preprint={release,preparation}`; old record/collected source
and generator/digest contracts keep their representation.

The external bridge fixture at `tests/fixtures/native_preprint_bridge.rs` is executed
inside a disposable source export of Catalog commit
`666663232d1dc30c9bfe185cd1a6166137304a5e`, appended to its
`src/preprint_source/tests.rs`. The disposable Cargo manifest adds only dev path
dependencies on this checkout's `sdk/catalog`, `api/crates/layer2-core` and
`api/crates/layer3-latex`, plus Tokio's runtime. Run with
`MATHESIS_CATALOG_CONTROL_REVISION` set to that exact native revision and the shared
SDK target directory:

```sh
cargo test --manifest-path "$native_check_dir/Cargo.toml" --offline --lib \
  current_core_workspace_release_and_sdk_snapshot_pass_the_pinned_native_consumer \
  -- --test-threads=1
```

This test makes an ordinary private workspace-only project, saves original bytes,
performs explicit local owner release/preparation, stages the current SDK snapshot
through public loopback routes, and feeds it to the unchanged pinned native
`preprint_source::staged` and package validators. It starts no model, external
publisher, DOI operation, receiver mutation, Lean or proof admission. The fixture
is retained here so the source export and test can be repeated; the Catalog
worktree and production SDK source pin remain untouched.

The native results-index fixture is stored as
`api/fixtures/lean4human-results-index.json.base64`; decoding it yields the exact
bytes of Catalog `66666323:tests/fixtures/lean4human-results-index.json`. Tests decode
before invoking the native wire validator. Its deterministic publication UUID is
retained unchanged; no scanner ignore or credential fixture is introduced.
