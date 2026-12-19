# PulseInspect

A Rust library and CLI for inspecting a single Android APK. Open a local file or pass a byte slice to get a deterministic inventory, size breakdown and technology hints with supporting paths. No Java, Android SDK, network calls or app execution at runtime.

[crates.io](https://crates.io/crates/pulse-inspect) · [API documentation](https://docs.rs/pulse-inspect/1.0.0/pulse_inspect/) · [Download binaries](https://github.com/deemoun/pulse-inspect/releases/tag/v1.0.0) · [GPL-3.0-only](LICENSE)

## Install

Download the archive for your operating system and CPU from the release page, extract it and run `pulse-inspect --help`. To install the CLI from source with Cargo and a C toolchain, run

```sh
cargo install pulse-inspect --version 1.0.0 --locked
```

## Try the CLI

From the repository root, with stable Rust, Cargo and a C toolchain installed, run:

```sh
cargo run --release --locked -- app.apk
cargo run --release --locked -- app.apk --top 5
cargo run --release --locked -- app.apk --json > report.json
```

The executable is `target/release/pulse-inspect` on macOS and Linux, or `target\release\pulse-inspect.exe` on Windows. Text mode lists the ten largest compressed payloads by default. Use `--top 0` to hide them. The default JSON report contains all entries, so `--json` and `--top` are mutually exclusive. Exit codes are 0 for success, 1 for an inspection or output error and 2 for invalid arguments.

## Highlights for 1.0.0

[Release notes](RELEASE-1.0.md) · [Changes](CHANGELOG.md) · [Migration guide](MIGRATION.md) · [Benchmarks and coverage](VALIDATION-0.9.md) · [Workspace example](examples/workspace.rs)

```sh
cargo run --release --locked -- app.apk --framework capabilities
cargo run --release --locked -- app.apk --framework summary
cargo run --release --locked -- debug.apk --framework components
cargo run --release --locked -- debug.apk --framework types
cargo run --release --locked --example workspace -- app.apk
```

- Start with `PulseInspect::open` and check `capabilities()`. Use `global_search`, `Key::breadcrumbs`, `bookmark`, `restore` and `preview` to navigate. `stream_documents` delivers partial results and `export_queue` copies selected files in bounded chunks.
- Inspect Flutter debug types with `Kernel::types` (v60 only), group descendants with `widget_tree`, and read explicit JSON routes and translation files. The component index recognizes revisions 54, 60, 69, 74, 75, 77 and 82.
- Explore Unity references with `unity_target`, `scene_path`, `scene_diff`, `shader_info` and `prefab_details`. Export unrotated sprite rectangles and meshes with normals, UVs and an optional PNG base color texture.
- For large compressed libraries, choose `Backing::Persistent` with the indexed feature to reuse Deflate checkpoints on disk. The first pass still reads the entire stream.

## Additional features

- **Desktop** — expand folders and documents on demand with `desktop::Key`, follow local links with `expand`, search selected documents with `search_documents`, and use `preview` for media or document rows. The [worker example](examples/desktop.rs) returns data to the UI thread. Scope saved IDs to one APK. Row ordinals can change after a rebuild. The [Index schema](src/index.schema.json) covers summary caches. `refresh_index` rebuilds stale 0.7 summaries from the current APK.
- **Flutter** — `Kernel::analyze` adds superclass edges, imports, exports, aliases and widget discovery. Direct superclass resolution skips complex annotations and generic declarations it cannot decode. `flutter(true)` checks implemented plugin interfaces and name candidates. Use `asset_references` for resolved manifest paths and `Framework::compare` for version, plugin and file changes. AOT snapshot records include file and virtual locations. Opening a v7 Rive member returns selected artboards, animations and state machine records up to the first unsupported property.
- **Unity** — `deep::typetree::tree` selects a serialized schema by object ID. `Session::typed_object` reads supported fields, arrays and references in formats 17–22. Stripped schemas still require a supplied layout. `hierarchy`, `prefabs`, `asset_links` and `object_diff` expose local relationships and changes. IDs can be reassigned across builds. `model` handles multiple triangle submeshes and selected fixed-width skin data. OBJ and binary glTF exports represent static meshes. GLB now also includes available normals and UVs. `preview_wav` encodes up to three seconds. Use `audio` for the original supported stream and `texture` for PNG.
- **Native** — `PagedElf::open` reads stored ZIP entries directly and streams compressed entries to scratch. `open_with` supports a caller-managed private cache directory. Cache entries contain expanded libraries. Keep the directory private and manage disk retention in the host. Size and CRC detect accidental changes. Use `first_window` and `preview_window` with a previously verified APK identity for early rendering. Partial reads cannot verify a full payload checksum. `cached_page`, `set_row_budget`, `prefetch` and `metrics` support scrolling.
- **Optional readers** — feature `mmap` expands compressed input into a bounded anonymous mapping. Feature `indexed` builds temporary Deflate checkpoints. Both are opt-in. See the [benchmark tables and limitations](VALIDATION-0.8.md) before choosing a strategy.

```sh
cargo run --release --example desktop -- app.apk
cargo run --release --example resume -- app.apk lib/arm64-v8a/libapp.so
cargo run --release -- debug.apk --framework kernel
```

## Desktop API

Use `PulseInspect` for a file on disk. Opening validates the ZIP directory and binary manifest. The reader expands each requested root entry into memory. Use `deep::Session` for nested paths such as `bundle!/level0` and Unity object views.

```rust
use pulse_inspect::{PulseInspect, InspectResult};

fn summary(path: &std::path::Path) -> InspectResult<()> {
    let mut apk = PulseInspect::builder()
        .memory_limit_mb(128)
        .parallelism(2)
        .open(path)?;
    let files = ["AndroidManifest.xml"];
    let first = apk.index(&files, None)?;
    let second = apk.index(&files, Some(&first))?;
    assert_eq!(second.reused, 1);
    Ok(())
}
```

- `PulseInspect::open(path)` uses the defaults. Match `InspectError` variants with a wildcard for future additions. The older `Inspector` and `deep::Session` retain their existing errors.
- `document` caches selected expensive documents. Inspect `cache_usage` or call `clear_cache`. The memory setting budgets inputs and retained documents. Decoder scratch space and caller-owned handles can increase process RSS.
- Serialize `Index` with Serde for reuse across runs. Keep caches local and trusted. Reuse checks the schema, parser revision and SHA-256 of each expanded entry. Compare with `old.diff(&new)`. Framework footprint reports instead compare ZIP CRC and size for quick change hints.
- Use `Builder::progress` and `Builder::cancellation` with a shared `deep::Control`. Progress callbacks can run on worker threads. Cancellation is cooperative between chunks and parsing stages. With feature `async`, `open_async` and `run_async` move blocking work onto Tokio's blocking pool.
- For library clients set `default-features = false` and add the features you use. `full` enables `flutter`, `unity`, `native`, `media` and `react`. The default `cli` includes `full`. Existing clients that disabled defaults in 0.6 should explicitly enable `full` for the same readers. Rust 1.89 is the baseline. Optional `lottie` needs Rust 1.92 or later.

```sh
pulse-inspect app.apk --framework flutter
pulse-inspect debug.apk --framework kernel
pulse-inspect app.apk --framework unity
cargo run --example lazy --no-default-features -- app.apk
```

**Flutter** — `flutter(true)` includes DEX plugin name candidates. Pass `false` to skip DEX. The report includes engine evidence, build hints, snapshot headers and package assets. `kernel::Kernel::parse` indexes single-component debug Kernel v54, v60, v69, v74, v75, v77 and v82, including declarations, library dependencies, partial reads and package groups. Synthetic properties are field candidates. This reader cannot recover Dart source from release AOT. `localization_diff` compares flat string resources, `rive_header` reads version, ID and property keys, and `lottie_frame` renders a small asset-free animation to RGBA.

**Unity** — `unity()` groups engines, assemblies, metadata and assets. Use `Document::assemblies` with `namespaces` for managed code. The existing IL2CPP layouts cover selected 24, 27, 29, 31 and 108 records. Check record widths before assuming support for another variant. `Session` adds `transform`, `behaviour` with caller-supplied aligned fields, `sprite` with local atlas lookup, `mesh_data` for inline float32 positions, normals and UV0, `material_properties`, `rotation_tracks` for uncompressed modern quaternion curves, and `waveform` for up to three seconds of supported audio. Texture previews include selected ASTC, ETC and BC formats. External sprite atlases are limited to sibling files. Animation supports uncompressed quaternion, Euler, position and scale curves in selected modern clips.

See [0.7 validation](VALIDATION-0.7.md), [the API example](examples/lazy.rs) and [the corpus checks](examples/frameworks.rs).

## Explorer

Use one `deep::Session` per APK. These views return data for a desktop client and work without a windowing toolkit.

```sh
pulse-inspect app.apk --tree
pulse-inspect app.apk --catalog Material --progress
pulse-inspect app.apk --open AndroidManifest.xml --resource
pulse-inspect app.apk --open 'assets/resources.zip!/theme.json'
pulse-inspect app.apk --open assets/a.txt --diff-file assets/b.txt
pulse-inspect app.apk --open assets/index.android.bundle --function 1 --readable
pulse-inspect app.apk --open assets/bin/Data/level0 --scene
pulse-inspect app.apk --open 'assets/bin/Data/unity default resources' --mesh 10200
pulse-inspect app.apk --open 'assets/bin/Data/unity default resources' --material 10100
pulse-inspect app.apk --dot arm64-v8a
pulse-inspect app.apk --abi-diff libc++_shared.so arm64-v8a x86
pulse-inspect app.apk --elf lib/arm64-v8a/libapp.so --paged
```

Paths and object IDs vary between packages. Check the inventory first. The following features cover the 38 development goals.

| Area | Rust entry points and scope |
|---|---|
| 1–3. Files, technologies and search | `children`, `tree` and `index` group virtual paths and index selected resource text, managed records and native symbols. CLI catalog selects common extensions, up to 64 MiB per member and 32 MiB of index records. Check warnings. DEX instruction search belongs to a separate DEX reader. |
| 4–6. Links and previews | `follow` handles local anchors and archive paths. `preview` returns XML including Android binary XML, JSON, text, hex, image thumbnails, SVG rasterizations, font samples or up to three seconds of PCM from supported WAV, FLAC, MP3 and Ogg Vorbis streams. SVG external images are disabled. |
| 7–10. Nested files and state | ZIP/JAR/AAR members use `!/` up to three levels. `export_selected` uses unique flat names in a new directory. `changes` returns byte ranges. `Workspace` stores tabs, cursors, selection and bookmarks. |
| 11–14. Flutter | `flutter_tree` groups discoverable package assets, extensions and localization files. `translations` reads flat ARB/JSON strings. `unit_bytes` opens a Kernel library by its row in the document. Compiled translations and original Dart source are not reconstructed. |
| 15–18. Unity | `scene` returns parent and component references. `material` exposes shader and texture slots for use with `texture`. `geometry` reads a single inline uncompressed, unskinned triangle submesh with one vertex stream and float32 positions. `namespaces` groups classes, methods and Mono fields. `il2cpp_fields` loads individual class fields on demand. |
| 19–20. JavaScript | `readable` adds register-level pseudocode for common Hermes operations and preserves the original rows. `module` opens Metro text or RAM modules by ID, with optional UTF-16 source-map lookup for text bundles. |
| 21–24. Native navigation | `Native::row_at` synchronizes hex offsets with decoded instructions. `groups` groups functions by demangled scope. `source_line` resolves DWARF line numbers when present. `Report::native_dot` emits a Graphviz dependency graph. |
| 25–28. Native details | `compare_abi` compares exported symbols and byte counts. Section and function sizes are available through `sections` and `symbols`. `symbol_help` and `Instruction::help` supply short offline hints. |
| 29–32. Loading and indexing | `PagedElf` opens a stored ELF directly or streams a compressed member into temporary storage, reads code windows on demand and demangles visible function search results only. `Catalog::save` and `restore` bind local results to the APK digest and crate version. Store caches privately as they contain application text. Index callbacks deliver batches in path order. |
| 33–38. Integration | `Operations`, `Control` and `Event` share progress and cancellation across inspection, native loading, documents, indexing and export. Use typed `Target`, `Preview` and scene records for UI state. `Budget` and the index byte allowance bound components, not total RSS. Indexing uses up to four scoped workers. [Benchmarks and validation](EXPLORER-VALIDATION.md) compare the versions. |

Call synchronous methods from a worker. Cancellation is cooperative between stages, chunks, files and indexed rows. One parser call can run to completion. Cancelling an export leaves completed files on disk. Use `--paged` for a smaller working set and `--offset` for code windows. A compressed ELF must still be decompressed completely. Full metadata and DWARF use the in-memory reader.

See [the integration example](examples/studio.rs) for progress, cancellation, search, cache and navigation.

## Native Explorer

Open one library directly from an APK. The first command lists the ELF sections and segments, dependencies, framework role and symbol counts. For code, use the decimal offset of an executable section or a known function address. Use the returned `next` offset for subsequent pages.

```sh
pulse-inspect app.apk --elf lib/arm64-v8a/libapp.so
pulse-inspect app.apk --elf lib/arm64-v8a/libapp.so --symbol-query Dart
pulse-inspect app.apk --elf lib/arm64-v8a/libapp.so --offset "$OFFSET" --count 50
pulse-inspect app.apk --elf lib/arm64-v8a/libapp.so --va "$ADDRESS" --count 50
pulse-inspect app.apk --elf lib/arm64-v8a/libapp.so --hex 0 --count 16
```

ARM64, ARM/Thumb, x86, x86-64 and RISC-V use the ELF machine and class. ARM32 mapping symbols distinguish code from data when available. Pass `--isa thumb` or `--isa arm` for stripped ARM32 libraries. Unsupported bytes are shown as raw data. Add `--large-native` for selected libraries between 64 and 192 MiB.

```rust
use pulse_inspect::code::Native;

fn first_page(apk: &str, member: &str) -> Result<(), Box<dyn std::error::Error>> {
    let lib = Native::from_apk(apk, member, 64 << 20)?;
    let text = lib.sections.iter().find(|s| s.name == ".text").ok_or("no .text")?;
    let page = lib.page(text.offset, None, 100)?;
    for row in &page.rows {
        println!("{:#x}  {}", row.address, row.text);
    }
    Ok(())
}
```

For a desktop client, `Arc<Native>::spawn` schedules one page. Cancel stale jobs and persist `Navigation` alongside the APK identity. A page holds up to 4,096 rows. The LRU retains up to 16 pages and 8,192 rows. The ELF reader opens only the requested ZIP member and keeps its full contents in memory. Use the inventory API for APK-wide checks.

Unity previews write new files only. Supply the object ID from the asset inventory. Source map coordinates start at zero.

```sh
pulse-inspect game.apk --open assets/bin/Data/sharedassets11.assets --texture 3 --preview icon.png
pulse-inspect game.apk --open assets/bin/Data/sharedassets14.assets --audio 2 --preview clip.ogg
pulse-inspect app.apk --open assets/public/js/code-editor.js.map --position 1:50
```

See [decoder comparisons, tested formats, benchmarks and limits](NATIVE-VALIDATION.md).

## Deep analysis

Use a session when opening one member at a time. Ordinary reports keep schema 3. Deep commands produce a separate JSON document with a path, typed records and diagnostics. They never run the application.

```sh
pulse-inspect app.apk --open assets/flutter_assets/AssetManifest.bin
pulse-inspect app.apk --open assets/flutter_assets/assets/img/logo-128.png --thumbnail preview.png
pulse-inspect app.apk --open 'assets/bin/Data/data.unity3d!/level0'
pulse-inspect app.apk --open assets/bin/Data/Managed/Assembly-CSharp.dll
pulse-inspect app.apk --open assets/bin/Data/Managed/Metadata/global-metadata.dat
pulse-inspect app.apk --open assets/index.android.bundle --function 0
pulse-inspect app.apk --search MaterialIcons
pulse-inspect app.apk --search Main --member assets/index.android.bundle
pulse-inspect app.apk --open assets/flutter_assets/FontManifest.json --export fonts.json
```

```rust
use pulse_inspect::deep::Session;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = std::fs::read("app.apk")?;
    let session = Session::new(&bytes, Default::default())?;
    for child in session.children("assets/")? {
        println!("{child}");
    }
    let doc = session.open("assets/flutter_assets/FontManifest.json")?;
    for item in &doc.items {
        println!("{} {} {:?}", item.kind, item.name, item.links);
    }
    Ok(())
}
```

### Framework documents

| Family | Supported inspection |
| --- | --- |
| Flutter | Binary StandardMessageCodec asset maps and JSON manifests, font families and variants, gzip license sections and package names, VM and isolate snapshot headers, feature flags and build-mode candidates, Kernel component and library offsets. |
| Unity | UnityFS directories and nested files, SerializedFile versions and object IDs, scene GameObjects and component links, asset names, class IDs and sizes for textures, audio, materials and text. Mono PE/CLI type and method names, IL2CPP image, namespace, class and method inventories. |
| React Native | Hermes v89, v90 and v93–96 headers, function metadata, UTF-8/UTF-16 string tables and single-function disassembly. Metro text modules and indexed RAM records, formatted JS, source map v3 paths and embedded sources including indexed maps. |
| Resources | UTF-8 text, JSON and ARB, PNG/JPEG/GIF/WebP thumbnails, raw payload export. |

### GUI integration

- Keep the input alive for the session. Opening it validates the manifest and ZIP inventory. Documents load lazily. The CLI reads the full APK into memory on each invocation.
- Use `children` for directories and UnityFS mounts. Use `open` for cached documents. `Item.links` contains member paths and record references. `Document::resolve` resolves local class, string and Unity object references. External references remain identifiers.
- `search_all` covers APK assets, DLLs, Dart payloads and selected UnityFS children. `search` takes explicit members. The CLI caps matches at 500 and returns zero-based item indices grouped by path. Failed probes retain their error.
- `parallel` processes selected documents on up to two scoped threads. Call it from a worker because it waits for completion. `decode_function` reuses caller-held HBC bytes when browsing multiple functions.
- Use `Document::export` for JSON, `Session::export` for original bytes and `thumbnail` for a PNG. File exports require a new destination. Source text and license data can appear in reports.
- Default budgets allow 64 MiB per member, 128 MiB per expanded UnityFS bundle and approximately 64 MiB of cached documents. The cache retains at most 128 documents. Limits also apply to decoded records (250,000 per document), license expansion (16 MiB), and JS formatting (16 MiB). These limits do not bound total RSS, especially with caller-held documents or parallel work.

### Compatibility

Build modes are inferred from Kernel and snapshot flags. A profile candidate needs further verification. The Kernel reader indexes libraries without reconstructing Dart source. Unity scene reading targets modern little-endian player data. Mono supports compressed metadata tables. IL2CPP supports selected fixed v24/v27/v29/v31 records and the tested compact v108 layout (72-byte types, 32-byte methods, 54-byte images). Other layouts may return a diagnostic. Asset browsing lists serialized records without rendering Unity scenes. Source map lookup resolves generated line and column pairs offline. The session supports one UnityFS nesting level.

See [validation and benchmark results](DEEP-VALIDATION.md) and the [Rust verification example](examples/deep.rs).

## Framework Explorer

```sh
pulse-inspect app.apk --explore --json
pulse-inspect app.apk --explore --full-js --json
pulse-inspect app.apk --native --symbols --abi arm64-v8a
pulse-inspect app.apk --graph --json
pulse-inspect app.apk --sizes
pulse-inspect old.apk --compare new.apk --progress
```

- `Report.explorer` groups Flutter fonts, package assets, kernel and snapshot files, Unity assemblies, metadata and resources, and React Native bundles. Dart AOT snapshot symbol sizes live in `ElfInfo.dart_snapshots`. Flutter package names cover only packages shipping namespaced assets. Scripting backends are hints, especially for mixed apps.
- Metro and Hermes are detected from bundle markers. Text JS previews retain up to 4096 UTF-8 bytes per file. Set `Inspector.js_preview_bytes` to zero to omit them. Use `--full-js` only when you want source text in the output. Bytecode is identified without decompiling it.
- SDK paths come from DEX class definitions and packaged markers. Rules include Firebase, Crashlytics, Sentry, Adjust, AppsFlyer, AdMob, Facebook, ML Kit, Google Maps, Mixpanel, Amplitude and OneSignal. Presence cannot establish active use. Kotlin Multiplatform metadata can belong to a dependency. Check `explorer.incomplete` for skipped or unreadable probes.
- Match each detection's `signals` to `evidence` by index. A possible match has one signal family. A likely match has two or more. Repeated ABI copies count once.
- Graph edges refer to indices in `Report.native` or the standalone graph's nodes. Each DT_NEEDED is matched against same-ABI file names and SONAMEs. External, missing and ambiguous targets may be unresolved. This is a static candidate graph.
- Size groups partition ZIP payload bytes. Engine attribution uses conventional library names. Use `old.compare(&new)` to compare framework, SDK, version and library inventories. Common ELF paths use uncompressed SHA-256. Unverified paths are reported separately.
- For a GUI, call `Inspector::default().spawn(path)?` once, poll `job.progress()` and `job.is_finished()`, then consume `job.join()`. Call `job.cancel()` or drop the handle to request cancellation. Synchronous clients can return false from the `inspect_with` callback. Checkpoints occur between read chunks, inventory batches, framework probes, DEX class batches and libraries. Parsing an individual ELF or inflating a member can delay cancellation. CLI progress goes to stderr.

## Native Library Explorer

```sh
pulse-inspect app.apk --native
pulse-inspect app.apk --native --abi arm64-v8a --library libreactnative.so
pulse-inspect app.apk --native --needs libjsi.so --abi arm64-v8a --json
```

The first command lists all packaged shared libraries. The second selects a file name in a specific ABI directory. The third returns a JSON array of direct dependents. Filters are exact, case-sensitive and combined. Use the executable path above if the CLI is outside your PATH.

Each result includes a path, ABI directory and sizes. A parsed library has an ELF architecture, bitness, byte order, ABI comparison, optional SONAME and GNU build ID, direct dependencies and minimum load-segment alignment. This alignment alone cannot establish Android page-size compatibility. Missing system libraries in the APK are normal. An invalid or skipped entry keeps its path and reason. Use [the native example](examples/native.rs) for Rust filtering.

## Use the library

Add the crate to your Cargo.toml. Disable the default CLI feature to omit Clap and the executable.

```toml
[dependencies]
pulse-inspect = { version = "1.0", default-features = false }
```

```rust
use pulse_inspect::{inspect, Category, Error};

fn main() -> Result<(), Error> {
    let report = inspect("app.apk")?;
    println!("{} · {} bytes", report.manifest.package, report.apk_bytes);
    for file in report.files(Category::Dex) {
        println!("{} · {} packed bytes", file.path, file.packed);
    }
    for hit in &report.detections {
        println!("{} ({:?}) {:?}", hit.technology, hit.confidence, hit.evidence);
    }
    Ok(())
}
```

Use `inspect_bytes(&bytes)` for data already in memory. The returned report owns its strings, derives `serde::Serialize` and can outlive the input. For custom budgets see [inventory.rs](examples/inventory.rs).

## Reading a report

- `schema_version` is 3. Consumers should allow additional fields and new technology IDs.
- `manifest` contains the application ID, split name, literal version name, combined version code and SDK levels. Missing values are null. Version names stored as resource references are not resolved.
- `apk_bytes` includes headers, padding and any signing block. `total` and `breakdown` count non-directory payloads. Use the same denominator when comparing packed or unpacked sizes. ABI subtotals overlap the native category.
- `entries` lists paths in lexical order. `largest(n)` ranks by packed bytes and then by path. The inventory describes filenames. Check `native` for ELF metadata and ABI mismatches. APK signatures are not verified.
- `detections` lists each technology once. A **possible** match has one marker family. A **likely** match has at least two. Each family contributes one example path, even if the same library ships for several ABIs. These are heuristics. A bundled SDK may be unused, renamed or distributed across split APKs. No matches means no recognized markers.
- `native` exposes all library inspections. Use `report.libraries(abi)` and `report.dependents(abi, soname)` to filter them.
- `components` lists component, version and source path. Multiple versions can come from the same file. The `versions` map retains individual META-INF version labels for callers of 0.1.
- Flutter SDK candidates come from matching a known engine revision against a bundled table of 81 stable Flutter tags (3.22.0 through 3.50.3). Shared revisions return multiple candidates. Dart SDK banners are reported independently. Missing or custom revisions can leave the Flutter version unknown.
- Unity labels come from UnityFS or serialized player headers. React Native detection recognizes the literal stable Kotlin ReactNativeVersion map when preserved. Hermes bytecode numbers are format revisions. Obfuscation, alternate layouts and prereleases can leave the framework version unknown.
- Kotlin Coroutines, AndroidX, Room and Compose markers describe their own components. See [validation and sample releases](VALIDATION.md).

### Supported hints

| Group | Recognized components |
| --- | --- |
| Android | Kotlin metadata, Kotlin Multiplatform, Jetpack Compose |
| Cross-platform | Flutter, React Native, Hermes, NativeScript, Qt, Python, Chaquopy |
| Games | Unity, IL2CPP, Mono, Godot, Unreal Engine, Cocos2d-x |
| Managed | .NET for Android, Xamarin.Android, .NET MAUI |
| Web | Cordova, Capacitor, Ionic, packaged web entry points |

For example, `lib/arm64-v8a/libflutter.so` together with `assets/flutter_assets/AssetManifest.bin` produces a likely Flutter match. A generic `libapp.so` alone produces none. See [detection rules](src/detect.rs).

## Scope and limits

The path API reads the file into memory. Default limits are 512 MiB of input, 200,000 ZIP records and 8 MiB for the binary manifest. Native inspection defaults to 64 MiB per member and 256 MiB in total, in lexical order. Use `Inspector { max_native_bytes: 0, ..Default::default() }` to skip ELF parsing. This also skips the Dart and Flutter engine checks.

Use `--large-native` for engine-heavy APKs. It raises the per-ELF and aggregate limits to 192 and 768 MiB, and the approximate symbol storage budget from 32 to 128 MiB. Each library gets at most one eighth of that budget. Check `symbols_truncated` on parsed libraries.

Optional version probes read up to 128 bytes per META-INF marker, 16 MiB per Unity file and 48 MiB for the Android bundle. JS probes cover up to 32 bundles and 64 MiB combined. PulseInspect examines at most 16 DEX files with a 32 MiB individual and 96 MiB combined budget. Large or unreadable optional sources may yield no version. ZIP sizes are declared values. CRC checks cover decoded data only. These budgets limit input sizes, not peak process memory.

The inspector rejects missing or unreadable binary manifests, ambiguous paths, duplicate names, incomplete directory counts, overlapping files and oversized inputs. Inspect a split APK separately. Android App Bundles, plain XML projects, decompilation and runtime inspection are outside 0.8.0.

## Development

```sh
cargo test --locked
cargo test --no-default-features --locked
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo doc --locked --no-deps
cargo run --example inventory --no-default-features -- app.apk
```

Tests build their own ZIP containers and binary XML in memory. They require no external APKs. See [the design notes](DESIGN.md) for dependency choices and validation.

## License

Copyright © 2026 Dmitry Yarygin.

PulseInspect is free software. You may redistribute and modify it under the terms of version 3 only of the GNU General Public License, as published by the Free Software Foundation.

PulseInspect is distributed without any warranty, including the implied warranties of merchantability or fitness for a particular purpose. See the [full license](LICENSE) for details.

Third-party dependencies retain their respective licenses.
