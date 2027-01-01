//! `alcova worker`: this program on a worker machine. It joins a server with the one-time code of a setup line, keeps
//! the plugins that picked it ready, and runs their jobs with the same supervisor the server uses for plugins of its
//! own. Everything lives in one folder of the user's. See docs/v1/workers.md.

use crate::remote::{Hello, Join, Joined, System, Wanted, Welcome};
use crate::holds::CantStart;
use crate::service;
use crate::worker::{self, Status, Step};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often it says how it is, and asks for work while there is none.
const HELLO: Duration = Duration::from_secs(30);
const WAIT: Duration = if cfg!(test) { Duration::from_millis(200) } else { Duration::from_secs(5) };
/// Progress is sent at most this often, and at least this often while a plugin is quiet, which keeps the lease.
const EVERY: Duration = Duration::from_secs(1);
const HEARTBEAT: Duration = if cfg!(test) { Duration::from_millis(500) } else { Duration::from_secs(20) };
/// Files are fetched in parts of this size, so a large one carries on where it stopped.
const PART: u64 = 8 << 20;
/// Why something couldn't be set up, short. A full disk is the commonest reason, and its own words come last in a long line.
fn plainly(e: &str) -> String { if e.contains("No space left") || e.contains("os error 28") || e.contains("os error 112") { "its disk is full".into() } else { e.chars().take(80).collect() } }
/// A plugin that couldn't be set up is tried again after this long, or when it changes.
const RETRY: Duration = Duration::from_secs(600);

/// The files of a plugin that isn't installed any more, often gigabytes, stay this long: an update takes it away for a
/// moment, and someone may have a second thought.
const KEEPS: Duration = Duration::from_secs(600);

/// A folder of its own is looked for again after this long, and one it didn't find each time it says how it is.
const LOOK: Duration = Duration::from_secs(300);
/// How long a folder or file may take to answer. A network folder whose server is away can keep one waiting for good.
const ANSWER: Duration = if cfg!(test) { Duration::from_millis(1500) } else { Duration::from_secs(10) };

#[derive(Serialize, Deserialize)]
struct Config { server: String, key: String, name: String }
fn config(home: &Path) -> Result<Config> {
    let t = std::fs::read_to_string(home.join("worker.json")).context("this machine hasn't joined: run the setup line from Alcova, under Background work")?;
    Ok(serde_json::from_str(&t)?)
}

pub fn system() -> System {
    // A card counts when its driver answers; without one the work runs on the processor.
    let gpu = std::process::Command::new("nvidia-smi").args(["--query-gpu=name", "--format=csv,noheader"]).output().ok()
        .filter(|o| o.status.success()).and_then(|o| String::from_utf8(o.stdout).ok()).and_then(|s| s.lines().next().map(|l| l.trim().to_string())).filter(|s| !s.is_empty());
    System { os: std::env::consts::OS.into(), arch: std::env::consts::ARCH.into(), cpus: std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1), gpu }
}

fn system_name() -> &'static str { match std::env::consts::OS { "windows" => "Windows", "macos" => "Macs", _ => "this system" } }

/// Joins with the setup line's code and keeps the key. With `service`, also installs a service that works from now on;
/// true if it did, and otherwise the caller works.
pub fn join(home: &Path, server: &str, code: &str, service: bool) -> Result<bool> {
    let server = server.trim_end_matches('/').to_string();
    // The setup line looks for this too, before it puts another program there.
    if let Ok(c) = config(home) && c.server != server && std::env::var_os("ALCOVA_WORKER_REPLACE").is_none() {
        bail!("This computer already works for the Alcova at {}. Nothing was changed. Set ALCOVA_WORKER_REPLACE=1 to have it work for this one instead", c.server)
    }
    std::fs::create_dir_all(home)?;
    let http = agent();
    let mut r = http.post(format!("{server}/api/v1/work/join")).send_json(Join { code: code.into(), system: system() })?;
    match r.status().as_u16() {
        200 => {}
        410 => bail!("This setup line was used or is too old. Make a new one in Alcova, under Background work"),
        s => bail!("The server said {s}: {}", r.body_mut().read_to_string().unwrap_or_default()),
    }
    let j: Joined = r.body_mut().read_json()?;
    let file = home.join("worker.json");
    std::fs::write(&file, serde_json::to_string_pretty(&Config { server, key: j.key, name: j.name.clone() })?)?;
    crate::system::only_for_me(&file)?;
    println!("Joined as {}.", j.name);
    if service && service::install(home)? {
        println!("It works by itself now, {}. Alcova shows how it is, under Background work.", if cfg!(target_os = "linux") { "also after a restart" } else { "whenever you are logged in" });
        return Ok(true)
    }
    println!("Working. Alcova shows how it is, under Background work. Stop with Ctrl-C.");
    Ok(false)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(120))).http_status_as_error(false).max_redirects(0)
        .user_agent(format!("alcova-worker/{}", env!("CARGO_PKG_VERSION"))).build().new_agent()
}

/// The server, as this machine.
#[derive(Clone)]
pub(crate) struct Server { base: String, auth: String, http: ureq::Agent }
/// The server gave the job to someone else, or the machine was removed.
#[derive(Debug)]
struct Gone;
impl std::fmt::Display for Gone { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("the job isn't this machine's any more") } }
impl std::error::Error for Gone {}
/// Alcova removed this machine: working on would only ask again and again.
#[derive(Debug)]
struct Removed;
impl std::fmt::Display for Removed { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("Alcova doesn't know this machine any more. Run a new setup line from Background work") } }
impl std::error::Error for Removed {}

impl Server {
    pub(crate) fn new(base: &str, key: &str) -> Server { Server { base: base.trim_end_matches('/').into(), auth: format!("Worker {key}"), http: agent() } }
    fn url(&self, path: &str) -> String { if path.starts_with("/api/") { format!("{}{path}", self.base) } else { format!("{}/api/v1{path}", self.base) } }
    fn check(r: ureq::http::Response<ureq::Body>) -> Result<ureq::http::Response<ureq::Body>> {
        match r.status().as_u16() {
            200..=299 => Ok(r),
            401 => Err(Removed.into()),
            410 => Err(Gone.into()),
            s => { let mut r = r; bail!("the server said {s}: {}", r.body_mut().read_to_string().unwrap_or_default()) }
        }
    }
    fn post(&self, path: &str, body: impl Serialize) -> Result<ureq::http::Response<ureq::Body>> {
        Self::check(self.http.post(self.url(path)).header("authorization", &self.auth).send_json(body)?)
    }
    /// Says how busy this machine is. One that doesn't get there is followed by another soon. False once it was removed.
    pub(crate) fn busy(&self, l: &crate::load::MachineLoad) -> bool { self.post("/work/load", l).err().is_none_or(|e| !e.is::<Removed>()) }
    fn get(&self, path: &str, range: Option<String>) -> Result<ureq::http::Response<ureq::Body>> {
        let mut q = self.http.get(self.url(path)).header("authorization", &self.auth);
        if let Some(r) = range { q = q.header("range", r) }
        Self::check(q.call()?)
    }
    fn put(&self, path: &str, body: &[u8]) -> Result<ureq::http::Response<ureq::Body>> {
        Self::check(self.http.put(self.url(path)).header("authorization", &self.auth).header("content-type", "application/octet-stream").send(body)?)
    }
}

/// A plugin kept ready on this machine.
struct Ready { hash: String, dir: PathBuf, supervisor: Option<worker::Worker>, /** Where the next job goes, for a plugin that reads ahead */ coming: Option<Arc<Mutex<Option<Value>>>> }
/// What a job says to the plugin, besides where to write: the same when it is announced and when it starts.
fn input_of(job: &Value, files: &[(String, PathBuf)], dir: &Path) -> Map<String, Value> {
    let mut input: Map<String, Value> = job["input"].as_object().cloned().unwrap_or_default();
    input.extend(files.iter().map(|(name, path)| (name.clone(), json!(path))));
    input.insert("store".into(), json!(dir.join("store")));
    input
}

/// Works until stopped, or until the machine is removed in Alcova.
pub fn run(home: &Path) -> Result<()> {
    loop {
        let mut m = Machine::of(home)?;
        let (s, over) = (m.s.clone(), Arc::new(AtomicBool::new(false)));
        let done = over.clone();
        crate::load::watch(move |l| !done.load(Ordering::Relaxed) && s.busy(&l));
        while !m.joined_again() && m.keep_on() {}
        over.store(true, Ordering::Relaxed);
        // Joining makes the old key useless a moment before the new one is written.
        if !m.joined_again() { std::thread::sleep(Duration::from_secs(3)); }
        if m.joined_again() { println!("This computer joined again: going on with that"); continue }
        println!("Removed in Alcova: stopping.");
        service::forget(home);
        return Ok(())
    }
}

pub(crate) struct Machine {
    home: PathBuf, s: Server, ready: BTreeMap<String, Ready>,
    /// Plugins that couldn't be set up: the package's hash, when, and why
    failed: BTreeMap<String, (String, Instant, String)>,
    state: String, system: System,
    /// The job after this one, with its files already on their way
    next: Option<Next>,
    /// The library's folders it has itself, whether it found each, and when it looked
    folders: BTreeMap<String, bool>, looked: Option<Instant>,
    /// How long a plugin's program stays without a job
    pub(crate) rest: Duration,
    /// Plugins it has files of that aren't installed any more, since when, and how long those stay
    gone: BTreeMap<String, Instant>, pub(crate) keeps: Duration,
}
impl Machine {
    pub(crate) fn new(home: &Path, s: Server) -> Machine { Machine { home: home.into(), s, ready: BTreeMap::new(), failed: BTreeMap::new(), state: "Starting".into(), system: system(), next: None, folders: BTreeMap::new(), looked: None, rest: worker::REST, gone: BTreeMap::new(), keeps: KEEPS } }
    /// The machine as it joined: its server and key from its folder.
    pub(crate) fn of(home: &Path) -> Result<Machine> {
        let c = config(home)?;
        Ok(Machine::new(home, Server::new(&c.server, &c.key)))
    }

    /// Whether its folder has another key by now: a setup line was run again while this one works.
    pub(crate) fn joined_again(&self) -> bool { config(&self.home).is_ok_and(|c| format!("Worker {}", c.key) != self.s.auth) }

    fn not_set_up(&self) -> BTreeMap<String, String> { self.failed.iter().map(|(id, f)| (id.clone(), f.2.clone())).collect() }
    fn hello(&mut self, state: &str) -> Result<Welcome> {
        self.state = state.into();
        Ok(self.s.post("/work/hello", Hello { system: self.system.clone(), state: state.into(), folders: self.folders.clone(), not_set_up: self.not_set_up() })?.body_mut().read_json()?)
    }

    /// Says how it is, gets ready what changed, then works until it is time to say how it is again. `jobs` stops
    /// after that many, for tests. The jobs it did.
    /// One round, and a pause after a failed one, such as while the server is away.
    /// False once the machine was removed.
    pub(crate) fn keep_on(&mut self) -> bool {
        if let Err(e) = self.round(None) {
            if e.is::<Removed>() { return false }
            eprintln!("{e:#}");
            std::thread::sleep(if cfg!(test) { WAIT } else { Duration::from_secs(15) });
        }
        true
    }

    pub(crate) fn round(&mut self, jobs: Option<usize>) -> Result<usize> {
        // First, so that it also happens while the server is away.
        for s in self.ready.values_mut().filter_map(|r| r.supervisor.as_mut()) { s.rest_after(self.rest); }
        let w = self.hello(&self.state.clone())?;
        // What it already took comes before a new program or a changed plugin.
        let mut done = 0;
        let old = !w.program.is_empty() && w.program != crate::remote::program_hash()? && !cfg!(test);
        if (old || !self.next_fits(&w.plugins)) && let Some(n) = self.next.take() { self.one(n, false); done += 1; }
        if old {
            let r = self.update();
            // Said with the next hello: a machine that can't update takes no jobs, so it isn't ready.
            if let Err(e) = &r { self.state = format!("Needs attention: it couldn't start Alcova's new version ({e:#})").chars().take(120).collect(); }
            return r
        }
        self.prepare(&w.plugins)?;
        self.tidy(w.installed.as_deref());
        let ids: Vec<String> = self.ready.keys().cloned().collect();
        let state = if !self.failed.is_empty() {
            format!("Needs attention: {}", self.failed.iter().map(|(id, f)| format!("{id} couldn't be set up ({})", f.2)).collect::<Vec<_>>().join("; "))
        } else if w.plugins.is_empty() { "Ready. No plugin picked it yet".into() } else { "Ready".into() };
        let found = self.look(&w.folders);
        if state != self.state || found { self.hello(&state)?; }
        let start = Instant::now();
        while start.elapsed() < HELLO && jobs.is_none_or(|n| done < n) {
            if ids.is_empty() { std::thread::sleep(WAIT); continue }
            let now = match self.next.take() { Some(n) => Some(n), None => Next::take(&self.s, &ids, None, &self.home)? };
            let Some(now) = now else { std::thread::sleep(WAIT); continue };
            done += 1;
            if now.job["kind"] == crate::training::KIND && let Err(e) = self.freshen(&now) { eprintln!("looking for a newer version: {e:#}"); }
            self.one(now, jobs.is_none_or(|n| done < n));
        }
        Ok(done)
    }

    /// Training may go on for an hour, and a change since the last hello would wait that long: it asks again first. Its lease
    /// is kept meanwhile, however long setting up takes.
    fn freshen(&mut self, n: &Next) -> Result<()> {
        let state = self.state.clone();
        let w = self.hello(&state)?;
        let id = n.job["plugin"].as_str().unwrap_or_default();
        let Some(new) = w.plugins.into_iter().find(|w| w.id == id) else { return Ok(()) };
        if self.ready.get(id).is_some_and(|r| r.hash == new.hash) { return Ok(()) }
        if let Some(b) = &n.beat { b.say("Setting up its new version"); }
        self.set_up_one(&new)?;
        self.hello(&state)?;
        Ok(())
    }

    /// Looks for the library's folders it is said to have. True if that changed what it knows.
    fn look(&mut self, told: &[String]) -> bool {
        let same = self.folders.len() == told.len() && told.iter().all(|t| self.folders.get(t) == Some(&true));
        if same && self.looked.is_none_or(|t| t.elapsed() < LOOK) { return false }
        let now: BTreeMap<String, bool> = told.iter().map(|t| { let p = PathBuf::from(t); (t.clone(), answered(move || p.is_dir()) == Some(true)) }).collect();
        self.looked = Some(Instant::now());
        let changed = now != self.folders;
        self.folders = now;
        changed
    }

    /// Whether the plugin of the job it took ahead is still the one it has ready.
    fn next_fits(&self, wanted: &[Wanted]) -> bool {
        let Some(id) = self.next.as_ref().and_then(|n| n.job["plugin"].as_str()) else { return true };
        wanted.iter().any(|w| w.id == id && self.ready.get(id).is_some_and(|r| r.hash == w.hash))
    }

    /// Does a job whose files are here. Meanwhile, with `ahead`, it takes the next one and fetches its files: a video
    /// often takes longer to get here than to look through, and the network has nothing else to do.
    fn one(&mut self, mut now: Next, ahead: bool) {
        let (over, stopped) = std::sync::mpsc::channel::<()>();
        let taking = ahead.then(|| {
            let (s, home, lease) = (self.s.clone(), self.home.clone(), now.lease());
            let ids: Vec<String> = self.ready.keys().cloned().collect();
            let plugin = now.job["plugin"].as_str().unwrap_or_default().to_string();
            let soon = self.ready.get(&plugin).and_then(|r| Some((r.coming.clone()?, r.dir.clone())));
            std::thread::spawn(move || loop {
                match Next::take(&s, &ids, Some(&lease), &home) {
                    Ok(Some(n)) => {
                        if let (Some((coming, dir)), Ok(files)) = (&soon, &n.files) && n.job["plugin"] == *plugin {
                            *coming.lock().unwrap() = Some(json!({"input": input_of(&n.job, files, dir), "settings": n.job["settings"]}));
                        }
                        return Some(n)
                    }
                    Ok(None) => {}
                    Err(e) => eprintln!("taking the next job: {e:#}"),
                }
                // Nothing yet: something may come while this one is worked on.
                if stopped.recv_timeout(WAIT) != Err(std::sync::mpsc::RecvTimeoutError::Timeout) { return None }
            })
        });
        let what = self.work(&mut now);
        println!("job for {}: {what}", now.job["plugin"].as_str().unwrap_or("?"));
        drop(over);
        self.next = taking.and_then(|t| t.join().ok().flatten());
        // Photos are small and asked for again; a video is large and looked at once.
        let video = |n: &Next| n.job["files"]["video"]["hash"].as_str().map(String::from);
        if let Some(v) = video(&now) && self.next.as_ref().and_then(video).as_ref() != Some(&v) { let _ = std::fs::remove_file(self.home.join("cache/files").join(v)); }
    }

    /// Fetches this server's program in place of its own and starts it. The service would start it again too.
    fn update(&mut self) -> Result<usize> {
        let program = self.fetch_program()?;
        println!("The server has a new program: starting it");
        #[cfg(unix)] { use std::os::unix::process::CommandExt; return Err(std::process::Command::new(&program).args(["worker", "run"]).exec().into()) }
        #[cfg(not(unix))] { drop(program); std::process::exit(service::AGAIN) }
    }

    /// The server's program in place of its own.
    pub(crate) fn fetch_program(&self) -> Result<PathBuf> {
        let part = self.home.join("alcova.part");
        let mut f = std::fs::File::create(&part)?;
        std::io::copy(&mut self.s.get("/work/program", None)?.body_mut().with_config().limit(u64::MAX).reader(), &mut f)?;
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755))?; }
        drop(f);
        service::replace(&self.home, &part)
    }

    /// Deletes what it has of plugins that aren't installed any more. One that is only off, or picked other machines, keeps
    /// its files. None: the server doesn't know now, so nothing counts as gone.
    fn tidy(&mut self, installed: Option<&[String]>) {
        let Some(installed) = installed else { return self.gone.clear() };
        let has: Vec<String> = std::fs::read_dir(self.home.join("plugins")).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).filter_map(|e| e.file_name().into_string().ok()).collect();
        self.gone.retain(|id, _| has.contains(id) && !installed.contains(id));
        for id in has.into_iter().filter(|id| !installed.contains(id)) {
            if self.gone.entry(id.clone()).or_insert_with(Instant::now).elapsed() < self.keeps { continue }
            match std::fs::remove_dir_all(self.home.join("plugins").join(&id)) {
                Ok(()) => { println!("{id} was uninstalled: its files are deleted"); self.gone.remove(&id); }
                Err(e) => eprintln!("deleting the files of {id}: {e}"),
            }
        }
    }

    /// Fetches and sets up what changed; stops what is no longer wanted.
    fn prepare(&mut self, wanted: &[Wanted]) -> Result<()> {
        self.ready.retain(|id, _| wanted.iter().any(|w| &w.id == id));
        self.failed.retain(|id, _| wanted.iter().any(|w| &w.id == id));
        for w in wanted {
            if self.ready.get(&w.id).is_some_and(|r| r.hash == w.hash) { continue }
            if self.failed.get(&w.id).is_some_and(|f| f.0 == w.hash && f.1.elapsed() < RETRY) { continue }
            self.set_up_one(w)?;
        }
        Ok(())
    }

    fn set_up_one(&mut self, w: &Wanted) -> Result<()> {
        self.ready.remove(&w.id);
        self.hello(&format!("Setting up {}", w.id))?;
        // Setting up may take many minutes. Without a word meanwhile it would seem asleep.
        let hello = Hello { system: self.system.clone(), state: format!("Setting up {}", w.id), folders: self.folders.clone(), not_set_up: self.not_set_up() };
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let made = std::thread::scope(|s| {
            let server = &self.s;
            s.spawn(move || while wait.recv_timeout(HEARTBEAT) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) { let _ = server.post("/work/hello", &hello); });
            let made = self.set_up(w);
            drop(done);
            made
        });
        match made {
            Ok(dir) => {
                self.failed.remove(&w.id);
                let ahead = std::fs::read_to_string(dir.join("plugin.toml")).ok().and_then(|t| crate::plugins::parse_manifest(&t).ok()).is_some_and(|m| m.ahead);
                self.ready.insert(w.id.clone(), Ready { hash: w.hash.clone(), dir, supervisor: None, coming: ahead.then(Default::default) });
            }
            Err(e) => { eprintln!("{} couldn't be set up: {e:#}", w.id); self.failed.insert(w.id.clone(), (w.hash.clone(), Instant::now(), plainly(&format!("{e:#}")))); }
        }
        Ok(())
    }

    fn set_up(&self, w: &Wanted) -> Result<PathBuf> {
        let dir = self.home.join("plugins").join(&w.id);
        std::fs::create_dir_all(&dir)?;
        if std::fs::read_to_string(dir.join(".package")).ok().as_deref() == Some(&w.hash) { return Ok(dir) }
        let mut zip = vec![];
        self.s.get(&format!("/work/plugins/{}", w.id), None)?.body_mut().with_config().limit(1 << 30).reader().read_to_end(&mut zip)?;
        // Its environment, models and store stay: setting up again only changes what changed.
        zip::ZipArchive::new(std::io::Cursor::new(zip))?.extract(&dir)?;
        let m = crate::plugins::parse_manifest(&std::fs::read_to_string(dir.join("plugin.toml"))?).map_err(|e| anyhow!(e))?;
        let here = |name: &str| crate::plugins::program_in(&dir, name, cfg!(windows));
        if !cfg!(test) && here(&m.command).is_none() { bail!("it doesn't work on {} yet", system_name()) }
        let mut path = std::env::var_os("PATH").unwrap_or_default();
        if let Some(r) = &w.runtime {
            let version = r.strip_prefix("python-").ok_or_else(|| anyhow!("runtime {r} is unknown"))?;
            let uv = self.home.join("uv").join(format!("uv{}", std::env::consts::EXE_SUFFIX));
            if !uv.exists() { bail!("uv is missing: run a new setup line from Background work") }
            let out = std::process::Command::new(&uv).args(["venv", "--seed", "--allow-existing", "--quiet", "--python", version]).arg(dir.join("venv"))
                .env("UV_PYTHON_INSTALL_DIR", self.home.join("python")).env("UV_CACHE_DIR", self.home.join("cache/uv")).output()?;
            if !out.status.success() { bail!("Python {version}: {}", last_line(&out.stderr)) }
            path = std::env::join_paths(std::iter::once(crate::plugins::venv_programs(&dir)).chain(std::env::split_paths(&path)))?;
        }
        if let Some(script) = &w.setup {
            let log = std::fs::File::create(dir.join("setup.log"))?;
            let Some(found) = here(script) else { bail!("it can't be set up on {} yet", system_name()) };
            let (program, args) = crate::plugins::start_of(&found, &dir)?;
            let ok = std::process::Command::new(program).args(args).current_dir(&dir).env("PATH", &path).env("VIRTUAL_ENV", dir.join("venv"))
                .stdout(log.try_clone()?).stderr(log).status().with_context(|| format!("starting {script}"))?;
            if !ok.success() { bail!("{script}: {}", last_line(&std::fs::read(dir.join("setup.log")).unwrap_or_default())) }
        }
        std::fs::write(dir.join(".package"), &w.hash)?;
        Ok(dir)
    }

    /// The plugins whose program runs now.
    #[cfg(test)]
    pub(crate) fn running(&self) -> Vec<&str> { self.ready.iter().filter(|(_, r)| r.supervisor.as_ref().is_some_and(|s| s.is_running())).map(|(id, _)| id.as_str()).collect() }

    /// One job, from its files to the server's answer. What happened, for the log.
    #[cfg(test)]
    pub(crate) fn job(&mut self, job: &Value) -> String { let mut n = Next::fetch(&self.s, job.clone(), &self.home, false); self.work(&mut n) }
    fn work(&mut self, n: &mut Next) -> String {
        let job = n.job.clone();
        match self.try_job(&job, n) {
            Ok(what) => what,
            Err(e) if e.is::<Gone>() => "dropped: it was stopped, or someone else got it".into(),
            Err(e) => {
                let lease = job["lease"].as_str().unwrap_or_default();
                let short = |s: &str| s.chars().take(200).collect::<String>();
                let said = match e.downcast_ref::<CantStart>() { Some(c) => json!({"message": short(&c.why), "couldnt_start": true, "last": c.last, "missing": c.missing}), None => json!({"message": short(&format!("{e:#}"))}) };
                let _ = self.s.post(&format!("/work/{lease}/error"), said);
                format!("failed: {e:#}")
            }
        }
    }
    fn try_job(&mut self, job: &Value, n: &mut Next) -> Result<String> {
        let lease = job["lease"].as_str().ok_or_else(|| anyhow!("a job without a lease"))?.to_string();
        let plugin = job["plugin"].as_str().unwrap_or_default().to_string();
        let cant = |why: String, last: Option<String>, missing: bool| anyhow::Error::from(CantStart { why, last, missing, worker: None });
        if !self.ready.contains_key(&plugin) { return Err(cant(format!("{plugin} isn't set up here"), None, true)) }
        // A plugin keeps its models loaded between jobs. Another's, idle, may leave too little of the graphics card.
        for (_, r) in self.ready.iter_mut().filter(|(id, _)| **id != plugin) { if let Some(s) = &mut r.supervisor { s.rest("another plugin's job is next") } }
        let ready = self.ready.get_mut(&plugin).unwrap();
        let dir = ready.dir.clone();
        let mut input = input_of(job, &std::mem::replace(&mut n.files, Ok(vec![]))?, &dir);
        let beat = n.beat.take().ok_or_else(|| anyhow!("a job that was done already"))?;
        beat.begin();
        let out = dir.join("work").join(format!("remote-{}", &lease[..lease.len().min(12)]));
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out)?;
        std::fs::create_dir_all(dir.join("store"))?;
        input.insert("out".into(), json!(out));
        if ready.supervisor.is_none() {
            let m = crate::plugins::parse_manifest(&std::fs::read_to_string(dir.join("plugin.toml"))?).map_err(|e| anyhow!(e))?;
            let (program, args) = crate::plugins::command(&dir, &m.command).map_err(|e| cant(format!("{e:#}"), None, true))?;
            let mut w = worker::Worker::new(&program, &args, &dir.join("work"), crate::plugins::limits_of(&m));
            if let Some(c) = &ready.coming { w.coming = c.clone(); }
            ready.supervisor = Some(w);
        }
        let sup = ready.supervisor.as_mut().unwrap();
        let pause = sup.pause.clone();
        let status = sup.run(Value::Object(input), &job["settings"], &mut |st: &Step| { if beat.pauses() { pause.store(true, std::sync::atomic::Ordering::Relaxed); } beat.step(st) });
        let last = if let Status::Unavailable(_) = &status { sup.last_words() } else { None };
        let (cancel, gone) = beat.stop();
        // The next try looks for the program anew.
        if let Status::Unavailable(_) = &status { ready.supervisor = None; }
        let what = if gone { Err(Gone.into()) } else {
            match status {
                Status::Done(v) => {
                    let mut total = 0;
                    let most = job["most_bytes"].as_u64().unwrap_or(0);
                    for e in std::fs::read_dir(&out)?.flatten() {
                        let name = e.file_name().to_string_lossy().into_owned();
                        if !e.file_type()?.is_file() || name.contains(".part") { continue }
                        let bytes = std::fs::read(e.path())?;
                        total += bytes.len() as u64;
                        // The server refuses more than this anyway; the result names what counts.
                        if total > most { break }
                        self.s.put(&format!("/work/{lease}/files/{name}"), &bytes)?;
                    }
                    match self.s.post(&format!("/work/{lease}/result"), v) {
                        Ok(_) => Ok("result kept".into()),
                        Err(e) if e.is::<Gone>() => Err(e),
                        Err(e) => Ok(format!("result refused: {e:#}")),
                    }
                }
                Status::Cancelled if cancel => Ok("cancelled".into()),
                Status::Cancelled => Err(anyhow!("It was cancelled")),
                Status::Unavailable(e) => Err(cant(e, last, false)),
                Status::Failed(e) => Err(anyhow!("{e}")),
                Status::TimedOut(e) => Err(anyhow!("{e}")),
            }
        };
        let _ = std::fs::remove_dir_all(&out);
        what
    }
}

/// A job this machine took, with its files here or the reason they aren't. Its lease is kept from the moment it is taken.
struct Next { job: Value, files: Result<Vec<(String, PathBuf)>>, beat: Option<Beat> }
impl Next {
    /// Asks for a job and fetches its files. `holding` is the one it works on meanwhile. None: there is nothing to do.
    fn take(s: &Server, plugins: &[String], holding: Option<&str>, home: &Path) -> Result<Option<Next>> {
        let mut r = s.post("/work/claim", json!({"plugins": plugins, "holding": holding.iter().collect::<Vec<_>>()}))?;
        if r.status().as_u16() == 204 { return Ok(None) }
        Ok(Some(Next::fetch(s, r.body_mut().read_json()?, home, holding.is_some())))
    }
    fn fetch(s: &Server, job: Value, home: &Path, ahead: bool) -> Next {
        let beat = Beat::start(s, job["lease"].as_str().unwrap_or_default());
        let files = job["files"].as_object().into_iter().flatten().map(|(name, f)| {
            match own(f) {
                Some(Ok(path)) => return Ok((name.clone(), path)),
                // Copied after all, and it says why: otherwise nobody learns that the folder isn't right.
                Some(Err(why)) => { eprintln!("copying a file: {why}"); beat.say(&format!("Copying the file, as {why}")); }
                None => {}
            }
            Ok((name.clone(), fetch(s, f, &home.join("cache/files"), PART)?))
        }).collect();
        if ahead { beat.waits(); }
        Next { job, files, beat: Some(beat) }
    }
    fn lease(&self) -> String { self.job["lease"].as_str().unwrap_or_default().into() }
}

/// Says how far a job is while the plugin works, also when it is quiet, which keeps the lease.
struct Beat { shared: Arc<Mutex<BeatState>>, thread: Option<std::thread::JoinHandle<()>> }
#[derive(Default)]
struct BeatState { done: f64, note: Option<String>, tracks: Option<Value>, new: bool, stop: bool, cancel: bool, pause: bool, gone: bool }
impl Beat {
    fn start(s: &Server, lease: &str) -> Beat {
        let shared = Arc::new(Mutex::new(BeatState { new: true, ..Default::default() }));
        let (sh, s, path) = (shared.clone(), s.clone(), format!("/work/{lease}/progress"));
        let thread = std::thread::spawn(move || {
            let mut sent = Instant::now() - HEARTBEAT;
            loop {
                let (body, due) = {
                    let mut st = sh.lock().unwrap();
                    if st.stop { return }
                    let due = (st.new && sent.elapsed() >= EVERY) || sent.elapsed() >= HEARTBEAT;
                    // What it saw so far is said once: a heartbeat needn't carry it again.
                    let tracks = if due { st.tracks.take() } else { None };
                    (json!({"done": st.done}).as_object().cloned().map(|mut m| { if let Some(n) = &st.note { m.insert("note".into(), json!(n)); } if let Some(t) = tracks { m.insert("tracks".into(), t); } m }), due)
                };
                if due {
                    sh.lock().unwrap().new = false;
                    sent = Instant::now();
                    match s.post(&path, body) {
                        Ok(mut r) => if let Ok(v) = r.body_mut().read_json::<Value>() { let mut st = sh.lock().unwrap(); st.cancel |= v["cancel"] == true; st.pause |= v["pause"] == true; },
                        Err(e) if e.is::<Gone>() => sh.lock().unwrap().gone = true,
                        Err(e) => eprintln!("saying how far: {e:#}"),
                    }
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        Beat { shared, thread: Some(thread) }
    }
    fn say(&self, note: &str) { let mut s = self.shared.lock().unwrap(); s.note = Some(note.into()); s.new = true; }
    /// Its files are here, and the job before it isn't done.
    fn waits(&self) { let mut s = self.shared.lock().unwrap(); s.note = Some("Waiting for the one before it".into()); s.new = true; }
    /// Its turn: the plugin says what it does from here.
    fn begin(&self) { let mut s = self.shared.lock().unwrap(); if s.note.take().is_some() { s.note = Some("Starting".into()); s.new = true; } }
    /// Whether the server wants it to save and make way.
    fn pauses(&self) -> bool { self.shared.lock().unwrap().pause }
    /// Takes a progress line; false stops the job.
    fn step(&self, st: &Step) -> bool {
        let mut s = self.shared.lock().unwrap();
        s.done = s.done.max(st.done);
        if let Some(n) = st.note { s.note = Some(n.into()); }
        if let Some(t) = st.tracks { s.tracks = Some(t.clone()); }
        s.new = true;
        !(s.cancel || s.gone)
    }
    /// Whether the server said to stop, and whether the job went to someone else.
    fn stop(mut self) -> (bool, bool) {
        self.shared.lock().unwrap().stop = true;
        if let Some(t) = self.thread.take() { let _ = t.join(); }
        let s = self.shared.lock().unwrap();
        (s.cancel, s.gone)
    }
}

impl Drop for Beat { fn drop(&mut self) { self.shared.lock().unwrap().stop = true; } }

/// What `f` says, unless it takes too long. It goes on by itself then: a read that hangs can't be stopped.
fn answered<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || { let _ = tx.send(f()); });
    rx.recv_timeout(ANSWER).ok()
}
/// Tells a file from others by its size and a little of its start, middle and end: enough to notice that a folder
/// holds something else, without reading a whole video on either side.
pub(crate) fn print(path: &Path) -> Result<String> {
    use sha2::Digest;
    use std::io::{Seek, SeekFrom};
    const BIT: u64 = 64 << 10;
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    let mut h = sha2::Sha256::new();
    h.update(size.to_le_bytes());
    for at in [0, (size / 2).saturating_sub(BIT / 2), size.saturating_sub(BIT)] {
        f.seek(SeekFrom::Start(at))?;
        let mut b = vec![];
        (&mut f).take(BIT).read_to_end(&mut b)?;
        h.update(&b);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
/// A file of a job where this machine has it itself, or why that one can't be used. None: it isn't said to have it.
fn own(f: &Value) -> Option<Result<PathBuf, &'static str>> {
    let (path, right) = (PathBuf::from(f["at"]["path"].as_str()?), f["at"]["print"].as_str()?.to_string());
    let p = path.clone();
    Some(match answered(move || if p.is_file() { print(&p).ok() } else { None }) {
        None => Err("this machine's folder doesn't answer"),
        Some(None) => Err("it isn't in this machine's folder"),
        Some(Some(is)) if is != right => Err("this machine's folder has another file there"),
        Some(Some(_)) => Ok(path),
    })
}

/// How many parts of a file are asked for at once. The server reads one while it sends another: with one at a time,
/// each waited for the other, which took twice as long.
const AT_ONCE: usize = 3;
/// A file a job reads, kept under its hash. A part fetched before is carried on from where it stopped.
pub(crate) fn fetch(s: &Server, f: &Value, cache: &Path, part_size: u64) -> Result<PathBuf> {
    let hash: String = f["hash"].as_str().unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric()).take(128).collect();
    let bytes = f["bytes"].as_u64().ok_or_else(|| anyhow!("a file without its size"))?;
    if hash.is_empty() { bail!("a file without its hash") }
    std::fs::create_dir_all(cache)?;
    let path = cache.join(&hash);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() == bytes) { return Ok(path) }
    let part = cache.join(format!("{hash}.part"));
    let mut have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0).min(bytes);
    let url = f["url"].as_str().ok_or_else(|| anyhow!("a file without its address"))?;
    use std::io::{Seek, Write};
    let mut out = std::fs::OpenOptions::new().create(true).write(true).truncate(have == 0).open(&part)?;
    out.seek(std::io::SeekFrom::Start(have))?;
    std::thread::scope(|threads| -> Result<()> {
        let (mut asked, mut coming) = (have, VecDeque::new());
        while have < bytes {
            while asked < bytes && coming.len() < AT_ONCE {
                let upto = (asked + part_size).min(bytes);
                let from = asked;
                coming.push_back(threads.spawn(move || -> Result<(bool, Vec<u8>)> {
                    let mut r = s.get(url, Some(format!("bytes={from}-{}", upto - 1)))?;
                    let whole = r.status().as_u16() == 200;
                    // Such as a proxy that knows no ranges: only the first answer is of use then.
                    if whole && from > 0 { return Ok((true, vec![])) }
                    Ok((whole, r.body_mut().with_config().limit(part_size.max(bytes) + 1).read_to_vec()?))
                }));
                asked = upto;
            }
            // Written in order, so what is there can be carried on from.
            let (whole, body) = coming.pop_front().unwrap().join().map_err(|_| anyhow!("fetching a file stopped"))??;
            if body.is_empty() { if whole { drop(std::fs::remove_file(&part)); } bail!("the server sent nothing of a file") }
            out.write_all(&body)?;
            have += body.len() as u64;
            if whole { break }
        }
        Ok(())
    })?;
    if have != bytes { let _ = std::fs::remove_file(&part); bail!("a file came with {have} of {bytes} bytes") }
    std::fs::rename(&part, &path)?;
    Ok(path)
}

pub(crate) fn last_line(b: &[u8]) -> String { String::from_utf8_lossy(b).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("it failed").trim().chars().take(200).collect() }
