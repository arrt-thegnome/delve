//! Live per-line Markdown, `[[wikilink]]`, and label span styling for `BodyEdit`.
//!
//! Builds a `cosmic_text::AttrsList` per `BufferLine` without altering raw text
//! or byte offsets, calling `BufferLine::set_attrs_list` so `cosmic-text` only
//! reshapes lines whose attributes actually changed.

use std::ops::Range;

use cosmic_text::{Attrs, AttrsList, Buffer, Color, Family, Style, Weight};
use delve_base::label::Label;

use crate::theme::{Palette, Rgb, Theme};

/// Snapshot of the theme colours used to style the open editor so live Studio
/// colour edits invalidate styles and bitmaps even when `theme.name` stays the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct EditorThemeColors {
    pub fg: Rgb,
    pub fg_dim: Rgb,
    pub fg_bright: Rgb,
    pub bg_light: Rgb,
    pub accent: Rgb,
    pub accent_bright: Rgb,
    pub documented: Rgb,
    pub disputed: Rgb,
    pub false_: Rgb,
}

impl From<&Theme> for EditorThemeColors {
    fn from(t: &Theme) -> Self {
        Self {
            fg: t.fg, fg_dim: t.fg_dim, fg_bright: t.fg_bright, bg_light: t.bg_light,
            accent: t.accent, accent_bright: t.accent_bright,
            documented: t.documented, disputed: t.disputed, false_: t.false_,
        }
    }
}

/// Cache key for lazy restyling inside `BodyEdit::draw`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StyleKey {
    pub revision: u64,
    pub theme_name: &'static str,
    pub palette: Palette,
    pub colors: EditorThemeColors,
    pub read_face: String,
    pub data_face: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Resolved {
    mono: bool,
    bold: bool,
    italic: bool,
    color: Option<Rgb>,
}

const PLAIN: Resolved = Resolved { mono: false, bold: false, italic: false, color: None };

fn to_attrs<'a>(s: Resolved, read_face: &'a str, data_face: &'a str) -> Attrs<'a> {
    let family = match if s.mono { data_face } else { read_face } {
        "sans-serif" => Family::SansSerif,
        "monospace" => Family::Monospace,
        other => Family::Name(other),
    };
    let mut a = Attrs::new()
        .family(family)
        .weight(if s.bold { Weight::BOLD } else { Weight::NORMAL })
        .style(if s.italic { Style::Italic } else { Style::Normal });
    if let Some(c) = s.color {
        a = a.color(Color::rgb(c[0], c[1], c[2]));
    }
    a
}

fn fence_open(line: &str) -> Option<(u8, usize)> {
    let trimmed = line.trim_start();
    if line.len() - trimmed.len() > 3 { return None; }
    let first = *trimmed.as_bytes().first()?;
    if first != b'`' && first != b'~' { return None; }
    let count = trimmed.bytes().take_while(|&b| b == first).count();
    if count < 3 || (first == b'`' && trimmed[count..].contains('`')) { return None; }
    Some((first, count))
}

fn fence_close(line: &str, marker: u8, open_len: usize) -> bool {
    let trimmed = line.trim_start();
    if line.len() - trimmed.len() > 3 { return false; }
    let count = trimmed.bytes().take_while(|&b| b == marker).count();
    count >= open_len && trimmed[count..].trim().is_empty()
}

fn is_atx_heading(line: &str) -> bool {
    let trimmed = line.trim_start();
    if line.len() - trimmed.len() > 3 { return false; }
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    (1..=6).contains(&hashes) && matches!(trimmed.as_bytes().get(hashes), None | Some(b' ' | b'\t'))
}

fn is_blockquote(line: &str) -> bool {
    let trimmed = line.trim_start();
    line.len() - trimmed.len() <= 3 && trimmed.starts_with('>')
}

fn overlaps_any(r: &Range<usize>, blocked: &[Range<usize>]) -> bool {
    blocked.iter().any(|b| r.start < b.end && b.start < r.end)
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn scan_inline_code(line: &str) -> Vec<Range<usize>> {
    let bytes = line.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < bytes.len() {
        if bytes[i] != b'`' { i += 1; continue; }
        let ticks = bytes[i..].iter().take_while(|&&b| b == b'`').count();
        let inner = i + ticks;
        let mut j = inner;
        let mut end = None;
        while j < bytes.len() {
            if bytes[j] == b'`' {
                let close = bytes[j..].iter().take_while(|&&b| b == b'`').count();
                if close == ticks && j > inner { end = Some(j + close); break; }
                j += close;
            } else {
                j += 1;
            }
        }
        if let Some(e) = end { out.push(i..e); i = e; } else { i += ticks; }
    }
    out
}

fn scan_wikilinks(line: &str, blocked: &[Range<usize>]) -> Vec<Range<usize>> {
    let bytes = line.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i + 3 < bytes.len() {
        if bytes[i] != b'[' || bytes[i + 1] != b'[' { i += 1; continue; }
        if overlaps_any(&(i..i + 2), blocked) { i += 2; continue; }
        let mut j = i + 2;
        let mut matched = None;
        while j + 1 < bytes.len() {
            if bytes[j] == b'[' { break; }
            if bytes[j] == b']' {
                if bytes[j + 1] == b']' && j > i + 2 && !overlaps_any(&(i..j + 2), blocked) {
                    matched = Some(i..j + 2);
                }
                break;
            }
            j += 1;
        }
        if let Some(span) = matched { i = span.end; out.push(span); } else { i += 2; }
    }
    out
}

fn scan_delimited(line: &str, delim: u8, count: usize, blocked: &[Range<usize>]) -> Vec<Range<usize>> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let (mut out, mut i) = (Vec::new(), 0);
    while i + count * 2 < len {
        if bytes[i] != delim { i += 1; continue; }
        let run = bytes[i..].iter().take_while(|&&b| b == delim).count();
        let step = if run == count { count } else if delim == b'*' && run == 3 { 3 } else { i += run; continue; };
        if delim == b'_' && i > 0 && is_word_byte(bytes[i - 1]) { i += run; continue; }
        let inner = i + step;
        if inner >= len || bytes[inner].is_ascii_whitespace() { i += step; continue; }
        let (mut j, mut found) = (inner, None);
        while j + step <= len {
            if bytes[j] == delim {
                let crun = bytes[j..].iter().take_while(|&&b| b == delim).count();
                let boundary_ok = delim != b'_' || j + step == len || !is_word_byte(bytes[j + step]);
                if crun == step
                    && boundary_ok
                    && j > inner
                    && !bytes[j - 1].is_ascii_whitespace()
                    && !overlaps_any(&(i..i + step), blocked)
                    && !overlaps_any(&(j..j + step), blocked)
                {
                    found = Some(i..j + step);
                    break;
                }
                j += crun;
            } else {
                j += 1;
            }
        }
        if let Some(span) = found { i = span.end; out.push(span); } else { i += step; }
    }
    out
}

fn label_word_color(word: &str, theme: &Theme) -> Option<Rgb> {
    if word == "UNSUPPORTED" || word == "UNVERIFIED" {
        return Some(theme.disputed);
    }
    match Label::parse(word)? {
        Label::Documented => Some(theme.documented),
        Label::Disputed => Some(theme.disputed),
        Label::False => Some(theme.false_),
        Label::None => None,
    }
}

fn scan_labels(line: &str, blocked: &[Range<usize>], theme: &Theme) -> Vec<(Range<usize>, Rgb)> {
    let bytes = line.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < bytes.len() {
        if !bytes[i].is_ascii_uppercase() { i += 1; continue; }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_uppercase() { i += 1; }
        let bounded = (start == 0 || !is_word_byte(bytes[start - 1])) && (i == bytes.len() || !is_word_byte(bytes[i]));
        if bounded && !overlaps_any(&(start..i), blocked) {
            if let Some(c) = label_word_color(&line[start..i], theme) {
                out.push((start..i, c));
            }
        }
    }
    out
}

fn build_line_attrs(line: &str, in_fence: bool, read_face: &str, data_face: &str, theme: &Theme) -> AttrsList {
    if in_fence {
        let fenced = Resolved { mono: true, bold: false, italic: false, color: Some(theme.fg) };
        let attrs = to_attrs(fenced, read_face, data_face);
        let mut list = AttrsList::new(&attrs);
        if !line.is_empty() { list.add_span(0..line.len(), &attrs); }
        return list;
    }

    let base = if is_atx_heading(line) {
        Resolved { mono: false, bold: true, italic: false, color: Some(theme.fg_bright) }
    } else if is_blockquote(line) {
        Resolved { mono: false, bold: false, italic: true, color: Some(theme.fg_dim) }
    } else {
        PLAIN
    };

    let code_spans = scan_inline_code(line);
    let link_spans = scan_wikilinks(line, &code_spans);
    let protected: Vec<Range<usize>> = code_spans.iter().chain(&link_spans).cloned().collect();
    let mut bold_spans = scan_delimited(line, b'*', 2, &protected);
    bold_spans.extend(scan_delimited(line, b'_', 2, &protected));
    let mut italic_spans = scan_delimited(line, b'*', 1, &protected);
    italic_spans.extend(scan_delimited(line, b'_', 1, &protected));
    let label_spans = scan_labels(line, &protected, theme);

    let mut cuts = vec![0usize, line.len()];
    for r in code_spans.iter().chain(&link_spans).chain(&bold_spans).chain(&italic_spans).chain(label_spans.iter().map(|(r, _)| r)) {
        cuts.push(r.start);
        cuts.push(r.end);
    }
    cuts.sort_unstable();
    cuts.dedup();

    let mut list = AttrsList::new(&to_attrs(PLAIN, read_face, data_face));
    let (mut run_start, mut run_style) = (0usize, None);
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a >= b { continue; }
        let resolved = if code_spans.iter().any(|r| r.start <= a && b <= r.end) {
            Resolved { mono: true, bold: false, italic: false, color: Some(theme.fg) }
        } else if link_spans.iter().any(|r| r.start <= a && b <= r.end) {
            Resolved { mono: false, bold: base.bold, italic: base.italic, color: Some(theme.accent_bright) }
        } else {
            let mut s = base;
            if bold_spans.iter().any(|r| r.start <= a && b <= r.end) { s.bold = true; s.color = Some(theme.fg_bright); }
            if italic_spans.iter().any(|r| r.start <= a && b <= r.end) { s.italic = true; }
            if let Some((_, c)) = label_spans.iter().find(|(r, _)| r.start <= a && b <= r.end) { s.color = Some(*c); }
            s
        };
        if run_style == Some(resolved) { continue; }
        if let Some(prev) = run_style.filter(|&s| s != PLAIN) {
            list.add_span(run_start..a, &to_attrs(prev, read_face, data_face));
        }
        run_start = a;
        run_style = Some(resolved);
    }
    if let Some(prev) = run_style.filter(|&s| s != PLAIN) {
        list.add_span(run_start..line.len(), &to_attrs(prev, read_face, data_face));
    }
    list
}

/// Applies live Markdown, `[[wikilink]]`, and label attributes to every line
/// of `buffer`, returning `true` if any line's attributes changed.
pub(super) fn style_buffer(buffer: &mut Buffer, read_face: &str, data_face: &str, theme: &Theme) -> bool {
    let mut fence: Option<(u8, usize)> = None;
    let mut changed = false;
    for line in &mut buffer.lines {
        let text = line.text();
        let line_fenced = if let Some((marker, open_len)) = fence {
            if fence_close(text, marker, open_len) { fence = None; }
            true
        } else if let Some(opened) = fence_open(text) {
            fence = Some(opened);
            true
        } else {
            false
        };
        if line.set_attrs_list(build_line_attrs(text, line_fenced, read_face, data_face, theme)) {
            changed = true;
        }
    }
    changed
}
