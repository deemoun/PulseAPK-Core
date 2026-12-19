# Preview 5 native decode and rebuild

Median wall time in milliseconds on Apple M5, 16 GiB, macOS 27.2.1.
Rust 1.99.1 release build with the separate pulse-dex executable and smali 0.7.0.
Apktool 3.0.2 ran under Temurin 21.0.13.1. Each phase includes process startup
for its own tools. The Rust app stays open between jobs.

| APK | Classes | Strings | Apktool decode | Rust decode | Speedup | Apktool build | Rust build | Speedup |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Small (6,010 bytes) | 10 | 50 | 360.34 | 3.32 | 108.4× | 338.11 | 3.27 | 103.5× |
| Medium (4,309,574 bytes) | 300 | 1,200 | 388.33 | 26.04 | 14.9× | 333.28 | 25.83 | 12.9× |
| Large (25,624,994 bytes) | 1,500 | 4,500 | 428.76 | 119.61 | 3.6× | 577.46 | 125.90 | 4.6× |

[Raw timings](runs.csv) include one warmup pair per APK in round zero and
ten timed pairs. Fixture order rotates and backend order alternates.
Each unsigned build uses a fresh decoded project. The clock excludes
desktop startup, signing, and independent verification.

Both paths disassemble and reassemble all classes and decode the manifest.
Rust emits editable JSON for simple default strings and preserves the original
resource table for unchanged values. Apktool decodes resource definitions
and runs its resource compiler. The difference in work and JVM startup both
contribute to these results. Large assets dominate the two bigger synthetic
APKs. These numbers cannot predict speed or compatibility for general apps.

The [verification log](verification.txt) records SHA-256 identities matching
the Preview 4 signing inputs. SDK Build Tools 36.0.0 checked all 66 rebuilt APKs
including warmups. The verifier compares aapt2 badging, resource IDs, names
and values (ignoring Apktool's added PUBLIC flag), asset hashes, ZIP integrity,
and dexdump class metadata and instructions after removing file offsets.
It also checks native DEX versions and alignment. No device installation was tested.

Separate tests edited the package, a Unicode label and a method constant,
then decoded the result again. A second test exercised automatic signing and
re-decoding with no Java on PATH.

## Reproduce

Run from the repository root using the local Preview 3 benchmark kit.
Supply the original APK paths in small, medium, large order if already extracted.
The verification script targets these fixtures specifically.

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
python3 scripts/verify-apk-bench.py "$ANDROID_HOME/build-tools/36.0.0" "$work/results" "$work/runs.csv" "$@"
export PULSE_TEST_APK="$1" PULSE_TEST_SIGNED="$work/edited-unsigned.apk"
cargo test --locked -p pulse-platform native_edit -- --ignored
cargo test --locked -p pulse-workflows --test roundtrip native_signed_roundtrip -- --ignored
```
