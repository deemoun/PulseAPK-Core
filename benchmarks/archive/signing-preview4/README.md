# Preview 4 signing and alignment

Median wall time in milliseconds for the same unsigned APKs as the Preview 3 benchmark. The first pair of columns uses the same Android SDK debug certificate. The second pair uses the default settings of each backend, which produced different certificates on this machine.

| Fixture | Java shared key | Rust shared key | Speedup | Java default | Rust default |
|---|---:|---:|---:|---:|---:|
| 0 · Small (6,010 bytes) | 335.51 | 9.69 | 34.6× | 299.62 | 9.82 |
| 1 · Medium (4,309,574 bytes) | 353.78 | 15.33 | 23.1× | 320.98 | 15.44 |
| 2 · Large (25,624,994 bytes) | 433.78 | 28.91 | 15.0× | 400.60 | 28.69 |

Apple M5, 16 GiB, macOS 27.2.1, Rust 1.99.1 release build, Temurin 21.0.13.1, Uber APK Signer 1.3.0. These synthetic APKs contain 10, 300 and 1,500 classes respectively. Assets account for much of the larger files. Results cover signing and alignment only. They do not measure decode, rebuild, app startup, first-time key generation or installation.

Each run rotates fixture order and alternates backend order. Round zero warms up both paths. Medians use the next ten samples per backend per APK. Time includes loading the key, alignment, signing, internal checks and output. Rust runs inside the application process on a blocking worker. Java starts a JVM for each invocation as in the app. The shared-key run explicitly adds --ksDebug to the Java command. Output collection and independent verification happen outside the timer.

[Matched samples](matched.csv) and [default samples](defaults.csv) include warmups. Android SDK Build Tools 36.0.0 checked all 132 outputs with apksigner (v2 and v3) and zipalign (-c -P 16 4). The verifier also compared the uncompressed contents of every entry outside META-INF by SHA-256. Input hashes, timing ranges and certificate fingerprints are in the [matched](matched-verification.txt) and [default](default-verification.txt) logs.

## Reproduce from the repository root

Use the local Preview 3 kit, or supply three unsigned test APKs in the same order. For the matched comparison, Rust must be using the existing Android SDK debug keystore. A previously generated PulseAPK PEM takes priority. The verifier checks certificate equality.

```sh
set -e
work=$(mktemp -d)
unzip -q artifacts/benchmark-preview3/benchmark-kit.zip 'inputs/*/input.apk' -d "$work"
set -- "$work/inputs/small/input.apk" "$work/inputs/medium/input.apk" "$work/inputs/large/input.apk"
jar="$HOME/Library/Application Support/PulseAPK/tools/ubersigner.jar"
tools="$ANDROID_HOME/build-tools/36.0.0"
cargo build --release --locked --example sign_bench
bench=target/release/examples/sign_bench
unset PULSE_BENCH_DEBUG_KEYSTORE
"$bench" "$jar" "$work/defaults" "$@" > "$work/defaults.csv"
python3 scripts/verify-sign-bench.py "$tools" "$work/defaults" "$work/defaults.csv" "$@"
PULSE_BENCH_DEBUG_KEYSTORE="$HOME/.android/debug.keystore" "$bench" "$jar" "$work/matched" "$@" > "$work/matched.csv"
python3 scripts/verify-sign-bench.py "$tools" "$work/matched" "$work/matched.csv" "$@" --matched
```
