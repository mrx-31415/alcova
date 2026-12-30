//! Moving for good: Alcova becomes the only home of the library. What it still shows straight from Stash's `generated`
//! folder is copied first, if wanted, as it is gone when Stash is. Only when all of that is here does the connection end:
//! no more syncing or sending, and the key is forgotten. What each thing is called in Stash is kept, so the same Stash
//! can be connected again. A library moved from Stash's database file has no connection, but may show the same folder.
//! Stash's folders are only read.
use crate::stash_live::Saved;
use crate::{App, db, disk, scenes, work};
use anyhow::{Context, Result, ensure};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashSet};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use utoipa::ToSchema;

/// What moving for good would do.
#[derive(Serialize, ToSchema, Debug)]
pub struct BeforeLeaving {
    /** Previews, timelines and pictures of moments Alcova shows from Stash's folder */ pub files: usize, /** How large they are together */ pub bytes: u64,
    /** Covers and photos shown from Stash's folder, or still to come from its web address. They are always copied */ pub pictures: usize, /** How large those are, as far as known */ pub picture_bytes: u64,
    /** How many of them are clips of moments */ pub clips: usize, /** How large those are */ pub clip_bytes: u64,
    /** About how large they are if Alcova makes its own. None while it makes no previews */ pub new_clip_bytes: Option<u64>,
    /** Bytes the disk with Alcova's previews has left */ pub room: u64,
}
/// How moving for good goes, or why it stopped.
#[derive(Serialize, Deserialize, ToSchema, Clone, Default, Debug)]
pub struct Leaving { /** `waiting`, `running` or `failed` */ pub state: String, /** Bytes copied, of all */ pub done: u64, pub of: u64, pub error: Option<String>, pub at: i64 }
/// When Alcova became the only home of the library.
#[derive(Serialize, Deserialize, ToSchema, Clone, Default, Debug)]
pub struct Left { pub at: i64, /** Files copied from Stash's folder */ pub files: usize, /** Files that were gone, or that Alcova may not read */ pub skipped: usize, /** Clips of moments that Alcova makes itself instead */ #[serde(default)] pub clips: usize }
/// What happens to the clips of moments that Alcova shows from Stash's folder.
#[derive(Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Clips { /** Alcova makes its own, in the background after the move */ Make, /** Copy them as they are */ Copy }

/// The move that runs now, by data folder: tests run several servers in one program.
static NOW: Mutex<BTreeMap<PathBuf, Leaving>> = Mutex::new(BTreeMap::new());
/// Left free for the database and what else grows while files are copied.
const SPARE: u64 = 500_000_000;
const MINE: &str = "kind='stash' AND json_extract(options,'$.leave')";
pub fn is_leave(options: &serde_json::Value) -> bool { options["leave"] == json!(true) }

fn job(a: &App) -> Result<Option<(i64, String)>> {
    a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT id,state FROM jobs WHERE {MINE} AND state IN ('waiting','running') LIMIT 1"))?.query_row([], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))
}
pub fn state(a: &App) -> Result<Option<Leaving>> {
    if let Some(n) = NOW.lock().unwrap().get(&a.data) { return Ok(Some(n.clone())); }
    if job(a)?.is_some() { return Ok(Some(Leaving { state: "waiting".into(), at: db::now(), ..Default::default() })); }
    a.db.setting("stash_leave").map(Option::flatten)
}
pub fn busy(a: &App) -> Result<bool> { Ok(state(a)?.is_some_and(|l| l.state != "failed")) }

/// A file shown from Stash's folder, and where Alcova keeps its own. For a clip of a moment also how long Alcova's would be.
struct Shown { from: PathBuf, size: u64, to: PathBuf, scene: i64, clip: Option<f64> }
fn shown_from_stash(a: &App) -> Result<Vec<Shown>> {
    let Some(g) = a.generated() else { return Ok(vec![]) };
    let hashes: Vec<(i64, String, Option<f64>)> = a.db.read(|c| Ok(c.prepare("SELECT s.id,p.value,f.duration FROM scenes s JOIN files f ON f.id=s.file_id JOIN fingerprints p ON p.file_id=f.id AND p.type='oshash' ORDER BY s.id")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?))?;
    let (mut out, mut seen) = (vec![], HashSet::new());
    let mut take = |scene: i64, from: Option<PathBuf>, to: PathBuf, clip: Option<f64>| {
        let Some(from) = from.filter(|f| f.starts_with(&g)) else { return };
        // Two scenes can have the same file.
        if seen.insert(to.clone()) { let size = scenes::made_size(a, &from); out.push(Shown { from, size, to, scene, clip }); }
    };
    for (scene, h, long) in hashes {
        if h.len() != 16 || !h.bytes().all(|b| b.is_ascii_hexdigit()) { continue; }
        take(scene, scenes::preview_file(a, &h), work::made_file(a, "previews", &h, "mp4"), None);
        take(scene, scenes::sprite_file(a, &h), work::made_file(a, "sprites", &h, "jpg"), None);
        let moments = a.db.read(|c| Ok(crate::moments::lengths(a, c, scene, long)?.into_iter().map(|(t, s)| (t, s, crate::moments::files_of(a, c, scene, &h, t))).collect::<Vec<_>>()))?;
        for (t, seconds, (picture, clip)) in moments {
            take(scene, picture, crate::moments::own_file(a, &h, t, "jpg"), None);
            take(scene, clip, crate::moments::own_file(a, &h, t, "mp4"), Some(seconds));
        }
    }
    Ok(out)
}
/// On the disk the copies go to. Their folder may not be there yet.
fn room(a: &App) -> Result<u64> {
    let to = work::made_file(a, "previews", "0000", "mp4");
    disk::free(to.ancestors().find(|d| d.is_dir()).unwrap_or(&a.data))
}
fn new_bytes(all: &[Shown]) -> u64 { (all.iter().filter_map(|x| x.clip).sum::<f64>() * crate::moments::CLIP_BYTES) as u64 }
pub fn look(a: &App) -> Result<BeforeLeaving> {
    let all = shown_from_stash(a)?;
    let (pictures, picture_bytes) = match a.db.setting::<Saved>("stash")? { Some(s) => crate::stash_pictures::borrowed(a, &s)?, None => (0, 0) };
    let clips = || all.iter().filter(|x| x.clip.is_some());
    Ok(BeforeLeaving {
        pictures, picture_bytes, files: all.len(), bytes: all.iter().map(|x| x.size).sum(), clips: clips().count(), clip_bytes: clips().map(|x| x.size).sum(),
        new_clip_bytes: a.work.settings().previews.then(|| new_bytes(&all)), room: room(a)?,
    })
}

/// Starts it, unless it runs already.
pub fn start(a: &App, files: bool, clips: Clips) -> Result<()> {
    if job(a)?.is_some() { return Ok(()); }
    a.db.write(|c| {
        db::set_setting(c, "stash_leave", &None::<Leaving>)?;
        // `sync` is there because a job of this kind without it is a copy.
        work::add(c, &work::NewJob { kind: "stash", item: 0, options: json!({"leave": true, "files": files, "clips": if clips == Clips::Make { "make" } else { "copy" }, "only": "leave", "sync": false}), priority: 60, delay_s: 0 }).map(drop)
    })?;
    a.work.changed();
    Ok(())
}
/// Stops it before the connection ends. What was copied stays, and is not copied again next time.
pub fn stop(a: &App) -> Result<()> {
    if a.db.write(|c| Ok(c.execute(&format!("DELETE FROM jobs WHERE {MINE} AND state='waiting'"), [])?))? == 0 && let Some((id, _)) = job(a)? { a.work.stops.lock().unwrap().insert(id); }
    a.db.write(|c| db::set_setting(c, "stash_leave", &None::<Leaving>))?;
    a.work.changed();
    Ok(())
}

/// The job. What goes wrong is told on the page, and the connection stays as it was.
pub fn work(a: &Arc<App>, job: i64, files: bool, make: bool) -> Result<()> {
    let saved: Saved = a.db.setting("stash")?.unwrap_or_default();
    if saved.left.is_some() { return Ok(()); }
    NOW.lock().unwrap().insert(a.data.clone(), Leaving { state: "running".into(), at: db::now(), ..Default::default() });
    let done = leave(a, job, saved, files, make);
    let end = NOW.lock().unwrap().remove(&a.data).unwrap_or_default();
    if let Err(e) = done && !crate::plugins::stopped(a, job) {
        tracing::warn!("moving for good from Stash: {e:#}");
        if let Some(n) = a.work.now.lock().unwrap().get_mut(&job) { n.result = Some("Didn’t finish, so the connection stays".into()); }
        a.db.write(|c| db::set_setting(c, "stash_leave", &Some(Leaving { state: "failed".into(), error: Some(format!("{e:#}")), at: db::now(), ..end })))?;
    }
    let _ = a.work.events.send(work::Event::Work);
    Ok(())
}
fn leave(a: &Arc<App>, job: i64, mut saved: Saved, files: bool, make: bool) -> Result<()> {
    // So a slow disk isn't asked about each file.
    crate::scenes::list_made(a);
    let all = shown_from_stash(a)?;
    let (own, all): (Vec<_>, Vec<_>) = all.into_iter().partition(|x| make && x.clip.is_some());
    bring_pictures(a, job, &saved)?;
    let (copied, skipped) = if files { copy(a, job, &all, new_bytes(&own))? } else { (0, 0) };
    ensure!(!crate::plugins::stopped(a, job), "stopped");
    // The key goes first: if that fails, nothing has ended yet.
    crate::services::set_stash_key(a, None)?;
    saved.left = Some(Left { at: db::now(), files: copied, skipped, clips: own.len() });
    saved.sync.on = false;
    (saved.own_pictures, saved.then) = (true, None);
    saved.send = Default::default();
    a.db.write(|c| db::set_setting(c, "stash", &saved))?;
    crate::stash_pictures::changed(a)?;
    crate::stash_sync::stop(a)?;
    work::step(a, job, "connection", None, Some("ended"));
    // Copied pictures of moments are new files, so the small ones for cards are made again.
    if copied > 0 { work::make_moment_cards(a)?; }
    // The clip in Stash's folder plays until the new one is ready, while that folder is there.
    let mut scenes: Vec<i64> = own.iter().map(|x| x.scene).collect();
    scenes.dedup();
    crate::moments::queue_clips(a, &scenes, true)
}

/// Covers and photos are part of the library, so they always come, and the connection only ends once they are here.
fn bring_pictures(a: &Arc<App>, job: i64, saved: &Saved) -> Result<()> {
    let started = Instant::now();
    let (n, bytes) = crate::stash_pictures::borrowed(a, saved)?;
    if n == 0 { return Ok(()); }
    let to = a.folders.path("pictures");
    let room = disk::free(to.ancestors().find(|d| d.is_dir()).unwrap_or(&a.data))?;
    ensure!(room >= bytes + SPARE, "There isn’t enough room: the covers and photos take {:.1} GB, and their disk has {:.1} GB left", bytes as f64 / 1e9, room as f64 / 1e9);
    let (got, missing) = crate::stash_pictures::bring(a, job, saved, true, &|_, _, done| { if let Some(l) = NOW.lock().unwrap().get_mut(&a.data) { (l.done, l.of) = (done.min(bytes), bytes); } })?;
    work::step(a, job, "covers and photos", Some(started.elapsed().as_secs_f64()), Some(&format!("{got} copied, {missing} not in Stash")));
    Ok(())
}
/// `more` is what will be made besides, in bytes.
fn copy(a: &App, job: i64, all: &[Shown], more: u64) -> Result<(usize, usize)> {
    let started = Instant::now();
    let Some(g) = a.generated().filter(|_| !all.is_empty()) else { return Ok((0, 0)) };
    // Not where a disk that is off would be.
    let _writing = a.folders.hold(crate::folders::Kind::Previews)?;
    let of: u64 = all.iter().map(|x| x.size).sum();
    let room = room(a)?;
    ensure!(room >= of + more + SPARE, "There isn’t enough room: the files take {:.1} GB, and the disk with Alcova’s previews has {:.1} GB left", (of + more) as f64 / 1e9, room as f64 / 1e9);
    let (mut done, mut copied, mut skipped, mut told) = (0u64, 0, 0, Instant::now() - Duration::from_secs(1));
    let mut on = |n: u64| -> Result<()> {
        ensure!(!crate::plugins::stopped(a, job), "stopped");
        done += n;
        if told.elapsed() < Duration::from_millis(500) { return Ok(()); }
        told = Instant::now();
        if let Some(l) = NOW.lock().unwrap().get_mut(&a.data) { (l.done, l.of) = (done, of); }
        if let Some(x) = a.work.now.lock().unwrap().get_mut(&job) { x.far(done as f64 / of.max(1) as f64); }
        let _ = a.work.events.send(work::Event::Work);
        Ok(())
    };
    for x in all { if one(&g, &x.from, &x.to, &mut on)? { copied += 1; } else { skipped += 1; } }
    work::step(a, job, "files from Stash", Some(started.elapsed().as_secs_f64()), Some(&format!("{copied} copied, {skipped} couldn’t be read")));
    Ok((copied, skipped))
}
/// Copies one file whole or not at all. False for one that is gone or may not be read, which Alcova can make itself.
fn one(g: &Path, from: &Path, to: &Path, on: &mut dyn FnMut(u64) -> Result<()>) -> Result<bool> {
    on(0)?;
    let mut f = match std::fs::File::open(from) {
        Ok(f) => f,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::PermissionDenied) => {
            // One file missing is one thing. A disk that is off would leave everything behind.
            let folder = g.join(from.strip_prefix(g)?.components().next().context("a file without a folder")?);
            ensure!(std::fs::read_dir(&folder).is_ok(), "Stash’s folder can’t be read any more. Is its disk on?");
            return Ok(false);
        }
        Err(e) => return Err(e).context("reading a file from Stash’s folder"),
    };
    let size = f.metadata()?.len();
    std::fs::create_dir_all(to.parent().unwrap())?;
    let part = to.with_extension("part");
    let mut whole = || -> Result<()> {
        let mut out = std::fs::File::create(&part).context("writing a copy")?;
        let (mut buf, mut n) = (vec![0u8; 1 << 18], 0u64);
        loop {
            let k = f.read(&mut buf).context("reading a file from Stash’s folder")?;
            if k == 0 { break; }
            out.write_all(&buf[..k]).context("writing a copy")?;
            n += k as u64;
            on(k as u64)?;
        }
        ensure!(n == size, "a file from Stash’s folder stopped early");
        drop(out);
        Ok(std::fs::rename(&part, to)?)
    };
    let done = whole();
    if done.is_err() { let _ = std::fs::remove_file(&part); }
    done.map(|()| true)
}
