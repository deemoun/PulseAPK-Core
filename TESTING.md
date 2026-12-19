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
