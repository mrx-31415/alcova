//! Requests plugins answer themselves (docs/v1/plugin-api.md). A plugin says in a file what goes in and out. Here is who may
//! ask, whether both fit, and the program that answers: one line for each question, several at once. It never sees a
//! cookie or a key, and what it says is checked like anything else that comes from outside.
use crate::api::{S, blocking};
use crate::auth::{Scope, Who};
use crate::plugins::{self, Manifest, plain_name};
use crate::problem::{Json, Path, Problem, R};
use crate::{App, db, worker};
use anyhow::{Context, Result, ensure};
use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{BufRead, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, LazyLock, Mutex, mpsc};
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, oneshot};
use utoipa_axum::{router::OpenApiRouter, routes};

pub const KIND: &str = "api";
/// Requests a plugin may have, and bytes in its file and in one question or answer.
const MOST: usize = 40;
const MOST_FILE: u64 = 256 << 10;
const MOST_BYTES: usize = 1 << 20;
/// How deep a description of a value goes.
const DEEPEST: usize = 12;
/// Questions a program gets at once. The rest wait.
const AT_ONCE: usize = 8;
/// An answer that takes longer is no use to a page.
const LONGEST: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 10 });
/// How long after its answer a program may go on asking for that person, such as to learn from what they said.
const AFTER: Duration = Duration::from_secs(30);
/// Its questions to Alcova at once.
const ASKS: usize = 4;
const READY: Duration = Duration::from_secs(10);
/// Copies of what a plugin keeps, and how old the last may be before the next.
const COPIES: usize = 5;
const EVERY: i64 = 86400;

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(ask)).routes(routes!(start)) }

// What a plugin declares ----------------------------------------------------------------------------

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum For { Everyone, Editors, Administrators }
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Request {
    summary: String, #[serde(default)] description: Option<String>, r#for: For,
    /** It changes nothing, so a key that only reads may ask it */ #[serde(default)] reads: bool,
    #[serde(default = "nothing")] r#in: Value, #[serde(default = "nothing")] out: Value,
}
fn nothing() -> Value { json!({"type": "object"}) }
pub type Requests = BTreeMap<String, Request>;
impl Request {
    fn check(&self) -> Result<(), String> {
        for t in std::iter::once(&self.summary).chain(&self.description) { if t.trim().is_empty() || t.chars().count() > 300 || t.chars().any(char::is_control) { return Err("What it does must be one line of at most 300 characters".into()) } }
        for (n, s) in [("in", &self.r#in), ("out", &self.out)] {
            if s["type"] != "object" { return Err(format!("{n} must be of type object")) }
            sound(s, 0).map_err(|e| format!("{n}{e}"))?;
        }
        Ok(())
    }
    /// For a page that asks it: whether all of these can go in, and nothing else has to.
    pub fn takes(&self, all: &[&str]) -> Result<(), String> {
        if let Some(n) = all.iter().find(|n| self.r#in["properties"].get(**n).is_none()) { return Err(format!("doesn't take {n}")) }
        match self.r#in["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|n| !all.contains(n)) { Some(n) => Err(format!("needs {n}, which the page doesn't send")), None => Ok(()) }
    }
    /// The same for what comes out, as `items[].scene`. It has to be there always.
    pub fn gives(&self, all: &[&str]) -> Result<(), String> { self.out_has(all, true) }
    /// Those that may be left out, or be nothing.
    pub fn may_give(&self, all: &[&str]) -> Result<(), String> { self.out_has(all, false) }
    fn out_has(&self, all: &[&str], always: bool) -> Result<(), String> {
        for path in all {
            let mut s = &self.out;
            for part in path.split('.') {
                let n = part.trim_end_matches("[]");
                if always && !s["required"].as_array().is_some_and(|l| l.iter().any(|x| x == n)) { return Err(format!("doesn't always give {path}")) }
                if s["properties"].get(n).is_none() { return Err(format!("doesn't give {path}")) }
                s = &s["properties"][n];
                if part.ends_with("[]") { s = &s["items"]; }
            }
        }
        Ok(())
    }
    pub fn may(&self, who: &Who) -> bool {
        (self.reads || who.scope >= Scope::Edit) && match self.r#for { For::Everyone => true, For::Editors => who.admin || who.can_edit, For::Administrators => who.admin && who.scope == Scope::Admin }
    }
}

/// For the manifest: whether what it says about requests makes sense.
pub fn named(file: Option<&str>, serve: Option<&str>, asked: bool) -> Result<(), String> {
    match (asked, file, serve) {
        (false, None, None) => Ok(()),
        (true, Some(f), Some(s)) if plain_name(f) && plain_name(s) => Ok(()),
        (true, ..) => Err("A plugin that adds an api names two files in its folder: api, with its requests, and serve, the program that answers".into()),
        _ => Err("Only a plugin that adds an api has api and serve".into()),
    }
}
/// What was in a file of requests, and the requests in it.
type Known = (String, Arc<Requests>);
/// The files that made sense. This is asked several times with every question to a plugin, and to check a long file takes longer
/// than most answers. What the file says now is compared each time, so nobody gets what it said before.
static KNOWN: LazyLock<Mutex<HashMap<PathBuf, Known>>> = LazyLock::new(Default::default);

/// The requests a plugin describes, or what is wrong with them.
pub fn read(folder: &std::path::Path, m: &Manifest) -> Result<Arc<Requests>, String> {
    let Some(f) = &m.api else { return Ok(Arc::default()) };
    let one = || -> Result<Arc<Requests>> {
        let path = folder.join(f);
        ensure!(std::fs::metadata(&path).context("It isn't there")?.len() <= MOST_FILE, "It is larger than {} KB", MOST_FILE >> 10);
        let text = std::fs::read_to_string(&path).context("It can't be read")?;
        if let Some((_, all)) = KNOWN.lock().unwrap().get(&path).filter(|k| k.0 == text) { return Ok(all.clone()) }
        let all: Requests = serde_json::from_str(&text)?;
        ensure!((1..=MOST).contains(&all.len()), "It must have 1 to {MOST} requests");
        for (n, r) in &all {
            ensure!(plugins::id_fits(n), "The name {n} must be 1 to 40 lowercase letters, digits and dashes");
            r.check().map_err(|e| anyhow::anyhow!("{n}: {e}"))?;
        }
        let all = Arc::new(all);
        let mut known = KNOWN.lock().unwrap();
        known.retain(|p, _| p.exists());
        known.insert(path, (text, all.clone()));
        Ok(all)
    };
    one().map_err(|e| format!("Its requests in {f}: {e:#}"))
}

// Values and what they must be: a small part of JSON Schema --------------------------------------------

const TYPES: [&str; 7] = ["object", "array", "string", "integer", "number", "boolean", "null"];
/// Things of Alcova's a number can stand for. Whoever can't see the thing doesn't get to ask about it, or hear of it.
const THINGS: [&str; 2] = ["scene", "moment"];
fn types(s: &Value) -> Vec<&str> { match &s["type"] { Value::String(t) => vec![t], Value::Array(l) => l.iter().filter_map(Value::as_str).collect(), _ => vec![] } }

/// Whether a description is one we understand all of. One we'd only half follow would promise checks nobody makes.
fn sound(s: &Value, deep: usize) -> Result<(), String> {
    let Some(o) = s.as_object() else { return Err(" must be an object that describes a value".into()) };
    if deep > DEEPEST { return Err(" goes too deep".into()) }
    let of = types(s);
    let listed = s["type"].is_string() || s["type"].as_array().is_some_and(|l| !l.is_empty() && l.len() == of.len());
    if !listed || of.iter().any(|t| !TYPES.contains(t)) { return Err(format!(" needs a type: one or more of {}", TYPES.join(", "))) }
    for (k, v) in o {
        let count = || v.as_u64().is_some();
        let (fits, only) = match k.as_str() {
            "type" => (true, None),
            "description" => (v.is_string(), None),
            "example" => (true, None),
            "enum" => (v.as_array().is_some_and(|l| (1..=200).contains(&l.len())), None),
            "properties" => (v.is_object(), Some("object")),
            "required" => (v.as_array().is_some_and(|l| l.iter().all(|x| x.as_str().is_some_and(|x| s["properties"].get(x).is_some()))), Some("object")),
            "additionalProperties" => (v.is_boolean() || v.is_object(), Some("object")),
            "maxProperties" => (count(), Some("object")),
            "items" => (v.is_object(), Some("array")),
            "minItems" | "maxItems" => (count(), Some("array")),
            "minLength" | "maxLength" => (count(), Some("string")),
            "minimum" | "maximum" => (v.is_number() && of.iter().any(|t| ["integer", "number"].contains(t)), None),
            "format" => (v.as_str().is_some_and(|f| THINGS.contains(&f)), Some("integer")),
            _ => return Err(format!(" has {k}, which Alcova doesn't know")),
        };
        if !fits || only.is_some_and(|t| !of.contains(&t)) { return Err(format!(": {k} doesn't make sense there")) }
    }
    if of.contains(&"array") && o.get("items").is_none() { return Err(" is a list and doesn't say of what".into()) }
    for (k, p) in s["properties"].as_object().into_iter().flatten() { sound(p, deep + 1).map_err(|e| format!(".{k}{e}"))?; }
    for k in ["items", "additionalProperties"] { if s[k].is_object() { sound(&s[k], deep + 1).map_err(|e| format!(".{k}{e}"))?; } }
    Ok(())
}

#[derive(Debug, PartialEq)]
enum Unfit { Wrong(String), Hidden }
type Sees<'a> = &'a dyn Fn(&str, i64) -> Result<bool>;
/// Whether a value is what was described. With `leave`, what is in a list and hidden from who asks is left out of it.
fn fit(s: &Value, v: &mut Value, at: &str, leave: bool, sees: Sees) -> Result<(), Unfit> {
    let wrong = |m: String| Err(Unfit::Wrong(format!("{}{m}", if at.is_empty() { String::new() } else { format!("{at}: ") })));
    let is = match v { Value::Null => "null", Value::Bool(_) => "boolean", Value::String(_) => "string", Value::Array(_) => "array", Value::Object(_) => "object", Value::Number(n) => if n.is_i64() { "integer" } else { "number" } };
    let of = types(s);
    if !of.contains(&is) && !(is == "integer" && of.contains(&"number")) { return wrong(format!("must be {}", of.join(" or "))) }
    if s["enum"].as_array().is_some_and(|l| !l.contains(v)) { return wrong("isn't one of its choices".into()) }
    let (least, most) = match is { "string" => ("minLength", "maxLength"), "array" => ("minItems", "maxItems"), _ => ("", "maxProperties") };
    let (least, most) = (s[least].as_u64().unwrap_or(0), if is == "object" || is == "string" || is == "array" { s[most].as_u64().unwrap_or(u64::MAX) } else { u64::MAX });
    let long = match v { Value::String(t) => t.chars().count(), Value::Array(l) => l.len(), Value::Object(o) => o.len(), _ => 0 } as u64;
    if long < least || long > most { return wrong(if most == u64::MAX { format!("must have at least {least}") } else { format!("must have {least} to {most}") }) }
    if let Value::Number(n) = v {
        let n = n.as_f64().unwrap_or(f64::NAN);
        if s["minimum"].as_f64().is_some_and(|m| n < m) || s["maximum"].as_f64().is_some_and(|m| n > m) { return wrong("is out of its range".into()) }
    }
    if let (Some(f), Some(n)) = (s["format"].as_str(), v.as_i64()) && !sees(f, n).map_err(|e| Unfit::Wrong(e.to_string()))? { return Err(Unfit::Hidden) }
    let under = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at}.{k}") };
    match v {
        Value::Array(l) => {
            let mut kept = Vec::with_capacity(l.len());
            for (i, mut x) in std::mem::take(l).into_iter().enumerate() {
                match fit(&s["items"], &mut x, &format!("{at}[{i}]"), leave, sees) { Err(Unfit::Hidden) if leave => {} r => { r?; kept.push(x); } }
            }
            *l = kept;
        }
        Value::Object(o) => {
            if let Some(k) = s["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| !o.contains_key(*k)) { return wrong(format!("{k} is missing")) }
            for (k, x) in o.iter_mut() {
                let d = match s["properties"].get(k) { Some(d) => d, None => match &s["additionalProperties"] { Value::Bool(true) => continue, d @ Value::Object(_) => d, _ => return wrong(format!("{k} isn't known")) } };
                fit(d, x, &under(k), leave, sees)?;
            }
        }
        _ => {}
    }
    Ok(())
}

// The program ---------------------------------------------------------------------------------------

enum Said { Answer(Value), Refused(String), Missing }
type Waiting = Arc<Mutex<Option<HashMap<u64, oneshot::Sender<Said>>>>>;
type To = Arc<Mutex<Option<mpsc::Sender<String>>>>;
/// For whom it may ask Alcova: by request, the person, and until when once that is answered.
type Persons = Arc<Mutex<HashMap<u64, (i64, Option<Instant>)>>>;
struct Program { child: Mutex<Child>, to: To, asks: Persons, /** None once it is gone */ waiting: Waiting, heard: Arc<Mutex<Instant>>, used: Mutex<Instant>, said: Arc<Mutex<VecDeque<String>>> }
impl Program {
    /// `dir` is the plugin's folder. The program gets no environment, and hears where its store is.
    fn start(app: &Arc<App>, dir: &std::path::Path, m: &Manifest, settings: &Map<String, Value>) -> Result<Program, String> {
        let (program, args) = command(dir, m.serve.as_deref().unwrap_or_default()).map_err(|e| format!("{e:#}"))?;
        let store = dir.join("store");
        std::fs::create_dir_all(&store).map_err(|e| e.to_string())?;
        let store = std::fs::canonicalize(&store).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(program);
        cmd.args(args).env_clear().current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // Without a path a script can't find what runs it.
        if let Some(p) = std::env::var_os("PATH") { cmd.env("PATH", p); }
        #[cfg(windows)]
        for k in ["SystemRoot", "TEMP", "TMP"] { if let Some(v) = std::env::var_os(k) { cmd.env(k, v); } }
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        let mut child = cmd.spawn().map_err(|e| format!("It couldn't start: {e}"))?;
        let (mut stdin, out, err) = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let (tx, rx) = mpsc::channel::<String>();
        // A thread of its own, so a program that doesn't read holds up nobody.
        std::thread::spawn(move || for l in rx { if stdin.write_all(l.as_bytes()).and_then(|_| stdin.write_all(b"\n")).and_then(|_| stdin.flush()).is_err() { break } });
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        let (heard, said) = (Arc::new(Mutex::new(Instant::now())), Arc::new(Mutex::new(VecDeque::new())));
        let (ready, is) = mpsc::channel::<Result<(), String>>();
        let (to, asks): (To, Persons) = (Arc::new(Mutex::new(Some(tx))), Persons::default());
        // Not the app itself, which would then never end.
        let host = Host { app: Arc::downgrade(app), plugin: m.id.clone(), to: to.clone(), asks: asks.clone(), turn: Arc::new(Semaphore::new(ASKS)), on: tokio::runtime::Handle::current() };
        { let (waiting, heard, id) = (waiting.clone(), heard.clone(), m.id.clone()); std::thread::spawn(move || { let why = listen(out, &waiting, &heard, ready, &host); waiting.lock().unwrap().take(); if let Some(w) = why { tracing::warn!("the plugin {id} broke the rules: {w}"); } }); }
        { let said = said.clone(); std::thread::spawn(move || for l in std::io::BufReader::new(err).split(b'\n').map_while(Result::ok) { let mut s = said.lock().unwrap(); if s.len() >= 20 { s.pop_front(); } s.push_back(String::from_utf8_lossy(&l).chars().take(300).collect::<String>()); }); }
        let p = Program { child: Mutex::new(child), to, asks, waiting, heard, used: Mutex::new(Instant::now()), said };
        match is.recv_timeout(READY) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => { p.stop("it started wrongly"); return Err(e) }
            Err(mpsc::RecvTimeoutError::Timeout) => { p.stop("it wasn't ready in time"); return Err("It wasn't ready in time".into()) }
            Err(_) => { p.stop("it stopped before it was ready"); return Err("It stopped before it was ready".into()) }
        }
        p.say(json!({"type": "serve", "store": store, "settings": settings}));
        Ok(p)
    }
    fn say(&self, v: Value) -> bool { tell(&self.to, v) }
    fn answered(&self, n: u64) { let mut l = self.asks.lock().unwrap(); l.retain(|_, x| x.1.is_none_or(|t| t > Instant::now())); if let Some(x) = l.get_mut(&n) { x.1 = Some(Instant::now() + AFTER); } }
    fn alive(&self) -> bool { self.waiting.lock().unwrap().is_some() && matches!(self.child.lock().unwrap().try_wait(), Ok(None)) }
    fn idle(&self) -> Option<Duration> { self.waiting.lock().unwrap().as_ref().is_none_or(HashMap::is_empty).then(|| self.used.lock().unwrap().elapsed()) }
    /// Its input ends, so it can finish what it writes. One that stays after that is killed, with what it started.
    fn stop(&self, why: &str) {
        self.to.lock().unwrap().take();
        self.waiting.lock().unwrap().take();
        let mut c = self.child.lock().unwrap();
        let until = Instant::now() + Duration::from_secs(2);
        while matches!(c.try_wait(), Ok(None)) && Instant::now() < until { std::thread::sleep(Duration::from_millis(20)); }
        #[cfg(unix)]
        if matches!(c.try_wait(), Ok(None)) { unsafe { libc::killpg(c.id() as i32, libc::SIGKILL); } }
        let _ = c.kill();
        let _ = c.wait();
        let last: Vec<String> = self.said.lock().unwrap().iter().rev().take(3).rev().cloned().collect();
        tracing::info!("stopped a plugin's requests ({why}){}{}", if last.is_empty() { "" } else { "; it last said: " }, last.join(" / "));
    }
}
impl Drop for Program { fn drop(&mut self) { if self.to.lock().unwrap().is_some() { self.stop("the server is going"); } } }

fn tell(to: &To, v: Value) -> bool { to.lock().unwrap().as_ref().is_some_and(|t| t.send(v.to_string()).is_ok()) }
/// What a program may ask Alcova while it answers someone, and shortly after: only as that person, and as they are then.
struct Host { app: std::sync::Weak<App>, plugin: String, to: To, asks: Persons, turn: Arc<Semaphore>, on: tokio::runtime::Handle }
impl Host {
    fn ask(&self, id: String, by: &str, of: String, input: Value) {
        let person = number(by).and_then(|n| self.asks.lock().unwrap().get(&n).filter(|x| x.1.is_none_or(|t| t > Instant::now())).map(|x| x.0));
        let (app, plugin, to, turn) = (self.app.clone(), self.plugin.clone(), self.to.clone(), self.turn.clone());
        // Before it goes its own way: the last question counts.
        let turn_of = self.app.upgrade().map_or(0, |a| a.vision.turn());
        self.on.spawn(async move {
            let Some(app) = app.upgrade() else { return };
            let one = async {
                let Some(person) = person else { return Err(Problem::new(StatusCode::CONFLICT, "too_late", "That request is over")) };
                let _turn = turn.try_acquire().map_err(|_| Problem::new(StatusCode::SERVICE_UNAVAILABLE, "busy", format!("At most {ASKS} questions at once")))?;
                let (tags, vision, examples, groups) = (of == crate::tags::TREE, of == crate::vision::ASK, of == crate::examples::READ, of == crate::groups::READ);
                let (b, p, what) = (app.clone(), plugin.clone(), if tags { crate::tags::READ } else if vision { crate::vision::READ } else if examples { crate::examples::READ } else if groups { crate::groups::READ } else { crate::visual_api::READ });
                let who = blocking(move || {
                    if !plugins::may_read(&b, &p, what)? { return Err(Problem::forbidden("The plugin may not ask that").into()) }
                    crate::auth::of_profile(&b, person, Scope::Read)?.ok_or_else(|| Problem::not_found().into())
                }).await?;
                if tags { let b = app.clone(); return blocking(move || crate::tags::tree(&b, &who)).await }
                if examples { let b = app.clone(); return blocking(move || crate::examples::asked(&b, &who, input)).await }
                if groups { let b = app.clone(); return blocking(move || crate::groups::asked(&b, &who, input)).await }
                if vision { let b = app.clone(); return blocking(move || crate::vision::asked(&b, &who, &plugin, turn_of, input)).await }
                crate::visual_api::asked(&app, who, &of, input).await
            }.await;
            tell(&to, match one { Ok(v) => json!({"type": "told", "id": id, "output": v}), Err(e) => json!({"type": "told", "id": id, "error": {"code": e.code, "message": e.message}}) });
        });
    }
}
fn number(id: &str) -> Option<u64> { id.strip_prefix("r-")?.parse().ok() }

/// Hands each answer to whoever waits for it, until the program ends or says something that isn't one.
fn listen(out: impl Read, waiting: &Waiting, heard: &Mutex<Instant>, ready: mpsc::Sender<Result<(), String>>, host: &Host) -> Option<String> {
    #[derive(Deserialize)]
    #[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
    enum Line { Ready { protocol: u32 }, Answer { id: String, #[serde(default)] output: Map<String, Value> }, Refused { id: String, message: String }, Missing { id: String }, Ask { id: String, r#for: String, of: String, #[serde(default)] input: Map<String, Value> } }
    let (mut from, mut first) = (std::io::BufReader::new(out), true);
    loop {
        let mut l = vec![];
        // Quotes and such are longer on the line than what they stand for.
        match (&mut from).take(4 * MOST_BYTES as u64).read_until(b'\n', &mut l) { Ok(n) if n > 0 => {} _ => return None }
        if l.pop() != Some(b'\n') { return Some("a line that is too long or cut off".into()) }
        // Tests run the program inside the test program, which says a word of its own first.
        if cfg!(test) && first && l.first() != Some(&b'{') { continue }
        let line = match serde_json::from_slice::<Line>(&l) { Ok(l) => l, Err(e) => { let why = format!("not a message: {e}"); if first { let _ = ready.send(Err("It didn't start by saying it was ready".into())); } return Some(why) } };
        *heard.lock().unwrap() = Instant::now();
        let (id, said) = match line {
            Line::Ready { protocol } if first => {
                first = false;
                let _ = ready.send(if protocol == worker::PROTOCOL { Ok(()) } else { Err(format!("It speaks protocol {protocol}, and Alcova speaks {}", worker::PROTOCOL)) });
                continue
            }
            _ if first => { let _ = ready.send(Err("It didn't start by saying it was ready".into())); return Some("an answer before it was ready".into()) }
            Line::Ready { .. } => return Some("ready again".into()),
            Line::Answer { id, output } => (id, Said::Answer(Value::Object(output))),
            Line::Refused { id, message } => (id, Said::Refused(message.chars().filter(|c| !c.is_control()).take(200).collect())),
            Line::Missing { id } => (id, Said::Missing),
            Line::Ask { id, r#for, of, input } => { if id.len() > 64 { return Some("a question with too long an id".into()) } host.ask(id, &r#for, of, Value::Object(input)); continue }
        };
        // Nobody waits any more for one that comes late.
        let to = number(&id).and_then(|n| waiting.lock().unwrap().as_mut()?.remove(&n));
        if let Some(to) = to { let _ = to.send(said); }
    }
}

#[cfg(not(test))]
fn command(dir: &std::path::Path, name: &str) -> Result<(PathBuf, Vec<String>)> { plugins::command(dir, name) }
/// Tests have a plugin played by a test, except the examples, which are what they are.
#[cfg(test)]
fn command(dir: &std::path::Path, name: &str) -> Result<(PathBuf, Vec<String>)> {
    if name != "played" { return Ok((std::fs::canonicalize(dir.join(name))?, vec![])) }
    Ok((std::env::current_exe()?, ["plugin_api_tests::plays_a_plugin", "--exact", "--ignored", "--nocapture", "-q"].map(String::from).to_vec()))
}

/// The programs that answer, one for each plugin that was asked something lately.
#[derive(Default)]
pub struct Serving { all: Mutex<HashMap<String, Arc<Slot>>>, next: AtomicU64 }
struct Slot { turn: Semaphore, program: Mutex<Option<Arc<Program>>>, starts: Mutex<VecDeque<Instant>> }
impl Default for Slot { fn default() -> Self { Slot { turn: Semaphore::new(AT_ONCE), program: Mutex::new(None), starts: Default::default() } } }
impl Serving {
    fn slot(&self, id: &str) -> Arc<Slot> { self.all.lock().unwrap().entry(id.into()).or_default().clone() }
    pub fn stop(&self, id: &str, why: &str) { let s = self.slot(id); let p = s.program.lock().unwrap().take(); if let Some(p) = p { p.stop(why); } }
    /// Holds off new starts while its files change.
    pub fn while_stopped<T>(&self, id: &str, f: impl FnOnce() -> T) -> T {
        let s = self.slot(id);
        let mut p = s.program.lock().unwrap();
        if let Some(p) = p.take() { p.stop("its files change"); }
        f()
    }
    /// Stops the programs nobody asked anything for this long.
    pub fn rest_after(&self, idle: Duration) {
        let all: Vec<Arc<Slot>> = self.all.lock().unwrap().values().cloned().collect();
        for s in all { let Ok(mut p) = s.program.try_lock() else { continue }; if p.as_ref().and_then(|p| p.idle()).is_some_and(|t| t >= idle) { if let Some(p) = p.take() { p.stop("it had nothing to do"); } } }
    }
    #[cfg(test)]
    pub fn running(&self) -> usize { self.all.lock().unwrap().values().filter(|s| s.program.lock().unwrap().as_ref().is_some_and(|p| p.alive())).count() }
}

/// The program, started if it isn't running.
fn program(a: &Arc<App>, m: &Manifest) -> Result<Arc<Program>, String> {
    let slot = a.serving.slot(&m.id);
    let mut p = slot.program.lock().unwrap();
    if let Some(p) = p.as_ref().filter(|p| p.alive()) { return Ok(p.clone()) }
    if let Some(p) = p.take() { p.stop("it had stopped"); }
    {
        let mut s = slot.starts.lock().unwrap();
        while s.front().is_some_and(|t| t.elapsed() > Duration::from_secs(60)) { s.pop_front(); }
        if s.len() >= 4 { return Err("It started 4 times in a minute, so it rests for now".into()) }
        s.push_back(Instant::now());
    }
    // It isn't running, so what it keeps is whole.
    if let Err(e) = copy(a, &m.id, &m.version, false) { tracing::warn!("what the plugin {} keeps couldn't be copied: {e:#}", m.id); }
    let settings = plugins::settings(a, m).map_err(|e| format!("{e:#}"))?;
    let new = Arc::new(Program::start(a, &plugins::folder(a, &m.id), m, &settings)?);
    *p = Some(new.clone());
    Ok(new)
}

// What it keeps ---------------------------------------------------------------------------------------

pub fn copies(a: &App, id: &str) -> PathBuf { a.data.join("plugin-copies").join(id) }
fn files(dir: &std::path::Path, to: &mut Vec<(PathBuf, std::fs::Metadata)>) -> Result<()> {
    if !dir.exists() { return Ok(()) }
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let t = e.file_type()?;
        // A link could lead anywhere, and isn't something it keeps.
        if t.is_dir() { files(&e.path(), to)?; } else if t.is_file() { to.push((e.path(), e.metadata()?)); }
    }
    Ok(())
}
/// Copies what a plugin keeps, as it can't be made again: once a day, and before another version starts. Only while its
/// program doesn't run. The last few stay.
pub fn copy(a: &App, id: &str, version: &str, now: bool) -> Result<Option<PathBuf>> {
    let (store, to) = (plugins::folder(a, id).join("store"), copies(a, id));
    let mut all = vec![];
    files(&store, &mut all)?;
    if all.is_empty() { return Ok(None) }
    let mut had: Vec<(i64, String, PathBuf)> = std::fs::read_dir(&to).into_iter().flatten().flatten().filter_map(|e| { let n = e.file_name().into_string().ok()?; let (t, v) = n.split_once('_')?; Some((t.parse().ok()?, v.to_string(), e.path())) }).collect();
    had.sort();
    let version: String = version.chars().map(|c| if c.is_ascii_alphanumeric() || ".-".contains(c) { c } else { '-' }).take(40).collect();
    let at = db::now();
    if let Some((t, v, path)) = had.last() {
        let mut then = vec![];
        files(path, &mut then)?;
        let same = then.len() == all.len() && all.iter().all(|(p, m)| p.strip_prefix(&store).ok().and_then(|p| std::fs::metadata(path.join(p)).ok()).is_some_and(|o| o.len() == m.len() && o.modified().ok() == m.modified().ok()));
        if same || !now && *v == version && at - t < EVERY { return Ok(None) }
    }
    let part = to.join("part");
    let _ = std::fs::remove_dir_all(&part);
    for (p, m) in &all {
        let new = part.join(p.strip_prefix(&store)?);
        std::fs::create_dir_all(new.parent().context("no folder")?)?;
        std::fs::copy(p, &new)?;
        // The same time on both, so the next look sees nothing changed.
        std::fs::File::options().write(true).open(&new)?.set_modified(m.modified()?)?;
    }
    let mut n = at.max(had.last().map_or(0, |h| h.0 + 1));
    while to.join(format!("{n}_{version}")).exists() { n += 1; }
    let done = to.join(format!("{n}_{version}"));
    std::fs::rename(&part, &done)?;
    for (_, _, old) in had.iter().take((had.len() + 1).saturating_sub(COPIES)) { std::fs::remove_dir_all(old)?; }
    Ok(Some(done))
}

// Asking ----------------------------------------------------------------------------------------------

/// A name for someone's profile that this plugin alone knows. A number of ours can be given again after someone is removed, and
/// whoever got it would find the other's things.
fn person(a: &App, plugin: &str, who: &Who) -> Result<String> {
    use sha2::{Digest, Sha256};
    let since: i64 = a.db.read(|c| Ok(c.prepare_cached("SELECT created_at FROM profiles WHERE id=?1")?.query_row([who.profile], |r| r.get(0))?))?;
    Ok(format!("p-{}", Sha256::digest(format!("{plugin} {} {since}", who.profile)).iter().take(8).map(|b| format!("{b:02x}")).collect::<String>()))
}
/// A plugin that is on and may answer requests.
fn on(a: &App, id: &str) -> Result<Option<Manifest>> {
    if !plugins::id_fits(id) || !plugins::adds(a, id, KIND)? { return Ok(None) }
    plugins::manifest(a, id)
}
fn failed(plugin: &str, why: &str) -> Problem {
    tracing::warn!("the plugin {plugin} didn't answer: {why}");
    Problem::new(StatusCode::BAD_GATEWAY, "plugin_failed", format!("The plugin didn't answer: {why}"))
}

/// Ask a plugin something it answers itself. Which requests there are, and what goes in and out, is in this description
/// once you are signed in, under the name of each plugin that is on
#[utoipa::path(post, path = "/plugins/{id}/api/{request}", tag = "Plugins", params(("id" = String, Path), ("request" = String, Path)), request_body = Object, responses((status = 200, body = Object), (status = 409, description = "The plugin says no, and why"), (status = 502, description = "The plugin failed"), (status = 504, description = "It took too long")))]
async fn ask(State(a): S, who: Who, Path((id, name)): Path<(String, String)>, Json(input): Json<Value>) -> R<Json<Value>> { asked(&a, who, id, name, input).await.map(Json) }
/// Start the program that answers for a plugin, for a page someone may open next: then its first answer doesn't wait for that.
/// Nothing happens if it runs, or if the plugin has none
#[utoipa::path(post, path = "/plugins/{id}/start", tag = "Plugins", params(("id" = String, Path)), responses((status = 204, description = "It is ready"), (status = 502, description = "It didn't start")))]
async fn start(State(a): S, who: Who, Path(id): Path<String>) -> R<StatusCode> {
    let (b, p) = (a.clone(), id.clone());
    let started = blocking(move || {
        let Some(m) = on(&b, &p)? else { return Ok(Ok(())) };
        if !read(&plugins::folder(&b, &p), &m).unwrap_or_default().values().any(|r| r.may(&who)) { return Ok(Ok(())) }
        // One that was just asked for isn't idle, so it stays until the page asks something.
        Ok(program(&b, &m).map(|p| *p.used.lock().unwrap() = Instant::now()))
    }).await?;
    started.map(|()| StatusCode::NO_CONTENT).map_err(|e| failed(&id, &e))
}
/// The same for whoever goes on with it when no page asks any more.
pub async fn asked(a: &Arc<App>, who: Who, id: String, name: String, input: Value) -> R<Value> {
    let a = a.clone();
    let (b, w, p, n) = (a.clone(), who.clone(), id.clone(), name.clone());
    let (m, request, input, person) = blocking(move || {
        let Some(m) = on(&b, &p)? else { return Err(Problem::not_found().into()) };
        let Some(r) = read(&plugins::folder(&b, &p), &m).unwrap_or_default().get(&n).cloned() else { return Err(Problem::not_found().into()) };
        crate::timing::called(format!("/plugins/{p}/api/{n}"));
        if !r.may(&w) { return Err(Problem::forbidden(if r.reads || w.scope >= Scope::Edit { "This isn't for you to ask" } else { "This key can only read" }).into()) }
        let mut input = input;
        if input.to_string().len() > MOST_BYTES { return Err(Problem::new(StatusCode::PAYLOAD_TOO_LARGE, "invalid", "That is more than 1 MB").into()) }
        match fit(&r.r#in, &mut input, "", false, &|k, i| sees(&b, &w, k, i)) { Ok(()) => {} Err(Unfit::Hidden) => return Err(Problem::not_found().into()), Err(Unfit::Wrong(e)) => return Err(Problem::new(StatusCode::BAD_REQUEST, "invalid", e).into()) }
        let person = person(&b, &p, &w)?;
        Ok((m, r, input, person))
    }).await?;
    let slot = a.serving.slot(&id);
    let _turn = crate::timing::turn(tokio::time::timeout(LONGEST, slot.turn.acquire())).await.map_err(|_| Problem::new(StatusCode::SERVICE_UNAVAILABLE, "busy", "The plugin is busy. Try again in a moment"))?.map_err(anyhow::Error::from)?;
    let b = a.clone();
    let program = blocking(move || Ok(program(&b, &m))).await?.map_err(|e| failed(&id, &e))?;
    let n = a.serving.next.fetch_add(1, Relaxed);
    let (tx, rx) = oneshot::channel();
    let gone = || failed(&id, "It stopped");
    program.waiting.lock().unwrap().as_mut().ok_or_else(gone)?.insert(n, tx);
    program.asks.lock().unwrap().insert(n, (who.profile, None));
    let began = Instant::now();
    *program.used.lock().unwrap() = began;
    if !program.say(json!({"type": "request", "id": format!("r-{n}"), "name": name, "person": person, "input": input})) { return Err(gone()) }
    let said = crate::timing::outside(crate::timing::Busy::Plugin, tokio::time::timeout(LONGEST, rx)).await;
    program.answered(n);
    *program.used.lock().unwrap() = Instant::now();
    let mut output = match said {
        Ok(Ok(Said::Answer(v))) => v,
        Ok(Ok(Said::Refused(m))) => return Err(Problem::new(StatusCode::CONFLICT, "refused", m)),
        Ok(Ok(Said::Missing)) => return Err(Problem::not_found()),
        Ok(Err(_)) => return Err(gone()),
        Err(_) => {
            if let Some(w) = program.waiting.lock().unwrap().as_mut() { w.remove(&n); }
            // Slow is one thing. One that said nothing at all since then hangs, and the next question gets a new one.
            if *program.heard.lock().unwrap() < began { let p = program.clone(); tokio::task::spawn_blocking(move || p.stop("it stopped answering")); }
            tracing::warn!("the plugin {id} took too long to answer {name}");
            return Err(Problem::new(StatusCode::GATEWAY_TIMEOUT, "too_slow", "The plugin took too long to answer"))
        }
    };
    // Off in the meantime, or no longer for this person: then it says nothing.
    blocking(move || {
        if on(&a, &id)?.is_none() { return Err(Problem::not_found().into()) }
        match fit(&request.out, &mut output, "", true, &|k, i| sees(&a, &who, k, i)) { Ok(()) if output.to_string().len() <= MOST_BYTES => Ok(output), Ok(()) => Err(failed(&id, "It said more than 1 MB").into()), Err(Unfit::Hidden) => Err(Problem::not_found().into()), Err(Unfit::Wrong(e)) => Err(failed(&id, &format!("Its answer isn't what it promised. {e}")).into()) }
    }).await
}
fn sees(a: &App, who: &Who, kind: &str, id: i64) -> Result<bool> {
    use rusqlite::OptionalExtension;
    let scene = match kind { "scene" => Some(id), _ => a.db.read(|c| Ok(c.prepare_cached("SELECT scene_id FROM markers WHERE id=?1")?.query_row([id], |r| r.get(0)).optional()?))? };
    Ok(scene.is_some_and(|s| a.index.can_see(&who.viewer, s)))
}

// The description ---------------------------------------------------------------------------------------

/// Whether this request of a plugin that is on says that it changes nothing.
pub fn reads(a: &App, id: &str, name: &str) -> Result<bool> {
    let Some(m) = on(a, id)? else { return Ok(false) };
    Ok(read(&plugins::folder(a, id), &m).unwrap_or_default().get(name).is_some_and(|r| r.reads))
}
/// Those that can be asked without saying anything, by plugin and name.
pub fn reading(a: &App) -> Result<Vec<(String, String)>> {
    let mut out = vec![];
    for (id, m) in plugins::sync(a)? {
        let Ok(m) = m else { continue };
        if m.api.is_none() || !plugins::adds(a, &id, KIND)? { continue }
        let all = read(&plugins::folder(a, &id), &m).unwrap_or_default();
        out.extend(all.iter().filter(|(_, r)| r.reads && r.r#in["required"].as_array().is_none_or(|l| l.is_empty())).map(|(n, _)| (id.to_string(), n.clone())));
    }
    Ok(out)
}
/// Adds the requests of the plugins that are on, as far as this person may ask them. Only for someone who is signed in:
/// which plugins there are is nobody else's business.
pub fn describe(a: &App, who: &Who, all: &mut Value) -> Result<()> {
    for (id, m) in plugins::sync(a)? {
        let Ok(m) = m else { continue };
        if m.api.is_none() || !plugins::adds(a, &id, KIND)? { continue }
        for (name, r) in read(&plugins::folder(a, &id), &m).unwrap_or_default().iter() {
            if !r.may(who) { continue }
            let answer = |d: &str, s: Value| json!({"description": d, "content": {"application/json": {"schema": s}}});
            let mut op = json!({"tags": [m.name], "summary": r.summary, "operationId": format!("{id}.{name}"), "requestBody": {"required": true, "content": {"application/json": {"schema": strict(&r.r#in)}}},
                "responses": {"200": answer("The answer", strict(&r.out)), "default": answer("It didn't work. `code` says why", json!({"$ref": "#/components/schemas/ProblemBody"}))}});
            if let Some(d) = &r.description { op["description"] = json!(d); }
            all["paths"][format!("/api/v1/plugins/{id}/api/{name}")] = json!({"post": op});
        }
    }
    Ok(())
}
/// The same description, that says as well what we do about fields it doesn't have.
fn strict(s: &Value) -> Value {
    let mut s = s.clone();
    if types(&s).contains(&"object") && s.get("additionalProperties").is_none() { s["additionalProperties"] = json!(false); }
    if let Some(p) = s.get_mut("properties").and_then(Value::as_object_mut) { for v in p.values_mut() { *v = strict(v); } }
    for k in ["items", "additionalProperties"] { if s[k].is_object() { s[k] = strict(&s[k]); } }
    s
}
