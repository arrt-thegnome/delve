//! The PDF reading cover (`V`, step 10.2d-1): swaps the map for the PDF
//! reading desk with 1-page / 2-page spread (`2`), reusing `Scene::pdf_pane`
//! (worker, page cache, chars, marks, select, goto, zoom, scroll, place)
//! while keeping Delve's existing right side panel (work page notes,
//! Properties and What's running).

use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::bar::{BarGroup, Btn, Item, Job};
use super::cover::{Cover, TopWords};
use super::panel::ScreenLine;
use super::pdf_pane::{self, Pane};
use super::side_pane::PanePress;
use super::*;

mod rail;
mod rail_draw;

#[cfg(test)]
pub(crate) use rail_draw::contrasts as rail_contrasts;

/// Minimum logical desk width (`pdf_desk_rect().w`) for a 2-page spread.
pub(super) const SPREAD_MIN: f32 = 1200.0;
/// Gap between left and right pages in 2-page spread (logical px).
pub(super) const SPREAD_GAP: f32 = 20.0;
/// Maximum fit width per page in 1-page cover mode (logical px).
pub(super) const SINGLE_MAX_W: f32 = 860.0;
/// Maximum fit width per page in 2-page spread mode (logical px).
pub(super) const SPREAD_MAX_W: f32 = 860.0;

/// Why `V` refuses on a page with no PDF.
const NO_PDF: &str = "No PDF on this page";
/// Why `2` refuses when the reading desk is too narrow.
const WIDEN: &str = "Widen the window for a 2-page spread";

/// Active tab in the `Cover::Pdf` collapsible left rail (10.2d-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RailTab {
    #[default]
    Outline,
    Pages,
}

/// Cover-specific state for `Cover::Pdf` (the open PDF stays in `Scene::pdf_pane`).
#[derive(Debug, Clone, Default)]
pub struct View {
    /// User's explicit 2-page spread toggle via `2`. None defaults ON when
    /// desk width >= `SPREAD_MIN`.
    pub spread_user: Option<bool>,
    /// User's explicit left-rail toggle via `O`. None defaults OPEN when
    /// `layout.die.w >= RAIL_MIN`.
    pub rail_user: Option<bool>,
    /// Active left-rail tab (`Outline` or `Pages`).
    pub rail_tab: RailTab,
    /// Vertical scroll offset (logical px) inside the left rail body.
    pub rail_scroll: f32,
    /// Clickable rects and scroll bounds from the last drawn frame.
    rail_hits: rail::RailHits,
}

impl Scene {
    /// Where the PDF reading cover draws: the map's place, from under the
    /// top bar to the bottom bar (or the narrow board when there is no side
    /// panel).
    pub(in crate::scene) fn pdf_cover_rect(&self) -> Rect {
        let y = self.layout.top.bottom();
        let floor = if self.layout.side.is_some() { self.layout.panel.y } else { self.layout.board.y.min(self.layout.panel.y) };
        Rect::new(self.layout.die.x, y, self.layout.die.w, (floor - y).max(0.0))
    }

    /// Sets `Cover::Pdf` active (called from `pdf_opened` when `V` opened a
    /// new PDF on the worker), unless another cover opened while loading.
    pub(in crate::scene) fn set_pdf_cover(&mut self) {
        if !self.cover_open() {
            self.cover = Some(Cover::Pdf(self.new_pdf_cover_view()));
        }
    }

    /// True when `(x, y)` (logical) lies inside the live right side panel
    /// beside `Cover::Pdf` (excluding What's running, which has `cover_board_click`).
    pub(in crate::scene) fn pdf_cover_in_side(&self, x: f32, y: f32) -> bool {
        !self.layout.pane_out && self.layout.side.is_some_and(|s| s.contains(x, y)) && !self.pdf_cover_board_click(x, y)
    }

    /// Whether the reading desk (excluding the left rail when open) is wide
    /// enough for a 2-page spread.
    fn pdf_spread_fits(&self) -> bool {
        self.pdf_desk_rect().w >= SPREAD_MIN
    }

    /// True when `Cover::Pdf` is open AND 2-page spread is active.
    pub fn pdf_spread_active(&self) -> bool {
        self.pdf_cover_view().is_some_and(|v| self.pdf_spread_fits() && v.spread_user.unwrap_or(true))
    }

    /// Why `V` cannot open on the current page: None when a PDF is already
    /// open or the centred page has a `.pdf` `file:` line.
    pub fn pdf_cover_refusal(&self) -> Option<&'static str> {
        if self.cover_has_pdf() || self.side_pane_is_open(SidePane::Pdf) || self.centred_pdf_file().is_some() {
            None
        } else {
            Some(NO_PDF)
        }
    }

    /// The centred page's `.pdf` `file:` name, if any.
    fn centred_pdf_file(&self) -> Option<String> {
        let file = self.graph.get(&self.focus).map(|t| t.file.trim())?;
        (!file.is_empty() && pdf_pane::is_pdf(file)).then(|| file.to_string())
    }

    /// `V` (map or side pane) or closing `Cover::Pdf` (`V`, `Esc`, `Backspace`).
    pub fn toggle_pdf_cover(&mut self, _now: Instant) {
        if self.pdf_cover_view().is_some() {
            let name = self.pdf_pane_ref().map(|p| p.file_name().to_string());
            self.take_pdf_cover();
            self.pdf_gives_way();
            if let Some(problem) = self.pdf_places_problem() {
                self.say(problem, true);
            } else if let Some(name) = name {
                self.say(format!("Closed PDF desk on {name}"), false);
            }
            return;
        }
        // Already open in the side pane: promote immediately without restarting the worker.
        if self.side_pane_is_open(SidePane::Pdf) {
            self.pdf_pane.openings += 1;
            self.cover = Some(Cover::Pdf(self.new_pdf_cover_view()));
            self.ripples.clear();
            self.relayout();
            self.pdf_fit_width();
            return;
        }
        let Some(name) = self.centred_pdf_file() else {
            self.say(NO_PDF.into(), true);
            return;
        };
        self.open_pdf(&name);
        if let Some(pane) = self.pdf_pane_mut() {
            pane.open_cover = true;
        }
    }

    /// `2`: toggle 2-page spread vs 1-page view, keeping the top page.
    pub(in crate::scene) fn pdf_cover_toggle_spread(&mut self) {
        if !self.pdf_spread_fits() {
            self.say(WIDEN.into(), false);
            return;
        }
        let next = !self.pdf_spread_active();
        if let Some(view) = self.pdf_cover_view_mut() {
            view.spread_user = Some(next);
        }
        self.pdf_fit_width();
        self.say(if next { "2-page spread" } else { "1-page view" }.into(), false);
    }

    /// `cover_reload`: keep cover open if the PDF file still exists (reloading
    /// highlights), else close cover and reader saying why.
    pub(in crate::scene) fn pdf_cover_reload(&mut self) {
        let Some(name) = self.pdf_pane_ref().map(|p| p.file_name().to_string()) else {
            self.take_pdf_cover();
            return;
        };
        let path = delve::files::files_dir(&self.dir).join(&name);
        if !path.is_file() {
            self.take_pdf_cover();
            self.pdf_gives_way();
            self.say(format!("{name} is gone: back to the map"), true);
            return;
        }
        self.pdf_reload();
    }

    /// `cover_relayout`: re-fit scroll and spread layout on window resize.
    pub(in crate::scene) fn pdf_cover_relayout(&mut self) {
        self.pdf_fit_width();
    }

    /// `cover_key`: keys while `Cover::Pdf` is open.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::scene) fn pdf_cover_key(&mut self, key: &Key, text: Option<&str>, ctrl: bool, shift: bool, alt: bool, now: Instant, paste: &dyn Fn() -> Option<String>) {
        if ctrl && !shift && !alt && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("f")) {
            self.pdf_find_open();
            return;
        }
        if self.pdf_box_key(&PanePress { key, text, ctrl, shift, alt, now, paste, add: |_, _| {} }).is_some() {
            return;
        }
        match key {
            Key::Character(c) if ctrl && !shift && !alt && c.eq_ignore_ascii_case("c") => {
                let _ = self.copy_text_selection();
                return;
            }
            Key::Character(c) if ctrl && !shift && !alt && c.eq_ignore_ascii_case("z") => return self.undo(),
            _ if ctrl || alt => return,
            _ => {}
        }
        self.pdf_fit_width();
        match key {
            Key::Named(NamedKey::Escape) if self.pdf_escape_inner() || self.clear_text_selection() => return,
            Key::Named(NamedKey::Escape) | Key::Named(NamedKey::Backspace) => return self.toggle_pdf_cover(now),
            Key::Character(c) if c.eq_ignore_ascii_case("v") => {
                // (Closed by V, a held V would open it again.)
                self.pdf_pane.openings += 1;
                return self.toggle_pdf_cover(now);
            }
            Key::Character(c) if c.as_str() == "2" => return self.pdf_cover_toggle_spread(),
            Key::Character(c) if c.eq_ignore_ascii_case("o") => return self.pdf_rail_toggle(),
            Key::Named(NamedKey::Tab) if self.pdf_rail_open() => return self.pdf_rail_switch_tab(),
            _ => {}
        }
        let Some((tops, view_h)) = self.pdf_geometry() else { return };
        self.pdf_nav_key(key, shift, &tops, view_h);
    }

    /// `cover_wheel` / `cover_scroll`: wheel over the left rail scrolls the
    /// rail independently; otherwise scrolls the PDF column (Shift+wheel across
    /// when zoom > 100%).
    pub(in crate::scene) fn pdf_cover_wheel(&mut self, pos: Option<(f32, f32)>, lines: f32, shift: bool) {
        if let Some((x, y)) = pos {
            if self.pdf_rail_rect().is_some_and(|r| r.contains(x, y)) {
                self.pdf_rail_wheel(lines);
                return;
            }
        }
        if shift && self.pdf_pane_ref().is_some_and(|p| p.zoom_pct() > 100) {
            self.pdf_across_by(lines * pdf_pane::LINE);
        } else {
            self.pdf_scroll(lines * pdf_pane::LINE);
        }
    }

    /// `cover_click`: rail tabs, outline/thumbnail clicks; nothing under the
    /// cover is clicked (desk text selection uses `text_mouse_down` / `_drag` / `_up`).
    pub(in crate::scene) fn pdf_cover_click(&mut self, x: f32, y: f32, _now: Instant) {
        self.pdf_rail_click(x, y);
    }

    /// `cover_board_click`: What's running beside the cover stays live.
    pub(in crate::scene) fn pdf_cover_board_click(&self, x: f32, y: f32) -> bool {
        self.pdf_cover_view().is_some() && self.layout.board.contains(x, y) && !self.pdf_cover_rect().contains(x, y)
    }

    /// A What's running button pressed beside the cover.
    pub(in crate::scene) fn pdf_cover_press(&mut self, button: Button, now: Instant) {
        if !matches!(button, Button::BoardFold | Button::Close(_) | Button::Keep(_) | Button::PutBack(_)) {
            self.toggle_pdf_cover(now);
        }
        self.press(button, now);
    }

    /// `cover_pointing`: over the live right side panel return `None` so
    /// normal side-panel hover works; over the desk return `Some(false)` (caps
    /// and live board buttons keep the pointer hand in `cover_pointing`).
    pub(in crate::scene) fn pdf_cover_pointing(&self, x: f32, y: f32) -> Option<bool> {
        if self.pdf_cover_in_side(x, y) {
            return None;
        }
        if self.pdf_rail_pointing(x, y) {
            return Some(true);
        }
        self.pdf_cover_view().map(|_| false)
    }

    /// `cover_hints`: GO TO while `G`'s box is open so typing never presses
    /// bar caps; otherwise PDF DESK.
    pub(in crate::scene) fn pdf_cover_hints(&self) -> (&'static str, String) {
        if let Some(hints) = self.pdf_box_hints() {
            return hints;
        }
        ("PDF DESK", "V map · 2 spread · O rail · [ ] page · G go to · Ctrl+F find · - = zoom · H highlight · Esc back".into())
    }

    /// `cover_mode_groups`: VIEW (`V` map, `2` 1-page / 2-page, `O` rail) and PDF
    /// (`[ ]` page, `G` go to, `- =` zoom, `H` highlight, `Esc` back).
    pub(in crate::scene) fn pdf_cover_mode_groups(&self) -> Vec<BarGroup> {
        if self.pdf_wants_ime() {
            return Vec::new();
        }
        let wide = self.pdf_spread_fits();
        let spread = self.pdf_spread_active();
        let rail_fits = self.pdf_rail_fits();
        let rail_open = self.pdf_rail_open();
        let view = BarGroup::new(
            Job::View,
            "VIEW",
            vec![
                Btn::new("V", "map"),
                Btn::new("2", if spread { "1-page" } else { "2-page" }).why(!wide, WIDEN),
                Btn::new("O", if rail_open { "hide rail" } else { "rail" }).why(!rail_fits, rail::WIDEN_RAIL),
            ],
        );
        let cap = |keys: &[&str], word: &str| {
            Item::Btn(Btn { keys: keys.iter().map(|k| k.to_string()).collect(), word: word.into(), room: None, dim: false, why: None, action: None })
        };
        let pdf = BarGroup {
            job: Job::Mode,
            tag: "PDF".into(),
            items: vec![
                cap(&["[", "]"], "page"),
                cap(&["G"], "go to"),
                cap(&["-", "="], "zoom"),
                cap(&["H"], "highlight"),
                cap(&["Esc"], "back"),
            ],
        };
        vec![view, pdf]
    }

    /// `cover_top_words`: PDF DESK, title, page/zoom place, and 2-PAGE / 1-PAGE.
    pub(in crate::scene) fn pdf_cover_top_words(&self) -> Option<TopWords> {
        let pane = self.pdf_pane_ref()?;
        let spread = self.pdf_spread_active();
        let place = if let Some((tops, _)) = self.pdf_geometry() {
            let top = pane.top_page(&tops);
            format!("{}{}", pane.place_words_spread(top, spread), pane.missing_words_spread(top, spread))
        } else {
            String::new()
        };
        let mode = if spread { "2-PAGE" } else { "1-PAGE" }.into();
        Some(TopWords::Pdf { title: pane.title().to_string(), place, mode })
    }

    /// `cover_screen_lines`: what Just changed says while `Cover::Pdf` is open.
    pub(in crate::scene) fn pdf_cover_screen_lines(&mut self, width: f32, lines: usize) -> Option<Vec<ScreenLine>> {
        let pane = self.pdf_pane_ref()?;
        let t = self.theme.clone();
        let spread = self.pdf_spread_active();
        let title = pane.title().to_string();
        let place = self.pdf_geometry().map(|(tops, _)| pane.place_words_spread(pane.top_page(&tops), spread)).unwrap_or_default();
        let mode = if spread { "2-page spread" } else { "1-page view" };
        let summary = if place.is_empty() { format!("{mode} · V: the map") } else { format!("{place} · {mode} · V: the map") };
        let counts = [format!("PDF desk: {title}"), summary];
        let look = self.px(super::panel::LOOK_SCREEN);
        let s = self.scale;
        let lines = lines.max(1);
        let mut out: Vec<ScreenLine> = match &self.said {
            Some(said) => {
                let colour = if said.error { t.alarm } else { t.new_ink };
                self.text.wrap(&said.text, look, width * s, lines.saturating_sub(1).max(1)).into_iter().map(|text| ScreenLine { text, colour }).collect()
            }
            None => Vec::new(),
        };
        for line in counts {
            let room = lines.saturating_sub(out.len());
            if room == 0 {
                break;
            }
            out.extend(self.text.wrap(&line, look, width * s, room).into_iter().map(|text| ScreenLine { text, colour: t.notes }));
        }
        out.truncate(lines);
        Some(out)
    }

    /// `cover_quads`: the PDF reading desk in `pdf_cover_rect()`, with a 2 px
    /// read-progress bar along the top, the scrolling 1-page or 2-page spread
    /// column, and `G`'s box when open.
    pub(in crate::scene) fn pdf_cover_quads(&mut self, gpu: &Gpu, _now: Instant) -> Vec<Quad> {
        let r = self.pdf_cover_rect();
        let mut quads = Vec::new();
        let t = self.theme.clone();
        let s = self.scale;
        // Desk ground: same die ground as Sides/Timeline, clean without map grid.
        self.solid(&mut quads, r, t.die, 1.0);
        self.pdf_fit_width();
        let (Some(col), Some((tops, view_h))) = (self.pdf_column(), self.pdf_geometry()) else {
            return quads;
        };
        let (read, top, going) = match self.pdf_pane_ref() {
            Some(pane) => {
                let read = match Pane::scroll_max(&tops) {
                    most if most > 0.5 => (pane.scroll_pos() / most).clamp(0.0, 1.0),
                    _ => 1.0,
                };
                (read, pane.top_page(&tops), self.pdf_going_to())
            }
            None => return quads,
        };
        // 2 px read progress bar along the top of the reading desk.
        let (fill, rest) = pdf_pane::progress_colours(&t);
        self.solid(&mut quads, Rect::new(r.x, r.y, r.w, 2.0), rest, 1.0);
        if read * r.w * s >= 0.5 {
            self.solid(&mut quads, Rect::new(r.x, r.y, r.w * read, 2.0), fill, 1.0);
        }
        // Collapsible left rail (Outline + Pages thumbnails) when open.
        if let Some(rail) = self.pdf_rail_rect() {
            let spread = self.pdf_spread_active();
            quads.extend(self.pdf_rail_quads(gpu, rail, top, spread));
        } else {
            self.pdf_clear_thumb_asks();
        }
        // Docked in-PDF find bar across the reading desk (to the right of the left rail).
        if let Some(bar) = self.pdf_find_bar_rect() {
            quads.extend(self.pdf_find_bar_quads(gpu, bar));
        }
        // Pages, highlights, and selection clipped to `col`.
        quads.extend(self.pdf_column_quads(gpu, col, &tops, view_h));
        // Floating G box in top-right of the reading desk while open.
        if going {
            let bw = (col.w - 2.0 * pdf_pane::MARGIN).clamp(160.0, 320.0);
            let bx = col.right() - bw - pdf_pane::MARGIN;
            let by = col.y + 10.0;
            quads.extend(self.pdf_goto_quads(gpu, Rect::new(bx, by, bw, 32.0)));
        }
        quads
    }
}
