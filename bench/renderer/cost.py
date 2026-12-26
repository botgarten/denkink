"""Fits the GPU time of tile frames: python3 bench/renderer/cost.py <folder>...  Needs runs with ALL_FRAMES=1."""
import json, sys, math, statistics as st
rows = [json.loads(l) for d in sys.argv[1:] for l in open(d + "/slow.jsonl")]
N = lambda r, k: r["notes"].get(k, 0)
rows = [r for r in rows if N(r, "lines") > 0 and 0 < N(r, "gpu_ran_ms") < 14]
X = [[1, N(r, "passes"), N(r, "lines") / 1e6, N(r, "area") / 1e6] for r in rows]
y = [N(r, "gpu_ran_ms") for r in rows]
def solve(X, y, w):
    n = len(X[0])
    A = [[sum(k * x[i] * x[j] for x, k in zip(X, w)) for j in range(n)] + [sum(k * x[i] * v for x, v, k in zip(X, y, w))] for i in range(n)]
    for i in range(n):
        p = max(range(i, n), key=lambda k: abs(A[k][i])); A[i], A[p] = A[p], A[i]
        for k in range(n):
            if k != i:
                f = A[k][i] / A[i][i]; A[k] = [a - f * b for a, b in zip(A[k], A[i])]
    return [A[i][n] / A[i][i] for i in range(n)]
# Robust against frames that other programs interrupted.
w = [1.0] * len(y)
for _ in range(30):
    c = solve(X, y, w); e = [v - sum(a * b for a, b in zip(x, c)) for x, v in zip(X, y)]
    w = [1 / max(abs(d), 0.05) for d in e]
print(len(y), "frames: ms = %.2f + %.3f/pass + %.2f ns/line + %.3f ns/px" % tuple(c), "| median error %.2f ms, p95 %.2f ms" % (st.median(map(abs, e)), sorted(map(abs, e))[int(len(e) * .95)]))
by = {}
for r, x, v in zip(rows, X, y): by.setdefault((r["scenario"], math.ceil(math.log2(r["zoom"]) - 1e-9)), []).append((v, sum(a * b for a, b in zip(x, c)), x[2], x[3]))
for k in sorted(by): v = by[k]; print(*k, len(v), "ran/fit %.2f  lines %.0fk  px %.1fM" % (st.median(a / max(b, .1) for a, b, _, _ in v), 1e3 * st.median(a[2] for a in v), st.median(a[3] for a in v)))
