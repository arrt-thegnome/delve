//! The web reader's note box (step 10.10b-1d): one function gives each
//! note's heading, body lines and left edge, by kind and status, so no
//! body says its heading again; key names in the words (in backticks) are
//! drawn as key chips, as the welcome screen draws a key cap (`wel_cap`):
//! a `kbd` fill, a 1 px `kbd_edge` edge with a 2 px bottom, the data font,
//! the key's words in `ink`. A line wraps around chips and never splits
//! one; its height takes the chip's.

use delve::web::{Kind, WebPage};

use super::super::*;
use super::draw::grouped;
use super::keep::Standing;
use super::{host, State};

const LOOK_NOTE_HEAD: Look = Look::read(16.0).bold();
const LOOK_NOTE: Look = Look::read(15.0);
/// A key chip's words (the mock-up's `.k`: the data font at 13 px).
const LOOK_KEY: Look = Look::data(13.0);

/// The last line of every note.
const BROWSER: &str = "`Ctrl+Shift+W` opens it in your browser.";

/// What a note box says: its left edge's colour, the heading, the lines
/// (keys in backticks).
pub(super) struct Note {
    pub(super) edge: Rgb,
    pub(super) heading: String,
    pub(super) lines: Vec<String>,
}

/// What a note says of `C` where it keeps a page the reader can't show: its
/// own line, and Just changed's words when the page opens.
pub(super) struct Offer {
    line: &'static str,
    pub(super) said: String,
}

/// The note's heading for a page that isn't read (empty for an article
/// or text).
pub(super) fn heading(page: &WebPage) -> &'static str {
    match page.kind {
        Kind::Article | Kind::Text => "",
        Kind::Thin => "The reader found almost nothing here.",
        Kind::Blocked if page.status == 429 => "The site says too many requests.",
        Kind::Blocked if page.status == 503 => "The site is busy, or sent a robot check.",
        Kind::Blocked => "The site sent a robot check, not the article.",
        Kind::Dead if page.status == 401 => "The site wants you signed in.",
        Kind::Dead if page.status == 402 => "The site wants payment for this page.",
        Kind::Dead if matches!(page.status, 404 | 410) => "The site has no page here.",
        Kind::Dead => "The site answered with an error.",
        Kind::Pdf => "This link is a PDF, not a web page.",
        Kind::Other => "This link isn't a page the reader reads.",
    }
}

/// A page's body lines under its heading (`host`: where it answered from).
fn page_lines(page: &WebPage, host: &str) -> Vec<String> {
    let status = page.status;
    let line = match page.kind {
        Kind::Article | Kind::Text => return Vec::new(),
        Kind::Thin => format!("This site builds its text with scripts: the reader got {} {}.", grouped(page.words), if page.words == 1 { "word" } else { "words" }),
        Kind::Blocked if status == 429 => format!("{host} wants the reader to slow down (HTTP 429). Wait a little, then `R` tries again."),
        Kind::Blocked if status == 503 => format!("{host} answered HTTP 503. Wait a little, then `R` tries again."),
        // (A robot check can come with a 200: no status then. It may pass
        // on a second try, so it says R, as the mock-up's blocked note does.)
        Kind::Blocked if status >= 400 => format!("{host} answered with a \"checking your browser\" page (HTTP {status}), so there is nothing to read here. `R` tries again."),
        Kind::Blocked => format!("{host} answered with a \"checking your browser\" page, so there is nothing to read here. `R` tries again."),
        Kind::Dead if status == 401 => format!("{host} answered HTTP 401: the page needs an account. Your browser may already be signed in."),
        Kind::Dead if status == 402 => format!("{host} answered HTTP 402: the page is behind a paywall. Your browser may already have access."),
        Kind::Dead if matches!(status, 404 | 410) => format!("{host} answered HTTP {status}."),
        Kind::Dead => format!("{host} answered HTTP {status}, not the page."),
        // (Over the reader's cap: only its headers were asked for.)
        Kind::Pdf if page.bytes == 0 => "The reader didn't fetch it, so its size isn't known.".into(),
        Kind::Pdf => format!("It is {} KB.", grouped(page.bytes.div_ceil(1024).max(1))),
        Kind::Other => format!("It is {}.", if page.content_type.is_empty() { "of no stated type".to_string() } else { plain(&page.content_type) }),
    };
    vec![line]
}

/// A page's left edge: `guard` for thin and a sign-in or payment, `alarm`
/// for a robot check or a dead link, `rule` for a PDF or another type.
fn page_edge(page: &WebPage, t: &Theme) -> Rgb {
    match page.kind {
        Kind::Thin => t.guard,
        Kind::Dead if matches!(page.status, 401 | 402) => t.guard,
        Kind::Blocked | Kind::Dead => t.alarm,
        Kind::Pdf | Kind::Other | Kind::Article | Kind::Text => t.rule,
    }
}

/// A site's words with no backtick, so none draws as a key.
fn plain(words: &str) -> String {
    words.replace('`', "'")
}

/// The first letter up, a full stop at the end.
fn sentence(words: &str) -> String {
    let mut chars = words.chars();
    let mut out: String = chars.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
    out.push_str(chars.as_str());
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

/// `line`'s words and keys (in backticks): each word or key, whether it
/// is a key, and whether a space comes before it.
fn tokens(line: &str) -> Vec<(String, bool, bool)> {
    let mut out = Vec::new();
    let mut gap = false;
    for (i, part) in line.split('`').enumerate() {
        if i % 2 == 1 {
            if !part.is_empty() {
                out.push((part.to_string(), true, gap));
                gap = false;
            }
            continue;
        }
        let mut word = String::new();
        let mut word_gap = gap;
        for c in part.chars() {
            if c.is_whitespace() {
                if !word.is_empty() {
                    out.push((std::mem::take(&mut word), false, word_gap));
                }
                gap = true;
            } else {
                if word.is_empty() {
                    word_gap = gap;
                }
                word.push(c);
                gap = false;
            }
        }
        if !word.is_empty() {
            out.push((word, false, word_gap));
        }
    }
    out
}

/// One run of a laid-out note line: its x from the line's left, its
/// words, and whether it is a key chip.
struct Run {
    x: f32,
    words: String,
    key: bool,
}

/// A drawn row of a note: its runs (x, the words shown, a chip's width),
/// its height, ink and the gap under it.
type Row = (Vec<(f32, Shown, Option<f32>)>, f32, Rgb, f32);

impl Scene {
    /// The note's offer of `C`, while a thin page or a PDF link isn't kept
    /// and could be. The keep strip waits for it (`web_keep_words`).
    pub(super) fn web_note_offer(&self) -> Option<Offer> {
        let Some(State::Read(page)) = self.docs.web.open.as_ref().map(|o| &o.state) else { return None };
        let (line, said) = match page.kind {
            Kind::Thin => {
                let words = if page.words == 1 { "word" } else { "words" };
                ("`C` keeps it as a PDF instead (a browser prints the page, scripts and all), then `Enter` reads it.", format!("{} {words}: C keeps it as a PDF", grouped(page.words)))
            }
            Kind::Pdf => ("`C` keeps the file, then `Enter` reads it.", "A PDF link: C keeps the file".to_string()),
            Kind::Article | Kind::Text | Kind::Blocked | Kind::Dead | Kind::Other => return None,
        };
        matches!(self.web_keep_standing(), Some(Standing::Not(None))).then_some(Offer { line, said })
    }

    /// The note for the open state, if it isn't an article or text.
    pub(super) fn web_note(&self) -> Option<Note> {
        let open = self.docs.web.open.as_ref()?;
        let t = &self.theme;
        let (edge, heading, mut lines) = match &open.state {
            State::Reading => return None,
            State::Read(page) => {
                page.says()?;
                let site = plain(host(if page.final_url.is_empty() { &open.link } else { &page.final_url }));
                (page_edge(page, t), heading(page).to_string(), page_lines(page, &site))
            }
            State::Local => (t.guard, "LOCAL is on: Delve fetches nothing from the web.".to_string(), vec![format!("Reading this page would send its address to {}.", plain(host(&open.link))), "Turn LOCAL off in the top bar to read it here.".to_string()]),
            State::Failed(why) => (t.alarm, "Delve couldn't read the page.".to_string(), vec![format!("{} `R` tries again.", sentence(&plain(why)))]),
        };
        lines.extend(self.web_note_offer().map(|offer| offer.line.to_string()));
        lines.push(BROWSER.to_string());
        Some(Note { edge, heading, lines })
    }

    /// Logical width of `words` in `look`.
    fn note_width(&mut self, words: &str, look: Look) -> f32 {
        let physical = self.px(look);
        self.text.measure(words, physical) / self.scale
    }

    /// A key chip's size for `key` (logical): as `wel_cap`'s.
    fn chip_size(&mut self, key: &str) -> (f32, f32) {
        let size = self.logical_size(LOOK_KEY);
        let pad = (0.4 * size).round();
        let w = (self.note_width(key, LOOK_KEY) + 2.0 * pad).max((1.6 * size).round());
        (w, (size * 1.45).round() + 2.0)
    }

    /// `line` laid out in rows no wider than `inner`: words joined into
    /// runs, each key its own run, never split. A word too long for a
    /// row is cut with "…", as `wrap` cuts one.
    fn note_rows(&mut self, line: &str, inner: f32) -> Vec<Vec<Run>> {
        let space = self.note_width("x x", LOOK_NOTE) - self.note_width("xx", LOOK_NOTE);
        let mut rows: Vec<Vec<Run>> = vec![Vec::new()];
        let mut x = 0.0;
        for (words, key, gap) in tokens(line) {
            let mut words = words;
            let mut w = if key { self.chip_size(&words).0 } else { self.note_width(&words, LOOK_NOTE) };
            let mut lead = if gap && x > 0.0 { space } else { 0.0 };
            if x > 0.0 && x + lead + w > inner {
                rows.push(Vec::new());
                (x, lead) = (0.0, 0.0);
            }
            if !key && w > inner {
                let physical = self.px(LOOK_NOTE);
                words = self.text.fit(&words, physical, inner * self.scale).0;
                w = self.note_width(&words, LOOK_NOTE);
            }
            let row = rows.last_mut().expect("a row");
            match row.last_mut() {
                // Words after words: the same run.
                Some(last) if !key && !last.key => {
                    if lead > 0.0 {
                        last.words.push(' ');
                    }
                    last.words.push_str(&words);
                    let run_w = self.note_width(&last.words, LOOK_NOTE);
                    x = last.x + run_w;
                }
                _ => {
                    row.push(Run { x: x + lead, words, key });
                    x += lead + w;
                }
            }
        }
        rows
    }

    /// One note box at (`x`, `y`), `w` wide: its fill, edge and left
    /// stripe, the heading, the lines (the browser line last, in `ink`),
    /// keys as chips. Returns its height.
    pub(super) fn web_note_box(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, note: &Note, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme.clone();
        let s = self.scale;
        let (pad_x, pad_y) = (16.0, 14.0);
        let inner = (w - pad_x * 2.0).max(40.0);
        let mut rows: Vec<Row> = Vec::new();
        for line in self.text.wrap(&note.heading, self.px(LOOK_NOTE_HEAD), inner * s, 3) {
            let shown = self.text(gpu, &line, LOOK_NOTE_HEAD);
            let h = shown.h;
            rows.push((vec![(0.0, shown, None)], h, t.ink_bright, 2.0));
        }
        if let Some(last) = rows.last_mut() {
            last.3 = 8.0;
        }
        let count = note.lines.len();
        for (n, words) in note.lines.iter().enumerate() {
            let ink = if n + 1 == count { t.ink } else { t.ink2 };
            let laid = self.note_rows(words, inner);
            let k = laid.len();
            for (i, runs) in laid.into_iter().enumerate() {
                let mut row = Vec::new();
                let mut h: f32 = 0.0;
                for run in runs {
                    if run.key {
                        let (cw, ch) = self.chip_size(&run.words);
                        row.push((run.x, self.text(gpu, &run.words, LOOK_KEY), Some(cw)));
                        h = h.max(ch);
                    } else {
                        let shown = self.text(gpu, &run.words, LOOK_NOTE);
                        h = h.max(shown.h);
                        row.push((run.x, shown, None));
                    }
                }
                rows.push((row, h, ink, if i + 1 == k { 8.0 } else { 2.0 }));
            }
        }
        let h = pad_y * 2.0 + rows.iter().map(|(_, rh, _, gap)| rh + gap).sum::<f32>() - 8.0;
        let round = |v: f32| (v * s).round();
        let one = round(1.0).max(1.0);
        quads.push(Quad::rounded(round(x), round(y), round(w), round(h), round(8.0), t.bench, 1.0));
        quads.push(Quad::outline(round(x), round(y), round(w), round(h), round(8.0), one, 0.0, t.rule, 1.0));
        self.solid(quads, Rect::new(x, y + 2.0, 3.0, h - 4.0), note.edge, 1.0);
        let mut ly = y + pad_y;
        for (row, rh, ink, gap) in &rows {
            for (rx, shown, chip) in row {
                let left = x + pad_x + rx;
                match chip {
                    Some(cw) => self.key_chip(quads, shown, left, ly, *cw, *rh),
                    None => self.put(quads, shown, left, ly + ((rh - shown.h) / 2.0).round(), *ink, 1.0),
                }
            }
            ly += rh + gap;
        }
        h
    }

    /// A key chip `w` wide at (`x`, row top `y`), centred in a row `row_h`
    /// tall: as `wel_cap` draws a key.
    fn key_chip(&self, quads: &mut Vec<Quad>, shown: &Shown, x: f32, y: f32, w: f32, row_h: f32) {
        let t = &self.theme;
        let s = self.scale;
        let size = self.logical_size(LOOK_KEY);
        let h = (size * 1.45).round() + 2.0;
        let r = Rect::new(x, y + ((row_h - h) / 2.0).round(), w, h);
        let px = |v: f32| (v * s).round();
        quads.push(Quad::rounded(px(r.x), px(r.y), px(r.w), px(r.h), 4.0 * s, t.kbd, 1.0));
        quads.push(Quad::outline(px(r.x), px(r.y), px(r.w), px(r.h), 4.0 * s, s, 0.0, t.kbd_edge, 1.0));
        // (The bottom edge is 2 px, as a key's.)
        quads.push(Quad::rounded(px(r.x + 3.0), px(r.bottom() - 2.0), px(r.w - 6.0), px(1.0), 0.0, t.kbd_edge, 1.0));
        self.put(quads, shown, x + ((w - shown.w) / 2.0).round(), r.y + ((h - shown.h) / 2.0).round(), t.ink, 1.0);
    }
}
