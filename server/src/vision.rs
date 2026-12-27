//! Asking a vision model about pictures of scenes: "is this in it?". One plugin holds the model and answers, here or on a
//! worker machine. Another, such as one people sort pictures with, asks through Alcova and knows neither the model nor
//! where it runs. See docs/v1/plugin-api.md.
//!
//! What someone asks last is all they want. It is kept in memory, and goes a minute after the last question about it, so
//! closing a page is enough to stop the work.
use crate::auth::Who;
use crate::media::Frame;
use crate::plugins::{self, Input, Prepared};
use crate::problem::Problem;
use crate::db::now;
use crate::{App, found, work};
use anyhow::{Context, Result, anyhow, bail, ensure};
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// What the plugin with the model adds, and what it reads.
pub const KIND: &str = "picture-answers";
pub const PICTURES: &str = "scene.pictures";
/// What a plugin that asks it reads.
pub const READ: &str = "vision.answers";
pub const ASK: &str = "vision.ask";

const SCENES: usize = 48;
const VIEWS: usize = 3;
const QUESTION: usize = 1000;
/// Someone looks at a page and waits.
const PRIORITY: i64 = 90;
/// How long a question stays wanted after it was last asked, and how long one that failed isn't tried again.
const WANTED: Duration = Duration::from_secs(60);
const FAILED: Duration = Duration::from_secs(600);
/// Large enough to see something small, and no more than models make of it anyway.
const LONG: u32 = 1024;
/// Pictures a job didn't come to use. One may wait until its model was fetched.
const LEFT_OVER: Duration = Duration::from_secs(3 * 3600);
const KEPT_DAYS: i64 = 180;

/// Without any progress for this long, work for later goes on again: the machine with the model may be off.
const STUCK: Duration = Duration::from_secs(120);

/// What one person wants by way of one plugin. One that stopped stays as an empty one for a minute, so an older question
/// that was still being answered can't bring it back.
struct Want { turn: u64, until: Instant, /** Scene and options of each job that isn't done */ jobs: HashSet<(i64, String)>, /** Since when nothing happened */ still: Instant }
#[derive(Default)]
pub struct Asking { turns: AtomicU64, wants: Mutex<HashMap<(String, i64), Want>>, failed: Mutex<HashMap<(i64, String), Instant>> }
impl Asking {
    /// Taken as a question comes in: the last one counts, not the one that is answered last.
    pub fn turn(&self) -> u64 { self.turns.fetch_add(1, Ordering::Relaxed) + 1 }
    /// Whether someone waits for answers, and they come. Work for later stays out of the way then.
    pub fn busy(&self) -> bool { self.wants.lock().unwrap().values().any(|w| w.until > Instant::now() && !w.jobs.is_empty() && w.still.elapsed() < STUCK) }
    fn wanted(&self) -> HashSet<(i64, String)> { self.wants.lock().unwrap().values().filter(|w| w.until > Instant::now()).flat_map(|w| w.jobs.iter().cloned()).collect() }
    /// Who waits for this: the plugin that asked and the person.
    fn who_wants(&self, job: &(i64, String)) -> Vec<(String, i64)> { self.wants.lock().unwrap().iter().filter(|(_, w)| w.until > Instant::now() && w.jobs.contains(job)).map(|(k, _)| k.clone()).collect() }
    fn moves(&self, job: &(i64, String)) { for w in self.wants.lock().unwrap().values_mut().filter(|w| w.jobs.contains(job)) { w.still = Instant::now(); } }
    fn has_failed(&self, job: &(i64, String)) -> bool { self.failed.lock().unwrap().get(job).is_some_and(|t| t.elapsed() < FAILED) }
    /// A job is over, so nobody waits for it: whoever asks again hears what became of it, or has it done again. What failed
    /// is remembered here and not in the queue, as nobody comes back to try one again by hand.
    pub fn ended(&self, item: i64, options: &Value, failed: bool) {
        let job = (item, options.to_string());
        if failed { self.failed.lock().unwrap().insert(job.clone(), Instant::now()); }
        for w in self.wants.lock().unwrap().values_mut() { if w.jobs.remove(&job) { w.still = Instant::now(); } }
    }
    #[cfg(test)]
    pub(crate) fn nothing_happened(&self) { for w in self.wants.lock().unwrap().values_mut() { w.still = Instant::now().checked_sub(STUCK).unwrap(); } }
    #[cfg(test)]
    pub(crate) fn a_minute_later(&self) { for w in self.wants.lock().unwrap().values_mut() { w.until = Instant::now(); } }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ask { #[serde(default)] question: String, scenes: Vec<About>, /** Also how sure it is, of every picture */ #[serde(default)] scores: bool }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct About { scene: i64, at: Vec<f64> }

fn micros(at: f64) -> i64 { (at * 1e6).round() as i64 }
fn hash(question: &str) -> String { Sha256::digest(question).iter().map(|b| format!("{b:02x}")).collect() }
/// The plugin with the model that is on, and its fingerprint: other settings are another model, or the same asked otherwise.
fn model(a: &App) -> Result<Option<(String, String)>> {
    let id: Option<String> = a.db.read(|c| Ok(c.prepare_cached("SELECT id FROM plugins WHERE state='on' AND EXISTS(SELECT 1 FROM json_each(granted,'$.adds') WHERE value=?1) ORDER BY id")?.query_row([KIND], |r| r.get(0)).optional()?))?;
    let Some(id) = id else { return Ok(None) };
    Ok(plugins::working(a, &id, KIND)?.map(|w| (id, w.1)))
}
/// What is known of these pictures together: a yes as soon as one is, and the rest once all were looked at. Then how sure
/// it was of each, where it said.
type Known = (&'static str, Option<usize>, Vec<Option<f64>>);
fn known(c: &Connection, plugin: &str, base: &str, question: &str, v: &found::Video, at: &[i64]) -> Result<Option<Known>> {
    let mut q = c.prepare_cached("SELECT says,score FROM picture_answers WHERE plugin=?1 AND base=?2 AND question=?3 AND file_id=?4 AND size=?5 AND mtime_ns=?6 AND at_us=?7")?;
    let mut said = vec![];
    for t in at { said.push(q.query_row(params![plugin, base, question, v.file, v.bytes() as i64, v.mtime_ns, t], |r| Ok((r.get::<_, String>(0)?, r.get(1)?))).optional()?); }
    let is = |w: &str| said.iter().position(|s| s.as_ref().is_some_and(|s| s.0 == w));
    let scores = said.iter().map(|s| s.as_ref().and_then(|s| s.1)).collect();
    Ok(if let Some(i) = is("yes") { Some(("yes", Some(i), scores)) } else if said.iter().any(Option::is_none) { None } else if is("unsure").is_some() { Some(("unsure", None, scores)) } else { Some(("no", None, scores)) })
}

/// Answers at once with what is known, and has the rest looked at. Nothing asked is how to stop.
pub fn asked(a: &App, who: &Who, by: &str, turn: u64, input: Value) -> Result<Value> {
    let q: Ask = serde_json::from_value(input).map_err(|e| Problem::field("input", e.to_string()))?;
    let me = (by.to_string(), who.id);
    if q.scenes.is_empty() {
        want(a, me, turn, HashSet::new())?;
        return Ok(json!({"scenes": [], "left": 0, "moving": true}))
    }
    let question = q.question.trim();
    if question.is_empty() || question.chars().count() > QUESTION || question.chars().any(|c| c.is_control() && c != '\n') { return Err(Problem::field("question", format!("1 to {QUESTION} characters")).into()) }
    let mut had = HashSet::new();
    if q.scenes.len() > SCENES || q.scenes.iter().any(|s| !had.insert(s.scene) || !(1..=VIEWS).contains(&s.at.len()) || s.at.iter().any(|t| !(0.0..1e6).contains(t))) {
        return Err(Problem::field("scenes", format!("At most {SCENES} different scenes, each with 1 to {VIEWS} times from 0 on")).into())
    }
    let Some((plugin, base)) = model(a)? else { return Err(Problem::new(StatusCode::CONFLICT, "no_model", "No plugin with a vision model is on").into()) };
    let hashed = hash(question);
    let (mut jobs, mut all) = (HashSet::new(), vec![]);
    a.db.read(|c| {
        for s in &q.scenes {
            // One this person can't see is like one without a video.
            let video = if a.index.can_see(&who.viewer, s.scene) { found::video(c, s.scene)? } else { None };
            let Some(v) = video.filter(|v| s.at.iter().all(|t| *t <= v.length)) else { all.push(json!({"scene": s.scene, "state": "failed"})); continue };
            let at: Vec<i64> = s.at.iter().map(|t| micros(*t)).collect();
            all.push(match known(c, &plugin, &base, &hashed, &v, &at)? {
                Some((state, i, scores)) => {
                    let mut one = json!({"scene": s.scene, "state": state});
                    // As it was asked, to the last digit: whoever asked compares.
                    if let Some(i) = i { one["at"] = json!(s.at[i]); }
                    if q.scores { one["scores"] = json!(scores); }
                    one
                }
                None => {
                    let mut options = json!({"plugin": plugin, "kind": KIND, "base": base, "video": v.id, "question": question, "at": at});
                    if q.scores { options["scores"] = json!(true); }
                    let job = (s.scene, options.to_string());
                    let failed = a.vision.has_failed(&job);
                    if !failed { jobs.insert(job); }
                    json!({"scene": s.scene, "state": if failed { "failed" } else { "waiting" }})
                }
            });
        }
        Ok(())
    })?;
    let left = jobs.len();
    let moving = want(a, me, turn, jobs)?;
    Ok(json!({"scenes": all, "left": left, "moving": moving}))
}
/// Keeps what someone wants now, unless they asked something else since. Whether anything happened to it lately.
fn want(a: &App, me: (String, i64), turn: u64, jobs: HashSet<(i64, String)>) -> Result<bool> {
    let still = {
        let mut wants = a.vision.wants.lock().unwrap();
        let before = wants.get(&me).filter(|w| w.until > Instant::now());
        if before.is_some_and(|w| w.turn > turn) { return Ok(true) }
        // Asking the same again is no progress, and neither is asking for less.
        let still = before.filter(|w| !w.jobs.is_empty() && jobs.is_subset(&w.jobs)).map_or_else(Instant::now, |w| w.still);
        wants.insert(me, Want { turn, until: Instant::now() + WANTED, jobs, still });
        still
    };
    settle(a)?;
    Ok(still.elapsed() < STUCK)
}

/// Makes the queue what is wanted now. A job that runs goes on: it takes seconds, and its answer is kept.
fn settle(a: &App) -> Result<()> {
    // Given up after a few tries, as its machine went away each time.
    let gone: Vec<(i64, i64, String)> = a.db.read(|c| Ok(c.prepare_cached("SELECT id,item,options FROM jobs WHERE kind='plugin' AND state='failed' AND json_extract(options,'$.kind')=?1")?.query_map([KIND], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?))?;
    for (id, item, options) in gone {
        a.vision.ended(item, &serde_json::from_str(&options)?, true);
        a.db.write(|c| Ok(c.execute("DELETE FROM jobs WHERE id=?1 AND state='failed'", [id])?))?;
    }
    let rows = |c: &Connection| -> Result<Vec<(i64, i64, String, bool)>> {
        Ok(c.prepare_cached("SELECT id,item,options,state='waiting' FROM jobs WHERE kind='plugin' AND state IN ('waiting','running') AND json_extract(options,'$.kind')=?1")?
            .query_map([KIND], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?)
    };
    let differs = |there: &[(i64, i64, String, bool)], wanted: &HashSet<(i64, String)>| {
        let has: HashSet<(i64, &str)> = there.iter().map(|r| (r.1, r.2.as_str())).collect();
        let mut add: Vec<(i64, String)> = wanted.iter().filter(|w| !has.contains(&(w.0, w.1.as_str()))).cloned().collect();
        add.sort_unstable();
        (there.iter().filter(|r| r.3 && !wanted.contains(&(r.1, r.2.clone()))).map(|r| r.0).collect::<Vec<_>>(), add)
    };
    // Asked every two seconds, and mostly nothing changed: only a change waits for its turn to write.
    let (drop, add) = differs(&a.db.read(rows)?, &a.vision.wanted());
    if drop.is_empty() && add.is_empty() { return Ok(()) }
    a.db.write(|c| {
        let (drop, add) = differs(&rows(c)?, &a.vision.wanted());
        for id in drop { c.prepare_cached("DELETE FROM jobs WHERE id=?1 AND state='waiting'")?.execute([id])?; }
        for (item, options) in add { work::add(c, &work::NewJob { kind: "plugin", item, options: serde_json::from_str(&options)?, priority: PRIORITY, delay_s: 0 })?; }
        Ok(())
    })?;
    a.work.changed();
    Ok(())
}

fn pictures(a: &App, plugin: &str) -> PathBuf { plugins::folder(a, plugin).join("work").join("pictures") }
/// The pictures at these times, each as a file named after what is in it. In a helper of its own, so people who look
/// through videos don't wait for this one.
fn cut(v: &found::Video, at: &[i64]) -> Result<Vec<(i64, Vec<u8>)>> {
    std::thread::scope(|s| s.spawn(|| {
        tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(async {
            let (frames, path) = (crate::frames::Frames::default(), v.path().to_str().context("Its name can't be read")?);
            let mut all = vec![];
            for t in at { if let Some(jpeg) = frames.get(path, &Frame { at: *t as f64 / 1e6, exact: true, width: LONG, ..Frame::default() }).await? { all.push((*t, jpeg)); } }
            Ok(all)
        })
    }).join().map_err(|_| anyhow!("Its pictures couldn't be made"))?)
}

pub fn job(a: &App, scene: i64, options: &Value) -> Result<Option<Prepared>> {
    let id = plugins::kind_plugin(options);
    let job = (scene, options.to_string());
    // Nobody waits for it any more, it was asked before a restart, or it failed just now.
    let by = a.vision.who_wants(&job);
    if by.is_empty() || a.vision.has_failed(&job) { return Ok(None) }
    // Someone who waits has to see the scene still: that can have changed since they asked.
    if !by.into_iter().map(|(plugin, person)| Ok(plugins::may_read(a, &plugin, READ)? && a.db.read(|c| crate::auth::person(c, person, crate::auth::Scope::Read, None))?.is_some_and(|w| a.index.can_see(&w.viewer, scene)))).collect::<Result<Vec<bool>>>()?.contains(&true) { return Ok(None) }
    let Some((m, base, settings)) = plugins::working(a, &id, KIND)? else { return Ok(None) };
    if options["base"] != base.as_str() { return Ok(None) }
    let (question, at): (&str, Vec<i64>) = (options["question"].as_str().context("no question")?, serde_json::from_value(options["at"].clone())?);
    let Some(v) = a.db.read(|c| found::video(c, scene))? else { bail!("The scene has no video to look at") };
    // Another file by now, which is asked about anew.
    if options["video"] != v.id.as_str() { return Ok(None) }
    a.vision.moves(&job);
    let hashed = hash(question);
    if a.db.read(|c| known(c, &id, &base, &hashed, &v, &at))?.is_some() { return Ok(None) }
    let made = cut(&v, &at)?;
    // Half of what was asked about would be half an answer.
    ensure!(made.len() == at.len(), "Its video doesn't give a picture at one of the times");
    // Of its own: two questions can be about the same picture, and each cleans up after itself.
    let dir = pictures(a, &id).join(format!("{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir)?;
    let mut files = vec![];
    for (i, (_, jpeg)) in made.iter().enumerate() {
        let name = hash_of(jpeg);
        let path = dir.join(format!("{i}.jpg"));
        std::fs::write(&path, jpeg)?;
        files.push(Input { name: format!("picture-{i}"), path, hash: name, bytes: jpeg.len() as u64 });
    }
    let names: Vec<&String> = files.iter().map(|f| &f.name).collect();
    let mut fields = json!({"kind": KIND, "question": question, "pictures": names}).as_object().cloned().unwrap_or_default();
    if options["scores"] == true { fields.insert("scores".into(), json!(true)); }
    let ctx = json!({"base": base, "question": hashed, "file": v.file, "size": v.bytes(), "mtime_ns": v.mtime_ns, "at": at, "scores": options["scores"], "made": dir});
    Ok(Some(Prepared { plugin: id, m, fields, files, settings, ctx }))
}
fn hash_of(jpeg: &[u8]) -> String { Sha256::digest(jpeg).iter().take(16).map(|b| format!("{b:02x}")).collect() }

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Said { answers: Vec<Answer> }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer { picture: String, says: Says, #[serde(default)] score: Option<f64> }
#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Says { Yes, No, Unsure }

pub fn result(a: &App, plugin: &str, ctx: &Value, result: &Value) -> Result<()> {
    if let Some(d) = ctx["made"].as_str() { let _ = std::fs::remove_dir_all(d); }
    let said: Said = serde_json::from_value(json!({"answers": result["answers"]})).map_err(|e| anyhow!("Its answers can't be read: {e}"))?;
    let at: Vec<i64> = serde_json::from_value(ctx["at"].clone())?;
    let n = said.answers.len();
    ensure!(n <= at.len() && said.answers.iter().enumerate().all(|(i, s)| s.picture == format!("picture-{i}")), "Its answers aren't about the pictures it got, in their order");
    let yes = said.answers.iter().position(|s| s.says == Says::Yes);
    // Asked how sure it is it goes on after a yes. A program from before that was asked stops there, as it always did.
    ensure!(yes.map_or(n == at.len(), |i| i + 1 == n) || ctx["scores"] == true && n == at.len(), "It has to answer about every picture, up to the first yes");
    a.db.write(|c| {
        // The video may have gone while its pictures were looked at.
        if !c.prepare_cached("SELECT 1 FROM files WHERE id=?1")?.exists([ctx["file"].as_i64()])? { return Ok(()) }
        let mut put = c.prepare_cached("INSERT OR REPLACE INTO picture_answers(plugin,base,question,file_id,size,mtime_ns,at_us,says,score,made_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)")?;
        for (s, t) in said.answers.iter().zip(&at) {
            let says = match s.says { Says::Yes => "yes", Says::No => "no", Says::Unsure => "unsure" };
            put.execute(params![plugin, ctx["base"].as_str(), ctx["question"].as_str(), ctx["file"].as_i64(), ctx["size"].as_i64(), ctx["mtime_ns"].as_i64(), t, says, s.score, now()])?;
        }
        Ok(())
    })
}

/// What a plugin said goes with everything else it made.
pub fn forget(a: &App, plugin: &str) -> Result<()> { a.db.write(|c| Ok(c.execute("DELETE FROM picture_answers WHERE plugin=?1", [plugin])?))?; Ok(()) }

/// Every half a minute: what nobody waits for any more goes, and now and then what is old.
pub fn tidy(a: &App, all: bool) -> Result<()> {
    a.vision.wants.lock().unwrap().retain(|_, w| w.until > Instant::now());
    a.vision.failed.lock().unwrap().retain(|_, t| t.elapsed() < FAILED);
    settle(a)?;
    if !all { return Ok(()) }
    a.db.write(|c| Ok(c.execute("DELETE FROM picture_answers WHERE made_at<?1", [now() - KEPT_DAYS * 86400])?))?;
    let Some((id, _)) = model(a)? else { return Ok(()) };
    for f in std::fs::read_dir(pictures(a, &id)).into_iter().flatten().flatten() {
        if f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e > LEFT_OVER) { let _ = std::fs::remove_dir_all(f.path()); }
    }
    Ok(())
}
