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
