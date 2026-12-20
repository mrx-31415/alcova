//! One-time, read-only requests to Stash. Local changes use the same history as hand edits.
use crate::api::{S, blocking, named};
use crate::auth::Who;
use crate::problem::{Json, Problem, R};
use crate::{App, admin, db::now, edit, lookup, media, scan, scenes, system, work};
use std::path::PathBuf;
use anyhow::{Context, Result, ensure};
use axum::extract::State;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> {
    OpenApiRouter::new().routes(routes!(stash_preview)).routes(routes!(import))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct StashConnection {
    #[schema(example = "https://stash.example")] address: String,
    /** Used only for this request */ #[serde(default)] key: String,
}
#[derive(Deserialize, Serialize, ToSchema)]
struct StashCounts { scene_count: u64, performer_count: u64, tag_count: u64 }
#[derive(Serialize, ToSchema)]
struct StashChoice {
    name: String, page: String, reason: Option<String>,
    #[schema(value_type = Option<Object>)] query: Option<Value>,
}
#[derive(Serialize, ToSchema)]
struct StashPreview { folders: Vec<String>, stats: StashCounts, filters: Vec<StashChoice> }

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

impl StashConnection {
    fn ask(&self, query: &str, variables: Value) -> Result<Value> {
        let endpoint = stash_endpoint(&self.address)?;
        let http = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).max_redirects(0).build().new_agent();
        let mut req = http.post(&endpoint).config().http_status_as_error(false).build();
        let key = self.key.trim();
        if key.len() >= 4000 || !key.bytes().all(|b| b.is_ascii_graphic()) { return Err(Problem::field("key", "Check the API key").into()); }
        if !key.is_empty() { req = req.header("ApiKey", key); }
        let mut response = req.send_json(json!({"query":query,"variables":variables}))
            .map_err(|_| Problem::field("address", "Alcova couldn’t reach Stash. Check the address and port."))?;
        let invalid = || Problem::field("address", "Stash didn’t return a library. Check the address and API key.");
        if matches!(response.status().as_u16(), 401 | 403) { return Err(Problem::field("key", "Stash didn’t accept the API key").into()); }
        if !response.status().is_success() { return Err(invalid().into()); }
        let reply: Value = response.body_mut().with_config().limit(4_000_000).read_json().map_err(|_| invalid())?;
        if reply["errors"].get(0).is_some() { return Err(invalid().into()); }
        Ok(reply)
    }
}

/// Read counts and saved filters once. Neither library is changed.
#[utoipa::path(post, path = "/stash/preview", tag = "Server", request_body = StashConnection, responses((status = 200, body = StashPreview)))]
async fn stash_preview(State(a): S, who: Who, Json(b): Json<StashConnection>) -> R<Json<StashPreview>> {
    who.must_administer()?;
    blocking(move || {
        let reply = b.ask("query AlcovaPreview { stats { scene_count performer_count tag_count } findSavedFilters { name mode find_filter { q sort direction } object_filter } }", json!({}))?;
        let invalid = || Problem::field("address", "Stash didn’t return a library.");
        let stats = serde_json::from_value(reply["data"]["stats"].clone()).map_err(|_| invalid())?;
        let rows = reply["data"]["findSavedFilters"].as_array().ok_or_else(invalid)?;
        // Some Stash accounts can read scenes but not server configuration.
        let config = b.ask("query AlcovaFolders { configuration { general { stashes { path excludeVideo } } } }", json!({})).unwrap_or_default();
        let folders = config["data"]["configuration"]["general"]["stashes"].as_array().into_iter().flatten()
            .filter(|f| f["excludeVideo"] == false).filter_map(|f| Some(f["path"].as_str()?.to_owned())).collect();
        let mut filters = vec![];
        let mut names = HashSet::new();
        a.db.read(|c| {
            let mut used = c.prepare_cached("SELECT 1 FROM saved_filters WHERE person_id=?1 AND page=?2 AND name=?3 COLLATE NOCASE")?;
            for row in rows {
                let name = row["name"].as_str().ok_or_else(invalid)?.trim().to_string();
                let mode = row["mode"].as_str().ok_or_else(invalid)?;
                let page = match mode { "SCENES" => "scenes", "SCENE_MARKERS" => "markers", _ => "other" };
                let mut choice = StashChoice { name, page: page.into(), query: None, reason: None };
                let object = &row["object_filter"];
                let reason = if page == "other" { "Only scene and moment filters can be copied here" }
                else if named(&choice.name).is_err() { "The name needs 1 to 60 characters" }
                else if used.exists(params![who.id, page, choice.name])? { "Already in Alcova" }
                // IDs in an unrelated Stash instance can belong to entirely different items here.
                else if ["tags", "performers", "studios", "scene_tags"].iter().any(|k| object.get(*k).is_some()) { "Needs matching library IDs" }
                else if !(object.is_null() || object.is_object()) { "Unsupported filter format" }
                else if let Ok((_, query)) = crate::filters::translate(mode, &row["find_filter"], object, &Default::default()) {
                    let ids = if page == "markers" { crate::moments::ids } else { crate::scenes::ids };
                    if let Ok(q) = serde_json::from_value(query.clone()) && ids(&a, c, &who, &q).is_ok() {
                        if names.insert((page, choice.name.to_ascii_lowercase())) { choice.query = Some(query); }
                        else { choice.reason = Some("Duplicate name in Stash".into()); }
                        filters.push(choice);
                        continue;
                    }
                    "Unsupported filter or sort order"
                } else { "Unsupported filter or sort order" };
                choice.reason = Some(reason.into());
                filters.push(choice);
            }
            Ok(())
        })?;
        Ok(Json(StashPreview { folders, stats, filters }))
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct StashImport {
    connection: StashConnection,
    /** Correlates progress on the administrator’s event stream */ progress: Option<u32>,
    #[serde(default)] folders: Vec<Mapping>,
    library: Option<String>,
    details: bool, performers: bool, tags: bool,
}
#[derive(Deserialize, ToSchema)]
struct Mapping { source: String, path: String }
#[derive(Serialize, ToSchema)]
struct StashResult { added: usize, checked: usize, matched: usize, changed: usize, run: Option<i64> }

const SCENES: &str = r#"query AlcovaScenes($page:Int!, $paths:Boolean!, $details:Boolean!, $people:Boolean!, $tags:Boolean!) {
  findScenes(filter:{page:$page,per_page:100,sort:"id",direction:ASC}) {
    count scenes {
      id files { path @include(if:$paths) hash:fingerprint(type:"oshash") size duration }
      title @include(if:$details) date @include(if:$details) details @include(if:$details)
      code @include(if:$details) director @include(if:$details) studio @include(if:$details) { name }
      performers @include(if:$people) { name disambiguation }
      tags @include(if:$tags) { name }
    }
  }
}"#;

// Neither a Stash row ID nor a filename identifies a video in a separate library.
fn matching(c: &Connection, files: &Value, visible: impl Fn(i64) -> bool) -> Result<Option<i64>> {
    let mut ids = HashSet::new();
    let mut q = c.prepare_cached("SELECT s.scene_id FROM fingerprints p JOIN files f ON f.id=p.file_id
        JOIN scene_files s ON s.file_id=f.id WHERE p.type='oshash' AND p.value=?1 AND f.size=?2 AND abs(f.duration-?3)<=1")?;
    for file in files.as_array().context("Missing Stash files")? {
        let size = file["size"].as_i64().or_else(|| file["size"].as_str()?.parse().ok());
        let (Some(hash), Some(size), Some(duration)) = (file["hash"].as_str(), size, file["duration"].as_f64()) else { continue };
        if hash.len() != 16 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) || duration <= 0. || size <= 0 { continue }
        for id in q.query_map(params![hash.to_ascii_lowercase(), size, duration], |r| r.get::<_, i64>(0))? {
            let id = id?;
            if visible(id) { ids.insert(id); }
        }
    }
    Ok(if ids.len() == 1 { ids.into_iter().next() } else { None })
}

fn fill(run: &lookup::Run, scene: i64, row: &Value, want: &StashImport) -> Result<()> {
    let c = run.c;
    if want.details {
        for (field, max) in [("title",500), ("date",10), ("details",20_000), ("code",100), ("director",200)] {
            if let Some(value) = row[field].as_str() && lookup::get(c, "scene", scene, field)?.as_str().is_none_or(|v| v.trim().is_empty()) {
                let v = edit::text(field, Some(value.to_string()), max)?;
                if !v.is_null() { run.set("scene", scene, field, v)?; }
            }
        }
        if let Some(name) = row["studio"]["name"].as_str() && lookup::get(c, "scene", scene, "studio_id")?.is_null() {
            run.set("scene", scene, "studio_id", json!(edit::by_name(run, "studio", name)?))?;
        }
    }
    for (field, enabled) in [("tags", want.tags), ("performers", want.performers)] {
        if !enabled { continue }
        let mut add = vec![];
        for item in row[field].as_array().context("Missing Stash names")? {
            let name = item["name"].as_str().context("Missing Stash name")?.trim();
            if field == "performers" {
                let dis = item["disambiguation"].as_str().unwrap_or("").trim();
                let mut people = c.prepare_cached("SELECT id FROM performers WHERE name=?1 AND coalesce(disambiguation,'')=?2 LIMIT 2")?;
                let ids = people.query_map(params![name,dis], |r| r.get::<_,i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
                if let [id] = ids.as_slice() { add.push(json!(id)); continue }
                if !dis.is_empty() || c.prepare_cached("SELECT 1 FROM performers WHERE name=?1")?.exists([name])? { continue }
            }
            add.push(json!(edit::by_name(run, field, name)?));
        }
        if !add.is_empty() { run.more("scene", scene, field, add)?; }
    }
    Ok(())
}

struct Video { root: usize, relative: String, info: std::fs::Metadata }

// Stash may run on another OS. Never let a returned filename escape the selected mount.
fn mapped(file: &Value, roots: &[(String, PathBuf)], skip: &[regex::Regex]) -> Option<Video> {
    let path = file["path"].as_str()?.replace('\\', "/");
    let (root, (prefix, local)) = roots.iter().enumerate().filter(|(_, (p, _))| path.starts_with(p)).max_by_key(|(_, (p, _))| p.len())?;
    let relative = &path[prefix.len()..];
    if relative.split('/').any(|s| s.is_empty() || s.starts_with(['.', '@', '#', '$']) || s.contains(':') || s == "System Volume Information" || skip.iter().any(|r| r.is_match(s))) { return None }
    let ext = relative.rsplit_once('.')?.1;
    if !media::VIDEO.iter().any(|v| ext.eq_ignore_ascii_case(v)) { return None }
    let actual = local.join(relative).canonicalize().ok()?;
    if !actual.starts_with(local) { return None }
    let info = actual.metadata().ok()?;
    let size = file["size"].as_u64().or_else(|| file["size"].as_str()?.parse().ok())?;
    if !info.is_file() || size == 0 || info.len() != size { return None }
    Some(Video { root, relative: relative.into(), info })
}

// An overlapping selection can cover several libraries. All files must identify the same visible scene.
fn registered_scene(c: &Connection, roots: &[(String, PathBuf)], known: &[(PathBuf, i64)], videos: &[Video]) -> Result<Option<i64>> {
    let mut scene = None;
    let mut q = c.prepare_cached("SELECT x.scene_id FROM folders d JOIN files f ON f.folder_id=d.id
        JOIN scene_files x ON x.file_id=f.id WHERE d.root_id=?1 AND d.path=?2 AND f.name=?3 AND f.size=?4 AND f.missing_since IS NULL")?;
    for v in videos {
        let path = roots[v.root].1.join(&v.relative);
        let Some((relative, root)) = known.iter().find_map(|(p, id)| Some((path.strip_prefix(p).ok()?, id))) else { return Ok(None) };
        let Some(name) = relative.file_name().and_then(|n| n.to_str()) else { return Ok(None) };
        let dir = relative.parent().unwrap().to_string_lossy().replace('\\', "/");
        let found = q.query_row(params![root,dir,name,i64::try_from(v.info.len())?], |r| r.get::<_,i64>(0)).optional()?;
        if found.is_none() || scene.is_some() && scene != found { return Ok(None) }
        scene = found;
    }
    Ok(scene)
}

fn insert_scene(c: &Connection, roots: &BTreeMap<usize, i64>, videos: Vec<Video>) -> Result<i64> {
    c.execute("INSERT INTO scenes(created_at,updated_at) VALUES(?1,?1)", [now()])?;
    let scene = c.last_insert_rowid();
    for video in videos {
        let root = roots[&video.root];
        let (dir, name) = video.relative.rsplit_once('/').unwrap_or(("", &video.relative));
        c.prepare_cached("INSERT OR IGNORE INTO folders(root_id,path) VALUES(?1,?2)")?.execute(params![root,dir])?;
        let m = &video.info;
        c.prepare_cached("INSERT INTO files(folder_id,name,size,mtime_ns,inode,added_at)
            SELECT id,?3,?4,?5,?6,?7 FROM folders WHERE root_id=?1 AND path=?2")?
            .execute(params![root,dir,name,i64::try_from(m.len())?,system::changed_at(m),system::inode(m),now()])?;
        let file = c.last_insert_rowid();
        c.prepare_cached("INSERT INTO scene_files(file_id,scene_id) VALUES(?1,?2)")?.execute([file,scene])?;
        work::add(c, &work::read(file))?;
    }
    scan::choose_file(c, scene)?;
    Ok(scene)
}

/// Import a new library or fill empty fields in matching scenes. Changes can undo metadata.
#[utoipa::path(post, path = "/stash/import", tag = "Server", request_body = StashImport, responses((status = 200, body = StashResult)))]
async fn import(State(a): S, who: Who, Json(b): Json<StashImport>) -> R<Json<StashResult>> {
    who.must_administer()?;
    let creating = !b.folders.is_empty();
    if !(creating || b.details || b.performers || b.tags) { return Err(Problem::field("details", "Choose what to import")); }
    blocking(move || {
        let progress = |phase, done, total, checked: usize, new: usize, existing: usize| {
            if let Some(id) = b.progress {
                let _ = a.work.events.send(work::Event::Stash { person: who.id, id, phase, done, total, new, existing, skipped: checked - new - existing });
            }
        };
        let visible = |scene| a.index.can_see(&who.viewer, scene);
        let mut roots = vec![];
        let mut new = vec![];
        let mut paths = HashSet::new();
        let skip = scan::skips(&a.work.settings().skip);
        let name = if creating { named(b.library.as_deref().unwrap_or(""))? } else { String::new() };
        for f in &b.folders {
            let prefix = format!("{}/", f.source.replace('\\', "/").trim_end_matches('/'));
            let local = admin::folder_path(&a, &f.path)?.canonicalize()?;
            if f.source.trim().is_empty() || roots.iter().any(|(p, _)| p == &prefix) {
                return Err(Problem::field("folders", "Choose each Stash folder once").into());
            }
            roots.push((prefix, local));
        }
        let mut known = vec![];
        if creating {
            let folders = a.db.read(|c| Ok(c.prepare("SELECT path,id,library_id FROM roots")?
                .query_map([], |r| Ok((r.get::<_,String>(0)?, r.get::<_,i64>(1)?, r.get::<_,i64>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?))?;
            for (path, id, library) in folders {
                if who.sees_library(library) { known.push((std::fs::canonicalize(&path).unwrap_or_else(|_| path.into()), id)); }
            }
        }
        let overlaps: Vec<_> = roots.iter().map(|(_, local)| known.iter().any(|(p, _)| local.starts_with(p) || p.starts_with(local))).collect();
        let mut existing = 0;
        let mut matches = BTreeMap::new();
        let mut seen = HashSet::new();
        let mut total = None;
        // Never hold a database lock while waiting for Stash. A failed page leaves no partial import.
        for page in 1.. {
            let mut answer = b.connection.ask(SCENES, json!({"page":page,"paths":creating,"details":b.details,"people":b.performers,"tags":b.tags}))?;
            let result = &mut answer["data"]["findScenes"];
            let count = result["count"].as_u64().context("Missing Stash scene count")? as usize;
            ensure!(*total.get_or_insert(count) == count, "Stash changed during import. Try again.");
            let rows = result["scenes"].as_array_mut().context("Missing Stash scenes")?;
            ensure!(!rows.is_empty() || count == 0, "Stash returned an incomplete page");
            for row in rows {
                let id = row["id"].as_str().context("Missing Stash scene ID")?;
                ensure!(seen.insert(id.to_owned()) && seen.len() <= count, "Stash changed during import. Try again.");
                let mut videos = vec![];
                let scene = if creating {
                    let files = row["files"].as_array().context("Missing Stash files")?;
                    videos = files.iter().filter_map(|f| mapped(f, &roots, &skip)).collect();
                    if videos.is_empty() { continue }
                    if videos.iter().all(|v| !overlaps[v.root]) {
                        for v in &videos {
                            if !paths.insert((v.root, v.relative.clone())) { return Err(Problem::field("folders", "Two Stash scenes use the same video").into()); }
                        }
                        new.push((videos, row.take()));
                        continue;
                    }
                    if videos.len() != files.len() { continue }
                    a.db.read(|c| registered_scene(c, &roots, &known, &videos))?
                } else {
                    a.db.read(|c| matching(c, &row["files"], visible))?
                };
                if let Some(scene) = scene && visible(scene) {
                    if let Some(previous) = matches.insert(scene, Some((row.take(), videos))) {
                        if previous.is_some() { existing -= 1; }
                        matches.insert(scene, None);
                    } else { existing += 1; }
                }
            }
            progress("check", seen.len(), count, seen.len(), new.len(), existing);
            if seen.len() == count { break }
        }
        let report = a.db.write(|c| {
            let added = new.len();
            if overlaps.contains(&false) {
                admin::free(c, &name, 0)?;
                c.execute("INSERT INTO libraries(name,everyone,lookups) VALUES(?1,0,0)", [&name])?;
                let library = c.last_insert_rowid();
                c.execute("INSERT INTO library_people VALUES(?1,?2)", [library,who.id])?;
                let mut ids = BTreeMap::new();
                let used: HashSet<_> = paths.iter().map(|(i, _)| *i).collect();
                for (i, (source, path)) in roots.iter().enumerate() {
                    if overlaps[i] { continue }
                    if !used.contains(&i) { return Err(Problem::field("folders", format!("No matching videos for {source} Check the Alcova folder or deselect it.")).into()); }
                    ids.insert(i, admin::register_folder(c, library, path.clone())?);
                }
                for (i, (videos, row)) in new.into_iter().enumerate() {
                    if i % 100 == 0 { progress("add", i, added, seen.len(), added, existing); }
                    matches.insert(insert_scene(c, &ids, videos)?, Some((row, vec![])));
                }
            }
            let id = lookup::new_run(c, Some(who.id), "Imported from Stash")?;
            let run = lookup::Run { c, id, from: "Stash" };
            let mut report = StashResult { added, checked: seen.len(), matched: 0, changed: 0, run: None };
            let total = matches.len();
            for (i, (scene, row)) in matches.into_iter().enumerate() {
                if i % 100 == 0 { progress("save", i, total, seen.len(), added, existing); }
                let Some((row, videos)) = row else { continue };
                if !creating || !videos.is_empty() {
                    let current = if creating { registered_scene(c, &roots, &known, &videos)? } else { matching(c, &row["files"], visible)? };
                    if current != Some(scene) { continue }
                    report.matched += 1;
                }
                fill(&run, scene, &row, &b)?;
                if c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1 AND kind='scene' AND item=?2")?.exists([id,scene])? {
                    report.changed += 1;
                    scenes::words_changed(c, scene)?;
                } else if creating && videos.is_empty() { scenes::words_changed(c, scene)?; }
            }
            progress("save", total, total, seen.len(), added, report.matched);
            if report.changed > 0 { report.run = Some(id); }
            else { c.execute("DELETE FROM runs WHERE id=?1", [id])?; }
            Ok(report)
        })?;
        if report.added > 0 || report.changed > 0 { a.names_changed()?; }
        if report.added > 0 { a.work.changed(); }
        Ok(Json(report))
    }).await
}
