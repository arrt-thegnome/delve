//! The welcome screen: what the window shows when Delve finds no library,
//! in place of an error nobody reads. Four choices in one column: Create a new
//! library, Open a library, Try the sample and Import a Markdown folder.
//! Its state is here, and its drawing on the scene's text and theme
//! (`welcome/draw.rs`); the window (`src/app/welcome.rs`) routes keys,
//! clicks and dictation to it, runs an import off its thread, and opens
//! what it picks. It isn't a `Cover`: a cover takes the map's place under
//! the bars and the side panel, and this screen has neither, so the window
//! draws it instead of the scene's frame (`app::frame_of`).
use std::path::{Path, PathBuf};
use std::sync::Arc;

use delve::import::{ImportReport, Progress};
use winit::keyboard::{Key, NamedKey};

use super::text_input::{InputAction, InputHit, InputStyle, TextInput};
use super::Scene;
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;
use crate::text::Look;
use crate::theme::Rgb;

mod draw;
mod hub;
mod hub_draw;
mod sample_draw;
#[cfg(test)]
pub use hub::HubFocus;

/// Open counts a refused folder's Markdown notes up to this many.
pub const MD_COUNT_CAP: usize = 5_000;
/// ...and looks at no more than this many entries on the way (a folder
/// like `/` says "over N" instead of walking the whole disk).
const ENTRY_CAP: usize = 200_000;
/// Tab lists at most this many matches under the box.
const COMPLETIONS: usize = 5;
/// The desktop file's Comment (`share/delve.desktop`).
pub const TAGLINE: &str = "Follow a research thread one thought at a time.";
/// Try the sample's mini map: the sample's hub, Cybernetics, under
/// `library`, with its children (kind word, title), as
/// `examples/sample-library` has them (a test reads them from there).
#[cfg(test)]
pub const SAMPLE_HUB: &str = "Cybernetics";
#[cfg(test)]
pub const SAMPLE_CHILDREN: [(&str, &str); 5] = [
    ("", "Macy conferences"),
    ("", "Norbert Wiener"),
    ("", "Claude Shannon"),
    ("GROUP", "Josiah Macy Jr. Foundation"),
    ("OPEN QUESTION", "Did cybernetics unify its disciplines?"),
];

/// The `.md` files in `dir` and below (hidden folders skipped), counted up
/// to `cap`: (the count, whether it stopped at the cap).
pub fn markdown_notes(dir: &Path, cap: usize) -> (usize, bool) {
    let (mut n, mut seen) = (0, 0);
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            seen += 1;
            if seen > ENTRY_CAP {
                return (n, true);
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file() && Path::new(&*name).extension().is_some_and(|x| x.eq_ignore_ascii_case("md")) {
                if n == cap {
                    return (n, true);
                }
                n += 1;
            }
        }
    }
    (n, false)
}

/// What a folder holds at its top (hidden entries too): (files, folders).
/// None when it's empty, missing or not a folder.
fn holds(dir: &Path) -> Option<(usize, usize)> {
    let entries = std::fs::read_dir(dir).ok()?;
    let (mut files, mut folders) = (0, 0);
    for entry in entries.flatten().take(ENTRY_CAP) {
        if entry.file_type().is_ok_and(|k| k.is_dir()) {
            folders += 1;
        } else {
            files += 1;
        }
    }
    (files + folders > 0).then_some((files, folders))
}

/// Why Delve stopped at the welcome screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Nothing was set: the default folder has no library.
    Default,
    /// A folder set with `--dir`, `DELVE_DIR` or `config.toml` (named) isn't one.
    Set(&'static str),
    /// The library picked last time is gone (or isn't one any more).
    Gone,
}

/// The four choices, in their order on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Create,
    Open,
    Sample,
    Import,
}

impl Choice {
    pub const ALL: [Choice; 4] = [Choice::Create, Choice::Open, Choice::Sample, Choice::Import];

    /// Its place in `ALL` (the order it's declared in).
    fn index(self) -> usize {
        self as usize
    }

    pub fn title(self) -> &'static str {
        match self {
            Choice::Create => "Create a new library",
            Choice::Open => "Open a library",
            Choice::Sample => "Try a sample library",
            Choice::Import => "Import a Markdown folder",
        }
    }

    fn line(self) -> &'static str {
        match self {
            Choice::Create => "Start a new library in a folder you pick.",
            Choice::Open => "Pick a folder that already holds one.",
            Choice::Sample => "Pick a ready-made map to explore with the hands-on F1 walk: Digital gardens or Cybernetics.",
            Choice::Import => "Turn an Obsidian vault or a folder of notes into a new library. Your folder isn't changed.",
        }
    }
}

/// Import's two boxes: the notes folder, the new library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Source,
    Dest,
}

/// What the folder dialog answered (`app::platform::choose_folder`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chosen {
    Picked(PathBuf),
    Cancelled,
    /// No dialog could open here (no portal): the typed path still works.
    #[cfg_attr(target_os = "macos", allow(dead_code))] // The native panel only reports a selection or cancellation.
    NoDialog,
}

/// What a key, a click or the dialog's answer asks the window to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WelcomeDid {
    Nothing,
    Redraw,
    /// Open this library in the window, in place (it's checked, or made).
    Open(PathBuf),
    /// Open this library in a second Delve window (`Shift+Enter` on Create/Open).
    OpenNewWindow(PathBuf),
    /// Close the Library Hub and return to the active map (`Esc` when `can_return`).
    Cancel,
    /// Open the sample; `fresh` when Try the sample just copied it, so the
    /// guide's first walk opens with it (nothing saved: a copy already
    /// there opens as `Open` does).
    OpenSample { dir: PathBuf, fresh: bool },
    /// Ask the system's folder dialog (Ctrl+O, "Choose folder…").
    AskFolder,
    /// Put this on the clipboard (Ctrl+C or Ctrl+X in the box).
    Copy(String),
    /// Import the notes in `src` into a new library at `dest`, off the
    /// window's thread, counting in `Welcome::progress`; the end comes
    /// back through `Welcome::imported`.
    Import { src: PathBuf, dest: PathBuf },
}

/// The message line's kind: a refusal (the alarm's bar), a note, or a
/// thing done (the documented colour's bar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Refused,
    Info,
    Done,
}

/// The message line under the box: a bold lead, then the rest.
#[derive(Debug, Clone)]
struct Msg {
    tone: Tone,
    lead: String,
    rest: String,
}

impl Msg {
    fn new(tone: Tone, lead: &str, rest: String) -> Msg {
        Msg { tone, lead: lead.to_string(), rest }
    }
}

/// Where the last frame drew what a click can hit (logical pixels).
#[derive(Debug, Clone, Default)]
struct Hits {
    rows: [Option<Rect>; 4],
    /// The box with the keys, and Import's other box.
    input: Option<InputHit>,
    other: Option<InputHit>,
    choose: Option<Rect>,
    button: Option<Rect>,
    /// The report's Back button.
    back: Option<Rect>,
    message: Option<Rect>,
    completions: Vec<Rect>,
    sample_tabs: [Option<Rect>; 2],
    hub: hub::HubHits,
}

impl Hits {
    fn shift(&mut self, dy: f32) {
        let down = |r: &mut Rect| r.y += dy;
        self.rows.iter_mut().flatten().for_each(down);
        self.sample_tabs.iter_mut().flatten().for_each(down);
        [&mut self.choose, &mut self.button, &mut self.back, &mut self.message].into_iter().flatten().for_each(down);
        self.completions.iter_mut().for_each(down);
        for hit in [&mut self.input, &mut self.other].into_iter().flatten() {
            hit.rect.y += dy;
            hit.clip.y += dy;
        }
        self.hub.shift(dy);
    }
}

/// The welcome screen's state.
#[derive(Debug, Clone)]
pub struct Welcome {
    looked: PathBuf,
    why: Why,
    home: PathBuf,
    /// Base path whose parent folder receives the copied sample libraries
    /// (`$XDG_DATA_HOME/delve/sample-digital-gardens` or `sample-library`).
    sample_base: PathBuf,
    /// Which embedded sample library is selected inside `Choice::Sample`.
    sample_kind: delve::sample::SampleKind,
    picked: Choice,
    open: bool,
    /// The box with the keys (Import's notes folder or new library).
    input: TextInput,
    /// Import's other box, without the keys.
    other: TextInput,
    /// Which of Import's boxes `input` is.
    field: Field,
    /// What each choice's box held when it closed (Sample has none).
    texts: [String; 4],
    /// Import's new library box, when it closed.
    dest_kept: String,
    /// The new library box was typed in: it stops following the notes folder.
    dest_typed: bool,
    /// Create or Import asked about this folder, which isn't empty: Enter
    /// again makes the library there.
    ask: Option<PathBuf>,
    /// The import running off the window's thread, and how far it's got.
    importing: Option<Arc<Progress>>,
    /// The finished import's report (Enter opens it, Esc goes back).
    report: Option<ImportReport>,
    message: Option<Msg>,
    completions: Vec<String>,
    /// Matches past the ones listed.
    more: usize,
    highlighted: Option<usize>,
    /// The dialog said there's none here: its button says so, dashed.
    no_dialog: bool,
    /// The dialog is open (a second Ctrl+O waits for it).
    asking: bool,
    /// Active `--fresh` new-user test sandbox root, if running in test mode.
    pub fresh_sandbox: Option<PathBuf>,
    /// True when `--fresh DIR` was passed (sandbox kept on exit).
    pub fresh_kept: bool,
    /// Hub state when opened over an active library (`Welcome::for_hub`).
    hub: Option<hub::HubState>,
    #[cfg(test)]
    pub(crate) fresh_brand_rect: Option<Rect>,
    #[cfg(test)]
    pub(crate) fresh_pill_rect: Option<Rect>,
    #[cfg(test)]
    pub(crate) fresh_notice_rect: Option<Rect>,
    #[cfg(test)]
    pub(crate) sample_preview_rect: Option<Rect>,
    #[cfg(test)]
    pub(crate) sample_dest_rect: Option<Rect>,
    hits: Hits,
}

impl Welcome {
    /// The screen after looking in `looked` and stopping for `why`; the
    /// Create box starts at `default_dir`, and the samples go beside it;
    /// `~` means `home`.
    pub fn new(looked: PathBuf, why: Why, default_dir: PathBuf, home: PathBuf) -> Self {
        let sample_base = default_dir.clone();
        let mut welcome = Welcome {
            looked,
            why,
            home,
            sample_base,
            sample_kind: delve::sample::SampleKind::DEFAULT,
            picked: Choice::Create,
            open: false,
            input: TextInput::new(),
            other: TextInput::new(),
            field: Field::Source,
            texts: Default::default(),
            dest_kept: String::new(),
            dest_typed: false,
            ask: None,
            importing: None,
            report: None,
            message: None,
            completions: Vec::new(),
            more: 0,
            highlighted: None,
            no_dialog: false,
            asking: false,
            fresh_sandbox: None,
            fresh_kept: false,
            hub: None,
            #[cfg(test)]
            fresh_brand_rect: None,
            #[cfg(test)]
            fresh_pill_rect: None,
            #[cfg(test)]
            fresh_notice_rect: None,
            #[cfg(test)]
            sample_preview_rect: None,
            #[cfg(test)]
            sample_dest_rect: None,
            hits: Hits::default(),
        };
        welcome.texts[0] = welcome.tilde(&default_dir);
        welcome
    }

    /// Destination path for the currently selected sample library.
    pub(super) fn sample_dir(&self) -> PathBuf {
        self.sample_base.with_file_name(self.sample_kind.dir_name())
    }

    /// Selects a sample library inside `Choice::Sample`, clearing any stale message.
    pub(super) fn select_sample(&mut self, kind: delve::sample::SampleKind) -> WelcomeDid {
        if self.sample_kind == kind {
            return WelcomeDid::Nothing;
        }
        self.sample_kind = kind;
        self.message = None;
        WelcomeDid::Redraw
    }

    /// The choice whose box is open, if one is.
    pub fn box_open(&self) -> Option<Choice> {
        self.open.then_some(self.picked)
    }

    /// Whether a path box is open and taking keys (it takes dictation).
    pub fn wants_ime(&self) -> bool {
        self.open && self.picked != Choice::Sample && self.importing.is_none() && self.report.is_none()
    }

    /// The running import's count, for the thread that runs it.
    pub fn progress(&self) -> Option<Arc<Progress>> {
        self.importing.clone()
    }

    /// Import's first box: the notes folder.
    pub fn source_text(&self) -> &str {
        match self.field {
            Field::Source => self.input.as_str(),
            Field::Dest => self.other.as_str(),
        }
    }

    /// Import's second box: the new library.
    pub fn dest_text(&self) -> &str {
        match self.field {
            Field::Source => self.other.as_str(),
            Field::Dest => self.input.as_str(),
        }
    }
}

/// What the tests read of the screen.
#[cfg(test)]
impl Welcome {
    pub fn looked(&self) -> &Path {
        &self.looked
    }

    pub fn why(&self) -> Why {
        self.why
    }

    pub fn picked(&self) -> Choice {
        self.picked
    }

    /// The path box's text (the one with the keys).
    pub fn text(&self) -> &str {
        self.input.as_str()
    }

    pub fn input(&self) -> &TextInput {
        &self.input
    }

    /// The message line, if one shows: its lead and the rest.
    pub fn message(&self) -> Option<String> {
        self.message.as_ref().map(|m| format!("{} {}", m.lead, m.rest))
    }

    /// Tab's matches under the box.
    pub fn completions(&self) -> &[String] {
        &self.completions
    }

    pub fn highlighted(&self) -> Option<usize> {
        self.highlighted
    }

    /// Where the path box was drawn last (logical pixels).
    pub fn input_rect(&self) -> Option<Rect> {
        self.hits.input.map(|h| h.rect)
    }

    /// Where Import's other box was drawn last (logical pixels).
    pub fn other_rect(&self) -> Option<Rect> {
        self.hits.other.map(|h| h.rect)
    }

    /// Where a choice's row was drawn last (logical pixels).
    pub fn row_rect(&self, choice: Choice) -> Option<Rect> {
        self.hits.rows[choice.index()]
    }

    /// Where the box's main button (Create, Open, Import, Open it) was drawn last.
    pub fn button_rect(&self) -> Option<Rect> {
        self.hits.button
    }

    /// Where the message line was drawn last.
    pub fn message_rect(&self) -> Option<Rect> {
        self.hits.message
    }

    /// Where the Choose folder… button was drawn last.
    pub fn choose_rect(&self) -> Option<Rect> {
        self.hits.choose
    }

    /// An import is running.
    pub fn importing(&self) -> bool {
        self.importing.is_some()
    }

    /// Which of Import's boxes has the keys.
    pub fn field(&self) -> Field {
        self.field
    }

    /// The finished import's report, while it shows.
    pub fn report(&self) -> Option<&ImportReport> {
        self.report.as_ref()
    }

    /// The selected sample library inside `Choice::Sample`.
    pub fn sample_kind(&self) -> delve::sample::SampleKind {
        self.sample_kind
    }

    /// Where a sample library tab was drawn last (logical pixels).
    pub fn sample_tab_rect(&self, kind: delve::sample::SampleKind) -> Option<Rect> {
        self.hits.sample_tabs[kind.index()]
    }

    /// Where the sample preview card was drawn last (logical pixels).
    pub fn sample_preview_rect(&self) -> Option<Rect> {
        self.sample_preview_rect
    }

    /// Where the sample destination note was drawn last (logical pixels).
    #[allow(dead_code)]
    pub fn sample_dest_rect(&self) -> Option<Rect> {
        self.sample_dest_rect
    }
}

impl Welcome {
    /// `path` with the home folder as `~`.
    fn tilde(&self, path: &Path) -> String {
        let home = self.home.as_path();
        if home.is_absolute() && home != Path::new("/") {
            if let Ok(rest) = path.strip_prefix(home) {
                return if rest.as_os_str().is_empty() { "~".into() } else { format!("~/{}", rest.display()) };
            }
        }
        path.display().to_string()
    }

    /// Typed text as a path: `~` is the home folder.
    fn expand(&self, raw: &str) -> PathBuf {
        if raw == "~" {
            return self.home.clone();
        }
        match raw.strip_prefix("~/") {
            Some(rest) => self.home.join(rest),
            None => PathBuf::from(raw),
        }
    }

    /// The notice's title, its sentence, and its one line for a small window.
    fn notice(&self) -> (&'static str, String, String) {
        if let Some(root) = &self.fresh_sandbox {
            let path = self.tilde(root);
            let exit = if self.fresh_kept { "kept on exit" } else { "deleted on exit" };
            let ret = if self.can_return() { " Press Esc to return to your map." } else { "" };
            let ret_short = if self.can_return() { " · Esc returns" } else { "" };
            return (
                "New-user test mode (sandboxed)",
                format!("Blank config, settings, and data in {path} — {exit}. Your real library and config are untouched.{ret}"),
                format!("New-user test mode (sandboxed) · {path} ({exit}){ret_short}"),
            );
        }
        if let Some(hub) = &self.hub {
            let path = self.tilde(&hub.active);
            return (
                "Library Hub",
                format!("Open now: {path}. Pick an action below, or press Esc to return to your map."),
                format!("Library Hub · {path} · Esc returns"),
            );
        }
        let path = self.tilde(&self.looked);
        match self.why {
            Why::Default => (
                "No library yet",
                format!("Nothing was set with --dir, DELVE_DIR or config.toml, so Delve looked in its default folder, {path}, and found none there."),
                format!("No library yet · looked in {path}"),
            ),
            Why::Set(from) => ("No library at that folder", format!("{path} (from {from}) has no pages/, README.md or thoughts/."), format!("No library at the {from} folder, {path}")),
            Why::Gone => {
                let gone = if self.looked.exists() { "and it isn't a library any more" } else { "and that folder is gone" };
                ("Your last library isn't there", format!("Delve last opened {path}, {gone}. Pick another, or make a new one."), format!("Your last library, {path}, isn't there"))
            }
        }
    }

    /// A key while the welcome screen has the window.
    pub fn key(&mut self, key: &Key, text: Option<&str>, ctrl: bool, shift: bool, paste: &dyn Fn() -> Option<String>) -> WelcomeDid {
        if !self.open {
            return self.choice_key(key, ctrl, shift);
        }
        // Keys wait for a running import.
        if self.importing.is_some() {
            return WelcomeDid::Nothing;
        }
        if self.report.is_some() {
            return match key {
                Key::Named(NamedKey::Escape) => self.close(),
                Key::Named(NamedKey::Enter) => self.act(),
                _ => WelcomeDid::Nothing,
            };
        }
        if self.picked == Choice::Sample {
            return match key {
                Key::Named(NamedKey::Escape) => self.close(),
                Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::Tab) => self.select_sample(self.sample_kind.other()),
                Key::Named(NamedKey::Enter) => self.try_sample(shift && self.can_return()),
                _ => WelcomeDid::Nothing,
            };
        }
        let import = self.picked == Choice::Import;
        match key {
            Key::Named(NamedKey::Escape) => self.close(),
            Key::Named(NamedKey::Enter) if import && self.field == Field::Source => {
                self.take_highlighted();
                self.go_to(Field::Dest)
            }
            Key::Named(NamedKey::Enter) => self.act_with(shift),
            Key::Named(NamedKey::ArrowDown) if import => self.go_to(Field::Dest),
            Key::Named(NamedKey::ArrowUp) if import => self.go_to(Field::Source),
            Key::Named(NamedKey::Tab) => {
                self.complete();
                self.follow();
                WelcomeDid::Redraw
            }
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("o") => self.ask(),
            _ => match self.input.key(key, text, ctrl, shift, paste) {
                InputAction::Changed => {
                    self.edited();
                    WelcomeDid::Redraw
                }
                InputAction::Moved => WelcomeDid::Redraw,
                InputAction::Copy(copied) => WelcomeDid::Copy(copied),
                InputAction::Cut(cut) => {
                    self.edited();
                    WelcomeDid::Copy(cut)
                }
                InputAction::Ignored => WelcomeDid::Nothing,
            },
        }
    }

    /// The four choices' keys: ↑↓ (and ←→) or 1–4 pick, Enter opens; Esc returns
    /// to the active map when opened as the Library Hub.
    fn choice_key(&mut self, key: &Key, ctrl: bool, shift: bool) -> WelcomeDid {
        if self.has_hub_list() {
            return self.hub_key(key, ctrl, shift);
        }
        let at = self.picked.index();
        match key {
            Key::Named(NamedKey::Escape) if self.can_return() && self.importing.is_none() => WelcomeDid::Cancel,
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowLeft) => self.pick(Choice::ALL[at.saturating_sub(1)]),
            Key::Named(NamedKey::ArrowDown | NamedKey::ArrowRight) => self.pick(Choice::ALL[(at + 1).min(3)]),
            Key::Named(NamedKey::Enter) => self.open_box(),
            Key::Character(c) if !ctrl => match c.as_str() {
                "1" | "2" | "3" | "4" => self.pick(Choice::ALL[c.as_bytes()[0] as usize - b'1' as usize]),
                _ => WelcomeDid::Nothing,
            },
            _ => WelcomeDid::Nothing,
        }
    }

    fn pick(&mut self, choice: Choice) -> WelcomeDid {
        if self.picked == choice {
            return WelcomeDid::Nothing;
        }
        self.picked = choice;
        WelcomeDid::Redraw
    }

    /// The picked choice's box, in place under its row.
    fn open_box(&mut self) -> WelcomeDid {
        self.open = true;
        self.clear_list();
        self.message = None;
        self.ask = None;
        self.report = None;
        self.field = Field::Source;
        self.input = TextInput::with_text(self.texts[self.picked.index()].clone());
        if self.picked == Choice::Import {
            self.other = TextInput::with_text(self.dest_kept.clone());
            self.follow();
        }
        WelcomeDid::Redraw
    }

    /// Back to the four choices; the boxes keep their text for next time.
    /// (Back from an import's report keeps the new library on disk.)
    fn close(&mut self) -> WelcomeDid {
        if self.field == Field::Dest {
            std::mem::swap(&mut self.input, &mut self.other);
            self.field = Field::Source;
        }
        self.texts[self.picked.index()] = self.input.as_str().to_string();
        if self.picked == Choice::Import {
            self.dest_kept = self.other.as_str().to_string();
        }
        self.open = false;
        self.message = None;
        self.ask = None;
        self.report = None;
        self.clear_list();
        WelcomeDid::Redraw
    }

    /// Import's other box gets the keys.
    fn go_to(&mut self, field: Field) -> WelcomeDid {
        self.clear_list();
        if self.field == field {
            return WelcomeDid::Nothing;
        }
        std::mem::swap(&mut self.input, &mut self.other);
        self.field = field;
        WelcomeDid::Redraw
    }

    fn clear_list(&mut self) {
        self.completions.clear();
        self.more = 0;
        self.highlighted = None;
    }

    /// The text changed: the old matches, message and ask are stale; the
    /// new library box follows the notes folder until it's typed in.
    fn edited(&mut self) {
        self.clear_list();
        self.message = None;
        self.ask = None;
        if self.picked == Choice::Import {
            match self.field {
                Field::Source => self.follow(),
                Field::Dest => self.dest_typed = !self.input.as_str().trim().is_empty(),
            }
        }
    }

    /// Import's new library box: `<notes folder>-delve` beside it, while
    /// it hasn't been typed in.
    fn follow(&mut self) {
        if self.picked != Choice::Import || self.dest_typed {
            return;
        }
        let src = self.source_text().trim().trim_end_matches('/');
        let dest = if src.is_empty() || src == "~" { String::new() } else { format!("{src}-delve") };
        match self.field {
            Field::Source => self.other.set_text(dest),
            Field::Dest => self.input.set_text(dest),
        }
    }

    /// Import's notes folder box set (by the dialog or a drop).
    fn set_source(&mut self, text: String) {
        match self.field {
            Field::Source => self.input.set_text(text),
            Field::Dest => self.other.set_text(text),
        }
        self.clear_list();
        self.message = None;
        self.ask = None;
        self.follow();
    }

    fn ask(&mut self) -> WelcomeDid {
        if self.asking {
            return WelcomeDid::Nothing;
        }
        self.asking = true;
        WelcomeDid::AskFolder
    }

    pub fn refuse(&mut self, lead: &str, rest: String) -> WelcomeDid {
        self.message = Some(Msg::new(Tone::Refused, lead, rest));
        WelcomeDid::Redraw
    }

    /// The highlighted match, if one is, into the box.
    fn take_highlighted(&mut self) {
        if let Some(pick) = self.highlighted.and_then(|i| self.completions.get(i)).cloned() {
            self.input.set_text(pick);
            self.follow();
        }
        self.clear_list();
    }

    /// Enter in the box: Create makes the library (asking first in a
    /// folder that isn't empty), Open checks the folder (the highlighted
    /// match, or the typed path), Sample copies and opens the sample,
    /// Import runs, and its report opens the new library.
    fn act(&mut self) -> WelcomeDid {
        self.act_with(false)
    }

    fn act_with(&mut self, new_window: bool) -> WelcomeDid {
        if let Some(report) = &self.report {
            return WelcomeDid::Open(report.dest.clone());
        }
        match self.picked {
            Choice::Sample => return self.try_sample(new_window && self.can_return()),
            Choice::Import => return self.run_import(),
            Choice::Create | Choice::Open => {}
        }
        self.take_highlighted();
        let raw = self.input.as_str().trim().to_string();
        if raw.is_empty() {
            return self.refuse("No folder:", "type one, or choose one with Ctrl+O.".into());
        }
        let path = self.expand(&raw);
        if !path.is_absolute() {
            return self.refuse("Not a full path:", format!("{raw} needs to start with / or ~/."));
        }
        match self.picked {
            Choice::Create => self.create(path, new_window),
            Choice::Open => match self.open_refusal(&path) {
                None => {
                    if new_window {
                        WelcomeDid::OpenNewWindow(path)
                    } else {
                        WelcomeDid::Open(path)
                    }
                }
                Some((msg, notes)) => {
                    // Import's box then starts at that folder.
                    if notes && self.texts[Choice::Import.index()].is_empty() {
                        self.texts[Choice::Import.index()] = self.tilde(&path);
                    }
                    self.message = Some(msg);
                    WelcomeDid::Redraw
                }
            },
            Choice::Sample | Choice::Import => WelcomeDid::Nothing,
        }
    }

    /// Create: `init_library` there, refusing a library with its words; a
    /// folder that holds anything is asked about first (9.6c, Dec 8 2026),
    /// and the second Enter on it goes ahead.
    fn create(&mut self, path: PathBuf, new_window: bool) -> WelcomeDid {
        if let Err(why) = delve::init::refuse_library(&path) {
            return self.refuse("Can't create:", why);
        }
        if self.ask_first(&path) {
            return WelcomeDid::Redraw;
        }
        self.ask = None;
        match crate::cli::init::init_library(&path, true) {
            Ok(_) => {
                if new_window {
                    WelcomeDid::OpenNewWindow(path)
                } else {
                    WelcomeDid::Open(path)
                }
            }
            Err(why) => self.refuse("Can't create:", why),
        }
    }

    /// Create's and Import's ask before making a library in a folder that
    /// holds anything (decided Dec 8 and Dec 9 2026): the first Enter on
    /// `path` asks (true), the next Enter on it goes ahead (false).
    fn ask_first(&mut self, path: &Path) -> bool {
        if self.ask.as_deref() == Some(path) {
            return false;
        }
        let Some((files, folders)) = holds(path) else { return false };
        let rest = "make the library inside it anyway? Enter again makes it.".to_string();
        self.message = Some(Msg::new(Tone::Info, &format!("This folder has {}:", entries_words(files, folders)), rest));
        self.ask = Some(path.to_path_buf());
        true
    }

    /// Try a sample library: copies the selected sample out of the binary,
    /// unless a copy is there already (opened as it is), then opens it in
    /// place or in a new window (Hub mode).
    fn try_sample(&mut self, new_window: bool) -> WelcomeDid {
        let dir = self.sample_dir();
        if new_window
            && self.hub.as_ref().is_some_and(|h| {
                let canon = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
                canon == h.active_canon
            })
        {
            return self.refuse("Already open:", "This library is already open in this window.".into());
        }
        match self.sample_kind.copy_to(&dir) {
            Ok(fresh) => {
                if new_window {
                    WelcomeDid::OpenNewWindow(dir)
                } else {
                    WelcomeDid::OpenSample { dir, fresh }
                }
            }
            Err(why) => self.refuse("Can't copy the sample:", why),
        }
    }

    /// Import: both boxes checked as paths, a New library folder that
    /// holds anything asked about first, as Create does (one that's a
    /// library already is the import's to refuse), then run off the
    /// window's thread.
    fn run_import(&mut self) -> WelcomeDid {
        self.take_highlighted();
        let (src_raw, dest_raw) = (self.source_text().trim().to_string(), self.dest_text().trim().to_string());
        if src_raw.is_empty() {
            return self.refuse("No notes folder:", "type one, or choose one with Ctrl+O.".into());
        }
        if dest_raw.is_empty() {
            return self.refuse("No new library folder:", "type where the new library goes.".into());
        }
        let (src, dest) = (self.expand(&src_raw), self.expand(&dest_raw));
        for (raw, path) in [(&src_raw, &src), (&dest_raw, &dest)] {
            if !path.is_absolute() {
                return self.refuse("Not a full path:", format!("{raw} needs to start with / or ~/."));
            }
        }
        if delve::init::refuse_library(&dest).is_ok() && self.ask_first(&dest) {
            return WelcomeDid::Redraw;
        }
        self.ask = None;
        self.message = None;
        self.importing = Some(Arc::new(Progress::default()));
        WelcomeDid::Import { src, dest }
    }

    /// The import ended: its report shows, or why it failed, with both
    /// boxes as they were.
    pub fn imported(&mut self, result: Result<ImportReport, String>) -> WelcomeDid {
        self.importing = None;
        match result {
            Ok(report) => {
                self.message = None;
                self.report = Some(report);
                WelcomeDid::Redraw
            }
            Err(why) => self.refuse("Can't import:", why),
        }
    }

    /// Why `path` can't be opened, if it can't, and whether it holds notes
    /// to import: a library has `pages/` (or is a research folder,
    /// `thoughts/`); a bare `README.md` isn't enough here, so a vault with
    /// one is offered Import, not opened near-empty.
    fn open_refusal(&self, path: &Path) -> Option<(Msg, bool)> {
        let shown = self.tilde(path);
        if !path.exists() {
            return Some((Msg::new(Tone::Refused, "Not there:", format!("{shown} doesn't exist.")), false));
        }
        if !path.is_dir() {
            return Some((Msg::new(Tone::Refused, "Not a folder:", format!("{shown} is a file.")), false));
        }
        if crate::graph::is_library(path) || path.join("thoughts").is_dir() {
            return None;
        }
        let offer = "import them into a new library with Import (4).";
        let notes = match markdown_notes(path, MD_COUNT_CAP) {
            (0, _) => String::new(),
            (1, false) => " It holds 1 Markdown note: import it into a new library with Import (4).".into(),
            (n, false) => format!(" It holds {} Markdown notes: {offer}", thousands(n)),
            (n, true) => format!(" It holds over {} Markdown notes: {offer}", thousands(n)),
        };
        let has = !notes.is_empty();
        Some((Msg::new(Tone::Refused, "Not a library:", format!("{shown} has no pages/ or thoughts/ folder.{notes}")), has))
    }

    /// Tab: completes the folder name at the end of the box. A unique match
    /// fills it; several fill their common part and list up to five below;
    /// Tab again moves the highlight through them.
    fn complete(&mut self) {
        if !self.completions.is_empty() {
            self.highlighted = Some(self.highlighted.map_or(0, |i| (i + 1) % self.completions.len()));
            return;
        }
        // What was said was about the text before.
        self.message = None;
        self.ask = None;
        let mut raw = self.input.as_str().to_string();
        if raw.is_empty() || raw == "~" {
            raw = "~/".into();
        }
        let Some(cut) = raw.rfind('/') else { return };
        let (parent_raw, prefix) = (raw[..=cut].to_string(), raw[cut + 1..].to_string());
        let parent = self.expand(&parent_raw);
        let Ok(entries) = std::fs::read_dir(&parent) else {
            self.message = Some(Msg::new(Tone::Info, "No folder:", format!("{parent_raw} doesn't exist.")));
            return;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(&prefix) && (prefix.starts_with('.') || !n.starts_with('.')))
            .collect();
        names.sort();
        match names.as_slice() {
            [] => self.message = Some(Msg::new(Tone::Info, "No match:", format!("no folder in {parent_raw} starts with \"{prefix}\"."))),
            [one] => self.input.set_text(format!("{parent_raw}{one}/")),
            many => {
                let common = common_prefix(many);
                if common.len() > prefix.len() {
                    self.input.set_text(format!("{parent_raw}{common}"));
                }
                self.completions = many.iter().take(COMPLETIONS).map(|n| format!("{parent_raw}{n}/")).collect();
                self.more = many.len().saturating_sub(COMPLETIONS);
                self.highlighted = None;
            }
        }
        if self.picked == Choice::Import && self.field == Field::Dest {
            self.dest_typed = true;
        }
    }

    /// Dictation (`Ime::Commit`): into the path box with the keys. True: taken.
    pub fn ime(&mut self, text: &str) -> bool {
        if !self.wants_ime() {
            return false;
        }
        if self.input.insert_single_line(text) {
            self.edited();
        }
        true
    }

    /// Where the folder dialog opens: the box's folder (Import's notes
    /// folder), or the nearest one above it that's there, else the home folder.
    pub fn dialog_start(&self) -> PathBuf {
        let typed = self.expand(self.source_text().trim());
        typed.ancestors().find(|p| p.is_absolute() && p.is_dir()).map_or_else(|| self.home.clone(), Path::to_path_buf)
    }

    /// The folder dialog answered: a pick fills the box (Import's notes
    /// folder; and Open opens it); a cancel leaves it; no dialog says so.
    pub fn chosen(&mut self, chosen: Chosen) -> WelcomeDid {
        self.asking = false;
        match chosen {
            Chosen::Cancelled => WelcomeDid::Nothing,
            Chosen::NoDialog => {
                self.no_dialog = true;
                self.message = Some(Msg::new(Tone::Info, "No folder dialog on this desktop.", "Type the path; Tab completes it.".into()));
                WelcomeDid::Redraw
            }
            Chosen::Picked(_) if !self.wants_ime() => WelcomeDid::Nothing,
            Chosen::Picked(path) => {
                self.no_dialog = false;
                let shown = self.tilde(&path);
                if self.picked == Choice::Import {
                    self.set_source(shown);
                    return WelcomeDid::Redraw;
                }
                self.input.set_text(shown);
                self.edited();
                match self.picked {
                    Choice::Open => self.act(),
                    Choice::Create | Choice::Sample | Choice::Import => WelcomeDid::Redraw,
                }
            }
        }
    }

    /// A folder dropped on the window (macOS, X11 and Wayland; winit 0.31
    /// adds drop on Wayland): it fills the box
    /// (Import's notes folder), Open's when no path box is open. Not while
    /// an import runs or its report shows.
    pub fn dropped(&mut self, path: &Path) -> WelcomeDid {
        if self.importing.is_some() || self.report.is_some() {
            return WelcomeDid::Nothing;
        }
        if !self.wants_ime() {
            self.picked = Choice::Open;
            self.set_hub_choice(Choice::Open);
            self.open_box();
        }
        let shown = self.tilde(path);
        if self.picked == Choice::Import {
            self.set_source(shown);
        } else {
            self.input.set_text(shown);
            self.edited();
        }
        WelcomeDid::Redraw
    }
}

/// "2 files and 1 folder", "3 folders", "1 file".
fn entries_words(files: usize, folders: usize) -> String {
    let count = |n: usize, one: &str, many: &str| format!("{} {}", thousands(n), if n == 1 { one } else { many });
    match (files, folders) {
        (f, 0) => count(f, "file", "files"),
        (0, d) => count(d, "folder", "folders"),
        (f, d) => format!("{} and {}", count(f, "file", "files"), count(d, "folder", "folders")),
    }
}

/// `n` with commas: 5,000.
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The longest start all `names` share.
fn common_prefix(names: &[String]) -> String {
    let first = &names[0];
    let mut end = first.len();
    for name in &names[1..] {
        end = first.char_indices().zip(name.chars()).find(|((_, a), b)| a != b).map_or(end.min(name.len()), |((i, _), _)| i.min(end));
    }
    first[..end].to_string()
}
