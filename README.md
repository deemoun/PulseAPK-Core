<p align="center">
  <img src="Resources/PulseAPK.png" width="88" height="88" alt="">
</p>
<h1 align="center">PulseAPK 3.1</h1>
<p align="center">
  <a href="https://github.com/deemoun/PulseAPK-Core/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
  <a href="https://github.com/deemoun/PulseAPK-Core/network/members"><img alt="GitHub forks" src="https://img.shields.io/github/forks/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
  <a href="https://github.com/deemoun/PulseAPK-Core/issues"><img alt="GitHub issues" src="https://img.shields.io/github/issues/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
  <a href="LICENSE.md"><img alt="License" src="https://img.shields.io/github/license/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
  <a href="https://github.com/deemoun/PulseAPK-Core/commits"><img alt="Last commit" src="https://img.shields.io/github/last-commit/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
</p>

<details>
<summary>🌐 Languages · 19</summary>

[English](README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [עברית](README.he.md) · [한국어](README.ko.md) · [Беларуская](README.be.md) · [Suomi](README.fi.md) · [Latviešu](README.lv.md) · [Eesti](README.et.md) · [Lietuvių](README.lt.md) · [Čeština](README.cs.md) · [Slovenčina](README.sk.md) · [Magyar](README.hu.md) · [العربية](README.ar.md) · [Português](README.pt.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [中文](README.zh.md)

</details>

<p align="center"><strong>Inspect, edit, rebuild and sign Android APKs on Windows, macOS and Linux.</strong></p>

Open an APK once and use the same selection across the Smali editor, analyser, patcher and device tools. Browse classes on demand or decompile the whole app into an editable folder.

[Get started](#get-started) · [Rebuild an APK](#rebuild-an-apk) · [Read a scan](#read-a-scan) · [Desktop guide](RUST_DESKTOP.md) · [Benchmarks](benchmarks/apk-2.0.6/README.md)

![PulseAPK in dark mode with Fossify Calculator’s MainActivity open in Explore Code and the class declaration highlighted](images/desktop/explore.png)

*PulseAPK 3.0.0 in dark mode. The examples use Fossify Calculator 1.4.0, renamed to `Calculator.apk`.*

## Get started

PulseAPK 3.1 includes in-app decoding, rebuilding, alignment and signing. The desktop app uses [PulseDEX 1.1.0](https://crates.io/crates/pulse-dex/1.1.0) directly for DEX and Smali. You can use these features without Java, .NET or the Android SDK.

### Download a build

Open [desktop builds](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml), choose a successful run and download your platform’s artifact. Sign in to GitHub to access workflow artifacts. Each contains a package and its SHA-256 checksum.

| Platform | Package | Launch |
| --- | --- | --- |
| Windows x64 | ZIP | Extract the entire package and open `PulseAPK.exe`. |
| macOS Apple Silicon | App ZIP | Unzip and open `PulseAPK.app`. These builds are ad-hoc signed and have no notarization. |
| Linux x64 | AppImage | Mark the AppImage executable and run it from your desktop session. |

The [Releases page](https://github.com/deemoun/PulseAPK-Core/releases) may still offer the earlier .NET edition. The desktop workflow publishes artifacts to individual CI runs.

### Run from source

Install stable Rust with Cargo and a native linker. On macOS, install Python 3 for app bundling. On Debian or Ubuntu, install the desktop libraries with `sudo apt install libxkbcommon-dev libwayland-dev libx11-dev pkg-config`.

```sh
git clone https://github.com/deemoun/PulseAPK-Core.git
cd PulseAPK-Core
```

From the repository root, run **`./run.sh`** on macOS or Linux, or **`.\run.cmd`** in Windows PowerShell. Both scripts compile the desktop app with PulseDEX, then launch PulseAPK. You can pass a file directly, for example `./run.sh "Calculator.apk"`.

## Choose your starting point

Drop an APK onto the window or choose **Open APK** in the sidebar. PulseAPK remembers the active tab, selected files, output folders and editor position across restarts.

| What you want to do | Where to start |
| --- | --- |
| Read or edit one class | **Explore Code** loads classes on demand across DEX files. Filter by package or class, choose **Edit**, then **Save** and **Rebuild & sign**. |
| Edit resources, the manifest or several files | **Decompile** creates a folder you can edit in your usual tools. **Build APK** picks up that folder. |
| Change the app label or version | **Patch APK** previews the output names and which DEX files will be rebuilt. |
| Review permissions and code patterns | **APK Analyser** scans the APK directly or checks a decoded folder with your edits. |
| Sign an existing build | **Sign APK** aligns and signs an unsigned APK with the key selected in Settings. |
| Test on Android | Enable **Device Tools** in Settings, configure ADB and select an authorized device or emulator. |

## Explore Code

Open **APK Overview** below the selected APK for package, version, SDK levels, ABIs, file size, SHA-256, DEX counts and signing certificate details. The sidebar toggle keeps the navigation icons visible.

Each selected class opens in a tab. Switching tabs saves pending Smali edits locally. Rebuild to produce a new APK. **Replace** matches literal, case-sensitive text in the active Smali class. **Go to line** uses the displayed language’s line numbers. Use **F11** for a focused view with the class tabs and editor.

Select a class and choose **Java** or **Split view**. **Readable** simplifies expressions and recovers control flow. **Conservative** stays closer to the bytecode. Switching styles keeps the corresponding Smali position where possible. The session remembers the style. Edit the underlying Smali to change the app.

**Method reports** opens the method list. The two counts show explicit jumps and retained Smali instructions. Select a method to jump to its declaration. The Java-like view is intended for review and may differ from the original source.

**Export all Java** writes a new `PulseAPK-Java-…` folder with one numbered file per class across all DEX files. `classes.jsonl` maps files to their DEX, class descriptor and method reports. Both export options use the selected style and include saved Smali edits. Cancelling a bulk export removes the incomplete folder.

Use **Packages** to browse the package tree or **Outline** to jump to fields, constructors and methods. **Split view** shows Java on the left and Smali on the right. Click either pane to highlight the corresponding line. Merged instructions use the nearest available Java line.

Use **Alt+← / Alt+→** to go back or forward. Hold **Ctrl** (or **⌘** on macOS) and scroll over the code to zoom. The same modifier works with **+**, **−** and **0** (reset).

Click a line number to toggle a bookmark. **Bookmarks** and **Recent** are stored separately for each APK. The path above the code follows the active class and method. **Copy method** includes the full method even when folded. **Export Java** saves the current class as read-only Java-like pseudocode in a .java file. It may contain Smali comments and is intended for review.

Drag the vertical divider to resize the class panel. Click or drag on the minimap to move through the file. In split view the minimap tracks the Smali pane.

Choose **Compact** to see the original spacing or **Formatted** to add space between instructions. Use **Hide .line** to hide Smali debug line directives. Click the arrow beside a method to collapse its body or use **Fold all**. Search opens the matching method. The editor always shows the complete Smali source. These display options leave the APK unchanged.

- Use the top search box for a case-sensitive search across all DEX files. Choose all Smali lines, classes, methods or string literals. The lower search box filters the open class. Results show up to 10,000 matches in pages of 50.
- Click a line to select a symbol, or type a class name or a full signature such as `Ldemo/Z;->run()V`. Choose **Go to definition** or **Find references**. Click a result to open its Smali line. Close the results with **×** to return to the class list.
- Click **APK Diff** and choose the previous APK. The sidebar APK is the current version. The report lists added (+), removed (−) and changed (~) classes and methods. It compares DEX code only.
- Search, navigation and comparison read the APK on disk. Open the rebuilt APK to include edits. Progress counts restart per DEX or phase. **Cancel** stops at the next processing boundary.

## Rebuild an APK

1. Open `Calculator.apk` in **Decompile**, choose `Workspace` as the output folder and leave **Decode Resources** and **Decode Sources** enabled. Click **Run**.
2. Edit files directly in `Workspace/Calculator/`. Keep the hidden `.pulseapk/` folder with them. It stores resource IDs and packaging information.
3. Open **Build APK**. The decoded folder supplies the default APK name. Change the name or destination if needed, leave **Sign APK** checked and click **Build APK**.

| Decompile into an editable folder | Build and sign from that folder |
| --- | --- |
| [![Decompile with resource and source decoding enabled](images/desktop/decode.png)](images/desktop/decode.png) | [![Build APK with the Calculator folder selected and signing enabled](images/desktop/build.png)](images/desktop/build.png) |

With these settings, the output is `Workspace/build/Calculator.apk` and `Workspace/build/Calculator_signed.apk`. The original stays intact. If signing fails, you can retry from **Sign APK** using the unsigned build.

In-app decoding and rebuilding are still experimental. Test the result on a device or emulator. For an existing folder containing `apktool.yml`, enable **Apktool (Java)** in Settings. Both Apktool and the optional Uber APK Signer require Java.

### Make a version or label change

For a QA build, open **Patch APK**, enter a version name and label, and choose a new filename. A blank `versionCode` increments it by one unless you select **Keep versionCode**. Leave both decode options off to preserve the original DEX and resource payloads.

![Patch APK in light mode, previewing Calculator-QA.apk and its signed copy with a new label and version](images/desktop/patch.png)

Frida debugging is optional and disabled by default. See the [Android source debug workflow](RUST_DESKTOP.md#debug-builds-from-android-source) and [Pulse test app](RUST_DESKTOP.md#frida-scripts-in-the-pulse-test-app) for supported configurations.

## Read a scan

Choose **Scan APK** for the sidebar selection or **Scan folder** for the files you edited. Check the scanned, excluded and unreadable counts before interpreting results. Turn off **Skip library folders** to include bundled libraries.

![APK Analyser showing scan coverage, SDK versions, five expandable categories and declared permissions for Calculator](images/desktop/scan.png)

The **Patterns** column counts rules. **Files** and **Matching lines** count what matched. For example, the SQL row above shows 12 patterns, 9 files and 28 matching lines. A match is a prompt for review. It does not establish a vulnerability.

- Expand a category to see its explanation and counts by DEX. In a direct APK scan, **Explore Code** opens the corresponding DEX.
- SQL and web results also link to individual lines when the APK and class contents still match the scan. Root, emulator and credential results show DEX totals.
- Export the complete report as **JSON** or **TXT**. Reopen JSON to filter findings. Scan again to recreate the session-only source links.

## Sign and test an update

**In-app signing** uses a local debug key by default. To update an installed app while preserving its data, use its original signing identity and a compatible version code. In **Settings → APK signing**, choose **Custom keystore**, select a JKS or PKCS#12 file, enter the alias and passwords, then use **Check tools** to verify the certificate fingerprint. Passwords must be entered again after restarting.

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
| Go to line / next match | Ctrl+G / F3 |
| Find and replace in Smali | Ctrl+H |
| Next / previous class tab | Ctrl+Tab / Ctrl+Shift+Tab (also on macOS) |
| Close current tab | Ctrl+W |
| Fullscreen code / exit | F11 / Esc |
| Save edits or settings | Ctrl+S |
| Run the current action | Ctrl+Enter |
| Open settings | Ctrl+, |

## Development

The desktop app uses Iced and Tokio. The [desktop guide](RUST_DESKTOP.md) covers supported formats, package builds and verification. See the [release checklist](RUST_RELEASE.md) for outstanding platform work and the [desktop CI workflow](.github/workflows/rust-desktop.yml) for the exact commands used on each runner.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Starting with 3.1.0, the combined PulseAPK desktop app is distributed under [GPL-3.0-only](LICENSE.md). Earlier Apache-licensed code retains its [original terms](LICENSE-APACHE). Download the matching source archive alongside the binaries on GitHub Releases. See [NOTICE](NOTICE) for attribution. Contributors must sign the [Contributor License Agreement](CLA.md).
