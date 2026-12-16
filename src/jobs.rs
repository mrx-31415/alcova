//! The durable job queue. Jobs are rows, so they survive restarts. Core work runs in this process;
//! plugins and remote machines claim theirs over HTTP with a lease they keep alive by heartbeat.
//!
//! Each job names the resource it mostly uses (its lane). A lane has a limited number of slots, but
//! an owner with nothing running there may always start one job. That is the rule that stops one
//! plugin's long task from blocking scans or other plugins. `gpu` is strict, since VRAM can't be
//! overcommitted.
use crate::db::{Db, now};
use anyhow::{Result, anyhow, ensure};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, broadcast};

pub const VISIBLE: i64 = 80;
pub const NORMAL: i64 = 50;
pub const BACKFILL: i64 = 10;
const MAX_ATTEMPTS: i64 = 5;
/// `video` is for work that uses every core by itself, so running two at once gains nothing.
pub const LANES: [&str; 6] = ["scan", "disk", "cpu", "gpu", "net", "video"];

#[derive(Deserialize, Clone)]
pub struct NewJob {
    pub kind: String,
    #[serde(default = "core")]
    pub owner: String,
    pub lane: String,
    #[serde(default = "normal")]
    pub priority: i64,
    /// Enqueuing the same owner+kind+dedupe again while one is active only raises its priority.
    pub dedupe: Option<String>,
    #[serde(default)]
    pub payload: Value,
    #[serde(default)]
    pub delay_s: i64,
}
fn core() -> String { "core".into() }
fn normal() -> i64 { NORMAL }

impl NewJob {
    pub fn core(kind: &str, lane: &str, priority: i64, dedupe: String, payload: Value) -> Self {
        Self { kind: kind.into(), owner: core(), lane: lane.into(), priority, dedupe: Some(dedupe), payload, delay_s: 0 }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Job {
    pub id: i64,
    pub kind: String,
    pub owner: String,
    pub lane: String,
    pub priority: i64,
    pub state: String,
    pub payload: Value,
    pub checkpoint: Value,
    pub progress: Option<f64>,
    pub message: Option<String>,
    pub error: Option<String>,
    pub attempts: i64,
    pub worker: Option<String>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
}
const COLS: &str = "id,kind,owner,lane,priority,state,payload,checkpoint,progress,message,error,attempts,worker,created_at,started_at,finished_at";
fn row(r: &Row) -> rusqlite::Result<Job> {
    let json = |s: Option<String>| s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    Ok(Job {
        id: r.get(0)?, kind: r.get(1)?, owner: r.get(2)?, lane: r.get(3)?, priority: r.get(4)?, state: r.get(5)?,
        payload: json(r.get(6)?), checkpoint: json(r.get(7)?), progress: r.get(8)?, message: r.get(9)?, error: r.get(10)?,
        attempts: r.get(11)?, worker: r.get(12)?, created_at: r.get(13)?, started_at: r.get(14)?, finished_at: r.get(15)?,
    })
}

/// What a core handler gets: progress, checkpoints and cancellation.
pub struct Ctx {
    pub job: Job,
    queue: Arc<Queue>,
    last: Mutex<Instant>,
}
/// One timed piece of work, for measuring the pipeline.
#[derive(Serialize, Clone)]
pub struct Step { pub what: String, pub id: i64, pub start: f64, pub secs: f64, pub ok: bool }
impl Ctx {
    /// Records that something was ready, counted from `began`.
    pub fn mark(&self, what: &str, id: i64, began: Instant) { self.queue.record(what, id, began, true); }
    /// Runs a part of the job, timing it if tracing is on.
    pub fn step<T>(&self, what: &str, id: i64, f: impl FnOnce() -> Result<T>) -> Result<T> {
        let t = Instant::now();
        let r = f();
        self.queue.record(what, id, t, r.is_ok());
        r
    }
    /// Cheap to call often: it writes at most twice a second.
    pub fn progress(&self, fraction: Option<f64>, message: &str) -> Result<()> {
        let mut last = self.last.lock().unwrap();
        if last.elapsed() > Duration::from_millis(500) {
            *last = Instant::now();
            ensure!(!self.queue.heartbeat(self.job.id, None, 0, fraction, Some(message), None)?, "cancelled");
        }
        Ok(())
    }
}
pub type Handler = Arc<dyn Fn(&Ctx) -> Result<String> + Send + Sync>;
struct Registered { handler: Handler, bulk: bool }

pub struct Queue {
    pub db: Arc<Db>,
    limits: HashMap<&'static str, i64>,
    handlers: Mutex<HashMap<String, Registered>>,
    wake: Notify,
    pub events: broadcast::Sender<Value>,
    last_playback: AtomicI64,
    /// Set to collect timings.
    pub trace: Mutex<Option<(Instant, Vec<Step>)>>,
}

impl Queue {
    pub fn new(db: Arc<Db>, cpu: i64) -> Result<Arc<Self>> {
        // Core jobs that were running when the process died are ours to restart. Leased jobs may
        // still be alive on their worker, so those wait for their lease to run out.
        db.write(|c| {
            c.execute("UPDATE jobs SET state='failed',error='crashed the server repeatedly',finished_at=?1 WHERE state='running' AND lease_until IS NULL AND attempts>=?2", [now(), MAX_ATTEMPTS])?;
            c.execute("UPDATE jobs SET state='queued',message='restarted' WHERE state='running' AND lease_until IS NULL", [])?;
            Ok(())
        })?;
        Ok(Arc::new(Self {
            db,
            limits: HashMap::from([("scan", 1), ("disk", 2), ("cpu", cpu), ("gpu", 1), ("net", 4), ("video", 1)]),
            handlers: Default::default(),
            wake: Notify::new(),
            events: broadcast::channel(256).0,
            last_playback: AtomicI64::new(0),
            trace: Mutex::new(None),
        }))
    }

    /// `bulk` kinds are many tiny items: finished ones are counted rather than kept.
    pub fn register(&self, kind: &str, bulk: bool, f: impl Fn(&Ctx) -> Result<String> + Send + Sync + 'static) {
        self.handlers.lock().unwrap().insert(kind.into(), Registered { handler: Arc::new(f), bulk });
    }

    /// While something is playing, background work drops to one job per lane.
    pub fn playback_active(&self) { self.last_playback.store(now(), Ordering::Relaxed); }
    pub fn playing(&self) -> bool { now() - self.last_playback.load(Ordering::Relaxed) < 15 }
    fn record(&self, what: &str, id: i64, began: Instant, ok: bool) {
        if let Some((zero, steps)) = self.trace.lock().unwrap().as_mut() {
            steps.push(Step { what: what.into(), id, start: began.saturating_duration_since(*zero).as_secs_f64(), secs: began.elapsed().as_secs_f64(), ok });
        }
    }
    fn limit(&self, lane: &str) -> i64 {
        if self.playing() { 1 } else { self.limits.get(lane).copied().unwrap_or(1) }
    }

    pub fn enqueue(&self, job: &NewJob) -> Result<i64> {
        let id = self.db.write(|c| insert(c, job))?;
        self.changed();
        Ok(id)
    }
    pub fn enqueue_many(&self, jobs: &[NewJob]) -> Result<()> {
        self.db.write(|c| jobs.iter().try_for_each(|j| insert(c, j).map(drop)))?;
        self.changed();
        Ok(())
    }
    pub fn changed(&self) {
        self.wake.notify_one();
        let _ = self.events.send(json!({"type": "jobs"}));
    }

    /// Takes the best runnable job. `lease` is seconds for external workers, None for this process.
    pub fn claim(&self, owner: &str, kinds: Option<&[String]>, lanes: &[&str], lease: Option<(i64, &str)>) -> Result<Option<Job>> {
        let kinds_json = kinds.map(|k| serde_json::to_string(k).unwrap());
        // Look with a reader first: the common answer is "nothing to do", and that shouldn't queue
        // behind writers.
        let any = self.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM jobs WHERE state='queued' AND owner=?1 AND run_after<=?2 LIMIT 1")?.exists(params![owner, now()])?))?;
        if !any { return Ok(None); }
        self.db.write(|c| {
            for lane in lanes {
                let (all, mine): (i64, i64) = c.prepare_cached("SELECT count(*), coalesce(sum(owner=?2),0) FROM jobs WHERE state='running' AND lane=?1")?
                    .query_row([lane, owner], |r| Ok((r.get(0)?, r.get(1)?)))?;
                let reserved = mine == 0 && *lane != "gpu";
                let limit = self.limit(lane);
                if all >= limit && !reserved { continue; }
                // Backfill may only fill half a lane, so there is room when something better arrives.
                let above = if all >= (limit + 1) / 2 && !reserved { BACKFILL } else { i64::MIN };
                let id: Option<i64> = c.prepare_cached(
                    "SELECT id FROM jobs WHERE state='queued' AND lane=?1 AND owner=?2 AND run_after<=?3
                       AND (?4 IS NULL OR kind IN (SELECT value FROM json_each(?4)))
                       AND kind NOT IN (SELECT kind FROM paused_kinds) AND priority>?5
                     ORDER BY priority DESC, id LIMIT 1")?
                    .query_row(params![lane, owner, now(), kinds_json, above], |r| r.get(0)).optional()?;
                if let Some(id) = id {
                    return Ok(Some(c.prepare_cached(&format!(
                        "UPDATE jobs SET state='running',started_at=?2,attempts=attempts+1,lease_until=?3,worker=?4,error=NULL WHERE id=?1 RETURNING {COLS}"))?
                        .query_row(params![id, now(), lease.map(|l| now() + l.0), lease.map(|l| l.1)], row)?));
                }
            }
            Ok(None)
        })
    }

    /// Returns true if the job should stop. For leased jobs, `worker` must still hold the lease.
    pub fn heartbeat(&self, id: i64, worker: Option<&str>, lease_s: i64, progress: Option<f64>, message: Option<&str>, checkpoint: Option<&Value>) -> Result<bool> {
        let cancel = self.db.write(|c| {
            Ok(c.prepare_cached("UPDATE jobs SET progress=coalesce(?3,progress),message=coalesce(?4,message),checkpoint=coalesce(?5,checkpoint),
                    lease_until=CASE WHEN lease_until IS NULL THEN NULL ELSE ?6 END
                  WHERE id=?1 AND state='running' AND worker IS ?2 RETURNING cancel")?
                .query_row(params![id, worker, progress, message, checkpoint.map(|v| v.to_string()), now() + lease_s], |r| r.get::<_, bool>(0)).optional()?)
        })?;
        let _ = self.events.send(json!({"type": "jobs"}));
        Ok(cancel.unwrap_or(true))
    }

    fn bulk_kinds(&self) -> Vec<String> { self.handlers.lock().unwrap().iter().filter(|(_, r)| r.bulk).map(|(k, _)| k.clone()).collect() }

    pub fn finish(&self, id: i64, worker: Option<&str>, result: std::result::Result<String, String>) -> Result<()> {
        let bulk = self.bulk_kinds();
        self.db.write(|c| {
            let (kind, cancel, attempts): (String, bool, i64) = c
                .query_row("SELECT kind,cancel,attempts FROM jobs WHERE id=?1 AND state='running' AND worker IS ?2", params![id, worker], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()?.ok_or_else(|| anyhow!("job {id} is not running on this worker (its lease may have expired)"))?;
            match &result {
                Ok(_) if bulk.contains(&kind) => {
                    c.prepare_cached("DELETE FROM jobs WHERE id=?1")?.execute([id])?;
                    c.prepare_cached("INSERT INTO job_counts VALUES(?1,1) ON CONFLICT DO UPDATE SET done=done+1")?.execute([&kind])?;
                }
                Ok(m) => { c.execute("UPDATE jobs SET state='done',progress=1,message=?2,finished_at=?3,lease_until=NULL WHERE id=?1", params![id, m, now()])?; }
                Err(_) if cancel => { c.execute("UPDATE jobs SET state='cancelled',finished_at=?2,lease_until=NULL WHERE id=?1", [id, now()])?; }
                // Bulk items get a retry, since network storage has bad moments.
                Err(e) if bulk.contains(&kind) && attempts < 3 => {
                    c.execute("UPDATE jobs SET state='queued',error=?2,run_after=?3 WHERE id=?1", params![id, e, now() + 30 * attempts])?;
                }
                Err(e) => { c.execute("UPDATE jobs SET state='failed',error=?2,finished_at=?3,lease_until=NULL WHERE id=?1", params![id, e, now()])?; }
            }
            Ok(())
        })?;
        self.changed();
        Ok(())
    }

    pub fn cancel(&self, id: i64) -> Result<()> {
        self.db.write(|c| {
            c.execute("UPDATE jobs SET cancel=1 WHERE id=?1 AND state='running'", [id])?;
            c.execute("UPDATE jobs SET state='cancelled',finished_at=?2 WHERE id=?1 AND state='queued'", [id, now()])?;
            Ok(())
        })?;
        self.changed();
        Ok(())
    }
    pub fn retry(&self, id: i64) -> Result<()> {
        self.db.write(|c| {
            let n = c.execute("UPDATE OR IGNORE jobs SET state='queued',attempts=0,cancel=0,error=NULL,run_after=0,finished_at=NULL,worker=NULL WHERE id=?1 AND state IN ('failed','cancelled')", [id])?;
            ensure!(n == 1, "only failed or cancelled jobs can be retried, and only if the same work isn't queued already");
            Ok(())
        })?;
        self.changed();
        Ok(())
    }
    /// Retries every failed job of one kind.
    pub fn retry_kind(&self, kind: &str) -> Result<()> {
        self.db.write(|c| Ok(c.execute("UPDATE OR IGNORE jobs SET state='queued',attempts=0,cancel=0,error=NULL,run_after=0,finished_at=NULL,worker=NULL WHERE kind=?1 AND state='failed'", [kind])?))?;
        self.changed();
        Ok(())
    }
    pub fn pause(&self, kind: &str, paused: bool) -> Result<()> {
        self.db.write(|c| {
            c.execute(if paused { "INSERT OR IGNORE INTO paused_kinds VALUES(?1)" } else { "DELETE FROM paused_kinds WHERE kind=?1" }, [kind])?;
            Ok(())
        })?;
        self.changed();
        Ok(())
    }
    /// Requeues leased jobs whose worker went quiet, and trims old history.
    pub fn sweep(&self) -> Result<()> {
        let n = self.db.write(|c| {
            c.execute("DELETE FROM jobs WHERE state IN ('done','cancelled') AND finished_at<?1", [now() - 7 * 86400])?;
            c.execute("UPDATE jobs SET state='cancelled',finished_at=?1,lease_until=NULL WHERE state='running' AND lease_until<?1 AND cancel=1", [now()])?;
            c.execute("UPDATE jobs SET state='failed',error='its worker kept disappearing',finished_at=?1,lease_until=NULL WHERE state='running' AND lease_until<?1 AND attempts>=?2", [now(), MAX_ATTEMPTS])?;
            Ok(c.execute("UPDATE jobs SET state='queued',worker=NULL,lease_until=NULL,message='worker went quiet; waiting for another' WHERE state='running' AND lease_until<?1", [now()])?)
        })?;
        if n > 0 { self.changed(); }
        Ok(())
    }

    pub fn overview(&self) -> Result<Value> {
        let bulk = serde_json::to_string(&self.bulk_kinds())?; // kind names we registered: safe in SQL
        self.db.read(|c| {
            let list = |sql: &str| -> Result<Vec<Job>> { Ok(c.prepare_cached(&format!("SELECT {COLS} FROM jobs {sql}"))?.query_map([], row)?.collect::<rusqlite::Result<_>>()?) };
            let queued: Vec<Value> = c.prepare_cached(
                "SELECT kind,owner,lane,count(*),kind IN (SELECT kind FROM paused_kinds) FROM jobs WHERE state='queued' GROUP BY 1,2,3 ORDER BY max(priority) DESC")?
                .query_map([], |r| Ok(json!({"kind": r.get::<_,String>(0)?, "owner": r.get::<_,String>(1)?, "lane": r.get::<_,String>(2)?, "count": r.get::<_,i64>(3)?, "paused": r.get::<_,bool>(4)?})))?
                .collect::<rusqlite::Result<_>>()?;
            // Failed bulk items are grouped, so they don't push everything else out of the history.
            let failed: Vec<Value> = c.prepare_cached("SELECT kind,count(*),max(error) FROM jobs WHERE state='failed' AND owner='core' AND kind IN (SELECT value FROM json_each(?1)) GROUP BY 1")?
                .query_map([&bulk], |r| Ok(json!({"kind": r.get::<_,String>(0)?, "count": r.get::<_,i64>(1)?, "error": r.get::<_,Option<String>>(2)?})))?.collect::<rusqlite::Result<_>>()?;
            let counts: Vec<Value> = c.prepare_cached("SELECT kind,done FROM job_counts")?
                .query_map([], |r| Ok(json!({"kind": r.get::<_,String>(0)?, "done": r.get::<_,i64>(1)?})))?.collect::<rusqlite::Result<_>>()?;
            Ok(json!({
                "running": list("WHERE state='running' ORDER BY started_at,id")?,
                "queued": queued, "bulk_done": counts, "bulk_failed": failed,
                "recent": list(&format!("WHERE state IN ('done','failed','cancelled') AND NOT (owner='core' AND kind IN (SELECT value FROM json_each('{bulk}'))) ORDER BY finished_at DESC,id DESC LIMIT 30"))?,
            }))
        })
    }

    /// Runs core jobs forever.
    pub async fn run(self: Arc<Self>) {
        let mut swept = Instant::now();
        loop {
            let q = self.clone();
            let claimed = tokio::task::spawn_blocking(move || {
                let kinds: Vec<String> = q.handlers.lock().unwrap().keys().cloned().collect();
                q.claim("core", Some(&kinds), &LANES, None)
            }).await;
            match claimed {
                Ok(Ok(Some(job))) => { self.clone().spawn(job); continue; }
                Ok(Ok(None)) => {}
                other => { tracing::error!("claiming a job: {other:?}"); }
            }
            if swept.elapsed() > Duration::from_secs(5) {
                swept = Instant::now();
                let q = self.clone();
                if let Ok(Err(e)) = tokio::task::spawn_blocking(move || q.sweep()).await { tracing::error!("sweeping jobs: {e:#}"); }
            }
            tokio::select! { _ = self.wake.notified() => {}, _ = tokio::time::sleep(Duration::from_secs(1)) => {} }
        }
    }
    fn spawn(self: Arc<Self>, job: Job) {
        tokio::task::spawn_blocking(move || {
            let handler = self.handlers.lock().unwrap()[&job.kind].handler.clone();
            let id = job.id;
            let (kind, about, began) = (job.kind.clone(), job.payload["scene"].as_i64().or(job.payload["file"].as_i64()).unwrap_or(0), Instant::now());
            let ctx = Ctx { job, queue: self.clone(), last: Mutex::new(Instant::now()) };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler(&ctx)))
                .unwrap_or_else(|_| Err(anyhow!("the job panicked; see the server log")));
            self.record(&format!("job {kind}"), about, began, result.is_ok());
            if let Err(e) = &result { tracing::warn!("job {id} ({}): {e:#}", ctx.job.kind); }
            if let Err(e) = self.finish(id, None, result.map_err(|e| format!("{e:#}"))) { tracing::error!("finishing job {id}: {e:#}"); }
        });
    }
}

pub fn insert(c: &Connection, j: &NewJob) -> Result<i64> {
    ensure!(LANES.contains(&j.lane.as_str()), "unknown lane {:?}; use one of {LANES:?}", j.lane);
    Ok(c.prepare_cached(
        "INSERT INTO jobs(kind,owner,lane,priority,state,dedupe,payload,run_after,created_at) VALUES(?1,?2,?3,?4,'queued',?5,?6,?7,?8)
         ON CONFLICT(owner,kind,dedupe) WHERE dedupe IS NOT NULL AND state IN ('queued','running')
         DO UPDATE SET priority=max(priority,excluded.priority), run_after=min(run_after,excluded.run_after) RETURNING id")?
        .query_row(params![j.kind, j.owner, j.lane, j.priority, j.dedupe, j.payload.to_string(), if j.delay_s > 0 { now() + j.delay_s } else { 0 }, now()], |r| r.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn queue() -> (tempfile::TempDir, Arc<Queue>) {
        let t = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(&t.path().join("t.db")).unwrap());
        (t, Queue::new(db, 3).unwrap())
    }
    fn job(owner: &str, kind: &str, lane: &str, priority: i64, dedupe: Option<&str>) -> NewJob {
        NewJob { kind: kind.into(), owner: owner.into(), lane: lane.into(), priority, dedupe: dedupe.map(Into::into), payload: json!({}), delay_s: 0 }
    }

    #[test]
    fn a_plugin_filling_a_lane_does_not_block_anyone_else() {
        let (_t, q) = queue();
        for _ in 0..10 { q.enqueue(&job("greedy", "long", "cpu", 99, None)).unwrap(); }
        q.enqueue(&job("other", "x", "cpu", 1, None)).unwrap();
        q.enqueue(&job("core", "thumb", "cpu", 1, None)).unwrap();
        let mut greedy = 0;
        while q.claim("greedy", None, &LANES, Some((60, "w"))).unwrap().is_some() { greedy += 1; }
        assert_eq!(greedy, 3);
        assert!(q.claim("other", None, &LANES, Some((60, "w2"))).unwrap().is_some());
        assert!(q.claim("core", None, &LANES, None).unwrap().is_some());
    }

    #[test]
    fn backfill_leaves_room_for_better_work() {
        let (_t, q) = queue();
        for _ in 0..5 { q.enqueue(&job("core", "thumb", "cpu", BACKFILL, None)).unwrap(); }
        let mut n = 0;
        while q.claim("core", None, &LANES, None).unwrap().is_some() { n += 1; }
        assert_eq!(n, 2);
        q.enqueue(&job("core", "thumb", "cpu", VISIBLE, None)).unwrap();
        assert!(q.claim("core", None, &LANES, None).unwrap().is_some());
    }

    #[test]
    fn gpu_is_never_overcommitted() {
        let (_t, q) = queue();
        q.enqueue(&job("a", "m", "gpu", 1, None)).unwrap();
        q.enqueue(&job("b", "m", "gpu", 1, None)).unwrap();
        assert!(q.claim("a", None, &LANES, Some((60, "w"))).unwrap().is_some());
        assert!(q.claim("b", None, &LANES, Some((60, "w"))).unwrap().is_none());
    }

    #[test]
    fn asking_again_raises_priority_instead_of_duplicating() {
        let (_t, q) = queue();
        let a = q.enqueue(&job("core", "t", "cpu", BACKFILL, Some("1"))).unwrap();
        let b = q.enqueue(&job("core", "t", "cpu", BACKFILL, Some("2"))).unwrap();
        assert_eq!(q.enqueue(&job("core", "t", "cpu", VISIBLE, Some("2"))).unwrap(), b);
        assert_eq!(q.claim("core", None, &LANES, None).unwrap().unwrap().id, b);
        assert_eq!(q.claim("core", None, &LANES, None).unwrap().unwrap().id, a);
    }

    #[test]
    fn a_dead_worker_loses_its_job_but_not_its_checkpoint() {
        let (_t, q) = queue();
        let id = q.enqueue(&job("p", "k", "net", 1, None)).unwrap();
        q.claim("p", None, &LANES, Some((60, "w1"))).unwrap().unwrap();
        assert!(!q.heartbeat(id, Some("w1"), -1, Some(0.4), None, Some(&json!({"at": 40}))).unwrap());
        q.sweep().unwrap();
        let again = q.claim("p", None, &LANES, Some((60, "w2"))).unwrap().unwrap();
        assert_eq!((again.id, again.checkpoint), (id, json!({"at": 40})));
        // The first worker comes back: it must stop, and can't finish the job under the new one.
        assert!(q.heartbeat(id, Some("w1"), 60, None, None, None).unwrap());
        assert!(q.finish(id, Some("w1"), Ok("".into())).is_err());
        q.finish(id, Some("w2"), Ok("ok".into())).unwrap();
    }

    #[test]
    fn a_restart_requeues_core_jobs_and_respects_live_leases() {
        let (t, q) = queue();
        let core = q.enqueue(&job("core", "k", "cpu", 1, None)).unwrap();
        q.enqueue(&job("p", "k", "cpu", 1, None)).unwrap();
        q.claim("core", None, &LANES, None).unwrap().unwrap();
        q.claim("p", None, &LANES, Some((60, "w"))).unwrap().unwrap();
        drop(q);
        let q = Queue::new(Arc::new(Db::open(&t.path().join("t.db")).unwrap()), 3).unwrap();
        assert_eq!(q.claim("core", None, &LANES, None).unwrap().unwrap().id, core);
        assert!(q.claim("p", None, &LANES, Some((60, "w"))).unwrap().is_none());
    }

    #[test]
    fn cancel_pause_and_retry() {
        let (_t, q) = queue();
        let id = q.enqueue(&job("p", "k", "cpu", 1, None)).unwrap();
        q.pause("k", true).unwrap();
        assert!(q.claim("p", None, &LANES, Some((60, "w"))).unwrap().is_none());
        q.pause("k", false).unwrap();
        q.claim("p", None, &LANES, Some((60, "w"))).unwrap().unwrap();
        q.cancel(id).unwrap();
        assert!(q.heartbeat(id, Some("w"), 60, None, None, None).unwrap());
        q.finish(id, Some("w"), Err("stopped".into())).unwrap();
        q.retry(id).unwrap();
        assert!(q.claim("p", None, &LANES, Some((60, "w"))).unwrap().is_some());
    }
}
