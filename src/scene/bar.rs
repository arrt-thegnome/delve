//! The bottom bar grouped by job (decision log
//! "Delve's bottom bar is grouped by job…"). On the map the buttons sit in
//! five fixed groups, always in the same order and place: PAGE (what edits
//! the page or its link), MOVE (where you go), AI (in agent violet: ask,
//! agent, expand, chat, debrief, runs, review, plus accept/put back),
//! OPEN (guide, health, settings, files), and VIEW (timeline, lineage,
//! sides, pdf, like this). Every other mode (a box, the notes, the chat, an
//! answer, the settings, writing, the menu) is one group named for it.
//!
//! Since Nov 27 2026 the groups are drawn as the machine panel's banks of
//! keycaps (`panel.rs`): each key shows its word, with its key under it. A
//! group's Ctrl keys come last and show an explicit
//! `^` prefix (`^N`, `^L`, `^⇧E`) so they never read like bare keys. An action the selection can't take is drawn dim, not hidden, so
//! nothing moves: it doesn't lift, and pressing it (or its key) says why on
//! the panel's screen, with the refusal the key already gives (or
//! `Btn::why` where the key did nothing before).
//!
//! When the banks don't fit, optional extras drop first, then PAGE's tail,
//! then AI's tail, then OPEN's tail down to F1 guide, then VIEW's caps (L,
//! then T, and the bank with them, so T and L show at 1440 wide), then the
//! rest of OPEN and MOVE; a remaining group always keeps one (`drop_one`).

use super::*;

/// Which job a group does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    /// PAGE: edits the page, its link or what's held.
    Page,
    /// MOVE: goes somewhere, or moves the keys.
    Move,
    /// AI: agent and AI actions (ask, agent, expand, chat, debrief, runs, review, accept, put back).
    Ai,
    /// OPEN: opens guide, health, settings, files beside the map.
    Open,
    /// Every other mode's one group.
    Mode,
    /// VIEW (step 6.7b): what takes the map's place, T and L; on the
    /// map right of OPEN, and the timeline's own.
    View,
    /// The explainer player's four banks (`player_pane.rs`): STEP, PLAY,
    /// SOUND and SHARE.
    #[cfg_attr(not(feature = "explainer"), allow(dead_code))]
    Step,
    #[cfg_attr(not(feature = "explainer"), allow(dead_code))]
    Play,
    #[cfg_attr(not(feature = "explainer"), allow(dead_code))]
    Sound,
    #[cfg_attr(not(feature = "explainer"), allow(dead_code))]
    Share,
}

impl Job {
    /// One of the player's banks.
    pub fn player(self) -> bool {
        matches!(self, Job::Step | Job::Play | Job::Sound | Job::Share)
    }
}

/// One button: its key (two for an arrow pair) and its word. `room` is the
/// widest word its place takes (Del's "unlink" and "archive"), so the key
/// after it stays put when the word changes. `dim`: the selection can't
/// take it; `why` says so where its key would say nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Btn {
    pub keys: Vec<String>,
    pub word: String,
    pub room: Option<&'static str>,
    pub dim: bool,
    pub why: Option<String>,
    pub action: Option<String>,
}

impl Btn {
    pub(super) fn new(key: &str, word: &str) -> Btn {
        Btn { keys: vec![key.to_string()], word: word.to_string(), room: None, dim: false, why: None, action: None }
    }

    pub(super) fn action_btn(action: &str, key: Option<&str>, word: &str) -> Btn {
        Btn {
            keys: key.map(|k| vec![k.to_string()]).unwrap_or_default(),
            word: word.to_string(),
            room: None,
            dim: false,
            why: None,
            action: Some(action.to_string()),
        }
    }

    /// Dim when `dim`; the key's own refusal says why.
    fn dim(mut self, dim: bool) -> Btn {
        self.dim = dim;
        self
    }

    /// Dim when `dim`, saying `why` (the key alone would say nothing).
    pub(super) fn why(mut self, dim: bool, why: &str) -> Btn {
        if dim {
            self.dim = true;
            self.why = Some(why.to_string());
        }
        self
    }

    fn why_opt(mut self, why: Option<String>) -> Btn {
        if let Some(w) = why {
            self.dim = true;
            self.why = Some(w);
        }
        self
    }

    fn room(mut self, room: &'static str) -> Btn {
        self.room = Some(room);
        self
    }

    /// A Ctrl key: grouped at the end of its bank with a `^` prefix.
    pub fn ctrl(&self) -> bool {
        !self.keys.is_empty() && self.keys.iter().all(|k| k.starts_with("Ctrl+"))
    }
}

/// A group's item: a button, or words that aren't a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Btn(Btn),
    Words(String),
    /// A reading, not a key (the player's "12/26 step", "1.5× 1:32"): the
    /// value over what it is. `id` names it for the drop order.
    #[cfg_attr(not(feature = "explainer"), allow(dead_code))]
    Readout { big: String, small: String, id: &'static str },
}

/// A group: its job, its tag and its items, Ctrl keys last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarGroup {
    pub job: Job,
    pub tag: String,
    pub items: Vec<Item>,
}

impl BarGroup {
    pub(super) fn new(job: Job, tag: &str, items: Vec<Btn>) -> BarGroup {
        BarGroup { job, tag: tag.to_string(), items: items.into_iter().map(Item::Btn).collect() }
    }

    pub fn buttons(&self) -> impl Iterator<Item = &Btn> {
        self.items.iter().filter_map(|i| if let Item::Btn(b) = i { Some(b) } else { None })
    }
}

/// How a key shows on its button: Ctrl keys carry an explicit `^` prefix
/// (`^N`, `^L`, `^E`, `^⇧E`) so they never visually collide with bare
/// letters (`L`, `T`), Shift shows as `⇧`, Backspace as `Bksp` (its `⌫` is
/// a tiny boxed cross at 12 px). Enter stays a word: the fonts have no `↵`.
pub fn face(key: &str, _under_ctrl: bool) -> String {
    key.replace("Ctrl+", "^").replace("Shift+", "⇧").replace("Backspace", "Bksp")
}

/// A mode's hints ("Enter starts it · Esc closes · Ctrl+M next model") as
/// one group, word first, its Ctrl keys moved to the end (in order).
pub fn mode_group(tag: &str, hints: &str) -> BarGroup {
    let mut plain = Vec::new();
    let mut ctrl = Vec::new();
    for part in hints.split(" · ") {
        match caps::hint(part) {
            caps::Hint::Keys(keys, what) => {
                let b = Btn { keys: keys.iter().map(|k| k.to_string()).collect(), word: what.to_string(), room: None, dim: false, why: None, action: None };
                if b.ctrl() { ctrl.push(Item::Btn(b)) } else { plain.push(Item::Btn(b)) }
            }
            caps::Hint::Words(words) => plain.push(Item::Words(words.to_string())),
        }
    }
    plain.extend(ctrl);
    BarGroup { job: Job::Mode, tag: tag.to_string(), items: plain }
}

/// The lineage view's key, plain L (its cap on the VIEW bank).
pub const LINEAGE_KEY: &str = "L";

/// OPEN keeps this many caps (`F1 guide`) while the map's
/// VIEW bank still shows (step 9.7c).
const OPEN_BEFORE_VIEW: usize = 1;

/// `groups` without the action cap `action_id`.
pub fn without_cap(groups: &[BarGroup], action_id: &str) -> Vec<BarGroup> {
    let mut out = groups.to_vec();
    for g in &mut out {
        g.items.retain(|i| !matches!(i, Item::Btn(b) if b.action.as_deref() == Some(action_id)));
    }
    out
}

/// `groups` without OPEN's files cap (10.2b-2) and VIEW's pdf cap (10.2d-1),
/// which show only where the other keys draw as they would without them
/// (`panel.rs`, `plan_banks`).
pub fn without_files_cap(groups: &[BarGroup]) -> Vec<BarGroup> {
    without_cap(&without_cap(groups, "core.toggle_files"), "core.toggle_pdf_cover")
}

/// Drops one item: optional extras first, then PAGE's tail, then AI's tail,
/// then OPEN's tail down to `F1 guide`, then VIEW's caps (L, then T, and
/// the bank with them, so T and L show at 1440 wide), then the web
/// reader's WEB bank (PgUp off scroll's cap, then `link`, then `try
/// again`; `back` stays), then remaining OPEN
/// and MOVE, then a mode's group (the timeline's VIEW among them), keeping
/// one in each remaining bank. A dropped cap's key still works.
/// False when nothing can go.
pub fn drop_one(groups: &mut Vec<BarGroup>) -> bool {
    if groups.iter().any(|g| g.job.player()) {
        return drop_player(groups);
    }
    for id in ["core.toggle_files", "core.toggle_like_this", "core.toggle_pdf_cover", "core.toggle_sides"] {
        for g in groups.iter_mut().filter(|g| matches!(g.job, Job::View | Job::Open) && g.items.len() > 1) {
            if let Some(i) = g.items.iter().position(|b| matches!(b, Item::Btn(b) if b.action.as_deref() == Some(id))) {
                g.items.remove(i);
                return true;
            }
        }
    }
    if let Some(g) = groups.iter_mut().find(|g| g.job == Job::Page && g.items.len() > 1) {
        g.items.pop();
        return true;
    }
    if let Some(g) = groups.iter_mut().find(|g| g.job == Job::Ai && g.items.len() > 1) {
        g.items.pop();
        return true;
    }
    let view = groups.iter().any(|g| g.job == Job::View);
    if let Some(g) = groups.iter_mut().find(|g| view && g.job == Job::Open && g.items.len() > OPEN_BEFORE_VIEW) {
        g.items.pop();
        return true;
    }
    if groups.iter().any(|g| g.job == Job::Open) {
        if let Some(i) = groups.iter().position(|g| g.job == Job::View) {
            if groups[i].items.len() > 1 {
                groups[i].items.pop();
            } else {
                groups.remove(i);
            }
            return true;
        }
    }
    // The web reader's bank (10.10b-2d-1): PgUp off scroll's cap, then the
    // link cap (Tab still works), then try again (R does too), then what's
    // before back, which never drops.
    if let Some(g) = groups.iter_mut().find(|g| g.job == Job::Mode && g.tag == "WEB") {
        for item in &mut g.items {
            if let Item::Btn(b) = item {
                if b.keys.len() > 2 && b.keys.last().is_some_and(|k| k == "PgUp") {
                    b.keys.pop();
                    return true;
                }
            }
        }
        for key in ["Tab", "R"] {
            if let Some(i) = g.items.iter().position(|i| matches!(i, Item::Btn(b) if b.keys == [key])) {
                g.items.remove(i);
                return true;
            }
        }
        if g.items.len() > 1 {
            g.items.remove(g.items.len() - 2);
            return true;
        }
    }
    for jobs in [&[Job::Page][..], &[Job::Ai], &[Job::Open], &[Job::Move], &[Job::Mode, Job::View]] {
        if let Some(g) = groups.iter_mut().find(|g| jobs.contains(&g.job) && g.items.len() > 1) {
            g.items.pop();
            return true;
        }
    }
    false
}

/// The player's drop order, least used first (mock-up A): last, replay,
/// quieter and louder as a pair, slower and faster as a pair, back, close,
/// then the step's readout and the speed's. Each bank keeps next, shots,
/// auto, sound and export; their keys still work when a cap drops.
const PLAYER_DROP: [&[&str]; 8] = [&["End"], &["R"], &["↓", "↑"], &["<", ">"], &["←"], &["Esc"], &["step"], &["speed"]];

fn drop_player(groups: &mut [BarGroup]) -> bool {
    let named = |item: &Item, names: &[&str]| match item {
        Item::Btn(b) => b.keys.first().is_some_and(|k| names.contains(&k.as_str())),
        Item::Readout { id, .. } => names.contains(id),
        Item::Words(_) => false,
    };
    for names in PLAYER_DROP {
        if groups.iter().any(|g| g.items.iter().any(|i| named(i, names))) {
            for g in groups.iter_mut() {
                g.items.retain(|i| !named(i, names));
            }
            return true;
        }
    }
    false
}

impl Scene {
    /// The bar's groups for what has the keys now. In LOCAL, each key
    /// that would start a paid model call is dimmed in place, saying why
    /// (`line.rs`).
    pub(crate) fn bar_groups(&self) -> Vec<BarGroup> {
        let mut groups = self.bar_groups_lit();
        self.apply_local_dimming(&mut groups);
        groups
    }

    fn apply_local_dimming(&self, groups: &mut [BarGroup]) {
        if self.local() {
            for g in groups {
                for item in &mut g.items {
                    if let Item::Btn(b) = item {
                        if let Some(why) = self.local_key_refusal(g.job, &g.tag, b) {
                            b.dim = true;
                            b.why = Some(why);
                        }
                    }
                }
            }
        }
    }

    /// The streamlined 5-action map bar drawn while collapsed (`!deck_expanded`).
    pub(super) fn slim_map_groups(&self) -> Vec<BarGroup> {
        if self.actions.bar().hidden {
            return Vec::new();
        }
        let slim_ids = [
            "core.ask",
            "core.agent",
            "core.notes",
            "core.toggle_chat",
            "core.toggle_debrief",
        ];
        let items: Vec<Btn> = slim_ids.iter().filter_map(|id| self.map_button_for(id)).collect();
        let mut groups = if items.is_empty() { Vec::new() } else { vec![BarGroup::new(Job::Page, "THIS PAGE", items)] };
        self.apply_local_dimming(&mut groups);
        groups
    }

    /// LOCAL's refusal for button `b` in a group (its job and tag), when that
    /// button would start a paid model call or network plugin action.
    fn local_key_refusal(&self, job: Job, tag: &str, b: &Btn) -> Option<String> {
        use super::line::Spend;
        let chat = || self.chat_model();
        // An empty chat box: Enter only opens the selection and Shift+Enter
        // has nothing to run, both free, so neither is dimmed.
        let typed = self.chat_typed();
        if let Some(action_id) = b.action.as_deref() {
            match action_id {
                "core.ask" => return self.local_refusal(Spend::Ask, &self.ask_model),
                "core.agent" => return self.local_refusal(Spend::Agent, &self.agent_model()),
                "core.expand" => return self.local_refusal(Spend::Expand, &self.expand_model),
                id if id.starts_with("plugin.") => {
                    if let Some(pa) = self.actions.plugin_action(id) {
                        return self.plugin_action_local_refusal(&pa.spec);
                    }
                }
                _ => return None,
            }
        }
        let key = b.keys.first().map(String::as_str)?;
        match (job, tag, key) {
            (Job::Mode, "CHAT", "Enter" | "Shift+Enter") if !typed => None,
            (Job::Page | Job::Ai, _, "?") => self.local_refusal(Spend::Ask, &self.ask_model),
            (Job::Page | Job::Ai, _, "/") => self.local_refusal(Spend::Agent, &self.agent_model()),
            (Job::Page | Job::Ai, _, "Ctrl+Shift+E") => self.local_refusal(Spend::Expand, &self.expand_model),
            (Job::Mode, "CHAT", "Enter") => self.local_refusal(Spend::Chat, &chat()),
            (Job::Mode, "CHAT", "Shift+Enter") => self.local_refusal(Spend::Reply, &self.agent_model()),
            (Job::Mode, "HEALTH", "Shift+G") => self.local_refusal(Spend::Garden, &self.garden_model()),
            _ => None,
        }
    }

    /// Effective kind string of the focused page (`custom_kind`, or `what.word()`, or `"thing"`).
    pub fn focused_kind(&self) -> &str {
        let t = self.thought();
        t.custom_kind
            .as_deref()
            .filter(|k| !k.is_empty())
            .unwrap_or_else(|| {
                let w = t.what.word();
                if w.is_empty() { "thing" } else { w }
            })
    }

    /// Refusal message if a plugin action's `scope = "kind:<k>"` does not match the focused page.
    pub fn plugin_action_scope_refusal(&self, spec: &delve::plugin::ActionSpec) -> Option<String> {
        let scope = spec.scope.as_deref()?;
        let want = scope.strip_prefix("kind:")?;
        let actual = self.focused_kind();
        if actual.eq_ignore_ascii_case(want) {
            None
        } else {
            Some(format!("{}: only applies to '{}' pages (this page is '{}')", spec.label, want, actual))
        }
    }

    /// Refusal message if a plugin action requires network while LOCAL / `DELVE_LOCAL` is active.
    pub fn plugin_action_local_refusal(&self, spec: &delve::plugin::ActionSpec) -> Option<String> {
        if spec.requires_network && (self.local() || delve::plugin::is_local_mode()) {
            let line_key = self.actions.key_for("core.toggle_line").unwrap_or(super::line::KEY);
            Some(format!(
                "LOCAL: {} requires network access, and nothing goes over the network while LOCAL. {line_key} goes back on LINE",
                spec.label
            ))
        } else {
            None
        }
    }

    fn bar_groups_lit(&self) -> Vec<BarGroup> {
        let hints = self.mode_hints();
        // A pane's own groups (`side_pane.rs`): the debrief's keys dimmed
        // where its stop can't take them, HEALTH's paid question in words,
        // the player's banks.
        if let Some(groups) = self.side_pane_mode_groups(hints.as_ref().map(|(tag, h)| (*tag, h.as_str()))) {
            return groups;
        }
        match hints {
            // A view in the map's place: its own banks (`cover.rs`).
            Some((tag, _)) if self.cover_hints().is_some_and(|(cover, _)| cover == tag) => self.cover_mode_groups(),
            // Page mode: its line, then the map's banks, aimed at the selection.
            Some(("PAGE", hints)) => std::iter::once(mode_group("PAGE", &hints)).chain(self.map_groups()).collect(),
            Some((tag, hints)) => vec![mode_group(tag, &hints)],
            None => self.map_groups(),
        }
    }

    /// Every mode but the map's: its group's tag and its hints, word after
    /// key ("Enter starts it"), split on " · ".
    pub(super) fn mode_hints(&self) -> Option<(&'static str, String)> {
        // The right-click menu, over everything (`modal.rs`).
        if let Some(hints) = self.modal_first_hints() {
            return Some(hints);
        }
        // A view in the map's place has every key while it's open.
        if let Some(hints) = self.cover_hints() {
            return Some(hints);
        }
        // The run log, the model list or a box (`modal.rs`).
        if let Some(hints) = self.modal_hints() {
            return Some(hints);
        }
        // HEALTH, the settings, the debrief or the chat (`side_pane.rs`).
        if let Some(hints) = self.side_pane_hints() {
            return Some(hints);
        }
        let hints: (&str, String) = match () {
            () if self.edit_find_open() => ("FIND", "Enter next · Shift+Enter prev · Esc close".into()),
            () if self.pick_open() && self.pick_files() => ("LINK", "↑↓ choose · Enter puts in ![[name]] · Esc leaves the text".into()),
            () if self.pick_open() => ("LINK", "↑↓ choose · Enter puts in [[Name]] · Esc leaves the text".into()),
            () if self.edit.is_some() => ("WRITING", "Esc saves · [[ links a page · Ctrl+V paste · Ctrl+A all".into()),
            // (In page mode Esc gives the keys back to the links list.)
            () if self.props_active() && self.props_in_page() =>("PROPERTIES", "Tab next field · Enter saves · Ctrl+Z undo · Esc back to the list".into()),
            () if self.props_active() => ("PROPERTIES", "Tab next field · Enter saves · Ctrl+Z undo · Esc closes".into()),
            () if self.notes_have_keys() => {
                let enter = match self.notes_target().map(|t| &t.what) {
                    Some(super::reading::Target::Link(_)) => " · Enter go there",
                    Some(super::reading::Target::Url(_)) => " · Enter open link",
                    Some(super::reading::Target::Source(_)) => " · Enter light its ticks",
                    Some(super::reading::Target::File(_)) => " · Enter open the file",
                    Some(super::reading::Target::PdfCite(_)) => " · Enter open PDF",
                    Some(super::reading::Target::SourceLink(link)) => link.enter_hint(),
                    None => "",
                };
                // (Files among the steps only where the text has one.)
                let has_files = self.notes.as_ref().is_some_and(|n| n.targets.iter().any(|t| matches!(t.what, super::reading::Target::File(_))));
                let steps = if has_files { "links, sources and files" } else { "links and sources" };
                let tab = match (self.board_title_shown(), self.page_mode_on()) {
                    (true, false) => "Tab What's running · Esc back to the map",
                    (false, false) => "Tab back to the map",
                    // (Page mode: the keys go back to the links list.)
                    (true, true) => "Tab What's running · Esc back to the list",
                    (false, true) => "Tab back to the list",
                };
                ("NOTES", format!("↑↓ scroll · ←→ {steps}{enter} · {tab}"))
            }
            () if self.board_has_keys() => {
                let space = if self.board.board_squeezed {
                    super::draw::BOARD_SQUEEZED
                } else if self.settings.folded.is(crate::settings::Fold::Board) {
                    "Space opens What's running"
                } else {
                    "Space folds What's running"
                };
                ("BOARD", format!("{space} · Tab back to the map · Esc back to the map · click its title: the same"))
            }
            // Page mode with the list holding the keys (`page_mode.rs`).
            () if self.page_mode_on() => return self.page_hints(),
            () => return None,
        };
        Some(hints)
    }

    /// Builds one map button for `id` (from `ActionRegistry`), returning `None` if hidden
    /// or conditionally absent on the current page.
    fn map_button_for(&self, id: &str) -> Option<Btn> {
        if self.actions.bar().hide.iter().any(|h| h == id) {
            return None;
        }
        self.map_button_raw(id)
    }

    /// Builds one map button for `id` ignoring `[bar] hide`, shared by the map bar
    /// and Command Palette availability checks.
    pub(super) fn map_button_raw(&self, id: &str) -> Option<Btn> {
        use delve::actions::CoreAction;
        let key = self.actions.key_for(id);
        if let Some(core) = CoreAction::from_id(id) {
            let t = self.thought();
            let sel = self.selection;
            let centre = sel == Selection::Center;
            let fold = self.fold_selected();
            let sibling = matches!(sel, Selection::Cell(Group::Siblings, _)) || fold;
            let child = matches!(sel, Selection::Cell(Group::Children, _)) && !fold;
            let file = t.kind == Kind::Thought;
            let selected = self.selected_id(sel);
            let held = self.hold.as_deref().filter(|hid| self.graph.get(hid).is_some());
            let back = self.history.iter().any(|hid| *hid != self.focus && self.graph.get(hid).is_some());
            let up_why = if self.depth().is_some() { "Library is the top; there's no level above it" } else { "This page has no way up to Library" };
            let debrief = self.board.agents.cards.iter().chain(self.board.runs.iter()).any(super::debrief_pane::readable);
            let btn = match core {
                CoreAction::Ask => Btn::action_btn(id, key, "ask"),
                CoreAction::Agent => Btn::action_btn(id, key, "agent"),
                // The palette's Del row says the same word (`del_says`).
                CoreAction::Delete => Btn::action_btn(id, key, self.del_says().0).dim(if centre { !file } else { sibling }).room("archive"),
                CoreAction::Rename => Btn::action_btn(id, key, "rename").dim(!file),
                CoreAction::Accept => {
                    if !selected.as_deref().is_some_and(|sid| self.can_accept(sid)) {
                        return None;
                    }
                    Btn::action_btn(id, key, "accept")
                }
                CoreAction::PutBack => {
                    if !(centre && t.proposed) {
                        return None;
                    }
                    Btn::action_btn(id, key, "put back")
                }
                CoreAction::Expand => Btn::action_btn(id, key, "expand"),
                CoreAction::Label => {
                    let unlabelled = centre && (!file || (t.label == Label::None && !t.what.takes_label()));
                    // A crux link takes no label (7.6b-3b): dimmed, saying so.
                    let crux = self.crux_link_selected();
                    Btn::action_btn(id, key, "label").dim(sibling || unlabelled).why(crux, super::desk::CRUX_LINE)
                }
                CoreAction::Write => Btn::action_btn(id, key, "write").dim(!file),
                CoreAction::Stance => Btn::action_btn(id, key, "for/against").dim(!child).why(self.crux_link_selected(), super::desk::CRUX_LINE),
                CoreAction::Question => Btn::action_btn(id, key, "question").dim(!centre || !file || question_refused(t.what).is_some()),
                CoreAction::Hold => Btn::action_btn(id, key, if held.is_some() && held == selected.as_deref() { "let go" } else { "copy" }).room("let go").dim(fold),
                CoreAction::DropHeld => {
                    held?;
                    Btn::action_btn(id, key, "paste link")
                }
                CoreAction::Add => Btn::action_btn(id, key, "add"),
                CoreAction::Back => Btn::action_btn(id, key, "back").why(!back, "No visit history to go back to yet (− climbs up a level)"),
                CoreAction::LevelUp => Btn::action_btn(id, key, "up").why(!self.can_go_up(), up_why),
                CoreAction::Notes => Btn::action_btn(id, key, "notes"),
                CoreAction::LevelDown => Btn::action_btn(id, key, "down").why(self.next_down().is_none(), "Nothing to come back down to; − goes up first"),
                CoreAction::OpenFind => Btn::action_btn(id, key, "find"),
                CoreAction::ToggleChat => Btn::action_btn(id, key, "chat"),
                CoreAction::ToggleDebrief => Btn::action_btn(id, key, "debrief").dim(!debrief),
                CoreAction::OpenReview => Btn::action_btn(id, key, "review"),
                CoreAction::ToggleRuns => Btn::action_btn(id, key, "runs"),
                CoreAction::ToggleHealth => Btn::action_btn(id, key, "health"),
                CoreAction::ToggleFiles => Btn::action_btn(id, key, "files"),
                CoreAction::ToggleSettings => Btn::action_btn(id, key, "settings"),
                CoreAction::Guide => Btn::action_btn(id, key, "guide"),
                CoreAction::ToggleTimeline => {
                    let refused = self.timeline_refusal();
                    Btn::action_btn(id, key, "timeline").why(refused.is_some(), refused.unwrap_or_default())
                }
                CoreAction::ToggleLineage => {
                    let refused = self.lineage_refusal();
                    Btn::action_btn(id, key, "lineage").why(refused.is_some(), refused.unwrap_or_default())
                }
                CoreAction::ToggleSides => {
                    // At every size since 7.6b-3a (drop_one drops it first).
                    let refused = self.sides_refusal();
                    Btn::action_btn(id, key, "sides").why(refused.is_some(), refused.unwrap_or_default())
                }
                CoreAction::TogglePdfCover => {
                    let refused = self.pdf_cover_refusal();
                    Btn::action_btn(id, key, "pdf").why(refused.is_some(), refused.unwrap_or_default())
                }
                other => Btn::action_btn(id, key, other.label()),
            };
            return Some(btn);
        }
        if let Some(pa) = self.actions.plugin_action(id) {
            let why = self
                .plugin_action_scope_refusal(&pa.spec)
                .or_else(|| self.plugin_action_local_refusal(&pa.spec));
            return Some(Btn::action_btn(id, key, &pa.spec.label).why_opt(why));
        }
        if let Some(wf) = id.strip_prefix("workflow.") {
            return Some(Btn::action_btn(id, key, wf));
        }
        None
    }

    /// The map's groups, driven by `self.actions` (honoring `[bar] hidden`, `hide`, and `[bar.banks]`).
    pub(super) fn map_groups(&self) -> Vec<BarGroup> {
        if self.actions.bar().hidden {
            return Vec::new();
        }
        let t = self.thought();
        let centre = self.selection == Selection::Center;
        let plays = centre && t.work.as_ref().is_some_and(|w| w.playable());

        let build_bank = |job: Job, tag: &str, bank_name: &str, defaults: &[Option<&str>]| -> Option<BarGroup> {
            let mut plain = Vec::new();
            let mut ctrl = Vec::new();
            let mut push_btn = |b: Btn| {
                if b.ctrl() {
                    ctrl.push(b);
                } else {
                    plain.push(b);
                }
            };
            if let Some(custom) = self.actions.bar().banks.get(bank_name) {
                for id in custom {
                    if let Some(b) = self.map_button_for(id) {
                        push_btn(b);
                    }
                }
            } else {
                for entry in defaults {
                    match entry {
                        Some(id) => {
                            if let Some(b) = self.map_button_for(id) {
                                push_btn(b);
                            }
                        }
                        None => {
                            // Fixed non-rebindable MOVE buttons (`Enter`, `Esc`).
                            // Resolved inline below via sentinel markers.
                        }
                    }
                }
            }
            plain.extend(ctrl);
            (!plain.is_empty()).then(|| BarGroup::new(job, tag, plain))
        };

        let page_ids = [
            Some("core.delete"),
            Some("core.rename"),
            Some("core.add"),
            Some("core.write"),
            Some("core.label"),
            Some("core.stance"),
            Some("core.question"),
            Some("core.hold"),
            Some("core.drop_held"),
        ];
        let ai_ids = [
            Some("core.ask"),
            Some("core.agent"),
            Some("core.expand"),
            Some("core.toggle_chat"),
            Some("core.toggle_debrief"),
            Some("core.toggle_runs"),
            Some("core.open_review"),
            Some("core.accept"),
            Some("core.put_back"),
        ];
        let open_ids = [
            Some("core.guide"),
            Some("core.toggle_health"),
            Some("core.toggle_settings"),
            Some("core.toggle_files"),
        ];
        let view_ids = [Some("core.toggle_timeline"), Some("core.toggle_lineage"), Some("core.toggle_sides"), Some("core.toggle_pdf_cover"), Some("core.toggle_like_this")];

        let mut groups = Vec::new();
        if let Some(g) = build_bank(Job::Page, "PAGE", "page", &page_ids) {
            groups.push(g);
        }
        // MOVE: keeps fixed `Enter` (open/play) and `Esc` (centre) in default layout.
        if self.actions.bar().banks.contains_key("move") {
            if let Some(g) = build_bank(Job::Move, "MOVE", "move", &[]) {
                groups.push(g);
            }
        } else {
            let mut plain = Vec::new();
            let mut ctrl = Vec::new();
            let mut push_btn = |b: Btn| {
                if b.ctrl() {
                    ctrl.push(b);
                } else {
                    plain.push(b);
                }
            };
            // On the centre, Enter opens page mode (`page_mode.rs`), in any
            // window (polish 5e); in page mode, a link opens.
            let page = centre && !self.page_mode_on();
            push_btn(if plays {
                Btn::new("Enter", "play")
            } else if page {
                Btn::new("Enter", "open")
            } else {
                Btn::new("Enter", "open").why(centre, "Page mode: ↑↓ choose a link to open")
            });
            for id in ["core.back", "core.level_up", "core.notes"] {
                if let Some(b) = self.map_button_for(id) {
                    push_btn(b);
                }
            }
            push_btn(Btn::new("Esc", "centre"));
            for id in ["core.level_down", "core.open_find"] {
                if let Some(b) = self.map_button_for(id) {
                    push_btn(b);
                }
            }
            plain.extend(ctrl);
            if !plain.is_empty() {
                groups.push(BarGroup::new(Job::Move, "MOVE", plain));
            }
        }
        if let Some(g) = build_bank(Job::Ai, "AI", "ai", &ai_ids) {
            groups.push(g);
        }
        if let Some(g) = build_bank(Job::Open, "OPEN", "open", &open_ids) {
            groups.push(g);
        }
        if let Some(g) = build_bank(Job::View, "VIEW", "view", &view_ids) {
            groups.push(g);
        }
        groups
    }

    /// The dim button on the bar, as it is now (not as last drawn: a box
    /// may have opened since, and a button dropped to fit still counts),
    /// that is this key, if one is: its own why (None when the key's
    /// handler says it).
    pub fn refused_cap(&self, key: &winit::keyboard::Key, ctrl: bool, shift: bool, alt: bool) -> Option<Option<String>> {
        if self.studio_controls_active() || self.studio_is_recording() {
            return None;
        }
        let resolved_action = if self.bar_is_map() {
            caps::key_spec_from_winit(key, ctrl, shift, alt).and_then(|spec| {
                self.actions
                    .resolve(delve::actions::ActionScope::Global, &spec)
                    .or_else(|| self.actions.resolve(delve::actions::ActionScope::Map, &spec))
                    .map(str::to_string)
            })
        } else {
            None
        };
        self.bar_groups().into_iter().flat_map(|g| g.items).find_map(|item| match item {
            Item::Btn(b) if b.dim => {
                let by_action = resolved_action.as_deref().is_some_and(|aid| b.action.as_deref() == Some(aid));
                let by_key = b.keys.iter().any(|k| caps::chord(k).is_some_and(|c| c.is(key, ctrl, shift, alt)));
                (by_action || by_key).then_some(b.why)
            }
            _ => None,
        })
    }

    /// The dim button on the bar for a named `action_id`, if one is dim now.
    pub fn refused_action(&self, action_id: &str) -> Option<Option<String>> {
        if self.studio_controls_active() || self.studio_is_recording() {
            return None;
        }
        self.bar_groups().into_iter().flat_map(|g| g.items).find_map(|item| match item {
            Item::Btn(b) if b.dim && b.action.as_deref() == Some(action_id) => Some(b.why),
            _ => None,
        })
    }

    /// When the panel screen's newest line was last set (to tell whether a key said anything).
    pub fn said_stamp(&self) -> Option<Instant> {
        self.said.as_ref().map(|s| s.until)
    }

    /// After a dim button's key ran: if it said nothing (since `before`),
    /// the button's own why.
    pub fn say_refused(&mut self, refused: Option<Option<String>>, before: Option<Instant>) {
        if let Some(Some(why)) = refused {
            if self.said_stamp() == before {
                self.say(why, true);
            }
        }
    }

    /// The panel screen's newest message now.
    pub fn said_text(&self) -> Option<&str> {
        self.said.as_ref().map(|s| s.text.as_str())
    }

    /// Tests: whether what's said is said as an error.
    #[cfg(test)]
    pub fn said_error(&self) -> bool {
        self.said.as_ref().is_some_and(|s| s.error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::caps::{test_scene, Bar};
    use delve_render::shared_gpu::test_gpu as gpu;

    fn words(g: &BarGroup) -> Vec<String> {
        g.buttons().map(|b| b.word.clone()).collect()
    }

    fn btn<'a>(groups: &'a [BarGroup], key: &str) -> &'a Btn {
        groups.iter().flat_map(|g| g.buttons()).find(|b| b.keys.iter().any(|k| k == key)).unwrap_or_else(|| panic!("no {key}"))
    }

    /// Every map hint is in a group, the groups always in the same order,
    /// and each action in the same group whatever is selected.
    #[test]
    fn the_map_groups_are_fixed() {
        let (mut scene, dir) = test_scene("groups", 2560.0, 1400.0);
        let mut seen: Vec<(String, Job)> = Vec::new();
        for sel in [Selection::Center, Selection::Cell(Group::Children, 0), Selection::Cell(Group::Jumps, 0), Selection::Cell(Group::Siblings, 0), Selection::Cell(Group::Parents, 0)] {
            scene.selection = sel;
            let groups = scene.bar_groups();
            let jobs: Vec<Job> = groups.iter().map(|g| g.job).collect();
            assert_eq!(jobs, [Job::Page, Job::Move, Job::Ai, Job::Open, Job::View], "{sel:?}");
            let tags: Vec<&str> = groups.iter().map(|g| g.tag.as_str()).collect();
            assert_eq!(tags, ["PAGE", "MOVE", "AI", "OPEN", "VIEW"]);
            for g in &groups {
                for b in g.buttons() {
                    for k in &b.keys {
                        assert!(caps::chord(k).is_some(), "{k}");
                        match seen.iter().find(|(key, _)| key == k) {
                            Some((_, job)) => assert_eq!(*job, g.job, "{k} stays in its group"),
                            None => seen.push((k.clone(), g.job)),
                        }
                    }
                }
            }
            // The same buttons in the same order, whatever is selected (the
            // ones that only show when there's something to do aside).
            assert_eq!(words(&groups[1]), ["open", "back", "up", "notes", "centre", "down", "find"]);
            assert_eq!(words(&groups[2]), ["ask", "agent", "expand", "chat", "debrief", "runs", "review"], "AI bank holds agent and review actions");
            assert_eq!(words(&groups[3]), ["guide", "health", "settings", "files"], "OPEN holds F1 guide, health, settings, files");
            assert_eq!(words(&groups[4]), ["timeline", "lineage", "sides", "pdf", "like this"]);
        }
        let page = |scene: &Scene| scene.bar_groups()[0].buttons().map(|b| b.keys[0].clone()).collect::<Vec<_>>();
        scene.selection = Selection::Center;
        let a = page(&scene);
        scene.selection = Selection::Cell(Group::Siblings, 0);
        assert_eq!(a, page(&scene), "PAGE keeps its places");
        for (key, job) in [("Del", Job::Page), ("Ctrl+L", Job::Page), ("Ctrl+Shift+E", Job::Ai), ("Backspace", Job::Move), ("Ctrl+K", Job::Move), ("Tab", Job::Move), ("Ctrl+,", Job::Open), ("Ctrl+G", Job::Open), ("Ctrl+Shift+A", Job::Ai)] {
            assert_eq!(seen.iter().find(|(k, _)| k == key).map(|(_, j)| *j), Some(job), "{key}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ctrl keys come last in each group, and each Ctrl cap shows an
    /// explicit `^` prefix (`^⇧E`, `^,`).
    #[test]
    fn ctrl_shows_once_per_group() {
        let (mut scene, dir) = test_scene("ctrl", 2560.0, 1400.0);
        let mut all = scene.bar_groups();
        scene.toggle_chat();
        all.extend(scene.bar_groups());
        scene.toggle_chat();
        scene.find = Some(Find::new(Mode::Ask));
        all.extend(scene.bar_groups());
        for g in &all {
            let ctrl: Vec<bool> = g.items.iter().map(|i| matches!(i, Item::Btn(b) if b.ctrl())).collect();
            let first = ctrl.iter().position(|c| *c);
            if let Some(first) = first {
                assert!(ctrl[first..].iter().all(|c| *c), "{}: Ctrl keys together at the end: {:?}", g.tag, g.items);
            }
            for b in g.buttons() {
                for k in &b.keys {
                    assert!(!face(k, b.ctrl()).contains("Ctrl"), "{k}");
                }
            }
        }
        assert_eq!(face("Ctrl+Shift+E", true), "^⇧E");
        assert_eq!(face("Backspace", false), "Bksp");
        assert_eq!(face("Ctrl+,", true), "^,");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ctrl_caps_carry_explicit_caret_prefix() {
        assert_eq!(face("Ctrl+N", true), "^N");
        assert_eq!(face("Ctrl+L", true), "^L");
        assert_eq!(face("Ctrl+Shift+E", true), "^⇧E");
        assert_eq!(face("Ctrl+,", true), "^,");
        assert_eq!(face("Ctrl+Enter", true), "^Enter");
        assert_eq!(face("Ctrl+Backspace", true), "^Bksp");
        assert_eq!(face("L", false), "L");
        assert_eq!(face("T", false), "T");
        assert_eq!(face("F2", false), "F2");
        assert_eq!(face("Del", false), "Del");
        assert_eq!(face("Backspace", false), "Bksp");
        assert_ne!(face("Ctrl+L", true), face("L", false));
    }

    /// Dimmed where the key already refuses: a question on a hunch, unlink
    /// on a sibling, archive on a topic, up a level at the Library.
    #[test]
    fn dimming_follows_the_refusals() {
        let (mut scene, dir) = test_scene("dim", 2560.0, 1400.0);
        let now = Instant::now();
        // On a claim's centre: question, label, write, archive all lit.
        let g = scene.bar_groups();
        for key in ["Ctrl+/", "Ctrl+L", "Ctrl+E", "Del", "F2", "-", "Backspace"] {
            assert!(!btn(&g, key).dim, "{key} lit on a claim");
        }
        // (Enter on the centre opens page mode since polish 5d: lit at 2560.)
        assert!(btn(&g, "Ctrl+;").dim && !btn(&g, "Enter").dim && !btn(&g, "Esc").dim);
        // A question on a cell: refused (questions are set on the centre).
        scene.selection = Selection::Cell(Group::Children, 0);
        let g = scene.bar_groups();
        assert!(btn(&g, "Ctrl+/").dim && !btn(&g, "Ctrl+;").dim && !btn(&g, "Enter").dim);
        assert_eq!(btn(&g, "Del").word, "unlink");
        // Unlink on a sibling.
        scene.selection = Selection::Cell(Group::Siblings, 0);
        let g = scene.bar_groups();
        assert!(btn(&g, "Del").dim && btn(&g, "Ctrl+L").dim);
        scene.delete_selected(now);
        assert!(scene.said_text().is_some_and(|s| s.contains("aren't linked")), "the key says why");
        // A hunch: Ctrl+/ dim, and its key refuses.
        std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: hunch\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\nA hunch.\n").unwrap();
        scene.reload();
        scene.selection = Selection::Center;
        let g = scene.bar_groups();
        assert!(btn(&g, "Ctrl+/").dim);
        assert!(scene.refuse_question());
        // A topic: archive, rename, write dim (thought files only).
        scene.go("topic", now, true);
        let g = scene.bar_groups();
        let kind = scene.thought().kind;
        assert_eq!(btn(&g, "Del").dim, kind != Kind::Thought);
        // The Library: up a level dim, with its why; label and question dim
        // (the README isn't a thought file), and their keys refuse.
        scene.go(graph::ROOT, now, true);
        let g = scene.bar_groups();
        assert!(btn(&g, "-").dim);
        assert!(btn(&g, "-").why.as_deref().is_some_and(|w| w.contains("top")));
        assert!(btn(&g, "Ctrl+L").dim && btn(&g, "Ctrl+/").dim);
        scene.cycle_label();
        assert!(scene.said_text().is_some_and(|s| s.contains("README")), "{:?}", scene.said_text());
        // The bar as it is now decides, not as last drawn: with a box open
        // the map's dim buttons don't answer its keys.
        use winit::keyboard::Key;
        assert_eq!(scene.refused_cap(&Key::Character("-".into()), false, false, false), Some(Some(btn(&g, "-").why.clone().unwrap())));
        scene.start_ask_box();
        assert_eq!(scene.refused_cap(&Key::Character("-".into()), false, false, false), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Dimming never moves a button: the same rects, lit or dim.
    #[test]
    fn dimming_moves_nothing() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = test_scene("still", 2560.0, 1400.0);
        scene.set_deck_expanded(true);
        let now = Instant::now();
        let rects = |scene: &Scene| scene.caps.iter().filter(|c| c.id.bar == Bar::Bottom).map(|c| (c.id.label.clone(), c.rect)).collect::<Vec<_>>();
        scene.selection = Selection::Cell(Group::Jumps, 0);
        scene.frame(&gpu, now);
        let a = rects(&scene);
        scene.selection = Selection::Cell(Group::Siblings, 0);
        scene.frame(&gpu, now);
        let b = rects(&scene);
        assert_eq!(a, b);
        assert!(scene.caps.iter().any(|c| c.dim && c.id.label == "Del"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A row that doesn't fit drops optional extras first, then from the end
    /// of PAGE, then AI, then OPEN down to guide, then VIEW (L, then T, and
    /// the bank), then remaining OPEN and MOVE; no older group ever goes.
    #[test]
    fn a_narrow_bar_drops_from_the_end_of_this_page() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = test_scene("narrow", 2560.0, 1400.0);
        scene.set_deck_expanded(true);
        let now = Instant::now();
        scene.frame(&gpu, now);
        let full = scene.bar_shown.clone();
        assert_eq!(without_files_cap(&full), without_files_cap(&scene.bar_groups()), "at 2560 every base cap fits");
        assert_eq!(full[4].job, Job::View);
        for (w, h) in [(1440.0, 900.0), (1440.0, 700.0), (1100.0, 900.0), (560.0, 480.0)] {
            scene.resize(w, h, 1.0);
            scene.frame(&gpu, now);
            let shown = scene.bar_shown.clone();
            let view = shown.iter().find(|g| g.job == Job::View);
            let core: Vec<&BarGroup> = shown.iter().filter(|g| g.job != Job::View).collect();
            assert_eq!(core.len(), 4, "{w}: no older group goes");
            if let Some(view) = view {
                assert!(without_files_cap(&full)[4].items.starts_with(&view.items), "{w}: L drops before T");
            }
            let page = &core[0].items;
            let ai = &core[2].items;
            let open = &core[3].items;
            assert!(full[0].items.starts_with(page), "{w}: PAGE keeps its start");
            assert!(full[2].items.starts_with(ai), "{w}: AI keeps its start");
            // The like this cap (N, 10.1c) and the sides cap (B, 7.6b-3a)
            // are in VIEW at every size and drop first, so VIEW whole here
            // is T and L.
            let whole = without_files_cap(&full)[4].items.len() - 2;
            if view.map_or(0, |v| v.items.len()) < whole {
                assert_eq!(page.len(), 1, "{w}: VIEW's caps go only once PAGE is down to one");
                assert_eq!(ai.len(), 1, "{w}: VIEW's caps go only once AI is down to one");
                assert!(open.len() <= OPEN_BEFORE_VIEW, "{w}: and OPEN to F1 guide");
            }
            if open.len() < without_files_cap(&full)[3].items.len() {
                assert_eq!(page.len(), 1, "{w}: OPEN drops only once PAGE is down to one");
                assert_eq!(ai.len(), 1, "{w}: OPEN drops only once AI is down to one");
            }
            if open.len() < OPEN_BEFORE_VIEW {
                assert!(view.is_none(), "{w}: OPEN's F1 drops only once VIEW is gone");
            }
            if core[1].items.len() < full[1].items.len() {
                assert_eq!(open.len(), 1, "{w}: MOVE drops only once OPEN is down to one");
            }
            for c in &scene.caps {
                assert!(c.rect.right() <= w, "{w}: {} inside", c.id.label);
            }
        }
        // Dropping by hand: OPEN's files cap, like this (N), pdf (V), sides (B),
        // PAGE down to one, AI down to one, OPEN down to F1 guide, then L, then T
        // (and VIEW with it), then MOVE.
        let mut g = scene.bar_groups();
        assert!(drop_one(&mut g));
        assert_eq!(words(&g[3]).last().map(String::as_str), Some("settings"), "OPEN's files cap first");
        assert!(drop_one(&mut g));
        assert_eq!(words(&g[4]), ["timeline", "lineage", "sides", "pdf"], "then the like this cap");
        assert!(drop_one(&mut g));
        assert_eq!(words(&g[4]), ["timeline", "lineage", "sides"], "then the pdf cap");
        assert!(drop_one(&mut g));
        assert_eq!(words(&g[4]), ["timeline", "lineage"], "then the sides cap");
        let full = g.clone();
        assert!(drop_one(&mut g));
        assert_eq!(g[0].items.len() + 1, full[0].items.len(), "PAGE's last first");
        assert_eq!(g[1..], full[1..], "nothing else");
        while g[0].items.len() > 1 {
            assert!(drop_one(&mut g));
        }
        assert_eq!(g[4], full[4], "VIEW whole while PAGE drops");
        while g[2].items.len() > 1 {
            assert!(drop_one(&mut g));
        }
        assert_eq!(g[4], full[4], "VIEW whole while AI drops");
        assert!(drop_one(&mut g) && drop_one(&mut g));
        assert_eq!(words(&g[3]).len(), OPEN_BEFORE_VIEW, "then OPEN's tail (settings, health)");
        assert_eq!(g[4], full[4], "VIEW still whole");
        assert!(drop_one(&mut g));
        assert_eq!(words(&g[4]), ["timeline"], "then L");
        assert!(drop_one(&mut g));
        assert_eq!(g.len(), 4, "then T, and the empty bank");
        assert!(drop_one(&mut g));
        assert_eq!(g[1].items.len() + 1, full[1].items.len(), "then MOVE");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 6.8a test 9: at 1440 wide (900 and 700 tall) the map's bar shows
    /// VIEW's T and L caps: older, less-used caps drop before them.
    #[test]
    fn the_view_caps_show_at_1440() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = test_scene("view-1440", 1440.0, 900.0);
        scene.set_deck_expanded(true);
        let now = Instant::now();
        for (w, h) in [(1440.0, 900.0), (1440.0, 700.0), (2548.0, 1402.0)] {
            scene.resize(w, h, 1.0);
            scene.frame(&gpu, now);
            let view = scene.bar_shown.iter().find(|g| g.job == Job::View).unwrap_or_else(|| panic!("{w}x{h}: VIEW dropped"));
            let keys: Vec<&str> = view.buttons().map(|b| b.keys[0].as_str()).collect();
            // The sides cap (B) and like this cap (N) fit at 1440×900 and 2548×1402;
            // at 700 tall (one row of keys) they drop first, keeping T and L.
            let want: &[&str] = match (w, h) {
                (_, 700.0) => &["T", LINEAGE_KEY],
                _ => &["T", LINEAGE_KEY, "B", "N"],
            };
            assert_eq!(keys, want, "{w}x{h}");
            for key in ["T", LINEAGE_KEY] {
                let cap = scene.caps.iter().find(|c| c.id.label == key && c.rect.x > 0.0).unwrap_or_else(|| panic!("{w}x{h}: no {key} cap drawn"));
                assert!(cap.rect.right() <= w, "{w}x{h}: {key} inside");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The VIEW bank on the map (step 6.7b): right of OPEN, T then L. T
    /// is dim where the centre has no timeline, its why the timeline's
    /// refusal; lit where it has one.
    #[test]
    fn the_view_bank_holds_timeline_and_lineage() {
        let (mut scene, dir) = test_scene("view", 2560.0, 1400.0);
        let now = Instant::now();
        for id in ["claim", "jump"] {
            scene.go(id, now, true);
            // (The library's own refusal: the scene's goes through the bar.)
            let refusal = delve::timeline::refusal(&scene.graph, &scene.focus, None);
            let groups = scene.bar_groups();
            let view = groups.last().unwrap();
            assert_eq!(view.tag, "VIEW", "{id}: VIEW is last, right of OPEN");
            let caps: Vec<&Btn> = view.buttons().collect();
            assert_eq!(caps[0].keys, ["T"]);
            assert_eq!(caps[1].keys, [LINEAGE_KEY]);
            assert_eq!(caps[0].dim, refusal.is_some(), "{id}");
            assert_eq!(caps[0].why.as_deref(), refusal, "{id}: T's why is the timeline's refusal");
            assert!(!groups.iter().filter(|g| g.job == Job::Open).flat_map(|g| g.buttons()).any(|b| b.keys[0] == LINEAGE_KEY), "OPEN no longer holds L");
        }
        scene.go("jump", now, true);
        assert!(delve::timeline::refusal(&scene.graph, "jump", None).is_some(), "a page with no children or parents has no timeline");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The narrow board keeps sync on its own row where the window has
    /// the height (1100 x 900), and on the agent's row at 560 x 480.
    #[test]
    fn the_narrow_board_has_a_sync_row_when_tall() {
        assert_eq!(plex::narrow_board_rows(900.0), 2);
        assert_eq!(plex::narrow_board_rows(720.0), 2);
        assert_eq!(plex::narrow_board_rows(719.0), 1);
        assert_eq!(plex::narrow_board_rows(480.0), 1);
    }

    /// Keys drop in the fitting order, by hand: optional extras, then PAGE to
    /// its first, then AI to its first, then OPEN down to guide, then VIEW,
    /// then remaining OPEN and MOVE to its first, then nothing.
    #[test]
    fn keys_drop_this_page_then_open_then_move() {
        let (scene, dir) = test_scene("order", 2560.0, 1400.0);
        let full = scene.bar_groups();
        let mut g = full.clone();
        // Each drop, as the group it came from (a bank that goes counts as
        // its last key going).
        let mut order = Vec::new();
        let len = |g: &[BarGroup], tag: &str| g.iter().find(|x| x.tag == tag).map_or(0, |x| x.items.len());
        let tags: Vec<String> = full.iter().map(|x| x.tag.clone()).collect();
        loop {
            let before: Vec<usize> = tags.iter().map(|t| len(&g, t)).collect();
            if !drop_one(&mut g) {
                break;
            }
            order.push((0..tags.len()).find(|&i| len(&g, &tags[i]) < before[i]).unwrap());
        }
        // Optional extras first (files, N, V, B); then PAGE; then AI; then
        // OPEN's tail (settings, health); then VIEW (L, then T, and the bank);
        // then remaining OPEN and MOVE.
        assert_eq!(tags, ["PAGE", "MOVE", "AI", "OPEN", "VIEW"]);
        let keys: Vec<&str> = full[4].buttons().map(|b| b.keys[0].as_str()).collect();
        assert_eq!(keys, ["T", LINEAGE_KEY, "B", "V", "N"]);
        let open_tail: Vec<&str> = full[3].buttons().skip(OPEN_BEFORE_VIEW).map(|b| b.word.as_str()).collect();
        assert_eq!(open_tail, ["health", "settings", "files"]);
        // Optional extras first (files, N, V, B), then PAGE, then AI, then OPEN's tail (settings, health),
        // then VIEW (L, T), then MOVE.
        let expect: Vec<usize> = [3, 4, 4, 4]
            .into_iter()
            .chain(std::iter::repeat_n(0, full[0].items.len() - 1))
            .chain(std::iter::repeat_n(2, full[2].items.len() - 1))
            .chain([3, 3, 4, 4])
            .chain(std::iter::repeat_n(3, OPEN_BEFORE_VIEW - 1))
            .chain(std::iter::repeat_n(1, full[1].items.len() - 1))
            .collect();
        assert_eq!(order, expect);
        assert_eq!(g.len(), 4, "VIEW went");
        assert!(g.iter().zip(&full).all(|(a, b)| a.items.len() == 1 && a.items[0] == b.items[0]), "each keeps its first");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Mode groups are word first, titled with the mode.
    #[test]
    fn modes_are_one_group_word_first() {
        let g = mode_group("CHAT", "Enter sends · Ctrl+J closes the chat · arrows move on the map");
        assert_eq!(g.tag, "CHAT");
        assert_eq!(g.items[0], Item::Btn(Btn::new("Enter", "sends")));
        assert_eq!(g.items[1], Item::Words("arrows move on the map".into()));
        assert_eq!(g.items[2], Item::Btn(Btn::new("Ctrl+J", "closes the chat")));
    }
}
