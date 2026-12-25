//! `delve context`'s harder pages (stances, cycles, mirrored lines, huge and
//! unsafe text), its refusals and the commands beside it.

use super::{blocks, context, err, ferry, library, out, run, said, section, tokens};

fn claim(title: &str, more: &str) -> String {
    format!("---\ntitle: {title}\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - A {title} record (read: full)\n{more}---\nText of {title}.\n")
}

fn question(title: &str, state: &str, more: &str) -> String {
    format!("---\ntitle: {title}\nkind: question\nstate: {state}\n{more}---\nAsks {title}.\n")
}

#[test]
fn stances_come_only_from_the_focus_s_child_links() {
    let dir = library(
        "stances",
        &[
            ("focus", &question("Focus", "open", "parents:\n  - above | for\nchildren:\n  - split | for\n  - loop\n  - twice | for\n  - plain\n  - settled\n")),
            ("above", &claim("Above", "")),
            ("split", &claim("Split", "parents:\n  - focus | against\n")),
            ("loop", &claim("Loop", "children:\n  - focus\n")),
            ("twice", &claim("Twice", "parents:\n  - focus | for\n")),
            ("plain", "---\ntitle: Plain\nkind: claim\n---\nThis plainly supports the focus and argues for it.\n"),
            ("settled", &question("Settled", "answered", "")),
            ("hunch", "---\ntitle: Hunch\nkind: hunch\nsettles: a letter\nparents:\n  - focus | for\n---\nA guess.\n"),
        ],
    );
    let text = context(&dir, "focus", &[]);
    let pages = blocks(&text);
    assert_eq!(section(&text, "FOR"), ["twice"], "{text}");
    assert_eq!(section(&text, "AGAINST"), Vec::<String>::new(), "{text}");
    assert_eq!(section(&text, "LINKED, NO SINGLE STANCE"), ["above", "loop", "plain", "split"], "{text}");
    assert!(pages["above"].contains("link: parent of the focus · the focus is for it"), "never reversed: {}", pages["above"]);
    assert!(!pages["above"].contains("for the focus"), "{}", pages["above"]);
    let split = &pages["split"];
    assert!(split.contains("for the focus · written on focus") && split.contains("against the focus · written on split"), "both records kept: {split}");
    assert!(pages["plain"].contains("no stance") && pages["plain"].contains("no page sources"), "prose is no stance: {}", pages["plain"]);
    assert_eq!(text.matches("[loop]").count(), 1, "a cycle shows the page once:\n{text}");
    assert!(pages["loop"].contains("child of the focus") && pages["loop"].contains("parent of the focus"), "{}", pages["loop"]);
    assert_eq!(text.matches("[twice]").count(), 1, "{text}");
    assert_eq!(pages["twice"].matches("link: ").count(), 2, "a mirrored line keeps each side's record: {}", pages["twice"]);
    for left in ["[settled]", "[hunch]", "Answered"] {
        assert!(!text.contains(left), "{left}:\n{text}");
    }
    assert!(text.contains("Not included: 2 other linked pages (not claims or open questions)."), "{text}");
}

#[test]
fn a_huge_first_item_does_not_hide_short_evidence() {
    let huge = "word ".repeat(6_000);
    let dir = library(
        "huge",
        &[
            ("focus", &question("Focus", "open", "children:\n  - a-huge | for\n  - b-short | for\n  - c-against | against\n  - d-open\n")),
            ("a-huge", &format!("---\ntitle: Huge {huge}\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - {huge}(read: full)\n  - Short huge-page source (read: full)\n---\n{huge}\n")),
            ("b-short", &claim("Short", "")),
            ("c-against", &claim("Against", "")),
            ("d-open", &question("Open", "open", "")),
        ],
    );
    for budget in ["300", "600"] {
        let text = context(&dir, "focus", &["--tokens", budget]);
        assert!(tokens(&text) <= budget.parse().unwrap(), "{text}");
        assert_eq!(section(&text, "OPEN QUESTIONS"), ["d-open"], "{text}");
        assert_eq!(section(&text, "AGAINST"), ["c-against"], "{text}");
        assert!(section(&text, "FOR").contains(&"b-short".to_string()), "{text}");
        assert!(text.lines().all(|l| l.len() < 400), "every line is cut short:\n{text}");
        assert!(!text.contains("word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word word"), "{text}");
    }
    let text = context(&dir, "focus", &["--tokens", "2000"]);
    let a = &blocks(&text)["a-huge"];
    assert!(a.contains("page source 2: Short huge-page source (read: full)") && !a.contains("page source 1:"), "a source too long is left out whole: {a}");
    assert!(a.contains("…"), "the title and text say they're cut: {a}");
    assert!(text.contains("Left out to fit: ") && text.contains("1 source") && text.contains("shortened"), "{text}");
}

#[test]
fn unicode_controls_and_bidi_are_escaped_even_when_cut() {
    let odd = "Café 漢字 \u{1b}[31mred\u{7} \u{202e}desrever\u{2066} end";
    let dir = library(
        "escapes",
        &[
            ("focus", &format!("---\ntitle: Focus {odd}\nkind: question\nstate: open\nchildren:\n  - evidence | for\n---\n{} {odd}\n", "long text ".repeat(40))),
            ("evidence", &format!("---\ntitle: Evidence {odd}\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - Source {odd} (read: full)\n---\n{odd}\n")),
        ],
    );
    let full = context(&dir, "focus", &[]);
    assert!(full.contains("Café 漢字 \\u{1b}[31mred\\u{7} \\u{202e}desrever\\u{2066} end"), "{full}");
    let d = dir.to_string_lossy().into_owned();
    let need = err(&run(&dir, &["context", "focus", "--tokens", "1", "--dir", &d], &[])).split("needs about ").nth(1).unwrap().split(' ').next().unwrap().parse::<usize>().unwrap();
    for budget in need..need + 120 {
        let text = context(&dir, "focus", &["--tokens", &budget.to_string()]);
        assert!(tokens(&text) <= budget && said(&text).0 == tokens(&text), "{budget}: {text}");
        assert!(text.chars().all(|c| c == '\n' || !(c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))), "{budget}: {text:?}");
        for piece in text.split("\\u{").skip(1) {
            let hex = piece.split_once('}').map(|(h, _)| h).unwrap_or_else(|| panic!("an escape cut in half at {budget}: {text:?}"));
            assert!(!hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()), "{budget}: {text:?}");
        }
    }
    let missing = run(&dir, &["context", "no-\u{1b}]0;page\u{202e}", "--dir", &d], &[]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(missing.stdout.is_empty());
    assert!(err(&missing).contains("no-\\u{1b}]0;page\\u{202e}") && !err(&missing).contains('\u{1b}'), "{}", err(&missing));
}

#[test]
fn a_missing_focus_or_a_library_with_problems_fails_without_its_data() {
    let dir = ferry("missing", true);
    let d = dir.to_string_lossy().into_owned();
    let o = run(&dir, &["context", "nowhere", "--dir", &d], &[]);
    assert_eq!(o.status.code(), Some(1));
    assert!(o.stdout.is_empty() && err(&o).contains("no page 'nowhere'"), "{}", err(&o));
    let broken = library("problems", &[("focus", &question("Secret focus title", "open", "children:\n  - absent | for\n")), ("other", &claim("Secret other", ""))]);
    let b = broken.to_string_lossy().into_owned();
    for id in ["focus", "other", "absent"] {
        let o = run(&broken, &["context", id, "--dir", &b], &[]);
        assert_eq!(o.status.code(), Some(1), "{}", out(&o));
        assert!(o.stdout.is_empty(), "{}", out(&o));
        let e = err(&o);
        assert!(e.contains("1 problem") && e.contains("delve scan"), "{e}");
        assert!(!e.contains("Secret") && !e.contains("absent") && !e.contains("record"), "no library data: {e}");
    }
    let o = run(&dir, &["context", "ferry", "--dir", &format!("{d}/not-here")], &[]);
    assert_eq!(o.status.code(), Some(1));
    assert!(o.stdout.is_empty() && err(&o).contains("problem"), "{}", err(&o));
}

#[test]
fn bad_calls_are_refused_with_nothing_printed() {
    let dir = ferry("calls", true);
    let d = dir.to_string_lossy().into_owned();
    let cases: &[(&[&str], &str)] = &[
        (&["context"], "context needs a page id"),
        (&["context", "--dir", &d], "context needs a page id"),
        (&["context", "ferry", "weather"], "one page id"),
        (&["context", "ferry", "--tokens", "600", "--tokens", "700"], "--tokens at most once"),
        (&["context", "ferry", "--dir", &d, "--dir", &d], "--dir at most once"),
        (&["context", "ferry", "--tokens", "0"], "--tokens needs a whole number"),
        (&["context", "ferry", "--tokens", "18446744073709551616"], "--tokens needs a whole number"),
        (&["context", "ferry", "--tokens", "1000001"], "--tokens needs a whole number"),
        (&["context", "ferry", "--tokens", "abc"], "--tokens needs a whole number"),
        (&["context", "ferry", "--tokens", "-5"], "--tokens needs a whole number"),
        (&["context", "ferry", "--tokens", "1.5"], "--tokens needs a whole number"),
        (&["context", "ferry", "--tokens", "+5"], "--tokens needs a whole number"),
        (&["context", "ferry", "--tokens"], "--tokens needs a value"),
        (&["context", "ferry", "--dir"], "--dir needs a value"),
        (&["context", "ferry", "--json"], "plain text only"),
        (&["context", "ferry", "--focus", "weather"], "unknown option '--focus'"),
        (&["context", "ferry", "--tokens=600"], "unknown option '--tokens=600'"),
        (&["context", "ferry", "-x"], "unknown option '-x'"),
        (&["context", "ferry", "--fresh"], "--fresh only applies to opening the Delve window, not 'context'"),
        (&["--fresh", "context", "ferry"], "--fresh only applies to opening the Delve window, not 'context'"),
    ];
    for (args, why) in cases {
        let o = run(&dir, args, &[("DELVE_DIR", &d)]);
        assert_eq!(o.status.code(), Some(1), "{args:?}: {}", out(&o));
        assert!(o.stdout.is_empty(), "{args:?}: {}", out(&o));
        assert!(err(&o).contains(why), "{args:?} should say {why:?}: {}", err(&o));
        assert!(!err(&o).contains("Passenger") && !err(&o).contains("ferry running"), "{args:?}: {}", err(&o));
    }
}

#[test]
fn agents_logged_runs_and_the_navigator_are_refused_before_reading() {
    let dir = ferry("agents", true);
    let d = dir.to_string_lossy().into_owned();
    let gone = format!("{d}/not-here");
    for key in ["DELVE_AGENT", "DELVE_AGENT_LOG", "DELVE_READ_ONLY"] {
        for value in ["", "1", d.as_str()] {
            for folder in [d.as_str(), gone.as_str()] {
                let with_dir = run(&dir, &["context", "ferry", "--dir", folder], &[(key, value)]);
                let without = run(&dir, &["context", "ferry"], &[(key, value), ("DELVE_DIR", folder)]);
                for o in [with_dir, without] {
                    assert_eq!(o.status.code(), Some(1), "{key}={value:?}: {}", out(&o));
                    assert!(o.stdout.is_empty(), "{key}={value:?}: {}", out(&o));
                    let e = err(&o);
                    assert!(!e.contains("problem") && !e.contains("ferry running") && !e.contains("Passenger") && !e.contains("no page"), "refused before the library is read: {e}");
                    assert!(e.contains("agent") || e.contains("Navigator") || e.contains(key), "{key}={value:?}: {e}");
                }
            }
        }
    }
}

#[test]
fn help_and_the_commands_beside_it_stay() {
    let dir = ferry("help", true);
    let d = dir.to_string_lossy().into_owned();
    let help = out(&run(&dir, &["--help"], &[]));
    assert!(help.contains("delve context ID [--tokens N] [--dir FOLDER]"), "{help}");
    assert!(help.contains("ceil(UTF-8 bytes / 3)") && help.contains("delve show ID"), "{help}");
    for kept in ["delve scan [--weak | --warnings]", "delve show [ID]", "delve query", "delve find TEXT"] {
        assert!(help.contains(kept), "{kept}");
    }
    assert_eq!(out(&run(&dir, &["context", "ferry", "--help"], &[])), help);
    let scan = run(&dir, &["scan", "--dir", &d], &[]);
    assert_eq!(scan.status.code(), Some(0), "{}", err(&scan));
    let show = run(&dir, &["show", "ferry", "--dir", &d], &[]);
    let shown = out(&show);
    assert_eq!(show.status.code(), Some(0));
    assert!(shown.starts_with("Was the ferry running in March? (ferry) [open question]") && shown.contains("SIDES  1 FOR · 1 AGAINST"), "{shown}");
    assert!(!shown.contains("Context for") && !shown.contains("Estimated "), "{shown}");
    let json = run(&dir, &["show", "ferry", "--json", "--dir", &d], &[]);
    assert_eq!(json.status.code(), Some(0));
    assert!(!out(&json).contains("Estimated "));
}
