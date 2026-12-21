//! Which die a window gets, the empty die every layout starts from, and the
//! compact die for small windows. The full die is `full_die.rs`.

use super::full_die::{children, full_die};
use super::{clamp_first, finish, group, station, Branch, Bus, CardDensity, Counts, Facing, Group, Layout, Rect, Sizes, COMPACT, FULL};

/// The die inside `room`. Returns the layout (only its die parts filled
/// in) and the height the die needs when `shrink` (narrow windows, where
/// the notes take the rest).
pub(super) fn die_layout_with(room: Rect, counts: Counts, hub_w: f32, scroll: [usize; 4], key: bool, shrink: bool, density: CardDensity) -> (Layout, f32) {
    // Full size needs room for the parents' band, the hub and a row of children.
    // Its top starts under the trail's names in the top margin (their boxes
    // end 48 below the die's edge with three frames, and a question card's
    // pin reaches 11 above its top; a parent's title ran
    // through them at 36).
    let full = FULL.scaled(density);
    let full_inner = Rect::new(room.x + 32.0, room.y + 62.0, room.w - 64.0, room.h - 72.0);
    let needs = if counts.parents > 0 { full.reach(full.parent.1) + 20.0 } else { 10.0 } + full.hub_h + 36.0 + if counts.children > 0 { full.reach(full.plate.1) } else { 0.0 };
    let compact = full_inner.w < 520.0 || full_inner.h < needs;
    // The preview only where the die keeps its height (wide windows; a
    // narrow one has the notes right under it).
    let mut out = if compact { compact_die(room, counts, hub_w, scroll, density) } else { full_die(full_inner, counts, hub_w, scroll, key, !shrink, density) };
    let bottom = out.groups.iter().flat_map(|g| g.stations.iter().map(|s| s.plate.bottom())).fold(out.hub.bottom(), f32::max);
    let bottom = out.legend.map(|l| l.bottom()).unwrap_or(0.0).max(bottom);
    // With no children, what's hidden is said on a line under the hub.
    let bottom = if out.group(Group::Children).is_none() && !out.hidden.is_empty() { bottom.max(out.hub.bottom() + 22.0) } else { bottom };
    // Full size keeps room under the cells for the trail's frames and the
    // scale bar (3 frames in 21, the bar 14 more, its label 7 above).
    let used = if shrink { bottom - room.y + if compact { 10.0 } else { 46.0 } } else { room.h };
    out.die = Rect::new(room.x, room.y, room.w, room.h);
    out.compact = compact;
    (out, used.min(room.h))
}

pub(super) fn empty(inner: Rect, hub: Rect) -> Layout {
    Layout {
        size: (0.0, 0.0),
        top: Rect::default(),
        die: Rect::default(),
        inner,
        hub,
        groups: Vec::new(),
        side: None,
        head: None,
        desk: None,
        notes: Rect::default(),
        board: Rect::default(),
        panel: Rect::default(),
        legend: None,
        compact: false,
        hidden: Vec::new(),
        preview: None,
        hub_lines: 1,
        pane_out: false,
    }
}

/// Small dies: parents and jumps share one band above a full-width hub,
/// children in rows below, one line of words per cell, siblings hidden.
fn compact_die(room: Rect, counts: Counts, hub_w: f32, scroll: [usize; 4], density: CardDensity) -> Layout {
    let z = COMPACT.scaled(density);
    let inner = Rect::new(room.x + 14.0, room.y + 12.0, room.w - 28.0, room.h - 18.0);
    let hw = hub_w.clamp(z.hub_w.0.min(inner.w), z.hub_w.1).min(inner.w);
    let cx = inner.x + inner.w / 2.0;
    let band = counts.parents > 0 || counts.jumps > 0;
    let pbus = inner.y + z.reach(z.parent.1);
    let hub_y = if band { pbus + 12.0 } else { inner.y + 4.0 };
    // Short dies: the hub gives up height so a row of children still fits.
    let below = if counts.children > 0 { 24.0 + z.reach(z.plate.1) } else { 0.0 };
    // Too short even for that (the chat open in a short window): the hub
    // alone, and every side said in words under it.
    if inner.bottom() - hub_y - below < 60.0 {
        let hub = Rect::new(cx - hw / 2.0, inner.y + 4.0, hw, (inner.h - 4.0 - 24.0).clamp(48.0, z.hub_h));
        let mut out = empty(inner, hub);
        let all = [(Group::Parents, counts.parents), (Group::Jumps, counts.jumps), (Group::Children, counts.children), (Group::Siblings, counts.siblings)];
        out.hidden = all.into_iter().filter(|(_, n)| *n > 0).collect();
        return out;
    }
    let hub_h = (inner.bottom() - hub_y - below).clamp(60.0, z.hub_h);
    let hub = Rect::new(cx - hw / 2.0, hub_y, hw, hub_h);
    let mut out = empty(inner, hub);
    let step = z.parent.0 + 14.0;
    let half = z.parent.0 / 2.0;
    // Parents to the right of the trunk, jumps to the left of their own drop.
    if counts.parents > 0 {
        let room_right = inner.right() - cx - 12.0;
        let fit = (((room_right + 14.0) / step).floor() as usize).max(1);
        let cols = fit.min(counts.parents);
        let first = clamp_first(scroll[0], counts.parents.div_ceil(cols), 1);
        let mut g = group(Group::Parents, counts.parents, cols, 1, first);
        let start = if counts.jumps > 0 { cx + 12.0 + half } else { cx };
        for (i, index) in (first * cols..(first * cols + cols).min(counts.parents)).enumerate() {
            let x = (start + i as f32 * step).min(inner.right() - half);
            g.stations.push(station(index, [x, pbus], Facing::Above, z.parent, &z));
        }
        let right = g.stations.iter().map(|s| s.port[0]).fold(cx, f32::max);
        let paths = vec![vec![[cx, pbus], [cx, hub.y]], vec![[cx, pbus], [right, pbus]]];
        g.branches.push(Branch { bus: Bus::Parents, count: counts.parents, paths, badge: [cx - 12.0, pbus + 2.0], badge_left: true });
        out.groups.push(finish(g));
    }
    if counts.jumps > 0 {
        let drop = cx - 44.0;
        let room_left = drop - 12.0 - inner.x;
        let fit = ((room_left + 14.0) / step).floor() as usize;
        if fit == 0 {
            out.hidden.push((Group::Jumps, counts.jumps));
        } else {
            let cols = fit.min(counts.jumps);
            let first = clamp_first(scroll[1], counts.jumps.div_ceil(cols), 1);
            let mut g = group(Group::Jumps, counts.jumps, cols, 1, first);
            for (i, index) in (first * cols..(first * cols + cols).min(counts.jumps)).enumerate() {
                let x = (drop - 12.0 - half - i as f32 * step).max(inner.x + half);
                g.stations.push(station(index, [x, pbus], Facing::Above, z.side, &z));
            }
            let left = g.stations.iter().map(|s| s.port[0]).fold(drop, f32::min);
            let paths = vec![vec![[left, pbus], [drop, pbus], [drop, hub.y]]];
            g.branches.push(Branch { bus: Bus::Jumps, count: counts.jumps, paths, badge: [left - 10.0, pbus + 2.0], badge_left: true });
            out.groups.push(finish(g));
        }
    }
    if counts.siblings > 0 {
        out.hidden.push((Group::Siblings, counts.siblings));
    }
    if counts.children > 0 {
        let cbus = hub.bottom() + 24.0;
        // Rows only: For and Against are words on each cell here.
        let mut plain = counts;
        plain.for_ = 0;
        plain.against = 0;
        let cols = (((inner.w + 14.0) / (z.plate.0 + 14.0)).floor() as usize).max(1);
        let pw = ((inner.w - (cols - 1) as f32 * 14.0) / cols as f32).min(220.0);
        let z = Sizes { plate: (pw, z.plate.1), step: pw + 14.0, ..z };
        out.groups.push(children(inner, inner, hub, cbus, plain, scroll[2], &z, 0.0));
    }
    out
}
