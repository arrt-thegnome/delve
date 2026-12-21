//! `delve web URL|PAGE`: a web page read as Markdown (`delve::web`). An
//! agent may run it in its own research folder (`cli::agent_may`); the
//! Navigator may not (`cli::read_only_may`): it only reads the library.

use std::path::PathBuf;

use delve::ingest::lookup::CurlFetcher;

use super::Options;

/// Its lines of the help (`cli/mod.rs`'s `USAGE` takes them).
macro_rules! web_usage {
    () => {
        "  delve web URL|PAGE [--json] [--dir FOLDER]
      Read a web page (a URL, or a work page's link:) as Markdown: its
      title, byline, site and word count, then the article without the
      site's menus. A page with almost no text, a robot check, a missing
      page, a PDF or a picture gets one line saying so. An archive.org
      item reads as its full-text file when it has one. Sends the page's
      address to its site through curl; refused under LOCAL. Nothing is
      kept. --json: url, final_url, status, kind, title, byline, site,
      words, bytes, content_type, markdown, full_text.
"
    };
}

/// True when the command line is `delve web`.
pub fn claims(arguments: &[String]) -> bool {
    arguments.first().is_some_and(|a| a == "web")
}

/// Reads the command line into `options` (made by `super::parse`): the
/// URL or page id in `words`.
pub fn parse(arguments: &[String], mut options: Options) -> Result<Options, String> {
    options.command = "web".into();
    let mut index = 1;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--json" => options.json = true,
            "--dir" => {
                options.dir = PathBuf::from(arguments.get(index + 1).ok_or("--dir needs a value")?);
                options.dir_explicit = true;
                index += 1;
            }
            other if other.starts_with("--") => return Err(format!("web: unknown option '{other}'")),
            other if options.words.is_empty() => options.words.push(other.to_string()),
            other => return Err(format!("web reads one URL or page at a time ('{other}' is a second)")),
        }
        index += 1;
    }
    if options.words.is_empty() {
        return Err("web needs a URL or a work page's id".into());
    }
    Ok(options)
}

/// Runs it, printing the page (or its JSON). LOCAL is the setting or
/// `DELVE_LOCAL` (`web::read` reads that itself).
pub fn run(options: &Options) -> Result<bool, String> {
    let local = crate::settings::read(&crate::settings::settings_file(), &crate::motion::pulse_file()).local;
    let link = delve::web::target_link(&options.dir, &options.words[0])?;
    let page = delve::web::read(&link, local, &CurlFetcher)?;
    let lines = if options.json { vec![serde_json::to_string_pretty(&page).map_err(|e| e.to_string())?] } else { page.lines() };
    super::read::say_to(&mut std::io::stdout().lock(), &lines)?;
    Ok(true)
}
