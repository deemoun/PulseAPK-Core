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
