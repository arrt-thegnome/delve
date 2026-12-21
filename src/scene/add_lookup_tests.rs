//! 10.10a-2b: a DOI or ISBN typed or pasted in `Ctrl+N`'s add box offers
//! a LOOK UP row above NEW; Enter on it checks what it can offline (the
//! centre takes works, the ISBN's check digit, LOCAL), then closes the box
//! and leaves the lookup to the App (`src/app/lookup_tests.rs` has the
//! answer's cases). The Command Palette's `Look up a DOI or ISBN` opens
//! the box for it.

use super::*;
use crate::scene::caps::test_scene;
use delve_render::shared_gpu::test_gpu as gpu;

const DOI: &str = "10.1038/s41586-020-2649-2";
const DOI_ROW: &str = "10.1038/s41586-020-2649-2 at doi.org";
const ISBN_ROW: &str = "ISBN 9780262510875 at Open Library";

/// The add box's rows for `query` in `role`, as (id, title).
fn rows(scene: &mut Scene, role: Role, query: &str) -> Vec<(String, String)> {
    scene.start_add(Some(role));
    scene.find.as_mut().unwrap().set_query(query);
    let rows = scene.find_results();
    scene.find = None;
    rows
}

/// Case 1: every DOI and ISBN form makes the first row LOOK UP, in every
/// role, with NEW one arrow down; LOOK UP is drawn.
#[test]
fn a_doi_or_isbn_offers_a_look_up_row_first() {
    let (mut scene, _dir) = test_scene("lookup-row", 1440.0, 900.0);
    for role in [Role::Child, Role::Parent, Role::Jump] {
        for (query, title) in [
            (DOI, DOI_ROW),
            ("doi:10.1038/s41586-020-2649-2", DOI_ROW),
            ("https://doi.org/10.1038/s41586-020-2649-2", DOI_ROW),
            ("978-0-262-51087-5", ISBN_ROW),
            ("9780262510875", ISBN_ROW),
            ("isbn 9780262510875", ISBN_ROW),
        ] {
            let found = rows(&mut scene, role, query);
            assert_eq!(found.first().map(|(_, t)| t.as_str()), Some(title), "{role:?} {query}: {found:?}");
            assert!(!found[0].0.is_empty() && scene.graph.get(&found[0].0).is_none(), "its id is no page's: {found:?}");
            assert_eq!(found.get(1).map(|(id, _)| id.as_str()), Some(""), "NEW one arrow down: {found:?}");
        }
    }
    let Some(gpu) = gpu() else { return };
    scene.start_add(Some(Role::Child));
    scene.find.as_mut().unwrap().set_query(DOI);
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("LOOK UP"), "the row's hint word is drawn");
    assert!(scene.drew(DOI_ROW), "the row's title is drawn");
    assert!(scene.drew("NEW"));
}

/// Case 1: with LOOK UP chosen, the hints line says where it goes and
/// what's sent; on NEW it's today's.
#[test]
fn the_hints_line_says_what_a_lookup_sends() {
    let (mut scene, _dir) = test_scene("lookup-hints", 1440.0, 900.0);
    scene.start_add(Some(Role::Child));
    scene.find.as_mut().unwrap().set_query(DOI);
    let (_, words) = scene.find_hints().unwrap();
    assert!(words.contains("Enter looks it up at doi.org (only the DOI is sent)"), "{words}");
    scene.find.as_mut().unwrap().set_query("isbn 9780262510875");
    let (_, words) = scene.find_hints().unwrap();
    assert!(words.contains("Enter looks it up at Open Library (only the ISBN is sent)"), "{words}");
    scene.find.as_mut().unwrap().chosen = 1;
    let (_, words) = scene.find_hints().unwrap();
    assert!(words.contains("Enter adds it"), "NEW chosen: today's words: {words}");
}

/// Case 2: years, titles and a short registrant offer no LOOK UP; a run
/// of 10 or 13 digits with a wrong check digit still does.
#[test]
fn other_queries_offer_no_look_up_row() {
    let (mut scene, _dir) = test_scene("lookup-none", 1440.0, 900.0);
    for query in ["1984", "Proceedings 2023", "10.12/x", "Kid", "A plain title"] {
        let found = rows(&mut scene, Role::Child, query);
        assert!(found.iter().all(|(_, t)| !t.ends_with(" at doi.org") && !t.ends_with(" at Open Library")), "{query}: {found:?}");
        assert!(found.iter().all(|(id, _)| id.is_empty() || id == TAKEN || scene.graph.get(id).is_some()), "{query}: only today's rows: {found:?}");
    }
    for (query, title) in [("9780262510876", "ISBN 9780262510876 at Open Library"), ("026 251 0871", "ISBN 0262510871 at Open Library"), ("isbn 978-0-262-51087-6", "ISBN 9780262510876 at Open Library")] {
        let found = rows(&mut scene, Role::Child, query);
        assert_eq!(found.first().map(|(_, t)| t.as_str()), Some(title), "{query}: {found:?}");
    }
}

/// Case 3, the scene's half: Enter closes the box, says it's looking it
/// up (not an error) and writes nothing yet.
#[test]
fn enter_on_look_up_closes_the_box_and_writes_nothing_yet() {
    let (mut scene, dir) = test_scene("lookup-enter", 1440.0, 900.0);
    let pages = std::fs::read_dir(dir.join("pages")).unwrap().count();
    let writes = scene.write_count();
    scene.start_add(Some(Role::Child));
    scene.find.as_mut().unwrap().set_query(DOI);
    scene.find_choose(Instant::now());
    assert!(scene.find.is_none(), "the box closes");
    assert_eq!(scene.said_text(), Some("Looking up 10.1038/s41586-020-2649-2 at doi.org…"));
    assert!(!scene.said.as_ref().unwrap().error, "not an error");
    assert_eq!(std::fs::read_dir(dir.join("pages")).unwrap().count(), pages, "nothing written");
    assert_eq!(scene.write_count(), writes);
}

/// Case 8: LOCAL, a wrong check digit and a centre that takes no works
/// are refused before any request leaves, the box open with its text;
/// under LOCAL the row is still listed, its hint dimmed.
#[test]
fn a_lookup_is_refused_before_it_leaves() {
    let (mut scene, _dir) = test_scene("lookup-refused", 1440.0, 900.0);
    let enter = |scene: &mut Scene, query: &str| {
        scene.start_add(Some(Role::Child));
        scene.find.as_mut().unwrap().set_query(query);
        scene.find_choose(Instant::now());
    };
    let open_with = |scene: &Scene, query: &str| scene.find.as_ref().is_some_and(|f| f.query() == query && matches!(f.mode, Mode::Add(Role::Child)));

    enter(&mut scene, "9780262510876");
    assert!(open_with(&scene, "9780262510876"), "the box stays open with its text");
    assert_eq!(scene.said_text(), Some(delve::ingest::isbn_digits("9780262510876").unwrap_err().as_str()));
    assert!(scene.said.as_ref().unwrap().error);

    scene.find = None;
    scene.settings.local = true;
    let options = delve::ingest::IngestOptions { local_only: true, ..Default::default() };
    enter(&mut scene, DOI);
    assert!(open_with(&scene, DOI));
    let why = delve::ingest::lookup::refuse_local(&options, "the DOI 10.1038/s41586-020-2649-2").unwrap_err();
    assert_eq!(scene.said_text(), Some(why.as_str()));
    assert!(rows(&mut scene, Role::Child, DOI).first().is_some_and(|(_, t)| t == DOI_ROW), "still listed under LOCAL");

    // A centre that takes no works (the README root): the import's words.
    scene.find = None;
    scene.settings.local = false;
    scene.go(delve::graph::ROOT, Instant::now(), true);
    let why = scene.import_refusal().expect("the root takes no works");
    enter(&mut scene, DOI);
    assert!(open_with(&scene, DOI));
    assert_eq!(scene.said_text(), Some(why.as_str()));
}

/// Case 12: the palette row is found by doi, isbn and look; choosing it
/// opens the add box (Child, empty) and says what to type.
#[test]
fn the_palette_opens_the_add_box_for_a_lookup() {
    let (mut scene, _dir) = test_scene("lookup-palette", 1440.0, 900.0);
    for query in ["doi", "isbn", "look"] {
        let found = scene.command_rows(query);
        assert!(found.iter().any(|r| r.id == "core.look_up_work" && r.label == "Look up a DOI or ISBN"), "'{query}' finds it");
    }
    assert_eq!(scene.command_refusal("core.look_up_work").flatten(), None, "not dimmed on a page of yours");
    scene.settings.local = true;
    let options = delve::ingest::IngestOptions { local_only: true, ..Default::default() };
    let why = delve::ingest::lookup::refuse_local(&options, "a DOI or ISBN").unwrap_err();
    assert_eq!(scene.command_refusal("core.look_up_work").flatten(), Some(why));
    assert!(scene.command_rows("doi").iter().any(|r| r.id == "core.look_up_work" && r.dimmed));
    scene.settings.local = false;
    scene.go(delve::graph::ROOT, Instant::now(), true);
    assert_eq!(scene.command_refusal("core.look_up_work").flatten(), scene.import_refusal());
}

/// Merge review r1: under LOCAL the drawn LOOK UP word reads dimmer than
/// without it (less contrast on the lit row it's drawn on), in both
/// palettes, and still at least 4.5:1; the hints line says Enter won't
/// look it up.
#[test]
fn under_local_the_look_up_word_is_drawn_dimmer() {
    use crate::theme::{contrast, Palette};
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = test_scene("lookup-dim", 1440.0, 900.0);
    for palette in [Palette::Dark, Palette::Light] {
        scene.set_palette(palette);
        let mut seen = Vec::new();
        for local in [false, true] {
            scene.settings.local = local;
            scene.start_add(Some(Role::Child));
            scene.find.as_mut().unwrap().set_query(DOI);
            let quads = scene.find_quads(&gpu);
            let row = scene.found[0].0;
            // The hint's glyphs: pictures in the row's right end.
            let glyphs: Vec<&Quad> = quads.iter().filter(|q| q.picture.is_some() && q.rect[0] > row.right() - 140.0 && row.contains(q.rect[0] + q.rect[2] / 2.0, q.rect[1] + q.rect[3] / 2.0)).collect();
            assert!(!glyphs.is_empty(), "{palette:?} local {local}: LOOK UP drawn");
            let tint = glyphs[0].tint;
            let ink = [(tint[0] * 255.0).round() as u8, (tint[1] * 255.0).round() as u8, (tint[2] * 255.0).round() as u8];
            // The topmost fill under the word: the lit row.
            let (gx, gy) = (glyphs[0].rect[0] + 1.0, glyphs[0].rect[1] + 1.0);
            let ground = quads.iter().rev().find(|q| q.picture.is_none() && q.segment.is_none() && q.shape[1] == 0.0 && q.rect[0] <= gx && gx <= q.rect[0] + q.rect[2] && q.rect[1] <= gy && gy <= q.rect[1] + q.rect[3]).expect("a fill under the word").tint;
            let ground = [(ground[0] * 255.0).round() as u8, (ground[1] * 255.0).round() as u8, (ground[2] * 255.0).round() as u8];
            seen.push(contrast(ink, ground));
            if local {
                let (_, words) = scene.find_hints().unwrap();
                assert!(words.contains("LOCAL is on: Enter won't look it up"), "{palette:?}: {words}");
            }
            scene.find = None;
        }
        let (off, on) = (seen[0], seen[1]);
        assert!(on < off, "{palette:?}: LOCAL's word {on:.2}:1 reads dimmer than {off:.2}:1");
        assert!(on >= 4.5, "{palette:?}: still readable, {on:.2}:1");
        scene.settings.local = false;
    }
}
