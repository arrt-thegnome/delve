//! Keys and clicks on the debrief's own screen: the header's controls, the
//! list, going to a stop, and which of Delve's other actions still work
//! while nothing of the map or the page is there to take them.

use winit::keyboard::{Key, NamedKey};

use super::focus::Focus;
use super::nav::Place;
use super::*;
use crate::actions::CoreAction;
use crate::scene::side_pane::SidePane;

impl Scene {
    /// A row clicked, or Enter on the list's choice: the review is at that
    /// stop, from a preview too, and it counts as a visit.
    pub(in crate::scene) fn debrief_go_stop(&mut self, at: usize, now: Instant) {
        self.debrief_list(false);
        if self.previewing().is_some() {
            self.debrief_return(now);
        }
        self.debrief_at(at, now);
    }

    /// A page outside the run on its map: a preview, as a link to it.
    pub(in crate::scene) fn debrief_go_page(&mut self, id: &str, now: Instant) {
        self.debrief_list(false);
        self.go(id, now, true);
    }

    /// Map or Page: the stop, its scroll and what's being said stay.
    pub(in crate::scene) fn debrief_view(&mut self, page: bool) {
        if page == self.page_mode.is_some() {
            return;
        }
        let said = self.said.take();
        if page {
            self.open_page_mode();
        } else {
            self.close_page_mode();
        }
        self.nav_rows_changed();
        self.said = said;
    }

    /// A narrow window's list, opened at the stop being read, or closed.
    pub(in crate::scene) fn debrief_list(&mut self, open: bool) {
        let Some(pane) = self.debrief.as_mut() else { return };
        let was = std::mem::replace(&mut pane.nav.list, open && pane.nav.chooser.is_some());
        pane.nav.chosen = Place::Stop(pane.at);
        pane.nav.follow_again();
        if pane.nav.list {
            pane.focus = Some(Focus::Rows);
        } else if was && pane.focus == Some(Focus::Rows) {
            pane.focus = None;
        }
        self.covered_said_goes();
    }

    /// The list's button: opens it, or goes back to the stop.
    pub(in crate::scene) fn debrief_list_toggle(&mut self) {
        // The button takes the keys from the chat over the reader.
        let open = !self.debrief_list_shows();
        self.debrief_chat_keys(false);
        self.debrief_list(open);
        // (Studio and the guide keep the reader's place until they close.)
        if self.debrief.as_ref().is_some_and(|p| p.nav.list) && !self.debrief_list_shows() {
            self.debrief_list(false);
            let over = if self.side_pane_is_open(SidePane::Studio) { "Studio" } else { "The guide" };
            self.say(format!("{over} is over the list: Esc closes it first"), true);
        }
    }

    /// L: a narrow window's list, opened or closed; in a wide one the list
    /// is there already, and has the ring.
    fn debrief_list_key(&mut self) {
        if self.debrief.as_ref().is_some_and(|p| p.nav.chooser.is_some()) {
            return self.debrief_list_toggle();
        }
        if !self.rows_show() {
            return self.say("The guide is over the list: Esc closes it first".into(), true);
        }
        self.debrief_chat_keys(false);
        if let Some(pane) = self.debrief.as_mut() {
            pane.nav.chosen = Place::Stop(pane.at);
        }
        self.focus_on(Some(Focus::Rows));
    }

    /// What's drawn over the reader in the stop's place: the guide (a wide
    /// window has it beside the stop), the chat with the typing keys where
    /// it has no column of its own, or another pane.
    pub(super) fn over_reader(&self) -> Option<&'static str> {
        use crate::scene::side_pane::PaneShows as P;
        if !self.debrief_screen_on() {
            return None;
        }
        match self.pane_shows() {
            P::Debrief | P::Split | P::Notes => None,
            P::Guide => Some("the guide"),
            P::Chat => Some("the chat"),
            P::Studio => Some("Studio"),
            P::Settings => Some("the settings pane"),
            P::Health => Some("HEALTH"),
            P::Files => Some("the Files pane"),
            P::Merge => Some("the merge screen"),
            P::Pdf => Some("the PDF reader"),
            P::Rules => Some("the truth rules pane"),
            P::Web => Some("the web reader"),
        }
    }

    /// Why nothing is decided now, by what's on top, so Esc does what it
    /// says: the guide or another pane, then another page previewed in the
    /// claim's place, then the list.
    pub(super) fn covered_refused(&self) -> Option<String> {
        if let Some(over) = self.over_reader() {
            return Some(format!("{}: {over} is over the stop", super::moving::COVERED));
        }
        self.preview_refused().or_else(|| self.debrief_list_shows().then(|| super::moving::LIST_REFUSED.to_string()))
    }

    /// Only advertise Esc on Close when another layer won't take it first.
    pub(super) fn esc_closes_debrief(&self) -> bool {
        !self.chat_has_keys() && !self.side_pane_is_open(SidePane::Guide) && !self.modal_open() && self.covered_refused().is_none()
            && self.debrief_focus() != Some(Focus::Rows)
    }

    /// The screen's own keys, before the stop's. True when it took it.
    pub(super) fn debrief_screen_key(&mut self, key: &Key, ctrl: bool, shift: bool, now: Instant) -> bool {
        let list = self.debrief_list_shows();
        let rows = list || self.debrief_focus() == Some(Focus::Rows);
        let letter = |want: &str| matches!(key, Key::Character(c) if !ctrl && !shift && c.eq_ignore_ascii_case(want));
        match key {
            Key::Named(NamedKey::Escape) if list => self.debrief_list(false),
            // (The chat's box keeps the keys it has.)
            Key::Named(NamedKey::Tab) if !ctrl && self.chat_has_keys() => {}
            Key::Named(NamedKey::Tab) if !ctrl => self.focus_step(if shift { -1 } else { 1 }),
            Key::Named(NamedKey::Enter) if !ctrl && !shift => return self.focus_press(now),
            Key::Named(NamedKey::ArrowDown) if rows && !ctrl => self.nav_choose(1),
            Key::Named(NamedKey::ArrowUp) if rows && !ctrl => self.nav_choose(-1),
            // The stop under the list can't be seen: it isn't stepped or
            // scrolled.
            Key::Named(NamedKey::PageUp | NamedKey::PageDown) if list && !ctrl => {}
            _ if list && !ctrl && crate::scene::caps::is_space(key) => {}
            _ if letter("l") => self.debrief_list_key(),
            _ if letter("v") => self.debrief_view(self.page_mode.is_none()),
            _ if letter("s") => self.debrief_go_stop(0, now),
            _ => return false,
        }
        true
    }

    /// The bottom bar's keys: what the decision bar hasn't, the ones that
    /// have no button elsewhere first (a narrow bar drops the last).
    pub(in crate::scene) fn debrief_hints(&self) -> String {
        let focus = self.debrief_focus();
        let rows = focus == Some(Focus::Rows);
        let esc = match () {
            _ if self.debrief_list_shows() => "closes the list",
            _ if self.previewing().is_some() => "returns to review",
            _ if rows => "leaves the list",
            _ => "closes",
        };
        let arrows = match focus {
            Some(Focus::Rows) => "↑↓ choose a row · Enter goes there",
            Some(_) => "Enter presses it · Tab next control · ↑↓ wheel, Page Up/Down scroll",
            None => "Tab next control · ↑↓ wheel, Page Up/Down scroll",
        };
        format!("R reply · Shift+K keep strong · Ctrl+L label · C dismiss · F1 help · Esc {esc} · {arrows}")
    }

    /// Why one of Delve's actions can't be taken over the debrief, in
    /// words; None when it can. Those that work on the page being read do
    /// so only while the reader shows it.
    pub fn debrief_action_refused(&self, action_id: &str) -> Option<String> {
        use CoreAction as A;
        if !self.debrief_screen_on() {
            return None;
        }
        let map = || Some("That works on the map or a page: Esc closes the debrief first".to_string());
        // (A plugin's or a workflow's own acts on the map's page too.)
        let Some(core) = CoreAction::from_id(action_id) else { return map() };
        match core {
            A::Quit | A::CycleStyle | A::ToggleLine | A::TogglePageWindow | A::TogglePalette | A::ReadingSizeUp | A::ReadingSizeDown | A::UiSizeUp | A::UiSizeDown | A::ResetSizes | A::LaunchFresh | A::LibraryHub => None,
            A::ToggleChat | A::ToggleDebrief | A::ToggleRuns | A::Guide | A::GuideChapters | A::ToggleSettings | A::ToggleStudio | A::ToggleHealth | A::TruthRules | A::ToggleFiles => None,
            A::OpenFind | A::OpenReview | A::CommandPalette | A::Undo | A::Back | A::Forward => None,
            // (A preview's own label can be set: it's the page being read.)
            A::Label if self.over_reader().is_some() || self.debrief_list_shows() => self.covered_refused(),
            A::Write | A::Label | A::OpenLink | A::OpenLinkBrowser | A::OpenFile if self.debrief_reads_focus() => None,
            // (A proposed fix is made by writing its page.)
            A::Write if !self.debrief_list_shows() && !self.debrief_ended() && self.debrief.as_ref().is_some_and(|p| p.page_of(p.stop()) == Some(self.focus.as_str())) => None,
            A::Write | A::Label | A::OpenLink | A::OpenLinkBrowser | A::OpenFile => Some("This stop shows no page of its own: go to a page's stop first".into()),
            _ => map(),
        }
    }

    /// Where the label list (Ctrl+L) opens on this screen: under the top
    /// line of the words being read. None with no debrief on.
    pub(in crate::scene) fn debrief_label_place(&self) -> Option<Rect> {
        let pane = self.debrief.as_ref().filter(|_| self.debrief_screen_on())?;
        let r = pane.parts.map_or(self.layout.notes, |p| p.body);
        Some(Rect::new(r.x, r.y, r.w, 0.0))
    }

    /// What a held key switches on this screen (Map or Page, a narrow
    /// window's list, and the review's end), so its repeats don't switch it
    /// back or go round again. None with no debrief on.
    pub fn debrief_switched(&self) -> Option<(bool, bool, bool)> {
        let pane = self.debrief.as_ref().filter(|_| self.debrief_screen_on())?;
        Some((self.page_mode.is_some(), pane.nav.list, pane.ended))
    }

    /// The reader shows the page the map is on: its stop's, or a preview.
    fn debrief_reads_focus(&self) -> bool {
        if self.debrief_list_shows() {
            return false;
        }
        self.previewing().is_some() || self.debrief.as_ref().is_some_and(|p| !p.ended && matches!(p.stop(), Stop::Page(_)) && p.page_of(p.stop()) == Some(self.focus.as_str()))
    }
}
