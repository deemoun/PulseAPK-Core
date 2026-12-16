"""Verify the PulseDebugFixture button in a dedicated, unlocked Android emulator."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import time
import xml.etree.ElementTree as ET
import zipfile

PACKAGE = "org.pulse.fixture"


def verify_fixture_gadget(apk):
    """The original ARM64 fixture ships one Gadget and its matching config."""
    expected = {
        "libpulsefixture.so": "6c35774882220c30dd5b2629add54600add28dabd5951f970e0098938436abc9",
        "libpulsefixture.config.so": "9ca22e2f0f0acee26d6278da5459a6b2981389036e34c6d8ce4c0d55ff96c452",
    }
    with zipfile.ZipFile(apk) as archive:
        libs = sorted(n for n in archive.namelist() if n.startswith("lib/") and n.endswith(".so"))
        if libs != sorted("lib/arm64-v8a/" + name for name in [*expected, "libcheck.so"]):
            raise RuntimeError("Missing, duplicate or unexpected fixture libraries")
        for name, digest in expected.items():
            if hashlib.sha256(archive.read("lib/arm64-v8a/" + name)).hexdigest() != digest:
                raise RuntimeError(f"Fixture component changed: {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("serial")
    parser.add_argument("variant", choices=["baseline", "edited", "hello", "custom"])
    parser.add_argument("apk", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--adb", default="adb")
    args = parser.parse_args()
    if not re.fullmatch(r"emulator-\d+", args.serial):
        parser.error("Choose an emulator serial")

    def adb(*command):
        return subprocess.check_output(
            [args.adb, "-s", args.serial, *command], timeout=45
        )

    def shell(*command):
        return adb("shell", *command).decode().strip()

    if shell("getprop", "ro.kernel.qemu") != "1":
        parser.error("Requires an Android emulator")
    path = shell("pm", "path", PACKAGE).removeprefix("package:")
    digest = hashlib.sha256(args.apk.read_bytes()).hexdigest()
    if not re.fullmatch(r"/data/app/[\w.~=+/-]+/base\.apk", path) or (
        shell("sha256sum", path).split()[0] != digest
    ):
        parser.error("Install the exact test APK before running this check")

    if args.variant in ("hello", "custom"):
        verify_fixture_gadget(args.apk)

    args.output.mkdir(parents=True, exist_ok=False)
    delta = 3 if args.variant == "edited" else 1
    titles = {"baseline": "Pulse debug fixture", "edited": "Pulse editor test",
              "hello": "Hello world!", "custom": "Hello from Frida · step {step}"}
    results = []
    dump = f"/data/local/tmp/pulse-{time.time_ns()}.xml"

    def check(step, pid, name):
        title = titles[args.variant].format(step=step)
        deadline = time.monotonic() + 25
        while time.monotonic() < deadline:
            shell("uiautomator", "dump", dump)
            xml = adb("exec-out", "cat", dump)
            root = ET.fromstring(xml)
            for node in root.iter("node"):
                if (node.get("package") != PACKAGE or
                        node.get("class") != "android.widget.Button"):
                    continue
                label = node.get("text", "")
                if not re.fullmatch(
                    rf"{re.escape(title)}\nFrida [\d.]+ \| pid {pid} \| step {step}\nTap to advance",
                    label,
                ):
                    continue
                if shell("run-as", PACKAGE, "cat", "files/step") != str(step):
                    raise RuntimeError("Counter on disk differs from the button")
                (args.output / f"{name}.xml").write_bytes(xml)
                (args.output / f"{name}.png").write_bytes(adb("exec-out", "screencap", "-p"))
                print(name, label.replace("\n", " "), flush=True)
                results.append(dict(stage=name, pid=pid, step=step, label=label))
                x, y, right, bottom = map(int, re.findall(r"\d+", node.get("bounds")))
                return str((x + right) // 2), str((y + bottom) // 2)
        raise RuntimeError(f"Missing {title} at step {step} for PID {pid}")

    try:
        for launch in range(1, 4):
            shell("am", "force-stop", PACKAGE)
            status = shell("am", "start", "-W", "-n", PACKAGE + "/.MainActivity")
            if "Status: ok" not in status:
                raise RuntimeError(status)
            pid = shell("pidof", PACKAGE)
            if not pid.isdecimal() or any(r["pid"] == pid for r in results):
                raise RuntimeError(f"Expected a new process, got {pid}")
            point = check(delta, pid, f"{launch}-launch")
            shell("input", "tap", *point)
            check(2 * delta, pid, f"{launch}-tap")
    finally:
        shell("rm", "-f", dump)
    report = dict(sha256=digest, variant=args.variant, serial=args.serial,
                  api=shell("getprop", "ro.build.version.sdk"),
                  abi=shell("getprop", "ro.product.cpu.abi"), checks=results)
    (args.output / "results.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
