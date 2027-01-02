//! Requests about new scenes, and the services that know more about them.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::problem::{Json, Path, Problem, Query, R};
use crate::{App, lookup::{self, Asked, Candidate, Choice, Looked, Sorted}, scenes::{self, Card}, services::{self, Known}, work::{self, NewFiles}};
use anyhow::Result;
use axum::{extract::State, http::{StatusCode, header}, response::{IntoResponse, Response}};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> {
    OpenApiRouter::new().routes(routes!(new_scenes)).routes(routes!(how_many)).routes(routes!(look_up)).routes(routes!(search)).routes(routes!(add)).routes(routes!(leave)).routes(routes!(undo)).routes(routes!(all, set_key, forget_key)).routes(routes!(order)).routes(routes!(link)).routes(routes!(picture)).routes(routes!(look_up_scene)).routes(routes!(use_match)).routes(routes!(categories, get_categories)).routes(routes!(find_details, finding, stop_finding))
}

#[derive(Serialize, ToSchema)]
struct NewScene {
    scene: Card, /** The name of its file */ file: String,
    /// `new`: not looked up. `asked`: being looked up. `ready`: one is certain. `choice`: someone has to choose. `nothing`: not found. `adding`, then `done`
    state: &'static str,
    /** Why it waits, or how it got its details */ note: Option<String>, /** Whether its library may ask services */ askable: bool, matches: Vec<Candidate>, /** What filled it in, for `/runs/{id}/undo` */ run: Option<i64>,
    /** What each service did, in the order they are asked */ services: Vec<Asked>,
}
#[derive(Serialize, ToSchema)]
struct NewScenes { scenes: Vec<NewScene>, /** More than the 300 shown */ more: i64, /** Whether a service can be asked */ services: bool, /** What happens when a scan finds new files */ new_files: NewFiles, last: Option<LastRun>, /** Why looking up didn't work */ trouble: Option<String> }
#[derive(Serialize, ToSchema)]
struct LastRun { run: i64, scenes: i64, at: i64, /** Performers it added */ performers: Vec<String> }
const SEEN: &str = "FROM new_scenes n JOIN scenes s ON s.id=n.scene_id";

/// Scenes a scan found, with what is known about them
#[utoipa::path(get, path = "/new-scenes", tag = "New scenes", responses((status = 200, body = NewScenes)))]
async fn new_scenes(State(a): S, who: Who) -> R<Json<NewScenes>> {
    who.must_edit()?;
    blocking(move || {
        let clients = services::clients(&a)?;
        let has = !clients.is_empty();
        a.db.read(|c| {
            type Row = (i64, String, Option<String>, Option<i64>, String);
            // What was filled in stays a week, to look back at.
            let mut rows: Vec<Row> = c.prepare(&format!("SELECT n.scene_id,n.state,iif(n.state='asked' AND n.early=1,'The file itself isn''t known. It is asked again when its pictures are made',n.note),n.run_id,coalesce(f.name,'') {SEEN} LEFT JOIN files f ON f.id=s.file_id WHERE n.state<>'done' OR n.at>unixepoch()-7*86400 ORDER BY n.state='done',n.at DESC,n.scene_id DESC"))?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<_>>()?;
            rows.retain(|r| a.index.can_see(&who.viewer, r.0));
            let more = rows.len().saturating_sub(300) as i64;
            rows.truncate(300);
            let cards = scenes::cards(&a, c, &who, &rows.iter().map(|r| r.0).collect::<Vec<_>>())?;
            let scenes = rows.into_iter().zip(cards).map(|((id, state, note, run, file), scene)| {
                let matches = if state == "looked" || state == "adding" { lookup::candidates(&a, c, &who.viewer, id)? } else { vec![] };
                let state = match state.as_str() { "new" => "new", "asked" => "asked", "adding" => "adding", "done" => "done", _ if matches.iter().any(|m| m.sure && m.performers.iter().all(|p| p.state != "unclear")) => "ready", _ if !matches.is_empty() => "choice", _ => "nothing" };
                Ok(NewScene { scene, file, state, note, askable: lookup::askable(c, id)?, matches, run, services: lookup::asked(c, &clients, id)? })
            }).collect::<Result<_>>()?;
            // The latest that can still be undone, if someone who looks now would remember it.
            let last: Option<(i64, i64)> = c.query_row("SELECT id,at FROM runs WHERE undone_at IS NULL AND what='New scenes' AND at>unixepoch()-86400 ORDER BY id DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            let last = match last {
                Some((run, at)) => {
                    let of = all_of(&a, &who, c, run)?;
                    let performers = c.prepare("SELECT json_extract(after,'$') FROM changes WHERE run_id=?1 AND kind='performer' AND field='made' ORDER BY item")?.query_map([run], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                    of.filter(|o| !o.is_empty()).map(|o| LastRun { run, scenes: o.len() as i64, at, performers })
                }
                None => None,
            };
            let trouble = c.query_row("SELECT error FROM jobs WHERE kind='lookup' AND error IS NOT NULL ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).optional()?;
            Ok(Json(NewScenes { scenes, more, services: has, new_files: a.work.settings().new_files, last, trouble }))
        })
    }).await
}
/// The scenes a run changed. None if some of them are hidden from this person, who then can't undo it.
fn all_of(a: &App, who: &Who, c: &rusqlite::Connection, run: i64) -> Result<Option<Vec<i64>>> {
    // One that is gone, or part of another scene now, is nobody's to see.
    let mut all: Vec<i64> = c.prepare("SELECT DISTINCT item FROM changes WHERE run_id=?1 AND kind='scene' AND EXISTS(SELECT 1 FROM scenes WHERE id=item)")?.query_map([run], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    all.extend(crate::found::scenes_of(c, run)?);
    Ok(all.iter().all(|s| a.index.can_see(&who.viewer, *s)).then_some(all))
}

#[derive(Serialize, ToSchema)]
struct NewCount { /** New scenes that still need something from a person */ scenes: i64 }
/// How many new scenes wait for someone
#[utoipa::path(get, path = "/new-scenes/count", tag = "New scenes", responses((status = 200, body = NewCount)))]
async fn how_many(State(a): S, who: Who) -> R<Json<NewCount>> {
    who.must_edit()?;
    blocking(move || a.db.read(|c| Ok(Json(NewCount { scenes: c.prepare_cached(&format!("SELECT n.scene_id {SEEN} WHERE n.state IN ('new','looked')"))?.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?.into_iter().filter(|i| a.index.can_see(&who.viewer, *i)).count() as i64 })))).await
}

/// All of these, or 404: what someone can't see doesn't exist.
fn seen(a: &App, who: &Who, scenes: &[i64]) -> Result<()> { found(scenes.iter().all(|s| a.index.can_see(&who.viewer, *s)).then_some(())) }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"scenes": [1]}))]
struct Scenes { scenes: Vec<i64> }
#[derive(Serialize, ToSchema)]
struct HowMany { scenes: usize }
/// Asks the services about these. What is certain is filled in, the rest waits for someone to choose
#[utoipa::path(post, path = "/new-scenes/look-up", tag = "New scenes", request_body = Scenes, responses((status = 202, body = HowMany)))]
async fn look_up(State(a): S, who: Who, Json(b): Json<Scenes>) -> R<(StatusCode, Json<HowMany>)> {
    who.must_edit()?;
    blocking(move || {
        seen(&a, &who, &b.scenes)?;
        if services::clients(&a)?.is_empty() { return Err(Problem::new(StatusCode::CONFLICT, "no_service", "No service has a key yet. An administrator can add one under Settings, Metadata").into()); }
        Ok((StatusCode::ACCEPTED, Json(HowMany { scenes: lookup::ask(&a, &b.scenes)? })))
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"words": "golden morning"}))]
struct Words { /** Words to search for, or a link to a scene at a service */ words: String }
/// Asks the services with other words, or about a link
#[utoipa::path(post, path = "/new-scenes/{id}/search", tag = "New scenes", params(("id" = i64, Path)), request_body = Words, responses((status = 200, body = Vec<Candidate>)))]
async fn search(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<Words>) -> R<Json<Vec<Candidate>>> {
    who.must_edit()?;
    blocking(move || {
        seen(&a, &who, &[id])?;
        found(a.db.read(|c| Ok(c.prepare("SELECT 1 FROM new_scenes WHERE scene_id=?1 AND state<>'done'")?.exists([id])?))?.then_some(()))?;
        lookup::search(&a, id, &b.words)?;
        let _ = a.work.events.send(work::Event::Work);
        a.db.read(|c| Ok(Json(lookup::candidates(&a, c, &who.viewer, id)?)))
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct Add { scenes: Vec<Choice>, /** Take the first suggestion where none is certain or chosen */ #[serde(default)] first: bool }
/// Fills in the details of a match. What is there already stays, and all of it can be undone
#[utoipa::path(post, path = "/new-scenes/add", tag = "New scenes", request_body = Add, responses((status = 202, body = HowMany)))]
async fn add(State(a): S, who: Who, Json(b): Json<Add>) -> R<(StatusCode, Json<HowMany>)> {
    who.must_edit()?;
    blocking(move || {
        seen(&a, &who, &b.scenes.iter().map(|s| s.scene).collect::<Vec<_>>())?;
        // Nobody learns a name by guessing numbers.
        let people: Vec<i64> = b.scenes.iter().flat_map(|s| s.people.values()).filter_map(|p| p.parse().ok()).collect();
        a.db.read(|c| found(people.iter().all(|p| a.index.name(c, &who.viewer, "performers", *p).is_some()).then_some(())).map_err(Into::into))?;
        Ok((StatusCode::ACCEPTED, Json(HowMany { scenes: lookup::add(&a, who.profile, b.scenes, b.first)? })))
    }).await
}
/// Takes these off the list of new scenes. The scenes stay as they are
#[utoipa::path(post, path = "/new-scenes/leave", tag = "New scenes", request_body = Scenes, responses((status = 204)))]
async fn leave(State(a): S, who: Who, Json(b): Json<Scenes>) -> R<StatusCode> {
    who.must_edit()?;
    blocking(move || {
        seen(&a, &who, &b.scenes)?;
        a.db.write(|c| { for s in &b.scenes { c.execute("DELETE FROM new_scenes WHERE scene_id=?1", [s])?; c.execute("DELETE FROM matches WHERE kind='scene' AND item=?1 AND state='open'", [s])?; } Ok(()) })?;
        let _ = a.work.events.send(work::Event::Work);
        Ok(StatusCode::NO_CONTENT)
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({}))]
struct Undo { /** Only for these scenes. All of them if left out */ #[serde(default)] scenes: Option<Vec<i64>>, /** Only for these performers */ #[serde(default)] performers: Option<Vec<i64>>,
    /** Also take back found moments that were changed after they were added, to answer them again */ #[serde(default)] changed: bool }
/// Puts back what was there before, except where it was changed again since
#[utoipa::path(post, path = "/runs/{id}/undo", tag = "New scenes", params(("id" = i64, Path)), request_body = Undo, responses((status = 200, body = HowMany)))]
async fn undo(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<Undo>) -> R<Json<HowMany>> {
    who.must_edit()?;
    blocking(move || {
        // A copy from Stash goes as a whole, as it came.
        if a.db.read(|c| crate::stash_copy::is_copy(c, id))? {
            who.must_administer()?;
            if b.scenes.is_some() || b.performers.is_some() { return Err(Problem::field("scenes", "A copy from Stash is undone as a whole").into()); }
            let open: bool = a.db.read(|c| Ok(c.query_row("SELECT undone_at IS NULL FROM runs WHERE id=?1", [id], |r| r.get(0))?))?;
            return Ok(Json(HowMany { scenes: if open { crate::stash_copy::undo(&a, id)? } else { 0 } }));
        }
        match (&b.scenes, &b.performers) {
            (Some(s), _) => seen(&a, &who, s)?,
            (None, Some(p)) => { found(a.db.read(|c| Ok(p.iter().all(|i| a.index.name(c, &who.viewer, "performers", *i).is_some()).then_some(())))?)?; }
            // A run that only changed performers is theirs to undo who can see those performers.
            (None, None) => { found(a.db.read(|c| Ok(match all_of(&a, &who, c, id)? { Some(s) if s.is_empty() => {
                // Someone who went into another one since doesn't stop the rest from being undone.
                let people: Vec<(i64, bool)> = c.prepare("SELECT DISTINCT item,EXISTS(SELECT 1 FROM performers WHERE id=item) FROM changes WHERE run_id=?1 AND kind='performer'")?.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
                let open: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM runs WHERE id=?1 AND undone_at IS NULL)", [id], |r| r.get(0))?;
                // Tags are everyone's who may edit.
                let tags = c.prepare("SELECT 1 FROM changes WHERE run_id=?1 AND kind='tag'")?.exists([id])?;
                let kept = crate::collections::did(c, id)?;
                (open && (!people.is_empty() || tags || !kept.is_empty()) && crate::collections::theirs(&a, c, &who, &kept)? && people.iter().all(|(p, here)| !here || a.index.name(c, &who.viewer, "performers", *p).is_some())).then_some(())
            } s => s.map(|_| ()) }))?)?; }
        }
        Ok(Json(HowMany { scenes: lookup::undo(&a, id, b.scenes.as_deref(), b.performers.as_deref(), b.changed)? }))
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({}))]
struct LookUp { /** Words to search for, or a link to a scene at a service. By its file if left out */ #[serde(default)] words: Option<String>, /** Fill in a certain match at once. Without, matches are only suggested, also from services that know the scene already, as the editor wants */ #[serde(default = "yes")] apply: bool }
fn yes() -> bool { true }
/// Asks the services that don't know this scene yet. A certain match fills in what is empty at once, and can be undone
#[utoipa::path(post, path = "/scenes/{id}/look-up", tag = "New scenes", params(("id" = i64, Path)), request_body = LookUp, responses((status = 200, body = Looked)))]
async fn look_up_scene(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<LookUp>) -> R<Json<Looked>> {
    who.must_edit()?;
    blocking(move || {
        seen(&a, &who, &[id])?;
        if services::clients(&a)?.is_empty() { return Err(Problem::new(StatusCode::CONFLICT, "no_service", "No service has a key yet. An administrator can add one under Settings, Metadata").into()); }
        let l = lookup::look_up_scene(&a, &who.viewer, id, b.words.as_deref(), b.apply)?;
        let _ = a.work.events.send(work::Event::Work);
        Ok(Json(l))
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"match": 1}))]
struct UseThis { r#match: i64, /** For performers that aren't clear, by their id at the service: the id of someone here, `new` or `no` */ #[serde(default)] people: lookup::Answers }
/// Fills in this scene from one of the matches its look-up found. What is there already stays
#[utoipa::path(post, path = "/scenes/{id}/use", tag = "New scenes", params(("id" = i64, Path)), request_body = UseThis, responses((status = 200, body = Looked)))]
async fn use_match(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<UseThis>) -> R<Json<Looked>> {
    who.must_edit()?;
    blocking(move || {
        seen(&a, &who, &[id])?;
        found(a.db.read(|c| Ok(c.prepare("SELECT 1 FROM matches WHERE id=?1 AND kind='scene' AND item=?2 AND state='open'")?.exists(params![b.r#match, id])?))?.then_some(()))?;
        let people: Vec<i64> = b.people.values().filter_map(|p| p.parse().ok()).collect();
        a.db.read(|c| found(people.iter().all(|p| a.index.name(c, &who.viewer, "performers", *p).is_some()).then_some(())).map_err(Into::into))?;
        let l = lookup::use_here(&a, &who.viewer, &Choice { scene: id, r#match: Some(b.r#match), people: b.people })?;
        let _ = a.work.events.send(work::Event::Work);
        Ok(Json(l))
    }).await
}

/// How many tags have a category from a service, such as "Hair color"
#[utoipa::path(get, path = "/tags/categories", tag = "Server", responses((status = 200, body = Sorted)))]
async fn categories(State(a): S, who: Who) -> R<Json<Sorted>> { who.must_administer()?; blocking(move || Ok(Json(lookup::sorted(&a)?))).await }
/// Asks the services for the categories of the tags they know, in the background. The first in order that has one decides
#[utoipa::path(post, path = "/tags/categories", tag = "Server", responses((status = 202, body = Sorted)))]
async fn get_categories(State(a): S, who: Who) -> R<(StatusCode, Json<Sorted>)> {
    who.must_administer()?;
    blocking(move || {
        if services::clients(&a)?.is_empty() { return Err(Problem::new(StatusCode::CONFLICT, "no_service", "No service has a key yet").into()); }
        lookup::sort_tags(&a)?;
        Ok((StatusCode::ACCEPTED, Json(lookup::sorted(&a)?)))
    }).await
}

// Services ---------------------------------------------------------------------------------------

fn known(a: &App, who: &Who) -> Result<Json<Vec<Known>>> { let mut all = services::all(a)?; lookup::link_state(a, &who.viewer, &mut all)?; Ok(Json(all)) }

/// The services that can be asked, in order. The first with a certain match fills in the details, the others what it leaves empty
#[utoipa::path(get, path = "/services", tag = "Server", responses((status = 200, body = Vec<Known>)))]
async fn all(State(a): S, who: Who) -> R<Json<Vec<Known>>> { who.must_administer()?; blocking(move || known(&a, &who)).await }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"endpoint": "https://stashdb.org/graphql", "key": "…"}))]
struct NewKey { endpoint: String, /** Tried first, and kept only if it works. It's never told again */ key: String }
/// Adds a service, or another key for it
#[utoipa::path(put, path = "/services", tag = "Server", request_body = NewKey, responses((status = 200, body = Vec<Known>)))]
async fn set_key(State(a): S, who: Who, Json(b): Json<NewKey>) -> R<Json<Vec<Known>>> {
    who.must_administer()?;
    blocking(move || { services::set_key(&a, b.endpoint.trim(), Some(b.key.trim())).map_err(|e| anyhow::Error::from(Problem::field("key", format!("{e:#}"))))?; lookup::sort_new_tags(&a)?; known(&a, &who) }).await
}
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
struct Which { endpoint: String }
/// Forgets the key for a service, which is then no longer asked
#[derive(Deserialize, ToSchema)]
struct Order { /** Addresses of services with a key, the first asked first */ endpoints: Vec<String> }
/// Puts the services in the order they are asked. The first with a certain match fills in the details, the others what it leaves empty
#[utoipa::path(put, path = "/services/order", tag = "Server", request_body = Order, responses((status = 200, body = Vec<Known>)))]
async fn order(State(a): S, who: Who, Json(b): Json<Order>) -> R<Json<Vec<Known>>> {
    who.must_administer()?;
    blocking(move || { services::reorder(&a, &b.endpoints)?; known(&a, &who) }).await
}
#[utoipa::path(delete, path = "/services", tag = "Server", params(Which), responses((status = 200, body = Vec<Known>)))]
async fn forget_key(State(a): S, who: Who, Query(q): Query<Which>) -> R<Json<Vec<Known>>> {
    who.must_administer()?;
    blocking(move || { services::set_key(&a, &q.endpoint, None)?; known(&a, &who) }).await
}
#[derive(Deserialize, ToSchema)]
struct LinkThis { endpoint: String }
/// Asks a service about every scene you can see that it doesn't know yet, in the background. What it is certain of is tied to it, and fills in what is empty
#[utoipa::path(post, path = "/services/link", tag = "Server", request_body = LinkThis, responses((status = 200, body = Vec<Known>)))]
async fn link(State(a): S, who: Who, Json(b): Json<LinkThis>) -> R<Json<Vec<Known>>> {
    who.must_administer()?;
    blocking(move || {
        if !services::clients(&a)?.iter().any(|c| c.endpoint == b.endpoint) { return Err(Problem::new(StatusCode::CONFLICT, "no_service", "That service has no key").into()); }
        lookup::link_all(&a, &who.viewer, &b.endpoint)?;
        known(&a, &who)
    }).await
}
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
struct Of { /** Someone in it, by their id at the service. The scene itself if left out */ #[serde(default)] person: Option<String>, /** Which of its pictures, by an id in `pictures`. The best one if left out */ #[serde(default)] image: Option<String> }
/// The picture of a match, loaded from the service by the server
#[utoipa::path(get, path = "/matches/{id}/picture", tag = "New scenes", params(("id" = i64, Path), Of), responses((status = 200, description = "The picture", content_type = "image/webp")))]
async fn picture(State(a): S, who: Who, Path(id): Path<i64>, Query(q): Query<Of>) -> R<Response> {
    who.must_edit()?;
    let turn = crate::timing::turn(a.drawing.clone().acquire_owned()).await.map_err(anyhow::Error::from)?;
    let b = blocking(move || {
        let _turn = turn;
        let (kind, item): (String, i64) = found(a.db.read(|c| Ok(c.prepare_cached("SELECT kind,item FROM matches WHERE id=?1")?.query_row(params![id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))?)?;
        if kind == "performer" { found(a.db.read(|c| Ok(a.index.name(c, &who.viewer, "performers", item)))?)?; } else { seen(&a, &who, &[item])?; }
        Ok(std::fs::read(found(lookup::picture(&a, id, q.person.as_deref(), q.image.as_deref())?)?)?)
    }).await?;
    Ok(([(header::CONTENT_TYPE, "image/webp"), (header::CACHE_CONTROL, "private, max-age=86400")], b).into_response())
}

// Many scenes at once -----------------------------------------------------------------------------

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"scenes": [1, 2], "want": {"fields": ["title", "tags"], "people": "name"}}))]
struct FindDetails {
    /** These scenes. Or leave it out and give a filter and words, as for `/scenes/query`, for all it shows */ #[serde(default)] scenes: Option<Vec<i64>>,
    #[serde(default)] #[schema(value_type = Option<Object>)] filter: Option<serde_json::Value>,
    #[serde(default)] q: String,
    #[serde(default)] want: lookup::Want,
}
/// Finds details for many scenes in the background, as one run that can be undone. Only certain matches fill in, and only what is empty
#[utoipa::path(post, path = "/scenes/find-details", tag = "New scenes", request_body = FindDetails, responses((status = 202, body = HowMany)))]
async fn find_details(State(a): S, who: Who, Json(b): Json<FindDetails>) -> R<(StatusCode, Json<HowMany>)> {
    who.must_edit()?;
    blocking(move || {
        let scenes = match b.scenes { Some(s) => s, None => a.db.read(|c| a.index.query(c, &who.viewer, b.filter.as_ref(), &b.q, "date", true))? };
        Ok((StatusCode::ACCEPTED, Json(HowMany { scenes: lookup::find_many(&a, &who.viewer, scenes, b.want)? })))
    }).await
}
#[derive(Serialize, ToSchema)]
struct FindState { /** While it goes on */ now: Option<lookup::Finding>, /** The last time, if it can still be undone */ last: Option<LastFind> }
#[derive(Serialize, ToSchema)]
struct LastFind { run: i64, /** Asked about */ scenes: i64, /** Of those, filled in and not undone */ filled: i64, at: i64 }
/// How finding details for many scenes goes
#[utoipa::path(get, path = "/scenes/find-details", tag = "New scenes", responses((status = 200, body = FindState)))]
async fn finding(State(a): S, who: Who) -> R<Json<FindState>> {
    who.must_edit()?;
    blocking(move || {
        let last = a.db.read(|c| {
            let Some((run, at)): Option<(i64, i64)> = c.query_row("SELECT id,at FROM runs WHERE what='Find details' AND profile_id=?1 AND undone_at IS NULL ORDER BY id DESC LIMIT 1", [who.viewer.profile], |r| Ok((r.get(0)?, r.get(1)?))).optional()? else { return Ok(None) };
            let scenes: Vec<i64> = c.prepare_cached("SELECT scene_id FROM run_scenes WHERE run_id=?1")?.query_map([run], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let filled: i64 = c.query_row("SELECT count(DISTINCT item) FROM changes WHERE run_id=?1 AND kind='scene'", [run], |r| r.get(0))?;
            Ok((!scenes.is_empty() && scenes.iter().all(|s| a.index.can_see(&who.viewer, *s))).then_some(LastFind { run, scenes: scenes.len() as i64, filled, at }))
        })?;
        Ok(Json(FindState { now: lookup::finding(), last }))
    }).await
}
/// Stops finding details after the scenes being asked about now. What was filled in stays, and can be undone
#[utoipa::path(delete, path = "/scenes/find-details", tag = "New scenes", responses((status = 204, description = "It stops in a moment")))]
async fn stop_finding(who: Who) -> R<StatusCode> { who.must_edit()?; lookup::stop_finding(); Ok(StatusCode::NO_CONTENT) }
