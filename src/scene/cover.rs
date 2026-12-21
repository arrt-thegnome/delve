//! A view in the map's place: one `Cover` at a time (step 6.5's lineage,
//! 6.6's timeline). Every part of Delve that has to know the map is
//! hidden asks here, through one `cover_` method per spot, each an
//! exhaustive `match` on `Cover` with no wildcard arm: a new view is a
//! compile error at every spot until each one decides (the tests
//! `every_spot_goes_through_the_cover` and `every_match_names_every_view`
//! below list them). The views keep their own code (`lineage.rs`
//! and `lineage/`, `timeline.rs`, `sides.rs`); the arms call it. The keys that open them (L, T, B on
//! the map, and their refusals in the bar) stay the map's.

use std::cell::RefCell;
use std::time::{Instant, SystemTime};

use winit::keyboard::Key;

use super::bar::{mode_group, BarGroup, Btn, Item, Job, LINEAGE_KEY};
use super::panel::ScreenLine;
use super::{lineage, pdf_cover, sides, timeline, MapView, Scene};
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;

/// The view in the map's place (`Scene::cover`): one at a time, by
/// construction.
#[derive(Debug, Clone)]
pub enum Cover {
    /// L: the centre's lineage (step 6.5, `lineage.rs`), full width.
    Lineage(lineage::View),
    /// T: the centre's timeline (step 6.6, `timeline.rs`); the side pane
    /// shows its selected page.
    Timeline(timeline::View),
    /// B: a question's sides (step 7.6b-2, `sides.rs`); the side pane
    /// shows its chosen crux.
    Sides(sides::View),
    /// V: the PDF reading cover (step 10.2d-1, `pdf_cover.rs`); keeps the
    /// normal right side panel beside the reading desk.
    Pdf(pdf_cover::View),
}

/// L's refusal cache key: (centre, links, stamp).
type LineageKey = (String, usize, Option<SystemTime>);

/// What outlives an open cover (`Scene::cover_marks`).
#[derive(Debug, Default)]
pub struct Marks {
    /// When L last swapped the map and the lineage view: the one-shot
    /// fade (`motion::SWAP`). It plays on the map after the view closes,
    /// so it can't live in the variant.
    pub(super) swapped: Option<Instant>,
    /// L's refusal on a centre, read once per centre and reload (the bar
    /// asks every frame, on the map): (centre, links, stamp) and the answer.
    pub(super) lineage_refused: RefCell<Option<(LineageKey, Option<&'static str>)>>,
    /// T's swap (step 6.7b): when it began and where each page left
    /// from. It plays on the map after the timeline closes, so it can't
    /// live in the variant.
    pub(super) timeline_swap: Option<TimelineSwap>,
}

/// The timeline's one-shot swap (`motion::SWAP`): each page slides from
/// where it was to where the view now draws it, and the rest fades in.
#[derive(Debug, Clone)]
pub(super) struct TimelineSwap {
    pub start: Instant,
    /// Each page where it left from (window coordinates, logical).
    pub from: Vec<(String, Rect)>,
    /// A shot's frame: pinned at this much of the way (raw, 0 to 1),
    /// drawn whatever the clock or motion, asking no frames.
    pub pinned: Option<f32>,
}

/// A page sliding between the map and the timeline (step 6.7b): its id,
/// where it left, where it lands, and where it is now (window
/// coordinates, logical).
#[derive(Debug, Clone, PartialEq)]
pub struct Slide {
    pub id: String,
    pub from: Rect,
    pub to: Rect,
    pub at: Rect,
}

/// The top bar's words while a cover is open (`draw/top.rs` `top_quads`).
pub(super) enum TopWords {
    /// LINEAGE: the centre's title, what the view shows, and its push
    /// counts (pushed, pulled, unsaid).
    Lineage { title: String, rest: String, counts: [usize; 3] },
    /// TIMELINE: the question's title and its counts; with the lineage
    /// layer on (6.8b), its push counts (pushed, pulled, unsaid). None
    /// draws as before the layer.
    Timeline { title: String, counts: String, push: Option<[usize; 3]> },
    /// SIDES (7.6b-2): the question's title, its counts, and its cruxes'
    /// count (an agent's in the agent's ink).
    Sides { title: String, counts: String, cruxes: String, agent: bool },
    /// PDF DESK (10.2d-1): the PDF title, page/zoom place, and 1-PAGE / 2-PAGE.
    Pdf { title: String, place: String, mode: String },
}

/// A cover's own quads, and whether What's running draws beside it.
pub(super) struct Drawn {
    pub quads: Vec<Quad>,
    pub board: bool,
}

impl Scene {
    /// (Tests ask; the window goes through the `cover_` methods.)
    #[cfg(test)]
    pub fn lineage_open(&self) -> bool {
        self.lineage_view().is_some()
    }

    #[cfg(test)]
    pub fn timeline_open(&self) -> bool {
        self.timeline_view().is_some()
    }

    #[cfg(test)]
    pub fn sides_open(&self) -> bool {
        self.sides_view().is_some()
    }

    #[cfg(test)]
    pub fn pdf_cover_open(&self) -> bool {
        self.pdf_cover_view().is_some()
    }

    /// True when `Cover::Pdf` is open in the map's place.
    pub fn cover_has_pdf(&self) -> bool {
        match &self.cover {
            Some(Cover::Pdf(_)) => true,
            Some(Cover::Lineage(_) | Cover::Timeline(_) | Cover::Sides(_)) | None => false,
        }
    }

    /// True when any cover view (lineage, timeline, sides or PDF) is open in the map's place.
    pub fn cover_open(&self) -> bool {
        match &self.cover {
            Some(Cover::Lineage(_) | Cover::Timeline(_) | Cover::Sides(_) | Cover::Pdf(_)) => true,
            None => false,
        }
    }

    /// The lineage view, while it's the cover.
    pub fn lineage_view(&self) -> Option<&lineage::View> {
        match &self.cover {
            Some(Cover::Lineage(view)) => Some(view),
            Some(Cover::Timeline(_) | Cover::Sides(_) | Cover::Pdf(_)) | None => None,
        }
    }

    pub(super) fn lineage_view_mut(&mut self) -> Option<&mut lineage::View> {
        match &mut self.cover {
            Some(Cover::Lineage(view)) => Some(view),
            Some(Cover::Timeline(_) | Cover::Sides(_) | Cover::Pdf(_)) | None => None,
        }
    }

    /// The timeline, while it's the cover.
    pub fn timeline_view(&self) -> Option<&timeline::View> {
        match &self.cover {
            Some(Cover::Timeline(view)) => Some(view),
            Some(Cover::Lineage(_) | Cover::Sides(_) | Cover::Pdf(_)) | None => None,
        }
    }

    pub(super) fn timeline_view_mut(&mut self) -> Option<&mut timeline::View> {
        match &mut self.cover {
            Some(Cover::Timeline(view)) => Some(view),
            Some(Cover::Lineage(_) | Cover::Sides(_) | Cover::Pdf(_)) | None => None,
        }
    }

    /// The sides view, while it's the cover.
    pub fn sides_view(&self) -> Option<&sides::View> {
        match &self.cover {
            Some(Cover::Sides(view)) => Some(view),
            Some(Cover::Lineage(_) | Cover::Timeline(_) | Cover::Pdf(_)) | None => None,
        }
    }

    pub(super) fn sides_view_mut(&mut self) -> Option<&mut sides::View> {
        match &mut self.cover {
            Some(Cover::Sides(view)) => Some(view),
            Some(Cover::Lineage(_) | Cover::Timeline(_) | Cover::Pdf(_)) | None => None,
        }
    }

    /// The PDF reading cover, while it's the cover.
    pub fn pdf_cover_view(&self) -> Option<&pdf_cover::View> {
        match &self.cover {
            Some(Cover::Pdf(view)) => Some(view),
            Some(Cover::Lineage(_) | Cover::Timeline(_) | Cover::Sides(_)) | None => None,
        }
    }

    pub(super) fn pdf_cover_view_mut(&mut self) -> Option<&mut pdf_cover::View> {
        match &mut self.cover {
            Some(Cover::Pdf(view)) => Some(view),
            Some(Cover::Lineage(_) | Cover::Timeline(_) | Cover::Sides(_)) | None => None,
        }
    }

    /// The lineage view taken out (the map in its place), if it's the cover.
    pub(super) fn take_lineage(&mut self) -> Option<lineage::View> {
        match self.cover.take() {
            Some(Cover::Lineage(view)) => Some(view),
            other @ (Some(Cover::Timeline(_) | Cover::Sides(_) | Cover::Pdf(_)) | None) => {
                self.cover = other;
                None
            }
        }
    }

    /// The timeline taken out (the map in its place), if it's the cover.
    pub(super) fn take_timeline(&mut self) -> Option<timeline::View> {
        match self.cover.take() {
            Some(Cover::Timeline(view)) => Some(view),
            other @ (Some(Cover::Lineage(_) | Cover::Sides(_) | Cover::Pdf(_)) | None) => {
                self.cover = other;
                None
            }
        }
    }

    /// The sides view taken out (the map in its place), if it's the cover.
    pub(super) fn take_sides(&mut self) -> Option<sides::View> {
        match self.cover.take() {
            Some(Cover::Sides(view)) => Some(view),
            other @ (Some(Cover::Lineage(_) | Cover::Timeline(_) | Cover::Pdf(_)) | None) => {
                self.cover = other;
                None
            }
        }
    }

    /// The PDF reading cover taken out (the map in its place), if it's the cover.
    pub(super) fn take_pdf_cover(&mut self) -> Option<pdf_cover::View> {
        match self.cover.take() {
            Some(Cover::Pdf(view)) => Some(view),
            other @ (Some(Cover::Lineage(_) | Cover::Timeline(_) | Cover::Sides(_)) | None) => {
                self.cover = other;
                None
            }
        }
    }

    /// Back from the lineage view: the map's fade, while it plays (None:
    /// motion off, or done).
    pub(super) fn swap_fade(&self, now: Instant) -> Option<f32> {
        self.cover_marks.swapped.filter(|_| self.transitions_on()).and_then(|start| crate::motion::playing(start, now, crate::motion::SWAP))
    }

    // ---- one per spot ----

    /// Which map-header view segment is currently active (None for Sides).
    pub(super) fn active_map_view(&self) -> Option<MapView> {
        match &self.cover {
            None => Some(MapView::Map),
            Some(Cover::Timeline(_)) => Some(MapView::Timeline),
            Some(Cover::Lineage(_)) => Some(MapView::Lineage),
            Some(Cover::Sides(_) | Cover::Pdf(_)) => None,
        }
    }

    /// Whether a map-header view segment is unavailable on the current page.
    pub(super) fn map_view_refused(&self, view: MapView) -> bool {
        match view {
            MapView::Map => false,
            MapView::Timeline => !matches!(self.cover, Some(Cover::Timeline(_))) && self.timeline_refusal().is_some(),
            MapView::Lineage => !matches!(self.cover, Some(Cover::Lineage(_))) && self.lineage_refusal().is_some(),
            MapView::Pdf => !matches!(self.cover, Some(Cover::Pdf(_))) && self.pdf_cover_refusal().is_some(),
        }
    }

    /// Switch to a map-area view from the map header switcher (two-way: works
    /// on the map and while Timeline or Lineage is open).
    pub(super) fn open_map_view(&mut self, view: MapView, now: Instant) {
        match (view, &self.cover) {
            (MapView::Map, Some(Cover::Timeline(_))) => self.toggle_timeline(now),
            (MapView::Map, Some(Cover::Lineage(_))) => self.toggle_lineage(now),
            (MapView::Map, Some(Cover::Pdf(_))) => self.toggle_pdf_cover(now),
            (MapView::Map, _) => {}
            (MapView::Timeline, Some(Cover::Timeline(_))) => {}
            (MapView::Timeline, Some(Cover::Lineage(_))) => {
                self.toggle_lineage(now);
                self.toggle_timeline(now);
            }
            (MapView::Timeline, Some(Cover::Pdf(_))) => {
                self.toggle_pdf_cover(now);
                self.toggle_timeline(now);
            }
            (MapView::Timeline, _) => self.toggle_timeline(now),
            (MapView::Lineage, Some(Cover::Lineage(_))) => {}
            (MapView::Lineage, Some(Cover::Timeline(_))) => {
                self.toggle_timeline(now);
                self.toggle_lineage(now);
            }
            (MapView::Lineage, Some(Cover::Pdf(_))) => {
                self.toggle_pdf_cover(now);
                self.toggle_lineage(now);
            }
            (MapView::Lineage, _) => self.toggle_lineage(now),
            (MapView::Pdf, Some(Cover::Pdf(_))) => {}
            (MapView::Pdf, Some(Cover::Timeline(_))) => {
                self.toggle_timeline(now);
                self.toggle_pdf_cover(now);
            }
            (MapView::Pdf, Some(Cover::Lineage(_))) => {
                self.toggle_lineage(now);
                self.toggle_pdf_cover(now);
            }
            (MapView::Pdf, _) => self.toggle_pdf_cover(now),
        }
    }

    /// `reload`: the open view built again from the new graph, or closed
    /// saying why when its page is gone.
    pub(super) fn cover_reload(&mut self) {
        match &self.cover {
            Some(Cover::Lineage(_)) => self.lineage_reload(),
            Some(Cover::Timeline(_)) => self.timeline_reload(),
            Some(Cover::Sides(_)) => self.sides_reload(),
            Some(Cover::Pdf(_)) => self.pdf_cover_reload(),
            None => {}
        }
    }

    /// `relayout`: a window the open view no longer fits closes it, saying
    /// why. Lineage and the timeline lay out at any size.
    pub(super) fn cover_relayout(&mut self) {
        match &self.cover {
            Some(Cover::Lineage(_) | Cover::Timeline(_)) | None => {}
            Some(Cover::Sides(_)) => self.sides_relayout(),
            Some(Cover::Pdf(_)) => self.pdf_cover_relayout(),
        }
    }

    /// `key_on`: while open, the view has every key the anywhere keys
    /// left (true: a cover was open and had it, used or not).
    #[allow(clippy::too_many_arguments)]
    pub fn cover_key(&mut self, key: &Key, text: Option<&str>, ctrl: bool, shift: bool, alt: bool, now: Instant, paste: &dyn Fn() -> Option<String>) -> bool {
        match &self.cover {
            Some(Cover::Lineage(_)) => {
                self.lineage_key(key, ctrl, shift, alt, now);
                true
            }
            Some(Cover::Timeline(_)) => {
                self.timeline_key(key, ctrl, shift, alt, now);
                true
            }
            Some(Cover::Sides(_)) => {
                self.sides_key(key, ctrl, shift, alt, now);
                true
            }
            Some(Cover::Pdf(_)) => {
                self.pdf_cover_key(key, text, ctrl, shift, alt, now, paste);
                true
            }
            None => false,
        }
    }

    /// The mouse's back button: back to the map, as Backspace (true: a
    /// cover was open).
    pub fn cover_back(&mut self, now: Instant) -> bool {
        match &self.cover {
            Some(Cover::Lineage(_)) => self.toggle_lineage(now),
            Some(Cover::Timeline(_)) => self.toggle_timeline(now),
            Some(Cover::Sides(_)) => self.toggle_sides(now),
            Some(Cover::Pdf(_)) => self.toggle_pdf_cover(now),
            None => return false,
        }
        true
    }

    /// Whether `(x, y)` (logical) is over a live right side panel beside the
    /// open cover (only `Cover::Pdf` keeps its side panel live).
    pub(super) fn cover_in_side(&self, x: f32, y: f32) -> bool {
        match &self.cover {
            Some(Cover::Pdf(_)) => self.pdf_cover_in_side(x, y),
            Some(Cover::Lineage(_) | Cover::Timeline(_) | Cover::Sides(_)) | None => false,
        }
    }

    /// The window's wheel at physical `(x, y)` (`lines` > 0 is down):
    /// lineage scrolls, Shift sideways; timeline/sides scroll rows; PDF cover
    /// scrolls only when not over its live right side panel.
    pub fn cover_wheel_at(&mut self, x: f32, y: f32, lines: f32, shift: bool) -> bool {
        match &self.cover {
            Some(Cover::Lineage(_)) if shift => self.lineage_scroll_x(lines * lineage::SCROLL_STEP),
            Some(Cover::Lineage(_)) => self.lineage_scroll(lines * lineage::SCROLL_STEP),
            Some(Cover::Timeline(_)) => self.timeline_scroll(lines),
            Some(Cover::Sides(_)) => self.sides_scroll(lines),
            Some(Cover::Pdf(_)) => {
                let (lx, ly) = (x / self.scale, y / self.scale);
                if self.pdf_cover_in_side(lx, ly) {
                    return false;
                }
                self.pdf_cover_wheel(Some((lx, ly)), lines, shift);
            }
            None => return false,
        }
        true
    }

    /// `scroll_at`: the wheel scrolls the open view (true: a cover had it).
    pub(super) fn cover_scroll(&mut self, x: f32, y: f32, lines: f32) -> bool {
        match &self.cover {
            Some(Cover::Lineage(_)) => self.lineage_scroll(lines * lineage::SCROLL_STEP),
            Some(Cover::Timeline(_)) => self.timeline_scroll(lines),
            Some(Cover::Sides(_)) => self.sides_scroll(lines),
            Some(Cover::Pdf(_)) => self.pdf_cover_wheel(Some((x, y)), lines, false),
            None => return false,
        }
        true
    }

    /// IME: whether the cover hides the chat's box, so a commit doesn't go
    /// there. No view has a text box of its own: a commit goes nowhere.
    pub fn cover_hides_chat(&self) -> bool {
        match &self.cover {
            Some(Cover::Lineage(_)) => true,
            Some(Cover::Timeline(_)) => true,
            Some(Cover::Sides(_)) => true,
            Some(Cover::Pdf(_)) => true,
            None => false,
        }
    }

    /// IME: whether the open cover has an active text box that wants IME.
    pub fn cover_wants_ime(&self) -> bool {
        match &self.cover {
            Some(Cover::Pdf(_)) => self.pdf_wants_ime(),
            Some(Cover::Lineage(_) | Cover::Timeline(_) | Cover::Sides(_)) | None => false,
        }
    }

    /// IME: deliver an `Ime::Commit` to the open cover's text box, if any.
    pub fn cover_ime(&mut self, text: &str) -> bool {
        match &self.cover {
            Some(Cover::Pdf(_)) => self.pdf_ime(text),
            Some(Cover::Lineage(_) | Cover::Timeline(_) | Cover::Sides(_)) | None => false,
        }
    }

    /// `click` (logical): every click goes to the view, nothing under it
    /// (true: a cover had it). The timeline's What's running beside it
    /// keeps its buttons (`timeline_press`).
    pub(super) fn cover_click(&mut self, x: f32, y: f32, now: Instant) -> bool {
        let on_status = self.button_at(x, y) == Some(super::Button::StatusScreen);
        match &self.cover {
            Some(Cover::Lineage(_)) => {
                if on_status {
                    self.toggle_status_popover();
                } else {
                    self.lineage_click(x, y, now);
                }
            }
            Some(Cover::Timeline(_)) => {
                if on_status {
                    self.toggle_status_popover();
                } else if self.cover_board_click(x, y) {
                    if let Some(button) = self.button_at(x, y) {
                        self.timeline_press(button, now);
                    }
                } else {
                    self.timeline_click(x, y, now);
                }
            }
            // As the timeline: What's running beside it keeps its buttons.
            Some(Cover::Sides(_)) => {
                if on_status {
                    self.toggle_status_popover();
                } else if self.cover_board_click(x, y) {
                    if let Some(button) = self.button_at(x, y) {
                        self.sides_press(button, now);
                    }
                } else {
                    self.sides_click(x, y, now);
                }
            }
            Some(Cover::Pdf(_)) => {
                if on_status {
                    self.toggle_status_popover();
                } else if self.cover_board_click(x, y) {
                    if let Some(button) = self.button_at(x, y) {
                        self.pdf_cover_press(button, now);
                    }
                } else if self.pdf_cover_in_side(x, y) {
                    return false;
                } else {
                    self.pdf_cover_click(x, y, now);
                }
            }
            None => return false,
        }
        true
    }

    /// Whether a click at (x, y) (logical) is on What's running beside the
    /// view, live. Lineage: never (a narrow window draws the board under
    /// it, but a click goes to the view alone).
    pub(super) fn cover_board_click(&self, x: f32, y: f32) -> bool {
        match &self.cover {
            Some(Cover::Lineage(_)) => false,
            Some(Cover::Timeline(_)) => self.timeline_board_click(x, y),
            Some(Cover::Sides(_)) => self.sides_board_click(x, y),
            Some(Cover::Pdf(_)) => self.pdf_cover_board_click(x, y),
            None => false,
        }
    }

    /// `pointing` (logical): the hand only on the view's own targets, the
    /// caps and a live board's buttons (None: no cover).
    pub(super) fn cover_pointing(&self, x: f32, y: f32) -> Option<bool> {
        let on = match &self.cover {
            Some(Cover::Lineage(_)) => self.lineage_pointing(x, y)?,
            Some(Cover::Timeline(_)) => self.timeline_pointing(x, y)?,
            Some(Cover::Sides(_)) => self.sides_pointing(x, y)?,
            Some(Cover::Pdf(_)) => self.pdf_cover_pointing(x, y)?,
            None => return None,
        };
        Some(on || self.cap_at(x, y).is_some() || self.button_at(x, y) == Some(super::Button::StatusScreen) || (self.cover_board_click(x, y) && self.button_at(x, y).is_some()))
    }

    /// `right_click`: no menu for a page under the view (true: a cover
    /// took the click).
    pub(super) fn cover_right_click(&self) -> bool {
        match &self.cover {
            Some(Cover::Lineage(_)) => true,
            Some(Cover::Timeline(_)) => true,
            Some(Cover::Sides(_)) => true,
            Some(Cover::Pdf(_)) => true,
            None => false,
        }
    }

    /// `ripple_on`: whether the die's ripple may show (no ripple on the
    /// hidden map).
    pub(super) fn cover_ripples(&self) -> bool {
        match &self.cover {
            Some(Cover::Lineage(_)) => false,
            Some(Cover::Timeline(_)) => false,
            Some(Cover::Sides(_)) => false,
            Some(Cover::Pdf(_)) => false,
            None => true,
        }
    }

    /// `attention_busy`: frames for the swaps' fades, slides and settle
    /// (L's and T's; each plays on whatever is open while it runs, once).
    pub(super) fn cover_busy(&self, now: Instant) -> bool {
        let lineage = self.cover_marks.swapped.is_some_and(|start| crate::motion::pending(start, now, crate::motion::SWAP));
        let timeline = self.cover_marks.timeline_swap.as_ref().is_some_and(|s| s.pinned.is_none() && crate::motion::pending(s.start, now, crate::motion::SWAP));
        let swapping = lineage || timeline;
        match &self.cover {
            Some(Cover::Lineage(_)) => swapping,
            // (And the lineage layer's one fade, step 6.8a.)
            Some(Cover::Timeline(view)) => swapping || view.lines_at.is_some_and(|start| crate::motion::pending(start, now, crate::motion::SWAP)),
            // (No motion of its own: open and close are cuts.)
            Some(Cover::Sides(_)) => swapping,
            Some(Cover::Pdf(_)) => swapping,
            None => swapping,
        }
    }

    /// `mode_hints`: the view's tag and its keys in words (it has every key
    /// while open).
    pub(super) fn cover_hints(&self) -> Option<(&'static str, String)> {
        match &self.cover {
            Some(Cover::Lineage(_)) => Some(("LINEAGE", "L map · ←→ next page · Enter centre · Backspace back · ↑↓ scroll".into())),
            Some(Cover::Timeline(_)) => Some(("TIMELINE", "T map · ←→ next page · Enter centre · Backspace back · Esc question".into())),
            Some(Cover::Sides(_)) => Some(("SIDES", format!("B map · {} · ? ask", sides::MOVE_HINTS))),
            Some(Cover::Pdf(_)) => Some(self.pdf_cover_hints()),
            None => None,
        }
    }

    /// `bar_groups_lit`: the view's own banks while open.
    pub(super) fn cover_mode_groups(&self) -> Vec<BarGroup> {
        match &self.cover {
            // The lineage view: VIEW (L back to the map) and MOVE, as
            // mock-up B's banks.
            Some(Cover::Lineage(_)) => vec![mode_group("VIEW", "L map"), mode_group("MOVE", "←→ next page · Enter centre · Backspace back")],
            // The timeline (step 6.6): VIEW (T back to the map; L the
            // lineage layer, step 6.8a, dimmed where no row has an
            // influence link) and MOVE, with − and = dimmed in place,
            // saying why.
            Some(Cover::Timeline(_)) => {
                let refusal = self.timeline_lines_refusal();
                let lineage = Btn::new(LINEAGE_KEY, "lineage").why(refusal.is_some(), refusal.unwrap_or_default());
                let view = BarGroup::new(Job::View, "VIEW", vec![Btn::new("T", "map"), lineage]);
                let mut moves = mode_group("MOVE", "←→ next page · Enter centre · Backspace back · Esc question");
                moves.items.push(Item::Btn(Btn::new("-", "up").why(true, delve::timeline::NO_LEVELS)));
                moves.items.push(Item::Btn(Btn::new("=", "down").why(true, delve::timeline::NO_LEVELS)));
                vec![view, moves]
            }
            // The sides (7.6b-2): VIEW (B back to the map, T the timeline,
            // L dimmed: lineage opens from the map), MOVE, and THIS CRUX's
            // plain ask (no Ctrl or Alt keys here: accept and put back
            // are the map's).
            Some(Cover::Sides(_)) => {
                let view = BarGroup::new(Job::View, "VIEW", vec![Btn::new(sides::KEY, "map"), Btn::new("T", "timeline").why(self.timeline_refusal().is_some(), self.timeline_refusal().unwrap_or_default()), Btn::new(LINEAGE_KEY, "lineage").why(true, sides::NO_LINEAGE)]);
                vec![view, mode_group("MOVE", sides::MOVE_HINTS), BarGroup::new(Job::Page, "THIS CRUX", vec![Btn::new("?", "ask")])]
            }
            Some(Cover::Pdf(_)) => self.pdf_cover_mode_groups(),
            None => Vec::new(),
        }
    }

    /// `top_quads`: the top bar's words while open; the map's controls
    /// wait for the map.
    pub(super) fn cover_top_words(&self) -> Option<TopWords> {
        match &self.cover {
            Some(Cover::Lineage(_)) => self.lineage_top_words().map(|(title, rest, counts)| TopWords::Lineage { title, rest, counts }),
            Some(Cover::Timeline(_)) => self.timeline_top_words().map(|(title, counts, push)| TopWords::Timeline { title, counts, push }),
            Some(Cover::Sides(_)) => self.sides_top_words().map(|(title, counts, cruxes, agent)| TopWords::Sides { title, counts, cruxes, agent }),
            Some(Cover::Pdf(_)) => self.pdf_cover_top_words(),
            None => None,
        }
    }

    /// `screen_lines`: what Just changed says while open.
    pub(super) fn cover_screen_lines(&mut self, width: f32, lines: usize) -> Option<Vec<ScreenLine>> {
        match &self.cover {
            Some(Cover::Lineage(_)) => self.lineage_screen_lines(width, lines),
            Some(Cover::Timeline(_)) => self.timeline_screen_lines(width, lines),
            Some(Cover::Sides(_)) => self.sides_screen_lines(width, lines),
            Some(Cover::Pdf(_)) => self.pdf_cover_screen_lines(width, lines),
            None => None,
        }
    }

    /// `page_frame`: what the open view puts in the side pane, for the page
    /// window while it has the side panel (the timeline's selected page,
    /// the sides' chosen crux). None: the side panel as usual (no view,
    /// or lineage, which leaves the page window its page).
    pub(super) fn cover_side_quads(&mut self, gpu: &Gpu) -> Option<Vec<Quad>> {
        match &self.cover {
            Some(Cover::Timeline(_)) => Some(self.timeline_side_quads(gpu)),
            Some(Cover::Sides(_)) => Some(self.sides_side_quads(gpu)),
            Some(Cover::Lineage(_) | Cover::Pdf(_)) | None => None,
        }
    }

    /// `frame`: the view's quads in the map's place. Lineage takes the
    /// side panel's place too (the board only under it, in a narrow
    /// window); the timeline's side pane shows its selected page, the
    /// board under it.
    pub(super) fn cover_quads(&mut self, gpu: &Gpu, now: Instant) -> Option<Drawn> {
        match &self.cover {
            Some(Cover::Lineage(_)) => Some(Drawn { quads: self.lineage_quads(gpu, now), board: self.layout.side.is_none() }),
            Some(Cover::Timeline(_)) => {
                let mut quads = self.timeline_quads(gpu, now);
                // (In the page window while it's open: `page_frame`.)
                if !self.layout.pane_out {
                    quads.extend(self.timeline_side_quads(gpu));
                }
                Some(Drawn { quads, board: true })
            }
            // As the timeline: its side pane shows the chosen crux, the
            // board under it.
            Some(Cover::Sides(_)) => {
                let mut quads = self.sides_quads(gpu, now);
                if !self.layout.pane_out {
                    quads.extend(self.sides_side_quads(gpu));
                }
                Some(Drawn { quads, board: true })
            }
            Some(Cover::Pdf(_)) => {
                let mut quads = self.pdf_cover_quads(gpu, now);
                if !self.layout.pane_out && self.layout.side.is_some() {
                    quads.extend(self.side_pane_quads(gpu, now, super::side_pane::Window::Main));
                    if let Some(head) = self.layout.head {
                        quads.extend(self.head_quads(gpu, head));
                    }
                    if let Some(desk) = self.layout.desk {
                        quads.extend(self.desk_quads(gpu, desk));
                    }
                }
                Some(Drawn { quads, board: true })
            }
            None => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::layer_guard::{self, Layer};
    use super::super::*;
    use winit::keyboard::{Key, SmolStr};

    /// The lineage fixture on `at`: its hub has both a lineage (the
    /// cluster) and a timeline (its dated children).
    fn at(name: &str, at: &str) -> (Scene, delve::testdir::TestDir) {
        let dir = delve::testdir::TestDir::unmade(&format!("cover-{name}"));
        delve::lineage::write_fixture(&dir).unwrap();
        let mut scene = Scene::new(dir.to_path_buf());
        scene.lens = None;
        scene.motion = false;
        scene.settings_file = dir.join("state/settings");
        scene.pulse_file = dir.join("state/pulse");
        scene.dry = Some(Default::default());
        scene.resize(1440.0, 900.0, 1.0);
        scene.go(at, Instant::now(), true);
        (scene, dir)
    }

    /// A plain key as the window gives it while a view is open (`key_on`).
    fn key(scene: &mut Scene, c: &str, now: Instant) {
        let key = Key::Character(SmolStr::new(c));
        assert!(scene.cover_key(&key, None, false, false, false, now, &|| None), "a cover is open and has the key");
    }

    /// Test 2: one view at a time. With the timeline open, L leaves it
    /// open and turns its lineage layer on (step 6.8a); with lineage
    /// open, T is lineage's key (it does nothing there).
    #[test]
    fn one_cover_at_a_time() {
        let now = Instant::now();
        let (mut scene, _dir) = at("one", "hub");
        assert_eq!(scene.lineage_refusal(), None, "L could open on the hub");
        assert_eq!(scene.timeline_refusal(), None, "so could T");
        scene.toggle_timeline(now);
        assert!(scene.timeline_open());
        key(&mut scene, "l", now);
        assert!(scene.timeline_open(), "L leaves the timeline open");
        assert!(!scene.lineage_open(), "and opens no lineage");
        assert!(scene.timeline_lines_on(), "L turns the timeline's lineage layer on");
        key(&mut scene, "t", now);
        assert!(!scene.timeline_open(), "T goes back to the map");
        scene.toggle_lineage(now);
        assert!(scene.lineage_open());
        let said = scene.said_text().map(str::to_string);
        key(&mut scene, "t", now);
        assert!(scene.lineage_open(), "T under lineage is lineage's key");
        assert!(!scene.timeline_open(), "and opens no timeline");
        assert_eq!(scene.said_text().map(str::to_string), said, "and says nothing");
    }

    /// The views' own files: they may name their own state and hooks.
    /// Test files (`layer_guard::is_test_file`) may too, so a view's tests
    /// moving to a sibling `tests.rs` needs no change here.
    const OWN: &[&str] = &[
        "src/scene/cover.rs",
        "src/scene/lineage/keys.rs",
        "src/scene/lineage/layout.rs",
        "src/scene/lineage/draw.rs",
        "src/scene/timeline.rs",
        "src/scene/timeline/opening.rs",
        "src/scene/timeline/layer_and_swap.rs",
        "src/scene/timeline/queries.rs",
        "src/scene/timeline/layout.rs",
        "src/scene/timeline/rows.rs",
        "src/scene/timeline/side.rs",
        // The sides view (7.6b-2): its state, opening and keys, layout,
        // drawing, plate and side pane.
        "src/scene/sides.rs",
        "src/scene/sides/layout.rs",
        "src/scene/sides/draw.rs",
        "src/scene/sides/plate.rs",
        "src/scene/sides/side.rs",
        // `shot --sides`, moved out of `sides.rs` (7.6b-3b).
        "src/scene/sides/shot.rs",
        // The PDF reading cover (10.2d-1) and collapsible left rail (10.2d-2).
        "src/scene/pdf_cover.rs",
        "src/scene/pdf_cover/rail.rs",
        "src/scene/pdf_cover/rail_draw.rs",
    ];

    /// The cover's field, where it may be read directly, and why
    /// (`layer_guard::scan` runs every check on the rest; a `match` on
    /// the field outside `cover.rs` is one, so no wildcard arm hides
    /// there).
    const COVER: Layer = Layer {
        seam: "a `cover_` method (src/scene/cover.rs)",
        fields: &["cover"],
        skipped: &[("src/scene/cover.rs", "the seam itself")],
        // (None: the views' own files only set the field, and a `match`
        // on it there could hide a wildcard arm, as anywhere else.)
        own_files: &[],
        own_fields: &[],
        // `lineage_open()`, `timeline_open()` and `sides_open()`: the
        // views' own files.
        opens: &[("lineage_open", OWN), ("timeline_open", OWN), ("sides_open", OWN), ("pdf_cover_open", OWN)],
    };

    /// Test 1: outside `cover.rs` and the views' own files, nothing names
    /// a view's state or its hooks: every spot goes through `cover`, so a
    /// new view is a compile error at each one. The exceptions, by file
    /// and why. (Needles are built with `concat!`, so this file's own
    /// words don't count.)
    #[test]
    fn every_spot_goes_through_the_cover() {
        use layer_guard::{count, sources};
        let needles: Vec<String> = ["lineage", "timeline", "sides", "pdf_cover"]
            .iter()
            .flat_map(|v| {
                let mut n = vec![format!("self.{v}"), format!("scene.{v}"), format!("{v}_open()"), format!("{v}_view("), format!("{v}_view_mut(")];
                n.extend(["key(", "scroll(", "scroll_x(", "click(", "pointing(", "reload(", "top_words(", "screen_lines(", "quads(", "side_quads(", "board_click(", "press("].map(|h| format!("{v}_{h}")));
                n.extend([format!("toggle_{v}("), format!("shot_{v}("), format!("{v}_refusal(")]);
                n
            })
            .collect();
        // (file, needle, times, why)
        const ALLOWED: &[(&str, &str, usize, &str)] = &[
            ("src/app/actions.rs", concat!("toggle_", "lineage("), 1, "L on the map opens lineage: the map's key, not the cover's"),
            ("src/app/actions.rs", concat!("toggle_", "timeline("), 1, "T on the map opens the timeline: the map's key"),
            ("src/shot.rs", concat!("shot_", "lineage("), 1, "`shot --lineage`: opens the view for a picture"),
            ("src/shot.rs", concat!("shot_", "timeline("), 1, "`shot --timeline`: opens the view for a picture"),
            ("src/scene/bar.rs", concat!("lineage_", "refusal("), 1, "the L cap on the map's VIEW bank, dimmed with its refusal"),
            ("src/scene/bar.rs", concat!("timeline_", "refusal("), 1, "the T cap on the map's VIEW bank, dimmed with its refusal (6.7b)"),
            ("src/app/actions.rs", concat!("toggle_", "sides("), 1, "B on the map opens the sides: the map's key (7.6b-2)"),
            ("src/shot.rs", concat!("shot_", "sides("), 1, "`shot --sides`: opens the view for a picture"),
            ("src/scene/bar.rs", concat!("sides_", "refusal("), 1, "the B cap on the map's VIEW bank, dimmed with its refusal (7.6b-2)"),
            ("src/app/actions.rs", concat!("toggle_", "pdf_cover("), 1, "V on the map opens the PDF cover: the map's key (10.2d-1)"),
            ("src/scene/pdf_pane/keys.rs", concat!("toggle_", "pdf_cover("), 1, "V in the side-pane PDF reader promotes it to Cover::Pdf (10.2d-1)"),
            ("src/scene/bar.rs", concat!("pdf_cover_", "refusal("), 1, "the V cap on the map's VIEW bank, dimmed with its refusal (10.2d-1)"),
            ("src/scene/pdf_pane/shots.rs", concat!("toggle_", "pdf_cover("), 1, "`shot --pdf cover`: opens Cover::Pdf for a picture (10.2d-1)"),
        ];
        let mut wrong = Vec::new();
        for (file, text) in sources() {
            if OWN.contains(&file.as_str()) || layer_guard::is_test_file(&file) {
                continue;
            }
            for needle in &needles {
                let n = count(&text, needle);
                let allowed = ALLOWED.iter().find(|a| a.0 == file && a.1 == needle).map_or(0, |a| a.2);
                if n > allowed {
                    wrong.push(format!("{file}: {needle} ×{n} (allowed {allowed})"));
                }
            }
        }
        assert!(wrong.is_empty(), "these go through `cover` (src/scene/cover.rs):\n{}", wrong.join("\n"));
        // (Step 6.7b, the cover refactor's reviewer.) No `match` on the
        // field outside `cover.rs`, so a wildcard arm can't hide there,
        // nor any other direct read of it (`layer_guard::scan`)...
        layer_guard::assert_guarded(&COVER);
        // ...and the field itself is private to `scene` (`pub(super)` or less).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let scene = std::fs::read_to_string(root.join("src/scene.rs")).unwrap();
        let field = scene.lines().find(|l| l.trim_end().ends_with(concat!("cover: Option<cover::", "Cover>,"))).expect("Scene has its cover field");
        let field = field.trim();
        assert!(!field.starts_with("pub ") && !field.starts_with("pub(crate)"), "Scene::cover is private to scene: `{field}`");
    }

    /// Test 3: `cover.rs` has a `Cover` enum, and its matches name every
    /// variant: no wildcard arm, and each `cover_` method names each
    /// variant, so a new one fails to compile at every spot.
    #[test]
    fn every_match_names_every_view() {
        let code = layer_guard::file_code("src/scene/cover.rs");
        let variants = layer_guard::enum_variants(&code, "Cover");
        assert!(variants.len() >= 2, "Cover's variants: {variants:?}");
        layer_guard::assert_no_wildcard_arms(&code, "cover.rs");
        // (Each method read up to its own closing brace, refactor 4a.)
        let hooks = layer_guard::assert_hooks_name_every_variant(&code, "cover_", "Cover", &variants);
        assert!(hooks >= 10, "cover.rs has a `cover_` method per spot: {hooks}");
    }
}
