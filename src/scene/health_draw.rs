//! Drawing HEALTH (`health_pane.rs`), the review list's merge screen, and the
//! hot bus's warm trunk.
//!
//! HEALTH is drawn by one function into a rect: the side pane's notes place
//! (with This link's under it, as Settings), or, in a window with no side
//! pane, a box over the map (B's box, `b-box.html`). The page has a head
//! (what it is, how to close), a list that scrolls (tiles, sections and
//! rows; the chosen row lit with the focus edge, the map on its page) and
//! a foot (the garden key, or the list's keys). Every row is also a button
//! that chooses it, as ↑ ↓ do.
//!
//! The merge screen (`merge_quads`) takes the notes' place while the review
//! list is open on a merge row: DROP and what it loses, KEEP and what it
//! gets, why they paired, and that one Ctrl+Z puts it back.

use std::time::Instant;

use super::health_pane::{Row, Screen, Section};
use super::*;

mod hunches;

/// Page Up/Down's scroll.
pub const PAGE_STEP: f32 = 240.0;

/// The review list's merge strip (no side pane): its lines, and the list's
/// row height it's counted in.
const MERGE_STRIP_LINES: usize = 5;
/// A stray row's mark box (Space), logical px square.
const STRAY_MARK: f32 = 12.0;
const REVIEW_ROW_H: f32 = 34.0;

const LOOK_HEAD: Look = Look::data(13.0).bold();
const LOOK_HINT: Look = Look::data(12.0);
const LOOK_SECTION: Look = Look::data(12.0).bold();
/// A row's page title, a topic's name, and the merge screen's titles and
/// lines are reading text: they grow with the reading size, and so do the
/// rows that hold them (`grow`).
const LOOK_ROW: Look = Look::read(15.0).for_reading();
const LOOK_TOPIC: Look = Look::read(13.0).for_reading();
const LOOK_RIGHT: Look = Look::data(12.0);
const LOOK_BIG: Look = Look::read(24.0).bold();
const LOOK_FOOT: Look = Look::read(13.0);
const LOOK_BODY: Look = Look::read(13.0).for_reading();
const LOOK_CARD_TITLE: Look = Look::read(16.0).bold().for_reading();

/// Heights of the list's parts (logical pixels), at reading size 100%.
/// The small window's box: a tile has its count, its name and its small
/// words (the week's growth, "past 9") where they fit whole.
const TILE_H_BOX: f32 = 66.0;
/// The side column's tiles: count and word only, one row of five from
/// this content width, else two rows of three. Measured: "HOT BUSES" is
/// 67 px wide, so with 8 each side and 4 gaps five need 452.
const TILE_H_ROW: f32 = 58.0;
const TILES_FIVE_FROM: f32 = 452.0;
/// The small box: all nine counts in two rows of five from this width
/// ("AGENT PILE", 74 px, with 10 each side), else five in two rows of three.
const BOX_NINE_FROM: f32 = 502.0;
const TILE_GAP: f32 = 8.0;
const SECTION_H: f32 = 30.0;
const ROW_H: f32 = 28.0;
/// A pair's chips under its titles' row.
const CHIPS_H: f32 = 26.0;
const BAR_H: f32 = 24.0;
const LINE_H: f32 = 20.0;

/// One part of the list, in order.
#[derive(Debug, Clone)]
enum Block {
    Tiles,
    /// A line (or two) of words, dim.
    Words(Vec<String>),
    /// A section's title (its place in the screen's rows, open or folded):
    /// its name, and a hint at the right.
    Head(usize, bool, String, Option<String>),
    /// A row: its place in the screen's rows.
    Row(usize),
}

/// What a merge does, as the merge screen says it.
#[derive(Debug, Clone, PartialEq)]
pub struct MergeView {
    pub drop: String,
    pub keep: String,
    pub drop_sources: usize,
    /// DROP's sources KEEP already has (kept once).
    pub shared: usize,
    pub keep_sources: usize,
    /// DROP's links that move to KEEP, and those KEEP already has.
    pub links_move: usize,
    pub links_kept: usize,
    /// A link between the two (it drops).
    pub between: bool,
    pub why: Vec<String>,
}

impl Scene {
    /// How many children the page on show has, when that's more than
    /// `graph::LONG_BUS` (the same 9 the die folds at and `health` counts
    /// hot): its children bus runs hot.
    pub fn runs_hot(&self) -> Option<usize> {
        if self.graph.is_top(&self.focus) {
            return None;
        }
        let n = self.graph.neighbours(&self.focus).children.len();
        (n > graph::LONG_BUS).then_some(n)
    }

    /// The children bus's trunk colour now (the user's warm trunk, Nov 29
    /// 2026): copper, or `hot` on a hot bus. Arriving on a hot page it
    /// warms from copper once, over `motion::HOT_WARM`, eased out, then
    /// stays; with motion off it's hot at once. The drops keep their label
    /// builds in copper; the badge says it in words.
    pub fn children_trunk(&self, now: Instant) -> Rgb {
        let (copper, hot) = (self.theme.bus_children, self.theme.hot);
        if self.runs_hot().is_none() {
            return copper;
        }
        let k = match self.arrived.as_ref().filter(|_| self.signals_traces_on()) {
            // Still zooming in: copper until it lands.
            Some((start, _)) if now < *start => 0.0,
            Some((start, _)) => crate::motion::playing(*start, now, crate::motion::HOT_WARM).map_or(1.0, crate::motion::soft_out),
            None => 1.0,
        };
        crate::motion::breathe(copper, hot, k)
    }

    /// Where HEALTH draws now: the notes' place, or its box over the map
    /// (no side pane). None when it's closed or something else has the pane.
    pub(super) fn health_rect(&self) -> Option<Rect> {
        self.health.as_ref()?;
        if self.layout.side.is_some() {
            return (self.pane_shows() == super::side_pane::PaneShows::Health).then_some(self.layout.notes);
        }
        Some(self.health_box_rect())
    }

    /// The box over the map in a small window: the die's width, from under
    /// the top bar down to the machine panel (or the narrow board).
    pub(super) fn health_box_rect(&self) -> Rect {
        let (sw, sh) = self.layout.size;
        let w = (sw - 16.0).min(760.0);
        let x = (sw - w) / 2.0;
        let y = self.layout.top.bottom() + 8.0;
        let floor = if self.layout.side.is_some() { self.layout.panel.y } else { self.layout.board.y.min(self.layout.panel.y) };
        Rect::new(x, y, w, (floor.min(sh) - y - 8.0).max(80.0))
    }

    /// HEALTH in the notes' place.
    pub(super) fn health_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let r = self.layout.notes;
        let mut quads = self.look().pane(&self.ctx(), r);
        self.note_links.clear();
        self.source_rows.clear();
        quads.extend(self.health_page(gpu, r));
        quads
    }

    /// HEALTH as a box over the map, in a window with no side pane.
    pub(super) fn health_box_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        if self.health.is_none() || self.layout.side.is_some() {
            return Vec::new();
        }
        let r = self.health_box_rect();
        let veil = (self.size.0, (self.layout.panel.y * self.scale).round());
        let mut quads = self.look().modal(&self.ctx(), r, veil);
        quads.extend(self.health_page(gpu, r));
        quads
    }

    /// The list's parts for the screen showing.
    fn health_blocks(&mut self, w: f32) -> Vec<Block> {
        let Some(pane) = self.health.as_ref() else { return Vec::new() };
        let (screen, r) = (pane.screen, pane.report.clone());
        let rows = self.health_rows();
        let wrap = |scene: &mut Scene, text: &str| scene.text.wrap(text, scene.px(LOOK_HINT), w * scene.scale, 2);
        let mut out = Vec::new();
        let (cols, rows_of_tiles) = self.tiles_now(w);
        match screen {
            Screen::Health => {
                out.push(Block::Tiles);
                // Five tiles: the other counts in words under them (the
                // side column's tiles have no small words, so the week's
                // growth is said here too).
                if Self::tile_count(cols, rows_of_tiles) == 5 {
                    let orphans = if r.orphans.len() == 1 { "1 orphan".to_string() } else { format!("{} orphans", r.orphans.len()) };
                    let week = match r.growth {
                        Some(g) if self.layout.side.is_some() => format!("+{} this week, {} yours · ", g.by_agents + g.by_user, g.by_user),
                        _ => String::new(),
                    };
                    let more = format!("{week}{} agent pages, {} agent labels · {orphans} · {} topics, {} pages under none", r.agent_pages.len(), r.agent_labels, r.topics.len(), r.untopiced);
                    let lines = if week.is_empty() { wrap(self, &more) } else { self.text.wrap(&more, self.px(LOOK_HINT), w * self.scale, 3) };
                    out.push(Block::Words(lines));
                }
                for (section, name, count, hint) in [
                    (Section::Buses, format!("{} BIGGEST BUSES", r.biggest.len()), format!(" · {} HOT", r.hot.len()), Some("THE MAP IS ON THE LIT ONE".to_string())),
                    (Section::Dupes, format!("LIKELY DUPLICATES · {}", r.dupes.len()), String::new(), Some(if r.dupes.len() > super::health_pane::DUPES_SHOWN { "D LISTS THEM ALL".to_string() } else { "D LISTS THEM".to_string() })),
                    (Section::Orphans, format!("ORPHANS · {}", r.orphans.len()), String::new(), Some("NO LINK AT ALL".to_string())),
                    (Section::Topics, "PAGES PER TOPIC".to_string(), format!(" · {} TOPICS", r.topics.len()), None),
                ] {
                    // Its title, a row of its own (a click or Space folds
                    // it); folded, the title says its count and the rows
                    // and words under it go.
                    let at = rows.iter().position(|row| *row == Row::Head(section)).unwrap_or(0);
                    if self.section_folded(section) {
                        out.push(Block::Head(at, true, format!("{name}{count}"), None));
                        continue;
                    }
                    out.push(Block::Head(at, false, name, hint));
                    let mine: Vec<usize> = rows.iter().enumerate().filter(|(_, row)| row.section() == Some(section) && !matches!(row, Row::Head(_))).map(|(i, _)| i).collect();
                    if mine.is_empty() {
                        out.push(Block::Words(vec!["None now.".into()]));
                    }
                    out.extend(mine.into_iter().map(Block::Row));
                    if section == Section::Orphans && r.orphans.len() > super::health_pane::ORPHANS_SHOWN {
                        out.push(Block::Words(vec![format!("{} more", r.orphans.len() - super::health_pane::ORPHANS_SHOWN)]));
                    }
                    if section == Section::Topics && r.untopiced > 0 {
                        out.push(Block::Words(vec![format!("{} pages under no topic", r.untopiced)]));
                    }
                }
            }
            Screen::Strays => {
                out.push(Block::Words(wrap(self, "CLAIMS WITH NO QUESTION OR WORK ABOVE THEM. A LIST, NOT A RULE: PEOPLE, EVENTS AND WORKS NEVER COUNT.")));
                if rows.is_empty() {
                    out.push(Block::Words(vec!["No strays now.".into()]));
                }
                out.extend((0..rows.len()).map(Block::Row));
            }
            Screen::Dupes => {
                out.push(Block::Words(wrap(self, "EACH PAIR SAYS WHY. THE GARDENER PROPOSES A MERGE; YOU CONFIRM IT IN THE REVIEW LIST (CTRL+R).")));
                if rows.is_empty() {
                    out.push(Block::Words(vec!["No likely duplicates now.".into()]));
                }
                out.extend((0..rows.len()).map(Block::Row));
            }
            Screen::Hunches => out.extend(self.hunches_blocks(w, &rows)),
        }
        out
    }

    /// The tiles' columns and rows (step 7.7b-2 added HUNCHES after
    /// STRAYS). In the side column five compact counts: one row wherever
    /// five fit, else two rows of three. The small window's box: all nine
    /// in two rows of five where it's wide, five in two rows of three
    /// where it isn't.
    pub(super) fn tile_grid(side: bool, w: f32) -> (usize, usize) {
        match (side, w) {
            (true, w) if w >= TILES_FIVE_FROM => (5, 1),
            (false, w) if w >= BOX_NINE_FROM => (5, 2),
            _ => (3, 2),
        }
    }

    /// How many tiles a grid draws: every count (nine) where it has room,
    /// else the first five, the rest said in words under them.
    pub(super) fn tile_count(cols: usize, rows: usize) -> usize {
        if cols * rows >= 9 { 9 } else { 5 }
    }

    /// The tiles' grid where they draw now.
    fn tiles_now(&self, w: f32) -> (usize, usize) {
        Self::tile_grid(self.layout.side.is_some(), w)
    }

    fn block_h(&self, block: &Block, w: f32) -> f32 {
        match block {
            Block::Tiles => {
                let (_, rows) = self.tiles_now(w);
                rows as f32 * (self.tile_h() + TILE_GAP) + 4.0
            }
            Block::Words(lines) => lines.len().max(1) as f32 * LINE_H + 6.0,
            Block::Head(..) => SECTION_H,
            Block::Row(i) => {
                let row = self.health_rows().get(*i).copied();
                let g = self.grow();
                match row {
                    Some(Row::Hunch(_) | Row::Refusal(_)) => (ROW_H * g).round() + self.hunch_line2_h(),
                    Some(Row::Dupe(_)) => (ROW_H * g).round() + CHIPS_H,
                    Some(Row::Topic(_)) => (BAR_H * g).round(),
                    _ => (ROW_H * g).round(),
                }
            }
        }
    }

    /// A tile's height: the side column's (count and word), or the small
    /// box's.
    fn tile_h(&self) -> f32 {
        if self.layout.side.is_some() { TILE_H_ROW } else { TILE_H_BOX }
    }

    /// How much the rows grow with the reading size: its factor as drawn
    /// (1 at 100% and below, where the rows keep their height).
    fn grow(&self) -> f32 {
        (self.logical_size(LOOK_ROW) / LOOK_ROW.size).max(1.0)
    }

    /// The page: head, list, foot, in `r`.
    fn health_page(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let mut quads = Vec::new();
        let Some(pane) = self.health.as_ref() else { return quads };
        let (screen, asking, chosen) = (pane.screen, pane.asking, self.health_rows().get(pane.rows[pane.screen as usize]).map(|_| pane.rows[pane.screen as usize]));
        let report = pane.report.clone();
        let t = self.theme.clone();
        let s = self.scale;
        let (look, c) = (self.look(), self.ctx());
        let pad = if r.w >= 600.0 { 28.0 } else { 16.0 };
        let (x, w) = (r.x + pad, (r.w - pad * 2.0).max(60.0));
        // The head.
        let y = r.y + 12.0;
        let (head, close) = match screen {
            Screen::Health => (format!("HEALTH · {} PAGES", report.pages), "CTRL+G OR ESC CLOSES"),
            Screen::Strays if !pane.marks.is_empty() => (format!("HEALTH › STRAYS · {} · {} MARKED", report.strays.len(), pane.marks.len()), "BKSP: HEALTH"),
            Screen::Strays => (format!("HEALTH › STRAYS · {}", report.strays.len()), "BKSP: HEALTH"),
            Screen::Dupes => (format!("HEALTH › DUPES · {}", report.dupes.len()), "BKSP: HEALTH"),
            Screen::Hunches => (format!("HEALTH › HUNCHES · {}", pane.hunches.worth_hunting()), "BKSP: HEALTH"),
        };
        let (head, _) = self.fitted(gpu, &head, LOOK_HEAD, w);
        self.put(&mut quads, &head, x, y, t.ink2, 1.0);
        let right = self.text(gpu, close, LOOK_HINT);
        if head.w + 16.0 + right.w <= w {
            self.put(&mut quads, &right, x + w - right.w, y + (head.h - right.h) / 2.0, t.dim, 1.0);
        }
        let top = y + head.h + 8.0;
        self.solid(&mut quads, Rect::new(x, top, w, 1.0), t.rule, 1.0);
        // The foot, from the bottom up.
        // Measured first (far off the window, so its tip can't catch the
        // pointer), then laid at its place.
        let (_, foot_h) = self.health_foot(gpu, Rect::new(x, -1.0e5, w, r.h), screen, asking);
        let foot_y = r.bottom() - foot_h - 10.0;
        let (foot_quads, _) = self.health_foot(gpu, Rect::new(x, foot_y, w, foot_h), screen, asking);
        let list = Rect::new(r.x, top + 6.0, r.w, (foot_y - 8.0 - (top + 6.0)).max(0.0));
        if let Some(pane) = self.health.as_mut() {
            pane.foot_h = foot_h;
        }
        // "MORE BELOW" sits over the list's last line: the chosen row is
        // scrolled clear of it.
        let more_h = self.text(gpu, "MORE BELOW · WHEEL", LOOK_HINT).h + 6.0;
        // Lay the list out, scroll the chosen row into view, then draw it.
        let blocks = self.health_blocks(w);
        let heights: Vec<f32> = blocks.iter().map(|b| self.block_h(b, w)).collect();
        let total: f32 = heights.iter().sum::<f32>() + 8.0;
        let chosen_at = chosen.and_then(|c| blocks.iter().position(|b| matches!(b, Block::Row(i) | Block::Head(i, ..) if *i == c)));
        if let Some(pane) = self.health.as_mut() {
            pane.scroll_max = (total - list.h).max(0.0);
            if pane.follow {
                if let Some(at) = chosen_at {
                    let row_top: f32 = heights[..at].iter().sum::<f32>() + 4.0;
                    let row_bottom = row_top + heights[at];
                    // A section's first row brings its name into view too.
                    let lead = if at > 0 && matches!(blocks[at - 1], Block::Head(..)) { heights[at - 1] } else { 0.0 };
                    // The page's top (the tiles) while the row shows whole with it.
                    let room = if row_bottom < total - 0.5 { list.h - more_h } else { list.h };
                    if row_bottom <= room {
                        pane.scroll = 0.0;
                    } else if row_top - lead < pane.scroll {
                        pane.scroll = row_top - lead;
                    } else if row_bottom > pane.scroll + room {
                        pane.scroll = row_bottom - room;
                    }
                }
                pane.follow = false;
            }
            pane.scroll = pane.scroll.clamp(0.0, pane.scroll_max);
            // Where the list shows to: its foot, or MORE BELOW's top.
            pane.shown_to = if pane.scroll < pane.scroll_max - 0.5 { list.bottom() - more_h } else { list.bottom() };
        }
        let (scroll, scroll_max, shown_to) = self.health.as_ref().map(|p| (p.scroll, p.scroll_max, p.shown_to)).unwrap_or((0.0, 0.0, list.bottom()));
        // The rows show down to MORE BELOW's top across the list's whole
        // width, not only under its plate (the usability audit, Dec 2026:
        // the last row drew through it).
        let shown = Rect::new(list.x, list.y, list.w, (shown_to - list.y).max(0.0));
        let buttons_from = self.buttons.len();
        let mut drawn = Vec::new();
        let mut by = list.y + 4.0 - scroll;
        let rows = self.health_rows();
        for (block, h) in blocks.iter().zip(&heights) {
            if by + h >= list.y - 40.0 && by <= list.bottom() + 40.0 {
                match block {
                    Block::Tiles => drawn.extend(self.health_tiles(gpu, x, by, w, &report, chosen.and_then(|c| rows.get(c)).copied())),
                    Block::Words(lines) => {
                        let mut ly = by + 2.0;
                        for line in lines {
                            let (shown, _) = self.fitted(gpu, line, LOOK_HINT, w);
                            self.put(&mut drawn, &shown, x, ly, t.dim, 1.0);
                            ly += LINE_H;
                        }
                    }
                    Block::Head(i, folded, name, hint) => {
                        // ▾ open or ▸ folded, the name, the hint, and the
                        // key at the right: Space, lit when Tab has reached
                        // the title (where it acts), dimmed, not hidden,
                        // where it doesn't. The whole line is a button.
                        let lit = Some(*i) == chosen;
                        let rect = Rect::new(x - 6.0, by, w + 12.0, *h);
                        if lit {
                            drawn.extend(look.row_lit(&c, rect));
                            drawn.extend(look.setting_row(&c, Rect::new(x - 6.0, by + 2.0, 3.0, h - 4.0)));
                        }
                        let key = self.text(gpu, "SPACE", LOOK_HINT);
                        let probe = self.text(gpu, name, LOOK_SECTION);
                        let sy = by + SECTION_H - probe.h - 6.0;
                        let mark_w = self.fold_mark(&mut drawn, x, sy + probe.h / 2.0, !*folded, t.ink2);
                        let nx = x + mark_w + 6.0;
                        let (shown, _) = self.fitted(gpu, name, LOOK_SECTION, (w - (nx - x) - key.w - 12.0).max(0.0));
                        self.put(&mut drawn, &shown, nx, sy, if lit { t.ink_bright } else { t.ink2 }, 1.0);
                        self.put(&mut drawn, &key, x + w - key.w, sy + (shown.h - key.h) / 2.0, if lit { t.ink2 } else { t.dim }, 1.0);
                        if let Some(hint) = hint {
                            let room = x + w - key.w - 12.0 - (nx + shown.w + 16.0);
                            if room >= 40.0 {
                                let (hint, _) = self.fitted(gpu, hint, LOOK_HINT, room);
                                self.put(&mut drawn, &hint, x + w - key.w - 12.0 - hint.w, sy + (shown.h - hint.h) / 2.0, t.dim, 1.0);
                            }
                        }
                        self.button(rect, Button::HealthRow(*i));
                    }
                    Block::Row(i) => {
                        if let Some(row) = rows.get(*i).copied() {
                            let rect = Rect::new(x - 6.0, by, w + 12.0, *h);
                            let lit = Some(*i) == chosen;
                            if lit {
                                drawn.extend(look.row_lit(&c, rect));
                                drawn.extend(look.setting_row(&c, Rect::new(x - 6.0, by + 2.0, 3.0, h - 4.0)));
                            }
                            drawn.extend(self.health_row_quads(gpu, row, Rect::new(x, by, w, *h), lit, &report));
                            self.button(rect, Button::HealthRow(*i));
                        }
                    }
                }
            }
            by += h;
        }
        quads.extend(drawn.into_iter().map(|q| clip_to(q, shown, s)));
        // More below: a thin rule and the words, as Settings says it.
        if scroll < scroll_max - 0.5 {
            quads.push(Quad::solid((list.x * s).round(), (list.bottom() * s).round(), (list.w * s).round(), crate::silicon::px(1.0, s), t.rule, 1.0));
            let more = self.text(gpu, "MORE BELOW · WHEEL", LOOK_HINT);
            let (mx, my) = (x + w - more.w, list.bottom() - more.h - 2.0);
            self.solid(&mut quads, Rect::new(mx - 4.0, my - 2.0, more.w + 8.0, more.h + 4.0), t.bench, 1.0);
            self.put(&mut quads, &more, mx, my, t.dim, 1.0);
        }
        // Rows are buttons only where they show whole, above MORE BELOW.
        let whole = |b: &Rect| b.y >= list.y - 0.5 && b.bottom() <= shown.bottom() + 0.5;
        let mine = self.buttons.split_off(buttons_from.min(self.buttons.len()));
        self.buttons.extend(mine.into_iter().filter(|(b, _)| whole(b)));
        // The foot over everything, at its place.
        self.solid(&mut quads, Rect::new(x, foot_y - 6.0, w, 1.0), t.rule, 1.0);
        quads.extend(foot_quads);
        quads
    }

    /// The tiles: every count at once (9 in the small box where it's wide,
    /// 5 elsewhere, the rest said in words under them). The tile of the chosen row's
    /// section is lit.
    fn health_tiles(&mut self, gpu: &Gpu, x: f32, y: f32, w: f32, r: &crate::health::Health, chosen: Option<Row>) -> Vec<Quad> {
        let t = self.theme.clone();
        let (look, c) = (self.look(), self.ctx());
        let mut quads = Vec::new();
        let (cols, rows) = self.tiles_now(w);
        // The side column's tiles: count and word only (the week's
        // growth is said in the words under them).
        let compact = self.layout.side.is_some();
        let hunches = self.health.as_ref().map_or(0, |p| p.hunches.worth_hunting());
        let small = |words: String| if compact { String::new() } else { words };
        let week = r.growth.map(|g| format!("+{} this week", g.by_agents + g.by_user)).unwrap_or_default();
        let yours = r.growth.map(|g| g.by_user.to_string()).unwrap_or_else(|| "?".into());
        let mut tiles: Vec<(String, &str, String)> = vec![
            (r.pages.to_string(), "PAGES", small(week)),
            (r.hot.len().to_string(), "HOT BUSES", small(format!("past {}", graph::LONG_BUS))),
            (r.dupes.len().to_string(), "DUPES", small("likely pairs".into())),
            (r.strays.len().to_string(), "STRAYS", small("S lists them".into())),
            (hunches.to_string(), "HUNCHES", small("H lists them".into())),
        ];
        if Self::tile_count(cols, rows) == 9 {
            tiles.extend([
                (r.agent_pages.len().to_string(), "AGENT PILE", format!("{} labels", r.agent_labels)),
                (r.orphans.len().to_string(), "ORPHANS", "no link at all".into()),
                (r.topics.len().to_string(), "TOPICS", format!("{} under none", r.untopiced)),
                (yours, "YOURS", if r.growth.is_some() { "this week".into() } else { "not known".into() }),
            ]);
        }
        let lit = match chosen.and_then(Row::section) {
            Some(Section::Buses) => Some(1),
            Some(Section::Dupes) => Some(2),
            Some(Section::Orphans) if tiles.len() == 9 => Some(6),
            Some(Section::Topics) if tiles.len() == 9 => Some(7),
            _ => None,
        };
        let tw = (w - TILE_GAP * (cols - 1) as f32) / cols as f32;
        // A compact tile keeps 8 each side, so "HOT BUSES" holds whole.
        let inset = if compact { 8.0 } else { 10.0 };
        let th = self.tile_h();
        for (i, (big, name, small)) in tiles.iter().enumerate() {
            let (col, row) = (i % cols, i / cols);
            let tr = Rect::new(x + col as f32 * (tw + TILE_GAP), y + row as f32 * (th + TILE_GAP), tw, th);
            self.solid(&mut quads, tr, t.bench2, 1.0);
            let on = lit == Some(i);
            quads.extend(look.edge(&c, tr, 2.0, if on { 2.0 } else { 1.0 }, if on { t.focus } else { t.rule }, 1.0));
            let big = self.text(gpu, big, LOOK_BIG);
            let (name, _) = self.fitted(gpu, name, LOOK_HINT, tw - inset * 2.0);
            // A compact tile's count and word sit in its middle.
            let top = if compact { tr.y + ((th - big.h - 1.0 - name.h) / 2.0).max(2.0) } else { tr.y + 6.0 };
            self.put(&mut quads, &big, tr.x + inset, top, t.ink_bright, 1.0);
            self.put(&mut quads, &name, tr.x + inset, top + big.h + 1.0, t.ink2, 1.0);
            if !small.is_empty() {
                let (small, _) = self.fitted(gpu, small, LOOK_HINT, tw - 20.0);
                if tr.y + 6.0 + big.h + 1.0 + name.h + small.h <= tr.bottom() - 2.0 {
                    self.put(&mut quads, &small, tr.x + 10.0, tr.y + 6.0 + big.h + 1.0 + name.h, t.dim, 1.0);
                }
            }
        }
        quads
    }

    /// One row's words in `r`.
    fn health_row_quads(&mut self, gpu: &Gpu, row: Row, r: Rect, lit: bool, report: &crate::health::Health) -> Vec<Quad> {
        let t = self.theme.clone();
        let (look, c) = (self.look(), self.ctx());
        let mut quads = Vec::new();
        let ink = if lit { t.ink_bright } else { t.ink };
        // The line the words sit on: the row, or a pair's titles over its chips.
        let rh = if matches!(row, Row::Dupe(_)) { r.h - CHIPS_H } else { r.h };
        // Words at the right, then the title in what's left.
        let right_words =|scene: &mut Scene, quads: &mut Vec<Quad>, words: &str, hot: bool| -> f32 {
            let shown = scene.text(gpu, words, LOOK_RIGHT);
            let mut x = r.right() - shown.w;
            scene.put(quads, &shown, x, r.y + (rh - shown.h) / 2.0, t.ink2, 1.0);
            if hot {
                let mark = scene.text(gpu, "▲", LOOK_RIGHT);
                x -= mark.w + 4.0;
                scene.put(quads, &mark, x, r.y + (rh - mark.h) / 2.0, t.hot, 1.0);
            }
            r.right() - x
        };
        let title = |scene: &mut Scene, quads: &mut Vec<Quad>, words: &str, room: f32| {
            let (shown, _) = scene.fitted(gpu, words, LOOK_ROW, room.max(0.0));
            scene.put(quads, &shown, r.x, r.y + (rh - shown.h) / 2.0, ink, 1.0);
        };
        match row {
            // A title draws as its block (`Block::Head`).
            Row::Head(_) | Row::HunchHead(_) => {}
            Row::Hunch(_) | Row::Refusal(_) => quads.extend(self.hunch_row_quads(gpu, row, r, lit)),
            Row::Bus(i) => {
                let Some(b) = report.biggest.get(i) else { return quads };
                let hot = b.children > graph::LONG_BUS;
                let words = if hot { format!("HOT · {}", b.children) } else { b.children.to_string() };
                let used = right_words(self, &mut quads, &words, hot);
                title(self, &mut quads, &b.page.title, r.w - used - 12.0);
            }
            Row::Orphan(i) => {
                let Some(n) = report.orphans.get(i) else { return quads };
                let used = right_words(self, &mut quads, "NO LINKS", false);
                title(self, &mut quads, &n.title, r.w - used - 12.0);
            }
            Row::Stray(i) => {
                let Some(n) = report.strays.get(i) else { return quads };
                let parents = self.graph.neighbours(&n.id).parents;
                let under = match parents.first().and_then(|p| self.graph.get(&p.id)) {
                    None => "NO PARENT".to_string(),
                    Some(p) => {
                        let (kind, _) = super::draw::kind_of(p);
                        let article = if kind.starts_with(['A', 'E', 'I', 'O', 'U']) { "AN" } else { "A" };
                        format!("UNDER {article} {kind}")
                    }
                };
                // While any row is marked (Space), each row keeps a box at
                // its right end: filled where marked, an outline where not.
                let (any, marked) = self.health.as_ref().map_or((false, false), |p| (!p.marks.is_empty(), p.marks.contains(&n.id)));
                let mark_w = if any { STRAY_MARK + 10.0 } else { 0.0 };
                if any {
                    let b = Rect::new(r.right() - STRAY_MARK, r.y + (rh - STRAY_MARK) / 2.0, STRAY_MARK, STRAY_MARK);
                    let edge = if marked { t.ink_bright } else { t.dim };
                    for side in [Rect::new(b.x, b.y, b.w, 1.0), Rect::new(b.x, b.bottom() - 1.0, b.w, 1.0), Rect::new(b.x, b.y, 1.0, b.h), Rect::new(b.right() - 1.0, b.y, 1.0, b.h)] {
                        self.solid(&mut quads, side, edge, 1.0);
                    }
                    if marked {
                        self.solid(&mut quads, Rect::new(b.x + 3.0, b.y + 3.0, b.w - 6.0, b.h - 6.0), t.ink_bright, 1.0);
                    }
                }
                let shown = self.text(gpu, &under, LOOK_RIGHT);
                let tx = r.right() - mark_w - shown.w;
                self.put(&mut quads, &shown, tx, r.y + (rh - shown.h) / 2.0, t.ink2, 1.0);
                title(self, &mut quads, &n.title, r.w - (r.right() - tx) - 12.0);
            }
            Row::Topic(i) => {
                let Some(topic) = report.topics.get(i) else { return quads };
                let most = report.topics.first().map_or(1, |t| t.pages.max(1));
                let label_w = (r.w * 0.42).min(260.0);
                // An agent's topic says so, and its bar is the agent's colour (C's mock-up).
                let agents = self.graph.get(&topic.page.id).is_some_and(|p| p.proposed);
                let words = if agents { format!("{} · agent's", topic.page.title) } else { topic.page.title.clone() };
                let (name, _) = self.fitted(gpu, &words, LOOK_TOPIC, label_w);
                self.put(&mut quads, &name, r.x, r.y + (rh - name.h) / 2.0, ink, 1.0);
                let count = self.text(gpu, &topic.pages.to_string(), LOOK_RIGHT);
                self.put(&mut quads, &count, r.right() - count.w, r.y + (rh - count.h) / 2.0, t.ink2, 1.0);
                let (bx, bw) = (r.x + label_w + 12.0, (r.w - label_w - 12.0 - count.w - 12.0).max(0.0));
                let track = Rect::new(bx, r.y + rh / 2.0 - 3.0, bw, 6.0);
                self.solid(&mut quads, track, t.rule, 1.0);
                self.solid(&mut quads, Rect::new(bx, track.y, (bw * topic.pages as f32 / most as f32).max(2.0), 6.0), if agents { t.agent } else { t.ink2 }, 1.0);
            }
            Row::Dupe(i) => {
                let Some(d) = report.dupes.get(i) else { return quads };
                let words = format!("{}  ↔  {}", d.drop.title, d.keep.title);
                let (shown, _) = self.fitted(gpu, &words, LOOK_ROW, r.w);
                self.put(&mut quads, &shown, r.x, r.y + (rh - shown.h) / 2.0, ink, 1.0);
                // Why, as chips.
                let mut cx = r.x;
                let cy = r.y + rh + 1.0;
                for why in &d.why {
                    let chip = self.text(gpu, why, LOOK_HINT);
                    let cw = chip.w + 14.0;
                    if cx + cw > r.right() {
                        break;
                    }
                    let cr = Rect::new(cx, cy, cw, 21.0);
                    quads.extend(look.setting_chip(&c, cr, false));
                    self.put(&mut quads, &chip, cx + 7.0, cy + (21.0 - chip.h) / 2.0, t.ink2, 1.0);
                    cx += cw + 6.0;
                }
            }
        }
        quads
    }

    /// The foot, laid out from its own top (0) in `r`'s columns: its quads
    /// and its height. HEALTH: the garden key, the model it runs on (paid
    /// or free) and what it does, or the question when it's asked. The
    /// lists: their keys.
    fn health_foot(&mut self, gpu: &Gpu, r: Rect, screen: Screen, asking: bool) -> (Vec<Quad>, f32) {
        let t = self.theme.clone();
        let s = self.scale;
        let (look, c) = (self.look(), self.ctx());
        let mut quads = Vec::new();
        let (x, w) = (r.x, r.w);
        let y0 = r.y;
        let wrap = |scene: &mut Scene, text: &str, room: f32| scene.text.wrap(text, scene.px(LOOK_FOOT), room * s, 4);
        match screen {
            Screen::Health if !asking && self.layout.side.is_some() => {
                // One line in the side column: "garden",
                // its key as a cap, and the model's tag; what a run does is
                // the line's tip. (The small window's box keeps B's foot.)
                let line_h = 24.0;
                let word = self.text(gpu, "garden", LOOK_HINT);
                self.put(&mut quads, &word, x, y0 + (line_h - word.h) / 2.0, t.ink, 1.0);
                let key = self.text(gpu, "⇧G", LOOK_HINT);
                let cap = Rect::new(x + word.w + 8.0, y0 + 1.0, key.w + 14.0, line_h - 2.0);
                quads.extend(look.key_cap(&c, cap, 0.0, false));
                self.put(&mut quads, &key, cap.x + (cap.w - key.w) / 2.0, cap.y + (cap.h - key.h) / 2.0, t.ink2, 1.0);
                let model = self.garden_model();
                let tag = self.model_tag(gpu, &mut quads, &model.name(), cap.right() + 10.0, y0, LOOK_HINT);
                let line = Rect::new(x, y0, (tag.right() - x).max(0.0), line_h.max(tag.h));
                let what = format!("A gardener run, up to {} min: it proposes merges, sub-groups and parents for strays, and changes nothing until you review", crate::agents::GARDEN_LIMIT / 60);
                self.model_tip(line, &what);
                (quads, line.h)
            }
            Screen::Health => {
                // Asking, or in the small box: the key, as a cap ("garden"
                // over "⇧G"), and the question or what a run does, in lines.
                let word = self.text(gpu, "garden", LOOK_HINT);
                let key = self.text(gpu, "⇧G", LOOK_HINT);
                let cap = Rect::new(x, y0, word.w.max(key.w) + 20.0, 44.0);
                quads.extend(look.key_cap(&c, cap, 0.0, false));
                self.put(&mut quads, &word, cap.x + (cap.w - word.w) / 2.0, cap.y + 5.0, t.ink, 1.0);
                self.put(&mut quads, &key, cap.x + (cap.w - key.w) / 2.0, cap.bottom() - key.h - 6.0, t.ink2, 1.0);
                let tx = cap.right() + 12.0;
                let room = (x + w - tx).max(40.0);
                let model = self.garden_model();
                let on = self.text(gpu, "ON", LOOK_HINT);
                self.put(&mut quads, &on, tx, y0 + (22.0 - on.h) / 2.0, t.ink2, 1.0);
                let tag = self.model_tag(gpu, &mut quads, &model.name(), tx + on.w + 8.0, y0, LOOK_HINT);
                let _ = tag;
                let text = if asking {
                    format!("{} · Ctrl+M: next model", self.garden_question())
                } else {
                    format!("A gardener run, up to {} min: it proposes merges, sub-groups and parents for strays, and changes nothing until you review.", crate::agents::GARDEN_LIMIT / 60)
                };
                let lines = wrap(self, &text, room);
                let mut ly = y0 + 26.0;
                let first = ly;
                for line in &lines {
                    let shown = self.text(gpu, line, LOOK_FOOT);
                    self.put(&mut quads, &shown, tx, ly, if asking { t.ink_bright } else { t.ink2 }, 1.0);
                    ly += shown.h + 1.0;
                }
                if asking {
                    quads.extend(look.setting_row(&c, Rect::new(tx - 8.0, first - 2.0, 3.0, ly - first + 4.0)));
                }
                (quads, (ly - y0).max(cap.h))
            }
            Screen::Strays | Screen::Dupes | Screen::Hunches => {
                let marked = self.health.as_ref().is_some_and(|p| !p.marks.is_empty());
                let text = if screen == Screen::Hunches {
                    hunches::FOOT
                } else if screen == Screen::Strays && marked {
                    "Space mark or unmark · F fine here, Del archive: every marked row · Ctrl+N one at a time · Esc close"
                } else if screen == Screen::Strays {
                    "↑↓ choose, the map goes there · Ctrl+N place under a question · Del archive · F fine here · Space mark · Esc close"
                } else {
                    "↑↓ choose, the map goes there · Enter go there · Bksp health · Esc close"
                };
                let lines = wrap(self, text, w);
                let mut ly = y0;
                for line in &lines {
                    let shown = self.text(gpu, line, LOOK_FOOT);
                    self.put(&mut quads, &shown, x, ly, t.ink2, 1.0);
                    ly += shown.h + 1.0;
                }
                (quads, ly - y0)
            }
        }
    }

    /// A model's short name and whether it costs money, as a tag: "OPUS
    /// 5.5 · PAID" in a box with the guard's edge, or "… · FREE" with a
    /// plain one (never colour alone). Returns its rect.
    pub(super) fn model_tag(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, name: &str, x: f32, y: f32, look_words: Look) -> Rect {
        let t = self.theme.clone();
        let paid = crate::models::paid_name(name);
        let words = format!("{} · {}", super::chat::short_model(name).to_uppercase(), cost_word(paid));
        let shown = self.text(gpu, &words, look_words);
        let r = Rect::new(x, y, shown.w + 10.0, shown.h.max(14.0) + 6.0);
        quads.extend(self.look().edge(&self.ctx(), r, 2.0, 1.0, if paid { t.guard } else { t.rule }, 1.0));
        self.put(quads, &shown, x + 5.0, y + (r.h - shown.h) / 2.0, t.agent, 1.0);
        r
    }

    /// A section title's fold mark at `x`, centred on `cy`: ▾ open (points
    /// down at what's under it) or ▸ folded. Drawn as a solid triangle in
    /// whole device pixels, not a glyph, so it's the same crisp shape in
    /// every style's font (none of the styles' faces but IBM Plex Mono has
    /// ▸ ▾). Its height follows the section title's size. Returns its width.
    pub(super) fn fold_mark(&mut self, quads: &mut Vec<Quad>, x: f32, cy: f32, open: bool, colour: Rgb) -> f32 {
        let s = self.scale;
        // Odd, so the tip is one pixel; about a capital's height: 9 at
        // 12 px (▸ 5 × 9, ▾ 9 × 5), 11 at UI 120%, 15 at 160%.
        let mut n = (self.logical_size(LOOK_SECTION) * 0.8 * s).round().max(5.0) as i32;
        if n % 2 == 0 {
            n -= 1;
        }
        let half = (n + 1) / 2;
        let (x0, y0) = ((x * s).round() as i32, (cy * s).round() as i32 - n / 2);
        if open {
            // ▾: rows from n wide down to 1, in a box n wide and half tall,
            // set lower so it sits on the line's middle.
            let top = y0 + (n - half) / 2;
            for j in 0..half {
                quads.push(Quad::solid((x0 + j) as f32, (top + j) as f32, (n - 2 * j) as f32, 1.0, colour, 1.0));
            }
        } else {
            // ▸: columns from n tall down to 1, centred in the same box.
            let left = x0 + (n - half) / 2;
            for i in 0..half {
                quads.push(Quad::solid((left + i) as f32, (y0 + i) as f32, 1.0, (n - 2 * i) as f32, colour, 1.0));
            }
        }
        // (Tests read the mark as words, beside the text drawn.)
        #[cfg(test)]
        self.made.push(if open { "▾" } else { "▸" }.to_string());
        n as f32 / s
    }

    /// "PAID" or "FREE" alone in a small box (the guard's edge when paid),
    /// beside a model's name drawn elsewhere: the model list and cards.
    /// `cy` is the line's middle. Returns its rect.
    pub(super) fn cost_tag(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, paid: bool, x: f32, cy: f32, look_words: Look) -> Rect {
        let t = self.theme.clone();
        let shown = self.text(gpu, cost_word(paid), look_words);
        let h = shown.h.max(12.0) + 4.0;
        let r = Rect::new(x, (cy - h / 2.0).round(), shown.w + 8.0, h);
        quads.extend(self.look().edge(&self.ctx(), r, 2.0, 1.0, if paid { t.guard } else { t.rule }, 1.0));
        self.put(quads, &shown, x + 4.0, r.y + (h - shown.h) / 2.0, t.ink2, 1.0);
        r
    }

    /// One line of the merge strip: its tallest words and a gap.
    fn merge_strip_line(&self) -> f32 {
        (self.logical_size(LOOK_FOOT).max(self.logical_size(LOOK_HINT)) * 1.5).ceil().max(20.0)
    }

    /// How many of the review list's rows the merge strip takes: its five
    /// lines at the height their words are drawn (3 at 100%).
    pub(super) fn merge_strip_rows(&self) -> usize {
        ((MERGE_STRIP_LINES as f32 * self.merge_strip_line() + 2.0) / REVIEW_ROW_H).ceil() as usize
    }

    /// The small window's merge strip, under the chosen merge row (C's pane
    /// isn't there): the same facts as the merge screen, a line each.
    pub(super) fn merge_strip(&mut self, gpu: &Gpu, view: &MergeView, r: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let moving = view.drop_sources - view.shared;
        let lines = [
            ("DROP", view.drop.clone()),
            ("KEEP", view.keep.clone()),
            ("PAIRED", view.why.join(", ")),
            ("MOVES", format!("{moving} source{}, {} link{}", if moving == 1 { "" } else { "s" }, view.links_move, if view.links_move == 1 { "" } else { "s" })),
            ("THEN", format!("{} archived · Ctrl+Z undoes", view.drop)),
        ];
        let key_w = lines.iter().map(|(k, _)| self.text(gpu, k, LOOK_HINT).w).fold(0.0, f32::max) + 12.0;
        let step = (r.h / lines.len() as f32).floor().max(self.merge_strip_line().min(r.h / lines.len() as f32));
        for (n, (key, value)) in lines.iter().enumerate() {
            let ly = r.y + n as f32 * step;
            let k = self.text(gpu, key, LOOK_HINT);
            self.put(&mut quads, &k, r.x, ly + (step - k.h) / 2.0, t.dim, 1.0);
            let (v, _) = self.fitted(gpu, value, LOOK_FOOT, r.w - key_w);
            self.put(&mut quads, &v, r.x + key_w, ly + (step - v.h) / 2.0, if n == 0 { t.agent } else { t.ink }, 1.0);
        }
        quads
    }

    // ---- the merge screen ----

    /// The review list's chosen row, when it's a merge and the side pane
    /// is there to show what it does.
    pub(super) fn merge_shown(&self) -> Option<ReviewRow> {
        self.layout.side?;
        // One source for the chosen row: none while OLDER RUNS is chosen.
        self.review_chosen().filter(|r| r.merge)
    }

    /// What merging DROP into KEEP does: sources and links that move, and
    /// why they paired (the health report's words when it holds the pair,
    /// else what can be read at once: shared sources, a parent, a link).
    pub fn merge_view(&self, drop: &str, keep: &str) -> Option<MergeView> {
        let (d, k) = (self.graph.get(drop)?, self.graph.get(keep)?);
        // Counted as the merge counts them (`write::shared_sources`).
        let shared = crate::write::shared_sources(&k.sources, &d.sources);
        let (dn, kn) = (self.graph.neighbours(drop), self.graph.neighbours(keep));
        let ids = |n: &Neighbours| -> Vec<String> { n.parents.iter().chain(&n.children).chain(&n.jumps).map(|x| x.id.clone()).collect() };
        let (dl, kl) = (ids(&dn), ids(&kn));
        let between = dl.iter().any(|id| id == keep);
        let others: Vec<&String> = dl.iter().filter(|id| *id != keep).collect();
        let links_kept = others.iter().filter(|id| kl.contains(id)).count();
        let why = self
            .health
            .as_ref()
            .and_then(|p| p.report.dupes.iter().find(|x| (x.drop.id == drop && x.keep.id == keep) || (x.drop.id == keep && x.keep.id == drop)))
            .map(|x| x.why.clone())
            .unwrap_or_else(|| {
                let mut why = Vec::new();
                if shared > 0 {
                    why.push(format!("{shared} shared source{}", if shared == 1 { "" } else { "s" }));
                }
                if dn.parents.iter().any(|p| kn.parents.iter().any(|q| q.id == p.id)) {
                    why.push("same parent".into());
                }
                if between {
                    why.push("linked to each other".into());
                }
                if why.is_empty() {
                    why.push("the gardener's pick".into());
                }
                why
            });
        Some(MergeView { drop: d.title.clone(), keep: k.title.clone(), drop_sources: d.sources.len(), shared, keep_sources: k.sources.len(), links_move: others.len() - links_kept, links_kept, between, why })
    }

    /// The merge screen in the notes' place.
    pub(super) fn merge_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let r = self.layout.notes;
        let t = self.theme.clone();
        let s = self.scale;
        let (look, c) = (self.look(), self.ctx());
        let mut quads = look.pane(&c, r);
        self.note_links.clear();
        self.source_rows.clear();
        let Some(row) = self.merge_shown() else { return quads };
        let Some(view) = row.other.as_deref().and_then(|keep| self.merge_view(&row.page, keep)) else { return quads };
        let pad = if r.w >= 600.0 { 28.0 } else { 16.0 };
        let (x, w) = (r.x + pad, (r.w - pad * 2.0).max(60.0));
        let mut y = r.y + 12.0;
        let head = self.text(gpu, "MERGE · WHAT HAPPENS", LOOK_HEAD);
        self.put(&mut quads, &head, x, y, t.ink2, 1.0);
        let right = self.text(gpu, "ENTER DOES IT", LOOK_HINT);
        if head.w + 16.0 + right.w <= w {
            self.put(&mut quads, &right, x + w - right.w, y + (head.h - right.h) / 2.0, t.dim, 1.0);
        }
        y += head.h + 8.0;
        self.solid(&mut quads, Rect::new(x, y, w, 1.0), t.rule, 1.0);
        // Under the head, the body scrolls (the wheel) and is clipped to
        // the notes' place, as Settings and HEALTH are: it never spills
        // onto This link. Another merge row starts at the top.
        let list = Rect::new(r.x, y + 1.0, r.w, (r.bottom() - 6.0 - (y + 1.0)).max(0.0));
        if self.merge_scroll.0.as_deref() != Some(row.page.as_str()) {
            self.merge_scroll = (Some(row.page.clone()), 0.0, 0.0);
        }
        let scroll = self.merge_scroll.1;
        let body_from = quads.len();
        y += 14.0 - scroll;
        let plural = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
        let moving = view.drop_sources - view.shared;
        let mut drop_lines = vec![format!("{}: {moving} move, {} shared", plural(view.drop_sources, "source", "sources"), view.shared)];
        drop_lines.push(format!("{} to KEEP; {} KEEP has (its labels stay)", if view.links_move == 1 { "1 link moves".to_string() } else { format!("{} links move", view.links_move) }, view.links_kept));
        if view.between {
            drop_lines.push("the link between them drops".into());
        }
        let keep_lines = vec![
            format!("{}, then {} (cites renumbered)", plural(view.keep_sources, "source", "sources"), view.keep_sources + moving),
            "its own labels stay on links it has".to_string(),
            "its text is not changed".to_string(),
        ];
        // DROP, dashed as the agent's proposal; then KEEP, solid.
        for (tag, title, lines, drop) in [("DROP · ARCHIVED AFTER", view.drop.clone(), drop_lines, true), ("KEEP · GETS", view.keep.clone(), keep_lines, false)] {
            let top = y;
            let mut inner = Vec::new();
            let mut iy = y + 10.0;
            let tag = self.text(gpu, tag, LOOK_HINT);
            self.put(&mut inner, &tag, x + 12.0, iy, t.dim, 1.0);
            iy += tag.h + 4.0;
            for line in self.text.wrap(&title, self.px(LOOK_CARD_TITLE), (w - 24.0) * s, 4) {
                let shown = self.text(gpu, &line, LOOK_CARD_TITLE);
                self.put(&mut inner, &shown, x + 12.0, iy, t.ink_bright, 1.0);
                iy += shown.h + 1.0;
            }
            iy += 4.0;
            for line in lines {
                for (k, part) in self.text.wrap(&line, self.px(LOOK_BODY), (w - 40.0) * s, 3).into_iter().enumerate() {
                    let shown = self.text(gpu, &part, LOOK_BODY);
                    if k == 0 {
                        self.solid(&mut inner, Rect::new(x + 16.0, iy + shown.h / 2.0 - 2.0, 4.0, 4.0), t.ink2, 1.0);
                    }
                    self.put(&mut inner, &shown, x + 28.0, iy, t.ink, 1.0);
                    iy += shown.h + 1.0;
                }
            }
            iy += 10.0;
            let card = Rect::new(x, top, w, iy - top);
            self.solid(&mut quads, card, t.bench2, 1.0);
            if drop {
                // Dashed: still the agent's proposal.
                let mut dx = card.x;
                while dx < card.right() {
                    let seg = 6.0f32.min(card.right() - dx);
                    self.solid(&mut quads, Rect::new(dx, card.y, seg, 1.0), t.agent, 1.0);
                    self.solid(&mut quads, Rect::new(dx, card.bottom() - 1.0, seg, 1.0), t.agent, 1.0);
                    dx += 10.0;
                }
                let mut dy = card.y;
                while dy < card.bottom() {
                    let seg = 6.0f32.min(card.bottom() - dy);
                    self.solid(&mut quads, Rect::new(card.x, dy, 1.0, seg), t.agent, 1.0);
                    self.solid(&mut quads, Rect::new(card.right() - 1.0, dy, 1.0, seg), t.agent, 1.0);
                    dy += 10.0;
                }
            } else {
                quads.extend(look.edge(&c, card, 0.0, 1.0, t.ink2, 1.0));
            }
            quads.extend(inner);
            y = card.bottom();
            if drop {
                let arrow = self.text(gpu, "↓", LOOK_CARD_TITLE);
                self.put(&mut quads, &arrow, x + (w - arrow.w) / 2.0, y + 4.0, t.agent, 1.0);
                y += arrow.h + 8.0;
            }
        }
        y += 16.0;
        let paired = self.text(gpu, "PAIRED BECAUSE", LOOK_SECTION);
        self.put(&mut quads, &paired, x, y, t.ink2, 1.0);
        y += paired.h + 6.0;
        let mut cx = x;
        for why in &view.why {
            let chip = self.text(gpu, why, LOOK_HINT);
            let cw = chip.w + 14.0;
            if cx + cw > x + w && cx > x {
                cx = x;
                y += 27.0;
            }
            let cr = Rect::new(cx, y, cw, 21.0);
            quads.extend(look.setting_chip(&c, cr, false));
            self.put(&mut quads, &chip, cx + 7.0, y + (21.0 - chip.h) / 2.0, t.ink2, 1.0);
            cx += cw + 6.0;
        }
        y += 34.0;
        if let Some(model) = row.model.clone() {
            let by = self.text(gpu, "PROPOSED BY", LOOK_HINT);
            self.put(&mut quads, &by, x, y + 4.0, t.dim, 1.0);
            self.model_tag(gpu, &mut quads, &model, x + by.w + 8.0, y, LOOK_HINT);
            y += 32.0;
        }
        for line in self.text.wrap("ONE CTRL+Z PUTS IT ALL BACK · DELETE TAKES THE MARK AWAY, BOTH PAGES STAY", self.px(LOOK_HINT), w * s, 3) {
            let shown = self.text(gpu, &line, LOOK_HINT);
            self.put(&mut quads, &shown, x, y, t.dim, 1.0);
            y += shown.h + 2.0;
        }
        // Clip the body to its place; how far it scrolls.
        let total = y + 10.0 + scroll - list.y;
        let max = (total - list.h).max(0.0);
        self.merge_scroll.2 = max;
        self.merge_scroll.1 = scroll.min(max);
        let body = quads.split_off(body_from);
        // While MORE BELOW shows, the body shows down to its top, across
        // the whole width (as HEALTH's list does).
        let more_below = scroll < max - 0.5;
        let shown = if more_below {
            let more_h = self.text(gpu, "MORE BELOW · WHEEL", LOOK_HINT).h + 6.0;
            Rect::new(list.x, list.y, list.w, (list.h - more_h).max(0.0))
        } else {
            list
        };
        quads.extend(body.into_iter().map(|q| clip_to(q, shown, s)));
        if more_below {
            quads.push(Quad::solid((list.x * s).round(), (list.bottom() * s).round(), (list.w * s).round(), crate::silicon::px(1.0, s), t.rule, 1.0));
            let more = self.text(gpu, "MORE BELOW · WHEEL", LOOK_HINT);
            let (mx, my) = (x + w - more.w, list.bottom() - more.h - 2.0);
            self.solid(&mut quads, Rect::new(mx - 4.0, my - 2.0, more.w + 8.0, more.h + 4.0), t.bench, 1.0);
            self.put(&mut quads, &more, mx, my, t.dim, 1.0);
        }
        quads
    }

    /// The wheel over the merge screen: down is > 0.
    pub(super) fn merge_scroll_by(&mut self, by: f32) {
        let (_, scroll, max) = &mut self.merge_scroll;
        *scroll = (*scroll + by).clamp(0.0, *max);
    }
}

/// "PAID" or "FREE": a model's cost in a word.
pub(super) fn cost_word(paid: bool) -> &'static str {
    if paid { "PAID" } else { "FREE" }
}

/// `q` clipped to `r` (logical pixels, at scale `s`), inside any clip it
/// already has.
pub(super) fn clip_to(q: Quad, r: Rect, s: f32) -> Quad {
    let (x, y, right, bottom) = ((r.x * s).round(), (r.y * s).round(), (r.right() * s).round(), (r.bottom() * s).round());
    let [cx, cy, cw, ch] = q.clip.unwrap_or([x, y, right - x, bottom - y]);
    let (x, y) = (x.max(cx), y.max(cy));
    let (right, bottom) = (right.min(cx + cw), bottom.min(cy + ch));
    q.clipped(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
}
