//! Worker machines that take plugins' heavy jobs, such as one with a graphics card that is only sometimes on. A
//! machine is added once under Background work and has a key of its own, good for the jobs of the plugins that pick
//! it and nothing else. It takes a job with a lease, fetches the
//! job's files and nothing more of the library, says how far it is, and hands back the plugin's files and result,
//! which the job's kind checks as it checks a result from here. Nothing here knows a kind. A lease that runs out
//! gives the job back. See docs/v1/workers.md.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::db::now;
use crate::load::MachineLoad;
use crate::plugins::{self, Prepared};
use crate::problem::{Json, Path, Problem, R};
use crate::{App, work};
use anyhow::{Result, anyhow};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

/// How long a lease holds without word from its worker. Every progress line renews it.
pub const LEASE: i64 = 60;
/// The most jobs a worker holds: the one it works on, and the next, whose files it fetches meanwhile.
const AHEAD: usize = 2;

pub fn routes() -> OpenApiRouter<Arc<App>> {
    OpenApiRouter::new().routes(routes!(here)).routes(routes!(busy)).routes(routes!(list, add)).routes(routes!(remove)).routes(routes!(again))
        .routes(routes!(script)).routes(routes!(program)).routes(routes!(join)).routes(routes!(hello)).routes(routes!(package))
        .routes(routes!(claim)).routes(routes!(file, put_file)).routes(routes!(progress)).routes(routes!(result)).routes(routes!(fail))
}

/// How long a setup line works.
const JOINING: i64 = 600;

// The administrator's side ---------------------------------------------------------------------

/// A worker machine. Plugins pick the ones their jobs may go to.
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct Worker {
    pub id: i64,
    #[schema(example = "Upstairs")] pub name: String,
    pub created_at: i64,
    /// When it last asked for work or said how far it is
    pub seen_at: Option<i64>,
    /// The job it holds, if any
    pub job: Option<i64>,
    /// Whether it has joined with its setup line
    pub joined: bool,
    /// What it is doing, in a few words, as it said last
    #[schema(example = "Ready")] pub state: Option<String>,
    /// Its system, processor and graphics card, as it said
    #[schema(value_type = Object, example = json!({"os": "linux", "arch": "x86_64", "cpus": 16, "gpu": "NVIDIA GeForce RTX 2070"}))] pub system: Value,
    /// Not heard for two minutes: it sleeps, is off or has no network
    pub asleep: bool,
    /// Whether `workers.toml` on the server has a command that wakes it. The command itself is never shown
    pub wakes: bool,
    /// How waking it goes, if it sleeps and a job needed it
    #[schema(example = "Waking it")] pub waking: Option<String>,
    /// Folders of this server that the machine has too, from `workers.toml`: it reads files there instead of copying them
    pub folders: Vec<Shared>,
    /// How busy it is, as it says every ten seconds. Null while it sleeps, or runs an older version
    pub load: Option<MachineLoad>,
}
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct Shared {
    #[schema(example = "/mnt/videos")] pub here: String,
    #[schema(example = "/media/videos")] pub there: String,
    /// Whether the machine finds it. Null: it hasn't said yet
    pub found: Option<bool>,
}
/// What a machine said last, as long as this server runs.
#[derive(Default, Clone)]
pub struct Said { /** The folders it was told of and looked for, and whether it found each */ pub folders: BTreeMap<String, bool>, pub load: Option<MachineLoad> }
/// How busy this server is
#[derive(Serialize, ToSchema)]
struct ServerLoad { /** Null in the first second after a start */ load: Option<MachineLoad> }
/// How busy this server is, over the last minute
#[utoipa::path(get, path = "/server/load", tag = "Server", responses((status = 200, body = ServerLoad)))]
async fn here(State(a): S, who: Who) -> R<Json<ServerLoad>> {
    who.must_administer()?;
    Ok(Json(ServerLoad { load: a.load.lock().unwrap().clone() }))
}
/// The worker machines
#[utoipa::path(get, path = "/workers", tag = "Server", responses((status = 200, body = Vec<Worker>)))]
async fn list(State(a): S, who: Who) -> R<Json<Vec<Worker>>> {
    who.must_administer()?;
    blocking(move || {
        let told = crate::wake::Told::of(&a);
        let said = a.machines.lock().unwrap().clone();
        Ok(Json(a.db.read(|c| Ok(c.prepare_cached("SELECT w.id,w.name,w.created_at,w.seen_at,(SELECT job_id FROM job_leases WHERE worker_id=w.id ORDER BY since,job_id LIMIT 1),w.hash IS NOT NULL,w.state,w.system FROM workers w ORDER BY w.id")?
            .query_map([], |r| {
                let (id, name, seen_at): (i64, String, Option<i64>) = (r.get(0)?, r.get(1)?, r.get(3)?);
                let asleep = crate::wake::asleep(seen_at);
                let folders = told.folders(&name).into_iter().map(|(here, there)| Shared { found: said.get(&id).and_then(|s| s.folders.get(&there).copied()), here, there }).collect();
                let load = said.get(&id).and_then(|s| s.load.clone()).filter(|l| !asleep && l.fresh());
                Ok(Worker { folders, load, wakes: told.wakes(&name), waking: if asleep { told.say(id) } else { None }, asleep, id, name, seen_at, created_at: r.get(2)?, job: r.get(4)?, joined: r.get(5)?, state: r.get(6)?, system: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default() })
            })?.collect::<rusqlite::Result<_>>()?))?))
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct NewWorker { #[schema(example = "Upstairs")] name: String }
/// A machine's setup line: run on it, it fetches the worker program from this server and joins.
#[derive(Serialize, ToSchema)]
struct Joining {
    id: i64, name: String,
    /// Used once, until `until`
    #[schema(example = "K7Q4MX2P")] code: String,
    until: i64,
    /// Where the script is, from this server's address as the asker sees it: `curl -fsSL <it> | sh`
    #[schema(example = "/api/v1/work/join/K7Q4MX2P")] path: String,
}
fn code(a: &App, worker: i64, name: String) -> Result<Joining> {
    // Short enough to type; tried at most once per request, and good for ten minutes.
    let code: String = crate::auth::secret().chars().filter(|c| c.is_ascii_alphanumeric()).take(10).collect();
    let until = now() + JOINING;
    a.db.write(|c| Ok(c.execute("UPDATE workers SET join_hash=?2,join_until=?3 WHERE id=?1", params![worker, hex(&code), until])?))?;
    Ok(Joining { id: worker, name, path: format!("/api/v1/work/join/{code}"), code, until })
}
/// Add a worker machine. It joins with the setup line in the answer
#[utoipa::path(post, path = "/workers", tag = "Server", request_body = NewWorker, responses((status = 200, body = Joining)))]
async fn add(State(a): S, who: Who, Json(b): Json<NewWorker>) -> R<Json<Joining>> {
    who.must_administer()?;
    let name = crate::api::named(&b.name)?;
    blocking(move || {
        let wid = a.db.write(|c| { c.execute("INSERT INTO workers(name,created_at) VALUES(?1,?2)", params![name, now()])?; Ok(c.last_insert_rowid()) })?;
        Ok(Json(code(&a, wid, name)?))
    }).await
}
/// A new setup line for a machine, to set it up again. Its key keeps working until the machine joins again
#[utoipa::path(post, path = "/workers/{id}/join", tag = "Server", params(("id" = i64, Path)), responses((status = 200, body = Joining)))]
async fn again(State(a): S, who: Who, Path(worker): Path<i64>) -> R<Json<Joining>> {
    who.must_administer()?;
    blocking(move || {
        let name: Option<String> = a.db.read(|c| Ok(c.query_row("SELECT name FROM workers WHERE id=?1", [worker], |r| r.get(0)).optional()?))?;
        let Some(name) = name else { return Err(Problem::not_found().into()) };
        Ok(Json(code(&a, worker, name)?))
    }).await
}
/// Remove a worker machine: its key opens nothing, and the jobs it holds go back to the queue
#[utoipa::path(delete, path = "/workers/{id}", tag = "Server", params(("id" = i64, Path)), responses((status = 204, description = "Removed")))]
async fn remove(State(a): S, who: Who, Path(worker): Path<i64>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || {
        a.db.write(|c| {
            let held: Vec<i64> = c.prepare("SELECT job_id FROM job_leases WHERE worker_id=?1")?.query_map([worker], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            for j in &held { c.execute("UPDATE jobs SET state='waiting' WHERE id=?1", [j])?; }
            if c.execute("DELETE FROM workers WHERE id=?1", [worker])? == 0 { return Err(Problem::not_found().into()) }
            Ok(held)
        }).map(|held| { for j in held { a.work.now.lock().unwrap().remove(&j); } a.work.changed(); StatusCode::NO_CONTENT })
    }).await
}

// Joining --------------------------------------------------------------------------------------
//
// The setup line fetches a script, the script fetches this server's own program and runs `alcova worker join`,
// which trades the one-time code for the machine's key. Nothing has to be copied by hand.

/// The machine waiting to join with this code, if the code still works.
fn joining(a: &App, code: &str) -> Result<i64> {
    let w: Option<i64> = a.db.read(|c| Ok(c.query_row("SELECT id FROM workers WHERE join_hash=?1 AND join_until>=?2", params![hex(code), now()], |r| r.get(0)).optional()?))?;
    w.ok_or_else(|| Problem::new(StatusCode::GONE, "gone", "This setup line was used or is too old. Make a new one under Background work").into())
}
/// The address the asker used for this server, so the script points the machine back the same way.
fn origin(h: &HeaderMap) -> String {
    let host = h.get(header::HOST).and_then(|v| v.to_str().ok()).filter(|v| v.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b))).unwrap_or("localhost");
    let https = h.get("x-forwarded-proto").and_then(|v| v.to_str().ok()) == Some("https");
    format!("{}://{host}", if https { "https" } else { "http" })
}
/// The setup script for a worker machine. Run with `curl -fsSL <url> | sh`, or on Windows `irm '<url>?on=windows' | iex`
#[utoipa::path(get, path = "/work/join/{code}", tag = "Workers", params(("code" = String, Path), On), responses((status = 200, content_type = "text/x-shellscript", body = String), (status = 410, description = "Used or too old")))]
async fn script(State(a): S, h: HeaderMap, Path(code): Path<String>, axum::extract::Query(q): axum::extract::Query<On>) -> R<Response> {
    let windows = q.on.as_deref() == Some("windows");
    let c = code.clone();
    blocking(move || joining(&a, &c)).await?;
    if !code.bytes().all(|b| b.is_ascii_alphanumeric()) { return Err(Problem::not_found()) }
    let body = if windows { include_str!("join.ps1") } else { include_str!("join.sh") }.replace("@SERVER@", &origin(&h)).replace("@CODE@", &code);
    Ok(([(header::CONTENT_TYPE, if windows { "text/plain; charset=utf-8" } else { "text/x-shellscript; charset=utf-8" }), (header::CACHE_CONTROL, "no-store")], body).into_response())
}

#[derive(Deserialize, utoipa::IntoParams)]
struct On { /** `windows` for a script for its PowerShell */ on: Option<String> }
#[derive(Deserialize, utoipa::IntoParams)]
struct Which {
    /** A setup code that still works, for a machine that has no key yet */ code: Option<String>,
    /** The machine's system and processor, such as linux and x86_64. What the machine said when it joined, or this server's, if left out */
    os: Option<String>, arch: Option<String>,
}
/// Alcova's program of this server's version, for a worker machine's system. With a worker's key, or a setup code. One for another
/// system than this server's is fetched from Alcova's releases first
#[utoipa::path(get, path = "/work/program", tag = "Workers", params(Which), responses((status = 200, content_type = "application/octet-stream", body = Vec<u8>), (status = 410, description = "The code was used or is too old"), (status = 422, description = "There is no Alcova for this system"), (status = 502, description = "It couldn't be fetched")))]
async fn program(State(a): S, h: HeaderMap, axum::extract::Query(q): axum::extract::Query<Which>, req: axum::extract::Request) -> R<Response> {
    let program = blocking(move || {
        let said: System = match &q.code {
            Some(c) => { joining(&a, c)?; System::default() }
            None => {
                let (wid, _) = worker(&a, &h)?;
                serde_json::from_str(&a.db.read(|c| Ok(c.query_row("SELECT system FROM workers WHERE id=?1", [wid], |r| r.get::<_, String>(0))?))?).unwrap_or_default()
            }
        };
        let of = |asked: Option<String>, said: String, own: &str| asked.unwrap_or(if said.is_empty() { own.into() } else { said });
        let (os, arch) = (of(q.os, said.os, std::env::consts::OS), of(q.arch, said.arch, std::env::consts::ARCH));
        if !crate::programs::exists(&os, &arch) { return Err(Problem::new(StatusCode::UNPROCESSABLE_ENTITY, "other_system", format!("There is no Alcova for {} {}", plain(&os), plain(&arch))).into()) }
        crate::programs::get(&a, &os, &arch).map_err(|e| Problem::new(StatusCode::BAD_GATEWAY, "not_fetched", format!("Alcova for this system couldn't be fetched: {e:#}")).into())
    }).await?;
    crate::api::send(program, Some("application/octet-stream"), req, "private, no-store").await
}

fn plain(s: &str) -> String { s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(20).collect() }

/// What a machine says about itself.
#[derive(Deserialize, Serialize, ToSchema, Default, Clone, Debug, PartialEq)]
pub struct System {
    #[schema(example = "linux")] pub os: String,
    #[schema(example = "x86_64")] pub arch: String,
    pub cpus: u32,
    /// Its graphics card, if one can be used
    #[serde(default)] #[schema(example = "NVIDIA GeForce RTX 2070")] pub gpu: Option<String>,
}
#[derive(Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Join { pub code: String, pub system: System }
#[derive(Serialize, Deserialize, ToSchema)]
pub struct Joined { /** The machine's key. Kept on the machine, never shown */ pub key: String, pub name: String }
/// Trade a setup code for the machine's key. A code works once
#[utoipa::path(post, path = "/work/join", tag = "Workers", request_body = Join, responses((status = 200, body = Joined), (status = 410, description = "The code was used or is too old")))]
async fn join(State(a): S, Json(b): Json<Join>) -> R<Json<Joined>> {
    blocking(move || {
        let id = joining(&a, &b.code)?;
        let key = format!("alcova-worker-{}", crate::auth::secret());
        // An old key of a machine set up again stops working: the machine has a new one.
        let name: String = a.db.write(|c| Ok(c.query_row("UPDATE workers SET hash=?2,join_hash=NULL,join_until=NULL,system=?3,state='Joined',seen_at=?4 WHERE id=?1 AND join_hash IS NOT NULL RETURNING name", params![id, hex(&key), serde_json::to_string(&b.system)?, now()], |r| r.get(0))?))?;
        tracing::info!("worker machine {name} joined");
        Ok(Json(Joined { key, name }))
    }).await
}

#[derive(Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Hello { pub system: System, /** What it is doing, in a few words */ #[schema(example = "Ready")] pub state: String,
    /// The folders it was told of, and whether it finds each
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub folders: BTreeMap<String, bool>,
    /// The plugins it couldn't set up, and why. It tries them again itself
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub not_set_up: BTreeMap<String, String> }
/// A plugin a machine is to have ready: its package and how to prepare it.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug, PartialEq)]
pub struct Wanted {
    #[schema(example = "moving-portraits")] pub id: String,
    pub version: String,
    /// The package's hash. A new one means fetching it and preparing it again
    pub hash: String,
    #[schema(example = "python-3.12")] pub runtime: Option<String>,
    #[schema(example = "setup.sh")] pub setup: Option<String>,
}
#[derive(Serialize, Deserialize, ToSchema)]
pub struct Welcome {
    /// The plugins that picked it and are on
    pub plugins: Vec<Wanted>,
    /// The hash of the program of this server's version for the machine's system. A machine with another one fetches it and
    /// starts again. Empty while that isn't known, such as while this server fetches it
    pub program: String,
    /// Folders where it is to find files of the library itself, by their paths on the machine
    #[serde(default)] pub folders: Vec<String>,
    /// Every plugin that is installed, also those that are off. A machine deletes what it has of others after a while. None if that isn't known now
    #[serde(default)] pub installed: Option<Vec<String>>,
}
fn plain_words(s: &str) -> String { s.chars().filter(|c| !c.is_control()).take(300).collect() }
/// Say how the machine is. The answer says which plugins to have ready
#[utoipa::path(post, path = "/work/hello", tag = "Workers", security(("worker" = [])), request_body = Hello, responses((status = 200, body = Welcome)))]
async fn hello(State(a): S, h: HeaderMap, Json(b): Json<Hello>) -> R<Json<Welcome>> {
    blocking(move || {
        let (wid, name) = worker(&a, &h)?;
        a.machines.lock().unwrap().entry(wid).or_default().folders = b.folders;
        a.plugins.holds.not_set_up(wid, &b.not_set_up.iter().map(|(p, why)| (p.clone(), plain_words(why))).collect());
        let program = crate::programs::hash(&a, &b.system.os, &b.system.arch);
        // The machine can't know it: it goes on with the version it has.
        let said = match &program { Err(Some(why)) if !b.state.starts_with("Needs attention") => format!("Needs attention: this version of Alcova couldn't be fetched for it ({why})"), _ => b.state };
        let state: String = said.chars().filter(|c| !c.is_control()).take(120).collect();
        a.db.write(|c| Ok(c.execute("UPDATE workers SET system=?2,state=?3,seen_at=?4 WHERE id=?1", params![wid, serde_json::to_string(&b.system)?, state, now()])?))?;
        let ids: Vec<String> = a.db.read(|c| Ok(c.prepare_cached("SELECT p.id FROM plugin_workers pw JOIN plugins p ON p.id=pw.plugin WHERE pw.worker=?1 AND p.state='on' ORDER BY p.id")?.query_map([wid], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
        let mut plugins = vec![];
        for id in ids {
            let Some(m) = plugins::manifest(&a, &id)? else { continue };
            plugins.push(Wanted { hash: package_hash(&plugins::folder(&a, &id))?, id, version: m.version, runtime: m.runtime, setup: m.setup });
        }
        let folders = crate::wake::folders(&a.data, &name).into_values().collect();
        Ok(Json(Welcome { installed: plugins::installed(&a), plugins, folders, program: program.unwrap_or_default() }))
    }).await
}

/// Say how busy the machine is. It also counts as a sign of life
#[utoipa::path(post, path = "/work/load", tag = "Workers", security(("worker" = [])), request_body = MachineLoad, responses((status = 204, description = "Shown until the next one")))]
async fn busy(State(a): S, h: HeaderMap, Json(b): Json<MachineLoad>) -> R<StatusCode> {
    blocking(move || {
        let (wid, _) = worker(&a, &h)?;
        a.machines.lock().unwrap().entry(wid).or_default().load = Some(b.sane());
        Ok(StatusCode::NO_CONTENT)
    }).await
}

/// The files of a plugin's folder that make its package: not its environment, models, work, store or links, which
/// each machine makes or downloads itself, nor what Alcova keeps of it (media).
fn package_files(dir: &std::path::Path) -> Result<Vec<(String, std::path::PathBuf)>> {
    const SKIP: &[&str] = &["venv", ".venv", "models", "work", "store", "media", "cache", "__pycache__", "node_modules"];
    let mut out = vec![];
    let mut todo = vec![(String::new(), dir.to_path_buf())];
    while let Some((rel, d)) = todo.pop() {
        for e in std::fs::read_dir(&d)? {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            let t = e.file_type()?;
            if t.is_symlink() || name.starts_with('.') || name.ends_with(".part") || name.ends_with(".pyc") { continue }
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if t.is_dir() { if !SKIP.contains(&name.as_str()) { todo.push((r, e.path())) } } else if t.is_file() { out.push((r, e.path())) }
        }
    }
    out.sort();
    Ok(out)
}
fn package_hash(dir: &std::path::Path) -> Result<String> {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    for (r, p) in package_files(dir)? {
        h.update(r.as_bytes()); h.update([0]);
        h.update(std::fs::read(&p)?); h.update([0]);
    }
    Ok(h.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect())
}
/// The hash of the program that runs here, as it was when it started: an update may have put another one in its place.
pub(crate) fn program_hash() -> Result<&'static str> {
    static HASH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    if let Some(h) = HASH.get() { return Ok(h) }
    let h = crate::programs::hash_of(&std::env::current_exe()?)?;
    Ok(HASH.get_or_init(|| h))
}
/// A plugin's package, as a zip, for a machine it picked
#[utoipa::path(get, path = "/work/plugins/{id}", tag = "Workers", security(("worker" = [])), params(("id" = String, Path)), responses((status = 200, content_type = "application/zip", body = Vec<u8>), (status = 404, description = "Not a plugin that picked this machine")))]
async fn package(State(a): S, h: HeaderMap, Path(id): Path<String>) -> R<Response> {
    let zip = blocking(move || {
        let (wid, _) = worker(&a, &h)?;
        let picked = a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM plugin_workers pw JOIN plugins p ON p.id=pw.plugin WHERE pw.worker=?1 AND pw.plugin=?2 AND p.state='on'")?.exists(params![wid, id])?))?;
        if !picked { return Err(Problem::not_found().into()) }
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (r, p) in package_files(&plugins::folder(&a, &id))? {
            let mut o = zip::write::SimpleFileOptions::default();
            // Windows doesn't know which files are programs. A machine with another system has to.
            #[cfg(windows)] { use std::io::Read; let mut b = [0; 2]; if std::fs::File::open(&p)?.read_exact(&mut b).is_ok() && &b == b"#!" { o = o.unix_permissions(0o755); } }
            #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; o = o.unix_permissions(std::fs::metadata(&p)?.permissions().mode() & 0o755); }
            z.start_file(r, o)?;
            std::io::copy(&mut std::fs::File::open(&p)?, &mut z)?;
        }
        Ok(z.finish()?.into_inner())
    }).await?;
    Ok(([(header::CONTENT_TYPE, "application/zip"), (header::CACHE_CONTROL, "no-store")], zip).into_response())
}

// The worker's side ----------------------------------------------------------------------------

fn hex(key: &str) -> String { crate::auth::hash(key).iter().map(|b| format!("{b:02x}")).collect() }

/// The worker machine a request comes from, by its key: `Authorization: Worker <key>`. Its id and name.
fn worker(a: &App, h: &HeaderMap) -> Result<(i64, String)> {
    let key = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Worker "));
    let stranger = || Problem::new(StatusCode::UNAUTHORIZED, "sign_in", "This needs a worker's key");
    let Some(key) = key else { return Err(stranger().into()) };
    let found: Option<(i64, String, Option<i64>)> = a.db.read(|c| Ok(c.prepare_cached("SELECT id,name,seen_at FROM workers WHERE hash=?1")?
        .query_row([hex(key)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?))?;
    let Some((id, name, seen)) = found else { return Err(stranger().into()) };
    if seen.is_none_or(|s| now() - s >= 10) { a.db.write(|c| Ok(c.execute("UPDATE workers SET seen_at=?2 WHERE id=?1", params![id, now()])?))?; }
    Ok((id, name))
}

struct Lease { job: work::Taken, plugin: String, kind: String, ctx: Value, files: Value, done: f64, since: i64 }
/// The lease behind a token, if this worker still holds it. Anything else is gone: lapsed, given to someone else,
/// finished, or never this worker's.
fn lease(a: &App, worker: i64, token: &str) -> Result<Lease> {
    let found = a.db.read(|c| Ok(c.prepare_cached("SELECT j.id,j.item,j.options,j.attempts,json_extract(j.options,'$.plugin'),l.kind,l.ctx,l.files,l.done,l.since FROM job_leases l JOIN jobs j ON j.id=l.job_id WHERE l.token=?1 AND l.worker_id=?2")?
        .query_row(params![token, worker], |r| Ok(Lease {
            job: work::Taken { id: r.get(0)?, item: r.get(1)?, options: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(), attempts: r.get(3)? },
            plugin: r.get(4)?, kind: r.get(5)?, ctx: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(), files: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default(), done: r.get(8)?, since: r.get(9)?,
        })).optional()?))?;
    found.ok_or_else(|| Problem::new(StatusCode::GONE, "gone", "This job isn't yours any more. Drop it").into())
}
/// Where a lease's result files wait for its result.
fn results(a: &App, l: &Lease) -> std::path::PathBuf { plugins::folder(a, &l.plugin).join("work").join(format!("remote-{}", l.job.id)) }
/// Ends a job a worker held, as a job that ran here ends.
fn finish(a: &App, l: Lease, done: Result<()>) -> Result<()> {
    // Someone may have stopped it meanwhile: it ends once.
    if a.db.write(|c| Ok(c.execute("DELETE FROM job_leases WHERE job_id=?1", [l.job.id])?))? == 0 { return Ok(()) }
    let _ = std::fs::remove_dir_all(results(a, &l));
    work::close_taken(a, l.job, (now() - l.since) as f64, done)
}

/// Ends a stopped job a worker holds without waiting for its next word, which can take a while during a copy.
/// The worker is told the job isn't its any more, and drops it.
pub fn stop(a: &App, job: i64) -> Result<()> {
    let held: Option<(i64, String)> = a.db.read(|c| Ok(c.prepare_cached("SELECT worker_id,token FROM job_leases WHERE job_id=?1")?.query_row([job], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))?;
    if let Some((worker, token)) = held && let Ok(l) = lease(a, worker, &token) { finish(a, l, Ok(()))?; }
    Ok(())
}

/// Gives back the jobs of workers that stopped answering: they wait again, and fail after a few tries.
pub fn lapsed(a: &App) -> Result<()> {
    let gone: Vec<(i64, String)> = a.db.write(|c| {
        let gone: Vec<(i64, String)> = c.prepare("SELECT l.job_id,json_extract(j.options,'$.plugin') FROM job_leases l JOIN jobs j ON j.id=l.job_id WHERE l.until<?1")?.query_map([now()], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        for (j, _) in &gone {
            c.execute("DELETE FROM job_leases WHERE job_id=?1", [j])?;
            c.execute(&format!("UPDATE OR IGNORE jobs SET state=CASE WHEN attempts>={} THEN 'failed' ELSE 'waiting' END,error='Its worker stopped answering' WHERE id=?1", work::TRIES), [j])?;
        }
        Ok(gone)
    })?;
    if !gone.is_empty() {
        tracing::warn!("{} jobs went back to the queue: their workers stopped answering", gone.len());
        let mut n = a.work.now.lock().unwrap();
        for (j, _) in &gone { n.remove(j); }
        drop(n);
        for (j, plugin) in gone { let _ = std::fs::remove_dir_all(plugins::folder(a, &plugin).join("work").join(format!("remote-{j}"))); }
        a.work.changed();
    }
    Ok(())
}

/// A file a job reads: where to fetch it, and its hash, so a worker that has it already needn't.
#[derive(Serialize, Deserialize, ToSchema)]
struct File { #[schema(example = "/api/v1/work/Zk3…/files/photo")] url: String, #[schema(example = "9e107d9d372bb6826bd81d3542a419d6")] hash: String, bytes: u64,
    /// Where the machine has it too, if it does. It checks that before using it, and otherwise fetches the file
    #[serde(default, skip_serializing_if = "Option::is_none")] at: Option<At> }
#[derive(Serialize, Deserialize, ToSchema)]
struct At { #[schema(example = "/media/videos/Harbour.mp4")] path: String, /** What `print` in machine.rs makes of the right file */ #[schema(example = "5f1c…")] print: String }
/// A job for a worker. The worker knows no kinds: it gives the plugin `input`, with each file's local path under its
/// name and its own `out` and `store` folders, as Alcova does here.
#[derive(Serialize, ToSchema)]
struct WorkJob {
    /// The token for this job. Every other request about it names it
    lease: String,
    /// The plugin whose job it is
    #[schema(example = "moving-portraits")] plugin: String,
    /// Until when the lease holds, unless the worker says how far it is
    until: i64,
    #[schema(example = "portrait-clip")] kind: String,
    /// The plugin's input besides its files and folders
    #[schema(value_type = Object, example = json!({"kind": "portrait-clip", "photo_hash": "9e107d9d372bb6826bd81d3542a419d6"}))] input: Value,
    /// The files it reads, by name
    files: BTreeMap<String, File>,
    #[schema(value_type = Object)] settings: Value,
    /// The most its result's files may take, in all
    most_bytes: u64,
}
/// Take the next job of the plugins that picked this worker machine. Nothing waiting: 204
#[derive(Deserialize, ToSchema, Default)]
#[serde(deny_unknown_fields)]
struct WorkClaim {
    /// The plugins this machine has, by id. Jobs of others aren't given to it. Left out: any that picked it
    #[serde(default)] plugins: Option<Vec<String>>,
    /// The leases it still works on. With one, it gets the next job to fetch the files of meanwhile. Others it held are given up
    #[serde(default)] holding: Vec<String>,
}
#[utoipa::path(post, path = "/work/claim", tag = "Workers", security(("worker" = [])), request_body = WorkClaim, responses((status = 200, body = WorkJob), (status = 204, description = "Nothing to do now")))]
async fn claim(State(a): S, h: HeaderMap, body: Bytes) -> R<Response> {
    let ask: WorkClaim = if body.is_empty() { WorkClaim::default() } else { serde_json::from_slice(&body).map_err(|e| Problem::field("plugins", e.to_string()))? };
    let has = ask.plugins.map(|p| Value::from(p).to_string());
    blocking(move || {
        let (wid, name) = worker(&a, &h)?;
        lapsed(&a)?;
        // One job at a time, and the next one to fetch the files of: a worker has given up on what it doesn't say it holds.
        let held: Vec<String> = a.db.read(|c| Ok(c.prepare("SELECT token FROM job_leases WHERE worker_id=?1")?.query_map([wid], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
        let (kept, given_up): (Vec<String>, Vec<String>) = held.into_iter().partition(|t| ask.holding.contains(t));
        if kept.len() >= AHEAD { return Ok(StatusCode::NO_CONTENT.into_response()) }
        for t in given_up { let l = lease(&a, wid, &t)?; finish(&a, l, Err(anyhow!("Its worker gave it up")))?; }
        let (busy, reach) = (work::playing(&a) || a.vision.busy(), crate::visual_many::reach(&a, wid, &name));
        let cant = a.plugins.holds.on(Some(wid));
        for _ in 0..50 {
            if a.work.settings().paused { break }
            let token = crate::auth::secret();
            let taken = a.db.write(|c| {
                // In their order, passing over videos that this machine would have to have copied. Training is never the
                // next one while another job runs: something more important may come before its turn.
                let mut q = c.prepare_cached(&format!("SELECT j.id,j.item,j.options FROM jobs j JOIN plugins p ON p.id=json_extract(j.options,'$.plugin') JOIN plugin_workers pw ON pw.plugin=p.id AND pw.worker=?1 WHERE j.state='waiting' AND j.kind='plugin' AND p.state='on' AND (?3 IS NULL OR p.id IN (SELECT value FROM json_each(?3))) AND p.place<>'here' AND json_extract(j.options,'$.here') IS NULL AND NOT (?4 AND {}) AND NOT (?6 AND json_extract(j.options,'$.kind') IS 'training') AND j.run_after<=?2 AND p.id NOT IN (SELECT value FROM json_each(?5)) ORDER BY j.priority DESC,j.id", work::FOR_LATER.replace("jobs.", "j.")))?;
                let mut rows = q.query(params![wid, now(), has, busy, cant, !kept.is_empty()])?;
                let mut next = None;
                while let Some(r) = rows.next()? {
                    let (id, item, options): (i64, i64, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
                    if crate::visual_many::may_take(c, item, &serde_json::from_str(&options).unwrap_or_default(), &reach)? { next = Some((id, item, options)); break }
                }
                drop(rows);
                let Some((id, item, options)) = next else { return Ok(None) };
                let attempts: i64 = c.prepare_cached("UPDATE jobs SET state='running',attempts=attempts+1 WHERE id=?1 RETURNING attempts")?.query_row([id], |r| r.get(0))?;
                Ok(Some((id, item, options, attempts)))
            })?;
            let Some((id, item, options, attempts)) = taken else { break };
            let options: Value = serde_json::from_str(&options).unwrap_or_default();
            let t = work::Taken { id, item, options: options.clone(), attempts };
            let p = match plugins::prepare(&a, item, &options) {
                Ok(Some(p)) => p,
                // Nothing to make, such as a clip that is current already: done, and on to the next.
                Ok(None) => { work::close_taken(&a, t, 0.0, Ok(()))?; continue }
                Err(e) => { work::close_taken(&a, t, 0.0, Err(e))?; continue }
            };
            let Prepared { fields, files, settings, ctx, .. } = p;
            let kind = plugins::kind_of(&options).to_string();
            let paths: serde_json::Map<String, Value> = files.iter().map(|f| (f.name.clone(), json!(f.path))).collect();
            let until = now() + LEASE;
            a.db.write(|c| Ok(c.execute("INSERT INTO job_leases(job_id,worker_id,token,until,since,kind,ctx,files) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", params![id, wid, token, until, now(), kind, ctx.to_string(), Value::Object(paths).to_string()])?))?;
            let only = work::part_of("plugin", &options);
            work::begins(&a, "plugin", only.as_deref(), item, Some(&name));
            let mut n = work::Now { machine: Some(name.clone()), ..work::Now::new("plugin", only, item) };
            let shared = crate::wake::folders(&a.data, &name);
            // A file that can't be read here can't be checked there: fetching it says what is wrong.
            let at = |f: &plugins::Input| crate::wake::there(&shared, &f.path).and_then(|path| Some(At { path, print: crate::machine::print(&f.path).ok()? }));
            let files: BTreeMap<String, File> = files.into_iter().map(|f| (f.name.clone(), File { url: format!("/api/v1/work/{token}/files/{}", f.name), at: at(&f), hash: f.hash, bytes: f.bytes })).collect();
            // Until the plugin there says something: a large video takes longer to get there than one thinks.
            if files.values().any(|f| f.at.is_none()) { n.say(&format!("Copying {} to {name}", if [crate::found::MOMENTS, crate::visual::KIND, crate::trial::KIND].contains(&kind.as_str()) { "the video" } else { "its files" })); }
            a.work.now.lock().unwrap().insert(id, n);
            // Stopped just as it was taken.
            if plugins::stopped(&a, id) { stop(&a, id)?; continue }
            let _ = a.work.events.send(work::Event::Work);
            let job = WorkJob { plugin: plugins::kind_plugin(&options), most_bytes: plugins::most_bytes(&kind), lease: token, until, kind, input: Value::Object(fields), files, settings };
            return Ok(axum::Json(job).into_response());
        }
        Ok(StatusCode::NO_CONTENT.into_response())
    }).await
}

/// A file the job reads, by its name in the job. Ranges are answered, so a large one can be fetched in parts
#[utoipa::path(get, path = "/work/{lease}/files/{name}", tag = "Workers", security(("worker" = [])), params(("lease" = String, Path), ("name" = String, Path)), responses((status = 200, content_type = "application/octet-stream", body = Vec<u8>), (status = 206, description = "Part of it"), (status = 410, description = "The lease is gone")))]
async fn file(State(a): S, Path((token, name)): Path<(String, String)>, req: axum::extract::Request) -> R<Response> {
    let h = req.headers().clone();
    let path = blocking(move || {
        let (wid, _) = worker(&a, &h)?;
        let l = lease(&a, wid, &token)?;
        // The machine should have found it in its own folder. Copying a whole library is only for who asked for it.
        if l.kind == crate::visual::KIND && l.job.options["copy"] != true { return Err(Problem::new(StatusCode::CONFLICT, "not_copied", "The machine can't read this video from its own folder, and copying it wasn't allowed").into()) }
        l.files[&name].as_str().map(std::path::PathBuf::from).ok_or_else(|| Problem::not_found().into())
    }).await?;
    crate::api::send(path, Some("application/octet-stream"), req, "private, no-store").await
}

/// Hand over a file the plugin made, before its result names it
#[utoipa::path(put, path = "/work/{lease}/files/{name}", tag = "Workers", security(("worker" = [])), params(("lease" = String, Path), ("name" = String, Path)), request_body(content = Vec<u8>, content_type = "application/octet-stream"), responses((status = 204, description = "Kept until the result"), (status = 413, description = "More than the job's results may take: the job failed"), (status = 410, description = "The lease is gone")))]
async fn put_file(State(a): S, h: HeaderMap, Path((token, name)): Path<(String, String)>, body: axum::body::Body) -> R<StatusCode> {
    // Who is asking and for what comes first: what a kind's files may take can be a lot to hold for a stranger.
    let (b, t, h2) = (a.clone(), token.clone(), h.clone());
    let most = blocking(move || { let (wid, _) = worker(&b, &h2)?; Ok(plugins::most_bytes(&lease(&b, wid, &t)?.kind)) }).await?;
    let (mut parts, mut got) = (body.into_data_stream(), vec![]);
    // What is over the limit isn't kept: that it is, is all that counts.
    while got.len() as u64 <= most && let Some(p) = futures_util::StreamExt::next(&mut parts).await { got.extend_from_slice(&p.map_err(|_| Problem::field("name", "The file didn't arrive whole"))?); }
    blocking(move || {
        let (wid, _) = worker(&a, &h)?;
        let l = lease(&a, wid, &token)?;
        if !plugins::plain_name(&name) { return Err(Problem::field("name", "A file name, not a path").into()) }
        let dir = results(&a, &l);
        std::fs::create_dir_all(&dir)?;
        let already: u64 = std::fs::read_dir(&dir)?.flatten().filter(|e| e.file_name() != *name.as_str()).filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum();
        if already + got.len() as u64 > most {
            let why = format!("Its files are more than {} KB", most / 1024);
            finish(&a, l, Err(anyhow!("{why}")))?;
            return Err(Problem::new(StatusCode::PAYLOAD_TOO_LARGE, "too_large", why).into());
        }
        std::fs::write(dir.join(&name), &got)?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct WorkProgress {
    /// From 0 to 1, never going back
    done: f64,
    /// What it is doing, in a few words
    #[serde(default)] note: Option<String>,
    /// The tracks it has so far, with `upto`, as in the plugin's progress line
    #[serde(default)] #[schema(value_type = Option<Object>)] tracks: Option<Value>,
}
#[derive(Serialize, ToSchema)]
struct Heard { /** Stop and drop the job: someone stopped it, the plugin was turned off, is to run here only, or no longer picks this machine */ cancel: bool, /** Have the plugin save and answer that there is more to do: training makes way for other work */ pause: bool, until: i64 }
/// Say how far the job is. This keeps the lease
#[utoipa::path(post, path = "/work/{lease}/progress", tag = "Workers", security(("worker" = [])), params(("lease" = String, Path)), request_body = WorkProgress, responses((status = 200, body = Heard), (status = 410, description = "The lease is gone")))]
async fn progress(State(a): S, h: HeaderMap, Path(token): Path<String>, Json(b): Json<WorkProgress>) -> R<Json<Heard>> {
    blocking(move || {
        let (wid, _) = worker(&a, &h)?;
        let l = lease(&a, wid, &token)?;
        if !(0.0..=1.0).contains(&b.done) || b.done < l.done {
            let why = format!("It broke the rules: progress {} after {}", b.done, l.done);
            finish(&a, l, Err(anyhow!("{why}")))?;
            return Err(Problem::field("done", why).into());
        }
        if plugins::stopped(&a, l.job.id) { finish(&a, l, Ok(()))?; return Ok(Json(Heard { cancel: true, pause: false, until: now() })) }
        let wanted: bool = a.db.read(|c| Ok(c.query_row("SELECT state='on' AND place<>'here' AND EXISTS(SELECT 1 FROM plugin_workers WHERE plugin=p.id AND worker=?2) FROM plugins p WHERE id=?1", params![l.plugin, wid], |r| r.get(0)).optional()?.unwrap_or(false)))?;
        if !wanted { finish(&a, l, Err(anyhow!("It was cancelled")))?; return Ok(Json(Heard { cancel: true, pause: false, until: now() })) }
        let until = now() + LEASE;
        a.db.write(|c| Ok(c.execute("UPDATE job_leases SET until=?2,done=?3 WHERE token=?1", params![token, until, b.done])?))?;
        if let Some(n) = a.work.now.lock().unwrap().get_mut(&l.job.id) {
            // Nothing done yet, such as while a video is copied, says nothing about how long the rest takes.
            if b.done > 0.0 { n.far(b.done); }
            if let Some(note) = &b.note { n.say(note); }
        }
        // For a job this machine took already, so it isn't asked in vain for one the machine can't do.
        let pause = l.kind == crate::training::KIND && (a.work.settings().paused || now() - l.since >= crate::training::TURN_S
            || a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM job_leases WHERE worker_id=?1 AND token<>?2")?.exists(params![wid, token])?))?);
        if let Some(t) = &b.tracks && l.kind == crate::found::MOMENTS { crate::tracks::so_far(&a, l.job.id, l.job.item, t); }
        if b.note.is_some() { let _ = a.work.events.send(work::Event::Work); }
        Ok(Json(Heard { cancel: false, pause, until }))
    }).await
}

/// The plugin's result line, without its type and job, such as `{"media": {"file": "clip.mp4"}}` or
/// `{"media": null}`. The files it names were handed over first. The job's kind checks it, and the job ends either way
#[utoipa::path(post, path = "/work/{lease}/result", tag = "Workers", security(("worker" = [])), params(("lease" = String, Path)), request_body(content = Object), responses((status = 204, description = "Taken"), (status = 422, description = "Refused: the job failed with the reason"), (status = 410, description = "The lease is gone")))]
async fn result(State(a): S, h: HeaderMap, Path(token): Path<String>, Json(b): Json<Value>) -> R<StatusCode> {
    blocking(move || {
        let (wid, _) = worker(&a, &h)?;
        let l = lease(&a, wid, &token)?;
        let dir = results(&a, &l);
        std::fs::create_dir_all(&dir)?;
        let taken = if b.is_object() { plugins::accept(&a, &l.plugin, l.job.item, &l.kind, &l.ctx, &b, &dir) } else { Err(anyhow!("Its result isn't an object")) };
        let why = taken.as_ref().err().filter(|e| !e.is::<crate::training::More>()).map(|e| format!("{e:#}"));
        a.plugins.holds.started(&l.plugin, Some(wid));
        finish(&a, l, taken)?;
        match why { None => Ok(StatusCode::NO_CONTENT), Some(w) => Err(Problem::new(StatusCode::UNPROCESSABLE_ENTITY, "refused", w).into()) }
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct WorkError { #[schema(example = "Out of graphics memory")] message: String,
    /// The plugin's program couldn't start at all, or isn't set up there: the job waits again, and so does the plugin's other work for this machine
    #[serde(default)] couldnt_start: bool,
    /// With it: the last thing the program said
    #[serde(default)] last: Option<String>,
    /// With it: it isn't set up there
    #[serde(default)] missing: bool }
/// The plugin failed: the job ends with its reason, or waits again if the plugin couldn't start
#[utoipa::path(post, path = "/work/{lease}/error", tag = "Workers", security(("worker" = [])), params(("lease" = String, Path)), request_body = WorkError, responses((status = 204, description = "Ended"), (status = 410, description = "The lease is gone")))]
async fn fail(State(a): S, h: HeaderMap, Path(token): Path<String>, Json(b): Json<WorkError>) -> R<StatusCode> {
    blocking(move || {
        let (wid, _) = worker(&a, &h)?;
        let l = lease(&a, wid, &token)?;
        let why: String = b.message.chars().filter(|c| !c.is_control()).take(200).collect();
        if b.couldnt_start { finish(&a, l, Err(crate::holds::CantStart { why, last: b.last.as_deref().map(plain_words), missing: b.missing, worker: Some(wid) }.into()))?; }
        else { a.plugins.holds.started(&l.plugin, Some(wid)); finish(&a, l, Err(anyhow!("{why}")))?; }
        Ok(StatusCode::NO_CONTENT)
    }).await
}
