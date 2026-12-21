//! What the Files pane says of a web page's kept copy (step 10.10b-2d-3):
//! a file `files-web.txt` lists for a link is that link's copy, so it's
//! never UNLINKED, though no page names it. Its row's second line is
//! `Copy of SITE/PATH` where a page's title would be, and its preview adds
//! the link and the day it was kept. A library with a kept copy also keeps
//! its preview in a window too short for one otherwise (`files_share`).

use delve::files::Copy;

use super::super::file_chips::{kind_of, size_words};
use super::super::web_pane::day_words;
use super::super::*;
use super::draw::{kind_words, GROUP_H, LOOK_FOOT, LOOK_HINT, MORE, PREVIEW_ROWS, ROW_H};
use super::preview::PAD;
use super::Row;

/// With a kept copy listed, the preview stays while this many rows show
/// whole under it, and a heading.
const COPY_ROWS: f32 = 2.0;
/// The preview's space above and below where the rows need the rest.
const PAD_TIGHT: f32 = 6.0;
/// MORE beside the foot's keys.
const MORE_BESIDE: &str = "MORE BELOW";
/// The foot's last key.
const ESC_CLOSE: &str = " · Esc close";

impl Row {
    /// UNLINKED: no page names it, it's no web page's kept copy, and it has
    /// no highlights file (one with highlights is kept).
    pub fn unlinked(&self) -> bool {
        self.unnamed() && self.highlights.is_none()
    }

    /// Neither a page nor the record names it: its mark is dashed.
    pub(super) fn unnamed(&self) -> bool {
        self.pages.is_empty() && self.copies.is_empty()
    }

    /// " · +N" for the links past the first it's a copy of.
    fn more_links(&self) -> String {
        match self.copies.len() {
            0 | 1 => String::new(),
            n => format!(" · +{}", n - 1),
        }
    }
}

/// The links the file `name` is the copy of, in the record's order, each
/// once (two machines' lines merged can give one twice).
pub(super) fn copies_in(record: &[Copy], name: &str) -> Vec<Copy> {
    let mut out: Vec<Copy> = Vec::new();
    for copy in record.iter().filter(|c| c.name == name) {
        if !out.iter().any(|c| c.link == copy.link) {
            out.push(copy.clone());
        }
    }
    out
}

/// A link as its row says it: no scheme, and no `www.`.
fn short(link: &str) -> &str {
    let rest = link.split_once("://").map_or(link, |(_, rest)| rest);
    match rest.get(..4) {
        Some(www) if www.eq_ignore_ascii_case("www.") => &rest[4..],
        _ => rest,
    }
}

/// How the pane's height is shared: what's drawn above the rows.
pub(super) struct Share {
    /// The preview's height and its space above and below; None: no preview.
    pub(super) preview: Option<(f32, f32)>,
    /// The line on what the folder is.
    pub(super) what: bool,
    /// MORE BELOW goes beside the keys at the foot, not over the rows.
    pub(super) more_beside: bool,
}

impl Share {
    /// What says there are more rows.
    pub(super) fn more_words(&self) -> &'static str {
        if self.more_beside { MORE_BESIDE } else { MORE }
    }
}

impl Scene {
    /// Whether the preview shows, in a pane `w` wide whose rows and what's
    /// above them have `room`, `what_h` of it the line on the folder. It
    /// shows where PREVIEW_ROWS rows fit under it. With a kept copy listed,
    /// COPY_ROWS do, and a pane too short even for that leaves the folder's
    /// line out and draws the preview closer. The same whichever row is
    /// chosen, so the list holds still.
    pub(super) fn files_share(&mut self, gpu: &Gpu, rows: &[Row], w: f32, room: f32, what_h: f32, foot: &mut Vec<String>) -> Share {
        let row = (ROW_H * self.files_grow()).round();
        let h = self.files_preview_h(gpu, w);
        let more = self.text(gpu, MORE, LOOK_HINT);
        let least = GROUP_H + COPY_ROWS * row + 2.0;
        // Attach needs the usual six rows for its page choices.
        let copies = !self.files_attaching() && rows.iter().any(|r| !r.copies.is_empty());
        let under = room - what_h - h;
        if under >= PREVIEW_ROWS * row || (copies && under >= least + more.h + 6.0) {
            return Share { preview: Some((h, PAD)), what: true, more_beside: false };
        }
        // (The head says ESC: CLOSE, so the foot can leave it to MORE BELOW.)
        let keys = foot.first().map_or("", |l| l.strip_suffix(ESC_CLOSE).unwrap_or(l)).to_string();
        let more_beside = foot.len() == 1 && self.text(gpu, &keys, LOOK_FOOT).w + 16.0 + self.text(gpu, MORE_BESIDE, LOOK_HINT).w <= w;
        let h = h - 2.0 * (PAD - PAD_TIGHT);
        if copies && room - h >= least + if more_beside { 0.0 } else { more.h + 6.0 } {
            if more_beside {
                *foot = vec![keys];
            }
            return Share { preview: Some((h, PAD_TIGHT)), what: false, more_beside };
        }
        Share { preview: None, what: true, more_beside: false }
    }

    /// A row's second line in `room`, in `look`: an unlinked file's type and
    /// size; a used one's first page; else the link it's a copy of, "· +N"
    /// kept whole after a link that's cut; else its highlights.
    pub(super) fn files_second_words(&mut self, gpu: &Gpu, row: &Row, marked: bool, look: Look, room: f32) -> String {
        let lead = if marked { "marked · " } else { "" };
        if let Some(first) = row.pages.first() {
            let title = self.graph.get(first).map_or(first, |p| &p.title);
            let more = if row.pages.len() > 1 { format!(" · +{}", row.pages.len() - 1) } else { String::new() };
            return format!("{lead}{title}{more}");
        }
        if let Some(copy) = row.copies.first() {
            let (words, more) = (format!("{lead}Copy of {}", short(&copy.link)), row.more_links());
            let whole = format!("{words}{more}");
            if more.is_empty() || !self.fitted(gpu, &whole, look, room).1 {
                return whole;
            }
            let phys = self.px(look);
            // (A pixel spare, so the two together never cut again.)
            let left = room * self.scale - self.text.measure(&more, phys) - 1.0;
            return self.text.fit(&words, phys, left.max(0.0)).0 + &more;
        }
        match row.highlights {
            Some(n) => format!("{lead}{n} highlight{} · no page names it", if n == 1 { "" } else { "s" }),
            None => {
                let (letter, ext) = kind_of(&row.name);
                format!("{lead}{} · {}", kind_words(letter, ext).to_lowercase(), size_words(row.size))
            }
        }
    }

    /// The preview's lines on a copy, none wider than `max` pixels: the link
    /// as written, on two lines at most and then "…", and the day it was
    /// kept, when its line gives one.
    pub(super) fn files_copy_lines(&mut self, row: &Row, look: Look, max: f32) -> Vec<String> {
        let Some(copy) = row.copies.first() else { return Vec::new() };
        let (phys, more) = (self.px(look), row.more_links());
        let words = format!("Copy of {}", copy.link);
        let whole = format!("{words}{more}");
        let mut out = match self.text.fit(&whole, phys, max) {
            (whole, false) => vec![whole],
            (cut, true) => {
                let head = cut.strip_suffix('…').unwrap_or(&cut);
                // A link has no spaces to wrap at: after a mark in its second
                // half where there is one, else wherever the line is full.
                let mark = head.rfind(['/', '-', '.', '?', '&', '=']).map(|at| at + 1).filter(|at| *at > head.len() / 2);
                let (first, rest) = words.split_at(mark.unwrap_or(head.len()).min(words.len()));
                let left = (max - self.text.measure(&more, phys) - 1.0).max(0.0);
                vec![first.trim_end().to_string(), self.text.fit(rest.trim_start(), phys, left).0 + &more]
            }
        };
        if !copy.day.is_empty() {
            out.push(format!("Kept {}", day_words(&copy.day)));
        }
        out
    }
}
