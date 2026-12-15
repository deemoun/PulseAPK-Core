# Pulse debug fixture

PulseAPK's **Device Tools** panel can control the checkpoints of this
specific debug activity. It uses a fixed, embedded Frida 17.9.5 script and
two messages, inspect and step. The script grants a step at the current
counter and acknowledges the next counter value from the activity. The
desktop checks the request ID, runtime version and PID. It stops sending
steps when disconnected. A step already granted may finish.

This is cooperative debugging of the fixture's counter. A pause stops
automatic steps. The Android UI continues to respond to taps. **Run to**
stops at the first observed value at or above the requested number.
The values shown as “previous → current” are the counter transition for
MainActivity.checkpoint. No Java stack or arbitrary variable inspection
is provided. There is no remote script editor, device-wide service, open
port or third-party package support.

## Android 17 verification

The debug-only ARM64 APK was built from these sources with Android SDK
build-tools 36.0.0 and signed using the Rust fixture signer. The runtime
was embedded in the test APK only. The desktop build uses the selected
ADB device and the fixture's private debug mailbox. The earlier code-free
org.pulse.fixture and the previous standalone counter do not implement
this protocol. Use a fresh disposable emulator with the current debug APK.

The ignored integration test executes the same Iced update, task and view
code as the GUI. It requires a dedicated PulseTest emulator. Set
`PULSE_DEBUG_ADB` to the SDK's adb executable and `PULSE_DEBUG_SERIAL`
to the emulator serial. Run from the repository root.

```sh
cargo test --locked -p pulse-desktop fixture::tests::live -- --ignored --nocapture
```

The cold-start run on API 37 with 16 KiB pages paused at 1, stepped to 2,
ran to 5, resumed and paused at 7. Disconnect and reconnect preserved both
the value and the PID. The test uses relative targets so it also works
when the activity is already running. Do not tap the device during this test.
