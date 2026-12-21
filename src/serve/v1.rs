//! Versioned `/api/v1/` HTTP+JSON handlers: reads, batch status, writes, undo,
//! local-only agent dry-runs/runs, and streaming Navigator chat.

use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::agents::{self, RunMode};
use crate::graph::{Graph, What};
use crate::models::{self, Call, ModelId, Who};
use crate::navigator::{self, Chat};
use crate::serve::save::{self, SyncedWrite};
use crate::serve::sse::{self, ChunkStream, SseHub};
use crate::serve::{capture, decode_path, openapi, query_value, Answer, AppState, FIND_LIMIT};
use crate::session::{LibraryEvent, MutationOutcome};
use crate::{health, review, sync};

const CHAT_WAIT: Duration = Duration::from_secs(300);

/// Result of routing a `/api/v1/` POST: either a regular JSON response or a
/// streaming Navigator chat launch to run on its own responder thread.
pub(crate) enum V1Reply {
    Answer(Answer),
    StreamChat(Box<ChatLaunch>),
}

pub(crate) struct ChatLaunch {
    pub call: Call,
    pub model: ModelId,
    pub registry: models::ModelRegistry,
    pub chat: Chat,
    pub graph: Graph,
    pub focus: String,
}

impl ChatLaunch {
    /// Starts the model call and streams SSE events (`step`, `text`, `done`,
    /// `reply`, `error`) through a [`ChunkStream`].
    pub fn start(self) -> Result<ChunkStream, String> {
        let mut running = models::start_with_registry(self.call, &self.model, &self.registry)?;
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let _ = tx.send(b": ok\n\n".to_vec());
        std::thread::spawn(move || {
            let mut chat = self.chat;
            let started = Instant::now();
            let mut all_events = Vec::new();
            loop {
                let batch = running.poll();
                let mut finished = false;
                for ev in batch {
                    let chunk = match &ev {
                        models::Event::Step(text) => sse::format_sse("step", &json!({ "text": text })),
                        models::Event::Text(text) => sse::format_sse("text", &json!({ "text": text })),
                        models::Event::Done { model } => {
                            finished = true;
                            sse::format_sse("done", &json!({ "model": model }))
                        }
                        models::Event::Error(error) => {
                            finished = true;
                            sse::format_sse("error", &json!({ "error": error }))
                        }
                    };
                    all_events.push(ev);
                    if tx.send(chunk.into_bytes()).is_err() {
                        running.stop();
                        return;
                    }
                }
                if finished {
                    break;
                }
                if started.elapsed() > CHAT_WAIT {
                    running.stop();
                    let msg = format!("no reply after {} s", CHAT_WAIT.as_secs());
                    all_events.push(models::Event::Error(msg.clone()));
                    let _ = tx.send(sse::format_sse("error", &json!({ "error": msg })).into_bytes());
                    break;
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            let reply = chat.receive(&all_events, &self.graph, &self.focus);
            let text = chat
                .turns
                .iter()
                .rev()
                .find(|t| matches!(t.who, Who::Model(_)))
                .map(|t| t.text.clone())
                .unwrap_or_default();
            let _ = tx.send(
                sse::format_sse("reply", &json!({ "text": text, "actions": reply.actions, "notes": reply.notes })).into_bytes(),
            );
        });
        Ok(ChunkStream::new(rx))
    }
}

fn refused(status: u16, msg: impl Into<String>) -> Answer {
    Answer::json(status, json!({ "refused": msg.into() }))
}

fn outcome_answer(result: Result<MutationOutcome, String>, sse: &SseHub, scope: Option<&str>) -> Answer {
    match result {
        Ok(outcome) => {
            sse.broadcast(scope, &outcome.events);
            Answer::json(200, serde_json::to_value(outcome).unwrap_or_else(|_| json!({})))
        }
        Err(why) => refused(422, why),
    }
}

pub(crate) fn get(app: &mut AppState, path: &str, query: &str, sse: &SseHub) -> Answer {
    let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match segs.as_slice() {
        ["api", "v1", "openapi.json"] => Answer::json(200, openapi::document()),
        ["api", "v1", "libraries"] => {
            let _ = app.poll_scope(None, sse);
            Answer::json(200, app.sessions.libraries_json())
        }
        ["api", "v1", "plugins"] => {
            let report = crate::plugin::discover(&crate::config::load());
            Answer::json(200, serde_json::to_value(report).unwrap_or_else(|_| json!({})))
        }
        ["api", "v1", "models"] => {
            let registry = models::ModelRegistry::load();
            Answer::json(200, serde_json::to_value(registry.report()).unwrap_or_else(|_| json!({})))
        }
        _ => {
            let scope = match app.resolve_scope(query) {
                Ok(scope) => scope,
                Err(ans) => return ans,
            };
            app.fresh_scope(scope.as_deref());
            let session = match app.poll_scope(scope.as_deref(), sse) {
                Ok(s) => s,
                Err((status, msg)) => return refused(status, msg),
            };
            match segs.as_slice() {
                ["api", "v1", "find"] => {
                    let q = query_value(query, "q").unwrap_or_default();
                    let limit = query_value(query, "limit")
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(FIND_LIMIT)
                        .clamp(1, 200);
                    let results: Vec<Value> = session
                        .find(&q, limit)
                        .into_iter()
                        .map(|f| match session.page(&f.id) {
                            Some(p) => json!({
                                "id": p.id,
                                "title": p.title,
                                "kind": p.kind,
                                "label": p.label,
                                "label_raw": p.label_raw,
                                "from_agent": p.from_agent,
                                "provenance": p.provenance,
                            }),
                            None => json!({ "id": f.id, "title": f.title }),
                        })
                        .collect();
                    Answer::json(200, json!({ "results": results }))
                }
                ["api", "v1", "pages", raw_id] => {
                    let id = decode_path(raw_id);
                    match session.page(&id) {
                        Some(page) => Answer::json(200, serde_json::to_value(page).unwrap_or_else(|_| json!({}))),
                        None => refused(404, format!("there's no page '{id}'")),
                    }
                }
                ["api", "v1", "review"] => {
                    let rows = session.review_rows();
                    let merges = rows.iter().filter(|r| r.merge).count();
                    let waiting = session.waiting();
                    Answer::json(
                        200,
                        json!({
                            "rows": rows,
                            "waiting": waiting,
                            "count": rows.len(),
                            "count_words": review::count_words(&rows, " · "),
                            "merges": merges,
                        }),
                    )
                }
                ["api", "v1", "health"] => Answer::json(200, serde_json::to_value(session.health()).unwrap_or_else(|_| json!({}))),
                ["api", "v1", "schema"] => {
                    let has_schema = session.dir().join("schema.toml").is_file();
                    let g = session.library().graph();
                    Answer::json(
                        200,
                        json!({
                            "has_schema": has_schema,
                            "schema": g.schema,
                            "problems": g.schema_problems,
                        }),
                    )
                }
                ["api", "v1", "lineage", raw_id] => {
                    let id = decode_path(raw_id);
                    match session.lineage(&id) {
                        Some(lin) => Answer::json(200, serde_json::to_value(lin).unwrap_or_else(|_| json!({}))),
                        None => refused(404, format!("no lineage for '{id}'")),
                    }
                }
                ["api", "v1", "timeline", raw_id] => {
                    let id = decode_path(raw_id);
                    match session.timeline(&id) {
                        Some(tl) => Answer::json(200, serde_json::to_value(tl).unwrap_or_else(|_| json!({}))),
                        None => refused(404, format!("no timeline for '{id}'")),
                    }
                }
                ["api", "v1", "meanwhile", raw_id] => {
                    let id = decode_path(raw_id);
                    match session.meanwhile(&id) {
                        Some(mw) => Answer::json(200, serde_json::to_value(mw).unwrap_or_else(|_| json!({}))),
                        None => refused(404, format!("no meanwhile for '{id}'")),
                    }
                }
                ["api", "v1", "runs"] => {
                    let runs = session.runs();
                    Answer::json(200, json!({ "runs": runs }))
                }
                ["api", "v1", "runs", raw_id, "debrief"] => {
                    let id = decode_path(raw_id);
                    match session.debrief(&id) {
                        Some(d) => Answer::json(200, serde_json::to_value(d).unwrap_or_else(|_| json!({}))),
                        None => refused(404, format!("there's no run '{id}'")),
                    }
                }
                _ => refused(404, "there's no such endpoint"),
            }
        }
    }
}

pub(crate) fn post(app: &mut AppState, path: &str, query: &str, body: &Value, sse: &SseHub) -> V1Reply {
    let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    // Agent and chat guardrails first: paired/remote mode always gets 403.
    if matches!(segs.as_slice(), ["api", "v1", "agents", ..] | ["api", "v1", "chat"]) {
        return post_agent_or_chat(app, &segs, query, body, sse);
    }

    let scope = match app.resolve_scope(query) {
        Ok(scope) => scope,
        Err(ans) => return V1Reply::Answer(ans),
    };
    let state_dir = app.state.clone();
    let session = match app.poll_scope(scope.as_deref(), sse) {
        Ok(s) => s,
        Err((status, msg)) => return V1Reply::Answer(refused(status, msg)),
    };

    let ans = match segs.as_slice() {
        ["api", "v1", "pages", "status"] => {
            let Some(arr) = body["ids"].as_array() else {
                return V1Reply::Answer(refused(400, "'ids' must be an array of page IDs"));
            };
            let mut ids = Vec::with_capacity(arr.len());
            for item in arr {
                let Some(s) = item.as_str() else {
                    return V1Reply::Answer(refused(400, "every item in 'ids' must be a string"));
                };
                ids.push(s);
            }
            let pages = session.pages_status(&ids);
            Answer::json(200, json!({ "pages": pages }))
        }
        ["api", "v1", "pages"] => {
            let Some(title) = body["title"].as_str() else {
                return V1Reply::Answer(refused(400, "'title' must be a string"));
            };
            let default_parent;
            let parent = match body.get("parent") {
                None | Some(Value::Null) => {
                    default_parent = session.library().graph().home_id().to_string();
                    default_parent.as_str()
                }
                Some(Value::String(s)) => s.as_str(),
                Some(_) => return V1Reply::Answer(refused(400, "'parent' must be a string")),
            };
            outcome_answer(session.add_under(parent, title), sse, scope.as_deref())
        }
        ["api", "v1", "pages", raw_id, "link"] => {
            let id = decode_path(raw_id);
            let Some(parent) = body["parent"].as_str() else {
                return V1Reply::Answer(refused(400, "'parent' must be a string"));
            };
            outcome_answer(session.link_under(parent, &id), sse, scope.as_deref())
        }
        ["api", "v1", "pages", raw_id, "kind"] => {
            let id = decode_path(raw_id);
            let Some(raw_kind) = body["kind"].as_str() else {
                return V1Reply::Answer(refused(400, "'kind' must be a string"));
            };
            let Some(what) = What::parse(raw_kind) else {
                return V1Reply::Answer(refused(400, format!("unknown kind '{raw_kind}'")));
            };
            outcome_answer(session.set_kind(&id, what), sse, scope.as_deref())
        }
        ["api", "v1", "pages", raw_id, "note"] => {
            let id = decode_path(raw_id);
            let Some(text) = body["text"].as_str() else {
                return V1Reply::Answer(refused(400, "'text' must be a string"));
            };
            outcome_answer(session.set_note(&id, text), sse, scope.as_deref())
        }
        ["api", "v1", "pages", raw_id, "work-link"] => {
            let id = decode_path(raw_id);
            let Some(url) = body["url"].as_str() else {
                return V1Reply::Answer(refused(400, "'url' must be a string"));
            };
            outcome_answer(session.set_work_link(&id, url), sse, scope.as_deref())
        }
        ["api", "v1", "pages", raw_id, "keep"] => {
            let id = decode_path(raw_id);
            outcome_answer(session.keep(&id), sse, scope.as_deref())
        }
        ["api", "v1", "pages", raw_id, "put-back"] => {
            let id = decode_path(raw_id);
            outcome_answer(session.put_back(&id), sse, scope.as_deref())
        }
        ["api", "v1", "pages", raw_id, "confirm-label"] => {
            let id = decode_path(raw_id);
            let other = match body.get("other") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) if !s.trim().is_empty() => Some(s.as_str()),
                Some(Value::String(_)) => return V1Reply::Answer(refused(400, "'other' must be a non-empty string")),
                Some(_) => return V1Reply::Answer(refused(400, "'other' must be a string")),
            };
            let res = match other {
                Some(other) => session.confirm_link_label(&id, other),
                None => session.confirm_label(&id),
            };
            outcome_answer(res, sse, scope.as_deref())
        }
        ["api", "v1", "capture"] => {
            let cap = capture::Capture::from_json(body);
            let mut draft = body.clone();
            draft["action"] = Value::String("capture".into());
            match save::write_detailed(session.library_mut(), &state_dir, &draft, |lib| capture::capture(lib, &cap)) {
                SyncedWrite::Done { change, id, sync_outcome } => {
                    let mut outcome = session.record_change(change, id);
                    if let Some(sync_out) = sync_outcome {
                        outcome.events.push(LibraryEvent::SyncStatus { outcome: sync_out });
                    }
                    sse.broadcast(scope.as_deref(), &outcome.events);
                    Answer::json(200, serde_json::to_value(outcome).unwrap_or_else(|_| json!({})))
                }
                SyncedWrite::Exists { id, title } => Answer::json(200, json!({ "exists": { "id": id, "title": title }, "words": format!("already in the library: {title}") })),
                SyncedWrite::Refused(why) => refused(422, why),
                SyncedWrite::Draft { name, why } => Answer::json(409, json!({ "words": save::COULDNT_SAVE, "why": why, "page": format!("/draft/{name}") })),
            }
        }
        ["api", "v1", "undo"] => outcome_answer(session.undo(), sse, scope.as_deref()),
        _ => refused(404, "there's no such endpoint"),
    };
    V1Reply::Answer(ans)
}

fn post_agent_or_chat(app: &mut AppState, segs: &[&str], query: &str, body: &Value, sse: &SseHub) -> V1Reply {
    if !app.local {
        return V1Reply::Answer(refused(403, "Agents and chat are disabled in paired/remote mode; use `delve serve --local`"));
    }
    let dry_run = body["dry_run"].as_bool().unwrap_or(false);
    let is_chat = segs == ["api", "v1", "chat"];
    let local_mode = crate::plugin::is_local_mode();
    if !dry_run {
        if !app.allow_agents {
            return V1Reply::Answer(refused(403, "Live agent and chat runs are off by default; restart `delve serve --local` with --allow-agents (or pass \"dry_run\": true)"));
        }
        if !is_chat && local_mode {
            return V1Reply::Answer(refused(403, "DELVE_LOCAL is set: live agent and chat calls are blocked"));
        }
        if !is_chat && body["confirm"].as_bool() != Some(true) {
            return V1Reply::Answer(refused(400, "Live agent runs spend money at list price; pass \"confirm\": true to start"));
        }
    }

    let scope = match app.resolve_scope(query) {
        Ok(scope) => scope,
        Err(ans) => return V1Reply::Answer(ans),
    };
    let session = match app.poll_scope(scope.as_deref(), sse) {
        Ok(s) => s,
        Err((status, msg)) => return V1Reply::Answer(refused(status, msg)),
    };

    match segs {
        ["api", "v1", "agents", "expand"] => {
            let Some(id) = body["id"].as_str().filter(|s| !s.is_empty()) else {
                return V1Reply::Answer(refused(400, "'id' must be a non-empty string"));
            };
            let Some(title) = session.library().graph().get(id).map(|t| t.title.clone()) else {
                return V1Reply::Answer(refused(404, format!("there is no thought '{id}'")));
            };
            let model = match resolve_agent_model(body["model"].as_str(), RunMode::Expand.lock()) {
                Ok(m) => m,
                Err(why) => return V1Reply::Answer(refused(400, why)),
            };
            if dry_run {
                return match agents::dry_run(session.dir(), RunMode::Expand, "", id, &title, &model) {
                    Ok(preview) => V1Reply::Answer(Answer::json(200, json!({ "dry_run": true, "mode": "expand", "id": id, "model": model.name(), "preview": preview }))),
                    Err(why) => V1Reply::Answer(refused(422, why)),
                };
            }
            session.agents_mut().poll();
            match session.agents_mut().start_expand_on(&model, id, &title) {
                Ok(run_id) => V1Reply::Answer(Answer::json(200, json!({ "run_id": run_id, "mode": "expand", "id": id, "model": model.name() }))),
                Err(why) => V1Reply::Answer(refused(422, why)),
            }
        }
        ["api", "v1", "agents", "ask"] => {
            let Some(id) = body["id"].as_str().filter(|s| !s.is_empty()) else {
                return V1Reply::Answer(refused(400, "'id' must be a non-empty string"));
            };
            let Some(question) = body["question"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                return V1Reply::Answer(refused(400, "'question' must be a non-empty string"));
            };
            let Some(title) = session.library().graph().get(id).map(|t| t.title.clone()) else {
                return V1Reply::Answer(refused(404, format!("there is no thought '{id}'")));
            };
            let mode = RunMode::Ask { question: question.to_string() };
            let model = match resolve_agent_model(body["model"].as_str(), mode.lock()) {
                Ok(m) => m,
                Err(why) => return V1Reply::Answer(refused(400, why)),
            };
            if dry_run {
                return match agents::dry_run(session.dir(), mode, "", id, &title, &model) {
                    Ok(preview) => V1Reply::Answer(Answer::json(200, json!({ "dry_run": true, "mode": "ask", "id": id, "question": question, "model": model.name(), "preview": preview }))),
                    Err(why) => V1Reply::Answer(refused(422, why)),
                };
            }
            session.agents_mut().poll();
            match session.agents_mut().start_ask_on(&model, question, id, &title) {
                Ok(run_id) => V1Reply::Answer(Answer::json(200, json!({ "run_id": run_id, "mode": "ask", "id": id, "question": question, "model": model.name() }))),
                Err(why) => V1Reply::Answer(refused(422, why)),
            }
        }
        ["api", "v1", "agents", "garden"] => {
            let model = match resolve_agent_model(body["model"].as_str(), RunMode::Garden.lock()) {
                Ok(m) => m,
                Err(why) => return V1Reply::Answer(refused(400, why)),
            };
            let brief = garden_brief(session.library().graph(), session.dir());
            if dry_run {
                return match agents::dry_run_garden(session.dir(), &brief, &model) {
                    Ok(preview) => V1Reply::Answer(Answer::json(200, json!({ "dry_run": true, "mode": "garden", "model": model.name(), "preview": preview }))),
                    Err(why) => V1Reply::Answer(refused(422, why)),
                };
            }
            session.agents_mut().poll();
            match session.agents_mut().start_garden_on(&model, &brief) {
                Ok(run_id) => V1Reply::Answer(Answer::json(200, json!({ "run_id": run_id, "mode": "garden", "model": model.name() }))),
                Err(why) => V1Reply::Answer(refused(422, why)),
            }
        }
        ["api", "v1", "chat"] => {
            let Some(at) = body["at"].as_str().filter(|s| !s.is_empty()) else {
                return V1Reply::Answer(refused(400, "'at' must be a non-empty page ID"));
            };
            let Some(message) = body["message"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                return V1Reply::Answer(refused(400, "'message' must be a non-empty string"));
            };
            let graph = session.library().graph();
            if graph.get(at).is_none() {
                return V1Reply::Answer(refused(404, format!("there is no page '{at}'")));
            }
            let select = body["select"].as_str().filter(|s| !s.is_empty());
            if let Some(sel) = select.filter(|id| graph.get(id).is_none()) {
                return V1Reply::Answer(refused(404, format!("there is no page '{sel}' to select")));
            }
            let registry = models::ModelRegistry::load();
            let model = match body["model"].as_str().filter(|s| !s.is_empty()) {
                Some(name) => match ModelId::parse_for_with_registry(name, models::Mode::Chat, &registry) {
                    Ok(m) => m,
                    Err(why) => return V1Reply::Answer(refused(400, why)),
                },
                None => navigator::default_model(),
            };
            if !dry_run && local_mode && registry.requires_network(&model) {
                return V1Reply::Answer(refused(403, "DELVE_LOCAL is set: live agent and chat calls requiring network are blocked"));
            }
            if let Some(why) = models::refusal_for_model_with_local(&model, models::Mode::Chat, &registry, !dry_run && local_mode) {
                return V1Reply::Answer(refused(400, why));
            }
            let mut chat = Chat::with_model(session.dir().to_path_buf(), model.clone());
            let call = chat.send(message, graph, at, select, &[]);
            if dry_run {
                let preview = describe_chat_call(&call, &model, &registry);
                return V1Reply::Answer(Answer::json(
                    200,
                    json!({
                        "dry_run": true,
                        "at": at,
                        "model": model.name(),
                        "instructions": call.instructions,
                        "context": call.context,
                        "preview": preview,
                    }),
                ));
            }
            V1Reply::StreamChat(Box::new(ChatLaunch {
                call,
                model,
                registry,
                chat,
                graph: graph.clone(),
                focus: at.to_string(),
            }))
        }
        _ => V1Reply::Answer(refused(404, "there's no such agent endpoint")),
    }
}

fn resolve_agent_model(name: Option<&str>, mode: models::Mode) -> Result<ModelId, String> {
    let registry = models::ModelRegistry::load();
    let model = match name.filter(|s| !s.is_empty()) {
        Some(raw) => ModelId::parse_for_with_registry(raw, mode, &registry)?,
        None => ModelId::research(),
    };
    if let Some(why) = models::refusal_for_model(&model, mode, &registry) {
        return Err(why);
    }
    Ok(model)
}

fn garden_brief(graph: &Graph, dir: &Path) -> String {
    let now = crate::clock::wall_time();
    let added = sync::pages_added(dir, now - health::WEEK).map(health::first_added);
    health::health(graph, now, added.as_deref()).garden_lines().join("\n")
}

fn describe_chat_call(call: &Call, model: &ModelId, registry: &models::ModelRegistry) -> String {
    let mut out = format!("Model: {}\n", model.name());
    if model.backend == models::Backend::Custom {
        if let Some(backend) = registry.get(model.backend_word()) {
            match backend.kind {
                models::CustomBackendKind::OpenAi | models::CustomBackendKind::Ollama => {
                    if let Some(url) = backend.chat_completions_url() {
                        out.push_str(&format!("Endpoint: {url}\n"));
                    }
                    if let Some(env_name) = &backend.api_key_env {
                        let state = if backend.api_key_set() == Some(true) { "set" } else { "unset" };
                        out.push_str(&format!("Auth: env {env_name} ({state})\n"));
                    }
                }
                models::CustomBackendKind::Cli => {
                    if let Ok(argv) = models::cli_adapter::resolved_argv(backend, model) {
                        out.push_str(&format!("Argv: {:?}\n", argv));
                    }
                }
            }
        }
    }
    out.push_str(&format!(
        "\n--- instructions ---\n{}\n\n--- page context ---\n{}\n--- chat ---\n",
        call.instructions,
        call.context
    ));
    for turn in &call.transcript {
        let who = match &turn.who {
            Who::User => "You".to_string(),
            Who::Model(m) => m.name(),
            Who::Note => "Delve".to_string(),
        };
        out.push_str(&format!("{who}: {}\n", turn.text));
    }
    out
}
