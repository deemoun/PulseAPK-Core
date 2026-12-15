"""Build one host-native PulseAPK preview without touching stable artifacts."""
from pathlib import Path
import hashlib
import json
import os
import platform
import plistlib
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
NAME = "PulseAPK Preview"


def run(*args, **kwargs):
    subprocess.run(args, check=True, cwd=ROOT, **kwargs)


def macos(binary, work, version):
    app = work / (NAME + ".app")
    contents = app / "Contents"
    resources = contents / "Resources"
    resources.mkdir(parents=True)
    (contents / "MacOS").mkdir()
    shutil.copy2(binary, contents / "MacOS/PulseAPK")
    # Optional local preview only. CI packages the Apache workspace alone.
    if os.environ.get("PULSE_LOCAL_DEX") == "1":
        tool = ROOT / "tools/pulse-dex"
        run("cargo", "build", "--release", "--locked", "--manifest-path", tool / "Cargo.toml",
            env=dict(os.environ, MACOSX_DEPLOYMENT_TARGET="11.0", CARGO_TARGET_DIR=str(tool / "target")))
        helper = contents / "MacOS/pulse-dex"
        shutil.copy2(tool / "target/release/pulse-dex", helper)
        run("codesign", "--force", "--sign", "-", helper)
        shutil.copytree(tool, resources / "pulse-dex", ignore=shutil.ignore_patterns("target", ".gitignore"))
    shutil.copy2(ROOT / "Resources/PulseAPK.icns", resources)
    for filename in ("LICENSE.md", "NOTICE"):
        shutil.copy2(ROOT / filename, resources)
    numeric = version.split("-")[0]
    info = {
        "CFBundleExecutable": "PulseAPK",
        "CFBundleIconFile": "PulseAPK.icns",
        "CFBundleIdentifier": "org.pulseapk.rust-preview",
        "CFBundleName": NAME,
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": numeric,
        "CFBundleVersion": numeric,
        "LSMinimumSystemVersion": "11.0",
        "NSHighResolutionCapable": True,
    }
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    run("codesign", "--force", "--sign", "-", app)
    run("codesign", "--verify", "--strict", app)
    archive = work / f"PulseAPK-{version}-macos-arm64.zip"
    run("ditto", "-c", "-k", "--keepParent", app, archive)
    return archive


def linux(binary, work, version):
    app = work / "PulseAPK.AppDir"
    app.mkdir()
    shutil.copy2(binary, app / "AppRun")
    shutil.copy2(ROOT / "Resources/PulseAPK.png", app / "pulseapk.png")
    for filename in ("LICENSE.md", "NOTICE"):
        shutil.copy2(ROOT / filename, app)
    (app / "pulseapk.desktop").write_text(
        "[Desktop Entry]\nName=PulseAPK Preview\nType=Application\n"
        "Exec=AppRun\nIcon=pulseapk\nTerminal=false\nCategories=Development;\n"
    )
    archive = work / f"PulseAPK-{version}-linux-x64.AppImage"
    run("appimagetool", app, archive,
        env=dict(os.environ, ARCH="x86_64", APPIMAGE_EXTRACT_AND_RUN="1"))
    return archive


def main():
    host = platform.system()
    machine = platform.machine().lower()
    supported = {"Darwin": ("arm64",), "Windows": ("amd64", "x86_64"), "Linux": ("x86_64",)}
    if machine not in supported.get(host, ()):
        raise SystemExit(f"Unsupported preview target {host} {machine}")
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT
    ))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "pulse-desktop")
    target = Path(metadata["target_directory"])
    destination = target / "preview"
    destination.mkdir(exist_ok=True)
    env = os.environ.copy()
    if host == "Darwin":
        env["MACOSX_DEPLOYMENT_TARGET"] = "11.0"
    run("cargo", "build", "--locked", "--release", "-p", "pulse-desktop", env=env)
    binary = target / "release/pulse-desktop"
    with tempfile.TemporaryDirectory(dir=target) as folder:
        work = Path(folder)
        if host == "Darwin":
            artifact = macos(binary, work, version)
        elif host == "Linux":
            artifact = linux(binary, work, version)
        else:
            artifact = work / f"PulseAPK-{version}-windows-x64.exe"
            shutil.copy2(binary.with_suffix(".exe"), artifact)
        digest = hashlib.sha256(artifact.read_bytes()).hexdigest()
        artifact.replace(destination / artifact.name)
        (destination / (artifact.name + ".sha256")).write_text(
            f"{digest}  {artifact.name}\n", encoding="ascii"
        )
        print(destination / artifact.name)


if __name__ == "__main__":
    main()
