//! Page mode (polish 5d, Dec 8 2026): Enter on the centre opens the page in
//! the map's place, in three columns: the map's links as a list on the
//! left, the page's text in the middle at reading width, and the side panel
//! on the right with Properties in the notes' place, then This link and
//! What's running as ever. Esc goes back to the map.
//!
//! Not a `Cover` (`cover.rs`): a view takes every key and click and hides
//! the top bar's controls, while page mode keeps the boxes, writing,
//! Properties, the chat, copy, clicks, the top bar and the banks working.
//! Its key hook (`page_mode_key`) sits in `route_key` just before the
//! map's moving keys, after the boxes, writing, Properties, the chat and
//! the text have had the key, and claims only ↑ ↓, Enter and Esc.
//!
//! The link selection is the map's own (`Scene::selection`), so This link,
//! the banks and the menu aim at it as on the map. The text's rect is new
//! (`text_area`): `layout.notes` stays the side panel's notes place.
//! Layout: `delve_render::page_cols`.

use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::fold::FOLD_ID;
use super::{side_pane, Scene, SidePane};
use crate::gpu::{Gpu, Quad};
use crate::looks::{Plate, PlateState};
use crate::plex::{Bus, Group, Rect, Selection, SIDE_FROM};
use crate::text::Look;
use delve_render::page_cols::{self, PageColumns};

// What moves the centre in page mode (polish 5f).
#[path = "page_mode_centre.rs"]
mod centre;

/// What opening it says on the panel.
const OPENED: &str = "Page mode · Esc closes";
/// The links column's words.
const LOOK_GROUP: Look = Look::data(13.0).bold();
const LOOK_SMALL: Look = Look::data(13.0);
const LOOK_ROW_TITLE: Look = Look::read(14.0).bold();
/// The middle column's top: the kind, the title, the line under it.
const LOOK_KIND: Look = Look::data(13.0);
const LOOK_TITLE: Look = Look::read(30.0).bold();
const LOOK_META: Look = Look::data(13.0);
/// The top bar's mode word.
const LOOK_MODE: Look = Look::data(13.0).bold();

/// The links column: its padding, a row's lines, the gaps.
const PAD: f32 = 16.0;
const ROW_PAD: f32 = 8.0;
const ROW_LINE: f32 = 18.0;
const ROW_GAP: f32 = 6.0;
const GROUP_H: f32 = 24.0;
const GROUP_GAP: f32 = 14.0;
const NONE_H: f32 = 22.0;
/// The mark's room at a row's left.
const MARK_W: f32 = 30.0;
/// The middle column's title: a line's height, and its kind and meta lines;
/// the head's room above them.
const TITLE_LINE: f32 = 38.0;
const META_LINE: f32 = 20.0;
const HEAD_TOP: f32 = 22.0;
/// The title under 1180 px (mock-up A's 20 px), and the strip's chosen link.
const LOOK_TITLE_NARROW: Look = Look::read(20.0).bold();
const TITLE_LINE_NARROW: f32 = 26.0;
const HEAD_TOP_NARROW: f32 = 14.0;
const LOOK_CHOSEN: Look = Look::data(13.0).bold();

/// The links column leaves the text its reading width and margins
/// (`body_column`: `NOTES_MAX_W` and 48 a side).
const _: () = assert!(page_cols::TEXT_READ == super::NOTES_MAX_W + 2.0 * 48.0);

/// The list's groups, in order, with their bus (its words and colour).
const GROUPS: [(Group, Bus); 4] = [(Group::Parents, Bus::Parents), (Group::Jumps, Bus::Jumps), (Group::Children, Bus::Children), (Group::Siblings, Bus::Beside)];

/// Page mode's state: one field on `Scene` (`Option<PageMode>`).
#[derive(Default)]
pub(super) struct PageMode {
    /// The links column and the text column (`page_cols`), as last laid out.
    cols: PageColumns,
    /// The middle column's top (kind, title, line under it): where its
    /// words sit, fixed at the column's top while the text scrolls under
    /// them (the text's place, `text_area`, starts at its foot). Laid out
    /// with the columns and again each frame (`page_head_layout`).
    head: Rect,
    /// The title's lines there, and whether they cut it short (then the
    /// text starts with the whole title, as `title_cut` has it).
    title_lines: Vec<String>,
    title_cut: bool,
    /// The top bar's mode word ("PAGE"), as last drawn.
    word: Rect,
    /// The links column's scroll (logical px) and its most.
    scroll: f32,
    scroll_max: f32,
    /// Scroll the selected link into view on the next frame (a key moved it).
    follow: bool,
    /// The rows drawn last frame: which link, and its hit rect (inside `clip`).
    rows: Vec<(Selection, Rect)>,
    /// The links column's rows drawn last frame: which link, its title's
    /// lines and its label line's words (empty where it has none). Read
    /// by tests.
    #[cfg_attr(not(test), allow(dead_code))]
    words: Vec<(Selection, Vec<String>, String)>,
    /// Where the column's rows draw and hit.
    clip: Rect,
    /// Properties has the keys (Ctrl+I); else the list has them.
    props_keys: bool,
    /// Properties was open before page mode opened (closing leaves it).
    props_before: bool,
    /// Under 1180 px with no side panel: the links strip on top (polish 5e).
    narrow: bool,
    /// Whether the last layout had the side panel's notes place
    /// (`page_props_follow`); None before the first.
    docked: Option<bool>,
    /// Properties' × was clicked: it stays closed for the rest of page
    /// mode (another page doesn't bring it back), until Ctrl+I.
    props_shut: bool,
    /// The centre as last laid out: another one is a new page, and one
    /// that's gone from the library closes page mode (`page_centre_check`).
    centre: String,
    /// Set through the reload after the app's own write (`reload_own_write`).
    own_write: bool,
}

impl Scene {
    /// True while page mode is open (and no view covers it: T and L close
    /// it, and an open debrief has the window until it closes).
    pub fn page_mode_on(&self) -> bool {
        self.page_mode.is_some() && !self.page_covered()
    }

    /// Something has the window in page mode's place: none of its columns
    /// draw or take input.
    fn page_covered(&self) -> bool {
        self.cover_open() || self.debrief_screen_on()
    }

    /// The top bar's PAGE badge rect from the last frame, if in page mode (tests).
    #[cfg(test)]
    pub(crate) fn page_word_rect(&self) -> Option<Rect> {
        self.page_mode.as_ref().filter(|_| !self.page_covered()).map(|p| p.word)
    }

    /// The links column and the text column, while page mode is open.
    pub fn page_columns(&self) -> Option<(Rect, Rect)> {
        self.page_mode.as_ref().filter(|_| !self.page_covered()).map(|p| (p.cols.links, p.cols.text))
    }

    /// The text's place: the middle column under its head in page mode,
    /// else the side panel's notes place. Reading, selection, writing, the
    /// scrollbar cue and the notes' glow all ask here; Properties, the chat
    /// and the panes keep `layout.notes`.
    pub fn text_area(&self) -> Rect {
        match self.page_mode.as_ref().filter(|_| !self.page_covered()) {
            Some(p) => {
                let (col, top) = (p.cols.text, p.head.bottom().max(p.cols.text.y));
                Rect::new(col.x, top, col.w, (col.bottom() - top).max(0.0))
            }
            None => self.layout.notes,
        }
    }

    /// The text's ground: the whole middle column (head and text) in page
    /// mode, else the side panel's notes place.
    pub(super) fn text_ground(&self) -> Rect {
        self.page_columns().map_or(self.layout.notes, |(_, text)| text)
    }

    /// In page mode, whether the head cut the title short (the text then
    /// starts with it whole); None outside page mode (`title_cut` says).
    pub(super) fn page_title_cut(&self) -> Option<bool> {
        self.page_mode.as_ref().filter(|_| !self.page_covered()).map(|p| p.title_cut)
    }

    /// Enter on the centre: the page in the map's place, in any window
    /// (polish 5e). Properties opens in the side panel's notes place (the
    /// list keeps the keys); with no side panel (under 1180 px, or hidden)
    /// it waits for Ctrl+I, which floats it over the text.
    pub fn open_page_mode(&mut self) -> bool {
        let props_before = self.props.is_some();
        self.page_mode = Some(PageMode { props_before, ..PageMode::default() });
        self.selection = super::Selection::Center;
        self.zoom = None;
        self.ripples.clear();
        self.relayout();
        if !props_before && self.props_refusal().is_none() && self.layout.side.is_some() {
            self.props = Some(super::props::PropsPane::from_thought(self.thought()));
        }
        self.notes_scroll = 0.0;
        self.say(OPENED.into(), false);
        true
    }

    /// Takes what opening page mode said off the panel: a debrief has the
    /// window now, and Esc closes that.
    pub(super) fn page_mode_said_goes(&mut self) {
        if self.said.as_ref().is_some_and(|s| s.text == OPENED) {
            self.said = None;
        }
    }

    /// Esc with no link selected: back to the map, as before.
    pub fn close_page_mode(&mut self) {
        let Some(page) = self.page_mode.take() else { return };
        if !page.props_before {
            self.close_properties();
        }
        self.keys_to_map();
        self.relayout();
        self.scroll_notes(0.0);
    }

    /// A view opened in page mode's place (T, L): page mode closes, so
    /// closing the view shows the map. Called after an action, and on
    /// every layout.
    pub fn page_mode_settle(&mut self) {
        if self.page_mode_drop_under_cover() {
            self.relayout();
        }
    }

    /// Drops page mode under an open view. True when it did.
    fn page_mode_drop_under_cover(&mut self) -> bool {
        if self.page_mode.is_none() || !self.cover_open() {
            return false;
        }
        let page = self.page_mode.take().expect("checked");
        if !page.props_before {
            self.close_properties();
        }
        true
    }

    /// `relayout`'s hook: the columns in the die's place, the map's parts
    /// emptied, the side panel's heading one line. Under 1180 px with no
    /// side panel, the links strip and the text in the map's place and the
    /// notes' under it (a side pane keeps the lower part). With the side
    /// panel hidden, or in the page window, the columns in the die's
    /// place. (Under a view, page mode is dropped and the map's layout
    /// stands.)
    pub(super) fn page_mode_layout(&mut self) {
        self.page_mode_drop_under_cover();
        // A new centre starts fresh; a centre that's gone closes page mode.
        if self.page_centre_check() {
            return;
        }
        if self.page_mode.is_some() {
            let narrow = self.layout.side.is_none() && self.layout.size.0 < SIDE_FROM;
            let pane = (self.pane_shows() != side_pane::PaneShows::Notes).then(|| self.side_pane_room().notes_min);
            let cols = if narrow { page_cols::page_strip(&mut self.layout, pane) } else { page_cols::page_columns(&mut self.layout) };
            if let Some(page) = self.page_mode.as_mut() {
                page.cols = cols;
                page.narrow = narrow;
            }
            self.page_props_follow();
        }
        self.page_head_layout();
    }

    /// The side panel's notes place came or went in page mode (a resize
    /// across 1180 px, the side panel hidden or back): Properties page mode
    /// opened goes with it, unless it has the keys (it floats then);
    /// coming back, it opens again. Properties open from before page mode
    /// stays, floating where there's no side panel.
    fn page_props_follow(&mut self) {
        let docked = self.layout.side.is_some();
        // (A typed field not yet saved is never dropped: Esc and × revert
        // it first and say so, so a resize keeps it floating.)
        let dirty = self.props.as_ref().is_some_and(|p| p.any_dirty());
        let open = self.props.is_some();
        let Some(page) = self.page_mode.as_mut() else { return };
        let was = page.docked.replace(docked);
        if was.is_none() || was == Some(docked) {
            return;
        }
        if !docked {
            if !page.props_before && !page.props_keys && !dirty {
                self.props = None;
            }
        } else if open {
            // Floating, it had the keys; docked, it keeps them.
            page.props_keys = true;
        } else if self.page_props_wanted() {
            self.props = Some(super::props::PropsPane::from_thought(self.thought()));
        }
    }

    /// The middle column's head laid out: the kind, the title's lines and
    /// the meta line, fixed at the column's top. The title takes at most
    /// two-fifths of the column (then it ends in "…" and the text starts
    /// with it whole), so the text keeps its room.
    fn page_head_layout(&mut self) {
        let Some((col, narrow)) = self.page_mode.as_ref().map(|p| (p.cols.text, p.narrow)) else { return };
        let (x, w) = self.body_column();
        // (Under 1180 px the title alone, smaller, as mock-up A's strip
        // layout: the kind and the line under it give the text the room.)
        let (look, line, top) = if narrow { (LOOK_TITLE_NARROW, TITLE_LINE_NARROW, HEAD_TOP_NARROW) } else { (LOOK_TITLE, TITLE_LINE, HEAD_TOP) };
        let fixed = if narrow { 8.0 } else { META_LINE + 6.0 + 8.0 + if self.center_parts().is_empty() { 0.0 } else { META_LINE } };
        let most = ((col.h * 0.4 - top - fixed) / line).floor().clamp(1.0, 12.0) as usize;
        let title = self.thought().title.clone();
        let lines = self.text.wrap(&title, self.px(look), w * self.scale, most);
        let cut = lines.last().is_some_and(|l| l.ends_with('…')) && !title.trim_end().ends_with('…');
        let h = fixed + lines.len() as f32 * line;
        if let Some(p) = self.page_mode.as_mut() {
            p.head = Rect::new(x, col.y + top, w, h);
            p.title_lines = lines;
            p.title_cut = cut;
        }
    }

    /// The links in the list's order: PARENTS, JUMPS, CHILDREN, BESIDE IT,
    /// each in the map's order.
    fn page_order(&self) -> Vec<Selection> {
        GROUPS.iter().flat_map(|(g, _)| (0..self.list(*g).len()).map(|i| Selection::Cell(*g, i))).collect()
    }

    /// The key hook, just before the map's moving keys: Enter on the centre
    /// opens page mode; in it, ↑ ↓ choose a link, Enter goes there (staying),
    /// Esc selects none, then closes. Unmodified keys only; the rest fall
    /// through. True when it took the key.
    pub fn page_mode_key(&mut self, key: &Key, plain: bool, now: Instant) -> bool {
        if !plain {
            return false;
        }
        if !self.page_mode_on() {
            // (A video page's centre plays it instead.)
            let enter = matches!(key, Key::Named(NamedKey::Enter)) && self.selection == Selection::Center && self.playable_sheet().is_none();
            return enter && (self.open_page_mode() || true);
        }
        let order = self.page_order();
        let at = order.iter().position(|s| *s == self.selection);
        match key {
            Key::Named(NamedKey::ArrowDown) => {
                let next = at.map_or(0, |i| (i + 1).min(order.len().saturating_sub(1)));
                if let Some(sel) = order.get(next) {
                    self.page_select(*sel);
                }
            }
            Key::Named(NamedKey::ArrowUp) => match at {
                Some(0) | None => self.page_select(Selection::Center),
                Some(i) => self.page_select(order[i - 1]),
            },
            Key::Named(NamedKey::Enter) => match self.selection {
                // A video page's centre plays it, in page mode too (the
                // map's moving keys open the player).
                Selection::Center if self.playable_sheet().is_some() => return false,
                Selection::Center => {}
                Selection::Cell(group, _) if self.fold_selected() => self.unfold(group),
                sel => self.page_go(sel, now),
            },
            Key::Named(NamedKey::Escape) if self.selection != Selection::Center => self.page_select(Selection::Center),
            Key::Named(NamedKey::Escape) => self.close_page_mode(),
            _ => return false,
        }
        true
    }

    /// The link selection moves (no ripple, no glide: a cut).
    fn page_select(&mut self, sel: Selection) {
        self.selection = sel;
        self.glide = None;
        if let Some(page) = self.page_mode.as_mut() {
            page.follow = true;
        }
    }

    /// Goes to a link's page and stays in page mode (no zoom: the map
    /// isn't drawn), with no link selected and the links column at its top
    /// (`page_centre_check`).
    fn page_go(&mut self, sel: Selection, now: Instant) {
        if let Some(id) = self.selected_id(sel) {
            self.go(&id, now, true);
            self.zoom = None;
        }
    }

    /// Ctrl+I in page mode: gives Properties the keys, or gives them back
    /// to the list (it stays open). Opens it first where it was closed.
    /// False outside page mode (Ctrl+I toggles as on the map).
    pub(super) fn page_props_toggle(&mut self) -> bool {
        // (With no side panel, Ctrl+I floats it and closes it, as on the map.)
        if !self.page_mode_on() || self.layout.side.is_none() {
            return false;
        }
        // Another pane holds the side panel's notes place: Properties
        // would take the keys unseen, so say what covers it instead. (A
        // page that can't have Properties says why, below.)
        let refused = self.props.is_none() && self.props_refusal().is_some();
        if let Some(cover) = self.page_props_cover().filter(|_| !refused) {
            self.say(format!("Properties' place has {cover} · close it to use Properties"), true);
            return true;
        }
        // Writing ends first, saved (Properties writes the same file), and
        // Properties takes the keys from it.
        let wrote = self.edit.is_some();
        if wrote && !self.end_edit() {
            return true;
        }
        let opened = self.props.is_none();
        if opened && !self.open_properties() {
            return true;
        }
        if let Some(page) = self.page_mode.as_mut() {
            page.props_keys = opened || wrote || !page.props_keys;
            page.props_shut &= !opened;
        }
        // Keys handed back: HUNCHES, kept aside by its Ctrl+I, comes back.
        if !self.page_mode.as_ref().is_some_and(|p| p.props_keys) {
            self.hunches_back();
        }
        true
    }

    /// What holds the side panel's notes place over Properties in page
    /// mode, in words, or None when the notes place is Properties'.
    fn page_props_cover(&self) -> Option<&'static str> {
        use side_pane::PaneShows as P;
        if self.side_pane_is_open(SidePane::Player) {
            return Some("the player");
        }
        match self.pane_shows() {
            P::Notes => None,
            P::Chat | P::Split => Some("the chat"),
            P::Debrief => Some("the debrief"),
            P::Studio => Some("Studio"),
            P::Settings => Some("Settings"),
            P::Health => Some("HEALTH"),
            P::Files => Some("the files"),
            P::Merge => Some("the merge"),
            P::Guide => Some("the guide"),
            P::Pdf => Some("the PDF reader"),
            P::Rules => Some("Truth rules"),
            P::Web => Some("the web reader"),
        }
    }

    /// Properties' × clicked: in page mode it stays closed for the rest of
    /// page mode (another page doesn't reopen it), until Ctrl+I.
    pub(super) fn page_props_shut(&mut self) {
        let on = self.page_mode_on();
        if let Some(page) = self.page_mode.as_mut().filter(|_| on) {
            page.props_shut = true;
            page.props_keys = false;
        }
    }

    /// A thought page reached in page mode gets Properties back (from a
    /// topic or the root, which refuse it), unless × shut it.
    pub(super) fn page_props_wanted(&self) -> bool {
        self.page_mode_on() && self.layout.side.is_some() && self.props_refusal().is_none() && self.page_mode.as_ref().is_some_and(|p| !p.props_shut)
    }

    /// A press or click on the text in page mode takes the keys back from
    /// Properties (the text or the list has them again).
    pub(super) fn page_text_pressed(&mut self, x: f32, y: f32) {
        let on = self.page_mode_on();
        if let Some(page) = self.page_mode.as_mut().filter(|p| on && p.cols.text.contains(x, y)) {
            page.props_keys = false;
            // A hand-back as Esc's: HUNCHES, kept aside by its Ctrl+I, comes back.
            self.hunches_back();
        }
    }

    /// A press in Properties in page mode (a field, a chip, its ×): writing
    /// ends first, saved, since Properties writes the same file (false when
    /// it couldn't save, and the press stops there). Then Properties takes
    /// the keys, as a press on the text takes them back. True elsewhere.
    pub(super) fn page_props_pressed(&mut self, x: f32, y: f32) -> bool {
        let inside = self.props.as_ref().and_then(|p| p.rect).is_some_and(|r| r.contains(x, y));
        if !inside || !self.props_in_page() {
            return true;
        }
        if self.edit.is_some() && !self.end_edit() {
            return false;
        }
        if let Some(page) = self.page_mode.as_mut() {
            page.props_keys = true;
        }
        true
    }

    /// Esc in Properties in page mode: the keys go back to the list and
    /// Properties stays. False outside page mode, and floating over the
    /// text (Esc closes it, as on the map).
    pub(super) fn page_props_esc(&mut self) -> bool {
        let on = self.page_mode_on() && !self.props_is_floating();
        if let Some(page) = self.page_mode.as_mut().filter(|_| on) {
            page.props_keys = false;
        }
        if on {
            // HUNCHES, kept aside by its Ctrl+I, comes back.
            self.hunches_back();
        }
        on
    }

    /// Properties shows in the side panel's notes place (page mode, a side
    /// panel in the main window or the page window).
    pub(super) fn props_in_page(&self) -> bool {
        self.page_mode_on() && self.layout.side.is_some() && self.props.is_some() && self.pane_shows() == side_pane::PaneShows::Notes && !self.side_pane_is_open(SidePane::Player)
    }

    /// Page mode with the links strip (under 1180 px, no side panel).
    pub(super) fn page_narrow(&self) -> bool {
        self.page_mode.as_ref().is_some_and(|p| p.narrow)
    }

    /// …and has the keys (Ctrl+I gave them).
    pub(super) fn props_page_keys(&self) -> bool {
        self.props_in_page() && self.page_mode.as_ref().is_some_and(|p| p.props_keys)
    }

    /// The bar's PAGE line while the list has the keys.
    pub(super) fn page_hints(&self) -> Option<(&'static str, String)> {
        if !self.page_mode_on() {
            return None;
        }
        let w = self.layout.size.0;
        let words = if w >= 1800.0 {
            "↑↓ choose a link · Enter go there · Tab the text · Space scroll · Esc centre, again closes page mode"
        } else {
            "↑↓ link · Enter go · Tab text · Esc closes"
        };
        Some(("PAGE", words.into()))
    }

    /// A click on the links column: a link selects, the selected one goes
    /// there (as a map cell's click), the fold opens. True when it took it.
    /// A click on the text takes the keys from Properties and goes on to
    /// the text's own click.
    pub(super) fn page_click(&mut self, x: f32, y: f32, now: Instant) -> bool {
        self.page_text_pressed(x, y);
        let Some(page) = self.page_mode.as_ref().filter(|_| !self.page_covered()) else { return false };
        if !page.cols.links.contains(x, y) {
            return false;
        }
        let hit = page.rows.iter().find(|(_, r)| r.contains(x, y)).map(|(s, _)| *s);
        self.keys_to_map();
        if let Some(props) = self.page_mode.as_mut() {
            props.props_keys = false;
        }
        // The list and its link have the keys: HUNCHES kept aside is dropped.
        self.hunches_drop();
        match hit {
            Some(sel @ Selection::Cell(group, _)) if self.fold_at(sel) => {
                self.selection = sel;
                self.unfold(group);
            }
            Some(sel) if sel == self.selection => self.page_go(sel, now),
            Some(sel) => self.page_select(sel),
            None => {}
        }
        true
    }

    /// The wheel over the links column scrolls it.
    pub(super) fn page_wheel(&mut self, x: f32, y: f32, lines: f32) -> bool {
        let on = !self.page_covered();
        let Some(page) = self.page_mode.as_mut().filter(|p| on && p.cols.links.contains(x, y)) else { return false };
        page.scroll = (page.scroll + lines * 48.0).clamp(0.0, page.scroll_max);
        true
    }

    /// The hand over a link in the column.
    pub(super) fn page_pointing(&self, x: f32, y: f32) -> Option<bool> {
        let page = self.page_mode.as_ref().filter(|_| !self.page_covered())?;
        page.cols.links.contains(x, y).then(|| page.rows.iter().any(|(_, r)| r.contains(x, y)))
    }

    /// The room the top bar keeps for the mode word (0 outside page mode),
    /// so the depth line before it is cut short first.
    pub(super) fn page_word_room(&mut self) -> f32 {
        if !self.page_mode_on() {
            return 0.0;
        }
        self.text.measure(&self.label("PAGE"), self.px(LOOK_MODE)) / self.scale + 16.0 + 18.0
    }

    /// The top bar's mode word ("PAGE"), after the depth line, as mock-up A
    /// ("DELVE · 3 levels in · Backspace back to … · PAGE").
    pub(super) fn page_top_word(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, x: f32, cy: f32) {
        if !self.page_mode_on() {
            return;
        }
        let t = self.theme.clone();
        let word = self.text(gpu, &self.label("PAGE"), LOOK_MODE);
        let r = Rect::new(x, cy - word.h / 2.0 - 2.0, word.w + 16.0, word.h + 4.0);
        quads.extend(self.look().edge(&self.ctx(), r, 4.0 * self.scale, 1.0, t.selected, 1.0));
        self.put(quads, &word, r.x + 8.0, cy - word.h / 2.0, t.selected, 1.0);
        if let Some(p) = self.page_mode.as_mut() {
            p.word = r;
        }
    }

    /// The side panel's notes place in page mode: Properties (full height),
    /// or why the page can't have it, or (× shut it) the key that opens it.
    /// Outside page mode, the notes.
    pub(super) fn notes_place_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        if !self.page_mode_on() {
            return self.notes_quads(gpu);
        }
        let area = self.layout.notes;
        let mut quads = self.look().notes(&self.ctx(), area);
        let glass = self.look().notes_glass(area);
        let shut = || self.actions.key_for("core.toggle_properties").map(|k| format!("{k} opens Properties"));
        if self.props.is_some() {
            quads.extend(self.props_place_quads(gpu, glass.inset(6.0)));
        } else if let Some(why) = self.props_refusal().or_else(shut) {
            let t = self.theme.clone();
            let lines = self.text.wrap(&why, self.px(LOOK_SMALL), (glass.w - 40.0) * self.scale, 6);
            let mut y = glass.y + 16.0;
            for line in lines {
                let shown = self.text(gpu, &line, LOOK_SMALL);
                self.put(&mut quads, &shown, glass.x + 20.0, y, t.ink2, 1.0);
                y += shown.h + 4.0;
            }
        }
        quads
    }

    /// Page mode in the map's place: the ground, the links column and the
    /// middle text. None outside page mode (the map draws).
    pub(super) fn page_mode_quads(&mut self, gpu: &Gpu) -> Option<Vec<Quad>> {
        if !self.page_mode_on() {
            return None;
        }
        let die = self.layout.die;
        let mut quads = self.look().die_ground(&self.ctx(), die, None);
        quads.extend(self.page_links_quads(gpu));
        // The middle column's head, laid out first: the text's place starts
        // under it, and it's drawn over the text's ground.
        self.page_head_layout();
        let head = self.page_head_quads(gpu);
        quads.extend(self.notes_quads(gpu));
        let glass = self.look().notes_glass(self.text_ground());
        let s = self.scale;
        let (cx, cy, cw, ch) = ((glass.x * s).round(), (glass.y * s).round(), (glass.w * s).round(), (glass.h * s).round());
        quads.extend(head.into_iter().map(|q| q.clipped(cx, cy, cw, ch)));
        Some(quads)
    }

    /// The middle column's head: the kind, the title (`page_head_layout`)
    /// and the line under it (when, the label, the sources: the hub's own
    /// line), fixed at the column's top while the text scrolls under it.
    fn page_head_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let t = self.theme.clone();
        let Some((head, lines, narrow)) = self.page_mode.as_ref().map(|p| (p.head, p.title_lines.clone(), p.narrow)) else { return Vec::new() };
        let (x, w) = (head.x, head.w);
        let page = self.thought().clone();
        let (kind, _) = super::draw::kind_of(&page);
        let parts = self.center_parts();
        let mut y = head.y;
        let mut quads = Vec::new();
        if !narrow {
            let kind = self.text(gpu, &self.label(kind), LOOK_KIND);
            self.put(&mut quads, &kind, x, y, t.dim, 1.0);
            y += META_LINE + 6.0;
        }
        let (look, line_h) = if narrow { (LOOK_TITLE_NARROW, TITLE_LINE_NARROW) } else { (LOOK_TITLE, TITLE_LINE) };
        for line in &lines {
            let shown = self.text(gpu, line, look);
            self.put(&mut quads, &shown, x, y, t.ink_bright, 1.0);
            y += line_h;
        }
        if narrow {
            return quads;
        }
        y += 8.0;
        let mut mx = x;
        for (word, colour) in parts {
            let shown = self.text(gpu, &word, LOOK_META);
            if mx + shown.w > x + w {
                break;
            }
            self.put(&mut quads, &shown, mx, y, colour, 1.0);
            mx += shown.w + 14.0;
        }
        quads
    }

    /// The links column: the breadcrumb, then each group's heading and its
    /// links drawn as the map's cells are (kind line, title on two lines,
    /// the label in the map key's trace form and the sources the link
    /// cites), or its empty line. Clipped
    /// to the column; the selected link is kept in view.
    fn page_links_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let Some((cols, narrow)) = self.page_mode.as_ref().map(|p| (p.cols, p.narrow)) else { return Vec::new() };
        if narrow {
            return self.page_strip_quads(gpu, cols.links);
        }
        let t = self.theme.clone();
        let s = self.scale;
        let col = cols.links;
        let clip = col.inset(1.0);
        let mut quads = vec![];
        self.solid(&mut quads, Rect::new(col.right() - 1.0, col.y, 1.0, col.h), t.rule, 1.0);
        let inner_w = col.w - PAD * 2.0;
        // Lay out first (content y from the column's top), to scroll.
        let crumb: Vec<String> = self.path.iter().map(|id| self.graph.get(id).map_or(id.clone(), |p| p.title.clone())).collect();
        let crumb = crumb.join(" › ");
        let mut y = PAD;
        let crumb_y = y;
        y += ROW_LINE + 12.0;
        enum Item {
            Head(Group, Bus, usize, f32),
            None(String, f32),
            Row(Selection, f32, f32, Vec<String>),
        }
        let mut items = Vec::new();
        for (group, bus) in GROUPS {
            let n = self.list(group).len();
            items.push(Item::Head(group, bus, n, y));
            y += GROUP_H;
            if n == 0 {
                items.push(Item::None(self.empty_words(group), y));
                y += NONE_H;
            }
            for i in 0..n {
                let title = self.page_link_title(group, i);
                let lines = self.text.wrap(&title, self.px(LOOK_ROW_TITLE), (inner_w - MARK_W - ROW_PAD * 2.0) * s, 2);
                let h = ROW_PAD * 2.0 + ROW_LINE * (2 + lines.len()) as f32;
                items.push(Item::Row(Selection::Cell(group, i), y, h, lines));
                y += h + ROW_GAP;
            }
            y += GROUP_GAP;
        }
        let content_h = y;
        let scroll = {
            let page = self.page_mode.as_mut().expect("on");
            page.scroll_max = (content_h - clip.h).max(0.0);
            if std::mem::take(&mut page.follow) {
                if let Some((top, h)) = items.iter().find_map(|it| match it {
                    Item::Row(sel, y, h, _) if *sel == self.selection => Some((*y, *h)),
                    _ => None,
                }) {
                    if top - 8.0 < page.scroll {
                        page.scroll = top - 8.0;
                    } else if top + h + 8.0 > page.scroll + clip.h {
                        page.scroll = top + h + 8.0 - clip.h;
                    }
                }
                if self.selection == Selection::Center {
                    page.scroll = 0.0;
                }
            }
            page.scroll = page.scroll.clamp(0.0, page.scroll_max);
            page.scroll
        };
        let at = |y: f32| col.y + y - scroll;
        let (shown, _) = self.fitted(gpu, &crumb, LOOK_SMALL, inner_w);
        self.put(&mut quads, &shown, col.x + PAD, at(crumb_y), t.ink2, 1.0);
        let (mut rows, mut words) = (Vec::new(), Vec::new());
        for item in items {
            match item {
                Item::Head(group, bus, n, y) => {
                    let metal = super::draw::group_metal(&t, group);
                    self.solid(&mut quads, Rect::new(col.x + PAD, at(y) + 8.0, 22.0, 3.0), metal, 1.0);
                    let word = self.text(gpu, &self.label(super::draw::bus_word(bus)), LOOK_GROUP);
                    self.put(&mut quads, &word, col.x + PAD + 30.0, at(y), t.ink, 1.0);
                    let count = self.text(gpu, &n.to_string(), LOOK_SMALL);
                    self.put(&mut quads, &count, col.x + PAD + 38.0 + word.w, at(y), t.dim, 1.0);
                }
                Item::None(words, y) => {
                    let (shown, _) = self.fitted(gpu, &words, LOOK_SMALL, inner_w);
                    self.put(&mut quads, &shown, col.x + PAD, at(y), t.dim, 1.0);
                }
                Item::Row(sel, y, h, lines) => {
                    let r = Rect::new(col.x + PAD, at(y), inner_w, h);
                    if r.bottom() < clip.y || r.y > clip.bottom() {
                        continue;
                    }
                    let (row, label) = self.page_row_quads(gpu, sel, r, &lines);
                    quads.extend(row);
                    let hit = Rect::new(r.x, r.y.max(clip.y), r.w, (r.bottom().min(clip.bottom()) - r.y.max(clip.y)).max(0.0));
                    if hit.h > 0.0 {
                        rows.push((sel, hit));
                        words.push((sel, lines, label));
                    }
                }
            }
        }
        let (x0, y0, w0, h0) = ((clip.x * s).round(), (clip.y * s).round(), (clip.w * s).round(), (clip.h * s).round());
        let quads = quads.into_iter().map(|q| q.clipped(x0, y0, w0, h0)).collect();
        if let Some(page) = self.page_mode.as_mut() {
            page.rows = rows;
            page.words = words;
            page.clip = clip;
        }
        quads
    }

    /// A link's title as the list shows it (the fold of agent pages, in words).
    fn page_link_title(&self, group: Group, index: usize) -> String {
        let id = self.list(group).get(index).map_or(String::new(), |n| n.id.clone());
        if id == FOLD_ID {
            format!("{} agent pages, not accepted yet", self.fold.count(group))
        } else {
            self.graph.get(&id).map_or(id.clone(), |p| p.title.clone())
        }
    }

    /// Under 1180 px (polish 5e): the links as one line, mock-up A's strip
    /// ("PARENTS Five Eyes · BESIDE IT 3 · ↑↓"). Each group with links: its
    /// word, then its count, or the chosen link's title in a chosen cell's
    /// colours, cut to fit; then the keys. A click on a group's word
    /// chooses its first link (or the chosen one), on the chosen title goes
    /// there (`page_click`).
    fn page_strip_quads(&mut self, gpu: &Gpu, strip: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let s = self.scale;
        let mut quads = Vec::new();
        self.solid(&mut quads, strip, t.die_fill, 1.0);
        self.solid(&mut quads, Rect::new(strip.x, strip.bottom() - 1.0, strip.w, 1.0), t.rule, 1.0);
        let cy = strip.y + strip.h / 2.0;
        let groups: Vec<(Group, Bus, usize)> = GROUPS.iter().map(|(g, b)| (*g, *b, self.list(*g).len())).filter(|(_, _, n)| *n > 0).collect();
        // What each group takes unchosen (its word and count) and the
        // keys at the end: the chosen title gets what they leave.
        let widths: Vec<f32> = groups.iter().map(|(_, bus, n)| self.measure_logical(&self.label(super::draw::bus_word(*bus)), LOOK_GROUP) + 8.0 + self.measure_logical(&n.to_string(), LOOK_SMALL) + 24.0).collect();
        let keys = self.text(gpu, "↑↓", LOOK_SMALL);
        let mut x = strip.x + PAD;
        let mut rows = Vec::new();
        for (i, (group, bus, n)) in groups.iter().enumerate() {
            if i > 0 {
                let dot = self.text(gpu, "·", LOOK_SMALL);
                self.put(&mut quads, &dot, x + 6.0, cy - dot.h / 2.0, t.dim, 1.0);
                x += 24.0;
            }
            let chosen = match self.selection {
                sel @ Selection::Cell(g, _) if g == *group => Some(sel),
                _ => None,
            };
            let word = self.text(gpu, &self.label(super::draw::bus_word(*bus)), LOOK_GROUP);
            // (A click on the word chooses the group's first link; none
            // where that's chosen already, or the click would go there.)
            let first = Selection::Cell(*group, 0);
            if self.selection != first {
                rows.push((first, Rect::new(x, strip.y, word.w, strip.h)));
            }
            self.put(&mut quads, &word, x, cy - word.h / 2.0, t.ink, 1.0);
            x += word.w + 8.0;
            let Some(sel @ Selection::Cell(_, index)) = chosen else {
                let count = self.text(gpu, &n.to_string(), LOOK_SMALL);
                self.put(&mut quads, &count, x, cy - count.h / 2.0, t.dim, 1.0);
                x += count.w;
                continue;
            };
            let rest: f32 = widths[i + 1..].iter().sum::<f32>() + keys.w + 24.0;
            let room = (strip.right() - PAD - x - rest - 12.0).max(48.0);
            let title = self.page_link_title(*group, index);
            let (shown, _) = self.fitted(gpu, &title, LOOK_CHOSEN, room);
            let proposed = self.list(*group).get(index).and_then(|n| self.graph.get(&n.id)).is_some_and(|p| p.proposed);
            let inks = self.look().plate_inks(&t, PlateState { selected: true, hovered: false, ringed: true, proposed });
            let chip = Rect::new(x, cy - shown.h / 2.0 - 3.0, shown.w + 12.0, shown.h + 6.0);
            self.solid(&mut quads, chip, inks.fill, 1.0);
            // (Ringed as the links column's chosen row is.)
            quads.extend(self.look().edge(&self.ctx(), chip, 4.0 * s, 2.0, t.focus, 1.0));
            self.put(&mut quads, &shown, x + 6.0, cy - shown.h / 2.0, inks.ink, 1.0);
            rows.push((sel, chip));
            x += chip.w;
        }
        let keys_x = if groups.is_empty() { x } else { x + 24.0 };
        if groups.is_empty() {
            let none = self.text(gpu, "No links", LOOK_SMALL);
            self.put(&mut quads, &none, x, cy - none.h / 2.0, t.dim, 1.0);
        } else {
            let dot = self.text(gpu, "·", LOOK_SMALL);
            self.put(&mut quads, &dot, x + 6.0, cy - dot.h / 2.0, t.dim, 1.0);
            self.put(&mut quads, &keys, keys_x, cy - keys.h / 2.0, t.dim, 1.0);
        }
        let clip = strip;
        let (x0, y0, w0, h0) = ((clip.x * s).round(), (clip.y * s).round(), (clip.w * s).round(), (clip.h * s).round());
        let quads = quads.into_iter().map(|q| q.clipped(x0, y0, w0, h0)).collect();
        let rows = rows.into_iter().filter(|(_, r)| r.right() <= clip.right()).collect();
        if let Some(page) = self.page_mode.as_mut() {
            // (`follow` stays for the links column, after a widening.)
            page.rows = rows;
            page.words.clear();
            page.clip = clip;
        }
        quads
    }

    /// A group's empty line, with the key that adds one.
    fn empty_words(&self, group: Group) -> String {
        let key = |id: &str| self.actions.key_for(id).map(|k| format!(" · {k}"));
        match group {
            Group::Parents => format!("No parents{}", key("core.add_parent").map_or(String::new(), |k| format!("{k} add parent"))),
            Group::Jumps => format!("No jumps{}", key("core.add_jump").map_or(String::new(), |k| format!("{k} add jump"))),
            Group::Children => format!("No children{}", key("core.add_child").map_or(String::new(), |k| format!("{k} add child"))),
            Group::Siblings => "Nothing beside it".into(),
        }
    }

    /// One link as its map cell draws it: its plate (selected as a
    /// selected cell), its mark, the kind line, the title (two lines, then
    /// "…") and the link's label in the map key's trace form, then the
    /// sources it cites. Also the label line's words, as drawn (empty
    /// where there's none).
    fn page_row_quads(&mut self, gpu: &Gpu, sel: Selection, r: Rect, lines: &[String]) -> (Vec<Quad>, String) {
        let Selection::Cell(group, index) = sel else { return (Vec::new(), String::new()) };
        let Some(n) = self.list(group).get(index).cloned() else { return (Vec::new(), String::new()) };
        let t = self.theme.clone();
        let look = self.look();
        let c = self.ctx();
        let selected = self.selection == sel;
        let page = self.graph.get(&n.id).cloned();
        let fold = n.id == FOLD_ID;
        let (kind, outline) = page.as_ref().map_or(("AGENT PAGES", crate::looks::Outline::Plain), super::draw::kind_of);
        let inks = look.plate_inks(&t, PlateState { selected, hovered: false, ringed: selected, proposed: page.as_ref().is_some_and(|p| p.proposed) });
        let dashed = page.as_ref().is_some_and(|p| !self.in_lens(p));
        let mut quads = look.plate(&c, Plate { rect: r, outline, fill: inks.fill, edge: inks.edge, width: inks.width, dashed });
        if selected {
            quads.extend(look.edge(&c, r.inset(-2.0), 6.0 * self.scale, 2.0, t.focus, 1.0));
        }
        let mini = if fold { crate::looks::Mini { parents: 0, children: 0, jumps: 0, siblings: 0, root: false } } else { self.mini(&n.id) };
        quads.extend(look.mark(&c, Rect::new(r.x + 8.0, r.y + ROW_PAD + 2.0, 18.0, 18.0), mini, selected));
        let x = r.x + MARK_W;
        let room = r.w - MARK_W - ROW_PAD;
        let lower = |w: &str| if look.label_words().sentence { crate::looks::lower_case(w) } else { w.to_lowercase() };
        let mut kind_line = lower(kind);
        if let Some(counts) = super::legs::count_words(mini.children, mini.jumps) {
            kind_line = format!("{kind_line} · {counts}");
        }
        let (kind_shown, _) = self.fitted(gpu, &kind_line, LOOK_SMALL, room);
        let mut y = r.y + ROW_PAD;
        self.put(&mut quads, &kind_shown, x, y, inks.ink2, 1.0);
        y += ROW_LINE;
        for line in lines {
            let shown = self.text(gpu, line, LOOK_ROW_TITLE);
            self.put(&mut quads, &shown, x, y, inks.ink, 1.0);
            y += ROW_LINE;
        }
        let mut drawn = String::new();
        if group != Group::Siblings && !fold {
            let (trace, words) = super::draw::trace_of(&n);
            let metal = super::draw::group_metal(&t, group);
            let ty = y + ROW_LINE / 2.0;
            quads.extend(look.trace(&c, [x, ty], [x + 28.0, ty], trace, row_ink(metal, inks, 3.0)));
            let ink = if n.label_by_agent { t.agent } else { super::draw::label_ink(&t, n.label) };
            let ink = if n.label == crate::graph::Label::None { inks.ink2 } else { row_ink(ink, inks, 4.5) };
            // The sources it cites after the label ("DISPUTED · sources
            // 1–4"; a documented link drops its count for them, "DOCUMENTED ·
            // sources 1 and 2"). Where the row is too narrow for both, the
            // sources go first and the label's own words stay, a documented
            // link's count with them ("DOCUMENTED · 2 SOURCES").
            let cited = crate::wording::cited_words(&n.cites, n.cites_here);
            let label = if matches!(trace, crate::looks::Trace::Documented(_)) { "DOCUMENTED".to_string() } else { words[0].clone() };
            let both = (!cited.is_empty()).then(|| format!("{label} · {cited}"));
            let words = both.into_iter().chain(words).find(|w| self.measure_logical(w, LOOK_SMALL) <= room - 36.0).unwrap_or_default();
            let shown = self.text(gpu, &words, LOOK_SMALL);
            self.put(&mut quads, &shown, x + 36.0, y + 1.0, ink, 1.0);
            drawn = words;
        }
        (quads, drawn)
    }
}

#[cfg(feature = "shot-harness")]
impl Scene {
    /// Shots (`--page-mode none|N|last|props|text|write|find:WORDS`): page mode open on
    /// the centre with no link selected, link N (in the list's order, from
    /// 0) or the last one selected, Properties holding the keys (Ctrl+I), the text holding
    /// them with its first link outlined (Tab, →), writing (Ctrl+E), or
    /// moved by Find (`shot_page_find`).
    /// Frames lay the columns and the text out first.
    pub fn shot_page_mode(&mut self, gpu: &Gpu, what: &str, now: Instant) -> Result<(), String> {
        self.frame(gpu, now);
        // (Over a debrief it's the Page view, as V opens it.)
        if self.debrief_screen_on() {
            self.debrief_view(true);
        } else {
            self.open_page_mode();
        }
        self.frame(gpu, now);
        match what {
            "none" => {}
            // (Ctrl+I: the keys to Properties in the side panel, or, with
            // none, Properties floating over the text.)
            "props" => {
                if self.props_refusal().is_some() {
                    return Err(format!("--page-mode props: \"{}\" has no Properties", self.thought().title));
                }
                self.toggle_properties();
            }
            // (A page with no [[links]]: its first source outlined.)
            "text" => self.shot_notes_keys("link", now).or_else(|_| self.shot_notes_keys("source", now))?,
            "last" => {
                let sel = *self.page_order().last().ok_or(format!("--page-mode last: \"{}\" has no links", self.thought().title))?;
                self.page_select(sel);
            }
            "write" => {
                self.start_edit();
                if self.edit.is_none() {
                    return Err(format!("--page-mode write: \"{}\" can't be written here", self.thought().title));
                }
            }
            find if find.starts_with("find:") => self.shot_page_find(gpu, &find["find:".len()..], now)?,
            n => {
                let at: usize = n.parse().map_err(|_| format!("--page-mode takes none, a link's number, props, text, write or find:WORDS, not '{n}'"))?;
                let sel = *self.page_order().get(at).ok_or(format!("--page-mode {at}: \"{}\" has fewer links", self.thought().title))?;
                self.page_select(sel);
            }
        }
        Ok(())
    }
}

/// A row's label colour (its words, or its trace's mark) where it reads on
/// the row's plate (`need`: 4.5 for words, 3 for marks), else the row's
/// ink: a chosen row's fill can be as bright as the label's colour.
fn row_ink(colour: crate::theme::Rgb, inks: crate::looks::PlateInks, need: f32) -> crate::theme::Rgb {
    if crate::theme::contrast(colour, inks.fill) >= need {
        colour
    } else {
        inks.ink
    }
}

/// The words and marks page mode draws, in `t`: (what, ratio, needed).
/// Words 4.5:1, marks 3:1. (Held by a test, both palettes.)
#[cfg(test)]
pub fn contrasts(t: &crate::theme::Theme) -> Vec<(String, f32, f32)> {
    use crate::theme::contrast;
    let mut out = Vec::new();
    let mut words = |what: &str, fg, bg| out.push((format!("words: {what}"), contrast(fg, bg), 4.5));
    // The links column, on the die.
    for (ground, name) in [(t.die, "die"), (t.die_fill, "die fill")] {
        words(&format!("crumb on {name}"), t.ink2, ground);
        words(&format!("group word on {name}"), t.ink, ground);
        words(&format!("count, empty line on {name}"), t.dim, ground);
    }
    // A link's row, on its plate as the map's cell is.
    let look = crate::looks::built(t.look).expect("a built look");
    let states = [(false, false), (true, false), (false, true)];
    for (selected, proposed) in states {
        let inks = look.plate_inks(t, PlateState { selected, hovered: false, ringed: selected, proposed });
        let n = format!("{}{}row", if selected { "chosen " } else { "" }, if proposed { "agent's " } else { "" });
        words(&format!("{n} title"), inks.ink, inks.fill);
        words(&format!("{n} kind line"), inks.ink2, inks.fill);
        // (As `page_row_quads` draws them: the row's ink where the label's
        // colour doesn't read on its plate.)
        for (fg, label) in [(t.label_documented, "DOCUMENTED"), (t.label_disputed, "DISPUTED"), (t.label_false, "FALSE"), (t.agent, "agent's label")] {
            words(&format!("{n} {label}"), row_ink(fg, inks, 4.5), inks.fill);
        }
    }
    // The middle column's head, the side panel's words and the top bar's
    // mode word, on the bench.
    let bench = [(t.dim, "kind"), (t.ink_bright, "title"), (t.fg_dim, "meta"), (t.accent_bright, "meta accent"), (t.fg, "meta by"), (t.label_disputed, "meta DISPUTED"), (t.ink2, "side panel's why"), (t.selected, "PAGE")];
    for (fg, what) in bench {
        words(&format!("{what} on the bench"), fg, t.bench);
    }
    let mut marks = |what: &str, fg, bg| out.push((format!("mark: {what}"), contrast(fg, bg), 3.0));
    for (fg, group) in [(t.bus_parents, "parents"), (t.bus_jumps, "jumps"), (t.bus_children, "children"), (t.bus_beside, "beside")] {
        marks(&format!("{group} group mark on the die"), fg, t.die);
        // A row's trace, in its group's colour on its plate (or the row's
        // ink, as `page_row_quads` draws it).
        for (selected, proposed) in states {
            let inks = look.plate_inks(t, PlateState { selected, hovered: false, ringed: selected, proposed });
            marks(&format!("{group} trace on a row (chosen {selected}, agent's {proposed})"), row_ink(fg, inks, 3.0), inks.fill);
        }
    }
    marks("chosen row's edge", t.focus, t.die);
    marks("PAGE's box", t.selected, t.bench);
    out
}

/// Tests' windows on page mode, and on state that's private to `scene`.
#[cfg(test)]
impl Scene {
    /// The links column's rows drawn last frame, in list order: which
    /// link, and its hit rect.
    pub fn page_link_rows(&self) -> Vec<(Selection, Rect)> {
        self.page_mode.as_ref().map_or(Vec::new(), |p| p.rows.clone())
    }

    /// The links column's rows drawn last frame, in list order: which
    /// link, its title's lines and its label line's words.
    pub fn page_row_words(&self) -> Vec<(Selection, Vec<String>, String)> {
        self.page_mode.as_ref().map_or(Vec::new(), |p| p.words.clone())
    }

    /// The links column's clip (rows draw and hit only inside it).
    pub fn page_links_clip(&self) -> Option<Rect> {
        self.page_mode.as_ref().map(|p| p.clip)
    }

    pub fn test_body_column(&self) -> (f32, f32) {
        self.body_column()
    }

    /// Where each piece of the text sits now (logical px), whole or not.
    pub fn test_piece_rects(&self) -> Vec<Rect> {
        let (x, top) = (self.body_column().0, self.text_top());
        self.notes.as_ref().map_or(Vec::new(), |n| n.pieces.iter().map(|p| Rect::new(x + p.x, top + p.y, p.shown.w, p.shown.h)).collect())
    }

    /// The links in the text drawn last frame: where, and the URL or page.
    pub fn test_url_hits(&self) -> Vec<(Rect, String)> {
        use super::text_select::LinkTarget;
        self.note_links.hits.iter().map(|(r, t)| match t {
            LinkTarget::Url(u) | LinkTarget::Page(u) | LinkTarget::File(u) | LinkTarget::DebriefFix { id: u, .. } => (*r, u.clone()),
            LinkTarget::PdfCite(c) => (*r, format!("pdf:{}:{}", c.pdf, c.display_label())),
            LinkTarget::SourceLink(l) => (*r, l.copy.as_ref().map_or(format!("web:{}", l.link), |name| format!("copy:{name}"))),
        }).collect()
    }

    pub fn test_props_rect(&self) -> Option<Rect> {
        self.props.as_ref().and_then(|p| p.rect)
    }

    /// Properties' × as last drawn.
    pub fn test_props_close(&self) -> Option<Rect> {
        self.props.as_ref().and_then(|p| p.hits.iter().find(|(_, h)| matches!(h, super::props::PropsHit::Close)).map(|(r, _)| *r))
    }

    /// Properties' last row's "+ Add" as last drawn.
    pub fn test_props_add(&self) -> Option<Rect> {
        self.props.as_ref().and_then(|p| p.hits.iter().find(|(_, h)| matches!(h, super::props::PropsHit::AddSource)).map(|(r, _)| *r))
    }

    /// Properties' Where field as last drawn.
    pub fn test_props_where(&self) -> Option<Rect> {
        self.props.as_ref().and_then(|p| p.input_hits.iter().find(|(f, _)| *f == super::props::PropsField::Where).map(|(_, g)| g.rect))
    }

    /// What Properties' Where field holds.
    pub fn test_props_where_text(&mut self) -> Option<String> {
        self.props.as_mut().and_then(|p| p.input_mut(super::props::PropsField::Where)).map(|i| i.as_str().to_string())
    }

    /// Properties' Kind chips as last drawn.
    pub fn test_props_kind_chips(&self) -> Vec<Rect> {
        self.props.as_ref().map_or(Vec::new(), |p| p.hits.iter().filter(|(_, h)| matches!(h, super::props::PropsHit::Kind(_))).map(|(r, _)| *r).collect())
    }

    /// The middle column's top (kind, title, meta line), as last drawn.
    pub fn test_page_head(&self) -> Option<Rect> {
        self.page_mode.as_ref().map(|p| p.head)
    }

    /// The top bar's PAGE word, as last drawn.
    pub fn test_page_word(&self) -> Option<Rect> {
        self.page_mode.as_ref().map(|p| p.word)
    }

    /// The top bar's depth line ("2 levels in · Backspace back to …"),
    /// where it's a button.
    pub fn test_depth_line(&self) -> Option<Rect> {
        self.buttons.iter().find(|(_, b)| matches!(b, super::Button::Out)).map(|(r, _)| *r)
    }

    /// The writing frame (Ctrl+E).
    pub fn test_edit_frame(&self) -> Rect {
        self.edit_frame()
    }

    /// The outlined link or source in the text (Tab, ← →), where it shows.
    pub fn test_outlined(&self) -> Option<Rect> {
        let (x, top) = (self.body_column().0, self.text_top());
        self.notes_target().map(|t| t.bounds()).map(|r| Rect::new(x + r.x, top + r.y, r.w, r.h))
    }

    pub fn test_ripple_on(&self) -> bool {
        self.ripple_on(crate::clock::now())
    }

    pub fn test_tip(&self) -> Option<String> {
        self.tip_shown.as_ref().map(|(_, s)| s.clone())
    }

    pub fn test_mode_hints(&self) -> Option<(&'static str, String)> {
        self.mode_hints()
    }

    /// The last frame's pieces of text that contain `words`.
    pub fn test_drawn_with(&self, words: &str) -> Vec<String> {
        self.made.put.borrow().iter().filter(|m| m.contains(words)).cloned().collect()
    }
}
