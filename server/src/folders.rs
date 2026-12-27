//! Where Alcova keeps the files it makes. They are in the data folder, unless one folder for all of them or one for a
//! kind is set in config.toml. The database, keys and plugins stay in the data folder: a database on a network disk can
//! break, and a plugin's programs stop working when they are moved.
//!
//! config.toml says what is wanted. What is used is in the database, and follows once the files were moved: they are
//! copied, then used from their new place, and only then deleted from the old one. Each folder gets a file that says it is
//! this Alcova's, so a disk that is off is not taken for an empty folder, and nothing is written where it would be.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::problem::{Json, Problem, R};
use crate::{App, db, disk, work};
use anyhow::{Context, Result, bail, ensure};
use axum::extract::State;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(show, change, stop)).routes(routes!(sizes)).routes(routes!(without)) }

#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "lowercase")]
#[schema(as = StorageKind)]
pub enum Kind {
    /** Previews, timelines and clips of moments */ Previews, /** Pictures in the sizes that lists show */ Small,
    /** Covers and photos as they came */ Pictures, /** What plugins saw in videos, to search by picture */ Vectors, /** Copies of Stash's database */ Archive,
}
pub const KINDS: [Kind; 5] = [Kind::Previews, Kind::Small, Kind::Pictures, Kind::Vectors, Kind::Archive];
/// Where each folder is in the data folder, and in one that was chosen.
const PARTS: [(Kind, &str, &str); 8] = [
    (Kind::Previews, "cache/previews", "previews"), (Kind::Previews, "cache/sprites", "sprites"), (Kind::Previews, "cache/moments", "moments"),
    (Kind::Small, "cache/pictures", "small/pictures"), (Kind::Small, "cache/sized", "small/sized"),
    (Kind::Pictures, "pictures", "pictures"), (Kind::Vectors, "visual", "visual"), (Kind::Archive, "archive", "archive"),
];
/// Says whose folder it is.
const MARK: &str = ".alcova";
/// Left free on a disk that files are moved to.
const SPARE: u64 = 500_000_000;

/// Folders for what Alcova makes, as in config.toml. What isn't set is in the data folder
#[derive(Serialize, Deserialize, ToSchema, Clone, Default, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
#[schema(as = StoragePlaces)]
pub struct Places {
    /** For everything below that has no folder of its own */ pub all: Option<String>,
    /** Previews, timelines and clips of moments */ pub previews: Option<String>, /** Pictures in the sizes that lists show */ pub small: Option<String>,
    /** Covers and photos as they came */ pub pictures: Option<String>, /** What plugins saw in videos, to search by picture */ pub vectors: Option<String>,
    /** Copies of Stash's database */ pub archive: Option<String>,
}
impl Places {
    fn own(&self, k: Kind) -> &Option<String> { match k { Kind::Previews => &self.previews, Kind::Small => &self.small, Kind::Pictures => &self.pictures, Kind::Vectors => &self.vectors, Kind::Archive => &self.archive } }
    /// The folder for a kind, or None for the data folder. Written another way, it is still the same folder.
    pub fn of(&self, k: Kind) -> Option<PathBuf> {
        let set = |p: &Option<String>| p.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(|p| Path::new(p).components().collect::<PathBuf>());
        set(self.own(k)).or_else(|| set(&self.all))
    }
    fn from(at: &Used) -> Self {
        let one = |k: Kind| at[k as usize].as_ref().map(|p| p.display().to_string());
        let first = one(KINDS[0]);
        if first.is_some() && KINDS.iter().all(|k| one(*k) == first) { return Self { all: first, ..Default::default() }; }
        Self { all: None, previews: one(Kind::Previews), small: one(Kind::Small), pictures: one(Kind::Pictures), vectors: one(Kind::Vectors), archive: one(Kind::Archive) }
    }
    fn used(&self) -> Used { KINDS.map(|k| self.of(k)) }
}
type Used = [Option<PathBuf>; KINDS.len()];

/// How moving files goes, or why it stopped
#[derive(Serialize, Deserialize, ToSchema, Clone, Default, PartialEq, Debug)]
#[schema(as = StorageMove)]
pub struct Moving { /** `waiting`, `running` or `failed` */ pub state: String, /** What is moved now */ pub kind: Option<Kind>, /** Bytes, of all */ pub done: u64, pub of: u64, pub error: Option<String> }

pub struct Folders {
    data: PathBuf,
    /// In the file in each folder.
    id: String,
    at: RwLock<Used>,
    /// Held by whoever writes a kind's files, so none is written to the old place while it changes.
    busy: [RwLock<()>; KINDS.len()],
    changing: AtomicBool,
    asked: Mutex<HashMap<PathBuf, (Instant, bool)>>,
    now: Mutex<Option<Moving>>,
}
impl Folders {
    pub fn open(data: &Path, db: &db::Db) -> Result<Self> {
        let id = match db.setting("folders_id")? { Some(i) => i, None => { let i = crate::auth::secret(); db.write(|c| db::set_setting(c, "folders_id", &i))?; i } };
        let at: Places = db.setting("folders")?.unwrap_or_default();
        Ok(Self { data: data.into(), id, at: RwLock::new(at.used()), busy: Default::default(), changing: AtomicBool::new(false), asked: Default::default(), now: Default::default() })
    }
    fn base(&self, k: Kind) -> Option<PathBuf> { self.at.read().unwrap()[k as usize].clone() }
    /// The folder known as this in the data folder, such as `cache/previews`, where it is now.
    pub fn path(&self, home: &str) -> PathBuf {
        let (k, _, away) = PARTS.iter().find(|p| p.1 == home).expect("a folder that can be moved");
        place(&self.data, self.base(*k).as_deref(), home, away)
    }
    /// A file's path as it would be in the data folder. It stays the same when files are moved, so it can name them.
    pub fn at_home(&self, p: &Path) -> PathBuf {
        for (k, home, away) in PARTS { if let Some(b) = self.base(k) && let Ok(rest) = p.strip_prefix(b.join(away)) { return self.data.join(home).join(rest); } }
        p.into()
    }
    /// Whether this folder is there and this Alcova's. Asked every few seconds at most: it may be a network disk.
    fn ours(&self, base: &Path) -> bool {
        let before = self.asked.lock().unwrap().get(base).copied();
        if let Some((at, yes)) = before && at.elapsed() < Duration::from_secs(5) { return yes; }
        let yes = std::fs::read_to_string(base.join(MARK)).is_ok_and(|t| t.trim() == self.id);
        self.asked.lock().unwrap().insert(base.into(), (Instant::now(), yes));
        if !yes && before.is_none_or(|b| b.1) { tracing::warn!("{}", away(base)); }
        yes
    }
    pub fn there(&self, k: Kind) -> bool { self.base(k).is_none_or(|b| self.ours(&b)) }
    /// Before writing files of this kind, and until they are written. An error if their disk is off.
    pub fn hold(&self, k: Kind) -> Result<RwLockReadGuard<'_, ()>> {
        let g = self.busy[k as usize].read().unwrap_or_else(|e| e.into_inner());
        self.usable(k)?;
        Ok(g)
    }
    /// The same, but not worth waiting for.
    pub fn try_hold(&self, k: Kind) -> Option<RwLockReadGuard<'_, ()>> { self.busy[k as usize].try_read().ok().filter(|_| self.there(k)) }
    pub fn usable(&self, k: Kind) -> Result<()> { match self.base(k) { Some(b) if !self.ours(&b) => bail!("{}", away(&b)), _ => Ok(()) } }
    /// Making pictures waits for their disks, and for files that change place.
    pub fn can_make(&self) -> bool { !self.changing.load(Relaxed) && [Kind::Previews, Kind::Small, Kind::Pictures].iter().all(|k| self.there(*k)) }
}
fn away(base: &Path) -> String { format!("The folder {} can’t be reached, or isn’t the one Alcova used. Is its disk on?", base.display()) }
fn place(data: &Path, base: Option<&Path>, home: &str, away: &str) -> PathBuf { base.map_or_else(|| data.join(home), |b| b.join(away)) }

// What is wanted -------------------------------------------------------------------------------------

fn wanted(a: &App) -> Result<Places> { Ok(crate::config::read(&std::fs::read_to_string(&a.config_file.path).unwrap_or_default())?.0.folders) }
fn queued(a: &App) -> Result<bool> { a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM jobs WHERE kind='folders' AND state IN ('waiting','running')")?.exists([])?)) }
/// Moves files if config.toml wants them elsewhere, or if that was not finished.
pub fn follow(a: &App) -> Result<()> {
    let done = wanted(a)?.used() == *a.folders.at.read().unwrap() && left(a)?.is_empty();
    if done || queued(a)? { return Ok(()); }
    a.db.write(|c| { db::set_setting(c, "folders_error", &None::<Moving>)?; work::add(c, &work::NewJob { kind: "folders", item: 0, options: serde_json::json!({}), priority: 70, delay_s: 0 }).map(drop) })?;
    a.work.changed();
    Ok(())
}
/// The way back when files aren't moved after all: config.toml says where they are.
fn stay(a: &App) -> Result<()> { let p = Places::from(&a.folders.at.read().unwrap()); crate::config::keep_folders(a, &p) }

fn within(p: &Path, dir: &Path) -> bool { std::fs::canonicalize(dir).is_ok_and(|d| p.starts_with(d)) }
/// Makes a folder ready to be used, or says why it can't be.
fn prepare(a: &App, base: &Path, kinds: &[Kind]) -> Result<()> {
    ensure!(base.is_absolute(), "Give the whole path of the folder, from the start of the disk");
    if !base.exists() { std::fs::create_dir(base).with_context(|| format!("{} isn’t there and can’t be made", base.display()))?; }
    let real = std::fs::canonicalize(base).with_context(|| format!("{} can’t be opened", base.display()))?;
    ensure!(real.is_dir(), "{} isn’t a folder", base.display());
    ensure!(!within(&real, &a.data), "This is in Alcova’s data folder, where files are already when no folder is chosen");
    let roots: Vec<String> = a.db.read(|c| Ok(c.prepare("SELECT path FROM roots")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    ensure!(!roots.iter().any(|r| within(&real, Path::new(r))), "This is in a library. Alcova doesn’t write there");
    ensure!(!a.config.stash_generated.as_ref().is_some_and(|g| within(&real, g)), "This is Stash’s folder. Alcova doesn’t write there");
    match std::fs::read_to_string(base.join(MARK)) {
        Ok(t) => ensure!(t.trim() == a.folders.id, "Another Alcova keeps its files here"),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            for (_, _, name) in PARTS.iter().filter(|p| kinds.contains(&p.0)) {
                let top = base.join(name.split('/').next().unwrap_or(name));
                ensure!(std::fs::read_dir(&top).is_ok_and(|mut d| d.next().is_none()) || !top.exists(), "There is something in {} already. Choose or make an empty folder", top.display());
            }
            std::fs::write(base.join(MARK), format!("{}\n", a.folders.id)).with_context(|| format!("Alcova may not write in {}", base.display()))?;
        }
        Err(e) => return Err(e).with_context(|| format!("{} can’t be read", base.display())),
    }
    a.folders.asked.lock().unwrap().remove(base);
    Ok(())
}

// Moving ---------------------------------------------------------------------------------------------

/// Folders that aren't used any more, and still have to be deleted.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Old { base: Option<PathBuf>, dir: PathBuf }
fn left(a: &App) -> Result<Vec<Old>> { Ok(a.db.setting("folders_left")?.unwrap_or_default()) }

struct File { rel: PathBuf, size: u64, at: Option<std::time::SystemTime> }
/// Every file in a folder. One that isn't there has none; one that can't be read is an error.
fn files(dir: &Path) -> Result<Vec<File>> {
    let (mut out, mut todo) = (vec![], vec![PathBuf::new()]);
    while let Some(rel) = todo.pop() {
        let list = match std::fs::read_dir(dir.join(&rel)) { Ok(l) => l, Err(e) if e.kind() == ErrorKind::NotFound && rel.as_os_str().is_empty() => return Ok(vec![]), Err(e) => return Err(e).with_context(|| format!("reading {}", dir.join(&rel).display())) };
        for e in list {
            let e = e?;
            let name = rel.join(e.file_name());
            // Files being written, and small ones that went while this was looking.
            let m = match std::fs::metadata(e.path()) { Ok(m) => m, Err(e) if e.kind() == ErrorKind::NotFound => continue, Err(e) => return Err(e.into()) };
            if m.is_dir() { todo.push(name); } else if name.extension().is_none_or(|x| x != "part") { out.push(File { rel: name, size: m.len(), at: m.modified().ok() }); }
        }
    }
    Ok(out)
}
fn same(f: &File, to: &Path) -> bool {
    // Some disks keep times in steps of two seconds.
    std::fs::metadata(to).is_ok_and(|m| m.len() == f.size && match (f.at, m.modified().ok()) { (Some(a), Some(b)) => a.duration_since(b).unwrap_or_else(|e| e.duration()) <= Duration::from_secs(2), _ => false })
}
type On<'a> = &'a (dyn Fn(u64) -> Result<()> + Sync);
/// Copies one file whole or not at all, with its time. One that went meanwhile isn't missed.
fn copy(from: &Path, to: &Path, f: &File, safe: bool, on: On) -> Result<()> {
    on(0)?;
    let mut r = match std::fs::File::open(from) { Ok(r) => r, Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()), Err(e) => return Err(e).with_context(|| format!("reading {}", from.display())) };
    std::fs::create_dir_all(to.parent().context("no folder")?)?;
    let part = to.with_file_name(format!("{}.part", crate::auth::secret()));
    let done = (|| -> Result<()> {
        let mut w = std::fs::File::create(&part).context("writing a copy")?;
        let mut buf = vec![0u8; 1 << 18];
        loop { let n = r.read(&mut buf)?; if n == 0 { break; } w.write_all(&buf[..n]).context("writing a copy")?; on(n as u64)?; }
        if let Some(t) = f.at { w.set_modified(t).context("keeping a file’s time")?; }
        // What can't be made again has to be on the disk before the old one goes.
        if safe { w.sync_all()?; }
        drop(w);
        Ok(std::fs::rename(&part, to)?)
    })();
    if done.is_err() { let _ = std::fs::remove_file(&part); }
    done
}
/// Copies what differs, a few at a time: a network disk is slow to begin each.
fn copy_all(from: &Path, to: &Path, all: &[File], safe: bool, on: On) -> Result<()> {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        let hands: Vec<_> = (0..4).map(|_| s.spawn(|| -> Result<()> {
            while let Some(f) = all.get(next.fetch_add(1, Relaxed)) {
                let to = to.join(&f.rel);
                if same(f, &to) { on(f.size)?; } else { copy(&from.join(&f.rel), &to, f, safe, on)?; }
            }
            Ok(())
        })).collect();
        hands.into_iter().try_for_each(|h| h.join().unwrap_or_else(|_| bail!("copying failed")))
    })
}

/// The job. What goes wrong is told on the page, and the files stay where they were.
pub fn work(a: &Arc<App>, job: i64) -> Result<()> {
    /// Also after a mistake of ours, so that pictures are made again.
    struct Over<'a>(&'a Folders);
    impl Drop for Over<'_> { fn drop(&mut self) { self.0.changing.store(false, Relaxed); *self.0.now.lock().unwrap_or_else(|e| e.into_inner()) = None; } }
    let _over = Over(&a.folders);
    *a.folders.now.lock().unwrap() = Some(Moving { state: "running".into(), ..Default::default() });
    let done = move_all(a, job);
    let end = a.folders.now.lock().unwrap().take().unwrap_or_default();
    if let Err(e) = done {
        if crate::plugins::stopped(a, job) { stay(a)?; } else {
            tracing::warn!("moving files: {e:#}");
            if let Some(n) = a.work.now.lock().unwrap().get_mut(&job) { n.result = Some("Didn’t finish, so what is left stays where it was".into()); }
            a.db.write(|c| db::set_setting(c, "folders_error", &Some(Moving { state: "failed".into(), error: Some(format!("{e:#}")), ..end })))?;
        }
    }
    a.work.changed();
    Ok(())
}
fn move_all(a: &Arc<App>, job: i64) -> Result<()> {
    clear(a)?;
    let (want, at) = (wanted(a)?.used(), a.folders.at.read().unwrap().clone());
    let todo: Vec<Kind> = KINDS.into_iter().filter(|k| want[*k as usize] != at[*k as usize]).collect();
    // Everything is checked before anything is copied.
    let (mut of, mut need) = (0, HashMap::<PathBuf, u64>::new());
    for k in &todo {
        let to = want[*k as usize].as_deref();
        a.folders.usable(*k)?;
        if let Some(b) = to { let all: Vec<Kind> = todo.iter().copied().filter(|x| want[*x as usize].as_deref() == to).collect(); prepare(a, b, &all)?; }
        for (_, home, away) in PARTS.iter().filter(|p| p.0 == *k) {
            let (from, dest) = (place(&a.data, at[*k as usize].as_deref(), home, away), place(&a.data, to, home, away));
            apart(&from, &dest)?;
            for f in files(&from)? { of += f.size; if !same(&f, &dest.join(&f.rel)) { *need.entry(to.unwrap_or(&a.data).into()).or_default() += f.size; } }
        }
    }
    for (dir, n) in need {
        let room = disk::free(&dir)?;
        ensure!(room >= n + SPARE, "There isn’t enough room: the files take {:.1} GB, and the disk of {} has {:.1} GB left", n as f64 / 1e9, dir.display(), room as f64 / 1e9);
    }
    let (done, told) = (Mutex::new(0u64), Mutex::new(Instant::now()));
    let on = |n: u64| -> Result<()> {
        ensure!(!crate::plugins::stopped(a, job), "stopped");
        let done = { let mut d = done.lock().unwrap(); *d += n; (*d).min(of) };
        { let mut t = told.lock().unwrap(); if t.elapsed() < Duration::from_millis(500) { return Ok(()); } *t = Instant::now(); }
        if let Some(m) = a.folders.now.lock().unwrap().as_mut() { (m.done, m.of) = (done, of); }
        if let Some(x) = a.work.now.lock().unwrap().get_mut(&job) { x.far(done as f64 / of.max(1) as f64); }
        let _ = a.work.events.send(work::Event::Work);
        Ok(())
    };
    for k in todo {
        if let Some(m) = a.folders.now.lock().unwrap().as_mut() { m.kind = Some(k); }
        let took = Instant::now();
        let n = move_one(a, job, k, at[k as usize].clone(), want[k as usize].clone(), &on)?;
        work::step(a, job, name(k), Some(took.elapsed().as_secs_f64()), Some(&format!("{n} files moved")));
    }
    Ok(())
}
fn name(k: Kind) -> &'static str { match k { Kind::Previews => "previews", Kind::Small => "small pictures", Kind::Pictures => "covers and photos", Kind::Vectors => "visual index", Kind::Archive => "copies of Stash" } }
/// One folder can be reached by two paths. Files copied onto themselves would be deleted after.
fn apart(from: &Path, to: &Path) -> Result<()> {
    if !from.exists() { return Ok(()); }
    std::fs::create_dir_all(to).with_context(|| format!("making {}", to.display()))?;
    let _ = crate::system::only_for_me(to);
    let probe = format!("{}.part", crate::auth::secret());
    std::fs::write(from.join(&probe), b"")?;
    let seen = to.join(&probe).exists();
    std::fs::remove_file(from.join(&probe))?;
    let (f, t) = (std::fs::canonicalize(from)?, std::fs::canonicalize(to)?);
    ensure!(!seen && !f.starts_with(&t) && !t.starts_with(&f), "{} and {} are the same folder, or one is in the other", from.display(), to.display());
    Ok(())
}
fn move_one(a: &Arc<App>, job: i64, k: Kind, was: Option<PathBuf>, will: Option<PathBuf>, on: On) -> Result<usize> {
    let safe = !matches!(k, Kind::Previews | Kind::Small);
    let dirs: Vec<(PathBuf, PathBuf)> = PARTS.iter().filter(|p| p.0 == k).map(|(_, home, away)| (place(&a.data, was.as_deref(), home, away), place(&a.data, will.as_deref(), home, away))).collect();
    // Most of it while everything goes on as usual.
    for (from, to) in &dirs { copy_all(from, to, &files(from)?, safe, on)?; }
    // Then the rest, with nobody writing. Trying again and again, instead of waiting in line, keeps nobody else waiting.
    a.folders.changing.store(true, Relaxed);
    let poll = || -> Result<()> { ensure!(!crate::plugins::stopped(a, job), "stopped"); std::thread::sleep(Duration::from_millis(100)); Ok(()) };
    let _vectors = if k == Kind::Vectors { Some(loop { match a.visual.writing.try_lock() { Ok(g) => break g, Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(), Err(_) => poll()? } }) } else { None };
    let nobody = loop { match a.folders.busy[k as usize].try_write() { Ok(g) => break g, Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(), Err(_) => poll()? } };
    // The disk may have gone while copying: then its files aren't deleted, they are only not to be seen.
    a.folders.asked.lock().unwrap().clear();
    a.folders.usable(k)?;
    let mut n = 0;
    for (from, to) in &dirs {
        let all = files(from)?;
        copy_all(from, to, &all, safe, &|_| on(0))?;
        // An index made for other vectors would find the wrong ones. Anything else that is there may be all there is of it.
        let keep: HashSet<&PathBuf> = all.iter().map(|f| &f.rel).collect();
        if k == Kind::Vectors { for f in files(to)? { if !keep.contains(&f.rel) { std::fs::remove_file(to.join(&f.rel))?; } } }
        ensure!(all.iter().all(|f| std::fs::metadata(to.join(&f.rel)).is_ok_and(|m| m.len() == f.size)), "Some files didn’t arrive in {}", to.display());
        n += all.len();
    }
    let mut now = a.folders.at.read().unwrap().clone();
    now[k as usize] = will;
    let old: Vec<Old> = left(a)?.into_iter().chain(dirs.into_iter().map(|d| Old { base: was.clone(), dir: d.0 })).collect();
    a.db.write(|c| { db::set_setting(c, "folders", &Places::from(&now))?; db::set_setting(c, "folders_left", &old) })?;
    *a.folders.at.write().unwrap() = now;
    a.folders.changing.store(false, Relaxed);
    drop(nobody);
    clear(a)?;
    Ok(n)
}
/// Deletes folders whose files were moved. One whose disk is off is tried again later.
fn clear(a: &App) -> Result<()> {
    let used: Vec<PathBuf> = PARTS.iter().map(|p| a.folders.path(p.1)).collect();
    let mut rest = vec![];
    for o in left(a)? {
        if used.contains(&o.dir) { continue; }
        if o.base.as_ref().is_some_and(|b| !a.folders.ours(b)) { rest.push(o); continue; }
        match std::fs::remove_dir_all(&o.dir) { Ok(()) => {} Err(e) if e.kind() == ErrorKind::NotFound => {} Err(e) => { tracing::warn!("deleting {}, which isn't used any more: {e}", o.dir.display()); rest.push(o); continue; } }
        // The chosen folder is someone's own and stays. Only what Alcova put there goes, once nothing is kept there.
        if let Some(b) = o.base && !used.iter().any(|u| u.starts_with(&b)) { let _ = std::fs::remove_dir(b.join("small")); let _ = std::fs::remove_file(b.join(MARK)); a.folders.asked.lock().unwrap().remove(&b); }
    }
    a.db.write(|c| db::set_setting(c, "folders_left", &rest))
}

// Requests -------------------------------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
#[schema(as = StorageFolder)]
pub struct Folder { pub kind: Kind, /** The folder it is in now: the data folder or a chosen one */ pub path: String, /** It isn't in the data folder */ pub chosen: bool, /** Why its files can't be used now */ pub problem: Option<String>, /** Bytes its disk has left */ pub room: Option<u64>, /** Bytes its disk has in all */ pub size: Option<u64> }
#[derive(Serialize, ToSchema)]
#[schema(as = Storage)]
pub struct FoldersNow { /** The data folder, with the database, keys and plugins */ pub data: String, /** What config.toml says */ pub set: Places, /** What is used */ pub folders: Vec<Folder>, pub moving: Option<Moving> }
fn now(a: &App) -> Result<FoldersNow> {
    let moving = match a.folders.now.lock().unwrap().clone() { Some(m) => Some(m), None if queued(a)? => Some(Moving { state: "waiting".into(), ..Default::default() }), None => a.db.setting("folders_error")?.flatten() };
    let folders = KINDS.into_iter().map(|k| {
        let (base, problem) = (a.folders.base(k), a.folders.usable(k).err().map(|e| e.to_string()));
        let dir = base.clone().or_else(|| std::path::absolute(&a.data).ok()).unwrap_or_default();
        let (room, size) = problem.is_none().then(|| disk::room(&dir).ok()).flatten().unzip();
        Folder { kind: k, room, size, path: dir.display().to_string(), chosen: base.is_some(), problem }
    }).collect();
    Ok(FoldersNow { data: std::path::absolute(&a.data)?.display().to_string(), set: wanted(a).unwrap_or_default(), folders, moving })
}
fn wrong(field: &'static str, e: anyhow::Error) -> Problem { Problem::field(field, format!("{e:#}")) }

/// Where Alcova keeps the files it makes, and how moving them goes
#[utoipa::path(get, path = "/folders", tag = "Server", responses((status = 200, body = FoldersNow)))]
async fn show(State(a): S, who: Who) -> R<Json<FoldersNow>> { who.must_administer()?; blocking(move || Ok(Json(now(&a)?))).await }
/// Keep files elsewhere. What is there is moved in the background, and used from its old place until all of it is there.
/// Leave a folder out for the data folder
#[utoipa::path(put, path = "/folders", tag = "Server", request_body = Places, responses((status = 200, body = FoldersNow)))]
async fn change(State(a): S, who: Who, Json(b): Json<Places>) -> R<Json<FoldersNow>> {
    who.must_administer()?;
    blocking(move || {
        if queued(&a)? { return Err(Problem::field("all", "Files are being moved already. Stop that first, or wait until it is done").into()); }
        let (want, at) = (b.used(), a.folders.at.read().unwrap().clone());
        for (k, field) in KINDS.into_iter().zip(["previews", "small", "pictures", "vectors", "archive"]) {
            let field = if b.own(k).is_some() { field } else { "all" };
            if want[k as usize] == at[k as usize] { continue; }
            a.folders.usable(k).map_err(|e| wrong(field, e))?;
            if let Some(p) = &want[k as usize] { let all: Vec<Kind> = KINDS.into_iter().filter(|x| want[*x as usize].as_ref() == Some(p)).collect(); prepare(&a, p, &all).map_err(|e| wrong(field, e))?; }
        }
        crate::config::keep_folders(&a, &b).map_err(|e| wrong("all", e))?;
        follow(&a)?;
        Ok(Json(now(&a)?))
    }).await
}
/// Stop moving files. What was moved whole stays in its new place, the rest where it was
#[utoipa::path(delete, path = "/folders", tag = "Server", responses((status = 200, body = FoldersNow)))]
async fn stop(State(a): S, who: Who) -> R<Json<FoldersNow>> {
    who.must_administer()?;
    blocking(move || {
        let waiting = a.db.write(|c| { db::set_setting(c, "folders_error", &None::<Moving>)?; Ok(c.execute("DELETE FROM jobs WHERE kind='folders' AND state<>'running'", [])?) })? > 0;
        let running: Option<i64> = a.work.now.lock().unwrap().iter().find(|(_, n)| n.kind == "folders").map(|(id, _)| *id);
        // The job puts config.toml right itself when it has stopped.
        if let Some(id) = running { a.work.stops.lock().unwrap().insert(id); } else { let _ = waiting; stay(&a)?; }
        a.work.changed();
        Ok(Json(now(&a)?))
    }).await
}
#[derive(Serialize, ToSchema)]
#[schema(as = StorageSize)]
pub struct FolderSize { pub kind: Kind, pub files: usize, pub bytes: u64 }
/// How much there is of each kind. It looks at every file, which takes a while on a network disk
#[utoipa::path(get, path = "/folders/sizes", tag = "Server", responses((status = 200, body = Vec<FolderSize>)))]
async fn sizes(State(a): S, who: Who) -> R<Json<Vec<FolderSize>>> {
    who.must_administer()?;
    blocking(move || Ok(Json(KINDS.into_iter().filter(|k| a.folders.there(*k)).map(|k| {
        let mut s = FolderSize { kind: k, files: 0, bytes: 0 };
        for p in PARTS.iter().filter(|p| p.0 == k) { for f in files(&a.folders.path(p.1))? { s.files += 1; s.bytes += f.size; } }
        Ok(s)
    }).collect::<Result<_>>()?))).await
}
/// Go on without the folders that can't be reached, such as on a disk that broke. Those files are kept in the data
/// folder from now on, and made again where that is possible. Nothing in the old folder is changed
#[utoipa::path(post, path = "/folders/without", tag = "Server", responses((status = 200, body = FoldersNow)))]
async fn without(State(a): S, who: Who) -> R<Json<FoldersNow>> {
    who.must_administer()?;
    blocking(move || {
        if queued(&a)? { return Err(Problem::field("all", "Files are being moved. Stop that first, or wait until it is done").into()); }
        a.folders.asked.lock().unwrap().clear();
        let mut at = a.folders.at.read().unwrap().clone();
        let gone: Vec<Kind> = KINDS.into_iter().filter(|k| !a.folders.there(*k)).collect();
        for k in &gone { at[*k as usize] = None; }
        a.db.write(|c| { db::set_setting(c, "folders", &Places::from(&at))?; db::set_setting(c, "folders_error", &None::<Moving>) })?;
        *a.folders.at.write().unwrap() = at;
        stay(&a)?;
        if gone.contains(&Kind::Vectors) { crate::visual::tidy(&a)?; }
        a.work.changed();
        Ok(Json(now(&a)?))
    }).await
}
