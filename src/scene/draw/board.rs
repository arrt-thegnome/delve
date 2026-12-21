//! What's running's frame: where the board goes, its title, and its folds
//! (open, folded to one line, collapsed); the cards are `board_rows.rs`.

use super::*;

impl Scene {
    /// "What's running": agents on their cores, sync, review and anything
    /// unsaved. In the side panel, or along the bottom of a narrow window.
    pub(in crate::scene) fn board_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let r = self.layout.board;
        if r.h <= 0.0 {
            return Vec::new();
        }
        let mut quads = self.look().board(&self.ctx(), r);
        if self.layout.side.is_some() {
            quads.extend(self.board_wide(gpu, r));
        } else {
            quads.extend(self.board_narrow(gpu, r));
        }
        quads
    }

    /// True while What's running is folded to one line in the side panel:
    /// HEALTH has the column. Not in a window with no
    /// side panel (B's box keeps its board) or under the player.
    pub(in crate::scene) fn board_folded(&self) -> bool {
        self.side_pane_board() == side_pane::Board::Folded
    }

    /// True while the user has folded What's running to its title line (a
    /// click on its title, or Tab to it and Space; kept in the settings as
    /// `folded: board`). In the side panel only (the narrow board has no
    /// title), and not while HEALTH folds it its own way.
    /// Also while the page window is too short for its cards.
    pub(in crate::scene) fn board_collapsed(&self) -> bool {
        self.layout.board.h > 0.0
            && self.layout_cfg.board_mode == delve::layout::BoardMode::Docked
            && (self.settings.folded.is(crate::settings::Fold::Board) || self.board.board_squeezed)
            && self.layout.side.is_some()
            && self.side_pane_board() == side_pane::Board::Shown
    }

    /// Can What's running's title take the keys (Tab from the notes)? Its
    /// title shows: the side panel, not under HEALTH or the player.
    pub(in crate::scene) fn board_title_shown(&self) -> bool {
        self.layout.board.h > 0.0
            && self.layout_cfg.board_mode == delve::layout::BoardMode::Docked
            && self.layout.side.is_some()
            && self.side_pane_board() == side_pane::Board::Shown
    }

    /// A click on What's running's title, or Space on it: folds the board
    /// to that line, or opens it again. A cut; kept in the settings.
    /// While a page window too short for the cards keeps it folded, the
    /// setting isn't flipped (the user couldn't see it change): it says why.
    pub fn toggle_board_fold(&mut self) {
        if self.board.board_squeezed {
            self.say(BOARD_SQUEEZED.into(), false);
            return;
        }
        let fold = crate::settings::Fold::Board;
        let now_folded = !self.settings.folded.is(fold);
        self.settings.folded.set(fold, now_folded);
        self.relayout();
        let word = if now_folded { "Folded What's running to its title · a click on it opens it" } else { "Opened What's running · a click on its title folds it" };
        self.keep_settings_still(word, true);
    }

    /// The board's title line: ▾ or ▸, the words, and Space at the right
    /// (lit while Tab has given the title the keys, dimmed, not hidden,
    /// while it hasn't). The line is a button that folds or opens it.
    /// `words` already in the look's label case. Returns its quads.
    fn board_title(&mut self, gpu: &Gpu, r: Rect, words: &str, open: bool, colour: Rgb) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let keys = self.board_has_keys();
        let line = Rect::new(r.x + 8.0, r.y + 4.0, r.w - 16.0, plex::BOARD_ROW);
        if keys {
            let (look, c) = (self.look(), self.ctx());
            quads.extend(look.row_lit(&c, line));
            quads.extend(look.setting_row(&c, Rect::new(line.x, line.y + 2.0, 3.0, line.h - 4.0)));
        }
        let face = self.label_face(LOOK_TAG);
        let key_word = self.label("SPACE");
        let key = self.text(gpu, &key_word, LOOK_KEY);
        let probe = self.text(gpu, words, face);
        let cy = line.y + line.h / 2.0;
        let x = r.x + 20.0;
        let mark_w = self.fold_mark(&mut quads, x, cy, open, self.label_colour());
        let room = (r.right() - 16.0 - key.w - 12.0 - (x + mark_w + 6.0)).max(0.0);
        let (shown, _) = self.fitted(gpu, words, face, room);
        self.put(&mut quads, &shown, x + mark_w + 6.0, cy - probe.h / 2.0, colour, 1.0);
        self.put(&mut quads, &key, r.right() - 16.0 - key.w, cy - key.h / 2.0, if keys { t.ink2 } else { t.dim }, 1.0);
        self.button(line, Button::BoardFold);
        quads
    }

    /// What's running folded to its title line by the user: ▸, what's running
    /// (a running agent still says so in words, in brighter ink), and
    /// Space; the title line opens it again. Under it DONE, sync and
    /// review (or notes not saved) stay as ever: only the cards fold.
    fn board_collapsed_row(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let running: Vec<agents::Card> = self.board.agents.cards.iter().filter(|c| c.state == State::Running).cloned().collect();
        let words = match running.first() {
            None => "WHAT'S RUNNING · NOTHING RUNNING".to_string(),
            Some(card) => {
                let mode = match &card.mode {
                    RunMode::Free => "AGENT",
                    RunMode::Expand => "EXPAND",
                    RunMode::Ask { .. } => "ASK",
                    RunMode::Garden => "GARDEN",
                    RunMode::Hunt => "HUNT",
                };
                let more = if running.len() > 1 { format!(" · +{} MORE", running.len() - 1) } else { String::new() };
                format!("WHAT'S RUNNING · {} RUNNING · {mode}{more}", running.len())
            }
        };
        let words = self.heading_label(&words);
        let colour = if running.is_empty() { self.label_colour() } else { t.ink };
        let mut quads = self.board_title(gpu, r, &words, false, colour);
        let y = r.y + BOARD_HEAD;
        let row = Rect::new(r.x + 20.0, y, r.w - 40.0, plex::BOARD_ROW);
        quads.extend(self.done_row(gpu, row));
        quads.extend(self.status_rows(gpu, Rect::new(r.x + 20.0, y + plex::BOARD_ROW, r.w - 40.0, 2.0 * plex::BOARD_ROW)));
        quads
    }

    /// The side panel's board folded to one line, as a short window's is:
    /// what's running (a running agent says so in words, and is a button
    /// to its card), and on the right DONE · N TODAY · CTRL+H.
    fn board_folded_row(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let row = plex::BOARD_ROW;
        let (x, y) = (r.x + 20.0, r.y + (r.h - row) / 2.0);
        // Done today, on the right.
        let (word, today) = self.done_words();
        let word = self.label(&word);
        let (done, _) = self.fitted(gpu, &word, LOOK_TAG, r.w * 0.5);
        let dx = r.right() - 16.0 - done.w;
        quads.extend(self.look().lamp(&self.ctx(), dx - 15.0, y + row / 2.0, 9.0, if today > 0 { t.lamp_done } else { t.lamp_off }, today > 0));
        self.put(&mut quads, &done, dx, y + (row - done.h) / 2.0, t.ink2, 1.0);
        self.button(Rect::new(dx - 26.0, y, done.w + 26.0, row), Button::Runs);
        // What's running, before it.
        let running: Vec<agents::Card> = self.board.agents.cards.iter().filter(|c| c.state == State::Running).cloned().collect();
        let words = match running.first() {
            None => "NOTHING RUNNING".to_string(),
            Some(card) => {
                let mode = match &card.mode {
                    RunMode::Free => "AGENT",
                    RunMode::Expand => "EXPAND",
                    RunMode::Ask { .. } => "ASK",
                    RunMode::Garden => "GARDEN",
                    RunMode::Hunt => "HUNT",
                };
                let more = if running.len() > 1 { format!(" · +{} MORE", running.len() - 1) } else { String::new() };
                format!("{} RUNNING · {mode}{more}", running.len())
            }
        };
        let words = self.label(&words);
        // (Clear of the lamp, as the board's rows keep it.)
        let room = (dx - 28.0 - (x + 20.0)).max(0.0);
        let (shown, _) = self.fitted(gpu, &words, LOOK_TAG, room);
        let lamp = if running.is_empty() { t.lamp_off } else { t.lamp_running };
        quads.extend(self.look().lamp(&self.ctx(), x + 5.0, y + row / 2.0, 9.0, lamp, !running.is_empty()));
        self.put(&mut quads, &shown, x + 20.0, y + (row - shown.h) / 2.0, if running.is_empty() { t.dim } else { t.ink }, 1.0);
        if let Some(card) = running.first() {
            self.button(Rect::new(x, y, shown.w + 20.0, row), Button::Card(card.id.clone()));
        }
        quads
    }

    fn board_wide(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        if self.board_folded() || self.layout_cfg.board_mode == delve::layout::BoardMode::Folded {
            return self.board_folded_row(gpu, r);
        }
        if self.board_collapsed() {
            return self.board_collapsed_row(gpu, r);
        }
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let running = self.board.agents.running();
        let head = self.heading_label(&format!("WHAT'S RUNNING · {running} OF {} CORES", agents::AT_ONCE));
        // The title, as before but with ▾ before it and Space after it.
        let colour = self.label_colour();
        quads.extend(self.board_title(gpu, r, &head, true, colour));
        let y = r.y + BOARD_HEAD;
        let (rects, row) = self.board_rects();
        if rects.is_empty() {
            // Two short lines rather than one cut off.
            let (first, _) = self.fitted(gpu, "No agents running.", LOOK_SAY, r.w - 40.0);
            self.put(&mut quads, &first, r.x + 20.0, y + 4.0, t.ink2, 1.0);
            let (keys, _) = self.fitted(gpu, "Ctrl+Shift+E expand · ? ask · / agent", LOOK_KEY, r.w - 40.0);
            self.put(&mut quads, &keys, r.x + 20.0, y + 8.0 + first.h, t.dim, 1.0);
        }
        let cards: Vec<agents::Card> = self.board.agents.cards.iter().take(agents::AT_ONCE).cloned().collect();
        for (card, c) in cards.iter().zip(rects) {
            quads.extend(self.card_quads(gpu, card, c));
        }
        let y = row.y;
        // The closed cards, folded into one row: DONE · 3 TODAY · CTRL+H.
        quads.extend(self.done_row(gpu, row));
        quads.extend(self.status_rows(gpu, Rect::new(r.x + 20.0, y + plex::BOARD_ROW, r.w - 40.0, 2.0 * plex::BOARD_ROW)));
        quads
    }

    /// Where the side panel's open board puts each card (the first
    /// `AT_ONCE` on the board, in order) and its DONE row: the drawing
    /// and the guide's outline use the same.
    pub(in crate::scene) fn board_rects(&self) -> (Vec<Rect>, Rect) {
        let r = self.layout.board;
        let mut y = r.y + BOARD_HEAD;
        let mut rects = Vec::new();
        if self.board.agents.cards.is_empty() {
            y += 48.0;
        }
        for card in self.board.agents.cards.iter().take(agents::AT_ONCE) {
            let h = if self.keepable(&card.id) { CARD_KEEP_H } else { CARD_H };
            rects.push(Rect::new(r.x + 12.0, y, r.w - 24.0, h));
            y += h + 8.0;
        }
        y = y.min(r.bottom() - 3.0 * plex::BOARD_ROW - 4.0);
        (rects, Rect::new(r.x + 20.0, y, r.w - 40.0, plex::BOARD_ROW))
    }
}
