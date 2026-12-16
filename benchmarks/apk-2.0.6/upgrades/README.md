# Signing continuity on Android 17

We used the [same three pinned APKs](../full-verification.txt) and an isolated
Android 17 API 37 ARM64 emulator with 16 KiB pages. Each new APK had a higher
version code. The starting packages were local rebuilds, so the original
publishers' signing keys were never needed. No production keys were tested.

| App | Initial code | First update | Second update |
|---|---:|---:|---:|
| Markor | 164 | 165 | 166 |
| Fossify Calculator | 10 | 11 | 12 |
| Simple Keyboard | 150 | 151 | 152 |

## Native Uber compatibility

[All three apps](compatibility.txt) upgraded twice on the same disposable
Android 17 configuration. Initial installs were locally rebuilt with Apktool
and signed by Uber APK Signer 1.3.0 with its embedded debug key. Android
rejected a different local key first and retained the starting version.
The first accepted update came from a Rust run with the pinned JAR available
as a data file. The second came from a new Rust process with a nonexistent
JAR path and only the previously cached debug identity. Both runs used
an isolated HOME, no Java or Android environment variables and an empty
executable search path. Only the bundled Rust DEX helper was addressed
explicitly. Android SDK tools were used separately for verification and
emulator control.

All six updates reached the foreground and retained their UID and original
install timestamp. The full SHA-256 certificate fingerprint matched the
initial install every time. This does not establish app-specific data
integrity or compatibility with other signing keys.

To repeat, use the same ordered APKs and legacy starting builds as below.
Use an empty test profile, an absolute path to the pinned JAR and a fresh
output directory for each run. Run this after preparing the legacy inputs.

```sh
mkdir "$work/compat-home"
(
    unset ANDROID_HOME ANDROID_SDK_ROOT JAVA_HOME PULSE_FRAMEWORK_APK
    export HOME="$work/compat-home"
    PATH=/nonexistent PULSE_TEST_UBER_DEBUG="$signer" target/release/examples/upgrade_fixture "$work/compat" "$@"
    PATH=/nonexistent PULSE_TEST_UBER_DEBUG="$work/absent.jar" target/release/examples/upgrade_fixture "$work/offline" "$@"
    PATH=/nonexistent target/release/examples/upgrade_fixture "$work/local" "$@"
)
python3 scripts/test-emulator-upgrades.py "$work" "$serial" --compat
```

## Observations

- **Different keys.** Uber APK Signer 1.3.0 selected its embedded certificate
  by default. Rust selected the existing Android SDK debug keystore on this
  Mac. Every attempted replacement failed with INSTALL_FAILED_UPDATE_INCOMPATIBLE.
  The originally installed version remained available.
- **Legacy signer retained.** Signing the Rust rebuild with the same embedded
  Uber key allowed each upgrade after the failed attempt, without uninstalling.
- **Shared SDK key.** Each Apktool rebuild signed by Uber with the explicit
  SDK debug keystore upgraded to a Rust rebuild signed natively with that key.
  A subsequent Rust-to-Rust upgrade succeeded for each package.
- **Fresh profile.** A second run used an empty HOME, no SDK or Java environment
  variables, no framework archive and no executables on PATH. The native tool
  generated one debug identity for the six new APKs. SDK verification and
  16 KiB alignment checks ran separately after the builds.

Android's package UID and first-install timestamp were checked before and after
each replacement. Each accepted update had to reach the foreground. This does
not verify individual app data, backups, rotation histories or release keys.
See [existing profile results](results.txt) and [fresh profile results](clean.txt).
The logs contain shortened certificate fingerprints. The script compares the
full SHA-256 digests. Private keys and binaries are excluded.

## Reproduce locally

Use the same ordered inputs and APK tool versions as the [benchmark](../README.md).
Use a disposable empty PulseTest AVD, a developer test account with the standard
SDK debug keystore and a fresh working directory. Set ANDROID_HOME, the emulator
serial, and paths for the two test JARs. Run from the repo root on macOS with
Bash or Zsh. The emulator script disables mobile data and Wi-Fi on that AVD
and uninstalls each package it installed when its sequence finishes.

```sh
set -e
work=$(mktemp -d)
set -- "$inputs/net.gsantner.markor_164.apk" "$inputs/org.fossify.math_10.apk" "$inputs/rkr.simplekeyboard.inputmethod_150.apk"
cargo build --locked --release --manifest-path tools/pulse-dex/Cargo.toml
cargo build --locked --release --example apk_bench --example upgrade_fixture
export PULSE_DEX_TOOL="$PWD/tools/pulse-dex/target/release/pulse-dex"
PULSE_FRAMEWORK_APK="$ANDROID_HOME/platforms/android-36.1/android.jar" PULSE_BENCH_ROUNDS=0 target/release/examples/apk_bench "$jar" "$work/full" "$@"
unset PULSE_FRAMEWORK_APK
mkdir "$work/empty-home"
(
    unset ANDROID_HOME ANDROID_SDK_ROOT JAVA_HOME
    PATH=/nonexistent target/release/examples/upgrade_fixture "$work/native" "$@"
    HOME="$work/empty-home" PATH=/nonexistent target/release/examples/upgrade_fixture "$work/clean" "$@"
)
for i in 0 1 2; do
    old="$work/full/0-$i-apktool/rebuilt.apk"
    java -jar "$signer" --apks "$old" --out "$work/legacy-$i"
    java -jar "$signer" --apks "$old" --ksDebug "$HOME/.android/debug.keystore" --out "$work/sdk-$i"
    java -jar "$signer" --apks "$work/native/$i-1.apk" --out "$work/fallback-$i"
done
python3 scripts/test-emulator-upgrades.py "$work" "$serial"
python3 scripts/test-emulator-upgrades.py "$work" "$serial" --clean-only
```

The external Java and Android tools above build comparison fixtures, inspect
signatures and run the emulator. Default app operations use the Rust workflows
and bundled Rust DEX helper.
