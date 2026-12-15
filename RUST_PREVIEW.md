# PulseAPK Rust preview

On branch `codex/rust-gui-migration`, run from the repository root with a
recent stable Rust toolchain and a desktop session.

```sh
cargo run --locked -p pulse-desktop
```

The Iced desktop uses Tokio to run external tools. It has no .NET dependency.
Java is required for JARs. ADB is optional. Linux build dependencies are
listed in [.github/workflows/rust-preview.yml](.github/workflows/rust-preview.yml).

## First run

1. Open Settings. Review the paths imported from PulseAPK before running any
   tools. Choose trusted files or leave fields blank for commands on PATH
   (`java`, `apktool`, `uber-apk-signer`, `adb`). The preview also looks for
   cached JARs and Android SDK platform-tools.
2. Use **Get ApkTool** or **Get Ubersigner** to fetch Apktool 3.0.2 or
   Uber APK Signer 1.3.0 individually. Each JAR must match the pinned SHA-256
   before installation or reuse. The other tool path stays unchanged. Use
   **Check tools**, then **Save** to retain your preferences.
3. Select an APK you own and an output folder in Decompile. Optionally extract
   beside the APK. Each decode uses a separate subfolder. On success, Build APK
   receives the project path. Choose a destination outside the project and an
   APK name. With **Sign APK** enabled by default, building `demo.apk` also
   creates `demo_signed.apk` using the signer's default debug key. Existing
   outputs are never replaced. If signing fails, the unsigned file remains
   available to retry in the standalone Sign APK screen. Apktool may write
   intermediate files inside the project. **Open** reveals the output folder.
4. Enable Device Tools and refresh the device list. Choose an online device
   to display its model, Android version, SDK and CPU ABI. **Screenshot** asks
   for a new PNG path before capturing the selected screen once. It saves
   directly to the computer. Offline and unauthorized devices stay in the
   console. Copy copies the filtered console tail, which can contain local
   paths and device identifiers.
5. Drop an APK on Decompile or Sign APK, or drop a project directory on
   Build APK or APK Analyser. Decode Resources and Decode Sources default
   to enabled. Keep resources enabled for resource review.

The preview reads its own settings first, then per-user PulseAPK settings,
then settings beside the executable. Preview writes go under
`PulseAPK/rust-preview` inside the user's local data directory. Original
settings are left in place. Settings offers all nine languages from the existing
resource catalogs. The Rust build embeds the catalogs directly. Some status
messages, errors, report text and upstream tool output remain in English.

## APK Analyser

**Project structure** reads a decoded manifest and summarizes Smali files,
classes and methods across multiple DEX folders. It checks class counts and
method boundaries, skips links and optionally excludes library folders from
the bundled path list. The checker does not interpret bytecode. It omits
source lines from the report and counts unreadable files, including Smali
files larger than 16 MiB. SDK fields can be absent from decoded manifests.

**Check resources** compares string keys in Android values directories.
It reports duplicate keys, invalid XML and potential translation fallbacks.
Each configuration is compared separately against the default values.
This does not simulate Android's full resource resolution. Unreadable files
and XML files larger than 8 MiB mark the review partial.

**Open JSON** loads existing PulseAPK reports up to 32 MiB. Filter by severity, category or text, then use the paging controls to review 40 rows at a time. JSON and
TXT export write the complete report to a new file, regardless of the filter.
Imported evidence is discarded. Credential evidence is marked as masked.
Review free-form descriptions and project paths before sharing.

## Preview packages

Run `python3 scripts/package-rust-preview.py` on the target host with stable
Rust and Python 3. Linux requires appimagetool. The script writes a Windows
x64 EXE, Linux x64 AppImage or Apple Silicon app ZIP plus a SHA-256 checksum
under `target/preview/`. The macOS build uses ad-hoc signing for local tests.
The separate preview workflow uploads artifacts to the CI run only.
It does not publish releases or change the .NET release jobs.

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
# CI-style local test, downloads verified JARs and generates a code-free APK
# Requires Java, ANDROID_HOME, Android platform 35 and build-tools 35.0.0
python3 scripts/test-rust-android.py
# Set PULSE_ANDROID_PLATFORM and PULSE_BUILD_TOOLS to use another installed SDK
# Optional network test, downloads to a temporary directory
cargo test -p pulse-platform tools::tests::downloads -- --ignored
# Optional local test, requires Java, both tools and an owned APK
PULSE_TEST_APK=/absolute/path/to/fixture.apk cargo test -p pulse-workflows --test roundtrip -- --ignored
```

## Remaining work

See [the migration plan](RUST_MIGRATION.md). The current dependency direction
is desktop → workflows → platform → core. Workflows call the platform runner
directly during this preview. The console is bounded and may skip output under
load. Cancellation requests termination of the launched tool group on Unix
and uses the child process tree on Windows. Detached processes, abrupt
termination and cleanup on all target platforms still need testing.

## Parity limits

| Area | Remaining differences |
| --- | --- |
| Build and decode | Existing outputs require a new name. The legacy manifest and AAPT2 switches are absent from the pinned Apktool 3.0.2 help. |
| Analyser and patching | Project structure checks and report review only. No Smali security rules, binary patching or runtime injection. |
| Device Tools | Device selection, basic information and screenshots are available. App management, recording and command consoles are absent. |
| Desktop | Some English messages remain. Accessibility and full right-to-left behavior need further verification. |
| Distribution | Local macOS ad-hoc signing only. Verify Linux and Windows packages on native runners before release. Production signing and notarization remain with the stable app. |

The .NET app remains the stable release.
