//! Changes to pages: add, link, unlink, label, kind, stance, subjects,
//! rename, confirm, accept, archive. Only pages (files in `pages/`, or
//! today's `thoughts/`) are ever written; today's notes, topics and the
//! README are read-only here.
//!
//! Edits touch only the frontmatter lines they change, so hand-written
//! comments, order and the body stay as they were. Every change returns what
//! the files held before, so it can be undone.
//!
//! **Agents' writes** (the command line: `for_review`) are marked: a page
//! they make gets `from: agent`, and a label they set is written
//! `agent: LABEL` until the user confirms it. They can't change a `long: true`
//! page at all: a link to one is written in the page at the other end.
//!
//! The files (refactor 3d): `doc.rs` (a page's frontmatter, `Doc`),
//! `ops.rs` (`Change`, and the changes to pages and links), `fields.rs`
//! (the one-line fields `when:`, `where:` and `stops:`), `sources.rs` (a
//! page's sources: add and re-tag), `runs.rs`
//! (agents' marks, confirm and accept, put back, merges, a run's keep all
//! and put back all). Everything is used as `delve::write::NAME`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::agents::{Record, RunFile, RunLabel, RunMode};
use crate::graph::{self, Graph, Kind, Label, LinkKind, LinkWords, Question, Stance, What};

mod change;
mod contacts;
mod cruxes;
mod doc;
mod extract;
mod fields;
mod home;
mod ops;
mod runs;
mod sources;
mod ties;

pub use change::Change;
use change::restore;
pub use doc::*;
pub use extract::*;
pub use fields::*;
pub use home::*;
pub use ops::*;
pub use runs::*;
pub use sources::*;
pub use ties::*;

/// Writes through a temporary file, so a crash never leaves half a file.
pub fn save(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("can't make {}: {e}", parent.display()))?;
    }
    let temporary = path.with_extension("md.delve-tmp");
    fs::write(&temporary, text).map_err(|e| format!("can't write {}: {e}", path.display()))?;
    fs::rename(&temporary, path).map_err(|e| format!("can't write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "extract_tests.rs"]
mod extract_tests;
