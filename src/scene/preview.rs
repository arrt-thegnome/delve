//! The empty die under the map (most pages have a
//! short row of children or none, so the bottom half sat empty).
//!
//! - **Taller children:** when the children fit on one row with room under
//!   it, each plate grows (all to the same height) to show its whole title
//!   and the first line or two of its text. `kid_height` measures what they
//!   need; `plex` decides whether they get it.
//! - **The preview:** in what's left under them (`Layout::preview`), the
//!   selected cell's kind, link words, title, sources and the opening of
//!   its text, drawn like the notes. Nothing selected: one quiet hint line.
//!   It reads, it doesn't act: a click opens the page, like its cell.
//!   Its content fades in (0.15 s) when the selection changes, with motion
//!   on; a plain cut with it off.

use super::*;

/// The children's title lines, and the text under them, on a taller plate.
pub(super) const TITLE_LINE: f32 = 18.0;
pub(super) const TITLE_LINES: usize = 6;
pub(super) const EXCERPT_LINE: f32 = 17.0;
pub(super) const EXCERPT_LINES: usize = 2;
pub(super) const LOOK_EXCERPT: Look = Look::read(13.0);
/// Under the text on a plate: the label line and its margins.
pub(super) const FOOT: f32 = 25.0;
/// Over the title: the kind line and its margins (a topic's sits 2 lower).
const HEAD: f32 = 29.0;

const LOOK_KIND: Look = Look::data(12.0);
const LOOK_TITLE: Look = Look::read(19.0).bold();
const LOOK_META: Look = Look::data(12.5);
const LOOK_HINT: Look = Look::data(12.0);
const BODY_SIZE: f32 = 14.5;
const PAD: f32 = 16.0;
/// The content's fade when the selection changes (one shot, under 0.2 s).
pub(super) const FADE: Duration = Duration::from_millis(150);

/// The preview's cached height requirement and fade-in clock (`Scene::preview`).
#[derive(Default)]
pub(super) struct PreviewState {
    pub(super) kid_need: Option<(u64, f32)>,
    pub(super) since: Option<(String, Instant)>,
    pub(super) cache: Option<PreviewCache>,
}
/// The most of a page's text laid out for the preview (it shows a few lines).
const BODY_CHARS: usize = 900;

pub(super) struct PreviewCache {
    key: (String, u32, u64),
    pub(super) pieces: Vec<NotePiece>,
}

/// The start of a page's text as one plain line: the first paragraph that
/// isn't a heading, code or a table, with its Markdown taken off
/// (`[[Name]]` keeps the name, `[text](url)` the text, a page link named by
/// its file name the page's title).
#[cfg(test)]
pub(super) fn excerpt(graph: &crate::graph::Graph, body: &str) -> String {
    plain(graph, &first_paragraph(body))
}

/// A child cell's few words: the excerpt without what every page repeats.
/// A bold lead-in ending in a colon ("**What the book says** [primary,
/// full text] (1):") goes, and so do grades in brackets and citation
/// numbers, so the words left are the page's own.
pub(super) fn cell_excerpt(graph: &crate::graph::Graph, body: &str) -> String {
    let raw = first_paragraph(body);
    let mut text = raw.as_str();
    if let Some(after) = text.strip_prefix("**") {
        if let Some(end) = after.find("**") {
            let lead = &after[..end];
            let mut rest = after[end + 2..].trim_start();
            // The grade may sit in code marks: `[primary, full text]`.
            // A link ([[Page]] or [text](url)) is never a grade.
            let ticked = rest.strip_prefix('`');
            if let Some(n) = grade_len(ticked.unwrap_or(rest)) {
                let after = &ticked.unwrap_or(rest)[n..];
                rest = if ticked.is_some() { after.strip_prefix('`').unwrap_or(after) } else { after }.trim_start();
            }
            if let Some(n) = citation_len(rest) {
                rest = rest[n..].trim_start();
            }
            if let Some(r) = rest.strip_prefix(':') {
                text = r;
            } else if lead.trim_end().ends_with(':') {
                text = rest;
            }
        }
    }
    // Then grades in brackets ("[primary, extract]") and citations ("(1)",
    // "(2, 4)", "(1, 1:27:32)") wherever they are; links are words by now.
    let words = plain(graph, text);
    let mut out = String::new();
    let mut from = 0;
    let mut at = 0;
    while let Some(found) = words[at..].find(" [").into_iter().chain(words[at..].find(" (")).min() {
        let start = at + found;
        let group = &words[start + 1..];
        match grade_len(group).or_else(|| citation_len(group)) {
            Some(n) => {
                out.push_str(&words[from..start]);
                from = start + 1 + n;
                at = from;
            }
            None => at = start + 1,
        }
    }
    out.push_str(&words[from..]);
    out.trim().to_string()
}

/// The length of a grade in brackets at the start of `text` ("[primary,
/// extract]"), not a link: no "[[" and no "(" right after the "]".
fn grade_len(text: &str) -> Option<usize> {
    let inner = text.strip_prefix('[').filter(|i| !i.starts_with('['))?;
    let close = inner.find(']')?;
    (!inner[close + 1..].starts_with('(')).then_some(close + 2)
}

/// The length of a citation at the start of `text`: "(1)", "(2, 4)",
/// "(1, 1:27:32)", "(1, 0:58–1:02)". The first item is a source number of at
/// most 3 digits, so a year ("(1950)", "(2016–2023)") is never one.
fn citation_len(text: &str) -> Option<usize> {
    let inner = text.strip_prefix('(')?;
    let close = inner.find(')')?;
    let mut items = inner[..close].split(',').map(str::trim);
    let first = items.next()?;
    let number = !first.is_empty() && first.len() <= 3 && first.chars().all(|c| c.is_ascii_digit());
    let rest_ok = items.all(|i| !i.is_empty() && i.chars().all(|c| c.is_ascii_digit() || matches!(c, ':' | '–' | '-' | ' ')));
    (number && rest_ok).then_some(close + 2)
}

/// The first paragraph that isn't a heading, code or a table, joined into
/// one line, Markdown still on.
fn first_paragraph(body: &str) -> String {
    let mut out = String::new();
    let mut fenced = false;
    for line in body.lines() {
        let l = line.trim();
        if l.starts_with("```") {
            fenced = !fenced;
            if !out.is_empty() {
                break;
            }
            continue;
        }
        if fenced || l.starts_with('#') || l.starts_with('|') || l.starts_with("<!--") || l.starts_with("---") {
            if out.is_empty() {
                continue;
            }
            break;
        }
        if l.is_empty() {
            if out.is_empty() {
                continue;
            }
            break;
        }
        // A quote's > and a list's marker go; bold's ** stays for cell_excerpt.
        let l = l.trim_start_matches('>').trim_start();
        let l = ["- ", "* ", "+ "].iter().find_map(|m| l.strip_prefix(m)).unwrap_or(l).trim_start();
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(l);
        if out.len() > 400 {
            break;
        }
    }
    out
}

/// Markdown marks off one line: `[[Name]]` → Name, `[text](url)` → text,
/// `[name.md](name.md)` → the page's title (`wiki::page_links_as_words`),
/// emphasis and code marks gone.
fn plain(graph: &crate::graph::Graph, text: &str) -> String {
    let text = wiki::page_links_as_words(graph, text);
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(open) = rest.find('[') {
        // An image's `!` goes with it (its alt words stay).
        out.push_str(rest[..open].strip_suffix('!').unwrap_or(&rest[..open]));
        let after = &rest[open..];
        if let Some(inner) = after.strip_prefix("[[") {
            if let Some(end) = inner.find("]]") {
                out.push_str(&inner[..end]);
                rest = &inner[end + 2..];
                continue;
            }
        } else if let Some(close) = after.find("](") {
            if let Some(end) = after[close..].find(')') {
                out.push_str(&after[1..close]);
                rest = &after[close + end + 1..];
                continue;
            }
        }
        out.push('[');
        rest = &after[1..];
    }
    out.push_str(rest);
    out.replace("**", "").replace("__", "").replace(['*', '`'], "")
}

/// A taller plate's height for `title_lines` of title and `excerpt_lines`
/// of text (as `station_quads` draws them), each line `k` times its
/// height at 100% (`Scene::line_k`: the title's, the text's).
fn need(title_lines: usize, excerpt_lines: usize, k: (f32, f32)) -> f32 {
    let text = if excerpt_lines > 0 { 4.0 + EXCERPT_LINE * k.1 * excerpt_lines as f32 } else { 0.0 };
    (HEAD + TITLE_LINE * k.0 * title_lines as f32 + text + FOOT).ceil()
}

impl Scene {
    /// How tall the centre's children would like their plates: enough for
    /// the longest title in full and two lines of text (0 when today's
    /// plates show it all, or there are too many to fit one row anyway).
    pub(super) fn kid_height(&mut self) -> f32 {
        let kids: Vec<(String, String)> = self.neighbours.children.iter().filter_map(|n| self.graph.get(&n.id)).map(|p| (p.title.clone(), cell_excerpt(&self.graph, &p.body))).collect();
        if kids.is_empty() || kids.len() > 16 {
            return 0.0;
        }
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        (&self.focus, (self.scale * 100.0) as u32, &kids).hash(&mut hash);
        let key = hash.finish();
        if let Some((k, h)) = self.preview.kid_need {
            if k == key {
                return h;
            }
        }
        let s = self.scale;
        let room = (plex::PLATE_W - 16.0) * s;
        let mut most = 0.0f32;
        let look = draw::LOOK_PLATE;
        let k = (self.line_k(look), self.line_k(LOOK_EXCERPT));
        for (title, text) in &kids {
            let t = self.text.wrap(title, self.px(look), room, TITLE_LINES).len();
            let e = if text.is_empty() { 0 } else { self.text.wrap(text, self.px(LOOK_EXCERPT), room, EXCERPT_LINES).len() };
            most = most.max(need(t, e, k));
        }
        let h = if most > plex::PLATE_H { most } else { 0.0 };
        self.preview.kid_need = Some((key, h));
        h
    }

    /// The page the preview shows: the selected cell's (not the centre's,
    /// whose notes are in the side panel).
    pub(super) fn preview_page(&self) -> Option<(Group, Neighbour)> {
        let Selection::Cell(group, index) = self.selection else { return None };
        // (The fold of agent pages has none.)
        self.list(group).get(index).filter(|n| n.id != super::fold::FOLD_ID).cloned().map(|n| (group, n))
    }

    /// The preview's content fading in now.
    pub(super) fn preview_busy(&self, now: Instant) -> bool {
        self.layout.preview.is_some() && self.preview.since.as_ref().is_some_and(|(_, start)| crate::motion::pending(*start, now, FADE))
    }

    /// Whether a point is on a preview that a click would open.
    pub(super) fn over_preview(&self, x: f32, y: f32) -> bool {
        !self.zooming(crate::clock::now()) && self.preview_page().is_some() && self.layout.preview.is_some_and(|r| r.contains(x, y))
    }

    /// A click on the preview opens its page, as a click on its cell does
    /// (zooming in from the cell). True when it did.
    pub(super) fn click_preview(&mut self, x: f32, y: f32, now: Instant) -> bool {
        if self.zooming(now) || !self.over_preview(x, y) {
            return false;
        }
        let Some((_, n)) = self.preview_page() else { return false };
        self.go(&n.id, now, true);
        true
    }

    /// The preview under the map, or its hint line with nothing selected.
    pub(super) fn preview_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let mut quads = Vec::new();
        let Some(r) = self.layout.preview else { return quads };
        let t = self.theme.clone();
        let s = self.scale;
        let now = self.frame_now;
        let Some((group, n)) = self.preview_page() else {
            self.preview.since = None;
            // Only where there's something to select.
            if self.layout.groups.iter().any(|g| !g.stations.is_empty()) {
                let words = self.label("SELECT A CELL (ARROWS) TO PREVIEW IT");
                let hint = self.text(gpu, &words, LOOK_HINT);
                // On the die, not the glass: the theme's own ink.
                let dim = self.theme.dim;
                self.put(&mut quads, &hint, r.x + PAD, r.y + 4.0, dim, 1.0);
            }
            return quads;
        };
        let Some(page) = self.graph.get(&n.id).cloned() else { return quads };
        // A new page in it: fade in (motion on), else a cut.
        if self.preview.since.as_ref().is_none_or(|(id, _)| *id != n.id) {
            self.preview.since = Some((n.id.clone(), now));
        }
        let alpha = match self.preview.since.as_ref().filter(|_| self.hover_motion_on()).and_then(|(_, start)| crate::motion::playing(*start, now, FADE)) {
            Some(p) => crate::motion::smooth(p),
            None => 1.0,
        };
        // The box: the die's ground with a frame, like the key.
        quads.extend(self.look().preview(&self.ctx(), r));
        let content = quads.len();
        let (x, w) = (r.x + PAD, r.w - 2.0 * PAD);
        let mut y = r.y + 12.0;
        // Its kind, where it sits, and the link's words in the label's colour.
        let (kind, _) = draw::kind_of(&page);
        let side = match group {
            Group::Parents => "PARENT",
            Group::Jumps => "JUMP",
            Group::Children => "CHILD",
            Group::Siblings => "BESIDE IT",
        };
        let mut head = format!("{kind}{} · {side}", if page.proposed { " · AGENT'S" } else { "" });
        let stance = match n.stance {
            Stance::For => "FOR · ",
            Stance::Against => "AGAINST · ",
            Stance::None => "",
        };
        if group == Group::Siblings {
            head.push_str(" · NOT LINKED HERE");
        }
        let head = self.label(&head);
        // (The link's words after the kind: lower case where labels are.)
        let stance = &if self.look().label_words().sentence { crate::looks::lower_case(stance) } else { stance.to_string() };
        let (kind_line, _) = self.fitted(gpu, &head, self.label_face(LOOK_KIND), w);
        self.put(&mut quads, &kind_line, x, y, t.ink2, alpha);
        if group != Group::Siblings {
            let (trace, words) = draw::trace_of(&n);
            let lx = x + kind_line.w + 14.0;
            let room = x + w - lx;
            let colour = if trace == crate::silicon::Trace::Agent { t.agent } else { draw::label_ink(&t, n.label) };
            let sentence = self.look().label_words().sentence;
            let words: Vec<String> = words.iter().map(|w| if sentence { crate::looks::lower_case(w) } else { w.clone() }).collect();
            let kind_look = self.px(LOOK_KIND);
            if let Some(word) = words.iter().map(|w| format!("{stance}{w}")).find(|w| self.text.measure(w, kind_look) <= room * s) {
                let shown = self.text(gpu, &word, LOOK_KIND);
                self.put(&mut quads, &shown, lx, y, colour, alpha);
            }
        }
        y += kind_line.h + 6.0;
        // The full title (up to 3 lines).
        let lines = self.text.wrap(&page.title, self.px(LOOK_TITLE), w * s, 3);
        for line in &lines {
            let shown = self.text(gpu, line, LOOK_TITLE);
            self.put(&mut quads, &shown, x, y, t.ink_bright, alpha);
            y += 25.0;
        }
        // When, where, how many sources.
        let mut meta: Vec<String> = Vec::new();
        if !page.dates.is_empty() {
            meta.push(page.dates.clone());
        }
        if !page.place.is_empty() {
            meta.push(page.place.clone());
        }
        let k = page.sources.len();
        meta.push(if k == 0 { "no sources".into() } else { format!("{k} source{}", if k == 1 { "" } else { "s" }) });
        let (meta, _) = self.fitted(gpu, &meta.join(" · "), LOOK_META, w);
        self.put(&mut quads, &meta, x, y + 2.0, t.ink2, alpha);
        y += meta.h + 12.0;
        // The opening of its text, drawn like the notes, down to the hint.
        let hint = self.text(gpu, "ENTER OR CLICK OPENS IT", LOOK_HINT);
        let foot = r.bottom() - 10.0 - hint.h;
        // (A picture in it no taller than most of the room left.)
        let max_h = ((foot - 6.0 - y) * file_pictures::MOST_OF_NOTES).floor().max(16.0);
        let cache = self.preview_pieces(gpu, &page, w, max_h);
        let pieces = &cache.pieces;
        let mut cut = false;
        for piece in pieces {
            let top = y + piece.y;
            // A file chip or picture: whole, or the preview stops before it
            // (it reads, it doesn't act: a click opens the page, as anywhere
            // on it).
            if let Some(chip) = &piece.chip {
                if top + piece.shown.h > foot - 6.0 {
                    cut = true;
                    break;
                }
                self.file_piece_quads(&mut quads, chip, Rect::new(x + piece.x, top, piece.shown.w, piece.shown.h), alpha);
                continue;
            }
            if top + piece.shown.h > foot - 6.0 {
                // A paragraph is one piece: show the whole lines of it that fit.
                cut = true;
                // (Reading text: its line at the reading size, `sizes.rs`.)
                let line = self.logical_size(Look::read(BODY_SIZE).for_reading()) * 1.55;
                let fit = ((foot - 6.0 - top) / line).floor();
                if fit >= 1.0 {
                    let mut one = Vec::new();
                    self.put(&mut one, &piece.shown, x + piece.x, top, crate::theme::NO_TINT, alpha);
                    let h = (fit * line * s).round();
                    quads.extend(one.into_iter().map(|q| q.clipped((r.x * s).round(), (top * s).round(), (r.w * s).round(), h)));
                }
                break;
            }
            self.put(&mut quads, &piece.shown, x + piece.x, top, crate::theme::NO_TINT, alpha);
            if let Some((marker, mx)) = &piece.marker {
                self.put(&mut quads, marker, x + mx, y + piece.y, t.dim, alpha);
            }
        }
        let empty = pieces.is_empty();
        self.preview.cache = Some(cache);
        if empty {
            let none = self.text(gpu, "No notes yet.", Look { italic: true, ..Look::read(BODY_SIZE).for_reading() });
            self.put(&mut quads, &none, x, y, t.dim, alpha);
        }
        let more = if cut || page.body.chars().count() > BODY_CHARS { "MORE IN ITS NOTES · ENTER OR CLICK OPENS IT" } else { "ENTER OR CLICK OPENS IT" };
        let more = self.label(more);
        let hint = self.text(gpu, &more, LOOK_HINT);
        self.put(&mut quads, &hint, x, foot, t.dim, alpha);
        // Kept inside the box.
        let (cx, cy, cw, ch) = ((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round());
        for q in quads.iter_mut().skip(content).filter(|q| q.clip.is_none()) {
            *q = q.clone().clipped(cx, cy, cw, ch);
        }
        quads
    }

    /// The page's text, up to `BODY_CHARS`, as note pieces (cached; the
    /// caller puts the cache back in `preview_cache`).
    fn preview_pieces(&mut self, gpu: &Gpu, page: &Thought, width: f32, max_h: f32) -> PreviewCache {
        use std::hash::{Hash, Hasher};
        let t = self.theme.clone();
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        let chips = file_chips::held(&self.dir, std::iter::once(page.file.clone()).filter(|f| !f.is_empty()).chain(wiki::embeds(&page.body).into_iter().map(|e| e.name)));
        (&page.body, &page.file, &chips, format!("{t:?}")).hash(&mut hash);
        let names: Vec<String> = wiki::embeds(&page.body).into_iter().map(|e| e.name).collect();
        let stamps = file_pictures::stamps(&self.dir, &names);
        if !stamps.is_empty() {
            (stamps, self.pictures.failures, max_h as u32).hash(&mut hash);
        }
        let key = (page.id.clone(), (width * self.scale) as u32, hash.finish());
        if let Some(cache) = self.preview.cache.take().filter(|c| c.key == key) {
            return cache;
        }
        // Whole paragraphs, up to the cut.
        let mut body = String::new();
        for para in page.body.split("\n\n") {
            if !body.is_empty() && body.len() + para.len() > BODY_CHARS {
                break;
            }
            body.push_str(para);
            body.push_str("\n\n");
        }
        // The work's file and each `![[name]]` as chips, as the notes draw them.
        let (body, embeds) = file_chips::embeds_as_blocks(body.trim());
        let (body, targets) = wiki::marked(&self.graph, &body);
        let body = file_chips::file_line_markdown(&page.file) + &body;
        let mut pieces = if body.trim().is_empty() { Vec::new() } else { self.note_pieces(gpu, &body, width, BODY_SIZE, &Theme { fg: t.ink, ..t.clone() }, &targets) };
        self.chip_up(gpu, &mut pieces, &page.file, &embeds, width, max_h);
        PreviewCache { key, pieces }
    }
}
