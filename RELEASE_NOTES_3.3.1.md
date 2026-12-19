# PulseAPK 3.3.1

## F-Droid and APK compatibility

- Resource Explorer can now open F-Droid APKs with a colon in a Kotlin module name. Decompile writes a filesystem-safe name and Build APK restores the original entry name inside the APK.
- Rebuilding reuses unchanged binary XML files. This preserves information that may be missing from the decoded text. Edited XML still goes through the compiler. Keep the hidden `.pulseapk` folder with your decoded files.

## Before and after you run a task

- Check the engine next to the action button. Decompile follows your choice in Settings. Build APK uses the format of the decoded folder. Signing has its own setting, so choosing Apktool does not switch the signer.
- The console shows elapsed time for operations, including failed and cancelled runs.
- Archive errors now explain when a path is unsafe, entries conflict or the archive appears damaged. If a path caused the error, the message includes it when available.

## Updating from 3.3.0

Your settings and session carry over automatically. PulseAPK remembers the custom keystore path and alias. Enter passwords again after restarting.

The repository now uses JSON translation files and no longer includes the old C# projects. Optional Apktool and Uber APK Signer downloads remain available in Settings.
