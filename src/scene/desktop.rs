//! What the desktop asks of the window (moved out of `scene.rs`, polish
//! 5d, to make room under its line cap).

/// Reads GNOME's "enable-animations" desktop preference: false means
/// no zoom and no pulses. Missing gsettings, or anything unexpected, means on.
pub fn motion_wanted() -> bool {
    let out = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    match out {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim() != "false",
        _ => true,
    }
}

