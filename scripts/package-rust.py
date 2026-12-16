"""Build one host-native PulseAPK package without touching stable artifacts."""
from pathlib import Path
import hashlib
import json
import os
import platform
import plistlib
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
NAME = "PulseAPK"
WITH_DEX = os.environ.get("PULSE_LOCAL_DEX", "1") == "1"


def run(*args, **kwargs):
    subprocess.run(args, check=True, cwd=ROOT, **kwargs)


def bundle_dex(binaries, resources):
    """Keep the native helper separate and ship its corresponding sources."""
    tool = ROOT / "tools/pulse-dex"
    env = dict(os.environ, CARGO_TARGET_DIR=str(tool / "target"))
    if platform.system() == "Darwin":
        env["MACOSX_DEPLOYMENT_TARGET"] = "11.0"
    run("cargo", "build", "--release", "--locked", "--manifest-path", tool / "Cargo.toml", env=env)
    filename = "pulse-dex.exe" if platform.system() == "Windows" else "pulse-dex"
    helper = binaries / filename
    shutil.copy2(tool / "target/release" / filename, helper)
    source = resources / "pulse-dex"
    source.mkdir(parents=True)
    for name in ("Cargo.toml", "Cargo.lock", "COPYING", "README.md"):
        shutil.copy2(tool / name, source)
    for name in ("src", "tests", "vendor"):
        shutil.copytree(tool / name, source / name, ignore=shutil.ignore_patterns("target", ".git"))
    return helper


def windows(binary, work, version):
    stem = f"PulseAPK-{version}-windows-x64"
    if not WITH_DEX:
        artifact = work / (stem + ".exe")
        shutil.copy2(binary.with_suffix(".exe"), artifact)
        return artifact
    folder = work / NAME
    folder.mkdir()
    shutil.copy2(binary.with_suffix(".exe"), folder / "PulseAPK.exe")
    for name in ("LICENSE.md", "NOTICE"):
        shutil.copy2(ROOT / name, folder)
    bundle_dex(folder, folder / "sources")
    return Path(shutil.make_archive(str(work / stem), "zip", work, NAME))


def macos_app(binary, work, version, *, include_dex):
    app = work / (NAME + ".app")
    contents = app / "Contents"
    resources = contents / "Resources"
    resources.mkdir(parents=True, exist_ok=True)
    (contents / "MacOS").mkdir(exist_ok=True)
    shutil.copy2(binary, contents / "MacOS/PulseAPK")
    if include_dex:
        helper = bundle_dex(contents / "MacOS", resources)
        run("codesign", "--force", "--sign", "-", helper)
    shutil.copy2(ROOT / "Resources/PulseAPK.icns", resources)
    for filename in ("LICENSE.md", "NOTICE"):
        shutil.copy2(ROOT / filename, resources)
    numeric = version
    info = {
        "CFBundleExecutable": "PulseAPK",
        "CFBundleIconFile": "PulseAPK.icns",
        "CFBundleIdentifier": "com.pulseapk.pulseapk",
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
    return app


def macos(binary, work, version):
    app = macos_app(binary, work, version, include_dex=WITH_DEX)
    archive = work / f"PulseAPK-{version}-macos-arm64.zip"
    run("ditto", "-c", "-k", "--keepParent", app, archive)
    return archive


def linux(binary, work, version, machine):
    app = work / "PulseAPK.AppDir"
    app.mkdir()
    shutil.copy2(binary, app / "AppRun")
    if WITH_DEX:
        bundle_dex(app, app / "sources")
    icon = app / "usr/share/icons/hicolor/1024x1024/apps/pulseapk.png"
    icon.parent.mkdir(parents=True)
    shutil.copy2(ROOT / "Resources/PulseAPK.png", icon)
    (app / "pulseapk.png").symlink_to(icon.relative_to(app))
    (app / ".DirIcon").symlink_to("pulseapk.png")
    for filename in ("LICENSE.md", "NOTICE"):
        shutil.copy2(ROOT / filename, app)
    (app / "pulseapk.desktop").write_text(
        "[Desktop Entry]\nName=PulseAPK\nType=Application\n"
        "Exec=AppRun\nIcon=pulseapk\nStartupWMClass=pulseapk\nTerminal=false\nCategories=Development;\n"
    )
    arch = "x86_64" if machine == "x86_64" else "aarch64"
    suffix = "x64" if arch == "x86_64" else "arm64"
    archive = work / f"PulseAPK-{version}-linux-{suffix}.AppImage"
    run("appimagetool", app, archive,
        env=dict(os.environ, ARCH=arch, APPIMAGE_EXTRACT_AND_RUN="1"))
    return archive


def main():
    host = platform.system()
    machine = platform.machine().lower()
    supported = {"Darwin": ("arm64",), "Windows": ("amd64", "x86_64"), "Linux": ("x86_64", "aarch64", "arm64")}
    launch = host == "Darwin" and sys.argv[1:2] == ["--run"]
    if not launch and machine not in supported.get(host, ()):
        raise SystemExit(f"Unsupported target {host} {machine}")
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT
    ))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "pulse-desktop")
    if len(version.split(".")) != 3 or not all(s.isdecimal() for s in version.split(".")):
        raise SystemExit("Use a numeric major.minor.patch version for distribution")
    target = Path(metadata["target_directory"])
    destination = target / "packages"
    destination.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    if host == "Darwin":
        env["MACOSX_DEPLOYMENT_TARGET"] = "11.0"
    run("cargo", "build", "--locked", "--release", "-p", "pulse-desktop", env=env)
    binary = target / "release/pulse-desktop"
    if launch:
        # run.sh already provides the helper. Keep the bundle outside packages.
        app = macos_app(binary, target / "run", version, include_dex=False)
        exe = app / "Contents/MacOS/PulseAPK"
        os.execv(exe, [str(exe), *sys.argv[2:]])
    with tempfile.TemporaryDirectory(dir=target) as folder:
        work = Path(folder)
        if host == "Darwin":
            artifact = macos(binary, work, version)
        elif host == "Linux":
            artifact = linux(binary, work, version, machine)
        else:
            artifact = windows(binary, work, version)
        digest = hashlib.sha256(artifact.read_bytes()).hexdigest()
        artifact.replace(destination / artifact.name)
        (destination / (artifact.name + ".sha256")).write_text(
            f"{digest}  {artifact.name}\n", encoding="ascii"
        )
        print(destination / artifact.name)


if __name__ == "__main__":
    main()
