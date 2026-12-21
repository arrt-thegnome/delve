//! One change, as undo keeps it (moved here from `ops.rs` in 10.2b-3,
//! when a change learned to move a file and to name files it sent to the
//! trash): each file before and after, written back by `undo`.

use super::*;

/// One change: each file, what it held before and what Delve wrote (None:
/// no file).
#[derive(Debug, Clone)]
pub struct Change {
    /// Said in the footer: "Added …", "Unlinked …".
    pub what: String,
    /// Run and page to return to when undoing a debrief decision.
    pub review_origin: Option<Box<(String, String)>>,
    pub(super) files: Vec<(PathBuf, Option<String>, Option<String>)>,
    /// Files it moved (from, to), as a rename in `files/` moves its file:
    /// undo moves each back.
    pub(super) moved: Vec<(PathBuf, PathBuf)>,
    /// Files it sent to the system trash: the window brings them back
    /// before undoing the rest (`Scene::undo`); `undo` alone doesn't.
    pub(super) trashed: Vec<PathBuf>,
}

impl Change {
    /// A change that wrote nothing (shots: `--changed`); undoing it puts
    /// back no files.
    pub fn made_up(what: &str) -> Change {
        Change { what: what.to_string(), review_origin: None, files: Vec::new(), moved: Vec::new(), trashed: Vec::new() }
    }

    /// This change also moved the file at `from` to `to`.
    pub fn with_move(mut self, from: PathBuf, to: PathBuf) -> Change {
        self.moved.push((from, to));
        self
    }

    /// This change also sent these files to the system trash.
    pub fn with_trashed(mut self, paths: Vec<PathBuf>) -> Change {
        self.trashed.extend(paths);
        self
    }

    /// The files it sent to the system trash.
    pub fn trashed(&self) -> &[PathBuf] {
        &self.trashed
    }

    /// Puts every file back the way it was, unless one has changed since
    /// Delve wrote it (an editor, a command, a sync): then nothing is undone,
    /// so no later work is lost. A moved file goes back first, only where
    /// it still sits where it went and nothing took its old place.
    pub fn undo(&self) -> Result<(), String> {
        for (from, to) in &self.moved {
            if !to.exists() || from.exists() {
                let name = to.file_name().and_then(|n| n.to_str()).unwrap_or("a file");
                return Err(format!("{name} was moved or replaced after this, so it wasn't undone"));
            }
        }
        for (path, _, after) in &self.files {
            let now = match fs::read_to_string(path) {
                Ok(text) => Some(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(format!("can't read {}: {e}", path.display())),
            };
            if &now != after {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("a file");
                return Err(format!("{name} changed after this, so it wasn't undone (git has both versions)"));
            }
        }
        for (k, (from, to)) in self.moved.iter().enumerate().rev() {
            if let Err(e) = fs::rename(to, from) {
                // The ones already moved back go forward again.
                for (from, to) in self.moved[k + 1..].iter() {
                    let _ = fs::rename(from, to);
                }
                return Err(format!("can't move {} back: {e}", to.display()));
            }
        }
        restore(self.files.iter().map(|(p, b, _)| (p, b)))
    }

    /// Every file it wrote, moved or removed.
    pub fn paths(&self) -> Vec<PathBuf> {
        self.files.iter().map(|(p, _, _)| p.clone()).collect()
    }

    /// Each file with what it held before and what was written (None: no
    /// file).
    pub fn files(&self) -> &[(PathBuf, Option<String>, Option<String>)] {
        &self.files
    }

    /// Changes made one after another, as one undo step said as `what`: each
    /// file keeps what it held before the first and what the last wrote.
    pub fn joined(changes: Vec<Change>, what: String) -> Change {
        let mut files: Vec<(PathBuf, Option<String>, Option<String>)> = Vec::new();
        let (mut moved, mut trashed) = (Vec::new(), Vec::new());
        for change in changes {
            for (path, before, after) in change.files {
                match files.iter_mut().find(|(p, _, _)| *p == path) {
                    Some(file) => file.2 = after,
                    None => files.push((path, before, after)),
                }
            }
            moved.extend(change.moved);
            trashed.extend(change.trashed);
        }
        Change { what, review_origin: None, files, moved, trashed }
    }
}

/// Writes back earlier contents, last file first.
pub(super) fn restore<'a>(files: impl DoubleEndedIterator<Item = (&'a PathBuf, &'a Option<String>)>) -> Result<(), String> {
    for (path, before) in files.rev() {
        match before {
            Some(text) => save(path, text)?,
            None => {
                if path.exists() {
                    fs::remove_file(path).map_err(|e| format!("can't remove {}: {e}", path.display()))?;
                }
            }
        }
    }
    Ok(())
}

