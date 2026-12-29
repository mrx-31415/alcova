//! Plugins whose program can't start. Their work isn't what is wrong, so it waits instead of failing, and is tried again
//! after pauses that grow. What is known here is forgotten when the server starts again: then each is simply tried.
use crate::db::now;
use crate::{App, admin, wake};
use anyhow::Result;
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

/// Seconds until the next try, after each one that failed.
const PAUSES: [i64; 6] = [30, 60, 120, 300, 900, 1800];

/// Why a job wasn't even begun: the plugin's program couldn't start. As an error of a job it puts the job back.
#[derive(Clone, Debug)]
pub struct CantStart { pub why: String, /** The last thing the program said itself */ pub last: Option<String>, /** It was never set up on that computer, so it wasn't started */ pub missing: bool, /** The worker machine, or this server */ pub worker: Option<i64> }
impl std::fmt::Display for CantStart { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { match &self.last { Some(l) => write!(f, "{} ({l})", self.why), None => f.write_str(&self.why) } } }
impl std::error::Error for CantStart {}

struct Hold { why: String, last: Option<String>, missing: bool, tries: usize, /** None: the machine says when it is over */ until: Option<i64> }
/// By plugin and the computer it can't start on.
#[derive(Default)]
pub struct Holds(Mutex<HashMap<(String, Option<i64>), Hold>>);

/// Why a plugin's work waits, for administrators.
#[derive(serde::Serialize, utoipa::ToSchema, Clone, Debug, PartialEq)]
pub struct Stuck {
    #[schema(example = "It stopped before it was ready")] pub why: String,
    /// The last thing the plugin's program said itself
    #[schema(example = "ModuleNotFoundError: No module named 'torch'")] pub last: Option<String>,
    /// It isn't set up on that computer, so it wasn't started there
    pub missing: bool,
    /// The worker machine it is about. None for this server
    pub machine: Option<String>,
    /// When it is tried again. None if the machine sees to that itself
    pub next: Option<i64>,
    /// That machine sleeps or is off. It isn't woken for this until someone asks, and tries again when it is on
    pub asleep: bool,
}

impl Holds {
    /// It couldn't start: no more of its work goes to that computer until the pause is over.
    pub fn note(&self, plugin: &str, e: &CantStart) {
        let mut all = self.0.lock().unwrap();
        let h = all.entry((plugin.into(), e.worker)).or_insert_with(|| Hold { why: String::new(), last: None, missing: false, tries: 0, until: Some(0) });
        // A worker machine takes one job ahead, so it can say the same twice.
        if h.until.is_none_or(|u| u > now()) { return }
        tracing::warn!("{plugin} can't start, so its work waits: {e}");
        *h = Hold { why: e.why.clone(), last: e.last.clone(), missing: e.missing, until: Some(now() + PAUSES[h.tries.min(PAUSES.len() - 1)]), tries: h.tries + 1 };
    }
    /// It started there.
    pub fn started(&self, plugin: &str, worker: Option<i64>) { self.0.lock().unwrap().remove(&(plugin.to_string(), worker)); }
    /// Something changed, or someone asked: it is tried everywhere at once.
    pub fn clear(&self, plugin: &str) { self.0.lock().unwrap().retain(|k, _| k.0 != plugin); }
    /// Machines and the plugins that couldn't start there at last, as `machine:plugin` in JSON: no reason to wake one.
    pub fn known(&self) -> String { serde_json::Value::from(self.0.lock().unwrap().keys().filter_map(|k| Some(format!("{}:{}", k.1?, k.0))).collect::<Vec<_>>()).to_string() }
    /// Which plugins a worker machine couldn't set up, by its own word. It tries those again itself.
    pub fn not_set_up(&self, worker: i64, plugins: &BTreeMap<String, String>) {
        let mut all = self.0.lock().unwrap();
        all.retain(|k, h| k.1 != Some(worker) || h.until.is_some());
        for (p, why) in plugins { all.insert((p.clone(), Some(worker)), Hold { why: "It couldn't be set up".into(), last: Some(why.clone()), missing: true, tries: 0, until: None }); }
    }
    /// The plugins that get no work on this computer now, as a list in JSON.
    pub fn on(&self, worker: Option<i64>) -> String {
        let l: Vec<String> = self.0.lock().unwrap().iter().filter(|(k, h)| k.1 == worker && h.until.is_none_or(|u| u > now())).map(|(k, _)| k.0.clone()).collect();
        serde_json::Value::from(l).to_string()
    }
    fn of(&self, plugin: &str, worker: Option<i64>, machine: Option<String>, asleep: bool) -> Option<Stuck> {
        self.0.lock().unwrap().get(&(plugin.to_string(), worker)).map(|h| Stuck { why: h.why.clone(), last: h.last.clone(), missing: h.missing, machine, next: h.until, asleep })
    }
    /// The pauses are over, without waiting for them.
    #[cfg(test)]
    pub fn pass(&self) { for h in self.0.lock().unwrap().values_mut() { if h.until.is_some() { h.until = Some(0); } } }
}

/// Why a plugin's work doesn't go on although it is on: it can't start on any computer that would do the work now.
pub fn stuck(a: &App, c: &Connection, plugin: &str) -> Result<Option<Stuck>> {
    let h = &a.plugins.holds;
    if !h.0.lock().unwrap().keys().any(|k| k.0 == plugin) { return Ok(None) }
    // While one is tried or goes on, it isn't stuck.
    let its = format!("{plugin}:");
    if a.work.now.lock().unwrap().values().any(|n| n.only.as_deref().is_some_and(|o| o.starts_with(&its))) { return Ok(None) }
    let place: String = c.prepare_cached("SELECT place FROM plugins WHERE id=?1")?.query_row([plugin], |r| r.get(0))?;
    if place != "here" {
        let joined: Vec<(i64, String, Option<i64>)> = c.prepare_cached("SELECT w.id,w.name,w.seen_at FROM plugin_workers p JOIN workers w ON w.id=p.worker WHERE p.plugin=?1 ORDER BY w.id")?.query_map(params![plugin], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<(i64, String, Option<i64>)>>>()?
            .into_iter().filter(|w| w.2.is_some()).collect();
        let (off, awake): (Vec<_>, Vec<_>) = joined.into_iter().partition(|w| wake::asleep(w.2));
        // With none awake, the server does what it may, and otherwise the sleeping ones would have to.
        let (them, asleep) = if awake.is_empty() && place == "away" { (off, true) } else { (awake, false) };
        if !them.is_empty() {
            let all: Vec<Option<Stuck>> = them.iter().map(|w| h.of(plugin, Some(w.0), Some(w.1.clone()), asleep)).collect();
            return Ok(if all.iter().all(Option::is_some) { all.into_iter().next().flatten() } else { None })
        }
    }
    Ok(if place == "away" { None } else { h.of(plugin, None, None, false) })
}
/// Every reason there is for a plugin's work to wait.
pub fn held(a: &App, c: &Connection, plugin: &str) -> Result<Option<admin::Held>> {
    Ok(match admin::held(c, plugin)? { Some(h @ (admin::Held::Off | admin::Held::NoMachine)) => Some(h), h => if stuck(a, c, plugin)?.is_some() { Some(admin::Held::CantStart) } else { h } })
}
