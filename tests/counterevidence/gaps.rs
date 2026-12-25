//! A link that cannot contribute to the count must still be visible in the report.
use super::{delve_cli, finish_run, make_library, write_after_page, TestDir};

fn report(question_links: &str, note_kind: &str, note_links: &str) -> String {
    let base = TestDir::new("counterevidence-links");
    let lib = make_library(&base, "library");
    let agents = base.join("agents");
    let run = finish_run(&agents, &lib, "1797000700", "ask", "Balanced?", "");
    let q = format!("---\ntitle: Balanced?\nkind: question\n{question_links}\n---\n");
    let note = format!("---\ntitle: Note\nkind: {note_kind}\n{note_links}\n---\n");
    write_after_page(&run, &lib, "q-main", &q, true);
    write_after_page(&run, &lib, "note", &note, true);
    let out = delve_cli(&lib, &agents, &["runs", "1797000700", "--debrief", "--counterevidence"], &[]);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn missing_separator_on_a_parent_link() {
    let text = report("", "claim", "parents:\n  - q-main against");
    assert!(text.lines().any(|l| l.contains("Gap:") && l.contains("q-main against")), "{text}");
}

#[test]
fn missing_separator_on_a_child_link() {
    let text = report("children:\n  - note against", "claim", "");
    assert!(text.lines().any(|l| l.contains("Gap:") && l.contains("note against")), "{text}");
}

#[test]
fn link_keys_are_case_sensitive() {
    for key in ["Parents", "CHILDREN", "JumPs"] {
        let text = report("", "claim", &format!("{key}:\n  - q-main | against"));
        assert!(text.lines().any(|l| l.contains("Gap:") && l.contains("note.md") && l.contains(key)), "{text}");
        assert!(text.contains("0 against"), "{text}");
    }
}

#[test]
fn evidence_that_is_also_a_parent_is_accounted_for() {
    for side in ["against", "for"] {
        let text = report("parents: note", "claim", &format!("parents: q-main | {side}"));
        assert!(text.contains(&format!("Gap: [{side}] link to [note] was not counted")), "{text}");
    }
}

#[test]
fn a_crux_with_an_opposing_link_on_the_other_page_is_flagged() {
    let text = report("children: note | crux", "question", "parents: q-main | against");
    assert!(text.contains("Gap: [against] link to [note] was not counted"), "{text}");
    assert!(text.contains("a crux takes no side"), "{text}");
}

#[test]
fn valid_sides_count_from_either_end_without_gaps() {
    for side in ["for", "against"] {
        for (q, note) in [(format!("children: note | {side}"), String::new()), (String::new(), format!("parents: q-main | {side}"))] {
            let text = report(&q, "claim", &note);
            assert!(text.contains(&format!("1 {side}")) && !text.contains("Gap:"), "{text}");
        }
    }
    // A question can itself be evidence for a parent question.
    let text = report("parents: note | against", "question", "");
    assert!(text.contains("1 against") && !text.contains("Gap:"), "{text}");
}

#[test]
fn reversed_sides_are_flagged_from_either_end_without_inverting_them() {
    for side in ["for", "against"] {
        for (q, note) in [(format!("parents: note | {side}"), String::new()), (String::new(), format!("children: q-main | {side}"))] {
            let text = report(&q, "claim", &note);
            assert!(text.contains("0 for, 0 against"), "{text}");
            assert!(text.lines().any(|l| l.contains("Gap:") && l.contains(side) && l.contains("[note]") && l.contains("[q-main]")), "{text}");
        }
    }
}

#[test]
fn singular_keys_cannot_silently_hide_either_side() {
    for side in ["for", "against"] {
        for (key, q, note) in [("child", format!("child: note | {side}"), String::new()), ("parent", String::new(), format!("parent: q-main | {side}"))] {
            let text = report(&q, "claim", &note);
            assert!(text.contains("0 for, 0 against"), "{text}");
            assert!(text.lines().any(|l| l.contains("Gap:") && l.contains(key) && l.contains(side)), "{text}");
        }
    }
}

#[test]
fn unknown_fields_only_warn_for_stance_tokens_and_keep_values_private() {
    let text = report("", "claim", "par\x1b[31mnts:\n  - innocuous\n  - hidden-value | 1 | AGAINST\ncaption: arguing for a change\nother: item | against-all");
    let gaps: Vec<_> = text.lines().filter(|l| l.contains("Gap:")).collect();
    assert_eq!(gaps.len(), 1, "{text}");
    assert!(gaps[0].contains("parnts") && gaps[0].contains("against"), "{text}");
    assert!(!text.contains("hidden-value") && !text.contains('\x1b'), "{text}");
}
