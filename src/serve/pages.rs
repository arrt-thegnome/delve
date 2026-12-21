//! Built-in phone pages (compiled in from `crates/delve-web/static/`) and
//! optional custom `--ui-dir` static file serving with canonicalization and
//! path-traversal defense.

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::serve::decode_path;
use crate::serve::save::COULDNT_SAVE;

pub const FIND: &str = include_str!("../../crates/delve-web/static/find.html");
pub const READ: &str = include_str!("../../crates/delve-web/static/read.html");
pub const CAPTURE: &str = include_str!("../../crates/delve-web/static/capture.html");
pub const REVIEW: &str = include_str!("../../crates/delve-web/static/review.html");
const MESSAGE: &str = include_str!("../../crates/delve-web/static/message.html");
pub const STYLE: &str = include_str!("../../crates/delve-web/static/style.css");
pub const APP_JS: &str = include_str!("../../crates/delve-web/static/app.js");
pub const FIND_JS: &str = include_str!("../../crates/delve-web/static/find.js");
pub const READ_JS: &str = include_str!("../../crates/delve-web/static/read.js");
pub const CAPTURE_JS: &str = include_str!("../../crates/delve-web/static/capture.js");
pub const REVIEW_JS: &str = include_str!("../../crates/delve-web/static/review.js");
// The installable app (open without a session, like the style).
pub const MANIFEST: &str = include_str!("../../crates/delve-web/static/manifest.webmanifest");
pub const SW_JS: &str = include_str!("../../crates/delve-web/static/sw.js");
pub const OFFLINE: &str = include_str!("../../crates/delve-web/static/offline.html");
pub const ICON_192: &[u8] = include_bytes!("../../crates/delve-web/static/icon-192.png");
pub const ICON_512: &[u8] = include_bytes!("../../crates/delve-web/static/icon-512.png");
pub const ICON_MASKABLE: &[u8] = include_bytes!("../../crates/delve-web/static/icon-maskable.png");

/// Text made safe to put in HTML.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// The message page with its title and (already escaped) body.
fn message(title: &str, body: &str) -> String {
    MESSAGE.replace("{{title}}", &escape(title)).replace("{{body}}", body)
}

pub fn not_paired() -> String {
    message(
        "Not paired",
        "<h1>Not paired</h1>\
         <p>This phone isn't paired with Delve.</p>\
         <p>On the server, run <code>delve-web pair</code> and open the link it prints on this phone. Each link works once.</p>",
    )
}

pub fn paired() -> String {
    message("Paired", "<h1>Paired</h1><p>This phone can open Delve now.</p><p><a class=\"button primary\" href=\"/\">Open Delve</a></p>")
}

pub fn problem(why: &str) -> String {
    message("Not found", &format!("<h1>Not here</h1><p>{}.</p><p><a class=\"button\" href=\"/\">Find a page</a></p>", escape(why)))
}

/// The "couldn't save, kept your draft" page for a kept draft.
pub fn draft(draft: &Value) -> String {
    let text = |key: &str| draft[key].as_str().unwrap_or("").to_string();
    let action = text("action");
    let title = text("title");
    let tapped = match action.as_str() {
        "keep" => format!("Keep “{title}”"),
        "put-back" => format!("Put back “{title}”"),
        "confirm" => format!("Confirm the agent's label on “{title}”"),
        _ => String::new(),
    };
    let mut body = format!("<h1 class=\"alarm sentence\">{COULDNT_SAVE}</h1><p><strong>Why:</strong> {}</p>", escape(&text("why")));
    if action == "capture" {
        body.push_str(&format!("<h2>Your draft</h2><pre class=\"draft\">{}</pre>", escape(&text("text"))));
        body.push_str("<p>It's kept on the server, and it's still in the capture box on this phone.</p>");
    } else {
        body.push_str(&format!("<h2>What you tapped</h2><p class=\"draft\">{}</p><p>It's kept on the server. Nothing changed in the library.</p>", escape(&tapped)));
    }
    if text("stage") == "commit" {
        body.push_str("<p>Git on the server couldn't commit it, so nothing reached the library. Check the clone there (docs/reference/explainers-and-phone.md: its git name and email), then try again.</p>");
    } else {
        body.push_str("<p>The library on the server and the desktop's are out of step. Once the desktop has pulled and pushed, try again.</p>");
    }
    body.push_str("<p class=\"actions\"><a class=\"button primary\" href=\"/capture\">Back to capture</a><a class=\"button\" href=\"/review\">Review</a></p>");
    message("Couldn't save", &body)
}

/// Result of looking up a static asset under `--ui-dir`.
pub(crate) enum UiFile {
    Found { content_type: &'static str, body: Vec<u8> },
    Forbidden,
    NotFound,
}

/// Serves a static file from canonicalized `root` for request `raw_path`.
/// Rejects any traversal (`..`, backslashes, NUL bytes, or symlinks escaping `root`).
pub(crate) fn serve_ui_file(root: &Path, raw_path: &str) -> UiFile {
    let decoded = decode_path(raw_path);
    if decoded.contains('\0') || decoded.contains('\\') {
        return UiFile::Forbidden;
    }
    let rel = decoded.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    for segment in rel.split('/') {
        if segment == ".." {
            return UiFile::Forbidden;
        }
    }
    let candidate = root.join(rel);
    let Ok(canonical) = fs::canonicalize(&candidate) else {
        return UiFile::NotFound;
    };
    if !canonical.starts_with(root) {
        return UiFile::Forbidden;
    }
    let file_path = if canonical.is_dir() {
        let index = canonical.join("index.html");
        let Ok(canon_index) = fs::canonicalize(&index) else {
            return UiFile::NotFound;
        };
        if !canon_index.starts_with(root) {
            return UiFile::Forbidden;
        }
        canon_index
    } else {
        canonical
    };
    let Ok(body) = fs::read(&file_path) else {
        return UiFile::NotFound;
    };
    UiFile::Found { content_type: mime_for(&file_path), body }
}

pub(crate) fn mime_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "webmanifest" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
