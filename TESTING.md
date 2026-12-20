# Testing PulseAPK

## Desktop automated tests

Run the workspace tests from the repository root, including the embedded DEX integration tests.

```sh
cargo test --workspace --locked
```

The default tests use temporary files and generated inputs. They cover desktop navigation, settings, localization, update and donation prompts, device state, reports, folder builds, patching, signing, cancellation and Smali reassembly. They run without a connected device or Android SDK.

## Android and package checks

For the same fixture checks as desktop CI, set `ANDROID_HOME` to an SDK with Android 35 and Build Tools 35.0.0. Install Java 21 and build the desktop package for your OS before running the last command.

```sh
python scripts/test-rust-android.py
python scripts/test-rust-resources.py
python scripts/test-rust-package.py
```

The package check uses the embedded PulseDEX engine and a generated two-DEX APK. It saves a Smali edit, restores the desktop session, rebuilds, reverts the original edit and opens the rebuilt APK in a fresh session. It also checks folder builds and patch modes.

Other ignored tests have individual prerequisites such as a running emulator, a particular fixture or network access. Check their ignore annotations before running them individually.

## Engine selection

1. With Apktool off, decompile a test APK. Confirm the In-App badge beside Run
   and Build APK. Enable Apktool and check that this folder still builds in-app.
2. In Settings, select or download the Apktool JAR, save and restart. With Java
   installed, decompile the original again. Confirm the Apktool badge and the
   presence of `apktool.yml` in the new folder.
3. Build that folder and verify the Apktool output. Disable Apktool. The folder
   should now show a disabled build action with instructions to enable Apktool.
4. Verify that Explore Code, Resource Explorer and Patch APK still use In-App.
   Changing the signing provider should affect only the signer.

To run the external tool integration test with a trusted APK, set
`PULSE_TEST_APK` to its absolute path and `PULSE_TEST_FRESH_TOOLS=1`.
The test downloads both pinned JARs to a temporary directory and checks their
hashes. Java must be on PATH.

```sh
cargo test --locked -p pulse-workflows --test roundtrip -- --ignored --exact roundtrip
```

## Release checks

Follow [the packaging guide](RUST_RELEASE.md) and the [Resource Explorer
checks](RUST_DESKTOP.md#resource-explorer-release-checks). The two D8 inputs
under `crates/pulse-platform/tests/fixtures/` exercise class lookup in
separate DEX files. The process runner tests use the test executable itself
to exercise cancellation and output from both pipes.

## Android format checks for 3.4.0

Run `cargo test --locked -p pulse-desktop import::` for offline fixtures. The additional tests use local files only. Keep APKs, signing material, Android SDK files and external tools outside this repository.

Set `PULSE_FDROID_APK` to F-Droid 2.0.3. The XAPK and APKX tests wrap that APK in temporary ZIPs. The XAPK test compares an edited APK, the size in manifest.json and a ZIP expansion file after repacking.

Set `PULSE_SPLIT_DIR` to a folder containing the following inputs for the format and merge tests.

- Google's [bundletool samples](https://github.com/google/bundletool/tree/master/src/test/resources/com/android/tools/build/bundletool/testdata/bundle) named `install-time-permanent-modules.aab` and `watch-face-from-tool.aab`.
- The official bundletool 1.18.3 all-in-one JAR as `bundletool.jar`. Set JAVA_HOME and ANDROID_HOME. Generate `sample.apks` in that directory with `java -jar bundletool.jar build-apks --bundle=install-time-permanent-modules.aab --output=sample.apks`. This uses the local Android debug signing identity.
- Extract the signed APKs in `splits/` using these mappings.
  - `base-master.apk`, `base-en.apk`, `base-xxhdpi.apk` → `base.apk`, `en.apk`, `xxhdpi.apk`
  - `assets-master.apk`, `java-master.apk` → `assets.apk`, `java.apk`
  - `assets-xxhdpi.apk` and `java-xxhdpi.apk` retain their names.
- AndroidX Test monitor 1.6.1 as `monitor.aar`, its classes.jar as `monitor.jar` and the first DEX from F-Droid as `classes.dex`.

Run `cargo test --locked -p pulse-desktop import:: -- --include-ignored` and `cargo test --locked -p pulse-platform real_split_merge -- --ignored`. Optionally set `PULSE_SIGNED_MERGE` to a new APK path for a copy signed with an ephemeral key.

For the device test only, set `PULSE_INSTALL_EMULATOR` to an isolated emulator serial and `PULSE_ADB` to the adb executable. Run `cargo test --locked -p pulse-platform real_install_set -- --ignored`. This installs the seven original signed APKs. Repeat to test an update. Use a separate clean emulator for the copy signed with the ephemeral key.
