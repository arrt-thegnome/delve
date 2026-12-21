//! Page growth on the real map (10.12b-1): each page's seedling, roots and
//! leaves at its own card, read from the page as it is now.

use super::*;

/// Writes a page in a test's library (the scene reads it on `reload`).
fn page(dir: &Path, id: &str, text: &str) {
    std::fs::write(dir.join("pages").join(format!("{id}.md")), text).unwrap();
}

/// The sample with one bare page under Digital gardens, and the window on it.
fn on_a_bare_page(name: &str, w: f32, h: f32) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = scene(name, w, h, Style::LivingGarden);
    page(&dir, "a-bare-page", "---\ntitle: A bare page\nparents:\n  - digital-gardens\n---\n");
    scene.reload();
    scene.go("a-bare-page", Instant::now(), false);
    assert_eq!(scene.focus, "a-bare-page");
    (scene, dir)
}

/// A source added as the reader adds one: Properties, its box, Add.
fn add_source(scene: &mut Scene, text: &str) {
    assert!(scene.open_properties());
    scene.props.as_mut().unwrap().source.set_text(text);
    scene.props_commit_source();
    scene.close_properties();
}

/// Text written as the reader writes it: Ctrl+E, type, save.
fn write_text(scene: &mut Scene, text: &str) {
    scene.start_edit();
    scene.edit_with(|e, t| e.insert(t, text));
    assert!(scene.end_edit());
}

/// The garden on the map as it is now.
fn garden(scene: &mut Scene, gpu: &Gpu) -> Plan {
    plain_and_plan(scene, gpu, Instant::now()).1.expect("a plan in Living Garden")
}

/// What is drawn at each card, the page you're on first ("" for it):
/// (page, seedling, roots, leaves).
fn stages(scene: &Scene, plan: &Plan) -> Vec<(String, bool, bool, bool)> {
    let on_cards = scene.layout.groups.iter().flat_map(|g| g.stations.iter().map(|st| scene.list(g.group)[st.index].id.clone()));
    let pages = std::iter::once(String::new()).chain(on_cards);
    let has = |card: usize, kinds: &[Kind]| plan.plants.iter().any(|p| p.card == card && kinds.contains(&p.kind));
    pages.enumerate().map(|(i, id)| (id, has(i, &[Kind::Seedling]), has(i, &[Kind::Roots, Kind::Hairs]), has(i, &[Kind::Leaves]))).collect()
}

/// What is drawn at the card of page `id` ("" is the page you're on).
fn at(scene: &Scene, plan: &Plan, id: &str) -> (bool, bool, bool) {
    let (_, seedling, roots, leaves) = stages(scene, plan).into_iter().find(|s| s.0 == id).unwrap_or_else(|| panic!("no card for {id}"));
    (seedling, roots, leaves)
}

const SEEDLING: (bool, bool, bool) = (true, false, false);
const ROOTED: (bool, bool, bool) = (true, true, false);
const LEAFED: (bool, bool, bool) = (false, false, true);
const GROWN: (bool, bool, bool) = (false, true, true);

const QUESTION: &str = "do-note-graphs-beat-streams-for-synthesis";
const AGENTS: &str = "graphs-risk-collector-fallacy-without-synthesis";
const KEPT: &str = "luhmann-credited-the-slip-box-for-his-output";

#[test]
fn growth_at_the_question_shows_an_agents_claim_without_leaves() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("growth-claims", 1440.0, 900.0, Style::LivingGarden);
    scene.go(QUESTION, Instant::now(), false);
    let plan = garden(&mut scene, &gpu);
    assert_eq!(at(&scene, &plan, AGENTS), ROOTED, "the agent's claim: a seedling and roots");
    assert_eq!(at(&scene, &plan, KEPT), GROWN, "Luhmann's claim: leaves and roots");
    assert_eq!(at(&scene, &plan, ""), LEAFED, "the question has text and no source");
    // A taller plant than a seedling, whatever sizes fitted.
    let height = |kind| {
        let ys: Vec<f32> = plan.plants.iter().filter(|p| p.kind == kind).flat_map(|p| p.reach()).map(|c| c[1]).collect();
        ys.iter().fold(f32::MIN, |a, b| a.max(*b)) - ys.iter().fold(f32::MAX, |a, b| a.min(*b))
    };
    assert!(height(Kind::Leaves) > height(Kind::Seedling) * 1.4);
    // Keeping the claim gives it leaves, and its neighbours nothing.
    let others = |scene: &Scene, plan: &Plan| stages(scene, plan).into_iter().filter(|s| s.0 != AGENTS).collect::<Vec<_>>();
    let before = others(&scene, &plan);
    let change = delve::write::accept(&scene.graph, AGENTS).unwrap();
    scene.done(Ok(change));
    let plan = garden(&mut scene, &gpu);
    assert_eq!(at(&scene, &plan, AGENTS), GROWN, "kept: leaves");
    assert_eq!(others(&scene, &plan), before);
}

#[test]
fn growth_on_the_page_you_write_on_shows_on_the_next_frame() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = on_a_bare_page("growth-write", 1440.0, 900.0);
    let bare = garden(&mut scene, &gpu);
    let (hub, groups) = (scene.layout.hub, scene.layout.groups.clone());
    assert_eq!(at(&scene, &bare, ""), SEEDLING);
    add_source(&mut scene, "Mike Caulfield, The garden and the stream (2015)");
    assert_eq!(scene.thought().sources.len(), 1, "the source is on the page");
    let rooted = garden(&mut scene, &gpu);
    assert_ne!(rooted, bare, "a source grows roots on the next frame");
    assert_eq!(at(&scene, &rooted, ""), ROOTED);
    write_text(&mut scene, "What I saw myself.");
    assert_eq!(scene.thought().body, "What I saw myself.");
    let leafed = garden(&mut scene, &gpu);
    assert_ne!(leafed, rooted, "the reader's text grows leaves on the next frame");
    assert_eq!(at(&scene, &leafed, ""), GROWN);
    assert_eq!((scene.layout.hub, &scene.layout.groups), (hub, &groups), "the map's layout is as it was");
    scene.undo();
    assert_eq!(garden(&mut scene, &gpu), rooted, "undo takes the leaves off");
    scene.undo();
    assert_eq!(garden(&mut scene, &gpu), bare, "and the roots");
}

/// With room above for both, a source on the page you're on adds root
/// hairs and leaves its leaves (or its seedling) as tall as they were.
#[test]
fn growth_on_root_hairs_keeps_its_size_where_theres_room() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = on_a_bare_page("growth-hairs", 1440.0, 900.0);
    let size = |plan: &Plan, kind| plan.plants.iter().find(|p| p.card == 0 && p.kind == kind).map(|p| p.size);
    for (kind, text) in [(Kind::Seedling, ""), (Kind::Leaves, "What I saw myself.")] {
        if !text.is_empty() {
            write_text(&mut scene, text);
        }
        let before = size(&garden(&mut scene, &gpu), kind).expect("the plant");
        assert!(before > 1.0, "{kind:?}: the page you're on is larger, with room: {before}");
        add_source(&mut scene, "Mike Caulfield, The garden and the stream (2015)");
        let plan = garden(&mut scene, &gpu);
        assert!(size(&plan, Kind::Hairs).is_some(), "{kind:?}: no room beneath here, so hairs");
        assert_eq!(size(&plan, kind), Some(before), "{kind:?}: as tall on its hairs");
        scene.undo();
    }
}

/// A side with more than fits nudges once (6 px and back): its plants go
/// with their cards, and nothing is dropped, added or planned anew.
#[test]
fn growth_rides_with_its_card_while_a_side_nudges() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("growth-nudge", 1440.0, 700.0, Style::LivingGarden);
    (scene.motion, scene.ambient) = (true, true);
    scene.go("digital-gardens", Instant::now(), false);
    (scene.zoom, scene.arrived) = (None, None);
    let t0 = Instant::now();
    let at = |scene: &mut Scene, ms: u64| {
        let now = t0 + Duration::from_millis(ms);
        restyle(scene, Style::Default);
        let plain = scene.frame(&gpu, now);
        restyle(scene, Style::LivingGarden);
        scene.garden_now(&plain, now).expect("a plan")
    };
    let rest = at(&mut scene, 0);
    // Which way each card goes, the hub first (still).
    let way: Vec<f32> = std::iter::once(0.0)
        .chain(scene.layout.groups.iter().flat_map(|g| g.stations.iter().map(|st| if !scene.nudges.contains_key(&g.group) { 0.0 } else if st.facing == crate::plex::Facing::Above { 1.0 } else { -1.0 })))
        .collect();
    assert!(rest.plants.iter().any(|p| way[p.card] != 0.0), "a side nudges here, with plants on it: {way:?}");
    for (ms, push) in [(100, 3.0), (200, 6.0), (300, 3.0)] {
        let now = at(&mut scene, ms);
        assert_eq!(now.shoots, rest.shoots, "{ms} ms: the scenery stays");
        assert_eq!(now.plants.len(), rest.plants.len(), "{ms} ms: no plant comes or goes");
        for (p, r) in now.plants.iter().zip(&rest.plants) {
            assert_eq!((p.kind, p.card, p.size), (r.kind, r.card, r.size), "{ms} ms");
            for (a, b) in p.marks.iter().flat_map(|m| &m.points).zip(r.marks.iter().flat_map(|m| &m.points)) {
                assert!((a[0] - b[0]).abs() < 0.01 && (a[1] - b[1] - push * way[p.card]).abs() < 0.01, "{ms} ms: {:?} of card {} goes with it: {b:?} to {a:?}", p.kind, p.card);
            }
        }
    }
    assert_eq!(at(&mut scene, 500), rest, "at rest again");
}

/// Choosing another card changes the preview's words, not the ground: the
/// garden isn't planned again for each arrow key. Nor is it for a long
/// paragraph, which the preview draws whole and cuts at its foot.
#[test]
fn growth_stays_while_the_arrows_choose_cards() {
    let Some(gpu) = gpu() else { return };
    for (long, scale) in [(false, 1.0), (true, 1.0), (true, 1.3)] {
        let what = format!("long {long}, scale {scale}");
        let (mut scene, _dir) = scene("growth-arrows", 2560.0, 1440.0, Style::LivingGarden);
        if long {
            for index in 0..3 {
                let id = scene.list(Group::Children)[index].id.clone();
                let text = "A long opening paragraph that the preview cannot show whole. ".repeat(60 + 20 * index);
                delve::write::write_body(&scene.graph, &id, &text, None).unwrap_or_else(|_| panic!("the text saves"));
            }
            scene.reload();
        }
        scene.resize(2560.0, 1440.0, scale);
        let (mut grounds, mut cut) = (Vec::new(), 0);
        for index in 0..3 {
            scene.selection = Selection::Cell(Group::Children, index);
            restyle(&mut scene, Style::Default);
            let plain = scene.frame(&gpu, Instant::now());
            restyle(&mut scene, Style::LivingGarden);
            let preview = scene.layout.preview.expect("a preview shows here");
            cut += usize::from(plain.iter().any(|q| q.clip.is_some() && preview.contains(q.rect[0] / scale + 1.0, q.rect[1] / scale + 1.0) && (q.rect[1] + q.rect[3]) / scale > preview.bottom() + 1.0));
            grounds.push(scene.garden_ground(&plain));
        }
        assert_eq!(cut, if long { 3 } else { 0 }, "{what}: previews cut at the foot");
        assert!(grounds.windows(2).all(|g| g[0] == g[1]), "{what}: one ground for every choice");
    }
}

#[test]
fn growth_on_one_page_shows_on_its_card() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("growth-card", 1440.0, 900.0, Style::LivingGarden);
    let before = garden(&mut scene, &gpu);
    let change = delve::write::add_source(&scene.graph, "vannevar-bush", "A source (read: full)").unwrap().1;
    scene.done(Ok(change));
    let after = garden(&mut scene, &gpu);
    assert_ne!(after, before, "a source on a card's page grows roots at that card");
    let (was, is) = (stages(&scene, &before), stages(&scene, &after));
    let changed: Vec<&str> = was.iter().zip(&is).filter(|(a, b)| a != b).map(|(a, _)| a.0.as_str()).collect();
    assert_eq!(changed, ["vannevar-bush"], "no other card's stage changes");
    assert_eq!((at(&scene, &before, "vannevar-bush"), at(&scene, &after, "vannevar-bush")), (LEAFED, GROWN));
}

/// The six sizes the garden is checked at.
const SIZES: [(f32, f32); 6] = [(2560.0, 1440.0), (2548.0, 1402.0), (1440.0, 1100.0), (1440.0, 900.0), (1440.0, 700.0), (560.0, 480.0)];

/// Every plant joins its own card and keeps nearer it than any other card.
fn assert_at_own_card(scene: &Scene, plain: &[Quad], plan: &Plan, what: &str) {
    let cards = scene.garden_ground(plain).cards;
    for p in &plan.plants {
        let card = &cards[p.card];
        let joins = card.wired.is_some_and(|w| p.anchor == w.pin || p.anchor == w.port) || to_rect(p.anchor, card.plate) < 0.5;
        assert!(joins, "{what}: {:?} at {:?} joins its card's pin, port or edge", p.kind, p.anchor);
        let away = |i: usize, at: [f32; 2]| to_rect(at, cards[i].plate).min(cards[i].wired.map_or(f32::MAX, |w| to_rect(at, w.mark)));
        for [x, y, _] in p.reach() {
            for i in (0..cards.len()).filter(|i| *i != p.card) {
                assert!(away(p.card, [x, y]) <= away(i, [x, y]), "{what}: {:?} of card {} at {x},{y} is nearer card {i}", p.kind, p.card);
            }
        }
    }
}

#[test]
fn growth_keeps_clear_and_by_its_own_card_at_every_size() {
    let folds = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/fold-library");
    for (w, h) in SIZES {
        // (One a size: a frame's pictures stay on the card while it lives.)
        let Some(gpu) = gpu() else { return };
        for focus in ["digital-gardens", QUESTION, "why-did-the-bronze-age-collapse"] {
            let (mut scene, dir) = scene("growth-clear", w, h, Style::LivingGarden);
            if focus.starts_with("why") {
                copy(&folds, &dir);
                scene.reload();
            }
            scene.go(focus, Instant::now(), false);
            assert_eq!(scene.focus, focus);
            let (plain, plan) = plain_and_plan(&mut scene, &gpu, Instant::now());
            let (plan, what) = (plan.unwrap(), format!("{focus} {w}x{h}"));
            assert!(plan.plants.iter().any(|p| p.card == 0), "{what}: the page you're on grows");
            assert_clear(&scene, &plain, &plan, &what);
            assert_at_own_card(&scene, &plain, &plan, &what);
            // What's drawn is never more than the page has.
            let cards = scene.garden_ground(&plain).cards;
            for (card, (id, seedling, roots, leaves)) in cards.iter().zip(stages(&scene, &plan)) {
                assert!((!roots || card.roots) && leaves <= card.leaves && !(seedling && card.leaves), "{what}: {id} shows a stage it hasn't");
            }
            // At his screen and a laptop, every card shows its page's stage.
            if w >= 1440.0 && h >= 900.0 && !focus.starts_with("why") {
                for (card, (id, seedling, roots, leaves)) in cards.iter().zip(stages(&scene, &plan)) {
                    assert_eq!((seedling, roots, leaves), (card.seedling && !card.leaves, card.roots, card.leaves), "{what}: {id}");
                }
            }
        }
    }
}

#[test]
fn growth_is_the_same_wherever_a_page_is_shown() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("growth-sides", 1440.0, 900.0, Style::LivingGarden);
    // (One map shows a page on one side only: `Graph::neighbours`.) A child
    // of Digital gardens, beside the question, a jump, and the page itself.
    const HISTORY: &str = "brief-history-of-digital-gardens";
    for (focus, group) in [("digital-gardens", Some(Group::Children)), (QUESTION, Some(Group::Siblings)), ("the-garden-and-the-stream", Some(Group::Jumps)), (HISTORY, None)] {
        scene.go(focus, Instant::now(), false);
        let plan = garden(&mut scene, &gpu);
        assert!(group.is_none_or(|g| scene.list(g).iter().any(|n| n.id == HISTORY)), "{focus}: on that side");
        assert_eq!(at(&scene, &plan, if group.is_some() { HISTORY } else { "" }), GROWN, "{focus}");
    }
}

#[test]
fn growth_is_each_librarys_own() {
    let Some(gpu) = gpu() else { return };
    let (mut first, _a) = scene("growth-first", 1440.0, 900.0, Style::LivingGarden);
    let (mut second, b) = scene("growth-second", 1440.0, 900.0, Style::LivingGarden);
    page(&b, "vannevar-bush", "---\ntitle: Vannevar Bush\nkind: person\nwhen: 1890–1974\nparents:\n  - digital-gardens\nsources:\n  - A source (read: full)\n---\n");
    second.reload();
    let one = garden(&mut first, &gpu);
    let two = garden(&mut second, &gpu);
    assert_ne!(two, one, "a second library draws its own pages' growth");
    assert_eq!(garden(&mut first, &gpu), one, "and the first still draws its own");
    assert_eq!((at(&first, &one, "vannevar-bush"), at(&second, &two, "vannevar-bush")), (LEAFED, ROOTED));
    // Reopened on the same folder: the same garden.
    let mut again = Scene::new(first.dir.clone());
    again.dry = Some(Dry::default());
    again.settings = first.settings;
    (again.lens, again.motion, again.palette) = (None, false, Palette::Dark);
    again.apply_style();
    again.resize(1440.0, 900.0, 1.0);
    again.go("digital-gardens", Instant::now(), false);
    let reopened = garden(&mut again, &gpu);
    assert_eq!(stages(&again, &reopened), stages(&first, &one), "reopened");
}
