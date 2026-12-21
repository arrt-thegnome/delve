//! Setting the library's Home page (`home: true`).

use super::*;

/// Sets `id` as the library's sole Home page (`home: true`), clearing `home:`
/// from any other page in one atomic, undoable `Change`.
pub fn set_home(graph: &Graph, id: &str) -> Result<Change, String> {
    if by_agent() {
        return Err("Home is user-only; an agent can't change it".into());
    }
    let path = file_of(graph, id)?;
    let thought = graph.get(id).ok_or_else(|| format!("there's no thought '{id}'"))?;
    if thought.list {
        return Err(format!("\"{}\" is a list page, so it can't be Home", thought.title));
    }
    let others: Vec<&graph::Thought> = graph
        .thoughts
        .values()
        .filter(|t| t.home && t.id != id)
        .collect();
    if thought.home && others.is_empty() {
        return Err(format!("\"{}\" is already Home", thought.title));
    }
    let mut plan = Plan::new();
    for other in others {
        let other_path = file_of(graph, &other.id)?;
        let (other_text, mut other_doc) = read(&other_path)?;
        other_doc.set_value("home", None);
        plan.write(&other_path, Some(other_text), other_doc.render());
    }
    if !thought.home {
        let (text, mut doc) = read(&path)?;
        doc.set_value("home", Some("true"));
        plan.write(&path, Some(text), doc.render());
    }
    plan.apply(format!("Set Home to \"{}\"", thought.title))
}
