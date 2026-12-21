//! The reader's shot fixture (`shot --pdf`): the focused page's `file:`
//! opened in the reader, then a page, the end, held, G's box, a zoom, or
//! a selection (10.2e-1).

use std::time::Instant;

use super::super::Scene;
use super::zoom::ZOOMS;
use super::Pane;
use crate::gpu::Gpu;

impl Scene {
    /// `shot --pdf [cover[,single|,page:N|,select:...|,thumbs|,norail]] | open|page:N|end|held|goto|goto-miss|zoom:N|zoom:N,across:end|select:PAGE:FROM-TO[,zoom:N]`:
    /// the focused work page's PDF just opened (page 1), optionally promoted to
    /// `Cover::Pdf` (`cover`, `cover,single`, `cover,page:N`, `cover,select:...`,
    /// `cover,thumbs`, `cover,norail`), with page N at the top, last page, held
    /// renders, G's box, zoom, or selection. Fails naming what it was still
    /// waiting on after `pdf_wait`'s ceiling.
    pub fn shot_pdf(&mut self, what: &str, gpu: &Gpu, now: Instant) -> Result<(), String> {
        let name = self.graph.get(&self.focus).map(|t| t.file.trim().to_string()).filter(|f| !f.is_empty()).ok_or("--pdf: focus a work page with a file: line (--focus ID)")?;
        if !self.open_chip(&name) {
            return Err(format!("--pdf: {name} didn't open"));
        }
        self.pdf_wait_or_fail(&name)?;
        if !self.pdf_open() {
            return Err(format!("--pdf: {name} didn't open in the reader: {}", self.said_text().unwrap_or_default()));
        }
        let (cover, rest) = if what == "cover" {
            (true, "open")
        } else if let Some(r) = what.strip_prefix("cover,") {
            (true, r)
        } else {
            (false, what)
        };
        if cover {
            self.toggle_pdf_cover(now);
        }
        let rest = if cover && rest == "single" {
            if self.pdf_spread_active() {
                self.pdf_cover_toggle_spread();
            }
            "open"
        } else if cover && rest == "thumbs" {
            self.pdf_rail_set_tab(crate::scene::RailTab::Pages);
            "open"
        } else if cover && rest == "norail" {
            if self.pdf_rail_open() {
                self.pdf_rail_toggle();
            }
            "open"
        } else {
            rest
        };
        let (tops, _) = self.pdf_geometry().ok_or("--pdf: the reader has no column")?;
        let (rest, extract_edit, claim_saved) = if let Some((head, txt)) = rest.split_once(",extract:") {
            (head, Some(txt), None)
        } else if let Some((head, id)) = rest.split_once(",claim:") {
            (head, None, Some(id))
        } else {
            (rest, None, None)
        };
        let (rest, note_edit, note_saved) = if let Some((head, txt)) = rest.split_once(",note-saved:") {
            (head, None, Some(txt))
        } else if let Some((head, txt)) = rest.split_once(",note:") {
            (head, Some(txt), None)
        } else {
            (rest, None, None)
        };
        let (rest, mark_line) = if let Some((head, line_s)) = rest.split_once(",mark:") {
            let line: usize = line_s.parse().map_err(|_| format!("--pdf: bad mark line '{line_s}' in '{what}'"))?;
            (head, Some(line))
        } else {
            (rest, None)
        };
        let bad = || format!("--pdf: '{what}' isn't open, cover[,single|,page:N|,select:...|,thumbs|,norail], page:N (1 to {}), end, held, goto, goto-miss, zoom:N[,across:end] or select:PAGE:FROM-TO[,zoom:N] (N one of {ZOOMS:?})", tops.len());
        match rest {
            "" | "open" => {}
            "held" => self.pdf_hold(true),
            "end" => self.pdf_scroll_to(Pane::scroll_max(&tops)),
            "goto" | "goto-miss" => {
                self.pdf_goto_open();
                let typed = if rest == "goto" { "iv" } else { "zz" };
                self.pdf_goto_ime(typed);
                if rest == "goto-miss" {
                    self.pdf_goto_enter();
                }
            }
            n if n.starts_with("find:") => {
                self.pdf_shot_find(&n["find:".len()..]);
                self.pdf_wait_or_fail(&name)?;
            }
            n if n.starts_with("select:") => {
                // select:PAGE:FROM-TO[,zoom:N]: that page at the top, its
                // characters in (they come with its pixels), then selected.
                let (spec, zoom) = n["select:".len()..].split_once(",zoom:").map_or((&n["select:".len()..], None), |(s, z)| (s, Some(z)));
                let parsed = spec.split_once(':').and_then(|(p, r)| Some((p.parse::<usize>().ok()?, r.split_once('-')?))).and_then(|(p, (a, b))| Some((p, a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)));
                let (page, from, to) = parsed.filter(|(p, ..)| (1..=tops.len()).contains(p)).ok_or_else(|| format!("--pdf: '{what}' isn't select:PAGE:FROM-TO[,zoom:N] (PAGE 1 to {}, FROM and TO character indexes on it)", tops.len()))?;
                self.pdf_scroll_to(Pane::target(&tops, page));
                if let Some(zoom) = zoom {
                    self.pdf_set_zoom(zoom.parse().ok().filter(|z| ZOOMS.contains(z)).ok_or_else(bad)?);
                }
                // (Drawn where the reader is, so its pages are asked for.)
                if self.page_open() {
                    self.page_frame(gpu, now);
                } else {
                    self.frame(gpu, now);
                }
                self.pdf_wait_or_fail(&name)?;
                self.pdf_select_range(page, from, to)?;
            }
            n if n.starts_with("zoom:") => {
                let (zoom, across) = n["zoom:".len()..].split_once(',').map_or((&n["zoom:".len()..], None), |(z, a)| (z, Some(a)));
                let zoom: u32 = zoom.parse().ok().filter(|z| ZOOMS.contains(z)).ok_or_else(bad)?;
                self.pdf_scroll_to(Pane::target(&tops, 5.min(tops.len())));
                self.pdf_set_zoom(zoom);
                match across {
                    None => {}
                    Some("across:end") if zoom > 100 => self.pdf_across_by(f32::MAX),
                    Some(_) => return Err(bad()),
                }
            }
            n => {
                let page: usize = n.strip_prefix("page:").and_then(|p| p.parse().ok()).filter(|p| (1..=tops.len()).contains(p)).ok_or_else(bad)?;
                self.pdf_scroll_to(Pane::target(&tops, page));
            }
        }
        if let Some(line) = mark_line {
            self.frame(gpu, now);
            self.pdf_wait_or_fail(&name)?;
            self.pdf_shot_pick_line(line)?;
        }
        if let Some(txt) = note_saved {
            self.pdf_shot_note_saved(txt)?;
        }
        if let Some(id) = claim_saved {
            self.pdf_shot_claim_saved(id)?;
        }
        if let Some(txt) = note_edit {
            self.pdf_shot_note_edit(txt)?;
        }
        if let Some(title) = extract_edit {
            self.pdf_shot_extract_edit(title)?;
        }
        // The pages in view asked for, and landed before the picture.
        self.frame(gpu, now);
        self.pdf_wait_or_fail(&name)?;
        self.zoom = None;
        Ok(())
    }

    /// `pdf_wait`, or why the shot can't be taken: what was still waited
    /// on at its ceiling (not paper shot as if it were the page).
    fn pdf_wait_or_fail(&mut self, name: &str) -> Result<(), String> {
        if self.pdf_wait() {
            return Ok(());
        }
        Err(format!("--pdf: {name}: still waiting on {} after the reader's wait ran out", self.pdf_waiting_on().unwrap_or("the reader")))
    }
}
