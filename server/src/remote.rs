//! Workers on other computers that take a plugin's heavy jobs, such as a machine with a graphics card that is only
//! sometimes on. A worker has a key of its own, good for one plugin's jobs and nothing else. It takes a job with a
//! lease, gets the job's photo and nothing more of the library, says how far it is, and hands back what it made. The
//! server checks that as it checks what a plugin made here. A lease that runs out gives the job back.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::db::now;
use crate::plugins::{self, RULES, Ready};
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
    OpenApiRouter::new().routes(routes!(add_worker)).routes(routes!(remove_worker))
        .routes(routes!(claim)).routes(routes!(photo)).routes(routes!(progress)).routes(routes!(clip)).routes(routes!(end))
}

// The administrator's side ---------------------------------------------------------------------

/// A computer that may take a plugin's jobs.
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct Worker {
    pub id: i64,
    #[schema(example = "Graphics card box")] pub name: String,
    pub created_at: i64,
    /// When it last asked for work or said how far it is
    pub seen_at: Option<i64>,
    /// The job it holds, if any
    pub job: Option<i64>,
}
pub fn workers(a: &App, plugin: &str) -> Result<Vec<Worker>> {
    a.db.read(|c| Ok(c.prepare_cached("SELECT w.id,w.name,w.created_at,w.seen_at,l.job_id FROM plugin_workers w LEFT JOIN job_leases l ON l.worker_id=w.id WHERE w.plugin=?1 ORDER BY w.id")?
        .query_map([plugin], |r| Ok(Worker { id: r.get(0)?, name: r.get(1)?, created_at: r.get(2)?, seen_at: r.get(3)?, job: r.get(4)? }))?.collect::<rusqlite::Result<_>>()?))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct NewWorker { #[schema(example = "Graphics card box")] name: String }
/// A new worker's key, shown this once.
#[derive(Serialize, ToSchema)]
struct WorkerKey { id: i64, name: String, /** Give it to the worker. It is shown only now */ key: String }
/// Let a computer take this plugin's jobs. Its key is good for this plugin's jobs and nothing else
#[utoipa::path(post, path = "/plugins/{id}/workers", tag = "Plugins", params(("id" = String, Path)), request_body = NewWorker, responses((status = 200, body = WorkerKey)))]
async fn add_worker(State(a): S, who: Who, Path(id): Path<String>, Json(b): Json<NewWorker>) -> R<Json<WorkerKey>> {
    who.must_administer()?;
    let name = crate::api::named(&b.name)?;
    blocking(move || {
        if !plugins::sync(&a)?.iter().any(|f| f.0 == id) { return Err(Problem::not_found().into()) }
        let key = format!("alcova-worker-{}", crate::auth::secret());
        let wid = a.db.write(|c| { c.execute("INSERT INTO plugin_workers(plugin,name,hash,created_at) VALUES(?1,?2,?3,?4)", params![id, name, hex(&key), now()])?; Ok(c.last_insert_rowid()) })?;
        Ok(Json(WorkerKey { id: wid, name, key }))
    }).await
}
/// Stop a computer from taking this plugin's jobs. A job it holds goes back to the queue
#[utoipa::path(delete, path = "/plugins/{id}/workers/{worker}", tag = "Plugins", params(("id" = String, Path), ("worker" = i64, Path)), responses((status = 204, description = "Removed")))]
async fn remove_worker(State(a): S, who: Who, Path((id, worker)): Path<(String, i64)>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || {
        a.db.write(|c| {
            let held: Option<i64> = c.query_row("SELECT l.job_id FROM job_leases l JOIN plugin_workers w ON w.id=l.worker_id WHERE w.id=?1 AND w.plugin=?2", params![worker, id], |r| r.get(0)).optional()?;
            if let Some(j) = held { c.execute("UPDATE jobs SET state='waiting' WHERE id=?1", [j])?; }
            if c.execute("DELETE FROM plugin_workers WHERE id=?1 AND plugin=?2", params![worker, id])? == 0 { return Err(Problem::not_found().into()) }
            Ok(held)
        }).map(|held| { if let Some(j) = held { a.work.now.lock().unwrap().remove(&j); } a.work.changed(); StatusCode::NO_CONTENT })
    }).await
}

// The worker's side ----------------------------------------------------------------------------

fn hex(key: &str) -> String { crate::auth::hash(key).iter().map(|b| format!("{b:02x}")).collect() }

/// The worker a request comes from, by its key: `Authorization: Worker <key>`. Its id, name and plugin.
fn worker(a: &App, h: &HeaderMap) -> Result<(i64, String, String)> {
    let key = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Worker "));
    let stranger = || Problem::new(StatusCode::UNAUTHORIZED, "sign_in", "This needs a worker's key");
    let Some(key) = key else { return Err(stranger().into()) };
    let found: Option<(i64, String, String, Option<i64>)> = a.db.read(|c| Ok(c.prepare_cached("SELECT id,name,plugin,seen_at FROM plugin_workers WHERE hash=?1")?
        .query_row([hex(key)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?))?;
    let Some((id, name, plugin, seen)) = found else { return Err(stranger().into()) };
    if seen.is_none_or(|s| now() - s >= 10) { a.db.write(|c| Ok(c.execute("UPDATE plugin_workers SET seen_at=?2 WHERE id=?1", params![id, now()])?))?; }
    Ok((id, name, plugin))
}

struct Lease { job: work::Taken, plugin: String, photo: String, base: String, done: f64, since: i64 }
/// The lease behind a token, if this worker still holds it. Anything else is gone: lapsed, given to someone else,
/// finished, or never this worker's.
fn lease(a: &App, worker: i64, token: &str) -> Result<Lease> {
    let found = a.db.read(|c| Ok(c.prepare_cached("SELECT j.id,j.item,j.options,j.attempts,w.plugin,l.photo,l.base,l.done,l.since FROM job_leases l JOIN jobs j ON j.id=l.job_id JOIN plugin_workers w ON w.id=l.worker_id WHERE l.token=?1 AND l.worker_id=?2")?
        .query_row(params![token, worker], |r| Ok(Lease { job: work::Taken { id: r.get(0)?, item: r.get(1)?, options: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(), attempts: r.get(3)? }, plugin: r.get(4)?, photo: r.get(5)?, base: r.get(6)?, done: r.get(7)?, since: r.get(8)? })).optional()?))?;
    found.ok_or_else(|| Problem::new(StatusCode::GONE, "gone", "This job isn't yours any more. Drop it").into())
}
/// Ends a job a worker held, as a job that ran here ends.
fn finish(a: &App, l: Lease, done: Result<()>) -> Result<()> {
    a.db.write(|c| Ok(c.execute("DELETE FROM job_leases WHERE job_id=?1", [l.job.id])?))?;
    work::close_taken(a, l.job, (now() - l.since) as f64, done)
}

/// Gives back the jobs of workers that stopped answering: they wait again, and fail after a few tries.
pub fn lapsed(a: &App) -> Result<()> {
    let gone: Vec<i64> = a.db.write(|c| {
        let gone: Vec<i64> = c.prepare("SELECT job_id FROM job_leases WHERE until<?1")?.query_map([now()], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for j in &gone {
            c.execute("DELETE FROM job_leases WHERE job_id=?1", [j])?;
            c.execute(&format!("UPDATE OR IGNORE jobs SET state=CASE WHEN attempts>={} THEN 'failed' ELSE 'waiting' END,error='Its worker stopped answering' WHERE id=?1", work::TRIES), [j])?;
        }
        Ok(gone)
    })?;
    if !gone.is_empty() {
        tracing::warn!("{} jobs went back to the queue: their workers stopped answering", gone.len());
        let mut n = a.work.now.lock().unwrap();
        for j in gone { n.remove(&j); }
        drop(n);
        a.work.changed();
    }
    Ok(())
}

/// A job for a worker: what it is about and how to make it. The photo is fetched separately.
#[derive(Serialize, ToSchema)]
struct WorkJob {
    /// The token for this job. Every other request about it names it
    lease: String,
    /// Until when the lease holds, unless the worker says how far it is
    until: i64,
    /// As a plugin here gets it, without the paths: the kind and the photo's hash
    #[schema(value_type = Object, example = json!({"kind": "portrait-clip", "photo_hash": "9e107d9d372bb6826bd81d3542a419d6"}))] input: Value,
    #[schema(value_type = Object)] settings: Value,
    /// Where to fetch the photo
    #[schema(example = "/api/v1/work/Zk3…/photo")] photo: String,
}
/// Take the next job of this worker's plugin. Nothing waiting: 204
#[utoipa::path(post, path = "/work/claim", tag = "Workers", security(("worker" = [])), responses((status = 200, body = WorkJob), (status = 204, description = "Nothing to do now")))]
async fn claim(State(a): S, h: HeaderMap) -> R<Response> {
    blocking(move || {
        let (wid, name, plugin) = worker(&a, &h)?;
        lapsed(&a)?;
        // One job at a time: a worker that asks again has given up on what it held.
        let held: Option<String> = a.db.read(|c| Ok(c.query_row("SELECT token FROM job_leases WHERE worker_id=?1", [wid], |r| r.get(0)).optional()?))?;
        if let Some(t) = held { let l = lease(&a, wid, &t)?; finish(&a, l, Err(anyhow!("Its worker gave it up")))?; }
        for _ in 0..50 {
            if a.work.settings().paused { break }
            let token = crate::auth::secret();
            let taken = a.db.write(|c| {
                let next: Option<(i64, i64, String, i64)> = c.prepare_cached("UPDATE jobs SET state='running',attempts=attempts+1 WHERE id=(SELECT j.id FROM jobs j JOIN plugins p ON p.id=json_extract(j.options,'$.plugin') WHERE j.state='waiting' AND j.kind='plugin' AND p.id=?1 AND p.state='on' AND p.place<>'here' AND j.run_after<=?2 ORDER BY j.priority DESC,j.id LIMIT 1) RETURNING id,item,options,attempts")?
                    .query_row(params![plugin, now()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
                Ok(next)
            })?;
            let Some((id, item, options, attempts)) = taken else { break };
            let options: Value = serde_json::from_str(&options).unwrap_or_default();
            let t = work::Taken { id, item, options: options.clone(), attempts };
            let r = match plugins::ready(&a, item, &options) {
                Ok(Some(r)) => r,
                // Nothing to make, such as a clip that is current already: done, and on to the next.
                Ok(None) => { work::close_taken(&a, t, 0.0, Ok(()))?; continue }
                Err(e) => { work::close_taken(&a, t, 0.0, Err(e))?; continue }
            };
            let Ready { photo, base, settings, .. } = r;
            let until = now() + LEASE;
            a.db.write(|c| Ok(c.execute("INSERT INTO job_leases(job_id,worker_id,token,until,since,photo,base) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![id, wid, token, until, now(), photo, base])?))?;
            a.work.now.lock().unwrap().insert(id, work::Now { kind: "plugin", only: None, item, since: now(), done: None, files: None, pictures: None, parts: vec![], note: Some(format!("On {name}")), glimpse: None });
            let _ = a.work.events.send(work::Event::Work);
            let job = WorkJob { photo: format!("/api/v1/work/{token}/photo"), lease: token, until, input: json!({"kind": plugins::PORTRAIT, "photo_hash": photo}), settings };
            return Ok(axum::Json(job).into_response());
        }
        Ok(StatusCode::NO_CONTENT.into_response())
    }).await
}

/// The photo of the job this lease is for, and nothing else
#[utoipa::path(get, path = "/work/{lease}/photo", tag = "Workers", security(("worker" = [])), params(("lease" = String, Path)), responses((status = 200, content_type = "application/octet-stream", body = Vec<u8>), (status = 410, description = "The lease is gone")))]
async fn photo(State(a): S, h: HeaderMap, Path(token): Path<String>) -> R<Response> {
    blocking(move || {
        let (wid, _, _) = worker(&a, &h)?;
        let l = lease(&a, wid, &token)?;
        let bytes = std::fs::read(crate::stash::picture(&a.data.join("pictures"), &l.photo))?;
        Ok(([(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "private, no-store")], bytes).into_response())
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
struct Heard { /** Stop and drop the job: the plugin was turned off, or is to run here only */ cancel: bool, until: i64 }
/// Say how far the job is. This keeps the lease
#[utoipa::path(post, path = "/work/{lease}/progress", tag = "Workers", security(("worker" = [])), params(("lease" = String, Path)), request_body = WorkProgress, responses((status = 200, body = Heard), (status = 410, description = "The lease is gone")))]
async fn progress(State(a): S, h: HeaderMap, Path(token): Path<String>, Json(b): Json<WorkProgress>) -> R<Json<Heard>> {
    blocking(move || {
        let (wid, _, _) = worker(&a, &h)?;
        let l = lease(&a, wid, &token)?;
        if !(0.0..=1.0).contains(&b.done) || b.done < l.done {
            let why = format!("It broke the rules: progress {} after {}", b.done, l.done);
            finish(&a, l, Err(anyhow!("{why}")))?;
            return Err(Problem::field("done", why).into());
        }
        let wanted: bool = a.db.read(|c| Ok(c.query_row("SELECT state='on' AND place<>'here' FROM plugins WHERE id=?1", [&l.plugin], |r| r.get(0)).optional()?.unwrap_or(false)))?;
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

/// Hand over the clip it made. It is checked as a clip made here is, and the job ends either way
#[utoipa::path(put, path = "/work/{lease}/clip", tag = "Workers", security(("worker" = [])), params(("lease" = String, Path)), request_body(content = Vec<u8>, content_type = "video/*"), responses((status = 204, description = "Kept"), (status = 413, description = "Too large: the job failed"), (status = 422, description = "Refused: the job failed"), (status = 410, description = "The lease is gone")))]
async fn clip(State(a): S, h: HeaderMap, Path(token): Path<String>, body: Bytes) -> R<StatusCode> {
    blocking(move || {
        let (wid, _, _) = worker(&a, &h)?;
        let l = lease(&a, wid, &token)?;
        if body.len() as u64 > RULES.most_bytes {
            let why = format!("Its clip is {} KB, more than {} KB", body.len() / 1024, RULES.most_bytes / 1024);
            finish(&a, l, Err(anyhow!("{why}")))?;
            return Err(Problem::new(StatusCode::PAYLOAD_TOO_LARGE, "too_large", why).into());
        }
        let out = plugins::folder(&a, &l.plugin).join("work").join(format!("remote-{}", l.job.id));
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out)?;
        std::fs::write(out.join("clip"), &body)?;
        let size: (i64, i64) = a.db.read(|c| Ok(c.query_row("SELECT width,height FROM pictures WHERE hash=?1", [&l.photo], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unwrap_or((0, 0))))?;
        let kept = plugins::keep(&a, &l.plugin, l.job.item, &l.photo, size, &l.base, &out, crate::worker::Status::Done(json!({"media": {"file": "clip"}})));
        let _ = std::fs::remove_dir_all(&out);
        let why = kept.as_ref().err().map(|e| format!("{e:#}"));
        finish(&a, l, kept)?;
        match why { None => Ok(StatusCode::NO_CONTENT), Some(w) => Err(Problem::new(StatusCode::UNPROCESSABLE_ENTITY, "refused", w).into()) }
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct WorkEnd {
    /// Why it couldn't make anything. Left out: there is nothing to make for this one, such as no face, and the photo stays
    #[serde(default)] error: Option<String>,
}
/// End the job without a clip: nothing to make, or it failed
#[utoipa::path(post, path = "/work/{lease}/end", tag = "Workers", security(("worker" = [])), params(("lease" = String, Path)), request_body = WorkEnd, responses((status = 204, description = "Ended"), (status = 410, description = "The lease is gone")))]
async fn end(State(a): S, h: HeaderMap, Path(token): Path<String>, Json(b): Json<WorkEnd>) -> R<StatusCode> {
    blocking(move || {
        let (wid, _, _) = worker(&a, &h)?;
        let l = lease(&a, wid, &token)?;
        let done = match b.error {
            Some(e) => Err(anyhow!("{}", e.chars().filter(|c| !c.is_control()).take(200).collect::<String>())),
            None => plugins::keep(&a, &l.plugin, l.job.item, &l.photo, (0, 0), &l.base, std::path::Path::new(""), crate::worker::Status::Done(json!({"media": null}))),
        };
        finish(&a, l, done)?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}
