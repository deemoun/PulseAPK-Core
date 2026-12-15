# PulseAPK desktop release checks

The working version is 2.0.6, chosen after the local v2.0.5 tag. This does
not reserve or publish a version. The root Cargo workspace version drives
the sidebar, About, package filenames and macOS metadata. Confirm the next
unused version against the release repository before tagging. The C# build
and publication workflow remain independent.

## Java dependency plan

Rust is the default for decode, rebuild, alignment and debug signing. A
fresh install requires no JVM, SDK, ADB or JAR for those operations. Existing
profiles keep their paths and key files. Only explicit UseApktool, UseUberSigner
and UseAdb preferences turn on external tools. The helper ships by default.

The [upgrade test](benchmarks/apk-2.0.6/upgrades/README.md) showed why the
legacy signer remains available. The local SDK debug certificate differed
from the embedded Uber certificate. All three apps could upgrade between
engines when both used the same key. Selecting the wrong key failed safely.

| Dependency | Current use | Proposed removal gate |
|---|---|---|
| Uber APK Signer | Optional compatibility path. Native debug signing and alignment are already the defaults. | Verify certificate continuity for existing installs, including upgrades signed with previously used keys. Validate supported signing schemes and alignment independently on the Android versions we support. Provide a migration path for users whose signer identity cannot yet be loaded. |
| Apktool | Optional decode and required for existing apktool.yml projects. Native projects use pulse-project.json even after switching the decode preference. | Ship and test pulse-dex on every platform. Verify edited manifests, resources, complex XML, framework references, multi-DEX, exceptions, annotations and debug metadata on a broader corpus. Exercise original and edited builds on multiple API levels, page sizes and hardware. Provide a supported workflow for old projects before removing compatibility. |
| Java launcher and JAR downloads | Only used by compatible external engines. | Remove from runtime settings, downloads, checks and command construction after both compatibility paths retire. Keep independent reference tools in development and CI. |
| SDK android.jar resource archive | Optional source for resolving Android framework attributes. | Use the existing framework-res.apk option and validate framework coverage on supported API levels. Removing the JVM does not require removing this data archive. |

Keep both external engines opt-in. The native signer now supports the
[shared Uber 1.3.0 debug identity](RUST_DESKTOP.md#updating-apps-previously-signed-with-ubers-debug-key)
after a verified one-time import. Before removing the Java signer, validate
other supported signing identities and Android versions. Before deleting
Apktool, document migration for edited legacy projects. Re-decoding an original
APK with Rust creates a new project and does not transfer existing edits.

## Evidence and outstanding release work

- [Local performance and Android emulator results](benchmarks/apk-2.0.6/README.md)
  cover three apps on one ARM64 emulator. SDK signing isolated rebuild behavior.
  Separate tests exercised the packaged helper and a native signed fixture
  with Java off PATH. These do not establish upgrade compatibility.
- The macOS arm64 build uses ad-hoc signing. Verify the intended distribution
  identity, sign and notarize before public distribution. The app uses the
  original bundle identifier and name, so test it from an isolated location.
- Build and launch the Linux and Windows packages on their target runners.
  Their bundled helper layouts have only been checked with fixture files
  on this host. Confirm the helper, its sources and licenses are present for
  distributions offering native Smali support.
- Check upgrades from existing settings, saved tool paths and debug keys.
  Test localization, accessibility, small screens and right-to-left layouts.
  Review the [remaining parity limits](RUST_DESKTOP.md#parity-limits).
- The existing draft-release workflow still builds the C# app. Validate the
  Rust artifacts separately before changing what gets published.
