# pulse-dex

This standalone Rust tool uses smali 0.7.0 and is licensed under GPL-3.0-only.
See COPYING. It has its own Cargo workspace. Build it with
`cargo build --locked --release` here. The PulseAPK desktop can be built
without it. Set PULSE_DEX_TOOL to the trusted executable's absolute path
or place the binary beside the desktop executable.

Run `pulse-dex decode input.dex directory` to create an indexed Smali folder.
Run `pulse-dex build directory output.dex` to assemble that folder. Preserve
the dex-version file and numeric filename prefixes to retain class order.
Use trusted inputs. The helper accepts DEX 035, 037, 038 and 039 for assembly.
Specialized opcodes, annotations and debug metadata have limited testing.

The helper renders and parses class files on up to eight workers. Sorted
input paths preserve assembly order. The default build reparses the output
and checks the DEX version, class count and complete set of descriptors.
Set `PULSE_DEX_STRICT=1` to also disassemble the output, including method bodies.
Neither check proves identical behavior. Set `PULSE_DEX_PROFILE=1` for phase
timings on stderr. Unset these variables to disable the options.

Run `cargo test --locked` in this directory to exercise deterministic assembly,
strict read-back, malformed input and protection of existing output files.

## Assembly

This helper uses a local GPL-3.0-only fork of
[smali 0.7.0](https://github.com/azw413/smali), kept under vendor/smali.
It includes the crate's library sources, tests, license, original manifest
with Rayon added and README with trailing whitespace normalized. The desktop
workspace still communicates with the helper through the CLI.

Changes on 2026-12-15 in src/dex/builder.rs deduplicate strings before
sorting in DEX UTF-16 order. Classes share immutable index pools. Workers
assemble local chunks, then the writer combines them in topological order
and rebases code and debug references before computing final offsets.
The parallel path uses additional temporary storage for pending chunks.
See [timings and checks](../../benchmarks/apk-preview9/README.md).

## Disassembly

The 2026-12-15 change to vendor/smali/src/dex/dex_file.rs uses the same
bounded Rayon pool to decode classes against shared immutable tables.
Indexed collection preserves the original class order. The regression test
compares output from one and four workers including debug line information.
See the [APK measurements](../../benchmarks/apk-2.0.6/README.md).

For read-only browsing, run `pulse-dex index input.dex names.txt` to write
one descriptor per line in DEX class definition order. Use
`pulse-dex show:N input.dex output.smali` with the zero-based position N
from that same file to disassemble one class. For example, `show:0` opens
the first class.

Build also accepts nested package directories. Without a `dex-version`
file, plain Smali uses DEX 035. Keep the file from native decompilation
to preserve the original version. Links and special files are rejected.
