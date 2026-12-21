//! The web links written in a source line (10.10b-2c): plain text, as the
//! line has them.

use super::only_web;

/// The web links in `text`, in the order written, each once: from
/// `http://` or `https://` to where it ends (`end_of`), without the
/// `.`, `,`, `;` or `:` the sentence ends it with. One that names no site
/// isn't a link.
pub fn links_in(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("http") {
        let from = &rest[at..];
        let Some(after) = from.strip_prefix("https://").or_else(|| from.strip_prefix("http://")) else {
            rest = &from["http".len()..];
            continue;
        };
        let end = end_of(from);
        rest = &from[end..];
        let link = from[..end].trim_end_matches(['.', ',', ';', ':']);
        let names_a_site = link.len() > from.len() - after.len() && !after.starts_with(['/', '?', '#']);
        if names_a_site && only_web(link).is_ok() && !out.iter().any(|l| l == link) {
            out.push(link.to_string());
        }
    }
    out
}

/// Where the link that starts `from` ends: at whitespace, `]`, `>`, a
/// quote (`"`, `“`, `”`), a code mark, or a `)` the link didn't open
/// itself (a file name like `x_(JUL_02_2007).PDF` keeps its own).
fn end_of(from: &str) -> usize {
    let mut open = 0usize;
    for (at, c) in from.char_indices() {
        match c {
            '(' => open += 1,
            ')' if open > 0 => open -= 1,
            ')' | ']' | '>' | '"' | '`' | '\u{201c}' | '\u{201d}' => return at,
            c if c.is_whitespace() => return at,
            _ => {}
        }
    }
    from.len()
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
