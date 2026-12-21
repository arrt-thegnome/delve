//! `delve explainer`: the kit is its own crate, `crates/delve-explainer`
//! (refactor 2a, Dec 3 2026), re-exported here so `crate::explainer::…`
//! reaches it as before. What reads or writes library pages stays in the
//! program, since that crate can't depend on the `delve` library (the
//! program depends on it, and cargo refuses the cycle): `scaffold.rs`
//! (`delve explainer new` and `sheet`) and the library lookup behind
//! `check`.

pub use delve_explainer::*;

mod scaffold;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

pub fn command(args: &[String]) -> Result<(), String> {
    match parse(args)? {
        Command::Check(path, dir) => {
            let library = dir.unwrap_or_else(crate::default_dir);
            let sheet = sheet::Sheet::load(&path)?;
            if !crate::graph::is_library(&library) {
                return Err(format!("{} isn't a library (no pages/ folder), so the steps' pages can't be checked; give one with --dir", library.display()));
            }
            let graph = crate::graph::load(&library);
            check(&sheet, &library, &|id| graph.get(id).is_some())
        }
        Command::Render { sheet, want, out } => render(&sheet, &want, out.as_deref()),
        Command::Export { sheet, speed, sound, piece, out } => {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            export_video(&sheet, speed, sound, piece, out, &crate::clock::local_date(now))
        }
        Command::New { name, parent, dir, music, by, avatar } => {
            let cfg = crate::config::load();
            let library = dir.unwrap_or_else(crate::default_dir);
            let ask = scaffold::Ask {
                name,
                parent,
                music: cfg.resolve_explainers_dir(music, &library),
                library,
                by: cfg.resolve_explainer_author(by),
                avatar: cfg.resolve_explainer_avatar(avatar),
            };
            let made = scaffold::new(&ask)?;
            println!("made {} in {} ({}):", ask.name, made.folder.display(), if made.from_shot_list { format!("{} shots from {}, the end card included", made.shots, scaffold::SHOT_LIST) } else { format!("no {} yet, so one placeholder shot and the end card", scaffold::SHOT_LIST) });
            println!("  {}", made.sheet.display());
            if let Some(avatar) = &made.avatar {
                println!("  {}", avatar.display());
            }
            println!("  {}", made.page.display());
            println!("the video page is [{}], from an agent until accepted in Delve.", made.page_id);
            println!("next: write {} from the shot list, then delve explainer check {}", made.sheet.display(), made.sheet.display());
            Ok(())
        }
        Command::Point { page, sheet, dir } => {
            let cfg = crate::config::load();
            let library = dir.unwrap_or_else(crate::default_dir);
            let explainers = cfg.resolve_explainers_dir(None, &library);
            println!("{}", scaffold::point(&library, &page, &sheet, &home(), &explainers)?);
            Ok(())
        }
    }
}
