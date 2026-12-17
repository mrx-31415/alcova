//! What differs between Linux, Mac and Windows. It all lives here, so the rest doesn't have to think of it.
use anyhow::Result;
use std::ffi::CString;
use std::path::Path;

/// A path as ffmpeg wants it: the bytes as they are, or UTF-8 on Windows.
#[cfg(unix)]
pub fn c_path(p: &Path) -> Result<CString> { Ok(CString::new(std::os::unix::ffi::OsStrExt::as_bytes(p.as_os_str()))?) }
#[cfg(windows)]
pub fn c_path(p: &Path) -> Result<CString> { Ok(CString::new(p.to_str().ok_or_else(|| anyhow::anyhow!("the file's name isn't valid text"))?)?) }

/// Nobody else on this computer may read it. On Windows that follows from the folder it is in, such as someone's own.
#[cfg(unix)]
pub fn only_for_me(dir: &Path) -> Result<()> { Ok(std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?) }
#[cfg(windows)]
pub fn only_for_me(_: &Path) -> Result<()> { Ok(()) }

/// A path for the middle of an SQLite address, `file:…?mode=ro`.
pub fn in_address(path: &str) -> String {
    let p = path.replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    if cfg!(windows) { format!("/{}", p.replace('\\', "/")) } else { p }
}

/// Ctrl+C in a terminal, or what systemd, containers and Windows send.
#[cfg(unix)]
pub async fn asked_to_stop() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("listening for the stop signal");
    tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = term.recv() => {} }
}
#[cfg(windows)]
pub async fn asked_to_stop() {
    use tokio::signal::windows;
    let (mut pause, mut close, mut off) = (windows::ctrl_break().expect("listening for Ctrl+Break"), windows::ctrl_close().expect("listening for closing"), windows::ctrl_shutdown().expect("listening for shutting down"));
    tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = pause.recv() => {}, _ = close.recv() => {}, _ = off.recv() => {} }
}
