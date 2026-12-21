use super::instructions::{ask_instructions, expand_instructions, instructions};
use super::launch::shell_line;
use super::*;

#[test]
fn shell_words() {
    assert_eq!(words(r#"delve add "Frank Fremont-Smith" --child-of macy"#), ["delve", "add", "Frank Fremont-Smith", "--child-of", "macy"]);
    assert_eq!(words("delve body macy <<'EOF'\ntext\nEOF"), ["delve", "body", "macy"]);
    assert_eq!(words(r#"delve source x 'Marks, "Manchurian" (1979)' | head"#), ["delve", "source", "x", r#"Marks, "Manchurian" (1979)"#]);
    assert_eq!(words(r#"delve rename a "say \"hi\"""#), ["delve", "rename", "a", r#"say "hi""#]);
}

fn line(kind: &str, content: Value) -> String {
    serde_json::json!({ "type": kind, "message": { "content": content } }).to_string()
}

#[test]
fn a_log_becomes_a_card() {
    let mut p = Progress::default();
    p.line(&line("assistant", serde_json::json!([{ "type": "tool_use", "id": "t1", "name": "WebSearch", "input": { "query": "Macy Transactions 1951" } }])));
    assert_eq!(p.doing, "Searching: Macy Transactions 1951");
    p.line(&line("assistant", serde_json::json!([{ "type": "tool_use", "id": "t2", "name": "Bash", "input": { "command": "delve add \"Sixth Macy conference\" --child-of macy-conferences" } }])));
    assert_eq!(p.doing, "Adding \"Sixth Macy conference\"");
    p.line(&line("assistant", serde_json::json!([{ "type": "tool_use", "id": "t3", "name": "Bash", "input": { "command": "ls /" } }])));
    assert_eq!(p.doing, "Adding \"Sixth Macy conference\"", "other commands don't change the line");
    p.line(r#"{"type":"result","subtype":"success","is_error":false,"result":"Found the Transactions.\nProposed: sixth-macy-conference"}"#);
    assert!(p.summary.as_deref().unwrap().starts_with("Found"));
    p.line("not json");
    let mut q = Progress::default();
    q.line(r#"{"type":"result","subtype":"error_max_turns","is_error":true,"result":""}"#);
    assert!(q.failed.is_some() && q.summary.is_none());
}

/// Each finished run writes one ledger line with Claude Code's own
/// cost, once: a restart (a new `Agents` on the same folders) writes
/// none again. A stopped run with no result still gets a line, its
/// cost unknown; a run still going gets none yet.
#[test]
fn a_finished_run_writes_one_ledger_line() {
    let root = crate::testdir::TestDir::unmade("agents-cost");
    let ledger = root.join("state/delve/model-cost.jsonl");
    let runs = root.join("agents");
    let make = |id: &str, meta: Value, log: &str, exit: Option<&str>| {
        let dir = runs.join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("request.json"), meta.to_string()).unwrap();
        fs::write(dir.join("log.jsonl"), log).unwrap();
        if let Some(code) = exit {
            fs::write(dir.join("exit"), code).unwrap();
        }
        dir
    };
    let result = include_str!("../models/claude-run-result.jsonl");
    make("1795828547", serde_json::json!({ "request": "r", "mode": "expand", "model": "claude/claude-opus-5-5", "research": "/r" }), &format!("{{\"type\":\"assistant\"}}\n{result}"), Some("0"));
    make("1795828600", serde_json::json!({ "request": "r", "mode": "free", "reply_to": "1795828547", "model": "claude/claude-sonnet-5-5", "research": "/r" }), result, Some("0"));
    // Stopped: killed before any result.
    let stopped = make("1795828700", serde_json::json!({ "request": "r", "mode": "ask", "question": "q", "research": "/r" }), "{\"type\":\"assistant\"}\n", None);
    fs::write(stopped.join("stopped"), "").unwrap();
    fs::write(stopped.join("pid"), "999999999").unwrap();
    // Not started yet (no pid, no exit: a command-line start mid-way): no line.
    make("1795828750", serde_json::json!({ "request": "r", "research": "/r" }), "", None);
    // Still going (its process lives in its folder): no line yet.
    let live = make("1795828800", serde_json::json!({ "request": "r", "research": "/r" }), "", None);
    let mut sleeper = Command::new("sleep").arg("30").current_dir(&live).spawn().unwrap();
    fs::write(live.join("pid"), sleeper.id().to_string()).unwrap();

    let mut agents = Agents::new(runs.clone(), PathBuf::from("/r"));
    agents.ledger = Some(ledger.clone());
    agents.poll();
    agents.poll();
    let lines = crate::cost::read(&ledger);
    assert_eq!(lines.len(), 3, "{lines:?}");
    let line = |run: &str| lines.iter().find(|l| l.run.as_deref() == Some(run)).unwrap().clone();
    let expand = line("1795828547");
    assert_eq!((expand.app.as_str(), expand.what.as_str(), expand.model.as_str(), expand.usage.cost), ("delve", "expand", "claude/claude-opus-5-5", Some(0.1010972)));
    assert_eq!((expand.usage.input, expand.usage.output, expand.usage.cache_read, expand.usage.cache_write), (6, 1301, 40086, 12887));
    assert_eq!(line("1795828600").what, "reply");
    let ask = line("1795828700");
    assert_eq!((ask.what.as_str(), ask.model.as_str(), ask.usage.cost), ("ask", "claude/?", None));
    // The card has it too.
    assert_eq!(agents.cards.iter().find(|c| c.id == "1795828547").and_then(|c| c.cost).and_then(|u| u.cost), Some(0.1010972));
    assert_eq!(agents.cards.iter().find(|c| c.id == "1795828700").and_then(|c| c.cost), None);

    // Delve restarts: nothing is written twice. The live one ends: its line.
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    fs::write(live.join("log.jsonl"), result).unwrap();
    fs::write(live.join("exit"), "0").unwrap();
    let mut again = Agents::new(runs.clone(), PathBuf::from("/r"));
    again.ledger = Some(ledger.clone());
    again.poll();
    again.poll();
    let lines = crate::cost::read(&ledger);
    assert_eq!(lines.len(), 4, "only the one that just ended: {lines:?}");
    assert_eq!(lines[3].run.as_deref(), Some("1795828800"));
    assert_eq!(lines[3].what, "agent");
    // Two windows polling the same runs: the marker is claimed first,
    // so the second writes nothing.
    let mut other = Agents::new(runs.clone(), PathBuf::from("/r"));
    other.ledger = Some(ledger.clone());
    other.poll();
    assert_eq!(crate::cost::read(&ledger).len(), 4);
    // Without a ledger (tests, shots) nothing is written.
    let _ = fs::remove_file(runs.join("1795828547/costed"));
    let mut quiet = Agents::new(runs.clone(), PathBuf::from("/r"));
    quiet.poll();
    assert_eq!(crate::cost::read(&ledger).len(), 4);
    let _ = fs::remove_dir_all(&root);
}

/// A run that ended before the ledger began is left to the run-folder
/// fallback, never back-filled.
#[test]
fn runs_from_before_the_ledger_are_not_written() {
    let root = crate::testdir::TestDir::unmade("agents-old");
    let dir = root.join("agents/1795000000");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("request.json"), serde_json::json!({ "request": "r", "research": "/r" }).to_string()).unwrap();
    let ledger = root.join("ledger.jsonl");
    assert_eq!(cost_line(Some(&ledger), &dir, "1795000000", &serde_json::json!({}), Some(crate::cost::LEDGER_FROM - 1), None), None);
    assert!(!ledger.exists() && !dir.join("costed").exists());
    // A write that fails says why, and isn't marked done.
    fs::create_dir_all(root.join("blocked.jsonl")).unwrap();
    assert!(cost_line(Some(&root.join("blocked.jsonl")), &dir, "1795000000", &serde_json::json!({}), Some(crate::cost::LEDGER_FROM + 1), None).is_some());
    assert!(!dir.join("costed").exists());
    // Two writers on one run (two windows): one line.
    let at = Some(crate::cost::LEDGER_FROM + 1);
    assert_eq!(cost_line(Some(&ledger), &dir, "1795000000", &serde_json::json!({}), at, None), None);
    assert_eq!(cost_line(Some(&ledger), &dir, "1795000000", &serde_json::json!({}), at, None), None);
    assert_eq!(crate::cost::read(&ledger).len(), 1);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn cards_come_back_from_their_folders() {
    let root = crate::testdir::TestDir::unmade("agents");
    let research = PathBuf::from("/r");
    let make = |id: &str, exit: Option<&str>, written: &str| {
        let dir = root.join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("request.json"), serde_json::json!({ "request": format!("ask {id}"), "focus": "macy", "focus_title": "Macy", "started": 100, "research": "/r" }).to_string()).unwrap();
        fs::write(dir.join("pid"), "999999999").unwrap();
        fs::write(dir.join("log.jsonl"), r#"{"type":"result","subtype":"success","result":"ok"}"#).unwrap();
        fs::write(dir.join("written.log"), written).unwrap();
        if let Some(code) = exit {
            fs::write(dir.join("exit"), code).unwrap();
        }
        dir
    };
    make("100", Some("0"), "added\tx\nwrote\t/r/thoughts/x.md\nwrote\t/r/thoughts/macy.md\nwrote\t/r/thoughts/x.md\n");
    make("200", None, "wrote\t/r/thoughts/y.md\n");
    make("300", Some("1"), "");
    // A process started in its folder: running. (A pid alone isn't
    // enough: 500's pid is this test, whose folder is elsewhere.)
    let live = make("500", None, "");
    let mut sleeper = Command::new("sleep").arg("30").current_dir(&live).spawn().unwrap();
    fs::write(live.join("pid"), sleeper.id().to_string()).unwrap();
    let reused = make("600", None, "");
    fs::write(reused.join("pid"), std::process::id().to_string()).unwrap();
    // Another research folder's agent isn't shown.
    let other = root.join("400");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("request.json"), r#"{"request":"x","research":"/elsewhere"}"#).unwrap();

    let mut agents = Agents::new(root.to_path_buf(), research.clone());
    agents.poll();
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    let ids: Vec<&str> = agents.cards.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["500", "600", "300", "200", "100"], "running first, then newest first");
    let card = |a: &Agents, id: &str| a.cards.iter().find(|c| c.id == id).unwrap().clone();
    assert_eq!(card(&agents, "500").state, State::Running);
    assert!(matches!(card(&agents, "600").state, State::Failed(_)), "a reused pid isn't the agent");
    let done = card(&agents, "100");
    assert_eq!(done.state, State::Done);
    assert_eq!(done.added, ["x"]);
    assert_eq!(done.touched, [PathBuf::from("/r/thoughts/x.md"), PathBuf::from("/r/thoughts/macy.md")]);
    assert_eq!(done.thoughts(), ["x", "macy"]);
    assert!(matches!(card(&agents, "200").state, State::Failed(_)), "no process, no exit: it died");
    assert!(matches!(card(&agents, "300").state, State::Failed(_)));
    // Finished agents that wrote something are handed over, once.
    let finished = agents.take_finished();
    assert_eq!(finished.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["200", "100"]);
    agents.poll();
    assert!(agents.take_finished().is_empty());
    // A new session hands them over again while git can't show them
    // committed (here there's no repo), dismissed or not; not once
    // they're marked committed.
    let mut again = Agents::new(root.to_path_buf(), research);
    again.dismiss("100");
    again.poll();
    assert_eq!(again.take_finished().len(), 2);
    assert!(!again.cards.iter().any(|c| c.id == "100"));
    assert!(root.join("300").join("committed").exists(), "wrote nothing: nothing to commit");
    fs::write(root.join("200").join("committed"), "").unwrap();
    let mut third = Agents::new(root.to_path_buf(), PathBuf::from("/r"));
    third.poll();
    assert_eq!(third.take_finished().iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["100"]);
    let _ = fs::remove_dir_all(root);
}

/// A real agent (Claude Code, on your login) making a spoken-style edit
/// on a scratch research copy: `DELVE_LIVE=/path/to/research cargo test
/// live_agent -- --ignored --nocapture`.
#[test]
#[ignore]
fn live_agent_makes_an_edit() {
    let Some(research) = std::env::var_os("DELVE_LIVE").map(PathBuf::from) else { return };
    let research = fs::canonicalize(research).unwrap();
    let root = research.parent().unwrap().join("live-agents");
    let mut agents = Agents::new(root, research.clone());
    let id = agents.start("label the link to that one disputed, and add a source to this: Heims, The Cybernetics Group (1991)", "macy-conferences", "Macy conferences", Some(("frank-fremont-smith", "Frank Fremont-Smith"))).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(600);
    while agents.running() > 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_secs(5));
        agents.poll();
    }
    let card = agents.cards.iter().find(|c| c.id == id).unwrap().clone();
    println!("state {:?}\nsummary {:?}\ntouched {:?}", card.state, card.summary, card.touched);
    let review = agents.review(&research.join("thoughts/macy-conferences.md")).expect("a review");
    for line in describe_review(&review) {
        println!("{line}");
    }
}

fn describe_review(review: &Review) -> Vec<String> {
    crate::review::describe(review.before.as_deref().unwrap_or(""), &review.after, |id| id.to_string())
}

#[test]
fn copies_from_before_make_the_review() {
    let base = crate::testdir::TestDir::unmade("agents-review");
    let (root, research) = (base.join("agents"), base.join("research"));
    let path = research.join("thoughts/macy.md");
    let new = research.join("thoughts/fresh.md");
    let agent = |id: &str, request: &str| {
        let dir = root.join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("request.json"), serde_json::json!({ "request": request, "research": research }).to_string()).unwrap();
        dir
    };
    fs::create_dir_all(research.join("thoughts")).unwrap();
    let one = agent("1", "label it");
    keep_copies(&one, &[(path.clone(), Some("v0".into()), Some("v1".into())), (new.clone(), None, Some("n1".into()))]);
    keep_copies(&one, &[(path.clone(), Some("v1".into()), Some("v2".into()))]);
    let two = agent("2", "add a source");
    keep_copies(&two, &[(path.clone(), Some("v2".into()), Some("v3".into()))]);
    fs::write(&path, "v3").unwrap();
    fs::write(&new, "n1").unwrap();
    let agents = Agents::new(root.clone(), research.clone());
    let review = agents.review(&path).unwrap();
    assert_eq!(review, Review { request: "add a source".into(), agents: 2, before: Some("v0".into()), after: "v3".into(), changed_since: false }, "first before, last after");
    assert_eq!(agents.review(&new).unwrap().before, None, "made by the agent");
    assert!(agents.review(&research.join("thoughts/other.md")).is_none());
    // Accepted (or edited) since: nothing to review or put back.
    fs::write(&path, "v3 accepted").unwrap();
    assert!(agents.review(&path).unwrap().changed_since);
    // The next agent starts from what stood; the old ones aren't chained.
    let three = agent("3", "rename");
    keep_copies(&three, &[(path.clone(), Some("v3 accepted".into()), Some("v4".into()))]);
    fs::write(&path, "v4").unwrap();
    let review = agents.review(&path).unwrap();
    assert_eq!((review.before.as_deref(), review.agents, review.changed_since), (Some("v3 accepted"), 1, false));
    let _ = fs::remove_dir_all(base);
}

#[test]
fn a_launch_records_its_mode_and_locks_the_tools() {
    let research = Path::new("/r/library");
    let ask = Launch::new(research, RunMode::Ask { question: "Who paid?".into() }, "", "macy", "Macy", None);
    let meta = ask.meta(7);
    assert_eq!((meta["mode"].as_str(), meta["question"].as_str(), meta["limit"].as_u64(), meta["request"].as_str()), (Some("ask"), Some("Who paid?"), Some(ASK_LIMIT), Some("Who paid?")));
    assert_eq!(RunMode::from_meta(&meta), RunMode::Ask { question: "Who paid?".into() });
    assert_eq!(RunMode::from_meta(&serde_json::json!({ "request": "old" })), RunMode::Free, "an old request.json is a free one");
    let expand = Launch::new(research, RunMode::Expand, "", "macy", "Macy", None);
    assert_eq!(expand.meta(7)["mode"].as_str(), Some("expand"));
    assert_eq!(expand.request, "Expand \"Macy\"");
    let opus = ModelId::research();
    let line = dry_run(research, RunMode::Expand, "", "macy", "Macy", &opus).unwrap();
    assert!(line.starts_with("DELVE_LIMIT=600 "), "{line}");
    for flag in ["--restricted", "'Bash(delve *)'", "dontAsk", "--strict-mcp-config", "claude-opus-5-5", "--append-system-prompt", "--add-dir /r/library", "DELVE_MODEL=claude/claude-opus-5-5"] {
        assert!(line.contains(flag), "{flag} in {line}");
    }
    assert!(dry_run(research, RunMode::Ask { question: "Who paid?".into() }, "", "macy", "Macy", &opus).unwrap().starts_with("DELVE_LIMIT=900 "));
    // The lock is unchanged: one allow rule for delve, which `delve
    // page <<'EOF'` and `delve report <<'EOF'` match just as `delve
    // body ID <<'EOF'` does (the command is `delve` and its words).
    assert!(line.contains("--allowedTools \\\n  'Bash(delve *)' WebSearch WebFetch --permission-mode dontAsk"), "{line}");
    // (The instructions are one quoted argument: their ' is written '\''.)
    assert!(line.contains(r"- delve page <<'\''EOF'\''") && line.contains(r"delve report <<'\''EOF'\''"), "the instructions in the dry run name them");
    for (command, word) in [("delve body macy <<'EOF'\nText.\nEOF", "body"), ("delve page <<'EOF'\ntitle: X\n---\nText.\nEOF", "page"), ("delve report <<'EOF'\npage x \"y\"\nEOF", "report")] {
        assert_eq!(words(command)[..2], ["delve", word], "{command}");
    }
    // The run record names its model.
    assert_eq!(expand.meta(7)["model"].as_str(), Some("claude/claude-opus-5-5"));
    let sonnet = ModelId::new(models::Backend::Claude, "claude-sonnet-5-5");
    assert_eq!(Launch::new(research, RunMode::Expand, "", "macy", "Macy", None).on(&sonnet).meta(7)["model"].as_str(), Some("claude/claude-sonnet-5-5"));
    assert!(dry_run(research, RunMode::Expand, "", "macy", "Macy", &sonnet).unwrap().contains("--model claude-sonnet-5-5"));
    // A backend that can't be held to the research limits is refused.
    let codex = ModelId::new(models::Backend::Codex, "gpt-5.5");
    let why = dry_run(research, RunMode::Expand, "", "macy", "Macy", &codex).unwrap_err();
    assert!(why.contains("Codex can't run Expand"), "{why}");
    let never = crate::testdir::TestDir::unmade("refused-never-made");
    let mut agents = Agents::new(never.to_path_buf(), research.to_path_buf());
    assert!(agents.start_ask_on(&codex, "Who paid?", "macy", "Macy").unwrap_err().contains("Codex can't run Ask"));
    assert!(!never.exists(), "refused before any folder is made");
}

/// Today's Claude flags, word for word, except reading has no allow
/// rule (so it stays in the library).
#[test]
fn claude_runs_start_exactly_as_before() {
    let launch = Launch::new(Path::new("/r/library"), RunMode::Expand, "", "macy", "Macy", None);
    let args: Vec<String> = launch.arguments(Path::new("/bin/claude")).iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let mut expected: Vec<String> = ["-c", r#"timeout --foreground -k 30 "$DELVE_LIMIT" "$@" > log.jsonl 2> err.log; echo $? > exit"#, "sh", "/bin/claude", "-p", "Expand \"Macy\" [macy].", "--model", "claude-opus-5-5", "--restricted", "--tools", "Bash,Read,Glob,Grep,WebSearch,WebFetch", "--allowedTools", "Bash(delve *)", "WebSearch", "WebFetch"]
        .into_iter()
        .chain(["--permission-mode", "dontAsk", "--strict-mcp-config", "--disable-slash-commands", "--no-session-persistence", "--output-format", "stream-json", "--verbose", "--add-dir", "/r/library", "--append-system-prompt"])
        .map(str::to_string)
        .collect();
    expected.push(launch.instructions.clone());
    assert_eq!(args, expected);
    // A free request is held the same way.
    let free = Launch::new(Path::new("/r/library"), RunMode::Free, "label it", "macy", "Macy", None);
    assert!(free.arguments(Path::new("claude")).iter().any(|a| a == "Bash(delve *)"));
}

/// A start (the window's, and `delve expand ID --start`) runs exactly
/// the dry run's command line: a stub in the model's place records the
/// arguments and environment it got. Then the 3-at-once refusal.
#[test]
fn a_start_runs_what_the_dry_run_prints() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let base = crate::testdir::TestDir::unmade("start");
    let (root, research) = (base.join("agents"), base.join("library"));
    fs::create_dir_all(&research).unwrap();
    let script = [
        "#!/bin/sh",
        r#"for a in "$@"; do printf '%s\0' "$a"; done > args"#,
        r#"for k in DELVE_LIMIT DELVE_DIR DELVE_AGENT DELVE_AGENT_LOG DELVE_MODEL; do printf '%s=%s\0' "$k" "$(printenv "$k")"; done > env"#,
        r#"echo '{"type":"result","subtype":"success","result":"Stub: nothing done."}'"#,
    ];
    let stub = crate::testdir::script(&base, "claude", &(script.join("\n") + "\n"));
    let mut agents = Agents::new(root.clone(), research.clone());
    agents.stand_in = Some(stub);
    let opus = ModelId::research();
    let id = agents.start_expand_on(&opus, "macy", "Macy").unwrap();
    let card = agents.wait(&id, std::time::Duration::from_millis(20)).unwrap();
    assert_eq!((card.state, card.mode, card.summary.as_deref()), (State::Done, RunMode::Expand, Some("Stub: nothing done.")));
    let dir = root.join(&id);
    assert!(dir.join("request.json").exists() && dir.join("pid").exists());
    let split = |name: &str| -> Vec<OsString> {
        let bytes = fs::read(dir.join(name)).unwrap();
        bytes.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| OsString::from_vec(p.to_vec())).collect()
    };
    let env: Vec<(String, OsString)> = split("env")
        .into_iter()
        .map(|pair| {
            let pair = pair.into_string().unwrap();
            let (key, value) = pair.split_once('=').unwrap();
            (key.to_string(), OsString::from(value))
        })
        .collect();
    let log = env.iter().find(|(k, _)| k == "DELVE_AGENT_LOG").map(|(_, v)| PathBuf::from(v)).unwrap();
    assert_eq!(log, dir.join("written.log"));
    // The dry run says RUN for the folder it hasn't made.
    let env: Vec<(&str, OsString)> = env.iter().map(|(k, v)| (k.as_str(), if k == "DELVE_AGENT_LOG" { OsString::from("RUN/written.log") } else { v.clone() })).collect();
    let mut arguments = Launch::new(&research, RunMode::Expand, "", "macy", "Macy", None).arguments(Path::new("claude"))[..4].to_vec();
    arguments.extend(split("args"));
    assert_eq!(shell_line(&env, &arguments), dry_run(&research, RunMode::Expand, "", "macy", "Macy", &opus).unwrap());

    // Three running on this library: the fourth is refused, and makes no folder.
    let mut sleepers = Vec::new();
    for n in 1..=3 {
        let busy = root.join(format!("busy-{n}"));
        fs::create_dir_all(&busy).unwrap();
        fs::write(busy.join("request.json"), serde_json::json!({ "request": "x", "research": research }).to_string()).unwrap();
        let sleeper = Command::new("sleep").arg("30").current_dir(&busy).spawn().unwrap();
        fs::write(busy.join("pid"), sleeper.id().to_string()).unwrap();
        sleepers.push(sleeper);
    }
    let before = fs::read_dir(&root).unwrap().count();
    agents.poll();
    let why = agents.start_ask_on(&opus, "Who paid?", "macy", "Macy").unwrap_err();
    for mut sleeper in sleepers {
        let _ = sleeper.kill();
        let _ = sleeper.wait();
    }
    assert!(why.contains("3 agents are already running"), "{why}");
    assert_eq!(fs::read_dir(&root).unwrap().count(), before);
    let _ = fs::remove_dir_all(base);
}

/// `--wait` reads the run as ended only once `exit` has its number: the
/// shell makes the file empty first, and a clean run read in that gap
/// looked failed (review of the terminal start, Nov 28 2026).
#[test]
fn wait_waits_through_an_empty_exit_file() {
    let base = crate::testdir::TestDir::unmade("wait-gap");
    let (root, research) = (base.join("agents"), base.join("library"));
    let dir = root.join("1764170000");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(&research).unwrap();
    fs::write(dir.join("request.json"), serde_json::json!({ "request": "x", "mode": "expand", "research": research }).to_string()).unwrap();
    fs::write(dir.join("log.jsonl"), r#"{"type":"result","subtype":"success","result":"Done."}"#.to_string() + "\n").unwrap();
    let mut sleeper = Command::new("sleep").arg("30").current_dir(&dir).spawn().unwrap();
    fs::write(dir.join("pid"), sleeper.id().to_string()).unwrap();
    fs::write(dir.join("exit"), "").unwrap();
    // The number lands a moment later, while the run is still alive.
    let late = dir.join("exit");
    let writer = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        fs::write(late, "0\n").unwrap();
    });
    let mut agents = Agents::new(root, research);
    let card = agents.wait("1764170000", std::time::Duration::from_millis(20)).unwrap();
    writer.join().unwrap();
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    assert_eq!(card.state, State::Done);
    let _ = fs::remove_dir_all(base);
}

#[test]
fn a_reply_run_carries_the_earlier_run_and_names_it() {
    let to = ReplyTo { run: "1795828547".into(), request: "What rivals Aristotle's logic?".into(), answer: "Six rivals; two rest on a primary.".into() };
    let launch = Launch::reply(Path::new("/r/library"), "Read Frege's §3 for me", "macy", "Macy", to.clone());
    let message = launch.message();
    let (asked, answered, user) = (message.find("What rivals").unwrap(), message.find("Six rivals").unwrap(), message.find("Read Frege").unwrap());
    assert!(asked < answered && answered < user, "the request, its answer, then the user's words: {message}");
    assert!(message.contains("run 1795828547"));
    let meta = launch.meta(5);
    assert_eq!(meta["reply_to"], "1795828547");
    assert_eq!((meta["mode"].as_str(), meta["request"].as_str(), meta["limit"].as_u64()), (Some("free"), Some("Read Frege's §3 for me"), Some(TIME_LIMIT)));
    // Held like any `/` run.
    let args: Vec<String> = launch.arguments(Path::new("claude")).iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let free = Launch::new(Path::new("/r/library"), RunMode::Free, "x", "macy", "Macy", None);
    let plain: Vec<String> = free.arguments(Path::new("claude")).iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let flags = |a: &[String]| a.iter().filter(|x| x.starts_with("--")).cloned().collect::<Vec<_>>();
    assert_eq!(flags(&args), flags(&plain), "the same lock as a plain / run");
    assert!(free.meta(5).get("reply_to").is_none(), "a plain run names none");
    // A long answer is cut, and says so.
    let long = ReplyTo { answer: "word ".repeat(REPLY_ANSWER_MAX), ..to };
    assert!(Launch::reply(Path::new("/r"), "go", "m", "M", long).message().contains("…(cut here"));
}

#[test]
fn an_outside_run_opens_logs_and_finishes() {
    let root = crate::testdir::TestDir::unmade("outside");
    let mut agents = Agents::new(root.to_path_buf(), PathBuf::from("/r"));
    let ledger = root.join("ledger.jsonl");
    agents.ledger = Some(ledger.clone());
    assert!(agents.start_outside("  ", "", "", "t3/x", now()).is_err(), "it says what it researches");
    let (run, dir) = agents.start_outside("AI,  robots and the economy", "macy", "Macy", "t3/claude-opus-5-5", now()).unwrap();
    let card = |a: &Agents| a.cards.iter().chain(&a.closed).find(|c| c.id == run).cloned().unwrap();
    assert_eq!(card(&agents).state, State::Running, "open with no process to watch");
    assert_eq!(card(&agents).request, "AI, robots and the economy");
    assert_eq!(card(&agents).model.as_deref(), Some("t3/claude-opus-5-5"));
    assert!(agents.record(&run).unwrap().running);
    // What `delve` writes under DELVE_AGENT_LOG lands in its folder.
    fs::write(dir.join("written.log"), "added\tai-robots\nwrote\t/r/pages/ai-robots.md\n").unwrap();
    agents.poll();
    assert_eq!(card(&agents).doing, "Working outside Delve; last added ai-robots", "never 'Starting' for hours");
    // Delve's own runs finish on their own; an empty report is refused.
    assert!(agents.finish_outside(&run, " \n").unwrap_err().contains("empty"));
    agents.finish_outside(&run, "The straight answer.\n").unwrap();
    let done = card(&agents);
    assert_eq!(done.state, State::Done);
    assert_eq!(done.summary.as_deref(), Some("The straight answer."));
    assert_eq!(done.added, ["ai-robots"]);
    assert_eq!(done.doing, "Ran outside Delve");
    // The agent commits its own pages, and Delve didn't pay for it.
    assert!(agents.take_finished().is_empty(), "the window never takes an outside run's files");
    assert!(dir.join("committed").exists());
    assert!(!ledger.exists(), "no cost line for a run Delve didn't make");
    // Stopping an open one from the window ends it and frees its slot.
    let (open, _) = agents.start_outside("to stop", "", "", "t3/x", now()).unwrap();
    assert_eq!(agents.running(), 1);
    agents.stop(&open);
    assert_eq!(agents.running(), 0);
    assert_eq!(agents.cards.iter().chain(&agents.closed).find(|c| c.id == open).unwrap().state, State::Stopped);
    assert!(agents.is_outside(&open) && !agents.is_outside("100"));
    assert!(agents.finish_outside(&open, "late").unwrap_err().contains("ended from Delve's window"));
    assert!(agents.history().iter().any(|c| c.id == run), "in the run log");
    assert!(agents.finish_outside(&run, "again").unwrap_err().contains("already finished"));
    // A Delve run can't be finished from outside.
    let own = root.join("100");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("request.json"), serde_json::json!({ "request": "x", "started": 100, "research": "/r" }).to_string()).unwrap();
    assert!(agents.finish_outside("100", "x").unwrap_err().contains("started by Delve"));
    // One left open past its limit says why it stopped.
    let (late, late_dir) = agents.start_outside("left open", "", "", "t3/x", now() - OUTSIDE_LIMIT - 1).unwrap();
    let state = agents.cards.iter().chain(&agents.closed).find(|c| c.id == late).unwrap().state.clone();
    assert!(matches!(&state, State::Failed(why) if why.contains("delve run finish")), "{state:?}");
    assert!(!alive(&late_dir));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn history_keeps_closed_runs_newest_first() {
    let root = crate::testdir::TestDir::unmade("history");
    let make = |id: &str, started: u64, exit: Option<&str>, log: &str| {
        let dir = root.join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("request.json"), serde_json::json!({ "request": format!("run {id}"), "focus": "macy", "started": started, "research": "/r" }).to_string()).unwrap();
        fs::write(dir.join("pid"), "999999999").unwrap();
        fs::write(dir.join("log.jsonl"), log).unwrap();
        fs::write(dir.join("written.log"), "").unwrap();
        if let Some(code) = exit {
            fs::write(dir.join("exit"), code).unwrap();
        }
        dir
    };
    let result = |text: &str| format!("{}\n", serde_json::json!({ "type": "result", "subtype": "success", "result": text }));
    make("100", 100, Some("0"), &result("first"));
    make("200", 200, Some("0"), &result("second"));
    make("300", 300, Some("1"), "");
    // A big finished log: only its tail is read, and the answer is there.
    let filler = line("assistant", serde_json::json!([{ "type": "tool_use", "id": "t", "name": "WebSearch", "input": { "query": "é".repeat(200) } }]));
    let big = format!("{}{}", format!("{filler}\n").repeat((LOG_TAIL as usize / filler.len()) * 3), result("big answer"));
    assert!(big.len() as u64 > 2 * LOG_TAIL);
    make("400", 400, Some("0"), &big);
    // A run still going isn't in the log.
    let live = make("500", 500, None, "");
    let mut sleeper = Command::new("sleep").arg("30").current_dir(&live).spawn().unwrap();
    fs::write(live.join("pid"), sleeper.id().to_string()).unwrap();
    fs::write(root.join("100").join("dismissed"), "").unwrap();

    let mut agents = Agents::new(root.to_path_buf(), PathBuf::from("/r"));
    agents.poll();
    let ids = |a: &Agents| a.history().iter().map(|c| c.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&agents), ["400", "300", "200", "100"], "closed runs too, failed too, newest first");
    assert!(!agents.cards.iter().any(|c| c.id == "100"), "a closed card is off the board");
    let card = |a: &Agents, id: &str| a.history().into_iter().find(|c| c.id == id).unwrap();
    assert_eq!(card(&agents, "100").summary.as_deref(), Some("first"));
    assert_eq!(card(&agents, "400").summary.as_deref(), Some("big answer"));
    assert!(agents.progress["400"].read == big.len() as u64);
    assert!(matches!(card(&agents, "300").state, State::Failed(_)));
    // Closing one now keeps it in the log, before and after a poll.
    agents.dismiss("200");
    assert_eq!(ids(&agents), ["400", "300", "200", "100"]);
    agents.poll();
    assert_eq!(ids(&agents), ["400", "300", "200", "100"]);
    assert_eq!(card(&agents, "200").summary.as_deref(), Some("second"));
    // The debrief finds each run's folder.
    assert_eq!(folder_of("400"), root.join("400"));
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn committed_agents_are_marked_at_startup() {
    let base = crate::testdir::TestDir::unmade("committed");
    let (root, research) = (base.join("agents"), base.join("research"));
    fs::create_dir_all(research.join("thoughts")).unwrap();
    let git = |args: &[&str]| assert!(Command::new("git").arg("-C").arg(&research).args(args).output().unwrap().status.success());
    git(&["init", "-q"]);
    let (done, fresh) = (research.join("thoughts/done.md"), research.join("thoughts/fresh.md"));
    fs::write(&done, "x").unwrap();
    git(&["add", "."]);
    git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"]);
    fs::write(&fresh, "y").unwrap();
    for (id, path) in [("1", &done), ("2", &fresh)] {
        let dir = root.join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("request.json"), serde_json::json!({ "request": "r", "research": research }).to_string()).unwrap();
        fs::write(dir.join("exit"), "0").unwrap();
        fs::write(dir.join("written.log"), format!("wrote\t{}\n", path.display())).unwrap();
    }
    let mut agents = Agents::new(root.clone(), research.clone());
    agents.poll();
    assert_eq!(agents.take_finished(), [("2".to_string(), vec![fresh])], "only the uncommitted one");
    assert!(root.join("1/committed").exists() && !root.join("2/committed").exists());
    let _ = fs::remove_dir_all(base);
}

#[test]
fn the_command_sheet_offers_the_group_kind() {
    // Review of 7.1a: research agents make groups with the kind, seat in where:.
    let sheet = rules(Path::new("/r/research"));
    assert!(sheet.contains("delve kind ID claim|question|hunch|position|work|group|person|none"), "{sheet}");
    assert!(sheet.contains("group: a firm, foundation, party, agency, club or state body, with its seat in where:") && sheet.contains("none: an event)"), "{sheet}");
    // The kinds list defines group too, and no longer calls a group a plain thing.
    assert!(sheet.contains("\n- group: a firm, foundation, party, agency, club or state body that acts."), "{sheet}");
    // Step 7.5a: and a person, which is no longer a plain thing either.
    assert!(sheet.contains("person: one person, born to died in when:") && sheet.contains("\n- person: one person. Born to died in `when:`"), "{sheet}");
    assert!(sheet.contains("\n- none: a plain thing, like an event. No label.") && !sheet.contains("an event or a group"), "{sheet}");
}

/// To-read part 1 review: a re-tag reaches the debrief only through a
/// `report read` line, so the sheet tells agents to send one.
#[test]
fn the_command_sheet_says_to_report_a_retag() {
    let sheet = rules(Path::new("/r/research"));
    let line = sheet.lines().find(|l| l.starts_with("- delve source ID N --read HOW")).unwrap_or_else(|| panic!("{sheet}"));
    assert!(line.contains("report read ID N HOW"), "{line}");
}

#[test]
fn instructions_name_the_rules_and_the_start() {
    let text = instructions(Path::new("/r/research"), "macy-conferences", "Macy conferences", Some(("bateson", "Gregory Bateson")));
    assert!(text.contains("\"Gregory Bateson\" [bateson] selected") && text.contains("30 minutes"));
    assert!(text.contains("label this disputed"));
    assert!(text.contains("Wikipedia") && text.contains("primary") && text.contains("[macy-conferences]"));
    assert!(text.contains("/r/research/README.md") && text.contains("/r/research/FORMAT.md") && text.contains("/r/research/pages/"));
    assert!(text.contains("hunch: an idea with no source yet") && text.contains("never change them") && text.contains("unconfirmed (`agent: LABEL`)"));
    assert!(text.contains("delve kind") && text.contains("delve stance") && text.contains("delve subject") && text.contains("delve when"));
    assert!(!text.contains("thoughts/README.md") && !text.contains("proposed"), "no old format words");
    // Expand and Ask: their own limits and steps, the same rules.
    let research = Path::new("/r/library");
    let expand = expand_instructions(research, "macy-conferences", "Macy conferences");
    assert!(expand.contains("3 to 5 pages") && expand.contains("never more than 5") && expand.contains("10 minutes"), "{expand}");
    assert!(expand.contains("fewer than 3") && expand.contains("say so plainly") && expand.contains("hunch"));
    assert!(expand.contains("`stance: for`") && expand.contains("when: and where:") && expand.contains("never made again"));
    assert!(expand.contains("one `delve page` call: `child-of: macy-conferences`") && expand.contains("under its `child-of: macy-conferences` line, `link-label: documented`"), "{expand}");
    let ask = ask_instructions(research, "macy-conferences", "Macy conferences", "Who paid for it?");
    assert!(ask.contains("asked: \"Who paid for it?\"") && ask.contains("15 minutes") && ask.contains("`child-of: macy-conferences` and `kind: question` (it starts open)"));
    assert!(ask.contains("`id: QUESTION`") && ask.contains("Add `question: answered` only when the record answers it"), "{ask}");
    assert!(ask.contains("can't settle it, say so plainly") && ask.contains("For and Against") && ask.contains("Only one"));
    // The question page exists before anything is linked under it.
    assert!(ask.find("Make one question page").unwrap() < ask.find("--child-of QUESTION").unwrap());
    // The cap per run (Nov 29 2026): Ask and a free request say it; Expand keeps its own smaller limit.
    for said in [&text, &ask] {
        assert!(said.contains("Extend an existing page before making a new one") && said.contains("15 new pages at most: delve refuses the next one"), "{said}");
    }
    // Ask still changes only its own pages: extending there is linking, or adding to what it made.
    assert!(ask.contains("add to a page this run made") && !ask.contains("(delve body, source, link)"), "{ask}");
    assert!(text.contains("(delve body, source, link)"), "{text}");
    assert!(!expand.contains("15 new pages"), "{expand}");
    for text in [&expand, &ask] {
        // Duplicates: find before every add (Nov 28 2026).
        assert!(text.contains("Run `delve find \"TITLE\"` before every `delve add` or new page, and link to a match instead of making a new page.") && text.contains("- delve find \"TEXT\""), "{text}");
        assert!(text.contains("(not a hunch's)") && text.contains("A hunch's link gets no label"));
        assert!(text.contains("Primary documents first") && text.contains("Wikipedia") && text.contains("/r/library/README.md") && text.contains("never change them"));
    }
    // Every mode: sources say how they were read, and the structured
    // report comes before the free-text one, which stays.
    for text in [&text, &expand, &ask] {
        assert!(text.contains(r#"delve source ID "TEXT" --read HOW"#) && text.contains("full, excerpts, abstract, summary"), "{text}");
        // The report in one call; each line is still a single command.
        assert!(text.contains("one `delve report` call holding every line") && text.contains("delve report <<'EOF'\npage ID \"NOTE\"\nread ID N HOW\nfix ID \"NOTE\"\nfollowup \"TEXT\" [ID]\nEOF"), "{text}");
        for line in ["- page ID \"NOTE\" for each page", "- read ID N HOW for each source", "- fix ID \"NOTE\" for a change", "- followup \"TEXT\" [ID] for each thing left open", "`delve report page ID \"NOTE\"`, which still works"] {
            assert!(text.contains(line), "{line}");
        }
        assert!(text.contains("a site that blocked you goes here too") && text.contains("often the centre page"));
        // Step 7.7a: an idea refused for want of a source is a sorted
        // refused line, not a follow-up.
        let refused = "- refused \"TEXT\" --could-be|--no-record|--ruled-out [--page ID] [--settles \"WHAT\"] for each link, tie or claim you refused for want of a source, instead of a follow-up";
        assert!(text.contains(refused), "{text}");
        assert!(text.contains("--could-be if") && text.contains("--no-record if") && text.contains("--ruled-out if") && text.contains("--settles names that source"), "{text}");
        let followup = text.lines().find(|l| l.starts_with("- followup ")).unwrap();
        assert!(!followup.to_lowercase().contains("refus"), "the followup line no longer covers refusals: {followup}");
        assert!(text.find("- followup ").unwrap() < text.find("- refused ").unwrap(), "the refused line comes under followup");
        assert!(text.contains("A hunch carries a `settles:` line too"), "the rules sheet: {text}");
        assert!(text.find("delve report <<'EOF'\npage").unwrap() < text.rfind("Finish with a short closing report").unwrap());
        // Pages in one call, the single commands kept for fixes, and
        // every here-document a Bash call of its own.
        assert!(text.contains("- delve page <<'EOF'") && text.contains("Write each new page in one call, once its research is done: `delve page`, never field by field."), "{text}");
        assert!(text.contains("title: Chrysippus's five indemonstrable arguments\nchild-of: stoic-logic\nlink-label: documented\nstance: for\ncite: 1\n") && text.contains(" --read excerpts\n---\n"));
        assert!(text.contains("Use the single commands above for fixes and small changes afterwards") && text.contains("- delve add \"TITLE\" --child-of ID") && text.contains("- delve body ID <<'EOF'"));
        assert!(text.contains("Run `delve page`, `delve body` and `delve report <<'EOF'` each as a Bash call of its own"));
    }
    assert!(expand.contains("its sources (each with --read") && ask.contains("sources (each with --read"));
    // The truth rules the Navigator reuses haven't moved.
    let rules = rules(research);
    let short = &rules[rules.find("In short:").unwrap()..rules.find("How you write:").unwrap()];
    assert!(short.contains("Primary documents first") && !short.contains("delve page"));
    // Ask: a question about Delve or the library is answered in words.
    assert!(ask.contains("about Delve itself, the library's format, its labels, kinds or rules") && ask.contains("answer it in words only") && ask.contains("make no pages and run no delve command that writes"));
    assert!(ask.find("answer it in words only").unwrap() < ask.find("Make one question page").unwrap());
    assert!(!expand.contains("words only"));
    assert_eq!(describe("Bash", &serde_json::json!({ "command": "delve report page x \"note\"" })).as_deref(), Some("Writing the report"));
    assert_eq!(describe("Bash", &serde_json::json!({ "command": "delve find --limit 3 \"secret societies\" --json" })).as_deref(), Some("Looking for \"secret societies\""));
    assert_eq!(describe("Bash", &serde_json::json!({ "command": "delve find --dupes" })).as_deref(), Some("Looking for duplicate pages"));
    assert_eq!(describe("Bash", &serde_json::json!({ "command": "delve report <<'EOF'\npage x \"note\"\nEOF" })).as_deref(), Some("Writing the report"));
    assert_eq!(describe("Bash", &serde_json::json!({ "command": "delve page <<'EOF'\ntitle: Stoic logic\nchild-of: logic\n---\nText.\nEOF" })).as_deref(), Some("Writing the page \"Stoic logic\""));
    assert_eq!(describe("Bash", &serde_json::json!({ "command": "delve page <<'EOF'\nid: stoic-logic\nkind: position\nEOF" })).as_deref(), Some("Writing the page stoic-logic"));
    assert_eq!((RunMode::Free.limit(), RunMode::Expand.limit(), RunMode::Ask { question: "q".into() }.limit()), (30 * 60, 10 * 60, 15 * 60));
    assert_eq!(plain("**DOCUMENTED:** the `delve` *thing*"), "DOCUMENTED: the delve thing");
    assert_eq!(plain("Short answer: [[Faith and awareness]] is weakest"), "Short answer: Faith and awareness is weakest");
    // `![[x.pdf]]` (a file, 10.2a) reads as its name: the `!` goes too.
    assert_eq!(plain("See ![[x.pdf]] and [[B]]"), "See x.pdf and B");
    assert_eq!(elapsed(30), "30 s");
    assert_eq!(elapsed(3900), "1 h 5 min");
}

#[test]
fn record_reads_elapsed_time_and_words_it() {
    use std::io::Write;
    assert_eq!(took_words(0), "under 1 min");
    assert_eq!(took_words(59), "under 1 min");
    assert_eq!(took_words(60), "1 min");
    assert_eq!(took_words(1036), "17 min");
    assert_eq!(took_words(3599), "59 min");
    assert_eq!(took_words(3600), "1 h 0 min");
    assert_eq!(took_words(3900), "1 h 5 min");

    let base = crate::testdir::TestDir::new("record-elapsed");
    let research = base.join("library");
    fs::create_dir_all(&research).unwrap();
    let make = |id: &str, started: Option<u64>, exit_at: Option<u64>| {
        let dir = base.join("agents").join(id);
        fs::create_dir_all(&dir).unwrap();
        let mut meta = serde_json::json!({ "request": format!("run {id}"), "mode": "expand", "research": research });
        if let Some(s) = started {
            meta["started"] = serde_json::json!(s);
        }
        fs::write(dir.join("request.json"), meta.to_string()).unwrap();
        if let Some(ended) = exit_at {
            let file = fs::File::create(dir.join("exit")).unwrap();
            (&file).write_all(b"0\n").unwrap();
            file.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(ended)).unwrap();
        }
        dir
    };

    let d17 = make("1796600861", Some(1_796_600_861), Some(1_796_601_897));
    let r17 = record(&d17, &research).unwrap();
    assert_eq!((r17.started, r17.ended, r17.took().as_deref()), (1_796_600_861, Some(1_796_601_897), Some("17 min")));
    assert!(!r17.summary().contains("17 min"), "Record::summary() is for the window and stays unchanged");

    let d_hour = make("1796602000", Some(1_796_602_000), Some(1_796_605_900));
    assert_eq!(record(&d_hour, &research).unwrap().took().as_deref(), Some("1 h 5 min"));

    let d_short = make("1796606000", Some(1_796_606_000), Some(1_796_606_045));
    assert_eq!(record(&d_short, &research).unwrap().took().as_deref(), Some("under 1 min"));

    // No exit file and not running: no time and no error.
    let d_crashed = make("1796607000", Some(1_796_607_000), None);
    fs::write(d_crashed.join("pid"), "999999999").unwrap();
    let r_crashed = record(&d_crashed, &research).unwrap();
    assert_eq!((r_crashed.ended, r_crashed.running, r_crashed.took()), (None, false, None));

    // Missing started field: no bogus 56-year span.
    let d_no_start = make("1796607500", None, Some(1_796_608_000));
    assert_eq!(record(&d_no_start, &research).unwrap().took(), None);

    // Still running: elapsed against clock::wall().
    let d_live = make("1796608000", Some(now_secs().saturating_sub(250)), None);
    let mut sleeper = Command::new("sleep").arg("30").current_dir(&d_live).spawn().unwrap();
    fs::write(d_live.join("pid"), sleeper.id().to_string()).unwrap();
    let r_live = record(&d_live, &research).unwrap();
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    assert!(r_live.running && r_live.ended.is_none());
    assert_eq!(r_live.took().as_deref(), Some("running 4 min"));
}
