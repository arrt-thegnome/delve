use super::*;
use std::collections::BTreeMap;

#[test]
fn parses_valid_page_and_review_urls_and_roundtrips() {
    let p = DeepLink::parse_url("delve://page/macy_1946-notes").unwrap();
    assert_eq!(p, DeepLink::Page { id: "macy_1946-notes".into(), library: None });
    assert_eq!(p.to_url(), "delve://page/macy_1946-notes");
    assert_eq!(p.library(), None);

    let pl = DeepLink::parse_url("delve://page/claim-a?library=main_lib").unwrap();
    assert_eq!(pl, DeepLink::Page { id: "claim-a".into(), library: Some("main_lib".into()) });
    assert_eq!(pl.to_url(), "delve://page/claim-a?library=main_lib");
    assert_eq!(pl.library(), Some("main_lib"));

    let r = DeepLink::parse_url("delve://review").unwrap();
    assert_eq!(r, DeepLink::Review { pages: vec![], library: None });
    assert_eq!(r.to_url(), "delve://review");

    let rl = DeepLink::parse_url("delve://review?library=studio").unwrap();
    assert_eq!(rl, DeepLink::Review { pages: vec![], library: Some("studio".into()) });
    assert_eq!(rl.to_url(), "delve://review?library=studio");

    // Deduplicates repeated page IDs while preserving first-seen order.
    let rp = DeepLink::parse_url("delve://review?pages=claim-b,claim-a,claim-b,claim-c&library=main").unwrap();
    assert_eq!(
        rp,
        DeepLink::Review {
            pages: vec!["claim-b".into(), "claim-a".into(), "claim-c".into()],
            library: Some("main".into()),
        }
    );
    assert_eq!(rp.to_url(), "delve://review?pages=claim-b,claim-a,claim-c&library=main");

    // Query parameter order independence.
    let rp2 = DeepLink::parse_url("delve://review?library=main&pages=claim-a,claim-b").unwrap();
    assert_eq!(
        rp2,
        DeepLink::Review {
            pages: vec!["claim-a".into(), "claim-b".into()],
            library: Some("main".into()),
        }
    );

    // Exact boundary: 256 pages and 200-char IDs are accepted.
    let max_id = "a".repeat(MAX_ID_LEN);
    assert!(DeepLink::parse_url(&format!("delve://page/{max_id}")).is_ok());
    let max_pages = (0..MAX_REVIEW_PAGES).map(|i| format!("p{i}")).collect::<Vec<_>>().join(",");
    let parsed_max = DeepLink::parse_url(&format!("delve://review?pages={max_pages}")).unwrap();
    assert_eq!(
        match parsed_max {
            DeepLink::Review { pages, .. } => pages.len(),
            _ => 0,
        },
        MAX_REVIEW_PAGES
    );
}

#[test]
fn rejects_invalid_schemes_routes_params_ids_and_limits() {
    let over_id = "a".repeat(MAX_ID_LEN + 1);
    let over_id_url = format!("delve://page/{over_id}");
    let too_many_pages = (0..=MAX_REVIEW_PAGES).map(|i| format!("p{i}")).collect::<Vec<_>>().join(",");
    let too_many_url = format!("delve://review?pages={too_many_pages}");
    let too_many_dups = vec!["a"; MAX_REVIEW_PAGES + 1].join(",");
    let too_many_dups_url = format!("delve://review?pages={too_many_dups}");

    let bad_cases = [
        "",
        "http://page/macy",
        "https://example.com",
        "file:///etc/passwd",
        "DELVE://page/macy",
        "delve://",
        "delve://confirm/foo",
        "delve://exec/bar",
        "delve://page/",
        "delve://page/a/b",
        "delve://page/../etc",
        "delve://page/Macy",
        "delve://page/macy%20notes",
        "delve://page/macy;rm",
        "delve://page/macy notes",
        "delve://page/macy\n",
        "delve://page/macy\x00",
        "delve://page/macy#frag",
        "delve://page/macy?",
        "delve://page/macy?library=",
        "delve://page/macy?library=../bad",
        "delve://page/macy?library=BadUpper",
        "delve://page/macy?library=a&library=b",
        "delve://page/macy?unknown=1",
        "delve://page/macy?pages=a,b",
        "delve://review/extra",
        "delve://review?",
        "delve://review?pages=",
        "delve://review?pages=a,,b",
        "delve://review?pages=,a",
        "delve://review?pages=a,",
        "delve://review?pages=a&pages=b",
        "delve://review?pages=a,../etc",
        "delve://review?pages=a,Bad",
        "delve://review?bogus=1",
        "delve://review?bareparam",
        over_id_url.as_str(),
        too_many_url.as_str(),
        too_many_dups_url.as_str(),
    ];

    for bad in bad_cases {
        assert!(DeepLink::parse_url(bad).is_err(), "expected '{bad}' to be rejected");
    }
}

#[test]
fn validate_catches_unsafe_deserialized_links() {
    let bad_page: DeepLink = serde_json::from_str(r#"{"action":"page","id":"../etc"}"#).unwrap();
    assert!(bad_page.validate().is_err());

    let bad_lib: DeepLink = serde_json::from_str(r#"{"action":"page","id":"ok","library":"BAD!"}"#).unwrap();
    assert!(bad_lib.validate().is_err());

    let bad_rev: DeepLink = serde_json::from_str(r#"{"action":"review","pages":["ok","bad id"]}"#).unwrap();
    assert!(bad_rev.validate().is_err());

    let over_rev = DeepLink::Review {
        pages: (0..=MAX_REVIEW_PAGES).map(|i| format!("p{i}")).collect(),
        library: None,
    };
    assert!(over_rev.validate().is_err());

    let good: DeepLink = serde_json::from_str(r#"{"action":"review","pages":["claim-a"],"library":"main"}"#).unwrap();
    assert!(good.validate().is_ok());
}

#[test]
fn resolve_library_dir_handles_slugs_conflicts_and_fallbacks() {
    let mut libraries = BTreeMap::new();
    libraries.insert("main".into(), PathBuf::from("/libs/main"));
    libraries.insert("studio".into(), PathBuf::from("/libs/studio"));
    let cfg = Config {
        library_dir: Some(PathBuf::from("/libs/default")),
        libraries,
        ..Config::default()
    };

    assert_eq!(resolve_library_dir(Some("main"), None, &cfg).unwrap(), PathBuf::from("/libs/main"));
    assert_eq!(resolve_library_dir(Some("studio"), None, &cfg).unwrap(), PathBuf::from("/libs/studio"));
    assert_eq!(resolve_library_dir(None, Some(Path::new("/explicit")), &cfg).unwrap(), PathBuf::from("/explicit"));

    // Conflict: `--dir` + `?library=`
    let conflict = resolve_library_dir(Some("main"), Some(Path::new("/explicit")), &cfg).unwrap_err();
    assert!(conflict.contains("--dir"), "{conflict}");

    // Unknown slug lists configured slugs.
    let unknown = resolve_library_dir(Some("missing"), None, &cfg).unwrap_err();
    assert!(unknown.contains("missing") && unknown.contains("main") && unknown.contains("studio"), "{unknown}");

    // Unknown slug when `[libraries]` is empty.
    let empty_cfg = Config::default();
    let none = resolve_library_dir(Some("missing"), None, &empty_cfg).unwrap_err();
    assert!(none.contains("missing") && none.contains("[libraries]"), "{none}");

    // Invalid slug rejected.
    assert!(resolve_library_dir(Some("../bad"), None, &cfg).is_err());
}
