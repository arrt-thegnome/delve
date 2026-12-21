//! A plate's chip legs (Silicon rig's legs and jump count): the page's
//! own links, drawn the way they go. Copper legs along the
//! plate's bottom for its children, magenta legs on its outer edge for its
//! jumps (the left edge; the right edge for a cell beside the centre,
//! whose mark and trace are on its left: the mock-up's "right for a cell
//! on the left side" put them under that cell's mark here), up to `MOST`
//! legs, each group with its count in a small box. No legs when
//! the count is 0. The counts are also words on the plate ("3 below · 2
//! jumps"): on every plate in a window `WORDS_FROM` wide or more, on the
//! picked plate below that.
//!
//! Drawn where the look asks for them (`Look::legs`).

use crate::plex::Rect;

/// The most legs a group draws (its count box says the rest).
pub const MOST: usize = 5;
/// From this window width (logical px), every plate has its count words.
pub const WORDS_FROM: f32 = 2400.0;

/// A count box's height (a 12 px bold number, 1 px of room and an edge).
pub const BOX_H: f32 = 16.0;
/// A child leg: 3 wide, 6 long, 3 apart.
const CHILD_LEG: (f32, f32) = (3.0, 6.0);
/// A jump leg: 5 long out from the edge, 3 thick, 3 apart.
const JUMP_LEG: (f32, f32) = (5.0, 3.0);
const GAP: f32 = 3.0;

/// A count in its box: where the box's top is, where it starts (its left
/// edge, or its right edge when `right`), and the number.
#[derive(Debug, Clone, PartialEq)]
pub struct CountBox {
    pub x: f32,
    pub y: f32,
    /// `x` is the box's right edge (it hangs off a plate's right corner).
    pub right: bool,
    pub words: String,
}

/// One plate's legs and count boxes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Legs {
    /// The children's legs, under the plate's bottom.
    pub children: Vec<Rect>,
    /// Their count, beside the legs.
    pub children_count: Option<CountBox>,
    /// The jumps' legs, on the plate's outer edge.
    pub jumps: Vec<Rect>,
    /// Their count, under the plate's corner on that edge.
    pub jumps_count: Option<CountBox>,
}

/// The legs for `plate` with `children` and `jumps`; `right`: the jump
/// legs on the plate's right edge (a cell on the left side).
pub fn legs(plate: Rect, children: usize, jumps: usize, right: bool) -> Legs {
    let mut out = Legs::default();
    if children > 0 {
        // A row along the bottom, in the middle; the count after it,
        // across the plate's bottom edge (the mock-up's `.legs.down`).
        let n = children.min(MOST);
        let (w, h) = CHILD_LEG;
        let row = n as f32 * w + (n - 1) as f32 * GAP;
        let x0 = plate.x + (plate.w - row) / 2.0;
        out.children = (0..n).map(|i| Rect::new(x0 + i as f32 * (w + GAP), plate.bottom(), w, h)).collect();
        out.children_count = Some(CountBox { x: x0 + row + 4.0, y: plate.bottom() + h / 2.0 - BOX_H / 2.0, right: false, words: children.to_string() });
    }
    if jumps > 0 {
        // A column down the outer edge from near its top; the count
        // across that bottom corner (`.legs.jl`, `.jcount`).
        let n = jumps.min(MOST);
        let (w, h) = JUMP_LEG;
        let x = if right { plate.right() } else { plate.x - w };
        out.jumps = (0..n).map(|i| Rect::new(x, plate.y + 6.0 + i as f32 * (h + GAP), w, h)).collect();
        // Mostly on its own plate, so it reads as this plate's and not the
        // next one's below (5 px out, where the mock-up's 9 nearly met it).
        let y = plate.bottom() - BOX_H + 5.0;
        out.jumps_count = Some(if right { CountBox { x: plate.right() + 5.0, y, right: true, words: jumps.to_string() } } else { CountBox { x: plate.x - 5.0, y, right: false, words: jumps.to_string() } });
    }
    out
}

/// How far the foot words (8 px in from the plate's edge) move or stop
/// short to clear the jump count box across that bottom corner, with 3 px
/// between; `number_w`: the count's width. 0 with no jumps.
pub fn jump_box_inside(jumps: usize, number_w: f32) -> f32 {
    if jumps == 0 {
        return 0.0;
    }
    // The box is number_w + 8 wide and 5 px of it hangs outside the plate.
    (number_w + 8.0 - 5.0 - 8.0 + 3.0).max(0.0)
}

/// The count words ("3 below · 2 jumps"); None when both are 0.
pub fn count_words(children: usize, jumps: usize) -> Option<String> {
    let mut parts = Vec::new();
    if children > 0 {
        parts.push(format!("{children} below"));
    }
    if jumps > 0 {
        parts.push(format!("{jumps} jump{}", if jumps == 1 { "" } else { "s" }));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The kind line with the count words after it, when the whole line
/// `fits`; otherwise the kind line as it was, so the kind and "agent's"
/// are never cut for the counts (the legs' boxes still say them).
pub fn kind_line_with_counts(kind_line: &str, counts: Option<&str>, mut fits: impl FnMut(&str) -> bool) -> String {
    match counts {
        Some(c) => {
            let with = format!("{kind_line} · {c}");
            if fits(&with) { with } else { kind_line.to_string() }
        }
        None => kind_line.to_string(),
    }
}

/// Whether a plate shows its count words, in a window `window_w` wide
/// (logical px); `picked`: it's the selected plate.
pub fn words_shown(window_w: f32, picked: bool) -> bool {
    picked || window_w >= WORDS_FROM
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLATE: Rect = Rect { x: 100.0, y: 200.0, w: 140.0, h: 60.0 };

    /// Review, Nov 30 2026: on a 140 px plate the counts cut "agent's" to
    /// "agent…". The counts go on only when the whole line fits.
    #[test]
    fn the_counts_never_cut_the_kind_or_agents() {
        let fits = |n: usize| move |s: &str| s.chars().count() <= n;
        assert_eq!(kind_line_with_counts("answered · agent's", Some("12 below · 10 jumps"), fits(24)), "answered · agent's", "too long: the kind line whole, no counts");
        assert_eq!(kind_line_with_counts("claim", Some("3 below · 2 jumps"), fits(40)), "claim · 3 below · 2 jumps", "fits: the counts after the kind");
        assert_eq!(kind_line_with_counts("claim · agent's", None, fits(40)), "claim · agent's", "no links, no counts");
        // Review round 2: a compact picked plate puts kind, counts and the
        // link's words on one foot line; the counts go first, the label stays.
        let tail = " · for · documented";
        let foot = |n: usize| move |s: &str| format!("{s}{tail}").chars().count() <= n;
        assert_eq!(kind_line_with_counts("work", Some("2 jumps"), foot(28)), "work", "\"work · 2 jumps · for · documented\" won't fit: no counts");
        assert_eq!(kind_line_with_counts("work", Some("2 jumps"), foot(40)), "work · 2 jumps", "it fits: the counts stay");
    }

    /// Review, Nov 30 2026: the jump count box cut the foot words ("agent:
    /// documented"). The foot line starts (left) or stops (right) 3 px clear
    /// of the box, for one-, two- and three-digit counts.
    #[test]
    fn the_foot_words_clear_the_jump_count_box() {
        for (jumps, number_w) in [(2, 7.5), (12, 15.0), (120, 22.5)] {
            let box_w = number_w + 8.0;
            let inside = jump_box_inside(jumps, number_w);
            let left = legs(PLATE, 0, jumps, false).jumps_count.unwrap();
            assert!(PLATE.x + 8.0 + inside >= left.x + box_w + 3.0 - 0.01, "left, {jumps}");
            let right = legs(PLATE, 0, jumps, true).jumps_count.unwrap();
            assert!(PLATE.right() - 8.0 - inside <= right.x - box_w - 3.0 + 0.01, "right, {jumps}");
        }
        assert_eq!(jump_box_inside(0, 7.5), 0.0, "no jumps, no box, the foot as before");
    }

    /// the user's rule: up to 5 legs, the count in its box says the rest.
    #[test]
    fn seven_children_draw_five_legs_and_the_count_7() {
        let l = legs(PLATE, 7, 0, false);
        assert_eq!(l.children.len(), 5);
        assert_eq!(l.children_count.as_ref().map(|c| c.words.as_str()), Some("7"));
        // Under the plate's bottom, in its middle third.
        for leg in &l.children {
            assert!(leg.y >= PLATE.bottom() - 0.5 && leg.y < PLATE.bottom() + 2.0, "{leg:?}");
            assert!(leg.x > PLATE.x + PLATE.w / 3.0 && leg.right() < PLATE.right() - PLATE.w / 3.0, "{leg:?}");
        }
        assert!(l.children_count.unwrap().x > l.children.last().unwrap().right(), "the box after the legs");
    }

    #[test]
    fn a_plate_with_no_jumps_draws_no_jump_legs() {
        let l = legs(PLATE, 3, 0, false);
        assert!(l.jumps.is_empty() && l.jumps_count.is_none());
        assert_eq!(l.children.len(), 3);
        let none = legs(PLATE, 0, 0, false);
        assert_eq!(none, Legs::default(), "no legs, no boxes");
    }

    /// Jumps: on the left edge, or the right edge for a cell on the left
    /// side; the count under that corner.
    #[test]
    fn jump_legs_go_on_the_outer_edge() {
        let l = legs(PLATE, 0, 2, false);
        assert_eq!(l.jumps.len(), 2);
        assert!(l.children.is_empty() && l.children_count.is_none());
        assert!(l.jumps.iter().all(|r| r.right() <= PLATE.x + 0.5 && r.x < PLATE.x), "left edge");
        let c = l.jumps_count.unwrap();
        assert_eq!(c.words, "2");
        assert!(c.y < PLATE.bottom() && c.y + BOX_H > PLATE.bottom() && c.x < PLATE.x && !c.right, "across the left bottom corner");
        let r = legs(PLATE, 0, 9, true);
        assert_eq!(r.jumps.len(), MOST);
        assert!(r.jumps.iter().all(|q| q.x >= PLATE.right() - 0.5), "right edge");
        assert_eq!(r.jumps_count.unwrap().words, "9");
    }

    #[test]
    fn the_count_words_say_both_and_none_when_both_are_0() {
        assert_eq!(count_words(3, 2).as_deref(), Some("3 below · 2 jumps"));
        assert_eq!(count_words(1, 1).as_deref(), Some("1 below · 1 jump"));
        assert_eq!(count_words(0, 2).as_deref(), Some("2 jumps"));
        assert_eq!(count_words(4, 0).as_deref(), Some("4 below"));
        assert_eq!(count_words(0, 0), None);
    }

    /// the user's rule: on every plate from 2400 px wide, on the picked plate
    /// only below that.
    #[test]
    fn count_words_show_on_every_plate_from_2400_and_the_picked_one_below() {
        assert!(words_shown(2560.0, false));
        assert!(words_shown(2548.0, false), "wide desktop window");
        assert!(words_shown(2400.0, false));
        assert!(!words_shown(1440.0, false));
        assert!(!words_shown(2399.0, false));
        assert!(words_shown(1440.0, true), "the picked plate");
        assert!(words_shown(560.0, true));
    }
}
