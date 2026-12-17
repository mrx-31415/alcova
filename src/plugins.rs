//! Plugins: programs that keep running and talk JSON lines over stdin/stdout. They describe what
//! they want to show as data and each client draws it its own way, so a plugin can't break a page.
//! Nothing that people wait for waits for a plugin: badges arrive later through the event stream,
//! and a replaced built-in part falls back to the original.
use crate::{App, edit};
use anyhow::{Context, Result, anyhow, bail, ensure};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Notify, Semaphore, mpsc, oneshot};
use tokio_util::codec::{FramedRead, LinesCodec};

const LINE: usize = 8 << 20; // a cover fits; a flood doesn't
const MEMORY: u64 = 1 << 30;
const BATCH: usize = 60;
const BADGES: Duration = Duration::from_secs(10);
const ACTION: Duration = Duration::from_secs(20);
const COVER: Duration = Duration::from_secs(15);
const STRIKES: u32 = 3;

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Run inside the plugin's folder.
    #[serde(skip_serializing)]
    pub run: Vec<String>,
    /// Shows badges on scene cards.
    #[serde(default)]
    pub badges: bool,
    /// Can decide what a scene's cover looks like, in place of the built-in way.
    #[serde(default)]
    pub covers: bool,
    #[serde(default)]
    pub actions: Vec<Action>,
    #[serde(default)]
    pub settings: Vec<Field>,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Action { pub id: String, pub label: String }

/// One input, in settings or in a form that an action asks for.
#[derive(Deserialize, Serialize, Clone)]
pub struct Field {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub help: String,
    #[serde(flatten)]
    pub kind: Kind,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind {
    Text { #[serde(default)] default: String },
    Number { default: f64, min: f64, max: f64, #[serde(default = "one")] step: f64 },
    Toggle { default: bool },
    Choice { default: String, options: Vec<String> },
}
fn one() -> f64 { 1.0 }
impl Field {
    fn default(&self) -> Value { match &self.kind { Kind::Text { default } | Kind::Choice { default, .. } => json!(default), Kind::Number { default, .. } => json!(default), Kind::Toggle { default } => json!(default) } }
    fn check(&self, v: &Value) -> Result<()> {
        let ok = match &self.kind {
            Kind::Text { .. } => v.as_str().is_some_and(|s| s.len() <= 2000),
            Kind::Number { min, max, .. } => v.as_f64().is_some_and(|n| n >= *min && n <= *max),
            Kind::Toggle { .. } => v.is_boolean(),
            Kind::Choice { options, .. } => v.as_str().is_some_and(|s| options.iter().any(|o| o == s)),
        };
        ensure!(ok, "{} can't be {v}", self.label);
        Ok(())
    }
}
/// Every field's value: what was given if it is allowed, else the default. `strict` refuses instead.
fn values(fields: &[Field], given: &Map<String, Value>, strict: bool) -> Result<Map<String, Value>> {
    let mut out = Map::new();
    for f in fields {
        let v = match given.get(&f.key) { Some(v) => match f.check(v) { Ok(()) => v.clone(), Err(e) if strict => return Err(e), Err(_) => f.default() }, None => f.default() };
        out.insert(f.key.clone(), v);
    }
    Ok(out)
}

/// Meanings, not colours, so that every theme and every client can choose its own.
#[derive(Deserialize, Serialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Tone { #[default] Neutral, Accent, Good, Bad }
#[derive(Deserialize, Serialize, Clone, PartialEq, Debug)]
pub struct Badge { pub text: String, #[serde(default)] pub tone: Tone }

fn tidy(s: &str, max: usize) -> String {
    let s: String = s.chars().filter(|c| !c.is_control() && !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}')).collect();
    let s = s.trim();
    if s.chars().count() <= max { s.into() } else { s.chars().take(max - 1).chain(['…']).collect() }
}
/// Keeps what is usable: at most two short badges per scene, and only scenes that were asked for.
fn badges(answer: &Value, asked: &HashSet<i64>) -> Result<HashMap<i64, Vec<Badge>>> {
    let m = answer.as_object().context("badges must be an object of scene id to list")?;
    let mut out = HashMap::new();
    for (id, list) in m {
        let Some(id) = id.parse().ok().filter(|i| asked.contains(i)) else { continue };
        let l: Vec<Badge> = list.as_array().into_iter().flatten().filter_map(|b| serde_json::from_value::<Badge>(b.clone()).ok())
            .map(|b| Badge { text: tidy(&b.text, 16), ..b }).filter(|b| !b.text.is_empty()).take(2).collect();
        out.insert(id, l);
    }
    Ok(out)
}

/// What an action may answer.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub tone: Tone,
    /// Ask the person for these and run the action again with them.
    #[serde(default)]
    pub form: Vec<Field>,
    /// A change to the scene the action was used on. The server makes it, not the plugin.
    #[serde(default, skip_serializing)]
    pub edit: Option<edit::Edit>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct Saved { enabled: bool, settings: Map<String, Value> }
#[derive(Serialize, Deserialize, Default)]
struct Store { #[serde(default)] plugins: HashMap<String, Saved>, #[serde(default)] covers: Option<String>, #[serde(default)] revision: u64 }

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;
struct Running { to: mpsc::Sender<String>, pending: Pending }

pub struct Plugin {
    pub id: String,
    dir: PathBuf,
    pub manifest: Manifest,
    running: Mutex<Option<Running>>,
    /// Why it isn't working, for people to read.
    trouble: Mutex<Option<String>>,
    restart: Notify,
    wake: Notify,
    strikes: AtomicU32,
    next: AtomicU64,
    restarts: AtomicU32,
    busy: Semaphore,
    known: Mutex<Known>,
}
#[derive(Default)]
struct Known { badges: HashMap<i64, Vec<Badge>>, asking: HashMap<i64, u64>, ticket: u64, rest_until: Option<Instant>, covers_rest: Option<Instant> }

#[derive(Default)]
pub struct Plugins { all: Vec<Arc<Plugin>>, store: Mutex<Store>, file: PathBuf, log: PathBuf, sdk: PathBuf }

/// Part of every thumbnail's address, so browsers fetch them again when covers are made differently.
static COVER_TAG: RwLock<String> = RwLock::new(String::new());
pub fn cover_tag() -> String { COVER_TAG.read().unwrap().clone() }

impl Plugins {
    pub fn load(data: &Path) -> Result<Self> {
        let (dir, file, log) = (data.join("plugins"), data.join("plugins.json"), data.join("plugin-logs"));
        let store: Store = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let sdk = data.canonicalize()?.join("plugin-sdk");
        std::fs::create_dir_all(&sdk)?;
        std::fs::write(sdk.join("stash_next.py"), include_str!("../sdk/stash_next.py"))?;
        let mut all = vec![];
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let id = e.file_name().to_string_lossy().into_owned();
            let path = e.path().join("plugin.toml");
            if !path.exists() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') { continue; }
            let manifest: Result<Manifest> = std::fs::read_to_string(&path).map_err(Into::into).and_then(|s| Ok(toml::from_str(&s)?));
            match manifest {
                Ok(m) if !m.run.is_empty() => all.push(Arc::new(Plugin { id, dir: e.path().canonicalize()?, manifest: m, running: Default::default(), trouble: Default::default(), restart: Notify::new(), wake: Notify::new(),
                    strikes: Default::default(), next: AtomicU64::new(1), restarts: Default::default(), busy: Semaphore::new(4), known: Default::default() })),
                Ok(_) => tracing::error!("plugin {id}: nothing to run"),
                Err(e) => tracing::error!("plugin {id}: {e:#}"),
            }
        }
        all.sort_by(|a, b| a.id.cmp(&b.id));
        let p = Self { all, store: Mutex::new(store), file, log, sdk };
        p.retag(&p.store.lock().unwrap());
        Ok(p)
    }
    fn retag(&self, s: &Store) { *COVER_TAG.write().unwrap() = self.covers_by(s).map(|p| format!("-{}-{}", p.id, s.revision)).unwrap_or_default(); }
    fn covers_by(&self, s: &Store) -> Option<Arc<Plugin>> { s.covers.as_ref().and_then(|c| self.all.iter().find(|p| p.id == *c && p.manifest.covers && s.plugins.get(c).is_some_and(|x| x.enabled))).cloned() }
    fn save(&self, s: &Store) -> Result<()> {
        let tmp = self.file.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(s)?)?;
        Ok(std::fs::rename(tmp, &self.file)?)
    }
    fn get(&self, id: &str) -> Result<Arc<Plugin>> { self.all.iter().find(|p| p.id == id).cloned().with_context(|| format!("there is no plugin {id}")) }
    fn enabled(&self, id: &str) -> bool { self.store.lock().unwrap().plugins.get(id).is_some_and(|s| s.enabled) }
    fn settings(&self, p: &Plugin) -> Map<String, Value> {
        let given = self.store.lock().unwrap().plugins.get(&p.id).map(|s| s.settings.clone()).unwrap_or_default();
        values(&p.manifest.settings, &given, false).unwrap_or_default()
    }
    pub fn start(app: &Arc<App>) { for p in &app.plugins.all { tokio::spawn(p.clone().supervise(app.clone())); } }

    pub fn list(&self) -> Value {
        let s = self.store.lock().unwrap();
        let covers = s.covers.clone();
        let on = |p: &Plugin| s.plugins.get(&p.id).is_some_and(|x| x.enabled);
        let plugins: Vec<Value> = self.all.iter().map(|p| json!({"id": p.id, "manifest": p.manifest, "enabled": on(p), "running": p.running.lock().unwrap().is_some(), "trouble": *p.trouble.lock().unwrap(), "restarts": p.restarts.load(Relaxed),
            "settings": values(&p.manifest.settings, &s.plugins.get(&p.id).map(|x| x.settings.clone()).unwrap_or_default(), false).unwrap_or_default()})).collect();
        json!({"plugins": plugins, "covers": covers})
    }
    pub fn change(app: &App, id: &str, enabled: Option<bool>, settings: Option<&Map<String, Value>>) -> Result<()> {
        let me = &app.plugins;
        let p = me.get(id)?;
        let settings = settings.map(|s| values(&p.manifest.settings, s, true)).transpose()?;
        {
            let mut s = me.store.lock().unwrap();
            let x = s.plugins.entry(id.into()).or_default();
            if let Some(e) = enabled { x.enabled = e; }
            if let Some(v) = settings { x.settings = v; }
            if s.covers.as_deref() == Some(id) { s.revision += 1; }
            me.save(&s)?;
            me.retag(&s);
        }
        // Starting over is the simplest way for a plugin to get new settings: it has only one way in.
        p.strikes.store(0, Relaxed);
        *p.trouble.lock().unwrap() = None;
        p.forget_all();
        p.restart.notify_one();
        p.wake.notify_one();
        app.changed_plugins();
        Ok(())
    }
    pub fn choose_covers(app: &App, id: Option<String>) -> Result<()> {
        let me = &app.plugins;
        if let Some(id) = &id { ensure!(me.get(id)?.manifest.covers && me.enabled(id), "{id} can't make covers or is turned off"); }
        let mut s = me.store.lock().unwrap();
        s.covers = id;
        s.revision += 1;
        me.save(&s)?;
        me.retag(&s);
        drop(s);
        app.changed_plugins();
        Ok(())
    }

    /// What is known now. The rest is asked for, and follows as an event when a plugin answers.
    pub fn badges(app: &Arc<App>, ids: &[i64]) -> Value {
        let mut out: HashMap<i64, HashMap<&str, Vec<Badge>>> = HashMap::new();
        for p in app.plugins.all.iter().filter(|p| p.manifest.badges && app.plugins.enabled(&p.id)) {
            let mut k = p.known.lock().unwrap();
            let mut ask = vec![];
            for id in ids {
                if let Some(b) = k.badges.get(id) { out.entry(*id).or_default().insert(&p.id, b.clone()); }
                else if !k.asking.contains_key(id) { ask.push(*id); }
            }
            // One that just failed is left alone for a moment instead of being asked on every scroll.
            if ask.is_empty() || k.rest_until.is_some_and(|t| t > Instant::now()) || k.asking.len() > 4 * BATCH { continue; }
            k.ticket += 1;
            let t = k.ticket;
            for id in &ask { k.asking.insert(*id, t); }
            drop(k);
            for part in ask.chunks(BATCH) { tokio::spawn(p.clone().ask_badges(app.clone(), part.to_vec(), t)); }
        }
        json!(out)
    }
    pub fn forget(&self, scenes: &[i64]) {
        for p in &self.all { let mut k = p.known.lock().unwrap(); for s in scenes { k.badges.remove(s); k.asking.remove(s); } }
    }

    pub async fn act(app: &Arc<App>, id: &str, action: &str, scene: i64, form: Value) -> Result<Answer> {
        let p = app.plugins.get(id)?;
        ensure!(app.plugins.enabled(id), "{} is turned off", p.manifest.name);
        ensure!(p.manifest.actions.iter().any(|a| a.id == action), "{} has no action {action:?}", p.manifest.name);
        let a = app.clone();
        let s = tokio::task::spawn_blocking(move || scenes(&a, &[scene])).await??.pop().context("no such scene")?;
        let v = p.call("action", json!({"action": action, "scene": s, "form": form}), ACTION).await.with_context(|| p.manifest.name.clone())?;
        let mut r: Answer = serde_json::from_value(v).map_err(|e| anyhow!("{} gave an answer that makes no sense: {}", p.manifest.name, tidy(&e.to_string(), 120)))?;
        ensure!(r.form.len() <= 20, "{} asked for too much", p.manifest.name);
        r.message = tidy(&r.message, 300);
        if let Some(mut e) = r.edit.take() {
            ensure!(e.query.is_none() && e.ids.is_none(), "{} tried to change other scenes", p.manifest.name);
            e.ids = Some(vec![scene]);
            let a = app.clone();
            tokio::task::spawn_blocking(move || edit::run(&a, &e)).await??;
        }
        Ok(r)
    }

    /// A cover from the chosen plugin, or None to make it the built-in way. Blocks.
    pub fn cover(app: &App, scene: i64) -> Option<Vec<u8>> {
        let p = { let s = app.plugins.store.lock().unwrap(); app.plugins.covers_by(&s) }?;
        if p.known.lock().unwrap().covers_rest.is_some_and(|t| t > Instant::now()) { return None; }
        let began = Instant::now();
        let go = || -> Result<Vec<u8>> {
            let s = scenes(app, &[scene])?.pop().context("no such scene")?;
            let v = app.runtime.block_on(p.call("cover", json!({"scene": s}), COVER))?;
            let name = v["file"].as_str().context("no file given")?;
            // Only from its own folder, and by the real path, so links can't lead out of it.
            let f = p.dir.join(name).canonicalize().context("the cover file")?;
            ensure!(f.starts_with(&p.dir), "the cover is outside the plugin's folder");
            ensure!(f.metadata()?.len() <= 20 << 20, "the cover is too large");
            let b = std::fs::read(&f)?;
            let _ = std::fs::remove_file(f);
            image::load_from_memory(&b).context("the cover isn't a picture")?;
            Ok(b)
        };
        go().map_err(|e| {
            tracing::warn!("plugin {}: cover of scene {scene}: {e:#}", p.id);
            // Stuck or gone, and not just this one scene: don't let every cover wait for that.
            if began.elapsed() >= COVER || p.running.lock().unwrap().is_none() { p.known.lock().unwrap().covers_rest = Some(Instant::now() + Duration::from_secs(60)); }
        }).ok()
    }
}

impl App {
    fn changed_plugins(&self) {
        self.db.library_changed(); // cached pages hold thumbnail addresses
        for t in ["plugins", "library"] { let _ = self.queue.events.send(json!({"type": t})); }
    }
}

impl Plugin {
    fn forget_all(&self) { let mut k = self.known.lock().unwrap(); k.badges.clear(); k.asking.clear(); k.rest_until = None; k.covers_rest = None; }

    async fn call(&self, method: &str, params: Value, limit: Duration) -> Result<Value> {
        let id = self.next.fetch_add(1, Relaxed);
        let (tx, rx) = oneshot::channel();
        let run = async {
            let _turn = self.busy.acquire().await?;
            let to = {
                let r = self.running.lock().unwrap();
                let r = r.as_ref().ok_or_else(|| anyhow!("it isn't running"))?;
                r.pending.lock().unwrap().insert(id, tx);
                r.to.clone()
            };
            to.send(json!({"id": id, "method": method, "params": params}).to_string() + "\n").await.map_err(|_| anyhow!("it stopped"))?;
            match rx.await { Ok(Ok(v)) => Ok(v), Ok(Err(e)) => bail!("{e}"), Err(_) => bail!("it stopped") }
        };
        match tokio::time::timeout(limit, run).await {
            Ok(r) => { if r.is_ok() { self.strikes.store(0, Relaxed); } r }
            Err(_) => {
                if let Some(r) = &*self.running.lock().unwrap() { r.pending.lock().unwrap().remove(&id); }
                // Stuck rather than busy: start it again.
                if self.strikes.fetch_add(1, Relaxed) + 1 >= STRIKES { *self.trouble.lock().unwrap() = Some("It stopped answering.".into()); self.restart.notify_one(); }
                bail!("no answer within {} seconds", limit.as_secs())
            }
        }
    }

    async fn ask_badges(self: Arc<Self>, app: Arc<App>, ids: Vec<i64>, ticket: u64) {
        let (a, i) = (app.clone(), ids.clone());
        let r = async {
            let s = tokio::task::spawn_blocking(move || scenes(&a, &i)).await??;
            let v = self.call("badges", json!({"scenes": s}), BADGES).await?;
            badges(&v, &ids.iter().copied().collect())
        }.await;
        let mut k = self.known.lock().unwrap();
        match r {
            Ok(mut got) => {
                if k.badges.len() > 200_000 { k.badges.clear(); }
                let mut news: HashMap<i64, Value> = HashMap::new();
                for id in &ids {
                    // Asked again since, or changed meanwhile: that answer counts, not this one.
                    if k.asking.get(id) != Some(&ticket) { continue; }
                    k.asking.remove(id);
                    let b = got.remove(id).unwrap_or_default();
                    if !b.is_empty() { news.insert(*id, json!({&self.id: &b})); }
                    k.badges.insert(*id, b);
                }
                if !news.is_empty() { let _ = app.queue.events.send(json!({"type": "badges", "scenes": news})); }
            }
            Err(e) => {
                for id in &ids { if k.asking.get(id) == Some(&ticket) { k.asking.remove(id); } }
                k.rest_until = Some(Instant::now() + Duration::from_secs(10));
                tracing::warn!("plugin {}: badges: {e:#}", self.id);
            }
        }
    }

    async fn supervise(self: Arc<Self>, app: Arc<App>) {
        let mut wait = 1;
        loop {
            while !app.plugins.enabled(&self.id) { self.wake.notified().await; }
            let began = Instant::now();
            let ended = self.run(&app).await;
            if let Some(r) = self.running.lock().unwrap().take() { r.pending.lock().unwrap().clear(); }
            let _ = app.queue.events.send(json!({"type": "plugins"}));
            match ended {
                Ok(()) => { wait = 1; continue; } // asked to
                Err(e) => { tracing::warn!("plugin {}: {e:#}", self.id); *self.trouble.lock().unwrap() = Some(tidy(&format!("{e:#}"), 300)); }
            }
            self.restarts.fetch_add(1, Relaxed);
            wait = if began.elapsed() > Duration::from_secs(60) { 1 } else { (wait * 2).min(60) };
            tokio::select! { _ = tokio::time::sleep(Duration::from_secs(wait)) => {}, _ = self.wake.notified() => wait = 1 }
        }
    }

    /// Runs it until it ends (an error) or is asked to stop or start over (not one).
    async fn run(&self, app: &App) -> Result<()> {
        while tokio::time::timeout(Duration::ZERO, self.restart.notified()).await.is_ok() {}
        let m = &self.manifest;
        let mut c = tokio::process::Command::new("prlimit");
        // Not a sandbox yet: this keeps mistakes contained, not bad intentions.
        c.arg(format!("--as={MEMORY}")).args(["--core=0", "--", "nice", "-n", "5"]).args(&m.run).current_dir(&self.dir).env_clear()
            .envs(["PATH", "LANG", "HOME"].iter().filter_map(|k| std::env::var_os(k).map(|v| (k, v)))).env("PYTHONPATH", &app.plugins.sdk).env("PYTHONDONTWRITEBYTECODE", "1")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0).kill_on_drop(true);
        let mut child = c.spawn().context("starting it")?;
        struct Group(i32);
        impl Drop for Group { fn drop(&mut self) { unsafe { libc::killpg(self.0, libc::SIGKILL); } } } // and whatever it started
        let _group = Group(child.id().context("no process id")? as i32);
        let (mut stdin, stdout, mut stderr) = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let (to, mut jobs) = mpsc::channel::<String>(16);
        let pending: Pending = Default::default();
        to.try_send(json!({"method": "start", "params": {"settings": app.plugins.settings(self), "library": app.config.library}}).to_string() + "\n")?;
        *self.running.lock().unwrap() = Some(Running { to, pending: pending.clone() });
        self.known.lock().unwrap().rest_until = None;
        let _ = app.queue.events.send(json!({"type": "plugins"}));
        let write = async { while let Some(l) = jobs.recv().await { if stdin.write_all(l.as_bytes()).await.is_err() { break; } } std::future::pending::<()>().await };
        let read = async {
            let mut lines = FramedRead::new(stdout, LinesCodec::new_with_max_length(LINE));
            let mut nonsense = 0;
            while let Some(l) = lines.next().await {
                let l = l.map_err(|e| anyhow!("its output makes no sense: {e}"))?;
                let v: Option<Value> = serde_json::from_str(&l).ok();
                let Some((v, waiting)) = v.and_then(|v| { let id = v["id"].as_u64()?; let w = pending.lock().unwrap().remove(&id)?; Some((v, w)) }) else {
                    // Late answers and stray prints are harmless. A stream of them is not.
                    nonsense += 1;
                    if nonsense > 1000 { bail!("it keeps writing things nobody asked for"); }
                    continue;
                };
                nonsense = 0;
                let _ = waiting.send(match v.get("error") { Some(e) => Err(tidy(e.as_str().unwrap_or("an error"), 200)), None => Ok(v["result"].clone()) });
            }
            Ok(())
        };
        let log = async {
            let _ = std::fs::create_dir_all(&app.plugins.log);
            let file = app.plugins.log.join(format!("{}.log", self.id));
            let (mut kept, mut b) = (vec![], [0; 4096]);
            while let Ok(n @ 1..) = stderr.read(&mut b).await {
                kept.extend_from_slice(&b[..n]);
                if kept.len() > 64 << 10 { kept.drain(..kept.len() - (32 << 10)); }
                let _ = tokio::fs::write(&file, &kept).await; // only its latest words
            }
            String::from_utf8_lossy(&kept).trim().lines().last().unwrap_or("").to_string()
        };
        tokio::pin!(read, write, log);
        let mut last = None;
        let why = loop {
            tokio::select! {
                _ = self.restart.notified() => {
                    let stuck = self.strikes.swap(0, Relaxed) >= STRIKES;
                    return if stuck { Err(anyhow!("It stopped answering and was started again.")) } else { Ok(()) };
                }
                r = &mut read => break r.err(),
                _ = &mut write => unreachable!(),
                l = &mut log, if last.is_none() => last = Some(l),
            }
        };
        if let Some(e) = why { return Err(e); }
        let status = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
        if last.is_none() { last = tokio::time::timeout(Duration::from_millis(300), log).await.ok(); }
        let how = match status { Ok(Ok(s)) => s.to_string(), _ => "it closed its output".into() };
        bail!("It stopped ({how}). {}", last.unwrap_or_default())
    }
}

/// What plugins get to know about scenes.
fn scenes(app: &App, ids: &[i64]) -> Result<Vec<Value>> {
    let ids = serde_json::to_string(ids)?;
    app.db.read(|c| Ok(c.prepare_cached("SELECT s.id,s.title,s.date,s.rating,s.duration,s.play_count,s.path,s.cover IS NOT NULL,f.width,f.height,f.video_codec,f.size,t.name,
            (SELECT json_group_array(g.name) FROM scene_tags x JOIN tags g ON g.id=x.tag_id WHERE x.scene_id=s.id),(SELECT json_group_array(p.name) FROM scene_performers x JOIN performers p ON p.id=x.performer_id WHERE x.scene_id=s.id)
            FROM scenes s LEFT JOIN files f ON f.id=s.file_id LEFT JOIN studios t ON t.id=s.studio_id WHERE s.id IN (SELECT value FROM json_each(?1))")?
        .query_map([ids], |r| {
            let list = |i| -> rusqlite::Result<Value> { Ok(serde_json::from_str(&r.get::<_, String>(i)?).unwrap_or_default()) };
            let file = r.get::<_, Option<String>>(6)?.and_then(|p| p.rsplit('/').next().map(String::from));
            Ok(json!({"id": r.get::<_, i64>(0)?, "title": r.get::<_, Option<String>>(1)?.or(file), "date": r.get::<_, Option<String>>(2)?, "rating": r.get::<_, Option<i64>>(3)?, "duration": r.get::<_, Option<f64>>(4)?, "play_count": r.get::<_, i64>(5)?,
                "path": r.get::<_, Option<String>>(6)?, "has_cover": r.get::<_, bool>(7)?, "width": r.get::<_, Option<i64>>(8)?, "height": r.get::<_, Option<i64>>(9)?, "video_codec": r.get::<_, Option<String>>(10)?, "size": r.get::<_, Option<i64>>(11)?,
                "studio": r.get::<_, Option<String>>(12)?, "tags": list(13)?, "performers": list(14)?}))
        })?.collect::<rusqlite::Result<_>>()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn badges_are_cleaned() {
        let v = json!({"1": [{"text": "Long\u{202e}\n", "tone": "good"}, {"text": "x".repeat(500)}, {"text": "third"}], "2": [{"text": ""}, {"nope": 1}, 5], "3": "no", "99": [{"text": "not asked"}]});
        let b = badges(&v, &HashSet::from([1, 2, 3])).unwrap();
        assert_eq!(b[&1][0], Badge { text: "Long".into(), tone: Tone::Good });
        assert_eq!((b[&1].len(), b[&1][1].text.chars().count()), (2, 16));
        assert!(b[&2].is_empty() && b[&3].is_empty() && !b.contains_key(&99));
        assert!(badges(&json!([1]), &HashSet::new()).is_err());
    }
    #[test]
    fn settings_must_fit() {
        let f: Vec<Field> = serde_json::from_value(json!([{"key": "n", "label": "N", "type": "number", "default": 5, "min": 1, "max": 10}, {"key": "c", "label": "C", "type": "choice", "default": "a", "options": ["a", "b"]}])).unwrap();
        let m = |v: Value| v.as_object().unwrap().clone();
        assert!(values(&f, &m(json!({"n": 11})), true).is_err());
        assert!(values(&f, &m(json!({"c": "z"})), true).is_err());
        assert_eq!(Value::from(values(&f, &m(json!({"n": 11, "c": "b", "other": 1})), false).unwrap()), json!({"n": 5.0, "c": "b"}));
    }
}
