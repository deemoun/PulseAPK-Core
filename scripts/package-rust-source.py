"""Package the stamped desktop sources and Cargo dependencies for offline builds."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]


def main():
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    stem = f"PulseAPK-{version}-source"
    out = ROOT / "target/packages"
    out.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp) / stem
        # Include the stamped manifest and lockfile, never local settings or build outputs.
        paths = subprocess.check_output([
            "git", "ls-files", "-z", "--", "Cargo.toml", "Cargo.lock", ".cargo/config.toml",
            "crates", "vendor/rust-apk", "vendor/pulse-inspect", "Resources", "scripts", "tests/tools/PulseDebugFixture",
            ".github/workflows", "run.sh", "run.cmd",
            "smali_analysis_rules.json", "LICENSE.md", "LICENSE-APACHE", "NOTICE",
            "CLA.md", "README*.md", "RUST*.md", "TESTING.md", "APK_ANALYSIS_RULES.md",
            "RELEASE_NOTES_*.md", "images", "benchmarks/archive",
            "examples/frida", "benchmarks/pulsedex-vs-smali",
        ], cwd=ROOT).decode().split("\0")
        for name in filter(None, paths):
            dest = folder / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / name, dest)
        # Keep Cargo from cleaning the local rust-apk patch in vendor/.
        config = subprocess.check_output(
            ["cargo", "vendor", "--locked", "--versioned-dirs", "cargo-vendor"], cwd=folder,
            text=True,
        )
        with (folder / ".cargo/config.toml").open("a") as stream:
            stream.write("\n" + config)
        subprocess.run(["cargo", "metadata", "--offline", "--locked", "--format-version=1"],
                       cwd=folder, stdout=subprocess.DEVNULL, check=True)
        archive = out / (stem + ".tar.gz")
        with tarfile.open(archive, "w:gz", compresslevel=5) as package:
            package.add(folder, arcname=stem)
        with archive.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        archive.with_suffix(".gz.sha256").write_text(f"{digest}  {archive.name}\n", encoding="ascii")
        print(archive)


if __name__ == "__main__":
    main()
