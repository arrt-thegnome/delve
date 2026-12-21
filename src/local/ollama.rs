//! Ollama's embedding call over plain loopback HTTP, through the chat
//! adapter's own HTTP pieces (`models::openai::http_call`).

use std::time::Duration;

use serde_json::{json, Value};

use super::Embedder;
use crate::config::Config;
use crate::models::openai::{error_words, http_call, HttpFail};
use crate::models::registry::{validate_endpoint, DEFAULT_OLLAMA_ENDPOINT};

/// How long the up check waits.
const CHECK: Duration = Duration::from_secs(3);
/// How long one batch may take (a cold model loads first).
const EMBED: Duration = Duration::from_secs(300);

/// The endpoint: the first `[models.<id>] kind = "ollama"` entry's (by
/// id), else Ollama's default. Written for chat (`…/v1` or
/// `…/v1/chat/completions`, as `chat_completions_url` takes it), it's the
/// same Ollama: its root is what `/api/…` hangs off.
pub fn endpoint(config: &Config) -> String {
    let written = config.models.values().find(|m| m.kind.eq_ignore_ascii_case("ollama")).and_then(|m| m.endpoint.clone()).unwrap_or_else(|| DEFAULT_OLLAMA_ENDPOINT.to_string());
    let root = written.trim().trim_end_matches('/');
    let root = root.strip_suffix("/chat/completions").unwrap_or(root).trim_end_matches('/');
    root.strip_suffix("/v1").unwrap_or(root).trim_end_matches('/').to_string()
}

/// An Ollama model on a loopback endpoint.
#[derive(Debug, Clone)]
pub struct Ollama {
    pub endpoint: String,
    pub model: String,
}

impl Ollama {
    /// Refuses, in words, an endpoint that isn't loopback `http://`: page
    /// text never leaves the machine.
    pub fn new(endpoint: &str, model: &str) -> Result<Ollama, String> {
        let endpoint = endpoint.trim().trim_end_matches('/');
        let refuse = || format!("Search by meaning uses only an Ollama on this machine (http://127.0.0.1 or localhost), so no page text leaves it; the configured endpoint is {endpoint}.");
        let loopback = validate_endpoint(endpoint).map_err(|e| format!("The Ollama endpoint {endpoint} can't be used: {e}."))?;
        if !loopback || !endpoint.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://")) {
            return Err(refuse());
        }
        Ok(Ollama { endpoint: endpoint.to_string(), model: model.to_string() })
    }

    fn call(&self, method: &str, path: &str, body: Option<&[u8]>, timeout: Duration) -> Result<(u16, String), String> {
        http_call(&format!("{}{path}", self.endpoint), method, body, timeout).map_err(|fail| match fail {
            HttpFail::Connect(_) => self.not_running(),
            HttpFail::Other(why) => format!("Ollama at {} answered badly: {why}.", self.endpoint),
        })
    }

    fn not_running(&self) -> String {
        format!("Ollama isn't running at {}: start it with `ollama serve` or its service.", self.endpoint)
    }
}

impl Embedder for Ollama {
    fn model(&self) -> &str {
        &self.model
    }

    fn ready(&self) -> Result<(), String> {
        self.up_and_pulled()
    }

    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        let body = serde_json::to_vec(&json!({ "model": self.model, "input": texts, "truncate": true })).unwrap_or_default();
        let (status, reply) = self.call("POST", "/api/embed", Some(&body), EMBED)?;
        if status != 200 {
            return Err(format!("Ollama couldn't embed with {}: {}.", self.model, error_words(&reply).trim_end_matches('.')));
        }
        parse_embed_reply(&reply, texts.len()).map_err(|e| format!("Ollama's reply for {}: {e}", self.model))
    }
}

/// `/api/embed`'s reply body as vectors, `count` of one length.
pub fn parse_embed_reply(body: &str, count: usize) -> Result<Vec<Vec<f32>>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("not JSON ({e})"))?;
    if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
        return Err(err.as_str().map(str::to_string).unwrap_or_else(|| err.to_string()));
    }
    let list = v["embeddings"].as_array().ok_or("no embeddings in the reply")?;
    if list.len() != count {
        return Err(format!("{} vectors for {count} texts", list.len()));
    }
    let vectors: Vec<Vec<f32>> = list.iter().map(|e| e.as_array().map(|n| n.iter().map(|x| x.as_f64().unwrap_or(f64::NAN) as f32).collect()).unwrap_or_default()).collect();
    let dims = vectors.first().map_or(0, Vec::len);
    if dims == 0 || vectors.iter().any(|v| v.len() != dims || v.iter().any(|x| !x.is_finite())) {
        return Err("vectors of mixed length, empty or not numbers".into());
    }
    Ok(vectors)
}

impl Ollama {
    /// Up (`/api/version`), then the model pulled (`/api/tags`): the ready
    /// check of both the embedding and the chat model.
    pub(crate) fn up_and_pulled(&self) -> Result<(), String> {
        let (status, _) = self.call("GET", "/api/version", None, CHECK)?;
        if status != 200 {
            return Err(self.not_running());
        }
        let (_, body) = self.call("GET", "/api/tags", None, CHECK)?;
        let tags: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let names = tags["models"].as_array().into_iter().flatten().filter_map(|m| m["name"].as_str());
        let wanted = |name: &str| name == self.model || (!self.model.contains(':') && name.strip_suffix(":latest") == Some(self.model.as_str()));
        if !names.into_iter().any(wanted) {
            return Err(format!("Ollama has no model {0}: run `ollama pull {0}`.", self.model));
        }
        Ok(())
    }

    /// One call to Ollama, its failures in words (the chat call's too).
    pub(crate) fn post(&self, path: &str, body: &[u8], timeout: Duration) -> Result<(u16, String), String> {
        self.call("POST", path, Some(body), timeout)
    }
}
