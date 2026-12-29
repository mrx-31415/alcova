//! Files that can go are moved to a folder beside the library, from where they can come back. Off until an administrator turns
//! it on. This is the only place that ever touches a video file, and only on request: a scan never does.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::duplicates;
use crate::problem::{Json, Problem, R};
use crate::media::{self, Question};
use crate::unreadable::{self, Reason};
use crate::{App, db, scan, scenes, system, work};
use anyhow::{Context, Result, bail, ensure};
use axum::extract::State;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(list, put)).routes(routes!(put_unreadable)).routes(routes!(restore)).routes(routes!(empty)) }

/// In the folder of a library, so on the same disk: moving is instant. A scan passes over names that start with a dot.
pub const FOLDER: &str = ".alcova-trash";
const KEPT: &str = "in_trash";
/// One at a time: two people pressing the same button must not both move a file.
static ONE: Mutex<()> = Mutex::new(());

/// One file in the trash. Written down before it is moved, so that a power cut in between loses nothing.
#[derive(Serialize, Deserialize, Clone)]
struct Entry { file: i64, /** None for a file that never could be read */ scene: Option<i64>, library: i64, from: PathBuf, to: PathBuf, size: i64, at: i64, /** Why it couldn't be read, if that is why it is here */ #[serde(default)] reason: Option<Reason> }
fn entries(c: &Connection) -> Result<Vec<Entry>> { Ok(db::setting_in(c, KEPT)?.unwrap_or_default()) }
fn forget(c: &Connection, file: i64) -> Result<()> { let mut all = entries(c)?; all.retain(|e| e.file != file); db::set_setting(c, KEPT, &all) }

#[derive(Serialize, ToSchema)]
struct Trash { /** Whether the setting `trash` is on */ on: bool, /** The last one first */ files: Vec<InTrash>, /** Bytes that emptying it would free */ size: i64 }
#[derive(Serialize, ToSchema)]
struct InTrash { id: i64, name: String, /** Where it was, and goes back to */ path: String, size: i64, /** When it was moved here */ at: i64, scene: Option<i64>, /** The scene it is a file of, if that is still there */ title: Option<String>, /** What was wrong with it, if it is here because it couldn't be read */ reason: Option<Reason>, /** Whether its scene has no other file. The scene stays, without a video */ last: bool }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"files": [7]}))]
struct TrashFiles { /** At most a thousand */ files: Vec<i64> }
#[derive(Serialize, ToSchema)]
struct Trashed { /** Those it worked for */ files: Vec<i64>, /** The others, and why not */ failed: Vec<NotTrashed> }
#[derive(Serialize, ToSchema)]
struct NotTrashed { file: i64, name: String, why: String }

fn name(p: &Path) -> String { p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }
fn place(c: &Connection, file: i64) -> Result<(PathBuf, PathBuf, i64)> {
    let (root, folder, name, size): (String, String, String, i64) = c.prepare_cached("SELECT r.path,d.path,f.name,f.size FROM files f JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE f.id=?1")?
        .query_row([file], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    let root = PathBuf::from(root);
    Ok((if folder.is_empty() { root.join(&name) } else { root.join(folder).join(&name) }, root, size))
}
/// That this is the very file the library knows: there, a file of its own, and as large as it was.
fn as_known(p: &Path, size: i64) -> Result<fs::Metadata> {
    let m = fs::symlink_metadata(p).with_context(|| format!("“{}” isn’t there", name(p)))?;
    ensure!(!m.file_type().is_symlink(), "“{}” is a link to another place", name(p));
    ensure!(m.is_file(), "“{}” is not a file", name(p));
    ensure!(m.len() as i64 == size, "“{}” changed since Alcova last looked", name(p));
    Ok(m)
}
/// Two paths can lead to one file, such as a folder that is in the library twice. Moving one would take both.
fn apart(a: (&Path, &fs::Metadata), b: (&Path, &fs::Metadata)) -> bool {
    if fs::canonicalize(a.0).ok().is_none_or(|x| fs::canonicalize(b.0).ok().is_none_or(|y| x == y)) { return false; }
    // Two names of one file on purpose are fine: the other name stays.
    !system::one_file(a.1, b.1)
}
/// Moves without ever replacing anything.
fn rename(from: &Path, to: &Path) -> Result<()> {
    ensure!(fs::symlink_metadata(to).is_err(), "there is a file named “{}” already", name(to));
    fs::rename(from, to).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => anyhow::anyhow!("Alcova may not change that folder"),
        std::io::ErrorKind::CrossesDevices => anyhow::anyhow!("it is on another disk than the folder of the library"),
        _ => anyhow::anyhow!("it couldn’t be moved: {e}"),
    })
}

fn move_one(a: &App, file: i64, keep: i64) -> Result<Option<i64>> {
    let (from, root, size) = a.db.read(|c| place(c, file))?;
    let (kept, _, kept_size) = a.db.read(|c| place(c, keep))?;
    let (m, k) = (as_known(&from, size)?, as_known(&kept, kept_size).context("the one to keep can’t be checked")?);
    ensure!(apart((&from, &m), (&kept, &k)), "it is the same file as the one to keep, found in two places");
    into_trash(a, file, &from, &root, size, None)
}
/// Whether a file still can't be read. An error says why it has to stay.
fn check(a: &App, file: i64, p: &Path, root: &Path) -> Result<(i64, Reason)> {
    ensure!(unreadable::reached(root), "its folder can’t be reached. Is its disk connected?");
    // What it was when Alcova last looked doesn't matter here: it is looked at again now.
    let size = fs::symlink_metadata(p).with_context(|| format!("“{}” isn’t there", name(p)))?.len() as i64;
    let before = as_known(p, size)?;
    let said = match media::ask(&Question::About { path: p.into() }, Duration::from_secs(90), |_: serde_json::Value| Ok(())) {
        Ok(()) => {
            a.db.write(|c| work::add(c, &work::read(file)))?;
            a.work.changed();
            bail!("it can be read after all, so it stays");
        }
        Err(e) => format!("{e:#}"),
    };
    let reason = unreadable::why(p, &said);
    a.db.write(|c| unreadable::note(c, file, reason, &said))?;
    match reason {
        Reason::Gone => bail!("it isn’t there"),
        Reason::NotAllowed => bail!("Alcova may not open it, so it can’t tell what is in it"),
        Reason::Slow | Reason::Crashed | Reason::Other => bail!("Alcova couldn’t find out what is wrong with it: {said}"),
        Reason::Empty | Reason::CutOff | Reason::Damaged | Reason::NoVideo | Reason::Unknown => {}
    }
    let after = as_known(p, size)?;
    ensure!(system::untouched(&before, &after), "it was changed just now");
    Ok((size, reason))
}
/// Unlike a duplicate, a file that can't be read may be the only one of its scene: it plays nothing.
fn move_unreadable(a: &App, file: i64) -> Result<Option<i64>> {
    let (from, root, _) = a.db.read(|c| place(c, file))?;
    let (size, reason) = check(a, file, &from, &root)?;
    into_trash(a, file, &from, &root, size, Some(reason))
}
fn into_trash(a: &App, file: i64, from: &Path, root: &Path, size: i64, reason: Option<Reason>) -> Result<Option<i64>> {
    let dir = root.join(FOLDER);
    let may = |e: std::io::Error| match e.kind() { std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => anyhow::anyhow!("Alcova may not change that folder"), _ => anyhow::anyhow!("the trash folder couldn’t be made: {e}") };
    fs::create_dir_all(&dir).map_err(may)?;
    let own = dir.join(format!("{file}-{}", db::now()));
    fs::create_dir(&own).map_err(may)?;
    let to = own.join(name(from));
    let scene = a.db.write(|c| {
        let (scene, library): (Option<i64>, i64) = c.query_row("SELECT (SELECT scene_id FROM scene_files WHERE file_id=f.id),r.library_id FROM files f JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE f.id=?1", [file], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut all = entries(c)?;
        all.push(Entry { file, scene, library, from: from.into(), to: to.clone(), size, at: db::now(), reason });
        db::set_setting(c, KEPT, &all)?;
        gone(c, file, scene, true)?;
        Ok(scene)
    });
    let moved = scene.and_then(|s| rename(from, &to).map(|_| s));
    if moved.is_err() {
        a.db.write(|c| { forget(c, file)?; let s = scene_of(c, file)?; gone(c, file, s, false) })?;
        let _ = fs::remove_dir(&own);
    }
    moved
}
fn scene_of(c: &Connection, file: i64) -> Result<Option<i64>> { Ok(c.query_row("SELECT scene_id FROM scene_files WHERE file_id=?1", [file], |r| r.get(0)).optional()?) }
/// A file in the trash is like one that isn't there: its scene plays another.
fn gone(c: &Connection, file: i64, scene: Option<i64>, yes: bool) -> Result<()> {
    c.execute("UPDATE files SET missing_since=?2 WHERE id=?1", (file, yes.then(db::now)))?;
    let Some(scene) = scene else { return Ok(()) };
    scan::choose_file(c, scene)?;
    scenes::words_changed(c, scene)
}

fn restore_one(a: &App, e: &Entry) -> Result<Option<i64>> {
    // Not moved after all, as when the power went out just then.
    if fs::symlink_metadata(&e.to).is_err() && as_known(&e.from, e.size).is_ok() {} else {
        as_known(&e.to, e.size)?;
        if let Some(d) = e.from.parent() { fs::create_dir_all(d).with_context(|| format!("the folder “{}” couldn’t be made", name(d)))?; }
        rename(&e.to, &e.from)?;
        if let Some(d) = e.to.parent() { let _ = fs::remove_dir(d); }
    }
    a.db.write(|c| {
        forget(c, e.file)?;
        // Without its folder in the library it is only back on the disk.
        let scene = scene_of(c, e.file)?;
        gone(c, e.file, scene, false)?;
        Ok(scene)
    })
}

/// Deletes one for good. Only what is in a trash folder, is still the same, and whose scene has another file or never could play this one.
fn delete_one(a: &App, e: &Entry) -> Result<Option<i64>> {
    ensure!(e.to.parent().and_then(Path::parent).is_some_and(|d| d.ends_with(FOLDER)), "it isn’t in a trash folder");
    if fs::symlink_metadata(&e.to).is_ok() {
        as_known(&e.to, e.size)?;
        // Whatever happened since, such as scenes that were taken apart again: its scene has another file, and that is really there.
        let others = a.db.read(|c| {
            let ids: Vec<i64> = c.prepare_cached("SELECT y.file_id FROM scene_files x JOIN scene_files y ON y.scene_id=x.scene_id AND y.file_id<>x.file_id JOIN files f ON f.id=y.file_id WHERE x.file_id=?1 AND f.missing_since IS NULL")?.query_map([e.file], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            ids.into_iter().map(|f| place(c, f)).collect::<Result<Vec<_>>>()
        })?;
        if e.reason.is_none() && !others.iter().any(|(p, _, size)| as_known(p, *size).is_ok()) { bail!("its scene has no other file any more, so this may be the last one. Put it back first"); }
        fs::remove_file(&e.to).map_err(|x| anyhow::anyhow!("it couldn’t be deleted: {x}"))?;
        if let Some(d) = e.to.parent() { let _ = fs::remove_dir(d); }
    } else {
        // Someone emptied it by hand. A disk that is off looks the same, but then the folder of the trash is gone too.
        ensure!(e.to.parent().and_then(Path::parent).is_some_and(Path::is_dir), "its disk isn’t there");
        ensure!(fs::symlink_metadata(&e.from).is_err(), "it is still where it was. Put it back first");
    }
    a.db.write(|c| {
        forget(c, e.file)?;
        let scene = scene_of(c, e.file)?;
        c.execute("DELETE FROM files WHERE id=?1 AND missing_since IS NOT NULL AND NOT EXISTS(SELECT 1 FROM scenes WHERE file_id=?1)", [e.file])?;
        Ok(scene)
    })
}

/// Does it for each, and says what didn't work instead of stopping there.
fn each(a: &App, all: Vec<(i64, String)>, mut one: impl FnMut(i64) -> Result<Option<i64>>) -> Result<Trashed> {
    let (mut done, mut touched) = (Trashed { files: vec![], failed: vec![] }, BTreeSet::new());
    for (file, name) in all {
        match one(file) {
            Ok(s) => { done.files.push(file); touched.extend(s); }
            Err(e) => { tracing::warn!("trash: file {file}: {e:#}"); done.failed.push(NotTrashed { file, name, why: format!("{e:#}") }); }
        }
    }
    a.library_changed(&touched.into_iter().collect::<Vec<_>>())?;
    Ok(done)
}
fn some(b: &TrashFiles) -> R<BTreeSet<i64>> { if b.files.is_empty() || b.files.len() > 1000 { return Err(Problem::field("files", "One to a thousand files")); } Ok(b.files.iter().copied().collect()) }
/// Those of these that are in the trash and in a library this person sees.
fn chosen(a: &App, who: &Who, b: &TrashFiles) -> R<Vec<Entry>> {
    let want = some(b)?;
    let all: Vec<Entry> = a.db.read(entries)?.into_iter().filter(|e| want.contains(&e.file) && who.sees_library(e.library)).collect();
    if all.len() < want.len() { return Err(Problem::not_found()); }
    Ok(all)
}

/// What is in the trash
///
/// Only for administrators, as are the four below.
#[utoipa::path(get, path = "/trash", tag = "Server", responses((status = 200, body = Trash)))]
async fn list(State(a): S, who: Who) -> R<Json<Trash>> {
    who.must_administer()?;
    blocking(move || a.db.read(|c| {
        let mut files = vec![];
        for e in entries(c)?.into_iter().rev().filter(|e| who.sees_library(e.library)) {
            let scene = scene_of(c, e.file)?.or(e.scene);
            let last = scene_of(c, e.file)?.is_some_and(|s| Some(s) == scene) && !c.prepare_cached("SELECT EXISTS(SELECT 1 FROM scene_files x JOIN files f ON f.id=x.file_id WHERE x.scene_id=?1 AND x.file_id<>?2 AND f.missing_since IS NULL)")?.query_row([scene, Some(e.file)], |r| r.get::<_, bool>(0))?;
            let title = c.query_row("SELECT coalesce(s.title,f.name) FROM scenes s LEFT JOIN files f ON f.id=s.file_id WHERE s.id=?1", [scene], |r| r.get(0)).optional()?;
            files.push(InTrash { id: e.file, name: name(&e.from), path: e.from.to_string_lossy().into_owned(), size: e.size, at: e.at, scene, title, reason: e.reason, last });
        }
        Ok(Json(Trash { on: a.work.settings().trash, size: files.iter().map(|f| f.size).sum(), files }))
    })).await
}
/// Move files that can go to the trash
///
/// Only those in `/duplicates/extra`, and only with the setting `trash` on. The file to keep has to be there. Each is moved to a
/// folder `.alcova-trash` in the folder of its library, where it stays until someone empties the trash.
#[utoipa::path(post, path = "/trash", tag = "Server", request_body = TrashFiles, responses((status = 200, body = Trashed)))]
async fn put(State(a): S, who: Who, Json(b): Json<TrashFiles>) -> R<Json<Trashed>> {
    who.must_administer()?;
    blocking(move || {
        ensure!(a.work.settings().trash, "the trash is off. Turn it on under Settings, Folders and files");
        let want = some(&b)?;
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        // Asked again here: what was on the screen may be long gone.
        let can: Vec<(i64, i64)> = a.db.read(|c| duplicates::can_go(&a, c, &who))?.into_iter().filter(|(f, _)| want.contains(f)).collect();
        let names = a.db.read(|c| can.iter().map(|(f, _)| Ok((*f, name(&place(c, *f)?.0)))).collect::<Result<Vec<_>>>())?;
        let mut done = each(&a, names, |f| move_one(&a, f, can.iter().find(|x| x.0 == f).context("it can’t go")?.1))?;
        for f in want { if !can.iter().any(|x| x.0 == f) { done.failed.push(NotTrashed { file: f, name: String::new(), why: "it isn’t one that can go any more".into() }); } }
        Ok(Json(done))
    }).await
}
/// Move files that can't be read to the trash
///
/// Only those in `/files/unreadable`, and only with the setting `trash` on. Each is tried again just before it is moved. One that can be
/// read after all stays, and so does one that can't be reached or opened, as nothing can be said about what is in it. The scene of the
/// file stays too, also without another file.
#[utoipa::path(post, path = "/trash/unreadable", tag = "Server", request_body = TrashFiles, responses((status = 200, body = Trashed)))]
async fn put_unreadable(State(a): S, who: Who, Json(b): Json<TrashFiles>) -> R<Json<Trashed>> {
    who.must_administer()?;
    blocking(move || {
        ensure!(a.work.settings().trash, "the trash is off. Turn it on under Settings, Folders and files");
        let want = some(&b)?;
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let known: Vec<i64> = unreadable::known(&a, &who)?.into_iter().filter(|f| want.contains(f)).collect();
        let names = a.db.read(|c| known.iter().map(|f| Ok((*f, name(&place(c, *f)?.0)))).collect::<Result<Vec<_>>>())?;
        let mut done = each(&a, names, |f| move_unreadable(&a, f))?;
        for f in want { if !known.contains(&f) { done.failed.push(NotTrashed { file: f, name: String::new(), why: "it isn’t one that can’t be read any more".into() }); } }
        Ok(Json(done))
    }).await
}
/// Put files from the trash back where they were
#[utoipa::path(post, path = "/trash/restore", tag = "Server", request_body = TrashFiles, responses((status = 200, body = Trashed)))]
async fn restore(State(a): S, who: Who, Json(b): Json<TrashFiles>) -> R<Json<Trashed>> {
    who.must_administer()?;
    blocking(move || {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let all = chosen(&a, &who, &b)?;
        Ok(Json(each(&a, all.iter().map(|e| (e.file, name(&e.from))).collect(), |f| restore_one(&a, all.iter().find(|e| e.file == f).context("not there")?))?))
    }).await
}
/// Delete files in the trash for good
///
/// This can't be undone. One that can be read stays if its scene has no other file any more.
#[utoipa::path(post, path = "/trash/empty", tag = "Server", request_body = TrashFiles, responses((status = 200, body = Trashed)))]
async fn empty(State(a): S, who: Who, Json(b): Json<TrashFiles>) -> R<Json<Trashed>> {
    who.must_administer()?;
    blocking(move || {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let all = chosen(&a, &who, &b)?;
        Ok(Json(each(&a, all.iter().map(|e| (e.file, name(&e.from))).collect(), |f| delete_one(&a, all.iter().find(|e| e.file == f).context("not there")?))?))
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Client, library};
    use axum::http::StatusCode;
    use serde_json::{Value, json};

    /// Scene 1 has two files that are the same, 1 and 901, and both are really on the disk.
    fn two_files(dir: &Path) -> (Arc<App>, PathBuf, PathBuf) {
        let a = library(dir, 6);
        let root = dir.join("videos");
        fs::create_dir_all(root.join("old")).unwrap();
        let (one, other) = (root.join("one.mp4"), root.join("old/one again.mp4"));
        for f in [&one, &other] { fs::write(f, b"made up").unwrap(); }
        a.db.write(|c| {
            c.execute("UPDATE roots SET path=?1 WHERE id=1", [root.to_str().unwrap()])?;
            Ok(c.execute_batch("DELETE FROM fingerprints; UPDATE folders SET path='was'||id WHERE root_id=1; INSERT INTO folders VALUES(80,1,'',NULL),(81,1,'old',NULL); UPDATE files SET folder_id=80,name='one.mp4',size=7,height=1080,missing_since=NULL WHERE id=1; UPDATE scenes SET file_id=1 WHERE id=1;
                INSERT OR IGNORE INTO scene_files VALUES(1,1); INSERT INTO files(id,folder_id,name,size,height,mtime_ns,added_at) VALUES(901,81,'one again.mp4',7,720,0,0); INSERT INTO scene_files VALUES(901,1);
                INSERT INTO fingerprints VALUES(1,'oshash','a'),(901,'oshash','a')")?)
        }).unwrap();
        a.index.load(&a.db).unwrap();
        (a, one, other)
    }
    async fn ask(c: &Client<'_>, path: &str, files: &[i64]) -> Value { let r = c.ask("POST", path, Some(json!({"files": files}))).await; assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body)); r.json() }
    async fn on(c: &Client<'_>) { assert_eq!(c.ask("PATCH", "/settings", Some(json!({"trash": true}))).await.status, StatusCode::OK); }
    fn inside(root: &Path) -> usize { fs::read_dir(root.join("videos").join(FOLDER)).map_or(0, |d| d.count()) }

    #[tokio::test]
    async fn a_file_goes_to_the_trash_comes_back_and_goes_for_good() {
        let t = tempfile::tempdir().unwrap();
        let (a, one, other) = two_files(t.path());
        let (me, them) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
        // Off, nothing moves, whoever asks. And it is for administrators only.
        assert_eq!((me.ask("POST", "/trash", Some(json!({"files": [901]}))).await.status, me.ask("GET", "/trash", None).await.json()["on"].clone()), (StatusCode::BAD_REQUEST, json!(false)));
        on(&me).await;
        assert_eq!(them.ask("POST", "/trash", Some(json!({"files": [901]}))).await.status, StatusCode::FORBIDDEN);
        assert!(one.exists() && other.exists());
        // The one to keep, one of another scene and one that doesn't exist aren't moved.
        let r = ask(&me, "/trash", &[1, 2, 12345]).await;
        assert_eq!((r["files"].as_array().unwrap().len(), r["failed"].as_array().unwrap().len(), one.exists()), (0, 3, true));
        assert_eq!(ask(&me, "/trash", &[901]).await["files"], json!([901]));
        assert!(one.exists() && !other.exists() && inside(t.path()) == 1);
        let l = me.ask("GET", "/trash", None).await.json();
        assert_eq!((&l["files"][0]["id"], &l["files"][0]["name"], &l["size"], &l["files"][0]["scene"]), (&json!(901), &json!("one again.mp4"), &json!(7), &json!(1)));
        assert_eq!(me.ask("GET", "/duplicates/extra", None).await.json()["files"], json!([]));
        // A scan doesn't bring it back, and doesn't forget it.
        scan::run(&a.db, &scan::Options { mode: scan::Mode::Full, path: None, skip: vec![], patterns: Default::default(), force: true, settle_s: 0 }, &|_, _| {}).unwrap();
        assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM files WHERE id=901 AND missing_since IS NOT NULL", [], |r| r.get::<_, i64>(0))?)).unwrap(), 1);
        assert_eq!(ask(&me, "/trash/restore", &[901]).await["files"], json!([901]));
        assert!(other.exists() && inside(t.path()) == 0);
        assert_eq!(fs::read(&other).unwrap(), b"made up");
        assert_eq!(me.ask("POST", "/trash/restore", Some(json!({"files": [901]}))).await.status, StatusCode::NOT_FOUND);
        // For good, and nothing else goes along.
        ask(&me, "/trash", &[901]).await;
        assert_eq!(ask(&me, "/trash/empty", &[901]).await["files"], json!([901]));
        assert!(one.exists() && !other.exists() && inside(t.path()) == 0);
        assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*),(SELECT file_id FROM scenes WHERE id=1) FROM scene_files WHERE scene_id=1", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?)).unwrap(), (1, 1));
    }

    #[tokio::test]
    async fn the_last_file_of_a_scene_is_never_moved_or_deleted() {
        let t = tempfile::tempdir().unwrap();
        let (a, one, other) = two_files(t.path());
        let me = Client::signed_in(&a, "One").await;
        on(&me).await;
        // The one to keep is gone from the disk, or no longer what it was, and the library doesn't know yet.
        fs::rename(&one, t.path().join("away")).unwrap();
        assert!(ask(&me, "/trash", &[901]).await["failed"][0]["why"].as_str().unwrap().contains("isn’t there"));
        fs::write(&one, b"cut").unwrap();
        assert!(ask(&me, "/trash", &[901]).await["failed"][0]["why"].as_str().unwrap().contains("changed"));
        assert!(other.exists() && inside(t.path()) == 0 && me.ask("GET", "/trash", None).await.json()["files"] == json!([]));
        assert_eq!(me.ask("GET", "/duplicates/extra", None).await.json()["files"].as_array().unwrap().len(), 1, "it is listed as before");
        // It went to the trash, and then the other one disappears: emptying leaves it.
        fs::remove_file(&one).unwrap(); fs::rename(t.path().join("away"), &one).unwrap();
        ask(&me, "/trash", &[901]).await;
        fs::remove_file(&one).unwrap();
        assert!(ask(&me, "/trash/empty", &[901]).await["failed"][0]["why"].as_str().unwrap().contains("may be the last one"));
        assert_eq!(inside(t.path()), 1);
        ask(&me, "/trash/restore", &[901]).await;
        assert!(other.exists());
    }

    #[tokio::test]
    async fn nothing_is_ever_replaced_and_one_file_in_two_places_stays() {
        let t = tempfile::tempdir().unwrap();
        let (a, one, other) = two_files(t.path());
        let me = Client::signed_in(&a, "One").await;
        on(&me).await;
        ask(&me, "/trash", &[901]).await;
        // Something new has its name meanwhile.
        fs::write(&other, b"another").unwrap();
        assert!(ask(&me, "/trash/restore", &[901]).await["failed"][0]["why"].as_str().unwrap().contains("already"));
        assert_eq!((fs::read(&other).unwrap(), inside(t.path())), (b"another".to_vec(), 1));
        fs::remove_file(&other).unwrap();
        ask(&me, "/trash/restore", &[901]).await;
        #[cfg(unix)]
        {
            // A folder that leads back into the library, so that both names are the one file.
            fs::remove_dir_all(other.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(one.parent().unwrap(), other.parent().unwrap()).unwrap();
            a.db.write(|c| Ok(c.execute("UPDATE files SET name='one.mp4' WHERE id=901", [])?)).unwrap();
            assert!(ask(&me, "/trash", &[901]).await["failed"][0]["why"].as_str().unwrap().contains("two places"));
            assert!(one.exists());
        }
    }
}
