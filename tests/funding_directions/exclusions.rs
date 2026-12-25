use super::*;

#[test]
fn fd13_a_cycle_of_three_groups_is_no_pair() {
    let dir = library(
        "cycle",
        &[
            ("aa", &group("children:\n  - bb | funds | when 2001 | DOCUMENTED | 1\n")),
            ("bb", &group("children:\n  - cc | funds | when 2002 | DOCUMENTED | 1\n")),
            ("cc", &group("children:\n  - aa | funds | when 2003 | DOCUMENTED | 1\n")),
        ],
    );
    for id in ["aa", "bb", "cc"] {
        let text = show(&dir, id);
        assert_eq!(section(&text), None, "{id}:\n{text}");
    }
}

/// South funds North (sourced, on South); North writes `line` back to South
/// under `key`. None of these lines is a recorded grant from North to South.
#[track_caller]
fn no_pair_with(name: &str, key: &str, line: &str, south_kind: &str) {
    let dir = library(name, &[("north", &group(&format!("{key}:\n  - {line}\n"))), ("south", &format!("kind: {south_kind}\nwhere: Atlanta\nsources:\n  - One\n  - Two\nchildren:\n  - north | funds | when 2009 | DISPUTED | 2\n"))]);
    for id in ["north", "south"] {
        let text = show(&dir, id);
        assert_eq!(section(&text), None, "{name}, {id}:\n{text}");
    }
}

#[test]
fn fd14_a_plain_link_back_is_no_funding() {
    no_pair_with("plain", "children", "south | DOCUMENTED | 1", "group");
}

#[test]
fn fd15_steers_alone_is_no_funding() {
    no_pair_with("steers-only", "children", "south | steers | when 2001 | DOCUMENTED | 1", "group");
}

#[test]
fn fd16_funds_on_a_jump_is_no_funding() {
    no_pair_with("jump", "jumps", "south | funds | when 2001 | DOCUMENTED | 1", "group");
}

#[test]
fn fd17_unsourced_funds_is_no_funding() {
    no_pair_with("unsourced", "children", "south | funds | when 2001 | DOCUMENTED", "group");
}

#[test]
fn fd18_funds_with_only_a_bad_source_number_is_no_funding() {
    no_pair_with("bad-source", "children", "south | funds | when 2001 | DOCUMENTED | 9", "group");
}

#[test]
fn fd19_funds_with_a_non_group_end_is_no_funding() {
    no_pair_with("wrong-kind", "children", "south | funds | when 2001 | DOCUMENTED | 1", "claim");
}

#[test]
fn fd20_funds_with_influence_or_a_stance_is_no_funding() {
    no_pair_with("influence", "children", "south | funds | influence | 1", "group");
    no_pair_with("stance", "children", "south | funds | for | 1", "group");
}

#[test]
fn an_incompatible_word_never_makes_a_reciprocal_grant() {
    for word in ["served", "authored", "crux", "against", "related", "worked-with", "taught"] {
        no_pair_with(word, "children", &format!("south | funds | {word} | 1"), "group");
    }
}

#[test]
fn contact_on_a_parent_line_does_not_hide_a_valid_grant_alongside_it() {
    let dir = library("mixed-contact", &[
        ("north", &group("children:\n  - south | funds | 1\nparents:\n  - south | funds | related | when 1999 | 1\n  - south | funds | when 2000 | 2\n")),
        ("south", &group("")),
    ]);
    for id in ["north", "south"] {
        let found = directions(&show(&dir, id));
        assert_eq!(found.get("south funds north"), Some(&lines(&["on north: source 2 · when 2000 · no label"])));
        assert_eq!(found.get("north funds south"), Some(&lines(&["on north: source 1 · no date · no label"])));
    }
}

#[test]
fn only_distinct_funding_evidence_is_listed() {
    let dir = library("repeated-record", &[
        ("north", &group("children:\n  - south | funds | 1\n  - south | funds | via book | 1\n  - south | funds | 1\n  - south | funds | steers | 1\n")),
        ("south", &group("children:\n  - north | funds | 2\n")),
    ]);
    for id in ["north", "south"] {
        let found = directions(&show(&dir, id));
        assert_eq!(found.get("north funds south"), Some(&lines(&[
            "on north: source 1 · no date · no label",
            "on north: source 1 · no date · no label · also steers",
        ])));
    }
}

#[test]
fn fd21_self_and_missing_pages_are_no_pairs() {
    let dir = library(
        "self-missing",
        &[("north", &group("children:\n  - north | funds | when 2001 | DOCUMENTED | 1\n  - ghost | funds | when 2002 | DOCUMENTED | 1\nparents:\n  - ghost | funds | when 2003 | DOCUMENTED | 2\n  - north | funds | when 2004 | DOCUMENTED | 2\n"))],
    );
    let text = show(&dir, "north");
    assert_eq!(section(&text), None, "{text}");
}

#[test]
fn fd22_a_bad_line_or_number_beside_a_valid_one_keeps_only_the_valid() {
    let dir = library(
        "bad-beside",
        &[("north", &group("children:\n  - south | funds | when 2001 | DOCUMENTED | 9\n  - south | funds | when 2002 | DOCUMENTED | 2, 7\n")), ("south", &group("children:\n  - north | funds | when 2009 | DISPUTED | 2\n"))],
    );
    let found = directions(&show(&dir, "north"));
    assert_eq!(found.get("north funds south"), Some(&lines(&["on north: source 2 · when 2002 · DOCUMENTED"])), "{found:?}");
}

#[test]
fn fd23_unrelated_lines_and_pages_stay_out() {
    let dir = library(
        "unrelated",
        &[
            ("north", &group("children:\n  - south | funds | when 2001 | DOCUMENTED | 1\n  - east | funds | when 2005 | DOCUMENTED | 2\n")),
            ("south", &group("children:\n  - north | funds | when 2009 | DISPUTED | 2\n  - east | steers | 1\n")),
            ("east", &group("children:\n  - west | funds | 1\n")),
            ("west", &group("children:\n  - east | funds | 2\n")),
        ],
    );
    let text = show(&dir, "north");
    let found = directions(&text);
    assert_eq!(found.keys().collect::<Vec<_>>(), ["north funds south", "south funds north"], "{text}");
    assert!(!section(&text).unwrap().concat().contains("east"), "{text}");
    // East funds West and back: its own pair, not North's or South's.
    assert_eq!(directions(&show(&dir, "east")).keys().collect::<Vec<_>>(), ["east funds west", "west funds east"]);
}
