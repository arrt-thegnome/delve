//! Library Hub drawing (step 10.9b-2): top-right `← Back to library Esc` button,
//! `"Your libraries"` list with `OPEN` / slug / `MISSING` badges, tilde paths,
//! comma-formatted page counts, `Return` / `Switch` / `New window` buttons, and
//! the read-only `config.toml` startup pin note.
#![allow(clippy::too_many_arguments)]

use std::path::Path;

use delve::libraries::LibraryEntry;

use super::draw::{Btn, Lay};
use super::hub::{HubFocus, HubRowHit};
use super::*;
use crate::theme::contrast;

/// Picks `accent` on `ground` when it meets WCAG AA text contrast (>= 4.5:1),
/// falling back to `fallback` (`t.ink`) so badge labels stay readable on every theme.
fn badge_ink(accent: Rgb, ground: Rgb, fallback: Rgb) -> Rgb {
    if contrast(accent, ground) >= 4.5 { accent } else { fallback }
}

impl Scene {
    /// Minimum font size used for any readable Library Hub text (logical pixels).
    #[cfg(test)]
    pub(crate) const HUB_MIN_FONT_PX: f32 = 12.0;

    /// Every text and mark contrast pair drawn by the Library Hub UI.
    #[cfg(test)]
    pub(crate) fn hub_contrasts(t: &crate::theme::Theme) -> Vec<(String, f32, f32)> {
        let open_ink = badge_ink(t.documented, t.bench, t.ink);
        let missing_ink = badge_ink(t.disputed, t.bench, t.ink);
        vec![
            ("hub section heading & hint on die".into(), contrast(t.ink2, t.die), 4.5),
            ("hub row title on cell".into(), contrast(t.ink, t.cell), 4.5),
            ("hub row title on raised".into(), contrast(t.ink, t.raised), 4.5),
            ("hub row metadata on cell".into(), contrast(t.ink2, t.cell), 4.5),
            ("hub row metadata on raised".into(), contrast(t.ink2, t.raised), 4.5),
            ("hub OPEN badge text on bench".into(), contrast(open_ink, t.bench), 4.5),
            ("hub OPEN badge border on bench".into(), contrast(t.documented, t.bench), 3.0),
            ("hub slug badge text on bench".into(), contrast(t.ink2, t.bench), 4.5),
            ("hub MISSING badge text on bench".into(), contrast(missing_ink, t.bench), 4.5),
            ("hub MISSING badge border on bench".into(), contrast(t.disputed, t.bench), 3.0),
            ("hub plain button text on raised".into(), contrast(t.ink, t.raised), 4.5),
            ("hub primary Switch text on focus".into(), contrast(t.selected_ink, t.focus), 4.5),
            ("hub config.toml pin note on die".into(), contrast(t.ink2, t.die), 4.5),
            ("hub config.toml pin bar on die".into(), contrast(t.cell_edge, t.die), 3.0),
        ]
    }

    /// A text-only button (no key cap): used for `New window`, unselected `Switch`,
    /// and the quiet `Missing` indicator. Returns its rect.
    pub(super) fn wel_text_button(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, words: &str, x: f32, y: f32, lay: Lay, kind: Btn) -> Rect {
        let t = self.theme.clone();
        let r = self.wel_text_button_rect(words, x, y, lay);
        let look = Look::read((0.9 * lay.rem).max(12.0));
        let look = if kind == Btn::Primary { look.bold() } else { look };
        match kind {
            Btn::Primary => quads.push(self.wel_fill(r, 6.0, t.focus, 1.0)),
            Btn::Plain => {
                quads.push(self.wel_fill(r, 6.0, t.raised, 1.0));
                quads.push(self.wel_edge(r, 6.0, 1.0, 0.0, t.kbd_edge, 1.0));
            }
            Btn::Off => quads.push(self.wel_edge(r, 6.0, 1.0, 4.0, t.kbd_edge, 1.0)),
        }
        let ink = match kind {
            Btn::Primary => t.selected_ink,
            Btn::Plain => t.ink,
            Btn::Off => t.ink2,
        };
        let tw = self.wel_width(words, look);
        self.wel_line(gpu, quads, words, look, x + ((r.w - tw) / 2.0).round(), y + ((r.h - self.wel_lh(look)) / 2.0).round(), ink);
        r
    }

    pub(super) fn wel_text_button_rect(&mut self, words: &str, x: f32, y: f32, lay: Lay) -> Rect {
        let look = Look::read((0.9 * lay.rem).max(12.0));
        let w = lay.r(0.6) * 2.0 + self.wel_width(words, look);
        Rect::new(x, y, w.ceil(), (self.wel_lh(look) + lay.r(0.65)).max(28.0))
    }

    /// Draws the right side of the Welcome header when in Hub mode: `← Back to library Esc`,
    /// coexisting cleanly with `TEST · SANDBOX` when `--fresh` is active (wrapping to a
    /// second header row on narrow windows so neither ever collides with `"Delve"`).
    /// Returns the total header height.
    pub(super) fn wel_hub_header_right(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, welcome: &mut Welcome, lay: Lay, x0: f32, col_w: f32, y: f32, name_right: f32, name_h: f32) -> f32 {
        let back_probe = self.wel_button_rect("← Back to library", ("Esc", false), 0.0, 0.0, lay);
        let pill_size = welcome.fresh_sandbox.is_some().then(|| self.wel_fresh_pill_size(gpu, lay));
        let gap = 8.0f32;
        let right_w = back_probe.w + pill_size.map_or(0.0, |(pw, _)| pw + gap);
        if name_right + 12.0 + right_w <= x0 + col_w {
            let row_h = name_h.max(back_probe.h).max(pill_size.map_or(0.0, |(_, ph)| ph));
            let bx = x0 + col_w - back_probe.w;
            let br = self.wel_button(gpu, quads, "← Back to library", ("Esc", false), bx, y + ((row_h - back_probe.h) / 2.0).round(), lay, Btn::Plain);
            welcome.hits.hub.back_to_map = Some(br);
            if let Some((pw, ph)) = pill_size {
                self.wel_draw_fresh_pill(gpu, quads, welcome, lay, bx - gap - pw, y + ((row_h - ph) / 2.0).round(), pw, ph);
            }
            return row_h;
        }
        // Wrap right-side controls to a second row below "Delve".
        let (mut row_y, mut total_h) = (y + name_h + 6.0, name_h + 6.0);
        if let Some((pw, ph)) = pill_size {
            if pw + gap + back_probe.w <= col_w {
                let row_h = ph.max(back_probe.h);
                self.wel_draw_fresh_pill(gpu, quads, welcome, lay, x0, row_y + ((row_h - ph) / 2.0).round(), pw, ph);
                let bx = x0 + col_w - back_probe.w;
                welcome.hits.hub.back_to_map = Some(self.wel_button(gpu, quads, "← Back to library", ("Esc", false), bx, row_y + ((row_h - back_probe.h) / 2.0).round(), lay, Btn::Plain));
                return total_h + row_h;
            }
            self.wel_draw_fresh_pill(gpu, quads, welcome, lay, x0, row_y, pw, ph);
            row_y += ph + 6.0;
            total_h += ph + 6.0;
        }
        let br = self.wel_button(gpu, quads, "← Back to library", ("Esc", false), x0, row_y, lay, Btn::Plain);
        welcome.hits.hub.back_to_map = Some(br);
        total_h + br.h
    }

    /// Compact top bar used when `lay.small` hides the brand header in Hub mode,
    /// keeping `← Back to library Esc` (and `TEST · SANDBOX`) clickable.
    pub(super) fn wel_hub_small_bar(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, welcome: &mut Welcome, lay: Lay, x0: f32, col_w: f32, y: f32) -> f32 {
        let back_probe = self.wel_button_rect("← Back to library", ("Esc", false), 0.0, 0.0, lay);
        let pill_size = welcome.fresh_sandbox.is_some().then(|| self.wel_fresh_pill_size(gpu, lay));
        if let Some((pw, ph)) = pill_size {
            if pw + 8.0 + back_probe.w > col_w {
                self.wel_draw_fresh_pill(gpu, quads, welcome, lay, x0, y, pw, ph);
                let by = y + ph + 4.0;
                let bx = (x0 + col_w - back_probe.w).max(x0);
                let br = self.wel_button(gpu, quads, "← Back to library", ("Esc", false), bx, by, lay, Btn::Plain);
                welcome.hits.hub.back_to_map = Some(br);
                return ph + 4.0 + br.h + lay.r(0.4);
            }
            let row_h = back_probe.h.max(ph);
            self.wel_draw_fresh_pill(gpu, quads, welcome, lay, x0, y + ((row_h - ph) / 2.0).round(), pw, ph);
            let bx = (x0 + col_w - back_probe.w).max(x0);
            welcome.hits.hub.back_to_map = Some(self.wel_button(gpu, quads, "← Back to library", ("Esc", false), bx, y + ((row_h - back_probe.h) / 2.0).round(), lay, Btn::Plain));
            return row_h + lay.r(0.4);
        }
        let bx = (x0 + col_w - back_probe.w).max(x0);
        welcome.hits.hub.back_to_map = Some(self.wel_button(gpu, quads, "← Back to library", ("Esc", false), bx, y, lay, Btn::Plain));
        back_probe.h + lay.r(0.4)
    }

    fn wel_fresh_pill_size(&mut self, gpu: &Gpu, lay: Lay) -> (f32, f32) {
        let pill_text = self.text(gpu, "TEST · SANDBOX", Look::data((0.82 * lay.rem).max(12.0)).bold());
        ((8.0 + 6.0 + 6.0 + pill_text.w + 8.0).ceil(), (pill_text.h + 8.0).max(22.0).ceil())
    }

    fn wel_draw_fresh_pill(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, welcome: &mut Welcome, lay: Lay, px: f32, py: f32, pw: f32, ph: f32) {
        let t = self.theme.clone();
        let pill_text = self.text(gpu, "TEST · SANDBOX", Look::data((0.82 * lay.rem).max(12.0)).bold());
        let (dot, pad_x, gap) = (6.0f32, 8.0f32, 6.0f32);
        let pr = Rect::new(px, py, pw, ph);
        #[cfg(test)]
        {
            welcome.fresh_pill_rect = Some(pr);
        }
        let _ = welcome;
        quads.push(self.wel_fill(pr, 4.0, t.disputed, 0.16));
        quads.push(self.wel_edge(pr, 4.0, 1.0, 0.0, t.disputed, 0.65));
        quads.push(self.wel_fill(Rect::new(px + pad_x, py + ((ph - dot) / 2.0).round(), dot, dot), dot / 2.0, t.disputed, 1.0));
        self.put(quads, &pill_text, px + pad_x + dot + gap, py + ((ph - pill_text.h) / 2.0).round(), t.ink, 1.0);
    }

    /// Draws the `"Your libraries"` section, its visible rows, any Hub-level refusal
    /// message (e.g. missing folder), the optional read-only `config.toml` pin note,
    /// and the `"Start or add a library"` heading above the 4 Welcome choices.
    pub(super) fn wel_hub_section(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, welcome: &mut Welcome, lay: Lay, at: Rect) -> f32 {
        let t = self.theme.clone();
        let mut y = at.y;
        let head_look = Look::read((0.88 * lay.rem).max(12.0)).bold();
        let hint_look = Look::read((0.82 * lay.rem).max(12.0));
        let head_lh = self.wel_lh(head_look);
        self.wel_line(gpu, quads, "Your libraries", head_look, at.x, y, t.ink2);
        let hint = "Enter switches here · Shift+Enter opens a second window";
        let label_w = self.wel_width("Your libraries", head_look);
        let hint_w = self.wel_width(hint, hint_look);
        if !lay.narrow && label_w + 16.0 + hint_w <= at.w {
            self.wel_line(gpu, quads, hint, hint_look, at.right() - hint_w, y + ((head_lh - self.wel_lh(hint_look)) / 2.0).round(), t.ink2);
        }
        y += head_lh + lay.r(0.35);

        let (start, end) = welcome.hub_visible_window(lay.hub_max);
        let total = welcome.hub_entries().len();
        for idx in start..end {
            let entry = welcome.hub_entries()[idx].clone();
            let (row_h, hit) = self.wel_hub_row(gpu, quads, welcome, idx, &entry, lay, Rect::new(at.x, y, at.w, 0.0));
            welcome.hits.hub.rows.push(hit);
            y += row_h + lay.r(0.4);
        }
        if total > (end - start) {
            let (above, below) = (start, total - end);
            let more = match (above, below) {
                (0, b) => format!("+ {b} more · ↑↓ scrolls"),
                (a, 0) => format!("↑ {a} above · ↑↓ scrolls"),
                (a, b) => format!("↑ {a} above · +{b} more below"),
            };
            y += self.wel_line(gpu, quads, &more, hint_look, at.x + lay.r(0.4), y, t.ink2) + lay.r(0.3);
        }
        if !welcome.open {
            if let Some(msg) = welcome.message.clone() {
                let mh = self.wel_message(gpu, quads, &msg, lay, Rect::new(at.x, y, at.w, 0.0));
                welcome.hits.message = Some(Rect::new(at.x, y, at.w, mh));
                y += mh + lay.r(0.45);
            }
        }
        if !lay.small {
            if let Some(pin) = welcome.pinned_by_config().map(Path::to_path_buf) {
                let pin_h = self.wel_hub_pin_note(gpu, quads, welcome, &pin, lay, Rect::new(at.x, y, at.w, 0.0));
                welcome.hits.hub.pin_note = Some(Rect::new(at.x, y, at.w, pin_h));
                y += pin_h + lay.r(0.5);
            }
        }
        y += lay.r(0.3);
        y += self.wel_line(gpu, quads, "Start or add a library", head_look, at.x, y, t.ink2) + lay.r(0.35);
        y - at.y
    }

    fn wel_hub_row(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, welcome: &Welcome, idx: usize, entry: &LibraryEntry, lay: Lay, at: Rect) -> (f32, HubRowHit) {
        let t = self.theme.clone();
        let selected = !welcome.open && matches!(welcome.current_hub_focus(), Some(HubFocus::Library(i)) if i == idx);
        let active = welcome.is_active_entry(entry);
        let (pv, ph) = if lay.narrow { (lay.r(0.5), lay.r(0.7)) } else { (lay.r(0.55), lay.r(0.85)) };
        let btn_gap = 6.0f32;

        // Measure action buttons for this row.
        let (prim_probe, nw_probe) = if !entry.exists {
            (Some(self.wel_text_button_rect("Missing", 0.0, 0.0, lay)), None)
        } else if active {
            (Some(self.wel_button_rect("Return", ("Esc", false), 0.0, 0.0, lay)), None)
        } else {
            let sw = if selected {
                self.wel_button_rect("Switch", ("Enter", false), 0.0, 0.0, lay)
            } else {
                self.wel_text_button_rect("Switch", 0.0, 0.0, lay)
            };
            let nw = self.wel_text_button_rect("New window", 0.0, 0.0, lay);
            (Some(sw), Some(nw))
        };
        let actions_w = prim_probe.map_or(0.0, |r| r.w) + nw_probe.map_or(0.0, |r| btn_gap + r.w);
        let actions_h = prim_probe.map_or(0.0, |r| r.h).max(nw_probe.map_or(0.0, |r| r.h));

        let name_look = Look::read((0.96 * lay.rem).max(13.0)).bold();
        let meta_path_look = Look::data((0.82 * lay.rem).max(12.0));
        let meta_pages_look = Look::read((0.82 * lay.rem).max(12.0));
        let name_lh = self.wel_lh(name_look);
        let meta_lh = self.wel_lh(meta_path_look);
        let text_h = name_lh + 2.0 + meta_lh;
        let stacked = lay.narrow || (at.w - 2.0 * ph - actions_w - 12.0 < 180.0);
        let inner_h = if stacked { text_h + lay.r(0.45) + actions_h } else { text_h.max(actions_h) };
        let h = (2.0 * pv + inner_h + if selected { 2.0 } else { 0.0 }).ceil();
        let r = Rect::new(at.x, at.y, at.w, h);

        quads.push(self.wel_fill(r, 8.0, if selected { t.raised } else { t.cell }, 1.0));
        if selected {
            quads.push(self.wel_edge(Rect::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0), 10.0, 2.0, 0.0, t.focus, 0.16));
            quads.push(self.wel_edge(r, 8.0, 2.0, 0.0, t.focus, 1.0));
        } else {
            quads.push(self.wel_edge(r, 8.0, 1.0, 0.0, t.rule, 1.0));
        }

        let text_x = at.x + ph;
        let text_w = if stacked { at.w - 2.0 * ph } else { (at.w - 2.0 * ph - actions_w - 12.0).max(80.0) };
        let top_y = at.y + pv + if selected { 1.0 } else { 0.0 };

        // Title line: truncated folder name + OPEN / slug / MISSING badges.
        let mut reserve_w = 0.0f32;
        if active {
            reserve_w += self.wel_hub_badge_width("OPEN") + 7.0;
        }
        if !entry.exists {
            reserve_w += self.wel_hub_badge_width("MISSING") + 7.0;
        }
        let name_budget = (text_w - reserve_w).max(60.0);
        let name_shown = self.wel_truncate(&entry.name, name_look, name_budget);
        self.wel_line(gpu, quads, &name_shown, name_look, text_x, top_y, t.ink);
        let mut bx = text_x + self.wel_width(&name_shown, name_look) + 7.0;
        let max_bx = text_x + text_w;
        if active {
            let ink = badge_ink(t.documented, t.bench, t.ink);
            let w = self.wel_hub_badge(gpu, quads, "OPEN", bx, top_y, name_lh, max_bx, t.documented, ink);
            if w > 0.0 {
                bx += w + 6.0;
            }
        }
        if let Some(slug) = &entry.slug {
            let w = self.wel_hub_badge(gpu, quads, slug, bx, top_y, name_lh, max_bx, t.rule, t.ink2);
            if w > 0.0 {
                bx += w + 6.0;
            }
        }
        if !entry.exists {
            let ink = badge_ink(t.disputed, t.bench, t.ink);
            self.wel_hub_badge(gpu, quads, "MISSING", bx, top_y, name_lh, max_bx, t.disputed, ink);
        }

        // Metadata line: tilde path (truncated cleanly if needed) + comma-formatted page count.
        let meta_y = top_y + name_lh + 2.0;
        let pages_str = Welcome::format_pages(entry);
        let pages_w = self.wel_width(&pages_str, meta_pages_look);
        let tilde_raw = welcome.tilde(&entry.path);
        let path_budget = (text_w - pages_w - 8.0).max(40.0);
        let tilde_shown = self.wel_truncate(&tilde_raw, meta_path_look, path_budget);
        self.wel_line(gpu, quads, &tilde_shown, meta_path_look, text_x, meta_y, t.ink2);
        let path_w = self.wel_width(&tilde_shown, meta_path_look);
        if path_w + 6.0 + pages_w <= text_w + 1.0 {
            self.wel_line(gpu, quads, &pages_str, meta_pages_look, text_x + path_w + 6.0, meta_y, t.ink2);
        }

        // Action buttons.
        let (ax, ay) = if stacked {
            (text_x, meta_y + meta_lh + lay.r(0.45))
        } else {
            (r.right() - ph - actions_w, at.y + ((h - actions_h) / 2.0).round())
        };
        let mut primary_rect = None;
        let mut new_window_rect = None;
        if !entry.exists {
            self.wel_text_button(gpu, quads, "Missing", ax, ay, lay, Btn::Off);
        } else if active {
            primary_rect = Some(self.wel_button(gpu, quads, "Return", ("Esc", false), ax, ay, lay, Btn::Plain));
        } else {
            let sw = if selected {
                self.wel_button(gpu, quads, "Switch", ("Enter", false), ax, ay, lay, Btn::Primary)
            } else {
                self.wel_text_button(gpu, quads, "Switch", ax, ay, lay, Btn::Plain)
            };
            let nw = self.wel_text_button(gpu, quads, "New window", sw.right() + btn_gap, ay, lay, Btn::Plain);
            primary_rect = Some(sw);
            new_window_rect = Some(nw);
        }

        (h, HubRowHit { index: idx, row: r, primary: primary_rect, new_window: new_window_rect })
    }

    fn wel_hub_badge_width(&mut self, label: &str) -> f32 {
        (self.wel_width(label, Look::data(12.0)) + 12.0).ceil()
    }

    fn wel_hub_badge(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, label: &str, x: f32, line_y: f32, line_h: f32, max_right: f32, border: Rgb, ink: Rgb) -> f32 {
        let t = self.theme.clone();
        let shown = self.text(gpu, label, Look::data(12.0));
        let pad_x = 6.0f32;
        let w = (shown.w + 2.0 * pad_x).ceil();
        if x + w > max_right {
            return 0.0;
        }
        let h = (shown.h + 4.0).max(18.0).ceil();
        let r = Rect::new(x, line_y + ((line_h - h) / 2.0).round(), w, h);
        quads.push(self.wel_fill(r, 4.0, t.bench, 1.0));
        quads.push(self.wel_edge(r, 4.0, 1.0, 0.0, border, 1.0));
        self.put(quads, &shown, r.x + pad_x, r.y + ((h - shown.h) / 2.0).round(), ink, 1.0);
        w
    }

    fn wel_hub_pin_note(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, welcome: &Welcome, pin: &Path, lay: Lay, at: Rect) -> f32 {
        let t = self.theme.clone();
        let look = Look::read((0.82 * lay.rem).max(12.0));
        let lh = self.wel_lh(look);
        let text = format!("Startup opens {} (set in config.toml). Switching opens the chosen library for this window.", welcome.tilde(pin));
        let (x, inner) = (at.x + 12.0, (at.w - 12.0).max(80.0));
        let lines = self.wel_wrap(&text, look, inner, inner);
        let h = (lines.len().max(1) as f32 * lh + 4.0).ceil();
        quads.push(self.wel_fill(Rect::new(at.x, at.y, 3.0, h), 0.0, t.cell_edge, 1.0));
        let mut y = at.y + 2.0;
        for line in lines {
            y += self.wel_line(gpu, quads, &line, look, x, y, t.ink2);
        }
        h
    }

    /// Truncates `text` with a trailing `…` to fit within `max_w` logical pixels.
    fn wel_truncate(&mut self, text: &str, look: Look, max_w: f32) -> String {
        if self.wel_width(text, look) <= max_w {
            return text.to_string();
        }
        let ell_w = self.wel_width("…", look);
        let budget = (max_w - ell_w).max(0.0);
        let mut end = 0;
        for (i, ch) in text.char_indices() {
            let next = i + ch.len_utf8();
            if self.wel_width(&text[..next], look) > budget {
                break;
            }
            end = next;
        }
        format!("{}…", &text[..end])
    }
}
