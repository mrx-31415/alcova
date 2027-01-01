//! Pictures that show what a tag means, and ones that are easily taken for it: for people, and for plugins that learn tags.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::db::now;
use crate::media::Frame;
use crate::pictures::Kept;
use crate::problem::{Json, Path, Problem, Query, R};
use crate::{App, scenes};
use anyhow::Result;
use axum::extract::State;
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

/// Enough to show what is meant, and few enough to look through.
const MOST: i64 = 60;
const NOTE: usize = 200;
/// How long one that was taken away can be put back.
const KEPT_S: i64 = 30 * 86400;
/// The permission of a plugin to ask for them, as the person it answers, and the question itself.
pub const READ: &str = "tags.examples";

pub fn routes() -> OpenApiRouter<Arc<App>> { 
    // Only this one takes a whole picture.
    OpenApiRouter::new().routes(routes!(list, add)).routes(routes!(change, remove)).merge(OpenApiRouter::new().routes(routes!(upload)).layer(axum::extract::DefaultBodyLimit::max(30 << 20)))
}

#[derive(Serialize, ToSchema)]
pub struct TagExample {
    pub id: i64, /** For `/pictures/{hash}` */ pub picture: String, /** Whether it shows the tag. If not, it only looks like it */ pub shows: bool, pub note: Option<String>,
    /** The scene it is from. None for a picture that was given */ pub scene: Option<i64>, pub seconds: Option<f64>,
}
#[derive(Serialize, ToSchema)]
pub struct TagExamples { pub examples: Vec<TagExample>, /** How many a tag can have */ pub most: i64 }

fn seen_tag(a: &App, c: &Connection, who: &Who, tag: i64) -> Result<bool> { Ok(a.index.name(c, &who.viewer, "tags", tag).is_some()) }
/// Those of a tag this person can see, what shows it first.
fn of(a: &App, c: &Connection, who: &Who, tag: i64) -> Result<Vec<TagExample>> {
    let all = c.prepare_cached("SELECT id,picture,shows,note,scene_id,seconds FROM tag_examples WHERE tag_id=?1 AND gone_at IS NULL ORDER BY shows DESC,id")?
        .query_map([tag], |r| Ok(TagExample { id: r.get(0)?, picture: r.get(1)?, shows: r.get(2)?, note: r.get(3)?, scene: r.get(4)?, seconds: r.get(5)? }))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(all.into_iter().filter(|e| e.scene.is_none_or(|s| a.index.can_see(&who.viewer, s))).collect())
}
fn all(a: &App, who: &Who, tag: i64) -> Result<TagExamples> {
    a.db.read(|c| { found(seen_tag(a, c, who, tag)?.then_some(()))?; Ok(TagExamples { examples: of(a, c, who, tag)?, most: MOST }) })
}
/// Whether this picture is an example someone may see.
pub fn sees(a: &App, c: &Connection, who: &Who, hash: &str) -> Result<bool> {
    let used = c.prepare_cached("SELECT tag_id,scene_id FROM tag_examples WHERE picture=?1 AND gone_at IS NULL")?.query_map([hash], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<(i64, Option<i64>)>>>()?;
    for (tag, scene) in used { if scene.is_none_or(|s| a.index.can_see(&who.viewer, s)) && seen_tag(a, c, who, tag)? { return Ok(true) } }
    Ok(false)
}
fn note(n: Option<&str>) -> Result<Option<&str>> {
    let n = n.map(str::trim).filter(|n| !n.is_empty());
    if n.is_some_and(|n| n.chars().count() > NOTE || n.chars().any(char::is_control)) { return Err(Problem::field("note", format!("One line of at most {NOTE} characters")).into()) }
    Ok(n)
}
/// Looked at after the change, which is taken back when it was one too many.
fn not_too_many(c: &Connection, tag: i64) -> Result<()> {
    let n: i64 = c.query_row("SELECT count(*) FROM tag_examples WHERE tag_id=?1 AND gone_at IS NULL", [tag], |r| r.get(0))?;
    if n > MOST { return Err(Problem::field("tag", format!("A tag can have {MOST} examples. Take one away first")).into()) }
    Ok(())
}
/// Keeps the picture with the tag. The same picture again only changes what is said about it.
fn keep(a: &App, who: &Who, tag: i64, picture: &[u8], from: Option<(i64, f64)>, shows: bool, about: Option<&str>) -> Result<TagExamples> {
    let kept = Kept::new(a, picture).map_err(|_| Problem::field("picture", "This isn't a picture Alcova can read"))?;
    a.db.write(|c| {
        // Looked at again here: the tag or the scene may have gone meanwhile.
        found(c.prepare_cached("SELECT 1 FROM tags WHERE id=?1")?.exists([tag])?.then_some(()))?;
        if let Some((s, _)) = from { found(c.prepare_cached("SELECT 1 FROM scenes WHERE id=?1")?.exists([s])?.then_some(()))?; }
        c.execute("DELETE FROM tag_examples WHERE gone_at<?1", [now() - KEPT_S])?;
        kept.note(c)?;
        c.execute("INSERT INTO tag_examples(tag_id,shows,picture,scene_id,seconds,note,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)
            ON CONFLICT(tag_id,picture) DO UPDATE SET shows=excluded.shows,note=coalesce(excluded.note,note),scene_id=excluded.scene_id,seconds=excluded.seconds,gone_at=NULL",
            params![tag, shows, kept.hash, from.map(|f| f.0), from.map(|f| f.1), about, now()])?;
        not_too_many(c, tag)
    })?;
    all(a, who, tag)
}

/// Pictures that show what a tag means, and ones that only look like it, as far as you can see them
#[utoipa::path(get, path = "/tags/{id}/examples", tag = "Tags", params(("id" = i64, Path)), responses((status = 200, body = TagExamples)))]
async fn list(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<TagExamples>> { blocking(move || all(&a, &who, id)).await.map(Json) }

fn yes() -> bool { true }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"scene": 1, "seconds": 61.5}))]
struct NewExample { scene: i64, seconds: f64, /** Whether it shows the tag. If not, it only looks like it */ #[serde(default = "yes")] shows: bool, /** One line, such as what to look at */ #[serde(default)] note: Option<String> }
/// Adds the picture at a time in a scene to a tag. It is kept by itself, so it stays the same when the file is replaced
#[utoipa::path(post, path = "/tags/{id}/examples", tag = "Tags", params(("id" = i64, Path)), request_body = NewExample, responses((status = 201, body = TagExamples)))]
async fn add(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<NewExample>) -> R<(StatusCode, Json<TagExamples>)> {
    who.must_edit()?;
    if !b.seconds.is_finite() || b.seconds < 0.0 { return Err(Problem::field("seconds", "A time in seconds")) }
    let app = a.clone();
    let (who, b, path) = blocking(move || {
        note(b.note.as_deref())?;
        found(app.index.can_see(&who.viewer, b.scene).then_some(()))?;
        let path: String = found(app.db.read(|c| {
            found(seen_tag(&app, c, &who, id)?.then_some(()))?;
            Ok(c.prepare_cached(&format!("SELECT {} {}", scenes::PATH, scenes::FILE))?.query_row([b.scene], |r| r.get(0)).optional()?)
        })?)?;
        Ok((who, b, path))
    }).await?;
    let frame = Frame { at: b.seconds, exact: true, near: false, width: 1280, pts: None, part: None };
    let jpeg = crate::timing::outside(crate::timing::Busy::Frame, a.frames.get(&path, &frame)).await.ok().flatten().ok_or_else(|| Problem::field("seconds", "The video has no picture there"))?;
    blocking(move || keep(&a, &who, id, &jpeg, Some((b.scene, b.seconds)), b.shows, note(b.note.as_deref())?)).await.map(|e| (StatusCode::CREATED, Json(e)))
}

#[derive(Deserialize, IntoParams, ToSchema)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
struct Given { /// Whether it shows the tag. If not, it only looks like it
    #[serde(default = "yes")] shows: bool }
/// Adds a picture of your own to a tag, sent as the picture itself (JPEG, PNG, WebP or GIF, at most 30 MB). Everyone who sees the tag sees it
#[utoipa::path(put, path = "/tags/{id}/examples", tag = "Tags", params(("id" = i64, Path), Given), request_body(content = Vec<u8>, content_type = "image/*"), responses((status = 200, body = TagExamples)))]
async fn upload(State(a): S, who: Who, Path(id): Path<i64>, Query(q): Query<Given>, body: axum::body::Bytes) -> R<Json<TagExamples>> {
    who.must_edit()?;
    blocking(move || { found(a.db.read(|c| seen_tag(&a, c, &who, id))?.then_some(()))?; keep(&a, &who, id, &body, None, q.shows, None) }).await.map(Json)
}

/// The tag of an example this person can see, also of one that was taken away.
fn tag_of(a: &App, who: &Who, id: i64) -> Result<i64> {
    let (tag, scene): (i64, Option<i64>) = found(a.db.read(|c| Ok(c.prepare_cached("SELECT tag_id,scene_id FROM tag_examples WHERE id=?1")?.query_row([id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))?)?;
    found((scene.is_none_or(|s| a.index.can_see(&who.viewer, s)) && a.db.read(|c| seen_tag(a, c, who, tag))?).then_some(()))?;
    Ok(tag)
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"shows": false}))]
struct ExampleEdit { #[serde(default)] shows: Option<bool>, /** Empty takes it away */ #[serde(default)] note: Option<String>, /** `false` puts back one that was taken away */ #[serde(default)] gone: Option<bool> }
/// Changes what is said about an example, or puts back one that was taken away in the last 30 days
#[utoipa::path(patch, path = "/tag-examples/{id}", tag = "Tags", params(("id" = i64, Path)), request_body = ExampleEdit, responses((status = 200, body = TagExamples)))]
async fn change(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<ExampleEdit>) -> R<Json<TagExamples>> {
    who.must_edit()?;
    blocking(move || {
        let (tag, about) = (tag_of(&a, &who, id)?, note(b.note.as_deref())?);
        a.db.write(|c| {
            if let Some(s) = b.shows { c.execute("UPDATE tag_examples SET shows=?2 WHERE id=?1", params![id, s])?; }
            if b.note.is_some() { c.execute("UPDATE tag_examples SET note=?2 WHERE id=?1", params![id, about])?; }
            if let Some(g) = b.gone { c.execute("UPDATE tag_examples SET gone_at=?2 WHERE id=?1", params![id, g.then(now)])?; }
            not_too_many(c, tag)
        })?;
        all(&a, &who, tag)
    }).await.map(Json)
}
/// Takes an example away from its tag. The scene and the file stay as they are
#[utoipa::path(delete, path = "/tag-examples/{id}", tag = "Tags", params(("id" = i64, Path)), responses((status = 200, body = TagExamples)))]
async fn remove(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<TagExamples>> {
    who.must_edit()?;
    blocking(move || {
        let tag = tag_of(&a, &who, id)?;
        a.db.write(|c| Ok(c.execute("UPDATE tag_examples SET gone_at=?2 WHERE id=?1 AND gone_at IS NULL", [id, now()])?))?;
        all(&a, &who, tag)
    }).await.map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wanted { tags: Vec<i64> }
/// What a plugin hears: the examples of these tags the person it answers can see.
pub fn asked(a: &App, who: &Who, input: Value) -> Result<Value> {
    let w: Wanted = serde_json::from_value(input).map_err(|e| Problem::field("input", e.to_string()))?;
    if w.tags.len() > 200 { return Err(Problem::field("tags", "At most 200 at once").into()) }
    let tags = a.db.read(|c| w.tags.iter().filter_map(|t| match seen_tag(a, c, who, *t) {
        Ok(false) => None, Err(e) => Some(Err(e)),
        Ok(true) => Some(of(a, c, who, *t).map(|e| json!({"id": t, "examples": e}))),
    }).collect::<Result<Vec<_>>>())?;
    Ok(json!({"tags": tags}))
}
