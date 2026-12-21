//! What one run changed, from the copies `delve` keeps in its folder: the
//! review of one file (`Review`), the run's `Record` (pages, labels,
//! links, files and how each stands now), and what its `written.log`
//! says it wrote. Moved out of `agents.rs`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use serde_json::Value;

use super::launch::alive;
use super::{now_secs, took_words, RunMode};
use crate::graph::{self, Label, LinkWords};
use crate::write::{self, Role};

/// An agent's change to one thought file, waiting for review.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Review {
    /// What was asked, by the latest agent to change it.
    pub request: String,
    /// How many agents changed it.
    pub agents: usize,
    /// The file before the first of them; None when an agent made it.
    pub before: Option<String>,
    /// What the last of them wrote.
    pub after: String,
    /// The file isn't what the last agent wrote any more: accepted, edited
    /// or put back since. Nothing to review or put back then.
    pub changed_since: bool,
}

/// Where one file a run wrote stands now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum FileNow {
    /// Just as the run left it.
    Stands,
    /// Changed since (kept, edited, synced, another agent): keep and put
    /// back leave it alone.
    Changed,
    /// As the run left it, but someone else also wrote it between the
    /// run's writes (`before/NAME.gap`): keep and put back leave it alone,
    /// since they can't tell those writes from the run's.
    During,
    /// Not there any more (archived, put back, deleted).
    Gone,
}

/// One file a run wrote: before its first write (None: the run made it),
/// after its last, and how it stands now.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RunFile {
    pub id: String,
    pub path: PathBuf,
    pub before: Option<String>,
    pub after: String,
    pub now: FileNow,
    /// Changed since only by keeping (the user's K, a confirm, accepting): Keep
    /// all may still keep what of it waits. Never so when someone else
    /// wrote it during the run.
    pub only_kept: bool,
}

/// A label a run set as an agent's (`agent: LABEL`): the page's own
/// (`other` None) or a link's, written in `page`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RunLabel {
    pub page: String,
    pub other: Option<String>,
    pub label: Label,
    /// Still the agent's, unconfirmed, in the file now.
    pub waiting: bool,
}

/// A link a run added, written in `page`: `other` is its `role` there.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RunLink {
    pub page: String,
    pub role: Role,
    pub other: String,
}

/// What one run changed, from its folder's copies (see `Agents::record`).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Record {
    pub run: String,
    pub mode: RunMode,
    /// The model that ran it, as `ModelId::name()` (None: an older run).
    pub model: Option<String>,
    /// What the card says was asked.
    pub request: String,
    pub focus: String,
    pub focus_title: String,
    /// When the run started (seconds since 1970, from `request.json`; 0 if absent).
    pub started: u64,
    /// When the run ended (seconds since 1970, from the `exit` file's modified time).
    pub ended: Option<u64>,
    /// Still running: keep and put back wait for it to end.
    pub running: bool,
    /// Pages it made, in order.
    pub pages: Vec<String>,
    /// Pages that were there before that it changed (a link, a label).
    pub changed: Vec<String>,
    pub labels: Vec<RunLabel>,
    pub links: Vec<RunLink>,
    pub files: Vec<RunFile>,
}

impl Record {
    /// How many of its labels still wait for the user.
    pub fn waiting(&self) -> usize {
        self.labels.iter().filter(|l| l.waiting).count()
    }

    /// "This Expand added 4 pages, 3 labels waiting" (and "changed 1
    /// other page", "2 changed since" when so).
    pub fn summary(&self) -> String {
        let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let who = match self.mode {
            RunMode::Free => "This agent".to_string(),
            RunMode::Expand | RunMode::Ask { .. } | RunMode::Garden | RunMode::Hunt => format!("This {}", self.mode.name()),
        };
        let mut parts = vec![if self.pages.is_empty() { "added no pages".to_string() } else { format!("added {}", plural(self.pages.len(), "page")) }];
        if !self.changed.is_empty() {
            parts.push(format!("changed {} already there", plural(self.changed.len(), "page")));
        }
        parts.push(if self.waiting() == 1 { "1 label waiting".into() } else { format!("{} labels waiting", self.waiting()) });
        let since = self.files.iter().filter(|f| matches!(f.now, FileNow::Changed | FileNow::Gone)).count();
        if since > 0 {
            parts.push(format!("{since} changed since"));
        }
        let during = self.files.iter().filter(|f| f.now == FileNow::During).count();
        if during > 0 {
            parts.push(format!("{during} also written by someone else during the run"));
        }
        if self.running {
            parts.push("still running".into());
        }
        format!("{who} {}", parts.join(", "))
    }

    /// How long the run took ("under 1 min", "17 min", "1 h 5 min"), or how
    /// long it has run so far ("running 4 min") against `clock::wall()`.
    /// None when it has no start time, or has neither ended nor is running.
    pub fn took(&self) -> Option<String> {
        if self.started == 0 {
            return None;
        }
        if self.running {
            Some(format!("running {}", took_words(now_secs().saturating_sub(self.started))))
        } else {
            self.ended.map(|ended| took_words(ended.saturating_sub(self.started)))
        }
    }
}

/// A page's own label as written (`agent: DISPUTED` → (Disputed, true)).
fn own_label(text: &str) -> Option<(Label, bool)> {
    let (fields, _) = write::fields(text)?;
    let value = fields.iter().find(|(k, _)| k == "label").and_then(|(_, v)| v.first().cloned())?;
    graph::parse_label(&value).filter(|(l, _)| *l != Label::None)
}

/// A page's link lines, read: (what the other page is to it, the words).
fn link_lines(text: &str) -> Vec<(Role, LinkWords)> {
    let Some((fields, _)) = write::fields(text) else { return Vec::new() };
    let mut out = Vec::new();
    for (key, role) in [("parents", Role::Parent), ("children", Role::Child), ("jumps", Role::Jump)] {
        for (_, items) in fields.iter().filter(|(k, _)| k == key) {
            out.extend(items.iter().filter_map(|i| graph::parse_link(i).ok()).map(|w| (role, w)));
        }
    }
    out
}

/// The links in each page a run wrote, from the copies `delve` kept for
/// it (`keep_copies`): (page id, the other pages it linked before the run
/// first touched it (None: the run made it), and when the run last wrote
/// it). For the debrief's Connects line (`debrief::RunLinks`).
pub fn link_copies(dir: &Path) -> Vec<(String, Option<Vec<String>>, Vec<String>)> {
    let ids = |text: &str| link_lines(text).into_iter().map(|(_, w)| w.id).collect::<Vec<String>>();
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir.join("after")) else { return out };
    let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".md")).collect();
    names.sort();
    for name in names {
        let Ok(after) = fs::read_to_string(dir.join("after").join(&name)) else { continue };
        let before = match fs::read_to_string(dir.join("before").join(&name)) {
            Ok(text) => Some(ids(&text)),
            Err(_) if dir.join("before").join(format!("{name}.new")).exists() => None,
            // No first copy: what it was is unknown, so nothing counts as the run's.
            Err(_) => Some(ids(&after)),
        };
        out.push((name.trim_end_matches(".md").to_string(), before, ids(&after)));
    }
    out
}

/// A run's record, from its folder: `request.json`, `written.log` and the
/// `before/` and `after/` copies `delve` keeps for it. What it set is the
/// difference between each file's first `before` and last `after`.
pub fn record(dir: &Path, research: &Path) -> Result<Record, String> {
    let meta = fs::read_to_string(dir.join("request.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).ok_or(format!("{} has no request.json", dir.display()))?;
    let text = |key: &str| meta.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let started = meta.get("started").and_then(Value::as_u64).unwrap_or(0);
    let ended = fs::metadata(dir.join("exit")).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs());
    let running = !dir.join("exit").exists() && alive(dir);
    let (_, paths) = written(dir);
    let mut record = Record {
        run: dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        mode: RunMode::from_meta(&meta),
        model: meta.get("model").and_then(Value::as_str).map(str::to_string),
        request: text("request"),
        focus: text("focus"),
        focus_title: text("focus_title"),
        started,
        ended,
        running,
        pages: Vec::new(),
        changed: Vec::new(),
        labels: Vec::new(),
        links: Vec::new(),
        files: Vec::new(),
    };
    // Each file once, in the order it was first written.
    let mut names: Vec<(String, PathBuf)> = Vec::new();
    for path in paths {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        // Pages only: the trash list (`files-gone.txt`, which an agent's
        // `delve files add` can change) is committed with them, not reviewed.
        if !name.ends_with(".md") {
            continue;
        }
        if !names.iter().any(|(n, _)| *n == name) {
            names.push((name, path));
        }
    }
    for (name, path) in names {
        let Ok(after) = fs::read_to_string(dir.join("after").join(&name)) else { continue };
        let before = match fs::read_to_string(dir.join("before").join(&name)) {
            Ok(text) => Some(text),
            Err(_) if dir.join("before").join(format!("{name}.new")).exists() => None,
            Err(_) => continue,
        };
        let path = if path.is_absolute() { path } else { graph::pages_dir(research).join(&name) };
        let id = name.trim_end_matches(".md").to_string();
        let now_text = fs::read_to_string(&path).ok();
        // A gap (someone else wrote it during the run) counts as changed:
        // keep and put back can't tell its writes from the run's.
        let gap = dir.join("before").join(format!("{name}.gap")).exists();
        let now = match &now_text {
            None => FileNow::Gone,
            Some(t) if *t == after && gap => FileNow::During,
            Some(t) if *t == after => FileNow::Stands,
            Some(_) => FileNow::Changed,
        };
        // Labels: an agent's label in `after` that wasn't the same in `before`.
        let was = before.as_deref().and_then(own_label);
        if let Some((label, true)) = own_label(&after).filter(|l| Some(*l) != was) {
            let waiting = now_text.as_deref().and_then(own_label) == Some((label, true));
            record.labels.push(RunLabel { page: id.clone(), other: None, label, waiting });
        }
        let old = before.as_deref().map(link_lines).unwrap_or_default();
        let current = now_text.as_deref().map(link_lines).unwrap_or_default();
        for (role, words) in link_lines(&after) {
            let earlier = old.iter().find(|(r, w)| *r == role && w.id == words.id);
            if earlier.is_none() {
                record.links.push(RunLink { page: id.clone(), role, other: words.id.clone() });
            }
            let set = words.by_agent && earlier.is_none_or(|(_, w)| (w.label, w.by_agent) != (words.label, true));
            if set {
                let waiting = current.iter().any(|(r, w)| *r == role && w.id == words.id && w.by_agent && w.label == words.label);
                record.labels.push(RunLabel { page: id.clone(), other: Some(words.id.clone()), label: words.label, waiting });
            }
        }
        if before.is_none() {
            record.pages.push(id.clone());
        } else if before.as_deref() != Some(after.as_str()) {
            record.changed.push(id.clone());
        }
        let only_kept = now == FileNow::Changed && !gap && now_text.as_deref().is_some_and(|t| write::only_kept_since(&after, t));
        record.files.push(RunFile { id, path, before, after, now, only_kept });
    }
    Ok(record)
}

/// True when git says none of `paths` has uncommitted changes. False when
/// it can't tell (no repo, no git): those agents are handed over again,
/// which is harmless.
pub(super) fn committed(research: &Path, paths: &[PathBuf]) -> bool {
    let out = Command::new("git").arg("-C").arg(research).args(["status", "--porcelain", "-z", "--"]).args(paths).stdin(Stdio::null()).stderr(Stdio::null()).output();
    out.is_ok_and(|o| o.status.success() && o.stdout.is_empty())
}

/// What `delve` said it wrote, from the agent's `written.log`: added ids and
/// written files, each once, in order.
pub(super) fn written(dir: &Path) -> (Vec<String>, Vec<PathBuf>) {
    written_log(&dir.join("written.log"))
}

/// `written`, from the log file itself (`$DELVE_AGENT_LOG`).
pub fn written_log(log: &Path) -> (Vec<String>, Vec<PathBuf>) {
    let (mut added, mut paths) = (Vec::new(), Vec::new());
    for line in fs::read_to_string(log).unwrap_or_default().lines() {
        match line.split_once('\t') {
            Some(("added", id)) if !added.iter().any(|a| a == id) => added.push(id.to_string()),
            Some(("wrote", path)) if !paths.iter().any(|p: &PathBuf| p.as_os_str() == path) => paths.push(PathBuf::from(path)),
            _ => {}
        }
    }
    (added, paths)
}
