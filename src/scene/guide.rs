//! The in-app guide (`GUIDE.md`'s chapters). F1 opens it at the chapter
//! for what you're doing (in a
//! debrief, The debrief; elsewhere, The map key), F1 again closes it;
//! Shift+F1 lists the chapters. Each chapter has Rules (shown first) and a
//! Walkthrough of numbered steps (W switches); [ and ] step back and on.
//! The current step's thing is outlined on screen with its number, drawn
//! in once (about 0.25 s; a cut with motion off). Esc closes the guide
//! first, then (as before) the debrief.
//!
//! Where it sits: in a debrief, on the left side, beside the stop; with no
//! room there, over the stop (F1 or Esc goes back). Outside a debrief, in
//! the side pane. The guide's text is GUIDE.md (`crate::guide`).

use std::time::{Duration, Instant};

use winit::keyboard::{Key, NamedKey};

use super::{NotePiece, Scene};
use crate::gpu::{Gpu, Quad};
use crate::guide::{Chapter, Target};
use crate::plex::Rect;
use crate::text::Look;
use crate::theme::{contrast, Palette, Rgb, Theme};

/// How long the step's outline takes to draw in.
pub const DRAW_IN: Duration = Duration::from_millis(250);
/// The key line at the guide's foot.
const FOOT_H: f32 = 34.0;
/// Head, chapter, keys, tabs: small, but 12 px or more.
const LOOK_TAG: Look = Look::data(12.0);
/// The guide's text, as the debrief card's.
const LOOK_BODY_SIZE: f32 = 15.0;
/// A step's title.
const LOOK_STEP: Look = Look::read(15.0);

/// Rules first, or the walkthrough's steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Rules,
    Steps,
}

/// What a click in the guide lands on (it does what the key does).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    Tab(View),
    Step(usize),
    Chapter(usize),
}

/// A piece of Markdown laid out: (its text, width in device px, theme).
type DrawnKey = (String, u32, u64);

/// The open guide.
pub struct GuideState {
    /// Its place in `crate::guide::get().chapters`.
    pub chapter: usize,
    pub view: View,
    /// The current step, from 0.
    pub step: usize,
    /// Shift+F1's chapter list, open, with the chosen row.
    pub list: Option<usize>,
    scroll: f32,
    scroll_max: f32,
    /// Scroll the current step into view at the next draw.
    follow: bool,
    /// When the outline last moved (its draw-in).
    changed: Option<Instant>,
    /// The map key as it was before the map key chapter turned it on.
    key_was: Option<bool>,
    /// Where it was last drawn, and what clicks land on.
    hits: Vec<(Rect, Hit)>,
    /// Laid-out Markdown, by (text, width, theme).
    drawn: Vec<(DrawnKey, Vec<NotePiece>, f32)>,
    /// The first walk's watch (`walk.rs`).
    walk: walk::Walk,
}

impl GuideState {
    fn new(chapter: usize) -> GuideState {
        GuideState { chapter, view: View::Rules, step: 0, list: None, scroll: 0.0, scroll_max: 0.0, follow: false, changed: None, key_was: None, hits: Vec::new(), drawn: Vec::new(), walk: walk::Walk::default() }
    }
}

/// The step outline's colour: `ink_bright` on dark; on light, `ink` (it
/// reaches 3:1 on the die, the bench and the terminal; a test checks both).
pub fn outline_colour(t: &Theme, palette: Palette) -> Rgb {
    match palette {
        Palette::Dark => t.ink_bright,
        Palette::Light => t.ink,
    }
}

impl Scene {
    pub fn guide_open(&self) -> bool {
        self.guide.is_some()
    }

    /// `delve shot --guide CHAPTER[:rules|:list|:STEP]`: the guide open at
    /// a chapter, in Rules, its chapter list, or at step STEP (from 1) of
    /// the walkthrough; the outline's draw-in has landed.
    pub fn shot_guide(&mut self, what: &str, _now: Instant) -> Result<(), String> {
        let (id, part) = what.split_once(':').unwrap_or((what, "rules"));
        let guide = crate::guide::get();
        let Some(chapter) = guide.chapter_by(id) else {
            let ids: Vec<&str> = guide.chapters.iter().map(|c| c.id.as_str()).collect();
            return Err(format!("--guide: no chapter \"{id}\" (one of {})", ids.join(", ")));
        };
        self.guide_open_at(id);
        let Some(g) = self.guide.as_mut() else { return Err("--guide: the guide didn't open".into()) };
        match part {
            "rules" => {}
            "list" => g.list = Some(g.chapter),
            n => {
                let step: usize = n.parse().map_err(|_| format!("--guide {what}: after the chapter, rules, list or a step number"))?;
                if step == 0 || step > chapter.steps.len() {
                    return Err(format!("--guide {what}: \"{}\" has steps 1 to {}", chapter.title, chapter.steps.len()));
                }
                g.view = View::Steps;
                g.step = step - 1;
                g.follow = true;
            }
        }
        g.changed = None;
        Ok(())
    }

    /// The open chapter.
    pub fn guide_chapter(&self) -> Option<&'static Chapter> {
        self.guide.as_ref().and_then(|g| crate::guide::get().chapters.get(g.chapter))
    }

    /// The chapter for what you're doing: in a debrief, The debrief; else
    /// the map key.
    fn guide_default(&self) -> usize {
        let guide = crate::guide::get();
        let id = if self.side_pane_is_open(super::SidePane::Debrief) { "debrief" } else { "map-key" };
        guide.index(id).unwrap_or(0)
    }

    /// F1: opens the guide at the chapter for what you're doing. The
    /// settings, HEALTH and the run log give way (they had its place).
    pub fn open_guide(&mut self, now: Instant) {
        if !self.end_edit() {
            return;
        }
        self.settings_pane = None;
        self.close_studio();
        self.close_properties_under_pane();
        self.health = None;
        self.close_files();
        self.close_doc_panes();
        self.run_log = None;
        self.modal_close(crate::scene::Modal::Status);
        let chapter = self.guide_default();
        self.guide = Some(GuideState::new(chapter));
        self.guide_set_chapter(chapter, now);
        self.relayout();
    }

    /// Esc, or F1 again: the guide closes; the map key goes back to how
    /// it was.
    pub fn close_guide(&mut self) {
        if let Some(g) = self.guide.take() {
            if let Some(was) = g.key_was {
                self.key = was;
            }
            self.relayout();
        }
    }

    /// Opens the guide (if it's closed) at the chapter `id`, in Rules.
    pub fn guide_open_at(&mut self, id: &str) {
        let now = Instant::now();
        let Some(at) = crate::guide::get().index(id) else { return };
        if self.guide.is_none() {
            self.open_guide(now);
        }
        self.guide_set_chapter(at, now);
    }

    /// Moves to chapter `at`, in Rules at its first step. The map key
    /// chapter turns the key on while it's open.
    fn guide_set_chapter(&mut self, at: usize, now: Instant) {
        let Some(g) = self.guide.as_mut() else { return };
        if let Some(was) = g.key_was.take() {
            self.key = was;
        }
        let Some(g) = self.guide.as_mut() else { return };
        g.chapter = at;
        g.view = View::Rules;
        g.step = 0;
        g.list = None;
        g.scroll = 0.0;
        g.changed = Some(now);
        if crate::guide::get().chapters.get(at).is_some_and(|c| c.id == "map-key") {
            g.key_was = Some(self.key);
            self.key = true;
        }
        self.relayout();
    }

    /// Opens, brings forward, or closes the in-app guide (`core.guide`).
    pub fn toggle_guide(&mut self, now: Instant) {
        if self.guide.is_some()
            && !self.guide_shown()
            && (self.health.is_some() || self.settings_pane.is_some() || self.side_pane_is_open(super::SidePane::Studio) || self.side_pane_is_open(super::SidePane::Files))
        {
            // Under HEALTH, settings, Studio or the Files pane: F1 brings it forward.
            self.close_health();
            self.close_files();
        self.close_doc_panes();
            self.close_settings();
            self.close_studio();
        } else if self.guide.is_some() {
            self.close_guide();
        } else {
            self.open_guide(now);
        }
    }

    /// Toggles the guide's chapter list (`core.guide_chapters`).
    pub fn toggle_guide_chapters(&mut self, now: Instant) {
        if self.guide.is_none() {
            self.open_guide(now);
        }
        if let Some(g) = self.guide.as_mut() {
            g.list = match g.list {
                Some(_) => None,
                None => Some(g.chapter),
            };
            g.scroll = 0.0;
        }
    }

    /// F1 and Shift+F1 (or their rebound keys), from anywhere. True when it was one of them.
    #[cfg(test)]
    pub fn guide_global_key(&mut self, key: &Key, ctrl: bool, shift: bool, alt: bool, now: Instant) -> bool {
        use delve::actions::{ActionScope, CoreAction};
        let action = super::caps::key_spec_from_winit(key, ctrl, shift, alt)
            .and_then(|spec| self.actions.resolve(ActionScope::Global, &spec))
            .and_then(CoreAction::from_id);
        match action {
            Some(CoreAction::Guide) => {
                self.toggle_guide(now);
                true
            }
            Some(CoreAction::GuideChapters) => {
                self.toggle_guide_chapters(now);
                true
            }
            _ => false,
        }
    }

    /// The guide's keys while it's open: W, [ and ], Esc; in the chapter
    /// list ↑ ↓, Enter and Esc. False for the rest: K, D, Q, R, the arrows
    /// and ⇧K go on to the debrief, as before.
    pub fn guide_key(&mut self, key: &Key, ctrl: bool, _shift: bool, alt: bool, now: Instant) -> bool {
        if ctrl || alt {
            return false;
        }
        let Some(g) = self.guide.as_mut() else { return false };
        let count = crate::guide::get().chapters.len();
        if let Some(chosen) = g.list {
            match key {
                Key::Named(NamedKey::ArrowDown) => g.list = Some((chosen + 1).min(count.saturating_sub(1))),
                Key::Named(NamedKey::ArrowUp) => g.list = Some(chosen.saturating_sub(1)),
                Key::Named(NamedKey::Enter) => self.guide_set_chapter(chosen, now),
                Key::Named(NamedKey::Escape) => g.list = None,
                _ => return false,
            }
            return true;
        }
        match key {
            // A step of the first walk waiting in page mode: Esc goes back
            // to the map first (`walk.rs`).
            Key::Named(NamedKey::Escape) if self.walk_yields_esc() => return false,
            Key::Named(NamedKey::Escape) => self.close_guide(),
            Key::Character(c) if c.eq_ignore_ascii_case("w") => self.guide_switch(now),
            Key::Character(c) if c.as_str() == "]" => self.guide_step(1, now),
            Key::Character(c) if c.as_str() == "[" => self.guide_step(-1, now),
            _ => return false,
        }
        true
    }

    /// W: Rules or the walkthrough.
    fn guide_switch(&mut self, now: Instant) {
        if let Some(g) = self.guide.as_mut() {
            g.view = if g.view == View::Rules { View::Steps } else { View::Rules };
            g.scroll = 0.0;
            g.follow = g.view == View::Steps;
            g.changed = Some(now);
        }
    }

    /// [ and ]: a step back or on (in Rules, they open the walkthrough at
    /// the step it's on). They stop at the ends, and say why.
    fn guide_step(&mut self, by: isize, now: Instant) {
        let steps = self.guide_chapter().map_or(0, |c| c.steps.len());
        let Some(g) = self.guide.as_mut() else { return };
        if g.view == View::Rules {
            g.view = View::Steps;
            g.scroll = 0.0;
            g.follow = true;
            g.changed = Some(now);
            return;
        }
        let to = (g.step as isize + by).clamp(0, steps.saturating_sub(1) as isize) as usize;
        if to == g.step {
            let why = if by > 0 { "That's the last step: [ goes back, Shift+F1 lists the chapters" } else { "That's the first step: ] goes on" };
            return self.say(why.into(), false);
        }
        g.step = to;
        g.follow = true;
        g.changed = Some(now);
    }

    /// Whether [ and ] can act: (back, next). Dimmed, not hidden.
    pub fn guide_can(&self) -> (bool, bool) {
        let steps = self.guide_chapter().map_or(0, |c| c.steps.len());
        match self.guide.as_ref() {
            Some(g) if g.view == View::Steps => (g.step > 0, g.step + 1 < steps),
            Some(_) => (steps > 0, steps > 0),
            None => (false, false),
        }
    }

    /// The words paragraph shows over the steps at step 1 only.
    pub fn guide_words_shown(&self) -> bool {
        self.guide.as_ref().is_some_and(|g| g.view == View::Steps && g.step == 0 && g.list.is_none()) && self.guide_chapter().is_some_and(|c| !c.words.is_empty())
    }

    /// The wheel over the guide.
    pub fn guide_scroll(&mut self, by: f32) {
        if let Some(g) = self.guide.as_mut() {
            g.scroll = (g.scroll + by).clamp(0.0, g.scroll_max);
            g.follow = false;
        }
    }

    /// Where the guide goes, and whether that's the side pane: a debrief's
    /// left side where there's room, else the pane.
    fn guide_place(&self) -> Option<(Rect, bool)> {
        self.guide.as_ref()?;
        if let Some(place) = self.debrief_guide_place() {
            return Some(place);
        }
        let notes = self.layout.notes;
        // A window with no side panel (the notes under the die): the guide
        // covers the die and the pane together, as the mock-up's small
        // window does, so a step reads whole.
        // (Page mode, polish 5e: the text keeps the map's place, and the
        // guide has the lower part under it, as the chat does. Only the
        // strip lays one out: with the side panel hidden at full width it
        // covers the die's place, as on the map.)
        if self.layout.side.is_none() && self.page_narrow() && notes.h > 0.0 {
            return Some((notes, true));
        }
        if self.layout.side.is_none() {
            let die = self.layout.die;
            let top = die.y.min(notes.y);
            return Some((Rect::new(notes.x.min(die.x), top, notes.w.max(die.w), notes.bottom().max(die.bottom()) - top), true));
        }
        // In the side panel it takes This link's place too, as the
        // settings do (This link's switches don't take keys under it).
        match self.layout.desk {
            Some(desk) => Some((Rect::new(notes.x, notes.y, notes.w, desk.bottom() - notes.y), true)),
            None => Some((notes, true)),
        }
    }

    /// Where the guide is (None: closed).
    pub fn guide_rect(&self) -> Option<Rect> {
        self.guide_place().map(|(r, _)| r)
    }

    /// True when the guide uses the side pane.
    pub fn guide_in_pane(&self) -> bool {
        self.guide_place().is_some_and(|(_, pane)| pane)
    }

    /// True when the side pane shows the guide (the chat with the typing
    /// keys keeps the pane; the guide stays open under it).
    pub(super) fn guide_covers_pane(&self) -> bool {
        self.guide_in_pane() && !self.chat_has_keys() && !self.writing_over_guide()
    }

    /// Writing (Ctrl+E) on the map has the notes' place, so it shows over a
    /// guide in the pane, as the settings do; the guide is back when it
    /// ends. (In page mode the text is in the middle column already.)
    fn writing_over_guide(&self) -> bool {
        self.edit.is_some() && !self.page_mode_on()
    }

    /// True when the guide is drawn now: on a debrief's left side, or the
    /// pane shows it (not settings, HEALTH, the merge screen, or the chat
    /// with the typing keys, over it).
    fn guide_shown(&self) -> bool {
        self.guide.is_some() && (!self.guide_in_pane() || self.pane_shows() == super::side_pane::PaneShows::Guide)
    }

    /// True when the guide in the side pane covers This link (drawn
    /// under it, then not at all).
    pub(super) fn guide_covers_desk(&self) -> bool {
        self.layout.desk.is_some() && self.guide_shown() && self.guide_in_pane()
    }

    /// Where `target` is on screen now (None: not shown).
    pub fn guide_target(&self, target: Target) -> Option<Rect> {
        use super::side_pane::PaneShows;
        match target {
            // (The debrief has the window: no map under it to point at.)
            Target::Hub => (self.layout.hub.w > 0.0).then_some(self.layout.hub),
            Target::MapKey => self.layout.legend,
            // Under the stop's title; scrolled past, all its words.
            Target::PaneGrading => {
                self.debrief.as_ref().filter(|p| matches!(p.stop(), super::debrief_pane::Stop::Page(_)))?;
                let parts = self.debrief_parts(self.debrief_pane_rect()?);
                Some(parts.grading.unwrap_or(parts.body))
            }
            Target::DecisionBar => self.debrief_bar_rect(),
            Target::Reading => {
                let notes = self.layout.notes;
                (self.pane_shows() == PaneShows::Notes && notes.w > 0.0 && notes.h > 0.0)
                    .then(|| self.layout.head.map_or(notes, |h| Rect::new(notes.x, h.y, notes.w, notes.bottom() - h.y)))
            }
            Target::DoneRow => {
                if self.layout.board.h <= 0.0 {
                    return None;
                }
                if self.layout.side.is_none() || self.board_folded() || self.player.is_some() || self.layout_cfg.board_mode == delve::layout::BoardMode::Folded {
                    return Some(self.layout.board);
                }
                let (cards, row) = self.board_rects();
                if self.board_collapsed() {
                    return Some(row);
                }
                let run = self.debrief.as_ref().map(|p| p.run().to_string());
                let at = self.board.agents.cards.iter().take(crate::agents::AT_ONCE).position(|c| Some(&c.id) == run.as_ref()).or_else(|| self.board.agents.cards.iter().take(crate::agents::AT_ONCE).position(super::debrief_pane::readable));
                Some(at.and_then(|i| cards.get(i).copied()).unwrap_or(row))
            }
            Target::Cell | Target::FindBox | Target::ReviewList => self.walk_target(target),
            Target::CardGroups | Target::CardBody | Target::CardKeys => {
                self.debrief.as_ref()?;
                let parts = self.debrief_parts(self.debrief_pane_rect()?);
                match target {
                    Target::CardGroups => parts.rail,
                    Target::CardBody => Some(parts.body),
                    // Keep strong and dismiss are on the bar along the bottom.
                    _ => (self.layout.panel.h > 0.0).then_some(self.layout.panel),
                }
            }
        }
    }

    /// The current step's outline (inside the window), or why there's none
    /// in words: (outline, words). Nothing in Rules or the chapter list.
    pub fn guide_outline(&self) -> (Option<Rect>, Option<String>) {
        let Some(g) = self.guide.as_ref() else { return (None, None) };
        if g.view != View::Steps || g.list.is_some() {
            return (None, None);
        }
        let Some(step) = self.guide_chapter().and_then(|c| c.steps.get(g.step)) else { return (None, None) };
        let target = step.target;
        if let Some(r) = self.guide_target(target) {
            // A little room round it, kept inside the window it's in (the
            // page window's, for the side panel's parts while it's open).
            let window = self.window_of(r);
            let out = r.inset(-5.0);
            let (x0, y0) = (out.x.max(window.x + 1.0), out.y.max(window.y + 1.0));
            let (x1, y1) = (out.right().min(window.right() - 1.0), out.bottom().min(window.bottom() - 1.0));
            if x1 - x0 >= 12.0 && y1 - y0 >= 12.0 {
                let clipped = Rect::new(x0, y0, x1 - x0, y1 - y0);
                // Not round a thing the guide itself covers.
                let (mx, my) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                if !(self.guide_shown() && self.guide_rect().is_some_and(|gr| gr.contains(mx, my))) {
                    return (Some(clipped), None);
                }
                return (None, Some(format!("The guide covers it in this window: {}. Esc closes the guide", step.place)));
            }
            return (None, Some(format!("Not on screen in this window: {}", step.place)));
        }
        (None, Some(self.guide_why_not(target)))
    }

    /// Why a step's thing isn't outlined, in words.
    fn guide_why_not(&self, target: Target) -> String {
        use super::side_pane::PaneShows;
        match target {
            Target::Reading => match self.pane_shows() {
                PaneShows::Chat | PaneShows::Split => "The chat has the reading panel's place: Ctrl+J closes it so the page shows".into(),
                PaneShows::Guide => "The guide has the reading panel's place: Esc closes the guide to read the page".into(),
                PaneShows::Debrief => "The debrief has the window: the page's notes show when it closes".into(),
                _ => "The reading panel is showing something else now: Esc goes back to the page's notes".into(),
            },
            Target::PaneGrading => match self.pane_shows() {
                PaneShows::Chat | PaneShows::Split => "The chat has the grading's place: Ctrl+J closes it so the grading shows".into(),
                PaneShows::Guide => "The guide covers the grading: Esc closes the guide to read it".into(),
                _ if !self.side_pane_is_open(super::SidePane::Debrief) => "Open a debrief first (Ctrl+Shift+A, or click a Done card)".into(),
                _ => "The grading is at a page stop, under its title: → steps to one".into(),
            },
            Target::DoneRow | Target::Hub if self.debrief_screen_on() => "The debrief has the window: Esc closes it and shows the map and What's running".into(),
            Target::MapKey => "The key has no room on the die in this window".into(),
            Target::Cell | Target::FindBox | Target::ReviewList => self.walk_why_not(target),
            t if t.on_card() && !self.side_pane_is_open(super::SidePane::Debrief) => "Open a debrief first (Ctrl+Shift+A, or click a Done card)".into(),
            t if t.on_card() => "The guide covers the debrief in this window: Esc closes the guide to see it".into(),
            _ => "Not on screen in this window".into(),
        }
    }

    /// True while the step's outline draws in: frames keep coming.
    pub(super) fn guide_drawing_in(&self, now: Instant) -> bool {
        self.signals_traces_on() && self.guide.as_ref().and_then(|g| g.changed).is_some_and(|at| crate::motion::pending(at, now, DRAW_IN))
    }

    /// A click in the guide: a tab, a step or a chapter does what its key
    /// does. True when it was in the guide (nothing under it is clicked).
    pub(super) fn guide_click(&mut self, x: f32, y: f32, now: Instant) -> bool {
        if !self.guide_shown() || !self.guide_rect().is_some_and(|r| r.contains(x, y)) {
            return false;
        }
        let hit = self.guide.as_ref().and_then(|g| g.hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h));
        match hit {
            Some(Hit::Tab(view)) => {
                if self.guide.as_ref().is_some_and(|g| g.view != view) {
                    self.guide_switch(now);
                }
            }
            Some(Hit::Step(i)) => {
                if let Some(g) = self.guide.as_mut() {
                    if g.step != i {
                        g.step = i;
                        g.changed = Some(now);
                    }
                }
            }
            Some(Hit::Chapter(i)) => self.guide_set_chapter(i, now),
            None => {}
        }
        true
    }

    /// The wheel over the guide. True when it was over it.
    pub(super) fn guide_wheel(&mut self, x: f32, y: f32, by: f32) -> bool {
        if !self.guide_shown() || !self.guide_rect().is_some_and(|r| r.contains(x, y)) {
            return false;
        }
        self.guide_scroll(by);
        true
    }

    // ----- Drawing -----

    /// Lays out `markdown` at `width` (cached), with its text in `ink`.
    /// Returns its place in the cache.
    fn guide_md(&mut self, gpu: &Gpu, markdown: &str, width: f32, ink: Rgb) -> usize {
        let t = self.theme.clone();
        let theme_key = {
            use std::hash::{Hash, Hasher};
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            format!("{t:?}{ink:?}").hash(&mut hash);
            hash.finish()
        };
        let key = (markdown.to_string(), (width * self.scale) as u32, theme_key);
        if let Some(at) = self.guide.as_ref().and_then(|g| g.drawn.iter().position(|(k, _, _)| *k == key)) {
            return at;
        }
        let pieces = self.note_pieces(gpu, markdown, width, LOOK_BODY_SIZE, &Theme { fg: ink, ..t }, &[]);
        let h = pieces.last().map(|p| p.y + p.shown.h).unwrap_or(0.0);
        let Some(g) = self.guide.as_mut() else { return 0 };
        if g.drawn.len() > 24 {
            g.drawn.clear();
        }
        g.drawn.push((key, pieces, h));
        g.drawn.len() - 1
    }

    /// Draws the laid-out Markdown `at` with its top at `y`, into `out`.
    fn guide_put_md(&self, out: &mut Vec<Quad>, at: usize, x: f32, y: f32, clip: Rect) {
        let Some((_, pieces, _)) = self.guide.as_ref().and_then(|g| g.drawn.get(at)) else { return };
        for piece in pieces {
            let py = y + piece.y;
            if py + piece.shown.h < clip.y || py > clip.bottom() {
                continue;
            }
            self.put(out, &piece.shown, x + piece.x, py, crate::theme::NO_TINT, 1.0);
            if let Some((marker, mx)) = &piece.marker {
                self.put(out, marker, x + mx, py, self.theme.muted, 1.0);
            }
        }
    }

    fn guide_md_h(&self, at: usize) -> f32 {
        self.guide.as_ref().and_then(|g| g.drawn.get(at)).map_or(0.0, |d| d.2)
    }

    /// The guide, where it sits: its box, the head, the tabs, the body
    /// (scrolled, the current step kept in view) and the key line.
    pub(super) fn guide_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let Some((r, pane)) = self.guide_place() else { return Vec::new() };
        if !self.guide_shown() {
            return Vec::new();
        }
        let Some(chapter) = self.guide_chapter() else { return Vec::new() };
        let t = self.theme.clone();
        let s = self.scale;
        let edge = outline_colour(&t, self.palette);
        let (look, c) = (self.look(), self.ctx());
        let mut quads = if pane { look.pane(&c, r) } else { look.debrief_card(&c, r) };
        // The guide's own edge, bright (the mock-up's), inside the box.
        let inner = if pane { Rect::new(r.x + 8.0, r.y + 4.0, r.w - 14.0, r.h - 10.0) } else { r };
        quads.push(Quad::outline(inner.x * s, inner.y * s, inner.w * s, inner.h * s, 0.0, crate::silicon::px(1.0, s), 0.0, edge, 1.0));
        let mut hits: Vec<(Rect, Hit)> = Vec::new();
        let pad = 16.0;
        let (x, w) = (inner.x + pad, (inner.w - pad * 2.0).max(80.0));
        let mut y = inner.y + 12.0;
        let g = self.guide.as_ref().map(|g| (g.view, g.step, g.list)).unwrap_or((View::Rules, 0, None));
        let (view, step, list) = g;
        let chapters = &crate::guide::get().chapters;
        // The head: GUIDE · THE CHAPTER, then ⇧F1 chapters (and their names,
        // where they fit) on the right, or on a line of its own.
        let guide_w = self.text(gpu, "GUIDE · ", LOOK_TAG);
        self.put(&mut quads, &guide_w, x, y, t.ink_bright, 1.0);
        let (title, _) = self.fitted(gpu, &chapter.title.to_uppercase(), LOOK_TAG, w - guide_w.w);
        self.put(&mut quads, &title, x + guide_w.w, y, t.ink2, 1.0);
        let key = self.text(gpu, "⇧F1", LOOK_TAG);
        let others: Vec<&str> = chapters.iter().filter(|c| c.id != chapter.id).map(|c| c.title.as_str()).collect();
        let long = format!("chapters: {}", others.join(" · "));
        let head_w = guide_w.w + title.w + 24.0;
        let (words, wy, wx) = {
            let long_shown = self.text(gpu, &long, LOOK_TAG);
            let short_shown = self.text(gpu, "chapters", LOOK_TAG);
            let room = w - head_w;
            if key.w + 6.0 + long_shown.w <= room {
                let at = x + w - key.w - 6.0 - long_shown.w;
                (long_shown, y, at)
            } else if key.w + 6.0 + short_shown.w <= room {
                let at = x + w - key.w - 6.0 - short_shown.w;
                (short_shown, y, at)
            } else {
                y += 22.0;
                let (fit, _) = self.fitted(gpu, &long, LOOK_TAG, w - key.w - 6.0);
                (fit, y, x)
            }
        };
        self.put(&mut quads, &key, wx, wy, t.ink_bright, 1.0);
        self.put(&mut quads, &words, wx + key.w + 6.0, wy, t.ink2, 1.0);
        y += 26.0;
        // The tabs: Rules, Walkthrough (N of M), and W switches.
        let steps = chapter.steps.len();
        let tabs = [(View::Rules, "Rules".to_string()), (View::Steps, format!("Walkthrough, {} of {steps}", step + 1))];
        let mut tx = x;
        for (v, words) in tabs {
            let shown = self.text(gpu, &words, LOOK_TAG);
            let on = view == v && list.is_none();
            self.put(&mut quads, &shown, tx + 6.0, y, if on { t.ink_bright } else { t.ink2 }, 1.0);
            if on {
                self.solid(&mut quads, Rect::new(tx, y + shown.h + 5.0, shown.w + 12.0, 2.0), t.ink_bright, 1.0);
            }
            hits.push((Rect::new(tx, y - 6.0, shown.w + 12.0, shown.h + 12.0), Hit::Tab(v)));
            tx += shown.w + 22.0;
        }
        let wk = self.text(gpu, "W", LOOK_TAG);
        let sw = self.text(gpu, "switches", LOOK_TAG);
        if tx + wk.w + 6.0 + sw.w <= x + w {
            self.put(&mut quads, &wk, tx + 4.0, y, t.ink_bright, 1.0);
            self.put(&mut quads, &sw, tx + 4.0 + wk.w + 6.0, y, t.ink2, 1.0);
        }
        y += 24.0;
        self.solid(&mut quads, Rect::new(inner.x, y, inner.w, 1.0), t.rule, 1.0);
        y += 12.0;
        // The body, scrolled, clipped above the key line.
        let body = Rect::new(x, y, w, (inner.bottom() - FOOT_H - 8.0 - y).max(0.0));
        let mut one: Vec<Quad> = Vec::new();
        let scroll = self.guide.as_ref().map_or(0.0, |g| g.scroll);
        let top = body.y - scroll;
        let mut cy = 0.0;
        let mut current: Option<(f32, f32)> = None;
        if let Some(chosen) = list {
            // The chapter list: a row each, the chosen one lit.
            let head = self.text(gpu, "CHAPTERS", LOOK_TAG);
            self.put(&mut one, &head, x, top + cy, t.dim, 1.0);
            cy += 26.0;
            for (i, c) in chapters.iter().enumerate() {
                let row = Rect::new(x - 6.0, top + cy, w + 12.0, 34.0);
                if i == chosen {
                    self.solid(&mut one, row, t.raised, 1.0);
                    self.solid(&mut one, Rect::new(row.x, row.y + 4.0, 3.0, row.h - 8.0), edge, 1.0);
                }
                let shown = self.text(gpu, &c.title, LOOK_STEP);
                self.put(&mut one, &shown, x + 8.0, row.y + (row.h - shown.h) / 2.0, if i == chosen { t.ink_bright } else { t.ink2 }, 1.0);
                let here = if i == self.guide.as_ref().map_or(0, |g| g.chapter) { "open now" } else { "" };
                if !here.is_empty() {
                    let tag = self.text(gpu, here, LOOK_TAG);
                    self.put(&mut one, &tag, row.right() - tag.w - 10.0, row.y + (row.h - tag.h) / 2.0, t.dim, 1.0);
                }
                hits.push((row, Hit::Chapter(i)));
                if i == chosen {
                    current = Some((cy, cy + 34.0));
                }
                cy += 38.0;
            }
            let later = self.text(gpu, "Asking, Runs and Review come later.", LOOK_TAG);
            self.put(&mut one, &later, x, top + cy + 8.0, t.dim, 1.0);
            cy += 8.0 + later.h;
        } else if view == View::Rules {
            let at = self.guide_md(gpu, &chapter.rules, w, t.ink2);
            self.guide_put_md(&mut one, at, x, top + cy, body);
            cy += self.guide_md_h(at);
        } else {
            if self.guide_words_shown() {
                let at = self.guide_md(gpu, &chapter.words, w, t.dim);
                self.guide_put_md(&mut one, at, x, top + cy, body);
                cy += self.guide_md_h(at) + 14.0;
            }
            for (i, st) in chapter.steps.iter().enumerate() {
                let row_top = cy;
                let n = self.text(gpu, &format!("{}", i + 1), LOOK_TAG);
                let (cx0, cy0) = (x, top + cy + 3.0);
                let lit = i == step;
                let done = i < step;
                if lit {
                    one.push(Quad::rounded(cx0 * s, cy0 * s, 24.0 * s, 24.0 * s, 12.0 * s, edge, 1.0));
                } else {
                    one.push(Quad::outline(cx0 * s, cy0 * s, 24.0 * s, 24.0 * s, 12.0 * s, crate::silicon::px(1.5, s), 0.0, if done { t.ink2 } else { t.dim }, 1.0));
                }
                let num_ink = if lit { tab_ink(&t, edge) } else if done { t.ink2 } else { t.dim };
                self.put(&mut one, &n, cx0 + 12.0 - n.w / 2.0, cy0 + 12.0 - n.h / 2.0, num_ink, 1.0);
                let (title, _) = self.fitted(gpu, &st.title, LOOK_STEP.bold(), w - 36.0);
                self.put(&mut one, &title, x + 36.0, cy0 + 12.0 - title.h / 2.0, if lit { t.ink_bright } else { t.ink2 }, 1.0);
                cy += 32.0;
                if lit {
                    // The first walk: the step waits for you, said first so
                    // it's in view in any window (no blink, no pulse), with
                    // a bar in the outline's ink beside it.
                    if let Some(turn) = self.guide_your_turn() {
                        let y0 = cy;
                        for line in self.text.wrap(turn, self.px(LOOK_TAG.bold()), (w - 48.0) * s, 4) {
                            let shown = self.text(gpu, &line, LOOK_TAG.bold());
                            self.put(&mut one, &shown, x + 46.0, top + cy, t.ink_bright, 1.0);
                            cy += shown.h + 2.0;
                        }
                        self.solid(&mut one, Rect::new(x + 36.0, top + y0, 3.0, cy - y0 - 2.0), edge, 1.0);
                        cy += 8.0;
                    }
                    let at = self.guide_md(gpu, &st.body, w - 36.0, t.ink2);
                    self.guide_put_md(&mut one, at, x + 36.0, top + cy, body);
                    cy += self.guide_md_h(at) + 6.0;
                    let px = self.px(LOOK_TAG);
                    for line in self.text.wrap(&format!("Where: {}", st.place), px, (w - 36.0) * s, 3) {
                        let shown = self.text(gpu, &line, LOOK_TAG);
                        self.put(&mut one, &shown, x + 36.0, top + cy, t.dim, 1.0);
                        cy += shown.h + 2.0;
                    }
                    // What isn't outlined says why.
                    if let (None, Some(why)) = self.guide_outline() {
                        for line in self.text.wrap(&why, px, (w - 36.0) * s, 3) {
                            let shown = self.text(gpu, &line, LOOK_TAG);
                            self.put(&mut one, &shown, x + 36.0, top + cy, t.ink2, 1.0);
                            cy += shown.h + 2.0;
                        }
                    }
                    cy += 6.0;
                    current = Some((row_top, cy));
                }
                cy += 6.0;
                hits.push((Rect::new(x - 4.0, top + row_top, w + 8.0, cy - row_top), Hit::Step(i)));
                if i + 1 < steps {
                    self.solid(&mut one, Rect::new(x, top + cy, w, 1.0), t.rule, 1.0);
                    cy += 7.0;
                }
            }
        }
        // Scroll: the current step (or chosen chapter) kept in view.
        // When it doesn't all fit, MORE BELOW gets its own strip under the
        // text, so it never covers words.
        let more = self.text(gpu, "MORE BELOW · WHEEL", LOOK_TAG);
        let strip = if cy > body.h { more.h + 8.0 } else { 0.0 };
        let view = Rect::new(body.x, body.y, body.w, body.h - strip);
        let max = (cy - view.h).max(0.0);
        if let Some(g) = self.guide.as_mut() {
            g.scroll_max = max;
            if g.follow {
                if let Some((a, b)) = current {
                    if b - g.scroll > view.h {
                        g.scroll = (b - view.h).min(a);
                    }
                    if a < g.scroll {
                        g.scroll = a;
                    }
                }
                g.follow = false;
            }
            g.scroll = g.scroll.clamp(0.0, max);
            if (g.scroll - scroll).abs() > 0.5 {
                // Drawn again at the new scroll next frame; keep this one's
                // clicks off the moved rows.
                hits.retain(|(_, h)| matches!(h, Hit::Tab(_)));
            }
        }
        let clip = |q: Quad| q.clipped((view.x * s - 6.0 * s).round(), (view.y * s).round(), ((view.w + 12.0) * s).round(), (view.h * s).round());
        quads.extend(one.into_iter().map(clip));
        hits.retain(|(hr, h)| matches!(h, Hit::Tab(_)) || hr.overlaps(&view));
        if self.guide.as_ref().is_some_and(|g| g.scroll < g.scroll_max) {
            self.put(&mut quads, &more, view.right() - more.w, body.bottom() - more.h - 2.0, t.dim, 1.0);
        }
        // The key line.
        let foot = Rect::new(inner.x, inner.bottom() - FOOT_H, inner.w, FOOT_H);
        self.solid(&mut quads, Rect::new(foot.x, foot.y, foot.w, 1.0), t.rule, 1.0);
        let (back, next) = self.guide_can();
        let items: Vec<(Vec<(&str, bool)>, &str)> = if list.is_some() {
            vec![(vec![("↑ ↓", true)], "choose"), (vec![("Enter", true)], "open")]
        } else {
            vec![(vec![("[", back), ("]", next)], "guide back, next"), (vec![("W", true)], "rules or walkthrough")]
        };
        let esc_word = if list.is_some() { "back to the chapter" } else { "close guide" };
        let esc = self.text(gpu, "Esc", LOOK_TAG);
        let esc_w = self.text(gpu, esc_word, LOOK_TAG);
        let right = x + w;
        let ky = foot.y + (foot.h - esc.h) / 2.0;
        self.put(&mut quads, &esc, right - esc_w.w - 6.0 - esc.w, ky, t.ink_bright, 1.0);
        self.put(&mut quads, &esc_w, right - esc_w.w, ky, t.ink2, 1.0);
        let mut kx = x;
        let limit = right - esc_w.w - esc.w - 24.0;
        for (keys, word) in items {
            let shown: Vec<_> = keys.iter().map(|(k, can)| (self.text(gpu, k, LOOK_TAG), *can)).collect();
            let wd = self.text(gpu, word, LOOK_TAG);
            let need: f32 = shown.iter().map(|(k, _)| k.w + 6.0).sum::<f32>() + wd.w;
            if kx + need > limit {
                break;
            }
            let all = shown.iter().any(|(_, can)| *can);
            for (k, can) in &shown {
                self.put(&mut quads, k, kx, ky, if *can { t.ink_bright } else { t.dim }, 1.0);
                kx += k.w + 6.0;
            }
            self.put(&mut quads, &wd, kx, ky, if all { t.ink2 } else { t.dim }, 1.0);
            kx += wd.w + 18.0;
        }
        if let Some(g) = self.guide.as_mut() {
            g.hits = hits;
        }
        quads
    }

    /// The current step's outline: a solid 2 px edge round its thing and a
    /// round tab with its number at the top left. It draws in once (about
    /// 0.25 s) when the step changes; a cut with motion off. Never loops.
    pub(super) fn guide_outline_quads(&mut self, gpu: &Gpu, now: Instant) -> Vec<Quad> {
        if !self.guide_shown() {
            return Vec::new();
        }
        let (Some(r), _) = self.guide_outline() else { return Vec::new() };
        // Drawn by the window it's in.
        if !self.here(r) {
            return Vec::new();
        }
        let window = self.window_of(r);
        let Some(step) = self.guide.as_ref().map(|g| g.step) else { return Vec::new() };
        let t = self.theme.clone();
        let s = self.scale;
        let colour = outline_colour(&t, self.palette);
        let k = match self.guide.as_ref().and_then(|g| g.changed) {
            Some(at) if self.signals_traces_on() => crate::motion::playing(at, now, DRAW_IN).map_or(1.0, crate::motion::smooth),
            _ => 1.0,
        };
        // From a little larger, settling onto its thing as it fades in.
        let grow = (1.0 - k) * 0.04;
        let r = Rect::new(r.x - r.w * grow / 2.0, r.y - r.h * grow / 2.0, r.w * (1.0 + grow), r.h * (1.0 + grow));
        let mut quads = vec![Quad::outline(r.x * s, r.y * s, r.w * s, r.h * s, 4.0 * s, crate::silicon::px(2.0, s), 0.0, colour, k)];
        // The number's tab, kept inside the window.
        let (tx, ty) = ((r.x - 13.0).clamp(window.x + 1.0, window.right() - 27.0), (r.y - 13.0).clamp(window.y + 1.0, window.bottom() - 27.0));
        quads.push(Quad::rounded(tx * s, ty * s, 26.0 * s, 26.0 * s, 13.0 * s, colour, k));
        let n = self.text(gpu, &format!("{}", step + 1), LOOK_TAG.bold());
        self.put(&mut quads, &n, tx + 13.0 - n.w / 2.0, ty + 13.0 - n.h / 2.0, tab_ink(&t, colour), k);
        quads
    }
}

/// The ink on a tab filled with `fill`: the theme's darkest or brightest,
/// whichever reads better on it.
fn tab_ink(t: &Theme, fill: Rgb) -> Rgb {
    if contrast(t.die, fill) >= contrast(t.ink_bright, fill) {
        t.die
    } else {
        t.ink_bright
    }
}

// The first walk: Starting out's steps that wait for you.
mod walk;

#[cfg(test)]
mod tests;
