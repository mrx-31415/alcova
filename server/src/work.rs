//! Work in the background: looking for files, reading new ones, and making pictures. Jobs are rows, so they survive a
//! restart. Each kind has its own threads, so a long one never keeps another kind waiting, and playing comes first.
use crate::db::{self, now};
use crate::media::{self, About, Made, Question, Wanted};
use crate::scan::{self, Mode};
use crate::{App, lookup, scenes};
use anyhow::{Context, Result, anyhow, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use utoipa::ToSchema;

/// What there is to do, and how many at once.
const KINDS: [(&str, usize); 13] = [("folders", 1), ("stash", 1), ("people", 1), ("scan", 1), ("read", 4), ("pictures", 1), ("lookup", 1), ("fill", 1), ("link", 1), ("categories", 1), ("find", 1), ("plugin", 1), (crate::learn::KIND, 1)];
pub const TRIES: i64 = 3;

// Settings -------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Check { /** Every five minutes */ Often, Hourly, Nightly, Never }
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Power { /** A quarter of the processor */ Low, Half, All }
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// How often to look for new files
    pub check: Check,
    /// ByName of files and folders to leave out, separated by commas. `*` stands for anything
    #[schema(example = "*.part, sample*")] pub skip: String,
    /// Files and folders whose whole path fits one of these regular expressions are left out too. A copy from Stash adds what Stash skips, and the path is then the one Stash knows
    #[schema(example = json!(["-sample\\.mp4$"]))] pub skip_patterns: Vec<String>,
    /// Make previews, which play under the mouse
    pub previews: bool,
    /// Seconds a clip of a moment lasts, from 2 to 300. A moment that ends sooner has a shorter one. For clips made from now on
    #[schema(minimum = 2, maximum = 300)] pub moment_seconds: u16,
    /// The clip of a moment with an end lasts until that end, however long it is
    pub whole_moments: bool,
    /// Make the pictures for the timeline
    pub sprites: bool,
    /// How much of the computer making pictures may use. Other programs go first either way
    pub power: Power,
    /// Make pictures only between 1 and 7 at night
    pub night_only: bool,
    /// Start nothing new
    pub paused: bool,
    /// What happens to the details of new files
    pub new_files: NewFiles,
    /// What the name of a file may lead to, when the file itself isn't known
    pub names: ByName,
    /// People of these genders are left out of scenes, and not filled in, also when they are in the library already
    pub leave_out: Vec<Gender>,
    /// Tags of a scene that aren't in the library yet are added when its details are filled in
    pub new_tags: bool,
    /// Load the icons of sites that scenes link to. The server asks each site once
    pub link_icons: bool,
    /// Files that can go may be moved to a trash folder. While it is off, no video file is ever touched
    pub trash: bool,
    /// Keep how long requests and pages take, for finding what is slow
    pub timings: bool,
}
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Gender { Female, Male, TransgenderFemale, TransgenderMale, Intersex, NonBinary }
impl Gender {
    /// As services and the database write it.
    pub fn word(self) -> &'static str {
        match self { Self::Female => "FEMALE", Self::Male => "MALE", Self::TransgenderFemale => "TRANSGENDER_FEMALE", Self::TransgenderMale => "TRANSGENDER_MALE", Self::Intersex => "INTERSEX", Self::NonBinary => "NON_BINARY" }
    }
}
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum NewFiles { /** Look them up, and fill in what is certain */ Auto, /** Look them up, and wait for someone to say yes */ Ask, /** Ask no service anything */ No }
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum ByName { /** A scene that fits the name and has the same length is certain */ Add, /** Only suggest */ Ask, /** Don't search by name */ No }
impl Default for Settings { fn default() -> Self { Self { check: Check::Often, skip: String::new(), skip_patterns: vec![], previews: true, moment_seconds: crate::media::MOMENT_SECONDS as u16, whole_moments: false, sprites: true, power: Power::All, night_only: false, paused: false, new_files: NewFiles::No, names: ByName::Add, leave_out: vec![], new_tags: false, link_icons: true, trash: false, timings: false } } }
impl Settings {
    /// What a type alone can't say, for the file and for Alcova's own pages.
    pub fn check(&self) -> Result<()> {
        ensure!(self.skip.len() < 2000, "that is too much to skip");
        ensure!(self.skip_patterns.iter().map(String::len).sum::<usize>() < 10_000, "that is too much to skip");
        for p in &self.skip_patterns { ensure!(scan::pattern(p).is_some(), "skip_patterns: {p} isn't a regular expression Alcova can use"); }
        ensure!((2..=300).contains(&self.moment_seconds), "moment_seconds has to be from 2 to 300");
        Ok(())
    }
    pub fn load(c: &Connection) -> Result<Self> {
        let known = serde_json::to_value(Self::default())?;
        let mut all = serde_json::Map::new();
        let mut q = c.prepare("SELECT name,value FROM server_settings")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? { let k: String = r.get(0)?; if known.get(&k).is_some() { all.insert(k, serde_json::from_str(&r.get::<_, String>(1)?)?); } }
        Ok(serde_json::from_value(all.into())?)
    }
}

// The queue ------------------------------------------------------------------------------------

pub struct NewJob { pub kind: &'static str, pub item: i64, pub options: Value, pub priority: i64, pub delay_s: i64 }
pub fn read(file: i64) -> NewJob { NewJob { kind: "read", item: file, options: json!({}), priority: 50, delay_s: 0 } }
pub fn pictures(scene: i64, priority: i64) -> NewJob { NewJob { kind: "pictures", item: scene, options: json!({}), priority, delay_s: 0 } }
/// Only the moment pictures made small for cards: quick, and never sets off heavier work.
fn moment_cards(scene: i64) -> NewJob { NewJob { kind: "pictures", item: scene, options: json!({"only": "cards"}), priority: 5, delay_s: 0 } }
/// Covers and photos made small ahead, all in one piece of work. It makes way for any other work on pictures.
fn covers() -> NewJob { NewJob { kind: "pictures", item: 0, options: json!({"only": "covers"}), priority: 2, delay_s: 0 } }
#[derive(Serialize, Deserialize)]
pub struct Scan { pub mode: Mode, #[serde(default)] pub path: Option<PathBuf>, #[serde(default)] pub force: bool }
pub fn scan(s: &Scan, delay_s: i64) -> Result<NewJob> { Ok(NewJob { kind: "scan", item: 0, options: serde_json::to_value(s)?, priority: if s.path.is_some() || s.force { 80 } else { 50 }, delay_s }) }

/// Adds work. If the same is waiting already, that one keeps its place or gets a better one.
pub fn add(c: &Connection, j: &NewJob) -> Result<i64> {
    let options = j.options.to_string();
    c.prepare_cached("DELETE FROM jobs WHERE kind=?1 AND item=?2 AND options=?3 AND state='failed'")?.execute(params![j.kind, j.item, options])?;
    Ok(c.prepare_cached("INSERT INTO jobs(kind,item,options,priority,run_after,created_at) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT (kind,item,options) WHERE state='waiting' DO UPDATE SET priority=max(priority,excluded.priority),run_after=min(run_after,excluded.run_after) RETURNING id")?
        .query_row(params![j.kind, j.item, options, j.priority, if j.delay_s > 0 { now() + j.delay_s } else { 0 }, now()], |r| r.get(0))?)
}

struct Job { id: i64, kind: &'static str, item: i64, options: Value, attempts: i64 }
/// Something that is being done right now.
#[derive(Clone)]
pub struct Now { pub kind: &'static str, /** A part of the kind's work only, such as `cards` */ pub only: Option<String>, pub item: i64, pub since: i64, pub done: Option<f64>, /** Files a scan has looked at */ pub files: Option<i64>, pub pictures: Option<PictureProgress>, /** Steps so far, for the log */ pub parts: Vec<crate::log::Part>,
    /** What a plugin says it is doing */ pub note: Option<String>, /** The last picture a plugin showed of it */ pub glimpse: Option<std::sync::Arc<Glimpse>>, /** What a plugin saw of a video so far */ pub tracks: Option<std::sync::Arc<crate::tracks::Said>>,
    /** The worker machine that does it */ pub machine: Option<String>, /** Someone stopped it: it ends at its next step, and that is no failure */ pub stop: bool, /** When a plugin's note began to say this */ pub noted: Option<Instant>, /** What came of it, for the log */ pub result: Option<String>, /** When it first said how far it was, and what: what came before, such as copying a video, says nothing about the rest */ pub began: Option<(Instant, f64)> }
impl Now {
    pub fn new(kind: &'static str, only: Option<String>, item: i64) -> Self { Now { kind, only, item, since: now(), done: None, files: None, pictures: None, parts: vec![], note: None, glimpse: None, tracks: None, machine: None, stop: false, noted: None, result: None, began: None } }
    /// How far it is, from 0 to 1.
    pub fn far(&mut self, done: f64) { if self.began.is_none() { self.began = Some((Instant::now(), done)); } self.done = Some(done); }
    /// What a plugin says it is doing. Each thing it says is a step for the log; one that only counts on is the same step.
    pub fn say(&mut self, note: &str) {
        let note: String = note.chars().filter(|c| !c.is_control()).take(120).collect();
        let same = |x: &str| x.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
        if self.note.as_deref().map(same) != Some(same(&note)) { self.end_step(); self.noted = Some(Instant::now()); }
        self.note = Some(note);
    }
    fn end_step(&mut self) {
        if let (Some(name), Some(t)) = (self.note.clone(), self.noted.take()) && self.parts.len() < 20 { self.parts.push(crate::log::Part { name, seconds: Some(t.elapsed().as_secs_f64()), note: None }); }
    }
    /// Seconds until it is done if it goes on like this, once that can be said.
pub fn left(&self) -> Option<i64> {
        let ((since, first), done) = (self.began?, self.done?);
        let (took, came) = (since.elapsed().as_secs_f64(), done - first);
        (took >= 3.0 && came >= 0.03 && done < 1.0).then(|| (took * (1.0 - done) / came).ceil() as i64)
    }
}
/// The part of a kind's work a job belongs to, counted and shown together. For a plugin's: its id and what it makes.
pub fn part_of(kind: &str, options: &Value) -> Option<String> {
    if kind == "plugin" {
        let task = if crate::visual_points::wanted(options) { crate::visual_points::TASK } else { crate::plugins::kind_of(options) };
        return Some(format!("{}:{task}", crate::plugins::kind_plugin(options)))
    }
    options["only"].as_str().map(String::from)
}
/// The same in SQL, for a row of `jobs`.
pub const PART: &str = "CASE kind WHEN 'plugin' THEN json_extract(options,'$.plugin')||':'||CASE WHEN json_extract(options,'$.points') THEN 'exact-moments' ELSE coalesce(json_extract(options,'$.kind'),'portrait-clip') END ELSE json_extract(options,'$.only') END";
/// The kind whose items this work is about: a plugin that looks at videos is about scenes, as making pictures is.
pub fn like<'a>(kind: &'a str, only: Option<&str>) -> &'a str { if kind == "plugin" && only.is_some_and(|o| [":moments", ":frame-embeddings", ":exact-moments", ":picture-answers"].iter().any(|t| o.ends_with(t))) { "pictures" } else { kind } }
/// A small WebP, kept in memory only while its job runs. `n` counts them, so a page knows a new one came.
pub struct Glimpse { pub webp: Vec<u8>, pub n: u64 }
#[derive(Clone, serde::Serialize, utoipa::ToSchema)]
pub struct PictureProgress { pub moments_made: usize, pub moments_total: usize }
#[derive(Clone, Debug)]
pub enum Event { Library(u64), Work }

pub struct Work { held: AtomicBool, /** Where the last looks found the videos */ pub trees: crate::tree::Trees, wake: (Mutex<u64>, Condvar), /** Where what outlives a job runs, once the server does */ pub on: std::sync::OnceLock<tokio::runtime::Handle>, /** Covers that couldn't be made small, not to be tried again until the server starts anew */ skipped: Mutex<HashSet<String>>, pub now: Mutex<HashMap<i64, Now>>, /** How far a plugin's training was when its last turn ended, from 0 to 1 */ pub trained: Mutex<HashMap<String, f64>>, /** Running jobs someone stopped. Apart from `now`: a job runs a moment before it is there */ pub stops: Mutex<std::collections::HashSet<i64>>, /** How many of each kind ended since there was none of it to do, for progress */ pub batches: Mutex<HashMap<(String, Option<String>), i64>>, pub settings: Mutex<Settings>, /** The guided setup hasn't asked yet which pictures to make */ pub choosing: AtomicBool, /** Nor what to do with details for new files */ pub asks_nobody: AtomicBool, pub events: broadcast::Sender<Event> }
impl Work {
    pub fn new(db: &db::Db) -> Result<Self> {
        // Whatever was being done when the server stopped starts again. If it stopped because of that, not forever.
        db.write(|c| Ok(c.execute_batch(&format!("UPDATE jobs SET state='failed',error='The server stopped each time it did this' WHERE state='running' AND attempts>={TRIES};
            INSERT OR IGNORE INTO unreadable SELECT f.id,'other',j.error,unixepoch() FROM jobs j JOIN files f ON f.id=j.item WHERE j.kind='read' AND j.state='failed';
            DELETE FROM jobs WHERE state='running' AND EXISTS(SELECT 1 FROM jobs w WHERE w.state='waiting' AND w.kind=jobs.kind AND w.item=jobs.item AND w.options=jobs.options); UPDATE jobs SET state='waiting' WHERE state='running'; DELETE FROM job_leases"))?))?;
        Ok(Self { held: Default::default(), trees: Default::default(), wake: Default::default(), on: Default::default(), skipped: Default::default(), now: Default::default(), trained: Default::default(), stops: Default::default(), batches: Default::default(), settings: Mutex::new(db.read(Settings::load)?), choosing: AtomicBool::new(db.read(crate::guide::holds)?), asks_nobody: AtomicBool::new(db.read(crate::guide::asks_nobody)?), events: broadcast::channel(64).0 })
    }
    /// Call it after adding work.
    pub fn changed(&self) { *self.wake.0.lock().unwrap() += 1; self.wake.1.notify_all(); let _ = self.events.send(Event::Work); }
    /// Waits for new work. `seen` is what `turn` was before looking, so nothing that came meanwhile is slept through.
    fn wait(&self, seen: u64, most: Duration) { let t = self.wake.0.lock().unwrap(); let _t = self.wake.1.wait_timeout_while(t, most, |t| *t == seen).unwrap(); }
    fn turn(&self) -> u64 { *self.wake.0.lock().unwrap() }
    /// As they are now: everything waits while speed is tested, which changes no setting.
    pub fn settings(&self) -> Settings { let mut s = self.settings.lock().unwrap().clone(); s.paused |= self.held.load(Relaxed); s }
    pub fn hold(&self, on: bool) { self.held.store(on, Relaxed); self.changed(); }
}

pub fn playing(a: &App) -> bool { a.plays.lock().unwrap().values().any(|p| p.at.elapsed() < Duration::from_secs(20)) }
/// The hour on the clock of this computer.
fn hour(c: &Connection) -> Result<i64> { Ok(c.query_row("SELECT CAST(strftime('%H','now','localtime') AS INT)", [], |r| r.get(0))?) }

/// A plugin's job that waits for one of its workers: it runs only there, or a worker asked for work in the last two
/// minutes and gets it first.
pub const FOR_WORKERS: &str = "kind='plugin' AND json_extract(jobs.options,'$.here') IS NULL AND EXISTS(SELECT 1 FROM plugins p WHERE p.id=json_extract(jobs.options,'$.plugin') AND (p.place='away' OR p.place='either' AND EXISTS(SELECT 1 FROM plugin_workers pw JOIN workers w ON w.id=pw.worker WHERE pw.plugin=p.id AND w.seen_at>unixepoch()-120)))";
/// A job that goes through a whole video for later, or looks at pictures for later, isn't begun while someone plays one, or waits for answers.
pub const FOR_LATER: &str = "(json_extract(jobs.options,'$.kind')='frame-embeddings' OR json_extract(jobs.options,'$.kind')='picture-answers' AND json_extract(jobs.options,'$.scenes') IS NOT NULL)";
/// With ?4: a job of a plugin that can't start on this server now.
const HELD: &str = "kind='plugin' AND json_extract(options,'$.plugin') IN (SELECT value FROM json_each(?4))";
/// Whether training on this server should make way: another plugin job could begin here, or all work is paused.
pub fn others_wait(a: &App) -> bool {
    let (busy, cant) = (playing(a) || a.vision.busy(), a.plugins.holds.on(None));
    a.work.settings().paused || a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT 1 FROM jobs WHERE state='waiting' AND kind='plugin' AND json_extract(options,'$.kind') IS NOT 'training' AND run_after<=?1 AND NOT ({FOR_WORKERS}) AND NOT (?2 AND {FOR_LATER}) AND NOT ({})", HELD.replace("?4", "?3")))?.exists(params![now(), busy, cant])?)).unwrap_or(false)
}
fn claim(a: &App, kind: &'static str) -> Result<Option<Job>> {
    let s = a.work.settings();
    if s.paused || kind == "pictures" && (!a.folders.can_make() || a.work.choosing.load(Relaxed)) || kind == "lookup" && a.work.asks_nobody.load(Relaxed) { return Ok(None); }
    let (busy, cant) = (playing(a) || a.vision.busy(), if kind == "plugin" { a.plugins.holds.on(None) } else { "[]".into() });
    // Asking first with a reader: mostly there is nothing to do, and that shouldn't wait for someone who writes.
    let some = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT 1 FROM jobs WHERE state='waiting' AND kind=?1 AND run_after<=?2 AND NOT ({FOR_WORKERS}) AND NOT (?3 AND kind='plugin' AND {FOR_LATER}) AND NOT ({HELD})"))?.exists(params![kind, now(), busy, cant])? && !(kind == "pictures" && s.night_only && !(1..7).contains(&hour(c)?))))?;
    if !some { return Ok(None); }
    a.db.write(|c| Ok(c.prepare_cached(&format!("UPDATE jobs SET state='running',attempts=attempts+1 WHERE id=(SELECT id FROM jobs WHERE state='waiting' AND kind=?1 AND run_after<=?2 AND NOT ({FOR_WORKERS}) AND NOT (?3 AND kind='plugin' AND {FOR_LATER}) AND NOT ({HELD}) ORDER BY priority DESC,id LIMIT 1) RETURNING id,item,options,attempts"))?
        .query_row(params![kind, now(), busy, cant], |r| Ok(Job { id: r.get(0)?, kind, item: r.get(1)?, options: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(), attempts: r.get(3)? })).optional()?))
}
/// Does one piece of work of this kind, if there is one.
pub(crate) fn once(a: &Arc<App>, kind: &'static str) -> Result<bool> {
    let Some(j) = claim(a, kind)? else { return Ok(false) };
    let only = part_of(kind, &j.options);
    a.work.now.lock().unwrap().insert(j.id, Now::new(kind, only.clone(), j.item));
    begins(a, kind, only.as_deref(), j.item, None);
    let took = Instant::now();
    let _ = a.work.events.send(Event::Work);
    // A mistake of ours in one job shouldn't end all work of that kind.
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match j.kind { "scan" => do_scan(a, &j), "stash" => crate::stash_copy::work(a, j.id, j.options.clone()), "folders" => crate::folders::work(a, j.id), "plugin" => crate::plugins::make(a, j.id, j.item, &j.options), crate::learn::KIND => crate::learn::work(a, j.id, j.item, j.options.clone()), "read" => do_read(a, &j), "lookup" => lookup::work(a), "fill" => lookup::fill(a, j.options.clone()), "link" => lookup::link(a, j.options.clone()), "find" => lookup::find(a, j.options.clone()), "people" => crate::people_find::find(a, j.options.clone()), "categories" => lookup::categories(a, j.options.clone()), _ => do_pictures(a, &j) })).unwrap_or_else(|_| Err(anyhow!("something went wrong inside Alcova")));
    close(a, &j, took.elapsed().as_secs_f64(), only, done)?;
    Ok(true)
}

/// A job a worker on another computer took, as the queue knows it.
pub struct Taken { pub id: i64, pub item: i64, pub options: Value, pub attempts: i64 }
/// Ends a plugin job a worker took, as if it had run here.
pub fn close_taken(a: &App, t: Taken, seconds: f64, done: Result<()>) -> Result<()> {
    let only = part_of("plugin", &t.options);
    close(a, &Job { id: t.id, kind: "plugin", item: t.item, options: t.options, attempts: t.attempts }, seconds, only, done)
}

/// The plugin's program couldn't start, which says nothing about the job: it waits again as if it was never taken, and the
/// plugin gets no more work there for a while.
fn put_back(a: &App, j: &Job, e: &crate::holds::CantStart) -> Result<()> {
    // First, so the job isn't taken again at once.
    a.plugins.holds.note(&crate::plugins::kind_plugin(&j.options), e);
    a.db.write(|c| {
        // Stopped meanwhile, or the same was asked for again: then it isn't needed.
        let stopped = a.work.stops.lock().unwrap().remove(&j.id);
        if stopped || c.execute("UPDATE OR IGNORE jobs SET state='waiting',attempts=max(attempts-1,0),error=NULL WHERE id=?1", [j.id])? == 0 { c.execute("DELETE FROM jobs WHERE id=?1", [j.id])?; }
        Ok(())
    })?;
    a.work.now.lock().unwrap().remove(&j.id);
    let _ = a.work.events.send(Event::Work);
    Ok(())
}

/// A turn of a training is over, and there is more to learn: it waits for the next, and how often it was taken says nothing.
fn next_turn(a: &App, j: &Job) -> Result<()> {
    let plugin = crate::plugins::kind_plugin(&j.options);
    if let Some(d) = a.work.now.lock().unwrap().remove(&j.id).and_then(|n| n.done) { a.work.trained.lock().unwrap().insert(plugin, d); }
    a.db.write(|c| {
        let stopped = a.work.stops.lock().unwrap().remove(&j.id);
        if stopped || c.execute("UPDATE OR IGNORE jobs SET state='waiting',attempts=0,error=NULL WHERE id=?1", [j.id])? == 0 { c.execute("DELETE FROM jobs WHERE id=?1", [j.id])?; }
        Ok(())
    })?;
    a.work.changed();
    Ok(())
}

fn close(a: &App, j: &Job, seconds: f64, only: Option<String>, done: Result<()>) -> Result<()> {
    if done.as_ref().is_err_and(|e| e.is::<crate::training::More>()) { return next_turn(a, j) }
    if j.kind == "plugin" && crate::plugins::kind_of(&j.options) == crate::training::KIND { a.work.trained.lock().unwrap().remove(&crate::plugins::kind_plugin(&j.options)); }
    if let Err(e) = &done && let Some(e) = e.downcast_ref() { return put_back(a, j, e) }
    let kind = j.kind;
    let mut n = a.work.now.lock().unwrap().remove(&j.id).unwrap_or_else(|| Now::new(kind, only.clone(), j.item));
    n.end_step();
    if n.result.is_none() && done.is_ok() && a.work.stops.lock().unwrap().contains(&j.id) { n.result = Some("Stopped".into()); }
    let what = tell(a, j, seconds, n, &done);
    let many = kind == "plugin" && crate::plugins::kind_of(&j.options) == crate::visual::KIND;
    let asked = kind == "plugin" && crate::plugins::kind_of(&j.options) == crate::vision::KIND;
    // Before the job goes, or whoever waits asks for it again at once.
    if asked { let stopped = a.work.stops.lock().unwrap().contains(&j.id); a.vision.ended(j.item, &j.options, done.is_err() || stopped); }
    let unread = match &done { Err(e) if kind == "read" && j.attempts >= TRIES => { let said = format!("{e:#}"); crate::unreadable::look(a, j.item, &said)?.map(|r| (r, said)) } _ => None };
    a.db.write(|c| {
        if let Some((reason, said)) = &unread { crate::unreadable::note(c, j.item, *reason, said)?; }
        // While nothing else is written: the next job may get this one's number.
        a.work.stops.lock().unwrap().remove(&j.id);
        match &done {
            Ok(()) => { c.prepare_cached("DELETE FROM jobs WHERE id=?1")?.execute([j.id])?; }
            // Disks and networks have bad moments, so it gets another chance, unless the same is asked for again already.
            Err(e) => {
                // A plugin's worker restarts by itself, and a clip it made wrong would be made wrong again.
                // Going through many videos takes days, in which a disk or a machine may be away for a moment.
                let again = j.kind != "scan" && (j.kind != "plugin" || many) && j.attempts < TRIES;
                tracing::warn!("{what} didn't work: {e:#}");
                let n = c.execute("UPDATE OR IGNORE jobs SET state=?2,error=?3,run_after=?4 WHERE id=?1", params![j.id, if again { "waiting" } else { "failed" }, format!("{e:#}"), now() + 30 * j.attempts])?;
                if n == 0 || j.kind == "scan" || asked { c.execute("DELETE FROM jobs WHERE id=?1", [j.id])?; }
            }
        }
        if many { crate::visual_many::ended(a, c, &crate::plugins::kind_plugin(&j.options), done.is_ok())?; }
        Ok(())
    })?;
    // Counted towards its batch, which ends when none of it is left.
    let left = a.db.read(|c| Ok(c.prepare_cached("SELECT EXISTS(SELECT 1 FROM jobs WHERE kind=?1 AND options=?2 AND state IN ('waiting','running'))")?.query_row(params![kind, j.options.to_string()], |r| r.get::<_, bool>(0))?))?;
    { let mut b = a.work.batches.lock().unwrap(); let k = (kind.to_string(), only); if left && k.1.as_deref() == Some("covers") { /* It made way, and is the same piece of work later */ } else if left { *b.entry(k).or_default() += 1; } else { b.remove(&k); } }
    let _ = a.work.events.send(Event::Work);
    // Its pictures have a fingerprint now, or never will.
    if j.kind == "pictures" { lookup::pictures_done(a, j.item)?; }
    Ok(())
}

/// How long it took, in the log and for the Work page.
fn tell(a: &App, j: &Job, seconds: f64, n: Now, done: &Result<()>) -> String {
    let Now { parts, only, machine, result, .. } = n;
    let file = a.db.read(|c| file_of(c, like(j.kind, only.as_deref()), j.item)).ok().flatten();
    let (name, library) = file.map_or((None, None), |(n, l)| (Some(n), Some(l)));
    let steps: Vec<String> = parts.iter().map(|p| match (p.seconds, &p.note) { (_, Some(n)) if j.kind == "pictures" && p.name == "moments" => format!("{n} moments ready"), (Some(s), _) if j.kind == "pictures" => format!("{} ready after {s:.1} s", p.name), (Some(s), _) => format!("{} {s:.1} s", p.name), (None, n) => format!("{} {}", p.name, n.as_deref().unwrap_or("skipped")) }).collect();
    let what = if j.kind == "plugin" { plugin_work(a, only.as_deref(), j.item, machine.as_deref()) } else if done.is_err() { format!("{} {}", j.kind, j.item) } else { match &name { Some(n) => format!("{} {n}", j.kind), None => j.kind.to_string() } };
    let together = if j.kind == "pictures" && parts.iter().any(|p| p.seconds.is_some()) { "made together: " } else { "" };
    if done.is_ok() { tracing::info!("{what}: {}{seconds:.1} s{}", result.as_ref().map_or(String::new(), |r| format!("{r}, ")), if steps.is_empty() { String::new() } else { format!(" ({together}{})", steps.join(", ")) }); }
    crate::log::done(crate::log::Done { id: j.id, library, item: j.item, only, kind: j.kind.into(), name, seconds, parts, ok: done.is_ok(), at: now(), machine, result, ..Default::default() });
    what
}
/// A plugin's job in words, for the log. Whom lists are made for isn't said.
fn plugin_work(a: &App, only: Option<&str>, item: i64, machine: Option<&str>) -> String {
    let (id, task) = only.and_then(|o| o.split_once(':')).unwrap_or_default();
    let name = a.db.read(|c| match task {
        crate::found::MOMENTS | crate::visual::KIND | crate::visual_points::TASK | crate::vision::KIND => Ok(file_of(c, "pictures", item)?.map(|f| f.0)),
        crate::plugins::PORTRAIT => Ok(c.prepare_cached("SELECT name FROM performers WHERE id=?1")?.query_row([item], |r| r.get(0)).optional()?),
        _ => Ok(None),
    }).ok().flatten();
    format!("{id} {task}{}{}", name.map_or(String::new(), |n: String| format!(" {n}")), machine.map_or(String::new(), |m| format!(" on {m}")))
}
/// A plugin's jobs can take minutes, so the log says when one starts too.
pub fn begins(a: &App, kind: &str, only: Option<&str>, item: i64, machine: Option<&str>) { if kind == "plugin" { tracing::info!("{} started", plugin_work(a, only, item, machine)); } }
/// The name and library of the file a job is about.
pub fn file_of(c: &Connection, kind: &str, item: i64) -> Result<Option<(String, i64)>> {
    let file = match kind { "read" => "?1", "pictures" => "(SELECT file_id FROM scenes WHERE id=?1)", _ => return Ok(None) };
    Ok(c.prepare_cached(&format!("SELECT f.name,r.library_id FROM files f JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE f.id={file}"))?.query_row([item], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
}
/// The scene a job is about, if it has one yet: its own title, if it was given one, and its cover.
pub fn scene_of(c: &Connection, kind: &str, item: i64) -> Result<Option<(Option<String>, Option<String>)>> {
    let scene = match kind { "pictures" => "s.id=?1", "read" => "s.file_id=?1", _ => return Ok(None) };
    Ok(c.prepare_cached(&format!("SELECT nullif(trim(s.title),''),s.cover FROM scenes s WHERE {scene}"))?.query_row([item], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
}
/// Notes a step of a job that is running, for the log.
pub fn step(a: &App, job: i64, name: &str, seconds: Option<f64>, note: Option<&str>) {
    let mut now = a.work.now.lock().unwrap();
    if let Some(n) = now.get_mut(&job) {
        n.parts.push(crate::log::Part { name: name.into(), seconds, note: note.map(Into::into) });
        if n.kind == "pictures" && seconds.is_some() { let _ = a.work.events.send(Event::Work); }
    }
}

/// Starts the threads. They end with the program.
pub fn start(a: &Arc<App>) {
    if let Ok(h) = tokio::runtime::Handle::try_current() { let _ = a.work.on.set(h); }
    if let Err(e) = lookup::sort_new_tags(a) { tracing::warn!("tag categories: {e:#}"); }
    for (kind, n) in KINDS {
        for i in 0..n {
            let a = a.clone();
            std::thread::spawn(move || loop {
                let turn = a.work.turn();
                // While someone is watching, one of each is enough.
                let busy = i > 0 && playing(&a);
                match if busy { Ok(false) } else { once(&a, kind) } {
                    Ok(true) => {}
                    Ok(false) => a.work.wait(turn, Duration::from_secs(5)),
                    Err(e) => { tracing::error!("{e:#}"); std::thread::sleep(Duration::from_secs(5)); }
                }
            });
        }
    }
    let a = a.clone();
    std::thread::spawn(move || for round in 0u64.. {
        if let Err(e) = look_for_files(&a) { tracing::error!("{e:#}"); }
        a.plugins.rest_after(crate::worker::REST);
        a.serving.rest_after(crate::worker::REST);
        if let Err(e) = crate::vision::tidy(&a, round % 120 == 0) { tracing::error!("vision: {e:#}"); }
        // Covers change in many ways too. At start this waits until Stash's files are known.
        if round % 120 == 119 && let Err(e) = make_covers(&a) { tracing::error!("covers: {e:#}"); }
        // Photos change in many ways, so plugins catch up now and then: a pass only queues what isn't current.
        if round % 10 == 0 { if let Err(e) = crate::plugins::passes(&a) { tracing::error!("plugins: {e:#}"); } }
        else if let Err(e) = crate::recommend::passes(&a) { tracing::error!("recommendations: {e:#}"); }
        if let Err(e) = crate::remote::lapsed(&a) { tracing::error!("workers: {e:#}"); }
        std::thread::sleep(Duration::from_secs(30));
    });
}
/// Adds the next scan when it's time. Once a day it looks at every file, as a quick scan doesn't see one rewritten in place.
fn look_for_files(a: &App) -> Result<()> {
    let check = a.work.settings().check;
    let due = a.db.read(|c| {
        let last = |sql: &str| -> Result<i64> { Ok(now() - c.query_row(&format!("SELECT coalesce(max(started_at),0) FROM scans WHERE {sql}"), [], |r| r.get::<_, i64>(0))?) };
        let (any, full) = (last("mode<>'path'")?, last("mode='full'")?);
        let roots: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM roots)", [], |r| r.get(0))?;
        let night = (1..6).contains(&hour(c)?);
        Ok(match check {
            _ if !roots => None,
            Check::Never => None,
            _ if night && full > 20 * 3600 || full > 7 * 86400 => Some(Mode::Full),
            Check::Often if any >= 300 => Some(Mode::Quick),
            Check::Hourly if any >= 3600 => Some(Mode::Quick),
            _ => None,
        })
    })?;
    if let Some(mode) = due { a.db.write(|c| add(c, &scan(&Scan { mode, path: None, force: false }, 0)?))?; a.work.changed(); }
    Ok(())
}

// Doing it -------------------------------------------------------------------------------------

fn do_scan(a: &Arc<App>, j: &Job) -> Result<()> {
    let s: Scan = serde_json::from_value(j.options.clone())?;
    let set = a.work.settings();
    // Stash's folders may be called something else here, and its patterns are about its own names.
    let named = if set.skip_patterns.is_empty() { vec![] } else { a.db.setting::<crate::stash_live::Saved>("stash")?.map(|s| s.map().into_iter().map(|(stash, here)| (here, stash)).collect()).unwrap_or_default() };
    let o = scan::Options { mode: s.mode, skip: scan::skips(&set.skip), patterns: scan::Patterns { all: set.skip_patterns.iter().filter_map(|p| scan::pattern(p)).collect(), named }, force: s.force, settle_s: if s.path.is_some() { 0 } else { 30 }, path: s.path };
    let (began, at) = (now(), Instant::now());
    // When the numbers were last brought up to date, and when clients were last told.
    let last = Mutex::new((Instant::now(), Instant::now()));
    let known: i64 = a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM folders", [], |r| r.get(0))?))?;
    let checked = std::sync::atomic::AtomicUsize::new(0);
    let found = scan::run_shown(&a.db, &o, &|n, files| {
        checked.fetch_max(files, std::sync::atomic::Ordering::Relaxed);
        let Ok(mut l) = last.try_lock() else { return };
        if l.0.elapsed() < Duration::from_millis(40) { return; }
        l.0 = Instant::now();
        if let Some(x) = a.work.now.lock().unwrap().get_mut(&j.id) { x.done = (known > 0).then(|| (n as f64 / known as f64).min(0.99)); x.files = Some(files as i64); }
        if l.1.elapsed() < Duration::from_millis(500) { return; }
        l.1 = Instant::now();
        let _ = a.work.events.send(Event::Work);
    }, Some(&a.work.trees));
    a.db.write(|c| {
        c.execute("INSERT INTO scans(mode,started_at,took_ms,found,error) VALUES(?1,?2,?3,?4,?5)", params![serde_json::to_value(o.mode)?.as_str(), began, at.elapsed().as_millis() as i64, serde_json::to_string(&found.as_ref().map(|f| f.0.clone()).unwrap_or_default())?, found.as_ref().err().map(|e| format!("{e:#}"))])?;
        c.execute("DELETE FROM scans WHERE id<=(SELECT max(id) FROM scans)-500 AND id NOT IN (SELECT max(id) FROM scans GROUP BY mode)", [])?;
        // Files that were still being written are looked at again soon.
        if found.as_ref().is_ok_and(|f| f.0.waiting > 0) { add(c, &scan(&Scan { mode: Mode::Quick, path: None, force: false }, 45)?)?; }
        Ok(())
    })?;
    let (f, changed) = found?;
    crate::unreadable::back(a)?;
    let files = checked.load(std::sync::atomic::Ordering::Relaxed);
    step(a, j.id, "files", None, Some(&format!("{files} checked, {} new, {} changed, {} moved, {} gone", f.added, f.changed, f.moved, f.missing)));
    if f.added + f.changed > 0 { a.work.changed(); }
    if !changed.is_empty() { a.library_changed(&changed)?; }
    Ok(())
}

/// Reads what is in a new or changed file, and makes a scene for it if it has none.
fn do_read(a: &Arc<App>, j: &Job) -> Result<()> {
    type Row = (String, i64, Option<i64>, i64);
    let Some((path, library, had, size)): Option<Row> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT {},r.library_id,(SELECT scene_id FROM scene_files WHERE file_id=f.id),f.size FROM files f JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE f.id=?1 AND f.missing_since IS NULL", scenes::PATH))?
        .query_row([j.item], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?))? else { return Ok(()) };
    let mut about: Option<About> = None;
    media::ask(&Question::About { path: path.into() }, Duration::from_secs(90), |x| { about = Some(x); Ok(()) })?;
    let x = about.context("the helper said nothing")?;
    let scene = a.db.write(|c| {
        // It may have been taken out of the library meanwhile.
        let n = c.execute("UPDATE files SET duration=?2,container=?3,video_codec=?4,audio_codec=?5,width=?6,height=?7,frame_rate=?8,bit_rate=?9 WHERE id=?1", params![j.item, x.duration, x.container, x.video, x.audio, x.width, x.height, x.frame_rate, x.bit_rate])?;
        if n == 0 { return Ok(None); }
        crate::unreadable::reads(c, j.item)?;
        c.execute("DELETE FROM fingerprints WHERE file_id=?1", [j.item])?;
        if let Some(h) = &x.oshash { c.execute("INSERT INTO fingerprints VALUES(?1,'oshash',?2)", params![j.item, h])?; }
        // The same file twice in one library is one scene. In another library it isn't, as other people may see that one.
        let twin: Option<i64> = match &x.oshash {
            Some(h) if had.is_none() => c.prepare_cached("SELECT sf.scene_id FROM fingerprints p JOIN files f ON f.id=p.file_id JOIN scene_files sf ON sf.file_id=f.id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE p.type='oshash' AND p.value=?1 AND f.size=?2 AND r.library_id=?3 AND f.id<>?4 LIMIT 1")?.query_row(params![h, size, library, j.item], |r| r.get(0)).optional()?,
            _ => None,
        };
        let scene = match had.or(twin) { Some(s) => s, None => { c.execute("INSERT INTO scenes(created_at,updated_at,file_id) VALUES(?1,?1,?2)", [now(), j.item])?; let s = c.last_insert_rowid(); lookup::found_new(c, s, a.work.settings().new_files)?; crate::found::new_scene(c, s)?; s } };
        if had.is_none() { c.execute("INSERT INTO scene_files VALUES(?1,?2)", [j.item, scene])?; scan::choose_file(c, scene)?; }
        // A cover made from what the file was before.
        else { c.execute("UPDATE scenes SET cover=NULL WHERE id=?1 AND EXISTS(SELECT 1 FROM sources WHERE kind='scene' AND item=?1 AND field='cover' AND source='file')", [scene])?; }
        scenes::words_changed(c, scene)?;
        add(c, &pictures(scene, 50))?;
        Ok(Some(scene))
    })?;
    if let Some(s) = scene { a.library_changed(&[s])?; a.work.changed(); }
    Ok(())
}

pub fn made_file(a: &App, what: &str, hash: &str, end: &str) -> PathBuf { a.folders.path(&format!("cache/{what}")).join(&hash[..2]).join(format!("{hash}.{end}")) }

/// What a scene still lacks: fingerprint, cover, timeline pictures and preview, whichever are wanted.
fn do_pictures(a: &Arc<App>, j: &Job) -> Result<()> {
    if j.options["only"] == "covers" { return do_covers(a, j); }
    type Row = (String, i64, Option<f64>, Option<String>, bool, bool);
    let Some((path, file, duration, hash, phash, cover)): Option<Row> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT {},f.id,f.duration,(SELECT value FROM fingerprints WHERE file_id=f.id AND type='oshash'),EXISTS(SELECT 1 FROM fingerprints WHERE file_id=f.id AND type='phash'),s.cover IS NOT NULL {} AND f.missing_since IS NULL", scenes::PATH, scenes::FILE))?
        .query_row([j.item], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).optional()?))? else { return Ok(()) };
    let hash = hash.filter(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit())).context("the file is too small to be a video")?;
    if j.options["only"] == "cards" { return card_sizes(a, j, &hash); }
    let only_clips = j.options["only"] == "clips";
    let _writing = a.folders.hold(crate::folders::Kind::Previews)?;
    let mut s = a.work.settings();
    let (phash, cover) = (phash || only_clips, cover || only_clips);
    let moments = a.db.read(|c| if only_clips { crate::moments::to_remake(a, c, j.item, &hash, duration, j.options["stash"] == json!(true)) } else { crate::moments::lacking(a, c, j.item, &hash) })?;
    if only_clips { if moments.is_empty() { return Ok(()); } (s.sprites, s.previews) = (false, false); }
    let place = |on: bool, has: Option<PathBuf>, what: &str, end: &str| -> Result<Option<PathBuf>> {
        if !on || has.is_some() { return Ok(None); }
        let p = made_file(a, what, &hash, end);
        std::fs::create_dir_all(p.parent().unwrap())?;
        Ok(Some(p))
    };
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let threads = match s.power { _ if playing(a) => cores / 4, Power::Low => cores / 4, Power::Half => cores / 2, Power::All => cores }.max(1);
    let new_cover = a.data.join("cache").join(format!("cover-{}.jpg", j.id));
    std::fs::create_dir_all(a.data.join("cache"))?;
    for f in moments.iter().flat_map(|m| [&m.picture, &m.clip]).flatten() { if let Some(d) = f.parent() { std::fs::create_dir_all(d)?; } }
    let w = Wanted { moments, path: path.into(), duration: duration.unwrap_or(0.0), threads, phash: !phash, sprites: place(s.sprites, scenes::sprite_file(a, &hash), "sprites", "jpg")?, preview: place(s.previews, scenes::preview_file(a, &hash), "previews", "mp4")?, cover: (!cover).then(|| new_cover.clone()) };
    // What isn't made says why, so the log shows where a preview came from.
    let had = |on: bool, own: Option<PathBuf>, name: &str| {
        let why = if !on { "is off" } else if own.as_ref().is_some_and(|p| a.generated().is_some_and(|g| p.starts_with(g))) { "from Stash" } else if own.is_some() { "made before" } else { return };
        step(a, j.id, name, None, Some(why));
    };
    if !only_clips {
        had(s.sprites, scenes::sprite_file(a, &hash), "timeline");
        had(s.previews, scenes::preview_file(a, &hash), "preview");
    }
    if cover && !only_clips { step(a, j.id, "cover", None, Some("has one")); }
    if !w.phash && w.sprites.is_none() && w.preview.is_none() && w.cover.is_none() && w.moments.is_empty() { return card_sizes(a, j, &hash); }
    let (wanted, mut made) = (w.moments.len(), 0);
    if let Some(n) = a.work.now.lock().unwrap().get_mut(&j.id) { n.pictures = Some(PictureProgress { moments_made: made, moments_total: wanted }); }
    let _ = a.work.events.send(Event::Work);
    // They are made together in one pass over the file, so each says when it was ready, not how long it alone took.
    let start = Instant::now();
    let took = || Some(start.elapsed().as_secs_f64());
    // Whole moments can be long, and there can be many.
    let clips: f64 = w.moments.iter().filter(|m| m.clip.is_some()).map(|m| m.seconds).sum();
    let result = media::ask(&Question::Pictures(w), Duration::from_secs(600) + Duration::from_secs_f64(clips), |m| match m {
        Made::Phash(v) => { a.db.write(|c| { c.execute("INSERT OR REPLACE INTO fingerprints SELECT ?1,'phash',?2 WHERE EXISTS(SELECT 1 FROM files WHERE id=?1)", params![file, v])?; Ok(()) })?; step(a, j.id, "fingerprint", took(), None); a.library_changed(&[]) }
        Made::Cover => { save_cover(a, j.item, &new_cover)?; step(a, j.id, "cover", took(), None); a.library_changed(&[j.item]) }
        Made::Sprites => { step(a, j.id, "timeline", took(), None); Ok(()) }
        Made::Preview => { step(a, j.id, "preview", took(), None); Ok(()) }
        Made::Moment(_) => {
            made += 1;
            if let Some(p) = a.work.now.lock().unwrap().get_mut(&j.id).and_then(|n| n.pictures.as_mut()) { p.moments_made = made; }
            let _ = a.work.events.send(Event::Work);
            Ok(())
        }
    });
    // One line for all of them: a scene can have dozens.
    if wanted > 0 { step(a, j.id, "moments", took(), Some(&format!("{made} of {wanted}"))); }
    let _ = std::fs::remove_file(&new_cover);
    result?;
    card_sizes(a, j, &hash)
}
/// Moment pictures made small for the cards, so Moments opens as quickly as Scenes.
fn card_sizes(a: &Arc<App>, j: &Job, hash: &str) -> Result<()> {
    let todo = a.db.read(|c| crate::moments::without_card_sizes(a, c, j.item, hash))?;
    if todo.is_empty() { return Ok(()); }
    let start = Instant::now();
    let mut made = 0;
    // Each one shows on the Work page as it is ready.
    let progress = |n: usize| { if let Some(x) = a.work.now.lock().unwrap().get_mut(&j.id) { x.pictures = Some(PictureProgress { moments_made: n, moments_total: todo.len() }); } let _ = a.work.events.send(Event::Work); };
    progress(0);
    for (i, p) in todo.iter().enumerate() { if crate::pictures::make_card_sizes(a, p)? { made += 1; } progress(i + 1); }
    step(a, j.id, "moment cards", Some(start.elapsed().as_secs_f64()), Some(&format!("{made} of {}", todo.len())));
    Ok(())
}
/// What `make_covers` asked for. The first look at a cover otherwise makes it small while someone waits.
fn do_covers(a: &Arc<App>, j: &Job) -> Result<()> {
    let todo = covers_to_make(a)?;
    let (all, start) = (todo.1, Instant::now());
    let todo = todo.0;
    let ready = all - todo.len();
    let (next, tried, made, over) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0), AtomicBool::new(false));
    // One that fails is one thing. Several in a row mean a disk is away, and that is no fault of theirs.
    let (failed, told) = (Mutex::new(vec![]), Mutex::new(None::<Instant>));
    let skip = |f: &mut Vec<(String, anyhow::Error)>| for (h, e) in f.drain(..) { tracing::warn!("making a cover small: {e:#}"); a.work.skipped.lock().unwrap().insert(h); };
    let tell = || {
        let mut t = told.lock().unwrap();
        if t.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) { return; }
        *t = Some(Instant::now());
        let n = ready + tried.load(Relaxed);
        if let Some(x) = a.work.now.lock().unwrap().get_mut(&j.id) { x.done = Some(n as f64 / all.max(1) as f64); }
        let _ = a.work.events.send(Event::Work);
        // Something else may want to be done first, or nothing may be done now. What is left is asked for again.
        if gives_way(a, j).unwrap_or(true) { over.store(true, Relaxed); }
    };
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let turn = |i: usize| {
        crate::system::thread_steps_back();
        while !over.load(Relaxed) {
            // One is enough while someone watches something.
            if i > 0 && playing(a) { std::thread::sleep(Duration::from_secs(1)); if next.load(Relaxed) >= todo.len() { return } continue }
            let Some(h) = todo.get(next.fetch_add(1, Relaxed)) else { return };
            match crate::pictures::make_cover_sizes(a, h) {
                Ok(yes) => {
                    if yes { made.fetch_add(1, Relaxed); } else { a.work.skipped.lock().unwrap().insert(h.clone()); }
                    skip(&mut failed.lock().unwrap());
                }
                Err(e) => { let mut f = failed.lock().unwrap(); f.push((h.clone(), e)); if f.len() >= 10 { over.store(true, Relaxed); } }
            }
            tried.fetch_add(1, Relaxed);
            tell();
        }
    };
    tell();
    let threads = if a.work.settings().power == Power::Low { cores / 4 } else { cores / 2 }.max(1);
    std::thread::scope(|s| { for i in 0..threads { let turn = &turn; s.spawn(move || turn(i)); } });
    step(a, j.id, "covers", Some(start.elapsed().as_secs_f64()), Some(&format!("{} made small", made.load(Relaxed))));
    let mut failed = failed.into_inner().unwrap();
    if failed.len() >= 10 && let Some((_, e)) = failed.pop() { return Err(e); }
    skip(&mut failed);
    if next.load(Relaxed) < todo.len() && !a.work.stops.lock().unwrap().contains(&j.id) { a.db.write(|c| add(c, &covers()).map(drop))?; }
    Ok(())
}
/// Those that lack a small one and could have it, and how many there are in all.
fn covers_to_make(a: &App) -> Result<(Vec<String>, usize)> {
    let (mut l, n) = crate::pictures::covers_without(a)?;
    let skipped = a.work.skipped.lock().unwrap().clone();
    // Those with a size were there already. A disk with thousands of them isn't asked about each.
    let known: HashSet<String> = a.db.read(|c| Ok(c.prepare("SELECT hash FROM pictures WHERE bytes>0")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    l.retain(|h| !skipped.contains(h) && (known.contains(h) || crate::pictures::original(a, h).is_some()));
    Ok((l, n))
}
/// Whether a long piece of work on pictures should stop for now.
fn gives_way(a: &App, j: &Job) -> Result<bool> {
    let s = a.work.settings();
    if s.paused || !a.folders.can_make() || a.work.choosing.load(Relaxed) || a.work.stops.lock().unwrap().contains(&j.id) { return Ok(true); }
    a.db.read(|c| Ok(s.night_only && !(1..7).contains(&hour(c)?) || c.prepare_cached("SELECT 1 FROM jobs WHERE state='waiting' AND kind='pictures' AND run_after<=?1 AND id<>?2")?.exists([now(), j.id])?))
}
/// Has covers and photos made small ahead, if any lack it.
pub fn make_covers(a: &App) -> Result<usize> {
    if !a.folders.can_make() || a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM jobs WHERE kind='pictures' AND item=0 AND state<>'failed'")?.exists([])?))? { return Ok(0); }
    let n = covers_to_make(a)?.0.len();
    if n > 0 { a.db.write(|c| add(c, &covers()).map(drop))?; a.work.changed(); }
    Ok(n)
}
fn save_cover(a: &App, scene: i64, from: &std::path::Path) -> Result<()> {
    let k = crate::pictures::Kept::new(a, &std::fs::read(from)?)?;
    a.db.write(|c| {
        k.note(c)?;
        // Someone may have chosen one while this was being made.
        if c.execute("UPDATE scenes SET cover=?2 WHERE id=?1 AND cover IS NULL", params![scene, k.hash])? > 0 { c.execute("INSERT OR REPLACE INTO sources VALUES('scene',?1,'cover','file',?2)", [scene, now()])?; }
        Ok(())
    })?;
    // Its first look shouldn't wait. Without a small one it is only slower.
    if let Err(e) = crate::pictures::make_cover_sizes(a, &k.hash) { tracing::warn!("making a cover small: {e:#}"); }
    Ok(())
}

/// Makes what is missing for scenes that were here before Alcova could, after everything newer.
pub fn make_missing(a: &App) -> Result<usize> { queue_lacking(a, false, None) }
/// At start, moment pictures get the sizes cards ask for, after everything else. Only that: what else is missing
/// waits until it is asked for, so starting never sets off heavier work.
pub fn make_moment_cards(a: &App) -> Result<usize> { queue_lacking(a, true, None) }
/// Queues what these new scenes lack, and nothing for those that have it all: what Stash made counts. How many get anything
/// but their moment pictures made small, which is quick work of its own.
pub fn make_for(a: &App, scenes: &HashSet<i64>) -> Result<usize> {
    if scenes.is_empty() { return Ok(0); }
    let made = queue_lacking(a, false, Some(scenes))?;
    // Looking which small ones there are asks the disk about every moment, and new scenes have none yet.
    let mut with: Vec<i64> = a.db.read(|c| Ok(c.prepare("SELECT DISTINCT scene_id FROM markers m WHERE NOT EXISTS(SELECT 1 FROM jobs j WHERE j.kind='pictures' AND j.item=m.scene_id) ORDER BY 1 DESC")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    with.retain(|i| scenes.contains(i));
    a.db.write(|c| with.iter().try_for_each(|i| add(c, &moment_cards(*i)).map(drop)))?;
    a.work.changed();
    Ok(made)
}
fn queue_lacking(a: &App, only_cards: bool, of: Option<&HashSet<i64>>) -> Result<usize> {
    // On a disk that is off everything would seem to be missing.
    if !a.folders.can_make() { return Ok(0); }
    let s = a.work.settings();
    let all: Vec<(i64, Option<String>, bool)> = a.db.read(|c| Ok(c.prepare("SELECT s.id,(SELECT value FROM fingerprints WHERE file_id=f.id AND type='oshash'),s.cover IS NOT NULL AND EXISTS(SELECT 1 FROM fingerprints WHERE file_id=f.id AND type='phash') FROM scenes s JOIN files f ON f.id=s.file_id WHERE f.missing_since IS NULL ORDER BY s.id DESC")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?))?;
    let mut lacks: Vec<i64> = all.into_iter().filter(|x| of.is_none_or(|o| o.contains(&x.0))).filter(|(i, h, rest)| h.as_ref().map_or(of.is_some(), |h| {
        let other = || !rest || s.previews && scenes::preview_file(a, h).is_none() || s.sprites && scenes::sprite_file(a, h).is_none()
            || a.db.read(|c| crate::moments::lacking(a, c, *i, h)).is_ok_and(|l| !l.is_empty());
        let cards = || a.db.read(|c| crate::moments::without_card_sizes(a, c, *i, h)).is_ok_and(|l| !l.is_empty());
        if only_cards { cards() } else { other() || of.is_none() && cards() }
    })).map(|x| x.0).collect();
    if lacks.is_empty() { return Ok(0); }
    // The newest first.
    lacks.sort_by(|a, b| b.cmp(a));
    a.db.write(|c| lacks.iter().try_for_each(|i| add(c, &if only_cards { moment_cards(*i) } else { pictures(*i, 10) }).map(drop)))?;
    a.work.changed();
    Ok(lacks.len())
}
/// Takes scenes out of the library when none of their files is there any more. The files themselves are never touched.
pub fn forget(a: &App, scenes: &[i64]) -> Result<usize> {
    if scenes.is_empty() { return Ok(0); }
    let list = serde_json::to_string(scenes)?;
    let n = a.db.write(|c| {
        c.execute("DELETE FROM files WHERE id IN (SELECT file_id FROM scene_files WHERE scene_id IN (SELECT value FROM json_each(?1)))", [&list])?;
        Ok(c.execute("DELETE FROM scenes WHERE id IN (SELECT value FROM json_each(?1))", [&list])?)
    })?;
    a.library_changed(scenes)?;
    Ok(n)
}
/// Settings that make no sense are refused before they are kept.
pub fn change_settings(a: &App, change: &serde_json::Map<String, Value>) -> Result<Settings> {
    let mut now = a.work.settings.lock().unwrap();
    let mut all = serde_json::to_value(&*now)?;
    for (k, v) in change { all[k] = v.clone(); }
    let new: Settings = serde_json::from_value(all)?;
    new.check()?;
    crate::config::keep(a, &new)?;
    *now = new.clone();
    drop(now);
    // Also when the setting stays as it was: the server can have been started with them on.
    if change.contains_key("timings") { a.timings.switch(a, new.timings); }
    a.work.changed();
    Ok(new)
}
/// Does all work of one kind that is waiting. For tests.
#[cfg(test)]
/// Does one piece of work of this kind.
#[cfg(test)]
pub fn one(a: &Arc<App>, kind: &str) -> bool { once(a, KINDS.iter().find(|k| k.0 == kind).unwrap().0).unwrap() }
#[cfg(test)]
pub fn finish_kind(a: &Arc<App>, kind: &str) { while once(a, KINDS.iter().find(|k| k.0 == kind).unwrap().0).unwrap() {} }
/// Does all work that is waiting, one after the other. For tests.
#[cfg(test)]
pub fn finish(a: &Arc<App>) { while KINDS.iter().any(|k| once(a, k.0).unwrap()) {} }
#[cfg(test)]
pub fn is_time(a: &App) { look_for_files(a).unwrap() }
