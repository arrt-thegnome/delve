//! Dates Delve can read: a page's `when:` as a start and an optional end
//! (step 6.1, Dec 2 2026). Scan uses it to warn on a `when:` it can't read
//! and to check that an influence link runs forward in time; the timeline
//! will use it to place pages.
//!
//! It reads `1948`; `c. 375 BC` (also `ca.`, `circa`, `BCE`, `AD`, `CE`);
//! spans with an en dash, a hyphen or ` to ` (`1946–1953`, `1946-1953`,
//! `1946 to 1953`, and `1946–53`); open spans (`2013–`, `2013–present`,
//! `2013–now`); months
//! (`Feb 2021 – Nov 2022`, `February 2021`); `c. 800–1908`; a BC span
//! (`500–400 BC`, the era read onto both ends); and decades (`1940s`).
//! Anything else is unreadable: `None`, never a guess.

/// One end of a date: a year (negative for BC), maybe a month (1 to 12),
/// and whether it's "c.".
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Point {
    pub year: i32,
    pub month: Option<u8>,
    pub circa: bool,
}

/// How a span ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum End {
    At(Point),
    /// `2013–`, `2013–present` or `2013–now`: still going.
    Ongoing,
}

/// A date read: a start, and an end for a span (None for a single date).
/// A decade (`1940s`) is the span of its ten years.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct When {
    pub start: Point,
    pub end: Option<End>,
}

impl When {
    /// True when this starts after `other` starts: by year, then by month
    /// when both give one. Equal is not after; "c." doesn't loosen it.
    pub fn starts_after(&self, other: &When) -> bool {
        let (a, b) = (self.start, other.start);
        match (a.month, b.month) {
            (Some(x), Some(y)) if a.year == b.year => x > y,
            _ => a.year > b.year,
        }
    }
}

const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// Reads a `when:`. None when it isn't one of the forms above.
pub fn parse(text: &str) -> Option<When> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let Some((left, right)) = split_span(text) else {
        let (point, decade) = side(text)?;
        let end = decade.then_some(End::At(Point { year: point.year + 9, ..point }));
        return Some(When { start: point, end });
    };
    let right = right.trim();
    if right.is_empty() || right.eq_ignore_ascii_case("present") || right.eq_ignore_ascii_case("now") {
        let (start, decade) = side(left)?;
        return (!decade).then_some(When { start, end: Some(End::Ongoing) });
    }
    // The era written on the end only ("500–400 BC") is read onto both.
    let (left_text, left_era) = strip_era(left.trim());
    let (right_text, right_era) = strip_era(right);
    let (left_era, right_era) = match (left_era, right_era) {
        (None, Some(Era::Bc)) => (Some(Era::Bc), Some(Era::Bc)),
        // "50 BC–30" would be a guess at the end's era.
        (Some(Era::Bc), None) => return None,
        pair => pair,
    };
    let (start, start_decade) = bare(left_text, left_era)?;
    let (mut end, end_decade) = bare(right_text, right_era)?;
    // "1946–53": a two-digit end after a plain four-digit year takes its
    // century. One that would run backward ("1998–05") doesn't read.
    if right_era.is_none() && start.year >= 1000 && start.month.is_none() && right_text.len() == 2 {
        end.year += start.year / 100 * 100;
    }
    if start_decade || end_decade {
        return None;
    }
    let when = When { start, end: Some(End::At(end)) };
    // A span that runs backward isn't a span.
    let ends = When { start: end, end: None };
    (!when.starts_after(&ends)).then_some(when)
}

/// The two sides of a span: at the first en or em dash, hyphen, or " to ".
fn split_span(text: &str) -> Option<(&str, &str)> {
    let lower = text.to_ascii_lowercase();
    let dash = text.char_indices().find(|(_, c)| matches!(c, '–' | '—' | '-')).map(|(at, c)| (at, at + c.len_utf8()));
    let to = lower.find(" to ").map(|at| (at, at + 4));
    let (cut, after) = match (dash, to) {
        (Some(d), Some(t)) => {
            if d.0 < t.0 {
                d
            } else {
                t
            }
        }
        (Some(d), None) => d,
        (None, Some(t)) => t,
        (None, None) => return None,
    };
    Some((&text[..cut], &text[after..]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Era {
    Bc,
    Ad,
}

/// Takes an era word off the end ("375 BC", "30 CE") or the front
/// ("AD 30").
fn strip_era(text: &str) -> (&str, Option<Era>) {
    let era = |word: &str| match word.to_ascii_uppercase().replace('.', "").as_str() {
        "BC" | "BCE" => Some(Era::Bc),
        "AD" | "CE" => Some(Era::Ad),
        _ => None,
    };
    if let Some((rest, last)) = text.rsplit_once(' ') {
        if let Some(e) = era(last) {
            return (rest.trim_end(), Some(e));
        }
    }
    if let Some((first, rest)) = text.split_once(' ') {
        if let Some(e) = era(first) {
            return (rest.trim_start(), Some(e));
        }
    }
    (text, None)
}

/// One date with its own era, and whether it's a decade.
fn side(text: &str) -> Option<(Point, bool)> {
    let (text, era) = strip_era(text.trim());
    bare(text, era)
}

/// "c. Feb 2021", "375", "1940s", with the era already taken off.
fn bare(text: &str, era: Option<Era>) -> Option<(Point, bool)> {
    let mut rest = text.trim();
    let mut circa = false;
    for prefix in ["circa ", "ca. ", "ca.", "c. ", "c."] {
        if rest.len() > prefix.len() && rest.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix)) {
            rest = rest[prefix.len()..].trim_start();
            circa = true;
            break;
        }
    }
    let mut month = None;
    if let Some((word, after)) = rest.split_once(' ') {
        month = Some(month_number(word)?);
        rest = after.trim_start();
    }
    let (digits, decade) = match rest.strip_suffix('s') {
        Some(d) => (d, true),
        None => (rest, false),
    };
    if digits.is_empty() || digits.len() > 4 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let year: i32 = digits.parse().ok()?;
    // "1940s" is a decade; "1900s" could be a century, so it doesn't read.
    if year == 0 || (decade && (month.is_some() || era == Some(Era::Bc) || year % 10 != 0 || year % 100 == 0)) {
        return None;
    }
    let year = if era == Some(Era::Bc) { -year } else { year };
    Some((Point { year, month, circa }, decade))
}

/// "Feb", "Feb.", "February", "Sept" as 1 to 12.
fn month_number(word: &str) -> Option<u8> {
    let word = word.trim_end_matches('.').to_ascii_lowercase();
    if word.len() < 3 {
        return None;
    }
    let at = MONTHS.iter().position(|m| m.starts_with(&word))?;
    Some(at as u8 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eras_months_and_odd_forms() {
        let at = |w: &str| parse(w).map(|w| (w.start.year, w.start.month, w.start.circa));
        assert_eq!(at("AD 30"), Some((30, None, false)));
        assert_eq!(at("30 CE"), Some((30, None, false)));
        assert_eq!(at("ca. 1200"), Some((1200, None, true)));
        assert_eq!(at("circa 1200"), Some((1200, None, true)));
        assert_eq!(at("c. 50 BCE"), Some((-50, None, true)));
        assert_eq!(at("February 2021"), Some((2021, Some(2), false)));
        assert_eq!(at("Sept 1939"), Some((1939, Some(9), false)));
        assert_eq!(parse("2013–present").map(|w| w.end), Some(Some(End::Ongoing)));
        for bad in ["", "the Renaissance", "1953–1946", "400–500 BC", "50 BC–30", "1900s", "1945s", "0", "12345", "Ma 2021", "1940s–1950s", "c.", "June 6, 1944"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn starting_after_is_by_year_then_month() {
        let w = |t: &str| parse(t).unwrap();
        assert!(w("1960").starts_after(&w("1950")));
        assert!(!w("1950").starts_after(&w("1950–1960")), "equal is fine");
        assert!(w("Nov 1950").starts_after(&w("Feb 1950")));
        assert!(!w("Nov 1950").starts_after(&w("1950")), "no month on one side: by year");
        assert!(!w("c. 1951").starts_after(&w("1951")), "c. doesn't loosen it");
        assert!(w("100 BC").starts_after(&w("c. 375 BC")));
    }
}
