use super::*;
use crate::agents::{dry_run, new_pages_cap, RunMode, HUNT_LIMIT, HUNT_NEW_PAGES};
use crate::models::{self, ModelId};
use crate::testdir::TestDir;

#[test]
fn run_mode_hunt_constants_and_start_refusal() {
    assert_eq!(HUNT_LIMIT, 15 * 60);
    assert_eq!(HUNT_NEW_PAGES, 5);
    assert_eq!(RunMode::Hunt.limit(), HUNT_LIMIT);
    assert_eq!(RunMode::Hunt.name(), "Hunt");
    assert_eq!(RunMode::Hunt.word(), "hunt");
    assert_eq!(RunMode::Hunt.lock(), models::Mode::Expand);
    assert_eq!(RunMode::from_meta(&serde_json::json!({ "mode": "hunt", "focus": "h" })), RunMode::Hunt);

    let dir = TestDir::new("hunt-mode-cap");
    fs::write(dir.join("request.json"), r#"{"mode":"hunt","focus":"h"}"#).unwrap();
    assert_eq!(new_pages_cap(&dir), HUNT_NEW_PAGES);

    let err = dry_run(&dir, RunMode::Hunt, "", "h", "Hunch", &ModelId::research()).unwrap_err();
    assert_eq!(err, "a hunt can't be started yet");

    // Record summary uses "This Hunt ...".
    let rec = crate::agents::Record {
        run: "1".into(),
        mode: RunMode::Hunt,
        model: None,
        request: "Hunt \"H\"".into(),
        focus: "h".into(),
        focus_title: "H".into(),
        started: 1,
        ended: Some(61),
        running: false,
        pages: vec!["c1".into()],
        changed: vec!["h".into()],
        labels: Vec::new(),
        links: Vec::new(),
        files: Vec::new(),
    };
    assert_eq!(rec.summary(), "This Hunt added 1 page, changed 1 page already there, 0 labels waiting");
}

#[test]
fn hunt_put_back_run_restores_hunch_and_archives_new_page() {
    let lib = TestDir::new("hunt-putback-lib");
    let runs = TestDir::new("hunt-putback-runs");
    fs::create_dir_all(lib.join("pages")).unwrap();
    fs::write(lib.join("README.md"), "# Library\n").unwrap();
    let hunch_before = "---\ntitle: Quay rebuilt after storm\nkind: hunch\nsettles: Harbour ledger\n---\nThe stones look newer.\n";
    fs::write(lib.join("pages/hunch.md"), hunch_before).unwrap();
    let run_dir = runs.join("1799000001");
    fs::create_dir_all(&run_dir).unwrap();
    let req = serde_json::json!({
        "mode": "hunt",
        "focus": "hunch",
        "focus_title": "Quay rebuilt after storm",
        "request": "Hunt \"Quay rebuilt after storm\"",
        "research": lib.to_path_buf(),
        "started": 1799000001
    });
    fs::write(run_dir.join("request.json"), req.to_string()).unwrap();
    let log = run_dir.join("written.log");

    // Simulate hunt writes through page::apply_in + page::tell.
    write::for_review_as(None);
    let mut src = Call { command: "source".into(), words: vec!["hunch".into(), "Harbour ledger (1950)".into()], read: Some("full".into()), ..Call::default() };
    let d1 = crate::page::apply_in(&lib, &src, true, Some(&log)).unwrap();
    crate::page::tell(Some(&log), &d1.change, d1.added.as_deref());
    src = Call { command: "body".into(), words: vec!["hunch".into()], text: Some("The stones look newer.\n\nFound ledger entry.\n".into()), ..Call::default() };
    let d2 = crate::page::apply_in(&lib, &src, true, Some(&log)).unwrap();
    crate::page::tell(Some(&log), &d2.change, d2.added.as_deref());
    let add = Call { command: "add".into(), words: vec!["Storm Ledger".into()], link: Some((Role::Child, "hunch".into())), ..Call::default() };
    let d3 = crate::page::apply_in(&lib, &add, true, Some(&log)).unwrap();
    crate::page::tell(Some(&log), &d3.change, d3.added.as_deref());
    fs::write(run_dir.join("exit"), "0\n").unwrap();

    // Put back as user (not agent).
    let rec = crate::agents::record(&run_dir, &lib).unwrap();
    assert_eq!(rec.mode, RunMode::Hunt);
    assert_eq!(rec.pages, ["storm-ledger"]);
    assert_eq!(rec.changed, ["hunch"]);
    // Run put_back_run on a clean thread where FOR_REVIEW is false.
    let lib_p = lib.to_path_buf();
    let said = std::thread::spawn(move || {
        let g = graph::load(&lib_p);
        write::put_back_run(&lib_p, &g, &rec).unwrap().what
    })
    .join()
    .unwrap();
    assert!(said.starts_with("Put back the Hunt on \"Quay rebuilt after storm\""), "{said}");
    assert_eq!(fs::read_to_string(lib.join("pages/hunch.md")).unwrap(), hunch_before);
    assert!(!lib.join("pages/storm-ledger.md").exists());
}

#[test]
fn hunt_load_validates_request_and_focus() {
    assert_eq!(load(None).unwrap(), None);

    let dir = TestDir::new("hunt-load");
    let log = dir.join("written.log");
    // Missing request.json.
    assert!(load(Some(&log)).is_err());

    // Broken JSON and non-object JSON.
    for bad in ["{broken", "[]", r#"{"mode":42}"#, r#"{"mode":"typo"}"#, r#"{"mode":"hunt"}"#, r#"{"mode":"hunt","focus":"  "}"#] {
        fs::write(dir.join("request.json"), bad).unwrap();
        assert!(load(Some(&log)).is_err(), "{bad} should fail");
    }

    // Valid legacy request without mode and standard non-hunt modes.
    for ok in [r#"{"request":"legacy"}"#, r#"{"mode":"free"}"#, r#"{"mode":"expand"}"#, r#"{"mode":"ask"}"#, r#"{"mode":"garden"}"#] {
        fs::write(dir.join("request.json"), ok).unwrap();
        assert_eq!(load(Some(&log)).unwrap(), None, "{ok} should pass as non-hunt");
    }

    // Valid hunt request reads focus and already-added pages from written.log.
    fs::write(dir.join("request.json"), r#"{"mode":"hunt","focus":"h1"}"#).unwrap();
    fs::write(&log, "added\town-a\nwrote\tpages/own-a.md\n").unwrap();
    let h = load(Some(&log)).unwrap().expect("hunt scope");
    assert_eq!(h.focus(), "h1");
    assert!(h.is_hunch("h1") && h.is_own("own-a") && h.in_scope("h1") && h.in_scope("own-a"));
    assert!(!h.in_scope("other") && h.own_count() == 1);
}

#[test]
fn hunt_preserves_body_rules() {
    assert!(preserves_body("", "Anything."));
    assert!(preserves_body("\n\n", "Anything."));
    assert!(preserves_body("Line 1.\nLine 2.\n\n", "Line 1.\nLine 2.\n\nAdded.\n"));
    assert!(preserves_body("Line 1.\nLine 2.\n", "Line 1.\nLine 2."));
    assert!(!preserves_body("Line 1.\nLine 2.\n", "Line 1.\nLine 2. Same line."));
    assert!(!preserves_body("Line 1.\nLine 2.\n", "Before.\nLine 1.\nLine 2.\n"));
    assert!(!preserves_body("Line 1.\nLine 2.\n", "Line 1 edited.\nLine 2.\n"));
    assert!(!preserves_body("Line 1.\nLine 2.\n", ""));
}

#[test]
fn hunt_rejects_outside_links_in_the_result_of_a_page_step() {
    let lib = TestDir::new("hunt-result-links");
    fs::create_dir(lib.join("pages")).unwrap();
    fs::write(lib.join("README.md"), "# Library\n").unwrap();
    for id in ["idea", "own", "other"] {
        fs::write(lib.join(format!("pages/{id}.md")), format!("---\ntitle: {id}\n---\n")).unwrap();
    }
    let graph = graph::load(&lib);
    let hunt = Hunt { focus: "idea".into(), own: vec!["own".into()], run_dir: lib.to_path_buf() };
    for id in ["idea", "own"] {
        for role in [Role::Jump, Role::Child, Role::Parent] {
            let change = write::link(&graph, id, role, "other").unwrap();
            assert!(hunt.check_change(&change, None).is_err(), "{id} {role:?}");
            change.undo().unwrap();
        }
    }
}

#[test]
fn hunt_diff_catches_source_removal_rewording_and_protected_fields() {
    let before = "---\ntitle: Hunch title\nkind: hunch\nsettles: The ledger\nwhen: 1950\nsubjects: [history]\naka: Two hands\nsources:\n  - \"Old book (read: summary)\"\nparents:\n  - parent\n---\nOld text.\n";
    let retagged = before.replace("(read: summary)", "(read: full)").replace("kind: hunch", "kind: claim\nlabel: agent: DOCUMENTED");
    assert!(check_hunch_diff(before, &retagged).is_ok());

    let appended_source = before.replace("  - \"Old book (read: summary)\"\n", "  - \"Old book (read: summary)\"\n  - \"New book (read: full)\"\n");
    assert!(check_hunch_diff(before, &appended_source).is_ok());

    let cited_parent = before.replace("  - parent\n", "  - parent | 1\n");
    assert!(check_hunch_diff(before, &cited_parent).is_ok());

    // Rewording or removing an existing source is caught.
    let reworded = before.replace("Old book", "Different book");
    assert!(check_hunch_diff(before, &reworded).is_err());
    let removed = before.replace("sources:\n  - \"Old book (read: summary)\"\n", "");
    assert!(check_hunch_diff(before, &removed).is_err());

    // Changing parents, title, settles, when, subjects, aka or old text is caught.
    for bad in [
        before.replace("  - parent\n", "  - parent\n  - other\n"),
        before.replace("title: Hunch title", "title: New title"),
        before.replace("settles: The ledger", "settles: Something else"),
        before.replace("when: 1950", "when: 1951"),
        before.replace("subjects: [history]", "subjects: [trade]"),
        before.replace("aka: Two hands", "aka: Other"),
        before.replace("Old text.", "Edited text."),
    ] {
        assert!(check_hunch_diff(before, &bad).is_err(), "should fail:\n{bad}");
    }
}

#[test]
fn parse_looked_and_entries_validate_date_and_paragraphs() {
    assert_eq!(parse_looked("Looked Dec 9 2026: Checked archive."), Some(("Dec 9 2026", "Checked archive.")));
    assert_eq!(parse_looked("Looked Dec 21 2026: Found nothing in 1950 ledger."), Some(("Dec 21 2026", "Found nothing in 1950 ledger.")));
    for bad in [
        "Looked Dec 09 2026: leading zero",
        "Looked Dec 0 2026: zero day",
        "Looked Dec 32 2026: too big",
        "Looked Feb 30 2026: bad feb day",
        "Looked Apr 31 2026: bad apr day",
        "Looked Foo 9 2026: bad month",
        "Looked Dec 9 26: short year",
        "Looked Dec 9 2026:   ",
        "Looked Dec 9 2026: line 1\nline 2",
        "Checked Dec 9 2026: wrong prefix",
    ] {
        assert_eq!(parse_looked(bad), None, "{bad}");
    }
    let body = "Original note.\n\nLooked Dec 9 2026: First try.\n\nLooked Dec 21 2026: Second try.\n\nExtra note.\n";
    assert_eq!(
        looked_entries(body),
        vec![("Dec 9 2026", "First try."), ("Dec 21 2026", "Second try.")]
    );
}
