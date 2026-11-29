#!/usr/bin/env python3
"""Tabulates run.py's output: summarise.py ../../data/pdflibs.jsonl"""

import json
import statistics
import sys

ENGINES = ["mupdf", "zpdf", "hayro", "pdf_oxide", "pdfium", "poppler"]

records = [json.loads(line) for line in open(sys.argv[1])]
print("documents:", len(records))
for engine in ENGINES:
    for mode in ("render", "text", "diff"):
        errors = [(r["document"], r[engine][mode]["error"]) for r in records
                  if mode in r[engine] and "error" in r[engine][mode]]
        if errors:
            print(engine, mode, "errors:", len(errors), errors[:8])

# Times are compared over the documents every engine rendered and read in full.
common = [r for r in records if all(
    "error" not in r[e]["render"] and not r[e]["render"]["failed"]
    and "error" not in r[e].get("text", {}) and "error" not in r[e].get("diff", {})
    for e in ENGINES)]
print("documents all engines managed:", len(common))
for engine in ENGINES:
    renders = [r[engine]["render"] for r in common]
    line = {k: round(statistics.median(x[k] for x in renders), 2)
            for k in ("open", "first", "median", "peak_kb")}
    line["sum_total_ms"] = round(sum(x["total"] for x in renders))
    line["typical_vs_mupdf"] = round(statistics.median(
        r[engine]["render"]["median"] / r["mupdf"]["render"]["median"] for r in common), 2)
    if engine != "hayro":
        line["text_ms"] = round(sum(r[engine]["text"]["ms"] for r in common))
        line["hits"] = round(sum(r[engine]["text"]["hits"] for r in common))
    if engine != "mupdf":
        diffs = [r[engine]["diff"] for r in common]
        line["docs_differing"] = sum(d["worst"] > 0.05 for d in diffs)
        line["size_mismatch_pages"] = sum(d["sizes"] for d in diffs)
        line["which"] = [r["document"] for r in common if r[engine]["diff"]["worst"] > 0.05]
        if engine != "hayro":
            ours = sum(d["mupdf_chars"] for d in diffs)
            theirs = sum(d["chars"] for d in diffs)
            both = sum(d["common"] for d in diffs)
            line["recall"] = round(both / ours, 4)
            line["precision"] = round(both / theirs, 4)
    print(engine, json.dumps(line))
