//! A page's characters as the reader's worker sends them (10.2e-1), and
//! what the selection asks of them: the character at a point, a drag's
//! character held to the page, the word around one, the copied text, and
//! the lines a run of them touches. No PDFium here: it's all points.

/// What PDFium reads a line-end hyphen as when it joins a broken word.
const WORD_BREAK: char = '\u{2}';
/// A glyph the PDF gives no text for.
pub(super) const NO_TEXT: char = '\u{fffd}';

/// One character of a page and its box, in points from the page's
/// top-left as shown (left, top, right, bottom); None for a line end
/// PDFium added.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Glyph {
    pub c: char,
    pub rect: Option<[f32; 4]>,
}

/// A letter or digit: what a double-click's word is made of.
fn wordy(c: char) -> bool {
    c.is_alphanumeric()
}

/// The character at `(x, y)` (points): the one whose box holds it, else
/// the nearest line's nearest box. None: the page has no boxes.
pub(super) fn hit(glyphs: &[Glyph], x: f32, y: f32) -> Option<usize> {
    let boxed = || glyphs.iter().enumerate().filter_map(|(i, g)| g.rect.map(|r| (i, r)));
    if let Some((i, _)) = boxed().find(|(_, [l, t, r, b])| (*l..=*r).contains(&x) && (*t..=*b).contains(&y)) {
        return Some(i);
    }
    let off = |v: f32, lo: f32, hi: f32| if v < lo { lo - v } else { (v - hi).max(0.0) };
    let nearest = boxed().min_by(|a, b| (off(y, a.1[1], a.1[3]), off(x, a.1[0], a.1[2])).partial_cmp(&(off(y, b.1[1], b.1[3]), off(x, b.1[0], b.1[2]))).unwrap_or(std::cmp::Ordering::Equal))?;
    let mid = (nearest.1[1] + nearest.1[3]) / 2.0;
    boxed().filter(|(_, r)| (r[1]..=r[3]).contains(&mid)).min_by(|a, b| off(x, a.1[0], a.1[2]).total_cmp(&off(x, b.1[0], b.1[2]))).map(|(i, _)| i)
}

/// A drag's character: held at the page's last one past its last line, at
/// its first above its first line, else `hit`.
pub(super) fn held(glyphs: &[Glyph], x: f32, y: f32) -> Option<usize> {
    let boxed: Vec<(usize, [f32; 4])> = glyphs.iter().enumerate().filter_map(|(i, g)| g.rect.map(|r| (i, r))).collect();
    let (first, last) = (boxed.first()?, boxed.last()?);
    if y > boxed.iter().map(|b| b.1[3]).fold(f32::MIN, f32::max) {
        return Some(last.0);
    }
    if y < boxed.iter().map(|b| b.1[1]).fold(f32::MAX, f32::min) {
        return Some(first.0);
    }
    hit(glyphs, x, y)
}

/// The word around `i`: letters and digits, joined across a line-end
/// hyphen (U+0002, and any line end after it). None off a word.
pub(super) fn word(glyphs: &[Glyph], i: usize) -> Option<(usize, usize)> {
    let c = |k: usize| glyphs.get(k).map_or(' ', |g| g.c);
    if !wordy(c(i)) {
        return None;
    }
    let line_end = |ch: char| matches!(ch, '\r' | '\n');
    let (mut from, mut to) = (i, i);
    loop {
        if wordy(c(to + 1)) {
            to += 1;
        } else if c(to + 1) == WORD_BREAK {
            let mut k = to + 2;
            while line_end(c(k)) {
                k += 1;
            }
            if !wordy(c(k)) {
                break;
            }
            to = k;
        } else {
            break;
        }
    }
    while from > 0 {
        if wordy(c(from - 1)) {
            from -= 1;
            continue;
        }
        let mut k = from - 1;
        while k > 0 && line_end(c(k)) {
            k -= 1;
        }
        if c(k) != WORD_BREAK || k == 0 || !wordy(c(k - 1)) {
            break;
        }
        from = k - 1;
    }
    Some((from, to))
}

/// The copied text, the same normal form a highlight's quote is saved in
/// (moved to `delve::highlights` in 10.2e-2a).
pub(super) use delve::highlights::copy_text;

/// What Ctrl+C's and H's lines add for `n` letters with no text (None: 0).
pub(super) fn no_text_words(n: usize) -> Option<String> {
    match n {
        0 => None,
        1 => Some("1 letter the PDF gives no text for".into()),
        n => Some(format!("{n} letters the PDF gives no text for")),
    }
}

/// Each line a run of `glyphs` touches: its boxes joined, in points.
pub(super) fn rows(glyphs: &[Glyph]) -> Vec<[f32; 4]> {
    let mut rows: Vec<[f32; 4]> = Vec::new();
    for r in glyphs.iter().filter_map(|g| g.rect) {
        let mid = (r[1] + r[3]) / 2.0;
        match rows.last_mut() {
            Some(row) if (row[1]..=row[3]).contains(&mid) => *row = [row[0].min(r[0]), row[1].min(r[1]), row[2].max(r[2]), row[3].max(r[3])],
            _ => rows.push(r),
        }
    }
    rows
}

