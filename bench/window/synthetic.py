"""Writes recordings that no hand can make: synthetic.py <folder>"""
import math, os, sys

out = sys.argv[1]
os.makedirs(out, exist_ok=True)

def write(name, rows):
    with open(f"{out}/{name}.csv", "w") as f:
        f.write("us,kind,a,b\n" + "".join(f"{t},{k},{a:.3f},{b:.3f}\n" for t, k, a, b in rows))

# One stroke of 5,000 points, one every 2 ms: about four per frame, so it grows for 10 s.
rows = [(0, "move", 1280, 800), (0, "primary", 1, 0)]
for i in range(1, 5000):
    a, r = i * 0.02, 60 + i * 0.13
    rows.append((i * 2000, "move", 1280 + r * math.cos(a) * 1.5, 800 + r * math.sin(a)))
rows.append((10_000_000, "primary", 0, 0))
write("live-stroke", rows)

# Eight short strokes, each after 2 s without any event.
rows, t = [], 0
for k in range(8):
    t += 2_000_000
    x, y = 300 + k * 240, 500
    rows += [(t, "move", x, y), (t, "primary", 1, 0)]
    for i in range(1, 30):
        t += 8333
        rows.append((t, "move", x + 80 * math.sin(i / 5), y + i * 12))
    rows.append((t, "primary", 0, 0))
write("first-stroke", rows)
