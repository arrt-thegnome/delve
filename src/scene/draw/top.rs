//! The top bar: the page's place and the bar's controls (LENS, FIND,
//! REVIEW, cost, HOLDING, the LINE switch), or what a view in the map's
//! place needs there, with the lineage view's push counts.

use super::*;

impl Scene {
    /// The push counts' width, as `push_counts_quads` draws them.
    fn push_counts_w(&mut self, [pushed, pulled, unsaid]: [usize; 3]) -> f32 {
        let s = self.scale;
        [("UNSAID", unsaid, 0), ("PULLED", pulled, 2), ("PUSHED", pushed, 1)].iter().map(|(w, n, mark)| self.text.measure(&format!("{} {n}", self.label(w)), self.px(LOOK_KEY)) / s + 14.0 + [0.0, 22.0, 20.0][*mark]).sum()
    }

    /// The top bar's push counts, right to left from `right`, each with its
    /// wire's mark (the lineage view's, and the timeline layer's, 6.8b):
    /// "PUSHED 3 · PULLED 6 · UNSAID 8". Returns where they start.
    fn push_counts_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, right: f32, cy: f32, [pushed, pulled, unsaid]: [usize; 3]) -> f32 {
        let t = self.theme.clone();
        let s = self.scale;
        let mut rx = right;
        for (word, n, mark) in [("UNSAID", unsaid, 0), ("PULLED", pulled, 2), ("PUSHED", pushed, 1)] {
            let words = format!("{} {n}", self.label(word));
            let shown = self.text(gpu, &words, LOOK_KEY);
            let ink = if mark == 1 { t.hot } else { t.ink2 };
            self.put(quads, &shown, rx - shown.w, cy - shown.h / 2.0, ink, 1.0);
            rx -= shown.w;
            match mark {
                1 => {
                    for k in 0..28 {
                        let dx = k as f32 * 0.5;
                        let h = 6.0 * (1.0 - dx / 14.0);
                        self.solid(quads, Rect::new(rx - 18.0 + dx, cy - h, 0.75, 2.0 * h), t.hot, 1.0);
                    }
                    rx -= 22.0;
                }
                2 => {
                    quads.push(Quad::ring((rx - 9.0) * s, cy * s, 11.0 * s, 2.0 * s, t.ink2, 1.0));
                    rx -= 20.0;
                }
                _ => {}
            }
            rx -= 14.0;
        }
        rx
    }

    /// The top bar: the chip and name, how far in (out with a click), the
    /// lens turret, a held page, the review count, find.
    pub(super) fn top_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let r = self.layout.top;
        if r.h <= 0.0 {
            return Vec::new();
        }
        let t = self.theme.clone();
        let s = self.scale;
        let look = self.look();
        let c = self.ctx();
        let mut quads = look.top_bar(&c, r);
        let small = r.h < 50.0;
        let cy = r.y + r.h / 2.0;
        let icon = if small { 20.0 } else { 24.0 };
        quads.extend(look.brand(&c, r.x + 14.0, cy - icon / 2.0, icon));
        let name = self.text(gpu, "DELVE", Look::brand(13.0).bold());
        self.put(&mut quads, &name, r.x + 20.0 + icon, cy - name.h / 2.0, t.ink_bright, 1.0);
        let mut x = r.x + 34.0 + icon + name.w;
        if self.board.fresh_sandbox.is_some() {
            x = self.fresh_test_pill_quads(gpu, &mut quads, x - 4.0, cy) + 12.0;
        }
        // Right side first, so the depth line gets what's left.
        let mut right = r.right() - 14.0;
        // A view in the map's place says its own words (`cover.rs`), and
        // nothing else: the map's controls (LINE, FIND, REVIEW, cost,
        // HOLDING, LENS) wait for the map, so nothing here looks clickable
        // that isn't. Every `TopWords` is drawn here (no wildcard arm).
        match self.cover_top_words() {
            // The lineage view: LINEAGE, what it shows, and its push
            // counts at the right (each with its wire's mark), as in the
            // mock-up.
            Some(crate::scene::cover::TopWords::Lineage { title, rest, counts: [pushed, pulled, unsaid] }) => {
                let lineage = self.label("LINEAGE");
                let word = self.text(gpu, &lineage, Look::brand(13.0));
                // The counts whole, or (in a narrow window, where they'd run
                // under LINEAGE) not at all: the list says them in words.
                let counts_fit = right - self.push_counts_w([pushed, pulled, unsaid]) >= x + word.w + 18.0;
                let rx = if counts_fit { self.push_counts_quads(gpu, &mut quads, right, cy, [pushed, pulled, unsaid]) } else { right };
                if x + word.w > rx - 10.0 {
                    return quads;
                }
                self.put(&mut quads, &word, x, cy - word.h / 2.0, t.ink, 1.0);
                let x = x + word.w + 18.0;
                let room = (rx - 10.0 - x).max(0.0);
                let title_w = self.text.measure(&title, self.px(LOOK_BAR_NAME)) / s;
                let (name, _) = self.fitted(gpu, &title, LOOK_BAR_NAME, room);
                self.put(&mut quads, &name, x, cy - name.h / 2.0, t.ink, 1.0);
                if title_w + 20.0 < room {
                    let (more, _) = self.fitted(gpu, &format!(" · {rest}"), LOOK_BAR_NAME, room - name.w);
                    self.put(&mut quads, &more, x + name.w, cy - more.h / 2.0, t.ink2, 1.0);
                }
                return quads;
            }
            // The timeline: TIMELINE, the question, and its counts at the
            // right.
            Some(crate::scene::cover::TopWords::Timeline { title, counts, push }) => {
                let word = self.text(gpu, &self.label("TIMELINE"), Look::brand(13.0));
                let counts = self.label(&counts);
                let counts_w = self.text.measure(&counts, self.px(LOOK_KEY)) / s;
                let mut rx = right;
                // The lineage layer on (6.8b): its push counts at the very
                // right, as the lineage view's, where they leave the title
                // room; then the timeline's counts where they still fit.
                if let Some(push) = push {
                    if right - self.push_counts_w(push) >= x + word.w + 140.0 {
                        rx = self.push_counts_quads(gpu, &mut quads, right, cy, push) + 4.0;
                    }
                }
                if rx - counts_w >= x + word.w + 140.0 {
                    let shown = self.text(gpu, &counts, LOOK_KEY);
                    self.put(&mut quads, &shown, rx - shown.w, cy - shown.h / 2.0, t.ink2, 1.0);
                    rx -= shown.w + 18.0;
                }
                if x + word.w > rx - 10.0 {
                    return quads;
                }
                self.put(&mut quads, &word, x, cy - word.h / 2.0, t.ink, 1.0);
                let x = x + word.w + 18.0;
                let (name, _) = self.fitted(gpu, &title, LOOK_BAR_NAME, (rx - 10.0 - x).max(0.0));
                self.put(&mut quads, &name, x, cy - name.h / 2.0, t.ink, 1.0);
                return quads;
            }
            // The sides (7.6b-2): SIDES, the question, and its counts at the
            // right, the cruxes in the agent's ink where they're an agent's.
            Some(crate::scene::cover::TopWords::Sides { title, counts, cruxes, agent }) => {
                let word = self.text(gpu, &self.label("SIDES"), Look::brand(13.0));
                let (counts, cruxes) = (self.label(&counts), self.label(&cruxes));
                let mut rx = right;
                let cw = self.text.measure(&cruxes, self.px(LOOK_KEY)) / s;
                let nw = self.text.measure(&counts, self.px(LOOK_KEY)) / s;
                if rx - cw - nw >= x + word.w + 140.0 {
                    let shown = self.text(gpu, &cruxes, LOOK_KEY);
                    self.put(&mut quads, &shown, rx - shown.w, cy - shown.h / 2.0, if agent { t.agent } else { t.ink2 }, 1.0);
                    rx -= shown.w;
                    let shown = self.text(gpu, &counts, LOOK_KEY);
                    self.put(&mut quads, &shown, rx - shown.w, cy - shown.h / 2.0, t.ink2, 1.0);
                    rx -= shown.w + 18.0;
                }
                if x + word.w > rx - 10.0 {
                    return quads;
                }
                self.put(&mut quads, &word, x, cy - word.h / 2.0, t.ink, 1.0);
                let x = x + word.w + 18.0;
                let (name, _) = self.fitted(gpu, &title, LOOK_BAR_NAME, (rx - 10.0 - x).max(0.0));
                self.put(&mut quads, &name, x, cy - name.h / 2.0, t.ink, 1.0);
                return quads;
            }
            // The PDF reading desk (10.2d-1): PDF DESK, the PDF title, and at
            // the right its page/zoom place and 2-PAGE / 1-PAGE mode, dropping
            // right counts on narrow windows as the timeline does.
            Some(crate::scene::cover::TopWords::Pdf { title, place, mode }) => {
                let desk_label = if self.label("DESK") == "DESK" { "PDF DESK" } else { "PDF desk" };
                let word = self.text(gpu, desk_label, Look::brand(13.0));
                let mode = self.label(&mode);
                let mode_w = self.text.measure(&mode, self.px(LOOK_KEY)) / s;
                let place_w = self.text.measure(&place, self.px(LOOK_KEY)) / s;
                let mut rx = right;
                if rx - mode_w >= x + word.w + 140.0 {
                    let shown = self.text(gpu, &mode, LOOK_KEY);
                    self.put(&mut quads, &shown, rx - shown.w, cy - shown.h / 2.0, t.ink, 1.0);
                    rx -= shown.w + 18.0;
                    if !place.is_empty() && rx - place_w >= x + word.w + 140.0 {
                        let shown = self.text(gpu, &place, LOOK_KEY);
                        self.put(&mut quads, &shown, rx - shown.w, cy - shown.h / 2.0, t.ink2, 1.0);
                        rx -= shown.w + 18.0;
                    }
                }
                if x + word.w > rx - 10.0 {
                    return quads;
                }
                self.put(&mut quads, &word, x, cy - word.h / 2.0, t.ink, 1.0);
                let x = x + word.w + 18.0;
                let (name, _) = self.fitted(gpu, &title, LOOK_BAR_NAME, (rx - 10.0 - x).max(0.0));
                self.put(&mut quads, &name, x, cy - name.h / 2.0, t.ink, 1.0);
                return quads;
            }
            // The map: its controls follow.
            None => {}
        }
        // LINE / LOCAL at the very right (`line.rs`).
        right = self.line_switch_quads(gpu, &mut quads, right, cy, small) - 18.0;
        let tag_face = self.label_face(LOOK_TAG);
        if !small {
            // FIND cap: reads its active binding from `ActionRegistry` (`core.open_find`).
            let find_key = self.actions.key_for("core.open_find").map(str::to_string);
            let words = self.label("FIND");
            let find = self.text(gpu, &words, tag_face);
            let lift = find_key.as_deref().map(|k| self.cap_lift(caps::Bar::Top, k)).unwrap_or(0.0);
            self.put(&mut quads, &find, right - find.w, cy - find.h / 2.0, crate::motion::breathe(t.ink2, t.ink_bright, 0.5 * lift), 1.0);
            right -= find.w + 6.0;
            if let Some(find_key) = find_key {
                let w = self.text.measure(&find_key, self.px(LOOK_KEY)) / s + 10.0;
                self.kbd_action(gpu, &mut quads, &find_key, (right - w, cy - caps::CAP_H / 2.0), caps::Bar::Top, Some("core.open_find"));
                right -= w + 18.0;
            } else {
                right -= 12.0;
            }
        }
        // The cost readout (Settings' Cost on) goes first when room runs
        // out: it's drawn only while everything else still fits whole.
        let chip_reserve = self.library_chip_width();
        let cost = self.cost_readout().map(|(words, detail)| (self.label(&words), detail)).filter(|(words, _)| {
            let w = self.text.measure(words, self.px(LOOK_TAG)) / s + 26.0 + if look.led_ink(&t).is_some() { 10.0 } else { 0.0 };
            right - (x + chip_reserve) - self.top_rest(small) - w >= 0.0
        });
        let review = self.review_rows_all().len();
        if review > 0 {
            let word = self.label(&format!("REVIEW {review}"));
            let shown = self.text(gpu, &word, tag_face);
            let b = self.word_button_reel(gpu, &mut quads, &word, right - shown.w - 16.0, cy - 11.0, true, t.agent, Some("top-review"));
            self.button(b, Button::Review);
            right = b.x - 10.0;
        }
        if let Some((words, detail)) = cost {
            // Beside REVIEW, in the look's own chip (and LED window, where
            // it has LED words), like the lens's subject.
            let shown = self.text(gpu, &words, LOOK_TAG);
            let led = look.led_ink(&t);
            let extra = if led.is_some() { 10.0 } else { 0.0 };
            let b = Rect::new(right - shown.w - 16.0 - extra, cy - 13.0, shown.w + 16.0 + extra, 26.0);
            let tx = b.x + 8.0 + extra / 2.0;
            if led.is_some() {
                quads.extend(look.led_window(&c, Rect::new(tx - 5.0, cy - 11.0, shown.w + 10.0, 22.0)));
            }
            self.put(&mut quads, &shown, tx, cy - shown.h / 2.0, led.unwrap_or(t.ink2), 1.0);
            self.button(b, Button::Cost);
            self.model_tip(b, &detail);
            right = b.x - 10.0;
        }
        if let Some(held) = self.hold.as_ref().and_then(|id| self.graph.get(id)).map(|p| p.title.clone()) {
            let words = format!("{} {} ×", self.label("HOLDING"), self.label_title(&held));
            let (word, _) = self.fitted(gpu, &words, tag_face, if small { 120.0 } else { 220.0 });
            let b = Rect::new(right - word.w - 16.0, cy - 11.0, word.w + 16.0, 22.0);
            quads.extend(look.held(&c, b));
            // (In LED words where the look has them.)
            self.put(&mut quads, &word, b.x + 8.0, cy - word.h / 2.0, look.led_ink(&t).unwrap_or(t.ink), 1.0);
            self.button(b, Button::LetGo);
            right = b.x - 10.0;
        }
        // The lens: a turret with the subject's name.
        let subjects = self.graph.all_subjects();
        // A lens by model turns the turret past the subjects.
        let turn = self.lens.as_ref().map(|l| subjects.iter().position(|x| x == l).unwrap_or(subjects.len()) + 1).unwrap_or(0);
        // (In a look's sentence case the lens's name keeps its own case.)
        let lens_words = match self.lens.as_deref().map(crate::scene::lens_name) {
            Some(name) => self.label_title(&name),
            None => self.label("ALL"),
        };
        let lens = format!("{} {lens_words}", self.label("LENS"));
        let (word, _) = self.fitted(gpu, &lens, tag_face, if small { 90.0 } else { 160.0 });
        // (A look with LED words puts the subject in its own window, a
        // little wider.)
        let led = look.led_ink(&t);
        let extra = if led.is_some() { 10.0 } else { 0.0 };
        let lx = right - word.w - 30.0 - extra;
        quads.extend(look.lens_knob(&c, lx + 10.0, cy, 20.0, turn));
        if let Some(ink) = led {
            let label = self.label("LENS");
            let name = self.text(gpu, &label, tag_face);
            self.put(&mut quads, &name, lx + 26.0, cy - name.h / 2.0, t.ink2, 1.0);
            let (subject, _) = self.fitted(gpu, &lens_words, tag_face, (word.w - name.w).max(20.0));
            let sx = lx + 34.0 + name.w;
            quads.extend(look.led_window(&c, Rect::new(sx - 5.0, cy - 11.0, subject.w + 10.0, 22.0)));
            self.put(&mut quads, &subject, sx, cy - subject.h / 2.0, ink, 1.0);
        } else {
            self.put(&mut quads, &word, lx + 26.0, cy - word.h / 2.0, if self.lens.is_some() { t.ink_bright } else { t.ink2 }, 1.0);
        }
        self.button(Rect::new(lx - 2.0, cy - 13.0, word.w + 32.0 + extra, 26.0), Button::Lens);
        let page_room = self.page_word_room();
        right = lx - 16.0 - page_room; // (Page mode's PAGE goes after the depth line.)
        let chip_limit = if page_room > 0.0 { right - 12.0 } else { lx - 10.0 };
        // Quiet clickable library-name chip right after DELVE (and TEST pill if present).
        // Leave room for depth and the Backspace destination even when the
        // library name uses wide glyphs.
        let history_room = if small && self.history.iter().any(|id| *id != self.focus && self.graph.get(id).is_some()) { 152.0 } else { 0.0 };
        if let Some(chip_right) = self.library_chip_quads(gpu, &mut quads, x - 4.0, cy, (chip_limit - (x - 4.0) - history_room).max(0.0)) {
            x = chip_right + 12.0;
        }
        // How far in (by parent links from Library), squares in squares,
        // and where Backspace goes back to (history, not up the chain).
        let levels = self.depth().unwrap_or(0);
        let back = self.history.iter().rev().find(|id| **id != self.focus && self.graph.get(id).is_some()).and_then(|id| self.graph.get(id)).map(|p| p.title.clone());
        if (levels > 0 || back.is_some()) && right - x > 80.0 {
            let face = self.label_face(if small { LOOK_TAG } else { LOOK_KEY });
            match (levels > 0, &back) {
                (true, None) => {
                    let depth_line = if small { self.label(&format!("{levels} IN")) } else { format!("{levels} level{} in", if levels == 1 { "" } else { "s" }) };
                    let (shown, _) = self.fitted(gpu, &depth_line, face, right - x - 30.0);
                    quads.extend(look.depth(&c, x, cy - 8.0, 16.0, levels));
                    self.put(&mut quads, &shown, x + 24.0, cy - shown.h / 2.0, t.ink2, 1.0);
                    x += shown.w + 40.0;
                }
                (true, Some(back_title)) => {
                    let depth_line = if small { self.label(&format!("{levels} IN")) } else { format!("{levels} level{} in", if levels == 1 { "" } else { "s" }) };
                    let (depth_shown, _) = self.fitted(gpu, &depth_line, face, right - x - 30.0);
                    quads.extend(look.depth(&c, x, cy - 8.0, 16.0, levels));
                    self.put(&mut quads, &depth_shown, x + 24.0, cy - depth_shown.h / 2.0, t.ink2, 1.0);
                    let mut cursor = x + 24.0 + depth_shown.w;
                    let sep = self.text(gpu, " · ", face);
                    let hist_room = right - cursor - sep.w - 8.0;
                    if hist_room > 30.0 {
                        self.put(&mut quads, &sep, cursor, cy - sep.h / 2.0, t.ink2, 1.0);
                        cursor += sep.w;
                        let hist_line = if small { format!("⌫ {back_title}") } else { format!("Bksp history: {back_title}") };
                        let (hist_shown, _) = self.fitted(gpu, &hist_line, face, hist_room);
                        self.put(&mut quads, &hist_shown, cursor, cy - hist_shown.h / 2.0, t.ink2, 1.0);
                        self.button(Rect::new(cursor - 4.0, cy - 12.0, hist_shown.w + 8.0, 24.0), Button::Out);
                        cursor += hist_shown.w;
                    }
                    x = cursor + 16.0;
                }
                (false, Some(back_title)) => {
                    let hist_line = if small { format!("⌫ {back_title}") } else { format!("Bksp history: {back_title}") };
                    let (hist_shown, _) = self.fitted(gpu, &hist_line, face, right - x - 8.0);
                    self.put(&mut quads, &hist_shown, x, cy - hist_shown.h / 2.0, t.ink2, 1.0);
                    self.button(Rect::new(x - 4.0, cy - 12.0, hist_shown.w + 8.0, 24.0), Button::Out);
                    x += hist_shown.w + 16.0;
                }
                (false, None) => {}
            }
        }
        self.page_top_word(gpu, &mut quads, x, cy);
        quads
    }

    /// The LINE / LOCAL switch, ending at `right` on the bar's middle `cy`:
    /// the slide (its knob at the left on LINE, the right on LOCAL), the
    /// word in its window (LINE in the look's LED ink, LOCAL in its
    /// `local_ink`), what it means at the user's screen ("models can spend",
    /// "nothing will spend"), and its key. The whole of it is a button that
    /// does what Ctrl+Shift+O does. Returns where it starts.
    fn line_switch_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, right: f32, cy: f32, small: bool) -> f32 {
        let t = self.theme.clone();
        let s = self.scale;
        let (look, c) = (self.look(), self.ctx());
        let local = self.local();
        let mut x = right;
        if !small {
            if let Some(line_key) = self.actions.key_for("core.toggle_line").map(str::to_string) {
                let w = self.text.measure(&line_key, self.px(LOOK_KEY)) / s + 10.0;
                x -= w;
                self.kbd_action(gpu, quads, &line_key, (x, cy - caps::CAP_H / 2.0), caps::Bar::Top, Some("core.toggle_line"));
                x -= 8.0;
            }
        }
        // What it means, where there's room for it (the user's screen).
        if self.layout.size.0 >= crate::scene::legs::WORDS_FROM {
            let words = if local { "nothing will spend" } else { "models can spend" };
            let shown = self.text(gpu, words, LOOK_TAG);
            x -= shown.w;
            self.put(quads, &shown, x, cy - shown.h / 2.0, t.ink2, 1.0);
            x -= 8.0;
        }
        // The word in its window, as wide as LOCAL so the switch keeps still.
        let word = if local { "LOCAL" } else { "LINE" };
        let shown = self.text(gpu, word, LOOK_TAG);
        let room = self.text(gpu, "LOCAL", LOOK_TAG).w;
        let led = look.led_ink(&t);
        let ink = if local { look.local_ink(&t) } else { led.unwrap_or(t.ink2) };
        x -= room + 10.0;
        if led.is_some() {
            quads.extend(look.led_window(&c, Rect::new(x, cy - 11.0, room + 10.0, 22.0)));
        }
        self.put(quads, &shown, x + 5.0 + (room - shown.w) / 2.0, cy - shown.h / 2.0, ink, 1.0);
        x -= 7.0;
        // The slide.
        let slide = Rect::new(x - 46.0, cy - 11.0, 46.0, 22.0);
        quads.extend(look.line_switch(&c, slide, self.line_knob(self.frame_now)));
        x = slide.x;
        self.button(Rect::new(x - 2.0, cy - 13.0, right - x + 2.0, 26.0), Button::Line);
        x
    }

    /// The room the top bar's other items take whole, right to left from
    /// FIND (REVIEW, a held page, the lens, the depth line uncut): what the
    /// cost readout must leave free to be drawn.
    pub(in crate::scene) fn top_rest(&mut self, small: bool) -> f32 {
        let tag_face = self.label_face(LOOK_TAG);
        let key_face = self.label_face(LOOK_KEY);
        // (words, look, the most it's given, the room round it)
        let mut items: Vec<(String, Look, f32, f32)> = Vec::new();
        let review = self.review_rows_all().len();
        if review > 0 {
            items.push((self.label(&format!("REVIEW {review}")), tag_face, f32::MAX, 26.0));
        }
        if let Some(held) = self.hold.as_ref().and_then(|id| self.graph.get(id)).map(|p| p.title.clone()) {
            items.push((format!("{} {} ×", self.label("HOLDING"), self.label_title(&held)), tag_face, if small { 120.0 } else { 220.0 }, 26.0));
        }
        let lens_words = match self.lens.as_deref().map(crate::scene::lens_name) {
            Some(name) => self.label_title(&name),
            None => self.label("ALL"),
        };
        let extra = if self.look().led_ink(&self.theme).is_some() { 10.0 } else { 0.0 };
        items.push((format!("{} {lens_words}", self.label("LENS")), tag_face, if small { 90.0 } else { 160.0 }, 46.0 + extra));
        let levels = self.depth().unwrap_or(0);
        let back = self.history.iter().rev().find(|id| **id != self.focus && self.graph.get(id).is_some()).and_then(|id| self.graph.get(id)).map(|p| p.title.clone());
        if levels > 0 || back.is_some() {
            let mut parts = Vec::new();
            if levels > 0 {
                parts.push(if small { self.label(&format!("{levels} IN")) } else { format!("{levels} level{} in", if levels == 1 { "" } else { "s" }) });
            }
            if let Some(back) = &back {
                parts.push(if small { format!("⌫ {back}") } else { format!("Bksp history: {back}") });
            }
            items.push((parts.join(" · "), if small { tag_face } else { key_face }, f32::MAX, 30.0));
        }
        let s = self.scale;
        let items: Vec<_> = items.into_iter().map(|(words, look, most, room)| (words, self.px(look), most, room)).collect();
        items.into_iter().map(|(words, look, most, room)| (self.text.measure(&words, look) / s).min(most) + room).sum()
    }

    /// Font size (logical px) for the top-bar `TEST` pill (must stay >= 12 px).
    pub(crate) const FRESH_PILL_FONT_PX: f32 = 12.0;

    /// Draws the compact `TEST` pill in the top bar when running in `--fresh`
    /// sandbox mode (uses theme tokens only). Returns the right edge `x`.
    fn fresh_test_pill_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, x: f32, cy: f32) -> f32 {
        let t = self.theme.clone();
        let s = self.scale;
        let label = self.text(gpu, "TEST", Look::data(Self::FRESH_PILL_FONT_PX).bold());
        let dot = 6.0f32;
        let pad_x = 7.0f32;
        let gap = 5.0f32;
        let pill_w = (pad_x + dot + gap + label.w + pad_x).ceil();
        let pill_h = (label.h + 6.0).max(20.0).ceil();
        let py = (cy - pill_h / 2.0).round();
        let rad = 4.0 * s;
        quads.push(Quad::rounded((x * s).round(), (py * s).round(), (pill_w * s).round(), (pill_h * s).round(), rad, t.disputed, 0.16));
        quads.push(Quad::outline((x * s).round(), (py * s).round(), (pill_w * s).round(), (pill_h * s).round(), rad, 1.0 * s, 0.0, t.disputed, 0.65));
        let dot_x = x + pad_x;
        let dot_y = (cy - dot / 2.0).round();
        quads.push(Quad::rounded((dot_x * s).round(), (dot_y * s).round(), (dot * s).round(), (dot * s).round(), (dot / 2.0) * s, t.disputed, 1.0));
        self.put(quads, &label, dot_x + dot + gap, cy - label.h / 2.0, t.ink, 1.0);
        x + pill_w
    }

    /// Font size (logical px) for the top-bar library chip (must stay >= 12 px).
    pub(crate) const LIBRARY_CHIP_FONT_PX: f32 = 12.0;

    /// Active library's folder name for the top-bar chip, truncated cleanly past 22 chars.
    fn library_chip_name(&self) -> Option<String> {
        let name = self.dir.file_name()?.to_str()?;
        if name.is_empty() {
            return None;
        }
        if name.chars().count() > 22 {
            let short: String = name.chars().take(21).collect();
            Some(format!("{short}…"))
        } else {
            Some(name.to_string())
        }
    }

    /// Estimated logical width (including trailing gap) reserved for the library chip.
    fn library_chip_width(&mut self) -> f32 {
        let Some(name) = self.library_chip_name() else { return 0.0 };
        let s = self.scale;
        let label = format!("{name} ▾");
        let text_w = self.text.measure(&label, self.px(Look::read(Self::LIBRARY_CHIP_FONT_PX).bold())) / s;
        (8.0 + text_w + 8.0).ceil() + 8.0
    }

    /// Draws the quiet clickable library-name chip in the map top bar when
    /// `avail` leaves room without colliding with right-side controls.
    /// Returns the chip's right edge `x` when drawn.
    fn library_chip_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, x: f32, cy: f32, avail: f32) -> Option<f32> {
        let name = self.library_chip_name()?;
        if avail < 48.0 {
            return None;
        }
        let t = self.theme.clone();
        let s = self.scale;
        let pad_x = 8.0f32;
        let face = Look::read(Self::LIBRARY_CHIP_FONT_PX).bold();
        let caret_w = self.text.measure(" ▾", self.px(face)) / s;
        let max_name_w = avail - pad_x * 2.0 - caret_w;
        if max_name_w < 16.0 {
            return None;
        }
        let fitted_name = self.fit_chip_name(&name, face, max_name_w);
        let shown = self.text(gpu, &format!("{fitted_name} ▾"), face);
        let chip_w = (pad_x + shown.w + pad_x).ceil();
        if chip_w > avail {
            return None;
        }
        let chip_h = (shown.h + 6.0).max(22.0).ceil();
        let py = (cy - chip_h / 2.0).round();
        let rect = Rect::new(x, py, chip_w, chip_h);
        let hovered = self.bar_hover == Some(Button::Library);
        let bg = if hovered { t.raised } else { t.cell };
        let border = if hovered { t.focus } else { t.rule };
        let rad = 4.0 * s;
        quads.push(Quad::rounded((x * s).round(), (py * s).round(), (chip_w * s).round(), (chip_h * s).round(), rad, bg, 1.0));
        quads.push(Quad::outline((x * s).round(), (py * s).round(), (chip_w * s).round(), (chip_h * s).round(), rad, 1.0 * s, 0.0, border, 1.0));
        self.put(quads, &shown, x + pad_x, cy - shown.h / 2.0, t.ink, 1.0);
        self.button(rect, Button::Library);
        Some(rect.right())
    }

    /// Truncates `name` with `…` until it fits within `max_w` logical px.
    fn fit_chip_name(&mut self, name: &str, face: Look, max_w: f32) -> String {
        let px = self.px(face);
        let s = self.scale;
        if self.text.measure(name, px) / s <= max_w {
            return name.to_string();
        }
        let chars: Vec<char> = name.chars().collect();
        let mut end = chars.len();
        while end > 1 {
            end -= 1;
            let cand = format!("{}…", chars[..end].iter().collect::<String>());
            if self.text.measure(&cand, px) / s <= max_w {
                return cand;
            }
        }
        "…".to_string()
    }

    /// Top-bar library chip hit rect from the last drawn frame, if any (tests).
    #[cfg(test)]
    pub(crate) fn library_chip_rect(&self) -> Option<Rect> {
        self.buttons.iter().find(|(_, b)| *b == Button::Library).map(|(r, _)| *r)
    }

    /// Contrast checks for the top-bar library chip in `t`: `(what, ratio, needed)`.
    #[cfg(test)]
    pub(crate) fn library_chip_contrasts(t: &crate::theme::Theme) -> Vec<(String, f32, f32)> {
        use crate::theme::contrast;
        vec![
            ("library chip text (idle)".into(), contrast(t.ink, t.cell), 4.5),
            ("library chip caret (idle)".into(), contrast(t.ink2, t.cell), 4.5),
            ("library chip text (hover)".into(), contrast(t.ink, t.raised), 4.5),
            ("library chip caret (hover)".into(), contrast(t.ink2, t.raised), 4.5),
        ]
    }

    /// Minimum `x` of all right-side top-bar buttons from the last frame (tests).
    #[cfg(test)]
    pub(crate) fn top_right_buttons_min_x(&self) -> Option<f32> {
        self.buttons
            .iter()
            .filter(|(r, b)| {
                r.y < self.layout.top.bottom()
                    && matches!(b, Button::Lens | Button::Review | Button::Cost | Button::LetGo | Button::Line)
            })
            .map(|(r, _)| r.x)
            .reduce(f32::min)
    }

    /// Contrast checks for the `--fresh` top-bar `TEST` pill in `t`: `(what, ratio, needed)`.
    #[cfg(test)]
    pub(crate) fn test_pill_contrasts(t: &crate::theme::Theme) -> Vec<(String, f32, f32)> {
        use crate::theme::contrast;
        let blend = |fg: crate::theme::Rgb, bg: crate::theme::Rgb, a: f32| -> crate::theme::Rgb {
            [0, 1, 2].map(|i| (fg[i] as f32 * a + bg[i] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8)
        };
        let top_ground = blend(t.disputed, t.bench, 0.16);
        let top_ground_cab2 = blend(t.disputed, t.bench2, 0.16);
        let welcome_pill_ground = blend(t.disputed, t.die, 0.16);
        let welcome_notice_ground = blend(t.disputed, t.bench2, 0.12);
        vec![
            ("top TEST pill text (bench)".into(), contrast(t.ink, top_ground), 4.5),
            ("top TEST pill dot (bench)".into(), contrast(t.disputed, top_ground), 3.0),
            ("top TEST pill text (bench2/cab2)".into(), contrast(t.ink, top_ground_cab2), 4.5),
            ("top TEST pill dot (bench2/cab2)".into(), contrast(t.disputed, top_ground_cab2), 3.0),
            ("welcome TEST · SANDBOX pill text".into(), contrast(t.ink, welcome_pill_ground), 4.5),
            ("welcome TEST · SANDBOX pill dot".into(), contrast(t.disputed, welcome_pill_ground), 3.0),
            ("welcome sandbox notice title".into(), contrast(t.ink, welcome_notice_ground), 4.5),
            ("welcome sandbox notice body".into(), contrast(t.ink2, welcome_notice_ground), 4.5),
        ]
    }
}
