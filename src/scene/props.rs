//! In-window Properties metadata & source editor (`Ctrl+I`, Polish Step 4):
//! collapsible, IME-safe drawer at the top of the Reading Pane (or floating
//! modal box in tiny windows) for editing `kind`, `when`, `where`, `subjects`,
//! `stops`, `settles` (on a hunch, a crux or a page that has one, step 7.7a),
//! and `+ Add source` (`read: full|excerpts|abstract`) via `Scene::done`.

#[path = "props_input.rs"]
mod input;

use delve::reads::How;

use super::text_input::{InputHit, TextInput};
use super::{Scene, SidePane};
use crate::graph::{Kind, Thought, What};
use crate::plex::Rect;
use crate::report;
use crate::write;

/// Ordered read-depth options offered by `+ Add source`.
pub(super) const READ_HOWS: [How; 3] = [How::Full, How::Excerpts, How::Abstract];

/// Focusable controls inside the Properties drawer, in `Tab` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropsField {
    Kind,
    When,
    Where,
    Subjects,
    Stops,
    /// Only where it's drawn (`Scene::props_settles_on`); `Tab` skips it
    /// elsewhere.
    Settles,
    Source,
    ReadDepth,
    AddSource,
}

impl PropsField {
    pub const ALL: [PropsField; 9] = [
        PropsField::Kind,
        PropsField::When,
        PropsField::Where,
        PropsField::Subjects,
        PropsField::Stops,
        PropsField::Settles,
        PropsField::Source,
        PropsField::ReadDepth,
        PropsField::AddSource,
    ];

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let i = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        Self::ALL[(i + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub fn is_text(self) -> bool {
        matches!(self, Self::When | Self::Where | Self::Subjects | Self::Stops | Self::Settles | Self::Source)
    }
}

/// Interactive targets recorded by `props_draw.rs` (clipped strictly to viewport).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PropsHit {
    Close,
    Kind(What),
    Input(PropsField),
    ReadDepth(How),
    AddSource,
}

/// State for the collapsible Properties drawer held as a single field on `Scene`.
pub(super) struct PropsPane {
    pub(super) page_id: String,
    pub(super) focused: PropsField,
    pub(super) kind_cursor: usize,
    pub(super) when: TextInput,
    pub(super) where_place: TextInput,
    pub(super) subjects: TextInput,
    pub(super) stops: TextInput,
    pub(super) settles: TextInput,
    pub(super) source: TextInput,
    pub(super) read_how: How,
    saved_when: String,
    saved_where: String,
    saved_subjects: String,
    saved_stops: String,
    saved_settles: String,
    pub(super) scroll: f32,
    pub(super) scroll_max: f32,
    pub(super) rect: Option<Rect>,
    pub(super) content_rect: Option<Rect>,
    pub(super) hits: Vec<(Rect, PropsHit)>,
    pub(super) input_hits: Vec<(PropsField, InputHit)>,
    pub(super) dragging: Option<PropsField>,
    pub(super) docked_offset: f32,
}

impl PropsPane {
    pub(super) fn from_thought(t: &Thought) -> Self {
        let subjects = t.own_subjects.join(", ");
        let kind_cursor = What::ALL.iter().position(|w| *w == t.what).unwrap_or(0);
        Self {
            page_id: t.id.clone(),
            focused: PropsField::Kind,
            kind_cursor,
            when: TextInput::with_text(&t.dates),
            where_place: TextInput::with_text(&t.place),
            subjects: TextInput::with_text(&subjects),
            stops: TextInput::with_text(&t.stops),
            settles: TextInput::with_text(&t.settles),
            source: TextInput::new(),
            read_how: How::Excerpts,
            saved_when: t.dates.clone(),
            saved_where: t.place.clone(),
            saved_subjects: subjects,
            saved_stops: t.stops.clone(),
            saved_settles: t.settles.clone(),
            scroll: 0.0,
            scroll_max: 0.0,
            rect: None,
            content_rect: None,
            hits: Vec::new(),
            input_hits: Vec::new(),
            dragging: None,
            docked_offset: 0.0,
        }
    }

    fn refresh_from_thought(&mut self, t: &Thought, moved: bool) {
        let subjects = t.own_subjects.join(", ");
        self.page_id = t.id.clone();
        self.kind_cursor = What::ALL.iter().position(|w| *w == t.what).unwrap_or(0);
        if moved || self.when.as_str() == self.saved_when {
            self.when.set_text(&t.dates);
        }
        if moved || self.where_place.as_str() == self.saved_where {
            self.where_place.set_text(&t.place);
        }
        if moved || self.subjects.as_str() == self.saved_subjects {
            self.subjects.set_text(&subjects);
        }
        if moved || self.stops.as_str() == self.saved_stops {
            self.stops.set_text(&t.stops);
        }
        if moved || self.settles.as_str() == self.saved_settles {
            self.settles.set_text(&t.settles);
        }
        self.saved_when = t.dates.clone();
        self.saved_where = t.place.clone();
        self.saved_subjects = subjects;
        self.saved_stops = t.stops.clone();
        self.saved_settles = t.settles.clone();
        if moved {
            self.source.clear();
            self.scroll = 0.0;
        }
        self.dragging = None;
    }

    pub(super) fn sync_committed_field(&mut self, field: PropsField) {
        match field {
            PropsField::When => self.when.set_text(self.saved_when.clone()),
            PropsField::Where => self.where_place.set_text(self.saved_where.clone()),
            PropsField::Subjects => self.subjects.set_text(self.saved_subjects.clone()),
            PropsField::Stops => self.stops.set_text(self.saved_stops.clone()),
            PropsField::Settles => self.settles.set_text(self.saved_settles.clone()),
            PropsField::Source => self.source.clear(),
            PropsField::Kind | PropsField::ReadDepth | PropsField::AddSource => {}
        }
    }

    pub(super) fn input_mut(&mut self, field: PropsField) -> Option<&mut TextInput> {
        match field {
            PropsField::When => Some(&mut self.when),
            PropsField::Where => Some(&mut self.where_place),
            PropsField::Subjects => Some(&mut self.subjects),
            PropsField::Stops => Some(&mut self.stops),
            PropsField::Settles => Some(&mut self.settles),
            PropsField::Source => Some(&mut self.source),
            PropsField::Kind | PropsField::ReadDepth | PropsField::AddSource => None,
        }
    }

    /// A field typed in and not saved (what `revert_any_dirty` reverts).
    pub(super) fn any_dirty(&self) -> bool {
        self.when.as_str() != self.saved_when || self.where_place.as_str() != self.saved_where || self.subjects.as_str() != self.saved_subjects || self.stops.as_str() != self.saved_stops || self.settles.as_str() != self.saved_settles || !self.source.is_empty()
    }

    pub(super) fn revert_any_dirty(&mut self) -> bool {
        let mut reverted = false;
        if self.when.as_str() != self.saved_when {
            self.when.set_text(self.saved_when.clone());
            reverted = true;
        }
        if self.where_place.as_str() != self.saved_where {
            self.where_place.set_text(self.saved_where.clone());
            reverted = true;
        }
        if self.subjects.as_str() != self.saved_subjects {
            self.subjects.set_text(self.saved_subjects.clone());
            reverted = true;
        }
        if self.stops.as_str() != self.saved_stops {
            self.stops.set_text(self.saved_stops.clone());
            reverted = true;
        }
        if self.settles.as_str() != self.saved_settles {
            self.settles.set_text(self.saved_settles.clone());
            reverted = true;
        }
        if !self.source.is_empty() {
            self.source.clear();
            reverted = true;
        }
        reverted
    }
}

impl Scene {
    /// True while the inline Properties drawer is open.
    #[cfg(test)]
    pub fn props_open(&self) -> bool {
        self.props.is_some()
    }

    /// True while Properties is drawn (docked, floating, or in page mode's
    /// side panel). Under another pane it isn't, and the hit areas from its
    /// last frame take no clicks, wheel or hand.
    pub(super) fn props_shown(&self) -> bool {
        self.props_is_docked() || self.props_is_floating() || self.props_in_page()
    }

    /// True while Properties is actively visible and owns keyboard/IME input.
    /// (In page mode it shows in the side panel and has them after Ctrl+I.)
    pub fn props_active(&self) -> bool {
        (self.props_is_docked() || self.props_is_floating() || self.props_page_keys())
            && !self.side_pane_is_open(SidePane::Player)
            && !self.modal_holds_keys()
            && !self.cover_open()
            && !self.debrief_screen_on()
    }

    /// True while Properties is active and a single-line `TextInput` field holds focus.
    pub fn props_wants_ime(&self) -> bool {
        self.props_active() && self.props.as_ref().is_some_and(|p| p.focused.is_text())
    }

    /// Refusal reason when the focused page cannot be edited in Properties.
    pub(super) fn props_refusal(&self) -> Option<String> {
        let thought = self.thought();
        match thought.kind {
            Kind::Thought => None,
            Kind::Note => Some(format!("\"{}\" is a long note; Delve writes only thought files (Ctrl+Alt+O opens it)", thought.title)),
            Kind::Topic => Some(format!("\"{}\" is a topic from the root page (README); edit the README to change it (Ctrl+Alt+O)", thought.title)),
            Kind::Root => Some(format!("\"{}\" is the root page (README); edit it in your editor (Ctrl+Alt+O)", thought.title)),
        }
    }

    /// `Ctrl+I`: toggles the inline Properties drawer for the focused thought.
    pub fn toggle_properties(&mut self) -> bool {
        // Page mode: Ctrl+I gives it the keys, or gives them back.
        if self.page_props_toggle() {
            return true;
        }
        if self.props.is_some() {
            self.close_properties();
            return true;
        }
        self.open_properties()
    }

    /// Opens Properties for the focused `Kind::Thought`, saving/closing Note Editor
    /// and closing competing side panes so the Reading Pane is active.
    pub fn open_properties(&mut self) -> bool {
        if self.modal_refuses_panes() {
            return false;
        }
        if self.edit.is_some() && !self.end_edit() {
            return false;
        }
        if let Some(why) = self.props_refusal() {
            self.say(why, true);
            return false;
        }
        self.close_studio();
        self.close_settings();
        self.close_health();
        self.close_files();
        self.close_doc_panes();
        self.close_debrief();
        self.close_guide();
        self.player_gives_way();
        if self.side_pane_is_open(SidePane::Chat) {
            self.toggle_chat();
        }
        self.clear_text_selection();
        self.keys_to_map();
        let pane = PropsPane::from_thought(self.thought());
        self.props = Some(pane);
        true
    }

    /// A pane opening in the notes' place: Properties closes, but in page
    /// mode it waits under the pane (it has the side panel's place there,
    /// not the text's) and shows again when the pane closes.
    pub(super) fn close_properties_under_pane(&mut self) {
        self.hunches_drop();
        // (Page mode under a debrief keeps it: the pane closes the debrief.)
        if self.page_mode.is_none() || self.cover_open() {
            self.close_properties();
        }
    }

    /// Closes Properties cleanly and restores note scrolling room.
    pub fn close_properties(&mut self) {
        if self.props.take().is_some() {
            self.scroll_notes(0.0);
            self.hunches_back();
        }
    }

    #[cfg(test)]
    pub fn rendered_source_count(&self) -> usize {
        self.notes.as_ref().and_then(|n| n.sources.map(|f| n.pieces.len().saturating_sub(f))).unwrap_or(0)
    }

    /// Syncs open Properties state after `reload()`, `undo()`, or focus change.
    /// Closes Properties if the focused page is no longer a `Kind::Thought`.
    pub(super) fn sync_props_from_graph(&mut self) {
        if self.props.is_none() {
            // Page mode: a thought page reached from one that refused it
            // (a topic, the root) gets Properties back, unless × shut it.
            if self.page_props_wanted() {
                self.props = Some(PropsPane::from_thought(self.thought()));
            }
            return;
        }
        let thought = self.thought().clone();
        if thought.kind != Kind::Thought {
            self.close_properties();
            return;
        }
        if let Some(pane) = self.props.as_mut() {
            let moved = pane.page_id != thought.id;
            pane.refresh_from_thought(&thought, moved);
        }
        // Settles cleared and saved on a page it no longer shows on: the
        // focus goes back to Stops, before it.
        let on = self.props_settles_on();
        if let Some(pane) = self.props.as_mut().filter(|p| p.focused == PropsField::Settles && !on) {
            pane.focused = PropsField::Stops;
        }
    }

    /// Properties shows the Settles field (step 7.7a) on a hunch, on a
    /// crux, on a page whose `settles:` isn't empty (so scan's
    /// `settles-not-crux` can be fixed there), and while text is typed in
    /// it. Elsewhere it isn't drawn and `Tab` skips it.
    pub(super) fn props_settles_on(&self) -> bool {
        let t = self.thought();
        let typed = self.props.as_ref().is_some_and(|p| !p.settles.is_empty());
        t.what == What::Hunch || !t.settles.is_empty() || typed || self.graph.links.iter().any(|l| l.crux && l.to == t.id)
    }

    pub(super) fn props_commit_kind(&mut self, what: What) {
        if what == self.thought().what {
            self.say("No change".into(), false);
            return;
        }
        let id = self.focus.clone();
        let res = write::set_what(&self.graph, &id, what);
        self.done(res);
    }

    pub(super) fn props_commit_when(&mut self) {
        let Some((val, same)) = self.props.as_ref().map(|p| (p.when.as_str().to_string(), p.when.as_str() == p.saved_when)) else { return };
        if same {
            self.say("No change".into(), false);
            return;
        }
        let id = self.focus.clone();
        let res = write::set_when(&self.graph, &id, &val);
        if self.done(res) {
            if let Some(p) = self.props.as_mut() { p.sync_committed_field(PropsField::When); }
        }
    }

    pub(super) fn props_commit_where(&mut self) {
        let Some((val, same)) = self.props.as_ref().map(|p| (p.where_place.as_str().to_string(), p.where_place.as_str() == p.saved_where)) else { return };
        if same {
            self.say("No change".into(), false);
            return;
        }
        let id = self.focus.clone();
        let res = write::set_place(&self.graph, &id, &val);
        if self.done(res) {
            if let Some(p) = self.props.as_mut() { p.sync_committed_field(PropsField::Where); }
        }
    }

    pub(super) fn props_commit_subjects(&mut self) {
        let Some((raw, same)) = self.props.as_ref().map(|p| (p.subjects.as_str().to_string(), p.subjects.as_str() == p.saved_subjects)) else { return };
        if same {
            self.say("No change".into(), false);
            return;
        }
        let list: Vec<String> = raw.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        let id = self.focus.clone();
        let res = write::set_subjects(&self.graph, &id, &list);
        if self.done(res) {
            if let Some(p) = self.props.as_mut() { p.sync_committed_field(PropsField::Subjects); }
        }
    }

    pub(super) fn props_commit_stops(&mut self) {
        let Some((val, same)) = self.props.as_ref().map(|p| (p.stops.as_str().to_string(), p.stops.as_str() == p.saved_stops)) else { return };
        if same {
            self.say("No change".into(), false);
            return;
        }
        let id = self.focus.clone();
        let res = write::set_stops(&self.graph, &id, &val);
        if self.done(res) {
            if let Some(p) = self.props.as_mut() { p.sync_committed_field(PropsField::Stops); }
        }
    }

    /// Saves Settles through `write::set_settles`, as Stops saves.
    pub(super) fn props_commit_settles(&mut self) {
        let Some((val, same)) = self.props.as_ref().map(|p| (p.settles.as_str().to_string(), p.settles.as_str() == p.saved_settles)) else { return };
        if same {
            self.say("No change".into(), false);
            return;
        }
        let id = self.focus.clone();
        let res = write::set_settles(&self.graph, &id, &val);
        if self.done(res) {
            if let Some(p) = self.props.as_mut() { p.sync_committed_field(PropsField::Settles); }
        }
    }

    pub(super) fn props_commit_source(&mut self) {
        let Some((raw, how)) = self.props.as_ref().map(|p| (p.source.as_str().to_string(), p.read_how)) else { return };
        if raw.trim().is_empty() {
            self.say("a source needs some text: who, what, when, and where it can be read".into(), true);
            return;
        }
        let formatted = match report::source_text(&raw, Some(how.word()), false) {
            Ok(s) => s,
            Err(err) => {
                self.say(err, true);
                return;
            }
        };
        let id = self.focus.clone();
        let res = write::add_source(&self.graph, &id, &formatted).map(|(_, change)| change);
        if self.done(res) {
            if let Some(pane) = self.props.as_mut() {
                pane.source.clear();
            }
        }
    }
}

#[cfg(test)]
#[path = "props_tests.rs"]
mod tests;
