//! Files in the text (10.2a-3): a page's `file:` line and each `![[name]]`
//! in its text, drawn as a chip in the reading text (the mock-up's
//! `.chip`): a rounded box on its own line, a type letter, the name, and
//! `TYPE · SIZE` (and "the work's file" for the `file:` line). A name not
//! in `files/` draws dashed, in the alarm colour, and says MISSING in
//! words. A click opens the file in its system app; a missing one only
//! says why.
//!
//! How they get in among the pieces: the text goes through the notes'
//! Markdown as usual, with each `![[name]]` moved onto its own block and
//! written escaped so it reads back as itself, and the `file:` line put at
//! the end of what's drawn above the text (`notes_head`). After layout
//! (`chip_up`), a block that reads exactly as an expected line, in order,
//! becomes a chip: it keeps its lines (a copy copies the line as written)
//! and is drawn as the chip instead of its words. Everything else draws
//! exactly as before.

use super::text_select::LinkTarget;
use super::*;

/// A chip's height, logical px: its padding, the name's line, the kind line.
pub(super) const CHIP_H: f32 = 52.0;
/// Inside the chip: its padding, the type box and the gap after it.
const PAD: f32 = 10.0;
const ICON_W: f32 = 22.0;
const ICON_H: f32 = 26.0;
const GAP: f32 = 10.0;
/// Below this width the right-hand tag gives its room to the name.
const TAG_FROM: f32 = 420.0;
const LOOK_CHIP_NAME: Look = Look::read(14.0).bold();
const LOOK_CHIP_META: Look = Look::data(13.0);
const LOOK_CHIP_ICON: Look = Look::data(13.0).bold();

/// What a missing chip says, after its name.
pub(super) const MISSING: &str = "MISSING: not in files/ on this machine. Not synced yet, or renamed outside Delve";

/// One chip, laid out: its file, and its words made at its width.
#[derive(Clone)]
pub(super) struct FileChip {
    pub name: String,
    /// `files/` holds it (a plain file).
    pub present: bool,
    /// The page's `file:` line, not an `![[name]]` (its words say so; the
    /// tests ask it).
    #[cfg_attr(not(test), allow(dead_code))]
    pub file_line: bool,
    letter: Shown,
    name_shown: Shown,
    meta: Shown,
    tag: Option<Shown>,
    /// An `![[name]]` of a picture `files/` holds: drawn as the picture
    /// (`file_pictures.rs`), not a chip.
    pub picture: Option<super::file_pictures::Inline>,
}

/// A type letter and the word for a file, by its extension: P for a PDF,
/// I an image, V video, A audio, F anything else; the word is the
/// extension in capitals ("FILE" with none).
pub(super) fn kind_of(name: &str) -> (char, String) {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).filter(|e| !e.is_empty() && e.len() <= 8).unwrap_or_default();
    let letter = match ext.as_str() {
        "pdf" => 'P',
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "tif" | "tiff" | "avif" | "heic" => 'I',
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" => 'V',
        "mp3" | "ogg" | "opus" | "flac" | "wav" | "m4a" | "aac" => 'A',
        _ => 'F',
    };
    (letter, if ext.is_empty() { "FILE".into() } else { ext.to_uppercase() })
}

/// A size in words: "10 B", "2 KB", "6.2 MB", "1.4 GB" (1024s).
pub(super) fn size_words(bytes: u64) -> String {
    const K: f64 = 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < K * K {
        format!("{} KB", (b / K).round())
    } else if b < K * K * K {
        format!("{:.1} MB", b / (K * K))
    } else {
        format!("{:.1} GB", b / (K * K * K))
    }
}

/// Text with every ASCII punctuation mark escaped, so Markdown draws it
/// exactly as written.
fn escaped(text: &str) -> String {
    text.chars().flat_map(|c| if c.is_ascii_punctuation() { vec!['\\', c] } else { vec![c] }).collect()
}

/// The `file:` line as the notes draw it above the text (its own block).
pub(super) fn file_line_markdown(name: &str) -> String {
    if name.trim().is_empty() {
        return String::new();
    }
    format!("file\\: {}{CHIP_MARK}\n\n", escaped(name.trim()))
}

/// Ends each block written to become a chip (an invisible word joiner),
/// so a code example that draws the same words (`` `![[a.pdf]]` ``, as
/// `delve import` wrote embeds) is never taken for it. `chip_up` takes it
/// off the block's words again, so a copy never carries it.
const CHIP_MARK: char = '\u{2060}';

/// The text with each `![[name]]` (outside code) on a block of its own,
/// written so it draws as itself, and the names in order.
pub(super) fn embeds_as_blocks(text: &str) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut names = Vec::new();
    let mut last = 0;
    for embed in wiki::embeds(text) {
        out.push_str(&text[last..embed.range.start]);
        out.push_str(&format!("\n\n\\!\\[\\[{}\\]\\]{CHIP_MARK}\n\n", escaped(&embed.name)));
        names.push(embed.name);
        last = embed.range.end;
    }
    out.push_str(&text[last..]);
    (out, names)
}

/// What the chips for a page depend on besides its text: each named
/// file's size, or None where `files/` doesn't hold it (for the notes'
/// cache key, so a file arriving or going redraws them).
pub(super) fn held(dir: &Path, names: impl Iterator<Item = String>) -> Vec<(String, Option<u64>)> {
    let folder = delve::files::files_dir(dir);
    names.map(|name| {
        let size = delve::files::valid_name(&name).then(|| std::fs::metadata(folder.join(&name)).ok()).flatten().filter(|m| m.is_file()).map(|m| m.len());
        (name, size)
    }).collect()
}

/// A piece's lines as one text, as a copy joins them.
fn joined(lines: &[crate::text::TextLine]) -> String {
    lines.iter().enumerate().map(|(i, l)| if i + 1 < lines.len() { format!("{}{}", l.text, l.after) } else { l.text.clone() }).collect()
}

impl Scene {
    /// After the notes' Markdown is laid out: the block that reads as the
    /// `file:` line (`file`, if any) and the blocks that read as each
    /// `![[name]]` of `embeds` (in order) become chips `width` wide, or
    /// pictures no taller than `max_h` (`file_pictures.rs`), and the pieces
    /// under each move down by what it grew.
    pub(super) fn chip_up(&mut self, gpu: &Gpu, pieces: &mut [NotePiece], file: &str, embeds: &[String], width: f32, max_h: f32) {
        let mut want_file = (!file.trim().is_empty()).then(|| format!("file: {}{CHIP_MARK}", file.trim()));
        let mut next = 0;
        let mut shift = 0.0;
        for p in pieces.iter_mut() {
            p.y += shift;
            if p.marker.is_some() {
                continue;
            }
            let text = joined(&p.lines);
            let found = if want_file.as_deref() == Some(text.as_str()) {
                want_file = None;
                Some((file.trim().to_string(), true))
            } else if embeds.get(next).is_some_and(|n| text == format!("![[{n}]]{CHIP_MARK}")) {
                next += 1;
                Some((embeds[next - 1].clone(), false))
            } else {
                None
            };
            let Some((name, file_line)) = found else { continue };
            // The mark off its words, so a copy reads as the line written.
            if let Some(last) = p.lines.last_mut() {
                if let Some(cut) = last.text.strip_suffix(CHIP_MARK).map(str::len) {
                    last.text.truncate(cut);
                    last.glyphs.retain(|g| g.end <= cut);
                }
            }
            // A picture's line draws the picture; the `file:` line stays a chip.
            let picture = if file_line { None } else { self.inline_picture(gpu, &name, width, max_h) };
            let (picture, problem) = match picture {
                Some(Ok(picture)) => (Some(picture), None),
                Some(Err(why)) => (None, Some(why)),
                None => (None, None),
            };
            let h = picture.as_ref().map_or(CHIP_H, |p| p.piece_h());
            shift += h - p.shown.h;
            p.shown.h = h;
            p.shown.w = width;
            p.x = 0.0;
            p.links.clear();
            p.urls.clear();
            let mut chip = self.make_chip(gpu, name, file_line, width, problem.as_deref());
            chip.picture = picture;
            p.chip = Some(chip);
        }
    }

    /// A chip's words, made at `width`: the name cut with "…" to fit, the
    /// kind line (or MISSING's, or why a picture can't be shown), and the
    /// tag on the right where there's room.
    fn make_chip(&mut self, gpu: &Gpu, name: String, file_line: bool, width: f32, problem: Option<&str>) -> FileChip {
        let size = held(&self.dir, std::iter::once(name.clone()))[0].1;
        let present = size.is_some();
        let (letter, kind) = kind_of(&name);
        let letter = self.text(gpu, &if present { letter.to_string() } else { "?".into() }, LOOK_CHIP_ICON);
        let meta = match (size, problem) {
            (Some(bytes), Some(why)) => format!("{kind} · {} · can't be shown: {why}", size_words(bytes)),
            (Some(bytes), None) => format!("{kind} · {}{}", size_words(bytes), if file_line { " · the work's file" } else { "" }),
            (None, _) => MISSING.to_string(),
        };
        // The tag on the right only where the name and kind line fit whole
        // beside it: the words come first.
        let room = width - PAD - ICON_W - GAP - PAD;
        let tag = (width >= TAG_FROM).then(|| self.text(gpu, if present { "click opens" } else { "scan lists it" }, LOOK_CHIP_META));
        let needs = self.text(gpu, &name, LOOK_CHIP_NAME).w.max(self.text(gpu, &meta, LOOK_CHIP_META).w);
        let tag = tag.filter(|t| needs <= room - t.w - GAP);
        let room = room - tag.as_ref().map_or(0.0, |t| t.w + GAP);
        let (name_shown, _) = self.fitted(gpu, &name, LOOK_CHIP_NAME, room);
        let (meta, _) = self.fitted(gpu, &meta, LOOK_CHIP_META, room);
        FileChip { name, present, file_line, letter, name_shown, meta, tag, picture: None }
    }

    /// Draws `chip` in `r` (logical px): its ground and ring (dashed, in
    /// the alarm colour, when missing), the type box and letter, the name,
    /// the kind line and the tag. No motion.
    pub(super) fn chip_quads(&self, quads: &mut Vec<Quad>, chip: &FileChip, r: Rect, alpha: f32) {
        let t = &self.theme;
        let s = self.scale;
        let round = |v: f32| (v * s).round();
        let (x, y, w, h) = (round(r.x), round(r.y), round(r.w), round(r.h));
        let line = s.max(1.0).round();
        let (ring, dash) = if chip.present { (t.cell_edge, 0.0) } else { (t.alarm, round(4.0)) };
        quads.push(Quad::rounded(x, y, w, h, round(6.0), t.cell, alpha));
        quads.push(Quad::outline(x, y, w, h, round(6.0), line, dash, ring, alpha));
        // The type box, centred down the chip.
        let icon = Rect::new(r.x + PAD, r.y + (r.h - ICON_H) / 2.0, ICON_W, ICON_H);
        let icon_ring = if chip.present { t.ink2 } else { t.alarm };
        quads.push(Quad::outline(round(icon.x), round(icon.y), round(icon.w), round(icon.h), round(2.0), round(2.0), dash, icon_ring, alpha));
        self.put(quads, &chip.letter, icon.x + (icon.w - chip.letter.w) / 2.0, icon.y + (icon.h - chip.letter.h) / 2.0, t.ink, alpha);
        // The name over the kind line.
        let words_x = icon.right() + GAP;
        let words_h = chip.name_shown.h + chip.meta.h;
        let top = r.y + (r.h - words_h) / 2.0;
        self.put(quads, &chip.name_shown, words_x, top, t.ink, alpha);
        self.put(quads, &chip.meta, words_x, top + chip.name_shown.h, if chip.present { t.ink2 } else { t.alarm }, alpha);
        if let Some(tag) = &chip.tag {
            self.put(quads, tag, r.right() - PAD - tag.w, r.y + (r.h - tag.h) / 2.0, t.ink2, alpha);
        }
    }

    /// A click on a chip: its file opens in the system app (queued for the
    /// App); a missing one says so in Just changed. True: it was a chip.
    pub(super) fn open_chip(&mut self, name: &str) -> bool {
        let path = delve::files::files_dir(&self.dir).join(name);
        if !delve::files::valid_name(name) || !path.is_file() {
            self.say(format!("{name} isn't in files/ on this machine"), false);
            return true;
        }
        if super::pdf_pane::is_pdf(name) {
            return self.open_pdf(name);
        }
        self.note_links.open_file = Some(path);
        self.say(format!("Opened {name}"), false);
        true
    }

    /// A file a chip's click queued for the system app.
    pub fn take_open_file(&mut self) -> Option<PathBuf> {
        self.note_links.open_file.take()
    }

    /// The hit `chip` gets: a chip where it's drawn whole in `clip`; a
    /// picture (taller than a chip, so often cut by a scroll) on the part
    /// of it that shows.
    pub(super) fn chip_hit(chip: &FileChip, at: Rect, clip: Rect, links: &mut Vec<(Rect, LinkTarget)>) {
        if chip.picture.is_some() {
            let (top, bottom) = (at.y.max(clip.y), at.bottom().min(clip.bottom()));
            if bottom > top {
                links.push((Rect::new(at.x, top, at.w, bottom - top), LinkTarget::File(chip.name.clone())));
            }
        } else if at.y >= clip.y && at.bottom() <= clip.bottom() {
            links.push((at, LinkTarget::File(chip.name.clone())));
        }
    }

    /// Tests: the chips in the notes as laid out last frame: where
    /// (logical px, in the notes' window), the name, whether `files/`
    /// holds it, whether it's the `file:` line.
    #[cfg(test)]
    pub fn test_chips(&self) -> Vec<(Rect, String, bool, bool)> {
        let (x, top) = (self.body_column().0, self.text_top());
        let Some(notes) = &self.notes else { return Vec::new() };
        notes.pieces.iter().filter_map(|p| p.chip.as_ref().map(|c| (Rect::new(x + p.x, top + p.y, p.shown.w, p.shown.h), c.name.clone(), c.present, c.file_line))).collect()
    }
}

/// The words and the ring a chip draws, in `t`: (what, ratio, needed).
/// Words 4.5:1 on the chip's ground; the ring 3:1 on the panels the notes
/// sit on (the bench, the terminal's glass).
#[cfg(test)]
pub(crate) fn contrasts(t: &Theme) -> Vec<(String, f32, f32)> {
    use crate::theme::contrast;
    let mut out = Vec::new();
    for (what, fg) in [("name", t.ink), ("letter", t.ink), ("kind line", t.ink2), ("tag", t.ink2), ("MISSING", t.alarm)] {
        out.push((format!("words: {what} on the chip"), contrast(fg, t.cell), 4.5));
    }
    for (ground, name) in [(t.bench, "bench"), (t.screen, "screen")] {
        for (what, fg) in [("ring", t.cell_edge), ("missing ring", t.alarm)] {
            out.push((format!("mark: {what} on {name}"), contrast(fg, ground), 3.0));
        }
    }
    out.push(("mark: type box on the chip".into(), contrast(t.ink2, t.cell), 3.0));
    out
}

#[cfg(test)]
mod tests;
