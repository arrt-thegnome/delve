//! The Files pane's shot fixture (`shot --files`), moved from
//! `files_pane.rs` in 10.2b-3.

use std::time::Instant;

use super::super::Scene;

impl Scene {
    /// `shot --files open|N|last|end|marks:A,B|del:N|rename:N`: the pane
    /// open, row N chosen (the map on its page), or the last, or scrolled
    /// to the list's end with the first row still chosen; rows A, B marked;
    /// Del's ask on row N; F2's box on row N.
    pub fn shot_files(&mut self, what: &str, now: Instant) -> Result<(), String> {
        if !self.open_files(now) {
            return Err("--files: it doesn't open over a box, a model list or the menu".into());
        }
        let count = self.files_pane.as_ref().map_or(0, |p| p.rows.len());
        match what {
            "" | "open" => {}
            "last" => self.files_choose(count.saturating_sub(1), now),
            // The list's foot in view, the chosen row kept (the draw clamps).
            "end" => {
                if let Some(pane) = self.files_pane.as_mut() {
                    pane.follow = false;
                    pane.scroll = f32::MAX;
                }
            }
            // 10.2b-3: rows A, B … marked (the last chosen); Del's ask on
            // row N; F2's box open on row N.
            n if n.starts_with("marks:") => {
                for at in n["marks:".len()..].split(',') {
                    self.files_choose(at.trim().parse().map_err(|_| format!("--files: '{n}' isn't marks:A,B"))?, now);
                    self.files_toggle_mark();
                }
            }
            n if n.starts_with("del:") || n.starts_with("rename:") => {
                let (what, at) = n.split_once(':').unwrap_or_default();
                self.files_choose(at.parse().map_err(|_| format!("--files: '{n}' isn't {what}:N"))?, now);
                if what == "del" { self.files_del(now) } else { self.files_start_rename() }
            }
            n => {
                let row: usize = n.parse().map_err(|_| format!("--files: '{n}' isn't a row number, last, end, marks:A,B, del:N or rename:N"))?;
                self.files_choose(row, now);
            }
        }
        self.zoom = None;
        Ok(())
    }
}
