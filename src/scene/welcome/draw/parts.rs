//! The welcome screen's drawing for Try the sample and Import (step
//! 9.6c): words flowed in mixed looks, the sample's note and mini map, and
//! the rows of what Import makes and of its report.

use super::*;
use crate::theme::Theme;
use delve::import::ImportReport;
use std::sync::atomic::Ordering;

/// A row of the report (or of what Import makes): its name, its words.
pub(super) type Row = (String, Vec<Run>);

/// A flowed word: its pieces as (run, text), and the look of the space
/// before it.
type Word = (Vec<(usize, String)>, Option<Look>);

/// The running import's count: notes read, then linked, then pages written.
pub(super) fn importing_count(progress: &Progress) -> String {
    let get = |n: &std::sync::atomic::AtomicUsize| n.load(Ordering::Relaxed);
    let (pages, notes) = (get(&progress.pages), get(&progress.notes));
    if pages > 0 {
        format!("{} of {} pages written", thousands(get(&progress.written)), thousands(pages))
    } else if notes > 0 {
        format!("{} of {} notes linked", thousands(get(&progress.linked)), thousands(notes))
    } else {
        format!("{} notes read", thousands(get(&progress.read)))
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", thousands(n), if n == 1 { one } else { many })
}

/// The most characters of a name or path the report shows, so a few long
/// ones can't make it taller than a small window.
const NAME_CAP: usize = 48;

/// A link's name, cut to its first `NAME_CAP` characters and "…".
fn name_cut(name: &str) -> String {
    match name.char_indices().nth(NAME_CAP) {
        Some((end, _)) => format!("{}…", name[..end].trim_end()),
        None => name.to_string(),
    }
}

/// A path, cut to "…" and its last `NAME_CAP` characters (its file's name).
pub(super) fn path_cut(path: &str) -> String {
    let n = path.chars().count();
    match path.char_indices().nth(n.saturating_sub(NAME_CAP)) {
        Some((start, _)) if n > NAME_CAP => format!("…{}", &path[start..]),
        _ => path.to_string(),
    }
}

/// What Import makes of a folder of notes, before it runs (mock-up A's
/// `s=import`; the rules are `src/import.rs`'s).
pub(super) fn what_import_makes(lay: Lay, t: &Theme) -> Vec<Row> {
    let body = Look::read(0.92 * lay.rem);
    [("A note", "becomes a page"), ("A folder", "a page above its notes"), ("[[A link]]", "a jump to that page"), ("![[A file]]", "copied into files/"), ("tags:", "subjects"), ("Left behind", "files no note uses, other frontmatter")]
        .into_iter()
        .map(|(k, v)| (k.to_string(), vec![(v.to_string(), body, t.ink)]))
        .collect()
}

/// The import's report as rows: pages, links made, links to no note,
/// what was dropped from links, frontmatter left out, files skipped and
/// what wasn't copied. Long lists fold to their first few and "+N more".
pub(super) fn report_rows(r: &ImportReport, lay: Lay, t: &Theme) -> Vec<Row> {
    let body = Look::read(0.92 * lay.rem);
    let mono = Look::data(0.86 * lay.rem);
    let plain = |s: String| -> Run { (s, body, t.ink) };
    let code = |s: String| -> Run { (s, mono, t.ink) };
    let mut rows: Vec<Row> = Vec::new();
    let mut pages = format!("{} from {} and {}", thousands(r.pages), count(r.notes, "note", "notes"), count(r.folders, "folder", "folders"));
    if r.folder_notes > 0 {
        pages.push_str(&format!(" ({} named like {} folder: one page each)", count(r.folder_notes, "note", "notes"), if r.folder_notes == 1 { "its" } else { "their" }));
    }
    rows.push(("Pages".into(), vec![plain(pages)]));
    rows.push(("Links made".into(), vec![plain(count(r.links_made, "jump", "jumps"))]));
    if r.files_copied > 0 {
        let mut copied = format!("{} copied into files/", count(r.files_copied, "file", "files"));
        if r.embeds_plain > 0 {
            copied.push_str(&format!(" ({} written plain)", count(r.embeds_plain, "sized or part embed", "sized or part embeds")));
        }
        rows.push(("Files".into(), vec![plain(copied)]));
    }
    if !r.links_missing.is_empty() {
        const SHOWN: usize = 3;
        let mut runs = Vec::new();
        for (i, name) in r.links_missing.iter().take(SHOWN).enumerate() {
            if i > 0 {
                runs.push(plain(", ".into()));
            }
            runs.push(code(format!("[[{}]]", name_cut(name))));
        }
        let more = r.links_missing.len().saturating_sub(SHOWN);
        // The link stays in the page's text, and the new library's scan
        // (and the map's problems) names it.
        let stay = if r.links_missing.len() == 1 { "Delve lists it as a problem" } else { "Delve lists them as problems" };
        runs.push(plain(if more > 0 { format!(", +{} more · {stay}", thousands(more)) } else { format!(" · {stay}") }));
        rows.push(("Links to no note".into(), runs));
    }
    let mut dropped = Vec::new();
    for (n, one, many, example) in [(r.shown_dropped, "shown text", "shown texts", "[[Note|shown]]"), (r.headings_dropped, "heading part", "heading parts", "#Heading")] {
        if n > 0 {
            if !dropped.is_empty() {
                dropped.push(plain(", ".into()));
            }
            dropped.extend([plain(format!("{} (", count(n, one, many))), code(example.into()), plain(")".into())]);
        }
    }
    if !dropped.is_empty() {
        rows.push(("Dropped from links".into(), dropped));
    }
    if !r.keys_dropped.is_empty() {
        const SHOWN: usize = 4;
        let mut keys: Vec<(&String, &usize)> = r.keys_dropped.iter().collect();
        keys.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let mut words = keys.iter().take(SHOWN).map(|(k, n)| format!("{k} {}", thousands(**n))).collect::<Vec<_>>().join(", ");
        if keys.len() > SHOWN {
            words.push_str(&format!(", +{} more", keys.len() - SHOWN));
        }
        rows.push(("Frontmatter left out".into(), vec![plain(words)]));
    }
    let mut skipped = Vec::new();
    if r.not_markdown > 0 {
        skipped.push(plain(format!("{} no note uses", thousands(r.not_markdown))));
    }
    for (why, paths) in &r.skipped {
        if !skipped.is_empty() {
            skipped.push(plain(", ".into()));
        }
        let n = paths.len();
        let words = match why.as_str() {
            "a symlink" => count(n, "symlink", "symlinks"),
            "Logseq's own folder" => "Logseq's own folder".to_string(),
            other => format!("{} {other}", thousands(n)),
        };
        skipped.push(plain(format!("{words} (")));
        skipped.push(code(paths.first().map(|p| path_cut(p)).unwrap_or_default()));
        skipped.push(plain(if n > 1 { format!(", +{} more)", thousands(n - 1)) } else { ")".into() }));
    }
    if !skipped.is_empty() {
        rows.push(("Files skipped".into(), skipped));
    }
    let mut left = Vec::new();
    if r.embeds > 0 {
        left.push(format!("{} naming nothing (kept as text)", count(r.embeds, "embed", "embeds")));
    }
    if r.hidden_folders > 0 {
        left.push(count(r.hidden_folders, "hidden folder", "hidden folders"));
    }
    if !left.is_empty() {
        rows.push(("Not copied".into(), vec![plain(left.join(", "))]));
    }
    rows
}

impl Scene {
    /// Runs of words flowed into lines `w` wide at (x, y), each line as
    /// tall as `base`'s: lines break at spaces only, so words of two runs
    /// with no space between ("(#Heading)") stay on one line, and a word
    /// too long for a line (a path) breaks inside. Each run's words on one
    /// line are drawn as one piece of text. The height.
    pub(in super::super) fn wel_flow(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, runs: &[Run], x: f32, y: f32, w: f32, base: Look) -> f32 {
        let lh = self.wel_lh(base);
        // The words between spaces, each its runs' pieces: [(run, piece)],
        // and the look of the space before it (the text it follows).
        let mut words: Vec<Word> = Vec::new();
        let mut space: Option<Look> = None;
        for (i, (text, look, _)) in runs.iter().enumerate() {
            for (j, piece) in text.split(' ').enumerate() {
                if j > 0 {
                    space = Some(*look);
                }
                if piece.is_empty() {
                    continue;
                }
                match words.last_mut() {
                    Some(word) if space.is_none() => word.0.push((i, piece.to_string())),
                    _ => words.push((vec![(i, piece.to_string())], space.take())),
                }
            }
        }
        // Laid out into pieces: (run, words, x, line).
        let mut pieces: Vec<(usize, String, f32, usize)> = Vec::new();
        let (mut cx, mut line) = (0.0f32, 0usize);
        for (word, space) in words {
            let mut gap = match space {
                Some(look) if cx > 0.0 => self.wel_width(" ", look),
                _ => 0.0,
            };
            let ww: f32 = word.iter().map(|(run, piece)| self.wel_width(piece, runs[*run].1)).sum();
            if cx > 0.0 && cx + gap + ww > w {
                (cx, line, gap) = (0.0, line + 1, 0.0);
            }
            for (n, (run, piece)) in word.into_iter().enumerate() {
                let look = runs[run].1;
                let pw = self.wel_width(&piece, look);
                // Only a word too long for a whole line breaks inside.
                let room = w - cx - if n == 0 { gap } else { 0.0 };
                let parts = if pw > room { self.wel_wrap(&piece, look, room.max(1.0), w) } else { vec![piece] };
                let last = parts.len() - 1;
                for (k, part) in parts.into_iter().enumerate() {
                    let before = if n == 0 && k == 0 { gap } else { 0.0 };
                    match pieces.last_mut() {
                        Some(p) if k == 0 && p.0 == run && p.3 == line && cx > 0.0 => {
                            if before > 0.0 {
                                p.1.push(' ');
                            }
                            p.1.push_str(&part);
                        }
                        _ => pieces.push((run, part.clone(), cx + before, line)),
                    }
                    cx += before + self.wel_width(&part, look);
                    if k < last {
                        (cx, line) = (0.0, line + 1);
                    }
                }
            }
        }
        for (run, words, px, line) in &pieces {
            let (_, look, rgb) = runs[*run];
            let shown = self.text(gpu, words, look);
            self.put(quads, &shown, x + px, y + *line as f32 * lh + ((lh - shown.h) / 2.0).round(), rgb, 1.0);
        }
        (line + 1) as f32 * lh
    }

    /// Rows of a name (dim) and its words: in two columns, or, in a narrow
    /// box, the name leading its words on one flowed line. The height.
    pub(super) fn wel_rows(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, rows: &[Row], lay: Lay, at: Rect) -> f32 {
        let t = self.theme.clone();
        let body = Look::read(0.92 * lay.rem);
        let key_w = lay.r(11.0);
        let stacked = lay.narrow || at.w < lay.r(28.0);
        let mut y = at.y;
        for (i, (key, runs)) in rows.iter().enumerate() {
            if i > 0 {
                y += lay.r(0.25);
            }
            if stacked {
                let mut all = vec![(format!("{key} "), body, t.dim)];
                all.extend(runs.iter().cloned());
                y += self.wel_flow(gpu, quads, &all, at.x, y, at.w, body);
            } else {
                self.wel_line(gpu, quads, key, body, at.x, y, t.dim);
                y += self.wel_flow(gpu, quads, runs, at.x + key_w, y, at.w - key_w, body);
            }
        }
        y - at.y
    }
}
