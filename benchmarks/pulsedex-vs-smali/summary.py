"""Summarize sequential DEX operations per app, excluding the warmup."""
from collections import defaultdict
import csv
from pathlib import Path
from statistics import median
import sys

path = Path(sys.argv[1])
runs = defaultdict(list)
fingerprints = defaultdict(set)
with path.open() as f:
    for row in csv.DictReader(f):
        n = int(row["round"])
        key = row["app"], row["mode"], row["engine"], n
        runs[key].append(row)
        fingerprints[row["app"], row["mode"], row["dex"]].add(row["output_sha256"])
assert all(len(values) == 1 for values in fingerprints.values())
pairs = max(k[-1] for k in runs)
assert pairs > 0
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["app", "mode", "classes", "upstream_ms", "pulse_ms", "speedup",
                 "upstream_wall_ms", "pulse_wall_ms", "wall_speedup",
                 "upstream_MiB", "pulse_MiB", "rss_change_pct"])
for app in dict.fromkeys(k[0] for k in runs):
    for mode in ("decode", "build"):
        values = {}
        for engine in ("upstream", "pulse"):
            samples = []
            for n in range(1, pairs + 1):
                rows = runs[app, mode, engine, n]
                assert sorted(r["dex"] for r in rows) == sorted(
                    d for a, m, d in fingerprints if (a, m) == (app, mode))
                classes = sum(int(r["classes"]) for r in rows)
                samples.append((sum(float(r["core_ms"]) for r in rows),
                                sum(float(r["wall_ms"]) for r in rows),
                                max(int(r["peak_rss_bytes"]) for r in rows) / 2**20))
            values[engine] = [median(column) for column in zip(*samples)]
        u, uw, ur = values["upstream"]
        p, pw, pr = values["pulse"]
        writer.writerow([app, mode, classes] + [f"{v:.2f}" for v in
                         (u, p, u/p, uw, pw, uw/pw, ur, pr, (pr/ur - 1)*100)])
