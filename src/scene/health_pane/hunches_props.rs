//! HEALTH › HUNCHES' Ctrl+I (step 7.7b, part 3b): Properties on the
//! chosen hunch page, with Settles focused for dictation, and back to the
//! row when Properties closes.
//!
//! - **Ctrl+I on a hunch page's row** keeps HEALTH aside, taken out whole
//!   (its screen, chosen rows, folds, the report), and opens Properties on
//!   that page. Properties writes what it writes today; nothing new is
//!   saved.
//! - **When Properties closes** (Esc, Ctrl+I, its ×: `close_properties`
//!   calls `hunches_back`) HEALTH comes back, refreshed as after any write
//!   (`health_refresh`: the hunches read again, the duplicates not), on
//!   that page's row with the map on it. It comes back only when the map
//!   is still on that page and nothing else has the notes' place: writing,
//!   another pane, or a view in the map's place. Otherwise it's dropped
//!   and HEALTH stays closed.
//! - **A pane opening in the notes' place**, or writing, drops it
//!   (`hunches_drop`), before it closes Properties.
//! - **Page mode with a side panel** keeps Properties beside the text,
//!   where Esc and Ctrl+I hand its keys back to the page's list instead of
//!   closing it: Ctrl+I there keeps HEALTH aside the same way, gives
//!   Properties the keys on Settles (`hunches_settle_in_page`), and the
//!   hand-back brings HUNCHES back on the row.
//! - **Ctrl+I on a refused idea or a section's title** says why and opens
//!   nothing; HEALTH stays on the row.

use std::time::Instant;

use super::hunches::Source;
use super::{Pane, Row, Scene, Screen, Selection};
use crate::scene::caps::key_spec_from_winit;
use crate::scene::props::PropsField;
use crate::scene::side_pane::{PaneShows, SidePane};
use delve::actions::ActionScope;
use winit::keyboard::Key;

/// `Scene::hunches`: where HUNCHES reads from, and the pane kept aside
/// while Ctrl+I's Properties is open.
pub struct Hunches {
    pub source: Source,
    pub(in crate::scene) kept: Option<Kept>,
}

impl Hunches {
    pub fn new(source: Source) -> Hunches {
        Hunches { source, kept: None }
    }
}

/// HEALTH, taken out whole, and the hunch page Properties opened on.
pub(in crate::scene) struct Kept {
    pub(in crate::scene) pane: Pane,
    pub(in crate::scene) page: String,
}

/// The key that opens Properties (Ctrl+I unless the keymap moved it).
const PROPS: &str = "core.toggle_properties";

impl Scene {
    /// Whether `key` is Properties' key on the map (Ctrl+I by default).
    pub(super) fn is_props_key(&self, key: &Key, ctrl: bool, shift: bool, alt: bool) -> bool {
        key_spec_from_winit(key, ctrl, shift, alt).is_some_and(|spec| self.actions.resolve(ActionScope::Map, &spec) == Some(PROPS))
    }

    /// Properties' key as the bar and the lines name it.
    fn props_key_name(&self) -> String {
        self.actions.key_for(PROPS).unwrap_or("Ctrl+I").to_string()
    }

    /// Ctrl+I on HUNCHES: Properties on the chosen hunch page, Settles
    /// focused, HEALTH kept aside; elsewhere, why not.
    pub(super) fn hunches_settle(&mut self, now: Instant) {
        let k = self.props_key_name();
        let page = match self.health_row() {
            Some(Row::Hunch(i)) => self.health.as_ref().and_then(|p| p.hunches.data.pages.get(i)).map(|p| p.id.clone()),
            Some(Row::Refusal(_)) => return self.say(format!("{k} edits a hunch page's settles: line · H makes this one a hunch page first"), false),
            _ => None,
        };
        let Some(page) = page else {
            return self.say(format!("{k} edits a hunch page: ↓ to one first"), false);
        };
        // The map on it (↑ ↓ put it there; a write since may not have).
        self.hunches_follow(now);
        if self.focus != page {
            return;
        }
        if self.page_mode_on() && self.layout.side.is_some() {
            return self.hunches_settle_in_page(&k, page);
        }
        let Some(pane) = self.health.take() else { return };
        self.notes = None;
        self.relayout();
        if !self.open_properties() {
            // Refused (it said why): HEALTH as it was.
            self.health = Some(pane);
            self.relayout();
            return;
        }
        self.hunches.kept = Some(Kept { pane, page });
        if let Some(props) = self.props.as_mut() {
            props.focused = PropsField::Settles;
        }
        self.props_follow_focus();
        self.say(format!("Settles: say what would settle it, Enter saves · Esc or {k} goes back to the hunches"), false);
    }

    /// Page mode with a side panel: Properties lives there beside the
    /// text, and Esc and Ctrl+I hand its keys back to the page's list
    /// rather than close it. HEALTH is kept aside as anywhere, Properties,
    /// on this page, takes the keys on Settles, and the hand-back brings
    /// HUNCHES back (`page_props_esc`, `page_props_toggle` call
    /// `hunches_back`).
    fn hunches_settle_in_page(&mut self, k: &str, page: String) {
        let Some(pane) = self.health.take() else { return };
        self.notes = None;
        self.relayout();
        if !self.props_active() {
            // Page mode's Ctrl+I: Properties opened, or given the keys.
            self.toggle_properties();
        }
        if !self.props_active() {
            // Refused (it said why): HEALTH as it was.
            self.health = Some(pane);
            self.relayout();
            return;
        }
        self.hunches.kept = Some(Kept { pane, page });
        let Some(props) = self.props.as_mut() else { return };
        props.focused = PropsField::Settles;
        self.props_follow_focus();
        self.say(format!("Settles: say what would settle it, Enter saves · Esc or {k} goes back to the hunches"), false);
    }

    /// Something else takes the notes' place (a pane, writing): HEALTH
    /// kept aside stays closed.
    pub(in crate::scene) fn hunches_drop(&mut self) {
        self.hunches.kept = None;
    }

    /// Properties closed: HEALTH back on the kept page's row, refreshed as
    /// after a write, when the map is still on that page and nothing else
    /// has the notes' place; else dropped.
    pub(in crate::scene) fn hunches_back(&mut self) {
        let Some(Kept { mut pane, page }) = self.hunches.kept.take() else { return };
        let taken = self.edit.is_some() || self.cover_open() || self.pane_shows() != PaneShows::Notes || self.side_pane_is_open(SidePane::Player);
        if self.focus != page || taken {
            return;
        }
        pane.screen = Screen::Hunches;
        pane.asking = false;
        pane.del_asked = None;
        self.health = Some(pane);
        self.health_refresh();
        let at = self.health_rows().iter().position(|r| matches!(r, Row::Hunch(i) if self.health.as_ref().and_then(|p| p.hunches.data.pages.get(*i)).is_some_and(|p| p.id == page)));
        if let Some(pane) = self.health.as_mut() {
            if let Some(at) = at {
                pane.rows[Screen::Hunches as usize] = at;
            }
            pane.follow = true;
        }
        // In page mode with a side panel the text keeps its own column
        // (HEALTH takes the side panel), so its notes stay: a press on the
        // text that brought HUNCHES back keeps its drag and click-count
        // anchor. (The notes' cache key rebuilds them if anything moved.)
        if !(self.page_mode_on() && self.layout.side.is_some()) {
            self.notes = None;
        }
        self.ripples.clear();
        self.relayout();
        if at.is_some() {
            self.selection = Selection::Center;
        } else {
            // A page that isn't a hunch now has no row: the row kept in
            // range is another one, so the map follows it (the row and
            // the map never disagree), keeping Just changed's line.
            self.follow_after_change(crate::clock::now());
        }
    }
}

#[cfg(test)]
#[path = "hunches_props_tests.rs"]
mod tests;
