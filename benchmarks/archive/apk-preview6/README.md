# Preview 6 native resource compiler benchmark

The Rust backend regenerated the entire resource table from project sources
on every build. All 33 native projects had the expected XML declarations and
no retained `resources.arsc`. The previous preview preserved the original table
when values were unchanged.

## Median elapsed milliseconds

| APK | Classes | Strings | Apktool decode | Rust decode | Speedup | Apktool build | Rust build | Speedup |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Small (6,010 bytes) | 10 | 50 | 363.70 | 3.44 | 105.9× | 321.53 | 3.39 | 94.8× |
| Medium (4,309,574 bytes) | 300 | 1,200 | 384.30 | 27.06 | 14.2× | 317.34 | 27.45 | 11.6× |
| Large (25,624,994 bytes) | 1,500 | 4,500 | 444.64 | 129.34 | 3.4× | 585.52 | 133.41 | 4.4× |

Apple M5, 16 GiB, macOS 27.2.1, Rust 1.99.1 release mode, pulse-dex
with smali 0.7.0, Apktool 3.0.2, Temurin 21.0.13.1. The [samples](runs.csv)
include one warmup pair (round 0) and ten timed pairs per fixture. Fixture
order rotates and the starting backend alternates. Each unsigned build used
a fresh decode with both resources and sources enabled. Both paths include
their subprocess startup costs. Timers exclude desktop startup, signing and
external verification.

The [verification log](verification.txt) includes matching input hashes from
[Preview 5](../apk-preview5/verification.txt). SDK Build Tools 36.0.0 compared all
66 outputs against their inputs using aapt2 badging and resource dumps,
dexdump disassembly, ZIP integrity and asset hashes. Comparison excludes
absolute code offsets and differences in the PUBLIC flag emitted by Apktool.
The verifier also checked native alignment, DEX versions, and exported XML
names and text.

The larger two inputs are asset-heavy. All three have simple string tables.
The speedups include JVM startup and will vary with real app complexity.
The [separate SDK test](../../../scripts/test-rust-resources.py) exercised
standard, sparse and compact input encodings, localized and qualified values,
arrays, plurals, styled text, style inheritance, attributes, XML layouts,
references, changes to shared text and new IDs. It compares unedited SDK
dumps and checks edits separately. The resource compiler writes dense entry
offsets, so rebuilt file sizes can differ. No device installation was tested.

## Reproduce from the repository root

Set ANDROID_HOME and use the original local Preview 3 fixture kit.

```sh
set -e
work=$(mktemp -d)
unzip -q artifacts/benchmark-preview3/benchmark-kit.zip 'inputs/*/input.apk' -d "$work"
set -- "$work/inputs/small/input.apk" "$work/inputs/medium/input.apk" "$work/inputs/large/input.apk"
jar="$HOME/Library/Application Support/PulseAPK/tools/apktool.jar"
cargo build --locked --release --manifest-path tools/pulse-dex/Cargo.toml
export PULSE_DEX_TOOL="$PWD/tools/pulse-dex/target/release/pulse-dex"
cargo build --release --locked --example apk_bench
target/release/examples/apk_bench "$jar" "$work/results" "$@" > "$work/runs.csv"
python3 scripts/verify-apk-bench.py --compiled "$ANDROID_HOME/build-tools/36.0.0" "$work/results" "$work/runs.csv" "$@"
PULSE_BUILD_TOOLS=36.0.0 PULSE_ANDROID_PLATFORM=android-36.1 python3 scripts/test-rust-resources.py
export PULSE_TEST_APK="$1" PULSE_TEST_SIGNED="$work/edited-unsigned.apk"
cargo test --locked -p pulse-platform native_edit -- --ignored
cargo test --locked -p pulse-workflows --test roundtrip native_signed_roundtrip -- --ignored
```
