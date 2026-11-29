#!/usr/bin/env python3
"""Runs the PDF library harness over a set of documents.

    run.py path/to/pdflibs > ../../data/pdflibs.jsonl

The fuzz seeds come from a pdvim checkout: PDVIM, or ../pdvim beside this
branch's folder.

The documents are the PDFs installed under /usr/share and pdvim's fuzz seeds,
leaving out the three seeds with absurdly large pages, the one with a
password, and files that are gzip despite their name. Each engine runs in its
own process; times are the median of REPEATS runs.
"""

import glob
import json
import os
import statistics
import subprocess
import sys

ENGINES = ["mupdf", "zpdf", "hayro", "pdf_oxide", "pdfium", "poppler"]
REPEATS = 3
SKIP = ("huge-page", "vast-page", "tall-page", "encrypted")


def documents():
    beside = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "pdvim")
    root = os.path.abspath(os.environ.get("PDVIM", beside))
    found = glob.glob("/usr/share/**/*.pdf", recursive=True)
    found += glob.glob(os.path.join(root, "fuzz", "seeds", "pdf", "*.pdf"))
    for path in sorted(set(found)):
        if os.path.getsize(path) <= 20_000 and path.startswith("/usr/"):
            continue
        with open(path, "rb") as file:
            gzip = file.read(2) == b"\x1f\x8b"
        if not gzip and not any(name in path for name in SKIP):
            yield os.path.abspath(path)


def run(binary, *arguments):
    try:
        done = subprocess.run(
            [binary, *arguments], capture_output=True, text=True, timeout=120
        )
    except subprocess.TimeoutExpired:
        return {"error": "timeout"}
    if done.returncode:
        lines = done.stderr.strip().splitlines() or [""]
        return {"error": f"exit {done.returncode}: {lines[-1][:200]}"}
    return json.loads(done.stdout.strip().splitlines()[-1])


def median(results):
    for result in results:
        if "error" in result:
            return result
    return {k: statistics.median(r[k] for r in results) for k in results[0]}


def main():
    binary = os.path.abspath(sys.argv[1])
    for path in documents():
        record = {"document": os.path.basename(path), "path": path.split("/pdvim/")[-1]}
        for engine in ENGINES:
            result = {"render": median([run(binary, "render", engine, path) for _ in range(REPEATS)])}
            if engine != "hayro":
                result["text"] = median([run(binary, "text", engine, path) for _ in range(REPEATS)])
            if engine != "mupdf":
                result["diff"] = run(binary, "diff", engine, path)
            record[engine] = result
        print(json.dumps(record), flush=True)


if __name__ == "__main__":
    main()
