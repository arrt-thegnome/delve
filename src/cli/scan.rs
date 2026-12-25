//! `delve scan`'s help and its choice of list (`ScanMode`): the pages, the
//! weak reads, the warnings, or the pages by place (`--places`, step
//! 7.4a-1; `delve::places` groups them). The scan itself is `read.rs`'s.

use delve::graph::Graph;
use delve::places;

/// Its lines of the help (`cli/mod.rs`'s `USAGE` takes them).
macro_rules! scan_usage {
    () => {
        "  delve scan [--weak | --warnings] [--json] [--dir FOLDER]
      List the pages and any problems, without a window. Its last line
      also counts weak reads: DOCUMENTED pages (yours or an agent's)
      with no source read in full, in excerpts or as an abstract (summary,
      refused and an untagged source don't count). They're warnings, not
      problems: the exit code is about problems only. --weak lists them
      instead of the pages; --json has them as \"weak\". It counts the
      other warnings by kind too: a when: it can't read, an influence link
      with an undated or unreadable end or no how-it's-known word, a via
      word not in the six, pushed with no source number, both pushed and
      pulled, those words on a link that isn't an influence link, and a
      stops: line on a page that isn't a root (it names the page's
      earliest influence parent), a funds, steers, served or contact
      link's when it can't read, when on a link that isn't those, a group page
      with no where: (its seat), a person page with no when: (its life
      span), as ROLE on a link that isn't served, an authored
      work whose by: names someone else, an authored work or
      position dated before the person's birth, a page under a crux
      with no for or against link to its question (crux-no-side), a
      settles: line on a page neither a crux nor a hunch, a hunch with none,
      a file:, ![[name]] or files-web.txt entry naming no file in files/ here, a file there
      with no page, kept link or highlights, files/ that git doesn't ignore, and in highlights/ a line it can't read, a file whose PDF isn't here and a stray. A file: or ![[ ]]
      name with a / or \\, or a leading ., is a problem.
      --warnings lists them (kind, page, other page, the text); --json has
      them as \"warnings\". An influence link that runs backward in time,
      DOCUMENTED on an exposure or inference link, and funds or steers
      with no source number, with a page that isn't a group at either end,
      or with influence, for or against, are problems; so are served or
      authored with no source number, on a jump, with the wrong kind at
      an end, or with influence, for, against or another tie word; and
      a contact word (taught, worked-with, related) off a jump, with no
      source number, with a page that isn't a person at either end, or
      with influence, for, against, a tie word or a second contact word;
      and crux on a jump, with for, against or a label, with another
      link word, or with an end that isn't a question; and a file: or
      ![[name]] that can't name a file in files/ (a / or \\, a leading .,
      or more than 200 bytes), or a files-web.txt line that names no
      kept copy.
      Warning kinds: unreadable-when, undated-end, unreadable-end, no-known, unknown-via, pushed-no-source, not-influence, pushed-and-pulled, format-copy, stops-not-root, group-no-where, unreadable-tie-when, when-not-tie, person-no-when, role-not-served, authored-by-other, authored-before-birth, crux-no-side, settles-not-crux, hunch-no-settles, file-missing, file-unlinked, files-not-ignored, highlight-unreadable, highlight-file-missing, highlight-not-a-file, multiple-homes.
  delve scan --places [--dir FOLDER]
      List pages by place in plain text. This report accepts only --dir.
      Each group shows its name and page count, then each page's id,
      title and original where: value. The last line gives both totals.
      Washington, D.C. groups with Washington, DC and UK groups with
      United Kingdom. All other places stay exactly as written.
      Control and direction characters appear as \\u{..} escapes and
      a backslash appears as \\\\.
"
    };
}

/// Which list `delve scan` prints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanMode {
    /// Every page (the default).
    Pages,
    /// `--weak`: the weak reads.
    Weak,
    /// `--warnings`: the warnings.
    Warnings,
    /// `--places`: the pages by place.
    Places,
}

/// What `parse` saw after `delve scan`: the lists asked for, and the first
/// other flag (only `--dir` goes with `--places`).
#[derive(Default)]
pub struct Flags {
    modes: Vec<ScanMode>,
    other: Option<String>,
}

impl Flags {
    /// One argument, as `parse` reads it (a flag's value never comes here).
    pub fn see(&mut self, argument: &str) {
        let mode = match argument {
            "--weak" => ScanMode::Weak,
            "--warnings" => ScanMode::Warnings,
            "--places" => ScanMode::Places,
            "--json" | "--dir" => return,
            _ => {
                if argument.starts_with("--") && self.other.is_none() {
                    self.other = Some(argument.to_string());
                }
                return;
            }
        };
        if !self.modes.contains(&mode) {
            self.modes.push(mode);
        }
    }

    /// The list to print, or why the flags don't go together.
    pub fn mode(&self, json: bool) -> Result<ScanMode, String> {
        let places = self.modes.contains(&ScanMode::Places);
        match self.modes.as_slice() {
            [] => Ok(ScanMode::Pages),
            [_, _, ..] if places => Err("scan: give one of --weak, --warnings or --places".into()),
            [_, _, ..] => Err("scan: give one of --weak or --warnings".into()),
            [ScanMode::Places] if json => Err("scan --places prints plain text only: it doesn't go with --json".into()),
            [ScanMode::Places] => match &self.other {
                Some(flag) => Err(format!("scan --places takes only --dir FOLDER, not {flag}")),
                None => Ok(ScanMode::Places),
            },
            [mode] => Ok(*mode),
        }
    }
}

/// `delve scan --places`: the two rules, each group with its pages, and
/// the totals. Every value from a page goes through `shown`.
pub fn places_report(graph: &Graph) -> String {
    let groups = places::groups(graph);
    let mut out = String::from("Pages by place (where:). Two spellings are shown together: \"Washington, D.C.\" with \"Washington, DC\",\n");
    out.push_str("and \"UK\" with \"United Kingdom\". Every other place is its own group, exactly as written.\n\n");
    if groups.is_empty() {
        out.push_str("No page has a place (where:) yet, so there are no groups.\n");
    }
    for group in &groups {
        out.push_str(&format!("{} · {}\n", shown(group.name), count(group.pages.len(), "page")));
        for page in &group.pages {
            out.push_str(&format!("  {}  {}  (where: {})\n", shown(&page.id), shown(&page.title), shown(&page.place)));
        }
        out.push('\n');
    }
    let pages: usize = groups.iter().map(|g| g.pages.len()).sum();
    out.push_str(&format!("{} with a place, {}.\n", count(pages, "page"), count(groups.len(), "group")));
    out
}

/// "1 page", "3 pages".
fn count(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// `text` safe for a terminal, nothing cut (`delve::wording::shown`).
pub(super) use delve::wording::shown;
