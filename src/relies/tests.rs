//! The trace on a graph built in memory: no folder is read.

use super::*;
use crate::graph::{Kind, Label, What};

fn graph(ids: &[&str]) -> Graph {
    let mut g = Graph::default();
    for id in ids {
        let mut t = Thought::blank(id, &format!("Page {id}"), Kind::Thought, None);
        (t.what, t.label) = (What::Claim, Label::Documented);
        g.thoughts.insert((*id).into(), t);
    }
    g
}

fn link(g: &mut Graph, from: &str, to: &str, stance: Stance, on: &str) -> usize {
    let mut l = Link::plain(from, to, LinkKind::Child);
    (l.stance, l.on) = (stance, on.into());
    g.links.push(l);
    g.links.len() - 1
}

fn ids<'a>(t: &Trace<'a>) -> Vec<(&'a str, usize)> {
    t.entries.iter().map(|e| (e.page.id.as_str(), e.chain.len())).collect()
}

#[test]
fn ties_and_influence_are_counted_not_followed() {
    let mut g = graph(&["x", "inf", "fund", "serve", "auth", "plain", "up"]);
    let i = link(&mut g, "inf", "x", Stance::For, "inf");
    g.links[i].influence = true;
    let i = link(&mut g, "fund", "x", Stance::For, "fund");
    g.links[i].funds = true;
    let i = link(&mut g, "serve", "x", Stance::Against, "serve");
    g.links[i].served = true;
    let i = link(&mut g, "auth", "x", Stance::For, "auth");
    g.links[i].authored = true;
    link(&mut g, "plain", "x", Stance::For, "plain");
    link(&mut g, "x", "up", Stance::For, "x");
    g.links.push(Link::plain("x", "plain", LinkKind::Jump));
    let t = trace(&g, "x").unwrap();
    assert_eq!(ids(&t), [("plain", 1)]);
    assert_eq!(t.skipped, NotFollowed { jumps: 1, bare: 0, ties: 4, down: 1 });
}

#[test]
fn every_record_on_a_hop_is_kept_once_and_none_reversed() {
    let mut g = graph(&["x", "p"]);
    link(&mut g, "p", "x", Stance::For, "p");
    link(&mut g, "p", "x", Stance::For, "p");
    link(&mut g, "p", "x", Stance::Against, "x");
    let t = trace(&g, "x").unwrap();
    let stances: Vec<(Stance, &str)> = t.entries[0].chain[0].records.iter().map(|l| (l.stance, l.on.as_str())).collect();
    assert_eq!(stances, [(Stance::For, "p"), (Stance::Against, "x")]);
    assert_eq!(t.entries[0].other_routes, 0);
}

#[test]
fn a_self_link_or_a_missing_page_is_no_chain() {
    let mut g = graph(&["x", "p"]);
    link(&mut g, "x", "x", Stance::For, "x");
    link(&mut g, "gone", "x", Stance::For, "gone");
    link(&mut g, "p", "gone", Stance::For, "p");
    let t = trace(&g, "x").unwrap();
    assert!(t.entries.is_empty());
    assert!(trace(&g, "nowhere").is_none());
}

#[test]
fn a_long_loop_ends_and_routes_avoid_the_page_itself() {
    // x <- a <- b <- c <- a (a loop above), and d leans on both a and c.
    let mut g = graph(&["x", "a", "b", "c", "d"]);
    link(&mut g, "a", "x", Stance::For, "a");
    link(&mut g, "b", "a", Stance::For, "b");
    link(&mut g, "c", "b", Stance::Against, "c");
    link(&mut g, "a", "c", Stance::For, "a");
    link(&mut g, "d", "a", Stance::For, "d");
    link(&mut g, "d", "c", Stance::For, "d");
    let t = trace(&g, "x").unwrap();
    assert_eq!(ids(&t), [("a", 1), ("b", 2), ("d", 2), ("c", 3)]);
    let a = &t.entries[0];
    assert_eq!((a.other_routes, a.support, a.for_lines), (0, 0, 2), "c comes back only through a");
    let d = &t.entries[2];
    assert_eq!((d.other_routes, d.support, d.for_lines), (1, 0, 2));
}

/// A pair is an influence or a tie if either page's line says so, so a for
/// written on the other page doesn't make it evidence.
#[test]
fn an_influence_or_tie_said_on_either_side_is_never_followed() {
    for mark in 0..3 {
        let mut g = graph(&["x", "p", "q"]);
        link(&mut g, "p", "x", Stance::For, "p");
        let i = link(&mut g, "p", "x", Stance::None, "x");
        match mark {
            0 => g.links[i].influence = true,
            1 => g.links[i].funds = true,
            _ => g.links[i].served = true,
        }
        link(&mut g, "q", "p", Stance::For, "q");
        let t = trace(&g, "x").unwrap();
        assert!(t.entries.is_empty(), "{mark}: {:?}", ids(&t));
        assert_eq!(t.skipped, NotFollowed { jumps: 0, bare: 0, ties: 1, down: 0 }, "{mark}");
    }
}

/// A for-line that is also an influence isn't in a chain or the support
/// count, and the report says it was left out instead of "every for-line".
#[test]
fn a_for_line_on_an_influence_link_is_said_not_hidden() {
    // 0: for | influence on market's own line; 1: for on market, influence on panic's line.
    for sides in 0..2 {
        for stance in [Stance::For, Stance::Against] {
            let mut g = graph(&["ledger", "market", "panic"]);
            link(&mut g, "market", "ledger", stance, "market");
            let i = link(&mut g, "market", "panic", Stance::For, "market");
            if sides == 0 {
                g.links[i].influence = true;
            } else {
                let j = link(&mut g, "market", "panic", Stance::None, "panic");
                g.links[j].influence = true;
            }
            let t = trace(&g, "ledger").unwrap();
            let market = &t.entries[0];
            assert_eq!((market.support, market.for_lines, market.tied_fors), (0, usize::from(stance == Stance::For), 1), "{sides} {stance:?}");
            let text = report::report(&t);
            assert!(!text.contains("every for-line it has") && !text.contains("it has no for-lines"), "{sides} {stance:?}:\n{text}");
            assert!(text.contains("; 1 for-line on an influence or tie link isn't counted\n"), "{sides} {stance:?}:\n{text}");
        }
    }
    // With none, the plain words stay.
    let mut g = graph(&["ledger", "market"]);
    link(&mut g, "market", "ledger", Stance::For, "market");
    let text = report::report(&trace(&g, "ledger").unwrap());
    assert!(text.contains("other support: none: every for-line it has rests on [ledger]\n"), "{text}");
}

/// A link one line calls for and another calls against is no single
/// stance (as `delve context` lists it), so it isn't support, and the
/// report says it was left out.
#[test]
fn a_for_line_another_line_contradicts_is_not_support() {
    // An independent pair that disagrees.
    let mut g = graph(&["ledger", "bridge", "survey"]);
    link(&mut g, "bridge", "ledger", Stance::For, "bridge");
    link(&mut g, "bridge", "survey", Stance::Against, "bridge");
    link(&mut g, "bridge", "survey", Stance::For, "survey");
    let t = trace(&g, "ledger").unwrap();
    let bridge = &t.entries[0];
    assert_eq!((bridge.support, bridge.for_lines, bridge.mixed_fors, bridge.tied_fors), (0, 1, 1, 0));
    let text = report::report(&t);
    assert!(text.contains("other support: none: every for-line counted rests on [ledger]; 1 for-line that another line on the same link calls against isn't counted\n"), "{text}");
    // The chain's own pair disagrees: still listed, both records shown, no for-line claimed.
    let mut g = graph(&["ledger", "bridge"]);
    link(&mut g, "bridge", "ledger", Stance::For, "bridge");
    link(&mut g, "bridge", "ledger", Stance::Against, "ledger");
    let t = trace(&g, "ledger").unwrap();
    let bridge = &t.entries[0];
    assert_eq!((bridge.chain[0].records.len(), bridge.support, bridge.for_lines, bridge.mixed_fors), (2, 0, 0, 1));
    let text = report::report(&t);
    assert!(text.contains("other support: none counted; 1 for-line that another line on the same link calls against isn't counted\n") && !text.contains("it has no for-lines"), "{text}");
    // Both reasons at once, in the plural, beside support that counts.
    let mut g = graph(&["ledger", "top", "a", "b", "c", "d", "own"]);
    link(&mut g, "top", "ledger", Stance::For, "top");
    link(&mut g, "top", "own", Stance::For, "top");
    for id in ["a", "b"] {
        let i = link(&mut g, "top", id, Stance::For, "top");
        g.links[i].influence = true;
    }
    for id in ["c", "d"] {
        link(&mut g, "top", id, Stance::For, "top");
        link(&mut g, "top", id, Stance::Against, id);
    }
    let text = report::report(&trace(&g, "ledger").unwrap());
    assert!(text.contains("other support: 1 for-line that doesn't rest on [ledger]; 2 for-lines on an influence or tie link aren't counted; 2 for-lines that another line on the same link calls against aren't counted\n"), "{text}");
    // A for beside a line with no stance is still a for-line.
    let mut g = graph(&["ledger", "bridge", "survey"]);
    link(&mut g, "bridge", "ledger", Stance::For, "bridge");
    link(&mut g, "bridge", "survey", Stance::For, "bridge");
    link(&mut g, "bridge", "survey", Stance::None, "survey");
    let t = trace(&g, "ledger").unwrap();
    assert_eq!((t.entries[0].support, t.entries[0].for_lines, t.entries[0].mixed_fors), (1, 2, 0));
}

/// A for on an influence link isn't a chain, and the empty report doesn't
/// claim no page has a for or against line to the asked page.
#[test]
fn nothing_relies_says_no_chain_not_no_line() {
    let mut g = graph(&["x", "p"]);
    let i = link(&mut g, "p", "x", Stance::For, "p");
    g.links[i].influence = true;
    let t = trace(&g, "x").unwrap();
    assert!(t.entries.is_empty());
    let text = report::report(&t);
    assert!(text.contains("\nNothing relies on [x]: no for or against link that a chain follows leads to it.\n"), "{text}");
    assert!(text.contains("1 tie or influence link"), "{text}");
}

/// A link written on both pages is one link: followed once and not also
/// counted as not followed, or not followed once.
#[test]
fn a_link_written_from_both_ends_is_counted_once() {
    let mut g = graph(&["x", "p", "bare", "notes", "below"]);
    link(&mut g, "p", "x", Stance::For, "p");
    link(&mut g, "p", "x", Stance::None, "x");
    link(&mut g, "bare", "x", Stance::None, "bare");
    link(&mut g, "bare", "x", Stance::None, "x");
    link(&mut g, "x", "below", Stance::Against, "x");
    link(&mut g, "x", "below", Stance::None, "below");
    for (from, to) in [("notes", "x"), ("x", "notes")] {
        let mut jump = Link::plain(from, to, LinkKind::Jump);
        jump.on = from.into();
        g.links.push(jump);
    }
    let t = trace(&g, "x").unwrap();
    assert_eq!(ids(&t), [("p", 1)]);
    assert_eq!(t.skipped, NotFollowed { jumps: 1, bare: 1, ties: 0, down: 1 });
    assert_eq!(t.skipped.total(), 3);
}

/// The count is of the page's own other evidence pages, so a fork lower
/// down isn't in it, and the report's words say what is counted.
#[test]
fn the_report_says_other_evidence_pages_not_routes() {
    let mut g = graph(&["ledger", "a", "b", "bridge", "market"]);
    link(&mut g, "a", "ledger", Stance::For, "a");
    link(&mut g, "b", "ledger", Stance::For, "b");
    link(&mut g, "bridge", "a", Stance::For, "bridge");
    link(&mut g, "bridge", "b", Stance::For, "bridge");
    link(&mut g, "market", "bridge", Stance::For, "market");
    let t = trace(&g, "ledger").unwrap();
    let text = report::report(&t);
    let block = |id: &str| text.split("\n  Page ").find(|b| b.starts_with(&format!("{id} ["))).unwrap().to_string();
    assert!(block("bridge").contains("its other evidence pages that lead back to [ledger]: 1\n"), "{text}");
    assert!(block("market").contains("its other evidence pages that lead back to [ledger]: none\n"), "{text}");
    assert!(!text.contains("routes"), "{text}");
}
