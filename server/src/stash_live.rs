//! The connection to a Stash: where it is, its key (kept in `secrets.toml`, never shown), how its folders are called here,
//! and its first copy, which runs as a background job. Stash is only read.
use crate::api::{S, blocking, named};
use crate::auth::Who;
use crate::problem::{Json, Problem, R};
use crate::stash_copy::{self, Copying};
use crate::{App, db, services, stash};
use anyhow::{Context, Result, ensure};
use axum::{extract::State, http::StatusCode};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> {
    OpenApiRouter::new().routes(routes!(connection, connect_stash)).routes(routes!(forget_key)).routes(routes!(preview)).routes(routes!(find_pictures)).routes(routes!(read_ahead)).routes(routes!(start, cancel)).routes(routes!(choose_then)).routes(routes!(services_there, bring_services))
        .routes(routes!(sync_settings, sync_now)).routes(routes!(choices, choose)).routes(routes!(gone))
        .routes(routes!(send_preview)).routes(routes!(send_settings)).routes(routes!(before_leaving, leave, stay))
}

fn stash_endpoint(address: &str) -> R<String> {
    let address = address.trim();
    let (scheme, rest) = address.split_once("://").unwrap_or(("http", address));
    let authority = rest.split('/').next().unwrap_or_default();
    let mut url = url::Url::parse(&format!("{scheme}://{rest}")).ok().filter(|u| {
        let local = match u.host() {
            Some(url::Host::Ipv4(ip)) => ip.is_loopback() || ip.is_private(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback() || ip.is_unique_local(),
            Some(url::Host::Domain(host)) => !host.contains('.') || host.ends_with(".local") || host.ends_with(".lan"),
            _ => false,
        };
        !authority.is_empty() && !authority.ends_with(':') && !address.contains('\\') && u.host().is_some() && u.username().is_empty() && u.password().is_none() && u.query().is_none() && u.fragment().is_none()
            && (u.scheme() == "https" || u.scheme() == "http" && local)
    }).ok_or_else(|| Problem::field("address", "Use an HTTPS address or a local address, without credentials or a query"))?;
    // URL parsing removes explicit :80 and :443. Keep them when supplied.
    if !authority.rsplit(']').next().unwrap_or_default().contains(':') {
        url.set_port(Some(9999)).map_err(|_| Problem::field("address", "Check the port"))?;
    }
    let base = url.as_str().trim_end_matches('/');
    Ok(format!("{}/graphql", base.strip_suffix("/graphql").unwrap_or(base)))
}

#[test]
fn stash_addresses_keep_explicit_ports_and_proxy_paths() {
    for (input, expected) in [
        (" 127.0.0.1 ", "http://127.0.0.1:9999/graphql"),
        ("stash:1234/base/", "http://stash:1234/base/graphql"),
        ("http://[::1]/graphql/", "http://[::1]:9999/graphql"),
        ("https://stash.example", "https://stash.example:9999/graphql"),
        ("https://stash.example:443/base", "https://stash.example/base/graphql"),
        ("localhost:80", "http://localhost/graphql"),
    ] { assert_eq!(stash_endpoint(input).unwrap(), expected); }
    for bad in ["", "http://", "ftp://localhost", "localhost:", "host.example", "localhost?key=x", "user:pass@localhost"] {
        assert!(stash_endpoint(bad).is_err());
    }
}

/// Asks one Stash, with its key if it has one. Pictures are only read from the same address.
/// Whether the job that asks was stopped.
pub type Stop = Arc<dyn Fn() -> bool + Send + Sync>;
#[derive(Clone)]
pub struct Stash { endpoint: url::Url, key: String, http: ureq::Agent, slow: ureq::Agent, quick: ureq::Agent, pub stop: Option<Stop> }
impl Stash {
    pub fn new(address: &str, key: &str) -> Result<Self> {
        let endpoint = url::Url::parse(&stash_endpoint(address)?)?;
        let key = key.trim();
        if key.len() >= 4000 || !key.bytes().all(|b| b.is_ascii_graphic()) { return Err(Problem::field("key", "Check the API key").into()); }
        let http = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(if cfg!(test) { 15 } else { 300 }))).max_redirects(0).build().new_agent();
        // Making a backup of a large library and downloading it take as long as they take, as long as Stash answers.
        let slow = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(30))).timeout_recv_response(Some(Duration::from_secs(if cfg!(test) { 30 } else { 3 * 3600 }))).max_redirects(0).build().new_agent();
        // One item read or written: an answer that takes longer counts as lost, and is checked again next time.
        let quick = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(if cfg!(test) { 2 } else { 60 }))).max_redirects(0).build().new_agent();
        Ok(Stash { endpoint, key: key.into(), http, slow, quick, stop: None })
    }
    pub fn ask(&self, query: &str, variables: Value) -> Result<Value> { self.ask_on(&self.http, query, variables) }
    /// For what Stash takes long to answer, such as making a backup.
    pub fn ask_slowly(&self, query: &str, variables: Value) -> Result<Value> {
        let Some(stop) = &self.stop else { return self.ask_on(&self.slow, query, variables) };
        // Stash says nothing until it is done, so the question waits apart and can be left behind.
        let (tell, hear) = std::sync::mpsc::channel();
        let (s, q) = (Stash { stop: None, ..self.clone() }, query.to_string());
        std::thread::spawn(move || { let _ = tell.send(s.ask_on(&s.slow, &q, variables)); });
        loop {
            match hear.recv_timeout(Duration::from_millis(250)) {
                Ok(r) => return r,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => ensure!(!stop(), "stopped"),
                Err(e) => return Err(e.into()),
            }
        }
    }
    fn go_on(&self) -> Result<()> { ensure!(!self.stop.as_ref().is_some_and(|s| s()), "stopped"); Ok(()) }
    fn ask_on(&self, http: &ureq::Agent, query: &str, variables: Value) -> Result<Value> {
        self.go_on()?;
        let mut req = http.post(self.endpoint.as_str()).config().http_status_as_error(false).build();
        if !self.key.is_empty() { req = req.header("ApiKey", &self.key); }
        let mut response = req.send_json(json!({"query": query, "variables": variables}))
            .map_err(|_| Problem::field("address", "Alcova couldn’t reach Stash. Check the address and port."))?;
        let invalid = || Problem::field("address", "Stash didn’t answer as expected. Check the address and API key.");
        if matches!(response.status().as_u16(), 401 | 403) { return Err(Problem::field("key", "Stash didn’t accept the API key").into()); }
        if !response.status().is_success() { return Err(invalid().into()); }
        let reply: Value = response.body_mut().with_config().limit(500_000_000).read_json().map_err(|_| invalid())?;
        if let Some(e) = reply["errors"].get(0) {
            // Stash says so in words when the key is wrong or missing.
            let m = e["message"].as_str().unwrap_or_default().to_lowercase();
            if m.contains("authori") || m.contains("authenti") { return Err(Problem::field("key", "Stash didn’t accept the API key").into()); }
            return Err(Problem::field("address", format!("Stash said: {}", e["message"].as_str().unwrap_or("something went wrong"))).into());
        }
        Ok(reply)
    }
    /// For sending: tells a refused key, a refusal and a lost answer apart, since each is handled differently.
    pub fn try_ask(&self, query: &str, variables: Value) -> Result<Value, Failure> {
        let req = self.quick.post(self.endpoint.as_str()).config().http_status_as_error(false).build();
        let req = if self.key.is_empty() { req } else { req.header("ApiKey", &self.key) };
        let mut response = req.send_json(json!({"query": query, "variables": variables})).map_err(|e| Failure::Lost(e.to_string()))?;
        if matches!(response.status().as_u16(), 401 | 403) { return Err(Failure::Key); }
        if !response.status().is_success() { return Err(Failure::Lost(format!("Stash answered {}", response.status()))); }
        let reply: Value = response.body_mut().read_json().map_err(|e| Failure::Lost(e.to_string()))?;
        if let Some(e) = reply["errors"].get(0) {
            let m = e["message"].as_str().unwrap_or("something went wrong").to_string();
            if m.to_lowercase().contains("authori") || m.to_lowercase().contains("authenti") { return Err(Failure::Key); }
            return Err(Failure::Refused(m));
        }
        Ok(reply["data"].clone())
    }
    /// An address Stash gave, made to point at Stash itself whatever host it named.
    fn here(&self, at: &str) -> Result<url::Url> {
        let given = self.endpoint.join(at)?;
        let mut u = self.endpoint.clone();
        u.set_path(given.path());
        u.set_query(given.query());
        Ok(u)
    }
    /// Downloads a file Stash made, such as a backup, saying how far it got in bytes.
    pub fn download(&self, at: &str, to: &std::path::Path, progress: &dyn Fn(u64, u64)) -> Result<()> {
        let u = self.here(at)?;
        let mut req = self.slow.get(u.as_str()).config().http_status_as_error(false).build();
        if !self.key.is_empty() { req = req.header("ApiKey", &self.key); }
        let mut r = req.call().context("downloading from Stash")?;
        ensure!(r.status().is_success(), "Stash answered {} to the download", r.status());
        let of: u64 = r.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0);
        let mut from = r.body_mut().with_config().limit(u64::MAX).reader();
        let mut out = std::io::BufWriter::new(std::fs::File::create(to)?);
        let (mut buf, mut done, mut said) = (vec![0u8; 1 << 16], 0u64, 0u64);
        loop {
            let n = std::io::Read::read(&mut from, &mut buf)?;
            if n == 0 { break; }
            std::io::Write::write_all(&mut out, &buf[..n])?;
            done += n as u64;
            if done - said >= 4 << 20 { self.go_on()?; said = done; progress(done, of); }
        }
        std::io::Write::flush(&mut out)?;
        ensure!(of == 0 || done == of, "the download from Stash stopped early");
        progress(done, of.max(done));
        Ok(())
    }
    /// A picture at an address Stash gave, only ever from Stash itself. None for one Stash doesn't have.
    pub fn picture(&self, at: &str) -> Result<Option<Vec<u8>>> {
        self.go_on()?;
        let u = self.here(at)?;
        let mut req = self.http.get(u.as_str()).config().http_status_as_error(false).build();
        if !self.key.is_empty() { req = req.header("ApiKey", &self.key); }
        let mut r = req.call().with_context(|| format!("reading a picture from Stash at {}", u.path()))?;
        let kind = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        // What Stash made up for something without a picture is a drawing. A refusal isn't the same as having none.
        if r.status() == 404 || r.status().is_success() && kind.contains("svg") { return Ok(None); }
        ensure!(r.status().is_success() && kind.starts_with("image/"), "Stash answered {} instead of a picture", r.status());
        Ok(Some(r.body_mut().with_config().limit(64 << 20).read_to_vec()?))
    }
}

/// How a Stash folder is called here, and whether its scenes come along.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
pub struct Mapping { /** The folder as Stash calls it */ pub stash: String, /** The same folder on this computer */ pub here: String, /** Copy what is in it */ #[serde(default = "yes")] pub copy: bool }
fn yes() -> bool { true }

/// The connection as it is kept in the database. The key is in `secrets.toml`.
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Saved {
    /// Names this Stash in the links of each item, which stay when its address changes.
    pub id: String,
    pub address: Option<String>, pub database: Option<String>, pub pictures: Option<String>,
    /// Stash's `generated` folder here.
    #[serde(default)] pub generated: Option<String>,
    #[serde(default)] pub folders: Vec<Mapping>, #[serde(default)] pub library: String, #[serde(default)] pub leave: Vec<String>,
    /// Who copied, and the libraries they could see then: a sync brings what it brings for them.
    #[serde(default)] pub owner: Option<i64>, #[serde(default)] pub libraries: Option<Vec<i64>>,
    /// Keep copies of its pictures from the start. A connection from before this could be chosen does.
    #[serde(default = "yes")] pub own_pictures: bool,
    #[serde(default)] pub sync: crate::stash_sync::Every,
    /// What happens once the copy is done.
    #[serde(default)] pub then: Option<Then>,
    /// Nothing was in Alcova when the copy began, so all of it is as in Stash.
    #[serde(default)] pub fresh: bool,
    /// Sending what changes here back to Stash: off until someone turns it on, after a dry run.
    #[serde(default)] pub send: crate::stash_send::Sending,
    /// Alcova is the only home now: nothing is read from or sent to this Stash until it is connected again.
    #[serde(default)] pub left: Option<crate::stash_leave::Left>,
}
impl Saved {
    /// Stash's database, if this program may read it.
    pub fn readable_database(&self) -> Option<PathBuf> { self.database.as_ref().map(PathBuf::from).filter(|p| std::fs::File::open(p).is_ok()) }
    /// Where Stash's `blobs` folder is, whether it can be read now or not.
    pub fn pictures_place(&self) -> Option<PathBuf> { self.pictures.as_ref().map(PathBuf::from).or_else(|| self.pictures_folder()) }
    /// Stash's `blobs` folder: the one given, or the one beside its database.
    pub fn pictures_folder(&self) -> Option<PathBuf> {
        self.pictures.as_ref().map(PathBuf::from).or_else(|| Some(PathBuf::from(self.database.as_ref()?).parent()?.join("blobs"))).filter(|p| p.is_dir())
    }
    pub fn map(&self) -> Vec<(String, String)> { self.folders.iter().filter(|f| f.stash != f.here && !f.here.trim().is_empty()).map(|f| (f.stash.clone(), f.here.clone())).collect() }
}
/// How the two live on once Stash is copied.
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Then { /** Changes in Stash come here */ Follow, /** Changes go both ways */ Both, /** Alcova stands on its own */ Move }
/// Why a question for sending wasn't answered.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure { /** Stash refused the key */ Key, /** Stash said no, in these words */ Refused(String), /** No answer, or not one that can be read: it may or may not have happened */ Lost(String) }
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self { Failure::Key => f.write_str("Stash didn’t accept the API key"), Failure::Refused(m) => write!(f, "Stash said: {m}"), Failure::Lost(m) => write!(f, "No answer from Stash: {m}") }
    }
}
pub fn connect(a: &App, s: &Saved) -> Result<Stash> {
    let address = s.address.as_deref().context("Stash's address is needed to read it through its web API")?;
    Stash::new(address, &services::stash_key(a)?.unwrap_or_default())
}

#[derive(Serialize, ToSchema)]
struct StashConnection {
    address: Option<String>, /** Stash's database file, when Alcova can read it */ database: Option<String>, /** Stash's `blobs` folder */ pictures: Option<String>,
    /** Stash's `generated` folder. Previews and timeline pictures it made are shown from there, and only the others are made */ generated: Option<String>,
    /** The key itself is never told */ has_key: bool,
    /** `file`: read from Stash's database file. `download`: Stash makes a backup of its database and Alcova downloads it, or reads it through the web API if Stash can't */ route: Option<String>,
    folders: Vec<Mapping>, library: String, /** Text in tags' descriptions that leaves them behind */ leave: Vec<String>,
    /** The copy that runs, or the last one */ copy: Option<Copying>,
    /** What happens once the copy is done, as chosen when it started */ then: Option<Then>,
    /** The copy in place, for `/runs/{id}/undo` */ copied: Option<i64>,
    /** Covers and photos that came from Stash, once it is copied */ own: Option<crate::stash_pictures::StashPictures>,
    /** Keeping in step, once Stash is copied */ sync: Option<crate::stash_sync::SyncState>,
    /** Alcova may show previews and pictures from Stash's `generated` folder, also without a copy: a library moved from Stash's database file does */ uses_folder: bool,
    /** Moving for good, while it runs or if it stopped */ leaving: Option<crate::stash_leave::Leaving>,
    /** Alcova is the only home now. Connect again to go back to keeping in step */ left: Option<crate::stash_leave::Left>,
}
fn current(a: &App) -> Result<StashConnection> {
    let s: Saved = a.db.setting("stash")?.unwrap_or_default();
    let copied = if s.id.is_empty() { None } else { a.db.read(|c| stash_copy::copied(c, &s.id))? };
    let route = if s.readable_database().is_some() { Some("file") } else if s.address.is_some() { Some("download") } else { None };
    let sync = if copied.is_some() && s.left.is_none() { Some(crate::stash_sync::state(a, &s)?) } else { None };
    let own = if copied.is_some() && s.left.is_none() { Some(crate::stash_pictures::state(a, &s)?) } else { None };
    Ok(StashConnection { generated: a.generated().map(|g| g.display().to_string()), own, then: s.then, has_key: services::stash_key(a)?.is_some(), route: route.map(String::from), copy: stash_copy::state(a)?, copied, sync, uses_folder: a.config.stash_generated.is_some(), leaving: crate::stash_leave::state(a)?, left: s.left,
        library: if s.library.is_empty() { "Stash".into() } else { s.library }, address: s.address, database: s.database, pictures: s.pictures, folders: s.folders, leave: s.leave })
}

/// The connected Stash, if there is one, and how its copy goes
#[utoipa::path(get, path = "/stash", tag = "Server", responses((status = 200, body = StashConnection)))]
async fn connection(State(a): S, who: Who) -> R<Json<StashConnection>> {
    who.must_administer()?;
    blocking(move || Ok(Json(current(&a)?))).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"address": "stash.local:9999", "key": "…"}))]
struct ConnectStash {
    /** Where Stash answers. Needed unless Alcova reads Stash's database file */ #[serde(default)] address: Option<String>,
    /** Stash's API key. Kept as it is if left out */ #[serde(default)] key: Option<String>,
    /** Stash's database file, read instead of the web API when Alcova may read it */ #[serde(default)] database: Option<String>,
    /** Stash's `blobs` folder, if it isn't beside its database */ #[serde(default)] pictures: Option<String>,
}
/// Connect to a Stash, or change how. Alcova tries it before keeping it.
#[utoipa::path(put, path = "/stash", tag = "Server", request_body = ConnectStash, responses((status = 200, body = StashConnection)))]
async fn connect_stash(State(a): S, who: Who, Json(b): Json<ConnectStash>) -> R<Json<StashConnection>> {
    who.must_administer()?;
    blocking(move || {
        let busy = stash_copy::state(&a)?.is_some_and(|c| c.state == "running" || c.state == "waiting");
        if busy { return Err(Problem::field("address", "Wait until the copy is done").into()); }
        if crate::stash_leave::busy(&a)? { return Err(Problem::field("address", "Wait until moving for good is done, or stop it").into()); }
        let mut s: Saved = a.db.setting("stash")?.unwrap_or_default();
        let clean = |v: Option<String>| v.map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
        let (address, database, pictures) = (clean(b.address), clean(b.database), clean(b.pictures));
        if address.is_none() && database.is_none() { return Err(Problem::field("address", "Give Stash's address or its database file").into()); }
        if let Some(d) = &database {
            let o = stash::Options { database: d.into(), pictures: None, keep: Default::default(), known: Default::default(), map: vec![], leave: vec![], owner: String::new() };
            stash::look(&o).map_err(|e| Problem::field("database", format!("{e:#}")))?;
        }
        if let Some(p) = &pictures && !std::path::Path::new(p).is_dir() { return Err(Problem::field("pictures", "There is no such folder").into()); }
        let key = match b.key { Some(k) => Some(k.trim().to_string()).filter(|k| !k.is_empty()), None => services::stash_key(&a)? };
        if let Some(addr) = &address {
            // A key that doesn't work isn't kept.
            Stash::new(addr, key.as_deref().unwrap_or(""))?.ask("query AlcovaHello{version{version}}", json!({}))?;
        }
        if s.id.is_empty() { s.id = format!("stash-{:016x}", rand::random::<u64>()); }
        let moved = s.address != address || s.database != database;
        stash_copy::drop_ahead(&a)?;
        (s.address, s.database, s.pictures) = (address, database, pictures);
        if moved { s.folders.clear(); }
        // Connected again after moving for good. Without its copy it starts as any other; with it, syncing waits to be turned on.
        if s.left.take().is_some() && a.db.read(|c| stash_copy::copied(c, &s.id))?.is_none() { s.sync = Default::default(); }
        a.db.write(|c| db::set_setting(c, "stash", &s))?;
        services::set_stash_key(&a, key.as_deref())?;
        crate::stash_pictures::changed(&a)?;
        if a.db.read(|c| stash_copy::copied(c, &s.id))?.is_some() { crate::stash_pictures::schedule(&a)?; }
        Ok(Json(current(&a)?))
    }).await
}

/// Forget Stash's API key
#[utoipa::path(delete, path = "/stash/key", tag = "Server", responses((status = 204, description = "Forgotten")))]
async fn forget_key(State(a): S, who: Who) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || { services::set_stash_key(&a, None)?; Ok(StatusCode::NO_CONTENT) }).await
}

#[derive(Deserialize, ToSchema, Default)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"folders": [{"stash": "/data", "here": "/srv/videos", "copy": true}]}))]
struct PreviewStash { /** How Stash's folders are called here. The saved ones if left out */ #[serde(default)] folders: Option<Vec<Mapping>>, #[serde(default)] leave: Option<Vec<String>> }
#[derive(Serialize, ToSchema)]
struct StashCount { what: String, count: i64 }
#[derive(Serialize, ToSchema)]
struct FolderCheck { #[serde(flatten)] mapping: Mapping, /** Files looked for here */ tried: usize, /** Of those, how many are there */ found: usize }
#[derive(Serialize, ToSchema)]
struct PluginTags { plugin: String, tags: i64 }
#[derive(Serialize, ToSchema)]
struct StashPreview {
    /** `file` or `download`, as for the connection */ route: String, counts: Vec<StashCount>, folders: Vec<FolderCheck>,
    /** Tags a plugin says it made, which the copy can leave behind */ plugin_tags: Vec<PluginTags>,
    /** What stays in Stash, in plain words */ left_out: Vec<String>, warnings: Vec<String>,
    /** What Stash skips, as names where that says the same and as patterns otherwise. Alcova skips it too from the copy on. None if Stash can't be asked, as with its database file */ skips: Option<Vec<String>>,
    /** A copy in place: undo it before copying again */ copied: Option<i64>,
}

fn filter_problems(rows: impl Iterator<Item = (String, String, Value, Value)>) -> Vec<String> {
    let mut out = vec![];
    for (name, mode, find, object) in rows {
        if let Err(e) = crate::filters::translate(&mode, &find, &object, &Default::default()) { out.push(format!("Saved filter “{name}”: {e}")); }
    }
    out
}

/// What a copy would bring, and what would stay in Stash. Nothing is written.
#[utoipa::path(post, path = "/stash/preview", tag = "Server", request_body = PreviewStash, responses((status = 200, body = StashPreview)))]
async fn preview(State(a): S, who: Who, Json(b): Json<PreviewStash>) -> R<Json<StashPreview>> {
    who.must_administer()?;
    blocking(move || {
        let mut s = connected(&a)?;
        if let Some(f) = b.folders { s.folders = f; }
        if let Some(l) = b.leave { s.leave = l; }
        let copied = a.db.read(|c| stash_copy::copied(c, &s.id))?;
        let mut p = match s.readable_database() { Some(d) => from_file(&s, &d)?, None => from_api(&a, &s)? };
        p.copied = copied;
        Ok(Json(p))
    }).await
}

#[derive(Deserialize, ToSchema, Default)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"folder": "/srv/stash/blobs"}))]
struct FindPictures { /** A folder to try. Left out, Alcova looks in the likely places */ #[serde(default)] folder: Option<String>, /** Stash's `generated` folder to try. The likely ones if left out */ #[serde(default)] generated: Option<String> }
/// Look for the folder with Stash's covers and photos, so they can be shown from there instead of copied. A few of
/// Stash's newest pictures tell whether it is the right one. Nothing is kept: give the folder to `POST /stash/copy`
#[utoipa::path(post, path = "/stash/pictures", tag = "Server", request_body = FindPictures, responses((status = 200, body = crate::stash_pictures::FoundPictures)))]
async fn find_pictures(State(a): S, who: Who, Json(b): Json<FindPictures>) -> R<Json<crate::stash_pictures::FoundPictures>> {
    who.must_administer()?;
    blocking(move || { let s = connected(&a)?; Ok(Json(crate::stash_pictures::find(&a, &s, b.folder.as_deref().map(str::trim).filter(|f| !f.is_empty()), b.generated.as_deref().map(str::trim).filter(|f| !f.is_empty()))?)) }).await
}

const WORDS: &[(&str, &str)] = &[("scenes", "Scenes"), ("performers", "Performers"), ("studios", "Studios"), ("tags", "Tags"), ("markers", "Moments"), ("files", "Files"), ("pictures", "Pictures"), ("saved filters", "Saved filters"), ("plays", "Plays")];
fn folders_with(s: &Saved, found: Vec<(String, usize, usize)>) -> Vec<FolderCheck> {
    found.into_iter().map(|(root, tried, found)| {
        let m = s.folders.iter().find(|f| f.stash == root).cloned().unwrap_or(Mapping { here: root.clone(), stash: root, copy: true });
        FolderCheck { mapping: m, tried, found }
    }).collect()
}
fn plugin_tags(all: BTreeMap<String, i64>) -> Vec<PluginTags> { all.into_iter().map(|(plugin, tags)| PluginTags { plugin, tags }).collect() }

/// A folder nobody said anything about yet may be called something else here, as when Stash runs in a container. Told by
/// a few of the files Stash has in each.
fn guess_folders(s: &mut Saved, roots: Vec<(String, Vec<(String, u64)>)>, places: &[PathBuf]) {
    let until = Instant::now() + Duration::from_secs(4);
    for (root, files) in roots {
        if s.folders.iter().any(|f| f.stash == root) { continue; }
        let inside: Vec<(String, u64)> = files.iter().filter_map(|(p, n)| Some((p.get(root.len() + 1..)?.replace('\\', "/"), *n))).collect();
        if inside.is_empty() || crate::stash_pictures::holds(std::path::Path::new(&root), &inside) { continue; }
        if let Some(d) = crate::stash_pictures::folder_with(places, &inside, until) { s.folders.push(Mapping { stash: root, here: d.display().to_string(), copy: true }); }
    }
}

fn from_file(s: &Saved, d: &std::path::Path) -> Result<StashPreview> {
    let mut s = s.clone();
    let roots: Vec<(String, Vec<(String, u64)>)> = stash::some_files(&db::read_only(d)?)?.into_iter().map(|(r, l)| (r, l.into_iter().map(|(p, n)| (p, n as u64)).collect())).collect();
    // Videos kept beside Stash's own files are found at once, before large disks are gone through.
    let near: Vec<PathBuf> = d.ancestors().skip(1).take(2).filter(|p| p.parent().is_some()).map(PathBuf::from).collect();
    guess_folders(&mut s, roots.clone(), &near);
    guess_folders(&mut s, roots, &crate::stash_pictures::PLACES.map(PathBuf::from));
    let s = &s;
    let o = stash::Options { database: d.into(), pictures: s.pictures_folder(), keep: Default::default(), known: Default::default(), map: s.map(), leave: s.leave.clone(), owner: String::new() };
    let l = stash::look(&o)?;
    let c = db::read_only(d)?;
    let counts = WORDS.iter().filter_map(|(k, w)| Some(StashCount { what: (*w).into(), count: *l.counts.get(k)? })).collect();
    let mut left_out: Vec<String> = stash::archived(&c)?.into_iter().map(|(t, n)| format!("{n} {}", t.replace('_', " "))).collect();
    left_out.extend(filter_problems(saved_filters_in(&c)?.into_iter()));
    let folders = folders_with(s, l.folders.into_iter().map(|f| (f.in_stash, f.tried, f.found)).collect());
    Ok(StashPreview { route: "file".into(), counts, folders, plugin_tags: plugin_tags(l.plugin_tags), left_out, warnings: l.warnings.into_iter().filter(|w| !w.contains("--map")).collect(), skips: None, copied: None })
}
fn saved_filters_in(c: &Connection) -> Result<Vec<(String, String, Value, Value)>> {
    let json = |t: Option<String>| t.filter(|t| !t.is_empty()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    Ok(c.prepare("SELECT name,mode,CAST(find_filter AS TEXT),CAST(object_filter AS TEXT) FROM saved_filters ORDER BY id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, json(r.get(2)?), json(r.get(3)?))))?.collect::<rusqlite::Result<_>>()?)
}

/// What Stash was told to skip when it looks for videos.
fn skipped(look: &Value) -> Vec<String> { look["data"]["configuration"]["general"]["excludes"].as_array().into_iter().flatten().filter_map(|p| p.as_str()).filter(|p| !p.trim().is_empty()).map(String::from).collect() }
/// Leaves out what Stash leaves out. Without this, everything it was told to skip would show up as new.
pub(crate) fn skip_as_stash(a: &App, s: &Saved) -> Result<()> {
    if s.readable_database().is_some() || s.address.is_none() { return Ok(()); }
    let look = connect(a, s)?.ask("query AlcovaSkips{configuration{general{excludes}}}", json!({}))?;
    let was = a.work.settings();
    let (mut skip, mut patterns) = (was.skip.clone(), was.skip_patterns.clone());
    for p in skipped(&look).into_iter().filter(|p| crate::scan::pattern(p).is_some()) {
        let mut with = skip.clone();
        for n in crate::scan::as_names(&p).unwrap_or_default() {
            if with.split([',', '\n']).any(|x| x.trim().eq_ignore_ascii_case(&n)) { continue; }
            if !with.trim().is_empty() { with.push_str(", "); }
            with.push_str(&n);
        }
        if crate::scan::as_names(&p).is_some() && with.len() < 2000 { skip = with; } else if !patterns.contains(&p) { patterns.push(p); }
    }
    if skip != was.skip || patterns != was.skip_patterns { crate::work::change_settings(a, json!({"skip": skip, "skip_patterns": patterns}).as_object().expect("an object"))?; }
    Ok(())
}

fn from_api(a: &App, s: &Saved) -> Result<StashPreview> {
    let st = connect(a, s)?;
    let look = st.ask(crate::stash_api::LOOK, json!({}))?;
    let stats = &look["data"]["stats"];
    let n = |k: &str| stats[k].as_i64().unwrap_or(0);
    let counts = [("scene_count", "Scenes"), ("performer_count", "Performers"), ("studio_count", "Studios"), ("tag_count", "Tags")].iter().map(|(k, w)| StashCount { what: (*w).into(), count: n(k) }).collect();
    let roots: Vec<String> = look["data"]["configuration"]["general"]["stashes"].as_array().into_iter().flatten().filter(|f| f["excludeVideo"] != true).filter_map(|f| f["path"].as_str()).map(|p| p.trim_end_matches(['/', '\\']).to_string()).collect();
    ensure!(!roots.is_empty(), Problem::field("address", "Stash didn't say which folders it has"));
    // A few files from all over tell whether each folder is the right one.
    let some = st.ask("query AlcovaSome{findScenes(filter:{per_page:200,sort:\"random\"}){scenes{files{path size}}}}", json!({}))?;
    let files: Vec<(&str, u64)> = some["data"]["findScenes"]["scenes"].as_array().into_iter().flatten().flat_map(|x| x["files"].as_array().into_iter().flatten())
        .filter_map(|f| Some((f["path"].as_str()?, f["size"].as_u64().or_else(|| f["size"].as_str()?.parse().ok())?))).collect();
    let root_of = |p: &str| roots.iter().enumerate().filter(|(_, r)| p.starts_with(r.as_str()) && p[r.len()..].starts_with(['/', '\\'])).max_by_key(|(_, r)| r.len()).map(|(i, _)| i);
    let mut s = s.clone();
    let inside = roots.iter().enumerate().map(|(i, r)| (r.clone(), files.iter().filter(|(p, _)| root_of(p) == Some(i)).map(|(p, n)| (p.to_string(), *n)).collect())).collect();
    guess_folders(&mut s, inside, &crate::stash_pictures::PLACES.map(PathBuf::from));
    let map = s.map();
    let mut found: Vec<(String, usize, usize)> = roots.iter().map(|r| (r.clone(), 0, 0)).collect();
    for (p, size) in &files {
        let Some(i) = root_of(p) else { continue };
        found[i].1 += 1;
        if std::fs::metadata(stash::here(&map, p)).is_ok_and(|m| m.len() == *size) { found[i].2 += 1; }
    }
    let mut left_out = vec![];
    for (k, w) in [("group_count", "groups"), ("gallery_count", "galleries"), ("image_count", "images")] { if n(k) > 0 { left_out.push(format!("{} {w}", n(k))); } }
    let filters = st.ask("query AlcovaSaved{findSavedFilters{name mode find_filter{q sort direction} object_filter}}", json!({}))?;
    left_out.extend(filter_problems(filters["data"]["findSavedFilters"].as_array().into_iter().flatten().map(|f| (f["name"].as_str().unwrap_or("").into(), f["mode"].as_str().unwrap_or("").into(), f["find_filter"].clone(), f["object_filter"].clone()))));
    let tags = st.ask("query AlcovaPluginTags{findTags(filter:{per_page:-1}){tags{description}}}", json!({}))?;
    let made = regex::Regex::new(r"(?i)\[managed by:\s*([^\]\n]+)\]")?;
    let mut plugins = BTreeMap::new();
    for d in tags["data"]["findTags"]["tags"].as_array().into_iter().flatten().filter_map(|t| t["description"].as_str()) {
        if let Some(g) = made.captures(d) { *plugins.entry(g[1].trim().to_string()).or_default() += 1; }
    }
    let mut warnings: Vec<String> = found.iter().filter(|(_, tried, f)| f * 10 < tried * 9).map(|(r, tried, f)| format!("Only {f} of {tried} files tried are in the folder chosen for {r}")).collect();
    let (skips, odd): (Vec<_>, Vec<_>) = skipped(&look).into_iter().partition(|p| crate::scan::pattern(p).is_some());
    let skips = skips.into_iter().flat_map(|p| crate::scan::as_names(&p).unwrap_or(vec![p])).collect();
    warnings.extend(odd.iter().map(|p| format!("Stash skips files that fit {p}, which Alcova can't read. Name them under Settings, Folders and files")));
    Ok(StashPreview { route: "download".into(), counts, folders: folders_with(&s, found), plugin_tags: plugin_tags(plugins), left_out, warnings, skips: Some(skips), copied: None })
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"folders": [{"stash": "/data", "here": "/srv/videos", "copy": true}], "library": "Stash"}))]
struct StartCopy {
    /** How Stash's folders are called here, and which come along */ folders: Vec<Mapping>,
    /** The name of the library for folders that aren't in one here yet */ library: String,
    /** Tags whose description has one of these are left behind */ #[serde(default)] leave: Vec<String>,
    /** Stash's `blobs` folder here, from `POST /stash/pictures`. Covers and photos are shown from there. Left out, the one of the connection; without any they are fetched from Stash's web address */ #[serde(default)] pictures: Option<String>,
    /** Stash's `generated` folder here, from `POST /stash/pictures`. Left out, the one of the connection */ #[serde(default)] generated: Option<String>,
    /** Keep copies of covers and photos from the start. Moving for good always makes them */ #[serde(default)] own_pictures: bool,
    /** What happens once the copy is done. Left out, it is kept in step until that is turned off */ #[serde(default)] then: Option<Then>,
    /** How often Alcova keeps in step, in minutes */ #[serde(default)] every_minutes: Option<i64>,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"folders": [{"stash": "/data", "here": "/srv/videos", "copy": true}]}))]
struct ReadAhead {
    /** As for the copy */ folders: Vec<Mapping>, /** As for the copy */ #[serde(default)] leave: Vec<String>,
    /** As for the copy */ #[serde(default)] pictures: Option<String>,
}
/// Read and check Stash while someone still looks at what was found. Nothing is added to the library: a copy started within
/// five minutes with the same choices uses it, and otherwise it is thrown away
#[utoipa::path(post, path = "/stash/read", tag = "Server", request_body = ReadAhead, responses((status = 204, description = "It is being read, or was")))]
async fn read_ahead(State(a): S, who: Who, Json(b): Json<ReadAhead>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || {
        let mut s = connected(&a)?;
        if let Some(p) = b.pictures.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()) { s.pictures = Some(p); }
        (s.folders, s.leave) = (b.folders, b.leave);
        stash_copy::read_ahead(&a, &s)?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}

// Its keys for StashDB and others ------------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
struct StashService { #[schema(example = "StashDB")] name: String, #[schema(example = "https://stashdb.org/graphql")] endpoint: String, /** Alcova has a key for it already */ here: bool }
/// Name, address and key, in Stash's order. The key goes no further than this server.
fn boxes(a: &App) -> Result<Vec<(String, String, String)>> {
    let r = connect(a, &connected(a)?)?.ask("query AlcovaServices{configuration{general{stashBoxes{name endpoint api_key}}}}", json!({}))?;
    let mut all: Vec<(String, String, String)> = vec![];
    for b in r["data"]["configuration"]["general"]["stashBoxes"].as_array().into_iter().flatten() {
        let [name, at, key] = ["name", "endpoint", "api_key"].map(|k| b[k].as_str().unwrap_or("").trim().to_string());
        if at.is_empty() || key.is_empty() || all.iter().any(|x| x.1 == at) { continue; }
        let known = services::KNOWN.iter().find(|k| k.1 == at).map(|k| k.0.to_string());
        all.push((known.unwrap_or(if name.is_empty() { services::name(&at) } else { name }), at, key));
    }
    Ok(all)
}
/// Databases for details that Stash has a key for, such as StashDB, in Stash's order. Only while Stash can be asked: its
/// database file doesn't hold them. The keys themselves are never told
#[utoipa::path(get, path = "/stash/services", tag = "Server", responses((status = 200, body = Vec<StashService>)))]
async fn services_there(State(a): S, who: Who) -> R<Json<Vec<StashService>>> {
    who.must_administer()?;
    blocking(move || {
        let have = services::all(&a)?;
        Ok(Json(boxes(&a)?.into_iter().map(|(name, endpoint, _)| StashService { here: have.iter().any(|h| h.has_key && h.endpoint == endpoint), name, endpoint }).collect()))
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"endpoints": ["https://stashdb.org/graphql"]}))]
struct BringServices { /** Which of them, by address */ endpoints: Vec<String> }
#[derive(Serialize, ToSchema)]
struct BroughtService { name: String, endpoint: String, /** Why its key wasn't kept */ error: Option<String> }
/// Use the keys Stash has for these databases. Each is tried first, and kept only if it works. A key Alcova has already stays
#[utoipa::path(post, path = "/stash/services", tag = "Server", request_body = BringServices, responses((status = 200, body = Vec<BroughtService>)))]
async fn bring_services(State(a): S, who: Who, Json(b): Json<BringServices>) -> R<Json<Vec<BroughtService>>> {
    who.must_administer()?;
    blocking(move || {
        let have = services::all(&a)?;
        let all: Vec<_> = boxes(&a)?.into_iter().filter(|(_, at, _)| b.endpoints.contains(at) && !have.iter().any(|h| h.has_key && h.endpoint == *at)).collect();
        // Side by side, as each has to answer from far away. Kept in Stash's order, which is the order they are asked in.
        let tried: Vec<Result<()>> = std::thread::scope(|s| all.iter().map(|(_, at, key)| s.spawn(move || services::try_key(at, key))).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap()).collect());
        let mut out = vec![];
        for ((name, endpoint, key), t) in all.into_iter().zip(tried) {
            let error = t.and_then(|()| services::keep_key(&a, &endpoint, Some(&key))).err().map(|e| format!("{e:#}"));
            out.push(BroughtService { name, endpoint, error });
        }
        crate::lookup::sort_new_tags(&a)?;
        Ok(Json(out))
    }).await
}
fn has_scenes(a: &App) -> Result<bool> { a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM scenes LIMIT 1")?.exists([])?)) }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"then": "follow", "every_minutes": 60}))]
struct ChooseThen { then: Then, /** How often Alcova keeps in step, in minutes */ #[serde(default)] every_minutes: Option<i64> }
/// Choose what happens after the copy, also while it runs or when it is done. `move` ends the connection as soon as
/// everything is here
#[utoipa::path(put, path = "/stash/then", tag = "Server", request_body = ChooseThen, responses((status = 200, body = StashConnection)))]
async fn choose_then(State(a): S, who: Who, Json(b): Json<ChooseThen>) -> R<Json<StashConnection>> {
    who.must_administer()?;
    blocking(move || {
        let s = connected(&a)?;
        if s.left.is_some() || crate::stash_leave::busy(&a)? { return Err(Problem::field("then", "Alcova is moving over for good, or did").into()); }
        if b.every_minutes.is_some_and(|m| !(5..=7 * 24 * 60).contains(&m)) { return Err(Problem::field("every_minutes", "Every 5 minutes to once a week").into()); }
        if b.then == Then::Both {
            if s.address.is_none() { return Err(Problem::field("then", "Sending needs Stash's address and API key").into()); }
            // A copy that was called off says nothing about what is here now.
            let all_from_stash = s.fresh && stash_copy::state(&a)?.is_some_and(|c| c.state != "failed");
            if !s.send.on && !all_from_stash && has_scenes(&a)? { return Err(Problem::field("then", "There were scenes here before the copy. Turn on sending under Settings, where you can see what would change").into()); }
        }
        stash_copy::choose_then(&a, b.then, b.every_minutes)?;
        Ok(Json(current(&a)?))
    }).await
}
/// Copy all of Stash, in the background. A copy that runs already is not started again
#[utoipa::path(post, path = "/stash/copy", tag = "Server", request_body = StartCopy, responses((status = 200, body = StashConnection)))]
async fn start(State(a): S, who: Who, Json(b): Json<StartCopy>) -> R<Json<StashConnection>> {
    who.must_administer()?;
    blocking(move || {
        let mut s = connected(&a)?;
        if a.db.read(|c| stash_copy::copied(c, &s.id))?.is_some() { return Err(Problem::field("folders", "Stash is copied already. Undo that copy under Changes to copy it again.").into()); }
        let library = named(&b.library).map_err(|_| Problem::field("library", "A name has 1 to 60 characters"))?;
        let mut seen = HashSet::new();
        for f in &b.folders {
            if !seen.insert(f.stash.as_str()) { return Err(Problem::field("folders", "Choose each Stash folder once").into()); }
            if f.copy && f.here.trim().is_empty() { return Err(Problem::field("folders", format!("Say where {} is here", f.stash)).into()); }
        }
        if !b.folders.is_empty() && b.folders.iter().all(|f| !f.copy) { return Err(Problem::field("folders", "Choose at least one folder").into()); }
        if b.every_minutes.is_some_and(|m| !(5..=7 * 24 * 60).contains(&m)) { return Err(Problem::field("every_minutes", "Every 5 minutes to once a week").into()); }
        let pictures = b.pictures.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
        if pictures.as_ref().is_some_and(|p| !std::path::Path::new(p).is_dir()) { return Err(Problem::field("pictures", "There is no such folder").into()); }
        let generated = b.generated.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
        if generated.as_ref().is_some_and(|p| !std::path::Path::new(p).is_dir()) { return Err(Problem::field("generated", "There is no such folder").into()); }
        if b.then == Some(Then::Both) {
            if s.address.is_none() { return Err(Problem::field("then", "Sending needs Stash's address and API key").into()); }
            // What is here already may differ from Stash, so sending it is only turned on after its dry run.
            if has_scenes(&a)? { return Err(Problem::field("then", "There are scenes here already. Turn on sending after the copy, when you can see what would change").into()); }
        }
        let running = stash_copy::state(&a)?.is_some_and(|c| c.state == "running" || c.state == "waiting");
        if !running {
            if pictures.is_some() { s.pictures = pictures; }
            if generated.is_some() { s.generated = generated; }
            (s.own_pictures, s.then, s.fresh) = (b.own_pictures, b.then, !has_scenes(&a)?);
            if b.then.is_some() { s.sync.on = b.then != Some(Then::Move); }
            if let Some(m) = b.every_minutes { s.sync.every_minutes = m; }
            (s.folders, s.library, s.leave, s.owner, s.libraries) = (b.folders, library, b.leave, Some(who.profile), who.viewer.libraries.clone());
            a.db.write(|c| db::set_setting(c, "stash", &s))?;
            crate::stash_pictures::changed(&a)?;
            stash_copy::start(&a, &stash_copy::Job { who: who.profile, libraries: who.viewer.libraries.clone() })?;
        }
        Ok(Json(current(&a)?))
    }).await
}

/// Stop the copy. Nothing of it stays, and nothing in Stash changes
#[utoipa::path(delete, path = "/stash/copy", tag = "Server", responses((status = 204, description = "Stopped, or it wasn't going on")))]
async fn cancel(State(a): S, who: Who) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || { stash_copy::cancel(&a)?; Ok(StatusCode::NO_CONTENT) }).await
}

// Keeping in step ------------------------------------------------------------------------------

fn connected(a: &App) -> R<Saved> { Ok(a.db.setting::<Saved>("stash")?.filter(|s| s.left.is_none()).ok_or_else(|| Problem::field("address", "Connect to Stash first"))?) }
fn synced_stash(a: &App) -> R<Saved> {
    let s = a.db.setting::<Saved>("stash")?.filter(|s| s.left.is_none()).ok_or_else(Problem::not_found)?;
    if a.db.read(|c| stash_copy::copied(c, &s.id))?.is_none() { return Err(Problem::not_found()); }
    Ok(s)
}
/// Whether a sync starts by itself, and how often. Turning it off keeps everything that came
#[utoipa::path(put, path = "/stash/sync", tag = "Server", request_body = crate::stash_sync::Every, responses((status = 200, body = crate::stash_sync::SyncState)))]
async fn sync_settings(State(a): S, who: Who, Json(b): Json<crate::stash_sync::Every>) -> R<Json<crate::stash_sync::SyncState>> {
    who.must_administer()?;
    blocking(move || {
        let mut s = synced_stash(&a)?;
        if !(5..=7 * 24 * 60).contains(&b.every_minutes) { return Err(Problem::field("every_minutes", "Every 5 minutes to once a week").into()); }
        s.sync = b;
        a.db.write(|c| db::set_setting(c, "stash", &s))?;
        crate::stash_sync::stop(&a)?;
        if s.sync.on { crate::stash_sync::schedule(&a, s.sync.every_minutes * 60)?; }
        Ok(Json(crate::stash_sync::state(&a, &s)?))
    }).await
}
/// Sync now, also when syncing by itself is off
#[utoipa::path(post, path = "/stash/sync", tag = "Server", responses((status = 200, body = crate::stash_sync::SyncState)))]
async fn sync_now(State(a): S, who: Who) -> R<Json<crate::stash_sync::SyncState>> {
    who.must_administer()?;
    blocking(move || {
        let s = synced_stash(&a)?;
        crate::stash_sync::schedule(&a, 0)?;
        Ok(Json(crate::stash_sync::state(&a, &s)?))
    }).await
}
/// Fields changed both here and in Stash since they last agreed, for someone to choose
#[utoipa::path(get, path = "/stash/choices", tag = "Server", responses((status = 200, body = Vec<crate::stash_sync::StashChoice>)))]
async fn choices(State(a): S, who: Who) -> R<Json<Vec<crate::stash_sync::StashChoice>>> {
    who.must_administer()?;
    blocking(move || { let s = synced_stash(&a)?; Ok(Json(crate::stash_sync::waiting(&a, &who.viewer, &s.id)?)) }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"kind": "scene", "item": 12, "field": "title", "keep": "stash"}))]
struct Choose { kind: String, item: i64, field: String, /** `stash` brings Stash's value here; `alcova` keeps this one */ keep: String }
/// Choose between Alcova's value and Stash's. Stash's is brought here as a change that can be undone
#[utoipa::path(post, path = "/stash/choices", tag = "Server", request_body = Choose, responses((status = 204, description = "Chosen"), (status = 404, description = "Nothing to choose there")))]
async fn choose(State(a): S, who: Who, Json(b): Json<Choose>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || {
        let s = synced_stash(&a)?;
        let stash_side = match b.keep.as_str() { "stash" => true, "alcova" => false, _ => return Err(Problem::field("keep", "Either stash or alcova").into()) };
        if !crate::stash_sync::choose(&a, &who.viewer, &s.id, &b.kind, b.item, &b.field, stash_side)? { return Err(Problem::not_found().into()); }
        Ok(StatusCode::NO_CONTENT)
    }).await
}
/// What was linked to Stash and isn't there any more. It stays here
#[utoipa::path(get, path = "/stash/gone", tag = "Server", responses((status = 200, body = Vec<crate::stash_sync::StashGone>)))]
async fn gone(State(a): S, who: Who) -> R<Json<Vec<crate::stash_sync::StashGone>>> {
    who.must_administer()?;
    blocking(move || { let s = synced_stash(&a)?; Ok(Json(crate::stash_sync::gone_list(&a, &who.viewer, &s.id)?)) }).await
}

// Sending back ------------------------------------------------------------------------------------

/// What sending would change in Stash now, read from Stash and written nowhere: the first 200 changes, and how many
/// there are in all
#[utoipa::path(get, path = "/stash/send", tag = "Server", responses((status = 200, body = crate::stash_send::DryRun)))]
async fn send_preview(State(a): S, who: Who) -> R<Json<crate::stash_send::DryRun>> {
    who.must_administer()?;
    blocking(move || {
        let s = synced_stash(&a)?;
        if s.address.is_none() { return Err(Problem::field("address", "Sending needs Stash's address and API key").into()); }
        let owner = crate::stash_sync::owner(&a, &s)?;
        Ok(Json(crate::stash_send::dry_run(&a, &s, owner, 200)?))
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct SendOn { on: bool }
/// Turn sending changes to Stash on, after its dry run, or off. On, it runs after each sync, and starts with one now
#[utoipa::path(put, path = "/stash/send", tag = "Server", request_body = SendOn, responses((status = 200, body = crate::stash_sync::SyncState)))]
async fn send_settings(State(a): S, who: Who, Json(b): Json<SendOn>) -> R<Json<crate::stash_sync::SyncState>> {
    who.must_administer()?;
    blocking(move || {
        let mut s = synced_stash(&a)?;
        if b.on && s.address.is_none() { return Err(Problem::field("on", "Sending needs Stash's address and API key").into()); }
        if b.on != s.send.on { s.send = crate::stash_send::Sending { on: b.on, since: b.on.then(db::now) }; }
        a.db.write(|c| db::set_setting(c, "stash", &s))?;
        if b.on { crate::stash_sync::schedule(&a, 0)?; }
        Ok(Json(crate::stash_sync::state(&a, &s)?))
    }).await
}

// Moving for good ---------------------------------------------------------------------------------

/// Something to leave: a copied Stash, or its folder of previews, which a library moved from its database file uses too.
fn can_leave(a: &App) -> R<()> {
    let s: Saved = a.db.setting("stash")?.unwrap_or_default();
    if s.left.is_none() && (a.config.stash_generated.is_some() || a.db.read(|c| stash_copy::copied(c, &s.id))?.is_some()) { Ok(()) } else { Err(Problem::not_found()) }
}
/// What moving for good would do: how much Alcova still shows from Stash's folder of previews. What differs from Stash
/// is in `GET /stash`, under `sync`
#[utoipa::path(get, path = "/stash/leave", tag = "Server", responses((status = 200, body = crate::stash_leave::BeforeLeaving)))]
async fn before_leaving(State(a): S, who: Who) -> R<Json<crate::stash_leave::BeforeLeaving>> {
    who.must_administer()?;
    blocking(move || { can_leave(&a)?; Ok(Json(crate::stash_leave::look(&a)?)) }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"files": true, "clips": "make"}))]
struct Leave {
    /** First copy the previews, timelines and pictures of moments Alcova shows from Stash's folder */ files: bool,
    /** For clips of moments. `make` if left out, or `copy` while Alcova makes no previews. They are only copied together with the files */ #[serde(default)] clips: Option<crate::stash_leave::Clips>,
}
/// Move for good, in the background: copy what is asked for, then stop syncing and sending, and forget the key. Nothing
/// that came from Stash changes, and Stash itself doesn't either
#[utoipa::path(post, path = "/stash/leave", tag = "Server", request_body = Leave, responses((status = 200, body = StashConnection)))]
async fn leave(State(a): S, who: Who, Json(b): Json<Leave>) -> R<Json<StashConnection>> {
    who.must_administer()?;
    use crate::stash_leave::Clips;
    blocking(move || {
        can_leave(&a)?;
        let makes = a.work.settings().previews;
        if b.clips == Some(Clips::Make) && !makes { return Err(Problem::field("clips", "Alcova makes no clips while previews are off").into()); }
        crate::stash_leave::start(&a, b.files, b.clips.unwrap_or(if makes { Clips::Make } else { Clips::Copy }))?;
        Ok(Json(current(&a)?))
    }).await
}
/// Stop moving for good before the connection ends. Files copied so far stay
#[utoipa::path(delete, path = "/stash/leave", tag = "Server", responses((status = 204, description = "Stopped, or it wasn't going on")))]
async fn stay(State(a): S, who: Who) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || { crate::stash_leave::stop(&a)?; Ok(StatusCode::NO_CONTENT) }).await
}
