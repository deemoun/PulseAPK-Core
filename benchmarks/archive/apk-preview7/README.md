# Preview 7 real-world APK benchmarks

These are F-Droid release APKs. All operations were local and offline after
download. The apps were never installed or executed. Use the exact SHA-256
digests in the verification logs if F-Droid moves an APK to its archive.

| Index | Source | Version | Bytes | Resource IDs | Compiled XML documents |
|---|---|---|---:|---:|---:|
| 0 | [Markor](https://f-droid.org/en/packages/net.gsantner.markor/) | 2026.10.0 (164) | 11,849,016 | 7,484 | 987 |
| 1 | [Fossify Calculator Beta](https://f-droid.org/en/packages/org.fossify.math/) | 1.4.0 (10) | 7,047,681 | 7,263 | 773 |
| 2 | [Simple Keyboard](https://f-droid.org/en/packages/rkr.simplekeyboard.inputmethod/) | 6.9 (150) | 666,818 | 815 | 487 |

## Full workflow

Median milliseconds over four timed pairs after a warmup pair. Each backend
disassembled the DEX files, decoded resources and XML, assembled the Smali and
rebuilt the APK with signing disabled. [Raw timings](full.csv) and
[verification](full-verification.txt) include warmups.

| App | Apktool decode | Rust decode | Speedup | Apktool build | Rust build | Speedup |
|---|---:|---:|---:|---:|---:|---:|
| Markor | 2,408.02 | 1,883.82 | 1.28× | 4,702.12 | 3,225.54 | 1.46× |
| Fossify Calculator | 1,764.92 | 893.09 | 1.98× | 2,468.33 | 1,399.48 | 1.76× |
| Simple Keyboard | 623.26 | 85.76 | 7.27× | 564.39 | 149.66 | 3.77× |

## Resource workflow

Median milliseconds over ten timed pairs after a warmup pair. Source decoding
was off in both paths (Apktool -s). Both preserved the input DEX bytes.
[Raw timings](resources.csv) and [verification](resources-verification.txt).

| App | Apktool decode | Rust decode | Speedup | Apktool build | Rust build | Speedup |
|---|---:|---:|---:|---:|---:|---:|
| Markor | 1,394.74 | 156.83 | 8.89× | 1,889.44 | 352.98 | 5.35× |
| Fossify Calculator | 1,394.85 | 118.23 | 11.80× | 1,290.79 | 234.14 | 5.51× |
| Simple Keyboard | 487.77 | 34.34 | 14.20× | 560.46 | 81.50 | 6.88× |

## Method and limitations

Apple M5, 16 GiB, macOS 27.2.1. Rust 1.99.1 release mode with the optional
pulse-dex CLI. Apktool 3.0.2 on Temurin 21.0.13.1 using its normal framework
cache. Each Rust build loaded the SDK android-36.1 framework table. Backend
order alternated, app order rotated, and each build consumed a fresh decode.
The timer includes invoked tool startup and output writes. It excludes
desktop startup, downloading, signing, verification and installation.

The [checker](../../../scripts/verify-real-apks.py) verifies pinned input hashes
and SDK signatures. The SDK reported 87 warnings for Markor about META-INF
entries outside legacy JAR signature coverage. All three input signatures
verified. The checker compares ZIP integrity, package metadata with icon paths
normalized, DEX and asset content, resource names and IDs, and parsed XML
element structure, attribute IDs, types and values by resource ID and qualifier.
It ignores namespace prefixes, line numbers, binary string pool ordering and
raw spelling of typed attributes. Rust outputs also passed SDK alignment checks
and matched the entire original aapt2 resource dump. Apktool changes file paths,
PUBLIC flags and some map ordering, so its complete dumps differ.

In full mode DEX checks cover checksums and declared class, method and field
signatures. They do not establish identical instruction semantics, annotations,
debug metadata or behavior on a device. This small sample does not establish
compatibility with all apps, OEM frameworks or split APKs.

## Reproduce

Run from the repository root on a Mac with the Android SDK, Java and Apktool.
Keep app order fixed. Allow several GiB of temporary disk space.

```sh
set -e
work=$(mktemp -d)
set -- "$work/net.gsantner.markor_164.apk" "$work/org.fossify.math_10.apk" "$work/rkr.simplekeyboard.inputmethod_150.apk"
for file in "$@"; do
    curl --fail --location "https://f-droid.org/repo/$(basename "$file")" -o "$file"
done
jar="$HOME/Library/Application Support/PulseAPK/tools/apktool.jar"
tools="$ANDROID_HOME/build-tools/36.0.0"
export PULSE_FRAMEWORK_APK="$ANDROID_HOME/platforms/android-36.1/android.jar"
export PULSE_DEX_TOOL="$PWD/tools/pulse-dex/target/release/pulse-dex"
cargo build --locked --release --manifest-path tools/pulse-dex/Cargo.toml
cargo build --locked --release --example apk_bench
bench=target/release/examples/apk_bench
unset PULSE_BENCH_RESOURCES PULSE_BENCH_ROUNDS
PULSE_BENCH_RESOURCES=1 "$bench" "$jar" "$work/resources" "$@" > "$work/resources.csv"
PULSE_BENCH_ROUNDS=4 "$bench" "$jar" "$work/full" "$@" > "$work/full.csv"
for mode in resources full; do
    python3 scripts/verify-real-apks.py "$tools" "$work/$mode" "$work/$mode.csv" "$@"
done
```
