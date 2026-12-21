//! The decision bar under the reader: what's asked, what each choice does
//! (`scope.rs`), and the buttons for it. Its height goes by the window
//! alone, so nothing moves from stop to stop. A button calls what its key
//! does; a dim one says why when it's pressed.

use super::*;
use crate::scene::Button;

/// A button on the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Previous,
    Next,
    Keep,
    Doubt,
    Question,
    Undo,
    /// At the review's end (`finish.rs`): the next page waiting, close for
    /// now, and dismiss the run from What's running.
    Waiting,
    Close,
    Dismiss,
}

impl Choice {
    /// At a stop, and at the review's end.
    const STOP: &'static [Choice] = &[Choice::Previous, Choice::Next, Choice::Keep, Choice::Doubt, Choice::Question, Choice::Undo];
    const END: &'static [Choice] = &[Choice::Previous, Choice::Waiting, Choice::Close, Choice::Dismiss, Choice::Undo];

    pub(super) fn row(ended: bool) -> &'static [Choice] {
        if ended { Choice::END } else { Choice::STOP }
    }

    /// Its word and its key. `long`: there's room to name it in full.
    fn words(self, long: bool) -> (&'static str, &'static str) {
        match self {
            Choice::Previous => ("Back", "←"),
            Choice::Next => ("Next", "→"),
            Choice::Keep => ("Keep", "K"),
            Choice::Doubt => ("Doubt", "D"),
            Choice::Question => ("Question", "Q"),
            Choice::Undo => ("Undo", "Ctrl+Z"),
            Choice::Waiting => ("Next waiting", "→"),
            Choice::Close => ("Close for now", "Esc"),
            Choice::Dismiss if long => ("Dismiss from What's running", "C"),
            Choice::Dismiss => ("Dismiss", "C"),
        }
    }

    /// The first of its group on the bar: it stands apart.
    fn apart(self) -> bool {
        matches!(self, Choice::Keep | Choice::Undo | Choice::Close)
    }
}

/// The widest label for the right arrow. Reserve its room on every stop.
const START: &str = "Start review";
/// The bar's words at least this wide name Dismiss in full.
const LONG_FROM: f32 = 820.0;

/// The reader's side at least this wide has the bar under it; in a
/// narrower window it runs across the whole window.
const UNDER_READER: f32 = 780.0;

/// The bar's measures: its room at the top and foot, the prompt's line,
/// each line under it and how many, and the buttons.
#[derive(Debug, Clone, Copy)]
struct Measure {
    pad: f32,
    prompt: Look,
    prompt_h: f32,
    line: Look,
    line_h: f32,
    lines: usize,
    button_h: f32,
    gap: f32,
}

impl Measure {
    fn of(window_h: f32) -> Measure {
        if window_h < 600.0 {
            Measure { pad: 7.0, prompt: Look::read(15.0).bold(), prompt_h: 21.0, line: Look::read(13.0), line_h: 18.0, lines: 2, button_h: 28.0, gap: 5.0 }
        } else if window_h < 760.0 {
            Measure { pad: 11.0, prompt: Look::read(17.0).bold(), prompt_h: 26.0, line: Look::read(13.0), line_h: 19.0, lines: 4, button_h: 32.0, gap: 8.0 }
        } else if window_h < 1000.0 {
            Measure { pad: 14.0, prompt: Look::read(18.0).bold(), prompt_h: 28.0, line: Look::read(14.0), line_h: 20.0, lines: 4, button_h: 34.0, gap: 12.0 }
        } else {
            Measure { pad: 20.0, prompt: Look::read(21.0).bold(), prompt_h: 34.0, line: Look::read(15.0), line_h: 22.0, lines: 4, button_h: 38.0, gap: 14.0 }
        }
    }

    fn height(&self) -> f32 {
        self.pad * 2.0 + self.prompt_h + self.line_h * self.lines as f32 + self.gap + self.button_h
    }
}

/// The bar has a line for each choice; a short window's has Keep's alone,
/// and the reader ends with the others'.
pub(super) fn bar_says_all(window_h: f32) -> bool {
    Measure::of(window_h).lines > 2
}

/// The bar's place at the foot of `body` (all under the header), given the
/// left side's width: (the bar, true when it's under the reader alone).
pub(super) fn bar_place(body: Rect, side: f32, window_h: f32) -> (Rect, bool) {
    let h = Measure::of(window_h).height().min(body.h);
    let under = body.w - side >= UNDER_READER;
    let x = if under { side } else { 0.0 };
    (Rect::new(x, body.bottom() - h, body.w - x, h), under)
}

impl Scene {
    /// Where the bar is, while the debrief has the window (the guide's outline).
    pub(in crate::scene) fn debrief_bar_rect(&self) -> Option<Rect> {
        self.debrief.as_ref().filter(|_| self.debrief_screen_on()).map(|p| p.nav.bar).filter(|r| r.h > 0.0)
    }

    /// Draws the bar and takes its buttons. Its words start where the
    /// reader's do.
    pub(super) fn choice_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>) {
        let Some(r) = self.debrief.as_ref().map(|p| p.nav.bar).filter(|r| r.h > 0.0) else { return };
        let t = self.theme.clone();
        let m = Measure::of(self.layout.size.1);
        let ground = nav_row::here_fill(&t);
        self.solid(quads, r, ground, 1.0);
        self.solid(quads, Rect::new(r.x, r.y, r.w, 1.0), t.agent, 1.0);
        let article = self.layout.notes;
        let x = if article.x >= r.x && r.w >= 600.0 { article.x } else { r.x + 12.0 };
        // Its words have all the room to the right; the buttons stay by the
        // reader.
        let room = r.right() - 12.0 - x;
        let w = room.min(if r.w >= 600.0 { article.w.max(600.0) } else { r.w });
        let asked = self.asked_here();
        let mut y = r.y + m.pad;
        let (prompt, _) = self.fitted(gpu, &asked.prompt, m.prompt, w);
        self.put(quads, &prompt, x, y + (m.prompt_h - prompt.h) / 2.0, t.ink_bright, 1.0);
        y += m.prompt_h;
        // Each has a line, and the first that need more take the lines left
        // over (in a short window Keep has them all: the reader says the
        // rest at its end).
        let rest = if m.lines > 2 { asked.rest } else { Vec::new() };
        let mut spare = m.lines - 1 - rest.len();
        for (i, words) in std::iter::once(&asked.keep).chain(&rest).enumerate() {
            let lines = self.text.wrap(words, self.px(m.line), room * self.scale, 1 + spare);
            spare -= lines.len().saturating_sub(1);
            for line in lines {
                let (shown, _) = self.fitted(gpu, &line, m.line, room);
                self.put(quads, &shown, x, y + (m.line_h - shown.h) / 2.0, if i == 0 { t.ink_bright } else { t.ink }, 1.0);
                y += m.line_h;
            }
        }
        self.choice_buttons(gpu, quads, (x, r.bottom() - m.pad - m.button_h), w, m.button_h);
    }

    /// The row of buttons: the steps, the choices, then undo.
    fn choice_buttons(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, (x, y): (f32, f32), w: f32, h: f32) {
        let t = self.theme.clone();
        let s = self.scale;
        let look = self.label_face(Look::data(if h >= 32.0 { 13.0 } else { 12.0 }));
        let keys = self.label_face(Look::data(12.0));
        let row = Choice::row(self.debrief_ended());
        let refused: Vec<bool> = row.iter().map(|c| self.choice_refused(*c).is_some()).collect();
        let answer = self.debrief.as_ref().and_then(Pane::active_stop) == Some(Stop::Answer);
        let esc_closes = self.esc_closes_debrief();
        let next = match self.step_to(1) {
            Ok(finish::Step::End) => "Finish",
            Ok(finish::Step::Stop(_)) if answer && self.covered_refused().is_none() => START,
            _ => "Next",
        };
        // Fill the first available primary action for this screen.
        let primary = |c: Choice| match c {
            Choice::Next => next == START,
            Choice::Keep | Choice::Waiting => true,
            Choice::Close => esc_closes,
            _ => false,
        };
        let first = row.iter().zip(&refused).find(|(c, dim)| !**dim && primary(**c)).map(|(c, _)| *c);
        // (It's in bold, to read on its fill.)
        let bold = |c: Choice| matches!(c, Choice::Keep | Choice::Waiting) || first == Some(c);
        let face = |look: Look, c: Choice| if bold(c) { look.bold() } else { look };
        let next_w = self.text(gpu, START, look.bold()).w;
        let drawn: Vec<_> = row
            .iter()
            .map(|c| {
                let (word, key) = c.words(w >= LONG_FROM);
                let word = self.text(gpu, if *c == Choice::Next { next } else { word }, face(look, *c));
                let room = if *c == Choice::Next { next_w } else { word.w };
                (*c, word, room, self.text(gpu, key, face(keys, *c)))
            })
            .collect();
        // Their padding and gaps take what room there is, up to a comfortable
        // most; the groups stand apart. (What each comes to, in `spare`.)
        let words: f32 = drawn.iter().map(|(_, _, room, key)| room + key.w).sum();
        let (count, groups) = (row.len() as f32, row.iter().filter(|c| c.apart()).count() as f32);
        let spare = ((w - words) / (count * 13.5 + (count - 1.0) * 2.0 + groups * 3.0)).clamp(0.5, 4.5);
        let (pad, inner, gap, apart) = (3.0 * spare, (2.5 * spare).min(6.0), 2.0 * spare, 5.0 * spare);
        let mut bx = x;
        for ((choice, word, word_w, key), dim) in drawn.into_iter().zip(refused) {
            if choice.apart() {
                bx += apart - gap;
            }
            let cap_w = key.w + inner * 2.0;
            let b = Rect::new(bx, y, pad * 2.0 + word_w + inner + cap_w, h);
            let (px, py, pw, ph) = ((b.x * s).round(), (b.y * s).round(), (b.w * s).round(), (b.h * s).round());
            let lit = first == Some(choice);
            let (ink, edge) = if lit { (t.bench, t.agent) } else if dim { (t.ink2, t.cell_edge) } else { (t.ink_bright, t.agent) };
            if lit {
                quads.push(Quad::rounded(px, py, pw, ph, 6.0 * s, t.agent, 1.0));
            } else {
                quads.push(Quad::rounded(px, py, pw, ph, 6.0 * s, t.bench, 1.0));
                quads.push(Quad::outline(px, py, pw, ph, 6.0 * s, silicon::px(1.0, s), if dim { 4.0 * s } else { 0.0 }, edge, 1.0));
            }
            let cy = y + h / 2.0;
            // Keep the buttons in place as Esc changes hands.
            let show_key = choice != Choice::Close || esc_closes;
            let left = if show_key { pad } else { (b.w - word.w) / 2.0 };
            self.put(quads, &word, b.x + left, cy - word.h / 2.0, ink, 1.0);
            if show_key {
                let cap = Rect::new(b.right() - pad - cap_w, cy - 9.0, cap_w, 18.0);
                quads.push(Quad::outline((cap.x * s).round(), (cap.y * s).round(), (cap.w * s).round(), (cap.h * s).round(), 3.0 * s, silicon::px(1.0, s), 0.0, if lit { t.bench } else { t.cell_edge }, 1.0));
                self.put(quads, &key, cap.x + inner, cy - key.h / 2.0, ink, 1.0);
            }
            self.button(b, Button::DebriefDecide(choice));
            bx += b.w + gap;
        }
    }

    /// Why a button can't act now (it's drawn dim), in its key's words.
    fn choice_refused(&self, choice: Choice) -> Option<String> {
        match choice {
            Choice::Previous => self.step_to(-1).err().map(String::from),
            Choice::Next | Choice::Waiting => self.step_to(1).err().map(String::from),
            Choice::Close => None,
            Choice::Dismiss => self.clear_refused(),
            Choice::Keep => self.decision_refused("K"),
            Choice::Doubt => self.decision_refused("D"),
            Choice::Question => self.decision_refused("Q"),
            Choice::Undo => self.undo.is_empty().then(|| "Nothing to undo".to_string()),
        }
    }

    /// A double-click belongs to the card under its first click, even when
    /// the progress screen has put a different button in the same place.
    pub(in crate::scene) fn debrief_choice_click(&mut self, choice: Choice, x: f32, y: f32, now: Instant) {
        use crate::scene::text_select::{MULTI_CLICK_DIST, MULTI_CLICK_WINDOW};
        let Some(pane) = self.debrief.as_mut() else { return };
        if let Some((when, px, py)) = pane.target.decision_click {
            if now.saturating_duration_since(when) <= MULTI_CLICK_WINDOW && (x - px).hypot(y - py) <= MULTI_CLICK_DIST {
                return;
            }
        }
        pane.target.decision_click = None;
        let at = pane.at;
        self.debrief_decide(choice, now);
        if matches!(choice, Choice::Keep | Choice::Doubt | Choice::Question) {
            if let Some(pane) = self.debrief.as_mut().filter(|p| p.at != at || p.ended) {
                // The next click may already be queued behind a slow save.
                pane.target.decision_click = Some((crate::clock::now(), x, y));
            }
        }
    }

    /// A button clicked: what its key does.
    pub(in crate::scene) fn debrief_decide(&mut self, choice: Choice, now: Instant) {
        // (The stop takes the keys back from a chat beside it.)
        if self.covered_refused().is_none() {
            self.debrief_chat_keys(false);
        }
        match choice {
            Choice::Previous => self.debrief_step(-1, now),
            Choice::Next | Choice::Waiting => self.debrief_step(1, now),
            Choice::Close => self.close_debrief(),
            Choice::Dismiss => self.debrief_clear(),
            Choice::Keep => self.debrief_keep(),
            Choice::Doubt => self.debrief_doubt(),
            Choice::Question => self.debrief_question(),
            Choice::Undo => self.undo(),
        }
    }
}
