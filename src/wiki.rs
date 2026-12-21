//! `[[Name]]` in a thought's text: finding them, matching them to thoughts,
//! and rewriting them when a thought is renamed. Also Markdown page links,
//! `[text](id.md)`: `page_links` finds them, for the drawn links and the
//! graph's jumps alike (`graph::note_links`).
//!
//! A name matches a thought by its title (any case) or its id. `[[ ]]` and
//! `[text](id.md)` inside code (a fenced block or `inline code`) are just
//! text.

use std::ops::Range;

use crate::graph::{Graph, Thought};

/// One `[[Name]]`: where it sits in the text (brackets included) and the
/// name inside, trimmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    pub range: Range<usize>,
    pub name: String,
}

/// Byte ranges of `inline code` on one line.
fn code_spans(line: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'`' {
            i += 1;
            continue;
        }
        // A run of n backticks opens; the next run of exactly n closes.
        let start = i;
        while i < bytes.len() && bytes[i] == b'`' {
            i += 1;
        }
        let ticks = i - start;
        let mut j = i;
        let mut closed = None;
        while j < bytes.len() {
            if bytes[j] == b'`' {
                let run = j;
                while j < bytes.len() && bytes[j] == b'`' {
                    j += 1;
                }
                if j - run == ticks {
                    closed = Some(j);
                    break;
                }
            } else {
                j += 1;
            }
        }
        match closed {
            Some(end) => {
                spans.push(start..end);
                i = end;
            }
            // An unclosed run is plain text.
            None => i = start + ticks,
        }
    }
    spans
}

/// Every `[[Name]]` in `text`, in order, outside code. Unclosed ones, empty
/// ones and ones with a bracket or line break inside are left out; in
/// `[[a [[b]]`, the inner one counts. `![[name]]` names a file, not a
/// page: that's `embeds`.
pub fn mentions(text: &str) -> Vec<Mention> {
    brackets(text).into_iter().filter(|(_, embed)| !embed).map(|(m, _)| m).collect()
}

/// Every `![[name]]` in `text`, in order, outside code: a file in the
/// library's `files/` (`crate::files`). Its range takes in the `!`; its
/// name is as written, trimmed, a bad one (`a/b.png`) included, for scan
/// to flag. The same rules as `mentions` otherwise.
pub fn embeds(text: &str) -> Vec<Mention> {
    brackets(text)
        .into_iter()
        .filter(|(_, embed)| *embed)
        .map(|(m, _)| Mention { range: m.range.start - 1..m.range.end, name: m.name })
        .collect()
}

/// Every `[[x]]` outside code, and whether a `!` comes right before it.
fn brackets(text: &str) -> Vec<(Mention, bool)> {
    let mut out = Vec::new();
    for (start, line, code) in prose_lines(text) {
        let mut i = 0;
        while let Some(at) = line[i..].find("[[") {
            let open = i + at;
            let inner_start = open + 2;
            let Some(close) = line[inner_start..].find("]]") else { break };
            let inner = &line[inner_start..inner_start + close];
            if inner.contains('[') {
                // `[[a [[b]]` or `[[[b]]`: try again one bracket on.
                i = open + 1;
                continue;
            }
            let end = inner_start + close + 2;
            let in_code = code.iter().any(|c| c.start <= open && open < c.end);
            let name = inner.trim();
            if !in_code && !name.is_empty() && !inner.contains(['[', ']', '\n', '\r']) {
                let embed = line[..open].ends_with('!');
                out.push((Mention { range: start + open..start + end, name: name.to_string() }, embed));
            }
            i = end;
        }
    }
    out
}

/// Each line outside fenced code, with where it starts in the text and its
/// `inline code` spans.
fn prose_lines(text: &str) -> Vec<(usize, &str, Vec<Range<usize>>)> {
    let mut out = Vec::new();
    let mut fenced = false;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if !fenced {
            out.push((start, line, code_spans(line)));
        }
    }
    out
}

/// One Markdown link to a page in the same folder, `[text](id.md)`: where
/// it sits in the text (brackets and target included), its words as
/// written, and the page's id (the file name without `.md` or `#part`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLink {
    pub range: Range<usize>,
    pub text: String,
    pub id: String,
}

/// The page a link target names, when it's a page link: no `/`, no `:`,
/// `.md` before any `#part`, and not the README (a link to it cites the
/// truth rules, it doesn't connect two pages).
pub fn page_target(target: &str) -> Option<&str> {
    let path = target.split('#').next().unwrap_or("");
    if path.contains(['/', ':']) {
        return None;
    }
    path.strip_suffix(".md").filter(|id| !id.is_empty() && !id.eq_ignore_ascii_case("readme"))
}

/// Every `[text](id.md)` page link in `text`, in order, outside code. Other
/// links (`https:`, `../up.md`, the README) aren't page links.
pub fn page_links(text: &str) -> Vec<PageLink> {
    let mut out = Vec::new();
    for (start, line, code) in prose_lines(text) {
        let mut from = 0;
        let mut i = 0;
        while let Some(at) = line[i..].find("](") {
            let close = i + at;
            let after = close + 2;
            let Some(len) = line[after..].find(')') else { break };
            let end = after + len + 1;
            i = after;
            // Its `[`: back from the `]`, past any balanced brackets inside.
            let mut depth = 0usize;
            let mut open = None;
            for (k, c) in line[from..close].char_indices().rev() {
                match c {
                    ']' => depth += 1,
                    '[' if depth == 0 => {
                        open = Some(from + k);
                        break;
                    }
                    '[' => depth -= 1,
                    _ => {}
                }
            }
            let in_code = |at: usize| code.iter().any(|c| c.start <= at && at < c.end);
            let (Some(open), Some(id)) = (open, page_target(&line[after..end - 1])) else { continue };
            if in_code(open) || in_code(close) {
                continue;
            }
            out.push(PageLink { range: start + open..start + end, text: line[open + 1..close].to_string(), id: id.to_string() });
            from = end;
            i = end;
        }
    }
    out
}

/// What a page link shows, and the page it goes to (None when no page has
/// its id): the page's title when its words are just the file name
/// (`name.md`, `name`, either with a `#part`), else its own words.
pub fn page_link_words<'a>(graph: &'a Graph, link: &PageLink) -> (String, Option<&'a Thought>) {
    let page = graph.get(&link.id);
    match page {
        Some(page) if says_file_name(link) => (page.title.clone(), Some(page)),
        _ => (link.text.clone(), page),
    }
}

/// Whether a page link's words are just its file name (`name.md`, `name`,
/// either with a `#part`, any case).
fn says_file_name(link: &PageLink) -> bool {
    let words = link.text.trim();
    let bare = words.split('#').next().unwrap_or(words);
    bare.strip_suffix(".md").unwrap_or(bare).eq_ignore_ascii_case(&link.id)
}

/// A `[[Name]]` or a page link, as found in the text.
enum Found {
    Mention(Mention),
    Page(PageLink),
}

impl Found {
    fn range(&self) -> &Range<usize> {
        match self {
            Found::Mention(m) => &m.range,
            Found::Page(p) => &p.range,
        }
    }
}

/// Both kinds of link, in reading order. A page link that overlaps a
/// `[[Name]]` (`[[a]](b.md)`) is left to the `[[ ]]`.
fn found(text: &str) -> Vec<Found> {
    let mentions = mentions(text);
    let pages: Vec<PageLink> = page_links(text).into_iter().filter(|p| !mentions.iter().any(|m| m.range.start < p.range.end && p.range.start < m.range.end)).collect();
    let mut out: Vec<Found> = mentions.into_iter().map(Found::Mention).chain(pages.into_iter().map(Found::Page)).collect();
    out.sort_by_key(|f| f.range().start);
    out
}

/// A title put between link marks: the marks that would end the link or
/// start code escaped (`\`, `` ` ``, `[`, `]`). Emphasis stays, as the
/// library writes it in titles ("Allegro's *The Sacred Mushroom*"), and
/// as `[[Name]]` names go in.
fn escaped(text: &str) -> String {
    text.chars().flat_map(|c| if matches!(c, '\\' | '`' | '[' | ']') { vec!['\\', c] } else { vec![c] }).collect()
}

/// The text with each page link written as the words it shows (a card's
/// excerpt, the timeline's side pane): plain words, no Markdown added.
pub fn page_links_as_words(graph: &Graph, text: &str) -> String {
    let mut out = String::new();
    let mut last = 0;
    for link in page_links(text) {
        out.push_str(&text[last..link.range.start]);
        out.push_str(&page_link_words(graph, &link).0);
        last = link.range.end;
    }
    out.push_str(&text[last..]);
    out
}

/// The thought a name means: its id exactly, else its title in any case.
pub fn resolve<'a>(graph: &'a Graph, name: &str) -> Option<&'a Thought> {
    let name = name.trim();
    if let Some(thought) = graph.get(name) {
        return Some(thought);
    }
    let lower = name.to_lowercase();
    graph.thoughts.values().find(|t| t.title.to_lowercase() == lower)
}

/// Each thought the text names (ids, in order of first mention, each once).
pub fn targets(graph: &Graph, text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for mention in mentions(text) {
        if let Some(thought) = resolve(graph, &mention.name) {
            if !out.contains(&thought.id) {
                out.push(thought.id.clone());
            }
        }
    }
    out
}

/// What to write between `[[ ]]` for the thought `id` titled `title`: the
/// title, unless it holds a bracket (it wouldn't read back) or names a
/// different thought first; then the id.
pub fn name_for(graph: &Graph, id: &str, title: &str) -> String {
    let readable = !title.contains(['[', ']']) && !title.trim().is_empty();
    // On a rename the graph still has the old title, so a new title nobody
    // has yet resolves to nothing: that's fine.
    let other_first = resolve(graph, title).is_some_and(|t| t.id != id);
    if readable && !other_first {
        title.to_string()
    } else {
        id.to_string()
    }
}

/// The text ready to draw: each `[[Name]]` that matches becomes the name
/// between link marks (no brackets), one that doesn't is marked dim with
/// its brackets. A `[text](id.md)` page link becomes its words between
/// link marks (the page's title when they're just its file name), or its
/// words dim when no page has that id (a file named in capitals, such as
/// `FORMAT.md`, isn't a page id: it's left as written). Returns the ids the links go to,
/// by number, in reading order.
pub fn marked(graph: &Graph, text: &str) -> (String, Vec<String>) {
    use crate::marks::{link_mark, DIM_CLOSE, DIM_OPEN, LINK_CLOSE, LINK_OPEN};
    let mut out = String::new();
    let mut ids = Vec::new();
    let mut last = 0;
    for link in found(text) {
        out.push_str(&text[last..link.range().start]);
        // (The words to show, as Markdown, and the page, if any.)
        let (words, page) = match &link {
            Found::Mention(mention) => match resolve(graph, &mention.name) {
                Some(thought) => (mention.name.clone(), Some(thought)),
                None => (text[mention.range.clone()].to_string(), None),
            },
            Found::Page(link) => match graph.get(&link.id) {
                // A title is words, not Markdown; the link's own text is.
                Some(page) if says_file_name(link) => (escaped(&page.title), Some(page)),
                // A file in capitals (FORMAT.md, AGENTS.md) isn't a page
                // id, so it isn't a broken page link: left as written, plain.
                None if link.id.chars().any(char::is_uppercase) => {
                    out.push_str(&text[link.range.clone()]);
                    last = link.range.end;
                    continue;
                }
                page => (link.text.clone(), page),
            },
        };
        match page {
            Some(thought) => {
                out.extend([LINK_OPEN, link_mark(ids.len())]);
                out.push_str(&words);
                out.push(LINK_CLOSE);
                ids.push(thought.id.clone());
            }
            None => {
                out.push(DIM_OPEN);
                out.push_str(&words);
                out.push(DIM_CLOSE);
            }
        }
        last = link.range().end;
    }
    out.push_str(&text[last..]);
    (out, ids)
}

/// The text with every `[[Old]]` that means `id` written as `[[New]]`.
/// None when nothing changed.
pub fn rename_in(graph: &Graph, text: &str, id: &str, old_title: &str, new_title: &str) -> Option<String> {
    let new_name = name_for(graph, id, new_title);
    let mut out = String::new();
    let mut last = 0;
    for mention in mentions(text) {
        // Only the title form: `[[id]]` still works after a rename.
        let names_it = mention.name.to_lowercase() == old_title.trim().to_lowercase();
        if names_it &&resolve(graph, &mention.name).is_some_and(|t| t.id == id) && mention.name != id {
            out.push_str(&text[last..mention.range.start]);
            out.push_str(&format!("[[{new_name}]]"));
            last = mention.range.end;
        }
    }
    if last == 0 {
        return None;
    }
    out.push_str(&text[last..]);
    Some(out)
}

/// One piece of a page's body text: plain text, a resolved `[[Name]]`
/// mention or `[text](id.md)` page link (`page`), or a bare
/// `http://`/`https://` web address (`url`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Piece {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// The text split into plain runs, `[[Name]]` mentions and `[text](id.md)`
/// page links (with `page: Some(id)` when resolved; a page link's text is
/// the page's title when it's just the file name), and bare
/// `http://`/`https://` web addresses (trimming trailing sentence
/// punctuation `. , ; : ! ?`).
pub fn pieces(graph: &Graph, text: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut at = 0;
    for link in found(text) {
        plain_with_urls(&text[at..link.range().start], &mut out);
        at = link.range().end;
        let (text, page) = match link {
            Found::Mention(mention) => {
                let page = resolve(graph, &mention.name).map(|t| t.id.clone());
                (mention.name, page)
            }
            Found::Page(link) => {
                let (words, page) = page_link_words(graph, &link);
                (words, page.map(|p| p.id.clone()))
            }
        };
        out.push(Piece { text, page, url: None });
    }
    plain_with_urls(&text[at..], &mut out);
    out
}

/// Plain text, with each `http://` or `https://` address its own piece.
fn plain_with_urls(text: &str, out: &mut Vec<Piece>) {
    let mut rest = text;
    while let Some(start) = [rest.find("https://"), rest.find("http://")].into_iter().flatten().min() {
        let end = rest[start..].find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | ']' | '"' | '<')).map(|e| start + e).unwrap_or(rest.len());
        // A sentence's full stop or comma isn't part of the address.
        let end = start + rest[start..end].trim_end_matches(['.', ',', ';', ':', '!', '?']).len();
        if start > 0 {
            out.push(Piece { text: rest[..start].to_string(), page: None, url: None });
        }
        let url = rest[start..end].to_string();
        out.push(Piece { text: url.clone(), page: None, url: Some(url) });
        rest = &rest[end..];
    }
    if !rest.is_empty() {
        out.push(Piece { text: rest.to_string(), page: None, url: None });
    }
}

#[cfg(test)]
mod tests;
