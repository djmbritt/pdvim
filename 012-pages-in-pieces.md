# 012 — Drawing pages in pieces

14 December 2026 · pdvim 0.2.27 · before: `5418747` (`main`) · after:
`d7bef79` (`main`, tagged `exp/012`) · iced 0.14

## Question

Is there a tenfold gain left in pdvim, and where? The toolkit (001–007,
010) and the PDF library (009) had been measured; this looked at how MuPDF
is driven.

## What was found

Every page was rendered whole at the zoom's scale, however little of it
the window showed. Three things made that costly in a large window:

- **Allocations of 32 MB and more.** glibc maps each afresh, and every
  page of it faults. A page at fit-width on a 2560-pixel monitor is
  2559 × 3311 pixels, 34 MB of RGBA. MuPDF rasterised it in about 5 ms;
  copying it from RGB to RGBA then took about 35 ms.
- **Text at high zoom.** Past a certain size MuPDF fills glyphs as paths
  rather than from its cache: a page at 8 pixels a point took about 170 ms.
- **No way to give up a page.** Each zoom step queued whole pages behind
  the last step's.

The 1000 × 750 window of `bench/measure.py` shows none of this: its pages
are 5 MB.

## What was changed

A page's picture is drawn in pieces of 1024 × 1024 pixels: those in the
window first, then those within a quarter of its width and one height
around it; pieces further than half a width and one and a half heights
away are dropped. Pieces asked for that a zoom or a jump has made useless
are answered as superseded, not drawn. The picture a page had before stays
under the new one for 250 ms.

The piece size was chosen by measurement. iced 0.14 hands an image under
2 MiB to the graphics card on the thread that draws the window, and a
larger one on a thread of its own. Pieces of 1024 × 500 stalled frames by
20–35 ms each time several arrived; pieces of 1024 × 1024 did not.

## Method

- **Window** ([`bench/drive.py`](bench/drive.py)): a floating 2400 × 1301
  window on workspace 1 (2560 pixels wide at this display's scale of
  1.0667), unfocused, empty folders, a shared warm cache (`CACHE`). Keys
  are sent paced: 12 × `Ctrl-f`; `G`, `g g` four times; `z i` eight times
  (to 2.1 times fit-width); then 12 × `Ctrl-f` and 30 × `j` zoomed in.
- **Sharp**: both builds carried a temporary trace (not committed) that
  wrote, with `PDVIM_TRACE` naming a file, the time from a key press to
  the first `update` after which every page, or piece, in the window was
  rendered as wanted. It ends when the bitmap is handed to iced, so it
  leaves out the upload to the graphics card and the frame, for both
  builds. Keys that draw nothing (the `z` of `z i`) are left out.
- **Runs**: the two builds interleaved; the manual twice each, the
  42-page pictures document once each, and the manual once each at
  1000 × 750. `base-first` is an earlier run of the old build alone.
  Raw: [`data/pieces.jsonl`](data/pieces.jsonl);
  `python3 bench/drive-show.py data/pieces.jsonl` tabulates it.
- The machine had other work running in bursts (load average about 10),
  which shows in the spread of the old build's figures.
- Pictures: [`bench/shot.py`](bench/shot.py) screenshots the test window
  of each build in the same state.

## Results

2400 × 1301 window. Medians of each run; the range is over the runs.

| | Before | After |
| --- | ---: | ---: |
| Zoom step until sharp (ms) | 244–473 | 22–30 |
| Zoom step, the slowest of a run (ms) | 446–2,934 | 33–67 |
| Jump (`G`, `g g`) until sharp (ms) | 79–228 | 17–23 |
| 8 zoom steps (processor s) | 3.3–9.1 | 1.0–1.3 |
| Memory zoomed in (PSS, MB) | 759–863 | 200–224 |
| Page bitmaps held zoomed in (MB) | 624 | 126 |

1000 × 750 window, the manual, one run each:

| | Before | After |
| --- | ---: | ---: |
| Zoom step until sharp (ms) | 34 | 32 |
| Jump until sharp (ms) | 22 | 15 |
| Memory zoomed in (PSS, MB) | 258 | 108 |

Paging with `Ctrl-f` was already drawn ahead in both builds (0–10 ms).

**What is drawn.** Screenshots of the two builds in the same state differ
by a pixel's shift here and there: the old build stretched each page's
bitmap by up to a pixel to its place, the new one draws pieces pixel for
pixel. Magnified, the text is the same, and no seam showed. In a
prototype, pieces differed from the page drawn whole on a few pages with
images, by at most 15 of 255 on some pixels; pages of text were identical.

**Checks.** `cargo test --lib`: 405 pass, 3 of them new. Clippy finds
nothing in the lines changed.

## Also measured, not changed

- **Start-up** ([`data/startup-backends.jsonl`](data/startup-backends.jsonl),
  4 runs each, the manual, warm cache, `bench/measure.py`): window at
  0.43–0.59 s as shipped; 0.17–0.22 s with `VK_DRIVER_FILES` naming the
  AMD driver alone; 0.16–0.24 s with `WGPU_BACKEND=gl`; 0.08–0.14 s with
  `ICED_BACKEND=tiny-skia`.
- **Search**, 477 pages: 400 ms, of which 310 ms is MuPDF reading the
  text and 100 ms matching. Shared among helper processes: 155 ms with 8,
  no better with 16.
- **Margins**, 477 pages: 610 ms; 295 ms among 8 processes.
- Rendering straight to RGBA to save the copy is not the same picture
  (2 pages in 60 differed), and is no faster once the bitmap passes 32 MB.

## Start-up, changed afterwards

This machine has NVIDIA's Vulkan driver installed and no NVIDIA card: the
0.25 s it costs is spent learning that. `c824e81` has pdvim start itself over
with `VK_LOADER_DRIVERS_DISABLE=*nvidia*` when the kernel's `nvidia` module
is not loaded, the driver is installed and no choice of drivers is set.
13 runs each of the build before (`old`) and after (`new`), interleaved,
the manual, warm cache, `bench/measure.py`
([`data/startup-absent-driver.jsonl`](data/startup-absent-driver.jsonl)):

| | Before | After |
| --- | ---: | ---: |
| Window appears, median (s) | 0.40 | 0.21 |
| Window appears, soonest (s) | 0.35 | 0.16 |
| Open and drawn, median (s) | 0.44 | 0.23 |
| Processor, median (s) | 0.41 | 0.29 |

The machine was busy in bursts: both builds have runs twice their median.
Disabling the software driver (lavapipe) as well gained nothing that
could be told from the noise, so it is left alone.

## Not done

- The wheel, rotation, trimmed margins and the page-at-a-time modes were
  not driven in the window.
- The cap of 8,000 pixels on a page's longest side, which blurs pages at
  the highest zooms, could go now that no texture is larger than a piece.
