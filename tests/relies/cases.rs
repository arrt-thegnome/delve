//! `delve relies`'s unsafe text, agent labels, refusals and the commands
//! beside it.

use super::{blocks, bridge, claim, err, library, out, question, relies, run};

#[test]
fn unicode_controls_and_bidi_are_escaped_and_agent_labels_keep_their_origin() {
    let odd = "Café 漢字 \u{1b}[31mred\u{7} \u{202e}desrever\u{2066} end";
    let dir = library(
        "escapes",
        &[
            ("ledger", &claim(&format!("Ledger {odd}"), "")),
            ("café-bridge", &format!("---\ntitle: Bridge {odd}\nkind: claim\nlabel: agent: DISPUTED\nchildren:\n  - ledger | for | agent codex/gpt-5.5: DOCUMENTED\n---\nText.\n")),
        ],
    );
    let text = relies(&dir, "ledger");
    assert!(text.contains("Ledger Café 漢字 \\u{1b}[31mred\\u{7} \\u{202e}desrever\\u{2066} end [ledger]"), "{text}");
    assert!(text.chars().all(|c| c == '\n' || !(c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))), "{text:?}");
    let bridge = &blocks(&text)["café-bridge"];
    assert!(bridge.contains("[café-bridge] · claim · agent says DISPUTED (no model named)"), "{bridge}");
    assert!(bridge.contains("hop 1: [ledger] is for [café-bridge] · link label agent says DOCUMENTED (codex/gpt-5.5) · written on café-bridge"), "{bridge}");
    let d = dir.to_string_lossy().into_owned();
    let missing = run(&dir, &["relies", "no-\u{1b}]0;page\u{202e}", "--dir", &d], &[]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(missing.stdout.is_empty());
    assert!(err(&missing).contains("no-\\u{1b}]0;page\\u{202e}") && !err(&missing).contains('\u{1b}'), "{}", err(&missing));
}

#[test]
fn a_missing_page_or_a_library_with_problems_fails_without_its_data() {
    let dir = bridge("missing");
    let d = dir.to_string_lossy().into_owned();
    let o = run(&dir, &["relies", "nowhere", "--dir", &d], &[]);
    assert_eq!(o.status.code(), Some(1));
    assert!(o.stdout.is_empty() && err(&o).contains("no page 'nowhere'"), "{}", err(&o));
    let broken = library("problems", &[("focus", &question("Secret focus title", "children:\n  - absent | for\n")), ("other", &claim("Secret other", ""))]);
    let b = broken.to_string_lossy().into_owned();
    for id in ["focus", "other", "absent"] {
        let o = run(&broken, &["relies", id, "--dir", &b], &[]);
        assert_eq!(o.status.code(), Some(1), "{}", out(&o));
        assert!(o.stdout.is_empty(), "{}", out(&o));
        let e = err(&o);
        assert!(e.contains("1 problem") && e.contains("delve scan"), "{e}");
        assert!(!e.contains("Secret") && !e.contains("absent") && !e.contains("record"), "no library data: {e}");
    }
    let o = run(&dir, &["relies", "ledger", "--dir", &format!("{d}/not-here")], &[]);
    assert_eq!(o.status.code(), Some(1));
    assert!(o.stdout.is_empty() && err(&o).contains("problem"), "{}", err(&o));
}

#[test]
fn bad_calls_are_refused_with_nothing_printed() {
    let dir = bridge("calls");
    let d = dir.to_string_lossy().into_owned();
    let cases: &[(&[&str], &str)] = &[
        (&["relies"], "relies needs a page id"),
        (&["relies", "--dir", &d], "relies needs a page id"),
        (&["relies", "ledger", "bridge"], "one page id"),
        (&["relies", "ledger", "--dir", &d, "--dir", &d], "--dir at most once"),
        (&["relies", "ledger", "--dir"], "--dir needs a value"),
        (&["relies", "ledger", "--json"], "plain text only"),
        (&["relies", "ledger", "--tokens", "600"], "unknown option '--tokens'"),
        (&["relies", "ledger", "--dir=x"], "unknown option '--dir=x'"),
        (&["relies", "ledger", "-x"], "unknown option '-x'"),
        (&["relies", "ledger", "--fresh"], "--fresh only applies to opening the Delve window, not 'relies'"),
        (&["--fresh", "relies", "ledger"], "--fresh only applies to opening the Delve window, not 'relies'"),
    ];
    for (args, why) in cases {
        let o = run(&dir, args, &[("DELVE_DIR", &d)]);
        assert_eq!(o.status.code(), Some(1), "{args:?}: {}", out(&o));
        assert!(o.stdout.is_empty(), "{args:?}: {}", out(&o));
        assert!(err(&o).contains(why), "{args:?} should say {why:?}: {}", err(&o));
        assert!(!err(&o).contains("toll ledger") && !err(&o).contains("opened in 1890"), "{args:?}: {}", err(&o));
    }
}

#[test]
fn agents_logged_runs_and_the_navigator_are_refused_before_reading() {
    let dir = bridge("agents");
    let d = dir.to_string_lossy().into_owned();
    let gone = format!("{d}/not-here");
    for key in ["DELVE_AGENT", "DELVE_AGENT_LOG", "DELVE_READ_ONLY"] {
        for value in ["", "1", d.as_str()] {
            for folder in [d.as_str(), gone.as_str()] {
                let with_dir = run(&dir, &["relies", "ledger", "--dir", folder], &[(key, value)]);
                let without = run(&dir, &["relies", "ledger"], &[(key, value), ("DELVE_DIR", folder)]);
                for o in [with_dir, without] {
                    assert_eq!(o.status.code(), Some(1), "{key}={value:?}: {}", out(&o));
                    assert!(o.stdout.is_empty(), "{key}={value:?}: {}", out(&o));
                    let e = err(&o);
                    assert!(!e.contains("problem") && !e.contains("toll ledger") && !e.contains("opened in 1890") && !e.contains("no page"), "refused before the library is read: {e}");
                    assert!(e.contains("agent") || e.contains("Navigator") || e.contains(key), "{key}={value:?}: {e}");
                }
            }
        }
    }
}

#[test]
fn help_and_the_commands_beside_it_stay() {
    let dir = bridge("help");
    let d = dir.to_string_lossy().into_owned();
    let help = out(&run(&dir, &["--help"], &[]));
    assert!(help.contains("delve relies ID [--dir FOLDER]"), "{help}");
    for kept in ["delve context ID [--tokens N] [--dir FOLDER]", "delve scan [--weak | --warnings]", "delve show [ID]", "delve find TEXT"] {
        assert!(help.contains(kept), "{kept}");
    }
    assert_eq!(out(&run(&dir, &["relies", "ledger", "--help"], &[])), help);
    let scan = run(&dir, &["scan", "--dir", &d], &[]);
    assert_eq!(scan.status.code(), Some(0), "{}", err(&scan));
    assert!(!out(&scan).contains("relies"), "{}", out(&scan));
    let show = out(&run(&dir, &["show", "growth", "--dir", &d], &[]));
    assert!(show.starts_with("Why did the town grow? (growth)") && !show.contains("[ledger]") && !show.contains("relies"), "show stays one hop: {show}");
    let context = out(&run(&dir, &["context", "growth", "--dir", &d], &[]));
    assert!(context.starts_with("Context for growth") && context.contains("FOR (2)") && !context.contains("[ledger]"), "{context}");
    let find = run(&dir, &["find", "bridge", "--dir", &d], &[]);
    assert_eq!(find.status.code(), Some(0), "{}", err(&find));
    assert!(out(&find).contains("bridge") && !out(&find).contains("relies"), "{}", out(&find));
}
