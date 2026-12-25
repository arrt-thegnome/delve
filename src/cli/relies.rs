//! `delve relies ID [--dir FOLDER]` (step 10.11e-1): a reader's trace of
//! the pages whose for or against evidence leads back to a page
//! (`delve::relies`). A person's command only: refused under an agent, a
//! logged run or the Navigator (any of their variables set, even empty)
//! before the library is read. Reads the library through the graph loader;
//! writes, flags and changes nothing.

use std::path::PathBuf;

use delve::wording::shown;

use super::Options;

/// Its lines of the help (`cli/mod.rs`'s `USAGE` takes them).
macro_rules! relies_usage {
    () => {
        "  delve relies ID [--dir FOLDER]
      What relies on a page, in plain text: every page whose for or
      against evidence leads back to it, hop by hop, each once, by hops
      and then id. A chain follows only a for or against on a child link
      (the page below is evidence on the page above), never a jump, a
      child link with no stance, a tie or an influence link; those at
      the page are counted. Each page shows its kind and label (an
      agent's says so), its shortest chain with the stance and the page
      that wrote each link, how many of its other evidence pages also
      lead back, and how many of its for-lines don't rest on the page.
      A link written on both pages is one link, and a tie or influence
      on either page's line keeps it out of a chain and out of the
      for-lines counted. A for that another line on the same link
      calls against stays in the chain but isn't counted as a
      for-line; the page's line says how many were left out. If the
      page is
      wrong, these are the pages to look at again. Flags and changes
      nothing. A person's command: refused for agents, runs and the
      Navigator. Reads only.
"
    };
}

/// The variables that mark an agent, a logged run and the Navigator.
const NOT_FOR: [&str; 3] = ["DELVE_AGENT", "DELVE_AGENT_LOG", "DELVE_READ_ONLY"];

/// True when the command line is `delve relies`.
pub fn claims(arguments: &[String]) -> bool {
    arguments.first().is_some_and(|a| a == "relies")
}

/// Reads the command line into `options`: the page in `id`.
pub fn parse(arguments: &[String], mut options: Options) -> Result<Options, String> {
    options.command = "relies".into();
    let mut index = 1;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--dir" if options.dir_explicit => return Err("relies: give --dir at most once".into()),
            "--dir" => {
                index += 1;
                options.dir = PathBuf::from(arguments.get(index).ok_or("--dir needs a value")?);
                options.dir_explicit = true;
            }
            "--json" => return Err("relies prints plain text only (no --json)".into()),
            other if other.starts_with('-') => return Err(format!("relies: unknown option '{}'", shown(other))),
            other if options.id.is_none() => options.id = Some(other.to_string()),
            other => return Err(format!("relies reads one page id at a time ('{}' is a second)", shown(other))),
        }
        index += 1;
    }
    if options.id.is_none() {
        return Err("relies needs a page id, like delve relies ledger".into());
    }
    Ok(options)
}

/// Prints the trace, or says why not (and prints nothing).
pub fn run(options: &Options) -> Result<bool, String> {
    if let Some(key) = NOT_FOR.iter().find(|key| std::env::var_os(key).is_some()) {
        return Err(format!("relies is a person's command: refused while {key} is set (agents, runs and the Navigator can't use it)"));
    }
    let graph = delve::graph::load(&options.dir);
    let dir = shown(&options.dir.to_string_lossy());
    if !graph.problems.is_empty() {
        let n = graph.problems.len();
        return Err(format!("the library at {dir} has {n} problem{}, so relies shows nothing; delve scan --dir {dir} lists them", if n == 1 { "" } else { "s" }));
    }
    let id = options.id.as_deref().unwrap_or_default();
    let trace = delve::relies::trace(&graph, id).ok_or_else(|| format!("relies: no page '{}' in {dir}; delve find TEXT finds one", shown(id)))?;
    print!("{}", delve::relies::report::report(&trace));
    Ok(true)
}
