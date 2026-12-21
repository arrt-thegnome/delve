//! Tests' stand-ins for Ollama: a fake embedder with fixed vectors, and a
//! loopback server that answers with canned bytes. `pub` (doc-hidden), as
//! `testdir` is, so the program's tests use them too.

use std::cell::{Cell, RefCell};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::{text_hash, Chat, Embedder};

/// Vectors from a table: a text holding a key gets its vector; any other
/// text one made from its hash.
#[doc(hidden)]
pub struct Fake {
    pub name: String,
    pub table: Vec<(String, Vec<f32>)>,
    /// Texts sent, in order.
    pub sent: RefCell<Vec<String>>,
    pub calls: Cell<usize>,
}

impl Fake {
    pub fn new(name: &str, table: &[(&str, [f32; 3])]) -> Fake {
        Fake { name: name.into(), table: table.iter().map(|(k, v)| (k.to_string(), v.to_vec())).collect(), sent: RefCell::default(), calls: Cell::new(0) }
    }

    pub fn vector(&self, text: &str) -> Vec<f32> {
        if let Some((_, v)) = self.table.iter().find(|(k, _)| text.contains(k.as_str())) {
            return v.clone();
        }
        let h = text_hash(text);
        (0..3).map(|i| ((h >> (i * 16)) & 0xffff) as f32 / 65535.0 - 0.5).collect()
    }
}

impl Embedder for Fake {
    fn model(&self) -> &str {
        &self.name
    }

    fn ready(&self) -> Result<(), String> {
        Ok(())
    }

    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        self.calls.set(self.calls.get() + 1);
        self.sent.borrow_mut().extend(texts.iter().map(|t| t.to_string()));
        Ok(texts.iter().map(|t| self.vector(t)).collect())
    }
}

/// A server on `127.0.0.1:0` answering each request whose path starts with
/// a key with its bytes (404 otherwise). Gives the port and the request
/// lines it got.
#[doc(hidden)]
pub fn serve(replies: Vec<(&'static str, Vec<u8>)>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let port = listener.local_addr().expect("its address").port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            // The head, then the body its Content-Length gives.
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
                got.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&got).to_string();
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
                    if got.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            let text = String::from_utf8_lossy(&got).to_string();
            let line = text.lines().next().unwrap_or("").to_string();
            let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
            log.lock().unwrap().push(line);
            let reply = replies.iter().find(|(p, _)| path.starts_with(p)).map(|(_, r)| r.clone()).unwrap_or_else(|| reply(404, "{\"error\":\"not found\"}"));
            let _ = stream.write_all(&reply);
        }
    });
    (port, seen)
}

/// A chat model that answers from a table: the first key the prompt holds
/// gets its answer, else `default`. Clones share `calls`, so a test keeps
/// one and hands the other over.
#[doc(hidden)]
#[derive(Clone, Default)]
pub struct FakeChat {
    pub name: String,
    pub table: Vec<(String, String)>,
    pub default: String,
    /// (system, user) of each call, in order.
    pub calls: Rc<RefCell<Vec<(String, String)>>>,
    /// `shaped`'s replies: the first key the prompt holds ("" is in any),
    /// else an empty one.
    pub shaped: Vec<(String, Result<String, String>)>,
    /// (system, user, schema) of each `shaped` call, in order.
    pub shaped_calls: Rc<RefCell<Vec<(String, String, Value)>>>,
}

impl FakeChat {
    pub fn new(name: &str, default: &str) -> FakeChat {
        FakeChat { name: name.into(), default: default.into(), ..FakeChat::default() }
    }
}

impl Chat for FakeChat {
    fn model(&self) -> &str {
        &self.name
    }

    fn ready(&self) -> Result<(), String> {
        Ok(())
    }

    fn answer(&self, system: &str, user: &str) -> Result<String, String> {
        self.calls.borrow_mut().push((system.to_string(), user.to_string()));
        let found = self.table.iter().find(|(k, _)| user.contains(k.as_str()));
        Ok(found.map_or(self.default.clone(), |(_, a)| a.clone()))
    }

    fn shaped(&self, system: &str, user: &str, schema: &Value) -> Result<String, String> {
        self.shaped_calls.borrow_mut().push((system.to_string(), user.to_string(), schema.clone()));
        self.shaped.iter().find(|(k, _)| user.contains(k.as_str())).map_or(Ok(String::new()), |(_, r)| r.clone())
    }
}

/// A plain HTTP reply with a JSON body.
#[doc(hidden)]
pub fn reply(status: u16, body: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).into_bytes()
}

/// The same, sent in two chunks.
#[doc(hidden)]
pub fn chunked(status: u16, body: &str) -> Vec<u8> {
    let (a, b) = body.split_at(body.len() / 2);
    format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{a}\r\n{:x}\r\n{b}\r\n0\r\n\r\n", a.len(), b.len()).into_bytes()
}
