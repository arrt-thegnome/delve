//! Counterevidence report (`delve runs RUN --debrief --counterevidence`):
//! offline inspection of saved opposing notes in a finished run's own copies.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use delve::clock;
use delve::testdir::TestDir;
use serde_json::json;

mod common;
#[path = "counterevidence/gaps.rs"]
mod gaps;

struct Sleeper(Child);

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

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

fn snapshot_tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(base: &Path, cur: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(cur).unwrap().map(|e| e.unwrap().path()).collect();
        entries.sort();
        for path in entries {
            let rel = path.strip_prefix(base).unwrap().to_path_buf();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.file_type().is_symlink() {
                out.insert(rel, format!("SYMLINK:{}", fs::read_link(&path).unwrap().display()).into_bytes());
            } else if meta.is_dir() {
                out.insert(rel, b"DIR".to_vec());
                walk(base, &path, out);
            } else {
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn make_library(base: &TestDir, name: &str) -> PathBuf {
    let lib = base.join(name);
    fs::create_dir_all(lib.join("pages")).unwrap();
    fs::write(lib.join("README.md"), "# Library\n").unwrap();
    fs::canonicalize(&lib).unwrap()
}

fn finish_run(agents: &Path, library: &Path, id: &str, mode: &str, request: &str, answer: &str) -> PathBuf {
    let dir = agents.join(id);
    fs::create_dir_all(dir.join("after")).unwrap();
    fs::create_dir_all(dir.join("before")).unwrap();
    let mut meta = json!({
        "request": request,
        "mode": mode,
        "started": 1_797_000_000u64,
        "research": library,
        "focus": "q-main",
        "focus_title": "Did the ledger balance?",
    });
    if mode == "ask" {
        meta["question"] = json!(request);
    }
    fs::write(dir.join("request.json"), meta.to_string()).unwrap();
    let result_line = json!({ "type": "result", "subtype": "success", "is_error": false, "result": answer });
    fs::write(dir.join("log.jsonl"), format!("{result_line}\n")).unwrap();
    fs::write(dir.join("exit"), "0\n").unwrap();
    dir
}

fn write_after_page(run_dir: &Path, library: &Path, id: &str, text: &str, copy_after: bool) {
    let mut log = fs::read_to_string(run_dir.join("written.log")).unwrap_or_default();
    log.push_str(&format!("added\t{id}\nwrote\t{}\n", library.join(format!("pages/{id}.md")).display()));
    fs::write(run_dir.join("written.log"), log).unwrap();
    fs::write(run_dir.join("before").join(format!("{id}.md.new")), "").unwrap();
    if copy_after {
        fs::write(run_dir.join("after").join(format!("{id}.md")), text).unwrap();
    }
}

#[test]
fn unreadable_links_on_loaded_pages_leave_visible_gaps() {
    let base = TestDir::new("counterevidence-partial");
    let lib = make_library(&base, "library");
    let agents = base.join("agents");
    let run = finish_run(&agents, &lib, "1797000600", "ask", "Balanced?", "");
    fs::write(lib.join("schema.toml"), "[links.contradicts]\nfrom_kinds = [\"question\"]\nto_kinds = [\"claim\"]\n").unwrap();
    write_after_page(&run, &lib, "q-main", "---\ntitle: Balanced?\nkind: question\n---\n", true);
    for (id, word) in [("custom", "contradicts"), ("typo", "\x1b[31msteeers\x1b[0m"), ("valid", "DOCUMENTED")] {
        let page = format!("---\ntitle: Note\nkind: claim\nparents:\n  - q-main | against | {word}\n---\nBody of {id}\n");
        write_after_page(&run, &lib, id, &page, true);
    }
    let out = delve_cli(&lib, &agents, &["runs", "1797000600", "--debrief", "--counterevidence"], &[]);
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("1 against") && text.contains("Body of valid"), "{text}");
    assert!(text.lines().any(|s| s.contains("Gap:") && s.contains("custom.md parents") && s.contains("contradicts")), "{text}");
    assert!(text.lines().any(|s| s.contains("Gap:") && s.contains("typo.md parents") && s.contains("steeers")), "{text}");
    assert!(!text.contains('\x1b') && !text.contains("Body of custom") && !text.contains("Body of typo"), "{text}");
}

fn seed_rich_run(base: &TestDir) -> (PathBuf, PathBuf, PathBuf) {
    let lib = make_library(base, "library");
    let agents = base.join("agents");
    fs::create_dir_all(&agents).unwrap();

    let run = finish_run(
        &agents,
        &lib,
        "1797000100",
        "ask",
        "Did the ledger balance?",
        "The supporting audit confirms the ledger balanced in full.",
    );

    let q_main = "---\ntitle: Did the ledger balance?\nkind: question\nstate: answered\nchildren:\n  - crux-alpha | crux\n  - crux-beta | crux\n  - opp-missing | against\n  - broken-opp-target | against\n---\nMain question copy.\n";
    let crux_alpha = "---\ntitle: Were the cash books intact?\nkind: question\nfrom: agent\nsettles: Original cash book pages for May.\nchildren:\n  - opp-shared\n  - for-note\n  - neutral-note\n---\nFirst crux.\n";
    let crux_beta = "---\ntitle: Did the clerk sign the tally?\nkind: question\nfrom: agent\nsettles: Signed closing tally sheet from the vault.\nchildren:\n  - opp-shared\n---\nSecond crux.\n";
    let opp_shared = "---\ntitle: Clerk recorded a shortfall\nkind: claim\nfrom: agent\nlabel: agent: DISPUTED\nsources:\n  - Vault audit book p. 4 (read: full)\n  - Clerk diary extract\n  - Sealed annex archive (read: refused)\nparents:\n  - q-main | against | agent: DISPUTED\n---\nCONTRARY_SHARED_FROM_AFTER: May totals were short by twelve coins.\n";
    let opp_loose = "---\ntitle: Supplier receipt disputes the total\nkind: claim\nfrom: agent\nlabel: agent: DISPUTED\nsources:\n  - Harbor customs ledger (read: wanted)\n  - Unverified transcript note\nparents:\n  - q-main | against\n---\nCONTRARY_LOOSE_FROM_AFTER: Harbor receipt lists unpaid timber.\n";
    let opp_empty = "---\ntitle: Empty opposing stub\nkind: claim\nfrom: agent\nparents:\n  - q-main | against\n---\n";
    let for_note = "---\ntitle: Audit summary matches\nkind: claim\nfrom: agent\nlabel: agent: DOCUMENTED\nsources:\n  - Annual report (read: full)\nparents:\n  - q-main | for | agent: DOCUMENTED\n---\nSUPPORT_ONLY_BODY_SENTINEL: Summary reports an even balance.\n";
    let neutral_note = "---\ntitle: Ledger ink recipe\nkind: claim\nfrom: agent\nparents:\n  - q-main\n---\nNEUTRAL_ONLY_BODY_SENTINEL: Iron gall ink was standard.\n";
    let q_quiet = "---\ntitle: Was the warehouse insured?\nkind: question\nstate: open\n---\nSecond question.\n";
    let for_quiet = "---\ntitle: Policy number logged\nkind: claim\nfrom: agent\nparents:\n  - q-quiet | for\n---\nQUIET_SUPPORT_SENTINEL: Policy listed in register.\n";

    for (id, text) in [
        ("q-main", q_main),
        ("crux-alpha", crux_alpha),
        ("crux-beta", crux_beta),
        ("opp-shared", opp_shared),
        ("opp-loose", opp_loose),
        ("opp-empty", opp_empty),
        ("for-note", for_note),
        ("neutral-note", neutral_note),
        ("q-quiet", q_quiet),
        ("for-quiet", for_quiet),
    ] {
        write_after_page(&run, &lib, id, text, true);
    }
    // Missing copy in after/, even though recorded in written.log and present in live library.
    write_after_page(&run, &lib, "opp-missing", "", false);
    // Recorded page whose after/ entry is a symlink to an outside secret.
    let outside_secret = base.join("outside-secret.md");
    fs::write(
        &outside_secret,
        "---\ntitle: Outside secret\nkind: claim\nparents:\n  - q-main | against\n---\nSYMLINK_OUTSIDE_SECRET_SENTINEL\n",
    )
    .unwrap();
    write_after_page(&run, &lib, "opp-symlink", "", false);
    symlink(&outside_secret, run.join("after/opp-symlink.md")).unwrap();

    // Recorded read level via report.jsonl (source 2 of opp-shared -> excerpts).
    let report_lines = format!("{}\n", json!({ "t": "read", "id": "opp-shared", "source": 2, "how": "excerpts" }));
    fs::write(run.join("report.jsonl"), report_lines).unwrap();

    // Unexpected files in after/ (not in written.log).
    fs::write(
        run.join("after/unexpected-extra.md"),
        "---\ntitle: Unexpected extra\nkind: claim\nparents:\n  - q-main | against\n---\nUNEXPECTED_AFTER_LEAK_SENTINEL\n",
    )
    .unwrap();
    fs::write(run.join("after/notes.txt"), "UNEXPECTED_TXT_SENTINEL\n").unwrap();

    // Mutated live library pages + live-only opposing page + malformed live page.
    fs::write(
        lib.join("pages/opp-shared.md"),
        "---\ntitle: Live mutated copy\nkind: claim\nparents:\n  - q-main | for\n---\nLIVE_MUTATED_SENTINEL\n",
    )
    .unwrap();
    fs::write(
        lib.join("pages/opp-missing.md"),
        "---\ntitle: Live missing copy\nkind: claim\nparents:\n  - q-main | against\n---\nLIVE_MISSING_LEAK_SENTINEL\n",
    )
    .unwrap();
    fs::write(
        lib.join("pages/live-only-opp.md"),
        "---\ntitle: Live only opposing\nkind: claim\nparents:\n  - q-main | against\n---\nLIVE_ONLY_SENTINEL\n",
    )
    .unwrap();
    fs::write(lib.join("pages/broken-live.md"), "not frontmatter at all\n").unwrap();

    // Sibling run in the same DELVE_AGENTS.
    let sibling = finish_run(&agents, &lib, "1797000200", "ask", "Sibling run", "Sibling answer.");
    let sib_opp = "---\ntitle: Sibling opposing\nkind: claim\nparents:\n  - q-main | against\n---\nSIBLING_RUN_LEAK_SENTINEL\n";
    write_after_page(&sibling, &lib, "q-main", q_main, true);
    write_after_page(&sibling, &lib, "sib-opp", sib_opp, true);

    (lib, agents, run)
}

#[test]
fn counterevidence_reviews_completed_run_in_isolation() {
    let base = TestDir::new("counterevidence-isolation");
    let (lib, agents, _run) = seed_rich_run(&base);
    let lib_before = snapshot_tree(&lib);
    let agents_before = snapshot_tree(&agents);

    let out = delve_cli(&lib, &agents, &["runs", "1797000100", "--debrief", "--counterevidence"], &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "expected success, stderr:\n{stderr}\nstdout:\n{stdout}");
    assert!(stderr.is_empty(), "unexpected stderr:\n{stderr}");

    // Question 1: title, id, both cruxes and both settles lines survive.
    assert!(stdout.contains("Did the ledger balance?") && stdout.contains("[q-main]"), "missing q-main:\n{stdout}");
    assert!(stdout.contains("Were the cash books intact?") && stdout.contains("[crux-alpha]"), "missing crux-alpha:\n{stdout}");
    assert!(stdout.contains("Original cash book pages for May."), "missing crux-alpha settles:\n{stdout}");
    assert!(stdout.contains("Did the clerk sign the tally?") && stdout.contains("[crux-beta]"), "missing crux-beta:\n{stdout}");
    assert!(stdout.contains("Signed closing tally sheet from the vault."), "missing crux-beta settles:\n{stdout}");

    // For and Against counts; For and neutral never become Against.
    assert!(stdout.contains("1 for") && stdout.contains("3 against"), "missing For/Against counts:\n{stdout}");
    assert!(!stdout.contains("SUPPORT_ONLY_BODY_SENTINEL"), "For page leaked into opposing notes:\n{stdout}");
    assert!(!stdout.contains("NEUTRAL_ONLY_BODY_SENTINEL"), "Neutral page leaked into opposing notes:\n{stdout}");

    // Opposing passages come from saved copies exactly once per question; both cruxes referenced; loose included.
    assert_eq!(stdout.matches("CONTRARY_SHARED_FROM_AFTER").count(), 1, "shared opposing passage must appear once:\n{stdout}");
    assert_eq!(stdout.matches("CONTRARY_LOOSE_FROM_AFTER").count(), 1, "loose opposing passage must appear once:\n{stdout}");
    let shared_pos = stdout.find("[opp-shared]").expect("opp-shared id");
    let loose_pos = stdout.find("[opp-loose]").expect("opp-loose id");
    let shared_block = &stdout[shared_pos..loose_pos];
    assert!(shared_block.contains("crux-alpha") && shared_block.contains("crux-beta"), "shared note must keep both crux refs:\n{shared_block}");

    // Source read levels (full, excerpts via report.jsonl, refused gap, wanted, unknown) and empty note text.
    assert!(stdout.contains("full"), "missing full read level:\n{stdout}");
    assert!(stdout.contains("excerpts"), "missing excerpts read level from report.jsonl:\n{stdout}");
    assert!(stdout.contains("refused") && stdout.to_lowercase().contains("gap"), "refused source must visibly be a gap:\n{stdout}");
    assert!(stdout.contains("wanted"), "missing wanted read level:\n{stdout}");
    assert!(stdout.to_lowercase().contains("unknown") || stdout.to_lowercase().contains("not recorded"), "missing unknown read level:\n{stdout}");
    assert!(stdout.contains("[opp-empty]") && stdout.to_lowercase().contains("no saved note text"), "missing empty-body handling:\n{stdout}");

    // Missing copies, broken links, symlink refusal, and second question with no opposition.
    assert!(stdout.contains("opp-missing"), "missing copy must be reported:\n{stdout}");
    assert!(stdout.contains("broken-opp-target"), "broken opposing link must be reported:\n{stdout}");
    assert!(stdout.contains("opp-symlink"), "symlinked copy must be reported as skipped/gap:\n{stdout}");
    assert!(stdout.contains("Was the warehouse insured?") && stdout.contains("[q-quiet]"), "missing second question:\n{stdout}");
    assert!(stdout.contains("0 against"), "second question must show 0 against:\n{stdout}");
    assert!(stdout.to_lowercase().contains("open"), "fruitless/missing search must state it stays open:\n{stdout}");

    // Epistemic guardrails: saved note vs original source, stance does not establish truth/strength/changed conclusion.
    let lower = stdout.to_lowercase();
    assert!(lower.contains("saved note") && lower.contains("original source"), "must distinguish saved note from original source:\n{stdout}");
    assert!(lower.contains("stance"), "must note stance limitation:\n{stdout}");

    // No leaks from live pages, sibling runs, unexpected files, or symlinks.
    for forbidden in [
        "LIVE_MUTATED_SENTINEL",
        "LIVE_ONLY_SENTINEL",
        "LIVE_MISSING_LEAK_SENTINEL",
        "SIBLING_RUN_LEAK_SENTINEL",
        "UNEXPECTED_AFTER_LEAK_SENTINEL",
        "UNEXPECTED_TXT_SENTINEL",
        "SYMLINK_OUTSIDE_SECRET_SENTINEL",
        "QUIET_SUPPORT_SENTINEL",
    ] {
        assert!(!stdout.contains(forbidden) && !stderr.contains(forbidden), "leaked {forbidden}:\n{stdout}\n{stderr}");
    }

    // No writes or decisions anywhere in library or agents state.
    assert_eq!(snapshot_tree(&lib), lib_before, "library files changed");
    assert_eq!(snapshot_tree(&agents), agents_before, "agents state changed");
}

#[test]
fn counterevidence_sanitizes_terminal_output_unicode_and_command_text() {
    let base = TestDir::new("counterevidence-sanitize");
    let lib = make_library(&base, "library");
    let agents = base.join("agents");
    fs::create_dir_all(&agents).unwrap();

    let run = finish_run(&agents, &lib, "1797000300", "ask", "Check \x1b[31mtitle\x1b[0m\r\x07?", "Supported.");
    let q = "---\ntitle: Question \x1b]0;evil\x07\u{202e}Title\nkind: question\n---\nQ.\n";
    let long_unicode = "日本語の反証記録—éàü—".repeat(80);
    let opp = format!(
        "---\ntitle: Note \x1b[31mRed\x1b[0m\u{009b}2J\nkind: claim\nsources:\n  - Source \x1b[32mgreen\x1b[0m (read: full)\nparents:\n  - q-san | against\n---\nCommand text: $(rm -rf /) `delve confirm q-san`\n\x1b[31mVISIBLE_TEXT\x1b[0m\r\x07\x08\n{long_unicode}\n"
    );
    write_after_page(&run, &lib, "q-san", q, true);
    write_after_page(&run, &lib, "opp-san", &opp, true);

    let out = delve_cli(&lib, &agents, &["runs", "1797000300", "--debrief", "--counterevidence"], &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stderr:\n{stderr}");
    assert!(!stdout.contains('\x1b'), "raw ESC leaked:\n{stdout:?}");
    assert!(
        !stdout.chars().any(|c| (c.is_control() && c != '\n') || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{061c}')),
        "unsafe control or bidi char leaked:\n{stdout:?}"
    );
    assert!(stdout.contains("VISIBLE_TEXT"), "safe text around ANSI lost:\n{stdout}");
    assert!(stdout.contains("$(rm -rf /)"), "command-like text should appear as quoted data:\n{stdout}");
    assert!(stdout.contains("日本語の反証記録"), "Unicode text missing:\n{stdout}");
    assert!(stdout.to_lowercase().contains("omitted"), "long passage must mark omissions:\n{stdout}");
}

#[test]
fn counterevidence_rejects_wrong_library_unfinished_invalid_and_path_escapes() {
    let base = TestDir::new("counterevidence-validation");
    let lib = make_library(&base, "library");
    let other_lib = make_library(&base, "other-library");
    let agents = base.join("agents");
    fs::create_dir_all(&agents).unwrap();

    // Valid finished run on `lib`.
    let good = finish_run(&agents, &lib, "1797000400", "ask", "Q?", "Answer.");
    write_after_page(&good, &lib, "q1", "---\ntitle: Q1\nkind: question\n---\nText.\n", true);
    let good_out = delve_cli(&lib, &agents, &["runs", "1797000400", "--debrief", "--counterevidence"], &[]);
    assert!(good_out.status.success(), "valid run must succeed: {}", String::from_utf8_lossy(&good_out.stderr));
    // Exit 0 can accompany an agent error. Only the ordinary debrief interprets the result log.
    fs::write(good.join("log.jsonl"), json!({"type":"result", "subtype":"error_max_turns", "is_error":true}).to_string()).unwrap();
    for code in ["0", "124", "255"] {
        fs::write(good.join("exit"), code).unwrap();
        let out = delve_cli(&lib, &agents, &["runs", "1797000400", "--debrief", "--counterevidence"], &[]);
        assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).starts_with(&format!("Counterevidence check for finished run 1797000400 (ask, exit {code}): Q?")));
    }
    let assert_rejected = |out: Output, label: &str| {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{label} must fail");
        assert!(!stderr.contains("unknown argument"), "{label} failed from parse error instead of validation: {stderr}");
    };

    // A stop marker cannot hide a malformed exit, including an empty file.
    for stopped in [false, true] {
        if stopped { fs::write(good.join("stopped"), "").unwrap(); }
        for bad in ["", "-1", "256", "done", "0\x1b[31m"] {
            fs::write(good.join("exit"), bad).unwrap();
            let out = delve_cli(&lib, &agents, &["runs", "1797000400", "--debrief", "--counterevidence"], &[]);
            assert!(String::from_utf8_lossy(&out.stderr).contains("malformed exit marker"), "{bad:?}, stopped={stopped}: {out:?}");
            assert_rejected(out, "invalid exit");
        }
    }
    fs::remove_file(good.join("stopped")).unwrap();
    // Wrong library.
    fs::write(good.join("exit"), "0\n").unwrap();
    let wrong = delve_cli(&other_lib, &agents, &["runs", "1797000400", "--debrief", "--counterevidence"], &[]);
    assert_rejected(wrong, "wrong library");

    // Missing explicit `research` field in request.json.
    let no_research = agents.join("1797000401");
    fs::create_dir_all(&no_research).unwrap();
    fs::write(no_research.join("request.json"), json!({ "request": "No lib", "mode": "ask", "started": 100 }).to_string()).unwrap();
    fs::write(no_research.join("exit"), "0\n").unwrap();
    assert_rejected(delve_cli(&lib, &agents, &["runs", "1797000401", "--debrief", "--counterevidence"], &[]), "missing research");

    // Unfinished: still running (live pid).
    let live = agents.join("1797000402");
    fs::create_dir_all(&live).unwrap();
    fs::write(live.join("request.json"), json!({ "request": "Live", "mode": "ask", "started": clock::wall(), "research": &lib }).to_string()).unwrap();
    let sleeper = Sleeper(Command::new("sleep").arg("30").current_dir(&live).spawn().unwrap());
    fs::write(live.join("pid"), sleeper.0.id().to_string()).unwrap();
    assert_rejected(delve_cli(&lib, &agents, &["runs", "1797000402", "--debrief", "--counterevidence"], &[]), "live run");
    // A report needs a completion marker. Do not follow a pid link to probe process state.
    fs::rename(live.join("pid"), base.join("unrelated-pid")).unwrap();
    symlink(base.join("unrelated-pid"), live.join("pid")).unwrap();
    let unfinished = delve_cli(&lib, &agents, &["runs", "1797000402", "--debrief", "--counterevidence"], &[]);
    assert!(!unfinished.status.success() && String::from_utf8_lossy(&unfinished.stderr).contains("no exit status"));
    drop(sleeper);

    // Unfinished: open outside run (no exit).
    let outside = agents.join("1797000403");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("request.json"), json!({ "request": "Out", "mode": "free", "started": clock::wall(), "research": &lib, "outside": true }).to_string()).unwrap();
    fs::write(outside.join("outside"), "").unwrap();
    assert_rejected(delve_cli(&lib, &agents, &["runs", "1797000403", "--debrief", "--counterevidence"], &[]), "open outside run");

    // Unfinished: no exit and no stopped marker.
    let no_exit = agents.join("1797000404");
    fs::create_dir_all(&no_exit).unwrap();
    fs::write(no_exit.join("request.json"), json!({ "request": "No exit", "mode": "ask", "started": 100, "research": &lib }).to_string()).unwrap();
    assert_rejected(delve_cli(&lib, &agents, &["runs", "1797000404", "--debrief", "--counterevidence"], &[]), "run with no exit");

    // Invalid: broken JSON and unknown mode.
    let bad_json = agents.join("1797000406");
    fs::create_dir_all(&bad_json).unwrap();
    fs::write(bad_json.join("request.json"), "{broken").unwrap();
    fs::write(bad_json.join("exit"), "0\n").unwrap();
    assert_rejected(delve_cli(&lib, &agents, &["runs", "1797000406", "--debrief", "--counterevidence"], &[]), "broken request.json");

    let bad_mode = agents.join("1797000408");
    fs::create_dir_all(&bad_mode).unwrap();
    fs::write(bad_mode.join("request.json"), json!({ "request": "Bad", "mode": "bogus", "started": 100, "research": &lib }).to_string()).unwrap();
    fs::write(bad_mode.join("exit"), "0\n").unwrap();
    assert_rejected(delve_cli(&lib, &agents, &["runs", "1797000408", "--debrief", "--counterevidence"], &[]), "unknown mode");

    // Path escapes and symlinked run folder.
    let external_run = base.join("external-run");
    fs::create_dir_all(&external_run).unwrap();
    fs::write(external_run.join("request.json"), json!({ "request": "Escape", "mode": "ask", "started": 100, "research": &lib }).to_string()).unwrap();
    fs::write(external_run.join("exit"), "0\n").unwrap();
    symlink(&external_run, agents.join("1797000407")).unwrap();
    for bad_run in ["../external-run", "1797000400/sub", ".hidden", "1797000407", "no-such-run"] {
        assert_rejected(delve_cli(&lib, &agents, &["runs", bad_run, "--debrief", "--counterevidence"], &[]), bad_run);
    }

    // Symlinked after/ directory must never be followed.
    let ext_after = base.join("ext-after");
    fs::create_dir_all(&ext_after).unwrap();
    fs::write(ext_after.join("q1.md"), "---\ntitle: Q1\nkind: question\n---\nSYMLINK_AFTER_DIR_LEAK\n").unwrap();
    let sym_after_run = agents.join("1797000409");
    fs::create_dir_all(&sym_after_run).unwrap();
    fs::write(sym_after_run.join("request.json"), json!({ "request": "Sym after", "mode": "ask", "started": 100, "research": &lib }).to_string()).unwrap();
    fs::write(sym_after_run.join("exit"), "0\n").unwrap();
    fs::write(sym_after_run.join("written.log"), format!("wrote\t{}\n", lib.join("pages/q1.md").display())).unwrap();
    symlink(&ext_after, sym_after_run.join("after")).unwrap();
    let sym_out = delve_cli(&lib, &agents, &["runs", "1797000409", "--debrief", "--counterevidence"], &[]);
    let sym_stdout = String::from_utf8_lossy(&sym_out.stdout);
    let sym_stderr = String::from_utf8_lossy(&sym_out.stderr);
    assert!(sym_out.status.success(), "symlinked after/ should report gap safely: {sym_stderr}");
    assert!(!sym_stdout.contains("SYMLINK_AFTER_DIR_LEAK") && !sym_stderr.contains("SYMLINK_AFTER_DIR_LEAK"));
    assert!(sym_stdout.to_lowercase().contains("symlink") || sym_stdout.to_lowercase().contains("after/"), "{sym_stdout}");
}

#[test]
fn counterevidence_rejects_flag_conflicts_and_non_reader_callers() {
    let base = TestDir::new("counterevidence-guards");
    let (lib, agents, run) = seed_rich_run(&base);

    // Flag conflicts and unrelated commands.
    for args in [
        &["runs", "1797000100", "--counterevidence"][..],
        &["runs", "--debrief", "--counterevidence"],
        &["runs", "1797000100", "1797000200", "--debrief", "--counterevidence"],
        &["runs", "1797000100", "--debrief", "--counterevidence", "--stop", "0"],
        &["runs", "1797000100", "--debrief", "--counterevidence", "--steps"],
        &["runs", "1797000100", "--debrief", "--counterevidence", "--wait"],
        &["runs", "1797000100", "--debrief", "--counterevidence", "--json"],
        &["runs", "1797000100", "--debrief", "--counterevidence", "--size", "800x600"],
        &["runs", "--scale", "2", "1797000100", "--counterevidence", "--debrief"],
        &["runs", "1797000100", "--debrief", "--child-of", "q-main", "--counterevidence"],
        &["runs", "1797000100", "--debrief", "--counterevidence", "--focus", "q-main"],
        &["runs", "1797000100", "--debrief", "--counterevidence", "--select", "children:0"],
        &["scan", "--counterevidence"],
        &["show", "q-main", "--counterevidence"],
    ] {
        let out = delve_cli(&lib, &agents, args, &[]);
        assert!(!out.status.success(), "expected refusal for {args:?}, stdout:\n{}", String::from_utf8_lossy(&out.stdout));
    }

    // Research agent (DELVE_AGENT).
    let lib_str = lib.to_str().unwrap();
    let agent_out = delve_cli(&lib, &agents, &["runs", "1797000100", "--debrief", "--counterevidence"], &[("DELVE_AGENT", lib_str)]);
    let agent_err = String::from_utf8_lossy(&agent_out.stderr);
    assert!(!agent_out.status.success() && agent_err.contains("user-only") && !agent_err.contains("Usage:"), "DELVE_AGENT must be refused as user-only: {agent_err}");

    // Logged external run (DELVE_AGENT_LOG alone, without DELVE_AGENT).
    let log_path = run.join("written.log");
    let logged_out = delve_cli(&lib, &agents, &["runs", "1797000100", "--debrief", "--counterevidence"], &[("DELVE_AGENT_LOG", log_path.to_str().unwrap())]);
    let logged_err = String::from_utf8_lossy(&logged_out.stderr);
    assert!(!logged_out.status.success() && logged_err.contains("user-only") && !logged_err.contains("Usage:"), "DELVE_AGENT_LOG alone must be refused as user-only: {logged_err}");

    // Navigator (DELVE_READ_ONLY).
    let nav_out = delve_cli(&lib, &agents, &["runs", "1797000100", "--debrief", "--counterevidence"], &[("DELVE_READ_ONLY", "1")]);
    let nav_err = String::from_utf8_lossy(&nav_out.stderr);
    assert!(!nav_out.status.success() && nav_err.contains("Navigator") && !nav_err.contains("Usage:"), "DELVE_READ_ONLY must be refused as Navigator: {nav_err}");
}

#[test]
fn counterevidence_keeps_ordinary_debrief_and_stop_output_unchanged() {
    let base = TestDir::new("counterevidence-ordinary-debrief");
    let lib = make_library(&base, "library");
    let agents = base.join("agents");
    fs::create_dir_all(&agents).unwrap();

    let q = "---\ntitle: Did the ledger balance?\nkind: question\nstate: answered\n---\nQuestion body.\n";
    let opp = "---\ntitle: Clerk recorded a shortfall\nkind: claim\nfrom: agent\nlabel: agent: DISPUTED\nsources:\n  - Vault audit book (read: full)\nparents:\n  - q-main | against\n---\nMay totals were short.\n";
    fs::write(lib.join("pages/q-main.md"), q).unwrap();
    fs::write(lib.join("pages/opp-shared.md"), opp).unwrap();

    let run = finish_run(&agents, &lib, "1797000500", "ask", "Did the ledger balance?", "Closing answer text here.");
    write_after_page(&run, &lib, "q-main", q, true);
    write_after_page(&run, &lib, "opp-shared", opp, true);

    let debrief_out = delve_cli(&lib, &agents, &["runs", "1797000500", "--debrief"], &[]);
    let debrief_text = String::from_utf8_lossy(&debrief_out.stdout);
    assert!(debrief_out.status.success(), "debrief stderr:\n{}", String::from_utf8_lossy(&debrief_out.stderr));
    assert!(debrief_text.contains("Run 1797000500 (ask, done): Did the ledger balance?"), "{debrief_text}");
    assert!(debrief_text.contains("Stop 0 is the closing answer"), "{debrief_text}");
    assert!(!debrief_text.to_lowercase().contains("counterevidence"), "ordinary debrief must stay unchanged:\n{debrief_text}");

    let stop0_out = delve_cli(&lib, &agents, &["runs", "1797000500", "--debrief", "--stop", "0"], &[]);
    let stop0_text = String::from_utf8_lossy(&stop0_out.stdout);
    assert!(stop0_out.status.success(), "stop 0 stderr:\n{}", String::from_utf8_lossy(&stop0_out.stderr));
    assert!(stop0_text.contains("Stop 0 of") && stop0_text.contains("Closing answer text here."), "{stop0_text}");
}
