//! Claim changes report (`delve runs RUN --debrief --claim-changes`): the
//! saved before and after passages of claims a finished run edited, read
//! offline from that run's own copies.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Instant;

use delve::testdir::TestDir;
use serde_json::json;

mod common;

const RUN: &str = "1797100100";

fn delve_cli(library: &Path, agents: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    common::isolate(&mut command);
    command.args(args).arg("--dir").arg(library).env("DELVE_AGENTS", agents);
    for (k, v) in extra_env {
        command.env(k, v);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.output().unwrap()
}

fn report(lib: &Path, agents: &Path, run: &str) -> (Output, String) {
    let out = delve_cli(lib, agents, &["runs", run, "--debrief", "--claim-changes"], &[]);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "run {run} failed: {}\n{stdout}", String::from_utf8_lossy(&out.stderr));
    (out, stdout)
}

fn tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for path in fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()) {
            let meta = fs::symlink_metadata(&path).unwrap();
            let key = path.strip_prefix(root).unwrap().to_path_buf();
            if meta.file_type().is_symlink() {
                out.insert(key, format!("LINK:{}", fs::read_link(&path).unwrap().display()).into_bytes());
            } else if meta.is_dir() {
                out.insert(key, b"DIR".to_vec());
                stack.push(path);
            } else {
                out.insert(key, fs::read(&path).unwrap());
            }
        }
    }
    out
}

fn library(base: &TestDir, name: &str) -> PathBuf {
    let lib = base.join(name);
    fs::create_dir_all(lib.join("pages")).unwrap();
    fs::write(lib.join("README.md"), "# Library\n").unwrap();
    fs::canonicalize(&lib).unwrap()
}

fn finished_run(agents: &Path, lib: &Path, id: &str) -> PathBuf {
    let dir = agents.join(id);
    fs::create_dir_all(dir.join("after")).unwrap();
    fs::create_dir_all(dir.join("before")).unwrap();
    let meta = json!({ "request": "Check the harbor claims", "mode": "expand", "started": 1_797_100_000u64, "research": lib, "focus": "c-denial" });
    fs::write(dir.join("request.json"), meta.to_string()).unwrap();
    fs::write(dir.join("log.jsonl"), format!("{}\n", json!({ "type": "result", "subtype": "success", "is_error": false, "result": "Done." }))).unwrap();
    fs::write(dir.join("exit"), "0\n").unwrap();
    dir
}

fn claim(title: &str, extra: &str, body: &str) -> String {
    format!("---\ntitle: {title}\nkind: claim\nfrom: agent\n{extra}---\n{body}\n")
}

/// One page the run wrote: its first copy (None: the run made it), its last.
fn edit(run: &Path, lib: &Path, id: &str, before: Option<&str>, after: Option<&str>) {
    let mut log = fs::read_to_string(run.join("written.log")).unwrap_or_default();
    log.push_str(&format!("wrote\t{}\n", lib.join(format!("pages/{id}.md")).display()));
    fs::write(run.join("written.log"), log).unwrap();
    match before {
        Some(text) => fs::write(run.join(format!("before/{id}.md")), text).unwrap(),
        None => fs::write(run.join(format!("before/{id}.md.new")), "").unwrap(),
    }
    if let Some(text) = after {
        fs::write(run.join(format!("after/{id}.md")), text).unwrap();
    }
}

fn words(prefix: &str, n: usize) -> String {
    (0..n).map(|i| format!("{prefix}{i}")).collect::<Vec<_>>().join(" ")
}

fn seed(base: &TestDir) -> (PathBuf, PathBuf, PathBuf) {
    let lib = library(base, "library");
    let agents = base.join("agents");
    let run = finished_run(&agents, &lib, RUN);
    let src = |s: &str| format!("sources:\n{s}");
    edit(&run, &lib, "c-denial",
        Some(&claim("Ferry sank", &format!("when: 1821\nwhere: Harbor of Lune\n{}", src("  - Port register p. 2\n")), "Witnesses agree the ferry sank on 3 May 1821 near the pier.")),
        Some(&claim("Ferry sinking disputed", &format!("when: 1821\n{}", src("  - Port register p. 2\n  - Salvage letter of 1822\n")), "Witnesses agree the ferry did not sink on 3 May 1821 near the pier.")));
    edit(&run, &lib, "c-count", Some(&claim("Census", "", "The census counted 4,200 residents in 1850.")), Some(&claim("Census", "", "The census counted 4,950 residents in 1860.")));
    edit(&run, &lib, "c-units", Some(&claim("Wall", "", "The wall stood 12 feet high.")), Some(&claim("Wall", "", "The wall stood 3.7 metres high.")));
    edit(&run, &lib, "c-addition", Some(&claim("Mill", "", "The mill burned.")), Some(&claim("Mill", "", "The mill burned. ADDED_SENTENCE was written later.")));
    edit(&run, &lib, "c-removal", Some(&claim("Bridge", "", "The bridge opened. REMOVED_SENTENCE was struck out.")), Some(&claim("Bridge", "", "The bridge opened.")));
    edit(&run, &lib, "c-unicode", Some(&claim("Fluß", "", "Der Fluß führte Hochwasser 日本語 im Frühling.")), Some(&claim("Fluß", "", "Der Fluß führte Niedrigwasser 日本語 im Frühling.")));
    let (head, mid, tail) = (words("lead", 2500), words("mid", 2500), words("tail", 40));
    edit(&run, &lib, "c-distant",
        Some(&claim("Long", "", &format!("{head} EDIT_ONE_OLD {mid} EDIT_TWO_OLD {tail}"))),
        Some(&claim("Long", "", &format!("{head} EDIT_ONE_NEW {mid} EDIT_TWO_NEW {tail}"))));
    // Not passages: unchanged, metadata only, another kind, new, gap, missing,
    // malformed, symlinked.
    let same = claim("Same", "", "SAME_BODY_SENTINEL stays.");
    edit(&run, &lib, "c-same", Some(&same), Some(&same));
    edit(&run, &lib, "c-meta",
        Some(&claim("Old meta title", "when: 1700\nlabel: agent: DOCUMENTED\nsources:\n  - Old source\n", "META_BODY_SENTINEL stays.")),
        Some(&claim("New meta title", "when: 1701\nlabel: agent: DISPUTED\nsources:\n  - New source\n", "META_BODY_SENTINEL stays.")));
    edit(&run, &lib, "q-changed", Some("---\ntitle: Q\nkind: question\n---\nQUESTION_OLD_SENTINEL\n"), Some("---\ntitle: Q\nkind: question\n---\nQUESTION_NEW_SENTINEL\n"));
    edit(&run, &lib, "c-fresh", None, Some(&claim("Fresh", "", "NEW_PAGE_SENTINEL")));
    edit(&run, &lib, "c-gap", Some(&claim("Gap", "", "GAP_OLD_SENTINEL")), Some(&claim("Gap", "", "GAP_NEW_SENTINEL")));
    fs::write(run.join("before/c-gap.md.gap"), "").unwrap();
    edit(&run, &lib, "c-no-before", Some(""), Some(&claim("NB", "", "NO_BEFORE_SENTINEL")));
    fs::remove_file(run.join("before/c-no-before.md")).unwrap();
    edit(&run, &lib, "c-no-after", Some(&claim("NA", "", "NO_AFTER_SENTINEL")), None);
    edit(&run, &lib, "c-malformed", Some("no frontmatter MALFORMED_SENTINEL\n"), Some(&claim("M", "", "MALFORMED_AFTER_SENTINEL")));
    let secret = base.join("secret.md");
    fs::write(&secret, claim("Secret", "", "SYMLINK_SECRET_SENTINEL")).unwrap();
    edit(&run, &lib, "c-link", Some(""), Some(&claim("L", "", "LINK_AFTER_SENTINEL")));
    fs::remove_file(run.join("before/c-link.md")).unwrap();
    symlink(&secret, run.join("before/c-link.md")).unwrap();
    // Copies the log never names, live drift and another run.
    fs::write(run.join("before/c-decoy.md"), claim("Decoy", "", "DECOY_OLD_SENTINEL")).unwrap();
    fs::write(run.join("after/c-decoy.md"), claim("Decoy", "", "DECOY_NEW_SENTINEL")).unwrap();
    fs::write(lib.join("pages/c-denial.md"), claim("Live", "", "LIVE_DRIFT_SENTINEL")).unwrap();
    let other = finished_run(&agents, &lib, "1797100200");
    edit(&other, &lib, "c-denial", Some(&claim("Ferry sank", "", "OTHER_RUN_OLD")), Some(&claim("Ferry sank", "", "OTHER_RUN_NEW")));
    (lib, agents, run)
}

const HIDDEN: [&str; 20] = [
    "SAME_BODY_SENTINEL", "META_BODY_SENTINEL", "New meta title", "QUESTION_OLD_SENTINEL", "QUESTION_NEW_SENTINEL",
    "NEW_PAGE_SENTINEL", "GAP_OLD_SENTINEL", "GAP_NEW_SENTINEL", "NO_BEFORE_SENTINEL", "NO_AFTER_SENTINEL",
    "MALFORMED_SENTINEL", "MALFORMED_AFTER_SENTINEL", "SYMLINK_SECRET_SENTINEL", "LINK_AFTER_SENTINEL", "DECOY_OLD_SENTINEL",
    "DECOY_NEW_SENTINEL", "LIVE_DRIFT_SENTINEL", "OTHER_RUN_OLD", "OTHER_RUN_NEW", "c-decoy",
];

fn block<'a>(stdout: &'a str, id: &str) -> &'a str {
    let start = stdout.find(&format!("Claim [{id}]")).unwrap_or_else(|| panic!("no passage for {id}:\n{stdout}"));
    let rest = &stdout[start + 1..];
    let end = rest.find("\nClaim [").or_else(|| rest.find("\nLimits:")).map_or(rest.len(), |e| e + 1);
    &stdout[start..start + end]
}

#[test]
fn claim_changes_quotes_both_passages_with_identity_dates_and_sources() {
    let base = TestDir::new("claim-changes-pairs");
    let (lib, agents, _run) = seed(&base);
    let (out, stdout) = report(&lib, &agents, RUN);
    assert!(out.stderr.is_empty(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert!(stdout.starts_with(&format!("Claim changes for finished run {RUN} (expand, exit 0): Check the harbor claims")), "{stdout}");

    let denial = block(&stdout, "c-denial");
    assert!(denial.contains("Ferry sank") && denial.contains("Ferry sinking disputed"), "both titles:\n{denial}");
    assert!(denial.contains("before: \"sank") && denial.contains("after: \"did not sink"), "both changed passages:\n{denial}");
    assert!(denial.contains("Witnesses agree the ferry") && denial.contains("3 May 1821 near"), "unchanged context:\n{denial}");
    assert!(denial.contains("When before: 1821") && denial.contains("Where before: Harbor of Lune") && denial.contains("Where after: (not recorded)"), "dates and places, missing labelled:\n{denial}");
    assert!(denial.contains("Sources before (1)") && denial.contains("Sources after (2)") && denial.contains("Salvage letter of 1822"), "sources per copy:\n{denial}");

    assert!(block(&stdout, "c-count").contains("before: \"4,200 residents in 1850.\"") && block(&stdout, "c-count").contains("after: \"4,950 residents in 1860.\""), "{stdout}");
    assert!(block(&stdout, "c-units").contains("before: \"12 feet\"") && block(&stdout, "c-units").contains("after: \"3.7 metres\""), "{stdout}");
    assert!(block(&stdout, "c-addition").contains("(inserted)") && block(&stdout, "c-addition").contains("after: \"ADDED_SENTENCE was written later.\""), "{stdout}");
    assert!(block(&stdout, "c-removal").contains("(removed)") && block(&stdout, "c-removal").contains("before: \"REMOVED_SENTENCE was struck out.\""), "{stdout}");
    assert!(block(&stdout, "c-unicode").contains("before: \"Hochwasser\"") && block(&stdout, "c-unicode").contains("after: \"Niedrigwasser\""), "{stdout}");

    // Two edits far apart: both found, the long shared text marked as left out.
    let distant = block(&stdout, "c-distant");
    assert!(distant.contains("Change 1 of 2") && distant.contains("Change 2 of 2"), "{distant}");
    for word in ["EDIT_ONE_OLD", "EDIT_ONE_NEW", "EDIT_TWO_OLD", "EDIT_TWO_NEW"] {
        assert_eq!(distant.matches(word).count(), 1, "{word}:\n{distant}");
    }
    assert!(distant.contains("2488 earlier words omitted"), "{distant}");
    assert!(distant.contains("2476 later words omitted"), "{distant}");
    assert!(distant.contains("28 later words omitted"), "{distant}");
    assert!(distant.len() < 4000, "context must stay short: {} bytes", distant.len());

    // Page order is by id; an edit alone earns no verdict.
    let ids = ["c-addition", "c-count", "c-denial", "c-distant", "c-removal", "c-unicode", "c-units"];
    let at: Vec<usize> = ids.iter().map(|id| stdout.find(&format!("Claim [{id}]")).unwrap()).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "order {at:?}");
    assert_eq!(stdout.matches("\nClaim [").count(), 7, "{stdout}");
    for verdict in ["MAY CONFLICT", "BACKED", "NOT FOUND", "contradicts", "score"] {
        assert!(!stdout.contains(verdict), "verdict word {verdict}:\n{stdout}");
    }
    assert!(stdout.contains("does not say which version is right"), "{stdout}");
}

#[test]
fn claim_changes_explains_what_it_left_out_without_its_contents() {
    let base = TestDir::new("claim-changes-coverage");
    let (lib, agents, _run) = seed(&base);
    let (out, stdout) = report(&lib, &agents, RUN);
    for hidden in HIDDEN {
        assert!(!stdout.contains(hidden) && !String::from_utf8_lossy(&out.stderr).contains(hidden), "leaked {hidden}:\n{stdout}");
    }
    let line = |start: &str| stdout.lines().find(|l| l.trim_start().starts_with(start)).unwrap_or_else(|| panic!("no '{start}' line:\n{stdout}")).to_string();
    assert!(line("Unchanged claim bodies").contains("c-meta") && line("Unchanged claim bodies").contains("c-same"), "{stdout}");
    assert!(line("New pages").contains("c-fresh"), "{stdout}");
    assert!(line("Concurrent edit marked").contains("c-gap"), "{stdout}");
    assert!(line("Not a claim at both ends").contains("q-changed"), "{stdout}");
    assert!(line("Unavailable [c-no-before]").contains("before copy missing"), "{stdout}");
    assert!(line("Unavailable [c-no-after]").contains("after copy missing"), "{stdout}");
    assert!(line("Unavailable [c-malformed]").contains("before copy malformed"), "{stdout}");
    assert!(line("Unavailable [c-link]").contains("symlink"), "{stdout}");
    assert!(line("Coverage:").contains("16 recorded in written.log") && line("Coverage:").contains("7 changed claim"), "{stdout}");
}

#[test]
fn claim_changes_counts_only_words_outside_both_visible_contexts() {
    let base = TestDir::new("claim-changes-context");
    let lib = library(&base, "library");
    let agents = base.join("agents");
    let run = finished_run(&agents, &lib, RUN);
    for gap in [4, 12, 20, 24, 25] {
        let passage = |word| claim("Nearby", "", &format!("{word} {} {word}", words("m", gap)));
        edit(&run, &lib, &format!("c-gap{gap}"), Some(&passage("old")), Some(&passage("new")));
    }
    let many = |word: &str| claim("Many", "", &[word; 21].join(format!(" {} ", words("g", 20)).as_str()));
    edit(&run, &lib, "c-many", Some(&many("old")), Some(&many("new")));
    let (_, stdout) = report(&lib, &agents, RUN);
    for gap in [4, 12, 20, 24] {
        let text = block(&stdout, &format!("c-gap{gap}"));
        assert!(text.contains("Change 2 of 2") && !text.contains("omitted"), "{text}");
    }
    assert!(block(&stdout, "c-gap25").contains("[... 1 later word omitted]"));
    let text = block(&stdout, "c-many");
    assert_eq!(text.matches("later words omitted").count(), 1, "{text}");
    assert!(text.contains("8 later words omitted") && text.contains("1 more change"), "{text}");
}

#[test]
fn claim_changes_distinguishes_spacing_from_terminal_cleaning() {
    let base = TestDir::new("claim-changes-filtered");
    let lib = library(&base, "library");
    let agents = base.join("agents");
    let run = finished_run(&agents, &lib, RUN);
    for (id, old) in [("c-space", "foo   bar"), ("c-bell", "fo\x07o bar"), ("c-bidi", "f\u{202e}oo bar")] {
        edit(&run, &lib, id, Some(&claim("Text", "", old)), Some(&claim("Text", "", "foo bar")));
    }
    let (_, stdout) = report(&lib, &agents, RUN);
    assert!(stdout.lines().any(|s| s.contains("Spacing-only") && s.ends_with(": c-space")), "{stdout}");
    assert!(stdout.lines().any(|s| s.contains("terminal cleaning") && s.ends_with(": c-bell, c-bidi")), "{stdout}");
    assert!(stdout.contains("1 spacing-only") && stdout.contains("2 hidden by terminal cleaning"));
    assert!(!stdout.contains(['\x07', '\u{202e}']) && !stdout.contains("Claim ["));
}

#[test]
fn claim_changes_handles_hostile_text_empty_results_and_large_bodies() {
    let base = TestDir::new("claim-changes-hostile");
    let lib = library(&base, "library");
    let agents = base.join("agents");
    let run = finished_run(&agents, &lib, RUN);
    edit(&run, &lib, "c-evil",
        Some(&claim("Title \x1b]0;evil\x07\u{202e}T", "", "Said \x1b[31mOLD_RED\x1b[0m\u{2066} then\r\x07 $(rm -rf /) done.")),
        Some(&claim("Title \x1b]0;evil\x07\u{202e}T", "", "Said \x1b[31mNEW_RED\x1b[0m\u{2066} then\r\x07 $(rm -rf /) done.")));
    let (_, stdout) = report(&lib, &agents, RUN);
    assert!(!stdout.chars().any(|c| (c.is_control() && c != '\n') || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')), "{stdout:?}");
    assert!(stdout.contains("before: \"OLD_RED\"") && stdout.contains("after: \"NEW_RED\"") && stdout.contains("$(rm -rf /)"), "{stdout}");

    // Nothing changed: an explained empty result.
    let quiet = finished_run(&agents, &lib, "1797100300");
    edit(&quiet, &lib, "c-same", Some(&claim("S", "", "Same.")), Some(&claim("S", "", "Same.")));
    let (_, stdout) = report(&lib, &agents, "1797100300");
    assert!(stdout.contains("No changed claim passages in this run's saved copies"), "{stdout}");

    // Large bodies: bounded time and output, scattered edits past the bound
    // shown as one marked span, an oversized copy unavailable.
    let big = finished_run(&agents, &lib, "1797100400");
    let old: Vec<String> = (0..300_000).map(|i| format!("w{i}")).collect();
    let new: Vec<String> = old.iter().enumerate().map(|(i, w)| if i % 500 == 7 { format!("x{i}") } else { w.clone() }).collect();
    edit(&big, &lib, "c-big", Some(&claim("Big", "", &old.join(" "))), Some(&claim("Big", "", &new.join(" "))));
    let huge = "y ".repeat(2_200_000);
    edit(&big, &lib, "c-huge", Some(&claim("Huge", "", &huge)), Some(&claim("Huge", "", &format!("{huge} z"))));
    let started = Instant::now();
    let (_, stdout) = report(&lib, &agents, "1797100400");
    assert!(started.elapsed().as_secs() < 30, "took {:?}", started.elapsed());
    assert!(stdout.len() < 40_000, "output {} bytes", stdout.len());
    assert!(block(&stdout, "c-big").contains("not itemized") && block(&stdout, "c-big").contains("omitted"), "{stdout}");
    assert!(stdout.lines().any(|l| l.contains("Unavailable [c-huge]") && l.contains("byte limit")), "{stdout}");
}

#[test]
fn claim_changes_checks_completion_markers_library_and_folders() {
    let base = TestDir::new("claim-changes-markers");
    let (lib, agents, run) = seed(&base);
    let other_lib = library(&base, "other-library");
    let args = ["runs", RUN, "--debrief", "--claim-changes"];
    let header = |out: &Output| String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("").to_string();
    for (exit, stopped, status) in [(Some("3"), false, "exit 3"), (Some("0"), true, "exit 0, stopped marker"), (None, true, "stopped marker")] {
        let _ = fs::remove_file(run.join("exit"));
        let _ = fs::remove_file(run.join("stopped"));
        if let Some(code) = exit { fs::write(run.join("exit"), code).unwrap(); }
        if stopped { fs::write(run.join("stopped"), "").unwrap(); }
        let out = delve_cli(&lib, &agents, &args, &[]);
        assert!(out.status.success() && header(&out).contains(&format!("(expand, {status})")), "{status}: {out:?}");
    }
    for stopped in [false, true] {
        for bad in ["", "-1", "256", "done"] {
            fs::write(run.join("exit"), bad).unwrap();
            let out = delve_cli(&lib, &agents, &args, &[]);
            assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("malformed exit marker"), "{bad:?} stopped={stopped}: {out:?}");
        }
        fs::write(run.join("stopped"), "").unwrap();
    }
    fs::remove_file(run.join("stopped")).unwrap();
    fs::remove_file(run.join("exit")).unwrap();
    let out = delve_cli(&lib, &agents, &args, &[]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("can't verify completion"), "{out:?}");
    fs::write(run.join("exit"), "0").unwrap();

    let out = delve_cli(&other_lib, &agents, &args, &[]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("worked on another library"), "{out:?}");

    // A symlinked before/ folder is never followed.
    let outside = base.join("outside-before");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("c-count.md"), claim("Census", "", "OUTSIDE_BEFORE_SENTINEL")).unwrap();
    fs::rename(run.join("before"), base.join("moved-before")).unwrap();
    symlink(&outside, run.join("before")).unwrap();
    let (_, stdout) = report(&lib, &agents, RUN);
    assert!(!stdout.contains("OUTSIDE_BEFORE_SENTINEL") && stdout.contains("before/ folder is unusable (symlink"), "{stdout}");
    assert!(!stdout.contains("\nClaim ["), "{stdout}");
}

#[test]
fn claim_changes_refuses_other_flags_and_non_reader_callers() {
    let base = TestDir::new("claim-changes-guards");
    let (lib, agents, run) = seed(&base);
    let lib_before = tree(&lib);
    let agents_before = tree(&agents);
    let only = "only --debrief and optional --dir with --claim-changes";
    for (args, want) in [
        (&["runs", RUN, "--claim-changes"][..], "--debrief with --claim-changes"),
        (&["runs", RUN, "--claim-changes", "--counterevidence", "--debrief"], "give one of --counterevidence or --claim-changes"),
        (&["runs", RUN, "--debrief", "--counterevidence", "--claim-changes"], "give one of --counterevidence or --claim-changes"),
        (&["runs", "--debrief", "--claim-changes"], "one run with --debrief"),
        (&["runs", RUN, "1797100200", "--debrief", "--claim-changes"], "one run with --debrief"),
        (&["runs", RUN, "--debrief", "--claim-changes", "--stop", "0"], only),
        (&["runs", RUN, "--stop", "1", "--claim-changes", "--debrief"], only),
        (&["runs", RUN, "--debrief", "--claim-changes", "--steps"], only),
        (&["runs", RUN, "--wait", "--debrief", "--claim-changes"], only),
        (&["runs", RUN, "--debrief", "--claim-changes", "--json"], only),
        (&["runs", RUN, "--debrief", "--claim-changes", "--size", "800x600"], only),
        (&["runs", RUN, "--debrief", "--child-of", "c-count", "--claim-changes"], only),
        (&["runs", RUN, "--debrief", "--claim-changes", "--focus", "c-count"], only),
        (&["scan", "--claim-changes"], "unknown argument '--claim-changes'"),
        (&["show", "c-count", "--claim-changes"], "unknown argument '--claim-changes'"),
    ] {
        let out = delve_cli(&lib, &agents, args, &[]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && stderr.contains(want), "{args:?}: want {want:?}, got {stderr}");
    }
    // Flag order does not matter for the report itself.
    let reversed = delve_cli(&lib, &agents, &["runs", "--claim-changes", RUN, "--debrief"], &[]);
    assert!(reversed.status.success() && String::from_utf8_lossy(&reversed.stdout).starts_with("Claim changes for finished run"), "{reversed:?}");

    let args = ["runs", RUN, "--debrief", "--claim-changes"];
    let refused = |env: (&str, &str), want: &str| {
        let out = delve_cli(&lib, &agents, &args, &[env]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && stderr.contains(want) && !stderr.contains("Usage:") && out.stdout.is_empty(), "{env:?}: {stderr}");
    };
    refused(("DELVE_AGENT", lib.to_str().unwrap()), "'runs' is user-only");
    refused(("DELVE_AGENT_LOG", run.join("written.log").to_str().unwrap()), "'runs --debrief --claim-changes' is user-only");
    refused(("DELVE_READ_ONLY", "1"), "the Navigator only reads the library: 'runs' isn't allowed here");
    let log = delve_cli(&lib, &agents, &["runs", RUN, "--debrief", "--counterevidence"], &[("DELVE_AGENT_LOG", run.join("written.log").to_str().unwrap())]);
    assert!(String::from_utf8_lossy(&log.stderr).contains("'runs --debrief --counterevidence' is user-only"), "{log:?}");
    assert_eq!(tree(&lib), lib_before, "library changed by a refused call");
    assert_eq!(tree(&agents), agents_before, "agents state changed by a refused call");

    // The other reports keep their own output, and the report writes nothing.
    let plain = delve_cli(&lib, &agents, &["runs", RUN, "--debrief"], &[]);
    let plain_text = String::from_utf8_lossy(&plain.stdout);
    assert!(plain.status.success() && plain_text.contains(&format!("Run {RUN} (expand")) && !plain_text.contains("Claim changes"), "{plain:?}");
    let counter = delve_cli(&lib, &agents, &["runs", RUN, "--debrief", "--counterevidence"], &[]);
    let counter_text = String::from_utf8_lossy(&counter.stdout);
    assert!(counter.status.success() && counter_text.starts_with("Counterevidence check for finished run") && !counter_text.contains("Claim ["), "{counter:?}");
    let (lib_before, agents_before) = (tree(&lib), tree(&agents));
    let _ = report(&lib, &agents, RUN);
    assert_eq!(tree(&lib), lib_before, "library changed");
    assert_eq!(tree(&agents), agents_before, "agents state changed");
}
