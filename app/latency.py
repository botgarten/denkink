"""Latency of recorded strokes: latency.py <log.csv>...  Logs of the same name up to the last dash
are runs of the same scenario: median of the medians, worst 95th percentile."""
import collections, csv, os, sys

FRAME = 1000 / 120
pick = lambda v, q: sorted(v)[int(q * (len(v) - 1))] if v else float("nan")

def read(path):
    rows = list(csv.DictReader(open(path)))
    done = [r for r in rows if r["total_ms"]]
    # Every event until the frame that shows it is finished.
    event = [float(r["total_ms"]) - float(e) for r in done for e in r["events_ms"].split()]
    screen = [float(r["presented_ms"]) - float(e) for r in done if r["presented_ms"] for e in r["events_ms"].split()]
    delay = [float(r["presented_ms"]) - float(r["total_ms"]) for r in done if r["presented_ms"]]
    return rows, event, screen, delay

groups = collections.defaultdict(list)
for p in sys.argv[1:]:
    groups[os.path.basename(p).removesuffix(".csv").rpartition("-")[0]].append(read(p))
for name, runs in groups.items():
    # The first frame loads the document.
    frames = [[r for r in rows[1:] if r["total_ms"]] for rows, *_ in runs]
    if name.startswith("live-stroke"):
        for what in ("cpu_ms", "total_ms"):
            parts = []
            for lo in range(0, 5000, 1000):
                v = [[float(r[what]) for r in f if lo < int(r["points"]) <= lo + 1000] for f in frames]
                parts.append(f"{pick([pick(x, .5) for x in v], .5):.2f}/{max(pick(x, .95) for x in v):.2f}")
            print(f"{name:26} {what:9} median/p95 per 1,000 points: {'  '.join(parts)}")
        idle = [[float(r["total_ms"]) for r in f if int(r["points"]) == 0 and not r["events_ms"]] for f in frames]
        print(f"{name:26} without a stroke: total {pick([pick(x, .5) for x in idle], .5):.2f}/{max(pick(x, .95) for x in idle):.2f}")
    elif name.startswith("first-stroke"):
        first = []
        for rows, *_ in runs:
            at = [i for i, r in enumerate(rows) if int(r["points"]) and not int(rows[i - 1]["points"])]
            first += [rows[i:i + 10] for i in at]
        worst = [max(float(r["total_ms"]) for r in f) for f in first]
        by = [pick([float(f[k]["total_ms"]) for f in first if len(f) > k], .5) for k in range(10)]
        print(f"{name:26} {len(first)} strokes, slowest of the first 10 frames: median {pick(worst, .5):.2f}, max {max(worst):.2f}, above 8.3 ms: {sum(w > 8.33 for w in worst)}")
        print(f"{'':26} median of frame 1 to 10: {' '.join(f'{b:.2f}' for b in by)}")
    else:
        med, p95 = pick([pick(e, .5) for _, e, _, _ in runs], .5), max(pick(e, .95) for _, e, _, _ in runs)
        long = [float(r["total_ms"]) for f in frames for r in f]
        print(f"{name:26} {len(runs)} runs, {len(runs[0][1])} events: to finished {med:.2f} / p95 {p95:.2f} ms ({med / FRAME:.2f} / {p95 / FRAME:.2f} frames), "
              f"to screen {pick([pick(s, .5) for _, _, s, _ in runs], .5):.1f} / {max(pick(s, .95) for _, _, s, _ in runs):.1f}, "
              f"finished to screen {pick([pick(d, .5) for *_, d in runs], .5):.1f}; frames p99 {max(pick([float(r['total_ms']) for r in f], .99) for f in frames):.1f}, above 8.3: {sum(x > 8.33 for x in long)}, above 16.7: {sum(x > 16.7 for x in long)}")
