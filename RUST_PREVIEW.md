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
2. If needed, **Download JARs** fetches Apktool 3.0.2 and Uber APK Signer
   1.3.0 from their upstream GitHub releases. Each download must match its
   pinned SHA-256 before installation. This changes both paths in the form.
   Use **Check tools**, then **Save** to retain your preferences.
3. Pick an APK you own and an existing destination in Decompile. On success
   the Build APK form receives the project path. Build populates Sign APK
   with the unsigned output. Signing uses the tool's default debug key for
   testing. Each operation gets its own output directory. Apktool may write
   intermediate files inside the project. Keep the destination outside it.
4. Enable Device Tools and refresh the device list. Choose an online device
   to display its model, Android version, SDK and CPU ABI. Offline and
   unauthorized devices stay in the console. Copy copies the filtered console
   tail, which can contain paths and device identifiers.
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

**Check resources** compares string keys in Android values directories.
It reports duplicate keys, invalid XML and potential translation fallbacks.
Each configuration is compared separately against the default values.
This does not simulate Android's full resource resolution. Unreadable files
and XML files larger than 8 MiB mark the review partial.

**Open JSON** loads existing PulseAPK reports up to 32 MiB. Search the
findings and use the paging controls to review 40 rows at a time. JSON and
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
# Optional network test, downloads to a temporary directory
cargo test -p pulse-platform tools::tests::downloads -- --ignored
# Optional local test, requires Java, both tools and an owned APK
PULSE_TEST_APK=/absolute/path/to/fixture.apk cargo test -p pulse-workflows --test roundtrip -- --ignored
```

## Remaining work

See [the migration plan](RUST_MIGRATION.md). The current dependency direction
is desktop → workflows → platform → core. Workflows call the platform runner
directly during this preview. The console is bounded and may skip output under
load. Cancellation targets the immediate tool process. Full process-tree
cleanup and interrupted-exit recovery still need cross-platform tests.

The resource checker and report viewer cover only part of the original
Analyser. The preview excludes Smali scanning and runtime injection.
Additional device operations, accessibility checks, full translation coverage,
production signing and notarization are outstanding. The .NET app remains
the stable release.
