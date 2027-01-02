//! Every endpoint, with the description clients and the explorer are made from.
use crate::auth::{self, Who};
use crate::problem::{Json, Path, Problem, ProblemBody, Query, R};
use crate::{App, db, pictures, play, scenes, scenes::*, services};
use anyhow::Result;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use std::time::{Duration, Instant};
use tower::ServiceExt;
use tower_http::services::ServeFile;
use utoipa::{IntoParams, OpenApi, ToSchema, openapi};
use utoipa_axum::{router::OpenApiRouter, routes};

pub type S = State<Arc<App>>;
pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> R<T> { Ok(crate::timing::blocking(f).await.map_err(anyhow::Error::from)??) }
pub fn found<T>(v: Option<T>) -> Result<T> { v.ok_or_else(|| Problem::not_found().into()) }

#[derive(OpenApi)]
#[openapi(
    info(title = "Alcova", description = "Everything Alcova's own pages do goes through this API, so scripts and other apps can do the same.\n\n\
        **Trying it here** uses your own sign-in, on your own library. Requests that change something really change it.\n\n\
        **From a script**, make a key under *Me* (`POST /me/keys`) and send it as `Authorization: Bearer alc_…`. A key with the scope `read` can't change anything."),
    tags(
        (name = "Start", description = "Is the server ready, and signing in"),
        (name = "Frames", description = "Frames of videos that a plugin turned into vectors: which there are, what they look like and which are alike"),
        (name = "Me", description = "The person asking: account, devices, keys, ratings, favourites and what was watched. No request can name someone else"),
        (name = "Scenes", description = "Finding scenes, and everything about one"),
        (name = "Collections", description = "Scenes that belong together, such as a series, in an order of their own"),
        (name = "Search", description = "Finding performers, tags and studios by name"),
        (name = "Playing", description = "Video and pictures"),
        (name = "New scenes", description = "What a scan found, looking it up at services such as StashDB, and filling in the details"),
        (name = "Server", description = "For administrators")),
    components(schemas(Kind)),
)]
struct Description;

pub fn routes() -> (axum::Router<Arc<App>>, openapi::OpenApi) {
    let json = OpenApiRouter::with_openapi(Description::openapi())
        .routes(routes!(status)).routes(routes!(set_up)).routes(routes!(sign_in, sessions)).routes(routes!(sign_out)).merge(crate::pairing::routes())
        .routes(routes!(me, change_me)).routes(routes!(keys, make_key)).routes(routes!(remove_key))
        .routes(routes!(rate, unrate)).routes(routes!(favorite, unfavorite)).routes(routes!(watched)).routes(routes!(unfinished)).routes(routes!(history))
        .routes(routes!(filters, save_filter)).routes(routes!(remove_filter)).merge(crate::moods::routes()).merge(crate::profiles::routes()).merge(crate::captions::routes())
        .routes(routes!(find_scenes)).routes(routes!(count_scenes)).routes(routes!(places_of_scenes)).routes(routes!(count_folders)).routes(routes!(filter_lists)).routes(routes!(scene)).routes(routes!(fields))
        .routes(routes!(search)).routes(routes!(names))
        .routes(routes!(playback)).routes(routes!(require_sign_in)).merge(crate::admin::routes()).merge(crate::speed::routes()).merge(crate::sparks::routes()).merge(crate::guide::routes()).merge(crate::stash_live::routes()).merge(crate::stash_find::routes()).merge(crate::plugins::routes()).merge(crate::better::routes()).merge(crate::plugin_api::routes()).merge(crate::sources::routes()).merge(crate::trial::routes()).merge(crate::found::routes()).merge(crate::visual_api::routes()).merge(crate::visual_many::routes()).merge(crate::results::routes()).merge(crate::unsure::routes()).merge(crate::tracks::routes()).merge(crate::for_you::routes()).merge(crate::pages::routes()).merge(crate::picks::routes()).merge(crate::pairs::routes()).merge(crate::ladder::routes()).merge(crate::screens::routes()).merge(crate::themes::routes()).merge(crate::remote::routes()).merge(crate::news::routes()).merge(crate::icons::routes()).merge(crate::edit::routes()).merge(crate::people_find::routes()).merge(crate::moments::routes()).merge(crate::config::routes()).merge(crate::folders::routes()).merge(crate::tags::routes()).merge(crate::duplicates::routes()).merge(crate::trash::routes()).merge(crate::unreadable::routes()).merge(crate::merge::routes()).merge(crate::studios::routes()).merge(crate::collections::routes()).merge(crate::log::routes()).merge(crate::timing::routes()).merge(crate::runs::routes()).merge(crate::custom::routes()).merge(crate::doubles::routes()).merge(crate::performers::routes()).merge(crate::examples::routes())
        // Harder takes twice as long for a long list, and makes it a tenth smaller at best.
        .layer(tower_http::compression::CompressionLayer::new().quality(tower_http::CompressionLevel::Precise(3)));
    let media = OpenApiRouter::new().routes(routes!(media)).routes(routes!(picture)).routes(routes!(preview)).routes(routes!(sprites)).merge(crate::moments::media()).merge(crate::sparks::media()).merge(crate::frames::routes()).merge(crate::visual_api::media()).merge(crate::plugins::media()).merge(crate::better::media()).merge(crate::admin::events_route());
    let (router, mut api) = OpenApiRouter::new().nest("/api/v1", json.merge(media)).split_for_parts();
    finish(&mut api);
    (router, api)
}
/// What is the same everywhere: how to sign in, and how errors look.
fn finish(api: &mut openapi::OpenApi) {
    use openapi::security::*;
    let own = Description::openapi();
    (api.info, api.tags) = (own.info, own.tags);
    api.info.version = env!("CARGO_PKG_VERSION").into();
    let parts = api.components.get_or_insert_default();
    parts.add_security_scheme("key", SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).description(Some("An API key, or the token of an app that signed in")).build()));
    parts.add_security_scheme("worker", SecurityScheme::ApiKey(ApiKey::Header(ApiKeyValue::with_description("Authorization", "A worker's key, as `Worker <key>`: only for the work of the plugin it was made for"))));
    parts.add_security_scheme("session", SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::with_description(auth::COOKIE, "Signing in gives your browser this by itself: leave it empty here"))));
    api.security = Some(vec![SecurityRequirement::new::<_, [String; 0], String>("session", []), SecurityRequirement::new::<_, [String; 0], String>("key", [])]);
    let mut text = serde_json::to_value(&*api).unwrap();
    for item in text["paths"].as_object_mut().unwrap().values_mut() {
        for op in item.as_object_mut().unwrap().values_mut().filter(|o| o.get("responses").is_some()) {
            op["responses"]["default"] = json!({"description": "It didn't work. `code` says why", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ProblemBody"}}}});
        }
    }
    let schemas = text["components"]["schemas"].as_object_mut().unwrap();
    for (name, s) in [("ProblemBody", serde_json::to_value(<ProblemBody as utoipa::PartialSchema>::schema())), ("ProblemInfo", serde_json::to_value(<crate::problem::ProblemInfo as utoipa::PartialSchema>::schema()))] { schemas.insert(name.into(), s.unwrap()); }
    *api = serde_json::from_value(text).unwrap();
}

// Start ----------------------------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
struct Status {
    version: &'static str,
    /// Nobody has set up this server yet: that comes first
    needs_setup: bool,
    /// False if this server is used by one person who doesn't sign in
    sign_in: bool,
    signed_in: bool,
}
/// Is the server ready, and do I have to sign in?
#[utoipa::path(get, path = "/status", tag = "Start", security(()), responses((status = 200, body = Status)))]
async fn status(State(a): S, who: Option<Maybe>) -> Json<Status> {
    Json(Status { version: env!("CARGO_PKG_VERSION"), needs_setup: a.setup.lock().unwrap().is_some(), sign_in: a.sign_in.load(Relaxed), signed_in: who.is_some() })
}
/// The person asking on pages that are open to strangers too.
struct Maybe;
impl<X: Send + Sync> axum::extract::OptionalFromRequestParts<X> for Maybe {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(p: &mut axum::http::request::Parts, _: &X) -> Result<Option<Self>, Self::Rejection> { Ok(p.extensions.get::<Who>().map(|_| Self)) }
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct SetUp {
    /// From the link the server printed when it started
    code: String,
    #[schema(example = "Alex")] name: String,
    /// Leave it out to use this server without signing in. Anyone who can reach it can then use it
    password: Option<String>,
    /// Then go through the guided setup: `GET /me` says at which step it is, and no previews are made until those are chosen
    #[serde(default)] guided: bool,
}
/// Set up a new server: your name, and a password or none
#[utoipa::path(post, path = "/setup", tag = "Start", security(()), request_body = SetUp, responses((status = 204, description = "Done. With a password you are now signed in")))]
async fn set_up(State(a): S, from: auth::From, h: HeaderMap, Json(b): Json<SetUp>) -> R<Response> {
    a.guesses.check(from.0, "setup code")?;
    let right = a.setup.lock().unwrap().as_ref().is_some_and(|c| auth::same(c.as_bytes(), b.code.as_bytes()));
    if !right { a.guesses.wrong(from.0, "setup code"); return Err(Problem::field("code", "This link no longer works. Start the server again for a new one")); }
    let name = named(&b.name)?;
    if let Some(p) = &b.password { strong(p)?; }
    blocking(move || {
        let hash = b.password.as_deref().map(auth::password_hash).transpose()?;
        // Only one of two at the same time gets to do it.
        let mut code = a.setup.lock().unwrap();
        if code.is_none() { return Err(Problem::not_found().into()); }
        let cookie = a.db.write(|c| {
            let one: Option<i64> = c.query_row("SELECT id FROM people WHERE role='admin' ORDER BY id LIMIT 1", [], |r| r.get(0)).optional()?;
            let one = match one { Some(i) => i, None => { c.execute("INSERT INTO people(name,role,can_edit,created_at) VALUES(?1,'admin',1,?2)", params![name, db::now()])?; c.last_insert_rowid() } };
            renamed(c, one, &name)?;
            c.execute("UPDATE people SET name=?2,password=?3 WHERE id=?1", params![one, name, hash])?;
            c.execute("DELETE FROM sessions WHERE person_id=?1", [one])?;
            if b.guided { crate::guide::begin(c)?; }
            crate::guide::tell(&a.work, c)?;
            db::set_setting(c, "sign_in", &hash.is_some())?;
            hash.is_some().then(|| auth::start_session(c, one, &auth::device(&h), auth::secure(&h))).transpose()
        })?;
        a.sign_in.store(cookie.is_some(), Relaxed);
        *code = None;
        Ok(with_cookie(cookie))
    }).await
}
fn with_cookie(c: Option<String>) -> Response {
    let mut r = StatusCode::NO_CONTENT.into_response();
    if let Some(c) = c.and_then(|c| HeaderValue::from_str(&c).ok()) { r.headers_mut().insert(header::SET_COOKIE, c); }
    r
}
pub fn named(n: &str) -> R<String> { let n = n.trim(); if n.is_empty() || n.chars().count() > 60 { Err(Problem::field("name", "A name has 1 to 60 characters")) } else { Ok(n.into()) } }
fn strong(p: &str) -> R<()> { if p.chars().count() < 8 || p.len() > 1000 { Err(Problem::field("password", "A password has at least 8 characters")) } else { Ok(()) } }

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct SignIn { #[schema(example = "Alex")] name: String, password: String }
/// Sign in
#[utoipa::path(post, path = "/sessions", tag = "Start", security(()), request_body = SignIn, responses((status = 204, description = "Signed in. The session is a cookie")))]
async fn sign_in(State(a): S, from: auth::From, h: HeaderMap, Json(b): Json<SignIn>) -> R<Response> {
    with_password(a, from.0, b.name, b.password, move |c, id| Ok(with_cookie(Some(auth::start_session(c, id, &auth::device(&h), auth::secure(&h))?)))).await
}
/// Does this for whoever has this name and password, and slows down guessing.
pub async fn with_password<T: Send + 'static>(a: Arc<App>, from: std::net::IpAddr, name: String, password: String, then: impl FnOnce(&rusqlite::Connection, i64) -> Result<T> + Send + 'static) -> R<T> {
    a.guesses.check(from, &name)?;
    let _turn = crate::timing::turn(a.passwords.acquire()).await.map_err(anyhow::Error::from)?;
    let app = a.clone();
    blocking(move || {
        let found: Option<(i64, Option<String>)> = app.db.read(|c| Ok(c.query_row("SELECT id,password FROM people WHERE name=?1", [name.trim()], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))?;
        let (id, stored) = found.map_or((0, None), |f| (f.0, f.1));
        if !auth::password_fits(&password, stored.as_deref()) {
            app.guesses.wrong(from, &name);
            return Err(Problem { field: Some("password"), ..Problem::new(StatusCode::UNAUTHORIZED, "wrong_password", "The name or the password is wrong") }.into());
        }
        app.guesses.right(from, &name);
        app.db.write(|c| then(c, id))
    }).await
}

#[derive(Serialize, ToSchema)]
struct Session { id: String, #[schema(example = "Firefox on Android")] device: String, signed_in_at: i64, used_at: i64, /** The one asking */ current: bool }
fn short(hash: &[u8]) -> String { hash.iter().take(8).map(|b| format!("{b:02x}")).collect() }
/// Where am I signed in?
#[utoipa::path(get, path = "/sessions", tag = "Me", responses((status = 200, body = Vec<Session>)))]
async fn sessions(State(a): S, who: Who) -> R<Json<Vec<Session>>> {
    blocking(move || a.db.read(|c| Ok(c.prepare_cached("SELECT hash,device,created_at,used_at FROM sessions WHERE person_id=?1 AND expires_at>?2 AND (?3 OR hash IS ?4) ORDER BY used_at DESC")?
        .query_map(params![who.id, db::now(), who.main, who.session], |r| { let h: Vec<u8> = r.get(0)?; Ok(Session { id: short(&h), device: r.get(1)?, signed_in_at: r.get(2)?, used_at: r.get(3)?, current: who.session.as_ref() == Some(&h) }) })?.collect::<rusqlite::Result<_>>()?))).await.map(Json)
}
/// Sign out here or on another device
#[utoipa::path(delete, path = "/sessions/{id}", tag = "Me", params(("id" = String, Path, description = "From the list, or `current`")), responses((status = 204, description = "Signed out")))]
async fn sign_out(State(a): S, who: Who, Path(id): Path<String>) -> R<StatusCode> {
    blocking(move || {
        let list: Vec<Vec<u8>> = a.db.read(|c| Ok(c.prepare_cached("SELECT hash FROM sessions WHERE person_id=?1")?.query_map([who.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
        if id != "current" { who.must_be_main()?; }
        let h = found(list.into_iter().find(|h| if id == "current" { who.session.as_ref() == Some(h) } else { short(h) == id }))?;
        a.db.write(|c| Ok(c.execute("DELETE FROM sessions WHERE hash=?1", [&h])?))?;
        a.tickets.lock().unwrap().retain(|_, t| t.session.as_ref() != Some(&h));
        Ok(StatusCode::NO_CONTENT)
    }).await
}

/// The profile a person began with has their name, and keeps having it until it gets its own.
fn renamed(c: &rusqlite::Connection, person: i64, name: &str) -> rusqlite::Result<()> {
    c.execute("UPDATE OR IGNORE profiles SET name=?2 WHERE person_id=?1 AND name=(SELECT name FROM people WHERE id=?1)", rusqlite::params![person, name]).map(|_| ())
}

// Me -------------------------------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
struct Me { id: i64, name: String, administrator: bool, can_edit: bool, scope: auth::Scope, has_password: bool, /** The profile this device is in */ profile: i64, /** Whether the account and its profiles can be looked after here */ manages: bool, /** Whatever clients keep for this profile */ #[schema(value_type = Object)] settings: Value, /** Plugins that are on and make what people see, such as moving portraits */ made_by: Vec<crate::plugins::Maker>, /** Pages plugins made for you */ pages: Vec<crate::pages::MyPage>, /** Interactive pages of plugins */ screens: Vec<crate::screens::MyScreen>, /** All plugins that are on */ plugins: Vec<crate::plugins::MyPlugin>, /** Say how long pages took to show, with `POST /server/timings/pages` */ timings: bool, /** Where the guided setup of this server is, for administrators. Null once it is done */ setup: Option<crate::guide::SetupStep> }
/// Who am I, and what may I do?
#[utoipa::path(get, path = "/me", tag = "Me", responses((status = 200, body = Me)))]
async fn me(State(a): S, who: Who) -> R<Json<Me>> {
    blocking(move || {
        let (made_by, screens, plugins) = crate::plugins::makers(&a)?;
        let pages = a.db.read(|c| crate::pages::mine(c, &who.viewer))?;
        let setup = if who.admin { a.db.read(crate::guide::now)? } else { None };
        a.db.read(|c| Ok(c.query_row("SELECT p.name,p.password IS NOT NULL,o.settings FROM profiles o JOIN people p ON p.id=o.person_id WHERE o.id=?1", [who.profile], |r| Ok(Me { id: who.id, profile: who.profile, manages: who.main, name: r.get(0)?, administrator: who.admin, can_edit: who.can_edit, scope: who.scope, has_password: r.get(1)?, settings: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(), made_by, pages, screens, plugins, timings: a.timings.on(), setup }))?))
    }).await.map(Json)
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct ChangeMe {
    #[schema(example = "Alex")] name: Option<String>,
    password: Option<String>,
    /// Needed to change a password
    old_password: Option<String>,
    /// Only what changes; null removes a setting
    #[schema(value_type = Option<Object>, example = json!({"sort": "date"}))] settings: Option<serde_json::Map<String, Value>>,
}
/// Change my name, password or settings. A new password signs out my other devices
#[utoipa::path(patch, path = "/me", tag = "Me", request_body = ChangeMe, responses((status = 204, description = "Changed")))]
async fn change_me(State(a): S, who: Who, Json(b): Json<ChangeMe>) -> R<StatusCode> {
    let name = b.name.as_deref().map(named).transpose()?;
    if b.name.is_some() || b.password.is_some() { who.must_be_main()?; }
    if let Some(p) = &b.password { strong(p)?; }
    // A key is for a script; it shouldn't be able to take over the account.
    if b.password.is_some() && who.session.is_none() && a.sign_in.load(Relaxed) { return Err(Problem::forbidden("Sign in to change the password")); }
    let _turn = crate::timing::turn(a.passwords.acquire()).await.map_err(anyhow::Error::from)?;
    let app = a.clone();
    blocking(move || {
        let stored: Option<String> = app.db.read(|c| Ok(c.query_row("SELECT password FROM people WHERE id=?1", [who.id], |r| r.get(0))?))?;
        if b.password.is_some() && stored.is_some() && !auth::password_fits(b.old_password.as_deref().unwrap_or(""), stored.as_deref()) { return Err(Problem::field("old_password", "The old password is wrong").into()); }
        let hash = b.password.as_deref().map(auth::password_hash).transpose()?;
        app.db.write(|c| {
            if let Some(n) = &name {
                let taken: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM people WHERE name=?1 AND id<>?2)", params![n, who.id], |r| r.get(0))?;
                if taken { return Err(Problem::field("name", "Someone else has this name").into()); }
                renamed(c, who.id, &n)?;
                c.execute("UPDATE people SET name=?2 WHERE id=?1", params![who.id, n])?;
            }
            if let Some(h) = &hash {
                c.execute("UPDATE people SET password=?2 WHERE id=?1", params![who.id, h])?;
                c.execute("DELETE FROM sessions WHERE person_id=?1 AND hash IS NOT ?2", params![who.id, who.session])?;
            }
            if let Some(s) = &b.settings {
                c.execute("UPDATE profiles SET settings=json_patch(settings,?2) WHERE id=?1", params![who.profile, serde_json::to_string(s)?])?;
                let size: i64 = c.query_row("SELECT length(settings) FROM profiles WHERE id=?1", [who.profile], |r| r.get(0))?;
                anyhow::ensure!(size < 100_000, "these are too many settings");
            }
            Ok(())
        })?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}

#[derive(Serialize, ToSchema)]
struct Key { id: i64, #[schema(example = "Backup script")] name: String, scope: auth::Scope, created_at: i64, used_at: Option<i64>, expires_at: Option<i64> }
#[derive(Serialize, ToSchema)]
struct NewKey { id: i64, /** Shown only this once */ #[schema(example = "alc_…")] key: String }
/// My API keys
#[utoipa::path(get, path = "/me/keys", tag = "Me", responses((status = 200, body = Vec<Key>)))]
async fn keys(State(a): S, who: Who) -> R<Json<Vec<Key>>> {
    who.must_be_main()?;
    blocking(move || a.db.read(|c| Ok(c.prepare_cached("SELECT id,name,scope,created_at,used_at,expires_at FROM api_keys WHERE person_id=?1 ORDER BY id")?
        .query_map([who.id], |r| Ok(Key { id: r.get(0)?, name: r.get(1)?, scope: match r.get::<_, String>(2)?.as_str() { "admin" => auth::Scope::Admin, "edit" => auth::Scope::Edit, _ => auth::Scope::Read }, created_at: r.get(3)?, used_at: r.get(4)?, expires_at: r.get(5)? }))?.collect::<rusqlite::Result<_>>()?))).await.map(Json)
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"name": "Backup script", "scope": "read", "days": 365}))]
struct MakeKey { name: String, /** `read` changes nothing, `edit` changes the library, `admin` can do everything you can */ scope: auth::Scope, /** How long it works; leave it out for no end */ days: Option<u32> }
/// Make an API key for a script
#[utoipa::path(post, path = "/me/keys", tag = "Me", request_body = MakeKey, responses((status = 201, body = NewKey)))]
async fn make_key(State(a): S, who: Who, Json(b): Json<MakeKey>) -> R<(StatusCode, Json<NewKey>)> {
    let name = named(&b.name)?;
    // A key is in no profile, so it would get around the limit of this one.
    who.must_be_main()?;
    // Otherwise a limited key could make itself a better one.
    if b.scope > who.scope { return Err(Problem::forbidden("A key can't make one that may do more than itself")); }
    let key = format!("alc_{}", auth::secret());
    let scope = serde_json::to_value(b.scope).map_err(anyhow::Error::from)?;
    let hash = auth::hash(&key);
    let id = blocking(move || a.db.write(|c| {
        let now = db::now();
        c.execute("INSERT INTO api_keys(person_id,name,hash,scope,created_at,expires_at) VALUES(?1,?2,?3,?4,?5,?6)", params![who.id, name, hash, scope.as_str(), now, b.days.map(|d| now + d as i64 * 86400)])?;
        Ok(c.last_insert_rowid())
    })).await?;
    Ok((StatusCode::CREATED, Json(NewKey { id, key })))
}
/// Remove a key. Whatever uses it stops working
#[utoipa::path(delete, path = "/me/keys/{id}", tag = "Me", params(("id" = i64, Path)), responses((status = 204, description = "Removed")))]
async fn remove_key(State(a): S, who: Who, Path(id): Path<i64>) -> R<StatusCode> { who.must_be_main()?; gone(a, "DELETE FROM api_keys WHERE id=?1 AND person_id=?2", id, who.id).await }
async fn gone(a: Arc<App>, sql: &'static str, id: i64, person: i64) -> R<StatusCode> {
    blocking(move || { let n = a.db.write(|c| Ok(c.execute(sql, [id, person])?))?; found((n > 0).then_some(StatusCode::NO_CONTENT)) }).await
}

#[derive(Deserialize, ToSchema, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Kind { Scene, Performer, Studio, Tag }
impl Kind {
    fn word(self) -> &'static str { match self { Kind::Scene => "scene", Kind::Performer => "performer", Kind::Studio => "studio", Kind::Tag => "tag" } }
    fn seen(self, a: &App, who: &Who, id: i64) -> Result<()> {
        let kind = match self { Kind::Scene => return found(a.index.can_see(&who.viewer, id).then_some(())), Kind::Performer => "performers", Kind::Studio => "studio", Kind::Tag => "tags" };
        found(a.db.read(|c| Ok(a.index.name(c, &who.viewer, kind, id)))?.map(|_| ()))
    }
}
/// Changes something of one's own about something one can see.
async fn own(a: Arc<App>, who: Who, kind: Kind, id: i64, sql: &'static str, value: Option<i64>) -> R<StatusCode> { own_and(a, who, kind, id, sql, value, |_, _| Ok(())).await }
async fn own_and(a: Arc<App>, who: Who, kind: Kind, id: i64, sql: &'static str, value: Option<i64>, then: fn(&rusqlite::Connection, (i64, &str, i64, Option<i64>)) -> Result<()>) -> R<StatusCode> {
    blocking(move || {
        kind.seen(&a, &who, id)?;
        a.db.write(|c| { let mut q = c.prepare_cached(sql)?; match value { Some(v) => q.execute(params![who.profile, kind.word(), id, v])?, None => q.execute(params![who.profile, kind.word(), id])? }; then(c, (who.profile, kind.word(), id, value)) })?;
        // Scenes can be filtered by who in them is a favourite.
        match kind { Kind::Scene => a.changed_mine(who.profile, id)?, Kind::Performer => a.mine_moved(who.profile), _ => {} }
        Ok(StatusCode::NO_CONTENT)
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"rating": 80}))]
struct Rating { /** 1 to 100; a star is 20 */ #[schema(minimum = 1, maximum = 100)] rating: i64 }
/// Rate something
#[utoipa::path(put, path = "/me/ratings/{kind}/{id}", tag = "Me", params(("kind" = Kind, Path), ("id" = i64, Path)), request_body = Rating, responses((status = 204, description = "Rated")))]
async fn rate(State(a): S, who: Who, Path((kind, id)): Path<(Kind, i64)>, Json(b): Json<Rating>) -> R<StatusCode> {
    if !(1..=100).contains(&b.rating) { return Err(Problem::field("rating", "A rating is 1 to 100")); }
    own_and(a, who, kind, id, "INSERT INTO ratings VALUES(?1,?2,?3,?4) ON CONFLICT DO UPDATE SET rating=excluded.rating", Some(b.rating), crate::ladder::by_hand).await
}
/// Take my rating away
#[utoipa::path(delete, path = "/me/ratings/{kind}/{id}", tag = "Me", params(("kind" = Kind, Path), ("id" = i64, Path)), responses((status = 204, description = "No longer rated")))]
async fn unrate(State(a): S, who: Who, Path((kind, id)): Path<(Kind, i64)>) -> R<StatusCode> { own_and(a, who, kind, id, "DELETE FROM ratings WHERE profile_id=?1 AND kind=?2 AND item=?3", None, crate::ladder::by_hand).await }
/// Make something a favourite
#[utoipa::path(put, path = "/me/favorites/{kind}/{id}", tag = "Me", params(("kind" = Kind, Path), ("id" = i64, Path)), responses((status = 204, description = "A favourite now")))]
async fn favorite(State(a): S, who: Who, Path((kind, id)): Path<(Kind, i64)>) -> R<StatusCode> { own(a, who, kind, id, "INSERT INTO favorites VALUES(?1,?2,?3) ON CONFLICT DO NOTHING", None).await }
/// No longer a favourite
#[utoipa::path(delete, path = "/me/favorites/{kind}/{id}", tag = "Me", params(("kind" = Kind, Path), ("id" = i64, Path)), responses((status = 204, description = "No longer a favourite")))]
async fn unfavorite(State(a): S, who: Who, Path((kind, id)): Path<(Kind, i64)>) -> R<StatusCode> { own(a, who, kind, id, "DELETE FROM favorites WHERE profile_id=?1 AND kind=?2 AND item=?3", None).await }

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"scene": 1, "position": 95.5, "watched": 10}))]
struct Watched { scene: i64, /** Where it is, in seconds */ position: f64, /** Seconds watched since the last report */ #[serde(default)] watched: f64, /** True with the first report after opening it */ #[serde(default)] started: bool }
#[derive(Serialize, ToSchema)]
struct Counted { /** Whether this counts as a play by now: after a minute, or a tenth of a short one */ counted: bool }
/// Report what I am watching, about every 10 seconds, when pausing and when leaving
#[utoipa::path(post, path = "/me/plays", tag = "Me", request_body = Watched, responses((status = 200, body = Counted)))]
async fn watched(State(a): S, who: Who, Json(b): Json<Watched>) -> R<Json<Counted>> {
    if !b.position.is_finite() || !b.watched.is_finite() || b.position < 0.0 || b.watched < 0.0 { return Err(Problem::field("position", "Times are seconds from 0")); }
    blocking(move || {
        Kind::Scene.seen(&a, &who, b.scene)?;
        let length: f64 = a.db.read(|c| Ok(c.prepare_cached("SELECT f.duration FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id=?1")?.query_row([b.scene], |r| r.get::<_, Option<f64>>(0)).optional()?.flatten()))?.unwrap_or(0.0);
        let watched = b.watched.min(120.0);
        let mut plays = a.plays.lock().unwrap();
        plays.retain(|_, p| p.at.elapsed() < Duration::from_secs(6 * 3600));
        let p = plays.entry((who.profile, b.scene)).or_insert(crate::Play { watched: 0.0, counted: false, at: Instant::now() });
        if b.started { (p.watched, p.counted) = (0.0, false); }
        (p.watched, p.at) = (p.watched + watched, Instant::now());
        let counts = !p.counted && p.watched >= if length > 0.0 { (length / 10.0).min(60.0) } else { 60.0 };
        // Someone who saw the end starts from the beginning next time.
        let resume = if length > 0.0 && (b.position > length * 0.95 || b.position < 10.0) { 0.0 } else { b.position };
        a.db.write(|c| {
            c.prepare_cached("INSERT INTO progress VALUES(?1,?2,?3,?4,?5) ON CONFLICT DO UPDATE SET resume_at=excluded.resume_at,watched=watched+excluded.watched,updated_at=excluded.updated_at")?.execute(params![who.profile, b.scene, resume, watched, db::now()])?;
            if counts { c.prepare_cached("INSERT INTO history(profile_id,scene_id,what,at) VALUES(?1,?2,'play',?3)")?.execute([who.profile, b.scene, db::now()])?; }
            Ok(())
        })?;
        p.counted |= counts;
        let counted = p.counted;
        drop(plays);
        a.changed_mine(who.profile, b.scene)?;
        Ok(Json(Counted { counted }))
    }).await
}
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Some20 { /** At most 100 */ #[serde(default = "twenty")] #[param(default = 20)] limit: usize }
fn twenty() -> usize { 20 }
/// What I can go on watching, latest first
#[utoipa::path(get, path = "/me/continue", tag = "Me", params(Some20), responses((status = 200, body = Vec<Card>)))]
async fn unfinished(State(a): S, who: Who, Query(p): Query<Some20>) -> R<Json<Vec<Card>>> {
    blocking(move || a.db.read(|c| {
        let ids: Vec<i64> = c.prepare_cached("SELECT scene_id FROM progress WHERE profile_id=?1 AND resume_at>0 ORDER BY updated_at DESC")?.query_map([who.profile], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let ids: Vec<i64> = ids.into_iter().filter(|i| a.index.can_see(&who.viewer, *i)).take(p.limit.min(100)).collect();
        cards(&a, c, &who, &ids)
    })).await.map(Json)
}
#[derive(Serialize, ToSchema)]
struct Seen { at: i64, scene: Card }
/// What I watched, latest first
#[utoipa::path(get, path = "/me/history", tag = "Me", params(Some20), responses((status = 200, body = Vec<Seen>)))]
async fn history(State(a): S, who: Who, Query(p): Query<Some20>) -> R<Json<Vec<Seen>>> {
    blocking(move || a.db.read(|c| {
        let all: Vec<(i64, i64)> = c.prepare_cached("SELECT scene_id,at FROM history WHERE profile_id=?1 AND what='play' ORDER BY at DESC,id DESC")?.query_map([who.profile], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let all: Vec<(i64, i64)> = all.into_iter().filter(|x| a.index.can_see(&who.viewer, x.0)).take(p.limit.min(100)).collect();
        let mut ids: Vec<i64> = all.iter().map(|x| x.0).collect();
        ids.sort(); ids.dedup();
        let cards = cards(&a, c, &who, &ids)?;
        Ok(all.into_iter().filter_map(|(id, at)| Some(Seen { at, scene: cards.iter().find(|c| c.id == id)?.clone() })).collect())
    })).await.map(Json)
}

#[derive(Serialize, ToSchema)]
struct SavedFilter { id: i64, #[schema(example = "scenes")] page: String, name: String, /** What `/{page}/query` takes */ #[schema(value_type = Object)] query: Value,
    /** Optional editable choices for the client that saved it */ #[schema(value_type = Option<Object>)] editor: Option<Value>,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"page": "scenes", "name": "Not watched yet", "query": {"filter": {"field": "my.plays", "op": "eq", "value": 0}, "sort": "date", "desc": true}}))]
struct SaveFilter {
    /** Update this filter on this page, even if its name changes */ id: Option<i64>,
    /** Refuse to replace another filter with the same name */ #[serde(default)] create_only: bool,
    page: String, name: String,
    /** Omit with an id to change only the name */ #[schema(value_type = Option<Object>)] query: Option<Value>,
    /** Optional editable choices for the client that saved it */ #[schema(value_type = Option<Object>)] editor: Option<Value>,
}
fn saved_filter(r: &rusqlite::Row<'_>) -> rusqlite::Result<SavedFilter> {
    Ok(SavedFilter { id: r.get(0)?, page: r.get(1)?, name: r.get(2)?, query: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(), editor: r.get::<_, Option<String>>(4)?.and_then(|s| serde_json::from_str(&s).ok()) })
}
/// My saved filters
#[utoipa::path(get, path = "/me/filters", tag = "Me", responses((status = 200, body = Vec<SavedFilter>)))]
async fn filters(State(a): S, who: Who) -> R<Json<Vec<SavedFilter>>> {
    blocking(move || a.db.read(|c| Ok(c.prepare_cached("SELECT id,page,name,query,editor FROM saved_filters WHERE profile_id=?1 ORDER BY page,name COLLATE NOCASE")?
        .query_map([who.profile], saved_filter)?.collect::<rusqlite::Result<_>>()?))).await.map(Json)
}
/// Save a filter. One with the same name on the same page is replaced
#[utoipa::path(post, path = "/me/filters", tag = "Me", request_body = SaveFilter, responses((status = 201, body = SavedFilter)))]
async fn save_filter(State(a): S, who: Who, Json(b): Json<SaveFilter>) -> R<(StatusCode, Json<SavedFilter>)> {
    let name = named(&b.name)?;
    if !["scenes", "performers", "studios", "tags", "markers"].contains(&b.page.as_str()) { return Err(Problem::field("page", "There is no such page")); }
    blocking(move || {
        if let Some(query) = &b.query {
            if !query.is_object() || b.editor.as_ref().is_some_and(|v| !v.is_object()) { return Err(Problem::field("query", "Expected an object").into()); }
            if b.page == "scenes" || b.page == "markers" {
                let q: SceneQuery = serde_json::from_value(query.clone()).map_err(|e| Problem::field("query", e.to_string()))?;
                let ids = if b.page == "markers" { crate::moments::ids } else { scenes::ids };
                a.db.read(|c| ids(&a, c, &who, &q))?;
            } else if b.page == "performers" {
                let q: crate::performers::PeopleQuery = serde_json::from_value(query.clone()).map_err(|e| Problem::field("query", e.to_string()))?;
                if let Some(f) = &q.in_scenes { a.db.read(|c| a.index.in_scenes(c, &who.viewer, f))?; }
            }
        } else if b.id.is_none() || b.editor.is_some() {
            return Err(Problem::field("query", "A filter needs a query").into());
        }
        let saved = a.db.write(|c| {
            let query = b.query.as_ref().map(Value::to_string);
            let editor = b.editor.as_ref().map(Value::to_string);
            if b.id.is_some() || b.create_only {
                let taken = c.prepare_cached("SELECT 1 FROM saved_filters WHERE profile_id=?1 AND page=?2 AND name=?3 COLLATE NOCASE AND id IS NOT ?4")?
                    .exists(params![who.profile, b.page, name, b.id])?;
                if taken { return Err(Problem::field("name", "You already have a filter with this name").into()); }
            }
            if let Some(id) = b.id {
                return Ok(c.query_row("UPDATE saved_filters SET name=?4,query=coalesce(?5,query),editor=CASE WHEN ?5 IS NULL THEN editor ELSE ?6 END
                    WHERE profile_id=?1 AND page=?2 AND id=?3 RETURNING id,page,name,query,editor",
                    params![who.profile, b.page, id, name, query, editor], saved_filter).optional()?.ok_or_else(Problem::not_found)?);
            }
            Ok(c.query_row("INSERT INTO saved_filters(profile_id,page,name,query,editor) VALUES(?1,?2,?3,?4,?5) ON CONFLICT DO UPDATE SET query=excluded.query,editor=excluded.editor RETURNING id,page,name,query,editor",
                params![who.profile, b.page, name, query, editor], saved_filter)?)
        })?;
        Ok((StatusCode::CREATED, Json(saved)))
    }).await
}
/// Remove a saved filter
#[utoipa::path(delete, path = "/me/filters/{id}", tag = "Me", params(("id" = i64, Path)), responses((status = 204, description = "Removed")))]
async fn remove_filter(State(a): S, who: Who, Path(id): Path<i64>) -> R<StatusCode> { gone(a, "DELETE FROM saved_filters WHERE id=?1 AND profile_id=?2", id, who.profile).await }

// Scenes ---------------------------------------------------------------------------------------

/// Find scenes
///
/// `filter` is a tree. A condition is `{"field": "duration", "op": "gte", "value": 1200}`; join several with `{"all": […]}` or
/// `{"any": […]}`, and turn one around with `{"not": …}`. `GET /fields` lists the fields. For tags and studios, `"children": true`
/// includes everything below them. `{"performer": {"age": [30, 40], "cup": [4, null], "in": {"type": ["Natural"]}}}` means one and the
/// same performer fits all of it, with the age they had then.
#[utoipa::path(post, path = "/scenes/query", tag = "Scenes", request_body(content = SceneQuery, examples(
    ("Newest" = (summary = "The newest", value = json!({"sort": "date", "desc": true, "limit": 10}))),
    ("Not watched, long" = (summary = "Over 30 minutes and not watched yet", value = json!({"filter": {"all": [{"field": "duration", "op": "gte", "value": 1800}, {"field": "my.plays", "op": "eq", "value": 0}]}, "limit": 10}))),
    ("One performer" = (summary = "With a performer in their thirties, 170 cm or taller", value = json!({"filter": {"performer": {"age": [30, 39], "cm": [170, null]}}, "sort": "date", "desc": true, "limit": 10}))),
    ("No studio" = (summary = "Without a studio or without performers", value = json!({"filter": {"any": [{"field": "studio", "op": "is_null"}, {"field": "performers", "op": "is_null"}]}, "limit": 10}))),
)), responses((status = 200, body = Page)))]
async fn find_scenes(State(a): S, who: Who, Json(q): Json<SceneQuery>) -> R<Json<Page>> { blocking(move || scenes::page(&a, &who, &q)).await.map(Json) }

/// Where each month, letter or rating begins in the order of a query, to jump there
///
/// For `date`, `production_date`, `created_at`, `updated_at`, `my.last_played`, `title`, `duration` and `my.rating`. Other orders have
/// no places. `offset` and `limit` don't count.
#[utoipa::path(post, path = "/scenes/places", tag = "Scenes", request_body(content = SceneQuery, example = json!({"sort": "date", "desc": true})), responses((status = 200, body = scenes::Places)))]
async fn places_of_scenes(State(a): S, who: Who, Json(q): Json<SceneQuery>) -> R<Json<scenes::Places>> { blocking(move || scenes::places(&a, &who, &q)).await.map(Json) }
/// Count tags, performers, studios and collections within a filter
#[utoipa::path(post, path = "/scenes/facets", tag = "Scenes", request_body(content = SceneQuery, example = json!({"filter": {"field": "duration", "op": "gte", "value": 1800}, "limit": 20})), responses((status = 200, body = Facets)))]
async fn count_scenes(State(a): S, who: Who, Json(q): Json<SceneQuery>) -> R<Json<Facets>> { blocking(move || scenes::facets(&a, &who, &q)).await.map(Json) }
/// Count the folders scenes are in, each with what is below it, within a filter
#[utoipa::path(post, path = "/scenes/folders", tag = "Scenes", request_body(content = SceneQuery, example = json!({"filter": {"field": "studio", "op": "is_null"}, "limit": 20})), responses((status = 200, body = Vec<crate::index::FolderCount>)))]
async fn count_folders(State(a): S, who: Who, Json(q): Json<SceneQuery>) -> R<Json<Vec<crate::index::FolderCount>>> { blocking(move || scenes::folders(&a, &who, &q, false)).await.map(Json) }

/// Start of the lists to filter by, with how many scenes each thing in them is on, within a filter
///
/// `/scenes/facets` and `/scenes/folders` answer with whole lists. This one is for showing a few of each, and finding others by name.
#[utoipa::path(post, path = "/scenes/filter-lists", tag = "Scenes", request_body(content = scenes::ListQuery, example = json!({"lists": [{"list": "tags", "limit": 7}, {"list": "studio", "limit": 20, "find": "north"}]})), responses((status = 200, description = "One for each list asked for, in that order", body = Vec<crate::index::FilterList>)))]
async fn filter_lists(State(a): S, who: Who, Json(q): Json<scenes::ListQuery>) -> R<Json<Vec<crate::index::FilterList>>> { blocking(move || scenes::lists(&a, &who, &q, false)).await.map(Json) }

/// Everything about one scene
#[utoipa::path(get, path = "/scenes/{id}", tag = "Scenes", params(("id" = i64, Path)), responses((status = 200, body = Scene)))]
async fn scene(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<Scene>> { blocking(move || found(scenes::one(&a, &who, id)?)).await.map(Json) }

/// Scene fields and their supported filter operations
///
/// Moments use the same fields, with `tags` referring to the moment's tags. The moments endpoints
/// also accept `moment.seconds`, `moment.length`, `moment.created_at` and `moment.title`.
#[utoipa::path(get, path = "/fields", tag = "Scenes", responses((status = 200, body = Vec<Field>)))]
async fn fields(State(a): S, who: Who) -> R<Json<Vec<Field>>> {
    blocking(move || {
        let mut all = scenes::fields();
        if who.viewer.edits {
            // Those with a key in their order, then any others scenes are linked to.
            let mut l: Vec<String> = services::clients(&a)?.into_iter().map(|c| c.endpoint).collect();
            for e in a.db.read(|c| Ok(a.index.services(c, &who.viewer)))? { if !l.contains(&e) { l.push(e); } }
            all.extend(scenes::lookups(&l));
        }
        Ok(Json(all))
    }).await
}

// Search ---------------------------------------------------------------------------------------

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Words { #[param(example = "a")] q: String, /** How many of each kind, at most 50 */ #[serde(default = "six")] #[param(default = 6)] limit: usize }
fn six() -> usize { 6 }
#[derive(Serialize, ToSchema)]
struct Hits { performers: Vec<Hit>, tags: Vec<Hit>, studios: Vec<Hit>, scenes: Page }
#[derive(Serialize, ToSchema)]
struct Hit { id: i64, name: String, /** The other name that matched */ also: Option<String>, /** For `/pictures/{hash}` */ picture: Option<String>, /** How many scenes, with what is below it */ scenes: u64 }
/// Search everything as you type
#[utoipa::path(get, path = "/search", tag = "Search", params(Words), responses((status = 200, body = Hits)))]
async fn search(State(a): S, who: Who, Query(w): Query<Words>) -> R<Json<Hits>> {
    blocking(move || {
        let limit = w.limit.min(50);
        let [performers, tags, studios] = a.db.read(|c| a.index.find(c, &who.viewer, &w.q, limit))?.map(|l| l.into_iter().map(|h| Hit { id: h.id, name: h.name, also: h.also, picture: h.picture, scenes: h.scenes }).collect());
        let nothing = w.q.trim().is_empty();
        let scenes = scenes::page(&a, &who, &SceneQuery { q: w.q, sort: "date".into(), desc: true, limit: Some(if nothing { 0 } else { limit }), ..Default::default() })?;
        Ok(Json(Hits { performers, tags, studios, scenes }))
    }).await
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"tags": [1], "performers": [], "studios": []}))]
struct Ids { #[serde(default)] tags: Vec<i64>, #[serde(default)] performers: Vec<i64>, #[serde(default)] studios: Vec<i64> }
#[derive(Serialize, ToSchema)]
struct Names { tags: Vec<Ref>, performers: Vec<Ref>, studios: Vec<Ref> }
/// The names for some ids, so a saved filter can show them
#[utoipa::path(post, path = "/names", tag = "Search", request_body = Ids, responses((status = 200, body = Names)))]
async fn names(State(a): S, who: Who, Json(b): Json<Ids>) -> R<Json<Names>> {
    blocking(move || a.db.read(|c| {
        let get = |kind: &str, l: &[i64]| l.iter().take(200).filter_map(|i| Some(Ref { id: *i, name: a.index.name(c, &who.viewer, kind, *i)? })).collect();
        Ok(Json(Names { tags: get("tags", &b.tags), performers: get("performers", &b.performers), studios: get("studio", &b.studios) }))
    })).await
}

// Playing --------------------------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
struct Playback {
    /// Where the video is. It works without signing in, for a day, also in other players. If `how` isn't `direct`, add `?start=` with the second to start from
    url: String,
    how: play::How,
    /// What the pieces contain, for a browser's MediaSource
    mime: String,
    duration: Option<f64>,
}
/// Say what you can play, get the address to use
#[utoipa::path(post, path = "/scenes/{id}/playback", tag = "Playing", params(("id" = i64, Path)), request_body = play::Can, responses((status = 200, body = Playback)))]
async fn playback(State(a): S, who: Who, Path(id): Path<i64>, Json(can): Json<play::Can>) -> R<Json<Playback>> {
    blocking(move || {
        Kind::Scene.seen(&a, &who, id)?;
        type F = (String, String, Option<String>, Option<String>, Option<i64>, Option<f64>);
        let f: Option<F> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT {},f.name,f.video_codec,f.audio_codec,f.height,f.duration {}", scenes::PATH, scenes::FILE))?.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).optional()?))?;
        let (path, name, video, audio, height, duration) = found(f)?;
        if !std::path::Path::new(&path).is_file() { return Err(Problem::new(StatusCode::NOT_FOUND, "file_missing", "The file isn't there. Is its disk connected?").into()); }
        let plan = play::plan(&name, video.as_deref().unwrap_or(""), audio.as_deref(), height.unwrap_or(0), &can);
        let ticket = auth::secret();
        let mut all = a.tickets.lock().unwrap();
        all.retain(|_, t| t.until > Instant::now());
        all.insert(ticket.clone(), crate::Ticket { path: path.into(), plan: plan.clone(), session: who.session, until: Instant::now() + Duration::from_secs(86400) });
        Ok(Json(Playback { url: format!("/api/v1/media/{ticket}"), how: plan.how, mime: plan.mime, duration }))
    }).await
}
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct StartAt { /** In seconds, for video that is converted */ #[serde(default)] start: f64 }
/// The video
#[utoipa::path(get, path = "/media/{ticket}", tag = "Playing", security(()), params(("ticket" = String, Path, description = "From `/scenes/{id}/playback`"), StartAt), responses((status = 200, description = "The video", content_type = "video/mp4"), (status = 206, description = "The part that was asked for")))]
async fn media(State(a): S, Path(ticket): Path<String>, Query(at): Query<StartAt>, req: Request) -> R<Response> {
    let (path, plan) = { let all = a.tickets.lock().unwrap(); let t = all.get(&ticket).filter(|t| t.until > Instant::now()).ok_or_else(Problem::not_found)?; (t.path.clone(), t.plan.clone()) };
    if plan.how == play::How::Direct { return send(path, None, req, "private, no-store").await; }
    let place = a.converting.clone().try_acquire_owned().map_err(|_| Problem::new(StatusCode::SERVICE_UNAVAILABLE, "busy", "Too many videos are being converted right now"))?;
    let mut child = play::start(&a.helpers, path, &plan, at.start).await?;
    let out = child.stdout.take().ok_or_else(|| anyhow::anyhow!("no output"))?;
    // When the player goes away this is dropped, which ends the helper. If the helper failed, so does the download:
    // otherwise it would look like the end of the video.
    let end = futures_util::stream::once(async move {
        let _place = place;
        match child.wait().await { Ok(s) if s.success() => Ok(Default::default()), Ok(s) => Err(std::io::Error::other(format!("the playback helper stopped: {s}"))), Err(e) => Err(e) }
    });
    let body = tokio_util::io::ReaderStream::with_capacity(out, 1 << 16).chain(end);
    Ok(([(header::CONTENT_TYPE, "video/mp4"), (header::CACHE_CONTROL, "private, no-store")], Body::from_stream(body)).into_response())
}
pub(crate) async fn send(path: std::path::PathBuf, kind: Option<&'static str>, req: Request, cache: &'static str) -> R<Response> {
    let mut r = ServeFile::new(path).oneshot(req).await.unwrap_or_else(|e| match e {}).map(Body::new);
    if r.status() == StatusCode::NOT_FOUND { return Err(Problem::not_found()); }
    let h = r.headers_mut();
    if let Some(k) = kind { h.insert(header::CONTENT_TYPE, HeaderValue::from_static(k)); }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    // A drawing can contain a script. Opened by itself, it may do nothing.
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; media-src 'self'; img-src 'self'; sandbox"));
    Ok(r)
}
const FOREVER: &str = "private, max-age=31536000, immutable";

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Width { /** At most this wide: 480, 960, 1440 or 2560. For 2560, a file that is no larger is sent as it came */ #[serde(default = "w960")] #[param(default = 960)] w: u32 }
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct MaybeWidth { /** At most this wide: 480, 960 or 1440. Left out, the picture is sent as it was made */ pub w: Option<u32> }
fn w960() -> u32 { 960 }
/// A cover or photo, as WebP
#[utoipa::path(get, path = "/pictures/{hash}", tag = "Playing", params(("hash" = String, Path), Width), responses((status = 200, description = "The picture. It never changes, so keep it", content_type = "image/webp")))]
async fn picture(State(a): S, who: Who, Path(hash): Path<String>, Query(w): Query<Width>, req: Request) -> R<Response> {
    if hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) { return Err(Problem::not_found()); }
    if w.w != pictures::LARGE && !pictures::WIDTHS.contains(&w.w) { return Err(Problem::field("w", "The width is 480, 960, 1440 or 2560")); }
    let (b, h) = (a.clone(), hash.clone());
    let p = match blocking(move || { found(scenes::sees_picture(&b, &who, &h)?.then_some(()))?; Ok(pictures::ready(&b, &h, w.w)) }).await? {
        Some(p) => p,
        None => {
            // If someone scrolls past, the browser drops the request, and it's cancelled while it still waits for its turn.
            let turn = crate::timing::turn(a.drawing.clone().acquire_owned()).await.map_err(anyhow::Error::from)?;
            blocking(move || { let _turn = turn; found(pictures::get(&a, &hash, w.w)?) }).await?
        }
    };
    send(p.path, Some(p.kind), req, FOREVER).await
}
async fn made_by_stash(a: Arc<App>, who: Who, id: i64, req: Request, f: fn(&App, &str) -> Option<std::path::PathBuf>) -> R<Response> {
    let p = blocking(move || { Kind::Scene.seen(&a, &who, id)?; found(a.db.read(|c| scenes::oshash(c, id))?.and_then(|h| f(&a, &h))) }).await?;
    send(p, None, req, "private, max-age=86400").await
}
/// A short silent preview, if there is one
#[utoipa::path(get, path = "/scenes/{id}/preview", tag = "Playing", params(("id" = i64, Path)), responses((status = 200, description = "The preview", content_type = "video/mp4")))]
async fn preview(State(a): S, who: Who, Path(id): Path<i64>, req: Request) -> R<Response> { made_by_stash(a, who, id, req, scenes::preview_file).await }
/// 81 pictures from the whole video on one sheet, 9 by 9, if there is one
#[utoipa::path(get, path = "/scenes/{id}/sprites", tag = "Playing", params(("id" = i64, Path)), responses((status = 200, description = "The sheet", content_type = "image/jpeg")))]
async fn sprites(State(a): S, who: Who, Path(id): Path<i64>, req: Request) -> R<Response> { made_by_stash(a, who, id, req, scenes::sprite_file).await }

// Server ---------------------------------------------------------------------------------------

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"required": true}))]
struct RequireSignIn { required: bool }
/// Turn signing in on or off. Off only works while one person uses this server
#[utoipa::path(put, path = "/server/sign-in", tag = "Server", request_body = RequireSignIn, responses((status = 204, description = "Changed")))]
async fn require_sign_in(State(a): S, who: Who, Json(b): Json<RequireSignIn>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || {
        a.db.write(|c| {
            let (people, open): (i64, i64) = c.query_row("SELECT count(*),count(*) FILTER (WHERE password IS NULL) FROM people", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
            if b.required && open > 0 { return Err(Problem::field("required", "Set a password first, or nobody could sign in").into()); }
            if !b.required && people > 1 { return Err(Problem::field("required", "Several people use this server, so they have to sign in").into()); }
            db::set_setting(c, "sign_in", &b.required)
        })?;
        a.sign_in.store(b.required, Relaxed);
        Ok(StatusCode::NO_CONTENT)
    }).await
}
