# Trusted collection delivery

The production helper is native Rust in `sdk/catalog/src/operations/collection.rs`.
It reuses the API's `PreReviewedDelivery::validate` implementation and keeps the
server as publication and authorization authority. Install/build the exact
reviewed Mathesis revision; no Python helper is emitted or invoked.

```sh
cargo build --locked --release --manifest-path sdk/catalog/Cargo.toml --bin mathesis-ops
sdk/catalog/target/release/mathesis-ops deliver /path/to/paper-repo --dry-run
cargo test --locked --manifest-path sdk/catalog/Cargo.toml operations::collection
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
