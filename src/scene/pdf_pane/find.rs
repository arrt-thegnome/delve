//! In-PDF `Ctrl+F` find state, keyboard/IME handling, chunk ingestion, and
//! match navigation (10.2c-4).

use winit::keyboard::{Key, NamedKey};

use super::super::side_pane::PanePress;
use super::super::text_input::{InputAction, TextInput};
use super::super::Scene;
use super::column::MARGIN;
use super::glyphs::copy_text;
use super::worker::FindHit;

/// Maximum characters copied from a PDF text selection to pre-fill `Ctrl+F`.
const PREFILL_MAX: usize = 120;

/// In-PDF `Ctrl+F` find state stored on `Pane::find`.
pub(super) struct Find {
    pub input: TextInput,
    pub gen: u64,
    pub query: String,
    pub hits: Vec<FindHit>,
    pub active: Option<usize>,
    pub searching: bool,
    pub start_page: usize,
    pub jumped: bool,
    pub skipped: Vec<usize>,
}

impl Scene {
    /// Whether the in-PDF `Ctrl+F` find bar is open.
    pub fn pdf_finding(&self) -> bool {
        self.pdf_pane.pane.as_ref().is_some_and(|p| p.search.is_some())
    }

    /// `Ctrl+F`: opens the find bar (pre-filling any PDF text selection), or
    /// selects all text if the find bar is already open.
    pub(in crate::scene) fn pdf_find_open(&mut self) {
        if let Some(find) = self.pdf_pane.pane.as_mut().and_then(|p| p.search.as_mut()) {
            find.input.select_all();
            return;
        }
        let start_page = self.pdf_geometry().and_then(|(tops, _)| self.pdf_pane.pane.as_ref().map(|p| p.top_page(&tops))).unwrap_or(1);
        let prefill = self
            .pdf_pane
            .pane
            .as_ref()
            .and_then(|p| p.selected())
            .map(|(_, raw)| {
                let clean = copy_text(&raw).split_whitespace().collect::<Vec<_>>().join(" ");
                clean.chars().take(PREFILL_MAX).collect::<String>()
            })
            .filter(|s| !s.is_empty());
        let has_prefill = prefill.is_some();
        if let Some(pane) = self.pdf_pane.pane.as_mut() {
            pane.goto = None;
            pane.marks.note_edit = None;
            pane.marks.extract_edit = None;
            let mut input = match prefill {
                Some(text) => {
                    let mut ti = TextInput::with_text(text);
                    ti.select_all();
                    ti
                }
                None => TextInput::new(),
            };
            if !has_prefill {
                input.clear();
            }
            pane.search = Some(Find {
                input,
                gen: pane.find_seq,
                query: String::new(),
                hits: Vec::new(),
                active: None,
                searching: false,
                start_page,
                jumped: false,
                skipped: Vec::new(),
            });
        }
        self.pdf_fit_width();
        if has_prefill {
            self.pdf_find_sync_query();
        }
    }

    /// Closes the find bar and cancels any running worker search.
    pub(super) fn pdf_find_close(&mut self) {
        let closed = if let Some(pane) = self.pdf_pane.pane.as_mut() {
            let had = pane.search.take().is_some();
            if had {
                pane.find_seq = pane.find_seq.wrapping_add(1);
                let gen = pane.find_seq;
                if !pane.stopped {
                    pane.worker.find(gen, None);
                }
            }
            had
        } else {
            false
        };
        if closed {
            self.pdf_fit_width();
        }
    }

    /// Dispatches or cancels a worker search for the current `find.input` text.
    pub(super) fn pdf_find_sync_query(&mut self) {
        let start_page = self.pdf_geometry().and_then(|(tops, _)| self.pdf_pane.pane.as_ref().map(|p| p.top_page(&tops))).unwrap_or(1);
        let Some(pane) = self.pdf_pane.pane.as_mut() else { return };
        let Some(find) = pane.search.as_mut() else { return };
        let q = find.input.as_str().trim().to_string();
        pane.find_seq = pane.find_seq.wrapping_add(1);
        let gen = pane.find_seq;
        find.gen = gen;
        find.query = q.clone();
        find.hits.clear();
        find.active = None;
        find.skipped.clear();
        find.start_page = start_page;
        find.jumped = false;
        if q.is_empty() {
            find.searching = false;
            if !pane.stopped {
                pane.worker.find(gen, None);
            }
        } else {
            find.searching = !pane.stopped;
            if !pane.stopped {
                pane.worker.find(gen, Some(q));
            }
        }
    }

    /// Dictation commit into the open PDF find bar.
    pub(super) fn pdf_find_ime(&mut self, text: &str) -> bool {
        let changed = match self.pdf_pane.pane.as_mut().and_then(|p| p.search.as_mut()) {
            Some(find) => find.input.insert_single_line(text),
            None => return false,
        };
        if changed {
            self.pdf_find_sync_query();
        }
        true
    }

    /// Handles a key while the PDF find bar is open.
    pub(super) fn pdf_find_key(&mut self, press: &PanePress) -> bool {
        match press.key {
            Key::Named(NamedKey::Escape) => {
                self.pdf_find_close();
                return true;
            }
            Key::Named(NamedKey::Enter) | Key::Named(NamedKey::F3) if !press.ctrl && !press.alt => {
                self.pdf_find_step(!press.shift);
                return true;
            }
            Key::Character(c) if press.ctrl && !press.shift && !press.alt && c.eq_ignore_ascii_case("f") => {
                if let Some(find) = self.pdf_pane.pane.as_mut().and_then(|p| p.search.as_mut()) {
                    find.input.select_all();
                }
                return true;
            }
            Key::Character(c) if press.ctrl && !press.alt && c.eq_ignore_ascii_case("z") => {
                return true;
            }
            _ => {}
        }
        let edits = |c: &str| ["a", "c", "x", "v"].iter().any(|k| c.eq_ignore_ascii_case(k));
        if press.alt || (press.ctrl && !matches!(press.key, Key::Character(c) if edits(c))) {
            return false;
        }
        let text = press.text.or(crate::scene::caps::is_space(press.key).then_some(" "));
        let action = {
            let Some(find) = self.pdf_pane.pane.as_mut().and_then(|p| p.search.as_mut()) else { return false };
            find.input.key(press.key, text, press.ctrl, press.shift, press.paste)
        };
        match action {
            InputAction::Changed => self.pdf_find_sync_query(),
            InputAction::Copy(s) => self.copied = Some(s),
            InputAction::Cut(s) => {
                self.copied = Some(s);
                self.pdf_find_sync_query();
            }
            InputAction::Moved | InputAction::Ignored => {}
        }
        true
    }

    /// Steps to the next (`forward == true`) or previous match, wrapping.
    pub(super) fn pdf_find_step(&mut self, forward: bool) {
        let next = {
            let Some(find) = self.pdf_pane.pane.as_mut().and_then(|p| p.search.as_mut()) else { return };
            if find.hits.is_empty() {
                return;
            }
            let n = find.hits.len();
            let idx = match find.active {
                Some(i) if forward => (i + 1) % n,
                Some(i) => (i + n - 1) % n,
                None if forward => 0,
                None => n - 1,
            };
            find.active = Some(idx);
            find.jumped = true;
            idx
        };
        self.pdf_scroll_to_hit(next);
    }

    /// Receives one worker `Done::FindChunk`, ignoring stale generations.
    pub(super) fn pdf_find_take_chunk(&mut self, gen: u64, hits: Vec<FindHit>, done: bool, skipped: Vec<usize>) {
        let (jump_to, skipped_msg) = {
            let Some(find) = self.pdf_pane.pane.as_mut().and_then(|p| p.search.as_mut()) else { return };
            if find.gen != gen {
                return;
            }
            find.hits.extend(hits);
            find.skipped.extend(skipped);
            let mut jump = None;
            if !find.jumped {
                if let Some(idx) = find.hits.iter().position(|h| h.page >= find.start_page) {
                    find.active = Some(idx);
                    find.jumped = true;
                    jump = Some(idx);
                } else if done && !find.hits.is_empty() {
                    find.active = Some(0);
                    find.jumped = true;
                    jump = Some(0);
                }
            }
            let mut msg = None;
            if done {
                find.searching = false;
                if !find.skipped.is_empty() {
                    let n = find.skipped.len();
                    msg = Some(format!("Skipped {n} unreadable {} while searching", if n == 1 { "page" } else { "pages" }));
                }
            }
            (jump, msg)
        };
        if let Some(idx) = jump_to {
            self.pdf_scroll_to_hit(idx);
        }
        if let Some(msg) = skipped_msg {
            self.say(msg, false);
        }
    }

    /// Scrolls vertically (and horizontally at zoom > 100%) to bring hit `idx` into view.
    pub(super) fn pdf_scroll_to_hit(&mut self, idx: usize) {
        self.pdf_fit_width();
        let (Some(col), Some((tops, _))) = (self.pdf_column(), self.pdf_geometry()) else { return };
        let vis_h = self.pdf_pages_clip(col).h;
        let spread = self.pdf_spread_active();
        let fit = self.pdf_fit_w(col, spread);
        let (scroll_to, across_to) = {
            let Some(pane) = self.pdf_pane.pane.as_ref() else { return };
            let Some(hit) = pane.search.as_ref().and_then(|f| f.hits.get(idx)) else { return };
            let page = hit.page;
            let w = pane.pages_w(fit);
            let ph = pane.page_h(page, w);
            let (pt_w, pt_h) = pane.page_size(page);
            let first = hit.boxes.first().copied();
            let box_top = first.map_or(0.0, |b| b[1] * ph / pt_h.max(1.0));
            let hit_y = tops.get(page.wrapping_sub(1)).copied().unwrap_or(0.0) + box_top;
            let scroll = (hit_y < pane.scroll + 8.0 || hit_y > pane.scroll + vis_h - 24.0).then(|| (hit_y - vis_h * 0.3).max(0.0));
            let across = if pane.zoom > 100 {
                let page_off = if !spread {
                    0.0
                } else if page % 2 == 1 && page == pane.sizes.len() {
                    (pane.row_w(fit, spread) - w) / 2.0
                } else if page % 2 == 1 {
                    0.0
                } else {
                    w + crate::scene::pdf_cover::SPREAD_GAP
                };
                let box_mid_x = first.map_or(w * 0.5, |b| ((b[0] + b[2]) * 0.5) * w / pt_w.max(1.0));
                let hit_row_x = MARGIN + page_off + box_mid_x;
                let max_a = pane.across_max_layout(col, fit, spread);
                if hit_row_x < pane.across + 16.0 || hit_row_x > pane.across + col.w - 16.0 {
                    Some((hit_row_x - col.w * 0.5).clamp(0.0, max_a))
                } else {
                    None
                }
            } else {
                None
            };
            (scroll, across)
        };
        if let Some(y) = scroll_to {
            self.pdf_scroll_to(y);
        }
        if let Some(x) = across_to {
            if let Some(pane) = self.pdf_pane.pane.as_mut() {
                pane.across = x;
            }
        }
    }

    /// Shots: opens the find bar, enters `query`, and starts the worker search.
    pub(super) fn pdf_shot_find(&mut self, query: &str) {
        self.pdf_find_open();
        if let Some(find) = self.pdf_pane.pane.as_mut().and_then(|p| p.search.as_mut()) {
            find.input.set_text(query);
        }
        self.pdf_find_sync_query();
    }

    /// Tests: current query text in the in-PDF find bar.
    #[cfg(test)]
    pub fn pdf_find_query(&self) -> Option<String> {
        self.pdf_pane.pane.as_ref().and_then(|p| p.search.as_ref()).map(|f| f.input.as_str().to_string())
    }

    /// Tests: number of hits currently collected for the active find.
    #[cfg(test)]
    pub fn pdf_find_hits_count(&self) -> usize {
        self.pdf_pane.pane.as_ref().and_then(|p| p.search.as_ref()).map_or(0, |f| f.hits.len())
    }

    /// Tests: 0-based active hit index.
    #[cfg(test)]
    pub fn pdf_find_active(&self) -> Option<usize> {
        self.pdf_pane.pane.as_ref().and_then(|p| p.search.as_ref()).and_then(|f| f.active)
    }

    /// Tests: 1-based page of hit `idx`.
    #[cfg(test)]
    pub fn pdf_find_hit_page(&self, idx: usize) -> Option<usize> {
        self.pdf_pane.pane.as_ref().and_then(|p| p.search.as_ref()).and_then(|f| f.hits.get(idx)).map(|h| h.page)
    }

    /// Tests: current find generation counter.
    #[cfg(test)]
    pub fn pdf_find_gen(&self) -> u64 {
        self.pdf_pane.pane.as_ref().map_or(0, |p| p.find_seq)
    }

    /// Tests: inject a synthetic `Done::FindChunk` from the worker.
    #[cfg(test)]
    pub fn pdf_inject_find_chunk(&mut self, gen: u64, hits: Vec<(usize, Vec<[f32; 4]>)>, done: bool, skipped: Vec<usize>) {
        let hits = hits.into_iter().map(|(page, boxes)| FindHit { page, boxes }).collect();
        self.pdf_find_take_chunk(gen, hits, done, skipped);
    }
}
