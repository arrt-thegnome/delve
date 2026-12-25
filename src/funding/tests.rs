use super::*;
use crate::graph::{Kind, Label, Thought};

/// Groups with these ids, and these links.
fn graph(groups: &[&str], links: Vec<Link>) -> Graph {
    let mut graph = Graph::default();
    for id in groups {
        let mut thought = Thought::blank(id, &format!("Group {id}"), Kind::Thought, None);
        thought.what = What::Group;
        graph.thoughts.insert(id.to_string(), thought);
    }
    graph.links = links;
    graph
}

/// `from` funds `to`, written on `on`, citing `cites`.
fn funds(from: &str, to: &str, on: &str, cites: &[usize]) -> Link {
    let mut link = Link::plain(from, to, LinkKind::Child);
    (link.funds, link.on, link.cites, link.sources) = (true, on.to_string(), cites.to_vec(), cites.len());
    link
}

#[test]
fn a_direction_runs_from_funder_to_funded_whichever_page_wrote_it() {
    let g = graph(&["north", "south"], vec![funds("north", "south", "south", &[1]), funds("north", "south", "north", &[2])]);
    let found = directions(&g);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].from, found[0].to), ("north", "south"));
    assert_eq!(found[0].records.iter().map(|l| l.on.as_str()).collect::<Vec<_>>(), ["north", "south"]);
    assert!(reciprocal(&g, "north").is_empty(), "one grant written on both pages is one way");
}

#[test]
fn a_pair_keeps_its_two_directions_apart_from_either_end() {
    let mut back = funds("south", "north", "south", &[2]);
    back.label = Label::Disputed;
    back.when = Some("2009".into());
    let g = graph(&["north", "south"], vec![funds("north", "south", "north", &[1]), back.clone()]);
    let pairs = reciprocal(&g, "north");
    assert_eq!(pairs.len(), 1);
    assert_eq!((pairs[0].out.from, pairs[0].out.to, pairs[0].back.from, pairs[0].back.to), ("north", "south", "south", "north"));
    assert_eq!(pairs[0].back.records, [&back]);
    let other = reciprocal(&g, "south");
    assert_eq!((other[0].out.clone(), other[0].back.clone()), (pairs[0].back.clone(), pairs[0].out.clone()));
}

#[test]
fn an_identical_line_is_one_record_and_a_different_one_is_two() {
    let mut later = funds("north", "south", "north", &[1]);
    later.when = Some("2004".into());
    let g = graph(&["north", "south"], vec![funds("north", "south", "north", &[1]), later, funds("north", "south", "north", &[1])]);
    assert_eq!(directions(&g)[0].records.len(), 2);
}

#[test]
fn lines_that_record_no_funding_are_left_out() {
    let mut jump = funds("north", "south", "north", &[1]);
    jump.kind = LinkKind::Jump;
    let mut steers = funds("north", "south", "north", &[1]);
    (steers.funds, steers.steers) = (false, true);
    let mut influence = funds("north", "south", "north", &[1]);
    influence.influence = true;
    let mut stance = funds("north", "south", "north", &[1]);
    stance.stance = Stance::For;
    let mut served = funds("north", "south", "north", &[1]);
    served.served = true;
    let mut crux = funds("north", "south", "north", &[1]);
    crux.crux = true;
    let cases = [jump, steers, influence, stance, served, crux, funds("north", "south", "north", &[]), funds("north", "north", "north", &[1]), funds("north", "ghost", "north", &[1]), funds("north", "claim", "north", &[1])];
    let mut g = graph(&["north", "south"], cases.to_vec());
    g.thoughts.insert("claim".into(), Thought::blank("claim", "A claim", Kind::Thought, None));
    for link in &cases {
        assert!(!records_funding(&g, link), "{link:?}");
    }
    assert!(directions(&g).is_empty());
}

#[test]
fn a_stance_on_the_other_pages_line_holds_the_direction_back() {
    let mut said = Link::plain("north", "south", LinkKind::Child);
    (said.on, said.stance) = ("south".into(), Stance::Against);
    let g = graph(&["north", "south"], vec![funds("north", "south", "north", &[1]), said]);
    assert!(directions(&g).is_empty());
}
