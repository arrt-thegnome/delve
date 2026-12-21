//! Page mode's layout (polish 5d, Dec 8 2026): Enter on the centre opens
//! the page in the map's place, in three columns. In the die's place, the
//! links column and the text column; the side panel stays where it is, its
//! heading one line (the title moves to the text column). With the side
//! panel on the left: side | links | text. The map isn't drawn, so nothing
//! of it is left in the layout to draw, hit or scroll.
//!
//! The text's rect is new: `Layout::notes` stays the side panel's notes
//! place (Properties, the chat and the panes use it as before).

use crate::plex::{Layout, Rect};

/// The links column's width (mock-up A: about 490 px in a 2548 px window,
/// every title whole on two lines), and the least it gets in a 1180 px
/// window.
pub const LINKS_W: f32 = 490.0;
pub const LINKS_MIN: f32 = 260.0;
/// What the text column keeps before the links column grows past
/// `LINKS_MIN`: its reading width and margins (the scene's `NOTES_MAX_W`,
/// 700, and `body_column`'s 48 a side).
pub const TEXT_READ: f32 = 796.0;
/// The side panel's heading in page mode: one line of words.
pub const PAGE_HEAD_H: f32 = 40.0;

/// Where page mode's two new columns sit (logical pixels).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PageColumns {
    pub links: Rect,
    pub text: Rect,
}

/// Lays page mode out over `layout` (a wide window's, the side panel in
/// it): the columns in the die's place, the map's parts emptied, the
/// heading one line and the notes' place grown by what it gave. The links
/// column takes what the text's reading width leaves, `LINKS_MIN` to
/// `LINKS_W`: the least in a 1180 px window, mock-up A's in a wide one.
pub fn page_columns(layout: &mut Layout) -> PageColumns {
    let die = layout.die;
    let links_w = (die.w - TEXT_READ).clamp(LINKS_MIN, LINKS_W).min(die.w);
    let links = Rect::new(die.x, die.y, links_w, die.h);
    let text = Rect::new(links.right(), die.y, (die.w - links_w).max(0.0), die.h);
    layout.hub = Rect::new(die.x, die.y, 0.0, 0.0);
    layout.groups.clear();
    layout.hidden.clear();
    layout.preview = None;
    layout.legend = None;
    if let Some(head) = layout.head.as_mut() {
        let h = PAGE_HEAD_H.min(head.h);
        let freed = head.h - h;
        head.h = h;
        layout.notes.y -= freed;
        layout.notes.h += freed;
    }
    PageColumns { links, text }
}

/// The links strip's height under 1180 px (polish 5e): one line of words.
pub const STRIP_H: f32 = 34.0;
/// The least the text keeps under the strip while a side pane has the
/// notes' place under it.
pub const TEXT_MIN: f32 = 120.0;

/// Lays page mode out in a window with no side panel under 1180 px wide
/// (polish 5e, mock-up A's "Other windows and sizes"): a one-line strip
/// of links (`links`) along the top of the map's place, the text under
/// it, down to What's running. `pane`: a side pane has the notes' place
/// (the least height it needs): it keeps the lower part, at least that
/// and about half, and the text the rest.
pub fn page_strip(layout: &mut Layout, pane: Option<f32>) -> PageColumns {
    let (w, top) = (layout.size.0, layout.die.y);
    let foot = layout.board.y.max(top);
    let links = Rect::new(0.0, top, w, STRIP_H.min(foot - top));
    let room = (foot - links.bottom()).max(0.0);
    let pane_h = pane.map_or(0.0, |least| (room * 0.5).max(least).min((room - TEXT_MIN).max(0.0)));
    let text = Rect::new(0.0, links.bottom(), w, room - pane_h);
    layout.die = Rect::new(0.0, top, w, foot - top);
    layout.notes = Rect::new(0.0, text.bottom(), w, pane_h);
    layout.hub = Rect::new(0.0, top, 0.0, 0.0);
    layout.groups.clear();
    layout.hidden.clear();
    layout.preview = None;
    layout.legend = None;
    PageColumns { links, text }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plex::{layout_with_opts, Counts, LayoutOpts, SidePlacement, SIDE_FROM};

    fn wide(w: f32, placement: SidePlacement) -> Layout {
        let counts = Counts { parents: 1, children: 3, siblings: 4, ..Counts::default() };
        layout_with_opts(w, 1400.0, counts, 300.0, [0; 4], 200.0, LayoutOpts { side_placement: placement, ..LayoutOpts::default() })
    }

    #[test]
    fn links_then_text_in_the_dies_place() {
        for w in [SIDE_FROM, 1440.0, 2560.0] {
            let mut layout = wide(w, SidePlacement::Right);
            let (die, side) = (layout.die, layout.side.expect("a side panel"));
            let cols = page_columns(&mut layout);
            assert_eq!(cols.links.x, die.x);
            assert_eq!(cols.text.x, cols.links.right());
            assert_eq!(cols.text.right(), die.right());
            assert!(cols.text.right() <= side.x, "the side panel keeps its place");
            assert!(cols.links.w >= LINKS_MIN && cols.links.w <= LINKS_W);
            assert!(layout.groups.is_empty() && layout.hub.w == 0.0 && layout.preview.is_none());
        }
        assert_eq!(page_columns(&mut wide(2560.0, SidePlacement::Right)).links.w, LINKS_W, "mock-up A's at 2560");
        assert_eq!(page_columns(&mut wide(SIDE_FROM, SidePlacement::Right)).links.w, LINKS_MIN, "the least at 1180");
    }

    /// Between the two, the links column takes only what the text's
    /// reading width and margins leave.
    #[test]
    fn the_text_keeps_its_reading_width_first() {
        for w in [SIDE_FROM, 1300.0, 1440.0, 1600.0, 1700.0, 1920.0, 2560.0] {
            let mut layout = wide(w, SidePlacement::Right);
            let die = layout.die;
            let cols = page_columns(&mut layout);
            assert!(cols.text.w + 0.01 >= TEXT_READ.min(die.w - LINKS_MIN), "{w}: links {}, text {}", cols.links.w, cols.text.w);
        }
    }

    #[test]
    fn the_side_panel_on_the_left_comes_first() {
        let mut layout = wide(2560.0, SidePlacement::Left);
        let side = layout.side.expect("a side panel");
        let cols = page_columns(&mut layout);
        assert!(side.right() <= cols.links.x && cols.links.right() <= cols.text.x);
    }

    #[test]
    fn the_heading_is_one_line_and_the_notes_place_takes_the_rest() {
        let mut layout = wide(2560.0, SidePlacement::Right);
        let (head, notes) = (layout.head.unwrap(), layout.notes);
        page_columns(&mut layout);
        let now = layout.head.unwrap();
        assert_eq!(now.h, PAGE_HEAD_H);
        assert_eq!(layout.notes.y, now.bottom());
        assert_eq!(layout.notes.bottom(), notes.bottom());
        assert!(now.h < head.h);
    }

    #[test]
    fn under_1180_a_strip_then_the_text_down_to_whats_running() {
        let counts = Counts { parents: 1, children: 3, siblings: 4, ..Counts::default() };
        for (w, h) in [(1179.0, 800.0), (800.0, 600.0), (560.0, 480.0)] {
            let mut layout = layout_with_opts(w, h, counts, 300.0, [0; 4], 200.0, LayoutOpts::default());
            let (top, board) = (layout.top, layout.board);
            let cols = page_strip(&mut layout, None);
            assert_eq!((cols.links.x, cols.links.y, cols.links.w, cols.links.h), (0.0, top.bottom(), w, STRIP_H));
            assert_eq!((cols.text.y, cols.text.bottom(), cols.text.w), (cols.links.bottom(), board.y, w));
            assert_eq!(layout.notes.h, 0.0, "no notes place under the text");
            assert!(layout.groups.is_empty() && layout.hub.w == 0.0);
            // A pane keeps the lower part, the text at least TEXT_MIN.
            let mut layout = layout_with_opts(w, h, counts, 300.0, [0; 4], 200.0, LayoutOpts::default());
            let cols = page_strip(&mut layout, Some(240.0));
            assert_eq!((layout.notes.y, layout.notes.bottom()), (cols.text.bottom(), board.y));
            assert!(cols.text.h >= TEXT_MIN - 0.5 && layout.notes.h > 0.0, "{w}x{h}: {:?} {:?}", cols.text, layout.notes);
        }
    }
}
