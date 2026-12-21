//! The PDF reader in the side pane (10.2c-2): a `.pdf` chip (a click,
//! Enter on it in Reading, Enter on its row in the Files pane) opens the
//! file here, its pages drawn by PDFium as pictures in one scrolling
//! column in the notes' place (or a box over the map with no side panel).
//! Every other file still opens in its system app; so does a PDF that
//! can't open here (PDFium missing, built without the `pdf` feature,
//! damaged, locked), saying why.
//!
//! PDFium runs only on the reader's own thread (`worker.rs`); the pane
//! opens when the file has opened there; what it sends back is taken in
//! by `receive.rs`. Keys: `keys.rs`; G's box: `goto.rs`; zoom and the
//! across scroll: `zoom.rs` (10.2c-3); selecting text and copying it:
//! `select.rs` (10.2e-1); its highlights and H: `marks.rs`
//! (10.2e-2b-1). Each PDF's place and zoom are kept
//! while Delve runs, and across restarts in `pdf-places` in the state
//! folder (`places.rs`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::bar::{BarGroup, Btn, Item, Job};
use super::side_pane::PaneShows;
use super::Scene;
use crate::plex::Rect;

mod cite_jump;
mod column;
mod draw;
mod find;
mod find_draw;
mod glyphs;
mod goto;
mod keys;
mod mark_extract;
mod mark_pick;
mod marks;
mod marks_draw;
mod places;
mod receive;
mod select;
mod shots;
mod worker;
mod zoom;

pub(crate) use cite_jump::PdfCite;
#[cfg(test)]
pub(crate) use cite_jump::{parse_cite_page, resolve_cites};
#[cfg(all(test, feature = "shot-harness"))]
pub(in crate::scene) use select::marks as select_marks_for_test;
use column::Cache;
pub(in crate::scene) use column::{LINE, MARGIN};
pub(in crate::scene) use draw::{progress_colours, PAPER, PAPER_INK};
#[cfg(test)]
pub(crate) use draw::{box_ground, contrasts};
use worker::Worker;

#[cfg(feature = "pdf")]
pub(in crate::scene) use delve::pdf::OutlineItem;
#[cfg(not(feature = "pdf"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::scene) struct OutlineItem {
    pub title: String,
    pub page: Option<usize>,
    pub depth: usize,
}

/// Thumbnail cache cap: 16 MB (~130 thumbnails at 140 device px wide).
const THUMB_CAP_BYTES: usize = 16 << 20;

/// The bar's words for the reader while it has the keys (its group is
/// built by `groups`; these make the bar the reader's, `bar_is_map`).
pub(super) const HINTS: &str = "[ ] page · G go to · Ctrl+F find · - = zoom, 0 fit · ↑↓ scroll · Home End first, last · drag to select, Ctrl+C copy · H highlight · Esc back";
/// Why nothing opens here in a Delve built without PDFs.
const NO_FEATURE: &str = "this Delve was built without the PDF reader (the pdf feature)";

/// Whether `name` opens in the reader: a `.pdf`, by its name.
pub(super) fn is_pdf(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case("pdf"))
}

/// The reader's state: the open PDF (or the one opening), where each PDF
/// was left this session (its top page, how far down it, its zoom), and
/// the saved places' file as read once (`places.rs`).
#[derive(Default)]
pub struct Reader {
    pane: Option<Box<Pane>>,
    places: HashMap<String, places::Place>,
    /// Err: the file is there and couldn't be read: never written over.
    disk: Option<Result<String, ()>>,
    /// Why it couldn't be read, or a place couldn't be written, until
    /// Just changed has said it once (the next Esc, `pdf_close`).
    problem: Option<String>,
    /// Shift was held as the button went down, and the last copy's line
    /// in Just changed (`select.rs`).
    shift: bool,
    copy_line: Option<String>,
    /// `Scene::pdf_openings`.
    pub(in crate::scene) openings: u64,
    /// Tests: the PDFium lookup finds nothing.
    #[cfg(test)]
    pub no_pdfium: bool,
    /// Tests: the worker never answers the open.
    #[cfg(test)]
    pub stall: bool,
    /// Tests: `pdf_wait`'s ceiling in place of ten seconds.
    #[cfg(test)]
    pub ceiling: Option<std::time::Duration>,
}

/// One PDF in the reader.
pub(super) struct Pane {
    name: String,
    worker: Worker,
    /// Enter in the Files pane opened it: Esc goes back there.
    from_files: bool,
    /// V on the map opened it: promote to `Cover::Pdf` once the worker opens.
    pub(in crate::scene) open_cover: bool,
    /// The worker said it opened: the pane shows.
    opened: bool,
    title: Option<String>,
    outline: Vec<OutlineItem>,
    sizes: Vec<(f32, f32)>,
    labels: Vec<Option<String>>,
    labels_in: usize,
    /// Logical px scrolled down the column.
    scroll: f32,
    /// Where to land when it opens (its kept place), or its line in the
    /// saved places, read once it opens (its page count known).
    place: Option<(usize, f32)>,
    saved: Option<String>,
    /// Per cent of the column's text width (`zoom::ZOOMS`), and logical
    /// px scrolled across a page wider than the column.
    zoom: u32,
    across: f32,
    /// G's box, while it's open.
    goto: Option<goto::Goto>,
    /// In-PDF `Ctrl+F` find bar state (10.2c-4) and monotonic generation counter.
    search: Option<find::Find>,
    find_seq: u64,
    /// Just changed says where it is once its top page's label is in.
    greet: bool,
    cache: Cache,
    /// What the worker was last asked for, not landed yet.
    asked: Vec<(usize, u32)>,
    /// Separate 16 MB thumbnail cache so thumbnails never evict main pages.
    thumbs: Cache,
    thumbs_asked: Vec<(usize, u32)>,
    thumbs_near: (usize, usize),
    thumbs_widths: HashMap<usize, u32>,
    thumbs_failed: HashSet<usize>,
    /// Shots and tests: renders wait while held.
    held: bool,
    /// The pages the column asked for at the last frame (in view and one
    /// each side: the cap never drops them), and each one's width then.
    near: (usize, usize),
    widths: HashMap<usize, u32>,
    /// The pages' width (logical px) and spread mode the scroll was last
    /// measured at: a change keeps the page at the top and how far down it.
    at_w: f32,
    at_spread: bool,
    /// Pages PDFium couldn't draw, and why: never asked for again.
    failed: HashMap<usize, String>,
    /// The reader's thread is gone: nothing more is asked of it.
    stopped: bool,
    /// Each page's characters as the worker sent them, and the selection.
    chars: HashMap<usize, Vec<glyphs::Glyph>>,
    select: select::Select,
    /// Its highlights file, found and not found per page (`marks.rs`).
    marks: marks::Marks,
    /// Deferred page jump / highlight selection from a claim citation (`cite_jump.rs`).
    pending_jump: Option<cite_jump::PendingJump>,
}

impl Pane {
    fn label(&self, page: usize) -> Option<&str> {
        self.labels.get(page.wrapping_sub(1)).and_then(|l| l.as_deref())
    }

    /// "p. LABEL · N of M" (the label only where the PDF has one), and the
    /// zoom when it isn't 100%.
    pub(super) fn place_words(&self, page: usize) -> String {
        let count = format!("{page} of {}", self.sizes.len());
        let zoom = if self.zoom == 100 { String::new() } else { format!(" · {}%", self.zoom) };
        match self.label(page) {
            Some(label) => format!("p. {label} · {count}{zoom}"),
            None => format!("{count}{zoom}"),
        }
    }

    /// "p. LABEL · N of M" (or "p. A–B · N–M of T" in 2-page spread), and
    /// the zoom when it isn't 100%.
    pub(in crate::scene) fn place_words_spread(&self, page: usize, spread: bool) -> String {
        if !spread || page >= self.sizes.len() {
            return self.place_words(page);
        }
        let right = page + 1;
        let count = format!("{page}–{right} of {}", self.sizes.len());
        let zoom = if self.zoom == 100 { String::new() } else { format!(" · {}%", self.zoom) };
        match (self.label(page), self.label(right)) {
            (Some(a), Some(b)) => format!("p. {a}–{b} · {count}{zoom}"),
            (Some(a), None) => format!("p. {a} · {count}{zoom}"),
            (None, Some(b)) => format!("p. {b} · {count}{zoom}"),
            (None, None) => format!("{count}{zoom}"),
        }
    }

    pub(in crate::scene) fn title(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.name)
    }

    pub(in crate::scene) fn file_name(&self) -> &str {
        &self.name
    }

    pub(in crate::scene) fn zoom_pct(&self) -> u32 {
        self.zoom
    }

    pub(in crate::scene) fn scroll_pos(&self) -> f32 {
        self.scroll
    }

    pub(in crate::scene) fn outline(&self) -> &[OutlineItem] {
        &self.outline
    }

    pub(in crate::scene) fn page_count(&self) -> usize {
        self.sizes.len()
    }

    pub(in crate::scene) fn page_label(&self, page: usize) -> Option<&str> {
        self.label(page)
    }

    pub(in crate::scene) fn page_size(&self, page: usize) -> (f32, f32) {
        self.sizes.get(page.wrapping_sub(1)).copied().unwrap_or((1.0, 1.0))
    }

    pub(in crate::scene) fn thumb_picture(&self, page: usize) -> Option<crate::gpu::Picture> {
        self.thumbs.pages.get(&page).map(|k| k.picture.clone())
    }

    pub(in crate::scene) fn thumb_has_width(&self, page: usize, width: u32) -> bool {
        self.thumbs.pages.get(&page).is_some_and(|k| k.width == width)
    }

    pub(in crate::scene) fn thumb_failed(&self, page: usize) -> bool {
        self.thumbs_failed.contains(&page)
    }

    pub(in crate::scene) fn marks_count_on(&self, page: usize) -> usize {
        self.marks.count_on(page, self.sizes.len())
    }

    pub(in crate::scene) fn marks_count_range(&self, from: usize, to: usize) -> usize {
        self.marks.count_range(from, to, self.sizes.len())
    }

    /// Still waiting on the worker: frames are due.
    fn busy(&self) -> bool {
        !self.opened
            || self.labels_in < self.sizes.len()
            || self.search.as_ref().is_some_and(|f| f.searching)
            || !self.cache.landed.is_empty()
            || !self.thumbs.landed.is_empty()
            || (!self.held && !self.stopped && (!self.asked.is_empty() || !self.thumbs_asked.is_empty()))
    }

    #[cfg(test)]
    pub(in crate::scene) fn thumbs_asked_empty(&self) -> bool {
        self.thumbs_asked.is_empty()
    }
}

/// Why `path` isn't a PDF, read from its first bytes (no PDFium).
fn not_a_pdf(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut head = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(1024).read_to_end(&mut head));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match read {
        Err(e) => Some(format!("can't read {name}: {e}")),
        Ok(_) if !head.windows(5).any(|w| w == b"%PDF-") => Some(format!("{name} isn't a PDF (it doesn't start with %PDF-)")),
        Ok(_) => None,
    }
}

/// The reader's bar group: `[ ]` page, `G` go to, `- =` zoom, `Home End`,
/// `Esc` back (↑↓ still scroll, H highlights: the bar has no room for
/// their caps at 560).
pub(super) fn groups() -> Vec<BarGroup> {
    let cap = |keys: &[&str], word: &str| Item::Btn(Btn { keys: keys.iter().map(|k| k.to_string()).collect(), word: word.into(), room: None, dim: false, why: None, action: None });
    vec![BarGroup { job: Job::Mode, tag: "PDF".into(), items: vec![cap(&["[", "]"], "page"), cap(&["G"], "go to"), cap(&["-", "="], "zoom"), cap(&["Home", "End"], "first, last"), cap(&["Esc"], "back")] }]
}

impl Scene {
    /// The bar's tag and words while the reader has the keys: G's box's
    /// own while it's open (as F2's RENAME), so keys typed into it press
    /// none of the reader's caps.
    pub(super) fn pdf_hints(&self) -> (&'static str, String) {
        if let Some(hints) = self.pdf_box_hints() {
            return hints;
        }
        ("PDF", HINTS.into())
    }

    /// The reader is open (its PDF opened).
    pub fn pdf_open(&self) -> bool {
        self.pdf_pane.pane.as_ref().is_some_and(|p| p.opened)
    }

    /// It shows, so it has the keys (a guide in the pane shows over it).
    pub(super) fn pdf_has_keys(&self) -> bool {
        self.pdf_open() && (self.cover_has_pdf() || self.layout.side.is_none() || self.pane_shows() == PaneShows::Pdf)
    }

    /// How many PDFs the reader was asked to open, and times V took one to
    /// the desk or closed it there: a held key that did is spent
    /// (`App::repeat_dropped`).
    pub fn pdf_openings(&self) -> u64 {
        self.pdf_pane.openings
    }

    /// A `.pdf` chip (`open_chip`, the file in `files/`): opens it in the
    /// reader once PDFium has opened it; refuses as the player does; else
    /// the system app, saying why. True: handled.
    pub(super) fn open_pdf(&mut self, name: &str) -> bool {
        if self.pdf_pane.pane.as_ref().is_some_and(|p| p.name == name) {
            return true;
        }
        if self.modal_refuses_panes() {
            return true;
        }
        if self.chat_waiting() {
            self.say("The chat is still answering: Esc stops it, or wait, then open the PDF".into(), true);
            return true;
        }
        if self.chat.as_ref().is_some_and(|p| !p.chat.turns.is_empty()) {
            self.say("The chat is open: close it first (Ctrl+J), then open the PDF".into(), true);
            return true;
        }
        let path = delve::files::files_dir(&self.dir).join(name);
        if let Some(why) = not_a_pdf(&path) {
            return self.pdf_fall_back(path, &why);
        }
        if !cfg!(feature = "pdf") {
            return self.pdf_fall_back(path, NO_FEATURE);
        }
        self.pdf_gives_way();
        self.pdf_pane.openings += 1;
        #[cfg(test)]
        let no_pdfium = self.pdf_pane.no_pdfium;
        #[cfg(not(test))]
        let no_pdfium = false;
        #[cfg(test)]
        let stall = self.pdf_pane.stall;
        #[cfg(not(test))]
        let stall = false;
        let kept = self.pdf_pane.places.get(name).copied();
        let saved = if kept.is_none() { self.pdf_saved_line(name) } else { None };
        let pane = Pane {
            name: name.to_string(),
            worker: Worker::start(path, no_pdfium, stall),
            from_files: self.files_pane.is_some(),
            open_cover: false,
            opened: false,
            title: None,
            outline: Vec::new(),
            sizes: Vec::new(),
            labels: Vec::new(),
            labels_in: 0,
            scroll: 0.0,
            place: kept.map(|(page, frac, _)| (page, frac)),
            saved,
            zoom: kept.map_or(100, |(_, _, zoom)| zoom),
            across: 0.0,
            goto: None,
            search: None,
            find_seq: 0,
            greet: true,
            cache: Cache::default(),
            asked: Vec::new(),
            thumbs: Cache { cap: Some(THUMB_CAP_BYTES), ..Cache::default() },
            thumbs_asked: Vec::new(),
            thumbs_near: (1, 1),
            thumbs_widths: HashMap::new(),
            thumbs_failed: HashSet::new(),
            held: false,
            near: (1, 1),
            widths: HashMap::new(),
            at_w: 0.0,
            at_spread: false,
            failed: HashMap::new(),
            stopped: false,
            chars: HashMap::new(),
            select: select::Select::default(),
            marks: marks::Marks::default(),
            pending_jump: None,
        };
        self.pdf_pane.pane = Some(Box::new(pane));
        true
    }

    /// The file in its system app (queued for the App), saying why not here.
    fn pdf_fall_back(&mut self, path: PathBuf, why: &str) -> bool {
        self.note_links.open_file = Some(path);
        self.say(format!("{} · opened it in the system viewer", why.trim_end_matches('.')), false);
        true
    }

    /// It opened on the worker: the reader takes the notes' place, closing
    /// what the player closes, and lands at the PDF's kept place.
    fn pdf_opened(&mut self) {
        if !self.end_edit() {
            self.pdf_pane.pane = None;
            return;
        }
        let pane = self.pdf_pane.pane.take();
        if self.chat.is_some() {
            self.toggle_chat();
        }
        self.close_debrief();
        self.close_settings();
        self.close_studio();
        self.close_health();
        self.close_files();
        self.close_doc_panes();
        self.close_properties_under_pane();
        self.run_log = None;
        self.modal_close(crate::scene::Modal::Status);
        self.player_gives_way();
        self.keys_to_map();
        self.pdf_pane.pane = pane;
        if self.pdf_pane.pane.as_mut().is_some_and(|p| std::mem::take(&mut p.open_cover)) {
            self.set_pdf_cover();
        }
        self.ripples.clear();
        self.relayout();
        let Some(col) = self.pdf_column() else { return };
        let spread = self.pdf_spread_active();
        let fit = self.pdf_fit_w(col, spread);
        if let Some(pane) = self.pdf_pane.pane.as_mut() {
            if let Some(line) = pane.saved.take() {
                let (page, frac, zoom) = places::read(&line, pane.sizes.len());
                (pane.place, pane.zoom) = (Some((page, frac)), zoom);
            }
            let w = pane.pages_w(fit);
            if let Some((page, frac)) = pane.place.take() {
                pane.scroll = pane.scroll_for(w, spread, page, frac);
            }
            // Wider than the column: its middle in view.
            pane.across = pane.across_max_layout(col, fit, spread) / 2.0;
            pane.at_w = w;
            pane.at_spread = spread;
        }
        self.pdf_scroll_to(self.pdf_pane.pane.as_ref().map_or(0.0, |p| p.scroll));
    }

    /// Another pane takes the notes' place (or Esc, or writing): the
    /// reader closes, its place and zoom kept (and saved, `places.rs`),
    /// measured at the width it was read at (its column may be gone
    /// already: a guide over it).
    pub(super) fn pdf_gives_way(&mut self) {
        self.pdf_keep_place();
        let Some(pane) = self.pdf_pane.pane.take() else { return };
        if !pane.opened {
            return;
        }
        self.notes = None;
        self.relayout();
    }

    /// Esc: the notes come back, or the Files pane with the PDF's row.
    fn pdf_close(&mut self, now: Instant) {
        let Some((name, from_files)) = self.pdf_pane.pane.as_ref().map(|p| (p.name.clone(), p.from_files)) else { return };
        self.pdf_gives_way();
        let back = if from_files && self.open_files(now) {
            let at = self.files_pane.as_ref().and_then(|p| p.rows.iter().position(|r| r.name == name));
            if let Some(at) = at {
                self.files_choose(at, now);
            }
            format!("Reader closed on {name}: the files are back")
        } else {
            format!("Reader closed on {name}: the notes are back")
        };
        // A places file that couldn't be read is said once, here.
        match self.pdf_places_problem() {
            Some(problem) => self.say(problem, true),
            None => self.say(back, false),
        }
    }

    /// Tests: drop the open PDF pane without closing Cover::Pdf.
    #[cfg(test)]
    pub fn pdf_drop_pane(&mut self) {
        self.pdf_gives_way();
    }

    /// Once open with its top page's label in: Just changed says where.
    fn pdf_greet(&mut self) {
        let Some((tops, _)) = self.pdf_geometry() else { return };
        let spread = self.pdf_spread_active();
        let Some(pane) = self.pdf_pane.pane.as_mut() else { return };
        let page = pane.top_page(&tops);
        if !pane.greet || pane.labels_in < page {
            return;
        }
        pane.greet = false;
        let words = format!("Reading {} · {} · ] next page · Esc back", pane.title(), pane.place_words_spread(page, spread));
        self.say(words, false);
    }

    /// Once a frame (before it lays out): what the worker sent, the pages
    /// landed onto the GPU, the farthest dropped over the cap.
    pub(super) fn pdf_poll(&mut self, gpu: &crate::gpu::Gpu) {
        self.pdf_receive(None);
        let Some(pane) = self.pdf_pane.pane.as_mut() else { return };
        pane.cache.upload(gpu, &pane.widths);
        let dropped = pane.cache.trim(pane.near);
        pane.trim_chars(&dropped);
        pane.thumbs.upload(gpu, &pane.thumbs_widths);
        pane.thumbs.trim(pane.thumbs_near);
    }

    /// Frames are due: the PDF opening, labels or pages to land.
    pub(super) fn pdf_pending(&self) -> bool {
        self.pdf_pane.pane.as_ref().is_some_and(|p| p.busy())
    }

    /// Where the reader draws: the cover's desk while `Cover::Pdf` is open,
    /// else the notes' place, or its box over the map (no side panel).
    pub(crate) fn pdf_rect(&self) -> Option<Rect> {
        if !self.pdf_open() {
            return None;
        }
        if self.cover_has_pdf() {
            return Some(self.pdf_desk_rect());
        }
        if self.layout.side.is_some() {
            return (self.pane_shows() == PaneShows::Pdf).then_some(self.layout.notes);
        }
        Some(self.health_box_rect())
    }

    pub(in crate::scene) fn pdf_pane_ref(&self) -> Option<&Pane> {
        self.pdf_pane.pane.as_deref()
    }

    pub(in crate::scene) fn pdf_pane_mut(&mut self) -> Option<&mut Pane> {
        self.pdf_pane.pane.as_deref_mut()
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_more;
#[cfg(test)]
mod tests_marks;
#[cfg(test)]
mod tests_select;
