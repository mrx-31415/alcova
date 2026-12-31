//! Making the vectors of many scenes (docs/v1/visual-index.md). It is the last thing the server does, and it stops
//! taking new videos while someone plays one. Starting it again passes over what is there, so stopping loses nothing.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::collections::{self, Which};
use crate::found::{self, Video};
use crate::plugins::{self, Manifest};
use crate::problem::{Json, Problem, Query, R};
use crate::scenes::SceneQuery;
use crate::visual::{self, KIND, SPACING};
use crate::{App, disk, work};
use anyhow::Result;
use axum::extract::State;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(state, start, stop)) }

/// After everything else, also a plugin that looks for moments.
const PRIORITY: i64 = 2;
/// After so many failures in a row something else is wrong than the videos, such as a disk that is off.
const IN_A_ROW: u32 = 5;
const REST_S: i64 = 15 * 60;
/// The jobs of one plugin that make vectors.
const MINE: &str = "kind='plugin' AND json_extract(options,'$.plugin')=?1 AND json_extract(options,'$.kind')='frame-embeddings'";

/// A job ended. Called while its row is written, so what it does to the others counts together with it.
pub fn ended(a: &App, c: &Connection, plugin: &str, well: bool) -> Result<()> {
    let mut all = a.visual.failed.lock().unwrap();
    let n = all.entry(plugin.to_string()).or_default();
    if well { *n = 0; return Ok(()) }
    *n += 1;
    if *n < IN_A_ROW { return Ok(()) }
    *n = 0;
    tracing::warn!("{plugin} failed {IN_A_ROW} times in a row, so it goes on in {} minutes", REST_S / 60);
    c.execute(&format!("UPDATE jobs SET run_after=max(run_after,?2) WHERE state='waiting' AND {MINE}"), params![plugin, crate::db::now() + REST_S])?;
    Ok(())
}

// Which machine -----------------------------------------------------------------------------------

/// The folders of the library a machine reads by itself, as far as it is known.
pub fn reach(a: &App, worker: i64, name: &str) -> BTreeMap<String, String> {
    let said = a.machines.lock().unwrap().get(&worker).map(|s| s.folders.clone()).unwrap_or_default();
    crate::wake::folders(&a.data, name).into_iter().filter(|(_, there)| said.get(there) != Some(&false)).collect()
}
/// Whether a machine that reads these folders may take this job: a video is only copied there if someone said so.
pub fn may_take(c: &Connection, scene: i64, options: &Value, reach: &BTreeMap<String, String>) -> Result<bool> {
    if plugins::kind_of(options) != KIND || options["copy"] == true { return Ok(true) }
    // One without a video goes on, to fail with the reason.
    Ok(found::video(c, scene)?.is_none_or(|v| crate::wake::there(reach, v.path()).is_some()))
}

// Requests ----------------------------------------------------------------------------------------

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"plugin": "example-embeddings", "scenes": [4, 5], "count": true}))]
struct IndexMany {
    /** The plugin that makes the vectors */ plugin: String,
    /** These, in this order */ #[serde(default)] scenes: Vec<i64>,
    /** Or everything this finds, as for `/scenes/query`, in its order. `offset` and `limit` don't count */ #[serde(default)] query: Option<SceneQuery>,
    /** Or the scenes of a collection */ #[serde(default)] collection: Option<i64>,
    /** A frame for every so many seconds, 1 to 600. Another number than before makes them all again */ #[serde(default = "spacing")] #[schema(minimum = 1, maximum = 600)] spacing: i64,
    /** Only the first this many of those that need it, passing over the ones that wait already */ #[serde(default)] #[schema(minimum = 1)] limit: Option<usize>,
    /** Videos may be copied to machines that can't read them from a folder of their own. That can be a lot of traffic */ #[serde(default)] copy: bool,
    /** Only say how many it would be, and how much room they take */ #[serde(default)] count: bool,
}
fn spacing() -> i64 { SPACING }
#[derive(Serialize, ToSchema)]
struct Indexing {
    #[schema(example = "example-embeddings")] plugin: String, name: String,
    /** Scenes that wait or are being looked at */ left: usize,
    /** Scenes that didn't work after a few tries. Asking for them again tries them again */ failed: usize,
    /** What went wrong last, of those that wait or failed */ error: Option<String>,
    /** After several failures in a row it goes on at this time (Unix seconds), or at once when more is asked for */ rests_until: Option<i64>,
    /** It takes no new video while someone plays one */ playing: bool,
    /** All background work is paused */ paused: bool,
    /** Room left where Alcova keeps its data. It stops before the last 5 GB */ free: u64,
}
#[derive(Serialize, ToSchema)]
struct IndexStarted {
    /** How many of the scenes asked for are, or would be, added */ queued: usize,
    /** About how much room their vectors take */ bytes: u64,
    /** How many have their vectors already, and are left out */ indexed: usize,
    /** How many have no video to look at */ without: usize,
    /** How many are left out because no machine of the plugin reads them from a folder of its own. `copy` adds them */ far: usize,
    /** Bytes of the videos that would be copied to a machine */ copied: u64,
    now: Indexing,
}
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct OfPlugin { /** The plugin that makes the vectors */ plugin: String }

fn maker(a: &App, id: &str) -> Result<Manifest> {
    if !plugins::plain_name(id) { return Err(Problem::field("plugin", "No such plugin is on").into()) }
    Ok(plugins::working(a, id, KIND)?.ok_or_else(|| Problem::field("plugin", "No such plugin is on, or it doesn't make vectors"))?.0)
}
struct Row { id: i64, item: i64, state: String, run_after: i64, error: Option<String> }
/// The jobs about scenes this person sees: what else there is, isn't theirs to know or to stop.
fn jobs(a: &App, who: &Who, plugin: &str) -> Result<Vec<Row>> {
    let all: Vec<Row> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT id,item,state,run_after,error FROM jobs WHERE {MINE}"))?.query_map([plugin], |r| Ok(Row { id: r.get(0)?, item: r.get(1)?, state: r.get(2)?, run_after: r.get(3)?, error: r.get(4)? }))?.collect::<rusqlite::Result<_>>()?))?;
    let seen: HashSet<i64> = a.index.seen(&who.viewer, all.iter().map(|j| j.item).collect()).into_iter().collect();
    Ok(all.into_iter().filter(|j| seen.contains(&j.item)).collect())
}
fn now(a: &App, who: &Who, m: &Manifest) -> Result<Indexing> {
    let l = jobs(a, who, &m.id)?;
    let t = crate::db::now();
    // Resting is when all of them wait for later.
    let next = l.iter().filter(|j| j.state != "failed").map(|j| if j.state == "waiting" { j.run_after } else { 0 }).min();
    Ok(Indexing {
        plugin: m.id.clone(), name: m.name.clone(), left: l.iter().filter(|j| j.state != "failed").count(), failed: l.iter().filter(|j| j.state == "failed").count(),
        error: l.iter().rev().find_map(|j| j.error.clone()), rests_until: next.filter(|n| *n > t), playing: work::playing(a), paused: a.work.settings().paused, free: disk::free(&a.data)?,
    })
}

/// The plugins that make vectors, and how far each is
#[utoipa::path(get, path = "/visual/indexing", tag = "Frames", responses((status = 200, body = Vec<Indexing>)))]
async fn state(State(a): S, who: Who) -> R<Json<Vec<Indexing>>> {
    who.must_edit()?;
    blocking(move || {
        let ids: Vec<String> = a.db.read(|c| Ok(c.prepare_cached("SELECT id FROM plugins WHERE state='on' AND EXISTS(SELECT 1 FROM json_each(granted,'$.adds') WHERE value=?1) ORDER BY id")?.query_map([KIND], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
        let mut l = vec![];
        for id in ids { if let Some((m, ..)) = plugins::working(&a, &id, KIND)? { l.push(now(&a, &who, &m)?); } }
        Ok(Json(l))
    }).await
}

/// Where a plugin runs, and the folders its machines read.
pub struct Places { place: String, reaches: Vec<BTreeMap<String, String>> }
pub fn places(a: &App, plugin: &str) -> Result<Places> {
    let (place, machines): (String, Vec<(i64, String)>) = a.db.read(|c| Ok((c.query_row("SELECT place FROM plugins WHERE id=?1", [plugin], |r| r.get(0))?,
        c.prepare("SELECT w.id,w.name FROM plugin_workers p JOIN workers w ON w.id=p.worker WHERE p.plugin=?1")?.query_map([plugin], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)))?;
    Ok(Places { place, reaches: machines.iter().map(|(id, name)| reach(a, *id, name)).collect() })
}
impl Places {
    fn direct(&self, v: &Video) -> bool { self.reaches.iter().any(|r| crate::wake::there(r, v.path()).is_some()) }
    /// The options of a job about this video that copies it nowhere. None if nothing can do it then.
    pub fn options(&self, plugin: &str, spacing: i64, v: &Video) -> Option<Value> {
        let mut o = visual::options(plugin, spacing, false);
        if self.place == "here" || self.direct(v) { return Some(o) }
        // Only on the server: no machine reads it.
        (self.place == "either").then(|| { o["here"] = json!(true); o })
    }
}
/// Let a plugin make the vectors of many scenes, after everything else there is to do
#[utoipa::path(post, path = "/visual/indexing", tag = "Frames", request_body = IndexMany, responses((status = 200, body = IndexStarted)))]
async fn start(State(a): S, who: Who, Json(b): Json<IndexMany>) -> R<Json<IndexStarted>> {
    who.must_edit()?;
    if !(1..=600).contains(&b.spacing) { return Err(Problem::field("spacing", "1 to 600 seconds")) }
    blocking(move || {
        let m = maker(&a, &b.plugin)?;
        let Some(profile) = m.profile.clone() else { return Err(Problem::field("plugin", "It has no profile").into()) };
        let all = match b.collection {
            Some(k) => a.index.seen(&who.viewer, a.db.read(|c| collections::all_in(c, k))?),
            // A whole library is fine here, unlike where people choose scenes to change.
            None => match &b.query { Some(q) => a.db.read(|c| crate::scenes::ids(&a, c, &who, q))?.to_vec(), None => collections::chosen(&a, &who, Which { scenes: b.scenes, query: None })? },
        };
        let places = places(&a, &m.id)?;
        let busy: HashMap<i64, bool> = jobs(&a, &who, &m.id)?.into_iter().filter(|j| j.state != "failed").map(|j| (j.item, j.state == "running")).collect();
        let (mut go, mut had, mut bytes, mut copied) = (vec![], HashSet::new(), 0, 0);
        let (mut indexed, mut without, mut far) = (0, 0, 0);
        a.db.read(|c| {
            for &s in all.iter().filter(|s| had.insert(**s)) {
                if b.limit.is_some_and(|l| go.len() >= l) { break }
                let Some(v) = found::video(c, s)? else { without += 1; continue };
                if visual::has(c, &m.id, &profile, &v, b.spacing)? { indexed += 1; continue }
                if busy.get(&s) == Some(&true) || b.limit.is_some() && busy.contains_key(&s) { continue }
                let options = if b.copy { visual::options(&m.id, b.spacing, true) } else if let Some(o) = places.options(&m.id, b.spacing, &v) { o } else { far += 1; continue };
                if b.copy && places.place != "here" && !places.direct(&v) { copied += v.bytes(); }
                bytes += visual::room(&v, &profile, b.spacing);
                go.push((s, options));
            }
            Ok(())
        })?;
        if !b.count && !go.is_empty() {
            // Said now, rather than after a night of work.
            if bytes + a.visual.reserve() > disk::free(&a.data)? { return Err(Problem::field("scenes", format!("Their vectors take about {:.1} GB, and there isn't enough room where Alcova keeps its data", bytes as f64 / 1e9)).into()) }
            let ids = json!(go.iter().map(|g| g.0).collect::<Vec<_>>()).to_string();
            a.db.write(|c| {
                // Also those asked for in another way before, and those that failed or rest.
                c.execute(&format!("DELETE FROM jobs WHERE state IN ('waiting','failed') AND {MINE} AND item IN (SELECT value FROM json_each(?2))"), params![m.id, ids])?;
                c.execute(&format!("UPDATE jobs SET run_after=0 WHERE state='waiting' AND {MINE}"), [&m.id])?;
                for (s, o) in &go { work::add(c, &work::NewJob { kind: "plugin", item: *s, options: o.clone(), priority: PRIORITY, delay_s: 0 })?; }
                Ok(())
            })?;
            a.visual.failed.lock().unwrap().remove(&m.id);
            a.work.changed();
        }
        Ok(Json(IndexStarted { queued: go.len(), bytes, indexed, without, far, copied, now: now(&a, &who, &m)? }))
    }).await
}
/// Take back the scenes that still wait, and forget those that failed. One that is being looked at is finished
#[utoipa::path(delete, path = "/visual/indexing", tag = "Frames", params(OfPlugin), responses((status = 200, body = Indexing)))]
async fn stop(State(a): S, who: Who, Query(q): Query<OfPlugin>) -> R<Json<Indexing>> {
    who.must_edit()?;
    blocking(move || {
        let m = maker(&a, &q.plugin)?;
        let ids = json!(jobs(&a, &who, &m.id)?.iter().map(|j| j.id).collect::<Vec<_>>()).to_string();
        a.db.write(|c| Ok(c.execute("DELETE FROM jobs WHERE state IN ('waiting','failed') AND id IN (SELECT value FROM json_each(?1))", [ids])?))?;
        a.work.changed();
        Ok(Json(now(&a, &who, &m)?))
    }).await
}

