import json,sys
for f in sys.argv[1:]:
    for l in open(f):
        r=json.loads(l)
        print("==", r["label"], r["doc"], r.get("size"), "open cpu", r.get("open_cpu_s"), "pss", r.get("open_pss_mb"), r.get("error",""))
        for k in ("turn","jump","zoom","turn_zoomed","scroll_zoomed"):
            v=r.get(k)
            if not v: continue
            nz=[x for x in v["all_ms"] if x>=1.0]
            print(f'  {k:14} sharp ms (keys that drew): n={len(nz)} median={sorted(nz)[len(nz)//2] if nz else 0} max={max(nz) if nz else 0}  cpu {v["cpu_s"]}s  pss {v["pss_mb"]}MB kept {v["kept"]}')
