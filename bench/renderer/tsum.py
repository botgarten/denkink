import json,sys,collections,statistics as st
g=collections.OrderedDict()
for l in open(sys.argv[1]+"/tiles.jsonl"):
    r=json.loads(l); g.setdefault((r["scenario"],r["tile_px"],r["strokes"],r["hz"],r.get("part",""),r.get("cached","")),[]).append(r)
for k,v in g.items():
    f=lambda q:[r["frame_ms"][q] for r in v]; e=""
    if "time_to_sharp_ms" in v[0]: t=[r["time_to_sharp_ms"] for r in v]; e+=" sharp median %.0f max %.0f ms"%(st.median(t),max(t))
    if "missing_share" in v[0]: e+=" missing %.1f %%"%(100*max(r["missing_share"] for r in v))
    if "held_mb" in v[0]: e+=" held %.0f MB"%v[0]["held_mb"]
    if "delete_ms" in v[0]: e+=" delete %.1f ms"%max(r["delete_ms"] for r in v)
    if "tiles_per_frame_max" in v[0]: e+=" tiles %d, %d/frame"%(v[0]["tiles_rendered"],v[0]["tiles_per_frame_max"])
    if "visible" in v[0] : e+=" visible %d"%v[0]["visible"]
    print(*k,"| p50 %.2f p95 %.2f p99 %.2f max %.1f"%(st.median(f("p50")),max(f("p95")),max(f("p99")),max(f("max"))),e)
