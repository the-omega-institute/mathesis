# Trusted collection delivery

The production helper is native Rust in `sdk/operations/src/collection.rs`.
It reuses the API's `PreReviewedDelivery::validate` implementation and keeps the
server as publication and authorization authority. Install/build the exact
reviewed Mathesis revision; no Python helper is emitted or invoked.

```sh
cargo build --locked --release --manifest-path sdk/operations/Cargo.toml --bin mathesis-ops
sdk/operations/target/release/mathesis-ops deliver /path/to/paper-repo --dry-run
cargo test --locked --manifest-path sdk/operations/Cargo.toml collection
```

`deliver REPO` retains `--metadata`, `--pdf`, `--source-dir`, `--kind`, `--verdict`,
`--repository-url`, `--issues-url`, `--version-label`, `--changelog`, `--dry-run`,
and `--auto-previous-version`. Dry runs are offline unless predecessor lookup is
explicitly requested. Live delivery reads the existing `MATHESIS_URL` and trusted
operator `MATHESIS_TOKEN`; all redirects are refused, and POST is never blindly
retried. Exact work/version/predecessor and PDF/source bytes remain the retry
identity. ZIP_STORED output retains the legacy fixed date, mode, order and headers
so existing source SHA-256 identities do not change.

The reviewed collection workflow template is
[deliver-methodology-paper.yml](../../docs/templates/deliver-methodology-paper.yml).
It builds/tests the native helper at its existing exact reviewed helper revision.
The helper packages only explicitly staged manuscript inputs, refuses symlinks,
private/generated paths and oversized archives, and does not create account
ownership, external verification or venue acceptance.

## Collected reading guides

Set `MATHESIS_URL` for public reads. Only uploads require `MATHESIS_TOKEN` for
the owning trusted operator or an administrator. To preview, generate for review,
then deliver the reviewed JSON files, run these commands in order.

```sh
mathesis-ops explain-collected --dry-run --only a-note --only another-note:3
mathesis-ops explain-collected --out guides --limit 10
mathesis-ops explain-collected --deliver guides
```

Without `--out` or `--deliver`, the command generates and uploads each missing
guide in turn. It checks current and earlier versions, skips existing guides,
and binds each English and Simplified Chinese pair to the public source SHA-256.
Use only the manuscript, never private review material. `--out` preserves existing
`WORK-vVERSION.json` files. `--deliver` rechecks the version and digest without
calling a model. `--dry-run` lists selections without generating or uploading.

Defaults are `--codex-bin codex --model gpt-6.1-sol --effort high --timeout-secs 1200`.
Each call runs in an empty directory with a read-only sandbox. `--limit N`
counts successful deliveries, files written or dry-run selections. A failed
paper is reported, processing continues and the command exits nonzero.
A guide that names the manuscript's own authors is rejected: guides say "the
authors". Five consecutive failed requests or model runs stop the run.
`--replace` also processes versions that already have a guide; replacing
delivered text requires an administrator.
