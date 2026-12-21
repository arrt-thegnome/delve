use super::*;

#[test]
fn t01_looked_appends_dated_paragraph_flattens_breaks_and_replaces_in_both_agent_envs() {
    let w = World::hunt("basic");
    let before = w.hunch();

    // First call (DELVE_AGENT + DELVE_AGENT_LOG), with line breaks in TEXT.
    let o = w.agent(&["looked", "Checked harbour archive\nand customs roll\r\nfor 1950."], None, DEC_21_2026);
    assert!(o.status.success(), "looked 1 failed: {}", stderr(&o));
    let expected_first = format!("{before}\nLooked Dec 21 2026: Checked harbour archive and customs roll for 1950.\n");
    assert_eq!(w.hunch(), expected_first);
    assert!(w.run.join("before/hunch.md").is_file(), "before copy kept");
    assert!(w.run.join("after/hunch.md").is_file(), "after copy kept");
    assert!(!w.run.join("before/hunch.md.gap").exists(), "no gap on clean write");
    assert!(fs::read_to_string(&w.log).unwrap().contains("wrote\t"), "written.log updated");

    // Second call in the same run (using DELVE_AGENT_LOG alone) replaces only this run's paragraph.
    let o = w.logged(&["looked", "Checked harbour archive and parish rolls; no 1950 ledger."], None, DEC_21_2026);
    assert!(o.status.success(), "looked 2 failed: {}", stderr(&o));
    let expected_second = format!("{before}\nLooked Dec 21 2026: Checked harbour archive and parish rolls; no 1950 ledger.\n");
    assert_eq!(w.hunch(), expected_second);
    assert!(!w.run.join("before/hunch.md.gap").exists(), "no gap on same-run replacement");

    // Also works on a hunch with an empty initial body.
    let empty = World::hunt("empty-body");
    fs::write(empty.dir.join("pages/hunch.md"), "---\ntitle: Empty hunch\nkind: hunch\nsettles: Ledger\n---\n").unwrap();
    let o = empty.logged(&["looked", "No archive entry found."], None, DEC_21_2026);
    assert!(o.status.success(), "empty body looked 1: {}", stderr(&o));
    assert!(empty.hunch().ends_with("---\nLooked Dec 21 2026: No archive entry found.\n"), "{}", empty.hunch());
    let o = empty.agent(&["looked", "Still nothing in parish books."], None, DEC_21_2026);
    assert!(o.status.success(), "empty body looked 2: {}", stderr(&o));
    assert!(empty.hunch().ends_with("---\nLooked Dec 21 2026: Still nothing in parish books.\n"), "{}", empty.hunch());
}

#[test]
fn looked_keeps_last_line_whitespace_across_repeated_searches() {
    for (i, ending) in ["  \n", "\t\r\n \t\r\n", "  ", "\t\n\n\n"].iter().enumerate() {
        let w = World::hunt(&format!("hard-break-{i}"));
        let original = w.hunch().replace("Second line.\n", &format!("Second line.{ending}"));
        fs::write(w.dir.join("pages/hunch.md"), &original).unwrap();
        let prefix = original.split_once("Second line.").unwrap().0;
        let last = ending.lines().next().unwrap();
        let first = w.agent(&["looked", "First."], None, DEC_21_2026);
        assert!(first.status.success(), "{}", stderr(&first));
        let second = w.logged(&["looked", "Second."], None, DEC_22_EARLY);
        assert!(second.status.success(), "{}", stderr(&second));
        assert_eq!(w.hunch(), format!("{prefix}Second line.{last}\n\nLooked Dec 22 2026: Second.\n"));
        assert_eq!(fs::read_to_string(w.run.join("before/hunch.md")).unwrap(), original);
    }
}

#[test]
fn looked_preserves_later_text_byte_for_byte() {
    let w = World::hunt("later-hard-break");
    let first = w.agent(&["looked", "First."], None, DEC_21_2026);
    assert!(first.status.success(), "{}", stderr(&first));
    // Simulate a later logged write with a Markdown hard break and blank line.
    let saved = format!("{}\nLater paragraph.  \n\n", w.hunch());
    fs::write(w.dir.join("pages/hunch.md"), &saved).unwrap();
    fs::write(w.run.join("after/hunch.md"), &saved).unwrap();
    let second = w.logged(&["looked", "Second."], None, DEC_21_2026);
    assert!(second.status.success(), "{}", stderr(&second));
    assert_eq!(w.hunch(), saved.replace("First.", "Second."));
}

#[test]
fn t02_looked_keeps_earlier_same_day_hunt_preserves_text_below_and_replaces_across_midnight() {
    let w = World::hunt("two-hunts");
    let before = w.hunch();

    // Hunt 1 runs on Dec 21 2026.
    let o = w.agent(&["looked", "Checked harbour archive."], None, DEC_21_2026);
    assert!(o.status.success(), "hunt 1 looked: {}", stderr(&o));
    let after_hunt_1 = format!("{before}\nLooked Dec 21 2026: Checked harbour archive.\n");
    assert_eq!(w.hunch(), after_hunt_1);

    // Hunt 2 runs on the SAME date, even starting with identical text: must leave two paragraphs.
    let (run2, log2) = w.new_hunt_run("1797854500");
    let o = w.agent_with_log(&log2, &["looked", "Checked harbour archive."], None, DEC_21_LATE);
    assert!(o.status.success(), "hunt 2 looked 1: {}", stderr(&o));
    let after_hunt_2_first = format!("{after_hunt_1}\nLooked Dec 21 2026: Checked harbour archive.\n");
    assert_eq!(w.hunch(), after_hunt_2_first);

    // Hunt 2 adds other text below its own line via `delve body`.
    let body_with_extra = "Original hunch text.\nSecond line.\n\nLooked Dec 21 2026: Checked harbour archive.\n\nLooked Dec 21 2026: Checked harbour archive.\n\nExtra context added below.\n";
    let o = w.agent_with_log(&log2, &["body", "hunch"], Some(body_with_extra), DEC_21_LATE);
    assert!(o.status.success(), "hunt 2 body append: {}", stderr(&o));

    // Hunt 2 updates its line after midnight (Dec 22 2026): replaces ONLY Hunt 2's line,
    // keeps Hunt 1's Dec 21 line above AND keeps the extra text below.
    let o = w.logged_with_log(&log2, &["looked", "Checked customs and parish rolls too."], None, DEC_22_EARLY);
    assert!(o.status.success(), "hunt 2 looked across midnight: {}", stderr(&o));
    let expected = format!(
        "{before}\nLooked Dec 21 2026: Checked harbour archive.\n\nLooked Dec 22 2026: Checked customs and parish rolls too.\n\nExtra context added below.\n"
    );
    assert_eq!(w.hunch(), expected);
    assert!(!run2.join("before/hunch.md.gap").exists(), "clean replacement leaves no gap");
}

#[test]
fn t03_looked_refusals_cover_modes_claims_empty_text_args_and_outside_wiki_mentions() {
    // Refused outside a run (by hand), under DELVE_READ_ONLY, and with bad arg counts.
    let w = World::hunt("refusals");
    let before = snapshot(&w.dir);
    let log_before = w.log_bytes();
    for (label, o) in [
        ("by hand", w.by_hand(&["looked", "Checked archive."], &[])),
        ("read only", w.by_hand(&["looked", "Checked archive."], &[("DELVE_READ_ONLY", OsStr::new("1")), ("DELVE_AGENT_LOG", w.log.as_os_str())])),
        ("no text arg", w.agent(&["looked"], None, DEC_21_2026)),
        ("two args", w.agent(&["looked", "one", "two"], None, DEC_21_2026)),
        ("empty text", w.agent(&["looked", ""], None, DEC_21_2026)),
        ("blank text", w.agent(&["looked", "   \n\t  "], None, DEC_21_2026)),
        ("outside wiki mention", w.agent(&["looked", "Checked [[The winter pier]] for records."], None, DEC_21_2026)),
        ("outside wiki mention logged", w.logged(&["looked", "Checked [[peer]] for records."], None, DEC_21_2026)),
    ] {
        assert_refused(&w, &before, &log_before, &o, label);
    }

    // Refused in every non-hunt mode and with broken/missing request.json.
    for (label, json) in [
        ("free", Some(r#"{"mode":"free","focus":"hunch"}"#)),
        ("expand", Some(r#"{"mode":"expand","focus":"hunch"}"#)),
        ("ask", Some(r#"{"mode":"ask","focus":"hunch","question":"Who?"}"#)),
        ("garden", Some(r#"{"mode":"garden","focus":"hunch"}"#)),
        ("legacy", Some(r#"{"request":"legacy","focus":"hunch"}"#)),
        ("missing-req", None),
        ("broken-req", Some("{not json")),
        ("hunt-no-focus", Some(r#"{"mode":"hunt"}"#)),
        ("hunt-blank-focus", Some(r#"{"mode":"hunt","focus":"  "}"#)),
    ] {
        let other = World::new(label, json);
        let snap = snapshot(&other.dir);
        let log_snap = other.log_bytes();
        assert_refused(&other, &snap, &log_snap, &other.agent(&["looked", "Checked."], None, DEC_21_2026), label);
        assert_refused(&other, &snap, &log_snap, &other.logged(&["looked", "Checked."], None, DEC_21_2026), label);
    }

    // Allowed: mentioning an already-linked page (`other`), self (`hunch`), or an own new child.
    assert!(w.agent(&["add", "Archive Note", "--child-of", "hunch"], None, DEC_21_2026).status.success());
    let o = w.agent(&["looked", "Checked [[The harbour office]], [[hunch]], and [[Archive Note]]."], None, DEC_21_2026);
    assert!(o.status.success(), "in-scope mentions should pass: {}", stderr(&o));

    // Refused once the hunch has been made a claim.
    assert!(w.agent(&["kind", "hunch", "claim"], None, DEC_21_2026).status.success());
    let claim_snap = snapshot(&w.dir);
    let claim_log = w.log_bytes();
    let err = assert_refused(&w, &claim_snap, &claim_log, &w.agent(&["looked", "Checked again."], None, DEC_21_2026), "on claim");
    assert!(err.to_lowercase().contains("claim") || err.to_lowercase().contains("hunch"), "unexpected error: {err}");
}

#[test]
fn t04_looked_refuses_reader_edits_gap_markers_ambiguous_lines_and_body_erasure() {
    // 1. Reader edits hunch after run wrote a source (adds reader's own Looked paragraph):
    // hunt's `looked` must refuse and never erase the reader's paragraph.
    let w = World::hunt("reader-after-source");
    assert!(w.agent(&["source", "hunch", "Harbour Catalogue (1950)", "--read", "summary"], None, DEC_21_2026).status.success());
    let hunch_path = w.dir.join("pages/hunch.md");
    let with_reader = format!("{}\nLooked Dec 21 2026: Reader checked the vault.\n", fs::read_to_string(&hunch_path).unwrap());
    fs::write(&hunch_path, &with_reader).unwrap();
    let before = snapshot(&w.dir);
    let log_before = w.log_bytes();
    assert_refused(&w, &before, &log_before, &w.agent(&["looked", "Hunt checked archives."], None, DEC_21_2026), "reader edit after source");

    // 2. `.gap` marker exists (another hunt write ran after reader edit, creating .gap):
    // hunt's `looked` must refuse and never erase the reader's paragraph.
    assert!(w.agent(&["source", "hunch", "Second Catalogue (1951)", "--read", "summary"], None, DEC_21_2026).status.success());
    assert!(w.run.join("before/hunch.md.gap").exists(), "second source after reader edit writes .gap");
    let before = snapshot(&w.dir);
    let log_before = w.log_bytes();
    assert_refused(&w, &before, &log_before, &w.logged(&["looked", "Hunt checked archives."], None, DEC_21_2026), "gap marker present");

    // 3. Reader edits this run's own `Looked` line after `delve looked`: second call must refuse.
    let w2 = World::hunt("reader-edited-looked");
    assert!(w2.agent(&["looked", "Initial hunt note."], None, DEC_21_2026).status.success());
    let p2 = w2.dir.join("pages/hunch.md");
    fs::write(&p2, fs::read_to_string(&p2).unwrap().replace("Initial hunt note.", "Reader revised this.")).unwrap();
    let before = snapshot(&w2.dir);
    let log_before = w2.log_bytes();
    assert_refused(&w2, &before, &log_before, &w2.agent(&["looked", "Overwrite attempt."], None, DEC_21_2026), "reader edited looked line");

    // 4. Ambiguous replacement: two `Looked` paragraphs added in this run's suffix.
    let w3 = World::hunt("ambiguous");
    assert!(w3.agent(&["looked", "First note."], None, DEC_21_2026).status.success());
    let two_looked = "Original hunch text.\nSecond line.\n\nLooked Dec 21 2026: First note.\n\nLooked Dec 21 2026: Second note.\n";
    assert!(w3.agent(&["body", "hunch"], Some(two_looked), DEC_21_2026).status.success());
    let before = snapshot(&w3.dir);
    let log_before = w3.log_bytes();
    assert_refused(&w3, &before, &log_before, &w3.agent(&["looked", "Third note."], None, DEC_21_2026), "two looked paragraphs in suffix");

    // 5. Multi-line paragraph containing a Looked line in suffix: refuse so attached line isn't lost.
    let w4 = World::hunt("multiline");
    let attached = "Original hunch text.\nSecond line.\n\nLooked Dec 21 2026: First note.\nAttached line.\n";
    assert!(w4.agent(&["body", "hunch"], Some(attached), DEC_21_2026).status.success());
    let before = snapshot(&w4.dir);
    let log_before = w4.log_bytes();
    assert_refused(&w4, &before, &log_before, &w4.agent(&["looked", "Replacement."], None, DEC_21_2026), "multiline looked paragraph");

    // 6. Direct `body` and `page` edits still cannot erase or replace an earlier `Looked` line.
    let w5 = World::hunt("no-body-erase");
    assert!(w5.agent(&["looked", "Earlier search."], None, DEC_21_2026).status.success());
    let before = snapshot(&w5.dir);
    let log_before = w5.log_bytes();
    let erased = "Original hunch text.\nSecond line.\n";
    let replaced = "Original hunch text.\nSecond line.\n\nLooked Dec 21 2026: Rewritten directly.\n";
    for (label, args, stdin) in [
        ("body erase looked", &["body", "hunch"][..], erased),
        ("body replace looked", &["body", "hunch"][..], replaced),
        ("page replace looked", &["page"][..], &format!("id: hunch\n---\n{replaced}")),
    ] {
        assert_refused(&w5, &before, &log_before, &w5.agent(args, Some(stdin), DEC_21_2026), label);
    }
}

#[test]
fn t05_undo_and_keep_work_for_found_and_not_found_hunts() {
    // --- Found hunt (for): kind, source, text, label, and one new child page ---
    let found = World::hunt("found-for");
    let hunch_before = found.hunch();
    let child_doc = "title: Harbour Ledger 1950\nchild-of: hunch\nkind: claim\nsource: Vell Harbour Ledger (1950), f. 4 --read full\nlabel: documented\nlink-label: documented\nstance: for\ncite: 1\n---\nTwo distinct hands alternate across the 1950 entries.\n";
    assert!(found.agent(&["page"], Some(child_doc), DEC_21_2026).status.success());
    assert!(found.agent(&["kind", "hunch", "claim"], None, DEC_21_2026).status.success());
    assert!(found.agent(&["source", "hunch", "Vell Harbour Ledger (1950), f. 4", "--read", "full"], None, DEC_21_2026).status.success());
    let appended = "Original hunch text.\nSecond line.\n\nConfirmed in the 1950 harbour ledger.\n";
    assert!(found.agent(&["body", "hunch"], Some(appended), DEC_21_2026).status.success());
    assert!(found.agent(&["label", "hunch", "documented"], None, DEC_21_2026).status.success());
    fs::write(found.run.join("exit"), "0\n").unwrap();

    // CLI refuses keep and putback by design.
    let run_id = found.run.file_name().unwrap().to_str().unwrap();
    for cmd in ["keep", "putback"] {
        let o = found.by_hand(&[cmd, run_id], &[("DELVE_AGENTS", found.runs.as_os_str())]);
        assert!(!o.status.success() && stderr(&o).contains("user-only"), "{cmd}: {}", stderr(&o));
    }

    let rec = agents::record(&found.run, &found.dir).unwrap();
    assert_eq!(rec.mode, RunMode::Hunt);
    assert_eq!(rec.pages, ["harbour-ledger-1950"]);
    assert_eq!(rec.changed, ["hunch"]);

    // Put back all restores hunch byte for byte and archives the new page.
    let post_hunt_hunch = found.hunch();
    let post_hunt_child = fs::read_to_string(found.dir.join("pages/harbour-ledger-1950.md")).unwrap();
    let g = graph::load(&found.dir);
    let putback = write::put_back_run(&found.dir, &g, &rec).unwrap();
    assert!(putback.what.starts_with("Put back the Hunt on "), "{}", putback.what);
    assert_eq!(found.hunch(), hunch_before, "hunch restored byte for byte");
    assert!(!found.dir.join("pages/harbour-ledger-1950.md").exists(), "new page removed from pages/");
    assert_eq!(fs::read_to_string(found.dir.join("archives/harbour-ledger-1950.md")).unwrap(), post_hunt_child, "new page archived");

    // Undo of Put back all restores post-hunt state, then Keep all leaves a claim with reader's label.
    putback.undo().unwrap();
    assert_eq!(found.hunch(), post_hunt_hunch);
    assert!(found.dir.join("pages/harbour-ledger-1950.md").is_file());
    let rec = agents::record(&found.run, &found.dir).unwrap();
    let g = graph::load(&found.dir);
    let kept = write::keep_run(&found.dir, &g, &rec).unwrap();
    assert!(kept.what.starts_with("Kept the Hunt on "), "{}", kept.what);
    let g_after = graph::load(&found.dir);
    let h = g_after.get("hunch").unwrap();
    assert_eq!(h.what, What::Claim);
    assert_eq!(h.label, Label::Documented);
    assert!(!h.label_by_agent, "reader's label after Keep all");
    let c = g_after.get("harbour-ledger-1950").unwrap();
    assert!(!c.proposed && c.label == Label::Documented && !c.label_by_agent);

    // --- Not-found hunt: `delve looked`, then Put back all restores hunch byte for byte ---
    let not_found = World::hunt("not-found");
    let nf_before = not_found.hunch();
    let o = not_found.agent(&["looked", "Checked harbour archive; no 1950 ledger survives."], None, DEC_21_2026);
    assert!(o.status.success(), "not-found looked: {}", stderr(&o));
    fs::write(not_found.run.join("exit"), "0\n").unwrap();

    let rec = agents::record(&not_found.run, &not_found.dir).unwrap();
    assert_eq!(rec.mode, RunMode::Hunt);
    assert!(rec.pages.is_empty());
    assert_eq!(rec.changed, ["hunch"]);
    assert!(rec.labels.is_empty());

    // Keep all has nothing waiting on a plain not-found hunt.
    let g = graph::load(&not_found.dir);
    assert!(write::keep_run(&not_found.dir, &g, &rec).is_err());

    // Put back all restores the hunch byte for byte.
    let putback = write::put_back_run(&not_found.dir, &g, &rec).unwrap();
    assert!(putback.what.starts_with("Put back the Hunt on "), "{}", putback.what);
    assert_eq!(not_found.hunch(), nf_before, "not-found hunch restored byte for byte");

    // Undoing Put back all brings the Looked line back, and `put_back_page` also restores it.
    putback.undo().unwrap();
    assert!(not_found.hunch().contains("Looked Dec 21 2026: Checked harbour archive; no 1950 ledger survives."));
    let g = graph::load(&not_found.dir);
    let agents_mgr = agents::Agents::new(not_found.runs.to_path_buf(), not_found.dir.to_path_buf());
    let (_, archived) = write::put_back_page(&not_found.dir, &g, &agents_mgr, "hunch").unwrap();
    assert!(!archived);
    assert_eq!(not_found.hunch(), nf_before);
}

#[test]
fn t06_help_names_delve_looked() {
    let w = World::hunt("help");
    let o = w.by_hand(&["--help"], &[]);
    assert!(o.status.success());
    assert!(stdout(&o).contains("delve looked"), "help should document delve looked");
}
