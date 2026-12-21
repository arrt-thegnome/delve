//! The notes with the keys (Tab, Nov 26 2026): reading, not writing.
//!
//! On the map, Tab gives the keys to the notes; Tab or Esc gives them back.
//! In the notes ↑ ↓ scroll a few lines, ← → step through the `[[links]]`,
//! numbered sources, file chips and pictures in view (reading order,
//! stopping at the ends), the current one outlined, and Enter follows a
//! link (like a click), lights a source's ticks on the map (like pointing
//! at its line) or opens a file in its system app. A thin edge round
//! the pane says the notes have the keys. Any box, the chat, writing or
//! another page gives the keys back to the map.

use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::pdf_pane::PdfCite;
use super::source_links::{EndLink, SourceLink};
use super::text_select::{BlockSlice, LinkTarget};
use super::{NotePiece, Scene};
use crate::gpu::Quad;
use crate::plex::Rect;
use crate::text::{is_safe_web_url, url_host};

/// How far ↑ and ↓ scroll the notes: about three lines.
pub(super) const READ_STEP: f32 = 66.0;

/// What an outlined place in the notes is.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Target {
    /// A `[[Name]]` link, by the page's id.
    Link(String),
    /// A Markdown `[text](http://...)` / `[text](https://...)` web link.
    Url(String),
    /// A numbered source line, from 1.
    Source(usize),
    /// A file chip or a picture in the text, by its name in `files/`
    /// (`file_chips.rs`, `file_pictures.rs`): Enter opens it.
    File(String),
    /// A PDF page citation link (`↗ p. LABEL`) on a source line: Enter jumps there.
    PdfCite(PdfCite),
    /// `↗ web` or `↗ copy` on a source line: Enter reads it (`source_links.rs`).
    SourceLink(SourceLink),
}

/// A link or source in the notes: what it is, and its boxes (a link that
/// wraps has one on each line), from the notes column's left and the text's
/// first line.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct NoteTarget {
    pub what: Target,
    pub rects: Vec<Rect>,
}

impl NoteTarget {
    pub(super) fn bounds(&self) -> Rect {
        let first = self.rects.first().copied().unwrap_or_default();
        self.rects.iter().fold(first, |all, r| all.union(r))
    }
}

/// One drawn piece of the notes, as far as the targets need it: its left,
/// top and height, its `[[Name]]` links, its Markdown web URLs, and the
/// file it is when it's a chip or a picture (with its width).
type Part<'a> = (f32, f32, f32, &'a [(String, Rect, usize)], &'a [(String, Rect, usize)], &'a [(EndLink, Rect, usize)], Option<(&'a str, f32)>);

/// The notes' links and sources in reading order: piece by piece down the
/// text, a source line before any link in it, links left to right and line
/// by line (each piece's boxes come that way); a chip or picture is one
/// step round the whole piece.
pub(super) fn targets(pieces: &[NotePiece], sources: Option<usize>, body_w: f32) -> Vec<NoteTarget> {
    build(pieces.iter().map(|p| (p.x, p.y, p.shown.h, p.links.as_slice(), p.urls.as_slice(), p.cites.as_slice(), p.chip.as_ref().map(|c| (c.name.as_str(), p.shown.w)))), sources, body_w)
}

fn build<'a>(parts: impl Iterator<Item = Part<'a>>, sources: Option<usize>, body_w: f32) -> Vec<NoteTarget> {
    let mut out: Vec<NoteTarget> = Vec::new();
    for (at, (x, y, h, links, urls, cites, file)) in parts.enumerate() {
        // A chip or a picture: one step round all of it.
        if let Some((name, w)) = file {
            out.push(NoteTarget { what: Target::File(name.to_string()), rects: vec![Rect::new(x, y, w, h)] });
            continue;
        }
        if let Some(number) = sources.and_then(|first| at.checked_sub(first)).map(|k| k + 1) {
            // The same row the notes light and point at.
            out.push(NoteTarget { what: Target::Source(number), rects: vec![Rect::new(-10.0, y - 3.0, body_w + 16.0, h + 6.0)] });
        }
        let mut piece_targets: Vec<NoteTarget> = Vec::new();
        let mut last = None;
        for (id, r, n) in links {
            let rect = Rect::new(x + r.x, y + r.y, r.w, r.h);
            match piece_targets.last_mut() {
                // The rest of a link that wrapped onto the next line.
                Some(target) if last == Some(*n) => target.rects.push(rect),
                _ => piece_targets.push(NoteTarget { what: Target::Link(id.clone()), rects: vec![rect] }),
            }
            last = Some(*n);
        }
        let mut last_url = None;
        for (url, r, n) in urls {
            let rect = Rect::new(x + r.x, y + r.y, r.w, r.h);
            match piece_targets.last_mut() {
                // The rest of a web link that wrapped onto the next line.
                Some(target) if last_url == Some(*n) => target.rects.push(rect),
                _ => piece_targets.push(NoteTarget { what: Target::Url(url.clone()), rects: vec![rect] }),
            }
            last_url = Some(*n);
        }
        let mut last_cite = None;
        for (cite, r, n) in cites {
            let rect = Rect::new(x + r.x, y + r.y, r.w, r.h);
            match piece_targets.last_mut() {
                Some(target) if last_cite == Some(*n) => target.rects.push(rect),
                _ => piece_targets.push(NoteTarget { what: cite.target(), rects: vec![rect] }),
            }
            last_cite = Some(*n);
        }
        piece_targets.sort_by(|a, b| {
            let ra = a.rects[0];
            let rb = b.rects[0];
            ra.y.total_cmp(&rb.y).then_with(|| ra.x.total_cmp(&rb.x))
        });
        out.extend(piece_targets);
    }
    out
}

/// Drawn parts of one `NotePiece`, detached from `&Scene` borrow.
type PieceParts = (super::Shown, f32, Option<(super::Shown, f32)>, Vec<(String, Rect, usize)>, Vec<(String, Rect, usize)>, Vec<(EndLink, Rect, usize)>, Option<super::file_chips::FileChip>);

impl Scene {
    /// Whether the notes have the keys now: Tab gave them, and no box,
    /// model list, menu, chat or writing has them since.
    pub fn notes_have_keys(&self) -> bool {
        self.notes_hold_keys() && !self.modal_blocks_keys()
    }

    /// The notes hold the keys, perhaps under the right-click menu, which
    /// gives them back when it closes: their focus edge stays drawn under
    /// it, and `settle_keys` leaves them (refactor 3b; before it,
    /// `notes_have_keys` itself left the menu out).
    pub(super) fn notes_hold_keys(&self) -> bool {
        self.notes_keys
            && self.text_area().w > 0.0
            && self.text_area().h > 0.0
            && !self.modal_settles_keys()
            && !self.side_pane_blocks_notes_keys()
            && self.edit.is_none()
    }

    /// Something else took the keys (a box opened, the chat, writing): when
    /// it's done they're the map's. (What's running's title, unlike the
    /// notes, goes to the map under the menu too, as before.)
    pub fn settle_keys(&mut self) {
        self.web_keep_outlined();
        if (self.notes_keys && !self.notes_hold_keys()) || (self.board_keys && !self.board_has_keys()) {
            self.keys_to_map();
        }
    }

    /// What's running's title has the keys (Tab from the notes): Space
    /// folds or opens the board. Only while its title shows and nothing
    /// else has the keys.
    pub fn board_has_keys(&self) -> bool {
        self.board_keys && self.board_title_shown() && !self.modal_blocks_keys() && !self.side_pane_blocks_notes_keys() && self.edit.is_none()
    }

    /// Keys while What's running's title has them: Space folds or opens
    /// it, Tab or Esc gives the map the keys. Any other key goes back to
    /// the map, which takes it (false).
    pub fn board_key(&mut self, key: &Key, ctrl: bool, alt: bool) -> bool {
        match key {
            k if super::caps::is_space(k) && !ctrl && !alt => self.toggle_board_fold(),
            Key::Named(NamedKey::Tab | NamedKey::Escape) if !ctrl && !alt => self.keys_to_map(),
            // A modifier on its way to a chord keeps the title.
            Key::Named(NamedKey::Shift | NamedKey::Control | NamedKey::Alt | NamedKey::AltGraph | NamedKey::Meta) => {}
            _ => {
                self.keys_to_map();
                return false;
            }
        }
        true
    }

    /// Tab on the map: the notes take the keys. False when they can't
    /// (the chat has their place, or there's no notes pane).
    pub fn keys_to_notes(&mut self) -> bool {
        let area = self.text_area();
        if self.side_pane_blocks_notes_keys() || self.modal_settles_keys() || self.edit.is_some() || area.w <= 0.0 || area.h <= 0.0 {
            return false;
        }
        self.notes_keys = true;
        true
    }

    /// Tab or Esc in the notes, a click on the map, a box: the map has the
    /// keys again. A source lit from the keys goes out.
    pub fn keys_to_map(&mut self) {
        self.notes_keys = false;
        self.board_keys = false;
        let live = self.hover_motion_on();
        self.source_keyed.set(None, Instant::now(), live);
    }

    /// The outlined link or source, if any.
    pub(super) fn notes_target(&self) -> Option<&NoteTarget> {
        self.notes.as_ref()?.targets.get(self.notes_at?)
    }

    /// A target's box on screen now (logical pixels).
    fn target_shown(&self, r: Rect) -> Rect {
        let (body_x, _) = self.body_column();
        Rect::new(body_x + r.x, self.text_top() + r.y, r.w, r.h)
    }

    /// ← and →: the next link or source in view, in reading order (back
    /// with ←). It stops at the ends. One partly out of view is scrolled
    /// into view. True when the outline moved.
    pub fn notes_step(&mut self, forward: bool) -> bool {
        let Some(notes) = &self.notes else { return false };
        // In view: on the look's glass, below docked Properties / Home strip.
        let area = self.notes_glass_below_props();
        let shows = |t: &NoteTarget| {
            let b = self.target_shown(t.bounds());
            b.bottom() > area.y && b.y < area.bottom()
        };
        let view: Vec<usize> = notes
            .targets
            .iter()
            .enumerate()
            .filter(|(i, t)| shows(t) || (self.ends_outlined_line(*i) && shows(&notes.targets[i - 1])))
            .map(|(i, _)| i)
            .collect();
        let (Some(&first), Some(&last)) = (view.first(), view.last()) else { return false };
        let pick = match (forward, self.notes_at) {
            (true, None) => first,
            (false, None) => last,
            // The outlined one scrolled away: the nearest one in view.
            (true, Some(at)) => view.iter().copied().find(|&i| i > at).unwrap_or(if view.contains(&at) { at } else { last }),
            (false, Some(at)) => view.iter().rev().copied().find(|&i| i < at).unwrap_or(if view.contains(&at) { at } else { first }),
        };
        if self.notes_at == Some(pick) {
            return false;
        }
        self.notes_at = Some(pick);
        // A source lit with Enter belongs to the old outline.
        let live = self.hover_motion_on();
        self.source_keyed.set(None, Instant::now(), live);
        // Whole, with a little room.
        let b = self.target_shown(notes.targets[pick].bounds());
        if b.y < area.y + 8.0 {
            self.scroll_notes(b.y - area.y - 8.0);
        } else if b.bottom() > area.bottom() - 8.0 {
            self.scroll_notes(b.bottom() - area.bottom() + 8.0);
        }
        true
    }

    /// Enter in the notes: a link goes to its page (like a click); a source
    /// lights its ticks on the map (like pointing at its line), or puts them
    /// out again. False with nothing outlined.
    pub fn notes_enter(&mut self, now: Instant) -> bool {
        let Some(target) = self.notes_target().map(|t| t.what.clone()) else { return false };
        match target {
            Target::Link(id) if id == self.focus => {
                if !self.debrief_here(now) {
                    self.say("That link is to this thought".into(), false);
                }
            }
            Target::Link(id) => self.go(&id, now, true),
            Target::Url(url) => {
                self.queue_open_url(&url);
            }
            Target::Source(number) => {
                let on = self.source_keyed.wanted() != Some(&number);
                let live = self.hover_motion_on();
                self.source_keyed.set(on.then_some(number), now, live);
            }
            // As a click: the file in its system app, or why it can't open.
            Target::File(name) => {
                self.open_chip(&name);
            }
            Target::PdfCite(cite) => {
                self.open_pdf_at(&cite);
            }
            Target::SourceLink(link) => {
                self.open_source_link(&link);
            }
        }
        true
    }

    /// Keys while the notes have them. False for keys the map still has
    /// (Ctrl keys that find or open a box, Alt+← → ↑ ↓, Space and Page
    /// Up/Down, Backspace, Home…).
    pub fn reading_key(&mut self, key: &Key, ctrl: bool, alt: bool, now: Instant) -> bool {
        if ctrl || alt {
            // Reading, not writing, and the map's selection stays put: held
            // are Delete with any modifier, modified → Enter Esc Tab, Ctrl
            // arrows, and the Ctrl keys that write to the map's selection
            // (label, stance, kind, undo, paste). The rest go to the map.
            let held = match key {
                Key::Named(NamedKey::Delete | NamedKey::Enter | NamedKey::Escape | NamedKey::Tab) => true,
                Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::ArrowUp | NamedKey::ArrowDown) => ctrl,
                Key::Character(c) => ctrl && ["l", ";", ":", "/", "?", "z", "v"].contains(&c.to_lowercase().as_str()),
                _ => false,
            };
            return held;
        }
        match key {
            // Tab: on to What's running's title, where its title shows
            // (Tab reaches a section's title); else, and
            // Esc, back to the map.
            Key::Named(NamedKey::Tab) if self.board_title_shown() => {
                self.keys_to_map();
                self.board_keys = true;
            }
            Key::Named(NamedKey::Tab | NamedKey::Escape) => self.keys_to_map(),
            Key::Named(NamedKey::ArrowUp) => self.scroll_notes(-READ_STEP),
            Key::Named(NamedKey::ArrowDown) => self.scroll_notes(READ_STEP),
            Key::Named(NamedKey::ArrowLeft) => {
                self.notes_step(false);
            }
            Key::Named(NamedKey::ArrowRight) => {
                self.notes_step(true);
            }
            Key::Named(NamedKey::Enter) => {
                self.notes_enter(now);
            }
            // Reading, not writing: Delete doesn't unlink the map's selection.
            Key::Named(NamedKey::Delete) => {}
            _ => return false,
        }
        true
    }

    /// The pane's focus edge while the notes have the keys, and the
    /// outlined link or source: an edge in the focus colour, no fill, so the
    /// words keep their contrast. Drawn at once (no motion).
    pub(super) fn reading_quads(&self) -> Vec<Quad> {
        // (Under the menu too: it gives the notes their keys back.)
        if !self.notes_hold_keys() {
            return Vec::new();
        }
        let s = self.scale;
        let area = self.text_area();
        let (look, c) = (self.look(), self.ctx());
        let t = &self.theme;
        let mut quads = look.edge(&c, area, 0.01, 2.0, t.focus, 1.0);
        if let Some(target) = self.notes_target() {
            for r in &target.rects {
                let shown = self.target_shown(*r);
                // A link's box is the line's height round its words: a
                // little room beside them. A source row has its own.
                let shown = match target.what {
                    Target::Link(_) | Target::Url(_) | Target::PdfCite(_) | Target::SourceLink(_) => Rect::new(shown.x - 3.0, shown.y - 1.0, shown.w + 6.0, shown.h + 2.0),
                    Target::Source(_) => shown,
                    // Round the whole chip or picture, just outside it.
                    Target::File(_) => shown.inset(-3.0),
                };
                // Only where it's whole in the pane (never over the die,
                // Silicon rig's bezel, docked Properties, or Home strip).
                let glass = self.notes_glass_below_props();
                if shown.y >= glass.y && shown.bottom() <= glass.bottom() {
                    quads.extend(look.edge(&c, shown, 3.0 * s, 2.0, t.focus, 1.0));
                }
            }
        }
        quads
    }

    /// Shots (`--notes-keys`): the notes with the keys, the first link
    /// (`link`) or source (`source`) outlined and scrolled into view;
    /// `source-lit` is a source after Enter. Draw a frame first, so the
    /// notes are laid out.
    pub fn shot_notes_keys(&mut self, what: &str, now: Instant) -> Result<(), String> {
        if !self.keys_to_notes() {
            return Err("--notes-keys: the notes aren't shown (the chat or a box has their place)".into());
        }
        // Tab on from the notes: What's running's title has the keys.
        if what == "board" {
            if !self.reading_key(&Key::Named(NamedKey::Tab), false, false, now) || !self.board_has_keys() {
                return Err("--notes-keys board: What's running's title isn't shown (no side panel, or HEALTH has it)".into());
            }
            return Ok(());
        }
        // Scrolled to the end, as ↓ held would: the last line shows.
        if what == "end" {
            self.scroll_notes(f32::INFINITY);
            return Ok(());
        }
        // (`file`: the first chip or picture; `picture`: the first picture.)
        let pictures: Vec<String> = self.notes.as_ref().map_or(Vec::new(), |n| n.pieces.iter().filter_map(|p| p.chip.as_ref().filter(|c| c.picture.is_some()).map(|c| c.name.clone())).collect());
        let wanted = |t: &NoteTarget| match (what, &t.what) {
            ("link", Target::Link(_)) | ("source" | "source-lit", Target::Source(_)) | ("file", Target::File(_)) => true,
            ("picture", Target::File(name)) => pictures.contains(name),
            ("web" | "copy", Target::SourceLink(link)) => link.copy.is_some() == (what == "copy"),
            _ => false,
        };
        if !matches!(what, "link" | "source" | "source-lit" | "file" | "picture" | "web" | "copy") {
            return Err(format!("--notes-keys takes link, source, source-lit, file, picture, web, copy, board or end, not '{what}'"));
        }
        let Some(at) = self.notes.as_ref().and_then(|n| n.targets.iter().position(wanted)) else {
            return Err(format!("--notes-keys {what}: \"{}\" has none in its notes", self.thought().title));
        };
        // Scrolled so it's in view, then stepped to as the keys would.
        let b = self.notes.as_ref().expect("found in it").targets[at].bounds();
        // 40 px under the text's top, or less where the look's glass is
        // short (Silicon rig's at 1440x1100 and UI 160: 54 px), so it
        // shows whole on it. (Until Nov 30 2026 shots stepped in Silicon's
        // look, before `--set style=`, and never met the short glass.)
        // (The text's top unscrolled: under page mode's head, Properties
        // docked or the find bar.)
        let glass = self.notes_glass_below_props();
        self.notes_scroll = 0.0;
        let lead = 40.0f32.min(glass.bottom() - 8.0 - b.h - self.text_top());
        self.scroll_notes(b.y - lead);
        self.notes_at = at.checked_sub(1);
        while self.notes_at != Some(at) {
            if !self.notes_step(true) {
                return Err(format!("--notes-keys {what}: can't step to it"));
            }
        }
        if what == "source-lit" {
            self.notes_enter(now);
        }
        Ok(())
    }

    /// Draws a laid-out piece's bitmap, marker, wiki links, and validated Markdown URLs.
    pub(super) fn draw_piece_parts(
        &mut self,
        quads: &mut Vec<Quad>,
        piece: PieceParts,
        origin_x: f32,
        py: f32,
        clip: Rect,
        links: &mut Vec<(Rect, LinkTarget)>,
    ) {
        let (shown, px, marker, plinks, purls, pcites, chip) = piece;
        if py + shown.h < clip.y || py > clip.bottom() {
            return;
        }
        // A `file:` line or `![[name]]`: the chip or picture in its words' place.
        if let Some(chip) = &chip {
            let at = Rect::new(origin_x + px, py, shown.w, shown.h);
            self.file_piece_quads(quads, chip, at, 1.0);
            Self::chip_hit(chip, at, clip, links);
            return;
        }
        self.put(quads, &shown, origin_x + px, py, crate::theme::NO_TINT, 1.0);
        if let Some((marker, mx)) = &marker {
            self.put(quads, marker, origin_x + mx, py, self.theme.muted, 1.0);
        }
        for (id, lr, _) in &plinks {
            let at = Rect::new(origin_x + px + lr.x, py + lr.y, lr.w, lr.h);
            if at.y >= clip.y && at.bottom() <= clip.bottom() {
                links.push((at, LinkTarget::Page(id.clone())));
            }
        }
        for (url, ur, _) in &purls {
            let at = Rect::new(origin_x + px + ur.x, py + ur.y, ur.w, ur.h);
            if at.y >= clip.y && at.bottom() <= clip.bottom() {
                links.push((at, LinkTarget::Url(url.clone())));
                self.model_tip(at, url);
            }
        }
        for (cite, cr, _) in &pcites {
            let at = Rect::new(origin_x + px + cr.x, py + cr.y, cr.w, cr.h);
            if at.y >= clip.y && at.bottom() <= clip.bottom() {
                links.push((at, cite.hit()));
                self.model_tip(at, &cite.tooltip());
            }
        }
    }

    pub(super) fn piece_parts(p: &NotePiece) -> PieceParts {
        (p.shown.clone(), p.x, p.marker.clone(), p.links.clone(), p.urls.clone(), p.cites.clone(), p.chip.clone())
    }

    /// Just changed already says what was copied (`copy_selected_string`'s
    /// count, hold+copy's status line, or the PDF reader's line), so the App adds nothing.
    pub fn copy_said(&self, text: &str) -> bool {
        let n = text.chars().count();
        self.said_text() == Some(format!("Copied {n} char{}", if n == 1 { "" } else { "s" }).as_str())
            || self.said_text() == Some(format!("Copied \"{text}\" · Ctrl+V on another page links it").as_str())
            || self.pdf_copy_said()
    }

    pub(super) fn copy_selected_string(&mut self, text: String) -> bool {
        let n = text.chars().count();
        self.say(format!("Copied {n} char{}", if n == 1 { "" } else { "s" }), false);
        self.copied = Some(text);
        true
    }

    /// Validates and queues a Markdown web URL for `App` to open.
    pub(super) fn queue_open_url(&mut self, url: &str) -> bool {
        let Some(clean) = is_safe_web_url(url) else { return false };
        let host = url_host(&clean).to_string();
        self.note_links.open_url = Some(clean);
        self.say(format!("Opened {host}"), false);
        true
    }

    /// Takes any web URL queued by clicking a Markdown link or pressing Enter on one.
    pub fn take_open_url(&mut self) -> Option<String> {
        self.note_links.open_url.take()
    }

    /// Hover tooltip lookup for Markdown web URLs (called from `point_at`).
    pub(super) fn hover_url_tip(&mut self, lx: f32, ly: f32, blocked_by_menu: bool) -> bool {
        let blocked = blocked_by_menu
            || (self.cover_open() && !self.cover_in_side(lx, ly))
            || self.edit.is_some()
            || !self.modals().is_empty()
            || self.studio_is_expanded();
        let hit = (!blocked)
            .then(|| {
                self.note_links.hits.iter().find_map(|(r, t)| match t {
                    LinkTarget::Url(u) if r.contains(lx, ly) => Some((*r, u.clone())),
                    LinkTarget::PdfCite(c) if r.contains(lx, ly) => Some((*r, c.tooltip())),
                    LinkTarget::SourceLink(l) if r.contains(lx, ly) => Some((*r, l.tooltip())),
                    _ => None,
                })
            })
            .flatten();
        let next_url = hit.as_ref().map(|(_, u)| u.clone());
        let changed = self.note_links.hovered_url != next_url;
        if let Some((r, u)) = hit {
            self.tip = Some((r, u));
        } else if self.note_links.hovered_url.is_some()
            && self.tip.as_ref().map(|(_, s)| s) == self.note_links.hovered_url.as_ref()
        {
            self.tip = None;
        }
        self.note_links.hovered_url = next_url;
        changed
    }

    /// Left mouse button pressed at physical `(x, y)` in Reading, Debrief, or Chat.
    pub fn text_mouse_down(&mut self, x: f32, y: f32, now: Instant) -> bool {
        if !self.modals().is_empty() || self.edit.is_some() || self.studio_is_expanded() || self.props_is_floating() {
            return false;
        }
        let (lx, ly) = (x / self.scale, y / self.scale);
        if self.scrim_covers(lx, ly) {
            // (The web reader's box is under its own veil: its text selects.)
            return self.web_boxed() && self.web_rect().is_some_and(|r| r.contains(lx, ly)) && self.side_pane_text_mouse_down(lx, ly, now);
        }
        if self.cover_has_pdf() {
            if self.cover_in_side(lx, ly) {
                self.pdf_clear_selection();
                // Fall through so the right side panel's notes stay selectable.
            } else {
                if self.button_at(lx, ly).is_some() {
                    return self.clear_text_selection();
                }
                if self.pdf_text_mouse_down(lx, ly, now) {
                    if let Some(notes) = self.notes.as_mut() {
                        notes.select.clear();
                    }
                    return true;
                }
                return self.clear_text_selection();
            }
        } else if self.cover_open() {
            return false;
        }
        if self.props_contains(lx, ly) {
            return false;
        }
        if self.button_at(lx, ly).is_some() {
            return self.clear_text_selection();
        }
        if self.side_pane_text_mouse_down(lx, ly, now) {
            if let Some(notes) = self.notes.as_mut() {
                notes.select.clear();
            }
            return true;
        }
        if self.reading_visible() && self.reading_text_mouse_down(lx, ly, now) {
            // (A double-click on a thought's own word opens writing there: `write_at.rs`.)
            if self.write_at_double_click(lx, ly, now) {
                return true;
            }
            self.side_pane_clear_selection();
            // (A drag on page mode's text takes the keys from Properties.)
            self.page_text_pressed(lx, ly);
            return true;
        }
        self.clear_text_selection()
    }

    /// Pointer moved while a read-pane text selection drag is active.
    pub fn text_mouse_drag(&mut self, x: f32, y: f32) -> bool {
        let (lx, ly) = (x / self.scale, y / self.scale);
        if self.bar_dragging() {
            return self.bar_mouse_drag(ly);
        }
        if self.cover_has_pdf() && self.pdf_text_dragging() {
            return self.pdf_text_mouse_drag(lx, ly);
        }
        if self.side_pane_text_dragging() {
            return self.side_pane_text_mouse_drag(lx, ly);
        }
        self.reading_text_mouse_drag(lx, ly)
    }

    /// Left button released: returns `true` when a drag or multi-click selection
    /// was completed (suppressing fall-through `click`).
    pub fn text_mouse_up(&mut self) -> bool {
        // (The scrollbar's hold ends too; `|` so a held text drag ends with it.)
        let pdf = self.cover_has_pdf() && self.pdf_text_dragging() && self.pdf_text_mouse_up();
        self.bar_mouse_up() | (pdf || self.side_pane_text_mouse_up() || self.reading_text_mouse_up())
    }

    /// True while a mouse press/drag is active on a read-only text surface
    /// (or the notes' scrollbar thumb is held).
    pub fn text_dragging(&self) -> bool {
        self.bar_dragging() || (self.cover_has_pdf() && self.pdf_text_dragging()) || self.side_pane_text_dragging() || self.notes.as_ref().is_some_and(|n| n.select.is_pressed())
    }

    /// Copies the active Reading, Debrief, or Chat transcript selection into `self.copied`.
    pub fn copy_text_selection(&mut self) -> bool {
        (self.cover_has_pdf() && self.pdf_copy_selection()) || self.side_pane_copy_selection() || self.reading_copy_selection()
    }

    /// Copies the page text's selection only (page mode's middle column
    /// while HEALTH or the player has the side panel's keys).
    pub fn copy_reading_selection(&mut self) -> bool {
        self.reading_copy_selection()
    }

    /// Clears any active Reading, Debrief, or Chat transcript selection.
    pub fn clear_text_selection(&mut self) -> bool {
        let p = self.cover_has_pdf() && self.pdf_clear_selection();
        let a = self.side_pane_clear_selection();
        let b = self.reading_clear_selection();
        p || a || b
    }

    fn reading_text_mouse_down(&mut self, lx: f32, ly: f32, now: Instant) -> bool {
        let clip = self.notes_glass_below_props();
        let origin = (self.body_column().0, self.text_top());
        let Some(notes) = self.notes.as_mut() else { return false };
        notes.select.mouse_down(BlockSlice::Pieces(&notes.pieces), origin, clip, lx, ly, now)
    }

    fn reading_text_mouse_drag(&mut self, lx: f32, ly: f32) -> bool {
        let origin = (self.body_column().0, self.text_top());
        let Some(notes) = self.notes.as_mut() else { return false };
        notes.select.mouse_drag(BlockSlice::Pieces(&notes.pieces), origin, lx, ly)
    }

    fn reading_text_mouse_up(&mut self) -> bool {
        self.notes.as_mut().is_some_and(|n| n.select.mouse_up())
    }

    /// The page's text shows where it can be read: in page mode with a
    /// side panel its middle column, whatever the side panel shows
    /// (HEALTH, a pane, the player); else the side panel's notes place.
    pub(super) fn reading_visible(&self) -> bool {
        let shown = if self.page_mode_on() && self.layout.side.is_some() {
            true
        } else {
            self.pane_shows() == super::side_pane::PaneShows::Notes
                && !self.side_pane_is_open(super::SidePane::Player)
                && !((self.side_pane_is_open(super::SidePane::Rules) || self.side_pane_is_open(super::SidePane::Web)) && self.layout.side.is_none())
        };
        self.edit.is_none() && shown && self.text_area().w > 0.0 && self.text_area().h > 0.0
    }

    fn reading_copy_selection(&mut self) -> bool {
        if !self.reading_visible() {
            return false;
        }
        let Some(text) = self.notes.as_ref().and_then(|n| n.select.selected_text(BlockSlice::Pieces(&n.pieces))) else {
            return false;
        };
        self.copy_selected_string(text)
    }

    fn reading_clear_selection(&mut self) -> bool {
        if !self.reading_visible() {
            return false;
        }
        self.notes.as_mut().is_some_and(|n| n.select.clear())
    }

    #[cfg(feature = "shot-harness")]
    pub fn shot_select_text(&mut self) {
        use super::text_select::{clamp_boundary, TextPos, TextSelection};
        let sel_first = |blocks: BlockSlice<'_>, sel: &mut TextSelection| {
            for bi in 0..blocks.len() {
                let Some((_, _, lines, _)) = blocks.get(bi) else { continue };
                if let Some((li, line)) = lines.iter().enumerate().find(|(_, l)| l.text.len() >= 6) {
                    let end = if lines.len() > li + 1 {
                        let next_end = clamp_boundary(&lines[li + 1].text, lines[li + 1].text.len().min(18));
                        TextPos { block: bi, line: li + 1, byte: next_end }
                    } else {
                        TextPos { block: bi, line: li, byte: line.text.len() }
                    };
                    sel.select_range(TextPos { block: bi, line: li, byte: 0 }, end);
                    return true;
                }
            }
            false
        };
        if self.side_pane_shot_select_text(&sel_first) {
            return;
        }
        if let Some(notes) = self.notes.as_mut() {
            sel_first(BlockSlice::Pieces(&notes.pieces), &mut notes.select);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plex::Selection;
    use std::time::Duration;

    fn folder(name: &str) -> delve::testdir::TestDir {
        let dir = delve::testdir::TestDir::new(&format!("reading-{name}"));
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
        let pages = [
            ("topic", "---\ntitle: Topic\nparents:\n  - library\n---\nA topic.\n"),
            ("claim", "---\ntitle: Claim\nkind: claim\nsources:\n  - one\n  - two\nparents:\n  - topic\nchildren:\n  - alpha\n---\nSee [[Alpha]] and [[Beta]].\n"),
            ("alpha", "---\ntitle: Alpha\n---\nAlpha.\n"),
            ("beta", "---\ntitle: Beta\n---\nBeta.\n"),
        ];
        for (id, text) in pages {
            std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
        }
        dir
    }

    fn link(id: &str, y: f32) -> NoteTarget {
        NoteTarget { what: Target::Link(id.into()), rects: vec![Rect::new(10.0, y, 40.0, 20.0)] }
    }

    fn source(n: usize, y: f32) -> NoteTarget {
        NoteTarget { what: Target::Source(n), rects: vec![Rect::new(-10.0, y, 400.0, 26.0)] }
    }

    /// The claim's notes, laid out by hand (no GPU in tests): two links near
    /// the top, a link far down, and two sources at the end.
    fn scene(name: &str) -> (Scene, delve::testdir::TestDir) {
        let dir = folder(name);
        let mut scene = Scene::new(dir.to_path_buf());
        scene.lens = None;
        scene.motion = false;
        scene.resize(1440.0, 900.0, 1.0);
        scene.go("claim", Instant::now(), false);
        let targets = vec![link("alpha", 0.0), link("beta", 30.0), link("alpha", 1500.0), source(1, 2900.0), source(2, 2930.0)];
        scene.notes = Some(super::super::NotesCache { key: ("claim".into(), 0, 0), pieces: Vec::new(), height: 3000.0, sources: Some(0), targets, select: Default::default() });
        (scene, dir)
    }

    fn at(scene: &Scene) -> Option<Target> {
        scene.notes_target().map(|t| t.what.clone())
    }

    #[test]
    fn targets_come_in_reading_order_and_a_wrapped_link_is_one() {
        let r = |x: f32, y: f32| Rect::new(x, y, 30.0, 20.0);
        let first = [("a".to_string(), r(5.0, 0.0), 0), ("b".to_string(), r(60.0, 0.0), 1), ("b".to_string(), r(0.0, 20.0), 1)];
        let second = [("a".to_string(), r(0.0, 0.0), 2)];
        let parts = vec![(0.0, 0.0, 40.0, &first[..], &[][..], &[][..], None), (0.0, 50.0, 20.0, &[][..], &[][..], &[][..], None), (16.0, 80.0, 20.0, &second[..], &[][..], &[][..], None)];
        let out = build(parts.into_iter(), Some(2), 300.0);
        let what: Vec<Target> = out.iter().map(|t| t.what.clone()).collect();
        assert_eq!(what, vec![Target::Link("a".into()), Target::Link("b".into()), Target::Source(1), Target::Link("a".into())]);
        assert_eq!(out[1].rects.len(), 2, "the wrapped link has a box on each line");
        assert_eq!(out[2].rects[0], Rect::new(-10.0, 77.0, 316.0, 26.0), "the row the notes light");
        assert_eq!(out[3].rects[0], Rect::new(16.0, 80.0, 30.0, 20.0), "from the column's left");
    }

    #[test]
    fn tab_gives_the_notes_the_keys_and_tab_or_esc_gives_them_back() {
        let (mut scene, dir) = scene("tab");
        let now = Instant::now();
        assert!(!scene.notes_have_keys());
        assert!(scene.keys_to_notes());
        assert!(scene.notes_have_keys());
        assert!(scene.reading_key(&Key::Named(NamedKey::Tab), false, false, now));
        assert!(!scene.notes_have_keys());
        scene.keys_to_notes();
        assert!(scene.reading_key(&Key::Named(NamedKey::Escape), false, false, now));
        assert!(!scene.notes_have_keys());
        // Ctrl keys, Space, Backspace and Alt+← are still the map's.
        scene.keys_to_notes();
        assert!(!scene.reading_key(&Key::Named(NamedKey::ArrowLeft), false, true, now));
        assert!(!scene.reading_key(&Key::Named(NamedKey::ArrowRight), false, true, now));
        assert!(!scene.reading_key(&Key::Character(" ".into()), false, false, now));
        assert!(!scene.reading_key(&Key::Named(NamedKey::Backspace), false, false, now));
        assert!(!scene.reading_key(&Key::Character("k".into()), true, false, now));
        assert!(!scene.reading_key(&Key::Named(NamedKey::ArrowUp), false, true, now));
        // Held with a modifier too: nothing that writes, and the map's
        // selection doesn't move or open.
        for (key, ctrl, alt) in [
            (Key::Named(NamedKey::Delete), true, false),
            (Key::Named(NamedKey::Delete), false, true),
            (Key::Named(NamedKey::ArrowRight), true, false),
            (Key::Named(NamedKey::ArrowLeft), true, false),
            (Key::Named(NamedKey::Enter), true, false),
            (Key::Named(NamedKey::Enter), false, true),
            (Key::Named(NamedKey::Escape), false, true),
            (Key::Character("l".into()), true, false),
            (Key::Character("z".into()), true, false),
            (Key::Character("V".into()), true, false),
        ] {
            assert!(scene.reading_key(&key, ctrl, alt, now), "{key:?} ctrl {ctrl} alt {alt}");
            assert!(scene.notes_have_keys(), "{key:?} kept the keys in the notes");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn arrows_scroll_and_step_and_leave_the_map_selection_alone() {
        let (mut scene, dir) = scene("arrows");
        let now = Instant::now();
        scene.keys_to_notes();
        let selection = scene.selection;
        // ↓ ↑ scroll a few lines; ↑ at the top stays there.
        assert!(scene.reading_key(&Key::Named(NamedKey::ArrowDown), false, false, now));
        assert_eq!(scene.notes_scroll, READ_STEP);
        scene.reading_key(&Key::Named(NamedKey::ArrowUp), false, false, now);
        scene.reading_key(&Key::Named(NamedKey::ArrowUp), false, false, now);
        assert_eq!(scene.notes_scroll, 0.0);
        // → steps through what's in view, in order, and stops at the end.
        scene.reading_key(&Key::Named(NamedKey::ArrowRight), false, false, now);
        assert_eq!(at(&scene), Some(Target::Link("alpha".into())));
        scene.reading_key(&Key::Named(NamedKey::ArrowRight), false, false, now);
        assert_eq!(at(&scene), Some(Target::Link("beta".into())));
        assert!(!scene.notes_step(true), "the link far down isn't in view: it stops");
        assert_eq!(at(&scene), Some(Target::Link("beta".into())));
        scene.reading_key(&Key::Named(NamedKey::ArrowLeft), false, false, now);
        assert_eq!(at(&scene), Some(Target::Link("alpha".into())));
        assert!(!scene.notes_step(false), "and at the start");
        // The map's selection never moved.
        assert_eq!(scene.selection, selection);
        assert_eq!(scene.selection, Selection::Center);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stepping_to_one_partly_out_of_view_scrolls_it_in() {
        let (mut scene, dir) = scene("reveal");
        scene.keys_to_notes();
        // Where the notes' words show (Silicon rig's glass is shorter).
        let area = scene.look().notes_glass(scene.layout.notes);
        // Scroll so the far link is just under the bottom edge, half in view.
        let shown_top = |scene: &Scene| scene.text_top() + 1500.0;
        scene.notes_scroll = 0.0;
        scene.scroll_notes(shown_top(&scene) - area.bottom() + 10.0);
        assert!(shown_top(&scene) < area.bottom() && shown_top(&scene) + 20.0 > area.bottom(), "half in view");
        assert!(scene.notes_step(true));
        assert_eq!(at(&scene), Some(Target::Link("alpha".into())));
        assert_eq!(scene.notes_at, Some(2));
        assert!(shown_top(&scene) + 20.0 <= area.bottom() - 8.0 + 0.01, "scrolled whole into view");
        // Nothing in view at all (between the far link and the sources): ← → do nothing, ↑ ↓ scroll.
        scene.notes_scroll = 0.0;
        scene.scroll_notes(2100.0);
        scene.notes_at = None;
        assert!(!scene.notes_step(true) && !scene.notes_step(false));
        let before = scene.notes_scroll;
        scene.reading_key(&Key::Named(NamedKey::ArrowDown), false, false, Instant::now());
        assert!(scene.notes_scroll > before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enter_follows_a_link_or_lights_a_source() {
        let (mut scene, dir) = scene("enter");
        let now = Instant::now();
        scene.keys_to_notes();
        // At the end: the two sources.
        scene.scroll_notes(5000.0);
        scene.reading_key(&Key::Named(NamedKey::ArrowRight), false, false, now);
        assert_eq!(at(&scene), Some(Target::Source(1)));
        scene.reading_key(&Key::Named(NamedKey::Enter), false, false, now);
        assert_eq!(scene.lit_source(now + Duration::from_secs(1)).map(|(n, _)| n), Some(1), "its line and ticks light");
        // Stepping on puts it out; Enter twice turns it on and off.
        scene.reading_key(&Key::Named(NamedKey::ArrowRight), false, false, now);
        assert_eq!(scene.lit_source(now + Duration::from_secs(1)), None);
        scene.notes_enter(now);
        assert_eq!(scene.lit_source(now + Duration::from_secs(1)).map(|(n, _)| n), Some(2));
        scene.notes_enter(now);
        assert_eq!(scene.lit_source(now + Duration::from_secs(1)), None);
        // A link goes there; the keys go back to the map, nothing's outlined.
        scene.notes_scroll = 0.0;
        scene.notes_at = None;
        scene.notes_step(true);
        scene.notes_step(true);
        assert_eq!(at(&scene), Some(Target::Link("beta".into())));
        scene.reading_key(&Key::Named(NamedKey::Enter), false, false, now);
        assert_eq!(scene.focus, "beta");
        assert_eq!(scene.history.last().map(String::as_str), Some("claim"));
        assert!(!scene.notes_have_keys());
        assert_eq!(scene.notes_at, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn boxes_the_chat_writing_and_moving_give_the_keys_back() {
        let (mut scene, dir) = scene("boxes");
        let now = Instant::now();
        // A box: the box has them; closed, the map does.
        scene.keys_to_notes();
        scene.start_agent_box();
        assert!(scene.find.is_some() && !scene.notes_have_keys());
        scene.settle_keys();
        scene.find = None;
        assert!(!scene.notes_have_keys());
        // The chat: back to the map, and Tab can't give them to the notes then.
        scene.keys_to_notes();
        scene.dry = Some(Default::default());
        scene.toggle_chat();
        assert!(scene.chat_open() && !scene.notes_have_keys());
        assert!(!scene.keys_to_notes());
        scene.toggle_chat();
        assert!(!scene.notes_have_keys(), "closing the chat leaves them with the map");
        // Writing (Ctrl+E) takes them, as usual.
        scene.keys_to_notes();
        scene.start_edit();
        assert!(scene.edit.is_some() && !scene.notes_have_keys());
        // (Each frame and each key settles who has them.)
        scene.settle_keys();
        assert!(scene.end_edit());
        assert!(!scene.notes_have_keys(), "after writing, the map has them");
        // Another page (Backspace, a click on the map): the map's, nothing outlined.
        scene.notes = Some(super::super::NotesCache { key: ("claim".into(), 0, 0), pieces: Vec::new(), height: 3000.0, sources: None, targets: vec![link("alpha", 0.0)], select: Default::default() });
        scene.keys_to_notes();
        scene.notes_step(true);
        assert!(scene.notes_at.is_some());
        scene.go("topic", now, true);
        assert!(!scene.notes_have_keys() && scene.notes_at.is_none());
        scene.back(now);
        assert_eq!(scene.focus, "claim");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clicks_in_the_notes_give_them_the_keys_and_on_the_map_take_them() {
        let (mut scene, dir) = scene("clicks");
        let now = Instant::now() + Duration::from_secs(2);
        let notes = scene.layout.notes;
        // An empty bit of the notes (no link there: the hand-made links aren't drawn).
        scene.click(notes.x + notes.w / 2.0, notes.bottom() - 4.0, now);
        assert!(scene.notes_have_keys());
        let hub = scene.layout.hub;
        let (x, y) = hub.mid();
        scene.click(x, y, now);
        assert!(!scene.notes_have_keys());
        assert_eq!(scene.focus, "claim");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
