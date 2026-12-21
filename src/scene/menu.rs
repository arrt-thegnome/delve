//! The right-click menu on the map.
//!
//! Right-click a card (or its trace) and a small list opens at the pointer,
//! for that card: Go there (a click; chosen when it opens), Set label ▸
//! (DOCUMENTED, DISPUTED, FALSE, No label, the user's own), Copy title and,
//! last, Unlink "Title" (the same as Delete), so Enter right after a
//! right-click goes there and never unlinks. On the hub: Copy title, Edit
//! properties and Archive… (the same two steps as Delete on the centre). On a sibling the link items are greyed, with why. The
//! Menu key or Shift+F10 opens it for the selection. While it's open it has
//! the keys (↑ ↓, → the label list, ← back, Enter, Esc); closing gives them
//! back to whatever had them. It looks like the model picker, and doesn't
//! move.

use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::Scene;
use crate::gpu::{Gpu, Quad};
use crate::graph::{Kind, Label};
use crate::looks::MENU_ICON_SIDE;
use crate::plex::{Group, Rect, Selection};
use crate::text::Look;

/// The picker's faces and row height (`chat::picker_quads`).
const LOOK_ROW: Look = Look::read(14.5);
const LOOK_SMALL: Look = Look::data(12.0);
pub(super) const ROW_H: f32 = 30.0;
const HEAD_H: f32 = 34.0;
const NOTE_H: f32 = 24.0;
const MENU_W: f32 = 380.0;
const LABEL_W: f32 = 360.0;
const SUB_W: f32 = 220.0;
const PAD: f32 = 8.0;

/// Why a sibling's link items do nothing.
pub(super) const SIBLING_WHY: &str = "not linked here; open it to change its links";

/// The label list, in its order.
pub(super) const LABELS: [Label; 4] = [Label::Documented, Label::Disputed, Label::False, Label::None];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Unlink,
    Go,
    Label,
    Properties,
    OpenFile,
    SetHome,
    Copy,
    Archive,
}

/// One row: what it does, its words, why it can't (greyed), and the short
/// words on its right.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub item: Item,
    pub words: String,
    pub why: Option<String>,
    pub tag: Option<String>,
}

/// The open menu: for a card (`group`, by its page's id) or the hub (None),
/// on the page it was opened on, by the box it opened at (the pointer, or
/// the selected card).
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub group: Option<Group>,
    pub id: String,
    pub focus: String,
    pub at: Rect,
    pub chosen: usize,
    /// The label list, open, and its chosen row.
    pub sub: Option<usize>,
    /// True for the standalone `Ctrl+L` label picker (false for right-click menus).
    pub label_only: bool,
}

/// Where the menu is drawn: its box, its rows, and the label list's.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Placed {
    pub main: Rect,
    pub rows: Vec<Rect>,
    pub sub: Option<(Rect, Vec<Rect>)>,
}

/// The Menu key, or Shift+F10.
pub fn opens_menu(key: &Key, shift: bool) -> bool {
    matches!(key, Key::Named(NamedKey::ContextMenu)) || (shift && matches!(key, Key::Named(NamedKey::F10)))
}

impl Scene {
    /// (Tests ask; the window goes through `modal.rs`.)
    #[cfg(test)]
    pub fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    /// A right-click (physical pixels): the menu for the card, trace or hub
    /// under it. Nothing on empty die, the side panel, the board, the machine panel,
    /// a box, or during a zoom (clicks are hit through it until it lands).
    pub fn right_click(&mut self, x: f32, y: f32, now: Instant) {
        let (x, y) = (x / self.scale, y / self.scale);
        // Any click calls HEALTH's paid question off, and the chat's close
        // ask (its menu would take the next Esc).
        self.health_unask();
        self.chat_call_off_close_ask();
        // A list on top closes, as a click would. A box is open (Find,
        // Add, Rename, `/`, `?`, review…): the map behind it is dimmed and
        // its selection is the box's target, so a right-click does
        // nothing (`modal.rs`).
        if self.modal_right_click() || self.scrim_covers(x, y) {
            return;
        }
        // A view in the map's place: no menu for a page under it.
        if self.cover_right_click() {
            return;
        }
        self.menu = None;
        if self.debrief_screen_on() {
            return;
        }
        if self.zooming(now) || !self.layout.die.contains(x, y) || self.button_at(x, y).is_some() {
            return;
        }
        if self.find_box.is_some_and(|r| r.contains(x, y)) || self.pick_rows.iter().any(|(r, _)| r.contains(x, y)) {
            return;
        }
        let Some(on) = self.hit_die(x, y, now).or_else(|| self.layout.hit_trace(x, y)) else { return };
        // While writing, the text is saved first (and nothing opens if it can't be).
        if self.edit.is_some() && !self.end_edit() {
            return;
        }
        self.open_menu(on, Rect::new(x, y, 0.0, 0.0));
    }

    /// The Menu key or Shift+F10: the menu for the selection, at its card.
    pub fn menu_for_selection(&mut self, now: Instant) {
        if self.zooming(now) || self.debrief_screen_on() {
            return;
        }
        let at = match self.selection {
            Selection::Center => Some(self.layout.hub),
            Selection::Cell(group, index) => self.layout.group(group).and_then(|g| g.cells.iter().find(|(i, _)| *i == index)).map(|(_, r)| *r),
        };
        let Some(at) = at else { return };
        self.open_menu(self.selection, at);
    }

    fn open_menu(&mut self, on: Selection, at: Rect) {
        // The settings pane (or HEALTH) has the keys: nothing opens behind
        // it (`side_pane.rs`).
        if self.side_pane_refuses(super::side_pane::Behind::Menu) {
            return;
        }
        let Some(id) = self.selected_id(on) else { return };
        self.selection = on;
        let group = match on {
            Selection::Center => None,
            Selection::Cell(group, _) => Some(group),
        };
        self.modal_close(super::Modal::Status);
        self.menu = Some(super::menu::Menu { group, id, focus: self.focus.clone(), at, chosen: 0, sub: None, label_only: false });
    }

    /// `Ctrl+L`: opens (or closes) the standalone label picker for the selected
    /// page or link, without writing anything until a label is chosen.
    pub fn toggle_label_picker(&mut self, now: Instant) {
        if self.menu.as_ref().is_some_and(|m| m.label_only) {
            self.menu = None;
            return;
        }
        if self.zooming(now) || self.side_pane_refuses(super::side_pane::Behind::Menu) {
            return;
        }
        // A debrief reads the centre's own page: what's selected on the map
        // under it can't be seen. The list opens by the page's words.
        let read = self.debrief_label_place();
        if read.is_none() && (self.refuse_on_fold() || self.refuse_on_crux()) {
            return;
        }
        let selection = if read.is_some() { Selection::Center } else { self.selection };
        let (group, id, at, current) = match selection {
            Selection::Cell(Group::Siblings, _) => {
                self.say("siblings aren't linked to this thought, so there's no link to label".into(), true);
                return;
            }
            Selection::Center => {
                if let Some(why) = crate::write::label_refusal(&self.graph, &self.focus) {
                    self.say(why, true);
                    return;
                }
                let t = self.thought();
                (None, self.focus.clone(), read.unwrap_or(self.layout.hub), (t.label, t.label_by_agent))
            }
            Selection::Cell(group, index) => {
                let Some(n) = self.list(group).get(index).cloned() else { return };
                let at = self
                    .layout
                    .group(group)
                    .and_then(|g| g.cells.iter().find(|(i, _)| *i == index))
                    .map(|(_, r)| *r)
                    .unwrap_or(self.layout.hub);
                (Some(group), n.id, at, (n.label, n.label_by_agent))
            }
        };
        self.modal_close(super::Modal::Status);
        self.menu = Some(Menu {
            group,
            id,
            focus: self.focus.clone(),
            at,
            chosen: label_row(Some(current)),
            sub: None,
            label_only: true,
        });
    }

    /// True while the menu's page is still where it was opened; closes it
    /// when it went (another page, a reload took the card away).
    pub(super) fn menu_holds(&mut self) -> bool {
        let holds = self.menu.as_ref().is_some_and(|m| {
            m.focus == self.focus
                && match m.group {
                    None => m.id == self.focus,
                    Some(group) => self.list(group).iter().any(|n| n.id == m.id),
                }
        });
        if !holds {
            self.menu = None;
        }
        holds
    }

    /// The menu's card as a selection now (its place may have moved).
    fn menu_selection(&self) -> Option<Selection> {
        let m = self.menu.as_ref()?;
        match m.group {
            None => Some(Selection::Center),
            Some(group) => self.list(group).iter().position(|n| n.id == m.id).map(|i| Selection::Cell(group, i)),
        }
    }

    /// The target's label now, and whether it's an agent's (centre in
    /// standalone label-picker mode, or a link in either mode).
    fn menu_label(&self) -> Option<(Label, bool)> {
        let m = self.menu.as_ref()?;
        match m.group {
            None if m.label_only => {
                let t = self.thought();
                Some((t.label, t.label_by_agent))
            }
            None => None,
            Some(group) => self.list(group).iter().find(|n| n.id == m.id).map(|n| (n.label, n.label_by_agent)),
        }
    }

    /// How the selected link is known (None for centre or non-influence links).
    fn menu_known(&self) -> Option<crate::graph::Known> {
        let m = self.menu.as_ref()?;
        let group = m.group?;
        self.list(group).iter().find(|n| n.id == m.id).and_then(|n| n.known)
    }

    /// Why `DOCUMENTED` is unavailable on this link (exposure or inference), if any.
    fn menu_documented_refusal(&self) -> Option<String> {
        let known = self.menu_known()?;
        let words = crate::graph::LinkWords { label: Label::Documented, known: Some(known), ..Default::default() };
        crate::graph::documented_refusal(&words)
    }

    pub fn menu_rows(&self) -> Vec<Row> {
        let Some(m) = &self.menu else { return Vec::new() };
        let title = self.graph.get(&m.id).map(|t| t.title.clone()).unwrap_or_default();
        let row = |item, words: &str, why: Option<String>, tag: Option<&str>| Row { item, words: words.to_string(), why, tag: tag.map(str::to_string) };
        let file_has_path = self.graph.get(&m.id).is_some_and(|t| t.path.is_some());
        let file_why = (!file_has_path).then(|| "This page has no file on disk".to_string());
        let file_tag = if file_why.is_some() { Some("NO FILE ON DISK") } else { self.actions.key_for("core.open_file") };
        let (home_why, home_tag) = match self.set_home_refusal(&m.id) {
            Some((w, tag)) => (Some(w), Some(tag)),
            None => (None, None),
        };
        match m.group {
            None => {
                let why = (self.thought().kind != Kind::Thought).then(|| "not a thought file".to_string());
                let asked = self.archive_asked(Instant::now());
                let props_tag = if why.is_some() { Some("NOT A THOUGHT FILE") } else { self.actions.key_for("core.toggle_properties") };
                let tag = if why.is_some() { Some("NOT A THOUGHT FILE") } else if asked { Some("AGAIN TO ARCHIVE") } else { None };
                vec![
                    row(Item::Copy, "Copy title", None, None),
                    row(Item::Properties, "Edit properties", why.clone(), props_tag),
                    row(Item::OpenFile, "Open file", file_why, file_tag),
                    row(Item::SetHome, "Set as Home", home_why, home_tag),
                    row(Item::Archive, if asked { "Archive now" } else { "Archive…" }, why, tag),
                ]
            }
            Some(group) => {
                let sibling = group == Group::Siblings;
                let why = sibling.then(|| SIBLING_WHY.to_string());
                let off = sibling.then_some("NOT LINKED HERE");
                // Go there first and chosen when it opens; Unlink last, so
                // Enter right after a right-click never unlinks.
                vec![
                    row(Item::Go, "Go there", None, None),
                    // A crux link takes no label (7.6b-3b): the row says why.
                    if !sibling && self.list(group).iter().any(|n| n.id == m.id && n.crux) {
                        row(Item::Label, "Set label", Some(super::desk::CRUX_LINE.to_string()), Some("NO LABEL HERE"))
                    } else {
                        row(Item::Label, "Set label", why.clone(), off.or(Some("▶")))
                    },
                    row(Item::Copy, "Copy title", None, None),
                    row(Item::OpenFile, "Open file", file_why, file_tag),
                    row(Item::SetHome, "Set as Home", home_why, home_tag),
                    row(Item::Unlink, &format!("Unlink \"{title}\""), why, off),
                ]
            }
        }
    }

    /// The line at the menu's foot on a sibling: why its link items are grey.
    fn menu_note(&self) -> Option<&'static str> {
        let m = self.menu.as_ref()?;
        (!m.label_only && m.group == Some(Group::Siblings)).then_some("Not linked here: open it to change its links")
    }

    /// Where the menu goes: under its box if there's room, else over it,
    /// kept inside the window; the label list beside it (right, else left,
    /// else over it at the window's edge).
    pub(super) fn menu_placed(&self) -> Option<Placed> {
        let m = self.menu.as_ref()?;
        let count = if m.label_only { LABELS.len() } else { self.menu_rows().len() };
        let (sw, sh) = self.layout.size;
        let w = (if m.label_only { LABEL_W } else { MENU_W }).min(sw - 24.0);
        let h = HEAD_H + count as f32 * ROW_H + if self.menu_note().is_some() { NOTE_H } else { 0.0 } + PAD;
        let a = m.at;
        let x = a.x.min(sw - w - 12.0).max(12.0);
        let y = if a.bottom() + 2.0 + h <= sh - PAD {
            a.bottom() + 2.0
        } else if a.y - 2.0 - h >= PAD {
            a.y - 2.0 - h
        } else {
            (sh - PAD - h).max(PAD)
        };
        let rows: Vec<Rect> = (0..count).map(|i| Rect::new(x + 6.0, y + HEAD_H + i as f32 * ROW_H, w - 12.0, ROW_H - 2.0)).collect();
        let sub = if m.label_only {
            None
        } else {
            m.sub.and_then(|_| {
                let at = self.menu_rows().iter().position(|r| r.item == Item::Label)?;
                let row = rows[at];
                let sw2 = SUB_W.min(sw - 24.0);
                let sh2 = 6.0 + LABELS.len() as f32 * ROW_H + 6.0;
                let sx = if x + w + 4.0 + sw2 <= sw - PAD {
                    x + w + 4.0
                } else if x - 4.0 - sw2 >= PAD {
                    x - 4.0 - sw2
                } else {
                    (sw - sw2 - PAD).max(PAD)
                };
                let sy = (row.y - 6.0).min(sh - PAD - sh2).max(PAD);
                let subs = (0..LABELS.len()).map(|i| Rect::new(sx + 6.0, sy + 6.0 + i as f32 * ROW_H, sw2 - 12.0, ROW_H - 2.0)).collect();
                Some((Rect::new(sx, sy, sw2, sh2), subs))
            })
        };
        Some(Placed { main: Rect::new(x, y, w, h), rows, sub })
    }

    /// What a point (logical) is over in the menu: a label row (the list's),
    /// or a main row; `Some(None)` over the menu but no row.
    fn menu_at(&self, x: f32, y: f32) -> Option<(Option<usize>, Option<usize>)> {
        let p = self.menu_placed()?;
        if let Some((area, subs)) = &p.sub {
            if area.contains(x, y) {
                return Some((subs.iter().position(|r| r.contains(x, y)), None));
            }
        }
        p.main.contains(x, y).then(|| (None, p.rows.iter().position(|r| r.contains(x, y))))
    }

    /// True when a point (logical) is over the open menu.
    pub(super) fn over_menu(&self, x: f32, y: f32) -> bool {
        self.menu_at(x, y).is_some()
    }

    /// True when a point (logical) is over one of the menu's rows.
    pub(super) fn over_menu_row(&self, x: f32, y: f32) -> bool {
        matches!(self.menu_at(x, y), Some((Some(_), _) | (None, Some(_))))
    }

    /// The pointer over the menu: its row is chosen; over Set label the
    /// label list opens, over another row it closes. True when that changed.
    pub(super) fn menu_point(&mut self, x: f32, y: f32) -> bool {
        let Some((sub, main)) = self.menu_at(x, y) else { return false };
        if self.menu.as_ref().is_some_and(|m| m.label_only) {
            if let (Some(i), Some(m)) = (main, self.menu.as_mut()) {
                let changed = m.chosen != i;
                m.chosen = i;
                return changed;
            }
            return false;
        }
        let rows = self.menu_rows();
        let label = self.menu_label();
        let Some(m) = self.menu.as_mut() else { return false };
        let before = (m.chosen, m.sub);
        if let Some(s) = sub {
            m.sub = Some(s);
        } else if let Some(i) = main {
            m.chosen = i;
            let opens = rows[i].item == Item::Label && rows[i].why.is_none();
            m.sub = match (opens, m.sub) {
                (true, Some(s)) => Some(s),
                (true, None) => Some(label_row(label)),
                (false, _) => None,
            };
        }
        before != (m.chosen, m.sub)
    }

    /// A left click while the menu is open (logical): a row does its thing,
    /// anywhere else closes the menu (and does nothing more).
    pub(super) fn menu_click(&mut self, x: f32, y: f32, now: Instant) {
        if !self.menu_holds() {
            return;
        }
        if self.menu.as_ref().is_some_and(|m| m.label_only) {
            match self.menu_at(x, y) {
                Some((_, Some(i))) => self.menu_set_label(LABELS[i]),
                Some((_, None)) => {}
                None => self.menu = None,
            }
            return;
        }
        match self.menu_at(x, y) {
            Some((Some(s), _)) => self.menu_set_label(LABELS[s]),
            Some((None, Some(i))) => {
                if let Some(m) = self.menu.as_mut() {
                    m.chosen = i;
                }
                self.menu_choose(now);
            }
            Some((None, None)) => {}
            None => self.menu = None,
        }
    }

    /// Keys while the menu is open: it has them all, so nothing reaches the
    /// map, the notes, the chat or a box until it closes.
    pub fn menu_key(&mut self, key: &Key, ctrl: bool, shift: bool, alt: bool, now: Instant) {
        if !self.menu_holds() {
            return;
        }
        if self.menu.as_ref().is_some_and(|m| m.label_only) {
            let is_label_toggle = super::caps::key_spec_from_winit(key, ctrl, shift, alt)
                .and_then(|spec| self.actions.resolve(delve::actions::ActionScope::Map, &spec))
                == Some("core.label");
            if is_label_toggle {
                self.menu = None;
                return;
            }
            let Some(m) = self.menu.as_mut() else { return };
            match key {
                Key::Named(NamedKey::Escape) => self.menu = None,
                Key::Named(NamedKey::ArrowDown) => m.chosen = (m.chosen + 1).min(LABELS.len() - 1),
                Key::Named(NamedKey::ArrowUp) => m.chosen = m.chosen.saturating_sub(1),
                Key::Named(NamedKey::Enter) => {
                    let chosen = m.chosen;
                    self.menu_set_label(LABELS[chosen]);
                }
                Key::Character(c) if !ctrl && !alt && matches!(c.as_str(), "1" | "2" | "3" | "4") => {
                    let idx = (c.as_bytes()[0] - b'1') as usize;
                    self.menu_set_label(LABELS[idx]);
                }
                _ => {}
            }
            return;
        }
        let rows = self.menu_rows();
        let label = self.menu_label();
        if opens_menu(key, shift) {
            self.menu = None;
            return;
        }
        let Some(m) = self.menu.as_mut() else { return };
        let last = rows.len().saturating_sub(1);
        match key {
            Key::Named(NamedKey::Escape) => {
                if m.sub.take().is_none() {
                    self.menu = None;
                }
            }
            Key::Named(NamedKey::ArrowDown) => match &mut m.sub {
                Some(s) => *s = (*s + 1).min(LABELS.len() - 1),
                None => m.chosen = (m.chosen + 1).min(last),
            },
            Key::Named(NamedKey::ArrowUp) => match &mut m.sub {
                Some(s) => *s = s.saturating_sub(1),
                None => m.chosen = m.chosen.saturating_sub(1),
            },
            Key::Named(NamedKey::ArrowRight) => {
                if m.sub.is_none() && rows.get(m.chosen).is_some_and(|r| r.item == Item::Label && r.why.is_none()) {
                    m.sub = Some(label_row(label));
                }
            }
            Key::Named(NamedKey::ArrowLeft) => m.sub = None,
            Key::Named(NamedKey::Enter) => match m.sub {
                Some(s) => self.menu_set_label(LABELS[s]),
                None => self.menu_choose(now),
            },
            _ => {}
        }
    }

    /// Does the chosen row: a greyed one says why and stays open; Set label
    /// opens its list; the rest close the menu and act on its card.
    fn menu_choose(&mut self, now: Instant) {
        let rows = self.menu_rows();
        let label = self.menu_label();
        let (Some(m), Some(on)) = (self.menu.clone(), self.menu_selection()) else { return };
        let Some(row) = rows.get(m.chosen) else { return };
        if let Some(why) = &row.why {
            let text = if m.group == Some(Group::Siblings) && why == SIBLING_WHY {
                "siblings aren't linked to this thought; open it to change its links".to_string()
            } else {
                format!("Can't: {why}")
            };
            self.say(text, true);
            return;
        }
        if row.item == Item::Label {
            if let Some(menu) = self.menu.as_mut() {
                menu.sub = Some(menu.sub.unwrap_or(label_row(label)));
            }
            return;
        }
        self.menu = None;
        match row.item {
            Item::Unlink => {
                self.selection = on;
                self.delete_selected(now);
            }
            Item::Go => self.go(&m.id, now, true),
            Item::Properties => {
                self.open_properties();
            }
            Item::OpenFile => {
                if let Some(path) = self.graph.get(&m.id).and_then(|t| t.path.clone()) {
                    self.note_links.open_file = Some(path);
                }
            }
            Item::SetHome => self.set_home(&m.id, now),
            Item::Copy => {
                // The window copies it and says whether that worked.
                let title = self.graph.get(&m.id).map(|t| t.title.clone()).unwrap_or_default();
                self.copied = Some(title);
            }
            Item::Archive => {
                self.selection = Selection::Center;
                self.archive_centre(now, "Choose Archive again");
            }
            Item::Label => {}
        }
    }

    /// A row in the label list (right-click submenu or standalone `Ctrl+L`
    /// picker): sets that label as the user's own (one `Ctrl+Z`). On an
    /// exposure/inference link, choosing `DOCUMENTED` says why and leaves the
    /// picker open without writing.
    fn menu_set_label(&mut self, label: Label) {
        let (Some(m), Some(on)) = (self.menu.clone(), self.menu_selection()) else { return };
        if label == Label::Documented {
            if let Some(why) = self.menu_documented_refusal() {
                self.say(why, true);
                return;
            }
        }
        match m.group {
            None if m.label_only => {
                let t = self.thought();
                if t.label == label && !t.label_by_agent {
                    self.menu = None;
                    return;
                }
                self.menu = None;
                let focus = self.focus.clone();
                self.done(crate::write::set_label(&self.graph, &focus, label));
            }
            None | Some(Group::Siblings) => {}
            Some(_) => {
                self.menu = None;
                self.selection = on;
                self.set_selected_label(label);
            }
        }
    }

    /// The bar's MENU / LABEL group while the menu or standalone label picker is open (`bar.rs`).
    pub(super) fn menu_keys(&self) -> Option<(&'static str, String)> {
        let m = self.menu.as_ref()?;
        if m.label_only {
            return Some(("LABEL", "↑↓ choose · 1 2 3 4 pick · Enter sets it · Esc closes".into()));
        }
        let words = match (m.group, m.sub) {
            (_, Some(_)) => "↑↓ choose a label · Enter sets it · ← back · Esc closes the list",
            (Some(g), None) if g != Group::Siblings => "↑↓ choose · → label list · Enter picks · Esc closes the menu",
            _ => "↑↓ choose · Enter picks · Esc closes the menu",
        };
        Some(("MENU", words.into()))
    }

    /// Standalone `Ctrl+L` label picker: `PAGE LABEL` or `LINK LABEL` header,
    /// 4 numbered rows (`1`–`4`), `ON`/`AGENT'S` tags, and exposure/inference
    /// dimming on `DOCUMENTED`.
    fn label_picker_quads(&mut self, gpu: &Gpu, p: &Placed, m: &Menu) -> Vec<Quad> {
        let label = self.menu_label();
        let known = self.menu_known();
        let doc_blocked = match known {
            Some(crate::graph::Known::Exposure) => Some("NOT ON EXPOSURE"),
            Some(crate::graph::Known::Inference) => Some("NOT ON INFERENCE"),
            _ => None,
        };
        let title = self.graph.get(&m.id).map(|t| t.title.clone()).unwrap_or_default();
        let prefix = if m.group.is_none() { "PAGE LABEL" } else { "LINK LABEL" };
        let header = if title.is_empty() { prefix.to_string() } else { format!("{prefix} · {title}") };
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let (look, c) = (self.look(), self.ctx());
        quads.extend(look.menu(&c, p.main));
        let (head, _) = self.fitted(gpu, &header, LOOK_SMALL, p.main.w - 32.0);
        self.put(&mut quads, &head, p.main.x + 16.0, p.main.y + 10.0, t.ink2, 1.0);
        let (now, agents) = label.unwrap_or((Label::None, false));
        for (i, (l, r)) in LABELS.iter().zip(&p.rows).enumerate() {
            if i == m.chosen {
                quads.extend(look.row_lit(&c, *r));
            }
            let blocked = *l == Label::Documented && doc_blocked.is_some();
            let digit = self.text(gpu, &(i + 1).to_string(), LOOK_SMALL);
            self.put(&mut quads, &digit, r.x + 12.0, r.y + (r.h - digit.h) / 2.0, t.ink2, 1.0);
            let tag = if blocked {
                doc_blocked.map(|w| (w, t.ink2))
            } else {
                match (*l == now, agents) {
                    (true, true) => Some(("AGENT'S", t.agent)),
                    (true, false) => Some(("ON", t.ink2)),
                    _ => None,
                }
            };
            let tag_w = match tag {
                Some((tag_str, colour)) => {
                    let shown = self.text(gpu, tag_str, LOOK_SMALL);
                    self.put(&mut quads, &shown, r.right() - 12.0 - shown.w, r.y + (r.h - shown.h) / 2.0, colour, 1.0);
                    shown.w + 16.0
                }
                None => 0.0,
            };
            let (word, colour, word_look) = if blocked {
                (l.word(), t.ink2, LOOK_SMALL)
            } else if *l == Label::None {
                ("No label", t.ink, LOOK_ROW)
            } else {
                (l.word(), super::draw::label_ink(&t, *l), LOOK_SMALL)
            };
            let (shown, _) = self.fitted(gpu, word, word_look, (r.w - 44.0 - tag_w).max(20.0));
            self.put(&mut quads, &shown, r.x + 32.0, r.y + (r.h - shown.h) / 2.0, colour, 1.0);
        }
        quads
    }

    /// The menu, drawn like the model picker: the board's colour, the focus
    /// colour's edge, the chosen row raised with a focus bar.
    pub(super) fn menu_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        if !self.menu_holds() {
            return Vec::new();
        }
        let Some(p) = self.menu_placed() else { return Vec::new() };
        let Some(m) = self.menu.clone() else { return Vec::new() };
        if m.label_only {
            return self.label_picker_quads(gpu, &p, &m);
        }
        let rows = self.menu_rows();
        let label = self.menu_label();
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let (look, c) = (self.look(), self.ctx());
        let panel = |quads: &mut Vec<Quad>, r: Rect| quads.extend(look.menu(&c, r));
        let lit = |quads: &mut Vec<Quad>, r: Rect| quads.extend(look.row_lit(&c, r));
        panel(&mut quads, p.main);
        let what = match m.group {
            None => "THIS PAGE",
            Some(Group::Parents) => "PARENT",
            Some(Group::Children) => "CHILD",
            Some(Group::Jumps) => "JUMP",
            Some(Group::Siblings) => "BESIDE IT",
        };
        let keys = if m.group.is_some_and(|g| g != Group::Siblings) { "↑↓ → ENTER · ESC" } else { "↑↓ ENTER · ESC" };
        let (head, _) = self.fitted(gpu, &format!("{what} · {keys}"), LOOK_SMALL, p.main.w - 32.0);
        self.put(&mut quads, &head, p.main.x + 16.0, p.main.y + 10.0, t.ink2, 1.0);
        for (i, (row, r)) in rows.iter().zip(&p.rows).enumerate() {
            if i == m.chosen {
                lit(&mut quads, *r);
            }
            let tag_w = match &row.tag {
                Some(tag) => {
                    let (shown, _) = self.fitted(gpu, tag, LOOK_SMALL, r.w * 0.45);
                    self.put(&mut quads, &shown, r.right() - 12.0 - shown.w, r.y + (r.h - shown.h) / 2.0, t.ink2, 1.0);
                    shown.w + 16.0
                }
                None => 0.0,
            };
            // The row's icon (in a look that draws one) in its words' ink,
            // and the words after the icon column.
            let colour = if row.why.is_some() { t.dim } else { t.ink };
            let room = look.menu_icon_room();
            if let Some(icon) = super::action_icons::item_icon(row.item) {
                let square = Rect::new(r.x + 12.0, r.y + (r.h - MENU_ICON_SIDE) / 2.0, MENU_ICON_SIDE, MENU_ICON_SIDE);
                quads.extend(look.menu_icon(&c, square, icon, colour));
            }
            let (words, _) = self.fitted(gpu, &row.words, LOOK_ROW, r.w - 24.0 - room - tag_w);
            self.put(&mut quads, &words, r.x + 12.0 + room, r.y + (r.h - words.h) / 2.0, colour, 1.0);
        }
        if let Some(note) = self.menu_note() {
            let (shown, _) = self.fitted(gpu, note, LOOK_SMALL, p.main.w - 32.0);
            let y = p.main.y + HEAD_H + rows.len() as f32 * ROW_H + (NOTE_H - shown.h) / 2.0;
            self.put(&mut quads, &shown, p.main.x + 16.0, y, t.ink2, 1.0);
        }
        if let (Some((area, subs)), Some(chosen)) = (&p.sub, m.sub) {
            panel(&mut quads, *area);
            for (i, (l, r)) in LABELS.iter().zip(subs).enumerate() {
                if i == chosen {
                    lit(&mut quads, *r);
                }
                let (now, agents) = label.unwrap_or((Label::None, false));
                let tag = match (*l == now, agents) {
                    (true, true) => Some(("AGENT'S", t.agent)),
                    (true, false) => Some(("ON", t.ink2)),
                    _ => None,
                };
                let tag_w = match tag {
                    Some((tag, colour)) => {
                        let shown = self.text(gpu, tag, LOOK_SMALL);
                        self.put(&mut quads, &shown, r.right() - 12.0 - shown.w, r.y + (r.h - shown.h) / 2.0, colour, 1.0);
                        shown.w + 16.0
                    }
                    None => 0.0,
                };
                let (word, colour) = match l {
                    Label::None => ("No label", t.ink),
                    _ => (l.word(), super::draw::label_ink(&t, *l)),
                };
                let (shown, _) = self.fitted(gpu, word, if *l == Label::None { LOOK_ROW } else { LOOK_SMALL }, r.w - 24.0 - tag_w);
                self.put(&mut quads, &shown, r.x + 12.0, r.y + (r.h - shown.h) / 2.0, colour, 1.0);
            }
        }
        quads
    }

    /// `delve shot --menu card|hub|label|label-link|label-page|sibling`: the
    /// menu or standalone label picker open (nothing written).
    pub fn shot_menu(&mut self, what: &str, now: Instant) -> Result<(), String> {
        if matches!(what, "label-link" | "label-page") {
            let on = match what {
                "label-page" => Selection::Center,
                _ => match self.selection {
                    Selection::Cell(g, i) if g != Group::Siblings => Selection::Cell(g, i),
                    _ => self.shot_card()?,
                },
            };
            self.menu = None;
            self.selection = on;
            self.toggle_label_picker(now);
            if self.menu.is_none() {
                return Err(format!("--menu {what}: the label picker couldn't open there"));
            }
            return Ok(());
        }
        let on = match what {
            "hub" => Selection::Center,
            "card" | "label" => match self.selection {
                Selection::Cell(g, i) if g != Group::Siblings => Selection::Cell(g, i),
                _ => self.shot_card()?,
            },
            "sibling" => self.layout.group(Group::Siblings).and_then(|g| g.stations.first().map(|st| Selection::Cell(Group::Siblings, st.index))).ok_or("--menu sibling needs a page with siblings shown")?,
            _ => return Err(format!("--menu takes card, hub, label, label-link, label-page or sibling, not '{what}'")),
        };
        self.selection = on;
        self.menu_for_selection(now);
        if self.menu.is_none() {
            return Err("--menu: the menu couldn't open there".into());
        }
        if what == "label" {
            let at = self.menu_rows().iter().position(|r| r.item == Item::Label).ok_or("--menu label: no label row")?;
            if let Some(m) = self.menu.as_mut() {
                m.chosen = at;
            }
            self.menu_key(&Key::Named(NamedKey::ArrowRight), false, false, false, now);
        }
        Ok(())
    }
}

/// The label list's first chosen row: the link's label now.
fn label_row(label: Option<(Label, bool)>) -> usize {
    let now = label.map(|(l, _)| l).unwrap_or(Label::None);
    LABELS.iter().position(|l| *l == now).unwrap_or(0)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod icon_tests;
