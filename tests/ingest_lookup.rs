//! `delve::ingest`'s DOI and ISBN lookups, with a fake `Fetcher` holding
//! recorded doi.org (CSL-JSON) and Open Library answers: no network.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use delve::graph::{self, What};
use delve::ingest::{self, classify_target, Fetcher, IngestOptions, Target};
use delve::testdir::TestDir;

const NUMPY_CSL: &str = r#"{
  "type": "article-journal",
  "title": "Array programming with NumPy",
  "author": [
    {"family": "Harris", "given": "Charles R."},
    {"family": "Millman", "given": "K. Jarrod"},
    {"literal": "The NumPy Team"}
  ],
  "issued": {"date-parts": [[2020, 9, 16]]},
  "container-title": "Nature",
  "publisher": "Springer Science and Business Media LLC",
  "DOI": "10.1038/s41586-020-2649-2",
  "URL": "https://doi.org/10.1038/s41586-020-2649-2",
  "abstract": "<jats:p>Array programming provides a <jats:italic>powerful</jats:italic> syntax.</jats:p>"
}"#;

const BOOK_CSL: &str = r#"{"type": "book", "title": ["Steps to an Ecology of Mind"], "author": [{"family": "Bateson", "given": "Gregory"}],
  "published-print": {"date-parts": [[1972]]}, "publisher": "Chandler", "ISBN": ["9780226039053"]}"#;

const OL_BOOK: &str = r#"{"title": "Cybernetics", "subtitle": "or Control and Communication in the Animal and the Machine",
  "publish_date": "March 1965", "publishers": ["MIT Press"], "authors": [{"key": "/authors/OL1A"}],
  "isbn_10": ["0262630060"]}"#;

const OL_AUTHOR: &str = r#"{"name": "Norbert Wiener", "key": "/authors/OL1A"}"#;

/// Answers from a table, keeping every URL asked and the Accept it sent.
struct Fake {
    answers: HashMap<String, String>,
    asked: RefCell<Vec<(String, String)>>,
}

impl Fake {
    fn new(answers: &[(&str, &str)]) -> Fake {
        Fake { answers: answers.iter().map(|(u, b)| (u.to_string(), b.to_string())).collect(), asked: RefCell::new(Vec::new()) }
    }
}

impl Fetcher for Fake {
    fn fetch_json(&self, url: &str, accept: &str) -> Result<String, String> {
        self.asked.borrow_mut().push((url.to_string(), accept.to_string()));
        self.answers.get(url).cloned().ok_or(format!("no answer for {url}"))
    }
}

fn library(name: &str) -> (TestDir, PathBuf) {
    let root = TestDir::new(&format!("ingest-lookup-{name}"));
    let lib = root.join("lib");
    fs::create_dir_all(lib.join("pages")).unwrap();
    fs::write(lib.join("README.md"), "# Library\n").unwrap();
    (root, lib)
}

#[test]
fn every_doi_form_is_read_as_the_bare_doi() {
    for raw in ["10.1038/s41586-020-2649-2", "doi:10.1038/s41586-020-2649-2", "https://doi.org/10.1038/s41586-020-2649-2", "http://dx.doi.org/10.1038/s41586-020-2649-2"] {
        assert_eq!(classify_target(raw), Ok(Target::Doi("10.1038/s41586-020-2649-2".into())), "{raw}");
    }
}

#[test]
fn a_doi_is_looked_up_as_csl_json_and_written_as_a_work() {
    let (_root, lib) = library("doi");
    let fake = Fake::new(&[("https://doi.org/10.1038/s41586-020-2649-2", NUMPY_CSL)]);
    let report = ingest::ingest_with(&lib, "doi:10.1038/s41586-020-2649-2", &IngestOptions::default(), &fake).unwrap();
    assert_eq!(*fake.asked.borrow(), [("https://doi.org/10.1038/s41586-020-2649-2".to_string(), "application/vnd.citationstyles.csl+json".to_string())]);
    assert_eq!(report.created.len(), 1);
    let graph = graph::load(&lib);
    let page = graph.get(&report.created[0].id).unwrap();
    assert_eq!(page.title, "Array programming with NumPy");
    assert_eq!(page.what, What::Work);
    let work = page.work.as_ref().unwrap();
    assert_eq!((work.format.as_str(), work.by.as_str(), work.link.as_str()), ("paper", "Charles R. Harris, K. Jarrod Millman, The NumPy Team", "https://doi.org/10.1038/s41586-020-2649-2"));
    assert_eq!(page.dates, "2020");
    assert!(page.body.contains("Published in: Nature"), "{}", page.body);
    assert!(page.body.contains("Array programming provides a powerful syntax."), "tags stripped: {}", page.body);

    // The same DOI again, in another form: skipped.
    let again = ingest::ingest_with(&lib, "https://doi.org/10.1038/S41586-020-2649-2", &IngestOptions::default(), &Fake::new(&[("https://doi.org/10.1038/S41586-020-2649-2", NUMPY_CSL)])).unwrap();
    assert!(again.created.is_empty());
    assert_eq!(again.skipped[0].id, report.created[0].id);
}

#[test]
fn a_csl_book_is_a_book_with_its_isbn_in_the_text() {
    let record = ingest::lookup::from_csl(BOOK_CSL).unwrap();
    assert_eq!((record.format.as_str(), record.year.as_str(), record.isbn.as_str(), record.venue.as_str()), ("book", "1972", "9780226039053", "Chandler"));
    assert_eq!(record.authors, ["Gregory Bateson"]);
}

#[test]
fn every_isbn_form_is_checked_and_read_as_digits() {
    for (raw, digits) in [("0-262-63006-0", "0262630060"), ("0262630060", "0262630060"), ("978-0-262-63006-1", "9780262630061"), ("isbn:9780262630061", "9780262630061"), ("080442957X", "080442957X")] {
        assert_eq!(classify_target(raw), Ok(Target::Isbn(digits.into())), "{raw}");
    }
    for bad in ["0262630061", "9780262630062", "02626300", "isbn:12345"] {
        let error = classify_target(bad).unwrap_err();
        assert!(error.contains("ISBN"), "{bad}: {error}");
    }
}

#[test]
fn an_isbn_is_looked_up_at_open_library_with_its_author() {
    let (_root, lib) = library("isbn");
    let fake = Fake::new(&[("https://openlibrary.org/isbn/9780262630061.json", OL_BOOK), ("https://openlibrary.org/authors/OL1A.json", OL_AUTHOR)]);
    let report = ingest::ingest_with(&lib, "978-0-262-63006-1", &IngestOptions::default(), &fake).unwrap();
    assert_eq!(fake.asked.borrow().len(), 2);
    let graph = graph::load(&lib);
    let page = graph.get(&report.created[0].id).unwrap();
    assert_eq!(page.title, "Cybernetics: or Control and Communication in the Animal and the Machine");
    let work = page.work.as_ref().unwrap();
    assert_eq!((work.format.as_str(), work.by.as_str(), work.link.as_str()), ("book", "Norbert Wiener", "https://openlibrary.org/isbn/9780262630061"));
    assert_eq!(page.dates, "1965");
    assert!(page.body.contains("ISBN: 9780262630061") && page.body.contains("Published by: MIT Press"), "{}", page.body);
}

#[test]
fn a_bad_isbn_and_local_are_refused_before_any_fetch() {
    let (_root, lib) = library("refuse");
    let fake = Fake::new(&[]);
    let error = ingest::ingest_with(&lib, "0-262-63006-1", &IngestOptions::default(), &fake).unwrap_err();
    assert!(error.contains("check digit"), "{error}");
    let local = IngestOptions { local_only: true, ..IngestOptions::default() };
    for target in ["10.1038/s41586-020-2649-2", "9780262630061"] {
        let error = ingest::ingest_with(&lib, target, &local, &fake).unwrap_err();
        assert!(error.contains("LOCAL"), "{target}: {error}");
    }
    assert!(fake.asked.borrow().is_empty());
    assert!(fs::read_dir(lib.join("pages")).unwrap().next().is_none(), "nothing written");
}

#[test]
fn a_missing_under_is_refused_before_any_fetch() {
    let (_root, lib) = library("under");
    let fake = Fake::new(&[]);
    let options = IngestOptions { under: Some("nope".into()), ..IngestOptions::default() };
    assert!(ingest::ingest_with(&lib, "10.1038/s41586-020-2649-2", &options, &fake).unwrap_err().contains("nope"));
    assert!(fake.asked.borrow().is_empty());
}

#[test]
fn bibtex_reads_braces_accents_strings_and_joins() {
    let text = r#"@string{ pub = {Some {Press}} }
@Article(key1,
  Title = {On {\v{S}}koda and G{\"o}del's {\'E}cole},
  Author = {M{\"u}ller, J{\"o}rg and {World Health Organization} and others},
  Year = 1999, Publisher = pub,
  note = "a " # pub # " note",
  file = {:C\:\\docs\\a.pdf:PDF;Notes:b.txt:text/plain}
)"#;
    let records = ingest::bibtex::parse(text);
    assert_eq!(records.len(), 1);
    let r = &records[0];
    assert_eq!(r.title, "On Škoda and Gödel's École");
    assert_eq!(r.authors, ["Jörg Müller", "World Health Organization", "et al."]);
    assert_eq!((r.year.as_str(), r.format.as_str()), ("1999", "paper"));
    assert_eq!(r.pdf_paths, ["C:\\docs\\a.pdf"]);
    assert_eq!(ingest::bibtex::latex_text("pp. 1--2 --- \\& 50\\% ~ok"), "pp. 1–2 — & 50% ok");
}

#[test]
fn ris_maps_each_type_and_takes_editors_when_no_author() {
    let text = "TY  - VIDEO\nTI  - A Film\nED  - Maker, Ann\nPY  - 2011\nER  -\nTY  - POD\nTI  - A Show\nER  -\nTY  - CHAP\nTI  - A Chapter\nER  -\nTY  - ELEC\nTI  - A Page\nUR  - https://example.org/p\nER  -\n";
    let records = ingest::ris::parse(text);
    let formats: Vec<&str> = records.iter().map(|r| r.format.as_str()).collect();
    assert_eq!(formats, ["video", "podcast", "book", "article"]);
    assert_eq!(records[0].authors, ["Ann Maker"]);
    assert_eq!(records[3].url, "https://example.org/p");
}

#[test]
fn a_bibtex_doi_keeps_its_dashes_and_tildes() {
    let records = ingest::bibtex::parse("@article{k, title = {T}, doi = {10.1000/a--b}}\n@article{l, title = {U}, doi = {10.1000/a~b\\_c}}");
    assert_eq!(records[0].doi, "10.1000/a--b");
    assert_eq!(records[1].doi, "10.1000/a~b_c");
}

#[test]
fn a_paren_entry_ends_at_its_own_paren_not_one_in_a_value() {
    let records = ingest::bibtex::parse("@book(k, title = \"Cybernetics (2nd ed.)\", note = {a (b) c}, author = {Wiener, Norbert}, year = 1961)\n@book{m, title = {Next}}");
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].title, "Cybernetics (2nd ed.)");
    assert_eq!((records[0].authors.clone(), records[0].year.as_str()), (vec!["Norbert Wiener".to_string()], "1961"));
    assert_eq!(records[1].title, "Next");

    // `{"}` is a quote mark inside a "..." value, not its end.
    let records = ingest::bibtex::parse("@article(k, title = \"A 6{\"} rule (approx)\", year = 2000)\n@book{m, title = {Next}}");
    assert_eq!(records.len(), 2);
    assert_eq!((records[0].year.as_str(), records[1].title.as_str()), ("2000", "Next"));
}

#[test]
fn a_ris_file_tag_is_a_pdf_and_not_part_of_the_last_value() {
    let records = ingest::ris::parse("TY  - JOUR\nTI  - T\nAB  - Some abstract.\nFILE  - paper.pdf\nER  - \n");
    assert_eq!(records[0].abstract_text, "Some abstract.");
    assert_eq!(records[0].pdf_paths, ["paper.pdf"]);
}

/// Every lookup answers what curl says for a 404.
struct NotFound;

impl Fetcher for NotFound {
    fn fetch_json(&self, _url: &str, _accept: &str) -> Result<String, String> {
        Err("couldn't fetch the URL: curl: (22) The requested URL returned error: 404".into())
    }
}

#[test]
fn an_unknown_doi_or_isbn_is_said_in_words() {
    let (_root, lib) = library("not-found");
    let e = ingest::ingest_with(&lib, "9780262510875", &IngestOptions::default(), &NotFound).unwrap_err();
    assert!(e.contains("Open Library has no book with the ISBN 9780262510875"), "{e}");
    let e = ingest::ingest_with(&lib, "10.1038/nope", &IngestOptions::default(), &NotFound).unwrap_err();
    assert!(e.contains("doi.org has no DOI 10.1038/nope"), "{e}");
}

#[test]
fn a_csl_webpage_is_an_article_and_its_abstract_heading_goes() {
    let record = ingest::lookup::from_csl(r#"{"type": "webpage", "title": "A page", "abstract": "<jats:title>Abstract</jats:title><jats:p>The text.</jats:p>"}"#).unwrap();
    assert_eq!(record.format, "article");
    assert_eq!(record.abstract_text, "The text.");
    for (abstract_json, kept) in [
        ("<jats:p>Abstract interpretation is a theory.</jats:p>", "Abstract interpretation is a theory."),
        ("Abstract interpretation is a theory.", "Abstract interpretation is a theory."),
        ("<title>Summary</title><p>Short.</p>", "Short."),
    ] {
        let record = ingest::lookup::from_csl(&serde_json::json!({"title": "T", "abstract": abstract_json}).to_string()).unwrap();
        assert_eq!(record.abstract_text, kept, "{abstract_json}");
    }
}

#[test]
fn a_csl_year_is_the_first_date_that_has_one() {
    for (csl, year) in [
        (r#"{"title": "T", "issued": {"raw": "forthcoming"}, "created": {"date-parts": [[2020]]}}"#, "2020"),
        (r#"{"title": "T", "issued": {"date-parts": [["2019"]]}}"#, "2019"),
        (r#"{"title": "T", "issued": {"date-parts": [[null]]}, "published-print": {"date-parts": [[2018, 3]]}}"#, "2018"),
    ] {
        assert_eq!(ingest::lookup::from_csl(csl).unwrap().year, year, "{csl}");
    }
}

#[test]
fn no_run_of_brackets_from_outside_becomes_a_page_link() {
    let (_root, lib) = library("brackets");
    let csl = r#"{"type": "article-journal", "title": "Brackets", "DOI": "10.1234/br", "abstract": "a [[x]] b [[[y]]] c [[[[z"}"#;
    let report = ingest::ingest_with(&lib, "10.1234/br", &IngestOptions::default(), &Fake::new(&[("https://doi.org/10.1234/br", csl)])).unwrap();
    let text = fs::read_to_string(lib.join("pages").join(format!("{}.md", report.created[0].id))).unwrap();
    assert!(!text.contains("[["), "{text}");
}
