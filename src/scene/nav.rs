//! Navigation state for `Scene`: depth-wheel & scale-bar descent (`down`),
//! forward history stack (`Alt+Right` / `MouseButton::Forward`), recent pages,
//! and per-library pinned pages (`Ctrl+D`), persisted atomically in
//! `$XDG_STATE_HOME/delve/pins`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use delve::depth;
use delve::search::SearchIndex;

use super::find_go::GoRow;
use super::{Modal, Scene, HISTORY};
use crate::graph::Graph;

/// Cached query rows and full match ID set for `Ctrl+K` (`Mode::Go`) and map `FIND_FADE`.
pub(super) struct CachedGoQuery {
    pub(super) sig: u64,
    pub(super) query: String,
    pub(super) lens: Option<String>,
    pub(super) pins: Vec<String>,
    pub(super) rows: Vec<GoRow>,
    pub(super) all_ids: HashSet<String>,
}

/// Lazily built per-graph search index and last-query cache (lives inside `NavState`).
#[derive(Default)]
pub(super) struct SearchCache {
    pub(super) gen: u64,
    pub(super) index: Option<(u64, SearchIndex)>,
    pub(super) last: Option<CachedGoQuery>,
    #[cfg(test)]
    pub(super) evals: usize,
}

/// Max recent visited pages remembered in memory.
const RECENT_MAX: usize = 32;
/// Max non-pinned recent pages shown in empty `Ctrl+K`.
pub(super) const RECENT_SHOW: usize = 12;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// The trail round the die: the chain above the page last drawn (None
/// before the first), and when each joining name began to slide in. One
/// field on `Scene` (polish 5d, to keep it under its field cap).
#[derive(Default)]
pub(super) struct Trail {
    pub(super) seen: Option<Vec<String>>,
    pub(super) slides: std::collections::HashMap<String, Instant>,
}

/// Grouped navigation state on `Scene` (keeps `Scene` under its field cap).
pub(super) struct NavState {
    pub(super) down: depth::Down,
    pub(super) depth_wheel: f32,
    pub(super) forward: Vec<String>,
    pub(super) recent: Vec<String>,
    pub(super) pins: Vec<String>,
    pub(super) pins_path: PathBuf,
    pub(super) search: RefCell<SearchCache>,
}

impl NavState {
    /// Loads pins for `dir` from `pins_path`.
    pub(super) fn with_pins_path(dir: &Path, graph: &Graph, pins_path: PathBuf) -> Self {
        let pins = load_pins(&pins_path, &library_key(dir), graph);
        NavState {
            down: depth::Down::default(),
            depth_wheel: 0.0,
            forward: Vec::new(),
            recent: Vec::new(),
            pins,
            pins_path,
            search: RefCell::new(SearchCache::default()),
        }
    }

    /// Drops the cached search index and query results after a graph reload.
    pub(super) fn invalidate_search(&mut self) {
        let cache = self.search.get_mut();
        cache.gen = cache.gen.wrapping_add(1);
        cache.index = None;
        cache.last = None;
    }

    /// Records a visited page ID at the front of `recent` (deduplicated, bounded).
    pub(super) fn record_visit(&mut self, id: &str) {
        if id.is_empty() {
            return;
        }
        self.recent.retain(|x| x != id);
        self.recent.insert(0, id.to_string());
        self.recent.truncate(RECENT_MAX);
    }

    pub(super) fn clear_forward(&mut self) {
        self.forward.clear();
    }

    pub(super) fn push_forward(&mut self, id: String) {
        self.forward.push(id);
        if self.forward.len() > HISTORY {
            self.forward.remove(0);
        }
    }

    pub(super) fn pop_forward(&mut self) -> Option<String> {
        self.forward.pop()
    }
}

/// Canonical library directory key used in the shared `pins` file.
pub(super) fn library_key(dir: &Path) -> String {
    fs::canonicalize(dir)
        .unwrap_or_else(|_| dir.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

/// Loads pinned IDs for `lib_key` from `path`, ignoring missing/corrupted files
/// and IDs that no longer exist in `graph`.
pub(super) fn load_pins(path: &Path, lib_key: &str, graph: &Graph) -> Vec<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let Some((dir_col, id_col)) = line.split_once('\t') else {
            continue;
        };
        let id = id_col.trim();
        if dir_col == lib_key && !id.is_empty() && graph.thoughts.contains_key(id) && !out.iter().any(|p| p == id) {
            out.push(id.to_string());
        }
    }
    out
}

/// Atomically updates `lib_key`'s pins in `path`, preserving every other library's lines.
pub(super) fn save_pins(path: &Path, lib_key: &str, pins: &[String]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("can't make {}: {e}", parent.display()))?;
    }
    let mut kept: Vec<String> = Vec::new();
    if let Ok(existing) = fs::read_to_string(path) {
        for line in existing.lines() {
            if let Some((dir_col, id_col)) = line.split_once('\t') {
                if dir_col != lib_key && !dir_col.is_empty() && !id_col.trim().is_empty() {
                    kept.push(line.to_string());
                }
            }
        }
    }
    for id in pins {
        if !id.is_empty() && !id.contains('\t') && !id.contains('\n') {
            kept.push(format!("{lib_key}\t{id}"));
        }
    }
    let mut text = kept.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    atomic_replace(path, &text)
}

fn atomic_replace(path: &Path, text: &str) -> Result<(), String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(".{name}.{}.{seq}.new", std::process::id()));
    fs::write(&tmp, text).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("can't write {}: {e}", path.display())
    })?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("can't write {}: {e}", path.display())
    })
}

impl Scene {
    /// Overrides the pins persistence file and reloads pins for this library (tests).
    #[cfg(test)]
    pub fn set_pins_path(&mut self, path: PathBuf) {
        self.nav.pins = load_pins(&path, &library_key(&self.dir), &self.graph);
        self.nav.pins_path = path;
    }

    /// True if `id` is currently pinned in this library.
    pub fn is_pinned(&self, id: &str) -> bool {
        self.nav.pins.iter().any(|p| p == id)
    }

    /// Existing pinned page IDs for this library, in pin order.
    pub fn pinned_ids(&self) -> Vec<String> {
        self.nav
            .pins
            .iter()
            .filter(|id| self.graph.thoughts.contains_key(id.as_str()))
            .cloned()
            .collect()
    }

    /// Recently visited existing page IDs excluding current focus and already-pinned IDs (up to 12).
    pub fn recent_ids(&self) -> Vec<String> {
        self.nav
            .recent
            .iter()
            .filter(|id| id.as_str() != self.focus && !self.is_pinned(id) && self.graph.thoughts.contains_key(id.as_str()))
            .take(RECENT_SHOW)
            .cloned()
            .collect()
    }

    /// Pins or unpins the currently focused page (`Ctrl+D`), persisting to `$XDG_STATE_HOME/delve/pins`.
    pub fn toggle_pin(&mut self) {
        let Some(thought) = self.graph.get(&self.focus) else {
            return;
        };
        let id = thought.id.clone();
        let title = thought.title.clone();
        let mut next = self.nav.pins.clone();
        let now_pinned = if let Some(pos) = next.iter().position(|p| p == &id) {
            next.remove(pos);
            false
        } else {
            next.push(id);
            true
        };
        if self.dry.is_none() {
            if let Err(err) = save_pins(&self.nav.pins_path, &library_key(&self.dir), &next) {
                self.say(err, true);
                return;
            }
        }
        self.nav.pins = next;
        let verb = if now_pinned { "Pinned" } else { "Unpinned" };
        self.say(format!("{verb} {title}"), false);
    }

    /// Pins `id` in memory without touching disk (for headless shot harness `--pin`).
    pub fn pin_in_memory(&mut self, id: &str) -> bool {
        if !self.graph.thoughts.contains_key(id) {
            return false;
        }
        if !self.is_pinned(id) {
            self.nav.pins.push(id.to_string());
        }
        true
    }

    /// Step back through navigation history, pushing current focus onto the forward stack.
    pub fn back(&mut self, now: Instant) {
        if !self.end_edit() {
            return;
        }
        while let Some(previous) = self.history.pop() {
            if self.graph.thoughts.contains_key(&previous) && previous != self.focus {
                let current = self.focus.clone();
                self.go_zooming(&previous, now, false, true);
                if self.focus == previous {
                    self.nav.push_forward(current);
                }
                return;
            }
        }
        let msg = if self.can_go_up() {
            "No visit history yet; press − to climb up a level"
        } else {
            "No visit history to go back to yet"
        };
        self.say(msg.into(), false);
    }

    /// Step forward through history undone by `back()` (`Alt+Right` / mouse-forward).
    pub fn forward(&mut self, now: Instant) {
        if !self.end_edit() {
            return;
        }
        while let Some(next) = self.nav.pop_forward() {
            if self.graph.thoughts.contains_key(&next) && next != self.focus {
                let current = self.focus.clone();
                self.history.push(current);
                if self.history.len() > HISTORY {
                    self.history.remove(0);
                }
                self.go_zooming(&next, now, false, false);
                return;
            }
        }
    }

    /// Ctrl+wheel over the die: wheel up goes down a level (in), wheel down
    /// up one (out). `lines` > 0 is the wheel turning down. False when the
    /// pointer isn't over the die (the wheel does what it always does).
    pub fn depth_wheel(&mut self, x: f32, y: f32, lines: f32, now: Instant) -> bool {
        let (x, y) = (x / self.scale, y / self.scale);
        if !self.layout.die.contains(x, y) || self.modal_is_open(Modal::Find) {
            return false;
        }
        if self.zooming(now) || self.nav.depth_wheel.signum() != lines.signum() {
            self.nav.depth_wheel = 0.0;
        }
        if self.zooming(now) {
            return true;
        }
        self.nav.depth_wheel += lines;
        if self.nav.depth_wheel >= 1.0 {
            self.nav.depth_wheel = 0.0;
            self.level_up(now);
        } else if self.nav.depth_wheel <= -1.0 {
            self.nav.depth_wheel = 0.0;
            self.level_down(now);
        }
        true
    }
}

#[cfg(test)]
#[path = "nav_tests.rs"]
mod tests;
