//! Tests' runs folders for the hunches (`src/hunches/tests.rs` and the
//! HUNCHES screen's, `src/scene/health_pane/hunches_tests.rs`): a run
//! folder with its `request.json` and `report.jsonl` lines, and the lines
//! themselves. `pub` (not `#[cfg(test)]`) because the program's tests use
//! it from outside the library's own test build, as `testdir` is.

use std::fs;
use std::path::Path;

use serde_json::json;

/// Run folder `name` under `runs`: its `request.json` (None: none written)
/// and its `report.jsonl` lines, as written (None: no file).
pub fn run(runs: &Path, name: &str, request: Option<&str>, lines: Option<&[&str]>) {
    let folder = runs.join(name);
    fs::create_dir_all(&folder).unwrap();
    if let Some(request) = request {
        fs::write(folder.join("request.json"), request).unwrap();
    }
    if let Some(lines) = lines {
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        fs::write(folder.join(crate::report::FILE), text).unwrap();
    }
}

/// An old free-text follow-up, with no page.
pub fn followup(text: &str) -> String {
    json!({ "t": "followup", "text": text }).to_string()
}

/// An old free-text follow-up on page `id`.
pub fn followup_on(text: &str, id: &str) -> String {
    json!({ "t": "followup", "text": text, "id": id }).to_string()
}

/// A sorted `refused` line, with its page and settles if any.
pub fn refused(text: &str, sort: &str, id: Option<&str>, settles: Option<&str>) -> String {
    let mut line = json!({ "t": "refused", "text": text, "sort": sort });
    if let Some(id) = id {
        line["id"] = json!(id);
    }
    if let Some(settles) = settles {
        line["settles"] = json!(settles);
    }
    line.to_string()
}

/// A run's `request.json`: its focus and when it started.
pub fn request(focus: &str, started: u64) -> String {
    json!({ "focus": focus, "started": started, "mode": "free" }).to_string()
}
