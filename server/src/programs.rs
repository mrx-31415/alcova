//! Alcova's program for worker machines of every system. This server hands out its own to one of its own system. For
//! another it fetches the one of the same version that was released with it, and checks it, when a machine asks.
use crate::App;
use anyhow::{Context, Result, anyhow, bail, ensure};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Where the releases are. Tests ask nobody but themselves.
fn releases(a: &App) -> String { if cfg!(test) { a.data.join("releases").to_string_lossy().into_owned() } else { "https://github.com/mrx-31415/alcova/releases/download".into() } }
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The largest a program is unpacked to.
const MOST: u64 = 1 << 30;
/// After a failed try, machines that ask by themselves don't start another for this long.
const RETRY: Duration = Duration::from_secs(600);

/// What a release calls the program for a system: the end of the file's name. None: there is none.
fn released(os: &str, arch: &str) -> Option<&'static str> {
    Some(match (os, arch) {
        ("linux", "x86_64") => "linux-amd64.tar.gz",
        ("linux", "aarch64") => "linux-arm64.tar.gz",
        ("macos", "aarch64") => "mac-arm64.tar.gz",
        ("windows", "x86_64") => "windows-amd64.zip",
        _ => return None,
    })
}
/// The program's name on a system.
fn name(os: &str) -> &'static str { if os == "windows" { "alcova.exe" } else { "alcova" } }
fn own(os: &str, arch: &str) -> bool { (os, arch) == (std::env::consts::OS, std::env::consts::ARCH) }

/// Why the last try for a system failed, and when. Held while one is fetched, so two machines don't fetch it twice.
#[derive(Default)]
pub struct Programs { getting: Mutex<()>, failed: Mutex<HashMap<String, (Instant, String)>> }

/// Whether there is an Alcova for this system at all.
pub fn exists(os: &str, arch: &str) -> bool { own(os, arch) || released(os, arch).is_some() }

/// The program for a system, if it is here already.
fn here(a: &App, os: &str, arch: &str) -> Result<Option<PathBuf>> {
    if own(os, arch) { return Ok(Some(std::env::current_exe()?)) }
    if released(os, arch).is_none() { return Ok(None) }
    let folder = format!("{os}-{arch}");
    // Put there by hand: for a server without internet, or one that runs something that wasn't released.
    let by_hand = a.data.join("programs").join(&folder).join(name(os));
    if by_hand.is_file() { return Ok(Some(by_hand)) }
    let kept = a.data.join("cache/programs").join(VERSION).join(&folder).join(name(os));
    Ok(kept.is_file().then_some(kept))
}

/// The program for a system, fetched if it isn't here.
pub fn get(a: &App, os: &str, arch: &str) -> Result<PathBuf> {
    if let Some(p) = here(a, os, arch)? { return Ok(p) }
    let end = released(os, arch).ok_or_else(|| anyhow!("there is no Alcova for {os} {arch}"))?;
    let _one = a.programs.getting.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(p) = here(a, os, arch)? { return Ok(p) }
    let key = format!("{os}-{arch}");
    let all = a.data.join("cache/programs");
    let got = fetch(&releases(a), end, name(os), &all.join(VERSION).join(&key));
    match &got {
        Ok(_) => {
            a.programs.failed.lock().unwrap().remove(&key);
            tracing::info!("fetched Alcova {VERSION} for worker machines with {os} {arch}");
            // Those of earlier versions are of no use any more.
            for e in std::fs::read_dir(&all).into_iter().flatten().flatten().filter(|e| e.file_name() != VERSION) { let _ = std::fs::remove_dir_all(e.path()); }
        }
        Err(e) => {
            tracing::warn!("Alcova {VERSION} for worker machines with {os} {arch} couldn't be fetched: {e:#}");
            a.programs.failed.lock().unwrap().insert(key, (Instant::now(), format!("{e:#}")));
        }
    }
    got
}

/// The hash of the program a machine should run, or why that isn't known now. It never waits for a download: that goes on by itself.
pub fn hash(a: &Arc<App>, os: &str, arch: &str) -> Result<String, Option<String>> {
    if own(os, arch) { return crate::remote::program_hash().map(String::from).map_err(|e| Some(format!("{e:#}"))) }
    match here(a, os, arch) {
        Ok(Some(p)) => return hash_of(&p).map_err(|e| Some(format!("{e:#}"))),
        Ok(None) => {}
        Err(e) => return Err(Some(format!("{e:#}"))),
    }
    if released(os, arch).is_none() { return Err(Some(format!("there is no Alcova for {os} {arch}"))) }
    if let Some((at, why)) = a.programs.failed.lock().unwrap().get(&format!("{os}-{arch}")) && at.elapsed() < RETRY { return Err(Some(why.clone())) }
    if a.programs.getting.try_lock().is_ok() {
        let (a, os, arch) = (a.clone(), os.to_string(), arch.to_string());
        std::thread::spawn(move || { let _ = get(&a, &os, &arch); });
    }
    Err(None)
}

/// A program's hash, read again only when the file changed.
pub fn hash_of(p: &Path) -> Result<String> {
    type Known = HashMap<PathBuf, (SystemTime, u64, String)>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let m = std::fs::metadata(p)?;
    let (changed, size) = (m.modified()?, m.len());
    if let Some((_, _, h)) = KNOWN.lock().unwrap().as_ref().and_then(|k| k.get(p)).filter(|k| (k.0, k.1) == (changed, size)) { return Ok(h.clone()) }
    let mut h = Sha256::new();
    let (mut f, mut b) = (std::fs::File::open(p)?, vec![0u8; 1 << 20]);
    loop { let n = f.read(&mut b)?; if n == 0 { break } h.update(&b[..n]); }
    let h: String = h.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect();
    KNOWN.lock().unwrap().get_or_insert_default().insert(p.into(), (changed, size, h.clone()));
    Ok(h)
}

/// Fetches a release's file, checks it against the hash released beside it, and leaves the program in `to`.
fn fetch(from: &str, end: &str, name: &str, to: &Path) -> Result<PathBuf> {
    let address = format!("{from}/v{VERSION}/alcova-{VERSION}-{end}");
    let mut sum = String::new();
    crate::sources::open(&format!("{address}.sha256"), Duration::from_secs(30))?.take(1000).read_to_string(&mut sum)?;
    let sum = sum.split_whitespace().next().filter(|s| s.len() == 64).context("its checksum isn't one")?.to_ascii_lowercase();
    std::fs::create_dir_all(to)?;
    let (package, part) = (to.join("package.part"), to.join("program.part"));
    let done = || -> Result<PathBuf> {
        crate::sources::download(&address, &sum, &package)?;
        unpack(&package, end.ends_with(".zip"), name, &part)?;
        let at = to.join(name);
        std::fs::rename(&part, &at)?;
        Ok(at)
    }();
    for f in [&package, &part] { let _ = std::fs::remove_file(f); }
    done
}

/// Takes the program out of a release's file, which has it in a folder beside the licence.
fn unpack(package: &Path, zip: bool, name: &str, to: &Path) -> Result<()> {
    let mut out = std::fs::File::create(to)?;
    let mut write = |from: &mut dyn Read| -> Result<()> {
        ensure!(std::io::copy(&mut from.take(MOST + 1), &mut out)? <= MOST, "it is too large");
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(to, std::fs::Permissions::from_mode(0o755))?; }
        Ok(())
    };
    let file = std::fs::File::open(package)?;
    if zip {
        let mut z = zip::ZipArchive::new(file)?;
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            if f.enclosed_name().is_some_and(|p| p.file_name().is_some_and(|n| n == name)) { return write(&mut f) }
        }
    } else {
        for f in tar::Archive::new(flate2::read::GzDecoder::new(file)).entries()? {
            let mut f = f?;
            if f.header().entry_type().is_file() && f.path()?.file_name().is_some_and(|n| n == name) { return write(&mut f) }
        }
    }
    bail!("the program isn't in it")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub(crate) fn tarred(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut t = tar::Builder::new(flate2::write::GzEncoder::new(vec![], flate2::Compression::fast()));
        for (n, b) in files { let mut h = tar::Header::new_gnu(); h.set_size(b.len() as u64); h.set_mode(0o755); t.append_data(&mut h, n, *b).unwrap(); }
        t.into_inner().unwrap().finish().unwrap()
    }
    fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for (n, b) in files { z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(b).unwrap(); }
        z.finish().unwrap().into_inner()
    }

    pub(crate) fn released_in(from: &Path, end: &str, body: &[u8], sum: Option<&str>) {
        let d = from.join(format!("v{VERSION}")); std::fs::create_dir_all(&d).unwrap();
        let f = d.join(format!("alcova-{VERSION}-{end}"));
        std::fs::write(&f, body).unwrap();
        let right: String = Sha256::digest(body).iter().map(|b| format!("{b:02x}")).collect();
        std::fs::write(format!("{}.sha256", f.display()), format!("{}  the file\n", sum.unwrap_or(&right))).unwrap();
    }

    #[test]
    fn a_released_program_is_taken_only_whole_and_with_the_right_checksum() {
        let t = tempfile::tempdir().unwrap();
        let from = t.path().join("releases");
        let release = |end: &str, body: &[u8], sum: Option<&str>| released_in(&from, end, body, sum);
        let get = |end: &str, name: &str| fetch(from.to_str().unwrap(), end, name, &t.path().join("out")).map(|p| std::fs::read(p).unwrap()).map_err(|e| format!("{e:#}"));
        release("mac-arm64.tar.gz", &tarred(&[("a/LICENSE", b"words"), ("a/alcova", b"for a mac")]), None);
        assert_eq!(get("mac-arm64.tar.gz", "alcova").unwrap(), b"for a mac");
        release("windows-amd64.zip", &zipped(&[("a/LICENSE", b"words"), ("a/alcova.exe", b"for windows")]), None);
        assert_eq!(get("windows-amd64.zip", "alcova.exe").unwrap(), b"for windows");
        // Another file under the same name, one without the program, and one that isn't there.
        release("windows-amd64.zip", &zipped(&[("a/alcova.exe", b"something else")]), Some(&"0".repeat(64)));
        assert!(get("windows-amd64.zip", "alcova.exe").unwrap_err().contains("checksum"));
        release("linux-arm64.tar.gz", &tarred(&[("a/LICENSE", b"words")]), None);
        assert!(get("linux-arm64.tar.gz", "alcova").unwrap_err().contains("isn't in it"));
        assert!(get("linux-amd64.tar.gz", "alcova").is_err());
        // What was there before a failed try stays, and nothing half done is left.
        let mut left: Vec<_> = std::fs::read_dir(t.path().join("out")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["alcova", "alcova.exe"]);
    }

    #[test]
    fn a_programs_hash_follows_the_file() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("alcova");
        std::fs::write(&p, "one").unwrap();
        let one = hash_of(&p).unwrap();
        assert_eq!((one.len(), hash_of(&p).unwrap()), (32, one.clone()));
        std::fs::write(&p, "another").unwrap();
        assert_ne!(hash_of(&p).unwrap(), one);
    }

    #[test]
    fn there_is_a_program_for_each_system_a_release_has() {
        for (os, arch) in [("linux", "x86_64"), ("linux", "aarch64"), ("macos", "aarch64"), ("windows", "x86_64")] { assert!(exists(os, arch), "{os} {arch}") }
        assert!(!exists("macos", "x86_64") && !exists("plan9", "x86_64") && name("windows") == "alcova.exe");
    }
}
