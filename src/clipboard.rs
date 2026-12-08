//! Clipboard helpers.
//!
//! GNOME on Wayland deliberately ignores clipboard updates from clients that
//! are not focused. That is exactly the situation here: the phone sends text
//! while the Transmitter window sits in the background. GTK reports success
//! (`GdkClipboard::is_local()` becomes true) but no other application can see
//! the new text. `wl-copy` does not have that restriction, so on Wayland we
//! hand the text to it; on X11 the GTK clipboard works regardless of focus.

use std::io::Write;
use std::process::{Command, Stdio};

/// True when a Wayland compositor is available in this session.
pub fn uses_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// Put `text` on the Wayland clipboard through the `wl-copy` helper.
///
/// Returns `false` when `wl-clipboard` is not installed or the helper could not
/// claim the selection.
pub fn copy_with_wl_copy(text: &str) -> bool {
    let Ok(mut child) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };

    if let Some(mut stdin) = child.stdin.take() {
        if stdin.write_all(text.as_bytes()).is_err() {
            let _ = child.kill();
            return false;
        }
    }

    // Without `-f`, wl-copy forks and the parent exits after claiming the
    // selection, so this tells us whether the clipboard was actually updated.
    child.wait().map(|status| status.success()).unwrap_or(false)
}
