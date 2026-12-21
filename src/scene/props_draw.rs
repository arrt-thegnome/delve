//! Compact inline Properties drawer renderer and small-window floating fallback
//! (`props.rs` sibling). Uses only `Theme` colour roles, keeps every label >= 12 px
//! at 100% scale, and strictly clips both quads and active hit rects to the
//! scrollable viewport.

use super::props::{PropsField, PropsHit, READ_HOWS};
use super::text_input::{InputHit, InputStyle};
use super::{side_pane, Scene, SidePane};
use crate::gpu::{Gpu, Quad};
use crate::graph::What;
use crate::plex::Rect;
use crate::text::Look;
use crate::theme::Rgb;

const LOOK_HEAD: Look = Look::data(12.5).bold();
const LOOK_LABEL: Look = Look::data(12.0);
const LOOK_CHIP: Look = Look::data(12.0);
const LOOK_INPUT: Look = Look::read(13.0);
const LOOK_HINT: Look = Look::data(12.0);

const HEADER_H: f32 = 24.0;
const FOOT_H: f32 = 20.0;
const CHIP_H: f32 = 20.0;
const CHIP_PAD: f32 = 12.0;
const CHIP_GAP: f32 = 4.0;
const INPUT_H: f32 = 24.0;
const ROW_GAP: f32 = 4.0;
const LABEL_W: f32 = 68.0;
const PAD_X: f32 = 10.0;
const PAD_V: f32 = 4.0;

fn clip_to(q: Quad, r: Rect, s: f32) -> Quad {
    let (x, y, right, bottom) = ((r.x * s).round(), (r.y * s).round(), (r.right() * s).round(), (r.bottom() * s).round());
    let [cx, cy, cw, ch] = q.clip.unwrap_or([x, y, right - x, bottom - y]);
    let (x, y, right, bottom) = (x.max(cx), y.max(cy), right.min(cx + cw), bottom.min(cy + ch));
    q.clipped(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
}

fn chip_rows_height(widths: &[f32], avail_w: f32) -> f32 {
    let (mut x, mut rows) = (0.0f32, 1usize);
    for &w in widths {
        if x > 0.0 && x + w > avail_w {
            rows += 1;
            x = w + CHIP_GAP;
        } else {
            x += w + CHIP_GAP;
        }
    }
    rows as f32 * CHIP_H + (rows.saturating_sub(1) as f32) * CHIP_GAP
}

fn inside_viewport(hr: Rect, list: Rect) -> bool { hr.y >= list.y && hr.bottom() <= list.bottom() && hr.x >= list.x && hr.right() <= list.right() }
fn kind_word(w: What) -> &'static str { if w == What::Thing { "thing" } else { w.word() } }

impl Scene {
    /// True when Properties draws as a floating modal over the map (`layout.notes.h < 140.0`),
    /// or over page mode's text where there's no side panel (polish 5e).
    pub(super) fn props_is_floating(&self) -> bool {
        self.props.is_some()
            && self.pane_shows() == side_pane::PaneShows::Notes
            && !self.side_pane_is_open(SidePane::Player)
            && if self.page_mode_on() { self.layout.side.is_none() } else { !self.layout.pane_out && self.layout.notes.h < 140.0 }
    }

    /// True when Properties draws docked at the top of the Reading Pane.
    pub(super) fn props_is_docked(&self) -> bool {
        self.props.is_some()
            && self.pane_shows() == side_pane::PaneShows::Notes
            && !self.side_pane_is_open(SidePane::Player)
            && (self.layout.pane_out || self.layout.notes.h >= 140.0)
            && !self.page_mode_on()
    }

    /// Page mode: Properties with the whole of the side panel's notes
    /// place `r`, scrolling as it does docked (`page_mode.rs`).
    pub(super) fn props_place_quads(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        if !self.props_in_page() {
            return Vec::new();
        }
        self.draw_props_inside(gpu, r, true)
    }

    /// True when floating Properties' dimmed scrim covers `(x, y)` in the main window.
    pub(in crate::scene) fn props_scrim_covers(&self, _x: f32, y: f32) -> bool {
        self.props_is_floating() && !self.drawing_page() && y < self.layout.panel.y
    }

    /// Logical-pixel vertical shift applied to `text_top()` and `scroll_notes` when docked.
    pub(super) fn props_offset(&self) -> f32 {
        if !self.props_is_docked() {
            return 0.0;
        }
        self.props.as_ref().map_or(0.0, |p| p.docked_offset)
    }

    /// Ensures the currently focused Properties field is visible inside the scroll viewport.
    pub(super) fn props_follow_focus(&mut self) {
        let Some(pane) = self.props.as_mut() else { return };
        if pane.scroll_max <= 0.0 {
            pane.scroll = 0.0;
            return;
        }
        let k = match pane.focused {
            PropsField::Kind | PropsField::When => 0.0,
            PropsField::Where => 0.30,
            PropsField::Subjects => 0.55,
            PropsField::Stops => 0.75,
            PropsField::Settles => 0.85,
            PropsField::Source | PropsField::ReadDepth | PropsField::AddSource => 1.0,
        };
        pane.scroll = (pane.scroll_max * k).clamp(0.0, pane.scroll_max);
    }

    fn props_box_rect(&self) -> Rect {
        let (sw, sh) = self.layout.size;
        let w = (sw - 16.0).min(680.0);
        let x = (sw - w) / 2.0;
        let y = self.layout.top.bottom() + 8.0;
        let floor = if self.layout.side.is_some() { self.layout.panel.y } else { self.layout.board.y.min(self.layout.panel.y) };
        Rect::new(x, y, w, (floor.min(sh) - y - 8.0).max(0.0))
    }

    /// Draws the floating Properties box over the map when `layout.notes.h < 140.0`.
    pub(super) fn props_box_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        if !self.props_is_floating() {
            return Vec::new();
        }
        let avail = self.props_box_rect();
        let inner_w = (avail.w - PAD_X * 2.0).max(80.0);
        let natural_h = HEADER_H + PAD_V * 2.0 + self.measure_props_content_h(gpu, inner_w);
        let r = Rect::new(avail.x, avail.y, avail.w, natural_h.min(avail.h));
        let veil = (self.size.0, (self.layout.panel.y * self.scale).round());
        let mut quads = self.look().modal(&self.ctx(), r, veil);
        quads.extend(self.draw_props_inside(gpu, r, false));
        quads
    }

    /// Draws the docked inline Properties drawer at the top of `glass` (`notes_glass`)
    /// and returns `(quads, vertical_offset)` for `notes_quads`.
    pub(super) fn props_docked_quads(&mut self, gpu: &Gpu, glass: Rect) -> (Vec<Quad>, f32) {
        if !self.props_is_docked() {
            if let Some(p) = self.props.as_mut() {
                p.docked_offset = 0.0;
            }
            return (Vec::new(), 0.0);
        }
        let (body_x, body_w) = self.body_column();
        let box_x = (body_x - 8.0).max(glass.x + 8.0);
        let box_w = (body_w + 16.0).min((glass.right() - 8.0 - box_x).max(80.0)).min((glass.w - 16.0).max(80.0));
        let inner_w = (box_w - PAD_X * 2.0).max(80.0);
        let natural_h = HEADER_H + PAD_V * 2.0 + self.measure_props_content_h(gpu, inner_w);
        let cap_h = (glass.h * 0.62).max(160.0).min((glass.h - 10.0).max(80.0));
        let r = Rect::new(box_x, glass.y + 6.0, box_w, natural_h.min(cap_h));
        let offset = (r.bottom() - glass.y) + 8.0;
        if let Some(p) = self.props.as_mut() {
            p.docked_offset = offset;
        }
        (self.draw_props_inside(gpu, r, true), offset)
    }

    fn measure_props_content_h(&mut self, gpu: &Gpu, inner_w: f32) -> f32 {
        let stacked = inner_w < 260.0;
        let field_w = if stacked { inner_w } else { (inner_w - LABEL_W - 6.0).max(100.0) };
        let kind_widths: Vec<f32> = What::ALL.iter().map(|w| self.text(gpu, kind_word(*w), LOOK_CHIP).w + CHIP_PAD).collect();
        let kind_h = chip_rows_height(&kind_widths, field_w) + if stacked { 18.0 } else { 0.0 };
        let row_h = if stacked { 18.0 + INPUT_H } else { INPUT_H };
        let mut depth_widths: Vec<f32> = READ_HOWS.iter().map(|h| self.text(gpu, h.word(), LOOK_CHIP).w + CHIP_PAD).collect();
        depth_widths.push(self.text(gpu, "+ Add", LOOK_CHIP).w + CHIP_PAD + 6.0);
        let depth_h = chip_rows_height(&depth_widths, field_w);
        // When, Where, Subjects, Stops, and Settles where it's drawn.
        let rows = if self.props_settles_on() { 5.0 } else { 4.0 };
        kind_h + ROW_GAP + rows * (row_h + ROW_GAP) + (row_h + 5.0) + depth_h + 6.0
    }

    fn draw_props_chip(&mut self, quads: &mut Vec<Quad>, gpu: &Gpu, r: Rect, label: &str, active: bool, focused: bool) {
        let (t, s, c) = (self.theme.clone(), self.scale, self.ctx());
        quads.extend(self.look().setting_chip(&c, r, active));
        if focused {
            let (qx, qy, qw, qh) = c.round(r);
            quads.push(Quad::outline(qx, qy, qw, qh, (4.0 * s).min(qh * 0.5), crate::silicon::px(1.5, s), 0.0, t.focus, 1.0));
        }
        let txt = self.text(gpu, label, LOOK_CHIP);
        let ink = if active { t.selected_ink } else { t.ink };
        self.put(quads, &txt, r.x + (r.w - txt.w) * 0.5, r.y + (r.h - txt.h) * 0.5, ink, 1.0);
    }

    fn draw_props_inside(&mut self, gpu: &Gpu, r: Rect, draw_frame: bool) -> Vec<Quad> {
        let (t, s, c) = (self.theme.clone(), self.scale, self.ctx());
        let mut quads = Vec::new();
        if draw_frame {
            let (rx, ry, rw, rh) = c.round(r);
            let rad = (6.0 * s).min(rh * 0.5);
            quads.push(Quad::rounded(rx, ry, rw, rh, rad, t.bench2, 1.0));
            quads.push(Quad::outline(rx, ry, rw, rh, rad, crate::silicon::px(1.0, s), 0.0, t.rule, 1.0));
        }

        let mut all_hits: Vec<(Rect, PropsHit)> = Vec::new();
        let mut input_hits: Vec<(PropsField, InputHit)> = Vec::new();

        // Header bar: title, key hint, and × close button.
        let head = self.text(gpu, "PROPERTIES", LOOK_HEAD);
        self.put(&mut quads, &head, r.x + PAD_X, r.y + (HEADER_H - head.h) * 0.5, t.ink_bright, 1.0);
        let close_r = Rect::new(r.right() - PAD_X - 24.0, r.y + (HEADER_H - 20.0) * 0.5, 24.0, 20.0);
        self.draw_props_pill(&mut quads, close_r, t.cell, t.rule);
        let x_txt = self.text(gpu, "×", LOOK_HEAD);
        self.put(&mut quads, &x_txt, close_r.x + (close_r.w - x_txt.w) * 0.5, close_r.y + (close_r.h - x_txt.h) * 0.5, t.ink, 1.0);
        all_hits.push((close_r, PropsHit::Close));

        let hint_room = (close_r.x - (r.x + PAD_X + head.w) - 14.0).max(0.0);
        if hint_room >= 64.0 {
            // (In page mode Ctrl+I and Esc give the keys back to the list.)
            let esc = if self.props_in_page() { "Esc to the list" } else { "Esc closes" };
            let hint_str = self.actions.key_for("core.toggle_properties").map_or_else(|| format!("{esc} · Enter saves"), |k| format!("{k} / {esc} · Enter saves"));
            let (hint, _) = self.fitted(gpu, &hint_str, LOOK_HINT, hint_room);
            self.put(&mut quads, &hint, close_r.x - 8.0 - hint.w, r.y + (HEADER_H - hint.h) * 0.5, t.dim, 1.0);
        }
        self.solid(&mut quads, Rect::new(r.x + 1.0, r.y + HEADER_H, (r.w - 2.0).max(0.0), 1.0), t.rule, 1.0);

        let inner_x = r.x + PAD_X;
        let inner_w = (r.w - PAD_X * 2.0).max(80.0);
        let content_h = self.measure_props_content_h(gpu, inner_w);
        let full_list_h = (r.bottom() - (r.y + HEADER_H + 1.0) - PAD_V).max(20.0);
        let needs_scroll = content_h > full_list_h + 0.5;
        let list = Rect::new(r.x + 2.0, r.y + HEADER_H + 1.0, (r.w - 4.0).max(40.0), (full_list_h - if needs_scroll { FOOT_H } else { 0.0 }).max(20.0));
        let scroll_max = (content_h - list.h).max(0.0);
        let (focused, kind_cursor, read_how, scroll) = {
            let Some(pane) = self.props.as_mut() else { return quads };
            pane.scroll_max = scroll_max;
            pane.scroll = pane.scroll.clamp(0.0, scroll_max);
            (pane.focused, pane.kind_cursor, pane.read_how, pane.scroll)
        };
        let active_what = self.thought().what;
        let stacked = inner_w < 260.0;
        let field_x = if stacked { inner_x } else { inner_x + LABEL_W + 6.0 };
        let field_w = if stacked { inner_w } else { (inner_w - LABEL_W - 6.0).max(100.0) };

        let mut body_quads: Vec<Quad> = Vec::new();
        let mut y = list.y + PAD_V - scroll;

        // Row 1: Kind chips.
        let kind_lbl = self.text(gpu, "Kind", LOOK_LABEL);
        let kind_lit = focused == PropsField::Kind;
        self.put(&mut body_quads, &kind_lbl, inner_x, if stacked { y } else { y + (CHIP_H - kind_lbl.h) * 0.5 }, if kind_lit { t.ink_bright } else { t.ink2 }, 1.0);
        let (mut cx, mut cy) = (field_x, if stacked { y + 18.0 } else { y });
        for (idx, what) in What::ALL.iter().enumerate() {
            let word = kind_word(*what);
            let cw = self.text(gpu, word, LOOK_CHIP).w + CHIP_PAD;
            if cx > field_x && cx + cw > field_x + field_w {
                cx = field_x;
                cy += CHIP_H + CHIP_GAP;
            }
            let cr = Rect::new(cx, cy, cw, CHIP_H);
            self.draw_props_chip(&mut body_quads, gpu, cr, word, *what == active_what, kind_lit && idx == kind_cursor);
            if inside_viewport(cr, list) {
                all_hits.push((cr, PropsHit::Kind(*what)));
            }
            cx += cw + CHIP_GAP;
        }
        y = cy + CHIP_H + ROW_GAP;

        // Rows 2..5: When, Where, Subjects, Stops; then Settles on a hunch,
        // a crux or a page that has one (step 7.7a).
        let settles = (PropsField::Settles, "Settles", "what would settle it: a named source");
        let rows = [
            (PropsField::When, "When", "e.g. 1946 or c. 350 BC"),
            (PropsField::Where, "Where", "e.g. New York"),
            (PropsField::Subjects, "Subjects", "e.g. history, science"),
            (PropsField::Stops, "Stops", "why this root line stops"),
        ];
        let settles_on = self.props_settles_on();
        for (field, label, placeholder) in rows.into_iter().chain(settles_on.then_some(settles)) {
            y = self.draw_props_input_row(&mut body_quads, &mut all_hits, &mut input_hits, gpu, list, (inner_x, field_x, field_w, y, stacked), (field, label, placeholder, focused == field)) + ROW_GAP;
        }

        // Row 6: + Add source input + Read depth chips + `+ Add` button.
        y = self.draw_props_input_row(&mut body_quads, &mut all_hits, &mut input_hits, gpu, list, (inner_x, field_x, field_w, y, stacked), (PropsField::Source, "Source", "Author, Title (Year), p. …", focused == PropsField::Source)) + 5.0;

        let (mut rx, mut ry) = (field_x, y);
        for how in READ_HOWS {
            let cw = self.text(gpu, how.word(), LOOK_CHIP).w + CHIP_PAD;
            if rx > field_x && rx + cw > field_x + field_w {
                rx = field_x;
                ry += CHIP_H + CHIP_GAP;
            }
            let cr = Rect::new(rx, ry, cw, CHIP_H);
            self.draw_props_chip(&mut body_quads, gpu, cr, how.word(), how == read_how, focused == PropsField::ReadDepth && how == read_how);
            if inside_viewport(cr, list) {
                all_hits.push((cr, PropsHit::ReadDepth(how)));
            }
            rx += cw + CHIP_GAP;
        }
        let add_w = self.text(gpu, "+ Add", LOOK_CHIP).w + CHIP_PAD + 6.0;
        if rx > field_x && rx + add_w > field_x + field_w {
            rx = field_x;
            ry += CHIP_H + CHIP_GAP;
        }
        let add_r = Rect::new((field_x + field_w - add_w).max(rx), ry, add_w, CHIP_H);
        self.draw_props_chip(&mut body_quads, gpu, add_r, "+ Add", true, focused == PropsField::AddSource);
        if inside_viewport(add_r, list) {
            all_hits.push((add_r, PropsHit::AddSource));
        }

        quads.extend(body_quads.into_iter().map(|q| clip_to(q, list, s)));

        if needs_scroll {
            let (msg, col) = if scroll < scroll_max - 0.5 { ("MORE BELOW · WHEEL", t.ink2) } else { ("MORE ABOVE · WHEEL", t.dim) };
            let (foot, _) = self.fitted(gpu, msg, LOOK_HINT, inner_w);
            self.put(&mut quads, &foot, inner_x, list.bottom() + 2.0 + (FOOT_H - foot.h) * 0.5, col, 1.0);
        }

        if let Some(pane) = self.props.as_mut() {
            pane.rect = Some(r);
            pane.content_rect = Some(list);
            pane.hits = all_hits;
            pane.input_hits = input_hits;
        }
        quads.into_iter().map(|q| clip_to(q, r, s)).collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_props_input_row(
        &mut self,
        quads: &mut Vec<Quad>,
        all_hits: &mut Vec<(Rect, PropsHit)>,
        input_hits: &mut Vec<(PropsField, InputHit)>,
        gpu: &Gpu,
        list: Rect,
        geom_args: (f32, f32, f32, f32, bool),
        info: (PropsField, &str, &str, bool),
    ) -> f32 {
        let (inner_x, field_x, field_w, y, stacked) = geom_args;
        let (field, label, placeholder, is_focused) = info;
        let (t, s, look, c) = (self.theme.clone(), self.scale, self.look(), self.ctx());

        let lbl = self.text(gpu, label, LOOK_LABEL);
        self.put(quads, &lbl, inner_x, if stacked { y } else { y + (INPUT_H - lbl.h) * 0.5 }, if is_focused { t.ink_bright } else { t.ink2 }, 1.0);
        let ir = Rect::new(field_x, if stacked { y + 18.0 } else { y }, field_w, INPUT_H);
        quads.extend(look.input(&c, ir));
        if is_focused {
            let (qx, qy, qw, qh) = c.round(ir);
            quads.push(Quad::outline(qx, qy, qw, qh, (4.0 * s).min(qh * 0.5), crate::silicon::px(1.5, s), 0.0, t.focus, 1.0));
        }

        let text_x = ir.x + 8.0;
        let avail_w = (ir.w - 16.0).max(20.0);
        let hit = InputHit { rect: ir, clip: Rect::new(text_x, ir.y + 2.0, avail_w, (ir.h - 4.0).max(4.0)), text_x, avail_w, look: LOOK_INPUT };
        let phys = self.px(LOOK_INPUT);
        let snapshot = self.props.as_mut().and_then(|p| {
            let inp = p.input_mut(field)?;
            inp.sync_scroll(&mut self.text, phys, s, avail_w);
            Some(inp.clone())
        });
        if let Some(inp) = snapshot {
            let style = InputStyle {
                look: LOOK_INPUT,
                text_color: t.ink_bright,
                placeholder_color: t.dim,
                selection_color: t.text_selected,
                caret_color: t.focus,
                caret_top: ir.y + 5.0,
                caret_h: (ir.h - 10.0).max(8.0),
                text_y: None,
                placeholder_gap: 6.0,
                show_caret: is_focused,
            };
            quads.extend(self.text_input_quads(gpu, &inp, &hit, placeholder, style));
        }
        if inside_viewport(ir, list) {
            all_hits.push((ir, PropsHit::Input(field)));
            input_hits.push((field, hit));
        }
        ir.bottom()
    }

    fn draw_props_pill(&self, quads: &mut Vec<Quad>, r: Rect, fill: Rgb, edge: Rgb) {
        let (rx, ry, rw, rh) = self.ctx().round(r);
        let rad = (4.0 * self.scale).min(rh * 0.5);
        quads.push(Quad::rounded(rx, ry, rw, rh, rad, fill, 1.0));
        quads.push(Quad::outline(rx, ry, rw, rh, rad, crate::silicon::px(1.0, self.scale), 0.0, edge, 1.0));
    }

    /// `delve shot --props open|end|source|long`: opens Properties in memory without writing to disk.
    #[cfg(feature = "shot-harness")]
    pub fn shot_props(&mut self, state: &str) -> Result<(), String> {
        if !self.open_properties() {
            return Err(format!("--props {state}: cannot open Properties on \"{}\"", self.thought().title));
        }
        let settles_on = self.props_settles_on();
        let Some(pane) = self.props.as_mut() else {
            return Err("--props: failed to initialize Properties".into());
        };
        match state {
            "open" => {}
            "end" => {
                pane.focused = PropsField::AddSource;
                pane.scroll = f32::MAX;
            }
            "source" => {
                pane.focused = PropsField::Source;
                pane.source.set_text("Bernays, Propaganda (1928), p. 9");
                pane.read_how = delve::reads::How::Full;
                pane.scroll = f32::MAX;
            }
            "long" => {
                let long_val = "A very long metadata string designed specifically to stress horizontal clipping and viewport bounds across narrow and 560x480 windows without ever overlapping adjacent panes or bars.";
                pane.where_place.set_text(long_val);
                pane.stops.set_text(long_val);
                pane.source.set_text(long_val);
                // Settles only where it's drawn: elsewhere the shot stays as it was.
                if settles_on {
                    pane.settles.set_text(format!("{long_val} {long_val}").chars().take(200).collect::<String>());
                }
                pane.focused = PropsField::Where;
            }
            other => return Err(format!("--props takes open, end, source, or long, not '{other}'")),
        }
        Ok(())
    }
}
