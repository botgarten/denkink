"""Long frames of a tiles run: python3 bench/renderer/slow.py <folder> [ms]"""
import json, sys, collections
limit = float(sys.argv[2]) if len(sys.argv) > 2 else 8.3
rows = [json.loads(l) for l in open(sys.argv[1] + "/slow.jsonl")]
rows = [r for r in rows if r["ms"] > limit]
cause = collections.Counter((r["scenario"], max(r["phases"], key=r["phases"].get)) for r in rows)
for (scenario, phase), n in cause.most_common():
    print(f"{scenario:11} mostly {phase:9} {n}")
for r in sorted(rows, key=lambda r: -r["ms"])[:25]:
    top = sorted(r["phases"].items(), key=lambda p: -p[1])[:4]
    big = [f"{k} {b/1e6:.1f}MB" for k, b in r["created"] if b > 100_000]
    print(f"{r['ms']:5.1f} ms {r['scenario']:10} z {r['zoom']:<6.3g}", " ".join(f"{k} {v:.1f} (ran {r['running'][k]:.1f})" for k, v in top),
          f"| gpu late {r['notes'].get('gpu_late_ms',0):.1f} ran {r['notes'].get('gpu_ran_ms',0):.1f} report late {r['notes'].get('report_late_ms',0):.1f} | est {r['notes'].get('estimate_ms', 0):.1f} x{r['notes'].get('slowdown', 0):.1f} up {r['uploads']}/{r['uploaded_bytes']/1e6:.1f}MB created {len(r['created'])}", *big)
