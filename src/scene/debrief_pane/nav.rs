//! The debrief's left side: the run's map (each page under the page it
//! hangs from, by the library's own links) or its review order. One click
//! on a row goes to its stop. A row's own drawing is `nav_row.rs`.

use std::collections::{BTreeSet, HashMap};

use super::focus::Focus;
use super::nav_row::{Marked, MARK, PAD};
use super::*;
use crate::debrief::Made;
use crate::graph::LinkKind;
use crate::scene::Button;

const LOOK_NAME: Look = Look::read(14.0);
const LOOK_NAME_WIDE: Look = Look::read(16.0);
/// How far a branch sets in, and the most it does.
const STEP: f32 = 22.0;
const DEEPEST: usize = 5;

/// The left side as laid out and last drawn.
#[derive(Debug, Default)]
pub(in crate::scene) struct Nav {
    /// A narrow window's list is open over the reader.
    pub list: bool,
    /// The row Enter goes to, with the list open or the ring on it.
    pub chosen: Place,
    /// The whole left column (no width: the window is narrow), the
    /// reader's side, the narrow window's row over it, and the chat
    /// beside it.
    pub side: Rect,
    pub reader: Rect,
    pub chooser: Option<Rect>,
    pub chat: Option<Rect>,
    /// The decision bar, under the reader or across a narrower window
    /// (`choices.rs`).
    pub bar: Rect,
    /// The rows' clip, as last drawn.
    pub area: Rect,
    scroll: f32,
    scroll_max: f32,
    /// What the scroll last followed: the stop, the view and the clip.
    follows: Option<(Place, bool, [i32; 4])>,
}

impl Nav {
    pub fn scroll_by(&mut self, by: f32) {
        self.scroll = (self.scroll + by).clamp(0.0, self.scroll_max);
    }

    /// The next draw scrolls to the stop again, wherever the wheel left it.
    pub fn follow_again(&mut self) {
        self.follows = None;
    }
}

/// What a row is.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::scene) enum Place {
    /// A stop, by its place in `Pane::stops`.
    Stop(usize),
    /// A page outside the run that one of its pages hangs from.
    Outside(String),
    Head(&'static str),
}

impl Default for Place {
    fn default() -> Place {
        Place::Stop(0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Row {
    pub place: Place,
    pub depth: usize,
    /// The row it hangs from.
    pub under: Option<usize>,
    /// The run's other stops it hangs from too: drawn once, said here.
    pub also: Vec<usize>,
}

impl Row {
    fn flat(place: Place) -> Row {
        Row { place, depth: 0, under: None, also: Vec::new() }
    }
}

/// A row laid out: its box in the scrolled column, its lines and what's
/// said under them.
pub(super) struct Laid {
    pub row: Row,
    pub at: Rect,
    pub look: Look,
    pub lines: Vec<String>,
    pub detail: Vec<String>,
}

/// One walk of the run's links: each page's pages in the run, and the
/// stops placed so far.
struct Walk<'a> {
    kids: HashMap<&'a str, BTreeSet<usize>>,
    ids: HashMap<usize, &'a str>,
    placed: BTreeSet<usize>,
}

impl Walk<'_> {
    fn branch(&mut self, at: usize, depth: usize, under: Option<usize>, rows: &mut Vec<Row>) {
        if !self.placed.insert(at) {
            return;
        }
        let here = rows.len();
        let from = under.map(|row| rows[row].place.clone());
        let also = self.kids.iter().filter(|(_, kids)| kids.contains(&at)).filter_map(|(id, _)| self.ids.iter().find(|(_, i)| *i == id).map(|(at, _)| *at));
        let mut also: Vec<usize> = also.filter(|p| from != Some(Place::Stop(*p))).collect();
        also.sort_unstable();
        rows.push(Row { place: Place::Stop(at), depth, under, also });
        let kids: Vec<usize> = self.ids.get(&at).and_then(|id| self.kids.get(id)).into_iter().flatten().copied().collect();
        for kid in kids {
            self.branch(kid, depth + 1, Some(here), rows);
        }
    }
}

impl Scene {
    /// The rows in the order drawn: every stop once, in either view.
    pub(super) fn nav_rows(&self) -> Vec<Row> {
        let Some(pane) = self.debrief.as_ref() else { return Vec::new() };
        if self.page_mode.is_some() {
            return (0..pane.stops().len()).map(|at| Row::flat(Place::Stop(at))).collect();
        }
        let mut rows = vec![Row::flat(Place::Stop(0))];
        let alone = self.branch_rows(pane, &mut rows);
        if !alone.is_empty() {
            rows.push(Row::flat(Place::Head("NOT LINKED TO ANOTHER STOP")));
            rows.extend(alone.into_iter().map(|at| Row::flat(Place::Stop(at))));
        }
        let by_hand: Vec<usize> = pane.stops().iter().enumerate().filter(|(_, s)| matches!(s, Stop::Fix(_) | Stop::Open(_))).map(|(at, _)| at).collect();
        if !by_hand.is_empty() {
            rows.push(Row::flat(Place::Head("YOURS TO DO BY HAND")));
            rows.extend(by_hand.into_iter().map(|at| Row::flat(Place::Stop(at))));
        }
        rows
    }

    /// The run's pages as they hang from each other, and from the pages
    /// outside it, by the links in the library. Links the run's copies show
    /// aren't the run's are left out; a run with no copies can't say, so
    /// its pages' links are taken as they are. Returns the page stops that
    /// nothing here joins.
    fn branch_rows(&self, pane: &Pane, rows: &mut Vec<Row>) -> Vec<usize> {
        let pages: Vec<(usize, &str)> = pane.stops().into_iter().enumerate().filter(|(_, s)| matches!(s, Stop::Page(_))).filter_map(|(at, s)| Some((at, pane.page_of(s)?))).collect();
        let at_of: HashMap<&str, usize> = pages.iter().map(|(at, id)| (*id, *at)).collect();
        let links = &pane.debrief.links;
        let mut walk = Walk { kids: HashMap::new(), ids: pages.iter().copied().collect(), placed: BTreeSet::new() };
        let mut inside: BTreeSet<usize> = BTreeSet::new();
        let mut outside: HashMap<usize, Vec<&str>> = HashMap::new();
        for link in self.graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.from != l.to) {
            let Some(&child) = at_of.get(link.to.as_str()) else { continue };
            if links.copied && matches!(links.made(&link.from, &link.to, &link.on), Made::Since | Made::Other) {
                continue;
            }
            if at_of.contains_key(link.from.as_str()) {
                walk.kids.entry(&link.from).or_default().insert(child);
                inside.insert(child);
            } else if self.graph.get(&link.from).is_some() {
                outside.entry(child).or_default().push(&link.from);
            }
        }
        let mut alone = Vec::new();
        // The pages at the top first; a ring of pages has none, so what's
        // left after them starts from its first.
        let tops = pages.iter().filter(|(at, _)| !inside.contains(at)).chain(pages.iter().filter(|(at, _)| inside.contains(at)));
        for (at, id) in tops {
            if walk.placed.contains(at) {
                continue;
            }
            let from = outside.get(at).filter(|_| !inside.contains(at)).map(|from| from.iter().find(|f| **f == links.centre).unwrap_or(&from[0]).to_string());
            let Some(from) = from else {
                if walk.kids.contains_key(id) {
                    walk.branch(*at, 0, None, rows);
                } else {
                    alone.push(*at);
                }
                continue;
            };
            // Every page that hangs from the same one goes under it.
            let top = rows.len();
            rows.push(Row::flat(Place::Outside(from.clone())));
            for (other, _) in &pages {
                if !inside.contains(other) && outside.get(other).is_some_and(|o| o.contains(&from.as_str())) {
                    walk.branch(*other, 1, Some(top), rows);
                }
            }
        }
        alone
    }

    /// A stop's name and what's said under it.
    fn nav_words(&self, pane: &Pane, at: usize, handled: &[Option<Handled>]) -> (String, String) {
        let d = &pane.debrief;
        match pane.stops().get(at).copied().unwrap_or(Stop::Answer) {
            Stop::Answer => ("The answer".into(), "WHAT THE RUN FOUND".into()),
            Stop::Page(i) => {
                let state = handled.get(i).copied().flatten().map_or_else(|| format!("{} · WAITING", grade_word(d.stops[i].grade)), |h| h.word().to_string());
                (self.stop_title(&d.stops[i]), state)
            }
            Stop::Fix(i) => (format!("Fix: {}", self.fix_title(&d.fixes[i])), "BY HAND · A FIX IT PROPOSED".into()),
            Stop::Open(i) => (self.title_words(&d.followups[i].text), "BY HAND · LEFT OPEN".into()),
        }
    }

    /// "2 decided · 5 waiting · 1 by hand".
    pub(super) fn nav_count(&self) -> String {
        let t = self.tally();
        let mut words = format!("{} decided · {} waiting", t.decided(), t.waiting);
        for (n, what) in [(t.fixes + t.open, "by hand"), (t.gone, "gone")] {
            if n > 0 {
                words.push_str(&format!(" · {n} {what}"));
            }
        }
        words
    }

    /// A view switch or reload can remove a branch from the list. Keep
    /// Enter on a visible row, even if the ring is in the header for now.
    pub(super) fn nav_rows_changed(&mut self) {
        let Some(pane) = self.debrief.as_ref() else { return };
        let missing = matches!(pane.nav.chosen, Place::Outside(_)) && !self.nav_rows().iter().any(|r| r.place == pane.nav.chosen);
        let focused = self.debrief_focus() == Some(Focus::Rows);
        if let Some(pane) = self.debrief.as_mut() {
            if missing {
                pane.nav.chosen = Place::Stop(pane.at);
            }
            if focused {
                pane.nav.follow_again();
            }
        }
    }

    /// Moves the choice in the list a row up or down, with the ring on it.
    pub(super) fn nav_choose(&mut self, by: isize) {
        let rows: Vec<Place> = self.nav_rows().into_iter().map(|r| r.place).filter(|p| !matches!(p, Place::Head(_))).collect();
        let Some(pane) = self.debrief.as_mut() else { return };
        let here = rows.iter().position(|p| *p == pane.nav.chosen).unwrap_or(0);
        if let Some(to) = rows.get(here.saturating_add_signed(by).min(rows.len().saturating_sub(1))) {
            pane.nav.chosen = to.clone();
        }
        self.focus_on(Some(Focus::Rows));
    }

    /// The wheel over the left side, or over the list open in its place.
    pub(in crate::scene) fn nav_wheel(&mut self, x: f32, y: f32, by: f32) -> bool {
        let list = self.debrief_list_shows();
        let Some(nav) = self.debrief.as_mut().map(|p| &mut p.nav) else { return false };
        let on = if list { nav.reader } else { nav.side };
        if !on.contains(x, y) {
            return false;
        }
        nav.scroll_by(by);
        true
    }

    /// The column in `r`: its name and the count, a bar with a part for
    /// each stop, and the rows, scrolled so the stop being read shows.
    /// Short of the column's height, it's centred in it, as the stop is.
    pub(super) fn nav_quads(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let s = self.scale;
        let map = self.page_mode.is_none();
        let mut quads = Vec::new();
        self.solid(&mut quads, r, if map { t.die } else { t.bench }, 1.0);
        let Some((at, total)) = self.debrief.as_ref().map(|p| (p.at, p.stops().len())) else { return quads };
        let handled = self.handled();
        let preview = self.previewing().map(|_| self.focus.clone());
        let reading = (!self.debrief_ended()).then_some(at);
        let marked = Marked { at: reading, chosen: self.focused_row(), preview };
        let wide = r.w >= 560.0;
        let pad = match r.w {
            w if w >= 640.0 => 48.0,
            w if w >= 440.0 => 24.0,
            _ => 12.0,
        };
        let (x, w) = (r.x + pad, (r.w - pad * 2.0).max(60.0));
        let laid = self.nav_laid((x, w, wide), &handled, &marked);
        let height = laid.last().map_or(0.0, |l| l.at.bottom() + 10.0);
        let name = self.text(gpu, if map { "RUN MAP" } else { "REVIEW ORDER" }, self.label_face(LOOK_TAG));
        let count = self.nav_count();
        let (count, _) = self.fitted(gpu, &count, self.label_face(LOOK_TAG), w);
        let beside = name.w + 16.0 + count.w <= w;
        let head = if beside { 0.0 } else { name.h + 4.0 } + count.h + 28.0;
        let over: f32 = if wide { 20.0 } else { 12.0 };
        let mut y = r.y + over.max(((r.h - head - height) / 2.0).floor());
        if map {
            // Round the words and rows, never behind them.
            self.dots(&mut quads, r, Rect::new(x, y, w, head + height).inset(-8.0));
        }
        self.put(&mut quads, &name, x, y, t.ink2, 1.0);
        if !beside {
            y += name.h + 4.0;
        }
        self.put(&mut quads, &count, if beside { x + w - count.w } else { x }, y, t.ink_bright, 1.0);
        y += count.h + 10.0;
        self.nav_parts(&mut quads, (x, y, w), total, reading.filter(|_| marked.preview.is_none()), &handled);
        y += 18.0;
        let mut area = Rect::new(r.x, y, r.w, (r.bottom() - y).max(0.0));
        if height > area.h {
            area.h = (area.h - MORE_ROOM).max(0.0);
        }
        let scroll = self.nav_follow(&laid, area, height, map, marked.chosen.clone().unwrap_or(Place::Stop(at)));
        let shift = |q: Rect| Rect::new(q.x, q.y + area.y - scroll, q.w, q.h);
        let mut body = Vec::new();
        for l in &laid {
            if let Some(from) = l.row.under {
                let (from, to) = (shift(laid[from].at), shift(l.at));
                let (wx, wy) = (from.x + STEP / 2.0, to.y + PAD + MARK / 2.0);
                self.solid(&mut body, Rect::new(wx, from.bottom(), 1.0, wy - from.bottom()), t.bus_children, 1.0);
                self.solid(&mut body, Rect::new(wx, wy, to.x - wx, 1.0), t.bus_children, 1.0);
            }
        }
        for l in &laid {
            let b = shift(l.at);
            if b.bottom() < area.y || b.y > area.bottom() {
                continue;
            }
            let done = matches!(l.row.place, Place::Stop(n) if n > 0 && handled.get(n - 1).is_some_and(Option::is_some));
            self.nav_row(gpu, &mut body, l, b, &marked, done);
            let top = b.y.max(area.y);
            let hit = Rect::new(b.x, top, b.w, b.bottom().min(area.bottom()) - top);
            match &l.row.place {
                Place::Stop(n) if hit.h > 0.0 => self.button(hit, Button::DebriefStop(*n)),
                Place::Outside(id) if hit.h > 0.0 => self.button(hit, Button::DebriefPage(id.clone())),
                Place::Stop(_) | Place::Outside(_) | Place::Head(_) => {}
            }
        }
        quads.extend(body.into_iter().map(|q| q.clipped((area.x * s).round(), (area.y * s).round(), (area.w * s).round(), (area.h * s).round())));
        if scroll + area.h < height - 1.0 {
            self.more_below(gpu, &mut quads, Rect::new(x, area.y, w, area.h));
        }
        quads
    }

    /// Scrolls to the stop being read (or chosen) when it, the view or the
    /// room changed; the wheel has it until then.
    fn nav_follow(&mut self, laid: &[Laid], area: Rect, height: f32, map: bool, to: Place) -> f32 {
        let row = laid.iter().find(|l| l.row.place == to).map(|l| l.at);
        let Some(pane) = self.debrief.as_mut() else { return 0.0 };
        let nav = &mut pane.nav;
        let key = (to, map, [area.x, area.y, area.w, area.h].map(|v| v as i32));
        nav.area = area;
        nav.scroll_max = (height - area.h).max(0.0);
        if let Some(b) = row.filter(|_| nav.follows.as_ref() != Some(&key)) {
            nav.follows = Some(key);
            nav.scroll = nav.scroll.min(b.y - 10.0).max(b.bottom() + 10.0 - area.h);
        }
        nav.scroll = nav.scroll.clamp(0.0, nav.scroll_max);
        nav.scroll
    }

    fn nav_laid(&mut self, (x, w, wide): (f32, f32, bool), handled: &[Option<Handled>], marked: &Marked) -> Vec<Laid> {
        let look = if wide { LOOK_NAME_WIDE } else { LOOK_NAME };
        let (s, map) = (self.scale, self.page_mode.is_none());
        let gap = match (map, wide) {
            (true, true) => 12.0,
            (true, false) => 8.0,
            (false, _) => 2.0,
        };
        let (line, tag) = (self.line_h(look), self.line_h(self.label_face(LOOK_TAG)));
        let mut y = 0.0;
        let mut out = Vec::new();
        for row in self.nav_rows() {
            let (name, mut state) = match &row.place {
                Place::Stop(n) => self.debrief.as_ref().map(|p| self.nav_words(p, *n, handled)).unwrap_or_default(),
                Place::Outside(id) => (self.graph.get(id).map_or_else(|| id.clone(), |p| self.title_words(&p.title)), "NOT IN THIS RUN".to_string()),
                Place::Head(words) => {
                    y += 10.0;
                    out.push(Laid { at: Rect::new(x, y, w, tag + 4.0), look: self.label_face(LOOK_TAG), lines: vec![words.to_string()], detail: Vec::new(), row });
                    y += tag + 4.0 + gap;
                    continue;
                }
            };
            let what = match &row.place {
                Place::Outside(_) if marked.reads(&row.place) => Some("PREVIEWING"),
                place if marked.reads(place) => Some("NOW READING"),
                place if marked.paused(place) => Some("PAUSED"),
                place if marked.chosen.as_ref() == Some(place) => Some("ENTER OPENS IT"),
                _ => None,
            };
            if let Some(what) = what {
                state = format!("{what} · {state}");
            }
            let mut detail = vec![state];
            if !row.also.is_empty() {
                let stops: Vec<String> = row.also.iter().map(usize::to_string).collect();
                detail.push(format!("ALSO UNDER {}", stops.join(", ")));
            }
            let set_in = row.depth.min(DEEPEST) as f32 * STEP;
            let room = (w - set_in - PAD * 2.0 - MARK - 10.0).max(40.0);
            let lines = self.text.wrap(&name, self.px(look), room * s, 2);
            let words = lines.len().max(1) as f32 * line + 3.0 + tag * detail.len() as f32;
            let h = words.max(MARK) + PAD * 2.0;
            out.push(Laid { at: Rect::new(x + set_in, y, w - set_in, h), look, lines, detail, row });
            y += h + gap;
        }
        out
    }
}
