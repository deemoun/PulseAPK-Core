"""macOS paired DEX benchmark. Usage: python3 run.py WORK APKDIR [PAIRS]."""
import csv
import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time
import zipfile

HERE = Path(__file__).resolve().parent
INPUTS = {
    "Markor": "net.gsantner.markor_164.apk",
    "Calculator": "org.fossify.math_10.apk",
    "Keyboard": "rkr.simplekeyboard.inputmethod_150.apk",
}
ENGINES = ["upstream", "pulse"]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def tree(path):
    files = sorted(path.iterdir())
    h = hashlib.sha256()
    for f in files:
        h.update(f.name.encode() + b"\0" + bytes.fromhex(digest(f)))
    return h.hexdigest(), len(files) - 1  # dex-version is not a class


def measure(exe, mode, src, dst):
    env = dict(os.environ, PULSE_DEX_PROFILE="1", LC_ALL="C")
    env.pop("PULSE_DEX_STRICT", None)
    start = time.perf_counter_ns()
    r = subprocess.run(["/usr/bin/time", "-l", exe, mode, src, dst],
                       env=env, capture_output=True, text=True)
    elapsed = (time.perf_counter_ns() - start) / 1e6
    if r.returncode:
        raise RuntimeError(r.stderr)
    phase = "Disassemble" if mode == "decode" else "Assemble"
    ms = re.search(rf"^{phase} ([0-9.]+) ms", r.stderr, re.M)[1]
    rss = int(re.search(r"(\d+)\s+maximum resident set size", r.stderr)[1])
    return ms, round(elapsed, 3), rss


def main(work, apks, pairs):
    assert sys.platform == "darwin" and pairs > 0
    reference = (HERE.parent / "apk-2.0.6/full-verification.txt").read_text()
    with tempfile.TemporaryDirectory(dir=work) as tmp, (work / "runs.csv").open("w") as out:
        root = Path(tmp)
        jobs = {}
        for app, name in INPUTS.items():
            apk = apks / name
            sha = digest(apk)
            if f"{name} {apk.stat().st_size} {sha} " not in reference:
                raise ValueError(f"Unexpected input: {apk}")
            print(app, sha, flush=True)
            folder = root / app
            folder.mkdir()
            with zipfile.ZipFile(apk) as z:
                jobs[app] = []
                for member in sorted(z.namelist()):
                    if re.fullmatch(r"classes\d*\.dex", member):
                        dex = folder / member
                        dex.write_bytes(z.read(member))
                        jobs[app].append(dex)
            if not jobs[app]:
                raise ValueError(name)
        rows = csv.writer(out)
        rows.writerow("round app dex mode engine position core_ms wall_ms peak_rss_bytes classes output_sha256".split())
        expected = {}
        order = list(jobs)
        for n in range(pairs + 1):
            for app in order:
                for dex in jobs[app]:
                    common = dex.with_suffix(".smali")
                    for mode in ("decode", "build"):
                        first = (n + list(INPUTS).index(app)) % 2 if n else 0
                        for pos, engine in enumerate(ENGINES[first:] + ENGINES[:first]):
                            exe = work / engine / "target/release/pulse-dex"
                            with tempfile.TemporaryDirectory(dir=root) as stage:
                                dest = Path(stage) / "result"
                                if n == 0 and mode == "decode" and pos == 0:
                                    dest = common
                                src = dex if mode == "decode" else common
                                metrics = measure(exe, mode, src, dest)
                                if mode == "decode":
                                    fingerprint, classes = tree(dest)
                                else:
                                    fingerprint = digest(dest)
                                    classes = expected[dex, "decode"][1]
                                key = dex, mode
                                if expected.setdefault(key, (fingerprint, classes)) != (fingerprint, classes):
                                    raise ValueError(f"Output mismatch {app} {dex.name} {mode} {engine}")
                                rows.writerow([n, app, dex.name, mode, engine, pos, *metrics, classes, fingerprint])
                                out.flush()
                print(f"pair {n} {app} OK", flush=True)
            order = order[1:] + order[:1]


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(), Path(sys.argv[2]), int(sys.argv[3]) if len(sys.argv) > 3 else 6)
