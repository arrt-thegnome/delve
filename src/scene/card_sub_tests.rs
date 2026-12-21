use std::collections::BTreeMap;

use super::*;
use crate::graph::{Question, Thought};

fn thought(kind: Kind, what: What, long: bool, question: Option<Question>) -> Thought {
    Thought {
        id: "p".into(),
        title: "Page".into(),
        kind,
        label: Label::None,
        question,
        proposed: false,
        dates: String::new(),
        body: String::new(),
        sources: Vec::new(),
        path: None,
        what,
        long,
        list: false,
        home: false,
        on_lists: Vec::new(),
        label_by_agent: false,
        label_model: None,
        model: None,
        subjects: Vec::new(),
        own_subjects: Vec::new(),
        place: String::new(),
        file: String::new(),
        work: None,
        merge: None,
        stray_fine: false,
        first_subject: None,
        stops: String::new(),
        settles: String::new(),
        custom_kind: None,
        extra_fields: BTreeMap::new(),
    }
}

fn neighbour(label: Label, label_by_agent: bool, stance: Stance) -> Neighbour {
    Neighbour { label, label_by_agent, stance, ..Neighbour::new("p") }
}

#[test]
fn shows_no_label_is_true_only_for_short_claims() {
    assert!(shows_no_label(&thought(Kind::Thought, What::Claim, false, None)));
    assert!(!shows_no_label(&thought(Kind::Thought, What::Claim, true, None)), "long claim is a long note");
    assert!(!shows_no_label(&thought(Kind::Thought, What::Claim, false, Some(Question::Open))));
    for what in [What::Thing, What::Question, What::Hunch, What::Position, What::Work, What::Group] {
        assert!(!shows_no_label(&thought(Kind::Thought, what, false, None)), "{what:?} must not show no label");
    }
    for kind in [Kind::Topic, Kind::Note, Kind::Root] {
        assert!(!shows_no_label(&thought(kind, What::Claim, false, None)), "{kind:?} must not show no label");
    }
}

#[test]
fn non_claim_cards_hide_no_label_show_stance_or_default_child_count() {
    let raw = vec!["NO LABEL".to_string()];
    let non_claims = [
        thought(Kind::Thought, What::Thing, false, None),
        thought(Kind::Thought, What::Question, false, Some(Question::Open)),
        thought(Kind::Thought, What::Hunch, false, None),
        thought(Kind::Thought, What::Position, false, None),
        thought(Kind::Thought, What::Work, false, None),
        thought(Kind::Thought, What::Group, false, None),
        thought(Kind::Topic, What::Thing, false, None),
        thought(Kind::Note, What::Thing, true, None),
        thought(Kind::Thought, What::Claim, true, None),
        thought(Kind::Root, What::Thing, false, None),
    ];

    for page in &non_claims {
        // Stance present: emits stance alone, no "NO LABEL".
        let for_n = neighbour(Label::None, false, Stance::For);
        let (st, w, neutral) = card_sub_words(page, &for_n, &raw, Mini { children: 5, ..Mini::default() }, false);
        assert_eq!((st, w, neutral), (None, vec!["FOR".to_string()], true));

        let ag_n = neighbour(Label::None, false, Stance::Against);
        let (st, w, neutral) = card_sub_words(page, &ag_n, &raw, Mini { children: 5, ..Mini::default() }, true);
        assert_eq!((st, w, neutral), (None, vec!["AGAINST".to_string()], true));

        // No stance, Default look (!has_legs): child count when > 0, else empty.
        let plain = neighbour(Label::None, false, Stance::None);
        assert_eq!(
            card_sub_words(page, &plain, &raw, Mini { children: 1, ..Mini::default() }, false),
            (None, vec!["1 CHILD".to_string()], true)
        );
        assert_eq!(
            card_sub_words(page, &plain, &raw, Mini { children: 12, ..Mini::default() }, false),
            (None, vec!["12 CHILDREN".to_string()], true)
        );
        assert_eq!(
            card_sub_words(page, &plain, &raw, Mini::default(), false),
            (None, Vec::new(), true)
        );

        // No stance, Silicon rig (has_legs): always empty (legs show child counts).
        assert_eq!(
            card_sub_words(page, &plain, &raw, Mini { children: 12, ..Mini::default() }, true),
            (None, Vec::new(), true)
        );
    }
}

/// 7.6a test 10: a crux child's card words are CRUX, in either look and
/// whatever its child count; a no-stance child beside it still shows none.
#[test]
fn a_crux_card_says_crux() {
    let question = thought(Kind::Thought, What::Question, false, Some(Question::Open));
    let raw = vec!["NO LABEL".to_string()];
    let crux = Neighbour { crux: true, ..neighbour(Label::None, false, Stance::None) };
    for (mini, legs) in [(Mini::default(), false), (Mini { children: 3, ..Mini::default() }, false), (Mini { children: 3, ..Mini::default() }, true)] {
        assert_eq!(card_sub_words(&question, &crux, &raw, mini, legs), (None, vec!["CRUX".to_string()], true));
    }
    let plain = neighbour(Label::None, false, Stance::None);
    assert_eq!(card_sub_words(&question, &plain, &raw, Mini::default(), true), (None, Vec::new(), true));
}

#[test]
fn unlabelled_claims_and_all_labelled_cards_keep_existing_wording() {
    let claim = thought(Kind::Thought, What::Claim, false, None);
    let thing = thought(Kind::Thought, What::Thing, false, None);
    let raw_none = vec!["NO LABEL".to_string()];

    // Unlabelled claim keeps NO LABEL (with stance prefix if present).
    let n_claim = neighbour(Label::None, false, Stance::For);
    assert_eq!(
        card_sub_words(&claim, &n_claim, &raw_none, Mini { children: 4, ..Mini::default() }, false),
        (Some("FOR · ".to_string()), raw_none.clone(), false)
    );
    let n_claim_plain = neighbour(Label::None, false, Stance::None);
    assert_eq!(
        card_sub_words(&claim, &n_claim_plain, &raw_none, Mini::default(), true),
        (None, raw_none, false)
    );

    // Labelled cards (claim and non-claim, user and agent) say the label is
    // the link's (find e, learning curve 1): every word that may be drawn.
    let doc_words = vec!["DOCUMENTED · 2 SOURCES".to_string(), "DOCUMENTED".to_string()];
    for page in [&claim, &thing] {
        for (label, by_agent, words) in [
            (Label::Documented, false, doc_words.clone()),
            (Label::Disputed, false, vec!["DISPUTED".to_string()]),
            (Label::False, false, vec!["FALSE".to_string()]),
            (Label::Disputed, true, vec!["AGENT SAYS DISPUTED".to_string()]),
        ] {
            let n = neighbour(label, by_agent, Stance::Against);
            let linked: Vec<String> = words.iter().map(|w| format!("LINK · {w}")).chain(words.last().cloned()).collect();
            assert_eq!(
                card_sub_words(page, &n, &words, Mini { children: 3, ..Mini::default() }, false),
                (Some("AGAINST · ".to_string()), linked, false)
            );
        }
    }
}

/// Find e: the card's label words, from the real `trace_of`, all say
/// "link", down to the shortest one a small card falls back to; an
/// unlabelled claim's NO LABEL doesn't (there's no link label to own).
#[test]
fn every_labelled_cards_words_say_the_label_is_the_links() {
    let claim = thought(Kind::Thought, What::Claim, false, None);
    for (label, by_agent) in [(Label::Documented, false), (Label::Disputed, false), (Label::False, false), (Label::Documented, true), (Label::Disputed, true)] {
        let n = Neighbour { sources: 2, ..neighbour(label, by_agent, Stance::None) };
        let (_, words) = crate::scene::draw::trace_of(&n);
        let (_, said, _) = card_sub_words(&claim, &n, &words, Mini::default(), false);
        let (bare, linked) = said.split_last().expect("words");
        assert!(!linked.is_empty());
        for w in linked {
            assert!(w.starts_with("LINK · "), "{label:?} by agent {by_agent}: {w}");
        }
        // Only the last, for a card too small for any of them, is bare.
        assert_eq!(Some(bare), words.last(), "{label:?} by agent {by_agent}");
    }
    let n = neighbour(Label::None, false, Stance::None);
    let (_, words) = crate::scene::draw::trace_of(&n);
    let (_, said, _) = card_sub_words(&claim, &n, &words, Mini::default(), false);
    assert_eq!(said, vec!["NO LABEL".to_string()]);
}

#[test]
fn fit_subline_and_shortest_foot_tail_avoid_dangling_separator_on_empty_words() {
    let lower = |s: &str| s.to_lowercase();
    assert_eq!(shortest_foot_tail(None, &[], lower), "");
    assert_eq!(shortest_foot_tail(None, &["FOR".into()], lower), " · for");
    assert_eq!(shortest_foot_tail(Some("FOR · "), &["NO LABEL".into()], lower), " · for · no label");

    let (st, w, chosen) = fit_subline(None, &[], "thing", true, lower, |_| true);
    assert_eq!((st, w, chosen), (String::new(), Vec::new(), String::new()));

    let (st, w, chosen) = fit_subline(None, &["3 CHILDREN".into()], "thing", true, lower, |_| true);
    assert_eq!((st, w, chosen), (String::new(), vec!["3 children".to_string()], "3 children".to_string()));
}
