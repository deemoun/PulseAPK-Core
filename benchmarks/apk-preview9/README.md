# Preview 9 DEX assembly

The three F-Droid APKs are byte-identical to the [Preview 8 inputs](../apk-preview8/README.md).
[Full verification](full-verification.txt) includes SHA-256 hashes. We used the
same Apple M5 host, Android SDK build tools 36.0.0, framework android-36.1 and
Apktool 3.0.2. The disposable emulator was off throughout the timed runs.

## Assembly in isolation

Five [paired runs](assembly.csv) of the Preview 8 and Preview 9 release
helpers on one shared Smali directory from Markor's primary DEX. After warmup,
the starting helper alternated. With PULSE_DEX_PROFILE=1, the median Assemble
phase went from **1222.15 ms to 707.95 ms** (42.1% less time).
This excludes parsing, writing and verification. Only this direct comparison
ran both Rust versions in the same session.

Preview 9 assembles independent classes in parallel, relocates references
during an ordered merge, and sorts unique strings using DEX UTF-16 order.
Default validation is unchanged. For each of the four DEX files we assembled
the round-zero Rust sources with the old helper and compared bytes against
all five current outputs and a fresh strict build. [All matched](comparison.txt).
This checks regression against the previous assembler, not the semantics of
every instruction in the original APK.

## Full APK workflow

Median milliseconds over four timed pairs after one warmup. [Raw CSV](full.csv)
includes round zero. Ratios compare Apktool with the current Rust implementation.
The last column compares Rust rebuild times against the prior session. Timing
covers process startup, Smali, resources, XML and output writes, excluding
signing, independent checks, installation and launch.

| App | Apktool decode | Rust decode | Ratio | Apktool rebuild | Rust rebuild | Ratio | Rebuild time saved vs 8 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Markor 164 | 2420.07 | 1230.38 | 1.97× | 4935.52 | 1465.35 | 3.37× | 27.9% |
| Fossify Calculator 10 | 1736.82 | 671.93 | 2.58× | 2614.91 | 718.99 | 3.64× | 21.5% |
| Simple Keyboard 150 | 660.96 | 61.78 | 10.70× | 575.00 | 106.33 | 5.41× | 7.5% |

## Resource-only control

Medians in milliseconds over ten timed pairs after a warmup, preserving
the original DEX bytes. See [raw CSV](resources.csv) and
[verification](resources-verification.txt). This path bypasses assembly.

| App | Apktool decode | Rust decode | Apktool rebuild | Rust rebuild |
|---|---:|---:|---:|---:|
| Markor | 1387.67 | 151.61 | 1961.72 | 360.45 |
| Fossify Calculator | 1386.28 | 124.80 | 1332.54 | 237.10 |
| Simple Keyboard | 533.81 | 32.61 | 563.56 | 80.92 |

All 30 full and 66 resource-only outputs passed structural checks. All Rust
aapt2 resource dumps matched the originals. Apktool passed the ID and XML
checks but its complete dumps differed. The original Markor signature
verified with the previously observed 87 META-INF warnings.

## Android 17

[All nine cases passed](emulator.txt) on a disposable Android 17 API 37
ARM64 emulator with 16 KiB pages. We tested the original releases and
both full round-zero rebuilds, aligned and signed with the same temporary
SDK test key for both rebuilds. Each case started from a fresh install.
Visible labels and accessibility text matched the corresponding original
after advancing Markor onboarding, calculating 7 + 5 = 12 or opening Simple
Keyboard preferences. We enabled the keyboard only on the disposable AVD.
Document editing, actual keyboard entry, physical devices and other Android
versions remain outside this smoke test.

Use the [previous reproduction steps](../apk-preview8/README.md#reproduce)
at this revision. For the isolated timing, save a release pulse-dex binary
from 3d895c8, then run each helper with PULSE_DEX_PROFILE=1 and the arguments
`build SMALI_DIR FRESH_OUTPUT.dex` on the primary smali directory in the first
Rust Markor project. Use a different output path each time.
