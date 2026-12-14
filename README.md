# Experiments

Each experiment has a numbered report here: what was tried, how it was
measured, what came out, and what was decided. Raw measurements go in
`data/`, and the scripts that took them in `bench/`, so that any figure in a
report can be measured again.

These live on the orphan branch `experiments`, which shares no history with
`main` and is never merged into it. It is checked out beside the code:

```sh
git worktree add ../pdvim-experiments experiments
```

- **Reports go here only.** Code being tried stays on its own branch.
- **A report names the commit it measured**, and that commit is tagged
  `exp/NNN` or after its branch, so that it outlives the branch.
- **Links into the code** are GitHub links pinned to a commit.
- **Numbers are taken from this index**, so that branches cannot give two
  reports the same one.

| Code | Tag | Commit |
| --- | --- | --- |
| Rune port, with its first reports | `exp/rune-port` | `eee8625` (code: `c14e670`) |
| GPUI port, with its first reports | `exp/gpui-port` | `5edd595` (code: `240e738`) |
| Pages drawn in pieces (012) | `exp/012` | `d7bef79` |
| Search from the page in view (013) | `exp/013` | `2506f54` |

| # | Report | Question |
| --- | --- | --- |
| 001 | [Baseline: pdvim on iced](001-baseline-iced.md) | How does pdvim perform before the GUI toolkit is changed? |
| 002 | [Porting from iced to Rune](002-port-to-rune.md) | What does it take to replace iced with Rune, and what changed? |
| 003 | [Rune against iced](003-rune-vs-iced.md) | Does pdvim perform better or worse on Rune? |
| 004 | [Where Rune's start-up goes](004-where-rune-start-up-goes.md) | Is the slower start the GPU, the shaders, or something else, and would a better GPU help? |
| 005 | [Scrolling with a live offset](005-live-scrolling.md) | How much does scrolling cost once pdvim uses Rune's live values rather than rebuilding the view? |
| 006 | [Porting from iced to GPUI](006-port-to-gpui.md) | What does it take to replace iced with GPUI, Zed's toolkit? |
| 007 | [GPUI against iced and Rune](007-gpui-against-iced-and-rune.md) | Does pdvim perform better or worse on GPUI, and how does it compare with Rune? |
| 008 | [Rewriting MuPDF in Rust](008-rust-mupdf.md) (to do) | Can what pdvim uses of MuPDF be rewritten in Rust? |
| 009 | [PDF libraries in Rust, C and C++](009-pdf-libraries.md) | Is there a library pdvim should use instead of MuPDF, or beside it? |
| 010 | [iced, Rune and GPUI on an RTX 4090](010-on-a-4090.md) | What do the three toolkits do on a discrete NVIDIA card, and does their order hold? |
| 011 | [A big fuzz and mutation run on Nosana](011-fuzzing-and-mutants-on-nosana.md) | How well do the tests catch changes to the code, over every mutant, and what does hours of fuzzing find? |
| 012 | [Drawing pages in pieces](012-pages-in-pieces.md) | Is there a tenfold gain left, and where? Pages drawn in pieces, only where the window is. |
| 013 | [Searching from the page in view](013-search-from-the-view.md) | Can the first match show sooner? Yes, in milliseconds; the whole search takes as long. |

## Measuring again

Commands are run from the top of this branch. `../pdvim` is the code's
checkout, and holds the builds and the test documents.

The machine used so far: AMD Ryzen 7 7840U (Radeon 780M), 60 GiB, Arch Linux,
Hyprland 0.56.2, Rust nightly 1.102 (2026-11-23).

**The window** (`bench/measure.py`): opens a document in a floating
1000 × 750 window on workspace 1 without taking focus, with empty config,
data, cache and state folders, and times opening, idling, scrolling and
jumping by sampling the processor time of the process every 20 ms. Keys go
to the test window alone, found by its pid. The documents are the four used
in [`docs/comparison.md`](https://github.com/djmbritt/pdvim/blob/main/docs/comparison.md) (one page; the 477-page Ghostscript manual; its
42-page colour guide; and the manual four times over, 1,908 pages).

```sh
for doc in small manual pictures long; do
  python3 bench/measure.py LABEL path/to/pdvim ../pdvim/target/compare/docs/$doc.pdf 7
done > data/gui-LABEL.jsonl
python3 bench/summarise.py data/gui-*.jsonl
```

`WORKSPACE=N` opens the windows on workspace N rather than 1 (always
unfocused and opaque). `CACHE=DIR` keeps one cache folder across runs, so that the GPU driver's
compiled shaders are kept as they are for anyone who has run pdvim before
(see [004](004-where-rune-start-up-goes.md)).

**Launch steps** (`bench/launch.py`, Rune builds): opens a document with
`PDVIM_LAUNCH_MARKS` and `RUNE_GPU_LOG` set and records when each step of
the start was reached; `bench/marks.py` tabulates them.

```sh
python3 bench/launch.py LABEL path/to/pdvim ../pdvim/target/compare/docs/manual.pdf 7 > data/launch-LABEL.jsonl
python3 bench/marks.py data/launch-*.jsonl
```

**Frames** (`bench/frames.py`): presses keys at a steady pace, a frame
each, and reads the processor time of the whole process; for a build made
with `--features frame-profile`, also Rune's log of each frame's stages.
`bench/framestats.py` tabulates them.

```sh
cargo build --release --features frame-profile --manifest-path ../pdvim/Cargo.toml
python3 bench/frames.py LABEL ../pdvim/target/release/pdvim ../pdvim/target/compare/docs/manual.pdf 5 > data/frames-LABEL.jsonl
python3 bench/framestats.py data/frames-*.jsonl
```

**The hot paths** (`cargo bench`): criterion's timings of rendering,
recolouring, reading and searching a page, and laying out long documents.
These do not touch the GUI toolkit; they are run to see that nothing else
moved.

**The build**: a clean `cargo build --release --locked` into an empty target
directory, timed; the binary's size; the crates compiled.
