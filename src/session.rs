//! Stateful headless session over a [`Library`]: bounded [`UndoStack`],
//! structured [`MutationOutcome`] writes, read/view-model queries, and live
//! [`LibraryEvent`] polling via [`Session::poll_changes`].
//!
//! Used by headless callers (such as `delve serve`) and shares [`UndoStack`]
//! with the desktop window's `Scene`. Keeps every truth-rule and review-queue
//! guardrail intact: nothing auto-confirms an agent label or auto-starts a run.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::agents::{self, Agents};
use crate::config::Config;
use crate::graph::{self, Graph, Label};
use crate::write::Change;
use crate::{debrief, health, lineage, meanwhile, review, sync, timeline, Found, Library, PageStatus, PageView};

/// Maximum number of undo steps retained (matching the desktop window's 50).
pub const MAX_UNDO: usize = 50;

/// Bounded LIFO stack of undoable library changes (capped at [`MAX_UNDO`]).
#[derive(Debug, Clone, Default)]
pub struct UndoStack {
    entries: Vec<Change>,
    /// Changes kept or taken back so far (pushes and pops that took one):
    /// the window's count of library writes, so a held key writes once.
    writes: u64,
}

impl UndoStack {
    pub fn new() -> UndoStack {
        UndoStack { entries: Vec::new(), writes: 0 }
    }

    /// Pushes `change`, dropping the oldest entry when exceeding [`MAX_UNDO`].
    pub fn push(&mut self, change: Change) {
        self.writes += 1;
        self.entries.push(change);
        if self.entries.len() > MAX_UNDO {
            self.entries.remove(0);
        }
    }

    pub fn pop(&mut self) -> Option<Change> {
        let change = self.entries.pop();
        if change.is_some() {
            self.writes += 1;
        }
        change
    }

    /// How many changes were pushed or popped: it moves on each library
    /// write the stack keeps (and each undo), never back.
    pub fn writes(&self) -> u64 {
        self.writes
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Summary sentence (`Change::what`) of the most recent change, if any.
    pub fn peek_what(&self) -> Option<&str> {
        self.entries.last().map(|c| c.what.as_str())
    }

    pub fn last(&self) -> Option<&Change> {
        self.entries.last()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Change> {
        self.entries.iter()
    }
}

/// Live events emitted by [`Session`] mutations, syncs, and [`Session::poll_changes`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "type")]
pub enum LibraryEvent {
    #[serde(rename = "label.confirmed")]
    LabelConfirmed {
        id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        other: Option<String>,
        label: Label,
    },
    #[serde(rename = "page.updated")]
    PageUpdated {
        id: String,
        title: String,
        removed: bool,
    },
    #[serde(rename = "run.finished")]
    RunFinished {
        run_id: String,
        state: agents::State,
        added: Vec<String>,
    },
    #[serde(rename = "sync.status")]
    SyncStatus {
        outcome: sync::Outcome,
    },
}

/// Structured result of a [`Session`] write or undo.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MutationOutcome {
    /// Human-readable summary (the window's footer sentence).
    pub what: String,
    /// Primary affected page ID, when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Files written or restored by this change.
    pub paths: Vec<PathBuf>,
    /// Live events produced by this change.
    pub events: Vec<LibraryEvent>,
}

/// Lightweight per-page snapshot used to diff changes on disk and after writes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PageSnap {
    title: String,
    label: Label,
    label_by_agent: bool,
    proposed: bool,
    file_hash: Option<u64>,
}

/// Lightweight file metadata used by [`Session::poll_changes`] to avoid
/// reloading the graph when nothing on disk changed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FileMeta {
    mtime: Option<SystemTime>,
    len: u64,
    hash: u64,
}

#[derive(Debug, Clone, Default)]
struct Snapshot {
    pages: BTreeMap<String, PageSnap>,
    /// Unconfirmed agent link labels, keyed by `(holder_page_id, other_page_id)`.
    agent_link_labels: BTreeSet<(String, String)>,
}

/// Stateful headless session wrapping a [`Library`], [`UndoStack`], and change tracker.
pub struct Session {
    library: Library,
    undo: UndoStack,
    last_stamp: (Option<SystemTime>, usize),
    files: BTreeMap<PathBuf, FileMeta>,
    snapshot: Snapshot,
    run_states: BTreeMap<String, agents::State>,
    pending_events: Vec<LibraryEvent>,
}

impl Session {
    /// Opens a session on `dir` using the default agent runs folder.
    pub fn open(dir: impl AsRef<Path>) -> Session {
        Session::open_with_agents(dir, agents::default_root())
    }

    /// Opens a session on `dir` with an explicit agent runs folder.
    pub fn open_with_agents(dir: impl AsRef<Path>, runs: impl AsRef<Path>) -> Session {
        let mut library = Library::open_with_agents(dir, runs.as_ref().to_path_buf());
        library.agents_mut().poll();
        let last_stamp = graph::stamp(library.dir());
        let files = scan_files(library.dir());
        let snapshot = capture_snapshot(library.graph(), &files);
        let run_states = capture_run_states(library.agents());
        Session { library, undo: UndoStack::new(), last_stamp, files, snapshot, run_states, pending_events: Vec::new() }
    }

    /// Opens a session for a named library slug from `[libraries]` in `config`.
    pub fn open_slug(slug: &str, config: &Config) -> Result<Session, String> {
        let path = config.resolve_library_slug(slug)?;
        Ok(Session::open(path))
    }

    pub fn dir(&self) -> &Path {
        self.library.dir()
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    pub fn library_mut(&mut self) -> &mut Library {
        &mut self.library
    }

    pub fn agents(&self) -> &Agents {
        self.library.agents()
    }

    pub fn agents_mut(&mut self) -> &mut Agents {
        self.library.agents_mut()
    }

    pub fn undo_stack(&self) -> &UndoStack {
        &self.undo
    }

    // ---- Read / view-model surface ----

    pub fn page(&self, id: &str) -> Option<PageView> {
        self.library.page(id)
    }

    pub fn find(&self, text: &str, limit: usize) -> Vec<Found> {
        self.library.find(text, limit)
    }

    pub fn pages_status(&self, ids: &[&str]) -> Vec<PageStatus> {
        self.library.pages_status(ids)
    }

    pub fn review_rows(&self) -> Vec<review::ReviewRow> {
        self.library.review_rows()
    }

    pub fn waiting(&self) -> Vec<Found> {
        self.library.waiting()
    }

    pub fn health(&self) -> health::Health {
        let now = crate::clock::wall_time();
        let added = sync::pages_added(self.library.dir(), now - health::WEEK).map(health::first_added);
        health::health(self.library.graph(), now, added.as_deref())
    }

    pub fn lineage(&self, id: &str) -> Option<lineage::Lineage> {
        let influence = lineage::Influence::of(self.library.graph());
        lineage::Lineage::build(self.library.graph(), &influence, id)
    }

    pub fn timeline(&self, question: &str) -> Option<timeline::Timeline> {
        timeline::Timeline::build(self.library.graph(), question, timeline::now_year())
    }

    pub fn meanwhile(&self, question: &str) -> Option<meanwhile::Meanwhile> {
        let tl = timeline::Timeline::build(self.library.graph(), question, timeline::now_year())?;
        Some(meanwhile::Meanwhile::build(self.library.graph(), &tl))
    }

    pub fn debrief(&self, run_id: &str) -> Option<debrief::Debrief> {
        let card = self.runs().into_iter().find(|c| c.id == run_id)?;
        Some(debrief::debrief(self.library.graph(), &card))
    }

    /// All known agent run cards (running first, then history newest first).
    pub fn runs(&self) -> Vec<agents::Card> {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for card in &self.library.agents().cards {
            if seen.insert(card.id.clone()) {
                out.push(card.clone());
            }
        }
        for card in self.library.agents().history() {
            if seen.insert(card.id.clone()) {
                out.push(card);
            }
        }
        out
    }

    // ---- Structured mutations ----

    pub fn add_under(&mut self, parent: &str, title: &str) -> Result<MutationOutcome, String> {
        let (id, change) = self.library.add_under(parent, title)?;
        Ok(self.record_mutation(change, Some(id)))
    }

    pub fn link_under(&mut self, parent: &str, id: &str) -> Result<MutationOutcome, String> {
        let change = self.library.link_under(parent, id)?;
        Ok(self.record_mutation(change, Some(parent.to_string())))
    }

    pub fn set_kind(&mut self, id: &str, what: graph::What) -> Result<MutationOutcome, String> {
        let change = self.library.set_kind(id, what)?;
        Ok(self.record_mutation(change, Some(id.to_string())))
    }

    pub fn set_note(&mut self, id: &str, text: &str) -> Result<MutationOutcome, String> {
        let change = self.library.set_note(id, text)?;
        Ok(self.record_mutation(change, Some(id.to_string())))
    }

    pub fn set_work_link(&mut self, id: &str, url: &str) -> Result<MutationOutcome, String> {
        let change = self.library.set_work_link(id, url)?;
        Ok(self.record_mutation(change, Some(id.to_string())))
    }

    pub fn keep(&mut self, id: &str) -> Result<MutationOutcome, String> {
        let change = self.library.keep(id)?;
        Ok(self.record_mutation(change, Some(id.to_string())))
    }

    pub fn put_back(&mut self, id: &str) -> Result<MutationOutcome, String> {
        let change = self.library.put_back(id)?;
        Ok(self.record_mutation(change, Some(id.to_string())))
    }

    pub fn confirm_label(&mut self, id: &str) -> Result<MutationOutcome, String> {
        let change = self.library.confirm_label(id)?;
        Ok(self.record_mutation(change, Some(id.to_string())))
    }

    pub fn confirm_link_label(&mut self, page: &str, other: &str) -> Result<MutationOutcome, String> {
        let change = self.library.confirm_link_label(page, other)?;
        Ok(self.record_mutation(change, Some(page.to_string())))
    }

    /// Records an already-applied composite [`Change`] onto the undo stack,
    /// refreshes the snapshot, and returns its [`MutationOutcome`].
    pub fn record_change(&mut self, change: Change, id: Option<String>) -> MutationOutcome {
        self.record_mutation(change, id)
    }

    /// Reverts the most recent change on the undo stack and reloads the graph.
    pub fn undo(&mut self) -> Result<MutationOutcome, String> {
        let Some(change) = self.undo.pop() else {
            return Err("Nothing to undo".to_string());
        };
        change.undo()?;
        let paths = change.paths();
        let what = format!("Undid: {}", change.what);
        self.library.reload();
        let events = self.refresh_snapshot();
        Ok(MutationOutcome { what, id: None, paths, events })
    }

    /// Pull, commit `paths` with `message`, push (`Library::sync`), queuing
    /// `LibraryEvent::SyncStatus` (and any pulled page updates) for `poll_changes`.
    pub fn sync(&mut self, paths: &[PathBuf], message: &str) -> Option<sync::Outcome> {
        let outcome = self.library.sync(paths, message)?;
        let mut events = self.refresh_snapshot();
        events.push(LibraryEvent::SyncStatus { outcome: outcome.clone() });
        self.pending_events.extend(events);
        Some(outcome)
    }

    /// Checks for on-disk page edits, label confirmations, and finished agent
    /// runs since the last poll or mutation. Never auto-confirms labels or
    /// starts runs.
    pub fn poll_changes(&mut self) -> Vec<LibraryEvent> {
        let mut events = std::mem::take(&mut self.pending_events);

        if self.disk_changed() {
            self.library.reload();
            events.extend(self.refresh_snapshot());
        }

        self.library.agents_mut().poll();
        let current_cards = self.runs();
        for card in &current_cards {
            let prev = self.run_states.get(&card.id);
            let finished_now = card.state != agents::State::Running && matches!(prev, None | Some(agents::State::Running));
            if finished_now {
                events.push(LibraryEvent::RunFinished {
                    run_id: card.id.clone(),
                    state: card.state.clone(),
                    added: card.added.clone(),
                });
            }
        }
        self.run_states = capture_run_states(self.library.agents());

        events
    }

    fn record_mutation(&mut self, change: Change, id: Option<String>) -> MutationOutcome {
        let what = change.what.clone();
        let paths = change.paths();
        self.undo.push(change);
        let events = self.refresh_snapshot();
        MutationOutcome { what, id, paths, events }
    }

    fn refresh_snapshot(&mut self) -> Vec<LibraryEvent> {
        let new_stamp = graph::stamp(self.library.dir());
        let new_files = scan_files(self.library.dir());
        let new_snap = capture_snapshot(self.library.graph(), &new_files);
        let events = diff_snapshots(&self.snapshot, &new_snap, self.library.graph());
        self.last_stamp = new_stamp;
        self.files = new_files;
        self.snapshot = new_snap;
        events
    }

    fn disk_changed(&self) -> bool {
        if graph::stamp(self.library.dir()) != self.last_stamp {
            return true;
        }
        let paths = list_md_files(self.library.dir());
        if paths.len() != self.files.len() {
            return true;
        }
        let recent_cutoff = self.last_stamp.0.and_then(|t| t.checked_sub(Duration::from_secs(2)));
        for path in &paths {
            let Some(prev) = self.files.get(path) else {
                return true;
            };
            let Ok(meta) = fs::metadata(path) else {
                return true;
            };
            let mtime = meta.modified().ok();
            if mtime != prev.mtime || meta.len() != prev.len {
                return true;
            }
            // Same-millisecond same-length edits can share a coarse filesystem
            // mtime; hash recently-touched files so edits are never missed.
            let recent = match (mtime, recent_cutoff) {
                (Some(m), Some(cut)) => m >= cut,
                _ => true,
            };
            if recent && hash_file(path) != Some(prev.hash) {
                return true;
            }
        }
        false
    }
}

fn list_md_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for folder in [dir.to_path_buf(), dir.join("thoughts"), dir.join("pages")] {
        if let Ok(entries) = fs::read_dir(&folder) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "md") {
                    out.push(path);
                }
            }
        }
    }
    out
}

fn scan_files(dir: &Path) -> BTreeMap<PathBuf, FileMeta> {
    let mut out = BTreeMap::new();
    for path in list_md_files(dir) {
        if let Ok(meta) = fs::metadata(&path) {
            let hash = hash_file(&path).unwrap_or(0);
            out.insert(path, FileMeta { mtime: meta.modified().ok(), len: meta.len(), hash });
        }
    }
    out
}

fn hash_file(path: &Path) -> Option<u64> {
    let bytes = fs::read(path).ok()?;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    Some(h)
}

fn capture_snapshot(graph: &Graph, files: &BTreeMap<PathBuf, FileMeta>) -> Snapshot {
    let mut pages = BTreeMap::new();
    for (id, t) in &graph.thoughts {
        let file_hash = t.path.as_ref().and_then(|p| files.get(p).map(|m| m.hash));
        pages.insert(
            id.clone(),
            PageSnap {
                title: t.title.clone(),
                label: t.label,
                label_by_agent: t.label_by_agent,
                proposed: t.proposed,
                file_hash,
            },
        );
    }
    let mut agent_link_labels = BTreeSet::new();
    for link in &graph.links {
        if link.label_by_agent && link.label != Label::None {
            let other = if link.on == link.from { &link.to } else { &link.from };
            agent_link_labels.insert((link.on.clone(), other.clone()));
        }
    }
    Snapshot { pages, agent_link_labels }
}

fn capture_run_states(agents: &Agents) -> BTreeMap<String, agents::State> {
    let mut states = BTreeMap::new();
    for card in &agents.cards {
        states.insert(card.id.clone(), card.state.clone());
    }
    for card in agents.history() {
        states.entry(card.id).or_insert(card.state);
    }
    states
}

fn diff_snapshots(old: &Snapshot, new: &Snapshot, graph: &Graph) -> Vec<LibraryEvent> {
    let mut events = Vec::new();

    // 1. Page-level label confirmations (unconfirmed agent label -> confirmed).
    for (id, prev) in &old.pages {
        if prev.label_by_agent && prev.label != Label::None {
            if let Some(now) = new.pages.get(id) {
                if !now.label_by_agent && now.label != Label::None {
                    events.push(LibraryEvent::LabelConfirmed { id: id.clone(), other: None, label: now.label });
                }
            }
        }
    }

    // 2. Link-level label confirmations (agent link label -> confirmed on that link).
    for (page, other) in &old.agent_link_labels {
        if !new.agent_link_labels.contains(&(page.clone(), other.clone())) {
            let confirmed = graph.links.iter().find(|l| {
                !l.label_by_agent
                    && l.label != Label::None
                    && l.on == *page
                    && ((l.from == *page && l.to == *other) || (l.to == *page && l.from == *other))
            });
            if let Some(link) = confirmed {
                events.push(LibraryEvent::LabelConfirmed {
                    id: page.clone(),
                    other: Some(other.clone()),
                    label: link.label,
                });
            }
        }
    }

    // 3. Added or updated pages.
    for (id, now) in &new.pages {
        match old.pages.get(id) {
            None => events.push(LibraryEvent::PageUpdated { id: id.clone(), title: now.title.clone(), removed: false }),
            Some(prev) if prev != now => {
                events.push(LibraryEvent::PageUpdated { id: id.clone(), title: now.title.clone(), removed: false });
            }
            Some(_) => {}
        }
    }

    // 4. Removed / archived pages.
    for (id, prev) in &old.pages {
        if !new.pages.contains_key(id) {
            events.push(LibraryEvent::PageUpdated { id: id.clone(), title: prev.title.clone(), removed: true });
        }
    }

    events
}

#[cfg(test)]
mod tests;
