//! Worker plugins the administrator put in `plugins/` beside the database, and the clips they make for performers
//! (docs/v1/plugin-media.md). A plugin asks in its manifest for what it needs; turning it on grants that, and a new
//! version that asks for more waits for the administrator. What a plugin returns is checked in the media helper,
//! kept per item, and served under the item's own access rules.
use crate::api::{S, blocking, found, send};
use crate::auth::{Scope, Who};
use crate::db::now;
use crate::media::{self, ClipFacts, Question};
use crate::performers::PeopleQuery;
use crate::problem::{Problem, R};
use crate::worker::{self, Status, Worker};
use crate::{App, better, found, pages, plugin_api, recommend, screens, sources, training, trial, vision, visual, work};
use anyhow::{Context, Result, anyhow, bail};
use axum::Json;
use axum::extract::{Path, Request, State};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

/// The version of docs/v1/plugin-media.md. Part of every fingerprint, so a change of rules makes everything again.
pub const CONTRACT: u32 = 1;
const READS: [&str; 10] = [crate::groups::READ, crate::examples::READ, vision::PICTURES, vision::READ, "performer.photo", better::READS, found::VIDEO, recommend::LIBRARY, crate::visual_api::READ, crate::tags::READ];
pub const PORTRAIT: &str = "portrait-clip";
const ADDS: [&str; 10] = [training::KIND, PORTRAIT, vision::KIND, better::KIND, found::MOMENTS, recommend::KIND, pages::KIND, visual::KIND, screens::KIND, plugin_api::KIND];
/// What needs no jobs, and so no command.
const WITHOUT_JOBS: [&str; 2] = [screens::KIND, plugin_api::KIND];

/// The limits of a portrait clip. Wider limits leave clips already made as they are, so they don't change CONTRACT.
pub struct ClipRules { pub most_bytes: u64, pub sides: (i64, i64), pub seconds: (f64, f64), pub fps: (f64, f64), pub shape: f64 }
pub const RULES: ClipRules = ClipRules { most_bytes: 1536 << 10, sides: (256, 800), seconds: (2.0, 20.0), fps: (10.0, 30.0), shape: 0.02 };

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(list)).routes(routes!(change, remove)).routes(routes!(free)).routes(routes!(try_now)) }
pub fn media() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(clip)) }

// Manifests and permissions -------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest {
    manifest: u32, id: String, name: String, version: String, protocol: u32, /** Its program. One that only describes pages has none */ #[serde(default)] command: String,
    adds: Vec<String>, #[serde(default)] reads: Vec<String>, #[serde(default)] store: Option<String>, #[serde(default)] sites: Vec<String>, #[serde(default)] gpu: bool,
    #[serde(default)] settings: toml::Table,
    /// What it runs on, which a worker machine sets up first: `python-3.12`, or none for a program of its own
    #[serde(default)] runtime: Option<String>,
    /// A script in its folder that prepares it, such as downloading its models. Run on a worker machine after the
    /// runtime, again whenever the plugin changes
    #[serde(default)] setup: Option<String>,
    /// A short line under a setting, saying what it does
    #[serde(default)] help: std::collections::BTreeMap<String, String>,
    /// The values a setting can have, when it is one of a few
    #[serde(default)] choices: std::collections::BTreeMap<String, Vec<String>>,
    /// Whether it can measure how fast it is with each of its choices: see docs/v1/plugin-moments.md
    #[serde(default)] trial: bool,
    /// Whether it wants to hear of the next job early, to read its files meanwhile: see docs/v1/plugin-media.md
    #[serde(default)] ahead: bool,
    /// Whether it also makes vectors of exact moments: see docs/v1/visual-index.md
    #[serde(default)] points: bool,
    /// Which vectors it makes, if it does: see docs/v1/visual-index.md
    #[serde(default)] profile: Option<visual::Profile>,
    /// What it is for, in a few words, its icon, and whether the TV app shows it: see docs/v1/plugin-screens.md
    #[serde(default)] about: Option<String>, #[serde(default)] icon: Option<screens::Icon>, #[serde(default = "yes")] tv: bool,
    /// The files with its interactive pages: see docs/v1/plugin-screens.md
    #[serde(default)] screens: Vec<String>,
    /// The file with the requests it answers, and the program that does: see docs/v1/plugin-api.md
    #[serde(default)] api: Option<String>, #[serde(default)] serve: Option<String>,
}

fn yes() -> bool { true }

/// What a plugin asks for, as it is written in a manifest and in a source's list.
#[derive(Deserialize)]
pub struct RawPermissions { pub adds: Vec<String>, pub reads: Vec<String>, #[serde(default)] pub store: Option<String>, #[serde(default)] pub sites: Vec<String>, #[serde(default)] pub gpu: bool }
impl RawPermissions {
    /// Whether Alcova has all of it to give.
    pub fn read(self) -> Result<Permissions, String> {
        if let Some(r) = self.reads.iter().find(|r| !READS.contains(&r.as_str())) { return Err(format!("It asks to read {r}, which Alcova doesn't offer")) }
        if let Some(a) = self.adds.iter().find(|a| !ADDS.contains(&a.as_str())) { return Err(format!("It asks to add {a}, which Alcova doesn't offer")) }
        if self.adds.is_empty() { return Err("It adds nothing".into()) }
        let adds = |k: &str| self.adds.iter().any(|a| a == k);
        if adds(pages::KIND) && !adds(recommend::KIND) { return Err("To add pages it has to add recommendations too: they are made together".into()) }
        for (k, reads) in [(PORTRAIT, "performer.photo"), (better::KIND, better::READS), (found::MOMENTS, found::VIDEO), (visual::KIND, found::VIDEO), (vision::KIND, vision::PICTURES), (recommend::KIND, recommend::LIBRARY)] {
            if adds(k) && !self.reads.iter().any(|r| r == reads) { return Err(format!("To add {k} it has to ask to read {reads}")) }
        }
        let store = self.store.as_deref().map(|s| size(s).ok_or_else(|| format!("The store size {s} isn't like \"2 GB\""))).transpose()?;
        if let Some(s) = self.sites.iter().find(|s| s.is_empty() || s.contains(['/', ':', ' '])) { return Err(format!("The site {s} isn't a host name")) }
        Ok(Permissions { reads: self.reads, adds: self.adds, store, sites: self.sites, gpu: self.gpu })
    }
}

/// What a plugin may do. Alcova enforces what it hands over and what it keeps; sites, other files and the graphics
/// card need the operating system's confinement, which worker plugins don't have yet.
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Permissions {
    /// What a job's input may hold, such as `performer.photo`
    pub reads: Vec<String>,
    /// What it may add, such as `portrait-clip`
    pub adds: Vec<String>,
    /// The most its own store may hold, in bytes, if it keeps one
    pub store: Option<u64>,
    /// The sites it may reach
    pub sites: Vec<String>,
    /// Whether it may use a graphics card
    pub gpu: bool,
}
impl Permissions {
    /// Whether everything `want` asks for is in here.
    pub fn covers(&self, want: &Permissions) -> bool {
        want.reads.iter().all(|r| self.reads.contains(r)) && want.adds.iter().all(|a| self.adds.contains(a)) && want.sites.iter().all(|s| self.sites.contains(s))
            && (!want.gpu || self.gpu) && want.store.is_none_or(|w| self.store.is_some_and(|s| s >= w))
    }
    /// Whether both ask for the same, in whatever order it is written.
    pub fn same(&self, o: &Permissions) -> bool { self.covers(o) && o.covers(self) }
}

#[derive(Clone, Debug)]
pub struct Manifest { pub about: Option<String>, pub icon: Option<screens::Icon>, pub tv: bool, pub api: Option<String>, pub serve: Option<String>, pub screens: Vec<String>, pub id: String, pub name: String, pub version: String, pub command: String, pub permissions: Permissions, pub settings: Map<String, Value>, pub help: Map<String, Value>, pub choices: std::collections::BTreeMap<String, Vec<String>>, pub runtime: Option<String>, pub setup: Option<String>, pub trial: bool, pub ahead: bool, pub points: bool, pub profile: Option<visual::Profile> }

impl Manifest {
    /// Whether a setting can have this value: any, unless it is one of a few.
    fn offers(&self, setting: &str, value: &Value) -> bool { self.choices.get(setting).is_none_or(|all| all.iter().any(|x| value == x)) }
}

fn size(s: &str) -> Option<u64> {
    let (n, unit) = s.trim().split_once(' ')?;
    let n: f64 = n.parse().ok()?;
    let by = match unit.trim() { "KB" => 1e3, "MB" => 1e6, "GB" => 1e9, "TB" => 1e12, _ => return None };
    (n >= 0.0).then(|| (n * by) as u64)
}
pub fn id_fits(id: &str) -> bool { (1..=40).contains(&id.len()) && id.starts_with(|c: char| c.is_ascii_lowercase()) && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') }
pub fn plain_name(s: &str) -> bool { !s.is_empty() && !s.starts_with('.') && !s.contains(['/', '\\', ':']) }

pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let m: RawManifest = toml::from_str(text).map_err(|e| e.message().to_string())?;
    if m.manifest != 1 { return Err(format!("Manifest format {} is unknown", m.manifest)) }
    if !id_fits(&m.id) { return Err("The id must be 1 to 40 lowercase letters, digits and dashes".into()) }
    if m.name.trim().is_empty() || m.name.chars().count() > 60 { return Err("The name must be 1 to 60 characters".into()) }
    if m.about.as_ref().is_some_and(|t| t.trim().is_empty() || t.chars().count() > 80 || t.chars().any(char::is_control)) { return Err("What it is about must be one line of at most 80 characters".into()) }
    if m.protocol != worker::PROTOCOL { return Err(format!("It speaks protocol {}, and Alcova speaks {}", m.protocol, worker::PROTOCOL)) }
    let runs = m.adds.is_empty() || m.adds.iter().any(|a| !WITHOUT_JOBS.contains(&a.as_str()));
    if runs != !m.command.is_empty() { return Err("A plugin that only adds screens or an api has no command, and any other needs one".into()) }
    if runs && !plain_name(&m.command) { return Err("The command must be a file name in the plugin's folder".into()) }
    let permissions = RawPermissions { adds: m.adds, reads: m.reads, store: m.store, sites: m.sites, gpu: m.gpu }.read()?;
    let settings = serde_json::to_value(&m.settings).map_err(|e| e.to_string())?.as_object().cloned().unwrap_or_default();
    if let Some(k) = m.help.keys().find(|k| !settings.contains_key(*k)) { return Err(format!("There is help for {k}, which isn't a setting")) }
    if let Some(k) = m.help.iter().find(|(_, h)| h.chars().count() > 120 || h.chars().any(char::is_control)).map(|h| h.0) { return Err(format!("The help for {k} must be one line of at most 120 characters")) }
    for (k, all) in &m.choices {
        let Some(now) = settings.get(k) else { return Err(format!("There are choices for {k}, which isn't a setting")) };
        if !(2..=20).contains(&all.len()) || all.iter().enumerate().any(|(i, x)| x.trim().is_empty() || x.chars().count() > 40 || x.chars().any(char::is_control) || all[..i].contains(x)) { return Err(format!("The choices for {k} must be 2 to 20 different short texts")) }
        if !all.iter().any(|x| now == x) { return Err(format!("The default of {k} must be one of its choices")) }
    }
    let help = m.help.into_iter().map(|(k, h)| (k, Value::String(h))).collect();
    if let Some(r) = &m.runtime && !r.strip_prefix("python-").is_some_and(|v| !v.is_empty() && v.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))) {
        return Err(format!("Runtime {r} is unknown: use python-3.12, or leave it out"))
    }
    if let Some(s) = &m.setup && !plain_name(s) { return Err("Its setup must be a file in its folder".into()) }
    if m.trial && (m.choices.is_empty() || !permissions.reads.iter().any(|r| r == found::VIDEO)) { return Err(format!("To try its speed it needs choices, and has to ask to read {}", found::VIDEO)) }
    if m.profile.is_some() != permissions.adds.iter().any(|k| k == visual::KIND) { return Err(format!("A plugin that adds {} has to say with which profile, and no other has one", visual::KIND)) }
    if let Some(p) = &m.profile { p.check()?; }
    if let Some(r) = permissions.reads.iter().find(|r| [crate::visual_api::READ, crate::tags::READ, crate::examples::READ, crate::groups::READ].contains(&r.as_str())).filter(|_| !permissions.adds.iter().any(|k| k == plugin_api::KIND)) { return Err(format!("Only a plugin that adds an api can read {r}")) }
    screens::named(&m.screens, permissions.adds.iter().any(|k| k == screens::KIND))?;
    plugin_api::named(m.api.as_deref(), m.serve.as_deref(), permissions.adds.iter().any(|k| k == plugin_api::KIND))?;
    Ok(Manifest { about: m.about, icon: m.icon, tv: m.tv, api: m.api, serve: m.serve, screens: m.screens, profile: m.profile, trial: m.trial, ahead: m.ahead, points: m.points, id: m.id, name: m.name, version: m.version, command: m.command, permissions, settings, help, choices: m.choices, runtime: m.runtime, setup: m.setup })
}

// What is installed -----------------------------------------------------------------------------

pub fn folder(a: &App, id: &str) -> PathBuf { a.data.join("plugins").join(id) }

/// The ids of all plugins that are here, whatever their state. None if the folder can't be read.
pub fn installed(a: &App) -> Option<Vec<String>> {
    let all = std::fs::read_dir(a.data.join("plugins")).ok()?.collect::<std::io::Result<Vec<_>>>().ok()?;
    Some(all.into_iter().filter(|e| e.path().join("plugin.toml").is_file()).filter_map(|e| e.file_name().into_string().ok()).collect())
}

/// What made media must match: the plugin, its version and settings, and the contract.
fn base(m: &Manifest, settings: &Map<String, Value>) -> String {
    use sha2::{Digest, Sha256};
    let all = json!({"id": m.id, "version": m.version, "settings": settings, "contract": CONTRACT});
    Sha256::digest(all.to_string().as_bytes()).iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// Whether someone stopped this job.
pub fn stopped(a: &App, job: i64) -> bool { a.work.stops.lock().unwrap().contains(&job) || a.work.now.lock().unwrap().get(&job).is_some_and(|n| n.stop) }

/// The settings a plugin runs with: its defaults, with what the administrator changed on top.
fn settings_of(m: &Manifest, chosen: &Map<String, Value>) -> Map<String, Value> {
    let mut s = m.settings.clone();
    // A choice this version no longer has goes back to the default.
    for (k, v) in chosen { if s.contains_key(k) && m.offers(k, v) { s.insert(k.clone(), v.clone()); } }
    s
}

/// The settings a plugin runs with now.
pub fn settings(a: &App, m: &Manifest) -> Result<Map<String, Value>> {
    let chosen: String = a.db.read(|c| Ok(c.prepare_cached("SELECT settings FROM plugins WHERE id=?1")?.query_row([&m.id], |r| r.get(0))?))?;
    Ok(settings_of(m, &serde_json::from_str(&chosen).unwrap_or_default()))
}

/// Brings the table in line with the folders: new plugins are listed off, gone ones forgotten, a new version waits
/// if it asks for more than was granted.
pub fn sync(a: &App) -> Result<Vec<(String, Result<Manifest, String>)>> {
    let mut found = vec![];
    if let Ok(entries) = std::fs::read_dir(a.data.join("plugins")) {
        for e in entries.flatten() {
            let Ok(id) = e.file_name().into_string() else { continue };
            if let Some(m) = in_folder(&e.path(), &id) { found.push((id, m)); }
        }
    }
    found.sort_by(|x, y| x.0.cmp(&y.0));
    note(a, &found, true)?;
    Ok(found)
}
/// What the folder says about its plugin, or what is wrong with that. None if there is no plugin.
fn in_folder(dir: &std::path::Path, id: &str) -> Option<Result<Manifest, String>> {
    let text = std::fs::read_to_string(dir.join("plugin.toml")).ok()?;
    Some(parse_manifest(&text).and_then(|m| if m.id == id { Ok(m) } else { Err(format!("The folder is called {id}, and the manifest says {}", m.id)) })
        .and_then(|m| screens::read(dir, &m).map(|_| m)).and_then(|m| plugin_api::read(dir, &m).map(|_| m)))
}
/// Keeps what is new about these. This is asked with every request to a plugin and mostly nothing is, and then it writes nothing:
/// writing waits for whoever else writes. `all`: these are all there are, so any other is gone.
fn note(a: &App, found: &[(String, Result<Manifest, String>)], all: bool) -> Result<()> {
    let news = |c: &Connection| -> Result<(Vec<String>, Vec<(String, String, String, String)>)> {
        let gone = if all { c.prepare_cached("SELECT id FROM plugins")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?.into_iter().filter(|k| !found.iter().any(|f| f.0 == *k)).collect() } else { vec![] };
        let mut new = vec![];
        for (id, m) in found {
            let Ok(m) = m else { continue };
            let row: Option<[String; 5]> = c.prepare_cached("SELECT state,granted,settings,version,base FROM plugins WHERE id=?1")?.query_row([id], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?])).optional()?;
            let known = row.is_some();
            let [was, granted, chosen, version, before] = row.unwrap_or_else(|| ["off".into(), "{}".into(), "{}".into(), String::new(), String::new()]);
            let granted: Permissions = serde_json::from_str(&granted).unwrap_or_default();
            let chosen: Map<String, Value> = serde_json::from_str(&chosen).unwrap_or_default();
            let state = match was.as_str() { "on" if !granted.covers(&m.permissions) => "waiting", s => s }.to_string();
            let base = base(m, &settings_of(m, &chosen));
            if !known || state != was || version != m.version || before != base { new.push((id.clone(), state, m.version.clone(), base)); }
        }
        Ok((gone, new))
    };
    let (gone, new) = a.db.read(|c| news(c))?;
    if gone.is_empty() && new.is_empty() { return Ok(()) }
    a.db.write(|c| {
        // Looked at again in here, as someone may just have changed it.
        let (gone, new) = news(c)?;
        for id in gone { c.execute("DELETE FROM plugins WHERE id=?1", [id])?; }
        for (id, state, version, base) in new {
            c.execute("INSERT INTO plugins(id,state,version,base,changed_at) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(id) DO UPDATE SET state=?2,version=?3,base=?4", params![id, state, version, base, now()])?;
        }
        Ok(())
    })
}

/// One plugin, without reading what the others say.
pub fn manifest(a: &App, id: &str) -> Result<Option<Manifest>> {
    // Such as `..`, which is a folder but no plugin.
    if !id_fits(id) { return Ok(None) }
    let Some(m) = in_folder(&folder(a, id), id) else { return Ok(None) };
    let found = [(id.to_string(), m)];
    note(a, &found, false)?;
    let [(_, m)] = found;
    Ok(m.ok())
}

// The administrator's page --------------------------------------------------------------------

/// Which performers get clips and in which order they are made, chosen like on the Performers page.
#[derive(Serialize, Deserialize, ToSchema, Clone, Default, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Selection {
    /// Which performers, and in which order. `my.` fields, such as favourites, mean the administrator who chose it
    pub query: PeopleQuery,
    /// At most this many, from the start of that order
    pub limit: Option<usize>,
    /// For a plugin that makes pictures sharper: which covers it does by itself, of those that come or change from now on
    #[serde(skip_serializing_if = "Fresh::none")] pub covers: Fresh,
    /// The same for photos of performers
    #[serde(skip_serializing_if = "Fresh::none")] pub photos: Fresh,
    /// Since when it does covers. Alcova sets this
    #[serde(skip_serializing_if = "Option::is_none")] #[schema(read_only)] pub covers_since: Option<i64>,
    /// Since when it does photos. Alcova sets this
    #[serde(skip_serializing_if = "Option::is_none")] #[schema(read_only)] pub photos_since: Option<i64>,
}
/// Which new pictures are made sharper without being asked for
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, Default, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Fresh { #[default] No, /** Those below 700 pixels */ Small, All }
impl Fresh {
    fn none(&self) -> bool { *self == Fresh::No }
    /// It counts from when it was turned on: what was there before is only done when someone asks.
    fn since(self, old: Option<i64>) -> Option<i64> { (self != Fresh::No).then(|| old.unwrap_or_else(now)) }
}

#[derive(Serialize, ToSchema)]
pub struct Plugin {
    pub id: String,
    /// Off until it is turned on. `waiting` is a new version that asks for more than was granted
    #[schema(example = "off")] pub state: String,
    pub name: Option<String>, pub version: Option<String>,
    /// What is wrong with its manifest, if anything. Such a plugin can't be turned on
    pub problem: Option<String>,
    /// What its manifest asks for
    pub asks: Option<Permissions>,
    /// What was granted when it was turned on
    pub granted: Option<Permissions>,
    /// Its defaults, with what was changed on top
    #[schema(value_type = Object)] pub settings: Map<String, Value>,
    /// What a setting does, from its manifest, for some or all of them
    #[schema(value_type = Object, example = json!({"strength": "0 is still, 2 moves the most"}))] pub help: Map<String, Value>,
    /// The values a setting can have, for those that are one of a few
    #[schema(example = json!({"model": ["Fast", "Accurate"]}))] pub choices: std::collections::BTreeMap<String, Vec<String>>,
    pub selection: Selection,
    /// How it goes about scenes, for one that finds moments
    pub scans: found::Scans,
    /// What it made that is kept, and the space it takes
    pub media: u64, pub media_bytes: u64, pub store_bytes: u64,
    pub place: Place,
    /// The worker machines its jobs may go to, by id: see `/workers`
    pub workers: Vec<i64>,
    /// The source it was installed from: see `/plugin-sources`. None if someone put it there by hand
    pub source: Option<String>,
    /// The version before the last update, which it can go back to
    pub before: Option<String>,
    /// What it runs on when it doesn't bring that itself. A worker machine sets it up; on this server it has to be there
    #[schema(example = "python-3.12")] pub runtime: Option<String>,
    /// Whether it can try how fast it is with each choice: see `/plugins/{id}/trial`
    pub trial: bool,
    /// Set while its work waits because its program can't start
    pub cant: Option<crate::holds::Stuck>,
}

fn bytes_in(dir: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries.flatten().map(|e| match e.file_type() { Ok(t) if t.is_dir() => bytes_in(&e.path()), Ok(_) => e.metadata().map_or(0, |m| m.len()), _ => 0 }).sum()
}

fn describe(a: &App, id: &str, m: &Result<Manifest, String>) -> Result<Plugin> {
    let row: Option<(String, String, String, String, String, String)> = a.db.read(|c| Ok(c.query_row("SELECT state,granted,settings,selection,place,scans FROM plugins WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).optional()?))?;
    let (state, granted, chosen, selection, place, scans) = row.unwrap_or_else(|| ("off".into(), "{}".into(), "{}".into(), "{}".into(), "here".into(), "{}".into()));
    let (media, media_bytes): (i64, i64) = a.db.read(|c| Ok(c.query_row("SELECT count(*),coalesce(sum(bytes),0) FROM plugin_media WHERE plugin=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?))?;
    let (videos, vectors) = a.db.read(|c| visual::made(c, id))?;
    let (media, media_bytes) = (media as u64 + videos, media_bytes as u64 + vectors);
    let granted: Option<Permissions> = (state != "off").then(|| serde_json::from_str(&granted).ok()).flatten();
    let chosen: Map<String, Value> = serde_json::from_str(&chosen).unwrap_or_default();
    let (source, before) = sources::history(a, id);
    Ok(Plugin {
        cant: if state == "on" { a.db.read(|c| crate::holds::stuck(a, c, id))? } else { None },
        trial: m.as_ref().is_ok_and(|m| m.trial), source, before, runtime: m.as_ref().ok().and_then(|m| m.runtime.clone()),
        id: id.into(), state, name: m.as_ref().ok().map(|m| m.name.clone()), version: m.as_ref().ok().map(|m| m.version.clone()), problem: m.as_ref().err().cloned(),
        asks: m.as_ref().ok().map(|m| m.permissions.clone()), granted, settings: m.as_ref().map(|m| settings_of(m, &chosen)).unwrap_or_default(), help: m.as_ref().map(|m| m.help.clone()).unwrap_or_default(), choices: m.as_ref().map(|m| m.choices.clone()).unwrap_or_default(),
        selection: serde_json::from_str(&selection).unwrap_or_default(), scans: serde_json::from_str(&scans).unwrap_or_default(), media, media_bytes, store_bytes: bytes_in(&folder(a, id).join("store")),
        place: Place::of(&place), workers: a.db.read(|c| Ok(c.prepare_cached("SELECT worker FROM plugin_workers WHERE plugin=?1 ORDER BY worker")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?,
    })
}

/// The plugins in the `plugins` folder beside the database, and what each asks for
#[utoipa::path(get, path = "/plugins", tag = "Plugins", responses((status = 200, body = Vec<Plugin>)))]
async fn list(State(a): S, who: Who) -> R<Json<Vec<Plugin>>> {
    who.must_administer()?;
    blocking(move || Ok(Json(sync(&a)?.iter().map(|(id, m)| describe(&a, id, m)).collect::<Result<_>>()?))).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"on": true}))]
pub struct Change {
    /// Turning it on grants everything its manifest asks for, also for a new version that asks for more
    #[serde(default)] pub on: Option<bool>,
    /// Only keys its manifest has. Those left out stay as they are; `null` brings back its default
    #[serde(default)] #[schema(value_type = Option<Object>)] pub settings: Option<Map<String, Value>>,
    #[serde(default)] pub selection: Option<Selection>,
    /// Whether it scans new scenes by itself, and what happens to what it finds. Only for one that finds moments
    #[serde(default)] pub scans: Option<found::Scans>,
    #[serde(default)] pub place: Option<Place>,
    /// The worker machines its jobs may go to, by id. A job one of them holds and that it may no longer have is
    /// stopped at the machine's next word
    #[serde(default)] pub workers: Option<Vec<i64>>,
}

/// Where a plugin's jobs run.
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Place { /** On this server only */ Here, /** Only on the worker machines it picked. Jobs wait while none is about */ Away, /** On a picked worker machine while one is about, and here otherwise */ Either }
impl Place {
    pub fn word(self) -> &'static str { match self { Self::Here => "here", Self::Away => "away", Self::Either => "either" } }
    fn of(s: &str) -> Self { match s { "away" => Self::Away, "either" => Self::Either, _ => Self::Here } }
}

/// A plugin that is on and adds something of the same kind. One provider per slot: two plugins making portraits would
/// fight over the same place. Vectors, pages and training have no such place: each has its own.
fn rival(c: &Connection, found: &[(String, Result<Manifest, String>)], id: &str, asks: &Permissions) -> Result<Option<String>> {
    let on: Vec<String> = c.prepare("SELECT id FROM plugins WHERE state='on' AND id<>?1")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(on.into_iter().find(|o| found.iter().any(|f| &f.0 == o && f.1.as_ref().is_ok_and(|x| x.permissions.adds.iter().any(|k| ![visual::KIND, training::KIND].contains(&k.as_str()) && !WITHOUT_JOBS.contains(&k.as_str()) && asks.adds.contains(k))))))
}

/// Refuses a version that asks for more than was allowed, for a plugin that is on: it would be off after the update.
pub fn may_grow(a: &App, id: &str, asks: &Permissions, allow: bool) -> Result<()> {
    let row: Option<(String, String)> = a.db.read(|c| Ok(c.query_row("SELECT state,granted FROM plugins WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))?;
    let Some((state, granted)) = row else { return Ok(()) };
    let granted: Permissions = serde_json::from_str(&granted).unwrap_or_default();
    if state == "on" && !allow && !granted.covers(asks) { return Err(Problem::field("allow", "This version asks for more than you allowed. Agree to that first").into()) }
    if state != "off" && allow {
        let found = sync(a)?;
        if let Some(o) = a.db.read(|c| rival(c, &found, id, asks))? { return Err(Problem::field("allow", format!("{o} makes these already. Turn it off first")).into()) }
    }
    Ok(())
}

/// After its program was exchanged: one that was on, or waited for a yes that is here now, goes on.
pub fn settle(a: &App, id: &str, allow: bool) -> Result<Plugin> {
    let found = sync(a)?;
    if let Some((_, Ok(m))) = found.iter().find(|f| f.0 == id) {
        a.db.write(|c| {
            let (state, granted): (String, String) = c.query_row("SELECT state,granted FROM plugins WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let granted: Permissions = serde_json::from_str(&granted).unwrap_or_default();
            if state == "waiting" && (allow || granted.covers(&m.permissions)) && rival(c, &found, id, &m.permissions)?.is_none() {
                let all = if allow { &m.permissions } else { &granted };
                c.execute("UPDATE plugins SET state='on',granted=?2,changed_at=?3 WHERE id=?1", params![id, serde_json::to_string(all)?, now()])?;
            }
            Ok(())
        })?;
    }
    retry(a, id);
    pass(a, id)?;
    recommend::passes(a)?;
    describe(a, id, &found.into_iter().find(|f| f.0 == id).map(|f| f.1).unwrap_or(Err(String::new())))
}

/// Turn a plugin on or off, or change its settings or which performers it makes clips for
#[utoipa::path(put, path = "/plugins/{id}", tag = "Plugins", params(("id" = String, Path)), request_body = Change, responses((status = 200, body = Plugin)))]
async fn change(State(a): S, who: Who, Path(id): Path<String>, Json(b): Json<Change>) -> R<Json<Plugin>> {
    who.must_administer()?;
    blocking(move || {
        let found = sync(&a)?;
        let Some((_, m)) = found.iter().find(|f| f.0 == id) else { return Err(Problem::not_found().into()) };
        let Ok(man) = m else { return Err(Problem::field("on", "Its manifest has a problem, so it can't be used").into()) };
        if let Some(s) = &b.settings {
            if let Some(k) = s.keys().find(|k| !man.settings.contains_key(*k)) { return Err(Problem::field("settings", &format!("It has no setting {k}")).into()) }
            if let Some((k, _)) = s.iter().find(|(k, v)| !v.is_null() && !man.offers(k, v)) { return Err(Problem::field("settings", &format!("{k} must be one of its choices")).into()) }
        }
        // It reads a person's history, which stays on this computer.
        if man.permissions.adds.iter().any(|k| k == recommend::KIND) && (b.place.is_some_and(|p| p != Place::Here) || b.workers.as_ref().is_some_and(|w| !w.is_empty())) {
            return Err(Problem::field("place", "It reads what people watched, so it runs on this server only").into());
        }
        if b.scans.is_some() && !man.permissions.adds.iter().any(|k| k == found::MOMENTS) { return Err(Problem::field("scans", "It doesn't scan videos").into()) }
        a.db.write(|c| {
            if b.on == Some(true) {
                if let Some(o) = rival(c, &found, &id, &man.permissions)? { return Err(Problem::field("on", &format!("{o} makes these already. Turn it off first")).into()) }
                c.execute("UPDATE plugins SET state='on',granted=?2,chosen_by=coalesce(chosen_by,?3),changed_at=?4 WHERE id=?1", params![id, serde_json::to_string(&man.permissions)?, who.id, now()])?;
            }
            if b.on == Some(false) { c.execute("UPDATE plugins SET state='off',changed_at=?2 WHERE id=?1", params![id, now()])?; }
            if let Some(s) = &b.settings {
                let old: String = c.query_row("SELECT settings FROM plugins WHERE id=?1", [&id], |r| r.get(0))?;
                let mut chosen: Map<String, Value> = serde_json::from_str(&old).unwrap_or_default();
                for (k, v) in s { if v.is_null() { chosen.remove(k); } else { chosen.insert(k.clone(), v.clone()); } }
                c.execute("UPDATE plugins SET settings=?2,changed_at=?3 WHERE id=?1", params![id, Value::Object(chosen).to_string(), now()])?;
            }
            if let Some(s) = &b.selection {
                let old: String = c.query_row("SELECT selection FROM plugins WHERE id=?1", [&id], |r| r.get(0))?;
                let old: Selection = serde_json::from_str(&old).unwrap_or_default();
                let s = Selection { covers_since: s.covers.since(old.covers_since), photos_since: s.photos.since(old.photos_since), ..s.clone() };
                c.execute("UPDATE plugins SET selection=?2,chosen_by=?3,changed_at=?4 WHERE id=?1", params![id, serde_json::to_string(&s)?, who.id, now()])?;
            }
            if let Some(s) = &b.scans { c.execute("UPDATE plugins SET scans=?2,changed_at=?3 WHERE id=?1", params![id, serde_json::to_string(s)?, now()])?; }
            if let Some(p) = b.place { c.execute("UPDATE plugins SET place=?2,changed_at=?3 WHERE id=?1", params![id, p.word(), now()])?; }
            if let Some(w) = &b.workers {
                c.execute("DELETE FROM plugin_workers WHERE plugin=?1", [&id])?;
                for w in w {
                    if c.execute("INSERT OR IGNORE INTO plugin_workers(plugin,worker) SELECT ?1,id FROM workers WHERE id=?2", params![id, w])? == 0 && !c.prepare_cached("SELECT 1 FROM plugin_workers WHERE plugin=?1 AND worker=?2")?.exists(params![id, w])? {
                        return Err(Problem::field("workers", format!("There is no worker machine {w}")).into());
                    }
                }
            }
            Ok(())
        })?;
        if b.on == Some(false) { a.plugins.stop(&id); }
        // With other settings the program starts again.
        if b.on == Some(false) || b.settings.is_some() { a.serving.stop(&id, "turned off, or set differently"); }
        retry(&a, &id);
        let found = sync(&a)?;
        pass(&a, &id)?;
        Ok(Json(describe(&a, &id, &found.into_iter().find(|f| f.0 == id).map(|f| f.1).unwrap_or(Err(String::new())))?))
    }).await
}

/// What kept it from starting may be over: its waiting work is tried at once.
fn retry(a: &App, id: &str) { a.plugins.holds.clear(id); a.work.changed(); }
/// Try again now to start a plugin whose work waits because it can't start
#[utoipa::path(post, path = "/plugins/{id}/try", tag = "Plugins", params(("id" = String, Path)), responses((status = 204, description = "It is tried with its next job")))]
async fn try_now(State(a): S, who: Who, Path(id): Path<String>) -> R<axum::http::StatusCode> {
    who.must_administer()?;
    blocking(move || {
        if manifest(&a, &id)?.is_none() { return Err(Problem::not_found().into()) }
        retry(&a, &id);
        Ok(axum::http::StatusCode::NO_CONTENT)
    }).await
}

/// Delete what a plugin made, to free its space. It makes them again while it is on
#[utoipa::path(delete, path = "/plugins/{id}/media", tag = "Plugins", params(("id" = String, Path)), responses((status = 200, body = Plugin)))]
async fn free(State(a): S, who: Who, Path(id): Path<String>) -> R<Json<Plugin>> {
    who.must_administer()?;
    blocking(move || {
        let found = sync(&a)?;
        let Some((_, m)) = found.iter().find(|f| f.0 == id) else { return Err(Problem::not_found().into()) };
        a.db.write(|c| Ok(c.execute("DELETE FROM plugin_media WHERE plugin=?1", [&id])?))?;
        let _ = std::fs::remove_dir_all(folder(&a, &id).join("media"));
        visual::forget(&a, &id)?;
        vision::forget(&a, &id)?;
        let p = describe(&a, &id, m)?;
        pass(&a, &id)?;
        Ok(Json(p))
    }).await
}

/// Remove a plugin that is off: its folder, with its program, store and what it made. Of one that answers requests, a copy of what it kept stays in `plugin-copies`
#[utoipa::path(delete, path = "/plugins/{id}", tag = "Plugins", params(("id" = String, Path)), responses((status = 204, description = "Removed")))]
async fn remove(State(a): S, who: Who, Path(id): Path<String>) -> R<axum::http::StatusCode> {
    who.must_administer()?;
    blocking(move || {
        let found = sync(&a)?;
        if !found.iter().any(|f| f.0 == id) { return Err(Problem::not_found().into()) }
        let state: Option<String> = a.db.read(|c| Ok(c.query_row("SELECT state FROM plugins WHERE id=?1", [&id], |r| r.get(0)).optional()?))?;
        if state.as_deref() == Some("on") { return Err(Problem::field("id", "Turn it off first").into()) }
        a.plugins.stop(&id);
        a.serving.while_stopped(&id, || -> Result<()> {
            // What it kept can't be made again, so a copy stays. Without one, nothing is removed.
            for (_, m) in found.iter().filter(|f| f.0 == id) {
                if m.as_ref().map_or(true, |m| m.api.is_some()) && let Some(to) = plugin_api::copy(&a, &id, m.as_ref().map_or("unknown", |m| &m.version), true)? { tracing::info!("what the plugin {id} kept is in {}", to.display()); }
            }
            std::fs::remove_dir_all(folder(&a, &id)).context("removing the plugin's folder")
        })?;
        sources::forget(&a, &id);
        visual::forget(&a, &id)?;
        vision::forget(&a, &id)?;
        sync(&a)?;
        Ok(axum::http::StatusCode::NO_CONTENT)
    }).await
}

// Making ----------------------------------------------------------------------------------------

/// The workers that are running, one per plugin.
#[derive(Default)]
pub struct Running { /** Those that can't start */ pub holds: crate::holds::Holds, all: Mutex<HashMap<String, Arc<Mutex<Worker>>>>, /** Those whose files are being exchanged */ changing: Mutex<HashSet<String>>, changed: Condvar, /** Held while one is installed */ pub installing: Mutex<()> }
impl Running {
    /// None while its files are being exchanged.
    fn get(&self, a: &App, m: &Manifest) -> Result<Option<Arc<Mutex<Worker>>>> {
        let mut all = self.all.lock().unwrap();
        if self.is_changing(&m.id) { return Ok(None) }
        if let Some(w) = all.get(&m.id) { return Ok(Some(w.clone())) }
        let dir = folder(a, &m.id);
        std::fs::create_dir_all(dir.join("work"))?;
        let (program, args) = command(&dir, &m.command)?;
        let w = Arc::new(Mutex::new(Worker::new(&program, &args, &dir.join("work"), limits_of(m))));
        all.insert(m.id.clone(), w.clone());
        Ok(Some(w))
    }
    fn is_changing(&self, id: &str) -> bool { self.changing.lock().unwrap().contains(id) }
    fn wait(&self, id: &str) { let _done = self.changed.wait_while(self.changing.lock().unwrap(), |c| c.contains(id)).unwrap(); }
    /// Does something to a plugin's files while its program is stopped. The job it is doing stops too, and starts again
    /// afterwards with what is there then.
    pub fn while_stopped<T>(&self, id: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
        struct Done<'a>(&'a Running, &'a str);
        impl Drop for Done<'_> { fn drop(&mut self) { self.0.changing.lock().unwrap_or_else(|p| p.into_inner()).remove(self.1); self.0.changed.notify_all(); } }
        self.changing.lock().unwrap().insert(id.into());
        let _done = Done(self, id);
        let had = self.all.lock().unwrap().remove(id);
        if let Some(w) = had { w.lock().unwrap().stop("its files change"); }
        f()
    }
    /// Stops the programs that had nothing to do for this long. One whose lock is held is working.
    pub fn rest_after(&self, idle: Duration) { for w in self.all.lock().unwrap().values() { if let Ok(mut w) = w.try_lock() { w.rest_after(idle); } } }
    #[cfg(test)]
    pub(crate) fn running(&self) -> usize { self.all.lock().unwrap().values().filter(|w| w.lock().unwrap().is_running()).count() }
    /// Forgets a program that couldn't start, so the next try looks for it anew.
    fn forget(&self, id: &str) { self.all.lock().unwrap().remove(id); }
    pub fn stop(&self, id: &str) { if let Some(w) = self.all.lock().unwrap().remove(id) { w.lock().unwrap().stop("turned off"); } }
}

/// Looking through a whole video takes longer than drawing a portrait, and says more.
pub(crate) fn limits_of(m: &Manifest) -> worker::Limits {
    let l = limits();
    if m.permissions.adds.iter().any(|k| [found::MOMENTS, recommend::KIND, visual::KIND, vision::KIND, training::KIND].contains(&k.as_str())) { worker::Limits { deadline: l.deadline * 12, max_line: 1 << 20, max_messages: l.max_messages * 4, ..l } } else { l }
}
#[cfg(not(test))]
pub(crate) fn limits() -> worker::Limits { worker::Limits::default() }
#[cfg(test)]
pub(crate) fn limits() -> worker::Limits {
    worker::Limits { ready: Duration::from_secs(3), idle: Duration::from_millis(1500), grace: Duration::from_millis(300), save: Duration::from_secs(2), deadline: Duration::from_secs(20), max_messages: 1000, starts: 100, ..Default::default() }
}

#[cfg(not(test))]
pub(crate) fn command(dir: &std::path::Path, name: &str) -> Result<(PathBuf, Vec<String>)> {
    let Some(p) = program_in(dir, name, cfg!(windows)) else { bail!("its program {} isn't there", dir.join(name).display()) };
    start_of(&p, dir)
}
/// A plugin's program or setup by the name in its manifest, as this system can start it. Windows knows no scripts without
/// an ending, so there `run` is `run.exe`, `run.py` or `run.cmd`, and `setup.sh` the same way. A Python file may take the place of a
/// script anywhere, so one package can hold what each system needs.
pub(crate) fn program_in(dir: &std::path::Path, name: &str, windows: bool) -> Option<PathBuf> {
    let stem = name.strip_suffix(".sh").unwrap_or(name);
    let named = |end: &str| dir.join(format!("{stem}{end}"));
    let starts = [".exe", ".py", ".cmd"].iter().any(|e| name.ends_with(e));
    let tries = if windows { [starts.then(|| dir.join(name)), Some(named(".exe")), Some(named(".py")), Some(named(".cmd"))] } else { [Some(dir.join(name)), Some(named(".py")), None, None] };
    tries.into_iter().flatten().find(|p| p.is_file())
}
/// How a program is started: Python files with the plugin's own Python, or this computer's where it has none.
pub(crate) fn start_of(program: &std::path::Path, dir: &std::path::Path) -> Result<(PathBuf, Vec<String>)> {
    // Not canonical: following the link of an environment's Python would lead out of the environment.
    let program = std::path::absolute(program)?;
    if program.extension().is_none_or(|e| e != "py") { return Ok((program, vec![])) }
    let own = std::path::absolute(venv_programs(dir).join(format!("python{}", std::env::consts::EXE_SUFFIX)))?;
    let python = if own.exists() { own } else {
        let names = if cfg!(windows) { ["python.exe", "py.exe"] } else { ["python3", "python"] };
        let path = std::env::var_os("PATH").unwrap_or_default();
        std::env::split_paths(&path).flat_map(|d| names.map(|n| d.join(n))).find(|p| p.is_file()).ok_or_else(|| anyhow::anyhow!("it needs Python, which isn't on this computer"))?
    };
    // Windows would read and write in its own old alphabet otherwise, and garble names.
    Ok((python, ["-X", "utf8", "-u"].map(String::from).into_iter().chain([program.to_string_lossy().into_owned()]).collect()))
}
/// Whether what it runs on is there. Alcova sets that up on worker machines only, so here someone has to have done it.
fn set_up(dir: &std::path::Path, m: &Manifest) -> bool { m.runtime.is_none() || m.setup.is_none() || dir.join("venv").exists() }
/// Where a Python environment keeps its programs.
pub(crate) fn venv_programs(dir: &std::path::Path) -> PathBuf { dir.join("venv").join(if cfg!(windows) { "Scripts" } else { "bin" }) }
/// Tests run inside a program of their own, where one of the tests plays the plugin.
#[cfg(test)]
pub(crate) fn command(_: &std::path::Path, _: &str) -> Result<(PathBuf, Vec<String>)> {
    Ok((std::env::current_exe()?, ["plugin_tests::fake_portrait_plugin", "--exact", "--ignored", "--nocapture", "-q"].map(String::from).to_vec()))
}

/// Queues a job for each chosen performer whose clip isn't current. Asking again is the plugin's to answer quickly:
/// it remembers in its store what it found, such as no face in a photo with this hash.
pub fn pass(a: &App, id: &str) -> Result<usize> {
    let row: Option<(String, String, Option<i64>, String)> = a.db.read(|c| Ok(c.query_row("SELECT state,selection,chosen_by,base FROM plugins WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?))?;
    let Some((state, selection, Some(chooser), base)) = row else { return Ok(0) };
    if state != "on" { return Ok(0) }
    let Some(m) = manifest(a, id)? else { return Ok(0) };
    let Some(who) = a.db.read(|c| crate::auth::person(c, chooser, Scope::Read, None))? else { return Ok(0) };
    let s: Selection = serde_json::from_str(&selection).unwrap_or_default();
    let adds = |kind: &str| m.permissions.adds.iter().any(|k| k == kind);
    if adds(crate::better::KIND) { return crate::better::by_itself(a, id, &who, &s) }
    // Only portraits are made without being asked for.
    if !adds(PORTRAIT) { return Ok(0) }
    let mut chosen = crate::performers::every(a, &who, PeopleQuery { photo: Some(true), ..s.query })?;
    if let Some(n) = s.limit { chosen.truncate(n); }
    let n = chosen.len() as i64;
    let mut queued = 0;
    a.db.write(|c| {
        let mut current = c.prepare_cached("SELECT 1 FROM plugin_media m JOIN performers p ON p.id=m.item_id AND p.picture=m.photo WHERE m.item_kind='performer' AND m.item_id=?1 AND m.plugin=?2 AND m.kind=?3 AND m.base=?4")?;
        for (i, p) in chosen.iter().enumerate() {
            if current.exists(params![p, id, PORTRAIT, base])? { continue }
            // The order of the selection is the order of making.
            work::add(c, &work::NewJob { kind: "plugin", item: *p, options: json!({"plugin": id, "kind": PORTRAIT}), priority: 10 + (n - i as i64) * 30 / n.max(1), delay_s: 0 })?;
            queued += 1;
        }
        Ok(())
    })?;
    if queued > 0 { a.work.changed(); }
    Ok(queued)
}

/// A pass for every plugin that is on: after a photo changed, and now and then.
pub fn passes(a: &App) -> Result<()> {
    sync(a)?;
    let on: Vec<String> = a.db.read(|c| Ok(c.prepare("SELECT id FROM plugins WHERE state='on'")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    for id in on { pass(a, &id)?; }
    recommend::passes(a)
}

/// What a browser needs to know before loading it, worked out from the file and not from the plugin.
fn media_type(f: &ClipFacts) -> String {
    let codecs = match f.codec.as_str() {
        "h264" => format!("avc1.{:02x}{:02x}{:02x}", f.avcc[0], f.avcc[1], f.avcc[2]),
        "hevc" => format!("hvc1.{}.4.L{}.B0", f.profile.max(0) + 1, f.level.max(0)),
        "vp9" => format!("vp09.{:02}.{:02}.{:02}", f.profile.max(0), if f.level > 0 { f.level } else { 10 }, f.depth),
        "av1" => format!("av01.{}.{:02}M.{:02}", f.profile.max(0), f.level.max(0), f.depth),
        _ => String::new(),
    };
    format!("video/{}; codecs=\"{codecs}\"", f.container)
}

/// Whether a clip keeps to the rules, for a photo of this size.
pub fn judge(f: &ClipFacts, photo: (i64, i64)) -> Result<(), String> {
    let r = &RULES;
    if !f.written || f.container.is_empty() { return Err("It isn't MP4 or WebM".into()) }
    if f.streams != 1 { return Err("It has more than a video in it, such as sound".into()) }
    let codec_ok = match f.container.as_str() { "mp4" => ["h264", "hevc", "vp9", "av1"].contains(&f.codec.as_str()), _ => ["vp9", "av1"].contains(&f.codec.as_str()) };
    if !codec_ok { return Err(format!("{} in {} isn't one of the codecs a clip may use", f.codec, f.container)) }
    if !f.is420 || !(8..=10).contains(&f.depth) { return Err("Its colours aren't 4:2:0 in 8 or 10 bits".into()) }
    let (long, short) = (f.width.max(f.height), f.width.min(f.height));
    if long < r.sides.0 || long > r.sides.1 || short < 2 || f.width % 2 + f.height % 2 > 0 { return Err(format!("{}×{} isn't even, or its longest side isn't {} to {}", f.width, f.height, r.sides.0, r.sides.1)) }
    let shape = |w: i64, h: i64| w as f64 / h.max(1) as f64;
    if photo.0 > 0 && photo.1 > 0 && (shape(f.width, f.height) / shape(photo.0, photo.1) - 1.0).abs() > r.shape { return Err("Its shape isn't the photo's".into()) }
    if !(r.seconds.0..=r.seconds.1).contains(&f.duration) { return Err(format!("It is {:.1} seconds long, not {} to {}", f.duration, r.seconds.0, r.seconds.1)) }
    if !(r.fps.0 - 0.01..=r.fps.1 + 0.01).contains(&f.fps) { return Err(format!("It has {:.1} frames a second, not {} to {}", f.fps, r.fps.0, r.fps.1)) }
    if (f.frames as f64) < f.duration * f.fps * 0.9 { return Err("Some of its frames couldn't be read".into()) }
    Ok(())
}

/// Runs the plugin for one performer and keeps what it returns, if it keeps to the rules.
// Kinds ------------------------------------------------------------------------------------------
//
// A kind says what a job of it needs and how its result is checked and kept. Jobs run here or on a worker elsewhere
// through the same two steps, so neither knows any kind. See docs/v1/workers.md.

/// A job ready to run, wherever. None when there is nothing to do: the plugin is off, or what it made is current.
pub struct Prepared {
    pub plugin: String, pub m: Manifest,
    /// The plugin's input besides its files and folders
    pub fields: Map<String, Value>,
    /// The files it reads, by name: the path here, and the hash a worker fetches it by
    pub files: Vec<Input>,
    pub settings: Value,
    /// What the kind needs to take the result, kept with the job meanwhile
    pub ctx: Value,
}
pub struct Input { pub name: String, pub path: PathBuf, pub hash: String, pub bytes: u64 }
/// The most a result's files may take in all, by kind.
pub fn most_bytes(kind: &str) -> u64 { match kind { PORTRAIT => RULES.most_bytes, better::KIND => better::MOST_BYTES, visual::KIND => visual::MOST_BYTES, _ => 0 } }
pub fn kind_plugin(options: &Value) -> String { options["plugin"].as_str().unwrap_or_default().to_string() }
pub fn kind_of(options: &Value) -> &str { options["kind"].as_str().unwrap_or(PORTRAIT) }

pub fn prepare(a: &App, item: i64, options: &Value) -> Result<Option<Prepared>> {
    match kind_of(options) { PORTRAIT => portrait_job(a, item, options), better::KIND => better::job(a, item, options), found::MOMENTS => found::job(a, item, options), visual::KIND => visual::job(a, item, options), vision::KIND => vision::job(a, item, options), recommend::KIND => recommend::job(a, item, options), trial::KIND => trial::job(a, options), training::KIND => training::job(a, options), k => bail!("Alcova doesn't know the kind {k}") }
}
/// Takes a result, from here or elsewhere: `dir` holds the files it names. An error is the job's failure.
pub fn accept(a: &App, plugin: &str, item: i64, kind: &str, ctx: &Value, result: &Value, dir: &std::path::Path) -> Result<()> {
    match kind { PORTRAIT => portrait_result(a, plugin, item, ctx, result, dir), better::KIND => better::result(a, plugin, item, ctx, result, dir), found::MOMENTS => found::result(a, plugin, item, ctx, result), visual::KIND if !ctx["points"].is_null() => crate::visual_points::result(a, item, ctx, result, dir), visual::KIND => visual::result(a, plugin, item, ctx, result, dir), vision::KIND => vision::result(a, plugin, ctx, result), recommend::KIND => recommend::result(a, plugin, item, ctx, result, dir), trial::KIND => trial::result(a, plugin, result), training::KIND => training::result(result), k => bail!("Alcova doesn't know the kind {k}") }
}

/// A plugin that is on and does this kind of work: its manifest, fingerprint and settings.
pub fn working(a: &App, id: &str, kind: &str) -> Result<Option<(Manifest, String, Value)>> {
    let Some(m) = manifest(a, id)? else { return Ok(None) };
    let row: Option<(String, String, String)> = a.db.read(|c| Ok(c.query_row("SELECT state,base,settings FROM plugins WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?))?;
    let Some((state, base, chosen)) = row else { return Ok(None) };
    if state != "on" || !(m.permissions.adds.iter().any(|k| k == kind) || kind == trial::KIND && m.trial) { return Ok(None) }
    let settings = Value::Object(settings_of(&m, &serde_json::from_str(&chosen).unwrap_or_default()));
    Ok(Some((m, base, settings)))
}

fn portrait_job(a: &App, performer: i64, options: &Value) -> Result<Option<Prepared>> {
    let id = kind_plugin(options);
    let Some((m, base, settings)) = working(a, &id, PORTRAIT)? else { return Ok(None) };
    let photo: Option<(String, i64, i64)> = a.db.read(|c| Ok(c.query_row("SELECT p.picture,coalesce(x.width,0),coalesce(x.height,0) FROM performers p LEFT JOIN pictures x ON x.hash=p.picture WHERE p.id=?1 AND p.picture IS NOT NULL", [performer], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?))?;
    let Some((photo, pw, ph)) = photo else { return Ok(None) };
    let current = a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM plugin_media WHERE item_kind='performer' AND item_id=?1 AND plugin=?2 AND kind=?3 AND photo=?4 AND base=?5")?.exists(params![performer, id, PORTRAIT, photo, base])?))?;
    if current { return Ok(None) }
    let Some(original) = crate::stash_pictures::original(a, &photo) else { return Ok(None) };
    let Ok(meta) = std::fs::metadata(&original) else { return Ok(None) };
    let fields = json!({"kind": PORTRAIT, "photo_hash": photo}).as_object().cloned().unwrap_or_default();
    // A picture is kept under the hash of its bytes already.
    let files = vec![Input { name: "photo".into(), path: original, hash: photo.clone(), bytes: meta.len() }];
    Ok(Some(Prepared { plugin: id, m, fields, files, settings, ctx: json!({"photo": photo, "base": base, "size": [pw, ph]}) }))
}
fn portrait_result(a: &App, id: &str, performer: i64, ctx: &Value, result: &Value, dir: &std::path::Path) -> Result<()> {
    let (photo, base) = (ctx["photo"].as_str().unwrap_or_default(), ctx["base"].as_str().unwrap_or_default());
    let size = (ctx["size"][0].as_i64().unwrap_or(0), ctx["size"][1].as_i64().unwrap_or(0));
    keep(a, id, performer, photo, size, base, dir, result)
}

pub fn make(a: &App, job: i64, item: i64, options: &Value) -> Result<()> {
    a.plugins.wait(&kind_plugin(options));
    let Some(Prepared { plugin: id, m, fields, files, settings, ctx }) = prepare(a, item, options)? else { return Ok(()) };
    let dir = folder(a, &id);
    std::fs::create_dir_all(dir.join("store"))?;
    let cant = |why: String, last: Option<String>, missing: bool| crate::holds::CantStart { why, last, missing, worker: None };
    if !set_up(&dir, &m) { return Err(cant(format!("It needs {}, which isn't set up for it here", m.runtime.as_deref().unwrap_or_default().replace("python-", "Python ")), None, true).into()) }
    let Some(w) = a.plugins.get(a, &m).map_err(|e| cant(format!("{e:#}"), None, true))? else { return make(a, job, item, options) };
    let mut w = w.lock().unwrap();
    let out = dir.join("work").join(w.next_job());
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out)?;
    let mut input = fields;
    for f in &files { input.insert(f.name.clone(), json!(std::fs::canonicalize(&f.path)?)); }
    input.insert("out".into(), json!(std::fs::canonicalize(&out)?));
    let lists = kind_of(options) == recommend::KIND;
    // What it keeps about a person is apart, so it can go when they say so.
    let store = if lists { recommend::store(a, &id, item) } else { dir.join("store") };
    if lists {
        std::fs::create_dir_all(&store)?;
        let Some(p) = a.db.read(|c| crate::auth::person(c, item, Scope::Read, None))? else { return Ok(()) };
        recommend::snapshot(a, &p.viewer, ctx["at"].as_i64().unwrap_or(0), &out.join("library.sqlite"))?;
        input.insert("library".into(), json!(std::fs::canonicalize(out.join("library.sqlite"))?));
    }
    input.insert("store".into(), json!(std::fs::canonicalize(&store)?));
    let input = Value::Object(input);
    // Turned off while it works: the job is cancelled at its next step.
    let on = |a: &App| !a.plugins.is_changing(&id) && a.db.read(|c| Ok(c.query_row("SELECT state='on' FROM plugins WHERE id=?1", [&id], |r| r.get::<_, bool>(0)).optional()?)).ok().flatten().unwrap_or(false) && (!lists || recommend::agreed(a, &id, item));
    let mut shown: Option<std::time::Instant> = None;
    // Training makes way for other work, which is looked for at most once a second.
    let trains = (kind_of(options) == training::KIND).then(|| (w.pause.clone(), std::time::Instant::now()));
    let mut looked = std::time::Instant::now();
    // Stopped while it got ready, or while the plugin was busy with another.
    if stopped(a, job) { let _ = std::fs::remove_dir_all(&out); return Ok(()) }
    let status = w.run(input, &settings, &mut |s| {
        // A picture costs decoding: at most a few a second, and one that can't be used is only logged.
        let glimpse = s.picture.filter(|_| shown.is_none_or(|t| t.elapsed() >= GLIMPSE_EVERY)).and_then(|name| {
            shown = Some(std::time::Instant::now());
            glimpse(&out, name).inspect_err(|e| tracing::info!("plugin {id} showed a picture that wasn't used: {e:#}")).ok()
        });
        if let Some(n) = a.work.now.lock().unwrap().get_mut(&job) {
            n.far(s.done);
            if let Some(note) = s.note { n.say(note); }
            if let Some(webp) = glimpse { n.glimpse = Some(Arc::new(work::Glimpse { webp, n: n.glimpse.as_ref().map_or(1, |g| g.n + 1) })) }
        }
        if let Some(t) = s.tracks && kind_of(options) == found::MOMENTS { crate::tracks::so_far(a, job, item, t); }
        // Pages look again for what they show; a bare number they read with the next look.
        if s.note.is_some() || s.picture.is_some() { let _ = a.work.events.send(work::Event::Work); }
        if let Some((pause, began)) = &trains && looked.elapsed() >= LOOK_EVERY {
            looked = std::time::Instant::now();
            if began.elapsed().as_secs() as i64 >= training::TURN_S || work::others_wait(a) { pause.store(true, std::sync::atomic::Ordering::Relaxed); }
        }
        !stopped(a, job) && on(a)
    });
    let last = if let Status::Unavailable(_) = &status { w.last_words() } else { None };
    drop(w);
    // Also if it was done before it heard: what it found before stays.
    if stopped(a, job) { let _ = std::fs::remove_dir_all(&out); return Ok(()) }
    if matches!(status, Status::Cancelled) && a.plugins.is_changing(&id) { let _ = std::fs::remove_dir_all(&out); return make(a, job, item, options) }
    if let Status::Unavailable(why) = status { let _ = std::fs::remove_dir_all(&out); a.plugins.forget(&id); return Err(cant(why, last, false).into()) }
    a.plugins.holds.started(&id, None);
    let kept = match status {
        Status::Done(v) => accept(a, &id, item, kind_of(options), &ctx, &v, &out),
        Status::Failed(e) | Status::Unavailable(e) => Err(anyhow!("{e}")),
        Status::TimedOut(e) => Err(anyhow!("{e}")),
        Status::Cancelled => Err(anyhow!("It was cancelled")),
    };
    let _ = std::fs::remove_dir_all(&out);
    if let Err(e) = &kept && lists { recommend::failed(a, &id, item, &format!("{e:#}"))?; }
    kept
}

/// How often training looks whether something else waits.
const LOOK_EVERY: Duration = if cfg!(test) { Duration::ZERO } else { Duration::from_secs(1) };
/// How often a worker's progress picture is taken, and how large its file may be.
const GLIMPSE_EVERY: Duration = Duration::from_millis(300);
const GLIMPSE_BYTES: u64 = 8 << 20;
fn glimpse(out: &std::path::Path, name: &str) -> Result<Vec<u8>> {
    if !plain_name(name) { bail!("{} isn't a file name in its job's folder", name.chars().take(60).collect::<String>()) }
    let file = out.join(name);
    let bytes = std::fs::metadata(&file).map_err(|_| anyhow!("{name} isn't there"))?.len();
    if bytes > GLIMPSE_BYTES { bail!("{name} is {} MB, more than {}", bytes >> 20, GLIMPSE_BYTES >> 20) }
    crate::pictures::glimpse(&std::fs::read(&file)?).map_err(|e| anyhow!("{name} isn't a picture: {e}"))
}

/// A plugin that is on and makes something people see, for marking the settings that need it.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq)]
pub struct Maker {
    /// What it makes
    #[schema(example = "portrait-clip")] pub kind: String,
    #[schema(example = "moving-portraits")] pub plugin: String,
    #[schema(example = "Moving portraits")] pub name: String,
}
/// A plugin that is on, for a list of them
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq)]
pub struct MyPlugin {
    #[schema(example = "example-search")] pub id: String,
    #[schema(example = "Example search")] pub name: String,
    /// What it is for, in a few words, if it says so
    #[schema(example = "Find moments that look like the ones you choose")] pub about: Option<String>,
    /// None if it named none
    pub icon: Option<screens::Icon>,
    /// Whether the TV app shows it
    pub tv: bool,
}
/// What a plugin is called.
pub fn called(a: &App, id: &str) -> String {
    std::fs::read_to_string(folder(a, id).join("plugin.toml")).ok().and_then(|t| parse_manifest(&t).ok()).map_or_else(|| id.into(), |m| m.name)
}
/// Whether a plugin is on and was granted this.
pub fn adds(a: &App, id: &str, kind: &str) -> Result<bool> {
    a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM plugins WHERE id=?1 AND state='on' AND EXISTS(SELECT 1 FROM json_each(granted,'$.adds') WHERE value=?2)")?.exists([id, kind])?))
}
/// Whether a plugin is on and may read this.
pub fn may_read(a: &App, id: &str, what: &str) -> Result<bool> {
    a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM plugins WHERE id=?1 AND state='on' AND EXISTS(SELECT 1 FROM json_each(granted,'$.reads') WHERE value=?2)")?.exists([id, what])?))
}
/// What plugins that are on make, and their interactive pages.
pub fn makers(a: &App) -> Result<(Vec<Maker>, Vec<screens::MyScreen>, Vec<MyPlugin>)> {
    let on: Vec<String> = a.db.read(|c| Ok(c.prepare_cached("SELECT id FROM plugins WHERE state='on' ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    if on.is_empty() { return Ok((vec![], vec![], vec![])) }
    let (mut all, mut plugins) = (vec![], vec![]);
    let found = sync(a)?;
    let screens = screens::mine(a, &found, &on);
    for (id, m) in found {
        let Ok(m) = m else { continue };
        if !on.contains(&id) { continue }
        all.extend(m.permissions.adds.iter().map(|k| Maker { kind: k.clone(), plugin: id.clone(), name: m.name.clone() }));
        plugins.push(MyPlugin { id, name: m.name, about: m.about, icon: m.icon, tv: m.tv });
    }
    Ok((all, screens, plugins))
}

fn keep(a: &App, id: &str, performer: i64, photo: &str, size: (i64, i64), base: &str, out: &std::path::Path, result: &Value) -> Result<()> {
    let forget = |a: &App| a.db.write(|c| Ok(c.execute("DELETE FROM plugin_media WHERE item_kind='performer' AND item_id=?1 AND plugin=?2 AND kind=?3", params![performer, id, PORTRAIT])?));
    // Nothing for this one, such as no face found: the photo stays.
    if result["media"].is_null() { forget(a)?; return Ok(()) }
    let name = result["media"]["file"].as_str().filter(|n| plain_name(n)).ok_or_else(|| anyhow!("Its result named no file in its folder"))?;
    let file = out.join(name);
    let bytes = std::fs::metadata(&file).map_err(|_| anyhow!("The file {name} it named isn't there"))?.len();
    if bytes > RULES.most_bytes { bail!("Its clip is {} KB, more than {} KB", bytes / 1024, RULES.most_bytes / 1024) }
    let clean = out.join("checked.part");
    let mut facts = None;
    let most_frames = (RULES.seconds.1 * RULES.fps.1) as usize + 10;
    media::ask(&Question::Clip { path: file.clone(), out: clean.clone(), most_frames }, Duration::from_secs(30), |f: ClipFacts| { facts = Some(f); Ok(()) })
        .map_err(|e| anyhow!("Its clip couldn't be read: {e:#}"))?;
    let f = facts.ok_or_else(|| anyhow!("Its clip couldn't be read"))?;
    judge(&f, size).map_err(|e| anyhow!("Its clip was refused: {e}"))?;
    let hash = {
        use md5::Digest;
        let b = std::fs::read(&clean)?;
        md5::Md5::digest(&b).iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    let to = folder(a, id).join("media").join(&hash[..2]).join(format!("{hash}.{}", f.container));
    std::fs::create_dir_all(to.parent().context("no folder")?)?;
    std::fs::rename(&clean, &to)?;
    let kept = std::fs::metadata(&to)?.len();
    a.db.write(|c| {
        c.execute("INSERT OR REPLACE INTO plugin_media VALUES('performer',?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![performer, id, PORTRAIT, photo, base, hash, media_type(&f), kept as i64, f.width, f.height, (f.duration * 1000.0).round() as i64, now()])?;
        Ok(())
    })?;
    Ok(())
}

// Showing ---------------------------------------------------------------------------------------

/// A clip to play where the photo is.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq)]
pub struct Clip {
    /// Where to load it. It never changes, so keep it
    #[schema(example = "/api/v1/performers/12/clip/9e107d9d372bb6826bd81d3542a419d6")] pub src: String,
    /// Its type with the codec, for `canPlayType`
    #[schema(example = "video/mp4; codecs=\"avc1.64001e\"")] pub r#type: String,
}

/// The current clips of these performers, from plugins that are on. Who may see them is the caller's to know.
pub fn clips(c: &Connection, performers: &[i64]) -> Result<HashMap<i64, Clip>> {
    if performers.is_empty() { return Ok(HashMap::new()) }
    let ids = performers.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",");
    let mut q = c.prepare(&format!("SELECT m.item_id,m.hash,m.type FROM plugin_media m JOIN plugins g ON g.id=m.plugin AND g.state='on' AND g.base=m.base
        JOIN performers p ON p.id=m.item_id AND p.picture=m.photo WHERE m.item_kind='performer' AND m.kind='{PORTRAIT}' AND m.item_id IN ({ids})"))?;
    let rows = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?.into_iter().map(|(p, h, t)| (p, Clip { src: format!("/api/v1/performers/{p}/clip/{h}"), r#type: t })).collect())
}

/// A performer's moving portrait, made by a plugin
#[utoipa::path(get, path = "/performers/{id}/clip/{hash}", tag = "Performers", params(("id" = i64, Path), ("hash" = String, Path)), responses((status = 200, description = "The clip. It never changes, so keep it", content_type = "video/mp4")))]
async fn clip(State(a): S, who: Who, Path((id, hash)): Path<(i64, String)>, req: Request) -> R<axum::response::Response> {
    if hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) { return Err(Problem::not_found()) }
    let p = blocking(move || {
        a.db.read(|c| {
            // The photo's rule: a performer you can't see doesn't exist, and nor does their clip.
            found(a.index.name(c, &who.viewer, "performers", id))?;
            let row: Option<(String, String)> = c.query_row("SELECT m.plugin,m.type FROM plugin_media m JOIN plugins g ON g.id=m.plugin AND g.state='on' AND g.base=m.base
                JOIN performers p ON p.id=m.item_id AND p.picture=m.photo WHERE m.item_kind='performer' AND m.item_id=?1 AND m.hash=?2", params![id, hash], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            let (plugin, kind) = found(row)?;
            let webm = kind.starts_with("video/webm");
            Ok((folder(&a, &plugin).join("media").join(&hash[..2]).join(format!("{hash}.{}", if webm { "webm" } else { "mp4" })), webm))
        })
    }).await?;
    send(p.0, Some(if p.1 { "video/webm" } else { "video/mp4" }), req, "private, max-age=31536000, immutable").await
}
