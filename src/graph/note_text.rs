//! A long note's text: its title, its body and `## Sources` lines, its
//! Markdown links to other pages, and `slugify`. Moved out of `graph.rs`
//! (split 1b); re-exported from `graph`.

use std::collections::BTreeSet;

/// A note's title: its first heading, up to a colon if there is one early on.
pub fn note_title(markdown: &str, fallback: &str) -> String {
    let heading = markdown.lines().find_map(|line| line.strip_prefix("# ")).unwrap_or(fallback).trim();
    match heading.find(':') {
        Some(at) if at > 0 && at <= 48 => heading[..at].trim().to_string(),
        _ => heading.to_string(),
    }
}

/// Splits a note into its body (without the first heading) and the lines of
/// its `## Sources` section.
pub(super) fn note_parts(markdown: &str) -> (String, Vec<String>) {
    let mut body = String::new();
    let mut sources = Vec::new();
    let mut in_sources = false;
    let mut seen_title = false;
    for line in markdown.lines() {
        if !seen_title && line.starts_with("# ") {
            seen_title = true;
            continue;
        }
        if let Some(heading) = line.strip_prefix("## ") {
            in_sources = heading.trim().eq_ignore_ascii_case("sources");
            if in_sources {
                continue;
            }
        }
        if in_sources {
            let item = line.trim().trim_start_matches(['-', '*']).trim();
            if !item.is_empty() {
                sources.push(item.to_string());
            }
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    (body.trim().to_string() + "\n", sources)
}

/// The `[text](other.md)` links in a note, as ids of pages in the same
/// folder: `wiki::page_links`, the rule the drawn links follow too (no
/// README, nothing in code).
pub fn note_links(markdown: &str) -> BTreeSet<String> {
    crate::wiki::page_links(markdown).into_iter().map(|link| link.id).collect()
}

pub fn slugify(text: &str) -> String {
    let mut slug = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            slug.extend(c.to_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').to_string()
}
