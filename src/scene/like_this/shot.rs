//! `shot --like WHAT`: LIKE THIS on the centre for a picture. It reads the
//! saved index where the state folder has one; else (the shots' frozen
//! library has none) a made-up one, from the pages' words, kept in memory
//! and never saved.
//!
//! WHAT: `open` (the keys in the list), `row:N` (the Nth row chosen),
//! `far` (the first far row chosen), `end` (the last row chosen, scrolled), `shut` (shown, the keys on the
//! map), `none` (no index), `unindexed` (the centre not in it), `stale`
//! (12 pages changed since it was built).

use super::*;
use delve::local::{self, Entry, Piece};

/// The made-up vectors' length.
const DIMS: usize = 64;
/// Pages a `stale` shot's index has out of date.
const STALE: usize = 12;

impl Scene {
    pub fn shot_like(&mut self, what: &str) -> Result<(), String> {
        self.relayout();
        let mut index = made_up(&self.graph, &self.dir);
        match what {
            "none" => self.like_pin(None),
            "unindexed" => {
                let focus = self.focus.clone();
                keep_pages(&mut index, |p| p != focus);
                self.like_pin(Some(index));
            }
            "stale" => {
                let pages: Vec<String> = index.entries.iter().map(|e| e.page.clone()).filter(|p| *p != self.focus).collect::<std::collections::BTreeSet<_>>().into_iter().take(STALE).collect();
                for e in index.entries.iter_mut().filter(|e| pages.contains(&e.page)) {
                    e.hash ^= 1;
                }
                self.like_pin(Some(index));
            }
            _ if self.like.index.is_none() => self.like_pin(Some(index)),
            _ => {}
        }
        if what != "shut" {
            self.toggle_like();
            if !self.like.open {
                return Err(format!("--like {what}: the list didn't open ({})", self.focus));
            }
        }
        match what.split_once(':') {
            Some(("row", n)) => {
                let n: usize = n.parse().map_err(|_| format!("--like row:N takes a number, not '{what}'"))?;
                if n == 0 || n > self.like.rows.len() {
                    return Err(format!("--like row:{n}: the list has {} rows", self.like.rows.len()));
                }
                self.like_choose(n as isize - 1);
            }
            None if what == "end" => self.like_choose(isize::MAX / 2),
            None if what == "far" => {
                let Some(i) = self.like.rows.iter().position(|r| r.at == Where::Far) else { return Err(format!("--like far: no far row on {}", self.focus)) };
                self.like_choose(i as isize);
            }
            None if matches!(what, "open" | "shut" | "none" | "unindexed" | "stale") => {}
            _ => return Err(format!("--like takes open, row:N, far, end, shut, none, unindexed or stale, not '{what}'")),
        }
        Ok(())
    }
}

/// Keeps the entries (and their vectors) of the pages `keep` passes.
fn keep_pages(index: &mut Index, keep: impl Fn(&str) -> bool) {
    let dims = index.dims;
    let (mut entries, mut vectors) = (Vec::new(), Vec::new());
    for (i, e) in index.entries.iter().enumerate() {
        if keep(&e.page) {
            entries.push(e.clone());
            vectors.extend_from_slice(&index.vectors[i * dims..(i + 1) * dims]);
        }
    }
    (index.entries, index.vectors) = (entries, vectors);
}

/// An index from the pages' own words: each word of four letters or more
/// counts in one of `DIMS` places, so pages sharing words score close.
fn made_up(graph: &Graph, dir: &std::path::Path) -> Index {
    let pieces: Vec<Piece> = local::pieces(graph);
    let mut vectors = Vec::with_capacity(pieces.len() * DIMS);
    for p in &pieces {
        let mut v = [0.0f32; DIMS];
        for word in p.text.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 4) {
            v[(local::text_hash(&word.to_lowercase()) % DIMS as u64) as usize] += 1.0;
        }
        let len = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
        vectors.extend(v.iter().map(|x| x / len));
    }
    let entries = pieces.iter().map(|p| Entry { page: p.page.clone(), n: p.n, heading: p.heading.clone(), hash: p.hash }).collect();
    Index { model: "made-up".into(), dims: DIMS, library: dir.display().to_string(), built_at: 0, entries, vectors }
}
