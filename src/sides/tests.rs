//! Step 7.6b-1's tests: the sides of a question, built from page text in a
//! `TestDir`, the same-standard plate and its CHECK line.

use super::*;
use crate::testdir::TestDir;

/// A library of `(id, frontmatter lines)` pages, loaded, with no problems.
fn library(name: &str, pages: &[(&str, &str)]) -> (Graph, TestDir) {
    let dir = TestDir::new(&format!("sides-{name}"));
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, lines) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
    }
    let g = crate::graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    (g, dir)
}

fn ids(cards: &[Card]) -> Vec<&str> {
    cards.iter().map(|c| c.id.as_str()).collect()
}

fn claim(title: &str) -> String {
    format!("title: {title}\nkind: claim\n")
}

/// Every card on the sides, wherever it is.
fn all_cards(s: &Sides) -> Vec<&Card> {
    let rows = s.cruxes.iter().flat_map(|r| r.for_.iter().chain(&r.against).chain(&r.no_side));
    rows.chain(&s.loose.for_).chain(&s.loose.against).chain(&s.no_stance).collect()
}

fn row<'a>(s: &'a Sides, id: &str) -> &'a CruxRow {
    s.cruxes.iter().find(|r| r.id == id).unwrap_or_else(|| panic!("no crux {id}: {:?}", s.cruxes))
}

/// Test 1: no crux, so the sides hang on no crux.
#[test]
fn with_no_crux_the_sides_are_loose() {
    let q = "title: Q?\nkind: question\nchildren:\n  - f1 | for\n  - f2 | for\n  - f3 | for\n  - a1 | against\n  - a2 | against\n  - n1\n";
    let pages: Vec<(&str, String)> = vec![("q", q.into()), ("f1", claim("F1")), ("f2", claim("F2")), ("f3", claim("F3")), ("a1", claim("A1")), ("a2", claim("A2")), ("n1", claim("N1"))];
    let pages: Vec<(&str, &str)> = pages.iter().map(|(i, l)| (*i, l.as_str())).collect();
    let (g, _dir) = library("loose", &pages);
    let s = Sides::build(&g, "q").unwrap();
    assert!(s.cruxes.is_empty());
    assert_eq!(ids(&s.loose.for_), ["f1", "f2", "f3"]);
    assert_eq!(ids(&s.loose.against), ["a1", "a2"]);
    assert_eq!(ids(&s.no_stance), ["n1"]);
}

/// The crux fixture: `q` with crux `c1`, `e1` for and `e2` against under it.
fn crux_pages(e1: &str, q_children: &str) -> Vec<(&'static str, String)> {
    vec![
        ("q", format!("title: Q?\nkind: question\nchildren:\n  - c1 | crux\n{q_children}")),
        ("c1", "title: C1?\nkind: question\nsettles: what would\nchildren:\n  - e1\n  - e2\n".into()),
        ("e1", e1.into()),
        ("e2", claim("E2")),
    ]
}

fn load<S: AsRef<str>>(name: &str, pages: &[(S, String)]) -> (Graph, TestDir) {
    let pages: Vec<(&str, &str)> = pages.iter().map(|(i, l)| (i.as_ref(), l.as_str())).collect();
    library(name, &pages)
}

/// Test 2: each page under a crux on its own side, none loose.
#[test]
fn pages_under_a_crux_take_their_side_from_the_question() {
    let (g, _dir) = load("crux", &crux_pages(&claim("E1"), "  - e1 | for\n  - e2 | against\n"));
    let s = Sides::build(&g, "q").unwrap();
    let c1 = row(&s, "c1");
    assert_eq!((ids(&c1.for_), ids(&c1.against)), (vec!["e1"], vec!["e2"]));
    assert_eq!(c1.settles, "what would");
    assert!(s.loose.for_.is_empty() && s.loose.against.is_empty(), "{:?}", s.loose);
}

/// Test 3: the link to `q` written on `e1`'s page counts the same, once.
#[test]
fn a_link_written_on_the_other_page_counts_once() {
    let e1 = format!("{}parents:\n  - q | for\n", claim("E1"));
    let (g, _dir) = load("other-side", &crux_pages(&e1, "  - e2 | against\n"));
    let s = Sides::build(&g, "q").unwrap();
    let c1 = row(&s, "c1");
    assert_eq!((ids(&c1.for_), ids(&c1.against)), (vec!["e1"], vec!["e2"]));
    assert!(s.loose.for_.is_empty());
    assert_eq!(s.plate.for_.pages, 1);
    assert_eq!(all_cards(&s).iter().filter(|c| c.id == "e1").count(), 1);
}

/// Test 4: no link to `q`, or a no-stance one: under the crux, on no side.
#[test]
fn a_page_under_a_crux_with_no_side_is_shown_on_no_side() {
    let mut pages = crux_pages(&claim("E1"), "  - e1 | for\n  - e2 | against\n  - e4\n");
    pages[1].1 = "title: C1?\nkind: question\nchildren:\n  - e1\n  - e2\n  - e3\n  - e4\n".into();
    pages.push(("e3", claim("E3")));
    pages.push(("e4", claim("E4")));
    let (g, _dir) = load("no-side", &pages);
    let s = Sides::build(&g, "q").unwrap();
    assert_eq!(ids(&row(&s, "c1").no_side), ["e3", "e4"]);
    assert!(s.no_stance.is_empty(), "{:?}", s.no_stance);
}

/// Test 5: a page on two cruxes is full on the first, `also` on the next.
#[test]
fn a_page_on_two_cruxes_is_dotted_on_the_second() {
    let pages = vec![
        ("q", "title: Q?\nkind: question\nchildren:\n  - c1 | crux\n  - c2 | crux\n  - e1 | for\n  - e2 | against\n".to_string()),
        ("c1", "title: A first?\nkind: question\nchildren:\n  - e1\n  - e2\n".into()),
        ("c2", "title: B second?\nkind: question\nchildren:\n  - e1\n".into()),
        ("e1", format!("{}label: DOCUMENTED\nsources:\n  - Book (read: full)\n", claim("E1"))),
        ("e2", claim("E2")),
    ];
    let (g, _dir) = load("also", &pages);
    let s = Sides::build(&g, "q").unwrap();
    assert_eq!(s.cruxes.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["c1", "c2"]);
    assert_eq!(row(&s, "c1").for_[0].also, None);
    assert_eq!(row(&s, "c2").for_[0].also, Some(1));
    let f = &s.plate.for_;
    assert_eq!((f.pages, f.documented, f.links, f.sources, f.read), (1, 1, 1, 1, 1));
}

/// Test 6: a crux under a crux has no card anywhere.
#[test]
fn a_crux_under_a_crux_has_no_card() {
    let mut pages = crux_pages(&claim("E1"), "  - e1 | for\n  - e2 | against\n");
    pages.push(("cc", "title: Deeper?\nkind: question\nparents:\n  - c1 | crux\n".into()));
    let (g, _dir) = load("crux-crux", &pages);
    let s = Sides::build(&g, "q").unwrap();
    assert!(!all_cards(&s).iter().any(|c| c.id == "cc"), "{s:?}");
    assert_eq!(s.cruxes.len(), 1);
}

/// Test 7: the cruxes come in the order the map gives `q`'s children
/// (`graph.neighbours`: yours by title, then agents'), and an agent's crux
/// says so.
#[test]
fn cruxes_in_the_maps_order_and_an_agents_says_agent() {
    let pages = vec![
        ("q", "title: Q?\nkind: question\nchildren:\n  - zc | crux\n  - mc | crux\n  - ac | crux\n  - e1 | for\n".to_string()),
        ("zc", "title: Z one?\nkind: question\nfrom: agent\n".into()),
        ("mc", "title: M one?\nkind: question\n".into()),
        ("ac", "title: A one?\nkind: question\n".into()),
        ("e1", claim("E1")),
    ];
    let (g, _dir) = load("order", &pages);
    let s = Sides::build(&g, "q").unwrap();
    let order: Vec<(&str, bool)> = s.cruxes.iter().map(|r| (r.id.as_str(), r.agent)).collect();
    assert_eq!(order, [("ac", false), ("mc", false), ("zc", true)]);
}

/// The mock-up's question, rebuilt from the library's labels and read tags
/// (Dec 10 2026), with short titles.
fn religion_pages() -> Vec<(&'static str, String)> {
    let page = |title: &str, label: &str, reads: &[&str]| {
        let label = if label.is_empty() { String::new() } else { format!("label: {label}\n") };
        let sources: String = reads.iter().enumerate().map(|(i, r)| if *r == "untagged" { format!("  - Source {i}\n") } else { format!("  - Source {i} (read: {r})\n") }).collect();
        format!("title: {title}\nkind: claim\n{label}sources:\n{sources}")
    };
    let q = "title: Is AI-as-god talk a religion?\nkind: question\nstate: answered\nchildren:\n  - rapture\n  - amodei | against\n  - de-garis | for\n  - geraci | for | DOCUMENTED\n  - more | against\n  - noble | for | DISPUTED\n  - ogieblyn | for | DOCUMENTED\n  - singler | for | DISPUTED\n  - wotf | for\n";
    vec![
        ("q", q.into()),
        ("rapture", page("Rapture of the nerds", "", &["excerpts", "summary"]).replace("kind: claim", "kind: position")),
        ("amodei", page("Amodei", "DOCUMENTED", &["full", "summary"])),
        ("de-garis", page("De Garis", "DOCUMENTED", &["full", "summary", "summary"])),
        ("geraci", page("Geraci", "DOCUMENTED", &["excerpts", "summary"])),
        ("more", page("More", "DOCUMENTED", &["full", "summary"])),
        ("noble", page("Noble", "DISPUTED", &["summary", "summary"])),
        ("ogieblyn", page("O'Gieblyn", "DOCUMENTED", &["excerpts", "full"])),
        ("singler", page("Singler", "DISPUTED", &["refused", "summary"])),
        ("wotf", page("Way of the Future", "", &["full", "full"]).replace("kind: claim", "kind: thing")),
    ]
}

/// Test 8: the plate on the mock-up's question.
#[test]
fn the_plate_on_the_mockups_question() {
    let (g, _dir) = load("religion", &religion_pages());
    let s = Sides::build(&g, "q").unwrap();
    let (f, a) = (&s.plate.for_, &s.plate.against);
    assert_eq!((f.pages, f.documented, f.disputed, f.false_, f.unlabelled), (6, 3, 2, 0, 1));
    assert_eq!((f.labelled, f.links, f.read, f.sources), (4, 6, 6, 13));
    assert_eq!((a.pages, a.documented, a.disputed, a.false_, a.unlabelled), (2, 2, 0, 0, 0));
    assert_eq!((a.labelled, a.links, a.read, a.sources), (0, 2, 2, 4));
    assert!(f.weak.is_empty() && a.weak.is_empty(), "{:?} {:?}", f.weak, a.weak);
    assert_eq!(ids(&s.no_stance), ["rapture"]);
    assert_eq!(s.plate.check, "Against's 2 links have no label yet; For has 4 of 6. Label them before weighing the sides.");
}

/// One `for` page and one `against` page under `q`, no crux.
fn two_sides(f: &str, a: &str) -> Vec<(&'static str, String)> {
    vec![("q", "title: Q?\nkind: question\nchildren:\n  - f | for\n  - a | against\n".into()), ("f", f.into()), ("a", a.into())]
}

/// Test 9: only full and excerpts count as read.
#[test]
fn only_full_and_excerpts_count_as_read() {
    let f = format!("{}sources:\n  - Untagged\n  - Abstract (read: abstract)\n  - Excerpts (read: excerpts)\n", claim("F"));
    let (g, _dir) = load("read", &two_sides(&f, &claim("A")));
    let s = Sides::build(&g, "q").unwrap();
    assert_eq!((s.plate.for_.read, s.plate.for_.sources), (1, 3));
    let card = &s.loose.for_[0];
    assert_eq!((card.read, card.sources), (1, 3));
}

/// Test 10: DOCUMENTED on summaries alone is a weak read; DISPUTED isn't.
#[test]
fn a_documented_page_on_summaries_is_a_weak_read() {
    let f = format!("{}label: DOCUMENTED\nsources:\n  - S (read: summary)\n", claim("F"));
    let a = format!("{}label: DISPUTED\nsources:\n  - S (read: summary)\n", claim("A"));
    let (g, _dir) = load("weak", &two_sides(&f, &a));
    let s = Sides::build(&g, "q").unwrap();
    assert_eq!(s.plate.for_.weak, [Weak { id: "f".into(), title: "F".into() }]);
    assert!(s.plate.against.weak.is_empty());
}

/// `q` with `fs` for pages and `as_` against pages, each `(id, link
/// words after the stance, page lines)`.
fn sided(name: &str, fs: &[(&str, &str, &str)], as_: &[(&str, &str, &str)]) -> Sides {
    let mut q = "title: Q?\nkind: question\nchildren:\n".to_string();
    let mut pages: Vec<(String, String)> = Vec::new();
    for (side, list) in [("for", fs), ("against", as_)] {
        for (id, words, lines) in list {
            q.push_str(&format!("  - {id} | {side}{words}\n"));
            pages.push((id.to_string(), format!("{}{lines}", claim(&id.to_uppercase()))));
        }
    }
    pages.insert(0, ("q".into(), q));
    let (g, _dir) = load(name, &pages);
    Sides::build(&g, "q").unwrap()
}

const READ: &str = "sources:\n  - S (read: full)\n";
const WEAK: &str = "label: DOCUMENTED\nsources:\n  - S (read: summary)\n";
/// Read no more than a weak page (0 of 1), but DISPUTED, so not weak:
/// beside a weak page, rule 4 stays quiet.
const UNREAD: &str = "label: DISPUTED\nsources:\n  - S (read: summary)\n";

/// Test 11: each CHECK rule, with its exact line.
#[test]
fn each_check_rule_has_its_line() {
    // Rule 1: only no-stance children.
    let (g, _dir) = load("rule1", &[("q", "title: Q?\nkind: question\nchildren:\n  - n\n".into()), ("n", claim("N"))]);
    assert_eq!(Sides::build(&g, "q").unwrap().plate.check, "No page takes a side yet: set for or against on the map.");
    // Rule 2: no Against page.
    let s = sided("rule2", &[("f", " | DOCUMENTED", READ)], &[]);
    assert_eq!(s.plate.check, "Against has no page yet: ? asks for one.");
    // Rule 3, both wordings.
    let l = " | DOCUMENTED";
    let fours = [("f1", l, READ), ("f2", l, READ), ("f3", l, READ), ("f4", l, READ), ("f5", "", READ), ("f6", "", READ)];
    let s = sided("rule3a", &fours, &[("a1", "", READ), ("a2", "", READ)]);
    assert_eq!(s.plate.check, "Against's 2 links have no label yet; For has 4 of 6. Label them before weighing the sides.");
    let s = sided("rule3b", &fours, &[("a1", l, READ), ("a2", "", READ), ("a3", "", READ), ("a4", "", READ)]);
    assert_eq!(s.plate.check, "Against has 1 of 4 links labelled; For has 4 of 6. Label them before weighing the sides.");
    // Rule 4: For read 2 of 9, Against 3 of 4.
    let nine = "sources:\n  - A (read: full)\n  - B (read: full)\n  - C\n  - D\n  - E\n  - F\n  - G\n  - H\n  - I\n";
    let four = "sources:\n  - A (read: full)\n  - B (read: full)\n  - C (read: excerpts)\n  - D\n";
    let s = sided("rule4", &[("f", l, nine)], &[("a", l, four)]);
    assert_eq!(s.plate.check, "For has read 2 of 9 sources; Against 3 of 4. Read more before weighing the sides.");
    // Rule 5: one weak read, then three.
    let s = sided("rule5a", &[("f", l, WEAK)], &[("a", l, UNREAD)]);
    assert_eq!(s.plate.check, "For rests a label on a weak read: F.");
    let s = sided("rule5b", &[("f1", l, UNREAD)], &[("a1", l, WEAK), ("a2", l, WEAK), ("a3", l, WEAK)]);
    assert_eq!(s.plate.check, "Against rests 3 labels on weak reads.");
    // Rule 6: two pages under a crux take no side.
    let mut pages = crux_pages(&format!("{}{READ}", claim("E1")), "  - e1 | for | DOCUMENTED\n  - e2 | against | DOCUMENTED\n");
    pages[1].1 = "title: C1?\nkind: question\nchildren:\n  - e1\n  - e2\n  - e3\n  - e4\n".into();
    pages[3].1 = format!("{}{READ}", claim("E2"));
    pages.push(("e3", claim("E3")));
    pages.push(("e4", claim("E4")));
    let (g, _dir) = load("rule6", &pages);
    assert_eq!(Sides::build(&g, "q").unwrap().plate.check, "2 pages under a crux take no side on the question: set one on the map.");
    // Rule 7.
    let s = sided("rule7", &[("f", l, READ)], &[("a", l, READ)]);
    assert_eq!(s.plate.check, "Both sides pass the same checks.");
    assert!(s.plate.passes(), "rule 7 passes");
    let s = sided("rule7-not", &[("f", l, READ)], &[]);
    assert!(!s.plate.passes(), "rule 2 doesn't: {}", s.plate.check);
}

/// Test 12: the 0.25 edge. 1 of 1 against 0 of 0 can't come from a
/// question (a side with no page says rule 2 first), so `differ` is asked
/// directly; the first two come from the sides too.
#[test]
fn shares_differ_at_a_quarter() {
    assert!(differ((3, 4), (1, 2)));
    assert!(!differ((2, 3), (1, 2)));
    assert!(differ((1, 1), (0, 0)));
    let l = " | DOCUMENTED";
    let s = sided("edge-a", &[("f1", l, READ), ("f2", l, READ), ("f3", l, READ), ("f4", "", READ)], &[("a1", l, READ), ("a2", "", READ)]);
    assert!(s.plate.check.starts_with("Against has 1 of 2 links labelled"), "{}", s.plate.check);
    let s = sided("edge-b", &[("f1", l, READ), ("f2", l, READ), ("f3", "", READ)], &[("a1", l, READ), ("a2", "", READ)]);
    assert_eq!(s.plate.check, "Both sides pass the same checks.");
}

/// Test 13: rules 3 and 5 both apply; rule 3 says it.
#[test]
fn an_earlier_rule_wins() {
    let l = " | DOCUMENTED";
    let s = sided("earlier", &[("f1", l, WEAK), ("f2", l, READ)], &[("a1", "", READ), ("a2", "", READ)]);
    assert_eq!(s.plate.check, "Against's 2 links have no label yet; For has 2 of 2. Label them before weighing the sides.");
}

/// Test 14: when there are no sides, and when there are.
#[test]
fn when_there_are_sides() {
    let pages = vec![
        ("plain", claim("Plain")),
        ("q", "title: Q?\nkind: question\nchildren:\n  - n\n".into()),
        ("n", claim("N")),
        ("q2", "title: Q2?\nkind: question\nchildren:\n  - c | crux\n".into()),
        ("c", "title: C?\nkind: question\n".into()),
    ];
    let (g, _dir) = load("none", &pages);
    assert_eq!(Sides::build(&g, "plain"), None);
    assert_eq!(Sides::build(&g, "nowhere"), None);
    assert_eq!(Sides::build(&g, "q").unwrap().plate.check, "No page takes a side yet: set for or against on the map.");
    let s = Sides::build(&g, "q2").unwrap();
    assert_eq!(s.cruxes.len(), 1);
    assert!(s.cruxes[0].for_.is_empty() && s.cruxes[0].against.is_empty());
    assert_eq!(s.plate.check, "No page takes a side yet: set for or against on the map.");
}
