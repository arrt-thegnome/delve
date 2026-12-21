//! Asking a local chat model (step 10.1b): Ollama's `/api/chat`, through
//! the same plain HTTP pieces as the embedding call. The model only reads:
//! it gets the rules and the pages, and gives back text.

use std::time::Duration;

use serde_json::{json, Value};

use super::Ollama;
use crate::models::openai::error_words;

/// The context window asked of Ollama, in tokens.
pub const NUM_CTX: usize = 8192;

/// How long one answer may take (a cold model loads first).
const ANSWER: Duration = Duration::from_secs(600);

/// The most tokens one shaped reply may run to: a small model can repeat
/// itself in JSON without end, and a reply cut here can't be read, so it
/// never counts as a finding.
pub(super) const SHAPED_TOKENS: usize = 2048;

/// What answers a question from pages: Ollama, or a test's fake.
pub trait Chat {
    /// The model's name.
    fn model(&self) -> &str;
    /// Ok when the model can answer now; else one sentence with the fix.
    fn ready(&self) -> Result<(), String>;
    /// The model's answer to `user` under the `system` rules.
    fn answer(&self, system: &str, user: &str) -> Result<String, String>;
    /// The same, as JSON in the shape of this schema.
    fn shaped(&self, system: &str, user: &str, schema: &Value) -> Result<String, String>;
}

impl Chat for Ollama {
    fn model(&self) -> &str {
        &self.model
    }

    /// The same check as the embedding model's: up, then pulled.
    fn ready(&self) -> Result<(), String> {
        self.up_and_pulled()
    }

    fn answer(&self, system: &str, user: &str) -> Result<String, String> {
        self.chat(&chat_body(&self.model, system, user, None))
    }

    fn shaped(&self, system: &str, user: &str, schema: &Value) -> Result<String, String> {
        self.chat(&chat_body(&self.model, system, user, Some(schema)))
    }
}

impl Ollama {
    /// One call to `/api/chat`: the reply's text, or why not.
    fn chat(&self, body: &Value) -> Result<String, String> {
        let (status, reply) = self.post("/api/chat", &serde_json::to_vec(body).unwrap_or_default(), ANSWER)?;
        if status != 200 {
            return Err(format!("Ollama couldn't answer with {}: {}.", self.model, error_words(&reply).trim_end_matches('.')));
        }
        parse_chat_reply(&reply).map_err(|e| format!("Ollama's reply from {}: {e}.", self.model))
    }
}

/// What `/api/chat` is sent: one reply, not streamed, at temperature 0,
/// and in the shape of `schema` when there is one.
pub(super) fn chat_body(model: &str, system: &str, user: &str, schema: Option<&Value>) -> Value {
    let messages = json!([{ "role": "system", "content": system }, { "role": "user", "content": user }]);
    let mut body = json!({ "model": model, "messages": messages, "stream": false, "think": false, "options": { "num_ctx": NUM_CTX, "temperature": 0 } });
    if let Some(schema) = schema {
        body["format"] = schema.clone();
        body["options"]["num_predict"] = json!(SHAPED_TOKENS);
    }
    body
}

/// `/api/chat`'s reply body as the message's text.
pub fn parse_chat_reply(body: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("not JSON ({e})"))?;
    if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
        return Err(err.as_str().map(str::to_string).unwrap_or_else(|| err.to_string()));
    }
    v["message"]["content"].as_str().map(|t| t.trim().to_string()).ok_or_else(|| "no message in the reply".to_string())
}
