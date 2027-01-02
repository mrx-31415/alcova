//! The first copy from a connected Stash, as a background job. Stash's library is read into a copy of its tables (from
//! its database file when Alcova can read it, otherwise through its web API), turned into Alcova's tables by the same
//! steps as the move, compared value by value, and then added to the library in use in one transaction. What is
//! here already is matched and only filled in. Everything the copy brought can be undone as one run under Changes.
use crate::index::Viewer;
use crate::lookup::{self, Run};
use crate::stash::{self, Keep, Options};
use crate::stash_live::{self, Saved};
use crate::{App, db, scenes, work};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use utoipa::ToSchema;

pub const WHAT: &str = "Copy from Stash";
pub const SYNC: &str = "Sync with Stash";
const KINDS: [(&str, &str, &str); 4] = [("tag", "tags", "m_tag"), ("studio", "studios", "m_studio"), ("performer", "performers", "m_performer"), ("scene", "scenes", "m_scene")];

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Job { pub who: i64, pub libraries: Option<Vec<i64>> }

/// New, found here already, and left out, for one kind.
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, Default, Debug, PartialEq)]
pub struct Tally { pub new: i64, pub existing: i64, pub skipped: i64 }
#[derive(Serialize, Deserialize, ToSchema, Clone, Default, Debug)]
pub struct Brought { pub scenes: Tally, pub performers: Tally, pub studios: Tally, pub tags: Tally, pub moments: Tally, /** Plays and Os */ pub history: i64, pub filters: i64 }

/// How the copy goes, or how it went.
#[derive(Serialize, Deserialize, ToSchema, Clone, Default, Debug)]
pub struct Copying {
    /** `waiting`, `running`, `done` or `failed` */ pub state: String,
    /** What it does now: `reading`, `scenes`, `pictures`, `checking`, `saving` */ pub phase: Option<String>,
    pub done: usize, pub of: usize,
    /** How Stash was read: `file` from its database file, `download` from a backup it made, `api` through its web API */ pub route: Option<String>,
    /** For `/runs/{id}/undo` */ pub run: Option<i64>,
    pub counts: Option<Brought>, pub error: Option<String>,
    /** What stayed in Stash, in plain words */ pub left_out: Vec<String>,
    /** How many comparisons with Stash were made, each over all values of one kind. Nothing differed, or there would be no copy */ #[serde(default)] pub checks: Option<usize>,
    pub at: i64,
    /** When it started what it does now */ #[serde(default)] pub since: i64,
    /// What happens afterwards is arranged. A choice made later has to arrange it itself.
    #[serde(skip)] #[schema(ignore)] pub(crate) settled: bool,
}
/// The copy that runs now, by data folder: tests run several servers in one program.
static NOW: Mutex<BTreeMap<PathBuf, Copying>> = Mutex::new(BTreeMap::new());
fn now_of(a: &App) -> Option<Copying> { NOW.lock().unwrap().get(&a.data).cloned() }

/// Of custom fields `t`, those nobody removed here.
const WANTED: &str = " AND NOT EXISTS(SELECT 1 FROM main.custom_names w WHERE w.kind=t.kind AND w.field=t.field AND w.removed_at IS NOT NULL)";
/// The copy that runs now, or else the last one, unless it was undone.
pub fn state(a: &App) -> Result<Option<Copying>> {
    if let Some(n) = now_of(a) { return Ok(Some(n)); }
    let waiting = a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM jobs WHERE kind='stash' AND state IN ('waiting','running') AND json_extract(options,'$.sync') IS NULL")?.exists([])?))?;
    // What is read ahead is part of the copy that waits for it.
    if waiting { return Ok(Some(match AHEAD.lock().unwrap().get(&a.data) { Some(Ahead::Reading(n)) => n.clone(), _ => Copying { state: "waiting".into(), at: db::now(), ..Default::default() } })); }
    let last: Option<Copying> = a.db.setting::<Option<Copying>>("stash_copy")?.flatten();
    Ok(match last {
        Some(l) if l.run.is_some_and(|r| a.db.read(|c| Ok(c.query_row("SELECT undone_at IS NULL FROM runs WHERE id=?1", [r], |x| x.get::<_, bool>(0)).optional()?.unwrap_or(false))).unwrap_or(false)) || l.state == "failed" => Some(l),
        _ => None,
    })
}

/// Starts the copy, unless one runs or Stash is copied already.
pub fn start(a: &App, job: &Job) -> Result<()> {
    if now_of(a).is_some() { return Ok(()); }
    a.db.write(|c| {
        if c.prepare_cached("SELECT 1 FROM jobs WHERE kind='stash' AND state IN ('waiting','running') AND json_extract(options,'$.sync') IS NULL")?.exists([])? { return Ok(()); }
        work::add(c, &work::NewJob { kind: "stash", item: 0, options: serde_json::to_value(job)?, priority: 60, delay_s: 0 })?;
        Ok(())
    })?;
    a.work.changed();
    Ok(())
}

// Reading ahead ---------------------------------------------------------------------------------------

/// While someone still looks at what was found, Stash is read and checked already. Nothing of it is in the library before
/// the copy is asked for, which then only has to add it.
enum Ahead { Reading(Copying), /** `of`: what it was read with */ Ready { of: Value, at: std::time::Instant, route: Option<String>, staged: Staged } }
static AHEAD: Mutex<BTreeMap<PathBuf, Ahead>> = Mutex::new(BTreeMap::new());
/// Older than this it is read again, as Stash goes on.
const FRESH: std::time::Duration = std::time::Duration::from_secs(300);
const EARLY: &str = "kind='stash' AND json_extract(options,'$.early') IS NOT NULL";
/// Everything that what is read depends on.
fn read_with(s: &Saved) -> Value { json!({"id": s.id, "address": s.address, "database": s.database, "pictures": s.pictures_place(), "folders": s.map(), "leave": s.leave}) }

/// Starts to read ahead with these choices, unless that is going on or done. What was read with others goes.
pub fn read_ahead(a: &App, s: &Saved) -> Result<()> {
    if now_of(a).is_some() || a.db.read(|c| copied(c, &s.id))?.is_some() { return Ok(()); }
    if keep_ahead(a, s)? { return Ok(()); }
    a.db.write(|c| work::add(c, &work::NewJob { kind: "stash", item: 0, options: json!({"early": read_with(s), "with": s, "only": "early", "sync": false}), priority: 50, delay_s: 0 }).map(drop))?;
    a.work.changed();
    Ok(())
}
/// Whether what these choices need is read or being read. Anything read with others is dropped.
fn keep_ahead(a: &App, s: &Saved) -> Result<bool> {
    let of = read_with(s);
    let jobs: Vec<(i64, String, String)> = a.db.read(|c| Ok(c.prepare(&format!("SELECT id,state,json_extract(options,'$.early') FROM jobs WHERE {EARLY}"))?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?))?;
    let mut have = false;
    for (id, state, with) in jobs {
        if serde_json::from_str::<Value>(&with).is_ok_and(|w| w == of) { have = true; }
        else if state == "running" { a.work.stops.lock().unwrap().insert(id); }
        else { a.db.write(|c| Ok(c.execute("DELETE FROM jobs WHERE id=?1 AND state<>'running'", [id])?))?; }
    }
    let mut all = AHEAD.lock().unwrap();
    match all.get(&a.data) {
        Some(Ahead::Ready { of: with, at, .. }) if *with == of && at.elapsed() < FRESH => have = true,
        Some(Ahead::Ready { .. }) => if let Some(Ahead::Ready { staged, .. }) = all.remove(&a.data) { staged.done(false); },
        _ => {}
    }
    Ok(have)
}
/// Throws away what was read ahead.
pub fn drop_ahead(a: &App) -> Result<()> { keep_ahead(a, &Saved { id: "none".into(), ..Default::default() }).map(drop) }
fn early(a: &Arc<App>, job: i64, options: Value) -> Result<()> {
    let saved: Saved = serde_json::from_value(options["with"].clone())?;
    if a.db.read(|c| copied(c, &saved.id))?.is_some() { return Ok(()); }
    let new = Copying { state: "running".into(), phase: Some("reading".into()), at: db::now(), since: db::now(), ..Default::default() };
    if let Some(Ahead::Ready { staged, .. }) = AHEAD.lock().unwrap().insert(a.data.clone(), Ahead::Reading(new)) { staged.done(false); }
    let show = |f: &dyn Fn(&mut Copying)| if let Some(Ahead::Reading(n)) = AHEAD.lock().unwrap().get_mut(&a.data) { show_in(n, f); };
    let say = |what: &'static str, done, of| { show(&|n| { n.phase = Some(what.into()); n.done = done; n.of = of; }); let _ = a.work.events.send(work::Event::Work); };
    let read = || { let _archive = a.folders.hold(crate::folders::Kind::Archive)?; read(a, job, &saved, &a.folders.path("archive"), false, &|r| show(&|n| n.route = Some(r.into())), &say) };
    let staged = read();
    let mut all = AHEAD.lock().unwrap();
    let route = match all.remove(&a.data) { Some(Ahead::Reading(n)) => n.route, _ => None };
    match staged {
        Ok(s) if crate::plugins::stopped(a, job) => s.done(false),
        Ok(staged) => {
            let part = staged.part.clone();
            all.insert(a.data.clone(), Ahead::Ready { of: read_with(&saved), at: std::time::Instant::now(), route, staged });
            // Someone who walks away leaves nothing behind.
            let data = a.data.clone();
            std::thread::spawn(move || {
                std::thread::sleep(FRESH);
                let mut all = AHEAD.lock().unwrap();
                if matches!(all.get(&data), Some(Ahead::Ready { staged, .. }) if staged.part == part) && let Some(Ahead::Ready { staged, .. }) = all.remove(&data) { staged.done(false); }
            });
        }
        // The copy tries again, and says what is wrong if it still is.
        Err(e) => if !crate::plugins::stopped(a, job) { tracing::info!("reading Stash ahead of the copy didn't work: {e:#}"); }
    }
    Ok(())
}
/// What was read ahead with these choices, if it is still fresh.
fn take_ahead(a: &App, s: &Saved) -> Result<Option<(Staged, Option<String>)>> {
    keep_ahead(a, s)?;
    Ok(match AHEAD.lock().unwrap().remove(&a.data) { Some(Ahead::Ready { staged, route, .. }) => Some((staged, route)), _ => None })
}
/// At start: what a server that was stopped had read, for a copy that never came or starts anew.
pub fn tidy(a: &App) -> Result<()> {
    a.db.write(|c| Ok(c.execute(&format!("DELETE FROM jobs WHERE {EARLY}"), [])?))?;
    let folder = a.folders.path("archive");
    for f in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        let Some(n) = name.strip_suffix(".alcova.part").and_then(|n| n.strip_prefix("stash-")).filter(|n| n.parse::<i64>().is_ok()) else { continue };
        Staged { part: f.path(), snapshot: folder.join(format!("stash-{n}.sqlite")), report: Default::default() }.done(false);
    }
    Ok(())
}

// Afterwards ------------------------------------------------------------------------------------------

/// Held while it is arranged what happens after the copy, so a choice made at that moment isn't missed.
static AFTER: Mutex<()> = Mutex::new(());
/// Chooses what happens after the copy: before it, while it runs, or once it is done.
pub fn choose_then(a: &App, then: stash_live::Then, every_minutes: Option<i64>) -> Result<()> {
    use stash_live::Then;
    let _one = AFTER.lock().unwrap_or_else(|e| e.into_inner());
    let mut s: Saved = a.db.setting("stash")?.context("Connect to Stash first")?;
    s.then = Some(then);
    s.sync.on = then != Then::Move;
    if let Some(m) = every_minutes { s.sync.every_minutes = m; }
    if then != Then::Both { s.send = Default::default(); }
    a.db.write(|c| db::set_setting(c, "stash", &s))?;
    if a.db.read(|c| copied(c, &s.id))?.is_none() || now_of(a).is_some_and(|n| !n.settled) { return Ok(()); }
    // What changed in Stash since it was read comes along before the connection ends.
    if then == Then::Move { crate::stash_sync::last(a)?; }
    arrange(a, s)
}
fn arrange(a: &App, mut s: Saved) -> Result<()> {
    use crate::stash_leave::Clips;
    use stash_live::Then;
    if s.then == Some(Then::Move) {
        // Pictures and what else is shown from Stash's folders is copied first, as when it is chosen later.
        return crate::stash_leave::start(a, true, if a.work.settings().previews { Clips::Make } else { Clips::Copy });
    }
    if s.then == Some(Then::Both) && !s.send.on {
        // Everything here came from Stash just now, so there is nothing to look through first.
        s.send = crate::stash_send::Sending { on: true, since: Some(db::now()) };
        a.db.write(|c| db::set_setting(c, "stash", &s))?;
    }
    crate::stash_pictures::schedule(a)?;
    if s.sync.on { crate::stash_sync::schedule(a, s.sync.every_minutes.max(5) * 60)?; }
    a.work.changed();
    Ok(())
}

/// Stops the copy. What it read is thrown away; once it is being added to the library, that is finished.
pub fn cancel(a: &App) -> Result<()> {
    const MINE: &str = "kind='stash' AND json_extract(options,'$.sync') IS NULL";
    drop_ahead(a)?;
    a.db.write(|c| Ok(c.execute(&format!("DELETE FROM jobs WHERE {MINE} AND state='waiting'"), [])?))?;
    if let Some(id) = a.db.read(|c| Ok(c.query_row(&format!("SELECT id FROM jobs WHERE {MINE} AND state='running'"), [], |r| r.get::<_, i64>(0)).optional()?))? { a.work.stops.lock().unwrap().insert(id); }
    a.work.changed();
    Ok(())
}
/// The run of a copy that is still in place, if there is one.
pub fn copied(c: &Connection, stash: &str) -> Result<Option<i64>> {
    Ok(c.query_row("SELECT l.run_id FROM stash_links l JOIN runs r ON r.id=l.run_id WHERE l.stash=?1 AND r.undone_at IS NULL LIMIT 1", [stash], |r| r.get(0)).optional()?)
}
/// What a copy brought, from the links it left. Once undone, nothing.
pub fn tally(c: &Connection, run: i64) -> Result<Brought> {
    let mut n = Brought::default();
    let mut q = c.prepare_cached("SELECT kind,made,count(*) FROM stash_links WHERE run_id=?1 GROUP BY 1,2")?;
    for row in q.query_map([run], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?, r.get::<_, i64>(2)?)))? {
        let (kind, made, count) = row?;
        let t = match kind.as_str() { "scene" => &mut n.scenes, "performer" => &mut n.performers, "studio" => &mut n.studios, "tag" => &mut n.tags, _ => &mut n.moments };
        if made { t.new = count } else { t.existing = count }
    }
    n.history = c.query_row("SELECT count(*) FROM stash_added WHERE run_id=?1 AND what='history'", [run], |r| r.get(0))?;
    n.filters = c.query_row("SELECT count(*) FROM stash_added WHERE run_id=?1 AND what='filter'", [run], |r| r.get(0))?;
    Ok(n)
}
/// A copy from Stash, or a sync with it: undone as a whole.
pub fn is_copy(c: &Connection, run: i64) -> Result<bool> { Ok(c.query_row("SELECT what IN (?2,?3) FROM runs WHERE id=?1", params![run, WHAT, SYNC], |r| r.get(0)).optional()?.unwrap_or(false)) }

fn show_in(n: &mut Copying, f: impl FnOnce(&mut Copying)) { let was = n.phase.clone(); f(n); if n.phase != was { n.since = db::now(); } }
fn show(a: &App, f: impl FnOnce(&mut Copying)) {
    let Some(share) = NOW.lock().unwrap().get_mut(&a.data).map(|n| { show_in(n, f); (n.of > 0).then(|| n.done as f64 / n.of as f64) }) else { return };
    // Background work shows the same bar.
    for x in a.work.now.lock().unwrap().values_mut().filter(|x| x.kind == "stash") { x.done = share; }
    let _ = a.work.events.send(work::Event::Work);
}

/// The job: reads Stash, makes and checks the copy, and adds it.
pub fn work(a: &Arc<App>, job: i64, options: Value) -> Result<()> {
    if crate::stash_leave::is_leave(&options) { return crate::stash_leave::work(a, job, options["files"] == serde_json::json!(true), options["clips"] == "make"); }
    if crate::stash_pictures::is_pictures(&options) { return crate::stash_pictures::work(a, job); }
    if let Some(run) = options["plan"].as_i64() { return plan(a, job, run); }
    if options["early"].is_object() { return early(a, job, options); }
    if crate::stash_sync::is_sync(&options) { return crate::stash_sync::work(a, job); }
    let o: Job = serde_json::from_value(options)?;
    NOW.lock().unwrap().insert(a.data.clone(), Copying { state: "running".into(), phase: Some("reading".into()), at: db::now(), since: db::now(), ..Default::default() });
    let done = copy(a, job, &o);
    let mut end = NOW.lock().unwrap().remove(&a.data).unwrap_or_default();
    let stopped = done.is_err() && crate::plugins::stopped(a, job);
    match &done {
        Ok(()) => end.state = "done".into(),
        Err(e) => { end.state = "failed".into(); end.error = Some(format!("{e:#}")); }
    }
    end.phase = None;
    a.db.write(|c| db::set_setting(c, "stash_copy", &(!stopped).then_some(end)))?;
    let _ = a.work.events.send(work::Event::Work);
    // A copy that went wrong is told on the page; trying it again by itself would go wrong the same way.
    if let Err(e) = done && !stopped { tracing::warn!("copying from Stash: {e:#}"); }
    Ok(())
}

/// Stash read and turned into Alcova's tables, checked against it value by value.
pub(crate) struct Staged { pub part: PathBuf, pub snapshot: PathBuf, pub report: stash::Report }
impl Staged {
    /// Takes away the staged tables, and the snapshot unless it is kept as a record.
    pub(crate) fn done(&self, keep: bool) {
        for end in ["", "-wal", "-shm"] { let _ = std::fs::remove_file(format!("{}{end}", self.part.display())); }
        if !keep { let _ = std::fs::remove_file(&self.snapshot); }
    }
}
pub(crate) type Say<'a> = &'a (dyn Fn(&'static str, usize, usize) + Sync);

/// Reads all of Stash: from its database file when Alcova can, else from a backup Stash makes, else through its web API.
/// The first copy keeps what it read in `archive`; a sync reads into `dir`. Pictures stay in Stash's folder, or come later
/// from its web address, except in a sync that keeps copies: that brings the ones Alcova lacks.
pub(crate) fn read(a: &Arc<App>, job: i64, saved: &Saved, dir: &Path, sync: bool, route: &dyn Fn(&'static str), say: Say) -> Result<Staged> {
    std::fs::create_dir_all(dir)?;
    let at = db::now();
    let snapshot = dir.join(format!("stash-{at}.sqlite"));
    let part = dir.join(format!("stash-{at}.alcova.part"));
    let took = std::time::Instant::now();
    let file = saved.readable_database();
    let mut pictures = file.as_ref().and_then(|_| saved.pictures_folder());
    let mut unpacked = None;
    let _writing = a.folders.hold(crate::folders::Kind::Pictures)?;
    let ours = a.folders.path("pictures");
    let keep = if sync && saved.own_pictures { Keep::Copy } else if saved.pictures_place().is_some_and(|p| p.is_dir()) { if sync { Keep::There } else { Keep::Trust } } else if saved.address.is_some() { Keep::Later } else { Keep::Copy };
    ensure!(matches!(keep, Keep::Copy | Keep::There | Keep::Trust) || saved.pictures.is_none(), "The folder with Stash’s pictures can’t be read. Is its disk on?");
    let how = match &file {
        // Work from a complete copy, so a running Stash can't change things halfway.
        Some(d) => { route("file"); db::copy(&db::read_only(d)?, &snapshot)?; "file" }
        None => {
            route("download");
            let s = stash_live::connect(a, saved)?.stopping(a, job);
            // Stash's own backup is the whole database, as the move reads it. A Stash too old for the move is read through its web API.
            let backup = crate::stash_api::backup(&s, dir, &format!("stash-{at}"), (keep == Keep::Copy).then_some(ours.as_path()), say)?;
            let fits = |b: &crate::stash_api::Backup| db::read_only(&b.database).and_then(|c| Ok(c.query_row("SELECT max(version) FROM schema_migrations", [], |r| r.get::<_, i64>(0))?)).is_ok_and(|v| v >= stash::STASH_TABLES);
            match backup {
                Some(b) if fits(&b) => { unpacked = b.pictures.clone(); pictures = if matches!(keep, Keep::There | Keep::Trust) { saved.pictures_folder() } else { b.pictures }; "download" }
                b => {
                    if let Some(b) = b { let _ = std::fs::remove_file(&b.database); if let Some(p) = b.pictures { let _ = std::fs::remove_dir_all(p); } }
                    route("api");
                    crate::stash_api::snapshot(&s, &snapshot, say)?;
                    "api"
                }
            }
        }
    };
    work::step(a, job, "reading Stash", Some(took.elapsed().as_secs_f64()), Some(match how { "file" => "from its database file", "download" => "from its own backup", _ => "through its web API" }));
    if crate::plugins::stopped(a, job) { let _ = std::fs::remove_file(&snapshot); if let Some(p) = &unpacked { let _ = std::fs::remove_dir_all(p); } anyhow::bail!("stopped"); }
    let took = std::time::Instant::now();
    say("checking", 0, 0);
    // What was there before still is, so a disk isn't asked about each picture every time.
    let known = if sync && keep != Keep::Copy { a.db.read(|c| Ok(c.prepare("SELECT hash,bytes FROM pictures WHERE bytes IS NOT NULL")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?))? } else { Default::default() };
    let options = Options { database: snapshot.clone(), pictures, keep, known, map: saved.map(), leave: saved.leave.clone(), owner: "Stash".into() };
    let staged = stash::stage(&options, &ours, &snapshot, &part, &|_| ());
    // The pictures are Alcova's own now, or it failed: either way the unpacked ones are done with.
    if let Some(p) = unpacked { let _ = std::fs::remove_dir_all(p); }
    let report = match staged { Ok(r) => r, Err(e) => { let _ = std::fs::remove_file(&part); let _ = std::fs::remove_file(&snapshot); return Err(e); } };
    work::step(a, job, "checking every value", Some(took.elapsed().as_secs_f64()), Some(&format!("{} comparisons", report.checks)));
    Ok(Staged { part, snapshot, report })
}

fn copy(a: &Arc<App>, job: i64, o: &Job) -> Result<()> {
    let saved: Saved = a.db.setting("stash")?.context("Connect to Stash first")?;
    ensure!(a.db.read(|c| copied(c, &saved.id))?.is_none(), "Stash is copied already. Undo that copy under Changes to copy it again.");
    let viewer = Viewer { profile: o.who, libraries: o.libraries.clone(), edits: false, within: None };
    let say = |what: &'static str, done, of| show(a, |n| { n.phase = Some(what.into()); n.done = done; n.of = of; });
    let _archive = a.folders.hold(crate::folders::Kind::Archive)?;
    let staged = match take_ahead(a, &saved)? {
        Some((staged, route)) => { show(a, |n| n.route = route); staged }
        None => read(a, job, &saved, &a.folders.path("archive"), false, &|r| show(a, |n| n.route = Some(r.into())), &say)?,
    };
    let (part, report) = (&staged.part, &staged.report);
    if crate::plugins::stopped(a, job) { staged.done(false); bail!("stopped"); }
    // Before the folders are here, as they are looked through from then on.
    if let Err(e) = stash_live::skip_as_stash(a, &saved) { staged.done(false); return Err(e); }
    let took = std::time::Instant::now();
    show(a, |n| n.phase = Some("saving".into()));
    // Stash's disk has nothing else to do now, and after this it is known what is left to make.
    let list = a.clone();
    std::thread::spawn(move || crate::scenes::list_made(&list));
    let skip: Vec<String> = saved.folders.iter().filter(|f| !f.copy).map(|f| f.here.clone()).collect();
    let merged = a.db.write_beside(part, |c| merge(c, a, &viewer, &saved, &skip, part, &Mode::Copy));
    staged.done(true);
    let (run, counts, _) = merged?;
    work::step(a, job, "adding the copy", Some(took.elapsed().as_secs_f64()), Some(&format!("{} new scenes, {} here already", counts.scenes.new, counts.scenes.existing)));
    let left_out = left_out(report, &counts);
    show(a, |n| { n.run = Some(run); n.counts = Some(counts); n.left_out = left_out; n.checks = Some(report.checks); n.phase = Some("finishing".into()); });
    let took = std::time::Instant::now();
    a.names_changed()?;
    a.db.write(|c| work::add(c, &work::NewJob { kind: "stash", item: 0, options: json!({"plan": run, "only": "plan", "sync": false}), priority: 40, delay_s: 0 }).map(drop))?;
    work::step(a, job, "finishing", Some(took.elapsed().as_secs_f64()), None);
    crate::pictures::fill_sizes_logged(a, Some(job));
    let _one = AFTER.lock().unwrap_or_else(|e| e.into_inner());
    arrange(a, a.db.setting("stash")?.context("Connect to Stash first")?)?;
    show(a, |n| n.settled = true);
    Ok(())
}

/// Queues what the scenes of a copy lack. What Stash made already isn't made again, so first it has to be known what that
/// is, which can take a minute or two on a network disk. The library is in use meanwhile.
fn plan(a: &App, job: i64, run: i64) -> Result<()> {
    let took = std::time::Instant::now();
    crate::scenes::list_made(a);
    // Only the new scenes can lack pictures: looking through the whole library for them takes long in a large one.
    let new = a.db.read(|c| Ok(c.prepare("SELECT item FROM stash_links WHERE run_id=?1 AND kind='scene' AND made")?.query_map([run], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    let lack = work::make_for(a, &new)?;
    work::step(a, job, "what Stash made", Some(took.elapsed().as_secs_f64()), Some(&format!("pictures to make for {lack} scenes")));
    Ok(())
}

/// What stayed in Stash, in words.
fn left_out(r: &stash::Report, n: &Brought) -> Vec<String> {
    let mut out = vec![];
    for (what, list) in &r.left_behind {
        if list.is_empty() { continue; }
        out.push(match what.as_str() {
            "tags" => format!("{} tags made by plugins", list.len()),
            "pictures missing in Stash" => format!("{} pictures Stash doesn't have any more", list.len()),
            "saved filters" => format!("{} saved filters Alcova can't ask the same way: {}", list.len(), list.join("; ")),
            "measurements kept as text only" => format!("{} measurements kept as text only", list.len()),
            w => format!("{} {w}", list.len()),
        });
    }
    for (table, count) in &r.archived { out.push(format!("{count} {}", table.replace('_', " "))); }
    if n.scenes.skipped > 0 { out.push(format!("{} scenes in folders left out, or that match more than one scene here", n.scenes.skipped)); }
    out
}

// Adding the copy -------------------------------------------------------------------------------

fn one<T: rusqlite::types::FromSql>(c: &Connection, sql: &str) -> Result<T> { c.query_row(sql, [], |r| r.get(0)).with_context(|| sql.to_string()) }
fn columns(c: &Connection, table: &str) -> Result<Vec<String>> {
    Ok(c.prepare(&format!("SELECT name FROM pragma_table_info('{table}','main')"))?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}
/// The rows of a table that the copy brings, with references to other things through their maps.
fn select(c: &Connection, table: &str, map: &str, refs: &[(&str, &str)], only: &str) -> Result<(String, String)> {
    let cols = columns(c, table)?;
    let get: Vec<String> = cols.iter().map(|col| match (col.as_str(), refs.iter().find(|r| r.0 == col)) {
        ("id", _) => "m.new".into(),
        (_, Some((_, to))) => format!("(SELECT new FROM temp.{to} WHERE old=t.{col})"),
        _ => format!("t.{col}"),
    }).collect();
    Ok((cols.join(","), format!("SELECT {} FROM n.{table} t JOIN temp.{map} m ON m.old=t.id WHERE {only}", get.join(","))))
}
fn bring(c: &Connection, table: &str, map: &str, refs: &[(&str, &str)], only: &str) -> Result<usize> {
    let (cols, sql) = select(c, table, map, refs, only)?;
    Ok(c.execute(&format!("INSERT INTO main.{table}({cols}) {sql}"), [])?)
}
/// What came differs from what was meant to come.
fn differs(c: &Connection, table: &str, map: &str, refs: &[(&str, &str)], only: &str) -> Result<i64> {
    let (cols, sql) = select(c, table, map, refs, only)?;
    one(c, &format!("SELECT count(*) FROM ({sql} EXCEPT SELECT {cols} FROM main.{table})"))
}
/// New things keep Stash's number where it is free here, so a first copy into an empty Alcova is the same as the move.
fn number(c: &Connection, table: &str, map: &str) -> Result<()> {
    c.execute(&format!("UPDATE temp.{map} SET new=old WHERE made AND old NOT IN (SELECT id FROM main.{table})"), [])?;
    let base: i64 = one(c, &format!("SELECT max(coalesce((SELECT max(id) FROM main.{table}),0),coalesce((SELECT max(new) FROM temp.{map}),0))"))?;
    c.execute(&format!("UPDATE temp.{map} SET new=?1+(SELECT n FROM (SELECT old,row_number() OVER (ORDER BY old) n FROM temp.{map} WHERE made AND new IS NULL) x WHERE x.old={map}.old) WHERE made AND new IS NULL"), [base])?;
    Ok(())
}
fn added(c: &Connection, run: i64, what: &str, key: Value) -> Result<()> {
    c.prepare_cached("INSERT INTO stash_added VALUES(?1,?2,?3)")?.execute(params![run, what, key.to_string()])?;
    Ok(())
}
fn ids(c: &Connection, sql: &str) -> Result<Vec<i64>> { Ok(c.prepare(sql)?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?) }

/// The first copy, or a sync: then what is linked already is compared with what both sides last agreed on.
pub(crate) enum Mode { Copy, Sync { owner: i64, upto: i64 } }
/// What a sync did, besides what it brought that is new.
#[derive(Serialize, Deserialize, ToSchema, Clone, Default, Debug, PartialEq)]
pub struct Synced {
    /** Fields brought up to date from Stash */ pub updated: i64,
    /** Fields both sides changed, waiting for someone's choice */ pub choices: i64,
    /** Things no longer in Stash, marked so; nothing here is deleted */ pub gone: i64,
    /** Things back in Stash after being gone */ pub back: i64,
    /** Plays and Os that happened since */ pub plays: i64,
    /** The newest play or O seen in Stash */ #[serde(skip)] pub upto: i64,
    /** Other writes, such as what both sides now agree on */ #[serde(skip)] pub other: i64,
}
impl Synced { pub fn nothing(&self, n: &Brought) -> bool { self.updated + self.choices + self.gone + self.back + self.plays + self.other == 0 && n.scenes.new + n.scenes.existing + n.performers.new + n.performers.existing + n.studios.new + n.studios.existing + n.tags.new + n.tags.existing + n.moments.new + n.moments.existing == 0 } }
/// A sync that found nothing to change, so it writes nothing.
#[derive(Debug)]
pub(crate) struct Unchanged;
impl std::fmt::Display for Unchanged { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("nothing changed") } }
impl std::error::Error for Unchanged {}

/// Adds the checked tables at `part` to the library in use. Answers the run, to undo it, and what came.
pub(crate) fn merge(c: &Connection, a: &App, who: &Viewer, saved: &Saved, skip: &[String], part: &Path, mode: &Mode) -> Result<(i64, Brought, Synced)> {
    let sync = matches!(mode, Mode::Sync { .. });
    let done = (|| -> Result<(i64, Brought, Synced)> {
        c.execute_batch("PRAGMA defer_foreign_keys=ON")?;
        let run = lookup::new_run(c, Some(who.profile), if sync { SYNC } else { WHAT })?;
        let mut synced = Synced::default();
        let r = Run { c, id: run, from: "stash" };
        let stash = saved.id.as_str();
        let mut n = Brought::default();
        for (_, _, map) in KINDS.iter().chain([("moment", "markers", "m_moment"), ("file", "files", "m_file"), ("folder", "folders", "m_folder")].iter()) {
            c.execute_batch(&format!("DROP TABLE IF EXISTS temp.{map}; CREATE TEMP TABLE {map}(old INTEGER PRIMARY KEY, new INTEGER, made INTEGER NOT NULL DEFAULT 0, how TEXT)"))?;
        }
        // What is linked already is the same thing, whatever it is called now. One deleted here since stays away.
        for (kind, table, map) in &KINDS[..3] {
            c.execute(&format!("INSERT INTO temp.{map}(old,new,how) SELECT t.id,x.id,iif(x.id IS NULL,'deleted','link') FROM n.{table} t JOIN main.stash_links l ON l.stash=?1 AND l.kind='{kind}' AND l.stash_id=CAST(t.id AS TEXT) LEFT JOIN main.{table} x ON x.id=coalesce({},l.item)", crate::doubles::ALSO), [stash])?;
        }
        // Tags and studios have names of their own; a performer is the same when name and disambiguation are, and only one is.
        c.execute("INSERT INTO temp.m_tag(old,new) SELECT t.id,(SELECT x.id FROM main.tags x WHERE x.name=t.name) FROM n.tags t WHERE t.id NOT IN (SELECT old FROM temp.m_tag)", [])?;
        c.execute("INSERT INTO temp.m_studio(old,new) SELECT t.id,(SELECT x.id FROM main.studios x WHERE x.name=t.name) FROM n.studios t WHERE t.id NOT IN (SELECT old FROM temp.m_studio)", [])?;
        c.execute("INSERT INTO temp.m_performer(old,new) SELECT t.id,(SELECT min(x.id) FROM main.performers x WHERE x.name=t.name COLLATE NOCASE AND coalesce(x.disambiguation,'')=coalesce(t.disambiguation,'') HAVING count(*)=1) FROM n.performers t WHERE t.id NOT IN (SELECT old FROM temp.m_performer)", [])?;
        for (_, table, map) in &KINDS[..3] {
            c.execute(&format!("UPDATE temp.{map} SET made=1 WHERE new IS NULL AND how IS NULL"), [])?;
            c.execute(&format!("DELETE FROM temp.{map} WHERE how='deleted'"), [])?;
            number(c, table, map)?;
        }

        // Folders: Stash's go into Alcova's where they are inside one, and into a new library otherwise.
        let roots: Vec<(i64, String)> = c.prepare("SELECT id,path FROM n.roots ORDER BY path")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let ours: Vec<(i64, String)> = c.prepare("SELECT id,path FROM main.roots")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut library = None;
        let mut target: BTreeMap<i64, (i64, String, bool)> = BTreeMap::new();
        for (id, p) in &roots {
            if skip.iter().any(|s| s == p) { continue; }
            let inside = ours.iter().filter(|(_, o)| Path::new(p).starts_with(o)).max_by_key(|(_, o)| o.len());
            if let Some((root, o)) = inside {
                let rest = Path::new(p).strip_prefix(o)?.to_string_lossy().replace('\\', "/");
                target.insert(*id, (*root, rest, false));
                continue;
            }
            if let Some((_, o)) = ours.iter().find(|(_, o)| Path::new(o).starts_with(p)) { bail!("{p} in Stash holds {o}, which is in a library here already. Choose a folder inside it, or leave it out."); }
            let lib = match library { Some(l) => l, None => {
                let name = saved.library.trim();
                ensure!(!name.is_empty(), "Name the library for Stash's folders");
                // A folder Stash has since the copy goes in the library made for Stash's folders then.
                if sync && let Some(l) = c.query_row("SELECT id FROM libraries WHERE name=?1", [name], |r| r.get::<_, i64>(0)).optional()? {
                    c.execute("INSERT INTO roots(library_id,path) VALUES(?1,?2)", params![l, p])?;
                    let root = c.last_insert_rowid();
                    added(c, run, "root", json!({"id": root}))?;
                    target.insert(*id, (root, String::new(), true));
                    library = Some(l);
                    continue;
                }
                crate::admin::free(c, name, 0)?;
                c.execute("INSERT INTO libraries(name) VALUES(?1)", [name])?;
                let l = c.last_insert_rowid();
                c.execute("INSERT OR IGNORE INTO library_people SELECT ?1,person_id FROM profiles WHERE id=?2", [l, who.profile])?;
                added(c, run, "library", json!({"id": l}))?;
                library = Some(l);
                l
            } };
            c.execute("INSERT INTO roots(library_id,path) VALUES(?1,?2)", params![lib, p])?;
            let root = c.last_insert_rowid();
            added(c, run, "root", json!({"id": root}))?;
            target.insert(*id, (root, String::new(), true));
        }
        {
            let staged: Vec<(i64, i64, String)> = c.prepare("SELECT id,root_id,path FROM n.folders")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
            let mut find = c.prepare("SELECT id FROM main.folders WHERE root_id=?1 AND path=?2")?;
            let mut make = c.prepare("INSERT INTO main.folders(root_id,path) VALUES(?1,?2)")?;
            let mut put = c.prepare("INSERT INTO temp.m_folder(old,new,made) VALUES(?1,?2,?3)")?;
            for (id, root, rel) in staged {
                let Some((to, prefix, fresh)) = target.get(&root) else { continue };
                let here = [prefix.as_str(), rel.as_str()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join("/");
                let have = if *fresh { None } else { find.query_row(params![to, here], |r| r.get::<_, i64>(0)).optional()? };
                let new = match have { Some(f) => f, None => { make.execute(params![to, here])?; c.last_insert_rowid() } };
                if have.is_none() && !fresh { added(c, run, "folder", json!({"id": new}))?; }
                put.execute(params![id, new, have.is_none()])?;
            }
        }
        c.execute("INSERT INTO temp.m_file(old,new) SELECT t.id,(SELECT x.id FROM main.files x WHERE x.folder_id=f.new AND x.name=t.name) FROM n.files t JOIN temp.m_folder f ON f.old=t.folder_id", [])?;
        c.execute("UPDATE temp.m_file SET made=1 WHERE new IS NULL", [])?;

        // Scenes: by the files here at the same place, then by oshash, length and size; else they are new.
        if one(c, "SELECT NOT EXISTS(SELECT 1 FROM main.scenes) AND NOT EXISTS(SELECT 1 FROM main.stash_links WHERE kind='scene')")? {
            // Nothing to find them among.
            let all: i64 = one(c, "SELECT count(*) FROM n.scenes")?;
            n.scenes.new = c.execute("INSERT INTO temp.m_scene(old,made,how) SELECT s.id,1,'new' FROM n.scenes s WHERE NOT EXISTS(SELECT 1 FROM n.scene_files x WHERE x.scene_id=s.id)
                OR EXISTS(SELECT 1 FROM n.scene_files x JOIN temp.m_file f ON f.old=x.file_id WHERE x.scene_id=s.id)", [])? as i64;
            n.scenes.skipped = all - n.scenes.new;
        } else {
            let staged = ids(c, "SELECT id FROM n.scenes ORDER BY id")?;
            let mut files = c.prepare("SELECT f.old IS NOT NULL,f.new,f.made FROM n.scene_files x LEFT JOIN temp.m_file f ON f.old=x.file_id WHERE x.scene_id=?1")?;
            let mut owner = c.prepare("SELECT scene_id FROM main.scene_files WHERE file_id=?1")?;
            let mut prints = c.prepare("SELECT DISTINCT x.scene_id FROM n.scene_files s JOIN n.files t ON t.id=s.file_id JOIN n.fingerprints p ON p.file_id=t.id AND p.type='oshash'
                JOIN main.fingerprints q ON q.type='oshash' AND q.value=p.value JOIN main.files f ON f.id=q.file_id AND f.size=t.size AND abs(coalesce(f.duration,0)-coalesce(t.duration,0))<=1
                JOIN main.scene_files x ON x.file_id=f.id WHERE s.scene_id=?1")?;
            let mut put = c.prepare("INSERT INTO temp.m_scene(old,new,made,how) VALUES(?1,?2,?3,?4)")?;
            let mut linked = c.prepare("SELECT (SELECT id FROM main.scenes WHERE id=l.item) FROM main.stash_links l WHERE l.stash=?1 AND l.kind='scene' AND l.stash_id=?2")?;
            for s in staged {
                match linked.query_row(params![stash, s.to_string()], |r| r.get::<_, Option<i64>>(0)).optional()? {
                    Some(Some(x)) => { put.execute(params![s, x, false, "link"])?; continue; }
                    Some(None) => continue,
                    None => {}
                }
                let all: Vec<(bool, Option<i64>, Option<bool>)> = files.query_map([s], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
                let placed: Vec<_> = all.iter().filter(|f| f.0).collect();
                if !all.is_empty() && placed.is_empty() { n.scenes.skipped += 1; continue; }
                let mut here = BTreeSet::new();
                for f in placed.iter().filter(|f| f.2 == Some(false)) { if let Some(x) = owner.query_row([f.1], |r| r.get::<_, i64>(0)).optional()? { here.insert(x); } }
                let how = if here.is_empty() {
                    let found: Vec<i64> = prints.query_map([s], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                    match found.as_slice() { [] => None, [x] => Some((*x, "print")), _ => { n.scenes.skipped += 1; continue; } }
                } else if here.len() == 1 { Some((*here.first().unwrap(), "path")) } else { n.scenes.skipped += 1; continue; };
                match how {
                    Some((x, how)) if a.index.can_see(who, x) => { put.execute(params![s, x, false, how])?; n.scenes.existing += 1; }
                    Some(_) => { n.scenes.skipped += 1; }
                    None => { put.execute(params![s, Option::<i64>::None, true, "new"])?; n.scenes.new += 1; }
                }
            }
        }
        number(c, "scenes", "m_scene")?;
        // A file comes along with a scene that is new or found at the same place; one found by its oshash is here already.
        c.execute("UPDATE temp.m_file SET made=0,new=NULL WHERE made AND NOT EXISTS(SELECT 1 FROM n.scene_files x JOIN temp.m_scene s ON s.old=x.scene_id AND s.how IN ('new','path') WHERE x.file_id=m_file.old)
            AND EXISTS(SELECT 1 FROM n.scene_files x WHERE x.file_id=m_file.old)", [])?;
        number(c, "files", "m_file")?;

        c.execute("INSERT OR IGNORE INTO main.pictures SELECT * FROM n.pictures", [])?;
        for (kind, table, map) in &KINDS[..3] {
            let refs: &[(&str, &str)] = if *kind == "studio" { &[("parent_id", "m_studio")] } else { &[] };
            let made = bring(c, table, map, refs, "m.made")?;
            let tally = match *kind { "tag" => &mut n.tags, "studio" => &mut n.studios, _ => &mut n.performers };
            tally.new = made as i64;
            tally.existing = one(c, &format!("SELECT count(*) FROM temp.{map} WHERE NOT made AND how IS NULL"))?;
        }
        bring(c, "files", "m_file", &[("folder_id", "m_folder")], "m.made")?;
        c.execute("INSERT INTO main.fingerprints SELECT m.new,p.type,p.value FROM n.fingerprints p JOIN temp.m_file m ON m.old=p.file_id WHERE m.made", [])?;
        c.execute(&format!("INSERT INTO stash_added SELECT {run},'file',json_object('id',m.new) FROM temp.m_file m JOIN main.files f ON f.id=m.new JOIN main.folders d ON d.id=f.folder_id
            WHERE m.made AND d.root_id NOT IN (SELECT json_extract(key,'$.id') FROM stash_added WHERE run_id={run} AND what='root')"), [])?;
        bring(c, "scenes", "m_scene", &[("studio_id", "m_studio"), ("file_id", "m_file")], "m.made")?;
        c.execute("INSERT OR IGNORE INTO main.scene_files SELECT f.new,s.new FROM n.scene_files x JOIN temp.m_file f ON f.old=x.file_id JOIN temp.m_scene s ON s.old=x.scene_id WHERE f.new IS NOT NULL AND s.how IN ('new','path')", [])?;
        for (t, a2, b2, ma, mb) in [("scene_tags", "scene_id", "tag_id", "m_scene", "m_tag"), ("scene_performers", "scene_id", "performer_id", "m_scene", "m_performer"), ("performer_tags", "performer_id", "tag_id", "m_performer", "m_tag"), ("tag_parents", "child_id", "parent_id", "m_tag", "m_tag")] {
            c.execute(&format!("INSERT OR IGNORE INTO main.{t}({a2},{b2}) SELECT x.new,y.new FROM n.{t} t JOIN temp.{ma} x ON x.old=t.{a2} JOIN temp.{mb} y ON y.old=t.{b2} WHERE x.made"), [])?;
        }
        // Moments: those of new scenes, and on scenes here those that aren't here at the same second with the same tag.
        c.execute("INSERT INTO temp.m_moment(old,new,how) SELECT t.id,x.id,iif(x.id IS NULL,'deleted','link') FROM n.markers t JOIN main.stash_links l ON l.stash=?1 AND l.kind='moment' AND l.stash_id=CAST(t.id AS TEXT) LEFT JOIN main.markers x ON x.id=l.item", [stash])?;
        c.execute("INSERT INTO temp.m_moment(old,new) SELECT t.id,(SELECT x.id FROM main.markers x WHERE x.scene_id=s.new AND abs(x.seconds-t.seconds)<0.05 AND x.tag_id IS (SELECT new FROM temp.m_tag WHERE old=t.tag_id) LIMIT 1)
            FROM n.markers t JOIN temp.m_scene s ON s.old=t.scene_id WHERE t.id NOT IN (SELECT old FROM temp.m_moment)", [])?;
        c.execute("DELETE FROM temp.m_moment WHERE how='deleted'", [])?;
        c.execute("UPDATE temp.m_moment SET made=1 WHERE new IS NULL", [])?;
        number(c, "markers", "m_moment")?;
        n.moments = Tally { new: bring(c, "markers", "m_moment", &[("scene_id", "m_scene"), ("tag_id", "m_tag")], "m.made")? as i64, existing: one(c, "SELECT count(*) FROM temp.m_moment WHERE NOT made AND how IS NULL")?, skipped: one(c, "SELECT count(*) FROM n.markers WHERE id NOT IN (SELECT old FROM temp.m_moment)")? };
        c.execute("INSERT OR IGNORE INTO main.marker_tags SELECT x.new,y.new FROM n.marker_tags t JOIN temp.m_moment x ON x.old=t.marker_id JOIN temp.m_tag y ON y.old=t.tag_id WHERE x.made", [])?;

        // Things only brought for new items; those here already are filled in below, where that can be undone.
        for (kind, _, map) in &KINDS {
            for (table, cols) in [("aliases", "alias"), ("links", "position,url"), ("external_ids", "service,id,updated_at"), ("custom_fields", "field,value"), ("sources", "field,source,at")] {
                let pick = cols.split(',').map(|x| format!("t.{x}")).collect::<Vec<_>>().join(",");
                c.execute(&format!("INSERT OR IGNORE INTO main.{table}(kind,item,{cols}) SELECT t.kind,m.new,{pick} FROM n.{table} t JOIN temp.{map} m ON m.old=t.item WHERE t.kind='{kind}' AND m.made{}", if table == "custom_fields" { WANTED } else { "" }), [])?;
            }
            // The person's own: ratings and favourites of things here already only where they had none.
            for (table, cols) in [("ratings", "rating"), ("favorites", "")] {
                let more = if cols.is_empty() { String::new() } else { format!(",t.{cols}") };
                let more_cols = if cols.is_empty() { String::new() } else { format!(",{cols}") };
                // What is linked already is compared field by field below.
                c.execute(&format!("INSERT INTO stash_added SELECT {run},'{table}',json_object('kind','{kind}','item',m.new) FROM n.{table} t JOIN temp.{map} m ON m.old=t.item WHERE t.kind='{kind}' AND NOT m.made AND m.how IS NOT 'link'
                    AND NOT EXISTS(SELECT 1 FROM main.{table} x WHERE x.profile_id=?1 AND x.kind='{kind}' AND x.item=m.new)"), [who.profile])?;
                c.execute(&format!("INSERT OR IGNORE INTO main.{table}(profile_id,kind,item{more_cols}) SELECT ?1,t.kind,m.new{more} FROM n.{table} t JOIN temp.{map} m ON m.old=t.item WHERE t.kind='{kind}' AND m.how IS NOT 'link'"), [who.profile])?;
            }
            c.execute(&format!("INSERT INTO stash_added SELECT {run},'custom_fields',json_object('kind','{kind}','item',m.new,'field',t.field) FROM n.custom_fields t JOIN temp.{map} m ON m.old=t.item WHERE t.kind='{kind}' AND NOT m.made AND m.how IS NOT 'link'
                AND NOT EXISTS(SELECT 1 FROM main.custom_fields x WHERE x.kind='{kind}' AND x.item=m.new AND x.field=t.field){WANTED}"), [])?;
            c.execute(&format!("INSERT OR IGNORE INTO main.custom_fields SELECT t.kind,m.new,t.field,t.value FROM n.custom_fields t JOIN temp.{map} m ON m.old=t.item WHERE t.kind='{kind}' AND NOT m.made AND m.how IS NOT 'link'{WANTED}"), [])?;
        }
        // Plays and where someone stopped belong to the person who copies.
        // Plays and Os are events: a sync adds those that happened since the newest it saw, and never changes a count.
        let upto = match mode { Mode::Sync { upto, .. } => *upto, Mode::Copy => i64::MIN };
        let before: i64 = one(c, "SELECT coalesce(max(id),0) FROM main.history")?;
        c.execute("INSERT INTO main.history(profile_id,scene_id,what,at) SELECT ?1,s.new,h.what,h.at FROM n.history h JOIN temp.m_scene s ON s.old=h.scene_id
            WHERE (s.made OR NOT EXISTS(SELECT 1 FROM main.history x WHERE x.profile_id=?1 AND x.scene_id=s.new AND x.what=h.what AND x.at=h.at)) AND (s.how IS NOT 'link' OR h.at>?2) ORDER BY h.id", params![who.profile, upto])?;
        c.execute(&format!("INSERT INTO stash_added SELECT {run},'history',json_object('id',h.id) FROM main.history h JOIN temp.m_scene s ON s.new=h.scene_id AND NOT s.made WHERE h.id>?1"), [before])?;
        n.history = one(c, &format!("SELECT count(*) FROM main.history WHERE id>{before}"))?;
        synced.upto = one::<Option<i64>>(c, "SELECT max(at) FROM n.history")?.unwrap_or(0).max(upto);
        synced.plays = one(c, &format!("SELECT count(*) FROM main.history h JOIN temp.m_scene s ON s.new=h.scene_id AND s.how='link' WHERE h.id>{before}"))?;
        c.execute(&format!("INSERT INTO stash_added SELECT {run},'progress',json_object('scene',s.new) FROM n.progress p JOIN temp.m_scene s ON s.old=p.scene_id WHERE NOT s.made AND s.how IS NOT 'link' AND NOT EXISTS(SELECT 1 FROM main.progress x WHERE x.profile_id=?1 AND x.scene_id=s.new)"), [who.profile])?;
        c.execute("INSERT OR IGNORE INTO main.progress SELECT ?1,s.new,p.resume_at,p.watched,p.updated_at FROM n.progress p JOIN temp.m_scene s ON s.old=p.scene_id WHERE s.how IS NOT 'link'", [who.profile])?;
        if !sync { n.filters = filters(c, run, who.profile)?; }

        // Things here already: what is empty is filled in, through the run, so undo puts back what was there.
        fill(&r, c)?;
        for (kind, _, map) in KINDS.iter().chain([("moment", "markers", "m_moment")].iter()) {
            c.execute(&format!("INSERT OR IGNORE INTO main.stash_links(stash,kind,stash_id,item,run_id,made) SELECT ?1,'{kind}',CAST(old AS TEXT),new,?2,made FROM temp.{map} WHERE new IS NOT NULL AND how IS NOT 'link'"), params![stash, run])?;
        }
        // Each field of what is linked: what both sides agree on now, or brought up to date, or left for someone's choice.
        // When Stash made each item, for links made before this was kept too.
        for (kind, table) in [("tag", "tags"), ("studio", "studios"), ("performer", "performers"), ("scene", "scenes"), ("moment", "markers")] {
            c.execute(&format!("UPDATE main.stash_links SET stash_created=(SELECT created_at FROM n.{table} WHERE id=CAST(stash_id AS INTEGER)) WHERE stash=?1 AND kind='{kind}' AND stash_created IS NULL"), [stash])?;
        }
        crate::stash_sync::agree(c, &r, a, who, stash, part, match mode { Mode::Sync { owner, .. } => *owner, Mode::Copy => who.profile }, &mut synced)?;
        if sync { crate::stash_sync::gone(c, run, stash, &mut synced)?; }
        let touched = ids(c, &format!("SELECT new FROM temp.m_scene WHERE how IS NOT 'link' AND NOT made UNION SELECT item FROM main.changes WHERE run_id={run} AND kind='scene'"))?;
        // New ones aren't in there yet, so they go in all at once.
        c.execute(&format!("{} JOIN temp.m_scene m ON m.new=s.id WHERE m.made", scenes::WORDS), [])?;
        for s in &touched { scenes::words_changed(c, *s)?; }
        check(c)?;
        if sync && synced.nothing(&n) { return Err(Unchanged.into()); }
        Ok((run, n, synced))
    })();
    for (_, _, map) in KINDS.iter().chain([("moment", "markers", "m_moment"), ("file", "files", "m_file"), ("folder", "folders", "m_folder")].iter()) {
        let _ = c.execute_batch(&format!("DROP TABLE IF EXISTS temp.{map}"));
    }
    done
}

/// Saved filters, for the person who copies. Their items have the numbers they have here, and a name they don't have yet.
fn filters(c: &Connection, run: i64, person: i64) -> Result<i64> {
    let all: Vec<(String, String, String)> = c.prepare("SELECT page,name,query FROM n.saved_filters ORDER BY id")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut n = 0;
    'next: for (page, name, query) in all {
        let mut q: Value = serde_json::from_str(&query)?;
        let mut ok = true;
        renumber(c, &page, &mut q, &mut ok)?;
        if !ok { continue 'next; }
        let mut k = 1;
        let free = loop {
            let t = if k == 1 { name.clone() } else { format!("{name} ({k})") };
            if !c.prepare_cached("SELECT 1 FROM main.saved_filters WHERE profile_id=?1 AND page=?2 AND name=?3")?.exists(params![person, page, t])? { break t; }
            k += 1;
        };
        c.execute("INSERT INTO main.saved_filters(profile_id,page,name,query) VALUES(?1,?2,?3,?4)", params![person, page, free, q.to_string()])?;
        added(c, run, "filter", json!({"id": c.last_insert_rowid()}))?;
        n += 1;
    }
    Ok(n)
}
fn renumber(c: &Connection, page: &str, q: &mut Value, ok: &mut bool) -> Result<()> {
    match q {
        Value::Object(o) => {
            let map = match (page, o.get("field").and_then(|f| f.as_str())) {
                (_, Some("tags" | "scene.tags")) | ("tags", Some("parents" | "children")) => Some("m_tag"),
                (_, Some("performers" | "scene.performers")) => Some("m_performer"),
                (_, Some("studio")) | ("studios", Some("parents")) => Some("m_studio"),
                _ => None,
            };
            if let (Some(map), Some(Value::Array(list))) = (map, o.get_mut("value")) {
                for v in list.iter_mut() {
                    let Some(old) = v.as_i64() else { continue };
                    match c.query_row(&format!("SELECT new FROM temp.{map} WHERE old=?1"), [old], |r| r.get::<_, Option<i64>>(0)).optional()?.flatten() { Some(x) => *v = json!(x), None => *ok = false }
                }
            }
            for v in o.values_mut() { renumber(c, page, v, ok)?; }
        }
        Value::Array(l) => for v in l { renumber(c, page, v, ok)?; },
        _ => {}
    }
    Ok(())
}

/// What is empty about things here already, from Stash.
fn fill(r: &Run, c: &Connection) -> Result<()> {
    let value = |sql: &str, id: i64| -> Result<Value> { lookup::one(c, sql, id) };
    let list = |sql: &str, id: i64| -> Result<Vec<Value>> {
        Ok(c.prepare_cached(sql)?.query_map([id], |r| Ok(match r.get_ref(0)? { rusqlite::types::ValueRef::Integer(i) => json!(i), _ => json!(r.get::<_, String>(0)?) }))?.collect::<rusqlite::Result<_>>()?)
    };
    let pairs = |map: &str| -> Result<Vec<(i64, i64)>> { Ok(c.prepare(&format!("SELECT old,new FROM temp.{map} WHERE NOT made AND how IS NOT 'link'"))?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?) };
    let fields = |kind: &str, item: i64, old: i64, names: &[&str], table: &str, refs: &[(&str, &str)]| -> Result<()> {
        for f in names {
            if !matches!(lookup::get(c, kind, item, f)?, Value::Null) && lookup::get(c, kind, item, f)?.as_str() != Some("") { continue; }
            let get = match refs.iter().find(|x| x.0 == *f) { Some((_, m)) => format!("SELECT (SELECT new FROM temp.{m} WHERE old=t.{f}) FROM n.{table} t WHERE t.id=?1"), None => format!("SELECT t.{f} FROM n.{table} t WHERE t.id=?1") };
            let v = value(&get, old)?;
            if !v.is_null() && v.as_str() != Some("") { r.set(kind, item, f, v)?; }
        }
        Ok(())
    };
    let common = |kind: &str, item: i64, old: i64| -> Result<()> {
        r.more(kind, item, "aliases", list(&format!("SELECT alias FROM n.aliases WHERE kind='{kind}' AND item=?1"), old)?)?;
        r.more(kind, item, "links", list(&format!("SELECT url FROM n.links WHERE kind='{kind}' AND item=?1 ORDER BY position"), old)?)?;
        r.more(kind, item, "services", list(&format!("SELECT service||' '||id FROM n.external_ids WHERE kind='{kind}' AND item=?1"), old)?)
    };
    for (old, new) in pairs("m_tag")? {
        fields("tag", new, old, &["details", "picture"], "tags", &[])?;
        common("tag", new, old)?;
        r.more("tag", new, "parents", list("SELECT m.new FROM n.tag_parents t JOIN temp.m_tag m ON m.old=t.parent_id WHERE t.child_id=?1", old)?)?;
    }
    for (old, new) in pairs("m_studio")? { common("studio", new, old)?; }
    for (old, new) in pairs("m_performer")? {
        fields("performer", new, old, &["gender", "birthdate", "death_date", "career_start", "career_end", "country", "ethnicity", "eye_color", "hair_color", "height_cm", "weight_kg", "measurements", "breast_type", "tattoos", "piercings", "details", "picture"], "performers", &[])?;
        common("performer", new, old)?;
        r.more("performer", new, "tags", list("SELECT m.new FROM n.performer_tags t JOIN temp.m_tag m ON m.old=t.tag_id WHERE t.performer_id=?1", old)?)?;
    }
    for (old, new) in pairs("m_scene")? {
        fields("scene", new, old, &["title", "date", "production_date", "code", "director", "details", "studio_id", "cover"], "scenes", &[("studio_id", "m_studio")])?;
        common("scene", new, old)?;
        r.more("scene", new, "tags", list("SELECT m.new FROM n.scene_tags t JOIN temp.m_tag m ON m.old=t.tag_id WHERE t.scene_id=?1", old)?)?;
        r.more("scene", new, "performers", list("SELECT m.new FROM n.scene_performers t JOIN temp.m_performer m ON m.old=t.performer_id WHERE t.scene_id=?1", old)?)?;
    }
    Ok(())
}

/// Every new thing compared with what was checked against Stash. Anything different and nothing is kept.
fn check(c: &Connection) -> Result<()> {
    let mut wrong = vec![];
    for (table, map, refs) in [("tags", "m_tag", vec![]), ("studios", "m_studio", vec![("parent_id", "m_studio")]), ("performers", "m_performer", vec![]), ("files", "m_file", vec![("folder_id", "m_folder")]),
        ("scenes", "m_scene", vec![("studio_id", "m_studio"), ("file_id", "m_file")]), ("markers", "m_moment", vec![("scene_id", "m_scene"), ("tag_id", "m_tag")])] {
        let d = differs(c, table, map, &refs, "m.made")?;
        if d > 0 { wrong.push(format!("{d} {table}")); }
    }
    for (t, a, b, ma, mb) in [("scene_tags", "scene_id", "tag_id", "m_scene", "m_tag"), ("scene_performers", "scene_id", "performer_id", "m_scene", "m_performer"), ("marker_tags", "marker_id", "tag_id", "m_moment", "m_tag")] {
        let d: i64 = one(c, &format!("SELECT count(*) FROM (SELECT x.new,y.new FROM n.{t} t JOIN temp.{ma} x ON x.old=t.{a} JOIN temp.{mb} y ON y.old=t.{b} WHERE x.made EXCEPT SELECT {a},{b} FROM main.{t})"))?;
        if d > 0 { wrong.push(format!("{d} {t}")); }
    }
    let broken = c.prepare("PRAGMA main.foreign_key_check")?.query_map([], |_| Ok(()))?.count();
    if broken > 0 { wrong.push(format!("{broken} broken references")); }
    ensure!(wrong.is_empty(), "the copy came out different from Stash, so nothing was kept: {}", wrong.join(", "));
    Ok(())
}

// Undo ------------------------------------------------------------------------------------------

/// Takes away everything a copy or a sync brought, and puts back what it filled in or changed. A copy goes with the
/// syncs after it, newest first.
pub fn undo(a: &App, run: i64) -> Result<usize> {
    let (copy, stash): (bool, Option<String>) = a.db.read(|c| Ok((c.query_row("SELECT what=?2 FROM runs WHERE id=?1", params![run, WHAT], |r| r.get(0))?,
        c.query_row("SELECT stash FROM stash_links WHERE run_id=?1 UNION SELECT json_extract(value,'$.id') FROM server_settings WHERE name='stash' LIMIT 1", [run], |r| r.get(0)).optional()?)))?;
    if copy {
        let later = a.db.read(|c| ids(c, &format!("SELECT id FROM runs WHERE what='{SYNC}' AND undone_at IS NULL AND id>{run} ORDER BY id DESC")))?;
        for s in later { undo(a, s)?; }
        crate::stash_sync::stop(a)?;
    }
    type Row = (String, i64, String, String, Option<String>);
    let filled: Vec<Row> = a.db.read(|c| Ok(c.prepare("SELECT kind,item,field,before,before_source FROM changes WHERE run_id=?1 AND kind<>'scene'")?.query_map([run], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<_>>()?))?;
    lookup::undo(a, run, None, None, false)?;
    // What was put back came from where it came from before.
    a.db.write(|c| {
        for (kind, item, field, before, source) in &filled {
            if lookup::get(c, kind, *item, field).is_ok_and(|v| serde_json::from_str::<Value>(before).is_ok_and(|b| b == v)) { lookup::set_source(c, kind, *item, field, source.as_deref())?; }
        }
        Ok(())
    })?;
    let n = a.db.write(|c| {
        c.execute_batch("PRAGMA defer_foreign_keys=ON")?;
        let made = |kind: &str| ids(c, &format!("SELECT item FROM stash_links WHERE run_id={run} AND kind='{kind}' AND made"));
        let added: Vec<(String, Value)> = c.prepare("SELECT what,key FROM stash_added WHERE run_id=?1")?.query_map([run], |r| Ok((r.get::<_, String>(0)?, serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or_default())))?.collect::<rusqlite::Result<_>>()?;
        for m in made("moment")? { c.execute("DELETE FROM markers WHERE id=?1", [m])?; }
        let scenes = made("scene")?;
        for s in &scenes { forget(c, "scene", *s)?; c.execute("DELETE FROM scenes_fts WHERE rowid=?1", [s])?; c.execute("DELETE FROM scenes WHERE id=?1", [s])?; }
        for (what, k) in &added {
            let id = k["id"].as_i64();
            match what.as_str() {
                "history" => { c.execute("DELETE FROM history WHERE id=?1", [id])?; }
                "progress" => { c.execute("DELETE FROM progress WHERE scene_id=?1 AND profile_id=(SELECT profile_id FROM runs WHERE id=?2)", params![k["scene"].as_i64(), run])?; }
                "ratings" | "favorites" => { c.execute(&format!("DELETE FROM {what} WHERE kind=?1 AND item=?2 AND profile_id=(SELECT profile_id FROM runs WHERE id=?3)"), params![k["kind"].as_str(), k["item"].as_i64(), run])?; }
                "custom_fields" => { c.execute("DELETE FROM custom_fields WHERE kind=?1 AND item=?2 AND field=?3", params![k["kind"].as_str(), k["item"].as_i64(), k["field"].as_str()])?; }
                "filter" => { c.execute("DELETE FROM saved_filters WHERE id=?1", [id])?; }
                "file" => { c.execute("DELETE FROM files WHERE id=?1", [id])?; }
                _ => {}
            }
        }
        // A scan may have put more in a folder, or a library, since.
        for (_, k) in added.iter().filter(|x| x.0 == "folder") { c.execute("DELETE FROM folders WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM files WHERE folder_id=?1)", [k["id"].as_i64()])?; }
        for (_, k) in added.iter().filter(|x| x.0 == "root") { c.execute("DELETE FROM roots WHERE id=?1", [k["id"].as_i64()])?; }
        for (_, k) in added.iter().filter(|x| x.0 == "library") { c.execute("DELETE FROM libraries WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM roots WHERE library_id=?1)", [k["id"].as_i64()])?; }
        // Performers, studios and tags someone used since stay.
        for p in made("performer")? { if !c.prepare_cached("SELECT 1 FROM scene_performers WHERE performer_id=?1")?.exists([p])? { forget(c, "performer", p)?; c.execute("DELETE FROM performers WHERE id=?1", [p])?; } }
        for s in made("studio")? { if !c.prepare_cached("SELECT 1 FROM scenes WHERE studio_id=?1")?.exists([s])? { forget(c, "studio", s)?; c.execute("DELETE FROM studios WHERE id=?1", [s])?; } }
        for t in made("tag")? {
            if !c.prepare_cached("SELECT 1 FROM scene_tags WHERE tag_id=?1 UNION ALL SELECT 1 FROM markers WHERE tag_id=?1 UNION ALL SELECT 1 FROM marker_tags WHERE tag_id=?1 UNION ALL SELECT 1 FROM performer_tags WHERE tag_id=?1 UNION ALL SELECT 1 FROM tag_examples WHERE tag_id=?1")?.exists([t])? {
                forget(c, "tag", t)?; c.execute("DELETE FROM tags WHERE id=?1", [t])?;
            }
        }
        if let Some(stash) = &stash {
            crate::stash_sync::undo(c, stash, &added)?;
            if copy {
                for t in ["stash_agreed", "stash_choices", "stash_sends"] { c.execute(&format!("DELETE FROM {t} WHERE stash=?1"), [stash])?; }
                c.execute("DELETE FROM server_settings WHERE name IN ('stash_sync','stash_sync_upto','stash_send')", [])?;
                // Sending starts off again, with its own dry run, after the next copy.
                c.execute("UPDATE server_settings SET value=json_set(value,'$.send',json('{\"on\":false}')) WHERE name='stash'", [])?;
            }
            // What a sync brought that is gone again starts from nothing next time.
            for kind in ["scene", "performer", "studio", "tag", "moment"] {
                c.execute(&format!("DELETE FROM stash_agreed WHERE stash=?1 AND kind='{kind}' AND item IN (SELECT item FROM stash_links WHERE run_id=?2 AND kind='{kind}' AND made)"), params![stash, run])?;
            }
        }
        c.execute("DELETE FROM stash_links WHERE run_id=?1", [run])?;
        c.execute("DELETE FROM stash_added WHERE run_id=?1", [run])?;
        c.execute("UPDATE runs SET undone_at=?2 WHERE id=?1", [run, db::now()])?;
        Ok(scenes.len())
    })?;
    a.names_changed()?;
    a.work.changed();
    Ok(n)
}
/// What belongs to a thing in tables that serve every kind.
fn forget(c: &Connection, kind: &str, item: i64) -> Result<()> {
    for t in ["aliases", "links", "external_ids", "custom_fields", "sources", "ratings", "favorites", "matches"] {
        c.prepare_cached(&format!("DELETE FROM {t} WHERE kind=?1 AND item=?2"))?.execute(params![kind, item])?;
    }
    Ok(())
}

