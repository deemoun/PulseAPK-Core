# Pulse debug fixture

PulseAPK's **Device Tools** panel can control the checkpoints of this
specific debug activity. It uses a fixed, embedded Frida 17.9.5 script and
two messages, inspect and step. The script grants a step at the current
counter and acknowledges the next counter value from the activity. The
desktop checks the request ID, runtime version and PID. It stops sending
steps when disconnected. A step already granted may finish.

This is cooperative debugging of the fixture's counter. A pause stops
automatic steps. The Android UI continues to respond to taps. **Run to**
stops at the first observed value at or above the requested number.
The values shown as “previous → current” are the counter transition for
MainActivity.checkpoint. The Frida script does not evaluate user input.

## Java source breakpoints

The separate **Java breakpoints** action checks the fixture PID and live
Frida reply before attaching to ART through a temporary ADB forward.
The Rust client matches [MainActivity.java](MainActivity.java) against
the APK's method and line tables. It requests suspension of the thread
that hits the breakpoint and reads up to 32 frames. The Android UI cannot
respond while its main thread is stopped. Resume or disconnect to release it.

| Source location | Values to inspect |
| --- | --- |
| `advance:53` | `this.count` and `this.displayed` before increment |
| `checkpoint:16` | Argument `previous` and the calling `pollGate` frame’s `gate` and `line` when triggered from the desktop |
| `checkReply:63` | Runtime `reply` string and the updated activity count |

The GUI displays read-only snapshots at each stop. Only the fixture’s named
locals and two integer fields are collected. Framework frames provide
method names. String previews are limited to 120 characters. Changing the
fixture source requires matching debug metadata and source locations.


## Android 17 verification

The debug-only ARM64 APK was built from these sources with Android SDK
build-tools 36.0.0 and signed using the Rust fixture signer. The runtime
was embedded in the test APK only. The desktop build uses the selected
ADB device and the fixture's private debug mailbox. The earlier code-free
org.pulse.fixture and the previous standalone counter do not implement
this protocol. Use a fresh disposable emulator with the current debug APK.

The ignored integration test executes the same Iced update, task and view
code as the GUI. It requires a dedicated PulseTest emulator. Set
`PULSE_DEBUG_ADB` to the SDK's adb executable and `PULSE_DEBUG_SERIAL`
to the emulator serial. Run from the repository root.

```sh
cargo test --locked -p pulse-desktop fixture::tests::live -- --ignored --nocapture
cargo test --locked -p pulse-desktop debugger::tests::live -- --ignored --nocapture
```

The cold-start run on API 37 with 16 KiB pages paused at 1, stepped to 2,
ran to 5, resumed and paused at 7. Disconnect and reconnect preserved both
the value and the PID. The test uses relative targets so it also works
when the activity is already running. Do not tap the device during this test.

The debugger test enables all three breakpoints, checks the main thread
and caller locals, removes each breakpoint, and verifies that successive
hits report changing values. It also disconnects while stopped, reconnects
to the same PID and triggers a fresh hit. Run the tests sequentially.

## Smali editor runtime regression

Run from the repository root with the built ARM64 fixture, Android SDK and an
unlocked, disposable ARM64 emulator. The desktop test edits the button text and
changes the increment in `MainActivity.checkpoint` from 1 to 3. It saves through
the editor shortcut, restores a new app instance and rebuilds with native debug
signing. The test uses a temporary desktop session and the local signing identity.

```sh
cargo build --locked --release --manifest-path tools/pulse-dex/Cargo.toml
export PULSE_DEX_TOOL="$PWD/tools/pulse-dex/target/release/pulse-dex"
export PULSE_TEST_APK="$PWD/target/packages/PulseDebugFixture-arm64.apk"
export PULSE_EDIT_OUT="$(mktemp -d)"
cargo test --locked -p pulse-desktop explorer::tests::edit_restart_build -- --ignored --exact
```

With ADB on PATH, set `SERIAL` to the disposable emulator serial. Install the
original and edited builds on separate clean emulator instances if the debug
certificates differ. Run the corresponding pair of commands on each instance.

```sh
adb -s "$SERIAL" install "$PULSE_TEST_APK"
python3 scripts/test-smali-runtime.py "$SERIAL" baseline "$PULSE_TEST_APK" "$PULSE_EDIT_OUT/baseline"

edited="$PULSE_EDIT_OUT/edited_signed.apk"
adb -s "$SERIAL" install "$edited"
python3 scripts/test-smali-runtime.py "$SERIAL" edited "$edited" "$PULSE_EDIT_OUT/edited"
```

The script checks the installed APK digest, force-stops and launches only
`org.pulse.fixture` three times, and taps the button once per launch. It compares
the rendered button text, live PID and fixture step file, saving XML, PNG and JSON
evidence. The original shows **Pulse debug fixture** and 1 → 2. The edit shows
**Pulse editor test** and 3 → 6. Each new process starts with a fresh counter.

## In-place upgrade regression

The optional custom-store mode of `edit_restart_build` exercises the desktop
Settings messages, incorrect passwords, Smali editing, native signing and the
Patch APK version bump. Use only disposable fixture credentials. Start with the
environment variables from the Smali runtime regression and a fresh emulator.
The Android SDK build tools and JDK below are independent test tools.

```sh
work=$(mktemp -d)
export PULSE_FIXTURE_STORE="$work/JKS.store"
keytool -genkeypair -alias pulse-test -keystore "$PULSE_FIXTURE_STORE" -storetype JKS \
  -storepass fixture-only -keypass distinct-fixture -dname "CN=PulseAPK disposable fixture" \
  -keyalg RSA -keysize 2048 -validity 30
apksigner sign --ks "$PULSE_FIXTURE_STORE" --ks-key-alias pulse-test \
  --ks-pass pass:fixture-only --key-pass pass:distinct-fixture \
  --out "$work/base.apk" "$PULSE_TEST_APK"
export PULSE_TEST_APK="$work/base.apk" PULSE_EDIT_OUT="$work"
cargo test --locked -p pulse-desktop explorer::tests::edit_restart_build -- --ignored --exact
apksigner verify --verbose --print-certs "$work/upgrade_signed.apk"
adb -s "$SERIAL" install "$work/base.apk"
python3 scripts/test-smali-upgrade.py "$SERIAL" "$work/base.apk" "$work/upgrade_signed.apk" "$work/report"
```

For PKCS#12, repeat with a fresh workspace and emulator, `PKCS12.store`,
`-storetype PKCS12` and `fixture-only` for both passwords. The script verifies
the installed baseline, seeds unique private file and preference data, then
runs `adb install -r` and checks version 2, UID, first installation time,
data digests and behavior across three cold starts. To check rejection on
another emulator, install the original differently signed fixture, pass that
APK as the baseline and add `--expect-mismatch`. Neither path uninstalls
the fixture or clears its data.

## Folder workflow and fixture script checks

Use the original ARM64 fixture with SHA-256
`9c57f3416e642a1d030dbb04f2b026d111fe92e9624c213fa8fd90415fb2dae3`.
The baseline runs the fixed checkpoint script. Script patches add the title
callback for this exact test app. The default script mode is off.

From the repository root, set `PULSE_DEX_TOOL` and `PULSE_TEST_APK` as above.
Point `PULSE_REAL_APKS` at the folder containing `net.gsantner.markor_164.apk`,
`org.fossify.math_10.apk` and `rkr.simplekeyboard.inputmethod_150.apk`.

```sh
work=$(mktemp -d)
export PULSE_FOLDER_OUT="$work/decoded" PULSE_PATCH_OUT="$work/patches"
mkdir "$PULSE_PATCH_OUT"
cargo test --locked --release -p pulse-workflows --test roundtrip folder_emulator_builds -- --ignored --exact
cargo test --locked -p pulse-desktop fixture_script_patch -- --ignored
```

The first test edits versionCode in each decoded manifest and changes the
fixture's label and increment in Smali. It builds and signs all four apps.
Install these signed outputs from `$PULSE_FOLDER_OUT/build` on a clean,
disposable English ARM64 emulator at 720×1600 and 320 dpi. The keyboard
test enables the installed test IME without selecting it as the default.

```sh
python3 scripts/test-folder-runtime.py "$SERIAL" "$PULSE_FOLDER_OUT/build" "$work/apps"
python3 scripts/test-smali-runtime.py "$SERIAL" edited "$PULSE_FOLDER_OUT/build/PulseDebugFixture-arm64_signed.apk" "$work/edited"
```

The second test runs the desktop Patch APK messages with the built-in sample,
the attached [counter script](scripts/step-counter.js) and version-only mode.
Use the same signing identity for each output. Install each signed fixture
in turn with `adb -s "$SERIAL" install -r` and run `scripts/test-smali-runtime.py`
using the corresponding variant. Use `hello` for `hello_signed.apk`, `custom`
for `custom_signed.apk` and `baseline` for `normal_signed.apk`. Choose a new
evidence directory for each run.
