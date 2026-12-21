//! `Pdf::find`'s matching, on a page's characters as PDFium reads them
//! (its own spaces and line ends included): no PDFium here, so it's tested
//! on plain lists of letters.

use std::ops::Range;

/// A page's text as `find` compares it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Unit {
    /// A letter, lower case and without its accent.
    Letter(char),
    /// A run of whitespace; `line` when it ends a line.
    Space { line: bool },
    /// A hyphen at a line's end and the line break after it: nothing, a
    /// space or a hyphen in the words looked for.
    Join,
}

/// One match: the characters it covers, and the ones on each line it spans.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Found {
    pub chars: Range<usize>,
    pub lines: Vec<Vec<usize>>,
}

/// The words looked for, as letters to compare: lower case, accents off,
/// each whitespace run one space. Refused when there are none.
pub(super) fn query(words: &str) -> Result<Vec<char>, String> {
    let mut out = Vec::new();
    for word in words.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        for c in word.chars() {
            fold_into(c, &mut out);
        }
    }
    if out.is_empty() {
        return Err("find needs words to look for".into());
    }
    Ok(out)
}

/// One character as it's compared: lower case, accents off, a curly or
/// typographic quote as the straight one typed on a keyboard, and any
/// hyphen or en/em dash as `-`.
fn fold_into(c: char, out: &mut Vec<char>) {
    let c = match c {
        '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' | '\u{2032}' | '\u{02bc}' => '\'',
        '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{201f}' | '\u{2033}' => '"',
        '\u{2013}' | '\u{2014}' => '-',
        c if is_hyphen(c) => '-',
        c => c,
    };
    for lower in c.to_lowercase() {
        match crate::matching::plain_letters(lower) {
            Some(plain) => out.extend(plain.chars()),
            None => out.push(lower),
        }
    }
}

/// What PDFium reads a hyphen at a line's end as, when it takes it for a
/// word broken across the lines (with no line end after it).
pub(super) const WORD_BREAK: char = '\u{2}';

fn is_hyphen(c: char) -> bool {
    matches!(c, '-' | WORD_BREAK | '\u{ad}' | '\u{2010}' | '\u{2011}')
}

fn is_line_end(c: char) -> bool {
    matches!(c, '\r' | '\n')
}

/// The page's units, each with the characters it came from.
fn units(chars: &[char]) -> Vec<(Unit, Range<usize>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let run_end = |from: usize| (from..chars.len()).find(|&j| !chars[j].is_whitespace()).unwrap_or(chars.len());
        if c.is_whitespace() {
            let end = run_end(i);
            out.push((Unit::Space { line: chars[i..end].iter().any(|&c| is_line_end(c)) }, i..end));
            i = end;
            continue;
        }
        if is_hyphen(c) {
            let end = run_end(i + 1);
            let breaks = chars[i + 1..end].iter().any(|&c| is_line_end(c));
            let between_letters = i > 0 && chars[i - 1].is_alphabetic() && chars.get(end).is_some_and(|c| c.is_alphabetic());
            // PDFium's mark has already decided, and drops the line end.
            if c == WORD_BREAK || (breaks && between_letters) {
                out.push((Unit::Join, i..end));
                i = end;
                continue;
            }
        }
        let mut folded = Vec::new();
        fold_into(if is_hyphen(c) { '-' } else { c }, &mut folded);
        out.extend(folded.into_iter().map(|l| (Unit::Letter(l), i..i + 1)));
        i += 1;
    }
    out
}

/// Where the units from `start` match `query`: the end, or None.
fn match_at(units: &[(Unit, Range<usize>)], start: usize, query: &[char]) -> Option<usize> {
    let (mut at, mut k) = (start, 0);
    while k < query.len() {
        match (units.get(at)?.0, query[k]) {
            // "- " too: a copy of a printed hyphen and line end (`copy_text`).
            (Unit::Join, '-') => k += if query.get(k + 1) == Some(&' ') { 2 } else { 1 },
            (Unit::Join, ' ') | (Unit::Space { .. }, ' ') => k += 1,
            (Unit::Join, _) => {}
            (Unit::Letter(c), q) if c == q => k += 1,
            _ => return None,
        }
        at += 1;
    }
    Some(at)
}

/// Every match of `query` (from `query()`) in `chars`, left to right, not
/// overlapping, each starting on a letter.
pub(super) fn matches(chars: &[char], query: &[char]) -> Vec<Found> {
    let units = units(chars);
    let mut out = Vec::new();
    let mut start = 0;
    while start < units.len() {
        let end = matches!(units[start].0, Unit::Letter(_)).then(|| match_at(&units, start, query)).flatten();
        let Some(end) = end else {
            start += 1;
            continue;
        };
        let mut lines = vec![Vec::new()];
        for (unit, from) in &units[start..end] {
            match unit {
                Unit::Letter(_) => lines.last_mut().unwrap().extend(from.clone()),
                Unit::Space { line: false } => {}
                Unit::Space { line: true } => lines.push(Vec::new()),
                // The hyphen stays with its line.
                Unit::Join => {
                    lines.last_mut().unwrap().push(from.start);
                    lines.push(Vec::new());
                }
            }
        }
        lines.retain(|l| !l.is_empty());
        lines.iter_mut().for_each(|l| l.dedup());
        out.push(Found { chars: units[start].1.start..units[end - 1].1.end, lines });
        start = end;
    }
    out
}

/// The first place `words` is written in `chars`, as `Pdf::find` matches:
/// the characters it covers. None when it isn't there or there are no
/// words. A highlight is found again on its page with it.
pub fn first_match(chars: &[char], words: &str) -> Option<Range<usize>> {
    let query = query(words).ok()?;
    matches(chars, &query).into_iter().next().map(|found| found.chars)
}

/// The words around `hit` on one line, cut to about 40 characters a side
/// with "…" where it's cut.
pub(super) fn context(chars: &[char], hit: Range<usize>) -> String {
    const SIDE: usize = 40;
    let from = hit.start.saturating_sub(SIDE);
    let to = (hit.end + SIDE).min(chars.len());
    let text: String = chars[from..to].iter().map(|&c| if c == WORD_BREAK { '-' } else { c }).collect();
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{}{words}{}", if from > 0 { "…" } else { "" }, if to < chars.len() { "…" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(page: &str, words: &str) -> Vec<Found> {
        matches(&page.chars().collect::<Vec<_>>(), &query(words).unwrap())
    }

    #[test]
    fn a_line_end_hyphen_matches_nothing_a_space_or_a_hyphen() {
        let page = "the black-\r\nmail files";
        for words in ["blackmail", "black mail", "black-mail", "BLACKMAIL files"] {
            let hits = found(page, words);
            assert_eq!(hits.len(), 1, "{words}");
            assert_eq!(hits[0].lines.len(), 2, "{words}: two lines");
        }
        // A hyphen inside a line is only a hyphen.
        assert!(found("a black-mail file", "blackmail").is_empty());
        assert_eq!(found("a black-mail file", "black-mail").len(), 1);
        // PDFium's own mark for a word-break hyphen, with no line end after it.
        for words in ["blackmail", "black mail", "black-mail"] {
            let hits = found("the black\u{2}mail files", words);
            assert_eq!(hits.len(), 1, "{words}");
            assert_eq!(hits[0].lines, [vec![4, 5, 6, 7, 8, 9], vec![10, 11, 12, 13]], "{words}: the mark stays on the first line");
        }
    }

    /// Review round 2: a typed straight quote finds a printed curly one, and
    /// the other way round; a typed hyphen of any kind finds any kind.
    #[test]
    fn quotes_and_hyphens_match_whichever_way_they_are_written() {
        let page = "at the war\u{2019}s end, the \u{201c}Old World.\u{201d} and \u{2018}it\u{2019} and a black\u{2010}mail file";
        for words in ["war's end", "war\u{2019}s end", "war\u{2018}s end", "\"Old World.\"", "\u{201c}Old World.\u{201d}", "'it'", "black-mail", "black\u{2011}mail"] {
            assert_eq!(found(page, words).len(), 1, "{words}");
        }
        let straight = "the war's end, the \"Old World.\" and a black-mail file";
        for words in ["war\u{2019}s end", "\u{201e}Old World.\u{201d}", "black\u{2010}mail"] {
            assert_eq!(found(straight, words).len(), 1, "{words}");
        }
        assert!(found(page, "wars end").is_empty(), "an apostrophe is still a letter to match");
    }

    #[test]
    fn matches_dont_overlap_and_start_on_a_letter() {
        assert_eq!(found("aaaa", "aa").len(), 2);
        let hits = found("one  two\r\nthree", "two three");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].chars, 5..15);
        assert_eq!(hits[0].lines, [vec![5, 6, 7], vec![10, 11, 12, 13, 14]]);
    }

    #[test]
    fn context_is_one_line_cut_at_both_sides() {
        let page: Vec<char> = format!("{}needle{}", "x ".repeat(40), " y".repeat(40)).chars().collect();
        let at = 80..86;
        let text = context(&page, at);
        assert!(text.starts_with('…') && text.ends_with('…') && text.contains("needle"), "{text}");
        assert_eq!(context(&"a\r\nneedle b".chars().collect::<Vec<_>>(), 3..9), "a needle b");
    }

    /// Case 1 (10.2c-4): en/em dashes match `-` and vice versa, and a line-end
    /// en/em dash never acts as `Unit::Join` (never joins words across a line).
    #[test]
    fn en_and_em_dashes_match_hyphens_and_never_join_across_lines() {
        let en = "between 1945\u{2013}1950 the harbour grew";
        let em = "between 1945\u{2014}1950 the harbour grew";
        let ascii = "between 1945-1950 the harbour grew";
        for words in ["1945-1950", "1945\u{2013}1950", "1945\u{2014}1950"] {
            assert_eq!(found(en, words).len(), 1, "en page with {words:?}");
            assert_eq!(found(em, words).len(), 1, "em page with {words:?}");
            assert_eq!(found(ascii, words).len(), 1, "ascii page with {words:?}");
        }
        // Line-end en/em dash is NOT a word-joining hyphen (`Unit::Join`).
        assert!(found("the black\u{2013}\r\nmail files", "blackmail").is_empty(), "line-end en dash must not join words");
        assert!(found("the black\u{2014}\r\nmail files", "blackmail").is_empty(), "line-end em dash must not join words");
    }
}
