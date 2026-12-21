//! `delve shot --theme`: a shot drawn in a named theme or a theme file.

use std::path::Path;

use crate::scene::Scene;
use crate::themes;

/// `shot --theme FILE|NAME`: the scene drawn in that theme, in its own
/// palette unless `--palette` was given. A file is read as one of the user;
/// its problems are printed, and one that doesn't load stops the shot.
pub(super) fn shot_theme(scene: &mut Scene, word: &str, palette_given: bool) -> Result<(), String> {
    let name = if word.ends_with(".toml") {
        let path = Path::new(word);
        scene.themes.add_path(path);
        for problem in &scene.themes.problems {
            eprintln!("delve: theme {problem}");
        }
        let entry = scene.themes.entries.iter().find(|e| matches!(&e.source, themes::Source::User(p) if p == path));
        entry.map(|e| e.file.name.clone()).ok_or(format!("--theme {word} doesn't load"))?
    } else {
        word.to_string()
    };
    let theme = match scene.themes.get(&name).map(|e| e.theme.clone()) {
        Some(Ok(theme)) => theme,
        Some(Err(why)) => return Err(format!("--theme {name} can't be drawn: {why}")),
        None => return Err(format!("--theme: no theme named {name} ({})", scene.themes.names().join(", "))),
    };
    for line in scene.themes.get(&name).map(|e| e.contrast.clone()).unwrap_or_default() {
        eprintln!("delve: theme {name} fails {line}");
    }
    scene.settings.theme = themes::intern(&name);
    scene.settings.style = scene.settings.style.with_theme_of(theme.look);
    if !palette_given {
        scene.palette = theme.palette;
    }
    scene.apply_style();
    Ok(())
}
