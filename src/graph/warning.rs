//! `delve scan`'s warnings: `Warning` and the kinds it counts
//! (`WARNING_KINDS`). Moved out of `graph.rs` (step 7.6a) so its loader
//! has room; re-exported from `graph`.

/// A warning from `delve scan` (step 6.1): listed and counted, like weak
/// reads, but it doesn't fail the scan. `kind` is one of `WARNING_KINDS`;
/// `page` is the page it's on (the one that writes the link), `other` the
/// link's other end (empty for a page's own `when:`), `text` what was
/// written.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Warning {
    pub kind: &'static str,
    pub page: String,
    pub other: String,
    pub text: String,
}

/// Each kind of warning, and how scan's summary counts it.
pub const WARNING_KINDS: [(&str, &str); 27] = [
    ("unreadable-when", "unreadable dates"),
    ("undated-end", "influence links with an undated end"),
    ("unreadable-end", "influence links with an unreadable end"),
    ("no-known", "influence links with no how-it's-known word"),
    ("unknown-via", "unknown via words"),
    ("pushed-no-source", "pushed links with no source number"),
    ("not-influence", "influence words on a link that isn't an influence link"),
    ("pushed-and-pulled", "links both pushed and pulled"),
    ("format-copy", "library FORMAT.md that isn't Delve's (copy Delve's in)"),
    ("stops-not-root", "stops: lines on a page that isn't a root"),
    ("group-no-where", "group pages with no where:"),
    ("unreadable-tie-when", "funds, steers, served or contact links with an unreadable when"),
    ("when-not-tie", "when on a link that isn't funds, steers, served or a contact link"),
    ("person-no-when", "person pages with no when:"),
    ("role-not-served", "as ROLE on a link that isn't served"),
    ("authored-by-other", "authored works whose by: names someone else"),
    ("authored-before-birth", "authored works or positions dated before the person's birth"),
    ("crux-no-side", "pages under a crux with no for or against link to its question"),
    ("settles-not-crux", "settles: lines on a page that is neither a question's crux nor a hunch"),
    ("hunch-no-settles", "hunches with no settles: line (what would settle it)"),
    ("file-missing", "names with no file in files/ here (file:, ![[ ]] or files-web.txt)"),
    ("file-unlinked", "files in files/ no page names"),
    ("files-not-ignored", "files/ folders git doesn't ignore"),
    ("highlight-unreadable", "lines in highlights/ files that aren't - p. LABEL (N): QUOTE"),
    ("highlight-file-missing", "highlights files whose PDF isn't in files/ here"),
    ("highlight-not-a-file", "things in highlights/ that aren't a highlights file"),
    ("multiple-homes", "extra pages marked home: true (only one is Home)"),
];
