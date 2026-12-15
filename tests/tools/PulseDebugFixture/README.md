# Pulse debug fixture

This is the source of the disposable debug activity used for the Android 17
smoke test. It uses the package name of the code-free Rust signing fixture.
Use a clean, disposable emulator. It has no Internet permission, remote
listener, external script input or access to other packages.

The Android test build linked an embedded Frida 17.9.5 runtime for ARM64
with a fixed local check script. The script reads a decimal counter in
the fixture's own private directory and echoes the value with its process
ID and runtime version. The activity only accepts an exact match.
The native runtime and test signing material are excluded from this tree.
These test sources are separate from the desktop SDK installer.

## Observed on API 37, 16 KiB pages

The signed fixture reached the foreground and displayed step 1. JDB paused
the main thread in MainActivity.checkpoint on the first tap. Its argument
was 1. After resuming, the app accepted step 2 and then step 3 on a second
tap. All replies had PID 4629. Frida supplied the live replies. The Java
breakpoint and local variable inspection used JDB. No desktop debugger
connection to a device was tested.
