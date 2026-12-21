//! The review list (Ctrl+R, `Mode::Review`; rows from `review.rs`): opening
//! it, its rows, and what Enter, Delete and Tab do to the chosen row. Moved
//! out of `scene.rs` in Polish 9.5a (Dec 8 2026), behaviour unchanged; its
//! bookkeeping is `ReviewState` (`review_state.rs`), its keys and drawing
//! `find.rs`. Since 9.5a its RUN keys and the map following ↑↓ are
//! `review_runs.rs`, and the grouping itself `review_sets.rs`, both
//! declared here (so `scene.rs` stays at its line cap).

use std::time::Instant;

use super::{write, Find, Group, Label, Mode, ReviewRow, Scene};

#[path = "review_runs.rs"]
mod review_runs;
#[path = "review_sets.rs"]
pub(super) mod review_sets;
pub(super) use review_sets::RunIndex;

impl Scene {
    // ---- the review list ----

    /// Closes `Modal::Find` and clears any focused review filter.
    pub(crate) fn close_find(&mut self) {
        self.find = None;
        self.review.review_filter = None;
    }

    /// Ctrl+R: every label an agent set that the user hasn't confirmed, and
    /// every page an agent made that waits for Keep.
    pub fn start_review(&mut self) {
        self.review.open();
        self.review.review_filter = None;
        self.review_filled.clear();
        self.health_unask();
        self.modal_close(super::Modal::Status);
        self.find = Some(Find::new(Mode::Review));
    }

    /// Focused Review Queue (`delve://review?pages=...`): opens `Mode::Review`
    /// limited to rows where `page` or `other` is in `pages` (or full queue
    /// when `pages` is empty). Never confirms anything automatically.
    pub fn start_review_filtered(&mut self, pages: Vec<String>) {
        self.review.open();
        self.review_filled.clear();
        self.health_unask();
        let mut unique = Vec::new();
        for id in pages {
            if !unique.contains(&id) {
                unique.push(id);
            }
        }
        self.review.review_filter = (!unique.is_empty()).then_some(unique);
        self.modal_close(super::Modal::Status);
        self.find = Some(Find::new(Mode::Review));
    }

    /// Applies a validated inbound deep link (`delve://page/<id>` or
    /// `delve://review[?pages=...]`). Never confirms labels, writes pages,
    /// spends credits, or starts agent runs.
    pub fn apply_deep_link(&mut self, link: &delve::deeplink::DeepLink, now: Instant) {
        self.reload_if_changed();
        match link {
            delve::deeplink::DeepLink::Page { id, .. } => {
                if !self.end_edit() {
                    return;
                }
                self.close_settings();
                self.close_studio();
                self.close_files();
                self.close_doc_panes();
                self.health_unask();
                self.chat_call_off_close_ask();
                self.close_find();
                self.modal_close(super::Modal::Status);
                self.menu = None;
                self.picker = None;
                self.run_log = None;
                self.cover_back(now);
                if self.graph.thoughts.contains_key(id) {
                    self.go(id, now, false);
                } else {
                    self.say(format!("Page '{id}' not found"), true);
                }
            }
            delve::deeplink::DeepLink::Review { pages, .. } => {
                if !self.end_edit() {
                    return;
                }
                self.close_settings();
                self.close_studio();
                self.close_files();
                self.close_doc_panes();
                self.health_unask();
                // The review list takes the next Esc: the chat's close ask
                // goes, as for any other input.
                self.chat_call_off_close_ask();
                self.modal_close(super::Modal::Status);
                self.menu = None;
                self.picker = None;
                self.run_log = None;
                self.cover_back(now);
                if pages.is_empty() {
                    self.start_review();
                } else {
                    self.start_review_filtered(pages.clone());
                }
            }
        }
    }

    /// What waits, counted (`review::count_words`): "3 LABELS AN AGENT
    /// SET · 1 MERGE · 743 PAGES TO KEEP". `sep` goes between them.
    pub(super) fn review_count(rows: &[ReviewRow], sep: &str) -> String {
        crate::review::count_words(rows, sep)
    }

    /// Every waiting review row across the whole library (used for the top-bar
    /// `REVIEW N` badge, the board/panel indicators, and debrief counts).
    pub fn review_rows_all(&self) -> Vec<ReviewRow> {
        let mut rows = crate::review::rows(&self.graph);
        // A row confirmed in the open list is shown below as yours now, not
        // here (a confirmed label isn't an agent's any more anyway; a shot's
        // made-up confirmation writes nothing, so this keeps it from showing twice).
        rows.retain(|r| !self.review.review_done.contains(r));
        rows
    }

    /// The review list, grouped by page (in title order), a page's own
    /// label before its links'. Filtered to `review_filter` while a focused
    /// Review Queue is open. In RUN (G), in RUN's order, a folded run's
    /// rows left out.
    pub fn review_rows(&self) -> Vec<ReviewRow> {
        if self.review_by_run() {
            return self.review_lines().0;
        }
        self.review_rows_risk()
    }

    /// The list's rows in RISK order, filtered as `review_rows` says.
    fn review_rows_risk(&self) -> Vec<ReviewRow> {
        let mut rows = self.review_rows_all();
        if self.find.as_ref().is_some_and(|f| f.mode == Mode::Review) {
            if let Some(filter) = &self.review.review_filter {
                rows.retain(|r| {
                    filter.iter().any(|id| id == &r.page)
                        || r.other.as_deref().is_some_and(|o| filter.iter().any(|id| id == o))
                });
            }
        }
        rows
    }

    /// The review list's label and merge rows, without the pages waiting
    /// for Keep: what a debrief counts as agents' labels (always library-wide).
    pub fn review_label_rows(&self) -> Vec<ReviewRow> {
        let mut rows = self.review_rows_all();
        rows.retain(|r| !r.keep);
        rows
    }

    pub(super) fn review_chosen(&self) -> Option<ReviewRow> {
        let find = self.find.as_ref().filter(|f| f.mode == Mode::Review)?;
        if self.review_by_run() && self.review.on_older {
            return None;
        }
        let rows = self.review_rows();
        rows.get(find.chosen.min(rows.len().saturating_sub(1))).cloned()
    }

    /// After a row leaves the list, the chosen row stays on a real row, so
    /// the lit row, the header and the hint are the row Enter and Delete
    /// act on (review_chosen's fallback is never the only thing holding it).
    /// In RUN, OLDER RUNS stays chosen only while it's there, and is chosen
    /// when no row is left above it (Gemini's review, Dec 8 2026).
    pub(super) fn review_clamp(&mut self) {
        let (rows, lines) = self.review_lines();
        let older = lines.iter().any(|l| matches!(l, review_sets::Line::Head(review_sets::Heading::Older(_))));
        if let Some(find) = self.find.as_mut().filter(|f| f.mode == Mode::Review) {
            find.chosen = find.chosen.min(rows.len().saturating_sub(1));
        }
        self.review.on_older = older && (self.review.on_older || rows.is_empty());
    }

    /// Enter in the review list: confirms the chosen label. The list stays open.
    pub fn review_confirm(&mut self) {
        self.review_confirm_row();
        self.review_written();
    }

    pub(super) fn review_confirm_row(&mut self) {
        let Some(row) = self.review_chosen() else { return };
        if row.merge {
            // the user's merge: DROP's sources and links go to KEEP and DROP is
            // archived, as one undo step. It leaves the list with its page.
            let result = write::confirm_merge(&self.dir, &self.graph, &row.page);
            self.done(result);
            return;
        }
        if row.keep {
            // Keep, as Ctrl+Enter: the page stands. It leaves the list.
            let result = write::accept(&self.graph, &row.page);
            self.done(result);
            return;
        }
        let old = row.other.as_ref().and_then(|other| self.trace_between(&row.page, other));
        let result = match &row.other {
            None => write::confirm_label(&self.graph, &row.page),
            Some(other) => write::confirm_link_label(&self.graph, &row.page, other),
        };
        // The guard lifts and the switch flips: it stays in the list as
        // "yours now" until the list closes.
        if self.done(result) {
            if let Some(other) = &row.other {
                self.relabelled(&row.page, other, old);
            }
            if self.signals_traces_on() {
                self.review_filled.insert((row.page.clone(), row.other.clone()), crate::clock::now());
            }
            self.review.review_done.push(row);
        }
    }

    /// Delete in the review list: takes the chosen label away (unlabelled).
    /// On a page row, puts the page back, as the phone's Put back (a page
    /// an agent made goes to the archive).
    pub fn review_remove(&mut self) {
        self.review_remove_row();
        self.review_written();
    }

    pub(super) fn review_remove_row(&mut self) {
        let Some(row) = self.review_chosen() else { return };
        if row.keep {
            let result = write::put_back_page(&self.dir.clone(), &self.graph, &self.board.agents, &row.page).map(|(change, archived)| {
                if archived && self.focus == row.page {
                    self.go_home(crate::clock::now(), false);
                }
                change
            });
            self.done(result);
            return;
        }
        let result = match &row.other {
            _ if row.merge => write::remove_merge(&self.graph, &row.page),
            None => write::set_label(&self.graph, &row.page, Label::None),
            Some(other) => write::set_link_label(&self.graph, &row.page, other, Label::None),
        };
        self.done(result);
    }

    /// Tab in the review list: closes it and goes to the page, with a
    /// link's other end selected.
    pub fn review_go(&mut self, now: Instant) {
        let Some(row) = self.review_chosen() else { return };
        self.close_find();
        // The arrows may already have centred this page. Tab and a click
        // still enter its debrief stop and count the visit.
        self.go(&row.page, now, true);
        if let Some(other) = &row.other {
            for group in [Group::Parents, Group::Children, Group::Jumps] {
                if self.select(group, other) {
                    break;
                }
            }
        }
    }
}

