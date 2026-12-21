use super::wiring::near_segment;
use super::*;

#[test]
fn every_card_has_a_way_home_along_the_buses() {
    let mut stanced = counts(2, 3, 9, 4);
    stanced.for_ = 3;
    stanced.against = 2;
    for (w, h) in sizes() {
        for c in [counts(2, 3, 14, 4), counts(7, 10, 4, 9), counts(1, 1, 1, 1), stanced] {
            let l = layout(w, h, c, 300.0, [0; 4], 220.0, false);
            for g in &l.groups {
                for st in &g.stations {
                    let way = l.way_home(g.group, st.port);
                    assert!(way.len() >= 2, "{w}x{h} {:?} {}: no way home", g.group, st.index);
                    assert_eq!(way[0], st.port);
                    let end = *way.last().unwrap();
                    let near = |a: f32, b: f32| (a - b).abs() < 1.5;
                    let hub = l.hub;
                    let on_edge = (near(end[1], hub.y) || near(end[1], hub.bottom()) || near(end[0], hub.x) || near(end[0], hub.right())) && end[0] >= hub.x - 1.5 && end[0] <= hub.right() + 1.5 && end[1] >= hub.y - 1.5 && end[1] <= hub.bottom() + 1.5;
                    assert!(on_edge, "{w}x{h} {:?}: ends at {end:?}, not on the hub {hub:?}", g.group);
                    // Never longer than going round the die's edge.
                    let length: f32 = way.windows(2).map(|p| ((p[0][0] - p[1][0]).powi(2) + (p[0][1] - p[1][1]).powi(2)).sqrt()).sum();
                    assert!(length < w + h, "{length}");
                }
            }
        }
    }
    // Off every bus: no way.
    let l = layout(1440.0, 900.0, counts(1, 1, 1, 1), 300.0, [0; 4], 220.0, false);
    assert!(l.way_home(Group::Children, [-50.0, -50.0]).is_empty());
}

#[test]
fn pulses_flow_from_the_parents_through_the_page_to_the_rest() {
    let mut stanced = counts(2, 3, 9, 4);
    stanced.for_ = 3;
    stanced.against = 2;
    let length = |way: &[[f32; 2]]| way.windows(2).map(|p| ((p[0][0] - p[1][0]).powi(2) + (p[0][1] - p[1][1]).powi(2)).sqrt()).sum::<f32>();
    for (w, h) in sizes() {
        for c in [counts(2, 3, 14, 4), counts(7, 10, 4, 9), counts(1, 1, 1, 1), stanced] {
            let l = layout(w, h, c, 300.0, [0; 4], 220.0, false);
            for g in &l.groups {
                let home = |p: [f32; 2]| length(&l.way_home(g.group, p));
                let ports: Vec<[f32; 2]> = g.stations.iter().map(|st| st.port).collect();
                let flow = l.flow(g.group, &ports, true).unwrap_or_else(|| panic!("{w}x{h} {:?}: no flow", g.group));
                let inward = g.group == Group::Parents;
                // With the parents' train still, the siblings' runs their whole bus.
                if g.group == Group::Siblings {
                    let alone = l.flow(g.group, &ports, false).unwrap();
                    for path in g.branches.iter().flat_map(|b| &b.paths) {
                        for s in path.windows(2) {
                            let m = [(s[0][0] + s[1][0]) / 2.0, (s[0][1] + s[1][1]) / 2.0];
                            assert!(alone.lines.iter().any(|(line, _)| line.windows(2).any(|q| near_segment(m, q[0], q[1]))), "{w}x{h}: siblings alone miss {s:?}");
                        }
                    }
                }
                for (line, phase) in &flow.lines {
                    // Each step away from the page (toward it for the parents).
                    for p in line.windows(2) {
                        let (a, b) = (home(p[0]), home(p[1]));
                        assert!(if inward { b < a } else { b > a }, "{w}x{h} {:?}: {:?} ({a}) to {:?} ({b})", g.group, p[0], p[1]);
                    }
                    // The dashes carry on from where the train came from.
                    let want = if inward { -home(line[0]) } else { home(line[0]) };
                    assert!((phase - want).abs() < 1.0, "{w}x{h} {:?}: phase {phase}, want {want}", g.group);
                }
                // Every bus of the side carries a pulse: its own, or the
                // parents' where the siblings' bus runs along theirs.
                let parents = l.flow(Group::Parents, &[], true).map(|f| f.lines).unwrap_or_default();
                let on = |lines: &[(Vec<[f32; 2]>, f32)], m: [f32; 2]| lines.iter().any(|(line, _)| line.windows(2).any(|q| near_segment(m, q[0], q[1])));
                for path in g.branches.iter().flat_map(|b| &b.paths) {
                    for s in path.windows(2) {
                        let m = [(s[0][0] + s[1][0]) / 2.0, (s[0][1] + s[1][1]) / 2.0];
                        let shared = g.group == Group::Siblings && on(&parents, m);
                        assert!(on(&flow.lines, m) != shared, "{w}x{h} {:?}: {s:?} has no pulse, or two trains", g.group);
                    }
                }
                for (port, d) in ports.iter().zip(&flow.ports) {
                    assert!((d.unwrap() - home(*port)).abs() < 1.0, "{w}x{h} {:?}: port {port:?}", g.group);
                }
            }
        }
    }
}

#[test]
fn a_trace_is_hit_for_its_own_card_and_a_far_point_for_none() {
    for (w, h) in sizes() {
        let l = layout(w, h, counts(2, 3, 6, 4), 300.0, [0; 4], 220.0, false);
        for g in &l.groups {
            for st in &g.stations {
                let mid = [(st.port[0] + st.pin[0]) / 2.0, (st.port[1] + st.pin[1]) / 2.0];
                assert_eq!(l.hit_trace(mid[0], mid[1]), Some(Selection::Cell(g.group, st.index)), "{w}x{h} {:?} {}", g.group, st.index);
            }
        }
        assert_eq!(l.hit_trace(-100.0, -100.0), None);
    }
}

fn counts(parents: usize, jumps: usize, children: usize, siblings: usize) -> Counts {
    Counts { parents, jumps, children, siblings, ..Counts::default() }
}

fn tall(mut c: Counts, kid_h: f32) -> Counts {
    c.kid_h = kid_h;
    c
}

fn plate_heights(l: &Layout) -> Vec<f32> {
    l.group(Group::Children).map(|g| g.stations.iter().map(|s| s.plate.h).collect()).unwrap_or_default()
}

#[test]
fn one_row_with_room_grows_and_many_children_dont() {
    // the user's page: 9 children, one row at 2560 wide.
    let few = layout(2560.0, 1400.0, tall(counts(1, 2, 9, 3), 170.0), 400.0, [0; 4], 220.0, false);
    let g = few.group(Group::Children).unwrap();
    assert_eq!(g.rows(), 1, "9 fit on one row at 2560");
    assert!(plate_heights(&few).iter().all(|h| *h == 170.0), "{:?}", plate_heights(&few));
    // Only as much as asked for, never past the cap.
    let capped = layout(2560.0, 1400.0, tall(counts(1, 2, 3, 3), 900.0), 400.0, [0; 4], 220.0, false);
    assert!(plate_heights(&capped).iter().all(|h| *h == (PLATE_H * GROW_MAX).floor()), "{:?}", plate_heights(&capped));
    // The bus and ports stay where they were.
    let plain = layout(2560.0, 1400.0, counts(1, 2, 9, 3), 400.0, [0; 4], 220.0, false);
    let ports = |l: &Layout| l.group(Group::Children).unwrap().stations.iter().map(|s| (s.port, s.mark)).collect::<Vec<_>>();
    assert_eq!(ports(&few), ports(&plain));
    assert!(plate_heights(&plain).iter().all(|h| *h == PLATE_H));
    // Two rows, or scrolling: today's layout exactly.
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0)] {
        let many = layout(w, h, tall(counts(1, 2, 30, 3), 170.0), 400.0, [0; 4], 220.0, false);
        assert_eq!(many, layout(w, h, counts(1, 2, 30, 3), 400.0, [0; 4], 220.0, false), "{w}x{h}");
        assert!(plate_heights(&many).iter().all(|h| *h == PLATE_H));
    }
    // A short wide window (the user's screen split top and bottom): they grow
    // only as far as leaves the scale bar its corner, never shrink.
    for (w, h) in [(2560.0, 700.0), (1440.0, 640.0), (1920.0, 760.0)] {
        let l = layout(w, h, tall(counts(1, 2, 4, 3), 300.0), 400.0, [0; 4], 220.0, false);
        for s in &l.group(Group::Children).unwrap().stations {
            assert!(s.plate.h >= PLATE_H, "{w}x{h}: {}", s.plate.h);
            assert!(s.plate.h == PLATE_H || s.plate.bottom() <= l.inner.bottom() - SCALE_ROOM + 0.5, "{w}x{h}: {:?} into the scale bar's corner", s.plate);
        }
    }
    // Compact dies never grow.
    let small = layout(560.0, 480.0, tall(counts(1, 1, 2, 0), 170.0), 300.0, [0; 4], 220.0, false);
    assert!(small.compact && plate_heights(&small).iter().all(|h| *h < PLATE_H));
}

#[test]
fn the_split_layout_is_unchanged() {
    let mut c = counts(1, 1, 8, 0);
    c.for_ = 3;
    c.against = 3;
    for (w, h) in sizes() {
        let before = layout(w, h, c, 400.0, [0; 4], 220.0, false);
        let after = layout(w, h, tall(c, 200.0), 400.0, [0; 4], 220.0, false);
        if before.group(Group::Children).is_some_and(|g| g.split) {
            assert_eq!(before.groups, after.groups, "{w}x{h}");
        }
    }
}

#[test]
fn the_preview_has_room_or_isnt_there_and_covers_nothing() {
    let mut stanced = counts(1, 2, 6, 4);
    stanced.for_ = 2;
    stanced.against = 2;
    for (w, h) in sizes() {
        for c in [counts(1, 2, 9, 3), tall(counts(1, 2, 4, 3), 200.0), counts(0, 0, 0, 0), counts(2, 3, 0, 4), counts(0, 1, 3, 0), counts(40, 40, 40, 40), stanced] {
            for key in [false, true] {
                let l = layout(w, h, c, 400.0, [0; 4], 220.0, key);
                let Some(p) = l.preview else { continue };
                assert!(p.h >= PREVIEW_MIN && p.h <= PREVIEW_MAX, "{w}x{h} {c:?}: {p:?}");
                assert!(l.side.is_some() && !l.compact, "{w}x{h}: only on a wide, full die");
                assert!(!p.overlaps(&l.hub), "{w}x{h} {c:?}: over the hub");
                for g in &l.groups {
                    for s in &g.stations {
                        assert!(!p.overlaps(&s.area()), "{w}x{h} {c:?}: over {:?} {}", g.group, s.index);
                    }
                    // Between the side columns: right of the jumps, left of the siblings.
                    let side = g.stations.iter().map(|s| s.area()).reduce(|a, b| a.union(&b));
                    if let (Group::Jumps | Group::Siblings, Some(col)) = (g.group, side) {
                        let clear = if g.group == Group::Jumps { p.x >= col.right() } else { p.right() <= col.x };
                        assert!(clear, "{w}x{h} {c:?}: in the {:?} column", g.group);
                    }
                }
                if let Some(legend) = l.legend {
                    assert!(!p.overlaps(&legend), "{w}x{h} {c:?}: over the key");
                }
                // The scale bar's room, and the panel under it.
                assert!(p.bottom() <= l.inner.bottom() - SCALE_ROOM + 0.5, "{w}x{h} {c:?}: over the scale bar");
                assert!(!p.overlaps(&l.panel));
            }
        }
    }
    // the user's screen with a few children: there. The smallest window: not.
    assert!(layout(2560.0, 1400.0, tall(counts(1, 2, 9, 3), 180.0), 400.0, [0; 4], 220.0, false).preview.is_some());
    assert!(layout(2560.0, 1400.0, counts(1, 2, 0, 3), 400.0, [0; 4], 220.0, false).preview.is_some());
    assert!(layout(560.0, 480.0, counts(1, 2, 3, 3), 400.0, [0; 4], 220.0, false).preview.is_none());
    assert!(layout(1100.0, 900.0, counts(1, 2, 3, 3), 400.0, [0; 4], 220.0, false).preview.is_none(), "narrow: the notes are under the die");
}

fn sizes() -> [(f32, f32); 9] {
    [(1440.0, 900.0), (1920.0, 1080.0), (720.0, 900.0), (1000.0, 640.0), (2560.0, 1400.0), (560.0, 800.0), (560.0, 480.0), (900.0, 480.0), (1280.0, 720.0)]
}

#[test]
fn nothing_overlaps_and_everything_stays_inside() {
    let mut stanced = counts(1, 2, 8, 6);
    stanced.for_ = 3;
    stanced.against = 3;
    for (w, h) in sizes() {
        for c in [counts(2, 3, 14, 4), counts(7, 10, 4, 9), counts(0, 0, 0, 0), counts(40, 40, 40, 40), counts(1, 0, 1, 0), stanced] {
            let l = layout(w, h, c, 300.0, [0; 4], 220.0, false);
            let mut rects: Vec<Rect> = vec![l.hub];
            rects.extend(l.legend);
            for g in &l.groups {
                for s in &g.stations {
                    rects.push(s.plate);
                    rects.push(s.mark);
                    for r in [s.plate, s.mark] {
                        assert!(r.x >= l.die.x - 0.5 && r.right() <= l.die.right() + 0.5 && r.y >= l.die.y - 0.5 && r.bottom() <= l.die.bottom() + 0.5, "{w}x{h} {c:?} {:?} {r:?} out of the die {:?}", g.group, l.die);
                    }
                }
            }
            for (i, a) in rects.iter().enumerate() {
                for b in &rects[i + 1..] {
                    assert!(!a.overlaps(b), "{w}x{h} {c:?}: {a:?} overlaps {b:?}");
                }
            }
            assert!(l.notes.h >= 60.0, "{w}x{h}: notes get room ({})", l.notes.h);
            assert!(l.hub.right() <= l.die.right() && l.hub.bottom() <= l.die.bottom(), "{w}x{h}: hub inside");
            // The panel along the bottom: nothing under it, and the die,
            // the side panel, the notes and the board end where it starts.
            assert_eq!(l.panel.bottom(), h.max(MIN_H), "{w}x{h}: the panel at the bottom");
            assert_eq!(l.panel.w, w.max(MIN_W), "{w}x{h}: the panel full width");
            for g in &l.groups {
                for s in &g.stations {
                    assert!(!s.plate.overlaps(&l.panel), "{w}x{h} {c:?}: a plate under the panel");
                }
            }
            let mut above = vec![l.die, l.notes, l.board];
            above.extend(l.side);
            for r in above {
                assert!(r.bottom() <= l.panel.y + 0.5, "{w}x{h}: {r:?} runs under the panel {:?}", l.panel);
            }
        }
    }
}

#[test]
fn every_neighbour_is_reachable_by_scrolling() {
    let c = counts(40, 40, 40, 40);
    let l = layout(1440.0, 900.0, c, 300.0, [0; 4], 220.0, false);
    for g in &l.groups {
        assert!(g.scrollable(), "{:?} has 40 and should scroll", g.group);
        let last = layout(1440.0, 900.0, c, 300.0, [usize::MAX; 4], 220.0, false);
        let shown: Vec<usize> = last.group(g.group).unwrap().cells.iter().map(|(i, _)| *i).collect();
        assert!(shown.contains(&39), "{:?} can reach its last", g.group);
    }
    let g = l.group(Group::Children).unwrap();
    let first = scroll_to(g, 39);
    let again = layout(1440.0, 900.0, c, 300.0, [0, 0, first, 0], 220.0, false);
    assert!(again.rect_of(Selection::Cell(Group::Children, 39)).is_some());
}

#[test]
fn arrows_move_around_the_die() {
    let l = layout(1440.0, 900.0, counts(2, 3, 14, 4), 300.0, [0; 4], 220.0, false);
    assert!(matches!(l.step(Selection::Center, Dir::Down), Selection::Cell(Group::Children, _)));
    assert!(matches!(l.step(Selection::Center, Dir::Up), Selection::Cell(Group::Parents, _)));
    assert!(matches!(l.step(Selection::Center, Dir::Left), Selection::Cell(Group::Jumps, _)));
    assert!(matches!(l.step(Selection::Center, Dir::Right), Selection::Cell(Group::Siblings, _)));
    // Up from the first row of children goes back to the centre.
    assert_eq!(l.step(Selection::Cell(Group::Children, 0), Dir::Up), Selection::Center);
    assert_eq!(l.step(Selection::Cell(Group::Children, 0), Dir::Right), Selection::Cell(Group::Children, 1));
    let cols = l.group(Group::Children).unwrap().cols;
    assert_eq!(l.step(Selection::Cell(Group::Children, 0), Dir::Down), Selection::Cell(Group::Children, cols));
    // The last cell can't go further right.
    assert_eq!(l.step(Selection::Cell(Group::Children, 13), Dir::Right), Selection::Cell(Group::Children, 13));
    assert_eq!(l.step(Selection::Cell(Group::Jumps, 0), Dir::Right), Selection::Center);
    assert_eq!(l.step(Selection::Cell(Group::Siblings, 0), Dir::Left), Selection::Center);
    // A side with nothing in it keeps the selection where it is.
    let bare = layout(1440.0, 900.0, counts(0, 0, 1, 0), 300.0, [0; 4], 220.0, false);
    assert_eq!(bare.step(Selection::Center, Dir::Up), Selection::Center);
}

#[test]
fn for_and_against_branch_and_arrows_follow_them() {
    let mut c = counts(1, 1, 8, 0);
    c.for_ = 3;
    c.against = 3;
    let l = layout(1440.0, 900.0, c, 400.0, [0; 4], 220.0, false);
    let g = l.group(Group::Children).unwrap();
    assert!(g.split, "fits as branches");
    let buses: Vec<Bus> = g.branches.iter().filter(|b| b.count > 0).map(|b| b.bus).collect();
    assert_eq!(buses, vec![Bus::For, Bus::Against, Bus::Plain]);
    let cx = l.hub.mid().0;
    for i in 0..3 {
        assert!(g.station(i).unwrap().port[0] < cx, "for on the left");
        assert!(g.station(5 + i).unwrap().port[0] > cx, "against on the right");
    }
    // For reads left to right in list order; right from the last For
    // crosses to the first Against.
    assert_eq!(l.step(Selection::Cell(Group::Children, 0), Dir::Right), Selection::Cell(Group::Children, 1));
    assert_eq!(l.step(Selection::Cell(Group::Children, 2), Dir::Right), Selection::Cell(Group::Children, 5));
    assert_eq!(l.step(Selection::Cell(Group::Children, 5), Dir::Up), Selection::Center);
    assert!(matches!(l.step(Selection::Cell(Group::Children, 0), Dir::Down), Selection::Cell(Group::Children, 3 | 4)));
    assert!(matches!(l.step(Selection::Cell(Group::Children, 3), Dir::Up), Selection::Cell(Group::Children, 0..=2 | 5..=7)));
    // Too many for one side: rows instead.
    let mut many = c;
    many.children = 20;
    many.for_ = 12;
    let l = layout(1440.0, 900.0, many, 400.0, [0; 4], 220.0, false);
    assert!(!l.group(Group::Children).unwrap().split);
}

#[test]
fn a_split_a_little_too_wide_tightens_instead_of_cutting_the_side_column() {
    // The question page the user looked at: 3 for, 2 against, 3 no stance,
    // 6 beside it. The side column showed 1 of 6.
    let mut c = counts(1, 2, 8, 6);
    c.for_ = 3;
    c.against = 2;
    let l = layout(1440.0, 900.0, c, 470.0, [0; 4], 220.0, false);
    assert!(l.group(Group::Children).unwrap().split, "still branches");
    let beside = l.group(Group::Siblings).unwrap();
    assert!(beside.rows_shown >= 4, "beside it shows {} of 6", beside.rows_shown);
}

#[test]
fn clicks_find_cells() {
    let l = layout(1440.0, 900.0, counts(2, 3, 14, 4), 300.0, [0; 4], 220.0, false);
    let (x, y) = l.hub.mid();
    assert_eq!(l.hit(x, y), Some(Selection::Center));
    let (_, r) = l.group(Group::Children).unwrap().cells[5];
    assert_eq!(l.hit(r.x + 3.0, r.y + 3.0), Some(Selection::Cell(Group::Children, 5)));
    assert_eq!(l.group_at(r.x + 3.0, r.y + 3.0), Some(Group::Children));
    assert_eq!(l.hit(1.0, 1.0), None);
}

#[test]
fn small_windows_are_compact_and_say_what_they_hide() {
    let l = layout(560.0, 480.0, counts(1, 1, 8, 6), 400.0, [0; 4], 220.0, false);
    assert!(l.compact);
    assert!(l.side.is_none());
    assert!(l.hidden.iter().any(|(g, n)| *g == Group::Siblings && *n == 6));
    assert!(l.group(Group::Children).is_some_and(|g| !g.cells.is_empty()));
    let wide = layout(1440.0, 900.0, counts(1, 1, 8, 6), 400.0, [0; 4], 220.0, false);
    assert!(!wide.compact && wide.side.is_some() && wide.hidden.is_empty());
}

/// The machine panel's three heights, at their thresholds, and what
/// moves with it.
#[test]
fn the_panel_is_as_tall_as_the_window_allows() {
    for (h, size, panel_h) in [(719.0, PanelSize::Strip, 50.0), (720.0, PanelSize::Medium, 120.0), (1099.0, PanelSize::Medium, 120.0), (1100.0, PanelSize::Full, 200.0)] {
        assert_eq!(PanelSize::of(h), size, "{h}");
        for w in [2560.0, 1440.0, 1100.0, 560.0] {
            let l = layout(w, h, counts(1, 2, 8, 6), 400.0, [0; 4], 220.0, false);
            assert_eq!(l.panel, Rect::new(0.0, h - panel_h, w, panel_h), "{w}x{h}");
            // The die ends on it; so does the side panel (its board
            // whole), or the narrow board.
            if let Some(side) = l.side {
                assert_eq!(l.die.bottom(), l.panel.y, "{w}x{h}");
                assert_eq!(side.bottom(), l.panel.y, "{w}x{h}");
                assert!(l.board.y >= side.y && l.board.bottom() == l.panel.y, "{w}x{h}: the board whole");
            } else {
                assert_eq!(l.board.bottom(), l.panel.y, "{w}x{h}");
            }
        }
    }
    // the user's laptop size: the medium panel.
    assert_eq!(layout(1440.0, 900.0, counts(1, 2, 8, 6), 400.0, [0; 4], 220.0, false).panel.h, 120.0);
}

#[test]
fn the_chat_in_a_short_window_gets_its_room_and_the_die_its_hub() {
    let c = counts(1, 2, 8, 6);
    let l = layout_with(560.0, 480.0, c, 400.0, [0; 4], 220.0, false, CHAT_MIN);
    assert!(l.notes.h >= CHAT_MIN, "the chat gets {}", l.notes.h);
    assert!(l.groups.is_empty(), "no cut rows: the hub alone");
    assert_eq!(l.hidden, [(Group::Parents, 1), (Group::Jumps, 2), (Group::Children, 8), (Group::Siblings, 6)]);
    assert!(l.hub.y >= l.die.y && l.hub.bottom() + 22.0 <= l.die.bottom() + 0.5, "the hub and its line fit the die: {:?} in {:?}", l.hub, l.die);
    assert!(l.hub.h >= 48.0);
    // Taller narrow windows keep the map with the chat open.
    let tall = layout_with(560.0, 900.0, c, 400.0, [0; 4], 220.0, false, CHAT_MIN);
    assert!(tall.group(Group::Children).is_some_and(|g| !g.cells.is_empty()) && tall.notes.h >= CHAT_MIN);
    // And without the chat, 560 × 480 is as before.
    assert!(layout(560.0, 480.0, c, 400.0, [0; 4], 220.0, false).group(Group::Children).is_some());
}

#[test]
fn layout_opts_default_is_bit_for_bit_identical() {
    let c = counts(2, 2, 6, 3);
    let opts = LayoutOpts::default();
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (1440.0, 700.0), (560.0, 480.0)] {
        assert_eq!(
            layout_with_opts(w, h, c, 400.0, [0; 4], 220.0, opts),
            layout(w, h, c, 400.0, [0; 4], 220.0, false),
            "layout default at {w}x{h}"
        );
        assert_eq!(
            layout_with_opts(w, h, c, 400.0, [0; 4], 220.0, LayoutOpts { notes_min: CHAT_MIN, show_legend: true, ..opts }),
            layout_with(w, h, c, 400.0, [0; 4], 220.0, true, CHAT_MIN),
            "layout_with default at {w}x{h}"
        );
        assert_eq!(
            layout_map_with_opts(w, h, c, 400.0, [0; 4], opts),
            layout_map(w, h, c, 400.0, [0; 4], false),
            "layout_map default at {w}x{h}"
        );
    }
}

#[test]
fn layout_opts_side_left_and_hidden() {
    let c = counts(1, 2, 6, 3);
    let left = layout_with_opts(
        1440.0,
        900.0,
        c,
        400.0,
        [0; 4],
        220.0,
        LayoutOpts { side_placement: SidePlacement::Left, side_pane_width: 460.0, ..LayoutOpts::default() },
    );
    let side = left.side.expect("left side pane present at wide width");
    assert_eq!(side.x, 0.0);
    assert_eq!(side.w, 460.0);
    assert_eq!(left.die.x, 460.0);
    assert_eq!(left.die.right(), 1440.0);

    let hidden = layout_with_opts(
        1440.0,
        900.0,
        c,
        400.0,
        [0; 4],
        220.0,
        LayoutOpts { side_placement: SidePlacement::Hidden, ..LayoutOpts::default() },
    );
    assert!(hidden.side.is_none());
    assert!(hidden.head.is_none());
    assert!(hidden.desk.is_none());
    assert_eq!(hidden.notes.h, 0.0);
    assert_eq!(hidden.board.h, 0.0);
    assert_eq!(hidden.die.x, 0.0);
    assert_eq!(hidden.die.w, 1440.0);
}

#[test]
fn layout_opts_chrome_and_board_modes() {
    let c = counts(1, 1, 6, 2);
    let base = layout_with_opts(1440.0, 900.0, c, 400.0, [0; 4], 220.0, LayoutOpts::default());

    let no_bar = layout_with_opts(1440.0, 900.0, c, 400.0, [0; 4], 220.0, LayoutOpts { show_key_bar: false, ..LayoutOpts::default() });
    assert_eq!(no_bar.panel.h, 0.0);
    assert_eq!(no_bar.die.h, base.die.h + base.panel.h);
    assert_eq!(no_bar.side.unwrap().h, base.side.unwrap().h + base.panel.h);

    let no_top = layout_with_opts(1440.0, 900.0, c, 400.0, [0; 4], 220.0, LayoutOpts { show_top_bar: false, ..LayoutOpts::default() });
    assert_eq!(no_top.top.h, 0.0);
    assert_eq!(no_top.die.y, 0.0);
    assert_eq!(no_top.side.unwrap().y, 0.0);

    let hidden_board = layout_with_opts(1440.0, 900.0, c, 400.0, [0; 4], 220.0, LayoutOpts { board_mode: BoardMode::Hidden, ..LayoutOpts::default() });
    assert_eq!(hidden_board.board.h, 0.0);
    assert_eq!(hidden_board.desk.unwrap().bottom(), hidden_board.side.unwrap().bottom());
    assert!(hidden_board.notes.h > base.notes.h);

    let folded_board = layout_with_opts(1440.0, 900.0, c, 400.0, [0; 4], 220.0, LayoutOpts { board_mode: BoardMode::Folded, ..LayoutOpts::default() });
    assert_eq!(folded_board.board.h, BOARD_FOLD_H);
    assert!(folded_board.notes.h > base.notes.h);
}

#[test]
fn layout_opts_card_density_scales_without_overlap() {
    let c = counts(2, 2, 10, 2);
    let compact = layout_with_opts(2560.0, 1400.0, c, 400.0, [0; 4], 220.0, LayoutOpts { card_density: CardDensity::Compact, ..LayoutOpts::default() });
    let normal = layout_with_opts(2560.0, 1400.0, c, 400.0, [0; 4], 220.0, LayoutOpts { card_density: CardDensity::Normal, ..LayoutOpts::default() });
    let roomy = layout_with_opts(2560.0, 1400.0, c, 400.0, [0; 4], 220.0, LayoutOpts { card_density: CardDensity::Roomy, ..LayoutOpts::default() });

    let kid_plate = |l: &Layout| l.group(Group::Children).unwrap().stations[0].plate;
    assert!(kid_plate(&compact).w < kid_plate(&normal).w && kid_plate(&compact).h < kid_plate(&normal).h);
    assert!(kid_plate(&roomy).w > kid_plate(&normal).w && kid_plate(&roomy).h > kid_plate(&normal).h);

    for (label, l) in [("compact", &compact), ("normal", &normal), ("roomy", &roomy)] {
        let mut rects = vec![l.hub];
        for g in &l.groups {
            for s in &g.stations {
                let area = s.area();
                assert!(
                    area.x >= l.die.x - 1.0 && area.right() <= l.die.right() + 1.0 && area.y >= l.die.y - 1.0 && area.bottom() <= l.die.bottom() + 1.0,
                    "{label}: station {:?} outside die {:?}",
                    area,
                    l.die
                );
                rects.push(area);
            }
        }
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                assert!(!rects[i].overlaps(&rects[j]), "{label}: overlap between {:?} and {:?}", rects[i], rects[j]);
            }
        }
    }
}
