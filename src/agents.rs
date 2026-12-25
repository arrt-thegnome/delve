//! Research agents started from the command bar.
//!
//! Each one is Claude Code run headless (`claude -p`, Opus) in its own
//! folder under `~/.local/state/delve/agents/`, with the truth rules in its
//! instructions and a locked-down tool set: web search and fetch, reading
//! files in the library folder, and `delve` commands. Those are its only
//! way to write, so every page it makes is marked `from: agent`, every
//! label it sets waits for the user as `agent: LABEL`, it can't change a long
//! page, and it can't confirm, accept or archive. It runs in its own process group, so it keeps going if Delve
//! closes; its card is rebuilt from its log the next time Delve opens.
//!
//! The folder holds `request.json` (what was asked, from which thought,
//! when), `pid`, `log.jsonl` (Claude's stream), `err.log`, `exit` (written
//! when it ends), `written.log` (what `delve` wrote for it: `added\tID` and
//! `wrote\tPATH` lines), and markers: `stopped`, `dismissed`, `committed`
//! (git showed its files committed; set at a later start).
//!
//! Three modes (`RunMode`): a free request (`start`), an Expand
//! (`start_expand_on`) and an Ask (`start_ask_on`), each with its own
//! instructions and time limit. `Agents::record` reads what one run
//! changed; `write::keep_run` and `write::put_back_run` keep or put back
//! all of it as one undoable `Change`.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use serde_json::Value;

use crate::models::{self, ModelId};

pub mod hunt;
mod instructions;
mod launch;
mod record;
mod rules;
mod steps;
pub use launch::{dry_run, dry_run_garden, reply_preview, ReplyTo, OUTSIDE, OUTSIDE_LIMIT, REPLY_ANSWER_MAX};
use launch::{alive, live_pid, outside_open, Launch};
pub use record::{link_copies, record, written_log, FileNow, Record, Review, RunFile, RunLabel, RunLink};
use record::{committed, written};
pub use rules::rules;
pub use steps::{count_steps, describe, steps_in, words, Steps};

/// At most this many run at once.
pub const AT_ONCE: usize = 3;

/// How many pages one Expand proposes, at least and at most (new pages and
/// existing ones it links). 3 to 5 while the user judges the quality; 5 to 8
/// later.
pub const EXPAND_PAGES: (usize, usize) = (3, 5);
/// The most new pages one run may make (the clutter
/// plan): `delve add` and `delve page` refuse the next one in a run
/// (`page::may_make_page`). Extending pages that are there is unlimited.
pub const NEW_PAGES_PER_RUN: usize = 15;

/// What a research run is told about `NEW_PAGES_PER_RUN`: Ask's and a free
/// request's instructions, and `delve run start`.
pub fn cap_words() -> String {
    cap_words_with("delve body, source, link")
}

/// `cap_words`, with what extending means for this kind of run: Ask may
/// change only pages it made, and link the rest.
fn cap_words_with(how: &str) -> String {
    format!("Extend an existing page before making a new one ({how}). A run may make {NEW_PAGES_PER_RUN} new pages at most: delve refuses the next one; list what's left as a followup in your report.")
}
/// The gardener's time limit, in seconds.
pub const GARDEN_LIMIT: u64 = 30 * 60;
/// The most new pages one gardener run may make (its sub-group pages):
/// fewer than a research run's `NEW_PAGES_PER_RUN`, since it tidies.
pub const GARDEN_NEW_PAGES: usize = 10;
/// A hunt's time limit, in seconds (15 minutes).
pub const HUNT_LIMIT: u64 = 15 * 60;
/// The most new pages one hunt run may make, each a child of its hunch.
pub const HUNT_NEW_PAGES: usize = 5;
/// What a gardener run's card says was asked.
pub const GARDEN_REQUEST: &str = "Garden the library";

/// The most new pages the run in `folder` may make: its mode's cap, from
/// its `request.json` (a research run's when it can't be read).
pub fn new_pages_cap(folder: &Path) -> usize {
    let mode = fs::read_to_string(folder.join("request.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).map(|meta| RunMode::from_meta(&meta));
    match mode {
        Some(RunMode::Garden) => GARDEN_NEW_PAGES,
        Some(RunMode::Hunt) => HUNT_NEW_PAGES,
        Some(RunMode::Free | RunMode::Expand | RunMode::Ask { .. }) | None => NEW_PAGES_PER_RUN,
    }
}

/// An Expand's time limit, in seconds.
pub const EXPAND_LIMIT: u64 = 10 * 60;
/// An Ask's time limit, in seconds.
pub const ASK_LIMIT: u64 = 15 * 60;

/// What an agent was started to do.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
pub enum RunMode {
    /// The `/` box: research or a change, in the user's words.
    #[default]
    Free,
    /// Propose the centre's neighbourhood (`EXPAND_PAGES` pages).
    Expand,
    /// Answer the user's question on the map, as a question page under the centre.
    Ask { question: String },
    /// The gardener: proposes merges, sub-groups for hot buses and parents
    /// for strays, from the health report its message carries
    /// (`health.rs`). Proposes, never decides. User's `delve garden --start`.
    Garden,
    /// A hunch hunt: one hunch, 15 minutes, up to `HUNT_NEW_PAGES` new child
    /// pages under it (`agents/hunt.rs`). Starting and instructions come in c-2.
    Hunt,
}

impl RunMode {
    /// Its time limit, in seconds.
    pub fn limit(&self) -> u64 {
        match self {
            RunMode::Free => TIME_LIMIT,
            RunMode::Expand => EXPAND_LIMIT,
            RunMode::Ask { .. } => ASK_LIMIT,
            RunMode::Garden => GARDEN_LIMIT,
            RunMode::Hunt => HUNT_LIMIT,
        }
    }

    /// "agent", "Expand", "Ask", "Garden", "Hunt": for cards and messages.
    pub fn name(&self) -> &'static str {
        match self {
            RunMode::Free => "agent",
            RunMode::Expand => "Expand",
            RunMode::Ask { .. } => "Ask",
            RunMode::Garden => "Garden",
            RunMode::Hunt => "Hunt",
        }
    }

    pub fn word(&self) -> &'static str {
        match self {
            RunMode::Free => "free",
            RunMode::Expand => "expand",
            RunMode::Ask { .. } => "ask",
            RunMode::Garden => "garden",
            RunMode::Hunt => "hunt",
        }
    }

    /// The model layer's mode, for its lock: a free request is held like
    /// Ask (the same tools).
    pub fn lock(&self) -> models::Mode {
        match self {
            // The gardener and hunts write with the same delve commands as Expand:
            // the same lock (no new tools, folders or allow rules).
            RunMode::Expand | RunMode::Garden | RunMode::Hunt => models::Mode::Expand,
            RunMode::Free | RunMode::Ask { .. } => models::Mode::Ask,
        }
    }

    /// From `request.json`; an old one without a mode is a free request.
    pub(crate) fn from_meta(meta: &Value) -> RunMode {
        let text = |key: &str| meta.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        match text("mode").as_str() {
            "expand" => RunMode::Expand,
            "ask" => RunMode::Ask { question: text("question") },
            "garden" => RunMode::Garden,
            "hunt" => RunMode::Hunt,
            _ => RunMode::Free,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum State {
    Running,
    Done,
    Failed(String),
    Stopped,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Card {
    pub id: String,
    /// Free, Expand or Ask (with its question).
    pub mode: RunMode,
    /// The model that ran it, as `ModelId::name()`; None for runs from
    /// before models were recorded. Shown on the card, short.
    pub model: Option<String>,
    pub request: String,
    pub focus: String,
    /// Seconds since 1970.
    pub started: u64,
    pub ended: Option<u64>,
    pub state: State,
    /// What it's doing now, or did last.
    pub doing: String,
    /// Thoughts it added, by id, in order.
    pub added: Vec<String>,
    /// Every file it wrote (added or changed), in order.
    pub touched: Vec<PathBuf>,
    /// Its closing report.
    pub summary: Option<String>,
    /// What it used and cost, from its log's closing `result` (Claude
    /// Code's own `total_cost_usd`); None until then, or if it never had one.
    pub cost: Option<crate::cost::Usage>,
}

impl Card {
    /// The ids of the thought files it wrote, added ones first.
    pub fn thoughts(&self) -> Vec<String> {
        let mut ids = self.added.clone();
        for path in &self.touched {
            if let Some(id) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        ids
    }
}

/// Reading one agent's stream a piece at a time.
#[derive(Default)]
struct Progress {
    read: u64,
    doing: String,
    summary: Option<String>,
    failed: Option<String>,
    /// The closing `result`'s tokens and cost.
    usage: Option<crate::cost::Usage>,
}

/// A finished run's log bigger than this is first read from its last
/// `LOG_TAIL` bytes only (its closing lines are all a card needs); the
/// whole of it only if no ending is found there.
const LOG_TAIL: u64 = 512 * 1024;

/// Every run folder `poll` has seen, by id: where the debrief finds a
/// card's `report.jsonl` (a `Card` doesn't carry its folder).
static FOLDERS: std::sync::Mutex<std::collections::BTreeMap<String, PathBuf>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// True when `run_research` names the same library as `library` (canonicalized
/// when both exist on disk, exact path equality when neither exists).
pub(crate) fn same_library(run_research: &Path, library: &Path, library_canon: Option<&Path>) -> bool {
    match (fs::canonicalize(run_research).ok(), library_canon) {
        (Some(a), Some(b)) => a == b,
        (None, None) => run_research == library,
        _ => false,
    }
}

/// The folder of run `id`: as last polled, else under `default_root`.
pub fn folder_of(id: &str) -> PathBuf {
    FOLDERS.lock().ok().and_then(|f| f.get(id).cloned()).unwrap_or_else(|| default_root().join(id))
}

pub struct Agents {
    root: PathBuf,
    research: PathBuf,
    progress: HashMap<String, Progress>,
    pub cards: Vec<Card>,
    /// Finished runs the user closed (× on the card): not on the board, still
    /// in the run log (`history`).
    closed: Vec<Card>,
    /// Agents whose files were handed to sync this session.
    handed: std::collections::HashSet<String>,
    /// Finished agents' files, waiting for the window to take them.
    finished: Vec<(String, Vec<PathBuf>)>,
    first_poll: bool,
    /// Grows with every write any agent makes (the size of their
    /// `written.log`s, which `delve` appends after its copies): the window
    /// redraws a review when it changes.
    pub writes: u64,
    /// The model cost ledger each finished run gets one line in
    /// (`cost.rs`). None (tests, shots, the command line): nothing is
    /// written. Only the window sets it.
    pub ledger: Option<PathBuf>,
    /// Why the ledger couldn't be written, for the window to say once.
    pub ledger_problem: Option<String>,
    /// A program started in the model's place: tests' stub, so no test
    /// ever starts a real model. None everywhere else.
    stand_in: Option<PathBuf>,
}

/// How long an agent may run before it's stopped (what it proposed stays).
pub const TIME_LIMIT: u64 = 30 * 60;

/// Under an agent, called by `delve` after each change: keeps a copy of
/// each thought file from before the agent first touched it (`before/NAME`,
/// or `before/NAME.new` when the agent made it) and what it wrote last
/// (`after/NAME`). The window shows the difference for review.
pub fn keep_copies(dir: &Path, files: &[(PathBuf, Option<String>, Option<String>)]) {
    for (path, before, after) in files {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        let first = dir.join("before").join(&name);
        let new = dir.join("before").join(format!("{name}.new"));
        if !first.exists() && !new.exists() {
            let _ = fs::create_dir_all(dir.join("before"));
            let _ = match before {
                Some(text) => fs::write(&first, text),
                None => fs::write(&new, ""),
            };
        } else {
            // Someone else (the user, another agent, a sync) changed the file
            // between this run's writes: its first `before` and last
            // `after` no longer describe only this run, so mark the gap.
            // Keep all and Put back all then leave the file alone.
            let last = fs::read_to_string(dir.join("after").join(&name)).ok();
            if last.is_some() && before.as_deref() != last.as_deref() {
                let _ = fs::write(dir.join("before").join(format!("{name}.gap")), "");
            }
        }
        if let Some(text) = after {
            let _ = fs::create_dir_all(dir.join("after"));
            let _ = fs::write(dir.join("after").join(&name), text);
        }
    }
}

/// The wall clock (`clock::wall`: a shot's pinned one, else the real one).
fn now_secs() -> u64 {
    crate::clock::wall()
}

/// `$DELVE_AGENTS`, else `$XDG_STATE_HOME/delve/agents`, or
/// `~/.local/state/delve/agents`.
pub fn default_root() -> PathBuf {
    if let Some(root) = std::env::var_os("DELVE_AGENTS") {
        return PathBuf::from(root);
    }
    crate::state::home().join("delve/agents")
}

impl Agents {
    /// Call `poll` next: agents that finished while Delve was closed come
    /// back from it, for their commit.
    pub fn new(root: PathBuf, research: PathBuf) -> Self {
        Agents { root, research, progress: HashMap::new(), cards: Vec::new(), closed: Vec::new(), handed: Default::default(), finished: Vec::new(), first_poll: true, writes: 0, ledger: None, ledger_problem: None, stand_in: None }
    }

    /// Blocks until run `run` has ended (its `exit` file is there, or its
    /// process is gone), looking every `every`, then returns its card as
    /// `poll` reads it: `delve runs RUN --wait`.
    pub fn wait(&mut self, run: &str, every: std::time::Duration) -> Result<Card, String> {
        let dir = self.folder(run)?;
        let since = std::time::Instant::now();
        loop {
            // A run with no pid yet is between its request.json and its
            // start; one that never gets one didn't start.
            // The shell makes `exit` (and the start makes `pid`) empty first,
            // then writes the number: only a file with text in it counts, or a
            // clean run read in that gap would look failed.
            let filled = |name: &str| fs::read_to_string(dir.join(name)).is_ok_and(|t| !t.trim().is_empty());
            let has_pid = filled("pid");
            let outside = dir.join(OUTSIDE).exists();
            if filled("exit") || (outside && !outside_open(&dir)) || (!outside && has_pid && live_pid(&dir).is_none()) || (!outside && !has_pid && since.elapsed().as_secs() > 30) {
                break;
            }
            std::thread::sleep(every);
        }
        self.poll();
        self.cards.iter().chain(&self.closed).find(|c| c.id == run).cloned().ok_or(format!("run '{run}' has no card"))
    }

    /// This research folder's agent folders, oldest first.
    fn folders(&self) -> Vec<(PathBuf, Value)> {
        let Ok(entries) = fs::read_dir(&self.root) else { return Vec::new() };
        let mut dirs: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        dirs.into_iter()
            .filter_map(|dir| {
                let meta = fs::read_to_string(dir.join("request.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())?;
                let research = meta.get("research").and_then(Value::as_str).map(PathBuf::from);
                research.is_none_or(|r| r == self.research).then_some((dir, meta))
            })
            .collect()
    }

    /// What the latest agents changed in the thought file at `path`, if
    /// any. Agents are chained only while each started from exactly what
    /// the one before it left; anything in between (an accept, an edit, a
    /// sync) starts the review again from the later agent, so a review
    /// never reaches back past work that stood.
    pub fn review(&self, path: &Path) -> Option<Review> {
        let name = path.file_name()?.to_string_lossy().into_owned();
        let mut found: Option<Review> = None;
        for (dir, meta) in self.folders() {
            let first = dir.join("before").join(&name);
            let before = if first.exists() {
                Some(fs::read_to_string(&first).ok()?)
            } else if dir.join("before").join(format!("{name}.new")).exists() {
                None
            } else {
                continue;
            };
            let Ok(after) = fs::read_to_string(dir.join("after").join(&name)) else { continue };
            let request = meta.get("request").and_then(Value::as_str).unwrap_or("").to_string();
            found = Some(match found {
                Some(earlier) if before.as_ref() == Some(&earlier.after) => Review { request, agents: earlier.agents + 1, before: earlier.before, after, changed_since: false },
                _ => Review { request, agents: 1, before, after, changed_since: false },
            });
        }
        let mut review = found?;
        review.changed_since = fs::read_to_string(path).ok().as_ref() != Some(&review.after);
        Some(review)
    }

    /// What one run (an Expand, an Ask, or a free request) changed: the
    /// pages it made, the pages it changed, the labels and links it set,
    /// and whether each file still stands as it left it. For "this Expand
    /// added 4 pages, 3 labels waiting", Keep all and Put back all.
    pub fn record(&self, run: &str) -> Result<Record, String> {
        record(&self.folder(run)?, &self.research)
    }

    /// One run's folder, by its name, if it's a run on this library.
    pub fn folder(&self, run: &str) -> Result<PathBuf, String> {
        if run.is_empty() || run.starts_with('.') || run.contains(['/', '\\']) {
            return Err(format!("'{run}' isn't a run (they're named like 1764170000)"));
        }
        let dir = self.root.join(run);
        let meta = fs::read_to_string(dir.join("request.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).ok_or(format!("there's no run '{run}'"))?;
        let same = |r: PathBuf| fs::canonicalize(&r).unwrap_or(r) == fs::canonicalize(&self.research).unwrap_or_else(|_| self.research.clone());
        if meta.get("research").and_then(Value::as_str).map(PathBuf::from).is_some_and(|r| !same(r)) {
            return Err(format!("run '{run}' worked on another library"));
        }
        Ok(dir)
    }

    /// Every run on this library, newest first, as records.
    pub fn records(&self) -> Vec<Record> {
        self.folders().into_iter().rev().filter_map(|(dir, _)| record(&dir, &self.research).ok()).collect()
    }

    /// Finished agents' files for the window to commit: (id, paths). Each
    /// agent once per session, until git shows its files committed
    /// (committing again is harmless).
    pub fn take_finished(&mut self) -> Vec<(String, Vec<PathBuf>)> {
        std::mem::take(&mut self.finished)
    }

    /// How many closed (× CLOSE) runs there are: with the board's finished
    /// cards, what the cost figures are read again for.
    pub fn closed_count(&self) -> usize {
        self.closed.len()
    }

    pub fn running(&self) -> usize {
        self.cards.iter().filter(|c| c.state == State::Running).count()
    }

    /// Starts an agent on `request`, from the thought `focus`. Returns its id.
    /// `selected`: the name selected beside the centre, as (id, title).
    pub fn start(&mut self, request: &str, focus: &str, focus_title: &str, selected: Option<(&str, &str)>) -> Result<String, String> {
        let request = request.trim();
        if request.is_empty() {
            return Err("say what to research".into());
        }
        self.launch(Launch::new(&self.research, RunMode::Free, request, focus, focus_title, selected))
    }

    /// Starts a `/` run from the chat (Shift+Enter) that replies to the
    /// earlier run `to`: its message carries that run's request and answer,
    /// then the user's words; its `request.json` names it in `reply_to`. A
    /// normal `/` run otherwise: the same lock, limit and 3 at once.
    pub fn start_reply(&mut self, message: &str, focus: &str, focus_title: &str, to: ReplyTo) -> Result<String, String> {
        let message = message.trim();
        if message.is_empty() {
            return Err("say what to research".into());
        }
        self.launch(Launch::reply(&self.research, message, focus, focus_title, to))
    }

    /// Starts an Expand on the thought `focus`, run by `model`: an agent
    /// proposes its neighbourhood (`EXPAND_PAGES`), in `EXPAND_LIMIT`.
    /// Returns the run's id. The window's Expand box (Ctrl+Shift+E).
    /// Refused in words for a model that can't be held to the research limits.
    pub fn start_expand_on(&mut self, model: &ModelId, focus: &str, focus_title: &str) -> Result<String, String> {
        self.launch(Launch::new(&self.research, RunMode::Expand, "", focus, focus_title, None).on(model))
    }

    /// Starts an Ask from the thought `focus`, run by `model`: an agent
    /// answers `question` as a question page under it, in `ASK_LIMIT`.
    /// Returns the run's id. The window's `?` box. Refused in words for a
    /// model that can't be held to the research limits.
    pub fn start_ask_on(&mut self, model: &ModelId, question: &str, focus: &str, focus_title: &str) -> Result<String, String> {
        let question = question.split_whitespace().collect::<Vec<_>>().join(" ");
        if question.is_empty() {
            return Err("say what to ask".into());
        }
        self.launch(Launch::new(&self.research, RunMode::Ask { question }, "", focus, focus_title, None).on(model))
    }

    /// Starts the gardener, run by `model`, on the root: it proposes from
    /// `brief` (the health report's lines), in `GARDEN_LIMIT`, making
    /// `GARDEN_NEW_PAGES` at most. User's `delve garden --start` (the
    /// window's key is wave 2). The same lock and 3 at once as any run.
    pub fn start_garden_on(&mut self, model: &ModelId, brief: &str) -> Result<String, String> {
        self.launch(Launch::garden(&self.research, brief).on(model))
    }

    /// A new, empty run folder named for `started` (`1764170000`, or
    /// `1764170000-2` when that's taken), with its `request.json`.
    fn new_folder(&self, started: u64, meta: &Value) -> Result<(String, PathBuf), String> {
        let mut id = started.to_string();
        let mut n = 1;
        while self.root.join(&id).exists() {
            n += 1;
            id = format!("{started}-{n}");
        }
        let dir = self.root.join(&id);
        fs::create_dir_all(&dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
        fs::write(dir.join("request.json"), meta.to_string()).map_err(|e| e.to_string())?;
        Ok((id, dir))
    }

    /// `delve run start`: a run for an agent Delve didn't start (a T3
    /// delegate or a Claude session researching for the library). Makes its
    /// folder and marks it outside; the agent sets `DELVE_AGENT_LOG` to the
    /// returned folder's `written.log`, so its `delve` writes and `delve
    /// report` lines land there, and ends it with `finish_outside`. Its card
    /// and debrief are then the same as any run's. `model` is said on the
    /// card as given (like t3/claude-opus-5-5). `started` is now, or when
    /// it really started for a run recorded after the fact. Never refused
    /// by `AT_ONCE` (Delve didn't start it and can't stop it), though an
    /// open one counts toward it for the window's own starts.
    pub fn start_outside(&mut self, request: &str, focus: &str, focus_title: &str, model: &str, started: u64) -> Result<(String, PathBuf), String> {
        let request = request.split_whitespace().collect::<Vec<_>>().join(" ");
        if request.is_empty() {
            return Err("say what the run researches".into());
        }
        let meta = serde_json::json!({
            "request": request, "focus": focus, "focus_title": focus_title, "started": started, "research": self.research,
            "mode": RunMode::Free.word(), "limit": OUTSIDE_LIMIT, "model": model, "outside": true,
        });
        let (id, dir) = self.new_folder(started, &meta)?;
        fs::write(dir.join(OUTSIDE), "").map_err(|e| e.to_string())?;
        self.poll();
        Ok((id, dir))
    }

    /// A run started outside Delve (`delve run start`): × ends only the
    /// run, not the agent.
    pub fn is_outside(&self, id: &str) -> bool {
        self.root.join(id).join(OUTSIDE).exists()
    }

    /// `delve run finish RUN`: ends an outside run with its closing report
    /// (the debrief's first stop), written as the closing `result` line a
    /// Delve run's log ends with. Refused for Delve's own runs and for one
    /// already finished.
    pub fn finish_outside(&mut self, run: &str, report: &str) -> Result<(), String> {
        let dir = self.folder(run)?;
        if !dir.join(OUTSIDE).exists() {
            return Err(format!("run '{run}' was started by Delve; it finishes on its own"));
        }
        if dir.join("stopped").exists() {
            return Err(format!("run '{run}' was ended from Delve's window; its pages stay, and this report wasn't recorded"));
        }
        if dir.join("exit").exists() {
            return Err(format!("run '{run}' has already finished"));
        }
        let report = report.trim();
        if report.is_empty() {
            return Err("the closing report is empty: give it on stdin, as a here-document".into());
        }
        let line = serde_json::json!({ "type": "result", "subtype": "success", "is_error": false, "result": report });
        let mut file = fs::OpenOptions::new().create(true).append(true).open(dir.join("log.jsonl")).map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut file, format!("{line}\n").as_bytes()).map_err(|e| e.to_string())?;
        fs::write(dir.join("exit"), "0\n").map_err(|e| e.to_string())?;
        self.poll();
        Ok(())
    }

    fn launch(&mut self, launch: Launch) -> Result<String, String> {
        launch.allowed()?;
        if self.running() >= AT_ONCE {
            return Err(format!("{AT_ONCE} agents are already running; wait for one, or stop one"));
        }
        let backend = launch.model.backend;
        let program = self.stand_in.clone().or_else(|| models::find(backend)).ok_or(match backend {
            models::Backend::Claude => "can't find Claude Code (the `claude` command)".to_string(),
            b => format!("can't find {} (the `{}` command)", b.label(), b.program()),
        })?;
        let started = now_secs();
        let (id, dir) = self.new_folder(started, &launch.meta(started))?;

        // `delve` is this program; agents call it by name.
        let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let path = std::env::join_paths(std::iter::once(exe_dir).chain(std::env::split_paths(&path))).map_err(|e| e.to_string())?;
        let mut command = Command::new("sh");
        command
            .args(launch.arguments(&program))
            .current_dir(&dir)
            .env("PATH", path)
            .envs(launch.env(&dir.join("written.log")))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Its own process group: closing Delve doesn't stop it, and Stop ends
        // claude and everything it started.
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let child = command.spawn().map_err(|e| format!("couldn't start the agent: {e}"))?;
        fs::write(dir.join("pid"), child.id().to_string()).map_err(|e| e.to_string())?;
        self.poll();
        Ok(id)
    }

    pub fn stop(&mut self, id: &str) {
        let dir = self.root.join(id);
        if let Some(pid) = live_pid(&dir) {
            let _ = fs::write(dir.join("stopped"), "");
            let _ = Command::new("kill").args(["-TERM", &format!("-{pid}")]).stdout(Stdio::null()).stderr(Stdio::null()).status();
        } else if outside_open(&dir) {
            // Delve can't reach an outside agent: the run ends here, its
            // slot is freed, and a later `delve run finish` is refused.
            let _ = fs::write(dir.join("stopped"), "");
            let _ = fs::write(dir.join("exit"), "143\n");
        }
        self.poll();
    }

    /// Hides a finished card. It stays in the run log.
    pub fn dismiss(&mut self, id: &str) {
        let _ = fs::write(self.root.join(id).join("dismissed"), "");
        if let Some(at) = self.cards.iter().position(|c| c.id == id) {
            let card = self.cards.remove(at);
            if card.state != State::Running && !self.closed.iter().any(|c| c.id == id) {
                self.closed.push(card);
            }
        }
    }

    /// Every finished run, closed ones too, newest first: the run log
    /// (Ctrl+H). Nothing ever drops out. Failed and stopped runs are in it.
    /// From what `poll` last read: no files are read here.
    pub fn history(&self) -> Vec<Card> {
        let mut runs: Vec<Card> = self.cards.iter().chain(&self.closed).filter(|c| c.state != State::Running).cloned().collect();
        runs.sort_by(|a, b| b.started.cmp(&a.started).then_with(|| b.id.cmp(&a.id)));
        runs
    }

    /// Reads what's new in every agent's folder into `cards` (running ones
    /// first, then newest first), and queues finished agents' files for
    /// `take_finished`.
    pub fn poll(&mut self) {
        let first = std::mem::replace(&mut self.first_poll, false);
        let mut writes = 0;
        let mut cards = Vec::new();
        let mut closed = Vec::new();
        let Ok(entries) = fs::read_dir(&self.root) else {
            self.cards.clear();
            self.closed.clear();
            return;
        };
        let mut dirs: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        for dir in dirs.into_iter().rev() {
            let Some(id) = dir.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
            let Some(meta) = fs::read_to_string(dir.join("request.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
            // Only agents working on this research folder.
            if meta.get("research").and_then(Value::as_str).map(PathBuf::from).is_some_and(|r| r != self.research) {
                continue;
            }
            // Read the ending before the log, so a log read after an exit
            // is complete (the reverse could miss the closing lines).
            let exit = fs::read_to_string(dir.join("exit")).ok().map(|e| e.trim().to_string());
            let stopped = dir.join("stopped").exists();
            let outside = dir.join(OUTSIDE).exists();
            let ended = fs::metadata(dir.join("exit")).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs());
            let running = exit.is_none() && alive(&dir);
            let (added, touched) = written(&dir);
            writes += fs::metadata(dir.join("written.log")).map(|m| m.len()).unwrap_or(0);
            if !running && !self.handed.contains(&id) && !dir.join("committed").exists() {
                self.handed.insert(id.clone());
                // At startup, one that finished in an earlier session may or
                // may not have been committed (a crash, or it ended while
                // Delve was closed): git says. Once it has been, it's marked
                // and never checked again.
                // An outside agent commits and pushes its own pages: the
                // window never takes them (it could race the agent's commit).
                if touched.is_empty() || outside || (first && committed(&self.research, &touched)) {
                    let _ = fs::write(dir.join("committed"), "");
                } else {
                    self.finished.push((id.clone(), touched.clone()));
                }
            }
            if let Ok(mut folders) = FOLDERS.lock() {
                folders.insert(id.clone(), dir.clone());
            }
            // A closed card is still read, for the run log: once, since
            // `progress` keeps how far each log has been read.
            let dismissed = dir.join("dismissed").exists();
            let first_look = !self.progress.contains_key(&id);
            let progress = self.progress.entry(id.clone()).or_default();
            let log = dir.join("log.jsonl");
            if first_look && exit.is_some() {
                // Finished before we looked: only its closing lines matter.
                let size = fs::metadata(&log).map(|m| m.len()).unwrap_or(0);
                if size > LOG_TAIL {
                    progress.read = size - LOG_TAIL;
                    read_log(&log, progress, true);
                    if progress.summary.is_none() && progress.failed.is_none() {
                        *progress = Progress::default();
                    }
                }
            }
            read_log(&log, progress, false);
            let mode = RunMode::from_meta(&meta);
            let state = if stopped && exit.as_deref() != Some("0") {
                State::Stopped
            } else if let Some(code) = exit {
                match (&progress.failed, code.as_str()) {
                    (_, "124" | "137") if progress.summary.is_none() => State::Failed(format!("stopped at the {}-minute limit; what it proposed stays", mode.limit() / 60)),
                    (None, "0") => State::Done,
                    (Some(why), _) => State::Failed(why.clone()),
                    (None, _) => State::Failed(fs::read_to_string(dir.join("err.log")).ok().and_then(|e| e.lines().rev().find(|l| !l.trim().is_empty()).map(str::to_string)).unwrap_or_else(|| format!("Claude Code exited with {code}"))),
                }
            } else if running {
                State::Running
            } else if dir.join(OUTSIDE).exists() {
                State::Failed(format!("it never ran `delve run finish` (open {} h at most); its pages stay", OUTSIDE_LIMIT / 3600))
            } else {
                State::Failed("it stopped without finishing (was the computer restarted?)".into())
            };
            // Ended (or died): its line. One with no exit and no pid hasn't
            // been started yet (a command-line start between request.json
            // and its pid): nothing spent, nothing written.
            // An outside run wasn't Delve's to pay for: no line.
            if !running && !outside && (ended.is_some() || dir.join("pid").exists()) {
                if let Some(problem) = cost_line(self.ledger.as_deref(), &dir, &id, &meta, ended, progress.usage) {
                    self.ledger_problem.get_or_insert(problem);
                }
            }
            let text = |key: &str| meta.get(key).and_then(Value::as_str).unwrap_or("").to_string();
            let list = if dismissed { &mut closed } else { &mut cards };
            list.push(Card {
                id,
                mode,
                model: meta.get("model").and_then(Value::as_str).map(str::to_string),
                request: text("request"),
                focus: text("focus"),
                started: meta.get("started").and_then(Value::as_u64).unwrap_or(0),
                ended,
                doing: match (outside, progress.doing.is_empty(), added.last()) {
                    (true, _, _) if !running => "Ran outside Delve".into(),
                    (true, _, Some(last)) => format!("Working outside Delve; last added {last}"),
                    (true, _, None) => "Working outside Delve".into(),
                    (false, true, _) => "Starting".into(),
                    (false, false, _) => progress.doing.clone(),
                },
                added,
                touched,
                summary: progress.summary.clone(),
                cost: progress.usage,
                state,
            });
        }
        // Running first, so a running agent is never hidden past the
        // three cards shown (stable: newest first within each).
        cards.sort_by_key(|c| c.state != State::Running);
        self.cards = cards;
        self.closed = closed;
        self.writes = writes;
    }
}

/// A finished run's one line in the cost ledger at `ledger`, once: the
/// `costed` marker in its folder says it's written, so a restart (or a run
/// that ended while Delve was closed) never writes it twice. Runs that
/// ended before the ledger began are left to the run-folder fallback. A run
/// with no closing `result` (stopped, or it died) still spent: its line has
/// no cost. Returns why the write failed, if it did.
fn cost_line(ledger: Option<&Path>, dir: &Path, id: &str, meta: &Value, ended: Option<u64>, usage: Option<crate::cost::Usage>) -> Option<String> {
    let ledger = ledger?;
    let marker = dir.join("costed");
    if marker.exists() {
        return None;
    }
    let log_time = || fs::metadata(dir.join("log.jsonl")).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs());
    let t = ended.or_else(log_time).unwrap_or_else(now_secs);
    if t < crate::cost::LEDGER_FROM {
        return None;
    }
    // Claimed first (create_new), so two windows, or a marker that can't
    // be written, never write the line twice.
    if let Err(e) = fs::OpenOptions::new().write(true).create_new(true).open(&marker) {
        return (e.kind() != std::io::ErrorKind::AlreadyExists).then(|| format!("can't mark {} as costed: {e}", dir.display()));
    }
    let model = meta.get("model").and_then(Value::as_str).unwrap_or("claude/?");
    let line = crate::cost::Line::delve(t, &crate::cost::what_of(meta), model, Some(id), usage.unwrap_or_default());
    if let Err(problem) = crate::cost::append(ledger, &line) {
        // Not written: try again next time.
        let _ = fs::remove_file(&marker);
        return Some(problem);
    }
    None
}

/// Reads what's new in a run's `log.jsonl` into `progress`, whole lines
/// only (the rest waits for next time). `tail`: `progress.read` is a guess
/// inside the file, so the part line it lands in is skipped.
fn read_log(log: &Path, progress: &mut Progress, tail: bool) {
    let Ok(mut file) = fs::File::open(log) else { return };
    if file.seek(SeekFrom::Start(progress.read)).is_err() {
        return;
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return;
    }
    let mut start = 0;
    if tail {
        let Some(newline) = bytes.iter().position(|b| *b == b'\n') else { return };
        start = newline + 1;
    }
    let Some(end) = bytes.iter().rposition(|b| *b == b'\n').filter(|e| *e >= start) else {
        progress.read += start as u64;
        return;
    };
    for line in String::from_utf8_lossy(&bytes[start..end]).lines() {
        progress.line(line);
    }
    progress.read += end as u64 + 1;
}

/// "2 min", "1 h 5 min".
pub fn elapsed(seconds: u64) -> String {
    let minutes = seconds / 60;
    match minutes {
        0 => format!("{seconds} s"),
        1..=59 => format!("{minutes} min"),
        _ => format!("{} h {} min", minutes / 60, minutes % 60),
    }
}

/// A run's duration for `delve runs`: "under 1 min", "17 min", "1 h 5 min".
pub fn took_words(seconds: u64) -> String {
    let minutes = seconds / 60;
    match minutes {
        0 => "under 1 min".into(),
        1..=59 => format!("{minutes} min"),
        _ => format!("{} h {} min", minutes / 60, minutes % 60),
    }
}

pub fn now() -> u64 {
    now_secs()
}

/// A markdown line as plain text for a card: no **, *, ` or leading "- ",
/// links (`[[Name]]`, a file's `![[name]]`) as their names.
pub fn plain(line: &str) -> String {
    let line = line.trim().trim_start_matches("- ").trim_start_matches("# ");
    line.replace("**", "").replace("![[", "").replace("[[", "").replace("]]", "").replace(['`', '*'], "")
}

#[cfg(test)]
mod tests;
