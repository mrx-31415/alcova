//! Moments plugins found in a scene's video (docs/v1/plugin-split.md). They are proposals: someone who may edit adds
//! them, as one run that can be undone, or says no. What was answered isn't proposed again.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::db::now;
use crate::plugins::{self, Input, Prepared};
use crate::problem::{Json, Path, Problem, Query, R};
use crate::scenes::{Card, Ref, SceneQuery, cards};
use crate::{App, lookup, tracks, work};
use anyhow::{Result, anyhow, bail, ensure};
use axum::extract::State;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub const MOMENTS: &str = "moments";
pub const VIDEO: &str = "scene.video";
pub const WHAT: &str = "Add found moments";
/// The most one look may return.
const MOST: usize = 1000;
/// Two looks rarely agree on the second: a start this close with the same label is the same moment.
const NEAR: f64 = 15.0;
/// The most further words for one moment.
const MORE: usize = 5;
/// The most tags one look may propose for a scene.
const TAGS: usize = 100;
/// What it says less than this of isn't chosen, unless someone does.
pub const SURE: f64 = 0.5;
/// What is added by itself within this time is one entry in the list of changes, and undone together or scene by scene.
const TOGETHER_S: i64 = 12 * 3600;

/// How a plugin that looks through videos goes about it.
#[derive(Serialize, Deserialize, ToSchema, Clone, Default, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Scans {
    /// Look through new scenes by itself, after everything else there is to do
    pub new_scenes: bool,
    pub keep: Keep,
}
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, Default, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Keep { /** Everything waits for a yes */ #[default] Ask, /** What it is sure of is added, the rest waits */ Sure, /** Everything is added */ All }
fn scans_of(c: &Connection, plugin: &str) -> Result<Scans> {
    let row: Option<String> = c.prepare_cached("SELECT scans FROM plugins WHERE id=?1")?.query_row([plugin], |r| r.get(0)).optional()?;
    Ok(row.and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_default())
}

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(found, answer)).routes(routes!(look, stop_look)).routes(routes!(scans, scan_many, stop)).routes(routes!(waiting)).routes(routes!(give_tags)).routes(routes!(labels, set_labels)) }

// The kind ----------------------------------------------------------------------------------------

pub struct Video { path: std::path::PathBuf, pub id: String, bytes: u64, pub length: f64, pub file: i64, pub mtime_ns: i64 }
impl Video { pub fn path(&self) -> &std::path::Path { &self.path } pub fn bytes(&self) -> u64 { self.bytes } }
/// The scene's file as it is now. None without one that is there, or of unknown length.
pub fn video(c: &Connection, scene: i64) -> Result<Option<Video>> {
    let row: Option<(String, i64, i64, i64, Option<f64>)> = c.prepare_cached(&format!("SELECT {},f.id,f.size,f.mtime_ns,f.duration FROM scenes s JOIN files f ON f.id=s.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE s.id=?1 AND f.missing_since IS NULL", crate::scenes::PATH))?
        .query_row([scene], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional()?;
    Ok(row.and_then(|(path, id, size, mtime, length)| Some(Video {
        path: path.into(), id: format!("file{id}x{size}x{mtime}"), bytes: size as u64, length: length.filter(|l| *l > 0.0)?, file: id, mtime_ns: mtime,
    })))
}
/// The plugin that is on and finds moments, with its name and fingerprint. Asked with every scene page, so it only
/// reads: looking through the plugins folder, which also writes, is for the plugins page and the work in the background.
pub fn finder(a: &App) -> Result<Option<(String, String, String)>> {
    let row: Option<(String, String)> = a.db.read(|c| Ok(c.prepare_cached("SELECT id,base FROM plugins WHERE state='on' AND EXISTS(SELECT 1 FROM json_each(granted,'$.adds') WHERE value=?1)")?.query_row([MOMENTS], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))?;
    let Some((id, base)) = row else { return Ok(None) };
    let name = std::fs::read_to_string(plugins::folder(a, &id).join("plugin.toml")).ok().and_then(|t| plugins::parse_manifest(&t).ok()).map_or_else(|| id.clone(), |m| m.name);
    Ok(Some((id, name, base)))
}

pub fn job(a: &App, scene: i64, options: &Value) -> Result<Option<Prepared>> {
    let id = plugins::kind_plugin(options);
    let Some((m, base, settings)) = plugins::working(a, &id, MOMENTS)? else { return Ok(None) };
    let Some(v) = a.db.read(|c| video(c, scene))? else { bail!("The scene has no video to look at") };
    let same = a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM plugin_looks WHERE scene_id=?1 AND plugin=?2 AND file=?3 AND base=?4")?.exists(params![scene, id, v.id, base])?))?;
    if same { return Ok(None) }
    // What it may say beyond the first version of this, as an older Alcova refuses what it doesn't know.
    let fields = json!({"kind": MOMENTS, "length": v.length, "understands": ["more", "detail"]}).as_object().cloned().unwrap_or_default();
    let ctx = json!({"file": v.id, "base": base, "length": v.length});
    Ok(Some(Prepared { plugin: id, m, fields, files: vec![Input { name: "video".into(), path: v.path, hash: v.id, bytes: v.bytes }], settings, ctx }))
}

/// One moment, as a plugin says it.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Said { pub label: String, pub start: f64, #[serde(default)] pub end: Option<f64>, #[serde(default)] pub sure: Option<f64>, /** More words for it, such as of which kind it is */ #[serde(default)] pub more: Vec<String> }
/// A plugin's word for something, without the space around it.
pub fn label(s: &str) -> Result<String> {
    let s = s.trim();
    ensure!((1..=60).contains(&s.chars().count()) && !s.chars().any(char::is_control), "A label must be one line of 1 to 60 characters");
    Ok(s.to_string())
}
/// Everything a plugin returned, if all of it keeps to the rules.
pub fn check(result: &Value, length: f64) -> Result<Vec<Said>> {
    let all = result["moments"].as_array().ok_or_else(|| anyhow!("Its result has no list of moments"))?;
    ensure!(all.len() <= MOST, "It found {} moments, more than {MOST}", all.len());
    let within = |t: f64| t.is_finite() && (0.0..=length + 0.5).contains(&t);
    all.iter().map(|v| {
        let mut s: Said = serde_json::from_value(v.clone()).map_err(|e| anyhow!("One of its moments isn't one: {e}"))?;
        s.label = label(&s.label)?;
        ensure!(s.more.len() <= MORE, "A moment has more than {MORE} further words");
        for i in 0..s.more.len() { s.more[i] = label(&s.more[i])?; ensure!(s.more[i] != s.label && !s.more[..i].contains(&s.more[i]), "It says {} twice for one moment", s.more[i]); }
        ensure!(within(s.start), "It found a moment at {} seconds, outside the video", s.start);
        ensure!(s.end.is_none_or(|e| within(e) && e > s.start), "It found a moment that ends before it starts, or after the video");
        ensure!(s.sure.is_none_or(|x| (0.0..=1.0).contains(&x)), "How sure it is must be between 0 and 1");
        Ok(s)
    }).collect()
}

/// A tag for the whole scene, as a plugin says it.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SaidTag { pub label: String, #[serde(default)] pub sure: Option<f64> }
/// The tags in a plugin's result, if it has any.
pub fn check_tags(result: &Value) -> Result<Vec<SaidTag>> {
    let Some(v) = result.get("tags").filter(|v| !v.is_null()) else { return Ok(vec![]) };
    let mut all: Vec<SaidTag> = serde_json::from_value(v.clone()).map_err(|e| anyhow!("Its tags aren't tags: {e}"))?;
    ensure!(all.len() <= TAGS, "It has {} tags for the scene, more than {TAGS}", all.len());
    let mut had = std::collections::HashSet::new();
    for s in &mut all {
        s.label = label(&s.label)?;
        ensure!(had.insert(s.label.clone()), "It has the tag {} twice", s.label);
        ensure!(s.sure.is_none_or(|x| (0.0..=1.0).contains(&x)), "How sure it is must be between 0 and 1");
    }
    Ok(all)
}

/// The tag a label stands for. A label seen for the first time gets the tag with its name, if there is just one.
pub fn tag_of(c: &Connection, plugin: &str, label: &str) -> Result<Option<i64>> {
    if let Some(t) = c.prepare_cached("SELECT tag_id FROM plugin_labels WHERE plugin=?1 AND label=?2")?.query_row([plugin, label], |r| r.get(0)).optional()? { return Ok(t); }
    let named: Option<i64> = c.prepare_cached("SELECT id FROM tags WHERE name=?1 COLLATE NOCASE")?.query_row([label], |r| r.get(0)).optional()?;
    let tag = match named {
        Some(t) => Some(t),
        None => {
            let like: Vec<i64> = c.prepare_cached("SELECT DISTINCT item FROM aliases WHERE kind='tag' AND alias=?1 LIMIT 2")?.query_map([label], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            match like.as_slice() { [one] => Some(*one), _ => None }
        }
    };
    c.prepare_cached("INSERT INTO plugin_labels VALUES(?1,?2,?3)")?.execute(params![plugin, label, tag])?;
    Ok(tag)
}

pub fn result(a: &App, plugin: &str, scene: i64, ctx: &Value, result: &Value) -> Result<()> {
    let length = ctx["length"].as_f64().unwrap_or(0.0);
    let (said, tags, seen) = (check(result, length)?, check_tags(result)?, tracks::check(result, length)?);
    let (new, took) = a.db.write(|c| {
        // Replaced while the plugin looked at it: what it found is about another video.
        if video(c, scene)?.map(|v| v.id).as_deref() != ctx["file"].as_str() { bail!("The file changed while the plugin looked at it") }
        c.execute("DELETE FROM plugin_found WHERE scene_id=?1 AND plugin=?2 AND state='open'", params![scene, plugin])?;
        let mut n = 0;
        for s in &said {
            let tag = tag_of(c, plugin, &s.label)?;
            for m in &s.more { tag_of(c, plugin, m)?; }
            let answered = c.prepare_cached("SELECT 1 FROM plugin_found WHERE scene_id=?1 AND plugin=?2 AND label=?3 AND abs(seconds-?4)<=?5")?.exists(params![scene, plugin, s.label, s.start, NEAR])?;
            let there = c.prepare_cached("SELECT 1 FROM markers m WHERE m.scene_id=?1 AND abs(m.seconds-?3)<=?4 AND (m.tag_id=?2 OR EXISTS(SELECT 1 FROM marker_tags t WHERE t.marker_id=m.id AND t.tag_id=?2))")?.exists(params![scene, tag, s.start, NEAR])?;
            if answered || there { continue }
            c.prepare_cached("INSERT INTO plugin_found(scene_id,plugin,label,seconds,end_seconds,sure,at,more) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")?.execute(params![scene, plugin, s.label, s.start, s.end, s.sure, now(), serde_json::to_string(&s.more)?])?;
            n += 1;
        }
        tracks::keep(c, plugin, scene, ctx["file"].as_str().unwrap_or_default(), seen.as_ref())?;
        c.execute("INSERT OR REPLACE INTO plugin_looks VALUES(?1,?2,?3,?4,?5,?6)", params![scene, plugin, ctx["file"].as_str(), ctx["base"].as_str(), n, now()])?;
        c.execute("DELETE FROM plugin_scene_tags WHERE scene_id=?1 AND plugin=?2 AND state='open'", params![scene, plugin])?;
        for s in &tags {
            let tag = tag_of(c, plugin, &s.label)?;
            if c.prepare_cached("SELECT 1 FROM scene_tags WHERE scene_id=?1 AND tag_id=?2")?.exists(params![scene, tag])? { continue }
            c.prepare_cached("INSERT OR IGNORE INTO plugin_scene_tags(scene_id,plugin,label,sure,at) VALUES(?1,?2,?3,?4,?5)")?.execute(params![scene, plugin, s.label, s.sure, now()])?;
        }
        let new: (usize, usize) = c.query_row("SELECT (SELECT count(*) FROM plugin_found WHERE scene_id=?1 AND plugin=?2 AND state='open'),(SELECT count(*) FROM plugin_scene_tags WHERE scene_id=?1 AND plugin=?2 AND state='open')", params![scene, plugin], |r| Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize)))?;
        Ok((new, by_itself(c, plugin, scene)?))
    })?;
    let part = format!("{plugin}:{MOMENTS}");
    if let Some(n) = a.work.now.lock().unwrap().values_mut().find(|n| n.item == scene && n.only.as_ref() == Some(&part)) {
        n.result = Some(match (some(new.0, new.1), some(took.moments, took.tags)) { (None, _) => "nothing new".into(), (Some(f), None) => format!("found {f}"), (Some(f), Some(t)) => format!("found {f}, added {t}") });
    }
    if took.run.is_some() { a.work.changed(); a.library_changed(&[scene])?; }
    Ok(())
}
/// Adds what the administrator lets it add without asking.
fn by_itself(c: &Connection, plugin: &str, scene: i64) -> Result<Taken> {
    let least = match scans_of(c, plugin)?.keep { Keep::Ask => return Ok(Taken::default()), Keep::Sure => SURE, Keep::All => 0.0 };
    let moments: Vec<i64> = c.prepare_cached("SELECT id FROM plugin_found WHERE scene_id=?1 AND plugin=?2 AND state='open' AND coalesce(sure,1)>=?3 ORDER BY seconds,id")?.query_map(params![scene, plugin, least], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    // Only tags that are here already: making new ones is for a person.
    let tags: Vec<String> = c.prepare_cached("SELECT t.label FROM plugin_scene_tags t JOIN plugin_labels l ON l.plugin=t.plugin AND l.label=t.label WHERE t.scene_id=?1 AND t.plugin=?2 AND t.state='open' AND l.tag_id IS NOT NULL AND coalesce(t.sure,1)>=?3")?.query_map(params![scene, plugin, least], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let last: Option<i64> = c.prepare_cached("SELECT id FROM runs WHERE person_id IS NULL AND what=?1 AND undone_at IS NULL AND at>?2 ORDER BY id DESC LIMIT 1")?.query_row(params![WHAT, now() - TOGETHER_S], |r| r.get(0)).optional()?;
    take(c, None, plugin, scene, &moments, &tags, last, &HashMap::new())
}
/// Such as "3 moments and 1 tag", or nothing.
fn some(moments: usize, tags: usize) -> Option<String> {
    let of = |n: usize, one: &str| (n > 0).then(|| format!("{n} {one}{}", if n == 1 { "" } else { "s" }));
    match (of(moments, "moment"), of(tags, "tag")) { (Some(m), Some(t)) => Some(format!("{m} and {t}")), (m, t) => m.or(t) }
}
#[derive(Default)]
struct Taken { run: Option<i64>, moments: usize, tags: usize, /** A tag was made for it */ made: bool }
/// A moment as someone corrected it before adding it.
struct Better { seconds: f64, end: Option<f64>, title: Option<String>, tags: Vec<i64> }
/// Adds these moments and tags to the scene, in `run` if there is one already and else in a new one, if there is
/// anything to add.
#[allow(clippy::too_many_arguments)]
fn take(c: &Connection, who: Option<i64>, plugin: &str, scene: i64, moments: &[i64], tags: &[String], run: Option<i64>, better: &HashMap<i64, Better>) -> Result<Taken> {
    let mut t = Taken { run: None, moments: 0, tags: 0, made: false };
    let begin = |t: &mut Taken| -> Result<i64> { Ok(match t.run { Some(r) => r, None => *t.run.insert(match run { Some(r) => r, None => lookup::new_run(c, who, WHAT)? }) }) };
    for f in moments.iter().collect::<std::collections::BTreeSet<_>>() {
        // Answered meanwhile, by someone else or in another window: nothing is added twice.
        let row: Option<(String, f64, Option<f64>, String)> = c.prepare_cached("UPDATE plugin_found SET state='added' WHERE id=?1 AND scene_id=?2 AND plugin=?3 AND state='open' RETURNING label,seconds,end_seconds,more")?
            .query_row(params![f, scene, plugin], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
        let Some((label, seconds, end, further)) = row else { return Err(Problem::field("add", "It isn't waiting for an answer any more").into()) };
        let (seconds, end, title, tags) = match better.get(f) {
            Some(b) => (b.seconds, b.end, b.title.clone(), b.tags.clone()),
            None => {
                // Without a tag of its own the word is the title, and the further ones are its tags. Those without one are left out.
                let own = tag_of(c, plugin, &label)?;
                let mut tags: Vec<i64> = own.into_iter().collect();
                for m in serde_json::from_str::<Vec<String>>(&further)? { if let Some(t) = tag_of(c, plugin, &m)? && !tags.contains(&t) { tags.push(t); } }
                (seconds, end, own.is_none().then(|| label.clone()), tags)
            }
        };
        let (tag, more) = (tags.first().copied(), tags.get(1..).unwrap_or_default());
        let title = title.or_else(|| tag.is_none().then(|| label.clone()));
        c.execute("INSERT INTO markers(scene_id,seconds,end_seconds,title,tag_id,created_at) VALUES(?1,?2,?3,?4,?5,?6)", params![scene, seconds, end, title, tag, now()])?;
        let marker = c.last_insert_rowid();
        for t in more { c.prepare_cached("INSERT INTO marker_tags VALUES(?1,?2)")?.execute([marker, *t])?; }
        let name = match (&title, tag) { (Some(t), _) => t.clone(), (None, Some(t)) => c.query_row("SELECT name FROM tags WHERE id=?1", [t], |r| r.get(0))?, _ => label.clone() };
        let after = json!({"scene": scene, "seconds": seconds, "end": end, "title": title, "tag": tag, "more": more, "name": name, "found": f});
        lookup::Run { c, id: begin(&mut t)?, from: plugin }.note("moment", marker, "found", &Value::Null, &after)?;
        t.moments += 1;
    }
    let mut ids = vec![];
    for label in tags.iter().collect::<std::collections::BTreeSet<_>>() {
        if c.prepare_cached("UPDATE plugin_scene_tags SET state='added' WHERE scene_id=?1 AND plugin=?2 AND label=?3 AND state='open'")?.execute(params![scene, plugin, label])? == 0 { return Err(Problem::field("add_tags", "It isn't waiting for an answer any more").into()) }
        let id = begin(&mut t)?;
        let tag = match tag_of(c, plugin, label)? {
            Some(i) => i,
            None => {
                c.execute("INSERT INTO tags(name,created_at,updated_at) VALUES(?1,?2,?2)", params![label, now()])?;
                let i = c.last_insert_rowid();
                lookup::Run { c, id, from: plugin }.note("tag", i, "made", &Value::Null, &json!(label))?;
                c.execute("UPDATE plugin_labels SET tag_id=?3 WHERE plugin=?1 AND label=?2", params![plugin, label, i])?;
                t.made = true;
                i
            }
        };
        ids.push(json!(tag)); t.tags += 1;
    }
    if !ids.is_empty() { lookup::Run { c, id: begin(&mut t)?, from: plugin }.more("scene", scene, "tags", ids)?; }
    if t.moments > 0 { work::add(c, &work::pictures(scene, 20))?; }
    Ok(t)
}
/// The last run that added something to each scene, of those that weren't undone.
pub fn runs_of(c: &Connection) -> Result<HashMap<i64, i64>> {
    let mut all = HashMap::new();
    let mut q = c.prepare_cached("SELECT CASE c.kind WHEN 'moment' THEN c.after->>'$.scene' ELSE c.item END,max(r.id) FROM runs r JOIN changes c ON c.run_id=r.id WHERE r.what=?1 AND r.undone_at IS NULL AND (c.kind='scene' OR c.kind='moment' AND c.field='found') GROUP BY 1")?;
    for r in q.query_map([WHAT], |r| Ok((r.get::<_, Option<i64>>(0)?, r.get(1)?)))? { if let (Some(s), run) = r? { all.insert(s, run); } }
    Ok(all)
}
/// After an undo took tags off a scene: those a plugin proposed are proposed again.
pub fn tags_back(c: &Connection, scene: i64) -> Result<()> {
    c.prepare_cached("UPDATE plugin_scene_tags SET state='open' WHERE scene_id=?1 AND state='added' AND NOT EXISTS(SELECT 1 FROM plugin_labels l JOIN scene_tags t ON t.tag_id=l.tag_id WHERE l.plugin=plugin_scene_tags.plugin AND l.label=plugin_scene_tags.label AND t.scene_id=?1)")?.execute([scene])?;
    Ok(())
}

// Many --------------------------------------------------------------------------------------------

/// After everything a person waits for.
const MANY: i64 = 20;
const NEW: i64 = 5;
/// A scan of the folders found a new scene. Its pictures and details go first.
pub fn new_scene(c: &Connection, scene: i64) -> Result<()> {
    let on: Option<String> = c.prepare_cached("SELECT id FROM plugins WHERE state='on' AND scans->>'$.new_scenes' AND EXISTS(SELECT 1 FROM json_each(granted,'$.adds') WHERE value=?1)")?.query_row([MOMENTS], |r| r.get(0)).optional()?;
    if let Some(plugin) = on { work::add(c, &work::NewJob { kind: "plugin", item: scene, options: options(&plugin), priority: NEW, delay_s: 30 })?; }
    Ok(())
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"scenes": [4, 5], "count": true}))]
struct ScanMany {
    /** These, in this order */ #[serde(default)] scenes: Vec<i64>,
    /** Or everything this finds, as for `/scenes/query`, in its order. `offset` and `limit` don't count */ #[serde(default)] query: Option<SceneQuery>,
    /** Or the scenes of a collection */ #[serde(default)] collection: Option<i64>,
    /** Also those it scanned before with the settings and version it has now */ #[serde(default)] again: bool,
    /** Only the first this many of those it would scan, passing over the ones that wait already */ #[serde(default)] #[schema(minimum = 1)] limit: Option<usize>,
    /** Only say how many it would be */ #[serde(default)] count: bool,
}
#[derive(Serialize, ToSchema)]
struct Scanning {
    /** The plugin that scans. Without one there is nothing to start */ plugin: Option<String>,
    /** Scenes that wait or are being scanned */ left: i64,
    /** What happens to what it finds */ keep: Keep,
    /** How many of the scenes asked for are, or would be, added to those */ queued: usize,
    /** How many of them it scanned already, and are left out unless `again` */ scanned: usize,
    /** How many of them have no video to scan */ without: usize,
}
fn scanning(a: &App) -> Result<(Option<String>, Scanning)> {
    let Some((plugin, name, _)) = finder(a)? else { return Ok((None, Scanning { plugin: None, left: 0, keep: Keep::Ask, queued: 0, scanned: 0, without: 0 })) };
    let (left, keep) = a.db.read(|c| Ok((c.prepare_cached("SELECT count(*) FROM jobs WHERE kind='plugin' AND options=?1 AND state IN ('waiting','running')")?.query_row([options(&plugin).to_string()], |r| r.get(0))?, scans_of(c, &plugin)?.keep)))?;
    Ok((Some(plugin), Scanning { plugin: Some(name), left, keep, queued: 0, scanned: 0, without: 0 }))
}
/// How many scenes wait for the plugin that finds moments
#[utoipa::path(get, path = "/moments/scan", tag = "Moments", responses((status = 200, body = Scanning)))]
async fn scans(State(a): S, who: Who) -> R<Json<Scanning>> {
    who.must_edit()?;
    blocking(move || Ok(Json(scanning(&a)?.1))).await
}
/// Let the plugin look for moments in many scenes, after everything else there is to do
#[utoipa::path(post, path = "/moments/scan", tag = "Moments", request_body = ScanMany, responses((status = 200, body = Scanning)))]
async fn scan_many(State(a): S, who: Who, Json(b): Json<ScanMany>) -> R<Json<Scanning>> {
    who.must_edit()?;
    blocking(move || {
        let Some((plugin, _, base)) = finder(&a)? else { return Err(Problem::field("scenes", "No plugin that finds moments is on").into()) };
        let all = match b.collection {
            Some(k) => a.index.seen(&who.viewer, a.db.read(|c| crate::collections::all_in(c, k))?),
            None => crate::collections::chosen(&a, &who, crate::collections::Which { scenes: b.scenes, query: b.query })?,
        };
        let (mut go, mut scanned, mut without) = (vec![], 0, 0);
        a.db.read(|c| {
            let mut had = c.prepare_cached("SELECT 1 FROM plugin_looks WHERE scene_id=?1 AND plugin=?2 AND file=?3 AND base=?4")?;
            let mut waits = c.prepare_cached("SELECT 1 FROM jobs WHERE kind='plugin' AND item=?1 AND options=?2 AND state IN ('waiting','running')")?;
            let mine = options(&plugin).to_string();
            for &s in &all {
                let Some(v) = video(c, s)? else { without += 1; continue };
                if had.exists(params![s, plugin, v.id, base])? { scanned += 1; if !b.again { continue } }
                if let Some(l) = b.limit && (go.len() >= l || waits.exists(params![s, mine])?) { continue }
                go.push(s);
            }
            Ok(())
        })?;
        if !b.count && !go.is_empty() {
            a.db.write(|c| {
                let o = options(&plugin);
                for &s in &go {
                    if c.prepare_cached("SELECT 1 FROM jobs WHERE kind='plugin' AND item=?1 AND options=?2 AND state='running'")?.exists(params![s, o.to_string()])? { continue }
                    if b.again { c.prepare_cached("UPDATE plugin_looks SET base='' WHERE scene_id=?1 AND plugin=?2")?.execute(params![s, plugin])?; }
                    work::add(c, &work::NewJob { kind: "plugin", item: s, options: o.clone(), priority: MANY, delay_s: 0 })?;
                }
                Ok(())
            })?;
            a.work.changed();
        }
        Ok(Json(Scanning { queued: go.len(), scanned, without, ..scanning(&a)?.1 }))
    }).await
}
/// Take back the scenes that still wait. One that is being scanned is finished
#[utoipa::path(delete, path = "/moments/scan", tag = "Moments", responses((status = 200, body = Scanning)))]
async fn stop(State(a): S, who: Who) -> R<Json<Scanning>> {
    who.must_edit()?;
    blocking(move || {
        if let Some((plugin, ..)) = finder(&a)? { a.db.write(|c| Ok(c.execute("DELETE FROM jobs WHERE kind='plugin' AND options=?1 AND state='waiting'", [options(&plugin).to_string()])?))?; a.work.changed(); }
        Ok(Json(scanning(&a)?.1))
    }).await
}

// Undo --------------------------------------------------------------------------------------------

/// The scenes a run added found moments to.
pub fn scenes_of(c: &Connection, run: i64) -> Result<Vec<i64>> {
    Ok(c.prepare_cached("SELECT DISTINCT json_extract(after,'$.scene') FROM changes WHERE run_id=?1 AND kind='moment' AND field='found' AND json_extract(after,'$.scene') IN (SELECT id FROM scenes)")?.query_map([run], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}
/// What a run added to a scene, in words.
pub fn names_of(c: &Connection, run: i64, scene: i64) -> Result<Vec<String>> {
    let all: Vec<(String, f64)> = c.prepare_cached("SELECT json_extract(after,'$.name'),json_extract(after,'$.seconds') FROM changes WHERE run_id=?1 AND kind='moment' AND field='found' AND json_extract(after,'$.scene')=?2 ORDER BY 2")?
        .query_map([run, scene], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    Ok(all.into_iter().map(|(n, t)| { let t = t as i64; format!("{n} at {}:{:02}", t / 60, t % 60) }).collect())
}
fn as_saved(c: &Connection, id: i64) -> Result<Option<Value>> {
    let more: Vec<i64> = c.prepare_cached("SELECT tag_id FROM marker_tags WHERE marker_id=?1 ORDER BY tag_id")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let row = c.prepare_cached("SELECT scene_id,seconds,end_seconds,title,tag_id FROM markers WHERE id=?1")?
        .query_row([id], |r| Ok(json!({"scene": r.get::<_, i64>(0)?, "seconds": r.get::<_, f64>(1)?, "end": r.get::<_, Option<f64>>(2)?, "title": r.get::<_, Option<String>>(3)?, "tag": r.get::<_, Option<i64>>(4)?, "more": more}))).optional()?;
    Ok(row)
}
/// Takes away the moments a run added, and proposes them again. One that someone changed since is theirs and stays,
/// unless `changed` says to take that back too.
pub fn undo(c: &Connection, run: i64, only: Option<&[i64]>, changed: bool) -> Result<Vec<i64>> { undo_some(c, run, |scene, _| only.is_none_or(|o| o.contains(&scene)), changed) }
/// The same for those of its moments that `fits` takes, by their scene and what was found.
fn undo_some(c: &Connection, run: i64, fits: impl Fn(i64, Option<i64>) -> bool, changed: bool) -> Result<Vec<i64>> {
    let all: Vec<(i64, String)> = c.prepare("SELECT item,after FROM changes WHERE run_id=?1 AND kind='moment' AND field='found'")?.query_map([run], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut touched = vec![];
    for (id, after) in all {
        let was: Value = serde_json::from_str(&after)?;
        let scene = was["scene"].as_i64().unwrap_or_default();
        if !fits(scene, was["found"].as_i64()) { continue }
        // It went into another scene. Once that is undone, this can be too.
        if !c.prepare_cached("SELECT 1 FROM scenes WHERE id=?1")?.exists([scene])? { continue }
        // Its other tags in any order. Entries from before moments had some say nothing.
        let mut more: Vec<i64> = was["more"].as_array().map(|m| m.iter().filter_map(Value::as_i64).collect()).unwrap_or_default(); more.sort_unstable();
        let is = as_saved(c, id)?;
        // One removed since is proposed again as well then. One that went to another scene stays there.
        let back = changed && is.as_ref().is_none_or(|is| is["scene"] == was["scene"]);
        if back || is.is_some_and(|is| is["more"] == json!(more) && ["scene", "seconds", "end", "title", "tag"].iter().all(|k| is[k] == was[k])) {
            c.execute("DELETE FROM markers WHERE id=?1", [id])?;
            c.execute("UPDATE plugin_found SET state='open' WHERE id=?1 AND scene_id=?2 AND state='added'", params![was["found"].as_i64(), scene])?;
        }
        c.execute("DELETE FROM changes WHERE run_id=?1 AND kind='moment' AND item=?2 AND field='found'", [run, id])?;
        c.execute("INSERT OR IGNORE INTO run_scenes(run_id,scene_id,outcome) VALUES(?1,?2,'filled')", [run, scene])?;
        if !touched.contains(&scene) { touched.push(scene); }
    }
    Ok(touched)
}

// Requests ----------------------------------------------------------------------------------------

#[derive(Serialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Looking { /** Nobody asked yet, or the video or the plugin changed since */ No, Waiting, Working, Failed, Done }
#[derive(Serialize, ToSchema)]
pub struct FoundMoment {
    pub id: i64, pub seconds: f64, pub end: Option<f64>, /** The plugin's own word for it */ pub label: String,
    /** The tag it will get. Without one, the label becomes its title */ pub tag: Option<Ref>, /** From 0 to 1, if the plugin says */ pub sure: Option<f64>,
    /** More words for it, such as of which kind it is. Those that are tags are added with it */ pub more: Vec<MoreWord>,
}
#[derive(Serialize, ToSchema)]
pub struct MoreWord { /** The plugin's own word */ pub label: String, /** The tag it stands for */ pub tag: Option<Ref> }
#[derive(Serialize, ToSchema)]
pub struct FoundMoments {
    /** The plugin that looks for moments. Without one there is nothing to ask */ pub plugin: Option<String>, pub looking: Looking,
    /** The plugin has another version or other settings than when it last looked */ pub changed: bool,
    /** Why nothing happens while this waits */ #[serde(skip_serializing_if = "Option::is_none")] pub held: Option<crate::admin::Held>, /** All work in the background is paused */ pub paused: bool, /** How many scenes wait before this one */ pub ahead: i64,
    /** How far it is, from 0 to 1 */ pub done: Option<f64>, /** What the plugin says it is doing */ pub note: Option<String>, /** Why it didn't work */ pub error: Option<String>, /** When it last looked */ pub at: Option<i64>,
    /** What waits for an answer, in order */ pub moments: Vec<FoundMoment>,
    /** Tags for the whole scene that wait for one */ pub tags: Vec<FoundTag>,
}
#[derive(Serialize, ToSchema)]
pub struct FoundTag { /** The plugin's own word for it */ pub label: String, /** The tag it is. Without one, adding it makes a tag with this name */ pub tag: Option<Ref>, /** From 0 to 1, if the plugin says */ pub sure: Option<f64> }
/// A found moment with the tags its words stand for. A tag only found on what someone can't see isn't named.
pub fn with_tags(a: &App, c: &Connection, who: &Who, plugin: &str, m: FoundMoment, tag: Option<i64>, more: &str) -> Result<FoundMoment> {
    let named = |t: Option<i64>| t.and_then(|t| Some(Ref { id: t, name: a.index.name(c, &who.viewer, "tags", t)? }));
    let mut all = vec![];
    for label in serde_json::from_str::<Vec<String>>(more)? { let tag = named(c.prepare_cached("SELECT tag_id FROM plugin_labels WHERE plugin=?1 AND label=?2")?.query_row([plugin, &label], |r| r.get(0)).optional()?.flatten()); all.push(MoreWord { label, tag }); }
    Ok(FoundMoment { tag: named(tag), more: all, ..m })
}
fn state(a: &App, who: &Who, scene: i64) -> Result<FoundMoments> {
    let mut f = FoundMoments { plugin: None, looking: Looking::No, changed: false, held: None, paused: false, ahead: 0, done: None, note: None, error: None, at: None, moments: vec![], tags: vec![] };
    let Some((plugin, name, base)) = finder(a)? else { return Ok(f) };
    f.plugin = Some(name);
    let job: Option<(i64, String, Option<String>)> = a.db.read(|c| {
        let file = video(c, scene)?.map(|v| v.id);
        let look: Option<(String, i64)> = c.prepare_cached("SELECT base,at FROM plugin_looks WHERE scene_id=?1 AND plugin=?2 AND file=?3")?.query_row(params![scene, plugin, file], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        // What was found in a file that is gone isn't shown. After a change of settings it is, until it looks again.
        if let Some((b, at)) = look {
            f.at = Some(at);
            if b == base { f.looking = Looking::Done }
            // Empty while it is to look again, and after someone stopped that.
            f.changed = !b.is_empty() && b != base;
            let rows: Vec<(FoundMoment, Option<i64>, String)> = c.prepare_cached("SELECT f.id,f.seconds,f.end_seconds,f.label,f.sure,l.tag_id,f.more FROM plugin_found f LEFT JOIN plugin_labels l ON l.plugin=f.plugin AND l.label=f.label WHERE f.scene_id=?1 AND f.plugin=?2 AND f.state='open' ORDER BY f.seconds,f.id")?
                .query_map(params![scene, plugin], |r| Ok((FoundMoment { id: r.get(0)?, seconds: r.get(1)?, end: r.get(2)?, label: r.get(3)?, sure: r.get(4)?, tag: None, more: vec![] }, r.get(5)?, r.get(6)?)))?.collect::<rusqlite::Result<_>>()?;
            for (m, t, more) in rows { f.moments.push(with_tags(a, c, who, &plugin, m, t, &more)?); }
            let rows: Vec<(String, Option<f64>, Option<i64>)> = c.prepare_cached("SELECT f.label,f.sure,l.tag_id FROM plugin_scene_tags f LEFT JOIN plugin_labels l ON l.plugin=f.plugin AND l.label=f.label WHERE f.scene_id=?1 AND f.plugin=?2 AND f.state='open' ORDER BY f.label COLLATE NOCASE")?
                .query_map(params![scene, plugin], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
            f.tags = rows.into_iter().map(|(label, sure, t)| FoundTag { label, sure, tag: t.and_then(|t| Some(Ref { id: t, name: a.index.name(c, &who.viewer, "tags", t)? })) }).collect();
        }
        Ok(c.prepare_cached("SELECT id,state,error FROM jobs WHERE kind='plugin' AND item=?1 AND options=?2 ORDER BY id DESC LIMIT 1")?.query_row(params![scene, options(&plugin).to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?)
    })?;
    if let Some((id, state, error)) = job {
        match state.as_str() {
            "failed" => { f.looking = Looking::Failed; f.error = error }
            "running" => { f.looking = Looking::Working; if let Some(n) = a.work.now.lock().unwrap().get(&id) { f.done = n.done; f.note = n.note.clone(); } }
            _ => {
                f.looking = Looking::Waiting; f.paused = a.work.settings.lock().unwrap().paused;
                (f.held, f.ahead) = a.db.read(|c| Ok((crate::holds::held(a, c, &plugin)?,
                    c.prepare_cached("SELECT count(*) FROM jobs o JOIN jobs me ON me.id=?1 WHERE o.kind='plugin' AND o.state='waiting' AND o.options=me.options AND (o.priority>me.priority OR o.priority=me.priority AND o.id<me.id)")?.query_row([id], |r| r.get(0))?)))?;
            }
        }
    }
    Ok(f)
}
pub fn options(plugin: &str) -> Value { json!({"plugin": plugin, "kind": MOMENTS}) }
fn seen(a: &App, who: &Who, scene: i64) -> Result<()> { if a.index.can_see(&who.viewer, scene) { Ok(()) } else { Err(Problem::not_found().into()) } }

/// The moments a plugin found in a scene, that wait for an answer
#[utoipa::path(get, path = "/scenes/{id}/found", tag = "Moments", params(("id" = i64, Path)), responses((status = 200, body = FoundMoments)))]
async fn found(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<FoundMoments>> {
    who.must_edit()?;
    blocking(move || { seen(&a, &who, id)?; Ok(Json(state(&a, &who, id)?)) }).await
}

#[derive(Deserialize, utoipa::IntoParams)]
struct Part { #[serde(default)] offset: usize, /** At most 100 */ #[serde(default = "few")] limit: usize, /** With the ids of all those scenes, to go through them */ #[serde(default)] ids: bool }
fn few() -> usize { 12 }
#[derive(Serialize, ToSchema)]
struct FoundInScene { scene: Card, /** How many moments wait there */ found: usize, /** And how many tags for the scene */ tags: usize }
#[derive(Serialize, ToSchema)]
struct FoundWaiting { /** The plugin that found them */ plugin: Option<String>, /** Scenes with some */ total: usize, moments: usize, /** Tags for whole scenes */ tags: usize, /** When it last found some of these */ at: Option<i64>, scenes: Vec<FoundInScene>, /** All of the scenes in this order, if asked for */ ids: Option<Vec<i64>> }
/// The scenes where moments or tags a plugin found wait for an answer, those looked at last first
#[utoipa::path(get, path = "/moments/found", tag = "Moments", params(Part), responses((status = 200, body = FoundWaiting)))]
async fn waiting(State(a): S, who: Who, Query(p): Query<Part>) -> R<Json<FoundWaiting>> {
    who.must_edit()?;
    blocking(move || {
        let Some((plugin, name, _)) = finder(&a)? else { return Ok(Json(FoundWaiting { plugin: None, total: 0, moments: 0, tags: 0, at: None, scenes: vec![], ids: None })) };
        a.db.read(|c| {
            let mut all: HashMap<i64, (usize, usize)> = HashMap::new();
            let mut q = c.prepare_cached("SELECT scene_id,count(*),0 FROM plugin_found WHERE plugin=?1 AND state='open' GROUP BY scene_id UNION ALL SELECT scene_id,0,count(*) FROM plugin_scene_tags WHERE plugin=?1 AND state='open' GROUP BY scene_id")?;
            let mut rows = q.query([&plugin])?;
            while let Some(r) = rows.next()? { let n = all.entry(r.get(0)?).or_default(); n.0 += r.get::<_, i64>(1)? as usize; n.1 += r.get::<_, i64>(2)? as usize; }
            let looked: Vec<(i64, i64)> = if all.is_empty() { vec![] } else { c.prepare_cached("SELECT scene_id,at FROM plugin_looks WHERE plugin=?1 ORDER BY at DESC,scene_id DESC")?.query_map([&plugin], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()? };
            let when: HashMap<i64, i64> = looked.iter().copied().collect();
            let seen = a.index.seen(&who.viewer, looked.into_iter().map(|l| l.0).filter(|s| all.contains_key(s)).collect());
            let part: Vec<i64> = seen.iter().skip(p.offset).take(p.limit.min(100)).copied().collect();
            let mut shown: HashMap<i64, Card> = cards(&a, c, &who, &part)?.into_iter().map(|s| (s.id, s)).collect();
            let scenes = part.iter().filter_map(|s| Some(FoundInScene { scene: shown.remove(s)?, found: all[s].0, tags: all[s].1 })).collect();
            Ok(Json(FoundWaiting { plugin: Some(name), total: seen.len(), moments: seen.iter().map(|s| all[s].0).sum(), tags: seen.iter().map(|s| all[s].1).sum(), at: seen.first().map(|s| when[s]), scenes, ids: p.ids.then_some(seen) }))
        })
    }).await
}

/// Stop the plugin from looking at a scene: at once if it still waits or a worker machine has it, or at its next step. What it found before stays
#[utoipa::path(delete, path = "/scenes/{id}/found/look", tag = "Moments", params(("id" = i64, Path)), responses((status = 204, description = "It stops")))]
async fn stop_look(State(a): S, who: Who, Path(id): Path<i64>) -> R<axum::http::StatusCode> {
    who.must_edit()?;
    blocking(move || {
        seen(&a, &who, id)?;
        let Some((plugin, ..)) = finder(&a)? else { return Ok(axum::http::StatusCode::NO_CONTENT) };
        let options = options(&plugin).to_string();
        let running: Option<i64> = a.db.write(|c| {
            c.execute("DELETE FROM jobs WHERE kind='plugin' AND item=?1 AND options=?2 AND state='waiting'", params![id, options])?;
            let running = c.query_row("SELECT id FROM jobs WHERE kind='plugin' AND item=?1 AND options=?2 AND state='running'", params![id, options], |r| r.get(0)).optional()?;
            if let Some(j) = running { a.work.stops.lock().unwrap().insert(j); }
            Ok(running)
        })?;
        if let Some(j) = running { crate::remote::stop(&a, j)?; }
        a.work.changed();
        Ok(axum::http::StatusCode::NO_CONTENT)
    }).await
}
/// Let the plugin look for moments in a scene's video. It looks again if it did before; what was answered stays answered
#[utoipa::path(post, path = "/scenes/{id}/found/look", tag = "Moments", params(("id" = i64, Path)), responses((status = 200, body = FoundMoments)))]
async fn look(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<FoundMoments>> {
    who.must_edit()?;
    blocking(move || {
        seen(&a, &who, id)?;
        let Some((plugin, ..)) = finder(&a)? else { return Err(Problem::field("id", "No plugin that finds moments is on").into()) };
        if a.db.read(|c| video(c, id))?.is_none() { return Err(Problem::field("id", "The scene has no video to look at").into()); }
        a.db.write(|c| {
            let busy = c.prepare_cached("SELECT 1 FROM jobs WHERE kind='plugin' AND item=?1 AND options=?2 AND state='running'")?.exists(params![id, options(&plugin).to_string()])?;
            if busy { return Ok(()) }
            // An empty fingerprint: what it found stays on the page, and the job knows it has to look.
            c.execute("UPDATE plugin_looks SET base='' WHERE scene_id=?1 AND plugin=?2", params![id, plugin])?;
            work::add(c, &work::NewJob { kind: "plugin", item: id, options: options(&plugin), priority: 60, delay_s: 0 })?;
            Ok(())
        })?;
        a.work.changed();
        Ok(Json(state(&a, &who, id)?))
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"add": [4, 5], "refuse": [6]}))]
struct Answer { /** Make these moments */ #[serde(default)] add: Vec<i64>, /** Not these: they aren't proposed again */ #[serde(default)] refuse: Vec<i64>, /** Your run from an answer before, to keep several scenes together. One that was undone starts anew */ #[serde(default)] run: Option<i64>, /** Corrections to moments that are added, by their id */ #[serde(default)] change: BTreeMap<i64, crate::moments::MomentEdit>, /** Take back a no */ #[serde(default)] reopen: Vec<i64>, /** Take back a yes from `run`: these moments go away and are proposed again, also if they were changed since */ #[serde(default)] take_back: Vec<i64>,
    /** The same for tags of the whole scene, by their labels */ #[serde(default)] add_tags: Vec<String>, #[serde(default)] refuse_tags: Vec<String>, #[serde(default)] reopen_tags: Vec<String> }
#[derive(Serialize, ToSchema)]
struct Answered { /** For `/runs/{id}/undo`, if any were added */ run: Option<i64>, /** Moments */ added: usize, tags: usize, found: FoundMoments }
/// Add found moments to the scene, or say no to them
#[utoipa::path(post, path = "/scenes/{id}/found", tag = "Moments", params(("id" = i64, Path)), request_body = Answer, responses((status = 200, body = Answered)))]
async fn answer(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<Answer>) -> R<Json<Answered>> {
    who.must_edit()?;
    blocking(move || {
        seen(&a, &who, id)?;
        let plugin = finder(&a)?.map(|f| f.0).unwrap_or_default();
        let mut better = HashMap::new();
        for (f, m) in &b.change {
            let (title, tags) = crate::moments::checked(&a, &who, id, m)?;
            better.insert(*f, Better { seconds: m.seconds, end: m.end, title: title.map(str::to_owned), tags });
        }
        let (took, gone) = a.db.write(|c| {
            let run = b.run.map(|r| c.prepare_cached("SELECT id FROM runs WHERE id=?1 AND person_id=?2 AND what=?3 AND undone_at IS NULL")?.query_row(params![r, who.id, WHAT], |r| r.get(0)).optional()).transpose()?.flatten();
            let took = take(c, Some(who.id), &plugin, id, &b.add, &b.add_tags, run, &better)?;
            for (list, from, to) in [(&b.refuse, "open", "refused"), (&b.reopen, "refused", "open")] {
                for f in list { c.execute("UPDATE plugin_found SET state=?5 WHERE id=?1 AND scene_id=?2 AND plugin=?3 AND state=?4", params![f, id, plugin, from, to])?; }
            }
            for (list, from, to) in [(&b.refuse_tags, "open", "refused"), (&b.reopen_tags, "refused", "open")] {
                for f in list { c.execute("UPDATE plugin_scene_tags SET state=?5 WHERE scene_id=?1 AND plugin=?2 AND label=?3 AND state=?4", params![id, plugin, f, from, to])?; }
            }
            let mut gone = false;
            if let (Some(run), false) = (run, b.take_back.is_empty()) {
                gone = !undo_some(c, run, |s, f| s == id && f.is_some_and(|f| b.take_back.contains(&f)), true)?.is_empty();
                // With nothing left in it there is nothing to undo there any more.
                if !c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1")?.exists([run])? { c.execute("UPDATE runs SET undone_at=?2 WHERE id=?1", [run, now()])?; }
            }
            Ok((took, gone))
        })?;
        if gone { a.library_changed(&[id])?; }
        if took.run.is_some() { a.work.changed(); if took.made { a.names_changed()?; } else { a.library_changed(&[id])?; } }
        Ok(Json(Answered { run: took.run, added: took.moments, tags: took.tags, found: state(&a, &who, id)? }))
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"words": {"Somersault": null}, "added": true}))]
struct GiveTags { /** Tag ids by the plugin's word. `null` makes a tag with the word as its name */ words: BTreeMap<String, Option<i64>>,
    /** Also give them to moments that were added with only the word as their title */ #[serde(default)] added: bool, /** Change nothing, only count those */ #[serde(default)] count: bool }
#[derive(Serialize, ToSchema)]
struct GaveTags { /** For `/runs/{id}/undo`, if a tag was made */ run: Option<i64>, /** Moments added before, without a tag, for these words */ before: usize }
/// Give words of the plugin that finds moments a tag. Only words without one: an administrator changes the others
#[utoipa::path(post, path = "/moments/found/tags", tag = "Moments", request_body = GiveTags, responses((status = 200, body = GaveTags)))]
async fn give_tags(State(a): S, who: Who, Json(b): Json<GiveTags>) -> R<Json<GaveTags>> {
    who.must_edit()?;
    blocking(move || {
        let Some((plugin, name, _)) = finder(&a)? else { return Err(Problem::field("words", "No plugin that finds moments is on").into()) };
        if a.db.read(|c| Ok(b.words.values().flatten().any(|t| a.index.name(c, &who.viewer, "tags", *t).is_none())))? { return Err(Problem::field("words", "no such tag").into()); }
        // Those it added whose title is still its word, and that nobody gave a tag.
        let bare = |c: &Connection, word: &str| -> Result<Vec<(i64, i64)>> {
            Ok(c.prepare_cached("SELECT m.id,m.scene_id FROM changes h JOIN markers m ON m.id=h.item JOIN plugin_found f ON f.id=json_extract(h.after,'$.found') WHERE h.kind='moment' AND h.field='found' AND f.plugin=?1 AND f.label=?2 AND m.tag_id IS NULL AND m.title=?2")?
                .query_map([&plugin, word], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
        };
        if b.count { return Ok(Json(GaveTags { run: None, before: a.db.read(|c| b.words.keys().map(|w| Ok(bare(c, w)?.len())).sum::<Result<usize>>())? })); }
        let (run, before, scenes) = a.db.write(|c| {
            let (mut run, mut before, mut scenes) = (None, 0, vec![]);
            for (word, tag) in &b.words {
                let free = c.prepare_cached("SELECT 1 FROM plugin_labels WHERE plugin=?1 AND label=?2 AND tag_id IS NULL")?.exists([&plugin, word])?;
                if !free { return Err(Problem::field("words", format!("{word} has a tag already, or {name} never said it")).into()); }
                let tag = match tag {
                    Some(t) => *t,
                    None => match c.prepare_cached("SELECT id FROM tags WHERE name=?1 COLLATE NOCASE")?.query_row([word], |r| r.get(0)).optional()? {
                        Some(t) => t,
                        None => {
                            c.execute("INSERT INTO tags(name,created_at,updated_at) VALUES(?1,?2,?2)", params![word, now()])?;
                            let (t, id) = (c.last_insert_rowid(), match run { Some(r) => r, None => *run.insert(lookup::new_run(c, Some(who.id), "Make tags for found moments")?) });
                            lookup::Run { c, id, from: &plugin }.note("tag", t, "made", &Value::Null, &json!(word))?;
                            t
                        }
                    },
                };
                c.execute("UPDATE plugin_labels SET tag_id=?3 WHERE plugin=?1 AND label=?2", params![plugin, word, tag])?;
                if !b.added { continue }
                let named: String = c.query_row("SELECT name FROM tags WHERE id=?1", [tag], |r| r.get(0))?;
                for (m, scene) in bare(c, word)? {
                    c.execute("UPDATE markers SET tag_id=?2,title=NULL,tags_after_run=(SELECT coalesce(max(id),0) FROM runs) WHERE id=?1", [m, tag])?;
                    // Undoing the run that added it still takes it away.
                    c.execute("UPDATE changes SET after=json_set(after,'$.tag',?2,'$.title',NULL,'$.name',?3) WHERE kind='moment' AND field='found' AND item=?1", params![m, tag, named])?;
                    before += 1; if !scenes.contains(&scene) { scenes.push(scene); }
                }
            }
            Ok((run, before, scenes))
        })?;
        if run.is_some() { a.names_changed()?; } else if !scenes.is_empty() { a.library_changed(&scenes)?; }
        Ok(Json(GaveTags { run, before }))
    }).await
}

#[derive(Serialize, ToSchema)]
struct Label { label: String, /** The tag its moments get */ tag: Option<Ref> }
fn label_list(a: &App, who: &Who, plugin: &str) -> Result<Vec<Label>> {
    a.db.read(|c| {
        let rows: Vec<(String, Option<i64>)> = c.prepare_cached("SELECT label,tag_id FROM plugin_labels WHERE plugin=?1 ORDER BY label COLLATE NOCASE")?.query_map([plugin], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows.into_iter().map(|(label, t)| Label { label, tag: t.and_then(|t| Some(Ref { id: t, name: a.index.name(c, &who.viewer, "tags", t)? })) }).collect())
    })
}
fn known(a: &App, plugin: &str) -> Result<()> { if a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM plugins WHERE id=?1")?.exists([plugin])?))? { Ok(()) } else { Err(Problem::not_found().into()) } }
/// The labels a plugin has used for moments, and the tag each stands for
#[utoipa::path(get, path = "/plugins/{id}/labels", tag = "Plugins", params(("id" = String, Path)), responses((status = 200, body = Vec<Label>)))]
async fn labels(State(a): S, who: Who, Path(id): Path<String>) -> R<Json<Vec<Label>>> {
    who.must_administer()?;
    blocking(move || { known(&a, &id)?; Ok(Json(label_list(&a, &who, &id)?)) }).await
}
/// Choose which tag a plugin's label stands for. Moments added before keep theirs
#[utoipa::path(put, path = "/plugins/{id}/labels", tag = "Plugins", params(("id" = String, Path)), request_body(content = BTreeMap<String, Option<i64>>, description = "Tag ids by label; `null` for none. Labels left out stay as they are", example = json!({"Long jump": 3})), responses((status = 200, body = Vec<Label>)))]
async fn set_labels(State(a): S, who: Who, Path(id): Path<String>, Json(b): Json<BTreeMap<String, Option<i64>>>) -> R<Json<Vec<Label>>> {
    who.must_administer()?;
    blocking(move || {
        known(&a, &id)?;
        if a.db.read(|c| Ok(b.values().flatten().any(|t| a.index.name(c, &who.viewer, "tags", *t).is_none())))? { return Err(Problem::field("labels", "no such tag").into()); }
        a.db.write(|c| {
            for (label, tag) in &b {
                if c.execute("UPDATE plugin_labels SET tag_id=?3 WHERE plugin=?1 AND label=?2", params![id, label, tag])? == 0 { return Err(Problem::field("labels", format!("It has no label {label}")).into()); }
            }
            Ok(())
        })?;
        Ok(Json(label_list(&a, &who, &id)?))
    }).await
}
