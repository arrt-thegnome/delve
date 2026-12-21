use super::*;
use delve::testdir::TestDir;
use std::fs;

fn arguments(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| a.to_string()).collect()
}

fn parsed(list: &[&str]) -> Result<Options, String> {
    super::super::parse(&arguments(list))
}

/// A library whose `files/` holds the fixture as `f.pdf`.
fn library(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("cli-pdf-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::create_dir_all(dir.join("files")).unwrap();
    delve::pdf::fixture::write(&dir.join("files"), "f.pdf");
    dir
}

fn run_on(dir: &Path, list: &[&str]) -> Result<Vec<String>, String> {
    let mut o = parsed(list)?;
    o.dir = dir.to_path_buf();
    run_in(&o)
}

/// Case 9: the four forms parse; a bare `pdf`, `text` without a page and
/// `render` without OUT are refused.
#[test]
fn the_four_forms_parse_and_the_short_ones_are_refused() {
    // The words are kept, and `read` makes the options from them.
    let pdf = |list: &[&str]| read(&parsed(list).unwrap().words).unwrap();
    let o = parsed(&["pdf", "a.pdf", "--dir", "/lib"]).unwrap();
    assert_eq!((o.command.as_str(), o.group(), o.dir.as_path(), o.words.as_slice()), ("pdf", super::super::Command::Pdf, Path::new("/lib"), &["a.pdf".to_string()][..]));
    let p = pdf(&["pdf", "a.pdf"]);
    assert_eq!((p.file.as_str(), p.what), ("a.pdf", What::Info));
    let p = pdf(&["pdf", "a.pdf", "text", "--page", "2", "--to", "3"]);
    assert_eq!((p.what, p.page, p.to), (What::Text, Some(2), Some(3)));
    let list = ["pdf", "a.pdf", "find", "two words", "--limit", "5", "--json"];
    let p = pdf(&list);
    assert_eq!((p.what, p.words.as_str(), p.limit, p.json, parsed(&list).unwrap().json), (What::Find, "two words", 5, true, true));
    assert_eq!(pdf(&["pdf", "a.pdf", "find", "two"]).limit, 20, "the default limit");
    let p = pdf(&["pdf", "a.pdf", "render", "--page", "1", "--width", "800", "out.png"]);
    assert_eq!((p.what, p.page, p.width, p.out.as_deref()), (What::Render, Some(1), 800, Some(Path::new("out.png"))));
    assert_eq!(pdf(&["pdf", "a.pdf", "render", "--page", "1", "o.png"]).width, 1200, "the default width");
    for (list, says) in [
        (&["pdf"][..], "needs a file"),
        (&["pdf", "a.pdf", "text"][..], "--page"),
        (&["pdf", "a.pdf", "render", "--page", "1"][..], "OUT.png"),
        (&["pdf", "a.pdf", "find"][..], "words"),
        (&["pdf", "a.pdf", "fly"][..], "unknown"),
    ] {
        let err = parsed(list).err().unwrap();
        assert!(err.contains(says), "{list:?}: {err}");
    }
}

/// Cases 3 and 5 at the command line: pages and limits out of range or not
/// numbers are refused in words.
#[test]
fn pages_and_limits_are_checked() {
    for bad in ["0", "x", "-1"] {
        let err = parsed(&["pdf", "a.pdf", "text", "--page", bad]).err().unwrap();
        assert!(err.contains("--page") && err.contains("1 or more"), "{bad}: {err}");
    }
    for good in ["1", "500"] {
        assert!(parsed(&["pdf", "a.pdf", "find", "w", "--limit", good]).is_ok(), "{good}");
    }
    for bad in ["0", "501", "x"] {
        let err = parsed(&["pdf", "a.pdf", "find", "w", "--limit", bad]).err().unwrap();
        assert!(err.contains("--limit") && err.contains("1 to 500"), "{bad}: {err}");
    }
    let dir = library("pages");
    let err = run_on(&dir, &["pdf", "f.pdf", "text", "--page", "4"]).unwrap_err();
    assert!(err.contains("no page 4") && err.contains("1 to 3"), "{err}");
    let err = run_on(&dir, &["pdf", "f.pdf", "text", "--page", "3", "--to", "2"]).unwrap_err();
    assert!(err.contains("--to"), "{err}");
}

/// Case 7: FILE is a name in files/, or a path ending in .pdf; `..` and names
/// files/ doesn't hold are refused.
#[test]
fn a_file_is_a_name_in_files_or_a_pdf_path() {
    let dir = library("resolve");
    assert_eq!(resolve(&dir, "f.pdf").unwrap(), dir.join("files/f.pdf"));
    let err = resolve(&dir, "../x.pdf").unwrap_err();
    assert!(err.contains(".."), "{err}");
    let err = resolve(&dir, "nothere.pdf").unwrap_err();
    assert!(err.contains("nothere.pdf") && err.contains("files/"), "{err}");
    let outside = TestDir::new("cli-pdf-outside");
    let path = delve::pdf::fixture::write(&outside, "elsewhere.pdf");
    assert_eq!(resolve(&dir, &path.to_string_lossy()).unwrap(), path);
    let err = resolve(&dir, &outside.join("notes.txt").to_string_lossy()).unwrap_err();
    assert!(err.contains(".pdf"), "{err}");
    let lines = run_on(&dir, &["pdf", &path.to_string_lossy()]).unwrap();
    assert!(lines.iter().any(|l| l.contains("3 pages")), "{lines:?}");
}

/// Case 8: the Navigator (`DELVE_READ_ONLY`) may read a PDF, not render one.
#[test]
fn read_only_allows_info_text_and_find_but_not_render() {
    for list in [&["pdf", "a.pdf"][..], &["pdf", "a.pdf", "text", "--page", "1"], &["pdf", "a.pdf", "find", "w"]] {
        let o = parsed(list).unwrap();
        assert!(super::super::read_only_may(true, &o).is_ok(), "{list:?}");
    }
    let o = parsed(&["pdf", "a.pdf", "render", "--page", "1", "o.png"]).unwrap();
    let err = super::super::read_only_may(true, &o).unwrap_err();
    assert!(err.contains("render"), "{err}");
    assert!(super::super::read_only_may(false, &o).is_ok());
}

/// The four forms' lines on the fixture.
#[test]
fn the_forms_say_what_the_pdf_holds() {
    let dir = library("forms");
    let info = run_on(&dir, &["pdf", "f.pdf"]).unwrap().join("\n");
    for part in ["3 pages", delve::pdf::fixture::TITLE, "400 x 600 pt", "i to 2"] {
        assert!(info.contains(part), "{part:?} in {info}");
    }
    let text = run_on(&dir, &["pdf", "f.pdf", "text", "--page", "2", "--to", "3"]).unwrap().join("\n");
    assert!(text.contains("--- page 2 (p. 1) ---") && text.contains("--- page 3 (p. 2) ---") && text.contains("Lantern"), "{text}");
    let find = run_on(&dir, &["pdf", "f.pdf", "find", "harbour"]).unwrap();
    assert!(find[0].starts_with("page 2 (p. 1): ") && find[0].contains("harbour"), "{find:?}");
    assert!(find.last().unwrap().contains("1 hit"), "{find:?}");
    let json = run_on(&dir, &["pdf", "f.pdf", "find", "harbour", "--json"]).unwrap().join("\n");
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!((value["hits"][0]["page"].as_u64(), value["hits"][0]["label"].as_str(), value["total"].as_u64()), (Some(2), Some("1"), Some(1)), "{json}");
    assert!(value["hits"][0]["boxes"][0]["left"].is_number(), "{json}");
    let out = dir.join("p1.png");
    let lines = run_on(&dir, &["pdf", "f.pdf", "render", "--page", "1", "--width", "300", &out.to_string_lossy()]).unwrap();
    assert!(lines[0].contains("300 x 450"), "{lines:?}");
    let picture = image::open(&out).unwrap();
    assert_eq!((picture.width(), picture.height()), (300, 450));
}

/// Review round 1: info finds printed labels past an unlabelled first page
/// (a cover), naming the pages they run over; a PDF with none says none.
#[test]
fn info_finds_labels_past_an_unlabelled_cover() {
    let dir = library("labels");
    delve::pdf::fixture::write_odd(&dir.join("files"), "odd.pdf");
    let info = run_on(&dir, &["pdf", "odd.pdf"]).unwrap().join("\n");
    assert!(info.contains("printed page labels: 1 to 2 (pages 2 to 3)"), "{info}");
    let info = run_on(&dir, &["pdf", "f.pdf"]).unwrap().join("\n");
    assert!(info.contains("printed page labels: i to 2\n") || info.ends_with("printed page labels: i to 2"), "every page labelled: no page range: {info}");
}
