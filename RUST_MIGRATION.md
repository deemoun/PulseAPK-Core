# PulseAPK migration to Rust

Planning baseline — main at `96f1d6a`. Keep the plan and implementation on
`codex/rust-gui-migration`. Keep the .NET 8 and Avalonia release working until
the Rust packages pass the acceptance checks below.

## Scope and design decision

Replace both `src/PulseAPK.Core` and `src/PulseAPK.Avalonia` with Rust. Ship one
desktop app without a .NET runtime or web frontend. Retain Java, apktool,
uber-apk-signer and optional ADB as external dependencies. Reimplementing those
upstream projects would change compatibility and requires a separate decision.
Keep user scripts, rules, icons, translations, license and NOTICE as assets.

Start with **Iced** for a Rust GUI. Its message and update model maps each
view model to testable state transitions. Prove the choice with a packaged
prototype before porting every view. Test keyboard and screen reader navigation,
Arabic text and layout, CJK fallback, scaling, large logs, native file pickers
and rendering in a Linux VM. If a blocker remains, compare Slint on the same
prototype, including distribution terms, before committing to a toolkit.

## Proposed Cargo workspace

Add a root Cargo.toml alongside PulseAPK.sln. Pin a tested stable toolchain,
commit Cargo.lock and keep Rust build products under ignored target/. Keep
dependencies directional so tests can run without a window or Android tools.

| Crate under crates/ | Responsibility | Dependencies within the workspace |
| --- | --- | --- |
| pulse-core | Data types, validation, workflow state, errors and interfaces for storage, processes, clock and events | None |
| pulse-platform | OS paths, settings, atomic writes, downloads, process supervision and logs | core |
| pulse-workflows | Application operations, project review, analysis, reporting and device integration | core |
| pulse-desktop | Window, navigation, translations, dialogs, theme, job coordinator and wiring | all three |

Use Serde for JSON, Tokio for background I/O and rfd for native dialogs as
initial candidates. Run CPU-heavy work on bounded workers. Use PathBuf and
OsString through the process boundary. Pass arguments directly, redact secrets
before emitting logs and capture both output streams with bounded buffers.
Give each job an ID, progress events and one terminal result. Ignore stale
events, prevent concurrent writes to the same output, and cancel child processes
and clean up job-owned temporary files on cancellation or exit.

## GUI contract

Preserve the single window, left sidebar, existing terminology, themes and
feature flags. Keep each form's state across navigation. Show validation near
the affected field, current progress and a cancellable job, then a result with
an output location or recovery action. Keep logs selectable and searchable.

| Section | Acceptance example |
| --- | --- |
| Decompile | Choose an APK and destination, see progress, cancel and retry, then open the resulting project in Build or Analyser. |
| Build APK | Rebuild a fixture with and without signing. Verify the output and distinguish build errors from signing errors. |
| Patch APK | Preserve existing choices, profile preferences, user files and stage summaries. Verify compatibility with project-owned test fixtures and failure recovery. |
| Analyser | Open a project, display findings and incomplete coverage, filter results and export compatible reports. |
| Device Tools | Hidden by default. Toggling Settings updates navigation immediately. Test missing ADB, no device, offline and multiple devices with a fake adapter. |
| Settings | Detect tools, browse for overrides, save language, theme and device preference, then restart. |
| About | Show the packaged version, credits, license and project links. |

## Implementation order and exit checks

1. **Capture the baseline.** Run the current Release build and tests on each
   target. Record existing failures separately. Map every test in tests/unit
   to a Rust test or documented replacement, including saved work, path handling,
   command logging, project review and performance. Capture screenshots and
   sanitized, deterministic outputs from owned fixtures. Update TESTING.md to
   reflect the sidebar, Patch APK and optional Device Tools. Record cold launch,
   idle memory, package size and large-project timings on named machines.
2. **Ship an internal vertical slice.** Set up the workspace and CI. Build the
   shell, Settings and Decompile with a fake runner first, then real apktool.
   Package and launch on all three hosts. Verify the toolkit checks above,
   missing Java, non-ASCII paths, cancellation, restart and a read-only install
   folder. Resolve toolkit and packaging issues before expanding the GUI.
3. **Finish shared services and Build.** Port ToolRepository, ToolDownloadService,
   logging and file utilities. Verify downloads against trusted digests where
   available, handle offline operation and retain the previous working tool on
   failure. Add build and signing. Test interrupted writes, collisions, full
   disks and failed child processes. Compare decoded contents and signature
   verification results instead of relying on byte-identical APKs.
4. **Port Analyser and exports.** Inventory smali_analysis_rules.json against
   the proposed regex engine before selecting it. Exercise each rule on positive
   and negative fixtures. Surface unsupported expressions and partial scans.
   Compare results to ReportService, including path, line and category ordering,
   slash normalization, coverage counters, masked evidence and JSON and text
   exports. Include unreadable folders and large inputs in the comparison.
5. **Complete remaining screens.** Bring over existing Patch APK and opt-in
   Device Tools behavior, About and all nine UI languages. Exercise saved
   preferences and custom script compatibility from the baseline commit.
   Run the full workflow twice in one session, then restart. Check keyboard
   focus, translated strings, right-to-left layout and high DPI on each OS.
6. **Qualify and switch releases.** Run the packaging and rollback checks below.
   Review any behavior or performance differences against the baseline. Resolve
   regressions or document accepted differences before switching the default
   build. Update README translations, TESTING.md and contributor instructions.
   Retire the solution, C# projects and .NET-only CI in a separate final change
   after the Rust tests cover their contracts. Keep fixtures and attribution.

## User data and rollback

- Derive legacy locations from SettingsService on each host. Check the per-user
  PulseAPK directory and the executable-adjacent settings.json fallback in
  the same order. Import ApktoolPath, UbersignPath, AdbPath, SelectedLanguage,
  ThemeMode and IsDeviceToolsEnabled. Preserve unknown keys and existing defaults.
- During previews, import a copy into a separate versioned Rust profile once.
  Never overwrite existing scripts, reports, settings or tool caches on import.
  Test malformed JSON, unavailable directories and interrupted migration.
  Write through a temporary sibling and publish atomically. Explain how to
  retry a failed import and where preview-only changes are stored.
- Rehearse installing the preview alongside the stable build, editing preview
  settings and reopening stable with original data intact. Keep the previous
  signed release available. If a release fails validation, restore the old
  packaging workflow and leave the new profile available for recovery.

## Cross-platform delivery

| Existing target | Rust target | Release check |
| --- | --- | --- |
| Windows x64 EXE | x86_64-pc-windows-msvc | GUI launch without a console, icon, Unicode paths, process cleanup and clean-machine startup |
| Linux x64 AppImage | x86_64-unknown-linux-gnu | Build on the oldest supported distribution selected from baseline testing. Check X11, Wayland, dialogs and bundled libraries. |
| Apple Silicon macOS app ZIP | aarch64-apple-darwin | Preserve macOS 11 minimum, bundle metadata, icons, signing, notarization and stapling. Verify launch from Finder and tool discovery outside a login shell. |

Extend .github/workflows/test.yml with formatting, Clippy with warnings denied,
locked workspace tests and native builds. Keep the current .NET jobs during
migration. Run GUI smoke tests in graphical sessions and record manual checks
where hosted CI lacks the target environment. Test packaged apps without .NET
and with Java both missing and installed.

Adapt scripts/build-* and the portable, small, binary and draft-release workflows.
Keep preview artifacts distinct from stable downloads. Derive About, package
metadata and release tags from one version source. Preserve draft-only publishing,
duplicate tag protection, SHA-256 checksums and release notes. Verify all three
downloads from the same commit before approving cutover.

**First implementation milestone:** a downloadable internal build for each
target that imports a copied profile, decompiles a sample APK, cancels cleanly
and reopens with saved settings. Use those results to estimate the remaining
work and confirm the GUI choice.
