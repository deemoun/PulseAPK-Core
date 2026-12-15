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

Preview 8 renders and parses class files on up to eight workers. Sorted
input paths preserve assembly order. The default build reparses the output
and checks the DEX version, class count and complete set of descriptors.
Set `PULSE_DEX_STRICT=1` to also disassemble the output, as in Preview 7.
Neither check proves identical behavior. Set `PULSE_DEX_PROFILE=1` for phase
timings on stderr. Unset these variables to disable the options.

Run `cargo test --locked` in this directory to exercise deterministic assembly,
strict read-back, malformed input and protection of existing output files.

## Preview 9 assembly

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
