"""Prints the results of `stroke-bench sparse`: sparse.py <folder>"""
import json
import sys

for line in open(sys.argv[1] + "/sparse.jsonl"):
    d = json.loads(line)
    f = d.pop("frame_ms", None)
    print(
        *(f"{k} {v:.2f}" if isinstance(v, float) else f"{k} {v}" for k, v in d.items()),
        *(f"{k} {f[k]:.2f}" for k in ("p50", "p95", "p99", "max") if f),
    )
