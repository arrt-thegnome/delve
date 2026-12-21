//! Unit tests for forward history and per-library pinned page persistence (`src/scene/nav.rs`).

use std::fs;
use std::time::Instant;

use delve::testdir::TestDir;

use super::super::Scene;

fn make_lib(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(name);
    fs::create_dir_all(dir.join("pages")).unwrap();
    let links: String = pages.iter().map(|(id, _)| format!("- [[{id}]]\n")).collect();
    fs::write(dir.join("README.md"), format!("# Library\n\n{links}")).unwrap();
    for (id, title) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: {title}\n---\nBody of {title}.\n")).unwrap();
    }
    dir
}

#[test]
fn forward_history_steps_clears_on_new_nav_and_skips_deleted_pages() {
    let dir = make_lib("nav-forward", &[("a", "Alpha"), ("b", "Beta"), ("c", "Gamma"), ("d", "Delta")]);
    let state = TestDir::new("nav-forward-state");
    let pins_path = state.join("pins");

    let mut scene = Scene::new(dir.to_path_buf());
    scene.set_pins_path(pins_path);
    let now = Instant::now();

    // Navigate A -> B -> C.
    scene.go("a", now, true);
    scene.go("b", now, true);
    scene.go("c", now, true);
    assert_eq!(scene.focus, "c");

    // Back -> B, Forward -> C.
    scene.back(now);
    assert_eq!(scene.focus, "b");
    scene.forward(now);
    assert_eq!(scene.focus, "c");

    // Back twice -> A, Forward twice -> C.
    scene.back(now);
    scene.back(now);
    assert_eq!(scene.focus, "a");
    scene.forward(now);
    assert_eq!(scene.focus, "b");
    scene.forward(now);
    assert_eq!(scene.focus, "c");

    // Back to B, navigate to brand-new D -> forward stack clears.
    scene.back(now);
    assert_eq!(scene.focus, "b");
    scene.go("d", now, true);
    assert_eq!(scene.focus, "d");
    scene.forward(now);
    assert_eq!(scene.focus, "d", "forward stack must be empty after navigating to D");

    // Back to B -> C -> D, step back twice to B (forward stack has [D, C]), delete C and reload -> forward skips C and lands on D.
    scene.go("b", now, true);
    scene.go("c", now, true);
    scene.go("d", now, true);
    scene.back(now); // -> c
    scene.back(now); // -> b (forward: [d, c])
    assert_eq!(scene.focus, "b");
    fs::remove_file(dir.join("pages/c.md")).unwrap();
    scene.reload();
    scene.forward(now);
    assert_eq!(scene.focus, "d", "forward() must skip deleted page C and land on D");

    // Forward when empty does nothing cleanly.
    scene.forward(now);
    assert_eq!(scene.focus, "d");
}

#[test]
fn pins_persist_per_library_and_handle_missing_corrupted_or_deleted_cleanly() {
    let lib1 = make_lib("nav-pins-lib1", &[("a", "Alpha"), ("b", "Beta"), ("gone", "Soon Gone")]);
    let lib2 = make_lib("nav-pins-lib2", &[("a", "Lib2 Alpha"), ("x", "Xray")]);
    let state = TestDir::new("nav-pins-state");
    let pins_path = state.join("delve/pins");
    let now = Instant::now();

    // Missing pins file loads cleanly with zero pins.
    let mut s1 = Scene::new(lib1.to_path_buf());
    s1.set_pins_path(pins_path.clone());
    assert!(s1.pinned_ids().is_empty());

    // Pin A and GONE in Library 1.
    s1.go("a", now, true);
    s1.toggle_pin();
    assert!(s1.is_pinned("a"));
    assert_eq!(s1.said.as_ref().map(|s| s.text.as_str()), Some("Pinned Alpha"));
    s1.go("gone", now, true);
    s1.toggle_pin();
    assert_eq!(s1.pinned_ids(), vec!["a", "gone"]);

    // Atomic write leaves no stray temp `.new` files beside `pins`.
    let parent = pins_path.parent().unwrap();
    let leftovers: Vec<_> = fs::read_dir(parent)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".new"))
        .collect();
    assert!(leftovers.is_empty(), "atomic write must leave no temp files: {leftovers:?}");

    // Opening Library 2 against the same pins file sees ZERO pins from Library 1, even though both have page "a".
    let mut s2 = Scene::new(lib2.to_path_buf());
    s2.set_pins_path(pins_path.clone());
    assert!(s2.pinned_ids().is_empty(), "Library 2 must not inherit Library 1 pins");

    // Pinning X in Library 2 preserves Library 1's pins in the shared file.
    s2.go("x", now, true);
    s2.toggle_pin();
    assert_eq!(s2.pinned_ids(), vec!["x"]);

    // Delete `gone.md` in Library 1, reload a fresh Scene -> `a` survives, deleted `gone` is ignored cleanly.
    fs::remove_file(lib1.join("pages/gone.md")).unwrap();
    let mut s1_reloaded = Scene::new(lib1.to_path_buf());
    s1_reloaded.set_pins_path(pins_path.clone());
    assert_eq!(s1_reloaded.pinned_ids(), vec!["a"]);

    // Unpin A -> saves and removes it.
    s1_reloaded.go("a", now, true);
    s1_reloaded.toggle_pin();
    assert!(!s1_reloaded.is_pinned("a"));
    assert_eq!(s1_reloaded.said.as_ref().map(|s| s.text.as_str()), Some("Unpinned Alpha"));

    // Corrupted / garbage pins file falls back cleanly without panic.
    fs::write(&pins_path, "not a valid line\n\t\n/no/such/lib\tfoo\n\0binary\tbad\n").unwrap();
    let mut s_corrupt = Scene::new(lib1.to_path_buf());
    s_corrupt.set_pins_path(pins_path);
    assert!(s_corrupt.pinned_ids().is_empty());
}

#[test]
fn toggle_pin_save_error_preserves_in_memory_pins_for_both_pin_and_unpin() {
    let lib = make_lib("nav-pins-save-err", &[("a", "Alpha"), ("b", "Beta")]);
    let state = TestDir::new("nav-pins-save-err-state");
    let now = Instant::now();

    // Point pins_path at an existing directory so atomic_replace/rename fails reliably.
    let bad_path = state.join("pins-is-a-dir");
    fs::create_dir_all(&bad_path).unwrap();

    let mut scene = Scene::new(lib.to_path_buf());
    scene.set_pins_path(bad_path.clone());
    scene.go("a", now, true);
    assert!(!scene.is_pinned("a"));

    // 1) Failing to persist a pin must NOT leave `a` pinned in memory.
    scene.toggle_pin();
    assert!(!scene.is_pinned("a"), "failed pin save must not mutate in-memory pins");
    assert!(scene.pinned_ids().is_empty(), "pinned_ids must remain empty after save failure");
    assert!(scene.said.as_ref().is_some_and(|s| s.error), "failed pin save must report error on Just changed");

    // 2) Pin `a` and `b` cleanly on a writable file, then switch to an unwritable directory and try to unpin `a`.
    let good_path = state.join("delve/pins");
    scene.set_pins_path(good_path);
    scene.toggle_pin();
    scene.go("b", now, true);
    scene.toggle_pin();
    assert_eq!(scene.pinned_ids(), vec!["a", "b"]);

    // Point path directly at the directory without clearing existing in-memory pins.
    scene.nav.pins_path = bad_path;
    scene.go("a", now, true);
    scene.toggle_pin();
    assert!(scene.is_pinned("a"), "failed unpin save must keep `a` pinned in memory");
    assert_eq!(scene.pinned_ids(), vec!["a", "b"], "failed unpin save must preserve exact pin order");
    assert!(scene.said.as_ref().is_some_and(|s| s.error), "failed unpin save must report error on Just changed");
}

#[test]
fn search_over_large_library_is_indexed_and_cached_across_frames() {
    let dir = TestDir::new("nav-search-perf");
    fs::create_dir_all(dir.join("pages")).unwrap();
    let mut links = String::new();
    let filler = "This is a realistic research note body discussing cybernetics, propaganda, institutional funding, and primary source verification across several paragraphs. ".repeat(20);
    for i in 0..800 {
        let id = format!("p-{i:04}");
        links.push_str(&format!("- [[{id}]]\n"));
        let extra = if i == 777 { " Special needle: unrepeatabletoken." } else { "" };
        fs::write(
            dir.join(format!("pages/{id}.md")),
            format!("---\ntitle: Page {i}\nkind: claim\nsources:\n  - Primary Archive Volume {i} (read: full)\n---\n{filler}{extra}\n"),
        )
        .unwrap();
    }
    fs::write(dir.join("README.md"), format!("# Library\n\n{links}")).unwrap();

    let state = TestDir::new("nav-search-perf-state");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.set_pins_path(state.join("pins"));

    // Warm index once on first query.
    let miss = scene.find_go_rows("zzqxvw");
    assert!(miss.is_empty());
    assert_eq!(scene.nav.search.borrow().evals, 1);

    // Simulate 10 repeated calls across keystroke + animation frames (`find_go_rows` + `find_go_match_ids`) for the same query.
    let t0 = Instant::now();
    for _ in 0..10 {
        assert!(scene.find_go_rows("zzqxvw").is_empty());
        assert!(scene.find_go_match_ids("zzqxvw").is_empty());
    }
    let elapsed_cached = t0.elapsed();
    assert_eq!(scene.nav.search.borrow().evals, 1, "repeated rows + match_ids calls for same query must hit cache");
    assert!(
        elapsed_cached.as_millis() < 250,
        "10 cached Mode::Go lookups over 800 pages took {} ms (must be < 250 ms)",
        elapsed_cached.as_millis()
    );

    // Distinct body query must hit page p-0777 quickly using the pre-folded index.
    let t1 = Instant::now();
    let hits = scene.find_go_rows("unrepeatabletoken");
    let elapsed_miss_cache = t1.elapsed();
    assert_eq!(hits.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), vec!["p-0777"]);
    assert!(scene.find_go_match_ids("unrepeatabletoken").contains("p-0777"));
    assert_eq!(scene.nav.search.borrow().evals, 2, "match_ids after rows for same query must reuse cache");
    assert!(
        elapsed_miss_cache.as_millis() < 500,
        "indexed full-text search over 800 pages took {} ms (must be < 500 ms)",
        elapsed_miss_cache.as_millis()
    );

    // Mutating a page on disk and reloading must invalidate both index and query cache.
    fs::write(
        dir.join("pages/p-0001.md"),
        "---\ntitle: Page 1\nkind: claim\n---\nFreshly added zzqxvw marker.\n",
    )
    .unwrap();
    scene.reload();
    let after_reload = scene.find_go_rows("zzqxvw");
    assert_eq!(after_reload.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), vec!["p-0001"]);
    assert_eq!(scene.nav.search.borrow().evals, 3);
}

#[test]
fn find_go_header_reports_true_total_above_50_cap() {
    let dir = TestDir::new("nav-find-header-total");
    fs::create_dir_all(dir.join("pages")).unwrap();
    let mut links = String::new();
    for i in 0..65 {
        let id = format!("w-{i:03}");
        links.push_str(&format!("- [[{id}]]\n"));
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: Work {i:03}\nkind: work\n---\nBody.\n")).unwrap();
    }
    fs::write(dir.join("README.md"), format!("# Library\n\n{links}")).unwrap();

    let state = TestDir::new("nav-find-header-total-state");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.set_pins_path(state.join("pins"));
    scene.resize(1440.0, 900.0, 1.0);
    scene.toggle_box(super::super::Mode::Go);
    if let Some(f) = &mut scene.find {
        f.set_query("kind:work");
    }
    let Some(gpu) = super::super::tests::gpu() else { return };
    let _ = scene.frame(&gpu, Instant::now());
    assert!(
        scene.drew("OF 65"),
        "header must show true total match count (65) instead of stopping at 50"
    );
}
