//! Refactor 3a (Dec 3 2026): `src/main.rs` split into `src/cli/` (the
//! parser and the headless commands), `src/shot.rs` (offscreen pictures)
//! and `src/app.rs` (the window), so two build agents that add a CLI flag,
//! a shot flag or a key no longer meet in one file. The split changes no
//! behaviour: the parity checks below run the real `delve` and hold its
//! exit codes and exact error messages, before the split and after.

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

fn read(rel: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The real `delve` with `args`, the agent and Navigator walls given as
/// `env` (everything else of Delve's taken out of the environment).
fn delve_with(args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args);
    common::isolate(&mut command);
    for (key, value) in env {
        command.env(key, value);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.output().unwrap()
}

fn delve(args: &[&str]) -> Output {
    delve_with(args, &[])
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// A throwaway library with a topic and a claim under it.
fn library() -> TestDir {
    let dir = TestDir::new("main-split");
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    fs::write(dir.join("pages/topic.md"), "---\ntitle: Topic\nparents:\n  - library\nchildren:\n  - claim\n---\n").unwrap();
    fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\n").unwrap();
    dir
}

// ---- 1. a thin entry point ----

#[test]
fn main_is_a_thin_entry_point() {
    let main = read("src/main.rs");
    let lines = main.lines().count();
    assert!(lines < 250, "src/main.rs is {lines} lines: it only declares modules and dispatches");
    for module in ["mod cli;", "mod shot;", "mod app;"] {
        assert!(main.lines().any(|l| l.trim() == module), "src/main.rs declares `{module}`");
    }
    // The dispatch: CLI commands to cli/, shots to shot.rs, the window to app.rs.
    for call in ["cli::parse(", "shot::run(", "app::open("] {
        assert!(main.contains(call), "src/main.rs hands off with `{call}`");
    }
    // And none of their bodies stays behind.
    for gone in ["impl ApplicationHandler", "fn key_on(", "fn shot_picture(", "fn scan(", "fn run_command(", "struct Options", "const USAGE"] {
        assert!(!main.contains(gone), "src/main.rs still holds `{gone}`");
    }
    for file in ["src/cli/mod.rs", "src/cli/read.rs", "src/cli/write.rs", "src/shot.rs", "src/app.rs"] {
        assert!(Path::new(env!("CARGO_MANIFEST_DIR")).join(file).is_file(), "{file} exists");
    }
    let app = read("src/app.rs");
    assert!(app.contains("impl ApplicationHandler") && app.contains("for App") && app.contains("fn key_on("), "the window loop and key router are app.rs's");
    let cli = read("src/cli/mod.rs");
    assert!(cli.contains("const USAGE") && cli.contains("fn parse(") && cli.contains("fn agent_may("), "the parser, help and agent walls are cli/mod.rs's");
    assert!(read("src/cli/read.rs").contains("fn scan(") && read("src/cli/write.rs").contains("fn run_command("), "read and write commands in their own files");
}

// ---- 3. no mega-struct: a shot's options stand apart ----

/// Fields only `delve shot` reads: none of them is in the CLI's options.
const SHOT_FIELDS: &[&str] = &[
    "out", "from", "at", "unfold", "find", "size", "scale", "add", "rename", "ask", "agent", "cards", "zoom_out", "climb", "bar", "hold", "drop", "edit", "typing", "demo", "kind", "long", "lens", "lenses", "review", "changed", "question", "palette", "palette_given", "swatches", "shapes", "fills", "motion",
    "chat", "expand_box", "pick", "notes_keys", "menu", "answer", "runs", "debrief", "reply", "guide", "pointer", "pointer_cap", "press", "settings", "health", "lineage", "timeline", "review_merge", "review_page", "set", "player", "ui_size", "reading_size", "saved", "theme", "busy",
    "page_window", "page_open", "state_dir", "batch",
];

/// The field names of `struct NAME { … }` in `text` (one per line).
fn fields(text: &str, name: &str) -> Vec<String> {
    let head = format!("struct {name} {{");
    let start = text.find(&head).unwrap_or_else(|| panic!("no `{head}`"));
    let body = &text[start + head.len()..];
    let body = &body[..body.find("\n}").expect("the struct ends")];
    body.lines().map(str::trim).filter(|l| !l.starts_with("//") && l.contains(':')).map(|l| l.trim_start_matches("pub ").trim_start_matches("pub(crate) ").split(':').next().unwrap().trim().to_string()).collect()
}

#[test]
fn shot_options_stand_apart_from_the_cli() {
    let shot = read("src/shot.rs");
    let own = fields(&shot, "ShotOptions");
    for field in SHOT_FIELDS {
        assert!(own.iter().any(|f| f == field), "ShotOptions holds `{field}`: {own:?}");
    }
    let cli = read("src/cli/mod.rs");
    let options = fields(&cli, "Options");
    let mixed: Vec<&&str> = SHOT_FIELDS.iter().filter(|f| options.iter().any(|o| o == *f)).collect();
    assert!(mixed.is_empty(), "the CLI's Options holds shot fields {mixed:?}: they belong in ShotOptions (src/shot.rs)");
    assert!(options.len() < 30, "the CLI's Options has {} fields: {options:?}", options.len());
    // A shot flag is read in shot.rs, never in the CLI's files.
    for flag in ["\"--swatches\"", "\"--page-window\"", "\"--timeline\"", "\"--pointer\"", "\"--state-dir\"", "\"--palette\"", "\"--climb\""] {
        assert!(shot.contains(flag), "src/shot.rs reads {flag}");
        for file in ["src/cli/mod.rs", "src/cli/read.rs", "src/cli/write.rs", "src/main.rs"] {
            assert!(!read(file).contains(flag), "{file} reads the shot flag {flag}");
        }
    }
}

// ---- 2. the CLI, as before: exit codes and exact messages ----

/// A usage error: exit 1, and `delve: WHY`, a blank line and the help
/// (with a line end after it, which `--help` doesn't print).
#[track_caller]
fn refused(args: &[&str], why: &str) {
    let help = String::from_utf8(delve(&["--help"]).stdout).unwrap();
    let o = delve(args);
    assert_eq!(o.status.code(), Some(1), "{args:?}");
    assert_eq!(err(&o), format!("delve: {why}\n\n{help}\n"), "{args:?}");
}

/// A wall: exit 1, and only `delve: WHY` (no help).
#[track_caller]
fn walled(args: &[&str], env: &[(&str, &str)], why: &str) {
    let o = delve_with(args, env);
    assert_eq!(o.status.code(), Some(1), "{args:?} {env:?}");
    assert_eq!(err(&o), format!("delve: {why}\n"), "{args:?} {env:?}");
}

#[test]
fn help_and_version_are_as_before() {
    let o = delve(&["--help"]);
    assert_eq!(o.status.code(), Some(0));
    let help = String::from_utf8(o.stdout).unwrap();
    assert!(help.starts_with("Usage:\n  delve [open] [--dir FOLDER]\n") &&help.contains("delve shot") && help.contains("delve runs RUN --debrief [--stop N]"), "{help}");
    let o = delve(&["--version"]);
    assert_eq!((o.status.code(), String::from_utf8(o.stdout).unwrap()), (Some(0), format!("delve {}\n", env!("CARGO_PKG_VERSION"))));
}

#[test]
fn usage_errors_keep_their_words() {
    refused(&["frobnicate"], "unknown argument 'frobnicate'");
    refused(&["--size", "big"], "'big' is not a size like 1440x900");
    refused(&["--scale", "9"], "--scale needs a number from 0.5 to 4");
    refused(&["--dir"], "--dir needs a value");
    refused(&["scan", "extra"], "unknown argument 'extra'");
    refused(&["scan", "--weak", "--warnings"], "scan: give one of --weak or --warnings");
    refused(&["scan", "--timeline", "x"], "unknown argument '--timeline'");
    refused(&["show", "x", "--debrief"], "unknown argument '--debrief'");
    refused(&["scan", "--palette", "light"], "--demo, --kind, --long, --lens, --lenses, --review, --changed, --question, --palette, --swatches, --shapes, --fills and --motion go with shot");
    refused(&["find"], "find needs the words to look for, like delve find \"secret societies\"");
    refused(&["find", "x", "--limit", "0"], "--limit needs a number above 0");
    refused(&["find", "x", "--dupes"], "find needs nothing after --dupes");
    refused(&["add"], "add needs a title");
    refused(&["link", "a"], "link needs an id and one of --child-of, --parent-of, --jump-to, --funds, --steers, --served, --authored, --taught, --worked-with, --related, --crux");
    refused(&["link", "a", "--child-of", "b", "--jump-to", "c"], "give only one of --child-of, --parent-of, --jump-to");
    refused(&["archive", "a", "--child-of", "b"], "--child-of, --parent-of and --jump-to go with add or link");
    refused(&["add", "X", "--influence"], "unknown argument '--influence'");
    refused(&["link", "a", "--child-of", "b", "--known", "exposure"], "--known, --via, --pushed and --pulled go with --influence");
    refused(&["link", "a", "--jump-to", "b", "--influence", "--known", "exposure"], "--influence goes with --child-of or --parent-of, not --jump-to");
    refused(&["link", "a", "--child-of", "b", "--influence"], "--influence needs --known own-words, exposure or inference (how the influence is known)");
    refused(&["link", "a", "--child-of", "b", "--influence", "--known", "x"], "--known 'x' isn't own-words, exposure or inference");
    refused(&["link", "a", "--child-of", "b", "--influence", "--known", "exposure", "--pushed", "--pulled"], "give one of --pushed or --pulled");
    refused(&["link", "a", "--child-of", "b", "--influence", "--known", "exposure", "--via", "radio"], "--via: 'radio' isn't a carrier: via takes book, teacher, meeting, money, institution or media");
    refused(&["expand", "macy", "--start", "--dry-run"], "expand: --start starts the run and --dry-run only prints it; give one");
    refused(&["runs", "1", "--stop", "2"], "runs needs --debrief with --stop: delve runs RUN --debrief --stop N");
    refused(&["chat", "Hi"], "chat needs a message and --at ID");
    refused(&["show", "--model", "x"], "unknown argument '--model'");
}

#[test]
fn shot_flags_keep_their_words() {
    refused(&["shot"], "shot needs a file to write, like plex.png");
    refused(&["shot", "out.png", "--focus"], "--focus needs a value");
    refused(&["shot", "out.png", "--select"], "--select needs a value");
    refused(&["shot", "out.png", "--palette", "purple"], "--palette needs dark or light, not 'purple'");
    refused(&["shot", "out.png", "--weak"], "unknown argument '--weak'");
    refused(&["shot", "a.png", "b.png"], "unknown argument 'b.png'");
    #[cfg(feature = "shot-harness")]
    {
        refused(&["shot", "--page-window"], "shot needs a file to write, like plex.png");
        refused(&["shot", "--batch", "x.png"], "shot --batch reads its shots on stdin; give nothing else with it");
        refused(&["shot", "out.png", "--hold"], "--hold needs a value");
        refused(&["shot", "out.png", "--debrief"], "--debrief needs a value");
        refused(&["shot", "out.png", "--timeline"], "--timeline needs a value");
        refused(&["shot", "out.png", "--at", "soon"], "--at needs milliseconds");
        refused(&["shot", "out.png", "--kind", "claim"], "--kind and --long go with --demo");
        refused(&["shot", "out.png", "--motion", "m", "--from", "a"], "--motion draws one moment of its own; it doesn't go with --from or --climb");
        refused(&["shot", "out.png", "--pointer", "zz"], "--pointer needs X,Y in logical pixels or cap:LABEL, not 'zz'");
        refused(&["shot", "out.png", "--ui-size", "85"], "--ui-size needs 80 to 160 in steps of 10");
        refused(&["shot", "out.png", "--reading-size", "200"], "--reading-size needs 80 to 160 in steps of 10");
    }
    #[cfg(not(feature = "shot-harness"))]
    {
        refused(&["shot", "--batch"], "unknown argument '--batch'");
        refused(&["shot", "out.png", "--debrief", "answer"], "unknown argument '--debrief'");
    }
}

#[test]
fn the_agent_and_navigator_walls_hold() {
    let dir = library();
    let own = dir.to_str().unwrap();
    let agent = [("DELVE_AGENT", own), ("DELVE_DIR", own)];
    walled(&["runs"], &agent, "'runs' is user-only: an agent's work waits for review");
    walled(&["expand", "claim", "--start"], &agent, "'expand' is user-only: an agent's work waits for review");
    walled(&["scan", "--dir", own], &agent, "agents work only in their own research folder (no --dir)");
    walled(&["scan"], &[("DELVE_AGENT", "/somewhere/else"), ("DELVE_DIR", own)], "agents work only in their own research folder (no --dir)");
    walled(&["shot", "out.png"], &agent, "agents can't use 'shot'");
    walled(&["chat", "Hi", "--at", "topic"], &agent, "agents can't use 'chat'");
    walled(&["explainer"], &agent, "agents can't use 'explainer' (it writes pictures)");
    walled(&["theme", "check", "x.toml"], &agent, "agents can't use 'theme' (it writes pictures)");
    let navigator = [("DELVE_READ_ONLY", "1"), ("DELVE_DIR", own)];
    walled(&["label", "claim", "disputed"], &navigator, "the Navigator only reads the library: 'label' isn't allowed here (use scan, show, find, health or toread)");
    walled(&["shot", "out.png"], &navigator, "the Navigator only reads the library: 'shot' isn't allowed here (use scan, show, find, health or toread)");
    walled(&["open"], &navigator, "the Navigator only reads the library: 'open' isn't allowed here (use scan, show, find, health or toread)");
    walled(&["explainer"], &navigator, "the Navigator only reads the library: 'explainer' isn't allowed here");
    walled(&["theme", "check", "x.toml"], &navigator, "the Navigator only reads the library: 'theme' isn't allowed here");
    // Reading is let through, by both walls.
    for env in [&agent[..], &navigator[..]] {
        for args in [&["scan", "--weak", "--json"][..], &["find", "claim", "--limit", "5"], &["show", "claim"]] {
            let o = delve_with(args, env);
            assert_eq!(o.status.code(), Some(0), "{args:?} {env:?}: {}", err(&o));
        }
    }
}

#[test]
fn commands_run_as_before() {
    let dir = library();
    let at = dir.to_str().unwrap();
    let o = delve(&["scan", "--weak", "--json", "--dir", at]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let report: serde_json::Value = serde_json::from_slice(&o.stdout).expect("scan --weak --json prints JSON");
    assert!(report.is_object(), "{report}");
    let o = delve(&["find", "claim", "--limit", "5", "--dir", at]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(String::from_utf8_lossy(&o.stdout).contains("[claim]"));
    let o = delve(&["add", "Frank", "--child-of", "topic", "--dir", at]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(dir.join("pages/frank.md").is_file());
    let o = delve(&["link", "frank", "--parent-of", "claim", "--influence", "--known", "exposure", "--via", "book", "--pushed", "--dir", at]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(fs::read_to_string(dir.join("pages/frank.md")).unwrap().contains("claim"));
    // A theme check: the user's, its own exit code.
    let o = delve(&["theme", "list"]);
    assert_eq!((o.status.code(), err(&o)), (Some(1), "delve theme: usage: delve theme check FILE.toml [--out SWATCHES.png]\n".to_string()));
}

#[test]
fn invalid_config_fails_loudly() {
    let dir = TestDir::new("bad-config");
    let cfg_dir = dir.join("delve");
    fs::create_dir_all(&cfg_dir).unwrap();
    fs::write(cfg_dir.join("config.toml"), "bogus = \"yes\"\n").unwrap();
    let xdg = dir.to_str().unwrap();
    let o = delve_with(&["cost"], &[("XDG_CONFIG_HOME", xdg)]);
    assert_eq!(o.status.code(), Some(1), "stderr: {}", err(&o));
    assert!(err(&o).contains("unknown config key 'bogus'"), "stderr: {}", err(&o));
    // --help still works even when config.toml is invalid.
    let o = delve_with(&["--help"], &[("XDG_CONFIG_HOME", xdg)]);
    assert_eq!(o.status.code(), Some(0), "stderr: {}", err(&o));
}

#[cfg(unix)]
#[test]
fn cli_broken_pipe_exits_quietly_without_panic() {
    let cfg = TestDir::new("broken-pipe-cfg");
    let xdg = cfg.to_str().unwrap();
    for args in [&["--help"][..], &["actions"][..]] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
        command.args(args);
        common::isolate(&mut command);
        command.env("XDG_CONFIG_HOME", xdg);
        command.stdin(Stdio::null()).stdout(Stdio::from(writer)).stderr(Stdio::piped());
        let output = command.output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.is_empty(),
            "delve {args:?} must exit quietly on BrokenPipe with empty stderr, got: {stderr}"
        );
    }
}
