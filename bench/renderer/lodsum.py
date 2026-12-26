import json,sys,collections,statistics as st
g=collections.OrderedDict()
for l in open(sys.argv[1]+"/lod.jsonl"):
    try: r=json.loads(l)
    except: break
    g.setdefault((r["scenario"],r["backend"],r["pass"]),[]).append(r)
for k,v in g.items():
    ms=sorted(r["ms"] for r in v); print(k,len(v),"p50 %.2f p95 %.2f max %.1f"%(ms[len(ms)//2],ms[int(len(ms)*.95)],ms[-1]))
    o=collections.OrderedDict()
    for r in v: o.setdefault(r["metrics"].get("level",0),[]).append(r)
    for z,w in o.items():
        q=lambda n:[r["metrics"].get(n,0) for r in w]
        print("   L%3d n=%3d ms p50 %6.2f max %6.1f seg %8d build %6.1f up %5.1fMB held %4d draws %6d update max %5.1f fb %d"%(z,len(w),st.median(r["ms"] for r in w),max(r["ms"] for r in w),st.median(q("segments_drawn")),sum(q("level_build_ms")),sum(q("uploaded_bytes"))/1e6,max(q("held_bytes"))/1e6,st.median(q("draws")),max(q("update_ms")),sum(1 for x in q("fallback_strokes") if x)))
