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

/// Whether nobody wrote to a file or put another in its place between these two looks.
pub fn untouched(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    { use std::os::unix::fs::MetadataExt; if (a.dev(), a.ino(), a.ctime(), a.ctime_nsec()) != (b.dev(), b.ino(), b.ctime(), b.ctime_nsec()) { return false; } }
    a.len() == b.len() && a.modified().ok() == b.modified().ok()
}

/// Lets everything else on this computer go first. For helper processes.
#[cfg(unix)]
pub fn step_back() {
    unsafe extern "C" { fn nice(by: std::ffi::c_int) -> std::ffi::c_int; }
    unsafe { nice(10); }
}
/// The same for one thread of the server, where a system can do that: on others it would be the whole server.
pub fn thread_steps_back() { #[cfg(target_os = "linux")] step_back(); }
/// Large pieces of memory, such as pictures being made small, go back to the system as soon as they are done with. By
/// itself glibc begins to keep them, for every thread apart: hundreds of megabytes after making many covers.
pub fn give_memory_back() { #[cfg(all(target_os = "linux", target_env = "gnu"))] unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, 1 << 20); } }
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

/// A program and everything it starts, on Windows: all of it ends when this goes, also when this program is killed.
#[cfg(windows)]
pub struct Together(*mut std::ffi::c_void);
// SAFETY: a handle may be used from any thread.
#[cfg(windows)]
unsafe impl Send for Together {}
#[cfg(windows)]
mod jobs {
    use std::ffi::c_void;
    #[repr(C)] #[derive(Default)]
    pub struct Basic { pub times: [i64; 2], pub flags: u32, pub set: [usize; 2], pub most: u32, pub affinity: usize, pub priority: u32, pub scheduling: u32 }
    #[repr(C)] #[derive(Default)]
    pub struct Limits { pub basic: Basic, pub io: [u64; 6], pub memory: [usize; 4] }
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(size_of::<Limits>() == 144);
    unsafe extern "system" {
        pub fn CreateJobObjectW(security: *const c_void, name: *const u16) -> *mut c_void;
        pub fn SetInformationJobObject(job: *mut c_void, class: u32, info: *const c_void, size: u32) -> i32;
        pub fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        pub fn TerminateJobObject(job: *mut c_void, code: u32) -> i32;
        pub fn CloseHandle(handle: *mut c_void) -> i32;
    }
}
#[cfg(windows)]
impl Together {
    pub fn with(child: &std::process::Child) -> Option<Together> {
        const LIMITS: u32 = 9;
        const END_WITH_IT: u32 = 0x2000;
        let l = jobs::Limits { basic: jobs::Basic { flags: END_WITH_IT, ..Default::default() }, ..Default::default() };
        // SAFETY: the handles are this program's own, and the structure has the shape and size Windows expects.
        unsafe {
            let job = jobs::CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() { return None }
            let t = Together(job);
            let ok = jobs::SetInformationJobObject(job, LIMITS, (&raw const l).cast(), size_of::<jobs::Limits>() as u32) != 0
                && jobs::AssignProcessToJobObject(job, std::os::windows::io::AsRawHandle::as_raw_handle(child).cast()) != 0;
            ok.then_some(t)
        }
    }
}
#[cfg(windows)]
impl Drop for Together { fn drop(&mut self) { unsafe { jobs::TerminateJobObject(self.0, 1); jobs::CloseHandle(self.0); } } }
