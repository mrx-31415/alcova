//! Making one scene of several that are the same video. What the others had goes to the one that stays: nothing it says
//! itself is replaced, no file on disk is touched, and undoing it puts every scene back as it was.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::lookup::{self, Run};
use crate::problem::{Json, Problem, R};
use crate::{App, db, scenes};
use anyhow::Result;
use axum::extract::State;
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub const WHAT: &str = "Merge scenes";
/// The field of a change that says which scene went into this one.
pub const FIELD: &str = "merged:";
pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(merge)) }

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"into": 2, "scenes": [7]}))]
struct MergeScenes { /** The scene that stays */ into: i64, /** Those that go into it, at most twenty */ scenes: Vec<i64>, /** The file it plays from now on, one of any of these scenes. The one it plays already if left out */ #[serde(default)] play: Option<i64> }
#[derive(Serialize, ToSchema)]
struct ScenesMerged { /** For `/runs/{id}/undo` */ run: i64 }

pub(crate) type Row = Map<String, Value>;
/// Tables with rows of a scene, by `scene_id`. All of them are kept, so that undoing puts them back. What a plugin said
/// is about the file it read, so it doesn't go to the scene that stays.
const OF_SCENE: [&str; 15] = ["scene_tags", "scene_performers", "progress", "new_scenes", "not_found", "run_scenes", "collection_scenes", "scene_files", "history", "plugin_looks", "plugin_found", "plugin_tracks", "plugin_scene_tags", "picks", "sparks"];
/// Tables with rows of anything, by `kind` and `item`.
const OF_ITEM: [&str; 9] = ["sources", "links", "external_ids", "custom_fields", "custom_removed", "matches", "ratings", "favorites", "aliases"];
#[derive(Serialize, Deserialize, Default)]
struct Gone {
    scene: Row, rows: Vec<(String, Vec<Row>)>,
    /** Moments that went along, and those that were there already, with their tags */ moments: Vec<i64>, twins: Vec<Row>, twin_tags: Vec<Row>,
    /** What the scene that stays got, or how it was */ got: Vec<(String, Row)>, progress: Vec<(Row, Row)>, played: Option<i64>, plays: Option<i64>,
    /** The numbers a connected Stash knows them by meanwhile: kind, own, aside */ aside: Vec<(String, i64, i64)>, /** Plays written down as sent */ sent: Vec<i64>,
    /** Examples of tags that went along */ #[serde(default)] examples: Vec<i64>,
}

pub(crate) fn rows(c: &Connection, sql: &str, by: i64) -> Result<Vec<Row>> {
    let mut q = c.prepare_cached(sql)?;
    let names: Vec<String> = q.column_names().into_iter().map(String::from).collect();
    let all = q.query_map([by], |r| names.iter().enumerate().map(|(i, n)| Ok((n.clone(), match r.get_ref(i)? { ValueRef::Null => Value::Null, ValueRef::Integer(x) => json!(x), ValueRef::Real(x) => json!(x), _ => json!(r.get::<_, String>(i)?) }))).collect::<rusqlite::Result<Row>>())?.collect::<rusqlite::Result<_>>()?;
    Ok(all)
}
/// Whether it was put in. One whose tag, performer or person is gone since simply isn't.
pub(crate) fn insert(c: &Connection, table: &str, row: &Row) -> Result<bool> {
    let (names, marks): (Vec<String>, Vec<String>) = row.keys().enumerate().map(|(i, k)| (format!("\"{k}\""), format!("?{}", i + 1))).unzip();
    let values = row.values().map(|v| match v { Value::Null => Sql::Null, Value::Number(n) => n.as_i64().map_or_else(|| Sql::Real(n.as_f64().unwrap_or_default()), Sql::Integer), Value::String(s) => Sql::Text(s.clone()), x => Sql::Text(x.to_string()) });
    match c.prepare_cached(&format!("INSERT OR IGNORE INTO {table}({}) VALUES({})", names.join(","), marks.join(",")))?.execute(params_from_iter(values)) {
        Ok(n) => Ok(n > 0),
        Err(rusqlite::Error::SqliteFailure(e, _)) if i32::from(e.extended_code) == rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY => Ok(false),
        Err(e) => Err(e.into()),
    }
}
fn int(r: &Row, k: &str) -> Option<i64> { r.get(k).and_then(Value::as_i64) }
fn real(r: &Row, k: &str) -> f64 { r.get(k).and_then(Value::as_f64).unwrap_or(0.0) }
/// A number below zero that nothing Stash knows is under.
pub(crate) fn free(c: &Connection) -> Result<i64> {
    Ok(c.query_row("SELECT min(0,coalesce((SELECT min(item) FROM stash_links),0),coalesce((SELECT min(item) FROM stash_agreed),0),coalesce((SELECT min(item) FROM stash_choices),0),coalesce((SELECT min(item) FROM stash_sends),0))-1", [], |r| r.get(0))?)
}
/// What a connected Stash knows it by goes to a number nothing has: it isn't sent there or brought back, and nothing new
/// here is ever taken for it.
fn aside(c: &Connection, g: &mut Gone, kind: &str, id: i64) -> Result<()> {
    let free = free(c)?;
    stash(c, kind, id, free)?;
    g.aside.push((kind.into(), id, free));
    Ok(())
}
fn stash(c: &Connection, kind: &str, from: i64, to: i64) -> Result<()> {
    for t in ["stash_links", "stash_agreed", "stash_choices", "stash_sends"] { c.execute(&format!("UPDATE OR REPLACE {t} SET item=?3 WHERE kind=?1 AND item=?2"), params![kind, from, to])?; }
    Ok(())
}

/// Puts one scene into another and notes all of it in the run.
fn take(r: &Run, id: i64, into: i64) -> Result<()> {
    let c = r.c;
    let mut g = Gone { scene: rows(c, "SELECT * FROM scenes WHERE id=?1", id)?.pop().unwrap_or_default(), ..Default::default() };
    for t in OF_SCENE { g.rows.push((t.into(), rows(c, &format!("SELECT * FROM {t} WHERE scene_id=?1"), id)?)); }
    for t in OF_ITEM { g.rows.push((t.into(), rows(c, &format!("SELECT * FROM {t} WHERE kind='scene' AND item=?1"), id)?)); }
    let of = |g: &Gone, t: &str| g.rows.iter().find(|x| x.0 == t).map(|x| x.1.clone()).unwrap_or_default();
    g.played = c.query_row("SELECT file_id FROM scenes WHERE id=?1", [into], |x| x.get(0))?;

    for f in ["title", "date", "production_date", "code", "director", "details", "studio_id", "cover"] {
        let theirs = lookup::get(c, "scene", id, f)?;
        if !lookup::empty(&theirs) && lookup::empty(&lookup::get(c, "scene", into, f)?) { r.set("scene", into, f, theirs)?; lookup::set_source(c, "scene", into, f, lookup::source(c, "scene", id, f)?.as_deref())?; }
    }
    for f in ["performers", "tags", "links", "services"] { r.more("scene", into, f, lookup::get(c, "scene", id, f)?.as_array().cloned().unwrap_or_default())?; }
    // Someone's own rating of the one that stays counts; without one they keep that of the other.
    for t in ["ratings", "favorites", "custom_fields", "custom_removed"] {
        for mut row in of(&g, t) { row.insert("item".into(), json!(into)); if insert(c, t, &row)? { g.got.push((t.into(), row)); } }
    }
    for mut row in of(&g, "collection_scenes") { row.insert("scene_id".into(), json!(into)); if insert(c, "collection_scenes", &row)? { g.got.push(("collection_scenes".into(), row)); } }
    // Every play counts, and someone goes on where they stopped last.
    let before = rows(c, "SELECT * FROM progress WHERE scene_id=?1", into)?;
    for p in of(&g, "progress") {
        let person = int(&p, "profile_id");
        match before.iter().find(|b| int(b, "profile_id") == person) {
            None => { let mut row = p.clone(); row.insert("scene_id".into(), json!(into)); if insert(c, "progress", &row)? { g.got.push(("progress".into(), row)); } }
            Some(b) => {
                let mut now = b.clone();
                now.insert("watched".into(), json!(real(b, "watched") + real(&p, "watched")));
                if int(&p, "updated_at") > int(b, "updated_at") { for k in ["resume_at", "updated_at"] { now.insert(k.into(), p[k].clone()); } }
                c.execute("UPDATE progress SET watched=?3,resume_at=?4,updated_at=?5 WHERE profile_id=?1 AND scene_id=?2", params![person, into, real(&now, "watched"), real(&now, "resume_at"), int(&now, "updated_at")])?;
                g.progress.push((b.clone(), now));
            }
        }
    }
    c.execute("UPDATE history SET scene_id=?2 WHERE scene_id=?1", [id, into])?;
    c.execute("UPDATE picks SET scene_id=?2 WHERE scene_id=?1", [id, into])?;
    c.execute("UPDATE sparks SET scene_id=?2 WHERE scene_id=?1", [id, into])?;
    // Stash has those plays, or had its chance to get them, on its own scene: they aren't sent to the other one too.
    let links: Vec<(String, String)> = c.prepare_cached("SELECT stash,stash_id FROM stash_links WHERE kind='scene' AND item=?1")?.query_map([id], |x| Ok((x.get(0)?, x.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    for (s, there) in &links {
        for h in of(&g, "history") {
            c.execute("INSERT INTO stash_sends(stash,kind,item,stash_id,field,after,state,at) VALUES(?1,'scene',?2,?3,?4,?5,'sent',?6)", params![s, into, there, h["what"].as_str(), h["at"].to_string(), db::now()])?;
            g.sent.push(c.last_insert_rowid());
        }
    }
    // A moment both have, of the same tag at the same second, is there once.
    g.twins = rows(c, "SELECT m.* FROM markers m WHERE m.scene_id=?1", id)?;
    let here = rows(c, "SELECT seconds,tag_id,title FROM markers WHERE scene_id=?1", into)?;
    g.twins.retain(|m| here.iter().any(|h| (real(h, "seconds") - real(m, "seconds")).abs() < 1.0 && h["tag_id"] == m["tag_id"] && h["title"] == m["title"]));
    for i in g.twins.iter().filter_map(|m| int(m, "id")).collect::<Vec<_>>() {
        g.twin_tags.extend(rows(c, "SELECT * FROM marker_tags WHERE marker_id=?1", i)?);
        aside(c, &mut g, "moment", i)?;
        c.execute("DELETE FROM markers WHERE id=?1", [i])?;
    }
    g.moments = rows(c, "SELECT id FROM markers WHERE scene_id=?1", id)?.iter().filter_map(|m| int(m, "id")).collect();
    c.execute("UPDATE markers SET scene_id=?2 WHERE scene_id=?1", [id, into])?;
    g.examples = rows(c, "SELECT id FROM tag_examples WHERE scene_id=?1", id)?.iter().filter_map(|m| int(m, "id")).collect();
    c.execute("UPDATE tag_examples SET scene_id=?2 WHERE scene_id=?1", [id, into])?;
    c.execute("UPDATE scene_files SET scene_id=?2 WHERE scene_id=?1", [id, into])?;
    aside(c, &mut g, "scene", id)?;
    let title = lookup::get(c, "scene", id, "title")?;
    let name = if lookup::empty(&title) { c.query_row("SELECT name FROM files WHERE id=?1", [int(&g.scene, "file_id")], |x| x.get::<_, String>(0)).optional()?.map_or(Value::Null, Value::String) } else { title };
    c.execute("DELETE FROM scenes WHERE id=?1", [id])?;
    r.note("scene", into, &format!("{FIELD}{id}"), &serde_json::to_value(&g)?, &name)
}

/// Takes away again what one got from another that went into it: ratings, own fields and places in collections.
pub(crate) fn give_back(c: &Connection, kind: &str, into: i64, got: &[(String, Row)]) -> Result<()> {
    for (t, row) in got {
        // What someone changed since is theirs.
        match t.as_str() {
            "ratings" => { c.execute(&format!("DELETE FROM ratings WHERE profile_id=?1 AND kind='{kind}' AND item=?2 AND rating=?3"), params![int(row, "profile_id"), into, int(row, "rating")])?; }
            "favorites" => { c.execute(&format!("DELETE FROM favorites WHERE profile_id=?1 AND kind='{kind}' AND item=?2"), params![int(row, "profile_id"), into])?; }
            t @ ("custom_fields" | "custom_removed") => { let v = match &row["value"] { Value::Number(n) => n.as_i64().map_or_else(|| Sql::Real(n.as_f64().unwrap_or_default()), Sql::Integer), Value::String(s) => Sql::Text(s.clone()), _ => Sql::Null }; c.execute(&format!("DELETE FROM {t} WHERE kind='{kind}' AND item=?1 AND field=?2 AND value IS ?3"), params![into, row["field"].as_str(), v])?; }
            "picks_rated" => { c.execute(&format!("DELETE FROM picks_rated WHERE profile_id=?1 AND kind='{kind}' AND item=?2 AND rating=?3"), params![int(row, "profile_id"), into, int(row, "rating")])?; }
            "collection_scenes" => { c.execute("DELETE FROM collection_scenes WHERE collection_id=?1 AND scene_id=?2", params![int(row, "collection_id"), into])?; }
            "progress" => { c.execute("DELETE FROM progress WHERE profile_id=?1 AND scene_id=?2 AND updated_at=?3", params![int(row, "profile_id"), into, int(row, "updated_at")])?; }
            _ => {}
        }
    }
    Ok(())
}
/// The scene that went into this one comes back as it was, and what this one got from it goes. Its number, as it may be taken.
pub fn undo(c: &Connection, into: i64, field: &str, before: &str) -> Result<i64> {
    let mut g: Gone = serde_json::from_str(before)?;
    let was: i64 = field.strip_prefix(FIELD).unwrap_or_default().parse()?;
    if c.prepare_cached("SELECT 1 FROM scenes WHERE id=?1")?.exists([was])? { g.scene.remove("id"); }
    for (k, t, by) in [("studio_id", "studios", "id"), ("file_id", "files", "id"), ("cover", "pictures", "hash")] {
        let there = match &g.scene[k] { Value::Number(n) => c.prepare(&format!("SELECT 1 FROM {t} WHERE {by}=?1"))?.exists([n.as_i64()])?, Value::String(s) => c.prepare(&format!("SELECT 1 FROM {t} WHERE {by}=?1"))?.exists([s])?, _ => true };
        if !there { g.scene.insert(k.into(), Value::Null); }
    }
    insert(c, "scenes", &g.scene)?;
    let id = int(&g.scene, "id").unwrap_or_else(|| c.last_insert_rowid());
    // Files, moments and plays go back, unless they went elsewhere since.
    for (t, all) in &g.rows {
        for row in all {
            let mut row = row.clone();
            match t.as_str() {
                "scene_files" => { c.execute("UPDATE scene_files SET scene_id=?3 WHERE file_id=?1 AND scene_id=?2", params![int(&row, "file_id"), into, id])?; }
                "sparks" => { c.execute("UPDATE sparks SET scene_id=?3 WHERE id=?1 AND scene_id=?2", params![int(&row, "id"), into, id])?; }
                "picks" => { c.execute("UPDATE picks SET scene_id=?3 WHERE id=?1 AND scene_id=?2", params![int(&row, "id"), into, id])?; }
                "history" => { c.execute("UPDATE history SET scene_id=?3 WHERE id=?1 AND scene_id=?2", params![int(&row, "id"), into, id])?; }
                "plugin_found" => {
                    // Another one may have its number by now.
                    row.insert("scene_id".into(), json!(id));
                    if !insert(c, t, &row)? { row.remove("id"); insert(c, t, &row)?; }
                }
                t => { row.insert(if OF_ITEM.contains(&t) { "item" } else { "scene_id" }.into(), json!(id)); insert(c, t, &row)?; }
            }
        }
    }
    for m in &g.moments { c.execute("UPDATE markers SET scene_id=?3 WHERE id=?1 AND scene_id=?2", [*m, into, id])?; }
    for e in &g.examples { c.execute("UPDATE tag_examples SET scene_id=?3 WHERE id=?1 AND scene_id=?2", [*e, into, id])?; }
    for m in &g.twins { let mut m = m.clone(); m.insert("scene_id".into(), json!(id)); insert(c, "markers", &m)?; }
    for t in &g.twin_tags { insert(c, "marker_tags", t)?; }
    for (kind, own, free) in &g.aside { stash(c, kind, *free, if kind == "scene" { id } else { *own })?; }
    for s in &g.sent { c.execute("DELETE FROM stash_sends WHERE id=?1", [s])?; }
    give_back(c, "scene", into, &g.got)?;
    for (b, n) in &g.progress {
        let (person, more) = (int(b, "profile_id"), real(n, "watched") - real(b, "watched"));
        c.execute("UPDATE progress SET watched=max(0,watched-?3) WHERE profile_id=?1 AND scene_id=?2", params![person, into, more])?;
        c.execute("UPDATE progress SET resume_at=?3,updated_at=?4 WHERE profile_id=?1 AND scene_id=?2 AND updated_at=?5", params![person, into, real(b, "resume_at"), int(b, "updated_at"), int(n, "updated_at")])?;
    }
    // It plays what it played, if that is still one of its files.
    if g.plays.is_some() { c.execute("UPDATE scenes SET file_id=?2 WHERE id=?1 AND file_id IS ?3 AND EXISTS(SELECT 1 FROM scene_files WHERE scene_id=?1 AND file_id=?2)", params![into, g.played, g.plays])?; }
    crate::scan::choose_file(c, into)?;
    c.execute("UPDATE scenes SET file_id=(SELECT min(file_id) FROM scene_files WHERE scene_id=?1) WHERE id=?1 AND file_id NOT IN (SELECT file_id FROM scene_files WHERE scene_id=?1)", [into])?;
    scenes::words_changed(c, id)?;
    Ok(id)
}

/// Make one scene of several that are the same video
///
/// Tags, performers, links, moments, plays, collections and what is empty in the one that stays come from the others,
/// and it gets their files. No file is moved or removed. It can be undone.
#[utoipa::path(post, path = "/scenes/merge", tag = "Scenes", request_body = MergeScenes, responses((status = 200, body = ScenesMerged)))]
async fn merge(State(a): S, who: Who, Json(b): Json<MergeScenes>) -> R<Json<ScenesMerged>> {
    who.must_edit()?;
    let all: HashSet<i64> = b.scenes.iter().copied().chain([b.into]).collect();
    if b.scenes.is_empty() || b.scenes.len() > 20 || all.len() != b.scenes.len() + 1 { return Err(Problem::field("scenes", "One to twenty others, each once")); }
    blocking(move || {
        found(all.iter().all(|s| a.index.can_see(&who.viewer, *s)).then_some(()))?;
        // Every file of theirs, with the library it is in and how long it is.
        type File = (i64, i64, Option<f64>, Option<String>);
        let files: Vec<File> = a.db.read(|c| {
            let mut q = c.prepare("SELECT f.id,r.library_id,f.duration,(SELECT value FROM fingerprints WHERE file_id=f.id AND type='oshash') FROM scene_files x JOIN files f ON f.id=x.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE x.scene_id=?1")?;
            let mut out = vec![];
            for s in &all { out.extend(q.query_map([*s], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<Vec<File>>>()?); }
            Ok(out)
        })?;
        found(files.iter().all(|f| who.sees_library(f.1)).then_some(()))?;
        // Who sees one library may not see the other, so a scene is only ever in one.
        if files.iter().any(|f| f.1 != files[0].1) { return Err(Problem::field("scenes", "They are in different libraries").into()); }
        if files.iter().any(|f| f.2 != files[0].2 && !crate::duplicates::as_long(f.2, files[0].2) && (f.3.is_none() || f.3 != files[0].3)) { return Err(Problem::field("scenes", "They aren't equally long, so their moments wouldn't fit").into()); }
        if b.play.is_some_and(|p| !files.iter().any(|f| f.0 == p)) { return Err(Problem::field("play", "That isn't a file of these scenes").into()); }
        let run = a.db.write(|c| {
            let r = Run { c, id: lookup::new_run(c, Some(who.profile), WHAT)?, from: "you" };
            for s in &b.scenes { take(&r, *s, b.into)?; }
            if let Some(p) = b.play {
                c.execute("UPDATE scenes SET file_id=?2,updated_at=?3 WHERE id=?1", params![b.into, p, db::now()])?;
                // Undone in any order, what it played before all of this comes back.
                c.execute(&format!("UPDATE changes SET before=json_set(before,'$.plays',?2) WHERE run_id=?1 AND field LIKE '{FIELD}%'"), [r.id, p])?;
            }
            scenes::words_changed(c, b.into)?;
            Ok(r.id)
        })?;
        a.names_changed()?;
        Ok(Json(ScenesMerged { run }))
    }).await
}

#[cfg(test)]
mod tests {
    /// A new table with something of a scene has to be thought of here, or merging loses it.
    #[test]
    fn every_table_with_something_of_a_scene_is_known() {
        let t = tempfile::tempdir().unwrap();
        let db = crate::db::Db::open(&t.path().join("x.db")).unwrap();
        let all: Vec<String> = db.read(|c| Ok(c.prepare("SELECT m.name FROM sqlite_master m WHERE m.type='table' AND (EXISTS(SELECT 1 FROM pragma_table_info(m.name) WHERE name='scene_id') OR (SELECT count(*) FROM pragma_table_info(m.name) WHERE name IN ('kind','item'))=2) ORDER BY 1")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)).unwrap();
        // Moments and examples of tags move by themselves, what Stash calls them goes aside, and runs and jobs are the past.
        // A pair to choose between is only a plugin's suggestion and goes with its scene. Ratings from picks are never of scenes.
        let mut known: Vec<&str> = super::OF_SCENE.iter().chain(&super::OF_ITEM).copied().chain(["markers", "tag_examples", "stash_links", "stash_agreed", "stash_choices", "stash_sends", "changes", "jobs", "pairs", "picks_rated"]).collect();
        known.sort();
        assert_eq!(all, known);
    }
}
