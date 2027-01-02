//! Sparks: a person's own sign that they liked something just now (docs/v1/api.md). A scene can get many, each where the
//! video was, and for one performer in it or everyone. A performer can get one without a scene. Nothing sends them anywhere.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::db::now;
use crate::problem::{Json, Problem, Query, R};
use crate::scenes::{self, Card};
use crate::{App, index::Viewer, moments, work};
use anyhow::Result;
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<std::sync::Arc<App>> { OpenApiRouter::new().routes(routes!(list, give)).routes(routes!(places)).routes(routes!(whose)).routes(routes!(take_back)) }
pub fn media() -> OpenApiRouter<std::sync::Arc<App>> { OpenApiRouter::new().routes(routes!(picture)).routes(routes!(clip)) }

/// All of one profile's by scene, also those counted in Stash before: `UNION ALL` of both, without names in it.
pub const OF_SCENES: &str = "SELECT scene_id FROM history WHERE profile_id=?1 AND what='o' UNION ALL SELECT scene_id FROM sparks WHERE profile_id=?1 AND scene_id IS NOT NULL";

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"request": "b1f0", "scene": 1, "performer": null, "seconds": 95.5}))]
struct NewSpark {
    /** Your own name for it, up to 64 characters. Sending the same again changes nothing */ request: String,
    /** Without one it is for the performer alone */ #[serde(default)] scene: Option<i64>,
    /** Who in the scene it is for. Left out, everyone in it */ #[serde(default)] performer: Option<i64>,
    /** Where the video was */ #[serde(default)] seconds: Option<f64>,
}
#[derive(Serialize, ToSchema)]
struct SparkKept { id: i64 }
#[derive(Serialize, ToSchema)]
struct Spark { id: i64, /** Who it was for; nobody means everyone in the scene */ performer: Option<i64>, /** Where the video was, if that is known */ seconds: Option<f64>, /** Seconds since 1970 */ at: i64 }
#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
struct OfScene { scene: i64 }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"sparks": [1], "performer": 1}))]
struct Whose { /** Of one scene, at most 100 */ sparks: Vec<i64>, /** `null` for everyone in it */ performer: Option<i64> }

/// My sparks in a scene, in the order they were given
///
/// Those counted in Stash before aren't among them, as nothing but their time is known. `my.sparks` of the scene counts them too.
#[utoipa::path(get, path = "/me/sparks", tag = "Me", params(OfScene), responses((status = 200, body = Vec<Spark>)))]
async fn list(State(a): S, who: Who, Query(q): Query<OfScene>) -> R<Json<Vec<Spark>>> {
    blocking(move || {
        found(a.index.can_see(&who.viewer, q.scene).then_some(()))?;
        Ok(Json(a.db.read(|c| Ok(c.prepare_cached("SELECT id,performer_id,seconds,at FROM sparks WHERE profile_id=?1 AND scene_id=?2 ORDER BY id")?
            .query_map([who.profile, q.scene], |r| Ok(Spark { id: r.get(0)?, performer: r.get(1)?, seconds: r.get(2)?, at: r.get(3)? }))?.collect::<rusqlite::Result<_>>()?))?))
    }).await
}
fn in_scene(c: &Connection, scene: i64, performer: i64) -> Result<()> {
    if c.prepare_cached("SELECT 1 FROM scene_performers WHERE scene_id=?1 AND performer_id=?2")?.exists([scene, performer])? { Ok(()) } else { Err(Problem::field("performer", "They have to be in that scene").into()) }
}
/// Give a scene or a performer a spark
///
/// Ratings, favourites and plays stay as they are.
#[utoipa::path(post, path = "/me/sparks", tag = "Me", request_body = NewSpark, responses((status = 200, body = SparkKept)))]
async fn give(State(a): S, who: Who, Json(b): Json<NewSpark>) -> R<Json<SparkKept>> {
    if b.request.is_empty() || b.request.chars().count() > 64 { return Err(Problem::field("request", "From 1 to 64 characters")); }
    if b.seconds.is_some_and(|s| !s.is_finite() || s < 0.0) { return Err(Problem::field("seconds", "Times are seconds from 0")); }
    if b.scene.is_none() && b.performer.is_none() { return Err(Problem::field("scene", "Say which scene or performer it is for")); }
    if b.scene.is_none() && b.seconds.is_some() { return Err(Problem::field("seconds", "A time is one in a scene")); }
    blocking(move || {
        if let Some(s) = b.scene { found(a.index.can_see(&who.viewer, s).then_some(()))?; }
        if let Some(p) = b.performer { found(a.db.read(|c| Ok(a.index.name(c, &who.viewer, "performers", p)))?)?; }
        let id = a.db.write(|c| {
            if let (Some(s), Some(p)) = (b.scene, b.performer) { in_scene(c, s, p)?; }
            c.execute("INSERT OR IGNORE INTO sparks(profile_id,scene_id,performer_id,seconds,at,request) VALUES(?1,?2,?3,?4,?5,?6)", params![who.profile, b.scene, b.performer, b.seconds, now(), b.request])?;
            // Several are often given in a row, so their pictures wait for a moment.
            if let (Some(s), Some(_)) = (b.scene, b.seconds) { work::add(c, &work::NewJob { delay_s: 5, ..work::pictures(s, 20) })?; }
            Ok(c.query_row("SELECT id FROM sparks WHERE profile_id=?1 AND request=?2", params![who.profile, b.request], |r| r.get(0)).optional()?)
        })?;
        if b.seconds.is_some() { a.work.changed(); }
        changed(&a, &who, b.scene)?;
        Ok(Json(SparkKept { id: found(id)? }))
    }).await
}
/// Say who in the scene some of my sparks were for
#[utoipa::path(put, path = "/me/sparks/whose", tag = "Me", request_body = Whose, responses((status = 204, description = "All of them are for that one now")))]
async fn whose(State(a): S, who: Who, Json(b): Json<Whose>) -> R<StatusCode> {
    if b.sparks.is_empty() || b.sparks.len() > 100 { return Err(Problem::field("sparks", "From 1 to 100")); }
    blocking(move || {
        a.db.write(|c| {
            for i in &b.sparks {
                let scene: Option<i64> = c.prepare_cached("SELECT scene_id FROM sparks WHERE id=?1 AND profile_id=?2")?.query_row([*i, who.profile], |r| r.get(0)).optional()?.flatten();
                let scene = found(scene.filter(|s| a.index.can_see(&who.viewer, *s)))?;
                if let Some(p) = b.performer { in_scene(c, scene, p)?; }
                c.prepare_cached("UPDATE sparks SET performer_id=?2 WHERE id=?1")?.execute(params![i, b.performer])?;
            }
            Ok(())
        })?;
        a.mine_moved(who.profile);
        Ok(StatusCode::NO_CONTENT)
    }).await
}
/// Take one of my sparks back
#[utoipa::path(delete, path = "/me/sparks/{id}", tag = "Me", params(("id" = i64, Path)), responses((status = 204, description = "Gone")))]
async fn take_back(State(a): S, who: Who, Path(id): Path<i64>) -> R<StatusCode> {
    blocking(move || {
        let scene: Option<Option<i64>> = a.db.write(|c| Ok(c.query_row("DELETE FROM sparks WHERE id=?1 AND profile_id=?2 RETURNING scene_id", [id, who.profile], |r| r.get(0)).optional()?))?;
        changed(&a, &who, found(scene)?)?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}
fn changed(a: &App, who: &Who, scene: Option<i64>) -> Result<()> { match scene { Some(s) => a.changed_mine(who.profile, s), None => { a.mine_moved(who.profile); Ok(()) } } }

/// How many each performer has from this person: their own, and those of scenes they are in that were for nobody in particular.
pub fn of_performers(a: &App, c: &Connection, who: &Viewer) -> Result<HashMap<i64, i64>> {
    let mut n = HashMap::new();
    let mut q = c.prepare_cached("SELECT scene_id,performer_id FROM sparks WHERE profile_id=?1 AND performer_id IS NOT NULL
        UNION ALL SELECT s.scene_id,x.performer_id FROM sparks s JOIN scene_performers x ON x.scene_id=s.scene_id WHERE s.profile_id=?1 AND s.performer_id IS NULL
        UNION ALL SELECT h.scene_id,x.performer_id FROM history h JOIN scene_performers x ON x.scene_id=h.scene_id WHERE h.profile_id=?1 AND h.what='o'")?;
    let mut rows = q.query([who.profile])?;
    while let Some(r) = rows.next()? { if r.get::<_, Option<i64>>(0)?.is_none_or(|s| a.index.can_see(who, s)) { *n.entry(r.get(1)?).or_insert(0) += 1; } }
    Ok(n)
}

// Where they are -------------------------------------------------------------------------------

/// What someone liked began a little before they pressed.
const BEFORE: f64 = 3.0;
/// Sparks with a time, close together in a video, are one place: `first` is its earliest. `of` says which, as `k` of scene `s`.
fn placed(of: &str) -> String {
    format!("WITH mine AS (SELECT k.id,k.profile_id,k.scene_id,k.performer_id,k.seconds,k.at,max(3.0,coalesce(f.duration,0)/150) AS near FROM sparks k JOIN scenes s ON s.id=k.scene_id LEFT JOIN files f ON f.id=s.file_id WHERE k.seconds IS NOT NULL AND {of}),
        steps AS (SELECT *,coalesce(seconds-lag(seconds) OVER w>near,1) AS first FROM mine WINDOW w AS (PARTITION BY profile_id,scene_id ORDER BY seconds,id)),
        placed AS (SELECT *,sum(first) OVER (PARTITION BY profile_id,scene_id ORDER BY seconds,id) AS place FROM steps)")
}
/// Where the pictures and clips of a scene's sparks start, whoever gave them.
pub fn starts(c: &Connection, scene: i64) -> Result<Vec<f64>> {
    Ok(c.prepare_cached(&format!("{} SELECT DISTINCT max(0.0,seconds-{BEFORE:?}) FROM placed WHERE first ORDER BY 1", placed("k.scene_id=?1")))?.query_map([scene], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}
#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
struct WhichPlaces {
    /** In this scene, in the order of the video */ scene: Option<i64>,
    /** Or those that count for this performer, the newest first */ performer: Option<i64>,
    #[serde(default)] offset: usize, /** 60 unless said, at most 500 */ limit: Option<usize>,
}
#[derive(Serialize, ToSchema)]
struct SparkPlace {
    /** Of its first spark: what its picture and clip are asked by */ id: i64,
    /** Where that was given */ seconds: f64, /** Where its clip begins, a little before */ from: f64,
    /** How many there are; of a performer, those that count for them */ sparks: i64,
    /** Who they were for, where someone was named */ performers: Vec<i64>, scene: Card,
}
#[derive(Serialize, ToSchema)]
struct SparkPlaces { total: usize, items: Vec<SparkPlace> }

/// Where my sparks are: those close together in a video are one place
///
/// Those without a time, as the ones counted in Stash before, are in none.
#[utoipa::path(get, path = "/me/sparks/places", tag = "Me", params(WhichPlaces), responses((status = 200, body = SparkPlaces)))]
async fn places(State(a): S, who: Who, Query(q): Query<WhichPlaces>) -> R<Json<SparkPlaces>> {
    let limit = q.limit.unwrap_or(60);
    if limit > 500 { return Err(Problem::field("limit", "At most 500")); }
    if q.scene.is_some() == q.performer.is_some() { return Err(Problem::field("scene", "Say which scene or which performer")); }
    blocking(move || {
        let (sql, of) = match (q.scene, q.performer) {
            (Some(s), _) => { found(a.index.can_see(&who.viewer, s).then_some(()))?; (format!("{} SELECT max(iif(first,id,NULL)),scene_id,min(seconds),count(*),json_group_array(DISTINCT performer_id) FILTER (WHERE performer_id IS NOT NULL) FROM placed GROUP BY scene_id,place ORDER BY min(seconds)", placed("k.profile_id=?1 AND k.scene_id=?2")), s) }
            (_, p) => {
                let p = p.unwrap_or_default();
                found(a.db.read(|c| Ok(a.index.name(c, &who.viewer, "performers", p)))?)?;
                // A place is the same whoever is asked about, so that its picture is too. Only what counts for them is counted.
                (format!("{} SELECT max(iif(first,id,NULL)),scene_id,min(seconds),count(*) FILTER (WHERE coalesce(performer_id,?2)=?2) AS n,json_group_array(DISTINCT performer_id) FILTER (WHERE performer_id=?2) FROM placed GROUP BY scene_id,place HAVING n>0 ORDER BY max(at) FILTER (WHERE coalesce(performer_id,?2)=?2) DESC,max(id) DESC",
                    placed("k.profile_id=?1 AND k.scene_id IN (SELECT scene_id FROM scene_performers WHERE performer_id=?2)")), p)
            }
        };
        Ok(Json(a.db.read(|c| {
            type Row = (i64, i64, f64, i64, String);
            let mut all: Vec<Row> = c.prepare_cached(&sql)?.query_map([who.profile, of], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<_>>()?;
            all.retain(|r| a.index.can_see(&who.viewer, r.1));
            let total = all.len();
            let some: Vec<Row> = all.into_iter().skip(q.offset).take(limit).collect();
            let scenes: Vec<i64> = some.iter().map(|r| r.1).collect::<HashSet<_>>().into_iter().collect();
            let cards: HashMap<i64, Card> = scenes::cards(&a, c, &who, &scenes)?.into_iter().map(|x| (x.id, x)).collect();
            Ok(SparkPlaces { total, items: some.into_iter().filter_map(|(id, s, seconds, sparks, of)| Some(SparkPlace { id, seconds, from: (seconds - BEFORE).max(0.0), sparks, performers: serde_json::from_str(&of).unwrap_or_default(), scene: cards.get(&s)?.clone() })).collect() })
        })?))
    }).await
}
fn file_of(a: &App, who: &Who, id: i64, clip: bool) -> Result<PathBuf> {
    let (scene, seconds): (i64, f64) = found(a.db.read(|c| Ok(c.prepare_cached("SELECT scene_id,seconds FROM sparks WHERE id=?1 AND profile_id=?2 AND scene_id IS NOT NULL AND seconds IS NOT NULL")?.query_row([id, who.profile], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))?)?;
    found(a.index.can_see(&who.viewer, scene).then_some(()))?;
    let (p, k) = a.db.read(|c| Ok(scenes::oshash(c, scene)?.map(|h| moments::files_of(a, c, scene, &h, (seconds - BEFORE).max(0.0)))))?.unwrap_or_default();
    Ok(found(if clip { k } else { p })?)
}
/// A picture of where one of my sparks is, if one was made. They are made for the first of each place
#[utoipa::path(get, path = "/me/sparks/{id}/picture", tag = "Me", params(("id" = i64, Path), crate::api::MaybeWidth), responses((status = 200, description = "The picture, as JPEG, or WebP when a width is given", content_type = "image/jpeg")))]
async fn picture(State(a): S, who: Who, Path(id): Path<i64>, Query(w): Query<crate::api::MaybeWidth>, req: Request) -> R<Response> { moments::send_picture(a, w, req, move |a| file_of(a, &who, id, false)).await }
/// A few silent seconds from there, if they were made
#[utoipa::path(get, path = "/me/sparks/{id}/clip", tag = "Me", params(("id" = i64, Path)), responses((status = 200, description = "The clip", content_type = "video/mp4")))]
async fn clip(State(a): S, who: Who, Path(id): Path<i64>, req: Request) -> R<Response> {
    let p = blocking(move || file_of(&a, &who, id, true)).await?;
    crate::api::send(p, None, req, "private, no-cache").await
}
