//! Live SSE (`/api/v1/events`) hub and streaming chunk reader (`Read + Send`)
//! for `tiny_http`, so SSE and streaming chat never block REST requests.

use std::io::{self, Read};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::session::LibraryEvent;

/// Hard cap on concurrent `/api/v1/events` subscribers (returns 503 past cap).
pub const MAX_SSE_SUBSCRIBERS: usize = 16;

/// Default periodic keepalive comment interval so dead sockets are cleaned up.
pub const DEFAULT_KEEPALIVE: Duration = Duration::from_secs(15);

struct Subscriber {
    id: u64,
    library: Option<String>,
    tx: Sender<Vec<u8>>,
}

struct HubInner {
    next_id: u64,
    closed: bool,
    subscribers: Vec<Subscriber>,
}

/// Thread-safe SSE fan-out hub scoped by optional library slug.
pub struct SseHub {
    inner: Mutex<HubInner>,
}

impl Default for SseHub {
    fn default() -> Self {
        Self::new()
    }
}

impl SseHub {
    pub fn new() -> SseHub {
        SseHub {
            inner: Mutex::new(HubInner { next_id: 1, closed: false, subscribers: Vec::new() }),
        }
    }

    /// Registers a new SSE subscriber (scoped to `library`: `None` for default,
    /// `Some(slug)` for a named library). Returns `None` when full or closed.
    pub fn subscribe(self: &Arc<SseHub>, library: Option<String>, keepalive: Duration) -> Option<SseStream> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.closed || inner.subscribers.len() >= MAX_SSE_SUBSCRIBERS {
            return None;
        }
        let id = inner.next_id;
        inner.next_id += 1;
        let (tx, rx) = mpsc::channel();
        // Flush response headers immediately on connect.
        let _ = tx.send(b": ok\n\n".to_vec());
        inner.subscribers.push(Subscriber { id, library, tx });
        Some(SseStream { hub: Arc::clone(self), id, rx, keepalive, pending: Vec::new(), offset: 0 })
    }

    /// Sends every event to matching subscribers, pruning any disconnected ones.
    pub fn broadcast(&self, library: Option<&str>, events: &[LibraryEvent]) {
        if events.is_empty() {
            return;
        }
        let mut payload = Vec::new();
        for ev in events {
            payload.extend_from_slice(format_library_event(ev).as_bytes());
        }
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.subscribers.retain(|sub| {
            if sub.library.as_deref() != library {
                return true;
            }
            sub.tx.send(payload.clone()).is_ok()
        });
    }

    pub fn has_subscribers(&self) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        !inner.subscribers.is_empty()
    }

    pub fn subscriber_count(&self) -> usize {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.subscribers.len()
    }

    /// Returns `(default_subscribed, distinct_named_slugs_subscribed)`.
    pub fn subscribed_scopes(&self) -> (bool, Vec<String>) {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut default_sub = false;
        let mut named = Vec::new();
        for sub in &inner.subscribers {
            match &sub.library {
                None => default_sub = true,
                Some(slug) if !named.contains(slug) => named.push(slug.clone()),
                Some(_) => {}
            }
        }
        (default_sub, named)
    }

    /// Closes all active subscribers (used on server shutdown).
    pub fn shutdown(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.closed = true;
        inner.subscribers.clear();
    }

    fn remove(&self, id: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.subscribers.retain(|s| s.id != id);
    }
}

/// `Read + Send` adapter for `tiny_http::Response` backed by an `mpsc::Receiver`.
/// Removes itself from [`SseHub`] immediately on drop.
pub struct SseStream {
    hub: Arc<SseHub>,
    id: u64,
    rx: Receiver<Vec<u8>>,
    keepalive: Duration,
    pending: Vec<u8>,
    offset: usize,
}

impl Drop for SseStream {
    fn drop(&mut self) {
        self.hub.remove(self.id);
    }
}

impl Read for SseStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.offset < self.pending.len() {
            return Ok(drain_pending(&mut self.pending, &mut self.offset, buf));
        }
        loop {
            match self.rx.recv_timeout(self.keepalive) {
                Ok(chunk) if chunk.is_empty() => continue,
                Ok(chunk) => {
                    self.pending = chunk;
                    self.offset = 0;
                    return Ok(drain_pending(&mut self.pending, &mut self.offset, buf));
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.pending = b": keepalive\n\n".to_vec();
                    self.offset = 0;
                    return Ok(drain_pending(&mut self.pending, &mut self.offset, buf));
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(0),
            }
        }
    }
}

/// Standalone `Read + Send` chunk stream (used for streaming `/api/v1/chat`).
pub struct ChunkStream {
    rx: Receiver<Vec<u8>>,
    pending: Vec<u8>,
    offset: usize,
}

impl ChunkStream {
    pub fn new(rx: Receiver<Vec<u8>>) -> ChunkStream {
        ChunkStream { rx, pending: Vec::new(), offset: 0 }
    }
}

impl Read for ChunkStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.offset < self.pending.len() {
            return Ok(drain_pending(&mut self.pending, &mut self.offset, buf));
        }
        loop {
            match self.rx.recv() {
                Ok(chunk) if chunk.is_empty() => continue,
                Ok(chunk) => {
                    self.pending = chunk;
                    self.offset = 0;
                    return Ok(drain_pending(&mut self.pending, &mut self.offset, buf));
                }
                Err(_) => return Ok(0),
            }
        }
    }
}

fn drain_pending(pending: &mut Vec<u8>, offset: &mut usize, buf: &mut [u8]) -> usize {
    let available = pending.len() - *offset;
    let n = available.min(buf.len());
    buf[..n].copy_from_slice(&pending[*offset..*offset + n]);
    *offset += n;
    if *offset >= pending.len() {
        pending.clear();
        *offset = 0;
    }
    n
}

pub fn event_name(event: &LibraryEvent) -> &'static str {
    match event {
        LibraryEvent::LabelConfirmed { .. } => "label.confirmed",
        LibraryEvent::PageUpdated { .. } => "page.updated",
        LibraryEvent::RunFinished { .. } => "run.finished",
        LibraryEvent::SyncStatus { .. } => "sync.status",
    }
}

pub fn format_sse(event: &str, data: &serde_json::Value) -> String {
    format!("event: {event}\ndata: {data}\n\n")
}

pub fn format_library_event(event: &LibraryEvent) -> String {
    let data = serde_json::to_value(event).unwrap_or_else(|_| serde_json::json!({}));
    format_sse(event_name(event), &data)
}
