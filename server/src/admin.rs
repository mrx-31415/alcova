//! Requests about the server itself: libraries and their folders, scanning, work in the background, and settings.
use crate::api::{S, blocking, found, named};
use crate::auth::Who;
use crate::problem::{Json, Path, Problem, Query, R};
use crate::scan::{self, Found, Mode};
use crate::work::{self, Event, Settings};
use crate::{App, index::Viewer};
use anyhow::Result;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response, sse};
use futures_util::StreamExt;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> {
    OpenApiRouter::new().routes(routes!(libraries, make_library)).routes(routes!(change_library, remove_library)).routes(routes!(add_folder)).routes(routes!(remove_folder)).routes(routes!(look_in_folder))
        .routes(routes!(scans, start_scan)).routes(routes!(trying, try_scan)).routes(routes!(scan_tree)).routes(routes!(jobs)).routes(routes!(glimpse)).routes(routes!(retry)).routes(routes!(forget_failed)).routes(routes!(make_pictures)).routes(routes!(forget_missing))
        .routes(routes!(settings, change_settings))
}
/// Apart from the others, because it must not be held back to be compressed.
pub fn events_route() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(events)) }

// Libraries ------------------------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
struct Library { id: i64, name: String, /** False if only chosen people see it */ everyone: bool, /** Whether services such as StashDB may be asked about its scenes */ lookups: bool, scenes: i64, /** Scenes whose file is gone */ missing: i64, bytes: i64, folders: Vec<Folder> }
#[derive(Serialize, ToSchema)]
struct Folder { id: i64, #[schema(example = "/mnt/videos")] path: String, scenes: i64, /** False if it can't be opened, such as when its disk is off */ connected: bool }
/// The libraries, and the folders they are made of
#[utoipa::path(get, path = "/libraries", tag = "Server", responses((status = 200, body = Vec<Library>)))]
async fn libraries(State(a): S, who: Who) -> R<Json<Vec<Library>>> {
    who.must_administer()?;
    blocking(move || {
        let mut all: Vec<Library> = a.db.read(|c| {
            let mut all: Vec<Library> = c.prepare("SELECT id,name,everyone,lookups FROM libraries ORDER BY name COLLATE NOCASE")?.query_map([], |r| Ok(Library { id: r.get(0)?, name: r.get(1)?, everyone: r.get(2)?, lookups: r.get(3)?, scenes: 0, missing: 0, bytes: 0, folders: vec![] }))?.collect::<rusqlite::Result<_>>()?;
            all.retain(|l| who.sees_library(l.id));
            for l in &mut all {
                let mut q = c.prepare_cached("SELECT r.id,r.path,count(x.scene_id),count(x.scene_id) FILTER (WHERE f.missing_since IS NOT NULL),coalesce(sum(f.size) FILTER (WHERE f.missing_since IS NULL),0)
                    FROM roots r LEFT JOIN folders d ON d.root_id=r.id LEFT JOIN files f ON f.folder_id=d.id LEFT JOIN (SELECT id scene_id,file_id FROM scenes) x ON x.file_id=f.id WHERE r.library_id=?1 GROUP BY r.id ORDER BY r.path")?;
                let mut rows = q.query([l.id])?;
                while let Some(r) = rows.next()? { l.folders.push(Folder { id: r.get(0)?, path: r.get(1)?, scenes: r.get(2)?, connected: false }); l.scenes += r.get::<_, i64>(2)?; l.missing += r.get::<_, i64>(3)?; l.bytes += r.get::<_, i64>(4)?; }
            }
            Ok(all)
        })?;
        for f in all.iter_mut().flat_map(|l| &mut l.folders) { f.connected = std::fs::read_dir(&f.path).is_ok_and(|mut d| f.scenes == 0 || d.next().is_some()); }
        Ok(Json(all))
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"name": "Home videos", "everyone": true}))]
struct MakeLibrary { name: String, /** False to see it alone */ #[serde(default = "yes")] everyone: bool }
fn yes() -> bool { true }
#[derive(Serialize, ToSchema)]
struct MadeId { id: i64 }
pub(crate) fn free(c: &Connection, name: &str, id: i64) -> Result<()> {
    if c.query_row("SELECT EXISTS(SELECT 1 FROM libraries WHERE name=?1 COLLATE NOCASE AND id<>?2)", params![name, id], |r| r.get(0))? { return Err(Problem::field("name", "There is a library with this name").into()); }
    Ok(())
}
/// Make a library
#[utoipa::path(post, path = "/libraries", tag = "Server", request_body = MakeLibrary, responses((status = 201, body = MadeId)))]
async fn make_library(State(a): S, who: Who, Json(b): Json<MakeLibrary>) -> R<(StatusCode, Json<MadeId>)> {
    who.must_administer()?;
    let name = named(&b.name)?;
    blocking(move || a.db.write(|c| {
        free(c, &name, 0)?;
        c.execute("INSERT INTO libraries(name,everyone) VALUES(?1,?2)", params![name, b.everyone])?;
        let id = c.last_insert_rowid();
        if !b.everyone { c.execute("INSERT INTO library_people VALUES(?1,?2)", [id, who.id])?; }
        Ok((StatusCode::CREATED, Json(MadeId { id })))
    })).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"name": "Home videos"}))]
struct ChangeLibrary { name: Option<String>, everyone: Option<bool>, lookups: Option<bool> }
/// Rename a library, or change whether everyone sees it and whether services may be asked about it
#[utoipa::path(patch, path = "/libraries/{id}", tag = "Server", params(("id" = i64, Path)), request_body = ChangeLibrary, responses((status = 204, description = "Changed")))]
async fn change_library(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<ChangeLibrary>) -> R<StatusCode> {
    who.must_administer()?;
    let name = b.name.as_deref().map(named).transpose()?;
    blocking(move || a.db.write(|c| {
        let there: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM libraries WHERE id=?1)", [id], |r| r.get(0))?;
        found((there && who.sees_library(id)).then_some(()))?;
        if let Some(n) = &name { free(c, n, id)?; c.execute("UPDATE libraries SET name=?2 WHERE id=?1", params![id, n])?; }
        if let Some(l) = b.lookups { c.execute("UPDATE libraries SET lookups=?2 WHERE id=?1", params![id, l])?; }
        if let Some(e) = b.everyone {
            c.execute("UPDATE libraries SET everyone=?2 WHERE id=?1", params![id, e])?;
            // Whoever hides it from the others still sees it.
            if !e { c.execute("INSERT OR IGNORE INTO library_people VALUES(?1,?2)", [id, who.id])?; }
        }
        Ok(StatusCode::NO_CONTENT)
    })).await
}
/// Remove a library that has no folders
#[utoipa::path(delete, path = "/libraries/{id}", tag = "Server", params(("id" = i64, Path)), responses((status = 204, description = "Removed")))]
async fn remove_library(State(a): S, who: Who, Path(id): Path<i64>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || a.db.write(|c| {
        found(who.sees_library(id).then_some(()))?;
        if c.query_row("SELECT EXISTS(SELECT 1 FROM roots WHERE library_id=?1)", [id], |r| r.get(0))? { return Err(Problem::field("id", "Remove its folders first").into()); }
        found((c.execute("DELETE FROM libraries WHERE id=?1", [id])? > 0).then_some(StatusCode::NO_CONTENT))
    })).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"path": "/mnt/videos"}))]
struct AddFolder { /** Its whole address, on the computer Alcova runs on */ path: String }
pub(crate) fn folder_path(a: &App, path: &str) -> Result<std::path::PathBuf> {
    let p = scan::usable(path).map_err(|e| Problem::field("path", e.to_string()))?;
    p.to_str().ok_or_else(|| Problem::field("path", "The address has to be valid text"))?;
    let own = std::fs::canonicalize(&a.data)?;
    if std::fs::canonicalize(&p)?.starts_with(&own) { return Err(Problem::field("path", "Alcova keeps its own files there").into()); }
    Ok(p)
}

pub(crate) fn register_folder(c: &Connection, id: i64, p: std::path::PathBuf) -> Result<i64> {
    let others: Vec<String> = c.prepare("SELECT path FROM roots")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    if others.iter().any(|o| p.starts_with(o) || std::path::Path::new(o).starts_with(&p)) { return Err(Problem::field("path", "This folder, or one in or around it, is in a library already").into()); }
    c.execute("INSERT INTO roots(library_id,path) VALUES(?1,?2)", params![id, p.to_str()])?;
    let folder = c.last_insert_rowid();
    work::add(c, &work::scan(&work::Scan { mode: Mode::Path, path: Some(p), force: false }, 0)?)?;
    Ok(folder)
}

/// Add a folder to a library. Alcova looks through it right away, and only ever reads it
#[utoipa::path(post, path = "/libraries/{id}/folders", tag = "Server", params(("id" = i64, Path)), request_body = AddFolder, responses((status = 201, body = MadeId)))]
async fn add_folder(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<AddFolder>) -> R<(StatusCode, Json<MadeId>)> {
    who.must_administer()?;
    blocking(move || {
        let p = folder_path(&a, &b.path)?;
        let folder = a.db.write(|c| {
            found((who.sees_library(id) && c.query_row("SELECT EXISTS(SELECT 1 FROM libraries WHERE id=?1)", [id], |r| r.get(0))?).then_some(()))?;
            register_folder(c, id, p)
        })?;
        a.work.changed();
        Ok((StatusCode::CREATED, Json(MadeId { id: folder })))
    }).await
}
/// Take a folder out of its library, with the scenes in it and their ratings and history. The files stay as they are
#[utoipa::path(delete, path = "/folders/{id}", tag = "Server", params(("id" = i64, Path)), responses((status = 204, description = "Removed from the library")))]
async fn remove_folder(State(a): S, who: Who, Path(id): Path<i64>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || {
        let touched = a.db.write(|c| {
            let library: Option<i64> = c.query_row("SELECT library_id FROM roots WHERE id=?1", [id], |r| r.get(0)).optional()?;
            found(library.filter(|l| who.sees_library(*l)))?;
            let touched: Vec<i64> = c.prepare("SELECT DISTINCT x.scene_id FROM scene_files x JOIN files f ON f.id=x.file_id JOIN folders d ON d.id=f.folder_id WHERE d.root_id=?1")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            c.execute("DELETE FROM roots WHERE id=?1", [id])?;
            for s in &touched {
                // One that also has a file elsewhere goes on with that.
                if c.prepare_cached("DELETE FROM scenes WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM scene_files WHERE scene_id=?1)")?.execute([s])? == 0 { scan::choose_file(c, *s)?; crate::scenes::words_changed(c, *s)?; }
            }
            Ok(touched)
        })?;
        a.library_changed(&touched)?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct InFolder { /** Leave it out for the beginning */ #[param(example = "/")] path: Option<String> }
#[derive(Serialize, ToSchema)]
struct Inside { path: String, /** The folder it is in */ up: Option<String>, /** Whole addresses */ folders: Vec<String>, /** Videos directly in it */ videos: usize, /** Databases directly in it, such as Stash's. Whole addresses */ databases: Vec<String> }
/// Look around in the folders of the computer Alcova runs on, to choose one
#[utoipa::path(get, path = "/server/folders", tag = "Server", params(InFolder), responses((status = 200, body = Inside)))]
async fn look_in_folder(who: Who, Query(q): Query<InFolder>) -> R<Json<Inside>> {
    who.must_administer()?;
    blocking(move || {
        let start = || if cfg!(windows) { ('A'..='Z').map(|d| format!("{d}:\\")).find(|d| std::path::Path::new(d).is_dir()).unwrap_or_default() } else { "/".into() };
        let p = scan::usable(&q.path.filter(|p| !p.is_empty()).unwrap_or_else(start)).map_err(|e| Problem::field("path", e.to_string()))?;
        let (mut folders, mut databases, mut videos) = (vec![], vec![], 0);
        for e in std::fs::read_dir(&p).map_err(|_| Problem::field("path", "Alcova may not open this folder"))?.flatten().take(20_000) {
            let Ok(name) = e.file_name().into_string() else { continue };
            // Stash keeps its own things in a hidden folder.
            if name.starts_with(['.', '$']) && name != ".stash" { continue; }
            if e.path().is_dir() { folders.push(e.path().to_string_lossy().into_owned()); }
            else if name.rsplit_once('.').is_some_and(|x| crate::media::VIDEO.iter().any(|v| x.1.eq_ignore_ascii_case(v))) { videos += 1; }
            else if crate::stash_find::is_database(&name) { databases.push(e.path().to_string_lossy().into_owned()); }
        }
        databases.sort();
        folders.sort_by_key(|f| f.to_lowercase());
        // Windows has no folder that holds all disks.
        if cfg!(windows) && p.parent().is_none() { folders.extend(('A'..='Z').map(|d| format!("{d}:\\")).filter(|d| std::path::Path::new(d) != p && std::path::Path::new(d).is_dir())); }
        Ok(Json(Inside { up: p.parent().map(|u| u.to_string_lossy().into_owned()), path: p.to_string_lossy().into_owned(), folders, videos, databases }))
    }).await
}

// Scans ----------------------------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
struct PastScan { id: i64, mode: Mode, started_at: i64, took_ms: i64, found: Found, /** Why nothing was changed, if it didn't work */ error: Option<String> }
/// What the last scans found, latest first. Quick ones that found nothing are left out
#[utoipa::path(get, path = "/scans", tag = "Server", responses((status = 200, body = Vec<PastScan>)))]
async fn scans(State(a): S, who: Who) -> R<Json<Vec<PastScan>>> {
    who.must_administer()?;
    blocking(move || a.db.read(|c| {
        let all: Vec<PastScan> = c.prepare("SELECT mode,started_at,took_ms,found,error,id FROM scans ORDER BY id DESC LIMIT 500")?.query_map([], |r| Ok(PastScan { id: r.get(5)?, mode: match r.get::<_, String>(0)?.as_str() { "full" => Mode::Full, "path" => Mode::Path, _ => Mode::Quick }, started_at: r.get(1)?, took_ms: r.get(2)?, found: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(), error: r.get(4)? }))?.collect::<rusqlite::Result<_>>()?;
        // The latest always counts, so one can see that it ran.
        let says = |s: &PastScan| s.error.is_some() || s.found.added + s.found.changed + s.found.moved + s.found.missing + s.found.returned > 0;
        Ok(Json(all.into_iter().enumerate().filter(|(i, s)| *i == 0 || says(s)).map(|x| x.1).take(20).collect()))
    })).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({}))]
struct TryScan { /** Folders on the server, also ones that are in no library yet. Without them, those of all libraries */ folders: Option<Vec<String>> }
#[derive(Serialize, ToSchema)]
struct TriedScan { videos: usize, folders: usize, took_ms: i64, /** False if it was stopped after a minute, before it had seen everything */ whole: bool }
#[derive(Serialize, ToSchema)]
struct SoFar { videos: usize, folders: usize }
/// The trial looks that run, by where the server keeps its data.
static TRYING: std::sync::Mutex<std::collections::BTreeMap<std::path::PathBuf, Arc<scan::Seen>>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
/// How far a look that is being tried is. Null if none is
#[utoipa::path(get, path = "/scans/try", tag = "Server", responses((status = 200, body = Option<SoFar>)))]
async fn trying(State(a): S, who: Who) -> R<Json<Option<SoFar>>> {
    who.must_administer()?;
    Ok(Json(TRYING.lock().unwrap().get(&a.data).map(|s| SoFar { videos: s.videos.load(Relaxed), folders: s.folders.load(Relaxed) })))
}
/// The folders that were looked through as a whole since the server started, with where the videos are
///
/// It can be asked while a look goes on, and then shows how far it is. Looks that only check which folders changed don't count.
#[utoipa::path(get, path = "/scans/tree", tag = "Server", responses((status = 200, body = Vec<crate::tree::ScanTree>)))]
async fn scan_tree(State(a): S, who: Who) -> R<Json<Vec<crate::tree::ScanTree>>> {
    who.must_administer()?;
    blocking(move || Ok(Json(crate::tree::show(&a.work.trees)))).await
}
/// Try how long it takes to go through every video, to choose how often to look. Nothing is added or changed
#[utoipa::path(post, path = "/scans/try", tag = "Server", request_body = TryScan, responses((status = 200, body = TriedScan)))]
async fn try_scan(State(a): S, who: Who, Json(b): Json<TryScan>) -> R<Json<TriedScan>> {
    who.must_administer()?;
    blocking(move || {
        let folders: Vec<std::path::PathBuf> = match b.folders {
            Some(f) => f.iter().map(|p| scan::usable(p).map_err(|e| Problem::field("folders", e.to_string()).into())).collect::<R<_>>()?,
            None => a.db.read(|c| Ok(c.prepare("SELECT path FROM roots")?.query_map([], |r| Ok(r.get::<_, String>(0)?.into()))?.collect::<rusqlite::Result<_>>()?))?,
        };
        let began = std::time::Instant::now();
        let seen = Arc::new(scan::Seen::default());
        TRYING.lock().unwrap().insert(a.data.clone(), seen.clone());
        let whole = scan::try_out(&folders, &scan::skips(&a.work.settings().skip), Duration::from_secs(60), &seen, &a.work.trees);
        let took_ms = began.elapsed().as_millis() as i64;
        // Another one may have begun meanwhile.
        let mut all = TRYING.lock().unwrap();
        if all.get(&a.data).is_some_and(|s| Arc::ptr_eq(s, &seen)) { all.remove(&a.data); }
        Ok(Json(TriedScan { videos: seen.videos.load(Relaxed), folders: seen.folders.load(Relaxed), took_ms, whole: whole? }))
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({}))]
struct StartScan {
    /// Only this folder, or the one this file is in. For programs that know what they just saved: it isn't waited for
    path: Option<String>,
    /// Also when a large part of the library is gone, which otherwise changes nothing
    #[serde(default)] force: bool,
    /// Only in folders that changed since the last time, as Alcova does by itself. Not with a path
    #[serde(default)] quick: bool,
}
/// Look for new, changed and missing files now
#[utoipa::path(post, path = "/scans", tag = "Server", request_body = StartScan, responses((status = 202, description = "It starts as soon as a running one is done")))]
async fn start_scan(State(a): S, who: Who, Json(b): Json<StartScan>) -> R<StatusCode> {
    who.must_edit()?;
    blocking(move || {
        let path = match &b.path {
            Some(p) => {
                let p = std::path::Path::new(p.trim());
                let p: std::path::PathBuf = if p.is_file() { p.parent().unwrap_or(p) } else { p }.components().collect();
                // The same answer whether it's in no library or in one they can't see.
                let roots: Vec<(String, i64)> = a.db.read(|c| Ok(c.prepare("SELECT path,library_id FROM roots")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?))?;
                let up = p.components().any(|c| matches!(c, std::path::Component::ParentDir));
                if up || !roots.iter().any(|(r, l)| p.starts_with(r) && who.sees_library(*l)) { return Err(Problem::field("path", "This isn't in a library").into()); }
                Some(p)
            }
            None => None,
        };
        a.db.write(|c| work::add(c, &work::scan(&work::Scan { mode: if path.is_some() { Mode::Path } else if b.quick { Mode::Quick } else { Mode::Full }, path, force: b.force }, 0)?))?;
        a.work.changed();
        Ok(StatusCode::ACCEPTED)
    }).await
}

// Work -----------------------------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
struct Jobs { running: Vec<Running>, waiting: Vec<Waiting>, /** At most 100 */ failed: Vec<Failed>, failed_total: i64, paused: bool, /** The last 50 that ended since the server started, newest first */ recent: Vec<crate::log::Done> }
#[derive(Serialize, ToSchema)]
struct Running { id: i64, /** `scan`, `read` or `pictures` */ kind: String, /** A part of the kind's work only: `cards` makes moment pictures small for cards */ only: Option<String>, /** The file it is about */ name: Option<String>, /** Its scene's own title, if it was given one */ title: Option<String>, /** Its scene's cover */ cover: Option<String>, since: i64, /** From 0 to 1, if known */ done: Option<f64>, /** How many files a scan has looked at so far */ files: Option<i64>, /** Set once the picture helper is ready to start */ pictures: Option<work::PictureProgress>, parts: Vec<crate::log::Part>, /** What a plugin says it is doing */ note: Option<String>, /** The last picture a plugin showed of its work. It changes with each new one */ #[schema(example = "/api/v1/jobs/12/glimpse?n=3")] glimpse: Option<String>,
    /** The plugin that does it, and what */ by: Option<By>, /** The scene it is about */ scene: Option<i64>, /** The performer it is about */ performer: Option<i64>, /** The worker machine that does it */ machine: Option<String>, /** About how many seconds are left, once that can be said */ left: Option<i64> }
/// Whose work it is, when a plugin does it.
#[derive(Serialize, ToSchema, Clone)]
pub struct By { pub plugin: String, pub name: String, /** `moments`, `frame-embeddings`, `exact-moments` for those a plugin asked for, `picture-answers`, `portrait-clip`, `recommendations`, `learning` and `exam-pictures` for what it learns, `suggestions` when it looks for scenes, or `trial` when it tries how fast it is */ pub task: String }
#[derive(Serialize, ToSchema)]
struct Waiting { kind: String, /** As for running work. For a plugin: its id and task */ only: Option<String>, /** Waiting, those running not counted */ count: i64, /** Ended since there was none of it to do */ done: i64, /** The plugin that does it, and what */ #[serde(skip_serializing_if = "Option::is_none")] by: Option<By>, /** Why none of it is done meanwhile */ #[serde(skip_serializing_if = "Option::is_none")] held: Option<Held>, /** With `cant_start`: what is wrong, and when it is tried again */ #[serde(skip_serializing_if = "Option::is_none")] cant: Option<crate::holds::Stuck> }
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Held { /** Its plugin is off */ Off, /** Its plugin works on other computers only, and none is chosen for it */ NoMachine, /** Those it works on are asleep, off or unreachable */ Asleep, /** Its program can't start where it runs, or isn't set up there. It is tried again by itself */ CantStart }
pub fn held(c: &rusqlite::Connection, plugin: &str) -> Result<Option<Held>> {
    let row: Option<(String, String)> = c.prepare_cached("SELECT state,place FROM plugins WHERE id=?1")?.query_row([plugin], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    let Some((state, place)) = row else { return Ok(Some(Held::Off)) };
    if state != "on" { return Ok(Some(Held::Off)) }
    if place != "away" { return Ok(None) }
    let seen: Vec<Option<i64>> = c.prepare_cached("SELECT w.seen_at FROM plugin_workers p JOIN workers w ON w.id=p.worker WHERE p.plugin=?1")?.query_map([plugin], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(if seen.is_empty() { Some(Held::NoMachine) } else { seen.iter().all(|s| s.is_none() || crate::wake::asleep(*s)).then_some(Held::Asleep) })
}
#[derive(Serialize, ToSchema)]
struct Failed { id: i64, kind: String, name: Option<String>, error: String, /** The plugin that tried, and what */ by: Option<By>, /** Its scene's own title, if it was given one */ title: Option<String>, scene: Option<i64>, performer: Option<i64> }
/// What a piece of work is about, as far as someone can see it.
#[derive(Default)]
struct About { name: Option<String>, library: Option<i64>, title: Option<String>, cover: Option<String>, scene: Option<i64>, performer: Option<i64> }
fn about(a: &App, c: &rusqlite::Connection, who: &Viewer, kind: &str, only: Option<&str>, item: i64) -> Result<About> {
    if only.is_some_and(|o| kind == "plugin" && o.ends_with(":portrait-clip")) {
        let name = a.index.name(c, who, "performers", item);
        let cover = if name.is_some() { c.prepare_cached("SELECT picture FROM performers WHERE id=?1")?.query_row([item], |r| r.get(0)).optional()?.flatten() } else { None };
        return Ok(About { performer: name.as_ref().map(|_| item), name, cover, ..Default::default() })
    }
    let like = work::like(kind, only);
    let (name, library) = work::file_of(c, like, item)?.map_or((None, None), |(n, l)| (Some(n), Some(l)));
    let (title, cover) = work::scene_of(c, like, item)?.unwrap_or_default();
    Ok(About { scene: (like == "pictures" && name.is_some()).then_some(item), name, library, title, cover, performer: None })
}
fn can_see_job(who: &Viewer, kind: &str, library: Option<i64>) -> bool {
    who.libraries.as_ref().is_none_or(|seen| !matches!(kind, "pictures" | "read") || library.is_some_and(|l| seen.contains(&l)))
}
/// What is being done in the background, what waits, and what didn't work
#[utoipa::path(get, path = "/jobs", tag = "Server", responses((status = 200, body = Jobs)))]
async fn jobs(State(a): S, who: Who) -> R<Json<Jobs>> {
    who.must_administer()?;
    blocking(move || {
        let mut now: Vec<(i64, work::Now)> = a.work.now.lock().unwrap().iter().map(|(i, n)| (*i, n.clone())).collect();
        now.sort_by_key(|n| n.0);
        let mut names = std::collections::HashMap::<String, String>::new();
        let mut by = |kind: &str, only: Option<&str>| -> Option<By> {
            let (id, task) = only.filter(|_| ["plugin", crate::learn::KIND].contains(&kind))?.split_once(':')?;
            let name = names.entry(id.into()).or_insert_with(|| crate::plugins::manifest(&a, id).ok().flatten().map_or(id.into(), |m| m.name)).clone();
            Some(By { plugin: id.into(), name, task: task.into() })
        };
        a.db.read(|c| {
            let mut running = Vec::new();
            for (id, n) in now {
                let x = about(&a, c, &who.viewer, n.kind, n.only.as_deref(), n.item)?;
                if can_see_job(&who.viewer, work::like(n.kind, n.only.as_deref()), x.library) { running.push(Running { id, by: by(n.kind, n.only.as_deref()), left: n.left(), kind: n.kind.into(), only: n.only, name: x.name, title: x.title, cover: x.cover, scene: x.scene, performer: x.performer, machine: n.machine, since: n.since, done: n.done, files: n.files, pictures: n.pictures, parts: if n.kind == "pictures" { n.parts } else { vec![] }, note: n.note, glimpse: n.glimpse.map(|g| format!("/api/v1/jobs/{id}/glimpse?n={}", g.n)) }); }
            }
            // Apply the same library scope before aggregating or limiting rows.
            let libraries = who.viewer.libraries.as_ref().map(serde_json::to_string).transpose()?;
            let visible = format!("WITH named AS (SELECT *,{} part,CASE WHEN kind='plugin' AND json_extract(options,'$.kind') IN ('moments','frame-embeddings','picture-answers') THEN 'pictures' ELSE kind END alike FROM jobs), visible AS (SELECT j.*,f.name FROM named j
                LEFT JOIN files f ON f.id=CASE j.alike WHEN 'read' THEN j.item WHEN 'pictures' THEN (SELECT file_id FROM scenes WHERE id=j.item) END
                LEFT JOIN folders d ON d.id=f.folder_id LEFT JOIN roots r ON r.id=d.root_id
                WHERE ?1 IS NULL OR j.alike NOT IN ('read','pictures') OR r.library_id IN (SELECT value FROM json_each(?1)))", work::PART);
            // A scan planned for later, when files have been written, isn't something to wait for now.
            let waiting = c.prepare_cached(&format!("{visible} SELECT kind,part,count(*) FROM visible WHERE state='waiting' AND NOT (kind='scan' AND run_after>unixepoch()) GROUP BY 1,2 ORDER BY kind DESC,2"))?.query_map([&libraries], |r| Ok(Waiting { kind: r.get(0)?, only: r.get(1)?, count: r.get(2)?, done: 0, by: None, held: None, cant: None }))?.collect::<rusqlite::Result<Vec<_>>>()?;
            // What has ended counts too, so progress shows; a batch whose last ones are running has nothing waiting.
            let mut waiting = waiting;
            for ((kind, only), done) in a.work.batches.lock().unwrap().iter() {
                match waiting.iter_mut().find(|w| &w.kind == kind && &w.only == only) { Some(w) => w.done = *done, None => waiting.push(Waiting { kind: kind.clone(), only: only.clone(), count: 0, done: *done, by: None, held: None, cant: None }) }
            }
            for w in &mut waiting { w.by = by(&w.kind, w.only.as_deref()); if w.count > 0 && let Some(b) = &w.by { w.held = crate::holds::held(&a, c, &b.plugin)?; if w.held == Some(Held::CantStart) { w.cant = crate::holds::stuck(&a, c, &b.plugin)?; } } }
            waiting.sort_by(|x, y| y.kind.cmp(&x.kind).then(x.only.cmp(&y.only)));
            let rows: Vec<(i64, String, Option<String>, i64, Option<String>, String)> = c.prepare_cached(&format!("{visible} SELECT id,kind,part,item,name,coalesce(error,'') FROM visible WHERE state='failed' ORDER BY id DESC LIMIT 100"))?
                .query_map([&libraries], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<rusqlite::Result<_>>()?;
            let mut failed = vec![];
            for (id, kind, only, item, name, error) in rows {
                let x = about(&a, c, &who.viewer, &kind, only.as_deref(), item)?;
                failed.push(Failed { id, by: by(&kind, only.as_deref()), name: name.or(x.name), title: x.title, scene: x.scene, performer: x.performer, kind, error });
            }
            let failed_total = c.query_row(&format!("{visible} SELECT count(*) FROM visible WHERE state='failed'"), [&libraries], |r| r.get(0))?;
            let mut recent = vec![];
            for mut d in crate::log::recent().into_iter().filter(|d| can_see_job(&who.viewer, work::like(&d.kind, d.only.as_deref()), d.library)) {
                let x = about(&a, c, &who.viewer, &d.kind, d.only.as_deref(), d.item)?;
                d.by = by(&d.kind, d.only.as_deref()); d.name = d.name.or(x.name); d.title = x.title; d.scene = x.scene; d.performer = x.performer;
                recent.push(d);
            }
            Ok(Json(Jobs { running, waiting, failed, failed_total, paused: a.work.settings.lock().unwrap().paused, recent }))
        })
    }).await
}
/// The last picture a running plugin job showed of its work
#[utoipa::path(get, path = "/jobs/{id}/glimpse", tag = "Server", params(("id" = i64, Path)), responses((status = 200, content_type = "image/webp", body = Vec<u8>), (status = 404, description = "It isn't running, or showed none")))]
async fn glimpse(State(a): S, who: Who, Path(id): Path<i64>) -> R<Response> {
    who.must_administer()?;
    // Only plugins show pictures, and their jobs belong to no library.
    let g = a.work.now.lock().unwrap().get(&id).filter(|n| can_see_job(&who.viewer, n.kind, None)).and_then(|n| n.glimpse.clone()).ok_or_else(Problem::not_found)?;
    Ok(([(axum::http::header::CONTENT_TYPE, "image/webp"), (axum::http::header::CACHE_CONTROL, "private, no-store")], g.webp.clone()).into_response())
}
/// Try everything again that didn't work
#[utoipa::path(post, path = "/jobs/retry", tag = "Server", responses((status = 204, description = "It waits for its turn")))]
async fn retry(State(a): S, who: Who) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || { a.db.write(|c| Ok(c.execute("UPDATE OR IGNORE jobs SET state='waiting',attempts=0,run_after=0,error=NULL WHERE state='failed'", [])?))?; a.work.changed(); Ok(StatusCode::NO_CONTENT) }).await
}
/// Forget what didn't work
#[utoipa::path(delete, path = "/jobs/failed", tag = "Server", responses((status = 204, description = "Forgotten")))]
async fn forget_failed(State(a): S, who: Who) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || { a.db.write(|c| Ok(c.execute("DELETE FROM jobs WHERE state='failed'", [])?))?; a.work.changed(); Ok(StatusCode::NO_CONTENT) }).await
}
#[derive(Serialize, ToSchema)]
struct HowMany { scenes: usize }
/// Make covers, previews and timeline pictures for every scene that lacks some. New files go first
#[utoipa::path(post, path = "/scenes/make-pictures", tag = "Server", responses((status = 202, body = HowMany)))]
async fn make_pictures(State(a): S, who: Who) -> R<(StatusCode, Json<HowMany>)> {
    who.must_administer()?;
    blocking(move || Ok((StatusCode::ACCEPTED, Json(HowMany { scenes: work::make_missing(&a)? })))).await
}
/// Remove scenes whose files are all gone, with their ratings and history
#[utoipa::path(post, path = "/scenes/forget-missing", tag = "Server", responses((status = 200, body = HowMany)))]
async fn forget_missing(State(a): S, who: Who) -> R<Json<HowMany>> {
    who.must_administer()?;
    blocking(move || {
        let all: Vec<i64> = a.db.read(|c| Ok(c.prepare("SELECT s.id FROM scenes s WHERE EXISTS(SELECT 1 FROM scene_files WHERE scene_id=s.id) AND NOT EXISTS(SELECT 1 FROM scene_files x JOIN files f ON f.id=x.file_id WHERE x.scene_id=s.id AND f.missing_since IS NULL)")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
        let mine: Vec<i64> = all.into_iter().filter(|s| a.index.can_see(&who.viewer, *s)).collect();
        Ok(Json(HowMany { scenes: work::forget(&a, &mine)? }))
    }).await
}

// Settings and events --------------------------------------------------------------------------

/// The settings of the server
#[utoipa::path(get, path = "/settings", tag = "Server", responses((status = 200, body = Settings)))]
async fn settings(State(a): S, who: Who) -> R<Json<Settings>> { who.must_administer()?; Ok(Json(a.work.settings.lock().unwrap().clone())) }
/// Change settings of the server. Send only what changes
#[utoipa::path(patch, path = "/settings", tag = "Server", request_body(content = Object, example = json!({"check": "often"})), responses((status = 200, body = Settings)))]
async fn change_settings(State(a): S, who: Who, Json(b): Json<Value>) -> R<Json<Settings>> {
    who.must_administer()?;
    blocking(move || Ok(Json(work::change_settings(&a, b.as_object().expect("Json only lets objects through"))?))).await
}

/// Tells what changed, as it happens
///
/// A stream of server-sent events. `{"library": 12}` is the library's revision: if it is newer than what you show, ask again.
/// `{"work": true}` says that `GET /jobs` and `GET /new-scenes` have something new; only those who may edit get it. The first one tells the current revision.
#[utoipa::path(get, path = "/events", tag = "Server", responses((status = 200, description = "One event per change, at most about three a second", content_type = "text/event-stream")))]
async fn events(State(a): S, who: Who) -> Response {
    let rx = a.work.events.subscribe();
    let first = futures_util::stream::once({ let r = a.revision.load(Relaxed); async move { json!({"library": r}) } });
    let rest = futures_util::stream::unfold((rx, a, who), |(mut rx, a, who)| async move {
        loop {
            let (mut library, mut work) = (false, false);
            let mut note = |e: std::result::Result<Event, RecvError>| match e {
                Ok(Event::Library(_)) => library = true,
                Ok(Event::Work) => work = true,
                Err(RecvError::Lagged(_)) => (library, work) = (true, true),
                Err(RecvError::Closed) => {}
            };
            note(rx.recv().await);
            // Many small changes become one.
            tokio::time::sleep(Duration::from_millis(300)).await;
            while let Ok(e) = rx.try_recv() { note(Ok(e)); }
            let mut say = serde_json::Map::new();
            if library { say.insert("library".into(), a.revision.load(Relaxed).into()); }
            if work && who.must_edit().is_ok() { say.insert("work".into(), true.into()); }
            if !say.is_empty() { return Some((Value::from(say), (rx, a, who))); }
        }
    });
    let all = first.chain(rest).map(|v| sse::Event::default().json_data(v));
    sse::Sse::new(all).keep_alive(sse::KeepAlive::new().interval(Duration::from_secs(25))).into_response()
}
