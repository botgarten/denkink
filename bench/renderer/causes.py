"""Why frames were long: python3 bench/renderer/causes.py <folder> [ms]. Needs slow.jsonl."""
import json, sys, collections
limit = float(sys.argv[2]) if len(sys.argv) > 2 else 8.3
rows = [json.loads(l) for l in open(sys.argv[1] + "/slow.jsonl")]
N = lambda r, k: r["notes"].get(k, 0)
def kind(r):
    if N(r, "gpu_late_ms") + N(r, "report_late_ms") > 3: return "GPU started or reported late"
    if sum(r["phases"].values()) - r["cpu_ms"] - r["phases"].get("gpu wait", 0) > 2: return "thread was not running"
    if N(r, "gpu_ran_ms") > 2.2 * (N(r, "estimate_ms") + .5) * max(1, N(r, "slowdown")): return "GPU ran far longer than planned"
    return "planned work too long"
c = collections.defaultdict(list)
for r in rows:
    if r["ms"] > limit: c[r["scenario"], kind(r)].append(r["ms"])
for (scenario, k), v in sorted(c.items()): print(f"{scenario:11} {k:32} {len(v):4}  longest {max(v):.1f} ms")
