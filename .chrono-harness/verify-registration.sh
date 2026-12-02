#!/bin/sh
# Delegate the candidate registration and native judge checks to Mathesis operations.
set -eu
cd "$(git rev-parse --show-toplevel)"
exec rustup run 1.95.0 cargo run --locked --manifest-path sdk/operations/Cargo.toml \
    --target-dir "${CARGO_TARGET_DIR:-.chrono-harness/state/cargo-target}" -- verify-registration "$@"
