//! The debrief shows how a page connects.
//!
//! At a debrief page stop, once the map is on the stop's page:
//! - **The run's links are lit**: each link the run made (`debrief::Made::New`)
//!   draws as the hover's way home does (its trace and its stretch of bus
//!   heavier and toward the brightest ink, the hub's edge too), drawing in
//!   once over `DRAW_IN` (0.3 s) on arriving; a cut with motion off.
//! - **The rest steps down** (the veil): the other cards' words one ink
//!   down (ink to ink2, so they keep 4.5:1), their plates, traces and
//!   marks faded only as far as keeps 3:1 (`veil_alpha`, per look and
//!   palette). It falls with the draw-in.
//! - **The fold opens for the run's pages** while the stop is up, and
//!   folds back after (`run_pages_shown`, used by `fold_buses`).
//! - **The way**: when the page is within `WAY_MOST` steps of the run's
//!   centre along the trail, the trail's frames and names from the centre
//!   on are lit (`way_from`), and the names end "THE RUN'S WAY, N STEPS TO
//!   HERE". The card's Connects block says it all in words
//!   (`debrief::Connects::markdown`), and the badges count the run's links
//!   ("JUMPS 1 · 1 THIS RUN"). Never colour alone.

use std::collections::HashSet;
use std::time::Instant;

use super::Scene;
use crate::debrief::Connects;
use crate::gpu::Quad;
use crate::looks::{Look, PlateState};
use crate::graph::Stance;
use crate::plex::{Bus, Group};
use crate::theme::{contrast, Rgb, Theme};

/// The veil fades plates, traces and marks to this at most (the hover's
/// `HOVER_DIM`); a look and palette fades less where 3:1 needs it.
pub const VEIL_LEAST: f32 = 0.8;

fn over(fg: Rgb, bg: Rgb, a: f32) -> Rgb {
    [0, 1, 2].map(|i| (fg[i] as f32 * a + bg[i] as f32 * (1.0 - a)).round() as u8)
}

/// What must still read under the veil at `a`, on the die's darkest and
/// lightest grounds: each plate's stepped-down words (its ink2) on its
/// faded plate, 4.5:1; its faded edge, 3:1; each bus metal and label ink
/// that reads 3:1 at full strength, still 3:1. As (what, ratio, needed).
pub fn veil_contrasts(look: &dyn Look, t: &Theme, a: f32) -> Vec<(String, f32, f32)> {
    let mut out = Vec::new();
    let marks = [
        ("parents metal", t.bus_parents),
        ("beside metal", t.bus_beside),
        ("jumps metal", t.bus_jumps),
        ("children metal", t.bus_children),
        ("documented", t.label_documented),
        ("disputed", t.label_disputed),
        ("false", t.label_false),
        ("no label", t.dim),
        ("cell edge", t.cell_edge),
    ];
    for ground in [t.die, t.die_fill] {
        for proposed in [false, true] {
            let inks = look.plate_inks(t, PlateState { selected: false, hovered: false, ringed: false, proposed });
            let fill = over(inks.fill, ground, a);
            out.push((format!("words (agent's: {proposed})"), contrast(inks.ink2, fill), 4.5));
            if contrast(inks.edge, ground) >= 3.0 {
                out.push((format!("plate edge (agent's: {proposed})"), contrast(over(inks.edge, ground, a), ground), 3.0));
            }
        }
        for (what, colour) in marks {
            if contrast(colour, ground) >= 3.0 {
                out.push((what.to_string(), contrast(over(colour, ground, a), ground), 3.0));
            }
        }
    }
    out
}

/// How strongly the veiled cards are drawn in this look and palette: the
/// faintest step from `VEIL_LEAST` to full at which `veil_contrasts` hold.
pub fn veil_alpha(look: &dyn Look, t: &Theme) -> f32 {
    let holds = |a: f32| veil_contrasts(look, t, a).iter().all(|(_, r, need)| r >= need);
    (0..=20).map(|i| VEIL_LEAST + (1.0 - VEIL_LEAST) * i as f32 / 20.0).find(|a| holds(*a)).unwrap_or(1.0)
}

/// One card under the veil, `k` of the way down (0: as drawn, 1: veiled):
/// its words in `inks` step toward the one under them (ink to ink2), the
/// rest fades toward `alpha`. Words keep their strength.
pub fn veil(quads: &mut [Quad], steps: &[(Rgb, Rgb)], alpha: f32, k: f32) {
    if k <= 0.0 {
        return;
    }
    for q in quads {
        if q.picture.is_some() {
            let rgb = [q.tint[0], q.tint[1], q.tint[2]].map(|c| (c * 255.0).round() as u8);
            if let Some((_, to)) = steps.iter().find(|(from, _)| *from == rgb) {
                for i in 0..3 {
                    q.tint[i] += (to[i] as f32 / 255.0 - q.tint[i]) * k;
                }
            }
        } else {
            q.tint[3] *= 1.0 - (1.0 - alpha) * k;
        }
    }
}

impl Scene {
    /// The shown stop's Connects, when it's a page stop and the map is on
    /// its page (None at the answer, a fix, or elsewhere).
    pub(super) fn stop_connects(&self) -> Option<Connects> {
        let pane = self.debrief.as_ref()?;
        let crate::scene::debrief_pane::Stop::Page(i) = pane.active_stop()? else { return None };
        let stop = pane.debrief.stops.get(i)?;
        if stop.id != self.focus || self.graph.get(&stop.id).is_none() {
            return None;
        }
        Some(crate::debrief::connects(&self.graph, &pane.debrief.links, &stop.id, &self.path))
    }

    /// The run's pages the fold leaves out while a page stop is up on the
    /// page (so its lit links show). Empty otherwise,
    /// so the fold closes again when the stop goes.
    pub(super) fn run_pages_shown(&self) -> HashSet<String> {
        let Some(pane) = self.debrief.as_ref() else { return HashSet::new() };
        let Some(crate::scene::debrief_pane::Stop::Page(i)) = pane.active_stop() else { return HashSet::new() };
        if pane.debrief.stops.get(i).is_none_or(|s| s.id != self.focus) {
            return HashSet::new();
        }
        pane.debrief.links.pages.iter().chain(pane.card.added.iter()).cloned().collect()
    }

    /// How far the lit links have drawn in and the veil has fallen, 0 to 1:
    /// once, over `DRAW_IN` from when the stop's map move lands; at once
    /// (a cut) with motion off.
    pub(super) fn connects_level(&self, now: Instant) -> f32 {
        let Some(start) = self.connects_from.filter(|_| self.signals_traces_on()) else { return 1.0 };
        if now < start {
            return 0.0;
        }
        crate::motion::playing(start, now, crate::motion::DRAW_IN).map_or(1.0, crate::motion::soft_out)
    }

    /// Frames keep coming while the draw-in plays.
    pub(super) fn connects_busy(&self, now: Instant) -> bool {
        self.connects_from.is_some_and(|start| crate::motion::pending(start, now, crate::motion::DRAW_IN))
    }

    /// The pages of the stop's run lit on the map (its new links), and how
    /// far in: None when no page stop is up on this page.
    pub(super) fn run_lit(&self, now: Instant) -> Option<(HashSet<String>, f32)> {
        let connects = self.stop_connects()?;
        let lit: HashSet<String> = connects.lit().into_iter().map(str::to_string).collect();
        Some((lit, self.connects_level(now)))
    }

    /// The trail's way from the run's centre: the index on `path` where it
    /// starts and how many steps it takes, when the stop's way runs along
    /// the trail (else None: the card's words still say it).
    pub(super) fn way_on_trail(&self) -> Option<(usize, usize)> {
        let way = self.stop_connects()?.way;
        if way.len() < 2 || self.path.len() < way.len() {
            return None;
        }
        let at = self.path.len() - way.len();
        (self.path[at..] == way[..]).then_some((at, way.len() - 1))
    }

    /// How many of `group`'s links on the map the run made, at a page stop;
    /// on one branch of the side, children split by stance (FOR, AGAINST,
    /// the rest) count only theirs.
    pub(super) fn run_count_on(&self, group: Group, bus: Option<Bus>) -> usize {
        let Some(c) = self.stop_connects() else { return 0 };
        let lit: HashSet<&str> = c.lit().into_iter().collect();
        let on = |n: &&crate::graph::Neighbour| match bus {
            Some(Bus::For) => n.stance == Stance::For,
            Some(Bus::Against) => n.stance == Stance::Against,
            Some(Bus::Plain) => n.stance == Stance::None,
            _ => true,
        };
        self.list(group).iter().filter(on).filter(|n| lit.contains(n.id.as_str())).count()
    }

    /// Takes away Just changed's "Debrief · stop N … lit" once nothing is
    /// lit (the answer, a fix, the debrief closed), so it never says so
    /// over a map that doesn't show it.
    pub(super) fn clear_debrief_said(&mut self) {
        if self.said.as_ref().is_some_and(|s| s.text.starts_with("Debrief · ")) {
            self.said = None;
        }
    }

    /// What a side's badge adds at a page stop: " · 1 THIS RUN" (nothing
    /// when none of its links is the run's).
    pub(super) fn badge_run_words(&self, group: Group, bus: Bus) -> String {
        match self.run_count_on(group, Some(bus)) {
            0 => String::new(),
            n => format!(" · {n} THIS RUN"),
        }
    }

    /// The words each card's ink steps down to under the veil (the look's
    /// own plate inks, an agent's page and the user's).
    pub(super) fn veil_steps(&self) -> Vec<(Rgb, Rgb)> {
        let t = &self.theme;
        let mut steps: Vec<(Rgb, Rgb)> = [false, true]
            .iter()
            .map(|proposed| self.look().plate_inks(t, PlateState { selected: false, hovered: false, ringed: false, proposed: *proposed }))
            .map(|inks| (inks.ink, inks.ink2))
            .collect();
        steps.push((t.ink, t.ink2));
        steps.retain(|(a, b)| a != b);
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debrief::{debrief_in, Debrief};
    use std::fs;
    use std::time::Duration;

    fn ms(n: u64) -> Instant {
        use std::sync::OnceLock;
        static START: OnceLock<Instant> = OnceLock::new();
        *START.get_or_init(Instant::now) + Duration::from_millis(n)
    }

    /// A run from `centre` that made `q` and twelve agent children under
    /// it (a long bus, so they'd fold), and jumped from q to `old`, a page
    /// that was there. `kept` was under the centre before the run.
    fn library(name: &str) -> (delve::testdir::TestDir, crate::agents::Card) {
        let dir = delve::testdir::TestDir::new(&format!("connects-{name}"));
        for sub in ["pages", "run/before", "run/after"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        fs::write(dir.join("README.md"), "# Library\n").unwrap();
        let page = |id: &str, head: &str| fs::write(dir.join("pages").join(format!("{id}.md")), format!("---\ntitle: {id}\n{head}---\nText.\n")).unwrap();
        let copy = |side: &str, name: &str, text: &str| fs::write(dir.join("run").join(side).join(name), text).unwrap();
        // k00 argues for q, k01 against it, the rest take no side.
        let kids: String = (0..12).map(|i| format!("  - k{i:02}{}\n", [" | for", " | against"].get(i).copied().unwrap_or(""))).collect();
        page("centre", "kind: topic\nparents:\n  - library\nchildren:\n  - kept\n  - q\n  - other\n");
        page("kept", "kind: claim\n");
        page("other", "kind: claim\n");
        page("old", "kind: claim\n");
        page("q", &format!("kind: question\nstate: open\nfrom: agent\nchildren:\n{kids}jumps:\n  - old\n"));
        for i in 0..12 {
            page(&format!("k{i:02}"), "kind: claim\nfrom: agent\n");
            copy("before", &format!("k{i:02}.md.new"), "");
            copy("after", &format!("k{i:02}.md"), "---\ntitle: k\nparents:\n  - q\n---\n");
        }
        copy("before", "centre.md", "---\ntitle: centre\nchildren:\n  - kept\n  - other\n---\n");
        copy("after", "centre.md", "---\ntitle: centre\nchildren:\n  - kept\n  - other\n  - q\n---\n");
        copy("before", "q.md.new", "");
        copy("after", "q.md", &format!("---\ntitle: q\nchildren:\n{kids}jumps:\n  - old\n---\n"));
        let mut added = vec!["q".to_string()];
        added.extend((0..12).map(|i| format!("k{i:02}")));
        let card = crate::agents::Card {
            id: "run".into(),
            mode: crate::agents::RunMode::Free,
            model: None,
            request: "Fact-check".into(),
            focus: "centre".into(),
            started: 1,
            ended: Some(2),
            state: crate::agents::State::Done,
            doing: String::new(),
            added,
            touched: vec![dir.join("pages/centre.md")],
            summary: Some("Done.".into()),
            cost: None,
        };
        (dir, card)
    }

    /// The scene on `focus`, the debrief open at the stop for `stop`.
    fn at_stop(name: &str, stop: &str, motion: bool) -> (delve::testdir::TestDir, Scene) {
        let (dir, card) = library(name);
        let mut scene = Scene::new(dir.to_path_buf());
        scene.lens = None;
        scene.motion = motion;
        scene.ambient = motion;
        scene.settings_file = dir.join("state/settings");
        scene.resize(2560.0, 1400.0, 1.0);
        scene.go("centre", ms(0), false);
        let debrief: Debrief = debrief_in(&scene.graph, &card, &dir.join("run"));
        assert!(scene.open_debrief_with(card, debrief, ms(0)));
        let at = scene.debrief.as_ref().unwrap().stops().iter().position(|s| scene.debrief.as_ref().unwrap().page_of(*s) == Some(stop)).expect("a stop for it");
        scene.debrief_at(at, ms(10));
        (dir, scene)
    }

    #[test]
    fn garden_waits_while_a_debrief_stop_lights_the_map() {
        let (_dir, mut scene) = at_stop("garden-lit", "q", false);
        scene.settings.style = crate::looks::Style::LivingGarden;
        scene.apply_style();
        assert!(scene.run_lit(ms(10)).is_some());
        assert!(!scene.garden_shown(ms(10)));
        scene.go("centre", ms(20), false);
        assert!(scene.run_lit(ms(20)).is_none());
        assert!(scene.garden_shown(ms(1020)));
    }

    #[test]
    fn at_a_page_stop_the_runs_links_are_lit_and_those_there_before_are_not() {
        let (_dir, scene) = at_stop("lit", "q", false);
        let (lit, level) = scene.run_lit(ms(10)).expect("a page stop on its page");
        assert!(lit.contains("centre") && lit.contains("old") && lit.contains("k00"), "{lit:?}");
        assert_eq!(level, 1.0, "motion off: a cut");
        // At the centre's own stop (it isn't one here): nothing is lit.
        let (_dir, mut scene) = at_stop("lit-there", "q", false);
        scene.go("centre", ms(20), false);
        assert!(scene.run_lit(ms(20)).is_none(), "not on the stop's page");
    }

    #[test]
    fn a_link_that_was_there_is_not_lit_and_the_rest_steps_down() {
        let (_dir, scene) = at_stop("rest", "q", false);
        let (lit, _) = scene.run_lit(ms(10)).unwrap();
        // q's parent centre is lit (the run made it); siblings kept and other aren't.
        assert!(!lit.contains("kept") && !lit.contains("other"), "{lit:?}");
        // The veil steps words down an ink and fades the rest, never below the floor.
        let t = scene.theme.clone();
        let alpha = veil_alpha(scene.look(), &t);
        let mut quads = vec![Quad::solid(0.0, 0.0, 10.0, 10.0, t.cell, 1.0)];
        veil(&mut quads, &scene.veil_steps(), alpha, 1.0);
        assert!((quads[0].tint[3] - alpha).abs() < 1e-4 && alpha < 1.0, "{alpha}");
    }

    #[test]
    fn the_fold_opens_for_the_runs_pages_while_the_stop_is_up_and_folds_back_after() {
        let (_dir, mut scene) = at_stop("fold", "q", false);
        let shown: Vec<String> = scene.list(Group::Children).iter().map(|n| n.id.clone()).collect();
        assert_eq!(scene.fold.count(Group::Children), 0, "nothing folded at the stop: {shown:?}");
        assert!(shown.contains(&"k11".to_string()), "{shown:?}");
        // The stop goes (back to the answer): the bus folds again.
        scene.debrief_at(0, ms(500));
        assert_eq!(scene.fold.count(Group::Children), 12);
        // And closing the debrief at a stop folds it too.
        let (_dir, mut scene) = at_stop("fold-close", "q", false);
        scene.close_debrief();
        assert_eq!(scene.fold.count(Group::Children), 12);
    }

    #[test]
    fn the_draw_in_plays_once_over_a_third_of_a_second_and_cuts_with_motion_off() {
        let (_dir, scene) = at_stop("motion", "q", true);
        let start = scene.connects_from.expect("set on arriving at the stop");
        assert_eq!(scene.connects_level(start), 0.0);
        let mid = scene.connects_level(start + Duration::from_millis(150));
        assert!(mid > 0.0 && mid < 1.0, "{mid}");
        assert_eq!(scene.connects_level(start + Duration::from_millis(300)), 1.0);
        assert!(scene.connects_busy(start + Duration::from_millis(100)));
        assert!(!scene.connects_busy(start + Duration::from_millis(300)), "once: nothing after");
        assert_eq!(scene.connects_level(start + Duration::from_secs(10)), 1.0);
        let (_dir, scene) = at_stop("cut", "q", false);
        assert_eq!(scene.connects_level(ms(10)), 1.0);
    }

    #[test]
    fn the_way_from_the_runs_centre_lights_the_trail() {
        let (_dir, scene) = at_stop("way", "q", false);
        // Library › centre › q: the way is centre › q, one step, on the trail.
        assert_eq!(scene.path, ["library", "centre", "q"]);
        assert_eq!(scene.way_on_trail(), Some((1, 1)));
        let words = scene.stop_connects().unwrap().markdown(|id| format!("[[{id}]]"));
        assert!(words.contains("**From the run's centre:** [[centre]] › here · 1 step"), "{words}");
    }

    #[test]
    fn the_badges_count_the_runs_links() {
        let (_dir, scene) = at_stop("badge", "q", false);
        assert_eq!(scene.run_count_on(Group::Children, None), 12);
        assert_eq!(scene.run_count_on(Group::Jumps, None), 1);
        assert_eq!(scene.run_count_on(Group::Parents, None), 1);
        assert_eq!(scene.run_count_on(Group::Siblings, None), 0);
        assert_eq!(scene.badge_run_words(Group::Jumps, Bus::Jumps), " · 1 THIS RUN");
        assert_eq!(scene.badge_run_words(Group::Siblings, Bus::Beside), "");
        // Children split by stance: each badge counts its own.
        assert_eq!(scene.badge_run_words(Group::Children, Bus::For), " · 1 THIS RUN");
        assert_eq!(scene.badge_run_words(Group::Children, Bus::Against), " · 1 THIS RUN");
        assert_eq!(scene.badge_run_words(Group::Children, Bus::Plain), " · 10 THIS RUN");
        assert_eq!(scene.badge_run_words(Group::Children, Bus::Children), " · 12 THIS RUN");
    }

    #[test]
    fn just_changed_says_the_lit_links_only_while_they_show() {
        let (_dir, mut scene) = at_stop("nothing", "q", false);
        assert!(scene.said.as_ref().is_some_and(|s| s.text.starts_with("Debrief · ")));
        // Back to the answer: the line about lit links goes.
        scene.debrief_at(0, ms(500));
        assert!(scene.said.as_ref().is_none_or(|s| !s.text.starts_with("Debrief · ")), "stale");
        // A page stop whose links all came before the run: an empty set (the map isn't veiled for it).
        let (_dir, mut scene) = at_stop("nothing-2", "q", false);
        if let Some(p) = scene.debrief.as_mut() {
            p.debrief.links.made.clear();
        }
        assert!(scene.run_lit(ms(10)).is_some_and(|(ids, _)| ids.is_empty()));
        // A run that kept no copies says so, never "no link here is this run's".
        if let Some(p) = scene.debrief.as_mut() {
            p.debrief.links.copied = false;
        }
        scene.debrief_at(0, ms(600));
        let at = scene.debrief.as_ref().unwrap().stops().iter().position(|s| scene.debrief.as_ref().unwrap().page_of(*s) == Some("q")).unwrap();
        scene.debrief_at(at, ms(700));
        assert!(scene.said.as_ref().is_some_and(|s| s.text.ends_with("this run kept no copies, so its links aren't known")), "{:?}", scene.said.as_ref().map(|s| &s.text));
        scene.close_debrief();
        assert!(scene.said.as_ref().is_none_or(|s| !s.text.starts_with("Debrief · ")), "closing clears it");
    }

    /// The veil keeps words 4.5:1 and marks 3:1 in every style and palette.
    #[test]
    fn the_veil_reads_in_every_look_and_palette() {
        use crate::looks;
        use crate::theme::Palette;
        let mut failures = Vec::new();
        let mut alphas = Vec::new();
        for style in looks::Style::ALL {
            let look = looks::shown(style);
            for palette in [Palette::Dark, Palette::Light] {
                let Some(t) = look.palette(palette) else { continue };
                let a = veil_alpha(look, &t);
                alphas.push(format!("{} {palette:?} {a:.2}", style.name()));
                for (what, ratio, needs) in veil_contrasts(look, &t, a) {
                    if ratio < needs {
                        failures.push(format!("{} {palette:?}: {what} {ratio:.2}", style.name()));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
        // It does step down in the default look.
        assert!(alphas.iter().filter(|a| a.starts_with("Silicon ")).all(|a| !a.ends_with("1.00")), "{alphas:?}");
        eprintln!("veil alphas: {alphas:?}");
    }
}
