"""The middle of all rounds that `measure.sh` wrote, beside each other. python3 table.py FOLDER"""

import glob
import json
import statistics
import sys

ORDER = ["app", "own", "loro", "automerge", "yrs"]
runs = {}
for f in sorted(glob.glob(sys.argv[1] + "/*/*.json")):
    if text := open(f).read():
        r = json.loads(text)
        runs.setdefault((r["strokes"], ORDER.index(r["who"]), r.get("how", "")), []).append(r)


def cell(rounds, k):
    all = [r[k] for r in rounds if k in r]
    if not all:
        return "-"
    return all[0] if isinstance(all[0], str) else f"{statistics.median(all):.3f}"


for name in ["hand", "generated"]:
    some = [(k, r) for k, r in sorted(runs.items(), key=lambda v: (v[0][1], v[0][2] == "parts")) if k[0] == name]
    if not some:
        continue
    print(f"\n{name}, {some[0][1][0]['n']} strokes, rounds: {', '.join(str(len(r)) for _, r in some)}")
    print(f"{'':24}" + "".join(f"{ORDER[k[1]] + ' ' + k[2]:>16}" for k, _ in some))
    keys = []
    for _, rounds in some:
        keys += [k for k in rounds[0] if k not in keys and k not in ("who", "how", "strokes", "n")]
    for k in keys:
        print(f"{k:24}" + "".join(f"{cell(r, k):>16}" for _, r in some))
