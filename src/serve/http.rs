//! HTTP response helpers, query/URL decoding, and CORS header emission.

use std::io::{Read, Write};

use serde_json::Value;
use tiny_http::{Header, Request, Response};

/// An HTTP response before it is sent.
pub(crate) struct Answer {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    pub cookie: Option<String>,
    pub custom_ui: bool,
}

impl Answer {
    pub fn html(status: u16, body: String) -> Answer {
        Answer { status, content_type: "text/html; charset=utf-8", body: body.into_bytes(), cookie: None, custom_ui: false }
    }

    pub fn json(status: u16, value: Value) -> Answer {
        Answer { status, content_type: "application/json", body: value.to_string().into_bytes(), cookie: None, custom_ui: false }
    }

    pub fn empty(status: u16) -> Answer {
        Answer { status, content_type: "text/plain; charset=utf-8", body: Vec::new(), cookie: None, custom_ui: false }
    }

    pub fn file(content_type: &'static str, body: &str) -> Answer {
        Answer::bytes(content_type, body.as_bytes())
    }

    pub fn bytes(content_type: &'static str, body: &[u8]) -> Answer {
        Answer { status: 200, content_type, body: body.to_vec(), cookie: None, custom_ui: false }
    }
}

pub(crate) fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("a header the server builds")
}

pub(crate) fn header_of<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str())
}

/// Decodes `%XX` escapes; when `plus_as_space` is true (query strings),
/// `+` also decodes to `' '`. Bad escapes are kept verbatim.
fn decode_percent(text: &str, plus_as_space: bool) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' if plus_as_space => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let digit = |b: u8| (b as char).to_digit(16);
                match (digit(bytes[i + 1]), digit(bytes[i + 2])) {
                    (Some(high), Some(low)) => {
                        out.push((high * 16 + low) as u8);
                        i += 2;
                    }
                    _ => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `%XX` and `+` decoded (for query strings); bad escapes are kept as they are.
pub(crate) fn decode(text: &str) -> String {
    decode_percent(text, true)
}

/// `%XX` decoded only (for URL path segments, preserving literal `+`).
pub(crate) fn decode_path(text: &str) -> String {
    decode_percent(text, false)
}

/// The value of `key` in a query string.
pub fn query_value(query: &str, key: &str) -> Option<String> {
    query.split('&').filter_map(|pair| pair.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| decode(v))
}

pub(crate) fn matching_cors<'a>(cors: &[String], origin: Option<&'a str>) -> Option<&'a str> {
    let origin = origin?;
    cors.iter().any(|allowed| allowed == origin).then_some(origin)
}

fn add_cors_headers(headers: &mut Vec<Header>, cors_origin: Option<&str>, is_preflight: bool) {
    if let Some(origin) = cors_origin {
        headers.push(header("Access-Control-Allow-Origin", origin));
        headers.push(header("Vary", "Origin"));
        if is_preflight {
            headers.push(header("Access-Control-Allow-Methods", "GET, POST, OPTIONS"));
            headers.push(header("Access-Control-Allow-Headers", "Content-Type, Authorization"));
        }
    }
}

pub(crate) fn send_answer(request: Request, answer: Answer, cors_origin: Option<&str>, is_preflight: bool) {
    let mut response = Response::from_data(answer.body).with_status_code(answer.status);
    let mut hdrs = vec![
        header("Content-Type", answer.content_type),
        header("Cache-Control", "no-store"),
        header("X-Content-Type-Options", "nosniff"),
        // Not `no-referrer`: under it a same-origin POST may carry
        // `Origin: null`, which the write check refuses.
        header("Referrer-Policy", "same-origin"),
    ];
    if !answer.custom_ui {
        hdrs.push(header(
            "Content-Security-Policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; manifest-src 'self'; worker-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
        ));
    }
    add_cors_headers(&mut hdrs, cors_origin, is_preflight);
    if let Some(cookie) = answer.cookie {
        hdrs.push(header("Set-Cookie", &cookie));
    }
    for h in hdrs {
        response.add_header(h);
    }
    let _ = request.respond(response);
}

pub(crate) fn stream_sse<R: Read>(request: Request, mut reader: R, cors_origin: Option<&str>) {
    let mut writer = request.into_writer();
    let mut head = String::from(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: text/event-stream; charset=utf-8\r\n\
         Cache-Control: no-cache\r\n\
         X-Accel-Buffering: no\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Connection: close\r\n",
    );
    if let Some(origin) = cors_origin {
        head.push_str(&format!("Access-Control-Allow-Origin: {origin}\r\nVary: Origin\r\n"));
    }
    head.push_str("\r\n");
    if writer.write_all(head.as_bytes()).is_err() || writer.flush().is_err() {
        return;
    }
    let mut buf = [0u8; 4096];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if writer.write_all(&buf[..n]).is_err() || writer.flush().is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}
