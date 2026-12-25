use std::fs;

use super::*;
use crate::testdir::TestDir;

#[test]
fn sanitize_strips_ansi_controls_and_bidi() {
    let raw = "Hello \x1b[31;1mred\x1b[0m \x1b]0;title\x07\u{202e}world\r\x07\u{009b}2J";
    let clean = sanitize_text(raw, false);
    assert_eq!(clean, "Hello red world");
    assert!(!clean.chars().any(|c| c.is_control() || is_unsafe_format_char(c)));
}

#[test]
fn excerpt_truncates_unicode_safely_and_marks_omissions() {
    let body = "αβγδεζηθικλμνξοπρστυφχψω".repeat(40);
    let lines = format_excerpt(&body);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("      | αβγ"));
    assert!(lines[1].contains("omitted") && lines[1].contains("from saved note"), "{lines:?}");
    assert_eq!(format_excerpt("   \n\t\n  "), vec!["      (no saved note text)"]);
}

#[test]
fn snapshot_flags_stance_conflict_and_uncopied_parent_conservatively() {
    let base = TestDir::new("counterevidence-unit");
    let lib = base.join("lib");
    let agents = base.join("agents");
    let run = agents.join("1797000900");
    fs::create_dir_all(lib.join("pages")).unwrap();
    fs::create_dir_all(run.join("after")).unwrap();
    let lib = fs::canonicalize(&lib).unwrap();
    fs::write(run.join("request.json"), serde_json::json!({ "request": "Unit", "mode": "ask", "started": 100, "research": &lib }).to_string()).unwrap();
    fs::write(run.join("exit"), "0\n").unwrap();
    fs::write(
        run.join("written.log"),
        format!(
            "wrote\t{}\nwrote\t{}\nwrote\t{}\n",
            lib.join("pages/q.md").display(),
            lib.join("pages/clash.md").display(),
            lib.join("pages/orphan-opp.md").display(),
        ),
    )
    .unwrap();
    fs::write(run.join("after/q.md"), "---\ntitle: Q\nkind: question\nchildren:\n  - clash | for\n---\nQ.\n").unwrap();
    fs::write(run.join("after/clash.md"), "---\ntitle: Clash\nkind: claim\nparents:\n  - q | against\n---\nClash text.\n").unwrap();
    fs::write(run.join("after/orphan-opp.md"), "---\ntitle: Orphan\nkind: claim\nparents:\n  - uncopied-q | against\n---\nOrphan text.\n").unwrap();

    let text = report_for_run(&agents, &lib, "1797000900").unwrap();
    assert!(text.contains("conflicting stances") && text.contains("[clash]"), "{text}");
    assert!(text.contains("Uncopied parent links:") && text.contains("[uncopied-q]"), "{text}");
    let log = run.join("written.log");
    let original = fs::read_to_string(&log).unwrap();
    fs::write(log, original.lines().rev().collect::<Vec<_>>().join("\n")).unwrap();
    let reversed = report_for_run(&agents, &lib, "1797000900").unwrap();
    for report in [&text, &reversed] {
        assert!(report.contains("0 for, 0 against, 0 no stance"), "{report}");
        assert!(report.contains("Opposing saved notes: none") && !report.contains("Clash text."), "{report}");
    }
    assert_eq!(text, reversed);
}

#[test]
fn counterevidence_protects_broken_links_and_log_ids() {
    let base = TestDir::new("counterevidence-ids");
    let run = base.join("321");
    fs::create_dir_all(run.join("after")).unwrap();
    fs::write(run.join("request.json"), serde_json::json!({"research": base.path(), "mode": "ask"}).to_string()).unwrap();
    fs::write(run.join("exit"), "0").unwrap();
    fs::write(run.join("written.log"), "added\tq\nadded\tbad\x1b[31mid\nadded\tbi\u{202e}di\n").unwrap();
    fs::write(run.join("after/q.md"), "---\ntitle: Q\nkind: question\nchildren:\n  - gone\x1b[31mred\u{202e} | against\n  - cr\u{2066}ux | crux\nparents:\n  - orphan\x07 | against\n---\n").unwrap();
    let report = report_for_run(&base, &base, "321").unwrap();
    assert!(!report.chars().any(|c| (c != '\n' && c.is_control()) || is_unsafe_format_char(c)), "{report:?}");
    assert!(report.contains("[gonered]") && report.contains("[orphan]") && report.contains("[crux]"), "{report}");
    assert!(report.contains("Skipped malformed written.log entries: 2"), "{report}");
    let error = report_for_run(&base, &base, "321\x1b[31m").unwrap_err();
    assert!(!error.contains('\x1b'));
}

#[test]
fn stopped_run_is_accepted_and_malformed_after_copy_is_reported() {
    let base = TestDir::new("counterevidence-unit-stopped");
    let lib = base.join("lib");
    let agents = base.join("agents");
    let run = agents.join("1797000901");
    fs::create_dir_all(lib.join("pages")).unwrap();
    fs::create_dir_all(run.join("after")).unwrap();
    let lib = fs::canonicalize(&lib).unwrap();
    fs::write(run.join("request.json"), serde_json::json!({ "request": "Stopped", "mode": "ask", "started": 100, "research": &lib }).to_string()).unwrap();
    fs::write(run.join("stopped"), "").unwrap();
    fs::write(run.join("written.log"), format!("wrote\t{}\n", lib.join("pages/bad.md").display())).unwrap();
    fs::write(run.join("after/bad.md"), "no frontmatter here\n").unwrap();

    let text = report_for_run(&agents, &lib, "1797000901").unwrap();
    assert!(text.contains("(ask, stopped marker)") && text.contains("Malformed copy [bad]"), "{text}");
    fs::write(run.join("exit"), "143\n").unwrap();
    assert!(report_for_run(&agents, &lib, "1797000901").unwrap().contains("(ask, exit 143, stopped marker)"));
}
