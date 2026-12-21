//! The keep strip (step 10.10b-2d-1): a box under the reader's site strip,
//! above the article, saying where the copy stands (`keep.rs`): not kept
//! (unless the note under it offers `C`, `notes.rs`), keeping, kept, or why
//! not. A letter in a square at its left (`C`, or the
//! kept file's type letter), then a bold lead and the rest, wrapped, its
//! last line ending in `…` when the words outgrow it. It stays while the
//! article scrolls. Nothing in it moves.

use delve::web::Kind;

use super::super::file_chips::{kind_of, size_words};
use super::super::files_pane::MONTHS;
use super::super::*;
use super::keep::{KeepFor, Standing};

const LOOK_KEEP: Look = Look::read(14.0);
const LOOK_LEAD: Look = Look::read(14.0).bold();
const LOOK_MARK: Look = Look::data(12.0).bold();

/// The space round the box, and inside it.
const MARGIN: f32 = 16.0;
const ABOVE: f32 = 12.0;
const PAD: (f32, f32) = (11.0, 9.0);
/// The square with the letter, and the space after it.
const MARK: f32 = 22.0;
const MARK_GAP: f32 = 10.0;
/// The most lines: in a small box the article keeps its room.
const LINES: usize = 8;
const LINES_SMALL: usize = 3;
/// What the body under it keeps at least.
const BODY_MIN: f32 = 60.0;

/// The strip's words and its mark.
struct Strip {
    letter: char,
    /// The square's colour (a kept copy's letter takes it too).
    mark: Rgb,
    /// The box's left edge; none draws the box dashed.
    edge: Option<Rgb>,
    lead: String,
    rest: String,
}

/// A run of a line's words: its x from the line's left, and whether bold.
struct Run {
    x: f32,
    words: String,
    lead: bool,
}

/// "Dec 20 2026" for the record's `2026-12-20`; other text as it's written.
/// (The Files pane's preview says it too.)
pub(in crate::scene) fn day_words(day: &str) -> String {
    let parts: Vec<u32> = day.split('-').filter_map(|p| p.parse().ok()).collect();
    match parts[..] {
        [y, m @ 1..=12, d] => format!("{} {d} {y}", MONTHS[m as usize - 1]),
        _ => day.to_string(),
    }
}

/// `words` in pieces a line can break between, each with whether a space
/// comes before it: at spaces, and after a `-` or `/` (a file's name, a link).
fn pieces(words: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for word in words.split_whitespace() {
        for (i, piece) in word.split_inclusive(['-', '/']).enumerate() {
            out.push((piece.to_string(), i == 0));
        }
    }
    out
}

/// (what, colour, fill) for the strip's marks, which take 3:1 (its words:
/// `draw::contrast_pairs`).
#[cfg(test)]
pub(super) fn mark_pairs(t: &Theme) -> Vec<(&'static str, Rgb, Rgb)> {
    vec![("not kept", t.ink2, t.bench), ("keeping", t.guard, t.bench), ("kept", t.documented, t.bench), ("failed", t.alarm, t.bench)]
}

impl Scene {
    fn web_keep_words(&self) -> Option<Strip> {
        let t = &self.theme;
        let work = matches!(self.web_keep_key()?.what, KeepFor::Work(_));
        Some(match self.web_keep_standing()? {
            Standing::Not(Some(why)) => Strip { letter: 'C', mark: t.ink2, edge: None, lead: "Not kept.".into(), rest: format!("{why}.") },
            // (The note under it offers `C`: not twice.)
            Standing::Not(None) if self.web_note_offer().is_some() => return None,
            Standing::Not(None) if self.web_full_text() => {
                Strip { letter: 'C', mark: t.ink2, edge: None, lead: "archive.org item:".into(), rest: "showing its full-text file, not the viewer page. C keeps the text in files/.".into() }
            }
            Standing::Not(None) => {
                let whose = if work { "work" } else { "source" };
                Strip { letter: 'C', mark: t.ink2, edge: None, lead: "Not kept yet.".into(), rest: format!("C keeps a copy in files/, so the {whose} survives if the site goes.") }
            }
            Standing::Keeping(kind) => {
                let how = match kind {
                    Kind::Pdf => "Delve is fetching the PDF. This can take a minute; the window keeps working.",
                    Kind::Text => "Delve is writing its text to files/.",
                    _ => "A browser is printing the page to a PDF. This can take a minute; the window keeps working.",
                };
                Strip { letter: 'C', mark: t.ink2, edge: Some(t.guard), lead: "Keeping a copy…".into(), rest: how.into() }
            }
            Standing::Kept(copy) => {
                let (letter, _) = kind_of(&copy.name);
                let Some(bytes) = copy.bytes else {
                    return Some(Strip { letter, mark: t.ink2, edge: Some(t.guard), lead: "Its copy isn't here yet.".into(), rest: format!("{} isn't on this machine: sync brings it.", copy.name) });
                };
                let lead = if copy.day.is_empty() { "Kept".to_string() } else { format!("Kept {}", day_words(&copy.day)) };
                let whose = if work { " · the work's file. Enter reads it." } else { ". Every page that cites this exact link shows the copy. Enter reads it." };
                Strip { letter, mark: t.documented, edge: Some(t.documented), lead, rest: format!("as {} · {}{whose}", copy.name, size_words(bytes)) }
            }
            Standing::Failed(why, again) => {
                Strip { letter: 'C', mark: t.alarm, edge: Some(t.alarm), lead: if again { "The copy failed. C tries again." } else { "The copy failed." }.into(), rest: why }
            }
        })
    }

    /// `strip`'s words in lines no wider than `inner`, `most` at most: the
    /// last ends in `…` when there are more.
    fn keep_lines(&mut self, strip: &Strip, inner: f32, most: usize) -> Vec<Vec<Run>> {
        let s = self.scale;
        let wide = |scene: &mut Scene, words: &str, lead: bool| {
            let look = scene.px(if lead { LOOK_LEAD } else { LOOK_KEEP });
            scene.text.measure(words, look) / s
        };
        let space = wide(self, "x x", false) - wide(self, "xx", false);
        let lead = pieces(&strip.lead).into_iter().map(|p| (p, true));
        let mut left: Vec<((String, bool), bool)> = lead.chain(pieces(&strip.rest).into_iter().map(|p| (p, false))).collect();
        left.reverse();
        let mut lines: Vec<Vec<Run>> = vec![Vec::new()];
        let mut x = 0.0;
        while let Some(((mut piece, gap), lead)) = left.pop() {
            let mut w = wide(self, &piece, lead);
            let before = if gap && x > 0.0 { space } else { 0.0 };
            let line = lines.last_mut().expect("a line");
            if x > 0.0 && x + before + w > inner {
                if lines.len() == most {
                    self.keep_cut(&mut lines, inner);
                    return lines;
                }
                lines.push(Vec::new());
                x = 0.0;
                left.push(((piece, gap), lead));
                continue;
            }
            if w > inner && piece.chars().count() > 1 {
                // Too long for a line by itself: its end goes on the next.
                let mut end = piece.chars().count();
                while end > 1 && w > inner {
                    end -= 1;
                    w = wide(self, &piece.chars().take(end).collect::<String>(), lead);
                }
                left.push(((piece.chars().skip(end).collect(), false), lead));
                piece = piece.chars().take(end).collect();
            }
            match line.last_mut() {
                Some(run) if run.lead == lead => {
                    if before > 0.0 {
                        run.words.push(' ');
                    }
                    run.words.push_str(&piece);
                    let (at, words) = (run.x, run.words.clone());
                    x = at + wide(self, &words, lead);
                }
                _ => {
                    line.push(Run { x: x + before, words: piece, lead });
                    x += before + w;
                }
            }
        }
        lines
    }

    /// The last line ends in `…`, inside `inner`.
    fn keep_cut(&mut self, lines: &mut [Vec<Run>], inner: f32) {
        let Some(run) = lines.last_mut().and_then(|l| l.last_mut()) else { return };
        let look = self.px(if run.lead { LOOK_LEAD } else { LOOK_KEEP });
        run.words = self.text.fit(&format!("{}…", run.words), look, (inner - run.x) * self.scale).0;
    }

    /// The strip under `y` in the reader's `r`: where the body starts, `y`
    /// itself when there's none.
    pub(super) fn web_keep_strip(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, r: Rect, y: f32, small: bool) -> f32 {
        let Some(strip) = self.web_keep_words() else { return y };
        let t = self.theme.clone();
        let s = self.scale;
        let (x, w, top) = (r.x + MARGIN, r.w - MARGIN * 2.0, y + ABOVE);
        let left = PAD.0 + MARK + MARK_GAP;
        let line_h = self.text(gpu, &strip.lead, LOOK_LEAD).h;
        let room = ((r.bottom() - top - PAD.1 * 2.0 - BODY_MIN) / line_h).floor().max(1.0) as usize;
        let most = room.min(if small { LINES_SMALL } else { LINES });
        let lines = self.keep_lines(&strip, (w - left - PAD.0).max(40.0), most);
        let h = (line_h * lines.len() as f32).max(MARK) + PAD.1 * 2.0;

        let px = |v: f32| (v * s).round();
        let one = px(1.0).max(1.0);
        let dash = if strip.edge.is_none() { px(4.0) } else { 0.0 };
        quads.push(Quad::rounded(px(x), px(top), px(w), px(h), px(6.0), t.bench, 1.0));
        quads.push(Quad::outline(px(x), px(top), px(w), px(h), px(6.0), one, dash, t.kbd_edge, 1.0));
        if let Some(edge) = strip.edge {
            self.solid(quads, Rect::new(x, top + 2.0, 3.0, h - 4.0), edge, 1.0);
        }
        let mark = strip.mark;
        quads.push(Quad::outline(px(x + PAD.0), px(top + PAD.1), px(MARK), px(MARK), px(4.0), (1.5 * s).max(1.0), 0.0, mark, 1.0));
        let letter = self.text(gpu, &strip.letter.to_string(), LOOK_MARK);
        self.put(quads, &letter, x + PAD.0 + (MARK - letter.w) / 2.0, top + PAD.1 + (MARK - letter.h) / 2.0, if mark == t.documented { mark } else { t.ink_bright }, 1.0);
        let mut ly = top + PAD.1;
        for line in lines {
            for run in line {
                let (look, ink) = if run.lead { (LOOK_LEAD, t.ink_bright) } else { (LOOK_KEEP, t.ink2) };
                let shown = self.text(gpu, &run.words, look);
                self.put(quads, &shown, x + left + run.x, ly, ink, 1.0);
            }
            ly += line_h;
        }
        top + h
    }
}
