# PulseAPK desktop release checks

## Build packages or prepare a draft

In GitHub Actions, choose a manual workflow and select **Run workflow**.

- **Rust desktop** includes Java and Android SDK integration checks with generated APKs.
- **Rust-desktop-no-emulator** skips Java, Android SDK setup and APK integration
  checks. It keeps formatting, Clippy, Rust tests, package and checksum checks,
  and a build and index test using embedded PulseDEX.

Neither workflow starts an emulator. Both build the same four packages
and offer the same draft release options.

Both Linux packages build on native runners in Debian 12 containers. CI checks
the executable architectures and glibc requirements, launches the desktop on
a virtual display and exercises the packaged DEX engine. Linux ARM64 uses the
SDK-free package check in both workflows. The full workflow runs Android SDK
integration checks on Linux x64, Windows and macOS.

Select the branch to build. Leave the version blank to use
the root Cargo workspace version, or enter a numeric version such as
`3.3.1` without the `v` prefix. The override updates the app and packages
only in the runner checkout. It does not commit a version bump.

By default the workflow uploads verified packages and checksums to the run.
Select **Create draft release after all builds pass** to also create an
unpublished GitHub release targeting the selected commit. The workflow
checks all four packages against their SHA-256 files and refuses an existing
tag or release for the same version. It attaches the Windows x64 ZIP,
Linux x64 and ARM64 AppImages, macOS ARM64 ZIP, corresponding source archive and five individual checksums.

For GPL-3.0-only desktop releases, distribute the matching source archive
alongside the binaries. The draft job runs `python3 scripts/package-rust-source.py`
after applying the same version override as the binaries. It collects the
workspace, resources, build scripts, license notices and locked Cargo sources.
It also includes the tracked release notes, screenshots and benchmark archive linked from the guides.
Check the [3.3.1 release notes](RELEASE_NOTES_3.3.1.md) against the intended tag before copying them into the draft.
Unpack the source archive and run `cargo build --release --offline --locked -p pulse-desktop`
with the platform build prerequisites installed. Keep LICENSE-APACHE and NOTICE
for the original Apache-licensed work.

Review the generated notes and assets under **Releases** before publishing
manually.

To increment the patch version in the repository, run **Bump patch version**
on the desired base branch. It opens a pull request with changes to the workspace
version in `Cargo.toml` and the workspace entries in `Cargo.lock`. It does not
publish a release.

## 3.3.1 regression checks

Run `cargo test --workspace --locked` to exercise profile and session recovery from the 3.3.0 fixtures. On a fresh profile, check that the engine labels follow the decoded folder and signing preference independently. Check elapsed time after completion and cancellation.

For the full F-Droid round trip, set `PULSE_FDROID_APK` to the local F-Droid 2.0.3 APK and run `cargo test --workspace --locked fdroid -- --ignored`. On Windows also open the APK in Resource Explorer and verify the rebuilt ZIP preserves the original Kotlin module names.

## Java dependency plan

Rust is the default for decode, rebuild, alignment and debug signing. A
fresh install requires no JVM, SDK, ADB or JAR for those operations. Existing
profiles keep their paths and key files. Only explicit UseApktool, UseUberSigner
and UseAdb preferences turn on external tools. PulseDEX is linked into the desktop.

The [upgrade test](benchmarks/archive/apk-2.0.6/upgrades/README.md) showed why the
legacy signer remains available. The local SDK debug certificate differed
from the embedded Uber certificate. All three apps could upgrade between
engines when both used the same key. Selecting the wrong key failed safely.

| Dependency | Current use | Proposed removal gate |
|---|---|---|
| Uber APK Signer | Optional compatibility path. Native debug signing and alignment are already the defaults. | Verify certificate continuity for existing installs, including upgrades signed with previously used keys. Validate supported signing schemes and alignment independently on the Android versions we support. Provide a migration path for users whose signer identity cannot yet be loaded. |
| Apktool | Optional decode and required for existing apktool.yml projects. In-App folders keep their engine even after switching the decode preference. | Test the embedded engine on every platform. Verify edited manifests, resources, complex XML, framework references, multi-DEX, exceptions, annotations and debug metadata on a broader corpus. Exercise original and edited builds on multiple API levels, page sizes and hardware. Provide a supported workflow for old projects before removing compatibility. |
| Java launcher and JAR downloads | Only used by compatible external engines. | Remove from runtime settings, downloads, checks and command construction after both compatibility paths retire. Keep independent reference tools in development and CI. |
| SDK android.jar resource archive | Optional source for resolving Android framework attributes. | Use the existing framework-res.apk option and validate framework coverage on supported API levels. Removing the JVM does not require removing this data archive. |

Keep both external engines opt-in. The native signer now supports the
[shared Uber 1.3.0 debug identity](RUST_DESKTOP.md#updating-apps-previously-signed-with-ubers-debug-key)
after a verified one-time import. Before removing the Java signer, validate
other supported signing identities and Android versions. Before deleting
Apktool, document migration for edited legacy projects. Re-decoding an original
APK with Rust creates a new project and does not transfer existing edits.

## Local Explore Code checks

Run `cargo test --locked -p pulse-desktop` for layout, theme contrast,
draft recovery and malformed archive tests. Two additional tests use local
APKs without modifying them. Use APKs containing a MainActivity for the
frame test and different multidex APKs for the repeated-open test.

```sh
PULSE_TEST_APK=/path/to/Calculator.apk cargo test --release --locked -p pulse-desktop render_minimap_frames -- --ignored --nocapture
PULSE_STRESS_APKS=/path/to/a.apk:/path/to/b.apk:/path/to/c.apk cargo test --release --locked -p pulse-desktop repeated_apk_switch -- --ignored --nocapture
```

Use the system path separator for the list (semicolon on Windows). The
frame test times layout and draw command generation without window
presentation. The repeated-open test checks that previous indexes are
released and logs process RSS on Unix. Neither substitutes for testing
the packaged UI on each supported OS.

## Evidence and outstanding release work

- [Local performance and Android emulator results](benchmarks/archive/apk-2.0.6/README.md)
  cover three apps on one ARM64 emulator. SDK signing isolated rebuild behavior.
  Separate tests exercised the packaged helper and a native signed fixture
  with Java off PATH. These do not establish upgrade compatibility.
- The macOS arm64 build uses ad-hoc signing. Verify the intended distribution
  identity, sign and notarize before public distribution. The app uses the
  original bundle identifier and name, so test it from an isolated location.
- Build and launch the Linux and Windows packages on their target runners.
  Check the embedded DEX self-test, license files and matching source archive.
- Check upgrades from existing settings, saved tool paths and debug keys.
  Test localization, accessibility, small screens and right-to-left layouts.
  Review the [remaining parity limits](RUST_DESKTOP.md#parity-limits).
