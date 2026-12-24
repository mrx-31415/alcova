//! Moments plugins found in a scene's video (docs/v1/plugin-split.md). They are proposals: someone who may edit adds
//! them, as one run that can be undone, or says no. What was answered isn't proposed again.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::db::now;
use crate::plugins::{self, Input, Prepared};
use crate::problem::{Json, Path, Problem, Query, R};
use crate::scenes::{Card, Ref, cards};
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

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(found, answer)).routes(routes!(look)).routes(routes!(waiting)).routes(routes!(labels, set_labels)) }

// The kind ----------------------------------------------------------------------------------------

pub struct Video { path: std::path::PathBuf, pub id: String, bytes: u64, pub length: f64 }
/// The scene's file as it is now. None without one that is there, or of unknown length.
pub fn video(c: &Connection, scene: i64) -> Result<Option<Video>> {
    let row: Option<(String, i64, i64, i64, Option<f64>)> = c.prepare_cached(&format!("SELECT {},f.id,f.size,f.mtime_ns,f.duration FROM scenes s JOIN files f ON f.id=s.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE s.id=?1 AND f.missing_since IS NULL", crate::scenes::PATH))?
        .query_row([scene], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional()?;
    Ok(row.and_then(|(path, id, size, mtime, length)| Some(Video {
        path: path.into(), id: format!("file{id}x{size}x{mtime}"), bytes: size as u64, length: length.filter(|l| *l > 0.0)?,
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
    let fields = json!({"kind": MOMENTS, "length": v.length}).as_object().cloned().unwrap_or_default();
    let ctx = json!({"file": v.id, "base": base, "length": v.length});
    Ok(Some(Prepared { plugin: id, m, fields, files: vec![Input { name: "video".into(), path: v.path, hash: v.id, bytes: v.bytes }], settings, ctx }))
}

/// One moment, as a plugin says it.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Said { pub label: String, pub start: f64, #[serde(default)] pub end: Option<f64>, #[serde(default)] pub sure: Option<f64> }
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
        ensure!(within(s.start), "It found a moment at {} seconds, outside the video", s.start);
        ensure!(s.end.is_none_or(|e| within(e) && e > s.start), "It found a moment that ends before it starts, or after the video");
        ensure!(s.sure.is_none_or(|x| (0.0..=1.0).contains(&x)), "How sure it is must be between 0 and 1");
        Ok(s)
    }).collect()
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
    let (said, seen) = (check(result, length)?, tracks::check(result, length)?);
    a.db.write(|c| {
        // Replaced while the plugin looked at it: what it found is about another video.
        if video(c, scene)?.map(|v| v.id).as_deref() != ctx["file"].as_str() { bail!("The file changed while the plugin looked at it") }
        c.execute("DELETE FROM plugin_found WHERE scene_id=?1 AND plugin=?2 AND state='open'", params![scene, plugin])?;
        let mut n = 0;
        for s in &said {
            let tag = tag_of(c, plugin, &s.label)?;
            let answered = c.prepare_cached("SELECT 1 FROM plugin_found WHERE scene_id=?1 AND plugin=?2 AND label=?3 AND abs(seconds-?4)<=?5")?.exists(params![scene, plugin, s.label, s.start, NEAR])?;
            let there = c.prepare_cached("SELECT 1 FROM markers m WHERE m.scene_id=?1 AND abs(m.seconds-?3)<=?4 AND (m.tag_id=?2 OR EXISTS(SELECT 1 FROM marker_tags t WHERE t.marker_id=m.id AND t.tag_id=?2))")?.exists(params![scene, tag, s.start, NEAR])?;
            if answered || there { continue }
            c.prepare_cached("INSERT INTO plugin_found(scene_id,plugin,label,seconds,end_seconds,sure,at) VALUES(?1,?2,?3,?4,?5,?6,?7)")?.execute(params![scene, plugin, s.label, s.start, s.end, s.sure, now()])?;
            n += 1;
        }
        tracks::keep(c, plugin, scene, ctx["file"].as_str().unwrap_or_default(), seen.as_ref())?;
        c.execute("INSERT OR REPLACE INTO plugin_looks VALUES(?1,?2,?3,?4,?5,?6)", params![scene, plugin, ctx["file"].as_str(), ctx["base"].as_str(), n, now()])?;
        Ok(())
    })
}

// Undo --------------------------------------------------------------------------------------------

/// The scenes a run added found moments to.
pub fn scenes_of(c: &Connection, run: i64) -> Result<Vec<i64>> {
    Ok(c.prepare_cached("SELECT DISTINCT json_extract(after,'$.scene') FROM changes WHERE run_id=?1 AND kind='moment' AND field='found'")?.query_map([run], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}
/// What a run added to a scene, in words.
pub fn names_of(c: &Connection, run: i64, scene: i64) -> Result<Vec<String>> {
    let all: Vec<(String, f64)> = c.prepare_cached("SELECT json_extract(after,'$.name'),json_extract(after,'$.seconds') FROM changes WHERE run_id=?1 AND kind='moment' AND field='found' AND json_extract(after,'$.scene')=?2 ORDER BY 2")?
        .query_map([run, scene], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    Ok(all.into_iter().map(|(n, t)| { let t = t as i64; format!("{n} at {}:{:02}", t / 60, t % 60) }).collect())
}
fn as_saved(c: &Connection, id: i64) -> Result<Option<Value>> {
    let row = c.prepare_cached("SELECT scene_id,seconds,end_seconds,title,tag_id FROM markers WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM marker_tags WHERE marker_id=?1)")?
        .query_row([id], |r| Ok(json!({"scene": r.get::<_, i64>(0)?, "seconds": r.get::<_, f64>(1)?, "end": r.get::<_, Option<f64>>(2)?, "title": r.get::<_, Option<String>>(3)?, "tag": r.get::<_, Option<i64>>(4)?}))).optional()?;
    Ok(row)
}
/// Takes away the moments a run added, and proposes them again. One that someone changed since is theirs and stays.
pub fn undo(c: &Connection, run: i64, only: Option<&[i64]>) -> Result<Vec<i64>> {
    let all: Vec<(i64, String)> = c.prepare("SELECT item,after FROM changes WHERE run_id=?1 AND kind='moment' AND field='found'")?.query_map([run], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut touched = vec![];
    for (id, after) in all {
        let was: Value = serde_json::from_str(&after)?;
        let scene = was["scene"].as_i64().unwrap_or_default();
        if only.is_some_and(|o| !o.contains(&scene)) { continue }
        if as_saved(c, id)?.is_some_and(|is| ["scene", "seconds", "end", "title", "tag"].iter().all(|k| is[k] == was[k])) {
            c.execute("DELETE FROM markers WHERE id=?1", [id])?;
            c.execute("UPDATE plugin_found SET state='open' WHERE id=?1 AND state='added'", [was["found"].as_i64()])?;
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
}
#[derive(Serialize, ToSchema)]
pub struct FoundMoments {
    /** The plugin that looks for moments. Without one there is nothing to ask */ pub plugin: Option<String>, pub looking: Looking,
    /** How far it is, from 0 to 1 */ pub done: Option<f64>, /** What the plugin says it is doing */ pub note: Option<String>, /** Why it didn't work */ pub error: Option<String>, /** When it last looked */ pub at: Option<i64>,
    /** What waits for an answer, in order */ pub moments: Vec<FoundMoment>,
}
fn state(a: &App, who: &Who, scene: i64) -> Result<FoundMoments> {
    let mut f = FoundMoments { plugin: None, looking: Looking::No, done: None, note: None, error: None, at: None, moments: vec![] };
    let Some((plugin, name, base)) = finder(a)? else { return Ok(f) };
    f.plugin = Some(name);
    let job: Option<(i64, String, Option<String>)> = a.db.read(|c| {
        let file = video(c, scene)?.map(|v| v.id);
        let look: Option<(String, i64)> = c.prepare_cached("SELECT base,at FROM plugin_looks WHERE scene_id=?1 AND plugin=?2 AND file=?3")?.query_row(params![scene, plugin, file], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        // What was found in a file that is gone isn't shown. After a change of settings it is, until it looks again.
        if let Some((b, at)) = look {
            f.at = Some(at);
            if b == base { f.looking = Looking::Done }
            let rows: Vec<(FoundMoment, Option<i64>)> = c.prepare_cached("SELECT f.id,f.seconds,f.end_seconds,f.label,f.sure,l.tag_id FROM plugin_found f LEFT JOIN plugin_labels l ON l.plugin=f.plugin AND l.label=f.label WHERE f.scene_id=?1 AND f.plugin=?2 AND f.state='open' ORDER BY f.seconds,f.id")?
                .query_map(params![scene, plugin], |r| Ok((FoundMoment { id: r.get(0)?, seconds: r.get(1)?, end: r.get(2)?, label: r.get(3)?, sure: r.get(4)?, tag: None }, r.get(5)?)))?.collect::<rusqlite::Result<_>>()?;
            // A tag only found on what someone can't see isn't named.
            f.moments = rows.into_iter().map(|(m, t)| FoundMoment { tag: t.and_then(|t| Some(Ref { id: t, name: a.index.name(c, &who.viewer, "tags", t)? })), ..m }).collect();
        }
        Ok(c.prepare_cached("SELECT id,state,error FROM jobs WHERE kind='plugin' AND item=?1 AND options=?2 ORDER BY id DESC LIMIT 1")?.query_row(params![scene, options(&plugin).to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?)
    })?;
    if let Some((id, state, error)) = job {
        match state.as_str() {
            "failed" => { f.looking = Looking::Failed; f.error = error }
            "running" => { f.looking = Looking::Working; if let Some(n) = a.work.now.lock().unwrap().get(&id) { f.done = n.done; f.note = n.note.clone(); } }
            _ => f.looking = Looking::Waiting,
        }
    }
    Ok(f)
}
fn options(plugin: &str) -> Value { json!({"plugin": plugin, "kind": MOMENTS}) }
fn seen(a: &App, who: &Who, scene: i64) -> Result<()> { if a.index.can_see(&who.viewer, scene) { Ok(()) } else { Err(Problem::not_found().into()) } }

/// The moments a plugin found in a scene, that wait for an answer
#[utoipa::path(get, path = "/scenes/{id}/found", tag = "Moments", params(("id" = i64, Path)), responses((status = 200, body = FoundMoments)))]
async fn found(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<FoundMoments>> {
    who.must_edit()?;
    blocking(move || { seen(&a, &who, id)?; Ok(Json(state(&a, &who, id)?)) }).await
}

#[derive(Deserialize, utoipa::IntoParams)]
struct Part { #[serde(default)] offset: usize, /** At most 100 */ #[serde(default = "few")] limit: usize }
fn few() -> usize { 12 }
#[derive(Serialize, ToSchema)]
struct FoundInScene { scene: Card, /** How many moments wait there */ found: usize }
#[derive(Serialize, ToSchema)]
struct FoundWaiting { /** The plugin that found them */ plugin: Option<String>, /** Scenes with some */ total: usize, moments: usize, scenes: Vec<FoundInScene> }
/// The scenes where moments a plugin found wait for an answer, those looked at last first
#[utoipa::path(get, path = "/moments/found", tag = "Moments", params(Part), responses((status = 200, body = FoundWaiting)))]
async fn waiting(State(a): S, who: Who, Query(p): Query<Part>) -> R<Json<FoundWaiting>> {
    who.must_edit()?;
    blocking(move || {
        let Some((plugin, name, _)) = finder(&a)? else { return Ok(Json(FoundWaiting { plugin: None, total: 0, moments: 0, scenes: vec![] })) };
        a.db.read(|c| {
            let all: HashMap<i64, usize> = c.prepare_cached("SELECT scene_id,count(*) FROM plugin_found WHERE plugin=?1 AND state='open' GROUP BY scene_id")?.query_map([&plugin], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))?.collect::<rusqlite::Result<_>>()?;
            let looked: Vec<i64> = if all.is_empty() { vec![] } else { c.prepare_cached("SELECT scene_id FROM plugin_looks WHERE plugin=?1 AND found>0 ORDER BY at DESC,scene_id DESC")?.query_map([&plugin], |r| r.get(0))?.collect::<rusqlite::Result<_>>()? };
            let seen = a.index.seen(&who.viewer, looked.into_iter().filter(|s| all.contains_key(s)).collect());
            let part: Vec<i64> = seen.iter().skip(p.offset).take(p.limit.min(100)).copied().collect();
            let mut shown: HashMap<i64, Card> = cards(&a, c, &who, &part)?.into_iter().map(|s| (s.id, s)).collect();
            let scenes = part.iter().filter_map(|s| Some(FoundInScene { scene: shown.remove(s)?, found: all[s] })).collect();
            Ok(Json(FoundWaiting { plugin: Some(name), total: seen.len(), moments: seen.iter().map(|s| all[s]).sum(), scenes }))
        })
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
struct Answer { /** Make these moments */ #[serde(default)] add: Vec<i64>, /** Not these: they aren't proposed again */ #[serde(default)] refuse: Vec<i64>, /** Take back a no */ #[serde(default)] reopen: Vec<i64> }
#[derive(Serialize, ToSchema)]
struct Answered { /** For `/runs/{id}/undo`, if any were added */ run: Option<i64>, added: usize, found: FoundMoments }
/// Add found moments to the scene, or say no to them
#[utoipa::path(post, path = "/scenes/{id}/found", tag = "Moments", params(("id" = i64, Path)), request_body = Answer, responses((status = 200, body = Answered)))]
async fn answer(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<Answer>) -> R<Json<Answered>> {
    who.must_edit()?;
    blocking(move || {
        seen(&a, &who, id)?;
        let plugin = finder(&a)?.map(|f| f.0).unwrap_or_default();
        let (run, added) = a.db.write(|c| {
            let mut run = None;
            let mut done = std::collections::BTreeSet::new();
            for f in b.add.iter().filter(|f| done.insert(**f)) {
                // Answered meanwhile, by someone else or in another window: nothing is added twice.
                let row: Option<(String, f64, Option<f64>)> = c.prepare_cached("UPDATE plugin_found SET state='added' WHERE id=?1 AND scene_id=?2 AND plugin=?3 AND state='open' RETURNING label,seconds,end_seconds")?
                    .query_row(params![f, id, plugin], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
                let Some((label, seconds, end)) = row else { return Err(Problem::field("add", "It isn't waiting for an answer any more").into()) };
                let tag = tag_of(c, &plugin, &label)?;
                let title = tag.is_none().then_some(&label);
                c.execute("INSERT INTO markers(scene_id,seconds,end_seconds,title,tag_id,created_at) VALUES(?1,?2,?3,?4,?5,?6)", params![id, seconds, end, title, tag, now()])?;
                let marker = c.last_insert_rowid();
                let r = match run { Some(r) => r, None => *run.insert(lookup::new_run(c, Some(who.id), WHAT)?) };
                let name = match tag { Some(t) => c.query_row("SELECT name FROM tags WHERE id=?1", [t], |r| r.get(0))?, None => label.clone() };
                let after = json!({"scene": id, "seconds": seconds, "end": end, "title": title, "tag": tag, "name": name, "found": f});
                lookup::Run { c, id: r, from: &plugin }.note("moment", marker, "found", &Value::Null, &after)?;
            }
            for (list, from, to) in [(&b.refuse, "open", "refused"), (&b.reopen, "refused", "open")] {
                for f in list { c.execute("UPDATE plugin_found SET state=?5 WHERE id=?1 AND scene_id=?2 AND plugin=?3 AND state=?4", params![f, id, plugin, from, to])?; }
            }
            if run.is_some() { work::add(c, &work::pictures(id, 20))?; }
            Ok((run, done.len()))
        })?;
        if run.is_some() { a.work.changed(); a.library_changed(&[id])?; }
        Ok(Json(Answered { run, added, found: state(&a, &who, id)? }))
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
