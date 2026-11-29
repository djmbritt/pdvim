import json, statistics as st, sys
rows = [json.loads(l) for l in open(sys.argv[1])]
labels = list(dict.fromkeys(r["label"] for r in rows))
def med(f):
    return [st.median(v) if (v := [x for x in (f(r) for r in rows if r["label"] == l) if x is not None]) else None for l in labels]
lines = [
 ("GPU memory, the build's share (MiB)", lambda r: r["idle"]["mem_mib"] - r["base"]["mem_mib"], 0),
 ("GPU memory after reading (MiB)", lambda r: r["page"]["mem_mib"] - r["base"]["mem_mib"], 0),
 ("Card power, compositor alone (W)", lambda r: r["base"]["power_w"], 1),
 ("Card power, open and idle (W)", lambda r: r["idle"]["power_w"], 1),
 ("Card power, j 60/s (W)", lambda r: r["scroll"]["power_w"], 1),
 ("Card power, Ctrl-f 10/s (W)", lambda r: r["page"]["power_w"], 1),
 ("GPU busy, idle (%)", lambda r: r["idle"]["util_pct"], 1),
 ("GPU busy, j 60/s (%)", lambda r: r["scroll"]["util_pct"], 1),
 ("GPU busy, Ctrl-f 10/s (%)", lambda r: r["page"]["util_pct"], 1),
 ("SM clock, j 60/s (MHz)", lambda r: r["scroll"]["sm_mhz"], 0),
 ("Processor, 8 s idle (s)", lambda r: r["idle"]["cpu_s"], 2),
 ("Processor, j 60/s for 10 s (s)", lambda r: r["scroll"]["cpu_s"], 2),
 ("Processor, Ctrl-f 10/s for 8 s (s)", lambda r: r["page"]["cpu_s"], 2),
 ("Presses sent, j", lambda r: r["scroll"]["presses"], 0),
]
print("| | " + " | ".join(labels) + " |"); print("| --- |" + " ---: |" * len(labels))
for name, f, p in lines:
    print(f"| {name} | " + " | ".join("–" if v is None else f"{v:.{p}f}" for v in med(f)) + " |")
print("runs", {l: sum(r["label"] == l for r in rows) for l in labels})
for l in labels:
    r = next(r for r in rows if r["label"] == l); print(l, r["procs"], r["end_title"])
