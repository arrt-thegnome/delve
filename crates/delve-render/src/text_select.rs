//! Per-line glyph geometry and safe Markdown web URL extraction for rendered
//! `delve_render::text::Piece` blocks (Reading Pane, Debrief, and Navigator Chat).

use cosmic_text::Buffer;

/// High-bit tag in `cosmic_text::Attrs::metadata` separating Markdown web URL
/// spans from `[[Name]]` wiki-link indices (which use low bits `1..`).
pub(crate) const URL_META_BIT: usize = 1usize << (usize::BITS - 1);

/// Horizontal bounds and UTF-8 byte offsets of one shaped glyph cluster inside
/// its `TextLine::text` (physical pixels in `Piece`, scaled to logical pixels
/// by `Scene::note_pieces`).
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphSpan {
    pub x: f32,
    pub w: f32,
    pub start: usize,
    pub end: usize,
}

/// One visual line of a shaped text block, with its vertical bounds, UTF-8
/// text, per-glyph advance spans, and exact separator before the next line.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLine {
    pub top: f32,
    pub height: f32,
    pub text: String,
    pub glyphs: Vec<GlyphSpan>,
    /// Separator connecting this visual line to the next line in the same block
    /// (`""` or `" "` across a soft wrap, `"\n"` across a hard break).
    pub after: String,
}

/// One clickable `[text](http://...)` / `[text](https://...)` box on a single
/// visual line (`rect` is `[x, y, w, h]`).
#[derive(Debug, Clone, PartialEq)]
pub struct UrlBox {
    pub index: usize,
    pub url: String,
    pub rect: [f32; 4],
}

/// Validates and trims a Markdown link target, allowing only `http://` and
/// `https://` URLs with a non-empty host and no control or whitespace chars.
pub fn is_safe_web_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &trimmed["https://".len()..]
    } else if lower.starts_with("http://") {
        &trimmed["http://".len()..]
    } else {
        return None;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    if host.is_empty() {
        return None;
    }
    Some(trimmed.to_string())
}

/// Short host label for `Just changed` (`"Opened <host>"`).
pub fn url_host(url: &str) -> &str {
    let lower = url.to_ascii_lowercase();
    let after = if lower.starts_with("https://") {
        &url["https://".len()..]
    } else if lower.starts_with("http://") {
        &url["http://".len()..]
    } else {
        url
    };
    let authority = after.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    if host.is_empty() { url } else { host }
}

/// Extracts per-visual-line UTF-8 text and glyph spans from a shaped `Buffer`.
pub(crate) fn extract_lines(buffer: &Buffer) -> Vec<TextLine> {
    let runs: Vec<_> = buffer.layout_runs().collect();
    let mut out = Vec::with_capacity(runs.len());
    for (idx, run) in runs.iter().enumerate() {
        let mut base = usize::MAX;
        let mut limit = 0usize;
        for g in run.glyphs {
            base = base.min(g.start);
            limit = limit.max(g.end);
        }
        let (text, glyphs, actual_limit) = if base == usize::MAX || run.text.is_empty() {
            (String::new(), Vec::new(), 0usize)
        } else {
            let base = floor_char_boundary(run.text, base.min(run.text.len()));
            let limit = ceil_char_boundary(run.text, limit.min(run.text.len()));
            let limit = limit.max(base);
            let slice = &run.text[base..limit];
            let mut spans = Vec::with_capacity(run.glyphs.len());
            for g in run.glyphs {
                let s = floor_char_boundary(slice, g.start.saturating_sub(base).min(slice.len()));
                let e = ceil_char_boundary(slice, g.end.saturating_sub(base).min(slice.len())).max(s);
                spans.push(GlyphSpan { x: g.x, w: g.w, start: s, end: e });
            }
            (slice.to_string(), spans, limit)
        };
        let after = match runs.get(idx + 1) {
            None => String::new(),
            Some(next) if next.line_i != run.line_i => "\n".to_string(),
            Some(next) => {
                let next_base = next.glyphs.iter().map(|g| g.start).min().unwrap_or(actual_limit);
                if next_base > actual_limit
                    && next_base <= run.text.len()
                    && run.text.is_char_boundary(actual_limit)
                    && run.text.is_char_boundary(next_base)
                {
                    run.text[actual_limit..next_base].to_string()
                } else {
                    String::new()
                }
            }
        };
        out.push(TextLine { top: run.line_top, height: run.line_height, text, glyphs, after });
    }
    out
}

/// Extracts per-line hit boxes for glyphs tagged with `URL_META_BIT`.
pub(crate) fn url_boxes(buffer: &Buffer, urls: &[String]) -> Vec<UrlBox> {
    let mut out = Vec::new();
    for run in buffer.layout_runs() {
        let mut current: Option<(usize, [f32; 4])> = None;
        for glyph in run.glyphs {
            let url_idx = (glyph.metadata & URL_META_BIT != 0).then(|| (glyph.metadata & !URL_META_BIT).saturating_sub(1));
            match (&mut current, url_idx) {
                (Some((n, rect)), Some(idx)) if *n == idx => {
                    let right = (glyph.x + glyph.w).max(rect[0] + rect[2]);
                    let left = rect[0].min(glyph.x);
                    rect[0] = left;
                    rect[2] = right - left;
                }
                (_, None) => push_url_box(&mut out, current.take(), urls),
                (_, Some(idx)) => {
                    push_url_box(&mut out, current.take(), urls);
                    current = Some((idx, [glyph.x, run.line_top, glyph.w, run.line_height]));
                }
            }
        }
        push_url_box(&mut out, current, urls);
    }
    out
}

fn push_url_box(out: &mut Vec<UrlBox>, item: Option<(usize, [f32; 4])>, urls: &[String]) {
    if let Some((idx, rect)) = item {
        if let Some(url) = urls.get(idx) {
            out.push(UrlBox { index: idx, url: url.clone(), rect });
        }
    }
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn ceil_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

#[cfg(test)]
#[path = "text_select_tests.rs"]
mod tests;
