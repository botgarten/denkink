"""What a recording contains: trace.py <trace.csv>..."""
import csv, math, os, sys

for path in sys.argv[1:]:
    rows = [(int(t) / 1e6, k, float(a), float(b)) for t, k, a, b in list(csv.reader(open(path)))[1:]]
    strokes, live = [], None
    for t, k, a, b in rows:
        if k == "primary":
            if a and live is None:
                live = []
            elif not a and live is not None:
                strokes.append(live)
                live = None
        elif k == "move" and live is not None:
            live.append((t, a, b))
    strokes = [s for s in strokes if s]
    pairs = [(p, q) for s in strokes for p, q in zip(s, s[1:])]
    pick = lambda v, q: sorted(v)[int(q * (len(v) - 1))] if v else float("nan")
    ms = [(q[0] - p[0]) * 1e3 for p, q in pairs]
    px = [math.dist(p[1:], q[1:]) for p, q in pairs]
    wide = [max(max(p[i] for p in s) - min(p[i] for p in s) for i in (1, 2)) for s in strokes]
    print(f"{os.path.basename(path)}: {len(rows)} events, {len(strokes)} strokes, {sum(map(len, strokes))} points, "
          f"{sum(s[-1][0] - s[0][0] for s in strokes):.1f} s drawn, last stroke ends at {strokes[-1][-1][0]:.1f} s")
    print(f"   between points: {pick(ms, .5):.2f} ms (p5 {pick(ms, .05):.2f}, p95 {pick(ms, .95):.2f}), "
          f"{pick(px, .5):.1f} px (p95 {pick(px, .95):.1f}, max {max(px):.0f}); widest stroke {max(wide):.0f} px")
