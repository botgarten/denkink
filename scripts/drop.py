"""Prints the results of `stroke-bench select`: drop.py <folder>..."""
import json,sys
for p in sys.argv[1:]:
    for l in open(p+"/select.jsonl"):
        d=json.loads(l)
        if d["scenario"]=="lasso": continue
        f=d["frame_ms"]; print(d["run"],d["scenario"].ljust(8),str(d["selected"]).rjust(6),{True:"on top",False:"in place",None:""}[d.get("raise")].ljust(9),("dragged" if d.get("dragged") else "").ljust(8),"commit %5.1f sharp %6.1f"%(d.get("commit_ms",0),d.get("time_to_sharp_ms",0)),"p50 %5.2f p95 %5.2f p99 %5.2f max %5.1f"%(f["p50"],f["p95"],f["p99"],f["max"]))
