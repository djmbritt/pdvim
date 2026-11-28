# 006 — Porting from iced to GPUI

28 November 2026 · branch `gpui-port`, from `main` (`eb9d922`) ·
[GPUI](https://www.gpui.rs) 0.2.2 from crates.io

## Question

What does it take to take iced out of pdvim and draw the window with GPUI,
Zed's toolkit, instead? This is the same exercise as the Rune port
([002](002-port-to-rune.md)), started again from `main`, so that the two
can be compared ([007](007-gpui-against-iced-and-rune.md)).

## Approach

GPUI is a retained tree of views whose `render` is run again whenever the
view says it changed (`cx.notify()`). The whole window is then laid out and
painted again: GPUI keeps no diff and has no live values, so Rune's
cheaper path for scrolling ([005](005-live-scrolling.md)) has no
counterpart here.

The port keeps pdvim's `update`, `Message` and `Task` as the Rune port did,
and takes from it everything that is not Rune: the task steps
(`src/task.rs`), the tests that run tasks at once, the keys pdvim knows,
the mouse's messages. Then:

| Piece | iced | GPUI |
| --- | --- | --- |
| The app | `iced::application` | `App` is a GPUI view: `impl Render for App` |
| Running tasks | iced's runtime | `src/app/window.rs`: each future on GPUI's background executor, its answer handed back with `spawn_in` and `update_in` |
| Keys | `keyboard::listen()` | `on_key_down` on the focused root element, translated to pdvim's own `Key` |
| Mouse over pages | `canvas::Program::update` | `on_mouse_down`, `on_mouse_move`, `on_mouse_up` (left and middle) and `on_scroll_wheel` on the page area |
| Size of the page area | the canvas comparing its bounds | a `canvas` in the page area that, when its bounds or the screen's scale change, tells the app after the frame (`Window::defer`) |
| System light/dark | `system::theme_changes()` | `Window::appearance` at start, then `observe_window_appearance` |
| Closing | `window::close_requests()` | `Window::on_window_should_close`, answering no; pdvim quits with `App::quit` when it is ready |
| Title, full screen, clipboard | iced's | `set_window_title`, `toggle_fullscreen`, `write_to_clipboard` / `read_from_clipboard` |
| Pages and highlights | two `Canvas` layers | `src/ui.rs`'s `Frame` keeps a list of what is drawn (rectangles, frames, pictures, text) and paints it in order in a GPUI `canvas`; pages are `Arc<RenderImage>` |
| Lists, panels, bars | `container`/`row`/`column`/`text`, `mouse_area` | `div` with flex layout and `on_mouse_down`; shared pieces in `src/app/widgets.rs` |
| Small pages in the overview | `image` | `img` with `ObjectFit::Contain` |
| Type | iced's default | the system's monospaced family, found with `font-kit` |
| Drawing in tests | `iced_test::Simulator` | GPUI's test platform (`test-support`): a window opened with no screen, laid out and painted with `Window::draw` |

### What it came to

- 30 files changed in `src/`; 4 new files (`task.rs`, `ui.rs`,
  `app/window.rs`, `app/widgets.rs`, 736 lines). In all, about 1,770 lines
  in and 1,290 out, against 1,480 and 1,365 for Rune.
- `Cargo.toml`: `iced`, `iced_runtime` and `iced_test` out; `gpui` 0.2.2,
  `image` (GPUI's pictures are `image` frames) and `futures` in. All from
  crates.io: no git dependency and no patches.
- The minimum Rust stays at **1.90**. Nothing GPUI pulls in needs more than
  1.89. (The Rune port raised it to 1.99 for Rune.)

### Things learned on the way

1. **A dependency that no longer builds.** GPUI's HTTP client depends on
   `zed-async-tar`, which depends on `xattr` 0.2, which uses
   `libc::ENOATTR`, which `libc` dropped on Linux in 0.2.190. `mio` 1.2.5
   asks for at least that `libc`. `Cargo.lock` keeps `mio` at 1.2.4 and
   `libc` at 0.2.189; `cargo update` would break the build until GPUI
   moves on.
2. **Fontconfig, again.** GPUI loads fontconfig at run time, as Rune does,
   so `font-kit` must too (`source-fontconfig-dlopen`).
3. **No animations to turn off.** Unlike Rune, GPUI moves nothing unless
   asked: pages, highlights and labels landed in the first frame as they
   were.
4. **Text in a canvas** is shaped and painted by hand
   (`TextSystem::shape_line`), so labels drawn over the pages line up as on
   iced only through the same arithmetic.
5. **Pictures are uploaded per `RenderImage`.** Each new page is a new
   image in GPUI's sprite atlas. GPUI frees an image's texture only when
   told (`drop_image`); pdvim does not tell it, so pages read and dropped
   may stay in the atlas until the window closes. See memory in
   [007](007-gpui-against-iced-and-rune.md).

### Checked by hand

On Hyprland, the release build opened the Ghostscript manual and drew the
page as iced does: the two screenshots differ along one 4-pixel line, by at
most 12/255. The help sheet, the command line with its completions, search
highlights (`match 1 of 479`), link labels (`f`), the contents sidebar
(Tab), the overview (`go`) and `:info` all work and look as they do on
iced and Rune. Keys reach the window and it quits on `:q` and `y`.

As with Rune, the mouse and the wheel were not checked by hand: nothing
here can send them to a window without taking the person's focus.

These checks, and the measurements in 007, were made on the workspace the
person was using (the second monitor that showed workspace 1 was
disconnected), with each window opened unfocused (`no_initial_focus`) and
opaque. Opaque mattered: windows are slightly see-through on this desktop,
and the first screenshots showed the terminal behind.

### Tests

All 402 tests pass (`cargo test`, 39 s of tests). The drawing tests and the
every-key tests build and paint the window on GPUI's test platform.

## Not done

- **Freeing page textures** (`drop_image`) when pages leave pdvim's cache.
- **`fuzz/`** and **packaging**, as for Rune.
- **Accessibility**: pdvim had none on iced, and none was looked for in
  GPUI.
