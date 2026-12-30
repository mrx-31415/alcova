//! How much room a disk has left. Each system says it in its own way.
use anyhow::{Context, Result};
use std::path::Path;

/// Bytes Alcova may still write where this folder is.
pub fn free(dir: &Path) -> Result<u64> { Ok(room(dir)?.0) }
/// The same, and how many bytes the disk has in all.
#[cfg(unix)]
pub fn room(dir: &Path) -> Result<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes())?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut s) } != 0 { return Err(std::io::Error::last_os_error()).context("asking how much room the disk has") }
    // Their sizes differ between systems.
    #[allow(clippy::unnecessary_cast)]
    Ok(((s.f_bavail as u64).saturating_mul(s.f_frsize as u64), (s.f_blocks as u64).saturating_mul(s.f_frsize as u64)))
}
#[cfg(windows)]
pub fn room(dir: &Path) -> Result<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" { fn GetDiskFreeSpaceExW(dir: *const u16, mine: *mut u64, total: *mut u64, all: *mut u64) -> i32; }
    let path: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let (mut mine, mut all) = (0u64, 0u64);
    if unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut mine, &mut all, std::ptr::null_mut()) } == 0 { return Err(std::io::Error::last_os_error()).context("asking how much room the disk has") }
    Ok((mine, all))
}

#[cfg(test)]
#[test]
fn a_disk_says_how_much_room_it_has() {
    let t = tempfile::tempdir().unwrap();
    let (left, all) = room(t.path()).unwrap();
    assert!(left > 0 && all >= left && free(t.path()).unwrap() > 0);
    assert!(free(&t.path().join("none")).is_err());
}
