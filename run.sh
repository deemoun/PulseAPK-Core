#!/bin/sh
# Build the Rust desktop and its matching Smali helper. Run from any directory.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
if [ "$(uname -s)" = Darwin ]; then
    exec python3 "$root/scripts/package-rust.py" --run "$@"
fi
exec cargo run --manifest-path "$root/Cargo.toml" --locked --release -p pulse-desktop -- "$@"
