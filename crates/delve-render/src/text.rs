//! Draws text into bitmaps on the CPU; the GPU then moves them around like
//! any picture. Bitmap, the markdown runs and the drawing loop started as
//! copies of Daybook's.

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, SwashCache, Weight};
use pulldown_cmark::{Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd};

use delve_base::label::Label;
pub use crate::text_select::{is_safe_web_url, url_host, GlyphSpan, TextLine, UrlBox};
use crate::text_select::{extract_lines, url_boxes, URL_META_BIT};
use crate::theme::{Rgb, Theme};

/// Premultiplied RGBA, 8 bits a channel, rows top to bottom.
#[derive(Debug, Clone)]
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

impl Bitmap {
    pub fn filled(w: u32, h: u32, rgba: [u8; 4]) -> Self {
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..w * h {
            data.extend_from_slice(&rgba);
        }
        Bitmap { w, h, data }
    }

    /// The top-left `w` by `h` of it, or itself if it's already that small.
    /// Keeps a picture within the largest the GPU takes.
    pub fn cropped(&self, w: u32, h: u32) -> Option<Bitmap> {
        if self.w <= w && self.h <= h {
            return None;
        }
        let (w, h) = (self.w.min(w), self.h.min(h));
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h {
            let at = (row * self.w * 4) as usize;
            data.extend_from_slice(&self.data[at..at + (w * 4) as usize]);
        }
        Some(Bitmap { w, h, data })
    }

    /// Lays a colour over one pixel, `alpha` being how much of it shows.
    pub fn blend(&mut self, x: i32, y: i32, rgb: Rgb, alpha: u8) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || alpha == 0 {
            return;
        }
        let at = ((y as u32 * self.w + x as u32) * 4) as usize;
        let a = alpha as u32;
        let keep = 255 - a;
        for channel in 0..3 {
            self.data[at + channel] = ((rgb[channel] as u32 * a + self.data[at + channel] as u32 * keep + 127) / 255) as u8;
        }
        self.data[at + 3] = ((255 * a + self.data[at + 3] as u32 * keep + 127) / 255) as u8;
    }
}

/// Which face (a role; the look names the font for each, `looks::Fonts`):
/// the reading face for names and notes, the data face for labels, counts,
/// keys and dates, the display face for titles, the brand's for DELVE.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Read,
    Data,
    Display,
    Brand,
    /// A claim and its text in the debrief: the first of `SERIFS`
    /// installed, else the reading face, in every look.
    Serif,
}

/// The serif faces looked for, in order. None is bundled.
const SERIFS: [&str; 4] = ["Georgia", "Liberation Serif", "Noto Serif", "DejaVu Serif"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub face: Face,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    /// Long text you read (the notes, the preview's text, the chat, the
    /// debrief, the run log): drawn at the reading size, not the UI size
    /// (Nov 29 2026, `scene/sizes.rs`). The text engine doesn't look at it.
    pub reading: bool,
}

impl Look {
    pub const fn read(size: f32) -> Self {
        Look { face: Face::Read, size, bold: false, italic: false, reading: false }
    }
    pub const fn data(size: f32) -> Self {
        Look { face: Face::Data, size, bold: false, italic: false, reading: false }
    }
    pub const fn display(size: f32) -> Self {
        Look { face: Face::Display, size, bold: false, italic: false, reading: false }
    }
    pub const fn brand(size: f32) -> Self {
        Look { face: Face::Brand, size, bold: false, italic: false, reading: false }
    }
    pub const fn serif(size: f32) -> Self {
        Look { face: Face::Serif, size, bold: false, italic: false, reading: false }
    }
    pub const fn bold(self) -> Self {
        Look { bold: true, ..self }
    }
    /// The same look, sized as reading text.
    pub const fn for_reading(self) -> Self {
        Look { reading: true, ..self }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct SpanStyle {
    bold: bool,
    italic: bool,
    mono: bool,
    scale: f32,
    colour: Option<Rgb>,
    /// A `[[Name]]` link: its number + 1 (0: not a link).
    link: usize,
}

const PLAIN: SpanStyle = SpanStyle { bold: false, italic: false, mono: false, scale: 1.0, colour: None, link: 0 };

/// The marks in note text (`LINK_OPEN` …), written by `wiki::marked`: in
/// the library's `marks.rs` since brief L, so the library draws nothing;
/// in the leaf crate `delve-base` since refactor 2c (`delve::marks` too).
pub use delve_base::marks::{DIM_CLOSE, DIM_OPEN, LINK_CLOSE, LINK_OPEN};
use delve_base::marks::LINK_BASE;
#[cfg(test)]
use delve_base::marks::link_mark;

/// Where the link marks are while reading text, across markdown events
/// (emphasis inside a name splits it into several).
#[derive(Default)]
struct Marks {
    /// Inside a link: its number + 1.
    link: usize,
    /// Just after `LINK_OPEN`: the next character is the number.
    numbered: bool,
    dim: bool,
}

impl Marks {
    /// Splits text at the marks into runs, each with its link and dimness.
    fn runs(&mut self, text: &str) -> Vec<(String, usize, bool)> {
        let mut out: Vec<(String, usize, bool)> = Vec::new();
        let mut current = String::new();
        let flush = |out: &mut Vec<(String, usize, bool)>, current: &mut String, link: usize, dim: bool| {
            if !current.is_empty() {
                out.push((std::mem::take(current), link, dim));
            }
        };
        for c in text.chars() {
            if self.numbered {
                self.numbered = false;
                self.link = (c as u32).checked_sub(LINK_BASE).map(|n| n as usize + 1).unwrap_or(1);
                continue;
            }
            match c {
                LINK_OPEN => {
                    flush(&mut out, &mut current, self.link, self.dim);
                    self.numbered = true;
                }
                LINK_CLOSE => {
                    flush(&mut out, &mut current, self.link, self.dim);
                    self.link = 0;
                }
                DIM_OPEN => {
                    flush(&mut out, &mut current, self.link, self.dim);
                    self.dim = true;
                }
                DIM_CLOSE => {
                    flush(&mut out, &mut current, self.link, self.dim);
                    self.dim = false;
                }
                _ => current.push(c),
            }
        }
        flush(&mut out, &mut current, self.link, self.dim);
        out
    }
}

/// Label words at the start of bold text get their label's colour, so
/// "**DOCUMENTED**, Lippmann" reads as a stamp.
fn label_colour(text: &str, theme: &Theme) -> Option<Rgb> {
    let first = text.trim_start().split(|c: char| !c.is_ascii_alphabetic()).next()?;
    // Notes also say UNSUPPORTED and UNVERIFIED; both read as disputed.
    if first == "UNSUPPORTED" || first == "UNVERIFIED" {
        return Some(theme.disputed);
    }
    match Label::parse(first)? {
        Label::Documented => Some(theme.documented),
        Label::Disputed => Some(theme.disputed),
        Label::False => Some(theme.false_),
        Label::None => None,
    }
}

/// One line of Markdown (a title) as its words alone: emphasis, code and
/// link marks gone. A star or underscore that marks nothing stays ("A*",
/// `snake_case`), and so does what would start a list or a heading.
pub fn plain_words(line: &str) -> String {
    if !line.contains(['*', '_', '`', '[', '~', '\\']) {
        return line.to_string();
    }
    // (A word before it: it's read as a line of text, whatever it starts with.)
    let led = format!("x {line}");
    let mut out = String::new();
    for event in Parser::new_ext(&led, Options::ENABLE_STRIKETHROUGH) {
        match event {
            Event::Text(words) | Event::Code(words) | Event::InlineHtml(words) => out.push_str(&words),
            Event::SoftBreak | Event::HardBreak => out.push(' '),
            _ => {}
        }
    }
    out.strip_prefix("x ").map_or_else(|| line.to_string(), str::to_string)
}

/// Turns markdown into styled runs of text (and validated web URLs for `[text](http/https)` links).
#[cfg(test)]
fn markdown_spans(markdown: &str, theme: &Theme) -> Vec<(String, SpanStyle)> {
    markdown_spans_with_urls(markdown, theme).0
}

fn markdown_spans_with_urls(markdown: &str, theme: &Theme) -> (Vec<(String, SpanStyle)>, Vec<String>) {
    let mut spans: Vec<(String, SpanStyle)> = Vec::new();
    let mut urls: Vec<String> = Vec::new();
    let mut style = PLAIN;
    let mut stack: Vec<SpanStyle> = Vec::new();
    let mut list_depth = 0usize;
    let mut cell = 0usize;

    let push = |spans: &mut Vec<(String, SpanStyle)>, text: &str, style: SpanStyle| match spans.last_mut() {
        Some((last, last_style)) if *last_style == style => last.push_str(text),
        _ => spans.push((text.to_string(), style)),
    };
    let block_end = |spans: &mut Vec<(String, SpanStyle)>| {
        if spans.last().is_none_or(|(text, _)| text.ends_with("\n\n")) {
            return;
        }
        let breaks = if spans.last().is_some_and(|(text, _)| text.ends_with('\n')) { "\n" } else { "\n\n" };
        if let Some((last, _)) = spans.last_mut() {
            last.push_str(breaks);
        }
    };

    let mut strong_start = false;
    let mut marks = Marks::default();
    for event in Parser::new_ext(markdown, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH) {
        match event {
            Event::Start(tag) => {
                stack.push(style);
                match tag {
                    Tag::Heading { level, .. } => {
                        style.bold = true;
                        style.scale = match level {
                            HeadingLevel::H1 => 1.4,
                            HeadingLevel::H2 => 1.22,
                            _ => 1.08,
                        };
                        style.colour = Some(theme.fg_bright);
                    }
                    Tag::Strong => {
                        style.bold = true;
                        strong_start = true;
                    }
                    Tag::Emphasis | Tag::BlockQuote(_) => style.italic = true,
                    // Struck-through text (what an agent took out) is dimmed.
                    Tag::Strikethrough => {
                        style.italic = true;
                        style.colour = Some(theme.muted);
                    }
                    Tag::CodeBlock(_) => style.mono = true,
                    Tag::Link { link_type, dest_url, .. } => {
                        if !matches!(link_type, LinkType::Autolink | LinkType::Email) {
                            if let Some(clean) = is_safe_web_url(&dest_url) {
                                let idx = urls.len();
                                urls.push(clean);
                                style.colour = Some(theme.link);
                                style.link = URL_META_BIT | (idx + 1);
                            }
                        }
                    }
                    Tag::List(_) => {
                        if list_depth > 0 && !spans.last().is_some_and(|(text, _)| text.ends_with('\n')) {
                            push(&mut spans, "\n", PLAIN);
                        }
                        list_depth += 1;
                    }
                    Tag::Item => {
                        let indent = "    ".repeat(list_depth.saturating_sub(1));
                        push(&mut spans, &format!("{indent}•  "), SpanStyle { colour: Some(theme.muted), ..PLAIN });
                    }
                    Tag::TableHead => {
                        style.bold = true;
                        cell = 0;
                    }
                    Tag::TableRow => cell = 0,
                    Tag::TableCell => {
                        if cell > 0 {
                            push(&mut spans, "   ·   ", PLAIN);
                        }
                        cell += 1;
                    }
                    _ => {}
                }
            }
            Event::End(tag) => {
                style = stack.pop().unwrap_or(PLAIN);
                match tag {
                    TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::CodeBlock | TagEnd::Table => {
                        if list_depth == 0 {
                            block_end(&mut spans);
                        } else if !spans.last().is_some_and(|(text, _)| text.ends_with('\n')) {
                            push(&mut spans, "\n", PLAIN);
                        }
                    }
                    TagEnd::Item | TagEnd::TableHead | TagEnd::TableRow => {
                        if !spans.last().is_some_and(|(text, _)| text.ends_with('\n')) {
                            push(&mut spans, "\n", PLAIN);
                        }
                    }
                    TagEnd::List(_) => {
                        list_depth = list_depth.saturating_sub(1);
                        if list_depth == 0 {
                            block_end(&mut spans);
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(text) => {
                let mut run = style;
                if strong_start {
                    strong_start = false;
                    if let Some(colour) = label_colour(&text, theme) {
                        run = SpanStyle { colour: Some(colour), mono: false, ..run };
                    }
                }
                // `[[Name]]` links: accent and clickable, or dim if they match nothing.
                for (piece, link, dim) in marks.runs(&text) {
                    let piece_style = match (link, dim) {
                        (0, false) => run,
                        (0, true) => SpanStyle { colour: Some(theme.muted), link: 0, ..run },
                        (n, _) => SpanStyle { colour: Some(theme.link), link: n, ..run },
                    };
                    push(&mut spans, &piece, piece_style);
                }
            }
            Event::Code(code) => push(&mut spans, &code, SpanStyle { mono: true, ..style }),
            Event::SoftBreak => push(&mut spans, " ", style),
            Event::HardBreak => push(&mut spans, "\n", style),
            Event::Rule => {
                push(&mut spans, "———", SpanStyle { colour: Some(theme.muted), ..PLAIN });
                block_end(&mut spans);
            }
            _ => {}
        }
    }
    (spans, urls)
}

#[derive(Debug, Clone, PartialEq)]
enum BlockKind {
    /// A paragraph, table, quote or code block: drawn as is.
    Plain,
    Heading,
    /// A list item `depth` levels in, with its marker ("•" or "3.").
    Item { depth: usize, marker: String },
}

#[derive(Debug, Clone, PartialEq)]
struct Block {
    kind: BlockKind,
    text: String,
}

/// The marker and text of a list item line, if it is one.
fn list_item(line: &str) -> Option<(usize, String, String)> {
    let indent = line.len() - line.trim_start().len();
    let rest = line.trim_start();
    if let Some(text) = rest.strip_prefix("- ").or_else(|| rest.strip_prefix("* ")) {
        return Some((indent / 2, "•".into(), text.to_string()));
    }
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && rest[digits..].starts_with(". ") {
        return Some((indent / 2, rest[..digits + 1].to_string(), rest[digits + 2..].to_string()));
    }
    None
}

/// Lines in one plain block before it's cut in two (tables, code).
const BLOCK_LINES: usize = 40;

/// A table's second line: `| --- | :---: |`.
fn is_table_rule(line: &str) -> bool {
    let line = line.trim();
    line.contains('-') && line.contains('|') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

/// Cuts tall tables and code blocks into pieces of `BLOCK_LINES`, so no
/// picture grows past what the GPU takes. Code pieces keep their fences.
fn split_tall(blocks: Vec<Block>) -> Vec<Block> {
    let mut out = Vec::new();
    for block in blocks {
        let lines: Vec<&str> = block.text.lines().collect();
        if block.kind != BlockKind::Plain || lines.len() <= BLOCK_LINES {
            out.push(block);
            continue;
        }
        let fenced = lines.first().is_some_and(|l| l.trim_start().starts_with("```"));
        let closed = fenced && lines.len() > 1 && lines[lines.len() - 1].trim_start().starts_with("```");
        // A table's header and |---| row go at the top of every piece, or
        // the later pieces stop being a table.
        let table = !fenced && lines.len() > 2 && is_table_rule(lines[1]);
        let inner: &[&str] = match (fenced, closed) {
            (true, true) => &lines[1..lines.len() - 1],
            (true, false) => &lines[1..],
            _ if table => &lines[2..],
            _ => &lines,
        };
        for part in inner.chunks(BLOCK_LINES) {
            let mut text = part.join("\n");
            if fenced {
                text = format!("```\n{text}\n```");
            } else if table {
                text = format!("{}\n{}\n{text}", lines[0], lines[1]);
            }
            out.push(Block { kind: BlockKind::Plain, text });
        }
    }
    out
}

/// Splits markdown into blocks: each list item on its own, so wrapped
/// lines hang under their text, and nothing grows too tall for the GPU.
fn blocks(markdown: &str) -> Vec<Block> {
    split_tall(blocks_of(markdown))
}

fn blocks_of(markdown: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut current: Option<Block> = None;
    let mut fenced = false;
    let flush = |out: &mut Vec<Block>, current: &mut Option<Block>| {
        if let Some(block) = current.take() {
            if !block.text.trim().is_empty() {
                out.push(block);
            }
        }
    };
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            if !fenced {
                flush(&mut out, &mut current);
                current = Some(Block { kind: BlockKind::Plain, text: String::new() });
            }
            fenced = !fenced;
        }
        if fenced || line.trim_start().starts_with("```") {
            if let Some(block) = &mut current {
                block.text.push_str(line);
                block.text.push('\n');
            }
            if !fenced {
                flush(&mut out, &mut current);
            }
            continue;
        }
        if line.trim().is_empty() {
            flush(&mut out, &mut current);
        } else if line.starts_with('#') {
            flush(&mut out, &mut current);
            out.push(Block { kind: BlockKind::Heading, text: line.to_string() });
        } else if let Some((depth, marker, text)) = list_item(line) {
            flush(&mut out, &mut current);
            current = Some(Block { kind: BlockKind::Item { depth, marker }, text });
        } else if let Some(block) = &mut current {
            // A line that carries on a paragraph or an item.
            block.text.push('\n');
            block.text.push_str(line.trim_start());
        } else {
            current = Some(Block { kind: BlockKind::Plain, text: line.to_string() });
        }
    }
    flush(&mut out, &mut current);
    out
}

/// One shaped block's rendered bitmap, wiki links, web URLs, and line geometry.
type ShapedParagraph = (Bitmap, Vec<(usize, [f32; 4])>, Vec<UrlBox>, Vec<TextLine>);

/// One drawn block of a note, in physical pixels.
pub struct Piece {
    pub bitmap: Bitmap,
    /// How far in from the left the text starts.
    pub indent: f32,
    /// A list marker, drawn to the left of the text.
    pub marker: Option<(String, f32)>,
    /// Space above this piece.
    pub gap: f32,
    /// Where each `[[Name]]` link was drawn: its number and (x, y, w, h)
    /// in the bitmap. A link that wraps has one box per line.
    pub links: Vec<(usize, [f32; 4])>,
    /// Where each validated `[text](http://...)` / `[text](https://...)` link
    /// was drawn, one box per wrapped visual line.
    pub urls: Vec<UrlBox>,
    /// Per-visual-line UTF-8 text and glyph geometry, for mouse text selection.
    pub lines: Vec<TextLine>,
}

/// One box per link per line, from glyphs tagged with a link number + 1
/// (ignoring Markdown web URLs tagged with `URL_META_BIT`).
fn link_boxes(buffer: &Buffer) -> Vec<(usize, [f32; 4])> {
    let mut out: Vec<(usize, [f32; 4])> = Vec::new();
    for run in buffer.layout_runs() {
        let mut current: Option<(usize, [f32; 4])> = None;
        for glyph in run.glyphs {
            let meta = if glyph.metadata & URL_META_BIT != 0 { 0 } else { glyph.metadata };
            match (&mut current, meta) {
                (Some((n, rect)), m) if *n + 1 == m => rect[2] = glyph.x + glyph.w - rect[0],
                (_, 0) => out.extend(current.take()),
                (_, m) => {
                    out.extend(current.take());
                    current = Some((m - 1, [glyph.x, run.line_top, glyph.w, run.line_height]));
                }
            }
        }
        out.extend(current);
    }
    out
}

fn attrs(name: &str, bold: bool, italic: bool) -> Attrs<'_> {
    let family = match name {
        "sans-serif" => Family::SansSerif,
        "monospace" => Family::Monospace,
        other => Family::Name(other),
    };
    Attrs::new().family(family).weight(if bold { Weight::BOLD } else { Weight::NORMAL }).style(if italic { Style::Italic } else { Style::Normal })
}

pub struct TextEngine {
    fonts: FontSystem,
    cache: SwashCache,
    read: String,
    data: String,
    display: String,
    brand: String,
    serif: String,
    /// The face `KEY_SYMBOLS` (⇧ and the arrows) are drawn in, whatever the look (see `shape_line`).
    shift: String,
}

/// Key glyphs on caps and in hints (Shift and the arrows), drawn in
/// Silicon's data face so they're full size in every style.
const KEY_SYMBOLS: [char; 5] = ['⇧', '←', '→', '↑', '↓'];

/// Bundled faces offered again under another family at another weight
/// (by PostScript name): the family, and the weight it answers to.
/// cosmic-text matches a weight exactly and a `Look` asks for 400 or 700,
/// so a face at 500 or 600 is otherwise never drawn, and a bold request
/// falls back to another family. Silicon rig's data face is IBM Plex Mono
/// Medium and SemiBold (the mock-up's 500 and 600), as "Delve Mono";
/// "IBM Plex Mono" itself stays as it was (the explainer draws it).
/// (Oscilloscope's "Delve Share Tech Mono" and "Delve Plex Mono Text" went
/// with it, Nov 30 2026.)
const ALIASES: &[(&str, &str, u16)] = &[("IBMPlexMono-Medium", "Delve Mono", 400), ("IBMPlexMono-SemiBold", "Delve Mono", 700)];

/// The same as `new` (public across the crate line since refactor 2c, so
/// clippy asks for it).
impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEngine {
    /// The system's fonts and every built look's bundled ones, with
    /// Silicon's faces.
    /// The system's fonts are read once per process (`base_fonts`); each
    /// engine gets its own copy of the faces, as a fresh font system would.
    pub fn new() -> Self {
        let base = base_fonts();
        // Built on the system's faces alone, as `FontSystem::new` builds it
        // (its monospace fallbacks are the system's), then given the whole
        // set: the same font system as building it all here, without the scan.
        let mut fonts = FontSystem::new_with_locale_and_db(base.locale.clone(), base.system.clone());
        *fonts.db_mut() = base.full.clone();
        let mut engine = TextEngine { fonts, cache: SwashCache::new(), read: String::new(), data: String::new(), display: String::new(), brand: String::new(), serif: String::new(), shift: String::new() };
        engine.set_faces(&crate::looks::silicon::FONTS);
        engine
    }

    /// Draws each role in the first of the look's faces that's installed
    /// (or bundled), else the generic one. Text drawn before is in the old
    /// faces: the caller forgets its pictures.
    pub fn set_faces(&mut self, wanted: &crate::looks::Fonts) {
        let db = self.fonts.db();
        let installed = |wanted: &[&str], generic: &str| {
            wanted
                .iter()
                .find(|name| db.faces().any(|face| face.families.iter().any(|(family, _)| family == *name)))
                .map(|name| name.to_string())
                .unwrap_or_else(|| generic.to_string())
        };
        let (read, data, display, brand) = (installed(wanted.read, "sans-serif"), installed(wanted.data, "monospace"), installed(wanted.display, "sans-serif"), installed(wanted.brand, "monospace"));
        let shift = installed(crate::looks::silicon::FONTS.data, "monospace");
        self.serif = installed(&SERIFS, &read);
        (self.read, self.data, self.display, self.brand, self.shift) = (read, data, display, brand, shift);
    }

    fn name(&self, face: Face) -> String {
        match face {
            Face::Read => self.read.clone(),
            Face::Data => self.data.clone(),
            Face::Display => self.display.clone(),
            Face::Brand => self.brand.clone(),
            Face::Serif => self.serif.clone(),
        }
    }

    fn shape_line(&mut self, text: &str, look: Look) -> (Buffer, f32) {
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(look.size, (look.size * 1.3).ceil()));
        buffer.set_size(None, None);
        let name = self.name(look.face);
        let shift = attrs(&self.shift, look.bold, look.italic);
        let attrs = attrs(&name, look.bold, look.italic);
        if text.contains(KEY_SYMBOLS) && self.shift != name {
            // A look's face may lack ⇧ (Share Tech Mono, IBM Plex Mono) and
            // the system's fallback draws a thin sliver; its arrows can be a
            // 6 px dash at 12 px (the player's ← → caps, Nov 29 2026). Key
            // symbols use Silicon's data face, which draws them full size,
            // in every style. Measure and draw both come through here.
            let mut runs = Vec::new();
            let mut start = 0;
            let mut symbol = None;
            for (at, ch) in text.char_indices() {
                let is = KEY_SYMBOLS.contains(&ch);
                if symbol.is_some_and(|was| was != is) {
                    runs.push((&text[start..at], if symbol == Some(true) { shift.clone() } else { attrs.clone() }));
                    start = at;
                }
                symbol = Some(is);
            }
            runs.push((&text[start..], if symbol == Some(true) { shift.clone() } else { attrs.clone() }));
            buffer.set_rich_text(runs.into_iter().filter(|(t, _)| !t.is_empty()), &attrs, Shaping::Advanced, None);
        } else {
            buffer.set_text(text, &attrs, Shaping::Advanced, None);
        }
        buffer.shape_until_scroll(&mut self.fonts, false);
        let width = buffer.layout_runs().map(|run| run.line_w).fold(0.0, f32::max);
        (buffer, width)
    }

    fn paint(&mut self, bitmap: &mut Bitmap, buffer: &mut Buffer, left: i32, top: i32, rgb: Rgb) {
        let colour = Color::rgb(rgb[0], rgb[1], rgb[2]);
        buffer.draw(&mut self.fonts, &mut self.cache, colour, |x, y, w, h, colour| {
            let (r, g, b, a) = colour.as_rgba_tuple();
            for dy in 0..h as i32 {
                for dx in 0..w as i32 {
                    bitmap.blend(left + x + dx, top + y + dy, [r, g, b], a);
                }
            }
        });
    }

    /// How wide `text` is on one line.
    pub fn measure(&mut self, text: &str, look: Look) -> f32 {
        self.shape_line(text, look).1
    }

    /// The longest start of `text` that fits in `max` with "…" after it, or
    /// all of it. Returns the text and whether it was cut.
    pub fn fit(&mut self, text: &str, look: Look, max: f32) -> (String, bool) {
        if self.measure(text, look) <= max {
            return (text.to_string(), false);
        }
        let chars: Vec<char> = text.chars().collect();
        let (mut low, mut high) = (0usize, chars.len());
        while low < high {
            let mid = (low + high).div_ceil(2);
            let candidate: String = chars[..mid].iter().collect::<String>().trim_end().to_string() + "…";
            if self.measure(&candidate, look) <= max {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        (chars[..low].iter().collect::<String>().trim_end().to_string() + "…", true)
    }

    /// `text` wrapped at spaces to lines no wider than `max`, at most
    /// `lines` of them; the last one is cut with "…" when the rest doesn't
    /// fit. A word too long for a line is cut too.
    pub fn wrap(&mut self, text: &str, look: Look, max: f32, lines: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let words: Vec<&str> = text.split_whitespace().collect();
        let mut at = 0;
        while at < words.len() && out.len() < lines.max(1) {
            let last = out.len() + 1 == lines.max(1);
            if last {
                let rest = words[at..].join(" ");
                out.push(self.fit(&rest, look, max).0);
                return out;
            }
            let mut line = words[at].to_string();
            at += 1;
            while at < words.len() {
                let longer = format!("{line} {}", words[at]);
                if self.measure(&longer, look) > max {
                    break;
                }
                line = longer;
                at += 1;
            }
            if self.measure(&line, look) > max {
                line = self.fit(&line, look, max).0;
            }
            out.push(line);
        }
        out
    }

    /// One line of white text on nothing; the caller tints it.
    pub fn line(&mut self, text: &str, look: Look) -> Bitmap {
        let (mut buffer, width) = self.shape_line(text, look);
        // Callers fit text first; this only guards against a runaway line.
        let width = width.min(8190.0);
        let height = (look.size * 1.3).ceil() as u32;
        let mut bitmap = Bitmap::filled((width.ceil() as u32 + 2).max(1), height.max(1), [0, 0, 0, 0]);
        self.paint(&mut bitmap, &mut buffer, 0, 0, [255, 255, 255]);
        bitmap
    }

    /// Markdown wrapped to `width`, in the theme's colours, as pieces to
    /// stack top to bottom. Sizes are in physical pixels.
    pub fn markdown(&mut self, markdown: &str, width: f32, size: f32, theme: &Theme) -> Vec<Piece> {
        self.markdown_in(Face::Read, markdown, width, size, theme)
    }

    /// `markdown` with its words in `face` (code stays in the data face).
    pub fn markdown_in(&mut self, face: Face, markdown: &str, width: f32, size: f32, theme: &Theme) -> Vec<Piece> {
        let step = size * 1.6;
        let mut out = Vec::new();
        let mut previous: Option<BlockKind> = None;
        let blocks = blocks(markdown);
        // Room for the widest marker ("10." needs more than "•"), so list
        // text lines up and numbers never touch it.
        let widest = blocks
            .iter()
            .filter_map(|b| match &b.kind {
                BlockKind::Item { marker, .. } => Some(marker.clone()),
                _ => None,
            })
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|m| self.measure(&m, Look::read(size)))
            .fold(0.0, f32::max);
        let first = step.max(widest + size * 0.5);
        for block in blocks {
            let (indent, marker, source) = match &block.kind {
                BlockKind::Item { depth, marker } => {
                    let indent = *depth as f32 * step + first;
                    (indent, Some((marker.clone(), indent - first + (first - widest - size * 0.5).max(0.0) * 0.4)), block.text.clone())
                }
                _ => (0.0, None, block.text.clone()),
            };
            let gap = match (&previous, &block.kind) {
                (None, _) => 0.0,
                (_, BlockKind::Heading) => size * 1.4,
                (Some(BlockKind::Heading), _) => size * 0.5,
                (Some(BlockKind::Item { .. }), BlockKind::Item { .. }) => size * 0.3,
                _ => size * 0.8,
            };
            previous = Some(block.kind.clone());
            let (mut spans, urls) = markdown_spans_with_urls(&source, theme);
            // Blocks are spaced by `gap`, not by blank lines inside them.
            while let Some((last, _)) = spans.last_mut() {
                let trimmed = last.trim_end_matches('\n').len();
                last.truncate(trimmed);
                if last.is_empty() {
                    spans.pop();
                } else {
                    break;
                }
            }
            if spans.is_empty() {
                continue;
            }
            let (bitmap, links, url_list, lines) = self.paragraph(face, &spans, &urls, width - indent, size, theme);
            out.push(Piece { bitmap, indent, marker, gap, links, urls: url_list, lines });
        }
        out
    }

    /// Per-glyph geometry for a single line shaped with `Look` (physical pixels).
    pub fn line_spans(&mut self, text: &str, look: Look) -> TextLine {
        let (buffer, _) = self.shape_line(text, look);
        extract_lines(&buffer).into_iter().next().unwrap_or(TextLine {
            top: 0.0,
            height: look.size * 1.4,
            text: text.to_string(),
            glyphs: Vec::new(),
            after: String::new(),
        })
    }

    fn paragraph(&mut self, face: Face, spans: &[(String, SpanStyle)], urls: &[String], width: f32, size: f32, theme: &Theme) -> ShapedParagraph {
        {
            let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, size * 1.55));
            buffer.set_size(Some(width.max(40.0)), None);
            let (read, data) = (self.name(face), self.name(Face::Data));
            let base = attrs(&read, false, false);
            let styled: Vec<(String, Attrs)> = spans
                .iter()
                .map(|(text, style)| {
                    let mut attrs = attrs(if style.mono { &data } else { &read }, style.bold, style.italic);
                    let colour = style.colour.unwrap_or(theme.fg);
                    attrs = attrs.color(Color::rgb(colour[0], colour[1], colour[2]));
                    if style.scale != 1.0 || style.mono {
                        let scale = if style.mono { style.scale * 0.88 } else { style.scale };
                        attrs = attrs.metrics(Metrics::new(size * scale, size * scale * 1.5));
                    }
                    (text.clone(), attrs.metadata(style.link))
                })
                .collect();
            buffer.set_rich_text(styled.iter().map(|(t, a)| (t.as_str(), a.clone())), &base, Shaping::Advanced, None);
            buffer.shape_until_scroll(&mut self.fonts, false);
            let bottom = buffer.layout_runs().map(|run| run.line_top + run.line_height).fold(0.0, f32::max);
            let mut bitmap = Bitmap::filled(width.max(40.0).ceil() as u32, bottom.ceil().max(1.0) as u32, [0, 0, 0, 0]);
            self.paint(&mut bitmap, &mut buffer, 0, 0, theme.fg);
            (bitmap, link_boxes(&buffer), url_boxes(&buffer, urls), extract_lines(&buffer))
        }
    }

    /// The font system and glyph cache, for the body editor.
    pub fn parts(&mut self) -> (&mut FontSystem, &mut SwashCache) {
        (&mut self.fonts, &mut self.cache)
    }

    /// The face the notes are drawn and written in: the reading face.
    pub fn notes_name(&self) -> String {
        self.read.clone()
    }

    /// The monospace data face used for inline and fenced code spans.
    pub fn data_name(&self) -> String {
        self.data.clone()
    }
}

/// The fonts every engine starts from, read once per process (refactor
/// 1a, Dec 3 2026: each `Scene::new` scanned the system's fonts, in every
/// test and every shot).
struct BaseFonts {
    locale: String,
    /// The system's faces, as `FontSystem::new` reads them.
    system: cosmic_text::fontdb::Database,
    /// Those with the bundled faces, the weight fix and `ALIASES` (`add_bundled`).
    full: cosmic_text::fontdb::Database,
}

/// How many times this process has read the system's fonts.
static SYSTEM_LOADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn base_fonts() -> &'static BaseFonts {
    static BASE: std::sync::OnceLock<BaseFonts> = std::sync::OnceLock::new();
    BASE.get_or_init(|| {
        SYSTEM_LOADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (locale, system) = FontSystem::new().into_locale_and_db();
        let mut fonts = FontSystem::new_with_locale_and_db(locale.clone(), system.clone());
        add_bundled(&mut fonts);
        let (_, full) = fonts.into_locale_and_db();
        BaseFonts { locale, system, full }
    })
}

/// How many times this process has read the system's fonts (once at most).
#[cfg(test)]
fn system_font_loads() -> usize {
    SYSTEM_LOADS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Every built look's bundled fonts, the weight fix and `ALIASES`, added
/// to the system's fonts.
fn add_bundled(fonts: &mut FontSystem) {
    for bytes in crate::looks::bundled_fonts() {
        load_into(fonts, bytes);
    }
    // Some fonts (iA Writer Quattro among them) mark their bold file as
    // regular weight, so a plain request can get bold text. Trust the name.
    let mislabelled: Vec<_> = fonts
        .db()
        .faces()
        .filter(|face| face.weight.0 < 600 && face.post_script_name.contains("-Bold"))
        .cloned()
        .collect();
    for mut face in mislabelled {
        fonts.db_mut().remove_face(face.id);
        face.weight = cosmic_text::fontdb::Weight::BOLD;
        fonts.db_mut().push_face_info(face);
    }
    alias(fonts);
}

/// Adds each of `ALIASES` once, for the faces loaded.
fn alias(fonts: &mut FontSystem) {
    let copies: Vec<_> = ALIASES
        .iter()
        .filter_map(|(postscript, family, weight)| {
            let face = fonts.db().faces().find(|face| face.post_script_name == *postscript)?;
            let mut copy = face.clone();
            copy.families = vec![(family.to_string(), cosmic_text::fontdb::Language::English_UnitedStates)];
            copy.weight = cosmic_text::fontdb::Weight(*weight);
            Some(copy)
        })
        .collect();
    for face in copies {
        fonts.db_mut().push_face_info(face);
    }
}

/// Loads a font file's bytes into `fonts`; the families it added.
fn load_into(fonts: &mut FontSystem, bytes: &'static [u8]) -> Vec<String> {
    let db = fonts.db_mut();
    let before: std::collections::HashSet<_> = db.faces().map(|f| f.id).collect();
    db.load_font_source(cosmic_text::fontdb::Source::Binary(std::sync::Arc::new(bytes)));
    let mut families: Vec<String> = db.faces().filter(|f| !before.contains(&f.id)).flat_map(|f| f.families.iter().map(|(name, _)| name.clone())).collect();
    families.dedup();
    families
}

/// Plain text in the face named (see `TextEngine::notes_name`).
pub fn plain_attrs(name: &str) -> Attrs<'_> {
    attrs(name, false, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A look's bundled font (`include_bytes!` from `share/fonts/`) goes
    /// into the font system and its family is drawn. No font is bundled
    /// yet, so this takes an installed one's bytes, as a look's would be.
    #[test]
    fn a_bundled_font_loads_and_is_used() {
        let bytes: &'static [u8] = base_fonts()
            .system
            .faces()
            .find_map(|face| match &face.source {
                cosmic_text::fontdb::Source::File(path) => std::fs::read(path).ok(),
                _ => None,
            })
            .map(|bytes| &*Box::leak(bytes.into_boxed_slice()))
            .expect("an installed font to borrow");
        // A font system with no fonts but the bundled one.
        let mut fonts = FontSystem::new_with_locale_and_db("en-US".into(), cosmic_text::fontdb::Database::new());
        assert_eq!(fonts.db().faces().count(), 0);
        let families = load_into(&mut fonts, bytes);
        let family: &'static str = Box::leak(families.first().expect("the file names its family").clone().into_boxed_str());
        assert!(fonts.db().faces().count() > 0, "loaded");
        let mut engine = TextEngine { fonts, cache: SwashCache::new(), read: String::new(), data: String::new(), display: String::new(), brand: String::new(), serif: String::new(), shift: String::new() };
        let wanted: &'static [&'static str] = Box::leak(Box::new(["Nobody's Font", family]));
        engine.set_faces(&crate::looks::Fonts { read: &["Nobody's Font"], data: wanted, display: wanted, brand: wanted });
        assert_eq!((engine.read.as_str(), engine.data.as_str(), engine.display.as_str()), ("sans-serif", family, family), "the first one there, else the generic");
        // With no serif installed, the reading face stands in, and measures.
        assert_eq!(engine.serif, if SERIFS.contains(&family) { family } else { "sans-serif" });
        assert!(engine.measure("Delve", Look::serif(20.0)) > 10.0);
        // And it draws: some ink in the bundled face.
        let w = engine.measure("Delve", Look::display(20.0));
        assert!(w > 10.0, "{family} measures {w}");
        // Every built look's bundled fonts load (none yet, all Silicon).
        for bytes in crate::looks::bundled_fonts() {
            let mut fonts = FontSystem::new_with_locale_and_db("en-US".into(), cosmic_text::fontdb::Database::new());
            assert!(!load_into(&mut fonts, bytes).is_empty(), "a bundled font names its family");
        }
    }

    /// The system's fonts are read once per process (refactor 1a, Dec 3
    /// 2026: every `Scene::new` in the tests and every shot scanned them):
    /// two engines share the cached faces, with Silicon's aliases at 400
    /// and 700 and no `-Bold` face left at a regular weight, the same faces
    /// a font system built the old way has.
    #[test]
    fn the_system_fonts_load_once_and_every_engine_gets_the_same_faces() {
        let (a, b) = (TextEngine::new(), TextEngine::new());
        assert_eq!(system_font_loads(), 1, "the system's fonts are read once per process");
        type FaceKey = (cosmic_text::fontdb::ID, String, u16, Vec<(String, cosmic_text::fontdb::Language)>, cosmic_text::fontdb::Style);
        let faces = |db: &cosmic_text::fontdb::Database| -> Vec<FaceKey> { db.faces().map(|f| (f.id, f.post_script_name.clone(), f.weight.0, f.families.clone(), f.style)).collect() };
        for engine in [&a, &b] {
            let db = engine.fonts.db();
            for weight in [400, 700] {
                assert!(db.faces().any(|f| f.weight.0 == weight && f.families.iter().any(|(name, _)| name == "Delve Mono")), "Delve Mono at {weight}");
            }
            assert!(!db.faces().any(|f| f.weight.0 < 600 && f.post_script_name.contains("-Bold")), "a -Bold face at a regular weight");
        }
        assert_eq!(faces(a.fonts.db()), faces(b.fonts.db()));
        // The old way: a fresh system scan, then the bundled faces, the
        // weight fix and the aliases on it.
        let mut fresh = FontSystem::new();
        add_bundled(&mut fresh);
        assert_eq!(faces(a.fonts.db()), faces(fresh.db()), "the cached faces are the old way's, ids included");
        assert_eq!(a.fonts.locale(), fresh.locale());
        assert_eq!(system_font_loads(), 1, "still once");
    }

    #[test]
    fn every_style_draws_shift_as_silicon_does() {
        let mut engine = TextEngine::new();
        let key = Look::data(12.0);
        let silicon = engine.measure("⇧", key);
        for style in crate::looks::Style::ALL {
            let Some(look) = crate::looks::built(style) else { continue };
            let Some(theme) = look.palette(crate::theme::Palette::Dark) else { continue };
            engine.set_faces(&theme.fonts);
            assert_eq!(engine.measure("⇧", key), silicon, "{} draws ⇧ in its own face", style.name());
            assert!(engine.measure("⇧E", key) > silicon, "{} draws the key after ⇧", style.name());
        }
    }

    fn plain(spans: &[(String, SpanStyle)]) -> String {
        spans.iter().map(|(text, _)| text.as_str()).collect()
    }

    #[test]
    fn markdown_becomes_runs_and_labels_get_colour() {
        let theme = Theme::default();
        let spans = markdown_spans("## Heading\n\n- **DOCUMENTED, Lippmann** (FRUS): he drafted.\n- **Why:** because\n", &theme);
        assert_eq!(plain(&spans), "Heading\n\n•  DOCUMENTED, Lippmann (FRUS): he drafted.\n•  Why: because\n\n");
        assert!(spans.iter().any(|(text, style)| text.starts_with("DOCUMENTED") && style.colour == Some(theme.documented)));
        assert!(spans.iter().any(|(text, style)| text == "Why:" && style.bold && style.colour.is_none()));
    }

    #[test]
    fn links_are_coloured_and_found() {
        let theme = Theme::default();
        // Link 3, with emphasis inside it, then an unmatched one.
        let text = format!("See {LINK_OPEN}{}Macy *big* one{LINK_CLOSE} and {DIM_OPEN}[[nobody]]{DIM_CLOSE}.", link_mark(3));
        let spans = markdown_spans(&text, &theme);
        assert_eq!(plain(&spans).trim_end(), "See Macy big one and [[nobody]].");
        let linked: Vec<&str> = spans.iter().filter(|(_, s)| s.link == 4).map(|(t, _)| t.as_str()).collect();
        assert_eq!(linked.concat(), "Macy big one");
        assert!(spans.iter().filter(|(_, s)| s.link == 4).all(|(_, s)| s.colour == Some(theme.accent_bright)));
        assert!(spans.iter().any(|(t, s)| t == "[[nobody]]" && s.colour == Some(theme.muted) && s.link == 0));
        let mut engine = TextEngine::new();
        let pieces = engine.markdown(&text, 600.0, 15.0, &theme);
        let boxes = &pieces[0].links;
        assert_eq!(boxes.len(), 1);
        let (n, [x, _, w, h]) = boxes[0];
        assert!(n == 3 && x > 20.0 && w > 50.0 && h > 15.0, "{boxes:?}");
    }

    #[test]
    fn tall_blocks_are_cut_and_pictures_cropped() {
        let code = format!("```\n{}\n```", (0..100).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n"));
        let parts = blocks(&code);
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|b| b.text.starts_with("```\n") && b.text.ends_with("\n```")));
        assert!(parts[2].text.contains("line 99"));
        let open = format!("```\n{}", (0..50).map(|i| format!("l{i}")).collect::<Vec<_>>().join("\n"));
        assert!(blocks(&open).last().unwrap().text.contains("l49"));
        let table = format!("| a | b |\n| --- | :-: |\n{}", (0..90).map(|i| format!("| {i} | x |")).collect::<Vec<_>>().join("\n"));
        let parts = blocks(&table);
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|b| b.text.starts_with("| a | b |\n| --- | :-: |\n| ")));
        assert!(parts[2].text.ends_with("| 89 | x |"));

        let big = Bitmap::filled(10, 20, [1, 2, 3, 4]);
        assert!(big.cropped(10, 20).is_none());
        let small = big.cropped(4, 5).unwrap();
        assert_eq!((small.w, small.h, small.data.len()), (4, 5, 80));
    }

    #[test]
    fn notes_split_into_blocks() {
        let found = blocks("# Title\n\nIntro line\ncarries on.\n\n- one\n  - nested\n- two\n  more of two\n3. third\n\n```\ncode\n\nstill code\n```\nAfter.\n");
        let kinds: Vec<&BlockKind> = found.iter().map(|b| &b.kind).collect();
        assert_eq!(kinds.len(), 8, "{found:#?}");
        assert_eq!(found[0].kind, BlockKind::Heading);
        assert_eq!(found[1].text, "Intro line\ncarries on.");
        assert_eq!(found[2].kind, BlockKind::Item { depth: 0, marker: "•".into() });
        assert_eq!(found[3].kind, BlockKind::Item { depth: 1, marker: "•".into() });
        assert_eq!(found[4].text, "two\nmore of two");
        assert_eq!(found[5].kind, BlockKind::Item { depth: 0, marker: "3.".into() });
        assert!(found[6].text.contains("still code"), "a code block is never cut");
        assert_eq!(found[7].text, "After.");
    }

    #[test]
    fn fit_cuts_with_an_ellipsis() {
        let mut engine = TextEngine::new();
        let look = Look::read(15.0);
        let (short, cut) = engine.fit("Cybernetics", look, 500.0);
        assert_eq!((short.as_str(), cut), ("Cybernetics", false));
        let (long, cut) = engine.fit("Rockefeller money in MKULTRA and much more besides", look, 150.0);
        assert!(cut && long.ends_with('…'));
        assert!(engine.measure(&long, look) <= 150.0);
        let bitmap = engine.line(&long, look);
        assert!(bitmap.data.chunks(4).any(|p| p[3] > 200), "ink was drawn");
        let pieces = engine.markdown("# Title\n\nSome **DISPUTED** text.\n\n- an item\n", 400.0, 15.0, &Theme::default());
        assert_eq!(pieces.len(), 3);
        assert!(pieces[0].bitmap.h > 15 && pieces[0].bitmap.w == 400);
        assert!(pieces[2].indent > 0.0 && pieces[2].marker.is_some());
        assert!(pieces[2].bitmap.h < 30, "one line, no trailing blank");
    }
}

#[cfg(test)]
mod faces {
    #[test]
    fn bold_files_are_bold() {
        let engine = super::TextEngine::new();
        assert!(engine.fonts.db().faces().all(|face| !face.post_script_name.contains("-Bold") || face.weight.0 >= 600));
    }

    #[test]
    fn plex_mono_medium_and_semibold_answer_as_delve_mono() {
        let engine = super::TextEngine::new();
        let db = engine.fonts.db();
        let has = |family: &str, weight: u16| db.faces().any(|f| f.weight.0 == weight && f.families.iter().any(|(n, _)| n == family));
        assert!(has("Delve Mono", 400) && has("Delve Mono", 700), "Silicon rig's data face has a regular and a bold");
        // "IBM Plex Mono" itself is as it was (the explainer draws it unchanged).
        assert!(!has("IBM Plex Mono", 700));
    }
}
