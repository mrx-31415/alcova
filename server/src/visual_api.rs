//! Asking for frames of videos and their vectors (docs/v1/visual-index.md): which there are, what they look like, and which
//! are alike. Any program with a key can. What someone can't see is left out before anything is compared, so it can't
//! show in a place, a count or a score.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::media::{Exact, Frame};
use crate::problem::{Json, Path, Problem, Query, R};
use crate::screens::Time;
use crate::visual::{self, Frames, SetRow};
use crate::{App, frames, plugins, visual_fast as fast};
use anyhow::{Context, Result};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderName, header};
use axum::response::IntoResponse;
use base64::Engine;
use rayon::prelude::*;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};
use tokio::sync::{OnceCell, Semaphore};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(profiles)).routes(routes!(forget)).routes(routes!(frames_of)).routes(routes!(vectors)).routes(routes!(search)) }
pub fn media() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(picture)) }

/// The most frames whose vectors one request gives.
const VECTORS: usize = 1000;
const QUERIES: usize = 8;
const SCENES: usize = 100;
const VIEWS: usize = 5;
/// The most scenes to pass over or leave out.
const LISTED: usize = 100_000;

pub struct Asking { /** Of its own, so a page full of frames keeps nobody from looking ahead in a video */ frames: frames::Frames, pictures: Mutex<Pictures>, turn: Semaphore }
impl Default for Asking { fn default() -> Self { Self { frames: Default::default(), pictures: Default::default(), turn: Semaphore::new(2) } } }
/// Comparing has threads of its own: lists are answered by the shared ones, and never wait for this.
static THREADS: LazyLock<rayon::ThreadPool> = LazyLock::new(|| rayon::ThreadPoolBuilder::new().num_threads((std::thread::available_parallelism().map_or(2, |n| n.get()) * 3 / 4).max(1)).thread_name(|i| format!("compare-{i}")).build().expect("threads"));

// Frames ------------------------------------------------------------------------------------------

/// `812-45`: a set, and the window in it.
fn parse(id: &str) -> Option<(i64, u32)> { let (s, w) = id.split_once('-')?; let all = (s.parse().ok()?, w.parse().ok()?); (id == name(all.0, all.1)).then_some(all) }
fn name(set: i64, window: u32) -> String { format!("{set}-{window}") }
fn seconds(s: &SetRow, pts: i64) -> f64 { visual::time_us(pts, s.time_base, s.start_us).max(0) as f64 / 1e6 }
/// Those of these sets whose video this person can see, by their numbers.
fn seen(a: &App, who: &Who, sets: Vec<SetRow>) -> HashMap<i64, SetRow> { sets.into_iter().filter(|s| a.index.can_see(&who.viewer, s.scene)).map(|s| (s.id, s)).collect() }
fn sets_of(a: &App, who: &Who, frames: &[(i64, u32)]) -> Result<HashMap<i64, SetRow>> {
    let ids: HashSet<i64> = frames.iter().map(|f| f.0).collect();
    let rows = a.db.read(|c| ids.iter().map(|i| visual::set(c, *i)).collect::<Result<Vec<_>>>())?;
    Ok(seen(a, who, rows.into_iter().flatten().collect()))
}

/// A model that frames were turned into vectors with
#[derive(Serialize, ToSchema)]
struct VisualProfile {
    /** For the other requests. Vectors of two profiles can't be compared */ id: i64,
    #[schema(example = "example-b16")] model: String, /** SHA-256 of the model's weights */ weights: String, /** How pictures are prepared for it */ preparation: String, /** Numbers in a vector */ dims: usize,
    /** The plugin that made them */ plugin: String, /** Whether the plugin, as it is installed now, makes these. One that isn't current is from a version before */ current: bool,
    /** Scenes you can see that have vectors */ scenes: usize, frames: i64,
}
/// The models there are vectors of
#[utoipa::path(get, path = "/visual/profiles", tag = "Frames", responses((status = 200, body = Vec<VisualProfile>)))]
async fn profiles(State(a): S, who: Who) -> R<Json<Vec<VisualProfile>>> {
    blocking(move || {
        let all = a.db.read(visual::profiles)?;
        let mut now: HashMap<String, Option<visual::Profile>> = HashMap::new();
        for (_, plugin, _) in &all { if !now.contains_key(plugin) { now.insert(plugin.clone(), std::fs::read_to_string(plugins::folder(&a, plugin).join("plugin.toml")).ok().and_then(|t| plugins::parse_manifest(&t).ok()).and_then(|m| m.profile)); } }
        let mut l = vec![];
        for (id, plugin, p) in all {
            let sets = seen(&a, &who, a.db.read(|c| visual::sets(c, id))?);
            // Also that there is one is only known to who sees something of it.
            if sets.is_empty() { continue }
            l.push(VisualProfile { id, current: now[&plugin].as_ref() == Some(&p), plugin, scenes: sets.values().map(|s| s.scene).collect::<HashSet<_>>().len(), frames: sets.values().map(|s| s.frames).sum(), model: p.model, weights: p.weights, preparation: p.preparation, dims: p.dims });
        }
        Ok(Json(l))
    }).await
}

/// Delete the vectors of one model, such as of the version before the one there is now
#[utoipa::path(delete, path = "/visual/profiles/{id}", tag = "Frames", params(("id" = i64, Path)), responses((status = 204, description = "Deleted")))]
async fn forget(State(a): S, who: Who, Path(id): Path<i64>) -> R<axum::http::StatusCode> {
    who.must_administer()?;
    blocking(move || if visual::forget_one(&a, id)? { Ok(axum::http::StatusCode::NO_CONTENT) } else { Err(Problem::not_found().into()) }).await
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct OfProfile { /** See `/visual/profiles` */ profile: i64 }
#[derive(Serialize, ToSchema)]
struct SceneFrames {
    /** Seconds in a window, which has at most one frame */ spacing: i64, /** In order */ frames: Vec<FrameAt>,
    /** Windows that have none, and why */ #[schema(value_type = Vec<Object>, example = json!([{"from": 90, "to": 90, "why": "no picture"}]))] missed: Value,
}
#[derive(Serialize, ToSchema)]
struct FrameAt { /** For the other requests. It never comes to mean another frame: when the video is replaced or looked at again, there is nothing under it any more */ #[schema(example = "812-45")] id: String, #[schema(example = 453.5)] seconds: f64 }
/// The frames of a scene that have vectors
#[utoipa::path(get, path = "/visual/scenes/{id}/frames", tag = "Frames", params(("id" = i64, Path), OfProfile), responses((status = 200, body = SceneFrames)))]
async fn frames_of(State(a): S, who: Who, Path(id): Path<i64>, Query(q): Query<OfProfile>) -> R<Json<SceneFrames>> {
    blocking(move || {
        if !a.index.can_see(&who.viewer, id) { return Err(Problem::not_found().into()) }
        let s = a.db.read(|c| visual::set_of(c, id, q.profile))?.ok_or_else(Problem::not_found)?;
        let f = visual::open(&a, &s)?;
        Ok(Json(SceneFrames { spacing: s.spacing, frames: f.times.iter().map(|(w, pts)| FrameAt { id: name(s.id, *w), seconds: seconds(&s, *pts) }).collect(), missed: serde_json::from_str(&s.missed)? }))
    }).await
}

// Pictures ----------------------------------------------------------------------------------------

/// The pictures asked for last, up to so many bytes. One that is asked for twice at once is made once.
#[derive(Default)]
struct Pictures { all: HashMap<(i64, u32, Size), Arc<OnceCell<Bytes>>>, order: VecDeque<(i64, u32, Size)>, bytes: usize }
const KEPT: usize = 64 << 20;
impl Pictures {
    fn cell(&mut self, k: (i64, u32, Size)) -> Arc<OnceCell<Bytes>> { self.all.entry(k).or_default().clone() }
    /// After it was made or used: it goes last. What didn't work is forgotten.
    fn used(&mut self, k: (i64, u32, Size)) {
        let had = self.order.iter().position(|o| *o == k).map(|i| self.order.remove(i));
        let Some(len) = self.all.get(&k).and_then(|c| c.get()).map(|b| b.len()) else { self.all.remove(&k); return };
        if had.is_none() { self.bytes += len; }
        self.order.push_back(k);
        while self.bytes > KEPT && let Some(o) = self.order.pop_front() { self.bytes -= self.all.remove(&o).and_then(|c| c.get().map(|b| b.len())).unwrap_or(0); }
    }
}
#[derive(Deserialize, ToSchema, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
#[serde(rename_all = "lowercase")]
enum Size { /** Its longest side is at most 480 */ #[default] Preview, /** Its longest side is at most 1280 */ Review }
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Look { #[serde(default)] #[param(inline)] size: Size }
/// What a frame looks like: exactly that one, cut from the video when asked for. If it can't be had there is none, never another
#[utoipa::path(get, path = "/visual/frames/{id}/picture", tag = "Frames", params(("id" = String, Path), Look), responses((status = 200, description = "The frame. `X-Frame-Seconds` says when it is", content_type = "image/jpeg"), (status = 409, description = "The video doesn't give this frame any more")))]
async fn picture(State(a): S, who: Who, Path(id): Path<String>, Query(q): Query<Look>) -> R<impl IntoResponse> {
    let f = parse(&id).ok_or_else(Problem::not_found)?;
    let b = a.clone();
    // Asked every time, also for one that is kept: who may see it can change.
    let (path, exact, at, bytes) = blocking(move || {
        let s = sets_of(&b, &who, &[f])?.remove(&f.0).ok_or_else(Problem::not_found)?;
        let pts = visual::times(&b, &s)?.into_iter().find(|t| t.0 == f.1).ok_or_else(Problem::not_found)?.1;
        Ok((s.path.clone(), Exact { stream: s.stream, time_base: s.time_base, pts }, seconds(&s, pts), s.size))
    }).await?;
    let k = (f.0, f.1, q.size);
    let cell = a.visual.asking.pictures.lock().unwrap().cell(k);
    let b = a.clone();
    // Finished also when nobody waits for it any more, so its helper stays of use.
    let made = tokio::spawn(async move {
        let long = match q.size { Size::Preview => 480, Size::Review => 1280 };
        let r = cell.get_or_try_init(|| async {
            // Rewritten since the last scan: the same time in it is another picture.
            anyhow::ensure!(tokio::fs::metadata(&path).await?.len() as i64 == bytes, "the file has another size than it had");
            let jpeg = b.visual.asking.frames.get(&path, &Frame { exact: true, pts: Some(exact), width: long, ..Frame::default() }).await?;
            Ok::<_, anyhow::Error>(Bytes::from(jpeg.context("no picture")?))
        }).await.cloned();
        b.visual.asking.pictures.lock().unwrap().used(k);
        tokio::spawn(async move { tokio::time::sleep(frames::IDLE + std::time::Duration::from_secs(1)).await; b.visual.asking.frames.close_idle(); });
        r
    }).await.map_err(anyhow::Error::from)?;
    let jpeg = made.map_err(|e| { tracing::info!("frame {id} couldn't be had: {e:#}"); Problem::new(axum::http::StatusCode::CONFLICT, "no_frame", "The video doesn't give this frame now") })?;
    Ok(([(header::CONTENT_TYPE, "image/jpeg".to_string()), (header::CACHE_CONTROL, "private, max-age=600".into()), (HeaderName::from_static("x-frame-seconds"), format!("{at:.6}"))], jpeg))
}

// Vectors -----------------------------------------------------------------------------------------

#[derive(Deserialize, ToSchema, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
enum As { /** A list of numbers, of length 1 as a vector */ #[default] Numbers, /** A signed byte for each number, in base64: a quarter of the size and quick to read. Only their direction counts, so make them as long as each other first */ Base64 }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"frames": ["812-45", "812-46"], "as": "base64"}))]
struct WantVectors { /** At most 1,000, all of one profile */ frames: Vec<String>, #[serde(default)] r#as: As }
#[derive(Serialize, ToSchema)]
struct Vectors { /** None if none of them is there */ profile: Option<i64>, /** In the order asked for. `null` for a frame that isn't there, or that you can't see */ #[schema(value_type = Vec<Object>, example = json!(["f4EA…", null]))] vectors: Vec<Value> }
/// The vectors of frames, such as to train something with
#[utoipa::path(post, path = "/visual/vectors", tag = "Frames", request_body = WantVectors, responses((status = 200, body = Vectors)))]
async fn vectors(State(a): S, who: Who, Json(b): Json<WantVectors>) -> R<Json<Vectors>> {
    if !(1..=VECTORS).contains(&b.frames.len()) { return Err(Problem::field("frames", format!("1 to {VECTORS} frames"))) }
    let _turn = crate::timing::turn(a.visual.asking.turn.acquire()).await.map_err(anyhow::Error::from)?;
    let a = a.clone();
    blocking(move || {
        let want: Vec<Option<(i64, u32)>> = b.frames.iter().map(|f| parse(f)).collect();
        let sets = sets_of(&a, &who, &want.iter().flatten().copied().collect::<Vec<_>>())?;
        let mut profile = None;
        for s in sets.values() { if *profile.get_or_insert(s.profile) != s.profile { return Err(Problem::field("frames", "They are of more than one profile").into()) } }
        let mut open: HashMap<i64, Frames> = HashMap::new();
        for s in sets.values() { if let Some(f) = there(visual::open(&a, s))? { open.insert(s.id, f); } }
        let vectors = want.into_iter().map(|f| {
            let Some(v) = f.and_then(|(s, w)| open.get(&s)?.vector(w)) else { return Value::Null };
            match b.r#as { As::Base64 => json!(base64::engine::general_purpose::STANDARD.encode(v)), As::Numbers => { let n = visual::length(v); json!(v.iter().map(|x| *x as i8 as f32 / n).collect::<Vec<_>>()) } }
        }).collect();
        Ok(Json(Vectors { profile, vectors }))
    }).await
}
/// A set can go between finding its row and reading its file, as when it is made again. Then it isn't there.
fn there<T>(r: Result<T>) -> Result<Option<T>> {
    match r { Ok(v) => Ok(Some(v)), Err(e) if e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) => Ok(None), Err(e) => Err(e) }
}

// Search ------------------------------------------------------------------------------------------

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct Alike { /** To tell the answers apart */ #[schema(example = "like this")] name: String, /** Like this frame */ #[serde(default)] #[schema(example = "812-45")] frame: Option<String>, /** Or in this direction, such as what a classifier learned. Its length doesn't count */ #[serde(default)] #[schema(value_type = Option<Vec<f32>>)] vector: Option<Vec<f32>> }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"profile": 1, "queries": [{"name": "like this", "frame": "812-45"}], "filter": {"field": "tags", "op": "any", "value": [12]}, "exclude": [812], "limit": 24, "views": 3}))]
struct VisualSearch {
    profile: i64, /** At most 8, answered apart. Together they take little longer than one */ queries: Vec<Alike>,
    /** Only scenes this finds, as in `/scenes/query` */ #[serde(default)] #[schema(value_type = Option<Object>)] filter: Option<Value>, /** Only these scenes */ #[serde(default)] scenes: Option<Vec<i64>>, /** Not these scenes, such as the one the frame is from, or those seen before */ #[serde(default)] exclude: Vec<i64>,
    /** Only frames from this second on */ #[serde(default)] from: Option<f64>, /** Only frames before this second */ #[serde(default)] to: Option<f64>,
    /** Scenes for each query, 1 to 100 */ #[serde(default = "few")] limit: usize, #[serde(default)] offset: usize, /** The most frames of each scene, 1 to 5 */ #[serde(default = "one")] views: usize, /** Seconds between two frames of a scene, at least */ #[serde(default = "half")] apart: f64,
    /** Compare every frame also where there are many. It takes longer, up to seconds, and can find a few more */ #[serde(default)] exact: bool,
}
fn few() -> usize { 24 }
fn one() -> usize { 1 }
fn half() -> f64 { 30.0 }
#[derive(Serialize, ToSchema)]
struct SearchAnswer { /** Scenes that were compared, of those you can see */ compared: usize, /** Whether every frame was. If not, a quicker look at all of them chose which to compare, and the lower places can lack a scene */ exact: bool, /** In the order of the queries */ results: Vec<AlikeScenes> }
#[derive(Serialize, ToSchema)]
struct AlikeScenes { name: String, /** The most alike first */ scenes: Vec<AlikeScene> }
#[derive(Serialize, ToSchema)]
struct AlikeScene { scene: i64, /** The best first */ frames: Vec<AlikeFrame> }
#[derive(Serialize, ToSchema)]
struct AlikeFrame { #[schema(example = "812-45")] id: String, #[schema(example = 453.5)] seconds: f64, /** From −1 to 1: how alike, not how sure */ #[schema(example = 0.81)] score: f32 }

/// A direction to compare with, in whole numbers that can't overflow when added up.
struct Direction { q: Vec<i16>, scale: f32, own: Vec<f32> }
impl Direction {
    fn new(v: &[f32]) -> Option<Self> {
        let (len, most) = (v.iter().map(|x| *x as f64 * *x as f64).sum::<f64>().sqrt(), v.iter().fold(0f32, |m, x| m.max(x.abs())) as f64);
        if !(len.is_finite() && most > 0.0) { return None }
        let fits = ((i32::MAX as usize / (v.len() * 128)) as f64 - 1.0).min(32_000.0) / most;
        Some(Self { q: v.iter().map(|x| (*x as f64 * fits).round() as i16).collect(), scale: (1.0 / (len * fits)) as f32, own: v.iter().map(|x| (*x as f64 / len) as f32).collect() })
    }
    fn score(&self, v: &[u8]) -> f32 {
        let (dot, own) = alcova_compare::sums(v, &self.q);
        dot as f32 * self.scale / (own as f32).sqrt()
    }
}

/// Which frames are most like another, or lie furthest in a direction, scene by scene
#[utoipa::path(post, path = "/visual/search", tag = "Frames", request_body = VisualSearch, responses((status = 200, body = SearchAnswer)))]
async fn search(State(a): S, who: Who, Json(b): Json<VisualSearch>) -> R<Json<SearchAnswer>> { Ok(Json(searched(&a, who, b).await?)) }
async fn searched(a: &Arc<App>, who: Who, b: VisualSearch) -> R<SearchAnswer> {
    if !(1..=QUERIES).contains(&b.queries.len()) { return Err(Problem::field("queries", format!("1 to {QUERIES} queries"))) }
    if b.queries.iter().map(|q| &q.name).collect::<HashSet<_>>().len() < b.queries.len() { return Err(Problem::field("queries", "Each needs a name of its own")) }
    if !(1..=SCENES).contains(&b.limit) { return Err(Problem::field("limit", format!("1 to {SCENES}"))) }
    if b.offset > LISTED { return Err(Problem::field("offset", format!("At most {LISTED}"))) }
    if !(1..=VIEWS).contains(&b.views) { return Err(Problem::field("views", format!("1 to {VIEWS}"))) }
    if !(b.apart.is_finite() && b.apart >= 0.0) { return Err(Problem::field("apart", "Seconds, not below 0")) }
    if b.exclude.len() > LISTED || b.scenes.as_ref().is_some_and(|s| s.len() > LISTED) { return Err(Problem::field("scenes", format!("At most {LISTED} scenes"))) }
    let _turn = turn(a).await?;
    let a = a.clone();
    blocking(move || find(&a, &who, &b)).await
}
/// Two at a time: comparing takes all the processor it is given.
pub async fn turn(a: &App) -> R<tokio::sync::SemaphorePermit<'_>> { Ok(crate::timing::turn(a.visual.asking.turn.acquire()).await.map_err(anyhow::Error::from)?) }
fn find(a: &App, who: &Who, b: &VisualSearch) -> Result<SearchAnswer> {
    let sets = a.db.read(|c| within(a, c, who, b))?;
    let dims = a.db.read(visual::profiles)?.into_iter().find(|p| p.0 == b.profile).map(|p| p.2.dims);
    // A profile nobody may know of, and one that isn't there, are the same.
    let Some(dims) = dims.filter(|_| !sets.0) else { return Err(Problem::not_found().into()) };
    let queries = b.queries.iter().map(|q| direction(a, who, b, q, dims)).collect::<Result<Vec<_>>>()?;
    let sets = sets.1;
    let (from, to) = (b.from.unwrap_or(0.0), b.to.unwrap_or(f64::INFINITY));
    let quick = !b.exact && sets.iter().map(|s| s.frames).sum::<i64>() >= a.visual.many() && !visual::full(a, b.profile).is_empty();
    let mut compared = sets.len();
    let chosen: Vec<&SetRow> = if quick {
        let may = |s: &SetRow| -> Result<Option<Vec<bool>>> { Ok(if b.from.is_none() && b.to.is_none() { None } else { Some(there(visual::times(a, s))?.map_or(vec![false; s.frames as usize], |l| l.iter().map(|t| (from..to).contains(&seconds(s, t.1))).collect())) }) };
        let own: Vec<&[f32]> = queries.iter().map(|q| &q.own[..]).collect();
        THREADS.install(|| fast::pick(a, b.profile, dims, &sets, &own, fast::picked(b.offset + b.limit), &may))?.into_iter().map(|i| &sets[i]).collect()
    } else { sets.iter().collect() };
    // How good each scene's best frame is, for each query.
    let scored: Vec<(&SetRow, Vec<f32>)> = THREADS.install(|| chosen.par_iter().map(|s| Ok(there(visual::load(a, s))?.map(|f| (*s, all_of(s, &f, dims, (from, to), &queries))).filter(|l| l.1[0].is_finite()))).collect::<Result<Vec<_>>>())?.into_iter().flatten().collect();
    if !quick { compared = scored.len(); }
    let mut results = vec![];
    for (i, q) in queries.iter().enumerate() {
        let mut order: Vec<(f32, &SetRow)> = scored.iter().map(|(s, l)| (l[i], *s)).collect();
        order.sort_unstable_by(|x, y| y.0.total_cmp(&x.0).then(x.1.scene.cmp(&y.1.scene)));
        let mut scenes = vec![];
        for (_, s) in order.into_iter().skip(b.offset).take(b.limit) {
            let Some(f) = there(visual::load(a, s))? else { continue };
            scenes.push(AlikeScene { scene: s.scene, frames: views(s, &f, q, (from, to), b.views, b.apart) });
        }
        results.push(AlikeScenes { name: b.queries[i].name.clone(), scenes });
    }
    Ok(SearchAnswer { compared, exact: !quick, results })
}

// What a plugin asks -------------------------------------------------------------------------------

/// The permission of a plugin to ask what is below, as the person it answers.
pub const READ: &str = "visual.frames";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample { profile: i64, #[serde(default)] exclude: Vec<i64>, #[serde(default = "few")] limit: usize, #[serde(default = "one")] views: usize, /** Only scenes that fit, as for `/scenes/query` */ #[serde(default)] filter: Option<Value> }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct At { profile: i64, times: Vec<Time> }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AtExactly { profile: i64, times: Vec<Time>, #[serde(default = "yes")] make: bool }
fn yes() -> bool { true }

/// docs/v1/plugin-api.md says what each gets and gives. This person sees no more here than anywhere.
pub async fn asked(a: &Arc<App>, who: Who, of: &str, input: Value) -> R<Value> {
    fn read<T: serde::de::DeserializeOwned>(v: Value) -> R<T> { serde_json::from_value(v).map_err(|e| Problem::field("input", e.to_string())) }
    let b = a.clone();
    match of {
        "visual.now" => { let Nothing {} = read(input)?; blocking(move || { let p = usual(&b, &who)?.map(|p| p.0); Ok(json!({"profile": p, "scope": scope(&who), "exact": match p { Some(p) => crate::visual_points::made(&b, p)?, None => None }})) }).await }
        // By way of text, which writes a score as short as it is. As a value it gets twice the digits.
        "visual.search" => { let r = searched(a, who, read(input)?).await?; Ok(serde_json::to_string(&r).and_then(|t| serde_json::from_str(&t)).map_err(anyhow::Error::from)?) }
        "visual.sample" => {
            let q: Sample = read(input)?;
            if !(1..=SCENES).contains(&q.limit) || !(1..=VIEWS).contains(&q.views) || q.exclude.len() > LISTED { return Err(Problem::field("input", format!("1 to {SCENES} scenes with 1 to {VIEWS} views"))) }
            blocking(move || sample(&b, &who, &q)).await
        }
        "visual.exact" => {
            let q: AtExactly = read(input)?;
            if q.times.len() > VECTORS || q.times.iter().any(|t| !t.fits() || t.to.is_some()) { return Err(Problem::field("times", format!("At most {VECTORS} times, each from 0 on"))) }
            blocking(move || crate::visual_points::asked(&b, &who, q.profile, &q.times.iter().map(|t| (t.scene, t.at)).collect::<Vec<_>>(), q.make)).await
        }
        "visual.at" => {
            let q: At = read(input)?;
            if q.times.len() > VECTORS || q.times.iter().any(|t| !t.fits()) { return Err(Problem::field("times", format!("At most {VECTORS} times, each from 0 on"))) }
            let _turn = turn(a).await?;
            blocking(move || nearest(&b, &who, &q)).await
        }
        _ => Err(Problem::new(axum::http::StatusCode::NOT_FOUND, "unknown", format!("Alcova doesn't answer {of}"))),
    }
}
/// Changes when this person gets to see other libraries, so what a plugin learned from what they saw is learned again.
fn scope(who: &Who) -> String {
    use sha2::{Digest, Sha256};
    let mut l = who.viewer.libraries.clone();
    if let Some(l) = &mut l { l.sort_unstable(); }
    Sha256::digest(format!("{l:?} {}", who.viewer.edits)).iter().take(8).map(|b| format!("{b:02x}")).collect()
}
/// Some scenes, others each time, with frames spread over them: for when there is nothing to go by yet.
fn sample(a: &App, who: &Who, q: &Sample) -> Result<Value> {
    use std::hash::BuildHasher;
    let (not, by): (HashSet<i64>, _) = (q.exclude.iter().copied().collect(), std::hash::RandomState::new());
    let mut sets: Vec<SetRow> = seen(a, who, a.db.read(|c| visual::sets(c, q.profile))?).into_values().filter(|s| s.frames > 0 && !not.contains(&s.scene)).collect();
    if let Some(f) = &q.filter { let fit: HashSet<i64> = a.db.read(|c| a.index.query(c, &who.viewer, Some(f), "", "created_at", false))?.into_iter().collect(); sets.retain(|s| fit.contains(&s.scene)); }
    sets.sort_by_cached_key(|s| by.hash_one(s.scene));
    let mut scenes = vec![];
    for s in sets {
        if scenes.len() == q.limit { break }
        let Some(t) = there(visual::times(a, &s))? else { continue };
        let mut at: Vec<usize> = (1..=q.views).map(|i| t.len() * i / (q.views + 1)).filter(|i| *i < t.len()).collect();
        at.dedup();
        scenes.push(json!({"scene": s.scene, "frames": at.into_iter().map(|i| json!({"id": name(s.id, t[i].0), "seconds": seconds(&s, t[i].1)})).collect::<Vec<_>>()}));
    }
    let mut out = json!({"scenes": scenes});
    // An Alcova that doesn't know filters would give any scene, so it says that these fit.
    if q.filter.is_some() { out["filtered"] = json!(true); }
    Ok(out)
}
/// The frame closest to each time. How far off it is shows from its seconds, and whether that will do is for who asks to say.
fn nearest(a: &App, who: &Who, q: &At) -> Result<Value> {
    let mut open: HashMap<i64, Option<(SetRow, Frames)>> = HashMap::new();
    let mut all = Vec::with_capacity(q.times.len());
    for t in &q.times {
        if let std::collections::hash_map::Entry::Vacant(e) = open.entry(t.scene) {
            let s = if a.index.can_see(&who.viewer, t.scene) { a.db.read(|c| visual::set_of(c, t.scene, q.profile))? } else { None };
            e.insert(match s { Some(s) => there(visual::open(a, &s))?.map(|f| (s, f)), None => None });
        }
        all.push(open[&t.scene].as_ref().and_then(|(s, f)| {
            let (window, at) = f.times.iter().map(|x| (x.0, seconds(s, x.1))).min_by(|x, y| (x.1 - t.at).abs().total_cmp(&(y.1 - t.at).abs()))?;
            Some(json!({"id": name(s.id, window), "seconds": at, "vector": base64::engine::general_purpose::STANDARD.encode(f.vector(window)?)}))
        }));
    }
    Ok(json!({"frames": all}))
}

/// Why a time someone chose doesn't count.
pub const NOT_YET: &str = "This scene isn’t indexed yet";
/// The profile to compare with when nobody says which: the one this person sees most frames of, so while a new model goes
/// through the library the one before is used until it is behind.
fn usual(a: &App, who: &Who) -> Result<Option<(i64, usize)>> {
    let all = a.db.read(visual::profiles)?;
    // Counting reads every set, and mostly there is only one to choose.
    if let [(id, _, p)] = &all[..] { return Ok(Some((*id, p.dims))) }
    let mut best = None;
    for (id, _, p) in all {
        let n: i64 = seen(a, who, a.db.read(|c| visual::sets(c, id))?).values().map(|s| s.frames).sum();
        if n > 0 && best.is_none_or(|(m, _)| n >= m) { best = Some((n, (id, p.dims))); }
    }
    Ok(best.map(|b| b.1))
}
/// The middle of the frames of a stretch, or the frame nearest to a time. None if there is none near.
fn there_at(a: &App, t: &Time, profile: i64) -> Result<Option<Vec<f32>>> {
    let Some(s) = a.db.read(|c| visual::set_of(c, t.scene, profile))? else { return Ok(None) };
    let Some(f) = there(visual::open(a, &s))? else { return Ok(None) };
    let to = t.to.unwrap_or(t.at);
    let mut some: Vec<usize> = f.times.iter().enumerate().filter(|(_, x)| (t.at..=to).contains(&seconds(&s, x.1))).map(|x| x.0).collect();
    if some.is_empty() { some.extend(f.times.iter().enumerate().map(|(i, x)| (i, (seconds(&s, x.1) - (t.at + to) / 2.0).abs())).filter(|x| x.1 <= 2.0 * s.spacing as f64).min_by(|x, y| x.1.total_cmp(&y.1)).map(|x| x.0)); }
    let all: Vec<&[u8]> = f.vectors.chunks_exact(f.dims()).collect();
    Ok(middle(some.into_iter().map(|i| { let n = visual::length(all[i]).max(1.0); all[i].iter().map(|x| *x as i8 as f32 / n).collect() }).collect()))
}
/// Of vectors, with length 1.
fn middle(all: Vec<Vec<f32>>) -> Option<Vec<f32>> {
    let mut l = all.into_iter();
    let mut sum = l.next()?;
    for v in l { for (s, x) in sum.iter_mut().zip(v) { *s += x; } }
    let n = sum.iter().map(|x| x * x).sum::<f32>().sqrt();
    (n > 0.0).then(|| sum.into_iter().map(|x| x / n).collect())
}
/// Which of these times there are vectors near.
pub fn known(a: &App, who: &Who, times: &[Time]) -> Result<Vec<bool>> {
    if times.is_empty() { return Ok(vec![]) }
    let Some((profile, _)) = usual(a, who)? else { return Ok(vec![false; times.len()]) };
    times.iter().map(|t| Ok(there_at(a, t, profile)?.is_some())).collect()
}
/// How much what someone doesn't want counts, beside what they do.
const AWAY: f32 = 0.5;
/// Scenes with a frame like some times and unlike others, the most alike first: the scene, the frame and when it is. The scenes
/// these times are from are left out. Who asks can see all of them.
pub fn alike(a: &App, who: &Who, like: &[Time], unlike: &[Time], filter: Option<&Value>, offset: usize, limit: usize) -> Result<Vec<(i64, String, f64)>> {
    let Some((profile, _)) = usual(a, who)? else { anyhow::bail!("No scene is indexed for visual search yet") };
    let of = |l: &[Time]| -> Result<Option<Vec<f32>>> { Ok(middle(l.iter().filter_map(|t| there_at(a, t, profile).transpose()).collect::<Result<_>>()?)) };
    let Some(mut v) = of(like)? else { anyhow::bail!("{NOT_YET}. Start from another one") };
    if let Some(u) = of(unlike)? { for (x, u) in v.iter_mut().zip(u) { *x -= AWAY * u; } }
    let b = VisualSearch { profile, queries: vec![Alike { name: String::new(), frame: None, vector: Some(v) }], filter: filter.cloned(), scenes: None, exclude: like.iter().chain(unlike).map(|t| t.scene).collect(), from: None, to: None, limit, offset, views: 1, apart: 0.0, exact: false };
    Ok(find(a, who, &b)?.results.into_iter().flat_map(|r| r.scenes).filter_map(|s| { let f = s.frames.into_iter().next()?; Some((s.scene, f.id, f.seconds)) }).collect())
}
/// The best score of a scene for each query, or less than any where no frame counts.
fn all_of(s: &SetRow, f: &Frames, dims: usize, (from, to): (f64, f64), queries: &[Direction]) -> Vec<f32> {
    let mut best = vec![f32::NEG_INFINITY; queries.len()];
    for (i, v) in f.vectors.chunks_exact(dims).enumerate() {
        if !(from..to).contains(&seconds(s, f.times[i].1)) { continue }
        for (b, q) in best.iter_mut().zip(queries) { *b = b.max(q.score(v)); }
    }
    best
}
/// The best frames of a scene that are far enough from each other.
fn views(s: &SetRow, f: &Frames, q: &Direction, (from, to): (f64, f64), most: usize, apart: f64) -> Vec<AlikeFrame> {
    let mut all: Vec<AlikeFrame> = f.times.iter().zip(f.vectors.chunks_exact(f.dims())).map(|((w, pts), v)| AlikeFrame { id: name(s.id, *w), seconds: seconds(s, *pts), score: q.score(v) }).filter(|x| (from..to).contains(&x.seconds)).collect();
    all.sort_by(|x, y| y.score.total_cmp(&x.score).then(x.seconds.total_cmp(&y.seconds)));
    let mut l: Vec<AlikeFrame> = vec![];
    for x in all { if l.len() < most && l.iter().all(|o| (o.seconds - x.seconds).abs() >= apart) { l.push(x); } }
    l
}
/// The sets to compare, and whether this person sees nothing of the profile at all.
fn within(a: &App, c: &Connection, who: &Who, b: &VisualSearch) -> Result<(bool, Vec<SetRow>)> {
    let mut sets: Vec<SetRow> = seen(a, who, visual::sets(c, b.profile)?).into_values().collect();
    let none = sets.is_empty();
    let mut keep = |ids: Vec<i64>, those: bool| { let ids: HashSet<i64> = ids.into_iter().collect(); sets.retain(|s| ids.contains(&s.scene) == those) };
    if let Some(f) = &b.filter { keep(a.index.query(c, &who.viewer, Some(f), "", "created_at", false)?, true); }
    if let Some(l) = &b.scenes { keep(l.clone(), true); }
    keep(b.exclude.clone(), false);
    // As they are in the files, which is how disks like to be read.
    sets.sort_unstable_by_key(|s| s.place());
    Ok((none, sets))
}
fn direction(a: &App, who: &Who, b: &VisualSearch, q: &Alike, dims: usize) -> Result<Direction> {
    let v = match (&q.frame, &q.vector) {
        (Some(f), None) => {
            let f = parse(f).ok_or_else(Problem::not_found)?;
            let s = sets_of(a, who, &[f])?.remove(&f.0).ok_or_else(Problem::not_found)?;
            if s.profile != b.profile { return Err(Problem::field("queries", format!("The frame of {} is of another profile", q.name)).into()) }
            let all = there(visual::open(a, &s))?.ok_or_else(Problem::not_found)?;
            all.vector(f.1).ok_or_else(Problem::not_found)?.iter().map(|x| *x as i8 as f32).collect()
        }
        (None, Some(v)) if v.len() == dims => v.clone(),
        (None, Some(v)) => return Err(Problem::field("queries", format!("The vector of {} has {} numbers, not {dims}", q.name, v.len())).into()),
        _ => return Err(Problem::field("queries", format!("{} needs a frame or a vector, not both", q.name)).into()),
    };
    Direction::new(&v).ok_or_else(|| Problem::field("queries", format!("The vector of {} has no direction", q.name)).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frames_have_one_name_each() {
        assert_eq!(parse("812-45"), Some((812, 45)));
        for bad in ["", "812", "812-", "-1-4", "812-045", "+812-45", "812-45-1", "812--45", "99999999999999999999-1"] { assert_eq!(parse(bad).filter(|p| p.0 >= 0), None, "{bad}"); }
    }
    #[test]
    fn whole_numbers_say_the_same_as_exact_ones() {
        use rand::{Rng, RngExt, SeedableRng};
        let r = &mut rand::rngs::StdRng::seed_from_u64(3);
        for dims in [16, 1024, 4096] {
            for size in [1e-6f32, 1.0, 1e6] {
                let q: Vec<f32> = (0..dims).map(|_| (r.random::<f32>() - 0.5) * size).collect();
                let mut v = vec![0u8; dims]; r.fill_bytes(&mut v);
                let (mut dot, mut a, mut b) = (0f64, 0f64, 0f64);
                for (x, y) in v.iter().zip(&q) { let (x, y) = (*x as i8 as f64, *y as f64); dot += x * y; a += x * x; b += y * y; }
                assert!((Direction::new(&q).unwrap().score(&v) as f64 - dot / (a * b).sqrt()).abs() < 2e-4, "{dims} {size}");
            }
            // As far as it can go.
            let all = Direction::new(&vec![-1.0; dims]).unwrap();
            assert!((all.score(&vec![0x80; dims]) - 1.0).abs() < 1e-3);
        }
        for bad in [vec![0.0; 16], vec![f32::NAN; 16], vec![f32::INFINITY; 16]] { assert!(Direction::new(&bad).is_none()); }
    }
    #[test]
    fn pictures_are_kept_up_to_a_size() {
        let mut p = Pictures::default();
        for w in 0..70 { let k = (1, w, Size::Review); p.cell(k).set(Bytes::from(vec![0; 1 << 20])).unwrap(); p.used(k); if w > 0 { p.used((1, 0, Size::Review)); } }
        assert_eq!((p.order.len(), p.all.len(), p.bytes), (64, 64, KEPT));
        assert!(p.all.contains_key(&(1, 0, Size::Review)) && !p.all.contains_key(&(1, 1, Size::Review)), "the one used most lately stays");
        let k = (2, 1, Size::Preview); p.cell(k); p.used(k);
        assert!(!p.all.contains_key(&k), "one that didn't work is tried again");
    }
}
