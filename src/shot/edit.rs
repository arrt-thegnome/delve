use crate::scene::Scene;

/// `shot --edit LINE:COL [--type TEXT] [--edit-find QUERY]`: the centre's text open for writing.
pub(super) fn shot_edit(scene: &mut Scene, at: &str, typing: Option<&str>, find: Option<&str>) -> Result<(), String> {
    scene.start_edit();
    if scene.edit.is_none() {
        return Err("--edit: only a thought file's text can be written (try --focus with a thought's id)".into());
    }
    if at != "end" {
        let (line, column) = at
            .split_once(':')
            .and_then(|(l, c)| Some((l.parse().ok()?, c.parse().ok()?)))
            .ok_or(format!("--edit needs LINE:COL (from 0) or end, not '{at}'"))?;
        scene.edit_cursor_to(line, column);
    }
    if let Some(text) = typing {
        scene.edit_with(|edit, engine| edit.insert(engine, text));
    }
    if let Some(query) = find {
        scene.edit_find_start();
        if !query.is_empty() {
            scene.edit_find_set_query(query);
        }
    }
    Ok(())
}
