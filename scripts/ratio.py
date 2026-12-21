import json,statistics as st,collections,sys
def load(d):
    m=collections.defaultdict(list)
    for l in open(d+"/raw.jsonl"):
        r=json.loads(l); m[r["scenario"],r["strokes"]].append((r["frame_ms"]["p50"],r["frame_ms"]["p95"]))
    return {k:(st.median(x[0] for x in v),max(x[1] for x in v)) for k,v in m.items()}
D=sys.argv[1]; o=load(D+"/opaque")
for n in ("alpha","taper"):
    for k,v in load(f"{D}/{n}").items(): print(f"{n:<6}{k[0]:<11}{k[1]:>7}  opaque {o[k][0]:6.2f}/{o[k][1]:6.2f}  {n} {v[0]:6.2f}/{v[1]:6.2f}  x{v[0]/o[k][0]:.3f}")
