//! `delve home [ID] [--json] [--dir FOLDER]`: show or change the library's Home page.

use crate::cli::Options;
use crate::{graph, write};

pub fn run(options: &Options) -> Result<bool, String> {
    let graph = graph::load(&options.dir);
    if let Some(id) = options.id.as_deref() {
        crate::agents::hunt::check_denied(super::agent_log().as_deref(), "home")?;
        let change = write::set_home(&graph, id)?;
        let title = graph.get(id).map(|t| t.title.as_str()).unwrap_or(id);
        if options.json {
            let out = serde_json::json!({ "id": id, "title": title, "what": change.what });
            println!("{}", serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?);
        } else {
            println!("{}", change.what);
        }
        return Ok(true);
    }
    let id = graph.home_id();
    let title = graph.get(id).map(|t| t.title.as_str()).unwrap_or(id);
    let legacy_root = graph.has_synthetic_root();
    if options.json {
        let out = serde_json::json!({ "id": id, "title": title, "legacy_root": legacy_root });
        println!("{}", serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?);
    } else if legacy_root {
        println!("{title} [{id}] (legacy README root)");
    } else {
        println!("{title} [{id}]");
    }
    Ok(true)
}
