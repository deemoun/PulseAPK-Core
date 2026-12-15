"""Test an installed PulseDebugFixture on a disposable emulator without clearing it."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import secrets
import subprocess
import sys

PACKAGE = "org.pulse.fixture"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("serial")
    parser.add_argument("original", type=Path)
    parser.add_argument("upgrade", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--expect-mismatch", action="store_true")
    parser.add_argument("--adb", default="adb")
    args = parser.parse_args()
    if not re.fullmatch(r"emulator-\d+", args.serial):
        parser.error("Requires an emulator serial")
    adb = [args.adb, "-s", args.serial]

    def shell(*cmd):
        return subprocess.check_output(adb + ["shell", *cmd], timeout=30).decode().strip()

    def snapshot(apk, version):
        path = shell("pm", "path", PACKAGE).removeprefix("package:")
        digest = hashlib.sha256(apk.read_bytes()).hexdigest()
        if not re.fullmatch(r"/data/app/[\w.~=+/-]+/base\.apk", path) or (
            shell("sha256sum", path).split()[0] != digest
        ):
            raise RuntimeError("Installed APK does not match " + apk.name)
        package = shell("dumpsys", "package", PACKAGE)
        if not re.search(rf"versionCode={version}\b", package):
            raise RuntimeError("Unexpected versionCode")
        return dict(uid=shell("run-as", PACKAGE, "id", "-u"),
                    first_install=re.search(r"firstInstallTime=([^\n]+)", package)[1],
                    files={name: shell("run-as", PACKAGE, "sha256sum", name).split()[0]
                           for name in payload})

    if shell("getprop", "ro.kernel.qemu") != "1":
        parser.error("Requires an emulator")
    args.output.mkdir(parents=True, exist_ok=False)
    payload = {}
    snapshot(args.original, 1)
    shell("am", "force-stop", PACKAGE)
    token = secrets.token_hex(12)
    payload = {
        f"files/upgrade-{token}.bin": secrets.token_bytes(4096),
        f"shared_prefs/upgrade-{token}.xml": (
            f'<map><string name="theme">dark</string><string name="id">{token}</string></map>'
        ).encode(),
    }
    shell("run-as", PACKAGE, "mkdir", "-p", "files", "shared_prefs")
    for name, data in payload.items():
        subprocess.run(adb + ["exec-in", "run-as", PACKAGE, "tee", name],
                       input=data, stdout=subprocess.DEVNULL, check=True, timeout=15)
    before = snapshot(args.original, 1)
    if before["files"] != {p: hashlib.sha256(b).hexdigest() for p, b in payload.items()}:
        raise RuntimeError("Could not seed app data")
    result = subprocess.run(adb + ["install", "-r", str(args.upgrade)], timeout=90,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    print(result.stdout, flush=True)
    if args.expect_mismatch:
        if not result.returncode or "INSTALL_FAILED_UPDATE_INCOMPATIBLE" not in result.stdout:
            raise RuntimeError("Expected a signing identity mismatch")
        apk, version, variant = args.original, 1, "baseline"
    else:
        result.check_returncode()
        apk, version, variant = args.upgrade, 2, "edited"
    after = snapshot(apk, version)
    if after != before:
        raise RuntimeError("Identity or app data changed during replacement")
    subprocess.run([sys.executable, str(Path(__file__).with_name("test-smali-runtime.py")),
                    args.serial, variant, str(apk), str(args.output / "runtime"),
                    "--adb", args.adb], check=True)
    restarted = snapshot(apk, version)
    if restarted != before:
        raise RuntimeError("App data changed after cold starts")
    report = dict(before=before, after=after, restarted=restarted, version=version,
                  install=result.stdout, serial=args.serial)
    (args.output / "upgrade.json").write_text(json.dumps(report, indent=2) + "\n")
    print("UID, first install time, private file and preferences preserved")


if __name__ == "__main__":
    main()
