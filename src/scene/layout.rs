//! Laying out the die: the layout settings (`layout.toml`) and `relayout`,
//! which places the sides and the panes for the window's size.

use super::*;

impl Scene {
    /// Replaces `layout_cfg` on a newly constructed scene and re-lays out.
    #[cfg(test)]
    pub fn with_layout_cfg(mut self, cfg: delve::layout::LayoutConfig) -> Self {
        self.apply_layout_cfg(cfg);
        self
    }

    /// Applies a new declarative [`delve::layout::LayoutConfig`] and re-lays out.
    pub fn apply_layout_cfg(&mut self, cfg: delve::layout::LayoutConfig) {
        self.layout_cfg = cfg;
        self.relayout();
        self.settle_keys();
    }

    fn layout_opts(&self, notes_min: f32) -> plex::LayoutOpts {
        let side_placement = match self.layout_cfg.side_placement {
            delve::layout::SidePlacement::Right | delve::layout::SidePlacement::Window => plex::SidePlacement::Right,
            delve::layout::SidePlacement::Left => plex::SidePlacement::Left,
            delve::layout::SidePlacement::Hidden => {
                if self.side_pane_needs_column() || (self.edit.is_some() && self.page_mode.is_none()) {
                    plex::SidePlacement::Right
                } else {
                    plex::SidePlacement::Hidden
                }
            }
        };
        let board_mode = match self.layout_cfg.board_mode {
            delve::layout::BoardMode::Docked => plex::BoardMode::Docked,
            delve::layout::BoardMode::Folded => plex::BoardMode::Folded,
            delve::layout::BoardMode::Hidden => plex::BoardMode::Hidden,
        };
        let card_density = match self.layout_cfg.card_density {
            delve::layout::CardDensity::Compact => plex::CardDensity::Compact,
            delve::layout::CardDensity::Normal => plex::CardDensity::Normal,
            delve::layout::CardDensity::Roomy => plex::CardDensity::Roomy,
        };
        plex::LayoutOpts {
            side_placement,
            side_pane_width: self.layout_cfg.side_pane_width as f32,
            show_key_bar: self.layout_cfg.show_key_bar,
            panel_expanded: !self.panel_is_slim(),
            show_top_bar: self.layout_cfg.show_top_bar,
            board_mode,
            card_density,
            notes_min,
            show_legend: self.key,
        }
    }

    pub fn relayout(&mut self) {
        // (Asked while drawing the page window: laid out at the main
        // window's scale, as always.)
        if self.on_page.is_some() {
            return self.off_page(Self::relayout);
        }
        // The UI size the window holds (`sizes.rs`: by the window alone).
        // A new zoom leaves some sizes as they were (reading text, words the
        // 12 px floor lifts), so the drawn text, kept by size, is forgotten:
        // it was measured at the old zoom.
        let was = self.scale;
        self.ui_k = self.ui_fit();
        self.scale = self.window_scale * self.ui_k;
        if self.scale != was {
            self.forget_drawn();
        }
        if !self.graph.thoughts.contains_key(&self.focus) {
            self.focus = self.graph.home_id().to_string();
        }
        // The old chain is the way in: kept while it holds.
        self.path = depth::path(&self.graph, &self.focus, &self.path);
        // The selected page is never folded away (`fold.rs`); where the
        // fold changes a bus, the selection follows its page.
        let was = match self.selection {
            Selection::Cell(group, index) => self.list(group).get(index).map(|n| (group, n.id.clone())),
            Selection::Center => None,
        };
        if let Some((_, id)) = was.as_ref().filter(|(_, id)| id != fold::FOLD_ID) {
            self.fold.kept.insert(id.clone());
        }
        let had_fold = was.as_ref().is_some_and(|(group, _)| self.list(*group).iter().any(|n| n.id == fold::FOLD_ID));
        self.neighbours = self.graph.neighbours(&self.focus);
        // For first, then plain, then against; the order within each stays.
        self.neighbours.children.sort_by_key(|n| stance_rank(n.stance));
        let folded_before = self.fold.folded.clone();
        self.fold_buses();
        if let Some((group, id)) = &was {
            if had_fold || self.list(*group).iter().any(|n| n.id == fold::FOLD_ID) {
                // The fold cell gone from under the selection (A, or an
                // accept left fewer than 2): the first page it held, else the centre.
                let first = folded_before[Group::ALL.iter().position(|g| g == group).unwrap_or(0)].first().cloned();
                let find = |want: &str| self.list(*group).iter().position(|n| n.id == want);
                self.selection = match (find(id), id == fold::FOLD_ID) {
                    (Some(index), _) => Selection::Cell(*group, index),
                    (None, true) => first.as_deref().and_then(find).map_or(Selection::Center, |index| Selection::Cell(*group, index)),
                    (None, false) => self.selection,
                };
            }
        }
        // A page that appears around this one while you watch (an agent
        // wrote it, or you added it, or its fold opened): its trace draws
        // in. Not on a new page.
        let ids: HashSet<String> = Group::ALL.iter().flat_map(|g| self.list(*g).iter().filter(|n| n.id != fold::FOLD_ID).map(|n| n.id.clone())).collect();
        if let Some((focus, seen)) = &self.die_seen {
            if *focus == self.focus && self.signals_traces_on() {
                let now = crate::clock::now();
                for id in ids.difference(seen) {
                    self.drawing_in.insert(id.clone(), now);
                }
            }
        }
        self.die_seen = Some((self.focus.clone(), ids));
        let n = &self.neighbours;
        let count = |stance: Stance| n.children.iter().filter(|c| c.stance == stance).count();
        let mut counts = Counts { parents: n.parents.len(), jumps: n.jumps.len(), children: n.children.len(), siblings: n.siblings.len(), for_: count(Stance::For), against: count(Stance::Against), ..Counts::default() };
        counts.kid_h = self.kid_height();
        let title = self.thought().title.clone();
        // The side panel's heading wraps the whole title (up to 4 lines).
        // (Titles as the look sets them: `titled`.)
        let (head_look, hub_look) = (self.titled(draw::LOOK_HEAD), self.titled(draw::LOOK_HUB_TITLE));
        counts.head_lines = self.title_lines(&title, head_look, self.side_w() - 40.0, plex::HEAD_LINES);
        // The hub is as wide as its title or the line under it, whichever
        // is wider (past the widest, the title wraps to a second line).
        let parts: Vec<String> = self.center_parts().into_iter().map(|(p, _)| p).collect();
        let meta_w = parts.iter().map(|p| self.measure_logical(p, draw::LOOK_HUB_WORDS)).sum::<f32>() + 12.0 * parts.len().saturating_sub(1) as f32;
        let mut title_w = self.measure_logical(&title, hub_look).max(meta_w);
        let (w, h) = self.logical();
        let board_h = self.board_height();
        // What has the notes' place sets their least height and whether
        // it takes This link's place (`side_pane.rs`).
        let room = self.side_pane_room();
        // (LIKE THIS open in a window with no side panel takes the text's place.)
        let notes_min = self.like_notes_min(room.notes_min);
        // The explainer player has the side panel for its frame, at the
        // width the frame's height gives it (`plex::layout_player`).
        let (player, scroll, key) = (room.player, self.scroll, self.key);
        // With the page window open (`page_window.rs`), the side panel is
        // there, at its size, and the map has the main window's width.
        let page = self.page_logical().filter(|_| !room.in_main());
        let opts = self.layout_opts(notes_min);
        let lay = |counts: Counts, hub_w: f32| match page {
            _ if player => plex::layout_player(w, h, counts, hub_w, scroll, key),
            Some((pw, ph)) => plex::with_page_with(
                plex::layout_map_with_opts(w, h, counts, hub_w, scroll, opts),
                pw,
                ph,
                counts.head_lines,
                board_h,
                opts.board_mode,
            ),
            None => plex::layout_with_opts(w, h, counts, hub_w, scroll, board_h, opts),
        };
        self.layout = lay(counts, title_w + draw::HUB_PAD);
        // The look's mark at a full-size hub's left (a compact one has none),
        // the words after it: lay out again with the hub that much wider.
        // (Whether the die is compact doesn't depend on the hub's width.)
        let mark = self.hub_mark_room();
        if mark > 0.0 {
            title_w += mark;
            self.layout = lay(counts, title_w + draw::HUB_PAD);
        }
        // A title longer than two lines at the hub's width: lay out again
        // with the hub grown to hold it (its width doesn't change).
        if !self.layout.compact {
            let lines = self.title_lines(&title, hub_look, self.layout.hub.w - draw::HUB_ROOM - self.hub_mark_room(), plex::HUB_LINES);
            if lines > 2 {
                counts.hub_lines = lines;
                self.layout = lay(counts, title_w + draw::HUB_PAD);
            }
        }
        // The settings take This link's place too (Nov 29 2026): they have
        // the keys, so its switches can't be used, and seven rows don't fit
        // the notes' place alone even at 100% on a 2560 × 1400 screen. What's
        // running stays (it's live).
        // HEALTH too (Nov 29 2026), as it has the keys the same way.
        if room.desk {
            if let Some(desk) = self.layout.desk.take() {
                self.layout.notes.h = desk.bottom() - self.layout.notes.y;
            }
        }
        // HEALTH has the whole column under the title:
        // What's running folds to one line at its foot, as a short
        // window's board does. Esc lays out again and gives it back.
        // A page window too short for What's running's cards (the
        // smallest, 480 tall): it folds to its title, as the user's fold does,
        // so the cards don't draw over the rows under them. The page window
        // only: the main window's side panel is as before.
        self.board.board_squeezed = self.layout_cfg.board_mode == delve::layout::BoardMode::Docked
            && self.layout.pane_out
            && self.layout.board.h > 0.0
            && self.layout.board.h + 0.5 < board_h;
        if self.layout.board.h > 0.0 && self.board_folded() {
            let board = self.layout.board;
            let h = plex::BOARD_FOLD_H.min(board.h);
            self.layout.board = Rect::new(board.x, board.bottom() - h, board.w, h);
            self.layout.notes.h = (self.layout.board.y - self.layout.notes.y).max(0.0);
        } else if self.layout.board.h > 0.0 && self.board_collapsed() {
            // Folded to its title by the cards go, the
            // title, DONE, sync and review stay, at the column's foot; This
            // link moves down by what it gave, and the notes take the room.
            let board = self.layout.board;
            let h = plex::BOARD_COLLAPSED_H.min(board.h);
            let freed = board.h - h;
            self.layout.board = Rect::new(board.x, board.bottom() - h, board.w, h);
            if let Some(desk) = self.layout.desk.as_mut() {
                desk.y += freed;
            }
            self.layout.notes.h += freed;
        }
        // LIKE THIS: its section from the notes' foot (`like_this.rs`).
        self.like_layout();
        self.page_mode_layout(); // Page mode: its columns in the die's place (`page_mode.rs`).
        self.home_strip_measure();
        for (i, group) in Group::ALL.iter().enumerate() {
            self.scroll[i] = self.layout.group(*group).map(|g| g.first_row).unwrap_or(0);
        }
        // A selection on a side that went away, or that this size hides (the
        // hub-only die with the chat open), goes back to the centre.
        if let Selection::Cell(group, index) = self.selection {
            if index >= self.list(group).len() || self.layout.hidden.iter().any(|(g, _)| *g == group) {
                self.selection = Selection::Center;
            }
        }
        // An open debrief has the window (`debrief_pane/screen.rs`).
        self.debrief_screen_layout();
        self.covered_said_goes();
        // A view this window no longer holds closes, saying why (7.6b-2).
        self.cover_relayout();
    }
}
