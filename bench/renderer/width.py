"""Variable against constant width: python3 bench/renderer/width.py <folder>/width"""
import glob, json, sys, statistics as st
ms = {}
for f in glob.glob(sys.argv[1] + "/*/lod.jsonl"):
    width, n, run = f.split("/")[-2].split("-")[:3]
    for r in map(json.loads, open(f)):
        ms.setdefault((r["scenario"], int(n), width), {}).setdefault(run, []).append(r["ms"])
print("| Scenario | Strokes | Constant ms | Variable ms | Ratio | Ratio of each run |\n|---|---|---|---|---|---|")
for scenario, n in sorted({k[:2] for k in ms}):
    a, b = ({r: st.median(v) for r, v in ms[scenario, n, w].items()} for w in ("constant", "taper"))
    m = lambda d: st.median(d.values())
    print(f"| {scenario} | {n} | {m(a):.2f} | {m(b):.2f} | {m(b) / m(a):.2f} | {', '.join('%.2f' % (b[r] / a[r]) for r in sorted(a))} |")
