#!/bin/sh
# Build the Rust desktop and its matching Smali helper. Run from any directory.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
cargo build --manifest-path "$root/tools/pulse-dex/Cargo.toml" --target-dir "$root/tools/pulse-dex/target" --locked --release
export PULSE_DEX_TOOL="$root/tools/pulse-dex/target/release/pulse-dex"
exec cargo run --manifest-path "$root/Cargo.toml" --locked --release -p pulse-desktop -- "$@"
