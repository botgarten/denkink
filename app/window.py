"""Summary of the app's frame logs: window.py <log.csv>... """
import csv, os, sys

WARM = 120
def pick(v, q):
    v = sorted(v)
    return v[min(len(v) - 1, int(q * len(v)))] if v else float("nan")

for path in sys.argv[1:]:
    rows = list(csv.DictReader(open(path)))
    warm = 0 if os.path.basename(path).startswith("trace") else WARM
    rows = rows[warm:]
    num = lambda r, k: float(r[k]) if r[k] else None
    col = lambda k: [v for r in rows if (v := num(r, k)) is not None]
    show = lambda v: f"p50 {pick(v, .5):5.2f} p95 {pick(v, .95):5.2f} p99 {pick(v, .99):5.2f} max {max(v, default=float('nan')):5.1f}"
    start = col("start_ms")
    # Times on the screen, each on the display's grid of 1/120 s.
    shown = [num(r, "start_ms") + num(r, "presented_ms") for r in rows if r["presented_ms"]]
    gaps = [b - a for a, b in zip(shown, shown[1:])]
    missed = sum(round(g / (1000 / 120)) - 1 for g in gaps if g > 12)
    print(f"{os.path.basename(path):24} {len(rows)} frames, {len(shown)} with a time on screen, {missed} refreshes missed, tiles missing in {100 * sum(int(r['missing']) > 0 for r in rows) / len(rows):.1f} %")
    total = col("total_ms")
    print(f"   start to GPU done      {show(total)}  above 8.3 ms: {sum(t > 8.33 for t in total)}, above 16.7: {sum(t > 16.7 for t in total)}")
    print(f"   CPU                    {show(col('cpu_ms'))}")
    print(f"   start to screen        {show(col('presented_ms'))}")
    if any(int(r["events"]) for r in rows):
        waits = lambda end, ev: [num(r, end) - num(r, ev) for r in rows if r[end] and r[ev]]
        print(f"   events per frame       {show([int(r['events']) for r in rows if int(r['events'])])}")
        print(f"   last event to GPU done {show(waits('total_ms', 'last_event_ms'))}")
        print(f"   last event to screen   {show(waits('presented_ms', 'last_event_ms'))}")
