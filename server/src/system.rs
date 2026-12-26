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
/// Whether this program may read a file, from what its folder listing says: asking each file over a network disk is slow.
/// A file readable by a group this program may not be in counts as readable.
#[cfg(unix)]
pub fn readable(m: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: neither can fail, nor touches memory.
    let me = unsafe { libc::geteuid() };
    me == 0 || m.mode() & 0o044 != 0 || m.uid() == me && m.mode() & 0o400 != 0
}
#[cfg(windows)]
pub fn readable(_: &std::fs::Metadata) -> bool { true }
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

/// When a file changed, in nanoseconds, so that even quick changes are noticed.
pub fn changed_at(m: &std::fs::Metadata) -> i64 {
    let Ok(t) = m.modified() else { return 0 };
    match t.duration_since(std::time::UNIX_EPOCH) { Ok(d) => d.as_nanos() as i64, Err(e) => -(e.duration().as_nanos() as i64) }
}
/// The number a disk gives a file, which stays when it is moved. Windows only tells it for opened files.
#[cfg(unix)]
pub fn inode(m: &std::fs::Metadata) -> Option<i64> { Some(std::os::unix::fs::MetadataExt::ino(m) as i64) }
#[cfg(windows)]
pub fn inode(_: &std::fs::Metadata) -> Option<i64> { None }

/// Whether two paths lead to one file that has only this one name, as with a folder that is connected in two places.
#[cfg(unix)]
pub fn one_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool { use std::os::unix::fs::MetadataExt; a.dev() == b.dev() && a.ino() == b.ino() && a.nlink() < 2 }
#[cfg(windows)]
pub fn one_file(_: &std::fs::Metadata, _: &std::fs::Metadata) -> bool { false }

/// Lets everything else on this computer go first. For helper processes.
#[cfg(unix)]
pub fn step_back() {
    unsafe extern "C" { fn nice(by: std::ffi::c_int) -> std::ffi::c_int; }
    unsafe { nice(10); }
}
#[cfg(windows)]
pub fn step_back() {
    const BELOW_NORMAL: u32 = 0x4000;
    unsafe extern "system" { fn GetCurrentProcess() -> *mut std::ffi::c_void; fn SetPriorityClass(process: *mut std::ffi::c_void, class: u32) -> i32; }
    unsafe { SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL); }
}
/// A new file that nobody else on this computer can read.
pub fn write_secret(to: &Path, what: &[u8]) -> Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(to)?;
    std::io::Write::write_all(&mut f, what)?;
    Ok(f.sync_all()?)
}
