use super::read::*;
use super::write::*;
use super::*;
use crate::plex::{Group, Selection};
use crate::shot::parse_select;
use crate::{agents, graph, models, navigator, theme};
use std::path::Path;

fn arguments(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| a.to_string()).collect()
}

/// `list` parsed with `library` (a folder that exists) as its library, so an
/// agent check never leans on the user's configured one.
fn parsed_in(library: &delve::testdir::TestDir, list: &[&str]) -> Options {
    let mut o = parse(&arguments(list)).unwrap();
    o.dir = library.path().to_path_buf();
    o
}

/// `delve theme check FILE` (Nov 30 2026): exit 0 only when clean; each
/// kind of problem (not TOML, an unknown key, a bad colour, a missing
/// based-on, a contrast failure) exits non-zero. The swatch sheet is
/// written either way.
#[test]
fn theme_check_exits_non_zero_on_each_kind_of_problem() {
    let dir = delve::testdir::TestDir::new("theme-check");
    let head = "name = \"t\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n";
    let cases = [
        ("not-toml", "name = \"t\"\nlook = [\n".to_string()),
        ("unknown-key", format!("{head}\n[colours]\nsparkle = \"#ffffff\"\n")),
        ("bad-colour", format!("{head}\n[colours]\nled = \"red\"\n")),
        ("missing-base", "name = \"t\"\nlook = \"silicon-rig\"\nbased-on = \"nobody\"\n".to_string()),
        ("contrast", format!("{head}\n[colours]\nled = \"#401010\"\n")),
        ("unknown-look", "name = \"t\"\nlook = \"plaid\"\nbased-on = \"silicon-rig-dark\"\n".to_string()),
    ];
    for (name, text) in cases {
        let file = dir.join(name).join("t.toml");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        let png = dir.join(format!("{name}.png"));
        let clean = theme_command(&arguments(&["check", file.to_str().unwrap(), "--out", png.to_str().unwrap()]));
        assert_eq!(clean, Ok(false), "{name}");
    }
    // The example theme is clean, and its sheet is written.
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("themes/examples/green-bench.toml");
    let png = dir.join("example.png");
    assert_eq!(theme_command(&arguments(&["check", example.to_str().unwrap(), "--out", png.to_str().unwrap()])), Ok(true));
    assert!(png.metadata().is_ok_and(|m| m.len() > 1000), "the swatch sheet");
    // The built-in themes' own files are clean too (checked as
    // themselves, not skipped for a built-in's name); a copy of one
    // with a change is a user theme, skipped for its name.
    for built in ["silicon-rig-dark", "silicon-rig-light"] {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("themes/{built}.toml"));
        let png = dir.join(format!("{built}.png"));
        assert_eq!(theme_command(&arguments(&["check", file.to_str().unwrap(), "--out", png.to_str().unwrap()])), Ok(true), "{built}");
    }
    let copy = dir.join("copy/silicon-rig-dark.toml");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::write(&copy, format!("{}\n# changed\n", include_str!("../../themes/silicon-rig-dark.toml"))).unwrap();
    let png = dir.join("copy.png");
    assert_eq!(theme_command(&arguments(&["check", copy.to_str().unwrap(), "--out", png.to_str().unwrap()])), Ok(false), "a built-in's name");
    // Not a check, or no file: a usage error.
    assert!(theme_command(&arguments(&["list"])).is_err());
    assert!(theme_command(&arguments(&["check"])).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A pipe whose reader took `room` bytes and went away.
struct ClosedPipe {
    room: usize,
}

impl std::io::Write for ClosedPipe {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.room == 0 {
            return Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe));
        }
        let n = buf.len().min(self.room);
        self.room -= n;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_closed_pipe_ends_printing_quietly() {
    let lines: Vec<String> = (0..100).map(|i| format!("line {i}")).collect();
    assert_eq!(say_to(&mut ClosedPipe { room: 20 }, &lines), Ok(()), "like `delve strays | head`");
    let mut all = Vec::new();
    say_to(&mut all, &lines[..2]).unwrap();
    assert_eq!(all, b"line 0\nline 1\n");
}

#[test]
fn commands_and_flags_parse() {
    let o = parse(&arguments(&[])).unwrap();
    assert_eq!(o.command, "open");
    let o = parse(&arguments(&["shot", "out.png", "--focus", "macy", "--size", "800x600", "--select", "children:2"])).unwrap();
    assert_eq!((o.shot.out.unwrap(), o.id.unwrap(), o.shot.size),(PathBuf::from("out.png"), "macy".to_string(), (800, 600)));
    assert_eq!(parse_select("children:2").unwrap(), Selection::Cell(Group::Children, 2));
    let o = parse(&arguments(&["show", "macy"])).unwrap();
    assert_eq!(o.id.as_deref(), Some("macy"));
    #[cfg(feature = "shot-harness")]
    {
        let o = parse(&arguments(&["shot", "out.png", "--palette", "Light", "--swatches"])).unwrap();
        assert_eq!((o.shot.palette, o.shot.swatches), (theme::Palette::Light, true));
    }
    #[cfg(not(feature = "shot-harness"))]
    {
        let o = parse(&arguments(&["shot", "out.png", "--palette", "Light", "--scale", "2", "--theme", "silicon-rig-light"])).unwrap();
        assert_eq!((o.shot.palette, o.shot.scale, o.shot.theme.as_deref()), (theme::Palette::Light, 2.0, Some("silicon-rig-light")));
        assert!(parse(&arguments(&["shot", "out.png", "--swatches"])).is_err());
        assert!(parse(&arguments(&["shot", "--batch"])).is_err());
    }
    assert_eq!(parse(&arguments(&["shot", "out.png"])).unwrap().shot.palette, theme::Palette::Dark);
    assert!(parse(&arguments(&["shot", "out.png", "--palette", "purple"])).is_err());
    assert!(parse(&arguments(&["scan", "--palette", "light"])).is_err());
    assert!(parse(&arguments(&["scan", "--palette", "dark"])).is_err());
    let o = parse(&arguments(&["add", "Frank Fremont-Smith", "--child-of", "macy"])).unwrap();
    assert_eq!((o.command.as_str(), o.words.len(), o.link), ("add", 1, Some((Role::Child, "macy".to_string()))));
    let o = parse(&arguments(&["label", "macy", "mkultra", "disputed"])).unwrap();
    assert_eq!(o.words, ["macy", "mkultra", "disputed"]);
    for good in [&["kind", "a", "hunch"][..], &["subject", "a", "add", "history"], &["stance", "a", "b", "for"], &["when", "a", ""], &["where", "a", "New York"], &["confirm", "a"], &["confirm", "a", "b"]] {
        assert!(parse(&arguments(good)).is_ok(), "{good:?}");
    }
    assert!(!default_dir().as_os_str().is_empty());
}

#[test]
fn run_commands_parse_and_agents_cant_use_them() {
    let o = parse(&arguments(&["ask", "macy", "Who went?", "--dry-run"])).unwrap();
    assert_eq!((o.command.as_str(), o.words.len(), o.dry_run), ("ask", 2, true));
    let o = parse(&arguments(&["expand", "macy", "--dry-run"])).unwrap();
    assert!(o.dry_run);
    // An outside run: start (with or without the page it starts from) and finish.
    let o = parse(&arguments(&["run", "start", "AI and jobs", "macy", "--model", "t3/claude-opus-5-5", "--started", "1795900000"])).unwrap();
    assert_eq!((o.words.len(), o.model.as_deref(), o.started), (3, Some("t3/claude-opus-5-5"), Some(1795900000)));
    for bad in [&["run"][..], &["run", "start"], &["run", "finish"], &["run", "stop", "1"], &["run", "start", "x", "--started", "soon"], &["runs", "--started", "1"]] {
        assert!(parse(&arguments(bad)).is_err(), "{bad:?}");
    }
    let library = delve::testdir::TestDir::new("agent-runs");
    for good in [&["runs"][..], &["runs", "1764170000"], &["keep", "1764170000"], &["putback", "1764170000"], &["run", "start", "AI and jobs"], &["run", "finish", "1764170000"]] {
        let o = parsed_in(&library, good);
        assert!(agent_may_in(None, &arguments(good), &o).is_ok());
        let refused = agent_may_in(Some(o.dir.clone().into_os_string()), &arguments(good), &o).unwrap_err();
        assert!(refused.contains("user-only"), "{good:?}: {refused}");
    }
    // Writing commands still work under an agent.
    let o = parsed_in(&library, &["label", "macy", "disputed"]);
    assert!(agent_may_in(Some(o.dir.clone().into_os_string()), &arguments(&["label", "macy", "disputed"]), &o).is_ok());
    // So does the report, and a source's --read.
    let report = ["report", "read", "macy", "2", "full"];
    let o = parsed_in(&library, &report);
    assert_eq!((o.command.as_str(), o.words.len()), ("report", 4));
    assert!(agent_may_in(Some(o.dir.clone().into_os_string()), &arguments(&report), &o).is_ok());
    assert!(read_only_may(true, &o).is_err(), "not under the Navigator");
    let o = parse(&arguments(&["source", "macy", "Heims (1991)", "--read", "excerpts"])).unwrap();
    assert_eq!((o.words.len(), o.read.as_deref()), (2, Some("excerpts")));
    assert!(parse(&arguments(&["label", "macy", "disputed", "--read", "full"])).is_err(), "--read goes with source");
    assert!(USAGE.contains("delve report read ID N HOW") && USAGE.contains("--read HOW"));
}

/// Two folders that don't exist aren't the same folder: the library and the
/// agent's folder must both resolve, or the agent is refused (retro Dec 8
/// 2026: with no library configured, any folder passed).
#[test]
fn an_agent_is_refused_when_the_folders_dont_resolve() {
    let mut o = parse(&arguments(&["page"])).unwrap();
    o.dir = "/no/such/library".into();
    assert!(agent_may_in(Some("/no/such/agent".into()), &arguments(&["page"]), &o).is_err());
}

#[test]
fn page_and_steps_parse_and_only_page_is_an_agents() {
    // A library that exists, not the user's configured one (absent in a clean config).
    let library = delve::testdir::TestDir::new("agent-page");
    let mut o = parse(&arguments(&["page"])).unwrap();
    o.dir = library.path().to_path_buf();
    assert_eq!((o.command.as_str(), o.words.len()), ("page", 0));
    assert!(parse(&arguments(&["page", "Frank"])).err().is_some_and(|e| e.contains("here-document")), "the page comes on stdin");
    assert!(parse(&arguments(&["page", "--read", "full"])).is_err() && parse(&arguments(&["page", "--child-of", "macy"])).is_err());
    // An agent may write a page in its own folder (from a here-document,
    // never a file: `stdin_is_a_file` is checked as for body).
    let own = Some(o.dir.clone().into_os_string());
    let may = agent_may_in(own.clone(), &arguments(&["page"]), &o);
    assert!(may.as_ref().err().is_none_or(|e| e.contains("here-document")), "{may:?}");
    assert!(agent_may_in(Some("/somewhere/else".into()), &arguments(&["page"]), &o).is_err());
    let o = parse(&arguments(&["runs", "1795828547", "--steps"])).unwrap();
    assert!(o.steps && o.words == ["1795828547"]);
    assert!(agent_may_in(own.clone(), &arguments(&["runs", "1795828547", "--steps"]), &o).unwrap_err().contains("user-only"));
    assert!(parse(&arguments(&["runs", "--steps"])).is_err() && parse(&arguments(&["show", "x", "--steps"])).is_err());
    // `runs RUN --debrief [--stop N]`: one run, --stop only with --debrief.
    let o = parse(&arguments(&["runs", "1795907400", "--debrief", "--stop", "12"])).unwrap();
    assert!(o.run_report == Some(runs_report::Debrief::Stops) && o.stop == Some(12) && o.words == ["1795907400"]);
    assert!(parse(&arguments(&["runs", "1795907400", "--debrief"])).is_ok_and(|o| o.run_report == Some(runs_report::Debrief::Stops) && o.stop.is_none()));
    for (args, report) in [(&["runs", "1", "--claim-changes", "--debrief"][..], runs_report::Debrief::ClaimChanges), (&["runs", "1", "--debrief", "--counterevidence"], runs_report::Debrief::Counterevidence)] {
        assert!(parse(&arguments(args)).is_ok_and(|o| o.offline_report() == Some(report)), "{args:?}");
    }
    for bad in [&["runs", "--debrief"][..], &["runs", "a", "b", "--debrief"], &["runs", "1", "--stop", "2"], &["runs", "1", "--debrief", "--stop", "x"], &["runs", "1", "--debrief", "--steps"], &["show", "x", "--debrief"], &["scan", "--stop", "1"]] {
        assert!(parse(&arguments(bad)).is_err(), "{bad:?}");
    }
    assert!(parse(&arguments(&["runs", "1", "--stop", "2"])).err().is_some_and(|e| e.contains("--debrief")));
    assert!(agent_may_in(own, &arguments(&["runs", "1795907400", "--debrief"]), &o).unwrap_err().contains("user-only"));
    assert!(USAGE.contains("delve runs RUN --debrief [--stop N]"));
    // The help says the cap as the constant has it.
    let cap = agents::NEW_PAGES_PER_RUN;
    assert!(USAGE.contains(&format!("{}th new page: a run makes {cap} at most", cap + 1)));
    // `delve report` with no words reads its lines from stdin.
    assert!(parse(&arguments(&["report"])).is_ok());
    // Review of 7.1a: the help lists the group kind.
    assert!(USAGE.contains("delve kind ID (claim | question | hunch | position | work | group | person | none)"));
    assert!(USAGE.contains("none: a plain thing, like an event"));
    // Gemini's review of 7.1a: scan's help names the group warning.
    assert!(USAGE.contains("a group page\n      with no where:"));
    // Step 7.5a: and the person warning.
    assert!(USAGE.contains("a person page with no when:"));
    // Review of 10.2a-1: init's files/ folder and the file-name problem.
    assert!(USAGE.contains("a files/\n      folder for PDFs and images (written into .gitignore)"));
    assert!(USAGE.contains("or more than 200 bytes)"));
}

/// `--start` and `--wait`: the user's, never an agent's; `--start` and
/// `--dry-run` together is an error.
#[test]
fn start_and_wait_parse_and_agents_never_start_runs() {
    let o = parse(&arguments(&["expand", "macy", "--start", "--model", "claude/claude-sonnet-5-5"])).unwrap();
    assert!(o.start && !o.dry_run && o.words == ["macy"] && o.model.as_deref() == Some("claude/claude-sonnet-5-5"));
    let o = parse(&arguments(&["ask", "macy", "Who paid?", "--start"])).unwrap();
    assert!(o.start && o.words == ["macy", "Who paid?"]);
    for both in [&["expand", "macy", "--start", "--dry-run"][..], &["ask", "macy", "Who?", "--dry-run", "--start"]] {
        assert!(parse(&arguments(both)).err().is_some_and(|e| e.contains("give one")), "{both:?}");
    }
    assert!(parse(&arguments(&["show", "macy", "--start"])).is_err() && parse(&arguments(&["runs", "1", "--start"])).is_err());
    let o = parse(&arguments(&["runs", "1795828547", "--wait"])).unwrap();
    assert!(o.wait && o.words == ["1795828547"]);
    assert!(parse(&arguments(&["runs", "--wait"])).is_err() && parse(&arguments(&["expand", "macy", "--wait"])).is_err());
    // Under an agent, in its own folder or not: refused.
    for words in [&["expand", "macy", "--start"][..], &["ask", "macy", "Who?", "--start"], &["runs", "1795828547", "--wait"]] {
        let o = parse(&arguments(words)).unwrap();
        let own = Some(o.dir.clone().into_os_string());
        assert!(agent_may_in(own, &arguments(words), &o).unwrap_err().contains("user-only"), "{words:?}");
        assert!(agent_may_in(Some("".into()), &arguments(words), &o).is_err());
    }
}

/// `delve garden`: the user's, like expand --start; never an agent's or the
/// Navigator's. Health, dupes and strays only read: the Navigator may.
/// `delve merge` is an agent's write; `confirm --merge` is the user's.
#[test]
fn the_gardener_is_user_only_and_health_only_reads() {
    for words in [&["garden", "--start"][..], &["garden", "--dry-run"], &["garden", "--start", "--model", "claude/claude-sonnet-5-5"]] {
        let o = parse(&arguments(words)).unwrap();
        assert_eq!(o.command, "garden");
        let own = Some(o.dir.clone().into_os_string());
        assert!(agent_may_in(own, &arguments(words), &o).unwrap_err().contains("user-only"), "{words:?}");
        assert!(read_only_may(true, &o).unwrap_err().contains("only reads"), "{words:?}");
    }
    assert!(parse(&arguments(&["garden", "--start", "--dry-run"])).err().is_some_and(|e| e.contains("give one")));
    assert!(parse(&arguments(&["garden", "x"])).is_err());
    for words in [&["health"][..], &["health", "--json"], &["dupes"], &["dupes", "--json"], &["strays"], &["strays", "--json"], &["roots"], &["roots", "x", "--json"]] {
        let o = parse(&arguments(words)).unwrap();
        assert!(read_only_may(true, &o).is_ok(), "{words:?}");
    }
    assert!(parse(&arguments(&["health", "x"])).is_err() && parse(&arguments(&["dupes", "--start"])).is_err());
    let library = delve::testdir::TestDir::new("agent-merge");
    let o = parsed_in(&library, &["merge", "drop", "keep"]);
    assert!(agent_may_in(Some(o.dir.clone().into_os_string()), &arguments(&["merge", "drop", "keep"]), &o).is_ok(), "an agent proposes");
    assert!(read_only_may(true, &o).is_err());
    assert!(parse(&arguments(&["merge", "drop"])).is_err());
    let o = parse(&arguments(&["confirm", "drop", "--merge"])).unwrap();
    assert!(o.merge && o.words == ["drop"]);
    assert!(parse(&arguments(&["confirm", "drop", "keep", "--merge"])).is_err());
    assert!(parse(&arguments(&["label", "drop", "none", "--merge"])).is_err());
}

/// The gardener's dry run: its message carries the health report's
/// parts (a dupe with its reason, a stray, a hot bus with its
/// children), its card says GARDEN, and nothing is started.
#[test]
fn the_gardeners_dry_run_carries_the_health_report() {
    let dir = delve::testdir::TestDir::new("garden-dry");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    let mut kids = String::new();
    for i in 0..11 {
        kids.push_str(&format!("  - kid-{i}\n"));
        std::fs::write(dir.join(format!("pages/kid-{i}.md")), format!("---\ntitle: Kid {i}\nfrom: agent\n---\n")).unwrap();
    }
    std::fs::write(dir.join("pages/topic.md"), format!("---\ntitle: Topic\nparents:\n  - library\nchildren:\n{kids}  - loose\n---\n")).unwrap();
    std::fs::write(dir.join("pages/loose.md"), "---\ntitle: A loose claim\nkind: claim\n---\n").unwrap();
    std::fs::write(dir.join("pages/macy-conferences.md"), "---\ntitle: The Macy conferences\nkind: claim\n---\n").unwrap();
    std::fs::write(dir.join("pages/macy-conference.md"), "---\ntitle: Macy conference\nkind: claim\nfrom: agent\n---\n").unwrap();
    let graph = graph::load(&dir);
    let brief = garden_brief(&graph, &dir);
    let line = agents::dry_run_garden(&dir, &brief, &models::ModelId::research()).unwrap();
    assert!(line.starts_with("DELVE_LIMIT=1800 "), "30 minutes");
    for part in [
        "Garden the library.",
        "Library health: ",
        "Hot buses (more than 9 children): 1",
        "Topic [topic]: 12 children, 11 from agents",
        "children: loose, kid-0, kid-1",
        "Likely duplicates: 1",
        "The Macy conferences [macy-conferences] / Macy conference [macy-conference]: same title",
        "Strays (claims with no question or work above them): ",
        "A loose claim [loose]",
        "Orphans (no link at all): 2",
        "Agent pile: 12 pages from agents",
        "propose, never decide",
        "delve merge DROP KEEP",
        "3 to 5 sub-group pages",
        "A gardener run may make 10 new pages at most",
    ] {
        assert!(line.contains(part), "missing {part:?}");
    }
    assert_eq!(agents::RunMode::Garden.name().to_uppercase(), "GARDEN");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn explainers_are_user_only_not_an_agents_or_the_navigators() {
    assert!(explainer_may(None, false).is_ok());
    assert!(explainer_may(Some("/some/agent/folder".into()), false).unwrap_err().contains("agents can't use 'explainer'"));
    assert!(explainer_may(Some("".into()), false).is_err(), "any DELVE_AGENT, as agent_may_in treats it");
    assert!(explainer_may(None, true).unwrap_err().contains("only reads"));
}

#[test]
fn a_chat_only_reads_and_runs_name_their_model() {
    // Under the Navigator, only reading commands.
    for good in [&["scan"][..], &["show", "macy"], &["scan", "--weak"], &["find", "macy"], &["find", "--dupes"]] {
        assert!(read_only_may(true, &parse(&arguments(good)).unwrap()).is_ok(), "{good:?}");
    }
    for bad in [&["label", "macy", "disputed"][..], &["add", "X"], &["body", "macy"], &["runs"], &["confirm", "macy"]] {
        let refused = read_only_may(true, &parse(&arguments(bad)).unwrap()).unwrap_err();
        assert!(refused.contains("only reads"), "{bad:?}: {refused}");
        assert!(read_only_may(false, &parse(&arguments(bad)).unwrap()).is_ok());
    }
    // --model on a dry run: the default, a name, a backend alone, refused.
    let o = parse(&arguments(&["expand", "macy", "--dry-run"])).unwrap();
    assert_eq!(run_model(&o, models::Mode::Expand).unwrap(), models::ModelId::research());
    let o = parse(&arguments(&["ask", "macy", "Who?", "--dry-run", "--model", "claude/claude-sonnet-5-5"])).unwrap();
    assert_eq!(run_model(&o, models::Mode::Ask).unwrap().name(), "claude/claude-sonnet-5-5");
    let o = parse(&arguments(&["expand", "macy", "--dry-run", "--model", "codex"])).unwrap();
    assert!(run_model(&o, models::Mode::Expand).unwrap_err().contains("Codex can't run Expand"));
    let o = parse(&arguments(&["expand", "macy", "--dry-run", "--model", "nonsense"])).unwrap();
    assert!(run_model(&o, models::Mode::Expand).unwrap_err().contains("isn't a model"));
}

#[test]
fn chat_parses_and_agents_cant_use_it() {
    let words = ["chat", "What's under it?", "--at", "macy", "--select", "mkultra", "--model", "codex/gpt-5.5", "--dry-run"];
    let library = delve::testdir::TestDir::new("agent-chat");
    let o = parsed_in(&library, &words);
    assert_eq!((o.command.as_str(), o.words.clone(), o.id.as_deref(), o.select.as_deref(), o.model.as_deref(), o.dry_run), ("chat", vec!["What's under it?".to_string()], Some("macy"), Some("mkultra"), Some("codex/gpt-5.5"), true));
    assert!(parse(&arguments(&["chat", "Hi"])).err().unwrap().contains("--at ID"));
    assert!(parse(&arguments(&["chat", "--at", "macy"])).is_err(), "no message");
    assert!(parse(&arguments(&["show", "--model", "x"])).is_err(), "--model goes with chat");
    let refused = agent_may_in(Some(o.dir.clone().into_os_string()), &arguments(&words), &o).unwrap_err();
    assert!(refused.contains("can't use 'chat'"), "{refused}");
}

#[test]
fn chat_dry_run_and_a_reply_in_words() {
    let dir = delve::testdir::TestDir::new("chat");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::write(dir.join("pages/topic.md"), "---\ntitle: Topic\nparents:\n  - library\nchildren:\n  - claim | agent codex/gpt-5.5: DISPUTED\n---\n").unwrap();
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: claim\n---\n").unwrap();
    let o = parse(&arguments(&["chat", "Hi", "--at", "topic", "--dir", dir.to_str().unwrap(), "--dry-run"])).unwrap();
    assert!(chat(&o).unwrap());
    let graph = graph::load(&dir);
    let model = navigator::default_model();
    let mut talk = navigator::Chat::with_model(dir.to_path_buf(), model.clone());
    let call = talk.send("Hi", &graph, "topic", Some("claim"), &[]);
    let text = describe_call(&call, &model);
    assert!(text.starts_with("Model: claude/claude-sonnet-5-5\n\n--- instructions ---\nYou are the Navigator"), "{text}");
    assert!(text.contains("- \"Claim\" [claim] · claim — link agent says DISPUTED (codex/gpt-5.5)\n") && text.ends_with("--- chat ---\nYou: Hi\n"), "{text}");
    let reply = talk.receive(&[models::Event::Text("Here.\nGO claim\nGO gone\nFIND faith".into()), models::Event::Done { model: String::new() }], &graph, "topic");
    assert_eq!(describe_reply(&talk, &reply, &graph), "claude/claude-sonnet-5-5:\nHere.\n→ GO claim (\"Claim\")\n→ FIND faith\nDelve: No page called 'gone'; nothing moved\n");
    // A proposed run is printed, never dropped (review of 10.1d).
    let reply = talk.receive(&[models::Event::Text("An Expand would find them.\nEXPAND claim".into()), models::Event::Done { model: String::new() }], &graph, "topic");
    assert!(describe_reply(&talk, &reply, &graph).ends_with("→ EXPAND claim (\"Claim\"), proposed: the window's run card starts it (Ctrl+Y)\n"), "{}", describe_reply(&talk, &reply, &graph));
    let reply = talk.receive(&[models::Event::Text("Ask it.\nASK topic \"Who paid?\"".into()), models::Event::Done { model: String::new() }], &graph, "topic");
    assert!(describe_reply(&talk, &reply, &graph).ends_with("→ ASK topic (\"Topic\") \"Who paid?\", proposed: the window's run card starts it (Ctrl+Y)\n"), "{}", describe_reply(&talk, &reply, &graph));
    // Bad model names and pages are refused before any call.
    let bad = |extra: &[&str]| {
        let mut words = vec!["chat", "Hi", "--at", "topic", "--dir", dir.to_str().unwrap()];
        words.extend_from_slice(extra);
        chat(&parse(&arguments(&words)).unwrap()).unwrap_err()
    };
    assert!(bad(&["--model", "sonnet"]).contains("backend/model"));
    assert!(bad(&["--select", "nope"]).contains("no page 'nope'"));
    assert!(bad(&["--at", "nope"]).contains("no page 'nope'"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn show_names_the_models() {
    let dir = delve::testdir::TestDir::new("show-models");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::write(dir.join("pages/a.md"), "---\ntitle: A\nkind: claim\nlabel: agent codex/gpt-5.5: DOCUMENTED\nmodel: codex/gpt-5.5\nfrom: agent\njumps:\n  - b | agent: FALSE\n  - c | agent claude/claude-opus-5-5: DISPUTED\n---\n").unwrap();
    std::fs::write(dir.join("pages/b.md"), "---\ntitle: B\n---\n").unwrap();
    std::fs::write(dir.join("pages/c.md"), "---\ntitle: C\n---\n").unwrap();
    let text = page_fields(&graph::load(&dir), "a");
    assert!(text.contains("label: agent says DOCUMENTED (codex/gpt-5.5) · from an agent · made by codex/gpt-5.5"), "{text}");
    assert!(text.contains("    jump b: agent says FALSE\n") && text.contains("    jump c: agent says DISPUTED (claude/claude-opus-5-5)\n"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 7.6b-1 test 15: `delve show` on a question prints its SIDES block (the
/// header, the plate's rows, the CHECK line); on a page with no stanced
/// children, no SIDES line; `--json` has `sides.plate.check`.
#[test]
fn show_prints_a_questions_sides() {
    let dir = delve::testdir::TestDir::new("show-sides");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\n- [[q]]\n").unwrap();
    let pages = [
        ("q", "title: Q?\nkind: question\nchildren:\n  - f | for | DOCUMENTED\n  - a | against\n  - n\n"),
        ("f", "title: F\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - S (read: full)\n"),
        ("a", "title: A\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - S (read: full)\n"),
        ("n", "title: N\nkind: claim\n"),
    ];
    for (id, lines) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
    }
    let text = show_text(&parsed_in(&dir, &["show", "q"])).unwrap();
    assert!(text.contains("SIDES  1 FOR · 1 AGAINST · 1 NO STANCE · 0 CRUXES\n"), "{text}");
    for row in ["  pages 1 | 1\n", "  page labels 1 documented | 1 documented\n", "  links labelled 1 of 1 | 0 of 1\n", "  sources read 1 of 1 | 1 of 1\n", "  weak reads none | none\n"] {
        assert!(text.contains(row), "{row:?} in {text}");
    }
    assert!(text.contains("  CHECK: Against's 1 link has no label yet; For has 1 of 1. Label them before weighing the sides.\n"), "{text}");
    let plain = show_text(&parsed_in(&dir, &["show", "f"])).unwrap();
    assert!(!plain.contains("SIDES"), "{plain}");
    let json = show_json(&parsed_in(&dir, &["show", "q", "--json"])).unwrap();
    assert!(json["sides"]["plate"]["check"].as_str().unwrap().starts_with("Against's 1 link"), "{json}");
    assert!(show_json(&parsed_in(&dir, &["show", "f", "--json"])).unwrap().get("sides").is_none());
}

#[test]
fn bad_arguments_are_refused() {
    for bad in [
        &["shot"][..],
        &["--size", "big"],
        &["--scale", "9"],
        &["--dir"],
        &["frobnicate"],
        &["scan", "extra"],
        &["add"],
        &["link", "a"],
        &["link", "a", "--child-of", "b", "--jump-to", "c"],
        &["unlink", "a"],
        &["accept", "a", "b"],
        &["rename", "a"],
        &["archive", "a", "--child-of", "b"],
        &["shot", "out.png", "--hold"],
        &["kind", "a"],
        &["subject", "a", "history"],
        &["stance", "a", "for"],
        &["when", "a"],
        &["confirm"],
        &["scan", "--dry-run"],
        &["keep"],
        &["putback", "a", "b"],
        &["runs", "a", "b"],
        &["ask", "macy"],
        &["keep", "1", "--dry-run"],
        &["show", "x", "--weak"],
        &["scan", "--all"],
        &["find"],
        &["find", "x", "--dupes"],
        &["find", "x", "--limit", "0"],
        &["find", "x", "--all"],
        &["scan", "--dupes"],
    ] {
        assert!(parse(&arguments(bad)).is_err(), "{bad:?} should be refused");
    }
    assert!(parse(&arguments(&["scan", "--weak", "--json"])).is_ok_and(|o| o.scan == scan::ScanMode::Weak && o.json));
    // One named list: --places with --dir only; --weak given twice is still --weak.
    let mode = |args: &[&str]| parse(&arguments(args)).map(|o| o.scan);
    assert_eq!(mode(&["scan"]), Ok(scan::ScanMode::Pages));
    assert_eq!(mode(&["scan", "--warnings", "--json"]), Ok(scan::ScanMode::Warnings));
    assert_eq!(mode(&["scan", "--weak", "--weak"]), Ok(scan::ScanMode::Weak));
    assert_eq!(mode(&["scan", "--dir", "--focus", "--places"]), Ok(scan::ScanMode::Places), "a value is never a flag");
    assert_eq!(mode(&["scan", "--places", "--focus", "x", "--select", "y"]), Err("scan --places takes only --dir FOLDER, not --focus".into()));
    assert!(parse(&arguments(&["files", "--unlinked"])).is_ok_and(|o| o.warnings && o.scan == scan::ScanMode::Pages));
    // `find` joins its words; --limit and --json anywhere.
    let o = parse(&arguments(&["find", "secret", "--limit", "3", "societies", "--json"])).unwrap();
    assert_eq!((o.command.as_str(), o.words.clone(), o.limit, o.json), ("find", vec!["secret".to_string(), "societies".to_string()], 3, true));
    assert!(parse(&arguments(&["find", "--dupes"])).is_ok_and(|o| o.dupes && o.words.is_empty()));
    // Agents may run it in their own folder.
    let library = delve::testdir::TestDir::new("agent-find");
    let own = Some(library.path().as_os_str().to_owned());
    assert!(agent_may_in(own, &arguments(&["find", "secret"]), &parsed_in(&library, &["find", "secret"])).is_ok());
    assert!(parse_select("middle:1").is_err());
}

/// Refactor 3a: a shot's flags land in `ShotOptions` (the library, centre
/// and selection stay the command line's), and each command goes to its
/// group.
#[test]
fn shot_flags_land_in_shot_options_and_commands_in_their_group() {
    #[cfg(feature = "shot-harness")]
    {
        let o = parse(&arguments(&["shot", "out.png", "--focus", "macy", "--select", "children:2", "--debrief", "answer", "--timeline", "swap", "--page-window", "--size", "800x600"])).unwrap();
        assert_eq!((o.id.as_deref(), o.select.as_deref()), (Some("macy"), Some("children:2")));
        assert_eq!((o.shot.debrief.as_deref(), o.shot.timeline.as_deref(), o.shot.page_window, o.shot.size), (Some("answer"), Some("swap"), true, (800, 600)));
        assert!(o.shot.out.as_deref() == Some(Path::new("out.png")) && !o.shot.batch);
        let o = parse(&arguments(&["shot", "--batch"])).unwrap();
        assert!(o.shot.batch && o.shot.out.is_none());
    }
    #[cfg(not(feature = "shot-harness"))]
    {
        let o = parse(&arguments(&["shot", "out.png", "--focus", "macy", "--size", "800x600", "--scale", "1.5", "--palette", "light", "--theme", "silicon-rig-light"])).unwrap();
        assert_eq!((o.id.as_deref(), o.shot.size, o.shot.scale, o.shot.palette, o.shot.theme.as_deref()), (Some("macy"), (800, 600), 1.5, theme::Palette::Light, Some("silicon-rig-light")));
        assert!(parse(&arguments(&["shot", "out.png", "--debrief", "answer"])).is_err());
    }
    for (words, group) in [
        (&[][..], Command::Open),
        (&["open"], Command::Open),
        (&["scan"], Command::Scan),
        (&["find", "x"], Command::Find),
        (&["roots"], Command::Roots),
        (&["roots", "x", "--json"], Command::Roots),
        (&["strays"], Command::Health),
        (&["show", "x"], Command::Show),
        (&["cost"], Command::Cost),
        (&["shot", "o.png"], Command::Shot),
        (&["add", "X"], Command::Write),
        (&["garden", "--dry-run"], Command::Runs),
        (&["report"], Command::Report),
        (&["chat", "Hi", "--at", "x"], Command::Chat),
    ] {
        assert_eq!(parse(&arguments(words)).unwrap().group(), group, "{words:?}");
    }
}

/// Retro of 7.1: kinds and warnings are listed in prose in several places,
/// each spelled its own way, and searches missed them three times. Every
/// kind and every warning id must be named in each list.
#[test]
fn every_kind_and_warning_is_named_where_its_listed() {
    let format = include_str!("../../FORMAT.md");
    let cli_doc = include_str!("../../docs/reference/agents-and-cli.md");
    let sheet = agents::rules(Path::new("/r/research"));
    let help_kinds = USAGE.lines().find(|l| l.trim_start().starts_with("delve kind ID (")).expect("the help's delve kind line");
    let sheet_kinds = sheet.lines().find(|l| l.starts_with("- delve kind ID ")).expect("the agents' delve kind line");
    let words = |line: &str| line.split(|c: char| !c.is_alphanumeric()).map(str::to_string).collect::<Vec<_>>();
    for what in graph::What::ALL.into_iter().filter(|w| *w != graph::What::Thing) {
        let word = what.word();
        assert!(words(help_kinds).iter().any(|w| w == word), "delve --help's kind line lacks {word}: {help_kinds}");
        assert!(words(sheet_kinds).iter().any(|w| w == word), "the agents' delve kind line lacks {word}: {sheet_kinds}");
        assert!(sheet.contains(&format!("\n- {word}: ")), "the agents' kinds list (src/agents/rules.rs) lacks {word}");
        assert!(format.contains(&format!("\n  - `{word}`: ")), "FORMAT.md's kind list lacks {word}");
    }
    let help_warnings = USAGE.lines().find(|l| l.trim_start().starts_with("Warning kinds:")).expect("the help's Warning kinds: line");
    let doc_warnings = cli_doc.lines().find(|l| l.starts_with("#   Warning kinds:")).expect("agents-and-cli.md's Warning kinds: line");
    for (id, _) in graph::WARNING_KINDS {
        assert!(help_warnings.contains(id), "delve --help's Warning kinds: line lacks {id}; add it, and say it in the prose above");
        assert!(doc_warnings.contains(id), "agents-and-cli.md's Warning kinds: line lacks {id}; add it, and say it in the prose above");
    }
}

#[test]
fn runs_list_and_record_print_elapsed_time() {
    use std::io::Write;
    use std::time::{Duration, UNIX_EPOCH};

    let base = delve::testdir::TestDir::new("cli-runs-elapsed");
    let library = base.join("library");
    std::fs::create_dir_all(library.join("pages")).unwrap();
    std::fs::write(library.join("README.md"), "# Library\n").unwrap();
    let graph = graph::load(&library);

    let make = |id: &str, mode: &str, request: &str, started: u64, exit_at: Option<u64>| {
        let dir = base.join("agents").join(id);
        std::fs::create_dir_all(&dir).unwrap();
        let meta = serde_json::json!({ "request": request, "mode": mode, "started": started, "research": library });
        std::fs::write(dir.join("request.json"), meta.to_string()).unwrap();
        if let Some(ended) = exit_at {
            let file = std::fs::File::create(dir.join("exit")).unwrap();
            (&file).write_all(b"0\n").unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_secs(ended)).unwrap();
        }
        dir
    };

    let r17 = agents::record(&make("1796600861", "expand", "Expand \"Macy\"", 1_796_600_861, Some(1_796_601_897)), &library).unwrap();
    assert_eq!(run_line(&r17), "1796600861  Expand  This Expand added no pages, 0 labels waiting · 17 min  (Expand \"Macy\")");
    assert_eq!(describe_record(&graph, &r17), "Expand 1796600861: Expand \"Macy\"\nThis Expand added no pages, 0 labels waiting · 17 min\n");

    let r_hour = agents::record(&make("1796602000", "ask", "Long?", 1_796_602_000, Some(1_796_605_900)), &library).unwrap();
    assert!(run_line(&r_hour).contains(" · 1 h 5 min  ("), "{}", run_line(&r_hour));
    assert!(describe_record(&graph, &r_hour).lines().nth(1).unwrap().ends_with(" · 1 h 5 min"));

    let r_short = agents::record(&make("1796606000", "free", "Quick", 1_796_606_000, Some(1_796_606_045)), &library).unwrap();
    assert!(run_line(&r_short).contains(" · under 1 min  ("), "{}", run_line(&r_short));
    assert!(describe_record(&graph, &r_short).lines().nth(1).unwrap().ends_with(" · under 1 min"));

    let d_crashed = make("1796607000", "expand", "Crashed", 1_796_607_000, None);
    std::fs::write(d_crashed.join("pid"), "999999999").unwrap();
    let r_crashed = agents::record(&d_crashed, &library).unwrap();
    assert_eq!(run_line(&r_crashed), "1796607000  Expand  This Expand added no pages, 0 labels waiting  (Crashed)");
    assert_eq!(describe_record(&graph, &r_crashed), "Expand 1796607000: Crashed\nThis Expand added no pages, 0 labels waiting\n");

    let d_live = make("1796608000", "expand", "Live", delve::clock::wall().saturating_sub(250), None);
    let mut sleeper = std::process::Command::new("sleep").arg("30").current_dir(&d_live).spawn().unwrap();
    std::fs::write(d_live.join("pid"), sleeper.id().to_string()).unwrap();
    let r_live = agents::record(&d_live, &library).unwrap();
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    assert!(run_line(&r_live).contains(" · running 4 min  ("), "{}", run_line(&r_live));
    assert!(describe_record(&graph, &r_live).lines().nth(1).unwrap().ends_with(" · running 4 min"));
}

#[test]
fn init_parses_and_scaffolds_clean_library() {
    let opts = parse(&["init".into(), "/tmp/example".into(), "--no-git".into()]).unwrap();
    assert_eq!(opts.group(), Command::Init);
    assert_eq!(opts.words, vec!["/tmp/example"]);
    assert!(opts.no_git);

    let err = parse(&["init".into(), "a".into(), "--dir".into(), "b".into()]).err().unwrap();
    assert!(err.contains("not both"), "{err}");

    let root = delve::testdir::TestDir::new("delve-init-test");
    let target = root.join("my-lib");
    let outcome = init::init_library(&target, false).unwrap();
    assert_eq!(outcome.dir, target);
    assert!(!outcome.git_initialized);
    assert!(target.join("README.md").is_file());
    assert!(target.join("FORMAT.md").is_file());
    assert!(target.join("pages/home.md").is_file());
    assert!(target.join("pages/getting-started.md").is_file());
    assert!(!target.join(".git").exists());

    // Refuses to overwrite an existing library.
    let err = init::init_library(&target, false).unwrap_err();
    assert!(err.contains("refusing to overwrite"), "{err}");

    // Scans cleanly with zero problems and zero warnings.
    let graph = graph::load(&target);
    assert!(graph.problems.is_empty(), "problems: {:?}", graph.problems);
    assert!(graph.warnings.is_empty(), "warnings: {:?}", graph.warnings);
    assert!(graph.thoughts.contains_key("home"));
    assert_eq!(graph.home_id(), "home");
    assert!(graph.thoughts.contains_key("getting-started"));
    assert_eq!(std::fs::read_to_string(target.join("FORMAT.md")).unwrap(), graph::FORMAT);
}

#[test]
fn init_starter_page_documents_ctrl_n_and_ctrl_p() {
    let root = delve::testdir::TestDir::new("delve-init-starter-docs");
    let target = root.join("my-lib");
    init::init_library(&target, false).unwrap();
    let starter = std::fs::read_to_string(target.join("pages/getting-started.md")).unwrap();
    assert!(starter.contains("**Ctrl+N**"), "starter page must say **Ctrl+N**:\n{starter}");
    assert!(!starter.contains("Press **N**"), "starter page must not say Press **N**:\n{starter}");
    assert!(starter.contains("**Ctrl+P**"), "starter page must mention **Ctrl+P**:\n{starter}");
}

#[test]
fn init_with_git_initializes_repository() {
    let root = delve::testdir::TestDir::new("delve-init-git");
    let target = root.join("git-lib");
    let outcome = init::init_library(&target, true).unwrap();
    assert!(outcome.git_initialized);
    assert!(target.join(".git").exists());
}

/// A new library keeps its files in `files/`, ignored by git (10.2a); the
/// line goes in once, after any lines already there.
#[test]
fn init_makes_files_and_ignores_it_once() {
    let root = delve::testdir::TestDir::new("delve-init-files");
    let target = root.join("lib");
    init::init_library(&target, false).unwrap();
    assert!(target.join("files").is_dir());
    assert_eq!(std::fs::read_to_string(target.join(".gitignore")).unwrap(), "files/\n");
    // A second init is refused and leaves the line alone.
    assert!(init::init_library(&target, false).is_err());
    assert_eq!(std::fs::read_to_string(target.join(".gitignore")).unwrap(), "files/\n");
    // A folder with its own .gitignore: kept, the line added once.
    for (n, (before, after)) in [("target/\n", "target/\nfiles/\n"), ("target/", "target/\nfiles/\n"), ("files/\n", "files/\n"), ("/files/\n", "/files/\n")].into_iter().enumerate() {
        let target = root.join(format!("other-{n}"));
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join(".gitignore"), before).unwrap();
        init::init_library(&target, false).unwrap();
        assert_eq!(std::fs::read_to_string(target.join(".gitignore")).unwrap(), after, "{before:?}");
    }
}

#[test]
fn init_is_blocked_for_agents_and_navigator() {
    let args = arguments(&["init", "/tmp/other"]);
    let opts = parse(&args).unwrap();
    let own = Some(std::ffi::OsString::from("/tmp/own-lib"));
    assert!(agent_may_in(own, &args, &opts).is_err(), "agents cannot run init");
    assert!(read_only_may(true, &opts).is_err(), "Navigator cannot run init");
}

#[test]
fn import_parses_and_is_blocked_for_agents_and_navigator() {
    let args = arguments(&["import", "notes", "lib", "--dry-run", "--no-git"]);
    let opts = parse(&args).unwrap();
    assert_eq!(opts.group(), Command::Import);
    assert_eq!(opts.words, ["notes", "lib"]);
    assert!(opts.dry_run && opts.no_git);
    for bad in [&["import"][..], &["import", "a", "b", "c"], &["import", "a", "--dir", "b"]] {
        assert!(parse(&arguments(bad)).is_err(), "{bad:?}");
    }
    let own = Some(std::ffi::OsString::from("/tmp/own-lib"));
    assert!(agent_may_in(own, &args, &opts).is_err(), "agents cannot run import");
    assert!(read_only_may(true, &opts).is_err(), "Navigator cannot run import");
}

#[test]
fn open_deep_links_and_flags_parse() {
    for good in [
        &["open", "delve://page/macy?library=main", "--dry-run", "--json"][..],
        &["delve://page/macy", "--dry-run"],
        &["delve://review?pages=a,b&library=main", "--dry-run"],
        &["open", "macy", "--library", "main", "--dry-run"],
        &["open", "--review", "a,b", "--dry-run"],
        &["open", "--review", "--dry-run"],
    ] {
        let o = parse(&arguments(good)).unwrap_or_else(|e| panic!("{good:?}: {e}"));
        assert_eq!(o.command, "open", "{good:?}");
        assert!(o.dry_run, "{good:?}");
    }

    for bad in [
        &["open", "delve://confirm/macy"][..],
        &["open", "http://example.com"],
        &["open", "../etc"],
        &["open", "macy", "--dir", "/tmp/x", "--library", "main"],
        &["open", "delve://page/macy?library=main", "--dir", "/tmp/x"],
        &["open", "delve://page/macy", "--review", "a"],
    ] {
        assert!(parse(&arguments(bad)).is_err(), "{bad:?} should fail to parse");
    }

    assert!(USAGE.contains("delve://page/"), "USAGE must document delve://page/");
    assert!(USAGE.contains("delve://review"), "USAGE must document delve://review");
    assert!(USAGE.contains("--library"), "USAGE must document --library");
    assert!(USAGE.contains("--dry-run"), "USAGE must document --dry-run");
}

#[test]
fn layout_command_parses_and_enforces_agent_and_read_only_gates() {
    let args = arguments(&["layout"]);
    let opts = parse(&args).expect("delve layout should parse");
    assert_eq!(opts.command, "layout");
    assert!(!opts.json);

    let json_args = arguments(&["layout", "--json"]);
    let json_opts = parse(&json_args).expect("delve layout --json should parse");
    assert_eq!(json_opts.command, "layout");
    assert!(json_opts.json);

    assert!(read_only_may(true, &opts).is_ok(), "delve layout must be allowed under DELVE_READ_ONLY");
    let own = Some(std::ffi::OsString::from("/tmp/own-lib"));
    assert!(agent_may_in(own, &args, &opts).is_err(), "delve layout must be refused under DELVE_AGENT");
    assert!(USAGE.contains("delve layout"), "USAGE must document delve layout");
}
