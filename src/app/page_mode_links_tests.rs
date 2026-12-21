//! Page mode's links column, wider and with its sources (polish 5g): its
//! width at the user's window and smaller ones, every title whole, and the
//! sources a link cites on its row's label line.

use super::page_mode_tests::{named, now};
use super::*;
use delve_render::page_cols::LINKS_MIN;

/// The text column's reading width and its margins: `NOTES_MAX_W` (700)
/// and `body_column`'s 48 a side.
const READING: f32 = 700.0 + 2.0 * 48.0;

const PM: &str = "five-eyes-began-as-the-1946-uk-us-signals-intelligence";

/// The page mode shot at the user's window (2548x1402, kept settings), in
/// a test library: the claim under Five Eyes (DISPUTED, sources 1–4) and
/// the three pages beside it, with their titles, and its jump to Tempora
/// (DOCUMENTED, its sources 1 and 2). `kept`: the user's kept
/// sizes (UI and reading 110%, the side panel 460 on the right). Page mode
/// open, no link chosen.
fn five_eyes(name: &str, w: f32, h: f32, kept: bool) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = app(&format!("pm5g-{name}"), w, h);
    let sources = "sources:\n  - One.\n  - Two.\n  - Three.\n  - Four.\n";
    let pages = [
        ("five-eyes", "---\ntitle: Five Eyes\nparents:\n  - topic\n---\nThe alliance.\n".to_string()),
        (PM, format!("---\ntitle: Five Eyes began as the 1946 UK–US signals intelligence agreement (UKUSA)\nkind: claim\nlabel: DISPUTED\nwhen: 1946–1956\n{sources}parents:\n  - five-eyes | DISPUTED | 1, 2, 3, 4\njumps:\n  - tempora | DOCUMENTED | 1, 2\n---\nThe Five Eyes grew out of wartime codebreaking.\n")),
        ("tempora", "---\ntitle: GCHQ's Tempora programme tapped transatlantic cables\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - One.\nparents:\n  - topic\n---\nTapped.\n".into()),
        ("five-eyes-oversight-bodies-signed-a-joint-charter-naming", "---\ntitle: Five Eyes oversight bodies signed a joint charter naming the five countries (2017)\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - One.\nparents:\n  - five-eyes | DOCUMENTED | 1\n---\nA charter.\n".into()),
        ("snowden-called-the-five-eyes-a-supra-national-intelligence", "---\ntitle: Snowden called the Five Eyes a 'supra-national intelligence organisation'\nkind: claim\nlabel: DISPUTED\nsources:\n  - One.\nparents:\n  - five-eyes | DISPUTED | 1\njumps:\n  - snowden-s-2014-european-parliament-testimony-on-gchq-nsa | DOCUMENTED\n---\nSaid.\n".into()),
        ("snowden-s-2014-european-parliament-testimony-on-gchq-nsa", "---\ntitle: Snowden's 2014 European Parliament testimony on GCHQ, NSA partners and 'Release to Five Eyes'\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - One.\nparents:\n  - five-eyes | DOCUMENTED | 1\n---\nTestimony.\n".into()),
    ];
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    if kept {
        app.scene.apply_layout_cfg(delve::layout::LayoutConfig { side_placement: delve::layout::SidePlacement::Right, side_pane_width: 460, ..delve::layout::LayoutConfig::default() });
        app.scene.settings.ui_size = 110;
        app.scene.settings.reading_size = 110;
        app.scene.apply_sizes();
    }
    app.scene.reload();
    app.scene.go("five-eyes", now(), true);
    app.scene.go(PM, now(), true);
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on(), "Enter on the centre opens page mode: {:?}", app.scene.said_text());
    app.scene.frame(&gpu, now());
    Some((app, dir, gpu))
}

/// At the user's window the links column is mock-up A's (480 to 500 px) and
/// the text keeps its reading width and margins; at
/// 1440x900 and 1180x700 the column is at least `LINKS_MIN` and takes
/// none of the text's reading width (in his sizes and the default ones).
#[test]
fn the_links_column_is_mock_up_as_and_the_text_keeps_its_reading_width() {
    let mut widths = Vec::new();
    for (w, h, kept) in [(2548.0, 1402.0, true), (1440.0, 900.0, true), (1440.0, 900.0, false), (1180.0, 700.0, true), (1180.0, 700.0, false)] {
        let Some((app, _dir, _gpu)) = five_eyes(&format!("width-{w}-{kept}"), w, h, kept) else { return };
        let s = app.scene.scale;
        let (links, text) = app.scene.page_columns().expect("page mode's columns");
        let (_, body_w) = app.scene.test_body_column();
        let what = format!("{w}x{h} {}: links {:.0} logical ({:.0} on screen, scale {s}), text {:.0}, reading width {body_w:.0}", if kept { "kept sizes" } else { "default sizes" }, links.w, links.w * s, text.w);
        widths.push(what.clone());
        if w == 1180.0 && kept {
            // (At 110% the window is under 1180 logical px: the links
            // strip, which this build leaves as it is.)
            assert_eq!(links.h, delve_render::page_cols::STRIP_H, "the strip: {what}");
        } else if w == 2548.0 {
            // (Logical px, as the mock-up's are at 100%: at 110% the
            // titles' words grow with the column, so they wrap as there.)
            assert!((480.0..=500.0).contains(&links.w), "mock-up A's column: {what}");
            assert!(text.w >= READING - 0.5 && body_w >= 700.0 - 0.5, "the text keeps its reading width and margins: {what}");
        } else {
            assert!(links.w >= LINKS_MIN - 0.5, "at least LINKS_MIN: {what}");
            let die = links.w + text.w;
            assert!(text.w + 0.5 >= READING.min(die - LINKS_MIN), "the column takes none of the text's reading width: {what}");
        }
    }
    eprintln!("{}", widths.join("\n"));
}

/// In the page mode shot at the user's window every link row's title is
/// drawn whole: no drawn line of a row's title ends in "…".
#[test]
fn at_the_users_window_every_rows_title_is_whole() {
    let Some((app, _dir, _gpu)) = five_eyes("whole", 2548.0, 1402.0, true) else { return };
    let rows = app.scene.page_row_words();
    assert_eq!(rows.len(), 5, "the parent, three beside it and the jump: {rows:?}");
    for (sel, lines, _) in &rows {
        assert!(!lines.is_empty() && lines.iter().all(|l| !l.ends_with('…')), "{sel:?}'s title is cut: {lines:?} (links {:?})", app.scene.page_columns());
    }
}

/// A row's label line names the sources its link cites, after the label
/// ("DISPUTED · sources 1–4"); a documented link says its label without its
/// count ("DOCUMENTED · sources 1 and 2"); the rows beside it draw no label
/// line.
#[test]
fn a_rows_label_line_names_its_sources() {
    let Some((app, _dir, _gpu)) = five_eyes("sources", 2548.0, 1402.0, true) else { return };
    let rows = app.scene.page_row_words();
    let parent = rows.iter().find(|(sel, _, _)| *sel == Selection::Cell(Group::Parents, 0)).expect("the parent's row");
    assert_eq!(parent.2, "DISPUTED · sources 1–4");
    let jump = rows.iter().find(|(sel, _, _)| *sel == Selection::Cell(Group::Jumps, 0)).expect("the jump's row");
    assert_eq!(jump.2, "DOCUMENTED · sources 1 and 2");
    for (sel, _, label) in rows.iter().filter(|(sel, _, _)| matches!(sel, Selection::Cell(Group::Siblings, _))) {
        assert_eq!(label, "", "{sel:?}: the rows beside it draw no label line");
    }
}

/// Where the row is too narrow for the label and the sources together (the
/// column at `LINKS_MIN`), the sources go and the label stays whole; a
/// documented link keeps its count instead.
#[test]
fn a_narrow_row_drops_the_sources_before_the_label() {
    let Some((app, _dir, _gpu)) = five_eyes("narrow", 1180.0, 700.0, false) else { return };
    let (links, _) = app.scene.page_columns().expect("page mode's columns");
    assert_eq!(links.w, LINKS_MIN, "the column at its least");
    let rows = app.scene.page_row_words();
    let parent = rows.iter().find(|(sel, _, _)| *sel == Selection::Cell(Group::Parents, 0)).expect("the parent's row");
    assert_eq!(parent.2, "DISPUTED", "the label stays, the sources go");
    let jump = rows.iter().find(|(sel, _, _)| *sel == Selection::Cell(Group::Jumps, 0)).expect("the jump's row");
    assert!(jump.2.starts_with("DOC") && !jump.2.contains("sources 1"), "a documented link keeps its count, not its sources: {:?}", jump.2);
    assert!(app.scene.test_drawn_with("sources 1–4").is_empty(), "no cut sources drawn: {:?}", app.scene.test_drawn_with("sources"));
}
