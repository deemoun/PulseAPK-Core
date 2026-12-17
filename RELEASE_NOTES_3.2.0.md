# PulseAPK 3.2.0

Explore an APK from its manifest down to a line of code, all in **Explore Code**. You can now inspect files, compare translations and follow resource references without first decompiling the APK to a folder.

## Browse the contents of an APK

- Open **Explore Code → APK files** to browse the archive alongside your classes. Keep several files open in tabs and drag them into the order you want.
- Open `AndroidManifest.xml` for a summary, then switch to formatted XML and fold elements to focus on the section you need.
- Preview images, inspect binary data in hex or extract just the files and folders you need.

## Follow a resource into code

Open `resources.arsc`, select a string such as `string/app_name` and compare its translations and configuration variants. Choose **Find references**, then select a match to jump to the corresponding XML or Smali line.

Search can miss references assembled at runtime. A partial-results notice tells you when large or unreadable entries were skipped.

## Navigate and share code

- Press **Ctrl+P** (**⌘P** on macOS) to find a class by name. Double-click a class or method to open its definition. When several signatures match, choose the one you need.
- Press **F11** to focus on code in fullscreen. Press **Esc** to return to the workspace.
- Select code and choose **Edit → Copy with highlighting** to paste it into a rich-text editor. Plain text is available too.
- Unsaved edits are marked on the active tab and in the window title.

## Make the workspace comfortable

**Pulse Cyberpunk** brings back the near-black background, cyan controls and violet highlights. It is the default for new profiles and replaces JetBrains Darcula. Other saved themes stay selected.

In **Settings**, adjust the code font size, show or hide line numbers, customize shortcuts and toggle smooth mouse-wheel scrolling. The minimap now hides when all lines fit. **Reset layout** restores the default panels, zoom and code appearance.

Turn on **Task duration and peak memory** to see how long an operation takes and how much memory PulseAPK has used at its peak. The monitor also shows APK size and class count once the overview loads.

## Reliability and recovery

- Fixed blank areas after jumps near the end of a file with the minimap, overlapping controls in long class headers and clipped file tabs.
- Improved resource previews and recovery of unsaved Smali drafts. **Copy diagnostics** includes the app version, platform and error message. Review any file paths before sharing.
- If the current session becomes unreadable, PulseAPK tries to restore the last readable session saved at startup.

## Upgrading from 3.1

Save your edits and keep your existing profile. Back up your APKs and signing keys separately. Session recovery covers workspace state and does not include those files.
