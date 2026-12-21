//! The place kept across restarts (10.2c-3): each PDF's top page, how far
//! down it and its zoom in `pdf-places` in the state folder (beside
//! `settings`; never in the library, never synced). One line per PDF,
//! `NAME<TAB>PAGE<TAB>FRACTION<TAB>ZOOM`, newest first, at most 200.
//! Read once, the first time a PDF opens; written when the reader closes
//! and when Delve quits with it open. A field that doesn't read lands on
//! its default (page 1, the top, 100%); a line with the wrong number of
//! fields lands on all three. The places kept in memory come first.

use std::path::PathBuf;

use super::super::Scene;
use super::zoom::ZOOMS;

/// A PDF's place: its top page (from 1), how far down it (0 to 1), its
/// zoom (per cent).
pub(super) type Place = (usize, f32, u32);

/// The most PDFs kept.
const MOST: usize = 200;

/// The file, in the state folder.
fn file() -> PathBuf {
    delve::state::home().join("delve/pdf-places")
}

/// A line's name (before its first tab).
fn name_of(line: &str) -> &str {
    line.split('\t').next().unwrap_or_default()
}

/// `line`'s place in a PDF of `pages` pages, each field checked.
pub(super) fn read(line: &str, pages: usize) -> Place {
    let fields: Vec<&str> = line.trim_end_matches(['\r', '\n']).split('\t').collect();
    let [_, page, frac, zoom] = fields[..] else { return (1, 0.0, 100) };
    let page = page.parse().ok().filter(|p| (1..=pages).contains(p)).unwrap_or(1);
    let frac = frac.parse::<f32>().ok().filter(|f| (0.0..=1.0).contains(f)).unwrap_or(0.0);
    let zoom = zoom.parse().ok().filter(|z| ZOOMS.contains(z)).unwrap_or(100);
    (page, frac, zoom)
}

/// The file's text with `name` at `place` first, its old line gone, and
/// the newest `MOST` kept.
pub(super) fn put(text: &str, name: &str, place: Place) -> String {
    let (page, frac, zoom) = place;
    let frac = (frac.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0;
    let mut out = format!("{name}\t{page}\t{frac}\t{zoom}\n");
    for line in text.lines().filter(|l| !l.is_empty() && name_of(l) != name).take(MOST - 1) {
        out.push_str(line);
        out.push('\n');
    }
    out
}

impl Scene {
    /// The places file is read and written: in Delve, and in a test or
    /// shot only with its own state folder (`state::set_home`).
    fn pdf_places_on(&self) -> bool {
        self.dry.is_none() || delve::state::is_overridden()
    }

    /// The file's text, read the first time: none yet is empty; any other
    /// read error is kept (`problem`), and the file is never written over.
    fn pdf_disk(&mut self) -> Option<&mut String> {
        if self.pdf_pane.disk.is_none() {
            let read = match std::fs::read_to_string(file()) {
                Ok(text) => Ok(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
                Err(e) => {
                    self.pdf_pane.problem = Some(format!("The reader's places file couldn't be read ({e}): places aren't saved this session"));
                    Err(())
                }
            };
            self.pdf_pane.disk = Some(read);
        }
        self.pdf_pane.disk.as_mut().and_then(|d| d.as_mut().ok())
    }

    /// Why the places file couldn't be read, once (`pdf_close` says it).
    pub(in crate::scene) fn pdf_places_problem(&mut self) -> Option<String> {
        self.pdf_pane.problem.take()
    }

    /// `name`'s saved line (the file read the first time).
    pub(super) fn pdf_saved_line(&mut self, name: &str) -> Option<String> {
        if !self.pdf_places_on() {
            return None;
        }
        let text = self.pdf_disk()?;
        text.lines().find(|l| name_of(l) == name).map(str::to_string)
    }

    /// The open PDF's place and zoom kept (in memory, and in the file):
    /// as the reader closes, and as Delve quits with it open.
    pub fn pdf_keep_place(&mut self) {
        let Some(pane) = self.pdf_pane.pane.as_ref().filter(|p| p.opened && p.at_w > 0.0 && !p.sizes.is_empty()) else { return };
        let (page, frac) = pane.place_at(pane.at_w, pane.at_spread);
        let (name, place) = (pane.name.clone(), (page, frac, pane.zoom));
        self.pdf_pane.places.insert(name.clone(), place);
        if !self.pdf_places_on() {
            return;
        }
        let Some(text) = self.pdf_disk() else { return };
        *text = put(text, &name, place);
        let (path, text) = (file(), text.clone());
        let wrote = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| {
            let tmp = path.with_extension("new");
            std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, &path))
        });
        // Said by `pdf_close` in place of "Reader closed" (said here, Esc's
        // line would cover it in the same key press).
        if let Err(e) = wrote {
            self.pdf_pane.problem = Some(format!("The reader's place wasn't saved: {e}"));
        }
    }
}
