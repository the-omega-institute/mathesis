# Mathesis fixed-target proof harness

Rust adapter for a small public proof-contribution repository. It uses the
existing stateless verifier. See [the contract](../../docs/contract/35-fixed-target-contributions.md).

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo run --locked -- scaffold /new/repository FULL_MATHESIS_SHA MAINTAINER_LOGIN
```

The scaffold freezes a real checker revision and generates the Mathlib-only
environment from `sdk/catalog/verifier-pins.json`, which the catalog tests check
against verifier inputs. No token, moving checker branch or CMA connection is
required in the repository.

`plan <git-repository> <GitHub-event.json> <checker-sha> <plan.json>` reads exact
base/head Git trees. A proof plan contains one target and all helper sources;
a maintenance plan cannot aggregate as a proof. `verify` executes the existing
Comparator in a matching Linux environment, requires Lean and NanoDa kernel
acceptance, and retains the compiler receipt as corroboration. `aggregate`
requires every receipt and comparison with exact input/contributor identity.
The workflow runs submitted Lean in the Comparator sandbox inside an offline,
unprivileged disposable container. The kernel report is retained with the
accepted proof; a missing sandbox/checker fails closed.

`targets <git-repository> <revision> <directory>` extracts statements and their
environment identity. `elaborate <directory> <workspace>` compiles them without
issuing proof receipts or reviewing mathematical meaning.

The registry requires the original statement and explicit definitions,
hypotheses, conclusion, correspondence and scope review. State absent
hypotheses/definitions explicitly. The manifest's `lean` and the corresponding
`targets/<id>/Target.lean` must be byte-identical and match their SHA-256. Only
the protected `ready` state enables submissions.

Real-Lean tests are opt-in and use a labeled fixture that awards no points:

```sh
WISHPOOL_TEST_LEAN_WORKSPACE=/prepared/workspace cargo test --locked real_lean -- --ignored
```

Normal tests cover Git symlinks/executable files, changed statements/workflows,
cross-target edits, removed solutions, source drift and stale receipt identity.
They do not download or build Lean.

Local real-Lean tests check the legacy compiler adapter's type boundary. The
generated repository's mandatory Linux self-check additionally exercises native
Comparator, Lean and NanoDa on a proof, disproof and mismatched theorem. macOS
does not silently fall back to unsandboxed public-proof acceptance.

New ready targets use the source-aware proposal and separate clause-level audit
contract maintained in `mathesis-papers/catalog/docs/REQUEST_CURATION.md`. The
protected maintenance planner requires the exact proposal, full source bytes,
request binding, supported independent audit and complete-clause reasoning.
Mechanical evidence checks never replace the maintainer's mathematical review.
The fixed-target registry supports bounded 32 MiB Git-blob reads; full queue
preparation uses separate digest-checked pages. `elaborate` writes a target-only
`elaboration.json` after actual pinned elaboration and the closed-Prop guard.
It issues no proof receipt, semantic admission or credit.

The `preparation-check` stdin JSON command uses `mathesis.preparation-check.v1`
with actions `request` (versioned request Markdown), `reading` (bounded bilingual
reading) and `validate` (record/proposal/audit/exact UTF-8 source map). The same
Rust validator enforces protected `preparation/<id>` admission; the producer has
no independent Python semantic evidence policy. Inputs are capped at 40 MiB,
sources at 16 documents of 2 MiB each. These are evidence/identity checks, not
mathematical equivalence or proof decisions. Supported source reviews still need
actual pinned elaboration and protected maintainer acceptance.

Native contributor and publisher commands are:

```sh
mathesis-proof-harness prepare /path/to/contribute request-563
mathesis-proof-harness publish-receipt /path/to/GITHUB_EVENT.json
mathesis-proof-harness prepare-candidate PACKET_DIR AUDIT.json CURRENT_ISSUE.json ENVIRONMENT_DIR OUTPUT_DIR
```

`prepare` preserves authored solutions and helpers and links them into the local
workspace; reruns never replace a regular edited workspace module. `publish-receipt`
uses the installed `gh` interface only from the pinned trusted workflow. It binds
workflow ID/path/event/repository, run attempt and candidate SHA, artifact digest,
bounded ZIP inventory, original contributor, complete aggregate receipt and kernel
log before merge/publication. A confirmed missing release is distinct from an
uncertain GitHub failure. Publication recovery reuses the original tag and raw
assets; existing Python-era release bodies are compared as JSON without rewriting
their bytes. Required release assets are read back; partial uploads recover only
missing original assets under the same tag and never replace differing bytes. An
interrupted draft becomes public only after complete evidence readback. Maintenance
cannot enter proof admission or receive proof credit.

`prepare-candidate` validates complete source bytes and independent supported audit,
current canonical title/body digest and exact protected environment, then stages
inputs for the existing `elaborate` command. It requires an absent output directory.
The current issue file is raw canonical GitHub JSON (`number`, `title`, `body`,
`state`); the caller obtains a fresh snapshot. The packet is never normalized or
silently repaired: author drafts with extra fields in their eventual strict Target
record still need an explicitly reviewed schema adaptation before owner admission.
The original packets and all audit/proposal digests remain available to that review.
Staging, successful compilation and supported model review confer no readiness.

The protected priority sidecar and `preparation-check` action `priority` share
[§29](../../docs/contract/29-formalization-pool.md). Existing target/registry strict
schemas and whole-record source binding hashes are unchanged. Source audits with
`disposition: revise` return `requires_source_revision`; fully rehashed source
weakening/vacuity examples remain refused because of the recorded source review,
not because a syntactic checker establishes semantic equivalence.
