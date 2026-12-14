<p align="center"><img src="packaging/pdvim.svg" alt="pdvim logo" width="128"></p>

# pdvim

A PDF reader you drive with vi keys. You scroll with `j` and `k`, search with `/`, select text in visual mode, and save highlights with `:w`, without reaching for the mouse.

![pdvim going to a chapter from the table of contents, highlighting a line, labeling links, searching as you type, showing two pages side by side and every page small, and changing the theme](docs/screenshots/demo.gif)

pdvim runs on Linux, macOS, and Windows. Besides PDFs it opens EPUB and FB2 books, CBZ and CBT comics, XPS documents, SVG drawings and images. It renders pages with [MuPDF](https://mupdf.com/) and draws its window with [iced](https://iced.rs/).

## What it does

- **Moves like vim.** Motions take counts, as in `3j`, `12G` and `50%`. There are marks, a jump list behind `Ctrl-o` and `Ctrl-i`, and `.` to repeat the last command line.
- **Searches like vim.** `/` and `?` highlight matches as you type and follow smartcase. `g/` lists every match in the document.
- **Needs no mouse.** `f` labels every link and form field in view, and typing a label follows the link or fills in the field. A click and a drag work too.
- **Selects text from the keyboard.** `v` labels each line, and typing a label starts a selection there. Motions and text objects such as `w`, `iw`, `is` and `ip` grow it. `I` picks a picture or figure instead.
- **Copies clean text.** `y` joins the lines of a paragraph, mends words hyphenated across lines, and leaves a blank line between paragraphs. Pictures copy as images.
- **Saves standard annotations.** Highlights, underlines, strike-outs, squiggles, and notes go into the PDF with `:w`, so other readers show them. `u` undoes them, and `:export notes.md` writes them out as Markdown.
- **Finds its way around a document.** `Tab` shows the table of contents, guessed from the text when a PDF has none. `]]` and `[[` move between chapters, `go` shows every page small, and `:goto xii` goes to a printed page number.
- **Reads well at night.** It recolors pages to match a dark theme, follows the system's light or dark setting, and can trim blank margins. The four [Catppuccin](https://catppuccin.com) flavors are built in.
- **Remembers where you were.** Every document reopens at the page and zoom you left it at. Tabs, sessions, and a list of recent documents are built in.
- **Is yours to change.** One TOML file rebinds any key in any mode, sets options for the documents under a path, and binds keys to shell commands that are told the file, the page and the selection.

It also opens password-protected PDFs, fills in forms, and carries its own manual, shown with `:man`.

<details>
<summary>Screenshots</summary>

The first page of Alice's Adventures in Wonderland, with two tabs open:

![pdvim showing the first page of Alice's Adventures in Wonderland, with two tabs open](docs/screenshots/reading.png)

The table of contents, in Catppuccin Mocha, with the page recolored to match:

![The table of contents sidebar over a recolored page of the Ghostscript manual](docs/screenshots/contents.png)

Labels on each line, to start a selection from:

![Two-letter labels on each line of text, to start selecting from](docs/screenshots/labels.png)

A highlight, an underline, a squiggly underline, and a selection in progress:

![Lines highlighted, underlined and squiggled, with a selection in progress](docs/screenshots/visual.png)

`:help`, listing every key binding in force:

![The cheat sheet of key bindings](docs/screenshots/help.png)

</details>

## Installing

| Platform         | How                                                                                                                                            |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| Debian, Ubuntu   | The [package repository](https://djmbritt.github.io/pdvim/), below, or the `.deb` from a [release](https://github.com/djmbritt/pdvim/releases) |
| Fedora, openSUSE | The package repository, below, or the `.rpm` from a release                                                                                    |
| Any Linux        | The `.AppImage`, `.flatpak` or `.tar.gz` from a release, for x86-64 or Arm                                                                     |
| Arch Linux       | `makepkg -si` in [`packaging/`](packaging/)                                                                                                    |
| Nix              | `nix run github:djmbritt/pdvim`, or `nix profile add github:djmbritt/pdvim`                                                                    |
| macOS            | `brew install djmbritt/pdvim/pdvim`, or the `.dmg` from a release                                                                              |
| Windows          | `winget install djmbritt.pdvim`, or the `.zip` from a release                                                                                  |

On Debian and Ubuntu:

```sh
sudo install -d /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/pdvim.gpg https://djmbritt.github.io/pdvim/pdvim.gpg
sudo curl -fsSLo /etc/apt/sources.list.d/pdvim.sources https://djmbritt.github.io/pdvim/pdvim.sources
sudo apt update && sudo apt install pdvim
```

On Fedora:

```sh
sudo curl -fsSLo /etc/yum.repos.d/pdvim.repo https://djmbritt.github.io/pdvim/pdvim.repo
sudo dnf install pdvim
```

The packages include the manual pages. `man pdvim` covers the keys and commands, and `man 5 pdvim` covers the configuration file.

To build from source, you need Rust 1.90 or newer, a C toolchain and `libclang`, since MuPDF is compiled too. `nix develop` gives you a shell with all of them.

```sh
cargo build --release    # writes target/release/pdvim
```

## Using it

```sh
pdvim paper.pdf book.epub   # each file opens in a tab of its own
pdvim                       # pick from the documents you read last
```

The box at the left of the status bar names the mode you are in, and the bar lists the keys you can press next. `:help` lists every key bound right now, and `:help visual` or `:apropos zoom` narrows the list down.

### Keys

These are the keys to start with. As in vi, a count repeats a key, so `3j` scrolls three steps.

| Key                                         | Action                                                                |
| ------------------------------------------- | --------------------------------------------------------------------- |
| `j` `k` `h` `l`, `Ctrl-d` `Ctrl-u`, `Space` | Scroll, by a step, half a screen, or a screen                         |
| `J` / `K`                                   | Next / previous page                                                  |
| `gg` / `G`, `12G`, `50%`                    | First / last page, page 12, halfway through                           |
| `}` / `{`, `]]` / `[[`                      | Next / previous paragraph or chapter                                  |
| `ma`, `` `a ``, `Ctrl-o` / `Ctrl-i`         | Set a mark and go to it, go back / forward through jumps              |
| `Tab`, `go`                                 | Table of contents, every page small                                   |
| `+` / `-`, `zw`, `zp`                       | Zoom in / out, fit the width, fit the page                            |
| `R`, `t`, `zc`, `zm`                        | Recolor, trim margins, columns, page mode                             |
| `/` / `?`, `n` / `N`, `g/`                  | Search, next / previous match, list every match                       |
| `f`, `F`, `gi`                              | Follow a link or fill in a field, open in a new tab, first field      |
| `v` / `V`, `s`                              | Select characters / lines from a label, or put a cursor at typed text |
| `y`, `yp`, `yi`                             | Copy the selection, the page's text, a picture                        |
| `gt` / `gT`, `b`, `o`                       | Next / previous tab, list tabs, recent documents                      |
| `:`, `.`, `Esc`, `q`                        | Command line, repeat it, cancel, close the tab                        |

### Markings

Select some text, then mark it:

| Key                      | Action                                                   |
| ------------------------ | -------------------------------------------------------- |
| `H` `U` `S` `W`          | Highlight, underline, strike out, squiggle the selection |
| `n`                      | Put a note beside the selection                          |
| `]h` / `[h`, `Shift-Tab` | Next / previous marking, list them all                   |
| `d`, `c`                 | Delete the marking you went to, change its note          |
| `u` / `Ctrl-r`           | Undo / redo                                              |
| `:w` or `Ctrl-s`         | Save the markings into the PDF                           |

Markings stay out of the file until you save. Until then the tab shows `[+]`, and pdvim asks before closing it. `:set autosave` saves each one as you make it.

### Commands

| Command                                   | Action                                                             |
| ----------------------------------------- | ------------------------------------------------------------------ |
| `:{n}`, `:{n}%`, `:goto xii`              | Go to page _n_, _n_% of the way through, or the page printed `xii` |
| `:o {file}`, `:recent`                    | Open a document in a new tab, show the recent ones                 |
| `:w`, `:w {file}`, `:q`, `:wq`, `:q!`     | Save, save a copy, close, both, close without saving               |
| `:set {setting} {value}`, `:theme {name}` | Change a setting or the theme                                      |
| `:map`, `:unmap`, `:mapclear`             | Change key bindings while running                                  |
| `:export {file}`                          | Save the page as `.png` or `.svg`, or the markings as `.md`        |
| `:!{command}`                             | Run a shell command, with `%` for the file and `$PDVIM_*` for more |
| `:info`, `:marks`, `:note {text}`         | Document details, marks, a note on the window                      |
| `:help [topic]`, `:man [5]`               | The keys, the manual                                               |

`Tab` completes commands, settings and file paths. Every action can also be run by name, such as `:zoom-to 150`, and `;` separates commands on one line.

### Books and other formats

Books have no pages of their own, so pdvim lays them out to fit the window in the type size set by `fontsize`, and the zoom keys change the type size. Search, copying, links, contents and visual mode work in every format with text.

### What it does not do

- It cannot print.
- Markings, forms and `:w` work in PDFs only.
- It does no OCR, so a scan without text in it can be read but not searched or selected.

## Configuration

pdvim reads `~/.config/pdvim/config.toml`, or that path under `$XDG_CONFIG_HOME`. The file is optional, and `:source` reads it again after you edit it. [`defaults.toml`](defaults.toml) lists every setting and every binding of every mode, with comments, and `man 5 pdvim` describes them. A short file is enough, since anything left out keeps its default:

```toml
[settings]
recolor = true                  # or false, or "auto" to follow the system
theme = "catppuccin-macchiato"
columns = 2                     # pages side by side, 1 to 4

[keys.normal]
"ctrl+n" = "next-tab"
"ctrl+t" = ":theme catppuccin-latte"   # a command line
"q" = "none"                           # unbind a default

# Scans stay as printed, and trimmed.
[[paths]]
match = "~/scans/**"
recolor = false
trim = true
```

Keys are written as characters or names, such as `j`, `space`, `pageup`, `ctrl+d` or `shift+tab`. A sequence is written with spaces between its keys, as in `"g g"`. A `[[paths]]` pattern without a `/` matches the file's name, and when several match, the last one wins. If an entry has a mistake, pdvim skips it and says so in the status bar.

### Scripts

Your own keys can hand the document to scripts. A command run with `:!` finds where you are in its environment: `$PDVIM_FILE`, `$PDVIM_PAGE`, `$PDVIM_PAGES`, `$PDVIM_PAGE_LABEL`, `$PDVIM_TITLE`, `$PDVIM_SELECTION` (the text selected, or last selected) and `$PDVIM_SEARCH`. pdvim shows the last line the command prints.

`leader` in a key sequence stands for the key the `leader` setting names, `\` unless you set another, so your bindings can start with a key of their own:

```toml
[settings]
leader = ","

[keys.normal]
"leader d" = ':!sdcv -n "$PDVIM_SELECTION" | tail -1'           # look up the word selected
"leader z" = ':!zotero-add "$PDVIM_FILE"'                       # hand the file to a script
"leader c" = ':!echo "$PDVIM_TITLE, p. $PDVIM_PAGE" | wl-copy'  # copy a citation
```

### Where files are kept

|                 | Linux                                 | macOS                  | Windows                |
| --------------- | ------------------------------------- | ---------------------- | ---------------------- |
| Configuration   | `~/.config/pdvim/config.toml`         | `~/.config/pdvim`      | `%APPDATA%\pdvim`      |
| Reading history | `~/.local/share/pdvim/history.sqlite` | `~/.local/share/pdvim` | `%LOCALAPPDATA%\pdvim` |

The history keeps each document's place, zoom and marks, your command history, and the tabs open when you last quit. The Flatpak keeps its history in `~/.var/app/io.github.djmbritt.pdvim`.

## How it compares

[docs/comparison.md](docs/comparison.md) measures pdvim against zathura, Okular and Evince on one laptop, in November 2026. pdvim used the least processor time to open every document tested, and the least memory on the long ones. A 1,908-page PDF was open and drawn in 0.39 s. Its install needs 19 system packages, against 225 to 447 for the others. The same page lists what the others do that pdvim does not.

## Developing

```sh
cargo test                  # every test
./coverage.sh               # how much of src/ the tests reach
cargo mutants --file src/layout.rs   # what changes to the code they miss
fuzz/run.sh pdf 600         # fuzz PDF loading for ten minutes
cargo bench                 # time the work done on each frame and key
```

- **Tests.** The tests include:
  - units of each part;
  - the app driven with real PDFs from `fuzz/seeds/`, with every default key pressed and every command run;
  - the window drawn in each of its states with tiny-skia, needing no screen;
  - in `src/languages.rs`, selecting, copying, searching and moving the cursor through samples in sixteen languages, from English to Arabic, Hindi, Chinese and Thai.

  `fuzz/languages/make-pdfs.sh` rebuilds the language samples' PDFs.

- **Coverage.** `coverage.sh` needs `rustup component add llvm-tools-preview`, and leaves a browsable report in `target/coverage/html/`. The tests reach 91% of the lines. `main.rs` and `clipboard.rs` are left out, since no test can run them. CI fails under 90%, set as `COVERAGE_FLOOR` in `.github/workflows/coverage.yml`, and `./coverage.sh --fail-under 90` checks the same.
- **Mutation testing.** [cargo-mutants](https://mutants.rs/) changes the code one small way at a time and lists the changes no test notices in `mutants.out/missed.txt`. A run over all the code takes many hours, so run it a file at a time. Its settings are in `.cargo/mutants.toml`. CI runs it over the lines each pull request changes.
- **Fuzzing.** `fuzz/` has [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) targets for everything read from outside: documents, the configuration, commands and keys. CI fuzzes each target after every push to `main`, and for longer once a week. See [fuzz/README.md](fuzz/README.md).
- **Benchmarks.** `benches/hot_paths.rs` uses [criterion](https://github.com/criterion-rs/criterion.rs). It times rendering and recoloring a page, searching its text, flash jumps, finding sentences and paragraphs, and laying out 10,000 pages. Reports are in `target/criterion/report/`.

## License

[AGPL-3.0-or-later](https://www.gnu.org/licenses/agpl-3.0.html)
