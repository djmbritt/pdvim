# 008 — Rewriting in Rust what pdvim uses of MuPDF

29 November 2026 · **Status: to do** (proposed, nothing built)

## Question

Can the parts of MuPDF that pdvim calls be rewritten in Rust, with Claude
doing the writing, to the standard pdvim has now?

## Background

**zpdf** ([Xero-Team/zpdf](https://github.com/Xero-Team/zpdf) 0.23.0,
`f260e35`), a pure-Rust PDF library, was compared with mupdf-rs 0.8 the same
day and turned down:

| Median per document, 73 PDFs, 150 DPI | MuPDF | zpdf |
| --- | ---: | ---: |
| Open | 1.9 ms | 0.17 ms |
| First page render | 9.6 ms | 13.5 ms |
| Typical page render | 5.0 ms | 13.7 ms |
| Peak memory | 20.6 MB | 22.6 MB |

- Fonts that are not embedded rendered badly: Helvetica as DejaVu Sans
  ExtraLight, Times as a sans-serif, and some "fi" pairs lost.
- No EPUB, FB2, CBZ, XPS, SVG or images were found in it.
- Text matched 99.7% of MuPDF's characters, counted without regard to order.
- Search scaled with threads (Ghostscript manual: 474 ms on one, 117 ms on
  eight), which MuPDF cannot do in one process.

Those timings are from a single pass. [009](009-pdf-libraries.md) measured
zpdf again, with five other engines, by a harness kept in this repository.

**The size of MuPDF**, in raw lines of the copy that `mupdf-sys` 0.8.0
vendors: 199k in `source/pdf`, 165k in `source/fitz`, 27k for HTML, XPS,
SVG, CBZ and reflow, and over 800k of third-party libraries, much of it OCR
and barcodes that pdvim does not use.

## Scope

- Only what pdvim calls, and only for PDF. The other formats stay on MuPDF
  or are dropped.
- A separate crate under the AGPL: translated with MuPDF's source as the
  reference, it is a derivative work and keeps Artifex's copyright.
- Existing crates where they serve: `skrifa` and `harfrust` for fonts,
  `vello_cpu` or `tiny-skia` to rasterise, `zune-jpeg`, `hayro-jpeg2000` and
  `hayro-jbig2` for images, `zlib-rs` to inflate, `moxcms` for colour.

## Before the trial

[`hayro`](https://github.com/LaurenzV/hayro), a Rust PDF renderer, has been
measured ([009](009-pdf-libraries.md)): its typical page took 0.87 of
MuPDF's time and its fonts were good. Build the rendering stage on it. It has
no text extraction, search or editing, and did not draw annotations that lack
an appearance.

## Plan

1. **The judge.** A harness that compares the new code with MuPDF on pixels,
   text positions, search hits, links, outlines and saved files, over a few
   thousand varied PDFs. Where those come from needs approval first.
2. **A backend interface in pdvim**, so that either engine can be chosen per
   document.
3. **Port in stages:** parsing, text extraction, rendering, then annotations,
   forms and saving. Text comes before rendering as it is easier to check
   exactly.
4. **Switch a stage on only when it passes** a target agreed beforehand.
   MuPDF stays as the fallback until then.

## The trial, and what passes

Steps 1 and 2, with parsing and text extraction.

- [ ] Opens at least 99% of what MuPDF opens
- [ ] Matches at least 99% of characters, in the correct positions
- [ ] Never panics
- [ ] Extracts text no slower than MuPDF

If it falls well short, stop: the harness is still useful. If it passes,
there are real figures for deciding about the renderer.

## Expectations

Guesses, not measurements:

- **Days to weeks of sessions:** a parser and a renderer that handle ordinary
  documents.
- **Unknown, perhaps never:** broken files, odd fonts, and MuPDF's speed.
- **Cost:** many tokens, not estimable before the first stage.
- **Upkeep:** perhaps tens of thousands of lines to review and maintain,
  including security fixes for hostile PDFs.

## Other ways to the same ends

- **Safety:** run MuPDF in a sandboxed helper process.
- **Parallel search:** several helper processes get round MuPDF's allocation
  lock.

## Decision

Not taken. The recommendation is against this as a way to improve pdvim; it
is reasonable as an experiment with a cap on it.
