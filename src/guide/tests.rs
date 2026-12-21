//! The guide's file: it parses, and it names nothing Delve doesn't have.

use super::*;

/// The README and the reference pages its detail moved to (refactor 1b,
/// Dec 3 2026): the keys table is in the README, the others (writing, the
/// machine panel, the review list, settings, themes) in `docs/reference/`.
const README: &str = concat!(
    include_str!("../../README.md"),
    "\n",
    include_str!("../../docs/reference/ui-and-views.md"),
    "\n",
    include_str!("../../docs/reference/agents-and-cli.md"),
    "\n",
    include_str!("../../docs/reference/explainers-and-phone.md"),
    "\n",
    include_str!("../../docs/reference/how-its-built.md"),
);

#[test]
fn the_guide_parses_into_its_four_chapters() {
    let guide = parse(TEXT).expect("GUIDE.md parses");
    let ids: Vec<&str> = guide.chapters.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["start", "debrief", "labels", "lineage", "timeline", "sides", "like-this", "health", "map-key", "page-window", "themes", "studio", "writing"]);
    let debrief = guide.chapter_by("debrief").unwrap();
    assert_eq!(debrief.title, "The debrief");
    assert_eq!(debrief.steps.len(), 10, "the debrief's ten steps");
    // In the reader's order: the grading under the title, then the page.
    assert_eq!(debrief.steps[3].title, "Read why Delve graded it");
    assert_eq!(debrief.steps[3].target, Target::PaneGrading);
    assert!(debrief.steps[3].place.starts_with("The reading frame, under the stop's title"), "{}", debrief.steps[3].place);
    assert_eq!(debrief.steps[4].title, "Read the page");
    assert_eq!(debrief.steps[4].target, Target::CardBody);
    assert!(debrief.steps[4].place.starts_with("The reading frame, under the grading"), "{}", debrief.steps[4].place);
    assert!(debrief.steps[4].body.contains("`Space` scrolls it"), "{}", debrief.steps[4].body);
    // Deciding, stepping and finishing are on the bar under the reader;
    // keeping the strong ones on the one along the bottom.
    let at = |title: &str| debrief.steps.iter().find(|s| s.title == title).unwrap_or_else(|| panic!("no step {title:?}")).target.name();
    assert_eq!([at("Decide: K, D or Q"), at("Move on"), at("Finish the review")], ["decision-bar"; 3]);
    assert_eq!(at("Keep the strong ones together"), "card-keys");
    for name in ["pane-grading", "decision-bar"] {
        assert!(TEXT.lines().any(|l| l.starts_with("- `### Step: Title`") && l.contains(name)), "the layout note's target list names {name}");
    }
    assert!(debrief.words.contains("**stop**"), "the words paragraph defines stop");
    for chapter in &guide.chapters {
        assert!(!chapter.rules.trim().is_empty(), "{}: rules", chapter.id);
        assert!(!chapter.steps.is_empty(), "{}: steps", chapter.id);
        for step in &chapter.steps {
            assert!(!step.body.trim().is_empty() && !step.place.trim().is_empty(), "{}: {}", chapter.id, step.title);
        }
    }
}

#[test]
fn a_broken_guide_says_which_line() {
    let bad_target = TEXT.replacen("Target: done-row", "Target: the-moon", 1);
    let err = parse(&bad_target).unwrap_err();
    assert!(err.contains("the-moon") && err.contains("line"), "{err}");
    let no_where = TEXT.replacen("Where: What's running, right side, under the page\n", "", 1);
    assert!(parse(&no_where).unwrap_err().contains("Where:"));
    let no_id = TEXT.replacen("Id: labels\n", "", 1);
    assert!(parse(&no_id).unwrap_err().contains("Id:"));
}

#[test]
fn every_key_the_guide_names_is_a_delve_key() {
    let known = known_keys(README);
    assert_eq!(unknown_keys(TEXT, &known), Vec::<String>::new(), "keys GUIDE.md names that the README's key tables don't");
}

#[test]
fn a_made_up_key_fails_the_key_drift_test() {
    let copy = TEXT.replacen("`Space` scrolls it", "`Ctrl+Shift+Y` scrolls it", 1);
    assert_ne!(copy, TEXT);
    assert_eq!(unknown_keys(&copy, &known_keys(README)), ["Ctrl+Shift+Y"]);
}

#[test]
fn every_label_word_is_a_real_label_or_likelihood_word() {
    assert_eq!(unknown_labels(TEXT), Vec::<String>::new());
    let copy = TEXT.replacen("it becomes DISPUTED, yours", "it becomes PROBABLE, yours", 1);
    assert_ne!(copy, TEXT);
    assert_eq!(unknown_labels(&copy), ["PROBABLE"]);
    let copy = TEXT.replacen("with *likely*", "with *probable*", 1);
    assert_ne!(copy, TEXT);
    assert_eq!(unknown_labels(&copy), ["probable"]);
}

/// Learning curve 1: a step's optional `Do: NAME` line parses into `Do`;
/// a name Delve doesn't have fails, naming the step.
#[test]
fn a_do_line_parses_and_an_unknown_one_fails_with_the_steps_title() {
    let text = "## One\nId: one\n\n### Rules\n\nR.\n\n### Step: Press it\nWhere: Here\nTarget: hub\nDo: go\n\nText.\n\n### Step: Plain\nWhere: There\nTarget: hub\n\nMore.\n";
    let guide = parse(text).expect("parses");
    let steps = &guide.chapters[0].steps;
    assert_eq!(steps[0].act, Some(Do::Go));
    assert_eq!(steps[0].body, "Text.", "the Do line isn't the step's text");
    assert_eq!(steps[1].act, None, "no Do line: nothing waits");
    for act in Do::ALL {
        assert_eq!(Do::parse(act.name()), Some(act));
    }
    let err = parse(&text.replace("Do: go", "Do: dance")).unwrap_err();
    assert!(err.contains("Press it") && err.contains("dance"), "{err}");
}

/// Every step of Starting out has a `Do:` line but its last; no other
/// chapter has one.
#[test]
fn starting_outs_steps_wait_but_its_last_and_no_other_chapters_do() {
    let guide = parse(TEXT).expect("GUIDE.md parses");
    for chapter in &guide.chapters {
        let last = chapter.steps.len() - 1;
        for (i, step) in chapter.steps.iter().enumerate() {
            let waits = chapter.id == "start" && i < last;
            assert_eq!(step.act.is_some(), waits, "{}: step {} \"{}\"", chapter.id, i + 1, step.title);
        }
    }
}

/// Learning curve 1, find c: the map key chapter's Rules say each trace
/// in the words the on-screen key draws for it, in each look, read from
/// the key's own source (`Look::key_traces`, `trace_word`), so the two
/// can't drift apart again. A label's word is in capitals here
/// ("DISPUTED · dashed + diamond"); the rest as the key says them.
#[test]
fn the_map_key_chapter_says_each_trace_as_the_key_draws_it() {
    use crate::graph::Label;
    use crate::looks::{shown, Style};
    let guide = parse(TEXT).expect("GUIDE.md parses");
    let rules = &guide.chapter_by("map-key").expect("the map key chapter").rules;
    let labels = [Label::Documented, Label::Disputed, Label::False].map(Label::word);
    for style in Style::ALL {
        let look = shown(style);
        for (trace, word) in look.key_traces() {
            let drawn = look.trace_word(trace).unwrap_or(word);
            let (name, form) = drawn.split_once(" · ").unwrap_or((drawn, ""));
            let name = labels.iter().find(|l| l.eq_ignore_ascii_case(name)).map_or(name.to_string(), |l| l.to_string());
            let said = format!("{name} · {form}");
            assert!(rules.contains(&said), "{style:?}: the map key chapter says \"{said}\", as the key draws it:\n{rules}");
        }
    }
}

/// The Labels chapter's "See the label on the map" step says what the
/// Default look draws (dashed + diamond), not only Silicon rig's build.
#[test]
fn the_labels_map_step_says_the_default_looks_traces() {
    let guide = parse(TEXT).expect("GUIDE.md parses");
    let step = guide.chapter_by("labels").and_then(|c| c.steps.iter().find(|s| s.title == "See the label on the map")).expect("the step");
    assert!(step.body.contains("dashed + diamond"), "{}", step.body);
}

#[test]
fn every_target_name_is_one_the_scene_finds() {
    for target in Target::ALL {
        assert_eq!(Target::parse(target.name()), Some(target));
    }
    let guide = parse(TEXT).unwrap();
    for step in guide.chapters.iter().flat_map(|c| c.steps.iter()) {
        assert!(Target::ALL.contains(&step.target), "{}", step.title);
    }
}

/// The page window (Dec 2 2026): its chapter says how to open and close
/// it, by key and by its close button.
#[test]
fn the_guide_says_how_to_open_and_close_the_page_window() {
    let guide = parse(TEXT).expect("GUIDE.md parses");
    let chapter = guide.chapter_by("page-window").expect("a page-window chapter");
    let text = format!("{}\n{}", chapter.rules, chapter.steps.iter().map(|s| s.body.as_str()).collect::<Vec<_>>().join("\n"));
    assert!(text.contains("`Ctrl+Shift+P` opens"), "how to open it: {text}");
    assert!(text.contains("`Ctrl+Shift+P` again") && text.contains("close button"), "how to close it: {text}");
    assert!(README.contains("| Ctrl+Shift+P |"), "the README's key table has it");
}

#[test]
fn the_guide_has_a_writing_notes_chapter() {
    let guide = parse(TEXT).expect("GUIDE.md parses");
    let chapter = guide.chapter_by("writing").expect("a writing chapter in GUIDE.md");
    assert_eq!(chapter.title, "Writing notes");
    let text = format!("{}\n{}", chapter.rules, chapter.steps.iter().map(|s| s.body.as_str()).collect::<Vec<_>>().join("\n"));
    for needed in [
        "`Ctrl+E`",
        "`Esc`",
        "`Ctrl+S`",
        "`Ctrl+Z`",
        "`Ctrl+Shift+Z`",
        "`Ctrl+F`",
        "`Tab`",
        "`Shift+Tab`",
        "`[[`",
    ] {
        assert!(text.contains(needed), "Writing notes chapter missing {needed}:\n{text}");
    }
    let lower = text.to_lowercase();
    assert!(lower.contains("list") && lower.contains("quote"), "must cover list/quote continuation:\n{text}");
    assert!(lower.contains("drag") || lower.contains("double") || lower.contains("mouse"), "must cover mouse selection:\n{text}");
    assert_eq!(unknown_keys(TEXT, &known_keys(README)), Vec::<String>::new());
    assert_eq!(unknown_labels(TEXT), Vec::<String>::new());
}

#[test]
fn writing_notes_chapter_states_ctrl_e_refusal_and_ctrl_o() {
    let guide = parse(TEXT).expect("GUIDE.md parses");
    let chapter = guide.chapter_by("writing").expect("a writing chapter in GUIDE.md");
    assert!(
        chapter.rules.contains("`Ctrl+Alt+O`") && chapter.rules.to_lowercase().contains("refuse"),
        "Writing notes rules must state Ctrl+E refuses on non-thought pages and points to Ctrl+Alt+O:\n{}",
        chapter.rules
    );
}

#[test]
fn readme_and_guide_document_ctrl_n_and_command_palette() {
    let readme = include_str!("../../README.md");
    assert!(readme.contains("| Ctrl+N |"), "README keybindings table must list Ctrl+N");
    // (Bare N was once the add box's old key; since 10.1c it opens LIKE THIS.)
    assert!(readme.contains("| N | LIKE THIS"), "README keybindings table lists bare N only as LIKE THIS");
    assert!(readme.contains("| Ctrl+P |"), "README keybindings table must list Ctrl+P");
    assert!(readme.len() < 20 * 1024, "README.md must stay under 20 KB");
    assert!(TEXT.contains("`Ctrl+P`"), "GUIDE.md must document Ctrl+P Command Palette");
    assert_eq!(unknown_keys(TEXT, &known_keys(README)), Vec::<String>::new());
    assert_eq!(unknown_labels(TEXT), Vec::<String>::new());
}

#[test]
fn docs_document_polish_2_search_filters_forward_and_pin() {
    let readme = include_str!("../../README.md");
    let ui_ref = include_str!("../../docs/reference/ui-and-views.md");
    assert!(readme.len() < 20 * 1024, "README.md must stay under 20 KB");

    // README documents Alt+Right (Forward), Ctrl+D (Pin), and upgraded Ctrl+K search/filters.
    assert!(readme.contains("Alt+Right"), "README must document Alt+Right forward history");
    assert!(readme.contains("Ctrl+D"), "README must document Ctrl+D pin/unpin");
    assert!(
        readme.contains("kind:") || readme.to_lowercase().contains("full-text") || readme.to_lowercase().contains("sources"),
        "README must document full-text / sources / filter search in Ctrl+K"
    );

    // GUIDE.md documents full-text/sources search, filters, Recent/Pinned, Alt+Right, and Ctrl+D.
    for needle in ["`Alt+Right`", "`Ctrl+D`", "kind:", "label:", "from:", "weak:", "sources:"] {
        assert!(TEXT.contains(needle), "GUIDE.md missing '{needle}'");
    }
    let guide_lower = TEXT.to_lowercase();
    assert!(guide_lower.contains("pinned") && guide_lower.contains("recent"), "GUIDE.md must document Pinned and Recent in Ctrl+K");
    assert_eq!(unknown_keys(TEXT, &known_keys(README)), Vec::<String>::new());
    assert_eq!(unknown_labels(TEXT), Vec::<String>::new());

    // docs/reference/ui-and-views.md documents search, filters, Pinned + Recent, Forward, and Pin.
    for needle in ["kind:", "label:", "from:", "weak:", "sources:", "Alt+Right", "Ctrl+D"] {
        assert!(ui_ref.contains(needle), "docs/reference/ui-and-views.md missing '{needle}'");
    }
    let ref_lower = ui_ref.to_lowercase();
    assert!(ref_lower.contains("pinned") && ref_lower.contains("recent"), "ui-and-views.md must document Pinned and Recent");
}
