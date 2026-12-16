"""Smoke-test one build per backend on an empty disposable PulseTest AVD."""
import os
from pathlib import Path
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

APPS = [
    ("net.gsantner.markor", 164, ".activity.MainActivity"),
    ("org.fossify.math", 10, ".activities.SplashActivity.Green"),
    ("rkr.simplekeyboard.inputmethod", 150, ".latin.settings.SettingsActivity"),
]


def main(root, serial, run, only=None):
    sdk = Path(os.environ["ANDROID_HOME"])
    tools = sdk / "build-tools" / "36.0.0"

    def adb(*args, check=True):
        result = subprocess.run([sdk / "platform-tools/adb", "-s", serial, *args],
                                capture_output=True, timeout=60, text=True, check=check)
        return (result.stdout + result.stderr).strip()

    if not serial.startswith("emulator-") or adb("emu", "avd", "name").splitlines()[0] != "PulseTest":
        raise RuntimeError("Use a disposable PulseTest emulator")
    if "720x1600" not in adb("shell", "wm", "size"):
        raise RuntimeError("Use the 720x1600 test display")
    adb("shell", "svc wifi disable; svc data disable; input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
    def screenshot(dest):
        shot = subprocess.check_output([sdk/"platform-tools/adb", "-s", serial,
                                        "exec-out", "screencap", "-p"], timeout=15)
        dest.write_bytes(shot)

    def visible_text(package):
        raw = adb("exec-out", "uiautomator", "dump", "/dev/tty")
        tree = ET.fromstring(raw[raw.index("<hierarchy"):raw.index("</hierarchy>")+12])
        return [v for node in tree.iter("node") if node.get("package") == package
                for v in (node.get("text"), node.get("content-desc")) if v]

    failures = []
    out = root / (run + "-launch")
    out.mkdir()
    print(adb("shell", "getprop ro.build.version.release; getprop ro.build.version.sdk; getconf PAGE_SIZE"))
    for index, (pkg, version, activity) in enumerate(APPS):
        if only is not None and index != only:
            continue
        reference = None
        if adb("shell", "pm", "path", pkg, check=False).startswith("package:"):
            raise RuntimeError("Use a clean AVD")
        for variant in ["original", "rust", "apktool"]:
            tag = f"{index}-{variant}"
            apk = root / f"{pkg}_{version}.apk"
            if variant != "original":
                unsigned = root / run / f"0-{index}-{variant}" / "rebuilt.apk"
                aligned = out / f"{tag}-aligned.apk"
                apk = out / f"{tag}.apk"
                subprocess.run([tools/"zipalign", "-P", "16", "4", unsigned, aligned], check=True)
                subprocess.run([tools/"apksigner", "sign", "--ks", root/"local.p12",
                                "--ks-pass", "pass:android", "--out", apk, aligned], check=True)
            subprocess.run([tools/"apksigner", "verify", apk], check=True, capture_output=True)
            result = adb("install", str(apk), check=False)
            if "Success" not in result:
                failures.append(tag)
                print(tag, result, flush=True)
                continue
            try:
                if index == 2:
                    # Cancelling the initial prompt closes Settings. Enable only
                    # in this empty emulator and leave the default IME unchanged.
                    ime = pkg + "/.latin.LatinIME"
                    # Package installation can finish before IME registration.
                    for _ in range(30):
                        if ime in adb("shell", "ime", "list", "-a", "-s").splitlines():
                            break
                        time.sleep(0.5)
                    else:
                        raise RuntimeError("Keyboard registration timed out")
                    adb("shell", "ime", "enable", ime)
                start = adb("shell", "am", "start", "-W", "-n", pkg+"/"+activity, check=False)
                time.sleep(3)
                screenshot(out / f"{tag}-start.png")
                if pkg not in adb("shell", "dumpsys window | grep mCurrentFocus", check=False):
                    raise RuntimeError("Not in foreground after launch")
                # Fresh-profile UI, 720x1600, density 320, English.
                taps = [
                    [(644, 1528)],  # Markor onboarding, next page
                    [(95, 920), (625, 1310), (273, 1110), (625, 1500)],  # 7 + 5 =
                    [(180, 364)],  # Open Preferences
                ][index]
                for x, y in taps:
                    adb("shell", "input", "tap", str(x), str(y))
                    time.sleep(0.45 if index == 2 else 0.12)
                time.sleep(1)
                screenshot(out / f"{tag}.png")
                labels = visible_text(pkg)
                (out / f"{tag}.txt").write_text("\n".join(labels))
                focus = adb("shell", "dumpsys window | grep mCurrentFocus", check=False)
                pid = adb("shell", "pidof", pkg, check=False)
                log = adb("logcat", "-d", "-t", "1500", "AndroidRuntime:E", "ActivityManager:W",
                          "art:E", "libc:F", "*:S", check=False)
                (out / f"{tag}.log").write_text(start+"\n"+focus+"\n"+log)
                if not labels:
                    raise RuntimeError("No application UI found")
                if index == 0 and "Main View" in labels:
                    raise RuntimeError("Onboarding did not advance")
                if index == 1 and "12" not in labels:
                    raise RuntimeError("7 + 5 did not return 12")
                if index == 2 and not {"Auto-capitalization", "Show separate number row"}.issubset(labels):
                    raise RuntimeError("Preferences did not open")
                if variant == "original":
                    reference = labels
                if labels != reference:
                    raise RuntimeError("Visible content differs from original")
                if "Status: ok" not in start or pkg not in focus or not pid:
                    raise RuntimeError("Activity exited or lost focus")
                print(tag, "PASS", focus.split(" u0 ")[-1].rstrip("}"), labels[:3], flush=True)
            except (RuntimeError, ValueError, subprocess.SubprocessError, ET.ParseError) as error:
                failures.append(tag)
                print(tag, "FAIL", error, flush=True)
            finally:
                adb("uninstall", pkg)
    if failures:
        raise SystemExit(f"Failed cases: {failures}")


if __name__ == "__main__":
    main(Path(sys.argv[1]), sys.argv[2], sys.argv[3],
         int(sys.argv[4]) if len(sys.argv) > 4 else None)
