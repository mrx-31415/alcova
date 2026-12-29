//! Goes on with what a plugin learns, and with choosing the pictures of an exam, after the page that began it is closed
//! (docs/v1/plugin-screens.md). A plugin only works while it is asked, so this asks it, for the person who began.
use crate::auth::{self, Scope};
use crate::plugins;
use crate::{App, plugin_api, work};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

pub const KIND: &str = "learn";
/// What it does, for the Work page.
pub const LEARNING: &str = "learning";
pub const DRAWING: &str = "exam-pictures";
pub const FINDING: &str = "suggestions";
/// How often it is tried in a row. With the time between them that is about a quarter of an hour.
const PATIENCE: u32 = 20;

/// One thing to go on with. `only` is the plugin and what it does, which the Work page groups by.
#[derive(Serialize, Deserialize, Debug)]
pub struct Learn { pub only: String, pub step: String, pub run: i64, pub admin: bool, /** What the plugin calls the number of what it goes on with */ #[serde(default = "run", skip_serializing_if = "is_run")] pub key: String }
pub fn run() -> String { "run".into() }
fn is_run(k: &String) -> bool { k == "run" }

/// Adds it, unless it goes on already.
pub fn add(a: &App, person: i64, l: &Learn) -> Result<()> {
    let options = serde_json::to_value(l)?;
    a.db.write(|c| {
        if c.prepare_cached("SELECT 1 FROM jobs WHERE kind=?1 AND item=?2 AND options=?3 AND state='running'")?.exists((KIND, person, options.to_string()))? { return Ok(()) }
        c.execute("DELETE FROM jobs WHERE kind=?1 AND item=?2 AND options=?3 AND state='failed'", (KIND, person, options.to_string()))?;
        work::add(c, &work::NewJob { kind: KIND, item: person, options, priority: 50, delay_s: 0 }).map(|_| ())
    })?;
    a.work.changed();
    Ok(())
}

/// What the step is called, as the page of the exam says it.
fn words(state: &str) -> &'static str {
    match state { "sample" => "Choosing pictures", "measure" => "Comparing the vision model with the answers", "label" => "Having the vision model look at more pictures", "fit" => "Learning", "check" => "Finding out when it can be sure", "drawing" => "Choosing pictures for the exam", _ => "Working" }
}

/// The same for a plugin that looks for scenes to suggest, where `check` means something else.
fn finding(state: &str) -> &'static str { match state { "rank" => "Looking through your scenes", "check" => "Having the vision model check", _ => "Working" } }

pub fn work(a: &Arc<App>, job: i64, person: i64, options: serde_json::Value) -> Result<()> {
    let l: Learn = serde_json::from_value(options)?;
    let (plugin, task) = l.only.split_once(':').context("It names no plugin")?;
    // The program of a plugin outlives this job, so it can't belong to a runtime that ends with it.
    let on = tokio::runtime::Handle::try_current().ok().or_else(|| a.work.on.get().cloned()).context("The server isn't running")?;
    let (mut failed, mut request) = (0, auth::secret());
    loop {
        if a.work.stops.lock().unwrap().contains(&job) { return Ok(()) }
        if a.work.settings().paused { std::thread::sleep(Duration::from_secs(2)); continue }
        if !plugins::adds(a, plugin, plugin_api::KIND)? { bail!("The plugin is off") }
        // As they are now: someone who was removed, or may no longer change things, learns nothing more.
        let Some(who) = a.db.read(|c| auth::person(c, person, if l.admin { Scope::Admin } else { Scope::Edit }, None))? else { return Ok(()) };
        let r = match on.block_on(plugin_api::asked(a, who, plugin.into(), l.step.clone(), json!({"request": request, l.key.clone(): l.run}))) {
            Ok(r) => r,
            Err(e) if [403, 404].contains(&e.status.as_u16()) => bail!("{}", e.message),
            // The same again: a lost answer mustn't count twice, so it keeps its word.
            Err(e) => { failed += 1; if failed >= PATIENCE { bail!("{}", e.message) } std::thread::sleep(Duration::from_secs(if cfg!(test) { 0 } else { (5 * u64::from(failed)).min(60) })); continue }
        };
        (failed, request) = (0, auth::secret());
        let state = r["state"].as_str().unwrap_or_default();
        if task == DRAWING && state != "drawing" || ["ready", "blocked", "cancelled"].contains(&state) { return Ok(()) }
        let waits = r["note"] == "waiting";
        if let Some(n) = a.work.now.lock().unwrap().get_mut(&job) {
            n.say(if waits { "Waiting for other work" } else if task == FINDING { finding(state) } else { words(state) });
            // Each step counts from the start again, so what is left can't be told from it.
            n.done = match (r["done"].as_f64(), r["total"].as_f64()) { (Some(d), Some(t)) if t > 1.0 => Some((d / t).clamp(0.0, 1.0)), _ => None };
        }
        // A vision model takes a while, and may wait behind other work.
        std::thread::sleep(Duration::from_millis(if cfg!(test) { 1 } else if waits { 15000 } else if ["measure", "label"].contains(&state) { 3000 } else { 300 }));
    }
}
