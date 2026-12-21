//! The reader's highlights (10.2e-2b-1): the open PDF's highlights file
//! (`delve::highlights`), read when the PDF opens and again on every
//! library reload (`pdf_reload`: its own H, Ctrl+Z, a `delve pdf …
//! highlight` from a terminal, a sync). Each highlight is found again on
//! its own page (`find_on`) once, when that page's characters come or the
//! file is read again, never per frame; found (its characters) or not
//! found (its line and quote). A page whose characters haven't come is
//! neither, and its highlights go with its characters (`trim_chars`).
//!
//! A highlight saved for a page past the PDF's last (another edition) is
//! not found on the last page, once its characters come.
//!
//! H (`pdf_highlight`) keeps the selection as a highlight through
//! `highlights::add` and `Scene::done`, so Ctrl+Z takes it back.
//! `Marks::found` and `Marks::missing` are drawn by `marks_draw.rs`
//! (10.2e-2b-2): the tint, and the not-found count and line.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use delve::highlights::Highlight;

use super::super::Scene;
use super::Pane;

#[cfg(feature = "pdf")]
use delve::highlights::find_on;

/// Without the `pdf` feature nothing is found (the reader never opens).
#[cfg(not(feature = "pdf"))]
fn find_on(_: &[char], _: &str) -> Option<Range<usize>> {
    None
}

/// One page's highlights once its characters came: each found one's
/// characters (and its 1-based file line), and each not found's line in
/// the file and quote, in file order.
#[derive(Default)]
struct OnPage {
    found: Vec<Range<usize>>,
    found_lines: Vec<usize>,
    missing: Vec<(usize, String)>,
}

/// The open PDF's highlights: the file as last read, and what was found
/// on each page whose characters are in.
#[derive(Default)]
pub(super) struct Marks {
    list: Vec<Highlight>,
    pages: HashMap<usize, OnPage>,
    /// Currently selected highlight (click to select, Del to remove, N to note).
    pub(super) picked: Option<super::mark_pick::Picked>,
    /// Open inline margin-note box (`N`).
    pub(super) note_edit: Option<super::mark_pick::NoteEdit>,
    /// Open inline claim-title composer (`E`).
    pub(super) extract_edit: Option<super::mark_extract::ExtractEdit>,
    /// Why the file couldn't be read, until Just changed says it.
    problem: Option<String>,
    /// Said already: not again until the file reads.
    told: bool,
    /// The pages whose highlights not found Just changed has named: once
    /// a page while the PDF is open, through reloads and scrolling.
    told_pages: HashSet<usize>,
}

impl Marks {
    /// Page `page`'s highlights found, as character ranges into the
    /// characters the worker sent for it (none before they come).
    pub(super) fn found(&self, page: usize) -> &[Range<usize>] {
        self.pages.get(&page).map_or(&[], |p| p.found.as_slice())
    }

    /// Page `page`'s found highlights as `(file_line, char_range)` in file order.
    pub(super) fn found_with_lines(&self, page: usize) -> impl Iterator<Item = (usize, &Range<usize>)> {
        let empty: (&[usize], &[Range<usize>]) = (&[], &[]);
        let (lines, ranges) = self.pages.get(&page).map_or(empty, |p| (p.found_lines.as_slice(), p.found.as_slice()));
        lines.iter().copied().zip(ranges.iter())
    }

    /// Look up a highlight by its 1-based line in the highlights file.
    pub(super) fn by_line(&self, line: usize) -> Option<&Highlight> {
        self.list.iter().find(|h| h.line == line)
    }

    /// Look up a highlight on `page` matching `quote`.
    pub(super) fn by_page_and_quote(&self, page: usize, quote: &str) -> Option<&Highlight> {
        self.list.iter().find(|h| h.page == page && h.quote == quote)
    }

    /// Shots: set a margin note in memory on `line` without writing to disk.
    pub(super) fn set_note_in_memory(&mut self, line: usize, note: &str) {
        let Some(h) = self.list.iter_mut().find(|h| h.line == line) else { return };
        h.kept.retain(|raw| !raw.trim_start().starts_with("note: ") && raw.trim() != "note:");
        if !note.trim().is_empty() {
            h.kept.insert(0, format!("  note: {}", note.trim()));
        }
    }

    /// Shots: set a claim id in memory on `line` without writing to disk.
    pub(super) fn set_claim_in_memory(&mut self, line: usize, claim_id: &str) {
        let Some(h) = self.list.iter_mut().find(|h| h.line == line) else { return };
        h.kept.retain(|raw| !raw.trim_start().starts_with("claim: ") && raw.trim() != "claim:");
        if !claim_id.trim().is_empty() {
            h.kept.push(format!("  claim: {}", claim_id.trim()));
        }
    }

    /// Re-matches `picked` (and open inline editors) after `list` is reloaded.
    fn rematch_picked(&mut self) {
        let Some(picked) = self.picked.as_mut() else {
            self.note_edit = None;
            self.extract_edit = None;
            return;
        };
        if let Some(h) = self.list.iter().find(|h| h.page == picked.page && h.quote == picked.quote) {
            picked.line = h.line;
            if let Some(edit) = self.note_edit.as_mut() {
                edit.line = h.line;
            }
            if let Some(edit) = self.extract_edit.as_mut() {
                edit.line = h.line;
            }
        } else {
            self.picked = None;
            self.note_edit = None;
            self.extract_edit = None;
        }
    }

    /// Page `page`'s highlights not found there: each one's line in the
    /// file and its quote (none before its characters come).
    pub(super) fn missing(&self, page: usize) -> &[(usize, String)] {
        self.pages.get(&page).map_or(&[], |p| p.missing.as_slice())
    }

    /// Page `page`'s highlights looked for in `chars`; on the last of
    /// `pages`, those saved past it are not found there too.
    fn find(&mut self, page: usize, chars: &[char], pages: usize) {
        let mut on = OnPage::default();
        for h in self.list.iter().filter(|h| h.page == page || (page == pages && h.page > pages)) {
            match find_on(chars, &h.quote).filter(|_| h.page == page) {
                Some(at) => {
                    on.found.push(at);
                    on.found_lines.push(h.line);
                }
                None => on.missing.push((h.line, h.quote.clone())),
            }
        }
        if on.found.is_empty() && on.missing.is_empty() {
            self.pages.remove(&page);
        } else {
            self.pages.insert(page, on);
        }
    }

    /// Page `page`'s characters went: so does what was found on it.
    pub(super) fn forget(&mut self, page: usize) {
        self.pages.remove(&page);
    }

    /// The place the highlight on line `line` of the file was saved at.
    pub(super) fn saved_place(&self, line: usize) -> Option<String> {
        self.list.iter().find(|h| h.line == line).map(Highlight::place)
    }

    /// The pages with highlights not found that Just changed hasn't
    /// named yet, in page order.
    pub(super) fn untold(&self) -> Vec<usize> {
        let mut pages: Vec<usize> = self.pages.iter().filter(|(p, on)| !on.missing.is_empty() && !self.told_pages.contains(p)).map(|(p, _)| *p).collect();
        pages.sort_unstable();
        pages
    }

    /// Page `page`'s highlights not found are named.
    pub(super) fn told_page(&mut self, page: usize) {
        self.told_pages.insert(page);
    }

    /// Saved highlight count on `page` (from the file list, independent of loaded chars).
    pub(super) fn count_on(&self, page: usize, pages: usize) -> usize {
        self.list.iter().filter(|h| h.page == page || (page == pages && h.page > pages)).count()
    }

    /// Saved highlight count across inclusive page range `from..=to`.
    pub(super) fn count_range(&self, from: usize, to: usize, pages: usize) -> usize {
        self.list.iter().filter(|h| (h.page >= from && h.page <= to) || (to == pages && h.page > pages)).count()
    }
}

impl Pane {
    /// Page `page`'s characters as the worker sent them.
    fn page_chars(&self, page: usize) -> Option<Vec<char>> {
        Some(self.chars.get(&page)?.iter().map(|g| g.c).collect())
    }

    /// Page `page`'s characters came (or the file was read again): its
    /// highlights are found or not found there.
    pub(super) fn marks_find(&mut self, page: usize) {
        if let Some(chars) = self.page_chars(page) {
            self.marks.find(page, &chars, self.sizes.len());
        }
    }
}

impl Scene {
    /// The open PDF's highlights file read again (and when it opens):
    /// each page whose characters are in looks again. A file that can't
    /// be read shows none, and Just changed says why once.
    pub(in crate::scene) fn pdf_reload(&mut self) {
        let Some(pane) = self.pdf_pane.pane.as_mut() else { return };
        let marks = &mut pane.marks;
        match delve::highlights::read(&self.dir, &pane.name) {
            Ok(read) => (marks.list, marks.problem, marks.told) = (read.list, None, false),
            Err(why) => {
                marks.list.clear();
                if !marks.told {
                    marks.problem = Some(why);
                }
            }
        }
        marks.pages.clear();
        marks.rematch_picked();
        let pages: Vec<usize> = pane.chars.keys().copied().collect();
        for page in pages {
            pane.marks_find(page);
        }
        self.pdf_marks_tell();
    }

    /// A file that couldn't be read is said once, after the reader's
    /// greeting (which would cover it); so is each page's highlights not
    /// found (`marks_draw.rs`).
    pub(super) fn pdf_marks_tell(&mut self) {
        let Some(pane) = self.pdf_pane.pane.as_mut().filter(|p| !p.greet) else { return };
        if let Some(why) = pane.marks.problem.take() {
            pane.marks.told = true;
            self.say(format!("Highlights not shown: {why}"), true);
        }
        self.pdf_missing_tell();
    }

    /// H: the selection kept as a highlight in the library's
    /// `highlights/<name>.md` (Ctrl+Z takes it back), the selection
    /// cleared. Refused, writing nothing and keeping the selection: no
    /// selection, the page's label not read yet, words whose first match
    /// on the page is earlier (it would be found there again), and
    /// `highlights::add`'s own refusals.
    #[cfg(feature = "pdf")]
    pub(super) fn pdf_highlight(&mut self) {
        use super::glyphs::{copy_text, no_text_words, NO_TEXT};
        let Some(pane) = self.pdf_pane.pane.as_ref() else { return };
        let Some((page, (lo, hi))) = pane.sel_range() else {
            return self.say("Nothing selected to highlight: drag across words on a page, then H".into(), false);
        };
        if pane.labels_in < page {
            return self.say("Page labels are still being read: H again in a moment".into(), true);
        }
        let Some(chars) = pane.page_chars(page) else { return };
        let quote = copy_text(&chars.get(lo..=hi).unwrap_or_default().iter().collect::<String>());
        if find_on(&chars, &quote).is_some_and(|first| first.start < lo || first.end > hi + 1) {
            let label = pane.label(page).map_or_else(|| page.to_string(), str::to_string);
            let words = format!("\"{quote}\" is also earlier on p. {label}: a highlight is found again by its first match on its page, so take a few more words");
            return self.say(words, true);
        }
        let at = delve::highlights::Page { number: page, pages: pane.sizes.len(), label: pane.label(page), chars: &chars };
        // Letters with no text are counted in the change's own words, so
        // Just changed and the undo list read it as one change.
        let result = delve::highlights::add(&self.dir, &pane.name, &at, &quote).map(|(mut change, line)| {
            if let Some(more) = no_text_words(line.matches(NO_TEXT).count()) {
                change.what = format!("{} · {more}", change.what);
            }
            change
        });
        if self.done(result) {
            if let Some(pane) = self.pdf_pane.pane.as_mut() {
                pane.sel_clear();
            }
        }
    }

    /// Tests: page `page`'s highlights found, as character ranges.
    #[cfg(test)]
    pub fn pdf_highlights(&self, page: usize) -> Vec<Range<usize>> {
        self.pdf_pane.pane.as_ref().map(|p| p.marks.found(page).to_vec()).unwrap_or_default()
    }

    /// Tests: page `page`'s highlights not found (line, quote).
    #[cfg(test)]
    pub fn pdf_missing(&self, page: usize) -> Vec<(usize, String)> {
        self.pdf_pane.pane.as_ref().map(|p| p.marks.missing(page).to_vec()).unwrap_or_default()
    }

    /// Tests: the PDF column rect as laid out now.
    #[cfg(test)]
    pub fn pdf_col_rect(&self) -> Option<crate::plex::Rect> {
        self.pdf_column()
    }
}
