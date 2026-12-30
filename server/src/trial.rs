//! Trying how fast a plugin is with each choice of its settings, where it runs, so nobody has to guess what suits their
//! computer. The plugin measures with one video of the library, and Alcova keeps the times and what it suggests.
use crate::api::{blocking, S};
use crate::auth::Who;
use crate::plugins::{self, Input, Manifest, Prepared};
use crate::problem::{Json, Path, Problem, R};
use crate::{App, admin, db::now, found, work};
use anyhow::{Result, anyhow, bail, ensure};
use axum::{extract::State, http::StatusCode};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub const KIND: &str = "trial";
/// Shorter videos say little about an hour of one.
const SHORTEST_S: f64 = 60.0;
const MOST: usize = 60;

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(get, start, stop)) }
fn options(plugin: &str) -> Value { json!({"plugin": plugin, "kind": KIND}) }

/// One combination of settings, and how long an hour of video takes with it.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TriedChoice { #[schema(value_type = Object, example = json!({"model": "Large"}))] pub settings: Map<String, Value>, /** For an hour of video */ #[schema(example = 45.5)] pub seconds: f64 }
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Measured { /** What it ran on */ #[schema(example = "the graphics card")] pub with: String, pub options: Vec<TriedChoice>, /** Which of the options the plugin would take, counted from 0 */ pub suggested: usize }
#[derive(Serialize, ToSchema)]
pub struct Tried { /** The worker machine it was tried on. None is this server */ pub machine: Option<String>, pub at: i64, #[serde(flatten)] pub said: Measured }
#[derive(Serialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Trying { No, Waiting, Running }
#[derive(Serialize, ToSchema)]
pub struct Trial {
    pub state: Trying,
    /// From 0 to 1, while it runs
    pub done: Option<f64>,
    /// What it is doing
    pub note: Option<String>,
    /// Why it can't start now, if it waits for something
    pub held: Option<admin::Held>,
    /// Why the last try didn't work
    pub error: Option<String>,
    /// The last try of each computer, newest first
    pub tried: Vec<Tried>,
}

/// The video to measure with: of the most common kind here, so the times fit most of the library, and a short one of
/// those that are long enough, as it may have to be copied.
fn typical(c: &Connection) -> Result<Option<found::Video>> {
    let scenes: Vec<i64> = c.prepare("WITH v AS (SELECT s.id,f.duration,f.video_codec codec,f.height high FROM scenes s JOIN files f ON f.id=s.file_id WHERE f.missing_since IS NULL AND f.duration>=?1),
        k AS (SELECT codec,high,count(*) n FROM v GROUP BY codec,high)
        SELECT v.id FROM v JOIN k ON k.codec IS v.codec AND k.high IS v.high ORDER BY k.n DESC,v.codec,v.high,v.duration<900,abs(v.duration-900),v.id LIMIT 20")?
        .query_map([SHORTEST_S], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    for s in scenes { if let Some(v) = found::video(c, s)? && std::path::Path::new(v.path()).is_file() { return Ok(Some(v)) } }
    Ok(None)
}

pub fn job(a: &App, options: &Value) -> Result<Option<Prepared>> {
    let id = plugins::kind_plugin(options);
    let Some((m, _, settings)) = plugins::working(a, &id, KIND)? else { return Ok(None) };
    let Some(v) = a.db.read(typical)? else { bail!("The library has no video of at least a minute to try it with") };
    let fields = json!({"kind": KIND, "length": v.length}).as_object().cloned().unwrap_or_default();
    Ok(Some(Prepared { plugin: id, m, fields, files: vec![Input { name: "video".into(), path: v.path().into(), hash: v.id.clone(), bytes: v.bytes() }], settings, ctx: json!({}) }))
}

/// What a plugin says it measured, if it keeps to the rules.
pub fn check(m: &Manifest, result: &Value) -> Result<Measured> {
    let said: Measured = serde_json::from_value(json!({"with": result["with"], "options": result["options"], "suggested": result["suggested"]})).map_err(|e| anyhow!("What it measured can't be read: {e}"))?;
    ensure!((1..=60).contains(&said.with.chars().count()) && !said.with.chars().any(char::is_control), "What it ran on must be one line of 1 to 60 characters");
    ensure!((1..=MOST).contains(&said.options.len()), "It measured {} choices, not 1 to {MOST}", said.options.len());
    ensure!(said.suggested < said.options.len(), "It suggests a choice that isn't there");
    for o in &said.options {
        ensure!(o.seconds.is_finite() && o.seconds > 0.0 && o.seconds < 1e7, "A time it measured can't be right");
        ensure!(!o.settings.is_empty(), "It measured a choice without settings");
        // Only settings that are one of a few: whoever presses the button sees what they get.
        if let Some(k) = o.settings.iter().find(|(k, v)| !m.choices.get(*k).is_some_and(|all| all.iter().any(|x| *v == x))).map(|s| s.0) { bail!("It measured {k} with a value that isn't one of its choices") }
    }
    Ok(said)
}
pub fn result(a: &App, plugin: &str, result: &Value) -> Result<()> {
    let Some(m) = plugins::manifest(a, plugin)? else { bail!("The plugin is gone") };
    let said = check(&m, result)?;
    let part = work::part_of("plugin", &options(plugin));
    let machine = a.work.now.lock().unwrap().values().find(|n| n.only == part).and_then(|n| n.machine.clone()).unwrap_or_default();
    a.db.write(|c| Ok(c.execute("INSERT OR REPLACE INTO plugin_trials VALUES(?1,?2,?3,?4)", params![plugin, machine, serde_json::to_string(&said)?, now()])?))?;
    Ok(())
}

fn state(a: &App, id: &str) -> Result<Trial> {
    let options = options(id);
    let (row, held, tried) = a.db.read(|c| {
        // One that failed is forgotten as soon as it is asked for again.
        let row: Option<(String, Option<String>)> = c.prepare_cached("SELECT state,error FROM jobs WHERE kind='plugin' AND item=0 AND options=?1 ORDER BY state='failed',id DESC LIMIT 1")?.query_row([options.to_string()], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let tried: Vec<(String, String, i64)> = c.prepare_cached("SELECT machine,said,at FROM plugin_trials WHERE plugin=?1 ORDER BY at DESC,machine")?.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok((row, crate::holds::held(a, c, id)?, tried))
    })?;
    let tried = tried.into_iter().map(|(m, said, at)| Ok(Tried { machine: (!m.is_empty()).then_some(m), at, said: serde_json::from_str(&said)? })).collect::<Result<_>>()?;
    let mut t = Trial { state: Trying::No, done: None, note: None, held: None, error: None, tried };
    match row {
        Some((s, _)) if s == "waiting" => { t.state = Trying::Waiting; t.held = held; }
        Some((s, _)) if s == "running" => {
            t.state = Trying::Running;
            let part = work::part_of("plugin", &options);
            if let Some(n) = a.work.now.lock().unwrap().values().find(|n| n.only == part) { t.done = n.done; t.note = n.note.clone(); }
        }
        Some((_, e)) => t.error = e,
        None => {}
    }
    Ok(t)
}
/// The plugin, if it can be tried.
fn tries(a: &App, id: &str) -> Result<()> {
    if !plugins::id_fits(id) || !plugins::manifest(a, id)?.is_some_and(|m| m.trial) { return Err(Problem::not_found().into()) }
    Ok(())
}

/// How fast a plugin is with each choice of its settings, where that was tried, and how far a try is
#[utoipa::path(get, path = "/plugins/{id}/trial", tag = "Plugins", params(("id" = String, Path)), responses((status = 200, body = Trial)))]
async fn get(State(a): S, who: Who, Path(id): Path<String>) -> R<Json<Trial>> {
    who.must_administer()?;
    blocking(move || { tries(&a, &id)?; Ok(Json(state(&a, &id)?)) }).await
}
/// Try how fast a plugin is, where its jobs run. It is given a video of the library, and nothing about that is kept
#[utoipa::path(post, path = "/plugins/{id}/trial", tag = "Plugins", params(("id" = String, Path)), responses((status = 200, body = Trial)))]
async fn start(State(a): S, who: Who, Path(id): Path<String>) -> R<Json<Trial>> {
    who.must_administer()?;
    blocking(move || {
        tries(&a, &id)?;
        if plugins::working(&a, &id, KIND)?.is_none() { return Err(Problem::field("id", "Turn it on first").into()) }
        if a.db.read(typical)?.is_none() { return Err(Problem::field("id", "The library has no video of at least a minute to try it with").into()) }
        a.db.write(|c| {
            let options = options(&id);
            if c.prepare_cached("SELECT 1 FROM jobs WHERE kind='plugin' AND item=0 AND options=?1 AND state='running'")?.exists([options.to_string()])? { return Ok(()) }
            work::add(c, &work::NewJob { kind: "plugin", item: 0, options, priority: 90, delay_s: 0 })?;
            Ok(())
        })?;
        a.work.changed();
        Ok(Json(state(&a, &id)?))
    }).await
}
/// Stop a try. What was measured before stays
#[utoipa::path(delete, path = "/plugins/{id}/trial", tag = "Plugins", params(("id" = String, Path)), responses((status = 204, description = "It stops")))]
async fn stop(State(a): S, who: Who, Path(id): Path<String>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || {
        tries(&a, &id)?;
        let running: Option<i64> = a.db.write(|c| {
            let options = options(&id).to_string();
            c.execute("DELETE FROM jobs WHERE kind='plugin' AND item=0 AND options=?1 AND state<>'running'", [&options])?;
            let running = c.query_row("SELECT id FROM jobs WHERE kind='plugin' AND item=0 AND options=?1 AND state='running'", [&options], |r| r.get(0)).optional()?;
            if let Some(j) = running { a.work.stops.lock().unwrap().insert(j); }
            Ok(running)
        })?;
        if let Some(j) = running { crate::remote::stop(&a, j)?; }
        a.work.changed();
        Ok(StatusCode::NO_CONTENT)
    }).await
}
