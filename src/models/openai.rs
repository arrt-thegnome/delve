//! OpenAI-compatible HTTP and Ollama chat adapter with zero extra crates.
//!
//! - `http://` endpoints connect directly over `std::net::TcpStream` using HTTP/1.1,
//!   supporting both SSE (`text/event-stream`, chunked or identity) and non-streaming JSON.
//! - `https://` endpoints invoke system `curl`, piping the JSON body via stdin
//!   (`--data-binary @-`) and passing any `Authorization: Bearer` header through a
//!   `0600` RAII-deleted `--config` file so secrets never touch process `argv`.

use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::models::registry::{scrub_secret, CustomBackend};
use crate::models::{prompt, Call, Event, ModelId};

/// Maximum HTTP response header block size (64 KiB).
const MAX_HEADER_BYTES: usize = 64 * 1024;
/// Maximum non-streaming response or error body size (4 MiB).
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
/// Connect timeout cap for HTTP sockets.
const MAX_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// RAII wrapper for curl's `0600` `--config` file holding `Authorization: Bearer`.
/// Always removes the file on drop so secret headers never linger on disk.
pub(crate) struct CurlSecretConfig {
    path: PathBuf,
}

impl CurlSecretConfig {
    /// Creates a `0600` curl config file containing the Bearer header (escaped for curl).
    pub(crate) fn create(dir: &Path, secret: &str) -> Result<CurlSecretConfig, String> {
        if secret.contains('\r') || secret.contains('\n') || secret.contains('\0') {
            return Err("API key value contains invalid control characters".into());
        }
        let path = dir.join("curl-auth.cfg");
        let _ = fs::remove_file(&path);
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| format!("can't create temporary curl auth config: {e}"))?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("can't set 0600 permissions on curl auth config: {e}"))?;
        let escaped = escape_curl_config_value(secret);
        let line = format!("header = \"Authorization: Bearer {escaped}\"\n");
        file.write_all(line.as_bytes())
            .and_then(|()| file.flush())
            .map_err(|e| format!("can't write temporary curl auth config: {e}"))?;
        Ok(CurlSecretConfig { path })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for CurlSecretConfig {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn escape_curl_config_value(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
    out
}

/// Builds the curl argv array (never containing any API key value).
pub(crate) fn curl_args(url: &str, timeout_secs: u64, config_path: Option<&Path>) -> Vec<String> {
    let timeout = timeout_secs.to_string();
    let mut args: Vec<String> = [
        "--silent", "--show-error", "--no-buffer", "--include", "--max-time", &timeout,
        "-X", "POST", "-H", "Content-Type: application/json",
        "-H", "Accept: text/event-stream, application/json",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    if let Some(cfg) = config_path {
        args.push("--config".to_string());
        args.push(cfg.to_string_lossy().into_owned());
    }
    args.extend(["--data-binary".to_string(), "@-".to_string(), url.to_string()]);
    args
}

/// Builds the OpenAI `/v1/chat/completions` JSON request body for `call`.
pub(crate) fn build_request_body(call: &Call, model: &ModelId) -> Vec<u8> {
    let mut messages = Vec::new();
    if !call.instructions.trim().is_empty() {
        messages.push(json!({ "role": "system", "content": call.instructions }));
    }
    messages.push(json!({ "role": "user", "content": prompt(call) }));
    serde_json::to_vec(&json!({
        "model": model.model,
        "stream": true,
        "messages": messages,
    }))
    .unwrap_or_default()
}

/// Channel and cancellation handles shared between `Running` and a custom adapter worker.
pub(crate) struct StreamHandle {
    pub tx: Sender<Event>,
    pub cancel: Arc<AtomicBool>,
    pub child_pid: Arc<AtomicU32>,
}

/// Spawns the worker thread for an OpenAI-compatible or Ollama backend call.
pub(crate) fn spawn(
    backend: CustomBackend,
    call: Call,
    model: ModelId,
    api_key: Option<String>,
    work: PathBuf,
    handle: StreamHandle,
) -> Result<(), String> {
    let url = backend
        .chat_completions_url()
        .ok_or_else(|| format!("backend '{}' has no HTTP endpoint configured", backend.id))?;
    let body = build_request_body(&call, &model);
    let is_https = url.to_ascii_lowercase().starts_with("https://");

    thread::spawn(move || {
        let deadline = Instant::now() + backend.timeout();
        let ctx = CallCtx {
            backend: &backend,
            model: &model,
            api_key: api_key.as_deref(),
            tx: &handle.tx,
            deadline,
            cancel: &handle.cancel,
        };
        let result = if is_https {
            run_https_curl(&ctx, &url, &body, &work, &handle.child_pid)
        } else {
            run_http_tcp(&ctx, &url, &body)
        };
        if let Err(err) = result {
            if !handle.cancel.load(Ordering::SeqCst) {
                let _ = handle.tx.send(Event::Error(scrub_secret(&err, api_key.as_deref())));
            }
        }
    });
    Ok(())
}

struct ParsedHttpUrl {
    host: String,
    port: u16,
    host_header: String,
    path_and_query: String,
}

fn parse_http_url(url: &str) -> Result<ParsedHttpUrl, String> {
    if !url.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://")) {
        return Err(format!("expected http:// URL, got '{url}'"));
    }
    let rest = &url[7..];
    let (authority, path_and_query) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].to_string()),
        None => match rest.find('?') {
            Some(idx) => (&rest[..idx], format!("/{}", &rest[idx..])),
            None => (rest, "/".to_string()),
        },
    };
    let (host, port, host_header) = if let Some(after_open) = authority.strip_prefix('[') {
        let (ipv6, tail) = after_open.split_once(']').ok_or_else(|| format!("invalid IPv6 URL '{url}'"))?;
        let port = match tail.strip_prefix(':') {
            Some(p) => p.parse::<u16>().map_err(|_| format!("invalid port in '{url}'"))?,
            None => 80,
        };
        let hdr = if port == 80 { format!("[{ipv6}]") } else { format!("[{ipv6}]:{port}") };
        (ipv6.to_string(), port, hdr)
    } else if let Some((h, p)) = authority.split_once(':') {
        let port = p.parse::<u16>().map_err(|_| format!("invalid port in '{url}'"))?;
        let hdr = if port == 80 { h.to_string() } else { format!("{h}:{port}") };
        (h.to_string(), port, hdr)
    } else {
        (authority.to_string(), 80, authority.to_string())
    };
    Ok(ParsedHttpUrl { host, port, host_header, path_and_query })
}

pub(super) struct CallCtx<'a> {
    pub backend: &'a CustomBackend,
    pub model: &'a ModelId,
    pub api_key: Option<&'a str>,
    pub tx: &'a Sender<Event>,
    pub deadline: Instant,
    pub cancel: &'a AtomicBool,
}

fn run_http_tcp(
    ctx: &CallCtx<'_>,
    url: &str,
    body: &[u8],
) -> Result<(), String> {
    let parsed = parse_http_url(url)?;
    let timeout = ctx.backend.timeout();
    let connect_timeout = timeout.min(MAX_CONNECT_TIMEOUT);

    let addrs: Vec<_> = (parsed.host.as_str(), parsed.port)
        .to_socket_addrs()
        .map_err(|e| format!("can't resolve {}:{} ({e})", parsed.host, parsed.port))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("no addresses resolved for {}:{}", parsed.host, parsed.port));
    }

    let mut stream_opt = None;
    let mut last_err = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, connect_timeout) {
            Ok(s) => {
                stream_opt = Some(s);
                break;
            }
            Err(e) => last_err = Some(e),
        }
    }
    let mut stream = stream_opt.ok_or_else(|| {
        format!(
            "can't connect to {}:{} ({})",
            parsed.host,
            parsed.port,
            last_err.map(|e| e.to_string()).unwrap_or_else(|| "connection failed".into())
        )
    })?;
    let _ = stream.set_write_timeout(Some(timeout));
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));

    let mut req = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nAccept: text/event-stream, application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        parsed.path_and_query,
        parsed.host_header,
        body.len()
    );
    if let Some(key) = ctx.api_key {
        req.push_str(&format!("Authorization: Bearer {key}\r\n"));
    }
    req.push_str("\r\n");

    stream
        .write_all(req.as_bytes())
        .and_then(|()| stream.write_all(body))
        .and_then(|()| stream.flush())
        .map_err(|e| format!("failed sending request to {}: {e}", ctx.backend.label))?;

    let mut reader = BufReader::new(stream);
    let head = read_http_head(&mut reader, ctx.deadline, ctx.cancel)?;
    if head.chunked {
        let mut chunked = BufReader::new(ChunkedReader::new(reader));
        process_http_body(ctx, &head, &mut chunked)
    } else {
        process_http_body(ctx, &head, &mut reader)
    }
}

fn run_https_curl(
    ctx: &CallCtx<'_>,
    url: &str,
    body: &[u8],
    work: &Path,
    child_pid: &Arc<AtomicU32>,
) -> Result<(), String> {
    run_https_curl_program("curl", ctx, url, body, work, child_pid)
}

#[cfg(test)]
pub(super) fn run_https_curl_with(
    program: &str,
    ctx: &CallCtx<'_>,
    url: &str,
    body: &[u8],
    work: &Path,
    child_pid: &Arc<AtomicU32>,
) -> Result<(), String> {
    run_https_curl_program(program, ctx, url, body, work, child_pid)
}

fn run_https_curl_program(
    program: &str,
    ctx: &CallCtx<'_>,
    url: &str,
    body: &[u8],
    work: &Path,
    child_pid: &Arc<AtomicU32>,
) -> Result<(), String> {
    if ctx.cancel.load(Ordering::SeqCst) {
        return Err("cancelled".into());
    }
    let _auth_cfg = match ctx.api_key {
        Some(key) => Some(CurlSecretConfig::create(work, key)?),
        None => None,
    };
    let args = curl_args(url, ctx.backend.timeout_secs, _auth_cfg.as_ref().map(CurlSecretConfig::path));
    let mut cmd = Command::new(program);
    cmd.args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);

    let mut child = cmd.spawn().map_err(|e| format!("can't start curl for {}: {e}", ctx.backend.label))?;
    child_pid.store(child.id(), Ordering::SeqCst);
    if ctx.cancel.load(Ordering::SeqCst) {
        let _ = child.kill();
        let _ = child.wait();
        child_pid.store(0, Ordering::SeqCst);
        return Err("cancelled".into());
    }

    let body_owned = body.to_vec();
    let mut stdin_pipe = child.stdin.take();
    let stdin_thread = thread::spawn(move || {
        if let Some(mut s) = stdin_pipe.take() {
            let _ = s.write_all(&body_owned);
        }
    });

    let stderr_pipe = child.stderr.take();
    let stderr_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(s) = stderr_pipe {
            let _ = s.take(64 * 1024).read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });

    let stdout_pipe = child.stdout.take().ok_or_else(|| "no stdout from curl".to_string())?;
    let mut reader = BufReader::new(stdout_pipe);

    let head_res = read_http_head(&mut reader, ctx.deadline, ctx.cancel);
    let body_res = match &head_res {
        Ok(head) => Some(process_http_body(ctx, head, &mut reader)),
        Err(_) => None,
    };
    // Close stdout before waiting so curl never blocks on trailing output or
    // oversized error bodies after we stop reading.
    drop(reader);

    let _status = child.wait().ok();
    let _ = stdin_thread.join();
    let stderr_text = stderr_thread.join().unwrap_or_default();
    child_pid.store(0, Ordering::SeqCst);

    match (head_res, body_res) {
        (Err(head_err), _) => {
            let msg = stderr_text.trim();
            if !msg.is_empty() && !ctx.cancel.load(Ordering::SeqCst) {
                return Err(format!("{} (curl): {}", ctx.backend.label, scrub_secret(msg, ctx.api_key)));
            }
            Err(head_err)
        }
        (Ok(_), Some(Err(body_err))) => Err(body_err),
        (Ok(_), Some(Ok(()))) | (Ok(_), None) => Ok(()),
    }
}

struct HttpHead {
    status: u16,
    content_type: String,
    chunked: bool,
}

fn read_line_with_deadline<R: BufRead>(reader: &mut R, buf: &mut String, deadline: Instant, cancel: &AtomicBool) -> Result<usize, String> {
    buf.clear();
    let mut raw = Vec::new();
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
        if Instant::now() >= deadline {
            return Err("request timed out waiting for model response".into());
        }
        match reader.read_until(b'\n', &mut raw) {
            Ok(0) => break,
            Ok(_) => break,
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => continue,
            Err(e) => return Err(format!("read error: {e}")),
        }
    }
    if raw.is_empty() {
        return Ok(0);
    }
    buf.push_str(&String::from_utf8_lossy(&raw));
    Ok(buf.len())
}

fn read_http_head<R: BufRead>(reader: &mut R, deadline: Instant, cancel: &AtomicBool) -> Result<HttpHead, String> {
    loop {
        let mut status_line = String::new();
        let n = read_line_with_deadline(reader, &mut status_line, deadline, cancel)?;
        if n == 0 {
            return Err("model endpoint closed connection before sending HTTP status".into());
        }
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse::<u16>().ok())
            .ok_or_else(|| format!("malformed HTTP status line: {}", status_line.trim()))?;

        let mut content_type = String::new();
        let mut chunked = false;
        let mut bytes_read = status_line.len();
        let mut line = String::new();
        loop {
            let m = read_line_with_deadline(reader, &mut line, deadline, cancel)?;
            if m == 0 {
                break;
            }
            bytes_read += m;
            if bytes_read > MAX_HEADER_BYTES {
                return Err("HTTP response headers exceeded 64 KiB limit".into());
            }
            if line == "\r\n" || line == "\n" {
                break;
            }
            if let Some((k, v)) = line.split_once(':') {
                let k = k.trim();
                let v = v.trim();
                if k.eq_ignore_ascii_case("content-type") {
                    content_type = v.to_ascii_lowercase();
                } else if k.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked") {
                    chunked = true;
                }
            }
        }
        // Skip intermediate `100 Continue` or proxy `200 Connection established` headers (curl --include).
        if status == 100 || (status == 200 && status_line.to_ascii_lowercase().contains("connection established")) {
            continue;
        }
        return Ok(HttpHead { status, content_type, chunked });
    }
}

fn process_http_body<R: BufRead>(
    ctx: &CallCtx<'_>,
    head: &HttpHead,
    reader: &mut R,
) -> Result<(), String> {
    if !(200..300).contains(&head.status) {
        let body = read_body_capped(reader, 64 * 1024, ctx.deadline, ctx.cancel)?;
        let detail = extract_error_detail(&body);
        let safe = scrub_secret(&detail, ctx.api_key);
        return Err(format!("{} returned HTTP {}: {safe}", ctx.backend.label, head.status));
    }

    let mut answered_model = ctx.model.name();
    let mut is_sse = head.content_type.contains("text/event-stream");
    let mut line = String::new();
    let mut non_sse_buf = String::new();
    let mut saw_sse_chunk = false;
    let mut emitted_text = false;

    loop {
        let n = read_line_with_deadline(reader, &mut line, ctx.deadline, ctx.cancel)?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if !is_sse && non_sse_buf.is_empty() && trimmed.is_empty() {
            continue;
        }
        if !is_sse && non_sse_buf.is_empty() && (trimmed.starts_with("data:") || trimmed.starts_with("event:") || trimmed.starts_with(':')) {
            is_sse = true;
        }
        if is_sse {
            let Some(payload) = trimmed.strip_prefix("data:") else {
                continue;
            };
            let payload = payload.trim();
            if payload.is_empty() {
                continue;
            }
            if payload == "[DONE]" {
                let _ = ctx.tx.send(Event::Done { model: answered_model });
                return Ok(());
            }
            saw_sse_chunk = true;
            let Ok(v) = serde_json::from_str::<Value>(payload) else {
                continue;
            };
            check_json_error(&v, ctx)?;
            update_answered_model(&v, &ctx.backend.id, &mut answered_model);
            if let Some(chunk) = extract_stream_text(&v).filter(|s| !s.is_empty()) {
                emitted_text = true;
                if ctx.tx.send(Event::Text(chunk.to_string())).is_err() {
                    return Ok(());
                }
            }
        } else {
            if non_sse_buf.len() + line.len() > MAX_BODY_BYTES {
                return Err(format!("{} response body exceeded {} bytes", ctx.backend.label, MAX_BODY_BYTES));
            }
            non_sse_buf.push_str(&line);
        }
    }

    if is_sse {
        if saw_sse_chunk || emitted_text {
            let _ = ctx.tx.send(Event::Done { model: answered_model });
            return Ok(());
        }
        return Err(format!("{} closed the stream without an answer", ctx.backend.label));
    }

    let trimmed = non_sse_buf.trim();
    if trimmed.is_empty() {
        return Err(format!("{} returned an empty response", ctx.backend.label));
    }
    let v: Value = serde_json::from_str(trimmed)
        .map_err(|e| format!("{} returned invalid JSON: {e}", ctx.backend.label))?;
    check_json_error(&v, ctx)?;
    update_answered_model(&v, &ctx.backend.id, &mut answered_model);
    let content = extract_non_stream_text(&v)
        .ok_or_else(|| format!("{} response missing choices[0].message.content", ctx.backend.label))?;
    if !content.is_empty() {
        let _ = ctx.tx.send(Event::Text(content.to_string()));
    }
    let _ = ctx.tx.send(Event::Done { model: answered_model });
    Ok(())
}

fn check_json_error(v: &Value, ctx: &CallCtx<'_>) -> Result<(), String> {
    if let Some(err_val) = v.get("error").filter(|e| !e.is_null()) {
        let msg = extract_error_value(err_val);
        return Err(format!("{}: {}", ctx.backend.label, scrub_secret(&msg, ctx.api_key)));
    }
    Ok(())
}

fn update_answered_model(v: &Value, backend_id: &str, answered: &mut String) {
    if let Some(m) = v.get("model").and_then(Value::as_str).filter(|s| !s.is_empty() && !s.contains(char::is_whitespace)) {
        *answered = ModelId::custom(backend_id, m).name();
    }
}

fn extract_stream_text(v: &Value) -> Option<&str> {
    v.pointer("/choices/0/delta/content")
        .or_else(|| v.pointer("/choices/0/message/content"))
        .or_else(|| v.pointer("/message/content"))
        .and_then(Value::as_str)
}

fn extract_non_stream_text(v: &Value) -> Option<&str> {
    v.pointer("/choices/0/message/content")
        .or_else(|| v.pointer("/message/content"))
        .and_then(Value::as_str)
}

fn extract_error_detail(body: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        if let Some(msg) = v.get("error").map(extract_error_value).filter(|m| !m.is_empty()) {
            return msg;
        }
        if let Some(msg) = v.get("message").and_then(Value::as_str).map(str::trim).filter(|m| !m.is_empty()) {
            return msg.to_string();
        }
    }
    body.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.chars().take(240).collect())
        .unwrap_or_else(|| "request failed".into())
}

fn extract_error_value(err_val: &Value) -> String {
    err_val
        .as_str()
        .or_else(|| err_val.get("message").and_then(Value::as_str))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| err_val.to_string())
}

fn read_body_capped<R: BufRead>(reader: &mut R, cap: usize, deadline: Instant, cancel: &AtomicBool) -> Result<String, String> {
    let mut out = String::new();
    let mut line = String::new();
    while out.len() < cap {
        if read_line_with_deadline(reader, &mut line, deadline, cancel)? == 0 {
            break;
        }
        let remain = cap.saturating_sub(out.len());
        if line.len() <= remain {
            out.push_str(&line);
        } else {
            let mut end = remain;
            while end > 0 && !line.is_char_boundary(end) {
                end -= 1;
            }
            out.push_str(&line[..end]);
            break;
        }
    }
    Ok(out)
}

/// Streaming HTTP/1.1 `Transfer-Encoding: chunked` decoder over any `BufRead`.
struct ChunkedReader<R> {
    inner: R,
    remaining: usize,
    done: bool,
    header_buf: Vec<u8>,
}

impl<R: BufRead> ChunkedReader<R> {
    fn new(inner: R) -> Self {
        Self { inner, remaining: 0, done: false, header_buf: Vec::new() }
    }

    fn read_chunk_header(&mut self) -> io::Result<usize> {
        loop {
            let n = self.inner.read_until(b'\n', &mut self.header_buf)?;
            if n == 0 && self.header_buf.is_empty() {
                self.done = true;
                return Ok(0);
            }
            let raw = std::mem::take(&mut self.header_buf);
            let line = String::from_utf8_lossy(&raw);
            let trimmed = line.trim();
            if trimmed.is_empty() {
                if n == 0 {
                    self.done = true;
                    return Ok(0);
                }
                continue;
            }
            let hex = trimmed.split(';').next().unwrap_or("").trim();
            let size = usize::from_str_radix(hex, 16)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, format!("invalid chunk size '{hex}'")))?;
            if size == 0 {
                self.done = true;
                // Consume trailing headers and final blank line best-effort.
                let mut trailer = Vec::new();
                while let Ok(m) = self.inner.read_until(b'\n', &mut trailer) {
                    if m == 0 || trailer == b"\r\n" || trailer == b"\n" {
                        break;
                    }
                    trailer.clear();
                }
            }
            return Ok(size);
        }
    }
}

impl<R: BufRead> Read for ChunkedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.done {
            return Ok(0);
        }
        if self.remaining == 0 {
            self.remaining = self.read_chunk_header()?;
            if self.remaining == 0 {
                return Ok(0);
            }
        }
        let to_read = buf.len().min(self.remaining);
        let n = self.inner.read(&mut buf[..to_read])?;
        if n == 0 {
            self.done = true;
            return Ok(0);
        }
        self.remaining -= n;
        Ok(n)
    }
}

// --- Shared with search by meaning (`crate::local`, step 10.1a) ---

/// Why a plain HTTP call failed: nothing answered at the address, or it
/// answered badly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HttpFail {
    Connect(String),
    Other(String),
}

/// One plain HTTP/1.1 request to an `http://` URL, read whole: its status
/// and body (at most `MAX_BODY_BYTES`, plain or chunked). The same pieces
/// as the chat call above, without its stream.
pub(crate) fn http_call(url: &str, method: &str, body: Option<&[u8]>, timeout: Duration) -> Result<(u16, String), HttpFail> {
    let parsed = parse_http_url(url).map_err(HttpFail::Other)?;
    let addrs: Vec<_> = (parsed.host.as_str(), parsed.port).to_socket_addrs().map_err(|e| HttpFail::Connect(format!("can't resolve {} ({e})", parsed.host)))?.collect();
    let connect = timeout.min(MAX_CONNECT_TIMEOUT);
    let mut last = String::from("no address");
    let mut stream = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, connect) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last = e.to_string(),
        }
    }
    let mut stream = stream.ok_or(HttpFail::Connect(last))?;
    let _ = stream.set_write_timeout(Some(timeout));
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let body = body.unwrap_or_default();
    let head = format!(
        "{method} {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        parsed.path_and_query,
        parsed.host_header,
        body.len()
    );
    let other = HttpFail::Other;
    stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body)).and_then(|()| stream.flush()).map_err(|e| other(format!("can't send the request: {e}")))?;
    let (deadline, cancel) = (Instant::now() + timeout, AtomicBool::new(false));
    let mut reader = BufReader::new(stream);
    let head = read_http_head(&mut reader, deadline, &cancel).map_err(other)?;
    let text = if head.chunked {
        read_body_capped(&mut BufReader::new(ChunkedReader::new(reader)), MAX_BODY_BYTES, deadline, &cancel)
    } else {
        read_body_capped(&mut reader, MAX_BODY_BYTES, deadline, &cancel)
    }
    .map_err(other)?;
    if text.len() >= MAX_BODY_BYTES {
        return Err(other(format!("the reply was over {MAX_BODY_BYTES} bytes")));
    }
    Ok((head.status, text))
}

/// The words of an error body (`{"error": "..."}`, or its first line).
pub(crate) fn error_words(body: &str) -> String {
    extract_error_detail(body)
}
