use super::*;
use crate::graph::Kind;

fn graph(pages: &[(&str, &str)]) -> Graph {
    let mut graph = Graph::default();
    for (id, place) in pages {
        let mut thought = Thought::blank(id, &format!("Page {id}"), Kind::Thought, None);
        thought.place = place.to_string();
        graph.thoughts.insert(id.to_string(), thought);
    }
    graph
}

#[test]
fn only_the_two_known_spellings_change_group() {
    assert_eq!(group_name("Washington, D.C."), Some("Washington, DC"));
    assert_eq!(group_name("Washington, DC"), Some("Washington, DC"));
    assert_eq!(group_name("UK"), Some("United Kingdom"));
    assert_eq!(group_name("United Kingdom"), Some("United Kingdom"));
    for same in ["Washington", "Washington DC", "washington, d.c.", "uk", "London, UK", "Cambridge, UK", "UK; France", "Zürich"] {
        assert_eq!(group_name(same), Some(same), "{same}");
    }
}

#[test]
fn a_blank_place_has_no_group() {
    for blank in ["", " ", "\t"] {
        assert_eq!(group_name(blank), None, "{blank:?}");
    }
}

#[test]
fn groups_sort_by_name_then_id_and_keep_each_place() {
    let graph = graph(&[("z", "UK"), ("a", "United Kingdom"), ("m", "Rome"), ("n", ""), ("w", "Washington, D.C.")]);
    let groups = groups(&graph);
    let shape: Vec<(&str, Vec<(&str, &str)>)> = groups.iter().map(|g| (g.name, g.pages.iter().map(|t| (t.id.as_str(), t.place.as_str())).collect())).collect();
    assert_eq!(shape, [("Rome", vec![("m", "Rome")]), ("United Kingdom", vec![("a", "United Kingdom"), ("z", "UK")]), ("Washington, DC", vec![("w", "Washington, D.C.")])]);
    assert_eq!(graph.get("z").unwrap().place, "UK", "the page's own where: is unchanged");
}
