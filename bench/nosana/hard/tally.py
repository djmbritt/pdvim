"""tally.py DIR: every mutant's outcome from all runs (first result wins),
and a table by file."""
import json, sys, os, collections, glob
S = sys.argv[1]
res = {}
def add(name, summ):
    res.setdefault(name, summ)
paths = [f"{S}/results/{k}/out/mutants.out/outcomes.json" for k in ("mut0-dead-partial", "mut1", "mut2")]
paths += sorted(glob.glob(f"{S}/r2/pdvim-rerun*/out/mutants.out/outcomes.json"))
paths += sorted(glob.glob(f"{S}/r2/pdvim-rerun*.ssh/out/mutants.out/outcomes.json"))
for p in paths:
    try:
        data = json.load(open(p))
    except ValueError:
        print("skipped, not whole:", p.split("/hard/")[1], file=sys.stderr)
        continue
    for o in data["outcomes"]:
        if o["scenario"] != "Baseline":
            add(o["scenario"]["Mutant"]["name"], o["summary"])
for o in json.load(open(f"{S}/r2/mut2-partial/out/mutants.out/outcomes.json.salvaged.json")):
    add(o["name"], o["summary"])
allm = [l.rstrip() for l in open(f"{S}/all-mutants.txt")]
missing = [m for m in allm if m not in res]
c = collections.Counter(res.values())
print(f"tested {len(res)} of {len(allm)}; untested {len(missing)}:", dict(c))
built = c["CaughtMutant"] + c["MissedMutant"] + c["Timeout"]
print(f"missed among those that built: {c['MissedMutant']}/{built} = {c['MissedMutant']/built:.1%}")
by = collections.defaultdict(collections.Counter)
for n, s in res.items():
    by[n.split(":")[0]][s] += 1
rows = sorted(by.items(), key=lambda kv: -kv[1]["MissedMutant"])
print("\n| File | Caught | Missed | Timeout | Unviable | Missed, share |\n| --- | ---: | ---: | ---: | ---: | ---: |")
for f, k in rows:
    b = k["CaughtMutant"] + k["MissedMutant"] + k["Timeout"]
    print(f"| `{f}` | {k['CaughtMutant']} | {k['MissedMutant']} | {k['Timeout']} | {k['Unviable']} | {k['MissedMutant']/b:.0%} |" if b else f"| `{f}` | 0 | 0 | 0 | {k['Unviable']} | – |")
json.dump(res, open(f"{S}/all-outcomes.json", "w"), indent=0)
open(f"{S}/missed.txt", "w").write("".join(n + "\n" for n in allm if res.get(n) == "MissedMutant"))
