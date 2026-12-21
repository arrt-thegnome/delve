//! The review list's bookkeeping (Ctrl+R, `review.rs`; refactor 3e): what
//! it has confirmed while open, as one field on `Scene` (`Scene::review`).
//! The list's code is in `review_list.rs` and `find.rs`; its rows' fade-in
//! (`Scene::review_filled`) is a map-motion timer and stays on `Scene`.
//! Since Polish 9.5a (Dec 8 2026) also its RUN grouping: the order, the
//! runs' records, the OLDER RUNS fold and ⇧Delete's ask.

use super::ReviewRow;
use crate::agents::Record;

/// The review list's state (`Scene::review`).
#[derive(Default)]
pub(super) struct ReviewState {
    /// Labels confirmed while the review list is open: "yours now".
    pub(super) review_done: Vec<ReviewRow>,
    /// Optional focused Review Queue page filter (`delve://review?pages=...`).
    /// Cleared on `start_review()` (`Ctrl+R`) and whenever `Modal::Find` closes.
    pub(super) review_filter: Option<Vec<String>>,
    /// G: the list grouped by run (RUN), else by risk (RISK, as it opens).
    pub(super) by_run: bool,
    /// Every run's record, newest first: read when G switches to RUN and
    /// again after a write from the list (`review_reread`), never per frame.
    pub(super) runs: Vec<Record>,
    /// Which run claims each label, page and merge mark, built with `runs`.
    pub(super) index: super::review_list::RunIndex,
    /// The library's stamp when `runs` was read: a reload since (a run
    /// that ended while the list was open) reads them again.
    pub(super) seen: Option<(Option<std::time::SystemTime>, usize)>,
    /// OLDER RUNS opened (Space on its heading); folded each time the list opens.
    pub(super) older_open: bool,
    /// The OLDER RUNS heading is chosen (↑↓ stop on it), not a row.
    pub(super) on_older: bool,
    /// The run a first ⇧Delete asked about; the next ⇧Delete on it puts it
    /// back, any other key calls it off.
    pub(super) asked: Option<String>,
    /// The map has followed ↑↓ since the list opened: later moves aren't
    /// remembered in Back's history, so one Back returns to where it opened.
    pub(super) followed: bool,
    /// A shot's made-up runs (`--review-group run`): never read again.
    pub(super) made_up: bool,
    /// The review list's link rows drawn last frame: each end's name as cut
    /// to fit (tests).
    #[cfg(test)]
    pub(super) review_names: Vec<(String, String)>,
}

impl ReviewState {
    /// A fresh list: RISK, folded, nothing asked, nothing followed.
    pub(super) fn open(&mut self) {
        self.review_done.clear();
        self.by_run = false;
        self.runs.clear();
        self.index = Default::default();
        self.seen = None;
        self.older_open = false;
        self.on_older = false;
        self.asked = None;
        self.followed = false;
        self.made_up = false;
    }
}
