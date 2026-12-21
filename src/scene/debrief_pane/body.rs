//! Drawing the stop in the reading frame: the head and the group row, then
//! the column (`article.rs`), scrolled, with MORE BELOW.

use super::article::{Masthead, Sizes};
use super::*;

/// How many new link labels a changed stop names before it counts the rest.
const LABELS_NAMED: usize = 3;

impl Scene {
    /// One stop's words in `r`: what it is and where in the tour, the mode
    /// and model, the groups, then its title, status and words in one
    /// column that scrolls. `room`: the height `r` could have had
    /// (a short window drops the head's lines; a short stop doesn't).
    /// `note`: what's shown when it isn't the stop's page, over it.
    /// Returns the quads, the height its words need, and its links.
    #[allow(clippy::type_complexity)] // Drawn, measured, clicked.
    pub(super) fn debrief_body(&mut self, gpu: &Gpu, r: Rect, room: f32, note: Option<&str>) -> (Vec<Quad>, f32, Vec<(Rect, LinkTarget)>) {
        let t = self.theme.clone();
        let s = self.scale;
        let mut quads = Vec::new();
        let Some(pane) = self.debrief.as_ref() else { return (quads, 0.0, Vec::new()) };
        let card = pane.card.clone();
        let stop = pane.stop();
        let ended = pane.ended;
        let colour = if ended { t.agent } else { stop_colour(&t, stop, pane) };
        let handled = self.handled();
        let rail = rail_words(pane, &handled);
        let all_done = !handled.is_empty() && handled.iter().all(Option::is_some);
        let (at, sources) = (pane.at, self.stop_page_of(pane).filter(|_| !ended).map_or(0, |(_, p)| p.sources.len()));
        let wide = r.w >= READER_WIDE;
        let pad = match r.w {
            _ if wide => 44.0,
            w if w >= 600.0 => 28.0,
            _ => 16.0,
        };
        let (x, w) = (r.x + pad, (r.w - pad * 2.0).max(60.0));
        let short = room < 320.0;
        let change = self.changed_words();
        // Another page in the stop's place: its title and text alone.
        let preview = self.previewing();
        // A page that changed reads from its text.
        let changed_text = change.is_some();
        let renamed = changed_text && self.target_renamed();
        // In a short pane retain the title and the changed labels, leaving
        // room for the actual claim before the scrolling cue and the keys.
        let compact_change = change.is_some() && room < 400.0;
        let top = if compact_change { 6.0 } else if wide && room >= 600.0 { 36.0 } else { 12.0 };
        let mut y = r.y + top;
        // Why it's in the pane, first.
        if let Some(note) = note.filter(|_| !compact_change) {
            let (shown, _) = self.fitted(gpu, note, self.label_face(LOOK_TAG), w);
            self.put(&mut quads, &shown, x, y, t.agent, 1.0);
            y += shown.h + 10.0;
        }
        // Another page in its place: the way back, and the decisions off.
        if preview.is_some() {
            let btn = self.word_button(gpu, &mut quads, "RETURN TO REVIEW", x, y, true, t.agent);
            self.button(btn, crate::scene::Button::DebriefReturn);
            let room = x + w - btn.right() - 10.0;
            if room > 80.0 {
                let (shown, _) = self.fitted(gpu, "ESC · DECISIONS WAIT", self.label_face(LOOK_TAG), room);
                self.put(&mut quads, &shown, btn.right() + 10.0, y + (btn.h - shown.h) / 2.0, t.ink2, 1.0);
            }
            y += btn.h + 10.0;
        } else if let Some((changed, labels)) = change {
            let changed = if compact_change { "DEBRIEF · CHANGED ON DISK · READ IT AGAIN" } else { changed };
            let (shown, _) = self.fitted(gpu, changed, self.label_face(LOOK_TAG), w);
            self.put(&mut quads, &shown, x, y, t.label_disputed, 1.0);
            y += shown.h + 4.0;
            // Each new link label Keep would confirm (more than a few are
            // counted: the review list has them all).
            let more = labels.len().saturating_sub(LABELS_NAMED);
            let more = (more > 0).then(|| format!("and {more} more new link label{} · Ctrl+R lists them", if more == 1 { "" } else { "s" }));
            for line in labels.into_iter().take(LABELS_NAMED).chain(more) {
                let (shown, _) = self.fitted(gpu, &line, LOOK_LINE, w);
                self.put(&mut quads, &shown, x, y, t.ink_bright, 1.0);
                y += shown.h + if compact_change { 0.0 } else { 2.0 };
            }
            y += if compact_change { 2.0 } else { 6.0 };
        }
        if !compact_change && preview.is_none() {
            y += self.eyebrow(gpu, &mut quads, (x, y), w) + 8.0;
            // (Visits alone earn no word here: the end counts them.)
            if all_done && !ended {
                let (shown, _) = self.fitted(gpu, "ALL PAGES DONE · ESC CLOSES", self.label_face(LOOK_TAG), w);
                self.put(&mut quads, &shown, x, y, t.label_documented, 1.0);
                y += shown.h + 8.0;
            }
        }
        // The groups: each word and what's left of it, the stop's own lit
        // and underlined; a group with stops waiting brighter than one done.
        let rail_top = y;
        if !compact_change && preview.is_none() && (!short || r.w >= 480.0) {
            let mut gx = x;
            let current = rail.iter().rposition(|(_, _, first)| *first <= at).unwrap_or(0);
            for (k, (words, waits, _)) in rail.iter().enumerate() {
                let shown = self.text(gpu, words, self.label_face(LOOK_TAG));
                // A narrow panel wraps the groups onto another line.
                if gx > x && gx + shown.w > x + w {
                    gx = x;
                    y += 22.0;
                }
                let lit = k == current && !ended;
                self.put(&mut quads, &shown, gx, y, if lit { colour } else if *waits { t.ink2 } else { t.dim }, 1.0);
                if lit {
                    self.solid(&mut quads, Rect::new(gx, y + shown.h + 2.0, shown.w, 2.0), colour, 1.0);
                }
                gx += shown.w + 16.0;
            }
            y += 22.0;
        }
        let rail = (y > rail_top).then(|| Rect::new(x - 6.0, rail_top - 5.0, w + 12.0, y - rail_top + 2.0));
        // A new title scrolls in full, even in the shortest pane.
        let title = match stop {
            _ if preview.is_some() => preview.clone().unwrap_or_default(),
            _ if ended => self.end_title(),
            Stop::Answer => self.title_words(&self.run_asked(&card)),
            Stop::Page(i) => self.debrief.as_ref().map(|p| self.stop_title(&p.debrief.stops[i])).unwrap_or_default(),
            Stop::Fix(i) => self.debrief.as_ref().map(|p| format!("Fix: {}", self.fix_title(&p.debrief.fixes[i]))).unwrap_or_default(),
            Stop::Open(i) => self.debrief.as_ref().map(|p| format!("Left open, {}", self.about_title(&p.debrief.followups[i]))).unwrap_or_default(),
        };
        let sizes = Sizes::of(r.w);
        let head = if compact_change && !renamed {
            let (shown, _) = self.fitted(gpu, &title, LOOK_TITLE, w);
            self.put(&mut quads, &shown, x, y, t.ink_bright, 1.0);
            y += shown.h + 2.0;
            self.solid(&mut quads, Rect::new(x, y, w, 1.0), t.rule, 1.0);
            y += 3.0;
            Masthead::default()
        } else {
            // It stands off the row's underline, less where room is short.
            y += match rail {
                Some(_) if short => 0.0,
                Some(_) if wide && room >= 600.0 => 14.0,
                Some(_) => 6.0,
                None if wide => 10.0,
                None => 0.0,
            };
            let status = self.status_words().filter(|_| preview.is_none() && !ended);
            self.masthead(gpu, (&title, changed_text && !renamed), status, w - 14.0, sizes)
        };
        let under = if compact_change { 4.0 } else if top > 12.0 { 26.0 } else { 10.0 };
        let area = Rect::new(x, y, w, (r.bottom() - under - y).max(0.0));
        let width = area.w - 14.0;
        let parts = self.debrief.as_ref().map(|p| self.stop_parts(p, changed_text)).unwrap_or_default();
        let text = parts.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>().join("\n");
        let key = (text, (width * s) as u32, self.theme_key() ^ u64::from(head.h.to_bits()));
        if self.debrief.as_ref().and_then(|p| p.drawn.as_ref()).is_none_or(|(k, _, _)| *k != key) {
            let article = self.article_pieces(gpu, &parts, head.h, width, sizes, if preview.is_some() { 0 } else { sources });
            if let Some(pane) = self.debrief.as_mut() {
                (pane.sources_at, pane.mark) = (article.sources_at, article.mark);
                pane.drawn = Some((key, article.pieces, article.h));
            }
        }
        let Some(pane) = self.debrief.as_mut() else { return (quads, 0.0, Vec::new()) };
        // Where its parts were drawn, for the guide's outline.
        let body = Rect::new(r.x + 2.0, area.y - 8.0, r.w - 4.0, area.h + 12.0);
        let total = pane.drawn.as_ref().map(|d| d.2).unwrap_or(0.0);
        let need = (area.y - r.y) + total + under;
        // Cut: MORE BELOW gets its own strip under the words.
        let area = if total > area.h { Rect::new(area.x, area.y, area.w, (area.h - MORE_ROOM).max(0.0)) } else { area };
        pane.scroll_max = (total - area.h).max(0.0);
        pane.scroll = pane.scroll.clamp(0.0, pane.scroll_max);
        if renamed {
            pane.limit_title_scroll(width, head.h);
        }
        let (scroll, more_below) = (pane.scroll, pane.scroll < pane.scroll_max);
        let grading = pane.mark.and_then(|(top, h)| {
            let top = area.y - scroll + top;
            let (y, end) = (top.max(area.y), (top + h).min(area.bottom()));
            (end - y >= 12.0).then(|| Rect::new(area.x - 6.0, y - 4.0, area.w + 12.0, end - y + 6.0))
        });
        pane.parts = Some(StopParts { rail, body, grading });
        if area.h < 20.0 {
            if let Some(pane) = self.debrief.as_mut() {
                pane.body_sel.clip = Rect::default();
            }
            return (quads, need, Vec::new());
        }
        let clip = |q: Quad| q.clipped((area.x * s).round(), (area.y * s).round(), (area.w * s).round(), (area.h * s).round());
        let mut one = Vec::new();
        let mut links = Vec::new();
        let mut rows = Vec::new();
        // A source lit from the map (its tick pointed at) or pointed at here.
        let lit_source = self.lit_source(self.frame_now);
        // Only while the map is on the stop's page: the map's ticks number
        // that page's sources (walked off, the stop shows another's).
        let on_page = self.debrief.as_ref().and_then(|p| p.page_of(p.stop())).is_some_and(|id| id == self.focus);
        let sources_at = self.debrief.as_ref().and_then(|p| p.sources_at).filter(|_| on_page);
        let origin = (area.x, area.y - scroll);
        if let Some(pane) = self.debrief.as_mut() {
            if let Some((_, pieces, _)) = pane.drawn.as_ref() {
                one.extend(pane.body_sel.prep_pieces(pieces, origin, area, s, t.text_selected));
            }
        }
        self.masthead_quads(&mut one, &head, origin, area);
        if let Some(mark) = self.debrief.as_ref().and_then(|p| p.mark) {
            self.grade_mark(&mut one, origin, mark, colour);
        }
        let count = self.debrief.as_ref().and_then(|p| p.drawn.as_ref()).map_or(0, |d| d.1.len());
        for k in 0..count {
            let (py, ph) = {
                let p = &self.debrief.as_ref().expect("open").drawn.as_ref().expect("drawn").1[k];
                (origin.1 + p.y, p.shown.h)
            };
            // The page's numbered sources: each line a row to point at.
            if let Some(number) = sources_at.and_then(|(first, n)| k.checked_sub(first).filter(|i| *i < n)).map(|i| i + 1) {
                let row = Rect::new(area.x - 6.0, py - 3.0, area.w - 14.0 + 12.0, ph + 6.0);
                if row.y >= area.y && row.bottom() <= area.bottom() {
                    rows.push((row, number));
                    if let Some((_, level)) = lit_source.filter(|(n, _)| *n == number) {
                        one.extend(self.look().source_lit(&self.ctx(), row, crate::motion::smooth(level)));
                    }
                }
            }
            if py + ph < area.y || py > area.bottom() {
                continue;
            }
            let piece = &self.debrief.as_ref().expect("open").drawn.as_ref().expect("drawn").1[k];
            let fix = piece.fix_stop;
            let parts = Self::piece_parts(piece);
            let start = links.len();
            self.draw_piece_parts(&mut one, parts, area.x, py, area, &mut links);
            for (_, target) in &mut links[start..] {
                target.for_fix(fix);
            }
        }
        self.focus_link_quads(&mut quads);
        quads.extend(one.into_iter().map(clip));
        if let Some(pane) = self.debrief.as_mut() {
            pane.source_rows = rows;
        }
        // A thin edge where the stop is cut, and words saying there's more.
        if more_below {
            self.more_below(gpu, &mut quads, area);
        }
        // `[[Name]]` links go to the page on a click, as in the notes.
        (quads, need, links)
    }

    /// A thin edge at `area`'s foot and "MORE BELOW · WHEEL" under it, in
    /// the `MORE_ROOM` kept clear there: where scrolled words are cut.
    pub(super) fn more_below(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, area: Rect) {
        let (t, s) = (self.theme.clone(), self.scale);
        quads.push(Quad::solid((area.x * s).round(), (area.bottom() * s).round(), (area.w * s).round(), silicon::px(1.0, s), t.rule, 1.0));
        let more = self.text(gpu, "MORE BELOW · WHEEL", self.label_face(LOOK_TAG));
        self.put(quads, &more, area.right() - more.w, area.bottom() + 4.0, t.dim, 1.0);
    }

    /// The theme, hashed: a laid-out stop is kept while it holds.
    pub(super) fn theme_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        format!("{:?}", self.theme).hash(&mut hash);
        hash.finish()
    }

    /// Markdown laid out as the notes lay a page out (`[[links]]` matched,
    /// numbered lists marked), in `look` and to `width`.
    pub(super) fn markdown_pieces(&mut self, gpu: &Gpu, markdown: &str, width: f32, look: Look) -> Vec<NotePiece> {
        if markdown.trim().is_empty() {
            return Vec::new();
        }
        let t = self.theme.clone();
        let (marked, targets) = crate::wiki::marked(&self.graph, markdown);
        self.note_pieces_in(gpu, &marked, width, look, &Theme { fg: t.notes, ..t }, &targets)
    }
}
