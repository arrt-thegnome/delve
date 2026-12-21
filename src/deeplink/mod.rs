//! Headless inbound deep-link parser (`delve://page/<id>`, `delve://review`)
//! and `[libraries]` slug resolver (Step 8.5f).
//!
//! Strictly read/open/focus/review-tee-up only: every page ID and library slug
//! must pass safe-ID validation (`[a-z0-9_-]+`, bounded length). No URL can
//! confirm labels, write pages, spend credits, or start agent runs.

use std::path::{Path, PathBuf};

use crate::config::{self, Config};
use crate::plugin;

/// Maximum byte length of a validated page ID or library slug.
pub const MAX_ID_LEN: usize = 200;

/// Maximum number of page IDs allowed in `delve://review?pages=...` or `--review`.
pub const MAX_REVIEW_PAGES: usize = 256;

/// True when `id` is a safe identifier: non-empty ASCII `[a-z0-9_-]+`, ≤ `MAX_ID_LEN`.
pub fn valid_id(id: &str) -> bool {
    plugin::valid_id(id) && id.len() <= MAX_ID_LEN
}

/// Parses a comma-separated list of safe page IDs, rejecting empty segments,
/// invalid IDs, or lists exceeding `MAX_REVIEW_PAGES`, and deduplicating while
/// preserving first-seen order.
pub fn parse_page_list(raw: &str) -> Result<Vec<String>, String> {
    if raw.is_empty() {
        return Err("page list can't be empty".into());
    }
    if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("page list can't contain whitespace or control characters".into());
    }
    let mut out = Vec::new();
    let mut count = 0usize;
    for seg in raw.split(',') {
        count += 1;
        if count > MAX_REVIEW_PAGES {
            return Err(format!("page list has more than {MAX_REVIEW_PAGES} pages (max {MAX_REVIEW_PAGES})"));
        }
        if !valid_id(seg) {
            return Err(format!("invalid page id '{seg}' (use only a-z, 0-9, _ and -, max {MAX_ID_LEN} chars)"));
        }
        if !out.iter().any(|existing: &String| existing == seg) {
            out.push(seg.to_string());
        }
    }
    Ok(out)
}

/// Validated inbound deep-link target.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum DeepLink {
    /// Focus a single page by safe ID.
    Page {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        library: Option<String>,
    },
    /// Open the Review Queue, optionally focused on specific cited page IDs.
    Review {
        #[serde(default)]
        pages: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        library: Option<String>,
    },
}

impl DeepLink {
    /// Optional `[libraries]` slug from `?library=<slug>`.
    pub fn library(&self) -> Option<&str> {
        match self {
            DeepLink::Page { library, .. } | DeepLink::Review { library, .. } => library.as_deref(),
        }
    }

    /// Re-validates every safe-ID and count invariant (call after deserializing
    /// from untrusted IPC or external JSON).
    pub fn validate(&self) -> Result<(), String> {
        if let Some(slug) = self.library() {
            if !valid_id(slug) {
                return Err(format!("invalid library slug '{slug}' (use only a-z, 0-9, _ and -, max {MAX_ID_LEN} chars)"));
            }
        }
        match self {
            DeepLink::Page { id, .. } => {
                if !valid_id(id) {
                    return Err(format!("invalid page id '{id}' (use only a-z, 0-9, _ and -, max {MAX_ID_LEN} chars)"));
                }
            }
            DeepLink::Review { pages, .. } => {
                if pages.len() > MAX_REVIEW_PAGES {
                    return Err(format!("review page list exceeds max {MAX_REVIEW_PAGES} pages"));
                }
                for id in pages {
                    if !valid_id(id) {
                        return Err(format!("invalid page id '{id}' (use only a-z, 0-9, _ and -, max {MAX_ID_LEN} chars)"));
                    }
                }
            }
        }
        Ok(())
    }

    /// Parses an allowlisted `delve://` URL:
    /// - `delve://page/<id>[?library=<slug>]`
    /// - `delve://review[?pages=<id1,id2,...>][&library=<slug>]`
    pub fn parse_url(raw: &str) -> Result<DeepLink, String> {
        if raw.is_empty() {
            return Err("empty delve:// URL".into());
        }
        if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err("delve:// URL can't contain whitespace or control characters".into());
        }
        if raw.contains('#') {
            return Err("delve:// URL can't contain a '#' fragment".into());
        }
        let Some(rest) = raw.strip_prefix("delve://") else {
            return Err(format!("unsupported URL scheme in '{raw}' (only delve:// is allowed)"));
        };
        let (route, query_opt) = match rest.split_once('?') {
            Some((r, q)) => (r, Some(q)),
            None => (rest, None),
        };
        let mut library: Option<String> = None;
        let mut pages: Option<Vec<String>> = None;
        if let Some(query) = query_opt {
            if query.is_empty() {
                return Err("empty query string in delve:// URL".into());
            }
            for pair in query.split('&') {
                let Some((key, val)) = pair.split_once('=') else {
                    return Err(format!("malformed query parameter '{pair}' in delve:// URL"));
                };
                match key {
                    "library" => {
                        if library.is_some() {
                            return Err("duplicate 'library' query parameter in delve:// URL".into());
                        }
                        if !valid_id(val) {
                            return Err(format!("invalid library slug '{val}' (use only a-z, 0-9, _ and -, max {MAX_ID_LEN} chars)"));
                        }
                        library = Some(val.to_string());
                    }
                    "pages" => {
                        if pages.is_some() {
                            return Err("duplicate 'pages' query parameter in delve:// URL".into());
                        }
                        pages = Some(parse_page_list(val)?);
                    }
                    other => {
                        return Err(format!("unknown query parameter '{other}' in delve:// URL"));
                    }
                }
            }
        }

        if let Some(id) = route.strip_prefix("page/") {
            if id.contains('/') || !valid_id(id) {
                return Err(format!("invalid page id '{id}' in delve://page/ URL (use only a-z, 0-9, _ and -, max {MAX_ID_LEN} chars)"));
            }
            if pages.is_some() {
                return Err("'pages' query parameter is only allowed on delve://review URLs".into());
            }
            return Ok(DeepLink::Page { id: id.to_string(), library });
        }
        if route == "review" {
            return Ok(DeepLink::Review { pages: pages.unwrap_or_default(), library });
        }
        Err(format!("unsupported delve:// route '{route}' (expected 'page/<id>' or 'review')"))
    }

    /// Formats this validated `DeepLink` back into a canonical `delve://` URL.
    pub fn to_url(&self) -> String {
        match self {
            DeepLink::Page { id, library } => match library {
                Some(lib) => format!("delve://page/{id}?library={lib}"),
                None => format!("delve://page/{id}"),
            },
            DeepLink::Review { pages, library } => {
                let mut params = Vec::new();
                if !pages.is_empty() {
                    params.push(format!("pages={}", pages.join(",")));
                }
                if let Some(lib) = library {
                    params.push(format!("library={lib}"));
                }
                if params.is_empty() {
                    "delve://review".to_string()
                } else {
                    format!("delve://review?{}", params.join("&"))
                }
            }
        }
    }
}

/// Resolves the target library folder from an optional `library_slug`,
/// optional explicit `--dir`, and `config`.
///
/// Refuses conflicting `--dir` + `?library=<slug>`/`--library <slug>`.
pub fn resolve_library_dir(library_slug: Option<&str>, explicit_dir: Option<&Path>, config: &Config) -> Result<PathBuf, String> {
    resolve_library_place(library_slug, explicit_dir, config).map(|(dir, _)| dir)
}

/// As `resolve_library_dir`, and where the folder came from (9.6b: the
/// welcome screen says why it stopped there). A named library is the
/// flag's, as `--dir` is.
pub fn resolve_library_place(library_slug: Option<&str>, explicit_dir: Option<&Path>, config: &Config) -> Result<(PathBuf, config::LibraryFrom), String> {
    if library_slug.is_some() && explicit_dir.is_some() {
        return Err("cannot combine --dir with ?library= or --library; give one".into());
    }
    if let Some(slug) = library_slug {
        if !valid_id(slug) {
            return Err(format!("invalid library slug '{slug}' (use only a-z, 0-9, _ and -, max {MAX_ID_LEN} chars)"));
        }
        let dir = config.libraries.get(slug).cloned().ok_or_else(|| {
            if config.libraries.is_empty() {
                format!("unknown library '{slug}' (no [libraries] configured in config.toml)")
            } else {
                let slugs: Vec<&str> = config.libraries.keys().map(String::as_str).collect();
                format!("unknown library '{slug}' (configured [libraries]: {})", slugs.join(", "))
            }
        })?;
        return Ok((dir, config::LibraryFrom::Flag));
    }
    if let Some(dir) = explicit_dir {
        return Ok((dir.to_path_buf(), config::LibraryFrom::Flag));
    }
    Ok(config::default_library_place_with(config))
}

#[cfg(test)]
mod tests;
