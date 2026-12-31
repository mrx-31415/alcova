//! Where the time of each request goes, for finding what is slow. Off unless the server is started with `--timings` or
//! `config.toml` says `timings = true`; then nothing here runs. What is kept says which kind of request it was and what was
//! asked of the database, never a name, a title, a search word or an id.
use crate::api::S;
use crate::auth::Who;
use crate::problem::{Json, Problem, Query, R};
use crate::App;
use axum::body::{Body, Bytes, HttpBody};
use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use rusqlite::trace::{TraceEvent, TraceEventCodes};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(timings, start_over)).routes(routes!(page)) }

/// From here on a request is slow, and gets a line in the log.
const SLOW: Duration = Duration::from_millis(100);
/// Of each kind this many of the last ones are kept, for the median and the slowest 5%.
const LAST: usize = 1000;
const SLOWEST: usize = 200;
const PAGES: usize = 60;

// One request -----------------------------------------------------------------------------------

/// What one request was busy with. Its work is done on other threads, which find it with `current`.
#[derive(Default)]
pub struct Trace(Mutex<Spent>);
#[derive(Default)]
struct Spent { /** Its address, if that says more than the pattern */ called: Option<String>, waited: Duration, worked: Duration, /** Times something was asked of the database, which can be inside each other */ database: Vec<(Instant, Instant)>, queries: Vec<(String, Duration)> }
impl Spent {
    /// A question that starts another one, for each row it gets, counts once.
    fn asked(&mut self, from: Instant, to: Instant) {
        let mut from = from;
        while let Some(l) = self.database.last().copied() && l.1 >= from { from = from.min(l.0); self.database.pop(); }
        self.database.push((from, to));
    }
    fn database(&self) -> Duration { self.database.iter().map(|(a, b)| *b - *a).sum() }
}
tokio::task_local! { static REQUEST: Arc<Trace>; static PERSON: (); }
thread_local! {
    static HERE: RefCell<Option<Arc<Trace>>> = const { RefCell::new(None) };
    /// Questions that aren't answered to the end yet.
    static OPEN: RefCell<Vec<(Instant, String)>> = const { RefCell::new(vec![]) };
    /// Whether this thread now works for someone who waits for it.
    static FOR_PERSON: Cell<bool> = const { Cell::new(false) };
    /// How long it stood in line since it began, which isn't work.
    static STOOD: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}
/// What is done in here is for someone who waits for it, also on the threads of `blocking`.
pub async fn for_person<T>(f: impl Future<Output = T>) -> T { PERSON.scope((), f).await }
pub fn for_a_person() -> bool { FOR_PERSON.get() }
/// Does this for someone who waits for it.
pub fn as_a_person<T>(f: impl FnOnce() -> T) -> T {
    // Also when it panics, as the thread is used again.
    struct Before(bool);
    impl Drop for Before { fn drop(&mut self) { FOR_PERSON.set(self.0); } }
    let _before = Before(FOR_PERSON.replace(true));
    f()
}
/// Tells requests with the same pattern apart, as plugins answer very different ones. Only for a name out of a short list.
pub fn called(path: String) { HERE.with_borrow(|h| if let Some(t) = h { t.0.lock().unwrap().called = Some(path); }); }
/// Counts time in line as waiting for the request this thread works for.
pub fn waited(d: Duration) {
    HERE.with_borrow(|h| if let Some(t) = h { t.0.lock().unwrap().waited += d; STOOD.set(STOOD.get() + d); });
}

/// Does this on a thread that may wait, and counts it for the request it is for.
pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, tokio::task::JoinError> {
    let person = PERSON.try_with(|_| ()).is_ok();
    let f = move || if person { as_a_person(f) } else { f() };
    let Ok(t) = REQUEST.try_with(Arc::clone) else { return tokio::task::spawn_blocking(f).await };
    let asked = Instant::now();
    tokio::task::spawn_blocking(move || {
        let began = Instant::now();
        // Also when it panics, as the thread is used again.
        struct Leave(Instant);
        impl Drop for Leave { fn drop(&mut self) {
            OPEN.with_borrow_mut(Vec::clear);
            if let Some(t) = HERE.with_borrow_mut(Option::take) { t.0.lock().unwrap().worked += self.0.elapsed().saturating_sub(STOOD.take()); }
        } }
        t.0.lock().unwrap().waited += began - asked;
        HERE.set(Some(t));
        let _leave = Leave(began);
        f()
    }).await
}
/// Waits for its turn, and counts that as waiting.
pub async fn turn<T>(f: impl Future<Output = T>) -> T {
    let Ok(t) = REQUEST.try_with(Arc::clone) else { return f.await };
    let from = Instant::now();
    let out = f.await;
    t.0.lock().unwrap().waited += from.elapsed();
    out
}
/// Tells how long everything this connection is asked takes.
pub fn listen(c: &mut rusqlite::Connection) -> rusqlite::Result<()> {
    // SQLite's own times are in whole milliseconds, so they are taken here.
    c.trace_v2(TraceEventCodes::SQLITE_TRACE_STMT | TraceEventCodes::SQLITE_TRACE_PROFILE, Some(|e: TraceEvent<'_>| {
        if HERE.with_borrow(Option::is_none) { return; }
        match e {
            // A trigger is told as a comment, and belongs to what set it off.
            TraceEvent::Stmt(_, said) if said.starts_with("--") => {}
            TraceEvent::Stmt(s, _) => { let sql = s.sql().into_owned(); OPEN.with_borrow_mut(|o| o.push((Instant::now(), sql))); }
            TraceEvent::Profile(s, _) => {
                let sql = s.sql();
                let Some((from, sql)) = OPEN.with_borrow_mut(|o| o.iter().rposition(|x| x.1 == sql).map(|i| o.remove(i))) else { return };
                let to = Instant::now();
                HERE.with_borrow(|h| if let Some(t) = h { let mut t = t.0.lock().unwrap(); t.asked(from, to); t.queries.push((sql, to - from)); });
            }
            _ => {}
        }
    }))
}
/// The question without anything that was put in it: text and numbers become `?`, and a long list of them one.
fn plain(sql: &str) -> String {
    let (mut out, mut it) = (String::new(), sql.chars().peekable());
    while let Some(c) = it.next() {
        match c {
            '\'' => { while let Some(c) = it.next() { if c == '\'' && it.next_if_eq(&'\'').is_none() { break; } } out.push('?'); }
            '0'..='9' if !out.ends_with(|c: char| c.is_alphanumeric() || c == '_') => {
                while it.next_if(|c| c.is_alphanumeric() || *c == '.').is_some() {}
                if !out.ends_with('?') { out.push('?'); }
            }
            c if c.is_whitespace() => if !out.ends_with(' ') { out.push(' '); },
            c => out.push(c),
        }
        while out.ends_with("?,?") { out.truncate(out.len() - 2); }
    }
    let out = out.trim();
    if out.chars().count() > 300 { out.chars().take(299).chain(['…']).collect() } else { out.into() }
}

// All of them -----------------------------------------------------------------------------------

#[derive(Default)]
struct Times { count: u64, total: Duration, worst: Duration, last: VecDeque<Duration> }
impl Times {
    fn add(&mut self, d: Duration) {
        (self.count, self.total, self.worst) = (self.count + 1, self.total + d, self.worst.max(d));
        if self.last.len() == LAST { self.last.pop_front(); }
        self.last.push_back(d);
    }
    fn told(&self) -> Took {
        let mut s: Vec<_> = self.last.iter().copied().collect();
        s.sort_unstable();
        let at = |q: f64| s.get((s.len() as f64 * q) as usize).copied().unwrap_or_default();
        Took { count: self.count, median_ms: ms(at(0.5)), p95_ms: ms(at(0.95)), worst_ms: ms(self.worst), total_ms: ms(self.total) }
    }
}
#[derive(Default)]
struct Kind { all: Times, waited: Times, database: Times, own: Times, sending: Times, bytes: u64, queries: HashMap<String, (u64, Duration, Duration)> }
#[derive(Default)]
struct Shown { first: Times, done: Times }
struct Kept { since: i64, kinds: BTreeMap<String, Kind>, pages: BTreeMap<String, Shown>, slowest: VecDeque<Slow> }
impl Default for Kept { fn default() -> Self { Self { since: crate::db::now(), kinds: Default::default(), pages: Default::default(), slowest: Default::default() } } }
/// What is known since the server started, or since it was asked to start over.
#[derive(Default)]
pub struct Timings(Mutex<Kept>);

fn ms(d: Duration) -> f64 { (d.as_secs_f64() * 10_000.0).round() / 10.0 }

/// Follows each request. What stays open on purpose, such as news for a page or a worker asking for its next job, isn't slow.
pub async fn follow(State(a): S, req: Request, next: Next) -> Response {
    // Only the pattern of the address is kept: `/scenes/{id}`.
    let Some(path) = req.extensions().get::<MatchedPath>().map(|p| p.as_str().trim_start_matches("/api/v1").to_string()) else { return next.run(req).await };
    if path == "/events" || path.starts_with("/work/") || path.starts_with("/server/timings") { return next.run(req).await; }
    let (method, trace, from) = (req.method().clone(), Arc::new(Trace::default()), Instant::now());
    let mut r = REQUEST.scope(trace.clone(), next.run(req)).await;
    let all = from.elapsed();
    let mut s = std::mem::take(&mut *trace.0.lock().unwrap());
    let kind = format!("{method} {}", s.called.take().unwrap_or(path));
    let database = s.database();
    let own = s.worked.saturating_sub(database);
    let header = format!("wait;dur={}, db;dur={}, own;dur={}, total;dur={}", ms(s.waited), ms(database), ms(own), ms(all));
    if let Ok(v) = HeaderValue::from_str(&header) { r.headers_mut().insert("server-timing", v); }
    let mut asked: HashMap<String, (u64, Duration, Duration)> = HashMap::new();
    let many = s.queries.len();
    for (q, d) in s.queries { let e = asked.entry(q).or_default(); *e = (e.0 + 1, e.1 + d, e.2.max(d)); }
    if all >= SLOW {
        let most = asked.iter().max_by_key(|x| x.1.1).map(|(q, x)| (plain(q), *x));
        let of = most.as_ref().map(|(q, (n, d, _))| format!(", most in {n} × {}: {q}", secs(*d))).unwrap_or_default();
        tracing::info!("Slow: {kind} {}: waited {}, database {} in {many} questions{of}, own work {}", secs(all), secs(s.waited), secs(database), secs(own));
    }
    {
        let mut k = a.timings.0.lock().unwrap();
        if all >= SLOW {
            if k.slowest.len() == SLOWEST { k.slowest.pop_front(); }
            k.slowest.push_back(Slow { at: crate::db::now(), request: kind.clone(), ms: ms(all), waited_ms: ms(s.waited), database_ms: ms(database), own_ms: ms(own), status: r.status().as_u16() });
        }
        let k = k.kinds.entry(kind.clone()).or_default();
        k.all.add(all); k.waited.add(s.waited); k.database.add(database); k.own.add(own);
        for (q, (n, d, w)) in asked {
            let q = plain(&q);
            if k.queries.len() >= 100 && !k.queries.contains_key(&q) { continue; }
            let e = k.queries.entry(q).or_default();
            *e = (e.0 + n, e.1 + d, e.2.max(w));
        }
    }
    r.map(|b| Body::new(Sending { b, a, kind, busy: Duration::ZERO, bytes: 0 }))
}
fn secs(d: Duration) -> String { format!("{:.3} s", d.as_secs_f64()) }

/// An answer on its way out. Making it smaller happens while it is sent, so that is counted here, without waiting for the network.
struct Sending { b: Body, a: Arc<App>, kind: String, busy: Duration, bytes: u64 }
impl HttpBody for Sending {
    type Data = Bytes;
    type Error = axum::Error;
    fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<http_body::Frame<Bytes>, axum::Error>>> {
        let from = Instant::now();
        let p = Pin::new(&mut self.b).poll_frame(cx);
        self.busy += from.elapsed();
        if let Poll::Ready(Some(Ok(f))) = &p && let Some(d) = f.data_ref() { self.bytes += d.len() as u64; }
        p
    }
    fn is_end_stream(&self) -> bool { self.b.is_end_stream() }
    fn size_hint(&self) -> http_body::SizeHint { self.b.size_hint() }
}
impl Drop for Sending {
    fn drop(&mut self) { if let Some(k) = self.a.timings.0.lock().unwrap_or_else(|e| e.into_inner()).kinds.get_mut(&self.kind) { k.sending.add(self.busy); k.bytes += self.bytes; } }
}

// Asking for them -------------------------------------------------------------------------------

/// Times in milliseconds. The median and `p95_ms` are of the last 1,000.
#[derive(Serialize, ToSchema)]
struct Took { count: u64, median_ms: f64, /** 95 of 100 were quicker */ p95_ms: f64, worst_ms: f64, /** All together */ total_ms: f64 }
#[derive(Serialize, ToSchema)]
struct RequestTook {
    /// Its kind, never which scene or what was searched
    #[schema(example = "GET /scenes/{id}")] request: String, #[serde(flatten)] all: Took,
    /// For its turn, or for a free thread
    waited: Took, database: Took, /** Everything else the server did for it */ own: Took,
    /// Making the answer smaller and reading files, while it was sent. Not the network
    sending: Took, /** Sent, all together */ bytes: u64, /** What took longest in the database, at most ten */ queries: Vec<QueryTook>,
}
#[derive(Serialize, ToSchema)]
struct QueryTook { /** The question, with `?` for what was put in it */ sql: String, count: u64, total_ms: f64, worst_ms: f64 }
#[derive(Serialize, ToSchema)]
struct PageTook { #[schema(example = "scenes")] page: String, /** Until something of it was there */ first: Took, /** Until it and its pictures were complete */ done: Took }
#[derive(Serialize, ToSchema, Clone)]
struct Slow { /** Seconds since 1970 */ at: i64, request: String, ms: f64, waited_ms: f64, database_ms: f64, own_ms: f64, status: u16 }
#[derive(Serialize, ToSchema)]
struct TimingReport {
    version: &'static str, /** False for a development build, which is several times slower */ optimized: bool, system: &'static str, threads: usize, /** In the library */ scenes: i64,
    /** Seconds since 1970 */ since: i64, until: i64,
    /// Pages as browsers saw them
    pages: Vec<PageTook>, /** What took the server longest all together comes first */ requests: Vec<RequestTook>, /** The last 200 that took 0.1 s or more, oldest first */ slow: Vec<Slow>,
}
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct How { /** As a file to save */ #[serde(default)] download: bool }

fn on(a: &App) -> R<()> { if a.config.timings { Ok(()) } else { Err(Problem::new(StatusCode::NOT_FOUND, "off", "Timings are off. Put timings = true in config.toml, above [settings], and start Alcova again")) } }

/// Where the time of requests goes
///
/// Only there when the server was started with `--timings`, or `timings = true` is in `config.toml`. It says which kinds of
/// requests there were and how long they took, and nothing about what is in the library but how many scenes it has.
#[utoipa::path(get, path = "/server/timings", tag = "Server", params(How), responses((status = 200, body = TimingReport)))]
async fn timings(State(a): S, who: Who, Query(q): Query<How>) -> R<Response> {
    who.must_administer()?; on(&a)?;
    let b = a.clone();
    let scenes = crate::api::blocking(move || b.db.read(|c| Ok(c.query_row("SELECT count(*) FROM scenes", [], |r| r.get(0))?))).await?;
    let r = {
        let k = a.timings.0.lock().unwrap();
        let mut requests: Vec<RequestTook> = k.kinds.iter().map(|(name, k)| {
            let mut queries: Vec<QueryTook> = k.queries.iter().map(|(q, (n, d, w))| QueryTook { sql: q.clone(), count: *n, total_ms: ms(*d), worst_ms: ms(*w) }).collect();
            queries.sort_by(|a, b| b.total_ms.total_cmp(&a.total_ms).then_with(|| a.sql.cmp(&b.sql)));
            queries.truncate(10);
            RequestTook { request: name.clone(), all: k.all.told(), waited: k.waited.told(), database: k.database.told(), own: k.own.told(), sending: k.sending.told(), bytes: k.bytes, queries }
        }).collect();
        requests.sort_by(|a, b| b.all.total_ms.total_cmp(&a.all.total_ms));
        let mut pages: Vec<PageTook> = k.pages.iter().map(|(p, s)| PageTook { page: p.clone(), first: s.first.told(), done: s.done.told() }).collect();
        pages.sort_by(|a, b| b.done.median_ms.total_cmp(&a.done.median_ms));
        TimingReport { version: env!("CARGO_PKG_VERSION"), optimized: !cfg!(debug_assertions), system: std::env::consts::OS, threads: std::thread::available_parallelism().map_or(1, |n| n.get()), scenes, since: k.since, until: crate::db::now(), pages, requests, slow: k.slowest.iter().cloned().collect() }
    };
    let text = serde_json::to_string_pretty(&r).map_err(anyhow::Error::from)?;
    let mut r = ([(header::CONTENT_TYPE, "application/json")], text).into_response();
    if q.download { r.headers_mut().insert(header::CONTENT_DISPOSITION, HeaderValue::from_static("attachment; filename=\"alcova-timings.json\"")); }
    Ok(r)
}
/// Forget the timings so far, to measure something from here on
#[utoipa::path(delete, path = "/server/timings", tag = "Server", responses((status = 204, description = "Forgotten")))]
async fn start_over(State(a): S, who: Who) -> R<StatusCode> {
    who.must_administer()?; on(&a)?;
    *a.timings.0.lock().unwrap() = Kept::default();
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"page": "scene", "first_ms": 40, "done_ms": 180}))]
struct PageShown { /** Its kind: small letters and dashes, so no numbers */ page: String, first_ms: f64, done_ms: f64 }
/// Say how long a page took to show, as the web app does by itself while timings are on
#[utoipa::path(post, path = "/server/timings/pages", tag = "Server", request_body = PageShown, responses((status = 204, description = "Noted")))]
async fn page(State(a): S, _: Who, Json(b): Json<PageShown>) -> R<StatusCode> {
    on(&a)?;
    if b.page.is_empty() || b.page.len() > 40 || !b.page.bytes().all(|c| c.is_ascii_lowercase() || matches!(c, b'-' | b'/' | b' ')) { return Err(Problem::field("page", "Only small letters and dashes")); }
    let time = |field: &'static str, t: f64| if (0.0..=600_000.0).contains(&t) { Ok(Duration::from_secs_f64(t / 1000.0)) } else { Err(Problem::field(field, "Milliseconds, at most ten minutes")) };
    let (first, done) = (time("first_ms", b.first_ms)?, time("done_ms", b.done_ms)?);
    let mut k = a.timings.0.lock().unwrap();
    if k.pages.len() < PAGES || k.pages.contains_key(&b.page) { let p = k.pages.entry(b.page).or_default(); p.first.add(first); p.done.add(done); }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_question_says_nothing_of_what_was_put_in_it() {
        assert_eq!(plain("SELECT a1  FROM t\n WHERE x='it''s me' AND y IN (12, 3.5,7) AND z=?2"), "SELECT a1 FROM t WHERE x=? AND y IN (?, ?) AND z=?");
        assert_eq!(plain("SELECT 1 WHERE id IN (1,2,3,4)"), "SELECT ? WHERE id IN (?)");
        assert_eq!(plain("x='never closed"), "x=?");
        assert_eq!(plain(&"é ".repeat(400)).chars().count(), 300);
    }
    #[test]
    fn questions_inside_each_other_count_once() {
        let t = Instant::now();
        let at = |n| t + Duration::from_millis(n);
        let mut s = Spent::default();
        for (a, b) in [(2, 3), (4, 5), (1, 6), (8, 10)] { s.asked(at(a), at(b)); }
        assert_eq!(s.database(), Duration::from_millis(7));
    }
    #[test]
    fn times_are_of_the_last_ones_and_the_worst_of_all() {
        let mut t = Times::default();
        assert_eq!(t.told().median_ms, 0.0);
        t.add(Duration::from_secs(9));
        for i in 0..1000 { t.add(Duration::from_millis(i)); }
        let r = t.told();
        assert_eq!((r.count, r.median_ms, r.p95_ms, r.worst_ms), (1001, 500.0, 950.0, 9000.0));
    }

    use crate::tests::{Client, library};
    use serde_json::{Value, json};
    fn timed(dir: &std::path::Path) -> Arc<App> { drop(library(dir, 10)); App::open(dir, crate::serve::Config { timings: true, ..Default::default() }, false).unwrap() }

    #[tokio::test]
    async fn off_nothing_is_kept_or_told() {
        let t = tempfile::tempdir().unwrap();
        let a = library(t.path(), 5);
        let one = Client::signed_in(&a, "One").await;
        let me = one.ask("GET", "/me", None).await;
        assert!(!me.headers.contains_key("server-timing"));
        assert_eq!(me.json()["timings"], false);
        for (m, p, b) in [("GET", "/server/timings", None), ("DELETE", "/server/timings", None), ("POST", "/server/timings/pages", Some(json!({"page": "scenes", "first_ms": 1, "done_ms": 2})))] {
            let r = one.ask(m, p, b).await;
            assert_eq!((r.status, &r.json()["error"]["code"]), (StatusCode::NOT_FOUND, &json!("off")), "{m} {p}");
        }
        assert!(a.timings.0.lock().unwrap().kinds.is_empty());
    }
    #[tokio::test]
    async fn on_it_says_where_time_goes_and_nothing_of_the_library() {
        let t = tempfile::tempdir().unwrap();
        let a = timed(t.path());
        let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
        assert_eq!(one.ask("GET", "/me", None).await.json()["timings"], true);
        for q in ["hidden", "nowhere"] { assert_eq!(one.ask("POST", "/scenes/query", Some(json!({"q": q, "filter": {"field": "title", "op": "contains", "value": "hidden"}}))).await.status, 200); }
        for i in [1, 2] {
            let r = one.ask("GET", &format!("/scenes/{i}"), None).await;
            let h = r.headers["server-timing"].to_str().unwrap().to_string();
            assert!(["wait;dur=", "db;dur=", "own;dur=", "total;dur="].iter().all(|w| h.contains(w)), "{h}");
        }
        let page = |page: &str, done: f64| json!({"page": page, "first_ms": 20, "done_ms": done});
        assert_eq!(two.ask("POST", "/server/timings/pages", Some(page("settings/work", 90.0))).await.status, 204);
        for bad in [page("scene/12", 1.0), page("", 1.0), page("scenes", -1.0)] { assert_eq!(two.ask("POST", "/server/timings/pages", Some(bad)).await.status, 400); }
        for m in ["GET", "DELETE"] { assert_eq!(two.ask(m, "/server/timings", None).await.status, 403); }

        let r = one.ask("GET", "/server/timings?download=true", None).await;
        assert!(r.headers["content-disposition"].to_str().unwrap().contains("alcova-timings.json"));
        let r = r.json();
        let of = |k: &str| r["requests"].as_array().unwrap().iter().find(|x| x["request"] == k).unwrap_or_else(|| panic!("{k} in {r}")).clone();
        let (query, scene) = (of("POST /scenes/query"), of("GET /scenes/{id}"));
        assert_eq!((&query["count"], &scene["count"], &scene["sending"]["count"]), (&json!(2), &json!(2), &json!(2)));
        assert!(scene["bytes"].as_u64().unwrap() > 100);
        assert!(!scene["queries"].as_array().unwrap().is_empty());
        assert_eq!((&r["pages"][0]["page"], &r["pages"][0]["done"]["median_ms"], &r["scenes"]), (&json!("settings/work"), &json!(90.0), &json!(10)));
        let (text, home) = (r.to_string(), t.path().display().to_string());
        for word in ["hidden", "nowhere", "/scenes/1", &home] { assert!(!text.contains(word), "{word} in {text}"); }

        assert_eq!(one.ask("DELETE", "/server/timings", None).await.status, 204);
        let r: Value = one.ask("GET", "/server/timings", None).await.json();
        assert_eq!((&r["requests"], &r["pages"]), (&json!([]), &json!([])));
    }
    #[tokio::test]
    async fn waiting_for_a_turn_is_told_apart_from_working() {
        let t = tempfile::tempdir().unwrap();
        let a = timed(t.path());
        let one = Client::signed_in(&a, "One").await;
        let hash: String = a.db.read(|c| Ok(c.query_row("SELECT hash FROM pictures LIMIT 1", [], |r| r.get(0))?)).unwrap();
        let all = a.drawing.clone().acquire_many_owned(a.drawing.available_permits() as u32).await.unwrap();
        let (path, free) = (format!("/pictures/{hash}?w=480"), async { tokio::time::sleep(Duration::from_millis(150)).await; drop(all); });
        let (r, ()) = tokio::join!(one.ask("GET", &path, None), free);
        assert_eq!(r.status, 200);
        let r = one.ask("GET", "/server/timings", None).await.json();
        let slow = r["slow"].as_array().unwrap().iter().find(|s| s["request"] == "GET /pictures/{hash}").unwrap();
        assert!(slow["waited_ms"].as_f64().unwrap() >= 140.0, "{slow}");
        assert!(!r.to_string().contains(&hash));
    }
}
