//! Atomic claim extraction from a PDF highlight (10.2e-4a).
//!
//! Creates a user-draft `kind: claim` page with verbatim quote, optional margin
//! note, `p. LABEL (read: excerpts)` source citation, and parent link to the
//! work page, then records `  claim: <id>` in `highlights/<pdf>.md` in one
//! `Change::joined` so a single `Ctrl+Z` undoes both.

use super::*;

/// Creates a user-draft `kind: claim` page from the highlight on 1-based `line`
/// of `highlights/<pdf>.md` and records `  claim: <id>` under that highlight
/// in one `Ctrl+Z`-undoable `Change`.
pub fn extract_claim(
    dir: &Path,
    graph: &Graph,
    pdf: &str,
    line: usize,
    title: &str,
    fallback_parent: Option<&str>,
) -> Result<(String, Change), String> {
    if by_agent() {
        return Err("agents can't extract claims from PDF highlights: only you extract claims".into());
    }
    let title = clean_title(title);
    if title.is_empty() {
        return Err("a claim needs a title".into());
    }
    let read = crate::highlights::read(dir, pdf)?;
    let h = read
        .list
        .into_iter()
        .find(|h| h.line == line)
        .ok_or_else(|| format!("no highlight on line {line} of {}/{pdf}.md", crate::highlights::FOLDER))?;
    if let Some(existing_id) = h.claim() {
        if let Some(existing) = graph.get(existing_id) {
            return Err(format!("that highlight already has claim \"{}\" ({existing_id})", existing.title));
        }
    }

    // Deterministic work page lookup by sorted id.
    let work = graph
        .thoughts
        .values()
        .filter(|t| t.what == What::Work && t.file.trim() == pdf)
        .min_by(|a, b| a.id.cmp(&b.id));

    let parent_id = match work {
        Some(w) => Some(w.id.as_str()),
        None => fallback_parent.filter(|&id| graph.get(id).is_some_and(|t| t.kind != Kind::Root)),
    };

    let cite_page = h.cite_page();
    let source_line = match work {
        Some(w) => {
            let by = w.work.as_ref().map(|wk| wk.by.trim()).unwrap_or("");
            let when = w.dates.trim();
            let meta = match (by.is_empty(), when.is_empty()) {
                (false, false) => format!("{by}, {when}"),
                (false, true) => by.to_string(),
                (true, false) => when.to_string(),
                (true, true) => String::new(),
            };
            if meta.is_empty() {
                format!("{}, {cite_page} (read: excerpts)", w.title)
            } else {
                format!("{} ({meta}), {cite_page} (read: excerpts)", w.title)
            }
        }
        None => format!("{pdf}, {cite_page} (read: excerpts)"),
    };

    let id = new_id(dir, graph, &title);
    let mut body = format!("> {}\n", h.quote);
    if let Some(note) = h.note() {
        body.push('\n');
        body.push_str(note);
        body.push('\n');
    }
    let mut doc = Doc { fields: Vec::new(), body };
    doc.set_value("title", Some(&title));
    doc.set_value("kind", Some(What::Claim.word()));
    doc.push_item("sources", &source_line);
    if let Some(pid) = parent_id {
        doc.push_item("parents", pid);
    }

    let page_path = graph::pages_dir(dir).join(format!("{id}.md"));
    let mut plan = Plan::new();
    plan.write(&page_path, None, doc.render());
    let page_change = plan.apply(format!("Extracted claim \"{title}\""))?;

    let hl_change = match crate::highlights::set_claim(dir, pdf, line, &id) {
        Ok(c) => c,
        Err(e) => {
            let _ = page_change.undo();
            return Err(e);
        }
    };

    let what = format!("Extracted claim \"{title}\" from {} of {pdf}", h.place());
    let change = Change::joined(vec![page_change, hl_change], what);
    Ok((id, change))
}
