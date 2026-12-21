//! What every delve-web test needs: a scratch copy of `demo/library` in a
//! git clone of a scratch bare repo (never the user's library), a server on
//! `127.0.0.1:0`, and a tiny HTTP client.

#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;

use delve_web::{Config, Running};

pub const MAMMALS: &str = "mammals-recovered-within-a-million-years";
pub const DUST: &str = "the-dust-killed-the-plants-first";
pub const QUESTION: &str = "what-killed-the-dinosaurs";
pub const BIRDS: &str = "birds-are-living-dinosaurs";

/// One test's scratch world.
pub struct Scratch {
    /// Removed, with everything under it, when the scratch drops.
    pub root: delve::testdir::TestDir,
    /// The bare repo standing in for `~/git/library.git`.
    pub remote: PathBuf,
    /// The server's working clone.
    pub library: PathBuf,
    pub state: PathBuf,
    pub agents: PathBuf,
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").arg("-C").arg(dir).args(args).env("GIT_TERMINAL_PROMPT", "0").output().expect("git runs");
    assert!(out.status.success(), "git {args:?} in {}: {}", dir.display(), String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn quiet_config(dir: &Path) {
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.invalid"), ("commit.gpgsign", "false"), ("pull.rebase", "false")] {
        git(dir, &["config", key, value]);
    }
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

impl Scratch {
    /// A fresh scratch world named for the test.
    pub fn new(name: &str) -> Scratch {
        let root = delve::testdir::TestDir::new(&format!("web-test-{name}"));
        let remote = root.join("remote.git");
        git(&root, &["init", "-q", "--bare", "-b", "main", remote.to_str().unwrap()]);
        let seed = root.join("seed");
        copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../demo/library"), &seed);
        git(&seed, &["init", "-q", "-b", "main"]);
        quiet_config(&seed);
        git(&seed, &["add", "-A"]);
        git(&seed, &["commit", "-q", "-m", "demo library"]);
        git(&seed, &["remote", "add", "origin", remote.to_str().unwrap()]);
        git(&seed, &["push", "-q", "-u", "origin", "main"]);
        let library = root.join("library");
        git(&root, &["clone", "-q", remote.to_str().unwrap(), library.to_str().unwrap()]);
        quiet_config(&library);
        let state = root.join("state");
        let agents = root.join("agents");
        fs::create_dir_all(&agents).unwrap();
        Scratch { root, remote, library, state, agents }
    }

    pub fn config(&self) -> Config {
        Config { listen: "127.0.0.1:0".into(), origins: Vec::new(), library: self.library.clone(), state: self.state.clone(), agents: self.agents.clone() }
    }

    pub fn start(&self) -> Running {
        delve_web::start(self.config()).expect("the server starts")
    }

    /// Commits on the remote's main, newest first: "subject".
    pub fn remote_log(&self) -> Vec<String> {
        git(&self.remote, &["log", "--format=%s", "main"]).lines().map(str::to_string).collect()
    }

    pub fn remote_head(&self) -> String {
        git(&self.remote, &["rev-parse", "main"]).trim().to_string()
    }

    /// A second clone, as the desktop would be.
    pub fn other_clone(&self) -> PathBuf {
        let other = self.root.join("desktop");
        git(&self.root, &["clone", "-q", self.remote.to_str().unwrap(), other.to_str().unwrap()]);
        quiet_config(&other);
        other
    }

    pub fn page_text(&self, id: &str) -> Option<String> {
        fs::read_to_string(self.library.join("pages").join(format!("{id}.md"))).ok()
    }

    /// Every file under the state folder, with its contents.
    pub fn state_files(&self) -> Vec<(PathBuf, String)> {
        let mut out = Vec::new();
        let mut stack = vec![self.state.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(list) = fs::read_dir(&dir) else { continue };
            for entry in list.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    out.push((path.clone(), fs::read_to_string(&path).unwrap_or_default()));
                }
            }
        }
        out
    }

    /// What an agent run leaves for one page it made (Put back archives it).
    pub fn agent_made(&self, id: &str) {
        let run = self.agents.join("1795000000");
        fs::create_dir_all(&run).unwrap();
        fs::write(run.join("request.json"), serde_json::json!({ "request": "expand it", "research": self.library }).to_string()).unwrap();
        let path = self.library.join("pages").join(format!("{id}.md"));
        let text = fs::read_to_string(&path).unwrap();
        delve::agents::keep_copies(&run, &[(path, None, Some(text))]);
    }
}

/// One HTTP answer.
#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Answer {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("not JSON ({e}): {}", self.body))
    }
}

/// A plain HTTP/1.1 request; `headers` as ("Name", "value").
pub fn request(addr: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Answer {
    let mut stream = TcpStream::connect(addr).expect("connects");
    let mut text = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
    for (name, value) in headers {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str("\r\n");
    text.push_str(body);
    stream.write_all(text.as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    // Split and de-chunk the raw bytes; only then make text, so a binary body
    // (an icon) can't put a chunk boundary inside a replaced character.
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n");
    let (head, rest) = match split {
        Some(i) => (&raw[..i], &raw[i + 4..]),
        None => (&raw[..], &raw[raw.len()..]),
    };
    let head = String::from_utf8_lossy(head);
    let mut lines = head.lines();
    let status = lines.next().and_then(|l| l.split_whitespace().nth(1)).and_then(|s| s.parse().ok()).unwrap_or(0);
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
    let chunked = headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("transfer-encoding") && v.contains("chunked"));
    let body = if chunked { unchunk(rest) } else { rest.to_vec() };
    Answer { status, headers, body: String::from_utf8_lossy(&body).into_owned() }
}

fn unchunk(mut rest: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(eol) = rest.windows(2).position(|w| w == b"\r\n") {
        let size = String::from_utf8_lossy(&rest[..eol]);
        let n = usize::from_str_radix(size.trim(), 16).unwrap_or(0);
        if n == 0 {
            break;
        }
        let after = &rest[eol + 2..];
        out.extend_from_slice(&after[..n.min(after.len())]);
        rest = after.get(n + 2..).unwrap_or(&[]);
    }
    out
}

/// A paired phone: its cookie and the server's origin.
pub struct Phone {
    pub addr: SocketAddr,
    pub cookie: String,
}

impl Phone {
    /// Pairs through a fresh pairing link, as the user's phone would.
    pub fn pair(scratch: &Scratch, server: &Running) -> Phone {
        let url = delve_web::pair(&scratch.state, &server.origin()).expect("pairs");
        let path = url.strip_prefix(&server.origin()).expect("the link is on this server").to_string();
        let answer = request(server.addr(), "GET", &path, &[], "");
        let set = answer.header("set-cookie").unwrap_or_else(|| panic!("pairing sets a cookie: {answer:?}")).to_string();
        let cookie = set.split(';').next().unwrap().trim().to_string();
        Phone { addr: server.addr(), cookie }
    }

    pub fn origin(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn get(&self, path: &str) -> Answer {
        request(self.addr, "GET", path, &[("Cookie", &self.cookie)], "")
    }

    /// A write from the server's own pages.
    pub fn post(&self, path: &str, body: serde_json::Value) -> Answer {
        let origin = self.origin();
        request(self.addr, "POST", path, &[("Cookie", &self.cookie), ("Origin", &origin), ("Content-Type", "application/json")], &body.to_string())
    }
}
