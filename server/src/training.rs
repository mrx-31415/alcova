//! Training a plugin's own model: work that takes hours and can always wait. It is the last in the queue, and makes way
//! for anything else its computer has to do: the plugin is asked to pause, saves, and gets its next turn when nothing
//! else waits. See docs/v1/plugin-training.md.
use crate::api::{blocking, S};
use crate::auth::Who;
use crate::plugins::{self, Prepared};
use crate::problem::{Json, Path, Problem, R};
use crate::{App, admin, trial::Trying, work};
use anyhow::{Result, bail};
use axum::{extract::State, http::StatusCode};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub const KIND: &str = "training";
/// Below everything else a plugin does.
const PRIORITY: i64 = 1;
/// The longest turn. Another follows at once if nothing waits, and what was learned until then is safe.
pub const TURN_S: i64 = 3600;

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(get, start, stop)) }
fn options(plugin: &str) -> Value { json!({"plugin": plugin, "kind": KIND}) }

/// A turn that ended before the training did. Not a failure: the job waits for its next turn.
#[derive(Debug)]
pub struct More;
impl std::fmt::Display for More { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("It goes on later") } }
impl std::error::Error for More {}

#[derive(Serialize, ToSchema)]
pub struct Training {
    /// `waiting` also between two turns
    pub state: Trying,
    /// From 0 to 1, of all of it. Kept between turns until the server starts again
    pub done: Option<f64>,
    /// What it is doing
    pub note: Option<String>,
    /// Why it can't go on now, if it waits for more than its turn
    pub held: Option<admin::Held>,
    /// All work in the background is paused
    pub paused: bool,
    /// The worker machine it runs on now. None is this server
    pub machine: Option<String>,
    /// Why it ended, if something went wrong
    pub error: Option<String>,
}

pub fn job(a: &App, options: &Value) -> Result<Option<Prepared>> {
    let id = plugins::kind_plugin(options);
    let Some((m, _, settings)) = plugins::working(a, &id, KIND)? else { return Ok(None) };
    let fields = json!({"kind": KIND}).as_object().cloned().unwrap_or_default();
    Ok(Some(Prepared { plugin: id, m, fields, files: vec![], settings, ctx: json!({}) }))
}
/// `{"more": true}` after a pause, and `{"more": false}` once it has learned everything.
pub fn result(result: &Value) -> Result<()> {
    match result["more"].as_bool() { Some(true) => Err(More.into()), Some(false) => Ok(()), None => bail!("It didn't say whether there is more to learn") }
}

fn state(a: &App, id: &str) -> Result<Training> {
    let options = options(id);
    let (row, held) = a.db.read(|c| {
        let row: Option<(String, Option<String>)> = c.prepare_cached("SELECT state,error FROM jobs WHERE kind='plugin' AND item=0 AND options=?1 ORDER BY state='failed',id DESC LIMIT 1")?.query_row([options.to_string()], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        Ok((row, crate::holds::held(a, c, id)?))
    })?;
    let mut t = Training { state: Trying::No, done: None, note: None, held: None, paused: a.work.settings().paused, machine: None, error: None };
    match row {
        Some((s, _)) if s == "waiting" => { t.state = Trying::Waiting; t.held = held; t.done = a.work.trained.lock().unwrap().get(id).copied(); }
        Some((s, _)) if s == "running" => {
            t.state = Trying::Running;
            let part = work::part_of("plugin", &options);
            if let Some(n) = a.work.now.lock().unwrap().values().find(|n| n.only == part) { t.done = n.done; t.note = n.note.clone(); t.machine = n.machine.clone(); }
        }
        Some((_, e)) => t.error = e,
        None => {}
    }
    Ok(t)
}
/// The plugin, if it has something to train.
fn trains(a: &App, id: &str) -> Result<()> {
    if !plugins::id_fits(id) || !plugins::manifest(a, id)?.is_some_and(|m| m.permissions.adds.iter().any(|k| k == KIND)) { return Err(Problem::not_found().into()) }
    Ok(())
}

/// How far a plugin's training is
#[utoipa::path(get, path = "/plugins/{id}/training", tag = "Plugins", params(("id" = String, Path)), responses((status = 200, body = Training)))]
async fn get(State(a): S, who: Who, Path(id): Path<String>) -> R<Json<Training>> {
    who.must_administer()?;
    blocking(move || { trains(&a, &id)?; Ok(Json(state(&a, &id)?)) }).await
}
/// Start a plugin's training, or go on with one that was stopped. It runs when its computer has nothing else to do
#[utoipa::path(post, path = "/plugins/{id}/training", tag = "Plugins", params(("id" = String, Path)), responses((status = 200, body = Training)))]
async fn start(State(a): S, who: Who, Path(id): Path<String>) -> R<Json<Training>> {
    who.must_administer()?;
    blocking(move || {
        trains(&a, &id)?;
        if plugins::working(&a, &id, KIND)?.is_none() { return Err(Problem::field("id", "Turn it on first").into()) }
        a.db.write(|c| {
            let options = options(&id);
            if c.prepare_cached("SELECT 1 FROM jobs WHERE kind='plugin' AND item=0 AND options=?1 AND state='running'")?.exists([options.to_string()])? { return Ok(()) }
            c.execute("DELETE FROM jobs WHERE kind='plugin' AND item=0 AND options=?1 AND state='failed'", [options.to_string()])?;
            work::add(c, &work::NewJob { kind: "plugin", item: 0, options, priority: PRIORITY, delay_s: 0 })?;
            Ok(())
        })?;
        a.work.changed();
        Ok(Json(state(&a, &id)?))
    }).await
}
/// Stop a plugin's training. What it saved stays, and starting it again goes on from there
#[utoipa::path(delete, path = "/plugins/{id}/training", tag = "Plugins", params(("id" = String, Path)), responses((status = 204, description = "It stops")))]
async fn stop(State(a): S, who: Who, Path(id): Path<String>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || {
        trains(&a, &id)?;
        let running: Option<i64> = a.db.write(|c| {
            let options = options(&id).to_string();
            c.execute("DELETE FROM jobs WHERE kind='plugin' AND item=0 AND options=?1 AND state<>'running'", params![options])?;
            let running = c.query_row("SELECT id FROM jobs WHERE kind='plugin' AND item=0 AND options=?1 AND state='running'", params![options], |r| r.get(0)).optional()?;
            if let Some(j) = running { a.work.stops.lock().unwrap().insert(j); }
            Ok(running)
        })?;
        if let Some(j) = running { crate::remote::stop(&a, j)?; }
        a.work.trained.lock().unwrap().remove(&id);
        a.work.changed();
        Ok(StatusCode::NO_CONTENT)
    }).await
}
