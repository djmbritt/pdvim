# 013 — Searching from the page in view

14 December 2026 · pdvim 0.2.27 · before: `c824e81` (`main`) · after:
`2506f54` (`main`, tagged `exp/013`)

## Question

A search took about 0.4 s on the 477-page manual before it showed
anything (012). Can the first match show sooner without giving up MuPDF's
own matching?

## What was changed

The search read every page, first to last, and answered once. It now asks
for the page in view alone, then for twice as many pages each time up to
64, in the direction searched and round from the other end. The first
answer with a match is gone to at once; the rest are added as they come.
A new search takes the place of one still running. MuPDF matches each
page as before.

## Method

A test, not committed, on `target/compare/docs/manual.pdf` (477 pages),
release build, carrying out the app's tasks as the runtime does, without a
window. For each of four needles, from page 0 and from page 238, forward
and backward, three rounds:

- **one pass**: every page asked of the backend at once, as before;
- **first**: from the search being started to a match being gone to;
- **total**: to the last page searched.

Each run checks that the matches are those of the one pass. The machine
was busy (load average 5–7, mains power), so one pass took 0.5–1.0 s where
012 measured 0.4 s on a quieter machine; the two ways were measured in
turn within each run.

## Results

Milliseconds, median over 12 runs each
([`data/search-from-view.jsonl`](data/search-from-view.jsonl)):

| Needle | Matches | One pass | First match | Total |
| --- | ---: | ---: | ---: | ---: |
| the | 13,179 | 704 | 2.1 (most 3.3) | 661 |
| interpreter | 293 | 675 | 5.8 (most 71) | 646 |
| Zhang | 0 | 561 | none | 517 |
| no such text | 0 | 655 | none | 621 |

## Conclusion

The first match shows in milliseconds where it is near the page in view,
and after as many pages as lie between otherwise: 71 ms was the longest
seen. Searching the whole document takes as long as before, and so does
learning that the text is nowhere. That time is MuPDF reading each page's
text (012); it would take keeping the text, or helper processes, to
shorten.

## Not measured

- The time in the window: each answer there is also a frame drawn, 13 to
  18 of them for this document. One search was made in a window and
  looked right (match 158 of 293 after `200G`, `/interpreter`, `n`, `n`).
- A longer document.
