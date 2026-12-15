# PulseAPK desktop release checks

The working version is 2.0.6, chosen after the local v2.0.5 tag. This does
not reserve or publish a version. The root Cargo workspace version drives
the sidebar, About, package filenames and macOS metadata. Confirm the next
unused version against the release repository before tagging. The C# build
and publication workflow remain independent.

## Java dependency plan

The installed Rust app can run without a JVM when both native options are
selected and the project is native. Enable **Native Rust** and **Native Rust
signing and alignment** in Settings, then Save. Source decoding also requires
the optional pulse-dex executable. Select Check tools to check the chosen
engines. For Android framework names and attributes, configure a compatible
framework resource table as described in the [desktop guide](RUST_DESKTOP.md).
An SDK android.jar used as a data archive is read directly without a JVM.

| Dependency | Current use | Proposed removal gate |
|---|---|---|
| Uber APK Signer | Optional compatibility path. Native debug signing and alignment are already the defaults. | Verify certificate continuity for existing installs, including upgrades signed with previously used keys. Validate supported signing schemes and alignment independently on the Android versions we support. Provide a migration path for users whose signer identity cannot yet be loaded. |
| Apktool | Default decode and rebuild of existing apktool.yml projects. Native projects use pulse-project.json even after switching the decode preference. | Ship and test pulse-dex on every platform. Verify edited manifests, resources, complex XML, framework references, multi-DEX, exceptions, annotations and debug metadata on a broader corpus. Exercise original and edited builds on multiple API levels, page sizes and hardware. Provide a supported workflow for old projects before removing compatibility. |
| Java launcher and JAR downloads | Only used by compatible external engines. | Remove from runtime settings, downloads, checks and command construction after both compatibility paths retire. Keep independent reference tools in development and CI. |
| SDK android.jar resource archive | Optional source for resolving Android framework attributes. | Use the existing framework-res.apk option and validate framework coverage on supported API levels. Removing the JVM does not require removing this data archive. |

Keep both fallbacks for this release. Retire the signer first once key
continuity is demonstrated. Move new decodes to native by default after the
broader tests pass, while retaining a compatibility window for older projects.
Track regressions before deleting Apktool support. Existing Apktool projects
can still need Java with both native preferences selected. Re-decode from the
original APK to start a native project and preserve edits separately.

## Evidence and outstanding release work

- [Local performance and Android emulator results](benchmarks/apk-2.0.6/README.md)
  cover three apps on one ARM64 emulator. SDK signing isolated rebuild behavior.
  Separate tests exercised the packaged helper and a native signed fixture
  with Java off PATH. These do not establish upgrade compatibility.
- The macOS arm64 build uses ad-hoc signing. Verify the intended distribution
  identity, sign and notarize before public distribution. The app uses the
  original bundle identifier and name, so test it from an isolated location.
- Build and launch the Linux and Windows packages on their target runners.
  Their optional helper layouts have only been checked with fixture files
  on this host. Confirm the helper, its sources and licenses are present for
  distributions offering native Smali support.
- Check upgrades from existing settings, saved tool paths and debug keys.
  Test localization, accessibility, small screens and right-to-left layouts.
  Review the [remaining parity limits](RUST_DESKTOP.md#parity-limits).
- The existing draft-release workflow still builds the C# app. Validate the
  Rust artifacts separately before changing what gets published.
