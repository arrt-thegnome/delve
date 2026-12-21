//! Pairing and sessions. The server keeps only hashes: the pairing token's
//! (until it's used once) and each session cookie's. A lost phone: remove its
//! WireGuard peer, then `delve-web reset` (or `delve serve reset`).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The session cookie's name.
pub const COOKIE: &str = "delve_session";
/// How long a session cookie lasts: 400 days, the most Chrome keeps one.
pub const COOKIE_DAYS: u64 = 400;

fn pairing_file(state: &Path) -> PathBuf {
    state.join("pairing")
}

fn sessions_file(state: &Path) -> PathBuf {
    state.join("sessions")
}

/// 32 random bytes from the OS, as 64 hex digits.
fn random_hex() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("no random numbers from the OS: {e}"))?;
    Ok(hex(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of `text`, in hex: all the server ever writes of a secret.
pub fn hash(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

/// The state folder, made private (0700) if it's new.
pub fn ensure_state(state: &Path) -> Result<(), String> {
    fs::create_dir_all(state).map_err(|e| format!("can't make {}: {e}", state.display()))?;
    private(state, 0o700);
    Ok(())
}

#[cfg(unix)]
fn private(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
}

#[cfg(not(unix))]
fn private(_path: &Path, _mode: u32) {}

/// Writes `text` to `path`, readable by this user only.
fn write_private(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("can't write {}: {e}", path.display()))?;
    private(path, 0o600);
    Ok(())
}

/// A new one-time pairing link on `origin` (like `http://127.0.0.1:8790`).
/// Replaces any link not used yet. Only the token's hash is kept.
pub fn pair(state: &Path, origin: &str) -> Result<String, String> {
    ensure_state(state)?;
    let token = random_hex()?;
    write_private(&pairing_file(state), &format!("{}\n", hash(&token)))?;
    Ok(format!("{}/pair/{token}", origin.trim_end_matches('/')))
}

/// Uses the pairing link's token: a new session's cookie value, once. A
/// matching token removes the pairing; a wrong one leaves it.
pub fn redeem(state: &Path, token: &str) -> Result<Option<String>, String> {
    let file = pairing_file(state);
    let Ok(kept) = fs::read_to_string(&file) else { return Ok(None) };
    if token.is_empty() || kept.trim() != hash(token) {
        return Ok(None);
    }
    // Used once: gone before the session is handed out.
    fs::remove_file(&file).map_err(|e| format!("can't remove {}: {e}", file.display()))?;
    let session = random_hex()?;
    let path = sessions_file(state);
    let mut out = fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| format!("can't write {}: {e}", path.display()))?;
    writeln!(out, "{}", hash(&session)).map_err(|e| format!("can't write {}: {e}", path.display()))?;
    private(&path, 0o600);
    Ok(Some(session))
}

/// True when `session` (a cookie's value) is a paired phone's.
pub fn known(state: &Path, session: &str) -> bool {
    if session.len() != 64 || !session.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    let want = hash(session);
    fs::read_to_string(sessions_file(state)).is_ok_and(|text| text.lines().any(|line| line.trim() == want))
}

/// Drops the pairing link and every session.
pub fn reset(state: &Path) -> Result<(), String> {
    for file in [pairing_file(state), sessions_file(state)] {
        match fs::remove_file(&file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("can't remove {}: {e}", file.display())),
        }
    }
    Ok(())
}

/// The session cookie's value from a Cookie header.
pub fn cookie_value(header: &str) -> Option<&str> {
    header.split(';').filter_map(|part| part.trim().split_once('=')).find(|(name, _)| *name == COOKIE).map(|(_, value)| value.trim())
}

/// The Set-Cookie header for a new session. HttpOnly and SameSite=Lax:
/// Cloudflare Access signs in on its own site and sends the phone back, and
/// a Strict cookie isn't sent on that way back (every new Access session
/// would open on "Not paired"). Writes still need the pages' own Origin.
/// No Secure: the WireGuard address is plain HTTP.
pub fn set_cookie(session: &str) -> String {
    format!("{COOKIE}={session}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}", COOKIE_DAYS * 24 * 60 * 60)
}
