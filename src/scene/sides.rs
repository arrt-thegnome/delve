//! The Sides view (step 7.6b-2). The data is `delve::sides`.
//!
//! B on a question puts its sides in the map's place, at large windows:
//! the question and its counts, the same-standard plate (each side counted
//! the same way, its tallies growing out from the middle) with its CHECK
//! line, then a row per crux, For's pages left of it from the crux
//! outward and Against's right, each on the crux it bears on. A page on a
//! second crux is dotted there ("also on crux 1"); an empty side says so,
//! with `? ask for this side`. Then On no crux (a row where anything's
//! loose; "No cruxes yet: ? asks for them" with no crux at all) and the No
//! stance strip. The side pane shows the chosen crux; What's running stays
//! under it.
//!
//! Keys while it's open, after the anywhere keys: B, Esc, Backspace (and
//! the mouse's back button) go back to the map; ↑ ↓ choose a row (On no
//! crux and No stance last), ← → a card in it (For's from the crux
//! outward, then Against's, then the pages on no side, one-line dotted
//! cards under the crux's box, 7.6b-3b); Enter goes back centred on the chosen card's
//! page, or the crux; `?` goes back centred on the crux (the question on
//! the last two rows) with the `?` box open; T swaps to the timeline on
//! the same question; L, − and = say why not. No Ctrl or Alt key: accept
//! and put back are the map's. The wheel scrolls the rows. Open and close
//! are cuts. Smaller windows take the compact columns or the list (7.6b-3a,
//! `compact.rs`, `list.rs`), chosen on every layout pass, so a resize keeps
//! the view and its choice; only a view too short for one list row refuses.

use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::cover::Cover;
use super::*;
use delve::sides::{Card, Sides};

mod compact;
mod draw;
mod layout;
mod list;
mod plate;
mod shot;
mod side;
mod strip;

use layout::{CardKind, Plan};

/// Why B can't open on this page.
pub const NO_SIDES: &str = "B works on a question with sides or cruxes.";
/// Why B can't open in this window (and why an open view closed).
pub const TOO_SHORT: &str = "Sides needs a taller window: not even one crux row fits.";
/// L in the view.
pub const NO_LINEAGE: &str = "No lineage here: B goes back to the map, where L opens it.";
/// − and = in the view.
pub const NO_LEVELS: &str = "No levels here: B goes back to the map.";
/// The view's own key, on the map and in it.
pub const KEY: &str = "B";
/// MOVE's keys in words (`mode_group`).
pub const MOVE_HINTS: &str = "←→ next page · ↑↓ crux · Enter centre · Backspace back";

/// The middle box with no crux, and the On no crux row's.
const NO_CRUXES: &str = "No cruxes yet: ? asks for them";
const ON_NO_CRUX: &str = "On no crux";
const NO_STANCE: &str = "No stance";
const STRIP_REST: &str = " · on no side, no crux";
const SETTLE: &str = "Would settle it:";
const EMPTY_SIDE: &str = "No page on this side yet.";
const ASK_SIDE: &str = "? ask for this side";

/// The columns (the mock-up's `.row` grid): a card, the wire, the crux;
/// the view's room round them (its frame and the rows' padding).
const CARD_W: f32 = 224.0;
const WIRE_W: f32 = 64.0;
const CRUX_W: f32 = 560.0;
const PAD: f32 = 22.0;
/// The least view the five columns fit in, one card each side.
pub const MIN_W: f32 = 2.0 * CARD_W + 2.0 * WIRE_W + CRUX_W + 2.0 * PAD;
/// The wheel's notch, in logical pixels.
const STEP: f32 = 48.0;

const LOOK_Q: Look = Look::read(18.0).bold();
const LOOK_DATA: Look = Look::data(13.0);
const LOOK_DATA_BOLD: Look = Look::data(13.0).bold();
const LOOK_CRUX: Look = Look::read(17.0).bold();
const LOOK_NUM: Look = Look::data(16.0).bold();
const LOOK_CARD: Look = Look::read(14.0).bold();
const LOOK_CARD_ALSO: Look = Look::read(14.0);

/// Which side of a crux a card is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    For,
    Against,
    /// Under a crux with no for or against link to the question.
    Neither,
    NoStance,
}

/// The view while it's open.
#[derive(Debug, Clone)]
pub struct View {
    pub data: Sides,
    /// The chosen row: the cruxes, then On no crux, then No stance.
    pub row: usize,
    /// The chosen card in it, in ← → order (None: the crux, or the row).
    pub card: Option<usize>,
    /// How far the rows are scrolled down (logical pixels).
    pub scroll: f32,
    /// The choice moved: the next layout scrolls its row into view.
    pub follow: bool,
    /// What a click chooses as last laid out: (row, card, its rect), and
    /// the rows' area and the view's rect (window coordinates, logical).
    hits: Vec<(usize, Option<usize>, Rect)>,
    area: Rect,
    laid: Rect,
}

impl View {
    fn new(data: Sides) -> View {
        View { data, row: 0, card: None, scroll: 0.0, follow: true, hits: Vec::new(), area: Rect::default(), laid: Rect::default() }
    }

    /// The rows ↑ ↓ choose: each crux, On no crux, No stance.
    fn rows(&self) -> usize {
        self.data.cruxes.len() + 2
    }

    /// The chosen crux, if the chosen row is one.
    fn crux(&self) -> Option<&delve::sides::CruxRow> {
        self.data.cruxes.get(self.row)
    }

    /// The chosen card's page.
    fn card_page(&self) -> Option<&Card> {
        layout::row_cards(&self.data, self.row).get(self.card?).map(|(_, c)| *c)
    }

    /// What a click at (x, y) chooses, as last laid out: a card first.
    fn hit(&self, x: f32, y: f32) -> Option<(usize, Option<usize>)> {
        if !self.area.contains(x, y) {
            return None;
        }
        let at = |want_card: bool| self.hits.iter().find(|(_, c, r)| c.is_some() == want_card && r.contains(x, y)).map(|(row, c, _)| (*row, *c));
        at(true).or_else(|| at(false))
    }
}

impl Scene {
    /// Why B can't open the sides on the centre here (None: it can): no
    /// sides, or a view too short for one list row.
    pub fn sides_refusal(&self) -> Option<&'static str> {
        if Sides::build(&self.graph, &self.focus).is_none() {
            return Some(NO_SIDES);
        }
        self.sides_size().is_none().then_some(TOO_SHORT)
    }

    /// B: the map and the sides, a cut each way. Refused with why.
    pub fn toggle_sides(&mut self, _now: Instant) {
        if self.sides_view().is_some() {
            return self.close_sides("Back on the map · B: its sides".into(), false);
        }
        if let Some(why) = self.sides_refusal() {
            return self.say(why.into(), true);
        }
        let Some(data) = Sides::build(&self.graph, &self.focus) else { return };
        let title = self.graph.get(&data.question).map(|t| t.title.clone()).unwrap_or_default();
        self.cover = Some(Cover::Sides(View::new(data)));
        self.menu = None;
        self.say(format!("Sides of {title}:"), false);
    }

    /// Back to the map, on the same centre, saying `said`.
    fn close_sides(&mut self, said: String, error: bool) {
        self.take_sides();
        self.say(said, error);
    }

    /// Back to the map centred on `id` (a cut).
    fn sides_centre(&mut self, id: &str, now: Instant) {
        self.take_sides();
        if id != self.focus {
            self.go(id, now, true);
        }
        let title = self.graph.get(id).map(|t| t.title.clone()).unwrap_or_default();
        let b = if self.sides_refusal().is_none() { " · B: its sides" } else { "" };
        self.say(format!("{title} is the centre{b}"), false);
    }

    /// After a reload: the view built again, keeping its choice where it
    /// still is one; closed, saying why, when its question is gone.
    pub(in crate::scene) fn sides_reload(&mut self) {
        let Some(old) = self.take_sides() else { return };
        let Some(data) = Sides::build(&self.graph, &old.data.question) else {
            return self.say("Sides closed: its question is gone or has no sides now".into(), false);
        };
        let (row, card) = (old.row, old.card);
        let mut view = View { data, ..old };
        view.row = view.row.min(view.rows() - 1);
        let n = layout::row_cards(&view.data, view.row).len();
        view.card = view.card.filter(|&c| c < n);
        view.follow |= (view.row, view.card) != (row, card); // (it moved)
        self.cover = Some(Cover::Sides(view));
    }

    /// `relayout`: a new rect scrolls the chosen row into view (the same
    /// rect keeps the wheel's scroll); too short for the list closes.
    pub(in crate::scene) fn sides_relayout(&mut self) {
        let (short, r) = (self.sides_size().is_none(), self.sides_rect());
        let Some(view) = self.sides_view_mut() else { return };
        view.follow |= view.laid != r;
        if short {
            self.close_sides(TOO_SHORT.into(), true);
        }
    }

    /// The view's keys while it's open. True: the key was the view's.
    /// Ctrl and Alt keys do nothing here (false), so none reaches the map.
    pub fn sides_key(&mut self, key: &Key, ctrl: bool, _shift: bool, alt: bool, now: Instant) -> bool {
        if self.sides_view().is_none() || ctrl || alt {
            return false;
        }
        match key {
            Key::Character(c) if c.eq_ignore_ascii_case(KEY) => self.toggle_sides(now),
            Key::Named(NamedKey::Escape | NamedKey::Backspace) => self.toggle_sides(now),
            // Where the timeline would refuse, say why and stay here.
            Key::Character(c) if c.eq_ignore_ascii_case("t") && self.timeline_refusal().is_some() => {
                let why = self.timeline_refusal().unwrap_or_default();
                self.say(why.into(), true);
            }
            Key::Character(c) if c.eq_ignore_ascii_case("t") => {
                self.take_sides();
                self.toggle_timeline(now);
                // A cut: the timeline's swap starts from a map not drawn.
                self.cover_marks.timeline_swap = None;
            }
            Key::Character(c) if c.eq_ignore_ascii_case("l") => self.say(NO_LINEAGE.into(), false),
            Key::Character(c) if matches!(c.as_str(), "-" | "=" | "+") => self.say(NO_LEVELS.into(), false),
            Key::Character(c) if c == "?" => self.sides_ask(),
            Key::Named(NamedKey::ArrowDown) => self.sides_choose_row(1),
            Key::Named(NamedKey::ArrowUp) => self.sides_choose_row(-1),
            Key::Named(NamedKey::ArrowRight) => self.sides_choose_card(1),
            Key::Named(NamedKey::ArrowLeft) => self.sides_choose_card(-1),
            Key::Named(NamedKey::Home) => self.sides_choose_row(isize::MIN / 2),
            Key::Named(NamedKey::End) => self.sides_choose_row(isize::MAX / 2),
            Key::Named(NamedKey::Enter) => {
                let Some(view) = self.sides_view() else { return true };
                let id = view.card_page().map(|c| c.id.clone()).or_else(|| view.crux().map(|c| c.id.clone())).unwrap_or_else(|| view.data.question.clone());
                self.sides_centre(&id, now);
            }
            _ => {}
        }
        true
    }

    /// `?`: back to the map centred on the chosen crux (the question on
    /// On no crux and No stance), with the map's `?` box open there.
    fn sides_ask(&mut self) {
        let Some(view) = self.sides_view() else { return };
        let id = view.crux().map_or_else(|| view.data.question.clone(), |c| c.id.clone());
        self.take_sides();
        if id != self.focus {
            self.go(&id, Instant::now(), true);
        }
        self.start_ask_box();
    }

    /// ↑ ↓: the row `by` away (the ends stay), its card none, said.
    fn sides_choose_row(&mut self, by: isize) {
        let Some(view) = self.sides_view_mut() else { return };
        let last = view.rows() as isize - 1;
        view.row = (view.row as isize).saturating_add(by).clamp(0, last) as usize;
        view.card = None;
        view.follow = true;
        let said = row_words(&view.data, view.row);
        self.say(said, false);
    }

    /// ← →: the card `by` away in the chosen row; ← from the first is the
    /// crux (none chosen); the last stays.
    fn sides_choose_card(&mut self, by: isize) {
        let Some(view) = self.sides_view_mut() else { return };
        let n = layout::row_cards(&view.data, view.row).len() as isize;
        if n == 0 {
            return self.say("No page on this row yet".into(), false);
        }
        let at = view.card.map_or(-1, |c| c as isize);
        let next = (at + by).clamp(-1, n - 1);
        view.card = (next >= 0).then_some(next as usize);
        view.follow = true;
        let said = match view.card_page() {
            Some(c) => format!("Chosen: {} · Enter makes it the centre", c.title),
            None => row_words(&view.data, view.row),
        };
        self.say(said, false);
    }

    /// The wheel: `lines` notches down (negative up), kept in range.
    pub fn sides_scroll(&mut self, lines: f32) {
        let Some(view) = self.sides_view_mut() else { return };
        view.scroll = (view.scroll + lines * STEP).max(0.0);
        view.follow = false;
        self.sides_layout();
    }

    /// The view's place: the map's, from under the top bar to the machine
    /// panel (or the narrow board); the side pane stays.
    pub(in crate::scene) fn sides_rect(&self) -> Rect {
        let y = self.layout.top.bottom();
        let floor = if self.layout.side.is_some() { self.layout.panel.y } else { self.layout.board.y.min(self.layout.panel.y) };
        Rect::new(self.layout.die.x, y, self.layout.die.w, (floor - y).max(0.0))
    }

    /// What a click chooses at (x, y) (logical): a card (its row and
    /// place) or a row's middle box, in the rows' area.
    fn sides_hit(&mut self, x: f32, y: f32) -> Option<(usize, Option<usize>)> {
        self.sides_layout();
        self.sides_view().and_then(|v| v.hit(x, y))
    }

    /// A click in the view: a card or a row's box is chosen; nothing under
    /// the view is clicked.
    pub(in crate::scene) fn sides_click(&mut self, x: f32, y: f32, _now: Instant) {
        let Some((row, card)) = self.sides_hit(x, y) else { return };
        let Some(view) = self.sides_view_mut() else { return };
        view.row = row;
        view.card = card;
        let said = match view.card_page() {
            Some(c) => format!("Chosen: {} · Enter makes it the centre", c.title),
            None => row_words(&view.data, row),
        };
        self.say(said, false);
    }

    /// Whether the pointer (logical) is on something a click chooses.
    pub(in crate::scene) fn sides_pointing(&self, x: f32, y: f32) -> Option<bool> {
        Some(self.sides_view()?.hit(x, y).is_some())
    }

    /// Whether a click at (x, y) (logical) is on What's running beside the
    /// view: it goes to the board's buttons, as on the map.
    pub(in crate::scene) fn sides_board_click(&self, x: f32, y: f32) -> bool {
        self.sides_view().is_some() && self.layout.board.contains(x, y) && !self.sides_rect().contains(x, y)
    }

    /// A What's running button pressed beside the view: the board's own
    /// work beside it; the rest open something on the map, so the view
    /// goes back first.
    pub(in crate::scene) fn sides_press(&mut self, button: Button, now: Instant) {
        if !matches!(button, Button::BoardFold | Button::Close(_) | Button::Keep(_) | Button::PutBack(_)) {
            self.take_sides();
        }
        self.press(button, now);
    }
}

/// What Just changed says of a row: "Crux 2 · 1 for · 2 against · TITLE",
/// "On no crux · 0 for · 0 against", "No stance · 1 page".
fn row_words(data: &Sides, row: usize) -> String {
    match data.cruxes.get(row) {
        Some(c) => format!("Crux {} · {} · {}", row + 1, layout::side_counts(c.for_.len(), c.against.len()), c.title),
        None if row == data.cruxes.len() => format!("{ON_NO_CRUX} · {}", layout::side_counts(data.loose.for_.len(), data.loose.against.len())),
        None => format!("{NO_STANCE} · {} page{}", data.no_stance.len(), if data.no_stance.len() == 1 { "" } else { "s" }),
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod small_tests;
