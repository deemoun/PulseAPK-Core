# PulseAPK 3.3.0

## Explore Code

Switch between **Classes** and **Packages** to browse a continuous list or see where a class lives in the package tree. The tree expands to reveal the selected class. Folder guides and class icons make short names easier to follow. Use the arrow keys to move through the tree and expand or collapse branches.

## Resource Explorer

Open an APK, select **Resource Explorer** and pick a file. You can inspect and edit supported resources without extracting the entire application. Use the file menu to open a temporary copy in another app. To bring external edits back, save a separate file and use Replace.

- Combine filters such as `path:assets/ ext:png size:>100kb`. Search binary data with hex bytes or follow a resource ID to look for references in XML, Flutter assets and Smali.
- Preview images full screen, drag to crop and compare the original with your edits. Keep file properties pinned while browsing tabs.
- Use **Recent** to return to a file. Browse edited files by folder and export a filtered ZIP by type, extension, size or path.
- Drop a replacement onto the preview and review the changes before applying them. Under **Compare APK resources**, click a changed bitmap to compare both versions at the same zoom.
- Hover over a known Android resource ID in the source preview to see its name. Filter usage results by XML, Smali, Flutter and other resources. Select an issue in the pre-build report to open its file.
- Export a directory tree, review changes before building and include only the edits you want. Excluded edits stay in the workspace. Resetting all resource edits asks for confirmation.

- Search inside text files, including staged changes. Results load in pages of 64. Expand a replacement preview to review individual matches before applying a batch. Enable `.*` for regex capture groups such as `$1`.
- Check **Resource statistics** for the largest entries and duplicate bytes before compression. Check the dependencies of the selected file from its context menu.
- Preview XML and SVG edits and change literal XML colors with the palette. Compare PNG, JPEG or WebP re-encoding before applying it. Only smaller results can be applied. Keep the original when metadata or animation matters.
- Switch to **Gallery** under **Images** to browse adjustable thumbnails. Rows keep their height when you resize the panel.
- Open **Build preview** to review the files going into the APK. Size estimates can differ from the compressed output. Build and signing controls stay disabled until there are changes to include.
- **Build APK** uses the **Sign APK** checkbox. The build checks changed entries again in the signed copy. Installing directly on a device still requires signing.

## Flutter support

PulseInspect powers the overview of packaged Flutter assets, engine information, Dart snapshots, packages and plugin candidates. Expand the asset manifest to inspect resolution variants, references and missing files. Switch between tree, list and gallery views, adjust thumbnail size and compare a replacement font before applying it. The compatibility report flags 64-bit Android libraries whose ELF load segments have alignment below 16 KiB.

Compare existing JSON and ARB translations across languages, edit values and exchange translations through CSV or JSON. Placeholder checks help catch changes to formatting tokens. Each column shows translation coverage across the selected files. Filter for missing or blank strings, click the empty cell and enter a translation. Edit short translations directly in the table. Long or multiline values open in the value editor. Each plural or select block must include its own `other` branch.

Open **Flutter asset tree** for a view relative to the asset root. **Compare Flutter APKs** groups manifest and translation differences alongside added, changed and removed files. Replacing all variants resizes the chosen image for the existing entries. Review the files before applying the change.

## Limits

- Flutter build modes and SDK versions can be estimates. Compiled Dart code and translations embedded in it cannot be edited as asset files.
- The translation table shows up to 200,000 value cells. Localization files above 16 MiB are skipped. The scan has a 64 MiB row budget. Check for partial results before exporting.
- Text search reads ordinary files in chunks. Binary Android XML still requires decoding. Regex replacements use a 128 MiB file limit and a 256 MiB batch budget. Reports indicate when a memory limit prevented a full result.
- Workspace recovery keeps up to five previous revisions within a 96 MiB archive budget. Keep the original APK and signing key. Updating an installed app requires a compatible signature.
- The ELF check is a diagnostic. Repackaging preserves existing native code and cannot correct incompatible library segments.
