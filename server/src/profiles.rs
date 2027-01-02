//! Profiles: ways of using Alcova that belong to one person, each with its own limit, moods, history and taste
//! (docs/v1/api.md#profiles). What is outside the limit isn't there, and nothing says so. Which profile a request is in, and its
//! limit, is settled in `auth`.
use crate::api::{S, blocking, named};
use crate::auth::{self, Scope, Who};
use crate::index::Viewer;
use crate::moods::{drawn, within, works, yes};
use crate::problem::{Json, Path, Problem, R};
use crate::{App, db};
use anyhow::Result;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{AppendHeaders, IntoResponse, Response};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(profiles, make)).routes(routes!(change, remove)).routes(routes!(switch)) }

/// What is in a profile. What doesn't fit isn't there
#[derive(Serialize, ToSchema)]
struct Limit { /** As for `/scenes/query` */ #[schema(value_type = Object)] filter: Value, /** What a plugin found and nobody answered yet also leaves a scene out */ guesses: bool, /** Optional editable choices for the client that saved it */ #[schema(value_type = Option<Object>)] editor: Option<Value>,
    /** How many scenes fit. Nothing if the filter no longer works: then the profile is empty */ scenes: Option<u64> }
#[derive(Serialize, ToSchema)]
struct Profile { id: i64, #[schema(example = "Living room")] name: String, /** As that of a mood */ icon: Option<String>, /** Only told in a profile without one */ limit: Option<Limit>, /** Whether the library can be changed in it, if you may */ edits: bool }
#[derive(Serialize, ToSchema)]
struct Profiles { /** The one this device is in */ current: i64, /** Whether limits are told and can be set from here: only in a profile without one, as elsewhere not everything is there to choose from */ limits: bool, profiles: Vec<Profile> }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"name": "Living room", "filter": {"not": {"field": "tags", "op": "any", "value": [12], "children": true}}, "copy": true}))]
struct NewProfile { name: String, icon: Option<String>, /** Its limit, as for a mood. Without one everything you see is in it */ #[schema(value_type = Option<Object>)] filter: Option<Value>, #[serde(default = "yes")] #[schema(default = true)] guesses: bool, #[schema(value_type = Option<Object>)] editor: Option<Value>,
    /** Whether the library can be changed in it, if you may */ #[serde(default = "yes")] #[schema(default = true)] edits: bool, /** Start with a copy of your ratings, favorites and picks, of what is within its limit */ #[serde(default)] copy: bool }
/// What is left out stays as it is
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct ChangeProfile { name: Option<String>, /** None takes it away */ #[serde(default, deserialize_with = "crate::edit::given")] #[schema(value_type = Option<String>)] icon: Option<Option<String>>, /** None takes the limit away. The choices of the one before go with it, so send `editor` as well if you have them */ #[serde(default, deserialize_with = "crate::edit::given")] #[schema(value_type = Option<Object>)] filter: Option<Option<Value>>,
    guesses: Option<bool>, #[schema(value_type = Option<Object>)] editor: Option<Value>, edits: Option<bool> }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct Switch { id: i64 }

type Row = (i64, String, Option<String>, Option<String>, bool, Option<String>, bool);
const COLUMNS: &str = "id,name,icon,filter,guesses,editor,edits";
fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> { Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)) }
fn profile(a: &App, who: &Who, (id, name, icon, filter, guesses, editor, edits): Row) -> Result<Profile> {
    if who.limit.is_some() { return Ok(Profile { id, name, icon, limit: None, edits }) }
    let limit = filter.map(|f| -> Result<Limit> {
        let filter: Value = serde_json::from_str(&f)?;
        let scenes = within(a, &Viewer { profile: id, ..who.viewer.clone() }, &filter, guesses).ok().map(|w| w.len());
        Ok(Limit { filter, guesses, scenes, editor: editor.and_then(|e| serde_json::from_str(&e).ok()) })
    }).transpose()?;
    Ok(Profile { id, name, icon, limit, edits })
}
fn may(who: &Who) -> R<()> {
    if who.scope != Scope::Admin { return Err(Problem::forbidden("This key can't change profiles")) }
    Ok(())
}
/// A limit is only set from a profile without one. So there is always one left that has everything, if that one can't be removed either.
fn chooses(who: &Who) -> R<()> { if who.limit.is_none() { Ok(()) } else { Err(Problem::field("filter", "What a profile shows is chosen in one without a limit")) } }
fn taken(c: &Connection, person: i64, name: &str, but: Option<i64>) -> Result<()> {
    if c.prepare_cached("SELECT 1 FROM profiles WHERE person_id=?1 AND name=?2 AND id IS NOT ?3")?.exists(params![person, name, but])? { return Err(Problem::field("name", "You already have a profile with this name").into()) }
    Ok(())
}

/// My profiles, and the one this device is in
#[utoipa::path(get, path = "/me/profiles", tag = "Me", responses((status = 200, body = Profiles)))]
async fn profiles(State(a): S, who: Who) -> R<Json<Profiles>> {
    blocking(move || {
        let rows = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT {COLUMNS} FROM profiles WHERE person_id=?1 ORDER BY id"))?.query_map([who.id], row)?.collect::<rusqlite::Result<Vec<_>>>()?))?;
        let profiles = rows.into_iter().map(|r| profile(&a, &who, r)).collect::<Result<_>>()?;
        Ok(Json(Profiles { current: who.profile, limits: who.limit.is_none(), profiles }))
    }).await
}
/// Make a profile
///
/// It looks as yours does, and has nothing else of yours unless you ask for a copy.
#[utoipa::path(post, path = "/me/profiles", tag = "Me", request_body = NewProfile, responses((status = 201, body = Profile)))]
async fn make(State(a): S, who: Who, Json(b): Json<NewProfile>) -> R<(StatusCode, Json<Profile>)> {
    may(&who)?;
    let name = named(&b.name)?;
    drawn(b.icon.as_deref())?;
    if b.filter.is_some() { chooses(&who)?; }
    blocking(move || {
        if let Some(f) = &b.filter { works(&a, &who, f)?; }
        let taste = if b.copy { Some(a.db.read(|c| taste(&a, c, &who, b.filter.as_ref(), b.guesses))?) } else { None };
        let r = a.db.write(|c| {
            taken(c, who.id, &name, None)?;
            let r = c.query_row(&format!("INSERT INTO profiles(person_id,name,icon,filter,guesses,editor,edits,settings,created_at) SELECT ?1,?2,?3,?4,?5,?6,?7,settings,?8 FROM profiles WHERE id=?9 RETURNING {COLUMNS}"),
                params![who.id, name, b.icon, b.filter.as_ref().map(Value::to_string), b.guesses, b.editor.as_ref().map(Value::to_string), b.edits, db::now(), who.profile], row)?;
            for (kind, ids) in taste.iter().flatten() { copy(c, who.profile, r.0, kind, ids)?; }
            // Whoever wants lists made from their taste wants them from this copy of it.
            if b.copy { c.execute("INSERT INTO plugin_people(profile_id,plugin,since) SELECT ?2,plugin,?3 FROM plugin_people WHERE profile_id=?1", [who.profile, r.0, db::now()])?; }
            Ok(r)
        })?;
        Ok((StatusCode::CREATED, Json(profile(&a, &who, r)?)))
    }).await
}
/// What someone has an opinion on and can be seen within a limit, by kind.
fn taste(a: &App, c: &Connection, who: &Who, filter: Option<&Value>, guesses: bool) -> Result<Vec<(&'static str, Vec<i64>)>> {
    let limit = filter.map(|f| within(a, &who.viewer, f, guesses)).transpose()?;
    // Not within the limit of the one it is made from, which the new one doesn't have.
    let seen = Viewer { within: limit, ..who.viewer.clone() };
    ["scene", "performer", "studio", "tag"].into_iter().map(|kind| {
        let all: HashSet<i64> = c.prepare_cached("SELECT item FROM ratings WHERE profile_id=?1 AND kind=?2 UNION SELECT item FROM favorites WHERE profile_id=?1 AND kind=?2 UNION SELECT left_id FROM picks WHERE profile_id=?1 AND kind=?2 UNION SELECT right_id FROM picks WHERE profile_id=?1 AND kind=?2")?
            .query_map(params![who.profile, kind], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let ids = if seen.sees_all() { all.into_iter().collect() } else if kind == "scene" { a.index.seen(&seen, all.into_iter().collect()).into_iter().collect() } else { a.index.known(c, &seen, &format!("{kind}s"), &all).into_iter().collect() };
        Ok((kind, ids))
    }).collect()
}
fn copy(c: &Connection, from: i64, to: i64, kind: &str, ids: &[i64]) -> Result<()> {
    let ids = json!(ids).to_string();
    for (table, columns) in [("ratings", "kind,item,rating"), ("favorites", "kind,item"), ("picks_rated", "kind,item,before,rating,at,own")] {
        c.execute(&format!("INSERT INTO {table}(profile_id,{columns}) SELECT ?2,{columns} FROM {table} WHERE profile_id=?1 AND kind=?3 AND item IN (SELECT value FROM json_each(?4))"), params![from, to, kind, ids])?;
    }
    // Without the scene both were shown from, which may be outside the limit.
    c.execute("INSERT INTO picks(profile_id,kind,left_id,right_id,says,at,request,cup) SELECT ?2,kind,left_id,right_id,says,at,request,cup FROM picks WHERE profile_id=?1 AND kind=?3 AND left_id IN (SELECT value FROM json_each(?4)) AND right_id IN (SELECT value FROM json_each(?4)) ORDER BY id", params![from, to, kind, ids])?;
    Ok(())
}
/// Change a profile. Devices that are in it follow with their next request
///
/// What one shows is chosen from a profile without a limit, and that one can't be limited itself.
#[utoipa::path(patch, path = "/me/profiles/{id}", tag = "Me", params(("id" = i64, Path)), request_body = ChangeProfile, responses((status = 200, body = Profile)))]
async fn change(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<ChangeProfile>) -> R<Json<Profile>> {
    may(&who)?;
    let name = b.name.as_deref().map(named).transpose()?;
    drawn(b.icon.as_ref().and_then(Option::as_deref))?;
    if id == who.profile && matches!(b.filter, Some(Some(_))) { return Err(Problem::field("filter", "You are in this profile. Limit another one")) }
    if b.filter.is_some() || b.guesses.is_some() || b.editor.is_some() { chooses(&who)?; }
    blocking(move || {
        if let Some(Some(f)) = &b.filter { works(&a, &who, f)?; }
        let r = a.db.write(|c| {
            if let Some(n) = &name { taken(c, who.id, n, Some(id))?; }
            let r = c.query_row(&format!("UPDATE profiles SET name=coalesce(?3,name),icon=CASE WHEN ?4 THEN ?5 ELSE icon END,filter=CASE WHEN ?6 THEN ?7 ELSE filter END,editor=CASE WHEN ?6 THEN ?8 ELSE editor END,guesses=coalesce(?9,guesses),edits=coalesce(?10,edits) WHERE id=?1 AND person_id=?2 RETURNING {COLUMNS}"),
                params![id, who.id, name, b.icon.is_some(), b.icon.clone().flatten(), b.filter.is_some(), b.filter.clone().flatten().map(|f| f.to_string()), b.editor.as_ref().map(Value::to_string), b.guesses, b.edits], row).optional()?.ok_or_else(Problem::not_found)?;
            // What plugins made for it names what was within the old one.
            if b.filter.is_some() || b.guesses.is_some() {
                c.execute("DELETE FROM plugin_pages WHERE profile_id=?1", [id])?;
                c.execute("UPDATE plugin_people SET lanes=NULL,made_from=NULL,made_at=NULL,tried_at=NULL WHERE profile_id=?1", [id])?;
            }
            Ok(r)
        })?;
        Ok(Json(profile(&a, &who, r)?))
    }).await
}
/// Remove a profile, with its history, ratings and moods
///
/// Devices that are in it open in the first one without a limit then, so the last of those stays.
#[utoipa::path(delete, path = "/me/profiles/{id}", tag = "Me", params(("id" = i64, Path)), responses((status = 204, description = "Removed")))]
async fn remove(State(a): S, who: Who, Path(id): Path<i64>) -> R<StatusCode> {
    may(&who)?;
    if id == who.profile { return Err(Problem::field("id", "You are in this profile. Switch to another one first")) }
    blocking(move || {
        a.db.write(|c| {
            if c.execute("DELETE FROM profiles WHERE id=?1 AND person_id=?2", [id, who.id])? == 0 { return Err(Problem::not_found().into()) }
            if !c.prepare_cached("SELECT 1 FROM profiles WHERE person_id=?1 AND filter IS NULL")?.exists([who.id])? { return Err(Problem::field("id", "This one has to stay, as it is the only one that shows everything").into()) }
            Ok(())
        })?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}
/// Put this device in another profile. It stays there, in no mood
///
/// It belongs to the sign-in, so other devices stay as they are. While sign-in is off it is a cookie. A key belongs to no device.
#[utoipa::path(put, path = "/me/profile", tag = "Me", request_body = Switch, responses((status = 204, description = "From the next request on")))]
async fn switch(State(a): S, who: Who, h: HeaderMap, Json(b): Json<Switch>) -> R<Response> {
    if who.session.is_none() && h.contains_key(header::AUTHORIZATION) { return Err(Problem::field("id", "A profile belongs to a device, and a key to none")) }
    blocking(move || {
        a.db.write(|c| {
            if !c.prepare_cached("SELECT 1 FROM profiles WHERE id=?1 AND person_id=?2")?.exists([b.id, who.id])? { return Err(Problem::not_found().into()) }
            if let Some(s) = &who.session { c.execute("UPDATE sessions SET profile_id=?2,mood_id=NULL,mood_until=NULL WHERE hash=?1", params![s, b.id])?; }
            Ok(())
        })?;
        if who.session.is_some() { return Ok(StatusCode::NO_CONTENT.into_response()) }
        let secure = auth::secure(&h);
        Ok((StatusCode::NO_CONTENT, AppendHeaders([(header::SET_COOKIE, auth::profile_cookie(b.id, secure)), (header::SET_COOKIE, auth::mood_cookie(None, secure))])).into_response())
    }).await
}
