//! Worker machines that take plugins' heavy jobs, such as one with a graphics card that is only sometimes on. A
//! machine is added once under Background work and has a key of its own, good for the jobs of the plugins that pick
//! it and nothing else. It takes a job with a lease, fetches the
//! job's files and nothing more of the library, says how far it is, and hands back the plugin's files and result,
//! which the job's kind checks as it checks a result from here. Nothing here knows a kind. A lease that runs out
//! gives the job back. See docs/v1/workers.md.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::db::now;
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
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

/// How long a lease holds without word from its worker. Every progress line renews it.
pub const LEASE: i64 = 60;

pub fn routes() -> OpenApiRouter<Arc<App>> {
    OpenApiRouter::new().routes(routes!(list, add)).routes(routes!(remove))
        .routes(routes!(claim)).routes(routes!(file, put_file)).routes(routes!(progress)).routes(routes!(result)).routes(routes!(fail))
}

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
}
/// The worker machines
#[utoipa::path(get, path = "/workers", tag = "Server", responses((status = 200, body = Vec<Worker>)))]
async fn list(State(a): S, who: Who) -> R<Json<Vec<Worker>>> {
    who.must_administer()?;
    blocking(move || Ok(Json(a.db.read(|c| Ok(c.prepare_cached("SELECT w.id,w.name,w.created_at,w.seen_at,l.job_id FROM workers w LEFT JOIN job_leases l ON l.worker_id=w.id ORDER BY w.id")?
        .query_map([], |r| Ok(Worker { id: r.get(0)?, name: r.get(1)?, created_at: r.get(2)?, seen_at: r.get(3)?, job: r.get(4)? }))?.collect::<rusqlite::Result<_>>()?))?))).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct NewWorker { #[schema(example = "Upstairs")] name: String }
/// A new worker machine's key, shown this once.
#[derive(Serialize, ToSchema)]
struct WorkerKey { id: i64, name: String, /** Give it to the worker machine. It is shown only now */ key: String }
/// Add a worker machine. Its key is good for the jobs of the plugins that pick it, and nothing else
#[utoipa::path(post, path = "/workers", tag = "Server", request_body = NewWorker, responses((status = 200, body = WorkerKey)))]
async fn add(State(a): S, who: Who, Json(b): Json<NewWorker>) -> R<Json<WorkerKey>> {
    who.must_administer()?;
    let name = crate::api::named(&b.name)?;
    blocking(move || {
        let key = format!("alcova-worker-{}", crate::auth::secret());
        let wid = a.db.write(|c| { c.execute("INSERT INTO workers(name,hash,created_at) VALUES(?1,?2,?3)", params![name, hex(&key), now()])?; Ok(c.last_insert_rowid()) })?;
        Ok(Json(WorkerKey { id: wid, name, key }))
    }).await
}
/// Remove a worker machine: its key opens nothing, and a job it holds goes back to the queue
#[utoipa::path(delete, path = "/workers/{id}", tag = "Server", params(("id" = i64, Path)), responses((status = 204, description = "Removed")))]
async fn remove(State(a): S, who: Who, Path(worker): Path<i64>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || {
        a.db.write(|c| {
            let held: Option<i64> = c.query_row("SELECT job_id FROM job_leases WHERE worker_id=?1", [worker], |r| r.get(0)).optional()?;
            if let Some(j) = held { c.execute("UPDATE jobs SET state='waiting' WHERE id=?1", [j])?; }
            if c.execute("DELETE FROM workers WHERE id=?1", [worker])? == 0 { return Err(Problem::not_found().into()) }
            Ok(held)
        }).map(|held| { if let Some(j) = held { a.work.now.lock().unwrap().remove(&j); } a.work.changed(); StatusCode::NO_CONTENT })
    }).await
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
    let _ = std::fs::remove_dir_all(results(a, &l));
    a.db.write(|c| Ok(c.execute("DELETE FROM job_leases WHERE job_id=?1", [l.job.id])?))?;
    work::close_taken(a, l.job, (now() - l.since) as f64, done)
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
struct File { #[schema(example = "/api/v1/work/Zk3…/files/photo")] url: String, #[schema(example = "9e107d9d372bb6826bd81d3542a419d6")] hash: String, bytes: u64 }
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
    files: std::collections::BTreeMap<String, File>,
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
}
#[utoipa::path(post, path = "/work/claim", tag = "Workers", security(("worker" = [])), request_body = WorkClaim, responses((status = 200, body = WorkJob), (status = 204, description = "Nothing to do now")))]
async fn claim(State(a): S, h: HeaderMap, body: Bytes) -> R<Response> {
    let ask: WorkClaim = if body.is_empty() { WorkClaim::default() } else { serde_json::from_slice(&body).map_err(|e| Problem::field("plugins", e.to_string()))? };
    let has = ask.plugins.map(|p| Value::from(p).to_string());
    blocking(move || {
        let (wid, name) = worker(&a, &h)?;
        lapsed(&a)?;
        // One job at a time: a worker that asks again has given up on what it held.
        let held: Option<String> = a.db.read(|c| Ok(c.query_row("SELECT token FROM job_leases WHERE worker_id=?1", [wid], |r| r.get(0)).optional()?))?;
        if let Some(t) = held { let l = lease(&a, wid, &t)?; finish(&a, l, Err(anyhow!("Its worker gave it up")))?; }
        for _ in 0..50 {
            if a.work.settings().paused { break }
            let token = crate::auth::secret();
            let taken = a.db.write(|c| {
                let next: Option<(i64, i64, String, i64)> = c.prepare_cached("UPDATE jobs SET state='running',attempts=attempts+1 WHERE id=(SELECT j.id FROM jobs j JOIN plugins p ON p.id=json_extract(j.options,'$.plugin') JOIN plugin_workers pw ON pw.plugin=p.id AND pw.worker=?1 WHERE j.state='waiting' AND j.kind='plugin' AND p.state='on' AND (?3 IS NULL OR p.id IN (SELECT value FROM json_each(?3))) AND p.place<>'here' AND j.run_after<=?2 ORDER BY j.priority DESC,j.id LIMIT 1) RETURNING id,item,options,attempts")?
                    .query_row(params![wid, now(), has], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
                Ok(next)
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
            a.work.now.lock().unwrap().insert(id, work::Now { kind: "plugin", only: None, item, since: now(), done: None, files: None, pictures: None, parts: vec![], note: Some(format!("On {name}")), glimpse: None });
            let _ = a.work.events.send(work::Event::Work);
            let files = files.into_iter().map(|f| (f.name.clone(), File { url: format!("/api/v1/work/{token}/files/{}", f.name), hash: f.hash, bytes: f.bytes })).collect();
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
        l.files[&name].as_str().map(std::path::PathBuf::from).ok_or_else(|| Problem::not_found().into())
    }).await?;
    crate::api::send(path, Some("application/octet-stream"), req, "private, no-store").await
}

/// Hand over a file the plugin made, before its result names it
#[utoipa::path(put, path = "/work/{lease}/files/{name}", tag = "Workers", security(("worker" = [])), params(("lease" = String, Path), ("name" = String, Path)), request_body(content = Vec<u8>, content_type = "application/octet-stream"), responses((status = 204, description = "Kept until the result"), (status = 413, description = "More than the job's results may take: the job failed"), (status = 410, description = "The lease is gone")))]
async fn put_file(State(a): S, h: HeaderMap, Path((token, name)): Path<(String, String)>, body: Bytes) -> R<StatusCode> {
    blocking(move || {
        let (wid, _) = worker(&a, &h)?;
        let l = lease(&a, wid, &token)?;
        if !plugins::plain_name(&name) { return Err(Problem::field("name", "A file name, not a path").into()) }
        let dir = results(&a, &l);
        std::fs::create_dir_all(&dir)?;
        let already: u64 = std::fs::read_dir(&dir)?.flatten().filter(|e| e.file_name() != *name.as_str()).filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum();
        let most = plugins::most_bytes(&l.kind);
        if already + body.len() as u64 > most {
            let why = format!("Its files are {} KB, more than {} KB", (already + body.len() as u64) / 1024, most / 1024);
            finish(&a, l, Err(anyhow!("{why}")))?;
            return Err(Problem::new(StatusCode::PAYLOAD_TOO_LARGE, "too_large", why).into());
        }
        std::fs::write(dir.join(&name), &body)?;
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
}
#[derive(Serialize, ToSchema)]
struct Heard { /** Stop and drop the job: the plugin was turned off, is to run here only, or no longer picks this machine */ cancel: bool, until: i64 }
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
        let wanted: bool = a.db.read(|c| Ok(c.query_row("SELECT state='on' AND place<>'here' AND EXISTS(SELECT 1 FROM plugin_workers WHERE plugin=p.id AND worker=?2) FROM plugins p WHERE id=?1", params![l.plugin, wid], |r| r.get(0)).optional()?.unwrap_or(false)))?;
        if !wanted { finish(&a, l, Err(anyhow!("It was cancelled")))?; return Ok(Json(Heard { cancel: true, until: now() })) }
        let until = now() + LEASE;
        a.db.write(|c| Ok(c.execute("UPDATE job_leases SET until=?2,done=?3 WHERE token=?1", params![token, until, b.done])?))?;
        if let Some(n) = a.work.now.lock().unwrap().get_mut(&l.job.id) {
            n.done = Some(b.done);
            if let Some(note) = &b.note { n.note = Some(note.chars().filter(|c| !c.is_control()).take(120).collect()) }
        }
        if b.note.is_some() { let _ = a.work.events.send(work::Event::Work); }
        Ok(Json(Heard { cancel: false, until }))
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
        let why = taken.as_ref().err().map(|e| format!("{e:#}"));
        finish(&a, l, taken)?;
        match why { None => Ok(StatusCode::NO_CONTENT), Some(w) => Err(Problem::new(StatusCode::UNPROCESSABLE_ENTITY, "refused", w).into()) }
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct WorkError { #[schema(example = "Out of graphics memory")] message: String }
/// The plugin failed: the job ends with its reason
#[utoipa::path(post, path = "/work/{lease}/error", tag = "Workers", security(("worker" = [])), params(("lease" = String, Path)), request_body = WorkError, responses((status = 204, description = "Ended"), (status = 410, description = "The lease is gone")))]
async fn fail(State(a): S, h: HeaderMap, Path(token): Path<String>, Json(b): Json<WorkError>) -> R<StatusCode> {
    blocking(move || {
        let (wid, _) = worker(&a, &h)?;
        let l = lease(&a, wid, &token)?;
        finish(&a, l, Err(anyhow!("{}", b.message.chars().filter(|c| !c.is_control()).take(200).collect::<String>())))?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}
