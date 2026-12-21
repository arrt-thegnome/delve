//! `delve hunches`: the hunch pages, then the ideas the research runs
//! refused, sorted (`delve::hunches`). Reads only: the library, this
//! machine's run folders and the saved sort fixes and drops.

use std::path::PathBuf;

use delve::{agents, graph, hunches};

use super::Options;

/// Its lines of the help (`cli/mod.rs`'s `USAGE` takes them).
macro_rules! hunches_usage {
    () => {
        "  delve hunches [--json] [--dir FOLDER]
      The hunch pages (NOT HUNTED, or NO SETTLES when nothing says what
      would settle one), then every idea a run on this machine refused,
      by sort: could be true, no record found, ruled out. Each refusal's
      key is RUN:LINE in its report.jsonl, and it says who sorted it (the
      run, the keyword rule for old follow-ups, or you). Reads only.
"
    };
}

/// True when the command line is `delve hunches`.
pub fn claims(arguments: &[String]) -> bool {
    arguments.first().is_some_and(|a| a == "hunches")
}

/// Reads the command line into `options` (made by `super::parse`).
pub fn parse(arguments: &[String], mut options: Options) -> Result<Options, String> {
    options.command = "hunches".into();
    let mut index = 1;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--json" => options.json = true,
            "--dir" => {
                index += 1;
                options.dir = PathBuf::from(arguments.get(index).ok_or("--dir needs a value")?);
                options.dir_explicit = true;
            }
            other => return Err(format!("hunches: unknown argument '{other}'")),
        }
        index += 1;
    }
    Ok(options)
}

/// Runs it, printing the list (or its JSON).
pub fn run(options: &Options) -> Result<bool, String> {
    let graph = graph::load(&options.dir);
    let list = hunches::read(&graph, &agents::default_root(), &hunches::file());
    let lines = if options.json {
        vec![serde_json::to_string_pretty(&hunches::json(&list)).map_err(|e| e.to_string())?]
    } else {
        hunches::lines(&list)
    };
    super::read::say_to(&mut std::io::stdout().lock(), &lines)?;
    Ok(true)
}
