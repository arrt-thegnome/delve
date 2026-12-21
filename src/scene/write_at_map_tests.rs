//! The mapping alone (plan 9.3d): raw bodies drawn by the real renderer
//! (`wiki::marked`, then `TextEngine::markdown`, as the notes draw them),
//! a word clicked in what's drawn, and where writing opens in the raw.

use super::*;
use crate::text::TextEngine;

/// The test library's graph (Kid, Jump, Topic, ...).
fn graph() -> (Graph, delve::testdir::TestDir) {
    let (scene, dir) = caps::test_scene("write-at-map", 560.0, 480.0);
    (scene.graph.clone(), dir)
}

/// `raw` as the notes draw it: each piece's text.
fn drawn(graph: &Graph, raw: &str) -> Vec<String> {
    let (marked, _) = wiki::marked(graph, raw);
    let mut engine = TextEngine::new();
    engine.markdown(&marked, 900.0, 16.0, &Theme::dark()).iter().map(|p| joined(&p.lines)).collect()
}

/// Where a double-click on the `n`th (from 0) drawn `word` opens in `raw`.
fn click(graph: &Graph, raw: &str, word: &str, n: usize) -> Spot {
    let shown = drawn(graph, raw);
    let hits: Vec<(usize, Range<usize>)> = shown.iter().enumerate().flat_map(|(b, t)| words(t).into_iter().filter(|(w, _)| w == word).map(move |(_, r)| (b, r))).collect();
    let (block, at) = hits.get(n).cloned().unwrap_or_else(|| panic!("{word:?} #{n} drawn in {shown:?}"));
    spot(graph, raw, &shown, block, at)
}

/// The raw text with the spot written as `§`.
fn at(raw: &str, spot: Spot) -> String {
    let r = spot.range();
    format!("{}§{}", &raw[..r.start], &raw[r.end..])
}

#[test]
fn the_second_of_three() {
    let (g, _d) = graph();
    let raw = "the cat and the dog and the bird";
    assert_eq!(at(raw, click(&g, raw, "the", 1)), "the cat and § dog and the bird");
    assert_eq!(at(raw, click(&g, raw, "the", 2)), "the cat and the dog and § bird");
}

#[test]
fn after_links_and_inside_their_words() {
    let (g, _d) = graph();
    let raw = "See [[Kid]] after. Read [the page](kid.md) later, [a site](https://example.org/the) then.";
    assert_eq!(at(raw, click(&g, raw, "Kid", 0)), "See [[§]] after. Read [the page](kid.md) later, [a site](https://example.org/the) then.");
    assert_eq!(at(raw, click(&g, raw, "after", 0)), "See [[Kid]] §. Read [the page](kid.md) later, [a site](https://example.org/the) then.");
    assert_eq!(at(raw, click(&g, raw, "page", 0)), "See [[Kid]] after. Read [the §](kid.md) later, [a site](https://example.org/the) then.");
    assert_eq!(at(raw, click(&g, raw, "then", 0)), "See [[Kid]] after. Read [the page](kid.md) later, [a site](https://example.org/the) §.");
    // (The `the` in the web link's target isn't drawn, so it isn't counted.)
    assert_eq!(click(&g, raw, "the", 0), Spot::Word(25..28));
}

#[test]
fn emphasis_marks_stay_outside() {
    let (g, _d) = graph();
    let raw = "Some **bold**, *italic*, _under_ and ~~struck~~ words.";
    assert_eq!(at(raw, click(&g, raw, "bold", 0)), "Some **§**, *italic*, _under_ and ~~struck~~ words.");
    assert_eq!(at(raw, click(&g, raw, "under", 0)), "Some **bold**, *italic*, _§_ and ~~struck~~ words.");
    assert_eq!(at(raw, click(&g, raw, "struck", 0)), "Some **bold**, *italic*, _under_ and ~~§~~ words.");
}

#[test]
fn lists_quotes_headings_and_after_code() {
    let (g, _d) = graph();
    let raw = "## Head one\n\n1. one two\n2. two three\n\n- one\n\n> two\n\n```text\none two\n```\n\nAfter one.";
    assert_eq!(at(raw, click(&g, raw, "one", 0)), raw.replacen("Head one", "Head §", 1));
    assert_eq!(at(raw, click(&g, raw, "two", 1)), raw.replacen("2. two", "2. §", 1));
    assert_eq!(at(raw, click(&g, raw, "one", 2)), raw.replacen("- one", "- §", 1));
    assert_eq!(at(raw, click(&g, raw, "two", 2)), raw.replacen("> two", "> §", 1));
    assert_eq!(at(raw, click(&g, raw, "one", 4)), raw.replacen("After one", "After §", 1));
}

#[test]
fn non_ascii_stays_on_char_boundaries() {
    let (g, _d) = graph();
    let raw = "Un café—très bon, naïve. Don’t.";
    for (word, want) in [("café", "Un §—très bon, naïve. Don’t."), ("très", "Un café—§ bon, naïve. Don’t."), ("Don't", "Un café—très bon, naïve. §.")] {
        let spot = click(&g, raw, word, 0);
        let r = spot.range();
        assert!(raw.is_char_boundary(r.start) && raw.is_char_boundary(r.end), "{word}: {r:?}");
        assert_eq!(at(raw, spot), want);
    }
}

#[test]
fn a_link_shown_as_a_title_maps_to_the_whole_link() {
    let (g, _d) = graph();
    let raw = "See [kid.md](kid.md) now.";
    assert_eq!(drawn(&g, raw), vec!["See Kid now.".to_string()], "reading shows Kid's title");
    assert_eq!(click(&g, raw, "Kid", 0), Spot::Link(4..20));
    assert_eq!(at(raw, click(&g, raw, "now", 0)), "See [kid.md](kid.md) §.");
}

#[test]
fn a_word_the_raw_lacks_goes_to_its_paragraph_then_the_top() {
    let (g, _d) = graph();
    let raw = "First para.\n\nSee [[Kid]]s here.";
    assert_eq!(click(&g, raw, "Kids", 0), Spot::Paragraph(13));
    // An HTML comment draws no piece, so the blocks don't line up: the
    // count runs over the whole body, and a miss goes to the top.
    let raw = "<!-- a comment -->\n\nFirst para.\n\nSee [[Kid]]s here, para.";
    assert_eq!(drawn(&g, raw).len(), 2, "the comment drew nothing");
    assert_eq!(click(&g, raw, "Kids", 0), Spot::Top);
    assert_eq!(at(raw, click(&g, raw, "para", 1)), "<!-- a comment -->\n\nFirst para.\n\nSee [[Kid]]s here, §.");
}

#[test]
fn entities_and_tags_are_not_words() {
    let (g, _d) = graph();
    let raw = "Tom &amp; Jerry <b>amp</b> and `<b>` amp.";
    assert_eq!(at(raw, click(&g, raw, "amp", 0)), "Tom &amp; Jerry <b>§</b> and `<b>` amp.");
    assert_eq!(at(raw, click(&g, raw, "amp", 1)), "Tom &amp; Jerry <b>amp</b> and `<b>` §.");
}

/// `block_ranges` splits as the renderer does: one range per drawn piece.
#[test]
fn blocks_split_as_the_renderer_splits_them() {
    let (g, _d) = graph();
    let raw = "# Title\nA line\ncarried on.\n\n- a\n- b\n  - c\n\n1. x\n2. y\n\n> quote\n> more\n\n```\ncode\n\nstill code\n```\n| a | b |\n|---|---|\n| 1 | 2 |\n\n---\n\nEnd.";
    assert_eq!(block_ranges(raw).len(), drawn(&g, raw).len());
    assert_eq!(&raw[block_ranges(raw)[0].clone()], "# Title");
    assert_eq!(&raw[block_ranges(raw)[1].clone()], "A line\ncarried on.");
}

/// Review of 9.3d: reading draws `<it?>` as text, but the mapping hid it as
/// a tag, so the second drawn `it` mapped to the third raw one. A match
/// counts only when the word is drawn and written the same number of
/// times; otherwise writing opens at the paragraph, never on another word.
#[test]
fn a_word_counted_differently_on_the_two_sides_opens_at_its_paragraph() {
    let (g, _d) = graph();
    let raw = "First.\n\nIs <it?> it, or it?";
    let shown = drawn(&g, raw);
    let its = words(&shown[1]).into_iter().filter(|(w, _)| w == "it").count();
    for n in 0..its {
        let got = click(&g, raw, "it", n);
        assert!(matches!(got, Spot::Paragraph(8)), "drawn `it` #{n} of {its} in {shown:?}: {got:?}");
    }
}

/// The whole-page count, when the blocks don't line up, takes the same
/// rule: a word drawn and written a different number of times over the
/// page opens at the top.
#[test]
fn a_whole_page_count_that_differs_opens_at_the_top() {
    let (g, _d) = graph();
    let raw = "zero it\n\none it\n\ntwo it\n\nthree it";
    // Three drawn blocks against four raw ones (a block reading leaves
    // out), `it` drawn three times and written four: the first drawn `it`
    // would count to the raw "zero it".
    let shown = vec!["one it".to_string(), "two it".to_string(), "three it".to_string()];
    assert_eq!(spot(&g, raw, &shown, 0, 4..6), Spot::Top);
}
