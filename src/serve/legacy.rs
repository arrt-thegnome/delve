//! Legacy paired phone routes (`/`, `/capture`, `/review`, `/page/*`,
//! `/draft/*`, `/static/*`, `/api/{find,page,review,capture,keep,put-back,confirm}`)
//! and custom `--ui-dir` static GET handling.

use serde_json::{json, Value};

use crate::serve::pages::{self, UiFile};
use crate::serve::save::{self, Reply};
use crate::serve::sse::SseHub;
use crate::serve::{body, capture, query_value, Answer, AppState, FIND_LIMIT};
use crate::{wording, Linked};

pub(crate) fn get(app: &mut AppState, path: &str, query: &str, sse: &SseHub) -> Answer {
    if let Some(root) = app.ui_dir.clone() {
        if !path.starts_with("/api/") && !path.starts_with("/draft/") {
            return match pages::serve_ui_file(&root, path) {
                UiFile::Found { content_type, body } => Answer { status: 200, content_type, body, cookie: None, custom_ui: true },
                UiFile::Forbidden => Answer::json(403, json!({ "refused": "Path outside --ui-dir" })),
                UiFile::NotFound => Answer::json(404, json!({ "refused": "Not found" })),
            };
        }
    }
    match path {
        "/" => Answer::html(200, pages::FIND.to_string()),
        "/capture" => Answer::html(200, pages::CAPTURE.to_string()),
        "/review" => Answer::html(200, pages::REVIEW.to_string()),
        "/static/app.js" => Answer::file("text/javascript; charset=utf-8", pages::APP_JS),
        "/static/find.js" => Answer::file("text/javascript; charset=utf-8", pages::FIND_JS),
        "/static/read.js" => Answer::file("text/javascript; charset=utf-8", pages::READ_JS),
        "/static/capture.js" => Answer::file("text/javascript; charset=utf-8", pages::CAPTURE_JS),
        "/static/review.js" => Answer::file("text/javascript; charset=utf-8", pages::REVIEW_JS),
        "/api/find" => {
            app.fresh_scope(None);
            let _ = app.poll_scope(None, sse);
            let q = query_value(query, "q").unwrap_or_default();
            let lib = app.sessions.default_session.library();
            let results: Vec<Value> = lib
                .find(&q, FIND_LIMIT)
                .into_iter()
                .filter_map(|f| lib.page(&f.id))
                .map(|p| json!({ "id": p.id, "title": p.title, "kind": p.kind, "label": p.label, "from_agent": p.from_agent }))
                .collect();
            Answer::json(200, json!({ "results": results }))
        }
        "/api/page" => {
            app.fresh_scope(None);
            let _ = app.poll_scope(None, sse);
            let id = query_value(query, "id").unwrap_or_default();
            let lib = app.sessions.default_session.library();
            match lib.page(&id) {
                Some(page) => {
                    let linked = |list: &[Linked]| list.iter().map(|l| json!({ "id": l.id, "title": l.title, "kind": l.kind, "label": l.label, "from_agent": l.from_agent })).collect::<Vec<_>>();
                    Answer::json(
                        200,
                        json!({
                            "id": page.id, "title": page.title, "kind": page.kind, "label": page.label, "from_agent": page.from_agent,
                            "body": body::pieces(lib.graph(), &page.body),
                            "parents": linked(&page.parents), "children": linked(&page.children), "jumps": linked(&page.jumps),
                        }),
                    )
                }
                None => Answer::json(404, json!({ "refused": format!("there's no page '{id}'") })),
            }
        }
        "/api/review" => {
            app.fresh_scope(None);
            let _ = app.poll_scope(None, sse);
            Answer::json(200, review(app))
        }
        _ => {
            if path.starts_with("/page/") {
                return Answer::html(200, pages::READ.to_string());
            }
            if let Some(name) = path.strip_prefix("/draft/") {
                return match save::read_draft(&app.state, name) {
                    Some(draft) => Answer::html(200, pages::draft(&draft)),
                    None => Answer::html(404, pages::problem("There's no kept draft by that name")),
                };
            }
            Answer::html(404, pages::problem("There's no page here"))
        }
    }
}

fn review(app: &AppState) -> Value {
    use crate::review::Group;
    let lib = app.sessions.default_session.library();
    let rows: Vec<_> = lib.review_rows();
    let (merges, rows): (Vec<_>, Vec<_>) = rows.into_iter().partition(|r| r.merge);
    let title = |id: &str| lib.graph().get(id).map(|t| t.title.clone()).unwrap_or_else(|| id.to_string());
    let mut ids: Vec<String> = Vec::new();
    for row in &rows {
        if !ids.contains(&row.page) {
            ids.push(row.page.clone());
        }
    }
    let labels: Vec<_> = rows.iter().filter(|r| !r.keep).collect();
    let group = |id: &str| rows.iter().filter(|r| r.page == id).map(|r| r.group).min().unwrap_or(Group::Rest);
    let groups: Vec<Value> = Group::ALL
        .into_iter()
        .filter_map(|g| {
            let n = ids.iter().filter(|id| lib.page(id).is_some() && group(id) == g).count();
            (n > 0).then(|| json!({ "heading": g.heading(), "count": n }))
        })
        .collect();
    let pages: Vec<Value> = ids
        .iter()
        .filter_map(|id| lib.page(id))
        .map(|page| {
            let rows: Vec<Value> = labels
                .iter()
                .filter(|r| r.page == page.id)
                .map(|r| match &r.other {
                    None => json!({ "other": null, "row": page.title, "words": wording::agent_says(r.label) }),
                    Some(other) => json!({ "other": other, "row": format!("{} → {}", page.title, title(other)), "words": wording::agent_says(r.label) }),
                })
                .collect();
            json!({ "id": page.id, "title": page.title, "kind": page.kind, "label": page.label, "from_agent": page.from_agent, "labels": rows, "group": group(&page.id).heading() })
        })
        .collect();
    json!({ "count": crate::review::count_words(&rows, " · "), "merges": merges.len(), "groups": groups, "pages": pages })
}

pub(crate) fn post(app: &mut AppState, path: &str, body: &Value, sse: &SseHub) -> Answer {
    let _ = app.poll_scope(None, sse);
    let id = body["id"].as_str().unwrap_or("").to_string();
    let other = body["other"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let mut draft = body.clone();
    draft["action"] = Value::String(path.trim_start_matches("/api/").to_string());
    if let Some(t) = app.sessions.default_session.library().graph().get(&id) {
        draft["title"] = Value::String(t.title.clone());
    }
    let done = |change: Result<crate::write::Change, String>| change.map(|change| save::Wrote::Done { change, id: None });
    let lib = app.sessions.default_session.library_mut();
    let reply = match path {
        "/api/capture" => {
            let capture = capture::Capture::from_json(body);
            save::write(lib, &app.state, &draft, |library| capture::capture(library, &capture))
        }
        "/api/keep" => save::write(lib, &app.state, &draft, |library| done(library.keep(&id))),
        "/api/put-back" => save::write(lib, &app.state, &draft, |library| done(library.put_back(&id))),
        "/api/confirm" => save::write(lib, &app.state, &draft, |library| match &other {
            None => done(library.confirm_label(&id)),
            Some(other) => done(library.confirm_link_label(&id, other)),
        }),
        _ => return Answer::json(404, json!({ "refused": "There's no such write" })),
    };
    let events = app.sessions.default_session.poll_changes();
    sse.broadcast(None, &events);
    match reply {
        Reply::Done { what, id } => Answer::json(200, json!({ "ok": true, "what": what, "id": id })),
        Reply::Exists { id, title } => Answer::json(200, json!({ "exists": { "id": id, "title": title }, "words": format!("already in the library: {title}") })),
        Reply::Refused(why) => Answer::json(422, json!({ "refused": why })),
        Reply::Draft { name, why } => Answer::json(409, json!({ "words": save::COULDNT_SAVE, "why": why, "page": format!("/draft/{name}") })),
    }
}
