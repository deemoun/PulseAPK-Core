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
2. If needed, **Download both JARs** fetches Apktool 3.0.2 and Uber APK Signer
   1.3.0 from their upstream GitHub releases. Each download must match its
   pinned SHA-256 before installation. This changes both paths in the form.
   Use **Check tools**, then **Save settings** to retain your preferences.
3. Pick an APK you own and an existing destination in Decompile. On success
   the Build APK form receives the project path. Build populates Sign APK
   with the unsigned output. Signing uses the tool's default debug key for
   testing. Each operation gets its own output directory. Apktool may write
   intermediate files inside the project. Keep the destination outside it.
4. Enable Device Tools to list connected devices. Copy log copies the current
   console tail, which may contain local paths and device identifiers.

The preview reads its own settings first, then per-user PulseAPK settings,
then settings beside the executable. Preview writes go under
`PulseAPK/rust-preview` inside the user's local data directory. Original
settings are left in place. The preview stores English UI text only and
retains other saved language preferences for future support.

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

Analysis, report export, patching, additional device operations, localization,
About, production packaging and signed releases remain in the existing app.
The CI matrix builds and tests the Rust workspace separately from .NET.
