//! The welcome screen's drawing (steps 9.6b and 9.6c), split from
//! `welcome.rs`, which holds its state and keys; Sample's and Import's
//! own parts are in `draw/parts.rs`.
// (The drawing's parts take where and how to draw as plain arguments.)
#![allow(clippy::too_many_arguments)]

use super::*;

mod parts;
use parts::{importing_count, path_cut, report_rows, what_import_makes};

/// A key cap in the key line or on a button: its face, and whether it's a
/// Ctrl key (drawn in the Ctrl keys' colour).
pub(super) type Cap = (&'static str, bool);

/// A stretch of words drawn in one look and colour, in a flowed line.
type Run = (String, Look, Rgb);

/// The sizes one frame lays out with (logical pixels).
#[derive(Clone, Copy)]
pub(super) struct Lay {
    pub(super) rem: f32,
    pub(super) narrow: bool,
    /// The name and tagline hide, the notice is one line.
    pub(super) small: bool,
    /// The rows not picked are one line each.
    pub(super) fold: bool,
    /// The box's previews show: the sample's mini map, what Import makes.
    pub(super) extras: bool,
    /// Maximum library rows shown in Hub mode before folding to "+ N more".
    pub(super) hub_max: usize,
}

impl Lay {
    pub(super) fn r(&self, k: f32) -> f32 {
        (k * self.rem).round()
    }
}

impl Scene {
    /// The welcome screen, the window's only view until a library opens:
    /// Delve's name and line, the notice, the four choices with the picked
    /// one's box under it, and the keys that act now. The window can't
    /// scroll, so what doesn't fit folds: first the rows not picked (to one
    /// line each), then, with a box open, the name, tagline and notice,
    /// then the box's previews (the sample's mini map, what Import makes).
    /// Under 600 px either way they fold from the start. The box's last
    /// line is kept in view.
    pub fn welcome_frame(&mut self, gpu: &Gpu, welcome: &mut Welcome) -> Vec<Quad> {
        let s = self.scale;
        let (ww, wh) = (self.size.0 / s, self.size.1 / s);
        let open = welcome.open;
        let lay = Lay { rem: if ww >= 1800.0 { 17.0 } else { 15.0 }, narrow: ww < 600.0, small: false, fold: false, extras: true, hub_max: hub::HUB_MAX_ROWS };
        let small = Lay { fold: true, small: open, hub_max: if open { 1 } else { 2 }, ..lay };
        let steps_plain = [lay, Lay { fold: true, ..lay }, small, Lay { extras: false, ..small }];
        let steps_hub = [
            lay,
            Lay { fold: true, hub_max: 5, ..lay },
            Lay { fold: true, hub_max: 3, ..lay },
            Lay { fold: true, hub_max: 2, ..lay },
            Lay { fold: true, small: open, hub_max: 1, ..lay },
            Lay { fold: true, small: true, extras: false, hub_max: 1, ..lay },
        ];
        let steps: &[Lay] = if welcome.has_hub_list() { &steps_hub } else { &steps_plain };
        let first = match (ww < 600.0 || wh < 600.0, open) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => if welcome.has_hub_list() { 4 } else { 2 },
        };
        let mut drawn = (Vec::new(), 0.0, None);
        for lay in &steps[first..] {
            drawn = self.wel_draw(gpu, welcome, *lay, ww, wh);
            if drawn.1 <= wh {
                break;
            }
        }
        let (mut quads, _, box_bottom) = drawn;
        // The box's last line kept in view.
        if let Some(bottom) = box_bottom.filter(|b| *b + 8.0 > wh) {
            let dy = (wh - 8.0 - bottom).round();
            for q in &mut quads {
                q.rect[1] += dy * s;
                if let Some(clip) = &mut q.clip {
                    clip[1] += dy * s;
                }
            }
            welcome.hits.shift(dy);
        }
        // What the window's top or bottom edge would cut in half (a row
        // above the box, the keys line under it) isn't drawn at all: a
        // row the edge crosses goes whole, its other lines of text too.
        let straddles = |top: f32, bottom: f32, edge: f32| top < edge - 0.5 && bottom > edge + 0.5;
        let cut = |top: f32, bottom: f32| straddles(top, bottom, 0.0) || straddles(top, bottom, self.size.1);
        let mut cut_rows: Vec<(f32, f32)> = welcome.hits.rows.iter().flatten().map(|r| (r.y * s, r.bottom() * s)).filter(|(top, bottom)| cut(*top, *bottom)).collect();
        let off_top = |bottom: f32| bottom <= 0.5;
        if welcome.hits.hub.back_to_map.is_some_and(|r| cut(r.y * s, r.bottom() * s) || off_top(r.bottom() * s)) {
            welcome.hits.hub.back_to_map = None;
        }
        for hit in &welcome.hits.hub.rows {
            let (top, bottom) = (hit.row.y * s, hit.row.bottom() * s);
            if cut(top, bottom) {
                cut_rows.push((top, bottom));
            }
        }
        welcome.hits.hub.rows.retain(|hit| !cut(hit.row.y * s, hit.row.bottom() * s) && !off_top(hit.row.bottom() * s));
        // ...nor can it be clicked, but for the picked row (its click does
        // nothing while its box is open, and the tests find it there).
        let picked = welcome.picked.index();
        for (i, row) in welcome.hits.rows.iter_mut().enumerate() {
            if i != picked && row.is_some_and(|r| cut(r.y * s, r.bottom() * s)) {
                *row = None;
            }
        }
        quads.retain(|q| {
            let (top, bottom) = (q.rect[1], q.rect[1] + q.rect[3]);
            !cut(top, bottom) && !cut_rows.iter().any(|(rt, rb)| top >= rt - 0.5 && bottom <= rb + 0.5)
        });
        quads
    }

    /// One layout of the welcome screen: its quads, where it ends, and
    /// where the open box ends (logical pixels).
    fn wel_draw(&mut self, gpu: &Gpu, welcome: &mut Welcome, lay: Lay, ww: f32, wh: f32) -> (Vec<Quad>, f32, Option<f32>) {
        #[cfg(test)]
        self.made.clear();
        let open = welcome.open;
        let t = self.theme.clone();
        welcome.hits = Hits::default();
        #[cfg(test)]
        {
            welcome.fresh_brand_rect = None;
            welcome.fresh_pill_rect = None;
            welcome.fresh_notice_rect = None;
            welcome.sample_preview_rect = None;
            welcome.sample_dest_rect = None;
        }
        let col_w = 760.0f32.min(ww - 32.0).max(160.0);
        let x0 = ((ww - col_w) / 2.0).floor();
        let gap = if lay.small { lay.r(0.4) } else { lay.rem };
        let mut y = if lay.small { 10.0 } else if lay.narrow { 16.0 } else { (wh * 0.06).round() };
        let mut quads = Vec::new();
        // Delve's name and its line.
        if !lay.small {
            let brand = Look::read(if lay.narrow { 1.5 } else { 2.0 } * lay.rem).bold();
            let name = self.text(gpu, "Delve", brand);
            let side = (0.7 * self.logical_size(brand)).round();
            quads.push(self.wel_fill(Rect::new(x0, y + (name.h - side) / 2.0, side, side), 3.0, t.focus, 1.0));
            let name_right = x0 + side + lay.r(0.6) + name.w;
            #[cfg(test)]
            {
                welcome.fresh_brand_rect = Some(Rect::new(x0, y, name_right - x0, name.h));
            }
            self.put(&mut quads, &name, x0 + side + lay.r(0.6), y, t.ink, 1.0);
            let mut header_h = name.h;
            if welcome.can_return() {
                header_h = self.wel_hub_header_right(gpu, &mut quads, welcome, lay, x0, col_w, y, name_right, name.h);
            } else if welcome.fresh_sandbox.is_some() {
                let pill_look = Look::data((0.82 * lay.rem).max(12.0)).bold();
                let pill_text = self.text(gpu, "TEST · SANDBOX", pill_look);
                let dot = 6.0f32;
                let pad_x = 8.0f32;
                let gap = 6.0f32;
                let pill_w = (pad_x + dot + gap + pill_text.w + pad_x).ceil();
                let pill_h = (pill_text.h + 8.0).max(22.0).ceil();
                let (px, py) = if name_right + 12.0 + pill_w <= x0 + col_w {
                    (x0 + col_w - pill_w, y + ((name.h - pill_h) / 2.0).round())
                } else {
                    header_h += pill_h + 6.0;
                    (x0, y + name.h + 4.0)
                };
                let pr = Rect::new(px, py, pill_w, pill_h);
                #[cfg(test)]
                {
                    welcome.fresh_pill_rect = Some(pr);
                }
                quads.push(self.wel_fill(pr, 4.0, t.disputed, 0.16));
                quads.push(self.wel_edge(pr, 4.0, 1.0, 0.0, t.disputed, 0.65));
                quads.push(self.wel_fill(Rect::new(px + pad_x, py + ((pill_h - dot) / 2.0).round(), dot, dot), dot / 2.0, t.disputed, 1.0));
                self.put(&mut quads, &pill_text, px + pad_x + dot + gap, py + ((pill_h - pill_text.h) / 2.0).round(), t.ink, 1.0);
            }
            y += header_h;
            y += self.wel_line(gpu, &mut quads, TAGLINE, Look::read(lay.rem), x0, y, t.ink2);
            y += gap;
        } else if welcome.can_return() {
            y += self.wel_hub_small_bar(gpu, &mut quads, welcome, lay, x0, col_w, y);
        }
        // Where it looked, and why it stopped (omitted in Library Hub when "Your libraries"
        // is shown and --fresh is not active).
        if !welcome.has_hub_list() || welcome.fresh_sandbox.is_some() {
            let notice_h = self.wel_notice(gpu, &mut quads, welcome, lay, Rect::new(x0, y, col_w, 0.0));
            #[cfg(test)]
            {
                welcome.fresh_notice_rect = Some(Rect::new(x0, y, col_w, notice_h));
            }
            y += notice_h + gap;
        }
        if welcome.has_hub_list() {
            y += self.wel_hub_section(gpu, &mut quads, welcome, lay, Rect::new(x0, y, col_w, 0.0));
        }
        // The four choices, the picked one's box under it.
        let mut box_bottom = None;
        for choice in Choice::ALL {
            let (row, row_h) = self.wel_row(gpu, welcome, choice, lay, Rect::new(x0, y, col_w, 0.0));
            welcome.hits.rows[choice.index()] = Some(Rect::new(x0, y, col_w, row_h));
            if open && choice == welcome.picked {
                let overlap = lay.r(0.5);
                let (boxed, box_h) = self.wel_box(gpu, welcome, lay, Rect::new(x0, y + row_h - overlap, col_w, 0.0));
                quads.extend(boxed);
                quads.extend(row);
                y += row_h - overlap + box_h;
                box_bottom = Some(y);
            } else {
                quads.extend(row);
                y += row_h;
            }
            y += if lay.small { lay.r(0.4) } else { lay.r(0.6) };
        }
        // The keys that act right now.
        y += gap - lay.r(0.6);
        y += self.wel_keys(gpu, &mut quads, welcome, lay, Rect::new(x0, y, col_w, 0.0));
        (quads, y, box_bottom)
    }

    /// A click (physical pixels) on the welcome screen: a row picks and
    /// opens its box; the box's buttons, its matches and the path box.
    pub fn welcome_click(&mut self, welcome: &mut Welcome, x: f32, y: f32) -> WelcomeDid {
        let (lx, ly) = (x / self.scale, y / self.scale);
        let on = |r: Option<Rect>| r.is_some_and(|r| r.contains(lx, ly));
        // Clicks wait for a running import, as keys do.
        if welcome.importing.is_some() {
            return WelcomeDid::Nothing;
        }
        if on(welcome.hits.hub.back_to_map) {
            return WelcomeDid::Cancel;
        }
        if welcome.open {
            for kind in delve::sample::SampleKind::ALL {
                if on(welcome.hits.sample_tabs[kind.index()]) {
                    return welcome.select_sample(kind);
                }
            }
            if on(welcome.hits.button) {
                return welcome.act();
            }
            if on(welcome.hits.hub.box_new_window) {
                return welcome.act_with(true);
            }
            if on(welcome.hits.back) {
                return welcome.close();
            }
            if on(welcome.hits.choose) {
                return welcome.ask();
            }
            if let Some(i) = welcome.hits.completions.iter().position(|r| r.contains(lx, ly)) {
                welcome.highlighted = Some(i);
                if welcome.picked == Choice::Import {
                    welcome.take_highlighted();
                    return WelcomeDid::Redraw;
                }
                return welcome.act();
            }
            if let Some(hit) = welcome.hits.input.filter(|h| h.rect.contains(lx, ly)) {
                let physical = self.px(hit.look);
                hit.click(&mut welcome.input, &mut self.text, physical, self.scale, lx);
                return WelcomeDid::Redraw;
            }
            // Import's other box: it gets the keys, and the caret goes where clicked.
            if let Some(hit) = welcome.hits.other.filter(|h| h.rect.contains(lx, ly)) {
                let field = if welcome.field == Field::Source { Field::Dest } else { Field::Source };
                welcome.go_to(field);
                let physical = self.px(hit.look);
                hit.click(&mut welcome.input, &mut self.text, physical, self.scale, lx);
                return WelcomeDid::Redraw;
            }
        }
        for hit in welcome.hits.hub.rows.clone() {
            if on(hit.primary) {
                return welcome.hub_activate_library(hit.index, false);
            }
            if on(hit.new_window) {
                return welcome.hub_activate_library(hit.index, true);
            }
            if hit.row.contains(lx, ly) {
                return welcome.hub_select_library(hit.index);
            }
        }
        let Some(choice) = Choice::ALL.into_iter().find(|c| on(welcome.hits.rows[c.index()])) else { return WelcomeDid::Nothing };
        if welcome.open && welcome.picked == choice {
            return WelcomeDid::Nothing;
        }
        if welcome.open {
            welcome.close();
        }
        welcome.picked = choice;
        welcome.set_hub_choice(choice);
        welcome.open_box()
    }

    /// Whether the pointer (physical pixels) is over something a click does.
    pub fn welcome_pointing(&self, welcome: &Welcome, x: f32, y: f32) -> bool {
        let (lx, ly) = (x / self.scale, y / self.scale);
        let hits = &welcome.hits;
        if welcome.importing.is_some() {
            return false;
        }
        let open_row = welcome.open.then(|| hits.rows[welcome.picked.index()]).flatten();
        let other = hits.other.map(|h| h.rect);
        let hub_hit = hits.hub.back_to_map.is_some_and(|r| r.contains(lx, ly))
            || hits.hub.box_new_window.is_some_and(|r| r.contains(lx, ly))
            || hits.hub.rows.iter().any(|h| h.row.contains(lx, ly) || h.primary.is_some_and(|r| r.contains(lx, ly)) || h.new_window.is_some_and(|r| r.contains(lx, ly)));
        hub_hit
            || hits.rows.iter().flatten().filter(|r| Some(**r) != open_row).chain(hits.sample_tabs.iter().flatten()).chain(hits.choose.iter()).chain(hits.button.iter()).chain(hits.back.iter()).chain(other.iter()).chain(hits.completions.iter()).any(|r| r.contains(lx, ly))
    }

    // ---- drawing's parts (logical pixels in, physical quads out) ----

    pub(super) fn wel_fill(&self, r: Rect, radius: f32, rgb: Rgb, alpha: f32) -> Quad {
        let s = self.scale;
        Quad::rounded((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), radius * s, rgb, alpha)
    }

    pub(super) fn wel_edge(&self, r: Rect, radius: f32, width: f32, dash: f32, rgb: Rgb, alpha: f32) -> Quad {
        let s = self.scale;
        Quad::outline((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), radius * s, width * s, dash * s, rgb, alpha)
    }

    /// A line's height for `look` (1.45 of its size, as the mock-up's).
    pub(super) fn wel_lh(&self, look: Look) -> f32 {
        (self.logical_size(look) * 1.45).round()
    }

    pub(super) fn wel_width(&mut self, words: &str, look: Look) -> f32 {
        let physical = self.px(look);
        self.text.measure(words, physical) / self.scale
    }

    /// One line of words at (x, y), centred in its line height; the height.
    pub(super) fn wel_line(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, words: &str, look: Look, x: f32, y: f32, rgb: Rgb) -> f32 {
        let lh = self.wel_lh(look);
        let shown = self.text(gpu, words, look);
        self.put(quads, &shown, x, y + ((lh - shown.h) / 2.0).round(), rgb, 1.0);
        lh
    }

    /// `words` broken into lines no wider than `max` (the first `first`):
    /// at spaces, and inside a word too long for a line (a path), after a
    /// `/` where one is near.
    pub(super) fn wel_wrap(&mut self, words: &str, look: Look, first: f32, max: f32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let mut line = String::new();
        let width = |lines: &Vec<String>| if lines.is_empty() { first } else { max };
        for word in words.split(' ').filter(|w| !w.is_empty()) {
            let joined = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if self.wel_width(&joined, look) <= width(&lines) {
                line = joined;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            let mut rest = word.to_string();
            while self.wel_width(&rest, look) > width(&lines) {
                let chars: Vec<(usize, char)> = rest.char_indices().collect();
                let mut fit = 1;
                while fit < chars.len() && self.wel_width(&rest[..chars[fit].0], look) <= width(&lines) {
                    fit += 1;
                }
                let mut cut = chars[(fit - 1).max(1).min(chars.len() - 1)].0;
                if let Some(slash) = rest[..cut].rfind('/').filter(|i| *i + 1 >= cut / 2 && *i + 1 < cut) {
                    cut = slash + 1;
                }
                lines.push(rest[..cut].to_string());
                rest = rest[cut..].to_string();
            }
            line = rest;
        }
        if !line.is_empty() {
            lines.push(line);
        }
        lines
    }

    /// A key cap at (x, y) in a line `lh` tall: its width.
    fn wel_cap(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, (face, ctrl): Cap, x: f32, y: f32, lh: f32, lay: Lay, dim: bool) -> f32 {
        let t = self.theme.clone();
        let look = Look::data(0.86 * lay.rem);
        let shown = self.text(gpu, face, look);
        let pad = (0.4 * self.logical_size(look)).round();
        let w = (shown.w + 2.0 * pad).max((1.6 * self.logical_size(look)).round());
        let h = (self.logical_size(look) * 1.45).round() + 2.0;
        let r = Rect::new(x, y + ((lh - h) / 2.0).round(), w, h);
        quads.push(self.wel_fill(r, 4.0, if ctrl { t.kbd_ctrl } else { t.kbd }, 1.0));
        quads.push(self.wel_edge(r, 4.0, 1.0, 0.0, t.kbd_edge, 1.0));
        // (The bottom edge is 2 px, as a key's.)
        quads.push(self.wel_fill(Rect::new(r.x + 3.0, r.bottom() - 2.0, r.w - 6.0, 1.0), 0.0, t.kbd_edge, 1.0));
        self.put(quads, &shown, x + ((w - shown.w) / 2.0).round(), r.y + ((h - shown.h) / 2.0).round(), if dim { t.dim } else { t.ink2 }, 1.0);
        w
    }

    /// The notice: where Delve looked and why it stopped (one line when folded).
    fn wel_notice(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, welcome: &Welcome, lay: Lay, at: Rect) -> f32 {
        let t = self.theme.clone();
        let (title, why, short) = welcome.notice();
        let (pv, ph) = if lay.small { (lay.r(0.4), lay.r(0.7)) } else { (lay.r(0.7), lay.r(0.9)) };
        let inner = at.w - 2.0 * ph;
        let body = Look::read(lay.rem);
        let lh = self.wel_lh(body);
        let lines = self.wel_wrap(if lay.small { &short } else { &why }, body, inner, inner);
        let title_h = if lay.small { 0.0 } else { lh };
        let h = 2.0 * pv + title_h + lines.len() as f32 * lh;
        let r = Rect::new(at.x, at.y, at.w, h);
        quads.push(self.wel_fill(r, 8.0, t.bench2, 1.0));
        if welcome.fresh_sandbox.is_some() {
            quads.push(self.wel_fill(r, 8.0, t.disputed, 0.12));
            quads.push(self.wel_edge(r, 8.0, 1.0, 0.0, t.disputed, 0.58));
        } else {
            quads.push(self.wel_edge(r, 8.0, 1.0, 0.0, t.rule, 1.0));
        }
        let mut y = at.y + pv;
        if !lay.small {
            y += self.wel_line(gpu, quads, title, body.bold(), at.x + ph, y, t.ink);
        }
        for line in lines {
            y += self.wel_line(gpu, quads, &line, body, at.x + ph, y, t.ink2);
        }
        h
    }

    /// A choice's row: its number ("›" before it when picked), its name and
    /// line, and Enter's cap while picked with its box shut. The quads
    /// (drawn after its box) and height.
    fn wel_row(&mut self, gpu: &Gpu, welcome: &Welcome, choice: Choice, lay: Lay, at: Rect) -> (Vec<Quad>, f32) {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let picked = welcome.choice_is_focused(choice);
        let folded = lay.fold && !picked;
        let (pv, ph) = match (folded, lay.narrow) {
            (true, _) => (lay.r(0.35), lay.r(if lay.narrow { 0.75 } else { 1.0 })),
            (false, true) => (lay.r(0.65), lay.r(0.75)),
            (false, false) => (lay.r(0.85), lay.r(1.0)),
        };
        let gap = lay.r(if lay.narrow { 0.6 } else { 0.9 });
        let number = Look::data(lay.rem).bold();
        let title_look = Look::read(if folded { 1.0 } else { 1.12 } * lay.rem).bold();
        let line_look = Look::read(lay.rem);
        let numbered = if picked { format!("› {}", choice.index() + 1) } else { (choice.index() + 1).to_string() };
        let number_w = self.wel_width(&numbered, number).max(lay.r(1.6)).ceil();
        let go = picked && !welcome.open && !lay.narrow;
        let go_w = if go { self.wel_cap_width("Enter", lay) + lay.r(0.9) } else { 0.0 };
        let text_x = at.x + ph + number_w + gap;
        let text_w = at.w - 2.0 * ph - number_w - gap - go_w;
        let lines = if folded { Vec::new() } else { self.wel_wrap(choice.line(), line_look, text_w, text_w) };
        let (title_lh, line_lh) = (self.wel_lh(title_look), self.wel_lh(line_look));
        let h = 2.0 * pv + title_lh + lines.len() as f32 * line_lh + if picked { 2.0 } else { 0.0 };
        let r = Rect::new(at.x, at.y, at.w, h);
        quads.push(self.wel_fill(r, 8.0, if picked { t.raised } else { t.cell }, 1.0));
        if picked {
            // The focus border, 2 px, with a soft ring round it.
            quads.push(self.wel_edge(Rect::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0), 10.0, 2.0, 0.0, t.focus, 0.16));
            quads.push(self.wel_edge(r, 8.0, 2.0, 0.0, t.focus, 1.0));
        } else {
            quads.push(self.wel_edge(r, 8.0, 1.0, 0.0, t.rule, 1.0));
        }
        let number_lh = self.wel_lh(number);
        let shown = self.text(gpu, &numbered, number);
        let number_y = at.y + ((h - number_lh) / 2.0).round() + ((number_lh - shown.h) / 2.0).round();
        self.put(&mut quads, &shown, at.x + ph + ((number_w - shown.w) / 2.0).round(), number_y, if picked { t.focus } else { t.dim }, 1.0);
        let mut y = at.y + pv + if picked { 1.0 } else { 0.0 };
        self.wel_line(gpu, &mut quads, choice.title(), title_look, text_x, y, t.ink);
        y += title_lh;
        for line in lines {
            y += self.wel_line(gpu, &mut quads, &line, line_look, text_x, y, t.ink2);
        }
        if go {
            self.wel_cap(gpu, &mut quads, ("Enter", false), r.right() - ph - go_w + lay.r(0.9), at.y, h, lay, true);
        }
        (quads, h)
    }

    /// A button: its words, a cap after them; the primary one filled in
    /// the focus colour, an unavailable one dashed. Its rect.
    pub(super) fn wel_button(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, words: &str, cap: Cap, x: f32, y: f32, lay: Lay, kind: Btn) -> Rect {
        let t = self.theme.clone();
        let r = self.wel_button_rect(words, cap, x, y, lay);
        let look = if kind == Btn::Primary { Look::read(0.95 * lay.rem).bold() } else { Look::read(0.95 * lay.rem) };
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
            Btn::Off => t.dim,
        };
        let pad = lay.r(0.7);
        self.wel_line(gpu, quads, words, look, x + pad, y + lay.r(0.4), ink);
        let words_w = self.wel_width(words, look);
        let cap_x = x + pad + words_w + lay.r(0.45);
        if kind == Btn::Primary {
            // (On the focus colour: the cap's edge and face in the button's ink.)
            let cap_look = Look::data(0.86 * lay.rem);
            let shown = self.text(gpu, cap.0, cap_look);
            let cw = self.wel_cap_width(cap.0, lay);
            let ch = (self.logical_size(cap_look) * 1.45).round() + 2.0;
            let cr = Rect::new(cap_x, y + ((r.h - ch) / 2.0).round(), cw, ch);
            quads.push(self.wel_edge(cr, 4.0, 1.0, 0.0, t.selected_ink, 0.45));
            self.put(quads, &shown, cap_x + ((cw - shown.w) / 2.0).round(), cr.y + ((ch - shown.h) / 2.0).round(), t.selected_ink, 1.0);
        } else {
            self.wel_cap(gpu, quads, cap, cap_x, y, r.h, lay, kind == Btn::Off);
        }
        r
    }

    fn wel_cap_width(&mut self, face: &str, lay: Lay) -> f32 {
        let look = Look::data(0.86 * lay.rem);
        let size = self.logical_size(look);
        (self.wel_width(face, look) + 2.0 * (0.4 * size).round()).max((1.6 * size).round())
    }

    pub(super) fn wel_button_rect(&mut self, words: &str, cap: Cap, x: f32, y: f32, lay: Lay) -> Rect {
        let look = Look::read(0.95 * lay.rem).bold();
        let w = lay.r(0.7) * 2.0 + self.wel_width(words, look) + lay.r(0.45) + self.wel_cap_width(cap.0, lay);
        Rect::new(x, y, w.ceil(), self.wel_lh(look) + lay.r(0.8))
    }

    /// The open box under the picked row: the path box(es) and the Choose
    /// button, or the sample's note and mini map, or the import's notes
    /// folder; the message line (or the import's count, or its "Imported");
    /// what Create writes, Tab's matches, what Import makes, or the
    /// import's report; and the box's button(s). Its quads (drawn before
    /// the row) and height.
    fn wel_box(&mut self, gpu: &Gpu, welcome: &mut Welcome, lay: Lay, at: Rect) -> (Vec<Quad>, f32) {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let (ph, inner) = (lay.r(1.0), at.w - 2.0 * lay.r(1.0));
        let x = at.x + ph;
        let row_gap = lay.r(0.6);
        let mut y = at.y + lay.r(0.5) + lay.r(1.05);
        let label_look = Look::read(0.9 * lay.rem);
        let small = Look::read(0.92 * lay.rem);
        match welcome.picked {
            Choice::Create | Choice::Open => {
                let label = if welcome.picked == Choice::Create { "Folder for the new library" } else { "Library folder" };
                y += self.wel_line(gpu, &mut quads, label, label_look, x, y, t.ink2) + lay.r(0.3);
                y += self.wel_path_box(gpu, &mut quads, welcome, lay, Rect::new(x, y, inner, 0.0), Field::Source) + row_gap;
            }
            Choice::Import if welcome.report.is_none() => {
                for (field, label) in [(Field::Source, "Notes folder (read only, never changed)"), (Field::Dest, "New library")] {
                    y += self.wel_line(gpu, &mut quads, label, label_look, x, y, t.ink2) + lay.r(0.3);
                    y += self.wel_path_box(gpu, &mut quads, welcome, lay, Rect::new(x, y, inner, 0.0), field) + row_gap;
                }
            }
            Choice::Import => {
                // The report: the notes folder as words, no box (a long
                // one keeps its end, so the report fits a small window).
                y += self.wel_line(gpu, &mut quads, "Notes folder", label_look, x, y, t.ink2);
                let shown = vec![(path_cut(welcome.source_text()), Look::data(0.92 * lay.rem), t.ink)];
                y += self.wel_flow(gpu, &mut quads, &shown, x, y, inner, small) + row_gap;
            }
            Choice::Sample => {
                y += self.wel_sample_picker(gpu, &mut quads, welcome, lay, Rect::new(x, y, inner, 0.0)) + row_gap;
            }
        }
        let shown_msg = match (&welcome.report, &welcome.importing) {
            // (A message on the report, Open it's "Already open:", says what Enter did.)
            (Some(report), _) => Some(welcome.message.clone().unwrap_or_else(|| Msg::new(Tone::Done, "Imported", format!("into {}", path_cut(&welcome.tilde(&report.dest)))))),
            (None, Some(progress)) => Some(Msg::new(Tone::Info, "Importing…", importing_count(progress))),
            (None, None) => welcome.message.clone(),
        };
        if let Some(msg) = shown_msg {
            let h = self.wel_message(gpu, &mut quads, &msg, lay, Rect::new(x, y, inner, 0.0));
            welcome.hits.message = Some(Rect::new(x, y, inner, h));
            y += h + row_gap;
        }
        if let Some(report) = welcome.report.clone() {
            let rows = report_rows(&report, lay, &t);
            y += self.wel_rows(gpu, &mut quads, &rows, lay, Rect::new(x, y, inner, 0.0)) + row_gap;
        } else if welcome.picked == Choice::Import && welcome.completions.is_empty() && welcome.importing.is_none() && lay.extras {
            let rows = what_import_makes(lay, &t);
            y += self.wel_rows(gpu, &mut quads, &rows, lay, Rect::new(x, y, inner, 0.0)) + row_gap;
        }
        if welcome.picked == Choice::Create {
            y += self.wel_line(gpu, &mut quads, "Delve writes these, then opens it:", small, x, y, t.ink2) + lay.r(0.2);
            let (name, about) = (Look::data(0.9 * lay.rem), Look::read(0.9 * lay.rem));
            for (file, what) in [("README.md", "your truth rules"), ("pages/home.md", "your editable home page"), ("FORMAT.md", "the page format"), ("pages/getting-started.md", "a first page"), (".git/", "an empty git repository")] {
                let w = self.wel_width(file, name);
                self.wel_line(gpu, &mut quads, file, name, x, y, t.ink2);
                y += self.wel_line(gpu, &mut quads, &format!("· {what}"), about, x + w + lay.r(0.4), y, t.dim);
            }
            y += row_gap;
        }
        if matches!(welcome.picked, Choice::Open | Choice::Import) && !welcome.completions.is_empty() {
            let look = Look::data(0.92 * lay.rem);
            let lh = self.wel_lh(look) + lay.r(0.3);
            for (i, path) in welcome.completions.clone().iter().enumerate() {
                let r = Rect::new(x, y, inner, lh);
                let lit = welcome.highlighted == Some(i);
                if lit {
                    quads.push(self.wel_fill(r, 4.0, t.focus, 0.16));
                }
                let fitted = self.wel_wrap(path, look, inner - lay.r(1.0), inner - lay.r(1.0));
                let shown = fitted.first().cloned().unwrap_or_default();
                self.wel_line(gpu, &mut quads, &shown, look, x + lay.r(0.5), y + lay.r(0.15), if lit { t.ink } else { t.ink2 });
                welcome.hits.completions.push(r);
                y += lh + 1.0;
            }
            if welcome.more > 0 {
                y += self.wel_line(gpu, &mut quads, &format!("+{} more: type more of the name", welcome.more), small, x + lay.r(0.5), y, t.dim);
            }
            y += row_gap - 1.0;
        }
        // The box's button, right (the report's Back before it); left of
        // it, how Tab goes on through matches, or what a key there does.
        let sample_open = format!("Open {}", welcome.sample_kind.title());
        let words: &str = match welcome.picked {
            Choice::Create => "Create",
            Choice::Open => "Open",
            Choice::Sample => &sample_open,
            Choice::Import if welcome.report.is_some() => "Open it",
            Choice::Import => "Import",
        };
        let enter = ("Enter", false);
        let kind = if welcome.importing.is_some() { Btn::Off } else { Btn::Primary };
        let probe = self.wel_button_rect(words, enter, 0.0, 0.0, lay);
        let back = welcome.report.is_some().then(|| self.wel_button_rect("Back", ("Esc", false), 0.0, 0.0, lay));
        let hub_nw = (welcome.can_return() && matches!(welcome.picked, Choice::Create | Choice::Open | Choice::Sample) && welcome.report.is_none())
            .then(|| self.wel_text_button_rect("New window", 0.0, 0.0, lay));
        let buttons_w = probe.w + back.map_or(0.0, |b| b.w + lay.r(0.5)) + hub_nw.map_or(0.0, |b| b.w + lay.r(0.5));
        let note: Option<(Option<Cap>, String)> = if welcome.completions.len() > 1 {
            Some((None, format!("{} folders match · Tab again for the next", welcome.completions.len() + welcome.more)))
        } else if welcome.report.is_some() {
            Some((None, "Back keeps the new library on disk, unopened.".into()))
        } else if welcome.picked == Choice::Import && welcome.field == Field::Source && welcome.importing.is_none() {
            Some((Some(enter), "moves to New library".into()))
        } else if hub_nw.is_some() {
            Some((None, "Shift+Enter opens in a second window".into()))
        } else {
            None
        };
        // The note beside the buttons, or over them when it won't fit on one line there.
        if let Some((cap, note)) = note {
            let cap_w = cap.map_or(0.0, |c| self.wel_cap_width(c.0, lay) + lay.r(0.3));
            let room = inner - buttons_w - lay.r(0.5) - cap_w;
            let beside = self.wel_width(&note, small) <= room;
            let line_h = if beside { probe.h } else { self.wel_lh(small) };
            let mut nx = x;
            if let Some(cap) = cap {
                nx += self.wel_cap(gpu, &mut quads, cap, nx, y, line_h, lay, true) + lay.r(0.3);
            }
            if beside {
                self.wel_line(gpu, &mut quads, &note, small, nx, y + ((probe.h - self.wel_lh(small)) / 2.0).round(), t.ink2);
            } else {
                for line in self.wel_wrap(&note, small, inner - cap_w, inner) {
                    self.wel_line(gpu, &mut quads, &line, small, nx, y, t.ink2);
                    nx = x;
                    y += self.wel_lh(small);
                }
                y += lay.r(0.4);
            }
        }
        let mut right = x + inner - probe.w;
        let button = self.wel_button(gpu, &mut quads, words, enter, right, y, lay, kind);
        welcome.hits.button = Some(button);
        if let Some(nw) = hub_nw {
            right -= nw.w + lay.r(0.5);
            let nw_y = y + ((button.h - nw.h) / 2.0).round();
            welcome.hits.hub.box_new_window = Some(self.wel_text_button(gpu, &mut quads, "New window", right, nw_y, lay, Btn::Plain));
        }
        if let Some(back) = back {
            right -= back.w + lay.r(0.5);
            welcome.hits.back = Some(self.wel_button(gpu, &mut quads, "Back", ("Esc", false), right, y, lay, Btn::Plain));
        }
        y += button.h + lay.r(0.9);
        let h = y - at.y;
        let r = Rect::new(at.x, at.y, at.w, h);
        let mut boxed = vec![self.wel_fill(r, 8.0, t.bench2, 1.0), self.wel_edge(r, 8.0, 1.0, 0.0, t.rule, 1.0)];
        boxed.extend(quads);
        (boxed, h)
    }

    /// A path box: the one with the keys (focus-ringed, with a caret) or
    /// Import's other one; "Choose folder…" beside the first (under it,
    /// where the box would be under 14 rem). The height.
    fn wel_path_box(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, welcome: &mut Welcome, lay: Lay, at: Rect, field: Field) -> f32 {
        let t = self.theme.clone();
        let look = Look::data(0.95 * lay.rem);
        let (pv, ph) = (lay.r(0.45), lay.r(0.6));
        let input_h = self.wel_lh(look) + 2.0 * pv + 2.0;
        let keys = field == welcome.field || welcome.picked != Choice::Import;
        let choose = field == Field::Source;
        let words = if welcome.no_dialog { "No folder dialog here" } else { "Choose folder…" };
        let cap = ("Ctrl+O", true);
        let probe = self.wel_button_rect(words, cap, 0.0, 0.0, lay);
        let gap = lay.r(0.5);
        let beside = choose && at.w - probe.w - gap >= lay.r(14.0);
        let input_w = if beside { at.w - probe.w - gap } else { at.w };
        let r = Rect::new(at.x, at.y, input_w, input_h);
        if keys {
            quads.push(self.wel_edge(Rect::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0), 8.0, 2.0, 0.0, t.focus, 0.16));
        }
        quads.push(self.wel_fill(r, 6.0, t.die, 1.0));
        quads.push(self.wel_edge(r, 6.0, 1.0, 0.0, if keys { t.focus } else { t.cell_edge }, 1.0));
        let clip = Rect::new(r.x + ph, r.y + 1.0, r.w - 2.0 * ph, r.h - 2.0);
        let hit = InputHit { rect: r, clip, text_x: clip.x, avail_w: clip.w - 2.0, look };
        let physical = self.px(look);
        let input = if keys { &mut welcome.input } else { &mut welcome.other };
        input.sync_scroll(&mut self.text, physical, self.scale, hit.avail_w);
        let input = input.clone();
        let lh = self.wel_lh(look);
        let style = InputStyle {
            look,
            text_color: t.ink,
            placeholder_color: t.dim,
            selection_color: t.text_selected,
            caret_color: t.ink,
            caret_top: r.y + pv + 1.0 + ((lh - self.logical_size(look) * 1.2) / 2.0).round(),
            caret_h: (self.logical_size(look) * 1.2).round(),
            text_y: None,
            placeholder_gap: 0.0,
            show_caret: keys && welcome.importing.is_none(),
        };
        let placeholder = match (welcome.picked, field) {
            (Choice::Open, _) => "~/Documents/My library",
            (Choice::Import, Field::Source) => "~/Documents/Obsidian Vault",
            _ => "",
        };
        quads.extend(self.text_input_quads(gpu, &input, &hit, placeholder, style));
        if keys {
            welcome.hits.input = Some(hit);
        } else {
            welcome.hits.other = Some(hit);
        }
        if !choose {
            return input_h;
        }
        let (bx, by) = if beside { (r.right() + gap, at.y + ((input_h - probe.h) / 2.0).round()) } else { (at.x, r.bottom() + gap) };
        let kind = if welcome.no_dialog || welcome.importing.is_some() { Btn::Off } else { Btn::Plain };
        let button = self.wel_button(gpu, quads, words, cap, bx, by, lay, kind);
        welcome.hits.choose = Some(button);
        if beside { input_h } else { input_h + gap + probe.h }
    }

    /// The message line: a bar at its left (the alarm's for a refusal, the
    /// done lamp's for an import made), its bold lead, then the rest,
    /// wrapped. The height.
    pub(super) fn wel_message(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, msg: &Msg, lay: Lay, at: Rect) -> f32 {
        let t = self.theme.clone();
        let look = Look::read(0.92 * lay.rem);
        let lh = self.wel_lh(look);
        let (bar, lead_ink) = match msg.tone {
            Tone::Refused => (t.alarm, t.alarm),
            Tone::Info => (t.cell_edge, t.ink),
            Tone::Done => (t.lamp_done, t.lamp_done),
        };
        let x = at.x + 3.0 + lay.r(0.6);
        let inner = at.w - 3.0 - lay.r(0.6);
        let lead_w = self.wel_width(&msg.lead, look.bold()) + self.wel_width(" ", look);
        let lines = self.wel_wrap(&msg.rest, look, inner - lead_w, inner);
        let h = (lines.len().max(1) as f32 * lh + lay.r(0.3)).round();
        quads.push(self.wel_fill(Rect::new(at.x, at.y, 3.0, h), 0.0, bar, 1.0));
        let mut y = at.y + lay.r(0.15);
        self.wel_line(gpu, quads, &msg.lead, look.bold(), x, y, lead_ink);
        for (i, line) in lines.iter().enumerate() {
            let lx = if i == 0 { x + lead_w } else { x };
            y += self.wel_line(gpu, quads, line, look, lx, y, t.ink);
        }
        h
    }

    /// The key line: only the keys that act right now, wrapped as words.
    /// Its height.
    fn wel_keys(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, welcome: &Welcome, lay: Lay, at: Rect) -> f32 {
        let t = self.theme.clone();
        let look = Look::read(0.9 * lay.rem);
        let back = (vec![("Esc", false)], "back to the choices".to_string());
        let items: Vec<(Vec<Cap>, String)> = match welcome.box_open() {
            None => {
                if let Some(hub::HubFocus::Library(idx)) = welcome.current_hub_focus() {
                    let entry = welcome.hub_entries().get(idx);
                    let exists = entry.is_some_and(|e| e.exists);
                    let is_active = entry.is_some_and(|e| welcome.is_active_entry(e));
                    let mut items = vec![(vec![("↑", false), ("↓", false)], "choose".into())];
                    if exists {
                        if is_active {
                            items.push((vec![("Enter", false)], "return to map".into()));
                        } else {
                            items.push((vec![("Enter", false)], "switch".into()));
                            items.push((vec![("Shift+Enter", false)], "new window".into()));
                        }
                    }
                    items.push((vec![("1–4", false)], "start/add".into()));
                    items.push((vec![("Esc", false)], "back to map".into()));
                    items
                } else {
                    let mut items = vec![(vec![("↑", false), ("↓", false)], "or 1–4 choose".into()), (vec![("Enter", false)], "open its box".into())];
                    if welcome.can_return() {
                        items.push((vec![("Esc", false)], "back to map".into()));
                    }
                    items
                }
            }
            // Keys wait for a running import.
            Some(_) if welcome.importing.is_some() => Vec::new(),
            Some(_) if welcome.report.is_some() => vec![(vec![("Enter", false)], "open it".into()), back],
            Some(Choice::Sample) => {
                let mut items = vec![
                    (vec![("←", false), ("→", false)], "choose sample".into()),
                    (vec![("Enter", false)], "open".into()),
                ];
                if welcome.can_return() {
                    items.push((vec![("Shift+Enter", false)], "new window".into()));
                }
                items.push(back);
                items
            }
            Some(choice) => {
                let mut items = vec![(vec![("Tab", false)], "complete a folder".to_string())];
                if choice == Choice::Import {
                    items.push((vec![("↑", false), ("↓", false)], "field".into()));
                }
                if !welcome.no_dialog {
                    items.push((vec![("Ctrl+O", true)], if choice == Choice::Import { "choose notes folder" } else { "choose folder" }.into()));
                }
                let enter = match (choice, welcome.field) {
                    (Choice::Create, _) => "create",
                    (Choice::Import, Field::Source) => "next field, then import",
                    (Choice::Import, Field::Dest) => "import",
                    _ => "open",
                };
                items.push((vec![("Enter", false)], enter.into()));
                items.push(back);
                items
            }
        };
        let lh = self.wel_lh(look) + 4.0;
        let (mut x, mut y) = (at.x, at.y);
        for (caps, words) in items {
            let caps_w: f32 = caps.iter().map(|c| self.wel_cap_width(c.0, lay) + 2.0).sum();
            let w = caps_w + lay.r(0.3) + self.wel_width(&words, look);
            if x > at.x && x + w > at.right() {
                x = at.x;
                y += lh + lay.r(0.35);
            }
            for cap in caps {
                x += self.wel_cap(gpu, quads, cap, x, y, lh, lay, true) + 2.0;
            }
            x += lay.r(0.3);
            self.wel_line(gpu, quads, &words, look, x, y + 2.0, t.dim);
            x += self.wel_width(&words, look) + lay.r(1.0);
        }
        y + lh - at.y
    }
}

/// A button's kind: the box's main act, a plain one, one that can't act.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Btn {
    Primary,
    Plain,
    Off,
}
