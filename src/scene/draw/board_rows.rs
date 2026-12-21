//! What's running's rows: the agents' cards, the DONE row, sync and
//! review, and the narrow board over the machine panel.

use super::*;

const LOOK_BOARD: Look = Look::read(14.5);
/// A card's line under its request: what it's reading, or what it did.
const LOOK_LINE: Look = Look::read(13.5);

impl Scene {
    /// The board's DONE row, styled like sync and review: a lamp (lit when
    /// a run finished today) and its words; a click opens the run log.
    pub(super) fn done_row(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let (word, today) = self.done_words();
        let word = self.label(&word);
        quads.extend(self.look().lamp(&self.ctx(), r.x + 5.0, r.y + r.h / 2.0, 9.0, if today > 0 { t.lamp_done } else { t.lamp_off }, today > 0));
        let h = self.text(gpu, &word, LOOK_TAG).h;
        self.reel(gpu, &mut quads, "board-done", &word, LOOK_TAG, r.w - 20.0, r.x + 18.0, r.y + (r.h - h) / 2.0, t.ink2, 1.0);
        self.button(r, Button::Runs);
        quads
    }

    /// One agent's card: lamp and state, mode, what it's reading, the
    /// register (time used of its limit), and when done what it did, with
    /// Keep all and Put back all for an Expand or Ask.
    pub(super) fn card_quads(&mut self, gpu: &Gpu, card: &agents::Card, c: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let running = card.state == State::Running;
        let (look, cx) = (self.look(), self.ctx());
        quads.extend(look.card(&cx, c, running));
        self.button(c, Button::Card(card.id.clone()));
        let (lamp, word) = state_lamp(&t, &card.state);
        let word = if card.state == State::Done && self.reviewed(&card.id) { "REVIEWED" } else { word };
        quads.extend(look.lamp(&cx, c.x + 16.0, c.y + 16.0, 9.0, lamp, card.state != State::Stopped));
        let mode = match &card.mode {
            RunMode::Free => "AGENT",
            RunMode::Expand => "EXPAND",
            RunMode::Ask { .. } => "ASK",
            RunMode::Garden => "GARDEN",
            RunMode::Hunt => "HUNT",
        };
        let now = agents::now();
        let took = card.ended.unwrap_or(now).saturating_sub(card.started);
        let head = self.label(&format!("{word} · {mode} · {}", agents::elapsed(took).to_uppercase()));
        let (shown, _) = self.fitted(gpu, &head, LOOK_TAG, c.w - 110.0);
        self.put(&mut quads, &shown, c.x + 28.0, c.y + 16.0 - shown.h / 2.0, if matches!(card.state, State::Failed(_)) { t.alarm } else { t.ink2 }, 1.0);
        // The model that ran it and whether it's paid, in plain words on
        // the foot line (the owner, Dec 12 2026: the head's coloured name and
        // PAID box made every card busy). Its full name on hover.
        let model = card.model.as_ref().map(|m| {
            let paid = crate::scene::health_draw::cost_word(crate::models::paid_name(m));
            (self.label(&format!("{} · {paid}", crate::scene::chat::short_model(m).to_uppercase())), format!("Run by {m}"))
        });
        // × stops a running agent, or puts a finished card away.
        let close_words = self.label(if running { "× STOP" } else { "× CLOSE" });
        let close = self.text(gpu, &close_words, LOOK_TAG);
        let cr = Rect::new(c.right() - close.w - 16.0, c.y + 6.0, close.w + 10.0, 20.0);
        self.put(&mut quads, &close, cr.x + 5.0, cr.y + (20.0 - close.h) / 2.0, t.ink2, 1.0);
        self.button(cr, Button::Close(card.id.clone()));
        let request = match &card.mode {
            RunMode::Expand => format!("Expand \"{}\"", self.graph.get(&card.focus).map(|p| p.title.clone()).unwrap_or_else(|| card.focus.clone())),
            RunMode::Free | RunMode::Ask { .. } | RunMode::Garden | RunMode::Hunt => card.request.clone(),
        };
        let (shown, _) = self.fitted(gpu, &request, LOOK_BOARD, c.w - 24.0);
        self.put(&mut quads, &shown, c.x + 12.0, c.y + 30.0, t.ink_bright, 1.0);
        let line = match &card.state {
            State::Running => format!("Reading: {}", card.doing),
            State::Done => match self.board.records.get(&card.id) {
                Some(record) => record.summary(),
                None => agents::plain(card.summary.as_deref().and_then(|s| s.lines().find(|l| !l.trim().is_empty())).unwrap_or("Finished")),
            },
            State::Failed(why) => agents::plain(why.lines().next().unwrap_or("")),
            State::Stopped => "Stopped. What it proposed before that stays".into(),
        };
        // What it's reading rolls in as it moves on.
        // (A sentence: the reading face, a step under the request, Dec 12 2026.)
        self.reel(gpu, &mut quads, &format!("card:{}", card.id), &line, LOOK_LINE, c.w - 24.0, c.x + 12.0, c.y + 52.0, if matches!(card.state, State::Failed(_)) { t.alarm } else { t.ink2 }, 1.0);
        // The foot line: the model, then while it runs its limit (beside
        // the register; the head has the time), or once finished its cost
        // where the backend gave one (Settings' Cost on; an unknown cost
        // says so on hover, not on every card).
        let limit = card.mode.limit().max(1);
        let mut words: Vec<String> = model.iter().map(|(w, _)| w.clone()).collect();
        let mut tip: Vec<String> = model.iter().map(|(_, tip)| tip.clone()).collect();
        let limit_words = self.label(&format!("{} MIN LIMIT", limit / 60));
        if running {
            words.push(limit_words.clone());
        } else if self.cost_shown() {
            if card.cost.as_ref().is_some_and(|u| u.cost.is_some()) {
                words.push(self.label(&crate::cost::call_words(card.cost.as_ref()).to_uppercase()));
            }
            tip.push(crate::cost::call_detail(card.cost.as_ref()));
        }
        let mut words = words.join(" · ");
        // (A line's gap under the sentence above, above Keep all's row.)
        let foot_y = c.y + 81.0;
        let (x, room) = if running {
            // The register: 30 lights, each a thirtieth of the run's limit,
            // as wide as the words beside it leave (3 to 7 px a light).
            // Where the model and the limit don't both clear it, the limit
            // shows alone (the model is on hover).
            let width = |scene: &mut Scene, text: &str| scene.text.measure(text, scene.px(LOOK_KEY)) / scene.scale;
            let lay = |w: f32| {
                let light = ((c.w - 24.0 - (w + 30.0).max(96.0)) / 30.0 - 2.0).clamp(3.0, 7.0);
                (light, c.w - 24.0 - (30.0 * light + 29.0 * 2.0) - 12.0)
            };
            let (mut light, mut room) = lay(width(self, &words));
            if width(self, &words) > room {
                words = limit_words;
                (light, room) = lay(width(self, &words));
            }
            let lit = ((took as f32 / limit as f32) * 30.0).ceil().min(30.0) as usize;
            quads.extend(look.register(&cx, c.x + 12.0, foot_y, light, 2.0, lit, 30, t.lamp_running));
            // The bit filling now blinks (steps, 2 s) while it runs.
            if lit > 0 && self.blinking() && !crate::motion::blink_on(self.clock_at(self.frame_now), 0.0, crate::motion::REGISTER_BLINK) {
                let bit = c.x + 12.0 + (lit - 1) as f32 * (light + 2.0) + light / 2.0;
                // Over the lit one, as the bits not lit yet are drawn.
                quads.extend(look.register_off(&cx, bit, foot_y, light));
            }
            (None, room.max(0.0))
        } else {
            (Some(c.x + 12.0), c.w - 24.0)
        };
        if !words.is_empty() {
            let (shown, _) = self.fitted(gpu, &words, LOOK_KEY, room);
            let x = x.unwrap_or(c.right() - shown.w - 12.0);
            self.put(&mut quads, &shown, x, foot_y - shown.h / 2.0, t.ink2, 1.0);
            if !tip.is_empty() {
                self.model_tip(Rect::new(x - 2.0, foot_y - 12.0, shown.w + 4.0, 24.0), &tip.join(" · "));
            }
        }
        if self.keepable(&card.id) {
            // Each button while its rule holds, left to right from the edge.
            let mut x = c.x + 12.0;
            let mut last = None;
            if self.keep_all_shown(&card.id) {
                let keep = self.word_button(gpu, &mut quads, "KEEP ALL", x, c.y + 94.0, true, t.lamp_done);
                self.button(keep, Button::Keep(card.id.clone()));
                x = keep.right() + 8.0;
                last = Some(keep);
            }
            if self.put_back_shown(&card.id) {
                let back = self.word_button(gpu, &mut quads, "PUT BACK ALL", x, c.y + 94.0, false, t.ink);
                self.button(back, Button::PutBack(card.id.clone()));
                last = Some(back);
            }
            if let (Some(record), Some(last)) = (self.board.records.get(&card.id), last) {
                let waiting = record.waiting();
                if waiting > 0 {
                    let (shown, _) = self.fitted(gpu, &format!("{waiting} LABEL{} WAITING", if waiting == 1 { "" } else { "S" }), LOOK_TAG, c.right() - last.right() - 20.0);
                    self.put(&mut quads, &shown, last.right() + 10.0, c.y + 105.0 - shown.h / 2.0, t.agent, 1.0);
                }
            }
        }
        quads
    }

    /// The sync pad and the review count (or notes unsaved), as lamps.
    pub(super) fn status_rows(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let (lamp, word) = self.sync_words();
        let lit = self.sync_lamp_lit(self.frame_now);
        quads.extend(self.look().lamp(&self.ctx(), r.x + 5.0, r.y + plex::BOARD_ROW / 2.0, 9.0, lamp, lit));
        let h = self.text(gpu, &word, LOOK_TAG).h;
        self.reel(gpu, &mut quads, "sync", &word, LOOK_TAG, r.w - 20.0, r.x + 18.0, r.y + (plex::BOARD_ROW - h) / 2.0, t.ink2, 1.0);
        let y = r.y + plex::BOARD_ROW;
        let review = self.review_rows_all();
        let unsaved = self.edit.as_ref().is_some_and(|e| e.failed.is_some() || e.conflict);
        let (lamp, word) = if unsaved {
            (t.lamp_unsaved, "NOTES NOT SAVED · ESC KEEPS A COPY".to_string())
        } else if !review.is_empty() {
            (t.agent, format!("REVIEW · {} · CTRL+R", Scene::review_count(&review, " · ")))
        } else {
            (t.lamp_off, "REVIEW · NOTHING WAITING".to_string())
        };
        let word = self.label(&word);
        quads.extend(self.look().lamp(&self.ctx(), r.x + 5.0, y + plex::BOARD_ROW / 2.0, 9.0, lamp, !review.is_empty() || unsaved));
        let h = self.text(gpu, &word, LOOK_TAG).h;
        self.reel(gpu, &mut quads, "board-review", &word, LOOK_TAG, r.w - 20.0, r.x + 18.0, y + (plex::BOARD_ROW - h) / 2.0, t.ink2, 1.0);
        if !review.is_empty() {
            self.button(Rect::new(r.x, y, r.w, plex::BOARD_ROW), Button::Review);
        }
        quads
    }

    /// The sync pad's lamp and words, in the look's label case (a problem's
    /// own words as written, in sentence case).
    fn sync_words(&self) -> (Rgb, String) {
        let t = &self.theme;
        let p = &self.board.sync;
        if !p.on {
            (t.lamp_off, self.label("SYNC OFF"))
        } else if let Some(problem) = &p.problem {
            (t.alarm, format!("{} · {}", self.label("SYNC PROBLEM"), self.label_title(problem)))
        } else if p.sending {
            (t.lamp_sending, self.label("SYNC · SENDING"))
        } else if p.waiting > 0 {
            (t.lamp_waiting, self.label(&format!("SYNC · {} CHANGE{} WAITING", p.waiting, if p.waiting == 1 { "" } else { "S" })))
        } else {
            (t.lamp_done, self.label("SYNC · UP TO DATE"))
        }
    }

    /// The narrow board, over the machine panel: the first agent, then Just
    /// changed and the sync pad on row 2 (or, in a short window, sync at the
    /// end of the agent's row and Just changed on the strip's screen). The
    /// keys are on the panel.
    pub(super) fn board_narrow(&mut self, gpu: &Gpu, board: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let row = plex::BOARD_ROW;
        let x = board.x + 12.0;
        let y = board.y + 3.0;
        // The sync pad: at the right of row 2, or of row 1 in a short window.
        let two = plex::narrow_board_rows(self.layout.size.1) > 1 && board.h >= 2.0 * plex::BOARD_ROW;
        let (lamp, word) = self.sync_words();
        let sync_w = self.text(gpu, &word, LOOK_TAG).w.min(board.w * if two { 0.4 } else { 0.3 });
        let (sync, _) = self.fitted(gpu, &word, LOOK_TAG, sync_w);
        let (sx, sy) = (board.right() - 12.0 - sync.w, if two { y + row } else { y });
        let lit = self.sync_lamp_lit(self.frame_now);
        quads.extend(self.look().lamp(&self.ctx(), sx - 12.0, sy + row / 2.0, 9.0, lamp, lit));
        self.reel(gpu, &mut quads, "sync-narrow", &word, LOOK_TAG, sync_w, sx, sy + (row - sync.h) / 2.0, t.ink2, 1.0);
        // Row 2's left: Just changed, where the panel has no screen.
        if self.screen_on_board() {
            let line = self.changed_line();
            let h = self.text(gpu, &line.text, LOOK_TAG).h;
            let avail_w = (sx - 30.0 - x).max(0.0);
            self.reel(gpu, &mut quads, "changed-narrow", &line.text, LOOK_TAG, avail_w, x, sy + (row - h) / 2.0, line.colour, 1.0);
            if avail_w > 0.0 {
                self.button(Rect::new(x, sy, avail_w, row), Button::StatusScreen);
            }
        }
        // Row 1 (left of the sync pad when it shares the row): agents.
        let r = if two { board } else { Rect::new(board.x, board.y, sx - 24.0 - board.x, board.h) };
        let cards: Vec<agents::Card> = self.board.agents.cards.iter().take(agents::AT_ONCE).cloned().collect();
        match cards.first() {
            None => {
                // The closed cards' row on the right (the run log), the rest before it.
                let (word, today) = self.done_words();
                let word = self.label(&word);
                let (done, _) = self.fitted(gpu, &word, LOOK_TAG, r.w * 0.5);
                let dx = r.right() - 12.0 - done.w;
                quads.extend(self.look().lamp(&self.ctx(), dx - 12.0, y + row / 2.0, 9.0, if today > 0 { t.lamp_done } else { t.lamp_off }, today > 0));
                self.put(&mut quads, &done, dx, y + (row - done.h) / 2.0, t.ink2, 1.0);
                self.button(Rect::new(dx - 20.0, y, done.w + 20.0, row), Button::Runs);
                let words = self.label("AGENTS · NONE · CTRL+SHIFT+E EXPANDS · ? ASKS");
                let (shown, _) = self.fitted(gpu, &words, LOOK_TAG, dx - 30.0 - x);
                self.put(&mut quads, &shown, x, y + (row - shown.h) / 2.0, t.dim, 1.0);
            }
            Some(card) => {
                let (lamp, word) = state_lamp(&t, &card.state);
                let word = if card.state == State::Done && self.reviewed(&card.id) { "REVIEWED" } else { word };
                quads.extend(self.look().lamp(&self.ctx(), x + 5.0, y + row / 2.0, 9.0, lamp, card.state != State::Stopped));
                let mut right = r.right() - 12.0;
                let close_words = self.label(if card.state == State::Running { "× STOP" } else { "× CLOSE" });
                let close = self.text(gpu, &close_words, LOOK_TAG);
                let cr = Rect::new(right - close.w - 6.0, y + 2.0, close.w + 6.0, row - 4.0);
                self.put(&mut quads, &close, cr.x + 3.0, y + (row - close.h) / 2.0, t.ink2, 1.0);
                self.button(cr, Button::Close(card.id.clone()));
                right = cr.x - 8.0;
                // Each button while its rule holds, right to left from × CLOSE.
                let tag_face = self.label_face(LOOK_TAG);
                if self.put_back_shown(&card.id) {
                    let back_words = self.label("PUT BACK ALL");
                    let back = self.text(gpu, &back_words, tag_face);
                    let b = self.word_button(gpu, &mut quads, "PUT BACK ALL", right - back.w - 16.0, y + 2.0, false, t.ink);
                    self.button(b, Button::PutBack(card.id.clone()));
                    right = b.x - 6.0;
                }
                if self.keep_all_shown(&card.id) {
                    let keep_words = self.label("KEEP ALL");
                    let keep = self.text(gpu, &keep_words, tag_face);
                    let k = self.word_button(gpu, &mut quads, "KEEP ALL", right - keep.w - 16.0, y + 2.0, true, t.lamp_done);
                    self.button(k, Button::Keep(card.id.clone()));
                    right = k.x - 8.0;
                }
                let now = agents::now();
                let took = card.ended.unwrap_or(now).saturating_sub(card.started);
                let mode = match &card.mode {
                    RunMode::Free => "AGENT",
                    RunMode::Expand => "EXPAND",
                    RunMode::Ask { .. } => "ASK",
                    RunMode::Garden => "GARDEN",
                    RunMode::Hunt => "HUNT",
                };
                let more = if cards.len() > 1 { format!(" · +{} MORE", cards.len() - 1) } else { String::new() };
                let what = match &card.state {
                    State::Running => card.doing.clone(),
                    _ => self.board.records.get(&card.id).map(|r| r.summary()).unwrap_or_else(|| card.request.clone()),
                };
                // A finished run's cost after its time (Settings' Cost on).
                let cost = if self.cost_shown() && card.state != State::Running { format!(" · {}", crate::cost::call_words(card.cost.as_ref()).to_uppercase()) } else { String::new() };
                let line = format!("{} · {what}", self.label(&format!("{word} · {mode} · {}/{} MIN{cost}{more}", took.div_ceil(60), card.mode.limit() / 60)));
                let h = self.text(gpu, &line, LOOK_TAG).h;
                self.reel(gpu, &mut quads, &format!("card-narrow:{}", card.id), &line, LOOK_TAG, right - x - 20.0, x + 16.0, y + (row - h) / 2.0, t.ink, 1.0);
                self.button(Rect::new(x, y, right - x, row), Button::Card(card.id.clone()));
            }
        }
        // A pressed key's signal crosses the board on its way up.
        quads.extend(self.pulse_quads(board));
        quads
    }
}
