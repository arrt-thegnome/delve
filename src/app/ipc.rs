//! Single-instance local Unix domain socket IPC for inbound deep links (Step 8.5f).
//!
//! Zero network exposure and zero new crates: each library folder hashes via
//! 64-bit FNV-1a to a deterministic socket under `$XDG_RUNTIME_DIR/delve/`
//! (fallback `$XDG_STATE_HOME/delve/ipc/`) with `0700` directory mode and
//! `0600` socket permissions.

use std::path::{Path, PathBuf};

use delve::deeplink::DeepLink;

/// Maximum serialized IPC request size (16 KiB).
pub const MAX_PAYLOAD_BYTES: usize = 16 * 1024;

#[cfg(unix)]
const IO_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

/// Request sent from a second `delve` invocation to an already-open window
/// for the same library.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IpcRequest {
    DeepLink { link: DeepLink },
    Raise,
}

/// 64-bit FNV-1a hash for deterministic per-library socket names.
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
thread_local! {
    static TEST_BASE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Tests: this thread's sockets go in `dir` (None: back to the default),
/// so a test never reaches a real Delve window's socket.
#[cfg(test)]
pub fn set_test_base(dir: Option<PathBuf>) {
    TEST_BASE.with(|base| *base.borrow_mut() = dir);
}

/// Resolves the IPC socket directory from explicit env values (pure helper for tests).
pub fn ipc_dir_from(
    delve_ipc: Option<PathBuf>,
    xdg_runtime: Option<PathBuf>,
    xdg_state: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Result<PathBuf, String> {
    if let Some(dir) = delve_ipc.filter(|p| p.is_absolute()) {
        return Ok(dir);
    }
    if let Some(dir) = xdg_runtime.filter(|p| p.is_absolute()) {
        return Ok(dir.join("delve"));
    }
    if let Some(dir) = xdg_state.filter(|p| p.is_absolute()) {
        return Ok(dir.join("delve/ipc"));
    }
    if let Some(home) = home.filter(|p| p.is_absolute()) {
        return Ok(home.join(".local/state/delve/ipc"));
    }
    Err("neither XDG_RUNTIME_DIR, XDG_STATE_HOME, nor HOME is set".into())
}

/// Default per-user IPC socket directory: `$XDG_RUNTIME_DIR/delve`, falling
/// back to `$XDG_STATE_HOME/delve/ipc` or `$HOME/.local/state/delve/ipc`.
pub fn default_ipc_dir() -> Result<PathBuf, String> {
    #[cfg(test)]
    if let Some(dir) = TEST_BASE.with(|base| base.borrow().clone()) {
        return Ok(dir);
    }
    ipc_dir_from(
        std::env::var_os("DELVE_IPC_DIR").map(PathBuf::from),
        std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from),
        std::env::var_os("XDG_STATE_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}

/// Deterministic socket path for `library_dir` inside `base_dir`.
pub fn socket_path_in(base_dir: &Path, library_dir: &Path) -> PathBuf {
    let canonical = std::fs::canonicalize(library_dir).unwrap_or_else(|_| library_dir.to_path_buf());
    #[cfg(unix)]
    let hash = {
        use std::os::unix::ffi::OsStrExt;
        fnv1a_64(canonical.as_os_str().as_bytes())
    };
    #[cfg(not(unix))]
    let hash = fnv1a_64(canonical.to_string_lossy().as_bytes());
    base_dir.join(format!("lib-{hash:016x}.sock"))
}

#[cfg(unix)]
mod unix_impl {
    use super::*;
    use std::fs::{self, Permissions};
    use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};

    /// Attempts to hand off `req` to an already-open Delve window for `library_dir`.
    /// Returns `Ok(true)` if handed off, `Ok(false)` if no live listener exists.
    pub fn try_send(library_dir: &Path, req: &IpcRequest) -> Result<bool, String> {
        let base = default_ipc_dir()?;
        try_send_in(&base, library_dir, req)
    }

    /// Same as `try_send`, using an explicit socket base directory (for tests).
    pub fn try_send_in(base_dir: &Path, library_dir: &Path, req: &IpcRequest) -> Result<bool, String> {
        let mut line = serde_json::to_string(req).map_err(|e| format!("failed to encode IPC request: {e}"))?;
        line.push('\n');
        if line.len() > MAX_PAYLOAD_BYTES {
            return Err(format!("IPC payload exceeds {MAX_PAYLOAD_BYTES} bytes"));
        }
        let path = socket_path_in(base_dir, library_dir);
        let mut stream = match UnixStream::connect(&path) {
            Ok(s) => s,
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => return Ok(false),
            Err(e) => return Err(format!("can't connect to {}: {e}", path.display())),
        };
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
        stream.write_all(line.as_bytes()).map_err(|e| format!("IPC write failed: {e}"))?;
        stream.flush().map_err(|e| format!("IPC flush failed: {e}"))?;

        let mut resp = Vec::new();
        let mut reader = BufReader::new(&stream).take(1024);
        reader.read_until(b'\n', &mut resp).map_err(|e| format!("IPC read failed: {e}"))?;
        let reply = String::from_utf8_lossy(&resp).trim().to_string();
        if reply == "ok" {
            Ok(true)
        } else if reply.is_empty() {
            Err("IPC listener closed without replying".into())
        } else {
            Err(format!("IPC handoff rejected: {reply}"))
        }
    }

    /// RAII single-instance Unix socket listener. Removes its socket file on drop.
    pub struct IpcServer {
        path: PathBuf,
        shutdown: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
    }

    impl IpcServer {
        /// Binds the per-library IPC socket under `default_ipc_dir()`.
        pub fn bind(library_dir: &Path, on_request: impl Fn(IpcRequest) + Send + 'static) -> Result<Self, String> {
            let base = default_ipc_dir()?;
            Self::bind_in(&base, library_dir, on_request)
        }

        /// Binds the per-library IPC socket under `base_dir` (`0700` dir, `0600` socket).
        /// Stale socket files left by a dead listener are cleanly replaced.
        pub fn bind_in(base_dir: &Path, library_dir: &Path, on_request: impl Fn(IpcRequest) + Send + 'static) -> Result<Self, String> {
            fs::create_dir_all(base_dir).map_err(|e| format!("can't create IPC dir {}: {e}", base_dir.display()))?;
            fs::set_permissions(base_dir, Permissions::from_mode(0o700))
                .map_err(|e| format!("can't set 0700 permissions on {}: {e}", base_dir.display()))?;

            let path = socket_path_in(base_dir, library_dir);
            if let Ok(meta) = fs::symlink_metadata(&path) {
                if !meta.file_type().is_socket() {
                    return Err(format!("refusing to replace non-socket path {}", path.display()));
                }
                match UnixStream::connect(&path) {
                    Ok(_) => return Err(format!("another Delve window is already listening on {}", path.display())),
                    Err(e) if matches!(e.kind(), ErrorKind::ConnectionRefused | ErrorKind::NotFound) => {
                        let _ = fs::remove_file(&path);
                    }
                    Err(e) => return Err(format!("can't probe existing socket {}: {e}", path.display())),
                }
            }

            let listener = UnixListener::bind(&path).map_err(|e| format!("can't bind IPC socket {}: {e}", path.display()))?;
            fs::set_permissions(&path, Permissions::from_mode(0o600))
                .map_err(|e| format!("can't set 0600 permissions on {}: {e}", path.display()))?;

            let shutdown = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&shutdown);
            let handle = thread::Builder::new()
                .name("delve-ipc".into())
                .spawn(move || {
                    for incoming in listener.incoming() {
                        if flag.load(Ordering::SeqCst) {
                            break;
                        }
                        if let Ok(stream) = incoming {
                            handle_client(stream, &on_request);
                        }
                    }
                })
                .map_err(|e| {
                    let _ = fs::remove_file(&path);
                    format!("can't spawn IPC thread: {e}")
                })?;

            Ok(Self { path, shutdown, handle: Some(handle) })
        }

        /// The bound Unix socket file path.
        #[cfg(test)]
        pub fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for IpcServer {
        fn drop(&mut self) {
            self.shutdown.store(true, Ordering::SeqCst);
            let _ = UnixStream::connect(&self.path);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
            let _ = fs::remove_file(&self.path);
        }
    }

    fn handle_client(mut stream: UnixStream, on_request: &dyn Fn(IpcRequest)) {
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));

        let mut buf = Vec::new();
        let read_result = BufReader::new(&stream).take((MAX_PAYLOAD_BYTES + 1) as u64).read_until(b'\n', &mut buf);
        if let Err(e) = read_result {
            let _ = write_err(&mut stream, &format!("read error: {e}"));
            return;
        }
        if buf.len() > MAX_PAYLOAD_BYTES {
            let _ = write_err(&mut stream, "payload too large");
            return;
        }
        while matches!(buf.last(), Some(b'\n' | b'\r')) {
            buf.pop();
        }
        if buf.is_empty() {
            let _ = write_err(&mut stream, "empty request");
            return;
        }
        let req: IpcRequest = match serde_json::from_slice(&buf) {
            Ok(req) => req,
            Err(e) => {
                let _ = write_err(&mut stream, &format!("invalid json: {e}"));
                return;
            }
        };
        if let IpcRequest::DeepLink { ref link } = req {
            if let Err(e) = link.validate() {
                let _ = write_err(&mut stream, &e);
                return;
            }
        }
        on_request(req);
        let _ = stream.write_all(b"ok\n");
        let _ = stream.flush();
    }

    fn write_err(stream: &mut UnixStream, msg: &str) -> std::io::Result<()> {
        let clean: String = msg.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
        stream.write_all(format!("err:{clean}\n").as_bytes())?;
        stream.flush()
    }
}

#[cfg(unix)]
pub use unix_impl::{try_send, IpcServer};
#[cfg(all(unix, test))]
pub use unix_impl::try_send_in;

#[cfg(not(unix))]
mod fallback_impl {
    use super::*;

    pub fn try_send(_library_dir: &Path, _req: &IpcRequest) -> Result<bool, String> {
        Ok(false)
    }

    pub struct IpcServer;

    impl IpcServer {
        pub fn bind(_library_dir: &Path, _on_request: impl Fn(IpcRequest) + Send + 'static) -> Result<Self, String> {
            Ok(Self)
        }
    }
}

#[cfg(not(unix))]
pub use fallback_impl::{try_send, IpcServer};
