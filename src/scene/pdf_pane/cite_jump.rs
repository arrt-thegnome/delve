//! Bidirectional citation jump back (step 10.2e-4b, PDF 10): resolves PDF
//! citations on a thought's source lines and opens/jumps the PDF reader to the
//! cited page and highlight. `source_links.rs` draws each at its line's end.

use std::path::Path;

use delve::graph::{Graph, Thought, What};

use super::super::Scene;
use super::goto::Named;
use super::mark_pick::Picked;
use super::Pane;

/// A resolved PDF citation attached to a source line in the Reading Pane.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PdfCite {
    pub pdf: String,
    pub page: Option<usize>,
    pub label: Option<String>,
    pub quote: Option<String>,
}

impl PdfCite {
    pub(crate) fn display_label(&self) -> String {
        if let Some(lbl) = self.label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            format!("p. {lbl}")
        } else if let Some(page) = self.page {
            format!("p. {page}")
        } else {
            "PDF".to_string()
        }
    }

    pub(in crate::scene) fn tooltip(&self) -> String {
        let label = self.display_label();
        if label == "PDF" {
            format!("Open {}", self.pdf)
        } else {
            format!("Open {} at {label}", self.pdf)
        }
    }
}

/// Deferred page jump and highlight pick stored on `Pane` while the PDF worker
/// opens the file, reads printed labels, and extracts page characters.
pub(super) struct PendingJump {
    pub page: Option<usize>,
    pub label: Option<String>,
    pub quote: Option<String>,
    pub scrolled: bool,
}

/// Scans a source line for a page citation (`p. <TOKEN>` or `pp. <TOKEN>`,
/// case-insensitive on `p`/`pp`, requiring a non-alphanumeric boundary before
/// `p.`/`pp.`), returning the first alphanumeric page token.
pub(crate) fn parse_cite_page(source: &str) -> Option<String> {
    for (idx, ch) in source.char_indices() {
        if ch != 'p' && ch != 'P' {
            continue;
        }
        if source[..idx].chars().next_back().is_some_and(char::is_alphanumeric) {
            continue;
        }
        let rest = &source[idx..];
        let after = if rest.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("pp.")) {
            &rest[3..]
        } else if rest.get(..2).is_some_and(|s| s.eq_ignore_ascii_case("p.")) {
            &rest[2..]
        } else {
            continue;
        };
        let after = after.trim_start_matches(char::is_whitespace);
        let end = after
            .find(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ')' | ']' | '-' | '–' | '—' | '.'))
            .unwrap_or(after.len());
        let tok = &after[..end];
        if !tok.is_empty() && tok.chars().all(char::is_alphanumeric) {
            return Some(tok.to_string());
        }
    }
    None
}

/// Resolves one optional `PdfCite` per source line of `thought`.
/// Pure and deterministic: never modifies any `.md` file on disk.
pub(crate) fn resolve_cites(dir: &Path, graph: &Graph, thought: &Thought) -> Vec<Option<PdfCite>> {
    let mut out = vec![None; thought.sources.len()];
    if thought.sources.is_empty() {
        return out;
    }

    if let Ok(Some((pdf, h))) = delve::highlights::find_claim(dir, &thought.id) {
        let pdf_lower = pdf.to_lowercase();
        let work_titles: Vec<String> = graph
            .thoughts
            .values()
            .filter(|t| t.what == What::Work && t.file.trim().eq_ignore_ascii_case(&pdf))
            .map(|t| t.title.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        let cite_idx = thought
            .sources
            .iter()
            .position(|src| {
                let low = src.to_lowercase();
                if low.contains(&pdf_lower) || work_titles.iter().any(|wt| low.contains(wt)) {
                    return true;
                }
                parse_cite_page(src).is_some_and(|tok| {
                    h.label.as_deref().is_some_and(|l| l.eq_ignore_ascii_case(&tok))
                        || tok == h.page.to_string()
                })
            })
            .unwrap_or(0);
        out[cite_idx] = Some(PdfCite {
            pdf,
            page: Some(h.page),
            label: h.label,
            quote: Some(h.quote),
        });
    }

    let mut parent_ids: Vec<String> = graph.neighbours(&thought.id).parents.into_iter().map(|n| n.id).collect();
    parent_ids.sort();
    parent_ids.dedup();
    let pdf_parents: Vec<&Thought> = parent_ids
        .iter()
        .filter_map(|id| graph.get(id))
        .filter(|t| t.what == What::Work && super::is_pdf(t.file.trim()))
        .collect();
    if !pdf_parents.is_empty() {
        for (i, src) in thought.sources.iter().enumerate() {
            if out[i].is_some() {
                continue;
            }
            let Some(tok) = parse_cite_page(src) else { continue };
            let low = src.to_lowercase();
            let matched = pdf_parents
                .iter()
                .copied()
                .find(|w| {
                    let title = w.title.trim().to_lowercase();
                    let file = w.file.trim().to_lowercase();
                    (!title.is_empty() && low.contains(&title)) || (!file.is_empty() && low.contains(&file))
                })
                .or_else(|| (pdf_parents.len() == 1).then_some(pdf_parents[0]));
            if let Some(work) = matched {
                out[i] = Some(PdfCite {
                    pdf: work.file.trim().to_string(),
                    page: None,
                    label: Some(tok),
                    quote: None,
                });
            }
        }
    }

    out
}

impl Scene {
    /// Resolves PDF citations for `thought`'s source lines.
    pub(in crate::scene) fn pdf_cites_for(&self, thought: &Thought) -> Vec<Option<PdfCite>> {
        resolve_cites(&self.dir, &self.graph, thought)
    }

    /// Opens `cite.pdf` (or jumps an already-open reader on `cite.pdf`) to the
    /// cited page and selects the matching highlight once characters are ready.
    pub(crate) fn open_pdf_at(&mut self, cite: &PdfCite) -> bool {
        let path = delve::files::files_dir(&self.dir).join(&cite.pdf);
        if !delve::files::valid_name(&cite.pdf) || !path.is_file() {
            self.say(format!("{} isn't in files/ on this machine", cite.pdf), false);
            return true;
        }
        let jump = PendingJump {
            page: cite.page,
            label: cite.label.clone(),
            quote: cite.quote.clone(),
            scrolled: false,
        };
        if self.pdf_pane.pane.as_ref().is_some_and(|p| p.name == cite.pdf) {
            self.pdf_find_close();
            let opened = if let Some(pane) = self.pdf_pane.pane.as_mut() {
                pane.pending_jump = Some(jump);
                pane.goto = None;
                pane.marks.picked = None;
                pane.marks.note_edit = None;
                pane.marks.extract_edit = None;
                pane.sel_clear();
                pane.opened
            } else {
                false
            };
            if opened {
                self.pdf_apply_pending_jump();
            }
            return true;
        }
        self.open_pdf(&cite.pdf);
        if let Some(pane) = self.pdf_pane.pane.as_mut().filter(|p| p.name == cite.pdf) {
            pane.pending_jump = Some(jump);
        }
        true
    }

    /// Applies any pending citation jump on the open PDF pane: scrolls once the
    /// target page (or printed label) is known, then selects the matching
    /// highlight once that page's characters have landed.
    pub(super) fn pdf_apply_pending_jump(&mut self) {
        let (scrolled, page_opt, label_opt, quote_opt) = {
            let Some(pane) = self.pdf_pane.pane.as_ref() else { return };
            if !pane.opened || pane.sizes.is_empty() {
                return;
            }
            let Some(j) = pane.pending_jump.as_ref() else { return };
            (j.scrolled, j.page, j.label.clone(), j.quote.clone())
        };

        let target_page = if scrolled {
            page_opt
        } else if let Some(p) = page_opt {
            let len = self.pdf_pane.pane.as_ref().map_or(1, |pane| pane.sizes.len());
            Some(p.clamp(1, len))
        } else if let Some(lbl) = label_opt.as_deref() {
            let lookup = self.pdf_pane.pane.as_ref().map(|pane| (pane.page_named(lbl), pane.name.clone()));
            match lookup {
                Some((Named::Page(p), _)) => Some(p),
                Some((Named::LabelsComing, _)) => return,
                Some((Named::Miss, pdf_name)) => {
                    if let Some(pane) = self.pdf_pane.pane.as_mut() {
                        pane.pending_jump = None;
                    }
                    self.say(format!("No page \"{lbl}\" in {pdf_name}"), false);
                    return;
                }
                None => return,
            }
        } else {
            if let Some(pane) = self.pdf_pane.pane.as_mut() {
                pane.pending_jump = None;
            }
            return;
        };

        let Some(page) = target_page else { return };
        if !scrolled {
            if let Some((tops, _)) = self.pdf_geometry() {
                self.pdf_scroll_to(Pane::target(&tops, page));
            }
            if let Some(pane) = self.pdf_pane.pane.as_mut() {
                if let Some(j) = pane.pending_jump.as_mut() {
                    j.page = Some(page);
                    j.scrolled = true;
                }
            }
        }

        let Some(q) = quote_opt else {
            if let Some(pane) = self.pdf_pane.pane.as_mut() {
                pane.pending_jump = None;
            }
            return;
        };
        let ready = self
            .pdf_pane
            .pane
            .as_ref()
            .is_some_and(|p| p.chars.contains_key(&page) || p.failed.contains_key(&page) || p.stopped);
        if !ready {
            return;
        }
        let picked = self.pdf_pane.pane.as_ref().and_then(|p| {
            p.marks.by_page_and_quote(page, &q).map(|h| Picked {
                page,
                line: h.line,
                quote: h.quote.clone(),
            })
        });
        if let Some(pane) = self.pdf_pane.pane.as_mut() {
            pane.pending_jump = None;
            if let Some(p) = picked {
                pane.marks.picked = Some(p);
                pane.marks.note_edit = None;
                pane.marks.extract_edit = None;
                pane.sel_clear();
            }
        }
        self.pdf_ensure_picked_visible();
    }

    /// Tests: all `PdfCite` link hits drawn in the notes last frame.
    #[cfg(test)]
    pub fn test_pdf_cite_hits(&self) -> Vec<(crate::plex::Rect, PdfCite)> {
        self.note_links
            .hits
            .iter()
            .filter_map(|(r, t)| match t {
                super::super::text_select::LinkTarget::PdfCite(c) => Some((*r, c.clone())),
                _ => None,
            })
            .collect()
    }
}
