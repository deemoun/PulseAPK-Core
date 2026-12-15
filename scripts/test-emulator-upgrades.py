"""Check actual package replacement on a disposable PulseTest AVD."""
import os
from pathlib import Path
import re
import subprocess
import time

APPS = [
    ("net.gsantner.markor", 164, ".activity.MainActivity"),
    ("org.fossify.math", 10, ".activities.SplashActivity.Green"),
    ("rkr.simplekeyboard.inputmethod", 150, ".latin.settings.SettingsActivity"),
]


def main(root, serial, mode):
    sdk = Path(os.environ["ANDROID_HOME"])
    tools = sdk / "build-tools" / "36.0.0"

    def adb(*args, check=True):
        result = subprocess.run([sdk / "platform-tools/adb", "-s", serial, *args],
                                capture_output=True, timeout=90, text=True, check=check)
        return (result.stdout + result.stderr).strip()

    def cert(apk):
        result = subprocess.check_output([tools / "apksigner", "verify", "--print-certs", apk],
                                         text=True, stderr=subprocess.STDOUT)
        return re.search(r"Signer #1 certificate SHA-256 digest: ([a-f0-9]{64})", result)[1]

    def state(package, version):
        dump = adb("shell", "dumpsys", "package", package)
        if not re.search(rf"versionCode={version}\b", dump):
            raise RuntimeError(f"{package} expected installed version {version}")
        uid = re.search(r"uid:(\d+)", adb("shell", "pm", "list", "packages", "-U", package))[1]
        first = re.search(r"firstInstallTime=([^\n]+)", dump)[1]
        return uid, first

    def launch(pkg, activity, tag):
        start = adb("shell", "am", "start", "-W", "-n", pkg + "/" + activity)
        time.sleep(3)
        if "Status: ok" not in start or pkg not in adb("shell", "dumpsys window | grep mCurrentFocus"):
            raise RuntimeError(f"{pkg} failed foreground check after {tag}")
        shot = subprocess.check_output([sdk / "platform-tools/adb", "-s", serial,
                                        "exec-out", "screencap", "-p"], timeout=20)
        (root / f"{pkg}-{tag}.png").write_bytes(shot)

    if not serial.startswith("emulator-") or adb("emu", "avd", "name").splitlines()[0] != "PulseTest":
        raise RuntimeError("Requires disposable PulseTest emulator")
    adb("shell", "svc wifi disable; svc data disable; input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
    print(adb("shell", "getprop ro.build.version.release; getprop ro.build.version.sdk; getconf PAGE_SIZE"))
    for i, (pkg, v, activity) in enumerate(APPS):
        if adb("shell", "pm", "path", pkg, check=False).startswith("package:"):
            raise RuntimeError("Requires an empty emulator")
        if mode == "--compat":
            base = next((root / f"legacy-{i}").glob("*.apk"))
            wrong = root / "local" / f"{i}-1_signed.apk"
            update = root / "compat" / f"{i}-1_signed.apk"
            offline = root / "offline" / f"{i}-2_signed.apk"
            fingerprint = cert(base)
            if not (cert(wrong) != fingerprint == cert(update) == cert(offline)):
                raise RuntimeError("Unexpected compatibility certificate")
            print(pkg, "Uber/native SHA-256", fingerprint)
            runs = [(base, v, [(wrong, v, "mismatch"), (update, v+1, "compat"),
                               (offline, v+2, "offline")])]
        elif mode == "--clean-only":
            base, update = [root / "clean" / f"{i}-{j}_signed.apk" for j in (1, 2)]
            fingerprint = cert(base)
            if cert(update) != fingerprint:
                raise RuntimeError("New profile key changed")
            print(pkg, "fresh Rust profile", fingerprint[:12])
            runs = [(base, v+1, [(update, v+2, "clean")])]
        else:
            old, shared, fallback = [next((root / f"{key}-{i}").glob("*.apk"))
                                     for key in ("legacy", "sdk", "fallback")]
            first, second = [root / "native" / f"{i}-{j}_signed.apk" for j in (1, 2)]
            embedded, sdk_key = cert(old), cert(shared)
            if not (cert(fallback) == embedded != sdk_key == cert(first) == cert(second)):
                raise RuntimeError("Fixture certificates inconsistent")
            print(pkg, "embedded", embedded[:12], "SDK/native", sdk_key[:12])
            runs = [
                (old, v, [(first, v, "mismatch"), (fallback, v+1, "legacy")]),
                (shared, v, [(first, v+1, "shared"), (second, v+2, "native")]),
            ]
        for base, start_version, cases in runs:
            if "Success" not in adb("install", str(base)):
                raise RuntimeError("Clean install failed")
            try:
                initial = state(pkg, start_version)
                for apk, expected, tag in cases:
                    result = adb("install", "-r", str(apk), check=False)
                    required = "INSTALL_FAILED_UPDATE_INCOMPATIBLE" if tag == "mismatch" else "Success"
                    if required not in result or state(pkg, expected) != initial:
                        raise RuntimeError(f"{pkg} {tag} {result}")
                    if tag != "mismatch":
                        launch(pkg, activity, tag)
                    print(pkg, tag, required, "version", expected, "same UID and first install time",
                          "foreground" if tag != "mismatch" else "original retained", flush=True)
            finally:
                adb("uninstall", pkg)


if __name__ == "__main__":
    import argparse
    args = argparse.ArgumentParser()
    args.add_argument("root", type=Path)
    args.add_argument("serial")
    modes = args.add_mutually_exclusive_group()
    for option in ("--clean-only", "--compat"):
        modes.add_argument(option, dest="mode", action="store_const", const=option)
    options = args.parse_args()
    main(options.root, options.serial, options.mode)
