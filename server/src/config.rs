//! The settings file, `config.toml` in the data folder. It is the settings: what is changed in Alcova is written to it,
//! keeping its comments, and what is changed in the file is used within a few seconds. Keys are kept apart, in `secrets.toml`.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::problem::{Json, Problem, R};
use crate::serve::Config;
use crate::work::Settings;
use crate::{App, db};
use anyhow::{Context, Result};
use axum::{body::Bytes, extract::State, http::header, response::IntoResponse};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(show, replace)).routes(routes!(download)) }

pub const NAME: &str = "config.toml";
const TOP: &str = "# Alcova's settings. Edit them here or under Settings; a change here is used within a few seconds.
# Keys for StashDB and other databases are kept apart, in secrets.toml.
";
/// What each setting is, written above it when the file gets it.
const SAID: [(&str, &str); 17] = [
    ("check", "How often to look for new files: \"often\" (every five minutes), \"hourly\", \"nightly\" or \"never\""),
    ("skip", "Names of files and folders to leave out, separated by commas. * stands for anything"),
    ("skip_patterns", "Files and folders whose whole path fits one of these regular expressions are left out too. A copy from Stash adds what Stash skips and `skip` can't say, and the path is then the one Stash knows"),
    ("previews", "Make previews, which play under the mouse"),
    ("moment_seconds", "Seconds a clip of a moment lasts, from 2 to 300. A moment that ends sooner has a shorter one. Clips that are there already stay as they are"),
    ("whole_moments", "The clip of a moment with an end lasts until that end, however long it is"),
    ("sprites", "Make the pictures for the timeline"),
    ("power", "How much of the computer making pictures may use: \"low\" (a quarter), \"half\" or \"all\". Other programs go first either way"),
    ("night_only", "Make pictures only between 1 and 7 at night"),
    ("paused", "Start nothing new"),
    ("new_files", "What happens to the details of new files: \"auto\" (fill in what is certain), \"ask\" or \"no\""),
    ("names", "What a file's name may lead to when the file isn't known: \"add\", \"ask\" or \"no\""),
    ("leave_out", "Genders left out of scenes when details are filled in, such as [\"MALE\"]"),
    ("new_tags", "Add the tags of a scene that you don't have yet when its details are filled in"),
    ("link_icons", "Load the icons of sites that scenes link to. The server asks each site once"),
    ("trash", "Files that can go may be moved to a trash folder in the library. While it is off, no video file is ever touched"),
    ("timings", "Keep how long requests and pages take, to find what is slow: see Settings, System, Speed"),
];
const START: &str = "\n# Read at start: the address to listen on, other names this server is reached by, and Stash's generated folder (only read).\n";

/// The file as it was last read, and what was wrong with it, if anything.
#[derive(Default)]
pub struct File { pub path: PathBuf, seen: Mutex<Option<SystemTime>>, pub problem: Mutex<Option<String>>, /** What it said at start, to tell what waits for the next */ started: Config }

/// Reads a whole file: what is read at start, and the settings over their defaults. A mistake says where it is.
pub fn read(text: &str) -> Result<(Config, Settings)> {
    let mut all: toml::Table = text.parse().map_err(|e: toml::de::Error| anyhow::anyhow!("{}", e.to_string().trim()))?;
    let set = all.remove("settings");
    let config: Config = toml::Value::Table(all).try_into().map_err(|e: toml::de::Error| anyhow::anyhow!("{}", e.to_string().trim()))?;
    let mut s = serde_json::to_value(Settings::default())?;
    if let Some(set) = set {
        let toml::Value::Table(t) = set else { anyhow::bail!("settings has to be a section: [settings]") };
        for (k, v) in t {
            anyhow::ensure!(s.get(&k).is_some(), "there is no setting {k}");
            s[&k] = serde_json::to_value(v)?;
        }
    }
    let settings: Settings = serde_json::from_value(s).map_err(|e| anyhow::anyhow!("in [settings]: {e}"))?;
    settings.check()?;
    Ok((config, settings))
}
pub(crate) fn value(v: &Value) -> toml_edit::Value {
    match v {
        Value::Bool(b) => (*b).into(),
        Value::Number(n) => n.as_i64().map_or_else(|| n.as_f64().unwrap_or_default().into(), Into::into),
        Value::Array(a) => toml_edit::Value::Array(a.iter().map(value).collect()),
        x => x.as_str().unwrap_or_default().into(),
    }
}
/// Puts these settings in the text, changing only what differs and keeping everything else as it was written.
pub fn with(text: &str, s: &Settings) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    let new = doc.get("settings").is_none();
    if new { let mut t = toml_edit::Table::new(); t.decor_mut().set_prefix("\n"); doc.insert("settings", toml_edit::Item::Table(t)); }
    let t = doc["settings"].as_table_mut().context("settings has to be a section")?;
    let all = serde_json::to_value(s)?;
    // In the order the settings are explained, which is also how Settings shows them.
    for (k, v) in SAID.iter().filter_map(|(k, _)| Some((k.to_string(), all.get(k)?))) {
        let k = &k;
        let v = value(v);
        if t.get(k).and_then(|x| x.as_value()).is_some_and(|x| x.to_string().trim() == v.to_string().trim()) { continue; }
        let fresh = t.get(k).is_none();
        t[k.as_str()] = toml_edit::value(v);
        if fresh && let Some(said) = SAID.iter().find(|x| x.0 == k) && let Some(mut key) = t.key_mut(k) { key.leaf_decor_mut().set_prefix(format!("# {}\n", said.1)); }
    }
    Ok(doc.to_string())
}
/// Writes the file so that it is never half there.
pub fn write(path: &Path, text: &str) -> Result<()> {
    let part = path.with_extension("toml.part");
    std::fs::write(&part, text).with_context(|| format!("writing {}", part.display()))?;
    std::fs::rename(&part, path)?;
    Ok(())
}
fn modified(path: &Path) -> Option<SystemTime> { std::fs::metadata(path).and_then(|m| m.modified()).ok() }

/// At start: the settings from the file. A file from before has them added, from where they were kept until then.
pub fn open(data: &Path, db: &db::Db) -> Result<(File, Settings)> {
    let path = data.join(NAME);
    let text = match std::fs::read_to_string(&path) { Ok(t) => t, Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(), Err(e) => return Err(e.into()) };
    let (started, mut settings) = read(&text).with_context(|| format!("reading {}", path.display()))?;
    if !text.parse::<toml::Table>().is_ok_and(|t| t.contains_key("settings")) {
        settings = db.read(Settings::load)?;
        let start = if text.trim().is_empty() { format!("{TOP}{START}") } else if text.starts_with('#') { text.clone() } else { format!("{TOP}{START}{text}") };
        write(&path, &with(&start, &settings)?)?;
    }
    let f = File { seen: Mutex::new(modified(&path)), path, problem: Mutex::new(None), started };
    Ok((f, settings))
}
/// Uses the file again if it changed since it was last read. A file with a mistake leaves the settings as they were.
pub fn check(a: &App) -> bool {
    let f = &a.config_file;
    let now = modified(&f.path);
    if *f.seen.lock().unwrap() == now { return false; }
    *f.seen.lock().unwrap() = now;
    let text = std::fs::read_to_string(&f.path).unwrap_or_default();
    match read(&text) {
        Ok((_, s)) => {
            if let Err(e) = crate::folders::follow(a) { tracing::warn!("moving files to the folders in {NAME}: {e:#}"); }
            *f.problem.lock().unwrap() = None;
            if *a.work.settings.lock().unwrap() != s { tracing::info!("{NAME} changed: using its settings"); use_these(a, s); a.work.changed(); }
        }
        Err(e) => { tracing::warn!("{NAME} has a mistake, so the settings stay as they were: {e}"); *f.problem.lock().unwrap() = Some(e.to_string()); }
    }
    true
}
fn use_these(a: &App, s: Settings) {
    let timings = s.timings;
    let was = std::mem::replace(&mut *a.work.settings.lock().unwrap(), s);
    if was.timings != timings { a.timings.switch(a, timings); }
}
/// Looks at the file every two seconds.
pub fn watch(a: Arc<App>) { std::thread::spawn(move || loop { std::thread::sleep(std::time::Duration::from_secs(2)); check(&a); }); }
/// Settings changed in Alcova go to the file.
pub fn keep(a: &App, s: &Settings) -> Result<()> {
    let f = &a.config_file;
    let text = std::fs::read_to_string(&f.path).unwrap_or_default();
    // A file with a mistake isn't changed: what someone is writing in it would be lost.
    if read(&text).is_err() { anyhow::bail!("{NAME} has a mistake, so this can't be saved there. Correct it under Settings, System, Config file"); }
    write(&f.path, &with(&text, s)?)?;
    *f.seen.lock().unwrap() = modified(&f.path);
    Ok(())
}
/// The folders for what Alcova makes, as they were chosen in Alcova.
pub fn keep_folders(a: &App, p: &crate::folders::Places) -> Result<()> {
    let f = &a.config_file;
    let text = std::fs::read_to_string(&f.path).unwrap_or_default();
    if read(&text).is_err() { anyhow::bail!("{NAME} has a mistake, so this can't be saved there. Correct it under Settings, System, Config file"); }
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    if doc.get("folders").is_none() {
        if *p == Default::default() { return Ok(()); }
        let mut t = toml_edit::Table::new();
        t.decor_mut().set_prefix("\n# Where the files Alcova makes are kept, if not in the data folder. Changing this moves them\n");
        doc.insert("folders", toml_edit::Item::Table(t));
    }
    let t = doc["folders"].as_table_like_mut().context("folders has to be a section")?;
    for (k, v) in serde_json::to_value(p)?.as_object().into_iter().flatten() {
        match v.as_str().filter(|v| !v.trim().is_empty()) { Some(v) if t.get(k).and_then(|x| x.as_str()) == Some(v) => {} Some(v) => { t.insert(k, toml_edit::value(v)); } None => { t.remove(k); } }
    }
    write(&f.path, &doc.to_string())?;
    *f.seen.lock().unwrap() = modified(&f.path);
    Ok(())
}

#[derive(Serialize, ToSchema)]
pub struct ConfigFile {
    /** The file as it is */ pub text: String, /** Where it is */ pub path: String,
    /** What is wrong with it, while the settings from before are used */ pub problem: Option<String>,
    /** It says something that is only read at start, and differs from what is used now */ pub restart: bool,
}
fn shown(a: &App) -> Result<ConfigFile> {
    check(a);
    let f = &a.config_file;
    let text = std::fs::read_to_string(&f.path).unwrap_or_default();
    let restart = read(&text).is_ok_and(|(c, _)| Config { folders: Default::default(), ..c } != Config { folders: Default::default(), ..f.started.clone() });
    Ok(ConfigFile { path: f.path.display().to_string(), problem: f.problem.lock().unwrap().clone(), restart, text })
}
/// The settings file, `config.toml`, as it is
#[utoipa::path(get, path = "/config", tag = "Settings", responses((status = 200, body = ConfigFile)))]
async fn show(State(a): S, who: Who) -> R<Json<ConfigFile>> { who.must_administer()?; blocking(move || Ok(Json(shown(&a)?))).await }
/// The settings file, to keep
#[utoipa::path(get, path = "/config/file", tag = "Settings", responses((status = 200, content_type = "application/toml", body = String)))]
async fn download(State(a): S, who: Who) -> R<impl IntoResponse> {
    who.must_administer()?;
    blocking(move || {
        let text = std::fs::read_to_string(&a.config_file.path).unwrap_or_default();
        Ok(([(header::CONTENT_TYPE, "application/toml; charset=utf-8"), (header::CONTENT_DISPOSITION, "attachment; filename=\"config.toml\"")], text))
    }).await
}
/// A new settings file, as text. It is read first: one with a mistake is refused, and says where. The settings are used at once
#[utoipa::path(put, path = "/config", tag = "Settings", request_body(content = String, content_type = "text/plain"), responses((status = 200, body = ConfigFile)))]
async fn replace(State(a): S, who: Who, body: Bytes) -> R<Json<ConfigFile>> {
    who.must_administer()?;
    blocking(move || {
        let text = String::from_utf8(body.to_vec()).map_err(|_| Problem::field("text", "This isn't text"))?;
        if text.len() > 256 * 1024 { return Err(Problem::field("text", "That is too long for a settings file").into()); }
        let (_, s) = read(&text).map_err(|e| Problem::field("text", e.to_string()))?;
        write(&a.config_file.path, &text)?;
        *a.config_file.seen.lock().unwrap() = modified(&a.config_file.path);
        *a.config_file.problem.lock().unwrap() = None;
        use_these(&a, s);
        crate::folders::follow(&a)?;
        a.work.changed();
        Ok(Json(shown(&a)?))
    }).await
}

#[cfg(test)]
#[test]
fn a_clip_has_a_length_that_makes_sense() {
    assert_eq!(read("").unwrap().1.moment_seconds, 10);
    assert_eq!(read("[settings]\nmoment_seconds = 20").unwrap().1.moment_seconds, 20);
    for n in ["0", "1", "301", "70000", "-1", "2.5"] { assert!(read(&format!("[settings]\nmoment_seconds = {n}")).is_err(), "{n}"); }
}
