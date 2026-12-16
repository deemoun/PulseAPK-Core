<p align="center">
  <img src="Resources/PulseAPK.png" width="88" height="88" alt="">
</p>
<h1 align="center">PulseAPK</h1>
<p align="center">
  <a href="https://github.com/deemoun/PulseAPK-Core/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
  <a href="https://github.com/deemoun/PulseAPK-Core/network/members"><img alt="GitHub forks" src="https://img.shields.io/github/forks/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
  <a href="https://github.com/deemoun/PulseAPK-Core/issues"><img alt="GitHub issues" src="https://img.shields.io/github/issues/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
  <a href="LICENSE.md"><img alt="License" src="https://img.shields.io/github/license/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
  <a href="https://github.com/deemoun/PulseAPK-Core/commits"><img alt="Last commit" src="https://img.shields.io/github/last-commit/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
</p>
<p align="center"><strong>Inspect, edit, rebuild and sign Android APKs on Windows, macOS and Linux.</strong></p>

Open an APK once and use the same selection across the Smali editor, analyser, patcher and device tools. Browse classes on demand or decompile the whole app into an editable folder.

[Get started](#get-started) · [Rebuild an APK](#rebuild-an-apk) · [Read a scan](#read-a-scan) · [Desktop guide](RUST_DESKTOP.md) · [Benchmarks](benchmarks/apk-2.0.6/README.md)

![PulseAPK in dark mode with Fossify Calculator’s MainActivity open in Explore Smali Code and the class declaration highlighted](images/desktop/explore.png)

*PulseAPK 2.0.6 running the Rust desktop interface. The examples use Fossify Calculator 1.4.0, renamed to `Calculator.apk`.*

## Get started

This guide covers the **Rust desktop** on `codex/rust-gui-migration`. The app uses Iced and Tokio. The default workflow includes the native `pulse-dex` helper and runs without Java, .NET or the Android SDK.

### Download a build

Open [Rust desktop builds](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml?query=branch%3Acodex%2Frust-gui-migration), choose a successful run and download your platform’s artifact. Sign in to GitHub to access workflow artifacts. Each contains a package and its SHA-256 checksum.

| Platform | Package | Launch |
| --- | --- | --- |
| Windows x64 | ZIP | Extract the entire package and open `PulseAPK.exe`. Keep `pulse-dex.exe` beside it. |
| macOS Apple Silicon | App ZIP | Unzip and open `PulseAPK.app`. These builds are ad-hoc signed and have no notarization. |
| Linux x64 | AppImage | Mark the AppImage executable and run it from your desktop session. |

The [Releases page](https://github.com/deemoun/PulseAPK-Core/releases) may still offer the earlier .NET edition. The Rust workflow publishes artifacts to individual CI runs.

### Run from source

Install stable Rust with Cargo and a native linker. On macOS, install Python 3 for app bundling. On Debian or Ubuntu, install the desktop libraries with `sudo apt install libxkbcommon-dev libwayland-dev libx11-dev pkg-config`.

```sh
git clone --branch codex/rust-gui-migration https://github.com/deemoun/PulseAPK-Core.git
cd PulseAPK-Core
```

From the repository root, run **`./run.sh`** on macOS or Linux, or **`.\run.cmd`** in Windows PowerShell. Both scripts compile the desktop app and its matching Smali helper, then launch PulseAPK. You can pass a file directly, for example `./run.sh "Calculator.apk"`.

## Choose your starting point

Drop an APK onto the window or choose **Open APK** in the sidebar. PulseAPK remembers the active tab, selected files, output folders and editor position across restarts.

| What you want to do | Where to start |
| --- | --- |
| Read or edit one class | **Explore Smali Code** loads classes on demand across DEX files. Filter by package or class, choose **Edit**, then **Save** and **Rebuild & sign**. |
| Edit resources, the manifest or several files | **Decompile** creates a folder you can edit in your usual tools. **Build APK** picks up that folder. |
| Change the app label or version | **Patch APK** previews the output names and which DEX files will be rebuilt. |
| Review permissions and code patterns | **APK Analyser** scans the APK directly or checks a decoded folder with your edits. |
| Sign an existing build | **Sign APK** aligns and signs an unsigned APK with the key selected in Settings. |
| Test on Android | Enable **Device Tools** in Settings, configure ADB and select an authorized device or emulator. |

## Rebuild an APK

1. Open `Calculator.apk` in **Decompile**, choose `Workspace` as the output folder and leave **Decode Resources** and **Decode Sources** enabled. Click **Run**.
2. Edit files directly in `Workspace/Calculator/`. Keep the hidden `.pulseapk/` folder with them. It stores resource IDs and packaging information.
3. Open **Build APK**. The decoded folder supplies the default APK name. Change the name or destination if needed, leave **Sign APK** checked and click **Build APK**.

| Decompile into an editable folder | Build and sign from that folder |
| --- | --- |
| [![Decompile with resource and source decoding enabled](images/desktop/decode.png)](images/desktop/decode.png) | [![Build APK with the Calculator folder selected and signing enabled](images/desktop/build.png)](images/desktop/build.png) |

With these settings, the output is `Workspace/build/Calculator.apk` and `Workspace/build/Calculator_signed.apk`. The original stays intact. If signing fails, you can retry from **Sign APK** using the unsigned build.

Native decoding and rebuilding are still experimental. Test the result on a device or emulator. For an existing folder containing `apktool.yml`, enable **Apktool (Java)** in Settings. Both Apktool and the optional Uber APK Signer require Java.

### Make a version or label change

For a QA build, open **Patch APK**, enter a version name and label, and choose a new filename. A blank `versionCode` increments it by one unless you select **Keep versionCode**. Leave both decode options off to preserve the original DEX and resource payloads.

![Patch APK in light mode, previewing Calculator-QA.apk and its signed copy with a new label and version](images/desktop/patch.png)

Frida debugging is optional and disabled by default. See the [Android source debug workflow](RUST_DESKTOP.md#debug-builds-from-android-source) and [Pulse test app](RUST_DESKTOP.md#frida-scripts-in-the-pulse-test-app) for supported configurations.

## Read a scan

Choose **Scan APK** for the sidebar selection or **Scan folder** for the files you edited. Check the scanned, excluded and unreadable counts before interpreting results. Turn off **Skip library folders** to include bundled libraries.

![APK Analyser showing scan coverage, SDK versions, five expandable categories and declared permissions for Calculator](images/desktop/scan.png)

The **Patterns** column counts rules. **Files** and **Matching lines** count what matched. For example, the SQL row above shows 12 patterns, 9 files and 28 matching lines. A match is a prompt for review. It does not establish a vulnerability.

- Expand a category to see its explanation and counts by DEX. In a direct APK scan, **Explore Smali Code** opens the corresponding DEX.
- SQL and web results also link to individual lines when the APK and class contents still match the scan. Root, emulator and credential results show DEX totals.
- Export the complete report as **JSON** or **TXT**. Reopen JSON to filter findings. Scan again to recreate the session-only source links.

## Sign and test an update

The **local debug key** is the default for test builds. To update an installed app while preserving its data, use its original signing identity and a compatible version code. In **Settings → APK signing**, choose **Custom keystore**, select a JKS or PKCS#12 file, enter the alias and passwords, then use **Check tools** to verify the certificate fingerprint. Passwords must be entered again after restarting.

<details>
<summary>View signing and compatibility settings</summary>

![Settings showing the local debug key, custom keystore, shared test key and optional Java tools](images/desktop/settings.png)

</details>

With ADB configured, open **Device Tools**, refresh the device list and verify the serial before installing the signed APK. You can launch the app, capture a PNG screenshot or record up to three minutes of silent video. See [Device Tools](RUST_DESKTOP.md#device-tools) for setup and limitations.

## Keyboard shortcuts

On macOS, replace **Ctrl** with **⌘**.

| Action | Shortcut |
| --- | --- |
| Open APK / decoded folder | Ctrl+O / Ctrl+Shift+O |
| Filter classes / find in code | Ctrl+F / Ctrl+Shift+F |
| Next match | Ctrl+G |
| Save edits or settings | Ctrl+S |
| Run the current action | Ctrl+Enter |
| Open settings | Ctrl+, |

## Development

The [desktop guide](RUST_DESKTOP.md) covers supported formats, package builds and verification. See the [release checklist](RUST_RELEASE.md) for outstanding platform work and the [Rust CI workflow](.github/workflows/rust-desktop.yml) for the exact commands used on each runner.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

PulseAPK is licensed under [Apache 2.0](LICENSE.md). See [NOTICE](NOTICE) for attribution. Contributors must sign the [Contributor License Agreement](CLA.md).

<details>
<summary>Translated guides for the earlier .NET edition</summary>

[Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [עברית](README.he.md) · [한국어](README.ko.md) · [Беларуская](README.be.md) · [Suomi](README.fi.md) · [Latviešu](README.lv.md) · [Eesti](README.et.md) · [Lietuvių](README.lt.md) · [Čeština](README.cs.md) · [Slovenčina](README.sk.md) · [Magyar](README.hu.md) · [العربية](README.ar.md) · [Português](README.pt.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [中文](README.zh.md)

</details>
