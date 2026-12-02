#!/bin/sh
# Install the pinned Rust checker as described in README.md first.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
exec "${MATHESIS_PROOF_HARNESS:-mathesis-proof-harness}" prepare "$root" "$@"
