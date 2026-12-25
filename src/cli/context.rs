//! `delve context ID [--tokens N] [--dir FOLDER]` (step 10.14a-1): a reader's
//! preview of a page and the claims and open questions linked to it
//! directly, cut to an estimated budget (`delve::context`). A person's
//! command only: refused under an agent, a logged run or the Navigator
//! (any of their variables set, even empty) before the library is read.
//! Reads the library through the graph loader; writes nothing.

use std::path::PathBuf;

use delve::context::{self, fit};
use delve::wording::shown;

use super::Options;

/// Its lines of the help (`cli/mod.rs`'s `USAGE` takes them).
macro_rules! context_usage {
    () => {
        "  delve context ID [--tokens N] [--dir FOLDER]
      A page and the claims and open questions linked to it directly,
      in plain text: the page first, then the evidence for it, against
      it, with no single stance, and open questions. Each shows its id,
      title, kind, label (an agent's says so), a short text and its own
      numbered sources with their (read: ...) tags; a link line says
      which page wrote the link and which of that page's sources it
      cites. A side comes only from a for or against on the link from
      the asked page down to it; nothing is guessed from text. N is a
      budget of estimated tokens (2000 unless given):
      ceil(UTF-8 bytes / 3) of everything printed, not a tokenizer.
      Too little is cut by type (pages, sources, texts left out or
      shortened) and said; a source is whole or left
      out; a budget too small for the page and its status is refused.
      Follow any id with delve show ID or delve context ID. A
      person's preview: refused for agents, runs and the Navigator.
      Reads only.
"
    };
}

/// The variables that mark an agent, a logged run and the Navigator.
const NOT_FOR: [&str; 3] = ["DELVE_AGENT", "DELVE_AGENT_LOG", "DELVE_READ_ONLY"];

/// True when the command line is `delve context`.
pub fn claims(arguments: &[String]) -> bool {
    arguments.first().is_some_and(|a| a == "context")
}

/// Reads the command line into `options`: the page in `id`, the budget in
/// `limit` (as `find --limit`; at most `fit::MAX_TOKENS`).
pub fn parse(arguments: &[String], mut options: Options) -> Result<Options, String> {
    options.command = "context".into();
    let mut tokens = None;
    let mut index = 1;
    while index < arguments.len() {
        let argument = arguments[index].as_str();
        let mut value = || {
            index += 1;
            arguments.get(index).cloned().ok_or(format!("{argument} needs a value"))
        };
        match argument {
            "--tokens" if tokens.is_some() => return Err("context: give --tokens at most once".into()),
            "--tokens" => {
                let raw = value()?;
                let n = raw.bytes().all(|b| b.is_ascii_digit()).then(|| raw.parse().ok()).flatten().filter(|n| (1..=fit::MAX_TOKENS).contains(n));
                tokens = Some(n.ok_or(format!("--tokens needs a whole number from 1 to {}", fit::MAX_TOKENS))?);
            }
            "--dir" if options.dir_explicit => return Err("context: give --dir at most once".into()),
            "--dir" => {
                options.dir = PathBuf::from(value()?);
                options.dir_explicit = true;
            }
            "--json" => return Err("context prints plain text only (no --json)".into()),
            other if other.starts_with('-') => return Err(format!("context: unknown option '{}'", shown(other))),
            other if options.id.is_none() => options.id = Some(other.to_string()),
            other => return Err(format!("context reads one page id at a time ('{}' is a second)", shown(other))),
        }
        index += 1;
    }
    if options.id.is_none() {
        return Err("context needs a page id, like delve context ferry".into());
    }
    options.limit = tokens.unwrap_or(fit::DEFAULT_TOKENS) as usize;
    Ok(options)
}

/// Prints the report, or says why not (and prints nothing).
pub fn run(options: &Options) -> Result<bool, String> {
    if let Some(key) = NOT_FOR.iter().find(|key| std::env::var_os(key).is_some()) {
        return Err(format!("context is a person's preview: refused while {key} is set (agents, runs and the Navigator can't use it)"));
    }
    let graph = delve::graph::load(&options.dir);
    let dir = shown(&options.dir.to_string_lossy());
    if !graph.problems.is_empty() {
        let n = graph.problems.len();
        return Err(format!("the library at {dir} has {n} problem{}, so context shows nothing; delve scan --dir {dir} lists them", if n == 1 { "" } else { "s" }));
    }
    let id = options.id.as_deref().unwrap_or_default();
    let selection = context::select(&graph, id).ok_or_else(|| format!("context: no page '{}' in {dir}; delve find TEXT finds one", shown(id)))?;
    let budget = options.limit as u64;
    let text = fit::report(&selection, budget).map_err(|need| format!("context: --tokens {budget} is too small: this page with its status lines needs about {need} tokens"))?;
    print!("{text}");
    Ok(true)
}
