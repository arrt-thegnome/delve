//! The choice on a graph built in memory: no folder is read.

use super::fit::{estimate, report};
use super::*;
use crate::graph::{Kind, Label};

fn page(graph: &mut Graph, id: &str, what: What, question: Option<Question>) {
    let mut t = Thought::blank(id, &format!("Page {id}"), Kind::Thought, None);
    (t.what, t.question, t.label) = (what, question, if what == What::Claim { Label::Documented } else { Label::None });
    graph.thoughts.insert(id.into(), t);
}

fn link(graph: &mut Graph, from: &str, to: &str, stance: Stance, on: &str) {
    let mut l = Link::plain(from, to, LinkKind::Child);
    (l.stance, l.on) = (stance, on.into());
    graph.links.push(l);
}

#[test]
fn sides_come_from_the_focus_s_child_links_only() {
    let mut g = Graph::default();
    page(&mut g, "f", What::Question, Some(Question::Open));
    for id in ["agree", "clash", "up", "loop"] {
        page(&mut g, id, What::Claim, None);
    }
    page(&mut g, "ask", What::Question, Some(Question::Open));
    page(&mut g, "done", What::Question, Some(Question::Answered));
    page(&mut g, "guess", What::Hunch, None);
    link(&mut g, "f", "agree", Stance::For, "f");
    link(&mut g, "f", "agree", Stance::For, "agree");
    link(&mut g, "f", "agree", Stance::For, "agree");
    link(&mut g, "f", "clash", Stance::For, "f");
    link(&mut g, "f", "clash", Stance::Against, "clash");
    link(&mut g, "up", "f", Stance::Against, "f");
    link(&mut g, "f", "loop", Stance::None, "f");
    link(&mut g, "loop", "f", Stance::None, "loop");
    link(&mut g, "f", "ask", Stance::None, "f");
    link(&mut g, "f", "done", Stance::None, "f");
    link(&mut g, "guess", "f", Stance::None, "guess");
    link(&mut g, "f", "f", Stance::For, "f");
    let chosen = select(&g, "f").unwrap();
    let got: Vec<(&str, Side, usize)> = chosen.items.iter().map(|i| (i.page.id.as_str(), i.side, i.records.len())).collect();
    assert_eq!(got, [("agree", Side::For, 2), ("clash", Side::NoStance, 2), ("loop", Side::NoStance, 2), ("up", Side::NoStance, 1), ("ask", Side::OpenQuestion, 1)]);
    assert_eq!(chosen.others, 2);
    assert!(select(&g, "nowhere").is_none());
}

#[test]
fn a_budget_too_small_says_the_least_that_fits() {
    let mut g = Graph::default();
    page(&mut g, "f", What::Claim, None);
    let chosen = select(&g, "f").unwrap();
    let need = report(&chosen, 1).unwrap_err();
    assert!(report(&chosen, need - 1).is_err());
    let text = report(&chosen, need).unwrap();
    assert!(estimate(text.len()) <= need && text.contains(&format!("Estimated {} of {need} tokens.", estimate(text.len()))), "{text}");
}

#[test]
fn a_text_left_out_whole_is_not_called_shortened() {
    let mut g = Graph::default();
    page(&mut g, "f", What::Claim, None);
    g.thoughts.get_mut("f").unwrap().body = "word ".repeat(200);
    let chosen = select(&g, "f").unwrap();
    let need = report(&chosen, 1).unwrap_err();
    let text = report(&chosen, need).unwrap();
    assert!(!text.contains("    text: "), "the least budget has no room for the text: {text}");
    assert!(text.contains("Left out to fit: 1 text left out.") && !text.contains("shortened"), "{text}");
    let text = report(&chosen, 2_000).unwrap();
    assert!(text.contains("    text: word") && text.contains("Left out to fit: 1 text shortened."), "{text}");
}

/// The number after "Left out to fit: … N `word`", 0 when it isn't said.
fn left_out(text: &str, word: &str) -> usize {
    let line = text.lines().find(|l| l.starts_with("Left out to fit: ")).unwrap().trim_end_matches('.');
    let said = line["Left out to fit: ".len()..].split(", ").find(|part| part.split_once(' ').is_some_and(|(_, w)| w.trim_end_matches('s') == word));
    said.map_or(0, |part| part.split_once(' ').unwrap().0.parse().unwrap())
}

/// At every budget a heading counts the pages listed under it ("1 of 4"
/// when some are left out), and the sources counted as left out are those
/// of the pages listed, since a page left out is counted as a page.
#[test]
fn headings_and_left_out_sources_count_what_is_listed() {
    let mut g = Graph::default();
    page(&mut g, "f", What::Question, Some(Question::Open));
    for id in ["a", "b", "c", "d"] {
        page(&mut g, id, What::Claim, None);
        g.thoughts.get_mut(id).unwrap().sources = vec![format!("Source of {id} {}", "s".repeat(40)), "Short".into()];
        link(&mut g, "f", id, Stance::For, "f");
    }
    let chosen = select(&g, "f").unwrap();
    let need = report(&chosen, 1).unwrap_err();
    let mut seen = std::collections::BTreeSet::new();
    for budget in need..=420 {
        let text = report(&chosen, budget).unwrap();
        let listed = text.lines().filter(|l| l.starts_with("  Page ")).count() - 1;
        let printed = text.lines().filter(|l| l.starts_with("    page source ")).count();
        seen.insert(listed);
        let heading = match listed {
            0 => None,
            4 => Some("FOR (4)".to_string()),
            n => Some(format!("FOR ({n} of 4)")),
        };
        assert_eq!(text.lines().find(|l| l.starts_with("FOR")).map(str::to_string), heading, "at {budget}:\n{text}");
        assert_eq!(left_out(&text, "page"), 4 - listed, "at {budget}:\n{text}");
        assert_eq!(left_out(&text, "source"), listed * 2 - printed, "at {budget}:\n{text}");
    }
    assert_eq!(seen.len(), 5, "the sweep lists 0 to 4 claims: {seen:?}");
}

/// A text is left out only when there's no room to shorten it into: on a
/// page alone and on a page with one claim, at every budget from the least.
#[test]
fn a_text_is_shortened_into_the_room_there_is_before_it_is_left_out() {
    let mut alone = Graph::default();
    page(&mut alone, "f", What::Claim, None);
    let mut pair = Graph::default();
    page(&mut pair, "f", What::Question, Some(Question::Open));
    page(&mut pair, "c", What::Claim, None);
    link(&mut pair, "f", "c", Stance::For, "f");
    for (name, g) in [("alone", &mut alone), ("pair", &mut pair)] {
        g.thoughts.values_mut().for_each(|t| t.body = "word ".repeat(200));
        let chosen = select(g, "f").unwrap();
        let need = report(&chosen, 1).unwrap_err();
        let mut shortened = 0;
        for budget in need..=340 {
            let text = report(&chosen, budget).unwrap();
            let unused = budget as usize * 3 - text.len();
            let pages = text.lines().filter(|l| l.starts_with("  Page ")).count();
            let texts = text.lines().filter(|l| l.starts_with("    text: ")).count();
            shortened += usize::from(text.contains("shortened"));
            assert!(texts == pages || unused < 60, "{name} at {budget}: {unused} bytes unused with a text left out:\n{text}");
            assert_eq!(text.matches("left out").count(), usize::from(texts < pages), "{name} at {budget}:\n{text}");
        }
        assert!(shortened > 100, "{name}: most budgets shorten a text ({shortened})");
    }
}
