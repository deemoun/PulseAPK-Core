"""Build two identical CLI drivers with the same locked dependency versions."""
from pathlib import Path
import os
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / "tools/pulse-dex"
CHECKSUM = "fb388562656e39a62fcd1ebfb9fdfe1074f643eef95d7c7f59d734161681420a"


def build(work):
    # Neither benchmark uses show:N. Its single-class API exists only in the fork.
    code = (TOOL / "src/main.rs").read_text()
    code = code[:code.index("    } else if let Some(number)")] + code[code.index('    } else if args[1] == "decode"'):]
    manifest = (TOOL / "Cargo.toml").read_text()
    original = (TOOL / "Cargo.lock").read_text()
    for engine in ("upstream", "pulse"):
        dest = work / engine
        (dest / "src").mkdir(exist_ok=True, parents=True)
        (dest / "src/main.rs").write_text(code)
        lock = original
        if engine == "upstream":
            dependency = '"=0.7.0"'
            start = lock.index('name = "smali"')
            end = lock.index('[[package]]', start)
            entry = lock[start:end].replace(' "rayon",\n', '').replace(
                'dependencies = [', 'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
                f'checksum = "{CHECKSUM}"\ndependencies = [')
            lock = lock[:start] + entry + lock[end:]
            assert next(p for p in tomllib.loads(lock)["package"] if p["name"] == "smali")["checksum"] == CHECKSUM
        else:
            dependency = '{ path = "' + str(TOOL / "vendor/smali") + '" }'
        (dest / "Cargo.toml").write_text(manifest.replace('{ path = "vendor/smali" }', dependency))
        (dest / "Cargo.lock").write_text(lock)
        subprocess.run(["cargo", "build", "--release", "--locked", "--offline"], cwd=dest,
                       env=dict(os.environ, CARGO_TARGET_DIR=str(dest / "target")), check=True)


if __name__ == "__main__":
    build(Path(sys.argv[1]).resolve())
