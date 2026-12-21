//! Quiet Home utility strip (step 10.8b-2): shown at the top of the notes glass
//! ONLY when focused on Home in plain Reading mode. Needs zero `Scene` fields:
//! pills are pushed as `Button::HomeUtil(HomeUtil)` and strip height is computed
//! deterministically from focus, state, and width.

use std::time::Instant;

use super::*;

const LOOK_KEY: Look = Look::data(12.0);

/// One pill in the quiet Home utility strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HomeUtil {
    EditNote,
    TruthRules,
    ResetHome,
    OpenFile,
}

impl HomeUtil {
    pub(super) fn label(self) -> &'static str {
        match self {
            HomeUtil::EditNote => "Edit note (^E)",
            HomeUtil::TruthRules => "Truth rules",
            HomeUtil::ResetHome => "Reset Home to top",
            HomeUtil::OpenFile => "Open file (^Alt+O)",
        }
    }
}

/// Finds a parentless non-list `Kind::Thought` to restore Home to when Home is
/// nested under a parent: prefers id `"home"`, else the first eligible id in
/// `graph.top_ids()`.
pub(super) fn reset_home_target(graph: &Graph) -> Option<String> {
    if let Some(t) = graph.get("home") {
        if t.kind == Kind::Thought && !t.list && !graph.is_home(&t.id) && graph.neighbours(&t.id).parents.is_empty() {
            return Some(t.id.clone());
        }
    }
    graph.top_ids().into_iter().find(|id| {
        graph
            .get(id)
            .is_some_and(|t| t.kind == Kind::Thought && !t.list && !graph.is_home(id))
    })
}

const PAD_X: f32 = 15.0;
const PAD_Y: f32 = 7.0;
const GAP: f32 = 6.0;

/// Places pills left-to-right wrapping onto new rows inside `avail_w` without
/// ever dropping a pill. Returns `(local (x, y) per pill, total strip height)`.
fn layout_pills(widths: &[f32], avail_w: f32, pill_h: f32) -> (Vec<(f32, f32)>, f32) {
    let mut pos = Vec::with_capacity(widths.len());
    let mut cx = 0.0f32;
    let mut cy = PAD_Y;
    for &pw in widths {
        if cx > 0.0 && cx + pw > avail_w + 0.5 {
            cx = 0.0;
            cy += pill_h + GAP;
        }
        pos.push((PAD_X + cx, cy));
        cx += pw + GAP;
    }
    let total_h = if widths.is_empty() { 0.0 } else { cy + pill_h + PAD_Y + 1.0 };
    (pos, total_h)
}

impl Scene {
    /// True when the quiet Home utility strip should draw at the top of the
    /// reading glass. Always false on non-Home pages.
    pub(super) fn home_strip_visible(&self) -> bool {
        self.graph.is_home(&self.focus)
            && self.pane_shows() == side_pane::PaneShows::Notes
            && !self.side_pane_is_open(SidePane::Player)
            && self.edit.is_none()
            && self.props.is_none()
            && !self.page_mode_on()
            && self.layout.notes.w > 0.0
            && self.layout.notes.h >= 84.0
    }

    /// Which pills appear on the strip for the currently focused Home page.
    pub(super) fn home_strip_pills(&self) -> Vec<HomeUtil> {
        let mut pills = Vec::with_capacity(4);
        if self.thought().kind == Kind::Thought {
            pills.push(HomeUtil::EditNote);
        }
        pills.push(HomeUtil::TruthRules);
        if !self.neighbours.parents.is_empty() && reset_home_target(&self.graph).is_some() {
            pills.push(HomeUtil::ResetHome);
        }
        pills.push(HomeUtil::OpenFile);
        pills
    }

    /// Measures and caches the exact logical height of the Home utility strip
    /// from `TextEngine::measure` so `home_strip_offset()` agrees with drawn
    /// pills even before the first `frame()`.
    pub(super) fn home_strip_measure(&mut self) {
        if !self.home_strip_visible() {
            self.note_links.home_strip_h = 0.0;
            return;
        }
        let glass = self.look().notes_glass(self.text_area());
        if glass.w <= 0.0 || glass.h <= 0.0 {
            self.note_links.home_strip_h = 0.0;
            return;
        }
        let avail_w = (glass.w - PAD_X * 2.0).max(60.0);
        let text_sz = self.logical_size(LOOK_KEY);
        let pill_h = (text_sz + 10.0).ceil().max(24.0);
        let widths: Vec<f32> = self
            .home_strip_pills()
            .into_iter()
            .map(|p| (self.measure_logical(p.label(), LOOK_KEY) + 16.0).min(avail_w))
            .collect();
        let (_, total_h) = layout_pills(&widths, avail_w, pill_h);
        self.note_links.home_strip_h = total_h.min(glass.h);
    }

    /// Logical height (px) reserved for the Home utility strip above the notes
    /// body and scrollbar (0 when hidden). Always matches the last measured /
    /// drawn pill layout.
    pub(super) fn home_strip_offset(&self) -> f32 {
        if !self.home_strip_visible() {
            return 0.0;
        }
        self.note_links.home_strip_h
    }

    /// Draws the quiet Home utility strip at the top of `glass`, updates the
    /// cached strip height from the exact drawn pill widths, and pushes its
    /// clickable `Button::HomeUtil` rects into `self.buttons`.
    pub(super) fn home_strip_quads(&mut self, gpu: &Gpu, glass: Rect) -> Vec<Quad> {
        if !self.home_strip_visible() || glass.w <= 0.0 || glass.h <= 0.0 {
            self.note_links.home_strip_h = 0.0;
            return Vec::new();
        }
        let avail_w = (glass.w - PAD_X * 2.0).max(60.0);
        let text_sz = self.logical_size(LOOK_KEY);
        let pill_h = (text_sz + 10.0).ceil().max(24.0);
        let pills = self.home_strip_pills();
        let mut measured = Vec::with_capacity(pills.len());
        let mut widths = Vec::with_capacity(pills.len());
        for pill in pills {
            let (shown, _) = self.fitted(gpu, pill.label(), LOOK_KEY, (avail_w - 16.0).max(32.0));
            let pw = (shown.w + 16.0).min(avail_w);
            widths.push(pw);
            measured.push((pill, shown, pw));
        }
        let (positions, total_h) = layout_pills(&widths, avail_w, pill_h);
        let strip_h = total_h.min(glass.h);
        self.note_links.home_strip_h = strip_h;

        let mut quads = Vec::new();
        let t = self.theme.clone();
        let s = self.scale;
        let round = |v: f32| (v * s).round();
        let rad = round(5.0);
        let one = round(1.0).max(1.0);

        let strip = Rect::new(glass.x, glass.y, glass.w, strip_h);
        self.solid(&mut quads, Rect::new(strip.x, strip.bottom() - 1.0, strip.w, 1.0), t.rule, 1.0);

        for ((pill, shown, pw), (lx, ly)) in measured.into_iter().zip(positions) {
            let r = Rect::new(strip.x + lx, strip.y + ly, pw, pill_h);
            let hovered = self.bar_hover == Some(Button::HomeUtil(pill));
            let edge = if hovered { t.focus } else { t.kbd_edge };
            let ink = if hovered { t.ink_bright } else { t.ink2 };
            quads.push(Quad::rounded(round(r.x), round(r.y), round(r.w), round(r.h), rad, t.kbd, 1.0));
            quads.push(Quad::outline(round(r.x), round(r.y), round(r.w), round(r.h), rad, one, 0.0, edge, 1.0));
            self.put(&mut quads, &shown, r.x + 8.0, r.y + (r.h - shown.h) * 0.5, ink, 1.0);
            self.buttons.push((r, Button::HomeUtil(pill)));
        }
        quads
    }

    /// Executes a click on a Home utility strip pill.
    pub(super) fn home_strip_press(&mut self, util: HomeUtil, now: Instant) {
        match util {
            HomeUtil::EditNote => self.start_edit(),
            HomeUtil::TruthRules => {
                self.open_rules();
            }
            HomeUtil::ResetHome => {
                if let Some(target) = reset_home_target(&self.graph) {
                    self.set_home(&target, now);
                } else {
                    self.say("No parentless top page to reset Home to".into(), false);
                }
            }
            HomeUtil::OpenFile => self.open_focused_file(),
        }
    }

    /// Queues the focused page's file on disk for the external editor.
    pub(super) fn open_focused_file(&mut self) {
        if let Some(path) = self.thought().path.clone() {
            self.note_links.open_file = Some(path);
            self.say(format!("Opened {} in your editor", self.thought().title), false);
        } else {
            self.say("This page has no file on disk".into(), false);
        }
    }
}
