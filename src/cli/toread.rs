//! `delve toread`: the sources still to read, from the pages
//! (`delve::reads::toread`). Reads only, so the Navigator may run it.

use std::path::PathBuf;

use delve::graph;
use delve::reads::{toread, How};

use super::Options;

/// Its lines of the help (`cli/mod.rs`'s `USAGE` takes them).
macro_rules! toread_usage {
    () => {
        "  delve toread [--how WORD]... [--page ID] [--json] [--dir FOLDER]
      Every source tagged wanted, refused or summary (or only the read
      words given), one line each: the word, the page's label, its title
      and id, the source's number and text. DOCUMENTED pages first, then
      DISPUTED, then the rest. Reads only. After reading one, re-tag it:
      delve source ID N --read HOW.
"
    };
}

/// True when the command line is `delve toread`.
pub fn claims(arguments: &[String]) -> bool {
    arguments.first().is_some_and(|a| a == "toread")
}

/// Reads the command line into `options` (made by `super::parse`): the
/// `--how` words go in `words`, the `--page` id in `id`.
pub fn parse(arguments: &[String], mut options: Options) -> Result<Options, String> {
    options.command = "toread".into();
    let mut index = 1;
    while index < arguments.len() {
        let argument = arguments[index].as_str();
        let mut value = |name: &str| {
            index += 1;
            arguments.get(index).cloned().ok_or(format!("{name} needs a value"))
        };
        match argument {
            "--json" => options.json = true,
            "--dir" => {
                options.dir = PathBuf::from(value("--dir")?);
                options.dir_explicit = true;
            }
            "--how" => {
                let word = value("--how")?;
                let how = How::parse(&word).ok_or(format!("--how takes {}, not '{word}'", How::words()))?;
                options.words.push(how.word().to_string());
            }
            "--page" if options.id.is_none() => options.id = Some(value("--page")?),
            "--page" => return Err("toread takes one --page".into()),
            other => return Err(format!("toread: unknown argument '{other}'")),
        }
        index += 1;
    }
    Ok(options)
}

/// Runs it, printing the list (or its JSON).
pub fn run(options: &Options) -> Result<bool, String> {
    let graph = graph::load(&options.dir);
    let hows: Vec<How> = options.words.iter().filter_map(|w| How::parse(w)).collect();
    let items = toread::list(&graph, &hows, options.id.as_deref())?;
    let lines = if options.json {
        vec![serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?]
    } else {
        items.iter().map(toread::line).chain([toread::count_line(&items)]).collect()
    };
    super::read::say_to(&mut std::io::stdout().lock(), &lines)?;
    Ok(true)
}
