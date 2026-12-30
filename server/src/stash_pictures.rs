//! Covers and photos of a connected Stash. Stash keeps them as files named after what is in them, as Alcova does, so
//! while both are used they are shown straight from Stash's folder and nothing is copied. Where Alcova can't read that
//! folder they are fetched from Stash's web address in the background. Someone may also want copies from the start, and
//! moving for good always makes them. Stash's folder is only read.
use crate::stash_live::{Saved, Stash, connect};
use crate::{App, db, stash, work};
use anyhow::{Context, Result, ensure};
use md5::{Digest, Md5};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use utoipa::ToSchema;

/// Where Stash keeps a picture in its `blobs` folder.
pub fn in_blobs(folder: &Path, hash: &str) -> PathBuf { folder.join(&hash[..2]).join(&hash[2..4]).join(hash) }
fn md5(b: &[u8]) -> String { Md5::digest(b).iter().map(|x| format!("{x:02x}")).collect() }
fn is_hash(h: &str) -> bool { h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit()) }

/// The file of a picture: Alcova's own, or the one in the folder of the connected Stash.
pub fn original(a: &App, hash: &str) -> Option<PathBuf> {
    let own = stash::picture(&a.folders.path("pictures"), hash);
    if own.is_file() { return Some(own); }
    let folder = a.stash_pictures.read().unwrap().clone()?;
    Some(in_blobs(&folder, hash)).filter(|p| p.is_file())
}
/// Call it after the connection changed, and at start.
pub fn changed(a: &App) -> Result<()> {
    let s: Option<Saved> = a.db.setting("stash")?;
    // Not whether it is there: its disk can be off now and on later.
    // What Stash made is shown until Alcova has its own, also after moving for good.
    let generated = a.config.stash_generated.clone().or_else(|| s.as_ref().and_then(|s| s.generated.clone()).map(PathBuf::from));
    *a.stash_pictures.write().unwrap() = s.filter(|s| s.left.is_none()).and_then(|s| s.pictures_place());
    if a.generated() != generated { *a.generated.write().unwrap() = generated; *a.made.write().unwrap() = Default::default(); }
    Ok(())
}

/// Where the covers and photos that came from Stash are.
#[derive(Serialize, ToSchema, Clone, Default, Debug)]
pub struct StashPictures {
    /** Stash's folder they are shown from. None if Alcova doesn't know one */ pub folder: Option<String>,
    /** Whether that folder can be read now */ pub there: bool,
    /** Alcova keeps copies of its own */ pub own: bool,
    /** Pictures still to get from Stash's web address */ pub waiting: i64,
    /** While they are copied or fetched: how many are done */ pub done: usize, /** Of how many. 0 while nothing is copied or fetched */ pub of: usize,
}
static NOW: Mutex<BTreeMap<PathBuf, (usize, usize)>> = Mutex::new(BTreeMap::new());
/// Pictures not looked at or got yet.
fn unseen(a: &App) -> Result<i64> { a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM pictures WHERE bytes IS NULL AND length(hash)=32", [], |r| r.get(0))?)) }
pub fn state(a: &App, s: &Saved) -> Result<StashPictures> {
    let folder = s.pictures_place();
    // Those in Stash's folder are shown already, also while their sizes are being looked up.
    let waiting = if folder.is_some() && !s.own_pictures { 0 } else { unseen(a)? };
    let (done, of) = NOW.lock().unwrap().get(&a.data).copied().unwrap_or_default();
    Ok(StashPictures { there: folder.as_ref().is_some_and(|f| f.is_dir()), folder: folder.map(|f| f.display().to_string()), own: s.own_pictures, waiting, done, of })
}

const JOB: fn() -> Value = || json!({"pictures": true, "only": "pictures", "sync": false});
pub fn is_pictures(options: &Value) -> bool { options["pictures"] == json!(true) }
/// Gets what is lacking in the background, if anything is.
pub fn schedule(a: &App) -> Result<()> {
    let Some(s) = a.db.setting::<Saved>("stash")?.filter(|s| s.left.is_none()) else { return Ok(()) };
    if !s.own_pictures && s.pictures_place().is_some() && unseen(a)? == 0 { return Ok(()); }
    a.db.write(|c| work::add(c, &work::NewJob { kind: "stash", item: 0, options: JOB(), priority: 30, delay_s: 0 }).map(drop))?;
    a.work.changed();
    Ok(())
}
/// The job.
pub fn work(a: &Arc<App>, job: i64) -> Result<()> {
    let Some(s) = a.db.setting::<Saved>("stash")?.filter(|s| s.left.is_none()) else { return Ok(()) };
    let took = Instant::now();
    let done = bring(a, job, &s, s.own_pictures, &|_, _, _| ());
    if crate::plugins::stopped(a, job) { return Ok(()); }
    let (got, missing) = done?;
    work::step(a, job, "pictures", Some(took.elapsed().as_secs_f64()), Some(&format!("{got} kept, {missing} not in Stash")));
    // What a card showed without its cover is asked for again.
    if got > 0 { a.library_changed(&[])?; }
    Ok(())
}

/// Pictures in use without a file of Alcova's own, the newest first, each with its address in Stash if it has one, and
/// its size if that is known.
fn lacking(a: &App, s: &Saved) -> Result<Vec<(String, Option<String>, u64)>> {
    let own = a.folders.path("pictures");
    let all: Vec<(String, Option<String>, u64)> = a.db.read(|c| {
        let of = |kind: &str, table: &str, column: &str, end: &str| format!("SELECT x.{column} hash,(SELECT '/{kind}/'||l.stash_id||'/{end}' FROM stash_links l WHERE l.stash=?1 AND l.kind='{kind}' AND l.item=x.id AND l.gone_at IS NULL) at,x.created_at t FROM {table} x WHERE x.{column} IS NOT NULL");
        let sql = format!("SELECT u.hash,max(u.at),coalesce(p.bytes,0) FROM ({} UNION ALL {} UNION ALL {} UNION ALL {} UNION ALL SELECT hash,NULL,0 FROM pictures) u JOIN pictures p ON p.hash=u.hash GROUP BY 1 ORDER BY max(u.t) DESC",
            of("scene", "scenes", "cover", "screenshot"), of("performer", "performers", "picture", "image"), of("studio", "studios", "picture", "image"), of("tag", "tags", "picture", "image"));
        Ok(c.prepare(&sql)?.query_map([&s.id], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)?.max(0) as u64)))?.collect::<rusqlite::Result<_>>()?)
    })?;
    Ok(all.into_iter().filter(|(h, ..)| is_hash(h) && !stash::picture(&own, h).is_file()).collect())
}
/// How many pictures moving for good would copy, and how large they are together.
pub fn borrowed(a: &App, s: &Saved) -> Result<(usize, u64)> { let l = lacking(a, s)?; Ok((l.len(), l.iter().map(|x| x.2).sum())) }

/// How large those are that Stash's folder has. On a network disk this is mostly waiting, so many at once.
fn sizes_in(folder: &Path, want: &[(String, Option<String>, u64)]) -> std::collections::HashMap<String, u64> {
    let next = AtomicUsize::new(0);
    let some = || { let mut have = vec![]; while let Some((h, ..)) = want.get(next.fetch_add(1, Relaxed)) { if let Some(m) = std::fs::metadata(in_blobs(folder, h)).ok().filter(|m| m.is_file()) { have.push((h.clone(), m.len())); } } have };
    std::thread::scope(|s| (0..32).map(|_| s.spawn(some)).collect::<Vec<_>>().into_iter().flat_map(|t| t.join().unwrap_or_default()).collect())
}
/// Makes files of Alcova's own: of every picture, or only of those that can't be shown from Stash's folder. Answers how
/// many came and how many Stash doesn't have. `say` hears how many are done, of how many, and the bytes that came.
pub fn bring(a: &Arc<App>, job: i64, s: &Saved, all: bool, say: &(dyn Fn(usize, usize, u64) + Sync)) -> Result<(usize, usize)> {
    let folder = s.pictures_place().filter(|f| f.is_dir());
    ensure!(folder.is_some() || s.pictures.is_none(), "The folder with Stash’s pictures can’t be read. Is its disk on?");
    let mut want = lacking(a, s)?;
    if !all && let Some(f) = &folder {
        let ready = sizes_in(f, &want);
        a.db.write(|c| { let mut q = c.prepare("UPDATE pictures SET bytes=?2 WHERE hash=?1 AND bytes IS NULL")?; for (h, n) in &ready { q.execute(rusqlite::params![h, *n as i64])?; } Ok(()) })?;
        want.retain(|w| !ready.contains_key(&w.0));
    }
    if want.is_empty() { return Ok((0, 0)); }
    let from = match &s.address { Some(_) => Some(connect(a, s)?.stopping(a, job)), None => None };
    let _writing = a.folders.hold(crate::folders::Kind::Pictures)?;
    let to = a.folders.path("pictures");
    let (next, done, got, bytes, missing) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0), AtomicU64::new(0), AtomicUsize::new(0));
    // One picture that fails is one thing. Several in a row mean Stash or its disk is away.
    let (failed, wrong, over) = (AtomicUsize::new(0), Mutex::new(None), AtomicBool::new(false));
    let (sizes, none): (Mutex<Vec<(String, i64)>>, Mutex<Vec<String>>) = Default::default();
    let told = Mutex::new(Instant::now() - Duration::from_secs(1));
    let note = || -> Result<()> {
        let l = std::mem::take(&mut *sizes.lock().unwrap());
        if l.is_empty() { return Ok(()); }
        a.db.write(|c| { let mut q = c.prepare_cached("UPDATE pictures SET bytes=?2 WHERE hash=?1")?; for (h, n) in &l { q.execute(rusqlite::params![h, n])?; } Ok(()) })
    };
    NOW.lock().unwrap().insert(a.data.clone(), (0, want.len()));
    let one = |(hash, at, _): &(String, Option<String>, u64)| -> Result<Option<Vec<u8>>> {
        // Whether Stash has it at all: one that changed there meanwhile comes with the next sync.
        if let Some(f) = &folder {
            match std::fs::read(in_blobs(f, hash)) {
                Ok(b) if md5(&b) == *hash => return Ok(Some(b)),
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e).context("reading a picture from Stash’s folder"),
                _ => {}
            }
            ensure!(f.is_dir(), "The folder with Stash’s pictures can’t be read any more. Is its disk on?");
        }
        let (Some(s), Some(at)) = (&from, at) else {
            // Stash's folder was read, and it isn't in there.
            if folder.is_some() { none.lock().unwrap().push(hash.clone()); }
            sizes.lock().unwrap().push((hash.clone(), 0));
            return Ok(None)
        };
        let b = s.picture(at)?;
        if b.is_none() { none.lock().unwrap().push(hash.clone()); sizes.lock().unwrap().push((hash.clone(), 0)); }
        Ok(b.filter(|b| md5(b) == *hash))
    };
    let turn = || {
        while !over.load(Relaxed) && !crate::plugins::stopped(a, job) {
            let Some(w) = want.get(next.fetch_add(1, Relaxed)) else { return };
            let kept = one(w).and_then(|b| {
                let Some(b) = b else { missing.fetch_add(1, Relaxed); return Ok(()) };
                let file = stash::picture(&to, &w.0);
                std::fs::create_dir_all(file.parent().context("no folder")?)?;
                let part = file.with_extension("part");
                std::fs::write(&part, &b)?;
                std::fs::rename(part, file)?;
                got.fetch_add(1, Relaxed);
                bytes.fetch_add(b.len() as u64, Relaxed);
                sizes.lock().unwrap().push((w.0.clone(), b.len() as i64));
                Ok(())
            });
            match kept {
                Ok(()) => failed.store(0, Relaxed),
                Err(e) => { if failed.fetch_add(1, Relaxed) >= 9 { over.store(true, Relaxed); } *wrong.lock().unwrap() = Some(e); }
            }
            let n = done.fetch_add(1, Relaxed) + 1;
            let mut t = told.lock().unwrap();
            if t.elapsed() < Duration::from_millis(500) { continue; }
            *t = Instant::now();
            NOW.lock().unwrap().insert(a.data.clone(), (n, want.len()));
            if let Some(x) = a.work.now.lock().unwrap().get_mut(&job) { x.far(n as f64 / want.len() as f64); }
            say(n, want.len(), bytes.load(Relaxed));
            drop(t);
            let _ = note();
            let _ = a.work.events.send(work::Event::Work);
        }
    };
    std::thread::scope(|sc| for _ in 0..6 { sc.spawn(turn); });
    NOW.lock().unwrap().remove(&a.data);
    note()?;
    without(a, s, &none.into_inner().unwrap())?;
    ensure!(!crate::plugins::stopped(a, job), "stopped");
    if let Some(e) = wrong.into_inner().unwrap() { return Err(e.context(format!("{} of {} pictures are kept", got.load(Relaxed), want.len()))); }
    Ok((got.load(Relaxed), missing.load(Relaxed)))
}

/// What Stash has no picture for has none here either, and both agree on that, so it is no change to send.
fn without(a: &App, s: &Saved, hashes: &[String]) -> Result<()> {
    if hashes.is_empty() { return Ok(()); }
    a.db.write(|c| {
        for h in hashes {
            for (kind, table, column) in [("scene", "scenes", "cover"), ("performer", "performers", "picture"), ("studio", "studios", "picture"), ("tag", "tags", "picture")] {
                c.prepare_cached(&format!("UPDATE stash_agreed SET value='null' WHERE stash=?1 AND kind='{kind}' AND field='{column}' AND value=?2"))?.execute(rusqlite::params![s.id, json!(h).to_string()])?;
                c.prepare_cached(&format!("DELETE FROM sources WHERE kind='{kind}' AND field='{column}' AND source='stash' AND item IN (SELECT id FROM {table} WHERE {column}=?1)"))?.execute([h])?;
                c.prepare_cached(&format!("UPDATE {table} SET {column}=NULL WHERE {column}=?1"))?.execute([h])?;
            }
        }
        Ok(())
    })?;
    a.names_changed()
}

// Finding the folder ------------------------------------------------------------------------------

/// Whether Alcova can show Stash's pictures from their folder.
#[derive(Serialize, ToSchema, Default, Debug)]
pub struct FoundPictures {
    /** Stash keeps its pictures in a folder. If not, they come along with its database */ pub apart: bool,
    /** What Stash calls that folder, which may be another name than it has here */ pub in_stash: Option<String>,
    /** The folder here, if it is the right one */ pub folder: Option<String>,
    /** Pictures looked for in it */ pub tried: usize, /** Of those, how many are there */ pub found: usize,
    /** Stash's `generated` folder here, with previews and timeline pictures it made. None if it has none of the scenes tried */ pub generated: Option<String>,
    /** What Stash calls that folder */ pub generated_in_stash: Option<String>,
    /** Scenes looked for in it */ pub scenes_tried: usize, /** Of those, how many have a preview or timeline there */ pub scenes_found: usize,
}
/// A few scenes by the names Stash gives to what it makes of them, and what it calls the folder.
fn some_scenes(a: &App, s: &Saved) -> Result<(Option<String>, Vec<String>)> {
    if let Some(d) = s.readable_database() {
        let l = db::read_only(&d)?.prepare("SELECT DISTINCT p.fingerprint FROM scenes_files x JOIN files_fingerprints p ON p.file_id=x.file_id AND p.type='oshash' ORDER BY (x.scene_id*7919)%10007 LIMIT 24")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        return Ok((None, l));
    }
    let r = connect(a, s)?.ask("query AlcovaMade{configuration{general{generatedPath}} findScenes(filter:{per_page:24,sort:\"random\"}){scenes{files{fingerprints{type value}}}}}", json!({}))?;
    let l = r["data"]["findScenes"]["scenes"].as_array().into_iter().flatten().filter_map(|x| x["files"][0]["fingerprints"].as_array()?.iter().find(|p| p["type"] == "oshash")?["value"].as_str()).map(String::from).collect();
    Ok((r["data"]["configuration"]["general"]["generatedPath"].as_str().filter(|p| !p.is_empty()).map(String::from), l))
}
/// Looks for what Stash made of scenes: in the folder given, or in the likely ones. Stash doesn't make it for every scene, so one is enough.
fn find_generated(a: &App, s: &Saved, folder: Option<&str>, out: &mut FoundPictures) -> Result<()> {
    let (said, some) = some_scenes(a, s)?;
    let mut likely: Vec<PathBuf> = vec![];
    if let Some(f) = folder { likely.extend([f.into(), Path::new(f).join("generated")]); } else {
        likely.extend(a.generated());
        if let Some(p) = &said { likely.extend([p.into(), stash::here(&s.map(), p).into()]); }
        // Stash keeps the two beside each other unless told otherwise.
        for beside in [out.folder.as_ref().map(PathBuf::from), s.database.as_ref().map(PathBuf::from)].into_iter().flatten() {
            if let Some(d) = beside.parent() { likely.push(d.join("generated")); if let Some(n) = said.as_ref().and_then(|p| Path::new(p).file_name()) { likely.push(d.join(n)); } }
        }
    }
    (out.generated_in_stash, out.scenes_tried) = (said, some.len());
    for p in likely {
        let n = some.iter().filter(|h| h.len() == 16 && [p.join("vtt").join(format!("{h}_sprite.jpg")), p.join("screenshots").join(format!("{h}.mp4"))].iter().any(|f| crate::scenes::usable(f))).count();
        if n > 0 { (out.generated, out.scenes_found) = (Some(p.display().to_string()), n); break; }
    }
    Ok(())
}
const SOME: usize = 8;
/// A few of Stash's pictures by their names: the newest, so an old copy of the folder doesn't pass for it.
fn some(a: &App, s: &Saved) -> Result<(bool, Option<String>, Vec<String>)> {
    if let Some(d) = s.readable_database() {
        let c = db::read_only(&d)?;
        let l: Vec<String> = c.prepare("SELECT hash FROM (SELECT p.image_blob hash,p.created_at t FROM performers p UNION SELECT s.cover_blob,s.created_at FROM scenes s) JOIN blobs b ON b.checksum=hash WHERE b.blob IS NULL ORDER BY t DESC LIMIT ?1")?
            .query_map([SOME as i64], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        return Ok((!l.is_empty(), None, l));
    }
    let st = connect(a, s)?;
    let where_ = st.ask("query AlcovaPictures{configuration{general{blobsStorage blobsPath}}}", json!({})).unwrap_or_default();
    let g = &where_["data"]["configuration"]["general"];
    let said = g["blobsPath"].as_str().filter(|p| !p.is_empty()).map(String::from);
    if g["blobsStorage"] == "DATABASE" { return Ok((false, None, vec![])); }
    let mut names = vec![];
    for (q, field, list, at) in [("findPerformers(filter:$f){performers{image_path}}", "findPerformers", "performers", "image_path"), ("findStudios(filter:$f){studios{image_path}}", "findStudios", "studios", "image_path"), ("findTags(filter:$f){tags{image_path}}", "findTags", "tags", "image_path")] {
        let r = st.ask(&format!("query AlcovaFaces($f:FindFilterType!){{{q}}}"), json!({"f": {"page": 1, "per_page": 40, "sort": "created_at", "direction": "DESC"}}))?;
        for u in r["data"][field][list].as_array().into_iter().flatten().filter_map(|x| x[at].as_str()).filter(|u| !u.contains("default=true")) {
            if names.len() >= SOME { break; }
            if let Some(b) = st.picture(u)? { names.push(md5(&b)); }
        }
    }
    Ok((true, said, names))
}
fn fits(folder: &Path, some: &[String]) -> usize { some.iter().filter(|h| in_blobs(folder, h).is_file()).count() }
/// Looks whether `folder` is Stash's, or for it in the likely places if none is given.
pub fn find(a: &App, s: &Saved, folder: Option<&str>, generated: Option<&str>) -> Result<FoundPictures> {
    let mut out = find_blobs(a, s, folder)?;
    // An old Stash may not say; then Alcova makes its own.
    if let Err(e) = find_generated(a, s, generated, &mut out) { tracing::info!("looking for what Stash made: {e:#}"); }
    Ok(out)
}
fn find_blobs(a: &App, s: &Saved, folder: Option<&str>) -> Result<FoundPictures> {
    let (apart, in_stash, some) = some(a, s)?;
    let mut out = FoundPictures { apart, in_stash: in_stash.clone(), tried: some.len(), ..Default::default() };
    if !apart || some.is_empty() { return Ok(out); }
    let enough = |n: usize| n > 0 && n * 4 >= some.len() * 3;
    let mut best = |p: &Path| { let n = fits(p, &some); out.found = out.found.max(n); if enough(n) { out.folder = Some(p.display().to_string()); } enough(n) };
    if let Some(f) = folder {
        // Whoever picks Stash's own folder means the one in it.
        if !best(Path::new(f)) { best(&Path::new(f).join("blobs")); }
        return Ok(out);
    }
    let mut likely: Vec<PathBuf> = s.pictures_place().into_iter().collect();
    if let Some(p) = &in_stash { likely.push(p.into()); likely.push(stash::here(&s.map(), p).into()); }
    likely.extend(a.generated().and_then(|g| Some(g.parent()?.join("blobs"))));
    if likely.iter().any(|p| best(p)) { return Ok(out); }
    let _ = nearby(&PLACES.map(PathBuf::from), Duration::from_secs(4), &mut best);
    Ok(out)
}
/// Where disks and programs' data usually are.
pub const PLACES: [&str; 11] = ["/mnt", "/media", "/srv", "/opt", "/data", "/videos", "/stash", "/home", "/volume1", "/volume2", "/Volumes"];
/// Whether a folder has these files, by their place in it and their size. Some may be gone since Stash looked.
pub fn holds(folder: &Path, files: &[(String, u64)]) -> bool {
    let some = &files[..files.len().min(8)];
    some.iter().filter(|(p, n)| std::fs::metadata(folder.join(p)).is_ok_and(|m| m.len() == *n)).count() * 2 > some.len()
}
/// Looks for the folder that has these files, the nearest first and not for long.
pub fn folder_with(from: &[PathBuf], files: &[(String, u64)], until: Instant) -> Option<PathBuf> {
    // Most folders don't even have the first part of any of them, and one look tells.
    let first: HashSet<&str> = files.iter().take(8).filter_map(|(p, _)| p.split('/').next()).collect();
    let mut next: VecDeque<(PathBuf, usize)> = from.iter().map(|p| (p.clone(), 0)).collect();
    while let Some((dir, deep)) = next.pop_front() {
        if Instant::now() > until { return None; }
        let Ok(l) = std::fs::read_dir(&dir) else { continue };
        let (mut likely, mut inside) = (false, vec![]);
        for e in l.flatten() {
            if Instant::now() > until { return None; }
            let name = e.file_name();
            likely |= name.to_str().is_some_and(|n| first.contains(n));
            if deep < 3 && inside.len() < 500 && !name.to_string_lossy().starts_with('.') && e.file_type().is_ok_and(|t| t.is_dir()) { inside.push((e.path(), deep + 1)); }
        }
        if likely && holds(&dir, files) { return Some(dir); }
        next.extend(inside);
    }
    None
}
/// Looks for a folder called `blobs` where disks and programs' data usually are, for a short while.
fn nearby(from: &[PathBuf], time: Duration, fits: &mut dyn FnMut(&Path) -> bool) -> Option<PathBuf> {
    let mut got = None;
    around(from, time, &mut |p, name, folder| {
        if !folder || name != "blobs" { return Go::On; }
        if !fits(p) { return Go::Past; }
        got = Some(p.to_path_buf());
        Go::Stop
    });
    got
}
/// What to do after something was looked at: go into it if it is a folder, leave it, or end.
pub(crate) enum Go { On, Past, Stop }
/// Goes through what is where disks and programs' data usually are, for a short while. `see` gets each file and folder
/// with its name in small letters, and whether it is a folder.
pub(crate) fn around(from: &[PathBuf], time: Duration, see: &mut dyn FnMut(&Path, &str, bool) -> Go) {
    let until = Instant::now() + time;
    let mut next: VecDeque<(PathBuf, usize)> = from.iter().map(|p| (p.clone(), 0)).collect();
    while let Some((dir, deep)) = next.pop_front() {
        if Instant::now() > until { return; }
        let Ok(l) = std::fs::read_dir(&dir) else { continue };
        for e in l.flatten().take(2000) {
            if Instant::now() > until { return; }
            let (name, folder) = (e.file_name().to_string_lossy().to_lowercase(), e.file_type().is_ok_and(|t| t.is_dir()));
            match see(&e.path(), &name, folder) { Go::On => {} Go::Past => continue, Go::Stop => return }
            if !folder { continue; }
            if name.starts_with('.') && name != ".stash" || deep >= 4 { continue; }
            // Below the first folders only what sounds like a program's data, so a large library isn't walked through.
            let sounds = ["stash", "docker", "appdata", "config", "data", "apps", "containers"].iter().any(|w| name.contains(w));
            if name.contains("stash") { next.push_front((e.path(), deep + 1)); } else if deep < 1 || sounds { next.push_back((e.path(), deep + 1)); }
        }
    }
}

/// Stash, told to give up when the job is stopped.
impl Stash {
    pub fn stopping(mut self, a: &Arc<App>, job: i64) -> Self { let a = a.clone(); self.stop = Some(Arc::new(move || crate::plugins::stopped(&a, job))); self }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_folder_is_found_where_programs_keep_their_data() {
        let t = tempfile::tempdir().unwrap();
        for d in ["docker/Stash/blobs/ab", "docker/Stash/config/blobs", "films/a/b/c/blobs", "x/y/blobs"] { std::fs::create_dir_all(t.path().join(d)).unwrap(); }
        let right = t.path().join("docker/Stash/blobs");
        let mut seen = vec![];
        let got = nearby(&[t.path().into()], Duration::from_secs(5), &mut |p| { seen.push(p.to_path_buf()); p.join("ab").is_dir() });
        assert_eq!(got, Some(right));
        assert!(!seen.iter().any(|p| p.starts_with(t.path().join("films"))), "films aren't gone through: {seen:?}");
    }
    #[test]
    fn a_folder_is_known_by_the_files_in_it() {
        let t = tempfile::tempdir().unwrap();
        for (p, n) in [("disk/films/a/1.mp4", 3), ("disk/films/2.mp4", 4), ("disk/old/a/1.mp4", 9), ("disk/old/2.mp4", 9)] { let p = t.path().join(p); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, vec![0; n]).unwrap(); }
        let look = |files: &[(&str, u64)]| folder_with(&[t.path().into()], &files.iter().map(|(p, n)| (p.to_string(), *n)).collect::<Vec<_>>(), Instant::now() + Duration::from_secs(5));
        assert_eq!(look(&[("a/1.mp4", 3), ("2.mp4", 4)]), Some(t.path().join("disk/films")), "not one with files of the same name");
        assert_eq!(look(&[("a/1.mp4", 3), ("2.mp4", 4), ("gone.mp4", 1)]), Some(t.path().join("disk/films")));
        assert_eq!(look(&[("b/1.mp4", 3)]), None);
    }
}
