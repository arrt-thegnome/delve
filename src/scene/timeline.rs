//! The timeline view (Lanes). The data is `delve::timeline`.
//!
//! T on the map swaps it for the centre's timeline, full width in the
//! map's place (the side pane stays, showing the selected row's page and
//! how its date was read): the centre is the question and its children
//! the rows. A centre with no children opens its parent's timeline (the
//! parent it came in through, else its first), the centre selected.
//!
//! One row per page: its title in a column on the left (cut with "…"; the
//! side pane has it whole), its date on a broken axis on the right. FOR
//! rows above the line, NO STANCE rows on it (a shaded band under a heavy
//! rule), AGAINST rows below, then NO DATE rows saying why. A span is a
//! bar, a year or month a diamond, "c." a soft, outlined end, an open end
//! runs to now and trails off in three fading dashes; each row also
//! writes its date as the page wrote it and its label in words, so
//! nothing rests on colour. A long gap is cut to a double zigzag that
//! says how many years it cuts.
//!
//! Keys while it's open: ← → (and ↑ ↓) walk the rows in drawn order, ←
//! from the first selects the question; Enter (or a click on a row) makes
//! the page the centre and goes back to the map; Esc selects the
//! question, and on the question goes back; T or Backspace goes back to
//! the same centre. − and = are dimmed (no levels here). L turns the
//! lineage layer on and off (below). Rows past the room scroll: Page Up/Down
//! move the selection and the rows follow; the wheel scrolls the rows and
//! the selection moves with them, so it's always in view. What's running
//! stays beside the view, its buttons live (one that opens a debrief,
//! the run log or the review list goes back to the map first).
//!
//! The swap (6.7b): once, `motion::SWAP`, each page on both views slides
//! from where it was drawn to where the view in front draws it (map plate
//! to row title, and back; Enter's page to the centre plate), the rest
//! fading in; a cut with motion off. Its state is `cover::Marks`'s
//! `timeline_swap`: it plays on the map after the view closes.
//!
//! Meanwhile (6.7a, `delve::meanwhile`): a strip under the rows, always
//! there, closed (its header, the top subject lanes with a count chip per
//! stretch and per cut, then the top pages by links); the rows end above
//! it. ↓ (or →) from the last row, or a click on it, opens it to half the
//! view on its first top page; ← → ↑ ↓ walk its top pages, ← ↑ from the
//! first go back to the last row and close it, Esc selects the question
//! and closes it, Enter or a click on a top page makes it the centre. The
//! side pane shows the selected one; the wheel over the strip does
//! nothing. Opening it is a cut.
//!
//! The lineage layer: L draws every influence link of the rows' lineages,
//! each once, routed from the earlier page's mark to the later one's in
//! straight runs and elbows, never through the titles. A line's weight is
//! how it's known, a zigzag DISPUTED, hollow violet an agent's label; a
//! filled triangle at its start PUSHED, a ring PULLED; a root's mark has a
//! stop sign. A page the lines reach with no row gets one under LINEAGE
//! (after NO DATE, oldest first), and the axis is worked out with them in.
//! A key above the rows says it all. Off each time the view opens; on and
//! off is one `motion::SWAP` fade, or a cut. Where no row has an
//! influence link, L is dimmed and says why.
//!
//! Its words (6.8b): each line ends in a plate left of the later page's
//! mark (the earlier page's date and name, then `Step::words`), stacked
//! oldest parent first, the row growing to hold them; a root's row has a
//! stop plate (its `stops:` reason, 6.9, else the general sentence:
//! `lineage::stop_words`). Where a row and its plates outgrow the room
//! the plates go and the side pane says the words. A selected row's lines
//! are lit (a focus halo, a die casing) and the rest dim; the side pane
//! lists them IN and OUT. The top bar says the drawn lines' push counts
//! and Just changed their tally when L turns the layer on. Under 800 px
//! wide the lines read as the lineage view's list (`lineage::list_of`),
//! under the rows or in their place.

use std::collections::BTreeMap;
use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::cover::{Cover, Slide};
use super::*;
use crate::gpu::{polyline, Stroke};
use delve::meanwhile::{Bucket, Lane, Meanwhile, Page as MwPage};
use delve::timeline::{self as data, Axis, Group, Layer, Mark, Timeline};

// `Scene`'s timeline methods, by job (split 1h).
mod layer_and_swap;
mod layout;
mod opening;
mod queries;
mod rows;
mod side;
mod strip_marks;

/// One lineage link: (earlier page, later page, its step).
type LinkRef = (String, String, delve::lineage::Step);

/// Rows' room, by window: the user's screen (wide) and the rest.
const WIDE_FROM: f32 = 1600.0;
const SMALL_BELOW: f32 = 800.0;

const LOOK_Q: Look = Look::read(17.0).bold();
const LOOK_Q_SMALL: Look = Look::read(15.0).bold();
const LOOK_ROW_WIDE: Look = Look::read(15.0);
const LOOK_ROW: Look = Look::read(13.0);
const LOOK_WORDS: Look = Look::data(12.0);
const LOOK_HEAD: Look = Look::data(12.0).bold();
const LOOK_SIDE_TITLE: Look = Look::read(17.0).bold();
const LOOK_SIDE: Look = Look::read(14.0);
const LOOK_SIDE_BODY: Look = Look::read(14.0).for_reading();

/// The view while it's open.
#[derive(Debug, Clone)]
pub struct View {
    pub data: Timeline,
    /// The selected row's page (None: the question).
    pub selected: Option<String>,
    /// The first row shown (rows past the room scroll).
    pub first: usize,
    /// The selection changed: the next layout scrolls it into view.
    pub follow: bool,
    /// What a click lands on as last drawn (window coordinates).
    pub clickable: Vec<Rect>,
    /// The wheel's part of a row not yet scrolled (a touchpad's steps).
    pub wheel: f32,
    /// Meanwhile: the rest of the library from the question's years
    /// (step 6.7a).
    pub mw: Meanwhile,
    /// The strip is open (half the view; ← → walk its top pages).
    pub strip_open: bool,
    /// The selected top page while it's open (its place in `mw.top`).
    pub mw_at: usize,
    /// The strip as last laid out (the wheel over it does nothing).
    pub strip_rect: Rect,
    /// The lineage layer (step 6.8a): its links and LINEAGE rows, worked
    /// out when the view opens (None: no influence link, L is dimmed).
    pub layer: Option<Layer>,
    /// The layer is on (L); off each time the view opens.
    pub lines: bool,
    /// When L last turned it on, for its one fade (None: a cut).
    pub lines_at: Option<Instant>,
    /// The small window's line list (6.8b): how far it's scrolled down,
    /// and where it was last drawn (the wheel over it scrolls it).
    pub list_scroll: f32,
    pub list_rect: Rect,
}

impl View {
    fn new(graph: &crate::graph::Graph, data: Timeline, selected: Option<String>) -> View {
        let mw = Meanwhile::build(graph, &data);
        let layer = Layer::build(graph, &delve::lineage::Influence::of(graph), &data);
        View { data, selected, first: 0, follow: true, clickable: Vec::new(), wheel: 0.0, mw, strip_open: false, mw_at: 0, strip_rect: Rect::default(), layer, lines: false, lines_at: None, list_scroll: 0.0, list_rect: Rect::default() }
    }

    /// The layer's fade, eased (None: done, or a cut).
    fn lines_fade(&self, now: Instant) -> Option<f32> {
        crate::motion::playing(self.lines_at?, now, crate::motion::SWAP).map(crate::motion::soft_out)
    }

    /// The selected Meanwhile page, while the strip is open.
    fn mw_page(&self) -> Option<&MwPage> {
        self.strip_open.then(|| self.mw.top(TOP_OPEN).get(self.mw_at).copied()).flatten()
    }
}

/// Meanwhile's room (the mock-up's `mwH` and `nLanes`, `dirs.js` A).
const MW_HEAD: f32 = 34.0;
const MW_TOP_HEAD: f32 = 26.0;
const MW_SMALL: f32 = 30.0;
/// The top pages an open strip shows: what ← → walk.
const TOP_OPEN: usize = 5;
/// Count chips' buckets, at least this wide.
const BUCKET_W: f32 = 52.0;

/// Meanwhile's strip laid out.
#[derive(Debug, Clone, Default)]
struct StripPlan {
    rect: Rect,
    open: bool,
    small: bool,
    /// A lane's (or a top page's) height.
    lh: f32,
    /// Each lane and its top.
    lanes: Vec<(Lane, f32)>,
    buckets: Vec<Bucket>,
    /// "TOP BY LINKS"'s top.
    top_head: Option<f32>,
    /// Each top page shown: its id and its line.
    top: Vec<(String, Rect)>,
}

/// A row as laid out (window coordinates, logical pixels).
#[derive(Debug, Clone)]
struct RowAt {
    index: usize,
    /// The whole row, title column and axis (and its plates, 6.8b).
    rect: Rect,
    title: Rect,
    /// The row's line (its title, mark and words) from the top: the whole
    /// row unless the layer's plates sit under it.
    line_h: f32,
}

impl RowAt {
    /// The middle of the row's line.
    fn cy(&self) -> f32 {
        self.rect.y + self.line_h / 2.0
    }
}

/// A plate's words before it's placed (6.8b): a line's (its earlier page,
/// that page's date and name, its words) or a root's stop plate.
#[derive(Debug, Clone)]
struct PlateBody {
    /// The earlier page (None: the stop plate).
    from: Option<String>,
    head: String,
    lines: Vec<Vec<super::lineage::Piece>>,
    /// The stop plate's words, wrapped.
    stop: Vec<String>,
    step: Option<delve::lineage::Step>,
    h: f32,
}

/// A plate placed under its row (6.8b).
#[derive(Debug, Clone)]
struct PlateAt {
    row: String,
    rect: Rect,
    body: PlateBody,
    /// Beside the row's line, left of its mark: its line runs into it.
    beside: bool,
}

/// The view laid out.
#[derive(Debug, Clone, Default)]
struct Plan {
    rows: Vec<RowAt>,
    /// Each group's heading: its group, top, rows in all and shown.
    heads: Vec<(Group, f32, usize, usize)>,
    /// The NO STANCE band, top to bottom.
    band: Option<(f32, f32)>,
    axis: Axis,
    x0: f32,
    x1: f32,
    left: f32,
    tick_y: f32,
    plot_top: f32,
    plot_bot: f32,
    gh: f32,
    first: usize,
    fit: usize,
    total: usize,
    question: Rect,
    small: bool,
    wide: bool,
    title_w: f32,
    strip: StripPlan,
    /// The lineage layer (step 6.8a), while it's on: its key, its lines,
    /// and the roots' stop signs (each root's id and where its sign sits).
    legend: Vec<(Rect, super::lineage::LegendItem)>,
    legend_box: Rect,
    /// The layer is on.
    lines: bool,
    wires: Vec<Wire>,
    grounds: Vec<(String, [f32; 2])>,
    /// Each line's plate and each root's stop plate, under its row (6.8b).
    plates: Vec<PlateAt>,
    /// The small window's line list (6.8b): its area and its items
    /// (content coordinates, from the area's top left, unscrolled).
    list: Option<(Rect, super::lineage::LineList)>,
}

/// A plate's width: the user's screen, and the rest (mock-up C's 300 and 230).
const PLATE_W_WIDE: f32 = 300.0;
const PLATE_W: f32 = 230.0;
/// Between two plates, and round a row's stack.
const PLATE_GAP: f32 = 4.0;
/// The small window's list: at least this tall beside rows; the wheel's
/// step over it.
const LIST_LEAST: f32 = 200.0;
const LIST_STEP: f32 = 48.0;

/// The side pane's fact for a root's row while the layer is on.
const STOPS: &str = "STOPS";
/// The most lines STOPS takes (6.9): a root's own reason reads whole (the
/// hubs' longest, about 170 characters, takes 4 at the user's size); the
/// general sentence takes 1 or 2, as before.
const STOPS_LINES: usize = 8;
/// The side pane's facts for a selected row's lines (6.8b).
const IN: &str = "IN";
const OUT: &str = "OUT";
/// A root's stop plate's first line (6.8b).
const STOP_PLATE: &str = "The line stops here";
/// The small window's list's heading (6.8b).
const LIST_HEAD: &str = "LINES ON THIS TIMELINE · OLDEST FIRST";

/// The layer's lines leave a page's mark this far apart, one lane each.
const LANE: f32 = 7.0;
/// The least distance between two start marks' centres (PUSHED's
/// triangle is 14 px across, PULLED's ring 11).
const START_CLEAR: f32 = 15.0;

/// Meanwhile's strip as laid out, for tests: its place, its header in
/// words, how many lanes, and its top pages' lines.
#[cfg(test)]
#[derive(Debug, Clone, Default)]
pub struct StripShown {
    pub rect: Rect,
    pub head: String,
    pub lanes: usize,
    pub top: Vec<(String, Rect)>,
}

/// The side pane: its eyebrow, its hint, the page's id, and its facts.
type SideContent = (String, &'static str, String, Vec<(&'static str, Vec<Piece>)>);

/// A piece of words in one colour.
#[derive(Debug, Clone)]
struct Piece {
    text: String,
    ink: Rgb,
}

/// One of the layer's lines as laid out (step 6.8a): from the earlier
/// page's mark to the later page's, its route's corners, and how it's
/// drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Wire {
    pub from: String,
    pub to: String,
    /// The route as drawn, the zigzag's teeth included (window
    /// coordinates, logical pixels).
    pub points: Vec<[f32; 2]>,
    pub style: super::lineage::WireStyle,
    /// The earlier page's row is drawn (its start mark is drawn with it).
    pub start_shown: bool,
    pub step: delve::lineage::Step,
    /// With a row selected (6.8b): lit, its line in or out, or dimmed.
    /// None: nothing selected, every line as its words draw it.
    pub lit: Option<bool>,
}

/// What the side pane drew of the selected row's lines in and out (6.8b
/// review): the ones drawn whole and the ones counted on "+N more lines".
#[derive(Debug, Clone, Default)]
pub(super) struct SideDrawn {
    /// The lines in and out drawn whole.
    pub lines: usize,
    /// The ones left over, counted on the last line; 0 when all fit.
    pub more: usize,
    /// What it drew of them, by word ("IN", "OUT", "MORE").
    pub words: Vec<(String, String)>,
    /// The bottom of the last of them drawn, and of the pane.
    pub end: f32,
    pub bottom: f32,
}

/// A plate as laid out (step 6.8b), for tests: its row's page, its
/// earlier page (None: a root's stop plate), its place, its first line
/// and its words.
#[cfg(test)]
#[derive(Debug, Clone)]
pub struct PlateShown {
    pub row: String,
    pub from: Option<String>,
    pub rect: Rect,
    pub head: String,
    pub text: String,
}

/// A line in the small window's list (step 6.8b), for tests.
#[cfg(test)]
#[derive(Debug, Clone)]
pub struct ListShown {
    pub from: String,
    pub to: String,
    pub rect: Rect,
    pub words: String,
}

/// Where each drawn line's start mark (PUSHED's triangle, PULLED's ring)
/// goes: its line's start and the way its first run heads. Lanes sit
/// LANE (7 px) apart and a mark is 11 to 14 px across, so a mark closer
/// than START_CLEAR to one already placed moves on down its own line,
/// a mark's length at a time, while the run has room.
fn start_marks(wires: &[Wire]) -> Vec<(&Wire, [f32; 2], [f32; 2])> {
    let mut placed: Vec<[f32; 2]> = Vec::new();
    let mut out = Vec::new();
    for w in wires.iter().filter(|w| w.start_shown && w.step.push.is_some() && w.points.len() >= 2) {
        let (a, b) = (w.points[0], w.points[1]);
        let dir = if (b[1] - a[1]).abs() > 0.5 { [0.0, (b[1] - a[1]).signum()] } else { [(b[0] - a[0]).signum(), 0.0] };
        let room = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()) - START_CLEAR * 2.0;
        let centre = |d: f32| [a[0] + dir[0] * (9.0 + d), a[1] + dir[1] * (9.0 + d)];
        let crowded = |d: f32| placed.iter().any(|p| (p[0] - centre(d)[0]).hypot(p[1] - centre(d)[1]) < START_CLEAR);
        let mut along = 0.0;
        while crowded(along) && along + START_CLEAR + 2.0 <= room {
            along += START_CLEAR + 2.0;
        }
        placed.push(centre(along));
        out.push((w, [a[0] + dir[0] * along, a[1] + dir[1] * along], dir));
    }
    out
}

/// The first row shown and how many fit `room` from it, the rows
/// `heights` tall (6.8b: rows grow for their plates). Following the
/// selection, the row `at` comes into view with the next one where both
/// fit (none: the first row); the rows never scroll past the last one.
fn rows_in_room(heights: &[f32], room: f32, first: usize, at: Option<usize>, follow: bool) -> (usize, usize) {
    let n = heights.len();
    let fits = |a: usize, b: usize| heights[a..b].iter().sum::<f32>() <= room + 0.01;
    let fit_from = |a: usize| {
        let mut k = 0;
        while a + k < n && fits(a, a + k + 1) {
            k += 1;
        }
        k
    };
    let mut last_first = n;
    while last_first > 0 && fits(last_first - 1, n) {
        last_first -= 1;
    }
    let mut first = first.min(last_first);
    if follow {
        match at {
            Some(i) if i < first => {
                first = i.saturating_sub(1);
                if !fits(first, i + 1) {
                    first = i;
                }
            }
            Some(i) if i >= first + fit_from(first) => {
                let end = (i + 2).min(n);
                first = (0..=i).find(|&a| fits(a, end)).or_else(|| (0..=i).find(|&a| fits(a, i + 1))).unwrap_or(i);
            }
            Some(_) => {}
            None => first = 0,
        }
    }
    (first, fit_from(first))
}

/// A row's plates' height in `c` columns (oldest first, filled column by
/// column), with the room round the stack.
fn stack_h(b: &[PlateBody], c: usize) -> f32 {
    let per = b.len().div_ceil(c.max(1)).max(1);
    b.chunks(per).map(|ch| ch.iter().map(|p| p.h).sum::<f32>() + PLATE_GAP * (ch.len() as f32 - 1.0)).fold(0.0, f32::max) + 10.0
}

/// A mark's left and right ends as `tl_mark` draws it (a short bar 8 px
/// wide, an open end's trailing dashes).
fn mark_ends(axis: &Axis, mark: Mark, wide: bool) -> (f32, f32) {
    let h = if wide { 12.0 } else { 10.0 };
    match mark {
        Mark::Diamond { at, .. } => (axis.x(at) - h * 0.75, axis.x(at) + h * 0.75),
        Mark::Bar { from, to, open, .. } => {
            let (mut a, mut b) = (axis.x(from), axis.x(to));
            if b - a < 8.0 {
                let m = (a + b) / 2.0;
                a = m - 4.0;
                b = m + 4.0;
            }
            (a, if open { b + 30.0 } else { b })
        }
    }
}

/// Where a row's plate columns can go, `pw` wide, nearest the mark first:
/// left of it (the nearest ending at `right_edge`) down to `left`, then
/// right of its lanes (from `lanes_right`) up to `x1`. Each column's left
/// edge.
fn plate_slots(right_edge: f32, lanes_right: f32, left: f32, x1: f32, pw: f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut x = right_edge - pw;
    while x >= left - 0.5 {
        out.push(x.max(left));
        x -= pw + 8.0;
    }
    let mut x = lanes_right;
    while x + pw <= x1 + 0.5 {
        out.push(x);
        x += pw + 8.0;
    }
    out
}

/// How many of the layer's lines leave `id`'s mark (its lanes).
fn plan_lanes(layer: Option<&Layer>, id: &str) -> usize {
    layer.map_or(0, |l| l.links.iter().filter(|(a, _, _)| a == id).count())
}

/// Markdown as plain words for the side pane: no marks, links as their
/// names (a `[name.md](name.md)` page link as the page's title),
/// paragraphs run together.
fn plain(graph: &crate::graph::Graph, markdown: &str) -> String {
    let markdown = crate::wiki::page_links_as_words(graph, markdown);
    let mut out = String::new();
    for line in markdown.lines() {
        let line = line.trim().trim_start_matches('#').trim_start_matches("- ").trim();
        if line.is_empty() {
            continue;
        }
        let line: String = line.replace("![[", "").replace("[[", "").replace("]]", "").replace('*', "").replace('_', " ").replace('`', "");
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&line);
    }
    out
}

/// Meanwhile's strip in the view `r` (the mock-up's A block, `dirs.js`):
/// at the bottom, full width. Closed: its header, the top 4 subject lanes
/// at the user's size (2 at 1440), the rest's lane, and TOP BY LINKS' 3 pages
/// (1 at 1440), as tall as those need. Open: half the view, 7 lanes (5)
/// and 5 top pages; where that doesn't fit, lanes go first, then pages.
/// A small window: one line closed; open, the top pages only.
#[allow(clippy::too_many_arguments)]
fn strip_plan(mw: &Meanwhile, open: bool, r: Rect, small: bool, wide: bool, left: f32, x1: f32, axis: &Axis) -> StripPlan {
    let lh = if wide { 28.0 } else { 24.0 };
    let right = (r.right() - 12.0).max(x1);
    let line = |y: f32| Rect::new(left - 4.0, y, right - (left - 4.0), lh);
    // Never taller than the view's room under its axis.
    let most = (r.h - 46.0 - 24.0 - 34.0).max(MW_SMALL);
    if small {
        let h = if open { (r.h * 0.5).round().clamp(MW_SMALL, most) } else { MW_SMALL };
        let rect = Rect::new(r.x, r.bottom() - h, r.w, h);
        let fit = ((h - MW_SMALL - 8.0) / lh).floor().max(0.0) as usize;
        let top = if open { mw.top(TOP_OPEN.min(fit)).iter().enumerate().map(|(k, p)| (p.id.clone(), line(rect.y + MW_SMALL + 2.0 + k as f32 * lh))).collect() } else { Vec::new() };
        return StripPlan { rect, open, small, lh, top, ..StripPlan::default() };
    }
    let lanes_of = |n: usize| if n == 0 { Vec::new() } else { mw.lanes(n) };
    let need = |n: usize, k: usize| MW_HEAD + lanes_of(n).len() as f32 * lh + if k > 0 { MW_TOP_HEAD + k as f32 * lh } else { 0.0 } + 8.0;
    let (closed_lanes, closed_top) = if wide { (4, 3) } else { (2, 1) };
    let closed_h = need(closed_lanes, closed_top.min(mw.pages.len()));
    let (mut n, mut k) = if open { (if wide { 7 } else { 5 }, TOP_OPEN) } else { (closed_lanes, closed_top) };
    k = k.min(mw.pages.len());
    let h = if open { (r.h * 0.5).round().max(closed_h) } else { closed_h }.min(most);
    while n > 0 && need(n, k) > h {
        n -= 1;
    }
    while k > 0 && need(n, k) > h {
        k -= 1;
    }
    let rect = Rect::new(r.x, r.bottom() - h, r.w, h);
    let mut y = rect.y + MW_HEAD;
    let mut lanes = Vec::new();
    for lane in lanes_of(n) {
        lanes.push((lane, y));
        y += lh;
    }
    let (top_head, top) = if k > 0 {
        let ys = y + MW_TOP_HEAD;
        (Some(y + 6.0), mw.top(k).iter().enumerate().map(|(i, p)| (p.id.clone(), line(ys + i as f32 * lh))).collect())
    } else {
        (None, Vec::new())
    };
    StripPlan { rect, open, small, lh, lanes, buckets: delve::meanwhile::buckets(axis, BUCKET_W), top_head, top }
}

/// "ROWS 1–13 OF 24 · ↓ FOR MORE" when rows run past the room (↑ when
/// only rows above are left).
fn more_words(plan: &Plan) -> Option<String> {
    if plan.total <= plan.fit || plan.fit == 0 {
        return None;
    }
    let last = (plan.first + plan.fit).min(plan.total);
    let arrow = if last < plan.total { "↓" } else { "↑" };
    Some(format!("ROWS {}–{last} OF {} · {arrow} FOR MORE", plan.first + 1, plan.total))
}

/// The text and mark contrasts the view draws, in `t`: (what, ratio,
/// needed). Words 4.5:1, marks 3:1. (Held by a test.)
#[cfg(test)]
pub fn contrasts(t: &Theme) -> Vec<(String, f32, f32)> {
    use crate::theme::contrast;
    let mut out = Vec::new();
    let mut words = |what: &str, fg: Rgb, bg: Rgb| out.push((format!("words: {what}"), contrast(fg, bg), 4.5));
    for (ground, name) in [(t.die, "die"), (t.die_fill, "grid and band")] {
        for (fg, what) in [(t.ink, "ink"), (t.ink2, "ink2"), (t.dim, "dim"), (t.label_documented, "DOCUMENTED"), (t.label_disputed, "DISPUTED"), (t.label_false, "FALSE"), (t.agent, "AGENT'S")] {
            words(&format!("{what} on {name}"), fg, ground);
        }
    }
    words("selected title", t.selected_ink, t.selected);
    words("side pane notes", t.notes, t.die);
    // Meanwhile (6.7a): on its band (die_fill, above), a count chip's
    // number on its cell and on a cut's chip (the die).
    words("count on a chip", t.ink, t.cell);
    let mut marks = |what: &str, fg: Rgb, bg: Rgb| out.push((format!("mark: {what}"), contrast(fg, bg), 3.0));
    marks("count chip's edge on the band", t.frame, t.die_fill);
    marks("open strip's edge on the band", t.focus, t.die_fill);
    let mut marks = |what: &str, fg: Rgb, bg: Rgb| out.push((format!("mark: {what}"), contrast(fg, bg), 3.0));
    for (ground, name) in [(t.die, "die"), (t.die_fill, "band")] {
        marks(&format!("bar and diamond on {name}"), t.bus_children, ground);
        marks(&format!("agent's edge on {name}"), t.agent, ground);
        marks(&format!("cut and line on {name}"), t.frame, ground);
        marks(&format!("no-label trace on {name}"), t.dim, ground);
        // The lineage layer (6.8a): its lines, PUSHED's triangle, PULLED's
        // ring, an agent's route, the stop sign.
        marks(&format!("lineage line on {name}"), t.trace_documented, ground);
        marks(&format!("pushed triangle on {name}"), t.hot, ground);
        marks(&format!("pulled ring on {name}"), t.ink2, ground);
        marks(&format!("stop sign on {name}"), t.dim, ground);
    }
    marks("selected outline", t.focus, t.die);
    marks("selected glyph", t.selected_ink, t.selected);
    // The layer's selection (6.8b): a lit line on its casing (the die),
    // inside its focus halo (a glow at 0.45, not a line: the line reads on
    // the casing, not on it); the dimmed rest, its line, agent route and
    // start marks all in the dim role. A PUSHED triangle (14 px wide)
    // reaches past the halo (at most 11.5 px), onto the ground (above).
    marks("lit line on its casing", t.trace_documented, t.die);
    marks("lit agent route on its casing", t.agent, t.die);
    for (ground, name) in [(t.die, "die"), (t.die_fill, "band")] {
        marks(&format!("dimmed line on {name}"), t.dim, ground);
    }
    // The key's PUSHED words on its box (the die).
    out.push(("words: PUSHED in the key".to_string(), contrast(t.hot, t.die), 4.5));
    // A plate's words (6.8b): on the die, and an agent's plate on agent_bg.
    for (ground, name) in [(t.die, "plate"), (t.agent_bg, "agent's plate")] {
        for (fg, what) in [(t.ink, "title"), (t.ink2, "known and carriers"), (t.dim, "unsaid"), (t.hot, "PUSHED"), (t.agent, "AGENT SAYS"), (t.label_documented, "DOCUMENTED"), (t.label_disputed, "DISPUTED"), (t.label_false, "FALSE")] {
            out.push((format!("words: {what} on {name}"), contrast(fg, ground), 4.5));
        }
    }
    out
}

#[cfg(test)]
mod tests;
