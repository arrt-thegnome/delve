//! Unit tests for full-text, `sources:`, and structured-filter search (`src/search.rs`).

use std::fs;

use crate::graph;
use crate::search::{search, MatchWhere};
use crate::testdir::TestDir;

fn fixture(name: &str) -> (graph::Graph, TestDir) {
    let dir = TestDir::new(name);
    let pages = dir.join("pages");
    fs::create_dir_all(&pages).unwrap();
    fs::write(dir.join("README.md"), "# Library\n\n- [[work-title]]\n- [[claim-source]]\n- [[claim-body]]\n").unwrap();
    let w = |file: &str, body: &str| fs::write(pages.join(file), body).unwrap();
    w(
        "work-title.md",
        "---\ntitle: Crystallizing Public Opinion\nkind: work\nlabel: DOCUMENTED\nsources:\n  - Boni and Liveright 1923 (read: full)\n---\nFoundational PR text.\n",
    );
    w(
        "claim-source.md",
        "---\ntitle: Engineering Consent\nkind: claim\nlabel: DISPUTED\nsources:\n  - Edward Bernays, Crystallizing Public Opinion (read: summary)\n---\nNotes on early public relations.\n",
    );
    w(
        "claim-body.md",
        "---\ntitle: Mass Media Tactics\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - Unread clipping\n---\nIntro text before **Crystallizing** concepts appear with [[work-title|a link]] and [a ref](https://example.com) in the middle.\n",
    );
    w("group-page.md", "---\ntitle: Advisory Council\nkind: group\nlabel: FALSE\n---\nDisproved council.\n");
    w("question-page.md", "---\ntitle: Did it work?\nkind: question\nstate: open\n---\nOpen question.\n");
    w("position-page.md", "---\ntitle: Regulation stance\nkind: position\n---\nPosition.\n");
    w(
        "hunch-agent.md",
        "---\ntitle: Early hunch\nkind: hunch\nfrom: agent\nmodel: claude/claude-opus-5-5\n---\nSpeculation by agent.\n",
    );
    w("thing-page.md", "---\ntitle: Edward Bernays\nkind: thing\n---\nBiographical stub.\n");
    w("long-note.md", "---\ntitle: Long Essay\nlong: true\n---\nExtended personal note with café and Łukasiewicz.\n");
    (graph::load(&dir), dir)
}

#[test]
fn full_text_and_sources_rank_title_then_sources_then_body_with_snippets() {
    let (g, _dir) = fixture("search-rank");
    let hits = search(&g, "Crystallizing", 50);
    let ids: Vec<&str> = hits.iter().map(|h| h.id.as_str()).collect();
    assert_eq!(ids, vec!["work-title", "claim-source", "claim-body"]);

    assert_eq!(hits[0].where_matched, MatchWhere::Title);
    assert_eq!(hits[0].snippet, None);

    assert_eq!(hits[1].where_matched, MatchWhere::Source);
    let src_snip = hits[1].snippet.as_deref().expect("source hit has snippet");
    assert!(src_snip.contains("Bernays") && src_snip.contains("Crystallizing"), "snippet: {src_snip}");

    assert_eq!(hits[2].where_matched, MatchWhere::Body);
    let body_snip = hits[2].snippet.as_deref().expect("body hit has snippet");
    assert!(body_snip.contains("Crystallizing"), "body snippet: {body_snip}");
    assert!(!body_snip.contains("**") && !body_snip.contains("[[") && !body_snip.contains("https://"), "markdown stripped: {body_snip}");
}

#[test]
fn all_structured_filters_work_standalone_and_combined() {
    let (g, _dir) = fixture("search-filters");
    let ids = |q: &str| -> Vec<String> { search(&g, q, 50).into_iter().map(|h| h.id).collect() };

    // kind: filters (all 8)
    assert_eq!(ids("kind:work"), vec!["work-title"]);
    assert_eq!(ids("kind:group"), vec!["group-page"]);
    assert_eq!(ids("kind:claim"), vec!["claim-source", "claim-body"]);
    assert_eq!(ids("kind:question"), vec!["question-page"]);
    assert_eq!(ids("kind:position"), vec!["position-page"]);
    assert_eq!(ids("kind:hunch"), vec!["hunch-agent"]);
    assert_eq!(ids("kind:thing"), vec!["thing-page"]);
    assert_eq!(ids("kind:note"), vec!["long-note"]);

    // label: filters (all 4)
    assert_eq!(ids("label:documented"), vec!["work-title", "claim-body"]);
    assert_eq!(ids("label:disputed"), vec!["claim-source"]);
    assert_eq!(ids("label:false"), vec!["group-page"]);
    assert!(ids("label:none").contains(&"thing-page".to_string()));
    assert!(!ids("label:none").contains(&"work-title".to_string()));

    // from: filters
    assert_eq!(ids("from:agent"), vec!["hunch-agent"]);
    assert_eq!(ids("from:opus"), vec!["hunch-agent"]);
    assert!(!ids("from:you").contains(&"hunch-agent".to_string()));
    assert!(ids("from:user").contains(&"work-title".to_string()));

    // weak: filters
    assert_eq!(ids("weak:yes"), vec!["claim-body"]);
    assert_eq!(ids("weak:true"), vec!["claim-body"]);
    assert_eq!(ids("weak:1"), vec!["claim-body"]);
    assert!(!ids("weak:no").contains(&"claim-body".to_string()));
    assert!(ids("weak:false").contains(&"work-title".to_string()));

    // Combined filters + free-text (AND semantics, case-insensitive)
    assert_eq!(ids("KIND:CLAIM LABEL:DOCUMENTED Crystallizing"), vec!["claim-body"]);
    assert_eq!(ids("kind:work weak:no"), vec!["work-title"]);
    assert!(ids("kind:work weak:yes").is_empty());

    // Filter-only hits include concise metadata summary snippet.
    let work_hit = &search(&g, "kind:work", 10)[0];
    assert_eq!(work_hit.where_matched, MatchWhere::Filter);
    assert!(work_hit.snippet.as_deref().unwrap_or("").contains("work"));
}

#[test]
fn sources_prefix_unknown_filters_and_unicode_body_snippets_behave_cleanly() {
    let (g, _dir) = fixture("search-edge");
    let ids = |q: &str| -> Vec<String> { search(&g, q, 50).into_iter().map(|h| h.id).collect() };

    // sources: restricts to t.sources only (does NOT match Edward Bernays title page).
    let src_hits = search(&g, "sources:Bernays", 50);
    assert_eq!(src_hits.len(), 1);
    assert_eq!(src_hits[0].id, "claim-source");
    assert_eq!(src_hits[0].where_matched, MatchWhere::Source);

    // Unknown or malformed filter values return 0 hits cleanly.
    for bad in ["kind:bogus", "label:maybe", "weak:sometimes", "kind:", "label:", "from:", "weak:", "sources:", "weak:yes weak:no"] {
        assert!(ids(bad).is_empty(), "malformed filter '{bad}' must return 0 hits");
    }

    // Accent folding + multibyte UTF-8 body snippet never panics.
    let accent_hits = search(&g, "lukasiewicz cafe", 10);
    assert_eq!(accent_hits.len(), 1);
    assert_eq!(accent_hits[0].id, "long-note");
    assert_eq!(accent_hits[0].where_matched, MatchWhere::Body);
    assert!(accent_hits[0].snippet.as_deref().unwrap_or("").contains("Łukasiewicz"));

    // Graph::find_hits stays title/id/subject only; Ctrl+N adds aka: names on top through find_with_aka.
    let title_only: Vec<&str> = g.find_hits("Crystallizing", 50).into_iter().map(|(t, _)| t.id.as_str()).collect();
    assert_eq!(title_only, vec!["work-title"]);
}

#[test]
fn punctuation_only_queries_return_empty_and_dictated_filters_parse() {
    let (g, _dir) = fixture("search-dictated-punct");
    let ids = |q: &str| -> Vec<String> { search(&g, q, 50).into_iter().map(|h| h.id).collect() };

    // Punctuation-only queries must return 0 hits, never the whole library.
    for punct in ["\"", "-", "#", "(", "—", "..."] {
        assert!(ids(punct).is_empty(), "punctuation-only query '{punct}' must return 0 hits");
    }

    // Dictated filters: a space after the colon and trailing sentence punctuation.
    assert_eq!(ids("kind: work"), vec!["work-title"]);
    assert_eq!(ids("kind: work."), vec!["work-title"]);
    assert_eq!(ids("label:disputed."), vec!["claim-source"]);
    assert_eq!(ids("label: disputed;"), vec!["claim-source"]);
    assert_eq!(ids("from: agent,"), vec!["hunch-agent"]);
    assert_eq!(ids("weak: yes."), vec!["claim-body"]);
    assert_eq!(ids("sources: Bernays."), vec!["claim-source"]);

    // Trailing bare filter key followed by another filter key or nothing stays invalid (0 hits).
    assert!(ids("kind:").is_empty());
    assert!(ids("kind: label:documented").is_empty());
    assert!(ids("kind: bogus.").is_empty());
}

/// Step 7.5a: a page's `aka:` names (comma-separated) match as its title
/// does, in the title bucket, and the hit says which name matched; a page
/// with no `aka:` isn't found by a word only an aka holds. `kind:person`
/// keeps person pages only.
#[test]
fn aka_names_match_like_a_title_and_kind_person_filters() {
    let dir = TestDir::new("search-aka");
    let pages = dir.join("pages");
    fs::create_dir_all(&pages).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    let w = |file: &str, body: &str| fs::write(pages.join(file), body).unwrap();
    w("edward-bernays.md", "---\ntitle: Edward L. Bernays\nkind: person\nwhen: 1891–1995\naka: Bernays, Eddie Bernays\n---\nA publicist.\n");
    w("bernays-plain.md", "---\ntitle: Bernays family\n---\nA family.\n");
    w("ivy-lee.md", "---\ntitle: Ivy Lee\nkind: person\nwhen: 1877–1934\n---\nAnother publicist.\n");
    w("cpi.md", "---\ntitle: Committee on Public Information\nkind: group\nwhere: Washington\n---\nA wartime body.\n");
    let g = graph::load(&dir);

    let hits = search(&g, "Eddie", 50);
    let ids: Vec<&str> = hits.iter().map(|h| h.id.as_str()).collect();
    assert_eq!(ids, vec!["edward-bernays"], "only the aka holds Eddie: {hits:#?}");
    assert_eq!(hits[0].where_matched, MatchWhere::Title);
    assert_eq!(hits[0].bucket, 0, "an aka is a title-bucket hit");
    assert_eq!(hits[0].snippet.as_deref(), Some("aka: Eddie Bernays"));

    // A word in a title and an aka finds both; the title's hit is unchanged.
    let hits = search(&g, "Bernays", 50);
    let plain = hits.iter().find(|h| h.id == "bernays-plain").unwrap_or_else(|| panic!("{hits:#?}"));
    assert_eq!((plain.where_matched, plain.snippet.as_deref()), (MatchWhere::Title, None));
    assert!(hits.iter().any(|h| h.id == "edward-bernays" && h.bucket == 0), "{hits:#?}");

    let kinds: Vec<String> = search(&g, "kind:person", 50).into_iter().map(|h| h.id).collect();
    assert_eq!(kinds, vec!["edward-bernays", "ivy-lee"]);
    let kinds: Vec<String> = search(&g, "kind:person Eddie", 50).into_iter().map(|h| h.id).collect();
    assert_eq!(kinds, vec!["edward-bernays"]);
}

/// A find result's snippet shows a `[name.md](name.md)` page link as the
/// page's title (polish 3c).
#[test]
fn a_body_snippet_shows_a_page_links_title() {
    let (_g, dir) = fixture("search-page-link");
    fs::write(dir.join("pages/linker.md"), "---\ntitle: Linker\n---\nRead [work-title.md](work-title.md) with zebrafish care.\n").unwrap();
    let g = graph::load(&dir);
    let hit = search(&g, "zebrafish", 10).into_iter().find(|h| h.id == "linker").expect("the body matches");
    assert_eq!(hit.snippet.as_deref(), Some("Read Crystallizing Public Opinion with zebrafish care."));
}

/// Review of 10.2a-1: a file line `![[name]]` reads as its name in a
/// snippet, with no `!` left in front, and a lone `!` stays.
#[test]
fn a_file_line_reads_as_its_name_in_a_snippet() {
    assert_eq!(super::strip_markdown("The figure: ![[fig3.png]] shows it."), "The figure: fig3.png shows it.");
    assert_eq!(super::strip_markdown("Wow! [[work-title|a link]]"), "Wow! a link");
}
