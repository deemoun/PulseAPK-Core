"""Check the pinned open-source release APKs outside the benchmark timer."""
import csv
import hashlib
import re
import statistics
import struct
import subprocess
import sys
import zipfile
from pathlib import Path

HASHES = [
    "c29412e02d03e4f0511746a1bcef48c6b73fc1f70c1024fbf04903b0b3f4c485",
    "7c5443c22d6d62c67dfe80df33ea9161ff0fa440f92590bcb45d7008b57613ed",
    "7a311681c6d13444938656152a9bbfa6d9e4b7c076cf057f05069b0bb8563efb",
]


def xml(data):
    """Compare typed AXML records independently of offsets, prefixes and line numbers."""
    def unpack(fmt, pos):
        return struct.unpack_from("<" + fmt, data, pos)

    def string(i):
        return None if i == 0xffffffff else strings[i]

    def read_string(p, utf8):
        if utf8:
            p += 2 if data[p] & 128 else 1
            n = data[p]
            p += 1
            if n & 128:
                n = (n & 127) * 256 + data[p]
                p += 1
            return data[p:p+n].decode("utf-8", "surrogatepass").encode("utf-16le", "surrogatepass").decode("utf-16le")
        n, = unpack("H", p)
        p += 2
        if n & 32768:
            n = ((n & 32767) << 16) + unpack("H", p)[0]
            p += 2
        return data[p:p+2*n].decode("utf-16le")

    p, events, ids = 8, [], ()
    while p < len(data):
        kind, h, size = unpack("HHI", p)
        assert 8 <= h <= size <= len(data) - p
        if kind == 1:
            n, _, flags, base = unpack("4I", p+8)
            strings = [read_string(p+base+off, flags & 256) for off in unpack(f"{n}I", p+h)]
        elif kind == 0x180:
            ids = unpack(f"{(size-h)//4}I", p+h)
        elif kind == 0x102:
            ns, tag, start, stride, count = unpack("IIHHH", p+h)
            attrs = []
            for i in range(count):
                uri, name, _, _, _, ty, val = unpack("IIIHBBI", p+h+start+i*stride)
                attrs.append((string(uri) or "", string(name), ids[name] if name < len(ids) else 0,
                              ty, string(val) if ty == 3 else val))
            events.append((string(ns), string(tag), tuple(sorted(attrs))))
        elif kind == 0x103:
            events.append("end")
        elif kind == 0x104:
            events.append(("text", string(unpack("I", p+h)[0])))
        p += size
    return events


def dex_members(data):
    """Compare declared class, field and method signatures. Ignore code and debug offsets."""
    def u32(pos):
        return struct.unpack_from("<I", data, pos)[0]

    def leb(pos):
        number = 0
        for shift in range(0, 35, 7):
            byte = data[pos]
            pos += 1
            number |= (byte & 127) << shift
            if byte < 128:
                return number, pos
        raise ValueError("Invalid DEX integer")

    def string(index):
        _, start = leb(u32(u32(60) + 4*index))
        return data[start:data.index(b"\0", start)]

    def typename(index):
        return string(u32(u32(68) + 4*index))

    def prototype(index):
        pos = u32(76) + 12*index
        offset = u32(pos+8)
        args = struct.unpack_from(f"<{u32(offset)}H", data, offset+4) if offset else ()
        return tuple(map(typename, args)), typename(u32(pos+4))

    members = []
    for i in range(u32(96)):
        base = u32(100) + 32*i
        owner = typename(u32(base))
        members.append((owner,))
        p = u32(base+24)
        if not p:
            continue
        counts = []
        for _ in range(4):
            count, p = leb(p)
            counts.append(count)
        for kind, count in enumerate(counts):
            index = 0
            for _ in range(count):
                delta, p = leb(p)
                index += delta
                _, p = leb(p)
                if kind >= 2:
                    _, p = leb(p)
                pos = u32(92 if kind >= 2 else 84) + 8*index
                cls, ty, name = struct.unpack_from("<HHI", data, pos)
                assert typename(cls) == owner
                members.append((owner, kind, string(name), prototype(ty) if kind >= 2 else typename(ty)))
    return sorted(members)


def inspect(tools, path, full=False):
    if full:
        subprocess.run([tools / "dexdump", "-c", path], stdout=subprocess.DEVNULL, check=True)
    def dump(mode):
        return subprocess.check_output([tools / "aapt2", "dump", mode, path]).decode()

    resources = dump("resources")
    files = {}
    for line in resources.splitlines():
        if m := re.match(r"    resource (0x\w+) ", line):
            rid = m[1]
        if m := re.match(r"      (\(.*?\)) \(file\) (\S+)", line):
            files[rid, m[1]] = m[2]
    badge = re.sub(r"'res/[^']+'", "'resource'", dump("badging"))
    with zipfile.ZipFile(path) as z:
        assert len(z.namelist()) == len(set(z.namelist()))
        assert z.testzip() is None
        payload = {n: hashlib.sha256(z.read(n)).digest() for n in z.namelist()
                   if n.endswith(".dex") or n.startswith(("lib/", "assets/"))}
        docs = {"manifest": xml(z.read("AndroidManifest.xml"))}
        for key, name in files.items():
            if name.endswith(".xml"):
                data = z.read(name)
                if data.startswith(b"\x03\0\x08\0"):
                    docs[key] = xml(data)
        if full:
            for name in payload:
                if name.endswith(".dex"):
                    payload[name] = dex_members(z.read(name))
    return resources, resource_names(resources), badge, payload, docs


def resource_names(text):
    return dict(re.findall(r"^    resource (0x[0-9a-f]+) (\S+)", text, re.M))


def main(tools, results, timings, *inputs):
    if not __debug__:
        raise RuntimeError("Verification requires Python assertions")
    rows = list(csv.DictReader(timings.open()))
    full = len(rows) == 30
    rounds = 5 if full else 11
    assert len(inputs) == 3 and len(rows) == 6 * rounds
    for i, apk in enumerate(inputs):
        digest = hashlib.sha256(apk.read_bytes()).hexdigest()
        assert digest == HASHES[i]
        verify = subprocess.run([tools / "apksigner", "verify", apk], check=True, capture_output=True)
        print(apk.name, "input signer warnings", (verify.stdout + verify.stderr).count(b"WARNING:"))
        original = inspect(tools, apk, full)
        ids = resource_names(original[0])
        print(i, apk.name, apk.stat().st_size, digest, len(ids), "IDs", len(original[4]), "XML", flush=True)
        for backend in ("rust", "apktool"):
            runs = [r for r in rows if int(r["fixture"]) == i and r["backend"] == backend]
            assert sorted(int(r["round"]) for r in runs) == list(range(rounds))
            exact = 0
            for run in runs:
                path = results / f'{run["round"]}-{i}-{backend}' / "rebuilt.apk"
                out = inspect(tools, path, full)
                assert original[2] == out[2], (path, "badging")
                assert original[3] == out[3], (path, "DEX or assets")
                assert ids == out[1], (path, "resource names")
                differences = [key for key in original[4].keys() | out[4].keys()
                               if original[4].get(key) != out[4].get(key)]
                assert not differences, (path, "XML", len(differences), differences[:5])
                exact += int(original[0] == out[0])
                if backend == "rust":
                    subprocess.run([tools / "zipalign", "-c", "-P", "16", "4", path], check=True)
                    assert original[0] == out[0], (path, "resource dump")
            print(backend, len(runs), "checked,", exact, "identical aapt2 resource dumps", flush=True)
            for phase in ("decode_ms", "build_ms"):
                values = [float(r[phase]) for r in runs if int(r["round"])]
                print(phase, "median", statistics.median(values), "min", min(values), "max", max(values))
    print(len(rows), "outputs checked")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
