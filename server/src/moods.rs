//! Moods: filters someone gave a name, each of which can apply to all of Alcova at once (docs/v1/api.md#moods). The scenes that
//! fit are worked out once and put on the `Viewer` of each request that lists something, so every list, count and search
//! below it leaves out the rest by itself.
use crate::api::{S, blocking, named};
use crate::auth::Who;
use crate::index::{Viewer, Within};
use crate::problem::{Json, Path, Problem, R};
use crate::{App, auth, db};
use anyhow::Result;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::extract::State;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(moods, make)).routes(routes!(change, remove)).routes(routes!(count)).routes(routes!(choose)) }

// Which scenes fit --------------------------------------------------------------------------------

/// What a set of scenes was worked out from: the library, what the person did, and what plugins found.
type Stamp = (u64, u64, u64);
/// Whose, what they may see, and the filter.
type Key = (i64, Option<Vec<i64>>, String);
/// The scenes of each mood that was asked for, until something they were worked out from changes.
#[derive(Default)]
pub struct Kept { sets: Mutex<HashMap<Key, (Stamp, Arc<Within>)>>, /** Goes up when plugins found something or someone answered */ finds: AtomicU64 }
impl Kept { pub fn found(&self) { self.finds.fetch_add(1, Relaxed); } }
/// More than this many at once are old ones.
const MOST: usize = 50;

/// The filter as a mood means it. To leave a tag out any trace of it is enough, as the video would still play what only isn't
/// marked. To ask for one, the scene or one of its moments must have it: a plugin's guess can hide a scene, never let one in.
fn meant(f: &Value, guesses: bool, out: bool) -> Value {
    let Some(o) = f.as_object() else { return f.clone() };
    for key in ["all", "any"] { if let Some(l) = o.get(key).and_then(Value::as_array) { let l: Vec<Value> = l.iter().map(|x| meant(x, guesses, out)).collect(); return json!({key: l}) } }
    if let Some(x) = o.get("not") { return json!({"not": meant(x, guesses, !out)}) }
    if o.get("field").and_then(Value::as_str) != Some("tags") || o.get("op").and_then(Value::as_str) != Some("any") { return f.clone() }
    let at = |field: &str| { let mut o = o.clone(); o.insert("field".into(), field.into()); Value::Object(o) };
    if !out { return at("tags.anywhere") }
    let any: Vec<Value> = ["tags.anywhere", "performers.tags"].into_iter().chain(guesses.then_some("tags.found")).map(at).collect();
    json!({"any": any})
}
/// The scenes that fit, of those this person may see.
pub fn within(a: &App, who: &Viewer, filter: &Value, guesses: bool) -> Result<Arc<Within>> {
    let filter = meant(filter, guesses, false);
    // A mood only narrows what the limit of its profile leaves.
    let key = (who.profile, who.libraries.clone(), format!("{:?} {filter}", who.within));
    // Read before the scenes: if something changes meanwhile, they are worked out again next time.
    let stamp = (a.revision.load(Relaxed), a.mine_revision(who.profile), a.moods.finds.load(Relaxed));
    if let Some((s, w)) = a.moods.sets.lock().unwrap().get(&key) && *s == stamp { return Ok(w.clone()) }
    // What waits for an answer only leaves scenes out here, so it is no secret from those who may not edit.
    let all = Viewer { edits: true, ..who.clone() };
    let w = Arc::new(Within::new(a.db.read(|c| a.index.query(c, &all, Some(&filter), "", "id", false))?));
    let mut sets = a.moods.sets.lock().unwrap();
    if sets.len() >= MOST { sets.clear(); }
    sets.insert(key, (stamp, w.clone()));
    Ok(w)
}

// Where it applies --------------------------------------------------------------------------------

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Reach { /** What is listed fits the mood */ Lists, /** One thing that was asked for: shown even if it doesn't fit */ One, /** Looking after the library, or changing something */ Whole }
/// What is for looking after the library, and what has nothing to do with scenes. A tag would otherwise look unused there and
/// be deleted. Anything else that is read follows the mood, so a new list does too until it is named here.
const WHOLE: &[&str] = &["better-pictures", "config", "custom", "duplicates", "events", "fields", "files", "folders", "jobs", "libraries", "link-icon", "log", "matches", "me/filters", "me/keys", "me/moods", "me/profiles", "media", "new-scenes", "pairings",
    "performers/doubles", "performers/find-details", "pictures", "plugin-sources", "runs", "scans", "scenes/find-details", "server", "services", "sessions", "settings", "shared-themes", "speed", "stash", "status", "tags/categories", "tags/tidy", "trash", "visual/frames",
    "visual/indexing", "visual/profiles", "workers", "moments/clips", "moments/scan"];
/// The POSTs that list something. All others change something, also what isn't in the mood.
const LISTING: &[&str] = &["/query", "/facets", "/places", "/scenes/folders", "/moments/folders", "/filter-lists", "/visual/search", "/visual/vectors", "/me/pairs/from", "/me/pairs/show"];
/// `path` is what comes after `/api/v1/`.
pub fn reach(method: &Method, path: &str) -> Reach {
    let parts: Vec<&str> = path.split('/').collect();
    if *method == Method::POST {
        let lists = LISTING.iter().any(|p| format!("/{path}").ends_with(p)) || parts.len() == 4 && parts[0] == "plugins" && parts[2] == "api";
        return if lists { Reach::Lists } else { Reach::Whole };
    }
    if *method != Method::GET && *method != Method::HEAD || path == "me" || WHOLE.iter().any(|w| path.strip_prefix(w).is_some_and(|r| r.is_empty() || r.starts_with('/'))) { return Reach::Whole }
    match parts.iter().position(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
        None if parts[0] == "plugins" => Reach::Whole,
        None => Reach::Lists,
        // `scenes/5` and `collections/5/scenes`. Its pictures and the rest belong to a page that is open already.
        Some(i) if i + 1 == parts.len() || parts[0] == "collections" => Reach::One,
        Some(_) => Reach::Whole,
    }
}
/// In an answer, `outside` says that what was asked for isn't in the mood. In a question, `none` asks for everything.
pub const HEADER: &str = "alcova-mood";
/// The mood a device is in, and when it leaves it by itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct In { pub id: i64, pub until: Option<i64> }
impl In {
    pub fn new(id: Option<i64>, until: Option<i64>) -> Option<Self> { id.filter(|_| until.is_none_or(|u| u > db::now())).map(|id| Self { id, until }) }
    /// As the cookie has it: `5`, or `5.1798765432`.
    pub fn write(&self) -> String { self.until.map_or(self.id.to_string(), |u| format!("{}.{u}", self.id)) }
    pub fn read(s: &str) -> Option<Self> {
        let (id, until) = s.split_once('.').map_or((s, None), |(i, u)| (i, Some(u)));
        Self::new(Some(id.parse().ok()?), until.map(str::parse).transpose().ok()?)
    }
}
/// The scenes of the mood this device is in. None without one, or if it was removed meanwhile.
pub fn of(a: &App, who: &Who) -> Result<Option<Arc<Within>>> {
    let Some(mood) = who.mood else { return Ok(None) };
    let row: Option<(String, bool)> = a.db.read(|c| Ok(c.prepare_cached("SELECT filter,guesses FROM moods WHERE id=?1 AND profile_id=?2")?.query_row([mood.id, who.profile], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))?;
    row.map(|(f, g)| within(a, &who.viewer, &serde_json::from_str(&f)?, g)).transpose()
}

// Requests ----------------------------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
struct Mood { id: i64, #[schema(example = "Something light")] name: String, /** As for `/scenes/query` */ #[schema(value_type = Object)] filter: Value, /** What a plugin found and nobody answered yet also leaves a scene out */ guesses: bool,
    /** The name of its icon, such as `sun`. An app that doesn't have it shows the one for moods */ icon: Option<String>,
    /** Optional editable choices for the client that saved it */ #[schema(value_type = Option<Object>)] editor: Option<Value>,
    /** How many scenes fit. Nothing if the filter no longer works, such as after a field it uses went */ scenes: Option<u64> }
#[derive(Serialize, ToSchema)]
struct Moods { /** The one this device is in */ current: Option<i64>, /** When it leaves that by itself, in Unix seconds */ until: Option<i64>, moods: Vec<Mood> }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"name": "Something light", "filter": {"all": [{"field": "duration", "op": "lte", "value": 1200}, {"not": {"field": "tags", "op": "any", "value": [12], "children": true}}]}}))]
struct NewMood { name: String, #[schema(value_type = Object)] filter: Value, #[serde(default = "yes")] #[schema(default = true)] guesses: bool, /** The name of its icon, such as `sun`. An app that doesn't have it shows the one for moods */ icon: Option<String>, /** Optional editable choices for the client that saved it */ #[schema(value_type = Option<Object>)] editor: Option<Value> }
/// As in a mood
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct CountMood { #[schema(value_type = Object)] filter: Value, #[serde(default = "yes")] #[schema(default = true)] guesses: bool }
#[derive(Serialize, ToSchema)]
struct MoodCount { scenes: u64 }
pub(crate) fn yes() -> bool { true }
/// What is left out stays as it is
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct ChangeMood { name: Option<String>, /** The choices of the one before go with its filter, so send `editor` as well if you have them */ #[schema(value_type = Option<Object>)] filter: Option<Value>, guesses: Option<bool>, /** None takes it away */ #[serde(default, deserialize_with = "crate::edit::given")] #[schema(value_type = Option<String>)] icon: Option<Option<String>>, #[schema(value_type = Option<Object>)] editor: Option<Value> }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct ChooseMood { /** None for no mood */ id: Option<i64>, /** Until then, in Unix seconds, such as the next morning. Otherwise until it is changed */ until: Option<i64> }

/// A filter that doesn't work would show an error everywhere, so it isn't saved. It is tried as written, for what this person may
/// ask, and as it is meant.
pub(crate) fn drawn(icon: Option<&str>) -> Result<(), Problem> {
    if icon.is_some_and(|i| i.is_empty() || i.len() > 20 || !i.bytes().all(|b| b.is_ascii_lowercase())) { return Err(Problem::field("icon", "Expected a name of at most 20 letters, a to z")) }
    Ok(())
}
pub(crate) fn works(a: &App, who: &Who, filter: &Value) -> Result<()> {
    if !filter.is_object() { return Err(Problem::field("filter", "Expected an object").into()) }
    let tried = a.db.read(|c| a.index.query(c, &who.viewer, Some(filter), "", "id", false)).and_then(|_| within(a, &who.viewer, filter, true));
    tried.map(|_| ()).map_err(|e| Problem::field("filter", format!("{e:#}")).into())
}
type Row = (i64, String, String, bool, Option<String>, Option<String>);
fn mood(a: &App, who: &Who, (id, name, filter, guesses, editor, icon): Row) -> Result<Mood> {
    let filter: Value = serde_json::from_str(&filter)?;
    let scenes = within(a, &who.viewer, &filter, guesses).ok().map(|w| w.len());
    Ok(Mood { id, name, filter, guesses, scenes, icon, editor: editor.and_then(|e| serde_json::from_str(&e).ok()) })
}
const COLUMNS: &str = "id,name,filter,guesses,editor,icon";
fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> { Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)) }
fn taken(c: &rusqlite::Connection, who: i64, name: &str, but: Option<i64>) -> Result<()> {
    if c.prepare_cached("SELECT 1 FROM moods WHERE profile_id=?1 AND name=?2 AND id IS NOT ?3")?.exists(params![who, name, but])? { return Err(Problem::field("name", "You already have a mood with this name").into()) }
    Ok(())
}

/// My moods, and the one this device is in
#[utoipa::path(get, path = "/me/moods", tag = "Me", responses((status = 200, body = Moods)))]
async fn moods(State(a): S, who: Who) -> R<Json<Moods>> {
    blocking(move || {
        let rows = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT {COLUMNS} FROM moods WHERE profile_id=?1 ORDER BY name"))?.query_map([who.profile], row)?.collect::<rusqlite::Result<Vec<_>>>()?))?;
        let moods = rows.into_iter().map(|r| mood(&a, &who, r)).collect::<Result<Vec<_>>>()?;
        let now = who.mood.filter(|m| moods.iter().any(|x| x.id == m.id));
        Ok(Json(Moods { current: now.map(|m| m.id), until: now.and_then(|m| m.until), moods }))
    }).await
}
/// Make a mood
#[utoipa::path(post, path = "/me/moods", tag = "Me", request_body = NewMood, responses((status = 201, body = Mood)))]
async fn make(State(a): S, who: Who, Json(b): Json<NewMood>) -> R<(StatusCode, Json<Mood>)> {
    let name = named(&b.name)?;
    drawn(b.icon.as_deref())?;
    blocking(move || {
        works(&a, &who, &b.filter)?;
        let r = a.db.write(|c| {
            taken(c, who.profile, &name, None)?;
            Ok(c.query_row(&format!("INSERT INTO moods(profile_id,name,filter,guesses,created_at,editor,icon) VALUES(?1,?2,?3,?4,?5,?6,?7) RETURNING {COLUMNS}"), params![who.profile, name, b.filter.to_string(), b.guesses, db::now(), b.editor.as_ref().map(Value::to_string), b.icon], row)?)
        })?;
        Ok((StatusCode::CREATED, Json(mood(&a, &who, r)?)))
    }).await
}
/// Change a mood. Devices that are in it follow with their next request
#[utoipa::path(patch, path = "/me/moods/{id}", tag = "Me", params(("id" = i64, Path)), request_body = ChangeMood, responses((status = 200, body = Mood)))]
async fn change(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<ChangeMood>) -> R<Json<Mood>> {
    let name = b.name.as_deref().map(named).transpose()?;
    drawn(b.icon.as_ref().and_then(Option::as_deref))?;
    blocking(move || {
        if let Some(f) = &b.filter { works(&a, &who, f)?; }
        let r = a.db.write(|c| {
            if let Some(n) = &name { taken(c, who.profile, n, Some(id))?; }
            Ok(c.query_row(&format!("UPDATE moods SET name=coalesce(?3,name),filter=coalesce(?4,filter),guesses=coalesce(?5,guesses),editor=CASE WHEN ?4 IS NULL THEN editor ELSE ?6 END,icon=CASE WHEN ?7 THEN ?8 ELSE icon END WHERE id=?1 AND profile_id=?2 RETURNING {COLUMNS}"),
                params![id, who.profile, name, b.filter.as_ref().map(Value::to_string), b.guesses, b.editor.as_ref().map(Value::to_string), b.icon.is_some(), b.icon.clone().flatten()], row).optional()?.ok_or_else(Problem::not_found)?)
        })?;
        Ok(Json(mood(&a, &who, r)?))
    }).await
}
/// Remove a mood. Devices that are in it are in none then
#[utoipa::path(delete, path = "/me/moods/{id}", tag = "Me", params(("id" = i64, Path)), responses((status = 204, description = "Removed")))]
async fn remove(State(a): S, who: Who, Path(id): Path<i64>) -> R<StatusCode> {
    blocking(move || {
        if a.db.write(|c| Ok(c.execute("DELETE FROM moods WHERE id=?1 AND profile_id=?2", [id, who.profile])?))? == 0 { return Err(Problem::not_found().into()) }
        Ok(StatusCode::NO_CONTENT)
    }).await
}
/// How many scenes would fit, before saving it
#[utoipa::path(post, path = "/me/moods/count", tag = "Me", request_body = CountMood, responses((status = 200, body = MoodCount)))]
async fn count(State(a): S, who: Who, Json(b): Json<CountMood>) -> R<Json<MoodCount>> {
    blocking(move || { works(&a, &who, &b.filter)?; Ok(Json(MoodCount { scenes: within(&a, &who.viewer, &b.filter, b.guesses)?.len() })) }).await
}
/// Put this device in a mood, or in none
///
/// It belongs to the sign-in, so other devices stay as they are. While sign-in is off it is a cookie. A key belongs to no device.
#[utoipa::path(put, path = "/me/mood", tag = "Me", request_body = ChooseMood, responses((status = 204, description = "From the next request on")))]
async fn choose(State(a): S, who: Who, h: HeaderMap, Json(b): Json<ChooseMood>) -> R<Response> {
    if who.session.is_none() && h.contains_key(header::AUTHORIZATION) { return Err(Problem::field("id", "A mood belongs to a device, and a key to none")) }
    if b.until.is_some_and(|u| u <= db::now()) { return Err(Problem::field("until", "That is over already")) }
    blocking(move || {
        a.db.write(|c| {
            if let Some(id) = b.id && !c.prepare_cached("SELECT 1 FROM moods WHERE id=?1 AND profile_id=?2")?.exists([id, who.profile])? { return Err(Problem::not_found().into()) }
            if let Some(s) = &who.session { c.execute("UPDATE sessions SET mood_id=?2,mood_until=?3 WHERE hash=?1", params![s, b.id, b.id.and(b.until)])?; }
            Ok(())
        })?;
        if who.session.is_some() { return Ok(StatusCode::NO_CONTENT.into_response()) }
        Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, auth::mood_cookie(In::new(b.id, b.until), auth::secure(&h)))]).into_response())
    }).await
}
