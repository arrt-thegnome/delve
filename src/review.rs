//! What an agent changed in a thought, said in words for the notes pane:
//! links, labels, sources and title from the frontmatter, and the text line
//! by line.

use std::collections::HashSet;

use crate::graph::{Graph, Label};
use crate::write;

/// One row of the review list (Ctrl+R): the page that writes the label, the
/// other end for a link's label, and the label. Moved here from the window
/// (brief W, Nov 30 2026) so the phone lists the same rows by the same rules.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ReviewRow {
    pub page: String,
    pub other: Option<String>,
    pub label: Label,
    /// The model that set it, when its label names one.
    pub model: Option<String>,
    /// A merge proposal (`Graph::merges`), not a label: `page` is DROP,
    /// `other` KEEP, `label` none. Drawn as a link's row, "DROP → KEEP",
    /// with MERGE where a label goes. Enter confirms the merge
    /// (`write::confirm_merge`, one undo step), Delete takes the mark away
    /// (`write::remove_merge`). False on every label's row.
    pub merge: bool,
    /// A page an agent made that waits for Keep (`from: agent`), with no
    /// label of its own still waiting: `page` its id, `other` none, `label`
    /// the page's own label, in THE REST. Drawn with KEEP where a label
    /// goes. Enter keeps it (`write::accept`), Delete puts it back
    /// (`write::put_back_page`), each one undo step. False on every other
    /// row (Dec 3 2026).
    pub keep: bool,
    /// Which group of the list it's in (`Group`, the first that fits).
    pub group: Group,
}

/// The review list's groups, in the list's order: the riskiest labels first,
/// then the rest, then the merges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub enum Group {
    /// An agent's FALSE: the strongest claim.
    False,
    /// DOCUMENTED on a page whose sources weren't read (`reads::is_weak`);
    /// a link's row when the page that writes it is.
    Weak,
    Disputed,
    /// DOCUMENTED with a read, and anything else.
    Rest,
    /// A merge proposal.
    Merge,
}

impl Group {
    pub const ALL: [Group; 5] = [Group::False, Group::Weak, Group::Disputed, Group::Rest, Group::Merge];

    /// Its heading's words, in capitals.
    pub fn heading(self) -> &'static str {
        match self {
            Group::False => "FALSE",
            Group::Weak => "WEAK READ",
            Group::Disputed => "DISPUTED",
            Group::Rest => "THE REST",
            Group::Merge => "MERGES",
        }
    }
}

/// The review list's rows: every label an agent set that hasn't been
/// confirmed (on pages and links whose ends exist), each page an agent made
/// that waits for Keep with none of its own labels waiting (`keep`, in the
/// rest), then the merges agents proposed, in `Group` order: FALSE, weak
/// read, DISPUTED, the rest, merges. A row is in the first group that fits.
/// Inside a group, by page in title order, a page's own label before its
/// links'.
pub fn rows(graph: &Graph) -> Vec<ReviewRow> {
    let title = |id: &str| graph.get(id).map(|t| t.title.to_lowercase()).unwrap_or_default();
    let mut rows: Vec<ReviewRow> = graph
        .review()
        .into_iter()
        .filter(|(page, other)| graph.get(page).is_some() && other.as_ref().is_none_or(|o| graph.get(o).is_some()))
        .map(|(page, other)| {
            let (label, model) = match &other {
                None => graph.get(&page).map(|t| (t.label, t.label_model.clone())).unwrap_or((Label::None, None)),
                Some(other) => graph
                    .links
                    .iter()
                    .find(|l| l.label_by_agent && ((l.from == page && &l.to == other) || (&l.from == other && l.to == page)))
                    .map(|l| (l.label, l.label_model.clone()))
                    .unwrap_or((Label::None, None)),
            };
            let group = group_of(graph, &page, label);
            ReviewRow { page, other, label, model, merge: false, keep: false, group }
        })
        .collect();
    // Pages an agent made that wait for Keep, once none of their own labels
    // wait: one row each, KEEP, in the rest.
    let labelled: HashSet<String> = rows.iter().map(|r| r.page.clone()).collect();
    rows.extend(graph.thoughts.values().filter(|t| t.proposed && !labelled.contains(&t.id)).map(|t| ReviewRow {
        page: t.id.clone(),
        other: None,
        label: t.label,
        model: t.label_model.clone(),
        merge: false,
        keep: true,
        group: Group::Rest,
    }));
    // Merge proposals, after the labels: "DROP → KEEP", merge.
    rows.extend(graph.merges().into_iter().map(|(drop, mark)| ReviewRow { page: drop, other: Some(mark.keep), label: Label::None, model: mark.model, merge: true, keep: false, group: Group::Merge }));
    rows.sort_by_cached_key(|r| (r.group, title(&r.page), r.page.clone(), r.other.is_some(), r.other.as_deref().map(title).unwrap_or_default()));
    rows
}

/// A label row's group, the first that fits: FALSE, weak (the page that
/// writes it), DISPUTED, the rest.
fn group_of(graph: &Graph, page: &str, label: Label) -> Group {
    if label == Label::False {
        Group::False
    } else if graph.get(page).is_some_and(crate::reads::is_weak) {
        Group::Weak
    } else if label == Label::Disputed {
        Group::Disputed
    } else {
        Group::Rest
    }
}

/// Each non-empty group with its rows, counted, in the list's order.
pub fn group_counts(rows: &[ReviewRow]) -> Vec<(Group, usize)> {
    Group::ALL.into_iter().map(|g| (g, rows.iter().filter(|r| r.group == g).count())).filter(|(_, n)| *n > 0).collect()
}

/// What waits, counted, as the review list's heading says it: "3 LABELS AN
/// AGENT SET", then "· 1 MERGE" when merges wait too, then "· 743 PAGES TO
/// KEEP" for the pages an agent made (Dec 3 2026). Whichever comes first
/// says what it is in full: "1 MERGE AN AGENT PROPOSED", "743 PAGES AN
/// AGENT MADE". `sep` goes between them.
pub fn count_words(rows: &[ReviewRow], sep: &str) -> String {
    let merges = rows.iter().filter(|r| r.merge).count();
    let pages = rows.iter().filter(|r| r.keep).count();
    let labels = rows.len() - merges - pages;
    let s = |n: usize| if n == 1 { "" } else { "S" };
    let mut parts = Vec::new();
    if labels > 0 || (merges == 0 && pages == 0) {
        parts.push(format!("{labels} LABEL{} AN AGENT SET", s(labels)));
    }
    if merges > 0 {
        parts.push(if parts.is_empty() { format!("{merges} MERGE{} AN AGENT PROPOSED", s(merges)) } else { format!("{merges} MERGE{}", s(merges)) });
    }
    if pages > 0 {
        parts.push(if parts.is_empty() { format!("{pages} PAGE{} AN AGENT MADE", s(pages)) } else { format!("{pages} PAGE{} TO KEEP", s(pages)) });
    }
    parts.join(sep)
}

/// Markdown lines saying what changed from `before` to `after`. `title`
/// names a thought by id. Empty when nothing a reader would see changed.
pub fn describe(before: &str, after: &str, title: impl Fn(&str) -> String) -> Vec<String> {
    let (Some((old, old_body)), Some((new, new_body))) = (write::fields(before), write::fields(after)) else {
        return vec!["- The file can't be compared (its frontmatter is broken); git has both versions.".into()];
    };
    let get = |fields: &[(String, Vec<String>)], key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_default();
    let mut keys: Vec<String> = old.iter().chain(new.iter()).map(|(k, _)| k.clone()).collect();
    keys.dedup();
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for key in keys {
        if seen.contains(&key) || key == "status" {
            continue;
        }
        seen.push(key.clone());
        let (a, b) = (get(&old, &key), get(&new, &key));
        if a == b {
            continue;
        }
        match key.as_str() {
            "title" => out.push(format!("- Renamed from \"{}\"", a.join(" "))),
            "label" => out.push(format!("- Its label: **{}** → **{}**", word(&a), word(&b))),
            "question" => out.push(match b.first().map(|w| w.to_lowercase()).as_deref() {
                Some("open") => "- Made it an open question".into(),
                Some("answered") => "- Marked the question answered".into(),
                _ => "- No longer a question".into(),
            }),
            "sources" => {
                for (n, source) in b.iter().enumerate() {
                    if !a.contains(source) {
                        out.push(format!("- Source {} added: {source}", n + 1));
                    }
                }
                for source in a.iter().filter(|s| !b.contains(s)) {
                    out.push(format!("- Source taken out: ~~{source}~~"));
                }
            }
            "parents" | "children" | "jumps" => {
                let role = match key.as_str() {
                    "parents" => "a parent",
                    "children" => "a child",
                    _ => "a jump",
                };
                for item in &b {
                    let (id, label, numbers, said) = link(item, &key);
                    match a.iter().find(|i| link(i, &key).0 == id) {
                        None => out.push(format!("- Linked to **{}** as {role}{}", title(id), link_detail(&said, label, numbers))),
                        Some(old_item) if old_item != item => {
                            let (_, old_label, old_numbers, old_said) = link(old_item, &key);
                            out.push(format!("- Link to **{}**: {} → {}", title(id), link_words(&old_said, old_label, old_numbers), link_words(&said, label, numbers)));
                        }
                        Some(_) => {}
                    }
                }
                for item in &a {
                    let id = link(item, &key).0;
                    if !b.iter().any(|i| link(i, &key).0 == id) {
                        out.push(format!("- Unlinked **{}** (was {role})", title(id)));
                    }
                }
            }
            _ => out.push(format!("- {key}: {} → {}", a.join(", "), b.join(", "))),
        }
    }
    let text = lines_changed(&old_body, &new_body);
    if !text.is_empty() {
        out.push(String::new());
        out.push("**The text:**".into());
        out.push(String::new());
        out.extend(text);
    }
    out
}

fn word(items: &[String]) -> String {
    items.first().map(|w| w.to_uppercase()).unwrap_or_else(|| "none".into())
}

/// id, label, source numbers and the other words of a link line, each part
/// by what it is (review of 7.1b: the words before the label, such as
/// `influence | own-words` or `funds | when 1973–`, were read as the label
/// and the sources). The other words come joined by " · ". `crux` is
/// worded from the page the line is on (step 7.6a): on a question's
/// `children:`, `crux of this question`; on a crux's `parents:`, `a crux
/// of it`.
fn link<'a>(item: &'a str, key: &str) -> (&'a str, &'a str, &'a str, String) {
    let mut parts = item.split('|').map(str::trim);
    let id = parts.next().unwrap_or("").trim_end_matches(".md");
    let (mut label, mut numbers, mut said) = ("", "", Vec::new());
    for part in parts.filter(|p| !p.is_empty()) {
        if crate::graph::parse_label_by(part).is_some() {
            label = part;
        } else if part.chars().all(|c| c.is_ascii_digit() || c == ',' || c == ' ') {
            numbers = part;
        } else if part.eq_ignore_ascii_case("crux") && key != "jumps" {
            said.push(crate::wording::crux_said(key == "children"));
        } else {
            said.push(part);
        }
    }
    (id, label, numbers, said.join(" · "))
}

fn link_detail(said: &str, label: &str, numbers: &str) -> String {
    let mut out = if said.is_empty() { String::new() } else { format!(", {said}") };
    match (label.is_empty(), numbers.is_empty(), said.is_empty()) {
        // As before the review: a line with no label says nothing more.
        (true, _, true) | (true, true, false) => {}
        (true, false, false) => out.push_str(&format!(", no label, sources {numbers}")),
        (false, true, _) => out.push_str(&format!(", **{}**", label.to_uppercase())),
        (false, false, _) => out.push_str(&format!(", **{}**, sources {numbers}", label.to_uppercase())),
    }
    out
}

fn link_words(said: &str, label: &str, numbers: &str) -> String {
    // Bold, so the label word gets its colour.
    let label = if label.is_empty() { "no label".to_string() } else { format!("**{}**", label.to_uppercase()) };
    let label = if said.is_empty() { label } else { format!("{said} · {label}") };
    if numbers.is_empty() { label } else { format!("{label} (sources {numbers})") }
}

/// The text's added and removed lines, as list lines: added ones marked +,
/// removed ones struck through. Unchanged lines are left out.
fn lines_changed(before: &str, after: &str) -> Vec<String> {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();
    if a == b {
        return Vec::new();
    }
    // Too long to compare line by line cheaply: say so instead.
    if a.len() * b.len() > 250_000 {
        return vec!["- The whole text was rewritten (too long to compare here; git shows it).".into()];
    }
    // Longest common subsequence, then walk it.
    let mut common = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            common[i][j] = if a[i] == b[j] { common[i + 1][j + 1] + 1 } else { common[i + 1][j].max(common[i][j + 1]) };
        }
    }
    let shown = |line: &str| {
        let line = line.trim();
        line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).unwrap_or(line).trim_start_matches('#').trim().to_string()
    };
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            i += 1;
            j += 1;
        } else if j < b.len() && (i == a.len() || common[i][j + 1] >= common[i + 1][j]) {
            if !b[j].trim().is_empty() {
                out.push(format!("- **+** {}", shown(b[j])));
            }
            j += 1;
        } else {
            if !a[i].trim().is_empty() {
                out.push(format!("- ~~{}~~", shown(a[i])));
            }
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch library for the order: FALSE, weak, DISPUTED, the rest
    /// (read in full), links of each kind, and a merge.
    fn order_library(name: &str) -> crate::testdir::TestDir {
        let dir = crate::testdir::TestDir::unmade(&format!("review-order-{name}"));
        let pages = dir.join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n\nThe root.\n").unwrap();
        let full = "sources:\n  - The record (read: full)\n";
        let files = [
            ("topic", "title: Topic\nparents:\n  - library\nchildren:\n  - false-one\n  - weak-one\n  - disputed-one\n  - rest-a\n  - rest-b\n  - drop-me".to_string()),
            ("false-one", format!("title: False one\nkind: claim\nlabel: agent: FALSE\n{full}")),
            ("weak-one", "title: Weak one\nkind: claim\nlabel: agent: DOCUMENTED\nsources:\n  - A book, p. 3\njumps:\n  - rest-b | agent: DISPUTED".to_string()),
            ("disputed-one", format!("title: Disputed one\nkind: claim\nlabel: agent: DISPUTED\n{full}")),
            ("rest-a", format!("title: Rest a\nkind: claim\nlabel: agent: DOCUMENTED\n{full}")),
            ("rest-b", format!("title: Rest b\nkind: claim\nlabel: agent: DOCUMENTED\n{full}jumps:\n  - rest-a | agent: DOCUMENTED")),
            ("drop-me", "title: Drop me\nkind: hunch\nmerge: agent: rest-a".to_string()),
        ];
        for (id, front) in files {
            std::fs::write(pages.join(format!("{id}.md")), format!("---\n{front}\n---\nText.\n")).unwrap();
        }
        dir
    }

    /// Where (page, other) sits in `rows`.
    fn at(rows: &[ReviewRow], page: &str, other: Option<&str>) -> usize {
        rows.iter().position(|r| r.page == page && r.other.as_deref() == other).unwrap_or_else(|| panic!("no row {page} {other:?} in {rows:?}"))
    }

    fn keys(rows: &[ReviewRow]) -> Vec<(Group, String)> {
        rows.iter().map(|r| (r.group, format!("{}{}", r.page, r.other.as_deref().map(|o| format!(" > {o}")).unwrap_or_default()))).collect()
    }

    /// Order: FALSE, weak read, DISPUTED, the rest, then merges.
    #[test]
    fn the_review_list_puts_the_riskiest_first() {
        let dir = order_library("order");
        let graph = crate::graph::load(&dir);
        assert!(graph.problems.is_empty(), "{:?}", graph.problems);
        let rows = rows(&graph);
        // A FALSE row comes before a weak-read row.
        assert!(at(&rows, "false-one", None) < at(&rows, "weak-one", None), "{:?}", keys(&rows));
        // A weak-read row comes before a DISPUTED row.
        assert!(at(&rows, "weak-one", None) < at(&rows, "disputed-one", None), "{:?}", keys(&rows));
        // A DISPUTED row comes before a DOCUMENTED row with a full read.
        assert!(at(&rows, "disputed-one", None) < at(&rows, "rest-a", None), "{:?}", keys(&rows));
        // A link's row is Weak read when the page that writes its label is weak.
        assert_eq!(rows[at(&rows, "weak-one", Some("rest-b"))].group, Group::Weak);
        // Inside a group, rows keep title order, a page's own label before its links'.
        let rest: Vec<String> = keys(&rows).into_iter().filter(|(g, _)| *g == Group::Rest).map(|(_, k)| k).collect();
        assert_eq!(rest, ["rest-a", "rest-b", "rest-b > rest-a"]);
        // Merges come after every label row.
        let merge = rows.iter().position(|r| r.merge).unwrap();
        assert!(merge == rows.len() - 1 && rows[merge].group == Group::Merge, "{:?}", keys(&rows));
        // The groups never go back: the list is in group order.
        assert!(rows.windows(2).all(|w| w[0].group <= w[1].group), "{:?}", keys(&rows));
        assert_eq!(Group::ALL.map(Group::heading), ["FALSE", "WEAK READ", "DISPUTED", "THE REST", "MERGES"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A scratch library for page rows: a page an agent made with no label
    /// waiting, one with its own label waiting, and one of the user.
    fn pages_library(name: &str) -> crate::testdir::TestDir {
        let dir = crate::testdir::TestDir::unmade(&format!("review-pages-{name}"));
        let pages = dir.join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n\nThe root.\n").unwrap();
        let files = [
            ("topic", "title: Topic\nparents:\n  - library"),
            ("made", "title: Made\nkind: claim\nfrom: agent\nlabel: DISPUTED\nparents:\n  - topic"),
            ("made-labelled", "title: Made labelled\nkind: claim\nfrom: agent\nlabel: agent: DOCUMENTED\nparents:\n  - topic"),
            ("users", "title: User's\nkind: claim\nlabel: DOCUMENTED\nparents:\n  - topic"),
        ];
        for (id, front) in files {
            std::fs::write(pages.join(format!("{id}.md")), format!("---\n{front}\n---\nText.\n")).unwrap();
        }
        dir
    }

    /// Ctrl+R lists every page an agent made that waits for Keep (the user,
    /// Dec 3 2026); one assertion per case in the brief.
    #[test]
    fn a_page_an_agent_made_waits_in_the_list() {
        let dir = pages_library("rows");
        let graph = crate::graph::load(&dir);
        assert!(graph.problems.is_empty(), "{:?}", graph.problems);
        let rows = rows(&graph);
        // A page from an agent with no label waiting is a row, keep true, in THE REST.
        let made: Vec<&ReviewRow> = rows.iter().filter(|r| r.page == "made").collect();
        assert_eq!(made, [&ReviewRow { page: "made".into(), other: None, label: Label::Disputed, model: None, merge: false, keep: true, group: Group::Rest }], "{rows:?}");
        // A page from an agent with a label waiting has its label row and no page row.
        let labelled: Vec<(bool, Label)> = rows.iter().filter(|r| r.page == "made-labelled").map(|r| (r.keep, r.label)).collect();
        assert_eq!(labelled, [(false, Label::Documented)], "{rows:?}");
        // A page the user made (not proposed) never has a page row.
        assert!(!rows.iter().any(|r| r.keep && r.page != "made"), "{rows:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_count_says_labels_merges_and_pages() {
        let row = |merge: bool, keep: bool| ReviewRow { page: "a".into(), other: merge.then(|| "b".to_string()), label: Label::None, model: None, merge, keep, group: if merge { Group::Merge } else { Group::Rest } };
        let (label, merge, page) = (row(false, false), row(true, false), row(false, true));
        let all = [label.clone(), label.clone(), merge.clone(), page.clone(), page.clone(), page.clone()];
        assert_eq!(count_words(&all, " · "), "2 LABELS AN AGENT SET · 1 MERGE · 3 PAGES TO KEEP");
        assert_eq!(count_words(&[page.clone(), page.clone(), page.clone()], " · "), "3 PAGES AN AGENT MADE");
        assert_eq!(count_words(&[label.clone(), page.clone()], " · "), "1 LABEL AN AGENT SET · 1 PAGE TO KEEP");
    }

    #[test]
    fn changes_are_said_in_words() {
        let before = "---\ntitle: Macy\nlabel: documented\nsources:\n  - Transactions (1950)\nchildren:\n  - fremont | disputed\n  - bateson\n---\nThe conferences.\n\n- **DOCUMENTED:** ten meetings [1]\n";
        let after = "---\ntitle: Macy conferences\nlabel: disputed\nstatus: proposed\nsources:\n  - Transactions (1950)\n  - Heims (1991), p. 12\nchildren:\n  - fremont | documented | 2\n  - mead\n---\nThe conferences.\n\n- **DOCUMENTED:** ten meetings, 1946–53 [1]\n";
        let said = describe(before, after, |id| id.to_uppercase());
        let all = said.join("\n");
        assert!(all.contains("Renamed from \"Macy\""));
        assert!(all.contains("Its label: **DOCUMENTED** → **DISPUTED**"));
        assert!(all.contains("Source 2 added: Heims (1991), p. 12"));
        assert!(all.contains("Link to **FREMONT**: **DISPUTED** → **DOCUMENTED** (sources 2)"));
        assert!(all.contains("Linked to **MEAD** as a child"));
        assert!(all.contains("Unlinked **BATESON** (was a child)"));
        assert!(all.contains("- **+** **DOCUMENTED:** ten meetings, 1946–53 [1]"));
        assert!(all.contains("- ~~**DOCUMENTED:** ten meetings [1]~~"));
        assert!(!all.contains("status"), "proposed is shown elsewhere");
        assert!(describe(before, before, |id| id.into()).is_empty());
    }

    #[test]
    fn a_ties_and_an_influences_words_are_said_apart_from_the_label() {
        // Review of 7.1b: words before the label aren't the label, and the
        // span isn't source numbers.
        let before = "---\ntitle: A\nchildren:\n  - b | DISPUTED | 1\n---\n";
        let after = "---\ntitle: A\nchildren:\n  - b | funds | steers | when 1973– | agent: DOCUMENTED | 1, 2\n  - c | funds | when 1980 | 2\n  - d | influence | own-words | via money | pushed | DISPUTED | 1\n---\n";
        let said = describe(before, after, |id| id.to_uppercase()).join("\n");
        assert!(said.contains("- Link to **B**: **DISPUTED** (sources 1) → funds · steers · when 1973– · **AGENT: DOCUMENTED** (sources 1, 2)"), "{said}");
        assert!(said.contains("- Linked to **C** as a child, funds · when 1980, no label, sources 2"), "{said}");
        assert!(said.contains("- Linked to **D** as a child, influence · own-words · via money · pushed, **DISPUTED**, sources 1"), "{said}");
        assert!(!said.contains("sources when") && !said.contains("**FUNDS**") && !said.contains("**INFLUENCE**"), "{said}");
        // Step 7.5b: a person's words, span and role read the same way.
        let after = "---\ntitle: A\nparents:\n  - cpi | served | when 1917–1919 | as head of the export service | agent: DOCUMENTED | 1\nchildren:\n  - w | authored | 2\n---\n";
        let said = describe("---\ntitle: A\n---\n", after, |id| id.to_uppercase()).join("\n");
        assert!(said.contains("served · when 1917–1919 · as head of the export service, **AGENT: DOCUMENTED**, sources 1"), "{said}");
        assert!(said.contains("- Linked to **W** as a child, authored, no label, sources 2"), "{said}");
        // Step 7.6a: a crux, worded from the page the line is on.
        let said = describe("---\ntitle: Q\n---\n", "---\ntitle: Q\nchildren:\n  - c | crux\n---\n", |id| id.to_uppercase()).join("\n");
        assert!(said.contains("- Linked to **C** as a child, crux of this question"), "{said}");
        let said = describe("---\ntitle: C\n---\n", "---\ntitle: C\nparents:\n  - q | crux\n---\n", |id| id.to_uppercase()).join("\n");
        assert!(said.contains("- Linked to **Q** as a parent, a crux of it"), "{said}");
    }

    #[test]
    fn questions_are_said_in_words() {
        let plain = "---\ntitle: Same god?\nlabel: DOCUMENTED\n---\n";
        let open = "---\ntitle: Same god?\nquestion: open\nstatus: proposed\n---\n";
        let answered = "---\ntitle: Same god?\nquestion: answered\nstatus: proposed\n---\n";
        let said = describe(plain, open, |id| id.into()).join("\n");
        assert!(said.contains("- Made it an open question"), "{said}");
        assert!(said.contains("Its label: **DOCUMENTED** → **none**"), "{said}");
        assert_eq!(describe(open, answered, |id| id.into()), vec!["- Marked the question answered"]);
        assert_eq!(describe(answered, "---\ntitle: Same god?\n---\n", |id| id.into()), vec!["- No longer a question"]);
    }
}
