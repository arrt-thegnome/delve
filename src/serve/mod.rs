//! `delve serve`: shared HTTP+JSON server for `/api/v1/`, live SSE
//! `/api/v1/events`, `--local`/`--cors`/`--ui-dir`, `?library=<slug>`,
//! OpenAPI 3.1, and the paired phone app (`/api/*` + built-in PWA).

pub mod auth;
pub mod body;
pub mod capture;
pub mod cli;
mod http;
mod legacy;
pub mod openapi;
pub mod pages;
pub mod save;
pub mod sse;
mod v1;

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::net::{SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tiny_http::{Method, Request, Server};

use crate::config::valid_library_slug;
use crate::serve::http::{header_of, matching_cors, send_answer, stream_sse};
use crate::serve::sse::{SseHub, DEFAULT_KEEPALIVE};
use crate::serve::v1::V1Reply;
use crate::session::Session;
use crate::sync;

pub use cli::run_cli;
pub(crate) use http::{decode_path, Answer};
pub use http::query_value;

/// At most this many finds come back by default.
pub const FIND_LIMIT: usize = 30;
/// Largest request body accepted (256 KiB).
const BODY_MAX: u64 = 256 * 1024;
/// Reads pull at most this often, matching the desktop window's pull interval.
const READ_PULL_EVERY: Duration = sync::PULL_EVERY;
/// Background SSE poller cadence while at least one SSE subscriber is connected.
const SSE_POLL_EVERY: Duration = Duration::from_millis(400);

/// Server configuration for both `delve serve` and `delve-web`.
#[derive(Debug, Clone)]
pub struct Config {
    /// `ADDR:PORT`; defaults to `127.0.0.1:8790`.
    pub listen: String,
    /// Additional origins whose writes are accepted (e.g. `https://delve.example.com`).
    pub origins: Vec<String>,
    /// Allowed browser CORS origins (`--cors`), validated (`http(s)://`, no `*`).
    pub cors: Vec<String>,
    /// Primary library directory.
    pub library: PathBuf,
    /// Named `[libraries]` slugs from `config.toml` for `?library=<slug>`.
    pub libraries: BTreeMap<String, PathBuf>,
    /// Pairing/session hashes and kept drafts.
    pub state: PathBuf,
    /// Agent runs folder (what Put back reads copies from).
    pub agents: PathBuf,
    /// Loopback-only unauthenticated mode (`--local`).
    pub local: bool,
    /// Optional custom static UI directory (`--ui-dir`).
    pub ui_dir: Option<PathBuf>,
    /// Explicit opt-in for live `/api/v1/agents/*` and `/api/v1/chat` in `--local` mode.
    pub allow_agents: bool,
}

/// A running server handle.
pub struct Running {
    addr: SocketAddr,
    server: Arc<Server>,
    stop_flag: Arc<AtomicBool>,
    sse: Arc<SseHub>,
    thread: Option<JoinHandle<()>>,
    poller: Option<JoinHandle<()>>,
}

impl Running {
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The server's own origin (`http://ADDR:PORT`).
    pub fn origin(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Waits for the server to stop (returns an error if it stopped unexpectedly).
    pub fn wait(mut self) -> Result<(), String> {
        if let Some(thread) = self.thread.take() {
            thread.join().map_err(|_| "the server's thread stopped".to_string())?;
        }
        self.stop_flag.store(true, Ordering::SeqCst);
        self.sse.shutdown();
        if let Some(poller) = self.poller.take() {
            let _ = poller.join();
        }
        Err("the server stopped answering".into())
    }

    pub fn stop(mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        self.sse.shutdown();
        self.server.unblock();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        if let Some(poller) = self.poller.take() {
            let _ = poller.join();
        }
    }
}

/// Validates a `--cors` origin: requires `http://` or `https://` with a host,
/// and rejects wildcards (`*`).
pub fn validate_cors_origin(raw: &str) -> Result<String, String> {
    let origin = raw.trim().trim_end_matches('/').to_string();
    if origin.contains('*') {
        return Err(format!("--cors refuses wildcard origins ('*'): got {raw}"));
    }
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
        .ok_or_else(|| format!("--cors needs an http:// or https:// origin (got {raw})"))?;
    if rest.is_empty() || rest.contains('/') || rest.contains(char::is_whitespace) {
        return Err(format!("--cors origin must be scheme://host[:port] with no path (got {raw})"));
    }
    Ok(origin)
}

fn ensure_loopback_target(listen: &str) -> Result<(), String> {
    if let Ok(addr) = listen.parse::<SocketAddr>() {
        if !addr.ip().is_loopback() {
            return Err(format!("--local only binds to a loopback address (like 127.0.0.1:8790), refusing {listen}"));
        }
        return Ok(());
    }
    let addrs: Vec<SocketAddr> = listen
        .to_socket_addrs()
        .map_err(|e| format!("can't resolve --listen {listen}: {e}"))?
        .collect();
    if addrs.is_empty() || addrs.iter().any(|a| !a.ip().is_loopback()) {
        return Err(format!("--local only binds to a loopback address (like 127.0.0.1:8790), refusing {listen}"));
    }
    Ok(())
}

/// Starts the HTTP server on its own threads.
pub fn start(config: Config) -> Result<Running, String> {
    auth::ensure_state(&config.state)?;
    if !config.library.is_dir() {
        return Err(format!("no library folder at {}", config.library.display()));
    }
    let mut cors = Vec::with_capacity(config.cors.len());
    for raw in &config.cors {
        cors.push(validate_cors_origin(raw)?);
    }
    let ui_dir = match &config.ui_dir {
        Some(dir) => {
            let canon = fs::canonicalize(dir).map_err(|e| format!("can't open --ui-dir {}: {e}", dir.display()))?;
            if !canon.is_dir() {
                return Err(format!("--ui-dir {} is not a directory", dir.display()));
            }
            Some(canon)
        }
        None => None,
    };
    if config.local {
        ensure_loopback_target(&config.listen)?;
    }

    let server = Server::http(&config.listen).map_err(|e| format!("can't listen on {}: {e}", config.listen))?;
    let addr = server.server_addr().to_ip().ok_or("not listening on an IP address")?;
    if config.local && !addr.ip().is_loopback() {
        return Err(format!("--local bound non-loopback address {addr}, refusing"));
    }

    let server = Arc::new(server);
    let default_library = fs::canonicalize(&config.library).unwrap_or_else(|_| config.library.clone());
    let default_session = Session::open_with_agents(&default_library, &config.agents);
    let mut origins: Vec<String> = config.origins.iter().map(|o| o.trim_end_matches('/').to_string()).collect();
    origins.push(format!("http://{addr}"));
    if addr.ip().is_loopback() {
        origins.push(format!("http://localhost:{}", addr.port()));
    }

    let state = Arc::new(Mutex::new(AppState {
        sessions: Sessions {
            default_session,
            configured: config.libraries,
            named: BTreeMap::new(),
            agents_root: config.agents,
        },
        state: config.state,
        origins,
        cors,
        local: config.local,
        ui_dir,
        allow_agents: config.allow_agents,
        last_pull: BTreeMap::new(),
    }));
    let sse = Arc::new(SseHub::new());
    let stop_flag = Arc::new(AtomicBool::new(false));

    // Background SSE poller: only polls active sessions while >= 1 SSE client is open.
    let poll_state = Arc::clone(&state);
    let poll_sse = Arc::clone(&sse);
    let poll_stop = Arc::clone(&stop_flag);
    let poller = std::thread::spawn(move || {
        let mut last_poll = Instant::now();
        while !poll_stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
            if poll_stop.load(Ordering::Relaxed) || !poll_sse.has_subscribers() {
                continue;
            }
            if last_poll.elapsed() < SSE_POLL_EVERY {
                continue;
            }
            last_poll = Instant::now();
            let (want_default, want_named) = poll_sse.subscribed_scopes();
            let mut app = poll_state.lock().unwrap_or_else(|e| e.into_inner());
            if want_default {
                let events = app.sessions.default_session.poll_changes();
                poll_sse.broadcast(None, &events);
            }
            for slug in want_named {
                if let Some(session) = app.sessions.named.get_mut(&slug) {
                    let events = session.poll_changes();
                    poll_sse.broadcast(Some(&slug), &events);
                }
            }
        }
    });

    let serving = Arc::clone(&server);
    let req_state = Arc::clone(&state);
    let req_sse = Arc::clone(&sse);
    let thread = std::thread::spawn(move || {
        while let Ok(request) = serving.recv() {
            let st = Arc::clone(&req_state);
            let hub = Arc::clone(&req_sse);
            let answered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || handle_request(request, &st, &hub)));
            if answered.is_err() {
                eprintln!("delve serve: a request failed inside the server (see the message above); still serving");
                if let Ok(mut app) = req_state.lock() {
                    app.sessions.default_session.library_mut().reload();
                }
            }
        }
    });

    Ok(Running { addr, server, stop_flag, sse, thread: Some(thread), poller: Some(poller) })
}

/// A new one-time pairing link on `origin`, its token's hash kept in `state`.
pub fn pair(state: &Path, origin: &str) -> Result<String, String> {
    auth::pair(state, origin)
}

/// Drops the pairing link and every session.
pub fn reset(state: &Path) -> Result<(), String> {
    auth::reset(state)
}

pub(crate) struct Sessions {
    pub default_session: Session,
    pub configured: BTreeMap<String, PathBuf>,
    pub named: BTreeMap<String, Session>,
    pub agents_root: PathBuf,
}

impl Sessions {
    pub fn get_mut(&mut self, scope: Option<&str>) -> Result<&mut Session, (u16, String)> {
        let Some(slug) = scope else {
            return Ok(&mut self.default_session);
        };
        if !valid_library_slug(slug) {
            return Err((400, format!("'{slug}' isn't a valid library slug (use a-z, 0-9, _ and -)")));
        }
        if !self.named.contains_key(slug) {
            let Some(path) = self.configured.get(slug).cloned() else {
                return Err((404, format!("unknown library '{slug}' (not in [libraries] in config.toml)")));
            };
            if !path.is_dir() {
                return Err((404, format!("library '{slug}' folder does not exist")));
            }
            let canonical = fs::canonicalize(&path).unwrap_or(path);
            let session = Session::open_with_agents(&canonical, &self.agents_root);
            self.named.insert(slug.to_string(), session);
        }
        Ok(self.named.get_mut(slug).expect("inserted above"))
    }

    pub fn libraries_json(&self) -> Value {
        let list: Vec<Value> = self
            .configured
            .keys()
            .map(|slug| json!({ "slug": slug, "loaded": self.named.contains_key(slug) }))
            .collect();
        json!({
            "default_loaded": true,
            "default": { "loaded": true, "page_count": self.default_session.library().page_count() },
            "libraries": list,
        })
    }
}

pub(crate) struct AppState {
    pub sessions: Sessions,
    pub state: PathBuf,
    pub origins: Vec<String>,
    pub cors: Vec<String>,
    pub local: bool,
    pub ui_dir: Option<PathBuf>,
    pub allow_agents: bool,
    pub last_pull: BTreeMap<Option<String>, Instant>,
}

struct ReqMeta<'a> {
    method: &'a Method,
    path: &'a str,
    query: &'a str,
    origin: Option<&'a str>,
    cookie: Option<&'a str>,
    body: Option<&'a str>,
}

fn handle_request(mut request: Request, state: &Arc<Mutex<AppState>>, sse: &Arc<SseHub>) {
    let url = request.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    let path = path.to_string();
    let query = query.to_string();
    let method = request.method().clone();
    let req_origin = header_of(&request, "Origin").map(str::to_string);
    let req_cookie = header_of(&request, "Cookie").map(str::to_string);

    // Handle CORS preflight OPTIONS without blocking or leaking library data.
    if method == Method::Options {
        let cors_match = {
            let app = state.lock().unwrap_or_else(|e| e.into_inner());
            matching_cors(&app.cors, req_origin.as_deref()).map(str::to_string)
        };
        send_answer(request, Answer::empty(204), cors_match.as_deref(), true);
        return;
    }

    // Live SSE `/api/v1/events`: hand off to a dedicated thread so REST stays unblocked.
    if method == Method::Get && path == "/api/v1/events" {
        let (cors_match, sub_result) = {
            let mut app = state.lock().unwrap_or_else(|e| e.into_inner());
            let cors_match = matching_cors(&app.cors, req_origin.as_deref()).map(str::to_string);
            if !app.is_authorized(req_cookie.as_deref()) {
                drop(app);
                send_answer(request, Answer::json(403, json!({ "refused": "Not paired" })), cors_match.as_deref(), false);
                return;
            }
            let scope = match app.resolve_scope(&query) {
                Ok(s) => s,
                Err(ans) => {
                    drop(app);
                    send_answer(request, ans, cors_match.as_deref(), false);
                    return;
                }
            };
            // Ensure named library session is opened so the background poller watches it.
            if let Err((status, msg)) = app.sessions.get_mut(scope.as_deref()) {
                drop(app);
                send_answer(request, Answer::json(status, json!({ "refused": msg })), cors_match.as_deref(), false);
                return;
            }
            (cors_match, sse.subscribe(scope, DEFAULT_KEEPALIVE))
        };
        match sub_result {
            Some(stream) => {
                std::thread::spawn(move || {
                    stream_sse(request, stream, cors_match.as_deref());
                });
            }
            None => {
                send_answer(request, Answer::json(503, json!({ "refused": "too many concurrent SSE subscribers" })), cors_match.as_deref(), false);
            }
        }
        return;
    }

    // Read POST body before taking the state mutex (if POST).
    let post_body = if method == Method::Post {
        let mut text = String::new();
        if request.as_reader().take(BODY_MAX).read_to_string(&mut text).is_err() {
            let cors_match = {
                let app = state.lock().unwrap_or_else(|e| e.into_inner());
                matching_cors(&app.cors, req_origin.as_deref()).map(str::to_string)
            };
            send_answer(request, Answer::json(400, json!({ "refused": "That request couldn't be read" })), cors_match.as_deref(), false);
            return;
        }
        Some(text)
    } else {
        None
    };

    let (cors_match, outcome) = {
        let mut app = state.lock().unwrap_or_else(|e| e.into_inner());
        let cors_match = matching_cors(&app.cors, req_origin.as_deref()).map(str::to_string);
        let meta = ReqMeta {
            method: &method,
            path: &path,
            query: &query,
            origin: req_origin.as_deref(),
            cookie: req_cookie.as_deref(),
            body: post_body.as_deref(),
        };
        let outcome = app.route(&meta, sse);
        (cors_match, outcome)
    };

    match outcome {
        V1Reply::Answer(ans) => send_answer(request, ans, cors_match.as_deref(), false),
        V1Reply::StreamChat(launch) => match launch.start() {
            Ok(stream) => {
                std::thread::spawn(move || {
                    stream_sse(request, stream, cors_match.as_deref());
                });
            }
            Err(why) => send_answer(request, Answer::json(422, json!({ "refused": why })), cors_match.as_deref(), false),
        },
    }
}

impl AppState {
    fn is_authorized(&self, cookie_header: Option<&str>) -> bool {
        if self.local {
            return true;
        }
        cookie_header.and_then(auth::cookie_value).is_some_and(|session| auth::known(&self.state, session))
    }

    pub(crate) fn resolve_scope(&self, query: &str) -> Result<Option<String>, Answer> {
        let Some(slug) = query_value(query, "library").filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        if !valid_library_slug(&slug) {
            return Err(Answer::json(400, json!({ "refused": format!("'{slug}' isn't a valid library slug (use a-z, 0-9, _ and -)") })));
        }
        if !self.sessions.configured.contains_key(&slug) {
            return Err(Answer::json(404, json!({ "refused": format!("unknown library '{slug}' (not in [libraries] in config.toml)") })));
        }
        Ok(Some(slug))
    }

    pub(crate) fn fresh_scope(&mut self, scope: Option<&str>) {
        let key = scope.map(str::to_string);
        if self.last_pull.get(&key).is_none_or(|at| at.elapsed() >= READ_PULL_EVERY) {
            self.last_pull.insert(key, Instant::now());
            if let Ok(session) = self.sessions.get_mut(scope) {
                let _ = session.sync(&[], "");
            }
        }
    }

    pub(crate) fn poll_scope(&mut self, scope: Option<&str>, sse: &SseHub) -> Result<&mut Session, (u16, String)> {
        let session = self.sessions.get_mut(scope)?;
        let events = session.poll_changes();
        sse.broadcast(scope, &events);
        Ok(session)
    }

    fn route(&mut self, req: &ReqMeta<'_>, sse: &SseHub) -> V1Reply {
        let method = req.method;
        let path = req.path;
        let query = req.query;
        // Open without a session: pairing link, style, and installable PWA files.
        if *method == Method::Get {
            if let Some(token) = path.strip_prefix("/pair/") {
                return V1Reply::Answer(self.pair_redeem(token));
            }
            if self.ui_dir.is_none() {
                match path {
                    "/static/style.css" => return V1Reply::Answer(Answer::file("text/css; charset=utf-8", pages::STYLE)),
                    "/manifest.webmanifest" => return V1Reply::Answer(Answer::file("application/manifest+json", pages::MANIFEST)),
                    "/sw.js" => return V1Reply::Answer(Answer::file("text/javascript; charset=utf-8", pages::SW_JS)),
                    "/offline" => return V1Reply::Answer(Answer::file("text/html; charset=utf-8", pages::OFFLINE)),
                    "/static/icon-192.png" => return V1Reply::Answer(Answer::bytes("image/png", pages::ICON_192)),
                    "/static/icon-512.png" => return V1Reply::Answer(Answer::bytes("image/png", pages::ICON_512)),
                    "/static/icon-maskable.png" => return V1Reply::Answer(Answer::bytes("image/png", pages::ICON_MASKABLE)),
                    _ => {}
                }
            }
        }

        if !self.is_authorized(req.cookie) {
            return V1Reply::Answer(if path.starts_with("/api/v1/") {
                Answer::json(403, json!({ "refused": "Not paired" }))
            } else {
                Answer::html(403, pages::not_paired())
            });
        }

        match method {
            Method::Get => {
                if path.starts_with("/api/v1/") {
                    V1Reply::Answer(v1::get(self, path, query, sse))
                } else {
                    V1Reply::Answer(legacy::get(self, path, query, sse))
                }
            }
            Method::Post => {
                if let Some(refusal) = self.check_post_origin(req.origin) {
                    return V1Reply::Answer(refusal);
                }
                let text = req.body.unwrap_or("");
                let parsed = if text.trim().is_empty() && path.starts_with("/api/v1/") {
                    Ok(json!({}))
                } else {
                    serde_json::from_str::<Value>(text)
                };
                match parsed {
                    Ok(body @ Value::Object(_)) => {
                        if path.starts_with("/api/v1/") {
                            v1::post(self, path, query, &body, sse)
                        } else {
                            V1Reply::Answer(legacy::post(self, path, &body, sse))
                        }
                    }
                    _ => V1Reply::Answer(Answer::json(400, json!({ "refused": "That request couldn't be read" }))),
                }
            }
            _ => V1Reply::Answer(Answer::json(405, json!({ "refused": "Only GET, POST and OPTIONS here" }))),
        }
    }

    fn check_post_origin(&self, req_origin: Option<&str>) -> Option<Answer> {
        let allowed = |o: &str| self.origins.iter().any(|x| x == o) || self.cors.iter().any(|x| x == o);
        if self.local {
            // Local mode allows requests without an Origin (curl, companion apps),
            // while still blocking cross-origin browser POSTs from unlisted origins.
            if let Some(origin) = req_origin {
                if !allowed(origin) {
                    return Some(Answer::json(403, json!({ "refused": format!("Cross-origin POST from '{origin}' is not allowed (pass --cors {origin})") })));
                }
            }
            return None;
        }
        if !req_origin.is_some_and(allowed) {
            return Some(Answer::json(
                400,
                json!({ "refused": format!("Writes come only from Delve's own pages, at {}. Open Delve by that address and try again", self.origins[0]) }),
            ));
        }
        None
    }

    fn pair_redeem(&mut self, token: &str) -> Answer {
        match auth::redeem(&self.state, token) {
            Ok(Some(session)) => {
                let mut answer = Answer::html(200, pages::paired());
                answer.cookie = Some(auth::set_cookie(&session));
                answer
            }
            Ok(None) => Answer::html(403, pages::not_paired()),
            Err(e) => Answer::html(500, pages::problem(&e)),
        }
    }
}

#[cfg(test)]
mod tests;
