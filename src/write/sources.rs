//! A page's `sources:` list: adding one (`delve source ID TEXT`) and
//! re-tagging one (`delve source ID N --read HOW`). Moved out of `ops.rs`
//! with the re-tag, to keep it under the line cap.

use super::*;
use crate::reads::{said_level, How};

/// Adds a source to the end of the page's list. Returns its number, for a
/// link's source ticks.
pub fn add_source(graph: &Graph, id: &str, source: &str) -> Result<(usize, Change), String> {
    let source = clean_title(source);
    if source.is_empty() {
        return Err("a source needs some text: who, what, when, and where it can be read".into());
    }
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    let number = graph.get(id).map(|t| t.sources.len()).unwrap_or(0) + 1;
    doc.push_item("sources", &quote(&source));
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    Ok((number, plan.apply(format!("Added source {number} to \"{}\"", title_of(graph, id)))?))
}

/// Re-tags source `n` (1 is the first): its `(read: …)` tag becomes `how`,
/// added on the end when the line has none. Nothing else on the line or in
/// the file changes, and the page's label stays. Returns the old tag.
pub fn retag_source(graph: &Graph, id: &str, n: usize, how: How) -> Result<(Option<How>, Change), String> {
    let page = graph.get(id).filter(|t| t.kind == Kind::Thought).ok_or(format!("there's no page '{id}'"))?;
    let count = page.sources.len();
    if n == 0 || n > count {
        let has = match count {
            0 => "has no sources".to_string(),
            1 => "has 1 source".to_string(),
            c => format!("has {c} sources"),
        };
        return Err(format!("\"{}\" {has}; there's no source {n}", page.title));
    }
    let old = said_level(&page.sources[n - 1]);
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    let lines = doc.find("sources").map(|at| &mut doc.fields[at].1).filter(|l| l[0].trim_end().ends_with(':'));
    // The n-th `- ` line of a `sources:` list written one per line.
    let line = lines.and_then(|l| l.iter_mut().skip(1).filter(|l| l.trim_start().starts_with("- ")).nth(n - 1));
    let Some(line) = line else {
        return Err(format!("source {n} of \"{}\" isn't a line of its sources: list (a long note's sources change by hand)", page.title));
    };
    let lead = line.len() - line.trim_start().len() + 2;
    let item = line[lead..].to_string();
    let quote_mark = item.chars().next().filter(|c| matches!(c, '"' | '\'') && item.len() > 1 && item.ends_with(*c));
    let inner = match quote_mark {
        Some(_) => &item[1..item.len() - 1],
        None => item.as_str(),
    };
    // ASCII lowercase keeps the byte offsets the same.
    let tagged = match inner.to_ascii_lowercase().rfind("(read:") {
        Some(at) => match inner[at..].find(')') {
            Some(close) => format!("{}(read: {}){}", &inner[..at], how.word(), &inner[at + close + 1..]),
            None => format!("{}(read: {})", &inner[..at], how.word()),
        },
        None => format!("{} (read: {})", inner.trim_end(), how.word()),
    };
    let new_item = match quote_mark {
        Some(q) => format!("{q}{tagged}{q}"),
        None => quote(&tagged),
    };
    *line = format!("{}{new_item}", &line[..lead]);
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    let what = format!("Source {n} of \"{}\": {} → {}", page.title, old.map_or("untagged", How::word), how.word());
    Ok((old, plan.apply(what)?))
}

