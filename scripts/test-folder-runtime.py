"""Verify installed native folder builds on the dedicated 720x1600 English test emulator."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import time
import xml.etree.ElementTree as ET

CASES = [
    ("net.gsantner.markor", 164, ".activity.MainActivity", [(644, 1528)]),
    ("org.fossify.math", 10, ".activities.SplashActivity.Green",
     [(95, 920), (625, 1310), (273, 1110), (625, 1500)]),
    ("rkr.simplekeyboard.inputmethod", 150, ".latin.settings.SettingsActivity", [(180, 364)]),
]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("serial")
    parser.add_argument("builds", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--adb", default="adb")
    parser.add_argument("--only", choices=[case[0] for case in CASES])
    args = parser.parse_args()
    if not re.fullmatch(r"emulator-\d+", args.serial):
        parser.error("Use an emulator serial")

    def adb(*cmd):
        return subprocess.check_output([args.adb, "-s", args.serial, *cmd], timeout=45)

    def shell(*cmd):
        return adb("shell", *cmd).decode().strip()

    if shell("getprop", "ro.kernel.qemu") != "1" or "720x1600" not in shell("wm", "size"):
        parser.error("Expected the 720x1600 test emulator")
    args.output.mkdir(exist_ok=True, parents=True)
    failures = []
    for i, (pkg, code, activity, taps) in enumerate(CASES):
        if args.only and pkg != args.only:
            continue
        try:
            apk = args.builds / f"{pkg}_{code}_signed.apk"
            digest = hashlib.sha256(apk.read_bytes()).hexdigest()
            path = shell("pm", "path", pkg).removeprefix("package:")
            if (not re.fullmatch(r"/data/app/[\w.~=+/-]+/base\.apk", path)
                    or shell("sha256sum", path).split()[0] != digest
                    or not re.search(rf"versionCode={code + 1}\b", shell("dumpsys", "package", pkg))):
                raise RuntimeError("Wrong installed APK or version")
            if i == 2:
                shell("ime", "enable", pkg + "/.latin.LatinIME")
            status = shell("am", "start", "-W", "-n", pkg + "/" + activity)
            if "Status: ok" not in status:
                raise RuntimeError(status)
            time.sleep(3)

            def capture(stage):
                base = args.output / f"{pkg}-{stage}"
                Path(f"{base}.png").write_bytes(adb("exec-out", "screencap", "-p"))
                raw = adb("exec-out", "uiautomator", "dump", "/dev/tty").decode()
                xml = raw[raw.index("<hierarchy"):raw.index("</hierarchy>")+12]
                (args.output / f"{pkg}-{stage}.xml").write_text(xml)
                return [v for node in ET.fromstring(xml).iter("node") if node.get("package") == pkg
                        for v in (node.get("text"), node.get("content-desc")) if v]

            before = capture("start")
            if i == 0 and not before:
                # The first immersive activity can show Android's full-screen tutorial.
                tree = ET.parse(args.output / f"{pkg}-start.xml")
                ok = tree.find(".//node[@resource-id='com.android.systemui:id/ok']")
                if ok is not None and tree.find(".//node[@text='Viewing full screen']") is not None:
                    x, y, r, b = map(int, re.findall(r"\d+", ok.get("bounds")))
                    shell("input", "tap", str((x + r) // 2), str((y + b) // 2))
                    time.sleep(1)
                    before = capture("start")
            for x, y in taps:
                shell("input", "tap", str(x), str(y))
                time.sleep(0.2)
            time.sleep(1)
            after = capture("result")
            pid = shell("pidof", pkg)
            if not pid or not before or not after or before == after:
                raise RuntimeError("Expected an interactive foreground activity")
            if i == 0 and "Main View" in after:
                raise RuntimeError("Onboarding did not advance")
            if i == 1 and "12" not in after:
                raise RuntimeError("Expected 7 + 5 = 12")
            if i == 2 and not {"Auto-capitalization", "Show separate number row"}.issubset(after):
                raise RuntimeError("Preferences did not open")
            data = dict(package=pkg, version=code+1, pid=pid, sha256=digest, start=status,
                        before=before, after=after)
            (args.output / f"{pkg}.json").write_text(json.dumps(data, indent=2))
            print(pkg, "PASS", before[:3], after[:3], flush=True)
        except (RuntimeError, ValueError, ET.ParseError, subprocess.SubprocessError) as exc:
            failures.append(pkg)
            print(pkg, "FAIL", exc, flush=True)
    if failures:
        raise SystemExit(f"Failed: {failures}")


if __name__ == "__main__":
    main()
