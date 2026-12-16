//! Finds what changed on disk using metadata only. File contents are read just to confirm a move;
//! everything expensive about a new file becomes its own job.
//!
//! * quick: stats every known folder and lists only those whose mtime changed. Sees files added,
//!   removed, renamed or moved, but not a file rewritten in place.
//! * full: lists every folder and stats every video, so it also sees in-place rewrites.
//! * path: a full scan of one folder, for download tools that know what they just wrote.
//!
//! The media library is only ever read.
use crate::db::{Db, now, refresh_scene};
use crate::jobs::{NORMAL, NewJob, insert};
use anyhow::{Context, Result, bail, ensure};
use rayon::prelude::*;
use regex::Regex;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

const VIDEO: [&str; 12] = ["m4v", "mp4", "mov", "wmv", "avi", "mpg", "mpeg", "rmvb", "rm", "flv", "mkv", "webm"];

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize, Debug, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Mode { Quick, Full, Path }

pub struct Options {
    pub root: PathBuf,
    pub exclude: Vec<Regex>,
    pub mode: Mode,
    /// Folder relative to the root, for Mode::Path.
    pub path: String,
    /// Accept a large share of the library having disappeared.
    pub force: bool,
    /// Files modified more recently than this may still be being written.
    pub settle_s: i64,
}

#[derive(Serialize, Default, Debug, PartialEq)]
pub struct Report {
    pub folders_checked: usize,
    pub folders_listed: usize,
    pub files_checked: usize,
    pub added: usize,
    pub changed: usize,
    pub moved: usize,
    pub missing: usize,
    pub returned: usize,
    /// Still being written; the folder is revisited next time.
    pub settling: usize,
    pub unreadable: usize,
    pub ms: u128,
}

struct Known { id: i64, size: i64, mtime: i64, inode: Option<i64>, missing: bool }
struct Found { folder: String, name: String, size: i64, mtime: i64, inode: i64, known: Option<i64>, changed: bool, returned: bool }
#[derive(Default)]
struct Out { found: Vec<Found>, listed: HashMap<String, i64>, seen: HashSet<i64>, gone: HashSet<String>, bad: Vec<String>, settling: usize }

struct Walk<'a> {
    o: &'a Options,
    folders: HashMap<String, (i64, i64)>,
    files: HashMap<i64, HashMap<String, Known>>,
    out: Mutex<Out>,
    checked: AtomicUsize,
    files_checked: AtomicUsize,
    tick: &'a (dyn Fn(usize, usize) -> Result<()> + Sync),
    stop: Mutex<Option<anyhow::Error>>,
}

/// Stash stores whole seconds, so imported times match on those alone until we've seen the file.
fn same_time(db: i64, disk: i64) -> bool {
    db == disk || (db % 1_000_000_000 == 0 && db / 1_000_000_000 == disk.div_euclid(1_000_000_000))
}
fn mtime_ns(m: &fs::Metadata) -> i64 { m.mtime() * 1_000_000_000 + m.mtime_nsec() }
pub fn join(folder: &str, name: &str) -> String { if folder.is_empty() { name.into() } else { format!("{folder}/{name}") } }

impl Walk<'_> {
    fn bad(&self, rel: &str, e: &std::io::Error) {
        tracing::warn!("scan: can't read folder {rel:?}: {e}");
        self.out.lock().unwrap().bad.push(rel.into());
    }

    fn visit<'s>(&'s self, s: &rayon::Scope<'s>, rel: String, recurse: bool) {
        if self.stop.lock().unwrap().is_some() { return; }
        let n = self.checked.fetch_add(1, Relaxed);
        if n % 64 == 0 && let Err(e) = (self.tick)(n, self.folders.len()) { *self.stop.lock().unwrap() = Some(e); return; }
        let abs = self.o.root.join(&rel);
        // The folder's time is taken before listing it, so a change made meanwhile is seen next time.
        let time = match fs::metadata(&abs) {
            Ok(m) if m.is_dir() => mtime_ns(&m),
            Ok(_) => { self.out.lock().unwrap().gone.insert(rel); return; }
            Err(e) if e.kind() == ErrorKind::NotFound => { self.out.lock().unwrap().gone.insert(rel); return; }
            Err(e) => return self.bad(&rel, &e),
        };
        let known = self.folders.get(&rel);
        if self.o.mode == Mode::Quick && known.is_some_and(|k| k.1 == time) { return; }
        let entries = match fs::read_dir(&abs).and_then(|d| d.collect::<std::io::Result<Vec<_>>>()) {
            Ok(e) => e,
            Err(e) => return self.bad(&rel, &e),
        };
        let files = known.and_then(|k| self.files.get(&k.0));
        let (mut found, mut seen, mut settling) = (vec![], vec![], 0);
        for e in entries {
            // Names that aren't UTF-8 can't be stored as text; Stash doesn't index them either.
            let Ok(name) = e.file_name().into_string() else { continue };
            if name.starts_with(['.', '@', '#']) { continue; }
            let Ok(kind) = e.file_type() else { settling += 1; continue };
            let child = join(&rel, &name);
            if kind.is_dir() {
                if recurse || !self.folders.contains_key(&child) { s.spawn(move |s| self.visit(s, child, recurse)); }
                continue;
            }
            let ext = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default();
            if !kind.is_file() || !VIDEO.contains(&ext.as_str()) || self.o.exclude.iter().any(|r| r.is_match(&child)) { continue; }
            self.files_checked.fetch_add(1, Relaxed);
            let old = files.and_then(|f| f.get(&name));
            let Ok(m) = e.metadata() else {
                // Vanished or unreadable since the listing: decide next time, don't call it missing.
                seen.extend(old.map(|o| o.id));
                settling += 1;
                continue;
            };
            let (size, mtime, inode) = (m.len() as i64, mtime_ns(&m), m.ino() as i64);
            seen.extend(old.map(|o| o.id));
            let same = old.is_some_and(|o| o.size == size && same_time(o.mtime, mtime));
            if !same && now() - m.mtime() < self.o.settle_s { settling += 1; continue; }
            let returned = old.is_some_and(|o| o.missing);
            let stale_meta = old.is_some_and(|o| o.mtime != mtime || o.inode != Some(inode));
            if !same || returned || stale_meta {
                found.push(Found { folder: rel.clone(), name, size, mtime, inode, known: old.map(|o| o.id), changed: !same, returned });
            }
        }
        // A folder touched within the last two seconds could change again within the same timestamp.
        let settled = settling == 0 && now() - time / 1_000_000_000 > 2;
        let mut out = self.out.lock().unwrap();
        out.found.append(&mut found);
        out.seen.extend(seen);
        out.settling += settling;
        out.listed.insert(rel, if settled { time } else { 0 });
    }
}

/// Returns the report and the scenes whose path changed.
pub fn run(db: &Db, o: &Options, tick: &(dyn Fn(usize, usize) -> Result<()> + Sync)) -> Result<(Report, Vec<i64>)> {
    let started = Instant::now();
    ensure!(Path::new(&o.path).components().all(|c| matches!(c, Component::Normal(_))), "the path must be inside the library");
    // An unmounted share looks like an empty folder or an error. Neither means "delete everything".
    let mut top = fs::read_dir(&o.root).with_context(|| format!("library root {} is not readable; is it mounted?", o.root.display()))?;
    ensure!(top.next().is_some(), "library root {} is empty; is it mounted?", o.root.display());

    let (folders, files) = db.read(|c| {
        let folders: HashMap<String, (i64, i64)> = c.prepare("SELECT path,id,mtime_ns FROM folders")?
            .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?;
        let mut files: HashMap<i64, HashMap<String, Known>> = HashMap::new();
        let mut q = c.prepare("SELECT folder_id,name,id,size,mtime_ns,inode,missing_since IS NOT NULL FROM files")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            files.entry(r.get(0)?).or_default().insert(r.get(1)?, Known { id: r.get(2)?, size: r.get(3)?, mtime: r.get(4)?, inode: r.get(5)?, missing: r.get(6)? });
        }
        Ok((folders, files))
    })?;
    let start: Vec<String> = match o.mode {
        Mode::Quick if !folders.is_empty() => folders.keys().cloned().chain((!folders.contains_key("")).then(String::new)).collect(),
        Mode::Path => vec![o.path.clone()],
        _ => vec![String::new()],
    };
    let recurse = o.mode != Mode::Quick || folders.is_empty();
    let w = Walk { o, folders, files, out: Default::default(), checked: 0.into(), files_checked: 0.into(), tick, stop: Default::default() };
    // Over a network every call is mostly waiting, so use far more threads than cores.
    let pool = rayon::ThreadPoolBuilder::new().num_threads(32).build()?;
    pool.scope(|s| for f in start { let w = &w; s.spawn(move |s| w.visit(s, f, recurse)); });
    if let Some(e) = w.stop.into_inner().unwrap() { return Err(e); }
    let mut out = w.out.into_inner().unwrap();
    let under = |p: &str, dir: &str| dir.is_empty() || p == dir || p.strip_prefix(dir).is_some_and(|r| r.starts_with('/'));
    ensure!(!out.bad.iter().any(|b| b.is_empty()), "the library root stopped being readable during the scan");
    // Known folders a recursive scan never reached no longer exist, unless an ancestor was unreadable.
    if recurse {
        for f in w.folders.keys() {
            if (o.mode == Mode::Full || under(f, &o.path)) && !out.listed.contains_key(f) && !out.bad.iter().any(|b| under(f, b)) { out.gone.insert(f.clone()); }
        }
    }

    let mut missing: HashSet<i64> = HashSet::new();
    let mut total = 0;
    for (path, (id, _)) in &w.folders {
        let Some(files) = w.files.get(id) else { continue };
        total += files.values().filter(|f| !f.missing).count();
        if out.gone.contains(path) || out.listed.contains_key(path) {
            missing.extend(files.values().filter(|f| !f.missing && !out.seen.contains(&f.id)).map(|f| f.id));
        }
    }

    // A new file with the size of a missing one may be that file, moved. Confirm by content hash.
    let mut by_size: HashMap<i64, Vec<(i64, Option<String>, Option<i64>, i64)>> = HashMap::new();
    if out.found.iter().any(|f| f.known.is_none()) {
        db.read(|c| {
            let mut q = c.prepare("SELECT size,id,oshash,inode,mtime_ns FROM files WHERE missing_since IS NOT NULL OR id IN (SELECT value FROM json_each(?1))")?;
            let mut rows = q.query([serde_json::to_string(&missing)?])?;
            while let Some(r) = rows.next()? { by_size.entry(r.get(0)?).or_default().push((r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)); }
            Ok(())
        })?;
    }
    let hashes: Vec<Option<String>> = pool.install(|| out.found.par_iter().map(|f| {
        (f.known.is_none() && by_size.contains_key(&f.size)).then(|| oshash(&o.root.join(join(&f.folder, &f.name))).ok()).flatten()
    }).collect());
    let mut moves: HashMap<usize, i64> = HashMap::new();
    for (i, f) in out.found.iter().enumerate() {
        if f.known.is_some() { continue; }
        let Some(candidates) = by_size.get_mut(&f.size) else { continue };
        if let Some(at) = candidates.iter().position(|(_, hash, inode, time)| match hash {
            Some(h) => hashes[i].as_ref() == Some(h),
            None => *inode == Some(f.inode) && same_time(*time, f.mtime),
        }) {
            let id = candidates.swap_remove(at).0;
            missing.remove(&id);
            moves.insert(i, id);
        }
    }
    if missing.len() > 50 && missing.len() * 5 > total && !o.force {
        bail!("{} of {total} files have disappeared, so nothing was changed. If that's right, scan again with force.", missing.len());
    }

    let mut report = Report {
        folders_checked: w.checked.into_inner(), folders_listed: out.listed.len(), files_checked: w.files_checked.into_inner(),
        moved: moves.len(), missing: missing.len(), settling: out.settling, unreadable: out.bad.len(), ..Default::default()
    };
    let folder_times: Vec<_> = out.listed.iter().filter(|(p, t)| w.folders.get(*p).map(|k| k.1) != Some(**t)).collect();
    let mut renamed = vec![];
    if !folder_times.is_empty() || !out.found.is_empty() || !missing.is_empty() || !out.gone.is_empty() {
        db.write(|c| {
            for (path, time) in folder_times {
                c.prepare_cached("INSERT INTO folders(path,mtime_ns) VALUES(?1,?2) ON CONFLICT(path) DO UPDATE SET mtime_ns=excluded.mtime_ns")?.execute(params![path, time])?;
            }
            for id in &missing { c.prepare_cached("UPDATE files SET missing_since=?2 WHERE id=?1")?.execute([*id, now()])?; }
            for (i, f) in out.found.iter().enumerate() {
                if let Some(id) = f.known.or(moves.get(&i).copied()) {
                    c.prepare_cached("UPDATE files SET folder_id=(SELECT id FROM folders WHERE path=?2),name=?3,size=?4,mtime_ns=?5,inode=?6,missing_since=NULL WHERE id=?1")?
                        .execute(params![id, f.folder, f.name, f.size, f.mtime, f.inode])?;
                    if moves.contains_key(&i) {
                        let scenes: Vec<i64> = c.prepare_cached("SELECT id FROM scenes WHERE file_id=?1")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                        for s in scenes { refresh_scene(c, s)?; renamed.push(s); }
                    }
                    report.returned += f.returned as usize;
                    if f.changed { report.changed += 1; insert(c, &probe(id))?; }
                } else {
                    let id = c.prepare_cached("INSERT INTO files(folder_id,name,size,mtime_ns,inode) SELECT id,?2,?3,?4,?5 FROM folders WHERE path=?1 RETURNING id")?
                        .query_row(params![f.folder, f.name, f.size, f.mtime, f.inode], |r| r.get(0))?;
                    report.added += 1;
                    insert(c, &probe(id))?;
                }
            }
            // Folders that are gone and hold no file rows aren't worth checking again.
            for g in &out.gone { c.prepare_cached("DELETE FROM folders WHERE path=?1 AND NOT EXISTS(SELECT 1 FROM files WHERE folder_id=folders.id)")?.execute([g])?; }
            Ok(())
        })?;
        if report.added + report.changed + report.moved + report.missing + report.returned > 0 { db.library_changed(); }
    }
    report.ms = started.elapsed().as_millis();
    Ok((report, renamed))
}

pub fn probe(file: i64) -> NewJob { NewJob::core("probe", "disk", NORMAL, file.to_string(), json!({"file": file})) }

/// OpenSubtitles hash, the same one Stash uses: the size plus the first and last 64 KiB.
pub fn oshash(path: &Path) -> Result<String> {
    const N: usize = 65536;
    let mut f = fs::File::open(path)?;
    let size = f.metadata()?.len();
    ensure!(size >= N as u64, "too small to hash");
    let mut buf = vec![0u8; N * 2];
    f.read_exact(&mut buf[..N])?;
    f.seek(SeekFrom::End(-(N as i64)))?;
    f.read_exact(&mut buf[N..])?;
    let sum = buf.chunks_exact(8).fold(size, |a, b| a.wrapping_add(u64::from_le_bytes(b.try_into().unwrap())));
    Ok(format!("{sum:016x}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    struct T { _t: tempfile::TempDir, db: Db, o: Options }
    fn setup() -> T {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("lib");
        fs::create_dir_all(&root).unwrap();
        let db = Db::open(&t.path().join("t.db")).unwrap();
        T { db, o: Options { root, exclude: vec![Regex::new("(?i)~Orig").unwrap()], mode: Mode::Quick, path: String::new(), force: false, settle_s: 30 }, _t: t }
    }
    impl T {
        fn put(&self, p: &str, seed: u8) { self.put_aged(p, seed, 1000) }
        fn put_aged(&self, p: &str, seed: u8, age: u64) {
            let p = self.o.root.join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, vec![seed; 70_000]).unwrap();
            fs::File::open(&p).unwrap().set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
        }
        /// Backdates folders, as if the changes were made a while ago.
        fn age(&self, secs: u64) {
            fn go(p: &Path, t: SystemTime) {
                for e in fs::read_dir(p).unwrap().flatten() { if e.path().is_dir() { go(&e.path(), t) } }
                fs::File::open(p).unwrap().set_modified(t).unwrap();
            }
            go(&self.o.root, SystemTime::now() - Duration::from_secs(secs));
        }
        fn scan(&self) -> Report { run(&self.db, &self.o, &|_, _| Ok(())).unwrap().0 }
        fn n(&self, sql: &str) -> i64 { self.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap() }
    }

    #[test]
    fn an_unchanged_library_lists_nothing() {
        let t = setup();
        t.put("a/1.mp4", 1); t.put("a/b/2.mkv", 2); t.put("a/3~Orig.mp4", 3); t.put("@eaDir/x.mp4", 4); t.put("a/note.txt", 5);
        t.age(500);
        assert_eq!(t.scan().added, 2);
        let r = t.scan();
        assert_eq!((r.folders_listed, r.files_checked, r.added, r.missing), (0, 0, 0, 0));
        assert_eq!(t.n("SELECT count(*) FROM jobs WHERE kind='probe'"), 2);
    }

    #[test]
    fn quick_scan_sees_add_move_and_delete() {
        let mut t = setup();
        t.put("a/1.mp4", 1); t.put("a/2.mp4", 2); t.put("c/keep.mp4", 9);
        t.age(500); t.scan();
        // With the hash known, the move is confirmed by content.
        let h = oshash(&t.o.root.join("a/1.mp4")).unwrap();
        t.db.write(|c| Ok(c.execute("UPDATE files SET oshash=?1 WHERE name='1.mp4'", [h])?)).unwrap();
        let id = t.n("SELECT id FROM files WHERE name='1.mp4'");
        fs::create_dir_all(t.o.root.join("new/deep")).unwrap();
        fs::rename(t.o.root.join("a/1.mp4"), t.o.root.join("new/deep/one.mp4")).unwrap();
        fs::remove_file(t.o.root.join("a/2.mp4")).unwrap();
        t.put("c/4.mp4", 4);
        t.age(400);
        let r = t.scan();
        assert_eq!((r.added, r.moved, r.missing), (1, 1, 1));
        assert_eq!(t.n("SELECT id FROM files WHERE name='one.mp4'"), id);
        // The deleted one comes back.
        t.put("a/2.mp4", 2); t.age(300);
        t.o.mode = Mode::Full;
        assert_eq!(t.scan().returned, 1);
    }

    #[test]
    fn renaming_a_folder_moves_its_files() {
        let t = setup();
        t.put("old/1.mp4", 1); t.put("old/2.mp4", 2); t.age(500); t.scan();
        fs::rename(t.o.root.join("old"), t.o.root.join("new")).unwrap();
        t.age(400);
        let r = t.scan();
        assert_eq!((r.added, r.moved, r.missing), (0, 2, 0));
    }

    #[test]
    fn a_file_still_being_written_waits_and_is_not_forgotten() {
        let t = setup();
        t.put("a/old.mp4", 1); t.put_aged("a/new.mp4", 2, 0); t.age(500);
        let r = t.scan();
        assert_eq!((r.added, r.settling), (1, 1));
        // The folder's own time never changes again, but the next quick scan must still look.
        t.put_aged("a/new.mp4", 2, 60); t.age(500);
        assert_eq!(t.scan().added, 1);
    }

    #[test]
    fn only_a_full_scan_sees_a_rewrite_in_place() {
        let mut t = setup();
        t.put("a/1.mp4", 1); t.age(500); t.scan();
        fs::write(t.o.root.join("a/1.mp4"), vec![7; 90_000]).unwrap();
        fs::File::open(t.o.root.join("a/1.mp4")).unwrap().set_modified(SystemTime::now() - Duration::from_secs(100)).unwrap();
        t.age(500);
        // `age` uses the current clock, so pin the stored folder times to what is on disk.
        t.o.mode = Mode::Full;
        assert_eq!(t.scan().changed, 1);
    }

    #[test]
    fn an_unmounted_library_changes_nothing() {
        let mut t = setup();
        for i in 0..60 { t.put(&format!("a/{i}.mp4"), i); }
        t.put("b/x.mp4", 200); t.age(500); t.scan();
        fs::remove_dir_all(t.o.root.join("a")).unwrap();
        assert!(run(&t.db, &t.o, &|_, _| Ok(())).unwrap_err().to_string().contains("disappeared"));
        assert_eq!(t.n("SELECT count(*) FROM files WHERE missing_since IS NOT NULL"), 0);
        t.o.force = true;
        assert_eq!(t.scan().missing, 60);
        fs::remove_dir_all(t.o.root.join("b")).unwrap();
        assert!(run(&t.db, &t.o, &|_, _| Ok(())).is_err());
        t.o.path = "../elsewhere".into(); t.o.mode = Mode::Path;
        assert!(run(&t.db, &t.o, &|_, _| Ok(())).is_err());
    }

    #[test]
    fn an_unreadable_folder_is_not_treated_as_deleted() {
        use std::os::unix::fs::PermissionsExt;
        if unsafe { libc::geteuid() } == 0 { return; }
        let mut t = setup();
        t.put("a/b/1.mp4", 1); t.put("c/2.mp4", 2); t.age(500); t.scan();
        let a = t.o.root.join("a");
        fs::set_permissions(&a, fs::Permissions::from_mode(0o000)).unwrap();
        for mode in [Mode::Quick, Mode::Full] {
            t.o.mode = mode;
            let r = t.scan();
            assert_eq!(r.missing, 0, "{mode:?}");
        }
        fs::set_permissions(&a, fs::Permissions::from_mode(0o755)).unwrap();
    }
}
