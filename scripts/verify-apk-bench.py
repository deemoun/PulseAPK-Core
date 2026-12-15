"""Verify the Preview 3 synthetic fixtures outside the timed decode/build loops."""
import csv
import json
import xml.etree.ElementTree as ET
import hashlib
import re
import statistics
import subprocess
import sys
import zipfile
from pathlib import Path


def inspect(tools, apk):
    def run(tool, *args):
        return subprocess.check_output([tools / tool, *args, apk])

    with zipfile.ZipFile(apk) as z:
        assert z.testzip() is None
        assert len(z.namelist()) == len(set(z.namelist()))
        payload = {n: hashlib.sha256(z.read(n)).digest() for n in z.namelist()
                   if n not in ("AndroidManifest.xml", "classes.dex", "resources.arsc")}
        magic = z.read("classes.dex")[:8]
    # Skip input filenames, absolute code offsets and the encoded instruction bytes.
    # Keep every decoded opcode, operand, register count, class and method.
    dump = run("dexdump", "-d").split(b"\n", 2)[2]
    dump = re.sub(rb"(?m)^[0-9a-f]+:[^|\n]*\|(?:\[[0-9a-f]+\] )?", b"", dump)
    resources = run("aapt2", "dump", "resources").replace(b" PUBLIC\n", b"\n")
    return dict(payload=payload, badging=run("aapt2", "dump", "badging"),
                resources=resources, instructions=hashlib.sha256(dump).digest(),
                classes=dump.count(b"Class descriptor"), magic=magic)


def verify_project(folder, apk):
    project, = folder.glob("PulseAPK-*/project")
    assert not list(project.rglob("resources.arsc")), project
    index = json.loads((project / "pulse-project.json").read_text())
    assert index["version"] == 2
    assert any(e["name"] == "resources.arsc" and e["kind"] == "Table" for e in index["entries"])
    model = json.loads((project / "resources.json").read_text(encoding="utf-8"))
    assert model["packages"][0]["type_names"] == ["string"]
    xml = ET.parse(project / "res/values/strings.xml")
    size = {"small": 50, "medium": 1200, "large": 4500}[apk.parent.name]
    assert len(xml.getroot()) == size
    assert {s.get("name"): s.text for s in xml.findall("string")} == {
        f"item_{i}": f"Entry {i} for {apk.parent.name}" for i in range(size)
    }


def main(tools, outputs, timings, *inputs, compiled=False):
    with timings.open() as f:
        rows = list(csv.DictReader(f))
    assert len(rows) == 22 * len(inputs)
    for i, apk in enumerate(inputs):
        baseline = inspect(tools, apk)
        print(i, apk.stat().st_size, hashlib.sha256(apk.read_bytes()).hexdigest(),
              baseline["classes"], "classes", flush=True)
        for backend in ("apktool", "rust"):
            samples = [r for r in rows if int(r["fixture"]) == i and r["backend"] == backend]
            assert sorted(int(r["round"]) for r in samples) == list(range(11))
            for row in samples:
                path = outputs / f'{row["round"]}-{i}-{backend}' / "rebuilt.apk"
                if compiled and backend == "rust":
                    verify_project(path.parent, apk)
                result = inspect(tools, path)
                for key in baseline:
                    if key == "magic" and backend == "apktool":
                        continue
                    assert result[key] == baseline[key], (path, key)
                if backend == "rust":
                    subprocess.run([tools / "zipalign", "-c", "-P", "16", "4", path], check=True)
            for phase in ("decode_ms", "build_ms"):
                values = [float(r[phase]) for r in samples if int(r["round"])]
                print(backend, phase, "median", statistics.median(values),
                      "min", min(values), "max", max(values), flush=True)
    print(len(rows), "verified outputs")
    if compiled:
        print(len(rows) // 2, "native projects verified with XML sources and no original resources.arsc")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run verification without -O")
    compiled = sys.argv[1:2] == ["--compiled"]
    main(*map(Path, sys.argv[2:] if compiled else sys.argv[1:]), compiled=compiled)
