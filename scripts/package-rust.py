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


def run(*args, **kwargs):
    subprocess.run(args, check=True, cwd=ROOT, **kwargs)


def windows(binary, work, version):
    stem = f"PulseAPK-{version}-windows-x64"
    folder = work / NAME
    folder.mkdir()
    shutil.copy2(binary.with_suffix(".exe"), folder / "PulseAPK.exe")
    for name in ("LICENSE.md", "LICENSE-APACHE", "NOTICE"):
        shutil.copy2(ROOT / name, folder)
    return Path(shutil.make_archive(str(work / stem), "zip", work, NAME))


def macos_app(binary, work, version):
    app = work / (NAME + ".app")
    contents = app / "Contents"
    resources = contents / "Resources"
    resources.mkdir(parents=True, exist_ok=True)
    (contents / "MacOS").mkdir(exist_ok=True)
    shutil.copy2(binary, contents / "MacOS/PulseAPK")
    shutil.copy2(ROOT / "Resources/PulseAPK.icns", resources)
    for filename in ("LICENSE.md", "LICENSE-APACHE", "NOTICE"):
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
    app = macos_app(binary, work, version)
    archive = work / f"PulseAPK-{version}-macos-arm64.zip"
    run("ditto", "-c", "-k", "--keepParent", app, archive)
    return archive


def linux(binary, work, version, machine):
    app = work / "PulseAPK.AppDir"
    app.mkdir()
    shutil.copy2(binary, app / "AppRun")
    icon = app / "usr/share/icons/hicolor/1024x1024/apps/pulseapk.png"
    icon.parent.mkdir(parents=True)
    shutil.copy2(ROOT / "Resources/PulseAPK.png", icon)
    (app / "pulseapk.png").symlink_to(icon.relative_to(app))
    (app / ".DirIcon").symlink_to("pulseapk.png")
    for filename in ("LICENSE.md", "LICENSE-APACHE", "NOTICE"):
        shutil.copy2(ROOT / filename, app)
    (app / "pulseapk.desktop").write_text(
        "[Desktop Entry]\nName=PulseAPK\nType=Application\n"
        "Exec=AppRun\nIcon=pulseapk\nStartupWMClass=pulseapk\nTerminal=false\nCategories=Development;\n"
        "Actions=Explore;Analyse;Settings;\n"
        "\n[Desktop Action Explore]\nName=Explore Code\nName[ru]=Просмотр кода\nExec=AppRun --explore-code\n"
        "\n[Desktop Action Analyse]\nName=APK Analyser\nName[ru]=Анализатор APK\nExec=AppRun --apk-analyser\n"
        "\n[Desktop Action Settings]\nName=Settings\nName[ru]=Настройки\nExec=AppRun --settings\n"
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
        # Keep the bundle outside packages.
        app = macos_app(binary, target / "run", version)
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
