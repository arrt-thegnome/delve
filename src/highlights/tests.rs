use super::*;
use crate::testdir::TestDir;
use std::fs;

/// A library with one page, `files/f.pdf` (four bytes, or the fixture
/// where a test reads its pages) and these highlights files (name, text).
fn library(name: &str, highlights: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("highlights-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::create_dir_all(dir.join("files")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    fs::write(dir.join("pages/w.md"), "---\ntitle: W\nkind: work\n---\nA work.\n").unwrap();
    fs::write(dir.join("files/f.pdf"), "1234").unwrap();
    if !highlights.is_empty() {
        fs::create_dir_all(dir.join(FOLDER)).unwrap();
    }
    for (file, text) in highlights {
        fs::write(dir.join(FOLDER).join(file), text).unwrap();
    }
    dir
}

/// The text of a file, None when it isn't there.
fn text_of(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

/// The fixture as `files/f.pdf`: each page's printed label and characters.
#[cfg(feature = "pdf")]
fn fixture_pages(dir: &Path) -> Vec<(Option<String>, Vec<char>)> {
    let _pdf = crate::pdf::test_lock();
    let path = crate::pdf::fixture::write(&dir.join("files"), "f.pdf");
    let pdf = crate::pdf::Pdf::open(&path).unwrap_or_else(|e| panic!("{e}"));
    (1..=pdf.pages()).map(|n| (pdf.label(n).unwrap(), pdf.chars(n).unwrap().into_iter().map(|c| c.c).collect())).collect()
}

#[cfg(feature = "pdf")]
fn page(pages: &[(Option<String>, Vec<char>)], n: usize) -> Page<'_> {
    Page { number: n, pages: pages.len(), label: pages[n - 1].0.as_deref(), chars: &pages[n - 1].1 }
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// Case 1: both line forms read; the heading, blank and indented lines are
/// skipped; a `- ` line in neither form is unreadable, with its number.
#[test]
fn reading_takes_both_line_forms_and_skips_the_rest() {
    let text = "# Highlights: f.pdf\n\n- p. 1 (2): The blackmail letters\n  a note under it\n- p. 3: Closing words\n- p. 4 no colon\n\nA line of prose.\n- not a highlight\n- p. 0: no page 0\n";
    let read = parse(text);
    let got: Vec<(usize, Option<&str>, &str)> = read.list.iter().map(|h| (h.page, h.label.as_deref(), h.quote.as_str())).collect();
    assert_eq!(got, [(2, Some("1"), "The blackmail letters"), (3, None, "Closing words")]);
    assert_eq!(read.list[0].kept, ["  a note under it"], "the indented line belongs to the highlight above it");
    assert!(read.list[1].kept.is_empty());
    assert_eq!((read.list[0].line, read.list[1].line), (3, 5));
    let bad: Vec<(usize, &str)> = read.unreadable.iter().map(|(n, l)| (*n, l.as_str())).collect();
    assert_eq!(bad, [(6, "- p. 4 no colon"), (9, "- not a highlight"), (10, "- p. 0: no page 0")]);
    // A label with a colon or brackets of its own still reads.
    let odd = parse("- p. A: 1 (5): q one\n- p. (a) (6): q two\n");
    let got: Vec<(usize, Option<&str>, &str)> = odd.list.iter().map(|h| (h.page, h.label.as_deref(), h.quote.as_str())).collect();
    assert_eq!(got, [(5, Some("A: 1"), "q one"), (6, Some("(a)"), "q two")]);
    assert_eq!(parse("").list.len(), 0);
}

/// Case 2: a new file is the heading, a blank line, then the line; `(N)`
/// only when the label differs from N; the quote as copied.
#[cfg(feature = "pdf")]
#[test]
fn a_new_file_names_its_pdf_and_holds_the_line_as_copied() {
    let dir = library("new", &[]);
    let pages = fixture_pages(&dir);
    let (_, line) = add(&dir, "f.pdf", &page(&pages, 2), "THE BLACK-MAIL letters").unwrap();
    assert_eq!(line, "- p. 1 (2): The blackmail letters", "the page's own text, black- and mail joined");
    assert_eq!(text_of(&path(&dir, "f.pdf")).unwrap(), "# Highlights: f.pdf\n\n- p. 1 (2): The blackmail letters\n");
    // No label, or a label that is the page's number: no (N).
    let p3 = &pages[2].1;
    for label in [None, Some("3")] {
        let at = Page { number: 3, pages: 3, label, chars: p3 };
        let other = format!("other-{}.pdf", label.is_some());
        let (_, line) = add(&dir, &other, &at, "closing words").unwrap();
        assert_eq!(line, "- p. 3: Closing words", "{label:?}");
    }
    let at = Page { number: 3, pages: 3, label: Some("101"), chars: p3 };
    assert_eq!(add(&dir, "labelled.pdf", &at, "closing words").unwrap().1, "- p. 101 (3): Closing words");
}

/// Case 3: page order first, then the order added; indented and unreadable
/// lines stay as written.
#[cfg(feature = "pdf")]
#[test]
fn an_add_goes_in_page_order_and_keeps_every_other_line() {
    let start = "# Highlights: f.pdf\n\n- p. 1 (2): Lantern keepers\n  note: kept as written\n- p. 2 (3): Closing words\n- p. what\n";
    let dir = library("order", &[("f.pdf.md", start)]);
    let pages = fixture_pages(&dir);
    add(&dir, "f.pdf", &page(&pages, 1), "preface").unwrap();
    let file = path(&dir, "f.pdf");
    assert_eq!(text_of(&file).unwrap(), "# Highlights: f.pdf\n\n- p. i (1): Preface\n- p. 1 (2): Lantern keepers\n  note: kept as written\n- p. 2 (3): Closing words\n- p. what\n");
    add(&dir, "f.pdf", &page(&pages, 2), "stayed hidden").unwrap();
    add(&dir, "f.pdf", &page(&pages, 2), "harbour every night").unwrap();
    assert_eq!(
        text_of(&file).unwrap(),
        "# Highlights: f.pdf\n\n- p. i (1): Preface\n- p. 1 (2): Lantern keepers\n  note: kept as written\n- p. 1 (2): stayed hidden\n- p. 1 (2): harbour every night\n- p. 2 (3): Closing words\n- p. what\n"
    );
}

/// Case 4: each refusal says why in a sentence and leaves the file as it was.
#[cfg(feature = "pdf")]
#[test]
fn refusals_leave_the_file_as_it_was() {
    let dir = library("refuse", &[]);
    let pages = fixture_pages(&dir);
    let file = path(&dir, "f.pdf");
    let none: &[char] = &[];
    for (at, quote, says) in [
        (Page { number: 0, pages: 3, label: None, chars: none }, "Lantern", "no page 0"),
        (Page { number: 4, pages: 3, label: None, chars: none }, "Lantern", "no page 4"),
        (page(&pages, 2), "  ", "words"),
        (page(&pages, 2), "Closing words", "isn't on page 2"),
    ] {
        let err = add(&dir, "f.pdf", &at, quote).unwrap_err();
        assert!(err.contains(says), "{quote:?}: {err}");
        assert!(!file.exists(), "{quote:?}: no file made");
    }
    add(&dir, "f.pdf", &page(&pages, 2), "Lantern keepers").unwrap();
    let before = fs::read(&file).unwrap();
    for (at, quote, says) in [
        (Page { number: 0, pages: 3, label: None, chars: none }, "Lantern", "no page 0"),
        (Page { number: 4, pages: 3, label: None, chars: none }, "Lantern", "no page 4"),
        (page(&pages, 2), "", "words"),
        (page(&pages, 2), "Nothing more to say", "isn't on page 2"),
        (page(&pages, 2), "lantern KEEPERS", "already highlighted"),
    ] {
        let err = add(&dir, "f.pdf", &at, quote).unwrap_err();
        assert!(err.contains(says), "{quote:?}: {err}");
        assert_eq!(fs::read(&file).unwrap(), before, "{quote:?}: byte for byte");
    }
}

/// Case 5: an add's change puts the file back, and removes one it made.
#[cfg(feature = "pdf")]
#[test]
fn undoing_an_add_puts_the_file_back() {
    let dir = library("undo", &[]);
    let pages = fixture_pages(&dir);
    let file = path(&dir, "f.pdf");
    let (made, _) = add(&dir, "f.pdf", &page(&pages, 2), "Lantern keepers").unwrap();
    let after_first = fs::read_to_string(&file).unwrap();
    let (second, _) = add(&dir, "f.pdf", &page(&pages, 3), "Closing words").unwrap();
    second.undo().unwrap();
    assert_eq!(text_of(&file).unwrap(), after_first);
    made.undo().unwrap();
    assert!(!file.exists(), "the add made the file, so its undo removes it");
}

/// Case 6: found again by text on its own page only, as `Pdf::find`
/// matches, with its character range.
#[cfg(feature = "pdf")]
#[test]
fn a_highlight_is_found_again_on_its_page_by_its_text() {
    let page = chars("at the \u{201c}Old World.\u{201d} and more");
    assert_eq!(find_on(&page, "\"Old World.\""), Some(7..19), "straight quotes find curly ones");
    assert_eq!(find_on(&chars("one two three two"), "two"), Some(4..7), "its first match");
    let dir = library("find", &[]);
    let pages = fixture_pages(&dir);
    let p2 = &pages[1].1;
    let found = find_on(p2, "blackmail").expect("black- and mail across the line end");
    let text: String = p2[found.clone()].iter().collect();
    assert_eq!(copy_text(&text), "blackmail", "{text:?}");
    assert_eq!(find_on(p2, "Closing words"), None, "on page 3, saved for page 2: not found");
    assert!(find_on(&pages[2].1, "Closing words").is_some());
    // What a copy of a literal hyphen and line end gives is found again.
    let printed = chars("the black-\r\nmail files");
    assert_eq!(find_on(&printed, &copy_text("black-\r\nmail")), Some(4..16));
}

/// Case 7: scan warns about lines it can't read, files whose PDF isn't
/// here and strays in the folder; a clean file gives none; problems (the
/// exit code) don't change.
#[test]
fn scan_warns_about_bad_lines_missing_pdfs_and_strays() {
    let ours = |graph: &crate::graph::Graph| -> Vec<(String, String, String)> { graph.warnings.iter().filter(|w| w.kind.starts_with("highlight")).map(|w| (w.kind.to_string(), w.page.clone(), w.other.clone())).collect() };
    let plain = crate::graph::load(&library("scan-none", &[]));
    let clean = library("scan-clean", &[("f.pdf.md", "# Highlights: f.pdf\n\n- p. 1 (2): Lantern keepers\n  a note\n- p. 3: Closing words\n")]);
    let graph = crate::graph::load(&clean);
    assert!(ours(&graph).is_empty(), "{:?}", graph.warnings);
    let bad = library(
        "scan-bad",
        &[("f.pdf.md", "# Highlights: f.pdf\n\n- p. 1 (2): fine\n- p. x\n- page 3: no\n"), ("gone.pdf.md", "# Highlights: gone.pdf\n\n- p. 3: fine\n"), ("stray.txt", "x")],
    );
    let graph = crate::graph::load(&bad);
    let s = |k: &str, p: &str, o: &str| (k.to_string(), p.to_string(), o.to_string());
    let mut got = ours(&graph);
    got.sort();
    assert_eq!(
        got,
        [
            s("highlight-file-missing", "highlights/gone.pdf.md", "gone.pdf"),
            s("highlight-not-a-file", "highlights/stray.txt", ""),
            s("highlight-unreadable", "highlights/f.pdf.md", "line 4"),
            s("highlight-unreadable", "highlights/f.pdf.md", "line 5"),
        ]
    );
    let missing = graph.warnings.iter().find(|w| w.kind == "highlight-file-missing").unwrap();
    assert!(missing.text.contains("files/") && missing.text.contains("this machine"), "{}", missing.text);
    assert_eq!(graph.problems, plain.problems, "warnings only: the exit code stays");
    for kind in ["highlight-unreadable", "highlight-file-missing", "highlight-not-a-file"] {
        assert!(crate::graph::WARNING_KINDS.iter().any(|(k, _)| *k == kind), "{kind} is counted");
    }
}

/// Case 8: a rename moves the highlights file and rewrites its heading, in
/// one change; a highlights file at the new name refuses it.
#[test]
fn a_rename_moves_the_highlights_file_with_its_pdf() {
    let text = "# Highlights: f.pdf\n\n- p. 1 (2): Lantern keepers\n  a note\n";
    let dir = library("rename", &[("f.pdf.md", text)]);
    let graph = crate::graph::load(&dir);
    let (change, _) = crate::files::rename(&graph, &dir, "f.pdf", "g.pdf").unwrap();
    assert!(!path(&dir, "f.pdf").exists());
    assert_eq!(text_of(&path(&dir, "g.pdf")).unwrap(), "# Highlights: g.pdf\n\n- p. 1 (2): Lantern keepers\n  a note\n");
    change.undo().unwrap();
    assert_eq!(text_of(&path(&dir, "f.pdf")).unwrap(), text, "undo puts it back");
    assert!(!path(&dir, "g.pdf").exists() && dir.join("files/f.pdf").is_file());

    let taken = "# Highlights: h.pdf\n\n- p. 3: x\n";
    let dir = library("rename-taken", &[("f.pdf.md", text), ("h.pdf.md", taken)]);
    let graph = crate::graph::load(&dir);
    let err = crate::files::rename(&graph, &dir, "f.pdf", "h.pdf").unwrap_err();
    assert!(err.contains("highlights/h.pdf.md"), "{err}");
    assert!(dir.join("files/f.pdf").is_file() && !dir.join("files/h.pdf").exists(), "the PDF stays at its old name");
    assert_eq!((text_of(&path(&dir, "f.pdf")).unwrap(), text_of(&path(&dir, "h.pdf")).unwrap()), (text.to_string(), taken.to_string()));

    // With no highlights of its own, it still never takes over another
    // name's highlights file (merge review round 2).
    let dir = library("rename-orphan", &[("h.pdf.md", taken)]);
    let graph = crate::graph::load(&dir);
    let err = crate::files::rename(&graph, &dir, "f.pdf", "h.pdf").unwrap_err();
    assert!(err.contains("highlights/h.pdf.md"), "{err}");
    assert!(dir.join("files/f.pdf").is_file() && !dir.join("files/h.pdf").exists(), "the PDF stays at its old name");
    assert_eq!(text_of(&path(&dir, "h.pdf")).unwrap(), taken);
}

/// Case 9: trash refuses a file with highlights, naming the count and the
/// file; `file-unlinked` leaves it out.
#[test]
fn a_file_with_highlights_is_not_trashed_or_unlinked() {
    let dir = library("trash", &[("f.pdf.md", "# Highlights: f.pdf\n\n- p. 1 (2): one\n- p. 3: two\n")]);
    fs::write(dir.join("files/loose.pdf"), "5678").unwrap();
    let graph = crate::graph::load(&dir);
    let unlinked: Vec<&str> = graph.warnings.iter().filter(|w| w.kind == "file-unlinked").map(|w| w.page.as_str()).collect();
    assert_eq!(unlinked, ["files/loose.pdf"]);
    let never = |p: &Path| -> Result<(), String> { panic!("nothing is trashed: {}", p.display()) };
    let err = crate::files::trash_unused(&graph, &dir, &["f.pdf".to_string()], &never).unwrap_err();
    assert!(err.contains("f.pdf has 2 highlights in highlights/f.pdf.md"), "{err}");
    assert!(dir.join("files/f.pdf").is_file());
}

/// Case 10: `highlights/` is never read as pages.
#[test]
fn highlights_are_never_pages() {
    let dir = library("pages", &[]);
    let before = crate::graph::load(&dir);
    fs::create_dir_all(dir.join(FOLDER)).unwrap();
    fs::write(path(&dir, "f.pdf"), "---\ntitle: Not a page\n---\n# Highlights: f.pdf\n\n- p. 3: x\n").unwrap();
    let after = crate::graph::load(&dir);
    assert_eq!(before.thoughts.keys().collect::<Vec<_>>(), after.thoughts.keys().collect::<Vec<_>>());
    assert_eq!(before.problems, after.problems);
}

/// PDF 8, case 1: set_note adds, replaces, clears, collapses newlines, keeps
/// other indented lines, undoes byte-for-byte, and refuses bad lines.
#[test]
fn set_note_adds_replaces_clears_and_undoes() {
    let start = "# Highlights: f.pdf\n\n- p. 1 (2): Lantern keepers\n  claim: foo-bar\n- p. 2 (3): Closing words\n";
    let dir = library("set-note", &[("f.pdf.md", start)]);
    let file = path(&dir, "f.pdf");

    // Add note right under target highlight, preserving claim: line and other highlights.
    let c1 = set_note(&dir, "f.pdf", 3, "Check primary\n  archive\tsoon").unwrap();
    let after_add = "# Highlights: f.pdf\n\n- p. 1 (2): Lantern keepers\n  note: Check primary archive soon\n  claim: foo-bar\n- p. 2 (3): Closing words\n";
    assert_eq!(text_of(&file).as_deref(), Some(after_add));
    assert_eq!(c1.what, "Noted p. 1 (2) of f.pdf");
    let parsed = read(&dir, "f.pdf").unwrap();
    assert_eq!(parsed.list[0].note(), Some("Check primary archive soon"));
    assert_eq!(parsed.list[0].kept, ["  note: Check primary archive soon", "  claim: foo-bar"]);
    assert_eq!(parsed.list[1].note(), None);

    // Replace existing note without duplicating.
    let c2 = set_note(&dir, "f.pdf", 3, "Check primary archive").unwrap();
    let after_rep = "# Highlights: f.pdf\n\n- p. 1 (2): Lantern keepers\n  note: Check primary archive\n  claim: foo-bar\n- p. 2 (3): Closing words\n";
    assert_eq!(text_of(&file).as_deref(), Some(after_rep));
    assert_eq!(read(&dir, "f.pdf").unwrap().list[0].note(), Some("Check primary archive"));

    // Undo replace restores previous note.
    c2.undo().unwrap();
    assert_eq!(text_of(&file).as_deref(), Some(after_add));

    // Clear note with whitespace keeps claim: line.
    let c3 = set_note(&dir, "f.pdf", 3, "   \n  ").unwrap();
    assert_eq!(text_of(&file).as_deref(), Some(start));
    assert_eq!(c3.what, "Cleared note on p. 1 (2) of f.pdf");
    assert_eq!(read(&dir, "f.pdf").unwrap().list[0].note(), None);
    assert_eq!(read(&dir, "f.pdf").unwrap().list[0].kept, ["  claim: foo-bar"]);

    // Undo clear restores the note.
    c3.undo().unwrap();
    assert_eq!(text_of(&file).as_deref(), Some(after_add));

    // Undo add restores exact starting bytes.
    c1.undo().unwrap();
    assert_eq!(text_of(&file).as_deref(), Some(start));

    // Clearing when no note exists refuses without writing.
    assert!(set_note(&dir, "f.pdf", 3, "").is_err());
    assert_eq!(text_of(&file).as_deref(), Some(start));

    // Missing or out-of-range line number refuses without writing.
    assert!(set_note(&dir, "f.pdf", 99, "nope").is_err());
    assert!(set_note(&dir, "f.pdf", 1, "heading line").is_err());
    assert!(set_note(&dir, "missing.pdf", 3, "no file").is_err());
    assert_eq!(text_of(&file).as_deref(), Some(start));
}

/// PDF 8, case 2: remove deletes a highlight and all its kept lines, undoes
/// cleanly, removes an empty file so keeps_file returns None, and preserves
/// files that still have prose or unreadable lines.
#[test]
fn remove_deletes_highlight_with_kept_lines_and_empty_file_with_undo() {
    let start = "# Highlights: f.pdf\n\n- p. i (1): Preface\n- p. 1 (2): Lantern keepers\n  note: Check primary archive\n  claim: foo-bar\n- p. 2 (3): Closing words\n";
    let dir = library("remove", &[("f.pdf.md", start)]);
    let file = path(&dir, "f.pdf");

    // Remove middle highlight + kept lines.
    let c1 = remove(&dir, "f.pdf", 4).unwrap();
    let after_mid = "# Highlights: f.pdf\n\n- p. i (1): Preface\n- p. 2 (3): Closing words\n";
    assert_eq!(text_of(&file).as_deref(), Some(after_mid));
    assert_eq!(c1.what, "Removed highlight on p. 1 (2) of f.pdf");
    c1.undo().unwrap();
    assert_eq!(text_of(&file).as_deref(), Some(start));

    // Remove the last highlight in a file with only its heading -> deletes file.
    let one = "# Highlights: solo.pdf\n\n- p. 1 (2): Lantern keepers\n  note: Only one\n";
    fs::write(path(&dir, "solo.pdf"), one).unwrap();
    assert!(keeps_file(&dir, "solo.pdf").is_some());
    let c_last = remove(&dir, "solo.pdf", 3).unwrap();
    assert!(!path(&dir, "solo.pdf").exists(), "empty highlights file is removed");
    assert!(keeps_file(&dir, "solo.pdf").is_none());
    c_last.undo().unwrap();
    assert_eq!(text_of(&path(&dir, "solo.pdf")).as_deref(), Some(one));

    // Removing the only highlight when prose or an unreadable line exists keeps the file.
    let with_prose = "# Highlights: prose.pdf\n\nNotes about this edition.\n- p. 1 (2): Lantern keepers\n";
    fs::write(path(&dir, "prose.pdf"), with_prose).unwrap();
    remove(&dir, "prose.pdf", 4).unwrap();
    assert_eq!(text_of(&path(&dir, "prose.pdf")).as_deref(), Some("# Highlights: prose.pdf\n\nNotes about this edition.\n"));

    let with_bad = "# Highlights: bad.pdf\n\n- p. 1 (2): Lantern keepers\n- not readable\n";
    fs::write(path(&dir, "bad.pdf"), with_bad).unwrap();
    remove(&dir, "bad.pdf", 3).unwrap();
    assert_eq!(text_of(&path(&dir, "bad.pdf")).as_deref(), Some("# Highlights: bad.pdf\n\n- not readable\n"));
}

/// PDF 9, case 1: set_claim adds and replaces `  claim: <id>`, preserves
/// `  note:` and all other bytes, Highlight::claim() and cite_page() read
/// properly, find_claim locates across highlights/*.md, and undo restores.
#[test]
fn set_claim_and_find_claim_preserve_file_and_undo() {
    let start = "# Highlights: f.pdf\n\n- p. iv (2): Lantern keepers\n  note: Check primary archive\n- p. 5: Closing words\n";
    let other = "# Highlights: z-other.pdf\n\n- p. 12: Another quote\n  claim: other-claim\n";
    let dir = library("claim", &[("f.pdf.md", start), ("z-other.pdf.md", other)]);
    let file = path(&dir, "f.pdf");

    // cite_page(): printed label when present, else page number.
    let parsed = parse(start);
    assert_eq!(parsed.list[0].cite_page(), "p. iv");
    assert_eq!(parsed.list[1].cite_page(), "p. 5");
    assert_eq!(parsed.list[0].claim(), None);

    // Add claim id under line 3 (after existing `  note: ...`), preserving every other byte.
    let c1 = set_claim(&dir, "f.pdf", 3, "some-id").unwrap();
    let expected1 = "# Highlights: f.pdf\n\n- p. iv (2): Lantern keepers\n  note: Check primary archive\n  claim: some-id\n- p. 5: Closing words\n";
    assert_eq!(text_of(&file).as_deref(), Some(expected1));
    let after1 = read(&dir, "f.pdf").unwrap();
    assert_eq!(after1.list[0].claim(), Some("some-id"));
    assert_eq!(after1.list[0].note(), Some("Check primary archive"));

    // Calling set_claim again replaces existing `  claim:` without duplicating it.
    let c2 = set_claim(&dir, "f.pdf", 3, "renamed-id").unwrap();
    let expected2 = "# Highlights: f.pdf\n\n- p. iv (2): Lantern keepers\n  note: Check primary archive\n  claim: renamed-id\n- p. 5: Closing words\n";
    assert_eq!(text_of(&file).as_deref(), Some(expected2));
    assert_eq!(expected2.matches("claim:").count(), 1);

    // find_claim scans highlights/*.md in sorted order and finds both claims.
    let (pdf, h) = find_claim(&dir, "renamed-id").unwrap().expect("found renamed-id");
    assert_eq!(pdf, "f.pdf");
    assert_eq!(h.line, 3);
    assert_eq!(h.claim(), Some("renamed-id"));
    let (pdf2, h2) = find_claim(&dir, "other-claim").unwrap().expect("found other-claim");
    assert_eq!(pdf2, "z-other.pdf");
    assert_eq!(h2.page, 12);
    assert_eq!(find_claim(&dir, "missing-claim").unwrap(), None);

    // Undo restores exact prior bytes step by step.
    c2.undo().unwrap();
    assert_eq!(text_of(&file).as_deref(), Some(expected1));
    c1.undo().unwrap();
    assert_eq!(text_of(&file).as_deref(), Some(start));
}
