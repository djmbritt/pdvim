# 007 — GPUI against iced and Rune

28 November 2026 · iced: `main` (`eb9d922`) · Rune: branch `rune-port`
with live scrolling ([005](005-live-scrolling.md)) · GPUI: branch
`gpui-port` ([006](006-port-to-gpui.md)), GPUI 0.2.2

## Question

Does pdvim perform better or worse on GPUI than on iced, and how does it
compare with Rune?

## Method

The three release builds, measured interleaved in one sitting: run by run,
iced, then Rune, then GPUI, so that whatever the machine was doing weighed
on all three alike.

- **Opening and reading** (`measure.py`): the four documents, 5 runs of
  each build, warm shader cache (the usual case: see
  [004](004-where-rune-start-up-goes.md)), idle over 5 s
  ([`data/gui-three-warm.jsonl`](data/gui-three-warm.jsonl)). Then the 1-page
  and 477-page documents, 5 runs, cold cache
  ([`data/gui-three-cold.jsonl`](data/gui-three-cold.jsonl)).
- **A key per frame** (`frames.py`): `j` and `k` 50 times, `Ctrl-f` 20
  times, a key every 50 ms, on the manual and its 1,908-page copy, 5 runs,
  the processor time of the whole process
  ([`data/frames-three-paced.jsonl`](data/frames-three-paced.jsonl)). GPUI
  has no frame log like Rune's, so there is no breakdown by stage.

**The conditions were not those of 001–005**, so compare the three builds
here with one another, not with earlier reports:

- The laptop was on battery, in the power-saver profile. Everything was
  about twice as slow: iced's window took 0.60 s to appear rather than
  0.30 s.
- The second monitor, which had shown workspace 1, was disconnected. The
  windows opened on the workspace in use on the laptop's panel, unfocused
  and opaque. Over 120 runs, focus never moved and no window was left
  open.

## Results

### Opening a document, warm cache

Medians of 5 runs:

| | iced | Rune | GPUI |
| --- | ---: | ---: | ---: |
| Window appears, 1 page (s) | 0.59 | **0.08** | 0.41 |
| Window appears, 477 pages (s) | 0.60 | **0.09** | 0.59 |
| Window appears, 1,908 pages (s) | 0.60 | **0.08** | 0.63 |
| Open and drawn, 1 page (s) | 0.61 | **0.17** | 0.43 |
| Open and drawn, 477 pages (s) | 0.64 | **0.20** | 0.66 |
| Open and drawn, 42 pages with pictures (s) | 0.61 | **0.19** | 0.63 |
| Open and drawn, 1,908 pages (s) | 0.65 | **0.35** | 0.86 |
| Processor to open, 1 page (s) | 0.36 | 0.43 | **0.20** |
| Processor to open, 477 pages (s) | **0.44** | 0.52 | **0.44** |
| Processor to open, 1,908 pages (s) | 0.66 | **0.53** | 0.63 |
| Memory once open, 1 page (MB) | 62 | 59 | **49** |
| Memory once open, 477 pages (MB) | 83 | 76 | **75** |
| Memory once open, 1,908 pages (MB) | 98 | 75 | **68** |
| Threads | 36 | **14** | 27 |

GPUI opens as iced does. Its window appears only once the GPU is ready
(Rune's draws its first frames on the processor), and the document is
drawn at about the same time as on iced. On the 1,908-page file it is
0.2 s later. It uses the least memory once open.

### Opening a document, cold cache

| | iced | Rune | GPUI |
| --- | ---: | ---: | ---: |
| Window appears, 477 pages (s) | 0.66 | **0.09** | 0.73 |
| Open and drawn, 477 pages (s) | **0.74** | 0.78 | 0.89 |
| Processor to open, 477 pages (s) | **0.58** | 1.35 | 0.65 |

GPUI compiles its shaders at start too (from WGSL, through the driver):
cold, its window comes up 0.14 s later than warm, against iced's 0.06 s.

### Reading

Processor time of the whole process, a key every 50 ms, medians of 5 runs,
in milliseconds:

| | iced | Rune | GPUI |
| --- | ---: | ---: | ---: |
| 477 pages: 50 × `j` | 140 | **110** | 130 |
| 477 pages: 50 × `k` | 110 | **70** | 90 |
| 477 pages: 20 × `Ctrl-f` | 190 | 150 | **140** |
| 1,908 pages: 50 × `j` | 130 | **110** | 120 |
| 1,908 pages: 50 × `k` | 110 | **70** | 100 |
| 1,908 pages: 20 × `Ctrl-f` | 190 | **150** | 160 |

Runs varied by 10–30 ms. GPUI scrolls for a little less than iced and a
little more than Rune; it pages about as Rune does. With keys sent as fast
as possible (`measure.py`), the three were within a tick or two of each
other on the three long documents: 50 × `j` took 0.09–0.13 s on every
build, 20 × `Ctrl-f` 0.13–0.22 s, `G` 0.02–0.06 s.

### At rest

| | iced | Rune | GPUI |
| --- | ---: | ---: | ---: |
| Processor over 5 s idle (s) | **0.00** | **0.00** | 0.04 |

**GPUI never quite rests**: its main thread used about 8 ms a second with
nothing happening. GPUI's own hello-world example, built from the same
locked crates, does the same (7 ms a second), so this is GPUI, not the
port. Over an hour of a document left open, that is about 30 s of
processor time.

### Memory after reading

| | iced | Rune | GPUI |
| --- | ---: | ---: | ---: |
| 1 page (MB) | 62 | 60 | **49** |
| 477 pages (MB) | 93 | **75** | 97 |
| 42 pages with pictures (MB) | 89 | 112 | **74** |
| 1,908 pages (MB) | 101 | 89 | **82** |

GPUI uses the least, except after paging the manual, where it grows the
most (75 → 97 MB). That fits pages staying in GPUI's sprite atlas once read
(see 006, "Pictures are uploaded per `RenderImage`").

### Build

| | iced | Rune | GPUI |
| --- | ---: | ---: | ---: |
| Clean release build, on battery (this sitting) | **3 min 30 s** | – | 4 min 6 s |
| Clean release build, on mains (003) | **2 min 29 s** | 5 min 4 s | – |
| Crates compiled | **357** | 305 | 548 |
| Crates in `Cargo.lock` | 544 | **470** | 762 |
| Release binary, stripped | **32.2 MB** | 44.8 MB | 33.9 MB |
| Shared libraries linked at start | 13 | **5** | 11 |
| Minimum Rust | **1.90** | 1.99 | **1.90** |
| Dependency source | crates.io | git, pinned, plus 5 patched crates | crates.io, with `libc` and `mio` held back (006) |

GPUI builds about a sixth slower than iced, against twice as slow for
Rune, and its binary is barely larger.

## What it means

- **GPUI is closest to iced** in how it starts (the window waits for the
  GPU), what it costs to build, the size of the binary and where its
  crates come from. Its memory is lower, and its reading a little cheaper.
- **Rune starts the soonest by far.** Its window is up in 0.08 s and the
  document drawn in 0.17–0.35 s, against 0.43–0.86 s for GPUI and iced, and
  it scrolls the cheapest. In exchange it builds twice as slowly, its
  binary is a third larger, and it comes from git.
- **GPUI's costs:** it uses about 8 ms of processor a second while idle,
  and its memory grows as pages are read, until pdvim frees pages' images
  from the atlas.
- **Which way to go**, on these figures: Rune, for the start and the
  scrolling, if a git dependency on a pre-release is acceptable; GPUI, for
  a crates.io dependency that is lighter than iced, if the idle cost and
  the 0.2 s later start on the largest document are.

## What to try next

1. **Free pages' images** (`App::drop_image`) as pdvim drops pages from its
   cache, and measure memory after reading again.
2. **Measure all three on mains power, with workspace 1 shown**, as
   001–005 were, to put these figures beside the earlier ones.
3. **Find GPUI's idle cost**: whether it is the frame callback loop on
   Wayland, and whether a setting stops it.
