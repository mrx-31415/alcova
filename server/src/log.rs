//! What the server says, kept in memory as well, so it can be read in the app: the last lines, and how long the last
//! pieces of background work took.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::problem::{Json, Query, R};
use crate::App;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fmt::Write;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::{Event, Level, Subscriber, field::{Field, Visit}};
use tracing_subscriber::{Layer, layer::{Context, SubscriberExt}, util::SubscriberInitExt};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

const LINES: usize = 5000;
const DONE: usize = 50;

#[derive(Serialize, ToSchema, Clone)]
pub struct Line { /** Counts up, to ask only for what is newer */ pub n: u64, /** Milliseconds since 1970 */ pub at: i64, /** `error`, `warn` or `info` */ pub level: String, pub text: String }
/// A piece of background work that ended.
#[derive(Serialize, ToSchema, Clone, Default)]
pub struct Done {
    pub id: i64,
    #[serde(skip)] pub library: Option<i64>, #[serde(skip)] pub item: i64, /** A part of the kind's work only, as for what runs */ pub only: Option<String>,
    /** `scan`, `read`, `pictures`, `lookup`… */ pub kind: String, /** The file it was about, if any */ pub name: Option<String>,
    pub seconds: f64, /** Steps and how long each took, in seconds, or what was there already */ pub parts: Vec<Part>, pub ok: bool, /** Seconds since 1970 */ pub at: i64,
    /** The plugin that did it, and what */ pub by: Option<crate::admin::By>, /** Its scene's own title, if it was given one */ pub title: Option<String>, /** The scene it was about */ pub scene: Option<i64>, /** The performer it was about */ pub performer: Option<i64>,
    /** The worker machine that did it */ pub machine: Option<String>, /** What came of it, in words */ pub result: Option<String>,
}
#[derive(Serialize, ToSchema, Clone)]
pub struct Part { pub name: String, /** None when it wasn't made, with `note` saying why. For pictures, which are made together, when it was ready */ pub seconds: Option<f64>, pub note: Option<String> }

static KEPT: Mutex<(u64, VecDeque<Line>)> = Mutex::new((0, VecDeque::new()));
static RECENT: Mutex<VecDeque<Done>> = Mutex::new(VecDeque::new());

fn ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64) }
/// Keeps a line. Called by the logger, so anything logged with `tracing` ends up here.
pub fn keep(level: Level, text: String) {
    let mut k = KEPT.lock().unwrap();
    k.0 += 1;
    let n = k.0;
    if k.1.len() == LINES { k.1.pop_front(); }
    k.1.push_back(Line { n, at: ms(), level: level.as_str().to_lowercase(), text });
}
pub fn done(d: Done) {
    let mut r = RECENT.lock().unwrap();
    if r.len() == DONE { r.pop_back(); }
    r.push_front(d);
}
pub fn recent() -> Vec<Done> { RECENT.lock().unwrap().iter().cloned().collect() }

struct Keep;
struct Text(String);
impl Visit for Text {
    fn record_debug(&mut self, f: &Field, v: &dyn std::fmt::Debug) {
        if f.name() == "message" { let _ = write!(self.0, "{}{v:?}", if self.0.is_empty() { "" } else { " " }); } else { let _ = write!(self.0, " {}={v:?}", f.name()); }
    }
    fn record_str(&mut self, f: &Field, v: &str) { if f.name() == "message" { self.0.insert_str(0, v); } else { let _ = write!(self.0, " {}={v}", f.name()); } }
}
impl<S: Subscriber> Layer<S> for Keep {
    fn on_event(&self, e: &Event<'_>, _: Context<'_, S>) {
        if *e.metadata().level() > Level::INFO { return; }
        let mut t = Text(String::new());
        e.record(&mut t);
        keep(*e.metadata().level(), t.0);
    }
}
/// Logs to the terminal and keeps the lines for the app.
pub fn init() {
    let _ = tracing_subscriber::registry().with(tracing_subscriber::fmt::layer().with_target(false).with_filter(tracing_subscriber::filter::LevelFilter::INFO)).with(Keep).try_init();
}

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(log)) }

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Ask {
    /** Only lines after this `n` */ #[serde(default)] after: u64,
    /** `info` for all, `warn` for warnings and errors, `error` for errors only */ #[serde(default)] level: Option<String>,
    /** Only lines with these words, in any order and case */ #[serde(default)] q: String,
    /** At most this many, the newest. 500 if left out */ #[serde(default)] limit: Option<usize>,
}
#[derive(Serialize, ToSchema)]
struct Log { /** Oldest first */ lines: Vec<Line>, /** The newest `n` there is, to ask with `after` next time */ last: u64 }
/// The server's last lines, kept since it started
#[utoipa::path(get, path = "/log", tag = "Server", params(Ask), responses((status = 200, body = Log)))]
async fn log(_: S, who: Who, Query(q): Query<Ask>) -> R<Json<Log>> {
    who.must_administer()?;
    blocking(move || {
        let least = match q.level.as_deref() { Some("error") => 0, Some("warn") => 1, _ => 2 };
        let rank = |l: &str| match l { "error" => 0, "warn" => 1, _ => 2 };
        let words: Vec<String> = q.q.to_lowercase().split_whitespace().map(String::from).collect();
        let k = KEPT.lock().unwrap();
        let mut lines: Vec<Line> = k.1.iter().rev().filter(|l| l.n > q.after && rank(&l.level) <= least && { let t = l.text.to_lowercase(); words.iter().all(|w| t.contains(w)) }).take(q.limit.unwrap_or(500).min(LINES)).cloned().collect();
        lines.reverse();
        Ok(Json(Log { lines, last: k.0 }))
    }).await
}
