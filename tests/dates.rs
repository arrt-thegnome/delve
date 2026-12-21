//! The date parser (`src/dates.rs`, step 6.1): one assertion per form the
//! brief names. Anything else is unreadable (None), never a guess.

use delve::dates::{parse, End, Point, When};

fn year(year: i32) -> Point {
    Point { year, month: None, circa: false }
}

fn circa(year: i32) -> Point {
    Point { year, month: None, circa: true }
}

fn month(year: i32, month: u8) -> Point {
    Point { year, month: Some(month), circa: false }
}

fn span(start: Point, end: Point) -> Option<When> {
    Some(When { start, end: Some(End::At(end)) })
}

#[test]
fn a_year_reads_as_that_year() {
    assert_eq!(parse("1948"), Some(When { start: year(1948), end: None }));
}

#[test]
fn circa_bc_reads_as_a_negative_year_circa() {
    assert_eq!(parse("c. 375 BC"), Some(When { start: circa(-375), end: None }));
}

#[test]
fn a_span_reads_with_an_en_dash() {
    assert_eq!(parse("1946–1953"), span(year(1946), year(1953)));
}

#[test]
fn a_span_reads_with_a_hyphen() {
    assert_eq!(parse("1946-1953"), span(year(1946), year(1953)));
}

#[test]
fn a_span_reads_with_to() {
    assert_eq!(parse("1946 to 1953"), span(year(1946), year(1953)));
}

#[test]
fn an_open_span_has_no_end_and_is_ongoing() {
    assert_eq!(parse("2013–"), Some(When { start: year(2013), end: Some(End::Ongoing) }));
}

#[test]
fn a_span_reads_with_months() {
    assert_eq!(parse("Feb 2021 – Nov 2022"), span(month(2021, 2), month(2022, 11)));
}

#[test]
fn a_span_can_start_circa() {
    assert_eq!(parse("c. 800–1908"), span(circa(800), year(1908)));
}

#[test]
fn a_bc_span_reads_both_ends_as_bc() {
    assert_eq!(parse("500–400 BC"), span(year(-500), year(-400)));
}

#[test]
fn a_decade_reads_as_the_decade() {
    assert_eq!(parse("1940s"), span(year(1940), year(1949)));
}

#[test]
fn a_verse_to_a_year_does_not_read() {
    assert_eq!(parse("Psalm 139 to 2026"), None);
}

#[test]
fn two_dates_in_brackets_do_not_read() {
    assert_eq!(parse("1612 (French), 1624 (English)"), None);
}

// Added after the 6.1 build (Dec 2 2026): two forms with the same meaning as
// ones already read, together 17 of the library's 74 unreadable dates.

#[test]
fn now_ends_a_span_as_ongoing() {
    assert_eq!(parse("2013–now"), Some(When { start: year(2013), end: Some(End::Ongoing) }));
    assert_eq!(parse("c. 1950–now"), Some(When { start: circa(1950), end: Some(End::Ongoing) }));
}

#[test]
fn a_short_end_year_takes_the_start_century() {
    assert_eq!(parse("1946–53"), span(year(1946), year(1953)));
    assert_eq!(parse("1998–05"), None);
    assert_eq!(parse("1946–5"), None);
    assert_eq!(parse("375–53 BC"), span(year(-375), year(-53)));
}
