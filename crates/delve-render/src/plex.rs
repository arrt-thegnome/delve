//! Where everything goes, in logical pixels. A pure function of the window
//! size, how many neighbours each side has, and how far each side is
//! scrolled, so it can be tested without a window.
//!
//! The Silicon look: the map is a die. The page you're on is the hub, the
//! block in the middle; every neighbour is a cell (a plate with its mark,
//! the page's own die in miniature) on a short trace from its bus. Parents
//! sit above on the parents bus, jumps to the left, the pages beside it
//! (siblings) to the right on the "beside it" bus that comes off the
//! parents', and children below: For and Against on two branches of one
//! row when the children take sides and it all fits, No stance on a row
//! under them; otherwise rows of children, each on its own bus.
//!
//! Wide windows have the side panel on the right (the page, its notes,
//! "This link" and "What's running"); narrow ones have the notes under the
//! die and the board under them. Both have the machine panel along the
//! window's bottom (Just changed and the keys: `scene/panel.rs`), as tall
//! as the window allows (`PanelSize`). Small dies (narrow or short) are compact: one line of words per
//! cell, parents and jumps in one band above the hub, siblings hidden.
//!
//! Split by job: `die` picks the die and lays out the compact
//! one, `full_die` the full one and its children, `wiring` the ways and
//! pulses along the buses. This file keeps the types, the sizes, the
//! `layout*` entry points, arrow keys and clicks.

mod die;
mod full_die;
mod wiring;
use die::die_layout_with;
pub use wiring::{flow, way_to, Flow};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn mid(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    /// The smallest rectangle around both.
    pub fn union(&self, other: &Rect) -> Rect {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Rect::new(x, y, self.right().max(other.right()) - x, self.bottom().max(other.bottom()) - y)
    }
    pub fn inset(&self, by: f32) -> Rect {
        Rect::new(self.x + by, self.y + by, (self.w - 2.0 * by).max(0.0), (self.h - 2.0 * by).max(0.0))
    }
    pub fn overlaps(&self, other: &Rect) -> bool {
        self.x < other.right() - 0.5 && other.x < self.right() - 0.5 && self.y < other.bottom() - 0.5 && other.y < self.bottom() - 0.5
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    Parents,
    Jumps,
    Children,
    Siblings,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Parents, Group::Jumps, Group::Children, Group::Siblings];

    pub fn name(self) -> &'static str {
        match self {
            Group::Parents => "PARENTS",
            Group::Jumps => "JUMPS",
            Group::Children => "CHILDREN",
            Group::Siblings => "SIBLINGS",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Center,
    Cell(Group, usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// Which side of its bus a cell sits on: its plate is that way from its
/// mark, and its mark that way from the bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    Above,
    Below,
    Left,
    Right,
}

/// One neighbour on the die: its plate (name and words), its mark (the
/// miniature), and its trace from `port` (on the bus) to `pin` (the mark's
/// edge). The trace's build says how sure the link is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Station {
    pub index: usize,
    pub plate: Rect,
    pub mark: Rect,
    pub port: [f32; 2],
    pub pin: [f32; 2],
    pub facing: Facing,
}

impl Station {
    /// Plate and mark together: what a click hits.
    pub fn area(&self) -> Rect {
        self.plate.union(&self.mark)
    }
}

/// The named buses, each on its own metal layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    Parents,
    Beside,
    Jumps,
    /// Children with no branches (rows).
    Children,
    For,
    Against,
    /// Children with no stance, under For and Against.
    Plain,
}

/// One bus: its lines (each a polyline), how many cells hang on it, and
/// where its name tag goes: the tag's corner at `badge`, growing left when
/// `badge_left` (its right edge is there), up from that point.
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    pub bus: Bus,
    pub count: usize,
    pub paths: Vec<Vec<[f32; 2]>>,
    pub badge: [f32; 2],
    pub badge_left: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupLayout {
    pub group: Group,
    pub total: usize,
    pub cols: usize,
    /// Rows that fit, and the first one shown.
    pub rows_shown: usize,
    pub first_row: usize,
    /// One rectangle per shown neighbour, for clicks: (index into the
    /// side's list, plate and mark).
    pub cells: Vec<(usize, Rect)>,
    pub stations: Vec<Station>,
    pub branches: Vec<Branch>,
    /// Children drawn as For and Against branches (arrows move by place,
    /// not by row and column).
    pub split: bool,
}

impl GroupLayout {
    pub fn rows(&self) -> usize {
        self.total.div_ceil(self.cols.max(1))
    }
    pub fn scrollable(&self) -> bool {
        !self.split && self.rows() > self.rows_shown
    }
    pub fn station(&self, index: usize) -> Option<&Station> {
        self.stations.iter().find(|s| s.index == index)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub size: (f32, f32),
    /// The bar along the top.
    pub top: Rect,
    /// The map, and the part of it cells go in (inside the frames).
    pub die: Rect,
    pub inner: Rect,
    /// The page you're on.
    pub hub: Rect,
    pub groups: Vec<GroupLayout>,
    /// Wide windows: the panel on the right, its heading, "This link".
    pub side: Option<Rect>,
    pub head: Option<Rect>,
    pub desk: Option<Rect>,
    pub notes: Rect,
    /// "What's running": in the side panel, or along the bottom.
    pub board: Rect,
    /// The machine panel along the window's bottom, under the die and the
    /// side panel (or the narrow board): Just changed and the keys.
    pub panel: Rect,
    /// The key, top left on the die, when it fits (or is asked for).
    pub legend: Option<Rect>,
    /// One line of words per cell, siblings hidden.
    pub compact: bool,
    /// Sides with neighbours that aren't drawn at all here (not scrolled
    /// away: no room), and how many.
    pub hidden: Vec<(Group, usize)>,
    /// Wide windows: the empty die under the children (or the hub), between
    /// the side columns and above the scale bar, where the selected cell's
    /// preview goes. None when there's less than `PREVIEW_MIN` of it.
    pub preview: Option<Rect>,
    /// The lines the hub draws its title in: 1 compact, else 2 or more
    /// (the hub is taller by `HUB_LINE` for each past two).
    pub hub_lines: usize,
    /// The side panel is in the page window (Dec 2 2026, `layout_page`):
    /// `side`, `head`, `desk`, `notes` and `board` are the page window's,
    /// from `PAGE_X` across, and the map has the main window's full width.
    /// False (the side panel in the main window, as before) by default.
    pub pane_out: bool,
}

/// Where the page window's parts sit in the one space the scene lays out
/// in (logical pixels): this far right of the main window's left edge,
/// past any window's width, so a point in one window never lands on the
/// other's parts. The page window draws everything shifted back by it.
pub const PAGE_X: f32 = 20000.0;

/// The page window's least size (the side panel's width, and the
/// smallest window's height).
pub const PAGE_MIN: (f32, f32) = (SIDE_W, MIN_H);

#[derive(Debug, Clone, Copy, Default)]
pub struct Counts {
    pub parents: usize,
    pub jumps: usize,
    pub children: usize,
    pub siblings: usize,
    /// Children for and against (they come first and last in the list;
    /// the rest have no stance).
    pub for_: usize,
    pub against: usize,
    /// How tall the children's plates would like to be, to show their whole
    /// title and a line or two of their text (0: as usual). Used only when
    /// they all fit on one row with room under it.
    pub kid_h: f32,
    /// How many lines the hub's title needs at its width (full size, up to
    /// `HUB_LINES`; 0 or 2: as usual). Past two the hub grows a line each,
    /// when the die has the room.
    pub hub_lines: usize,
    /// How many lines the side panel's heading needs for the title (up to
    /// `HEAD_LINES`; 0 or 2: as usual). Past two it grows a line each.
    pub head_lines: usize,
}

/// The hub's title: a line's height at full size, and the most lines it
/// grows to (the library's longest title, 94 characters, takes 3).
pub const HUB_LINE: f32 = 29.0;
pub const HUB_LINES: usize = 4;
/// The side panel heading's title: a line's height, and the most lines.
pub const HEAD_LINE: f32 = 23.0;
pub const HEAD_LINES: usize = 4;

/// Children's plates at full size (`FULL.plate`): the scene measures what a
/// taller one would need at this width.
pub const PLATE_W: f32 = 136.0;
pub const PLATE_H: f32 = 92.0;
/// A taller child grows to at most this many times `PLATE_H`.
pub const GROW_MAX: f32 = 2.5;
/// The least height the preview under the map gets, or there's none.
pub const PREVIEW_MIN: f32 = 160.0;
/// The most it takes (a few lines of text; the rest of the die stays empty).
pub const PREVIEW_MAX: f32 = 340.0;
/// Kept free over the die's bottom edge for the scale bar (its row, its
/// name and the trail's frames).
pub const SCALE_ROOM: f32 = 76.0;

/// The smallest window Delve lays out for; smaller windows are clipped.
pub const MIN_W: f32 = 560.0;
pub const MIN_H: f32 = 480.0;
/// Windows this wide get the side panel.
pub const SIDE_FROM: f32 = 1180.0;
pub const SIDE_W: f32 = 400.0;
/// One row of the narrow board.
pub const BOARD_ROW: f32 = 26.0;
/// What's running folded to one line in the side panel while HEALTH has
/// the column: a board row and its margins.
pub const BOARD_FOLD_H: f32 = BOARD_ROW + 6.0;
/// What's running folded to its title by the title
/// line, then DONE, sync and review as ever (only the cards fold, so a
/// failed sync or notes save still shows): 30 + 3 rows + a margin.
pub const BOARD_COLLAPSED_H: f32 = 30.0 + 3.0 * BOARD_ROW + 8.0;
/// The machine panel: full from this window height…
pub const PANEL_FULL_FROM: f32 = 1100.0;
/// …medium from this one, and a strip under it.
pub const PANEL_MEDIUM_FROM: f32 = 720.0;

/// How tall the machine panel is, by the window's height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelSize {
    /// 200 px: a 4-line screen, tall keys.
    Full,
    /// 120 px: a 3-line screen, shorter keys.
    Medium,
    /// About 50 px: one screen line and one row of keys.
    Strip,
}

impl PanelSize {
    pub fn of(height: f32) -> PanelSize {
        if height >= PANEL_FULL_FROM {
            PanelSize::Full
        } else if height >= PANEL_MEDIUM_FROM {
            PanelSize::Medium
        } else {
            PanelSize::Strip
        }
    }

    pub fn height(self) -> f32 {
        match self {
            PanelSize::Full => 200.0,
            PanelSize::Medium => 120.0,
            PanelSize::Strip => 50.0,
        }
    }
}

/// How many rows the narrow board gets: the first agent, then sync on a
/// row of its own where the window is tall enough for the medium panel;
/// shorter, sync shares the agent's row (the chat keeps its room).
pub fn narrow_board_rows(height: f32) -> usize {
    if height >= PANEL_MEDIUM_FROM { 2 } else { 1 }
}

/// The narrow board's height at this window height.
pub fn narrow_board_h(height: f32) -> f32 {
    BOARD_ROW * narrow_board_rows(height) as f32 + 6.0
}
pub const HEAD_H: f32 = 78.0;
pub const DESK_H: f32 = 118.0;
pub const LEGEND: (f32, f32) = (266.0, 236.0);
/// The least the notes get under the die (narrow windows): at 560 × 480
/// that leaves the die room for the hub and one row of children.
pub const NOTES_MIN: f32 = 64.0;

/// Sizes of one way of drawing the die.
#[derive(Debug, Clone, Copy)]
struct Sizes {
    mark: f32,
    trace: f32,
    gap: f32,
    /// Children's plates, and the step from one to the next.
    plate: (f32, f32),
    step: f32,
    /// From one row's bus to the next.
    row: f32,
    /// Parents' plates (one parent gets a wider one).
    parent: (f32, f32),
    side: (f32, f32),
    side_row: f32,
    hub_h: f32,
    hub_w: (f32, f32),
}

const FULL: Sizes = Sizes {
    mark: 26.0,
    trace: 16.0,
    gap: 4.0,
    plate: (PLATE_W, PLATE_H),
    step: 152.0,
    row: 150.0,
    parent: (200.0, 50.0),
    // Tall enough for two lines of name; the narrowest width (wider dies
    // widen it, see `full_die`).
    side: (150.0, 84.0),
    side_row: 96.0,
    hub_h: 124.0,
    hub_w: (340.0, 468.0),
};

const COMPACT: Sizes = Sizes {
    mark: 18.0,
    trace: 8.0,
    gap: 3.0,
    plate: (164.0, 40.0),
    step: 176.0,
    row: 80.0,
    parent: (164.0, 40.0),
    side: (164.0, 40.0),
    side_row: 50.0,
    hub_h: 92.0,
    hub_w: (300.0, 560.0),
};

/// Where the side pane sits relative to the map die (`layout.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidePlacement {
    #[default]
    Right,
    Left,
    Hidden,
}

/// How the "What's running" board sits in the side panel or narrow bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BoardMode {
    #[default]
    Docked,
    Folded,
    Hidden,
}

/// Card/cell density scaling on the map die.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CardDensity {
    Compact,
    #[default]
    Normal,
    Roomy,
}

impl CardDensity {
    /// Dimension scale factor (`Normal` = exact 1.0, `Compact` = 0.86, `Roomy` = 1.14).
    pub const fn scale(self) -> f32 {
        match self {
            CardDensity::Compact => 0.86,
            CardDensity::Normal => 1.0,
            CardDensity::Roomy => 1.14,
        }
    }
}

/// Declarative layout options passed into [`layout_with_opts`] and [`layout_map_with_opts`].
/// `LayoutOpts::default()` matches Delve's historical hardcoded layout bit-for-bit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutOpts {
    pub side_placement: SidePlacement,
    pub side_pane_width: f32,
    pub show_key_bar: bool,
    pub panel_expanded: bool,
    pub show_top_bar: bool,
    pub board_mode: BoardMode,
    pub card_density: CardDensity,
    pub notes_min: f32,
    pub show_legend: bool,
}

impl Default for LayoutOpts {
    fn default() -> Self {
        LayoutOpts {
            side_placement: SidePlacement::Right,
            side_pane_width: SIDE_W,
            show_key_bar: true,
            panel_expanded: true,
            show_top_bar: true,
            board_mode: BoardMode::Docked,
            card_density: CardDensity::Normal,
            notes_min: NOTES_MIN,
            show_legend: false,
        }
    }
}

/// Minimum allowed docked side pane width (logical px).
pub const SIDE_W_MIN: f32 = 360.0;
/// Maximum allowed docked side pane width (logical px).
pub const SIDE_W_MAX: f32 = 560.0;

impl Sizes {
    /// From a bus to the far edge of a plate below or above it.
    fn reach(&self, plate_h: f32) -> f32 {
        self.trace + self.mark + self.gap + plate_h
    }

    /// Scales cell dimensions by `density`, returning `self` untouched for `Normal`.
    fn scaled(self, density: CardDensity) -> Sizes {
        if density == CardDensity::Normal {
            return self;
        }
        let k = density.scale();
        let s = |v: f32| (v * k).round().max(1.0);
        Sizes {
            mark: self.mark,
            trace: self.trace,
            gap: s(self.gap),
            plate: (s(self.plate.0), s(self.plate.1)),
            step: s(self.step),
            row: s(self.row),
            parent: (s(self.parent.0), s(self.parent.1)),
            side: (s(self.side.0), s(self.side.1)),
            side_row: s(self.side_row),
            hub_h: self.hub_h,
            hub_w: self.hub_w,
        }
    }
}

fn clamp_first(first: usize, rows: usize, shown: usize) -> usize {
    first.min(rows.saturating_sub(shown))
}

/// A cell on the bus at `port`, facing away from it.
fn station(index: usize, port: [f32; 2], facing: Facing, plate: (f32, f32), z: &Sizes) -> Station {
    let (pw, ph) = plate;
    let m = z.mark;
    let [px, py] = port;
    match facing {
        Facing::Below => {
            let mark = Rect::new(px - m / 2.0, py + z.trace, m, m);
            let plate = Rect::new(px - pw / 2.0, mark.bottom() + z.gap, pw, ph);
            Station { index, plate, mark, port, pin: [px, mark.y], facing }
        }
        Facing::Above => {
            let mark = Rect::new(px - m / 2.0, py - z.trace - m, m, m);
            let plate = Rect::new(px - pw / 2.0, mark.y - z.gap - ph, pw, ph);
            Station { index, plate, mark, port, pin: [px, mark.bottom()], facing }
        }
        Facing::Left => {
            let mark = Rect::new(px - z.trace - m, py - m / 2.0, m, m);
            let plate = Rect::new(mark.x - z.gap - pw, mark.y - 4.0, pw, ph);
            Station { index, plate, mark, port, pin: [mark.right(), py], facing }
        }
        Facing::Right => {
            let mark = Rect::new(px + z.trace, py - m / 2.0, m, m);
            let plate = Rect::new(mark.right() + z.gap, mark.y - 4.0, pw, ph);
            Station { index, plate, mark, port, pin: [mark.x, py], facing }
        }
    }
}

fn group(group: Group, total: usize, cols: usize, rows_shown: usize, first_row: usize) -> GroupLayout {
    GroupLayout { group, total, cols: cols.max(1), rows_shown, first_row, cells: Vec::new(), stations: Vec::new(), branches: Vec::new(), split: false }
}

fn finish(mut g: GroupLayout) -> GroupLayout {
    g.cells = g.stations.iter().map(|s| (s.index, s.area())).collect();
    g
}

/// The x of each of `n` stations `step` apart, centred on `cx`, kept
/// inside `left..right` (as far as they fit).
fn centred(n: usize, cx: f32, step: f32, half: f32, left: f32, right: f32) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    let width = (n - 1) as f32 * step;
    let first = (cx - width / 2.0).max(left + half).min((right - half - width).max(left + half));
    (0..n).map(|i| first + i as f32 * step).collect()
}

/// `scroll` is the first row shown for each side, in `Group::ALL` order.
/// `hub_w` is the width the hub would like (its title's); `board_h` the
/// side panel's board height (wide windows); `key` asks for the legend
/// even when it doesn't fit beside the cells.
pub fn layout(width: f32, height: f32, counts: Counts, hub_w: f32, scroll: [usize; 4], board_h: f32, key: bool) -> Layout {
    layout_with(width, height, counts, hub_w, scroll, board_h, key, NOTES_MIN)
}

/// The least the notes' place gets under the die in a narrow window while
/// the chat has it: its head, several lines, the keys and its box. At
/// 560 × 480 that leaves the die only its hub (`HUB_ONLY`).
pub const CHAT_MIN: f32 = 240.0;
/// The least a narrow die gets: the hub alone, and the line naming what's
/// hidden under it.
pub const HUB_ONLY: f32 = 104.0;

/// `layout`, with the least room under the die for the notes (narrow
/// windows): `NOTES_MIN`, or `CHAT_MIN` while the chat is open.
#[allow(clippy::too_many_arguments)] // `layout`'s, plus one.
pub fn layout_with(width: f32, height: f32, counts: Counts, hub_w: f32, scroll: [usize; 4], board_h: f32, key: bool, notes_min: f32) -> Layout {
    layout_with_opts(width, height, counts, hub_w, scroll, board_h, LayoutOpts { notes_min, show_legend: key, ..LayoutOpts::default() })
}

/// Full declarative layout with [`LayoutOpts`].
pub fn layout_with_opts(width: f32, height: f32, counts: Counts, hub_w: f32, scroll: [usize; 4], board_h: f32, opts: LayoutOpts) -> Layout {
    let (w, h) = (width.max(MIN_W), height.max(MIN_H));
    let top_h = if opts.show_top_bar { if w < 760.0 { 46.0 } else { 60.0 } } else { 0.0 };
    let top = Rect::new(0.0, 0.0, w, top_h);
    let panel_h = if opts.show_key_bar {
        if opts.panel_expanded { PanelSize::of(h).height() } else { PanelSize::Strip.height() }
    } else {
        0.0
    };
    let panel = Rect::new(0.0, h - panel_h, w, panel_h);
    if opts.side_placement == SidePlacement::Hidden {
        let die = Rect::new(0.0, top_h, w, panel.y - top_h);
        let (map, _) = die_layout_with(die, counts, hub_w, scroll, opts.show_legend, false, opts.card_density);
        let nothing = Rect::new(0.0, panel.y, w, 0.0);
        return Layout { size: (w, h), top, die, side: None, head: None, desk: None, notes: nothing, board: nothing, panel, ..map };
    }
    let side_w = opts.side_pane_width.clamp(SIDE_W_MIN, SIDE_W_MAX);
    let wide = w >= SIDE_FROM && w - side_w >= MIN_W - 100.0;
    if wide {
        let (die, side) = match opts.side_placement {
            SidePlacement::Left => (
                Rect::new(side_w, top_h, w - side_w, panel.y - top_h),
                Rect::new(0.0, top_h, side_w, panel.y - top_h),
            ),
            SidePlacement::Right | SidePlacement::Hidden => (
                Rect::new(0.0, top_h, w - side_w, panel.y - top_h),
                Rect::new(w - side_w, top_h, side_w, panel.y - top_h),
            ),
        };
        let (head, desk, notes, board) = side_parts_with(side, counts.head_lines, board_h, opts.board_mode);
        let (map, _) = die_layout_with(die, counts, hub_w, scroll, opts.show_legend, false, opts.card_density);
        Layout { size: (w, h), top, die, side: Some(side), head: Some(head), desk: Some(desk), notes, board, panel, ..map }
    } else {
        let board_h = match opts.board_mode {
            BoardMode::Docked => narrow_board_h(h),
            BoardMode::Folded => BOARD_FOLD_H.min(narrow_board_h(h)),
            BoardMode::Hidden => 0.0,
        };
        let board = Rect::new(0.0, panel.y - board_h, w, board_h);
        // The die takes what it uses, up to what leaves the notes room.
        let most = (board.y - top_h - opts.notes_min).max(HUB_ONLY);
        let room = Rect::new(0.0, top_h, w, most);
        let (mut map, used) = die_layout_with(room, counts, hub_w, scroll, opts.show_legend, true, opts.card_density);
        let die = Rect::new(0.0, top_h, w, used.min(most));
        map.die = die;
        let notes = Rect::new(0.0, die.bottom(), w, (board.y - die.bottom()).max(0.0));
        Layout { size: (w, h), top, die, side: None, head: None, desk: None, notes, board, panel, ..map }
    }
}

/// The side panel's parts in `side`, top to bottom: the heading (THE PAGE,
/// grown a line for each title line past two), the notes, This link and
/// What's running (`board_h` tall, leaving the notes room).
fn side_parts_with(side: Rect, head_lines: usize, board_h: f32, board_mode: BoardMode) -> (Rect, Rect, Rect, Rect) {
    let head_h = HEAD_H + head_lines.clamp(2, HEAD_LINES).saturating_sub(2) as f32 * HEAD_LINE;
    let head = Rect::new(side.x, side.y, side.w, head_h);
    let board_h = match board_mode {
        BoardMode::Docked => board_h.clamp(60.0, (side.h - head_h - DESK_H - 120.0).max(60.0)),
        BoardMode::Folded => BOARD_FOLD_H.min((side.h - head_h - DESK_H).max(0.0)),
        BoardMode::Hidden => 0.0,
    };
    let board = Rect::new(side.x, side.bottom() - board_h, side.w, board_h);
    let desk = Rect::new(side.x, board.y - DESK_H, side.w, DESK_H);
    let notes = Rect::new(side.x, head.bottom(), side.w, (desk.y - head.bottom()).max(0.0));
    (head, desk, notes, board)
}

/// The main window while the page window is open (Dec 2 2026): no side
/// panel at any width. The die takes the window's full width and height
/// between the top bar and the machine panel; the side panel's parts are
/// the page window's (`with_page`).
pub fn layout_map(width: f32, height: f32, counts: Counts, hub_w: f32, scroll: [usize; 4], key: bool) -> Layout {
    layout_map_with_opts(width, height, counts, hub_w, scroll, LayoutOpts { show_legend: key, ..LayoutOpts::default() })
}

/// Main-window map layout when the side pane is hosted in the page window,
/// honoring [`LayoutOpts`].
pub fn layout_map_with_opts(width: f32, height: f32, counts: Counts, hub_w: f32, scroll: [usize; 4], opts: LayoutOpts) -> Layout {
    let (w, h) = (width.max(MIN_W), height.max(MIN_H));
    let top_h = if opts.show_top_bar { if w < 760.0 { 46.0 } else { 60.0 } } else { 0.0 };
    let top = Rect::new(0.0, 0.0, w, top_h);
    let panel_h = if opts.show_key_bar {
        if opts.panel_expanded { PanelSize::of(h).height() } else { PanelSize::Strip.height() }
    } else {
        0.0
    };
    let panel = Rect::new(0.0, h - panel_h, w, panel_h);
    let die = Rect::new(0.0, top_h, w, panel.y - top_h);
    let (map, _) = die_layout_with(die, counts, hub_w, scroll, opts.show_legend, false, opts.card_density);
    // (No board along the bottom: What's running is the page window's.)
    let nothing = Rect::new(0.0, panel.y, w, 0.0);
    Layout { size: (w, h), top, die, side: None, head: None, desk: None, notes: nothing, board: nothing, panel, ..map }
}

/// `main` (`layout_map`'s) with the side panel's parts in the page window,
/// `width` × `height` logical: the side panel at the window's whole size,
/// from `PAGE_X` across (its heading `head_lines` tall, the board
/// `board_h`, as in the side panel).
pub fn with_page(main: Layout, width: f32, height: f32, head_lines: usize, board_h: f32) -> Layout {
    with_page_with(main, width, height, head_lines, board_h, BoardMode::Docked)
}

/// [`with_page`], honoring [`BoardMode`].
pub fn with_page_with(main: Layout, width: f32, height: f32, head_lines: usize, board_h: f32, board_mode: BoardMode) -> Layout {
    let side = Rect::new(PAGE_X, 0.0, width.max(PAGE_MIN.0), height.max(PAGE_MIN.1));
    let (head, desk, notes, board) = side_parts_with(side, head_lines, board_h, board_mode);
    Layout { side: Some(side), head: Some(head), desk: Some(desk), notes, board, pane_out: true, ..main }
}

/// The explainer player's info under its frame (the step, its words, its
/// source and page), by the panel's size: mock-up A's measures.
pub fn player_info_h(size: PanelSize) -> f32 {
    match size {
        PanelSize::Full => 160.0,
        PanelSize::Medium => 150.0,
        PanelSize::Strip => 30.0,
    }
}

/// The player's 9:16 frame's height in a side panel `side_h` tall.
pub fn player_frame_h(side_h: f32, size: PanelSize) -> f32 {
    (side_h - player_info_h(size) - 46.0).max(120.0)
}

/// The window while the explainer player is open (direction A): the side
/// panel always split off, as wide as the frame its height gives (and 22
/// each side), holding the frame and its info (no heading, desk or board:
/// `notes` is the whole side). The die keeps the rest, at full size where
/// it fits, compact where it doesn't.
pub fn layout_player(width: f32, height: f32, counts: Counts, hub_w: f32, scroll: [usize; 4], key: bool) -> Layout {
    let (w, h) = (width.max(MIN_W), height.max(MIN_H));
    let top_h = if w < 760.0 { 46.0 } else { 60.0 };
    let top = Rect::new(0.0, 0.0, w, top_h);
    let size = PanelSize::of(h);
    let panel = Rect::new(0.0, h - size.height(), w, size.height());
    let side_h = panel.y - top_h;
    let side_w = ((player_frame_h(side_h, size) * 9.0 / 16.0).floor() + 44.0).min(w * 0.6);
    let die = Rect::new(0.0, top_h, w - side_w, side_h);
    let side = Rect::new(die.right(), top_h, side_w, side_h);
    let (map, _) = die_layout_with(die, counts, hub_w, scroll, key, false, CardDensity::Normal);
    Layout { size: (w, h), top, die, side: Some(side), head: None, desk: None, notes: side, board: Rect::new(side.x, side.bottom(), side.w, 0.0), panel, ..map }
}

impl Layout {
    pub fn group(&self, group: Group) -> Option<&GroupLayout> {
        self.groups.iter().find(|g| g.group == group)
    }

    #[cfg(test)]
    pub fn rect_of(&self, selection: Selection) -> Option<Rect> {
        match selection {
            Selection::Center => Some(self.hub),
            Selection::Cell(group, index) => self.group(group)?.cells.iter().find(|(i, _)| *i == index).map(|(_, r)| *r),
        }
    }

    /// What is under a point.
    pub fn hit(&self, x: f32, y: f32) -> Option<Selection> {
        if self.hub.contains(x, y) {
            return Some(Selection::Center);
        }
        self.groups.iter().find_map(|g| g.cells.iter().find(|(_, r)| r.contains(x, y)).map(|(i, _)| Selection::Cell(g.group, *i)))
    }

    /// The card whose trace (bus to mark) passes within a few pixels of a
    /// point: traces are thin, so the right-click menu takes a near miss.
    pub fn hit_trace(&self, x: f32, y: f32) -> Option<Selection> {
        const NEAR: f32 = 6.0;
        let near = |a: [f32; 2], b: [f32; 2]| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let long = dx * dx + dy * dy;
            let t = if long > 0.0 { (((x - a[0]) * dx + (y - a[1]) * dy) / long).clamp(0.0, 1.0) } else { 0.0 };
            let (px, py) = (a[0] + t * dx - x, a[1] + t * dy - y);
            px * px + py * py <= NEAR * NEAR
        };
        self.groups.iter().find_map(|g| g.stations.iter().find(|st| near(st.port, st.pin)).map(|st| Selection::Cell(g.group, st.index)))
    }

    /// The side whose cells are under a point, for scrolling.
    pub fn group_at(&self, x: f32, y: f32) -> Option<Group> {
        self.groups.iter().find_map(|g| {
            let area = g.cells.iter().map(|(_, r)| *r).reduce(|a, b| a.union(&b))?;
            area.inset(-8.0).contains(x, y).then_some(g.group)
        })
    }

    /// The nearest shown cell of a side to a point.
    fn nearest(&self, group: Group, x: f32, y: f32) -> Option<Selection> {
        let g = self.group(group)?;
        g.cells
            .iter()
            .min_by(|(_, a), (_, b)| {
                let da = (a.mid().0 - x).powi(2) + (a.mid().1 - y).powi(2);
                let db = (b.mid().0 - x).powi(2) + (b.mid().1 - y).powi(2);
                da.total_cmp(&db)
            })
            .map(|(i, _)| Selection::Cell(group, *i))
    }

    /// Where an arrow key goes from `from`. The result may be a cell that
    /// isn't shown yet; scroll to it.
    pub fn step(&self, from: Selection, dir: Dir) -> Selection {
        let (cx, cy) = self.hub.mid();
        match from {
            Selection::Center => {
                let group = match dir {
                    Dir::Up => Group::Parents,
                    Dir::Down => Group::Children,
                    Dir::Left => Group::Jumps,
                    Dir::Right => Group::Siblings,
                };
                self.nearest(group, cx, cy).unwrap_or(from)
            }
            Selection::Cell(group, index) => {
                let Some(g) = self.group(group) else { return Selection::Center };
                if g.split {
                    return self.step_by_place(g, index, dir);
                }
                // In the compact band, parents and jumps sit in one row
                // above the hub: down goes back to it.
                let toward_center = match (group, dir) {
                    (Group::Parents, Dir::Down) | (Group::Children, Dir::Up) | (Group::Siblings, Dir::Left) => true,
                    (Group::Jumps, Dir::Right) => !self.compact,
                    (Group::Jumps, Dir::Down) => self.compact,
                    _ => false,
                };
                // Compact jumps run right to left from the hub's drop.
                let dir = match (self.compact && group == Group::Jumps, dir) {
                    (true, Dir::Left) => Dir::Right,
                    (true, Dir::Right) => Dir::Left,
                    (_, d) => d,
                };
                let cols = g.cols.max(1);
                let (row, col) = (index / cols, index % cols);
                let last_row = g.rows().saturating_sub(1);
                let at_edge = match dir {
                    Dir::Up => row == 0,
                    Dir::Down => row == last_row || index + cols >= g.total,
                    Dir::Left => col == 0,
                    Dir::Right => col + 1 == cols || index + 1 >= g.total,
                };
                if at_edge {
                    if self.compact && group == Group::Jumps && dir == Dir::Left {
                        // Back past the drop, towards the hub.
                        return Selection::Center;
                    }
                    return if toward_center { Selection::Center } else { from };
                }
                let next = match dir {
                    Dir::Up => index - cols,
                    Dir::Down => index + cols,
                    Dir::Left => index - 1,
                    Dir::Right => index + 1,
                };
                Selection::Cell(group, next)
            }
        }
    }

    /// Children on For and Against branches: arrows go to the nearest cell
    /// that way; up from the first row goes back to the hub.
    fn step_by_place(&self, g: &GroupLayout, index: usize, dir: Dir) -> Selection {
        let Some(from) = g.station(index) else { return Selection::Center };
        let (fx, fy) = (from.port[0], from.port[1]);
        let best = g
            .stations
            .iter()
            .filter(|s| s.index != index)
            .filter(|s| {
                let (dx, dy) = (s.port[0] - fx, s.port[1] - fy);
                match dir {
                    Dir::Left => dx < -1.0 && dy.abs() < 1.0,
                    Dir::Right => dx > 1.0 && dy.abs() < 1.0,
                    Dir::Up => dy < -1.0,
                    Dir::Down => dy > 1.0,
                }
            })
            .min_by(|a, b| {
                let d = |s: &Station| (s.port[0] - fx).powi(2) + (s.port[1] - fy).powi(2) * 4.0;
                d(a).total_cmp(&d(b))
            });
        match best {
            Some(s) => Selection::Cell(g.group, s.index),
            None if dir == Dir::Up => Selection::Center,
            None => Selection::Cell(g.group, index),
        }
    }
}

/// The first row to show so that `index` is in view.
pub fn scroll_to(g: &GroupLayout, index: usize) -> usize {
    let row = index / g.cols.max(1);
    if row < g.first_row {
        row
    } else if row >= g.first_row + g.rows_shown {
        row + 1 - g.rows_shown
    } else {
        g.first_row
    }
}

#[cfg(test)]
mod tests;
