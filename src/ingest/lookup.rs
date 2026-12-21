//! The live lookups: a DOI at doi.org (CSL-JSON) and an ISBN at Open
//! Library, through `Fetcher`. `CurlFetcher` is the one place Delve's
//! ingest, and `delve web` (`fetch_page`), run the system `curl`. Both
//! lookups refuse, before any network call, when LOCAL is on (the
//! setting, or `DELVE_LOCAL`); `web::read` does the same.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

use super::{year_in, Fetcher, IngestOptions, SourceRecord};

/// The most a lookup reads: 2 MiB.
const MAX_BYTES: usize = 2 * 1024 * 1024;

/// CSL-JSON, as doi.org's content negotiation gives it.
pub const CSL_JSON: &str = "application/vnd.citationstyles.csl+json";

/// The system `curl`: follows redirects, fails on an HTTP error, 15 s at
/// most (8 to connect), 2 MiB at most.
pub struct CurlFetcher;

impl Fetcher for CurlFetcher {
    fn fetch_json(&self, url: &str, accept: &str) -> Result<String, String> {
        let output = Command::new("curl")
            .args(["-fsSL", "--max-time", "15", "--connect-timeout", "8", "--max-filesize", &MAX_BYTES.to_string()])
            .args(["-H", &format!("Accept: {accept}"), "-H", "User-Agent: delve/0.1 (mailto:local)", "--", url])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("can't run curl for {url}: {e} (is curl installed?)"))?;
        if !output.status.success() {
            let said = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(format!("couldn't fetch {url}: {}", if said.is_empty() { "curl failed".into() } else { said }));
        }
        if output.stdout.len() > MAX_BYTES {
            return Err(format!("{url} answered with more than 2 MiB"));
        }
        String::from_utf8(output.stdout).map_err(|_| format!("{url} didn't answer with text"))
    }

    /// A web page (`delve web`): follows redirects (web links only), keeps
    /// an HTTP error's status and body (the status is the answer), 20 s at
    /// most (8 to connect), `web::MAX_BYTES` plus one byte at most so a
    /// bigger page can be told. The status, content type and final address
    /// come from `--write-out`, sent to stderr (`%{stderr}`) behind
    /// `META`: the body goes to stdout alone, so no page can fake them.
    fn fetch_page(&self, url: &str) -> Result<super::Fetched, String> {
        let max = crate::web::MAX_BYTES as u64;
        run_curl(url, web_args(url, None, max), max)
    }

    /// A file behind a web link (`web::keep`): as `fetch_page`, with
    /// `FILE_SECONDS` for a bigger body, written to `out`.
    fn fetch_file(&self, url: &str, out: &Path, max_bytes: u64) -> Result<super::Fetched, String> {
        run_curl(url, web_args(url, Some(out), max_bytes), max_bytes)
    }

    /// What a page's address sends before its body (`web::read`, for a body
    /// over its cap): a HEAD request, within `fetch_page`'s limits.
    fn fetch_head(&self, url: &str) -> Result<super::Fetched, String> {
        // (curl prints the headers as the body.)
        run_curl(url, head_args(url), 0).map(|head| super::Fetched { body: Vec::new(), ..head })
    }
}

/// Why a body past `max_bytes` isn't read.
pub(crate) fn too_big(url: &str, max_bytes: u64) -> String {
    format!("{url} is more than {} MiB", max_bytes >> 20)
}

/// The longest a page may take, and a file (50 MiB at about 3.5 Mbit/s).
const PAGE_SECONDS: &str = "20";
const FILE_SECONDS: &str = "120";

/// What comes before the status, content type and address in stderr.
const META: &str = "\ndelve-web-meta\t";

/// curl's arguments for a web address, its body to `out` (None: stdout).
pub(crate) fn web_args(url: &str, out: Option<&Path>, max_bytes: u64) -> Vec<OsString> {
    let mut own: Vec<OsString> = vec!["--max-filesize".into(), (max_bytes + 1).to_string().into()];
    if let Some(out) = out {
        own.extend(["-o".into(), out.into()]);
    }
    curl_args(url, if out.is_some() { FILE_SECONDS } else { PAGE_SECONDS }, own)
}

/// curl's arguments for a web address's headers alone. No
/// `--max-filesize`: curl refuses by the size the headers give, and this
/// asks about a body already known to be too big.
pub(crate) fn head_args(url: &str) -> Vec<OsString> {
    curl_args(url, PAGE_SECONDS, vec!["--head".into()])
}

/// The limits and headers every web address is asked with, a request's
/// `own` arguments, and the address last.
fn curl_args(url: &str, seconds: &str, own: Vec<OsString>) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-sSL", "--max-time", seconds, "--connect-timeout", "8", "--max-redirs", "10", "--proto", "=http,https", "--proto-redir", "=http,https"]
        .map(OsString::from)
        .to_vec();
    args.extend(["-H", "Accept: text/html,application/xhtml+xml,text/plain;q=0.9,*/*;q=0.5", "-H", "User-Agent: delve/0.1 (mailto:local)"].map(OsString::from));
    args.extend(own);
    args.extend(["--write-out".into(), format!("%{{stderr}}{META}%{{http_code}}\t%{{content_type}}\t%{{url_effective}}\n").into(), "--".into(), url.into()]);
    args
}

/// Runs curl on a web address (`max_bytes`: the cap `args` give it) and
/// reads what it answered.
fn run_curl(url: &str, args: Vec<OsString>, max_bytes: u64) -> Result<super::Fetched, String> {
    let output = Command::new("curl")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("can't run curl for {url}: {e} (is curl installed?)"))?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let (said, meta) = stderr.rsplit_once(META).unwrap_or((&stderr, ""));
    // curl's exit code 63: the body passed --max-filesize.
    if output.status.code() == Some(63) {
        return Err(too_big(url, max_bytes));
    }
    if !output.status.success() {
        let said = said.trim();
        return Err(if said.is_empty() { "curl failed".into() } else { said.to_string() });
    }
    let mut parts = meta.trim_end_matches('\n').splitn(3, '\t');
    let status = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let content_type = parts.next().unwrap_or("").to_string();
    let final_url = parts.next().filter(|u| !u.is_empty()).unwrap_or(url).to_string();
    Ok(super::Fetched { status, content_type, final_url, body: output.stdout })
}

/// Why a lookup can't run: LOCAL is on.
pub fn refuse_local(options: &IngestOptions, what: &str) -> Result<(), String> {
    if options.local_only || crate::plugin::is_local_mode() {
        return Err(format!("LOCAL is on (no network): can't look up {what} (turn LOCAL off, or ingest a .bib or .ris file, which needs no network)"));
    }
    Ok(())
}

/// The DOI's record from doi.org.
pub fn doi(doi: &str, options: &IngestOptions, fetcher: &dyn Fetcher) -> Result<SourceRecord, String> {
    refuse_local(options, &format!("the DOI {doi}"))?;
    let url = format!("https://doi.org/{}", encode(doi));
    let body = fetcher.fetch_json(&url, CSL_JSON).map_err(|e| not_found(e, || format!("doi.org has no DOI {doi} (check it for a typo)")))?;
    let mut record = from_csl(&body).map_err(|e| format!("doi.org's answer for {doi}: {e}"))?;
    if record.doi.is_empty() {
        record.doi = doi.to_string();
    }
    Ok(record)
}

/// A CSL-JSON item as a record.
pub fn from_csl(body: &str) -> Result<SourceRecord, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("not JSON ({e})"))?;
    let title = text(&v["title"]);
    if title.is_empty() {
        return Err("it has no title".into());
    }
    let format = match v["type"].as_str().unwrap_or("") {
        "book" | "edited-book" | "monograph" | "reference-book" | "chapter" | "book-chapter" => "book",
        "article-journal" | "journal-article" | "paper-conference" | "proceedings-article" | "thesis" | "dissertation" | "report" | "posted-content" => "paper",
        "motion_picture" | "broadcast" | "video" => "video",
        "podcast" => "podcast",
        _ => "article",
    };
    let authors = v["author"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|a| match (text(&a["given"]), text(&a["family"])) {
                    (given, family) if !family.is_empty() => format!("{given} {family}").trim().to_string(),
                    _ => text(&a["literal"]).trim().to_string(),
                })
                .filter(|n| !n.is_empty())
                .collect()
        })
        .unwrap_or_default();
    // The first date with a year in it: a number or a string, or the raw text.
    let year = ["issued", "published-print", "published-online", "created"]
        .iter()
        .flat_map(|k| [year_in(&text(&v[*k]["date-parts"][0][0])), year_in(v[*k]["raw"].as_str().unwrap_or(""))])
        .find(|y| !y.is_empty())
        .unwrap_or_default();
    let venue = [&v["container-title"], &v["publisher"]].iter().map(|x| text(x)).find(|s| !s.is_empty()).unwrap_or_default();
    Ok(SourceRecord {
        title,
        format: format.into(),
        authors,
        year,
        doi: super::normalize_doi(&text(&v["DOI"])).unwrap_or_default(),
        url: text(&v["URL"]),
        isbn: text(&v["ISBN"]),
        venue,
        abstract_text: strip_tags(without_heading(&text(&v["abstract"]))),
        pdf_paths: Vec::new(),
        base: None,
    })
}

/// An abstract without the heading element (`<jats:title>Abstract</jats:title>`)
/// Crossref's JATS often opens with; its own first word stays.
fn without_heading(text: &str) -> &str {
    let text = text.trim_start();
    for (open, close) in [("<jats:title>", "</jats:title>"), ("<title>", "</title>")] {
        if let Some(end) = text.strip_prefix(open).and_then(|rest| rest.find(close).map(|at| open.len() + at + close.len())) {
            return &text[end..];
        }
    }
    text
}

/// curl's 404 as `says`; any other failure as it was.
fn not_found(error: String, says: impl FnOnce() -> String) -> String {
    if error.contains("error: 404") {
        says()
    } else {
        error
    }
}

/// The ISBN's record from Open Library, its authors' names fetched (three
/// at most) when the book names none itself; and what couldn't be fetched.
pub fn isbn(isbn: &str, options: &IngestOptions, fetcher: &dyn Fetcher) -> Result<(SourceRecord, Vec<String>), String> {
    refuse_local(options, &format!("the ISBN {isbn}"))?;
    let body = fetcher
        .fetch_json(&format!("https://openlibrary.org/isbn/{isbn}.json"), "application/json")
        .map_err(|e| not_found(e, || format!("Open Library has no book with the ISBN {isbn} (try the book's DOI, or a .bib or .ris export)")))?;
    let v: Value = serde_json::from_str(&body).map_err(|e| format!("Open Library's answer for {isbn}: not JSON ({e})"))?;
    let mut title = text(&v["title"]);
    if title.is_empty() {
        return Err(format!("Open Library's answer for {isbn} has no title"));
    }
    let subtitle = text(&v["subtitle"]);
    if !subtitle.is_empty() {
        title = format!("{title}: {subtitle}");
    }
    let mut warnings = Vec::new();
    let mut authors = Vec::new();
    for key in v["authors"].as_array().into_iter().flatten().filter_map(|a| a["key"].as_str()).take(3) {
        let Some(name) = key.strip_prefix("/authors/") else { continue };
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        match fetcher.fetch_json(&format!("https://openlibrary.org{key}.json"), "application/json").map(|b| serde_json::from_str::<Value>(&b)) {
            Ok(Ok(author)) if !text(&author["name"]).is_empty() => authors.push(text(&author["name"])),
            _ => warnings.push(format!("couldn't fetch the author {key} from Open Library")),
        }
    }
    if authors.is_empty() {
        let by = text(&v["by_statement"]);
        let by = by.trim().trim_end_matches('.').trim();
        let by = by.strip_prefix("by ").or_else(|| by.strip_prefix("By ")).unwrap_or(by);
        if !by.is_empty() {
            authors.push(by.to_string());
        }
    }
    let record = SourceRecord {
        title,
        format: "book".into(),
        authors,
        year: year_in(&text(&v["publish_date"])),
        doi: String::new(),
        url: format!("https://openlibrary.org/isbn/{isbn}"),
        isbn: isbn.to_string(),
        venue: text(&v["publishers"]),
        // A string, or `{"type": ..., "value": ...}`.
        abstract_text: strip_tags(&[text(&v["description"]), text(&v["description"]["value"])].concat()),
        pdf_paths: Vec::new(),
        base: None,
    };
    Ok((record, warnings))
}

/// A JSON value as one line of text: a string, the first of a list of
/// strings, or a number; empty otherwise.
fn text(v: &Value) -> String {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Array(list) => list.iter().find_map(|x| x.as_str().map(str::to_string)).unwrap_or_default(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text with HTML and JATS tags (`<jats:p>`) taken out.
fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in text.chars() {
        match c {
            '<' => {
                inside = true;
                out.push(' ');
            }
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A DOI for a URL path: letters, digits, `-._~/` and `()` as they are,
/// every other byte as `%XX`.
pub fn encode(doi: &str) -> String {
    doi.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~/()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}
