//! One phone write, start to end: pull, write, commit with "(phone)", push.
//! When the pull or the push fails (a clash, a refused push), the write is
//! taken back out of the clone and kept as a draft in the state folder, and
//! the phone says "couldn't save, kept your draft". Nothing is dropped and
//! nothing is forced: the remote never sees a half write.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use crate::write::Change;
use crate::{clock, sync, Library};

/// What the phone says when a write is kept as a draft.
pub const COULDNT_SAVE: &str = "couldn't save, kept your draft";

/// What a write did, before it's synced.
pub enum Wrote {
    /// Written: the change, and the new page's id when it made one.
    Done { change: Change, id: Option<String> },
    /// Nothing written: a page of that title is elsewhere already (capture).
    Exists { id: String, title: String },
}

/// What the phone hears back.
pub enum Reply {
    Done { what: String, id: Option<String> },
    Exists { id: String, title: String },
    /// The window would refuse it too: its words.
    Refused(String),
    /// Kept as a draft: its name (for `/draft/NAME`) and why.
    Draft { name: String, why: String },
}

/// Detailed result of a synced write, keeping the `Change` for callers that
/// record it onto a `Session`'s undo stack.
pub(crate) enum SyncedWrite {
    Done { change: Change, id: Option<String>, sync_outcome: Option<sync::Outcome> },
    Exists { id: String, title: String },
    Refused(String),
    Draft { name: String, why: String },
}

/// Runs `write` between a pull and a push, as one commit.
pub fn write(library: &mut Library, state: &Path, draft: &serde_json::Value, write: impl FnOnce(&mut Library) -> Result<Wrote, String>) -> Reply {
    match write_detailed(library, state, draft, write) {
        SyncedWrite::Done { change, id, .. } => Reply::Done { what: change.what, id },
        SyncedWrite::Exists { id, title } => Reply::Exists { id, title },
        SyncedWrite::Refused(why) => Reply::Refused(why),
        SyncedWrite::Draft { name, why } => Reply::Draft { name, why },
    }
}

pub(crate) fn write_detailed(library: &mut Library, state: &Path, draft: &serde_json::Value, write: impl FnOnce(&mut Library) -> Result<Wrote, String>) -> SyncedWrite {
    let repo = sync::repo_of(library.dir());
    // Pull first, so the write lands on what the other machines have.
    if repo.is_some() {
        if let Some(problem) = library.sync(&[], "").and_then(|o| o.problem) {
            return match keep(state, draft, problem) {
                Reply::Draft { name, why } => SyncedWrite::Draft { name, why },
                Reply::Refused(why) => SyncedWrite::Refused(why),
                _ => unreachable!(),
            };
        }
    }
    let before = repo.as_deref().and_then(head);
    let (change, id) = match write(library) {
        Err(why) => return SyncedWrite::Refused(why),
        Ok(Wrote::Exists { id, title }) => return SyncedWrite::Exists { id, title },
        Ok(Wrote::Done { change, id }) => (change, id),
    };
    let what = change.what.clone();
    let (Some(repo), Some(before)) = (repo, before) else {
        return SyncedWrite::Done { change, id, sync_outcome: None };
    };
    let outcome = library.sync(&change.paths(), &format!("{what} (phone)"));
    // Sync hands back the files when the commit itself failed (no git
    // name or email in the clone, a hook): the clone's fault, not a clash.
    let commit_failed = outcome.as_ref().is_some_and(|o| !o.left.is_empty());
    let problem = outcome.as_ref().and_then(|o| o.problem.clone());
    match problem {
        None => SyncedWrite::Done { change, id, sync_outcome: outcome },
        Some(problem) => {
            let back = take_back(&repo, &before, &change);
            library.reload();
            let why = match back {
                Ok(()) => problem,
                Err(e) => format!("{problem} (and the clone couldn't be put back: {e})"),
            };
            let mut draft = draft.clone();
            if commit_failed {
                draft["stage"] = serde_json::Value::from("commit");
            }
            match keep(state, &draft, why) {
                Reply::Draft { name, why } => SyncedWrite::Draft { name, why },
                Reply::Refused(why) => SyncedWrite::Refused(why),
                _ => unreachable!(),
            }
        }
    }
}

/// Sync's reason without the window's promise to retry ("Changes are
/// saved here and will sync later"): on the phone the write was taken back
/// and kept as a draft instead.
fn phone_words(problem: &str) -> String {
    let mut words = problem.to_string();
    for promise in [". Changes are saved here and will sync later", ". Delve will try again"] {
        if let Some(cut) = words.strip_suffix(promise) {
            words = cut.to_string();
        }
    }
    words
}

/// Keeps the draft in `state/drafts/`, and says so.
fn keep(state: &Path, draft: &serde_json::Value, why: String) -> Reply {
    let why = phone_words(&why);
    let dir = drafts_dir(state);
    let when = clock::wall_time().duration_since(UNIX_EPOCH).unwrap_or_default();
    let mut name = format!("{}-{:03}", when.as_secs(), when.subsec_millis());
    let mut n = 2;
    while dir.join(format!("{name}.json")).exists() {
        name = format!("{}-{:03}-{n}", when.as_secs(), when.subsec_millis());
        n += 1;
    }
    let mut kept = draft.clone();
    kept["why"] = serde_json::Value::String(why.clone());
    kept["when"] = serde_json::Value::from(when.as_secs());
    let saved = fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|_| fs::write(dir.join(format!("{name}.json")), serde_json::to_string_pretty(&kept).unwrap_or_default()).map_err(|e| e.to_string()));
    match saved {
        Ok(()) => Reply::Draft { name, why },
        // Even the draft didn't save: say so plainly; the phone still has it.
        Err(e) => Reply::Refused(format!("{why}. The draft couldn't be kept on the server either ({e}); it's still in the capture box")),
    }
}

pub fn drafts_dir(state: &Path) -> PathBuf {
    state.join("drafts")
}

/// A kept draft by name (only names `keep` makes).
pub fn read_draft(state: &Path, name: &str) -> Option<serde_json::Value> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return None;
    }
    serde_json::from_str(&fs::read_to_string(drafts_dir(state).join(format!("{name}.json"))).ok()?).ok()
}

// ---- git (Linux: runs the `git` program) ----

fn git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git").arg("-C").arg(repo).args(args).env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null()).output().map_err(|e| format!("git didn't run: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("git failed").to_string())
    }
}

/// The commit the clone is on.
fn head(repo: &Path) -> Option<String> {
    git(repo, &["rev-parse", "HEAD"]).ok()
}

/// Takes a write back out of the clone after its sync failed: back to the
/// commit before it, dropping only the phone's own commit (the draft keeps
/// it). `--keep` refuses rather than discard anyone's uncommitted edit. Then
/// each file the write left as it wrote it gets its earlier text back (a
/// file it made is removed); a file changed since is left alone.
fn take_back(repo: &Path, before: &str, change: &Change) -> Result<(), String> {
    if head(repo).as_deref() != Some(before) {
        git(repo, &["reset", "-q", "--keep", before])?;
    } else {
        // No commit was made: unstage the write's files, which `git add`
        // left in the index, so the next commit doesn't carry them.
        let mut args = vec!["reset".to_string(), "-q".to_string(), "--".to_string()];
        args.extend(change.files().iter().map(|(path, _, _)| path.to_string_lossy().into_owned()));
        git(repo, &args.iter().map(String::as_str).collect::<Vec<_>>())?;
    }
    for (path, was, wrote) in change.files() {
        let now = fs::read_to_string(path).ok();
        if &now != wrote {
            continue;
        }
        match was {
            Some(text) => fs::write(path, text).map_err(|e| format!("can't write {}: {e}", path.display()))?,
            None => fs::remove_file(path).map_err(|e| format!("can't remove {}: {e}", path.display()))?,
        }
    }
    Ok(())
}
