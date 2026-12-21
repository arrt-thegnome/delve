//! The small pieces the bars and the board are drawn with: key caps, the
//! "new" light, word buttons, and words that roll when they change (reels).

use super::*;

/// The "new" light's word.
const LOOK_NEW: Look = Look::data(12.0).bold();

impl Scene {
    /// A key cap (`caps.rs`): words in a small box, and a button for that
    /// key/action. At rest as it always was; lifted under the pointer; sunk
    /// 1 px while pressed. Returns its width.
    pub(super) fn kbd_action(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, word: &str, pos: (f32, f32), bar: caps::Bar, action: Option<&str>) -> f32 {
        let (x, y) = pos;
        let t = self.theme.clone();
        let shown = self.text(gpu, word, LOOK_KEY);
        let id = caps::CapId { bar, label: word.to_string() };
        let chord = caps::chord(word);
        let r = Rect::new(x, y, shown.w + 10.0, caps::CAP_H);
        if chord.is_some() || action.is_some() {
            self.cap_drawn(&id, r, self.frame_now);
        }
        let (lift, down) = self.cap_state(&id, chord.as_ref(), self.frame_now);
        let sunk = if down { 1.0 } else { 0.0 };
        quads.extend(self.look().key_cap(&self.ctx(), r, lift, down));
        self.put(quads, &shown, x + 5.0, y + sunk + (caps::CAP_H - shown.h) / 2.0, t.ink, 1.0);
        if chord.is_some() || action.is_some() {
            self.caps.push(caps::Placed { rect: r, id, chord, action: action.map(str::to_string), dim: false });
        }
        r.w
    }

    /// How lifted a cap is now (its words beside it brighten with it).
    pub(super) fn cap_lift(&self, bar: caps::Bar, word: &str) -> f32 {
        self.cap_hover.level(&caps::CapId { bar, label: word.to_string() }, self.frame_now)
    }

    /// The "new" light for page `id`: an amber lamp and NEW on its own
    /// ground, ending at `right`, from `y`. When it first shows, the lamp
    /// blinks 3 times (1.1 s, steps) where motion is on, then stays lit
    /// until the page is visited; the word always says it. Returns its width.
    pub(super) fn new_light(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, right: f32, y: f32, id: &str) -> f32 {
        let t = self.theme.clone();
        let word = self.text(gpu, "NEW", LOOK_NEW);
        let lamp = 7.0;
        let w = 4.0 + lamp + 4.0 + word.w + 5.0;
        let h = (word.h + 2.0).max(15.0);
        let x = right - w;
        // Its blinks start once Delve has the keyboard (an agent usually
        // finishes while the user is elsewhere); until then it's just lit.
        if self.blinking() {
            self.new_seen.entry(id.to_string()).or_insert(self.frame_now);
        }
        let lit = match self.new_blink(id, self.frame_now) {
            Some((start, period, Some(end))) if self.blinking() && self.clock_at(self.frame_now) < end => crate::motion::blink_on(self.clock_at(self.frame_now), start, period),
            _ => true,
        };
        let at = lit.then_some([x + 4.0 + lamp / 2.0, y + h / 2.0]);
        quads.extend(self.look().new_light(&self.ctx(), Rect::new(x, y, w, h), at, lamp));
        self.put(quads, &word, x + 4.0 + lamp + 4.0, y + (h - word.h) / 2.0, t.new_ink, 1.0);
        w
    }

    /// A word button with an outline; lit draws it filled. Returns its rect.
    #[allow(clippy::too_many_arguments)] // Reads like the drawing helpers it sits with.
    pub(in crate::scene) fn word_button(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, word: &str, x: f32, y: f32, lit: bool, ink: Rgb) -> Rect {
        self.word_button_reel(gpu, quads, word, x, y, lit, ink, None)
    }

    /// `word_button` whose words roll when they change (`reel` names it).
    #[allow(clippy::too_many_arguments)] // Reads like the drawing helpers it sits with.
    pub(super) fn word_button_reel(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, word: &str, x: f32, y: f32, lit: bool, ink: Rgb, reel: Option<&str>) -> Rect {
        let t = self.theme.clone();
        let word = &self.label(word);
        let face = self.label_face(LOOK_TAG);
        let shown = self.text(gpu, word, face);
        let r = Rect::new(x, y, shown.w + 16.0, 22.0);
        quads.extend(self.look().word_button(&self.ctx(), r, lit, ink));
        // Lit: ink-bright words, the colour on the edge (a mark).
        let colour = if lit { t.ink_bright } else { t.ink2 };
        match reel {
            Some(key) => {
                self.reel(gpu, quads, key, word, face, f32::INFINITY, x + 8.0, y + (22.0 - shown.h) / 2.0, colour, 1.0);
            }
            None => self.put(quads, &shown, x + 8.0, y + (22.0 - shown.h) / 2.0, colour, 1.0),
        }
        r
    }

    /// Text cut to `max` with "…", as `fitted` cuts it (the words, not the picture).
    fn fit_words(&mut self, text: &str, look: Look, max: f32) -> String {
        if !max.is_finite() {
            return text.to_string();
        }
        let s = self.scale;
        let key = (TextKey { text: text.to_string(), face: look.face, size: (self.px(look).size * 10.0) as u32, bold: look.bold, italic: look.italic }, (max * s) as u32);
        if let Some((fit, _)) = self.fits.get(&key) {
            return fit.clone();
        }
        self.text.fit(text, self.px(look), max * s).0
    }

    /// Words that roll when they change while you watch (a reel named
    /// `key`, see `motion::Reels`): digits alone turn like a drum, anything
    /// else rolls the line in from below; both clipped to the line. Cut to
    /// `max` like `fitted`; returns what was drawn, settled.
    #[allow(clippy::too_many_arguments)] // Reads like `put`, which it stands in for.
    pub(in crate::scene) fn reel(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, key: &str, text: &str, look: Look, max: f32, x: f32, y: f32, colour: Rgb, alpha: f32) -> Shown {
        let shown = if max.is_finite() { self.fitted(gpu, text, look, max).0 } else { self.text(gpu, text, look) };
        let now = self.frame_now;
        let motion = self.rolling_counters_on();
        // The whole value decides whether it changed (a resize only cuts it
        // differently); both ends are cut to fit only to draw them.
        let Some(roll) = self.reels.see(key, text, now, motion) else {
            self.put(quads, &shown, x, y, colour, alpha);
            return shown;
        };
        let words = self.fit_words(text, look, max);
        let from = self.fit_words(&roll.from, look, max);
        let s = self.scale;
        let h = shown.h;
        // Clipped to the line's own height, as wide as anything.
        let clip = |q: Quad| q.clipped(-1.0e6, (y * s).round(), 2.0e6, (h * s).round());
        match crate::motion::drum(&from, &words) {
            Some(pieces) => {
                let e = crate::motion::back_out(roll.t);
                let mut prefix = String::new();
                for piece in pieces {
                    let px = x + self.text.measure(&prefix, self.px(look)) / s;
                    match piece {
                        crate::motion::Piece::Still(words) => {
                            let part = self.text(gpu, &words, look);
                            self.put(quads, &part, px, y, colour, alpha);
                            prefix.push_str(&words);
                        }
                        crate::motion::Piece::Digit { from, to } => {
                            // The drum: place k sits k lines down, showing its
                            // digit read round the drum; it turns the short
                            // way from `from` to `to`, a little past, and settles.
                            let at = crate::motion::drum_at(from, to, e);
                            let k = at.floor();
                            for d in [k, k + 1.0] {
                                let digit = char::from_digit(crate::motion::digit_at(d), 10).unwrap_or('0').to_string();
                                let part = self.text(gpu, &digit, look);
                                let mut one = Vec::new();
                                self.put(&mut one, &part, px, y + (d - at) * h, colour, alpha);
                                quads.extend(one.into_iter().map(clip));
                            }
                            prefix.push(char::from_digit(to as u32, 10).unwrap_or('0'));
                        }
                    }
                }
            }
            None => {
                let mut one = Vec::new();
                self.put(&mut one, &shown, x, y + crate::motion::roll_offset(roll.t) * h, colour, alpha);
                quads.extend(one.into_iter().map(clip));
            }
        }
        shown
    }
}
