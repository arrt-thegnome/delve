//! Capture: one text box becomes a new page under a parent, or under the
//! phone's Inbox page (`phone-inbox`, made on first use as the user's page).
//! A pasted link becomes a `work` with that `link:`; other text a plain page
//! (no `kind:` line; the user picks hunch, step 7.7a), or a question when the
//! user says so. A title already elsewhere is offered to be
//! linked here instead, as the window's add box does (`Library::likely_same`).
//! Everything goes through the library's writes, as one change.

use crate::graph::What;
use crate::serve::save::Wrote;
use crate::write::Change;
use crate::Library;

/// The phone's Inbox page: its id and the title that makes that id.
pub const INBOX: &str = "phone-inbox";
pub const INBOX_TITLE: &str = "Phone inbox";

/// A title longer than this is cut at a word, and the whole text kept as
/// the page's note.
pub(crate) const TITLE_MAX: usize = 100;

/// What the capture box sent.
#[derive(Debug, Default)]
pub struct Capture {
    pub text: String,
    /// The parent's id; None (or empty) for the Inbox.
    pub parent: Option<String>,
    pub question: bool,
    pub choice: Choice,
}

/// What to do about a title that's already elsewhere.
#[derive(Debug, Default, PartialEq)]
pub enum Choice {
    /// Not asked yet: offer the existing page if there is one.
    #[default]
    Ask,
    /// Link it here: the existing page `id` goes under the parent.
    Link(String),
    /// New page anyway.
    New,
}

impl Capture {
    pub fn from_json(body: &serde_json::Value) -> Capture {
        let text = |key: &str| body[key].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let choice = match body["choice"].as_str() {
            Some("link") => Choice::Link(text("existing").unwrap_or_default()),
            Some("new") => Choice::New,
            _ => Choice::Ask,
        };
        Capture { text: body["text"].as_str().unwrap_or("").to_string(), parent: text("parent"), question: body["question"].as_bool().unwrap_or(false), choice }
    }
}

/// The text is one link and nothing else.
pub fn link_in(text: &str) -> Option<&str> {
    let text = text.trim();
    let one_word = !text.contains(char::is_whitespace);
    let web = text.starts_with("https://") || text.starts_with("http://");
    (one_word && web && text.len() > "https://".len()).then_some(text)
}

/// A link to an X post, cleaned: `x.com` for twitter.com too, and no query
/// or fragment (X's Share adds tracking, `?a=…&s=09`). With the post's
/// title: "X post by @HANDLE (…LAST7)", the digits keeping two posts by one
/// author apart; "X post (…LAST7)" for an `/i/status/` link, which names no
/// author. None for any other link, which is kept exactly as it came.
pub fn x_post(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").or_else(|| host.strip_prefix("mobile.")).unwrap_or(&host);
    if host != "x.com" && host != "twitter.com" {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or("");
    let parts: Vec<&str> = path.split('/').collect();
    // `/i/status/ID` and `/i/web/status/ID` name no author: X sends the
    // reader on to the real one, so the page says only "X post".
    let (handle, id) = match parts.as_slice() {
        ["i", "status", id, ..] | ["i", "web", "status", id, ..] => (None, *id),
        [handle, "status", id, ..] => (Some(*handle), *id),
        _ => return None,
    };
    let handle_ok = handle.is_none_or(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    if !handle_ok || id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let tail: String = id.chars().rev().take(7).collect::<Vec<_>>().into_iter().rev().collect();
    Some(match handle {
        Some(handle) => (format!("https://x.com/{handle}/status/{id}"), format!("X post by @{handle} (…{tail})")),
        None => (format!("https://x.com/i/status/{id}"), format!("X post (…{tail})")),
    })
}

/// The page's title (its first line, cut at a word when long) and the note
/// to keep with it (the whole text, when the title doesn't hold all of it).
pub fn title_and_note(text: &str) -> (String, Option<String>) {
    let text = text.trim();
    let first = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let first = first.split_whitespace().collect::<Vec<_>>().join(" ");
    if first.chars().count() <= TITLE_MAX {
        // The rest of the lines, after the title's.
        let rest = text.split_once('\n').map(|(_, rest)| rest.trim()).unwrap_or("");
        return (first, (!rest.is_empty()).then(|| rest.to_string()));
    }
    // Cut at a word: the note keeps the whole text.
    let cut: String = first.chars().take(TITLE_MAX).collect();
    let at = cut.rfind(' ').unwrap_or(cut.len());
    (format!("{}…", cut[..at].trim_end()), Some(text.to_string()))
}

/// Writes the capture, or offers the page that's there already.
pub fn capture(library: &mut Library, capture: &Capture) -> Result<Wrote, String> {
    let text = capture.text.trim();
    if text.is_empty() {
        return Err("a thought needs a name".into());
    }
    let post = link_in(text).and_then(x_post);
    let link = match &post {
        Some((url, _)) => Some(url.as_str()),
        None => link_in(text),
    };
    let (title, note) = match (&post, link) {
        (Some((_, title)), _) => (title.clone(), None),
        (None, Some(url)) => (url.to_string(), None),
        (None, None) => title_and_note(text),
    };
    let parent = capture.parent.clone().unwrap_or_else(|| INBOX.to_string());
    if capture.parent.is_some() && library.page(&parent).is_none() {
        return Err(format!("there's no thought '{parent}'"));
    }
    if capture.choice == Choice::Ask {
        if let Some(same) = library.likely_same(&parent, &title) {
            return Ok(Wrote::Exists { id: same.id, title: same.title });
        }
    }
    let mut done: Vec<Change> = Vec::new();
    let result = steps(library, capture, &parent, &title, note.as_deref(), link, &mut done);
    match result {
        Ok((id, what)) => Ok(Wrote::Done { change: Change::joined(done, what), id: Some(id) }),
        Err(why) => {
            // Take back what was written so far, last first.
            for change in done.iter().rev() {
                let _ = change.undo();
            }
            library.reload();
            Err(why)
        }
    }
}

/// The writes, in order; each one done goes in `done`. Returns the page's
/// id and the sentence for the commit.
fn steps(library: &mut Library, capture: &Capture, parent: &str, title: &str, note: Option<&str>, link: Option<&str>, done: &mut Vec<Change>) -> Result<(String, String), String> {
    if parent == INBOX && library.page(INBOX).is_none() {
        let inbox_parent = library.graph().top_ids().into_iter().next().unwrap_or_else(|| library.graph().home_id().to_string());
        let (id, change) = library.add_under(&inbox_parent, INBOX_TITLE)?;
        done.push(change);
        if id != INBOX {
            return Err(format!("couldn't make the Inbox page ({id} was made instead)"));
        }
    }
    if let Choice::Link(existing) = &capture.choice {
        if library.page(existing).is_none() {
            return Err(format!("there's no thought '{existing}'"));
        }
        let change = library.link_under(parent, existing)?;
        let what = change.what.clone();
        done.push(change);
        return Ok((existing.clone(), what));
    }
    let (id, added) = library.add_under(parent, title)?;
    let what = added.what.clone();
    done.push(added);
    // Plain text makes a plain page (step 7.7a): `add_under` already made
    // one, and the user picks hunch in Properties if it is one.
    let kind = match (link, capture.question) {
        (Some(_), _) => Some(What::Work),
        (None, true) => Some(What::Question),
        (None, false) => None,
    };
    if let Some(kind) = kind {
        done.push(library.set_kind(&id, kind)?);
    }
    if let Some(url) = link {
        done.push(library.set_work_link(&id, url)?);
    }
    if let Some(note) = note {
        done.push(library.set_note(&id, &format!("{}\n", note.trim_end()))?);
    }
    Ok((id, what))
}
