//! The window, as GPUI runs it: the app made at start, the keys it is
//! given, and the tasks its messages ask for carried out, the waiting ones
//! on GPUI's threads, their answers handed back as messages.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AppContext as _, Application, Bounds, ClipboardItem, Context, Keystroke, TitlebarOptions,
    WeakEntity, Window, WindowAppearance, WindowBounds, WindowOptions, px, size,
};

use super::{App, Message};
use crate::input::Key;
use crate::task::{Step, Task};

thread_local! {
    /// The app the window shows, for what is clicked in it to reach.
    static SHOWN: RefCell<Option<WeakEntity<App>>> = const { RefCell::new(None) };
}

/// Opens the window, with these documents in tabs, and runs until it is
/// closed.
///
/// # Errors
///
/// When there is no window to be had: no display, or no way to draw.
pub fn run(paths: Vec<PathBuf>) -> Result<(), String> {
    let failed: Rc<RefCell<Option<String>>> = Rc::default();
    let failure = Rc::clone(&failed);
    let mut paths = Some(paths);
    Application::new().run(move |cx: &mut gpui::App| {
        let bounds = Bounds::centered(None, size(px(1024.0), px(768.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("pdvim".into()),
                ..TitlebarOptions::default()
            }),
            app_id: Some("pdvim".to_owned()),
            window_min_size: Some(size(px(200.0), px(150.0))),
            ..WindowOptions::default()
        };
        let paths = paths.take().unwrap_or_default();
        let opened = cx.open_window(options, |_, cx| {
            cx.new(|cx| {
                let (mut app, starting) = App::boot(paths);
                app.focus = Some(cx.focus_handle());
                app.starting = Some(starting);
                app
            })
        });
        match opened {
            Ok(window) => {
                let _: gpui::Result<()> = window.update(cx, App::start);
            }
            Err(error) => {
                *failure.borrow_mut() = Some(error.to_string());
                cx.quit();
            }
        }
    });
    failed.take().map_or(Ok(()), Err)
}

/// Whether the system prefers dark.
const fn is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

/// Hands a message to the app the window shows, from something clicked.
pub(super) fn send(message: Message, window: &mut Window, cx: &mut gpui::App) {
    let Some(app) = SHOWN.with_borrow(Clone::clone) else {
        return;
    };
    let _: gpui::Result<()> = app.update(cx, |app, cx| app.dispatch(message, window, cx));
}

impl App {
    /// Takes keys, follows the system's light and dark, asks before
    /// closing, and carries out what was asked for at start.
    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        SHOWN.set(Some(cx.entity().downgrade()));
        if let Some(focus) = &self.focus {
            window.focus(focus);
        }
        cx.observe_window_appearance(window, |app, window, cx| {
            app.dispatch(
                Message::SystemTheme(is_dark(window.appearance())),
                window,
                cx,
            );
        })
        .detach();
        let shown = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            // The app closes the window itself once it is done, as after
            // saving.
            let _: gpui::Result<()> = shown.update(cx, |app, cx| {
                app.dispatch(Message::CloseRequested, window, cx);
            });
            false
        });
        self.dispatch(
            Message::SystemTheme(is_dark(window.appearance())),
            window,
            cx,
        );
        if let Some(starting) = self.starting.take() {
            self.carry_out(starting, window, cx);
        }
    }

    /// Acts on a message, carries out what it asks for, and draws the
    /// window again.
    pub(super) fn dispatch(
        &mut self,
        message: Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let task = self.update(message);
        self.carry_out(task, window, cx);
        let title = self.title();
        if self.shown_title.as_deref() != Some(title.as_str()) {
            window.set_window_title(&title);
            self.shown_title = Some(title);
        }
        cx.notify();
    }

    /// Carries out a task: what the window does at once, and what has to
    /// wait, on GPUI's threads.
    pub(super) fn carry_out(
        &mut self,
        task: Task<Message>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for step in task.into_steps() {
            match step {
                Step::Future(future) => {
                    cx.spawn_in(window, async move |app, cx| {
                        let message = cx.background_executor().spawn(future).await;
                        // Gone only when the window is.
                        let _: gpui::Result<()> =
                            app.update_in(cx, |app, window, cx| app.dispatch(message, window, cx));
                    })
                    .detach();
                }
                Step::Copy(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
                Step::Paste(message) => {
                    let text = cx
                        .read_from_clipboard()
                        .and_then(|item| item.text())
                        .filter(|text| !text.is_empty());
                    self.dispatch(message(text), window, cx);
                }
                Step::FullScreen(on) => {
                    if window.is_fullscreen() != on {
                        window.toggle_fullscreen();
                    }
                }
                Step::Exit => cx.quit(),
            }
        }
    }
}

/// Reduces a key press to the keys the reader distinguishes.
pub(super) fn translate(keystroke: &Keystroke) -> Option<Key> {
    let mods = &keystroke.modifiers;
    if mods.alt || mods.platform {
        return None;
    }
    let key = keystroke.key.as_str();
    let function = key
        .strip_prefix('f')
        .and_then(|number| number.parse::<u8>().ok())
        .filter(|number| (1..=12).contains(number));
    match key {
        "escape" => Some(Key::Escape),
        "enter" => Some(Key::Enter),
        "backspace" => Some(Key::Backspace),
        "up" => Some(Key::Up),
        "down" => Some(Key::Down),
        "left" => Some(Key::Left),
        "right" => Some(Key::Right),
        "pageup" => Some(Key::PageUp),
        "pagedown" => Some(Key::PageDown),
        "home" => Some(Key::Home),
        "end" => Some(Key::End),
        "tab" if mods.control && mods.shift => Some(Key::CtrlShiftTab),
        "tab" if mods.control => Some(Key::CtrlTab),
        "tab" if mods.shift => Some(Key::ShiftTab),
        "tab" => Some(Key::Tab),
        // Space is a character, with control held or not.
        "space" if mods.shift => Some(Key::ShiftSpace),
        "space" => Some(Key::Char(' ')),
        _ if function.is_some() => function.map(Key::Function),
        _ if mods.control => key
            .chars()
            .next()
            .filter(|_| key.chars().count() == 1)
            .map(|letter| Key::Ctrl(letter.to_ascii_lowercase())),
        _ => keystroke
            .key_char
            .as_deref()
            .and_then(|typed| typed.chars().next())
            .filter(|character| !character.is_control())
            .map(Key::Char),
    }
}
