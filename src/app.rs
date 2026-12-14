//! The window: what is drawn, and what happens on each key press.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iced::widget::canvas::{self, Canvas};
use iced::widget::{Column, Row, column, container, image, row, stack, text};
use iced::{
    Color, Element, Event, Fill, Font, Point, Rectangle, Renderer, Size, Subscription, Task, Theme,
    keyboard, mouse, window,
};

use crate::backend::{
    self, Annotation, Backend, Hit, Link, Marking, Markup, MarkupKind, Opened, Piece, RenderJob,
};
use crate::bindings::{self, Keymaps};
use crate::command::{Command, Recolor, Setting};
use crate::complete::{self, Candidate};
use crate::config;
use crate::help::{Help, Line};
use crate::hints::{Hints, Outcome};
use crate::history::{Fit, History, View};
use crate::input::{self, Action, ConfirmBinding, Key, LinkGoal, MarkVerb, Prompt, PromptBinding};
use crate::jumps::Jumps;
use crate::keymap::{self, Counts, Fed, Match, Pending};
use crate::layout::Rect;
use crate::num;
use crate::outline::{self, Outline};
use crate::picker::{self, Choice, Entry, Picker};
use crate::reader::{PageMode, Place, Reader};
use crate::recall::{Lines, Recall};
use crate::recolor::{Palette, Rgb};
use crate::theme::{self, Colours};
use crate::visual::{self, Kind, Spot, Visual};

mod bars;
mod chapters;
mod copy;
#[cfg(test)]
mod drawing;
#[cfg(test)]
mod every_key;
mod flash;
mod forms;
mod incsearch;
mod info;
mod links;
mod markings;
mod matches;
mod mode;
mod overview;
mod paragraphs;
mod pointer;
mod reflow;
mod run;
mod tabs;
#[cfg(test)]
mod testing;
mod unlock;

use markings::{Edit, Step, Wanted};

/// The colour laid over every search result.
const HIT: Color = Color::from_rgba8(0xff, 0xd0, 0x00, 0.35);
/// The colour laid over the search result last jumped to.
const HIT_CURRENT: Color = Color::from_rgba8(0xff, 0x70, 0x00, 0.5);
/// The colour laid over a link while links are labelled.
const LINK: Color = Color::from_rgba8(0x40, 0x90, 0xff, 0.25);
/// The colour behind a link's label, and of its letters.
const LABEL: Color = Color::from_rgb8(0xff, 0xd0, 0x00);
const LABEL_TEXT: Color = Color::from_rgb8(0x10, 0x10, 0x10);
/// The size of a link's label, in pixels.
const LABEL_SIZE: f32 = 12.0;
/// The colour laid over selected text, and over the character the cursor
/// is on.
const SELECTION: Color = Color::from_rgba8(0x40, 0x90, 0xff, 0.35);
const CURSOR: Color = Color::from_rgba8(0xff, 0x70, 0x00, 0.6);

/// The height of one line of the cheat sheet, in pixels.
const HELP_ROW: f32 = 20.0;
/// The width of the table of contents sidebar, in pixels.
const SIDEBAR_WIDTH: f32 = 380.0;
/// How far each level of the table of contents is set in, in pixels.
const SIDEBAR_INDENT: f32 = 14.0;
/// The room the cheat sheet takes besides its lines: the margin around it,
/// its padding, and the line at its foot, in pixels.
const HELP_CHROME: f32 = 24.0 * 2.0 + 8.0 * 2.0 + HELP_ROW + 4.0;
/// The widest the cheat sheet grows, in pixels.
const HELP_WIDTH: f32 = 900.0;
/// The width of the keys and of the action names on the cheat sheet.
const HELP_KEYS_WIDTH: f32 = 200.0;
const HELP_ACTION_WIDTH: f32 = 150.0;

/// How many completions the list above the prompt shows at a time.
const COMPLETIONS_SHOWN: usize = 60;

/// The size of status bar text, in pixels.
const BAR_TEXT_SIZE: f32 = 13.0;
/// The size of text in the list of recent documents, in pixels.
const LIST_TEXT_SIZE: f32 = 14.0;
/// The widest the list of recent documents grows, in pixels.
const LIST_WIDTH: f32 = 720.0;

/// How far one notch of a mouse wheel scrolls, in scroll steps.
const WHEEL_STEPS: f32 = 3.0;

/// How far beyond the window, in window heights up and down and in window
/// widths left and right, the pieces of the pages are rendered ahead of
/// need.
const RENDER_AHEAD: (f32, f32) = (0.25, 1.0);
/// How far beyond the window, the same way, pieces are kept once rendered.
const KEEP_AROUND: (f32, f32) = (0.5, 1.5);
/// How long the picture a page had before stays under the one wanted now
/// once that one covers it: the graphics card takes a moment to be given
/// each new piece, and until it has it, the piece does not show.
const STALE_FOR: Duration = Duration::from_millis(250);

/// How many pages a search asks for first, and at most at a time: the
/// page in view alone first, so that a match on it shows at once.
const SEARCHED_AT_ONCE: (usize, usize) = (1, 64);

/// How a notice of the match gone to ends while pages are still searched.
const SO_FAR: &str = " so far";


/// Something that happened, for [`App::update`] to act on.
#[derive(Debug, Clone)]
pub enum Message {
    Keyboard(keyboard::Event),
    /// The area for pages changed size.
    Resized(Size),
    /// The display's pixels per logical pixel became known.
    Scaled(f32),
    /// The text on the clipboard, read to paste into the prompt.
    Pasted(Option<String>),
    /// The mouse wheel turned over the pages.
    Wheel(mouse::ScrollDelta),
    /// A mouse button went down, moved or went up over the pages.
    Pointer(pointer::Pointer),
    /// An entry of a list, a tab or a small page was clicked.
    Clicked(pointer::Click),
    /// The window was asked to close.
    CloseRequested,
    /// The system's preference for a light or dark theme became known, or
    /// changed.
    SystemTheme(iced::theme::Mode),
    /// A document finished opening, or failed to, for the request with
    /// this number.
    Opened(u64, PathBuf, Result<Opened, backend::Error>),
    /// A page of the document with this number finished rendering, or
    /// failed to.
    /// A piece of a page's picture came back, for the document, of the
    /// page and piece, as rendered for the key, asked for when the view had
    /// moved on that many times: the piece, or nothing where the picture
    /// has no such piece.
    Rendered(
        u64,
        PieceId,
        RenderKey,
        u64,
        Result<Option<image::Handle>, backend::Error>,
    ),
    /// A page of the document with this number was rendered small, for
    /// the overview, this way, or could not be.
    RenderedSmall(u64, u32, RenderKey, Result<image::Handle, backend::Error>),
    /// A search in the document with this number finished, or failed.
    Found(u64, u64, Result<Vec<Hit>, backend::Error>),
    /// The pages in view of the document with this number were searched
    /// for what was being typed, or could not be.
    Previewed(u64, String, Result<Vec<Hit>, backend::Error>),
    /// The margins of every page of the document with this number were
    /// measured, or could not be.
    Measured(u64, Result<Vec<Rect>, backend::Error>),
    /// The links on some pages of the document with this number were
    /// found, or could not be.
    LinksFound(u64, Result<backend::PageLinks, backend::Error>),
    /// The table of contents of the document with this number was read, or
    /// could not be.
    OutlineFound(u64, Result<Vec<backend::Chapter>, backend::Error>),
    /// A table of contents was guessed for the document with this number.
    OutlineGuessed(u64, Result<Vec<backend::Chapter>, backend::Error>),
    /// A change to the markings of the document with this number was
    /// made, taken back or put back, or failed to be: the change as it was
    /// asked for, and as it is once made.
    Edited(u64, Edit, Step, Result<Edit, backend::Error>),
    /// The markings of the document with this number were found, as it
    /// was at this edition, or could not be; and what they were wanted for.
    MarkingsFound(u64, u32, Wanted, Result<Vec<Marking>, backend::Error>),
    /// The fields of a form in the document with this number were found,
    /// or could not be.
    FieldsFound(u64, Result<Vec<(Rect, backend::Field)>, backend::Error>),
    /// The changes to the document with this number were saved, or not:
    /// into its own file or as another, the number of changes made by then,
    /// and what to do next.
    Saved(
        u64,
        Option<PathBuf>,
        usize,
        Result<(), backend::Error>,
        AfterSave,
    ),
    /// The text on some pages of the document with this number was read,
    /// or could not be.
    TextFound(u64, Vec<u32>, Result<backend::PageText, backend::Error>),
    /// The pictures and figures on some pages of the document with this
    /// number were found, or could not be.
    FiguresFound(u64, Result<backend::PageFigures, backend::Error>),
    /// A picture was copied to the clipboard, or could not be.
    PictureCopied(Result<(), String>),
    /// A page was written to this file, or could not be.
    Exported(PathBuf, Result<(), backend::Error>),
    /// The markings were written to this file as Markdown, so many of
    /// them, or could not be.
    NotesExported(PathBuf, Result<usize, String>),
    /// A command run with `:!`, as typed, finished, or could not be run.
    ShellRan(String, Result<crate::shell::Ran, crate::shell::Error>),
}

/// What to do once a document's changes are saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterSave {
    Nothing,
    /// Close the document's tab.
    Close,
    /// Close the program, once every document being saved is.
    Quit,
}

/// What a rendered page was rendered for. A cached page whose key differs
/// from the one wanted now is out of date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderKey {
    /// The bits of the scale, in pixels per point.
    scale: u32,
    rotation: crate::layout::Rotation,
    palette: Option<Palette>,
    /// Whether only the part of the page inside its margins was rendered.
    trimmed: bool,
    /// How many times the document had been changed, as by highlighting.
    edition: u32,
}

/// A piece of the picture of a page, counted from 0.
type PieceId = (u32, Piece);

/// The picture of a page as rendered for one key, in the pieces drawn so
/// far.
struct Sheet {
    key: RenderKey,
    /// How wide and tall the whole picture is, in pixels.
    size: (u32, u32),
    pieces: BTreeMap<(u32, u32), image::Handle>,
}

/// The pictures of a page: the one wanted now and, until that one covers
/// what the window shows of the page, the one wanted before, to show
/// meanwhile.
struct Picture {
    fresh: Sheet,
    stale: Option<Sheet>,
    /// Since when the one wanted now has covered the one wanted before.
    covered: Option<Instant>,
}

/// A search that was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Search {
    needle: String,
    forward: bool,
    /// Whether only whole words are found, as `*` searches.
    whole_word: bool,
}

/// How searches are made.
#[derive(Debug, Clone, Copy)]
struct Finding {
    /// Whether matches are highlighted while a search is typed.
    incsearch: bool,
    /// Whether a search with a capital letter in it matches case.
    smartcase: bool,
}

impl Finding {
    /// What to search for, for text typed: in its case if it has a capital
    /// and smartcase is on, unless only whole words are wanted, as `*` and
    /// `#` search, which find any case, as in vim.
    fn needle(self, text: &str, whole_word: bool) -> backend::Needle {
        backend::Needle {
            text: text.to_owned(),
            match_case: self.smartcase && !whole_word && text.chars().any(char::is_uppercase),
            whole_word,
        }
    }
}

/// The results of the last search.
#[derive(Debug, Default)]
struct Results {
    /// The search that produced them, kept for `n` and `N`.
    search: Option<Search>,
    hits: Vec<Hit>,
    /// The hit last jumped to.
    current: Option<usize>,
    /// Whether the hits are highlighted.
    shown: bool,
    /// The search, while it has pages left to look at.
    searching: Option<Searching>,
}

/// A search still going on. The pages are searched a few at a time, from
/// the page in view on in the search's direction, so that the first match
/// shows without waiting for the last page, and a search given up for
/// another stops.
#[derive(Debug)]
struct Searching {
    /// Tells its answers from those of a search since given up.
    number: u64,
    needle: backend::Needle,
    /// The pages still to search, the next one last.
    rest: Vec<u32>,
    /// How many pages to ask for next.
    step: usize,
}

/// An open document.
struct Document {
    /// Tells answers meant for this document apart from those meant for
    /// another, or for one since closed.
    id: u64,
    path: PathBuf,
    backend: Backend,
    /// What the document says about itself.
    info: Box<backend::Info>,
    /// The number printed on each page, when the document gives them.
    labels: Option<Vec<String>>,
    reader: Reader,
    recolor: bool,
    /// Whether the margins should be trimmed. The reader only trims them
    /// once they have been measured.
    trim: bool,
    /// The content of every page, once measured.
    contents: Option<Vec<Rect>>,
    /// Whether the margins are being measured right now.
    measuring: bool,
    /// The view to go back to once the margins are measured, for a document
    /// that was left with its margins trimmed.
    returning: Option<View>,
    /// How many times the document has been changed, as by highlighting.
    /// Pages rendered before the last change are rendered again.
    edition: u32,
    /// The changes made to the file, the last made last, to undo.
    undo: Vec<Edit>,
    /// The markings, once found, until the next change.
    markings: Option<Vec<Marking>>,
    /// The marking last gone to, which `dh` takes away.
    marking: Option<Annotation>,
    /// The changes undone, the last undone last, to redo.
    redo: Vec<Edit>,
    /// The pictures of the pages in and around the window.
    pages: HashMap<u32, Picture>,
    /// What each piece being rendered right now is rendered for, and how
    /// many times the view had moved on when it was asked for.
    rendering: HashMap<PieceId, (RenderKey, u64)>,
    /// How many times the view has moved on from the pieces asked for:
    /// see [`Backend::supersede`].
    moved_on: u64,
    /// The pages rendered small, for the overview, and how; and those
    /// being rendered small, and how.
    small: HashMap<u32, (image::Handle, RenderKey)>,
    rendering_small: HashMap<u32, RenderKey>,
    /// What each piece that failed to render, or that its picture turned
    /// out not to have, was rendered for, so the same render is not tried
    /// again and again.
    failed: HashMap<PieceId, RenderKey>,
    results: Results,
    /// The table of contents, once read, or guessed for a document without
    /// one.
    chapters: Contents,
    /// The links on each page whose links have been asked for.
    links: HashMap<u32, Vec<Link>>,
    /// The pages whose links the mouse has asked for.
    asked_links: HashSet<u32>,
    /// The pictures and figures on the pages looked at so far.
    figures: HashMap<u32, Vec<Rect>>,
    /// The fields of its forms, in reading order, once found.
    fields: Option<Vec<(Rect, backend::Field)>>,
    /// The field last gone to, to go back to.
    last_field: Option<Annotation>,
    /// The page it was laid out on, for a book without pages of its own.
    flow: Option<backend::Flow>,
    /// The lines of text on each page read so far.
    text: visual::Text,
    /// The pages whose text is being read right now.
    reading: HashSet<u32>,
    /// The places big moves left from, to go back to.
    jumps: Jumps,
    /// How many changes the document had when it was last saved, counted
    /// as the undo list's length; none when that state is gone for good.
    saved: Option<usize>,
    /// The marks of this document, a to z.
    marks: HashMap<char, Place>,
    /// A place to go once a trimmed view is restored, which would move
    /// away from it otherwise.
    arriving: Option<Place>,
}

/// A tab: a document, or none yet, and the document being opened in it.
#[derive(Default)]
struct Tab {
    document: Option<Document>,
    /// The request for the document being opened in this tab, and its
    /// path. The document already in the tab stays until it is ready.
    opening: Option<(u64, PathBuf)>,
}

impl Tab {
    /// The name of the tab: what its document goes by, or the file name
    /// of the one on its way.
    fn name(&self) -> String {
        if let Some(document) = &self.document {
            return document.name();
        }
        let path = self.opening.as_ref().map(|(_, path)| path);
        path.and_then(|path| path.file_name()).map_or_else(
            || "[empty]".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    /// Whether this document is in the tab, or on its way.
    fn holds(&self, path: &Path) -> bool {
        self.document
            .as_ref()
            .is_some_and(|document| document.path == path)
            || self
                .opening
                .as_ref()
                .is_some_and(|(_, opening)| opening == path)
    }

    /// Whether nothing is in the tab, nor on its way.
    const fn is_empty(&self) -> bool {
        self.document.is_none() && self.opening.is_none()
    }
}

/// The completions on offer for the word being typed at the prompt.
struct Completing {
    /// Where the word starts in the line, in bytes.
    start: usize,
    candidates: Vec<Candidate>,
    /// The candidate now in the line, once Tab has been pressed again.
    selected: Option<usize>,
    /// Whether the list was narrowed by typing since Tab was last pressed,
    /// so that the next Tab completes afresh rather than going through it.
    typed: bool,
}

impl Document {
    /// Whether the document has changes not saved into its file.
    fn modified(&self) -> bool {
        self.saved != Some(self.undo.len())
    }
}

/// The colours text is marked in. The built-in configuration sets them.
#[derive(Debug, Clone, Copy)]
struct MarkupColours {
    highlight: Rgb,
    underline: Rgb,
    strike_out: Rgb,
    squiggly: Rgb,
    note: Rgb,
}

impl Default for MarkupColours {
    fn default() -> Self {
        let yellow = Rgb(0xff, 0xff, 0x00);
        Self {
            highlight: yellow,
            underline: yellow,
            strike_out: yellow,
            squiggly: yellow,
            note: yellow,
        }
    }
}

impl MarkupColours {
    const fn of(self, kind: MarkupKind) -> Rgb {
        match kind {
            MarkupKind::Highlight => self.highlight,
            MarkupKind::Underline => self.underline,
            MarkupKind::StrikeOut => self.strike_out,
            MarkupKind::Squiggly => self.squiggly,
            MarkupKind::Note => self.note,
        }
    }
}

/// When to ask before closing, and whether to save changes at once.
#[derive(Debug, Clone, Copy, Default)]
struct Care {
    /// Whether to ask before quitting.
    confirm_quit: bool,
    /// Whether to ask before closing a tab, when others are left.
    confirm_tab_close: bool,
    /// Whether changes are saved as soon as they are made.
    autosave: bool,
}

/// How a document with no view in the history starts.
#[derive(Debug, Clone, Copy, Default)]
struct Fresh {
    recolor: bool,
    /// Whether the margins are trimmed.
    trim: bool,
    /// How many pages sit side by side.
    columns: usize,
}

/// A question the bottom line asks before doing something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Question {
    Quit,
    CloseTab,
    /// Close the tab in view, whose document has changes not saved.
    DiscardTab,
    /// Quit, though documents have changes not saved.
    DiscardAll,
}

/// What a sidebar over the left of the pages lists.
enum Sidebar {
    /// The table of contents.
    Outline(Outline),
    /// The highlights and other markings.
    Markings(crate::markings::List),
}

/// What the bottom line says when nothing is being typed.
enum Notice {
    None,
    Info(String),
    Error(String),
}

/// The state of the whole program.
pub struct App {
    /// The tabs, never fewer than one.
    tabs: Vec<Tab>,
    /// The index of the tab in view.
    current: usize,
    /// The last number given to a document or a request to open one.
    last_id: u64,
    history: Option<History>,
    /// The commands typed at `:`, and the searches at `/` and `?`, the
    /// oldest first.
    typed_commands: Lines,
    typed_searches: Lines,
    /// The walk through them while going up and down at the prompt.
    recall: Option<Recall>,
    /// The size of the area for pages, in logical pixels.
    area: Size,
    /// Physical pixels per logical pixel.
    scale_factor: f32,
    modifiers: keyboard::Modifiers,
    keymaps: Keymaps,
    /// What has been typed of a command in normal mode.
    pending: Pending<input::Binding>,
    /// What has been typed of a sequence bound in the prompt.
    prompt_pending: Pending<PromptBinding>,
    /// The locked documents waiting for a password, by the request that
    /// opens each, the first asked for now; and whether the last password
    /// given for it was wrong.
    locked: std::collections::VecDeque<(u64, PathBuf, bool)>,
    /// The prompt being typed into, and the text so far.
    prompt: Option<(Prompt, String)>,
    /// The completions shown above the prompt, while there are any.
    completing: Option<Completing>,
    /// The list of recent documents, while it is shown.
    picker: Option<Picker<PathBuf>>,
    /// The list of open tabs, by their places, while it is shown.
    tab_list: Option<Picker<usize>>,
    /// Whether the tabs left open are opened again at the next start.
    session: bool,
    /// Every match of the last search, listed, and what was searched for.
    match_list: Option<(String, Picker<usize>)>,
    /// The cheat sheet, while it is shown.
    help: Option<Help>,
    /// Every page of a document small, to pick one: the document's number,
    /// and where in its pages the overview is.
    overview: Option<(u64, crate::overview::Overview)>,
    /// What the document in view says about itself, by name, while it is
    /// shown.
    info: Option<(String, Vec<(&'static str, String)>)>,
    /// The sidebar, while it is shown.
    sidebar: Option<Sidebar>,
    /// The labels on the links in view, while they are shown.
    hints: Option<Hints<Labelled>>,
    /// The labels on the markings in view, while they are shown.
    marking_hints: Option<Hints<Marking>>,
    /// The document whose links are being found so that they can be
    /// labelled, by its number.
    hints_wanted: Option<u64>,
    /// What the mouse is doing over the pages.
    mouse: pointer::Mouse,
    /// The last selection made, and the document it was made in, for `gv`.
    last_selection: Option<(u64, Visual)>,
    /// What to do with the link picked.
    link_goal: LinkGoal,
    /// The letters labels are made of.
    hint_chars: Vec<char>,
    /// The labels on the lines in view, while they are shown, and how text
    /// will be selected from the line picked.
    line_hints: Option<(Kind, Hints<Start>)>,
    /// The document whose text is being read so that its lines can be
    /// labelled, by its number, and how text will be selected.
    lines_wanted: Option<(u64, TextFor)>,
    /// Text being typed to jump to, as flash.nvim's `s`.
    flash: Option<crate::flash::Flash>,
    /// The selection, in visual mode.
    visual: Option<Visual>,
    notice: Notice,
    /// What recoloured paper and ink become, when set rather than taken
    /// from the theme.
    paper: Option<Rgb>,
    ink: Option<Rgb>,
    /// The theme, when set rather than following the system's.
    theme: Option<theme::Theme>,
    /// The themes followed while the system's is dark, and light.
    theme_dark: theme::Theme,
    theme_light: theme::Theme,
    /// The colour text is highlighted in.
    /// The colours text is marked in, by kind of marking.
    markup_colours: MarkupColours,
    /// How far one press of `j` scrolls, in logical pixels.
    scroll_step: f32,
    /// How much faster than usual the wheel and touchpad scroll.
    wheel_speed: f32,
    /// The size of type books are laid out in, in points.
    font_size: f32,
    /// The size of type set, which the zoom keys go back to in a book.
    font_base: f32,
    /// How a document with no view in the history starts.
    fresh: Fresh,
    /// When to ask, and when to save.
    care: Care,
    /// Which bars show, and whether the window fills the screen.
    bars: bars::Bars,
    /// How many saves are still to finish before quitting, after `:wqa`.
    quitting_after: Option<usize>,
    /// Whether documents are recoloured to match the system's theme.
    recolor_auto: bool,
    /// Whether the system prefers a dark theme, once known, if it has a
    /// preference.
    system_dark: Option<bool>,
    /// What the bottom line is asking, waiting for `y` or anything else.
    asking: Option<Question>,
    /// A step through the chapters waiting for the table of contents to
    /// be read: forward or back, and how many.
    chapter_wanted: Option<(bool, u32)>,
    /// Where a note is to go, from visual mode's cursor, until the prompt
    /// for its text closes: the document, the page, and the area.
    note_at: Option<(u64, u32, Rect)>,
    /// The marking whose note is being changed at the prompt: the document
    /// and the annotation.
    note_editing: Option<(u64, Annotation)>,
    /// The field of a form being filled in, over the page.
    field_edit: Option<forms::FieldEdit>,
    /// The document whose fields are being found, to go to one of them.
    fields_wanted: Option<(u64, forms::FieldGoal)>,
    /// Whether the next key is the letter of a mark to set, or to go to.
    awaiting_mark: Option<MarkVerb>,
    /// How searches are made.
    finding: Finding,
    /// How every tab shows its pages.
    paging: Paging,
    /// The matches in view for the search being typed.
    preview: Option<incsearch::Preview>,
    /// The last command line run, typed or bound to keys, for `.`.
    last_line: Option<String>,
    /// The tabs closed, the last closed last: each one's place, its
    /// document's file, and where it was in the document, to open again.
    closed: Vec<(usize, PathBuf, Place)>,
    /// Whether a configuration is being read, when settings for documents
    /// only set what new ones start with.
    sourcing: bool,
    /// Settings for the documents whose paths match a pattern, from the
    /// configuration's `[[paths]]` tables.
    path_rules: Vec<crate::paths::Rule>,
    /// The marks A to Z: a document and a place in it. Kept in the history
    /// too, when there is one.
    global_marks: HashMap<char, (PathBuf, Place)>,
    /// A document being opened to go to a mark in it, and the place.
    arriving: Option<(PathBuf, Place)>,
}

/// Runs the reader, opening each document given in a tab of its own.
///
/// # Errors
///
/// When the window cannot be opened.
pub fn run(paths: Vec<PathBuf>) -> iced::Result {
    iced::application(move || App::boot(paths.clone()), App::update, App::view)
        .title(App::title)
        .subscription(|_: &App| App::subscription())
        .theme(|app: &App| Some(app.theme()))
        .exit_on_close_request(false)
        .window(window::Settings {
            platform_specific: platform_specific(),
            ..window::Settings::default()
        })
        .run()
}

impl App {
    fn boot(paths: Vec<PathBuf>) -> (Self, Task<Message>) {
        let (history, notice) = match History::open() {
            Ok(history) => (Some(history), Notice::None),
            Err(error) => (None, Notice::Error(format!("history is off: {error}"))),
        };
        let mut app = Self {
            tabs: vec![Tab::default()],
            current: 0,
            last_id: 0,
            typed_commands: Lines::default(),
            typed_searches: Lines::default(),
            recall: None,
            history,
            area: Size::ZERO,
            scale_factor: 1.0,
            modifiers: keyboard::Modifiers::default(),
            // Bindings and settings come from the built-in configuration,
            // carried out in `configure`; these hold only until then.
            keymaps: Keymaps::empty(),
            pending: Pending::new(),
            prompt_pending: Pending::new(),
            locked: std::collections::VecDeque::new(),
            prompt: None,
            completing: None,
            picker: None,
            tab_list: None,
            match_list: None,
            session: false,
            help: None,
            overview: None,
            info: None,
            sidebar: None,
            hints: None,
            marking_hints: None,
            hints_wanted: None,
            mouse: pointer::Mouse::default(),
            last_selection: None,
            link_goal: LinkGoal::Follow,
            hint_chars: crate::hints::HOME_ROW.chars().collect(),
            line_hints: None,
            lines_wanted: None,
            flash: None,
            visual: None,
            notice,
            paper: None,
            ink: None,
            theme: None,
            theme_dark: theme::Theme::PdvimDark,
            theme_light: theme::Theme::PdvimLight,
            markup_colours: MarkupColours::default(),
            scroll_step: 40.0,
            wheel_speed: 1.0,
            font_size: 12.0,
            font_base: 12.0,
            fresh: Fresh {
                columns: 1,
                ..Fresh::default()
            },
            care: Care::default(),
            bars: bars::Bars::default(),
            quitting_after: None,
            recolor_auto: false,
            system_dark: None,
            asking: None,
            awaiting_mark: None,
            sourcing: false,
            path_rules: Vec::new(),
            closed: Vec::new(),
            last_line: None,
            finding: Finding {
                incsearch: true,
                smartcase: true,
            },
            paging: Paging::default(),
            preview: None,
            chapter_wanted: None,
            note_at: None,
            note_editing: None,
            field_edit: None,
            fields_wanted: None,
            global_marks: HashMap::new(),
            arriving: None,
        };
        app.load_typed();
        // Started without a document, it offers the ones read lately.
        if paths.is_empty() {
            app.picker = Picker::new(app.recent_entries());
        }
        let tasks: Vec<_> = paths
            .into_iter()
            .map(|path| app.open_in_tab(path))
            .collect();
        app.current = 0;
        // The documents are still opening, so the defaults set here apply
        // to them, and a problem here is shown over the opening notice.
        app.configure();
        // Started without a document, with sessions on, the tabs left open
        // last open again, in place of the list.
        let tasks = if tasks.is_empty() && app.session {
            app.restore_session()
        } else {
            tasks
        };
        // The theme is also told on every change, but not always at start.
        let theme = iced::system::theme().map(Message::SystemTheme);
        (app, Task::batch(tasks.into_iter().chain([theme])))
    }

    /// Recolours every open document, or stops, to match the system's
    /// theme, when following it and the theme is known.
    fn follow_system(&mut self) {
        let Some(dark) = self.system_dark else {
            return;
        };
        let rules = &self.path_rules;
        for document in self.tabs.iter_mut().filter_map(|tab| tab.document.as_mut()) {
            // A rule for the document's path says whether it follows.
            let follows = match crate::paths::settings_for(rules, &document.path).recolor {
                Some(recolor) => recolor == Recolor::Auto,
                None => self.recolor_auto,
            };
            if follows {
                document.recolor = dark;
            }
        }
    }

    /// Carries out the built-in configuration, then the configuration file
    /// over it, and shows the file's first problem.
    fn configure(&mut self) {
        self.read_configuration(None);
    }

    /// Carries out the built-in configuration, then a configuration file
    /// over it: the usual one, or one named. The bindings start again from
    /// nothing, so that bindings taken out of the file go. Shows the file's
    /// first problem; returns whether the file could be read.
    fn read_configuration(&mut self, named: Option<&Path>) -> bool {
        self.keymaps = Keymaps::empty();
        self.path_rules.clear();
        self.sourcing = true;
        // The built-in configuration is tested to have no problems.
        let (defaults, _) = config::parse(bindings::DEFAULTS);
        for command in defaults {
            // Settings for documents only set what new ones start with,
            // so nothing here starts a task.
            let _: Task<Message> = self.run_command(command);
        }
        let text = match named.map_or_else(config::read, config::read_from) {
            Ok(text) => text,
            Err(error) => {
                self.sourcing = false;
                self.notice = Notice::Error(error.to_string());
                return false;
            }
        };
        let (commands, problems) = config::parse(&text);
        for command in commands {
            let _: Task<Message> = self.run_command(command);
        }
        self.sourcing = false;
        #[expect(
            clippy::print_stderr,
            reason = "pdvim(5): every mistake goes to standard error"
        )]
        for problem in &problems {
            eprintln!("pdvim: config.toml: {problem}");
        }
        if let Some(first) = problems.first() {
            let more = match problems.len() {
                1 => String::new(),
                count => format!(" (and {} more)", count.saturating_sub(1)),
            };
            self.notice = Notice::Error(format!("config.toml: {first}{more}"));
        }
        true
    }

    /// Reads the configuration again, as `:source` asks, and says so.
    fn source(&mut self, named: Option<&Path>) {
        let path = named.map(Path::to_owned).or_else(config::path);
        if self.read_configuration(named) && matches!(self.notice, Notice::None | Notice::Info(_)) {
            self.notice = Notice::Info(path.map_or_else(
                || "read the built-in configuration".to_owned(),
                |path| format!("read {}", tilde(&path)),
            ));
        }
    }

    fn title(&self) -> String {
        self.document().map_or_else(
            || "pdvim".to_owned(),
            |document| {
                let unsaved = if document.modified() { " [+]" } else { "" };
                format!("{}{unsaved} - pdvim", document.name())
            },
        )
    }

    fn subscription() -> Subscription<Message> {
        Subscription::batch([
            keyboard::listen().map(Message::Keyboard),
            window::close_requests().map(|_| Message::CloseRequested),
            iced::system::theme_changes().map(Message::SystemTheme),
        ])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = match message {
            Message::Keyboard(event) => self.on_keyboard(event),
            Message::Resized(area) => {
                self.area = area;
                // The labels were placed for the old size.
                self.hints = None;
                self.line_hints = None;
                self.flash = None;
                for document in self.tabs.iter_mut().filter_map(|tab| tab.document.as_mut()) {
                    document.reader.set_window((area.width, area.height));
                }
                // The window may have moved to a display with another scale.
                let scale = window::latest()
                    .and_then(window::scale_factor)
                    .map(Message::Scaled);
                Task::batch([scale, self.reflow()])
            }
            Message::Pasted(text) => {
                self.paste(text.as_deref().unwrap_or_default());
                self.preview_search()
            }
            Message::Scaled(scale_factor) => {
                if scale_factor.is_finite() && scale_factor > 0.0 {
                    self.scale_factor = scale_factor;
                }
                Task::none()
            }
            Message::Wheel(delta) => {
                // The labels stay where the links were.
                self.hints = None;
                self.line_hints = None;
                self.flash = None;
                self.on_wheel(delta)
            }
            // Asked a second time, as when a window manager insists, the
            // window closes without asking again.
            Message::CloseRequested
                if matches!(self.asking, Some(Question::Quit | Question::DiscardAll)) =>
            {
                self.exit()
            }
            Message::CloseRequested => self.quit(),
            Message::SystemTheme(mode) => {
                self.system_dark = match mode {
                    iced::theme::Mode::Dark => Some(true),
                    iced::theme::Mode::Light => Some(false),
                    iced::theme::Mode::None => None,
                };
                self.follow_system();
                Task::none()
            }
            Message::Opened(request, path, result) => self.on_opened(request, path, result),
            Message::RenderedSmall(id, page, key, result) => {
                self.on_rendered_small(id, page, key, result)
            }
            Message::Rendered(id, piece, key, asked, result) => {
                self.on_rendered(id, piece, key, asked, result);
                Task::none()
            }
            Message::TextFound(id, pages, result) => self.on_text(id, &pages, result),
            Message::Exported(target, result) => {
                self.notice = match result {
                    Ok(()) => Notice::Info(format!("exported {}", tilde(&target))),
                    Err(error) => Notice::Error(error.to_string()),
                };
                Task::none()
            }
            Message::NotesExported(target, result) => self.on_notes_exported(&target, result),
            Message::ShellRan(command, result) => {
                self.on_shell(&command, result);
                Task::none()
            }
            Message::Edited(id, edit, step, result) => self.on_edited(id, edit, step, result),
            Message::MarkingsFound(id, edition, wanted, result) => {
                self.on_markings(id, edition, wanted, result)
            }
            Message::Saved(id, target, changes, result, after) => {
                self.on_saved(id, target.as_deref(), changes, result, after)
            }
            Message::FieldsFound(id, result) => self.on_fields(id, result),
            Message::OutlineFound(id, result) => self.on_outline(id, result),
            Message::OutlineGuessed(id, result) => self.on_outline_guessed(id, result),
            Message::LinksFound(id, result) => {
                self.on_links(id, result);
                self.links_arrived(id)
            }
            Message::Pointer(pointer) => self.on_pointer(pointer),
            Message::Clicked(click) => self.on_click(click),
            Message::FiguresFound(id, result) => self.on_figures(id, result),
            Message::PictureCopied(result) => self.on_picture_copied(result),
            Message::Measured(id, result) => {
                self.on_measured(id, result);
                Task::none()
            }
            Message::Found(id, number, result) => self.on_found(id, number, result),
            Message::Previewed(id, needle, result) => {
                self.on_previewed(id, needle, result);
                Task::none()
            }
        };
        Task::batch([task, self.render_missing(), self.render_small()])
    }

    fn on_keyboard(&mut self, event: keyboard::Event) -> Task<Message> {
        match event {
            keyboard::Event::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers;
                Task::none()
            }
            keyboard::Event::KeyReleased { .. } => Task::none(),
            keyboard::Event::KeyPressed {
                key,
                modifiers,
                text,
                ..
            } => {
                let Some(key) = translate(&key, modifiers, text.as_deref()) else {
                    return Task::none();
                };
                self.notice = Notice::None;
                if let Some(question) = self.asking.take() {
                    // A yes goes ahead; any other key thinks better of it.
                    let yes =
                        self.keymaps.confirm.lookup(&[key]) == Match::Bound(ConfirmBinding::Yes);
                    match question {
                        Question::Quit | Question::DiscardAll if yes => self.exit(),
                        Question::CloseTab | Question::DiscardTab if yes => self.close_tab_now(),
                        Question::Quit
                        | Question::CloseTab
                        | Question::DiscardTab
                        | Question::DiscardAll => Task::none(),
                    }
                } else if self.info.take().is_some() {
                    // Any key puts it away.
                    Task::none()
                } else if self.field_edit.is_some() {
                    self.on_field_key(key)
                } else if self.flash.is_some() {
                    self.on_flash_key(key)
                } else if let Some(hints) = &mut self.hints {
                    // Before visual mode, which labels the figures in view
                    // to select one.
                    let outcome = hints.feed(key, &self.keymaps.hints);
                    self.on_hint(outcome)
                } else if self.visual.is_some() {
                    self.on_visual_key(key)
                } else if let Some((kind, hints)) = &mut self.line_hints {
                    let kind = *kind;
                    let outcome = hints.feed(key, &self.keymaps.hints);
                    self.on_line_hint(kind, outcome)
                } else if let Some(hints) = &mut self.marking_hints {
                    let outcome = hints.feed(key, &self.keymaps.hints);
                    self.on_marking_hint(outcome);
                    Task::none()
                } else if self.overview().is_some() {
                    self.on_overview_key(key)
                } else if self.sidebar.is_some() {
                    self.on_sidebar_key(key)
                } else if self.help.is_some() {
                    let rows = self.help_rows();
                    if let Some(help) = &mut self.help
                        && !help.feed(key, &self.keymaps.help, rows)
                    {
                        self.help = None;
                    }
                    Task::none()
                } else if self.picker.is_some() {
                    self.on_picker_key(key)
                } else if self.tab_list.is_some() {
                    self.on_tab_list_key(key);
                    Task::none()
                } else if self.match_list.is_some() {
                    self.on_match_list_key(key);
                    Task::none()
                } else if self.prompt.is_some() {
                    self.on_prompt_key(key)
                } else if let Some(verb) = self.awaiting_mark.take() {
                    self.on_mark(verb, key)
                } else {
                    match self.pending.feed(key, &self.keymaps.normal, Counts::Taken) {
                        Fed::Bound(binding, count) => self.act(binding.action(count)),
                        Fed::Command(line, _) => self.run_line(&line),
                        Fed::Waiting | Fed::Unbound(_) => Task::none(),
                    }
                }
            }
        }
    }

    /// Moves through the list of recent documents, or opens one.
    fn on_picker_key(&mut self, key: Key) -> Task<Message> {
        let Some(picker) = &mut self.picker else {
            return Task::none();
        };
        match picker.feed(key, &self.keymaps.recent) {
            Some(Choice::Open(path)) => {
                self.picker = None;
                self.open_in_tab(path)
            }
            Some(Choice::Close) => {
                self.picker = None;
                Task::none()
            }
            None => Task::none(),
        }
    }

    /// Starts selecting whole lines, or characters, at a line picked by
    /// label.
    fn start_visual(&mut self, lines: bool) -> Task<Message> {
        let kind = if lines { Kind::Lines } else { Kind::Characters };
        self.label_lines(kind)
    }

    /// Labels the lines in view, to start selecting text at one. The text
    /// of pages not read before is read first.
    fn label_lines(&mut self, kind: Kind) -> Task<Message> {
        self.pending = Pending::new();
        let Some(document) = self.document() else {
            return Task::none();
        };
        let id = document.id;
        let pages: Vec<u32> = document.reader.visible_pages().collect();
        if self.lines_ready() {
            self.show_line_hints(kind);
            return Task::none();
        }
        // The pictures and figures are labelled too, once found.
        let missing: Vec<u32> = pages
            .iter()
            .copied()
            .filter(|page| !document.figures.contains_key(page))
            .collect();
        let finding = (!missing.is_empty()).then(|| {
            let finding = document.backend.figures(missing);
            Task::perform(finding, move |result| Message::FiguresFound(id, result))
        });
        self.lines_wanted = Some((id, TextFor::Lines(kind)));
        Task::batch([self.read_text(pages), finding.unwrap_or_else(Task::none)])
    }

    /// Whether the text and the figures of the pages in view are known,
    /// for `v` and `V` to label.
    fn lines_ready(&self) -> bool {
        self.document().is_some_and(|document| {
            document.reader.visible_pages().all(|page| {
                document.text.contains_key(&page) && document.figures.contains_key(&page)
            })
        })
    }

    /// Reads the text of those of some pages of the document in view not
    /// read nor being read.
    fn read_text(&mut self, pages: Vec<u32>) -> Task<Message> {
        let Some(document) = self.document_mut() else {
            return Task::none();
        };
        let missing: Vec<u32> = pages
            .into_iter()
            .filter(|page| !document.text.contains_key(page) && !document.reading.contains(page))
            .collect();
        if missing.is_empty() {
            return Task::none();
        }
        document.reading.extend(missing.iter().copied());
        let id = document.id;
        let reading = document.backend.text(missing.clone());
        Task::perform(reading, move |result| {
            Message::TextFound(id, missing, result)
        })
    }

    fn on_text(
        &mut self,
        id: u64,
        pages: &[u32],
        result: Result<backend::PageText, backend::Error>,
    ) -> Task<Message> {
        let Some(document) = document_by_id(&mut self.tabs, id) else {
            return Task::none();
        };
        for page in pages {
            document.reading.remove(page);
        }
        match result {
            Ok(text) => document.text.extend(text),
            Err(error) => {
                self.notice = Notice::Error(error.to_string());
                return Task::none();
            }
        }
        if self.hints.is_some() && self.document().is_some_and(|document| document.id == id) {
            self.label_texts();
        }
        if let Some((wanted, then)) = self.lines_wanted
            && wanted == id
            && self.document().is_some_and(|document| document.id == id)
            && let Some(document) = self.document()
        {
            let read = |page: u32| document.text.contains_key(&page);
            let ready = match then {
                TextFor::Copy(page) => read(page),
                TextFor::Lines(_) => self.lines_ready(),
                TextFor::Flash => document.reader.visible_pages().all(read),
                TextFor::Matches => self.matches_read(),
                TextFor::Paragraph { forward, times } => self.paragraphs_read(forward, times),
            };
            if !ready {
                return Task::none();
            }
            self.lines_wanted = None;
            match then {
                TextFor::Lines(kind) => self.show_line_hints(kind),
                TextFor::Flash => self.flash = Some(crate::flash::Flash::new()),
                TextFor::Copy(page) => return self.copy_page(page),
                TextFor::Matches => self.list_matches(),
                TextFor::Paragraph { forward, times } => self.go_to_paragraph(forward, times),
            }
        }
        Task::none()
    }

    /// Labels the lines that show in the window, and the sentences that
    /// start partway along them, in reading order.
    fn show_line_hints(&mut self, kind: Kind) {
        let Some(document) = self.document() else {
            return;
        };
        let mut spots = Vec::new();
        let mut sentences: Option<(u32, Vec<(usize, usize)>)> = None;
        for (page, index) in self.lines_in_view() {
            if sentences.as_ref().is_none_or(|(known, _)| *known != page) {
                let page_lines = document
                    .text
                    .get(&page)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                sentences = Some((page, visual::sentence_starts(page_lines)));
            }
            spots.push((page, Start::Text(Spot::line_start(page, index))));
            let starts = sentences.as_ref().map(|(_, starts)| starts.as_slice());
            spots.extend(
                starts
                    .unwrap_or_default()
                    .iter()
                    .filter(|(row, _)| *row == index)
                    .map(|&(_, place)| {
                        let spot = Spot {
                            page,
                            line: index,
                            index: place,
                        };
                        (page, Start::Text(spot))
                    }),
            );
        }
        // The pictures and figures in view, each among the lines by where
        // its top is on its page.
        let (width, height) = (self.area.width, self.area.height);
        let reader = &document.reader;
        for page in reader.visible_pages() {
            let figures = document
                .figures
                .get(&page)
                .map(Vec::as_slice)
                .unwrap_or_default();
            spots.extend(
                figures
                    .iter()
                    .filter(|&&area| {
                        reader
                            .area_on_screen(page, area)
                            .is_some_and(|shown| shows_in(shown, width, height))
                    })
                    .map(|&area| (page, Start::Figure(area))),
            );
        }
        let top = |start: &Start| match *start {
            Start::Text(spot) => {
                visual::character(&document.text, spot).map_or(0.0, |area| area.top)
            }
            Start::Figure(area) => area.top,
        };
        // Stable, so that a line's sentences keep their order.
        spots.sort_by(|(page, one), (other_page, other)| {
            page.cmp(other_page)
                .then_with(|| top(one).total_cmp(&top(other)))
        });
        match Hints::new(spots, &self.hint_chars) {
            Some(mut hints) => {
                if let Some(document) = self.document() {
                    hints.set_texts(|page, start| match *start {
                        Start::Text(spot) => line_from(&document.text, page, spot),
                        Start::Figure(area) => document
                            .text
                            .get(&page)
                            .map(|lines| links::text_within(lines, area))
                            .unwrap_or_default(),
                    });
                }
                self.line_hints = Some((kind, hints));
            }
            None => self.notice = Notice::Info("no text or figures in view".to_owned()),
        }
    }

    /// The lines of text that show in the window, each as its page and its
    /// place on the page, in reading order.
    fn lines_in_view(&self) -> Vec<(u32, usize)> {
        let Some(document) = self.document() else {
            return Vec::new();
        };
        let (width, height) = (self.area.width, self.area.height);
        let reader = &document.reader;
        let mut lines: Vec<(Rect, u32, usize)> = Vec::new();
        for page in reader.visible_pages() {
            for (index, line) in document.text.get(&page).into_iter().flatten().enumerate() {
                let Some(first) = line.chars.first() else {
                    continue;
                };
                let area = line.chars.iter().fold(first.area, |area, character| Rect {
                    left: area.left.min(character.area.left),
                    top: area.top.min(character.area.top),
                    right: area.right.max(character.area.right),
                    bottom: area.bottom.max(character.area.bottom),
                });
                let shows = reader
                    .area_on_screen(page, area)
                    .is_some_and(|area| shows_in(area, width, height));
                if shows {
                    lines.push((area, page, index));
                }
            }
        }
        lines.sort_by(|(area, page, _), (other_area, other_page, _)| {
            page.cmp(other_page)
                .then(area.top.total_cmp(&other_area.top))
                .then(area.left.total_cmp(&other_area.left))
        });
        lines
            .into_iter()
            .map(|(_, page, index)| (page, index))
            .collect()
    }

    /// Acts on a key typed while the lines are labelled.
    fn on_line_hint(&mut self, kind: Kind, outcome: Outcome<Start>) -> Task<Message> {
        match outcome {
            Outcome::Wait => Task::none(),
            Outcome::Cancel => {
                self.line_hints = None;
                Task::none()
            }
            Outcome::NoMatch => {
                self.line_hints = None;
                self.notice = Notice::Error("no such line".to_owned());
                Task::none()
            }
            Outcome::Figures => {
                self.line_hints = None;
                self.label_links(LinkGoal::SelectFigure)
            }
            Outcome::Picked(hint) => {
                self.line_hints = None;
                let spot = match hint.item {
                    Start::Text(spot) => spot,
                    Start::Figure(area) => return self.select_figure(hint.page, area),
                };
                let mut visual = Visual::new(kind, spot);
                // A selection of lines starts with the cursor at the end of
                // the line, where it stays as it goes up and down.
                if kind == Kind::Lines
                    && let Some(document) = self.document()
                {
                    visual.stick_to_line_end(&document.text);
                }
                self.visual = Some(visual);
                // Known, so that the bottom line can show the note at the
                // cursor.
                let markings = self.with_markings(Wanted::Refresh);
                Task::batch([self.follow_cursor(), markings])
            }
        }
    }

    /// Leaves visual mode, keeping the selection for `gv` to select again.
    fn leave_visual(&mut self) {
        let Some(visual) = self.visual.take() else {
            return;
        };
        if let Some(document) = self.document() {
            self.last_selection = Some((document.id, visual));
        }
    }

    /// Selects the last selection again, if it was made in the document in
    /// view.
    fn select_again(&mut self) -> Task<Message> {
        let id = self.document().map(|document| document.id);
        match &self.last_selection {
            Some((made_in, last)) if Some(*made_in) == id => {
                self.visual = Some(last.again());
                self.follow_cursor()
            }
            _ => {
                self.notice = Notice::Error("no selection to select again".to_owned());
                Task::none()
            }
        }
    }

    /// Moves the selection, copies it, or leaves visual mode.
    fn on_visual_key(&mut self, key: Key) -> Task<Message> {
        let (Some(visual), Some(document)) = (
            &mut self.visual,
            self.tabs
                .get(self.current)
                .and_then(|tab| tab.document.as_ref()),
        ) else {
            self.leave_visual();
            return Task::none();
        };
        match visual.feed(key, &self.keymaps.visual, &document.text) {
            visual::Outcome::Stay => self.follow_cursor(),
            visual::Outcome::Leave => {
                self.leave_visual();
                Task::none()
            }
            visual::Outcome::Flash => self.start_flash(),
            visual::Outcome::Figure => self.label_links(LinkGoal::SelectFigure),
            visual::Outcome::CopyPicture(page, area) => {
                self.leave_visual();
                self.copy_picture(page, area)
            }
            visual::Outcome::Mark(kind, areas) => {
                self.leave_visual();
                self.highlight(kind, areas)
            }
            visual::Outcome::Unmark(areas) => {
                self.leave_visual();
                self.with_markings(Wanted::DeleteIn(areas))
            }
            visual::Outcome::Note(page, area) => {
                self.leave_visual();
                self.ask_for_note(page, area);
                Task::none()
            }
            visual::Outcome::ChangeNote(page, area) => {
                self.leave_visual();
                self.with_markings(Wanted::ChangeAt(page, area))
            }
            visual::Outcome::Search {
                text,
                forward,
                whole_word,
            } => {
                self.leave_visual();
                self.search_for(&text, forward, whole_word)
            }
            visual::Outcome::Copy(text) => {
                self.leave_visual();
                let count = text.chars().count();
                self.notice = Notice::Info(format!(
                    "copied {count} character{}",
                    if count == 1 { "" } else { "s" }
                ));
                iced::clipboard::write(text)
            }
        }
    }

    /// Highlights text in the file of the document in view, a line's area
    /// at a time.
    fn highlight(&mut self, kind: MarkupKind, areas: Vec<(u32, Rect)>) -> Task<Message> {
        let colour = self.markup_colours.of(kind);
        let Some(document) = self.document() else {
            return Task::none();
        };
        let mut pages: Vec<(u32, Vec<Rect>)> = Vec::new();
        for (page, area) in areas {
            match pages.last_mut() {
                Some((last, lines)) if *last == page => lines.push(area),
                _ => pages.push((page, vec![area])),
            }
        }
        if pages.is_empty() {
            return Task::none();
        }
        let id = document.id;
        let markup = Markup {
            kind,
            pages,
            colour,
            note: None,
        };
        self.notice = Notice::Info("marking".to_owned());
        self.start_edit(
            id,
            Edit::Marked {
                markup,
                annotations: Vec::new(),
            },
            Step::Do,
        )
    }

    /// Says that a document changed, and saves it if that is wanted.
    fn changed(&mut self, id: u64, done: &str) -> Task<Message> {
        if self.care.autosave {
            self.notice = Notice::Info(format!("{done}; saving"));
            return self.save(id, None, AfterSave::Nothing);
        }
        self.notice = Notice::Info(format!("{done}; :w saves it into the file"));
        Task::none()
    }

    /// Saves the changes to a document, into its own file or as a new file,
    /// then does what follows.
    fn save(&mut self, id: u64, target: Option<PathBuf>, after: AfterSave) -> Task<Message> {
        let Some(document) = document_by_id(&mut self.tabs, id) else {
            return Task::none();
        };
        let changes = document.undo.len();
        let saving = document.backend.save(target.clone());
        Task::perform(saving, move |result| {
            Message::Saved(id, target, changes, result, after)
        })
    }

    fn on_saved(
        &mut self,
        id: u64,
        target: Option<&Path>,
        changes: usize,
        result: Result<(), backend::Error>,
        after: AfterSave,
    ) -> Task<Message> {
        let Some(document) = document_by_id(&mut self.tabs, id) else {
            return Task::none();
        };
        if let Err(error) = result {
            self.notice = Notice::Error(error.to_string());
            // Quitting would lose what failed to be saved.
            self.quitting_after = None;
            return Task::none();
        }
        let written = if let Some(path) = target {
            tilde(path)
        } else {
            document.saved = Some(changes);
            tilde(&document.path)
        };
        self.notice = Notice::Info(format!("saved {written}"));
        match after {
            AfterSave::Nothing => Task::none(),
            AfterSave::Close => self.close_document(id),
            AfterSave::Quit => {
                let left = self.quitting_after.map(|left| left.saturating_sub(1));
                self.quitting_after = left;
                if left == Some(0) {
                    return self.exit();
                }
                Task::none()
            }
        }
    }

    /// Saves the document in view, for `:w`: into its own file, or as a new
    /// file that must not exist already unless forced.
    fn write(&mut self, target: Option<PathBuf>, force: bool) -> Task<Message> {
        let Some(document) = self.document() else {
            return Task::none();
        };
        let id = document.id;
        // A target that is the document's own file is a save into it.
        let target = target.filter(|target| {
            std::fs::canonicalize(target).map_or(true, |real| real != document.path)
        });
        if let Some(target) = &target
            && target.exists()
            && !force
        {
            self.notice = Notice::Error(format!(
                "{} exists: :w! {} overwrites it",
                tilde(target),
                target.display()
            ));
            return Task::none();
        }
        self.notice = Notice::Info("saving".to_owned());
        self.save(id, target, AfterSave::Nothing)
    }

    /// Saves the document in view if it has changes, then closes its tab,
    /// for `:wq`.
    fn write_and_close(&mut self) -> Task<Message> {
        let Some(document) = self.document() else {
            return self.close_tab();
        };
        if !document.modified() {
            return self.close_tab_now();
        }
        let id = document.id;
        self.save(id, None, AfterSave::Close)
    }

    /// Saves every document with changes not saved, then does what follows.
    fn write_all(&mut self, after: AfterSave) -> Task<Message> {
        let ids: Vec<u64> = self
            .tabs
            .iter()
            .filter_map(|tab| tab.document.as_ref())
            .filter(|document| document.modified())
            .map(|document| document.id)
            .collect();
        if after == AfterSave::Quit {
            if ids.is_empty() {
                return self.exit();
            }
            self.quitting_after = Some(ids.len());
        }
        if ids.is_empty() {
            self.notice = Notice::Info("nothing to save".to_owned());
            return Task::none();
        }
        let tasks: Vec<_> = ids
            .into_iter()
            .map(|id| self.save(id, None, after))
            .collect();
        Task::batch(tasks)
    }

    /// Closes the tab of a document, wherever it is, without asking.
    fn close_document(&mut self, id: u64) -> Task<Message> {
        let Some(index) = self.tabs.iter().position(|tab| {
            tab.document
                .as_ref()
                .is_some_and(|document| document.id == id)
        }) else {
            return Task::none();
        };
        if index == self.current {
            return self.close_tab_now();
        }
        if let Some(document) = self.tabs.get_mut(index).and_then(|tab| tab.document.take()) {
            self.remember(&document);
        }
        self.remove_tab(index);
        Task::none()
    }

    /// Keeps the cursor in view, and reads the pages it may move into next.
    fn follow_cursor(&mut self) -> Task<Message> {
        let Some(cursor) = self.visual.as_ref().map(Visual::cursor) else {
            return Task::none();
        };
        let Some(document) = self.document_mut() else {
            return Task::none();
        };
        if let Some(area) = visual::character(&document.text, cursor) {
            document.reader.reveal(cursor.page, area);
        }
        let neighbours = self
            .visual
            .as_ref()
            .map(|visual| {
                visual.neighbours(
                    self.document()
                        .map_or(0, |document| document.reader.page_count()),
                )
            })
            .unwrap_or_default();
        self.read_text(neighbours)
    }

    /// Shows the table of contents in the sidebar, reading it first the
    /// first time.
    fn show_outline(&mut self) -> Task<Message> {
        self.pending = Pending::new();
        let Some(document) = self.document() else {
            return Task::none();
        };
        if document.chapters == Contents::Guessing {
            self.notice = Notice::Info("still guessing the table of contents".to_owned());
            return Task::none();
        }
        if let Contents::Read(chapters) = &document.chapters {
            let page = document.reader.current_page();
            self.sidebar = Outline::new(chapters, page).map(Sidebar::Outline);
            if self.sidebar.is_none() {
                self.notice = Notice::Info("this document has no table of contents".to_owned());
            }
            return Task::none();
        }
        let id = document.id;
        let reading = document.backend.outline();
        Task::perform(reading, move |result| Message::OutlineFound(id, result))
    }

    /// Keeps a document's table of contents, once read. A document without
    /// one has one guessed from its text.
    fn on_outline(
        &mut self,
        id: u64,
        result: Result<Vec<backend::Chapter>, backend::Error>,
    ) -> Task<Message> {
        let Some(document) = document_by_id(&mut self.tabs, id) else {
            return Task::none();
        };
        match result {
            Ok(chapters) if chapters.is_empty() => {
                document.chapters = Contents::Guessing;
                self.notice = Notice::Info(
                    "no table of contents in the file: guessing one from its text".to_owned(),
                );
                let guessing = document.backend.guess_outline();
                return Task::perform(guessing, move |result| Message::OutlineGuessed(id, result));
            }
            Ok(chapters) => document.chapters = Contents::Read(chapters),
            Err(error) => {
                self.notice = Notice::Error(error.to_string());
                return Task::none();
            }
        }
        self.outline_read(id)
    }

    /// Keeps the table of contents guessed for a document.
    fn on_outline_guessed(
        &mut self,
        id: u64,
        result: Result<Vec<backend::Chapter>, backend::Error>,
    ) -> Task<Message> {
        let Some(document) = document_by_id(&mut self.tabs, id) else {
            return Task::none();
        };
        let chapters = result.unwrap_or_default();
        let found = !chapters.is_empty();
        document.chapters = Contents::Read(chapters);
        if !found {
            self.chapter_wanted = None;
            self.notice = Notice::Info(
                "this document has no table of contents, and none could be guessed from its text"
                    .to_owned(),
            );
            return Task::none();
        }
        let task = self.outline_read(id);
        if matches!(self.notice, Notice::Info(_)) && self.sidebar.is_some() {
            self.notice =
                Notice::Info("this table of contents is guessed from the text".to_owned());
        }
        task
    }

    /// Goes on with what the table of contents was read for, if the
    /// document is still the one in view.
    fn outline_read(&mut self, id: u64) -> Task<Message> {
        if self.document().is_none_or(|document| document.id != id) {
            return Task::none();
        }
        match self.chapter_wanted.take() {
            Some((forward, times)) => self.step_chapter(forward, times),
            None => self.show_outline(),
        }
    }

    /// Goes to the mark a document was opened to go to, if it was. Answers
    /// with the place again when the view is still to be restored, after
    /// its margins are measured, which would move away from it.
    fn arrive(&mut self, path: &Path, reader: &mut Reader, returning: bool) -> Option<Place> {
        let (_, place) = self.arriving.take_if(|(to, _)| to == path)?;
        reader.go_to_place(place);
        returning.then_some(place)
    }

    /// The marks a to z of a document, from the history.
    fn load_marks(&self, path: &Path, notice: &mut Notice) -> HashMap<char, Place> {
        match self.history.as_ref().map(|history| history.marks(path)) {
            Some(Ok(marks)) => marks
                .into_iter()
                .filter(|(name, _)| name.is_ascii_lowercase())
                .collect(),
            Some(Err(error)) => {
                *notice = Notice::Error(error.to_string());
                HashMap::new()
            }
            None => HashMap::new(),
        }
    }

    /// Goes back through the places jumped from, or forward again, a number
    /// of times.
    fn step_jumps(&mut self, back: bool, times: u32) {
        let Some(document) = current_document(&mut self.tabs, self.current) else {
            return;
        };
        let here = document.reader.place();
        let place = if back {
            document.jumps.back(here, times)
        } else {
            document.jumps.forward(times)
        };
        match place {
            Some(place) => document.reader.go_to_place(place),
            None if back => self.notice = Notice::Error("no earlier jump".to_owned()),
            None => self.notice = Notice::Error("no later jump".to_owned()),
        }
    }

    /// Takes the letter after `m`, or after `` ` ``. Any key that is not a
    /// character gives up.
    fn on_mark(&mut self, verb: MarkVerb, key: Key) -> Task<Message> {
        let Key::Char(name) = key else {
            return Task::none();
        };
        match verb {
            MarkVerb::Set => {
                self.set_mark(name);
                Task::none()
            }
            MarkVerb::Go => self.go_to_mark(name),
        }
    }

    /// Marks the place in view with a letter: a to z for this document, A
    /// to Z for any.
    fn set_mark(&mut self, name: char) {
        if !name.is_ascii_alphabetic() {
            self.notice = Notice::Error(format!(
                "not a mark: {name}; a to z mark this document, A to Z any"
            ));
            return;
        }
        let Some(document) = self.document_mut() else {
            return;
        };
        let place = document.reader.place();
        let path = document.path.clone();
        if name.is_ascii_lowercase() {
            document.marks.insert(name, place);
        } else {
            self.global_marks.insert(name, (path.clone(), place));
        }
        let saved = self
            .history
            .as_ref()
            .map(|history| history.set_mark(&path, name, place));
        self.notice = match saved {
            Some(Err(error)) => Notice::Error(error.to_string()),
            _ => Notice::Info(format!(
                "mark {name} set on page {}",
                place.page.saturating_add(1)
            )),
        };
    }

    /// Goes to a mark: in this document, in whichever has it for A to Z,
    /// or, for `` ` `` and `'`, where the last jump left from.
    fn go_to_mark(&mut self, name: char) -> Task<Message> {
        if name.is_ascii_uppercase() {
            return self.go_to_global_mark(name);
        }
        let Some(document) = self.document_mut() else {
            return Task::none();
        };
        let back = matches!(name, '`' | '\'');
        let place = if back {
            document.jumps.before()
        } else {
            document.marks.get(&name).copied()
        };
        match place {
            Some(place) => {
                document.jumps.record(document.reader.place());
                document.reader.go_to_place(place);
            }
            None if back => self.notice = Notice::Error("no jump to go back to".to_owned()),
            None => self.notice = Notice::Error(format!("mark {name} is not set")),
        }
        Task::none()
    }

    /// Goes to a mark A to Z, opening its document if need be.
    fn go_to_global_mark(&mut self, name: char) -> Task<Message> {
        let mark = match self.global_marks.get(&name) {
            Some(mark) => Some(mark.clone()),
            None => match self
                .history
                .as_ref()
                .map(|history| history.global_mark(name))
            {
                Some(Ok(mark)) => mark,
                Some(Err(error)) => {
                    self.notice = Notice::Error(error.to_string());
                    return Task::none();
                }
                None => None,
            },
        };
        let Some((path, place)) = mark else {
            self.notice = Notice::Error(format!("mark {name} is not set"));
            return Task::none();
        };
        if let Some(document) = self.document_mut() {
            document.jumps.record(document.reader.place());
        }
        let task = self.open_in_tab(path.clone());
        // Open already, it is in view now; otherwise it goes there once
        // it has opened.
        match self.document_mut() {
            Some(document) if document.path == path => document.reader.go_to_place(place),
            _ => self.arriving = Some((path, place)),
        }
        task
    }

    /// Says which marks are set: this document's, and A to Z.
    fn list_marks(&mut self) {
        let mut listed: Vec<String> = Vec::new();
        if let Some(document) = self.document() {
            let mut marks: Vec<_> = document.marks.iter().collect();
            marks.sort_by_key(|(name, _)| **name);
            listed.extend(
                marks
                    .into_iter()
                    .map(|(name, place)| format!("{name} p{}", place.page.saturating_add(1))),
            );
        }
        let mut global: Vec<(char, PathBuf)> = self
            .global_marks
            .iter()
            .map(|(name, (path, _))| (*name, path.clone()))
            .collect();
        if let Some(Ok(saved)) = self.history.as_ref().map(History::global_marks) {
            for (name, path) in saved {
                if !global.iter().any(|(known, _)| *known == name) {
                    global.push((name, path));
                }
            }
        }
        global.sort();
        listed.extend(global.into_iter().map(|(name, path)| {
            let file = path
                .file_name()
                .map_or_else(|| tilde(&path), |file| file.to_string_lossy().into_owned());
            format!("{name} {file}")
        }));
        self.notice = Notice::Info(if listed.is_empty() {
            "no marks".to_owned()
        } else {
            format!("marks: {}", listed.join("  "))
        });
    }

    /// Takes marks away: these letters, or all of this document's a to z.
    fn delete_marks(&mut self, names: Option<Vec<char>>) {
        let Some(document) = current_document(&mut self.tabs, self.current) else {
            return;
        };
        let names = names.unwrap_or_else(|| document.marks.keys().copied().collect());
        let path = document.path.clone();
        for name in &names {
            document.marks.remove(name);
            self.global_marks.remove(name);
        }
        if let Some(Err(error)) = self
            .history
            .as_ref()
            .map(|history| history.delete_marks(&path, &names))
        {
            self.notice = Notice::Error(error.to_string());
        }
    }

    /// Moves through the table of contents, or goes to a chapter; or
    /// through the markings.
    fn on_sidebar_key(&mut self, key: Key) -> Task<Message> {
        let rows = self.sidebar_rows();
        let sidebar = match &mut self.sidebar {
            Some(Sidebar::Outline(sidebar)) => sidebar,
            Some(Sidebar::Markings(list)) => {
                let outcome = list.feed(key, &self.keymaps.markings, rows);
                return self.on_marking_list(outcome);
            }
            None => return Task::none(),
        };
        let outcome = sidebar.feed(key, &self.keymaps.outline, rows);
        self.on_outline_outcome(outcome);
        Task::none()
    }

    /// Does what a key or a click in the table of contents comes to.
    fn on_outline_outcome(&mut self, outcome: outline::Outcome) {
        match outcome {
            outline::Outcome::Stay => {}
            outline::Outcome::Close => self.sidebar = None,
            outline::Outcome::Go(page, top) => {
                self.sidebar = None;
                if let Some(document) = self.document_mut() {
                    document.jumps.record(document.reader.place());
                    document.reader.go_to_spot(page, top);
                }
            }
        }
    }

    /// How many entries of a list in the middle of the window fit in it,
    /// below its heading.
    fn list_rows(&self) -> usize {
        // The room left by the margins (24 above and below), the frame (8)
        // and the heading (16), and the height of a row: its type, its
        // padding and the gap between.
        let room = self.area.height - 96.0;
        let row = LIST_TEXT_SIZE.mul_add(1.3, 7.0);
        usize::try_from(num::round((room / row).floor()))
            .unwrap_or(1)
            .max(1)
    }

    /// How many entries of the table of contents fit in the window.
    fn sidebar_rows(&self) -> usize {
        // Room is kept for the heading and the line at the foot.
        let rows = num::round(((self.area.height - 16.0) / HELP_ROW).floor() - 2.0);
        usize::try_from(rows).unwrap_or(1).max(1)
    }

    /// Shows the list of recent documents, the cheat sheet, or what the
    /// document says about itself.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "the other actions are not of this kind"
    )]
    fn show_panel(&mut self, action: Action) {
        match action {
            Action::ShowRecent => self.show_recent(),
            Action::ShowHelp => self.show_help(),
            Action::ShowInfo => self.show_info(),
            Action::ShowTabs => self.show_tab_list(),
            _ => {}
        }
    }

    /// Shows the cheat sheet for the bindings in force.
    fn show_help(&mut self) {
        self.pending = Pending::new();
        self.picker = None;
        self.help = Some(Help::new(&self.keymaps));
    }

    /// How many lines of the cheat sheet fit in the window.
    fn help_rows(&self) -> usize {
        let rows = num::round(((self.area.height - HELP_CHROME) / HELP_ROW).floor());
        usize::try_from(rows).unwrap_or(1).max(1)
    }

    /// Shows the list of recent documents, or says there are none.
    fn show_recent(&mut self) {
        self.pending = Pending::new();
        self.picker = Picker::new(self.recent_entries());
        if self.picker.is_none() && matches!(self.notice, Notice::None) {
            self.notice = Notice::Info("no recent documents".to_owned());
        }
    }

    /// The recent documents, as the list shows them.
    fn recent_entries(&mut self) -> Vec<Entry<PathBuf>> {
        self.recent_documents()
            .into_iter()
            .map(|path| Entry {
                text: tilde(&path),
                value: path,
            })
            .collect()
    }

    /// The documents read lately that still exist, newest first, leaving
    /// out the one open now.
    fn recent_documents(&mut self) -> Vec<PathBuf> {
        let Some(history) = &self.history else {
            return Vec::new();
        };
        let paths = match history.recent() {
            Ok(paths) => paths,
            Err(error) => {
                self.notice = Notice::Error(error.to_string());
                return Vec::new();
            }
        };
        let open = self.document().map(|document| &document.path);
        paths
            .into_iter()
            .filter(|path| Some(path) != open && path.is_file())
            .take(picker::SHOWN)
            .collect()
    }

    /// Edits the prompt, or runs it once enter is pressed.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "the other keys do nothing here"
    )]
    fn on_prompt_key(&mut self, key: Key) -> Task<Message> {
        let Some((prompt, mut line)) = self.prompt.take() else {
            return Task::none();
        };
        let completing = self.completing.take();
        // Any key but up and down ends a walk through the earlier lines.
        let recall = self.recall.take();
        let before = line.clone();
        match self
            .prompt_pending
            .feed(key, &self.keymaps.prompt, Counts::NotTaken)
        {
            Fed::Bound(binding @ (PromptBinding::Older | PromptBinding::Newer), _)
                if matches!(
                    prompt,
                    Prompt::Command | Prompt::SearchForward | Prompt::SearchBackward
                ) =>
            {
                let lines = if prompt == Prompt::Command {
                    &self.typed_commands
                } else {
                    &self.typed_searches
                };
                let mut recall = recall.unwrap_or_else(|| Recall::new(line.clone()));
                let found = if binding == PromptBinding::Older {
                    recall.older(lines)
                } else {
                    recall.newer(lines)
                };
                self.recall = Some(recall);
                let line = found.unwrap_or(line);
                self.completing = (prompt == Prompt::Command)
                    .then(|| narrowed(&line))
                    .flatten();
                self.prompt = Some((prompt, line));
                return self.preview_search();
            }
            Fed::Bound(
                binding @ (PromptBinding::Complete | PromptBinding::CompletePrevious),
                _,
            ) if prompt == Prompt::Command => {
                let forward = binding == PromptBinding::Complete;
                // A word completed whole, what may follow it is offered.
                self.completing =
                    complete_line(&mut line, completing, forward).or_else(|| narrowed(&line));
                self.prompt = Some((prompt, line));
                return Task::none();
            }
            Fed::Bound(PromptBinding::Submit, _) => {
                self.preview = None;
                self.remember_typed(prompt, &line);
                return self.submit(prompt, &line);
            }
            Fed::Bound(PromptBinding::Paste, _) => {
                self.completing = completing;
                self.prompt = Some((prompt, line));
                return iced::clipboard::read().map(Message::Pasted);
            }
            Fed::Bound(PromptBinding::Cancel, _) => {
                self.preview = None;
                return self.left_prompt(prompt);
            }
            Fed::Bound(PromptBinding::RubOut, _) => {
                // Rubbing out the sigil itself leaves the prompt, as in vi.
                if line.pop().is_none() {
                    return self.left_prompt(prompt);
                }
            }
            Fed::Bound(PromptBinding::ClearLine, _) => line.clear(),
            Fed::Bound(PromptBinding::RubOutWord, _) => {
                rub_out_word(&mut line);
            }
            // Keys bound to nothing type themselves.
            Fed::Unbound(keys) => {
                for key in keys {
                    match key {
                        Key::Char(character) => line.push(character),
                        Key::ShiftSpace => line.push(' '),
                        _ => {}
                    }
                }
            }
            Fed::Bound(
                PromptBinding::Complete
                | PromptBinding::CompletePrevious
                | PromptBinding::Older
                | PromptBinding::Newer,
                _,
            )
            | Fed::Command(..)
            | Fed::Waiting => {}
        }
        // The list of commands follows what is typed, while anything fits.
        let changed = line != before;
        self.completing = if changed {
            (prompt == Prompt::Command)
                .then(|| narrowed(&line))
                .flatten()
        } else {
            completing
        };
        self.prompt = Some((prompt, line));
        if changed {
            return self.preview_search();
        }
        Task::none()
    }

    /// The hint over the command line: what the command picked in the
    /// list does, or else the one being typed; with nothing typed, the
    /// keys that help.
    fn command_hint(&self, line: &str) -> String {
        let picked = self.completing.as_ref().and_then(|completing| {
            // Only a name in the list is a command; past it, the list
            // holds what follows the command, which the command's own
            // hint covers.
            let on_name = line.get(..completing.start)?.trim().is_empty();
            let index = completing.selected?;
            on_name.then(|| completing.candidates.get(index)).flatten()
        });
        let name = picked.map_or_else(
            || line.split_whitespace().next().unwrap_or_default(),
            |candidate| candidate.text.as_str(),
        );
        if let Some(what) = crate::command::description(name) {
            return format!("{name}: {what}");
        }
        if let Some(binding) = <input::Binding as keymap::Bindable>::named(name) {
            return format!("{name}: {}", keymap::Bindable::description(binding));
        }
        if !name.is_empty() && name.chars().all(|character| character.is_ascii_digit()) {
            return format!("go to page {name}");
        }
        let key = |binding| self.keymaps.prompt.first(binding);
        format!(
            "{} completes  {} / {} earlier commands  {} runs  {} leaves",
            key(PromptBinding::Complete),
            key(PromptBinding::Older),
            key(PromptBinding::Newer),
            key(PromptBinding::Submit),
            key(PromptBinding::Cancel),
        )
    }

    /// What can be done next in visual mode, each with its key: `y copy
    /// H highlight ...`. Taking markings away and changing a note are
    /// offered where there is a marking. With only a cursor, what is
    /// offered is starting a selection, jumping again, and notes.
    fn visual_actions(&self) -> String {
        use visual::Binding as B;
        if self.visual.as_ref().and_then(Visual::figure).is_some() {
            return self.listed_actions(&[
                (B::Yank, "copy picture"),
                (B::Highlight, "highlight"),
                (B::Underline, "underline"),
                (B::StrikeOut, "strike out"),
                (B::Squiggly, "squiggle"),
                (B::Note, "note"),
                (B::Figure, "another"),
                (B::Leave, "leave"),
            ]);
        }
        let selecting = self.visual.as_ref().is_none_or(Visual::selecting);
        let mut actions = if selecting {
            vec![
                (B::Yank, "copy"),
                (B::Highlight, "highlight"),
                (B::Underline, "underline"),
                (B::StrikeOut, "strike out"),
                (B::Squiggly, "squiggle"),
                (B::Note, "note"),
            ]
        } else {
            vec![
                (B::Characters, "select"),
                (B::Lines, "select lines"),
                (B::Flash, "jump"),
                (B::Note, "note"),
            ]
        };
        if selecting && self.selection_marked() {
            actions.push((B::Unmark, "unmark"));
        }
        if self.marking_at_cursor().is_some() {
            actions.push((B::ChangeNote, "change note"));
        }
        if selecting {
            actions.push((B::OtherEnd, "other end"));
        }
        actions.push((B::Leave, "leave"));
        self.listed_actions(&actions)
    }

    /// Visual mode's actions, each with its first key: `y copy  H
    /// highlight`. Those with no key are left out.
    fn listed_actions(&self, actions: &[(visual::Binding, &str)]) -> String {
        let keymap = &self.keymaps.visual;
        actions
            .iter()
            .filter_map(|&(binding, what)| {
                let key = keymap.first(binding);
                (key != "-").then(|| format!("{key} {what}"))
            })
            .collect::<Vec<_>>()
            .join("  ")
    }

    /// Puts text from the clipboard at the end of the line being typed, on
    /// one line: each run of line breaks becomes a space.
    fn paste(&mut self, text: &str) {
        if self.paste_into_field(text) {
            return;
        }
        let Some((_, line)) = &mut self.prompt else {
            return;
        };
        let before = line.len();
        append_pasted(line, text);
        if line.len() != before {
            self.completing = narrowed(line);
        }
    }

    /// Reads the lines typed at the prompts before, from the history.
    fn load_typed(&mut self) {
        let Some(history) = &self.history else {
            return;
        };
        match (history.typed("command"), history.typed("search")) {
            (Ok(commands), Ok(searches)) => {
                self.typed_commands = Lines::new(commands);
                self.typed_searches = Lines::new(searches);
            }
            (Err(error), _) | (_, Err(error)) => {
                self.notice = Notice::Error(error.to_string());
            }
        }
    }

    /// Remembers a line typed at a prompt, for up to recall; never a
    /// password.
    fn remember_typed(&mut self, prompt: Prompt, line: &str) {
        let (name, lines) = match prompt {
            Prompt::Command => ("command", &mut self.typed_commands),
            Prompt::SearchForward | Prompt::SearchBackward => ("search", &mut self.typed_searches),
            Prompt::Password => return,
        };
        lines.add(line);
        if line.trim().is_empty() {
            return;
        }
        if let Some(history) = &self.history
            && let Err(error) = history.add_typed(name, line)
        {
            self.notice = Notice::Error(error.to_string());
        }
    }

    /// Runs what was typed into a prompt.
    fn submit(&mut self, prompt: Prompt, line: &str) -> Task<Message> {
        match prompt {
            Prompt::Command => {
                let task = self.run_line(line);
                self.note_at = None;
                self.note_editing = None;
                task
            }
            Prompt::SearchForward => self.search(line, true),
            Prompt::SearchBackward => self.search(line, false),
            Prompt::Password => self.unlock(line.to_owned()),
        }
    }

    fn run_command(&mut self, command: Command) -> Task<Message> {
        match command {
            Command::Quit => return self.close_tab(),
            Command::QuitAll => return self.quit(),
            Command::ForceQuit => return self.close_tab_now(),
            Command::ForceQuitAll => return self.exit(),
            Command::Write { target, force } => return self.write(target, force),
            Command::WriteQuit => return self.write_and_close(),
            Command::WriteAll => return self.write_all(AfterSave::Nothing),
            Command::WriteQuitAll => return self.write_all(AfterSave::Quit),
            Command::Open(path) | Command::TabOpen(Some(path)) => return self.open_in_tab(path),
            Command::Recent => self.show_recent(),
            Command::Source(path) => self.source(path.as_deref()),
            Command::Marks => self.list_marks(),
            Command::DeleteMarks(names) => self.delete_marks(names),
            Command::Version => self.notice = Notice::Info(crate::ABOUT.to_owned()),
            Command::Info => self.show_info(),
            Command::Note(text) => return self.add_note(text),
            Command::Shell(line) => return self.shell(line),
            Command::Export { target, force } => return self.export(target, force),
            Command::PathRule(rule) => self.path_rules.push(rule),
            Command::ShowTheme => {
                let theme = self.current_theme().name();
                self.notice = Notice::Info(if self.theme.is_some() {
                    format!("theme {theme}")
                } else {
                    format!("theme {theme}, following the system (auto)")
                });
            }
            Command::Help(topic) => {
                self.show_help();
                let rows = self.help_rows();
                if let Some(topic) = topic
                    && let Some(help) = &mut self.help
                    && !help.go_to(&topic, rows)
                {
                    self.notice = Notice::Error(format!("no help for {topic}"));
                }
            }
            Command::Man(section) => return self.open_manual(section),
            Command::Apropos(word) => {
                self.pending = Pending::new();
                self.picker = None;
                self.help = Help::matching(&self.keymaps, &word);
                if self.help.is_none() {
                    self.notice = Notice::Error(format!("nothing mentions {word}"));
                }
            }
            Command::TabOpen(None) => {
                self.tabs.push(Tab::default());
                self.go_to_tab(self.tabs.len().saturating_sub(1));
                self.show_recent();
            }
            Command::TabClose => {
                if self.tabs.len() > 1 {
                    return self.close_tab();
                }
                self.notice = Notice::Error("cannot close the last tab".to_owned());
            }
            Command::TabNext(Some(tab)) => self.go_to_tab(index(tab)),
            Command::TabNext(None) => self.step_tab(1),
            Command::TabPrevious => self.step_tab(-1),
            Command::TabOnly { force } => self.only_tab(force),
            Command::TabMove(place) => self.move_tab(place),
            Command::Goto(page) => {
                if let Some(document) = self.document_mut() {
                    leap(document, page.saturating_sub(1));
                }
            }
            Command::GotoLabel(label) => self.go_to_label(&label),
            Command::NoHighlight => {
                if let Some(document) = self.document_mut() {
                    document.results.shown = false;
                }
            }
            Command::Map(keys, bound) => self.keymaps.bind(keys, bound),
            Command::MapLine(keys, line) => self.keymaps.normal.bind_command(keys, line),
            Command::Unmap(mode, keys) => {
                if !self.keymaps.unbind(mode, &keys) {
                    self.notice = Notice::Error(format!(
                        "no such mapping in {} mode: {}",
                        mode.name(),
                        keymap::written(&keys)
                    ));
                }
            }
            Command::MapClear(mode) => self.keymaps.clear(mode),
            Command::Run(binding, count) => return self.act(binding.action(count)),
            Command::Set(setting) => return self.apply_setting(setting),
        }
        Task::none()
    }

    /// Changes a setting. With no document in view, or while a
    /// configuration is read, settings for documents set what documents
    /// not seen before start with.
    fn apply_setting(&mut self, setting: Setting) -> Task<Message> {
        match setting {
            Setting::Recolor(Recolor::Auto) => {
                self.recolor_auto = true;
                self.follow_system();
            }
            Setting::Recolor(recolor) => {
                self.recolor_auto = false;
                let recolor = recolor == Recolor::On;
                let sourcing = self.sourcing;
                match self.document_mut().filter(|_| !sourcing) {
                    Some(document) => document.recolor = recolor,
                    None => self.fresh.recolor = recolor,
                }
            }
            Setting::Trim(trim) => {
                if self.document().is_some() && !self.sourcing {
                    return self.set_trim(self.current, trim);
                }
                self.fresh.trim = trim;
            }
            Setting::RecolorPaper(paper) => self.paper = paper,
            Setting::RecolorInk(ink) => self.ink = ink,
            Setting::Theme(theme) => self.theme = theme,
            Setting::ThemeDark(theme) => self.theme_dark = theme,
            Setting::ThemeLight(theme) => self.theme_light = theme,
            Setting::HighlightColour(colour) => self.markup_colours.highlight = colour,
            Setting::UnderlineColour(colour) => self.markup_colours.underline = colour,
            Setting::StrikeOutColour(colour) => self.markup_colours.strike_out = colour,
            Setting::SquigglyColour(colour) => self.markup_colours.squiggly = colour,
            Setting::NoteColour(colour) => self.markup_colours.note = colour,
            Setting::ScrollStep(step) => self.scroll_step = step,
            Setting::WheelSpeed(speed) => self.wheel_speed = speed,
            Setting::Leader(key) => self.keymaps.set_leader(key),
            Setting::FontSize(size) => {
                self.font_base = size;
                return self.set_font_size(size);
            }
            Setting::Columns(columns) => {
                if self.document().is_some() && !self.sourcing {
                    return self.set_columns(columns);
                }
                self.fresh.columns = columns;
            }
            Setting::ConfirmQuit(confirm) => self.care.confirm_quit = confirm,
            Setting::Autosave(autosave) => self.care.autosave = autosave,
            Setting::Session(on) => self.session = on,
            Setting::ConfirmTabClose(confirm) => self.care.confirm_tab_close = confirm,
            Setting::TabBar(shown) => self.bars.tabs = shown,
            Setting::Incsearch(on) => self.finding.incsearch = on,
            Setting::Smartcase(on) => self.finding.smartcase = on,
            Setting::PageMode(mode) => return self.set_page_mode(mode),
            Setting::PageBorders(on) => self.paging.borders = on,
            Setting::PaperBackdrop(on) => self.paging.paper_backdrop = on,
            Setting::HintChars(letters) => self.hint_chars = letters,
            Setting::StatusBar(shown) => self.bars.status = shown,
        }
        Task::none()
    }

    /// Carries out an action from the keyboard.
    /// Goes to the next tab, or back, or to the one with a number.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "the other actions are not of this kind"
    )]
    fn switch_tab(&mut self, action: Action) {
        match action {
            Action::NextTab => self.step_tab(1),
            Action::PreviousTab(count) => self.step_tab(i64::from(count).saturating_neg()),
            Action::GotoTab(tab) => self.go_to_tab(index(tab)),
            _ => {}
        }
    }

    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "the other actions move the view, below"
    )]
    fn act(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Quit => return self.close_tab(),
            Action::NextTab | Action::PreviousTab(_) | Action::GotoTab(_) => {
                self.switch_tab(action);
                return Task::none();
            }
            Action::ReopenTab(times) => return self.reopen_tabs(times),
            Action::Repeat(times) => return self.repeat_line(times),
            Action::OpenPrompt(prompt) => {
                // The commands are offered at once, to narrow by typing.
                self.completing = (prompt == Prompt::Command).then(|| narrowed("")).flatten();
                self.prompt = Some((prompt, String::new()));
                self.prompt_pending = Pending::new();
                return Task::none();
            }
            Action::ShowMatches => return self.show_matches(),
            Action::ShowRecent | Action::ShowHelp | Action::ShowInfo | Action::ShowTabs => {
                self.show_panel(action);
                return Task::none();
            }
            Action::FollowLink(LinkGoal::Follow) => return self.with_markings(Wanted::Follow),
            Action::FollowLink(goal) => return self.label_links(goal),
            Action::Write => return self.write(None, false),
            Action::Chapter { forward, times } => return self.step_chapter(forward, times),
            Action::Paragraph { forward, times } => {
                return self.step_paragraph(forward, times);
            }
            Action::Undo => return self.undo(),
            Action::Redo => return self.redo(),
            Action::Marking(what) => return self.on_marking_action(what),
            Action::Visual { lines } => return self.start_visual(lines),
            Action::Flash => return self.start_flash(),
            Action::SelectAgain => return self.select_again(),
            Action::Field(pick) => return self.go_to_field(pick.into()),
            Action::Copy(what) => return self.copy(what),
            Action::ShowOutline => return self.show_outline(),
            Action::ShowOverview => return self.show_overview(),
            Action::Mark(verb) => {
                self.awaiting_mark = Some(verb);
                return Task::none();
            }
            Action::JumpBack(times) | Action::JumpForward(times) => {
                self.step_jumps(matches!(action, Action::JumpBack(_)), times);
                return Task::none();
            }
            Action::SearchNext => return self.step_search(true),
            Action::SearchPrevious => return self.step_search(false),
            Action::ToggleTrim => {
                let trim = self.document().is_some_and(|document| !document.trim);
                return self.set_trim(self.current, trim);
            }
            Action::ToggleBars => self.bars.toggle(),
            Action::ToggleColumns => {
                let columns = self
                    .document()
                    .map_or(1, |document| document.reader.columns());
                return self.set_columns(if columns == 1 { 2 } else { 1 });
            }
            Action::CyclePageMode => return self.set_page_mode(self.paging.mode.next()),
            Action::ToggleBorders => {
                self.paging.borders = !self.paging.borders;
                self.notice = Notice::Info(
                    if self.paging.borders {
                        "page borders on"
                    } else {
                        "page borders off"
                    }
                    .to_owned(),
                );
            }
            Action::ToggleFullscreen => return self.bars.toggle_fullscreen(),
            Action::ZoomIn
            | Action::ZoomOut
            | Action::ZoomTo(_)
            | Action::FitWidth
            | Action::FitPage
                if self.in_book() =>
            {
                return self.zoom_book(action);
            }
            _ => {}
        }
        let step = self.scroll_step;
        if let Some(document) = self.document_mut() {
            move_view(document, action, step);
        }
        Task::none()
    }

    fn on_wheel(&mut self, delta: mouse::ScrollDelta) -> Task<Message> {
        let line = self.scroll_step * WHEEL_STEPS * self.wheel_speed;
        let pixel = self.wheel_speed;
        let (right, down) = match delta {
            mouse::ScrollDelta::Lines { x, y } => (-x * line, -y * line),
            mouse::ScrollDelta::Pixels { x, y } => (-x * pixel, -y * pixel),
        };
        let zooming = self.modifiers.control();
        if zooming && down != 0.0 && self.in_book() {
            let action = if down < 0.0 {
                Action::ZoomIn
            } else {
                Action::ZoomOut
            };
            return self.zoom_book(action);
        }
        let Some(document) = self.document_mut() else {
            return Task::none();
        };
        if !zooming {
            document.reader.scroll_by(right, down);
        } else if down < 0.0 {
            document.reader.zoom_in();
        } else if down > 0.0 {
            document.reader.zoom_out();
        }
        Task::none()
    }

    /// Starts opening a document in a new tab, or in the tab in view if
    /// that is empty. A document already open, or on its way, is brought
    /// into view instead.
    fn open_in_tab(&mut self, path: PathBuf) -> Task<Message> {
        // The history is keyed by the real path, so that a file reached by
        // two routes is one document.
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        if let Some(index) = self.tabs.iter().position(|tab| tab.holds(&path)) {
            self.go_to_tab(index);
            return Task::none();
        }
        if !self.tabs.get(self.current).is_some_and(Tab::is_empty) {
            self.tabs.push(Tab::default());
            self.go_to_tab(self.tabs.len().saturating_sub(1));
        }
        let request = self.next_id();
        let Some(tab) = self.tabs.get_mut(self.current) else {
            return Task::none();
        };
        tab.opening = Some((request, path.clone()));
        self.notice = Notice::Info(format!("opening {}", tilde(&path)));
        Task::perform(
            backend::open(path.clone(), None, self.flow_for(&path)),
            move |result| Message::Opened(request, path, result),
        )
    }

    /// Opens pdvim's manual page of that section in a tab, written out as a
    /// book in the data directory, where it stays to be opened again.
    fn open_manual(&mut self, section: u8) -> Task<Message> {
        let Some(directory) = crate::dirs::data().map(|data| data.join("manual")) else {
            self.notice = Notice::Error("no data directory to put the manual in".to_owned());
            return Task::none();
        };
        match crate::manual::write(section, &directory) {
            Ok(path) => self.open_in_tab(path),
            Err(error) => {
                self.notice = Notice::Error(format!("cannot write the manual: {error}"));
                Task::none()
            }
        }
    }

    /// Puts a document that finished opening in the tab that asked for it.
    fn on_opened(
        &mut self,
        request: u64,
        path: PathBuf,
        result: Result<Opened, backend::Error>,
    ) -> Task<Message> {
        let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.opening.as_ref().is_some_and(|(id, _)| *id == request))
        else {
            return Task::none();
        };
        let opened = match result {
            Ok(opened) => opened,
            Err(error) => {
                self.not_opened(request, path, error);
                return Task::none();
            }
        };
        let id = self.next_id();
        let mut reader = self.new_reader(opened.sizes);
        let Fresh {
            mut recolor,
            mut trim,
            columns,
        } = self.fresh;
        let mut returning = None;
        let mut notice = Notice::None;
        let laid_out = opened.flow.is_some();
        reader.set_columns(columns);
        match self.starting_view(index, &path) {
            Some(Ok(Some(view))) => {
                let view = reflow::restore(&mut reader, view, laid_out);
                recolor = view.recolor;
                trim = view.trim;
                // A trimmed view only makes sense once the margins are
                // known, so it is restored again when they are.
                returning = view.trim.then_some(view);
            }
            Some(Err(error)) => notice = Notice::Error(error.to_string()),
            Some(Ok(None)) | None => {}
        }
        let marks = self.load_marks(&path, &mut notice);
        // Opened to go to a mark: there, rather than where it was left.
        let arriving = self.arrive(&path, &mut reader, returning.is_some());
        self.starting_look(&path, &mut reader, &mut recolor, &mut trim);
        returning = returning.filter(|_| trim);
        if index == self.current {
            // The selection and labels were for the document leaving.
            self.leave_visual();
            self.line_hints = None;
        }
        let Some(tab) = self.tabs.get_mut(index) else {
            return Task::none();
        };
        tab.opening = None;
        let left = tab.document.replace(Document {
            id,
            path,
            backend: opened.backend,
            info: opened.info,
            labels: opened.labels,
            flow: opened.flow,
            reader,
            recolor,
            trim: false,
            contents: None,
            measuring: false,
            returning,
            edition: 0,
            undo: Vec::new(),
            markings: None,
            marking: None,
            redo: Vec::new(),
            pages: HashMap::new(),
            rendering: HashMap::new(),
            moved_on: 0,
            small: HashMap::new(),
            rendering_small: HashMap::new(),
            failed: HashMap::new(),
            results: Results::default(),
            chapters: Contents::Unread,
            links: HashMap::new(),
            asked_links: HashSet::new(),
            figures: HashMap::new(),
            fields: None,
            last_field: None,
            text: HashMap::new(),
            reading: HashSet::new(),
            jumps: Jumps::default(),
            saved: Some(0),
            marks,
            arriving,
        });
        // Only the notice that the document was opening is done with.
        if matches!(notice, Notice::Error(_)) {
            self.notice = notice;
        } else if matches!(self.notice, Notice::Info(_)) {
            self.notice = Notice::None;
        }
        if let Some(left) = &left {
            self.remember(left);
        }
        let trimming = if trim {
            self.set_trim(index, true)
        } else {
            Task::none()
        };
        // The window may have changed size while it was laid out.
        Task::batch([trimming, self.reflow()])
    }

    /// Changes how a document opening looks, from how it was left: the
    /// system's theme wins, when followed, and the settings for documents
    /// under its path win over both.
    fn starting_look(&self, path: &Path, reader: &mut Reader, recolor: &mut bool, trim: &mut bool) {
        if self.recolor_auto
            && let Some(dark) = self.system_dark
        {
            *recolor = dark;
        }
        let ruled = crate::paths::settings_for(&self.path_rules, path);
        if let Some(columns) = ruled.apply(recolor, trim, self.system_dark) {
            reader.set_columns(columns);
        }
    }

    /// Hides or shows the blank margins of every page. The margins are
    /// measured the first time they are hidden, which takes a moment.
    fn set_trim(&mut self, tab: usize, trim: bool) -> Task<Message> {
        let Some(document) = self.tabs.get_mut(tab).and_then(|tab| tab.document.as_mut()) else {
            return Task::none();
        };
        let id = document.id;
        document.trim = trim;
        if !trim {
            document.returning = None;
            document.reader.set_crops(None);
            return Task::none();
        }
        if let Some(contents) = &document.contents {
            document.reader.set_crops(Some(contents.clone()));
            return Task::none();
        }
        if document.measuring {
            return Task::none();
        }
        document.measuring = true;
        self.notice = Notice::Info("measuring margins".to_owned());
        Task::perform(document.backend.measure(), move |result| {
            Message::Measured(id, result)
        })
    }

    fn on_measured(&mut self, id: u64, result: Result<Vec<Rect>, backend::Error>) {
        let Some(document) = document_by_id(&mut self.tabs, id) else {
            return;
        };
        document.measuring = false;
        let returning = document.returning.take();
        match result {
            Ok(contents) => {
                if document.trim {
                    document.reader.set_crops(Some(contents.clone()));
                    if let Some(view) = returning {
                        document.reader.restore(view);
                    }
                    if let Some(place) = document.arriving.take() {
                        document.reader.go_to_place(place);
                    }
                }
                document.contents = Some(contents);
                if matches!(self.notice, Notice::Info(_)) {
                    self.notice = Notice::None;
                }
            }
            Err(error) => {
                document.trim = false;
                self.notice = Notice::Error(error.to_string());
            }
        }
    }

    fn on_rendered(
        &mut self,
        id: u64,
        (page, piece): PieceId,
        key: RenderKey,
        asked: u64,
        result: Result<Option<image::Handle>, backend::Error>,
    ) {
        let Some(document) = document_by_id(&mut self.tabs, id) else {
            return;
        };
        // A piece asked for again since is still on its way.
        if document
            .rendering
            .get(&(page, piece))
            .is_some_and(|(_, at)| *at == asked)
        {
            document.rendering.remove(&(page, piece));
        }
        match result {
            Ok(Some(handle)) => {
                if let Some(picture) = document.pages.get_mut(&page)
                    && picture.fresh.key == key
                {
                    picture
                        .fresh
                        .pieces
                        .insert((piece.column, piece.row), handle);
                }
            }
            Ok(None) => {
                document.failed.insert((page, piece), key);
            }
            // Not drawn, as the view had moved on: asked for again if it
            // is wanted still.
            Err(backend::Error::Superseded) => {}
            Err(error) => {
                document.failed.insert((page, piece), key);
                self.notice = Notice::Error(error.to_string());
            }
        }
    }

    /// Asks for every piece of the pages' pictures that is in the window,
    /// or about to be, and is not yet rendered the way it is wanted now.
    /// Pieces far from the window are dropped, and those asked for that the
    /// view has since left are not drawn.
    fn render_missing(&mut self) -> Task<Message> {
        let palette = self.palette();
        let scale_factor = self.scale_factor;
        let Some(document) = current_document(&mut self.tabs, self.current) else {
            return Task::none();
        };
        let id = document.id;
        if self.area.width < 1.0 || self.area.height < 1.0 {
            return Task::none();
        }
        let Pieces {
            shown,
            ahead,
            kept,
            jobs,
        } = pieces_wanted(document, scale_factor, palette);
        drop_unwanted(document, &shown, &kept, &jobs);

        // The pieces in the window go first, then those around it.
        let asked = document.moved_on;
        let mut tasks = Vec::new();
        for (page, piece) in shown.into_iter().chain(ahead) {
            let Some(&(job, key)) = jobs.get(&page) else {
                continue;
            };
            let drawn = document.pages.get(&page).is_some_and(|picture| {
                picture
                    .fresh
                    .pieces
                    .contains_key(&(piece.column, piece.row))
            });
            let failed = document.failed.get(&(page, piece)) == Some(&key);
            // One render at a time for each piece.
            if drawn || failed || document.rendering.contains_key(&(page, piece)) {
                continue;
            }
            document.rendering.insert((page, piece), (key, asked));
            let render = document.backend.render(RenderJob {
                piece: Some(piece),
                ..job
            });
            tasks.push(Task::perform(render, move |result| {
                let handle = result.map(|bitmap| {
                    (bitmap.width > 0 && bitmap.height > 0).then(|| {
                        image::Handle::from_rgba(bitmap.width, bitmap.height, bitmap.pixels)
                    })
                });
                Message::Rendered(id, (page, piece), key, asked, handle)
            }));
        }
        Task::batch(tasks)
    }

    /// Starts a search. An empty needle repeats the last one.
    fn search(&mut self, needle: &str, forward: bool) -> Task<Message> {
        self.search_for(needle, forward, false)
    }

    /// Starts a search, for whole words only if asked. An empty needle
    /// repeats the last search.
    fn search_for(&mut self, needle: &str, forward: bool, whole_word: bool) -> Task<Message> {
        let finding = self.finding;
        let number = self.next_id();
        let Some(document) = current_document(&mut self.tabs, self.current) else {
            return Task::none();
        };
        let id = document.id;
        let (needle, whole_word) = if needle.is_empty() {
            match &document.results.search {
                Some(last) => (last.needle.clone(), last.whole_word),
                None => return Task::none(),
            }
        } else {
            (needle.to_owned(), whole_word)
        };
        self.notice = Notice::Info(format!("searching for {needle}"));
        // From the page in view to the end the search heads for, then
        // round from the other end.
        let here = document.reader.current_page();
        let pages = 0..document.reader.page_count();
        let mut rest: Vec<u32> = if forward {
            let ahead = pages.clone().filter(|page| *page >= here);
            ahead.chain(pages.filter(|page| *page < here)).collect()
        } else {
            let ahead = pages.clone().filter(|page| *page <= here).rev();
            ahead.chain(pages.filter(|page| *page > here).rev()).collect()
        };
        rest.reverse();
        document.results = Results {
            searching: Some(Searching {
                number,
                needle: finding.needle(&needle, whole_word),
                rest,
                step: SEARCHED_AT_ONCE.0,
            }),
            search: Some(Search {
                needle,
                forward,
                whole_word,
            }),
            hits: Vec::new(),
            current: None,
            shown: true,
        };
        self.search_on(id)
    }

    /// Asks for the next pages of a document's search, or ends it when
    /// none are left.
    fn search_on(&mut self, id: u64) -> Task<Message> {
        let Some(document) = document_by_id(&mut self.tabs, id) else {
            return Task::none();
        };
        let results = &mut document.results;
        let Some(searching) = &mut results.searching else {
            return Task::none();
        };
        let from = searching.rest.len().saturating_sub(searching.step);
        let mut pages = searching.rest.split_off(from);
        if pages.is_empty() {
            results.searching = None;
            let said_so_far =
                matches!(&self.notice, Notice::Info(said) if said.ends_with(SO_FAR));
            if results.hits.is_empty() {
                let needle = results.search.as_ref().map(|search| search.needle.as_str());
                self.notice = Notice::Error(format!("not found: {}", needle.unwrap_or_default()));
            } else if let Some(current) = results.current
                && said_so_far
            {
                self.notice = Notice::Info(match_notice(current, results));
            }
            return Task::none();
        }
        pages.reverse();
        searching.step = searching.step.saturating_mul(2).min(SEARCHED_AT_ONCE.1);
        let number = searching.number;
        let found = document
            .backend
            .search_pages(searching.needle.clone(), pages);
        Task::perform(found, move |result| Message::Found(id, number, result))
    }

    /// Takes in the matches on some pages of a search, which come in the
    /// order the pages were searched, and goes to the first of them if
    /// none was gone to yet.
    fn on_found(
        &mut self,
        id: u64,
        number: u64,
        result: Result<Vec<Hit>, backend::Error>,
    ) -> Task<Message> {
        let Some(document) = document_by_id(&mut self.tabs, id) else {
            return Task::none();
        };
        let results = &mut document.results;
        if results.searching.as_ref().map(|searching| searching.number) != Some(number) {
            return Task::none();
        }
        let found = match result {
            Ok(found) => found,
            Err(error) => {
                results.searching = None;
                self.notice = Notice::Error(error.to_string());
                return Task::none();
            }
        };
        let forward = results.search.as_ref().is_some_and(|search| search.forward);
        // The match to go to is on the first page with any: the first on
        // it when searching forward, the last otherwise.
        let nearest = found.first().map(|hit| hit.page);
        let current = results.current.and_then(|current| results.hits.get(current));
        let before = current.map(|current| {
            let earlier = found.iter().filter(|hit| hit.page < current.page);
            earlier.count()
        });
        results.hits.extend(found);
        // Each page's matches stay in their order.
        results.hits.sort_by_key(|hit| hit.page);
        if let (Some(current), Some(before)) = (results.current, before) {
            results.current = Some(current.saturating_add(before));
        } else if let Some(nearest) = nearest {
            let on_it = |hit: &Hit| hit.page == nearest;
            let index = if forward {
                results.hits.iter().position(on_it)
            } else {
                results.hits.iter().rposition(on_it)
            };
            jump_to(document, index, &mut self.notice);
        }
        self.search_on(id)
    }

    /// Moves to the next hit in the direction of the last search, or
    /// against it.
    fn step_search(&mut self, same_direction: bool) -> Task<Message> {
        let Some(document) = current_document(&mut self.tabs, self.current) else {
            return Task::none();
        };
        let results = &mut document.results;
        let Some(search) = &results.search else {
            return Task::none();
        };
        results.shown = true;
        let count = results.hits.len();
        let forward = search.forward == same_direction;
        // A search still going on may yet find a match past the last one
        // known, or before the first.
        let round = match results.current {
            Some(current) if forward => current.saturating_add(1) >= count,
            Some(current) => current == 0,
            None => true,
        };
        if results.searching.is_some() && round {
            self.notice = Notice::Info(format!("still searching for {}", search.needle));
            return Task::none();
        }
        if count == 0 {
            self.notice = Notice::Error(format!("not found: {}", search.needle));
            return Task::none();
        }
        let next = match (results.current, forward) {
            (None, true) => 0,
            (None, false) => count.saturating_sub(1),
            (Some(current), true) => current.saturating_add(1).checked_rem(count).unwrap_or(0),
            (Some(current), false) => current
                .checked_sub(1)
                .unwrap_or_else(|| count.saturating_sub(1)),
        };
        jump_to(document, Some(next), &mut self.notice);
        Task::none()
    }

    /// The document in the tab in view.
    fn document(&self) -> Option<&Document> {
        self.tabs
            .get(self.current)
            .and_then(|tab| tab.document.as_ref())
    }

    fn document_mut(&mut self) -> Option<&mut Document> {
        current_document(&mut self.tabs, self.current)
    }

    /// A number not given to any document or request before.
    const fn next_id(&mut self) -> u64 {
        self.last_id = self.last_id.saturating_add(1);
        self.last_id
    }

    /// Brings a tab into view. A tab past the last brings the last.
    fn go_to_tab(&mut self, index: usize) {
        self.current = index.min(self.tabs.len().saturating_sub(1));
    }

    /// Moves a number of tabs forward, or back when negative, going round
    /// from the last to the first and the other way.
    fn step_tab(&mut self, by: i64) {
        let count = i64::try_from(self.tabs.len()).unwrap_or(i64::MAX);
        let current = i64::try_from(self.current).unwrap_or(0);
        let next = current
            .saturating_add(by)
            .checked_rem_euclid(count)
            .unwrap_or(0);
        self.go_to_tab(usize::try_from(next).unwrap_or(0));
    }

    /// Closes the tab in view, and the program with its last tab.
    /// Closes the tab in view, and the program with its last tab, asking
    /// first when that is wanted. Closing the last tab is quitting, so only
    /// `confirm-quit` asks about it.
    fn close_tab(&mut self) -> Task<Message> {
        if self.tabs.len() <= 1 {
            return self.quit();
        }
        if self.document().is_some_and(Document::modified) {
            self.asking = Some(Question::DiscardTab);
            self.pending = Pending::new();
            return Task::none();
        }
        if self.care.confirm_tab_close {
            self.asking = Some(Question::CloseTab);
            self.pending = Pending::new();
            return Task::none();
        }
        self.close_tab_now()
    }

    /// Closes the tab in view without asking, and the program with its
    /// last tab.
    fn close_tab_now(&mut self) -> Task<Message> {
        if self.tabs.len() <= 1 {
            return self.exit();
        }
        if let Some(document) = self
            .tabs
            .get_mut(self.current)
            .and_then(|tab| tab.document.take())
        {
            self.remember(&document);
            let place = document.reader.place();
            self.closing(self.current, document.path, place);
        }
        self.remove_tab(self.current);
        Task::none()
    }

    /// Takes a tab away. The tab after it comes into view in its place, or
    /// the one before when it was the last.
    fn remove_tab(&mut self, index: usize) {
        if index >= self.tabs.len() || self.tabs.len() <= 1 {
            return;
        }
        self.tabs.remove(index);
        if self.current > index {
            self.current = self.current.saturating_sub(1);
        }
        self.go_to_tab(self.current);
    }

    /// Records where a document is being left.
    fn remember(&mut self, document: &Document) {
        let Some(history) = &self.history else {
            return;
        };
        // A view still waiting for the margins is the one to keep.
        let view = document
            .returning
            .unwrap_or_else(|| document.reader.view(document.recolor));
        if let Err(error) = history.save(&document.path, view) {
            self.notice = Notice::Error(error.to_string());
        }
    }

    /// Quits, or asks first when that is wanted.
    fn quit(&mut self) -> Task<Message> {
        if self.unsaved().next().is_some() {
            self.asking = Some(Question::DiscardAll);
            self.pending = Pending::new();
            return Task::none();
        }
        if self.care.confirm_quit {
            self.asking = Some(Question::Quit);
            self.pending = Pending::new();
            return Task::none();
        }
        self.exit()
    }

    /// What the bottom line asks.
    fn question(&self, question: Question) -> String {
        let yes = self.keymaps.confirm.first(ConfirmBinding::Yes);
        let name = self
            .tabs
            .get(self.current)
            .map(Tab::name)
            .unwrap_or_default();
        match question {
            Question::Quit => format!("quit pdvim? ({yes}/n)"),
            Question::CloseTab => format!("close tab {name}? ({yes}/n)"),
            Question::DiscardTab => {
                format!("{name} has unsaved highlights: close it anyway? ({yes}/n)")
            }
            Question::DiscardAll => {
                let unsaved: Vec<_> = self.unsaved().collect();
                let what = match unsaved.as_slice() {
                    [one] => one
                        .path
                        .file_name()
                        .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
                    many => format!("{} documents", many.len()),
                };
                let has = if unsaved.len() == 1 { "has" } else { "have" };
                format!("{what} {has} unsaved highlights: quit anyway? ({yes}/n)")
            }
        }
    }

    /// The documents with changes not saved.
    fn unsaved(&self) -> impl Iterator<Item = &Document> {
        self.tabs
            .iter()
            .filter_map(|tab| tab.document.as_ref())
            .filter(|document| document.modified())
    }

    /// Opens the documents left open in tabs when pdvim was last quit, the
    /// one in view then in view again. None when there were none.
    fn restore_session(&mut self) -> Vec<Task<Message>> {
        let Some(Ok((paths, current))) = self.history.as_ref().map(History::session) else {
            return Vec::new();
        };
        if paths.is_empty() {
            return Vec::new();
        }
        self.picker = None;
        let tasks = paths
            .into_iter()
            .map(|path| self.open_in_tab(path))
            .collect();
        self.current = current.min(self.tabs.len().saturating_sub(1));
        tasks
    }

    /// Records where every document is being left, and the tabs open, and
    /// closes the program.
    fn exit(&mut self) -> Task<Message> {
        let open: Vec<PathBuf> = self
            .tabs
            .iter()
            .filter_map(|tab| {
                tab.document
                    .as_ref()
                    .map(|document| document.path.clone())
                    .or_else(|| tab.opening.as_ref().map(|(_, path)| path.clone()))
            })
            .collect();
        #[expect(
            clippy::print_stderr,
            reason = "quitting, with no window left to say it in"
        )]
        if let Some(history) = &mut self.history
            && let Err(error) = history.save_session(&open, self.current)
        {
            eprintln!("pdvim: cannot remember the tabs open: {error}");
        }
        let documents: Vec<_> = self
            .tabs
            .iter_mut()
            .filter_map(|tab| tab.document.take())
            .collect();
        for document in &documents {
            self.remember(document);
        }
        iced::exit()
    }

    /// The theme in force: the one set, or the one for the system's
    /// theme, dark unless it is known to be light.
    fn current_theme(&self) -> theme::Theme {
        let followed = if self.system_dark == Some(false) {
            self.theme_light
        } else {
            self.theme_dark
        };
        self.theme.unwrap_or(followed)
    }

    /// The colours around the pages.
    fn chrome(&self) -> Colours {
        *self.current_theme().colours()
    }

    /// The iced theme, for what is not given colours of its own.
    fn theme(&self) -> Theme {
        self.current_theme().iced()
    }

    /// What recoloured pages are drawn in: the colours set, or the
    /// theme's.
    fn palette(&self) -> Palette {
        let themed = self.current_theme().colours().recolor;
        Palette {
            paper: self.paper.unwrap_or(themed.paper),
            ink: self.ink.unwrap_or(themed.ink),
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let chrome = self.chrome();
        let pages = Canvas::new(Pages(self)).width(Fill).height(Fill);
        let marks = Canvas::new(Marks(self)).width(Fill).height(Fill);
        let mut layers = stack![pages, marks];
        if let Some(picker) = &self.picker {
            layers = layers.push(list(
                "Recent documents",
                picker,
                chrome,
                pointer::Click::Recent,
                self.list_rows(),
            ));
        }
        if let Some(tabs) = &self.tab_list {
            layers = layers.push(list(
                "Tabs",
                tabs,
                chrome,
                pointer::Click::TabList,
                self.list_rows(),
            ));
        }
        if let Some((needle, matches)) = &self.match_list {
            layers = layers.push(list(
                needle,
                matches,
                chrome,
                pointer::Click::Match,
                self.list_rows(),
            ));
        }
        if let Some((Prompt::Command, line)) = &self.prompt {
            let hint = self.command_hint(line);
            layers = layers.push(completions(self.completing.as_ref(), hint, chrome));
        } else if self.prompt.is_none() {
            // The note on the marking picked, or at visual mode's cursor.
            let note = if self.visual.is_some() {
                self.note_at_cursor()
            } else {
                self.picked_note().map(str::to_owned)
            };
            if let Some(note) = note {
                layers = layers.push(markings::note_band(note, chrome));
            }
        }
        match &self.sidebar {
            Some(Sidebar::Outline(sidebar)) => {
                layers = layers.push(contents(
                    sidebar,
                    &self.keymaps,
                    chrome,
                    self.sidebar_rows(),
                ));
            }
            Some(Sidebar::Markings(list)) => {
                layers = layers.push(markings::list(
                    list,
                    &self.keymaps,
                    chrome,
                    self.sidebar_rows(),
                ));
            }
            None => {}
        }
        if let Some(grid) = self.overview_grid(chrome) {
            layers = layers.push(grid);
        }
        if let Some((name, facts)) = &self.info {
            layers = layers.push(info::panel(name, facts, chrome));
        }
        if let Some(help) = &self.help {
            layers = layers.push(cheat_sheet(help, &self.keymaps, chrome, self.help_rows()));
        }
        let mut window = Column::new();
        if let Some(tabs) = self.tab_bar() {
            window = window.push(tabs);
        }
        window = window.push(layers);
        if self.bars.status {
            window = window.push(self.bar(false));
        }
        // A line being typed wraps, and grows up over the pages rather than
        // pushing them up, so that all of it shows while the pages stay put.
        // So does the status bar, when hidden while reading, while it has
        // something to show.
        if self.prompt.is_some() {
            stack![window, container(self.bar(true)).align_bottom(Fill)].into()
        } else if !self.bars.status && self.bar_wanted() {
            stack![window, container(self.bar(false)).align_bottom(Fill)].into()
        } else {
            window.into()
        }
    }

    /// The line at the top naming each tab, when there is more than one.
    fn tab_bar(&self) -> Option<Element<'_, Message>> {
        let chrome = self.chrome();
        if self.tabs.len() < 2 || !self.bars.tabs {
            return None;
        }
        let tabs = self.tabs.iter().enumerate().map(|(index, tab)| {
            let current = index == self.current;
            let unsaved = if tab.document.as_ref().is_some_and(Document::modified) {
                " [+]"
            } else {
                ""
            };
            let name = format!(
                "{} {}{unsaved}",
                index.saturating_add(1),
                info::tab_name(&tab.name())
            );
            let label = text(name)
                .size(BAR_TEXT_SIZE)
                .font(Font::MONOSPACE)
                .color(if current {
                    chrome.bar_text
                } else {
                    chrome.tab_text
                })
                .wrapping(text::Wrapping::None);
            clickable(
                container(label)
                    .padding([3, 8])
                    .width(Fill)
                    .clip(true)
                    .style(move |_| {
                        container::background(if current {
                            chrome.tab_current
                        } else {
                            chrome.tabs
                        })
                    }),
                pointer::Click::Tab(index),
            )
        });
        Some(
            container(Row::with_children(tabs).spacing(1))
                .width(Fill)
                .style(move |_| container::background(chrome.bar))
                .into(),
        )
    }

    /// The box at the left of the bottom line naming the mode, in the
    /// colour of its kind.
    fn mode_badge(&self) -> Element<'_, Message> {
        let mode = self.mode();
        let modes = self.current_theme().modes();
        let shade = mode.colour(&modes);
        container(
            text(mode.name())
                .size(BAR_TEXT_SIZE)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::MONOSPACE
                })
                .color(modes.text)
                .wrapping(text::Wrapping::None),
        )
        .padding([3, 8])
        .style(move |_| container::background(shade))
        .into()
    }

    /// The name of the document's file, marked when it has changes not
    /// saved: just the name, as `:info` and `yy` give the path.
    fn file_label(&self) -> String {
        self.document()
            .map(|document| {
                let unsaved = if document.modified() { " [+]" } else { "" };
                let name = document.path.file_name().map_or_else(
                    || tilde(&document.path),
                    |name| name.to_string_lossy().into_owned(),
                );
                format!("{name}{unsaved}")
            })
            .unwrap_or_default()
    }

    /// The line at the bottom: the prompt while typing, otherwise a notice
    /// or the file name on the left and the position on the right.
    fn bar(&self, wrap: bool) -> Element<'_, Message> {
        let chrome = self.chrome();
        let label = |content: String, colour: Color| {
            text(content)
                .size(BAR_TEXT_SIZE)
                .font(Font::MONOSPACE)
                .color(colour)
                .wrapping(text::Wrapping::None)
        };
        let left = match (&self.prompt, &self.notice) {
            _ if let Some(question) = self.asking => {
                label(self.question(question), chrome.bar_error)
            }
            _ if let Some(status) = self.field_status() => label(status, chrome.bar_text),
            _ if let Some(overview) = self.overview() => {
                label(self.overview_status(overview), chrome.bar_text)
            }
            _ if let Some(flash) = &self.flash => label(
                format!("jump to: {}\u{2588}", flash.typed()),
                chrome.bar_text,
            ),
            _ if let Some(hints) = &self.hints => {
                let verb = match self.link_goal {
                    LinkGoal::Follow => "follow",
                    LinkGoal::NewTab => "open in a new tab",
                    LinkGoal::Copy | LinkGoal::Picture => "copy",
                    LinkGoal::SelectFigure => "select",
                };
                let typed = hints.typed().map(String::from).unwrap_or_default();
                let filter = hints
                    .filter()
                    .map(|filter| format!("/{filter}  "))
                    .unwrap_or_default();
                label(format!("{verb}: {filter}{typed}\u{2588}"), chrome.bar_text)
            }
            _ if self.visual.is_some() => {
                let typed = self.visual.as_ref().map(Visual::typed).unwrap_or_default();
                let typed = if typed.is_empty() {
                    typed
                } else {
                    format!("{typed}    ")
                };
                label(format!("{typed}{}", self.visual_actions()), chrome.bar_text)
            }
            _ if let Some((_, hints)) = &self.line_hints => {
                let typed = hints.typed().map(String::from).unwrap_or_default();
                let filter = hints
                    .filter()
                    .map(|filter| format!("/{filter}  "))
                    .unwrap_or_default();
                label(
                    format!("select from: {filter}{typed}\u{2588}"),
                    chrome.bar_text,
                )
            }
            (Some((Prompt::Password, line)), _) => {
                label(self.password_prompt(line), chrome.bar_text)
            }
            (Some((prompt, line)), _) => {
                let typed = label(format!("{}{line}\u{2588}", prompt.sigil()), chrome.bar_text);
                if wrap {
                    typed.wrapping(text::Wrapping::WordOrGlyph)
                } else {
                    typed
                }
            }
            (None, Notice::Error(message)) => label(message.clone(), chrome.bar_error),
            (None, Notice::Info(message)) => label(message.clone(), chrome.bar_text),
            (None, Notice::None) => label(self.file_label(), chrome.bar_text),
        };
        let position = self.document().map_or_else(String::new, |document| {
            let reader = &document.reader;
            format!(
                "{}  {}%",
                document.page_position(),
                num::round(reader.zoom() * 100.0),
            )
        });
        let typed = match self.awaiting_mark {
            Some(MarkVerb::Set) => self.keymaps.normal.first(input::Binding::SetMark),
            Some(MarkVerb::Go) => self.keymaps.normal.first(input::Binding::GoToMark),
            None => self.pending.display(),
        };
        let right = label(format!("{typed}  {position}"), chrome.bar_text);
        // A long notice is cut short rather than pushing the position away.
        let left = container(left).width(Fill).clip(true);
        let rest = container(row![left, right].spacing(16))
            .padding([3, 8])
            .width(Fill);
        container(row![self.mode_badge(), rest])
            .width(Fill)
            .style(move |_| container::background(chrome.bar))
            .into()
    }
}

/// Puts pasted text at the end of a line, on one line: each line break
/// or tab becomes a space, and other control characters are left out.
fn append_pasted(line: &mut String, text: &str) {
    for (index, part) in text.lines().map(str::trim_end).enumerate() {
        if index > 0 && !part.is_empty() && !line.is_empty() && !line.ends_with(' ') {
            line.push(' ');
        }
        line.extend(
            part.chars()
                .map(|character| if character == '\t' { ' ' } else { character })
                .filter(|character| !character.is_control()),
        );
    }
}

/// The text of a line from a spot on it to its end, to narrow the labels
/// on lines by.
fn line_from(text: &visual::Text, page: u32, spot: Spot) -> String {
    text.get(&page)
        .and_then(|lines| lines.get(spot.line))
        .map(|line| {
            line.chars
                .iter()
                .skip(spot.index)
                .map(|glyph| glyph.character)
                .collect()
        })
        .unwrap_or_default()
}

/// What to do once the text in view is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextFor {
    /// Label the lines, to start selecting this way at one.
    Lines(Kind),
    /// Ask for text to jump to.
    Flash,
    /// Copy the text of this page.
    Copy(u32),
    /// List every match of the last search, with its line.
    Matches,
    /// Go to a paragraph, once the pages around are read.
    Paragraph { forward: bool, times: u32 },
}

/// What `v` and `V` label: a line, or a sentence partway along one, to
/// start selecting text at, or a picture or figure to select.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Start {
    Text(Spot),
    /// Its area on the unturned page.
    Figure(Rect),
}

/// What `f` labels: a link to follow, or a marking to pick.
#[derive(Debug, Clone, PartialEq)]
enum Labelled {
    Link(Link),
    Marking(Marking),
    /// A picture or figure: its area on the unturned page.
    Picture(Rect),
}

/// Completes the word at the end of a command line. The first press
/// completes as far as every candidate agrees, and lists them if there are
/// several; the presses after go through them in turn. Returns what is
/// listed, if anything.
fn complete_line(
    line: &mut String,
    completing: Option<Completing>,
    forward: bool,
) -> Option<Completing> {
    complete_with(line, completing, forward, complete::complete)
}

/// Completes a line from the candidates a source gives for it.
fn complete_with(
    line: &mut String,
    completing: Option<Completing>,
    forward: bool,
    source: impl FnOnce(&str) -> complete::Completion,
) -> Option<Completing> {
    if let Some(mut completing) = completing.filter(|completing| !completing.typed) {
        let count = completing.candidates.len();
        let last = count.saturating_sub(1);
        let next = match (completing.selected, forward) {
            (None, true) => 0,
            (None, false) => last,
            (Some(index), true) => index.saturating_add(1).checked_rem(count).unwrap_or(0),
            (Some(index), false) => index.checked_sub(1).unwrap_or(last),
        };
        completing.selected = Some(next);
        if let Some(candidate) = completing.candidates.get(next) {
            line.truncate(completing.start);
            line.push_str(&candidate.text);
        }
        return Some(completing);
    }
    let complete::Completion { start, candidates } = source(line);
    let typed = line.len().saturating_sub(start);
    match candidates.as_slice() {
        [] => None,
        [only] => {
            line.truncate(start);
            line.push_str(&only.text);
            if only.whole {
                line.push(' ');
            }
            None
        }
        _ => {
            let shared = complete::common_start(&candidates);
            if shared.len() > typed {
                let shared = shared.to_owned();
                line.truncate(start);
                line.push_str(&shared);
            }
            Some(Completing {
                start,
                candidates,
                selected: None,
                typed: false,
            })
        }
    }
}

/// The list for a line that was typed into while a list was shown, or
/// none when nothing fits it.
fn narrowed(line: &str) -> Option<Completing> {
    narrowed_with(complete::complete(line))
}

/// The list of candidates, narrowed to those given, while any are.
fn narrowed_with(completion: complete::Completion) -> Option<Completing> {
    let complete::Completion { start, candidates } = completion;
    (!candidates.is_empty()).then_some(Completing {
        start,
        candidates,
        selected: None,
        typed: true,
    })
}

/// The completions on offer, in a band over the bottom of the pages, under
/// a hint at what the command does. A long list is shown a part at a time,
/// the part with the selected one.
fn completions(
    completing: Option<&Completing>,
    hint: String,
    chrome: Colours,
) -> Element<'_, Message> {
    let hint = text(hint)
        .size(BAR_TEXT_SIZE)
        .font(Font::MONOSPACE)
        .color(chrome.list_number)
        .wrapping(text::Wrapping::None);
    let Some(completing) = completing else {
        let band = container(hint)
            .padding([4, 8])
            .width(Fill)
            .style(move |_| container::background(chrome.bar));
        return container(band).align_bottom(Fill).clip(true).into();
    };
    let selected = completing.selected;
    let first = selected.map_or(0, |index| {
        index
            .checked_div(COMPLETIONS_SHOWN)
            .unwrap_or(0)
            .saturating_mul(COMPLETIONS_SHOWN)
    });
    let shown = completing
        .candidates
        .iter()
        .enumerate()
        .skip(first)
        .take(COMPLETIONS_SHOWN)
        .map(|(index, candidate)| {
            let current = selected == Some(index);
            container(
                text(candidate.label.as_str())
                    .size(BAR_TEXT_SIZE)
                    .font(Font::MONOSPACE)
                    .color(if current {
                        chrome.bar_text
                    } else {
                        chrome.tab_text
                    })
                    .wrapping(text::Wrapping::None),
            )
            .padding([1, 4])
            .style(move |_| {
                if current {
                    container::background(chrome.tab_current)
                } else {
                    container::Style::default()
                }
            })
            .into()
        });
    let mut entries = Row::with_children(shown).spacing(8);
    let count = completing.candidates.len();
    if count > COMPLETIONS_SHOWN {
        let place = selected.map_or(0, |index| index.saturating_add(1));
        entries = entries.push(
            text(format!("({place} of {count})"))
                .size(BAR_TEXT_SIZE)
                .font(Font::MONOSPACE)
                .color(chrome.list_number),
        );
    }
    let band = container(column![hint, entries.wrap().vertical_spacing(2)].spacing(4))
        .padding([4, 8])
        .width(Fill)
        .style(move |_| container::background(chrome.bar));
    container(band).align_bottom(Fill).clip(true).into()
}

/// The cheat sheet, drawn over the pages: as many lines as fit, and a
/// line at the foot saying where they are and how to move.
fn cheat_sheet<'a>(
    help: &'a Help,
    keymaps: &Keymaps,
    chrome: Colours,
    rows: usize,
) -> Element<'a, Message> {
    let label = |content: &str, colour: Color| {
        text(content.to_owned())
            .size(LIST_TEXT_SIZE)
            .font(Font::MONOSPACE)
            .color(colour)
            .wrapping(text::Wrapping::None)
    };
    let lines = help.shown(rows).iter().map(|line| {
        let content: Element<'_, Message> = match line {
            Line::Heading(heading) => label(heading, chrome.bar_text)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::MONOSPACE
                })
                .into(),
            Line::Entry {
                keys,
                action,
                description,
                ..
            } => {
                let keys = if keys.is_empty() { "-" } else { keys };
                row![
                    container(label(keys, chrome.bar_text))
                        .width(HELP_KEYS_WIDTH)
                        .clip(true),
                    container(label(action, chrome.list_number))
                        .width(HELP_ACTION_WIDTH)
                        .clip(true),
                    container(label(description, chrome.tab_text))
                        .width(Fill)
                        .clip(true),
                ]
                .spacing(12)
                .into()
            }
            Line::Command { keys, line } => row![
                container(label(keys, chrome.bar_text))
                    .width(HELP_KEYS_WIDTH)
                    .clip(true),
                container(label(&format!(":{line}"), chrome.list_number))
                    .width(Fill)
                    .clip(true),
            ]
            .spacing(12)
            .into(),
            Line::Blank => text("").into(),
        };
        container(content)
            .height(HELP_ROW)
            .width(Fill)
            .align_y(iced::alignment::Vertical::Center)
            .into()
    });
    let (top, count) = help.position();
    let last = top.saturating_add(rows).min(count);
    let hint = {
        use crate::help::Binding as B;
        let key = |binding| keymaps.help.first(binding);
        format!(
            "{}/{}, {}/{}, {}/{} to scroll; {} to close",
            key(B::Down),
            key(B::Up),
            key(B::HalfDown),
            key(B::HalfUp),
            key(B::Top),
            key(B::Bottom),
            key(B::Close),
        )
    };
    let foot = row![
        container(label(&hint, chrome.list_number))
            .width(Fill)
            .clip(true),
        label(
            &format!("{}-{last} of {count}", top.saturating_add(1)),
            chrome.list_number
        ),
    ]
    .spacing(12);
    let body = Column::with_children(lines);
    let panel = container(column![
        body,
        container(foot).padding(iced::Padding::ZERO.top(4))
    ])
    .padding(8)
    .max_width(HELP_WIDTH)
    .style(move |_| {
        container::background(chrome.list).border(iced::Border {
            color: chrome.list_border,
            width: 1.0,
            radius: 4.0.into(),
        })
    });
    container(panel)
        .center_x(Fill)
        .center_y(Fill)
        .padding(24)
        .into()
}

/// The table of contents, in a sidebar over the left of the pages: as many
/// entries as fit, each set in by its depth, the selected one marked.
fn contents<'a>(
    sidebar: &'a Outline,
    keymaps: &Keymaps,
    chrome: Colours,
    rows: usize,
) -> Element<'a, Message> {
    let label = |content: String, colour: Color| {
        text(content)
            .size(LIST_TEXT_SIZE)
            .font(Font::MONOSPACE)
            .color(colour)
            .wrapping(text::Wrapping::None)
    };
    let shown = sidebar.shown(rows);
    let entries = shown.into_iter().enumerate().map(|(row, shown)| {
        let entry = shown.entry;
        let marker = match (entry.has_sections, shown.unfolded) {
            (false, _) => " ",
            (true, false) => "\u{25b8}",
            (true, true) => "\u{25be}",
        };
        let page = entry
            .page
            .map(|page| page.saturating_add(1).to_string())
            .unwrap_or_default();
        let indent = SIDEBAR_INDENT * num::float(u32::try_from(entry.depth).unwrap_or(u32::MAX));
        let line = row![
            iced::widget::Space::new().width(indent),
            label(marker.to_owned(), chrome.list_number),
            container(label(
                entry.title.clone(),
                if shown.selected {
                    chrome.bar_text
                } else {
                    chrome.tab_text
                }
            ))
            .width(Fill)
            .clip(true),
            label(page, chrome.list_number),
        ]
        .spacing(6);
        let selected = shown.selected;
        clickable(
            container(line)
                .height(HELP_ROW)
                .width(Fill)
                .padding([0, 6])
                .align_y(iced::alignment::Vertical::Center)
                .style(move |_| {
                    if selected {
                        container::background(chrome.tab_current)
                    } else {
                        container::Style::default()
                    }
                }),
            pointer::Click::Outline(row),
        )
    });
    let (top, count) = sidebar.position(rows);
    let last = top.saturating_add(rows).min(count);
    let heading = container(label("Contents".to_owned(), chrome.bar_text).font(Font {
        weight: iced::font::Weight::Bold,
        ..Font::MONOSPACE
    }))
    .height(HELP_ROW)
    .padding([0, 6]);
    let foot = container(label(
        format!(
            "{}-{last} of {count}   {}: go   {}/{}: open/close",
            top.saturating_add(1),
            keymaps.outline.first(outline::Binding::Go),
            keymaps.outline.first(outline::Binding::Open),
            keymaps.outline.first(outline::Binding::Fold),
        ),
        chrome.list_number,
    ))
    .height(HELP_ROW)
    .padding([0, 6])
    .clip(true);
    let panel = container(column![
        heading,
        Column::with_children(entries).height(Fill),
        foot
    ])
    .padding(8)
    .width(SIDEBAR_WIDTH)
    .height(Fill)
    .style(move |_| {
        container::background(chrome.list).border(iced::Border {
            color: chrome.list_border,
            width: 1.0,
            radius: 0.0.into(),
        })
    });
    container(panel).width(Fill).height(Fill).into()
}

/// The list of recent documents, drawn over the pages. The first nine are
/// numbered, for the digit that opens each.
fn list<'a, T: Clone>(
    title: &'a str,
    picker: &'a Picker<T>,
    chrome: Colours,
    click: fn(usize) -> pointer::Click,
    rows: usize,
) -> Element<'a, Message> {
    let label = |content: String, colour: Color| {
        text(content)
            .size(LIST_TEXT_SIZE)
            .font(Font::MONOSPACE)
            .color(colour)
            .wrapping(text::Wrapping::None)
    };
    let typed = picker.typed();
    let heading = container(
        row![
            label(title.to_owned(), chrome.bar_text),
            container(label(format!("{typed}\u{2588}"), chrome.list_number))
                .width(Fill)
                .clip(true),
        ]
        .spacing(16),
    )
    .padding([4, 10]);
    // A list too long for the window shows the rows that hold the entry
    // selected, a window's worth at a time.
    let rows = rows.max(1);
    let top = picker
        .selected()
        .checked_div(rows)
        .unwrap_or(0)
        .saturating_mul(rows);
    let mut entries: Vec<Element<'a, Message>> = picker
        .shown()
        .enumerate()
        .skip(top)
        .take(rows)
        .map(|(index, entry)| {
            let selected = index == picker.selected();
            clickable(
                container(label(entry.text.clone(), chrome.bar_text))
                    .padding([3, 10])
                    .width(Fill)
                    .clip(true)
                    .style(move |_| {
                        if selected {
                            container::background(chrome.list_selected)
                        } else {
                            container::Style::default()
                        }
                    }),
                click(index),
            )
        })
        .collect();
    if entries.is_empty() {
        entries.push(
            container(label(format!("nothing holds {typed}"), chrome.list_number))
                .padding([3, 10])
                .into(),
        );
    }
    let body = Column::with_children(entries).spacing(1);
    let panel = container(column![heading, body].spacing(4))
        .padding(8)
        .max_width(LIST_WIDTH)
        .style(move |_| {
            container::background(chrome.list).border(iced::Border {
                color: chrome.list_border,
                width: 1.0,
                radius: 4.0.into(),
            })
        });
    container(panel)
        .center_x(Fill)
        .center_y(Fill)
        .padding(24)
        .into()
}

/// Something that does this when clicked, with the pointer showing so.
fn clickable<'a>(
    content: impl Into<Element<'a, Message>>,
    click: pointer::Click,
) -> Element<'a, Message> {
    iced::widget::mouse_area(content)
        .on_press(Message::Clicked(click))
        .interaction(mouse::Interaction::Pointer)
        .into()
}

/// How every tab shows its pages.
#[derive(Debug, Clone, Copy, Default)]
struct Paging {
    /// In a column, one at a time, or two at a time.
    mode: PageMode,
    /// Whether a line is drawn round every page.
    borders: bool,
    /// Whether the backdrop is the colour of the paper, not the theme's.
    paper_backdrop: bool,
}

/// A document's table of contents.
#[derive(Debug, Clone, PartialEq)]
enum Contents {
    /// Not read yet.
    Unread,
    /// The file has none, and one is being guessed from its text.
    Guessing,
    /// Read, or guessed; empty when there is none.
    Read(Vec<backend::Chapter>),
}

/// The layer that draws the pages, and listens to the mouse.
struct Pages<'a>(&'a App);

impl canvas::Program<Message> for Pages<'_> {
    /// Whether a button is held down over the pages: the left, or the
    /// middle.
    type State = Option<bool>;

    fn update(
        &self,
        held: &mut Option<bool>,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let app = self.0;
        // The canvas is the one place that knows how much room the pages
        // have, so it reports every change of size.
        let area = bounds.size();
        if (area.width - app.area.width).abs() > 0.5 || (area.height - app.area.height).abs() > 0.5
        {
            return Some(canvas::Action::publish(Message::Resized(area)));
        }
        // Where the pointer is on the canvas, even dragged off it.
        let at = cursor
            .position()
            .map(|position| Point::new(position.x - bounds.x, position.y - bounds.y));
        let publish =
            |pointer| Some(canvas::Action::publish(Message::Pointer(pointer)).and_capture());
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                Some(canvas::Action::publish(Message::Wheel(*delta)).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(button)) if cursor.is_over(bounds) => {
                let left = match button {
                    mouse::Button::Left => true,
                    mouse::Button::Middle => false,
                    mouse::Button::Right
                    | mouse::Button::Back
                    | mouse::Button::Forward
                    | mouse::Button::Other(_) => return None,
                };
                *held = Some(left);
                publish(pointer::Pointer::Press(at?, left))
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if held.is_some() => {
                publish(pointer::Pointer::Drag(at?))
            }
            Event::Mouse(mouse::Event::ButtonReleased(button))
                if matches!(
                    (*held, button),
                    (Some(true), mouse::Button::Left) | (Some(false), mouse::Button::Middle)
                ) =>
            {
                *held = None;
                publish(pointer::Pointer::Release(at.unwrap_or(Point::ORIGIN)))
            }
            Event::Keyboard(_)
            | Event::Mouse(_)
            | Event::Window(_)
            | Event::Touch(_)
            | Event::InputMethod(_) => None,
        }
    }

    fn mouse_interaction(
        &self,
        held: &Option<bool>,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let app = self.0;
        if held.is_some() && app.mouse.panning() {
            return mouse::Interaction::Grabbing;
        }
        let Some(at) = cursor.position_in(bounds) else {
            return mouse::Interaction::default();
        };
        let Some(document) = app.document() else {
            return mouse::Interaction::default();
        };
        let Some((page, across, down)) = document.reader.spot_on_page(at.x, at.y) else {
            return mouse::Interaction::default();
        };
        let over = |area: Rect| {
            (area.left..=area.right).contains(&across) && (area.top..=area.bottom).contains(&down)
        };
        if document
            .links
            .get(&page)
            .is_some_and(|links| links.iter().any(|link| over(link.area)))
        {
            mouse::Interaction::Pointer
        } else if document.text.get(&page).is_some_and(|lines| {
            lines
                .iter()
                .flat_map(|line| &line.chars)
                .any(|character| over(character.area))
        }) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _state: &Option<bool>,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let app = self.0;
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let Some(document) = app.document() else {
            frame.fill_rectangle(Point::ORIGIN, bounds.size(), app.chrome().backdrop);
            return vec![frame.into_geometry()];
        };
        // Until a page is rendered, a blank sheet stands in for it.
        let paper = if document.recolor {
            colour(app.palette().paper)
        } else {
            Color::WHITE
        };
        // Behind the pages, the paper itself, so that pages and backdrop
        // are one, or the theme's colour to set them apart.
        let backdrop = if app.paging.paper_backdrop {
            paper
        } else {
            app.chrome().backdrop
        };
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), backdrop);
        for page in document.reader.visible_pages() {
            let Some(area) = document.reader.page_on_screen(page) else {
                continue;
            };
            let area = rectangle(area);
            frame.fill_rectangle(area.position(), area.size(), paper);
            // A page rendered for another shape of page would be drawn
            // distorted, so the blank sheet stays until the new one is in.
            let rotation = document.reader.rotation();
            let trimmed = document.reader.crop(page).is_some();
            if let Some(picture) = document.pages.get(&page) {
                // The picture wanted before, then the one wanted now over it.
                let fits = |sheet: &&Sheet| {
                    sheet.key.rotation == rotation && sheet.key.trimmed == trimmed
                };
                for sheet in picture.stale.iter().chain([&picture.fresh]).filter(fits) {
                    draw_sheet(&mut frame, sheet, area, bounds, app.scale_factor);
                }
            }
            // Just outside the page: images are drawn over shapes in the
            // same layer, so a line on the page itself would not show.
            if app.paging.borders {
                frame.stroke_rectangle(
                    Point::new(area.x - 0.5, area.y - 0.5),
                    Size::new(area.width + 1.0, area.height + 1.0),
                    canvas::Stroke::default()
                        .with_width(1.0)
                        .with_color(app.chrome().list_border),
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

/// The pieces of the pages' pictures that the window calls for.
struct Pieces {
    /// Those in the window.
    shown: Vec<PieceId>,
    /// Those to have ready around it.
    ahead: Vec<PieceId>,
    /// Those worth keeping once rendered.
    kept: HashSet<PieceId>,
    /// How the picture of each page in or around the window is wanted: the
    /// job for the whole of it, and its key.
    jobs: HashMap<u32, (RenderJob, RenderKey)>,
}

/// Works out the pieces the window calls for, and starts a picture afresh
/// for each page whose picture is wanted another way than it was.
fn pieces_wanted(document: &mut Document, scale_factor: f32, palette: Palette) -> Pieces {
    // Each page is rendered at the zoom, and larger again when its
    // margins are trimmed and it is enlarged to the width of the widest.
    let scale = document.reader.zoom() * scale_factor;
    let rotation = document.reader.rotation();
    let palette = document.recolor.then_some(palette);
    let trimmed = document.reader.crop(0).is_some();
    let window = document.reader.window();

    // The pieces in the window, those to have ready around it, and
    // those worth keeping, with what each page's picture is wanted as.
    let mut shown = Vec::new();
    let mut ahead = Vec::new();
    let mut kept = HashSet::new();
    let mut jobs = HashMap::new();
    for (page, area, scrolled) in document.reader.pages_around() {
        let Some(size) = document.reader.page_size(page) else {
            continue;
        };
        let job = RenderJob {
            page,
            scale: scale * document.reader.stretch(page),
            rotation,
            clip: document.reader.crop(page),
            palette,
            piece: None,
        };
        let key = RenderKey {
            scale: job.scale.to_bits(),
            rotation,
            palette,
            trimmed,
            edition: document.edition,
        };
        let picture = backend::picture_size(size, &job);
        jobs.insert(page, (job, key));
        match document.pages.get_mut(&page) {
            Some(held) if held.fresh.key == key => {}
            Some(held) => {
                let old = std::mem::replace(&mut held.fresh, Sheet::new(key, picture));
                // The last picture that had anything to show stays.
                if !old.pieces.is_empty() {
                    held.stale = Some(old);
                }
                held.covered = None;
            }
            None => {
                document.pages.insert(
                    page,
                    Picture {
                        fresh: Sheet::new(key, picture),
                        stale: None,
                        covered: None,
                    },
                );
            }
        }
        // A page turned to shows as much as the window holds, no more.
        let reach = |(across, down): (f32, f32)| {
            if scrolled {
                (across * window.0, down * window.1)
            } else {
                (0.0, 0.0)
            }
        };
        let seen = pieces_within(area, picture, window, (0.0, 0.0));
        let near = pieces_within(area, picture, window, reach(RENDER_AHEAD));
        kept.extend(
            pieces_within(area, picture, window, reach(KEEP_AROUND))
                .into_iter()
                .map(|piece| (page, piece)),
        );
        ahead.extend(
            near.into_iter()
                .filter(|piece| !scrolled || !seen.contains(piece))
                .map(|piece| (page, piece)),
        );
        if scrolled {
            shown.extend(seen.into_iter().map(|piece| (page, piece)));
        }
    }
    Pieces {
        shown,
        ahead,
        kept,
        jobs,
    }
}

/// Drops the pieces far from the window, the pictures wanted before that
/// have done their work, and the pieces on their way that are no longer
/// wanted.
fn drop_unwanted(
    document: &mut Document,
    shown: &[PieceId],
    kept: &HashSet<PieceId>,
    jobs: &HashMap<u32, (RenderJob, RenderKey)>,
) {
    let failed = &document.failed;
    let now = Instant::now();
    document.pages.retain(|page, picture| {
        let Some((_, key)) = jobs.get(page) else {
            return false;
        };
        picture
            .fresh
            .pieces
            .retain(|&(column, row), _| kept.contains(&(*page, Piece { column, row })));
        // The picture wanted before has done its work once the one
        // wanted now covers what the window shows of the page.
        let covered = shown
            .iter()
            .filter(|(of, _)| of == page)
            .all(|id @ (_, piece)| {
                picture.fresh.pieces.contains_key(&(piece.column, piece.row))
                    || failed.get(id) == Some(key)
            });
        if picture.stale.is_none() || !covered {
            picture.covered = None;
        } else if picture
            .covered
            .get_or_insert(now)
            .checked_add(STALE_FOR)
            .is_some_and(|until| until <= now)
        {
            picture.stale = None;
            picture.covered = None;
        }
        true
    });
    document.failed.retain(|id, _| kept.contains(id));

    // Pieces on their way that are no longer wanted, as after a zoom
    // or a jump, would hold up those that are.
    let wanted_still = |id: &PieceId, key: &RenderKey| {
        kept.contains(id) && jobs.get(&id.0).is_some_and(|(_, wanted)| wanted == key)
    };
    if document
        .rendering
        .iter()
        .any(|(id, (key, _))| !wanted_still(id, key))
    {
        document.backend.supersede();
        document.moved_on = document.moved_on.saturating_add(1);
        document.rendering.clear();
    }
}

impl Sheet {
    /// A picture of that size in pixels, none of it drawn yet.
    const fn new(key: RenderKey, size: (u32, u32)) -> Self {
        Self {
            key,
            size,
            pieces: BTreeMap::new(),
        }
    }
}

/// The pieces of a page's picture, of that size in pixels, that reach into
/// the window, or within that far beyond it left and right, and up and
/// down, in screen pixels, given where the page is in the window: across
/// each row of pieces, from the top row down.
fn pieces_within(
    page: Rect,
    picture: (u32, u32),
    window: (f32, f32),
    reach: (f32, f32),
) -> Vec<Piece> {
    // The first and last pieces along one side that the window reaches.
    let along = |from: f32, to: f32, pixels: u32, window: f32, reach: f32, piece: u32| {
        let length = to - from;
        if length <= 0.0 || pixels == 0 || piece == 0 {
            return None;
        }
        // Screen pixels to the picture's.
        let ratio = num::float(pixels) / length;
        let first = ((-reach - from) * ratio).max(0.0);
        let last = ((window + reach - from) * ratio).min(num::float(pixels));
        if last <= first {
            return None;
        }
        let most = pixels.saturating_sub(1).checked_div(piece).unwrap_or(0);
        let index = |at: f32| num::round(at.floor()).checked_div(piece).unwrap_or(0).min(most);
        // The piece that ends where the window begins is not reached.
        Some(index(first)..=index((last - 0.5).max(first)))
    };
    let (Some(columns), Some(rows)) = (
        along(page.left, page.right, picture.0, window.0, reach.0, backend::PIECE.0),
        along(page.top, page.bottom, picture.1, window.1, reach.1, backend::PIECE.1),
    ) else {
        return Vec::new();
    };
    rows.flat_map(|row| columns.clone().map(move |column| Piece { column, row }))
        .collect()
}

/// Draws the pieces of a page's picture that show, over where the page is
/// in the canvas, each edge on a whole pixel of the screen, so that pieces
/// meet without a gap or an overlap. A picture as large as the page shows
/// is drawn pixel for pixel; one rendered for another zoom is stretched.
fn draw_sheet(
    frame: &mut canvas::Frame,
    sheet: &Sheet,
    area: Rectangle,
    canvas: Rectangle,
    scale_factor: f32,
) {
    let (wide, tall) = sheet.size;
    if wide == 0 || tall == 0 || scale_factor <= 0.0 {
        return;
    }
    // Screen pixels for each pixel of the picture: one, when the picture
    // was rendered for this zoom, give or take the rounding of its size.
    let each = |shown: f32, pixels: u32| {
        let pixels = num::float(pixels);
        if shown.mul_add(scale_factor, -pixels).abs() <= 1.0 {
            1.0
        } else {
            shown * scale_factor / pixels
        }
    };
    let (across, down) = (each(area.width, wide), each(area.height, tall));
    let left = ((canvas.x + area.x) * scale_factor).round();
    let top = ((canvas.y + area.y) * scale_factor).round();
    // Where in the canvas a pixel of the picture starts, along each side.
    let x = |pixel: u32| {
        (left + (num::float(pixel.min(wide)) * across).round()) / scale_factor - canvas.x
    };
    let y = |pixel: u32| {
        (top + (num::float(pixel.min(tall)) * down).round()) / scale_factor - canvas.y
    };
    for (&(column, row), handle) in &sheet.pieces {
        let from = (
            column.saturating_mul(backend::PIECE.0),
            row.saturating_mul(backend::PIECE.1),
        );
        let to = (
            from.0.saturating_add(backend::PIECE.0),
            from.1.saturating_add(backend::PIECE.1),
        );
        let piece = Rectangle::new(
            Point::new(x(from.0), y(from.1)),
            Size::new(x(to.0) - x(from.0), y(to.1) - y(from.1)),
        );
        let shows = piece.x < canvas.width
            && piece.y < canvas.height
            && piece.x + piece.width > 0.0
            && piece.y + piece.height > 0.0;
        if shows && piece.width > 0.0 && piece.height > 0.0 {
            frame.draw_image(piece, canvas::Image::new(handle.clone()).snap(true));
        }
    }
}

/// The layer over the pages that draws the search highlights. Within one
/// layer images are drawn over shapes, so the highlights need their own.
struct Marks<'a>(&'a App);

impl canvas::Program<Message> for Marks<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let Some(document) = self.0.document() else {
            return vec![frame.into_geometry()];
        };
        let results = &document.results;
        if let Some(hits) = self.0.preview_for(document) {
            incsearch::draw(&mut frame, document, hits);
        } else if results.shown {
            let visible = document.reader.visible_pages();
            for (index, hit) in results.hits.iter().enumerate() {
                if !visible.contains(&hit.page) {
                    continue;
                }
                let Some(area) = document.reader.area_on_screen(hit.page, hit.area) else {
                    continue;
                };
                let area = rectangle(area);
                let fill = if results.current == Some(index) {
                    HIT_CURRENT
                } else {
                    HIT
                };
                frame.fill_rectangle(area.position(), area.size(), fill);
            }
        }
        markings::draw_current(&mut frame, document);
        if let Some(hints) = &self.0.marking_hints {
            markings::draw_labels(&mut frame, document, hints);
        }
        if let Some((page, area)) = self.0.visual.as_ref().and_then(Visual::figure) {
            // A picture or figure selected: its box, and no cursor.
            if let Some(area) = document.reader.area_on_screen(page, area) {
                let area = rectangle(area);
                frame.fill_rectangle(area.position(), area.size(), SELECTION);
            }
        } else if let Some(visual) = &self.0.visual {
            let selected = if visual.selecting() {
                visual.areas(&document.text)
            } else {
                Vec::new()
            };
            for (page, area) in selected {
                if let Some(area) = document.reader.area_on_screen(page, area) {
                    let area = rectangle(area);
                    frame.fill_rectangle(area.position(), area.size(), SELECTION);
                }
            }
            let cursor = visual.cursor();
            if let Some(area) = visual::character(&document.text, cursor)
                .and_then(|area| document.reader.area_on_screen(cursor.page, area))
            {
                let area = rectangle(area);
                frame.fill_rectangle(area.position(), area.size(), CURSOR);
            }
        }
        if let Some(hints) = &self.0.hints {
            for hint in hints.shown() {
                let labelled = match &hint.item {
                    Labelled::Link(link) => link.area,
                    Labelled::Picture(area) => *area,
                    Labelled::Marking(marking) => {
                        markings::draw_marking_label(&mut frame, document, hint.label, marking);
                        continue;
                    }
                };
                let Some(area) = document.reader.area_on_screen(hint.page, labelled) else {
                    continue;
                };
                let area = rectangle(area);
                frame.fill_rectangle(area.position(), area.size(), LINK);
                // The label sits on the top-left corner of the link, or of
                // the picture.
                draw_label(&mut frame, hint.label, Point::new(area.x, area.y));
            }
        }
        if let Some(flash) = &self.0.flash {
            flash::draw(&mut frame, document, flash);
        }
        if let Some(edit) = &self.0.field_edit {
            forms::draw(&mut frame, document, edit, self.0.chrome());
        }
        if let Some((_, hints)) = &self.0.line_hints {
            draw_line_labels(&mut frame, document, hints);
        }
        vec![frame.into_geometry()]
    }
}

/// Labels each line, or sentence partway along one, that `v` and `V` can
/// start at, just left of it; and each picture and figure, shaded, on its
/// top-left corner, as `yi` shows it.
fn draw_line_labels(frame: &mut canvas::Frame, document: &Document, hints: &Hints<Start>) {
    for hint in hints.shown() {
        let spot = match hint.item {
            Start::Text(spot) => spot,
            // A figure is shaded, its label on its top-left corner,
            // as yi shows it.
            Start::Figure(area) => {
                if let Some(area) = document.reader.area_on_screen(hint.page, area) {
                    let area = rectangle(area);
                    frame.fill_rectangle(area.position(), area.size(), LINK);
                    draw_label(frame, hint.label, Point::new(area.x, area.y));
                }
                continue;
            }
        };
        let Some(area) = visual::character(&document.text, spot)
            .and_then(|area| document.reader.area_on_screen(hint.page, area))
        else {
            continue;
        };
        // The label sits just left of the line's first character.
        let size = label_size();
        draw_label(
            frame,
            hint.label,
            Point::new(area.left - size.width - 2.0, area.top),
        );
    }
}

/// The size of the box a label of two letters is drawn in.
const fn label_size() -> Size {
    Size::new(LABEL_SIZE * 1.4, LABEL_SIZE * 1.35)
}

/// Draws a label of two letters with its top-left corner at a point, kept
/// inside the window.
fn draw_label(frame: &mut canvas::Frame, label: [char; 2], at: Point) {
    draw_text_label(frame, &label.iter().collect::<String>(), at);
}

/// Draws a label of a letter or two with its top-left corner at a point,
/// kept inside the window.
fn draw_text_label(frame: &mut canvas::Frame, label: &str, at: Point) {
    let corner = Point::new(at.x.max(0.0), at.y.max(0.0));
    let size = label_size();
    frame.fill_rectangle(corner, size, LABEL);
    frame.fill_text(canvas::Text {
        content: label.to_owned(),
        position: Point::new(corner.x + size.width / 2.0, corner.y + size.height / 2.0),
        color: LABEL_TEXT,
        size: LABEL_SIZE.into(),
        font: Font {
            weight: iced::font::Weight::Bold,
            ..Font::MONOSPACE
        },
        align_x: text::Alignment::Center,
        align_y: iced::alignment::Vertical::Center,
        ..canvas::Text::default()
    });
}

/// Reduces a key press to the keys the reader distinguishes.
#[expect(clippy::wildcard_enum_match_arm, reason = "keys pdvim has no use for")]
fn translate(
    key: &keyboard::Key,
    modifiers: keyboard::Modifiers,
    text: Option<&str>,
) -> Option<Key> {
    use keyboard::key::Named;

    if modifiers.alt() || modifiers.logo() {
        return None;
    }
    match key.as_ref() {
        keyboard::Key::Named(named) => match named {
            Named::Escape => Some(Key::Escape),
            Named::Enter => Some(Key::Enter),
            Named::Backspace => Some(Key::Backspace),
            Named::ArrowUp => Some(Key::Up),
            Named::ArrowDown => Some(Key::Down),
            Named::ArrowLeft => Some(Key::Left),
            Named::ArrowRight => Some(Key::Right),
            Named::PageUp => Some(Key::PageUp),
            Named::PageDown => Some(Key::PageDown),
            Named::Home => Some(Key::Home),
            Named::End => Some(Key::End),
            Named::Tab if modifiers.control() && modifiers.shift() => Some(Key::CtrlShiftTab),
            Named::Tab if modifiers.control() => Some(Key::CtrlTab),
            Named::Tab if modifiers.shift() => Some(Key::ShiftTab),
            Named::Tab => Some(Key::Tab),
            Named::Space if modifiers.shift() => Some(Key::ShiftSpace),
            Named::Space => Some(Key::Char(' ')),
            Named::F1 => Some(Key::Function(1)),
            Named::F2 => Some(Key::Function(2)),
            Named::F3 => Some(Key::Function(3)),
            Named::F4 => Some(Key::Function(4)),
            Named::F5 => Some(Key::Function(5)),
            Named::F6 => Some(Key::Function(6)),
            Named::F7 => Some(Key::Function(7)),
            Named::F8 => Some(Key::Function(8)),
            Named::F9 => Some(Key::Function(9)),
            Named::F10 => Some(Key::Function(10)),
            Named::F11 => Some(Key::Function(11)),
            Named::F12 => Some(Key::Function(12)),
            _ => None,
        },
        keyboard::Key::Character(character) if modifiers.control() => character
            .chars()
            .next()
            .map(|letter| Key::Ctrl(letter.to_ascii_lowercase())),
        keyboard::Key::Character(_) | keyboard::Key::Unidentified => text
            .and_then(|typed| typed.chars().next())
            .filter(|character| !character.is_control())
            .map(Key::Char),
    }
}

/// Carries out an action that moves or changes the view of a document;
/// any other does nothing here.
fn move_view(document: &mut Document, action: Action, step: f32) {
    let reader = &mut document.reader;
    match action {
        Action::Scroll { right, down } => {
            reader.scroll_by(steps(right) * step, steps(down) * step);
        }
        Action::HalfScreen(count) => reader.scroll_screens(steps(count) / 2.0),
        Action::FullScreen(count) => reader.scroll_screens(steps(count)),
        Action::Page(count) => reader.page_by(count),
        Action::GotoPage(page) => leap(document, page.saturating_sub(1)),
        Action::GotoFirst => leap(document, 0),
        Action::GotoLast => leap(document, u32::MAX),
        // As vim does: the page that far through, rounded up.
        Action::GotoPercent(Some(percent)) => {
            let pages = u64::from(document.reader.page_count());
            let page = u64::from(percent.min(100))
                .saturating_mul(pages)
                .saturating_add(99)
                / 100;
            leap(
                document,
                u32::try_from(page).unwrap_or(u32::MAX).saturating_sub(1),
            );
        }
        Action::PageTop => reader.page_top(),
        Action::PageBottom => reader.page_bottom(),
        Action::ZoomIn => reader.zoom_in(),
        Action::ZoomOut => reader.zoom_out(),
        Action::ZoomTo(percent) => reader.zoom_to(num::float(percent) / 100.0),
        Action::FitWidth => reader.fit(Fit::Width),
        Action::FitPage => reader.fit(Fit::Page),
        Action::Rotate => reader.rotate(),
        Action::ToggleRecolor => document.recolor = !document.recolor,
        Action::Abort => hide_marks(document),
        Action::Quit
        | Action::OpenPrompt(_)
        | Action::ShowRecent
        | Action::ShowMatches
        | Action::ShowTabs
        | Action::ShowHelp
        | Action::ShowInfo
        | Action::Write
        | Action::Chapter { .. }
        | Action::Paragraph { .. }
        | Action::ShowOutline
        | Action::ShowOverview
        | Action::Mark(_)
        | Action::JumpBack(_)
        | Action::JumpForward(_)
        | Action::FollowLink(_)
        | Action::Visual { .. }
        | Action::Flash
        | Action::SelectAgain
        | Action::GotoPercent(None)
        | Action::Field(_)
        | Action::Copy(_)
        | Action::Undo
        | Action::Redo
        | Action::Marking(_)
        | Action::NextTab
        | Action::PreviousTab(_)
        | Action::GotoTab(_)
        | Action::ReopenTab(_)
        | Action::Repeat(_)
        | Action::SearchNext
        | Action::SearchPrevious
        | Action::ToggleTrim
        | Action::ToggleBars
        | Action::ToggleColumns
        | Action::CyclePageMode
        | Action::ToggleBorders
        | Action::ToggleFullscreen => {}
    }
}

/// The document in the tab in view, taking only the tabs, so that other
/// parts of the app stay free to change alongside.
fn current_document(tabs: &mut [Tab], current: usize) -> Option<&mut Document> {
    tabs.get_mut(current).and_then(|tab| tab.document.as_mut())
}

/// The open document with this number, in whichever tab it is.
fn document_by_id(tabs: &mut [Tab], id: u64) -> Option<&mut Document> {
    tabs.iter_mut()
        .filter_map(|tab| tab.document.as_mut())
        .find(|document| document.id == id)
}

/// Makes a hit the current one and brings it into view.
fn jump_to(document: &mut Document, index: Option<usize>, notice: &mut Notice) {
    let Some((index, hit)) =
        index.and_then(|index| Some((index, *document.results.hits.get(index)?)))
    else {
        return;
    };
    document.results.current = Some(index);
    document.jumps.record(document.reader.place());
    document.reader.reveal(hit.page, hit.area);
    if !matches!(notice, Notice::Error(_)) {
        *notice = Notice::Info(match_notice(index, &document.results));
    }
}

/// What to say of the match gone to: which it is of how many, of those
/// found so far while pages are still searched.
fn match_notice(index: usize, results: &Results) -> String {
    let so_far = if results.searching.is_some() {
        SO_FAR
    } else {
        ""
    };
    format!(
        "match {} of {}{so_far}",
        index.saturating_add(1),
        results.hits.len()
    )
}

/// Hides the search results and the frame around the marking gone to.
const fn hide_marks(document: &mut Document) {
    document.results.shown = false;
    document.marking = None;
}

/// Goes to the top of a page, noting where it left from in the jump list.
fn leap(document: &mut Document, page: u32) {
    document.jumps.record(document.reader.place());
    document.reader.go_to_page(page);
}

/// What only some systems take: on Linux, the name the window goes by, which
/// the desktop matches with `pdvim.desktop`.
fn platform_specific() -> window::settings::PlatformSpecific {
    #[cfg(target_os = "linux")]
    {
        window::settings::PlatformSpecific {
            application_id: "pdvim".to_owned(),
            ..window::settings::PlatformSpecific::default()
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        window::settings::PlatformSpecific::default()
    }
}

/// Has the desktop's chosen program open a link, such as a web page in the
/// browser, without waiting for it.
fn open_externally(uri: &str) -> std::io::Result<()> {
    // A link comes from the document, which may have been made to harm:
    // only web and mail addresses are handed on, never files or programs.
    if !openable(uri) {
        return Err(std::io::Error::other(
            "only http, https and mailto links are opened",
        ));
    }
    let mut command = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        // Not through `cmd`, which would take `&` and `|` in the address
        // as commands of its own.
        let mut command = std::process::Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        std::process::Command::new("xdg-open")
    };
    let mut child = command
        .arg(uri)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    // Collect it once it is done, so it does not linger.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Whether a link's address is one to hand to another program: a web or
/// mail address.
fn openable(uri: &str) -> bool {
    let Some((scheme, _)) = uri.split_once(':') else {
        return false;
    };
    ["http", "https", "mailto"]
        .iter()
        .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
}

/// The index of a tab counted from 1.
fn index(tab: u32) -> usize {
    usize::try_from(tab.saturating_sub(1)).unwrap_or(usize::MAX)
}

/// A count of steps as a factor.
fn steps(count: i32) -> f32 {
    let size = num::float(count.unsigned_abs());
    if count < 0 { -size } else { size }
}

const fn colour(Rgb(red, green, blue): Rgb) -> Color {
    Color::from_rgb8(red, green, blue)
}

fn rectangle(area: Rect) -> Rectangle {
    Rectangle {
        x: area.left,
        y: area.top,
        width: area.right - area.left,
        height: area.bottom - area.top,
    }
}

/// A path with the home directory written as `~`.
fn tilde(path: &Path) -> String {
    std::env::var_os("HOME")
        .and_then(|home| path.strip_prefix(home).ok())
        .map_or_else(
            || path.display().to_string(),
            |rest| format!("~/{}", rest.display()),
        )
}

/// Takes the last word off a line typed at a prompt, and the spaces after
/// it, as Ctrl-W does in a shell. What is kept goes up to and with the space
/// before the word, which may take more than one byte, as a no-break space
/// does.
fn rub_out_word(line: &mut String) {
    let kept = line
        .trim_end()
        .char_indices()
        .rev()
        .find(|&(_, character)| character.is_whitespace())
        .map_or(0, |(index, space)| index.saturating_add(space.len_utf8()));
    line.truncate(kept);
}

/// Whether an area, measured on the screen, shows at least partly in a
/// window of this size: one that only touches an edge does not.
fn shows_in(area: Rect, width: f32, height: f32) -> bool {
    area.right > 0.0 && area.left < width && area.bottom > 0.0 && area.top < height
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{TextChar, TextLine};

    #[test]
    fn only_the_pieces_the_window_reaches_are_wanted() {
        // A picture of 3000 by 5000 pixels shown pixel for pixel, in a
        // window of 1000 by 800 that has scrolled 100 across it and 1100
        // down it.
        let page = Rect {
            left: -100.0,
            top: -1100.0,
            right: 2900.0,
            bottom: 3900.0,
        };
        let piece = |column, row| Piece { column, row };
        assert_eq!(
            pieces_within(page, (3000, 5000), (1000.0, 800.0), (0.0, 0.0)),
            vec![piece(0, 1), piece(1, 1)],
            "the pieces in the window, across the row"
        );
        assert_eq!(
            pieces_within(page, (3000, 5000), (1000.0, 800.0), (0.0, 800.0)),
            vec![
                piece(0, 0),
                piece(1, 0),
                piece(0, 1),
                piece(1, 1),
                piece(0, 2),
                piece(1, 2)
            ],
            "and a window's height further up and down"
        );
        let below = Rect {
            top: 900.0,
            bottom: 5900.0,
            ..page
        };
        assert_eq!(
            pieces_within(below, (3000, 5000), (1000.0, 800.0), (0.0, 0.0)),
            Vec::new(),
            "none of a page below the window"
        );
    }

    #[test]
    fn an_area_shows_in_the_window_unless_it_only_touches_an_edge() {
        let (width, height) = (600.0, 400.0);
        let area = |left, top, right, bottom| Rect {
            left,
            top,
            right,
            bottom,
        };
        let shows =
            |left, top, right, bottom| shows_in(area(left, top, right, bottom), width, height);
        assert!(shows(-10.0, -10.0, 10.0, 10.0), "over the top left corner");
        assert!(
            shows(590.0, 390.0, 610.0, 410.0),
            "over the bottom right corner"
        );
        assert!(!shows(-20.0, 100.0, 0.0, 200.0), "touching the left edge");
        assert!(
            !shows(600.0, 100.0, 620.0, 200.0),
            "touching the right edge"
        );
        assert!(!shows(100.0, -20.0, 200.0, 0.0), "touching the top edge");
        assert!(
            !shows(100.0, 400.0, 200.0, 420.0),
            "touching the bottom edge"
        );
    }

    #[test]
    fn each_key_pressed_is_read_as_the_key_pdvim_knows_it_by() {
        use keyboard::key::Named;
        let none = keyboard::Modifiers::empty();
        let (shift, ctrl) = (keyboard::Modifiers::SHIFT, keyboard::Modifiers::CTRL);
        let named =
            |named: Named, modifiers| translate(&keyboard::Key::Named(named), modifiers, None);
        let mut cases = vec![
            (Named::Escape, none, Key::Escape),
            (Named::Enter, none, Key::Enter),
            (Named::Backspace, none, Key::Backspace),
            (Named::ArrowUp, none, Key::Up),
            (Named::ArrowDown, none, Key::Down),
            (Named::ArrowLeft, none, Key::Left),
            (Named::ArrowRight, none, Key::Right),
            (Named::PageUp, none, Key::PageUp),
            (Named::PageDown, none, Key::PageDown),
            (Named::Home, none, Key::Home),
            (Named::End, none, Key::End),
            (Named::Tab, none, Key::Tab),
            (Named::Tab, shift, Key::ShiftTab),
            (Named::Tab, ctrl, Key::CtrlTab),
            (Named::Tab, ctrl | shift, Key::CtrlShiftTab),
            (Named::Space, none, Key::Char(' ')),
            (Named::Space, shift, Key::ShiftSpace),
        ];
        let function_keys = [
            Named::F1,
            Named::F2,
            Named::F3,
            Named::F4,
            Named::F5,
            Named::F6,
            Named::F7,
            Named::F8,
            Named::F9,
            Named::F10,
            Named::F11,
            Named::F12,
        ];
        let numbered = function_keys.into_iter().zip(1_u8..);
        cases.extend(numbered.map(|(key, n)| (key, none, Key::Function(n))));
        for (index, (key, modifiers, expected)) in cases.into_iter().enumerate() {
            assert_eq!(named(key, modifiers), Some(expected), "case {index}");
        }
        // Keys held with Alt or the logo key are the desktop's.
        let a = keyboard::Key::Character("a".into());
        assert_eq!(
            translate(&a, none, Some("a")),
            Some(Key::Char('a')),
            "a alone"
        );
        assert_eq!(
            translate(&a, keyboard::Modifiers::ALT, Some("a")),
            None,
            "a with alt"
        );
        assert_eq!(
            translate(&a, keyboard::Modifiers::LOGO, Some("a")),
            None,
            "a with logo"
        );
        assert_eq!(
            translate(&a, ctrl, Some("a")),
            Some(Key::Ctrl('a')),
            "a with control"
        );
    }

    /// Where the window is in the document, across and down, in points,
    /// and its zoom.
    fn view_of(session: &testing::Session) -> (f32, f32, f32) {
        let view = session
            .app
            .document()
            .map(|document| document.reader.view(false));
        view.map_or((0.0, 0.0, 0.0), |view| (view.x, view.y, view.zoom))
    }

    /// Whether two distances are the same, to a hundredth of a point.
    fn same(one: f32, other: f32) -> bool {
        (one - other).abs() < 0.01
    }

    #[test]
    fn the_wheel_scrolls_by_its_steps_or_its_pixels_times_its_speed() {
        let mut session = testing::Session::open("text.pdf");
        // Zoomed in, to have room to scroll across as well as down.
        session.keys("++");
        session.app.scroll_step = 7.0;
        session.app.wheel_speed = 2.0;
        let (x, y, zoom) = view_of(&session);
        // A line of the wheel is three steps, at the wheel's speed: 42
        // pixels here. Turned towards the reader, it scrolls down.
        session.send(Message::Wheel(mouse::ScrollDelta::Lines {
            x: 0.0,
            y: -1.0,
        }));
        let (_, down, _) = view_of(&session);
        assert!(
            same(down - y, 42.0 / zoom),
            "a line scrolled {} pixels",
            (down - y) * zoom
        );
        session.send(Message::Wheel(mouse::ScrollDelta::Lines {
            x: -1.0,
            y: 0.0,
        }));
        let (right, _, _) = view_of(&session);
        assert!(
            same(right - x, 42.0 / zoom),
            "a line across scrolled {}",
            (right - x) * zoom
        );
        // Pixels are scrolled as they come, at the wheel's speed.
        session.send(Message::Wheel(mouse::ScrollDelta::Pixels {
            x: 3.0,
            y: 5.0,
        }));
        let (left, up, _) = view_of(&session);
        assert!(
            same(right - left, 6.0 / zoom),
            "3 pixels left scrolled {}",
            (right - left) * zoom
        );
        assert!(
            same(down - up, 10.0 / zoom),
            "5 pixels up scrolled {}",
            (down - up) * zoom
        );
    }

    #[test]
    fn the_wheel_with_control_held_zooms_the_page_in_and_out() {
        let mut session = testing::Session::open("text.pdf");
        session.app.modifiers = keyboard::Modifiers::CTRL;
        let (x, y, zoom) = view_of(&session);
        let zoom_after = |session: &mut testing::Session, x: f32, y: f32| {
            session.send(Message::Wheel(mouse::ScrollDelta::Lines { x, y }));
            view_of(session).2
        };
        // Turned away from the reader, as to scroll up, it zooms in.
        let wider = zoom_after(&mut session, 0.0, 1.0);
        assert!(
            wider > zoom,
            "turned away from the reader, the wheel zooms in"
        );
        let back = zoom_after(&mut session, 0.0, -1.0);
        assert!(
            same(back, zoom),
            "turned towards the reader, it zooms out again"
        );
        // Across, it neither zooms nor scrolls while control is held.
        assert!(
            same(zoom_after(&mut session, -1.0, 0.0), zoom),
            "across, the wheel zooms"
        );
        let (across, down, _) = view_of(&session);
        assert!(
            same(across, x) && same(down, y),
            "with control held, the wheel scrolls"
        );
    }

    /// The test book, opened in a session of its own. The fuzzer's seed
    /// starts with a byte that picks its format, left out here.
    fn book() -> testing::Session {
        let mut session = testing::Session::start();
        let path = session.dir.join("book.epub");
        let seed = include_bytes!("../fuzz/seeds/formats/book.epub");
        let written = std::fs::write(&path, seed.get(1..).unwrap_or_default());
        assert!(written.is_ok(), "the book cannot be written: {written:?}");
        let opening = session.app.open_in_tab(path);
        session.run(opening);
        assert!(session.app.in_book(), "the book opens as a book");
        session
    }

    #[test]
    fn in_a_book_the_wheel_with_control_held_changes_the_size_of_the_type() {
        let mut session = book();
        let size = session.app.font_size;
        let (_, y, zoom) = view_of(&session);
        // Without control, the wheel scrolls the book.
        session.send(Message::Wheel(mouse::ScrollDelta::Lines {
            x: 0.0,
            y: -1.0,
        }));
        assert!(
            same(session.app.font_size, size),
            "the wheel alone changes the type"
        );
        assert!(
            view_of(&session).1 > y,
            "the wheel alone does not scroll the book"
        );
        session.app.modifiers = keyboard::Modifiers::CTRL;
        session.send(Message::Wheel(mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 }));
        assert!(
            session.app.font_size > size,
            "away from the reader, the type grows"
        );
        assert!(
            same(view_of(&session).2, zoom),
            "the page is zoomed, not the type"
        );
        session.send(Message::Wheel(mouse::ScrollDelta::Lines {
            x: 0.0,
            y: -1.0,
        }));
        assert!(
            same(session.app.font_size, size),
            "towards the reader, it shrinks back"
        );
    }

    /// A line of text at a height on its page, ten points a character.
    fn line_at(text: &str, top: f32) -> TextLine {
        TextLine {
            chars: text
                .chars()
                .zip(0_u8..)
                .map(|(character, index)| TextChar {
                    character,
                    area: Rect {
                        left: f32::from(index) * 10.0,
                        top,
                        right: f32::from(index).mul_add(10.0, 10.0),
                        bottom: top + 10.0,
                    },
                })
                .collect(),
        }
    }

    #[test]
    fn each_line_in_view_is_labelled_with_the_sentences_that_start_along_it_on_its_own_page() {
        let (mut app, _) = testing::showing("outline.pdf");
        // Tall enough for the first two pages at once.
        let _: Task<Message> = app.update(Message::Resized(Size::new(612.0, 2000.0)));
        let document = app.document_mut().unwrap();
        // A sentence starts partway along the first line of the first page,
        // and along the second line of the second.
        let first = vec![line_at("One. Two", 100.0), line_at("Three four", 120.0)];
        let second = vec![line_at("Five six", 100.0), line_at("Seven. Eight", 120.0)];
        let _: Option<Vec<TextLine>> = document.text.insert(0, first);
        let _: Option<Vec<TextLine>> = document.text.insert(1, second);
        app.show_line_hints(Kind::Lines);
        let (_, hints) = app.line_hints.as_ref().unwrap();
        let mut starts: Vec<(u32, usize, usize)> = hints
            .shown()
            .filter_map(|hint| match hint.item {
                Start::Text(spot) => Some((spot.page, spot.line, spot.index)),
                Start::Figure(_) => None,
            })
            .collect();
        starts.sort_unstable();
        assert_eq!(
            starts,
            [
                (0, 0, 0),
                (0, 0, 5),
                (0, 1, 0),
                (1, 0, 0),
                (1, 1, 0),
                (1, 1, 7)
            ],
            "each line's start, and each sentence's on its own line and page"
        );
    }

    #[test]
    fn the_commands_are_offered_at_once_and_narrow_as_typed() {
        let (mut app, _) = testing::showing("text.pdf");
        testing::typing(&mut app, ":");
        let offered = app.completing.as_ref().unwrap().candidates.len();
        assert!(offered > 30, "only {offered} commands offered");
        assert!(app.command_hint("").contains("completes"));
        testing::typing(&mut app, "tabo");
        let completing = app.completing.as_ref().unwrap();
        let labels: Vec<_> = completing
            .candidates
            .iter()
            .map(|c| c.label.as_str())
            .collect();
        assert_eq!(labels, ["tabonly"]);
        assert_eq!(
            app.command_hint("tabo"),
            "tabo: Close every tab but this one"
        );
        assert_eq!(
            app.command_hint("zoom-in"),
            format!(
                "zoom-in: {}",
                keymap::Bindable::description(input::Binding::ZoomIn)
            )
        );
        assert_eq!(app.command_hint("12"), "go to page 12");
        // The bar names the file alone, not the directories it is in.
        assert_eq!(app.file_label(), "text.pdf");
        // Nothing fits: no list, but the hint stays.
        testing::typing(&mut app, "zz");
        assert!(app.completing.is_none());
    }

    #[test]
    fn a_word_is_rubbed_out_after_any_space() {
        for (typed, kept) in [
            ("open some file", "open some "),
            ("open some file  ", "open some "),
            ("word", ""),
            ("", ""),
            ("open\u{a0}file", "open\u{a0}"),
            ("open\u{3000}file", "open\u{3000}"),
            ("caf\u{e9} cr\u{e8}me", "caf\u{e9} "),
        ] {
            let mut line = typed.to_owned();
            rub_out_word(&mut line);
            assert_eq!(line, kept, "{typed:?}");
        }
    }

    #[test]
    fn pasted_text_goes_on_one_line() {
        let pasted = |line: &str, text: &str| {
            let mut line = line.to_owned();
            append_pasted(&mut line, text);
            line
        };
        assert_eq!(pasted("note ", "plain"), "note plain");
        assert_eq!(
            pasted("note ", "two\nlines\r\n\nand a gap\n"),
            "note two lines and a gap"
        );
        assert_eq!(pasted("note ", "tab\there\u{7}"), "note tab here");
        assert_eq!(pasted("", "\nleading"), "leading");
        assert_eq!(pasted("note x", ""), "note x");
    }

    /// Presses Tab or Shift-Tab on a line, in order, and returns the line
    /// after each press and whether a list is shown.
    fn presses(start: &str, forward: &[bool]) -> Vec<(String, bool)> {
        let mut line = start.to_owned();
        let mut completing = None;
        forward
            .iter()
            .map(|&forward| {
                completing = complete_line(&mut line, completing.take(), forward);
                (line.clone(), completing.is_some())
            })
            .collect()
    }

    #[test]
    fn only_web_and_mail_links_are_opened() {
        assert!(openable("https://example.com/a?b=c&d"));
        assert!(openable("HTTP://example.com"));
        assert!(openable("mailto:someone@example.com"));
        assert!(!openable("file:///etc/passwd"));
        assert!(!openable("javascript:alert(1)"));
        assert!(!openable("--help"));
        assert!(!openable("/usr/bin/xterm"));
    }

    #[test]
    fn one_candidate_is_put_in_whole() {
        assert_eq!(presses("rec", &[true]), [("recent ".to_owned(), false)]);
        assert_eq!(
            presses("set trim f", &[true]),
            [("set trim false ".to_owned(), false)]
        );
    }

    #[test]
    fn several_are_completed_as_far_as_they_agree_then_gone_through() {
        let lines: Vec<_> = presses("tabn", &[true, true, true, false, false])
            .into_iter()
            .map(|(line, listed)| {
                assert!(listed);
                line
            })
            .collect();
        assert_eq!(lines, ["tabne", "tabnew", "tabnext", "tabnew", "tabnext"]);
    }

    #[test]
    fn going_back_from_the_start_wraps_to_the_end() {
        let (line, _) = presses("tabn", &[true, false]).pop().unwrap();
        assert_eq!(line, "tabnext");
    }

    #[test]
    fn typing_narrows_the_list_and_tab_then_completes_afresh() {
        let mut line = "tab".to_owned();
        let completing = complete_line(&mut line, None, true);
        assert_eq!(line, "tab");
        line.push_str("ne");
        let completing = completing.and_then(|_| narrowed(&line));
        let labels: Vec<_> = completing
            .as_ref()
            .unwrap()
            .candidates
            .iter()
            .map(|candidate| candidate.label.as_str())
            .collect();
        assert_eq!(labels, ["tabnew", "tabnext"]);
        // Tab now starts over: no further shared start, so the list stays
        // and the next Tab picks the first.
        let completing = complete_line(&mut line, completing, true);
        assert_eq!(line, "tabne");
        complete_line(&mut line, completing, true);
        assert_eq!(line, "tabnew");
        // Nothing fits: no list.
        assert!(narrowed("tabz").is_none());
    }

    #[test]
    fn nothing_to_complete_changes_nothing() {
        assert_eq!(presses("zzz", &[true]), [("zzz".to_owned(), false)]);
        assert_eq!(
            presses("set scroll-step ", &[true]),
            [("set scroll-step ".to_owned(), false)]
        );
    }
}
