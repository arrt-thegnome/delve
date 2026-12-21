//! The debrief's own screen: its header, the run's map or review order on
//! the left (`nav.rs`) and the stop in a reading frame, in place of the
//! library's map or page. The decisions are on the bar under the frame
//! (`choices.rs`). The bottom panel has reply, keep strong, label, dismiss and help.
//! What takes keys and clicks on it is `steer.rs`.

use super::*;
use crate::scene::modal::Depth;
use crate::scene::{side_pane, Button};

/// DEBRIEF, the run's title and the header's controls.
const LOOK_NAME: Look = Look::data(13.0);
const LOOK_RUN: Look = Look::data(13.0);
const LOOK_RUN_TALL: Look = Look::display(20.0);
/// The violet line over the header.
const LINE: f32 = 3.0;
/// Windows wider than this have the left side; others open it on demand.
const SIDE_OVER: f32 = 660.0;
/// The reading frame's widest, and the room for the chat beside it.
const ARTICLE_MAX: f32 = 910.0;
const CHAT_FROM: f32 = 1040.0;
/// The least of the left side the guide can use.
const GUIDE_MIN: (f32, f32) = (360.0, 300.0);

impl Scene {
    /// The debrief has the window: nothing of the map or the page under it
    /// draws or takes input.
    pub fn debrief_screen_on(&self) -> bool {
        self.debrief.is_some() && !self.cover_open()
    }

    /// `relayout`'s last word while it's on: the header in the top bar's
    /// place, the left side (or a narrow window's row), and the reading
    /// frame as the notes' place. The map's parts are empty.
    pub(in crate::scene) fn debrief_screen_layout(&mut self) {
        if !self.debrief_screen_on() {
            return;
        }
        let chat = self.chat.is_some();
        let Some(pane) = self.debrief.as_mut() else { return };
        let layout = &mut self.layout;
        let (w, h) = layout.size;
        let bottom = if layout.panel.h > 0.0 { layout.panel.y } else { h };
        let head = if h < 600.0 {
            44.0
        } else if h < 1000.0 {
            52.0
        } else {
            72.0
        };
        layout.top = Rect::new(0.0, 0.0, w, head);
        (layout.die, layout.inner, layout.hub, layout.board) = (Rect::default(), Rect::default(), Rect::default(), Rect::default());
        layout.groups.clear();
        layout.hidden.clear();
        (layout.head, layout.desk, layout.legend, layout.preview) = (None, None, None, None);
        let body = Rect::new(0.0, head, w, (bottom - head).max(0.0));
        let nav = &mut pane.nav;
        let side = if w > SIDE_OVER { (w * 0.33).clamp(222.0, 700.0).round() } else { 0.0 };
        // The decision bar's room first, whatever the stop.
        let (bar, under) = super::choices::bar_place(body, side, h);
        nav.bar = bar;
        let above = Rect::new(0.0, head, w, body.h - bar.h);
        let mut reader = above;
        let body = if under { body } else { above };
        if w > SIDE_OVER {
            (nav.side, nav.chooser, nav.list) = (Rect::new(0.0, body.y, side, body.h), None, false);
            (reader.x, reader.w) = (side, w - side);
        } else {
            let row = if h < 600.0 { 36.0 } else { 40.0 };
            (nav.side, nav.chooser) = (Rect::default(), Some(Rect::new(0.0, body.y, w, row)));
            (reader.y, reader.h) = (body.y + row, (body.h - row).max(0.0));
        }
        nav.reader = reader;
        nav.chat = None;
        if chat && reader.w >= CHAT_FROM {
            let room = (reader.w * 0.36).clamp(380.0, 560.0).round();
            nav.chat = Some(Rect::new(reader.right() - room, reader.y, room, reader.h));
            reader.w -= room;
        }
        let pad = (reader.w * 0.04).clamp(12.0, 60.0);
        let over = pad.min(if reader.h < 500.0 { 8.0 } else { 24.0 });
        let article = (reader.w - pad * 2.0).clamp(0.0, ARTICLE_MAX).round();
        layout.side = Some(reader);
        layout.notes = Rect::new((reader.x + (reader.w - article) / 2.0).round(), reader.y + over, article, (reader.h - over * 2.0).max(0.0));
    }

    /// Where the guide goes on this screen: the left side where it's big
    /// enough, else over the reader (true: it covers the stop).
    pub(in crate::scene) fn debrief_guide_place(&self) -> Option<(Rect, bool)> {
        let nav = &self.debrief.as_ref().filter(|_| self.debrief_screen_on())?.nav;
        let fits = nav.side.w >= GUIDE_MIN.0 && nav.side.h >= GUIDE_MIN.1;
        Some(if fits { (nav.side, false) } else { (nav.reader, true) })
    }

    /// The chat beside the reader, where it's wide enough for both.
    pub(crate) fn debrief_chat_beside(&self) -> Option<Rect> {
        self.debrief.as_ref().filter(|_| self.debrief_screen_on())?.nav.chat
    }

    /// The whole screen for one frame, in place of the map and its panes.
    pub(in crate::scene) fn debrief_screen_quads(&mut self, gpu: &Gpu, now: Instant) -> Vec<Quad> {
        self.zoom = None;
        self.last_map.clear();
        self.covered_said_goes();
        let t = self.theme.clone();
        let map = self.page_mode.is_none();
        let (side, reader) = self.debrief.as_ref().map(|p| (p.nav.side, p.nav.reader)).unwrap_or_default();
        let mut quads = Vec::new();
        // (A stop reads on the notes' own ground, `screen`: the selection's
        // fill and the links are made for it.)
        self.solid(&mut quads, reader, if map { t.die } else { t.screen }, 1.0);
        if map {
            self.dots(&mut quads, reader, Rect::default());
        }
        if side.w > 0.0 {
            quads.extend(self.nav_quads(gpu, side));
            self.solid(&mut quads, Rect::new(side.right() - 1.0, side.y, 1.0, side.h), t.frame, 1.0);
        }
        self.debrief_chooser(gpu, &mut quads);
        if self.debrief_list_shows() {
            self.reader_hidden();
            quads.extend(self.nav_quads(gpu, reader));
        } else {
            quads.extend(self.side_pane_quads(gpu, now, side_pane::Window::Main));
        }
        // Drawing the reader can make a changed page eligible this frame.
        quads.extend(self.panel_quads(gpu));
        self.choice_quads(gpu, &mut quads);
        if !self.guide_in_pane() {
            quads.extend(self.guide_quads(gpu));
        }
        self.debrief_header(gpu, &mut quads);
        self.focus_quads(&mut quads);
        quads.extend(self.signal_quads());
        quads.extend(self.guide_outline_quads(gpu, now));
        if !self.modal_hides_tip() {
            quads.extend(self.tooltip_quads(gpu));
        }
        self.tip = None;
        self.tip_sel = None;
        // Find, the review list and the run log open over it.
        quads.extend(self.modal_quads(gpu, Depth::Boxes));
        quads.extend(self.pick_quads(gpu));
        quads.extend(self.tooltip_quads(gpu));
        // Studio's sheet (Alt+P) has the keys and the clicks: it shows.
        quads.extend(self.studio_sheet_quads(gpu));
        quads.extend(self.modal_quads(gpu, Depth::Lists));
        self.caps_drawn(now);
        quads
    }

    /// A narrow window's list is open over the reader, and shows.
    pub(super) fn debrief_list_shows(&self) -> bool {
        self.debrief.as_ref().is_some_and(|p| p.nav.list) && self.debrief_screen_on() && !self.side_pane_is_open(side_pane::SidePane::Studio) && !self.guide_covers_pane() && !self.chat_has_keys()
    }

    /// The reader isn't drawn: none of its links, rows or text answer.
    fn reader_hidden(&mut self) {
        self.note_links.hits.clear();
        self.source_rows.clear();
        if let Some(pane) = self.debrief.as_mut() {
            pane.body_sel.clip = Rect::default();
            pane.parts = None;
        }
        if let Some(chat) = self.chat.as_mut() {
            chat.input_hit = None;
        }
    }

    /// The header: whose review this is, and the ways round it (which stop
    /// is the reader's to say).
    /// The controls come first; the title has the room they leave.
    fn debrief_header(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>) {
        let t = self.theme.clone();
        let s = self.scale;
        let r = self.layout.top;
        let Some(at) = self.debrief.as_ref().map(|p| p.at) else { return };
        let title = self.debrief.as_ref().map(|p| self.title_words(&self.run_asked(&p.card))).unwrap_or_default();
        let wide = r.w >= 1000.0;
        let pad = if r.w >= 1800.0 { 40.0 } else if wide { 24.0 } else { 12.0 };
        self.solid(quads, r, t.bench, 1.0);
        self.solid(quads, Rect::new(0.0, r.bottom() - 1.0, r.w, 1.0), t.frame, 1.0);
        quads.push(Quad::solid(0.0, 0.0, (r.w * s).round(), (LINE * s).round(), t.agent, 1.0));
        let cy = (r.y + LINE + r.bottom()) / 2.0;
        let gap = if wide { 12.0 } else { 6.0 };
        let close = self.header_control(gpu, quads, ("CLOSE", "Esc"), (r.right() - pad, cy), wide, false);
        self.button(close, Button::DebriefClose);
        // (A preview from the answer isn't the summary.)
        let summary = self.header_control(gpu, quads, ("SUMMARY", "S"), (close.x - gap, cy), wide, at == 0 && !self.debrief_ended() && self.previewing().is_none());
        self.button(summary, Button::DebriefSummary);
        // Map and Page share an edge, and one key.
        let page = self.page_mode.is_some();
        let b = self.header_control(gpu, quads, ("PAGE", "V"), (summary.x - gap, cy), wide, page);
        self.button(b, Button::DebriefView(true));
        let b = self.header_control(gpu, quads, ("MAP", ""), (b.x + 1.0, cy), wide, !page);
        self.button(b, Button::DebriefView(false));
        let right = b.x - gap;
        let name = self.text(gpu, "DEBRIEF", self.label_face(LOOK_NAME));
        self.put(quads, &name, r.x + pad, cy - name.h / 2.0, t.agent, 1.0);
        let x = r.x + pad + name.w + 14.0;
        self.solid(quads, Rect::new(x, cy - 11.0, 1.0, 22.0), t.frame, 1.0);
        let x = x + 14.0;
        if right - x >= 60.0 {
            let look = if r.h >= 60.0 { LOOK_RUN_TALL } else { self.label_face(LOOK_RUN) };
            let (title, _) = self.fitted(gpu, &title, look, right - x - 8.0);
            self.put(quads, &title, x, cy - title.h / 2.0, t.ink_bright, 1.0);
        }
    }

    /// One of the header's controls, ending at `right`: its word and, with
    /// the room, its key. `on`: it's the one showing.
    fn header_control(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, (word, key): (&str, &str), (right, cy): (f32, f32), wide: bool, on: bool) -> Rect {
        let t = self.theme.clone();
        let s = self.scale;
        let word = self.text(gpu, word, self.label_face(LOOK_NAME));
        let show_key = key != "Esc" || self.esc_closes_debrief();
        let key = (wide && !key.is_empty()).then(|| self.text(gpu, key, self.label_face(LOOK_TAG)));
        let pad = if wide { 12.0 } else { 7.0 };
        let w = word.w + pad * 2.0 + key.as_ref().map_or(0.0, |k| k.w + 18.0);
        // Reserve the cap's width so focus changes don't move the header.
        let key = key.filter(|_| show_key);
        let r = Rect::new(right - w, (cy - 15.0).round(), w, 30.0);
        let (x, y, pw, ph) = ((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round());
        if on {
            quads.push(Quad::rounded(x, y, pw, ph, 5.0 * s, t.agent_bg, 1.0));
        }
        quads.push(Quad::outline(x, y, pw, ph, 5.0 * s, silicon::px(1.0, s), 0.0, if on { t.agent } else { t.cell_edge }, 1.0));
        let left = if key.is_some() { pad } else { (r.w - word.w) / 2.0 };
        self.put(quads, &word, r.x + left, cy - word.h / 2.0, if on { t.ink_bright } else { t.ink }, 1.0);
        if let Some(key) = key {
            let cap = Rect::new(r.right() - pad - key.w - 10.0, cy - 9.0, key.w + 10.0, 18.0);
            quads.push(Quad::outline((cap.x * s).round(), (cap.y * s).round(), (cap.w * s).round(), (cap.h * s).round(), 3.0 * s, silicon::px(1.0, s), 0.0, t.cell_edge, 1.0));
            self.put(quads, &key, cap.x + 5.0, cy - key.h / 2.0, t.ink2, 1.0);
        }
        r
    }

    /// A narrow window's row under the header: opens the map or the order
    /// over the reader, and closes it.
    fn debrief_chooser(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>) {
        let Some((r, at)) = self.debrief.as_ref().and_then(|p| Some((p.nav.chooser?, p.at))) else { return };
        let open = self.debrief_list_shows();
        let t = self.theme.clone();
        self.solid(quads, r, t.bench2, 1.0);
        self.solid(quads, Rect::new(r.x, r.bottom() - 1.0, r.w, 1.0), t.frame, 1.0);
        let cy = r.y + r.h / 2.0;
        let word = match (open, self.page_mode.is_some()) {
            (true, _) if self.previewing().is_some() => "BACK TO THE PREVIEW".to_string(),
            (true, _) if self.debrief_ended() => "BACK TO YOUR PROGRESS".to_string(),
            (true, _) if at == 0 => "BACK TO STOP · THE ANSWER".to_string(),
            (true, _) => format!("BACK TO STOP {at}"),
            (false, true) => "REVIEW ORDER".to_string(),
            (false, false) => "RUN MAP".to_string(),
        };
        // (As wide as `header_control` draws it, from the left.)
        let w = self.text(gpu, &word, self.label_face(LOOK_NAME)).w + 24.0 + self.text(gpu, "L", self.label_face(LOOK_TAG)).w + 18.0;
        let b = self.header_control(gpu, quads, (&word, "L"), (r.x + 12.0 + w, cy), true, open);
        self.button(b, Button::DebriefList);
        let count = if open { "↑↓ choose · Enter opens it".to_string() } else { self.nav_count() };
        let (count, _) = self.fitted(gpu, &count, self.label_face(LOOK_TAG), (r.right() - 24.0 - b.right()).max(0.0));
        self.put(quads, &count, r.right() - 12.0 - count.w, cy - count.h / 2.0, t.ink2, 1.0);
    }

    /// The stop in the reader's place, `r`, or beside the chat: its frame
    /// and what `debrief_body` draws in it.
    pub(in crate::scene) fn debrief_quads(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let mut quads = Vec::new();
        self.note_links.hits.clear();
        self.source_rows.clear();
        self.preview_scroll();
        let note = self.fallback_words();
        // Measured in all its room, then drawn at the height its words
        // need (tips and buttons from the measure dropped).
        let (tip, tips, buttons) = (self.tip.clone(), self.model_tips.len(), self.buttons.len());
        #[cfg(test)]
        let logged = self.made.log_len();
        let (_, need, _) = self.debrief_body(gpu, r, r.h, note.as_deref());
        #[cfg(test)]
        self.made.log_cut(logged);
        self.tip = tip;
        self.model_tips.truncate(tips);
        self.buttons.truncate(buttons);
        let frame = self.reader_frame(&mut quads, r, need);
        let (body, _, links) = self.debrief_body(gpu, frame, r.h, note.as_deref());
        self.target_body_drawn();
        quads.extend(body);
        self.note_links.hits.extend(links);
        self.source_rows = self.debrief.as_ref().map(|p| p.source_rows.clone()).unwrap_or_default();
        quads
    }

    /// A page previewed starts at its top; back at the stop, its scroll is
    /// where it was.
    fn preview_scroll(&mut self) {
        let now = self.previewing().is_some().then(|| self.focus.clone());
        let Some(pane) = self.debrief.as_mut() else { return };
        match (now, pane.previewed.take()) {
            (None, None) => {}
            (None, Some((_, kept))) => pane.scroll = kept,
            (Some(id), Some((was, kept))) => {
                if id != was {
                    pane.scroll = 0.0;
                }
                pane.previewed = Some((id, kept));
            }
            (Some(id), None) => {
                pane.previewed = Some((id, pane.scroll));
                pane.scroll = 0.0;
            }
        }
    }

    /// The stop's frame in `r`, as tall as its words need and centred: a
    /// box on the map's dots, or the page between two rules. Returns the
    /// box its words go in.
    pub(super) fn reader_frame(&mut self, quads: &mut Vec<Quad>, r: Rect, need: f32) -> Rect {
        let t = self.theme.clone();
        let s = self.scale;
        // (A pixel over, so a stop that fits is never "cut" by rounding.)
        let h = (need + 1.0).min(r.h);
        let r = Rect::new(r.x, (r.y + (r.h - h) / 2.0).round(), r.w, h);
        let (x, y, w, ph) = ((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round());
        if self.page_mode.is_none() {
            quads.push(Quad::rounded(x - 3.0 * s, y - 3.0 * s, w + 6.0 * s, ph + 6.0 * s, 13.0 * s, t.agent, 0.14));
            quads.push(Quad::rounded(x, y, w, ph, 10.0 * s, t.screen, 1.0));
            quads.push(Quad::outline(x, y, w, ph, 10.0 * s, silicon::px(1.0, s), 0.0, t.agent, 1.0));
        } else {
            self.solid(quads, Rect::new(r.x, r.y, r.w, 2.0), t.agent, 1.0);
            self.solid(quads, Rect::new(r.x, r.bottom() - 1.0, r.w, 1.0), t.frame, 1.0);
        }
        r
    }
}
