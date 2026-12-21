//! Generic argv-only CLI model adapter (`kind = "cli"`).
//!
//! Executes an explicit `argv` array directly (never via `sh -c`), substitutes
//! `{model}` safely, sets `DELVE_READ_ONLY=1` defense-in-depth, pipes the prompt
//! to stdin, streams stdout into `Event::Text` + `Event::Done`, and enforces a
//! bounded timeout killing the process group on expiry.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::models::openai::StreamHandle;
use crate::models::registry::{scrub_secret, CustomBackend};
use crate::models::{prompt, Call, Event, ModelId};

/// Maximum stderr captured for error reporting (64 KiB).
const MAX_STDERR_BYTES: usize = 64 * 1024;
/// Maximum stdout bytes streamed from a single CLI adapter call (4 MiB).
const MAX_STDOUT_BYTES: usize = 4 * 1024 * 1024;

/// Substitutes `{model}` placeholders in `backend.argv` without touching a shell.
pub fn resolved_argv(backend: &CustomBackend, model: &ModelId) -> Result<Vec<String>, String> {
    if backend.argv.is_empty() {
        return Err(format!("backend '{}' has an empty argv", backend.id));
    }
    if model.model.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r') {
        return Err(format!("model name '{}' contains control characters", model.model));
    }
    Ok(backend
        .argv
        .iter()
        .map(|arg| arg.replace("{model}", &model.model))
        .collect())
}

/// Formats the combined instructions + conversation prompt piped to the CLI's stdin.
pub(crate) fn stdin_prompt(call: &Call) -> String {
    let body = prompt(call);
    if call.instructions.trim().is_empty() {
        body
    } else {
        format!("{}\n\n---\n\n{body}", call.instructions.trim())
    }
}

/// Spawns the worker thread running the configured CLI adapter.
pub(crate) fn spawn(
    backend: CustomBackend,
    call: Call,
    model: ModelId,
    api_key: Option<String>,
    handle: StreamHandle,
) -> Result<(), String> {
    let StreamHandle { tx, cancel, child_pid } = handle;
    let argv = resolved_argv(&backend, &model)?;
    let (prog, args) = argv
        .split_first()
        .ok_or_else(|| format!("backend '{}' has an empty argv", backend.id))?;
    let prog = prog.clone();
    let args = args.to_vec();
    let input = stdin_prompt(&call);
    let research = call.research.clone();

    let mut cmd = Command::new(&prog);
    cmd.args(&args)
        .current_dir(&research)
        .env("DELVE_READ_ONLY", "1")
        .env("DELVE_MODEL", model.name())
        .env("DELVE_DIR", &research)
        .env("DELVE_AGENT", &research)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("can't start {} ('{prog}'): {e}", backend.label))?;
    let pid = child.id();
    child_pid.store(pid, Ordering::SeqCst);

    let mut stdin_pipe = child.stdin.take();
    let stdin_thread = thread::spawn(move || {
        if let Some(mut s) = stdin_pipe.take() {
            let _ = s.write_all(input.as_bytes());
        }
    });

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let tx_out = tx.clone();
    let cancel_out = Arc::clone(&cancel);
    let stdout_thread = thread::spawn(move || {
        let mut emitted = false;
        let mut total = 0usize;
        if let Some(pipe) = stdout_pipe {
            let mut reader = BufReader::new(pipe);
            let mut line = String::new();
            loop {
                if cancel_out.load(Ordering::SeqCst) {
                    break;
                }
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(n) => {
                        total += n;
                        if total > MAX_STDOUT_BYTES {
                            break;
                        }
                        emitted = true;
                        if tx_out.send(Event::Text(line.clone())).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        }
        emitted
    });

    let stderr_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stderr_pipe {
            let _ = pipe.take(MAX_STDERR_BYTES as u64).read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });

    thread::spawn(move || {
        let timeout = backend.timeout();
        let started = Instant::now();
        let mut timed_out = false;
        let status = loop {
            if cancel.load(Ordering::SeqCst) {
                kill_group(pid, "-TERM");
                thread::sleep(Duration::from_millis(50));
                kill_group(pid, "-KILL");
                let _ = child.wait();
                break None;
            }
            match child.try_wait() {
                Ok(Some(st)) => break Some(st),
                Ok(None) => {
                    if started.elapsed() >= timeout {
                        timed_out = true;
                        kill_group(pid, "-TERM");
                        thread::sleep(Duration::from_millis(100));
                        kill_group(pid, "-KILL");
                        let _ = child.wait();
                        break None;
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                Err(_) => {
                    kill_group(pid, "-KILL");
                    let _ = child.wait();
                    break None;
                }
            }
        };

        child_pid.store(0, Ordering::SeqCst);
        let _ = stdin_thread.join();
        let emitted = stdout_thread.join().unwrap_or(false);
        let stderr_text = stderr_thread.join().unwrap_or_default();

        if cancel.load(Ordering::SeqCst) {
            return;
        }
        if timed_out {
            let _ = tx.send(Event::Error(format!("{} timed out after {} s", backend.label, backend.timeout_secs)));
            return;
        }
        match status {
            Some(st) if st.success() => {
                if emitted {
                    let _ = tx.send(Event::Done { model: model.name() });
                } else {
                    let _ = tx.send(Event::Error(format!("{} stopped without an answer", backend.label)));
                }
            }
            Some(st) => {
                let last_err = stderr_text
                    .lines()
                    .rev()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .map(|l| scrub_secret(l, api_key.as_deref()));
                let code = st.code().map(|c| c.to_string()).unwrap_or_else(|| "?".into());
                let msg = match last_err {
                    Some(detail) => format!("{} failed (exit {code}): {detail}", backend.label),
                    None => format!("{} failed (exit {code})", backend.label),
                };
                let _ = tx.send(Event::Error(msg));
            }
            None => {
                let _ = tx.send(Event::Error(format!("{} stopped unexpectedly", backend.label)));
            }
        }
    });

    Ok(())
}

fn kill_group(pid: u32, signal: &str) {
    if pid != 0 {
        let _ = Command::new("kill")
            .args([signal, &format!("-{pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}
