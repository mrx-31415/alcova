//! Speed tests: a few requests asked again and again, so that two versions can be compared. They go through the same router as
//! those from a browser, without the network. Only requests that change nothing can be in a suite. Suites and what came out are
//! files in the folder `speed` with the data, as they are for reading elsewhere too, and can hold ids and search words.
use crate::api::{S, blocking};
use crate::auth::{self, Inside, Who};
use crate::problem::{Json, Path, Problem, Query, R};
use crate::timing::{RequestTook, Tally};
use crate::{App, plugin_api, serve};
use anyhow::{Context, Result};
use axum::body::{Body, to_bytes};
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, Request, StatusCode, header};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> {
    OpenApiRouter::new().routes(routes!(suites, add)).routes(routes!(replace, remove)).routes(routes!(run)).routes(routes!(now, stop)).routes(routes!(runs)).routes(routes!(history)).routes(routes!(plans)).routes(routes!(set_plan, drop_plan)).routes(routes!(one, forget))
}

const MOST: usize = 50;
const TIMES: std::ops::RangeInclusive<u32> = 10..=200;
/// Rounds that don't count: the first fill caches and start programs.
const WARM: u32 = 2;
/// Other programs that use this many processors make the times useless for comparing.
const CALM: f64 = if cfg!(test) { 1000.0 } else { 1.5 };
/// A run ends after this, with the rounds it has.
const LONGEST: Duration = Duration::from_secs(600);
/// For one answer.
const PATIENCE: Duration = Duration::from_secs(30);
/// Work in the background that had begun gets this long to end before a run.
const SETTLE: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 30 });
/// At night nobody waits for it, so it gets longer.
const SETTLE_AT_NIGHT: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 300 });
/// The hours in which suites run by themselves, on the clock of this computer.
const NIGHT: std::ops::Range<i64> = 1..6;
/// When it was too busy, it is tried again after this.
const AGAIN: Duration = Duration::from_secs(15 * 60);
/// Runs a suite did by itself that are kept. Those someone started stay until they are removed.
const KEPT: usize = 100;

/// What may be in a suite: it changes nothing and asks no other site. `*` is one part of an address. Requests of plugins that
/// say that they only read come on top.
const GETS: &[&str] = &["/status", "/me", "/me/continue", "/me/filters", "/me/for-you", "/me/history", "/me/ladder", "/me/picks", "/scenes/*", "/scenes/*/captions", "/scenes/*/found", "/scenes/*/frame", "/scenes/*/sprites", "/performers", "/performers/doubles", "/performers/facets", "/performers/*", "/tags", "/tags/categories", "/tags/tidy", "/tags/*", "/tags/*/examples", "/studios", "/studios/*", "/collections", "/collections/*", "/collections/*/scenes", "/moments/words", "/moments/results", "/moments/found", "/moments/*", "/moments/*/picture", "/pictures/*", "/custom/*", "/custom/*/*", "/search", "/duplicates", "/files/unreadable", "/folders", "/libraries", "/fields", "/new-scenes", "/new-scenes/count", "/runs", "/runs/*", "/jobs", "/plugins", "/trash"];
const POSTS: &[&str] = &["/scenes/query", "/scenes/facets", "/scenes/filter-lists", "/scenes/folders", "/performers/query", "/moments/query", "/moments/facets", "/moments/filter-lists", "/moments/folders"];
/// Addresses that look like one of those with a number, and aren't.
const NOT: &[&str] = &["/scenes/find-details", "/performers/find-details", "/moments/scan"];

#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "UPPERCASE")]
pub enum SpeedMethod { Get, Post }
/// One request of a suite
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct SpeedRequest {
    /// What it is called in reports. Its method and address if left out
    #[serde(default)] pub name: String,
    pub method: SpeedMethod,
    /// After `/api/v1`. `{scene}`, `{performer}`, `{studio}`, `{tag}`, `{moment}` and `{picture}` stand for the first one in the library
    #[schema(example = "/scenes/{scene}")] pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(value_type = Option<Object>)] pub body: Option<Value>,
    /// The typical time has to be this or less, or the run fails
    #[serde(default, skip_serializing_if = "Option::is_none")] pub limit_ms: Option<f64>,
}
impl SpeedRequest {
    /// The same name for something else says nothing. The limit can be another.
    fn same(&self, o: &Self) -> bool { self.name == o.name && self.method == o.method && self.path == o.path && self.body == o.body }
}
/// Requests that are measured together
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
pub struct SpeedSuite { /** 0 is the one that comes with Alcova, which can't be changed */ id: i64, name: String, requests: Vec<SpeedRequest> }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"name": "Lists", "requests": [{"method": "GET", "path": "/tags", "limit_ms": 50}]}))]
struct NewSpeedSuite { name: String, requests: Vec<SpeedRequest> }

/// What came out for one request
#[derive(Serialize, Deserialize, ToSchema, Clone)]
struct SpeedResult { asked: SpeedRequest, /** Null without a limit */ passed: Option<bool>, /** Why it has no times */ error: Option<String>, took: Option<RequestTook>, /** Each time, in the order they were asked */ each_ms: Vec<f64>, /** Next to the run it is compared with */ #[serde(default, skip_serializing_if = "Option::is_none")] change: Option<SpeedChange> }
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum SpeedVerdict { Faster, Slower, /** No difference that is larger than what it differs by itself */ Same, /** One of the two runs was disturbed */ Unsure }
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
struct SpeedChange { /** The typical time of the other run */ before_ms: f64, /** Below 0 is faster */ percent: f64, verdict: SpeedVerdict }
/// A run, without its requests
#[derive(Serialize, Deserialize, ToSchema, Clone)]
struct SpeedRunAbout {
    id: i64, suite: i64, name: String, /** Seconds since 1970 */ at: i64, took_s: f64, version: String, /** False for a development build. Runs of the two can't be compared */ optimized: bool,
    system: String, threads: usize, /** In the library */ scenes: i64, /** Rounds that count. Less than asked for if it was stopped or took too long */ times: u32,
    /// Other work on this computer went on meanwhile, in Alcova or in other programs, so the times can be too long
    disturbed: bool, /** It ran by itself, at night */ #[serde(default)] planned: bool, /** How many processors other programs used */ #[serde(default)] others: f64, /** Whether all limits were kept. Null without any */ passed: Option<bool>, /** The typical times of all requests together */ typical_ms: f64,
}
#[derive(Serialize, Deserialize, ToSchema, Clone)]
struct SpeedRun { #[serde(flatten)] about: SpeedRunAbout, requests: Vec<SpeedResult> }
/// The run that goes on
#[derive(Serialize, ToSchema, Clone)]
struct SpeedNow { run: i64, suite: i64, name: String, /** Work in the background has to end first */ settling: bool, done: usize, total: usize }

#[derive(Default)]
pub struct Going { now: Mutex<Option<SpeedNow>>, stop: AtomicBool, /** Not by itself before this */ again: Mutex<Option<Instant>> }
impl Going { pub fn running(&self) -> bool { self.now.lock().unwrap().is_some() } }

// The files -------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Default)]
struct Suites { next: i64, suites: Vec<SpeedSuite> }
fn folder(a: &App) -> PathBuf { a.data.join("speed") }
fn load<T: DeserializeOwned>(p: &std::path::Path) -> Result<Option<T>> {
    match std::fs::read(p) { Ok(b) => Ok(Some(serde_json::from_slice(&b).with_context(|| format!("reading {}", p.display()))?)), Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None), Err(e) => Err(e.into()) }
}
/// So that the file is never half there.
fn save<T: Serialize>(p: &std::path::Path, v: &T) -> Result<()> {
    std::fs::create_dir_all(p.parent().context("no folder")?)?;
    let part = p.with_extension("part");
    std::fs::write(&part, serde_json::to_vec_pretty(v)?)?;
    Ok(std::fs::rename(part, p)?)
}
fn own(a: &App) -> Result<Suites> { Ok(load(&folder(a).join("suites.json"))?.unwrap_or(Suites { next: 1, suites: vec![] })) }
/// Reads the suites, changes them and writes them, one at a time.
fn change<T>(a: &App, f: impl FnOnce(&mut Suites) -> Result<T>) -> Result<T> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = own(a)?;
    let out = f(&mut s)?;
    save(&folder(a).join("suites.json"), &s)?;
    Ok(out)
}
fn file(a: &App, run: i64) -> PathBuf { folder(a).join("runs").join(format!("{run}.json")) }
fn all_runs(a: &App) -> Result<Vec<i64>> {
    let Ok(l) = std::fs::read_dir(folder(a).join("runs")) else { return Ok(vec![]) };
    let mut ids: Vec<i64> = l.flatten().filter_map(|e| e.file_name().to_str()?.strip_suffix(".json")?.parse().ok()).collect();
    ids.sort_unstable_by(|a, b| b.cmp(a));
    Ok(ids)
}

// What can be asked -----------------------------------------------------------------------------

fn fits(pattern: &str, path: &str) -> bool {
    let (p, q) = (pattern.split('/'), path.split('/'));
    p.clone().count() == q.clone().count() && p.zip(q).all(|(p, q)| if p == "*" { !q.is_empty() } else { p == q })
}
fn allowed(a: &App, r: &SpeedRequest) -> Result<bool> {
    let path = r.path.split('?').next().unwrap_or_default();
    // What means something else once it is taken apart isn't what it looks like.
    if path.contains("..") || path.contains('%') || path.contains('#') || NOT.contains(&path) { return Ok(false) }
    if r.method == SpeedMethod::Post && let Some((id, name)) = path.strip_prefix("/plugins/").and_then(|p| p.split_once("/api/")) { return plugin_api::reads(a, id, name) }
    Ok(if r.method == SpeedMethod::Get { GETS } else { POSTS }.iter().any(|p| fits(p, path)))
}
fn checked(a: &App, s: NewSpeedSuite, id: i64) -> Result<SpeedSuite> {
    let name = s.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 60 { return Err(Problem::field("name", "A name of 1 to 60 letters").into()) }
    if s.requests.is_empty() || s.requests.len() > MOST { return Err(Problem::field("requests", format!("1 to {MOST} requests")).into()) }
    let mut requests: Vec<SpeedRequest> = vec![];
    for mut r in s.requests {
        r.path = r.path.trim().trim_start_matches("/api/v1").to_string();
        r.name = r.name.trim().to_string();
        if r.name.is_empty() { r.name = format!("{} {}", if r.method == SpeedMethod::Get { "GET" } else { "POST" }, r.path); }
        if r.path.len() > 2000 || r.name.chars().count() > 2100 || r.body.as_ref().is_some_and(|b| b.to_string().len() > 100_000) { return Err(Problem::field("requests", "That is too long").into()) }
        if !allowed(a, &r)? { return Err(Problem::field("requests", format!("{} can't be in a suite. Only requests that change nothing can", r.path)).into()) }
        if r.limit_ms.is_some_and(|l| !(0.1..=60_000.0).contains(&l)) { return Err(Problem::field("requests", "A limit is from 0.1 to 60000 milliseconds").into()) }
        if requests.iter().any(|x| x.name == r.name) { return Err(Problem::field("requests", format!("Two are called {}", r.name)).into()) }
        requests.push(r);
    }
    Ok(SpeedSuite { id, name, requests })
}
/// The one that comes with Alcova: what its pages ask most, and the lists of plugins. It names nothing from the library, so runs
/// of it can be compared for long.
fn standard(a: &App) -> Result<SpeedSuite> {
    let get = |name: &str, path: &str| SpeedRequest { name: name.into(), method: SpeedMethod::Get, path: path.into(), body: None, limit_ms: None };
    let post = |name: &str, path: &str, body: Value| SpeedRequest { name: name.into(), method: SpeedMethod::Post, path: path.into(), body: Some(body), limit_ms: None };
    let mut requests = vec![
        post("List of scenes", "/scenes/query", json!({"limit": 40})), post("Words in the filters", "/scenes/filter-lists", json!({"lists": [{"list": "tags", "limit": 7}]})),
        get("Search", "/search?q=an&limit=20"), get("A scene", "/scenes/{scene}"), get("A frame of a video", "/scenes/{scene}/frame?at=5"), get("A small picture", "/pictures/{picture}?w=480"),
        get("List of performers", "/performers"), get("A performer", "/performers/{performer}"), get("List of tags", "/tags"), get("A tag", "/tags/{tag}"), get("List of studios", "/studios"),
        post("List of moments", "/moments/query", json!({})), get("Who is signed in", "/me"), get("New scenes", "/new-scenes/count"),
    ];
    for (id, name) in plugin_api::reading(a)?.into_iter().take(12) { requests.push(post(&format!("Plugin {id}, {name}"), &format!("/plugins/{id}/api/{name}"), json!({}))); }
    Ok(SpeedSuite { id: 0, name: "Standard".into(), requests })
}
fn suite(a: &App, id: i64) -> Result<SpeedSuite> {
    if id == 0 { return standard(a) }
    own(a)?.suites.into_iter().find(|s| s.id == id).ok_or_else(|| Problem::not_found().into())
}
/// Puts the first one of the library in the place of `{scene}` and such, always the same one.
fn filled(a: &App, path: &str) -> Result<Result<String, String>> {
    let mut path = path.to_string();
    for (word, sql) in [("scene", "SELECT min(id) FROM scenes WHERE file_id IS NOT NULL"), ("performer", "SELECT min(id) FROM performers"), ("studio", "SELECT min(id) FROM studios"), ("tag", "SELECT min(id) FROM tags"), ("moment", "SELECT min(id) FROM markers"), ("picture", "SELECT min(hash) FROM pictures")] {
        let at = format!("{{{word}}}");
        if !path.contains(&at) { continue }
        let one: Option<rusqlite::types::Value> = a.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0)).optional()?))?;
        match one { Some(rusqlite::types::Value::Integer(n)) => path = path.replace(&at, &n.to_string()), Some(rusqlite::types::Value::Text(t)) => path = path.replace(&at, &t), _ => return Ok(Err(format!("There is no {word} in the library"))) }
    }
    Ok(Ok(path))
}

// Running ---------------------------------------------------------------------------------------

/// How many processors other programs use, looked at while nothing is asked here.
fn others() -> f64 {
    let Ok(mut s) = sysinfo::System::new() else { return 0.0 };
    s.refresh_cpu_usage();
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    s.refresh_cpu_usage();
    f64::from(s.global_cpu_usage()) / 100.0 * s.cpus().len() as f64
}
fn busy(a: &App) -> Result<bool> { a.db.read(|c| Ok(c.query_row("SELECT EXISTS(SELECT 1 FROM jobs WHERE state='running')", [], |r| r.get(0))?)) }
/// Whatever happens to a run, work in the background goes on after it.
struct Hold(Arc<App>);
impl Hold {
    fn new(a: Arc<App>) -> Self { a.work.hold(true); Self(a) }
}
impl Drop for Hold {
    fn drop(&mut self) {
        *self.0.speed.now.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.0.work.hold(false);
        self.0.timings.told(&self.0, false);
    }
}
fn step(a: &App, f: impl FnOnce(&mut SpeedNow)) { if let Some(n) = a.speed.now.lock().unwrap().as_mut() { f(n) } }

/// Who a run asks as: with the proof of someone who started it, or by itself as the person who planned it.
enum By { Someone(HeaderMap), Plan(i64) }
async fn go(a: Arc<App>, hold: Hold, s: SpeedSuite, run: i64, times: u32, by: By) -> Result<()> {
    let (headers, planned) = match by {
        By::Someone(h) => (h, None),
        By::Plan(person) => (HeaderMap::from_iter([(header::HOST, HeaderValue::from_static("localhost")), (header::ORIGIN, HeaderValue::from_static("http://localhost"))]), Some(person)),
    };
    let settle = if planned.is_some() { SETTLE_AT_NIGHT } else { SETTLE };
    let (from, at) = (Instant::now(), crate::db::now());
    let is_busy = || { let a = a.clone(); blocking(move || busy(&a)) };
    while is_busy().await.unwrap_or(false) && from.elapsed() < settle && !a.speed.stop.load(Relaxed) { tokio::time::sleep(Duration::from_millis(300)).await; }
    let mut disturbed = is_busy().await.unwrap_or(false);
    if disturbed && planned.is_some() { return missed(&a, s.id) }
    step(&a, |n| n.settling = false);
    a.timings.told(&a, true);
    let (b, asked) = (a.clone(), s.requests.clone());
    let paths = tokio::task::spawn_blocking(move || asked.iter().map(|r| filled(&b, &r.path)).collect::<Result<Vec<_>>>()).await??;
    let mut all: Vec<(SpeedResult, Tally)> = s.requests.iter().zip(&paths).map(|(r, p)| (SpeedResult { asked: r.clone(), passed: None, error: p.as_ref().err().cloned(), took: None, each_ms: vec![], change: None }, Tally::default())).collect();
    let router = serve::router(a.clone());
    let (begun, mut rounds, mut looks) = (Instant::now(), 0, vec![]);
    // Each once, then all again: what slows this computer down for a while is then spread over all of them.
    'run: for round in 0..WARM + times {
        // Up to about 30 looks in a run, so that they add a few seconds at most.
        if round % times.div_ceil(30) == 0 { let n = tokio::task::spawn_blocking(others).await?; looks.push(n); }
        for ((t, tally), path) in all.iter_mut().zip(&paths) {
            if a.speed.stop.load(Relaxed) || begun.elapsed() > LONGEST { break 'run }
            // Someone who watches at night comes first.
            if planned.is_some() && crate::work::playing(&a) { return missed(&a, s.id) }
            step(&a, |n| n.done += 1);
            let (Ok(path), None) = (path, &t.error) else { continue };
            // With the proof of who started it: a run can't ask for what they couldn't.
            let mut r = Request::builder().method(if t.asked.method == SpeedMethod::Get { "GET" } else { "POST" }).uri(format!("/api/v1{path}")).header(header::ACCEPT_ENCODING, "gzip").header(header::CONTENT_TYPE, "application/json");
            for (k, v) in &headers { r = r.header(k, v); }
            if let Some(id) = planned { r = r.extension(Inside(id)); }
            let r = match r.body(t.asked.body.as_ref().map_or(Body::empty(), |b| Body::from(b.to_string()))) { Ok(r) => r, Err(e) => { t.error = Some(format!("This address can't be asked: {e}")); continue } };
            let router = router.clone();
            let (out, took) = crate::timing::measure(async move {
                tokio::time::timeout(PATIENCE, async move { let x = router.oneshot(r).await.unwrap_or_else(|e| match e {}); let s = x.status(); (s, to_bytes(x.into_body(), 64 << 20).await) }).await
            }).await;
            match out {
                Err(_) => t.error = Some(format!("No answer in {} seconds", PATIENCE.as_secs())),
                // A plugin can have nothing to say yet, which isn't a fault of the suite that comes with Alcova.
                Ok((status, _)) if s.id == 0 && status.is_client_error() && t.asked.path.starts_with("/plugins/") => t.error = Some(String::new()),
                Ok((status, b)) if !status.is_success() => t.error = Some(format!("It answered with error {}{}", status.as_u16(), b.ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| Some(format!(": {}", v["error"]["message"].as_str()?))).unwrap_or_default())),
                Ok((_, Err(_))) => t.error = Some("Its answer stopped halfway".into()),
                Ok(_) if round >= WARM => { t.each_ms.push(took.ms()); tally.add(took); }
                Ok(_) => {}
            }
        }
        if round >= WARM { rounds += 1; }
    }
    let others = (looks.iter().sum::<f64>() / looks.len().max(1) as f64 * 100.0).round() / 100.0;
    disturbed |= is_busy().await.unwrap_or(false) || others >= CALM;
    for (t, tally) in &mut all {
        if t.each_ms.is_empty() { if t.asked.limit_ms.is_some() && t.error.is_some() { t.passed = Some(false) } continue }
        let took = tally.told(&t.asked.name);
        t.passed = t.asked.limit_ms.map(|l| t.error.is_none() && took.typical() <= l);
        t.took = Some(took);
    }
    let requests: Vec<SpeedResult> = all.into_iter().map(|x| x.0).filter(|t| t.error.as_deref() != Some("")).collect();
    let passed = { let l: Vec<bool> = requests.iter().filter_map(|t| t.passed).collect(); (!l.is_empty()).then(|| l.into_iter().all(|p| p)) };
    let typical = requests.iter().filter_map(|t| Some(t.took.as_ref()?.typical())).sum::<f64>();
    // Nobody asked for this one, and it can't be compared.
    if disturbed && planned.is_some() { return missed(&a, s.id) }
    // Stopped before any round was done: nothing to keep.
    if rounds == 0 { return Ok(()) }
    tokio::task::spawn_blocking(move || {
        let a = &hold.0;
        let scenes = a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM scenes", [], |r| r.get(0))?))?;
        let about = SpeedRunAbout { id: run, suite: s.id, name: s.name, at, took_s: (from.elapsed().as_secs_f64() * 10.0).round() / 10.0, version: env!("CARGO_PKG_VERSION").into(), optimized: !cfg!(debug_assertions), system: std::env::consts::OS.into(), threads: std::thread::available_parallelism().map_or(1, |n| n.get()), scenes, times: rounds, disturbed, planned: planned.is_some(), others, passed, typical_ms: (typical * 100.0).round() / 100.0 };
        tracing::info!("Speed test {}: {} rounds in {:.1} s{}", about.name, rounds, about.took_s, match passed { Some(true) => ", within its limits", Some(false) => ", not within its limits", None => "" });
        let suite = about.suite;
        save(&file(a, run), &SpeedRun { about, requests })?;
        if planned.is_some() {
            change_plans(a, |l| for p in l.iter_mut().filter(|p| p.told.suite == suite) { (p.told.last_at, p.told.missed_at) = (Some(at), None); })?;
            *a.speed.again.lock().unwrap() = None;
            tidy(a, suite)?;
        }
        Ok(())
    }).await?
}

// By itself -------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum SpeedEvery { Night, Week }
impl SpeedEvery {
    /// Less than a whole day or week, as the last one can have begun late in the night.
    fn gap(self) -> i64 { match self { Self::Night => 20 * 3600, Self::Week => 6 * 86400 + 43200 } }
}
/// A suite that runs by itself at night, while nothing else goes on
#[derive(Serialize, Deserialize, ToSchema, Clone)]
struct SpeedPlan { suite: i64, every: SpeedEvery, times: u32, /** When it last did, in seconds since 1970 */ last_at: Option<i64>, /** When it was last too busy for it, if it didn't run since */ missed_at: Option<i64> }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"every": "night", "times": 30}))]
struct NewSpeedPlan { every: SpeedEvery, /** How often each request is asked, from 10 to 200 */ times: u32 }
/// With the person it asks as.
#[derive(Serialize, Deserialize)]
struct Plan { #[serde(flatten)] told: SpeedPlan, person: i64 }
fn all_plans(a: &App) -> Result<Vec<Plan>> { Ok(load(&folder(a).join("plans.json"))?.unwrap_or_default()) }
fn change_plans(a: &App, f: impl FnOnce(&mut Vec<Plan>)) -> Result<()> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut l = all_plans(a)?;
    f(&mut l);
    save(&folder(a).join("plans.json"), &l)
}
fn unplan(a: &App, suite: i64) -> Result<()> { if all_plans(a)?.iter().any(|p| p.told.suite == suite) { change_plans(a, |l| l.retain(|p| p.told.suite != suite))?; } Ok(()) }
fn missed(a: &App, suite: i64) -> Result<()> {
    tracing::info!("A speed test waits, as other work goes on");
    change_plans(a, |l| for p in l.iter_mut().filter(|p| p.told.suite == suite) { p.told.missed_at = Some(crate::db::now()); })
}
/// Removes the oldest runs a suite did by itself.
fn tidy(a: &App, suite: i64) -> Result<()> {
    let mut kept = 0;
    for id in all_runs(a)? {
        let Ok(Some(r)) = load::<SpeedRunAbout>(&file(a, id)) else { continue };
        if r.planned && r.suite == suite { kept += 1; if kept > KEPT { std::fs::remove_file(file(a, id))?; } }
    }
    Ok(())
}
/// Starts a suite that should run by itself now.
pub fn due(a: &Arc<App>) -> Result<()> {
    if !folder(a).join("plans.json").exists() { return Ok(()) }
    due_at(a, a.db.read(crate::work::hour)?, crate::db::now())
}
fn due_at(a: &Arc<App>, hour: i64, now: i64) -> Result<()> {
    if !NIGHT.contains(&hour) || a.speed.running() || a.speed.again.lock().unwrap().is_some_and(|t| t > Instant::now()) { return Ok(()) }
    let Some(p) = all_plans(a)?.into_iter().filter(|p| p.told.last_at.is_none_or(|at| now - at >= p.told.every.gap())).min_by_key(|p| p.told.last_at) else { return Ok(()) };
    let id = p.told.suite;
    if !a.db.read(|c| auth::person(c, p.person, auth::Scope::Admin, None))?.is_some_and(|w| w.admin) {
        tracing::warn!("A speed test no longer runs by itself: who planned it isn't an administrator any more");
        return unplan(a, id)
    }
    *a.speed.again.lock().unwrap() = Some(Instant::now() + AGAIN);
    if crate::work::playing(a) || others() >= CALM { return missed(a, id) }
    let s = suite(a, id)?;
    let Some(on) = a.work.on.get().cloned().or_else(|| tokio::runtime::Handle::try_current().ok()) else { return Ok(()) };
    let last = all_runs(a)?.first().copied().unwrap_or(0);
    // Someone can have been quicker.
    let _ = begin(a, &on, s, last + 1, p.told.times, By::Plan(p.person));
    Ok(())
}
/// The suites that run by themselves
#[utoipa::path(get, path = "/speed/plans", tag = "Server", responses((status = 200, body = Vec<SpeedPlan>)))]
async fn plans(State(a): S, who: Who) -> R<Json<Vec<SpeedPlan>>> { who.must_administer()?; blocking(move || Ok(Json(all_plans(&a)?.into_iter().map(|p| p.told).collect()))).await }
/// Let a suite run by itself
///
/// Between 1 and 6 at night on the clock of the server, while nobody watches and nothing else goes on. When it is too busy, it is
/// tried again 15 minutes later. It asks as the person who set this. The newest 100 of these runs are kept.
#[utoipa::path(put, path = "/speed/plans/{suite}", tag = "Server", params(("suite" = i64, Path)), request_body = NewSpeedPlan, responses((status = 200, body = SpeedPlan)))]
async fn set_plan(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<NewSpeedPlan>) -> R<Json<SpeedPlan>> {
    who.must_administer()?;
    if !TIMES.contains(&b.times) { return Err(Problem::field("times", "From 10 to 200")) }
    blocking(move || {
        suite(&a, id)?;
        let mut told = SpeedPlan { suite: id, every: b.every, times: b.times, last_at: None, missed_at: None };
        change_plans(&a, |l| {
            if let Some(old) = l.iter().find(|p| p.told.suite == id) { told.last_at = old.told.last_at; }
            l.retain(|p| p.told.suite != id);
            l.push(Plan { told: told.clone(), person: who.id });
        })?;
        Ok(Json(told))
    }).await
}
/// A suite no longer runs by itself. Its runs stay
#[utoipa::path(delete, path = "/speed/plans/{suite}", tag = "Server", params(("suite" = i64, Path)), responses((status = 204)))]
async fn drop_plan(State(a): S, who: Who, Path(id): Path<i64>) -> R<StatusCode> { who.must_administer()?; blocking(move || { unplan(&a, id)?; Ok(StatusCode::NO_CONTENT) }).await }

// Comparing -------------------------------------------------------------------------------------

fn at(sorted: &[f64], q: f64) -> f64 { sorted[((sorted.len() - 1) as f64 * q).round() as usize] }
/// Chosen with runs of one build on a computer that did nothing else: of 102 comparisons, one wrongly found a difference. It has to
/// be 10% and 0.1 ms or more, for the typical time and for the quick quarter alike, and too unlikely for chance (a rank test: 3.3
/// standard deviations). With other programs busy all times of a run can double, and then nothing can be said.
fn compared(before: &[f64], now: &[f64], calm: bool) -> Option<SpeedChange> {
    if before.len() < *TIMES.start() as usize || now.len() < *TIMES.start() as usize { return None }
    let sorted = |l: &[f64]| { let mut l = l.to_vec(); l.sort_unstable_by(f64::total_cmp); l };
    let (b, n) = (sorted(before), sorted(now));
    let (mb, mn) = (at(&b, 0.5), at(&n, 0.5));
    let share = |q: f64| at(&n, q) / at(&b, q).max(1e-6) - 1.0;
    let larger: f64 = b.iter().flat_map(|x| n.iter().map(move |y| if y > x { 1.0 } else if y == x { 0.5 } else { 0.0 })).sum();
    let (i, j) = (b.len() as f64, n.len() as f64);
    let sure = (larger - i * j / 2.0).abs() / (i * j * (i + j + 1.0) / 12.0).sqrt() > 3.3;
    let (quick, typical) = (share(0.25), share(0.5));
    let clear = sure && (mn - mb).abs() >= 0.1 && quick.abs() >= 0.1 && typical.abs() >= 0.1 && quick * typical > 0.0;
    let verdict = if !calm { SpeedVerdict::Unsure } else if !clear { SpeedVerdict::Same } else if mn < mb { SpeedVerdict::Faster } else { SpeedVerdict::Slower };
    Some(SpeedChange { before_ms: mb, percent: (typical * 1000.0).round() / 10.0, verdict })
}

// Asking for it ---------------------------------------------------------------------------------

/// Suites of requests for speed tests. The first comes with Alcova
#[utoipa::path(get, path = "/speed/suites", tag = "Server", responses((status = 200, body = Vec<SpeedSuite>)))]
async fn suites(State(a): S, who: Who) -> R<Json<Vec<SpeedSuite>>> { who.must_administer()?; blocking(move || { let mut l = vec![standard(&a)?]; l.extend(own(&a)?.suites); Ok(Json(l)) }).await }
/// A new suite. Only requests that change nothing can be in it
#[utoipa::path(post, path = "/speed/suites", tag = "Server", request_body = NewSpeedSuite, responses((status = 201, body = SpeedSuite)))]
async fn add(State(a): S, who: Who, Json(b): Json<NewSpeedSuite>) -> R<(StatusCode, Json<SpeedSuite>)> {
    who.must_administer()?;
    blocking(move || { let s = checked(&a, b, 0)?; change(&a, |all| { let s = SpeedSuite { id: all.next, ..s }; all.next += 1; all.suites.push(s.clone()); Ok((StatusCode::CREATED, Json(s))) }) }).await
}
/// Another name and other requests for a suite
#[utoipa::path(put, path = "/speed/suites/{id}", tag = "Server", params(("id" = i64, Path)), request_body = NewSpeedSuite, responses((status = 200, body = SpeedSuite)))]
async fn replace(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<NewSpeedSuite>) -> R<Json<SpeedSuite>> {
    who.must_administer()?;
    blocking(move || { let s = checked(&a, b, id)?; change(&a, |all| { *all.suites.iter_mut().find(|s| s.id == id).ok_or_else(Problem::not_found)? = s.clone(); Ok(Json(s)) }) }).await
}
/// Remove a suite. What came out of its runs stays
#[utoipa::path(delete, path = "/speed/suites/{id}", tag = "Server", params(("id" = i64, Path)), responses((status = 204)))]
async fn remove(State(a): S, who: Who, Path(id): Path<i64>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || {
        change(&a, |all| { let n = all.suites.len(); all.suites.retain(|s| s.id != id); if all.suites.len() == n { return Err(Problem::not_found().into()) } Ok(()) })?;
        unplan(&a, id)?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"times": 30}))]
struct SpeedTimes { /** How often each request is asked, from 10 to 200. Two rounds that don't count come before */ times: u32 }
/// SpeedRun a suite
///
/// It asks all its requests one after the other, and that as often as asked for. Work in the background waits meanwhile. One runs
/// at a time; `GET /speed/now` says how far it is, and `GET /speed/runs/{id}` has what came out.
#[utoipa::path(post, path = "/speed/suites/{id}/run", tag = "Server", params(("id" = i64, Path)), request_body = SpeedTimes, responses((status = 202, body = SpeedNow)))]
async fn run(State(a): S, who: Who, Path(id): Path<i64>, h: HeaderMap, Json(b): Json<SpeedTimes>) -> R<(StatusCode, Json<SpeedNow>)> {
    who.must_administer()?;
    if !TIMES.contains(&b.times) { return Err(Problem::field("times", "From 10 to 200")) }
    let c = a.clone();
    let (s, last) = blocking(move || Ok((suite(&c, id)?, all_runs(&c)?.first().copied().unwrap_or(0)))).await?;
    let headers = [header::HOST, header::ORIGIN, header::COOKIE, header::AUTHORIZATION].into_iter().filter_map(|k| Some((k.clone(), h.get(&k)?.clone()))).collect();
    let now = begin(&a, &tokio::runtime::Handle::current(), s, last + 1, b.times, By::Someone(headers)).ok_or_else(|| Problem::new(StatusCode::CONFLICT, "busy", "A speed test is running already"))?;
    Ok((StatusCode::ACCEPTED, Json(now)))
}
/// Nothing if one runs already.
fn begin(a: &Arc<App>, on: &tokio::runtime::Handle, s: SpeedSuite, run: i64, times: u32, by: By) -> Option<SpeedNow> {
    let now = SpeedNow { run, suite: s.id, name: s.name.clone(), settling: true, done: 0, total: s.requests.len() * (times + WARM) as usize };
    {
        let mut n = a.speed.now.lock().unwrap();
        if n.is_some() { return None }
        *n = Some(now.clone());
    }
    a.speed.stop.store(false, Relaxed);
    let (a, hold) = (a.clone(), Hold::new(a.clone()));
    on.spawn(async move { if let Err(e) = go(a, hold, s, run, times, by).await { tracing::warn!("a speed test didn't work: {e:#}"); } });
    Some(now)
}
/// The speed test that runs now, or null
#[utoipa::path(get, path = "/speed/now", tag = "Server", responses((status = 200, body = Option<SpeedNow>)))]
async fn now(State(a): S, who: Who) -> R<Json<Option<SpeedNow>>> { who.must_administer()?; Ok(Json(a.speed.now.lock().unwrap().clone())) }
/// Stop the speed test that runs. The rounds it did are kept
#[utoipa::path(delete, path = "/speed/now", tag = "Server", responses((status = 204)))]
async fn stop(State(a): S, who: Who) -> R<StatusCode> { who.must_administer()?; a.speed.stop.store(true, Relaxed); Ok(StatusCode::NO_CONTENT) }
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Of { /** Only those of this suite */ suite: Option<i64> }
/// What came out of speed tests, newest first
#[utoipa::path(get, path = "/speed/runs", tag = "Server", params(Of), responses((status = 200, body = Vec<SpeedRunAbout>)))]
async fn runs(State(a): S, who: Who, Query(q): Query<Of>) -> R<Json<Vec<SpeedRunAbout>>> {
    who.must_administer()?;
    blocking(move || {
        let mut out = vec![];
        for id in all_runs(&a)? { match load::<SpeedRunAbout>(&file(&a, id)) { Ok(Some(r)) if q.suite.is_none_or(|s| s == r.suite) => out.push(r), Ok(_) => {} Err(e) => tracing::warn!("{e:#}") } }
        Ok(Json(out))
    }).await
}
/// One request in one run
#[derive(Serialize, ToSchema)]
struct SpeedPoint { /** The number of the run */ run: i64, ms: f64, p95_ms: f64, /** Next to the last run before it that wasn't disturbed, where there is a clear change */ change: Option<SpeedChange> }
#[derive(Serialize, ToSchema)]
struct SpeedLine { /** As it is in the newest run */ asked: SpeedRequest, /** Oldest first. A run without an answer to it isn't there */ points: Vec<SpeedPoint> }
/// How long the requests of a suite took over time
#[derive(Serialize, ToSchema)]
struct SpeedHistory { /** Whether these are runs of a release. The two kinds are never mixed */ optimized: bool, /** There are runs of the other kind too */ others: bool, /** Oldest first */ runs: Vec<SpeedRunAbout>, requests: Vec<SpeedLine> }
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Past { suite: i64, /** Runs of a release or of a development build. As the newest run if left out */ optimized: Option<bool> }
/// How long each request of a suite took in its last 50 runs, and where that clearly changed
#[utoipa::path(get, path = "/speed/history", tag = "Server", params(Past), responses((status = 200, body = SpeedHistory)))]
async fn history(State(a): S, who: Who, Query(q): Query<Past>) -> R<Json<SpeedHistory>> {
    who.must_administer()?;
    blocking(move || {
        let (mut optimized, mut others, mut runs) = (q.optimized, false, vec![]);
        for id in all_runs(&a)? {
            let about = match load::<SpeedRunAbout>(&file(&a, id)) { Ok(Some(r)) if r.suite == q.suite => r, Ok(_) => continue, Err(e) => { tracing::warn!("{e:#}"); continue } };
            if about.optimized != *optimized.get_or_insert(about.optimized) { others = true; continue }
            if runs.len() < 50 && let Some(r) = load::<SpeedRun>(&file(&a, id))? { runs.push(r); }
        }
        runs.reverse();
        let requests = runs.last().map_or(&[][..], |r| &r.requests).iter().map(|last| {
            let mut before: Option<&[f64]> = None;
            let points = runs.iter().filter_map(|r| {
                let t = r.requests.iter().find(|t| t.asked.same(&last.asked))?;
                let took = t.took.as_ref()?;
                let calm = !r.about.disturbed;
                let change = before.filter(|_| calm).and_then(|b| compared(b, &t.each_ms, true)).filter(|c| c.verdict != SpeedVerdict::Same);
                if calm { before = Some(&t.each_ms); }
                Some(SpeedPoint { run: r.about.id, ms: took.typical(), p95_ms: took.slow(), change })
            }).collect();
            SpeedLine { asked: last.asked.clone(), points }
        }).collect();
        Ok(Json(SpeedHistory { optimized: optimized.unwrap_or(!cfg!(debug_assertions)), others, requests, runs: runs.iter().map(|r| r.about.clone()).collect() }))
    }).await
}
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Next { /** The number of another run to compare it with */ to: Option<i64> }
/// What came out of one speed test, for each request, also next to another run
#[utoipa::path(get, path = "/speed/runs/{id}", tag = "Server", params(("id" = i64, Path), Next), responses((status = 200, body = SpeedRun)))]
async fn one(State(a): S, who: Who, Path(id): Path<i64>, Query(q): Query<Next>) -> R<Json<SpeedRun>> {
    who.must_administer()?;
    blocking(move || {
        let get = |id: i64| -> Result<SpeedRun> { load(&file(&a, id))?.ok_or_else(|| Problem::not_found().into()) };
        let mut r = get(id)?;
        if let Some(to) = q.to {
            let other = get(to)?;
            if other.about.optimized != r.about.optimized { return Err(Problem::field("to", "A development build and a release can't be compared").into()) }
            for t in &mut r.requests {
                let Some(o) = other.requests.iter().find(|o| o.asked.same(&t.asked)) else { continue };
                t.change = compared(&o.each_ms, &t.each_ms, !(r.about.disturbed || other.about.disturbed));
            }
        }
        Ok(Json(r))
    }).await
}
/// Forget what came out of one speed test
#[utoipa::path(delete, path = "/speed/runs/{id}", tag = "Server", params(("id" = i64, Path)), responses((status = 204)))]
async fn forget(State(a): S, who: Who, Path(id): Path<i64>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || match std::fs::remove_file(file(&a, id)) { Ok(()) => Ok(StatusCode::NO_CONTENT), Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Problem::not_found().into()), Err(e) => Err(e.into()) }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Client, library};
    async fn done(c: &Client<'_>) { for _ in 0..600 { if c.ask("GET", "/speed/now", None).await.json().is_null() { return } tokio::time::sleep(Duration::from_millis(100)).await; } panic!("it never ends") }

    #[test]
    fn only_a_clear_difference_counts() {
        let around = |m: f64| (0..20).map(|i| m + (i % 5) as f64 * 0.2 - 0.4).collect::<Vec<_>>();
        let of = |a: f64, b: f64| compared(&around(a), &around(b), true).unwrap().verdict;
        assert_eq!((of(10.0, 12.0), of(12.0, 10.0), of(10.0, 10.1), of(10.0, 10.0)), (SpeedVerdict::Slower, SpeedVerdict::Faster, SpeedVerdict::Same, SpeedVerdict::Same));
        // Far apart, and all over the place: no one can tell.
        let wild: Vec<f64> = (0..20).map(|i| if i % 2 == 0 { 2.0 } else { 40.0 }).collect();
        assert_eq!(compared(&wild, &around(20.0), true).unwrap().verdict, SpeedVerdict::Same);
        // Small times differ by much in percent and by nothing in truth.
        assert_eq!(compared(&[0.10; 20], &[0.15; 20], true).unwrap().verdict, SpeedVerdict::Same);
        assert_eq!(compared(&around(10.0), &around(20.0), false).unwrap().verdict, SpeedVerdict::Unsure);
        assert_eq!(compared(&[1.0; 3], &[9.0; 20], true), None);
        assert_eq!(compared(&[10.0; 20], &[5.0; 20], true).unwrap(), SpeedChange { before_ms: 10.0, percent: -50.0, verdict: SpeedVerdict::Faster });
    }
    #[test]
    fn what_can_be_in_a_suite_is_a_request_there_is() {
        let all: Value = serde_json::from_str(&serve::description()).unwrap();
        for (method, list) in [("get", GETS), ("post", POSTS)] {
            for p in list { assert!(all["paths"].as_object().unwrap().iter().any(|(k, v)| v.get(method).is_some() && fits(p, k.strip_prefix("/api/v1").unwrap())), "{method} {p}"); }
        }
        for p in NOT { assert!(all["paths"].get(format!("/api/v1{p}")).is_some() && GETS.iter().any(|g| fits(g, p)), "{p}"); }
        // A pattern with a place for anything also lets in what is called otherwise there. Each of those has to be meant.
        for (k, v) in all["paths"].as_object().unwrap() {
            let p = k.strip_prefix("/api/v1").unwrap();
            if v.get("get").is_some() && !p.contains('{') && !GETS.contains(&p) && !NOT.contains(&p) { assert!(!GETS.iter().any(|g| fits(g, p)), "{p} is let in by a pattern"); }
        }
    }
    #[tokio::test]
    async fn only_what_changes_nothing() {
        let t = tempfile::tempdir().unwrap();
        let a = library(t.path(), 5);
        crate::plugin_api_tests::played(&a);
        let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
        one.ask("PUT", "/plugins/played", Some(json!({"on": true}))).await;
        let suite = |method: &str, path: &str| json!({"name": "Mine", "requests": [{"method": method, "path": path}]});
        for (m, p) in [("POST", "/scans"), ("GET", "/events"), ("GET", "/link-icon?host=example.org"), ("GET", "/scenes/find-details"), ("GET", "/scenes/../config"), ("GET", "/scenes/%2e%2e"), ("GET", "/config"), ("GET", "/log"), ("GET", "/speed/now"), ("GET", "/server/timings"), ("GET", "/stash"), ("GET", "http://example.org/"), ("POST", "/plugins/none/api/do"), ("POST", "/tags"), ("GET", "")] {
            assert_eq!(one.ask("POST", "/speed/suites", Some(suite(m, p))).await.status, 400, "{m} {p}");
        }
        for (m, p) in [("GET", "/api/v1/scenes/1"), ("GET", "/search?q=an"), ("POST", "/scenes/query")] { assert_eq!(one.ask("POST", "/speed/suites", Some(suite(m, p))).await.status, 201, "{m} {p}"); }
        for b in [json!({"name": " ", "requests": [{"method": "GET", "path": "/tags"}]}), json!({"name": "x", "requests": []}), json!({"name": "x", "requests": [{"method": "GET", "path": "/tags"}, {"method": "GET", "path": "/tags"}]}), json!({"name": "x", "requests": [{"method": "GET", "path": "/tags", "limit_ms": 0}]})] {
            assert_eq!(one.ask("POST", "/speed/suites", Some(b.clone())).await.status, 400, "{b}");
        }
        assert_eq!(one.ask("POST", "/speed/suites", Some(suite("DELETE", "/tags"))).await.status, 422);
        assert_eq!(two.ask("GET", "/speed/suites", None).await.status, 403);
        assert_eq!(two.ask("POST", "/speed/suites/0/run", Some(json!({"times": 10}))).await.status, 403);
    }
    #[tokio::test]
    async fn a_run_measures_says_whether_it_passed_and_is_compared() {
        let t = tempfile::tempdir().unwrap();
        let a = library(t.path(), 20);
        let one = Client::signed_in(&a, "One").await;
        let s = one.ask("POST", "/speed/suites", Some(json!({"name": "Mine", "requests": [{"name": "Tags", "method": "GET", "path": "/tags", "limit_ms": 60000}, {"method": "GET", "path": "/scenes/{scene}"}, {"name": "Gone", "method": "GET", "path": "/scenes/99999"}]}))).await.json();
        assert_eq!(s["requests"][1]["name"], "GET /scenes/{scene}");
        assert_eq!(one.ask("POST", "/speed/suites/1/run", Some(json!({"times": 9}))).await.status, 400);
        assert_eq!(one.ask("POST", "/speed/suites/9/run", Some(json!({"times": 10}))).await.status, 404);
        let r = one.ask("POST", "/speed/suites/1/run", Some(json!({"times": 10}))).await;
        assert_eq!((r.status.as_u16(), r.json()["total"].clone()), (202, json!(36)));
        done(&one).await;
        // Timings are off, and a run has its own: nothing of it is kept there, and work goes on after it.
        assert!(!a.timings.on() && !a.work.settings().paused);
        let r = one.ask("GET", "/speed/runs/1", None).await.json();
        assert_eq!((&r["passed"], &r["times"], &r["optimized"], &r["scenes"]), (&json!(true), &json!(10), &json!(false), &json!(20)), "{r}");
        let q = &r["requests"];
        assert_eq!((q[0]["each_ms"].as_array().unwrap().len(), &q[0]["took"]["count"], &q[0]["passed"], &q[1]["passed"]), (10, &json!(10), &json!(true), &Value::Null), "{r}");
        assert!(q[1]["took"]["database"]["total_ms"].as_f64().unwrap() > 0.0 && !q[1]["took"]["queries"].as_array().unwrap().is_empty(), "{r}");
        assert!(q[2]["took"].is_null() && q[2]["error"].as_str().unwrap().contains("404"), "{r}");
        // One with a limit it can't keep.
        assert_eq!(one.ask("PUT", "/speed/suites/1", Some(json!({"name": "Mine", "requests": [{"name": "Tags", "method": "GET", "path": "/tags", "limit_ms": 0.1}]}))).await.status, 200);
        assert_eq!(one.ask("POST", "/speed/suites/1/run", Some(json!({"times": 10}))).await.status, 202);
        done(&one).await;
        let r = one.ask("GET", "/speed/runs/2?to=1", None).await.json();
        assert_eq!((&r["passed"], r["requests"][0]["change"]["before_ms"].is_number()), (&json!(false), true), "{r}");
        let all = one.ask("GET", "/speed/runs?suite=1", None).await.json();
        assert_eq!(all.as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(one.ask("GET", "/speed/runs?suite=5", None).await.json(), json!([]));
        // A release isn't compared with a development build.
        let text = std::fs::read_to_string(file(&a, 1)).unwrap().replace("\"optimized\": false", "\"optimized\": true");
        std::fs::write(file(&a, 1), text).unwrap();
        assert_eq!(one.ask("GET", "/speed/runs/2?to=1", None).await.status, 400);
        assert_eq!((one.ask("DELETE", "/speed/runs/1", None).await.status.as_u16(), one.ask("GET", "/speed/runs/1", None).await.status.as_u16()), (204, 404));
        assert_eq!((one.ask("DELETE", "/speed/suites/1", None).await.status.as_u16(), one.ask("DELETE", "/speed/suites/1", None).await.status.as_u16()), (204, 404));
    }
    #[tokio::test]
    async fn history_says_where_it_changed() {
        let t = tempfile::tempdir().unwrap();
        let a = library(t.path(), 5);
        let one = Client::signed_in(&a, "One").await;
        one.ask("POST", "/speed/suites", Some(json!({"name": "Mine", "requests": [{"name": "Tags", "method": "GET", "path": "/tags"}]}))).await;
        assert_eq!(one.ask("GET", "/speed/history?suite=1", None).await.json()["runs"], json!([]));
        assert_eq!(one.ask("POST", "/speed/suites/1/run", Some(json!({"times": 10}))).await.status, 202);
        done(&one).await;
        let first: SpeedRun = load(&file(&a, 1)).unwrap().unwrap();
        // Runs made from the real one: as fast, disturbed, twice as fast, a release, and of another suite.
        let made = |id: i64, ms: f64, disturbed: bool, optimized: bool, suite: i64| {
            let mut r = first.clone();
            (r.about.id, r.about.disturbed, r.about.optimized, r.about.suite) = (id, disturbed, optimized, suite);
            r.requests[0].each_ms = (0..20).map(|i| ms + f64::from(i % 5) * 0.1).collect();
            save(&file(&a, id), &r).unwrap();
        };
        for (id, ms, d, o, s) in [(1, 10.0, false, false, 1), (2, 10.1, false, false, 1), (3, 40.0, true, false, 1), (4, 5.0, false, false, 1), (5, 1.0, false, true, 1), (6, 1.0, false, false, 2)] { made(id, ms, d, o, s); }
        let h = one.ask("GET", "/speed/history?suite=1&optimized=false", None).await.json();
        let ids = |h: &Value| h["runs"].as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect::<Vec<_>>();
        assert_eq!((ids(&h), &h["others"]), (vec![1, 2, 3, 4], &json!(true)));
        let says: Vec<_> = h["requests"][0]["points"].as_array().unwrap().iter().map(|p| p["change"]["verdict"].as_str().unwrap_or("").to_string()).collect();
        assert_eq!(says, ["", "", "", "faster"], "{h}");
        // Left out, it is the kind of the newest run.
        let h = one.ask("GET", "/speed/history?suite=1", None).await.json();
        assert_eq!((ids(&h), &h["optimized"]), (vec![5], &json!(true)));
        // Another limit is still the same request, and another address isn't.
        let mut r: SpeedRun = load(&file(&a, 4)).unwrap().unwrap();
        r.requests[0].asked.limit_ms = Some(9.0); save(&file(&a, 4), &r).unwrap();
        assert_eq!(one.ask("GET", "/speed/history?suite=1&optimized=false", None).await.json()["requests"][0]["points"].as_array().unwrap().len(), 4);
        r.requests[0].asked.path = "/studios".into(); save(&file(&a, 4), &r).unwrap();
        assert_eq!(one.ask("GET", "/speed/history?suite=1&optimized=false", None).await.json()["requests"][0]["points"].as_array().unwrap().len(), 1);
    }
    #[tokio::test]
    async fn a_suite_runs_by_itself_at_night() {
        let t = tempfile::tempdir().unwrap();
        let a = library(t.path(), 5);
        let one = Client::signed_in(&a, "One").await;
        let now = crate::db::now();
        let count = async || one.ask("GET", "/speed/runs", None).await.json().as_array().unwrap().len();
        let made = one.ask("POST", "/speed/suites", Some(json!({"name": "Mine", "requests": [{"name": "Tags", "method": "GET", "path": "/tags"}, {"name": "Scenes", "method": "POST", "path": "/scenes/query", "body": {"limit": 5}}]}))).await;
        assert_eq!(made.status, 201);
        assert_eq!(one.ask("PUT", "/speed/plans/1", Some(json!({"every": "night", "times": 5}))).await.status, 400);
        assert_eq!(one.ask("PUT", "/speed/plans/9", Some(json!({"every": "night", "times": 10}))).await.status, 404);
        assert_eq!(one.ask("PUT", "/speed/plans/1", Some(json!({"every": "night", "times": 10}))).await.status, 200);
        // Not by day.
        for hour in [0, 6, 13] { due_at(&a, hour, now).unwrap(); assert!(!a.speed.running()); }
        due_at(&a, 2, now).unwrap();
        done(&one).await;
        // It asks as the person who planned it, signed in or not: both requests have an answer.
        let run = one.ask("GET", "/speed/runs/1", None).await.json();
        assert_eq!((&run["planned"], &run["disturbed"], &run["times"], &run["requests"][0]["error"], &run["requests"][1]["error"]), (&json!(true), &json!(false), &json!(10), &Value::Null, &Value::Null), "{run}");
        let plan = one.ask("GET", "/speed/plans", None).await.json()[0].clone();
        assert!(plan["last_at"].as_i64().unwrap() >= now && plan["missed_at"].is_null() && plan.get("person").is_none(), "{plan}");
        // Once a night, and once a week.
        due_at(&a, 5, now + 3 * 3600).unwrap();
        assert!(!a.speed.running());
        assert_eq!(one.ask("PUT", "/speed/plans/1", Some(json!({"every": "week", "times": 10}))).await.json()["last_at"], plan["last_at"]);
        due_at(&a, 2, now + 3 * 86400).unwrap();
        assert!(!a.speed.running());
        due_at(&a, 2, now + 7 * 86400).unwrap();
        done(&one).await;
        assert_eq!(count().await, 2);
        // While other work goes on it says so, and isn't tried again at once.
        a.db.write(|c| Ok(c.execute("INSERT INTO jobs(kind,state,item,options,created_at) VALUES('read','running',1,'{}',0)", [])?)).unwrap();
        due_at(&a, 2, now + 14 * 86400).unwrap();
        done(&one).await;
        a.db.write(|c| Ok(c.execute("DELETE FROM jobs", [])?)).unwrap();
        due_at(&a, 2, now + 14 * 86400).unwrap();
        assert!(!a.speed.running());
        assert_eq!(count().await, 2);
        assert!(one.ask("GET", "/speed/plans", None).await.json()[0]["missed_at"].is_i64());
        // Who isn't an administrator any more plans nothing.
        *a.speed.again.lock().unwrap() = None;
        change_plans(&a, |l| l[0].person = 2).unwrap();
        due_at(&a, 2, now + 14 * 86400).unwrap();
        assert!(!a.speed.running());
        assert_eq!(one.ask("GET", "/speed/plans", None).await.json(), json!([]));
        // A suite that goes takes its plan along.
        one.ask("PUT", "/speed/plans/1", Some(json!({"every": "night", "times": 10}))).await;
        one.ask("DELETE", "/speed/suites/1", None).await;
        assert_eq!(one.ask("GET", "/speed/plans", None).await.json(), json!([]));
    }
    #[tokio::test]
    async fn only_old_runs_by_itself_are_removed() {
        let t = tempfile::tempdir().unwrap();
        let a = library(t.path(), 5);
        for id in 1..=KEPT as i64 + 4 {
            let about = SpeedRunAbout { id, suite: 0, name: "Standard".into(), at: id, took_s: 1.0, version: "1".into(), optimized: true, system: "linux".into(), threads: 1, scenes: 1, times: 10, disturbed: false, planned: id != 2, others: 0.0, passed: None, typical_ms: 1.0 };
            save(&file(&a, id), &SpeedRun { about, requests: vec![] }).unwrap();
        }
        tidy(&a, 7).unwrap();
        assert_eq!(all_runs(&a).unwrap().len(), KEPT + 4);
        tidy(&a, 0).unwrap();
        assert_eq!(all_runs(&a).unwrap().into_iter().rev().take(3).collect::<Vec<_>>(), [2, 5, 6]);
    }
    #[tokio::test]
    async fn the_standard_one_works_and_can_be_stopped() {
        let t = tempfile::tempdir().unwrap();
        let a = library(t.path(), 20);
        let one = Client::signed_in(&a, "One").await;
        assert_eq!(one.ask("POST", "/speed/suites/0/run", Some(json!({"times": 10}))).await.status, 202);
        done(&one).await;
        let r = one.ask("GET", "/speed/runs/1", None).await.json();
        for q in r["requests"].as_array().unwrap() {
            // The made-up library has no videos and no files of pictures.
            if ["A frame of a video", "A small picture"].contains(&q["asked"]["name"].as_str().unwrap()) { continue }
            assert!(q["error"].is_null(), "{q}");
        }
        assert_eq!(one.ask("POST", "/speed/suites/0/run", Some(json!({"times": 200}))).await.status, 202);
        assert!(a.work.settings().paused);
        assert!(!std::fs::read_to_string(t.path().join("config.toml")).unwrap().contains("paused = true"));
        assert_eq!(one.ask("POST", "/speed/suites/0/run", Some(json!({"times": 10}))).await.status, 409);
        assert_eq!(one.ask("DELETE", "/speed/now", None).await.status, 204);
        done(&one).await;
        assert!(!a.work.settings().paused);
    }
}
