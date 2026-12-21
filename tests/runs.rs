//! `delve runs` and `delve runs RUN` elapsed time: finished runs say how
//! long they took ("under 1 min", "17 min",
//! "1 h 5 min"), running runs say how long so far ("running 4 min"), and runs
//! with no `exit` file that aren't running print no time and no error.

use std::fs;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, UNIX_EPOCH};

use delve::clock;
use delve::testdir::TestDir;

mod common;

struct Sleeper(Child);

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn delve_runs(library: &Path, agents: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    common::isolate(&mut command);
    command.args(args).arg("--dir").arg(library).env("DELVE_AGENTS", agents);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.output().unwrap()
}

fn make_run(agents: &Path, library: &Path, id: &str, mode: &str, request: &str, started: u64, exit_at: Option<u64>) -> std::path::PathBuf {
    let dir = agents.join(id);
    fs::create_dir_all(&dir).unwrap();
    let mut meta = serde_json::json!({
        "request": request,
        "mode": mode,
        "started": started,
        "research": library,
    });
    if mode == "ask" {
        meta["question"] = serde_json::json!(request);
    }
    fs::write(dir.join("request.json"), meta.to_string()).unwrap();
    if let Some(ended) = exit_at {
        let file = fs::File::create(dir.join("exit")).unwrap();
        use std::io::Write;
        (&file).write_all(b"0\n").unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(ended)).unwrap();
    }
    dir
}

#[test]
fn delve_runs_prints_elapsed_time_in_list_and_record() {
    let base = TestDir::new("runs-elapsed");
    let library = base.join("library");
    let agents = base.join("agents");
    fs::create_dir_all(library.join("pages")).unwrap();
    fs::write(library.join("README.md"), "# Library\n").unwrap();
    let library = fs::canonicalize(&library).unwrap();

    // 17 min (1036 s, like real run 1796600861).
    make_run(&agents, &library, "1796600861", "expand", "Expand \"Macy\"", 1_796_600_861, Some(1_796_601_897));
    // 1 h 5 min (3900 s).
    make_run(&agents, &library, "1796602000", "ask", "Long question?", 1_796_602_000, Some(1_796_605_900));
    // Under 1 min (45 s).
    make_run(&agents, &library, "1796606000", "free", "Quick fix", 1_796_606_000, Some(1_796_606_045));
    // Crashed / old run: no exit file and not running.
    let crashed = make_run(&agents, &library, "1796607000", "expand", "Crashed run", 1_796_607_000, None);
    fs::write(crashed.join("pid"), "999999999").unwrap();
    // Still running (4 min 10 s ago -> "running 4 min").
    let live_started = clock::wall().saturating_sub(250);
    let live = make_run(&agents, &library, "1796608000", "expand", "Live run", live_started, None);
    let sleeper = Sleeper(Command::new("sleep").arg("30").current_dir(&live).spawn().unwrap());
    fs::write(live.join("pid"), sleeper.0.id().to_string()).unwrap();

    // `delve runs` (the list).
    let list_out = delve_runs(&library, &agents, &["runs"]);
    assert!(list_out.status.success(), "stderr: {}", String::from_utf8_lossy(&list_out.stderr));
    let list = String::from_utf8_lossy(&list_out.stdout);
    let line_of = |id: &str| list.lines().find(|l| l.starts_with(id)).unwrap_or_else(|| panic!("missing {id} in:\n{list}"));

    assert!(line_of("1796600861").contains("17 min"), "17 min line: {}", line_of("1796600861"));
    assert!(line_of("1796602000").contains("1 h 5 min"), "1 h 5 min line: {}", line_of("1796602000"));
    assert!(line_of("1796606000").contains("under 1 min"), "under 1 min line: {}", line_of("1796606000"));
    assert!(line_of("1796608000").contains("running 4 min"), "running line: {}", line_of("1796608000"));
    assert!(!line_of("1796607000").contains("min") && !line_of("1796607000").contains("running"), "crashed line should have no time: {}", line_of("1796607000"));

    // `delve runs RUN` (one run's record): same time on its summary line (line 2).
    let summary_of = |id: &str| {
        let out = delve_runs(&library, &agents, &["runs", id]);
        assert!(out.status.success(), "{id} stderr: {}", String::from_utf8_lossy(&out.stderr));
        assert!(out.stderr.is_empty(), "{id} unexpected stderr: {}", String::from_utf8_lossy(&out.stderr));
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.lines().nth(1).unwrap_or_else(|| panic!("{id} missing summary line:\n{text}")).to_string()
    };

    assert!(summary_of("1796600861").contains("17 min"), "17 min summary: {}", summary_of("1796600861"));
    assert!(summary_of("1796602000").contains("1 h 5 min"), "1 h 5 min summary: {}", summary_of("1796602000"));
    assert!(summary_of("1796606000").contains("under 1 min"), "under 1 min summary: {}", summary_of("1796606000"));
    assert!(summary_of("1796608000").contains("running 4 min"), "running summary: {}", summary_of("1796608000"));
    let crashed_summary = summary_of("1796607000");
    assert!(!crashed_summary.contains("min") && !crashed_summary.contains("running"), "crashed summary should have no time: {crashed_summary}");

    drop(sleeper);
}
