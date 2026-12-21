use super::*;
use crate::testdir::TestDir;
use std::fs;

/// A library with these pages (id, text) and these files in `files/`.
pub(super) fn library(name: &str, pages: &[(&str, &str)], files: &[&str]) -> TestDir {
    let dir = TestDir::new(&format!("files-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, text) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    if !files.is_empty() {
        fs::create_dir_all(files_dir(&dir)).unwrap();
    }
    for file in files {
        fs::write(files_dir(&dir).join(file), "1234").unwrap();
    }
    dir
}

#[test]
fn a_name_is_flat_and_not_hidden() {
    for good in ["a.pdf", "Webb 2022.pdf", "x", "é.png", &"a".repeat(200)] {
        assert!(valid_name(good), "{good}");
    }
    for bad in ["", "a/b.png", "../x.pdf", "a\\b", ".hidden", "..", " a.pdf", &"a".repeat(201)] {
        assert!(!valid_name(bad), "{bad}");
    }
}

#[test]
fn list_holds_plain_files_by_name() {
    let dir = library("list", &[], &["b.pdf", "a.png", ".stfolder"]);
    fs::create_dir_all(files_dir(&dir).join("sub")).unwrap();
    let found = list(&dir);
    assert_eq!(found.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["a.png", "b.pdf"]);
    assert_eq!(found[0].size, 4);
    assert!(found[0].modified.is_some());
    assert!(list(&library("none", &[], &[])).is_empty(), "no folder, no files");
}

#[test]
fn uses_says_which_pages_name_each_file_once() {
    let dir = library(
        "uses",
        &[
            ("w", "---\ntitle: W\nkind: work\nfile: w.pdf\n---\nIts cover: ![[w.pdf]], ![[c.png]] and ![[c.png]] again.\n"),
            ("e", "---\ntitle: E\n---\n![[c.png]] and `![[not-this.png]]`.\n"),
        ],
        &["w.pdf", "c.png", "loose.mp4"],
    );
    let graph = crate::graph::load(&dir);
    let u = uses(&graph, &dir);
    let s = |id: &str, how: How| (id.to_string(), how);
    assert_eq!(u["w.pdf"], [s("w", How::File), s("w", How::Embed)]);
    assert_eq!(u["c.png"], [s("e", How::Embed), s("w", How::Embed)]);
    assert!(u["loose.mp4"].is_empty());
    assert!(!u.contains_key("not-this.png"));
    assert_eq!(u.len(), 3);
}

#[test]
fn set_file_writes_after_link_and_before_sources() {
    let text = "---\ntitle: W\nkind: work\nwhere: Leiden\nlink: https://example.org/w\nsources:\n  - The book (read: full)\n---\nThe work.\n";
    let dir = library("set", &[("w", text)], &[]);
    let graph = crate::graph::load(&dir);
    crate::write::set_file(&graph, "w", "w.pdf").unwrap();
    let path = dir.join("pages/w.md");
    let with = fs::read_to_string(&path).unwrap();
    assert_eq!(with, text.replace("sources:", "file: w.pdf\nsources:"));
    assert_eq!(crate::graph::load(&dir).get("w").unwrap().file, "w.pdf");
    let err = crate::write::set_file(&crate::graph::load(&dir), "w", "../x.pdf").unwrap_err();
    assert!(err.contains("isn't a file name"), "{err}");
    crate::write::set_file(&crate::graph::load(&dir), "w", "").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), text, "taken out, the page is as it was");
}

#[test]
fn a_name_is_cleaned_and_numbered() {
    assert_eq!(clean_name("a/b/report.pdf").as_deref(), Some("report.pdf"));
    assert_eq!(clean_name("..\\x.pdf").as_deref(), Some("x.pdf"));
    assert_eq!(clean_name(".hidden.png").as_deref(), Some("hidden.png"));
    assert_eq!(clean_name(" spaced.pdf ").as_deref(), Some("spaced.pdf"));
    assert_eq!(clean_name("..").as_deref(), None);
    assert_eq!(clean_name("a/").as_deref(), None);
    let long = format!("{}.pdf", "é".repeat(150));
    let cut = clean_name(&long).unwrap();
    assert!(cut.len() <= 200 && cut.ends_with(".pdf") && valid_name(&cut), "{cut}");
    assert_eq!(numbered("a.png", 1), "a.png");
    assert_eq!(numbered("a.png", 2), "a-2.png");
    assert_eq!(numbered("a.tar.gz", 3), "a.tar-3.gz");
    assert_eq!(numbered("README", 2), "README-2");
}

#[test]
fn a_rename_rewrites_only_the_lines_naming_the_file() {
    let page = "---\ntitle: T\nfile: a.pdf\nsources:\n  - file: a.pdf (not the field)\n---\n![[a.pdf]] and ![[ a.pdf ]], not ![[a.pdf.bak]] or `![[a.pdf]]`.\n\n```\n![[a.pdf]]\n```\n";
    let want = "---\ntitle: T\nfile: b.pdf\nsources:\n  - file: a.pdf (not the field)\n---\n![[b.pdf]] and ![[b.pdf]], not ![[a.pdf.bak]] or `![[a.pdf]]`.\n\n```\n![[a.pdf]]\n```\n";
    assert_eq!(crate::write::file_lines_renamed(page, "a.pdf", "b.pdf").as_deref(), Some(want));
    assert_eq!(crate::write::file_lines_renamed(page, "c.pdf", "b.pdf"), None);
    // CRLF line ends stay.
    let crlf = "---\r\ntitle: T\r\nfile: a.pdf\r\n---\r\nText.\r\n";
    assert_eq!(crate::write::file_lines_renamed(crlf, "a.pdf", "b.pdf").as_deref(), Some("---\r\ntitle: T\r\nfile: b.pdf\r\n---\r\nText.\r\n"));
}

#[test]
fn add_copies_numbers_and_knows_the_same_bytes() {
    let dir = library("add", &[], &[]);
    let src = TestDir::new("files-add-src");
    fs::write(src.join("r.pdf"), "one").unwrap();
    assert_eq!(add(&dir, &src.join("r.pdf")), Ok(Added::Copied("r.pdf".into())));
    assert_eq!(add(&dir, &src.join("r.pdf")), Ok(Added::AlreadyThere("r.pdf".into())));
    fs::write(src.join("r.pdf"), "two").unwrap();
    assert_eq!(add(&dir, &src.join("r.pdf")), Ok(Added::Copied("r-2.pdf".into())));
    assert_eq!(add(&dir, &src.join("r.pdf")), Ok(Added::AlreadyThere("r-2.pdf".into())));
    assert!(src.join("r.pdf").is_file(), "never moved");
    assert!(add(&dir, &src.join("none.pdf")).unwrap_err().contains("none.pdf"));
    assert!(add(&dir, &src).unwrap_err().contains("isn't a file"));
    assert_eq!(list(&dir).iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["r-2.pdf", "r.pdf"], "no part file left");
}

#[test]
fn trash_takes_only_unused_files_and_all_or_nothing() {
    let dir = library("trash", &[("w", "---\ntitle: W\nkind: work\nfile: used.pdf\n---\n")], &["used.pdf", "a.pdf", "b.pdf"]);
    let graph = crate::graph::load(&dir);
    let gone = std::cell::RefCell::new(Vec::new());
    let fake = |p: &Path| {
        gone.borrow_mut().push(p.to_path_buf());
        fs::remove_file(p).map_err(|e| e.to_string())
    };
    let err = trash_unused(&graph, &dir, &["a.pdf".into(), "used.pdf".into()], &fake).unwrap_err();
    assert!(err.contains("W (file)") && err.contains("take it out of the page first"), "{err}");
    assert!(gone.borrow().is_empty(), "nothing trashed when one is used");
    assert!(trash_unused(&graph, &dir, &["nope.pdf".into()], &fake).unwrap_err().contains("no file nope.pdf"));
    trash_unused(&graph, &dir, &["a.pdf".into(), "b.pdf".into()], &fake).unwrap();
    assert_eq!(*gone.borrow(), [files_dir(&dir).join("a.pdf"), files_dir(&dir).join("b.pdf")]);
    assert_eq!(list(&dir).iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["used.pdf"]);
}

/// Parent's review of 10.2a-2: a name given twice is trashed once, and a
/// trash that fails says which went, which didn't and why (every name is
/// on the list, so sync still takes it everywhere).
#[test]
fn a_failed_or_repeated_trash_says_what_went() {
    let dir = library("trash-fail", &[], &["a.pdf", "b.pdf"]);
    let graph = crate::graph::load(&dir);
    let calls = std::cell::RefCell::new(0);
    let fake = |p: &Path| {
        *calls.borrow_mut() += 1;
        if p.ends_with("b.pdf") { Err("the trash is full".to_string()) } else { fs::remove_file(p).map_err(|e| e.to_string()) }
    };
    let err = trash_unused(&graph, &dir, &["a.pdf".into(), "a.pdf".into(), "b.pdf".into()], &fake).unwrap_err();
    assert_eq!(*calls.borrow(), 2, "a.pdf once, b.pdf once");
    assert!(err.contains("Sent a.pdf to the trash") && err.contains("b.pdf") && err.contains("the trash is full") && err.contains("files-gone.txt"), "{err}");
    assert_eq!(gone_names(&dir), ["a.pdf", "b.pdf"]);
}

/// Parent's review of 10.2a-2: the list is rewritten only when a name is
/// really added or taken off, never just to tidy it.
#[test]
fn the_list_changes_only_when_a_name_does() {
    assert_eq!(reworked("b.pdf\na.pdf\n", &[], &["zzz.pdf"], ""), None, "nothing listed comes off");
    assert_eq!(reworked("b.pdf\na.pdf\n", &[], &[], ""), None);
    assert_eq!(reworked("b.pdf\n", &["b.pdf"], &[], "2026-12-11"), None, "already listed");
    assert_eq!(reworked("b.pdf\n", &["a.pdf"], &[], "2026-12-11").as_deref(), Some("a.pdf\t2026-12-11\nb.pdf\n"));
    assert_eq!(reworked("b.pdf\na.pdf\n", &[], &["b.pdf"], "").as_deref(), Some("a.pdf\n"));
}

#[test]
fn trash_lists_each_name_sorted_with_its_day_and_keeps_the_list_there() {
    let dir = library("trash-gone", &[], &["b.pdf", "a.pdf", "c.pdf"]);
    fs::write(dir.join("files-gone.txt"), "old.pdf\t2026-12-01\n").unwrap();
    let graph = crate::graph::load(&dir);
    let fake = |p: &Path| fs::remove_file(p).map_err(|e| e.to_string());
    // A refusal lists nothing.
    assert!(trash_unused(&graph, &dir, &["a.pdf".into(), "none.pdf".into()], &fake).is_err());
    assert_eq!(fs::read_to_string(dir.join("files-gone.txt")).unwrap(), "old.pdf\t2026-12-01\n");
    trash_unused(&graph, &dir, &["c.pdf".into(), "a.pdf".into()], &fake).unwrap();
    let text = fs::read_to_string(dir.join("files-gone.txt")).unwrap();
    assert!(text.ends_with('\n'), "{text:?}");
    let lines: Vec<(&str, &str)> = text.lines().map(|l| l.split_once('\t').unwrap()).collect();
    let names: Vec<&str> = lines.iter().map(|(n, _)| *n).collect();
    assert_eq!(names, ["a.pdf", "c.pdf", "old.pdf"], "sorted by name, the old line kept");
    assert_eq!(lines[2].1, "2026-12-01", "an old line keeps its day");
    assert_eq!(lines[0].1, crate::clock::local_date(crate::clock::wall()), "today, here");
}
