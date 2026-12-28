//! Finds what changed on disk, from names, sizes and times only. Contents are read just to recognise a file that moved;
//! everything slow about a new file becomes work for later.
//!
//! * quick: asks every known folder for its time and lists only those that changed. Sees files added, removed, renamed or
//!   moved, but not one rewritten in place.
//! * full: lists every folder and looks at every video.
//! * path: a full scan of one folder, for download tools that know what they just wrote.
//!
//! Files are only ever read. One that is gone is marked, and keeps everything that is known about it.
use crate::db::{Db, now};
use crate::media::{VIDEO, oshash};
use crate::tree::{self, Spot, Trees};
use crate::{captions, scenes, system, work};
use anyhow::{Context, Result, bail, ensure};
use rayon::prelude::*;
use regex::Regex;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use utoipa::ToSchema;

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize, Debug, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Mode { Quick, Full, Path }

pub struct Options {
    pub mode: Mode,
    /// For `Mode::Path`: the folder as it is on this computer.
    pub path: Option<PathBuf>,
    pub skip: Vec<Regex>,
    pub patterns: Patterns,
    /// Accept that a large part of the library is gone.
    pub force: bool,
    /// Files changed more recently than this may still be being written.
    pub settle_s: i64,
}

/// What a scan found
#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone, ToSchema)]
#[serde(default)]
pub struct Found {
    pub added: usize, /** Rewritten in place */ pub changed: usize, pub moved: usize, /** Gone since the last scan */ pub missing: usize, /** Were gone and are there again */ pub returned: usize,
    /// Still being written; they are looked at again soon
    pub waiting: usize,
    pub unreadable: usize, /** Library folders that can't be reached, such as on a disk that is off */ pub offline: usize,
    pub folders: usize, pub files: usize,
}

/// Names to leave out, separated by commas. `*` stands for anything; capitals don't matter.
pub fn skips(text: &str) -> Vec<Regex> {
    text.split([',', '\n']).map(str::trim).filter(|p| !p.is_empty()).filter_map(|p| Regex::new(&format!("(?i)^{}$", p.split('*').map(regex::escape).collect::<Vec<_>>().join(".*"))).ok()).collect()
}

/// One pattern for whole paths, as Stash reads it: capitals don't matter.
pub fn pattern(p: &str) -> Option<Regex> { if p.trim().is_empty() { return None; } regex::RegexBuilder::new(p).case_insensitive(true).build().ok() }
/// The same as names for `skips`, if a pattern for whole paths can be written that way: `-sample\.(mp4|mkv)$` is
/// `*-sample.mp4` and `*-sample.mkv`. None if it says more than names can, such as which folder something is in.
pub fn as_names(p: &str) -> Option<Vec<String>> {
    let (p, ends) = match p.strip_suffix('$') { Some(x) if !x.ends_with('\\') => (x, true), _ => (p, false) };
    let p = p.strip_prefix("^.*").or_else(|| p.strip_prefix(".*")).unwrap_or(p);
    let (p, ends) = match p.strip_suffix(".*") { Some(x) if !x.ends_with('\\') => (x, false), _ => (p, ends) };
    let plain = |c: char| !r"\.*+?()[]{}|^$,".contains(c) && !c.is_control();
    let mut all = vec![String::new()];
    let mut rest = p.chars();
    while let Some(c) = rest.next() {
        let one = match c {
            '\\' => vec![rest.next().filter(|c| c.is_ascii_punctuation() && !"*,".contains(*c))?.to_string()],
            // A dot stands for any character. Before the ending of a file's name only a dot is meant.
            '.' if ends && !rest.as_str().is_empty() && rest.as_str().chars().all(|c| c.is_ascii_alphanumeric() || "(?:|)".contains(c)) => vec![".".into()],
            '(' => {
                let (inside, after) = rest.as_str().split_once(')')?;
                let of: Vec<String> = inside.strip_prefix("?:").unwrap_or(inside).split('|').map(String::from).collect();
                if of.iter().any(|x| !x.chars().all(plain)) { return None; }
                rest = after.chars();
                of
            }
            c if plain(c) => vec![c.to_string()],
            _ => return None,
        };
        if matches!(rest.as_str().chars().next(), Some('*' | '+' | '?' | '{')) || all.len() * one.len() > 20 { return None; }
        all = all.iter().flat_map(|a| one.iter().map(move |o| format!("{a}{o}"))).collect();
    }
    all.into_iter().map(|n| {
        let (n, front) = match n.strip_prefix('/') { Some(x) => (x, ""), None => (n.as_str(), "*") };
        let (n, back) = match n.strip_suffix('/') { Some(x) if !ends => (x, ""), _ => (n, if ends { "" } else { "*" }) };
        let name = format!("{front}{n}{back}");
        (!n.is_empty() && !n.contains('/') && name.trim() == name).then_some(name)
    }).collect()
}
/// Whole paths to leave out.
#[derive(Default, Clone)]
pub struct Patterns { pub all: Vec<Regex>, /** Folders here, and what they are called where the patterns come from */ pub named: Vec<(String, String)> }
impl Patterns {
    /// A folder is tried with a slash behind it, as Stash does: a pattern for files that fits its name doesn't leave it out.
    fn fits(&self, path: &Path, folder: bool) -> bool {
        if self.all.is_empty() { return false; }
        let mut p = crate::stash::here(&self.named, &path.to_string_lossy());
        if folder { p.push('/'); }
        self.all.iter().any(|r| r.is_match(&p))
    }
}

struct Root { id: i64, path: PathBuf }
struct Known { id: i64, size: i64, mtime: i64, inode: Option<i64>, missing: bool, captions: Option<bool> }
struct File { root: i64, folder: String, name: String, size: i64, mtime: i64, inode: Option<i64>, known: Option<i64>, changed: bool, returned: bool, captions: bool }
#[derive(Default)]
struct Out { found: Vec<File>, listed: HashMap<String, i64>, seen: HashSet<i64>, gone: HashSet<String>, bad: Vec<String>, waiting: usize, /** For each folder that was listed: the videos in it with captions */ captioned: HashMap<String, HashSet<String>> }

struct Walk<'a> {
    o: &'a Options,
    root: &'a Root,
    folders: HashMap<String, (i64, i64)>,
    files: &'a HashMap<i64, HashMap<String, Known>>,
    out: Mutex<Out>,
    checked: &'a AtomicUsize,
    files_checked: &'a AtomicUsize,
    /// Told how many folders and files were looked at so far.
    tick: &'a (dyn Fn(usize, usize) + Sync),
}

/// Stash keeps whole seconds, so times from there match on those alone until the file was seen once.
fn same_time(db: i64, disk: i64) -> bool { db == disk || (db % 1_000_000_000 == 0 && db.div_euclid(1_000_000_000) == disk.div_euclid(1_000_000_000)) }
fn seconds_since(t: i64) -> i64 { now() - t.div_euclid(1_000_000_000) }
fn join(folder: &str, name: &str) -> String { if folder.is_empty() { name.into() } else { format!("{folder}/{name}") } }
fn under(p: &str, dir: &str) -> bool { dir.is_empty() || p == dir || p.strip_prefix(dir).is_some_and(|r| r.starts_with('/')) }
fn at(root: &Path, rel: &str) -> PathBuf { if rel.is_empty() { root.into() } else { root.join(rel) } }

impl Walk<'_> {
    fn bad(&self, rel: &str, e: &std::io::Error) {
        tracing::warn!("can't read the folder {}: {e}", at(&self.root.path, rel).display());
        self.out.lock().unwrap().bad.push(rel.into());
    }
    fn visit<'s>(&'s self, s: &rayon::Scope<'s>, rel: String, recurse: bool, spot: Option<Spot>) {
        if let Some(x) = &spot { x.begin(); }
        (self.tick)(self.checked.fetch_add(1, Relaxed) + 1, self.files_checked.load(Relaxed));
        let abs = at(&self.root.path, &rel);
        // The folder's time is taken before listing it, so a change made meanwhile is seen next time.
        let time = match fs::metadata(&abs) {
            Ok(m) if m.is_dir() => system::changed_at(&m),
            Ok(_) => { self.out.lock().unwrap().gone.insert(rel); return; }
            Err(e) if e.kind() == ErrorKind::NotFound => { self.out.lock().unwrap().gone.insert(rel); return; }
            Err(e) => { if let Some(x) = &spot { x.unreadable(); } return self.bad(&rel, &e) }
        };
        let known = self.folders.get(&rel);
        // A folder that was last listed before captions were looked for is listed once more.
        if self.o.mode == Mode::Quick && known.is_some_and(|k| k.1 == time && !self.files.get(&k.0).is_some_and(|f| f.values().any(|f| !f.missing && f.captions.is_none()))) { return; }
        let entries = match fs::read_dir(&abs).and_then(|d| d.collect::<std::io::Result<Vec<_>>>()) { Ok(e) => e, Err(e) => { if let Some(x) = &spot { x.unreadable(); } return self.bad(&rel, &e) } };
        let captioned = captions::captioned(entries.iter().filter_map(|e| e.file_name().into_string().ok()).collect::<Vec<_>>().iter().map(String::as_str));
        let files = known.and_then(|k| self.files.get(&k.0));
        let (mut found, mut seen, mut waiting) = (vec![], vec![], 0);
        for e in entries {
            // A name that isn't valid text can't be stored. Those starting with these belong to the system or to a NAS.
            let Ok(name) = e.file_name().into_string() else { continue };
            if name.starts_with(['.', '@', '#', '$']) || name == "System Volume Information" { continue; }
            let old = files.and_then(|f| f.get(&name));
            let Ok(kind) = e.file_type() else { seen.extend(old.map(|o| o.id)); waiting += 1; continue };
            let video = name.rsplit_once('.').is_some_and(|x| VIDEO.iter().any(|v| x.1.eq_ignore_ascii_case(v)));
            // A link counts as what it leads to, unless that is a folder it is in itself.
            let target = if kind.is_symlink() { fs::metadata(e.path()).ok() } else { None };
            let folder = kind.is_dir() || target.as_ref().is_some_and(|t| t.is_dir()) && fs::canonicalize(e.path()).is_ok_and(|t| !fs::canonicalize(&abs).is_ok_and(|a| a.starts_with(t)));
            if !folder && !(video && (kind.is_file() || target.as_ref().is_some_and(|t| t.is_file()))) { continue; }
            if self.o.skip.iter().any(|r| r.is_match(&name)) || self.o.patterns.fits(&e.path(), folder) {
                // What is in the library already stays, also if it is skipped from now on.
                if !folder { seen.extend(old.map(|o| o.id)); continue; }
                if !self.folders.contains_key(&join(&rel, &name)) { continue; }
            }
            if folder {
                let child = join(&rel, &name);
                if recurse || !self.folders.contains_key(&child) { let next = spot.as_ref().map(|x| x.enter(&name)); s.spawn(move |s| self.visit(s, child, recurse, next)); }
                continue;
            }
            self.files_checked.fetch_add(1, Relaxed);
            if let Some(x) = &spot { x.video(); }
            seen.extend(old.map(|o| o.id));
            // Gone or unreadable since the folder was listed: decide next time, and don't call it missing.
            let Some(m) = target.or_else(|| e.metadata().ok()) else { waiting += 1; continue };
            let (size, mtime, inode) = (m.len() as i64, system::changed_at(&m), system::inode(&m));
            let same = old.is_some_and(|o| o.size == size && same_time(o.mtime, mtime));
            if !same && (0..self.o.settle_s).contains(&seconds_since(mtime)) { waiting += 1; continue; }
            let returned = old.is_some_and(|o| o.missing);
            if !same || returned || old.is_some_and(|o| o.mtime != mtime || o.inode != inode) {
                let captions = has_captions(&captioned, &name);
                found.push(File { captions, root: self.root.id, folder: rel.clone(), name, size, mtime, inode, known: old.map(|o| o.id), changed: !same, returned });
            }
        }
        // A folder touched within the last two seconds could change again within the same timestamp.
        let settled = waiting == 0 && !(0..=2).contains(&seconds_since(time));
        let mut out = self.out.lock().unwrap();
        out.found.append(&mut found);
        out.seen.extend(seen);
        out.waiting += waiting;
        out.captioned.insert(rel.clone(), captioned);
        out.listed.insert(rel, if settled { time } else { 0 });
    }
}

/// Whether this is a file, by asking its disk. The system otherwise remembers what a network disk said a moment ago.
#[cfg(target_os = "linux")]
fn asked(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
    let mut s: libc::statx = unsafe { std::mem::zeroed() };
    unsafe { libc::statx(libc::AT_FDCWD, path.as_ptr(), libc::AT_STATX_FORCE_SYNC, libc::STATX_BASIC_STATS, &mut s) == 0 && u32::from(s.stx_mode) & libc::S_IFMT == libc::S_IFREG }
}
#[cfg(not(target_os = "linux"))]
fn asked(p: &Path) -> bool { p.is_file() }
/// What a trial look has seen so far.
#[derive(Default)]
pub struct Seen { pub videos: AtomicUsize, pub folders: AtomicUsize }
/// Goes through these folders as a full look does, and changes nothing. Whether it got to the end in the time it may take.
pub fn try_out(folders: &[PathBuf], skip: &[Regex], most: std::time::Duration, seen: &Seen, trees: &Trees) -> Result<bool> {
    let until = std::time::Instant::now() + most;
    fn visit<'s>(s: &rayon::Scope<'s>, dir: PathBuf, spot: Spot, skip: &'s [Regex], seen: &'s Seen, until: std::time::Instant) {
        if std::time::Instant::now() > until { return; }
        spot.begin();
        seen.folders.fetch_add(1, Relaxed);
        let entries = fs::read_dir(&dir);
        if entries.is_err() { spot.unreadable(); }
        for e in entries.into_iter().flatten().flatten() {
            let Ok(name) = e.file_name().into_string() else { continue };
            if name.starts_with(['.', '@', '#', '$']) || skip.iter().any(|r| r.is_match(&name)) { continue; }
            // Links to folders aren't followed: one could lead back to where it is.
            if e.file_type().is_ok_and(|k| k.is_dir()) { let next = spot.enter(&name); s.spawn(move |s| visit(s, e.path(), next, skip, seen, until)); continue; }
            if name.rsplit_once('.').is_some_and(|x| VIDEO.iter().any(|v| x.1.eq_ignore_ascii_case(v))) && asked(&e.path()) { seen.videos.fetch_add(1, Relaxed); spot.video(); }
        }
    }
    let pool = rayon::ThreadPoolBuilder::new().num_threads(32).build()?;
    let all: Vec<_> = folders.iter().map(|f| (f, tree::plant(trees, f))).collect();
    pool.scope(|s| for (f, t) in &all { let spot = t.top(); s.spawn(move |s| visit(s, f.to_path_buf(), spot, skip, seen, until)); });
    for (_, t) in &all { t.finish(); }
    Ok(std::time::Instant::now() <= until)
}

fn has_captions(some: &HashSet<String>, name: &str) -> bool { !some.is_empty() && name.rsplit_once('.').is_some_and(|n| some.contains(&n.0.to_lowercase())) }

#[cfg(test)]
pub fn run(db: &Db, o: &Options, tick: &(dyn Fn(usize, usize) + Sync)) -> Result<(Found, Vec<i64>)> { run_shown(db, o, tick, None) }
/// What was found, and the scenes that look different because of it. The folders that are looked through as a whole are drawn in `trees`.
pub fn run_shown(db: &Db, o: &Options, tick: &(dyn Fn(usize, usize) + Sync), trees: Option<&Trees>) -> Result<(Found, Vec<i64>)> {
    let (roots, mut folders, files) = db.read(|c| {
        let roots: Vec<Root> = c.prepare("SELECT id,path FROM roots ORDER BY id")?.query_map([], |r| Ok(Root { id: r.get(0)?, path: r.get::<_, String>(1)?.into() }))?.collect::<rusqlite::Result<_>>()?;
        let mut folders: HashMap<i64, HashMap<String, (i64, i64)>> = HashMap::new();
        let mut q = c.prepare("SELECT root_id,path,id,coalesce(mtime_ns,0) FROM folders")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? { folders.entry(r.get(0)?).or_default().insert(r.get(1)?, (r.get(2)?, r.get(3)?)); }
        let mut files: HashMap<i64, HashMap<String, Known>> = HashMap::new();
        let mut q = c.prepare("SELECT folder_id,name,id,size,mtime_ns,inode,missing_since IS NOT NULL,captions FROM files")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? { files.entry(r.get(0)?).or_default().insert(r.get(1)?, Known { id: r.get(2)?, size: r.get(3)?, mtime: r.get(4)?, inode: r.get(5)?, missing: r.get(6)?, captions: r.get(7)? }); }
        Ok((roots, folders, files))
    })?;
    // Which folder of the library it is, if only one was asked for.
    let only = match &o.path {
        Some(p) => Some(roots.iter().filter_map(|r| Some((r.id, p.strip_prefix(&r.path).ok()?.iter().map(|x| x.to_str()).collect::<Option<Vec<_>>>()?.join("/")))).min_by_key(|x| x.1.len()).context("that folder isn't in a library")?),
        None => None,
    };
    let (checked, files_checked) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let mut f = Found::default();
    let (mut found, mut missing, mut listed, mut gone, mut captioned) = (vec![], HashSet::new(), vec![], vec![], vec![]);
    let mut lost: Option<(usize, usize)> = None;
    // Over a network every question is mostly waiting, so use far more threads than cores.
    let pool = rayon::ThreadPoolBuilder::new().num_threads(32).build()?;
    for root in roots.iter().filter(|r| only.as_ref().is_none_or(|x| x.0 == r.id)) {
        let folders = folders.remove(&root.id).unwrap_or_default();
        let total: usize = folders.values().filter_map(|x| files.get(&x.0)).flat_map(HashMap::values).filter(|f| !f.missing).count();
        // A disk that isn't there looks like an empty folder or an error. Neither means that everything was deleted.
        let there = fs::read_dir(&root.path).is_ok_and(|mut d| total == 0 || d.next().is_some());
        if !there { tracing::warn!("{} can't be reached", root.path.display()); f.offline += 1; continue; }
        let start: Vec<String> = match (&only, o.mode) {
            (Some((_, rel)), _) => vec![rel.clone()],
            (_, Mode::Quick) if !folders.is_empty() => folders.keys().cloned().chain((!folders.contains_key("")).then(String::new)).collect(),
            _ => vec![String::new()],
        };
        let recurse = o.mode != Mode::Quick || folders.is_empty();
        let w = Walk { o, root, folders, files: &files, out: Mutex::default(), checked: &checked, files_checked: &files_checked, tick };
        // A look at all of it: every folder is reached from the top, also when no videos are known yet.
        let whole = start.len() == 1 && start[0].is_empty() && (recurse || total == 0);
        let tree = trees.filter(|_| whole).map(|t| tree::plant(t, &root.path));
        pool.scope(|s| for f in start { let w = &w; let spot = tree.as_ref().map(|t| t.top()); s.spawn(move |s| w.visit(s, f, recurse, spot)); });
        if let Some(t) = &tree { t.finish(); }
        let mut out = w.out.into_inner().unwrap();
        if out.bad.iter().any(|b| b.is_empty()) { f.offline += 1; continue; }
        // Known folders that looking everywhere never reached no longer exist, unless something above them can't be read.
        if recurse {
            let top = only.as_ref().map_or("", |x| &x.1);
            for p in w.folders.keys() { if under(p, top) && !out.listed.contains_key(p) && !out.bad.iter().any(|b| under(p, b)) { out.gone.insert(p.clone()); } }
        }
        // The link to a folder is still here, but leads nowhere: its disk is off. So what was in it isn't gone either.
        let away: Vec<String> = out.gone.iter().filter(|p| fs::symlink_metadata(at(&root.path, p)).is_ok_and(|m| m.is_symlink())).cloned().collect();
        out.bad.extend(away);
        out.gone.retain(|p| !out.bad.iter().any(|b| under(p, b)));
        let unreadable = out.bad.iter().filter(|p| !out.bad.iter().any(|b| b != *p && under(p, b))).count();
        let here: Vec<i64> = w.folders.iter().filter(|(p, _)| out.gone.contains(*p) || out.listed.contains_key(*p)).filter_map(|(_, x)| files.get(&x.0)).flat_map(HashMap::values).filter(|f| !f.missing && !out.seen.contains(&f.id)).map(|f| f.id).collect();
        if here.len() > 50 && here.len() * 5 > total { lost = Some((lost.map_or(0, |l| l.0) + here.len(), lost.map_or(0, |l| l.1) + total)); }
        missing.extend(here);
        (f.waiting, f.unreadable) = (f.waiting + out.waiting, f.unreadable + unreadable);
        listed.extend(out.listed.into_iter().filter(|(p, t)| w.folders.get(p).map(|k| k.1) != Some(*t)).map(|(p, t)| (root.id, p, t)));
        // Files that were known already and have captions since, or no longer.
        for (p, some) in &out.captioned { for (name, f) in w.folders.get(p).and_then(|k| files.get(&k.0)).into_iter().flatten() { let has = has_captions(some, name); if out.seen.contains(&f.id) && f.captions != Some(has) { captioned.push((f.id, has, f.captions.unwrap_or(false) != has)); } } }
        gone.extend(out.gone.into_iter().map(|p| (root.id, p)));
        found.append(&mut out.found);
    }
    (f.folders, f.files) = (checked.into_inner(), files_checked.into_inner());

    // A new file with the size of a missing one may be that file, moved. Its content decides.
    type Candidate = (i64, Option<String>, Option<i64>, i64);
    let mut by_size: HashMap<i64, Vec<Candidate>> = HashMap::new();
    if found.iter().any(|f| f.known.is_none()) {
        db.read(|c| {
            let mut q = c.prepare("SELECT size,id,(SELECT value FROM fingerprints WHERE file_id=files.id AND type='oshash'),inode,mtime_ns FROM files WHERE missing_since IS NOT NULL OR id IN (SELECT value FROM json_each(?1))")?;
            let mut rows = q.query([serde_json::to_string(&missing)?])?;
            while let Some(r) = rows.next()? { by_size.entry(r.get(0)?).or_default().push((r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)); }
            Ok(())
        })?;
    }
    let path_of: HashMap<i64, &Path> = roots.iter().map(|r| (r.id, &*r.path)).collect();
    let hashes: Vec<Option<String>> = pool.install(|| found.par_iter().map(|f| (f.known.is_none() && by_size.contains_key(&f.size)).then(|| oshash(&path_of[&f.root].join(join(&f.folder, &f.name))).ok()).flatten()).collect());
    let mut moves: HashMap<usize, i64> = HashMap::new();
    for (i, f) in found.iter().enumerate().filter(|(_, f)| f.known.is_none()) {
        let Some(candidates) = by_size.get_mut(&f.size) else { continue };
        if let Some(k) = candidates.iter().position(|(_, hash, inode, time)| match hash { Some(h) => hashes[i].as_ref() == Some(h), None => inode.is_some() && *inode == f.inode && same_time(*time, f.mtime) }) {
            let id = candidates.swap_remove(k).0;
            missing.remove(&id);
            moves.insert(i, id);
        }
    }
    if let (Some((n, of)), false) = (lost, o.force || missing.len() <= 50) { bail!("{n} of {of} files are gone, so nothing was changed. Is every disk connected?"); }

    (f.moved, f.missing) = (moves.len(), missing.len());
    if listed.is_empty() && found.is_empty() && missing.is_empty() && gone.is_empty() && captioned.is_empty() { return Ok((f, vec![])); }
    let scenes = db.write(|c| {
        let mut touched: BTreeSet<i64> = BTreeSet::new();
        for (root, path, time) in &listed { c.prepare_cached("INSERT INTO folders(root_id,path,mtime_ns) VALUES(?1,?2,?3) ON CONFLICT DO UPDATE SET mtime_ns=excluded.mtime_ns")?.execute(params![root, path, time])?; }
        for id in &missing { c.prepare_cached("UPDATE files SET missing_since=?2 WHERE id=?1")?.execute([*id, now()])?; touched.extend(scene_of(c, *id)?); }
        for (id, has, other) in &captioned { c.prepare_cached("UPDATE files SET captions=?2 WHERE id=?1")?.execute(params![id, has])?; if *other { touched.extend(scene_of(c, *id)?); } }
        for (i, x) in found.iter().enumerate() {
            let folder: i64 = c.prepare_cached("SELECT id FROM folders WHERE root_id=?1 AND path=?2")?.query_row(params![x.root, x.folder], |r| r.get(0))?;
            let moved = moves.get(&i);
            if let Some(id) = x.known.or(moved.copied()) {
                c.prepare_cached("UPDATE files SET folder_id=?2,name=?3,size=?4,mtime_ns=?5,inode=?6,captions=?7,missing_since=NULL WHERE id=?1")?.execute(params![id, folder, x.name, x.size, x.mtime, x.inode, x.captions])?;
                if moved.is_some() || x.returned || x.changed { touched.extend(scene_of(c, id)?); }
                f.returned += x.returned as usize;
                if x.changed && moved.is_none() { f.changed += 1; work::add(c, &work::read(id))?; }
            } else {
                c.prepare_cached("INSERT INTO files(folder_id,name,size,mtime_ns,inode,added_at,captions) VALUES(?1,?2,?3,?4,?5,?6,?7)")?.execute(params![folder, x.name, x.size, x.mtime, x.inode, now(), x.captions])?;
                f.added += 1;
                work::add(c, &work::read(c.last_insert_rowid()))?;
            }
        }
        // Folders that are gone and that no file is known from aren't worth asking about again.
        for (root, path) in &gone { c.prepare_cached("DELETE FROM folders WHERE root_id=?1 AND path=?2 AND NOT EXISTS(SELECT 1 FROM files WHERE folder_id=folders.id)")?.execute(params![root, path])?; }
        for s in &touched { choose_file(c, *s)?; scenes::words_changed(c, *s)?; }
        Ok(touched.into_iter().collect())
    })?;
    Ok((f, scenes))
}
fn scene_of(c: &Connection, file: i64) -> Result<Option<i64>> { use rusqlite::OptionalExtension; Ok(c.prepare_cached("SELECT scene_id FROM scene_files WHERE file_id=?1")?.query_row([file], |r| r.get(0)).optional()?) }
/// A scene with several files plays one that is there. If that is already so, nothing changes.
pub fn choose_file(c: &Connection, scene: i64) -> Result<()> {
    c.prepare_cached("UPDATE scenes SET file_id=coalesce((SELECT x.file_id FROM scene_files x JOIN files f ON f.id=x.file_id WHERE x.scene_id=?1 AND f.missing_since IS NULL ORDER BY f.height DESC,f.id LIMIT 1),file_id,(SELECT min(file_id) FROM scene_files WHERE scene_id=?1))
        WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM files WHERE id=scenes.file_id AND missing_since IS NULL)")?.execute([scene])?;
    Ok(())
}
/// Whether a folder can be in a library, and the form its address is kept in.
pub fn usable(path: &str) -> Result<PathBuf> {
    let p = Path::new(path.trim());
    ensure!(p.is_absolute(), "Give the whole address of the folder, from its beginning");
    ensure!(p.is_dir(), "There is no such folder on the computer Alcova runs on, or it may not open it");
    ensure!(!p.components().any(|c| matches!(c, std::path::Component::ParentDir)), "Leave out the .. in the address");
    Ok(p.components().collect())
}
