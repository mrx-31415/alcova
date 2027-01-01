//! Where the time of each request goes, for finding what is slow. Switched on and off under Settings, System, Speed while the
//! server runs; `--timings` has it on from the start. While it is off nothing is measured. What is kept says which kind of
//! request it was and what was asked of the database, never a name, a title, a search word or an id.
use crate::api::S;
use crate::auth::Who;
use crate::problem::{Json, Path, Problem, Query, R};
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
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(timings, start_over)).routes(routes!(page)).routes(routes!(recordings)).routes(routes!(recording)) }

/// From here on a request is slow, and gets a line in the log.
const SLOW: Duration = Duration::from_millis(100);
/// Of each kind this many of the last ones are kept, for the median and the slowest 5%.
const LAST: usize = 1000;
const SLOWEST: usize = 200;
const PAGES: usize = 60;
/// Requests that are kept one by one: the last ones, and the last slow ones, which quick ones would push out.
const RECENT: usize = 300;
/// Of one request so many parts are kept.
const SPANS: usize = 250;
/// What is shorter is left out of a recording: nobody would see it.
const SEEN: Duration = Duration::from_micros(20);

// One request -----------------------------------------------------------------------------------

/// What one request was busy with. Its work is done on other threads, which find it with `current`.
#[derive(Default)]
pub struct Trace(Mutex<Spent>);
#[derive(Default)]
struct Spent { /** Its address, if that says more than the pattern */ called: Option<String>, waited: Duration, worked: Duration, /** Since when threads work for it now */ working: Vec<Instant>, /** What another program did for it */ outside: Duration, /** When it was busy with what, but for the database */ spans: Vec<(Busy, Instant, Instant)>, /** Times something was asked of the database, which can be inside each other */ database: Vec<(Instant, Instant)>, queries: Vec<(String, Instant, Instant)> }
/// What a part of a request was.
#[derive(Serialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Busy { /** For its turn, or for a free thread */ Wait, /** Done by the server itself */ Work, /** One question to the database */ Database, /** The program of a plugin had it */ Plugin, /** The helper that cuts frames out of videos had it */ Frame }
impl Spent {
    fn span(&mut self, part: Busy, from: Instant, to: Instant) { if to.saturating_duration_since(from) >= SEEN && self.spans.len() < SPANS { self.spans.push((part, from, to)); } }
    /// A question that starts another one, for each row it gets, counts once.
    fn asked(&mut self, from: Instant, to: Instant) {
        let mut from = from;
        while let Some(l) = self.database.last().copied() && l.1 >= from { from = from.min(l.0); self.database.pop(); }
        self.database.push((from, to));
    }
    /// How often each question was asked, how long all of them took, and the longest.
    fn questions(&self) -> HashMap<String, (u64, Duration, Duration)> {
        let mut asked: HashMap<String, (u64, Duration, Duration)> = HashMap::new();
        for (q, f, t) in &self.queries { let d = *t - *f; let e = asked.entry(q.clone()).or_default(); *e = (e.0 + 1, e.1 + d, e.2.max(d)); }
        asked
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
    HERE.with_borrow(|h| if let Some(t) = h {
        let (now, mut t) = (Instant::now(), t.0.lock().unwrap());
        t.waited += d;
        if let Some(from) = now.checked_sub(d) { t.span(Busy::Wait, from, now); }
        STOOD.set(STOOD.get() + d);
    });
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
            if let Some(t) = HERE.with_borrow_mut(Option::take) {
                let (now, mut t) = (Instant::now(), t.0.lock().unwrap());
                let stood = STOOD.take();
                // Given up in the meantime: then it was told already.
                if let Some(i) = t.working.iter().position(|w| *w == self.0) {
                    t.working.swap_remove(i);
                    t.worked += (now - self.0).saturating_sub(stood);
                    t.span(Busy::Work, self.0, now);
                }
            }
        } }
        { let mut t = t.0.lock().unwrap(); t.waited += began - asked; t.span(Busy::Wait, asked, began); t.working.push(began); }
        HERE.set(Some(t));
        let _leave = Leave(began);
        f()
    }).await
}
/// Waits for its turn, and counts that as waiting.
pub async fn turn<T>(f: impl Future<Output = T>) -> T {
    let Ok(t) = REQUEST.try_with(Arc::clone) else { return f.await };
    let _until = Until(t, Busy::Wait, Instant::now());
    f.await
}
/// Counts the time until it is dropped, so also when the request is given up before that is over.
struct Until(Arc<Trace>, Busy, Instant);
impl Drop for Until {
    fn drop(&mut self) {
        let (now, mut t) = (Instant::now(), self.0.0.lock().unwrap_or_else(|e| e.into_inner()));
        *(if self.1 == Busy::Wait { &mut t.waited } else { &mut t.outside }) += now - self.2;
        t.span(self.1, self.2, now);
    }
}
/// Waits for what another program does for this request, which isn't work of the server's own.
pub async fn outside<T>(part: Busy, f: impl Future<Output = T>) -> T {
    let Ok(t) = REQUEST.try_with(Arc::clone) else { return f.await };
    let _until = Until(t, part, Instant::now());
    f.await
}
/// Tells how long everything this connection is asked takes, or no longer.
pub fn listen(c: &mut rusqlite::Connection, on: bool) -> rusqlite::Result<()> {
    if !on { return c.trace_v2(TraceEventCodes::empty(), None::<fn(TraceEvent<'_>)>); }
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
                HERE.with_borrow(|h| if let Some(t) = h { let mut t = t.0.lock().unwrap(); t.asked(from, to); t.queries.push((sql, from, to)); });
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
struct Kind { given_up: u64, all: Times, waited: Times, database: Times, outside: Times, own: Times, sending: Times, bytes: u64, queries: HashMap<String, (u64, Duration, Duration)> }
impl Kind {
    fn add(&mut self, all: Duration, s: &Spent, asked: impl IntoIterator<Item = (String, (u64, Duration, Duration))>) {
        let database = s.database();
        self.all.add(all); self.waited.add(s.waited); self.database.add(database); self.outside.add(s.outside); self.own.add(s.worked.saturating_sub(database));
        for (q, (n, d, w)) in asked {
            if self.queries.len() >= 100 && !self.queries.contains_key(&q) { continue; }
            let e = self.queries.entry(q).or_default();
            *e = (e.0 + n, e.1 + d, e.2.max(w));
        }
    }
    fn told(&self, name: &str) -> RequestTook {
        let mut queries: Vec<QueryTook> = self.queries.iter().map(|(q, (n, d, w))| QueryTook { sql: q.clone(), count: *n, total_ms: ms(*d), worst_ms: ms(*w) }).collect();
        queries.sort_by(|a, b| b.total_ms.total_cmp(&a.total_ms).then_with(|| a.sql.cmp(&b.sql)));
        queries.truncate(10);
        RequestTook { request: name.into(), given_up: self.given_up, all: self.all.told(), waited: self.waited.told(), database: self.database.told(), outside: self.outside.told(), own: self.own.told(), sending: self.sending.told(), bytes: self.bytes, queries }
    }
}
/// The same for a request that is asked again and again in a speed test, apart from what is kept of others.
#[derive(Default)]
pub struct Tally(Kind);
pub struct Once { all: Duration, spent: Spent }
impl Once { pub fn ms(&self) -> f64 { fine(self.all) } }
impl Tally {
    pub fn add(&mut self, o: Once) { let asked: Vec<_> = o.spent.questions().into_iter().map(|(q, x)| (plain(&q), x)).collect(); self.0.add(o.all, &o.spent, asked); }
    pub fn told(&self, name: &str) -> RequestTook { self.0.told(name) }
}
/// Follows one request of a speed test.
pub async fn measure<T>(f: impl Future<Output = T>) -> (T, Once) {
    let (trace, from) = (Arc::new(Trace::default()), Instant::now());
    let out = REQUEST.scope(trace.clone(), f).await;
    let all = from.elapsed();
    let spent = std::mem::take(&mut *trace.0.lock().unwrap_or_else(|e| e.into_inner()));
    (out, Once { all, spent })
}
#[derive(Default)]
struct Shown { first: Times, done: Times }
struct Kept { since: i64, /** Questions without what was put in them, by how they were asked */ plain: HashMap<String, Arc<str>>, recent: VecDeque<Arc<Recording>>, next: u64, kinds: BTreeMap<String, Kind>, pages: BTreeMap<String, Shown>, slowest: VecDeque<Arc<Recording>> }
impl Kept {
    fn plain(&mut self, sql: String) -> Arc<str> {
        if let Some(p) = self.plain.get(&sql) { return p.clone(); }
        if self.plain.len() >= 2000 { self.plain.clear(); }
        let p: Arc<str> = plain(&sql).into();
        self.plain.insert(sql, p.clone());
        p
    }
}
impl Default for Kept { fn default() -> Self { Self { since: crate::db::now(), plain: Default::default(), recent: Default::default(), next: 1, kinds: Default::default(), pages: Default::default(), slowest: Default::default() } } }
/// What is known since the server started, or since it was asked to start over.
#[derive(Default)]
pub struct Timings { on: AtomicBool, kept: Mutex<Kept> }
impl Timings {
    pub fn on(&self) -> bool { self.on.load(Relaxed) }
    /// What was kept until then stays when it is switched off, and goes when it is switched on again.
    pub fn switch(&self, a: &App, on: bool) {
        if self.on.swap(on, Relaxed) == on { return }
        if on { *self.kept.lock().unwrap() = Kept::default(); }
        a.db.time(on || a.speed.running());
    }
    /// The database also says how long questions take while speed is tested.
    pub fn told(&self, a: &App, testing: bool) { a.db.time(testing || self.on()); }
}

fn ms(d: Duration) -> f64 { (d.as_secs_f64() * 10_000.0).round() / 10.0 }

/// Follows each request. What stays open on purpose, such as news for a page or a worker asking for its next job, isn't slow.
pub async fn follow(State(a): S, req: Request, next: Next) -> Response {
    // One of a speed test is followed there.
    if !a.timings.on() || REQUEST.try_with(|_| ()).is_ok() { return next.run(req).await; }
    // Only the pattern of the address is kept: `/scenes/{id}`.
    let Some(path) = req.extensions().get::<MatchedPath>().map(|p| p.as_str().trim_start_matches("/api/v1").to_string()) else { return next.run(req).await };
    if path == "/events" || path.starts_with("/work/") || path.starts_with("/server/timings") { return next.run(req).await; }
    let mut on = Underway { a, trace: Arc::new(Trace::default()), from: Instant::now(), kind: format!("{} {path}", req.method()), over: false };
    let mut r = REQUEST.scope(on.trace.clone(), next.run(req)).await;
    let header = on.keep(Some(r.status().as_u16()));
    if let Ok(v) = HeaderValue::from_str(&header) { r.headers_mut().insert("server-timing", v); }
    let (a, kind) = (on.a.clone(), std::mem::take(&mut on.kind));
    r.map(|b| Body::new(Sending { b, a, kind, busy: Duration::ZERO, bytes: 0 }))
}
/// A request that isn't answered yet. When nobody waits for the answer any more, such as after leaving a page, the server drops
/// what it was doing for it, and this with it. That is kept too: it is often what took too long.
struct Underway { a: Arc<App>, trace: Arc<Trace>, from: Instant, kind: String, over: bool }
impl Drop for Underway { fn drop(&mut self) { if !self.over { self.keep(None); } } }
impl Underway {
    /// Keeps where its time went, and says it in a line for the answer. Without a status it was given up.
    fn keep(&mut self, status: Option<u16>) -> String {
        self.over = true;
        let (from, all) = (self.from, self.from.elapsed());
        let mut s = {
            let mut s = self.trace.0.lock().unwrap_or_else(|e| e.into_inner());
            // Work on other threads goes on until it is done; here it counts until now.
            for began in std::mem::take(&mut s.working) { let now = Instant::now(); s.worked += now - began; s.span(Busy::Work, began, now); }
            std::mem::take(&mut *s)
        };
        if let Some(c) = s.called.take() { self.kind = format!("{} {c}", self.kind.split(' ').next().unwrap_or_default()); }
        let kind = &self.kind;
        let database = s.database();
        let own = s.worked.saturating_sub(database);
        let header = format!("wait;dur={}, db;dur={}, out;dur={}, own;dur={}, total;dur={}", ms(s.waited), ms(database), ms(s.outside), ms(own), ms(all));
        let (asked, many) = (s.questions(), s.queries.len());
        if all >= SLOW {
            let most = asked.iter().max_by_key(|x| x.1.1).map(|(q, x)| (plain(q), *x));
            let of = most.as_ref().map(|(q, (n, d, _))| format!(", most in {n} × {}: {q}", secs(*d))).unwrap_or_default();
            let other = if s.outside.is_zero() { String::new() } else { format!("other programs {}, ", secs(s.outside)) };
            let end = if status.is_none() { ", and then nobody waited for it any more" } else { "" };
            tracing::info!("Slow: {kind} {}{end}: waited {}, {other}database {} in {many} questions{of}, own work {}", secs(all), secs(s.waited), secs(database), secs(own));
        }
        {
            let mut k = self.a.timings.kept.lock().unwrap_or_else(|e| e.into_inner());
            let mut spans: Vec<Span> = std::mem::take(&mut s.spans).into_iter().map(|(part, f, t)| Span { part, from_ms: fine(f.saturating_duration_since(from)), ms: fine(t - f), sql: None }).collect();
            for (q, f, t) in std::mem::take(&mut s.queries) {
                if spans.len() >= SPANS { break; }
                if t - f >= SEEN { spans.push(Span { part: Busy::Database, from_ms: fine(f.saturating_duration_since(from)), ms: fine(t - f), sql: Some(k.plain(q)) }); }
            }
            // What goes on inside something else comes after it.
            spans.sort_by(|a, b| a.from_ms.total_cmp(&b.from_ms).then(b.ms.total_cmp(&a.ms)));
            let one = Arc::new(Recording { about: Slow { n: k.next, at: crate::db::now(), request: kind.clone(), ms: ms(all), waited_ms: ms(s.waited), database_ms: ms(database), outside_ms: ms(s.outside), own_ms: ms(own), questions: many, status }, spans });
            k.next += 1;
            if all >= SLOW {
                if k.slowest.len() == SLOWEST { k.slowest.pop_front(); }
                k.slowest.push_back(one.clone());
            }
            if k.recent.len() == RECENT { k.recent.pop_front(); }
            k.recent.push_back(one);
            let asked: Vec<_> = asked.into_iter().map(|(q, x)| (k.plain(q).to_string(), x)).collect();
            let k = k.kinds.entry(kind.clone()).or_default();
            // How long it would have taken isn't known, so it isn't among the times of its kind.
            if status.is_none() { k.given_up += 1; return header; }
            k.add(all, &s, asked);
        }
        header
    }
}
/// To a hundredth of a millisecond, for what goes on inside one request.
fn fine(d: Duration) -> f64 { (d.as_secs_f64() * 100_000.0).round() / 100.0 }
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
    fn drop(&mut self) { if let Some(k) = self.a.timings.kept.lock().unwrap_or_else(|e| e.into_inner()).kinds.get_mut(&self.kind) { k.sending.add(self.busy); k.bytes += self.bytes; } }
}

// Asking for them -------------------------------------------------------------------------------

/// Times in milliseconds. The median and `p95_ms` are of the last 1,000.
#[derive(Serialize, Deserialize, ToSchema, Clone)]
struct Took { count: u64, median_ms: f64, /** 95 of 100 were quicker */ p95_ms: f64, worst_ms: f64, /** All together */ total_ms: f64 }
#[derive(Serialize, Deserialize, ToSchema, Clone)]
pub struct RequestTook {
    /// Its kind, never which scene or what was searched
    #[schema(example = "GET /scenes/{id}")] request: String, #[serde(flatten)] all: Took,
    /// Nobody waited for the answer any more, such as after leaving the page. They aren't in the times or in `count`
    given_up: u64,
    /// For its turn, or for a free thread
    waited: Took, database: Took, /** For another program: a plugin's, or the helper that cuts frames */ outside: Took, /** Everything else the server did for it */ own: Took,
    /// Making the answer smaller and reading files, while it was sent. Not the network
    sending: Took, /** Sent, all together */ bytes: u64, /** What took longest in the database, at most ten */ queries: Vec<QueryTook>,
}
impl RequestTook { pub fn typical(&self) -> f64 { self.all.median_ms } pub fn slow(&self) -> f64 { self.all.p95_ms } }
#[derive(Serialize, Deserialize, ToSchema, Clone)]
struct QueryTook { /** The question, with `?` for what was put in it */ sql: String, count: u64, total_ms: f64, worst_ms: f64 }
#[derive(Serialize, ToSchema)]
struct PageTook { #[schema(example = "scenes")] page: String, /** Until something of it was there */ first: Took, /** Until it and its pictures were complete */ done: Took }
/// One request
#[derive(Serialize, ToSchema, Clone)]
struct Slow { /** Its number since the timings began */ n: u64, /** Seconds since 1970 */ at: i64, request: String, ms: f64, waited_ms: f64, database_ms: f64, /** For another program: a plugin's, or the helper that cuts frames */ outside_ms: f64, own_ms: f64, /** How many the database was asked */ questions: usize, /** Of the answer. Null when nobody waited for it any more, so `ms` is how long someone did */ status: Option<u16> }
fn text<Z: serde::Serializer>(s: &Option<Arc<str>>, z: Z) -> Result<Z::Ok, Z::Error> { s.as_deref().serialize(z) }
/// What one request was busy with at some time
#[derive(Serialize, ToSchema, Clone)]
struct Span { part: Busy, /** Since the request came in */ from_ms: f64, ms: f64, /** The question, with `?` for what was put in it */ #[serde(skip_serializing_if = "Option::is_none", serialize_with = "text")] #[schema(value_type = Option<String>)] sql: Option<Arc<str>> }
#[derive(Serialize, ToSchema, Clone)]
struct Recording { #[serde(flatten)] about: Slow, /** In the order they began, at most 250. One can lie inside another, as a question does in the work it was asked for */ spans: Vec<Span> }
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

fn on(a: &App) -> R<()> { if a.timings.on() { Ok(()) } else { Err(Problem::new(StatusCode::NOT_FOUND, "off", "Timings are off. Switch them on under Settings, System, Speed")) } }

/// Where the time of requests goes
///
/// Only there while the setting `timings` is on, or when the server was started with `--timings`. It says which kinds of
/// requests there were and how long they took, and nothing about what is in the library but how many scenes it has.
#[utoipa::path(get, path = "/server/timings", tag = "Server", params(How), responses((status = 200, body = TimingReport)))]
async fn timings(State(a): S, who: Who, Query(q): Query<How>) -> R<Response> {
    who.must_administer()?; on(&a)?;
    let b = a.clone();
    let scenes = crate::api::blocking(move || b.db.read(|c| Ok(c.query_row("SELECT count(*) FROM scenes", [], |r| r.get(0))?))).await?;
    let r = {
        let k = a.timings.kept.lock().unwrap();
        let mut requests: Vec<RequestTook> = k.kinds.iter().map(|(name, k)| k.told(name)).collect();
        requests.sort_by(|a, b| b.all.total_ms.total_cmp(&a.all.total_ms));
        let mut pages: Vec<PageTook> = k.pages.iter().map(|(p, s)| PageTook { page: p.clone(), first: s.first.told(), done: s.done.told() }).collect();
        pages.sort_by(|a, b| b.done.median_ms.total_cmp(&a.done.median_ms));
        TimingReport { version: env!("CARGO_PKG_VERSION"), optimized: !cfg!(debug_assertions), system: std::env::consts::OS, threads: std::thread::available_parallelism().map_or(1, |n| n.get()), scenes, since: k.since, until: crate::db::now(), pages, requests, slow: k.slowest.iter().map(|r| r.about.clone()).collect() }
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
    *a.timings.kept.lock().unwrap() = Kept::default();
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Which {
    /// Only kinds of requests with this in their name, in small or capital letters
    #[param(example = "/plugins/")] request: Option<String>,
    /// Only those that took this many milliseconds or more
    #[param(example = 200)] at_least_ms: Option<f64>,
    /// Also what each was busy with, and when
    #[serde(default)] spans: bool,
}
#[derive(Serialize, ToSchema)]
struct Listed { #[serde(flatten)] about: Slow, /** As in a single recording, if asked for */ #[serde(skip_serializing_if = "Option::is_none")] spans: Option<Vec<Span>> }
/// Single requests: the last 300, and the last 200 that took 0.1 s or more. Newest first
///
/// To look for what is slow, ask for example for `?request=/plugins/&at_least_ms=200&spans=true`.
#[utoipa::path(get, path = "/server/timings/recordings", tag = "Server", params(Which), responses((status = 200, body = Vec<Listed>)))]
async fn recordings(State(a): S, who: Who, Query(q): Query<Which>) -> R<Json<Vec<Listed>>> {
    who.must_administer()?; on(&a)?;
    let k = a.timings.kept.lock().unwrap();
    let (name, least) = (q.request.unwrap_or_default().to_lowercase(), q.at_least_ms.unwrap_or_default());
    let all: BTreeMap<u64, &Arc<Recording>> = k.recent.iter().chain(&k.slowest).filter(|r| r.about.ms >= least && r.about.request.to_lowercase().contains(&name)).map(|r| (r.about.n, r)).collect();
    Ok(Json(all.values().rev().map(|r| Listed { about: r.about.clone(), spans: q.spans.then(|| r.spans.clone()) }).collect()))
}
/// What one request was busy with, and when
#[utoipa::path(get, path = "/server/timings/recordings/{n}", tag = "Server", params(("n" = u64, Path)), responses((status = 200, body = Recording)))]
async fn recording(State(a): S, who: Who, Path(n): Path<u64>) -> R<Json<Recording>> {
    who.must_administer()?; on(&a)?;
    let k = a.timings.kept.lock().unwrap();
    k.slowest.iter().chain(&k.recent).find(|r| r.about.n == n).map(|r| Json((**r).clone())).ok_or_else(Problem::not_found)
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
    let mut k = a.timings.kept.lock().unwrap();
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
        assert!(a.timings.kept.lock().unwrap().kinds.is_empty());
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
    async fn it_is_switched_while_the_server_runs() {
        let t = tempfile::tempdir().unwrap();
        let a = library(t.path(), 5);
        let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
        let switch = async |on: bool| assert_eq!(one.ask("PATCH", "/settings", Some(json!({"timings": on}))).await.status, 200);
        switch(true).await;
        assert_eq!(one.ask("GET", "/me", None).await.json()["timings"], true);
        assert!(std::fs::read_to_string(t.path().join("config.toml")).unwrap().contains("timings = true"));
        assert!(one.ask("GET", "/scenes/1", None).await.headers.contains_key("server-timing"));
        // Also what is written is followed, on a connection that was there before.
        assert_eq!(one.ask("PATCH", "/me", Some(json!({"name": "Uno"}))).await.status, 204);
        let all = one.ask("GET", "/server/timings/recordings", None).await.json();
        let all = all.as_array().unwrap();
        assert!(all.windows(2).all(|w| w[0]["n"].as_u64() > w[1]["n"].as_u64()), "{all:?}");
        let n = |k: &str| all.iter().find(|r| r["request"] == k).unwrap_or_else(|| panic!("{k} in {all:?}"))["n"].clone();
        for k in ["GET /scenes/{id}", "PATCH /me"] {
            let r = one.ask("GET", &format!("/server/timings/recordings/{}", n(k)), None).await.json();
            let spans = r["spans"].as_array().unwrap();
            assert!(spans.iter().any(|s| s["part"] == "work") && r["questions"].as_u64().unwrap() > 0, "{r}");
            assert!(spans.iter().filter(|s| s["part"] == "database").all(|s| s["sql"].is_string()), "{r}");
            assert!(spans.iter().all(|s| s["from_ms"].as_f64().unwrap() + s["ms"].as_f64().unwrap() <= r["ms"].as_f64().unwrap() + 1.0), "{r}");
            assert!(spans.windows(2).all(|w| w[0]["from_ms"].as_f64() <= w[1]["from_ms"].as_f64()), "{r}");
        }
        assert!(all.iter().all(|r| r.get("spans").is_none()));
        let list = async |q: &str| one.ask("GET", &format!("/server/timings/recordings?{q}"), None).await.json().as_array().unwrap().clone();
        let some = list("request=get%20/SCENES&spans=true").await;
        assert!(!some.is_empty() && some.iter().all(|r| r["request"].as_str().unwrap().starts_with("GET /scenes")), "{some:?}");
        assert_eq!(some[0], one.ask("GET", &format!("/server/timings/recordings/{}", some[0]["n"]), None).await.json());
        let worst = all.iter().map(|r| r["ms"].as_f64().unwrap()).fold(0.0, f64::max);
        let slow = list(&format!("at_least_ms={worst}")).await;
        assert!(!slow.is_empty() && slow.iter().all(|r| r["ms"].as_f64().unwrap() >= worst), "{slow:?}");
        assert!(list("at_least_ms=600000").await.is_empty() && list("request=nowhere").await.is_empty());
        assert_eq!(one.ask("GET", "/server/timings/recordings?at_least_ms=long", None).await.status, 400);
        assert_eq!(one.ask("GET", "/server/timings/recordings/99999", None).await.status, 404);
        assert_eq!(two.ask("GET", "/server/timings/recordings", None).await.status, 403);
        switch(false).await;
        assert!(!one.ask("GET", "/scenes/1", None).await.headers.contains_key("server-timing"));
        assert_eq!(one.ask("GET", "/server/timings/recordings", None).await.json()["error"]["code"], "off");
        // The config file switches it too, and it begins anew.
        let text = std::fs::read_to_string(t.path().join("config.toml")).unwrap().replace("timings = false", "timings = true");
        assert_eq!(one.text("PUT", "/config", &text).await.status, 200);
        assert!(a.timings.on());
        assert!(a.timings.kept.lock().unwrap().kinds.is_empty());
    }
    #[tokio::test]
    async fn started_with_it_on_it_can_be_switched_off() {
        let t = tempfile::tempdir().unwrap();
        let a = timed(t.path());
        let one = Client::signed_in(&a, "One").await;
        assert!(a.timings.on() && !a.work.settings().timings);
        assert_eq!(one.ask("PATCH", "/settings", Some(json!({"timings": false}))).await.status, 200);
        assert!(!a.timings.on());
    }
    #[tokio::test]
    async fn one_nobody_waits_for_any_more_is_kept_too() {
        let t = tempfile::tempdir().unwrap();
        let a = timed(t.path());
        let one = Client::signed_in(&a, "One").await;
        let hash: String = a.db.read(|c| Ok(c.query_row("SELECT hash FROM pictures LIMIT 1", [], |r| r.get(0))?)).unwrap();
        let all = a.drawing.clone().acquire_many_owned(a.drawing.available_permits() as u32).await.unwrap();
        let path = format!("/pictures/{hash}?w=480");
        // Enough for the client too, which first makes the whole server anew.
        assert!(tokio::time::timeout(Duration::from_secs(3), one.ask("GET", &path, None)).await.is_err());
        drop(all);
        let list = one.ask("GET", "/server/timings/recordings?request=/pictures/&spans=true", None).await.json();
        let (r, spans) = (&list[0], list[0]["spans"].as_array().unwrap());
        assert!(r["status"].is_null() && r["ms"].as_f64().unwrap() >= 100.0, "{list}");
        assert!(spans.iter().any(|s| s["part"] == "wait" && s["ms"].as_f64().unwrap() >= 100.0), "{list}");
        let report = one.ask("GET", "/server/timings", None).await.json();
        let kind = report["requests"].as_array().unwrap().iter().find(|k| k["request"] == "GET /pictures/{hash}").unwrap();
        assert_eq!((&kind["given_up"], &kind["count"]), (&json!(1), &json!(0)));
    }
    #[tokio::test]
    async fn work_that_goes_on_after_that_counts_until_then() {
        let t = tempfile::tempdir().unwrap();
        let a = timed(t.path());
        let mut on = Underway { a: a.clone(), trace: Default::default(), from: Instant::now(), kind: "GET /long".into(), over: false };
        let trace = on.trace.clone();
        let work = REQUEST.scope(trace.clone(), blocking(|| std::thread::sleep(Duration::from_millis(200))));
        assert!(tokio::time::timeout(Duration::from_millis(80), work).await.is_err());
        on.keep(None);
        drop(on);
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert!(trace.0.lock().unwrap().worked.is_zero());
        let k = a.timings.kept.lock().unwrap();
        let r: Vec<_> = k.recent.iter().filter(|r| r.about.request == "GET /long").collect();
        assert_eq!(r.len(), 1);
        assert!((50.0..190.0).contains(&r[0].about.own_ms), "{}", r[0].about.own_ms);
    }
    #[tokio::test]
    async fn what_another_program_does_is_told_apart() {
        let t = Arc::new(Trace::default());
        REQUEST.scope(t.clone(), outside(Busy::Plugin, tokio::time::sleep(Duration::from_millis(20)))).await;
        let s = t.0.lock().unwrap();
        assert!(s.outside >= Duration::from_millis(20) && s.worked.is_zero());
        assert_eq!(s.spans[0].0, Busy::Plugin);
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
