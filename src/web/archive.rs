//! An archive.org item read as its full-text file. An item's own page is a
//! viewer built by scripts, so the reader finds nothing in it; most scanned
//! books carry their text as a `…_djvu.txt` file, which the item's metadata
//! names. Anything missing on the way gives None, and `web::read` reads the
//! item's own page as it reads any other.

use serde_json::Value;

use super::{extract, page_of, Kind, WebPage, MAX_BYTES};
use crate::ingest::{lookup, Fetcher};

/// What an item's full-text file is called: its name ends so.
const FULL_TEXT: &str = "_djvu.txt";

/// The item id in an `archive.org/details/ID` link, with whatever follows
/// it (a page of the viewer, a query) left out. None for any other link,
/// and for an id that isn't letters, digits, `.`, `_` and `-` (or is only
/// marks: `..` is a step up the path, not an item).
fn item(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/')?;
    if !["archive.org", "www.archive.org"].iter().any(|h| host.eq_ignore_ascii_case(h)) {
        return None;
    }
    let id = path.strip_prefix("details/")?.split(['/', '?', '#']).next()?;
    let plain = id.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) && id.bytes().any(|b| b.is_ascii_alphanumeric());
    plain.then_some(id)
}

/// Whether a file name the site gave is a full-text file's, and only a
/// name: no folder, no step up, nothing a terminal would act on.
fn full_text_name(name: &str) -> bool {
    name.ends_with(FULL_TEXT) && !name.contains(['/', '\\']) && !name.contains("..") && !name.chars().any(char::is_control)
}

/// `url` as its item's full text; None when it's no archive.org item, or
/// when there's no full text to be had (none listed, an answer that isn't
/// the text, a file over `MAX_BYTES`, a fetch that failed).
pub(super) fn full_text(url: &str, fetcher: &dyn Fetcher) -> Option<WebPage> {
    let id = item(url)?;
    let metadata: Value = serde_json::from_str(&fetcher.fetch_json(&format!("https://archive.org/metadata/{id}"), "application/json").ok()?).ok()?;
    let name = metadata["files"].as_array()?.iter().filter_map(|f| f["name"].as_str()).find(|n| full_text_name(n))?;
    let fetched = fetcher.fetch_page(&format!("https://archive.org/download/{id}/{}", lookup::encode(name))).ok()?;
    if fetched.body.len() > MAX_BYTES {
        return None;
    }
    let mut page = page_of(url, &fetched);
    if page.kind != Kind::Text || page.words == 0 {
        return None;
    }
    // (A title given more than once comes as a list: the first.)
    let title = &metadata["metadata"]["title"];
    page.title = super::printable(&extract::one_line(title.as_str().or_else(|| title[0].as_str()).unwrap_or("")));
    page.site = "archive.org".into();
    page.full_text = true;
    Some(page)
}
