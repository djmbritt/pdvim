# 009 — PDF libraries in Rust, C and C++

29 November 2026

## Question

Is there a library pdvim should use instead of MuPDF, or beside it?

## Decision

**Stay on MuPDF.** It is the only library here that does everything pdvim
does, in every format pdvim opens. Two others are worth watching:

- **hayro** (Rust) renders about as fast as PDFium and a little faster than
  MuPDF, with good fonts. It does not extract, search or edit, and it did not
  draw annotations that lack an appearance.
- **PDFium** (C++) matched MuPDF most closely of all and was the quickest to
  read text. It is PDF only, not thread-safe, and would have to be shipped
  with pdvim.

## What pdvim needs

Rendering; text with the place of each character; search; links, outline and
page labels; reading and writing annotations; filling forms; passwords;
incremental saving; repairing damaged files; and the formats EPUB, FB2, CBZ,
XPS, SVG and images.

## Measured

Six engines in one harness ([`bench/pdflibs/`](bench/pdflibs/)), release
build, 150 DPI, the first 40 evenly spaced pages of each document, each in
its own process, times the median of three runs. Raw results:
[`data/pdflibs.jsonl`](data/pdflibs.jsonl).

| Engine | Version | Language |
| --- | --- | --- |
| MuPDF | 1.27.2, through mupdf-rs 0.8.0 | C |
| zpdf | 0.23.0 | Rust |
| hayro | 0.9.0 | Rust |
| pdf_oxide | 0.3.78, `rendering` | Rust |
| PDFium | the copy in LibreOffice 26.8.1 | C++ |
| Poppler | 26.10.0, through poppler-glib and cairo | C++ |

AMD Ryzen 7 7840U, Arch Linux. 85 documents: PDFs under `/usr/share` and
pdvim's fuzz seeds. Left out: three seeds with absurdly large pages, the
encrypted seed, and files that are gzip despite their name (MuPDF opens
those). The figures below are over the 83 documents every engine handled.

### Speed and memory

Medians per document, except the last two columns, which are sums.

| Engine | Open, ms | First page, ms | Typical page, ms | Typical page against MuPDF | Peak memory, MB | All pages drawn, ms | All text read and searched, ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| MuPDF | 0.70 | 9.6 | 4.9 | 1.00× | 36 | 3541 | 1236 |
| PDFium | 0.54 | 6.9 | 5.3 | 0.88× | 38 | 3076 | 930 |
| hayro | 0.12 | 7.1 | 5.5 | 0.87× | 39 | 3016 | none |
| Poppler | 0.94 | 9.8 | 6.8 | 1.19× | 41 | 4477 | 1851 |
| zpdf | 0.14 | 14.2 | 14.7 | 1.99× | 38 | 9219 | 1115 |
| pdf_oxide | 0.34 | 28.7 | 22.2 | 3.60× | 43 | 12861 | 2191 |

The "against MuPDF" column is the median of each document's own ratio, so it
need not equal the ratio of the medians beside it.

### Fidelity, with MuPDF as the reference

A document "differs" when some sampled page has more than 5% of its inked
8 × 8 cells clearly darker or lighter than MuPDF's. That MuPDF is the
reference does not make it right: see below.

| Engine | Documents differing | MuPDF's characters found | Extra characters | Hits for "the" (MuPDF: 27,724) |
| --- | ---: | ---: | ---: | ---: |
| PDFium | 3 | 99.93% | 0.07% | 27,724 |
| hayro | 4 | not measured | not measured | not measured |
| Poppler | 6 | 99.63% | 0.18% | 27,724 |
| zpdf | 8 | 99.58% | 0.18% | 27,768 |
| pdf_oxide | 18 | 99.60% | 0.22% | 27,394 |

Characters are compared as counts, ignoring order and position. **Positions
were not compared**, and selection depends on them.

What was seen in the pages looked at:

- **pdf_oxide** drew text in fonts that are not embedded as Greek and symbol
  characters, unreadably, and dropped many Arabic and Hindi glyphs.
- **zpdf** drew Helvetica as DejaVu Sans ExtraLight and Times as a
  sans-serif, and lost some "fi" pairs. Its index of installed fonts lets
  ExtraLight take the regular slot (`zpdf-font/src/system.rs`).
- **hayro** drew neither a highlight nor a form's text when the annotation
  had no appearance stream. pdvim's own markings, written by MuPDF, have one.
- **PDFium** left form fields blank: the harness does not set up its form
  environment, so this is the harness's fault, not PDFium's.
- **MuPDF is the odd one out** on the graph in `dotguide.pdf`: it draws the
  thin edges much lighter than the five others.

### Threads

Searching the 477-page Ghostscript manual with zpdf: 422 ms on one thread,
222 on two, 125 on four, 77 on eight. MuPDF took 358 ms and cannot usefully
be run on several threads in one process here. PDFium took 317 ms and is not
thread-safe. Threading was not tried with hayro, pdf_oxide or Poppler.

## Libraries that render

Repository figures are from GitHub and crates.io on the day of writing.
"Measured" rows rest on the results above; everything else is from the
project's own description or general knowledge and **was not verified**.

| Library | Language | Licence | Notes |
| --- | --- | --- | --- |
| [MuPDF](https://mupdf.com/) | C | AGPL-3.0, or commercial | Measured. PDF, XPS, EPUB, FB2, CBZ, SVG, images. Reads, edits and saves. |
| [PDFium](https://pdfium.googlesource.com/pdfium/) | C++ (C API) | BSD-style and Apache-2.0 | Measured. Chrome's engine. PDF only. Text, search, links, annotations, forms, incremental saving. Arch has no package of its own; [prebuilt binaries](https://github.com/bblanchon/pdfium-binaries) exist. |
| [Poppler](https://poppler.freedesktop.org/) | C++ (GLib and Qt APIs) | GPL-2.0 and GPL-3.0, mixed | Measured. PDF only. Text, search, links, annotations, forms, saving. Whether every part may be combined with AGPL code needs checking. |
| [Xpdf](https://www.xpdfreader.com/) | C++ | GPL-2.0 or GPL-3.0, or commercial | Poppler's ancestor. Made as a viewer and tools more than a library. |
| [Ghostscript](https://www.ghostscript.com/) | C | AGPL-3.0, or commercial | A PostScript and PDF interpreter for conversion and printing; no document model for a reader. |
| [hayro](https://github.com/LaurenzV/hayro) | Rust | Apache-2.0 or MIT | Measured. 891 stars, since April 2025. Rendering and SVG; parsing is read-only and editing is declared out of scope. Its README names robustness, performance and API surface as unfinished. |
| [zpdf](https://github.com/Xero-Team/zpdf) | Rust | MIT | Measured. 19 stars, since May 2026, mostly one author. Claims rendering, text, search, annotations, forms, signing and saving. |
| [pdf_oxide](https://github.com/yfedoseev/pdf_oxide) | Rust | Apache-2.0 or MIT | Measured. 1,220 stars, since November 2025. Claims extraction, rendering, editing, forms and bindings for many languages. |
| [pdf_render](https://github.com/pdf-rs/pdf_render) | Rust | MIT | Calls itself experimental; needs a separate set of standard fonts. |

## Rust bindings to C and C++

| Crate | Wraps | Licence | Notes |
| --- | --- | --- | --- |
| [`mupdf`](https://github.com/messense/mupdf-rs) | MuPDF | AGPL-3.0 | What pdvim uses. |
| [`pdfium-render`](https://github.com/ajrcarey/pdfium-render) | PDFium | MIT or Apache-2.0 | Active. Can serialise calls behind a mutex. Its latest API would not load LibreOffice's build, which lacks a function it expects. |
| [`pdfium`](https://github.com/newinnovations/pdfium-rs) | PDFium | GPL-3.0 | A newer, smaller wrapper. |
| [`poppler-rs`](https://gitlab.gnome.org/World/Rust/poppler-rs) | poppler-glib | MIT (Poppler stays GPL) | Built and used by the harness. |

## Libraries that do not render

None can replace MuPDF; some could do one job beside a renderer.

**C and C++**

| Library | Licence | For |
| --- | --- | --- |
| [QPDF](https://github.com/qpdf/qpdf) (C++) | Apache-2.0 | Restructuring, encrypting, linearising and repairing files |
| [PoDoFo](https://github.com/podofo/podofo) (C++) | LGPL-2.0+ or MPL-2.0 | Creating and modifying |
| [PDF-Writer](https://github.com/galkahana/PDF-Writer) (C++) | Apache-2.0 | Creating, modifying, parsing |
| [PDFio](https://github.com/michaelrsweet/pdfio) (C) | Apache-2.0 | Reading and writing objects and pages |
| [libHaru](https://github.com/libharu/libharu) (C) | Zlib | Creating |
| cairo, Skia | LGPL or MPL; BSD | 2D graphics with a PDF output |

**Rust**

| Crate | Licence | For |
| --- | --- | --- |
| [`lopdf`](https://github.com/J-F-Liu/lopdf) | MIT | Reading and modifying a file's objects |
| [`pdf`](https://github.com/pdf-rs/pdf) | MIT | Reading; writing is experimental |
| [`hayro-syntax`](https://github.com/LaurenzV/hayro), `hayro-write` | Apache-2.0 or MIT | Read-only parsing; rewriting pages |
| [`pdf-extract`](https://github.com/jrmuizel/pdf-extract) | MIT | Extracting text |
| [`pdf-writer`](https://github.com/typst/pdf-writer), [`krilla`](https://github.com/LaurenzV/krilla) | Apache-2.0 or MIT | Creating |
| [`printpdf`](https://github.com/fschutt/printpdf) | MIT | Creating; also claims reading and rendering |
| [`oxidize-pdf`](https://github.com/bzsanti/oxidizePdf) | MIT | Creating, and text for AI pipelines |
| `typst-pdf`, `svg2pdf` | Apache-2.0 | PDF export from Typst and SVG (`svg2pdf`'s repository is archived) |

## Newer Rust crates, not looked into

crates.io has many more, several only months old. Their descriptions suggest
these are the ones a reader might check: `rpdfium` (modelled on PDFium; last
updated March 2026), `pdfrum`, `pdf-render` (pdfluent), `kasane-pdf`,
`pdfboss`, `xberg-native-pdf`, `pdf2`, `otf-pdf`. Smaller ones are not listed,
so this survey is wide but not complete.

## Commercial C and C++ libraries

PDFlib, Apryse (formerly PDFTron), Foxit and Adobe's PDF Library. Closed
source, so they cannot be part of an AGPL program distributed as pdvim is.
Not looked into further.

## Choices for pdvim

| Choice | Gains | Costs |
| --- | --- | --- |
| Stay on MuPDF | Nothing to do | C code reading hostile files; one thread for text |
| PDFium for PDF, MuPDF for the rest | Somewhat quicker; permissive licence for the PDF part | Two engines; a large binary to ship on every platform; still C++ and one thread |
| hayro to draw, MuPDF for the rest | Rust rendering; slightly quicker | Two parsers that can disagree; missing appearances |
| Replace MuPDF with Poppler | Little | Slower; loses the other formats |
| Replace MuPDF with a Rust library | Memory safety, simpler builds | None is ready: features, fonts or speed are lacking |

This changes one thing in [008](008-rust-mupdf.md): a Rust rendering stage
need not be written from nothing, as hayro could serve.

## Limits

- The documents are mostly software manuals and small test files: few or no
  scans, magazines or design-heavy pages.
- Damaged files were barely tried, and they are where a mature library
  earns its keep.
- Saving, annotation writing and form filling were not tried in any engine
  but MuPDF.
- Font results depend on the fonts installed on this machine.

## Measuring again

From the top of this branch, with a pdvim checkout beside it (or named by
`PDVIM`) for its fuzz seeds:

```sh
cargo build --release --manifest-path bench/pdflibs/Cargo.toml
python3 bench/pdflibs/run.py bench/pdflibs/target/release/pdflibs > data/pdflibs.jsonl
python3 bench/pdflibs/summarise.py data/pdflibs.jsonl
```

It needs the poppler-glib and cairo headers, and PDFium in a shared library:
`PDFIUM_LIB` names one other than LibreOffice's. The harness uses `unsafe` to
call PDFium; it is not part of pdvim. Threads:
`pdflibs parallel FILE N`.
