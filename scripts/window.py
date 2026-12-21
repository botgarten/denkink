"""Window runs: win.py <csv>..."""
import csv,sys,statistics as st
for f in sys.argv[1:]:
    r=[{k:float(v) for k,v in x.items()} for x in csv.DictReader(open(f))][120:]
    q=lambda v,p:sorted(v)[min(len(v)-1,int(len(v)*p))]
    iv=[b["start_ms"]-a["start_ms"] for a,b in zip(r,r[1:])]
    span=(r[-1]["start_ms"]-r[0]["start_ms"])/1e3
    print(f.split("/")[-1],"%d frames %.1f fps, missed %d (%.2f %%)"%(len(r),len(iv)/span,sum(round(i/8.333)-1 for i in iv if i>12.5),100*sum(i>12.5 for i in iv)/len(iv)))
    for k in("cpu_ms","update_ms","gpu_ms","total_ms"):
        v=[x[k] for x in r if x[k]>0]
        if v: print("   %-10s n %4d p50 %.2f p95 %.2f p99 %.2f max %.1f"%(k,len(v),st.median(v),q(v,.95),q(v,.99),max(v)))
    print("   interval p50 %.2f p95 %.2f p99 %.2f max %.1f"%(st.median(iv),q(iv,.95),q(iv,.99),max(iv)),"rect",[r[-1][k] for k in "xywh"])
