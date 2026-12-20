# PulseAPK 3.4.0 local stress test

macOS 27.2.1 on Apple Silicon, debug test profile. Single sequential pass per test during development, with other work running on the machine. Times include file I/O and are unsuitable for comparing release performance.

- **Import, 20/20 in 156.58 s.** Read each manifest, index DEX and disassemble the first class. Four inputs used plain APK. For the other sixteen the test wrapped each real APK as `renamed.apk` in a generated ZIP, four per extension. It scanned the archive, inspected the package, repacked the same member, extracted it and compared SHA-256. This tests generic ZIP handling. Vendor-specific APKM, APKX and XAPK metadata and encrypted formats are outside this coverage.
- **In-app rebuild, 20/20 in 367.22 s.** Extract the original APK without decoding resources or disassembling DEX, rebuild unsigned, parse the manifest and resource table, verify DEX, check for duplicate classes and compare package and split identity. The class counts below agree with the original index. This pass preserves binary data and skips Smali assembly, signing and device launch.
- **Additional fixtures.** Google APKS with 181 APK entries, device matching, configuration merge and signing, two AAB conversions via bundletool, AAR, nested JAR, standalone DEX and an edited F-Droid APK inside a generated XAPK. On a disposable Android emulator, install seven signed Google sample APKs from a generated XAPK, read back a small test OBB and update the same package. All seven APK paths were present. Only the sample set was installed.

## Reproduce the two corpus runs

Set `PULSE_STRESS_LIST` to a UTF-8 file with one absolute path to an original APK per line, in the order below. The generated wrapper type depends on row order. APKs and signing keys are excluded from the repository.

```sh
export PULSE_STRESS_LIST=/absolute/path/to/list.txt
cargo test --locked -p pulse-desktop stress_twenty -- --ignored --nocapture
cargo test --locked -p pulse-platform stress_rebuild -- --ignored --nocapture
```

| Package | Input MiB | Import as | Classes | Methods | Import ms | Rebuild ms | Input SHA-256 prefix |
| --- | ---: | --- | ---: | ---: | ---: | ---: | --- |
| org.fdroid.fdroid | 12.2 | APK | 24530 | 129161 | 816 | 4503 | `dac55a0d17b1edf7` |
| org.localsend.localsend_app | 16.7 | XAPK | 6509 | 42370 | 2090 | 6426 | `2c7f5fd4872da251` |
| com.nextcloud.client | 103.6 | APKX | 52072 | 334681 | 12509 | 5166 | `6c6ccd4e2a91b25a` |
| org.godotengine.editor.v4 | 195.3 | APKM | 5031 | 36983 | 22564 | 68303 | `9fcfcf144b5ffd87` |
| com.logseq.app | 42.5 | APKS | 29869 | 151676 | 5582 | 21842 | `804d8e9cd8df8b0f` |
| net.gsantner.markor | 11.3 | APK | 8986 | 64488 | 661 | 3819 | `c29412e02d03e4f0` |
| org.fossify.math | 6.7 | XAPK | 5280 | 29002 | 937 | 1612 | `7c5443c22d6d62c6` |
| org.schabi.newpipe | 16.2 | APKX | 11501 | 68600 | 2240 | 3074 | `576228432fd261ab` |
| org.wikipedia | 102.1 | APKM | 13157 | 64211 | 13149 | 5413 | `16741bce50de62cd` |
| ch.opengis.qfield | 98.9 | APKS | 999 | 5262 | 11322 | 42256 | `785dce00fa3c80a5` |
| rkr.simplekeyboard.inputmethod | 0.6 | APK | 122 | 526 | 37 | 322 | `7a311681c6d13444` |
| com.MengyuGame.Ballance | 64.4 | XAPK | 143 | 822 | 7305 | 9379 | `0be85c668bb1c61f` |
| foundation.icosa.openbrush | 282.7 | APKX | 910 | 5073 | 32085 | 95577 | `489814d48d457875` |
| com.x8bit.bitwarden | 66.9 | APKM | 11991 | 85404 | 7856 | 24983 | `3f54a1a4f78c05cf` |
| net.cozic.joplin | 169.0 | APKS | 32370 | 201295 | 19616 | 10057 | `f5cf596d7ffc62b6` |
| com.ultrastar.UltraStarPlay | 31.7 | APK | 150 | 732 | 1106 | 13537 | `f667ea768286d2a1` |
| io.ente.auth.independent | 69.1 | XAPK | 4848 | 28782 | 8115 | 34824 | `dbb1a3cf5324d629` |
| dev.imranr.obtainium.fdroid | 32.8 | APKX | 2657 | 13288 | 3833 | 2500 | `a4259bc2b4c105e9` |
| me.zhanghai.android.files | 10.4 | APKM | 7907 | 40123 | 1412 | 6983 | `2fe900bf43d725b6` |
| org.tasks | 24.6 | APKS | 11881 | 53899 | 3181 | 6630 | `fdd4218676647140` |

## Full Smali edit and Android smoke test

Release-mode test on Apple Silicon. Each case decodes resources and all DEX files, adds a new Smali class with a constant-returning method, clears the assembly cache between modes, rebuilds the package, signs with an ephemeral test key and verifies the signature, package and presence of the new class. Times in milliseconds cover only the build step. One sample per combination, with other workloads active. A dash indicates an untested combination.

The first pass failed for Markor and NewPipe at the method reference limit. Both passed after enabling multidex output. Joplin passed after adding checked reuse for an unchanged secondary DEX with a field type error. Rows include the successful targeted reruns. This does not establish that edits to that secondary DEX will assemble.

The Android API 37 emulator supported only arm64-v8a. Installation and launch used the Balanced outputs on an isolated offline AVD. The check sampled the process and foreground activity four seconds after launch. Four apps showed Foreground after prompts on first launch. All four subsequently reached their own foreground activities after dismissing the screens or relaunching. Android listed 20 installed test packages and the crash buffer contained no fatal exception or fatal signal entries at the end of the run. App functionality after startup and execution of the added method were not tested. The final two packages were extra F-Droid downloads to exercise 20 compatible installs.

| Package | Balanced | Fast | LowMemory | Android |
| --- | ---: | ---: | ---: | --- |
| org.fdroid.fdroid | 3660 | 3631 | 3464 | Foreground after prompt |
| org.localsend.localsend_app | 1243 | – | – | Foreground |
| com.nextcloud.client | 9453 | 16396 | 17938 | Foreground |
| org.godotengine.editor.v4 | 6349 | 6263 | 5488 | Foreground after prompt |
| com.logseq.app | 7418 | – | – | Foreground |
| net.gsantner.markor | 5490 | – | – | Foreground |
| org.fossify.math | 938 | – | – | Foreground |
| org.schabi.newpipe | 6734 | – | – | Foreground after prompt |
| org.wikipedia | 3934 | 4409 | 3642 | Foreground |
| ch.opengis.qfield | 2387 | 2823 | 3040 | Foreground |
| rkr.simplekeyboard.inputmethod | 182 | – | – | Foreground |
| com.MengyuGame.Ballance | 675 | 599 | 591 | ARM32 only |
| foundation.icosa.openbrush | 5316 | 5913 | 5898 | Foreground |
| com.x8bit.bitwarden | 3115 | 3344 | 3246 | Foreground |
| net.cozic.joplin | 8470 | 15339 | 15315 | Foreground |
| com.ultrastar.UltraStarPlay | 672 | – | – | ARM32 only |
| io.ente.auth.independent | 2623 | 2641 | 2967 | Foreground |
| dev.imranr.obtainium.fdroid | 634 | – | – | Foreground after prompt |
| me.zhanghai.android.files | 1862 | – | – | Foreground |
| org.tasks | 3845 | – | – | Foreground |
| org.fossify.clock | 1303 | – | – | Foreground |
| org.fossify.notes | 1290 | – | – | Foreground |

For a repeat run set `PULSE_STRESS_LIST` as above, then set `PULSE_QA_OUT` to a new empty directory outside the repository. Optional `PULSE_QA_IDS` selects comma-separated zero-based rows. Test APKs remain in the output folder for emulator checks.

```sh
cargo test --release --locked -p pulse-platform release_matrix -- --ignored --nocapture
```

## Third-party archive checks

Scanned and matched one Google APKS, three APKMirror-format APKM files (Tips, Smart Launcher and Send Files to TV), and XAPKs for HyperDroid and IPTV Player. APKM and XAPK samples were obtained from public mirrors, with no claim about distributor authenticity. Only static inspection and device selection were exercised. The test profile offered ARM64 and ARM32 compatibility, English, API 37 and 480 dpi. Set `PULSE_VENDOR_LIST` to a newline-separated file of archive paths and run `cargo test --locked -p pulse-desktop vendor_archives -- --ignored --nocapture`.

| Fixture | APK entries | Selected | SHA-256 |
| --- | ---: | ---: | --- |
| Google APKS | 181 | 3 | `72f8ea8953a6ea2ce265d175951b9419b40f456e901d2fba4b24ca4ef78e320c` |
| Tips | 8 | 3 | `440bf16d047d60f81ae98b15086c8c94b2e1cfa4b70f0fefa9d12f6ab660d2da` |
| Smart Launcher | 32 | 4 | `4d0a7058b10b5bf515d91a2e5d91a7c081fff6774fe0051931e9f6cd4a87039b` |
| Send Files to TV | 36 | 4 | `208fd7fa0df05a3eeecd271b40f609f044f05603485bde46481b8bcd88981af1` |
| HyperDroid | 19 | 3 | `1527bba6ae8c8331c9c90bed71a2f2e663453c28e63d6b4185a8519616031577` |
| IPTV Player | 20 | 4 | `94fb05aae8eaf68804fb0574ba412290bedceb27db53e8837f889fe0f5663e25` |

## Local release checks

- macOS ARM64 and macOS x86-64 through Rosetta each passed 279 tests in the default workspace suite. This includes cancellation before and during a build, temporary output cleanup and layout checks across nine languages. The 67 opt-in tests are excluded from this count.
- Headless Iced rendered the archive and build screens at 1024 × 600 and 1360 × 840 for each of the nine locales. Rendering a frame cannot rule out every text overlap. The English README images are from the larger layout.
- Windows x64 MSVC, Linux x64 and Linux ARM64 passed `cargo check --workspace --tests` from macOS with temporary cross tools. These checks do not link packages, run their tests or confirm the desktop app starts on those operating systems. Native release builds and smoke tests remain open.
- The assembly cache stores up to 96 MiB of DEX data in memory. Clearing it does not delete decoded files. Cancellation can wait for a running assembly pass to finish.
