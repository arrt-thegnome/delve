//! The Files pane (Ctrl+Shift+F, step 10.2b-2): the library's `files/`
//! folder as a list, built like HEALTH's Strays. It has the notes' place
//! (and This link's), or, in a window with no side panel, a box over the
//! map as HEALTH's (`files_pane/draw.rs`).
//!
//! The rows come from `files::list` and `files::uses`: the files nothing
//! names first (UNLINKED), then the rest (USED, with web pages' kept
//! copies, `kept.rs`, and any that has highlights), each by name. ↑ ↓
//! choose a row and the map goes to its file's first page (one no page
//! names leaves it where it is); Tab goes to the chosen file's next page,
//! round to the first. Enter opens the file in its system app, O the
//! folder in the file manager (both queued for the App, `open_file`, as a
//! chip's click is). Esc or Ctrl+Shift+F closes; Ctrl+E gives way to
//! writing. The pane has every other key while it's open, as HEALTH has.
//! The rows are read again when it opens and whenever the library
//! reloads, the chosen row kept on the same file name.
//!
//! 10.2b-3 gave it its actions (`files_pane/act.rs`): Space marks, Del
//! sends the marked files (or the chosen one) to the system trash, F2
//! renames in a box on the row, Ctrl+N adds through the system's file
//! dialog, Ctrl+Z undoes; and the chosen file's preview above the rows
//! (`files_pane/preview.rs`). A attaches the chosen file to a page
//! (`files_pane/attach.rs`): a box starts with the centre page's title.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Instant, SystemTime};

use winit::keyboard::{Key, NamedKey};

use super::side_pane::PanePress;
use super::text_input::{InputHit, TextInput};
use super::{Scene, Selection};
use crate::graph::Graph;
use crate::plex::Rect;

mod act;
mod attach;
mod draw;
mod kept;
mod preview;
mod shots;

pub use act::Picked;
pub(super) use preview::MONTHS;
#[cfg(test)]
pub use act::fake_trash;
#[cfg(test)]
pub(crate) use draw::contrasts;

/// Page Up/Down's scroll, as HEALTH's.
const PAGE_STEP: f32 = 240.0;

/// One file in `files/`, as the pane lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    /// In bytes.
    pub size: u64,
    /// The pages that name it (its `file:` line or an `![[name]]`), each
    /// once, by title: the first is where ↑ ↓ take the map.
    pub pages: Vec<String>,
    /// When it last changed (the preview's "Added").
    pub modified: Option<SystemTime>,
    /// A page has it as its `file:`, and one names it in its text.
    pub as_file: bool,
    pub in_text: bool,
    /// Its highlights file's highlights (None: it has none; 10.2e-2b-2).
    pub highlights: Option<usize>,
    /// The web links it's the kept copy of (`files-web.txt`), each once,
    /// with its day.
    pub copies: Vec<delve::files::Copy>,
}

/// F2's box on the chosen row: the name being written.
#[derive(Debug, Clone)]
pub struct Renaming {
    /// The name it had.
    pub old: String,
    pub input: TextInput,
    /// As last drawn (layout pixels): where a click puts the caret.
    pub hit: Option<InputHit>,
}

/// The pane while it's open.
#[derive(Debug, Clone)]
pub struct Pane {
    /// Unlinked first, then used; each part by name.
    pub rows: Vec<Row>,
    /// The chosen row.
    pub chosen: usize,
    /// Tab's place among the chosen file's pages.
    pub page: usize,
    /// Logical pixels scrolled down, and the most.
    pub scroll: f32,
    pub scroll_max: f32,
    /// The chosen row changed: the next frame scrolls it into view.
    pub follow: bool,
    /// As last drawn: each row shown whole, where a click chooses it
    /// (layout pixels).
    pub hits: Vec<(Rect, usize)>,
    /// Space's marks, by file name.
    pub marks: BTreeSet<String>,
    /// Del asked; a second Del before this sends the files to the trash.
    pub del_asked: Option<Instant>,
    /// F2's box, while it's open.
    pub renaming: Option<Renaming>,
    /// A's box, while it's open (`attach.rs`).
    pub attaching: Option<attach::Attaching>,
    /// Ctrl+N asked for the file dialog; the App opens it (`take_files_pick`).
    pub want_pick: bool,
    /// The preview's height, the tallest among these rows, and the text
    /// width and sizes it was found at (`files_preview_h`; a reload clears it).
    pub preview_h: Option<([u32; 3], f32)>,
}

impl Pane {
    /// Every file's size, added up.
    pub fn total(&self) -> u64 {
        self.rows.iter().map(|r| r.size).sum()
    }
}

/// The rows for `dir`'s `files/`, as the pane lists them. No folder: none
/// (and none is made).
pub fn rows_of(graph: &Graph, dir: &Path) -> Vec<Row> {
    let (uses, record) = (delve::files::uses(graph, dir), delve::files::copies(dir));
    let title = |id: &String| graph.thoughts.get(id).map(|t| t.title.to_lowercase()).unwrap_or_default();
    let mut rows: Vec<Row> = delve::files::list(dir)
        .into_iter()
        .map(|f| {
            let used = uses.get(&f.name).map(Vec::as_slice).unwrap_or_default();
            let mut pages: Vec<String> = used.iter().map(|(id, _)| id.clone()).collect();
            pages.sort_by(|a, b| (title(a), a).cmp(&(title(b), b)));
            pages.dedup();
            let as_file = used.iter().any(|(_, how)| *how == delve::files::How::File);
            let in_text = used.iter().any(|(_, how)| *how == delve::files::How::Embed);
            let highlights = delve::highlights::path(dir, &f.name).is_file().then(|| delve::highlights::read(dir, &f.name).map_or(0, |h| h.list.len()));
            let copies = kept::copies_in(&record, &f.name);
            Row { name: f.name, size: f.size, pages, modified: f.modified, as_file, in_text, highlights, copies }
        })
        .collect();
    // (`list` is by name already; a stable sort keeps it within each part.)
    rows.sort_by_key(|r| !r.unlinked());
    rows
}

impl Scene {
    pub fn files_open(&self) -> bool {
        self.files_pane.is_some()
    }

    /// Ctrl+Shift+F, or the files cap: opens the pane, or closes it. False
    /// when it couldn't open.
    pub fn toggle_files(&mut self, now: Instant) -> bool {
        if self.files_pane.is_some() {
            self.close_files();
            return true;
        }
        self.open_files(now)
    }

    /// Opens the pane in the notes' place, as HEALTH opens (not over a
    /// box, a model list or the menu; the chat goes if nothing was said in
    /// it; text being written is saved first; the other panes in that
    /// place close). The first row is chosen and the map follows it.
    pub fn open_files(&mut self, now: Instant) -> bool {
        if self.modal_refuses_panes() {
            return false;
        }
        if self.chat_waiting() {
            self.say("The chat is still answering: Esc stops it, or wait, then open the files".into(), true);
            return false;
        }
        if self.chat.as_ref().is_some_and(|p| !p.chat.turns.is_empty()) {
            self.say("The chat is open: close it first (Ctrl+J), then open the files".into(), true);
            return false;
        }
        if !self.end_edit() {
            return false;
        }
        if self.chat.is_some() {
            self.toggle_chat();
        }
        self.close_properties_under_pane();
        self.close_debrief();
        self.close_settings();
        self.close_studio();
        self.close_health();
        self.close_doc_panes();
        self.run_log = None;
        self.modal_close(crate::scene::Modal::Status);
        self.player_gives_way();
        self.keys_to_map();
        let rows = rows_of(&self.graph, &self.dir);
        self.files_pane = Some(Pane { rows, chosen: 0, page: 0, scroll: 0.0, scroll_max: 0.0, follow: true, hits: Vec::new(), marks: BTreeSet::new(), del_asked: None, renaming: None, attaching: None, want_pick: false, preview_h: None });
        self.ripples.clear();
        self.relayout();
        self.say("Opened the files · ↑↓ walks the rows; the map follows".into(), false);
        self.files_follow(now);
        true
    }

    /// Esc or Ctrl+Shift+F: the notes come back.
    pub fn close_files(&mut self) {
        if self.files_pane.take().is_some() {
            self.notes = None;
            self.relayout();
        }
    }

    /// The library reloaded (a page edit, a sync): the rows are read again,
    /// the chosen row kept on the same file where it's still there, and a
    /// mark kept only on a name still listed. The map doesn't move.
    pub(super) fn files_reload(&mut self) {
        let rows = rows_of(&self.graph, &self.dir);
        let Some(pane) = self.files_pane.as_mut() else { return };
        let marked = pane.marks.len();
        pane.marks.retain(|m| rows.iter().any(|r| &r.name == m));
        let name = pane.rows.get(pane.chosen).map(|r| r.name.clone());
        let at = name.and_then(|n| rows.iter().position(|r| r.name == n));
        // The chosen file or a marked one gone: Del's ask named other files.
        if at.is_none() || pane.marks.len() != marked {
            pane.del_asked = None;
        }
        if at != Some(pane.chosen) {
            pane.follow = true;
        }
        pane.chosen = at.unwrap_or(pane.chosen).min(rows.len().saturating_sub(1));
        pane.page = pane.page.min(rows.get(pane.chosen).map_or(0, |r| r.pages.len().saturating_sub(1)));
        pane.rows = rows;
        pane.preview_h = None;
    }

    /// The chosen file's row.
    pub fn files_chosen(&self) -> Option<&Row> {
        let pane = self.files_pane.as_ref()?;
        pane.rows.get(pane.chosen)
    }

    /// The map goes to the chosen file's page at Tab's place (its first
    /// after ↑ ↓), as HEALTH's rows do. An unlinked file: nothing moves.
    fn files_follow(&mut self, now: Instant) {
        let Some(pane) = self.files_pane.as_ref() else { return };
        let Some(id) = pane.rows.get(pane.chosen).and_then(|r| r.pages.get(pane.page)).cloned() else { return };
        if self.graph.get(&id).is_none() {
            return;
        }
        if id != self.focus {
            self.go(&id, now, true);
        }
        self.selection = Selection::Center;
    }

    /// Row `at`, and the map with it.
    pub fn files_choose(&mut self, at: usize, now: Instant) {
        let Some(pane) = self.files_pane.as_mut() else { return };
        if pane.rows.is_empty() {
            return;
        }
        let at = at.min(pane.rows.len() - 1);
        pane.follow = true;
        // Another row: F2's box goes, keeping the name, and Del's ask (it
        // named the files of the row it was asked on).
        if at != pane.chosen {
            pane.renaming = None;
            pane.attaching = None;
            pane.del_asked = None;
        }
        if at != pane.chosen {
            pane.chosen = at;
            pane.page = 0;
            self.files_follow(now);
        }
    }

    /// Tab: the chosen file's next page (round to the first). An unlinked
    /// file says there's none.
    fn files_next_page(&mut self, now: Instant) {
        let Some(row) = self.files_chosen().cloned() else { return };
        if row.pages.is_empty() {
            self.say(format!("No page names {}: Tab goes to a used file's pages", row.name), false);
            return;
        }
        if let Some(pane) = self.files_pane.as_mut() {
            pane.page = (pane.page + 1) % row.pages.len();
        }
        self.files_follow(now);
    }

    /// Enter: the chosen file in its system app (as a chip's click).
    fn files_open_chosen(&mut self) {
        match self.files_chosen().map(|r| r.name.clone()) {
            Some(name) => {
                self.open_chip(&name);
            }
            None => self.say("No file to open: files/ is empty".into(), false),
        }
    }

    /// O: the `files/` folder in the file manager (the same call, on the
    /// folder). With no folder it says so and makes none.
    fn files_open_folder(&mut self) {
        let dir = delve::files::files_dir(&self.dir);
        if !dir.is_dir() {
            self.say("This library has no files/ folder yet: paste a file while writing, or use delve files add".into(), false);
            return;
        }
        self.note_links.open_file = Some(dir);
        self.say("Opened files/ in the file manager".into(), false);
    }

    /// A key while the pane is open; it takes them all (F2's box first,
    /// while it's open).
    pub fn files_key(&mut self, press: &PanePress) {
        let (key, ctrl, shift, alt, now) = (press.key, press.ctrl, press.shift, press.alt, press.now);
        if self.files_rename_key(press) || self.files_attach_key(press) {
            return;
        }
        // A first Del asks; any other key calls it off.
        if !matches!(key, Key::Named(NamedKey::Delete)) {
            if let Some(pane) = self.files_pane.as_mut() {
                pane.del_asked = None;
            }
        }
        let Some(pane) = self.files_pane.as_ref() else { return };
        let (at, count) = (pane.chosen, pane.rows.len());
        let plain = !ctrl && !alt;
        let letter = |l: &str| matches!(key, Key::Character(c) if c.eq_ignore_ascii_case(l));
        match key {
            k if super::caps::is_space(k) && plain => self.files_toggle_mark(),
            Key::Named(NamedKey::Delete) if plain && !shift => self.files_del(now),
            Key::Named(NamedKey::F2) if plain && !shift => self.files_start_rename(),
            Key::Character(_) if ctrl && !shift && !alt && letter("n") => self.files_ask_pick(),
            Key::Character(_) if ctrl && !shift && !alt && letter("z") => self.undo(),
            Key::Named(NamedKey::Escape) => self.close_files(),
            Key::Named(NamedKey::ArrowUp) => self.files_choose(at.saturating_sub(1), now),
            Key::Named(NamedKey::ArrowDown) => self.files_choose(at + 1, now),
            Key::Named(NamedKey::Home) => self.files_choose(0, now),
            Key::Named(NamedKey::End) => self.files_choose(count.saturating_sub(1), now),
            Key::Named(NamedKey::PageUp) => self.files_scroll(-PAGE_STEP),
            Key::Named(NamedKey::PageDown) => self.files_scroll(PAGE_STEP),
            Key::Named(NamedKey::Tab) if plain && !shift => self.files_next_page(now),
            Key::Named(NamedKey::Enter) if plain => self.files_open_chosen(),
            Key::Character(c) if plain && !shift && c.eq_ignore_ascii_case("a") => self.files_start_attach(),
            Key::Character(c) if plain && !shift && c.eq_ignore_ascii_case("o") => self.files_open_folder(),
            // Ctrl+E: the pane gives way to writing the centre's text.
            Key::Character(c) if ctrl && !shift && !alt && c.eq_ignore_ascii_case("e") => {
                self.close_files();
                self.start_edit();
            }
            _ => {}
        }
    }

    /// The wheel or Page Up/Down over the rows: down is > 0.
    pub fn files_scroll(&mut self, by: f32) {
        if let Some(pane) = self.files_pane.as_mut() {
            pane.follow = false;
            pane.scroll = (pane.scroll + by).clamp(0.0, pane.scroll_max);
        }
    }

    /// Where the pane draws now: the notes' place, or its box over the
    /// map (no side panel). None when it's closed or something else has
    /// the notes' place.
    pub(super) fn files_rect(&self) -> Option<Rect> {
        self.files_pane.as_ref()?;
        if self.layout.side.is_some() {
            return (self.pane_shows() == super::side_pane::PaneShows::Files).then_some(self.layout.notes);
        }
        Some(self.health_box_rect())
    }

    /// A click: on a row shown whole it chooses it, as ↑ ↓ do. Anywhere
    /// else in its box over the map it does nothing more (true: the click
    /// was the pane's); in the side panel the rest goes on as usual.
    pub(super) fn files_click(&mut self, x: f32, y: f32, now: Instant) -> bool {
        if !self.files_rect().is_some_and(|r| r.contains(x, y)) {
            return false;
        }
        if self.files_attach_click(x, y) {
            return true;
        }
        // In F2's box: the caret goes there.
        if let Some(geom) = self.files_pane.as_ref().and_then(|p| p.renaming.as_ref()?.hit).filter(|g| g.rect.contains(x, y)) {
            let (phys, s) = (self.px(geom.look), self.scale);
            if let Some(r) = self.files_pane.as_mut().and_then(|p| p.renaming.as_mut()) {
                geom.click(&mut r.input, &mut self.text, phys, s, x);
            }
            return true;
        }
        let hit = self.files_pane.as_ref().and_then(|p| p.hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, at)| *at));
        if let Some(at) = hit {
            self.files_choose(at, now);
            return true;
        }
        self.layout.side.is_none()
    }
}

#[cfg(test)]
mod kept_tests;
#[cfg(test)]
mod tests;
