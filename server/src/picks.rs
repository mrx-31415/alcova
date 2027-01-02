//! Which of two performers, studios or tags someone would rather see more of (docs/v1/plugin-picks.md). A pick is the
//! person's own, as a rating is, and isn't sent anywhere. Ratings can follow from it (ladder.rs).
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::db::now;
use crate::problem::{Json, Problem, Query, R};
use crate::{App, index::Viewer};
use anyhow::Result;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<std::sync::Arc<App>> { OpenApiRouter::new().routes(routes!(list, pick, clear)).routes(routes!(take_back)) }

/// What a pick can be between. Both sides are of the same kind
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum PickKind { Performer, Studio, Tag }
impl PickKind {
    const ALL: [PickKind; 3] = [PickKind::Performer, PickKind::Studio, PickKind::Tag];
    pub fn word(self) -> &'static str { match self { PickKind::Performer => "performer", PickKind::Studio => "studio", PickKind::Tag => "tag" } }
    /// As the index calls them.
    pub fn names(self) -> &'static str { match self { PickKind::Performer => "performers", PickKind::Studio => "studio", PickKind::Tag => "tags" } }
}
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum PickSays { Left, Right, /** Both the same */ Tie }
impl PickSays { fn word(self) -> &'static str { match self { PickSays::Left => "left", PickSays::Right => "right", PickSays::Tie => "tie" } } }

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"request": "b1f0", "kind": "performer", "left": 1, "right": 2, "says": "left", "scene": null}))]
struct NewPick {
    /** Your own name for it, up to 64 characters. Sending the same again changes nothing */ request: String, kind: PickKind, left: i64, right: i64, says: PickSays,
    /** The scene both were shown from, if that is what was asked */ #[serde(default)] scene: Option<i64>,
    /** This was the final of a tournament between this many. Who wins it gets a trophy, and both if they are the same */ #[serde(default)] #[schema(minimum = 2, maximum = 1024)] cup: Option<i64>,
}
#[derive(Serialize, ToSchema)]
struct PickKept { id: i64 }
#[derive(Serialize, ToSchema)]
struct MyPick { id: i64, kind: PickKind, left: i64, right: i64, says: PickSays, /** The scene both were shown from */ scene: Option<i64>, /** Seconds since 1970 */ at: i64, /** It decided a tournament between this many */ cup: Option<i64> }
#[derive(Serialize, ToSchema)]
struct MyPicks { total: usize, picks: Vec<MyPick> }
#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
struct Which { /** Only picks between these */ kind: Option<PickKind>, /** Leave out this many of the newest */ #[serde(default)] offset: usize, /** At most this many, up to 500 */ limit: Option<usize> }
#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
struct OfKind { /** Picks between these go */ kind: PickKind }

/// My picks, newest first
///
/// Names come from `/names`. Those about something you can't see now aren't there, and come back when you can.
#[utoipa::path(get, path = "/me/picks", tag = "Me", params(Which), responses((status = 200, body = MyPicks)))]
async fn list(State(a): S, who: Who, Query(w): Query<Which>) -> R<Json<MyPicks>> {
    let limit = w.limit.unwrap_or(100);
    if !(1..=500).contains(&limit) { return Err(Problem::field("limit", "From 1 to 500")); }
    blocking(move || {
        let mut all = a.db.read(|c| {
            let all: Vec<MyPick> = c.prepare_cached("SELECT id,kind,left_id,right_id,says,scene_id,at,cup FROM picks WHERE profile_id=?1 AND (?2 IS NULL OR kind=?2) ORDER BY id DESC")?
                .query_map(params![who.profile, w.kind.map(PickKind::word)], read)?.collect::<rusqlite::Result<_>>()?;
            Ok(seen(&a, c, &who.viewer, all))
        })?;
        let total = all.len();
        all = all.into_iter().skip(w.offset).take(limit).collect();
        for p in &mut all { p.scene = p.scene.filter(|s| a.index.can_see(&who.viewer, *s)); }
        Ok(Json(MyPicks { total, picks: all }))
    }).await
}
fn read(r: &Row) -> rusqlite::Result<MyPick> {
    let (kind, says): (String, String) = (r.get(1)?, r.get(4)?);
    Ok(MyPick { id: r.get(0)?, kind: PickKind::ALL.into_iter().find(|k| k.word() == kind).unwrap_or(PickKind::Tag), left: r.get(2)?, right: r.get(3)?,
        says: match says.as_str() { "left" => PickSays::Left, "right" => PickSays::Right, _ => PickSays::Tie }, scene: r.get(5)?, at: r.get(6)?, cup: r.get(7)? })
}
/// Those of which this person sees both sides.
fn seen(a: &App, c: &Connection, who: &Viewer, mut all: Vec<MyPick>) -> Vec<MyPick> {
    if who.sees_all() { return all }
    for k in PickKind::ALL {
        let ids: HashSet<i64> = all.iter().filter(|p| p.kind == k).flat_map(|p| [p.left, p.right]).collect();
        if ids.is_empty() { continue }
        let known = a.index.known(c, who, k.names(), &ids);
        all.retain(|p| p.kind != k || known.contains(&p.left) && known.contains(&p.right));
    }
    all
}

/// Say which of two I would rather see more of
///
/// Ratings follow the ladder afterwards, unless that is off (`PUT /me/ladder/follow`). The same two can be picked again later: every pick stays.
#[utoipa::path(post, path = "/me/picks", tag = "Me", request_body = NewPick, responses((status = 200, body = PickKept)))]
async fn pick(State(a): S, who: Who, Json(b): Json<NewPick>) -> R<Json<PickKept>> {
    if b.request.is_empty() || b.request.chars().count() > 64 { return Err(Problem::field("request", "From 1 to 64 characters")); }
    if b.left == b.right { return Err(Problem::field("right", "Choose between two different ones")); }
    if b.scene.is_some() && b.kind == PickKind::Studio { return Err(Problem::field("scene", "A scene has one studio")); }
    if b.cup.is_some_and(|n| !(2..=1024).contains(&n)) { return Err(Problem::field("cup", "From 2 to 1024")); }
    blocking(move || {
        let known = a.db.read(|c| Ok([b.left, b.right].iter().all(|i| a.index.name(c, &who.viewer, b.kind.names(), *i).is_some())))?;
        found(known.then_some(()))?;
        if let Some(s) = b.scene { found(a.index.can_see(&who.viewer, s).then_some(()))?; }
        let id = a.db.write(|c| {
            if let Some(s) = b.scene {
                let k = b.kind.word();
                let both: i64 = c.query_row(&format!("SELECT count(*) FROM scene_{k}s WHERE scene_id=?1 AND {k}_id IN (?2,?3)"), [s, b.left, b.right], |r| r.get(0))?;
                if both < 2 { return Err(Problem::field("scene", "Both have to be in that scene").into()); }
            }
            c.execute("INSERT OR IGNORE INTO picks(profile_id,kind,left_id,right_id,says,scene_id,at,request,cup) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)", params![who.profile, b.kind.word(), b.left, b.right, b.says.word(), b.scene, now(), b.request, b.cup])?;
            Ok(c.query_row("SELECT id FROM picks WHERE profile_id=?1 AND request=?2", params![who.profile, b.request], |r| r.get(0)).optional()?)
        })?;
        crate::ladder::follow(&a, &who, b.kind, &[]);
        Ok(Json(PickKept { id: found(id)? }))
    }).await
}
/// Take one of my picks back
#[utoipa::path(delete, path = "/me/picks/{id}", tag = "Me", params(("id" = i64, Path)), responses((status = 204, description = "Gone")))]
async fn take_back(State(a): S, who: Who, Path(id): Path<i64>) -> R<StatusCode> {
    blocking(move || {
        let was = a.db.write(|c| Ok(c.query_row("DELETE FROM picks WHERE id=?1 AND profile_id=?2 RETURNING id,kind,left_id,right_id,says,scene_id,at,cup", [id, who.profile], read).optional()?))?;
        let was = found(was)?;
        crate::ladder::follow(&a, &who, was.kind, &[was.left, was.right]);
        Ok(StatusCode::NO_CONTENT)
    }).await
}
/// Take all my picks of a kind back, also those about something I can't see now
#[utoipa::path(delete, path = "/me/picks", tag = "Me", params(OfKind), responses((status = 204, description = "None are left")))]
async fn clear(State(a): S, who: Who, Query(k): Query<OfKind>) -> R<StatusCode> {
    blocking(move || { a.db.write(|c| Ok(c.execute("DELETE FROM picks WHERE profile_id=?1 AND kind=?2", params![who.profile, k.kind.word()])?))?; Ok(StatusCode::NO_CONTENT) }).await
}

// When a tag or performer goes, alone or into another one ------------------------------------------------------

/// A pick about something that is taken away, as it was.
#[derive(Serialize, Deserialize)]
pub struct Was { id: i64, person: i64, left: i64, right: i64, says: String, scene: Option<i64>, at: i64, request: String, #[serde(default)] cup: Option<i64> }
/// What was picked about this one. Merged into another one the picks are about that one, and one between the two goes.
/// Without one they go with it.
pub fn goes(c: &Connection, kind: &str, id: i64, into: Option<i64>) -> Result<Vec<Was>> {
    let all = c.prepare_cached(&format!("SELECT id,profile_id,left_id,right_id,says,scene_id,at,request,cup FROM picks WHERE kind='{kind}' AND left_id=?1 UNION SELECT id,profile_id,left_id,right_id,says,scene_id,at,request,cup FROM picks WHERE kind='{kind}' AND right_id=?1"))?
        .query_map([id], |r| Ok(Was { id: r.get(0)?, person: r.get(1)?, left: r.get(2)?, right: r.get(3)?, says: r.get(4)?, scene: r.get(5)?, at: r.get(6)?, request: r.get(7)?, cup: r.get(8)? }))?.collect::<rusqlite::Result<_>>()?;
    if let Some(t) = into {
        c.execute(&format!("DELETE FROM picks WHERE kind='{kind}' AND left_id IN (?1,?2) AND right_id IN (?1,?2)"), [id, t])?;
        c.execute(&format!("UPDATE picks SET left_id=?2 WHERE kind='{kind}' AND left_id=?1"), [id, t])?;
        c.execute(&format!("UPDATE picks SET right_id=?2 WHERE kind='{kind}' AND right_id=?1"), [id, t])?;
    }
    Ok(all)
}
/// It is back, and the picks about it too. One that was taken back since stays so, and one about something that went
/// elsewhere since stays with that.
pub fn back(c: &Connection, kind: &str, id: i64, into: Option<i64>, all: &[Was]) -> Result<()> {
    for p in all {
        if let Some(t) = into.filter(|t| ![p.left, p.right].contains(t)) {
            c.execute(&format!("UPDATE picks SET {0}_id=?1 WHERE id=?2 AND {0}_id=?3", if p.left == id { "left" } else { "right" }), [id, p.id, t])?;
            continue;
        }
        c.execute(&format!("INSERT OR IGNORE INTO picks(id,profile_id,kind,left_id,right_id,says,scene_id,at,request,cup) SELECT ?1,?2,'{kind}',?3,?4,?5,(SELECT id FROM scenes WHERE id=?6),?7,?8,?9
            WHERE EXISTS(SELECT 1 FROM profiles WHERE id=?2) AND (SELECT count(*) FROM {kind}s WHERE id IN (?3,?4))=2"), params![p.id, p.person, p.left, p.right, p.says, p.scene, p.at, p.request, p.cup])?;
    }
    Ok(())
}
