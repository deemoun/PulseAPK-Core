# Testing PulseAPK

## Desktop automated tests

Run both suites from the repository root. The DEX helper has a separate Cargo workspace.

```sh
cargo test --workspace --locked
cargo test --manifest-path tools/pulse-dex/Cargo.toml --locked
```

The default tests use temporary files and generated inputs. They cover desktop navigation, settings, localization, update and donation prompts, device state, reports, folder builds, patching, signing, cancellation and Smali reassembly. They run without a connected device or Android SDK.

## Android and package checks

For the same fixture checks as desktop CI, set `ANDROID_HOME` to an SDK with Android 35 and Build Tools 35.0.0. Install Java 21 and build the desktop package for your OS before running the last command.

```sh
python scripts/test-rust-android.py
python scripts/test-rust-resources.py
python scripts/test-rust-package.py
```

The package check uses the bundled DEX helper and a generated two-DEX APK. It saves a Smali edit, restores the desktop session, rebuilds, reverts the original edit and opens the rebuilt APK in a fresh session. It also checks folder builds and patch modes.

Other ignored tests have individual prerequisites such as a running emulator, a particular fixture or network access. Check their ignore annotations before running them individually.

## Legacy .NET checklist

Use this quick checklist to confirm PulseAPK is functional after setup or a code change.

## 1) Environment & Launch

- [ ] `dotnet build` completes without errors.
- [ ] `dotnet run` starts the application successfully.
- [ ] The app opens with top navigation visible: **Decompile**, **Build**, **Analyser**, **Settings**, **About**.

## 2) Settings Validation

- [ ] In **Settings**, Java is detected (or a clear warning is shown if missing).
- [ ] `apktool.jar` path can be set manually.
- [ ] `uber-apk-signer.jar` path can be set manually.
- [ ] Saving settings persists after restarting the app.

## 3) Decompile Flow

- [ ] Select a test APK in **Decompile**.
- [ ] Choose an output folder.
- [ ] Run decompilation and verify it completes without crash.
- [ ] Confirm expected output files/folders are created (e.g., `AndroidManifest.xml`, `smali/`).

## 4) Analysis Flow

- [ ] Open **Analyser** and select the decompiled project folder.
- [ ] Run Smali analysis.
- [ ] Verify findings/results render in the UI.
- [ ] Export/save the analysis report successfully.

## 5) Build & Sign Flow

- [ ] In **Build**, select a valid decompiled project folder.
- [ ] Build APK and confirm output APK is generated.
- [ ] Enable signing and run build/sign again.
- [ ] Verify signed APK output is created without errors.

## 6) Basic Stability Checks

- [ ] Repeat one full cycle (**Decompile → Analyse → Build**) without restarting.
- [ ] Trigger at least one expected validation error (e.g., missing path) and confirm message is clear.
- [ ] Close and reopen app; confirm it starts cleanly and keeps prior settings.

## 7) Unit Tests (Optional but recommended)

- [ ] Run unit tests:

```bash
dotnet test
```

- [ ] Confirm all tests pass.

## 8) Packaging Scripts (Optional)

Use the repository scripts to validate distributable builds:

- [ ] Build Linux AppImage using `scripts/build-appimage.sh`.
- [ ] Build Windows binary using `scripts/build-windows-exe.sh` (bash) or `scripts/build-windows-exe.ps1` (PowerShell).


## Real APK acceptance and performance

The Release matrix configures the Android toolchain and exercises a resource-bearing APK through decode, literal search, rebuild, signing, signature verification and package identity verification. The fixture runs locally when all four environment variables below are set.

| Variable | Local path |
| --- | --- |
| `PULSE_ANDROID_BUILD_TOOLS` | Android SDK Build Tools directory containing aapt2, dexdump and lib/apksigner.jar |
| `PULSE_ANDROID_JAR` | Platform android.jar |
| `PULSE_APKTOOL` | Apktool 3.0.2 JAR |
| `PULSE_SIGNER` | Uber APK Signer 1.3.0 JAR |

Use a JDK on PATH. Run `dotnet test PulseAPK.sln -c Release --filter FullyQualifiedName~AndroidWorkflowTests` for the real-tool checks. Missing toolchain configuration appears as a skip.

For isolated search measurements run `dotnet test PulseAPK.sln -c Release --filter Category=Performance --logger "console;verbosity=detailed"`. This uses generated files, records process working set and service timings, and checks result counts and cancellation. Compare timings on the same machine and filesystem.
