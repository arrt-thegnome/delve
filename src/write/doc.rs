//! A page's frontmatter, line by line (refactor 3d moved it here from
//! `write.rs`): `Doc` parses it and writes it back with only the lines a
//! change touches changed; `fields` reads it as (key, items).

use super::*;

/// Frontmatter fields as (key, items), in order.
pub type Fields = Vec<(String, Vec<String>)>;

/// A page's frontmatter fields with its body. A list's items are its
/// entries; any other field has one item, its value. None if the text has
/// no frontmatter.
pub fn fields(text: &str) -> Option<(Fields, String)> {
    let doc = Doc::parse(text).ok()?;
    let fields = doc
        .fields
        .iter()
        .filter(|(key, _)| !key.is_empty())
        .map(|(key, lines)| {
            let value = lines[0].split_once(':').map(|(_, v)| v.trim()).unwrap_or("");
            let items: Vec<String> = if value.starts_with('[') && value.ends_with(']') {
                value[1..value.len() - 1].split(',').map(unquote).filter(|v| !v.is_empty()).collect()
            } else if !value.is_empty() {
                vec![unquote(value)]
            } else {
                lines[1..].iter().filter_map(|l| l.trim_start().strip_prefix("- ")).map(unquote).collect()
            };
            (key.clone(), items)
        })
        .collect();
    Some((fields, doc.body))
}

/// True when the text's frontmatter says `long: true`.
pub(super) fn is_long(text: &str) -> bool {
    fields(text).is_some_and(|(fields, _)| fields.iter().any(|(k, v)| k == "long" && v.first().is_some_and(|v| v.eq_ignore_ascii_case("true"))))
}

// ---- frontmatter, line by line ----

/// The frontmatter lists that hold links.
pub(super) const LINK_KEYS: [&str; 3] = ["parents", "children", "jumps"];

/// The lists that hold child links (written from either end).
pub(super) const CHILD_KEYS: [&str; 2] = ["parents", "children"];

/// Order new keys are put in.
const ORDER: [&str; 30] = ["title", "home", "aka", "kind", "state", "was", "question", "label", "subjects", "when", "dates", "where", "stops", "settles", "format", "piece", "stage", "by", "model", "link", "file", "sheet", "from", "status", "merge", "long", "sources", "parents", "children", "jumps"];

/// A page as lines: each field is its key line and the lines under it.
pub struct Doc {
    pub fields: Vec<(String, Vec<String>)>,
    pub body: String,
}

impl Doc {
    pub fn parse(text: &str) -> Result<Doc, String> {
        let rest = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n")).ok_or("no frontmatter (--- at the top)")?;
        let end = rest.find("\n---").ok_or("frontmatter has no closing ---")?;
        let front = &rest[..end];
        let after = &rest[end + 4..];
        let body = after.split_once('\n').map(|(_, b)| b).unwrap_or("").to_string();
        let mut fields: Vec<(String, Vec<String>)> = Vec::new();
        // `split`, not `lines`: a blank line just before the closing `---`
        // is kept too.
        for line in front.split('\n').filter(|_| !front.is_empty()) {
            let line = line.trim_end_matches('\r');
            let starts_field = !line.starts_with([' ', '\t', '-', '#']) && line.contains(':');
            if starts_field {
                let key = line.split_once(':').map(|(k, _)| k.trim().to_string()).unwrap_or_default();
                fields.push((key, vec![line.to_string()]));
            } else if let Some((_, lines)) = fields.last_mut() {
                lines.push(line.to_string());
            } else {
                fields.push((String::new(), vec![line.to_string()]));
            }
        }
        Ok(Doc { fields, body })
    }

    pub fn render(&self) -> String {
        let mut out = String::from("---\n");
        for (_, lines) in &self.fields {
            for line in lines {
                out.push_str(line);
                out.push('\n');
            }
        }
        out.push_str("---\n");
        out.push_str(&self.body);
        out
    }

    pub fn find(&self, key: &str) -> Option<usize> {
        self.fields.iter().position(|(k, _)| k == key)
    }

    /// The value of a one-line field, unquoted; empty if it isn't there.
    pub fn value(&self, key: &str) -> String {
        self.find(key).and_then(|at| self.fields[at].1[0].split_once(':').map(|(_, v)| unquote(v))).unwrap_or_default()
    }

    /// Puts a field where it belongs: in place if it's there, else after
    /// the keys that come before it in `ORDER`.
    pub fn put(&mut self, key: &str, lines: Vec<String>) {
        if let Some(at) = self.find(key) {
            if lines.is_empty() {
                self.fields.remove(at);
            } else {
                self.fields[at].1 = lines;
            }
            return;
        }
        if lines.is_empty() {
            return;
        }
        let rank = ORDER.iter().position(|k| *k == key).unwrap_or(ORDER.len());
        let at = self
            .fields
            .iter()
            .rposition(|(k, _)| ORDER.iter().position(|o| o == k).is_some_and(|r| r < rank))
            .map(|i| i + 1)
            .unwrap_or(if rank == 0 { 0 } else { self.fields.len() });
        self.fields.insert(at, (key.to_string(), lines));
    }

    pub fn set_value(&mut self, key: &str, value: Option<&str>) {
        let lines = value.map(|v| vec![format!("{key}: {}", quote(v))]).unwrap_or_default();
        self.put(key, lines);
    }

    /// Changes or drops the items of a list, in place. `edit` gets each item
    /// and returns its new text, or None to drop it. Comment and blank lines
    /// in the list stay where they are. True if anything changed.
    pub fn edit_items(&mut self, key: &str, edit: impl FnMut(&str) -> Option<String>) -> bool {
        self.rewrite_items(key, edit, false)
    }

    /// `edit_items`; with `always`, an inline list is rewritten one item per
    /// line even if no item changed.
    fn rewrite_items(&mut self, key: &str, mut edit: impl FnMut(&str) -> Option<String>, always: bool) -> bool {
        let Some(at) = self.find(key) else { return false };
        let old = self.fields[at].1.clone();
        let value = old[0].split_once(':').map(|(_, v)| v.trim()).unwrap_or("");
        let mut lines = vec![old[0].clone()];
        // `key: [a, b]` or `key: a` turns into one `- item` line each.
        let mut items: Vec<(String, String)> = Vec::new();
        if !value.is_empty() {
            lines[0] = format!("{key}:");
            let inline: Vec<String> = if value.starts_with('[') && value.ends_with(']') {
                value[1..value.len() - 1].split(',').map(unquote).filter(|v| !v.is_empty()).collect()
            } else {
                vec![unquote(value)]
            };
            items.extend(inline.into_iter().map(|i| ("  - ".to_string(), i)));
        }
        let mut changed = always && !value.is_empty();
        let mut rest: Vec<Result<(String, String), String>> = items.into_iter().map(Ok).collect();
        for line in &old[1..] {
            let indent = &line[..line.len() - line.trim_start().len()];
            match line.trim_start().strip_prefix("- ") {
                Some(item) => rest.push(Ok((format!("{indent}- "), unquote(item)))),
                None => rest.push(Err(line.clone())),
            }
        }
        let mut kept_items = 0;
        for entry in rest {
            match entry {
                Ok((lead, item)) => match edit(&item) {
                    Some(new) => {
                        changed |= new != item;
                        lines.push(format!("{lead}{new}"));
                        kept_items += 1;
                    }
                    None => changed = true,
                },
                Err(other) => lines.push(other),
            }
        }
        if !changed {
            return false;
        }
        let only_blank = lines[1..].iter().all(|l| l.trim().is_empty());
        if kept_items == 0 && only_blank {
            self.fields.remove(at);
        } else {
            self.fields[at].1 = lines;
        }
        true
    }

    /// Rewrites every link line in `keys` naming `target`, through `change`.
    /// Lines that don't read as links are left as they are. True if one
    /// names it.
    pub(super) fn edit_links(&mut self, keys: &[&str], target: &str, mut change: impl FnMut(&mut LinkWords)) -> bool {
        let mut names_it = false;
        for key in keys {
            self.edit_items(key, |item| {
                if link_id(item) != target {
                    return Some(item.to_string());
                }
                names_it = true;
                match graph::parse_link(item) {
                    Ok(mut words) => {
                        change(&mut words);
                        Some(words.line())
                    }
                    Err(_) => Some(item.to_string()),
                }
            });
        }
        names_it
    }

    /// Takes out every link line naming `id`. True if there was one.
    pub(super) fn drop_links_to(&mut self, id: &str) -> bool {
        let mut any = false;
        for key in LINK_KEYS {
            any |= self.edit_items(key, |item| (link_id(item) != id).then(|| item.to_string()));
        }
        any
    }

    /// Adds one item to the end of a list, making the list if it's missing.
    pub fn push_item(&mut self, key: &str, item: &str) {
        self.rewrite_items(key, |i| Some(i.to_string()), true);
        match self.find(key) {
            Some(at) => {
                let lines = &mut self.fields[at].1;
                let last_item = lines.iter().rposition(|l| l.trim_start().starts_with("- "));
                let lead = last_item.map(|i| lines[i][..lines[i].len() - lines[i].trim_start().len()].to_string()).unwrap_or("  ".into());
                lines.insert(last_item.map(|i| i + 1).unwrap_or(lines.len()), format!("{lead}- {item}"));
            }
            None => self.put(key, vec![format!("{key}:"), format!("  - {item}")]),
        }
    }
}

pub fn unquote(value: &str) -> String {
    let value = value.trim();
    for q in ['"', '\''] {
        if value.len() >= 2 && value.starts_with(q) && value.ends_with(q) {
            return value[1..value.len() - 1].to_string();
        }
    }
    value.to_string()
}

/// Quotes a value only when reading it back would change it.
pub fn quote(value: &str) -> String {
    let needs = value.starts_with(['"', '\'', '[', '-', '#', ' ']) || value.ends_with(' ') || value.is_empty();
    if needs && !value.contains('"') {
        format!("\"{value}\"")
    } else if needs {
        format!("'{value}'")
    } else {
        value.to_string()
    }
}

/// The id a link line names.
pub fn link_id(item: &str) -> &str {
    item.split('|').next().unwrap_or("").trim().trim_end_matches(".md")
}

/// A label as Delve writes it now: `agent MODEL: LABEL` for an agent
/// (`agent: LABEL` when the model isn't known).
pub(super) fn label_word(label: Label) -> String {
    if by_agent() {
        graph::agent_label_word(label, agent_model().as_deref())
    } else {
        label.word().to_string()
    }
}

/// A label in a footer or command message.
pub(super) fn said_label(label: Label) -> String {
    match label {
        Label::None => "no label".into(),
        _ if by_agent() => format!("{} (an agent's label, until confirmed)", label.word()),
        _ => label.word().into(),
    }
}

/// One line of title: no line breaks, no runs of spaces.
pub(crate) fn clean_title(title: &str) -> String {
    title.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where a page's text starts: just after the closing `---` line. None if
/// it has no frontmatter.
pub fn body_start(text: &str) -> Option<usize> {
    let open = if text.starts_with("---\n") {
        4
    } else if text.starts_with("---\r\n") {
        5
    } else {
        return None;
    };
    let end = open + text[open..].find("\n---")?;
    let after = end + 4;
    Some(match text[after..].find('\n') {
        Some(at) => after + at + 1,
        None => text.len(),
    })
}
