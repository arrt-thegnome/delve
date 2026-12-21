//! `delve ingest FILE.bib|FILE.ris|DOI|ISBN`: citations into `kind: work`
//! pages, run on the real `delve` against throwaway libraries and the
//! made-up exports in `fixtures/ingest/`. The live DOI and ISBN lookups
//! are tested with a fake fetcher in `tests/ingest_lookup.rs`; here only
//! their refusals, which never reach the network.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use delve::graph::{self, Graph, LinkKind, Thought};
use delve::testdir::TestDir;

mod common;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/ingest").join(name)
}

/// A library (README, `pages/`, one page `cybernetics`) and, beside it,
/// `src/` holding the two exports and the PDFs they name (`paper.pdf`,
/// `heims.pdf`; `missing.pdf` is never there).
fn setup(name: &str) -> (TestDir, PathBuf, PathBuf) {
    let root = TestDir::new(&format!("ingest-{name}"));
    let lib = root.join("lib");
    let src = root.join("src");
    fs::create_dir_all(lib.join("pages")).unwrap();
    fs::create_dir_all(&src).unwrap();
    fs::write(lib.join("README.md"), "# Library\n").unwrap();
    fs::write(lib.join("pages/cybernetics.md"), "---\ntitle: Cybernetics\n---\nThe field.\n").unwrap();
    fs::copy(fixture("sample.bib"), src.join("sample.bib")).unwrap();
    fs::copy(fixture("sample.ris"), src.join("sample.ris")).unwrap();
    fs::write(src.join("paper.pdf"), "%PDF-1.4 paper").unwrap();
    fs::write(src.join("heims.pdf"), "%PDF-1.4 heims").unwrap();
    (root, lib, src)
}

/// `delve ARGS --dir LIB`, kept off the user's own setup, with `env` added.
fn delve_in(lib: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args).arg("--dir").arg(lib);
    common::isolate(&mut command);
    for (k, v) in env {
        command.env(k, v);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.output().unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn ok(o: &Output) {
    assert!(o.status.success(), "delve failed:\n{}{}", out(o), err(o));
}

/// Every file under `dir`, with its bytes.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else { continue };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.insert(path.strip_prefix(dir).unwrap().to_path_buf(), fs::read(&path).unwrap());
            }
        }
    }
    files
}

/// The one page with this title.
fn titled<'a>(graph: &'a Graph, title: &str) -> &'a Thought {
    let found: Vec<&Thought> = graph.thoughts.values().filter(|t| t.title == title).collect();
    assert_eq!(found.len(), 1, "pages titled {title:?}: {:?}", graph.thoughts.keys().collect::<Vec<_>>());
    found[0]
}

fn parents(graph: &Graph, id: &str) -> Vec<String> {
    graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.to == id).map(|l| l.from.clone()).collect()
}

/// (format, by, link) of a work page.
fn work(t: &Thought) -> (String, String, String) {
    let w = t.work.as_ref().unwrap_or_else(|| panic!("{} isn't a work", t.id));
    (w.format.clone(), w.by.clone(), w.link.clone())
}

/// `delve scan --json` on the library: (problems, warnings).
fn scan(lib: &Path) -> (Vec<String>, Vec<serde_json::Value>) {
    let o = delve_in(lib, &["scan", "--json"], &[]);
    let report: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("scan --json: {e}: {}{}", out(&o), err(&o)));
    let problems = report["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect();
    (problems, report["warnings"].as_array().unwrap().clone())
}

fn page_text(lib: &Path, id: &str) -> String {
    fs::read_to_string(lib.join("pages").join(format!("{id}.md"))).unwrap()
}

#[test]
fn bibtex_import_makes_clean_work_pages() {
    let (_root, lib, src) = setup("bib");
    let o = delve_in(&lib, &["ingest", src.join("sample.bib").to_str().unwrap()], &[]);
    ok(&o);
    let graph = graph::load(&lib);
    let home = graph.home_id().to_string();

    let numpy = titled(&graph, "Array programming with NumPy");
    assert_eq!(numpy.what, graph::What::Work);
    assert_eq!(
        work(numpy),
        ("paper".into(), "Charles R. Harris, K. Jarrod Millman, Stéfan J. van der Walt".into(), "https://doi.org/10.1038/s41586-020-2649-2".into())
    );
    assert_eq!(numpy.dates, "2020");
    assert!(numpy.body.contains("Nature"), "venue in the body: {}", numpy.body);
    assert!(numpy.body.contains("compact and expressive syntax & more"), "abstract in the body: {}", numpy.body);
    assert_eq!(parents(&graph, &numpy.id), [home]);

    let heims = titled(&graph, "The Cybernetics Group: The Macy Conferences");
    assert_eq!(work(heims), ("book".into(), "Steve J. Heims".into(), "https://example.org/heims".into()));
    assert_eq!(heims.dates, "1991");
    assert!(heims.body.contains("MIT Press"), "publisher from @string: {}", heims.body);
    assert!(heims.body.contains("0-262-08200-4") || heims.body.contains("0262082004"), "ISBN in the body: {}", heims.body);

    let schon = titled(&graph, "Learning Machines");
    assert_eq!(work(schon), ("paper".into(), "Donald Schön, Alan M. Turing".into(), String::new()));
    assert_eq!(schon.dates, "1950");
    assert!(schon.body.contains("Proceedings of the Imitation Game"), "{}", schon.body);
    assert!(!page_text(&lib, &schon.id).contains("link:"), "no link line without a DOI or URL");

    let (problems, _) = scan(&lib);
    assert!(problems.is_empty(), "scan problems: {problems:?}");
}

#[test]
fn ris_import_makes_clean_work_pages_and_reads_crlf_and_a_bom() {
    let (_root, lib, src) = setup("ris");
    // The same records with Windows line ends and a byte-order mark.
    let text = fs::read_to_string(src.join("sample.ris")).unwrap();
    fs::write(src.join("crlf.ris"), format!("\u{feff}{}", text.replace('\n', "\r\n"))).unwrap();
    let o = delve_in(&lib, &["ingest", src.join("crlf.ris").to_str().unwrap()], &[]);
    ok(&o);
    let graph = graph::load(&lib);

    let shannon = titled(&graph, "A Mathematical Theory of Communication");
    assert_eq!(work(shannon), ("paper".into(), "Claude E. Shannon".into(), "https://doi.org/10.1002/j.1538-7305.1948.tb01338.x".into()));
    assert_eq!(shannon.dates, "1948");
    assert!(shannon.body.contains("Bell System Technical Journal"), "{}", shannon.body);
    assert!(shannon.body.contains("reproducing at one point"), "a continuation line joins the abstract: {}", shannon.body);

    let bateson = titled(&graph, "Steps to an Ecology of Mind");
    assert_eq!(work(bateson), ("book".into(), "Gregory Bateson".into(), "https://example.org/steps".into()));
    assert_eq!(bateson.dates, "1972");
    assert!(bateson.body.contains("Chandler Publishing") && bateson.body.contains("978-0-226-03905-3"), "{}", bateson.body);

    let turing = titled(&graph, "Computing Machinery and Intelligence");
    assert_eq!(work(turing), ("paper".into(), "A. M. Turing".into(), String::new()));
    assert_eq!(turing.dates, "1950");

    let (problems, _) = scan(&lib);
    assert!(problems.is_empty(), "scan problems: {problems:?}");
}

#[test]
fn a_named_pdf_is_copied_into_files_and_a_missing_one_is_a_warning() {
    let (_root, lib, src) = setup("pdf");
    let before = snapshot(&src);
    let o = delve_in(&lib, &["ingest", src.join("sample.bib").to_str().unwrap(), "--json"], &[]);
    ok(&o);
    assert_eq!(snapshot(&src), before, "the originals stay as they were");
    let graph = graph::load(&lib);
    let numpy = titled(&graph, "Array programming with NumPy");
    assert_eq!(numpy.file, "paper.pdf", "Zotero's desc:path:mime form");
    assert_eq!(fs::read(lib.join("files/paper.pdf")).unwrap(), b"%PDF-1.4 paper");
    let heims = titled(&graph, "The Cybernetics Group: The Macy Conferences");
    assert_eq!(heims.file, "heims.pdf", "a plain path");
    let schon = titled(&graph, "Learning Machines");
    assert_eq!(schon.file, "");
    assert!(!page_text(&lib, &schon.id).contains("file:"), "no broken file: line");
    let report: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    let warnings = report["warnings"].as_array().unwrap();
    assert!(warnings.iter().any(|w| w.as_str().unwrap().contains("missing.pdf")), "{warnings:?}");

    // RIS: an absolute L1 path, outside the export's folder.
    let elsewhere = src.join("far");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("far.pdf"), "%PDF-1.4 far").unwrap();
    let ris = format!("TY  - BOOK\nTI  - A Far Book\nAU  - Away, Al\nPY  - 2001\nL1  - file://{}\nER  - \n", elsewhere.join("far.pdf").display());
    fs::write(src.join("far.ris"), ris).unwrap();
    ok(&delve_in(&lib, &["ingest", src.join("far.ris").to_str().unwrap()], &[]));
    let graph = graph::load(&lib);
    assert_eq!(titled(&graph, "A Far Book").file, "far.pdf");
    assert!(lib.join("files/far.pdf").is_file());
    assert!(elsewhere.join("far.pdf").is_file(), "copied, never moved");
    let (problems, _) = scan(&lib);
    assert!(problems.is_empty(), "scan problems: {problems:?}");
}

#[test]
fn a_second_run_and_matching_pages_are_skipped_never_overwritten() {
    let (_root, lib, src) = setup("dupes");
    // An existing work with the NumPy DOI, written another way, and one
    // with Bateson's title (other case, a full stop) and year.
    fs::write(lib.join("pages/numpy.md"), "---\ntitle: NumPy paper\nkind: work\nformat: paper\nlink: http://dx.doi.org/10.1038/S41586-020-2649-2\n---\nMine.\n").unwrap();
    fs::write(lib.join("pages/steps.md"), "---\ntitle: Steps to an ecology of mind.\nkind: work\nwhen: 1972\nformat: book\n---\nMine too.\n").unwrap();
    let o = delve_in(&lib, &["ingest", src.join("sample.ris").to_str().unwrap(), "--json"], &[]);
    ok(&o);
    let report: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    let skipped: Vec<&str> = report["skipped"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(skipped, ["steps"], "{report}");
    assert_eq!(report["created"].as_array().unwrap().len(), 2, "{report}");

    let o = delve_in(&lib, &["ingest", src.join("sample.bib").to_str().unwrap(), "--json"], &[]);
    ok(&o);
    let report: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    let skipped: Vec<&str> = report["skipped"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(skipped, ["numpy"], "{report}");

    // Both again: everything is there now.
    let before = snapshot(&lib);
    for file in ["sample.bib", "sample.ris"] {
        let o = delve_in(&lib, &["ingest", src.join(file).to_str().unwrap(), "--json"], &[]);
        ok(&o);
        let report: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
        assert_eq!(report["created"].as_array().unwrap().len(), 0, "{file}: {report}");
        assert_eq!(report["skipped"].as_array().unwrap().len(), 3, "{file}: {report}");
    }
    assert_eq!(snapshot(&lib), before, "nothing rewritten");
    assert_eq!(fs::read_to_string(lib.join("pages/numpy.md")).unwrap().lines().last(), Some("Mine."));
}

#[test]
fn under_places_every_page_and_a_missing_parent_writes_nothing() {
    let (_root, lib, src) = setup("under");
    ok(&delve_in(&lib, &["ingest", src.join("sample.ris").to_str().unwrap(), "--under", "cybernetics"], &[]));
    let graph = graph::load(&lib);
    for title in ["A Mathematical Theory of Communication", "Steps to an Ecology of Mind", "Computing Machinery and Intelligence"] {
        assert_eq!(parents(&graph, &titled(&graph, title).id), ["cybernetics"], "{title}");
    }
    assert!(lib.join("files/paper.pdf").is_file());

    let (_root2, lib2, src2) = setup("under-missing");
    let before = snapshot(&lib2);
    let o = delve_in(&lib2, &["ingest", src2.join("sample.bib").to_str().unwrap(), "--under", "nope"], &[]);
    assert!(!o.status.success(), "{}", out(&o));
    assert!(err(&o).contains("nope"), "{}", err(&o));
    assert_eq!(snapshot(&lib2), before, "no page and no PDF");
}

#[test]
fn dry_run_says_what_it_would_do_and_writes_nothing() {
    let (_root, lib, src) = setup("dry");
    let before = snapshot(&lib);
    let o = delve_in(&lib, &["ingest", src.join("sample.bib").to_str().unwrap(), "--dry-run"], &[]);
    ok(&o);
    assert_eq!(snapshot(&lib), before);
    assert!(!lib.join("files").exists());
    let said = out(&o);
    for title in ["Array programming with NumPy", "The Cybernetics Group: The Macy Conferences", "Learning Machines"] {
        assert!(said.contains(title), "{title} in: {said}");
    }
}

#[test]
fn json_reports_created_skipped_and_warnings() {
    let (_root, lib, src) = setup("json");
    let o = delve_in(&lib, &["ingest", src.join("sample.bib").to_str().unwrap(), "--json"], &[]);
    ok(&o);
    let report: serde_json::Value = serde_json::from_str(&out(&o)).unwrap_or_else(|e| panic!("{e}: {}", out(&o)));
    let created = report["created"].as_array().unwrap();
    assert_eq!(created.len(), 3);
    let graph = graph::load(&lib);
    for page in created {
        let id = page["id"].as_str().unwrap();
        let t = graph.get(id).unwrap_or_else(|| panic!("no page {id}"));
        assert_eq!(page["title"].as_str().unwrap(), t.title);
    }
    let numpy = created.iter().find(|p| p["title"] == "Array programming with NumPy").unwrap();
    assert_eq!(numpy["file"], "paper.pdf");
    assert!(report["skipped"].as_array().unwrap().is_empty());
    assert!(report["warnings"].is_array());
}

#[test]
fn local_refuses_lookups_without_curl_but_files_still_import() {
    let (root, lib, src) = setup("local");
    // A `curl` that leaves a mark if anything runs it.
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let mark = root.join("curl-ran");
    delve::testdir::script(&bin, "curl", &format!("#!/bin/sh\ntouch '{}'\nexit 1\n", mark.display()));
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let before = snapshot(&lib);
    for target in ["10.1038/s41586-020-2649-2", "9780262630061"] {
        let o = delve_in(&lib, &["ingest", target], &[("DELVE_LOCAL", "1"), ("PATH", &path)]);
        assert!(!o.status.success(), "{target}: {}", out(&o));
        assert!(err(&o).contains("LOCAL"), "{target}: {}", err(&o));
    }
    assert!(!mark.exists(), "curl never ran");
    assert_eq!(snapshot(&lib), before);
    ok(&delve_in(&lib, &["ingest", src.join("sample.bib").to_str().unwrap()], &[("DELVE_LOCAL", "1"), ("PATH", &path)]));
    assert!(!mark.exists());
    assert_eq!(graph::load(&lib).thoughts.values().filter(|t| t.work.is_some()).count(), 3);
}

#[test]
fn agents_and_the_navigator_cannot_ingest() {
    let (_root, lib, src) = setup("walls");
    let before = snapshot(&lib);
    let bib = src.join("sample.bib");
    let lib_str = lib.to_str().unwrap().to_string();
    // No --dir, as an agent runs it, so the wall that stops it is ingest's own.
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(["ingest", bib.to_str().unwrap()]);
    common::isolate(&mut command);
    command.env("DELVE_DIR", &lib_str).env("DELVE_AGENT", &lib_str).stdin(Stdio::null());
    let o = command.output().unwrap();
    assert!(!o.status.success());
    assert!(err(&o).contains("agents can't use 'ingest'"), "{}", err(&o));
    let o = delve_in(&lib, &["ingest", bib.to_str().unwrap()], &[("DELVE_READ_ONLY", "1")]);
    assert!(!o.status.success());
    assert!(err(&o).contains("Navigator"), "{}", err(&o));
    assert_eq!(snapshot(&lib), before);
}

#[test]
fn bad_input_fails_in_words_and_writes_nothing() {
    let (_root, lib, src) = setup("bad");
    fs::write(src.join("empty.bib"), "").unwrap();
    fs::write(src.join("junk.bib"), "this is not bibtex at all\n").unwrap();
    fs::write(src.join("junk.ris"), "nothing tagged here\n").unwrap();
    let before = snapshot(&lib);
    let cases: [(String, &str); 6] = [
        (src.join("empty.bib").display().to_string(), "no entries"),
        (src.join("junk.bib").display().to_string(), "no entries"),
        (src.join("junk.ris").display().to_string(), "no records"),
        (src.join("nope.bib").display().to_string(), "no file"),
        ("hello world".into(), "DOI"),
        ("0262630061".into(), "ISBN"),
    ];
    for (target, says) in &cases {
        let o = delve_in(&lib, &["ingest", target], &[]);
        assert!(!o.status.success(), "{target}: {}", out(&o));
        assert!(err(&o).contains(says), "{target}: wanted {says:?} in {}", err(&o));
    }
    let o = delve_in(&lib, &["ingest"], &[]);
    assert!(!o.status.success());
    assert_eq!(snapshot(&lib), before);
}

/// `delve ARGS --dir LIB`, killed and failed if it runs past 30 s.
fn delve_within(lib: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args).arg("--dir").arg(lib);
    common::isolate(&mut command);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    let start = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > std::time::Duration::from_secs(30) {
            child.kill().unwrap();
            panic!("delve {args:?} ran past 30 s");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn dry_run_names_a_skipped_duplicate_and_two_titles_that_slug_alike() {
    let (_root, lib, src) = setup("dry-alike");
    fs::write(lib.join("pages/old-work.md"), "---\ntitle: Old Work\nkind: work\nwhen: 1950\nformat: book\n---\nHad.\n").unwrap();
    // Alike for far past the ~60 bytes an id keeps, and not duplicates (other years).
    let bib = src.join("alike.bib");
    fs::write(
        &bib,
        "@book{a, title = {Proceedings of the Annual Meeting of the Cognitive Science Society, Volume 41}, year = 2019}\n\
         @book{b, title = {Proceedings of the Annual Meeting of the Cognitive Science Society, Volume 42}, year = 2020}\n\
         @book{c, title = {Old Work}, year = 1950}\n",
    )
    .unwrap();
    let before = snapshot(&lib);
    let o = delve_within(&lib, &["ingest", bib.to_str().unwrap(), "--dry-run"]);
    ok(&o);
    assert_eq!(snapshot(&lib), before);
    let said = out(&o);
    assert!(said.contains("Skipped \"Old Work\": already in the library as old-work"), "{said}");
    let ids: Vec<&str> = said.lines().filter_map(|l| l.strip_prefix("Would make ")).filter_map(|l| l.split(':').next()).filter(|id| !id.contains(' ')).collect();
    assert_eq!(ids.len(), 2, "{said}");
    assert_ne!(ids[0], ids[1], "{said}");

    // A real run makes the same ids.
    let o = delve_within(&lib, &["ingest", bib.to_str().unwrap()]);
    ok(&o);
    let graph = graph::load(&lib);
    for id in &ids {
        assert!(graph.get(id).is_some(), "{id} in {}", out(&o));
    }

    // Its slug already a page: the dry run names the ids the real run makes.
    let (_root2, lib2, src2) = setup("dry-alike-taken");
    fs::write(lib2.join("pages/foo.md"), "---\ntitle: Foo\n---\nHad.\n").unwrap();
    let bib = src2.join("foo.bib");
    fs::write(&bib, "@book{a, title = {Foo}, year = 2001}\n@book{b, title = {Foo}, year = 2002}\n@book{c, title = {Foo}, year = 2003}\n").unwrap();
    let made = |o: &Output| -> Vec<String> { out(o).lines().filter_map(|l| l.split_once(": \"")).map(|(head, _)| head.rsplit(' ').next().unwrap().to_string()).collect() };
    let dry = made(&delve_within(&lib2, &["ingest", bib.to_str().unwrap(), "--dry-run"]));
    let real = made(&delve_within(&lib2, &["ingest", bib.to_str().unwrap()]));
    assert_eq!(dry, ["foo-2", "foo-3", "foo-4"]);
    assert_eq!(real, dry);
}

#[test]
fn a_pdf_on_the_trash_list_comes_off_it_and_the_report_says_to_commit() {
    let (_root, lib, src) = setup("gone");
    fs::write(lib.join("files-gone.txt"), "other.pdf\t2026-01-01\npaper.pdf\t2026-01-02\n").unwrap();
    let o = delve_in(&lib, &["ingest", src.join("sample.bib").to_str().unwrap()], &[]);
    ok(&o);
    assert!(lib.join("files/paper.pdf").is_file());
    assert_eq!(fs::read_to_string(lib.join("files-gone.txt")).unwrap(), "other.pdf\t2026-01-01\n");
    let said = out(&o);
    assert!(said.contains("Took paper.pdf off the trash list"), "{said}");
    assert!(said.contains("files-gone.txt changed: commit it with git"), "{said}");

    // Nothing on the list: no word about it.
    let (_root2, lib2, src2) = setup("gone-none");
    let o = delve_in(&lib2, &["ingest", src2.join("sample.bib").to_str().unwrap()], &[]);
    ok(&o);
    assert!(!out(&o).contains("trash list"), "{}", out(&o));
}
