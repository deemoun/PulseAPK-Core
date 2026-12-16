# Preview 8 Smali benchmark

We reused the three [Preview 7 APKs and methodology](../apk-preview7/README.md).
The [verification log](full-verification.txt) records the original SHA-256 hashes.
The emulator was stopped while timing. Each backend consumed a fresh decode,
with backend order alternating and app order rotating. Timings include tool
startup and file writes. Signing, independent verification and installation
were separate. Rust used the release helper with default validation.

## Full decode and rebuild

Medians in milliseconds across four timed pairs after one warmup. The
[raw CSV](full.csv) includes round zero. The percentages show elapsed time
saved against the earlier Preview 7 measurements on this machine, taken in
a separate session. The speed ratios compare this run against Apktool 3.0.2.

| App | Apktool decode | Rust decode | Ratio | Saved vs 7 | Apktool rebuild | Rust rebuild | Ratio | Saved vs 7 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Markor | 2474.76 | 1266.70 | 1.95× | 32.8% | 4867.88 | 2032.86 | 2.39× | 37.0% |
| Fossify Calculator | 1736.42 | 664.02 | 2.62× | 25.6% | 2557.80 | 915.52 | 2.79× | 34.6% |
| Simple Keyboard | 649.11 | 65.77 | 9.87× | 23.3% | 580.30 | 115.01 | 5.05× | 23.2% |

The helper now renders and parses files in parallel, assembles bytes directly
and uses thin LTO. On one diagnostic run of Markor's primary DEX, rendering
and writing fell from 1238 to 340 ms and reading and parsing from 640 to
133 ms. Verification fell from 1045 to 85 ms partly because the default
now reparses and compares all class descriptors and the DEX version instead
of disassembling every method again. Set PULSE_DEX_STRICT=1 to add that
disassembly. Strict mode passed on all four DEX files.

The Preview 7 helper assembled the same Smali from Preview 8 round zero.
Its [output bytes](comparison.txt) matched every Rust run and strict mode,
including Markor's secondary DEX. This compares assemblers using the same
source. It does not prove equivalence to every original instruction.

## Resource-only control

Medians in milliseconds over ten pairs after warmup, with DEX bytes preserved.
Rust took 0.6–4.8% longer than Preview 7 in this separate run. The Smali
helper is bypassed in this mode. See [CSV](resources.csv) and
[verification](resources-verification.txt).

| App | Apktool decode | Rust decode | Apktool rebuild | Rust rebuild |
|---|---:|---:|---:|---:|
| Markor | 1404.51 | 158.43 | 1961.47 | 355.94 |
| Fossify Calculator | 1384.04 | 123.88 | 1345.37 | 242.75 |
| Simple Keyboard | 550.64 | 34.53 | 584.41 | 82.53 |

All 30 full and 66 resource-only outputs passed the structural checks
described in Preview 7. Rust matched the original aapt2 resource dumps.
Apktool matched the checked IDs and XML but changed the complete dumps.
Markor's original signature verified with the same 87 META-INF warnings.

## Android 17 smoke tests

The [emulator results](emulator.txt) combine the Markor and Calculator runs
with a separate keyboard run on the same disposable AVD. The first three
lines give Android release, API level and page size in bytes. The test
used the Google APIs android-37.1 ARM64 image with 16 KiB pages, English,
720×1600 at 320 dpi. Original releases retained their signatures. Both
backends' full round-zero outputs were aligned and signed with the same
temporary test key using Android SDK Build Tools 36.0.0.

For each variant we verified its signature, installed it, launched it cold,
checked foreground activity and process, compared visible text and accessibility
labels after the interaction with the original, then uninstalled it.

* Markor advanced to the next onboarding page.
* Fossify Calculator displayed 12 for 7 + 5.
* Simple Keyboard opened Preferences and showed auto-capitalization and number
  row settings. Cancelling the enable prompt originally closed the activity
  on all three variants. We enabled the IME in the disposable emulator without
  selecting it as the default and checked the controls on the page. The page
  title remains Simple Keyboard.

This covers one interaction per app. Typing, saving documents, all other
screens, other system images and physical devices remain untested.

## Reproduce

Follow the [Preview 7 commands](../apk-preview7/README.md#reproduce) at
this revision with PULSE_DEX_STRICT and PULSE_DEX_PROFILE unset. After the
checks, boot a disposable AVD named PulseTest with the settings above and
no personal data or test apps installed. The script disables Wi-Fi and
mobile data, temporarily enables the test keyboard and uninstalls each
test package. Use the emulator serial from adb devices. Keep the working
directory private and discard the temporary key after testing.

```sh
keytool -genkeypair -keystore "$work/local.p12" -storepass android -keypass android \
  -alias pulse -keyalg RSA -keysize 2048 -validity 30 -dname 'CN=PulseAPK Temporary Emulator'
python3 scripts/test-emulator-rebuilds.py "$work" emulator-5684 full
```

The script stores screenshots, UI text, logs and test builds in a fresh
`full-launch` directory. To retest a single app, move the previous directory
aside and append its index (0, 1 or 2) to the command.
