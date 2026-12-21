//! Step 7.7c-1b: `delve looked "TEXT"` in a hunt run, and Keep all / Put back
//! all on found and not-found hunts. Every test runs against a throwaway
//! library in `TestDir` with no model calls and no live library data.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use delve::agents::{self, RunMode};
use delve::graph::{self, Label, What};
use delve::testdir::TestDir;
use delve::write;

const BIN: &str = env!("CARGO_BIN_EXE_delve");
const DEC_21_2026: &str = "1797854400"; // 2026-12-21 12:00:00 UTC
const DEC_21_LATE: &str = "1797897300"; // 2026-12-21 23:55:00 UTC
const DEC_22_EARLY: &str = "1797897900"; // 2026-12-22 00:05:00 UTC

struct World {
    dir: TestDir,
    runs: TestDir,
    run: PathBuf,
    log: PathBuf,
}

impl World {
    fn new(name: &str, request: Option<&str>) -> Self {
        let dir = TestDir::new(&format!("hunt-looked-lib-{name}"));
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(dir.join("README.md"), "# Library\n").unwrap();
        fs::write(dir.join("pages/parent.md"), "---\ntitle: Did Vell trade all year?\nkind: question\nstate: open\n---\nQuestion text.\n").unwrap();
        fs::write(
            dir.join("pages/hunch.md"),
            "---\ntitle: The harbour ledger was kept in two hands\nkind: hunch\nsettles: The original ledger volumes\nsources:\n  - \"Old summary entry (read: summary)\"\nparents:\n  - parent\n---\nOriginal hunch text.\nSecond line.\n",
        )
        .unwrap();
        fs::write(
            dir.join("pages/other.md"),
            "---\ntitle: The harbour office\nkind: claim\nparents:\n  - parent\njumps:\n  - hunch\n---\nOther page text.\n",
        )
        .unwrap();
        fs::write(dir.join("pages/peer.md"), "---\ntitle: The winter pier\nkind: claim\nparents:\n  - parent\n---\nPeer page text.\n").unwrap();

        let runs = TestDir::new(&format!("hunt-looked-runs-{name}"));
        let run = runs.join("1797854400");
        fs::create_dir_all(&run).unwrap();
        if let Some(json) = request {
            let with_research = json.replace("$RESEARCH", &dir.to_string_lossy());
            fs::write(run.join("request.json"), with_research).unwrap();
        }
        let log = run.join("written.log");
        Self { dir, runs, run, log }
    }

    fn hunt(name: &str) -> Self {
        Self::new(
            name,
            Some(r#"{"mode":"hunt","focus":"hunch","focus_title":"The harbour ledger was kept in two hands","request":"Hunt \"The harbour ledger was kept in two hands\"","research":"$RESEARCH","started":1797854400}"#),
        )
    }

    fn new_hunt_run(&self, run_id: &str) -> (PathBuf, PathBuf) {
        let run = self.runs.join(run_id);
        fs::create_dir_all(&run).unwrap();
        let req = serde_json::json!({
            "mode": "hunt",
            "focus": "hunch",
            "focus_title": "The harbour ledger was kept in two hands",
            "request": "Hunt \"The harbour ledger was kept in two hands\"",
            "research": self.dir.to_path_buf(),
            "started": 1797854401u64,
        });
        fs::write(run.join("request.json"), req.to_string()).unwrap();
        let log = run.join("written.log");
        (run, log)
    }

    /// Runs `delve` as a Delve-launched agent (`DELVE_DIR`, `DELVE_AGENT`, `DELVE_AGENT_LOG`).
    fn agent(&self, args: &[&str], stdin: Option<&str>, now: &str) -> Output {
        self.agent_with_log(&self.log, args, stdin, now)
    }

    fn agent_with_log(&self, log: &Path, args: &[&str], stdin: Option<&str>, now: &str) -> Output {
        run_bin(
            args,
            &[
                ("DELVE_DIR", self.dir.as_os_str()),
                ("DELVE_AGENT", self.dir.as_os_str()),
                ("DELVE_AGENT_LOG", log.as_os_str()),
                ("DELVE_TEST_NOW", OsStr::new(now)),
                ("TZ", OsStr::new("UTC")),
            ],
            stdin,
        )
    }

    /// Runs `delve` with `--dir` and only `DELVE_AGENT_LOG` (outside-run style).
    fn logged(&self, args: &[&str], stdin: Option<&str>, now: &str) -> Output {
        self.logged_with_log(&self.log, args, stdin, now)
    }

    fn logged_with_log(&self, log: &Path, args: &[&str], stdin: Option<&str>, now: &str) -> Output {
        let dir_s = self.dir.to_string_lossy().into_owned();
        let mut full = Vec::with_capacity(args.len() + 2);
        full.extend_from_slice(args);
        full.push("--dir");
        full.push(&dir_s);
        run_bin(&full, &[("DELVE_AGENT_LOG", log.as_os_str()), ("DELVE_TEST_NOW", OsStr::new(now)), ("TZ", OsStr::new("UTC"))], stdin)
    }

    /// Runs `delve` by hand (no agent env at all).
    fn by_hand(&self, args: &[&str], extra_env: &[(&str, &OsStr)]) -> Output {
        let dir_s = self.dir.to_string_lossy().into_owned();
        let mut full = Vec::with_capacity(args.len() + 2);
        full.extend_from_slice(args);
        full.push("--dir");
        full.push(&dir_s);
        run_bin(&full, extra_env, None)
    }

    fn hunch(&self) -> String {
        fs::read_to_string(self.dir.join("pages/hunch.md")).unwrap()
    }

    fn log_bytes(&self) -> Option<Vec<u8>> {
        fs::read(&self.log).ok()
    }
}

fn run_bin(args: &[&str], env: &[(&str, &OsStr)], stdin: Option<&str>) -> Output {
    let mut cmd = Command::new(BIN);
    cmd.args(args)
        .env_remove("DELVE_DIR")
        .env_remove("DELVE_AGENT")
        .env_remove("DELVE_AGENT_LOG")
        .env_remove("DELVE_READ_ONLY")
        .env_remove("DELVE_MODEL")
        .env_remove("DELVE_TEST_NOW")
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("spawn delve");
    if let Some(input) = stdin {
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    }
    child.wait_with_output().expect("wait delve")
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    collect(root, root, &mut out);
    out
}

fn collect(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, out);
        } else if path.is_file() {
            let rel = path.strip_prefix(root).unwrap().to_path_buf();
            out.insert(rel, fs::read(&path).unwrap());
        }
    }
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn assert_refused(w: &World, before: &BTreeMap<PathBuf, Vec<u8>>, log_before: &Option<Vec<u8>>, o: &Output, label: &str) -> String {
    assert!(!o.status.success(), "{label} should be refused; stdout: {}", stdout(o));
    assert_eq!(snapshot(&w.dir), *before, "{label} changed library files");
    assert_eq!(w.log_bytes(), *log_before, "{label} appended to written.log");
    stderr(o)
}

#[path = "hunt_looked/tests.rs"]
mod tests;
