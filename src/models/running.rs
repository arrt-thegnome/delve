//! Running a call: starting it as a fresh process (or a custom backend's
//! HTTP stream) in its own working folder, reading it on a thread so
//! `poll` never waits, stopping it, and cleaning up when it drops. Moved
//! out of `models/mod.rs`.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(any(test, feature = "gui"))]
use super::Mode;
use super::{cli_adapter, find, openai, refusal, refusal_for_model, spec, Backend, Call, CustomBackendKind, Event, ModelId, ModelRegistry, Places, Reader, CHAT_LIMIT};

static CALLS: AtomicUsize = AtomicUsize::new(0);

enum RunningKind {
    Builtin {
        /// None once it's been handed to a thread to reap (see `Drop`).
        child: Option<Child>,
        lines: Receiver<String>,
        reader: Reader,
    },
    Custom {
        events: Receiver<Event>,
        cancel: Arc<AtomicBool>,
        child_pid: Arc<AtomicU32>,
        timeout: Duration,
        label: String,
    },
}

/// A call in progress: its process or HTTP stream read on a thread so `poll`
/// never waits.
pub struct Running {
    kind: RunningKind,
    work: PathBuf,
    started: Instant,
    /// The stream ended (the process/channel closed).
    closed: bool,
    /// Done or Error was given; nothing more comes.
    ended: bool,
}

/// Starts a call: a fresh process or HTTP request with the whole transcript,
/// never a CLI's own session. Loads the default config+plugin registry for
/// custom backends. Refused when the backend can't be held to the mode.
pub fn start(call: Call, model: &ModelId) -> Result<Running, String> {
    if model.backend == Backend::Custom {
        let registry = ModelRegistry::load();
        return start_with_registry(call, model, &registry);
    }
    if let Some(why) = refusal(model.backend, call.mode) {
        return Err(why);
    }
    trial(call, model)
}

/// Starts a call using an explicit [`ModelRegistry`] (for config/plugin backends
/// as well as built-ins). Enforces Chat-only mode lock and `DELVE_LOCAL`.
pub fn start_with_registry(call: Call, model: &ModelId, registry: &ModelRegistry) -> Result<Running, String> {
    if let Some(why) = refusal_for_model(model, call.mode, registry) {
        return Err(why);
    }
    if model.backend != Backend::Custom {
        return trial(call, model);
    }
    let backend_id = model.backend_word();
    let backend = registry
        .get(backend_id)
        .ok_or_else(|| format!("unknown model backend '{backend_id}'"))?
        .clone();
    let api_key = backend.resolve_api_key()?;
    let work = make_work_dir("delve-call", true)?;
    let (tx, events) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let child_pid = Arc::new(AtomicU32::new(0));
    let timeout = backend.timeout();
    let label = backend.label.clone();

    let handle = openai::StreamHandle { tx, cancel: Arc::clone(&cancel), child_pid: Arc::clone(&child_pid) };
    let res = match backend.kind {
        CustomBackendKind::OpenAi | CustomBackendKind::Ollama => {
            openai::spawn(backend, call, model.clone(), api_key, work.clone(), handle)
        }
        CustomBackendKind::Cli => cli_adapter::spawn(backend, call, model.clone(), api_key, handle),
    };
    if let Err(err) = res {
        let _ = std::fs::remove_dir_all(&work);
        return Err(err);
    }
    Ok(Running {
        kind: RunningKind::Custom { events, cancel, child_pid, timeout, label },
        work,
        started: Instant::now(),
        closed: false,
        ended: false,
    })
}

/// Allocates a temporary working directory for a running call (removed by `Running::drop`).
fn make_work_dir(prefix: &str, private: bool) -> Result<PathBuf, String> {
    let seq = CALLS.fetch_add(1, Ordering::Relaxed);
    let work = std::env::temp_dir().join(format!("{prefix}-{}-{seq}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("can't make {}: {e}", work.display()))?;
    if private {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&work, std::fs::Permissions::from_mode(0o700));
    }
    Ok(work)
}

/// Starts a call whose lock is built but not yet proved: only the live
/// lock tests use it, to do the proving.
pub(crate) fn trial(call: Call, model: &ModelId) -> Result<Running, String> {
    let program = find(model.backend).ok_or(format!("can't find {} (the `{}` command)", model.backend.label(), model.backend.program()))?;
    let work = make_work_dir("delve-call", false)?;
    let delve = delve_dirs();
    let spec = spec(&call, model, &Places { program: &program, work: &work, delve: delve.first().map(PathBuf::as_path).unwrap_or(Path::new("/")) })?;
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(delve.iter().cloned().chain(std::env::split_paths(&path))).map_err(|e| e.to_string())?;
    let err = std::fs::File::create(work.join("err.log")).map_err(|e| e.to_string())?;
    let mut command = Command::new(&spec.program);
    command.args(&spec.args).current_dir(&spec.cwd).env("PATH", path).envs(spec.env.iter().map(|(k, v)| (k, v))).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(err);
    running(command, Reader::new(model, call.mode), work).map_err(|e| format!("couldn't start {}: {e}", model.backend.label()))
}

/// Starts `command` in its own group (so stop ends it and everything it
/// started), its output read on a thread.
fn running(mut command: Command, reader: Reader, work: PathBuf) -> Result<Running, String> {
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().ok_or("no output from the model")?;
    let (send, lines) = mpsc::channel();
    // A copy of the stream, for when a call goes wrong (gone with the call).
    let mut log = std::fs::File::create(work.join("log.jsonl")).ok();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(file) = log.as_mut() {
                let _ = std::io::Write::write_all(file, format!("{line}\n").as_bytes());
            }
            if send.send(line).is_err() {
                break;
            }
        }
    });
    Ok(Running {
        kind: RunningKind::Builtin { child: Some(child), lines, reader },
        work,
        started: Instant::now(),
        closed: false,
        ended: false,
    })
}

/// A harmless stand-in for a call (tests): `sh -c SCRIPT`, started and
/// stopped the way a real call is. With `gui` too, for the program's
/// tests (the scene's chat), which build the library without `test`.
#[cfg(any(test, feature = "gui"))]
#[doc(hidden)]
pub fn stand_in(script: &str) -> Running {
    let work = make_work_dir("delve-stand-in", false).unwrap();
    let mut command = Command::new("sh");
    command.args(["-c", script]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    running(command, Reader::new(&ModelId::chat(), Mode::Chat), work).unwrap()
}

#[cfg(any(test, feature = "gui"))]
impl Running {
    /// Its process group (the first process's id).
    #[doc(hidden)]
    pub fn group(&self) -> u32 {
        match &self.kind {
            RunningKind::Builtin { child, .. } => child.as_ref().map(Child::id).unwrap_or(0),
            RunningKind::Custom { child_pid, .. } => child_pid.load(Ordering::SeqCst),
        }
    }
}

/// True while any process of group `group` is alive (not a zombie).
#[cfg(any(test, feature = "gui"))]
#[cfg(target_os = "linux")]
#[doc(hidden)]
pub fn group_alive(group: u32) -> bool {
    let Ok(dir) = std::fs::read_dir("/proc") else { return false };
    dir.filter_map(Result::ok).filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok()).any(|stat| {
        // After "pid (name) ": state, ppid, pgrp.
        let rest = stat.rsplit_once(')').map(|(_, r)| r).unwrap_or("");
        let fields: Vec<&str> = rest.split_whitespace().collect();
        fields.len() > 2 && fields[0] != "Z" && fields[2] == group.to_string()
    })
}

#[cfg(any(test, feature = "gui"))]
#[cfg(not(target_os = "linux"))]
#[doc(hidden)]
pub fn group_alive(group: u32) -> bool {
    let Ok(out) = Command::new("ps").args(["-axo", "pgid=,stat="]).output() else { return false };
    String::from_utf8_lossy(&out.stdout).lines().any(|line| {
        let mut fields = line.split_whitespace();
        fields.next().and_then(|id| id.parse::<u32>().ok()) == Some(group) && fields.next().is_some_and(|s| !s.starts_with('Z'))
    })
}

/// How long dropping a call waits for it to end after TERM, before KILL.
pub(super) const STOP_GRACE: Duration = Duration::from_millis(500);

/// Where `delve` is: this program's folder (and, under `cargo test`, the
/// build folder above `deps/`).
pub(super) fn delve_dirs() -> Vec<PathBuf> {
    let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) else { return Vec::new() };
    let mut out = vec![dir.clone()];
    if dir.file_name().is_some_and(|n| n == "deps") {
        out.extend(dir.parent().map(Path::to_path_buf));
    }
    out
}

impl Running {
    /// The call's own folder: `log.jsonl` (its stream) and `err.log`.
    /// Removed when the call is dropped.
    pub fn folder(&self) -> &Path {
        &self.work
    }

    /// What it used so far, as its stream said (`Reader::usage`).
    pub fn usage(&self) -> crate::cost::Usage {
        match &self.kind {
            RunningKind::Builtin { reader, .. } => reader.usage,
            RunningKind::Custom { .. } => crate::cost::Usage::default(),
        }
    }

    /// What it said since the last poll. Never waits.
    pub fn poll(&mut self) -> Vec<Event> {
        if self.ended {
            return Vec::new();
        }
        let mut out = Vec::new();
        match &mut self.kind {
            RunningKind::Builtin { child, lines, reader } => {
                loop {
                    match lines.try_recv() {
                        Ok(line) => out.extend(reader.line(&line)),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            self.closed = true;
                            break;
                        }
                    }
                    if reader.violation.is_some() {
                        break;
                    }
                }
                if let Some(why) = reader.violation.take() {
                    self.stop();
                    out.retain(|e| !matches!(e, Event::Done { .. }));
                    out.push(Event::Error(why));
                    self.ended = true;
                } else if out.iter().any(|e| matches!(e, Event::Done { .. } | Event::Error(_))) {
                    self.ended = true;
                } else if self.closed {
                    let code = child.as_mut().and_then(|c| c.wait().ok()).and_then(|s| s.code());
                    let last = std::fs::read_to_string(self.work.join("err.log"))
                        .ok()
                        .and_then(|e| e.lines().rev().find(|l| !l.trim().is_empty()).map(str::to_string));
                    let label = reader.backend.label();
                    out.push(Event::Error(last.unwrap_or_else(|| {
                        format!("{label} stopped without an answer (exit {})", code.map(|c| c.to_string()).unwrap_or("?".into()))
                    })));
                    self.ended = true;
                } else if self.started.elapsed() > CHAT_LIMIT {
                    self.stop();
                    out.push(Event::Error(format!("no answer after {} minutes; stopped", CHAT_LIMIT.as_secs() / 60)));
                    self.ended = true;
                }
            }
            RunningKind::Custom { events, timeout, label, .. } => {
                let limit = *timeout;
                let backend_label = label.clone();
                loop {
                    match events.try_recv() {
                        Ok(ev) => {
                            let terminal = matches!(ev, Event::Done { .. } | Event::Error(_));
                            out.push(ev);
                            if terminal {
                                self.ended = true;
                                break;
                            }
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            self.closed = true;
                            break;
                        }
                    }
                }
                if !self.ended && self.closed {
                    out.push(Event::Error(format!("{backend_label} stopped without an answer")));
                    self.ended = true;
                } else if !self.ended && self.started.elapsed() > limit + Duration::from_secs(2) {
                    self.stop();
                    out.push(Event::Error(format!("{backend_label} timed out after {} s", limit.as_secs())));
                    self.ended = true;
                }
            }
        }
        out
    }

    /// Ends it and everything it started.
    pub fn stop(&mut self) {
        self.signal("-TERM");
        self.ended = true;
    }

    /// Sends `signal` to its whole group, if it hasn't ended.
    fn signal(&mut self, signal: &str) {
        match &mut self.kind {
            RunningKind::Builtin { child, .. } => {
                if let Some(child) = child.as_mut() {
                    if let Ok(None) = child.try_wait() {
                        let _ = Command::new("kill")
                            .args([signal, &format!("-{}", child.id())])
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .status();
                    }
                }
            }
            RunningKind::Custom { cancel, child_pid, .. } => {
                cancel.store(true, Ordering::SeqCst);
                let pid = child_pid.load(Ordering::SeqCst);
                if pid != 0 {
                    let _ = Command::new("kill")
                        .args([signal, &format!("-{pid}")])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
            }
        }
    }
}

impl Drop for Running {
    /// Never holds the window up: TERM, up to `STOP_GRACE` for it to end,
    /// then KILL to the group, and a thread reaps whatever is still going.
    fn drop(&mut self) {
        match &mut self.kind {
            RunningKind::Builtin { .. } => {
                // Was it still going? Then its group gets KILL after the grace even
                // if the first process ends on TERM: something it started may
                // ignore TERM. (A group id isn't reused while a member lives; KILL
                // to an empty group just fails.)
                let group = match &mut self.kind {
                    RunningKind::Builtin { child, .. } => child.as_mut().and_then(|c| matches!(c.try_wait(), Ok(None)).then(|| c.id())),
                    RunningKind::Custom { .. } => None,
                };
                self.stop();
                let until = Instant::now() + STOP_GRACE;
                while Instant::now() < until {
                    let alive = match &mut self.kind {
                        RunningKind::Builtin { child, .. } => child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))),
                        RunningKind::Custom { .. } => false,
                    };
                    if !alive {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                if let Some(id) = group {
                    let _ = Command::new("kill").args(["-KILL", &format!("-{id}")]).stdout(Stdio::null()).stderr(Stdio::null()).status();
                }
                if let RunningKind::Builtin { child, .. } = &mut self.kind {
                    if let Some(mut child) = child.take() {
                        if let Ok(None) = child.try_wait() {
                            std::thread::spawn(move || child.wait());
                        }
                    }
                }
            }
            RunningKind::Custom { .. } => {
                let pid = match &self.kind {
                    RunningKind::Custom { child_pid, .. } => child_pid.load(Ordering::SeqCst),
                    RunningKind::Builtin { .. } => 0,
                };
                self.stop();
                if pid != 0 {
                    let until = Instant::now() + STOP_GRACE;
                    while Instant::now() < until {
                        let current = match &self.kind {
                            RunningKind::Custom { child_pid, .. } => child_pid.load(Ordering::SeqCst),
                            RunningKind::Builtin { .. } => 0,
                        };
                        if current == 0 {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    let _ = Command::new("kill").args(["-KILL", &format!("-{pid}")]).stdout(Stdio::null()).stderr(Stdio::null()).status();
                }
            }
        }
        let _ = std::fs::remove_dir_all(&self.work);
    }
}
