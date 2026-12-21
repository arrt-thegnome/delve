//! The Default look's action icons: the bare stroked glyphs before a row's
//! words in the right-click menu and the command palette (no badge, so
//! they never read as a page kind's port badge). Each takes the row's ink.
//!
//! Drawn on a 24-unit grid centred in the icon's square (common outline
//! icon shapes), with round caps like the kind badges (`default_icons.rs`),
//! 1.25 px at 18 px.
//!
//! Most shapes are redrawn from Lucide's icon paths (https://lucide.dev),
//! ISC License: Copyright (c) for portions of Lucide are held by Cole Bemis
//! 2013-2022 as part of Feather (MIT). All other copyright (c) for Lucide
//! are held by Lucide Contributors 2022. Permission to use, copy, modify,
//! and/or distribute this software for any purpose with or without fee is
//! hereby granted, provided that the above copyright notice and this
//! permission notice appear in all copies. The full notice, with its
//! warranty disclaimer, is in `THIRD-PARTY-NOTICES.md` at the repository
//! root.

use std::f32::consts::PI;

use super::default_icons::{funnel, house};
use super::Ctx;
use crate::gpu::{self, Cap, Quad, Stroke};
use crate::plex::Rect;
use crate::theme::Rgb;

#[cfg(test)]
#[path = "default_action_icons_tests.rs"]
mod tests;

/// The icon's square in a menu or palette row.
pub const MENU_ICON_SIDE: f32 = 18.0;
/// The room the icon column takes before the words: the icon and a 10 px gap.
pub const ICON_ROOM: f32 = MENU_ICON_SIDE + 10.0;

/// One icon per action that has a common symbol.
/// None is a kind badge's shape (`KindIcon`), and no two actions share one
/// (an action and its own menu row do).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionIcon {
    /// A broken chain: Unlink (menu), and Del with a card chosen.
    Unlink,
    /// A hooked arrow, down and left (like Enter): Go there.
    Go,
    /// A price tag: Set label, label.
    Tag,
    /// Two sheets: Copy title, copy.
    Copy,
    /// Three sliders: Edit properties.
    Sliders,
    /// A box with a lid: Archive…, and Del on the hub.
    Archive,
    Power,
    /// A window with a smaller one over its corner: page window.
    Window,
    /// A circle half filled: dark/light.
    SunMoon,
    /// An A with an arrow up: reading size up.
    TextUp,
    /// An A with an arrow down: reading size down.
    TextDown,
    /// A clock with a turning arrow: runs.
    History,
    Gear,
    /// A heartbeat line: health.
    Pulse,
    /// A magnifier: find.
    Search,
    /// A tray: review.
    Inbox,
    /// The top bar's lens funnel.
    Funnel,
    /// A robot's head: agent.
    Bot,
    /// A T: rename.
    Rename,
    /// A pencil: write.
    Pencil,
    /// A plus: add.
    Plus,
    /// An arrow back over a curve: undo.
    Undo,
    Left,
    Right,
    Up,
    Down,
    /// The Home house (`home_icon`).
    Home,
    /// A push pin: pin / unpin page.
    Pin,
    /// An arrow out of a box: open link.
    ExtLink,
}

impl ActionIcon {
    pub const ALL: [ActionIcon; 29] = [
        ActionIcon::Unlink,
        ActionIcon::Go,
        ActionIcon::Tag,
        ActionIcon::Copy,
        ActionIcon::Sliders,
        ActionIcon::Archive,
        ActionIcon::Power,
        ActionIcon::Window,
        ActionIcon::SunMoon,
        ActionIcon::TextUp,
        ActionIcon::TextDown,
        ActionIcon::History,
        ActionIcon::Gear,
        ActionIcon::Pulse,
        ActionIcon::Search,
        ActionIcon::Inbox,
        ActionIcon::Funnel,
        ActionIcon::Bot,
        ActionIcon::Rename,
        ActionIcon::Pencil,
        ActionIcon::Plus,
        ActionIcon::Undo,
        ActionIcon::Left,
        ActionIcon::Right,
        ActionIcon::Up,
        ActionIcon::Down,
        ActionIcon::Home,
        ActionIcon::Pin,
        ActionIcon::ExtLink,
    ];
}

/// Points round a circle at (cx, cy), radius `r`, from `a0` to `a1`
/// degrees (0 is right, 90 down), in grid units.
fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Vec<[f32; 2]> {
    let n = ((a1 - a0).abs() / 15.0).ceil().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f32 / n as f32) * PI / 180.0;
            [cx + r * a.cos(), cy + r * a.sin()]
        })
        .collect()
}

/// A closed rounded box from (x0, y0) to (x1, y1), corners `rad`.
fn rounded_box(x0: f32, y0: f32, x1: f32, y1: f32, rad: f32) -> Vec<[f32; 2]> {
    let mut p = arc(x1 - rad, y0 + rad, rad, -90.0, 0.0);
    p.extend(arc(x1 - rad, y1 - rad, rad, 0.0, 90.0));
    p.extend(arc(x0 + rad, y1 - rad, rad, 90.0, 180.0));
    p.extend(arc(x0 + rad, y0 + rad, rad, 180.0, 270.0));
    p.push(p[0]);
    p
}

fn join(parts: &[&[[f32; 2]]]) -> Vec<[f32; 2]> {
    parts.iter().flat_map(|p| p.iter().copied()).collect()
}

/// `icon` in `ink`, centred in `r` (an 18 px square in the menus).
pub fn action_icon(c: &Ctx, r: Rect, icon: ActionIcon, ink: Rgb) -> Vec<Quad> {
    let s = c.s;
    let side = r.w.min(r.h);
    if side < 6.0 {
        return Vec::new();
    }
    let (cx, cy) = r.mid();
    let u = side / 24.0;
    // 1.25 px at 18 px: wider, the smooth-edged strokes read heavier than
    // the row's words.
    let sw = (1.25 * side / 18.0 * s).max(1.0);
    let stroke = Stroke::new(sw).cap(Cap::Round);
    let at = |ux: f32, uy: f32| [(cx + (ux - 12.0) * u) * s, (cy + (uy - 12.0) * u) * s];
    let mut q: Vec<Quad> = Vec::new();
    let line = |q: &mut Vec<Quad>, pts: &[[f32; 2]]| {
        let mapped: Vec<[f32; 2]> = pts.iter().map(|p| at(p[0], p[1])).collect();
        q.extend(gpu::polyline(&mapped, stroke, ink, 1.0));
    };
    let ring = |q: &mut Vec<Quad>, ux: f32, uy: f32, radius: f32| {
        let [x, y] = at(ux, uy);
        q.push(Quad::ring(x, y, 2.0 * radius * u * s, sw, ink, 1.0));
    };

    match icon {
        ActionIcon::Unlink => {
            line(&mut q, &join(&[&[[18.84, 12.25]], &arc(17.0, 7.0, 5.0, 45.0, -135.0), &[[11.77, 5.18]]]));
            line(&mut q, &join(&[&[[5.17, 11.75]], &arc(7.0, 17.0, 5.0, 225.0, 45.0), &[[12.25, 18.83]]]));
            for (a, b) in [([8.0, 2.0], [8.0, 5.0]), ([2.0, 8.0], [5.0, 8.0]), ([16.0, 19.0], [16.0, 22.0]), ([19.0, 16.0], [22.0, 16.0])] {
                line(&mut q, &[a, b]);
            }
        }
        ActionIcon::Go => {
            line(&mut q, &[[9.0, 10.0], [4.0, 15.0], [9.0, 20.0]]);
            line(&mut q, &join(&[&[[20.0, 4.0]], &arc(16.0, 11.0, 4.0, 0.0, 90.0), &[[4.0, 15.0]]]));
        }
        ActionIcon::Tag => {
            line(
                &mut q,
                &[[11.2, 2.0], [4.0, 2.0], [2.6, 2.6], [2.0, 4.0], [2.0, 11.2], [2.6, 12.6], [11.3, 21.3], [13.0, 22.0], [14.7, 21.3], [21.3, 14.7], [22.0, 13.0], [21.3, 11.3], [12.6, 2.6], [11.2, 2.0]],
            );
            let [x, y] = at(7.5, 7.5);
            q.push(Quad::circle(x, y, (2.6 * u * s).max(2.0), ink, 1.0));
        }
        ActionIcon::Copy => {
            line(&mut q, &rounded_box(8.0, 8.0, 22.0, 22.0, 2.0));
            line(&mut q, &join(&[&arc(4.0, 14.0, 2.0, 90.0, 180.0), &arc(4.0, 4.0, 2.0, 180.0, 270.0), &arc(14.0, 4.0, 2.0, 270.0, 360.0)]));
        }
        ActionIcon::Sliders => {
            for (a, b) in [
                ([21.0, 4.0], [14.0, 4.0]),
                ([10.0, 4.0], [3.0, 4.0]),
                ([21.0, 12.0], [12.0, 12.0]),
                ([8.0, 12.0], [3.0, 12.0]),
                ([21.0, 20.0], [16.0, 20.0]),
                ([12.0, 20.0], [3.0, 20.0]),
                ([14.0, 2.0], [14.0, 6.0]),
                ([8.0, 10.0], [8.0, 14.0]),
                ([16.0, 18.0], [16.0, 22.0]),
            ] {
                line(&mut q, &[a, b]);
            }
        }
        ActionIcon::Archive => {
            line(&mut q, &rounded_box(2.0, 3.0, 22.0, 8.0, 1.0));
            line(&mut q, &join(&[&[[4.0, 8.0]], &arc(6.0, 19.0, 2.0, 180.0, 90.0), &arc(18.0, 19.0, 2.0, 90.0, 0.0), &[[20.0, 8.0]]]));
            line(&mut q, &[[10.0, 12.0], [14.0, 12.0]]);
        }
        ActionIcon::Power => {
            line(&mut q, &[[12.0, 2.0], [12.0, 12.0]]);
            line(&mut q, &arc(12.0, 13.0, 9.0, -45.0, 225.0));
        }
        ActionIcon::Window => {
            line(&mut q, &join(&[&[[21.0, 9.0]], &arc(19.0, 6.0, 2.0, 0.0, -90.0), &arc(4.0, 6.0, 2.0, -90.0, -180.0), &arc(4.0, 16.0, 2.0, 180.0, 90.0), &[[8.0, 18.0]]]));
            line(&mut q, &rounded_box(12.0, 13.0, 22.0, 20.0, 2.0));
        }
        ActionIcon::SunMoon => {
            ring(&mut q, 12.0, 12.0, 9.0);
            let [x, y] = at(12.0, 12.0);
            let d = 18.0 * u * s;
            q.push(Quad::circle(x, y, d, ink, 1.0).clipped(x, y - d / 2.0, d / 2.0, d));
        }
        ActionIcon::TextUp | ActionIcon::TextDown => {
            line(&mut q, &[[3.5, 13.0], [9.5, 13.0]]);
            line(&mut q, &[[2.0, 16.0], [6.5, 7.0], [11.0, 16.0]]);
            line(&mut q, &[[18.0, 7.0], [18.0, 16.0]]);
            if icon == ActionIcon::TextUp {
                line(&mut q, &[[14.0, 11.0], [18.0, 7.0], [22.0, 11.0]]);
            } else {
                line(&mut q, &[[14.0, 12.0], [18.0, 16.0], [22.0, 12.0]]);
            }
        }
        ActionIcon::History => {
            line(&mut q, &join(&[&arc(12.0, 12.0, 9.0, 180.0, -135.0), &[[3.0, 8.0]]]));
            line(&mut q, &[[3.0, 3.0], [3.0, 8.0], [8.0, 8.0]]);
            line(&mut q, &[[12.0, 7.0], [12.0, 12.0], [16.0, 14.0]]);
        }
        ActionIcon::Gear => {
            let mut teeth = Vec::new();
            for k in 0..8 {
                let a = k as f32 * 45.0;
                for (da, rad) in [(-22.5, 7.2), (-11.0, 7.2), (-7.0, 9.6), (7.0, 9.6), (11.0, 7.2)] {
                    let t = (a + da) * PI / 180.0;
                    teeth.push([12.0 + rad * t.cos(), 12.0 + rad * t.sin()]);
                }
            }
            teeth.push(teeth[0]);
            line(&mut q, &teeth);
            ring(&mut q, 12.0, 12.0, 3.0);
        }
        ActionIcon::Pulse => line(&mut q, &[[22.0, 12.0], [18.0, 12.0], [15.0, 21.0], [9.0, 3.0], [6.0, 12.0], [2.0, 12.0]]),
        ActionIcon::Search => {
            ring(&mut q, 11.0, 11.0, 8.0);
            line(&mut q, &[[21.0, 21.0], [16.7, 16.7]]);
        }
        ActionIcon::Inbox => {
            line(&mut q, &[[22.0, 12.0], [16.0, 12.0], [14.0, 15.0], [10.0, 15.0], [8.0, 12.0], [2.0, 12.0]]);
            line(&mut q, &join(&[&[[5.5, 5.1], [2.0, 12.0]], &arc(4.0, 18.0, 2.0, 180.0, 90.0), &arc(20.0, 18.0, 2.0, 90.0, 0.0), &[[22.0, 12.0], [18.5, 5.1], [16.8, 4.0], [7.2, 4.0], [5.5, 5.1]]]));
        }
        ActionIcon::Funnel => {
            // The lens funnel spans 13.6 of its units: 15 px of an 18 px square.
            let fu = side * 0.0613;
            q.extend(funnel(c, cx, cy - 0.2 * fu, fu, sw, ink));
        }
        ActionIcon::Bot => {
            line(&mut q, &[[12.0, 8.0], [12.0, 4.0], [8.0, 4.0]]);
            line(&mut q, &rounded_box(4.0, 8.0, 20.0, 20.0, 2.0));
            for (a, b) in [([2.0, 14.0], [4.0, 14.0]), ([20.0, 14.0], [22.0, 14.0]), ([15.0, 13.0], [15.0, 15.0]), ([9.0, 13.0], [9.0, 15.0])] {
                line(&mut q, &[a, b]);
            }
        }
        ActionIcon::Rename => {
            line(&mut q, &[[4.0, 7.0], [4.0, 4.0], [20.0, 4.0], [20.0, 7.0]]);
            line(&mut q, &[[9.0, 20.0], [15.0, 20.0]]);
            line(&mut q, &[[12.0, 4.0], [12.0, 20.0]]);
        }
        ActionIcon::Pencil => {
            line(
                &mut q,
                &join(&[&[[21.17, 6.81], [7.83, 20.16], [7.0, 20.66], [2.65, 21.98], [2.02, 21.36], [3.34, 17.0], [3.84, 16.17], [17.19, 2.83]], &arc(19.18, 4.82, 2.82, -135.0, 45.0)]),
            );
            line(&mut q, &[[15.0, 5.0], [19.0, 9.0]]);
        }
        ActionIcon::Plus => {
            line(&mut q, &[[5.0, 12.0], [19.0, 12.0]]);
            line(&mut q, &[[12.0, 5.0], [12.0, 19.0]]);
        }
        ActionIcon::Undo => {
            line(&mut q, &[[9.0, 14.0], [4.0, 9.0], [9.0, 4.0]]);
            line(&mut q, &join(&[&[[4.0, 9.0]], &arc(14.5, 14.5, 5.5, -90.0, 90.0), &[[11.0, 20.0]]]));
        }
        ActionIcon::Left => {
            line(&mut q, &[[12.0, 19.0], [5.0, 12.0], [12.0, 5.0]]);
            line(&mut q, &[[19.0, 12.0], [5.0, 12.0]]);
        }
        ActionIcon::Right => {
            line(&mut q, &[[5.0, 12.0], [19.0, 12.0]]);
            line(&mut q, &[[12.0, 5.0], [19.0, 12.0], [12.0, 19.0]]);
        }
        ActionIcon::Up => {
            line(&mut q, &[[5.0, 12.0], [12.0, 5.0], [19.0, 12.0]]);
            line(&mut q, &[[12.0, 19.0], [12.0, 5.0]]);
        }
        ActionIcon::Down => {
            line(&mut q, &[[12.0, 5.0], [12.0, 19.0]]);
            line(&mut q, &[[19.0, 12.0], [12.0, 19.0], [5.0, 12.0]]);
        }
        ActionIcon::Home => q.extend(house(c, r, ink, sw, sw)),
        ActionIcon::Pin => {
            line(&mut q, &[[12.0, 17.0], [12.0, 22.0]]);
            line(
                &mut q,
                &[
                    [9.0, 7.0],
                    [9.0, 10.8],
                    [7.9, 12.6],
                    [6.1, 13.5],
                    [5.0, 15.2],
                    [5.0, 17.0],
                    [19.0, 17.0],
                    [19.0, 15.2],
                    [17.9, 13.5],
                    [16.1, 12.6],
                    [15.0, 10.8],
                    [15.0, 7.0],
                    [16.0, 6.0],
                    [17.4, 5.4],
                    [18.0, 4.0],
                    [17.4, 2.6],
                    [16.0, 2.0],
                    [8.0, 2.0],
                    [6.6, 2.6],
                    [6.0, 4.0],
                    [6.6, 5.4],
                    [8.0, 6.0],
                    [9.0, 7.0],
                ],
            );
        }
        ActionIcon::ExtLink => {
            line(&mut q, &[[15.0, 3.0], [21.0, 3.0], [21.0, 9.0]]);
            line(&mut q, &[[10.0, 14.0], [21.0, 3.0]]);
            line(&mut q, &join(&[&[[18.0, 13.0]], &arc(16.0, 19.0, 2.0, 0.0, 90.0), &arc(5.0, 19.0, 2.0, 90.0, 180.0), &arc(5.0, 8.0, 2.0, 180.0, 270.0), &[[11.0, 6.0]]]));
        }
    }
    q
}
