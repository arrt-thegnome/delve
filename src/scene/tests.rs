use super::*;

// Polish 9.5a: the review list's preview, run sets and keys.
#[path = "review_list_tests.rs"]
pub(crate) mod review_list_tests;

// 10.10a-2b: a DOI or ISBN in the add box offers LOOK UP.
#[path = "add_lookup_tests.rs"]
mod add_lookup_tests;

#[test]
fn easing_ends_where_it_should() {
    assert_eq!(ease(0.0), 0.0);
    assert_eq!(ease(1.0), 1.0);
    assert!(ease(0.3) > 0.6, "fast start, soft landing");
}

#[test]
fn a_fitted_camera_maps_one_box_onto_another() {
    let camera = fit_camera(Rect::new(100.0, 200.0, 50.0, 40.0), Rect::new(10.0, 20.0, 25.0, 20.0));
    assert_eq!(camera.apply([100.0, 200.0]), [10.0, 20.0]);
    assert_eq!(camera.apply([150.0, 240.0]), [35.0, 40.0]);
}

/// A fresh copy of `demo/library` for the library API's desktop checks.
fn demo_copy(name: &str) -> delve::testdir::TestDir {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &to.join(entry.file_name()));
            } else {
                std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
            }
        }
    }
    let to = delve::testdir::TestDir::unmade(&format!("scene-api-{name}"));
    copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("demo/library"), &to);
    to
}

/// Ctrl+L on an exposure or inference link steps past DOCUMENTED, which
/// it can't carry (step 6.1): none, DISPUTED, FALSE, none.
#[test]
fn ctrl_l_skips_documented_on_an_exposure_link() {
    let dir = delve::testdir::TestDir::new("scene-exposure");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::write(dir.join("pages/a.md"), "---\ntitle: A\nchildren:\n  - b | influence | exposure\n  - c | influence | own-words\n---\n").unwrap();
    std::fs::write(dir.join("pages/b.md"), "---\ntitle: B\n---\n").unwrap();
    std::fs::write(dir.join("pages/c.md"), "---\ntitle: C\n---\n").unwrap();
    let file = || std::fs::read_to_string(dir.join("pages/a.md")).unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.go("a", Instant::now(), true);
    assert!(scene.select(Group::Children, "b"));
    scene.cycle_label();
    assert!(file().contains("  - b | influence | exposure | DISPUTED\n"), "{}", file());
    scene.cycle_label();
    assert!(file().contains("  - b | influence | exposure | FALSE\n"), "{}", file());
    scene.cycle_label();
    scene.cycle_label();
    assert!(file().contains("  - b | influence | exposure | DISPUTED\n"), "round again, past DOCUMENTED: {}", file());
    assert!(scene.select(Group::Children, "c"));
    scene.cycle_label();
    assert!(file().contains("  - c | influence | own-words | DOCUMENTED\n"), "own words can be DOCUMENTED: {}", file());
    let _ = std::fs::remove_dir_all(dir);
}

/// The library API (brief L) against the window, on one folder: the
/// same pages, the same find order, the same words.
#[test]
fn the_library_opens_the_pages_the_window_opens() {
    let dir = demo_copy("open");
    assert_eq!(delve::Library::open(&dir).page_count(), Scene::new(dir.to_path_buf()).graph.thoughts.len());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_library_finds_what_the_windows_boxes_find() {
    let dir = demo_copy("find");
    let library = delve::Library::open(&dir);
    let mut scene = Scene::new(dir.to_path_buf());
    let ids = |rows: Vec<(String, String)>| rows.into_iter().map(|(id, _)| id).collect::<Vec<_>>();
    for query in ["alvarez", "dinosaurs", "the", "boundary"] {
        let found: Vec<String> = library.find(query, usize::MAX).into_iter().map(|f| f.id).collect();
        // Ctrl+K (lens off): title/id/subject hits come first in the same order as Library::find,
        // followed by any full-text source/body hits.
        let go_ids = ids(scene.find_results_for(Mode::Go, query));
        assert!(go_ids.starts_with(&found), "{query}: {go_ids:?} vs {found:?}");
        // Ctrl+N on the root: the same matches below NEW (no exact or
        // close title here), less what's already linked to the root.
        scene.go(graph::ROOT, Instant::now(), true);
        let free: Vec<String> = found.iter().filter(|id| **id != scene.focus && write::role_between(&scene.graph, &scene.focus, id).is_none()).take(7).cloned().collect();
        assert_eq!(ids(scene.find_results_for(Mode::Add(Role::Child), query)), [vec![String::new()], free].concat(), "{query}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// "agent says …" and "from an agent" on the window's line under the
/// title are the library's words, in the window's caps (one case each).
#[test]
fn the_library_words_agent_marks_as_the_window_does() {
    let dir = demo_copy("words");
    let library = delve::Library::open(&dir);
    let mut scene = Scene::new(dir.to_path_buf());
    let parts = |scene: &Scene| scene.center_parts().into_iter().map(|(w, _)| w).collect::<Vec<_>>();

    scene.go("mammals-recovered-within-a-million-years", Instant::now(), true);
    let says = library.page("mammals-recovered-within-a-million-years").unwrap().label.unwrap();
    assert_eq!(says, "agent says DOCUMENTED");
    assert!(parts(&scene).contains(&says.to_uppercase()), "{:?}", parts(&scene));

    scene.go("the-dust-killed-the-plants-first", Instant::now(), true);
    let from = library.page("the-dust-killed-the-plants-first").unwrap().from_agent.unwrap();
    assert_eq!(from, "from an agent");
    assert!(parts(&scene).contains(&from.to_uppercase()), "{:?}", parts(&scene));
    let _ = std::fs::remove_dir_all(dir);
}

/// Put back from the window and from the library: the same rule and
/// the same refusal, worded the same.
#[test]
fn the_library_puts_back_as_the_window_does() {
    let dir = demo_copy("put-back");
    let root = dir.with_extension("agents");
    let _ = std::fs::remove_dir_all(&root);
    let mut scene = Scene::new(dir.to_path_buf());
    scene.board.agents = Agents::new(root.clone(), dir.to_path_buf());
    scene.go("birds-are-living-dinosaurs", Instant::now(), true);
    scene.put_back(Instant::now());
    let window = scene.said.as_ref().map(|s| s.text.clone()).unwrap();
    let library = delve::Library::open_with_agents(&dir, &root).put_back("birds-are-living-dinosaurs").unwrap_err();
    assert_eq!(library, window);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reviewing_what_an_agent_changed() {
    let dir = delve::testdir::TestDir::new("scene-review");
    let research = dir.join("research");
    std::fs::create_dir_all(research.join("thoughts")).unwrap();
    std::fs::write(research.join("README.md"), "# Research\n").unwrap();
    let path = research.join("thoughts/macy.md");
    let fresh = research.join("thoughts/fresh.md");
    let before = "---\ntitle: Macy\n---\nBody.\n";
    let after = "---\ntitle: Macy\nlabel: disputed\nstatus: proposed\n---\nBody.\n";
    let made = "---\ntitle: Fresh\nstatus: proposed\nparents:\n  - macy\n---\n";
    std::fs::write(&path, after).unwrap();
    std::fs::write(&fresh, made).unwrap();
    // What `delve` leaves in an agent's folder.
    let agent = dir.join("agents/1");
    std::fs::create_dir_all(&agent).unwrap();
    std::fs::write(agent.join("request.json"), serde_json::json!({ "request": "label it disputed", "research": research }).to_string()).unwrap();
    crate::agents::keep_copies(&agent, &[(path.clone(), Some(before.into()), Some(after.into())), (fresh.clone(), None, Some(made.into()))]);

    let now = Instant::now();
    let mut scene = Scene::new(research.clone());
    scene.board.agents = Agents::new(dir.join("agents"), research.clone());
    scene.go("macy", now, true);
    let note = scene.review_note().unwrap();
    assert!(note.contains("Changed by an agent") && note.contains("label it disputed") && note.contains("**DISPUTED**"));
    // Ctrl+Backspace: back to before, and Ctrl+Z brings the agent's back.
    scene.put_back(now);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    scene.reload();
    assert!(scene.review_note().is_none(), "nothing left to review");
    scene.undo();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), after);
    scene.reload();
    assert!(scene.review_note().is_some(), "undone: the review is back");

    // A thought the agent made: put back means archived, but not once
    // it's been edited since.
    scene.go("fresh", now, true);
    assert!(scene.review_note().unwrap().contains("New, from an agent"));
    std::fs::write(&fresh, format!("{made}My own words.\n")).unwrap();
    scene.reload();
    scene.put_back(now);
    assert!(fresh.exists(), "edited since: not archived");
    assert!(scene.review_note().is_none());
    std::fs::write(&fresh, made).unwrap();
    scene.reload();
    scene.put_back(now);
    assert!(!fresh.exists());
    assert_ne!(scene.focus, "fresh");
    let _ = std::fs::remove_dir_all(dir);
}

/// Ctrl+N, match first: a close match's LINK row
/// sits above NEW and is chosen; with only partial matches, NEW is first.
#[test]
fn the_add_box_puts_a_close_match_first() {
    let dir = delve::testdir::TestDir::new("scene-close");
    std::fs::create_dir_all(dir.join("thoughts")).unwrap();
    std::fs::write(dir.join("README.md"), "# Research\n").unwrap();
    std::fs::write(dir.join("thoughts/occult.md"), "---\ntitle: The occult\n---\n").unwrap();
    std::fs::write(dir.join("thoughts/secret-society.md"), "---\ntitle: Secret society\n---\n").unwrap();
    std::fs::write(dir.join("thoughts/secret-societies-ai.md"), "---\ntitle: Secret societies and AI as religion\n---\n").unwrap();
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.go("occult", now, true);
    let rows = |scene: &mut Scene, typed: &str| {
        scene.start_add(None);
        scene.find.as_mut().unwrap().set_query(typed);
        let rows: Vec<String> = scene.find_results().into_iter().map(|(id, _)| id).collect();
        assert_eq!(scene.find.as_ref().unwrap().chosen, 0, "the first row is chosen");
        scene.find = None;
        rows
    };
    // A plural: the close match first, then NEW, then the partial one.
    assert_eq!(rows(&mut scene, "Secret societies"), ["secret-society", "", "secret-societies-ai"]);
    // Accent and case forgiven; a typo in a short word lists it, but
    // isn't close ("Russia" isn't "Prussia"): NEW stays first.
    assert_eq!(rows(&mut scene, "SECRÉT SOCIETIES"), ["secret-society", "", "secret-societies-ai"]);
    assert_eq!(rows(&mut scene, "secret socety"), ["", "secret-society", "secret-societies-ai"]);
    // Only partial matches: NEW first, as before.
    assert_eq!(rows(&mut scene, "secret"), ["", "secret-society", "secret-societies-ai"]);
    // Nothing matches: NEW alone.
    assert_eq!(rows(&mut scene, "Wurlitzer"), [""]);
    // An exact title still goes first.
    assert_eq!(rows(&mut scene, "secret society"), ["secret-society", "", "secret-societies-ai"]);

    // Enter links the close match: no duplicate page.
    scene.start_add(None);
    scene.find.as_mut().unwrap().set_query("Secret societies");
    scene.find_choose(now);
    assert!(!dir.join("thoughts/secret-societies.md").exists());
    assert!(write::role_between(&scene.graph, "occult", "secret-society").is_some(), "linked");
    // Now it's linked here, the plural says so first (Enter only says
    // it), and NEW is one arrow down.
    assert_eq!(rows(&mut scene, "Secret societies"), [TAKEN, "", "secret-societies-ai"]);
    scene.start_add(None);
    scene.find.as_mut().unwrap().set_query("Secret societies");
    assert_eq!(scene.find_results()[0].1, "\"Secret society\" is already a child here");
    scene.find_choose(now);
    assert!(!dir.join("thoughts/secret-societies.md").exists(), "Enter on it makes nothing");
    scene.find = None;
    // NEW is one arrow down, and still makes the page.
    scene.go("secret-societies-ai", now, true);
    scene.start_add(Some(Role::Jump));
    let find = scene.find.as_mut().unwrap();
    find.set_query("Secret societies");
    find.chosen = 1;
    assert_eq!(scene.find_results()[1].0, "", "NEW under the close match");
    scene.find_choose(now);
    assert!(dir.join("thoughts/secret-societies.md").exists());

    // A close match far down the list (twelve titles hold the words
    // as text, and rank above a plural): still found, still first.
    for i in 0..12 {
        std::fs::write(dir.join(format!("thoughts/windmills-{i}.md")), format!("---\ntitle: Windmills, part {i}\n---\n")).unwrap();
    }
    std::fs::write(dir.join("thoughts/mill.md"), "---\ntitle: Mill\n---\n").unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.go("occult", now, true);
    let rows = rows(&mut scene, "mills");
    assert_eq!((rows[0].as_str(), rows[1].as_str(), rows.len()), ("mill", "", 8), "{rows:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// Step 7.5g: Ctrl+N matches `aka:` names. Typing another name of a page
/// elsewhere draws its LINK row first, chosen, saying which name matched
/// (as Ctrl+K does), with NEW one arrow down; a title match says no aka.
#[test]
fn the_add_box_links_a_page_by_its_other_name() {
    let dir = delve::testdir::TestDir::new("scene-aka");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::write(dir.join("pages/p.md"), "---\ntitle: Edward Bernays\naka: Eddie Bernays, Bernays\nkind: person\n---\n").unwrap();
    std::fs::write(dir.join("pages/centre.md"), "---\ntitle: Public relations\n---\n").unwrap();
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.go("centre", now, true);
    scene.start_add(None);
    scene.find.as_mut().unwrap().set_query("Eddie Bernays");
    let rows: Vec<String> = scene.find_results().into_iter().map(|(id, _)| id).collect();
    assert_eq!(rows, ["p", ""], "the aka match first, NEW one arrow down");
    assert_eq!(scene.find.as_ref().unwrap().chosen, 0, "the aka match is chosen");
    let Some(gpu) = gpu() else { return };
    scene.resize(1440.0, 900.0, 1.0);
    scene.frame(&gpu, now);
    let drawn: Vec<&str> = scene.found.iter().map(|(_, id)| id.as_str()).collect();
    assert_eq!(drawn, ["p", ""], "the rows drawn, in order");
    assert!(scene.drew("Edward Bernays") && scene.drew("LINK") && scene.drew("NEW"));
    assert!(scene.drew("aka: Eddie Bernays"), "the LINK row says which name matched");
    // A title match shows no aka text.
    scene.find.as_mut().unwrap().set_query("Edward Bernays");
    scene.frame(&gpu, now);
    assert_eq!(scene.found.first().map(|(_, id)| id.as_str()), Some("p"));
    assert!(!scene.drew_where(|m| m.starts_with("aka:")), "a title match says no aka");
}

#[test]
fn writing_from_the_window() {
    let dir = delve::testdir::TestDir::new("scene");
    std::fs::create_dir_all(dir.join("thoughts")).unwrap();
    std::fs::write(dir.join("README.md"), "# Research\n").unwrap();
    std::fs::write(dir.join("thoughts/macy.md"), "---\ntitle: Macy\nstatus: proposed\n---\nBody.\n").unwrap();
    std::fs::write(dir.join("thoughts/wiener.md"), "---\ntitle: Norbert Wiener\n---\n").unwrap();
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.go("macy", now, true);
    let file = |id: &str| std::fs::read_to_string(dir.join(format!("thoughts/{id}.md"))).unwrap_or_default();

    // Ctrl+N, type a new name, Enter: a new child, selected.
    scene.start_add(None);
    scene.find.as_mut().unwrap().set_query("Fremont-Smith");
    assert_eq!(scene.find_results()[0], (String::new(), "Fremont-Smith".to_string()));
    scene.find_choose(now);
    assert!(scene.find.is_none());
    assert_eq!(scene.selected_id(scene.selection).as_deref(), Some("fremont-smith"));
    assert!(file("fremont-smith").contains("parents:\n  - macy\n"));

    // Typing an existing name offers it first; Enter links it as a jump.
    scene.start_add(Some(Role::Jump));
    scene.find.as_mut().unwrap().set_query("norbert wiener");
    assert_eq!(scene.find_results()[0].0, "wiener");
    scene.find_choose(now);
    assert!(file("macy").contains("jumps:\n  - wiener\n"));
    assert_eq!(scene.selection, Selection::Cell(Group::Jumps, 0));

    // Its exact name again: no second "Norbert Wiener", it says it's linked.
    scene.start_add(Some(Role::Child));
    scene.find.as_mut().unwrap().set_query("Norbert Wiener");
    assert_eq!(scene.find_results(), vec![(TAKEN.to_string(), "\"Norbert Wiener\" is already a jump here".to_string())]);
    scene.find_choose(now);
    assert!(!dir.join("thoughts/norbert-wiener.md").exists());
    scene.select(Group::Jumps, "wiener");

    // Ctrl+L on the link: DOCUMENTED, then DISPUTED.
    scene.cycle_label();
    scene.cycle_label();
    assert!(file("macy").contains("  - wiener | DISPUTED\n"));
    // Del unlinks; Ctrl+Z puts it back.
    scene.delete_selected(now);
    assert!(!file("macy").contains("wiener"));
    scene.undo();
    assert!(file("macy").contains("  - wiener | DISPUTED\n"));

    // Accept, then rename, on the centre.
    scene.selection = Selection::Center;
    scene.accept_selected();
    assert!(!file("macy").contains("status"));
    scene.start_rename();
    scene.find.as_mut().unwrap().set_query("Macy conferences");
    scene.find_choose(now);
    assert_eq!(scene.thought().title, "Macy conferences");

    // Delete on the centre asks first; a second press after the question
    // has gone only asks again.
    scene.delete_selected(now);
    scene.delete_selected(now + Duration::from_secs(7));
    assert!(dir.join("thoughts/macy.md").exists(), "the question had run out");
    // Asked, then archives and goes back.
    let now = now + Duration::from_secs(7);
    assert!(dir.join("thoughts/macy.md").exists(), "the first Delete only asks");
    scene.delete_selected(now);
    assert!(!dir.join("thoughts/macy.md").exists());
    assert_ne!(scene.focus, "macy");
    assert!(!file("fremont-smith").contains("macy"));
    scene.undo();
    assert!(file("macy").contains("title: Macy conferences"));
    assert!(file("fremont-smith").contains("  - macy\n"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn holding_a_thought_and_dropping_it_as_a_link() {
    let dir = delve::testdir::TestDir::new("scene-hold");
    std::fs::create_dir_all(dir.join("thoughts")).unwrap();
    std::fs::write(dir.join("README.md"), "# Research\n").unwrap();
    std::fs::write(dir.join("a-note.md"), "# A note\n\nText.\n").unwrap();
    std::fs::write(dir.join("thoughts/macy.md"), "---\ntitle: Macy\n---\n").unwrap();
    std::fs::write(dir.join("thoughts/wiener.md"), "---\ntitle: Norbert Wiener\n---\n").unwrap();
    // Same name as wiener: a drop must still link the one held.
    std::fs::write(dir.join("thoughts/wiener-2.md"), "---\ntitle: Norbert Wiener\n---\n").unwrap();
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    let said = |scene: &Scene| scene.said.as_ref().map(|s| (s.text.clone(), s.error)).unwrap_or_default();
    let role = |scene: &Scene, other: &str| write::role_between(&scene.graph, "macy", other);

    // Nothing held yet.
    scene.drop_held();
    assert!(scene.find.is_none());
    assert_eq!(said(&scene), ("Nothing held. Ctrl C on a thought holds it".to_string(), false));

    // Ctrl+C on the centre holds it; again lets go; another replaces it.
    scene.go("macy", now, true);
    scene.hold_selected();
    assert_eq!(scene.hold.as_deref(), Some("macy"));
    assert!(said(&scene).0.starts_with("Copied \"Macy\""));
    scene.hold_selected();
    assert_eq!(scene.hold, None);
    assert_eq!(said(&scene).0, "Let go of \"Macy\"");
    scene.hold_selected();
    scene.go("wiener-2", now, true);
    scene.hold_selected();
    assert_eq!(scene.hold.as_deref(), Some("wiener-2"), "holding another replaces it");

    // Dropping onto itself is refused.
    scene.drop_held();
    assert!(scene.find.is_none());
    assert!(said(&scene).1 && said(&scene).0.contains("the thought you're holding"));

    // Walk away (back, Home): still held. Drop on Macy: the add box, its
    // LINK row chosen, as a child (nothing beside the centre selected).
    scene.back(now);
    scene.go(graph::ROOT, now, true);
    scene.go("macy", now, true);
    assert_eq!(scene.hold.as_deref(), Some("wiener-2"));
    scene.drop_held();
    let find = scene.find.as_ref().expect("the add box opens");
    assert_eq!(find.mode, Mode::Add(Role::Child));
    assert_eq!(scene.find_results()[find.chosen].0, "wiener-2", "the held one, not its namesake");
    assert!(scene.find_results().iter().all(|(row, _)| !row.is_empty()), "no NEW row with the held name");
    scene.find_choose(now);
    assert_eq!(role(&scene, "wiener-2"), Some(Role::Child));
    assert_eq!(role(&scene, "wiener"), None);
    assert!(said(&scene).0.starts_with("Linked \"Norbert Wiener\" as a child"));
    assert_eq!(scene.hold.as_deref(), Some("wiener-2"), "the hold stays after a drop");
    // Ctrl+Z takes the link away again.
    scene.undo();
    assert_eq!(role(&scene, "wiener-2"), None);

    // Tab to parent, then jump.
    for (tabs, want) in [(1, Role::Parent), (2, Role::Jump)] {
        scene.drop_held();
        let find = scene.find.as_mut().unwrap();
        assert_eq!(find.mode, Mode::Add(Role::Child));
        for _ in 0..tabs {
            let Mode::Add(now_role) = find.mode else { panic!("not the add box") };
            find.mode = Mode::Add(now_role.next());
        }
        assert_eq!(find.mode, Mode::Add(want));
        assert_eq!(scene.find_results()[scene.find.as_ref().unwrap().chosen].0, "wiener-2");
        scene.find_choose(now);
        assert_eq!(role(&scene, "wiener-2"), Some(want));
        if want == Role::Parent {
            scene.undo();
        }
    }

    // A jump selected beside the centre starts it as a jump; Esc
    // closes the box and keeps holding.
    scene.go("wiener", now, true);
    scene.hold_selected();
    scene.go("macy", now, true);
    scene.selection = Selection::Cell(Group::Jumps, 0);
    scene.drop_held();
    assert_eq!(scene.find.as_ref().unwrap().mode, Mode::Add(Role::Jump));
    scene.find = None;
    assert_eq!(scene.hold.as_deref(), Some("wiener"));

    // Already linked: refused, with no box.
    scene.hold = Some("wiener-2".into());
    scene.drop_held();
    assert!(scene.find.is_none());
    assert!(said(&scene).1 && said(&scene).0.contains("is already a jump here"));

    // Both ends notes or topics: the existing "can't".
    scene.go(graph::ROOT, now, true);
    scene.hold_selected();
    scene.go("a-note", now, true);
    scene.drop_held();
    assert!(scene.find.is_none());
    assert!(said(&scene).1 && said(&scene).0.contains("Link it from a thought file instead"), "{:?}", said(&scene));

    // A held thought that's gone is let go of, not linked.
    scene.hold = Some("no-such-thought".into());
    scene.go("macy", now, true);
    scene.drop_held();
    assert!(scene.find.is_none() && scene.hold.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn writing_the_text_in_the_window() {
    let dir = delve::testdir::TestDir::new("scene-edit");
    std::fs::create_dir_all(dir.join("thoughts")).unwrap();
    std::fs::write(dir.join("README.md"), "# Research\n\n## Index\n\n### Things\n- [a note](a-note.md): x\n").unwrap();
    std::fs::write(dir.join("a-note.md"), "# A note\n\nText.\n").unwrap();
    let macy = "---\n# keep me\ntitle: Macy\nstatus: proposed\n---\nBody.\n";
    std::fs::write(dir.join("thoughts/macy.md"), macy).unwrap();
    std::fs::write(dir.join("thoughts/wiener.md"), "---\ntitle: Norbert Wiener\n---\n").unwrap();
    let file = |id: &str| std::fs::read_to_string(dir.join(format!("thoughts/{id}.md"))).unwrap_or_default();
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());

    // Notes and the README can't be written here.
    scene.go("a-note", now, true);
    scene.start_edit();
    assert!(scene.edit.is_none());
    assert!(scene.said.as_ref().unwrap().text.contains("long note"));

    // A proposed thought can. Type, pick a name after [[, Esc saves.
    scene.go("macy", now, true);
    scene.start_edit();
    scene.edit_with(|e, t| e.insert(t, " See [[norb"));
    assert!(scene.pick_open());
    assert_eq!(scene.pick_results(), vec![("wiener".to_string(), "Norbert Wiener".to_string())]);
    assert!(scene.pick_enter());
    scene.edit_with(|e, t| {
        e.enter(t);
        e.insert(t, "Second line.");
    });
    // The 2-second reload doesn't touch the text being typed.
    scene.reload();
    assert_eq!(scene.edit.as_ref().unwrap().text(), "Body. See [[Norbert Wiener]]\nSecond line.");
    assert!(scene.end_edit());
    assert!(scene.edit.is_none());
    assert_eq!(file("macy"), "---\n# keep me\ntitle: Macy\nstatus: proposed\njumps:\n  - wiener\n---\nBody. See [[Norbert Wiener]]\nSecond line.\n");
    assert!(scene.said.as_ref().unwrap().text.starts_with("Saved \"Macy\". Linked 1"));
    // The whole session is one undo.
    scene.undo();
    assert_eq!(file("macy"), macy);

    // Nothing changed: nothing written.
    scene.start_edit();
    assert!(scene.end_edit());
    assert!(scene.said.as_ref().unwrap().text.starts_with("No changes"));

    // Changed on disk while writing: not saved, the text stays, focus stays.
    scene.start_edit();
    scene.edit_with(|e, t| e.insert(t, " Mine."));
    let theirs = format!("{macy}An agent's line.\n");
    std::fs::write(dir.join("thoughts/macy.md"), &theirs).unwrap();
    scene.reload();
    scene.go("wiener", now, true);
    assert_eq!(scene.focus, "macy", "moving away waits for the text to be saved");
    assert!(scene.edit.as_ref().is_some_and(|e| e.conflict && e.text() == "Body. Mine."));
    assert_eq!(file("macy"), theirs);
    // Ctrl+S asks, then saves anyway; Ctrl+Z puts their version back.
    scene.edit_save();
    assert!(scene.edit.is_some() && file("macy") == theirs, "the first press only asks");
    scene.edit_save();
    assert!(scene.edit.is_none());
    assert!(file("macy").ends_with("---\nBody. Mine.\n"));
    scene.undo();
    assert_eq!(file("macy"), theirs);

    // Moving away saves.
    scene.reload();
    scene.start_edit();
    scene.edit_with(|e, t| e.insert(t, " More."));
    scene.go("wiener", now, true);
    assert_eq!(scene.focus, "wiener");
    assert!(file("macy").ends_with("An agent's line. More.\n"), "{}", file("macy"));

    // After a failed save, the next Esc tries again first: a brief
    // failure (a sync had the file away for a moment) still saves.
    scene.go("macy", now, true);
    scene.start_edit();
    scene.edit_with(|e, t| e.insert(t, " Retried."));
    scene.edit.as_mut().unwrap().failed = Some("the file was briefly missing".into());
    assert!(edit_conflict(&scene.edit), "shown as not saved");
    assert!(scene.end_edit());
    assert!(file("macy").ends_with(" More. Retried.\n"), "{}", file("macy"));

    // Failed, then the file comes back different: shown as a conflict,
    // not "Esc keeps a copy" (which a changed file would never reach).
    scene.reload();
    scene.start_edit();
    scene.edit_with(|e, t| e.insert(t, " Mine again."));
    scene.edit.as_mut().unwrap().failed = Some("the thought was gone".into());
    std::fs::write(dir.join("thoughts/macy.md"), format!("{}Back, changed.\n", file("macy"))).unwrap();
    assert!(!scene.end_edit());
    let edit = scene.edit.as_ref().unwrap();
    assert!(edit.failed.is_none() && edit.conflict, "a conflict, not a failure");
    scene.edit_save();
    scene.edit_save();
    assert!(scene.edit.is_none() && file("macy").ends_with(" Mine again.\n"), "{}", file("macy"));

    // The thought is archived (by an agent, a sync) while being written:
    // saving can't work, so the second Esc keeps a copy and stops.
    scene.unsaved = dir.join("unsaved");
    scene.go("wiener", now, true);
    scene.start_edit();
    scene.edit_with(|e, t| e.insert(t, " Keep me."));
    let g = graph::load(&dir);
    write::archive(&dir, &g, "wiener").unwrap();
    scene.reload();
    assert!(!scene.end_edit(), "the first try says why");
    assert!(scene.edit.is_some());
    assert!(scene.end_edit(), "the second keeps a copy");
    assert!(scene.edit.is_none());
    let kept: Vec<_> = std::fs::read_dir(dir.join("unsaved")).unwrap().flatten().collect();
    assert_eq!(kept.len(), 1);
    assert!(std::fs::read_to_string(kept[0].path()).unwrap().ends_with(" Keep me."));
    assert!(scene.said.as_ref().unwrap().text.contains("kept in"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A small folder for the foundation's window tests: a claim with three
/// children, a long page, and a page with a label.
fn foundation_folder(name: &str) -> delve::testdir::TestDir {
    let dir = delve::testdir::TestDir::new(&format!("foundation-{name}"));
    std::fs::create_dir_all(dir.join("thoughts")).unwrap();
    std::fs::write(dir.join("README.md"), "# Research\n").unwrap();
    std::fs::write(dir.join("thoughts/claim.md"), "---\ntitle: Claim\nlabel: DOCUMENTED\nchildren:\n  - alpha | DOCUMENTED\n  - beta | DISPUTED\n  - gamma\n---\nBody.\n").unwrap();
    for (id, title) in [("alpha", "Alpha"), ("beta", "Beta"), ("gamma", "Gamma")] {
        std::fs::write(dir.join(format!("thoughts/{id}.md")), format!("---\ntitle: {title}\n---\n")).unwrap();
    }
    std::fs::write(dir.join("thoughts/long-page.md"), "---\ntitle: Long page\n---\nA long note.\n").unwrap();
    dir
}

#[test]
fn the_preview_follows_the_selection_and_a_click_opens_it() {
    let dir = foundation_folder("preview");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.resize(2560.0, 1400.0, 1.0);
    scene.go("claim", now, true);
    let r = scene.layout.preview.expect("room under three children at 2560");
    assert!(scene.preview_page().is_none(), "nothing selected: the hint");
    // Down goes to the child nearest the hub (the middle one).
    scene.step(Dir::Down);
    assert_eq!(scene.preview_page().map(|(g, n)| (g, n.id)), Some((Group::Children, "beta".to_string())));
    scene.step(Dir::Left);
    assert_eq!(scene.preview_page().map(|(_, n)| n.id), Some("alpha".to_string()));
    assert_eq!(scene.preview_page().map(|(_, n)| n.id), scene.selected_id(scene.selection));
    // A click in it opens that page, like its cell.
    let (x, y) = r.mid();
    scene.click(x, y, now);
    assert_eq!(scene.focus, "alpha");
    // The centre selected: nothing to open.
    if let Some(r) = scene.layout.preview {
        scene.click(r.mid().0, r.mid().1, now);
    }
    assert_eq!(scene.focus, "alpha");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cells_excerpt_is_its_first_paragraph_in_plain_words() {
    let g = crate::graph::Graph::default();
    let body = "## Heading\n\nThe **first** line, with [[Some Page]] and [a link](https://x.org).\nStill it.\n\nSecond paragraph.";
    assert_eq!(preview::excerpt(&g, body), "The first line, with Some Page and a link. Still it.");
    assert_eq!(preview::excerpt(&g, "```\ncode\n```\n- a list item"), "a list item");
    assert_eq!(preview::excerpt(&g, ""), "");
    assert_eq!(preview::excerpt(&g, "Not [a link] here"), "Not [a link] here");
    assert_eq!(preview::excerpt(&g, "![A photo](p.png) Then words."), "A photo Then words.");
    // `![[x.pdf]]` (a file, 10.2a): its name alone, like an image's words.
    assert_eq!(preview::excerpt(&g, "The scan ![[x.pdf]] and [[B]]."), "The scan x.pdf and B.");
}

#[test]
fn a_cells_words_skip_the_lead_in_grades_and_citations() {
    let g = crate::graph::Graph::default();
    let body = "- **What the book says** [primary, full text] (1): Diane Linkletter, Lenny Bruce (2, 4) and others [summary].";
    assert_eq!(preview::cell_excerpt(&g, body), "Diane Linkletter, Lenny Bruce and others.");
    assert_eq!(preview::cell_excerpt(&g, "**What the book says** `[primary, full text]` (1): Diane `[x]` died."), "Diane died.");
    assert_eq!(preview::cell_excerpt(&g, "**True:** the canyon had a film studio (1)."), "the canyon had a film studio.");
    // A bold claim without a colon is the page's own words: kept.
    assert_eq!(preview::cell_excerpt(&g, "**DOCUMENTED that he was born in 1960** [primary] (5)."), "DOCUMENTED that he was born in 1960.");
    assert_eq!(preview::cell_excerpt(&g, "Born (in Ohio) in [[1960]]."), "Born (in Ohio) in 1960.");
    // Years aren't citations; a plain aside doesn't stop later ones going.
    assert_eq!(preview::cell_excerpt(&g, "**Wiener warns** (1950), then (2016–2023)."), "Wiener warns (1950), then (2016–2023).");
    assert_eq!(preview::cell_excerpt(&g, "Diane (daughter of Art) died in 1969 (2)."), "Diane (daughter of Art) died in 1969.");
    // Timestamped citations.
    assert_eq!(preview::cell_excerpt(&g, "**What the film says** (1, 1:27:32): the studio (1, 0:58–1:02) shot it."), "the studio shot it.");
    // A link after a lead-in is the words, not a grade.
    assert_eq!(preview::cell_excerpt(&g, "**Tibet:** [[Blavatsky spent years]] there."), "Blavatsky spent years there.");
    assert_eq!(preview::cell_excerpt(&g, "**Source:** [The book](https://x.org) says so."), "The book says so.");
    assert_eq!(preview::cell_excerpt(&g, ""), "");
}

/// A card's excerpt shows a file-name page link as the page's title
/// (polish 3c; lands with the code: `cell_excerpt` takes the graph now).
#[test]
fn a_cells_excerpt_shows_a_page_links_title() {
    let (scene, _dir) = page_link_scene("pl-excerpt");
    let body = "Read [faith-and-awareness.md](faith-and-awareness.md) first.";
    assert_eq!(preview::cell_excerpt(&scene.graph, body), "Read Faith and awareness first.");
    assert_eq!(preview::excerpt(&scene.graph, body), "Read Faith and awareness first.");
}

#[test]
fn zooming_in_hits_through_the_camera_and_motion_off_cuts() {
    let dir = foundation_folder("zoom");
    let start = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.resize(1440.0, 900.0, 1.0);
    scene.go("claim", start, true);
    scene.motion = true;
    let cell = scene.cell_of("alpha").expect("alpha is on the die");
    let later = start + Duration::from_secs(2);
    scene.go("alpha", later, true);
    // Just started: the new die is drawn inside alpha's old cell, so
    // its hub is hit there, through the camera, not where it'll end up.
    assert!(scene.animating(later));
    let camera = scene.zoom_camera(later).expect("zooming");
    let hub = scene.layout.hub;
    let at = camera.apply([hub.mid().0, hub.mid().1]);
    assert!(cell.contains(at[0], at[1]), "the hub starts inside the picked cell");
    assert_eq!(scene.hit_die(at[0], at[1], later), Some(Selection::Center));
    // Done: plain hits again.
    let done = later + ZOOM + Duration::from_millis(10);
    assert!(!scene.animating(done));
    assert_eq!(scene.view(done).cameras[0], Camera::IDENTITY);
    assert_eq!(scene.hit_die(hub.mid().0, hub.mid().1, done), Some(Selection::Center));
    // Backspace zooms out; nothing on the old die is picked meanwhile.
    scene.back(done);
    assert!(scene.zoom.as_ref().is_some_and(|z| z.out));
    assert_eq!(scene.hit_die(10.0, 10.0, done), None);
    // Motion off: a plain cut, no camera, no pulses.
    scene.motion = false;
    scene.go("beta", done, true);
    assert!(!scene.animating(done));
    assert_eq!(scene.view(done), View::default());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn made_up_cards_offer_keep_all_and_grow_the_board() {
    let dir = foundation_folder("cards");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.go("claim", now, true);
    let empty = scene.board_height();
    scene.fake_card("expand-running").unwrap();
    let running = scene.board.agents.cards[0].id.clone();
    assert!(!scene.keepable(&running), "nothing to keep while it runs");
    scene.fake_card("ask-done").unwrap();
    let done = scene.board.agents.cards[0].id.clone();
    assert!(scene.keepable(&done));
    assert!(scene.board_height() > empty);
    // A free agent's card never offers it.
    scene.fake_card("agent-done").unwrap();
    assert!(!scene.keepable(&scene.board.agents.cards[0].id.clone()));
    assert!(scene.fake_card("expand-later").is_err());
    // Keep all reads the run's record fresh: a made-up run has none on
    // disk, so it says so and writes nothing.
    scene.press(Button::Keep(done.clone()), now);
    assert!(scene.said.as_ref().is_some_and(|s| s.error));
    assert!(scene.undo.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The `saved` shots' busy board: 3 finished cards, 1 running agent,
/// labels waiting.
#[test]
fn a_busy_board_has_three_done_one_running_and_labels_waiting() {
    let dir = foundation_folder("busy");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.go("claim", Instant::now(), true);
    let empty = scene.board_height();
    scene.shot_busy().unwrap();
    let cards = &scene.board.agents.cards;
    assert_eq!(cards.len(), 4);
    assert_eq!(cards.iter().filter(|c| c.state == State::Done).count(), 3, "three finished");
    let running: Vec<_> = cards.iter().filter(|c| c.state == State::Running).collect();
    assert_eq!(running.len(), 1, "one running");
    assert_eq!(running[0].mode, agents::RunMode::Free, "an agent");
    let waiting = scene.board.records.values().flat_map(|r| &r.labels).filter(|l| l.waiting).count();
    assert!(waiting > 0, "labels waiting");
    assert!(scene.board_height() > empty);
    assert!(scene.undo.is_empty(), "nothing written");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_ask_and_agent_boxes_are_separate() {
    let dir = foundation_folder("boxes");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.start_ask_box();
    assert_eq!(scene.find.as_ref().map(|f| f.mode), Some(Mode::Ask));
    scene.start_agent_box();
    assert_eq!(scene.find.as_ref().map(|f| f.mode), Some(Mode::Agent));
    assert!(scene.find_results().is_empty(), "no rows under either");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn children_sort_for_first_then_plain_then_against() {
    let dir = foundation_folder("stance");
    let now = Instant::now();
    let file = || std::fs::read_to_string(dir.join("thoughts/claim.md")).unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.go("claim", now, true);
    let order = |scene: &Scene| scene.list(Group::Children).iter().map(|n| n.id.clone()).collect::<Vec<_>>();
    assert_eq!(order(&scene), ["alpha", "beta", "gamma"], "by title with no stances");
    // Stances as written in the file.
    std::fs::write(dir.join("thoughts/claim.md"), "---\ntitle: Claim\nlabel: DOCUMENTED\nchildren:\n  - alpha | against | DOCUMENTED\n  - beta | DISPUTED\n  - gamma | for\n---\nBody.\n").unwrap();
    scene.reload();
    assert_eq!(order(&scene), ["gamma", "beta", "alpha"]);
    // The centre counts them.
    assert!(scene.center_parts().iter().any(|(p, _)| p == "1 for · 1 against"), "{:?}", scene.center_parts());
    // The stance key steps none → for → against → none, and is only for children.
    assert_eq!(next_stance(Stance::None), Stance::For);
    assert_eq!(next_stance(Stance::For), Stance::Against);
    assert_eq!(next_stance(Stance::Against), Stance::None);
    scene.selection = Selection::Center;
    scene.cycle_stance();
    assert!(scene.said.as_ref().unwrap().error);
    // On beta: it's written for, moves up among the fors, and stays selected.
    scene.selection = Selection::Cell(Group::Children, 1);
    assert_eq!(scene.selected_id(scene.selection).as_deref(), Some("beta"));
    scene.cycle_stance();
    let said = scene.said.as_ref().unwrap();
    assert!(!said.error, "{}", said.text);
    assert!(file().contains("\n  - beta | for | DISPUTED\n"), "{}", file());
    assert!(file().contains("\n  - alpha | against | DOCUMENTED\n  - beta | for | DISPUTED\n  - gamma | for\n"), "the rest unchanged: {}", file());
    assert_eq!(order(&scene), ["beta", "gamma", "alpha"]);
    assert_eq!(scene.selected_id(scene.selection).as_deref(), Some("beta"));
    assert!(scene.center_parts().iter().any(|(p, _)| p == "2 for · 1 against"), "{:?}", scene.center_parts());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_review_list_confirms_removes_and_goes() {
    let dir = foundation_folder("review");
    let now = Instant::now();
    // An agent's own label, and one on a link, as written in the file.
    let agent = "---\ntitle: Claim\nlabel: agent: DOCUMENTED\nchildren:\n  - alpha | DOCUMENTED\n  - beta | agent: DISPUTED\n  - gamma\n---\nBody.\n";
    let write_agent = || std::fs::write(dir.join("thoughts/claim.md"), agent).unwrap();
    write_agent();
    let mut scene = Scene::new(dir.to_path_buf());
    let file = |id: &str| std::fs::read_to_string(dir.join(format!("thoughts/{id}.md"))).unwrap();
    scene.start_review();
    assert_eq!(
        scene.review_rows(),
        // No sources: weak, its link's row too (the claim writes it).
        vec![ReviewRow { page: "claim".into(), other: None, label: Label::Documented, model: None, merge: false, keep: false, group: ReviewGroup::Weak }, ReviewRow { page: "claim".into(), other: Some("beta".into()), label: Label::Disputed, model: None, merge: false, keep: false, group: ReviewGroup::Weak }],
        "grouped by page, its own label first"
    );
    assert_eq!(scene.find_results()[1].1, "Claim → Beta");

    // Tab goes to the page, the link's other end selected, and closes the list.
    scene.find.as_mut().unwrap().chosen = 1;
    scene.review_go(now);
    assert!(scene.find.is_none());
    assert_eq!(scene.focus, "claim");
    assert_eq!(scene.selected_id(scene.selection).as_deref(), Some("beta"));

    // Enter confirms: the page's own label loses its agent mark.
    let mut scene = Scene::new(dir.to_path_buf());
    scene.start_review();
    scene.review_confirm();
    let said = scene.said.as_ref().unwrap();
    assert!(!said.error, "{}", said.text);
    assert!(file("claim").contains("label: DOCUMENTED\n"), "{}", file("claim"));
    assert!(file("claim").contains("beta | agent: DISPUTED"), "the link's label still waits");
    assert_eq!(scene.review_rows().len(), 1);

    // Delete takes the label away, the list stays open, and Ctrl+Z puts it back.
    write_agent();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.start_review();
    scene.review_remove();
    assert!(!file("claim").contains("label:"), "{}", file("claim"));
    assert!(scene.find.is_some(), "the list stays open");
    assert_eq!(scene.review_rows().len(), 1, "only the link's label is left");
    scene.undo();
    assert!(file("claim").contains("label: agent: DOCUMENTED"), "{}", file("claim"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_lens_fades_pages_and_finds_inside_it_first() {
    let dir = foundation_folder("lens");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens_file = dir.join("state/lens");
    for (id, subject) in [("alpha", "science"), ("beta", "history"), ("gamma", "history")] {
        scene.graph.thoughts.get_mut(id).unwrap().subjects = vec![subject.into()];
    }
    // All, the subjects, then "made by" (no model is named here: the user only).
    assert_eq!(scene.find_results_for(Mode::Lens, ""), vec![(String::new(), "All".to_string()), ("history".into(), "history".into()), ("science".into(), "science".into()), (LENS_USER.into(), "Made by you".into())]);
    scene.set_lens(None);
    let ids = |scene: &Scene| scene.find_results_for(Mode::Go, "a").into_iter().map(|(id, _)| id).collect::<Vec<_>>();
    assert_eq!(ids(&scene)[..2], ["alpha", "beta"], "no lens: the usual order");
    assert!(scene.in_lens(scene.graph.get("beta").unwrap()));
    scene.set_lens(Some("history".into()));
    assert_eq!(ids(&scene)[..2], ["beta", "gamma"], "inside the lens first");
    assert!(!scene.in_lens(scene.graph.get("alpha").unwrap()));
    assert!(!scene.in_lens(scene.graph.get("claim").unwrap()), "no subjects: outside");
    // Kept for next time; All takes the file away.
    assert_eq!(read_lens(&scene.lens_file).as_deref(), Some("history"));
    scene.set_lens(None);
    assert!(!scene.lens_file.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_lens_file_missing_or_unreadable_means_all() {
    let dir = delve::testdir::TestDir::new("lens");
    assert_eq!(read_lens(&dir.join("missing")), None);
    assert_eq!(read_lens(&dir), None, "a folder can't be read as text");
    std::fs::write(dir.join("blank"), "  \n").unwrap();
    assert_eq!(read_lens(&dir.join("blank")), None);
    std::fs::write(dir.join("all"), "All\n").unwrap();
    assert_eq!(read_lens(&dir.join("all")), None);
    write_lens(&dir.join("deep/lens"), Some("science")).unwrap();
    assert_eq!(read_lens(&dir.join("deep/lens")).as_deref(), Some("science"));
    write_lens(&dir.join("deep/lens"), None).unwrap();
    write_lens(&dir.join("deep/lens"), None).expect("removing a missing file is fine");
    // A file in the way of the folder: the write fails and says so.
    assert!(write_lens(&dir.join("blank/lens"), Some("x")).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ctrl_e_writes_a_long_page() {
    let dir = foundation_folder("long");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.go("long-page", now, true);
    scene.graph.thoughts.get_mut("long-page").unwrap().long = true;
    scene.relayout();
    assert!(scene.center_parts().iter().any(|(p, _)| p == "NOTE"), "it looks like a note");
    scene.start_edit();
    assert!(scene.edit.is_some(), "{:?}", scene.said.as_ref().map(|s| s.text.clone()));
    scene.edit_with(|e, t| e.insert(t, " More."));
    assert!(scene.end_edit());
    assert!(std::fs::read_to_string(dir.join("thoughts/long-page.md")).unwrap().ends_with("A long note. More.\n"));
    // The README root still can't be written.
    scene.go(graph::ROOT, now, true);
    scene.start_edit();
    assert!(scene.edit.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A library, as `delve migrate` lays it out: the README root, `pages/`
/// with a topic, a real long page, a claim whose parent link is an
/// agent's DISPUTED, and a page with an agent's jump label.
fn library_folder(name: &str) -> delve::testdir::TestDir {
    let dir = delve::testdir::TestDir::new(&format!("library-window-{name}"));
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
    let pages = [
        ("topic", "---\ntitle: Topic\nsubjects: [history]\nparents:\n  - library\n---\nA topic.\n"),
        ("long-page", "---\ntitle: Long page\nlong: true\nparents:\n  - topic\n---\n# Long page\n\nA long note.\n\n## Sources\n- A book (1950), p. 1\n"),
        ("claim", "---\ntitle: Claim\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - one\nparents:\n  - topic | agent: DISPUTED | 1\n---\nA claim.\n"),
        ("other", "---\ntitle: Other\njumps:\n  - claim | agent: FALSE\n---\nOther.\n"),
        ("hunch", "---\ntitle: Hunch\nkind: hunch\nparents:\n  - topic\n---\nA hunch.\n"),
        ("work", "---\ntitle: Work\nkind: work\nformat: book\nby: Someone\nparents:\n  - topic\n---\nA book.\n"),
    ];
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    dir
}

#[test]
fn attention_motions_ask_for_frames_only_while_they_play() {
    let dir = library_folder("attention");
    let start = Instant::now();
    let ms = |n: u64| start + Duration::from_millis(n);
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    // No idle pulse, and no ripple from the pointer: just these motions.
    scene.settings = crate::settings::Settings { ripple: crate::settings::Style::Off, idle_pulse: false, ..Default::default() };
    scene.resize(1440.0, 900.0, 1.0);
    scene.motion = true;
    scene.ambient = true;
    scene.go("topic", start, true);
    // Arriving: the ring waits for the zoom, plays once, then nothing.
    assert_eq!(scene.arrived.as_ref().and_then(|(_, came)| came.clone()).as_deref(), Some(graph::ROOT));
    assert!(scene.attention_busy(ms(100)), "waiting for the zoom to land");
    assert!(scene.attention_busy(ms(500)));
    assert!(!scene.attention_busy(ms(900)), "landed, glowed, done");
    assert_eq!(scene.next_frame(ms(900)), None, "nothing moves: wait for input");
    // The selection glides from the hub to the card, 0.12 s, then lands.
    scene.note_selection(ms(1000));
    scene.step(Dir::Down);
    assert!(matches!(scene.selection, Selection::Cell(Group::Children, _)));
    scene.note_selection(ms(1000));
    let mid = scene.glide_rect(ms(1060)).expect("gliding");
    let to = scene.selection_rect().unwrap();
    assert!(mid != to && scene.attention_busy(ms(1060)));
    assert_eq!(scene.next_frame(ms(1060)), Some(ms(1060)), "every frame while it glides");
    assert!(scene.glide_rect(ms(1130)).is_none() && !scene.attention_busy(ms(1130)), "landed");
    // A card pointed at: its way home fades in, then holds still.
    let card = scene.selection;
    scene.hover_lit.set(Some(card), ms(2000), true);
    assert!(scene.attention_busy(ms(2060)));
    assert!(!scene.attention_busy(ms(2200)), "held: no frames while it stays lit");
    scene.hover_lit.set(None, ms(3000), true);
    assert!(scene.attention_busy(ms(3060)) && !scene.attention_busy(ms(3200)));
    // A new page: nothing lit carries over, and the selection appears (no glide).
    scene.hover_lit.set(Some(card), ms(4000), true);
    scene.open_selected(ms(4000));
    assert!(scene.hover_lit.now(ms(4000)).is_none() && scene.glide.is_none());
    // A click goes into a card: the pointer is over the zooming new die,
    // so nothing on it lights (or dims the rest) until the pointer moves.
    scene.back(ms(4500));
    // The way back has landed: this click goes into a card.
    scene.zoom = None;
    let st = scene.layout.groups.iter().find_map(|g| g.stations.first().copied()).unwrap();
    let (x, y) = st.plate.mid();
    let before = scene.focus.clone();
    scene.click(x, y, Instant::now());
    assert_ne!(scene.focus, before, "the click went in");
    assert!(scene.zooming(Instant::now()));
    scene.point_at(x, y);
    assert!(scene.hover_lit.now(Instant::now()).is_none() && scene.hover_lit.wanted().is_none());
    // Motion off: no ring, no glide, nothing to wait for.
    scene.motion = false;
    scene.back(ms(5000));
    assert!(scene.arrived.is_none());
    scene.note_selection(ms(5000));
    scene.step(Dir::Down);
    scene.note_selection(ms(5000));
    assert!(scene.glide.is_none() && !scene.attention_busy(ms(5000)));
    scene.hover_lit.set(Some(scene.selection), ms(5000), scene.live());
    assert!(scene.hover_lit.now(ms(5000)).is_some_and(|(_, level)| level == 1.0), "lit at once");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn changes_while_watching_draw_in_relabel_and_blink_a_few_times() {
    let dir = library_folder("changes");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    // No idle pulse, and no ripple from the pointer: just these motions.
    scene.settings = crate::settings::Settings { ripple: crate::settings::Style::Off, idle_pulse: false, ..Default::default() };
    scene.resize(1440.0, 900.0, 1.0);
    scene.motion = true;
    scene.ambient = true;
    let t0 = Instant::now();
    scene.go("topic", t0, false);
    assert!(scene.drawing_in.is_empty(), "a new page's links don't draw in");
    scene.arrived = None;
    scene.zoom = None;
    // A page appears under the topic while you watch: its trace draws in, once.
    std::fs::write(dir.join("pages/fresh.md"), "---\ntitle: Fresh\nparents:\n  - topic\n---\nNew.\n").unwrap();
    scene.reload();
    let start = *scene.drawing_in.get("fresh").expect("the new card draws in");
    assert_eq!(scene.drawing_in.len(), 1, "only the new one");
    assert!(scene.attention_busy(start + Duration::from_millis(150)));
    assert!(!scene.attention_busy(start + crate::motion::DRAW_IN), "drawn: no more frames");
    // Ctrl+L on a child: its trace crossfades from the old build.
    scene.drawing_in.clear();
    let hunch = scene.list(Group::Children).iter().position(|n| n.id == "hunch").unwrap();
    scene.selection = Selection::Cell(Group::Children, hunch);
    scene.cycle_label();
    let (old, start) = *scene.relabels.get(&pair("topic", "hunch")).expect("the label change shows");
    assert_eq!(old, crate::silicon::Trace::None, "it was dashed (no label)");
    assert!(scene.attention_busy(start + Duration::from_millis(150)));
    assert!(!scene.attention_busy(start + crate::motion::RELABEL));
    // A NEW light blinks 3 times from when it first showed, then holds lit.
    let seen = scene.started + Duration::from_secs(600);
    scene.new_seen.insert("hunch".into(), seen);
    let (s, period, end) = scene.new_blink("hunch", seen + Duration::from_secs(1)).unwrap();
    assert!((s - 600.0).abs() < 1e-3);
    // Over by real time: after the clock wraps (66 min) it stays lit and still.
    assert_eq!(scene.new_blink("hunch", seen + Duration::from_secs(4)), None);
    assert_eq!(scene.new_blink("hunch", seen + Duration::from_secs_f32(crate::motion::CLOCK_WRAP + 1.0)), None);
    assert_eq!(end, Some(s + crate::motion::NEW_BLINKS * period));
    let moving = crate::motion::Moving { blinks: vec![(s, period, end)], ..Default::default() };
    assert!(crate::motion::wait(s + 1.0, &moving).is_some());
    assert_eq!(crate::motion::wait(s + 3.4, &moving), None, "lit and still after 3 blinks");
    // Motion off: no draw-in, no crossfade.
    scene.motion = false;
    std::fs::write(dir.join("pages/later.md"), "---\ntitle: Later\nparents:\n  - topic\n---\nNew.\n").unwrap();
    scene.reload();
    assert!(!scene.drawing_in.contains_key("later"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn find_lens_and_overflow_fade_and_nudge_once() {
    let dir = library_folder("polish");
    // Enough children under the topic that a small window can't show them all.
    for i in 0..24 {
        std::fs::write(dir.join(format!("pages/many-{i:02}.md")), format!("---\ntitle: Many {i:02}\nparents:\n  - topic\n---\nOne of many.\n")).unwrap();
    }
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.lens_file = dir.join("state/lens");
    // No idle pulse, and no ripple from the pointer: just these motions.
    scene.settings = crate::settings::Settings { ripple: crate::settings::Style::Off, idle_pulse: false, ..Default::default() };
    scene.resize(1100.0, 700.0, 1.0);
    scene.motion = true;
    scene.ambient = true;
    let t0 = Instant::now();
    let ms = |n: u64| t0 + Duration::from_millis(n);
    scene.go("topic", t0, false);
    scene.arrived = None;
    // Overflow: once the zoom lands, each side with more nudges once, 0.4 s.
    scene.note_overflow(ms(100));
    assert!(scene.nudges.is_empty(), "not while zooming");
    scene.zoom = None;
    scene.arrived = Some((ms(600), Some("macy".into())));
    scene.note_overflow(ms(1000));
    assert_eq!(scene.nudges.get(&Group::Children), Some(&(ms(600) + crate::motion::CAME_FROM)), "after the came-from glow");
    assert!(scene.attention_busy(ms(1100)), "frames keep coming through the wait");
    assert!(crate::motion::playing(ms(1200), ms(1100), crate::motion::NUDGE).is_none(), "nothing moves early");
    scene.arrived = None;
    scene.nudged.clear();
    scene.nudges.clear();
    scene.note_overflow(ms(1000));
    assert!(scene.nudges.contains_key(&Group::Children), "{:?}", scene.layout.groups.iter().map(|g| (g.group, g.rows(), g.rows_shown)).collect::<Vec<_>>());
    assert!(scene.attention_busy(ms(1200)));
    assert!(!scene.attention_busy(ms(1400)), "nudged once: no more frames");
    scene.note_overflow(ms(2000));
    assert!(!scene.attention_busy(ms(2100)), "only the first time on this page");
    // Ctrl+K with words: the rest fades back over 0.15 s, then holds.
    scene.find = Some(Find::with_query(Mode::Go, "many 0"));
    scene.note_find(ms(3000));
    assert!(scene.attention_busy(ms(3070)));
    assert!(!scene.attention_busy(ms(3200)), "held while Find is open");
    assert_eq!(scene.find_lit.now(ms(3200)).map(|(q, l)| (q.clone(), l)), Some(("many 0".to_string(), 1.0)));
    scene.find = None;
    scene.note_find(ms(4000));
    assert!(scene.attention_busy(ms(4070)) && scene.find_lit.now(ms(4070)).is_some(), "comes back over a moment");
    assert!(scene.find_lit.now(ms(4200)).is_none() && !scene.attention_busy(ms(4200)));
    // A lens change: cards fade to their new strength over 0.2 s (on the
    // real clock, so the made-up times above are put away first).
    scene.find_lit.clear();
    scene.nudges.clear();
    scene.set_lens(Some("history".into()));
    let (from, start) = scene.lens_change.clone().expect("the lens fades");
    assert_eq!(from, None, "from All");
    assert!(scene.attention_busy(start + Duration::from_millis(100)));
    assert!(!scene.attention_busy(start + crate::motion::LENS_FADE));
    // A new page: none of it carries over.
    scene.go(graph::ROOT, ms(5000), false);
    assert!(scene.nudged.is_empty() && scene.lens_change.is_none() && scene.find_lit.now(ms(5000)).is_none());
    // Motion off: nothing nudges or fades.
    scene.motion = false;
    scene.go("topic", ms(6000), false);
    scene.zoom = None;
    scene.note_overflow(ms(7000));
    assert!(scene.nudges.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_source_tick_names_its_source_and_the_way_home_follows_the_buses() {
    let dir = library_folder("sources");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.resize(1440.0, 900.0, 1.0);
    let t0 = Instant::now();
    // The claim's link to its parent cites the claim's own source 1.
    scene.go("claim", t0, false);
    let vias = scene.vias();
    // It's an agent's label (a hollow route): no ticks drawn, none to point at.
    assert!(vias.is_empty(), "{vias:?}");
    // Confirmed, it's documented with one tick: the claim's source 1.
    scene.graph.links.iter_mut().filter(|l| l.on == "claim").for_each(|l| l.label_by_agent = false);
    scene.graph.links.iter_mut().filter(|l| l.on == "claim").for_each(|l| l.label = Label::Documented);
    scene.relayout();
    let vias = scene.vias();
    assert_eq!(vias.len(), 1);
    assert_eq!((vias[0].3, vias[0].4), (Some(1), true), "the centre's own source 1");
    // Three ticks 4 px apart: pointing at each finds that one, not its neighbour.
    scene.graph.links.iter_mut().filter(|l| l.on == "claim").for_each(|l| {
        l.sources = 3;
        l.cites = vec![1, 2, 3];
    });
    scene.relayout();
    let vias = scene.vias();
    assert_eq!(vias.len(), 3);
    for v in &vias {
        assert_eq!(scene.via_at(v.2[0], v.2[1], t0 + Duration::from_secs(5)), Some((v.0, v.1)));
    }
    // From the topic, the same tick is the claim's source, not the topic's.
    scene.go("topic", t0, false);
    let vias = scene.vias();
    assert_eq!(vias.iter().map(|v| (v.3, v.4)).collect::<Vec<_>>(), vec![(Some(1), false), (Some(2), false), (Some(3), false)]);
    // Every card's way home ends on the page.
    for g in scene.layout.groups.clone() {
        for st in &g.stations {
            assert!(scene.layout.way_home(g.group, st.port).len() >= 2);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_idle_pulse_asks_for_frames_only_while_it_may_run() {
    let dir = library_folder("idle");
    let start = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.resize(1440.0, 900.0, 1.0);
    scene.go("topic", start, false);
    scene.motion = true;
    assert!(scene.has_buses(), "the topic has buses");
    // A shot (not ambient): nothing to redraw for.
    let settled = start + Duration::from_secs(1);
    scene.clock = Some(3.5);
    assert_eq!(scene.next_frame(settled), None, "a shot holds still");
    // The window: the buses breathe, 10 frames a second.
    scene.ambient = true;
    let wait = scene.next_frame(settled).expect("breathing").duration_since(settled).as_secs_f32();
    assert!((wait - 0.1).abs() < 0.01, "waits {wait}");
    // Another window has the keyboard, or P turned it off, or the desktop says no.
    scene.focused = false;
    assert_eq!(scene.next_frame(settled), None, "paused without focus");
    scene.focused = true;
    scene.hidden = true;
    assert_eq!(scene.next_frame(settled), None, "nothing while hidden");
    scene.hidden = false;
    // Lights blink only with the keyboard too (Wayland never says hidden).
    assert!(scene.blinking());
    scene.focused = false;
    assert!(!scene.blinking(), "unfocused: lights hold lit");
    scene.focused = true;
    scene.toggle_idle_pulse();
    assert!(!scene.settings.idle_pulse);
    let kept = |scene: &Scene| crate::settings::read(&scene.settings_file, &scene.pulse_file).idle_pulse;
    assert!(!kept(&scene), "kept off");
    assert_eq!(scene.next_frame(settled), None);
    scene.toggle_idle_pulse();
    assert!(kept(&scene));
    assert!(!scene.pulse_file.exists(), "the old pulse file is only read");
    scene.motion = false;
    assert_eq!(scene.next_frame(settled), None, "motion off: nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn no_dot_grid_no_ripple() {
    use crate::settings::{Settings, Style};
    let dir = library_folder("ripple-no-dots");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.settings = Settings { idle_pulse: false, ripple: Style::Both, ..Settings::default() };
    scene.resize(1440.0, 900.0, 1.0);
    scene.go("topic", Instant::now() - Duration::from_secs(10), false);
    scene.motion = true;
    scene.ambient = true;
    scene.theme = crate::themes::built_in_obsidian(crate::theme::Palette::Dark);
    assert!(!scene.theme.shape.dot_grid, "obsidian-dark draws no dot grid");
    scene.step(Dir::Down);
    assert!(!scene.ripple_busy(Instant::now()), "no dots: no ripple, no frames for it");
    scene.theme.shape.dot_grid = true;
    scene.step(Dir::Up);
    assert!(scene.ripple_busy(Instant::now()), "dots on: the step ripples");
}

#[test]
fn an_arrow_key_ripples_from_cell_to_cell() {
    use crate::settings::{Settings, Style};
    let dir = library_folder("ripple-keys");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.settings = Settings { idle_pulse: false, ripple: Style::Both, ..Settings::default() };
    scene.resize(1440.0, 900.0, 1.0);
    scene.go("topic", Instant::now() - Duration::from_secs(10), false);
    scene.motion = true;
    scene.ambient = true;
    assert_eq!(scene.selection, Selection::Center);
    let hub = scene.selection_rect().unwrap();
    scene.step(Dir::Down);
    assert_ne!(scene.selection, Selection::Center, "a child selected");
    let to = scene.selection_rect().unwrap();
    let now = Instant::now();
    assert!(scene.ripple_busy(now), "frames for the sweep");
    let later = now + crate::motion::GLIDE + Duration::from_millis(20);
    let v = scene.view(later).ripple;
    assert!(v.count > 0, "rings along the way");
    let (wx, wy) = (v.wake[0], v.wake[1]);
    assert!((wx - (to.x + to.w / 2.0)).abs() < 1.0 && (wy - (to.y + to.h / 2.0)).abs() < 1.0, "the wake on the new cell");
    assert!(v.rings[..v.count].iter().all(|r| r[1] >= hub.y + hub.h / 2.0 - 1.0), "between the hub and the child");
    // A step that goes nowhere: nothing new.
    let mut still = Scene::new(dir.to_path_buf());
    still.lens = None;
    still.settings = scene.settings;
    still.resize(1440.0, 900.0, 1.0);
    still.go("topic", Instant::now() - Duration::from_secs(10), false);
    still.motion = true;
    still.ambient = true;
    still.step(Dir::Up);
    still.step(Dir::Up);
    let rings = |s: &Scene, at: Instant| s.ripples.view(at, Style::Both, crate::settings::Strength::Faint, 1.0, ([0, 0, 0], 0.0), [0.0; 5]).count;
    let at = Instant::now() + Duration::from_millis(200);
    let before = rings(&still, at);
    assert!(before > 0, "the steps up rippled");
    let selection = still.selection;
    still.step(Dir::Up);
    assert_eq!(still.selection, selection, "already at the top");
    assert_eq!(rings(&still, at), before, "no new rings");
    // Motion off: none.
    let mut off = Scene::new(dir.to_path_buf());
    off.lens = None;
    off.settings = scene.settings;
    off.resize(1440.0, 900.0, 1.0);
    off.go("topic", Instant::now() - Duration::from_secs(10), false);
    off.ambient = true;
    off.motion = false;
    off.step(Dir::Down);
    assert!(!off.ripples.busy(Instant::now()), "motion off");
    // Esc back to the centre ripples too; Esc at the centre doesn't.
    let mut esc = Scene::new(dir.to_path_buf());
    esc.lens = None;
    esc.settings = scene.settings;
    esc.resize(1440.0, 900.0, 1.0);
    esc.go("topic", Instant::now() - Duration::from_secs(10), false);
    esc.motion = true;
    esc.ambient = true;
    esc.select_centre();
    assert!(!esc.ripples.busy(Instant::now()), "already at the centre: nothing");
    esc.step(Dir::Down);
    esc.ripples.clear();
    esc.select_centre();
    assert_eq!(esc.selection, Selection::Center);
    assert!(esc.ripples.busy(Instant::now()), "back to the centre: a sweep");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_ripple_asks_for_frames_only_while_it_fades() {
    use crate::settings::{Settings, Style};
    let dir = library_folder("ripple");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.settings = Settings { idle_pulse: false, ..Settings::default() };
    scene.resize(1440.0, 900.0, 1.0);
    // Arrived long ago, so the arrival's ring is over.
    scene.go("topic", Instant::now() - Duration::from_secs(10), false);
    scene.motion = true;
    scene.ambient = true;
    let rest = Instant::now() + Duration::from_secs(5);
    assert_eq!(scene.next_frame(rest), None, "the pointer still: no frames");
    // Moving over the empty die: a ring, frames while it fades, then none.
    let d = scene.layout.die;
    let (x, y) = (d.x + 30.0, d.bottom() - 30.0);
    assert!(scene.point_at(x, y), "a ring to draw");
    let now = Instant::now();
    assert!(scene.next_frame(now).is_some_and(|at| at <= now + Duration::from_millis(1)), "every frame while it spreads");
    assert!(scene.view(now).ripple.any(), "the shader gets it");
    assert!(scene.next_frame(now + crate::ripple::LIFE + Duration::from_millis(5)).is_none(), "faded: none");
    assert!(!scene.point_at(x, y), "the same place again: nothing new");
    // Motion off, a panel with the keys, or Off: nothing at all.
    let busy = |scene: &mut Scene, at: (f32, f32)| {
        scene.point_at(at.0, at.1);
        let now = Instant::now();
        scene.next_frame(now).is_some() || scene.view(now).ripple.any()
    };
    scene.motion = false;
    assert!(!busy(&mut scene, (x + 200.0, y)), "motion off");
    scene.motion = true;
    scene.keys_to_notes();
    assert!(scene.notes_have_keys());
    assert!(!busy(&mut scene, (x + 400.0, y)), "the notes have the keys");
    scene.keys_to_map();
    scene.dry = Some(Default::default());
    scene.toggle_chat();
    assert!(!busy(&mut scene, (x + 600.0, y)), "the chat is open");
    scene.toggle_chat();
    scene.settings_file = dir.join("state/settings");
    scene.toggle_settings();
    assert!(!busy(&mut scene, (x + 800.0, y)), "the settings are open");
    scene.toggle_settings();
    scene.settings.ripple = Style::Off;
    assert!(!busy(&mut scene, (x, y)), "Off");
    scene.settings.ripple = Style::Wake;
    assert!(busy(&mut scene, (x + 200.0, y)), "and back on: the wake");
    // A panel taking the keys while it fades stops it at once.
    scene.keys_to_notes();
    assert!(scene.next_frame(Instant::now()).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_scale_bar_goes_up_the_chain_and_back_down() {
    let dir = library_folder("depth");
    let mut scene = Scene::new(dir.to_path_buf());
    let t0 = Instant::now();
    let at = |n: u64| t0 + Duration::from_secs(n);
    assert_eq!((scene.depth(), scene.can_go_up(), scene.next_down()), (Some(0), false, None));
    scene.go("topic", at(1), true);
    scene.go("claim", at(2), true);
    assert_eq!(scene.path, ["library", "topic", "claim"]);
    assert_eq!(scene.depth(), Some(2));
    // Mid-zoom the bar does nothing.
    scene.up_to(0, at(2));
    assert_eq!(scene.focus, "claim");
    // A tick: up to Library, with Topic (the way up) lit there.
    scene.up_to(0, at(3));
    assert_eq!((scene.focus.as_str(), scene.depth()), ("library", Some(0)), "back at Library reads ×1");
    assert_eq!(scene.selected_id(scene.selection).as_deref(), Some("topic"));
    assert_eq!(scene.history.last().map(String::as_str), Some("claim"), "a move like any other, in history");
    // + comes back down the same way, a level at a time.
    scene.level_down(at(4));
    assert_eq!(scene.focus, "topic");
    assert_eq!(scene.next_down().map(String::as_str), Some("claim"));
    scene.level_up(at(5));
    assert_eq!(scene.focus, "library");
    scene.level_down(at(6));
    scene.level_down(at(7));
    assert_eq!((scene.focus.as_str(), scene.depth()), ("claim", Some(2)));
    assert_eq!(scene.next_down(), None);
    // Clicking into another page empties the way down.
    scene.level_up(at(8));
    assert!(scene.next_down().is_some());
    scene.go("hunch", at(9), true);
    assert_eq!(scene.next_down(), None);
    assert_eq!(scene.path, ["library", "topic", "hunch"], "a sibling: in through the shared parent");
    // Backspace stays history: back to Topic, not up the chain.
    scene.back(at(10));
    assert_eq!(scene.focus, "topic");
    // An orphan ("other" has no parents) has no depth and no way up.
    scene.go("other", at(11), true);
    assert_eq!((scene.depth(), scene.can_go_up()), (None, false));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_library_opens_on_its_root() {
    let dir = library_folder("root");
    let scene = Scene::new(dir.to_path_buf());
    assert!(scene.graph.problems.is_empty(), "{:?}", scene.graph.problems);
    assert_eq!(scene.focus, "library");
    let root = scene.thought();
    assert_eq!((root.id.as_str(), root.kind), ("library", Kind::Root));
    assert!(scene.graph.neighbours("library").children.iter().any(|n| n.id == "topic"), "the topic hangs off the root");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ctrl_e_keeps_a_long_pages_title_sources_and_frontmatter() {
    let dir = library_folder("long");
    let now = Instant::now();
    let path = dir.join("pages/long-page.md");
    let before = std::fs::read_to_string(&path).unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.go("long-page", now, true);
    assert!(scene.thought().long, "read as a long page");
    assert_eq!(scene.thought().sources, ["A book (1950), p. 1"], "its ## Sources fill the sources column");
    scene.start_edit();
    assert!(scene.edit.is_some(), "{:?}", scene.said.as_ref().map(|s| s.text.clone()));
    scene.edit_with(|e, t| {
        e.cursor_to(t, 2, 12);
        e.insert(t, " More.");
    });
    assert!(scene.end_edit());
    let after = std::fs::read_to_string(&path).unwrap();
    assert_eq!(after, before.replace("A long note.", "A long note. More."), "only the text line changed");
    assert!(after.starts_with("---\ntitle: Long page\nlong: true\nparents:\n  - topic\n---\n# Long page\n"), "{after}");
    assert!(after.ends_with("\n## Sources\n- A book (1950), p. 1\n"), "{after}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_review_list_in_a_library_writes_the_right_files() {
    let dir = library_folder("review");
    let file = |id: &str| std::fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.start_review();
    let rows = scene.review_rows();
    assert_eq!(
        rows,
        vec![
            // FALSE first, then the weak claim's link (Dec 1 2026's order).
            ReviewRow { page: "other".into(), other: Some("claim".into()), label: Label::False, model: None, merge: false, keep: false, group: ReviewGroup::False },
            ReviewRow { page: "claim".into(), other: Some("topic".into()), label: Label::Disputed, model: None, merge: false, keep: false, group: ReviewGroup::Weak },
        ]
    );
    // Enter on Claim → Topic: the claim's parent line loses its mark, nothing else changes.
    let other_before = file("other");
    let topic_before = file("topic");
    scene.find.as_mut().unwrap().chosen = 1;
    scene.review_confirm();
    assert!(!scene.said.as_ref().unwrap().error, "{}", scene.said.as_ref().unwrap().text);
    assert!(file("claim").contains("\nparents:\n  - topic | DISPUTED | 1\n"), "{}", file("claim"));
    assert_eq!((file("other"), file("topic")), (other_before, topic_before.clone()));
    assert_eq!(scene.review_rows().len(), 1);
    // Delete on what's left (Other → Claim): the jump keeps no label, in other.md.
    let claim_before = file("claim");
    scene.find.as_mut().unwrap().chosen = 0;
    scene.review_remove();
    assert!(!scene.said.as_ref().unwrap().error, "{}", scene.said.as_ref().unwrap().text);
    assert!(file("other").contains("\njumps:\n  - claim\n"), "{}", file("other"));
    assert_eq!((file("claim"), file("topic")), (claim_before, topic_before));
    assert!(scene.review_rows().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A merge mark shows in the review list as "DROP → KEEP", merge:
/// Enter merges (one undo step), Delete takes only the mark away.
#[test]
fn the_review_count_says_labels_and_merges_apart() {
    let row = |merge: bool| ReviewRow { page: "a".into(), other: merge.then(|| "b".to_string()), label: Label::None, model: None, merge, keep: false, group: if merge { ReviewGroup::Merge } else { ReviewGroup::Rest } };
    assert_eq!(Scene::review_count(&[row(false), row(false)], " · "), "2 LABELS AN AGENT SET");
    assert_eq!(Scene::review_count(&[row(true)], " · "), "1 MERGE AN AGENT PROPOSED");
    assert_eq!(Scene::review_count(&[row(false), row(true), row(true)], " · "), "1 LABEL AN AGENT SET · 2 MERGES");
}

/// Ctrl+R lists the pages an agent made that wait for Keep (Dec 3
/// 2026): Enter keeps one, Delete puts it back (to the archive), each
/// one undo step.
#[test]
fn the_review_list_keeps_or_puts_back_a_page_an_agent_made() {
    let dir = library_folder("keep-page");
    let file = |id: &str| std::fs::read_to_string(dir.join(format!("pages/{id}.md"))).ok();
    let made = "---\ntitle: Made\nkind: hunch\nfrom: agent\nparents:\n  - topic\n---\nAn agent's hunch.\n";
    let path = dir.join("pages/made.md");
    std::fs::write(&path, made).unwrap();
    let runs = dir.with_extension("agents");
    let _ = std::fs::remove_dir_all(&runs);
    let run = runs.join("1");
    std::fs::create_dir_all(&run).unwrap();
    std::fs::write(run.join("request.json"), serde_json::json!({ "request": "expand it", "research": dir.to_path_buf() }).to_string()).unwrap();
    crate::agents::keep_copies(&run, &[(path.clone(), None, Some(made.into()))]);
    let open = || {
        let mut scene = Scene::new(dir.to_path_buf());
        scene.board.agents = Agents::new(runs.clone(), dir.to_path_buf());
        scene.start_review();
        let at = scene.review_rows().iter().position(|r| r.keep && r.page == "made");
        (scene, at)
    };
    // Ctrl+R's list holds the page row.
    let (mut scene, at) = open();
    assert!(at.is_some(), "{:?}", scene.review_rows());
    // Enter on it keeps the page: its file loses `from: agent`, and the row leaves the list.
    scene.find.as_mut().unwrap().chosen = at.unwrap();
    scene.review_confirm();
    assert!(!scene.said.as_ref().unwrap().error, "{}", scene.said.as_ref().unwrap().text);
    assert!(!file("made").unwrap().contains("from: agent"), "{:?}", file("made"));
    assert!(!scene.review_rows().iter().any(|r| r.page == "made"), "{:?}", scene.review_rows());
    // Delete on it puts the page back: an agent-made page goes to the archive.
    std::fs::write(&path, made).unwrap();
    let (mut scene, at) = open();
    scene.find.as_mut().unwrap().chosen = at.expect("the page row again");
    scene.review_remove();
    assert!(!scene.said.as_ref().unwrap().error, "{}", scene.said.as_ref().unwrap().text);
    assert_eq!(file("made"), None);
    assert!(dir.join("archives/made.md").exists());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&runs);
}

#[test]
fn after_the_last_row_leaves_the_lit_row_is_the_one_delete_acts_on() {
    let dir = library_folder("keep-last");
    let made = |title: &str| format!("---\ntitle: {title}\nkind: hunch\nfrom: agent\nparents:\n  - topic\n---\nAn agent's hunch.\n");
    std::fs::write(dir.join("pages/zy-made.md"), made("Zy made")).unwrap();
    std::fs::write(dir.join("pages/zz-made.md"), made("Zz made")).unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.start_review();
    let rows = scene.review_rows();
    let last = rows.len() - 1;
    assert!(rows[last].keep && rows[last].page == "zz-made", "{rows:?}");
    scene.find.as_mut().unwrap().chosen = last;
    // Enter keeps the last row; it leaves the list.
    scene.review_confirm();
    assert!(!scene.said.as_ref().unwrap().error, "{}", scene.said.as_ref().unwrap().text);
    let rows = scene.review_rows();
    let chosen = scene.find.as_ref().unwrap().chosen;
    // The lit row (find.chosen) is a real row, the one Delete would act on.
    assert_eq!(chosen, rows.len() - 1, "lit row past the end");
    assert_eq!(scene.review_chosen().map(|r| r.page), rows.get(chosen).map(|r| r.page.clone()));
    // The same when the last row leaves behind the list's back (the
    // phone kept it, and the library reloads).
    let last = rows.len() - 1;
    assert!(rows[last].keep && rows[last].page == "zy-made", "{rows:?}");
    scene.find.as_mut().unwrap().chosen = last;
    std::fs::write(dir.join("pages/zy-made.md"), made("Zy made").replace("from: agent\n", "")).unwrap();
    scene.reload();
    let rows = scene.review_rows();
    let chosen = scene.find.as_ref().unwrap().chosen;
    assert_eq!(chosen, rows.len() - 1, "lit row past the end after a reload");
    assert_eq!(scene.review_chosen().map(|r| r.page), rows.get(chosen).map(|r| r.page.clone()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_review_list_shows_a_merge_and_confirms_or_removes_it() {
    let dir = library_folder("merge");
    let file = |id: &str| std::fs::read_to_string(dir.join(format!("pages/{id}.md"))).ok();
    let marked = "---\ntitle: Hunch\nkind: hunch\nmerge: agent claude/claude-opus-5-5: claim\nparents:\n  - topic\n---\nA hunch.\n";
    std::fs::write(dir.join("pages/hunch.md"), marked).unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.start_review();
    let merge = ReviewRow { page: "hunch".into(), other: Some("claim".into()), label: Label::None, model: Some("claude/claude-opus-5-5".into()), merge: true, keep: false, group: ReviewGroup::Merge };
    let rows = scene.review_rows();
    assert!(rows.contains(&merge), "{rows:?}");
    let at = rows.iter().position(|r| *r == merge).unwrap();
    assert!(scene.find_results_for(Mode::Review, "").iter().any(|(_, title)| title == "Hunch → Claim, merge"));
    // Delete: only the mark goes.
    scene.find.as_mut().unwrap().chosen = at;
    scene.review_remove();
    assert_eq!(file("hunch").as_deref(), Some("---\ntitle: Hunch\nkind: hunch\nparents:\n  - topic\n---\nA hunch.\n"));
    assert!(!scene.review_rows().iter().any(|r| r.merge));
    // Marked again, Enter merges: the hunch is archived; one Ctrl+Z puts it back.
    std::fs::write(dir.join("pages/hunch.md"), marked).unwrap();
    scene.reload();
    let at = scene.review_rows().iter().position(|r| *r == merge).unwrap();
    scene.find.as_mut().unwrap().chosen = at;
    scene.review_confirm();
    assert!(!scene.said.as_ref().unwrap().error, "{}", scene.said.as_ref().unwrap().text);
    assert_eq!(file("hunch"), None);
    assert!(dir.join("archives/hunch.md").exists());
    scene.undo();
    assert_eq!(file("hunch").as_deref(), Some(marked));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ctrl_slash_refuses_other_kinds_and_gives_a_claim_back() {
    let dir = library_folder("question");
    let now = Instant::now();
    let file = |id: &str| std::fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    for id in ["hunch", "work"] {
        let before = file(id);
        scene.go(id, now, true);
        scene.cycle_question();
        let said = scene.said.as_ref().unwrap();
        assert!(said.error && said.text.contains("can't be a question"), "{}", said.text);
        assert_eq!(file(id), before, "{id} untouched");
    }
    // A claim: open, answered, then back to a claim (not a plain thing).
    scene.go("claim", now, true);
    scene.cycle_question();
    assert_eq!(scene.thought().question, Some(Question::Open));
    assert!(file("claim").contains("\nwas: claim\n"), "{}", file("claim"));
    scene.cycle_question();
    assert_eq!(scene.thought().question, Some(Question::Answered));
    scene.cycle_question();
    assert_eq!((scene.thought().what, scene.thought().question), (What::Claim, None));
    assert!(file("claim").contains("\nkind: claim\n") && !file("claim").contains("was:"), "{}", file("claim"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn demo_marks_show_in_the_review_list() {
    let dir = foundation_folder("demo-review");
    let mut scene = Scene::new(dir.to_path_buf());
    assert!(scene.review_rows().is_empty(), "nothing in the files");
    scene.demo("claim", None, false);
    let rows = scene.review_rows();
    let opus = Some("claude/claude-opus-5-5".to_string());
    assert!(rows.contains(&ReviewRow { page: "claim".into(), other: None, label: Label::Documented, model: opus.clone(), merge: false, keep: false, group: ReviewGroup::Weak }), "{rows:?}");
    assert!(rows.contains(&ReviewRow { page: "claim".into(), other: Some("alpha".into()), label: Label::Documented, model: opus, merge: false, keep: false, group: ReviewGroup::Weak }), "{rows:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ctrl_enter_is_offered_for_an_agents_label() {
    let dir = library_folder("accept-hint");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.go("claim", now, true);
    assert!(!scene.thought().proposed, "not from an agent");
    assert!(scene.can_accept(&scene.focus.clone()), "its parent link is an agent's");
    // AI's buttons (its keys, in order) that only show when there's something to do.
    let offered = |scene: &Scene| -> Vec<String> {
        let groups = scene.bar_groups();
        groups
            .iter()
            .find(|g| g.tag == "AI")
            .expect("AI bank")
            .buttons()
            .flat_map(|b| b.keys.clone())
            .filter(|k| k == "Ctrl+Enter" || k == "Ctrl+Backspace")
            .collect()
    };
    assert_eq!(offered(&scene), ["Ctrl+Enter"], "nothing to put back on a user-made page");
    scene.graph.thoughts.get_mut("claim").unwrap().proposed = true;
    assert_eq!(offered(&scene), ["Ctrl+Enter", "Ctrl+Backspace"]);
    scene.selection = Selection::Cell(Group::Parents, 0);
    assert!(offered(&scene).is_empty(), "the topic has nothing to accept");
    scene.go("topic", now, true);
    assert!(!scene.can_accept(&scene.focus.clone()), "the link is written in claim.md, not here");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_work_link_opens_only_web_pages() {
    let dir = foundation_folder("work");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.go("alpha", now, true);
    assert_eq!(scene.work_link(), None);
    let set = |scene: &mut Scene, link: &str| scene.graph.thoughts.get_mut("alpha").unwrap().work = Some(graph::Work { format: "book".into(), by: "X".into(), link: link.into(), ..graph::Work::default() });
    set(&mut scene, "file:///etc/passwd");
    assert_eq!(scene.work_link(), None);
    set(&mut scene, " https://example.org/a ");
    assert_eq!(scene.work_link().as_deref(), Some("https://example.org/a"));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- the review box's width (Dec 1 2026: "Widen on big screens") ----

pub(super) use delve_render::shared_gpu::test_gpu as gpu;

/// The modes that share the find box, review last.
const BOX_MODES: [Mode; 8] = [Mode::Go, Mode::Add(Role::Child), Mode::Rename, Mode::Agent, Mode::Ask, Mode::Expand, Mode::Lens, Mode::Review];

/// In review mode the box is 560 px up to a 1100 px window (never wider
/// than the window less 40 px), and 900 to 1000 px at the user's 2548.
/// Every other mode keeps 560 at 2548.
#[test]
fn the_review_box_grows_on_big_screens_only() {
    for window in [480.0, 560.0, 600.0, 800.0, 1000.0, 1100.0] {
        assert_eq!(Scene::find_box_w(Mode::Review, window), 560.0f32.min(window - 40.0), "review at {window}");
    }
    let big = Scene::find_box_w(Mode::Review, 2548.0);
    assert!((900.0..=1000.0).contains(&big), "review at 2548: {big}");
    for mode in &BOX_MODES[..7] {
        let expect = if *mode == Mode::Go { 760.0 } else { 560.0 };
        assert_eq!(Scene::find_box_w(*mode, 2548.0), expect, "{mode:?} at 2548");
    }
    // Never narrower on a wider window.
    let mut last = 0.0;
    for window in (400..=3000).step_by(20) {
        let w = Scene::find_box_w(Mode::Review, window as f32);
        assert!(w >= last, "review at {window}: {w} < {last}");
        last = w;
    }
}

/// Two link rows of the review list's first group (Used), each end's
/// name long, an agent's label and its model, and a song using both.
fn review_width_scene(name: &str, w: f32, h: f32) -> (Scene, delve::testdir::TestDir) {
    let dir = delve::testdir::TestDir::new(&format!("review-width-{name}"));
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
    let pages = [
        ("topic", "---\ntitle: Topic\nparents:\n  - library\n---\nA topic.\n".to_string()),
        (
            "bullard",
            "---\ntitle: Bullard, Evidence outside the Gospels for a historical Jesus of Nazareth and his death\nkind: claim\nparents:\n  - topic\njumps:\n  - creed | agent claude/claude-opus-5-5: DISPUTED\n---\nA claim.\n".to_string(),
        ),
        ("creed", "---\ntitle: When does the earliest Christian creed, in 1 Corinthians 15, date from and who wrote it\nkind: claim\nparents:\n  - topic\n---\nA claim.\n".to_string()),
        (
            "tacitus",
            "---\ntitle: Tacitus, Annals 15.44 on Christus, executed under Pontius Pilate in the reign of Tiberius\nkind: claim\nparents:\n  - topic\njumps:\n  - bullard | agent claude/claude-opus-5-5: DOCUMENTED\n---\nA claim.\n".to_string(),
        ),
    ];
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    let mut scene = Scene::new(dir.to_path_buf());
    scene.dry = Some(Dry::default());
    scene.lens_file = dir.join("state/lens");
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.motion = false;
    scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(w, h, 1.0);
    scene.go("topic", Instant::now(), true);
    (scene, dir)
}

/// At the user's window a link row of the first group shows at least twice
/// as many characters of each page's name as at 560 px.
#[test]
fn the_wide_review_box_shows_twice_the_names() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let names_at = |w: f32| {
        let (mut scene, dir) = review_width_scene(&format!("names-{w}"), w, 1402.0);
        scene.start_review();
        let rows = scene.review_rows();
        assert!(rows.len() == 2 && rows.iter().all(|r| r.other.is_some()), "{rows:?}");
        scene.frame(&gpu, now);
        let names = scene.review.review_names.clone();
        let box_w = scene.find_box.expect("drawn").w;
        let _ = std::fs::remove_dir_all(&dir);
        (names, box_w)
    };
    // 560 px: the box as it was, on a window too narrow to grow it.
    let (narrow, narrow_w) = names_at(1100.0);
    assert_eq!(narrow_w, 560.0);
    let (wide, wide_w) = names_at(2548.0);
    assert!((900.0..=1000.0).contains(&wide_w), "{wide_w}");
    assert_eq!(narrow.len(), 2, "{narrow:?}");
    assert_eq!(wide.len(), 2, "{wide:?}");
    let chars = |s: &str| s.trim_start_matches("→ ").trim_end_matches('…').chars().count();
    for ((np, no), (wp, wo)) in narrow.iter().zip(&wide) {
        assert!(chars(wp) >= 2 * chars(np), "page: {wp:?} against {np:?}");
        assert!(chars(wo) >= 2 * chars(no), "other end: {wo:?} against {no:?}");
    }
}

/// The box stays centred at every width, and a click lands on the row
/// drawn under it. Other modes keep 560 at the user's window.
#[test]
fn the_wide_review_box_is_centred_and_its_clicks_land() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    for (w, h) in [(2548.0, 1402.0), (1440.0, 900.0), (1100.0, 900.0), (560.0, 480.0)] {
        let (mut scene, dir) = review_width_scene(&format!("click-{w}"), w, h);
        scene.start_review();
        scene.frame(&gpu, now);
        let b = scene.find_box.expect("drawn");
        assert!((b.x + b.w / 2.0 - w / 2.0).abs() < 0.5, "{w}: centred, {b:?}");
        assert_eq!(b.w, Scene::find_box_w(Mode::Review, w), "{w}");
        let found = scene.found.clone();
        assert!(!found.is_empty(), "{w}: rows drawn");
        for (k, (r, _)) in found.iter().enumerate() {
            assert!(r.x >= b.x && r.right() <= b.right(), "{w}: row {k} inside the box");
            let row = scene.review_rows()[scene.found_first + k].clone();
            // Near the right end, over the label's switch, and at the left.
            for x in [r.x + 4.0, r.x + r.w / 2.0, r.right() - 4.0] {
                scene.go("topic", now, true);
                scene.start_review();
                scene.frame(&gpu, now);
                scene.click(x, r.y + r.h / 2.0, now);
                assert!(scene.find.is_none(), "{w}: the click chose a row");
                assert_eq!(scene.focus, row.page, "{w}: row {k} at x {x}");
                let other = row.other.clone().unwrap();
                assert_eq!(scene.selected_id(scene.selection).as_deref(), Some(other.as_str()), "{w}: row {k}");
            }
        }
        if w == 2548.0 {
            for mode in &BOX_MODES[..7] {
                scene.find = Some(Find::new(*mode));
                scene.frame(&gpu, now);
                let expect = if *mode == Mode::Go { 760.0 } else { 560.0 };
                assert_eq!(scene.find_box.map(|b| b.w), Some(expect), "{mode:?} drawn at 2548");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Refactor 3d: `scene.rs` keeps the `Scene` struct and the map; Find,
/// the Ctrl+E editor and the shots' motion fixtures live in their own
/// files under `src/scene/`, and `scene.rs` holds none of them.
#[test]
fn find_the_editor_and_the_motion_fixtures_have_their_own_files() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let scene = std::fs::read_to_string(root.join("src/scene.rs")).unwrap();
    let lines = scene.lines().count();
    assert!(lines < 1200, "src/scene.rs is {lines} lines; under 1,200 after the split");
    for (file, item) in [("find.rs", "fn find_quads("), ("edit_pane.rs", "fn start_edit("), ("motion_shot.rs", "fn pretend_motion(")] {
        let text = std::fs::read_to_string(root.join("src/scene").join(file)).unwrap_or_default();
        assert!(text.contains(item), "src/scene/{file} holds `{item}`");
        assert!(!scene.contains(item), "src/scene.rs still holds `{item}`");
    }
}

/// `struct Scene`'s own fields, by name, from its source: each line at
/// one indent that reads `name:` or `pub name:` / `pub(...) name:`.
fn scene_fields() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let scene = std::fs::read_to_string(root.join("src/scene.rs")).unwrap();
    let body = scene.split_once("pub struct Scene {").expect("src/scene.rs declares `pub struct Scene`").1;
    let body = body.split_once("\n}").expect("`struct Scene` ends").0;
    let mut fields = Vec::new();
    for line in body.lines() {
        let Some(rest) = line.strip_prefix("    ") else { continue };
        if rest.starts_with(' ') || rest.starts_with("//") || rest.starts_with('#') {
            continue;
        }
        let rest = rest.strip_prefix("pub ").or_else(|| rest.strip_prefix("pub(").and_then(|r| r.split_once(") ").map(|p| p.1))).unwrap_or(rest);
        let Some((name, _)) = rest.split_once(':') else { continue };
        if !name.is_empty() && name.chars().all(|c| c == '_' || c.is_ascii_alphanumeric()) {
            fields.push(format!("{name}:{}", rest[name.len() + 1..].trim().trim_end_matches(',')));
        }
    }
    fields
}

/// Refactor 3e: the review list's and the agents board's fields live in
/// their own structs (`review_state.rs`, `board_state.rs`), one field each
/// on `Scene`.
#[test]
fn the_review_list_and_the_board_keep_their_fields_in_their_own_structs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fields = scene_fields();
    let names: Vec<&str> = fields.iter().map(|f| f.split_once(':').unwrap().0).collect();
    let moved = [
        "review_done", "review_names",
        "agents", "records", "runs", "cost", "sync", "runs_board", "running_seen", "board_squeezed",
    ];
    for name in moved {
        assert!(!names.contains(&name), "`struct Scene` still declares `{name}` as its own field");
    }
    assert!(fields.iter().any(|f| f == "review:ReviewState"), "`struct Scene` declares `review: ReviewState`");
    assert!(fields.iter().any(|f| f == "board:AgentsBoard"), "`struct Scene` declares `board: AgentsBoard`");
    for (file, item) in [("review_state.rs", "struct ReviewState"), ("board_state.rs", "struct AgentsBoard")] {
        let text = std::fs::read_to_string(root.join("src/scene").join(file)).unwrap_or_default();
        assert!(text.contains(item), "src/scene/{file} declares `{item}`");
    }
}

/// Refactor 3e: 159 fields, minus 14 moved, plus `review` and `board`;
/// plus `like` (10.1c, its brief's one field), `pictures` (10.2b-1,
/// likewise), `files_pane` (10.2b-2, likewise), `pdf_pane` (10.2c-2,
/// likewise) and `hunches` (7.7b-2's `hunch_source`, where HUNCHES reads
/// from, kept while HEALTH is closed; since 7.7b-3b also the pane kept
/// aside while Ctrl+I's Properties is open). The next grouping lowers
/// this on purpose.
#[test]
fn scene_has_at_most_152_fields() {
    let n = scene_fields().len();
    assert!(n <= 152, "`struct Scene` declares {n} fields; at most 152 after refactor 3e, 10.1c, 10.2b-1, 10.2b-2, 10.2c-2 and 7.7b-2");
}

/// Polish 9.5c: the window counts library writes on the undo stack (a held
/// key writes once per press), so every write from the window is pushed
/// there by `Scene::done`. Only these push anywhere else, each with why.
#[test]
fn only_done_pushes_a_change_for_undo() {
    let needle = concat!(".undo", ".push(");
    let allowed: &[(&str, usize, &str)] = &[
        ("src/scene/writing.rs", 1, "`Scene::done`, the window's one way to keep a write"),
        ("src/scene/panel.rs", 1, "`shot_changed`'s made-up changes for the `--changed` shot; nothing is written"),
        ("src/session.rs", 1, "the phone server's `Session`, which has no window and no held keys"),
    ];
    let mut wrong = Vec::new();
    for (file, code) in layer_guard::sources() {
        if layer_guard::is_test_file(&file) {
            continue;
        }
        let n = layer_guard::count(&code, needle);
        let want = allowed.iter().find(|(f, ..)| *f == file).map_or(0, |(_, n, _)| *n);
        if n != want {
            wrong.push(format!("{file}: {n} pushes, {want} allowed"));
        }
    }
    assert!(wrong.is_empty(), "a change pushed for undo outside `Scene::done` skips the write count:\n{}", wrong.join("\n"));
    let scene = layer_guard::file_code("src/scene/writing.rs");
    let done = scene.find("    pub(super) fn done(").expect("Scene::done");
    let body = &scene[done..done + scene[done..].find("\n    }\n").expect("done's end")];
    assert!(body.contains(needle), "writing.rs's one push is in `done`");
}

/// Refactor 3e grouped the review list and the board only (the user, Dec 4
/// 2026): the other flat fields stay on `Scene`.
#[test]
fn the_other_flat_fields_stay_on_scene() {
    let fields = scene_fields();
    for name in ["review_filled", "text", "cache", "zoom", "buttons", "caps", "pointer"] {
        assert!(fields.iter().any(|f| f.split_once(':').unwrap().0 == name), "`{name}` is still one of `struct Scene`'s own fields");
    }
}

/// Step 7.1a, test 3: a group page's card says GROUP, with a plain
/// thing's outline (no new drawing for groups).
#[test]
fn a_group_cards_kind_word_is_group() {
    let dir = delve::testdir::TestDir::new("scene-group");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::write(dir.join("pages/g.md"), "---\ntitle: Rockefeller Foundation\nkind: group\nwhere: New York\nwhen: 1913\n---\n").unwrap();
    std::fs::write(dir.join("pages/p.md"), "---\ntitle: A person\n---\n").unwrap();
    let graph = graph::load(&dir);
    let (word, outline) = draw::kind_of(graph.get("g").unwrap());
    assert_eq!(word, "GROUP");
    assert!(outline == draw::kind_of(graph.get("p").unwrap()).1, "a group draws like a plain thing");
}

/// Step 7.5a, test 3: a person page's card says PERSON, with a plain
/// thing's outline (only its word and its icon are new).
#[test]
fn a_person_cards_kind_word_is_person() {
    let dir = delve::testdir::TestDir::new("scene-person");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::write(dir.join("pages/b.md"), "---\ntitle: Edward Bernays\nkind: person\nwhen: 1891–1995\naka: Bernays\n---\n").unwrap();
    std::fs::write(dir.join("pages/t.md"), "---\ntitle: A thing\n---\n").unwrap();
    let graph = graph::load(&dir);
    let (word, outline) = draw::kind_of(graph.get("b").unwrap());
    assert_eq!(word, "PERSON");
    assert!(outline == draw::kind_of(graph.get("t").unwrap()).1, "a person draws like a plain thing");
}

/// Review fix (8.4c): in Default look, narrow board Put back all / Keep all
/// pre-measurements match word_button's `label_face` width so buttons flush
/// against × Close without gaps or overlap.
#[test]
fn narrow_board_buttons_align_with_label_face_in_default_look() {
    let Some(gpu) = gpu() else { return };
    let dir = foundation_folder("narrow-align");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.go("claim", now, true);
    scene.fake_card("ask-done").unwrap();
    scene.resize(620.0, 560.0, 1.0);
    let _ = scene.frame(&gpu, now);
    let close = scene.buttons.iter().find(|(_, b)| matches!(b, Button::Close(_))).map(|(r, _)| *r).expect("Close button");
    let back = scene.buttons.iter().find(|(_, b)| matches!(b, Button::PutBack(_))).map(|(r, _)| *r).expect("Put back all button");
    let keep = scene.buttons.iter().find(|(_, b)| matches!(b, Button::Keep(_))).map(|(r, _)| *r).expect("Keep all button");
    assert!((back.right() - (close.x - 8.0)).abs() < 0.5, "Put back all right {} should align with Close left - 8 ({})", back.right(), close.x - 8.0);
    assert!((keep.right() - (back.x - 6.0)).abs() < 0.5, "Keep all right {} should align with Put back all left - 6 ({})", keep.right(), back.x - 6.0);
}

/// The owner, Dec 12 2026 ("the debriefs look really busy"): a finished run's
/// card in the side panel is its state line, its request, what it did and
/// one quiet line with the model and whether it's paid (no PAID box, no
/// time register: the state line says how long it took). A running card
/// keeps its register and time of its limit, with the model beside them.
#[test]
fn a_done_card_says_its_model_once_with_no_badge_or_register() {
    let Some(gpu) = gpu() else { return };
    let dir = foundation_folder("quiet-cards");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(2560.0, 1400.0, 1.0);
    scene.go("claim", now, true);
    scene.fake_card("agent-done").unwrap();
    let _ = scene.frame(&gpu, now);
    assert!(scene.drew("Opus 5.5 · paid"), "the model, once, in words: {}", scene.drawn_text());
    assert_eq!(scene.drew_times("paid"), 0, "no PAID box: {}", scene.drawn_text());
    assert!(!scene.drew("of 30 min"), "no register words on a done card: {}", scene.drawn_text());
    scene.board.agents.cards.clear();
    scene.fake_card("agent-running").unwrap();
    let _ = scene.frame(&gpu, now);
    // (At the default width the limit shows alone: see the next test.)
    assert!(scene.drew("30 min limit"), "running: its limit (the head has the time): {}", scene.drawn_text());
    assert!(!scene.drew("of 30 min"), "one time on the card, not two: {}", scene.drawn_text());
    assert_eq!(scene.drew_times("paid"), 0, "no PAID box while running either: {}", scene.drawn_text());
}

/// Review (Dec 12 2026): a running card's foot words never run into its
/// register. Where the model and the limit don't both fit beside it (the
/// narrowest side panel), the limit shows alone; the owner's 460 fits both.
#[test]
fn a_running_cards_foot_words_keep_clear_of_its_register() {
    let Some(gpu) = gpu() else { return };
    let dir = foundation_folder("foot-clear");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(2560.0, 1400.0, 1.0);
    scene.go("claim", now, true);
    scene.fake_card("agent-running").unwrap();
    for (w, both) in [(360, false), (460, true)] {
        scene.layout_cfg.side_pane_width = w;
        scene.relayout();
        let _ = scene.frame(&gpu, now);
        assert_eq!(scene.drew("Opus 5.5 · paid · 30 min limit"), both, "{w}: model and limit together: {}", scene.drawn_text());
        assert!(scene.drew("30 min limit"), "{w}: the limit always: {}", scene.drawn_text());
    }
}

/// Review fix (8.4c): `top_rest` measures REVIEW, HOLDING, LENS and depth/back
/// with `label_face` in Default look, matching `top_quads`.
#[test]
fn top_rest_matches_label_face_in_default_look() {
    let dir = foundation_folder("top-rest-face");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.go("claim", now, true);
    scene.hold = Some("claim".into());
    scene.lens = Some("topic".into());
    let actual = scene.top_rest(false);
    let tag_face = scene.px(scene.label_face(LOOK_TAG));
    let key_face = scene.px(scene.label_face(crate::text::Look::data(12.0)));
    let s = scene.scale;
    let mut expected = 0.0f32;
    let review = scene.review_rows().len();
    if review > 0 {
        let w = scene.label(&format!("REVIEW {review}"));
        expected += scene.text.measure(&w, tag_face) / s + 26.0;
    }
    let held = scene.graph.get("claim").unwrap().title.clone();
    let hold_w = format!("{} {} ×", scene.label("HOLDING"), scene.label_title(&held));
    expected += (scene.text.measure(&hold_w, tag_face) / s).min(220.0) + 26.0;
    let lens_w = format!("{} {}", scene.label("LENS"), scene.label_title(&lens_name("topic")));
    expected += (scene.text.measure(&lens_w, tag_face) / s).min(160.0) + 46.0;
    let levels = scene.depth().unwrap_or(0);
    let back = scene.history.iter().rev().find(|id| **id != scene.focus && scene.graph.get(id).is_some()).and_then(|id| scene.graph.get(id)).map(|p| p.title.clone());
    if levels > 0 || back.is_some() {
        let mut parts = Vec::new();
        if levels > 0 {
            parts.push(format!("{levels} level{} in", if levels == 1 { "" } else { "s" }));
        }
        if let Some(back) = &back {
            parts.push(format!("Bksp history: {back}"));
        }
        expected += scene.text.measure(&parts.join(" · "), key_face) / s + 30.0;
    }
    assert!((actual - expected).abs() < 0.5, "top_rest {actual} should match label_face sum {expected}");
}

/// Review fix (8.4c): Settings' bottom scroll hint (`MORE BELOW · WHEEL`) uses
/// `label_face` (`Face::Read`) in Default look, matching the top scroll hint.
#[test]
fn settings_more_below_uses_label_face_in_default_look() {
    let Some(gpu) = gpu() else { return };
    let dir = foundation_folder("settings-below-face");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.resize(560.0, 480.0, 1.0);
    assert!(scene.toggle_settings());
    let _ = scene.frame(&gpu, now);
    assert!(
        scene.cache.keys().any(|k| k.text == "MORE BELOW · WHEEL" && k.face == crate::text::Face::Read),
        "MORE BELOW · WHEEL should render in Face::Read in DefaultLook; cached faces: {:?}",
        scene.cache.keys().filter(|k| k.text.contains("MORE BELOW")).map(|k| k.face).collect::<Vec<_>>()
    );
}

#[test]
fn animation_master_off_stops_every_animation_and_cuts() {
    let dir = library_folder("anim-master");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.resize(1440.0, 900.0, 1.0);
    scene.motion = true;
    scene.ambient = true;
    scene.focused = true;
    scene.settings = crate::settings::Settings { animations: false, ripple: crate::settings::Style::Ripple, idle_pulse: true, ..Default::default() };
    scene.go("topic", now, true);
    assert!(!scene.zooming(now), "master off: no zoom");
    assert!(scene.zoom_camera(now).is_none());
    assert!(scene.arrived.is_none(), "master off: no arrival ring");
    assert!(!scene.ripple_on(now), "master off: no ripple");
    assert!(!scene.idle_on(), "master off: no idle pulse");
    assert!(!scene.blinking(), "master off: no blinks");
    assert!(!scene.agent_pulses_on(), "master off: no agent pulses");
    assert_eq!(scene.view(now + Duration::from_secs(2)).time, 0.0, "master off: shader time frozen");
    // Selection cuts without glide.
    scene.note_selection(now);
    scene.step(Dir::Down);
    scene.note_selection(now);
    assert!(scene.glide.is_none());
    // Hover cuts immediately to 1.0 with no fade frames.
    scene.hover_lit.set(Some(scene.selection), now, scene.hover_motion_on());
    assert_eq!(scene.hover_lit.now(now).map(|(_, l)| l), Some(1.0));
    assert!(!scene.hover_lit.busy(now));
    // Reload does not draw-in.
    std::fs::write(dir.join("pages/added.md"), "---\ntitle: Added\nparents:\n  - topic\n---\nNew.\n").unwrap();
    scene.reload();
    assert!(scene.drawing_in.is_empty());
    assert_eq!(scene.next_frame(now), None, "master off: no animation frames");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn transitions_off_stops_transitions_alone() {
    let dir = library_folder("anim-transitions");
    for i in 0..24 {
        std::fs::write(dir.join(format!("pages/many-{i:02}.md")), format!("---\ntitle: Many {i:02}\nparents:\n  - topic\n---\nOne of many.\n")).unwrap();
    }
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.resize(1100.0, 700.0, 1.0);
    scene.motion = true;
    scene.ambient = true;
    scene.focused = true;
    scene.settings = crate::settings::Settings { transitions: false, ripple: crate::settings::Style::Ripple, idle_pulse: true, ..Default::default() };
    scene.go("topic", now, true);
    // Transitions are off: no zoom, no arrival ring, no overflow nudge, timeline swap cuts.
    assert!(!scene.zooming(now));
    assert!(scene.zoom_camera(now).is_none());
    assert!(scene.arrival_quads(now).is_empty(), "transitions off: no arrival ring or came-from glow");
    scene.note_overflow(now);
    assert!(scene.nudges.is_empty(), "transitions off: no overflow nudge");
    scene.toggle_timeline(now);
    assert!(scene.swap_fade_in(now).is_none(), "transitions off: timeline swap cuts");
    scene.toggle_timeline(now);
    // Other categories still run.
    scene.note_selection(now);
    scene.step(Dir::Down);
    scene.note_selection(now);
    assert!(scene.glide.is_some(), "hover motion still glides");
    assert!(scene.signals_traces_on(), "signals & traces still on");
    assert!(scene.rolling_counters_on(), "rolling counters still on");
    assert!(scene.blinking() && scene.agent_pulses_on(), "blinks & pulses still on");
    assert!(scene.ripple_on(now), "ripple still on");
    assert!(scene.idle_on(), "idle pulse still on");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hover_motion_off_cuts_selection_hover_find_lens_preview_and_caps() {
    let dir = library_folder("anim-hover");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.lens_file = dir.join("state/lens");
    scene.resize(1440.0, 900.0, 1.0);
    scene.motion = true;
    scene.ambient = true;
    scene.focused = true;
    scene.settings = crate::settings::Settings { hover_motion: false, ripple: crate::settings::Style::Off, idle_pulse: false, ..Default::default() };
    scene.go("topic", now, true);
    // Zoom (transitions) still runs.
    assert!(scene.zooming(now), "transitions still zoom");
    scene.zoom = None;
    scene.arrived = None;
    // Selection cuts without glide.
    scene.note_selection(now);
    scene.step(Dir::Down);
    scene.note_selection(now);
    assert!(scene.glide.is_none(), "hover motion off: no selection glide");
    // Find dim cuts immediately.
    scene.find = Some(Find::with_query(Mode::Go, "hunch"));
    scene.note_find(now);
    assert_eq!(scene.find_lit.now(now).map(|(_, l)| l), Some(1.0));
    assert!(!scene.find_lit.busy(now));
    // Lens change cuts immediately.
    scene.set_lens(Some("history".into()));
    assert!(scene.lens_change.is_none(), "hover motion off: no lens fade");
    // Other categories still on.
    assert!(scene.transitions_on() && scene.signals_traces_on() && scene.rolling_counters_on() && scene.blinking());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn signals_traces_off_stops_signals_draw_in_relabel_and_hot_warm() {
    let dir = library_folder("anim-signals");
    for i in 0..12 {
        std::fs::write(dir.join(format!("pages/hot-{i:02}.md")), format!("---\ntitle: Hot {i:02}\nparents:\n  - topic\n---\nHot bus child.\n")).unwrap();
    }
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.resize(1440.0, 900.0, 1.0);
    scene.motion = true;
    scene.ambient = true;
    scene.focused = true;
    scene.settings = crate::settings::Settings { signals_traces: false, ripple: crate::settings::Style::Off, idle_pulse: false, ..Default::default() };
    scene.go("topic", now, true);
    // Hot bus trunk is hot immediately instead of warming from copper.
    assert_eq!(scene.children_trunk(now + ZOOM), scene.theme.hot, "signals/traces off: hot bus is hot at once");
    scene.zoom = None;
    scene.arrived = None;
    // New page does not draw in.
    std::fs::write(dir.join("pages/fresh.md"), "---\ntitle: Fresh\nparents:\n  - topic\n---\nNew.\n").unwrap();
    scene.reload();
    assert!(scene.drawing_in.is_empty(), "signals/traces off: no trace draw-in");
    // Relabel does not morph.
    let hunch = scene.list(Group::Children).iter().position(|n| n.id == "hunch").unwrap();
    scene.selection = Selection::Cell(Group::Children, hunch);
    scene.cycle_label();
    assert!(scene.relabels.is_empty(), "signals/traces off: no relabel morph");
    // Other categories still on.
    assert!(scene.transitions_on() && scene.hover_motion_on() && scene.rolling_counters_on() && scene.blinking());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rolling_counters_and_blinks_pulses_gate_independently() {
    let dir = library_folder("anim-reels-blinks");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.resize(1440.0, 900.0, 1.0);
    scene.motion = true;
    scene.ambient = true;
    scene.focused = true;
    // Rolling counters off alone.
    scene.settings = crate::settings::Settings { rolling_counters: false, ripple: crate::settings::Style::Off, idle_pulse: false, ..Default::default() };
    assert!(!scene.rolling_counters_on());
    assert!(scene.blinking() && scene.agent_pulses_on() && scene.transitions_on() && scene.hover_motion_on() && scene.signals_traces_on());
    // Blinks & pulses off alone.
    scene.settings = crate::settings::Settings { blinks_pulses: false, ripple: crate::settings::Style::Off, idle_pulse: false, ..Default::default() };
    assert!(!scene.blinking(), "blinks/pulses off: no blinks");
    assert!(!scene.agent_pulses_on(), "blinks/pulses off: no agent pulses");
    assert_eq!(scene.view(now + Duration::from_secs(3)).time, 0.0, "blinks/pulses off: shader time frozen");
    assert!(scene.rolling_counters_on() && scene.transitions_on() && scene.hover_motion_on() && scene.signals_traces_on());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bar_preview_peek_follows_hover_motion_and_snaps_when_toggled_off() {
    let dir = library_folder("anim-peek-hover");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.resize(1440.0, 900.0, 1.0);
    scene.motion = true;
    scene.ambient = true;
    scene.focused = true;
    scene.go("topic", now, false);
    scene.zoom = None;
    scene.arrived = None;
    let cap = caps::CapId { bar: caps::Bar::Bottom, label: "Ctrl+J".into() };
    // With Selection & hover off (Signals & traces still on): bar preview cuts at once, not busy.
    scene.settings = crate::settings::Settings { hover_motion: false, signals_traces: true, ripple: crate::settings::Style::Off, idle_pulse: false, ..Default::default() };
    scene.peek_point(Some(&cap), now);
    assert!(!scene.peek.busy(now), "hover motion off: peek cuts immediately");
    assert_eq!(scene.peek.now(now), Some(("Ctrl+J", 1.0)));
    assert!(!scene.attention_busy(now), "hover motion off: no peek frames requested");
    // With Selection & hover on and Signals & traces off: bar preview fades and requests frames.
    scene.peek.clear();
    scene.settings = crate::settings::Settings { hover_motion: true, signals_traces: false, ripple: crate::settings::Style::Off, idle_pulse: false, ..Default::default() };
    scene.peek_point(Some(&cap), now);
    assert!(scene.peek.busy(now), "hover motion on (signals off): peek fades");
    assert!(scene.attention_busy(now), "hover motion on (signals off): peek drives frames");
    // Toggling Selection & hover off mid-fade snaps hover/peek fades immediately instead of freezing half-way.
    scene.hover_lit.set(Some(Selection::Center), now, true);
    assert!(scene.hover_lit.busy(now));
    scene.toggle_settings();
    scene.settings_pick(2, 0); // HOVER_MOTION off
    assert!(!scene.hover_lit.busy(now), "mid-fade hover_lit snapped when hover_motion toggled off");
    assert_eq!(scene.hover_lit.now(now).map(|(_, l)| l), Some(1.0));
    assert!(!scene.peek.busy(now), "mid-fade peek snapped when hover_motion toggled off");
    assert_eq!(scene.peek.now(now), Some(("Ctrl+J", 1.0)));
    let _ = std::fs::remove_dir_all(&dir);
}

fn focused_review_library(name: &str) -> delve::testdir::TestDir {
    let dir = delve::testdir::TestDir::new(&format!("focused-review-{name}"));
    let pages = dir.join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\nRoot.\n").unwrap();
    let files = [
        ("topic", "title: Topic\nparents:\n  - library\nchildren:\n  - claim-a\n  - claim-b\n  - claim-other\n  - keep-other\n  - drop-a\n  - clean-page"),
        ("claim-a", "title: Claim A\nkind: claim\nlabel: agent: DOCUMENTED\nsources:\n  - Record A (read: full)\nparents:\n  - topic"),
        ("claim-b", "title: Claim B\nkind: hunch\nfrom: agent\nparents:\n  - topic"),
        ("claim-other", "title: Claim Other\nkind: claim\nlabel: agent: FALSE\nsources:\n  - Record O (read: full)\nparents:\n  - topic"),
        ("keep-other", "title: Keep Other\nkind: hunch\nfrom: agent\nparents:\n  - topic"),
        ("drop-a", "title: Drop A\nkind: hunch\nmerge: agent: claim-a\nparents:\n  - topic"),
        ("clean-page", "title: Clean Page\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - Record C (read: full)\nparents:\n  - topic"),
    ];
    for (id, front) in files {
        std::fs::write(pages.join(format!("{id}.md")), format!("---\n{front}\n---\nBody of {id}.\n")).unwrap();
    }
    dir
}

#[test]
fn focused_review_queue_filters_rows_renders_header_and_keeps_top_badge_full() {
    let dir = focused_review_library("filter");
    let now = Instant::now();
    let file = |id: &str| std::fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.resize(1440.0, 900.0, 1.0);

    // Full library has 5 waiting rows: claim-other (FALSE), claim-a (DOCUMENTED),
    // claim-b (Keep), keep-other (Keep), drop-a -> claim-a (Merge).
    assert_eq!(scene.review_rows_all().len(), 5, "{:?}", scene.review_rows_all());

    // Open focused Review Queue for claim-a and claim-b (with duplicate to verify dedup).
    scene.start_review_filtered(vec!["claim-a".into(), "claim-b".into(), "claim-a".into()]);
    let focused = scene.review_rows();
    assert_eq!(focused.len(), 3, "expected claim-a label, claim-b keep, and drop-a->claim-a merge: {focused:?}");
    assert!(focused.iter().any(|r| r.page == "claim-a" && !r.keep && !r.merge));
    assert!(focused.iter().any(|r| r.page == "claim-b" && r.keep));
    assert!(focused.iter().any(|r| r.page == "drop-a" && r.other.as_deref() == Some("claim-a") && r.merge));
    assert!(!focused.iter().any(|r| r.page == "claim-other" || r.page == "keep-other"));
    // Top-bar count stays library-wide.
    assert_eq!(scene.review_rows_all().len(), 5);

    // Rendered box shows focused header AND full top-bar REVIEW 5 badge.
    if let Some(gpu) = gpu() {
        scene.frame(&gpu, now);
        assert!(
            scene.cache.keys().any(|k| k.text.contains("REVIEW · FOCUSED (2 PAGES)")),
            "focused header missing in cache: {:?}",
            scene.cache.keys().filter(|k| k.text.contains("REVIEW")).map(|k| &k.text).collect::<Vec<_>>()
        );
        assert!(
            scene.cache.keys().any(|k| k.text == "REVIEW 5" || k.text == "Review 5"),
            "top-bar REVIEW 5 badge missing: {:?}",
            scene.cache.keys().filter(|k| k.text.to_uppercase().contains("REVIEW")).map(|k| &k.text).collect::<Vec<_>>()
        );
    }

    // Confirm (Enter) works inside focused queue, and Ctrl+Z undoes it.
    let a_pos = scene.review_rows().iter().position(|r| r.page == "claim-a" && !r.merge).unwrap();
    scene.find.as_mut().unwrap().chosen = a_pos;
    scene.review_confirm();
    assert!(file("claim-a").contains("label: DOCUMENTED\n"), "{}", file("claim-a"));
    assert!(file("claim-other").contains("label: agent: FALSE\n"), "unfiltered page untouched");
    assert_eq!(scene.review_rows().len(), 2);
    scene.undo();
    assert!(file("claim-a").contains("label: agent: DOCUMENTED\n"), "undo restored agent mark");

    // Delete removes a label inside focused queue, and Ctrl+Z undoes it.
    let a_pos = scene.review_rows().iter().position(|r| r.page == "claim-a" && !r.merge).unwrap();
    scene.find.as_mut().unwrap().chosen = a_pos;
    scene.review_remove();
    assert!(!file("claim-a").contains("label:"), "{}", file("claim-a"));
    scene.undo();
    assert!(file("claim-a").contains("label: agent: DOCUMENTED\n"));

    // Esc closes the box and clears the filter so the full queue returns.
    scene.find_key(&winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape), None, false, false, false, now, &|| None);
    assert!(scene.find.is_none());
    assert_eq!(scene.review_rows().len(), 5, "Esc cleared focused filter");

    // Tab jumps to the chosen row and clears the filter.
    scene.start_review_filtered(vec!["claim-a".into()]);
    let a_pos = scene.review_rows().iter().position(|r| r.page == "claim-a" && !r.merge).unwrap();
    scene.find.as_mut().unwrap().chosen = a_pos;
    scene.review_go(now);
    assert!(scene.find.is_none());
    assert_eq!(scene.focus, "claim-a");
    assert_eq!(scene.review_rows().len(), 5, "Tab cleared focused filter");

    // Regular Ctrl+R (`start_review`) clears any active filter.
    scene.start_review_filtered(vec!["claim-a".into()]);
    assert_eq!(scene.review_rows().len(), 2);
    scene.start_review();
    assert_eq!(scene.review_rows().len(), 5, "start_review cleared focused filter");

    // When all requested pages are already reviewed, shows empty message and never auto-confirms anything.
    scene.start_review_filtered(vec!["clean-page".into()]);
    assert!(scene.review_rows().is_empty());
    assert!(file("claim-other").contains("label: agent: FALSE\n"));
    if let Some(gpu) = gpu() {
        scene.cache.clear();
        scene.frame(&gpu, now);
        assert!(
            scene.cache.keys().any(|k| k.text.contains("REVIEW · FOCUSED (1 PAGE)")),
            "1-page focused header missing: {:?}",
            scene.cache.keys().filter(|k| k.text.contains("REVIEW")).map(|k| &k.text).collect::<Vec<_>>()
        );
        assert!(
            scene.cache.keys().any(|k| k.text == "All requested pages are reviewed."),
            "focused empty-state message missing: {:?}",
            scene.cache.keys().map(|k| &k.text).collect::<Vec<_>>()
        );
    }
}

#[test]
fn apply_deep_link_focuses_page_handles_missing_and_opens_focused_review() {
    let dir = focused_review_library("apply");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.resize(1440.0, 900.0, 1.0);

    // Open Find modal first; DeepLink::Page must close it and focus the page.
    scene.toggle_box(Mode::Go);
    assert!(scene.find.is_some());
    scene.apply_deep_link(&delve::deeplink::DeepLink::Page { id: "claim-a".into(), library: None }, now);
    assert!(scene.find.is_none());
    assert_eq!(scene.focus, "claim-a");

    // Missing page reports clearly on Just changed without crashing or moving focus.
    scene.apply_deep_link(&delve::deeplink::DeepLink::Page { id: "no-such-page".into(), library: None }, now);
    assert_eq!(scene.focus, "claim-a");
    let said = scene.said.as_ref().expect("Just changed notice for missing page");
    assert!(said.error && said.text == "Page 'no-such-page' not found", "error={}, text={}", said.error, said.text);

    // DeepLink::Review with pages opens focused Review Queue.
    scene.apply_deep_link(
        &delve::deeplink::DeepLink::Review { pages: vec!["claim-b".into()], library: None },
        now,
    );
    assert_eq!(scene.find.as_ref().map(|f| f.mode), Some(Mode::Review));
    assert_eq!(scene.review_rows().len(), 1);
    assert_eq!(scene.review_rows()[0].page, "claim-b");

    // DeepLink::Review with empty pages opens full library Review Queue.
    scene.apply_deep_link(&delve::deeplink::DeepLink::Review { pages: vec![], library: None }, now);
    assert_eq!(scene.find.as_ref().map(|f| f.mode), Some(Mode::Review));
    assert_eq!(scene.review_rows().len(), 5);
}

#[test]
fn apply_deep_link_closes_settings_and_clears_health_asking() {
    let dir = focused_review_library("settings-health");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.resize(1440.0, 900.0, 1.0);

    // Settings open -> DeepLink::Page closes Settings and focuses the target page.
    assert!(scene.open_settings());
    assert!(scene.settings_open());
    scene.apply_deep_link(&delve::deeplink::DeepLink::Page { id: "claim-a".into(), library: None }, now);
    assert!(!scene.settings_open(), "DeepLink::Page must close Settings");
    assert_eq!(scene.focus, "claim-a");

    // Settings open -> DeepLink::Review closes Settings so the Review modal holds keys.
    assert!(scene.open_settings());
    assert!(scene.settings_open());
    scene.apply_deep_link(
        &delve::deeplink::DeepLink::Review { pages: vec!["claim-b".into()], library: None },
        now,
    );
    assert!(!scene.settings_open(), "DeepLink::Review must close Settings");
    assert_eq!(scene.find.as_ref().map(|f| f.mode), Some(Mode::Review));
    assert_eq!(scene.review_rows().len(), 1);
    scene.close_find();

    // Armed HEALTH paid confirmation -> DeepLink::Page disarms it.
    assert!(scene.open_health(now));
    scene.health.as_mut().unwrap().asking = true;
    assert!(scene.health_asking());
    scene.apply_deep_link(&delve::deeplink::DeepLink::Page { id: "claim-b".into(), library: None }, now);
    assert!(!scene.health_asking(), "DeepLink::Page must disarm HEALTH paid confirmation");
    assert_eq!(scene.focus, "claim-b");

    // Armed HEALTH paid confirmation -> DeepLink::Review disarms it.
    scene.health.as_mut().unwrap().asking = true;
    assert!(scene.health_asking());
    scene.apply_deep_link(
        &delve::deeplink::DeepLink::Review { pages: vec!["claim-a".into()], library: None },
        now,
    );
    assert!(!scene.health_asking(), "DeepLink::Review must disarm HEALTH paid confirmation");
    assert_eq!(scene.find.as_ref().map(|f| f.mode), Some(Mode::Review));
}

#[test]
fn focused_review_click_outside_clears_filter() {
    let dir = focused_review_library("click-outside");
    let now = Instant::now();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.resize(1440.0, 900.0, 1.0);

    scene.start_review_filtered(vec!["claim-a".into()]);
    assert!(scene.find.is_some());
    assert!(scene.review.review_filter.is_some());
    assert_eq!(scene.review_rows().len(), 2);

    // Clicking outside the modal closes Find AND clears review_filter.
    scene.click(10.0, 890.0, now);
    assert!(scene.find.is_none(), "click outside must close Modal::Find");
    assert!(scene.review.review_filter.is_none(), "click outside must clear review_filter");
    assert_eq!(scene.review_rows().len(), 5, "full review queue restored after outside click");
}

#[test]
fn timeline_rect_tracks_die_bounds_when_side_is_on_left() {
    let dir = demo_copy("timeline-left");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.resize(1440.0, 900.0, 1.0);
    scene.layout.side = Some(Rect::new(0.0, 60.0, 420.0, 720.0));
    scene.layout.die = Rect::new(420.0, 60.0, 1020.0, 720.0);
    let r = scene.timeline_rect();
    assert_eq!(r.x, 420.0, "timeline must start at die.x when side pane is on the left");
    assert_eq!(r.w, 1020.0, "timeline must span die.w instead of collapsing to zero");
}

#[test]
fn screen_on_board_is_false_when_board_has_zero_height() {
    let dir = demo_copy("hidden-board");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.resize(1440.0, 900.0, 1.0);
    scene.layout.side = None;
    scene.layout.board = Rect::new(0.0, 780.0, 1440.0, 0.0);
    assert!(
        !scene.screen_on_board(),
        "hidden side/board with zero height must not redirect Just changed screen onto a zero-height board"
    );
}

#[test]
fn scene_honors_layout_cfg_threshold_chrome_and_protected_keys() {
    let dir = delve::testdir::TestDir::new("scene-layout-cfg");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    let mut children = String::new();
    for i in 0..6 {
        let id = format!("agent-{i}");
        children.push_str(&format!("  - {id}\n"));
        std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: Agent {i}\nfrom: agent\n---\n")).unwrap();
    }
    std::fs::write(dir.join("pages/root.md"), format!("---\ntitle: Root\nchildren:\n{children}---\n")).unwrap();

    // Default threshold (9): 6 agent children do not fold.
    let mut scene = Scene::new(dir.to_path_buf()).with_layout_cfg(delve::layout::LayoutConfig::default());
    scene.go("root", Instant::now(), true);
    scene.resize(1440.0, 900.0, 1.0);
    assert_eq!(scene.fold.count(Group::Children), 0, "6 children <= default threshold 9");

    // Lowering bus_fold_threshold to 4 folds the 6 agent children.
    let custom = delve::layout::LayoutConfig {
        side_placement: delve::layout::SidePlacement::Left,
        side_pane_width: 440,
        show_key_bar: false,
        show_top_bar: false,
        board_mode: delve::layout::BoardMode::Hidden,
        card_density: delve::layout::CardDensity::Compact,
        bus_fold_threshold: 4,
        reduced_motion: Some(true),
    };
    scene.apply_layout_cfg(custom);
    assert_eq!(scene.fold.count(Group::Children), 6, "6 agent children fold when threshold is 4");
    assert_eq!(scene.layout.panel.h, 0.0, "show_key_bar = false collapses panel.h to 0");
    assert_eq!(scene.layout.top.h, 0.0, "show_top_bar = false collapses top.h to 0");
    assert_eq!(scene.layout.board.h, 0.0, "board_mode = hidden collapses board.h to 0");
    assert_eq!(scene.layout.side.unwrap().x, 0.0, "side_placement = left places side at x = 0");
    assert_eq!(scene.layout.side.unwrap().w, 440.0, "side_pane_width = 440");
    assert_eq!(scene.timeline_rect().x, 440.0, "timeline_rect starts at die.x");
    assert_eq!(scene.timeline_rect().w, 1000.0, "timeline_rect spans die.w");
    assert!(!scene.motion_on(), "reduced_motion = Some(true) disables motion_on()");

    // Protected actions (F1 and Ctrl+,) stay reachable even when show_key_bar = false.
    assert_eq!(
        scene.actions.resolve(delve::actions::ActionScope::Global, &delve::actions::KeySpec::parse("F1").unwrap()),
        Some("core.guide")
    );
    assert_eq!(
        scene.actions.resolve(delve::actions::ActionScope::Global, &delve::actions::KeySpec::parse("Ctrl+,").unwrap()),
        Some("core.toggle_settings")
    );

    // Drawing guards: top_quads, panel_quads, and board_quads return empty when their heights are 0.
    if let Some(gpu) = gpu() {
        assert!(scene.panel_quads(&gpu).is_empty(), "panel_quads skipped when panel.h == 0");
        assert!(scene.board_quads(&gpu).is_empty(), "board_quads skipped when board.h == 0");
        let now = Instant::now();
        let quads = scene.draw_main(&gpu, now);
        assert!(!quads.is_empty(), "map still draws cleanly with chrome hidden");
    }
}

#[test]
fn board_mode_folded_and_hidden_stay_inside_board_bounds_and_disable_board_title() {
    let dir = demo_copy("board-folded-hidden");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.resize(1440.0, 900.0, 1.0);

    // Wide window + board_mode = Folded: board_title_shown and board_collapsed must be false,
    // and every drawn board quad must stay within layout.board vertically (even with folded: board saved).
    scene.settings.folded.set(crate::settings::Fold::Board, true);
    scene.apply_layout_cfg(delve::layout::LayoutConfig {
        board_mode: delve::layout::BoardMode::Folded,
        ..delve::layout::LayoutConfig::default()
    });
    assert!(!scene.board_title_shown(), "wide Folded board has no collapsible title for Tab");
    assert!(!scene.board_collapsed(), "wide Folded board must not take the 116px collapsed path");
    assert!((scene.layout.board.h - plex::BOARD_FOLD_H).abs() < 0.5, "board.h == BOARD_FOLD_H");
    if let Some(gpu) = gpu() {
        let board = scene.layout.board;
        let quads = scene.board_quads(&gpu);
        assert!(!quads.is_empty(), "folded wide board draws one-line row");
        for q in &quads {
            assert!(
                q.rect[1] >= board.y - 1.5 && q.rect[1] + q.rect[3] <= board.bottom() + 1.5,
                "wide folded board quad {:?} escaped board {:?}",
                q.rect,
                board
            );
        }
    }

    // Wide window + board_mode = Hidden: board_title_shown and board_collapsed must be false.
    scene.apply_layout_cfg(delve::layout::LayoutConfig {
        board_mode: delve::layout::BoardMode::Hidden,
        ..delve::layout::LayoutConfig::default()
    });
    assert!(!scene.board_title_shown(), "wide Hidden board must not advertise Tab What's running");
    assert!(!scene.board_collapsed(), "wide Hidden board must not report collapsed");

    // Narrow window (800x900) + board_mode = Folded: 1-row board must not claim screen_on_board()
    // and must keep all quads inside layout.board vertically.
    scene.resize(800.0, 900.0, 1.0);
    scene.apply_layout_cfg(delve::layout::LayoutConfig {
        board_mode: delve::layout::BoardMode::Folded,
        ..delve::layout::LayoutConfig::default()
    });
    assert!(!scene.screen_on_board(), "1-row folded narrow board must not steal Just changed screen");
    if let Some(gpu) = gpu() {
        let board = scene.layout.board;
        let quads = scene.board_quads(&gpu);
        assert!(!quads.is_empty());
        for q in &quads {
            assert!(
                q.rect[1] >= board.y - 1.5 && q.rect[1] + q.rect[3] <= board.bottom() + 1.5,
                "narrow folded board quad {:?} escaped board {:?}",
                q.rect,
                board
            );
        }
    }
}

#[test]
fn hiding_side_pane_clears_stale_note_links_and_source_rows() {
    let dir = delve::testdir::TestDir::new("hide-clears-notes");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::write(dir.join("pages/target.md"), "---\ntitle: Target\n---\n").unwrap();
    std::fs::write(
        dir.join("pages/root.md"),
        "---\ntitle: Root\nsources:\n  - 1: Primary Record, 1948\n---\nSee [[target]] for details.\n",
    )
    .unwrap();

    let mut scene = Scene::new(dir.to_path_buf());
    scene.go("root", Instant::now(), true);
    scene.resize(1440.0, 900.0, 1.0);
    if let Some(gpu) = gpu() {
        let _ = scene.draw_main(&gpu, Instant::now());
        assert!(!scene.note_links.is_empty(), "note_links populated while side pane is visible");
        assert!(!scene.source_rows.is_empty(), "source_rows populated while side pane is visible");

        scene.apply_layout_cfg(delve::layout::LayoutConfig {
            side_placement: delve::layout::SidePlacement::Hidden,
            ..delve::layout::LayoutConfig::default()
        });
        let _ = scene.draw_main(&gpu, Instant::now());
        assert!(scene.note_links.is_empty(), "hiding side pane must clear stale note_links");
        assert!(scene.source_rows.is_empty(), "hiding side pane must clear stale source_rows");
    }
}

#[test]
fn opening_notes_hosted_panes_under_hidden_side_placement_docks_and_restores() {
    let dir = delve::testdir::TestDir::new("hidden-side-panes");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::write(dir.join("pages/root.md"), "---\ntitle: Root\n---\nBody text.\n").unwrap();

    let hidden = delve::layout::LayoutConfig {
        side_placement: delve::layout::SidePlacement::Hidden,
        ..delve::layout::LayoutConfig::default()
    };
    let mut scene = Scene::new(dir.to_path_buf()).with_layout_cfg(hidden.clone());
    scene.go("root", Instant::now(), true);
    scene.resize(1440.0, 900.0, 1.0);
    assert!(scene.layout.side.is_none());
    assert_eq!(scene.layout.notes.h, 0.0);

    // Settings (Ctrl+,) temporarily docks on the right, then restores Hidden on close.
    scene.open_settings();
    assert!(scene.layout.side.is_some(), "Settings under Hidden must temporarily dock a side column");
    assert!(scene.layout.notes.h > 100.0, "Settings under Hidden must have real notes height");
    scene.close_settings();
    assert!(scene.layout.side.is_none(), "closing Settings restores Hidden side_placement");
    assert_eq!(scene.layout.notes.h, 0.0);

    // Chat (Ctrl+J) temporarily docks, then restores Hidden on close.
    scene.toggle_chat();
    assert!(scene.layout.side.is_some(), "Chat under Hidden must temporarily dock");
    assert!(scene.layout.notes.h > 100.0);
    scene.toggle_chat();
    assert!(scene.layout.side.is_none());
    assert_eq!(scene.layout.notes.h, 0.0);

    // Inline note editor (Ctrl+E) temporarily docks, then restores Hidden on end_edit.
    scene.start_edit();
    assert!(scene.edit.is_some());
    assert!(scene.layout.side.is_some(), "inline Edit under Hidden must temporarily dock");
    assert!(scene.layout.notes.h > 100.0);
    assert!(scene.end_edit());
    assert!(scene.layout.side.is_none(), "ending Edit restores Hidden side_placement");
    assert_eq!(scene.layout.notes.h, 0.0);

    // Narrow window (800x900) + Hidden: opening Settings still gives notes real height and restores on close.
    scene.resize(800.0, 900.0, 1.0);
    assert_eq!(scene.layout.notes.h, 0.0);
    scene.open_settings();
    assert!(scene.layout.notes.h > 100.0, "narrow Settings under Hidden must have real notes height");
    scene.close_settings();
    assert_eq!(scene.layout.notes.h, 0.0);
}

#[test]
fn guide_targets_and_notes_keys_respect_hidden_or_folded_layout_regions() {
    use crate::guide::Target;

    let dir = demo_copy("guide-and-notes-layout");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.resize(1440.0, 900.0, 1.0);

    // board_mode = Hidden: Target::DoneRow must be None (never point at desk/panel).
    scene.apply_layout_cfg(delve::layout::LayoutConfig {
        board_mode: delve::layout::BoardMode::Hidden,
        ..delve::layout::LayoutConfig::default()
    });
    assert_eq!(scene.guide_target(Target::DoneRow), None, "DoneRow is None when board is hidden");

    // board_mode = Folded: Target::DoneRow must outline the folded board itself (not desk/panel).
    scene.apply_layout_cfg(delve::layout::LayoutConfig {
        board_mode: delve::layout::BoardMode::Folded,
        ..delve::layout::LayoutConfig::default()
    });
    assert_eq!(
        scene.guide_target(Target::DoneRow),
        Some(scene.layout.board),
        "DoneRow outlines layout.board when board is folded"
    );

    // Tab into notes, then hide side pane: notes must drop keys and Target::Reading must be None.
    scene.apply_layout_cfg(delve::layout::LayoutConfig::default());
    assert!(scene.keys_to_notes());
    assert!(scene.notes_have_keys());
    scene.apply_layout_cfg(delve::layout::LayoutConfig {
        side_placement: delve::layout::SidePlacement::Hidden,
        show_key_bar: false,
        ..delve::layout::LayoutConfig::default()
    });
    assert!(!scene.notes_have_keys(), "hiding side pane must release notes keyboard focus");
    scene.settle_keys();
    assert!(!scene.notes_keys, "settle_keys must clear notes_keys when notes height is 0");
    assert_eq!(scene.guide_target(Target::Reading), None, "Reading target is None when notes are hidden");
}

#[test]
fn find_and_chat_text_input_selection_caret_and_clipping_stay_inside_box() {
    use winit::keyboard::{Key, NamedKey};

    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let long = "Edward Bernays Crystallizing Public Opinion 1923 — café naïve résumé propaganda engineering of consent long free text query that overflows even wide windows and narrow 560x480 panes easily!";
    assert!(long.len() >= 180);
    let no_paste = || None;
    let press = |key: Key, ctrl: bool, shift: bool| -> PanePress<'_> {
        PanePress {
            key: Box::leak(Box::new(key)),
            text: None,
            ctrl,
            shift,
            alt: false,
            now,
            paste: &no_paste,
            add: crate::app::add_text,
        }
    };

    for (w, h, ui_pct, read_pct) in [(560.0, 480.0, 100, 100), (1440.0, 900.0, 160, 160)] {
        let dir = library_folder(&format!("input-clip-{w}-{h}-{ui_pct}"));
        let mut scene = Scene::new(dir.to_path_buf());
        scene.lens = None;
        scene.settings.ui_size = ui_pct;
        scene.settings.reading_size = read_pct;
        scene.resize(w, h, 1.0);
        let s = scene.scale;

        // 1. Find box with 180+ char query, mid-text caret and active selection.
        scene.toggle_box(Mode::Go);
        assert_eq!(scene.modal_ime(long, crate::app::add_text), ImeTo::Taken);
        scene.modal_key(&press(Key::Named(NamedKey::Home), false, false));
        for _ in 0..20 {
            scene.modal_key(&press(Key::Named(NamedKey::ArrowRight), false, false));
        }
        for _ in 0..8 {
            scene.modal_key(&press(Key::Named(NamedKey::ArrowRight), false, true));
        }
        let quads = scene.frame(&gpu, now);
        let find_box = scene.find_box.expect("find box rect drawn");
        let band_top = find_box.y * s;
        let band_bot = (find_box.y + 66.0) * s;
        let caret_tint = Quad::solid(0.0, 0.0, 1.0, 1.0, scene.theme.accent_bright, 1.0).tint;
        let has_caret = quads.iter().any(|q| {
            q.picture.is_none()
                && q.tint == caret_tint
                && (q.rect[2] - 2.0 * s).abs() <= 1.0
                && q.rect[1] >= band_top
                && q.rect[1] + q.rect[3] <= band_bot
                && q.rect[0] >= find_box.x * s
                && q.rect[0] + q.rect[2] <= find_box.right() * s
        });
        assert!(has_caret, "Find must render a 2px caret strictly inside find_box at {w}x{h} u{ui_pct}");

        let has_selection = quads.iter().any(|q| {
            q.picture.is_none()
                && q.tint[3] > 0.05
                && q.tint[3] < 0.85
                && q.rect[2] > 4.0 * s
                && q.rect[1] >= band_top
                && q.rect[1] + q.rect[3] <= band_bot
                && q.rect[0] >= find_box.x * s
                && q.rect[0] + q.rect[2] <= find_box.right() * s
        });
        assert!(
            has_selection,
            "Find with active selection must render a translucent selection quad strictly inside find_box at {w}x{h} u{ui_pct}"
        );

        // No picture or solid quad in the input line overflows find_box horizontally (accounting for clip).
        for q in &quads {
            let vis_left = q.clip.map_or(q.rect[0], |c| q.rect[0].max(c[0]));
            let vis_right = q.clip.map_or(q.rect[0] + q.rect[2], |c| (q.rect[0] + q.rect[2]).min(c[0] + c[2]));
            let in_input_y = q.rect[1] >= (find_box.y + 8.0) * s && q.rect[1] + q.rect[3] <= (find_box.y + 52.0) * s;
            if in_input_y && q.picture.is_some() {
                assert!(
                    vis_left >= find_box.x * s - 1.0 && vis_right <= find_box.right() * s + 1.0,
                    "Find input text quad must never bleed past find_box ({vis_left}..{vis_right} vs {}..{}) at {w}x{h} u{ui_pct}",
                    find_box.x * s,
                    find_box.right() * s
                );
            }
        }
        scene.close_find();

        // 2. Navigator Chat with 180+ char input, mid-text caret and active selection.
        scene.toggle_chat();
        assert!(scene.side_pane_ime(long, ImeTo::Anywhere, crate::app::add_text));
        scene.side_pane_key(KeyAt::Typing, &press(Key::Named(NamedKey::Home), false, false));
        for _ in 0..15 {
            scene.side_pane_key(KeyAt::Typing, &press(Key::Named(NamedKey::ArrowRight), false, false));
        }
        for _ in 0..8 {
            scene.side_pane_key(KeyAt::Typing, &press(Key::Named(NamedKey::ArrowRight), false, true));
        }
        let quads = scene.frame(&gpu, now);
        let notes = scene.layout.notes;
        let input_h = scene.chat_input_h();
        let pad = if notes.w >= 600.0 { 28.0 } else { 16.0 };
        let chat_box = Rect::new(notes.x + pad, (notes.bottom() - 10.0 - input_h).max(notes.y + 44.0), (notes.w - pad * 2.0).max(60.0), input_h);

        let has_chat_selection = quads.iter().any(|q| {
            q.picture.is_none()
                && q.tint[3] > 0.05
                && q.tint[3] < 0.85
                && q.rect[2] > 4.0 * s
                && q.rect[1] >= chat_box.y * s - 1.0
                && q.rect[1] + q.rect[3] <= chat_box.bottom() * s + 1.0
                && q.rect[0] >= chat_box.x * s - 1.0
                && q.rect[0] + q.rect[2] <= chat_box.right() * s + 1.0
        });
        assert!(
            has_chat_selection,
            "Chat with active selection must render a translucent selection quad strictly inside chat input box at {w}x{h} u{ui_pct}"
        );

        let has_chat_caret = quads.iter().any(|q| {
            q.picture.is_none()
                && q.tint == caret_tint
                && (q.rect[2] - 2.0 * s).abs() <= 1.0
                && q.rect[1] >= chat_box.y * s - 1.0
                && q.rect[1] + q.rect[3] <= chat_box.bottom() * s + 1.0
                && q.rect[0] >= chat_box.x * s
                && q.rect[0] + q.rect[2] <= chat_box.right() * s
        });
        assert!(has_chat_caret, "Chat must render a 2px caret strictly inside chat input box at {w}x{h} u{ui_pct}");

        for q in &quads {
            let vis_left = q.clip.map_or(q.rect[0], |c| q.rect[0].max(c[0]));
            let vis_right = q.clip.map_or(q.rect[0] + q.rect[2], |c| (q.rect[0] + q.rect[2]).min(c[0] + c[2]));
            let in_chat_y = q.rect[1] >= chat_box.y * s - 1.0 && q.rect[1] + q.rect[3] <= chat_box.bottom() * s + 1.0;
            if in_chat_y && q.picture.is_some() {
                assert!(
                    vis_left >= chat_box.x * s - 1.0 && vis_right <= chat_box.right() * s + 1.0,
                    "Chat input text quad must never bleed past chat box ({vis_left}..{vis_right} vs {}..{}) at {w}x{h} u{ui_pct}",
                    chat_box.x * s,
                    chat_box.right() * s
                );
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

struct StateHomeGuard;

impl StateHomeGuard {
    fn set(dir: &Path) -> Self {
        delve::state::set_home(Some(dir.to_path_buf()));
        StateHomeGuard
    }
}

impl Drop for StateHomeGuard {
    fn drop(&mut self) {
        delve::state::set_home(None);
    }
}

#[test]
fn ctrl_k_empty_shows_recent_pages_most_recent_first_and_enter_jumps() {
    let dir = delve::testdir::TestDir::new("scene-ctrl-k-recent");
    let state_dir = delve::testdir::TestDir::new("scene-ctrl-k-recent-state");
    let _guard = StateHomeGuard::set(&state_dir);
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\n- [[a]]\n- [[b]]\n- [[c]]\n").unwrap();
    std::fs::write(dir.join("pages/a.md"), "---\ntitle: Alpha Page\n---\nBody A.\n").unwrap();
    std::fs::write(dir.join("pages/b.md"), "---\ntitle: Beta Page\n---\nBody B.\n").unwrap();
    std::fs::write(dir.join("pages/c.md"), "---\ntitle: Gamma Page\n---\nBody C.\n").unwrap();

    let mut scene = Scene::new(dir.to_path_buf());
    let now = Instant::now();
    scene.go("a", now, true);
    scene.go("b", now, true);
    scene.go("c", now, true);

    scene.toggle_box(Mode::Go);
    let results = scene.find_results();
    let ids: Vec<&str> = results.iter().map(|(id, _)| id.as_str()).collect();
    assert!(ids.len() >= 2, "empty Ctrl+K must list recent pages after visits, got {results:?}");
    assert_eq!(&ids[..2], ["b", "a"], "recent pages must be most-recent-first excluding current focus c: {results:?}");
    assert!(!ids.contains(&"c"), "current focus must not appear in Recent: {results:?}");

    scene.find_choose(now);
    assert_eq!(scene.focus, "b", "Enter on empty Ctrl+K jumps to top recent item");
}

#[test]
fn ctrl_k_full_text_body_sources_and_filters_with_lens_and_scroll() {
    let dir = delve::testdir::TestDir::new("scene-ctrl-k-fulltext");
    let state_dir = delve::testdir::TestDir::new("scene-ctrl-k-fulltext-state");
    let _guard = StateHomeGuard::set(&state_dir);
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\n- [[title-hit]]\n- [[source-hit]]\n- [[body-hit]]\n- [[agent-hunch]]\n").unwrap();
    std::fs::write(
        dir.join("pages/title-hit.md"),
        "---\ntitle: Crystallizing Public Opinion\nkind: work\nlabel: DOCUMENTED\nsubjects:\n  - history\nsources:\n  - Original edition (read: full)\n---\nClassic text.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("pages/source-hit.md"),
        "---\ntitle: Propaganda Notes\nkind: claim\nlabel: DISPUTED\nsubjects:\n  - media\nsources:\n  - Edward Bernays, Crystallizing Public Opinion (read: summary)\n---\nOverview.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("pages/body-hit.md"),
        "---\ntitle: Mass Persuasion\nkind: claim\nlabel: DOCUMENTED\nsubjects:\n  - media\nsources:\n  - Unread citation\n---\nThis essay examines Crystallizing techniques in mass persuasion.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("pages/agent-hunch.md"),
        "---\ntitle: Early Hunch\nkind: hunch\nfrom: agent\nmodel: claude/claude-opus-5-5\n---\nSpeculation.\n",
    )
    .unwrap();
    for i in 0..18 {
        std::fs::write(
            dir.join(format!("pages/scroll-{i:02}.md")),
            format!("---\ntitle: Scroll Entry {i:02}\nkind: claim\n---\nContains scrollword snippet line {i:02} for verification.\n"),
        )
        .unwrap();
    }

    let mut scene = Scene::new(dir.to_path_buf());
    let ids = |q: &str| -> Vec<String> { scene.find_results_for(Mode::Go, q).into_iter().map(|(id, _)| id).collect() };

    // Full-text + sources: title > sources > body.
    assert_eq!(ids("Crystallizing"), vec!["title-hit", "source-hit", "body-hit"]);

    // Standalone filter tokens.
    assert_eq!(ids("kind:work"), vec!["title-hit"]);
    assert_eq!(ids("label:disputed"), vec!["source-hit"]);
    assert_eq!(ids("from:agent"), vec!["agent-hunch"]);
    assert_eq!(ids("from:opus"), vec!["agent-hunch"]);
    assert_eq!(ids("weak:yes"), vec!["body-hit"]);
    assert!(!ids("weak:no").contains(&"body-hit".to_string()));
    assert_eq!(ids("sources:Bernays"), vec!["source-hit"]);
    assert!(ids("kind:bogus").is_empty(), "unknown filter value must return 0 hits");

    // Combined filter + text (AND semantics).
    assert_eq!(ids("kind:claim Crystallizing"), vec!["source-hit", "body-hit"]);

    // Ctrl+N (Mode::Add) stays title/id/subject-only (no source/body hits).
    let add_ids: Vec<String> = scene.find_results_for(Mode::Add(Role::Child), "Crystallizing").into_iter().map(|(id, _)| id).collect();
    assert!(add_ids.contains(&"title-hit".to_string()));
    assert!(!add_ids.contains(&"source-hit".to_string()), "Ctrl+N must not match sources");
    assert!(!add_ids.contains(&"body-hit".to_string()), "Ctrl+N must not match body");

    // Lens ordering: in-lens matches rank ahead of out-of-lens matches.
    scene.lens = Some("media".into());
    assert_eq!(
        scene.find_results_for(Mode::Go, "Crystallizing").into_iter().map(|(id, _)| id).collect::<Vec<_>>(),
        vec!["source-hit", "body-hit", "title-hit"]
    );
    scene.lens = None;

    // GPU rendering: body snippet drawn, PageDown + wheel scroll work, hit rects clipped inside find_box.
    if let Some(gpu) = gpu() {
        scene.resize(1440.0, 900.0, 1.0);
        scene.find = Some(Find::with_query(Mode::Go, "scrollword"));
        let now = Instant::now();
        let results = scene.find_results();
        assert_eq!(results.len(), 18, "all 18 body matches must be returned (not capped at 8)");

        scene.frame(&gpu, now);
        let box_rect = scene.find_box.expect("find_box drawn");
        assert!(scene.drew("scrollword snippet"), "body match snippet must be drawn inside Find modal");
        assert!(!scene.found.is_empty(), "visible rows must register clickable hit rects");
        for (rect, _) in &scene.found {
            assert!(
                rect.y >= box_rect.y && rect.bottom() <= box_rect.bottom(),
                "hit rect {rect:?} must stay strictly inside find_box {box_rect:?}"
            );
        }
        let first_before = scene.found[0].1.clone();

        // Scroll with PageDown and mouse wheel.
        let paste = || None;
        scene.find_key(&winit::keyboard::Key::Named(winit::keyboard::NamedKey::PageDown), None, false, false, false, now, &paste);
        scene.frame(&gpu, now);
        assert!(scene.find.as_ref().unwrap().chosen > 0, "PageDown must move selection in Mode::Go");
        let mid_x = (box_rect.x + box_rect.w / 2.0) * scene.scale;
        let mid_y = (box_rect.y + box_rect.h / 2.0) * scene.scale;
        scene.scroll_at(mid_x, mid_y, 5.0);
        scene.frame(&gpu, now);
        assert_ne!(scene.found[0].1, first_before, "mouse wheel must scroll Mode::Go results");
        let box_after = scene.find_box.expect("find_box drawn after scroll");
        let last_hit = scene.found.last().expect("scrolled rows present");
        assert!(
            last_hit.0.bottom() <= box_after.bottom(),
            "last visible row hit rect {:?} must stay inside find_box {:?}",
            last_hit.0,
            box_after
        );
    }
}

#[test]
fn reading_pane_scrollbar_renders_only_when_notes_overflow_and_moves_with_scroll() {
    let Some(gpu) = gpu() else { return };

    let dir = delve::testdir::TestDir::new("reading-scrollbar-frame");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::write(dir.join("pages/short.md"), "---\ntitle: Short Note\nparents:\n  - library\n---\nJust one brief line.\n").unwrap();
    let mut long_body = String::from("---\ntitle: Long Note\nparents:\n  - library\n---\n");
    for i in 0..90 {
        long_body.push_str(&format!("Paragraph {i}: detailed research notes that overflow the reading pane height.\n\n"));
    }
    std::fs::write(dir.join("pages/long.md"), long_body).unwrap();

    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.resize(1440.0, 900.0, 1.0);
    let now = Instant::now();

    let find_scrollbar = |quads: &[Quad], glass: Rect, body_right: f32, s: f32| -> Vec<[f32; 4]> {
        quads
            .iter()
            .filter(|q| {
                q.picture.is_none()
                    && q.segment.is_none()
                    && q.shape[0] > 0.5
                    && q.shape[1] == 0.0
                    && q.rect[2] >= 3.0 * s
                    && q.rect[2] <= 6.0 * s
                    && q.rect[3] >= 20.0 * s
                    && q.rect[0] >= body_right * s
                    && q.rect[0] + q.rect[2] <= glass.right() * s + 0.5
                    && q.rect[1] >= glass.y * s - 0.5
                    && q.rect[1] + q.rect[3] <= glass.bottom() * s + 0.5
            })
            .map(|q| q.rect)
            .collect()
    };

    // Short note: no scrollbar quads.
    scene.go("short", now, false);
    let q_short = scene.frame(&gpu, now);
    let glass = scene.look().notes_glass(scene.layout.notes);
    let (bx, bw) = scene.body_column();
    assert!(find_scrollbar(&q_short, glass, bx + bw, scene.scale).is_empty(), "short note must emit no scrollbar");

    // Long note at top scroll: track + thumb present, thumb at top of track.
    scene.go("long", now, false);
    let q_top = scene.frame(&gpu, now);
    let bars_top = find_scrollbar(&q_top, glass, bx + bw, scene.scale);
    assert_eq!(bars_top.len(), 2, "long note must draw track + thumb scrollbar quads, got {bars_top:?}");
    let track = bars_top[0];
    let thumb_top = bars_top[1];
    assert!(thumb_top[3] >= 24.0, "thumb height >= 24 px, got {}", thumb_top[3]);
    assert!((thumb_top[1] - track[1]).abs() <= 1.5, "thumb starts at track top at scroll=0: thumb={thumb_top:?} track={track:?}");

    // Scroll to bottom: thumb reaches bottom of track.
    scene.scroll_notes(100_000.0);
    let q_bot = scene.frame(&gpu, now);
    let bars_bot = find_scrollbar(&q_bot, glass, bx + bw, scene.scale);
    assert_eq!(bars_bot.len(), 2, "scrolled long note draws track + thumb");
    let thumb_bot = bars_bot[1];
    assert!(thumb_bot[1] > thumb_top[1] + 20.0, "thumb moves down on scroll: top={thumb_top:?} bot={thumb_bot:?}");
    assert!(
        ((thumb_bot[1] + thumb_bot[3]) - (track[1] + track[3])).abs() <= 1.5,
        "thumb bottom reaches track bottom at max scroll: thumb={thumb_bot:?} track={track:?}"
    );

    // Edit mode (with and without in-note Ctrl+F find bar, Default & Silicon rig):
    // thumb bottom reaches track bottom at max scroll.
    for style in [crate::looks::Style::Default, crate::looks::Style::SiliconRig] {
        scene.set_style(style);
        scene.go("long", now, false);
        scene.start_edit();
        assert!(scene.edit.is_some(), "{style:?}: edit mode opened on long note");
        let _ = scene.frame(&gpu, now);
        scene.scroll_notes(100_000.0);
        let q_edit = scene.frame(&gpu, now);
        let edit_glass = scene.look().notes_glass(scene.layout.notes);
        let (ebx, ebw) = scene.body_column();
        let bars_edit = find_scrollbar(&q_edit, edit_glass, ebx + ebw, scene.scale);
        assert_eq!(bars_edit.len(), 2, "{style:?} edit mode draws track + thumb: {bars_edit:?}");
        let (e_track, e_thumb) = (bars_edit[0], bars_edit[1]);
        assert!(
            ((e_thumb[1] + e_thumb[3]) - (e_track[1] + e_track[3])).abs() <= 1.5,
            "{style:?} edit mode thumb bottom must reach track bottom at max scroll: thumb={e_thumb:?} track={e_track:?}"
        );

        // With in-note Ctrl+F find bar open, thumb bottom STILL reaches track bottom.
        scene.edit_find_start();
        let _ = scene.frame(&gpu, now);
        scene.scroll_notes(100_000.0);
        let q_find = scene.frame(&gpu, now);
        let bars_find = find_scrollbar(&q_find, edit_glass, ebx + ebw, scene.scale);
        assert_eq!(bars_find.len(), 2, "{style:?} edit+find draws track + thumb: {bars_find:?}");
        let (f_track, f_thumb) = (bars_find[0], bars_find[1]);
        assert!(
            ((f_thumb[1] + f_thumb[3]) - (f_track[1] + f_track[3])).abs() <= 1.5,
            "{style:?} edit+find thumb bottom must reach track bottom at max scroll: thumb={f_thumb:?} track={f_track:?}"
        );
        scene.edit_find_close();
        assert!(scene.end_edit(), "{style:?}: edit closed cleanly");
    }
    scene.set_style(crate::looks::Style::Default);

    // Detached Page Window (Ctrl+Shift+P): long note shows scrollbar, short note hides it.
    scene.go("long", now, false);
    scene.open_page_window(720.0, 900.0, 1.0);
    let (p_glass, p_body_right) = scene.on_page(|s| {
        let mut g = s.look().notes_glass(s.layout.notes);
        g.x -= crate::plex::PAGE_X;
        let (x, w) = s.body_column();
        (g, x + w - crate::plex::PAGE_X)
    });
    let pq_long = scene.page_frame(&gpu, now);
    assert_eq!(find_scrollbar(&pq_long, p_glass, p_body_right, 1.0).len(), 2, "detached page window draws scrollbar on long note");
    scene.go("short", now, false);
    let pq_short = scene.page_frame(&gpu, now);
    assert!(find_scrollbar(&pq_short, p_glass, p_body_right, 1.0).is_empty(), "detached page window omits scrollbar on short note");
}

#[test]
fn card_sublines_hide_no_label_on_non_claims_show_child_counts_and_keep_unlabelled_claims() {
    let Some(gpu) = gpu() else { return };

    let dir = delve::testdir::TestDir::new("card-sublines-frame");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    let write_page = |id: &str, text: &str| std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();

    write_page("parent-nonclaims", "---\ntitle: Non-claims Parent\nparents:\n  - library\nchildren:\n  - thing-kids\n  - thing-one\n  - thing-leaf\n  - q-open\n  - hunch-p\n  - pos-for | for\n  - work-p\n  - group-p\n  - long-p\n---\nNotes.\n");
    write_page("thing-kids", "---\ntitle: Thing With Kids\nkind: thing\n---\n");
    for i in 0..3 {
        write_page(&format!("tk{i}"), &format!("---\ntitle: TK {i}\nparents:\n  - thing-kids\n---\n"));
    }
    write_page("thing-one", "---\ntitle: Thing With One\nkind: thing\n---\n");
    write_page("to0", "---\ntitle: TO 0\nparents:\n  - thing-one\n---\n");
    write_page("thing-leaf", "---\ntitle: Thing Leaf\nkind: thing\n---\n");
    write_page("q-open", "---\ntitle: Open Question?\nkind: question\n---\n");
    write_page("hunch-p", "---\ntitle: Quiet Hunch\nkind: hunch\n---\n");
    write_page("pos-for", "---\ntitle: Stance Position\nkind: position\n---\n");
    write_page("work-p", "---\ntitle: Book Work\nkind: work\n---\n");
    write_page("group-p", "---\ntitle: Research Group\nkind: group\n---\n");
    write_page("long-p", "---\ntitle: Long Essay\nlong: true\n---\n");

    write_page("parent-claims", "---\ntitle: Claims Parent\nparents:\n  - library\nchildren:\n  - claim-none\n  - claim-doc | DOCUMENTED\n  - claim-agent | agent: DISPUTED\n---\nNotes.\n");
    write_page("claim-none", "---\ntitle: Unlabelled Claim\nkind: claim\n---\n");
    write_page("claim-doc", "---\ntitle: Documented Claim\nkind: claim\nlabel: DOCUMENTED\n---\n");
    write_page("claim-agent", "---\ntitle: Agent Claim\nkind: claim\n---\n");

    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.resize(1440.0, 900.0, 1.0);
    let now = Instant::now();

    let has_card_no_label = |made: &[String]| {
        made.iter().any(|m| {
            let lo = m.to_lowercase();
            lo == "no label" || lo.ends_with("· no label")
        })
    };

    // Default look on non-claims: no "no label", child counts shown, stance shown, no dangling separators.
    scene.pick_theme("obsidian-dark");
    scene.go("parent-nonclaims", now, false);
    scene.frame(&gpu, now);
    assert!(!has_card_no_label(&scene.made), "Default non-claims must not draw no label: {:?}", scene.made);
    assert!(scene.drew("3 children"), "Default non-claim with 3 children shows \"3 children\": {:?}", scene.made);
    assert!(scene.drew("1 child"), "Default non-claim with 1 child shows \"1 child\": {:?}", scene.made);
    assert!(scene.made.iter().any(|m| m.eq_ignore_ascii_case("for")), "Default FOR position shows stance without no label: {:?}", scene.made);
    for leaf_prefix in ["hunch · ", "work · ", "group · ", "long note · "] {
        assert!(!scene.made.iter().any(|m| m.to_lowercase() == leaf_prefix), "leaf non-claim must not draw dangling separator {leaf_prefix:?}");
    }

    // Silicon rig on non-claims: no "NO LABEL", child counts not duplicated on foot line, stance shown.
    scene.pick_theme("silicon-rig-dark");
    scene.frame(&gpu, now);
    assert!(!has_card_no_label(&scene.made), "Silicon rig non-claims must not draw NO LABEL: {:?}", scene.made);
    assert!(!scene.drew("3 children") && !scene.drew("1 child") && !scene.drew("3 CHILDREN") && !scene.drew("1 CHILD"), "Silicon rig must not duplicate child counts on foot line: {:?}", scene.made);
    assert!(scene.made.iter().any(|m| m.eq_ignore_ascii_case("for")), "Silicon rig FOR position shows stance without NO LABEL: {:?}", scene.made);

    // Claims in Default and Silicon rig: unlabelled claim keeps "no label" / "NO LABEL"; labelled cards keep labels.
    scene.pick_theme("obsidian-dark");
    scene.go("parent-claims", now, false);
    scene.frame(&gpu, now);
    assert!(has_card_no_label(&scene.made), "Default unlabelled claim must still draw no label: {:?}", scene.made);
    assert!(scene.made.iter().any(|m| m.to_lowercase().contains("documented")), "Default documented claim keeps label");
    assert!(scene.made.iter().any(|m| m.to_lowercase().contains("agent")), "Default agent-labelled claim keeps label");

    scene.pick_theme("silicon-rig-dark");
    scene.frame(&gpu, now);
    assert!(has_card_no_label(&scene.made), "Silicon rig unlabelled claim must still draw NO LABEL: {:?}", scene.made);
    assert!(scene.made.iter().any(|m| m.to_lowercase().contains("documented")), "Silicon rig documented claim keeps label");
}

#[test]
fn scene_new_isolates_state_files_from_user_state_home() {
    let dir = library_folder("state-isolation");
    let live_delve_state = delve::state::home().join("delve");

    // Without an explicit StateHomeGuard, Scene::new in tests must never point
    // at the user's live ~/.local/state/delve/* files (regression: tests that
    // switched to Silicon Rig overwrote live settings on every bin/test run).
    let mut scene = Scene::new(dir.to_path_buf());
    assert!(
        !scene.settings_file.starts_with(&live_delve_state),
        "Scene::new settings_file leaked into live state home: {}",
        scene.settings_file.display()
    );
    assert!(
        !scene.pulse_file.starts_with(&live_delve_state),
        "Scene::new pulse_file leaked into live state home: {}",
        scene.pulse_file.display()
    );
    assert!(
        !scene.lens_file.starts_with(&live_delve_state),
        "Scene::new lens_file leaked into live state home: {}",
        scene.lens_file.display()
    );
    assert!(
        !scene.unsaved.starts_with(&live_delve_state),
        "Scene::new unsaved dir leaked into live state home: {}",
        scene.unsaved.display()
    );

    // Mutating style, theme, lens, and pins writes only inside the isolated state dir.
    scene.set_style(crate::looks::Style::SiliconRig);
    scene.pick_theme("silicon-rig-dark");
    scene.set_lens(Some("history".into()));
    scene.go("topic", Instant::now(), false);
    scene.toggle_pin();
    assert!(scene.settings_file.is_file(), "isolated settings file written");
    assert!(scene.lens_file.is_file(), "isolated lens file written");

    // When a test explicitly sets delve::state::set_home(Some(..)), Scene::new
    // still honors that thread-local override.
    let custom_state = delve::testdir::TestDir::new("state-isolation-override");
    let _guard = StateHomeGuard::set(&custom_state);
    let overridden = Scene::new(dir.to_path_buf());
    assert_eq!(overridden.settings_file, custom_state.join("delve/settings"));
    assert_eq!(overridden.lens_file, custom_state.join("delve/lens"));
}

// ---- This link's line for a tie, served or authored (step 7.5b) ----

/// A topic, the group cpi under it, Bernays under cpi by `served` with a
/// span and a role, and a work under Bernays by `authored`.
fn served_scene(name: &str) -> (Scene, delve::testdir::TestDir) {
    let dir = delve::testdir::TestDir::new(&format!("tie-pane-{name}"));
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
    let pages = [
        ("topic", "title: Topic\nparents:\n  - library\n"),
        ("cpi", "title: Committee on Public Information\nkind: group\nwhere: Washington\nparents:\n  - topic\n"),
        ("bernays", "title: Edward Bernays\nkind: person\nwhen: 1891–1995\nsources:\n  - one\nparents:\n  - cpi | served | when 1917–1919 | as head of the export service | 1\nchildren:\n  - propaganda | authored | 1\n"),
        ("propaganda", "title: Propaganda\nkind: work\nby: Edward Bernays\n"),
    ];
    for (id, lines) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
    }
    let mut scene = Scene::new(dir.to_path_buf());
    scene.dry = Some(Dry::default());
    scene.motion = false;
    scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(2560.0, 1400.0, 1.0);
    (scene, dir)
}

/// Test 16 of 7.5b: with a served, authored or plain link selected, This
/// link says (or doesn't) what the link is, from the page you're on.
#[test]
fn this_link_says_served_and_authored_from_the_page_youre_on() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = served_scene("lines");
    let drawn_with = |scene: &mut Scene, at: &str, selection: Selection| {
        scene.go(at, now, true);
        scene.selection = selection;
        scene.frame(&gpu, now);
        scene.drawn_text()
    };
    let drawn = drawn_with(&mut scene, "bernays", Selection::Cell(Group::Parents, 0));
    // 373 px at 12 px in 360: shrunk to 12, then cut at a word (the
    // owner's pick for long lines); the group's page fits whole.
    assert!(drawn.contains("this served it · 1917–1919 · as head of the export…"), "the person's page, cut at a word at 12 px: {drawn}");
    let drawn = drawn_with(&mut scene, "cpi", Selection::Cell(Group::Children, 0));
    assert!(drawn.contains("served this · 1917–1919 · as head of the export service"), "the group's page: {drawn}");
    let drawn = drawn_with(&mut scene, "bernays", Selection::Cell(Group::Children, 0));
    assert!(drawn.contains("this authored it"), "the person's page, the work selected: {drawn}");
    let drawn = drawn_with(&mut scene, "propaganda", Selection::Cell(Group::Parents, 0));
    assert!(drawn.contains("authored this"), "the work's page: {drawn}");
    let drawn = drawn_with(&mut scene, "cpi", Selection::Cell(Group::Parents, 0));
    assert!(drawn.to_lowercase().contains("this link · parent · topic") && !drawn.contains("served") && !drawn.contains("authored"), "a plain link has no such line: {drawn}");
}

/// Test 14 of 7.5e: This link words a contact jump from the page you're on
/// (Boas taught Sapir, the line on Boas' page); a plain jump has no such
/// line.
#[test]
fn this_link_says_a_contact_jump_from_the_page_youre_on() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let dir = delve::testdir::TestDir::new("contact-pane");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
    let pages = [
        ("topic", "title: Topic\nparents:\n  - library\n"),
        ("boas", "title: Franz Boas\nkind: person\nwhen: 1858–1942\nsources:\n  - one\nparents:\n  - topic\njumps:\n  - sapir | taught | when 1904–1909 | 1\n"),
        ("sapir", "title: Edward Sapir\nkind: person\nwhen: 1884–1939\nparents:\n  - topic\njumps:\n  - other\n"),
        ("other", "title: Other\nparents:\n  - topic\n"),
    ];
    for (id, lines) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
    }
    let mut scene = Scene::new(dir.to_path_buf());
    scene.dry = Some(Dry::default());
    scene.motion = false;
    scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(2560.0, 1400.0, 1.0);
    let mut drawn_with = |at: &str, jump: &str| {
        scene.go(at, now, true);
        let index = scene.list(Group::Jumps).iter().position(|n| n.id == jump).expect("the jump is there");
        scene.selection = Selection::Cell(Group::Jumps, index);
        scene.frame(&gpu, now);
        scene.drawn_text()
    };
    let drawn = drawn_with("sapir", "boas");
    assert!(drawn.contains("taught this · 1904–1909") && !drawn.contains("this taught them"), "the student's page, the teacher selected: {drawn}");
    let drawn = drawn_with("boas", "sapir");
    assert!(drawn.contains("this taught them · 1904–1909"), "the teacher's page: {drawn}");
    let drawn = drawn_with("sapir", "other");
    assert!(!drawn.contains("taught"), "a plain jump has no such line: {drawn}");
}

/// Test 10 of 7.6a: on the question's map, the crux child's card says
/// CRUX; the no-stance child beside it (a question too) says nothing; the
/// `for` child still says FOR.
#[test]
fn a_crux_card_says_crux() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let dir = delve::testdir::TestDir::new("crux-card");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
    let pages = [
        ("q", "title: Is it a religion?\nkind: question\nparents:\n  - library\nchildren:\n  - c | crux\n  - n\n  - f | for\n"),
        ("c", "title: What counts as one?\nkind: question\nsettles: a definition both sides accept\n"),
        ("n", "title: Who asks it?\nkind: question\n"),
        ("f", "title: Geraci\nkind: claim\n"),
    ];
    for (id, lines) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
    }
    let mut scene = Scene::new(dir.to_path_buf());
    scene.dry = Some(Dry::default());
    scene.motion = false;
    scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(2560.0, 1400.0, 1.0);
    scene.go("q", now, true);
    scene.frame(&gpu, now);
    let says_crux = |m: &str| m.to_lowercase().split(" · ").any(|w| w.trim() == "crux");
    assert!(scene.drew_where(says_crux), "the crux card says CRUX: {}", scene.drawn_text());
    assert_eq!(scene.made.put.borrow().iter().filter(|m| says_crux(m)).count(), 1, "one card says it, not the no-stance one: {}", scene.drawn_text());
    assert!(scene.drew_where(|m| m.to_lowercase().split(" · ").any(|w| w.trim() == "for")), "{}", scene.drawn_text());
}

/// Retro of 7.5b: `drew` and `drawn_text` count only text `put` drew. Text
/// made and only measured (a hint that didn't fit, so was never put) is in
/// `made`, not in what the frame drew.
#[test]
fn drew_counts_only_text_that_was_put() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = served_scene("drew");
    scene.go("bernays", now, true);
    scene.frame(&gpu, now);
    let measured = scene.text(&gpu, "zq measured, never put", super::draw::LOOK_SAY);
    assert!(scene.made.iter().any(|m| m == "zq measured, never put"), "made holds what was made");
    assert!(!scene.drew("zq measured") && !scene.drawn_text().contains("zq measured"), "a measured line isn't drawn");
    let mut quads = Vec::new();
    scene.put(&mut quads, &measured, 0.0, 0.0, scene.theme.ink, 1.0);
    assert!(scene.drew("zq measured") && scene.drew_times("zq measured, never put") == 1, "a put line is drawn");
}

/// Review of 7.5b: This link is a fixed height (`DESK_H`), and its line for
/// a served, authored or agent-labelled link must not push the key hint
/// out. Checked on the quads the desk puts (`drawn_text` also holds text
/// that was only measured): the hint's picture is among them, whole
/// inside the desk, below the line's row, on every side of both links, at
/// a 2548x1402 window and a small one, with an agent's label too.
#[test]
fn this_link_keeps_its_hint_under_a_served_or_authored_line() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (_, dir) = served_scene("hint");
    let agent = "title: Edward Bernays\nkind: person\nwhen: 1891–1995\nsources:\n  - one\nparents:\n  - cpi | served | when 1917–1919 | as head of the export service | agent: DOCUMENTED | 1\nchildren:\n  - propaganda | authored | agent: DISPUTED | 1\n";
    let own = std::fs::read_to_string(dir.join("pages/bernays.md")).unwrap();
    for (size, labels) in [((2548.0, 1402.0), "agent"), ((2548.0, 1402.0), "own"), ((1440.0, 900.0), "own")] {
        let text = if labels == "agent" { format!("---\n{agent}---\nText.\n") } else { own.clone() };
        std::fs::write(dir.join("pages/bernays.md"), text).unwrap();
        let mut scene = Scene::new(dir.to_path_buf());
        scene.dry = Some(Dry::default());
        scene.motion = false;
        scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
        scene.board.agents.cards.clear();
        scene.resize(size.0, size.1, 1.0);
        for (at, group) in [("bernays", Group::Parents), ("cpi", Group::Children), ("bernays", Group::Children), ("propaganda", Group::Parents)] {
            scene.go(at, now, true);
            scene.selection = Selection::Cell(group, 0);
            scene.frame(&gpu, now);
            let r = scene.layout.desk.expect("a wide window has This link");
            let n = scene.list(group)[0].clone();
            assert!(n.served || n.authored, "{at} {group:?}: a served or authored link");
            let quads = scene.desk_quads(&gpu, r);
            // A tie takes no stance, so its hint leaves out Ctrl+;.
            let words = if n.label_by_agent { "Ctrl+Enter accepts the agent's label · Ctrl+L sets one" } else { "Ctrl+L label · Del unlinks" };
            let hint = scene.fitted(&gpu, words, super::draw::LOOK_SAY, r.w - 40.0).0;
            let s = scene.scale;
            let put = quads.iter().find(|q| q.picture.as_ref().is_some_and(|p| p.bind == hint.picture.bind));
            let Some(put) = put else { panic!("{at} {group:?} at {size:?} ({labels} labels): the hint isn't drawn") };
            let [_, y, _, h] = put.rect;
            assert!(y >= (r.y + 64.0 + 18.0) * s && y + h <= r.bottom() * s, "{at} {group:?} at {size:?}: the hint at {y}+{h} is not whole inside the desk {r:?}, below the line's row");
        }
    }
}

// ---- `[text](id.md)` page links drawn as links (polish 3c) ----

/// The test library with "Faith and awareness", Claim's text linking it by
/// its file name and Jump by `[[ ]]`, and Kid's (Claim's child) text
/// opening with the same file-name link. On Claim, 2560x1400.
fn page_link_scene(name: &str) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = super::caps::test_scene(name, 2560.0, 1400.0);
    std::fs::write(dir.join("pages/faith-and-awareness.md"), "---\ntitle: Faith and awareness\nkind: claim\n---\nFaith.\n").unwrap();
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\nSee [faith-and-awareness.md](faith-and-awareness.md) and [[Jump]].\n",
    )
    .unwrap();
    std::fs::write(dir.join("pages/kid.md"), "---\ntitle: Kid\nkind: claim\n---\nRead [faith-and-awareness.md](faith-and-awareness.md) first.\n").unwrap();
    scene.reload();
    scene.go("claim", Instant::now(), false);
    (scene, dir)
}

/// The pages the drawn note links go to, in order, with their boxes.
fn page_hits(scene: &Scene) -> Vec<(Rect, String)> {
    scene.note_links.hits.iter().filter_map(|(r, t)| match t { super::text_select::LinkTarget::Page(id) => Some((*r, id.clone())), _ => None }).collect()
}

#[test]
fn the_centre_pages_notes_draw_a_page_link_as_a_link() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = page_link_scene("pl-centre");
    let now = Instant::now();
    scene.frame(&gpu, now);
    let hits = page_hits(&scene);
    let ids: Vec<&str> = hits.iter().map(|(_, id)| id.as_str()).collect();
    assert_eq!(ids, ["faith-and-awareness", "jump"], "the page link, then the [[ ]] one, in reading order");
    let (x, y) = hits[0].0.mid();
    scene.click(x, y, now);
    assert_eq!(scene.focus, "faith-and-awareness", "a click on it goes to its page");
    // The second link, on a fresh page, goes to its own page.
    let (mut scene, _dir2) = page_link_scene("pl-centre-2");
    scene.frame(&gpu, now);
    let hits = page_hits(&scene);
    let (x, y) = hits[1].0.mid();
    scene.click(x, y, now);
    assert_eq!(scene.focus, "jump", "a click on the [[ ]] link goes to its page");
}

#[test]
fn a_card_preview_draws_a_page_link_as_a_link() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = page_link_scene("pl-preview");
    let now = Instant::now();
    scene.selection = Selection::Cell(Group::Children, 0);
    scene.frame(&gpu, now);
    assert!(scene.layout.preview.is_some(), "a 2560x1400 window has the preview");
    let cache = scene.preview.cache.as_ref().expect("Kid's preview is drawn");
    let ids: Vec<&str> = cache.pieces.iter().flat_map(|p| p.links.iter().map(|(id, _, _)| id.as_str())).collect();
    assert_eq!(ids, ["faith-and-awareness"], "Kid's text links Faith and awareness");
}

#[test]
fn navigator_chat_draws_a_page_link_as_a_link() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = page_link_scene("pl-chat");
    let now = Instant::now();
    scene.toggle_chat();
    let model = scene.chat.as_ref().unwrap().chat.model.clone();
    scene.chat.as_mut().unwrap().chat.turns.push(crate::models::Turn {
        who: crate::models::Who::Model(model),
        text: "It rests on [faith-and-awareness.md](faith-and-awareness.md).".into(),
    });
    scene.frame(&gpu, now);
    let hits = page_hits(&scene);
    assert_eq!(hits.iter().map(|(_, id)| id.as_str()).collect::<Vec<_>>(), ["faith-and-awareness"]);
    let (x, y) = hits[0].0.mid();
    scene.click(x, y, now);
    assert_eq!(scene.focus, "faith-and-awareness", "a click on it goes to its page");
}

#[path = "keys_2_tests.rs"]
mod keys_2_tests;
