# 011 — A big fuzz and mutation run on Nosana

30 November – 1 December 2026 · `main` (`eb9d922`) · cargo-mutants 27.1.0,
cargo-fuzz 0.13.2, Rust stable for the mutants and nightly for the fuzzing

## Question

How well do pdvim's tests catch changes to its code, measured over every
mutant rather than the half that the last run reached
([`docs/mutation-report.md`](https://github.com/djmbritt/pdvim/blob/main/docs/mutation-report.md),
23–24 November)? And what do hours of fuzzing on many cores find?

## Answer

- **Every one of the 4,169 mutants was tested.** The tests caught 2,285
  (188 of them by hanging a test until it timed out), missed 988, and 896
  did not compile. **30% of the mutants that build go unnoticed.**
- **The misses are in the app layer.** In `src/app.rs` and `src/app/*`
  the tests miss 51% of what builds; everywhere else, 19%.
- **Fuzzing found no crash in pdvim.** Seven targets ran for 3 hours each
  (after an earlier 73 minutes each), 384 million inputs in the 3-hour run. It found one
  real problem, in MuPDF: **a small PDF whose Type 3 font has a huge glyph
  box makes MuPDF draw that glyph into an image of gigabytes.** A normal
  build of pdvim then uses 3.7–5.5 GB for a 10–60 KB file.

## Method

**Where.** Nosana jobs with no GPU wanted, placed by CPU instead:
requirements `logical_cores ≥ 24` (32 for the fuzzing) and `ram_gb ≥ 48`,
on whichever premium market was cheapest. Each job is a plain Arch Linux
container that installs its tools, clones `main`, runs, and hands its
results back ([`bench/nosana/hard/`](bench/nosana/hard/)). The machines
were Intel Core i9-13900KS, Xeon E5-2680/2690/2697/2699, and AMD Ryzen 9
5900X, 5950X, 7945HX and 9950X, with 24–36 threads and 60–126 GB.

**Mutants.** `cargo mutants -j 8` with the repository's
`.cargo/mutants.toml` (library tests only, the test helpers left out), the
4,169 mutants split into slices across machines. A slice was a range of
cargo-mutants' own list, which every job listed again and checked against
a SHA-256 of the list made here, so that all machines tested the same
mutants. What a lost job had not tested was given to a new job by the
indices of the mutants left ([`bench/nosana/hard/pick.py`](bench/nosana/hard/pick.py)).
[`tally.py`](bench/nosana/hard/tally.py) puts all the runs together, one
result per mutant.

**Fuzzing.** `fuzz/run.sh` for all seven targets at once, 4 processes each
in libFuzzer's fork mode, on a 32-thread i9-13900KS, for 3 hours, with
`-ignore_crashes`, `-ignore_ooms` and `-ignore_timeouts` so that one finding
does not stop a target, and `ASAN_OPTIONS=allocator_may_return_null=1`, so
that an allocation too large to make fails as it would in a normal build
rather than stopping AddressSanitizer. Every input saved was then replayed
here against the same target built without sanitizers (`cargo fuzz build
-s none`), to see what pdvim really does with it.

## Results: mutants

| | Mutants |
| --- | ---: |
| Caught by a failing test | 2,097 |
| Caught by a test that hung (timeout) | 188 |
| **Missed** | **988** |
| Did not compile | 896 |
| **All** | **4,169** |

By file, the files with the most misses
([`data/hard-nosana/tally.md`](data/hard-nosana/tally.md) has all 49):

| File | Caught | Missed | Timeout | Unviable | Missed, of those that built |
| --- | ---: | ---: | ---: | ---: | ---: |
| `src/app.rs` | 227 | 294 | 4 | 287 | 56% |
| `src/backend.rs` | 260 | 148 | 7 | 53 | 36% |
| `src/app/forms.rs` | 42 | 101 | 1 | 30 | 70% |
| `src/reader.rs` | 266 | 67 | 2 | 18 | 20% |
| `src/visual.rs` | 290 | 62 | 14 | 36 | 17% |
| `src/app/markings.rs` | 7 | 32 | 62 | 66 | 32% |
| `src/app/links.rs` | 26 | 32 | 0 | 39 | 55% |
| `src/app/reflow.rs` | 18 | 21 | 2 | 26 | 51% |
| `src/contents.rs` | 130 | 19 | 2 | 13 | 13% |
| `src/app/info.rs` | 29 | 17 | 0 | 4 | 37% |
| `src/manual.rs` | 51 | 17 | 13 | 1 | 21% |
| `src/complete.rs` | 31 | 16 | 0 | 3 | 34% |
| `src/app/overview.rs` | 0 | 16 | 29 | 29 | 36% |
| `src/fonts.rs` | 5 | 15 | 0 | 6 | 75% |
| `src/config.rs` | 9 | 12 | 0 | 7 | 57% |
| `src/app/flash.rs` | 1 | 12 | 0 | 13 | 92% |
| `src/app/unlock.rs` | 4 | 11 | 0 | 8 | 73% |
| `src/command.rs` | 172 | 9 | 0 | 18 | 5% |

Every missed mutant, with its file, line and change, is in
[`data/hard-nosana/missed.txt`](data/hard-nosana/missed.txt), and every
result in [`data/hard-nosana/all-outcomes.json`](data/hard-nosana/all-outcomes.json).

Against the run of 23–24 November, which stopped after 2,034 mutants on an
older commit (`f139664`): it missed 42% of what built, this run 30%. The
two cover different code, so the figures do not say the tests improved by
that much; the files both reached compare more closely (`src/command.rs`
5% then and now; `src/contents.rs` 41% then, 13% now).

## Results: fuzzing

The second run, 3 hours a target
([`data/hard-nosana/fuzz-status.txt`](data/hard-nosana/fuzz-status.txt)):

| Target | Inputs run | Coverage | Corpus | Crashes | Out of memory | Over 10 s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `keys` | 224 M | 471 | 657 | 0 | 0 | 0 |
| `command` | 99.6 M | 2,476 | 1,980 | 0 | 0 | 0 |
| `reader` | 51.2 M | 695 | 847 | 0 | 0 | 0 |
| `config` | 6.8 M | 5,147 | 4,548 | 0 | 0 | 0 |
| `pdf` | 1.13 M | 1,896 | 825 | 0 | 10 | 2 |
| `modes` | 628 k | 4,897 | 2,297 | 0 | 0 | 0 |
| `formats` | 445 k | 1,450 | 744 | 0 | 0 | 0 |

The first run's 73 minutes a target found nothing else, but for one input
that stopped `pdf` in its first minute (below). `pdf` and `formats` run a few
dozen inputs a second because each one goes through MuPDF; the targets
that do not open documents run thousands.

### Glyphs of gigabytes

The 13 inputs saved ([`data/hard-nosana/inputs/`](data/hard-nosana/inputs/)),
replayed without sanitizers:

| Input | Normal build |
| --- | --- |
| `oom-b3f17bad…` | **5.5 GB** in about 1 s |
| `oom-d093ea2b…` | **5.2 GB** in about 1 s |
| `oom-2b82597e…` | **4.2 GB** in about 1 s |
| `timeout-3aa68a40…` | **3.7 GB** in about 1 s |
| `crash-3b637d37…` (asks for 3 TB) | fine: the allocation fails, MuPDF goes on |
| the other 8 | fine: under 1 s and 80 MB, one in 4.7 s |

All five large requests come from one place. Drawing a Type 3 font's
glyph, MuPDF makes an image the size of the glyph's box with no limit
(`fz_render_t3_glyph_pixmap`, `source/fitz/font.c:1759` in the MuPDF that
`mupdf-sys` 0.8.0 builds), reached from `pdf_flush_text` while running the
page's contents. A PDF can declare a box that needs 1.9 GB, 22 GB or 3 TB.
Linux grants the smaller requests and MuPDF fills them, so the memory is
really used; the largest fail and MuPDF recovers. In pdvim it is reached
when a page is drawn, and when `page_content` (`src/backend.rs:1205`)
draws one to find its margins.

## What did not go to plan

Most of the work of this report was getting the results back.

- **Results held only in the job's container were lost.** The first run
  was collected over SSH by a loop on the laptop, which stopped when the
  laptop slept; the jobs ran on to their time limits, and Nosana deleted
  each container as its job ended. About 70% of that run was lost. The
  rerun had each job print its results into its own log, which Nosana
  keeps.
- **A log printed just before exiting was cut short.** One job's results
  were truncated at 88 KB of 119 KB (261 of its 559 mutants were read from
  what arrived). After that, every job waited 15 minutes after printing,
  which let its log arrive whole and gave a window to fetch the file over
  SSH as well.
- **Hosts failed silently.** Of 18 jobs, three ended after about an hour
  with no log and no error, and two were assigned to nodes that never
  started them. One node (`8aK7NmE4…`) did both. Asking for 32 threads kept
  the last job off it.
- **cargo-mutants' filters skip "delete field" mutants.** With
  `examine_re` or `exclude_re`, all 50 of them were tested anyway, so each
  job tested them again (the duplicates were dropped).
- **cargo-mutants stopped once** after 488 of 559, when it could not end a
  hung test (`failed to terminate child: EACCES`); the 71 left were rerun.
- **A sanitizer limit stopped the first `pdf` run** at its first finding;
  the rerun let such allocations fail as in a normal build.

Nosana's spending history for 30 November – 1 December shows US$3.58 on
the five non-GPU markets these jobs ran on, both attempts included. (The
account's US$10.15 for those two days also holds US$6.57 on the RTX 4090
market, most of it from report 010; if a job of this run landed there, the
history does not say.)

## What to do next

1. **Bound MuPDF's memory.** The glyph images are MuPDF's to limit, so
   report `fz_render_t3_glyph_pixmap` upstream with these inputs. In pdvim,
   a capped allocator for MuPDF's context, or rendering in a separate
   process with a memory limit, would contain it meanwhile.
2. **Test the app layer's behaviour.** Half of the misses are in
   `src/app.rs` and `src/app/*`, where tests run code without checking its
   effect: `forms.rs` (101 missed), `links.rs`, `reflow.rs`, `flash.rs`.
3. **Add the saved inputs to the seeds** of `fuzz/seeds/pdf` once the
   glyph limit is in, so that later runs start from them.

## Measuring again

The jobs are [`bench/nosana/hard/job2.sh`](bench/nosana/hard/job2.sh),
given `ROLE=fuzz`, or `ROLE=mutants` with `CHUNK=k/n`, `RANGES` (indices of
the mutants to test), `LIST_SHA` and `PICK_PY` in the job's environment, in
`docker.io/library/archlinux:latest`. [`fetch2.sh`](bench/nosana/hard/fetch2.sh)
takes the results out of each finished job's log;
[`grab.sh`](bench/nosana/hard/grab.sh) fetches them over SSH while a job
waits. [`job.sh`](bench/nosana/hard/job.sh) is the first attempt, which
kept results in the container.
