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
