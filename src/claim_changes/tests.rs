use super::diff::{diff, Hunk, MAX_EDITS};
use super::quote;

fn w(text: &str) -> Vec<&str> { text.split_whitespace().collect() }

#[test]
fn diff_finds_each_change_and_joins_close_ones() {
    let (a, b) = (w("a b c d e f g h i j"), w("a X c d e f g h Y j"));
    assert_eq!(diff(&a, &b), (vec![Hunk { old: 1..2, new: 1..2 }, Hunk { old: 8..9, new: 8..9 }], true));
    let (a, b) = (w("a b c d e"), w("a X c Y e"));
    assert_eq!(diff(&a, &b), (vec![Hunk { old: 1..4, new: 1..4 }], true), "one shared word apart reads as one change");
    assert_eq!(diff(&w("a b"), &w("a b c")), (vec![Hunk { old: 2..2, new: 2..3 }], true));
    assert_eq!(diff(&w("a b c"), &w("a c")), (vec![Hunk { old: 1..2, new: 1..1 }], true));
    assert_eq!(diff(&w("same"), &w("same")), (vec![], true));
}

#[test]
fn diff_past_the_bound_gives_one_span_between_the_shared_ends() {
    let a: Vec<String> = (0..2000).map(|i| format!("w{i}")).collect();
    let b: Vec<String> = a.iter().enumerate().map(|(i, s)| if i % 3 == 1 { format!("x{i}") } else { s.clone() }).collect();
    let (a, b): (Vec<&str>, Vec<&str>) = (a.iter().map(String::as_str).collect(), b.iter().map(String::as_str).collect());
    assert!(a.len() / 3 * 2 > MAX_EDITS);
    let (hunks, itemized) = diff(&a, &b);
    assert!(!itemized);
    assert_eq!(hunks, vec![Hunk { old: 1..2000, new: 1..2000 }]);
}

#[test]
fn quote_cuts_on_character_boundaries_and_marks_the_cut() {
    let words: Vec<String> = (0..200).map(|_| "日本語".to_string()).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let q = quote(&words, 0..200, 10, 5);
    assert!(q.starts_with("日本語 日本語 日本") && q.ends_with("語 日本語"), "{q}");
    assert!(q.contains("[... omitted 784 chars ...]"), "{q}");
    assert_eq!(quote(&words, 0..2, 10, 5), "日本語 日本語");
}
