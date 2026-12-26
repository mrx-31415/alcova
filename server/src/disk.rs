//! How much room a disk has left. Each system says it in its own way.
use anyhow::{Context, Result};
use std::path::Path;

/// Bytes Alcova may still write where this folder is.
#[cfg(unix)]
pub fn free(dir: &Path) -> Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes())?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut s) } != 0 { return Err(std::io::Error::last_os_error()).context("asking how much room the disk has") }
    // Their sizes differ between systems.
    #[allow(clippy::unnecessary_cast)]
    Ok((s.f_bavail as u64).saturating_mul(s.f_frsize as u64))
}
#[cfg(windows)]
pub fn free(dir: &Path) -> Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" { fn GetDiskFreeSpaceExW(dir: *const u16, mine: *mut u64, total: *mut u64, all: *mut u64) -> i32; }
    let path: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut mine = 0u64;
    if unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut mine, std::ptr::null_mut(), std::ptr::null_mut()) } == 0 { return Err(std::io::Error::last_os_error()).context("asking how much room the disk has") }
    Ok(mine)
}

#[cfg(test)]
#[test]
fn a_disk_says_how_much_room_it_has() {
    let t = tempfile::tempdir().unwrap();
    assert!(free(t.path()).unwrap() > 0);
    assert!(free(&t.path().join("none")).is_err());
}
