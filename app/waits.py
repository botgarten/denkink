"""How long events waited for a frame, and how long that frame then took. Median and p95 in ms."""
import csv
import sys

q = lambda v, p: sorted(v)[int(p * (len(v) - 1))]
for path in sys.argv[1:]:
    rows = [r for r in csv.DictReader(open(path)) if r["total_ms"] and r["events_ms"]]
    events = [(-float(e), float(r["total_ms"])) for r in rows for e in r["events_ms"].split()]
    wait, frame, both = [e[0] for e in events], [e[1] for e in events], [sum(e) for e in events]
    print(
        path.split("/")[-1].removesuffix(".csv").ljust(24),
        *(f"{n} {q(v, 0.5):5.2f} / {q(v, 0.95):5.2f} " for n, v in (("wait", wait), ("frame", frame), ("latency", both))),
    )
