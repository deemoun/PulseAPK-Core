"""Check the host package and run the native folder test with its shipped helper."""
import hashlib
import os
from pathlib import Path
import platform
import plistlib
import subprocess
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def unpack(work):
    host = platform.system()
    suffix = {"Darwin": "macos-arm64.zip", "Windows": "windows-x64.zip",
              "Linux": "linux-x64.AppImage"}[host]
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    package = ROOT / "target/packages" / f"PulseAPK-{version}-{suffix}"
    digest = hashlib.sha256(package.read_bytes()).hexdigest()
    if Path(str(package) + ".sha256").read_text().split() != [digest, package.name]:
        raise ValueError("Invalid package checksum")

    if host == "Darwin":
        subprocess.run(["ditto", "-x", "-k", package, work], check=True)
        app = work / "PulseAPK.app"
        subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
        info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
        resources = app / "Contents/Resources"
        executable = app / "Contents/MacOS" / info["CFBundleExecutable"]
        if info["CFBundleShortVersionString"] != version or (
            resources / info["CFBundleIconFile"]
        ).read_bytes() != (ROOT / "Resources/PulseAPK.icns").read_bytes():
            raise ValueError("Incorrect macOS version or icon")
    elif host == "Windows":
        with zipfile.ZipFile(package) as archive:
            archive.extractall(work)
        resources = work / "PulseAPK"
        executable = resources / "PulseAPK.exe"
        # Ask Windows for the count of embedded icon groups, excluding shell defaults.
        import ctypes
        count = ctypes.windll.shell32.ExtractIconExW(str(executable), -1, None, None, 0)
        if count < 1:
            raise ValueError("Missing executable icon")
    else:
        subprocess.run([package, "--appimage-extract"], cwd=work, check=True,
                       stdout=subprocess.DEVNULL)
        resources = work / "squashfs-root"
        executable = resources / "AppRun"
        desktop = (resources / "pulseapk.desktop").read_text().splitlines()
        icon = (ROOT / "Resources/PulseAPK.png").read_bytes()
        if "Icon=pulseapk" not in desktop or any(
            (resources / name).read_bytes() != icon for name in ("pulseapk.png", ".DirIcon")
        ):
            raise ValueError("Invalid Linux launcher icon")

    helper = executable.with_name("pulse-dex" + executable.suffix)
    sources = resources / ("pulse-dex" if host == "Darwin" else "sources/pulse-dex")
    for path in (executable, helper, resources / "LICENSE.md", resources / "NOTICE",
                 sources / "COPYING", sources / "src/main.rs", sources / "vendor/smali/Cargo.toml"):
        if not path.is_file() or not path.stat().st_size:
            raise ValueError(f"Missing or empty package file: {path}")
    return package, helper


def test_folder(work, helper):
    sdk = Path(os.environ.get("ANDROID_HOME") or os.environ["ANDROID_SDK_ROOT"])
    tools = sdk / "build-tools" / os.environ.get("PULSE_BUILD_TOOLS", "35.0.0")
    android = sdk / "platforms" / os.environ.get("PULSE_ANDROID_PLATFORM", "android-35") / "android.jar"
    aapt = tools / ("aapt2.exe" if os.name == "nt" else "aapt2")
    manifest = work / "AndroidManifest.xml"
    manifest.write_text('<manifest xmlns:android="http://schemas.android.com/apk/res/android" '
                        'package="org.pulse.ci"><application android:label="Test"/></manifest>')
    apk = work / "fixture.apk"
    subprocess.run([aapt, "link", "-I", android, "--manifest", manifest, "-o", apk], check=True)
    source = work / "smali"
    source.mkdir()
    (source / "Example.smali").write_text(".class public Lorg/pulse/ci/Example;\n"
                                          ".super Ljava/lang/Object;\n")
    dex = work / "classes.dex"
    subprocess.run([helper, "build", source, dex], check=True)
    with zipfile.ZipFile(apk, "a") as archive:
        archive.write(dex, "classes.dex")
    test = subprocess.run(
        ["cargo", "test", "--locked", "-p", "pulse-workflows", "--test", "roundtrip",
         "--", "--ignored", "--exact", "decoded_folder_build"],
        cwd=ROOT, stdout=subprocess.PIPE, text=True,
        env=dict(os.environ, PULSE_DEX_TOOL=str(helper), PULSE_TEST_APK=str(apk)),
    )
    print(test.stdout)
    test.check_returncode()
    if "1 passed;" not in test.stdout:
        raise RuntimeError("Expected the decoded_folder_build test to run exactly once")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp).resolve()
        artifact, tool = unpack(folder)
        test_folder(folder, tool)
        print(f"Verified {artifact.name}")
        if "GITHUB_OUTPUT" in os.environ:
            with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
                print(f"filename={artifact.name}", file=output)
