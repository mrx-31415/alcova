//! Collections: scenes that belong together, in an order of their own. Everyone's, and changed by whoever may edit.
//! People only hear of the scenes they may see, and of collections with at least one of those.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::db::now;
use crate::lookup::{Run, new_run};
use crate::problem::{Json, Path, Problem, Query, R};
use crate::scenes::{self, Page, SceneQuery};
use crate::App;
use anyhow::Result;
use axum::extract::State;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> {
    OpenApiRouter::new().routes(routes!(list, make)).routes(routes!(one, change, delete)).routes(routes!(scenes_in)).routes(routes!(add)).routes(routes!(take_out)).routes(routes!(move_to))
}
/// How many scenes one request may add.
const MOST: usize = 5000;

// Reading ----------------------------------------------------------------------------------------

/// The scenes of a collection, in order.
pub(crate) fn all_in(c: &Connection, id: i64) -> Result<Vec<i64>> {
    Ok(c.prepare_cached("SELECT scene_id FROM collection_scenes WHERE collection_id=?1 ORDER BY place,scene_id")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}
/// Those of them this person sees. Nothing if the collection isn't there for them: one without scenes is only for whoever may fill it.
fn seen_in(a: &App, c: &Connection, who: &Who, id: i64) -> Result<Option<Vec<i64>>> {
    if !c.prepare_cached("SELECT 1 FROM collections WHERE id=?1")?.exists([id])? { return Ok(None); }
    let all = all_in(c, id)?;
    let none = all.is_empty();
    let seen = a.index.seen(&who.viewer, all);
    Ok((!seen.is_empty() || none && who.must_edit().is_ok()).then_some(seen))
}
/// A collection a scene is in, and its place there among the scenes this person sees.
#[derive(Serialize, ToSchema)]
pub struct In { pub id: i64, pub name: String, /** Its number in the collection, from 1 */ pub part: usize, /** Scenes you can see in it */ pub of: usize, /** The scene before it */ pub previous: Option<i64>, /** The scene after it */ pub next: Option<i64> }
/// The collections a scene is in, by name. Whoever sees the scene sees these.
pub(crate) fn of_scene(a: &App, c: &Connection, who: &Who, scene: i64) -> Result<Vec<In>> {
    let ks: Vec<(i64, String)> = c.prepare_cached("SELECT k.id,k.name FROM collection_scenes x JOIN collections k ON k.id=x.collection_id WHERE x.scene_id=?1 ORDER BY k.name")?.query_map([scene], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut out = vec![];
    for (id, name) in ks {
        let seen = a.index.seen(&who.viewer, all_in(c, id)?);
        let Some(i) = seen.iter().position(|s| *s == scene) else { continue };
        out.push(In { id, name, part: i + 1, of: seen.len(), previous: i.checked_sub(1).map(|i| seen[i]), next: seen.get(i + 1).copied() });
    }
    Ok(out)
}
/// Whether it is the cover of a scene in the collection that this person sees: what others see in it isn't shown to them.
fn cover_in(c: &Connection, hash: &str, seen: &[i64]) -> Result<bool> {
    Ok(c.prepare_cached("SELECT 1 FROM scenes WHERE cover=?1 AND id IN (SELECT value FROM json_each(?2))")?.exists(params![hash, serde_json::to_string(seen)?])?)
}
/// The picture chosen for it, else the cover of the first scene that has one.
fn picture(c: &Connection, id: i64, seen: &[i64]) -> Result<Option<String>> {
    if let Some(p) = c.prepare_cached("SELECT picture FROM collections WHERE id=?1")?.query_row([id], |r| r.get::<_, Option<String>>(0))? && cover_in(c, &p, seen)? { return Ok(Some(p)); }
    let mut q = c.prepare_cached("SELECT cover FROM scenes WHERE id=?1 AND cover IS NOT NULL")?;
    for s in seen { if let Some(h) = q.query_row([s], |r| r.get(0)).optional()? { return Ok(Some(h)); } }
    Ok(None)
}

#[derive(Serialize, ToSchema)]
pub struct CollectionCard { pub id: i64, pub name: String, /** For `/pictures/{hash}`: the one chosen, else its first scene's cover */ pub picture: Option<String>, /** Scenes you can see */ pub scenes: usize, /** When it was last changed */ pub updated_at: i64 }
/// Every collection with a scene you see, by name
#[utoipa::path(get, path = "/collections", tag = "Collections", responses((status = 200, body = Vec<CollectionCard>)))]
async fn list(State(a): S, who: Who) -> R<Json<Vec<CollectionCard>>> {
    blocking(move || a.db.read(|c| {
        let rows: Vec<(i64, String, i64)> = c.prepare_cached("SELECT id,name,updated_at FROM collections ORDER BY name")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut out = vec![];
        for (id, name, updated_at) in rows {
            let Some(seen) = seen_in(&a, c, &who, id)? else { continue };
            out.push(CollectionCard { id, name, picture: picture(c, id, &seen)?, scenes: seen.len(), updated_at });
        }
        Ok(Json(out))
    })).await
}

#[derive(Serialize, ToSchema)]
pub struct Collection {
    pub id: i64, pub name: String, pub details: Option<String>, pub picture: Option<String>, /** The picture was chosen, so it isn't simply its first scene's */ pub picture_chosen: bool, /** Scenes you can see */ pub scenes: usize, /** How long those take together, in seconds */ pub duration: f64,
    /** The first of them */ pub first: Option<i64>, /** Where you go on: the one you were in the middle of, or the one after the last you finished */ pub next: Option<Next>,
}
#[derive(Serialize, ToSchema)]
pub struct Next { pub scene: i64, /** Its number in the collection, from 1 */ pub part: usize, /** Where to go on, in seconds */ pub at: f64 }
/// Where someone goes on: by the part they watched last. Nothing before the first look, or after the end of the last part.
fn next(c: &Connection, person: i64, seen: &[i64]) -> Result<Option<Next>> {
    let mut q = c.prepare_cached("SELECT resume_at,updated_at FROM progress WHERE profile_id=?1 AND scene_id=?2")?;
    let mut last: Option<(usize, f64, i64)> = None;
    for (i, s) in seen.iter().enumerate() {
        let Some((at, when)) = q.query_row([person, *s], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, i64>(1)?))).optional()? else { continue };
        if last.is_none_or(|l| when >= l.2) { last = Some((i, at, when)); }
    }
    let Some((i, at, _)) = last else { return Ok(None) };
    let i = if at > 0.0 { i } else { i + 1 };
    Ok(seen.get(i).map(|s| Next { scene: *s, part: i + 1, at }))
}
fn read(a: &App, c: &Connection, who: &Who, id: i64) -> Result<Option<Collection>> {
    let Some(seen) = seen_in(a, c, who, id)? else { return Ok(None) };
    let (name, details) = c.query_row("SELECT name,details FROM collections WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let duration = c.prepare_cached("SELECT coalesce(sum(f.duration),0.0) FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id IN (SELECT value FROM json_each(?1))")?.query_row([serde_json::to_string(&seen)?], |r| r.get(0))?;
    let chosen: Option<String> = c.query_row("SELECT picture FROM collections WHERE id=?1", [id], |r| r.get(0))?;
    let picture_chosen = match &chosen { Some(p) => cover_in(c, p, &seen)?, None => false };
    Ok(Some(Collection { id, name, details, picture: picture(c, id, &seen)?, picture_chosen, scenes: seen.len(), duration, first: seen.first().copied(), next: next(c, who.profile, &seen)? }))
}
/// One collection, and where you go on in it
#[utoipa::path(get, path = "/collections/{id}", tag = "Collections", params(("id" = i64, Path)), responses((status = 200, body = Collection)))]
async fn one(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<Collection>> {
    blocking(move || Ok(Json(found(a.db.read(|c| read(&a, c, &who, id))?)?))).await
}
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Part { #[serde(default)] offset: usize, /** At most 500; 60 if left out */ #[serde(default)] limit: Option<usize> }
/// The scenes of a collection, in its order
#[utoipa::path(get, path = "/collections/{id}/scenes", tag = "Collections", params(("id" = i64, Path), Part), responses((status = 200, body = Page)))]
async fn scenes_in(State(a): S, who: Who, Path(id): Path<i64>, Query(q): Query<Part>) -> R<Json<Page>> {
    let limit = q.limit.unwrap_or(60);
    if limit > 500 { return Err(Problem::field("limit", "At most 500")); }
    blocking(move || {
        let page = a.db.read(|c| {
            let revision = a.revision.load(Relaxed);
            let Some(seen) = seen_in(&a, c, &who, id)? else { return Ok(None) };
            let some: Vec<i64> = seen.iter().skip(q.offset).take(limit).copied().collect();
            Ok(Some(Page { total: seen.len(), offset: q.offset, revision, items: scenes::cards(&a, c, &who, &some)? }))
        })?;
        Ok(Json(found(page)?))
    }).await
}

// Changing ---------------------------------------------------------------------------------------

/// Scenes to add: these, or all a question finds, in its order.
#[derive(Deserialize, ToSchema, Default)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"scenes": [3, 1, 2]}))]
pub(crate) struct Which { /** These, in this order */ #[serde(default)] pub scenes: Vec<i64>, /** Or everything this finds, as for `/scenes/query`, in its order. `offset` and `limit` don't count */ #[serde(default)] pub query: Option<SceneQuery> }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"name": "Harbour nights", "scenes": [3, 1, 2]}))]
struct NewCollection { name: String, #[serde(default)] scenes: Vec<i64>, /** Instead of `scenes`: everything this finds, in its order */ #[serde(default)] query: Option<SceneQuery> }
#[derive(Serialize, ToSchema)]
struct CollectionChanged { /** The collection, unless it was deleted */ id: Option<i64>, /** For `/runs/{id}/undo`. Nothing if nothing changed */ run: Option<i64>, /** Scenes added or taken out. Those that were in it already don't count */ scenes: usize }

pub(crate) fn chosen(a: &App, who: &Who, w: Which) -> Result<Vec<i64>> {
    let l = match w.query {
        Some(q) => a.db.read(|c| scenes::ids(a, c, who, &q))?.to_vec(),
        None => { let n = w.scenes.len(); let l = a.index.seen(&who.viewer, w.scenes); found((l.len() == n).then_some(()))?; l }
    };
    if l.len() > MOST { return Err(Problem::field("scenes", format!("At most {MOST} scenes at once")).into()); }
    let mut had = HashSet::new();
    Ok(l.into_iter().filter(|s| had.insert(*s)).collect())
}
fn named(c: &Connection, name: &str, but: Option<i64>) -> Result<String> {
    let n = name.trim();
    if n.is_empty() { return Err(Problem::field("name", "Give it a name").into()); }
    if n.chars().count() > 200 { return Err(Problem::field("name", "At most 200 characters").into()); }
    if c.prepare_cached("SELECT 1 FROM collections WHERE name=?1 AND id IS NOT ?2")?.exists(params![n, but])? { return Err(Problem::field("name", "There is a collection with this name already").into()); }
    Ok(n.into())
}
/// Puts scenes in a collection in this order, and nothing else.
pub(crate) fn write(c: &Connection, id: i64, scenes: &[i64]) -> Result<()> {
    c.execute("DELETE FROM collection_scenes WHERE collection_id=?1", [id])?;
    // Someone may have removed a scene since; then it simply isn't put back.
    let mut q = c.prepare_cached("INSERT OR IGNORE INTO collection_scenes SELECT ?1,id,?3 FROM scenes WHERE id=?2")?;
    for (i, s) in scenes.iter().enumerate() { q.execute(params![id, s, i as i64])?; }
    c.execute("UPDATE collections SET updated_at=?2 WHERE id=?1", [id, now()])?;
    Ok(())
}
fn note_scenes(r: &Run, id: i64, before: &[i64], after: &[i64]) -> Result<()> { r.note("collection", id, "scenes", &json!(before), &json!(after))?; write(r.c, id, after) }

/// Makes a collection, with scenes in it if any are given. It can be undone
#[utoipa::path(post, path = "/collections", tag = "Collections", request_body = NewCollection, responses((status = 201, body = CollectionChanged)))]
async fn make(State(a): S, who: Who, Json(b): Json<NewCollection>) -> R<(axum::http::StatusCode, Json<CollectionChanged>)> {
    who.must_edit()?;
    blocking(move || {
        let scenes = chosen(&a, &who, Which { scenes: b.scenes, query: b.query })?;
        let (id, run) = a.db.write(|c| {
            let name = named(c, &b.name, None)?;
            let run = new_run(c, Some(who.profile), "New collection")?;
            c.execute("INSERT INTO collections(name,created_at,updated_at) VALUES(?1,?2,?2)", params![name, now()])?;
            let id = c.last_insert_rowid();
            let r = Run { c, id: run, from: "person" };
            r.note("collection", id, "made", &Value::Null, &json!(name))?;
            if !scenes.is_empty() { note_scenes(&r, id, &[], &scenes)?; }
            Ok((id, run))
        })?;
        a.library_changed(&[])?;
        Ok((axum::http::StatusCode::CREATED, Json(CollectionChanged { id: Some(id), run: Some(run), scenes: scenes.len() })))
    }).await
}
/// Adds scenes at the end. Those in it already stay where they are
#[utoipa::path(post, path = "/collections/{id}/add", tag = "Collections", params(("id" = i64, Path)), request_body = Which, responses((status = 200, body = CollectionChanged)))]
async fn add(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<Which>) -> R<Json<CollectionChanged>> {
    who.must_edit()?;
    blocking(move || {
        found(a.db.read(|c| seen_in(&a, c, &who, id))?)?;
        let more = chosen(&a, &who, b)?;
        edit(&a, &who, id, "Add to collection", |before| { let had: HashSet<i64> = before.iter().copied().collect(); before.iter().copied().chain(more.into_iter().filter(|s| !had.contains(s))).collect() })
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"scenes": [3]}))]
struct These { scenes: Vec<i64> }
/// Takes scenes out of a collection. The scenes themselves stay
#[utoipa::path(post, path = "/collections/{id}/remove", tag = "Collections", params(("id" = i64, Path)), request_body = These, responses((status = 200, body = CollectionChanged)))]
async fn take_out(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<These>) -> R<Json<CollectionChanged>> {
    who.must_edit()?;
    blocking(move || {
        found(a.db.read(|c| seen_in(&a, c, &who, id))?)?;
        let out: HashSet<i64> = chosen(&a, &who, Which { scenes: b.scenes, query: None })?.into_iter().collect();
        edit(&a, &who, id, "Take out of collection", |before| before.iter().copied().filter(|s| !out.contains(s)).collect())
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"scene": 3, "to": 1}))]
struct Move { scene: i64, /** The number it gets, from 1. Past the last one is the end */ to: usize }
/// Gives a scene another place in a collection. Numbers count the scenes you can see
#[utoipa::path(post, path = "/collections/{id}/move", tag = "Collections", params(("id" = i64, Path)), request_body = Move, responses((status = 200, body = CollectionChanged)))]
async fn move_to(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<Move>) -> R<Json<CollectionChanged>> {
    who.must_edit()?;
    if b.to == 0 { return Err(Problem::field("to", "The first is 1")); }
    blocking(move || {
        let seen = found(a.db.read(|c| seen_in(&a, c, &who, id))?)?;
        found(seen.contains(&b.scene).then_some(()))?;
        let seen: HashSet<i64> = seen.into_iter().collect();
        edit(&a, &who, id, "Move in collection", |before| moved(before, &seen, b.scene, b.to))
    }).await
}
/// The scenes with one of them as number `to` of those that are seen. The others keep their order, also those not seen.
fn moved(all: &[i64], seen: &HashSet<i64>, scene: i64, to: usize) -> Vec<i64> {
    let shown: Vec<i64> = all.iter().copied().filter(|s| seen.contains(s)).collect();
    // Gone since, or there already: nothing moves, also not past what isn't seen.
    if shown.iter().position(|s| *s == scene).is_none_or(|i| i + 1 == to.min(shown.len())) { return all.to_vec(); }
    let others: Vec<i64> = shown.into_iter().filter(|s| *s != scene).collect();
    let mut l: Vec<i64> = all.iter().copied().filter(|s| *s != scene).collect();
    let place = |s: &i64| l.iter().position(|x| x == s);
    let at = match others.get(to - 1) { Some(next) => place(next), None => others.last().and_then(place).map(|i| i + 1) }.unwrap_or(l.len());
    l.insert(at, scene);
    l
}
fn edit(a: &App, who: &Who, id: i64, what: &str, to: impl FnOnce(&[i64]) -> Vec<i64>) -> Result<Json<CollectionChanged>> {
    let (run, n) = a.db.write(|c| {
        // Another may have deleted it a moment ago.
        found(c.prepare_cached("SELECT 1 FROM collections WHERE id=?1")?.exists([id])?.then_some(()))?;
        let before = all_in(c, id)?;
        let after = to(&before);
        if before == after { return Ok((None, 0)); }
        let run = new_run(c, Some(who.profile), what)?;
        note_scenes(&Run { c, id: run, from: "person" }, id, &before, &after)?;
        Ok((Some(run), before.len().abs_diff(after.len())))
    })?;
    if run.is_some() { a.library_changed(&[])?; }
    Ok(Json(CollectionChanged { id: Some(id), run, scenes: n }))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"name": "Harbour nights", "details": "In the order they were made"}))]
struct CollectionEdit { #[serde(default)] name: Option<String>, /** Empty takes it away */ #[serde(default)] details: Option<String>, /** The cover of a scene in it, by its hash. Empty is that of its first scene again */ #[serde(default)] picture: Option<String> }
/// Changes a collection's name, description or picture. What is left out stays
#[utoipa::path(patch, path = "/collections/{id}", tag = "Collections", params(("id" = i64, Path)), request_body = CollectionEdit, responses((status = 200, body = CollectionChanged)))]
async fn change(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<CollectionEdit>) -> R<Json<CollectionChanged>> {
    who.must_edit()?;
    blocking(move || {
        let seen = found(a.db.read(|c| seen_in(&a, c, &who, id))?)?;
        let picture = b.picture.map(|p| p.trim().to_string());
        if let Some(p) = picture.as_deref().filter(|p| !p.is_empty()) && !a.db.read(|c| cover_in(c, p, &seen))? { return Err(Problem::field("picture", "Choose the cover of a scene in it").into()); }
        let details = b.details.map(|d| crate::edit::text("details", Some(d), 20_000)).transpose()?;
        let run = a.db.write(|c| {
            found(c.prepare_cached("SELECT 1 FROM collections WHERE id=?1")?.exists([id])?.then_some(()))?;
            let name = b.name.as_deref().map(|n| named(c, n, Some(id))).transpose()?;
            let run = new_run(c, Some(who.profile), "Edit collection")?;
            let r = Run { c, id: run, from: "person" };
            if let Some(n) = name { r.set("collection", id, "name", json!(n))?; }
            if let Some(d) = details { r.set("collection", id, "details", d)?; }
            if let Some(p) = &picture { r.set("collection", id, "picture", if p.is_empty() { Value::Null } else { json!(p) })?; }
            if c.prepare("SELECT 1 FROM changes WHERE run_id=?1")?.exists([run])? { return Ok(Some(run)); }
            c.execute("DELETE FROM runs WHERE id=?1", [run])?;
            Ok(None)
        })?;
        if run.is_some() { a.library_changed(&[])?; }
        Ok(Json(CollectionChanged { id: Some(id), run, scenes: 0 }))
    }).await
}

/// A deleted collection, kept so that it can come back.
#[derive(Serialize, Deserialize)]
struct Gone { name: String, details: Option<String>, picture: Option<String>, created_at: i64, scenes: Vec<i64> }
/// Deletes a collection. Its scenes stay, and it can be undone. One with scenes you can't see isn't yours to delete
#[utoipa::path(delete, path = "/collections/{id}", tag = "Collections", params(("id" = i64, Path)), responses((status = 200, body = CollectionChanged)))]
async fn delete(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<CollectionChanged>> {
    who.must_edit()?;
    blocking(move || {
        let seen = found(a.db.read(|c| seen_in(&a, c, &who, id))?)?;
        let run = a.db.write(|c| {
            let scenes = all_in(c, id)?;
            if scenes.len() != seen.len() { return Err(Problem::forbidden("Someone who sees every scene in this collection has to delete it").into()); }
            let g = found(c.query_row("SELECT name,details,picture,created_at FROM collections WHERE id=?1", [id], |r| Ok(Gone { name: r.get(0)?, details: r.get(1)?, picture: r.get(2)?, created_at: r.get(3)?, scenes })).optional()?)?;
            let run = new_run(c, Some(who.profile), "Delete collection")?;
            Run { c, id: run, from: "person" }.note("collection", id, "gone", &serde_json::to_value(&g)?, &Value::Null)?;
            c.execute("DELETE FROM collections WHERE id=?1", [id])?;
            Ok(run)
        })?;
        a.library_changed(&[])?;
        Ok(Json(CollectionChanged { id: None, run: Some(run), scenes: seen.len() }))
    }).await
}

// Undoing ----------------------------------------------------------------------------------------

/// What a run did with collections: each with the scenes it had before and after. `gone` and `made` count as all of them.
pub(crate) struct Did { pub id: i64, pub name: String, pub field: String, pub before: Value, pub after: Value }
pub(crate) fn did(c: &Connection, run: i64) -> Result<Vec<Did>> {
    let rows: Vec<(i64, String, String, String)> = c.prepare_cached("SELECT item,field,coalesce(before,'null'),coalesce(after,'null') FROM changes WHERE run_id=?1 AND kind='collection' ORDER BY item,field")?.query_map([run], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut names: BTreeMap<i64, String> = BTreeMap::new();
    let mut out = vec![];
    for (id, field, before, after) in rows {
        let (before, after): (Value, Value) = (serde_json::from_str(&before)?, serde_json::from_str(&after)?);
        if let std::collections::btree_map::Entry::Vacant(e) = names.entry(id) && let Some(n) = c.prepare_cached("SELECT name FROM collections WHERE id=?1")?.query_row([id], |r| r.get(0)).optional()? { e.insert(n); }
        // One that is no longer there is called what it was called then.
        if let Some(n) = match field.as_str() { "gone" => before["name"].as_str(), "made" => after.as_str(), _ => None } { names.entry(id).or_insert_with(|| n.into()); }
        out.push(Did { id, name: String::new(), field, before, after });
    }
    for d in &mut out { d.name = names.get(&d.id).cloned().unwrap_or_default(); }
    Ok(out)
}
pub(crate) fn list_of(v: &Value) -> Vec<i64> { v.as_array().into_iter().flatten().filter_map(Value::as_i64).collect() }
/// Whether someone sees every scene a run moved in or out of collections, and every collection it changed: only then it is theirs to look at or undo.
pub(crate) fn theirs(a: &App, c: &Connection, who: &Who, did: &[Did]) -> Result<bool> {
    if who.viewer.sees_all() { return Ok(true); }
    for d in did {
        let (b, f) = (list_of(if d.field == "gone" { &d.before["scenes"] } else { &d.before }), list_of(&d.after));
        // Those it only left where they were don't matter.
        let moved: Vec<i64> = b.iter().filter(|s| !f.contains(s)).chain(f.iter().filter(|s| !b.contains(s))).copied().collect();
        let n = moved.len();
        if a.index.seen(&who.viewer, moved).len() != n { return Ok(false); }
        if d.field != "gone" && c.prepare_cached("SELECT 1 FROM collections WHERE id=?1")?.exists([d.id])? && seen_in(a, c, who, d.id)?.is_none() { return Ok(false); }
    }
    Ok(true)
}
/// The scenes as they were before a change, keeping what was changed after it: those it added go, those it took out come
/// back behind the one they followed. The order comes back only if nothing was moved since.
fn back(now: &[i64], before: &[i64], after: &[i64]) -> Vec<i64> {
    if now == after { return before.to_vec(); }
    let (was, then): (HashSet<i64>, HashSet<i64>) = (before.iter().copied().collect(), after.iter().copied().collect());
    let mut l: Vec<i64> = now.iter().copied().filter(|s| was.contains(s) || !then.contains(s)).collect();
    for (i, s) in before.iter().enumerate().filter(|(_, s)| !then.contains(s)) {
        if l.contains(s) { continue; }
        let at = before[..i].iter().rev().find_map(|p| l.iter().position(|x| x == p)).map_or(0, |p| p + 1);
        l.insert(at, *s);
    }
    l
}
/// Puts one field of a collection back.
pub(crate) fn undo(c: &Connection, id: i64, field: &str, before: &Value, after: &Value) -> Result<()> {
    if field == "gone" {
        let g: Gone = serde_json::from_value(before.clone())?;
        // A new one of the same name since then keeps it; this one comes back with a mark.
        let taken = |n: &str| -> Result<bool> { Ok(c.prepare_cached("SELECT 1 FROM collections WHERE name=?1")?.exists([n])?) };
        let mut name = g.name.clone();
        while taken(&name)? { name += " (back)"; }
        c.execute("INSERT INTO collections(id,name,details,picture,created_at,updated_at) VALUES(?1,?2,?3,(SELECT hash FROM pictures WHERE hash=?4),?5,?6)", params![id, name, g.details, g.picture, g.created_at, now()])?;
        return write(c, id, &g.scenes);
    }
    // Deleted since: there is nothing left to put back.
    if !c.prepare_cached("SELECT 1 FROM collections WHERE id=?1")?.exists([id])? { return Ok(()); }
    match field {
        "scenes" => write(c, id, &back(&all_in(c, id)?, &list_of(before), &list_of(after))),
        // Made in this run: it goes, unless scenes were added since.
        "made" => { c.execute("DELETE FROM collections WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM collection_scenes WHERE collection_id=?1)", [id])?; Ok(()) }
        f => {
            if crate::lookup::get(c, "collection", id, f)? != *after { return Ok(()); }
            // Another may have taken the old name since.
            if f == "name" && c.prepare_cached("SELECT 1 FROM collections WHERE name=?1 AND id<>?2")?.exists(params![before.as_str(), id])? { return Ok(()); }
            crate::lookup::put(c, "collection", id, f, before)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{back, moved};
    #[test]
    fn moving_counts_what_is_seen() {
        let all: std::collections::HashSet<i64> = [1, 2, 3, 4].into();
        assert_eq!((moved(&[1, 2, 3, 4], &all, 4, 1), moved(&[1, 2, 3, 4], &all, 1, 3), moved(&[1, 2, 3, 4], &all, 2, 99)), (vec![4, 1, 2, 3], vec![2, 3, 1, 4], vec![1, 3, 4, 2]));
        assert_eq!((moved(&[1, 2, 3, 4], &all, 3, 3), moved(&[1, 2, 3, 4], &all, 4, 9), moved(&[1, 2], &all, 3, 1)), (vec![1, 2, 3, 4], vec![1, 2, 3, 4], vec![1, 2]));
        // 8 and 9 aren't seen: they stay with what is before them, and nothing moves past them for nothing.
        let some: std::collections::HashSet<i64> = [1, 2, 3].into();
        assert_eq!((moved(&[8, 1, 9, 2, 3], &some, 3, 1), moved(&[8, 1, 9, 2, 3], &some, 1, 3), moved(&[8, 1, 9, 2, 9], &some, 2, 2)), (vec![8, 3, 1, 9, 2], vec![8, 9, 2, 3, 1], vec![8, 1, 9, 2, 9]));
    }
    #[test]
    fn undoing_keeps_what_was_changed_since() {
        // Nothing since: exactly as it was, also the order.
        assert_eq!(back(&[3, 1, 2], &[1, 2, 3], &[3, 1, 2]), [1, 2, 3]);
        // 4 was added, then 5: only 4 goes.
        assert_eq!(back(&[1, 2, 4, 5], &[1, 2], &[1, 2, 4]), [1, 2, 5]);
        // 2 was taken out, then 5 added: 2 comes back after 1.
        assert_eq!(back(&[1, 3, 5], &[1, 2, 3], &[1, 3]), [1, 2, 3, 5]);
        // The first two were taken out and come back in front, in order, even without the one after them.
        assert_eq!(back(&[4], &[1, 2, 3], &[3]), [1, 2, 4]);
        // Someone put it back already.
        assert_eq!(back(&[1, 3, 2], &[1, 2, 3], &[1, 3]), [1, 3, 2]);
    }
}
