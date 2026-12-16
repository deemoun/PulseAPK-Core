"""Check the host package and run the native folder test with its shipped helper."""
import argparse
import hashlib
import os
from pathlib import Path
import platform
import plistlib
import re
import subprocess
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def check_windows_runtime(executable):
    # Hosted runners already have the redistributable, so a launch test can miss this.
    sysroot = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
    host = next(line.split()[1] for line in subprocess.check_output(
        ["rustc", "-vV"], text=True
    ).splitlines() if line.startswith("host:"))
    tool = sysroot / "lib/rustlib" / host / "bin/llvm-objdump"
    if os.name == "nt":
        tool = tool.with_suffix(".exe")
    imports = subprocess.check_output([tool, "-p", executable], text=True, errors="replace")
    names = re.findall(r"^\s*DLL Name:\s*(\S+)", imports, re.MULTILINE | re.IGNORECASE)
    if not names:
        raise ValueError(f"Could not read the import table of {executable.name}")
    external = [name for name in names if name.lower().startswith(
        ("vcruntime", "msvcp14", "concrt14", "vcomp14")
    )]
    if external:
        raise ValueError(f"{executable.name} requires the Visual C++ Redistributable: {external}")


def linux_target():
    # Release suffix and ELF e_machine value (EM_X86_64 or EM_AARCH64).
    machine = platform.machine().lower()
    if machine == "x86_64":
        return "x64", 62
    if machine in ("aarch64", "arm64"):
        return "arm64", 183
    raise ValueError(f"Unsupported Linux architecture: {machine}")


def check_linux_runtime(executable):
    arch, expected = linux_target()
    with executable.open("rb") as binary:
        header = binary.read(20)
    if header[:6] != b"\x7fELF\x02\x01" or int.from_bytes(header[18:20], "little") != expected:
        raise ValueError(f"{executable.name} is not a Linux {arch} ELF binary")
    # Inspect version requirements, not the glibc installed on the CI host.
    output = subprocess.check_output(
        ["readelf", "--version-info", "--wide", executable],
        text=True, errors="replace", env=dict(os.environ, LC_ALL="C")
    )
    versions = re.findall(r"Name: GLIBC_([0-9.]+)", output)
    if not versions:
        raise ValueError(f"No glibc requirements found in {executable.name}")
    newest = max(tuple(map(int, v.split("."))) for v in versions)
    required = ".".join(map(str, newest))
    if newest > (2, 36):
        raise ValueError(f"{executable.name} needs glibc {required}, exceeding the 2.36 baseline")
    print(f"{executable.name} requires glibc {required}")


def unpack(work):
    host = platform.system()
    if host == "Linux":
        suffix = f"linux-{linux_target()[0]}.AppImage"
    else:
        suffix = {"Darwin": "macos-arm64.zip", "Windows": "windows-x64.zip"}[host]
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
    if host == "Windows":
        check_windows_runtime(executable)
        check_windows_runtime(helper)
    elif host == "Linux":
        for binary in (package, executable, helper):
            check_linux_runtime(binary)
    return package, helper


def test_helper(work, helper):
    """Smoke-test the packaged binary without the SDK or a device."""
    source = work / "smali"
    source.mkdir()
    (source / "Example.smali").write_text(
        ".class public Lorg/pulse/ci/Example;\n.super Ljava/lang/Object;\n", encoding="ascii"
    )
    dex = work / "classes.dex"
    index = work / "classes.txt"
    subprocess.run([helper, "build", source, dex], check=True)
    subprocess.run([helper, "index", dex, index], check=True)
    if index.read_text(encoding="utf-8").splitlines() != ["Lorg/pulse/ci/Example;"]:
        raise ValueError("Unexpected class index from packaged helper")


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
    with zipfile.ZipFile(apk, "a") as archive:
        for classname, filename in (("Example", "classes.dex"), ("Other", "classes2.dex")):
            (source / "Example.smali").write_text(
                f".class public Lorg/pulse/ci/{classname};\n.super Ljava/lang/Object;\n"
            )
            dex = work / filename
            subprocess.run([helper, "build", source, dex], check=True)
            archive.write(dex, filename)
    editor = subprocess.run(
        ["cargo", "test", "--locked", "-p", "pulse-desktop", "--", "--ignored",
         "--exact", "explorer::tests::packaged_editor_roundtrip"],
        cwd=ROOT, stdout=subprocess.PIPE, text=True,
        env=dict(os.environ, PULSE_DEX_TOOL=str(helper), PULSE_TEST_APK=str(apk)),
    )
    print(editor.stdout)
    editor.check_returncode()
    if "1 passed;" not in editor.stdout:
        raise RuntimeError("Expected the packaged Smali editor test to run")
    test = subprocess.run(
        ["cargo", "test", "--locked", "-p", "pulse-workflows", "--test", "roundtrip",
         "--", "--ignored", "--exact", "decoded_folder_build", "patch_folder_modes"],
        cwd=ROOT, stdout=subprocess.PIPE, text=True,
        env=dict(os.environ, PULSE_DEX_TOOL=str(helper), PULSE_TEST_APK=str(apk),
                 PULSE_PATCH_TEST_OUT=str(work)),
    )
    print(test.stdout)
    test.check_returncode()
    if "2 passed;" not in test.stdout:
        raise RuntimeError("Expected the folder build and patch tests to run")
    for mode in ("manifest", "primary", "full"):
        patched = work / f"{mode}.apk"
        info = subprocess.check_output([aapt, "dump", "badging", patched]).decode()
        for expected in ("versionCode='15'", "versionName='1.5'", "application: label='Pulse QA & Test'"):
            if expected not in info:
                raise ValueError(f"{mode} patch missing {expected}")
        with zipfile.ZipFile(apk) as original, zipfile.ZipFile(patched) as rebuilt:
            for name in ("classes.dex", "classes2.dex"):
                data = rebuilt.read(name)
                if not data.startswith(b"dex\n"):
                    raise ValueError(f"Invalid {name} in {mode}")
                if mode == "manifest" or (mode == "primary" and name == "classes2.dex"):
                    if data != original.read(name):
                        raise ValueError(f"Changed {name} in {mode}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--no-android", action="store_true",
                        help="Check the bundled DEX helper without Android SDK integration tests")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp).resolve()
        artifact, tool = unpack(folder)
        if args.no_android:
            test_helper(folder, tool)
        else:
            test_folder(folder, tool)
        print(f"Verified {artifact.name}")
        if "GITHUB_OUTPUT" in os.environ:
            with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
                print(f"filename={artifact.name}", file=output)
