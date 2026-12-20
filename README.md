<p align="center">
  <img src="Resources/PulseAPK.png" width="88" height="88" alt="">
</p>
<h1 align="center">PulseAPK 3.3</h1>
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

Search every DEX file in an APK, read a method as Java-like pseudocode, then switch to Smali to edit it. You can rebuild and sign a copy without unpacking the entire app. Open Resource Explorer to edit supported files directly or decompile to a folder for external tools.

[Download](https://github.com/deemoun/PulseAPK-Core/releases) · [Changes](#changes) · [Explore Code](#explore-code) · [Rebuild an APK](#rebuild-an-apk) · [Read a scan](#read-a-scan) · [Desktop guide](RUST_DESKTOP.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

*The Flutter overview shows LocalSend 1.17.0 for Android ARM64. A question mark marks an estimated build mode.*

## Changes

### 3.4.0 (in development)

[Browse archives and libraries](RUST_DESKTOP.md#import-packages-and-libraries-in-340), inspect standalone DEX, match splits to a device, merge and sign configuration splits, install XAPK expansion files and repack APKX, XAPK, APKS or APKM archives. Universal AAB conversion uses an optional local copy of bundletool.

Validate an in-app build before saving, reuse unchanged Smali folders and compare the resulting DEX files with the selected APK. See the [local stress test](benchmarks/pulseapk-3.4.0/README.md) for coverage and limits.

**Auto** picks a DEX build mode from available memory. Open **History** on the Build APK screen to review the last twelve runs and export a JSON report. Recent files now include archives.

[![Selecting split APKs in Send Files to TV](images/desktop/archives.png)](images/desktop/archives.png)

### 3.3.1

Fixed opening and rebuilding F-Droid APKs. Check the active engine before running a task and see elapsed time and clearer archive errors in the console.

[PulseAPK 3.3.1 · Release notes](RELEASE_NOTES_3.3.1.md)

### 3.3.0

Browse Flutter assets, package files and fonts in Resource Explorer. Search inside files, preview regex replacements and compare two Flutter APKs. Review your edits, choose whether to sign and build a copy.

Follow the selected class in the package tree and scroll through classes without switching pages.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · Release notes](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- **Browse an APK directly.** Open the manifest, fold XML, preview images, inspect raw bytes or extract a single folder from **Explore Code → APK files**.
- **Trace a resource.** Compare string translations in `resources.arsc`, then follow references into XML or Smali.
- **Navigate code faster.** Press **Ctrl+P** (**⌘P** on macOS) to find a class, double-click a symbol to open its definition and copy code with syntax highlighting.
- **Make the editor yours.** Adjust the font size, line numbers, scrolling and minimap. PulseAPK remembers these preferences across restarts and marks unsaved edits in the tab and window title.

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

[Full 3.2.0 release notes](RELEASE_NOTES_3.2.0.md)

### 3.1.0

- Explore Code now uses PulseDEX 1.1.0 to show Java-like pseudocode alongside Smali and search across all DEX files.
- Preview Smali replacements before saving. Use APK Diff to compare classes and methods between builds.

## Get started

The 3.4 development build uses [PulseDEX 1.2.0](https://docs.rs/pulse-dex/1.2.0/pulse_dex/) directly. In Settings, choose **Auto**, **Balanced** (default), **Fast** or **LowMemory** for in-app DEX builds and Smali edits. Normal in-app decoding, rebuilding and signing work without Java, .NET or the Android SDK. Importing decoded Apktool resources requires Android SDK AAPT2.

### Download a build

Choose your platform on [GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases). Check the version on the release page if you need the 3.3 features shown here. For a development build, sign in to GitHub and download the artifact from a successful [desktop workflow run](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop-no-emulator.yml).

| Platform | Package | Launch |
| --- | --- | --- |
| Windows x64 | ZIP | Extract the entire package and open `PulseAPK.exe`. |
| macOS Apple Silicon | App ZIP | Unzip and open `PulseAPK.app`. These builds are ad-hoc signed and have no notarization. |
| Linux x64 / ARM64 | AppImage | Mark the AppImage executable and run it from your desktop session. |

On Linux, choose `linux-x64` for `x86_64` or `linux-arm64` for `aarch64`. Run `uname -m` to check.

### Run from source

Install stable Rust with Cargo and a native linker. On macOS, install Python 3 for app bundling. On Debian or Ubuntu, install the desktop libraries with `sudo apt install libxkbcommon-dev libwayland-dev libx11-dev pkg-config`.

```sh
git clone https://github.com/deemoun/PulseAPK-Core.git
cd PulseAPK-Core
```

From the repository root, run **`./run.sh`** on macOS or Linux, or **`.\run.cmd`** in Windows PowerShell. Both scripts compile the desktop app with PulseDEX, then launch PulseAPK. You can pass a file directly, for example `./run.sh "Calculator.apk"`.

## Choose your starting point

Drop an APK onto the window or choose **Open File** in the sidebar. PulseAPK remembers the active tab, selected files, output folders and editor position across restarts.

| What you want to do | Where to start |
| --- | --- |
| Read or edit one class | **Explore Code** loads classes on demand across DEX files. Filter by package or class, choose **Edit**, then **Save** and **Rebuild & sign**. |
| Edit resources, the manifest or several files | Use **Resource Explorer** for supported edits. For an external editor workflow, use **Decompile** and then **Build APK**. |
| Change the app label or version | **Patch APK** previews the output names and which DEX files will be rebuilt. |
| Review permissions and code patterns | **APK Analyser** scans the APK directly or checks a decoded folder with your edits. |
| Sign an existing build | **Sign APK** aligns and signs an unsigned APK with the key selected in Settings. |
| Test on Android | Enable **Device Tools** in Settings, configure ADB and select an authorized device or emulator. |

## Explore Code

![Java search results for internal_storage_path](images/desktop/search.png)

*The examples use Fossify Calculator 1.4.0, renamed to `Calculator.apk`. Searching for `internal_storage_path` finds two matches across 5,280 classes.*

### Follow a method from Java to Smali

1. Open **Explore Code** and choose **Java** beside the global search field. Search for `internal_storage_path` and open the result in `MainActivity`. The field above the code searches just the current class.
2. Choose **Split view**. Click a line in either pane to highlight the corresponding code in the other. Several Smali instructions can map to one Java expression. Press **F11** to focus on the code.
3. Double-click a class or method name to open its definition. **Ctrl+click** (**⌘+click** on macOS) also works. Right-click for **Find references**. If several signatures match, choose one. Use **Alt+←** and **Alt+→** to retrace your steps.

![MainActivity.onCreate highlighted in Java on the left and Smali on the right in Split view](images/desktop/explore.png)

### Open a file or follow a resource

Choose **APK files** to browse the archive. Open `AndroidManifest.xml` for a summary or switch to formatted XML to inspect individual elements. Open `resources.arsc`, select a string such as `string/app_name` and choose **Find references**. Select a result to jump to its location in XML or Smali.

Check for a partial-results notice if some files were too large or could not be read. A search can miss references assembled at runtime.

### Understand the Java view

[PulseDEX](https://github.com/deemoun/pulse-dex) produces read-only pseudocode. **Readable** reconstructs expressions and control flow. **Conservative** keeps more bytecode detail. Check the Smali when an exact instruction matters.

**Method reports** groups methods by what remains in the Java view. Click a count to filter the list. In the example below, 10 methods are structured. The eleventh contains both jumps and a retained Smali instruction, so it appears under **With Smali**.

![Java view with a method list and a report for MainActivity](images/desktop/java.png)

- Collapse **Imports** or enable **Full type names** to see the package of an imported type. **Appearance** controls the font, size, line spacing and monochrome display.
- **Export Java** saves the current class. **Export all Java** writes one file per class and a `classes.jsonl` index with DEX names, descriptors and method reports. Both include saved Smali edits.
- Java search ignores case and includes saved edits. Smali search is case-sensitive. Smali search, symbol navigation and **APK Diff** use the APK on disk. Results show the first 10,000 matches in pages of 50. Use **Cancel** to stop a long search or comparison.

### Set up the editor

Press **Ctrl+P** (**⌘P** on macOS) and type part of a class name. For example, `math` lists both `MainActivity` and `SettingsActivity` in Calculator.

![Quick open results for math in Pulse Cyberpunk](images/desktop/quick.png)

- Select a few lines and choose **Edit → Copy with highlighting**. Paste into a rich-text editor to keep the colors. Plain-text editors receive the same code as text.
- **Pulse Cyberpunk** is the default theme. In **Settings → Appearance**, choose a code font size, show or hide line numbers and toggle smooth wheel scrolling. The minimap hides automatically when all lines fit.
- Enable **Task duration and peak memory** to see elapsed time and peak process memory. Once the APK overview loads, the monitor also shows APK size and class count.
- **Reset layout** restores the default panels, code appearance and zoom. It leaves your code edits in place.

![Settings with code font size, minimap, scrolling, performance monitor and keyboard shortcuts](images/desktop/settings.png)

### Edit and compare

Opening a class reuses the active tab. Use **+** to keep another class open, then drag the tabs to reorder them. Click a line number to bookmark it. Bookmarks and recent classes are saved per APK.

Switch to **Smali** and click **Edit**. Preview replacements, review the **Local diff**, then **Save**. **Rebuild & sign** produces a separate APK. Use **APK Diff** to compare the selected APK with a previous version. It lists added, removed and changed DEX classes and methods.

| [APK Overview](images/desktop/overview.png) | [Smali editor](images/desktop/editor.png) |
| --- | --- |
| ![Calculator package, SDK levels, ABIs, DEX counts, hash and certificate](images/desktop/overview.png) | ![Editing MainActivity in Smali with syntax highlighting and undo controls](images/desktop/editor.png) |

## Rebuild an APK

1. Open `Calculator.apk` in **Decompile**, choose `Workspace` as the output folder and leave **Decode Resources** and **Decode Sources** enabled. Click **Run**.
2. Edit files directly in `Workspace/Calculator/`. Keep the hidden `.pulseapk/` folder with them. It stores resource IDs and packaging information.
3. Open **Build APK**. The decoded folder supplies the default APK name. Change the name or destination if needed, leave **Sign APK** checked and click **Build APK**.

| Decompile into an editable folder | Build and sign from that folder |
| --- | --- |
| [![Decompile with resource and source decoding enabled](images/desktop/decode.png)](images/desktop/decode.png) | [![Build APK with the Calculator folder selected and signing enabled](images/desktop/build.png)](images/desktop/build.png) |

With these settings, the output is `Workspace/build/Calculator.apk` and `Workspace/build/Calculator_signed.apk`. The original stays intact. If signing fails, you can retry from **Sign APK** using the unsigned build.

In-app decoding and rebuilding are still experimental. Test the result on a device or emulator. With **Apktool (Java)** disabled, Build APK can import standard `apktool.yml` folders. Decoded resources require Android SDK Build-Tools (AAPT2) and an installed SDK platform. See [compatibility notes](RUST_DESKTOP.md). Both Apktool and the optional Uber APK Signer require Java.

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

With ADB configured, open **Device Tools**, refresh the device list and verify the serial before installing the signed APK. You can launch the app, capture a PNG screenshot or record up to three minutes of silent video. See [Device Tools](RUST_DESKTOP.md#device-tools) for setup and limitations.

## Keyboard shortcuts

On macOS, replace **Ctrl** with **⌘**.

| Action | Shortcut |
| --- | --- |
| Open File / decoded folder | Ctrl+O / Ctrl+Shift+O |
| Quick open in Explore Code | Ctrl+P |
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

The desktop app uses Iced and Tokio. The [desktop guide](RUST_DESKTOP.md) covers supported formats, package builds and verification. See the [historical benchmarks](benchmarks/archive/README.md), the [release checklist](RUST_RELEASE.md) for outstanding platform work and the [desktop CI workflow](.github/workflows/rust-desktop.yml) for the exact commands used on each runner.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Starting with 3.1.0, the combined PulseAPK desktop app is distributed under [GPL-3.0-only](LICENSE.md). Earlier Apache-licensed code retains its [original terms](LICENSE-APACHE). Download the matching source archive alongside the binaries on GitHub Releases. See [NOTICE](NOTICE) for attribution. Contributors must sign the [Contributor License Agreement](CLA.md).
