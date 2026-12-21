//! The garden's placement on made-up grounds: each shoot joins a trace,
//! keeps clear of each kind of thing on the die, and is left out where it
//! can't fit. The scene's tests (`src/scene/garden_tests.rs`) check the
//! same on the real map.

use super::*;
use crate::theme::Palette;

/// A die like the Digital gardens sample's at 1440x900: the hub, a jumps
/// column on the left, six children under it, and their traces.
fn sample() -> Ground {
    let bounds = Rect::new(20.0, 80.0, 1000.0, 740.0);
    let hub = Rect::new(350.0, 238.0, 340.0, 124.0);
    let mut blocks = vec![hub];
    // Jumps, left.
    for y in [156.0, 252.0, 348.0] {
        blocks.push(Rect::new(32.0, y, 150.0, 84.0));
        blocks.push(Rect::new(186.0, y + 6.0, 26.0, 26.0));
    }
    // Children, two rows of three.
    for y in [444.0, 594.0] {
        for x in [300.0, 452.0, 604.0] {
            blocks.push(Rect::new(x, y, 136.0, 92.0));
            blocks.push(Rect::new(x + 55.0, y - 30.0, 26.0, 26.0));
        }
    }
    // The badges' words.
    blocks.push(Rect::new(448.0, 376.0, 70.0, 16.0));
    blocks.push(Rect::new(186.0, 134.0, 60.0, 16.0));
    let traces = vec![
        // Children: down from the hub, along, and down the left.
        vec![[520.0, 362.0], [520.0, 398.0], [293.0, 398.0], [293.0, 548.0], [672.0, 548.0]],
        vec![[520.0, 398.0], [672.0, 398.0], [672.0, 414.0]],
        // Jumps: the column's bus into the hub.
        vec![[228.0, 172.0], [228.0, 364.0]],
        vec![[228.0, 300.0], [350.0, 300.0]],
        // Parents: up from the hub; beside it: right.
        vec![[520.0, 238.0], [520.0, 200.0]],
        vec![[520.0, 218.0], [812.0, 218.0], [812.0, 268.0], [828.0, 268.0]],
    ];
    let lines = traces.iter().flat_map(|t| t.windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>()).collect();
    Ground { bounds, traces, lines, blocks, cards: Vec::new() }
}

/// The shortest way from `p` to the polyline `line`.
fn to_line(p: [f32; 2], line: &[[f32; 2]]) -> f32 {
    line.windows(2).map(|w| to_segment(p, w[0], w[1])).fold(f32::MAX, f32::min)
}

fn to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let k = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    ((p[0] - a[0] - k * dx).powi(2) + (p[1] - a[1] - k * dy).powi(2)).sqrt()
}

fn to_rect(p: [f32; 2], r: Rect) -> f32 {
    let dx = (r.x - p[0]).max(p[0] - r.right()).max(0.0);
    let dy = (r.y - p[1]).max(p[1] - r.bottom()).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

/// Every circle of every shoot is inside the bounds, clear of every block
/// and every line (but its own junction), and clear of the other shoots.
fn assert_clear(plan: &Plan, ground: &Ground, what: &str) {
    for (i, shoot) in plan.shoots.iter().enumerate() {
        let reach = shoot.reach();
        assert!(!reach.is_empty(), "{what}: shoot {i} covers something");
        for &[x, y, r] in &reach {
            let b = ground.bounds;
            assert!(x - r >= b.x - 0.01 && y - r >= b.y - 0.01 && x + r <= b.right() + 0.01 && y + r <= b.bottom() + 0.01, "{what}: shoot {i} ({:?}) at {x},{y} r{r} leaves the bounds {b:?}", shoot.kind);
            for block in &ground.blocks {
                assert!(to_rect([x, y], *block) >= r + CLEAR - 0.01, "{what}: shoot {i} ({:?}) at {x},{y} r{r} covers {block:?}", shoot.kind);
            }
            let near_join = ((x - shoot.anchor[0]).powi(2) + (y - shoot.anchor[1]).powi(2)).sqrt() <= JOIN * shoot.size;
            if !near_join {
                for [a, b] in &ground.lines {
                    assert!(to_segment([x, y], *a, *b) >= r + CLEAR - 0.01, "{what}: shoot {i} ({:?}) at {x},{y} r{r} crosses the line {a:?}-{b:?}", shoot.kind);
                }
            }
            for (j, other) in plan.shoots.iter().enumerate().filter(|(j, _)| *j != i) {
                for [ox, oy, or] in other.reach() {
                    assert!(((x - ox).powi(2) + (y - oy).powi(2)).sqrt() >= r + or - 0.01, "{what}: shoots {i} and {j} overlap");
                }
            }
        }
    }
}

#[test]
fn early_growth_grows_leaf_pairs_a_fern_and_snowdrops_on_open_ground() {
    let ground = sample();
    let plan = plan(&ground, Art::Early);
    assert_eq!(plan.art, Art::Early);
    let count = |k: Kind| plan.shoots.iter().filter(|s| s.kind == k).count();
    assert!(count(Kind::Pair) >= 4, "leaf pairs at the junctions: {}", count(Kind::Pair));
    assert_eq!(count(Kind::Fern), 1, "one curled fern");
    assert_eq!(count(Kind::Snowdrop), 1, "one snowdrop cluster");
    assert_eq!(count(Kind::Ginkgo), 0, "no copper in Early Growth");
    assert_clear(&plan, &ground, "open");
}

#[test]
fn each_shoot_joins_a_real_trace() {
    let ground = sample();
    let plan = plan(&ground, Art::Early);
    assert!(!plan.shoots.is_empty());
    for shoot in &plan.shoots {
        let trace = &ground.traces[shoot.trace];
        assert!(to_line(shoot.anchor, trace) < 0.5, "{:?} at {:?} is on trace {}", shoot.kind, shoot.anchor, shoot.trace);
        assert!(anchors(&ground).iter().any(|a| a.at == shoot.anchor && a.trace == shoot.trace), "{:?} grows from an anchor", shoot.kind);
        // Its first mark starts at the junction: the stem leaves the trace.
        let starts = shoot.marks.iter().any(|m| m.points.first().is_some_and(|p| ((p[0] - shoot.anchor[0]).powi(2) + (p[1] - shoot.anchor[1]).powi(2)).sqrt() < 1.0));
        assert!(starts, "{:?}: a mark starts at the anchor", shoot.kind);
    }
}

#[test]
fn every_anchor_is_on_its_trace() {
    let ground = sample();
    let all = anchors(&ground);
    assert!(all.len() >= 8, "junctions and ends: {}", all.len());
    for a in &all {
        assert!(to_line(a.at, &ground.traces[a.trace]) < 0.5);
    }
}

#[test]
fn the_same_ground_always_gives_the_same_plan() {
    let ground = sample();
    let first = plan(&ground, Art::Early);
    for _ in 0..3 {
        assert_eq!(plan(&ground, Art::Early), first, "idle frames keep every shoot where it was");
    }
}

/// A block (a card, a badge's words, a tab, a control) put where a shoot
/// grew: the art moves off it or is left out.
#[test]
fn art_keeps_clear_of_a_block_put_where_it_grew() {
    let mut ground = sample();
    let before = plan(&ground, Art::Early);
    for shoot in &before.shoots {
        let reach = shoot.reach();
        let (x0, y0) = reach.iter().fold((f32::MAX, f32::MAX), |(x, y), c| (x.min(c[0] - c[2]), y.min(c[1] - c[2])));
        let (x1, y1) = reach.iter().fold((f32::MIN, f32::MIN), |(x, y), c| (x.max(c[0] + c[2]), y.max(c[1] + c[2])));
        // Not over its own junction: the block sits past the stem.
        let r = Rect::new(x0, y0, x1 - x0, y1 - y0);
        let away = to_rect(shoot.anchor, r);
        if away > 0.0 || r.w * r.h < 40.0 {
            continue;
        }
        let mut with = ground.clone();
        let half = Rect::new(r.x + r.w * 0.25, r.y + r.h * 0.25, r.w * 0.5, r.h * 0.5);
        if to_rect(shoot.anchor, half) < 2.0 {
            continue;
        }
        with.blocks.push(half);
        assert_clear(&plan(&with, Art::Early), &with, "a block where it grew");
    }
    // A text box laid over the whole left of the die.
    ground.blocks.push(Rect::new(20.0, 80.0, 260.0, 740.0));
    assert_clear(&plan(&ground, Art::Early), &ground, "text down the left");
}

/// Another trace drawn through where a shoot grew: the art keeps off it.
#[test]
fn art_keeps_clear_of_other_traces() {
    let ground = sample();
    let before = plan(&ground, Art::Early);
    for shoot in before.shoots.iter().filter(|s| s.kind != Kind::Pair) {
        let reach = shoot.reach();
        let far = reach.iter().max_by(|a, b| {
            let da = (a[0] - shoot.anchor[0]).hypot(a[1] - shoot.anchor[1]);
            let db = (b[0] - shoot.anchor[0]).hypot(b[1] - shoot.anchor[1]);
            da.total_cmp(&db)
        });
        let Some(&[x, y, _]) = far else { continue };
        let mut with = ground.clone();
        with.lines.push([[x - 40.0, y], [x + 40.0, y]]);
        let after = plan(&with, Art::Early);
        assert_clear(&after, &with, "a line through it");
    }
}

/// The viewport's edge: bounds cut through the art, which keeps inside.
#[test]
fn art_keeps_inside_the_viewport() {
    let mut ground = sample();
    ground.bounds = Rect::new(150.0, 120.0, 700.0, 520.0);
    assert_clear(&plan(&ground, Art::Early), &ground, "a smaller die");
}

/// Where nothing fits, nothing grows.
#[test]
fn art_is_left_out_where_it_cannot_fit() {
    let mut ground = sample();
    ground.blocks.push(ground.bounds);
    assert!(plan(&ground, Art::Early).shoots.is_empty(), "every inch taken");
    let mut tiny = sample();
    tiny.bounds = Rect::new(500.0, 390.0, 30.0, 20.0);
    assert!(plan(&tiny, Art::Early).shoots.is_empty(), "no room inside the die");
    let none = Ground { bounds: Rect::new(0.0, 0.0, 800.0, 600.0), ..Ground::default() };
    assert!(plan(&none, Art::Early).shoots.is_empty(), "no trace, nothing to join");
}

/// A larger die grows larger art (it adapts past 1440x900).
#[test]
fn a_larger_die_grows_larger_art() {
    let small = sample();
    let k = 1.6;
    let grow = |p: [f32; 2]| [p[0] * k, p[1] * k];
    let big = Ground {
        bounds: Rect::new(small.bounds.x * k, small.bounds.y * k, small.bounds.w * k, small.bounds.h * k),
        traces: small.traces.iter().map(|t| t.iter().map(|p| grow(*p)).collect()).collect(),
        lines: small.lines.iter().map(|[a, b]| [grow(*a), grow(*b)]).collect(),
        blocks: small.blocks.iter().map(|r| Rect::new(r.x * k, r.y * k, r.w * k, r.h * k)).collect(),
        cards: Vec::new(),
    };
    let most = |p: &Plan| p.shoots.iter().map(|s| s.size).fold(0.0, f32::max);
    let (a, b) = (plan(&small, Art::Early), plan(&big, Art::Early));
    assert!(most(&b) > most(&a), "{} > {}", most(&b), most(&a));
    assert_clear(&b, &big, "big");
}

/// The sample with its cards, the hub first: all bare seedlings.
fn with_cards() -> Ground {
    let mut ground = sample();
    let seedling = |plate, wired| Card { plate, wired, seedling: true, ..Card::default() };
    ground.cards.push(seedling(ground.blocks[0], None));
    for pair in ground.blocks[1..19].chunks(2) {
        let (plate, mark) = (pair[0], pair[1]);
        let above = mark.y < plate.y;
        let (pin, port) = if above { ([mark.mid().0, mark.y], [mark.mid().0, mark.y - 16.0]) } else { ([mark.right(), mark.mid().1], [mark.right() + 16.0, mark.mid().1]) };
        ground.cards.push(seedling(plate, Some(Wired { mark, pin, port })));
    }
    ground
}

/// Growth (10.12b-1): what one page grows never moves, adds or drops
/// anything at the cards beside it, however close (rows 12 px apart,
/// plates 16), and no card's own junction gets a sprout.
#[test]
fn a_cards_growth_leaves_every_other_card_alone() {
    let bare = with_cards();
    let others = |p: &Plan, i: usize| p.plants.iter().filter(|q| q.card != i).cloned().collect::<Vec<_>>();
    let before = plan(&bare, Art::Early);
    assert_eq!(before.plants.len(), bare.cards.len(), "a seedling on every card");
    assert!(before.plants.iter().all(|p| p.kind == Kind::Seedling));
    for i in 0..bare.cards.len() {
        let mut ground = bare.clone();
        (ground.cards[i].roots, ground.cards[i].leaves) = (true, true);
        let after = plan(&ground, Art::Early);
        assert_eq!(others(&after, i), others(&before, i), "card {i} grown");
        let kinds: Vec<Kind> = after.plants.iter().filter(|p| p.card == i).map(|p| p.kind).collect();
        assert!(kinds == [Kind::Roots, Kind::Leaves] || kinds == [Kind::Hairs, Kind::Leaves], "card {i}: {kinds:?}");
        for s in after.shoots.iter().filter(|s| s.kind == Kind::Pair) {
            assert!(!ground.cards.iter().any(|c| c.owns(s.anchor)), "a sprout at a card's junction {:?}", s.anchor);
        }
    }
    // The bottom row has room beneath for roots; the row above, for hairs.
    let mut ground = bare.clone();
    ground.cards.iter_mut().for_each(|c| c.roots = true);
    let all = plan(&ground, Art::Early);
    let on = |i: usize| all.plants.iter().filter(|p| p.card == i).map(|p| p.kind).collect::<Vec<_>>();
    assert_eq!((on(5), on(8)), (vec![Kind::Hairs, Kind::Seedling], vec![Kind::Roots, Kind::Seedling]));
    // The fold is a card but no page: nothing grows there.
    ground.cards[8] = Card { seedling: false, roots: false, ..ground.cards[8] };
    assert!(plan(&ground, Art::Early).plants.iter().all(|p| p.card != 8));
    assert!(plan(&ground, Art::Copper).plants.is_empty(), "the copper trial draws as before");
}

/// Every mark of a page's plants reads on the die: 3:1 in both palettes.
#[test]
fn a_pages_plants_read_on_the_die() {
    let mut ground = with_cards();
    for (i, c) in ground.cards.iter_mut().enumerate() {
        (c.roots, c.leaves) = (i % 2 == 0, i % 3 == 0);
    }
    let plan = plan(&ground, Art::Early);
    // (The rib is a highlight inside its leaf, not a mark of its own.)
    for m in plan.plants.iter().flat_map(|p| &p.marks).filter(|m| m.ink != Ink::Rib) {
        for palette in [Palette::Dark, Palette::Light] {
            let die = crate::themes::built_in_obsidian(palette).die;
            let (from, to) = art::ink(m.ink, palette);
            for ink in [from, to] {
                let ratio = crate::theme::contrast(ink, die);
                assert!(ratio >= 3.0, "{palette:?}: {:?} {ink:?} on {die:?} is {ratio:.2}", m.ink);
            }
        }
    }
}

/// The copper trial: the same anchors and exclusions, larger fans.
#[test]
fn copper_uses_the_same_anchors_and_exclusions_with_larger_art() {
    let ground = sample();
    let early = plan(&ground, Art::Early);
    let copper = plan(&ground, Art::Copper);
    assert_eq!(copper.art, Art::Copper);
    assert!(!copper.shoots.is_empty(), "a roomy die grows fans");
    assert!(copper.shoots.iter().all(|s| s.kind == Kind::Ginkgo), "only ginkgo");
    let all = anchors(&ground);
    for shoot in &copper.shoots {
        assert!(all.iter().any(|a| a.at == shoot.anchor && a.trace == shoot.trace), "on an Early Growth anchor");
    }
    assert_clear(&copper, &ground, "copper");
    let extent = |p: &Plan| p.shoots.iter().flat_map(|s| s.reach().into_iter().map(move |c| (c[0] - s.anchor[0]).hypot(c[1] - s.anchor[1]) + c[2])).fold(0.0, f32::max);
    assert!(extent(&copper) > extent(&early), "larger: {} > {}", extent(&copper), extent(&early));
    // Fine veins: many thin marks in each fan.
    for shoot in &copper.shoots {
        let veins = shoot.marks.iter().filter(|m| m.ink == Ink::CopperVein).count();
        assert!(veins >= 12, "radiating veins: {veins}");
    }
    // The trial changes nothing about Early Growth's plan.
    assert_eq!(plan(&ground, Art::Early), early);
}

/// Both palettes draw the same shapes in the same places.
#[test]
fn both_palettes_draw_the_same_shapes() {
    let ground = sample();
    let plan = plan(&ground, Art::Early);
    let draw = |palette| plan.quads(&Ctx::new(crate::themes::built_in_obsidian(palette), 1.0));
    let (dark, light) = (draw(Palette::Dark), draw(Palette::Light));
    assert!(!dark.is_empty(), "drawn");
    assert_eq!(dark.len(), light.len());
    for (a, b) in dark.iter().zip(&light) {
        assert_eq!(a.rect, b.rect);
    }
    // Drawn at twice the scale: twice the size.
    let double = plan.quads(&Ctx::new(crate::themes::built_in_obsidian(Palette::Dark), 2.0));
    assert_eq!(double.len(), dark.len());
    assert!((double[0].rect[0] - 2.0 * dark[0].rect[0]).abs() < 2.0);
}
