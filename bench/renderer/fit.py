import json,sys,statistics as st
rows=[json.loads(l) for l in open(sys.argv[1]+"/slow.jsonl")]
def fit(X,y):
    n=len(X[0]); A=[[sum(x[i]*x[j] for x in X) for j in range(n)] for i in range(n)]; b=[sum(x[i]*v for x,v in zip(X,y)) for i in range(n)]
    for i in range(n):
        p=A[i][i]
        for j in range(i,n): A[i][j]/=p
        b[i]/=p
        for k in range(n):
            if k!=i:
                f=A[k][i]
                for j in range(i,n): A[k][j]-=f*A[i][j]
                b[k]-=f*b[i]
    return b
N=lambda r,k:r["notes"].get(k,0)
rows=[r for r in rows if 0<N(r,"gpu_ran_ms")<14]
for name,sel in(("no tiles, busy",lambda r:N(r,"estimate_ms")==0 and N(r,"slowdown")<1.2),("tiles",lambda r:N(r,"estimate_ms")>1.5)):
    v=[r for r in rows if sel(r)]
    c=fit([[1,N(r,"quad_mpx"),N(r,"estimate_ms"),N(r,"passes")][:2 if name[0]=="n" else 4] for r in v],[N(r,"gpu_ran_ms") for r in v])
    print(name,len(v),"gpu ms = "+" + ".join("%.3f %s"%x for x in zip(c,("","*mpx","*est","*passes"))))
b={}
for r in rows:
    if N(r,"estimate_ms")>1.5: b.setdefault((r["scenario"],min(int(__import__("math").log2(r["zoom"])//1),5)),[]).append((N(r,"gpu_ran_ms")-0.2*N(r,"quad_mpx")*0)/(N(r,"estimate_ms")+.4))
for k in sorted(b): print(k,len(b[k]),"ran/est %.2f"%st.median(b[k]))
print("stops",*["%.3g%s %.0f"%(r["zoom"],"i" if r["inwards"] else "o",r["time_to_sharp_ms"]) for r in map(json.loads,open(sys.argv[1]+"/tiles.jsonl")) if r.get("part")=="stop"])
v=sorted((r["ms"],r["scenario"],r["zoom"]) for r in rows)[-6:]; print(v)
