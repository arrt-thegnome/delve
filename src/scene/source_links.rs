//! The links at a source line's end (10.10b-2c): a PDF page link first
//! (`↗ p. LABEL`, `pdf_pane/cite_jump.rs`), then one per web link the line
//! has, in the order written: `↗ web` opens the web reader on it, `↗ copy`
//! the copy the kept-copies record names for that exact link
//! (`files/kept.rs`) when its file is in `files/` here. The link inside
//! the line's own words stays plain text. `centre.rs` writes each as a
//! synthetic link in the Sources list's Markdown (`end_marks`) and takes
//! them back out of the pieces once laid out (`extract`), so a step, the
//! focus edge, a click and the pointer work as for any other link.

use std::collections::HashMap;

use delve::files::kept;
use delve::graph::Thought;
use delve::marks::{link_mark, LINK_CLOSE, LINK_OPEN};

use super::pdf_pane::PdfCite;
use super::reading::Target;
use super::text_select::LinkTarget;
use super::web_pane::OpenedFor;
use super::{NotePiece, Scene};

/// The synthetic link target's prefix: then the source's place from 0, `:`,
/// and the link's place among its ends.
const PREFIX: &str = "delve-source-end:";

/// The most characters of a path's last part a link names, the `…` too.
const PART_MAX: usize = 24;

/// A web link on a source line.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct SourceLink {
    /// The source line, from 1.
    pub number: usize,
    /// The link, as the line writes it.
    pub link: String,
    /// Its kept copy's name in `files/`, when that file is here.
    pub copy: Option<String>,
    /// What it says after the word: nothing for a line's only link, else
    /// the site, and the path's last part when the line has the site twice.
    names: String,
}

impl SourceLink {
    /// As drawn, its spaces unbreakable so a short one wraps whole.
    fn label(&self) -> String {
        let word = if self.copy.is_some() { "copy" } else { "web" };
        let label = format!("↗ {word} {}", self.names);
        label.trim_end().replace(' ', "\u{a0}")
    }

    pub(super) fn tooltip(&self) -> String {
        self.copy.as_ref().map_or_else(|| self.link.clone(), |name| format!("Open {name}"))
    }

    /// What Enter does on it, as the notes' hint line says it.
    pub(super) fn enter_hint(&self) -> &'static str {
        if self.copy.is_some() {
            " · Enter read the copy"
        } else {
            " · Enter read it here"
        }
    }
}

/// One link at a source line's end.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum EndLink {
    Pdf(PdfCite),
    Web(SourceLink),
}

impl EndLink {
    /// What the notes' keys step to.
    pub(super) fn target(&self) -> Target {
        match self {
            EndLink::Pdf(cite) => Target::PdfCite(cite.clone()),
            EndLink::Web(link) => Target::SourceLink(link.clone()),
        }
    }

    /// What a click on it follows.
    pub(super) fn hit(&self) -> LinkTarget {
        match self {
            EndLink::Pdf(cite) => LinkTarget::PdfCite(cite.clone()),
            EndLink::Web(link) => LinkTarget::SourceLink(link.clone()),
        }
    }

    pub(super) fn tooltip(&self) -> String {
        match self {
            EndLink::Pdf(cite) => cite.tooltip(),
            EndLink::Web(link) => link.tooltip(),
        }
    }
}

/// A link's site: its host in lower case, without `www.`.
fn site(link: &str) -> String {
    let host = super::web_pane::host(link).to_lowercase();
    host.strip_prefix("www.").map_or(host.clone(), str::to_string)
}

/// The last part of a link's path, with the query after it, cut with `…`;
/// empty when the link is the site alone.
fn last_part(link: &str) -> String {
    let rest = link.split_once("://").map_or(link, |(_, r)| r);
    let rest = rest.split('#').next().unwrap_or(rest);
    let (path, query) = rest.split_once('?').map_or((rest, None), |(p, q)| (p, Some(q)));
    let path = path.split_once('/').map_or("", |(_, p)| p).trim_end_matches('/');
    let mut part = path.rsplit('/').next().unwrap_or("").to_string();
    if let Some(query) = query {
        part.push('?');
        part.push_str(query);
    }
    if part.chars().count() > PART_MAX {
        part = part.chars().take(PART_MAX - 1).chain(['…']).collect();
    }
    part
}

/// What each of a line's links says after its word (`SourceLink::names`).
fn names(links: &[String]) -> Vec<String> {
    if links.len() < 2 {
        return vec![String::new(); links.len()];
    }
    let sites: Vec<String> = links.iter().map(|l| site(l)).collect();
    let mut times: HashMap<&str, usize> = HashMap::new();
    for site in &sites {
        *times.entry(site).or_default() += 1;
    }
    let name = |(link, site): (&String, &String)| if times[site.as_str()] > 1 { format!("{site} {}", last_part(link)).trim_end().to_string() } else { site.clone() };
    links.iter().zip(&sites).map(name).collect()
}

/// The Markdown after source `at`'s words (from 0): each end link, marked
/// with its number in `targets`, which gets its synthetic target.
pub(super) fn end_marks(at: usize, ends: &[EndLink], targets: &mut Vec<String>) -> String {
    let mut out = String::new();
    for (k, end) in ends.iter().enumerate() {
        let mark = link_mark(targets.len());
        targets.push(format!("{PREFIX}{at}:{k}"));
        // Room for the focus edge round a web link, beside the words and
        // the link before it.
        let (gap, label) = match end {
            EndLink::Pdf(cite) => (" ", format!("↗ {}", cite.display_label())),
            EndLink::Web(link) => (if k == 0 { "  " } else { "   " }, escaped(&link.label())),
        };
        out.push_str(&format!("{gap}{LINK_OPEN}{mark}{label}{LINK_CLOSE}"));
    }
    out
}

/// `words` with Markdown's marks escaped: a path's `_` is no emphasis.
fn escaped(words: &str) -> String {
    words.chars().flat_map(|c| if c.is_ascii_punctuation() { vec!['\\', c] } else { vec![c] }).collect()
}

/// Moves the synthetic links out of each piece's `links` into its `cites`.
pub(super) fn extract(pieces: &mut [NotePiece], ends: &[Vec<EndLink>]) {
    let end_of = |id: &str| {
        let (at, k) = id.strip_prefix(PREFIX)?.split_once(':')?;
        ends.get(at.parse::<usize>().ok()?)?.get(k.parse::<usize>().ok()?)
    };
    for piece in pieces {
        for (id, rect, n) in std::mem::take(&mut piece.links) {
            match end_of(&id) {
                Some(end) => piece.cites.push((end.clone(), rect, n)),
                None => piece.links.push((id, rect, n)),
            }
        }
    }
}

impl Scene {
    /// Each of `thought`'s source lines' end links, the page link first.
    /// The record is read once, and only when a line has a web link.
    pub(super) fn source_ends(&self, thought: &Thought) -> Vec<Vec<EndLink>> {
        let mut copies = None;
        let pages = self.pdf_cites_for(thought);
        thought
            .sources
            .iter()
            .zip(pages)
            .enumerate()
            .map(|(i, (source, page))| {
                let links = delve::web::links_in(source);
                let names = names(&links);
                let web = links.into_iter().zip(names).map(|(link, names)| {
                    // (As `kept::copy_of` finds it, the file here too.)
                    let copies: &Vec<kept::Copy> = copies.get_or_insert_with(|| kept::copies(&self.dir));
                    let copy = copies.iter().find(|c| c.link == link).map(|c| c.name.clone());
                    let copy = copy.filter(|name| delve::files::files_dir(&self.dir).join(name).is_file());
                    EndLink::Web(SourceLink { number: i + 1, link, copy, names })
                });
                page.map(EndLink::Pdf).into_iter().chain(web).collect()
            })
            .collect()
    }

    /// Enter or a click on a source's link: the kept copy as its chip
    /// opens, else the web page in the reader.
    pub(super) fn open_source_link(&mut self, link: &SourceLink) -> bool {
        match &link.copy {
            Some(name) => self.open_chip(name),
            None => {
                self.open_web(link.link.clone(), OpenedFor::Source(link.number));
                true
            }
        }
    }

    /// Target `i` comes right after the outlined source line and is the
    /// first link at its end: → goes on to it while the line shows, though
    /// a small window has the link below the fold (`notes_step`).
    pub(super) fn ends_outlined_line(&self, i: usize) -> bool {
        let (Some(at), Some(notes)) = (self.notes_at, &self.notes) else { return false };
        let what = |k: usize| notes.targets.get(k).map(|t| &t.what);
        i == at + 1 && matches!(what(at), Some(Target::Source(_))) && matches!(what(i), Some(Target::PdfCite(_) | Target::SourceLink(_)))
    }
}
