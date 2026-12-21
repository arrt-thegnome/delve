//! The agents board's bookkeeping (What's running, the run log, the cost
//! and sync lamps; refactor 3e): the research agents, their finished
//! runs and records, and what the board last showed, as one field on
//! `Scene` (`Scene::board`). The board's code stays where it was
//! (`board_runs.rs`, `buttons.rs`, `draw/board.rs` and `draw/board_rows.rs`,
//! `runlog.rs`, `scene/cost.rs`, `bar.rs`; split 1a moved the first two out
//! of `scene.rs`, split 1c the board's drawing out of `draw.rs`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::SyncPad;
use crate::agents::{self, Agents, Record};

/// Where a `Scene` reads and writes its per-user state files. Under
/// `#[cfg(test)]` without an explicit `delve::state::set_home` override,
/// every path lands in a sibling `{dir}.state` folder (removed automatically
/// by `TestDir::drop`) so unit tests can never read or overwrite the user's
/// live `~/.local/state/delve/*` files.
pub(super) struct ScenePaths {
    pub palette: PathBuf,
    pub settings: PathBuf,
    pub pulse: PathBuf,
    pub lens: PathBuf,
    pub unsaved: PathBuf,
    pub pins: PathBuf,
    pub agents: PathBuf,
    /// HUNCHES' sort fixes and drops (`delve::hunches::file`).
    pub hunches: PathBuf,
}

impl ScenePaths {
    pub(super) fn for_dir(dir: &Path) -> Self {
        #[cfg(test)]
        if !delve::state::is_overridden() {
            let base = match (dir.parent(), dir.file_name()) {
                (Some(parent), Some(name)) => parent.join(format!("{}.state", name.to_string_lossy())),
                _ => dir.join(".delve-test-state"),
            };
            return ScenePaths {
                palette: base.join("palette"),
                settings: base.join("settings"),
                pulse: base.join("pulse"),
                lens: base.join("lens"),
                unsaved: base.join("unsaved"),
                pins: base.join("pins"),
                agents: base.join("agents"),
                hunches: base.join("hunches"),
            };
        }
        let _ = dir;
        ScenePaths {
            palette: crate::theme::state_file(),
            settings: crate::settings::settings_file(),
            pulse: crate::motion::pulse_file(),
            lens: super::lens_file(),
            unsaved: crate::editor::unsaved_dir(),
            pins: delve::state::home().join("delve").join("pins"),
            agents: agents::default_root(),
            hunches: delve::hunches::file(),
        }
    }
}

/// The agents board's state (`Scene::board`).
pub struct AgentsBoard {
    /// Research agents (their cards are rows on the board).
    pub agents: Agents,
    /// Finished runs' records for their cards, read when the agents are
    /// polled. Keep all and put back read their own, fresh.
    pub records: HashMap<String, Record>,
    /// Every finished run, closed ones too (`Agents::history`), read when
    /// the log opens and when the board's cards change.
    pub runs: Vec<agents::Card>,
    /// The estimated model cost so far, today and since the window opened
    /// (`cost.rs`, `scene/cost.rs`). Its ledger is None until the window
    /// (or a shot asked for it) sets it: tests read nothing.
    pub cost: crate::cost::Board,
    /// Sync, as the window last heard.
    pub sync: SyncPad,
    /// The board's cards (id, running) when `runs` was last read.
    pub(super) runs_board: Option<Vec<(String, bool)>>,
    /// Runs seen running this session: one that finishes says so.
    pub(super) running_seen: HashSet<String>,
    /// The page window is too short for What's running's cards: folded to
    /// its title (`relayout`, `board_collapsed`).
    pub(super) board_squeezed: bool,
    /// Active `--fresh` new-user test sandbox root, if running in test mode.
    pub fresh_sandbox: Option<PathBuf>,
    /// Clicking the top-bar library chip asks `App` to open the Library Hub.
    pub want_library_hub: bool,
    /// Enter on the add box's LOOK UP row asks `App` to look up a DOI or
    /// ISBN off the loop (`take_lookup`, 10.10a-2b).
    pub(super) want_lookup: Option<super::add_lookup::LookupRequest>,
}

impl AgentsBoard {
    /// What `Scene::new` starts with: the agents rooted at `root` over the
    /// library `dir`, no runs read yet, and a cost board with no ledger.
    pub(super) fn new(root: PathBuf, dir: PathBuf) -> Self {
        let agents = Agents::new(root.clone(), dir);
        AgentsBoard {
            agents,
            records: HashMap::new(),
            runs: Vec::new(),
            cost: crate::cost::Board::new(None, root, agents::now()),
            sync: SyncPad::default(),
            runs_board: None,
            running_seen: HashSet::new(),
            board_squeezed: false,
            fresh_sandbox: None,
            want_library_hub: false,
            want_lookup: None,
        }
    }
}
