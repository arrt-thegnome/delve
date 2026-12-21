//! Keeps the window's changes in step with the other machines.
//!
//! A library can be its own git repo synced with any configured remote; the
//! repo's top is the library folder itself, and its pages are in `pages/`
//! (git finds the top either way). While the window is open, Delve commits the
//! pages it changed (and any an agent wrote) a minute after the
//! last change, then pulls and pushes; it also pulls every three minutes,
//! and once more when it closes. It commits only the files it wrote, never
//! anyone else's work in progress, and when a pull would touch a file that
//! is changed here and not committed, or the two machines changed the same
//! lines, it stops and says so instead of choosing a side.
//!
//! Git runs on its own thread, so a slow network never stalls the window.
//! Outside a git repo with an upstream (a scratch copy, the tests), sync is
//! off. `DELVE_SYNC=off` turns it off too.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long after the last change Delve commits it.
pub const QUIET: Duration = Duration::from_secs(60);
/// How often it pulls while open.
pub const PULL_EVERY: Duration = Duration::from_secs(180);

/// Runs git in `repo`. Never asks for a password: a key that needs one
/// fails fast instead of hanging.
fn git<I, S>(repo: &Path, args: I) -> Result<String, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        // A link that stalls after connecting gives up too, in about 25 s.
        .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=5 -o ServerAliveCountMax=3")
        .env("GIT_EDITOR", "true")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git didn't run: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let error = String::from_utf8_lossy(&out.stderr);
    let lines = || error.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("hint:"));
    // A clash says so on a line of its own; keep that one.
    let line = lines().find(|l| l.starts_with("CONFLICT")).or_else(|| lines().next()).unwrap_or("git failed");
    Err(line.trim_start_matches("fatal: ").trim_start_matches("error: ").to_string())
}

/// When each page in `dir`'s `pages/` was added, from git (`git log
/// --diff-filter=A`), for pages added since `since`: (page id, commit
/// time). None when `dir` isn't in a git repo. Reads only; works without
/// an upstream (a scratch clone). For `health`'s growth.
pub fn pages_added(dir: &Path, since: std::time::SystemTime) -> Option<Vec<(String, std::time::SystemTime)>> {
    let secs = since.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let out = git(dir, ["log", "--diff-filter=A", &format!("--since=@{secs}"), "--format=@%ct", "--name-only", "--relative", "--", "pages"]).ok()?;
    let mut when = None;
    let mut list = Vec::new();
    for line in out.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(secs) = line.strip_prefix('@').and_then(|s| s.parse::<u64>().ok()) {
            when = Some(std::time::UNIX_EPOCH + Duration::from_secs(secs));
        } else if let (Some(at), Some(id)) = (when, line.strip_prefix("pages/").and_then(|n| n.strip_suffix(".md"))) {
            if !id.contains('/') {
                list.push((id.to_string(), at));
            }
        }
    }
    Some(list)
}

fn count(repo: &Path, range: &str) -> Result<usize, String> {
    git(repo, ["rev-list", "--count", range])?.trim().parse().map_err(|_| "git gave a bad count".to_string())
}

/// Files with changes not yet committed (staged or not, and new files),
/// relative to the repo. Both names of a rename.
fn changed(repo: &Path, only: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut args: Vec<&OsStr> = ["status", "--porcelain=v1", "-z", "--untracked-files=all", "--"].iter().map(OsStr::new).collect();
    args.extend(only.iter().map(|p| p.as_os_str()));
    let out = git(repo, args)?;
    let mut names = Vec::new();
    let mut parts = out.split('\0').filter(|p| !p.is_empty());
    while let Some(entry) = parts.next() {
        if entry.len() < 4 {
            continue;
        }
        let (code, name) = entry.split_at(3);
        names.push(name.to_string());
        if code.contains('R') || code.contains('C') {
            if let Some(old) = parts.next() {
                names.push(old.to_string());
            }
        }
    }
    Ok(names)
}

/// One run: commit these files (if any), pull, push.
#[derive(Debug, Clone)]
pub struct Job {
    pub repo: PathBuf,
    pub paths: Vec<PathBuf>,
    pub message: String,
    /// Sends a file the trash list names to the trash (a test's fake).
    pub trash: fn(&Path) -> Result<(), String>,
    /// Where the run is (`GIT` or `FILES`), for closing's words.
    pub stage: Arc<AtomicU8>,
}

/// The run is at its git part (`Job::stage`).
pub const GIT: u8 = 0;
/// The run is copying `files/` (rsync), its commit already made.
pub const FILES: u8 = 1;

impl Job {
    /// A run that trashes with the system trash.
    pub fn new(repo: PathBuf, paths: Vec<PathBuf>, message: String) -> Self {
        Job { repo, paths, message, trash: crate::files::to_trash, stage: Arc::new(AtomicU8::new(GIT)) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
pub struct Outcome {
    /// A commit was made.
    pub committed: bool,
    /// Commits came in from the other machine.
    pub pulled: bool,
    /// What went wrong; the run stopped there.
    pub problem: Option<String>,
    /// Files whose commit failed, to try again.
    pub left: Vec<PathBuf>,
    /// Why `files/` doesn't sync, when it can't (`files_sync`): said once.
    /// Left out of the JSON when there's nothing to say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<String>,
    /// Copies this machine still had of names on the trash list, sent to
    /// the trash after the pull. Left out of the JSON when none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub trashed: Vec<String>,
}

/// Mirrors `files/` one way after the git part (`files_sync::mirror`): a
/// reason files don't sync goes in `out.files`; a failure is a problem,
/// unless git already had one. The job's stage says files are copying
/// meanwhile.
fn mirror_files(job: &Job, way: crate::files_sync::Way, out: &mut Outcome) {
    job.stage.store(FILES, Ordering::SeqCst);
    let mirrored = crate::files_sync::mirror(&job.repo, way);
    job.stage.store(GIT, Ordering::SeqCst);
    match mirrored {
        Ok(note) => out.files = out.files.take().or(note),
        Err(e) => {
            out.problem.get_or_insert(e);
        }
    }
}

/// Pull first, then commit, then push: committing after the pull means the
/// two machines rarely end up with commits on both sides.
pub fn run(job: &Job) -> Outcome {
    let mut out = Outcome::default();
    let repo = job.repo.as_path();
    let fetched = git(repo, ["fetch", "-q"]).map_err(|e| {
        let why = if e.contains("Permission denied") { "the ssh key is locked: run ssh-add".to_string() } else { e };
        format!("Couldn't reach the remote ({why}). Changes are saved here and will sync later")
    });
    // Pull before committing when it's a fast-forward and the other machine
    // didn't change a file about to be committed. Otherwise commit first,
    // so the pull meets two sets of commits (and a real clash shows as one).
    let mine = changed(repo, &job.paths).unwrap_or_default();
    let first = fetched.is_ok() && count(repo, "@{u}..HEAD").is_ok_and(|ahead| ahead == 0) && incoming(repo).is_ok_and(|names| !mine.iter().any(|m| names.contains(m)));
    let pulled = if first { Some(pull(repo)) } else { None };
    if !job.paths.is_empty() {
        match commit(repo, &job.paths, &job.message) {
            Ok(made) => out.committed = made,
            Err(e) => {
                out.problem = Some(format!("Couldn't commit to git: {e}. Delve will try again"));
                out.left = job.paths.clone();
                return out;
            }
        }
    }
    let pulled = match (fetched, pulled) {
        (Err(e), _) => Err(e),
        (Ok(_), Some(result)) => result,
        (Ok(_), None) => pull(repo),
    };
    match pulled {
        Ok(pulled) => out.pulled = pulled,
        Err(e) => {
            out.problem = Some(e);
            return out;
        }
    }
    // What the trash list (just pulled) names leaves this machine's files/,
    // then `files/`, which git ignores, comes in once the pages have.
    // A failure is said at the end: it never holds up the rest.
    let untrashed = match crate::files_sync::in_use(repo).then(|| crate::files_sync::trash_gone_here(repo, &job.trash)) {
        Some(Ok((sent, kept))) => {
            out.trashed = sent;
            if !kept.is_empty() {
                // Said once, like why files don't sync.
                out.files = Some(format!("kept {}: on the trash list, but a page here uses it (delve files add takes it off the list)", kept.join(", ")));
            }
            None
        }
        Some(Err(e)) => Some(e),
        None => None,
    };
    mirror_files(job, crate::files_sync::Way::Pull, &mut out);
    match count(repo, "@{u}..HEAD") {
        Ok(0) => {}
        Ok(_) => {
            if let Err(e) = git(repo, ["push", "-q"]) {
                out.problem = Some(format!("Couldn't push ({e}). Changes are saved here and will sync later"));
                return out;
            }
        }
        Err(e) => {
            out.problem = Some(format!("Couldn't check git ({e})"));
            return out;
        }
    }
    // And goes out once they have (or when nothing needed pushing).
    if out.problem.is_none() {
        mirror_files(job, crate::files_sync::Way::Push, &mut out);
    }
    if let Some(e) = untrashed {
        out.problem.get_or_insert(e);
    }
    out
}

/// Commits just these files, as they are now. False when none had changed
/// (an undo back to what git already has).
fn commit(repo: &Path, paths: &[PathBuf], message: &str) -> Result<bool, String> {
    let names = changed(repo, paths)?;
    if names.is_empty() {
        return Ok(false);
    }
    let mut add: Vec<&str> = vec!["add", "-A", "--"];
    add.extend(names.iter().map(String::as_str));
    git(repo, add)?;
    let mut commit: Vec<&str> = vec!["commit", "-q", "-m", message, "--"];
    commit.extend(names.iter().map(String::as_str));
    git(repo, commit)?;
    Ok(true)
}

/// Brings in the other machine's commits. Refuses, touching nothing, when
/// one would land on a file changed here and not committed, or when the two
/// sides' commits clash.
fn pull(repo: &Path) -> Result<bool, String> {
    let behind = count(repo, "HEAD..@{u}").map_err(|e| format!("Couldn't check git ({e})"))?;
    if behind == 0 {
        return Ok(false);
    }
    let incoming = incoming(repo).map_err(|e| format!("Couldn't check git ({e})"))?;
    let dirty = changed(repo, &[]).map_err(|e| format!("Couldn't check git ({e})"))?;
    if let Some(clash) = dirty.iter().find(|name| incoming.contains(*name)) {
        return Err(format!("Didn't pull: {clash} has changes here that aren't committed, and the other machine changed it too. Commit it, and Delve will pull"));
    }
    let ahead = count(repo, "@{u}..HEAD").map_err(|e| format!("Couldn't check git ({e})"))?;
    if ahead == 0 {
        // Fast-forward: leaves uncommitted work on other files as it is.
        git(repo, ["merge", "--ff-only", "-q", "@{u}"]).map_err(|e| format!("Didn't pull ({e}). Delve will try again"))?;
        return Ok(true);
    }
    // Both sides have new commits: replay ours on top. Never stash anyone's
    // work in progress to do it; wait until the tree is clean.
    if !dirty.is_empty() {
        return Err("Didn't pull yet: both machines have new commits, and other work here isn't committed. Delve will try again once it is".into());
    }
    if rebasing(repo) {
        return Err("Didn't pull: a git rebase is already in progress in this repo".into());
    }
    if let Err(e) = git(repo, ["rebase", "-q", "@{u}"]) {
        // Only undo a rebase this run started.
        if rebasing(repo) {
            let _ = git(repo, ["rebase", "--abort"]);
        }
        if e.starts_with("CONFLICT") || e.contains("could not apply") {
            return Err(format!("Didn't pull: this machine and the other changed the same lines ({e}). Nothing was lost; run git pull to merge them"));
        }
        return Err(format!("Didn't pull ({e}). Delve will try again"));
    }
    Ok(true)
}

/// Files the other machine's new commits change. -z: raw names, the same
/// form `changed` gives (no quoting of "café").
fn incoming(repo: &Path) -> Result<BTreeSet<String>, String> {
    Ok(git(repo, ["diff", "--name-only", "-z", "HEAD...@{u}"])?.split('\0').filter(|n| !n.is_empty()).map(str::to_string).collect())
}

/// True while a rebase is stopped part way.
fn rebasing(repo: &Path) -> bool {
    ["rebase-merge", "rebase-apply"].iter().any(|dir| git(repo, ["rev-parse", "--git-path", dir]).is_ok_and(|p| repo.join(p.trim()).exists()))
}

/// The repo holding `dir`, if it has somewhere to sync with.
pub fn repo_of(dir: &Path) -> Option<PathBuf> {
    if std::env::var("DELVE_SYNC").is_ok_and(|v| v == "off" || v == "0") {
        return None;
    }
    let root = git(dir, ["rev-parse", "--show-toplevel"]).ok()?;
    let root = PathBuf::from(root.trim());
    git(&root, ["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]).ok()?;
    Some(root)
}

/// When to run, and the run in progress.
pub struct Sync {
    repo: Option<PathBuf>,
    pending: Vec<PathBuf>,
    whats: Vec<String>,
    due: Option<Instant>,
    next_pull: Instant,
    running: Option<Receiver<Outcome>>,
    /// Running a commit, so a failure can put them back.
    sending: (Vec<PathBuf>, Vec<String>),
    last_problem: Option<String>,
    /// Why files don't sync, once Just changed showed it: not said again.
    files_said: Option<String>,
    /// The running job's stage (`GIT`, `FILES`), for closing's words.
    stage: Arc<AtomicU8>,
    /// How long closing waits for a run in progress.
    flush_wait: Duration,
}

impl Sync {
    pub fn new(dir: &Path, now: Instant) -> Self {
        Sync { repo: repo_of(dir), ..Sync::off(now) }
    }

    /// No folder to sync (the welcome screen, before a library opens).
    pub fn off(now: Instant) -> Self {
        Sync {
            repo: None,
            pending: Vec::new(),
            whats: Vec::new(),
            due: None,
            next_pull: now,
            running: None,
            sending: (Vec::new(), Vec::new()),
            last_problem: None,
            files_said: None,
            stage: Arc::new(AtomicU8::new(GIT)),
            flush_wait: Duration::from_secs(60),
        }
    }

    pub fn on(&self) -> bool {
        self.repo.is_some()
    }

    /// A change was written: commit it once things are quiet.
    pub fn note(&mut self, paths: Vec<PathBuf>, what: String, now: Instant) {
        if !self.on() {
            return;
        }
        for path in paths {
            if !self.pending.contains(&path) {
                self.pending.push(path);
            }
        }
        self.whats.push(what);
        self.due = Some(now + QUIET);
    }

    /// Changes waiting for their commit (the window's sync pad shows it).
    pub fn waiting(&self) -> usize {
        self.whats.len()
    }

    /// A commit or push is running now.
    pub fn sending(&self) -> bool {
        self.running.is_some()
    }

    /// Starts a run when one is due, and collects one that finished.
    /// Returns a footer message and whether it's a problem.
    pub fn tick(&mut self, now: Instant) -> Option<(String, bool)> {
        if let Some(running) = &self.running {
            return match running.try_recv() {
                Ok(outcome) => {
                    self.running = None;
                    self.finish(outcome, now)
                }
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    self.running = None;
                    self.requeue(now);
                    Some(("Sync stopped unexpectedly; Delve will try again".into(), true))
                }
            };
        }
        let repo = self.repo.clone()?;
        let commit_due = self.due.is_some_and(|due| now >= due);
        if !commit_due && now < self.next_pull {
            return None;
        }
        let job = self.take(repo);
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(run(&job));
        });
        self.running = Some(receive);
        self.next_pull = now + PULL_EVERY;
        None
    }

    fn take(&mut self, repo: PathBuf) -> Job {
        self.due = None;
        let paths = std::mem::take(&mut self.pending);
        let whats = std::mem::take(&mut self.whats);
        let job = Job::new(repo, paths.clone(), message(&whats));
        self.stage = job.stage.clone();
        self.sending = (paths, whats);
        job
    }

    fn requeue(&mut self, now: Instant) {
        let (paths, whats) = std::mem::take(&mut self.sending);
        if whats.is_empty() {
            return;
        }
        let mut all = paths;
        all.extend(std::mem::take(&mut self.pending));
        all.dedup();
        self.pending = all;
        let mut kept = whats;
        kept.extend(std::mem::take(&mut self.whats));
        self.whats = kept;
        self.due = Some(now + QUIET);
    }

    fn finish(&mut self, outcome: Outcome, now: Instant) -> Option<(String, bool)> {
        if outcome.left.is_empty() {
            self.sending = (Vec::new(), Vec::new());
        } else {
            self.requeue(now);
        }
        // Why files don't sync, said the first time it really shows (a
        // problem takes its place until then).
        let files = outcome.files.filter(|why| self.files_said.as_ref() != Some(why));
        // Copies trashed because another machine took them out.
        let trashed = match outcome.trashed.as_slice() {
            [] => None,
            [one] => Some(format!("trashed {one}, which another machine took out")),
            many => Some(format!("trashed {} files another machine took out", many.len())),
        };
        match outcome.problem {
            Some(problem) => {
                // Say it once, not every three minutes, unless something
                // was trashed this time: that's said with it.
                if self.last_problem.as_ref() == Some(&problem) && trashed.is_none() {
                    return None;
                }
                self.last_problem = Some(problem.clone());
                Some((trashed.map_or(problem.clone(), |t| format!("{problem} ({t})")), true))
            }
            None => {
                let was_stuck = self.last_problem.take().is_some();
                if let Some(why) = &files {
                    self.files_said = Some(why.clone());
                }
                let files = match (files, trashed) {
                    (Some(why), Some(t)) => Some(format!("{t}; {why}")),
                    (why, t) => why.or(t),
                };
                match (outcome.committed || was_stuck, files) {
                    (true, Some(why)) => Some((format!("Synced ({why})"), false)),
                    (true, None) => Some(("Synced".into(), false)),
                    (false, Some(why)) => Some((upper_first(&why), false)),
                    (false, None) => None,
                }
            }
        }
    }

    /// On closing: waits for a run in progress, then commits, pulls and
    /// pushes whatever is left. The window is already gone.
    pub fn flush(&mut self) -> Option<String> {
        let mut earlier = None;
        if let Some(running) = self.running.take() {
            match running.recv_timeout(self.flush_wait) {
                Ok(outcome) if !outcome.left.is_empty() => self.requeue(Instant::now()),
                Ok(outcome) => {
                    self.sending = (Vec::new(), Vec::new());
                    earlier = outcome.problem;
                }
                Err(_) if self.stage.load(Ordering::SeqCst) == FILES => {
                    // Git had finished (its commit is made); rsync was
                    // still copying. Starting another run would trip over it.
                    self.sending = (Vec::new(), Vec::new());
                    if !self.whats.is_empty() {
                        return self.left_behind("files/ was still copying", "not committed");
                    }
                    return Some(closing("files/ was still copying with rsync; the pages are committed here, and the next sync (Delve or a Claude session) finishes the files"));
                }
                Err(_) => {
                    // Still stuck: starting another run would trip over it.
                    // Its git may yet finish, so "may".
                    self.requeue(Instant::now());
                    return self.left_behind("git didn't finish", "may not be committed");
                }
            }
        }
        let repo = self.repo.clone()?;
        if self.whats.is_empty() {
            return earlier.map(|p| closing(&p));
        }
        let job = self.take(repo);
        let outcome = run(&job);
        if !outcome.left.is_empty() {
            self.requeue(Instant::now());
            return self.left_behind(outcome.problem.as_deref().unwrap_or("the commit failed"), "not committed");
        }
        // Committed; anything not pushed goes out with the next sync.
        outcome.problem.map(|p| closing(&p))
    }

    /// Closing with changes not committed: say which, since nothing will
    /// retry them.
    fn left_behind(&self, why: &str, state: &str) -> Option<String> {
        let names: Vec<String> = self.pending.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
        Some(format!("Closed with changes {state} ({why}): {}. Commit them, or a Claude session will", names.join(", ")))
    }
}

/// A problem said after the window closed: Delve won't be the one to retry.
fn closing(problem: &str) -> String {
    let later = "the next sync (Delve or a Claude session) will finish it";
    let text = ["Delve will try again once it is", "Delve will try again", "will sync later"].iter().fold(problem.to_string(), |text, from| text.replace(from, later));
    format!("On closing: {text}")
}

/// "files don't sync …" as a line of its own: "Files don't sync …".
fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// "Delve: Added Frank Fremont-Smith; Unlinked …", kept short.
fn message(whats: &[String]) -> String {
    let mut text = String::from("Delve: ");
    for (i, what) in whats.iter().enumerate() {
        let next = if i == 0 { what.clone() } else { format!("; {what}") };
        if text.chars().count() + next.chars().count() > 72 && i > 0 {
            text.push_str(&format!(" (+{} more)", whats.len() - i));
            break;
        }
        text.push_str(&next);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sh(dir: &Path, args: &[&str]) {
        let out = Command::new("git").arg("-C").arg(dir).args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    /// A bare remote hub and two clones of it, "desk" and "laptop".
    fn machines(name: &str) -> (crate::testdir::TestDir, PathBuf, PathBuf) {
        let root = crate::testdir::TestDir::new(&format!("sync-{name}"));
        let hub = root.join("hub.git");
        sh(&root, &["init", "-q", "--bare", "-b", "main", hub.to_str().unwrap()]);
        let desk = root.join("desk");
        sh(&root, &["clone", "-q", hub.to_str().unwrap(), desk.to_str().unwrap()]);
        for (k, v) in [("user.name", "Test"), ("user.email", "test@example.com")] {
            sh(&desk, &["config", k, v]);
        }
        fs::create_dir_all(desk.join("research/thoughts")).unwrap();
        fs::write(desk.join("research/thoughts/a.md"), "---\ntitle: A\n---\n").unwrap();
        fs::write(desk.join("notes.md"), "one\n").unwrap();
        sh(&desk, &["add", "-A"]);
        sh(&desk, &["commit", "-q", "-m", "start"]);
        sh(&desk, &["push", "-q", "-u", "origin", "main"]);
        let laptop = root.join("laptop");
        sh(&root, &["clone", "-q", hub.to_str().unwrap(), laptop.to_str().unwrap()]);
        for (k, v) in [("user.name", "Test"), ("user.email", "test@example.com")] {
            sh(&laptop, &["config", k, v]);
        }
        (root, desk, laptop)
    }

    /// A job whose trash is a fake (`fake_trash`): no test reaches the
    /// system trash.
    fn job(repo: &Path, paths: &[&str], message: &str) -> Job {
        Job { trash: fake_trash, ..Job::new(repo.to_path_buf(), paths.iter().map(|p| repo.join(p)).collect(), message.into()) }
    }

    /// Moves `LIB/files/NAME` to `trashed-LIB/NAME` beside the library.
    fn fake_trash(path: &Path) -> Result<(), String> {
        let lib = path.parent().and_then(Path::parent).ok_or("no library")?;
        let bin = lib.with_file_name(format!("trashed-{}", lib.file_name().unwrap_or_default().to_string_lossy()));
        fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
        fs::rename(path, bin.join(path.file_name().ok_or("no name")?)).map_err(|e| e.to_string())
    }

    fn log(repo: &Path) -> String {
        git(repo, ["log", "--format=%s"]).unwrap()
    }

    #[test]
    fn changes_reach_the_other_machine() {
        let (root, desk, laptop) = machines("reach");
        assert_eq!(repo_of(&desk.join("research")), Some(desk.clone()));
        fs::write(desk.join("research/thoughts/b.md"), "---\ntitle: B\n---\n").unwrap();
        fs::write(desk.join("research/thoughts/a.md"), "---\ntitle: A\nchildren:\n  - b\n---\n").unwrap();
        let out = run(&job(&desk, &["research/thoughts/a.md", "research/thoughts/b.md"], "Delve: Added B"));
        assert!(out.committed && out.problem.is_none(), "{out:?}");
        let out = run(&job(&laptop, &[], ""));
        assert!(out.pulled && out.problem.is_none(), "{out:?}");
        assert!(laptop.join("research/thoughts/b.md").exists());
        assert!(log(&laptop).starts_with("Delve: Added B"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn other_work_in_progress_is_left_alone() {
        let (root, desk, laptop) = machines("others");
        // Someone else's edit here, not Delve's: never committed by Delve.
        fs::write(desk.join("notes.md"), "one\ntwo, half done\n").unwrap();
        fs::write(desk.join("research/thoughts/a.md"), "---\ntitle: A2\n---\n").unwrap();
        let out = run(&job(&desk, &["research/thoughts/a.md"], "Delve: Renamed A"));
        assert!(out.committed && out.problem.is_none(), "{out:?}");
        assert_eq!(changed(&desk, &[]).unwrap(), vec!["notes.md".to_string()]);
        // The other machine changes something else; the pull goes around the
        // edit in progress and keeps it.
        fs::write(laptop.join("research/thoughts/c.md"), "---\ntitle: C\n---\n").unwrap();
        assert!(run(&job(&laptop, &["research/thoughts/c.md"], "Delve: Added C")).problem.is_none());
        fs::write(desk.join("research/thoughts/a.md"), "---\ntitle: A3\n---\n").unwrap();
        let out = run(&job(&desk, &["research/thoughts/a.md"], "Delve: Renamed A again"));
        assert!(out.pulled && out.problem.is_none(), "{out:?}");
        assert_eq!(fs::read_to_string(desk.join("notes.md")).unwrap(), "one\ntwo, half done\n");
        assert!(desk.join("research/thoughts/c.md").exists());
        assert!(run(&job(&laptop, &[], "")).pulled);
        assert_eq!(fs::read_to_string(laptop.join("research/thoughts/a.md")).unwrap(), "---\ntitle: A3\n---\n");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn clashes_stop_and_lose_nothing() {
        let (root, desk, laptop) = machines("clash");
        // Both machines rename A before syncing.
        fs::write(laptop.join("research/thoughts/a.md"), "---\ntitle: Laptop\n---\n").unwrap();
        assert!(run(&job(&laptop, &["research/thoughts/a.md"], "Delve: laptop")).problem.is_none());
        fs::write(desk.join("research/thoughts/a.md"), "---\ntitle: Desk\n---\n").unwrap();
        let out = run(&job(&desk, &["research/thoughts/a.md"], "Delve: desk"));
        assert!(out.committed, "{out:?}");
        assert!(out.problem.as_deref().is_some_and(|p| p.contains("same lines")), "{out:?}");
        // Desk keeps its own commit, and no rebase is left half done.
        assert_eq!(fs::read_to_string(desk.join("research/thoughts/a.md")).unwrap(), "---\ntitle: Desk\n---\n");
        assert!(!desk.join(".git/rebase-merge").exists() && !desk.join(".git/rebase-apply").exists());
        assert!(log(&desk).starts_with("Delve: desk"));

        // An uncommitted edit on a file the other machine changed: no pull.
        let (root2, desk2, laptop2) = machines("dirty");
        fs::write(laptop2.join("notes.md"), "laptop\n").unwrap();
        sh(&laptop2, &["commit", "-qam", "laptop"]);
        sh(&laptop2, &["push", "-q"]);
        fs::write(desk2.join("notes.md"), "desk, unsaved\n").unwrap();
        let out = run(&job(&desk2, &[], ""));
        assert!(out.problem.as_deref().is_some_and(|p| p.contains("notes.md")), "{out:?}");
        assert_eq!(fs::read_to_string(desk2.join("notes.md")).unwrap(), "desk, unsaved\n");
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(root2);
    }

    #[test]
    fn nobody_elses_work_is_stashed() {
        let (root, desk, laptop) = machines("stash");
        fs::write(laptop.join("research/thoughts/c.md"), "---\ntitle: C\n---\n").unwrap();
        assert!(run(&job(&laptop, &["research/thoughts/c.md"], "Delve: C")).problem.is_none());
        // Desk: a session's commit not pushed yet, plus its unfinished edit.
        fs::write(desk.join("research/thoughts/a.md"), "---\ntitle: A2\n---\n").unwrap();
        sh(&desk, &["commit", "-qam", "session: A2"]);
        fs::write(desk.join("notes.md"), "one\nhalf done\n").unwrap();
        let out = run(&job(&desk, &[], ""));
        assert!(!out.pulled, "{out:?}");
        assert!(out.problem.as_deref().is_some_and(|p| p.contains("try again once")), "{out:?}");
        assert_eq!(fs::read_to_string(desk.join("notes.md")).unwrap(), "one\nhalf done\n");
        assert!(git(&desk, ["stash", "list"]).unwrap().is_empty());
        // Once that work is committed, the next run catches up both ways.
        sh(&desk, &["commit", "-qam", "notes"]);
        let out = run(&job(&desk, &[], ""));
        assert!(out.pulled && out.problem.is_none(), "{out:?}");
        assert!(desk.join("research/thoughts/c.md").exists());
        assert!(run(&job(&laptop, &[], "")).pulled);
        assert_eq!(fs::read_to_string(laptop.join("research/thoughts/a.md")).unwrap(), "---\ntitle: A2\n---\n");

        // Accented names are matched as written: a dirty café.md is caught.
        fs::write(laptop.join("research/thoughts/café.md"), "laptop\n").unwrap();
        assert!(run(&job(&laptop, &["research/thoughts/café.md"], "Delve: café")).problem.is_none());
        fs::write(desk.join("research/thoughts/café.md"), "desk, unsaved\n").unwrap();
        let out = run(&job(&desk, &[], ""));
        assert!(out.problem.as_deref().is_some_and(|p| p.contains("café.md")), "{out:?}");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn catching_up_after_being_offline() {
        let (root, desk, laptop) = machines("offline");
        // Laptop: a Delve commit that never got pushed (offline).
        fs::write(laptop.join("research/thoughts/a.md"), "---\ntitle: Edit 1\n---\n").unwrap();
        sh(&laptop, &["commit", "-qam", "Delve: edit 1"]);
        // Desk pushes meanwhile.
        fs::write(desk.join("notes.md"), "desk\n").unwrap();
        assert!(run(&job(&desk, &["notes.md"], "desk")).problem.is_none());
        // Back online, edit 2 waits for its commit: both go out, nothing stalls.
        fs::write(laptop.join("research/thoughts/b.md"), "---\ntitle: Edit 2\n---\n").unwrap();
        let out = run(&job(&laptop, &["research/thoughts/b.md"], "Delve: edit 2"));
        assert!(out.committed && out.pulled && out.problem.is_none(), "{out:?}");
        assert!(run(&job(&desk, &[], "")).pulled);
        assert!(desk.join("research/thoughts/b.md").exists());
        assert_eq!(fs::read_to_string(desk.join("research/thoughts/a.md")).unwrap(), "---\ntitle: Edit 1\n---\n");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_library_is_its_own_repo() {
        let (root, desk, laptop) = machines("library");
        // The library layout at the top of the repo: README and pages/.
        fs::create_dir_all(desk.join("pages")).unwrap();
        fs::write(desk.join("README.md"), "# Library\n").unwrap();
        fs::write(desk.join("pages/macy.md"), "---\ntitle: Macy\nfrom: agent\n---\n").unwrap();
        assert_eq!(repo_of(&desk), Some(desk.clone()), "the folder is the repo's top");
        let out = run(&job(&desk, &["pages/macy.md"], "Delve: agent wrote 1 page"));
        assert!(out.committed && out.problem.is_none(), "{out:?}");
        assert_eq!(changed(&desk, &[]).unwrap(), vec!["README.md".to_string()], "only the page Delve wrote");
        assert!(run(&job(&laptop, &[], "")).pulled);
        assert!(laptop.join("pages/macy.md").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn closing_messages_dont_promise_a_retry() {
        assert_eq!(closing("Couldn't push (x). Changes are saved here and will sync later"), "On closing: Couldn't push (x). Changes are saved here and the next sync (Delve or a Claude session) will finish it");
        assert!(!closing("Didn't pull yet: … Delve will try again once it is").contains("Delve will try"));
    }

    #[test]
    fn archive_moves_and_undos_commit_cleanly() {
        let (root, desk, _laptop) = machines("archive");
        let from = desk.join("research/thoughts/a.md");
        let to = desk.join("archives/research-thoughts/a.md");
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::rename(&from, &to).unwrap();
        let out = run(&Job { paths: vec![from.clone(), to.clone()], ..job(&desk, &[], "Delve: Archived A") });
        assert!(out.committed && out.problem.is_none(), "{out:?}");
        assert!(changed(&desk, &[]).unwrap().is_empty());
        // A thought added and undone before the commit: nothing to commit.
        let gone = desk.join("research/thoughts/never.md");
        let out = run(&Job { paths: vec![gone], ..job(&desk, &[], "Delve: Added; Undid") });
        assert!(!out.committed && out.problem.is_none(), "{out:?}");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn no_repo_means_no_sync() {
        let dir = crate::testdir::TestDir::new("sync-none");
        let mut sync = Sync::new(&dir, Instant::now());
        assert!(!sync.on());
        sync.note(vec![dir.join("x.md")], "Added X".into(), Instant::now());
        assert_eq!(sync.waiting(), 0);
        assert!(sync.tick(Instant::now() + QUIET * 2).is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_window_commits_after_a_quiet_minute() {
        let (root, desk, laptop) = machines("timer");
        let start = Instant::now();
        let mut sync = Sync::new(&desk.join("research"), start);
        assert!(sync.on());
        // The first tick pulls at once; let it finish.
        sync.tick(start);
        let wait = |sync: &mut Sync, at: Instant| {
            for _ in 0..200 {
                if let Some(said) = sync.tick(at) {
                    return Some(said);
                }
                sync.running.as_ref()?;
                std::thread::sleep(Duration::from_millis(25));
            }
            panic!("sync never finished");
        };
        wait(&mut sync, start);
        fs::write(desk.join("research/thoughts/a.md"), "---\ntitle: A, edited\n---\n").unwrap();
        sync.note(vec![desk.join("research/thoughts/a.md")], "Renamed A".into(), start);
        // Not yet: still inside the quiet minute.
        assert!(sync.tick(start + Duration::from_secs(30)).is_none() && sync.running.is_none());
        sync.tick(start + QUIET);
        assert_eq!(wait(&mut sync, start + QUIET), Some(("Synced".into(), false)));
        assert_eq!(sync.waiting(), 0);
        assert!(run(&job(&laptop, &[], "")).pulled);
        assert!(log(&laptop).starts_with("Delve: Renamed A"));
        // Closing with a change still waiting commits it straight away.
        fs::write(desk.join("research/thoughts/a.md"), "---\ntitle: A, closing\n---\n").unwrap();
        sync.note(vec![desk.join("research/thoughts/a.md")], "Renamed A".into(), start + QUIET);
        assert_eq!(sync.flush(), None);
        assert!(run(&job(&laptop, &[], "")).pulled);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_local_remote_does_no_rsync_and_says_so_once() {
        let (root, desk, laptop) = machines("files");
        fs::create_dir_all(desk.join("files")).unwrap();
        fs::write(desk.join("files/a.pdf"), "a").unwrap();
        fs::write(desk.join(".gitignore"), "files/\n").unwrap();
        let out = run(&job(&desk, &[".gitignore"], "Delve: ignore files"));
        assert!(out.committed && out.problem.is_none(), "{out:?}");
        assert_eq!(out.files.as_deref(), Some(crate::files_sync::NOT_THIS_REMOTE));
        // The laptop has the ignore line, so it keeps files too; nothing came over.
        let pulled = run(&job(&laptop, &[], ""));
        assert!(pulled.pulled && pulled.problem.is_none(), "{pulled:?}");
        assert_eq!(pulled.files.as_deref(), Some(crate::files_sync::NOT_THIS_REMOTE));
        assert!(!laptop.join("files/a.pdf").exists(), "no rsync with a local remote");
        // The window says it once, not every three minutes.
        let mut sync = Sync::new(&desk, Instant::now());
        let said = sync.finish(out.clone(), Instant::now());
        assert_eq!(said, Some((format!("Synced ({})", crate::files_sync::NOT_THIS_REMOTE), false)));
        assert_eq!(sync.finish(out, Instant::now()), Some(("Synced".into(), false)));
        assert_eq!(sync.finish(Outcome { files: Some(crate::files_sync::NOT_THIS_REMOTE.into()), ..Outcome::default() }, Instant::now()), None);
        let _ = fs::remove_dir_all(root);
    }

    /// The trash list reaches the other machine with git, and its sync
    /// sends what it names to the trash there: a trashed file doesn't come
    /// back, and a rename leaves no old name behind.
    #[test]
    fn a_trashed_or_renamed_file_leaves_the_other_machine_too() {
        let (root, desk, laptop) = machines("files-gone");
        fs::create_dir_all(desk.join("pages")).unwrap();
        fs::write(desk.join("pages/w.md"), "---\ntitle: W\nkind: work\nfile: a.pdf\n---\n").unwrap();
        fs::write(desk.join(".gitignore"), "files/\n").unwrap();
        let out = run(&job(&desk, &[".gitignore", "pages/w.md"], "Delve: start"));
        assert!(out.committed && out.problem.is_none(), "{out:?}");
        assert!(run(&job(&laptop, &[], "")).pulled);
        for machine in [&desk, &laptop] {
            fs::create_dir_all(machine.join("files")).unwrap();
            for name in ["a.pdf", "old.pdf", "keep.pdf"] {
                fs::write(machine.join("files").join(name), name).unwrap();
            }
        }
        // On the desk: old.pdf to the trash, a.pdf renamed b.pdf.
        let graph = crate::graph::load(&desk);
        let trashed = crate::files::trash_unused(&graph, &desk, &["old.pdf".into()], &fake_trash).unwrap().expect("the list changed");
        let (renamed, _) = crate::files::rename(&graph, &desk, "a.pdf", "b.pdf").unwrap();
        let mut paths = trashed.paths();
        paths.extend(renamed.paths());
        assert!(paths.contains(&desk.join(crate::files::GONE)), "the list goes with the pages: {paths:?}");
        let out = run(&Job { paths, ..job(&desk, &[], "Delve: trashed old.pdf; renamed a.pdf") });
        assert!(out.committed && out.problem.is_none(), "{out:?}");
        // On the laptop: the list comes in with git, and what it names goes.
        let out = run(&job(&laptop, &[], ""));
        assert!(out.pulled && out.problem.is_none(), "{out:?}");
        assert!(!laptop.join("files/old.pdf").exists(), "a trashed file doesn't stay");
        assert!(!laptop.join("files/a.pdf").exists(), "a rename leaves no old name");
        assert!(laptop.join("files/keep.pdf").exists());
        assert_eq!(fs::read_to_string(root.join("trashed-laptop/a.pdf")).unwrap(), "a.pdf", "to the trash, not deleted");
        assert!(fs::read_to_string(laptop.join("pages/w.md")).unwrap().contains("file: b.pdf"));
        // Again: nothing left to do, nothing said.
        let again = run(&job(&laptop, &[], ""));
        assert!(!again.pulled && again.problem.is_none(), "{again:?}");
        let _ = fs::remove_dir_all(root);
    }

    /// Closing while rsync copies files/ says so, and never blames git
    /// once git had finished; while git runs, it still says git.
    #[test]
    fn closing_during_a_long_rsync_says_files_were_still_copying() {
        let mut sync = Sync::off(Instant::now());
        sync.flush_wait = Duration::from_millis(10);
        let running = |sync: &mut Sync, stage: u8| {
            let (send, receive) = mpsc::channel::<Outcome>();
            sync.running = Some(receive);
            sync.sending = (vec![PathBuf::from("/l/pages/a.md")], vec!["Added A".into()]);
            sync.stage.store(stage, Ordering::SeqCst);
            send
        };
        let _held = running(&mut sync, FILES);
        let said = sync.flush().unwrap();
        assert!(said.contains("files/ was still copying") && said.contains("the pages are committed"), "{said}");
        assert!(!said.contains("git"), "git had finished: {said}");
        // A change noted after that run began isn't committed: named.
        let _held = running(&mut sync, FILES);
        sync.pending = vec![PathBuf::from("/l/pages/b.md")];
        sync.whats = vec!["Added B".into()];
        let said = sync.flush().unwrap();
        assert!(said.contains("files/ was still copying") && said.contains("b.md") && !said.contains("a.md"), "{said}");
        // Git still running: git's words, as before.
        sync.pending.clear();
        sync.whats.clear();
        let _held = running(&mut sync, GIT);
        let said = sync.flush().unwrap();
        assert!(said.contains("git didn't finish") && said.contains("a.md"), "{said}");
    }

    /// "files don't sync with this remote" counts as said only once Just
    /// changed really showed it: not when a problem took its place, nor
    /// when the same problem, said before, showed nothing.
    #[test]
    fn files_dont_sync_is_said_once_it_was_shown() {
        let (root, desk, _laptop) = machines("files-said");
        let why = || Some(crate::files_sync::NOT_THIS_REMOTE.to_string());
        let problem = || Some("Couldn't push (no). Changes are saved here and will sync later".to_string());
        let mut sync = Sync::new(&desk, Instant::now());
        let shown = sync.finish(Outcome { committed: true, problem: problem(), files: why(), ..Outcome::default() }, Instant::now());
        assert_eq!(shown, Some((problem().unwrap(), true)), "the problem shows");
        assert_eq!(sync.finish(Outcome { problem: problem(), files: why(), ..Outcome::default() }, Instant::now()), None, "the same problem isn't said again");
        let shown = sync.finish(Outcome { committed: true, files: why(), ..Outcome::default() }, Instant::now());
        assert_eq!(shown, Some((format!("Synced ({})", crate::files_sync::NOT_THIS_REMOTE), false)), "not shown yet, so said now");
        assert_eq!(sync.finish(Outcome { committed: true, files: why(), ..Outcome::default() }, Instant::now()), Some(("Synced".into(), false)), "and only once");
        let _ = fs::remove_dir_all(root);
    }

    /// Parent's review of 10.2a-2: sync says when it trashed copies another
    /// machine took out, and a run's trash goes in its outcome.
    #[test]
    fn sync_says_what_it_trashed() {
        let (root, desk, _laptop) = machines("files-trashed-said");
        let mut sync = Sync::new(&desk, Instant::now());
        let shown = sync.finish(Outcome { trashed: vec!["a.pdf".into(), "b.pdf".into()], ..Outcome::default() }, Instant::now());
        assert_eq!(shown, Some(("Trashed 2 files another machine took out".into(), false)));
        let shown = sync.finish(Outcome { committed: true, trashed: vec!["a.pdf".into()], ..Outcome::default() }, Instant::now());
        assert_eq!(shown, Some(("Synced (trashed a.pdf, which another machine took out)".into(), false)));
        let _ = fs::remove_dir_all(root);
    }

    /// Parent's review of 10.2a-2: copies trashed in a run that also hit a
    /// problem are said with it, even when the problem repeats.
    #[test]
    fn a_problem_still_says_what_was_trashed() {
        let (root, desk, _laptop) = machines("files-trashed-problem");
        let mut sync = Sync::new(&desk, Instant::now());
        let problem = || Some("Couldn't send files/ (disk full). Pages synced; files will sync later".to_string());
        let shown = sync.finish(Outcome { problem: problem(), trashed: vec!["a.pdf".into()], ..Outcome::default() }, Instant::now());
        assert_eq!(shown, Some((format!("{} (trashed a.pdf, which another machine took out)", problem().unwrap()), true)));
        let again = sync.finish(Outcome { problem: problem(), trashed: vec!["b.pdf".into()], ..Outcome::default() }, Instant::now());
        assert_eq!(again, Some((format!("{} (trashed b.pdf, which another machine took out)", problem().unwrap()), true)), "said again: something new was trashed");
        assert_eq!(sync.finish(Outcome { problem: problem(), ..Outcome::default() }, Instant::now()), None, "the bare problem isn't said again");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn messages_stay_short() {
        assert_eq!(message(&["Added B".into()]), "Delve: Added B");
        let many: Vec<String> = (0..10).map(|i| format!("Linked thought number {i}")).collect();
        let text = message(&many);
        assert!(text.chars().count() < 100 && text.ends_with("more)"), "{text}");
    }
}
