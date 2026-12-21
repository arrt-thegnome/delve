//! Agent pages folded on long buses, so agents' pages don't crowd the
//! map. On a bus of children, jumps or
//! siblings with more than `LONG_BUS` pages, the pages an agent made that
//! The user hasn't accepted (`Thought::proposed`) go into one cell at the end
//! of the bus, "+14 FROM AGENTS", and the bus's badge says so. A bus of 9
//! or fewer is drawn as before, and a single page is never folded.
//!
//! Parents never fold: they're the way up (the trail and the scale bar
//! climb them), and a page with more than 9 is rare.
//!
//! Never folded away: the page you came from, the selected page and the
//! pages on the trail. Once kept on a page, a page stays kept until you
//! leave it, so the bus doesn't jump under the pointer.
//!
//! Enter or a click on the fold cell unfolds that bus until you leave the
//! page; A (or the settings' Agent pages row) shows every agent page
//! everywhere, kept in the settings file, and A again folds them. Search,
//! the review list, the Navigator and `--focus` reach every page as before:
//! the fold is only on the die.
//!
//! The cell sits in the bus's list as a stand-in entry (`FOLD_ID`, never a
//! page's id), so layout, arrows and clicks treat it as a cell; everything
//! that acts on a page skips it (`selected_id` gives none for it).

use std::collections::HashSet;

use super::Scene;
use crate::gpu::Quad;
use crate::graph::{Graph, Neighbour, Stance};
use crate::looks::{Look, Outline, Plate, PlateInks, PlateState};
use crate::plex::{Group, Selection};
use crate::theme::{contrast, Rgb, Theme};

/// The fold cell's plate is drawn this much (at most) dimmer than a
/// page's: as faint as `FOLD_ALPHA_LEAST`, and only as faint as keeps its
/// words 4.5:1 and its edge 3:1 on the die's darkest and lightest ground
/// in the look's palette (`fold_alpha`).
pub const FOLD_ALPHA_LEAST: f32 = 0.6;

fn over(fg: Rgb, bg: Rgb, a: f32) -> Rgb {
    [0, 1, 2].map(|i| (fg[i] as f32 * a + bg[i] as f32 * (1.0 - a)).round() as u8)
}

/// The contrasts that matter on a fold plate drawn at `a` over the die
/// (its colour and its dots' fill): its words (the plate's tag ink,
/// which every look draws straight on its plate) on its ground, its edge
/// on the die. Each as (what, ratio, needed).
pub fn fold_contrasts(t: &Theme, inks: PlateInks, a: f32) -> Vec<(&'static str, f32, f32)> {
    let mut out = Vec::new();
    for ground in [t.die, t.die_fill] {
        let fill = over(inks.fill, ground, a);
        out.push(("words", contrast(inks.ink2, fill), 4.5));
        out.push(("edge", contrast(over(inks.edge, ground, a), ground), 3.0));
    }
    out
}

/// How strongly the fold's plate is drawn in this look: the faintest
/// step from `FOLD_ALPHA_LEAST` to full at which its words and edge still
/// read, at rest and pointed at (full when none does).
pub fn fold_alpha(look: &dyn Look, t: &Theme) -> f32 {
    let states = [false, true].map(|hovered| look.plate_inks(t, PlateState { selected: false, hovered, ringed: false, proposed: true }));
    let holds = |a: f32| states.iter().all(|inks| fold_contrasts(t, *inks, a).iter().all(|(_, r, need)| r >= need));
    (0..=8).map(|i| FOLD_ALPHA_LEAST + (1.0 - FOLD_ALPHA_LEAST) * i as f32 / 8.0).find(|a| holds(*a)).unwrap_or(1.0)
}

/// The fold cell's stand-in id: no page's id starts with `+` (ids are
/// file names made from titles).
pub const FOLD_ID: &str = "+from-agents";

/// A bus longer than this folds its agent pages (one constant, shared with
/// the health report's hot buses).
pub use crate::graph::LONG_BUS;

/// The buses that fold (not parents: the way up).
pub const FOLDS: [Group; 3] = [Group::Children, Group::Jumps, Group::Siblings];

/// What the fold holds on the page you're on.
#[derive(Debug, Clone, Default)]
pub struct Fold {
    /// Buses unfolded by their cell, until you leave the page.
    pub unfolded: HashSet<Group>,
    /// Pages kept out of the fold on this page (the one you came from,
    /// any you selected), until you leave it.
    pub kept: HashSet<String>,
    /// The pages each bus folded, in its order (by `Group::ALL`'s order).
    pub folded: [Vec<String>; 4],
    /// Every child, before folding: the hub counts for, against and
    /// "led to" from these.
    pub children: Vec<Neighbour>,
    /// When each bus's cell last lit for an agent page landing in it (by
    /// `Group::ALL`'s order), until you leave the page.
    pub lit: [Option<std::time::Instant>; 4],
}

impl Fold {
    pub fn count(&self, group: Group) -> usize {
        self.folded[at(group)].len()
    }

    /// When the bus's cell last lit for an arrival (None: it hasn't here).
    pub fn landed(&self, group: Group) -> Option<std::time::Instant> {
        self.lit[at(group)]
    }
}

/// How lit the fold cell is `p` of the way through its light (0 to 1):
/// full at once, easing out to rest.
pub fn light_level(p: f32) -> f32 {
    (1.0 - p.clamp(0.0, 1.0)).powi(2)
}

/// The page on show and each bus's pages (by `at`), shown and folded.
pub(super) struct Buses {
    focus: String,
    ids: [Vec<String>; 4],
}

fn at(group: Group) -> usize {
    Group::ALL.iter().position(|g| *g == group).unwrap_or(0)
}

/// Folds `list`'s agent pages into one stand-in cell, when the bus is
/// long and two or more would go; `keep` says which stay. The cell goes
/// last, or (children) last before those against, so the layout's For
/// and Against sections stay as they were. Gives the pages folded.
pub fn fold_list(list: &mut Vec<Neighbour>, graph: &Graph, keep: impl Fn(&str) -> bool) -> Vec<String> {
    fold_list_with_threshold(list, graph, LONG_BUS, keep)
}

/// Folds `list`'s agent pages into one stand-in cell when `list.len() > threshold`
/// and two or more would go.
pub fn fold_list_with_threshold(list: &mut Vec<Neighbour>, graph: &Graph, threshold: usize, keep: impl Fn(&str) -> bool) -> Vec<String> {
    if list.len() <= threshold {
        return Vec::new();
    }
    let goes = |n: &Neighbour| graph.get(&n.id).is_some_and(|t| t.proposed) && !keep(&n.id);
    if list.iter().filter(|n| goes(n)).count() < 2 {
        return Vec::new();
    }
    let (folded, mut shown): (Vec<Neighbour>, Vec<Neighbour>) = std::mem::take(list).into_iter().partition(goes);
    let place = shown.iter().position(|n| n.stance == Stance::Against).unwrap_or(shown.len());
    shown.insert(place, stand_in());
    *list = shown;
    folded.into_iter().map(|n| n.id).collect()
}

fn stand_in() -> Neighbour {
    Neighbour::new(FOLD_ID)
}

impl Scene {
    /// Folds this page's long buses (from `relayout`, once the lists are
    /// sorted). The trail, the centre and the kept pages stay.
    pub(super) fn fold_buses(&mut self) {
        self.fold.folded = Default::default();
        self.fold.children = self.neighbours.children.clone();
        if self.settings.agent_pages {
            return;
        }
        let path: HashSet<&str> = self.path.iter().map(String::as_str).collect();
        let kept = &self.fold.kept;
        // At a debrief page stop, the run's pages stay out (`connects.rs`).
        let run = self.run_pages_shown();
        let keep = |id: &str| id == self.focus || path.contains(id) || kept.contains(id) || run.contains(id);
        let n = &mut self.neighbours;
        for group in FOLDS {
            if self.fold.unfolded.contains(&group) {
                continue;
            }
            let list = match group {
                Group::Children => &mut n.children,
                Group::Jumps => &mut n.jumps,
                Group::Siblings => &mut n.siblings,
                Group::Parents => continue,
            };
            let threshold = self.layout_cfg.bus_fold_threshold;
            self.fold.folded[at(group)] = if threshold == LONG_BUS {
                fold_list(list, &self.graph, keep)
            } else {
                fold_list_with_threshold(list, &self.graph, threshold, keep)
            };
        }
    }

    /// The page on show and every page on each of its buses, shown or
    /// folded, for `fold_arrivals` after a reload.
    pub(super) fn buses(&self) -> Buses {
        let ids = Group::ALL.map(|group| self.list(group).iter().map(|n| n.id.clone()).chain(self.fold.folded[at(group)].iter().cloned()).collect());
        Buses { focus: self.focus.clone(), ids }
    }

    /// After a reload (`Scene::reload`): a bus whose fold took in a page it
    /// didn't hold before, on the same page, lights its cell once (the user,
    /// Nov 29 2026: "one light per arrival"). An ordinary reload lights
    /// nothing; with motion off nothing lights (the count changing is the
    /// sign).
    pub(super) fn fold_arrivals(&mut self, before: &Buses, now: std::time::Instant) {
        // Another page now (the one the user was on went), or nothing moves:
        // no arrival to show.
        if !self.signals_traces_on() || self.focus != before.focus {
            return;
        }
        for group in FOLDS {
            let i = at(group);
            // New to the bus, not only new to the fold: a bus that turns
            // long folds the agent pages it already had, and that's no
            // arrival.
            if self.fold.folded[i].iter().any(|id| !before.ids[i].contains(id)) {
                self.fold.lit[i] = Some(now);
            }
        }
    }

    /// `delve shot --motion fold --at MS`: the first folded bus's cell lit
    /// MS ago, as when an agent page lands in it.
    pub fn shot_fold_light(&mut self, start: std::time::Instant) -> Result<(), String> {
        let group = FOLDS.into_iter().find(|g| self.fold.count(*g) > 0).ok_or("--motion fold needs a bus that folds agent pages (the Library's topics, or try --focus with a long bus)")?;
        self.fold.lit[at(group)] = Some(start);
        Ok(())
    }

    /// How lit `group`'s fold cell is now for an arrival (0 at rest).
    fn fold_landed(&self, group: Group) -> f32 {
        match self.fold.landed(group).filter(|_| self.signals_traces_on()) {
            Some(start) => crate::motion::playing(start, self.frame_now, crate::motion::FOLD_LIGHT).map_or(0.0, light_level),
            None => 0.0,
        }
    }

    /// The selection is the fold cell.
    pub fn fold_selected(&self) -> bool {
        self.fold_at(self.selection)
    }

    /// `selection` is a fold cell.
    pub fn fold_at(&self, selection: Selection) -> bool {
        matches!(selection, Selection::Cell(group, index) if self.list(group).get(index).is_some_and(|n| n.id == FOLD_ID))
    }

    /// Says what the fold cell is, for a key that needs a page. True when
    /// the fold cell is selected (and the key does nothing more).
    pub(super) fn refuse_on_fold(&mut self) -> bool {
        if !self.fold_selected() {
            return false;
        }
        self.say("That's the fold of agent pages, not a page: Enter shows them, A shows every agent page".into(), true);
        true
    }

    /// Enter or a click on a fold cell: its bus unfolds until you leave
    /// the page. The first page that was folded is selected, where the
    /// cell was; their traces draw in (the relayout's one-shot motion).
    pub(super) fn unfold(&mut self, group: Group) {
        let count = self.fold.count(group);
        let Some(first) = self.fold.folded[at(group)].first().cloned() else { return };
        self.fold.unfolded.insert(group);
        self.selection = Selection::Center;
        self.relayout();
        self.select(group, &first);
        let word = group.name().to_lowercase();
        self.say(format!("{count} agent page{} shown in {word} here · A shows them everywhere", if count == 1 { "" } else { "s" }), false);
    }

    /// A (or the settings' Agent pages row): every agent page shown, or
    /// folded again on long buses; kept for next time. The selection stays
    /// on its page (kept out of the fold).
    pub fn toggle_agent_pages(&mut self) {
        self.settings.agent_pages = !self.settings.agent_pages;
        let selected = self.selected_id(self.selection).map(|id| (self.selection, id));
        if let Some((_, id)) = &selected {
            self.fold.kept.insert(id.clone());
        }
        // Showing all: a bus unfolded by its cell needs nothing more;
        // folding again folds those too.
        if !self.settings.agent_pages {
            self.fold.unfolded.clear();
        }
        self.relayout();
        if let Some((Selection::Cell(group, _), id)) = selected {
            self.selection = Selection::Center;
            self.select(group, &id);
        }
        let word = if self.settings.agent_pages { "Agent pages shown on every bus · A folds them on long buses" } else { "Agent pages folded on buses of more than 9 · A shows them" };
        self.keep_settings_still(word, true);
    }

    /// The fold cell on its bus: a plain wire (it's no link, so no label's
    /// trace), the look's plate for an agent's page dimmed to
    /// `FOLD_ALPHA` (full when selected, so its ring shows), and its words
    /// whole in the plate's inks: "+14 FROM AGENTS", then what Enter does.
    /// No kind mark: it's no page. `lit`: the pointer's on it (0 to 1);
    /// `cut`: in a cut last row, as a page's plate (`station_quads`).
    pub(super) fn fold_quads(&mut self, gpu: &crate::gpu::Gpu, group: Group, st: &crate::plex::Station, lit: f32, cut: Option<bool>) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let selection = Selection::Cell(group, st.index);
        let selected = self.selection == selection;
        let ringed = selected && self.glide_rect(self.frame_now).is_none();
        let hovered = self.hover == Some(selection);
        let (look, c) = (self.look(), self.ctx());
        // An agent page just landed in it: lit as if pointed at, its plate
        // at full strength and a glow round it, easing out to rest.
        let landed = self.fold_landed(group);
        let lit = lit.max(landed);
        let mut bus = super::draw::group_metal(&t, group);
        if lit > 0.0 {
            bus = crate::motion::breathe(bus, t.ink_bright, lit * crate::motion::lift_top(bus, t.ink_bright, crate::motion::HOVER_RATIO));
            quads.extend(look.halo(&c, &[st.port, st.pin], 3.0, bus, lit));
        }
        // On through the mark's place (it has none) to the plate's edge.
        let p = st.plate;
        let m = [st.mark.x + st.mark.w / 2.0, st.mark.y + st.mark.h / 2.0];
        let edge = [m[0].clamp(p.x, p.right()), m[1].clamp(p.y, p.bottom())];
        quads.extend(look.sibling_wire(&c, st.port, st.pin, bus));
        quads.extend(look.sibling_wire(&c, st.pin, edge, bus));
        let state = PlateState { selected, hovered, ringed, proposed: true };
        let inks = look.plate_inks(&t, state);
        let mut plate = look.plate(&c, Plate { rect: p, outline: Outline::Plain, fill: inks.fill, edge: inks.edge, width: inks.width, dashed: false });
        if !selected {
            let rest = fold_alpha(look, &t);
            let a = rest + (1.0 - rest) * landed;
            for q in &mut plate {
                q.tint[3] *= a;
            }
        }
        if landed > 0.0 {
            quads.extend(look.edge(&c, p.inset(-3.0), 0.01, 2.0, t.focus, 0.9 * landed));
            quads.extend(look.edge(&c, p.inset(-7.0), 0.01, 2.0, t.focus, 0.35 * landed));
        }
        quads.extend(plate);
        if let Some(top) = cut {
            quads.extend(look.plate_cut(&c, p, top));
        }
        let count = self.fold.count(group);
        let head = self.label(&format!("+{count} FROM AGENTS"));
        let face = self.label_face(super::LOOK_TAG);
        let bold = crate::text::Look { bold: true, ..face };
        let room = p.w - 16.0;
        let (first, _) = self.fitted(gpu, &head, bold, room);
        let compact = p.h < 60.0;
        // What Enter does, as long as fits (none on a compact plate's
        // second line when even the short one doesn't).
        let hints = [self.label("NOT ACCEPTED · ENTER SHOWS THEM"), self.label("ENTER SHOWS THEM"), self.label("ENTER SHOWS")];
        let px = self.px(face);
        let hint = hints.iter().find(|h| self.text.measure(h, px) <= room * self.scale).cloned();
        let centred = look.plate_words().centred;
        let at_x = |w: f32| if centred { p.x + 8.0 + ((room - w) / 2.0).max(0.0) } else { p.x + 8.0 };
        match hint {
            Some(hint) => {
                let second = self.text(gpu, &hint, face);
                let (y1, y2) = if compact {
                    (p.y + 4.0, p.bottom() - second.h - 5.0)
                } else {
                    let block = first.h + 3.0 + second.h;
                    let y = p.y + ((p.h - block) / 2.0).max(4.0);
                    (y, y + first.h + 3.0)
                };
                self.put(&mut quads, &first, at_x(first.w), y1, inks.ink2, 1.0);
                self.put(&mut quads, &second, at_x(second.w), y2, inks.ink2, 1.0);
            }
            None => {
                let y = p.y + ((p.h - first.h) / 2.0).max(2.0);
                self.put(&mut quads, &first, at_x(first.w), y, inks.ink2, 1.0);
            }
        }
        quads
    }

    /// `delve shot --select SIDE:ID`: that page selected, kept out of the
    /// fold (as once you've selected it in the window).
    pub fn shot_select_page(&mut self, group: Group, id: &str) -> Result<(), String> {
        self.fold.kept.insert(id.to_string());
        self.relayout();
        if !self.select(group, id) {
            return Err(format!("--select: '{id}' isn't in {} here", group.name().to_lowercase()));
        }
        Ok(())
    }

    /// `delve shot --unfold SIDE`: that bus's fold cell selected and
    /// opened, as Enter on it does.
    pub fn shot_unfold(&mut self, group: Group) -> Result<(), String> {
        let Some(index) = self.list(group).iter().position(|n| n.id == FOLD_ID) else {
            return Err(format!("--unfold: {} folds no agent pages here", group.name().to_lowercase()));
        };
        self.selection = Selection::Cell(group, index);
        self.unfold(group);
        Ok(())
    }

    /// Leaving a page: its unfolded buses and kept pages go; `came_from`
    /// (the page you left, or came up from) is kept on the new one.
    pub(super) fn fold_moved(&mut self, came_from: &str) {
        self.fold.unfolded.clear();
        self.fold.kept.clear();
        self.fold.kept.insert(came_from.to_string());
        self.fold.lit = Default::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph;
    use std::time::{Duration, Instant};

    fn ms(n: u64) -> Instant {
        use std::sync::OnceLock;
        static START: OnceLock<Instant> = OnceLock::new();
        *START.get_or_init(Instant::now) + Duration::from_millis(n)
    }

    /// A library: a topic with `plain` pages of the user under it and
    /// `agents` an agent made (`stances`: the first pages' for/against).
    fn library(name: &str, plain: usize, agents: usize, stances: &[&str]) -> delve::testdir::TestDir {
        let dir = delve::testdir::TestDir::new(&format!("fold-{name}"));
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
        let kids: Vec<String> = (0..plain).map(|i| match stances.get(i) {
            Some(s) => format!("  - t{i:02} | {s}\n"),
            None => format!("  - t{i:02}\n"),
        }).collect();
        std::fs::write(dir.join("pages/topic.md"), format!("---\ntitle: Topic\nparents:\n  - library\nchildren:\n{}---\nA topic.\n", kids.concat())).unwrap();
        for i in 0..plain {
            std::fs::write(dir.join(format!("pages/t{i:02}.md")), format!("---\ntitle: User {i:02}\n---\nText.\n")).unwrap();
        }
        for i in 0..agents {
            std::fs::write(dir.join(format!("pages/a{i:02}.md")), format!("---\ntitle: Agent {i:02}\nfrom: agent\nparents:\n  - topic\n---\nText.\n")).unwrap();
        }
        dir
    }

    fn bus(plain: usize, agents: usize) -> (delve::testdir::TestDir, Scene) {
        // A folder of its own each time (the tests run side by side).
        static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = library(&format!("{plain}-{agents}-{n}"), plain, agents, &[]);
        let mut scene = Scene::new(dir.to_path_buf());
        scene.lens = None;
        scene.motion = false;
        scene.settings_file = dir.join("state/settings");
        scene.resize(2560.0, 1400.0, 1.0);
        scene.go("topic", ms(0), true);
        (dir, scene)
    }

    fn ids(scene: &Scene) -> Vec<String> {
        scene.list(Group::Children).iter().map(|n| n.id.clone()).collect()
    }

    #[test]
    fn a_long_bus_folds_its_agent_pages_into_one_cell_at_the_end() {
        let (_dir, scene) = bus(7, 5);
        let list = ids(&scene);
        assert_eq!(list.len(), 8, "7 of the user's and the fold");
        assert_eq!(list.last().map(String::as_str), Some(FOLD_ID));
        assert_eq!(scene.fold.count(Group::Children), 5);
        assert!(list[..7].iter().all(|id| id.starts_with('t')));
    }

    #[test]
    fn nine_or_fewer_and_a_single_page_never_fold() {
        let (_dir, scene) = bus(5, 4);
        assert_eq!(ids(&scene).len(), 9, "9 pages: drawn as before");
        assert_eq!(scene.fold.count(Group::Children), 0);
        let (_dir, scene) = bus(11, 1);
        assert_eq!(ids(&scene).len(), 12, "one agent page alone stays");
        assert!(!ids(&scene).contains(&FOLD_ID.to_string()));
    }

    #[test]
    fn the_page_you_came_from_and_the_trail_stay() {
        let (_dir, mut scene) = bus(7, 5);
        scene.go("a02", ms(10), true);
        scene.back(ms(20));
        assert_eq!(scene.focus, "topic");
        let list = ids(&scene);
        assert!(list.contains(&"a02".to_string()), "came from it: {list:?}");
        assert_eq!(scene.fold.count(Group::Children), 4);
        // Another page and back by Home: the fold is whole again.
        scene.go(graph::ROOT, ms(30), true);
        scene.go("topic", ms(40), true);
        assert_eq!(scene.fold.count(Group::Children), 5);
    }

    #[test]
    fn enter_on_the_cell_unfolds_its_bus_until_you_leave() {
        let (_dir, mut scene) = bus(7, 5);
        scene.selection = Selection::Cell(Group::Children, 7);
        assert!(scene.fold_selected());
        assert_eq!(scene.selected_id(scene.selection), None, "not a page");
        scene.open_selected(ms(10));
        assert_eq!(scene.focus, "topic", "Enter unfolds; it goes nowhere");
        assert_eq!(ids(&scene).len(), 12);
        assert_eq!(scene.selected_id(scene.selection).as_deref(), Some("a00"), "the first of them, where the cell was");
        scene.go(graph::ROOT, ms(20), true);
        scene.go("topic", ms(30), true);
        assert_eq!(ids(&scene).len(), 8, "folded again on coming back");
    }

    #[test]
    fn the_key_shows_every_agent_page_and_keeps_the_choice() {
        let (dir, mut scene) = bus(7, 5);
        scene.settings_file = dir.join("state/settings");
        scene.toggle_agent_pages();
        assert_eq!(ids(&scene).len(), 12);
        assert!(crate::settings::read(&scene.settings_file, &dir.join("state/pulse")).agent_pages);
        // Folding again keeps the selected agent page out.
        scene.selection = Selection::Cell(Group::Children, 9);
        let picked = scene.selected_id(scene.selection).unwrap();
        scene.toggle_agent_pages();
        let list = ids(&scene);
        assert!(list.contains(&picked) && list.contains(&FOLD_ID.to_string()), "{list:?}");
        assert_eq!(scene.selected_id(scene.selection), Some(picked));
        assert!(!crate::settings::read(&scene.settings_file, &dir.join("state/pulse")).agent_pages);
    }

    #[test]
    fn a_when_the_cell_is_selected_moves_to_the_first_page_it_held() {
        let (_dir, mut scene) = bus(7, 5);
        scene.selection = Selection::Cell(Group::Children, 7);
        scene.toggle_agent_pages();
        assert_eq!(scene.selected_id(scene.selection).as_deref(), Some("a00"), "not whatever slid into its place");
    }

    #[test]
    fn the_hub_counts_folded_children_too() {
        let dir = delve::testdir::TestDir::new("fold-hub");
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
        let kids: String = (0..8).map(|i| format!("  - t{i}\n")).collect();
        std::fs::write(dir.join("pages/topic.md"), format!("---\ntitle: Topic\nchildren:\n{kids}---\n")).unwrap();
        for i in 0..8 {
            std::fs::write(dir.join(format!("pages/t{i}.md")), format!("---\ntitle: User {i}\n---\n")).unwrap();
        }
        for (i, stance) in ["for", "for", "against"].iter().enumerate() {
            std::fs::write(dir.join(format!("pages/a{i}.md")), format!("---\ntitle: Agent {i}\nfrom: agent\nparents:\n  - topic | {stance}\n---\n")).unwrap();
        }
        let mut scene = Scene::new(dir.to_path_buf());
        scene.lens = None;
        scene.go("topic", ms(0), true);
        assert_eq!(scene.fold.count(Group::Children), 3);
        let parts: Vec<String> = scene.center_parts().into_iter().map(|(p, _)| p).collect();
        assert!(parts.iter().any(|p| p == "2 for · 1 against"), "{parts:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn accepting_takes_a_page_out_of_the_fold_at_once() {
        let (_dir, mut scene) = bus(7, 5);
        let result = crate::write::accept(&scene.graph, "a01");
        assert!(result.is_ok(), "{result:?}");
        scene.reload();
        assert_eq!(scene.fold.count(Group::Children), 4);
        assert!(ids(&scene).contains(&"a01".to_string()));
    }

    #[test]
    fn keys_that_need_a_page_say_what_the_cell_is() {
        let (_dir, mut scene) = bus(7, 5);
        scene.selection = Selection::Cell(Group::Children, 7);
        let links = scene.graph.links.len();
        scene.delete_selected(ms(10));
        assert!(scene.said.as_ref().is_some_and(|s| s.error && s.text.contains("fold")));
        scene.cycle_label();
        scene.hold_selected();
        assert!(scene.hold.is_none());
        scene.reload();
        assert_eq!(scene.graph.links.len(), links, "nothing unlinked");
    }

    /// The dimmed plate over the die's darkest and lightest grounds (its
    /// colour and the dots' fill): its words 4.5:1 on it, its edge 3:1 on
    /// the die, in every look and palette, at rest, pointed at and selected.
    #[test]
    fn the_fold_cell_reads_in_every_look_and_palette() {
        use crate::looks;
        use crate::theme::Palette;
        let mut failures = Vec::new();
        let mut alphas = Vec::new();
        for style in looks::Style::ALL {
            let look = looks::shown(style);
            for palette in [Palette::Dark, Palette::Light] {
                let Some(t) = look.palette(palette) else { continue };
                let rest = fold_alpha(look, &t);
                alphas.push(format!("{} {palette:?} {rest:.2}", style.name()));
                for (state, selected, hovered) in [("rest", false, false), ("pointed at", false, true), ("selected", true, false)] {
                    let inks = look.plate_inks(&t, PlateState { selected, hovered, ringed: selected, proposed: true });
                    let a = if selected { 1.0 } else { rest };
                    for (what, ratio, needs) in fold_contrasts(&t, inks, a) {
                        if ratio < needs {
                            failures.push(format!("{} {palette:?} {state}: {what} {ratio:.2}", style.name()));
                        }
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
        // Dimmer than a page in the default look, in both palettes.
        assert!(alphas.iter().filter(|a| a.starts_with("Silicon ")).all(|a| !a.ends_with("1.00")), "{alphas:?}");
        eprintln!("fold plate alphas: {alphas:?}");
    }

    // ---- the user's fold answers, Nov 29 2026 ----

    /// The root keeps folding: the Library's children (the topics) fold
    /// their agent topics like any long bus.
    #[test]
    fn the_root_keeps_folding_its_agent_topics() {
        let dir = delve::testdir::TestDir::new("fold-root");
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
        for i in 0..8 {
            std::fs::write(dir.join(format!("pages/topic-{i}.md")), format!("---\ntitle: Topic {i}\nparents:\n  - library\n---\n")).unwrap();
        }
        for i in 0..3 {
            std::fs::write(dir.join(format!("pages/agent-topic-{i}.md")), format!("---\ntitle: Agent topic {i}\nfrom: agent\nparents:\n  - library\n---\n")).unwrap();
        }
        let mut scene = Scene::new(dir.to_path_buf());
        scene.lens = None;
        scene.settings_file = dir.join("state/settings");
        scene.resize(2560.0, 1400.0, 1.0);
        scene.go(graph::ROOT, ms(0), true);
        assert_eq!(scene.fold.count(Group::Children), 3, "+3 FROM AGENTS");
        assert_eq!(ids(&scene).last().map(String::as_str), Some(FOLD_ID));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `bus`, with motion on as in the window.
    fn moving(plain: usize, agents: usize) -> (delve::testdir::TestDir, Scene) {
        let (dir, mut scene) = bus(plain, agents);
        scene.motion = true;
        scene.ambient = true;
        (dir, scene)
    }

    /// An agent's new page under the topic, as a run writes it.
    fn lands(dir: &std::path::Path, id: &str) {
        std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: Landed {id}\nfrom: agent\nparents:\n  - topic\n---\nText.\n")).unwrap();
    }

    #[test]
    fn the_cell_lights_when_an_agent_page_lands_in_it() {
        let (dir, mut scene) = moving(7, 5);
        assert_eq!(scene.fold.landed(Group::Children), None, "nothing on arriving");
        lands(&dir, "new-one");
        scene.reload();
        assert_eq!(scene.fold.count(Group::Children), 6);
        assert!(scene.fold.landed(Group::Children).is_some(), "lit on arrival");
        assert!(scene.attention_busy(Instant::now()), "frames come while it plays");
    }

    #[test]
    fn an_ordinary_reload_lights_nothing() {
        let (dir, mut scene) = moving(7, 5);
        scene.reload();
        assert_eq!(scene.fold.landed(Group::Children), None, "nothing new");
        // A change that brings no agent page into the fold: the user's page.
        std::fs::write(dir.join("pages/t99.md"), "---\ntitle: User 99\nparents:\n  - topic\n---\n").unwrap();
        scene.reload();
        assert_eq!(scene.fold.landed(Group::Children), None, "user page isn't folded");
    }

    #[test]
    fn the_cell_lights_once_per_arrival() {
        let (dir, mut scene) = moving(7, 5);
        lands(&dir, "first");
        scene.reload();
        let first = scene.fold.landed(Group::Children).expect("lit");
        scene.reload();
        assert_eq!(scene.fold.landed(Group::Children), Some(first), "a reload with nothing new doesn't light it again");
        std::thread::sleep(Duration::from_millis(2));
        lands(&dir, "second");
        scene.reload();
        let second = scene.fold.landed(Group::Children).expect("lit again");
        assert!(second > first, "a second arrival, a second light");
        // Once: over after FOLD_LIGHT, nothing loops.
        assert!(!scene.attention_busy(second + crate::motion::FOLD_LIGHT + Duration::from_millis(1)));
    }

    #[test]
    fn a_bus_turning_long_folds_what_it_had_without_a_light() {
        // 5 of the user and 4 agents': 9, not long, nothing folded.
        let (dir, mut scene) = moving(5, 4);
        assert_eq!(scene.fold.count(Group::Children), 0);
        // the user's 10th: the agents' 4 fold, but none of them arrived.
        std::fs::write(dir.join("pages/t99.md"), "---\ntitle: User 99\nparents:\n  - topic\n---\n").unwrap();
        scene.reload();
        assert_eq!(scene.fold.count(Group::Children), 4);
        assert_eq!(scene.fold.landed(Group::Children), None);
    }

    #[test]
    fn a_reload_onto_another_page_lights_nothing() {
        // The page the user was on went (a merge, a sync): the map falls back
        // to another page, whose folds are no arrival.
        let (dir, mut scene) = moving(7, 5);
        let before = Buses { focus: "gone".into(), ids: Default::default() };
        lands(&dir, "new-one");
        scene.graph = graph::load(&dir);
        scene.relayout();
        scene.fold_arrivals(&before, Instant::now());
        assert_eq!(scene.fold.landed(Group::Children), None);
    }

    #[test]
    fn no_light_with_motion_off() {
        let (dir, mut scene) = bus(7, 5);
        lands(&dir, "quiet");
        scene.reload();
        assert_eq!(scene.fold.count(Group::Children), 6, "the count changing is the sign");
        assert_eq!(scene.fold.landed(Group::Children), None);
    }

    #[test]
    fn the_cell_sits_before_the_children_against() {
        let dir = library("stances", 8, 3, &["for", "for", "against"]);
        let mut scene = Scene::new(dir.to_path_buf());
        scene.lens = None;
        scene.go("topic", ms(0), true);
        let list = ids(&scene);
        // For first, then no stance, the fold, then against.
        assert_eq!(list.first().map(String::as_str), Some("t00"));
        assert_eq!(list[list.len() - 2], FOLD_ID, "{list:?}");
        assert_eq!(list.last().map(String::as_str), Some("t02"));
        assert_eq!(scene.fold.count(Group::Children), 3);
    }
}
