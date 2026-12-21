use super::*;

#[test]
fn year_in_takes_the_first_four_digits_in_a_row() {
    assert_eq!(year_in("1948/07//"), "1948");
    assert_eq!(year_in("March 1965"), "1965");
    assert_eq!(year_in("12345"), "");
    assert_eq!(year_in("vol 12, 2001"), "2001");
    assert_eq!(year_in(""), "");
}

#[test]
fn first_last_turns_a_comma_name_round() {
    assert_eq!(first_last("Shannon, Claude E."), "Claude E. Shannon");
    assert_eq!(first_last("King, Jr., Martin Luther"), "Martin Luther King Jr.");
    assert_eq!(first_last("A. M. Turing"), "A. M. Turing");
}

#[test]
fn a_doi_needs_ten_dot_four_digits_and_a_suffix() {
    assert_eq!(normalize_doi("DOI:10.1002/j.1538-7305.1948.tb01338.x").as_deref(), Some("10.1002/j.1538-7305.1948.tb01338.x"));
    assert_eq!(normalize_doi("10.12/abc"), None);
    assert_eq!(normalize_doi("10.1234/"), None);
    assert_eq!(normalize_doi("https://example.org/10.1234/x"), None);
}

#[test]
fn an_existing_file_of_another_name_is_read_by_what_is_in_it() {
    let dir = crate::testdir::TestDir::new("ingest-classify");
    let ris = dir.join("export.txt");
    std::fs::write(&ris, "TY  - JOUR\nTI  - X\nER  - \n").unwrap();
    assert_eq!(classify_target(ris.to_str().unwrap()), Ok(Target::RisFile(ris.clone())));
    let bib = dir.join("export.bibtex");
    std::fs::write(&bib, "@book{a, title = {X}}").unwrap();
    assert_eq!(classify_target(bib.to_str().unwrap()), Ok(Target::BibFile(bib.clone())));
}

/// 10.10a-2a case 3, the library half: `write_records` is one change whose
/// undo removes every page it wrote and puts `files-gone.txt` back; the
/// copied PDF stays. Records keep their own export folder (`base`).
#[test]
fn write_records_is_one_change_that_undo_takes_back() {
    let root = crate::testdir::TestDir::new("ingest-write-records");
    let (lib, src) = (root.join("lib"), root.join("src"));
    std::fs::create_dir_all(lib.join("pages")).unwrap();
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(lib.join("README.md"), "# Library\n").unwrap();
    std::fs::write(lib.join("pages/topic.md"), "---\ntitle: Topic\n---\nText.\n").unwrap();
    let gone_before = "scan.pdf\t2026-01-01\nother.pdf\t2026-01-02\n";
    std::fs::write(lib.join("files-gone.txt"), gone_before).unwrap();
    std::fs::write(src.join("scan.pdf"), "%PDF-1.4 scan").unwrap();
    let graph = crate::graph::load(&lib);
    let scanned = SourceRecord { title: "Scanned".into(), format: "paper".into(), year: "2001".into(), pdf_paths: vec!["scan.pdf".into()], base: Some(src.clone()), ..Default::default() };
    let plain = SourceRecord { title: "Plain".into(), format: "book".into(), year: "2002".into(), ..Default::default() };
    let again = SourceRecord { title: "plain!".into(), format: "book".into(), year: "2002".into(), ..Default::default() };

    let (report, change) = write_records(&lib, &graph, Some("topic"), vec![scanned, plain, again], false).unwrap();
    assert_eq!(report.created.len(), 2);
    assert_eq!(report.skipped.len(), 1, "a record earlier in the list counts as there");
    let change = change.expect("one change");
    assert_eq!(change.what, "Added 2 works");
    for entry in &report.created {
        let text = std::fs::read_to_string(lib.join(format!("pages/{}.md", entry.id))).unwrap();
        assert!(text.contains("parents:\n  - topic\n"), "{text}");
    }
    assert_eq!(std::fs::read_to_string(lib.join("files-gone.txt")).unwrap(), "other.pdf\t2026-01-02\n");
    // Merge review r1: the trash list's notes are the command line's words,
    // made from what was taken off it, never warnings a caller must filter.
    assert!(report.warnings.iter().all(|w| !w.contains("trash list") && !w.contains("files-gone.txt")), "{:?}", report.warnings);

    change.undo().unwrap();
    for entry in &report.created {
        assert!(!lib.join(format!("pages/{}.md", entry.id)).exists(), "{} is gone", entry.id);
    }
    assert_eq!(std::fs::read_to_string(lib.join("files-gone.txt")).unwrap(), gone_before, "files-gone.txt put back");
    assert!(lib.join("files/scan.pdf").is_file(), "the copied PDF stays");

    // Nothing new: no change. A wrong parent: an error.
    let (_, none) = write_records(&lib, &graph, Some("topic"), Vec::new(), false).unwrap();
    assert!(none.is_none());
    assert!(write_records(&lib, &graph, Some("nowhere"), Vec::new(), false).is_err());
}

/// 10.10a-2b: what the add box offers to look up (no check digit yet).
#[test]
fn lookup_target_reads_a_doi_or_an_isbn_shape() {
    let doi = Some(Target::Doi("10.1038/s41586-020-2649-2".into()));
    for raw in ["10.1038/s41586-020-2649-2", "doi:10.1038/s41586-020-2649-2", " https://doi.org/10.1038/s41586-020-2649-2 "] {
        assert_eq!(lookup_target(raw), doi, "{raw}");
    }
    let isbn = Some(Target::Isbn("9780262510875".into()));
    for raw in ["978-0-262-51087-5", "9780262510875", "isbn 9780262510875", "ISBN: 978 0 262 51087 5"] {
        assert_eq!(lookup_target(raw), isbn, "{raw}");
    }
    assert_eq!(lookup_target("9780262510876"), Some(Target::Isbn("9780262510876".into())), "a wrong check digit is still offered");
    assert_eq!(lookup_target("026251087x"), Some(Target::Isbn("026251087X".into())));
    for raw in ["1984", "Proceedings 2023", "10.12/x", "A plain title", "12345678901", "isbn", "x262510871"] {
        assert_eq!(lookup_target(raw), None, "{raw}");
    }
}

#[test]
fn a_doi_is_encoded_for_its_url() {
    assert_eq!(lookup::encode("10.1000/a<b>#c d"), "10.1000/a%3Cb%3E%23c%20d");
}
