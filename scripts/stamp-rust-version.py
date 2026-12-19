"""Set the release version in a disposable CI checkout, preserving dependency pins."""
import argparse
import os
from pathlib import Path
import re
import tomllib


def stamp(root, requested):
    manifest = root / "Cargo.toml"
    lock = root / "Cargo.lock"
    text = manifest.read_text(encoding="utf-8")
    current = tomllib.loads(text)["workspace"]["package"]["version"]
    version = requested or current
    if not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", version):
        raise ValueError("Enter a version such as 3.0.1 without a v prefix")
    if version == current:
        return version

    old = f'version = "{current}"'
    new = f'version = "{version}"'
    updated = text.replace(f"[workspace.package]\n{old}", f"[workspace.package]\n{new}", 1)
    if tomllib.loads(updated)["workspace"]["package"]["version"] != version:
        raise ValueError("Cannot stamp the workspace version")
    locked = lock.read_text(encoding="utf-8")
    for path in root.glob("crates/pulse-*/Cargo.toml"):
        package = tomllib.loads(path.read_text(encoding="utf-8"))["package"]
        if package["version"] != {"workspace": True}:
            continue
        header = f'[[package]]\nname = "{package["name"]}"\n'
        if locked.count(header + old) != 1:
            raise ValueError(f"Expected one matching lock entry for {path}")
        locked = locked.replace(header + old, header + new)
    lock.write_text(locked, encoding="utf-8")
    manifest.write_text(updated, encoding="utf-8")
    return version


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--bump-patch", action="store_true")
    root = Path(__file__).resolve().parents[1]
    if parser.parse_args().bump_patch:
        current = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
        major, minor, patch = current.split(".")
        result = stamp(root, f"{major}.{minor}.{int(patch) + 1}")
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
            print(f"current={current}", file=output)
            print(f"next={result}", file=output)
    else:
        result = stamp(root, os.environ.get("APP_VERSION"))
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        print(f"version={result}", file=output)
