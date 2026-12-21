//! `delve explainer new NAME --parent PAGE`: a new piece, ready to write.
//!
//! It makes the piece's folder (`<library>/explainers/NAME/`, or `explainers_dir/NAME`
//! from `config.toml`, or `--music DIR/NAME`) with a starter cue sheet and
//! optional avatar image, and the library's video page (`kind: work`,
//! `format: video`, `piece:`, `stage: draft`, `sheet:`, a child of PAGE),
//! through Delve's own write paths (as `delve add` writes), so the page is
//! marked `from: agent` and names PAGE in its own `parents:`; PAGE's file
//! isn't touched. Nothing else is written.
//!
//! The starter sheet takes the shot list's shots (`NAME/shot-list.md`, the
//! skill's step 2, if it's there) as placeholders: one caption shot and one
//! step each, at the shot list's times, resting on the first library page
//! the row names (else its own id), then the end card. Placeholder shots are
//! called `todo-s1`, `todo-s2`…, and `delve explainer check` names every
//! step still in one, so a starter never passes as a piece. It loads and renders as it is, so
//! stills come out from the first minute; every placeholder is labelled on
//! screen as one.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::sheet::Sheet;
// The name rule and the placeholder's prefix are the kit's (`parse` and
// `check` use them too); this file stays in the program because it writes
// library pages (refactor 2a).
use super::{check_name, PLACEHOLDER};
use crate::graph;
use crate::write::{self, Change, Role};

/// The one file a piece's folder may already hold: its shot list.
pub const SHOT_LIST: &str = "shot-list.md";

#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub name: String,
    pub parent: String,
    /// The library (`--dir`, else `DELVE_DIR` / `config.toml` / default).
    pub library: PathBuf,
    /// The folder explainer pieces live in (`--music`, else `config.toml` / `<library>/explainers`).
    pub music: PathBuf,
    /// Optional author/channel credit (`--by`, else `config.toml` `explainer_author`).
    pub by: Option<String>,
    /// Optional avatar PNG to copy into the piece folder (`--avatar`, else `config.toml` `explainer_avatar`).
    pub avatar: Option<PathBuf>,
}

/// What `new` made.
#[derive(Debug)]
pub struct Made {
    pub folder: PathBuf,
    pub sheet: PathBuf,
    pub avatar: Option<PathBuf>,
    pub page: PathBuf,
    pub page_id: String,
    pub shots: usize,
    pub from_shot_list: bool,
}

/// A row of the shot list: `| S3 | 11–17 s | "words" | … | `page-id` | … |`.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub shot: String,
    pub start: Option<f64>,
    pub text: String,
    pub page: Option<String>,
}

fn is_page_id(s: &str) -> bool {
    s.contains('-') && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !s.starts_with('-') && !s.ends_with('-')
}

/// The leading number of "11–17 s" or "0-5 s".
fn time_cell(cell: &str) -> Option<f64> {
    let digits: String = cell.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let rest = cell[digits.len()..].trim_start();
    if digits.is_empty() || !(rest.starts_with('–') || rest.starts_with('-')) {
        return None;
    }
    digits.parse().ok()
}

/// The on-screen words of a cell: its first quoted line if it has one,
/// else the cell, without markdown marks; at most about 90 characters.
fn words(cell: &str) -> String {
    let plain: String = cell.replace("**", "").replace(['*', '`'], "");
    let quoted = plain.split_once('"').and_then(|(_, rest)| rest.split_once('"')).map(|(q, _)| q.trim().to_string());
    let text = quoted.filter(|q| !q.is_empty()).unwrap_or_else(|| plain.trim().to_string());
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= 90 {
        return text;
    }
    let cut: String = text.chars().take(90).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a))
}

/// The shots of a shot list: every table row whose first cell is S1, S2…
pub fn shot_rows(md: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    for line in md.lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        let first = cells.first().map(|c| c.replace('*', "")).unwrap_or_default();
        let is_shot = first.len() > 1 && first.starts_with('S') && first[1..].chars().all(|c| c.is_ascii_digit());
        if !is_shot || rows.iter().any(|r: &Row| r.shot == first) {
            continue;
        }
        let time_at = cells.iter().position(|c| time_cell(c).is_some());
        let start = time_at.and_then(|i| time_cell(cells[i]));
        let text_at = time_at.map_or(1, |i| i + 1);
        let text = cells.get(text_at).map(|c| words(c)).unwrap_or_default();
        // The first backticked page id; a pattern's name (`map-fit`) isn't one.
        let page = cells.iter().flat_map(|c| c.split('`').skip(1).step_by(2)).find(|s| is_page_id(s) && !super::patterns::NAMES.contains(s)).map(str::to_string);
        rows.push(Row { shot: first, start, text, page });
    }
    rows
}

/// The piece's title from the shot list's first heading ("# Explainer:
/// consilience, when a shape… (shot list, …)"), else from its name.
fn title(md: Option<&str>, name: &str, slug: &str) -> String {
    let heading = md.and_then(|m| m.lines().find_map(|l| l.strip_prefix("# "))).map(|h| {
        let h = h.split(" (").next().unwrap_or(h).trim();
        let h = h.strip_prefix("Explainer:").or_else(|| h.strip_prefix(&format!("{name}:"))).unwrap_or(h).trim();
        h.to_string()
    });
    match heading.filter(|h| !h.is_empty()) {
        Some(h) => h,
        None => {
            let words = slug.replace('-', " ");
            let mut c = words.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or(words)
        }
    }
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// The starter cue sheet, as JSON: the shot list's shots as placeholders,
/// then the end card (with optional avatar and author credit).
pub fn starter(name: &str, title: &str, rows: &[Row], end_page: &str, by: Option<&str>, has_avatar: bool) -> Value {
    // The last row is the end card when the shot list says so.
    let is_end = |r: &Row| r.text.contains("Sources in the description");
    let (body, end_row) = match rows.split_last() {
        Some((last, rest)) if is_end(last) => (rest, Some(last)),
        _ => (rows, None),
    };
    let mut shots = Vec::new();
    let mut steps = Vec::new();
    let mut t = 0.0_f64;
    for (i, row) in body.iter().enumerate() {
        if let Some(s) = row.start.filter(|s| *s >= t) {
            t = s;
        }
        // `todo-` marks a placeholder: `delve explainer check` refuses it.
        let id = format!("{PLACEHOLDER}{}", row.shot.to_lowercase());
        let text = if row.text.is_empty() { format!("{} from the shot list", row.shot) } else { row.text.clone() };
        let page = row.page.clone().unwrap_or_else(|| id.clone());
        shots.push(json!({
            "id": id,
            "_": format!("Placeholder for {}: pick a pattern (docs/explainer-cues.md) and write its cues, settings and every on-screen line from the shot list.", row.shot),
            "pattern": "terms",
            "cues": { "start": { "at": r2(t) }, "caption": { "at": r2(t + 0.3) }, "label": { "at": r2(t + 0.6) } },
            "settings": { "y": 600, "step": 100, "size": 58, "terms": [] },
            "text": [
                { "cue": "caption", "text": text, "size": 58, "y": 180 },
                { "cue": "label", "text": format!("{} placeholder", row.shot), "size": 34, "face": "mono-medium", "color": "coral", "y": 1300, "rise": 0, "wrap": false }
            ]
        }));
        steps.push(json!({
            "id": id, "shot": id, "start": { "at": r2(t) }, "settle": { "at": r2(t + 1.05) },
            "cues": [format!("{id}.start"), format!("{id}.caption"), format!("{id}.label")],
            "page": page, "source": "", "sounds": []
        }));
        let next = body.get(i + 1).and_then(|r| r.start).filter(|s| *s > t + 1.5);
        t = next.unwrap_or(t + 5.0);
    }
    if let Some(s) = end_row.and_then(|r| r.start).filter(|s| *s >= t) {
        t = s;
    }
    let end_page = end_row.and_then(|r| r.page.clone()).unwrap_or_else(|| end_page.to_string());
    let by = by.map(str::trim).filter(|s| !s.is_empty());
    let (end_settings, caption_y, assets) = match (has_avatar, by) {
        (true, Some(author)) => (json!({ "image": "avatar", "size": 340, "y": 620, "name": author.to_uppercase(), "name_y": 1020 }), 1120, json!({ "avatar": "avatar.png" })),
        (true, None) => (json!({ "image": "avatar", "size": 340, "y": 620 }), 1060, json!({ "avatar": "avatar.png" })),
        (false, Some(author)) => (json!({ "name": author.to_uppercase(), "name_y": 940 }), 1040, json!({})),
        (false, None) => (json!({}), 960, json!({})),
    };
    shots.push(json!({
        "id": "end",
        "pattern": "end-card",
        "cues": { "start": { "at": r2(t) }, "c": { "at": r2(t + 0.3) }, "fade": { "at": r2(t + 2.3) } },
        "settings": end_settings,
        "text": [ { "cue": "c", "text": "Sources in the description.", "size": 40, "face": "mono", "color": "ash", "y": caption_y } ]
    }));
    steps.push(json!({
        "id": "end", "shot": "end", "start": { "at": r2(t) }, "settle": { "at": r2(t + 0.8) },
        "cues": ["end.start", "end.c", "end.fade"],
        "page": end_page, "source": "",
        "sounds": [ { "cue": "end.c", "voice": "chime", "freq": 880, "for": 2.2, "gain": 0.1 } ]
    }));
    json!({
        "format": super::sheet::FORMAT,
        "version": 1,
        "_": format!("{name}: a starter made by `delve explainer new`. Every shot but the end card is a placeholder: write it from the shot list, then `delve explainer check` this file. The format: docs/explainer-cues.md. Times are only ever `at`; `for` and `after` are durations."),
        "title": title,
        "frame": { "width": 1080, "height": 1920 },
        "palette": { "ink": "#08090f", "ink2": "#12141c", "bone": "#eee9df", "ash": "#9c978f", "graphite": "#5e5b57", "coral": "#f87765" },
        "background": "ink",
        "layout": { "margin": 90, "text_width": 860, "foot_y": 1430, "small": 34 },
        "post": { "vignette": 0.3, "shoulder": true, "bloom": 0.55 },
        "crossfade": { "for": 0.4 },
        "end": { "at": r2(t + 3.0) },
        "assets": assets,
        "margin": { "for": 0.15 },
        "strict_lengths": true,
        "shots": shots,
        "steps": steps
    })
}

/// What's in a folder, by name (sorted), or None if it isn't there.
fn entries(dir: &Path) -> Result<Option<Vec<String>>, String> {
    match fs::read_dir(dir) {
        Ok(list) => {
            let mut names: Vec<String> = list.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            Ok(Some(names))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("can't read {}: {e}", dir.display())),
    }
}

/// Makes the piece: refused, before anything is written, when the folder
/// is already a piece (anything in it but the shot list), the video page
/// is there, or the parent isn't.
pub fn new(ask: &Ask) -> Result<Made, String> {
    let slug = check_name(&ask.name)?;
    let folder = ask.music.join(&ask.name);
    let had_folder = match entries(&folder)? {
        Some(names) => {
            let others: Vec<&String> = names.iter().filter(|n| n.as_str() != SHOT_LIST).collect();
            if !others.is_empty() {
                let list = others.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ");
                return Err(format!("{} is already there and holds {list}: a new piece starts in a new folder (only its {SHOT_LIST} may be there first)", folder.display()));
            }
            true
        }
        None => false,
    };
    if !graph::is_library(&ask.library) {
        return Err(format!("{} isn't a library (no pages/ folder); give one with --dir", ask.library.display()));
    }
    let g = graph::load(&ask.library);
    let parent = g.get(&ask.parent).ok_or_else(|| format!("there's no page \"{}\" in {} to hang the video page under (--parent takes a page id)", ask.parent, ask.library.display()))?;
    let parent_title = parent.title.clone();
    let page_title = format!("Video: {}", ask.name);
    let page_id = format!("video-{}", ask.name);
    let page_file = graph::pages_dir(&ask.library).join(format!("{page_id}.md"));
    if g.get(&page_id).is_some() || page_file.exists() || g.thoughts.values().any(|t| t.title == page_title) {
        return Err(format!("the video page \"{page_title}\" is already in the library ({}): one page per piece", page_file.display()));
    }

    let md = match fs::read_to_string(folder.join(SHOT_LIST)) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("can't read {}: {e}", folder.join(SHOT_LIST).display())),
    };
    let mut rows = md.as_deref().map(shot_rows).unwrap_or_default();
    let from_shot_list = !rows.is_empty();
    if rows.is_empty() {
        rows.push(Row { shot: "S1".into(), start: Some(0.0), text: String::new(), page: None });
    }
    let avatar_bytes = match &ask.avatar {
        Some(src) => Some(fs::read(src).map_err(|e| format!("can't read avatar {}: {e}", src.display()))?),
        None => None,
    };
    let title = title(md.as_deref(), &ask.name, slug);
    let sheet_name = format!("{slug}.json");
    let text = serde_json::to_string_pretty(&starter(&ask.name, &title, &rows, &ask.parent, ask.by.as_deref(), avatar_bytes.is_some())).map_err(|e| e.to_string())? + "\n";

    // The piece folder: optional avatar first (the sheet loads it), then the
    // sheet, checked as it will be read.
    if !had_folder {
        fs::create_dir_all(&folder).map_err(|e| format!("can't make {}: {e}", folder.display()))?;
    }
    let sheet = folder.join(&sheet_name);
    let avatar = avatar_bytes.as_ref().map(|_| folder.join("avatar.png"));
    let undo_music = || {
        let _ = fs::remove_file(&sheet);
        if let Some(a) = &avatar {
            let _ = fs::remove_file(a);
        }
        if !had_folder {
            let _ = fs::remove_dir(&folder);
        }
    };
    let wrote = (|| -> Result<(), std::io::Error> {
        if let (Some(dest), Some(bytes)) = (&avatar, &avatar_bytes) {
            fs::write(dest, bytes)?;
        }
        fs::write(&sheet, &text)
    })()
    .map_err(|e| format!("can't write into {}: {e}", folder.display()));
    if let Err(e) = wrote.and_then(|_| Sheet::load(&sheet).map(|_| ())) {
        undo_music();
        return Err(e);
    }

    // The library page, through Delve's write paths, as one change.
    let page = page_changes(ask, &page_title, &sheet_name, &parent_title, &folder);
    let (id, change) = match page {
        Ok(done) => done,
        Err(e) => {
            undo_music();
            return Err(e);
        }
    };
    let page_path = change.paths().into_iter().find(|p| p.extension().is_some_and(|e| e == "md") && p.file_stem().is_some_and(|s| s.to_string_lossy() == id)).unwrap_or(page_file);
    Ok(Made { folder, sheet, avatar, page: page_path, page_id: id, shots: rows.len(), from_shot_list })
}

/// add, kind work, the work's fields, the body: undone together if one fails.
fn page_changes(ask: &Ask, page_title: &str, sheet_name: &str, parent_title: &str, folder: &Path) -> Result<(String, Change), String> {
    write::for_review();
    let dir = &ask.library;
    let (id, added) = write::add(dir, &graph::load(dir), page_title, Some((ask.parent.as_str(), Role::Child)), true)?;
    let mut done = vec![added];
    let by = ask.by.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let credit = match by {
        Some(author) => format!(" ({author})"),
        None => String::new(),
    };
    let body = format!(
        "The explainer {name}{credit}, under \"{parent_title}\". Its cue sheet is `{sheet_name}` in `{}`: Enter plays it in Delve, in the notes' place; X exports it as a vertical video.\n\nMade by `delve explainer new` as a starter: every shot but the end card is a placeholder until the sheet is written from the shot list.\n",
        folder.display(),
        name = ask.name
    );
    let rest = (|| -> Result<(), String> {
        done.push(write::set_what(&graph::load(dir), &id, graph::What::Work)?);
        let mut fields = vec![("format", "video"), ("piece", ask.name.as_str()), ("stage", "draft")];
        if let Some(author) = by {
            fields.push(("by", author));
        }
        fields.push(("sheet", sheet_name));
        done.push(write::set_work(&graph::load(dir), &id, &fields)?);
        done.push(write::set_body(&graph::load(dir), &id, &body)?);
        Ok(())
    })();
    if let Err(e) = rest {
        let mut said = e;
        for change in done.iter().rev() {
            if let Err(u) = change.undo() {
                said.push_str(&format!("; and undoing \"{}\" failed: {u} (the page may be half made: check {})", change.what, dir.display()));
            }
        }
        return Err(said);
    }
    let what = format!("Added the video page \"{page_title}\" as a child of \"{parent_title}\"");
    Ok((id, Change::joined(done, what)))
}

/// `delve explainer sheet PAGE FILE`: points a video page at its cue sheet
/// (a file name in the piece's explainer folder, `~/…`, or an absolute path),
/// once the sheet loads from there.
pub fn point(library: &Path, page: &str, sheet: &str, home: &Path, explainers_dir: &Path) -> Result<String, String> {
    let g = graph::load(library);
    let thought = g.get(page).ok_or_else(|| format!("there's no page \"{page}\" in {}", library.display()))?;
    let work = thought.work.clone().filter(|w| w.format.eq_ignore_ascii_case("video")).ok_or_else(|| format!("\"{}\" isn't a video page (kind: work, format: video)", thought.title))?;
    let to = graph::Work { sheet: sheet.trim().to_string(), ..work };
    let path = to.sheet_path(home, explainers_dir).ok_or("which sheet? give its file name")?;
    let loaded = Sheet::load(&path)?;
    write::for_review();
    let change = write::set_work(&g, page, &[("sheet", sheet)])?;
    Ok(format!("{} (reads {}: \"{}\", {} steps)", change.what, path.display(), loaded.title, loaded.steps.len()))
}
