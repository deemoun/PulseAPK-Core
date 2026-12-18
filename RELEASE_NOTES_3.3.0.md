# PulseAPK 3.3.0

## Resource Explorer

Open an APK, select **Resource Explorer** and pick a file. You can inspect and edit supported resources without extracting the entire application. Use the file menu to open a temporary copy in another app. To bring external edits back, save a separate file and use Replace.

- Combine filters such as `path:assets/ ext:png size:>100kb`. Search binary data with hex bytes or follow a resource ID to look for references in XML, Flutter assets and Smali.
- Preview images full screen, drag to crop and compare the original with your edits. Keep file properties pinned while browsing tabs.
- Export a directory tree, review changes before building and include only the edits you want. Excluded edits stay in the workspace. Resetting all resource edits asks for confirmation.

## Flutter support

PulseInspect powers the overview of packaged Flutter assets, engine information, Dart snapshots, packages and plugin candidates. Open the asset manifest to check variants and missing files, browse the image gallery or preview font families. The compatibility report flags 64-bit Android libraries whose ELF load segments have alignment below 16 KiB.

Compare existing JSON and ARB translations across languages, edit values and exchange translations through CSV or JSON. Placeholder checks help catch changes to formatting tokens. Missing entries are marked in the table.

## Limits

- Flutter build modes and SDK versions can be estimates. Compiled Dart code and translations embedded in it cannot be edited as asset files.
- The translation table shows up to 10,000 keys and 200,000 value cells. Localization files above 16 MiB are skipped. The scan has a 64 MiB row budget. Check for partial results before exporting.
- Workspace recovery keeps up to five previous revisions within a 96 MiB archive budget. Keep the original APK and signing key. Updating an installed app requires a compatible signature.
- The ELF check is a diagnostic. Repackaging preserves existing native code and cannot correct incompatible library segments.
