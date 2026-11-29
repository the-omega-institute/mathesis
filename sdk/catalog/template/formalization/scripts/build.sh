#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
exec cargo run --locked --manifest-path "$root/tools/projection/Cargo.toml" -- build "$root" "$@"
