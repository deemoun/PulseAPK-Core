# PulseAPK desktop

Run from the repository root with a
recent stable Rust toolchain and a desktop session.

Run `./run.sh` on macOS or Linux, or `.\run.cmd` on Windows. Both scripts
build the release desktop with PulseDEX, then launch the GUI.
On macOS, the script uses Python 3 to launch a local signed app bundle with the PulseAPK Dock icon.
Optionally pass an APK path, for example `./run.sh "/path/to/my app.apk"`.

The Iced desktop uses Tokio to run external tools.
Java is required for JARs. ADB is optional. Linux build dependencies are
listed in [.github/workflows/rust-desktop.yml](.github/workflows/rust-desktop.yml).

See [release checks and Java dependency plan](RUST_RELEASE.md).

## Browse an APK

Open one APK in the sidebar. **Resource Explorer** uses PulseInspect to identify frameworks and browse Android resources, Flutter assets, fonts and native libraries. Filter by path or resource ID. Review pending changes before using **Build APK** and choose **Sign APK** if you need a signed copy.

PulseAPK 3.3.1 supports F-Droid Kotlin module names containing a colon. The decoded folder uses a portable filename. Keep the hidden `.pulseapk/` directory so the builder can restore the APK entry names and reuse unchanged binary XML. Unsafe paths and conflicting entries still stop extraction.

### Import packages and libraries in 3.4.0

**Open File**, drag and drop and the launch argument accept APK, APKX, XAPK, APKS, APKM, AAB, AAR, JAR, DEX and ZIP-based OBB files. Browse one archive at a time. Search by name, page through results or export an entry into an existing folder. Previews are bounded. Export the file to read the complete contents. Opening an APK saves a separate copy and makes it the current APK. Keep that copy for session restore.

| Input | Operations |
| --- | --- |
| APKX, XAPK, APKS, APKM | Click one package to open it. Check multiple packages for merge or install. ZIP containers must be unencrypted. |
| Repacking | Select one APK and choose **Repack**. The replacement must match the package, version code and split identity. Sets require the same signing key. PulseAPK keeps the archive extension and OBB data and adjusts numeric XAPK `total_size`. Vendor checksums, proprietary metadata and bundletool indexes are not regenerated. |
| AAB | Browse modules and open embedded DEX files. For a debug-signed universal APK, choose **Universal APK**, select the [official bundletool-all-1.18.3.jar](https://github.com/google/bundletool/releases/tag/1.18.3) and choose a folder. Only this conversion requires bundletool and Java. The JAR is checked against its pinned SHA-256. |
| AAR, JAR | Browse resources and inspect JVM class fields, method names and descriptors. Click \`classes.jar\` inside an AAR to browse its contents. |
| DEX | Search classes, view Smali or Java-like pseudocode and export either view. Standalone DEX browsing is read-only. |
| OBB | Inspect a ZIP expansion file directly or open it inside XAPK. Other expansion formats and encrypted containers are unsupported. |

**Merge unsigned** combines a signed base and its signed \`config.*\` splits, including resource variants and native libraries. It outputs \`merged-unsigned.apk\`. Sign it before installing. Dynamic features and conflicting entries require separate installation. An app may still depend on a missing feature.

**Merge & sign** uses your configured signing method and saves `merged-signed.apk`. **Export universal APK** takes a standalone APK or the entire configuration set. Select all APKs for this operation. The merged output is unsigned. Install dynamic features as separate splits.

**Match device** reads split identities and dependencies from manifests and uses the selected device’s ABI, density and locale. Review the proposal and select optional features as needed. **Install APK** checks the minimum SDK and ABI, then installs one signed APK or a signed set after confirmation. XAPK expansion files with matching package names are copied after installation. Existing OBB files are left in place. A transfer failure does not roll back the APK.

Merge and installation check package identity, version and signing certificates. For signatures the Rust verifier cannot handle, PulseAPK tries the installed Android SDK Build Tools \`apksigner.jar\` with Java. A failed check stops the operation. Import limits include 2,048 APK or OBB entries, 4 GiB per selection, 128 parts per set and 1 GiB per part for signature verification.

### Validate and compare builds

**Validate build** performs an in-app build in a temporary folder. Choose Auto, Fast, Balanced or LowMemory on the build screen. Auto estimates available memory when starting work. Below 3 GiB it selects LowMemory. At 8 GiB or above it selects Fast. Otherwise it selects Balanced, including when no estimate is available. In-app builds can reuse unchanged Smali directories within the current process. The cache holds up to 96 MiB of DEX data. LowMemory skips new cache entries.

Before saving, PulseAPK checks the manifest, resource table and DEX structure. Signed outputs also undergo signature verification. The result shows elapsed time, size and DEX counts. With the original APK selected, use **DEX Diff** to compare classes and methods in the same package. These checks cannot establish runtime behavior.

**Clear DEX cache** releases the in-process cache. It leaves project files intact. New decoded projects keep original secondary DEX files under `.pulseapk/original-dex`. If PulseDEX cannot resolve a field type, the builder can recover an unchanged secondary DEX by verifying and decoding it again and comparing the source tree. Edited files still require a successful assembly. When a native DEX overflows its reference limit, the builder can generate additional DEX files for apps targeting a minimum of Android 5.0 or newer.

**History** keeps the last twelve build outcomes in the local session. **Export build report** writes JSON with names, times, signing status, diagnostics and the current DEX diff if one is displayed. Review reports for local paths and identifiers before sharing. Clear history to remove those entries from the next session save. Use **Install APK** on a signed result to review the selected device and confirm installation.

### Inspect files in Explore Code

Open an APK, select **Explore Code**, then **APK files**. Select
`AndroidManifest.xml` to see its summary. Switch to XML to inspect the
decoded document and fold nested elements. Open `resources.arsc` and
filter by resource name or locale. Inspect a resource to compare its
variants and choose **Find references** to search XML and Smali.

Results are text matches. Generated IDs and computed references can be
missed. A partial-results notice means some entries were skipped or a
limit was reached. Large entries over 64 MiB open in blocks. Extraction
keeps existing files intact, so choose an empty destination if names clash.

Right-click a class in the class list or package tree to open it in the
current tab, open a separate tab or copy its full name. In code search,
use F3 for the next match and Shift+F3 for the previous one.

**Settings** lets you remap shortcuts. A readable session is backed up
on startup in `rust/previous.json` beside `session.json`. Recovery restores
navigation state. Save pending edits separately before upgrading.

## In-app decoding and rebuilding

Decompile creates one folder named after the APK inside your chosen
destination. For example, `Demo.apk` becomes `Demo/`. Repeating the operation
creates `Demo (2)/` to preserve previous edits. The manifest, resources,
assets, libraries and Smali appear directly inside that folder.

[Build APK](images/desktop/build.png) accepts the decoded folder from
Decompile, drag and drop or **File → Open decoded folder**. The folder
name supplies an editable APK name. By default `Demo/` builds to
`build/Demo.apk` beside the folder. Select any existing output directory
outside the input to override this. The automatic destination is `output/`
if the input itself is named `build`.

PulseAPK uses its built-in decoder by default. Leave both decode options enabled
to edit sources and resources. Keep the hidden `.pulseapk/` directory
when moving native output. It contains compression details, resource IDs
and the entry list. Older folders with `pulse-project.json` and `files/`
still work. The badge beside Run shows which decoder will run. To use Apktool, enable
it in Settings, download or select its JAR and save settings. Java is required.
Build APK always uses In-App for native folders. For folders with `apktool.yml`
it uses Apktool only while enabled. With Apktool disabled it reads the folder
directly, without starting Java or downloading tools. For decoded XML, install
Android SDK Build-Tools and an SDK platform in the default SDK location or set
`ANDROID_HOME` / `ANDROID_SDK_ROOT`. The badge shows **In-App + AAPT2**.
Keep `res/values/public.xml` to preserve IDs referenced by DEX. A binary
manifest and raw `resources.arsc` (Apktool `-r`) do not require AAPT2.
For resource-only changes, you can use a fresh
Apktool `-s` decode for resource-only edits. It keeps original DEX and does
not transfer Smali edits. Vendor framework stacks may need Apktool. Explore Code, Resource
Explorer and Patch APK use In-App. Signing has its own setting.

Plain extracted folders with `AndroidManifest.xml` can also build without
PulseAPK metadata. Supported inputs include `classes*.dex` or Smali directories,
`resources.arsc`, `res/`, `assets/`, `lib/`, `META-INF/` and `kotlin/`.
To rebuild decoded `res/values*` sources, keep the native resource table
or keep the original Apktool folder with its metadata.

- Supported compiled XML becomes editable text with numeric resource references.
  Edit existing paths. The entry list controls which files are rebuilt.
- `res/values/strings.xml` contains ordinary default strings for single-package
  apps. Edit them in place. Add XML files under `res/values/` or qualified
  directories such as `res/values-fr/`. These sources are separate from the
  compiled file resources under `res/`.
- `.pulseapk/resources.json` defines the resource IDs, configurations and typed values.
  The builder generates a fresh `resources.arsc` and verifies the resulting
  model. Older Preview 5 projects retain their original `strings.json` workflow.
  Decode the APK again to use the new compiler.
- `smali/` and `smali_classesN/` hold indexed class files. Preserve their
  numeric prefixes and dex-version files. Disabling source decoding keeps DEX
  files intact. Disabling resource decoding
  keeps binary XML and resource tables intact.
- Previous signatures are removed. Enable signing on Build for a debug APK.
  Cancelling discards staged results after the worker finishes.

### In-app DEX assembly

Choose a mode in Settings and save it. Build APK, Explore Code and Resource
Explorer build previews use the same setting. The external Apktool builder
has its own memory policy.

- **Fast** parses Smali once and keeps the parsed bodies in memory.
- **Balanced** (default) switches to two passes at 96 MiB of Smali per DEX.
- **LowMemory** always uses two passes. Large edits and LowMemory builds
  can use temporary disk space. There is no fixed memory ceiling.

Standard Apktool imports use PulseDEX to preserve raw DEX members, build
Smali groups, check duplicate classes and add extra shards when needed.
Keep the primary DEX layout under review on Android versions before API 21.
Native and editor builds preserve the original DEX group. DEX 040 and
standalone 041 are supported. Shared multi-header 041 containers are excluded.

PulseAPK links [PulseDEX 1.2.0](https://docs.rs/pulse-dex/1.2.0/pulse_dex/) directly
with default features disabled. Indexing reads class descriptors from each DEX.
Explore Code caches the last parsed DEX in the open APK snapshot. The About
page displays the linked version. No separate DEX executable is required.

For untouched classes the Java view uses the cached DEX and original class
ordinal. Saved edits use the current Smali buffer. Both rendering styles
support split view, method reports and copying. Bulk Java export streams
numbered files with a JSON Lines index into a fresh directory. It shares
the progress and cancellation controls used by APK search.


### Native resource editing

A new file such as `res/values/changes.xml` can contain the following entries.
For an existing default string, edit its exported declaration directly. Duplicate
declarations for the same configuration cause a build error.

```xml
<resources>
    <string name="welcome_title">Welcome to <b>Pulse</b></string>
    <string name="home_label">@string/welcome_title</string>
    <color name="accent">#3366ff</color>
    <dimen name="margin">12dp</dimen>
    <plurals name="results">
        <item quantity="one">One result</item>
        <item quantity="other">Many results</item>
    </plurals>
</resources>
```

Use the same names in `res/values-fr/strings.xml` to supply French translations.
Supported declarations include strings, bools, integers, colors, dimensions,
fractions, string and integer arrays, plurals and styles. Styles replace a
whole bag. Use resource references for enum values and unsupported literals.
Named references such as `@string/home_label` work in supported manifest and
layout XML. New names receive slots after existing IDs. File resources
still follow the entry list. Adding a new drawable or layout file requires
additional linking support.

The JSON model keeps original IDs stable through package IDs, one-based type
IDs and zero-based entry slots. Each type's masks include unused slots.
Configurations store the Android qualifier bytes. A value marked `XmlString`
must have a declaration in the default values XML. Other typed values can
be edited in JSON, including references, attribute bags and styled text
with inclusive UTF-16 span indices. XML definitions take precedence. Leave
package metadata and qualifiers intact unless you understand the binary format.

### Custom XML attributes and framework references

The decoder resolves application attributes by namespace URI and by the
attribute definitions in the rebuilt table. Both `res-auto` and the app's
package namespace work. Use existing attributes or add declarations in
`res/values/attrs.xml` before referencing them from a layout under `res/`.

```xml
<resources>
    <attr name="badgeColor" format="reference|color"/>
    <attr name="badgeMode">
        <enum name="smallBadge" value="1"/>
        <enum name="largeBadge" value="2"/>
    </attr>
</resources>
```

A view with `xmlns:app="http://schemas.android.com/apk/res-auto"` can now
use `app:badgeMode="largeBadge"` and `app:badgeColor="@android:color/white"`.
A flags declaration uses `<flag>` children and a value such as
`topBadge|redBadge`. Use a leading backslash for literal strings beginning
with `@` or `?`. Unknown symbols cause a build error.

The built-in public Android resource map works offline. To extend it, set
`PULSE_FRAMEWORK_APK` to a trusted SDK `android.jar` or `framework-res.apk`
before launching the desktop executable. The selected archive must contain
the Android framework package with ID 1. PulseAPK reads its resource table directly.
The optional path is configured through the environment.

Case-sensitive ZIP paths are retained across filesystems. When two entries
differ only by case, look in `.pulseapk/case-variants/2/` and subsequent numbered
directories for the additional entries. Keep the entry list in order.

Native mode remains experimental. Use Apktool for vendor framework stacks,
complex split projects, or Android values syntax outside these supported
formats. Decode the original APK again after switching backend.
See [2.0.6 disassembly results](benchmarks/archive/apk-2.0.6/README.md),
[Preview 9 DEX assembly and emulator tests](benchmarks/archive/apk-preview9/README.md),
[Preview 8 timings and emulator checks](benchmarks/archive/apk-preview8/README.md),
[Preview 7 results](benchmarks/archive/apk-preview7/README.md) and
[resource compiler tests](benchmarks/archive/apk-preview6/README.md).

## Desktop

[Decompilation](images/desktop/decode.png) and
[Build APK](images/desktop/build.png) share the decoded folder selection.
Drop an APK or decoded directory onto the window to fill the input.
The sidebar and **About** display the Cargo workspace version. **Open license**
opens a local text copy of the GPL, NOTICE and preserved Apache license in the system viewer.
Choose language and theme in **Settings → Appearance**. The console retains filtering
and copying. It shows elapsed time in milliseconds for short jobs and seconds for longer ones, including cancelled jobs. Archive errors distinguish unsafe paths, conflicting entries and damaged files.

## In-app signing

Sign APK and automatic signing after Build APK use in-app signing by default. Standalone
signing accepts unsigned APKs and works without Java or the Android SDK.
Apktool still requires Java for decoding and rebuilding. PulseAPK aligns stored
native libraries to 16 KiB and other stored entries to four bytes, then checks
alignment and the signing certificate before publishing the output.

By default, PulseAPK looks for its current debug identity, then the existing identity under
`rust-preview/`, then the standard
`~/.android/debug.keystore`. If none exists, it creates an unencrypted
debug key in `rust/debug-identity.pem` under the PulseAPK profile.
Keep that file private. An unreadable keystore causes an error. These keys
are for debugging only.

### Signing with your own keystore

1. In **Settings → APK signing**, select **Custom keystore** and browse to a JKS or PKCS#12
   file (up to 16 MiB). Select the file first. Changing it clears the alias and passwords.
2. Enter the key alias exactly as stored and the keystore password. For a JKS
   entry with a separate key password, enter it in the second password field.
   Leave that field blank to use the store password. PKCS#12 uses one password.
3. **Check tools** prints the SHA-256 certificate fingerprint in the console.
   Compare it with the installed app's signing certificate before an upgrade.
   **Save** keeps the path and alias. Re-enter passwords after restarting.
4. Use **Sign APK**, **Build APK**, **Patch APK** or **Rebuild & sign** in
   the Smali explorer. All four use the same in-app signing configuration.
   Errors stop signing without selecting another key. A successful build
   remains available as an unsigned APK if signing fails.

The Java signer and shared debug key are mutually exclusive with a custom
keystore. The tested configuration uses RSA-2048 and Android API 37. Keep
your signing identity backed up separately. A new key with the same alias
cannot replace an existing app signed by an unrelated key.

### Updating apps previously signed with Uber's debug key

Android requires matching signing identities for these updates. Keep the
default local key for new development. For a test app previously signed
with the embedded Uber APK Signer 1.3.0 key, use the following steps.

1. In **Settings → APK signing**, select **In-app signing with Uber’s shared debug key**.
2. Select the pinned Uber APK Signer 1.3.0 JAR or use **Get Ubersigner** once.
   PulseAPK reads this archive as data and never invokes Java for this mode.
3. Choose **Check tools** to verify and cache the key, then **Save**. The
   first signature can also initialize the cache. Both **Sign APK** and
   **Build APK** with signing enabled use the selection.
4. Turn the option off to return to your local identity. The shared test
   key is publicly available, so anyone can sign with it. Never use it for
   production or for installations that must authenticate their publisher.

PulseAPK verifies the archive digest before parsing, then pins both the keystore
and signing certificate. Only the test keystore is cached in the PulseAPK
profile at `rust/uber-1.3.0-debug.keystore`. Once cached, signing needs
neither the JAR nor a JVM. A damaged cache stops signing. To recover, move
only that cache file aside and repeat the import. Existing SDK and local
debug identities remain untouched.

This option cannot replace a custom signing key or the original publisher's
key. See [emulator evidence](benchmarks/archive/apk-2.0.6/upgrades/README.md).

## Patch APK

Choose an APK, an output folder and a new filename. The preview lists the
output paths and the DEX rebuild policy. Existing files are never overwritten.
Signing uses the same key selection as Build APK. Upgrades require a compatible
signing identity.

- Leave **versionCode** blank for an increment of one (1 when absent), enter a
  value from 1 to 2,100,000,000 or select **Keep versionCode**.
- Enter a **versionName** or **App label** to replace the manifest values.
  Blank fields keep the originals. A literal label overrides the application’s
  localized label reference. An activity with its own label keeps that label.
- By default the built-in builder edits the manifest and copies DEX and resource
  payloads unchanged. **Decode Resources** recompiles resource XML and tables.
- **Decode Sources** rebuilds DEX from Smali using the linked PulseDEX library.
  Select **Preserve unmodified secondary dex** to rebuild only classes.dex.
  Leave source decoding off for metadata-only changes.
- Patch fields persist with the selected APK across tabs and restarts. Selecting
  another APK clears its predecessor’s manifest edits and decode options.

On Android 17 ARM64 with 16 KiB pages, the [fixture runner](crates/pulse-workflows/examples/patch_fixture.rs)
processed the [three benchmark inputs](benchmarks/archive/apk-2.0.6/full-verification.txt)
in an isolated profile with no Java, SDK or DEX helper on the build path.
Markor 165, Fossify Calculator 11 and Simple Keyboard 151 passed SDK signature
and alignment checks and reached the foreground after fresh installs.
All four DEX payloads were byte-identical to the input files.

### Debug builds from Android source

Select **Patch APK → Frida · Debug from source**. This mode is independent
of the shared APK picker. It builds a trusted Android source project using
its Gradle wrapper and the configured JDK. It does not modify compiled APKs.

1. Use an Android project with an `app` module, a standard Gradle wrapper
   and a single `:app:assembleDebug` output. The app must provide a debug-only
   Frida runtime that reads the asset `pulse-debug/script.js` via Android's
   AssetManager. PulseAPK packages the script and does not supply the runtime.
2. **Show setup** displays the [Kotlin DSL snippet](crates/pulse-platform/src/source_debug/assets.gradle.kts)
   for the app module's `android` block. The property adds an assets directory
   to the debug source set and redirects that invocation's build directory.
   The desktop leaves Android source files untouched.
3. Choose the project root, then **Hello world sample** or a trusted UTF-8
   JavaScript file up to 256 KiB. The sample logs a greeting and the process
   architecture when the app's runtime executes it. Scripts are packaged in
   plaintext. Never include credentials.
4. **Build debug APK** runs project code. Only build projects you trust.
   PulseAPK checks the debug flag and the exact script bytes. It reports
   the package ID and architectures found in the APK's native libraries.
   This check cannot confirm that the runtime executed the script.
5. The verified APK is saved under `app/build/outputs/pulse-debug/` with a
   unique name. Gradle supplies its debug signature. Enable **Device Tools**
   to select the build for installation and launch. Use **Live app log** to
   follow its current process on the selected device, and cancel to stop.
   Restart the log after relaunching the app.

### Frida scripts in the Pulse test app

The older test controls appear only when the original ARM64 PulseDebugFixture
has been verified on the APK tab. They are independent of source builds.

1. Open the original `PulseDebugFixture-arm64.apk` and go to **Patch APK**.
   The fixture already includes Frida Gadget. Patching reuses it without
   downloading the desktop Frida SDK or adding another copy.
2. Enable **Frida scripts for PulseDebugFixture** on this tab (off by default).
   Choose the sample or a trusted local UTF-8 JavaScript file up to 256 KiB.
   [Hello world](tests/tools/PulseDebugFixture/scripts/hello-world.js) and
   [Step counter](tests/tools/PulseDebugFixture/scripts/step-counter.js) show
   how to provide a title using `PulseFixture.onStep`.
3. Choose a fresh output name, leave signing on and select **Run**. Script mode
   rebuilds the test activity with PulseDEX and uses the selected version options.
   The script runs inside the test app with its permissions when launched.
   The desktop checks the file format but does not evaluate the script.
4. On a dedicated ARM64 emulator, launch the signed fixture's MainActivity.
   Tap the button to advance the counter. The title callback receives the step
   and process ID and returns up to 160 characters of displayed text.

Changing the APK, disabling fixture scripts or restarting the desktop resets
the script selection to **No script**. Always start a new script patch from the
original fixture. See the [runtime tests](tests/tools/PulseDebugFixture/README.md).

### Optional Frida Core SDK

In **Settings → Frida Core SDK**, turn on **Frida version and downloads**,
choose **Install Frida Core SDK**, then **Save**. The switch defaults to
off. Turning it on alone makes no network request. Turning it off hides
the controls and retains the cached files.

PulseAPK downloads the official Frida Core 17.9.5 host devkit for macOS,
Linux or Windows on ARM64 or x86-64. The installer verifies the pinned
SHA-256, stages only the header and static library, and publishes under
the profile's `rust/tools` directory. Repeat installs verify and reuse
the cache. Conflicting SDK files are preserved and reported.

The SDK is a build dependency. It does not modify the running executable
or install anything on a phone. The standard desktop package has no linked
Frida runtime. For a local diagnostic build on macOS, set `kit` to the
installed SDK directory displayed in Settings.

```sh
LIBRARY_PATH="$kit" BINDGEN_EXTRA_CLANG_ARGS="-I\"$kit\"" cargo test --locked -p pulse-desktop --features frida-local-sdk -- --nocapture
```

The `frida-local-sdk` feature uses frida-rust to show the linked version.
The existing `frida-diagnostics` feature instead lets the upstream build
script download a devkit. See the [Android smoke test](tests/tools/PulseDebugFixture/README.md)
for the separate, self-contained fixture and the scope of live testing.

### Debug the Pulse fixture

Install the [current ARM64 debug fixture](tests/tools/PulseDebugFixture/README.md)
on a disposable Android emulator. In **Settings**, enable **Device Tools**
and **Debug org.pulse.fixture (Frida / JDWP)**, then save. Both switches
default to off. Select the emulator under **Device Tools**.

**Java breakpoints** opens the [debugger](images/rust-java-breakpoints.png).
It verifies a live response from the fixture, then uses Android's Java
Debug Wire Protocol (JDWP). The desktop needs ADB. It requires no local
JVM, jdb or Frida SDK.

1. Select one or more source breakpoints. The default is `checkpoint:16`.
   **Trigger checkpoint** or a tap in the test app executes the path.
2. When the app stops, inspect the thread, hit number and activity fields.
   Select a caller in **Call stack** to see the available locals for that
   frame. The activity fields always refer to the stopped activity.
3. **Resume** lets the thread run until the next enabled breakpoint.
   **Disconnect** releases the debugger and removes its temporary ADB
   forward. It leaves the test app open.

**Start debugging** opens the separate cooperative counter controls.
**Step** advances once, **Resume** advances repeatedly, and **Pause**
stops automatic steps. Enter a higher counter value and choose **Run to**
to stop there. Both modes are limited to the Pulse debug fixture.

## Shared APK and Smali explorer

Use **Open File** in the sidebar or drop an APK anywhere in the idle window.
Decompile, Explore Code, Resource Explorer, Patch APK, Sign APK, APK Analyser and Device Tools share that
file. To sign a new build, choose **Use last build**. Build APK and APK
Analyser share a decoded folder. Open an existing folder or choose
**Decompile selected APK** and pick a destination.

[Explore Code](images/desktop/explore.png) indexes the classes across
DEX files and displays one class at a time without decompiling the entire APK.
Filter by class name, package path or descriptor, then click a result or
press Enter for the first match. Find text in the code or copy the class.

### Explore Code workspace

- Press Ctrl+Shift+P (⌘⇧P) for commands or Ctrl+P (⌘P) for **Quick open**.
  Search by class name, partial name or DEX descriptor. Enter opens the
  class in the current tab. Use **+** to open a separate tab.
- **Packages** expands the package tree. Icons distinguish classes and
  interfaces. **Outline** lists methods and fields in the selected class.
- In Java and Smali views, click an identifier to highlight matching tokens.
  Ctrl/⌘-click follows a definition when it can be resolved. Hover over a
  mapped line to see the DEX signature. Use Alt+Left/Right or the mouse
  back/forward buttons to revisit locations. Ctrl/⌘+wheel adjusts the font.
  Each pane keeps the class and method at the top of its viewport in view.
- Open **Problems** in the status bar to check the current Smali class.
  Click a parser error with a line number to edit it. Java and split views
  also list methods with explicit jumps or retained Smali. These entries
  describe the pseudocode and do not imply a build failure.
- The welcome screen accepts APK drops and lists recent files. In Settings
  choose Pulse Cyberpunk (the default), Light, Dracula, Nord, Midnight, Graphite or Dark and save.
- Drag the sidebar divider to change its width. Collapse it to use the icon
  bar. Editor appearance controls adjust the font and background opacity.
- In the Smali editor use **Ctrl+Space** or **Complete Smali** for opcode,
  register and current-class method suggestions. A single match completes
  immediately. Click a suggestion when several match.
- The gutter folds methods, annotations, switch and array payloads and
  nested Java blocks. Find references groups locations by DEX and class.

#### Explore files inside one APK

Choose **Explore Code → APK files**. Open folders, click files or drag a
file by its dotted grip onto a tab or the plus sign. Drag tab grips to
reorder. Return to **Explore Code** to continue editing the same APK.

- Open AndroidManifest.xml for a grouped component and permission list.
  Use **XML** to see the decoded document. Other Android XML files open
  directly in the syntax-highlighted viewer.
- Open resources.arsc and filter by name, value or qualifier (for example
  `[ru`). PNG, JPEG, WebP and GIF entries display a still preview.
- **Hex** shows offsets, bytes and printable ASCII. Entries over 64 MiB
  show a 1 MiB hex preview. Decoded text is paginated and each displayed
  line is limited to 4096 characters.
- The search field uses a case-sensitive literal query against the on-disk
  APK. Results interleave filenames, resource strings, XML and text assets,
  and Smali. Click a match to open its file or class. The search caps each
  group at 1250 hits and reads up to 192 MiB of non-code entries. Partial
  results are flagged. Select Cancel to stop an active search.
- These file previews are read-only. Switching to another APK resets the
  archive tabs and search. No files are extracted into a project folder.

- Click the magnifying glass for APK-wide search, symbol lookup and APK Diff.
  The search field above the code still searches the current class.
- Drag the dotted handle at the top of the class panel toward the other
  side of the editor, or click the arrows. Drag the divider to resize.
  Unpin the panel to hide it after picking a class. Reopen it from the
  toolbar with the side panel icon. These preferences follow the APK session.
- The sliders beside the class path open **Code tools** for appearance,
  formatting, folding, bookmarks and export. Right-click a symbol for
  definition and reference lookup. Right-click in the editor for line edits.
- On Windows and macOS the app uses native menus. Linux keeps the in-window
  menu. Desktop environments that integrate AppImage launcher actions can
  open Explore Code, APK Analyser or Settings directly.

| Smali editor | Windows and Linux | macOS |
| --- | --- | --- |
| Duplicate line or selection | Ctrl+D | ⌘D |
| Toggle line comments | Ctrl+/ | ⌘/ |
| Move lines up or down | Alt+↑ / Alt+↓ | ⌥↑ / ⌥↓ |
| Continue indentation | Enter | Return |

### Editing and signing

1. Choose **Edit** for an existing class in a supported root `classes*.dex`.
   The [editor](images/desktop/editor.png) opens at the current search
   match or visible line. Keep the class descriptor unchanged.
2. Choose **Save** or press Command+S or Ctrl+S. A dot marks modified classes.
   Returning to **View**, selecting another class or APK, reloading, building
   and closing normally also save pending changes. **Restore original** asks
   for a second click before discarding all edits to the current class.
3. Choose **Build APK** for unsigned output or **Rebuild & sign** for both.
   Pick a new unsigned filename, such as `edited.apk`. Signing also creates
   `edited_signed.apk` using the configured signer. Neither output
   overwrites existing files. An unsigned build survives signing failure.

The explorer uses a temporary decoded folder and reassembles only the
modified DEX files. Other DEX files and resource contents pass through
unchanged. The original APK stays intact. The native assembler's format and
size limits apply. A saved edit can still have syntax errors that surface at
build time. Return to the editor to fix them and retry.

### Session restore

The app remembers the active tab, APK, decoded folder, output folders and names,
log filters, selected class, search, viewer scroll position and editor line.
A launch argument for a different APK takes priority. Live device connections,
running jobs, reports and console output are excluded.

Session metadata lives in `rust/session.json` under the PulseAPK local data
directory. Saved class text lives in `rust/smali/<APK SHA-256>.json` in plain
text, up to 64 MiB per APK. Identical copies share edits. If the APK changes
on disk, reload it before building. To clear this history, close PulseAPK
and remove the session file, its backup and the desired edit and draft files.

While the Smali editor is open, PulseAPK checks for unsaved edits every
second and when the window loses focus. Drafts are stored locally in plain
text in `rust/drafts/<APK SHA-256>.json`. The previous revision is kept
beside the draft as `<APK SHA-256>.previous.json`. If the latest draft is
unreadable, PulseAPK tries the previous revision for that class. If both
fail, the APK can still open. Changes since the last successful checkpoint
can be lost. Saving or explicitly discarding a recovered draft clears both
copies.

The [top menu bar](images/rust-menu-bar.png) groups commands under File,
Edit, View, Tools and Help. F10 opens File. Navigate with the arrow keys,
press Enter to choose a command or Escape to dismiss. Empty consoles start
collapsed. **View → Console** shows or hides the panel per tab. The minus
button collapses it without discarding the log.

Use Command on macOS
or Ctrl on Windows and Linux with the following keys.

| Key | Action |
| --- | --- |
| O | Open File |
| Shift+O | Open a decoded folder in Build APK |
| Grave accent | Toggle the console |
| 1–9 | Select a tab in sidebar order (2 opens Explore Code) |
| , | Open Settings |
| Enter | Run the current tab's main action when available |
| S | Save the edited class |
| F | Filter classes in the explorer |
| Shift+F | Find text in the open class |
| G | Go to the next matching line |

## Checking for updates

PulseAPK checks [GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases)
once at startup in the background. A newer stable release shows the installed
and available versions when the app is idle. **Yes** opens the releases page
in your browser. You choose the package and install it yourself. **No** saves
the skipped version in your local profile. The prompt returns only for a newer
version. If GitHub is unavailable, PulseAPK starts normally and checks again
next time.

## Supporting PulseAPK

When there is no update to show, PulseAPK may ask once at startup whether
you would like to support development. **Yes** opens the [donation page](https://yarygintech.com/support-work/)
in your browser. **No** dismisses the invitation. Either choice is remembered
in your local profile across app updates. You can always use **Support Work**
in the sidebar or Help menu. Donations are optional.

## First run

1. In-app APK operations need no downloads. To use an external tool,
   enable it in **Settings**. Apktool and Uber APK Signer each reveal a
   path and download button. The Java section also applies to Gradle builds.
   Leave the Java field empty to use the executable on PATH. Device Tools reveals ADB controls.
   Get Java and Get ADB open the respective providers' download pages.
2. Review any existing paths. Use **Get ApkTool** or **Get Ubersigner**
   to fetch Apktool 3.0.2 or
   Uber APK Signer 1.3.0 individually. Each JAR must match the pinned SHA-256
   before installation or reuse. The other tool path stays unchanged. Use
   **Check tools**, then **Save** to retain your preferences.
3. Select your APK in the sidebar and an output folder in Decompile. Optionally extract
   beside the APK. Each decode uses a separate subfolder. On success, Build APK
   receives the decoded folder. Adjust the suggested destination and APK
   name if needed. With **Sign APK** enabled by default, building `demo.apk` also
   creates `demo_signed.apk` using the selected key. Existing
   outputs are never replaced. If signing fails, the unsigned file remains
   available to retry in the standalone Sign APK screen. Apktool may write
   intermediate files inside the decoded folder. **Open** reveals the output folder.
4. Enable Device Tools and refresh the device list. Choose an online device
   to display its model, Android version, SDK and CPU ABI. **Screenshot** asks
   for a new PNG path before capturing the selected screen once. It saves
   directly to the computer. Offline and unauthorized devices stay in the
   console. Copy copies the filtered console tail, which can contain local
   paths and device identifiers.
5. Drop an APK on any tab, or drop a decoded directory on
   Build APK or APK Analyser. Decode Resources and Decode Sources default
   to enabled. Keep resources enabled for resource review.

PulseAPK reads its current settings first, then the previous `rust-preview` profile,
then original per-user settings and finally settings beside the executable.
Saving writes to `PulseAPK/rust` inside the user's local data directory. Original
settings are left in place. Settings offers all nine languages from the existing
resource catalogs. PulseAPK embeds the catalogs directly.

## Device Tools

Use a test device you own or are authorized to manage. Enable Device Tools in
Settings, choose **Refresh devices** and verify the serial before each action.

- Choose an APK or drop it into Device Tools. **Detect package** reads the
  local manifest without Android SDK build tools. **Install APK** asks
  for confirmation and uses an install or in-place update with `adb install -r`. Signature mismatches leave the installed app in place.
- **All apps** and **Third-party apps** populate the package selector. Type
  part of the name to filter, then pick an app. Alternatively, enter the
  complete package name directly. Launch the app, open its Android settings,
  or view its path. Launch activity accepts a class such as `.MainActivity`.
- Force stop, clear data, uninstall and restart require a separate confirmation
  showing the target device. Clearing data and uninstalling can permanently
  remove local app data. Cancelling an ADB operation cannot reverse work the
  device already performed.
- **Record screen** asks for a new MP4 filename. Recording starts after
  choosing the destination. **Stop and save** requests finalization early.
  The recording is video only, limited to 180 seconds and subject to Android
  screen capture restrictions. Closing the app requests a stop and waits
  for the transfer. Keep the device connected. A temporary device copy is
  removed after transfer. If disconnected, check the console for cleanup
  warnings. Existing local files are never replaced.

## Languages and reports

Select a language in Settings to switch immediately. Save to retain it on
restart. English, Russian, Ukrainian, Spanish, Simplified Chinese, German,
French, Brazilian Portuguese and Arabic cover the desktop controls, device
actions, prompts, common status messages and built-in report labels.
Arabic uses a right-hand sidebar. TXT reports follow the selected language.
JSON retains the existing schema and machine-readable identifiers. External
tool output, technical diagnostics, imported free text, names and license
text retain their original language. Native dialogs follow the host system.
The desktop embeds one UTF-8 JSON catalog per locale from `crates/pulse-desktop/locales/`.
Use the same keys as `en-US.json` and keep all numbered placeholders. The build
rejects duplicate, missing, extra or empty entries and mismatched placeholders.

## APK Analyser

**Scan APK** reads the sidebar selection using a temporary copy and the built-in decoder.
**Scan folder** reads the chosen decoded folder including edits. The Run
shortcut prefers the APK when both are selected. The library checkbox
applies to Smali in the next scan or folder search.

Both scans review the manifest, declared permissions, DEX class and method
counts, Smali structure and available default string resources. They also run
the 104 bundled patterns from `smali_analysis_rules.json`. Each category
counts a matching line once even if several patterns match. Priority comes
from the rule set. A match can be legitimate and requires review. Counts
exclude blank lines and full-line comments. Reports omit matched literals
and code locations for these categories. Click a category row to expand its explanation and counts by DEX.
For a direct APK scan, choose **Explore Code** next to a DEX to
browse its classes. Clear the class filter to browse the entire APK again.
The link checks the APK fingerprint and opens the DEX class list without
selecting a particular match. Scanning takes a temporary copy of the APK.
Folder scans and imported reports have no verified APK link.

SQL and web categories also show up to 10,000 session-only Smali file and
line references per category. For direct APK scans, use **Explore Code**
beside a reference to open the class, scroll to the matching line and
highlight it. The link checks both the APK and class contents. Saved edits
that change the class invalidate the line reference. Copy a reference to locate it in a matching
decode. Paths are relative to the decoded tree, including for temporary APK
scans. Imported reports require a new scan for this detail. Click the same
row again to collapse it.

A partial scan can indicate
unreadable files, remaining raw DEX files or no Smali in scope.

**Find in folder** searches literal text in a decoded folder. Leave the
extension blank to search common source and text formats, or enter an
extension such as `.xml`. Results list file names and line numbers, up to
10,000 rows. The query and matching source text are omitted from exports.

**APK structure** reads a decoded manifest and summarizes Smali files,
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

## Desktop packages

Run `python3 scripts/package-rust.py` on the target host with stable
Rust and Python 3.11 or newer. Linux requires appimagetool. The script writes a Windows
x64 ZIP, Linux x64 or ARM64 AppImage or Apple Silicon app ZIP plus a SHA-256 checksum
under `target/packages/`. The macOS build uses ad-hoc signing for local tests.
The desktop includes the PulseDEX engine, GPL text, Apache license and notices.
Both desktop workflows run manually and verify the checksum and embedded DEX engine. The full workflow also tests generated APKs with the Android SDK on Windows, macOS and Linux x64. Each runner uploads its verified package and checksum
to the run. Select the [draft release option](RUST_RELEASE.md#build-packages-or-prepare-a-draft)
to attach all four packages, corresponding source and checksums to an unpublished GitHub release.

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
PULSE_TEST_APK=/absolute/path/to/fixture.apk cargo test -p pulse-workflows --test roundtrip -- --ignored --exact roundtrip
```

## Remaining work

The current dependency direction
is desktop → workflows → platform → core. Workflows call the platform runner
directly. The console is bounded and may skip output under
load. Cancellation requests termination of the launched tool group on Unix
and uses the child process tree on Windows. Detached processes, abrupt
termination and cleanup on all target platforms still need testing.

## Parity limits

| Area | Remaining differences |
| --- | --- |
| Build and decode | Existing outputs require a new name. The legacy manifest and AAPT2 switches are absent from the pinned Apktool 3.0.2 help. |
| Analyser and patching | APK and folder scans, text search, reports and version-code edits. Frida scripts are limited to PulseDebugFixture. |
| Device Tools | Live device behavior still needs hardware testing. No arbitrary shell, ADB root, remount, APK extraction, live logs or foreground activity inspection. |
| Desktop | Technical diagnostics can be in English. Accessibility, translation quality and full right-to-left behavior need further verification. |
| Distribution | Local macOS ad-hoc signing only. Verify Linux and Windows packages on native runners before release. Distribution signing and notarization require separate verification. |

Desktop workflow artifacts and published releases are distributed separately.

## Resource Explorer release checks

Run `cargo test --locked --workspace` for the generated APK fixtures, including the cross-buffer text search, regex, ICU and XML color tests. Run `cargo test --locked -p pulse-desktop streaming_large_archive -- --ignored` for a temporary 513 MiB stress fixture. Allow 2 GiB of free space.

For a local Flutter round trip, set `PULSE_RC_APKS` to a directory with these three unmodified Android downloads. The test never installs or uploads a file.

| Filename | Version |
| --- | --- |
| localsend.apk | LocalSend 1.19.1 arm64 |
| obtainium.apk | Obtainium 1.7.6 arm64 F-Droid |
| ente.apk | Ente Auth 4.4.27 independent |

Run `cargo test --locked -p pulse-desktop rc_flutter_roundtrip -- --ignored --nocapture`. It changes a PNG and its existing density variants, repacks with a temporary key, compares the signed entries byte for byte and checks that the input digest is unchanged.

To retain the three signed copies for emulator testing, set `PULSE_RC_OUTPUT` to an empty directory before the round trip. Existing files are never overwritten. Unset it for routine tests.

To reproduce the README images, set `PULSE_LOCALSEND_APK` to LocalSend 1.17.0 ARM64 and `PULSE_UI_PREVIEW` to an existing output directory. Run `cargo test --locked -p pulse-desktop release_explorer_frames -- --ignored`. Inspect the package tree and image gallery at 100%, 125% and 150%. The headless Iced renderer simulates scaling on the host. Verify Windows font rendering separately on Windows.

For the isolated Android upgrade fixture, set `PULSE_RESOURCE_ADB` to the adb executable and `PULSE_RESOURCE_EMULATOR` to a disposable emulator serial. Run `cargo test --locked -p pulse-desktop resource_upgrade_emulator -- --ignored`. The test requires that its fixture package is absent.
