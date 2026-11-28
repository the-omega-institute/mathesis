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
