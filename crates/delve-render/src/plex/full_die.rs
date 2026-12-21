//! The full die: the parents' bus, the jumps and the pages beside it in
//! their columns, the preview, the key, and the children under the hub
//! (on For and Against branches, or in rows).

use super::die::empty;
use super::{centred, clamp_first, finish, group, station, Branch, Bus, CardDensity, Counts, Facing, Group, GroupLayout, Layout, Rect, Sizes, FULL, GROW_MAX, HUB_LINE, HUB_LINES, LEGEND, PREVIEW_MAX, PREVIEW_MIN, SCALE_ROOM};

pub(super) fn full_die(inner: Rect, counts: Counts, hub_w: f32, scroll: [usize; 4], key: bool, preview: bool, density: CardDensity) -> Layout {
    // Side cells (jumps, beside it) widen with the die, so wide windows
    // show more of their names (they cut off too soon).
    let full = FULL.scaled(density);
    let side_max = if density == CardDensity::Normal { 240.0 } else { (240.0 * density.scale()).round() };
    let side_w = (inner.w * 0.15).clamp(full.side.0, side_max);
    let z = Sizes { side: (side_w, full.side.1), ..full };
    let side_col = z.side.0 + 6.0 + z.mark + z.trace + 16.0;
    let show_jumps = counts.jumps > 0 && inner.w >= side_col + z.hub_w.0 + 20.0;
    let show_siblings = counts.siblings > 0 && counts.parents > 0 && inner.w >= 2.0 * side_col + z.hub_w.0 + 20.0;
    let mid_left = if show_jumps { inner.x + side_col } else { inner.x };
    let mid_right = if show_siblings { inner.right() - side_col } else { inner.right() };
    let mid = Rect::new(mid_left, inner.y, mid_right - mid_left, inner.h);
    let hw = hub_w.clamp(z.hub_w.0, z.hub_w.1).min(mid.w);
    let pbus = inner.y + z.reach(z.parent.1);
    let hub_y = if counts.parents > 0 { pbus + 20.0 } else { inner.y + 10.0 };
    // Centred on the die when the side columns leave room (so For and
    // Against get the same room each side), else between them.
    let hub_x = (inner.x + (inner.w - hw) / 2.0).clamp(mid.x, (mid.right() - hw).max(mid.x));
    // A long title: the hub grows a line at a time to hold it whole, when
    // the die still has room for the parents, the hub and a row of children.
    // As many of the lines it wants as fit (the rest cut, with a tooltip).
    let below = 36.0 + if counts.children > 0 { z.reach(z.plate.1) } else { 0.0 };
    let spare = (inner.bottom() - hub_y - z.hub_h - below).max(0.0);
    let extra = counts.hub_lines.clamp(2, HUB_LINES).saturating_sub(2).min((spare / HUB_LINE).floor() as usize);
    let (hub_h, lines) = (z.hub_h + extra as f32 * HUB_LINE, 2 + extra);
    let hub = Rect::new(hub_x, hub_y, hw, hub_h);
    let (cx, cy) = hub.mid();
    let mut out = empty(inner, hub);
    out.hub_lines = lines;
    let cbus = hub.bottom() + 36.0;

    // Parents: one row above the hub.
    if counts.parents > 0 {
        let one = counts.parents == 1;
        // Clear of the jumps' column on the left (it reaches up this far);
        // the siblings' column starts below the parents' bus.
        let band = Rect::new(mid.x, inner.y, inner.right() - mid.x, inner.h);
        let plate = if one { ((band.w * 0.5).min(336.0), z.parent.1) } else { z.parent };
        let step = plate.0 + 16.0;
        let cols = (((band.w + 16.0) / step).floor() as usize).clamp(1, 4).min(counts.parents);
        let first = clamp_first(scroll[0], counts.parents.div_ceil(cols), 1);
        let mut g = group(Group::Parents, counts.parents, cols, 1, first);
        let shown: Vec<usize> = (first * cols..(first * cols + cols).min(counts.parents)).collect();
        let xs = centred(shown.len(), cx, step, plate.0 / 2.0, band.x, band.right());
        for (i, x) in shown.iter().zip(xs) {
            g.stations.push(station(*i, [x, pbus], Facing::Above, plate, &z));
        }
        let left = g.stations.iter().map(|s| s.port[0]).fold(cx, f32::min);
        let right = g.stations.iter().map(|s| s.port[0]).fold(cx, f32::max);
        let mut paths = vec![vec![[cx, pbus], [cx, hub.y]]];
        if right > left {
            paths.push(vec![[left, pbus], [right, pbus]]);
        }
        let badge = if one { [cx - 14.0, pbus + 11.0] } else { [left - 12.0, pbus + 11.0] };
        g.branches.push(Branch { bus: Bus::Parents, count: counts.parents, paths, badge, badge_left: true });
        out.groups.push(finish(g));
    }

    // Children first: the side columns reach down past them when they leave
    // the column's side clear. Rows keep clear of the side columns (so
    // those run the die's height); For and Against use the whole width.
    let rows_left = if show_jumps { inner.x + side_col } else { inner.x };
    let rows_right = if show_siblings { inner.right() - side_col } else { inner.right() };
    let rows_room = Rect::new(rows_left, inner.y, rows_right - rows_left, inner.h);
    let kids = (counts.children > 0).then(|| children(inner, rows_room, hub, cbus, counts, scroll[2], &z, counts.kid_h));
    let kid_areas: Vec<Rect> = kids.iter().flat_map(|g| g.stations.iter().map(|s| s.area())).collect();
    let left_col = inner.x + side_col;
    let right_col = inner.right() - side_col;
    let jumps_bottom = if kid_areas.iter().all(|r| r.x >= left_col - 1.0) { inner.bottom() } else { cbus - 24.0 };
    let siblings_bottom = if kid_areas.iter().all(|r| r.right() <= right_col + 1.0) { inner.bottom() } else { cbus - 24.0 };

    // The key: top left, when nothing else is there (or asked for).
    let legend = Rect::new(inner.x, inner.y, LEGEND.0, LEGEND.1);
    // Clear of every cell, and of the jumps' bus (it runs up the left to
    // the hub's side): the key only shows where it hides nothing.
    let room = legend.inset(-12.0);
    let clear_of_parents = out.groups.iter().all(|g| g.stations.iter().all(|s| !s.area().overlaps(&room))) && !hub.overlaps(&room) && kid_areas.iter().all(|r| !r.overlaps(&room)) && !show_jumps;
    let band_bottom = jumps_bottom;
    let jumps_rows = |top: f32| (((band_bottom - top) / z.side_row).floor() as usize).max(1);
    let below_key = legend.bottom() + 34.0;
    let jumps_fit_below = !show_jumps || jumps_rows(below_key) >= counts.jumps.min(2) && below_key + z.side_row <= band_bottom;
    let legend_on = key || (clear_of_parents && jumps_fit_below && inner.w >= 760.0);
    if legend_on {
        out.legend = Some(legend);
    }

    // Jumps: a column on the left, on its own bus into the hub's left side.
    if show_jumps {
        let band_top = if legend_on && !key { below_key } else { inner.y + 34.0 };
        let fit = jumps_rows(band_top);
        let rows = counts.jumps.min(fit);
        let first = clamp_first(scroll[1], counts.jumps, rows);
        let mut g = group(Group::Jumps, counts.jumps, 1, rows, first);
        let grid_h = rows as f32 * z.side_row;
        let top = (cy - grid_h / 2.0).clamp(band_top, (band_bottom - grid_h).max(band_top));
        let bus_x = inner.x + z.side.0 + z.gap + z.mark + z.trace;
        for (row, index) in (first..first + rows).enumerate() {
            let port = [bus_x, top + row as f32 * z.side_row + 4.0 + z.mark / 2.0];
            g.stations.push(station(index, port, Facing::Left, z.side, &z));
        }
        let (y0, y1) = (g.stations.first().map(|s| s.port[1]).unwrap_or(cy), g.stations.last().map(|s| s.port[1]).unwrap_or(cy));
        let joint = cy.clamp(hub.y + 12.0, hub.bottom() - 12.0);
        let (lo, hi) = (y0.min(joint), y1.max(joint));
        let paths = vec![vec![[bus_x, lo], [bus_x, hi]], vec![[bus_x, joint], [hub.x, joint]]];
        g.branches.push(Branch { bus: Bus::Jumps, count: counts.jumps, paths, badge: [bus_x + 6.0, top - 6.0], badge_left: true });
        out.groups.push(finish(g));
    }

    // Beside it (siblings): a column on the right, on a bus off the parents'.
    if show_siblings {
        let band_top = pbus + 34.0;
        let band_bottom = siblings_bottom;
        let fit = (((band_bottom - band_top) / z.side_row).floor() as usize).max(1);
        let rows = counts.siblings.min(fit);
        let first = clamp_first(scroll[3], counts.siblings, rows);
        let mut g = group(Group::Siblings, counts.siblings, 1, rows, first);
        let grid_h = rows as f32 * z.side_row;
        let top = (cy - grid_h / 2.0).clamp(band_top, (band_bottom - grid_h).max(band_top));
        let bus_x = inner.right() - z.side.0 - z.gap - z.mark - z.trace;
        for (row, index) in (first..first + rows).enumerate() {
            let port = [bus_x, top + row as f32 * z.side_row + 4.0 + z.mark / 2.0];
            g.stations.push(station(index, port, Facing::Right, z.side, &z));
        }
        let last = g.stations.last().map(|s| s.port[1]).unwrap_or(cy);
        let corner = 24.0;
        let path = vec![[cx, pbus], [bus_x - corner, pbus], [bus_x, pbus + corner], [bus_x, last]];
        g.branches.push(Branch { bus: Bus::Beside, count: counts.siblings, paths: vec![path], badge: [bus_x - corner - 6.0, pbus - 6.0], badge_left: true });
        out.groups.push(finish(g));
    }

    // Children: For and Against branches, No stance under them; or rows.
    out.groups.extend(kids);

    // The preview: under the lowest cell between the side columns (or
    // under the hub), above the scale bar, at most PREVIEW_MAX tall and a
    // reading width wide, centred under the hub where it can be.
    if preview {
        let mid_cells = out.groups.iter().filter(|g| g.group == Group::Children).flat_map(|g| g.stations.iter().map(|s| s.plate.bottom()));
        let mut top = mid_cells.fold(hub.bottom(), f32::max) + 28.0;
        let (left, right) = (rows_left + 16.0, rows_right - 16.0);
        let w = (right - left).min(760.0);
        let x = (cx - w / 2.0).clamp(left, (right - w).max(left));
        let bottom = inner.bottom() - SCALE_ROOM;
        // Clear of the key (top left) when it's on and in the way.
        if let Some(key) = out.legend {
            if Rect::new(x, top, w, (bottom - top).max(1.0)).overlaps(&key.inset(-12.0)) {
                top = top.max(key.bottom() + 24.0);
            }
        }
        let h = (bottom - top).min(PREVIEW_MAX);
        if h >= PREVIEW_MIN && w >= 280.0 {
            out.preview = Some(Rect::new(x, top, w, h));
        }
    }
    out
}

/// `rows_room`: where children in rows go (each side of the split too,
/// when a tighter step keeps it there; else that side uses `inner`).
/// `grow`: how tall the plates would like to be; they grow (up to
/// `GROW_MAX` times as tall) only in one row that isn't scrolled, with room
/// under it.
#[allow(clippy::too_many_arguments)] // The layout's parts, plus the height asked for.
pub(super) fn children(inner: Rect, rows_room: Rect, hub: Rect, cbus: f32, counts: Counts, scroll: usize, z: &Sizes, grow: f32) -> GroupLayout {
    let cx = hub.mid().0;
    let total = counts.children;
    let half = z.plate.0 / 2.0;
    let reach = z.reach(z.plate.1);
    let (f, a) = (counts.for_.min(total), counts.against.min(total - counts.for_.min(total)));
    let n = total - f - a;
    // Split: For to the left of the trunk, Against to the right, one row;
    // No stance on a row under them.
    let gap = 24.0;
    // Kept clear of the side columns when a slightly tighter step does it
    // (so a split a few pixels too wide doesn't cut a column to one row);
    // otherwise across the whole width at the full step.
    // Each side (For, Against, the No stance row) on its own, as (step,
    // plate width, kept clear of the column): `k` cells in `near` (clear of
    // the side column) at the full size, a tighter step, or plates a little
    // narrower; else full size in `far` (across the column); else none.
    let side = |near: f32, far: f32, k: usize| -> Option<(f32, f32, bool)> {
        let (step, pw) = (z.step, z.plate.0);
        if k == 0 {
            return Some((step, pw, true));
        }
        let gaps = (k - 1) as f32;
        let tight = if k > 1 { step.min((near - pw) / gaps) } else { step };
        let narrow = ((near - gaps * 8.0) / k as f32).min(pw);
        if near >= pw && tight >= pw + 8.0 {
            Some((tight, pw, true))
        } else if narrow >= (pw * 0.82).floor() {
            Some((narrow + 8.0, narrow, true))
        } else if far >= pw + gaps * step {
            Some((step, pw, false))
        } else {
            None
        }
    };
    let for_side = side(cx - gap - rows_room.x, cx - gap - inner.x, f);
    let against_side = side(rows_room.right() - cx - gap, inner.right() - cx - gap, a);
    let plain_side = side(rows_room.w, inner.w, n);
    let split_fits = for_side.is_some() && against_side.is_some() && plain_side.is_some();
    let full = (z.step, z.plate.0, false);
    let ((for_step, for_w, _), (against_step, against_w, _), (plain_step, plain_w, plain_clear)) = (for_side.unwrap_or(full), against_side.unwrap_or(full), plain_side.unwrap_or(full));
    let room = if plain_clear { rows_room } else { inner };
    let cols = (((room.w + z.step - z.plate.0) / z.step).floor() as usize).max(1);
    let plain_bus = cbus + reach + 34.0;
    let rows_needed_bottom = if n > 0 { plain_bus + reach } else { cbus + reach };
    if (f > 0 || a > 0) && split_fits && rows_needed_bottom <= inner.bottom() {
        let mut g = group(Group::Children, total, cols, 1 + usize::from(n > 0), 0);
        g.split = true;
        let mut trunk_end = cbus - gap;
        let mut branches = Vec::new();
        for i in 0..f {
            let x = cx - gap - for_w / 2.0 - (f - 1 - i) as f32 * for_step;
            g.stations.push(station(i, [x, cbus], Facing::Below, (for_w, z.plate.1), z));
        }
        if f > 0 {
            let leftmost = cx - gap - for_w / 2.0 - (f - 1) as f32 * for_step;
            branches.push(Branch { bus: Bus::For, count: f, paths: vec![vec![[cx, cbus - gap], [cx - gap, cbus], [leftmost, cbus]]], badge: [cx - gap - 16.0, cbus - 6.0], badge_left: true });
        }
        for i in 0..a {
            let x = cx + gap + against_w / 2.0 + i as f32 * against_step;
            g.stations.push(station(f + n + i, [x, cbus], Facing::Below, (against_w, z.plate.1), z));
        }
        if a > 0 {
            let rightmost = cx + gap + against_w / 2.0 + (a - 1) as f32 * against_step;
            branches.push(Branch { bus: Bus::Against, count: a, paths: vec![vec![[cx, cbus - gap], [cx + gap, cbus], [rightmost, cbus]]], badge: [cx + gap + 16.0, cbus - 6.0], badge_left: false });
        }
        if n > 0 {
            let xs = centred(n, cx, plain_step, plain_w / 2.0, room.x, room.right());
            for (i, x) in xs.iter().enumerate() {
                g.stations.push(station(f + i, [*x, plain_bus], Facing::Below, (plain_w, z.plate.1), z));
            }
            let left = xs.first().copied().unwrap_or(cx).min(cx);
            let right = xs.last().copied().unwrap_or(cx).max(cx);
            trunk_end = plain_bus;
            branches.push(Branch { bus: Bus::Plain, count: n, paths: vec![vec![[left, plain_bus], [right, plain_bus]]], badge: [cx - 14.0, plain_bus - 6.0], badge_left: true });
        }
        // The trunk from the hub, shared by the branches.
        branches.insert(0, Branch { bus: if n > 0 { Bus::Plain } else if f > 0 { Bus::For } else { Bus::Against }, count: 0, paths: vec![vec![[cx, hub.bottom()], [cx, trunk_end]]], badge: [0.0, 0.0], badge_left: false });
        g.branches = branches;
        return finish(g);
    }
    // Rows: each on its bus, joined by a spine on the left.
    let inner = rows_room;
    let cols = (((inner.w + z.step - z.plate.0) / z.step).floor() as usize).max(1);
    let rows_fit = (((inner.bottom() - cbus - reach) / z.row).floor() as usize + 1).max(1);
    let rows = total.div_ceil(cols);
    let shown = rows.min(rows_fit);
    let first = clamp_first(scroll, rows, shown);
    let mut g = group(Group::Children, total, cols, shown, first);
    let per_row = cols.min(total);
    // One row, all of it shown: the plates may grow to show more of each
    // page, as far as the die has room (the same height for all).
    let plate = if rows == 1 && grow > z.plate.1 {
        // Clear of the scale bar's corner, as the preview is.
        let room = inner.bottom() - SCALE_ROOM - cbus - z.reach(0.0);
        (z.plate.0, grow.min(z.plate.1 * GROW_MAX).min(room).max(z.plate.1).floor())
    } else {
        z.plate
    };
    let grid_w = (per_row - 1) as f32 * z.step;
    let x0 = (cx - grid_w / 2.0).clamp(inner.x + half, (inner.right() - half - grid_w).max(inner.x + half));
    let spine = x0 - half - 6.0;
    let mut paths = Vec::new();
    let mut last_bus = cbus;
    for row in 0..shown {
        let bus = cbus + row as f32 * z.row;
        let mut right = x0;
        for col in 0..cols {
            let index = (first + row) * cols + col;
            if index >= total {
                break;
            }
            let x = x0 + col as f32 * z.step;
            right = x;
            g.stations.push(station(index, [x, bus], Facing::Below, plate, z));
        }
        let (l, r) = if row == 0 { (x0.min(cx), right.max(cx)) } else { (spine, right) };
        paths.push(vec![[l, bus], [r, bus]]);
        last_bus = bus;
    }
    paths.insert(0, vec![[cx, hub.bottom()], [cx, cbus]]);
    if shown > 1 {
        paths.push(vec![[spine, cbus], [spine, last_bus]]);
        paths[1][0][0] = paths[1][0][0].min(spine);
    }
    g.branches.push(Branch { bus: Bus::Children, count: total, paths, badge: [cx - 14.0, cbus - 6.0], badge_left: true });
    finish(g)
}
