# PulseAPK 2.0.6 local benchmark

The [previous run](../apk-preview9/README.md) used the same three F-Droid
APKs. SHA-256 hashes are in the [verification log](full-verification.txt).
Tests ran locally on an Apple M5 with 16 GiB RAM, macOS, Rust release builds,
Apktool 3.0.2, Android SDK build tools 36.0.0 and framework android-36.1.
The emulator was stopped while timing. No APKs or test signing keys are included.

## Disassembly

For five [timed pairs](disassembly.csv) after warmup, the two helpers decoded
Markor's primary DEX into separate fresh directories. We alternated which
helper started first. Median time inside the Disassemble phase dropped from
621.83 ms to 205.95 ms (66.9% less time). This excludes reading the DEX,
rendering Smali and writing files. The change shares immutable DEX tables
between workers and retains class definition order.

Across all four input DEX files we compared indexed filenames, per-file
SHA-256 hashes and DEX version files for every Rust run to the helper from
95d5606. All 14,388 Smali files matched. Reassembling the same inputs with
the previous helper also produced byte-identical DEX files to all five builds
and a fresh strict build. See [comparisons](comparison.txt).

## Full APK operations

Median milliseconds over four timed pairs after warmup. Order alternated
between backends and rotated between apps. Times include process startup
and output writes. Each rebuild used a fresh decode. Signing, independent
verification and installation were separate. [Raw CSV](full.csv) includes
round zero. Ratios compare Apktool to Rust in the current session.

| App | Apktool decode | Rust decode | Ratio | Apktool rebuild | Rust rebuild | Ratio |
|---|---:|---:|---:|---:|---:|---:|
| Markor 164 | 2472.43 | 846.41 | 2.92× | 4906.39 | 1511.25 | 3.25× |
| Fossify Calculator 10 | 1715.37 | 422.56 | 4.06× | 2526.04 | 695.10 | 3.63× |
| Simple Keyboard 150 | 645.06 | 52.67 | 12.25× | 581.76 | 109.70 | 5.30× |

Against the earlier Rust session, decode times fell 31.2%, 37.1% and 14.8%.
Markor and Keyboard rebuild times rose 3.1% and 3.2%. Calculator fell 3.3%.
Small changes across sessions could reflect run-to-run variability.

## Resources only

Ten timed pairs after warmup, preserving the original DEX bytes.
[Raw CSV](resources.csv) and [verification](resources-verification.txt).

| App | Apktool decode | Rust decode | Apktool rebuild | Rust rebuild |
|---|---:|---:|---:|---:|
| Markor | 1383.92 | 150.99 | 1947.13 | 353.54 |
| Fossify Calculator | 1354.05 | 117.71 | 1318.52 | 234.02 |
| Simple Keyboard | 532.76 | 33.73 | 575.11 | 80.90 |

All 30 full and 66 resource-only outputs passed structural checks. Rust
matched all original aapt2 resource dumps. Apktool matched checked XML and
resource IDs but differed on complete dumps. The original Markor signature
verified with the same 87 META-INF warnings as before.

## Emulator

[All nine cases passed](emulator.txt) on a fresh ARM64 Android 17 API 37
emulator with 16 KiB pages. The originals kept their signing identities.
We aligned and signed the two full round-zero rebuilds of each app with SDK
tools and the same temporary key. Each case started from a clean install.
After advancing Markor onboarding, calculating 7 + 5 = 12 and opening Simple
Keyboard preferences, visible text and accessibility labels matched the
corresponding originals. This covers one interaction per app. It leaves
document editing, actual typing, other Android versions and hardware untested.

Follow the [benchmark commands](../apk-preview7/README.md#reproduce) and
[emulator procedure](../apk-preview8/README.md#reproduce) at this revision.
For isolated measurements, extract classes.dex from Markor, then run
`PULSE_DEX_PROFILE=1 pulse-dex decode classes.dex FRESH_DIR` with each helper.
Use a different directory per run. Exclude pair zero from the medians.
