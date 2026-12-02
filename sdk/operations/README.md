# Mathesis operations

This independently built Rust package owns trusted manuscript delivery, selected
note import, verifier pin maintenance, image receipts and scoped Web deployment.
The catalog generator in `sdk/catalog` owns public projection. It no longer
compiles these operational commands or carries their transport tests.

```
cargo build --locked --release --manifest-path sdk/operations/Cargo.toml
cargo test --locked --manifest-path sdk/operations/Cargo.toml
```

The API domain validator remains the authority for the pre-reviewed-delivery
contract. The package depends on that pure Rust contract rather than copying it.
It has no MongoDB, review worker, credential rotation or review-policy authority.
The binary name and command arguments remain `mathesis-ops`; every in-repository
workflow and delivery template uses this package's manifest and target path.

A separate Git repository is unnecessary for this local build boundary today:
API contracts and callers can move together in one reviewed commit. Catalog
publication and material authoring already live in mathesis-papers/catalog.
The verifier and proof harness already have independent build entry points.
If operations later releases to additional producers, extract this package and
a versioned delivery contract together, migrate consumers at a fixed release,
and retire this path only after their actual use is verified.
