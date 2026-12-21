//! `delve index`, `delve near ID` and `delve dupes --meaning` (step
//! 10.1a): search by meaning through a local Ollama (`delve::local`).
//! `index` writes only the state folder's index; the other two update it
//! first when pages changed, or, with Ollama down or under
//! `DELVE_READ_ONLY`, read it as saved and say how stale it is.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use delve::local::{self, Embedder, Index, Loaded};
use delve::{config, graph, health};

use super::Options;

/// These commands' lines of the help (`cli/mod.rs`'s `USAGE` takes them).
macro_rules! local_usage {
    () => {
        "  delve index [--model NAME] [--rebuild] [--json] [--dir FOLDER]
      Search by meaning: brings the meaning index (in the state folder,
      never the library) up to date through a local Ollama.
  delve near ID [--limit N] [--model NAME] [--json] [--dir FOLDER]
      The pages closest in meaning to ID (10; 1 to 100), best first.
  delve dupes --meaning [--model NAME] [--json] [--dir FOLDER]
      Short pages that say the same thing in other words, keep / drop.
  delve query QUESTION [--chat MODEL] [--limit N] [--no-check] [--json]
              [--dir FOLDER]
      Answers QUESTION from the pages closest in meaning (8; 1 to 20)
      through a local chat model, each [page-id] it cites checked; says
      when the library has nothing on it. Writes only the meaning index.
      A local model then reads each claim beside the note it cites, and
      the note's own words print under it (--no-check skips this).
"
    };
}

/// The flags only these commands take.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalOptions {
    /// `dupes --meaning`.
    pub meaning: bool,
    /// `index --rebuild`.
    pub rebuild: bool,
    /// `query --chat MODEL`.
    pub chat: Option<String>,
    /// `query --no-check`: the claims aren't checked against their notes.
    pub no_check: bool,
}

/// What makes the embedder for a model: Ollama, or a test's fake.
pub type Make<'a> = &'a dyn Fn(&str) -> Result<Box<dyn Embedder>, String>;

const NO_INDEX: &str = "No meaning index for this library yet: run `delve index`.";

/// True when the command line is one of these commands.
pub fn claims(arguments: &[String]) -> bool {
    match arguments.first().map(String::as_str) {
        Some("index" | "near" | "query") => true,
        Some("dupes") => arguments.iter().any(|a| a == "--meaning"),
        _ => false,
    }
}

/// Reads the command line into `options` (made by `super::parse`).
pub fn parse(arguments: &[String], mut options: Options) -> Result<Options, String> {
    let command = arguments[0].clone();
    options.command = command.clone();
    if command == "query" {
        options.limit = local::DEFAULT_LIMIT;
    }
    let mut index = 1;
    while index < arguments.len() {
        let argument = arguments[index].as_str();
        let mut value = |name: &str| {
            index += 1;
            arguments.get(index).cloned().ok_or(format!("{name} needs a value"))
        };
        match (command.as_str(), argument) {
            (_, "--json") => options.json = true,
            (_, "--dir") => {
                options.dir = PathBuf::from(value("--dir")?);
                options.dir_explicit = true;
            }
            (_, "--model") => options.model = Some(value("--model")?),
            ("index", "--rebuild") => options.local.rebuild = true,
            ("near", "--limit") => options.limit = value("--limit")?.parse().ok().filter(|n| (1..=100).contains(n)).ok_or("--limit needs a number from 1 to 100")?,
            ("dupes", "--meaning") => options.local.meaning = true,
            ("near", id) if options.id.is_none() && !id.starts_with('-') => options.id = Some(id.to_string()),
            ("query", "--chat") => options.local.chat = Some(value("--chat")?),
            ("query", "--no-check") => options.local.no_check = true,
            ("query", "--limit") => options.limit = value("--limit")?.parse().ok().filter(|n| (1..=20).contains(n)).ok_or("--limit needs a number from 1 to 20")?,
            ("query", word) if !word.starts_with("--") => options.words.push(word.to_string()),
            _ => return Err(format!("{command}: unknown argument '{argument}'")),
        }
        index += 1;
    }
    if command == "near" && options.id.is_none() {
        return Err("near needs a page id, like delve near edward-bernays".into());
    }
    if command == "query" {
        query::question(&options.words)?;
    }
    Ok(options)
}

/// Under `DELVE_READ_ONLY`, `index` is refused: it writes the index.
pub fn read_only_may(read_only: bool, options: &Options) -> Result<(), String> {
    if read_only && options.command == "index" {
        return Err("the Navigator only reads the library: 'index' isn't allowed here (it writes the meaning index; near and dupes --meaning read the saved one)".into());
    }
    Ok(())
}

/// Runs the command, printing its lines.
pub fn run(options: &Options) -> Result<bool, String> {
    let read_only = std::env::var_os("DELVE_READ_ONLY").is_some_and(|v| !v.is_empty());
    let lines = if options.command == "query" { query::run_in(options, read_only, &ollama_for, &query::chat_for)? } else { run_in(options, read_only, &ollama_for)? };
    super::read::say_to(&mut std::io::stdout().lock(), &lines)?;
    Ok(true)
}

/// A model on the configured endpoint, or why not.
pub fn ollama_for(model: &str) -> Result<Box<dyn Embedder>, String> {
    let ollama = local::Ollama::new(&local::endpoint(&config::load()), model)?;
    Ok(Box::new(ollama))
}

/// The command's lines. `read_only`: the saved index only, never written.
pub fn run_in(options: &Options, read_only: bool, make: Make) -> Result<Vec<String>, String> {
    let dir = &options.dir;
    let model = options.model.clone().or_else(|| local::last_model(dir)).unwrap_or_else(|| local::DEFAULT_MODEL.to_string());
    let graph = graph::load(dir);
    let pretty = |v: serde_json::Value| serde_json::to_string_pretty(&v).map_err(|e| e.to_string());
    let mut out = Vec::new();
    match options.command.as_str() {
        "index" => {
            read_only_may(read_only, options)?;
            let embedder = make(&model)?;
            embedder.ready()?;
            let started = Instant::now();
            let (_, done) = local::update(dir, &graph, &*embedder, options.local.rebuild, &mut progress())?;
            let took = started.elapsed();
            if options.json {
                let v = serde_json::json!({ "dir": dir, "model": model, "pages": done.pages, "pieces": done.pieces, "new": done.new, "changed": done.changed, "gone": done.gone, "embedded": done.embedded, "ignored": done.ignored, "seconds": took.as_secs_f64() });
                out.push(pretty(v)?);
            } else {
                out.extend(done.ignored.clone());
                out.push(format!(
                    "Indexed {} pages ({} pieces) with {model}: {} new, {} changed, {} gone ({}).",
                    thousands(done.pages),
                    thousands(done.pieces),
                    thousands(done.new),
                    thousands(done.changed),
                    thousands(done.gone),
                    took_words(took)
                ));
            }
        }
        "near" => {
            let id = options.id.as_deref().unwrap_or_default();
            let Some(asked) = graph.thoughts.get(id) else {
                return Err(format!("there is no thought '{id}'"));
            };
            if asked.list {
                return Err(format!("{} [{id}] is a list page: list pages aren't searched by meaning.", asked.title));
            }
            if asked.kind == graph::Kind::Root {
                return Err(format!("{} [{id}] is the library's root: it isn't searched by meaning.", asked.title));
            }
            let (index, note) = current(dir, &graph, &model, read_only, make)?;
            if !index.entries.iter().any(|e| e.page == id) {
                let why = note.map(|n| format!(" {n}")).unwrap_or_default();
                return Err(format!("{} [{id}] isn't in the saved meaning index yet: run `delve index`.{why}", asked.title));
            }
            let list = local::near(&index, &graph, id, options.limit);
            let page = |id: &str| graph.thoughts.get(id);
            if options.json {
                let near: Vec<serde_json::Value> = list
                    .iter()
                    .map(|n| serde_json::json!({ "id": n.page, "title": page(&n.page).map(|t| t.title.as_str()), "label": page(&n.page).map(|t| t.label.word()), "score": (f64::from(n.score) * 100.0).round() / 100.0, "heading": n.heading }))
                    .collect();
                out.push(pretty(serde_json::json!({ "id": id, "model": index.model, "near": near, "note": note }))?);
            } else {
                for n in &list {
                    let Some(t) = page(&n.page) else { continue };
                    let label = Some(t.label.word()).filter(|w| !w.is_empty()).map(|w| format!(" {w}")).unwrap_or_default();
                    let section = n.heading.as_ref().map(|h| format!(" (section: {h})")).unwrap_or_default();
                    out.push(format!("{:.2}  {} [{}]{label}{section}", n.score, t.title, t.id));
                }
                out.extend(note);
            }
        }
        _ => {
            let (index, note) = current(dir, &graph, &model, read_only, make)?;
            let pairs = local::meaning_dupes(&index, &graph, local::DUPES_THRESHOLD);
            if options.json {
                let list: Vec<serde_json::Value> = pairs.iter().map(health::dupe_json).collect();
                out.push(pretty(serde_json::json!({ "dir": dir, "model": index.model, "threshold": local::DUPES_THRESHOLD, "pairs": list, "note": note }))?);
            } else {
                out.extend(pairs.iter().map(health::dupe_line));
                let s = if pairs.len() == 1 { "" } else { "s" };
                out.push(format!(
                    "{} pair{s} alike in meaning (at or over {:.2} with {}), keep / drop: why. delve merge DROP KEEP proposes one; confirm it in review.",
                    pairs.len(),
                    local::DUPES_THRESHOLD,
                    index.model
                ));
                out.extend(note);
            }
        }
    }
    Ok(out)
}

/// The saved index, brought up to date when pages changed and Ollama
/// answers (never under `read_only`); else as saved, with a line on how
/// many pages changed since it was built.
fn current(dir: &std::path::Path, graph: &graph::Graph, model: &str, read_only: bool, make: Make) -> Result<(Index, Option<String>), String> {
    let saved = match local::load(dir, model) {
        Loaded::Found(index) => index,
        Loaded::Missing => return Err(NO_INDEX.into()),
        Loaded::Ignored(why) => return Err(format!("{why}: run `delve index` to rebuild it.")),
    };
    let changed = saved.changed_pages(&local::pieces(graph));
    if changed == 0 {
        return Ok((saved, None));
    }
    let stale = format!("{changed} page{} changed since it was built.", if changed == 1 { "" } else { "s" });
    if read_only {
        return Ok((saved, Some(format!("Read only: the saved meaning index as it is; {stale}"))));
    }
    let updated = make(model).and_then(|e| {
        e.ready()?;
        local::update(dir, graph, &*e, false, &mut progress())
    });
    match updated {
        Ok((index, _)) => Ok((index, None)),
        Err(why) => Ok((saved, Some(format!("{why} The saved meaning index as it is: {stale}")))),
    }
}

/// Progress on stderr every 100 pieces.
fn progress() -> impl FnMut(usize, usize) {
    let mut said = 0;
    move |done, total| {
        if done / 100 > said / 100 {
            eprintln!("delve index: {} of {} pieces embedded", thousands(done), thousands(total));
            said = done;
        }
    }
}

fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "0.4 s", "2 min 14 s".
fn took_words(took: Duration) -> String {
    match took.as_secs() {
        s if s >= 60 => format!("{} min {} s", s / 60, s % 60),
        _ => format!("{:.1} s", took.as_secs_f64()),
    }
}

pub mod query;

#[cfg(test)]
mod tests;
