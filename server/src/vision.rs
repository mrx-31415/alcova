//! Asking a vision model about pictures of scenes: "is this in it?". One plugin holds the model and answers, here or on a
//! worker machine. Another, such as one people sort pictures with, asks through Alcova and knows neither the model nor
//! where it runs. See docs/v1/plugin-api.md.
//!
//! What someone asks last is all they want. It is kept in memory, and goes a minute after the last question about it, so
//! closing a page is enough to stop the work. A long list for later is asked in the background: it is kept beside that,
//! goes after everything else, and many scenes share a job.
use crate::auth::Who;
use crate::media::Frame;
use crate::plugins::{self, Input, Prepared};
use crate::problem::Problem;
use crate::db::now;
use crate::{App, found, work};
use anyhow::{Context, Result, anyhow, ensure};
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
/// In the background, and how many pictures go in one job then. Someone who starts to wait meanwhile waits for one or two of those.
const MANY: usize = 500;
const TOGETHER: usize = 24;
/// Videos opened at once for one job.
const OPEN: usize = 3;
const VIEWS: usize = 3;
const QUESTION: usize = 1000;
/// Someone looks at a page and waits.
const PRIORITY: i64 = 90;
/// After everything else plugins do.
const LAST: i64 = 1;
/// How long a question stays wanted after it was last asked, and how long one that failed isn't tried again.
const WANTED: Duration = Duration::from_secs(60);
const WANTED_LATER: Duration = Duration::from_secs(600);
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
/// The plugin that asks, for whom, and whether it is for later.
type Asker = (String, i64, bool);
#[derive(Default)]
pub struct Asking { turns: AtomicU64, wants: Mutex<HashMap<Asker, Want>>, failed: Mutex<HashMap<(i64, String), Instant>> }
impl Asking {
    /// Taken as a question comes in: the last one counts, not the one that is answered last.
    pub fn turn(&self) -> u64 { self.turns.fetch_add(1, Ordering::Relaxed) + 1 }
    /// Whether someone waits for answers, and they come. Work for later stays out of the way then.
    pub fn busy(&self) -> bool { self.wants.lock().unwrap().iter().any(|(k, w)| !k.2 && w.until > Instant::now() && !w.jobs.is_empty() && w.still.elapsed() < STUCK) }
    fn wanted(&self) -> HashSet<(i64, String)> { self.wants.lock().unwrap().values().filter(|w| w.until > Instant::now()).flat_map(|w| w.jobs.iter().cloned()).collect() }
    /// Who waits for this: the plugin that asked and the person.
    fn who_wants(&self, job: &(i64, String)) -> Vec<Asker> { self.wants.lock().unwrap().iter().filter(|(_, w)| w.until > Instant::now() && w.jobs.contains(job)).map(|(k, _)| k.clone()).collect() }
    fn moves(&self, job: &(i64, String)) { for w in self.wants.lock().unwrap().values_mut().filter(|w| w.jobs.contains(job)) { w.still = Instant::now(); } }
    fn fails(&self, job: (i64, String)) { self.failed.lock().unwrap().insert(job, Instant::now()); }
    fn has_failed(&self, job: &(i64, String)) -> bool { self.failed.lock().unwrap().get(job).is_some_and(|t| t.elapsed() < FAILED) }
    /// A job is over, so nobody waits for it: whoever asks again hears what became of it, or has it done again. What failed
    /// is remembered here and not in the queue, as nobody comes back to try one again by hand.
    pub fn ended(&self, item: i64, options: &Value, failed: bool) {
        let job = (item, options.to_string());
        if failed { self.fails(job.clone()); }
        for w in self.wants.lock().unwrap().values_mut() { if w.jobs.remove(&job) { w.still = Instant::now(); } }
    }
    #[cfg(test)]
    pub(crate) fn nothing_happened(&self) { for w in self.wants.lock().unwrap().values_mut() { w.still = Instant::now().checked_sub(STUCK).unwrap(); } }
    #[cfg(test)]
    pub(crate) fn a_minute_later(&self) { for w in self.wants.lock().unwrap().values_mut() { w.until = Instant::now(); } }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ask { #[serde(default)] question: String, scenes: Vec<About>, /** Also how sure it is, of every picture */ #[serde(default)] scores: bool, /** For later: beside what someone waits for, and after everything else */ #[serde(default)] background: bool }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct About { scene: i64, at: Vec<f64> }

/// A scene and its times, as a job has them. A job for someone who waits is about one, its item. Others have a list.
#[derive(Deserialize, serde::Serialize, Clone)]
struct Part { scene: i64, video: String, at: Vec<i64> }
/// Who asks, and what it is asked with. The same for all scenes of one question.
struct Same<'a> { plugin: &'a str, base: &'a str, question: &'a str, scores: bool }
impl Same<'_> {
    fn options(&self) -> Value {
        let mut o = json!({"plugin": self.plugin, "kind": KIND, "base": self.base, "question": self.question});
        if self.scores { o["scores"] = json!(true); }
        o
    }
    /// The job for one scene. What failed is remembered by it, also when it was one of many.
    fn one(&self, p: &Part) -> (i64, String) { let mut o = self.options(); o["video"] = json!(p.video); o["at"] = json!(p.at); (p.scene, o.to_string()) }
    fn many(&self, p: &[Part]) -> (i64, String) { let mut o = self.options(); o["scenes"] = json!(p); (p[0].scene, o.to_string()) }
}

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
    let me = (by.to_string(), who.id, q.background);
    if q.scenes.is_empty() {
        want(a, me, turn, HashSet::new())?;
        return Ok(json!({"scenes": [], "left": 0, "moving": true}))
    }
    let question = q.question.trim();
    if question.is_empty() || question.chars().count() > QUESTION || question.chars().any(|c| c.is_control() && c != '\n') { return Err(Problem::field("question", format!("1 to {QUESTION} characters")).into()) }
    let mut had = HashSet::new();
    let most = if q.background { MANY } else { SCENES };
    if q.scenes.len() > most || q.scenes.iter().any(|s| !had.insert(s.scene) || !(1..=VIEWS).contains(&s.at.len()) || s.at.iter().any(|t| !(0.0..1e6).contains(t))) {
        return Err(Problem::field("scenes", format!("At most {most} different scenes, each with 1 to {VIEWS} times from 0 on")).into())
    }
    let Some((plugin, base)) = model(a)? else { return Err(Problem::new(StatusCode::CONFLICT, "no_model", "No plugin with a vision model is on").into()) };
    let hashed = hash(question);
    let same = Same { plugin: &plugin, base: &base, question, scores: q.scores };
    let mut all = vec![];
    // Every scene that can be looked at, and where in the answer it goes when it wasn't yet.
    let mut parts: Vec<(Part, Option<usize>)> = vec![];
    a.db.read(|c| {
        for s in &q.scenes {
            // One this person can't see is like one without a video.
            let video = if a.index.can_see(&who.viewer, s.scene) { found::video(c, s.scene)? } else { None };
            let Some(v) = video.filter(|v| s.at.iter().all(|t| *t <= v.length)) else { all.push(json!({"scene": s.scene, "state": "failed"})); continue };
            let at: Vec<i64> = s.at.iter().map(|t| micros(*t)).collect();
            let known = known(c, &plugin, &base, &hashed, &v, &at)?;
            parts.push((Part { scene: s.scene, video: v.id.clone(), at }, known.is_none().then_some(all.len())));
            all.push(match known {
                Some((state, i, scores)) => {
                    let mut one = json!({"scene": s.scene, "state": state});
                    // As it was asked, to the last digit: whoever asked compares.
                    if let Some(i) = i { one["at"] = json!(s.at[i]); }
                    if q.scores { one["scores"] = json!(scores); }
                    one
                }
                None => json!({"scene": s.scene, "state": "waiting"}),
            });
        }
        Ok(())
    })?;
    let (mut jobs, mut left) = (HashSet::new(), 0);
    // Split before looking at what is known, so a job stays the same while others get done.
    for some in split(&parts, if q.background { TOGETHER } else { 1 }) {
        let job = if q.background { same.many(&some.iter().map(|p| p.0.clone()).collect::<Vec<_>>()) } else { same.one(&some[0].0) };
        let failed = a.vision.has_failed(&job);
        for (p, i) in some {
            let Some(i) = i else { continue };
            if failed || a.vision.has_failed(&same.one(p)) { all[*i]["state"] = json!("failed"); } else { left += 1; jobs.insert(job.clone()); }
        }
    }
    let moving = want(a, me, turn, jobs)?;
    // Scores of another model mean something else. This tells them apart, and nothing more.
    Ok(json!({"scenes": all, "left": left, "moving": moving, "model": &hash(&format!("{plugin} {base}"))[..16]}))
}
/// In their order, with at most this many pictures in each, or one scene.
fn split(parts: &[(Part, Option<usize>)], most: usize) -> Vec<&[(Part, Option<usize>)]> {
    let (mut all, mut from, mut n) = (vec![], 0, 0);
    for (i, (p, _)) in parts.iter().enumerate() {
        if i > from && n + p.at.len() > most { all.push(&parts[from..i]); (from, n) = (i, 0); }
        n += p.at.len();
    }
    if from < parts.len() { all.push(&parts[from..]); }
    all
}
/// Keeps what someone wants now, unless they asked something else since. Whether anything happened to it lately.
fn want(a: &App, me: Asker, turn: u64, jobs: HashSet<(i64, String)>) -> Result<bool> {
    let still = {
        let mut wants = a.vision.wants.lock().unwrap();
        let before = wants.get(&me).filter(|w| w.until > Instant::now());
        if before.is_some_and(|w| w.turn > turn) { return Ok(true) }
        // Asking the same again is no progress, and neither is asking for less.
        let still = before.filter(|w| !w.jobs.is_empty() && jobs.is_subset(&w.jobs)).map_or_else(Instant::now, |w| w.still);
        let until = Instant::now() + if me.2 { WANTED_LATER } else { WANTED };
        wants.insert(me, Want { turn, until, jobs, still });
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
        for (item, options) in add { let options: Value = serde_json::from_str(&options)?; work::add(c, &work::NewJob { kind: "plugin", item, priority: if options["scenes"].is_null() { PRIORITY } else { LAST }, options, delay_s: 0 })?; }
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

/// The pictures of several videos, a few videos at a time. One that doesn't work gives the reason.
fn cut_all(some: &[(Part, found::Video)]) -> Vec<Result<Vec<Vec<u8>>>> {
    let one = |(p, v): &(Part, found::Video)| {
        let made = cut(v, &p.at)?;
        // Half of what was asked about would be half an answer.
        ensure!(made.len() == p.at.len(), "Its video doesn't give a picture at one of the times");
        Ok(made.into_iter().map(|m| m.1).collect())
    };
    some.chunks(OPEN).flat_map(|few| std::thread::scope(|s| {
        let all: Vec<_> = few.iter().map(|x| s.spawn(move || one(x))).collect();
        all.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(anyhow!("Its pictures couldn't be made")))).collect::<Vec<_>>()
    })).collect()
}

pub fn job(a: &App, scene: i64, options: &Value) -> Result<Option<Prepared>> {
    let id = plugins::kind_plugin(options);
    let job = (scene, options.to_string());
    // Nobody waits for it any more, it was asked before a restart, or it failed just now.
    let by = a.vision.who_wants(&job);
    if by.is_empty() || a.vision.has_failed(&job) { return Ok(None) }
    // Someone who waits has to see the scene still: that can have changed since they asked.
    let mut who = vec![];
    for (plugin, person, _) in by { if plugins::may_read(a, &plugin, READ)? { who.extend(a.db.read(|c| crate::auth::person(c, person, crate::auth::Scope::Read, None))?); } }
    let Some((m, base, settings)) = plugins::working(a, &id, KIND)? else { return Ok(None) };
    if options["base"] != base.as_str() { return Ok(None) }
    let question = options["question"].as_str().context("no question")?;
    let same = Same { plugin: &id, base: &base, question, scores: options["scores"] == true };
    let alone = options["scenes"].is_null();
    let parts: Vec<Part> = if alone { vec![serde_json::from_value(json!({"scene": scene, "video": options["video"], "at": options["at"]}))?] } else { serde_json::from_value(options["scenes"].clone())? };
    let hashed = hash(question);
    let mut some = vec![];
    for p in parts {
        if !who.iter().any(|w| a.index.can_see(&w.viewer, p.scene)) || a.vision.has_failed(&same.one(&p)) { continue }
        let Some(v) = a.db.read(|c| found::video(c, p.scene))? else { continue };
        // Another file by now, which is asked about anew.
        if p.video != v.id.as_str() || a.db.read(|c| known(c, &id, &base, &hashed, &v, &p.at))?.is_some() { continue }
        some.push((p, v));
    }
    if some.is_empty() { return Ok(None) }
    a.vision.moves(&job);
    // Of its own: two questions can be about the same picture, and each cleans up after itself.
    let dir = pictures(a, &id).join(format!("{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir)?;
    let (mut files, mut groups, mut about) = (vec![], vec![], vec![]);
    for ((p, v), made) in some.iter().zip(cut_all(&some)) {
        let made = match made {
            Ok(m) => m,
            Err(e) if alone => { let _ = std::fs::remove_dir_all(&dir); return Err(e) }
            // The others don't have to suffer for it.
            Err(e) => { tracing::warn!("scene {} can't be looked at: {e:#}", p.scene); a.vision.fails(same.one(p)); continue }
        };
        let mut names = vec![];
        for jpeg in made {
            let (name, path) = (format!("picture-{}", files.len()), dir.join(format!("{}.jpg", files.len())));
            std::fs::write(&path, &jpeg)?;
            files.push(Input { name: name.clone(), path, hash: hash_of(&jpeg), bytes: jpeg.len() as u64 });
            names.push(name);
        }
        about.push(json!({"file": v.file, "size": v.bytes(), "mtime_ns": v.mtime_ns, "at": p.at}));
        groups.push(names);
    }
    if files.is_empty() { let _ = std::fs::remove_dir_all(&dir); return Ok(None) }
    let mut fields = json!({"kind": KIND, "question": question, "pictures": groups.concat()}).as_object().cloned().unwrap_or_default();
    if !alone { fields.insert("groups".into(), json!(groups)); }
    if same.scores { fields.insert("scores".into(), json!(true)); }
    let ctx = json!({"base": base, "question": hashed, "about": about, "scores": same.scores, "made": dir});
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
/// What the pictures of one video were taken of.
#[derive(Deserialize)]
struct Taken { file: i64, size: i64, mtime_ns: i64, at: Vec<i64> }

pub fn result(a: &App, plugin: &str, ctx: &Value, result: &Value) -> Result<()> {
    if let Some(d) = ctx["made"].as_str() { let _ = std::fs::remove_dir_all(d); }
    let said: Said = serde_json::from_value(json!({"answers": result["answers"]})).map_err(|e| anyhow!("Its answers can't be read: {e}"))?;
    let about: Vec<Taken> = serde_json::from_value(ctx["about"].clone())?;
    let (mut answers, mut picture, mut all) = (said.answers.iter().peekable(), 0, vec![]);
    for v in &about {
        let mut yes = false;
        for (i, t) in v.at.iter().enumerate() {
            let name = format!("picture-{}", picture + i);
            // Asked how sure it is it goes on after a yes. A program from before that was asked stops there, as it always did.
            if yes && (ctx["scores"] != true || answers.peek().is_none_or(|s| s.picture != name)) { break }
            let s = answers.next().context("It has to answer about every picture, up to the first yes of a scene")?;
            ensure!(s.picture == name, "Its answers aren't about the pictures it got, in their order");
            yes |= s.says == Says::Yes;
            all.push((v, t, s));
        }
        picture += v.at.len();
    }
    ensure!(answers.next().is_none(), "It has more answers than were asked");
    a.db.write(|c| {
        let mut put = c.prepare_cached("INSERT OR REPLACE INTO picture_answers(plugin,base,question,file_id,size,mtime_ns,at_us,says,score,made_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)")?;
        for (v, t, s) in all {
            // The video may have gone while its pictures were looked at.
            if !c.prepare_cached("SELECT 1 FROM files WHERE id=?1")?.exists([v.file])? { continue }
            let says = match s.says { Says::Yes => "yes", Says::No => "no", Says::Unsure => "unsure" };
            put.execute(params![plugin, ctx["base"].as_str(), ctx["question"].as_str(), v.file, v.size, v.mtime_ns, t, says, s.score, now()])?;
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
