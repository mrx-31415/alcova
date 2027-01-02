//! What to choose between next (docs/v1/plugin-picks.md). Plugins make pairs ahead, so a page never waits for one. What
//! became of a pair is a pick, or that it is for later.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::db::now;
use crate::performers::PeopleQuery;
use crate::picks::PickKind;
use crate::problem::{Json, Problem, Query, R};
use crate::scenes::{self, Card};
use crate::App;
use anyhow::Result;
use axum::extract::State;
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

/// How long "not now" lasts.
const LATER: i64 = 30 * 86400;
/// Scenes shown of each side.
const SCENES: usize = 4;

pub fn routes() -> OpenApiRouter<std::sync::Arc<App>> { OpenApiRouter::new().routes(routes!(next)).routes(routes!(later)).routes(routes!(from)).routes(routes!(show)) }

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
struct Ask { /** What to choose between */ kind: PickKind, /** At most this many, up to 20 */ limit: Option<usize> }
/// One of two to choose between
#[derive(Serialize, ToSchema)]
struct PairSide { id: i64, name: String, /** For `/pictures/{hash}` */ picture: Option<String>, /** Up to four scenes, those without the other one first */ scenes: Vec<Card> }
/// Two things to choose between
#[derive(Serialize, ToSchema)]
struct Pair { left: PairSide, right: PairSide, /** The one both are in, if it is about that. It goes along with the pick */ scene: Option<Card> }
#[derive(Serialize, ToSchema)]
struct PairsNext { pairs: Vec<Pair>, /** How many are waiting in all */ total: usize, /** How many picks of this kind I made */ picked: i64 }

/// What to choose between next
///
/// The best first, and those of several plugins in turn. A pair stays until there is a pick of it (`POST /me/picks`) or it is
/// put off, so asking again gives the same ones.
#[utoipa::path(get, path = "/me/pairs", tag = "Me", params(Ask), responses((status = 200, body = PairsNext)))]
async fn next(State(a): S, who: Who, Query(q): Query<Ask>) -> R<Json<PairsNext>> {
    let limit = q.limit.unwrap_or(5);
    if !(1..=20).contains(&limit) { return Err(Problem::field("limit", "From 1 to 20")); }
    blocking(move || Ok(Json(a.db.read(|c| {
        let k = q.kind.word();
        // Each plugin's best first, then each one's second. Every other pair changes sides, so that the likelier one isn't always on the left.
        let mut all: Vec<(i64, i64, Option<i64>)> = c.prepare_cached("SELECT left_id,right_id,scene_id FROM (SELECT p.*,row_number() OVER (PARTITION BY p.plugin ORDER BY p.worth DESC,p.left_id,p.right_id) AS place FROM pairs p JOIN plugins g ON g.id=p.plugin AND g.state='on'
              WHERE p.profile_id=?1 AND p.kind=?2 AND NOT EXISTS(SELECT 1 FROM picks x WHERE x.profile_id=?1 AND x.kind=?2 AND x.at>=p.made_at AND (x.left_id=p.left_id AND x.right_id=p.right_id OR x.left_id=p.right_id AND x.right_id=p.left_id))
                AND NOT EXISTS(SELECT 1 FROM pairs_later l WHERE l.profile_id=?1 AND l.kind=?2 AND l.one=min(p.left_id,p.right_id) AND l.other=max(p.left_id,p.right_id) AND l.until>?3)) ORDER BY place,plugin")?
            .query_map(params![who.profile, k, now()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter().map(|(l, r, s): (i64, i64, _)| if (l * 7 + r * 13) % 4 < 2 { (l, r, s) } else { (r, l, s) }).collect();
        // Several plugins may have the same pair.
        let mut had = HashSet::new();
        all.retain(|(l, r, _)| had.insert((*l.min(r), *l.max(r))));
        if !who.viewer.sees_all() {
            let ids: HashSet<i64> = all.iter().flat_map(|p| [p.0, p.1]).collect();
            let known = a.index.known(c, &who.viewer, q.kind.names(), &ids);
            all.retain(|p| known.contains(&p.0) && known.contains(&p.1) && p.2.is_none_or(|s| a.index.can_see(&who.viewer, s)));
        }
        let (total, picked) = (all.len(), c.prepare_cached("SELECT count(*) FROM picks WHERE profile_id=?1 AND kind=?2")?.query_row(params![who.profile, k], |r| r.get(0))?);
        all.truncate(limit);
        Ok(PairsNext { pairs: shown(&a, c, &who, q.kind, &all)?, total, picked })
    })?))).await
}
/// These with what is needed to show them, in the same order. One that is gone is left out.
fn shown(a: &App, c: &Connection, who: &Who, kind: PickKind, all: &[(i64, i64, Option<i64>)]) -> Result<Vec<Pair>> {
    let k = kind.word();
    let mut of: Vec<[Vec<i64>; 2]> = vec![];
    for (l, r, _) in all { of.push([examples(a, c, who, kind, *l, *r)?, examples(a, c, who, kind, *r, *l)?]); }
    let ids: Vec<i64> = of.iter().flatten().flatten().copied().chain(all.iter().filter_map(|p| p.2)).collect::<HashSet<_>>().into_iter().collect();
    let cards: HashMap<i64, Card> = scenes::cards(a, c, who, &ids)?.into_iter().map(|c| (c.id, c)).collect();
    let side = |id: i64, scenes: &[i64]| -> Result<Option<PairSide>> {
        Ok(c.prepare_cached(&format!("SELECT name,picture FROM {k}s WHERE id=?1"))?.query_row([id], |r| Ok(PairSide { id, name: r.get(0)?, picture: r.get(1)?, scenes: scenes.iter().filter_map(|s| cards.get(s).cloned()).collect() })).optional()?)
    };
    let mut pairs = vec![];
    for ((l, r, s), [ls, rs]) in all.iter().zip(&of) {
        if let (Some(left), Some(right)) = (side(*l, ls)?, side(*r, rs)?) { pairs.push(Pair { left, right, scene: s.and_then(|s| cards.get(&s).cloned()) }); }
    }
    Ok(pairs)
}
/// Scenes that show what this one is like: those without the other first. Of a performer those with few others in them, else those rated best.
fn examples(a: &App, c: &Connection, who: &Who, kind: PickKind, id: i64, other: i64) -> Result<Vec<i64>> {
    let (from, both, first) = match kind {
        PickKind::Studio => ("scenes s WHERE s.studio_id=?1", "s.studio_id=?2", "NULL"),
        PickKind::Performer => ("scene_performers x JOIN scenes s ON s.id=x.scene_id WHERE x.performer_id=?1", "EXISTS(SELECT 1 FROM scene_performers y WHERE y.scene_id=s.id AND y.performer_id=?2)", "(SELECT count(*) FROM scene_performers y WHERE y.scene_id=s.id)"),
        PickKind::Tag => ("scene_tags x JOIN scenes s ON s.id=x.scene_id WHERE x.tag_id=?1", "EXISTS(SELECT 1 FROM scene_tags y WHERE y.scene_id=s.id AND y.tag_id=?2)", "NULL"),
    };
    let all: Vec<i64> = c.prepare_cached(&format!("SELECT s.id FROM {from} AND s.cover IS NOT NULL AND EXISTS(SELECT 1 FROM files f WHERE f.id=s.file_id AND f.missing_since IS NULL)
        ORDER BY {both},{first},(SELECT rating FROM ratings WHERE profile_id=?3 AND kind='scene' AND item=s.id) DESC,s.id DESC LIMIT 200"))?.query_map([id, other, who.profile], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(all.into_iter().filter(|s| a.index.can_see(&who.viewer, *s)).take(SCENES).collect())
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"kind": "performer", "pairs": [[1, 2]]}))]
struct ShowPairs { kind: PickKind, /** The ids of the left and the right one, up to 20 */ pairs: Vec<[i64; 2]> }
/// What is needed to show pairs that the page chose itself
///
/// In the order they were asked for. A pair with something I can't see is left out.
#[utoipa::path(post, path = "/me/pairs/show", tag = "Me", request_body = ShowPairs, responses((status = 200, body = Vec<Pair>)))]
async fn show(State(a): S, who: Who, Json(b): Json<ShowPairs>) -> R<Json<Vec<Pair>>> {
    if b.pairs.len() > 20 || b.pairs.iter().any(|p| p[0] == p[1]) { return Err(Problem::field("pairs", "Up to 20, each of two different ones")); }
    blocking(move || Ok(Json(a.db.read(|c| {
        let known = a.index.known(c, &who.viewer, b.kind.names(), &b.pairs.iter().flatten().copied().collect());
        let all: Vec<_> = b.pairs.iter().filter(|p| p.iter().all(|i| known.contains(i))).map(|p| (p[0], p[1], None)).collect();
        shown(&a, c, &who, b.kind, &all)
    })?))).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"kind": "performer", "favorite": true, "scenes": 3}))]
struct ChooseFrom {
    kind: PickKind,
    /** Only my favourites, or with `false` only those that aren't */ #[serde(default)] favorite: Option<bool>,
    /** Only those with a rating of mine, or with `false` only those without */ #[serde(default)] rated: Option<bool>,
    /** Only those with this many scenes I can see, or more */ #[serde(default)] scenes: Option<u64>,
    /** For performers: only those that this lists too, as for `/performers/query` */ #[serde(default)] performers: Option<PeopleQuery>,
}
/// One that can be asked about
#[derive(Serialize, ToSchema)]
struct Choosable { id: i64, name: String, /** For `/pictures/{hash}` */ picture: Option<String>, /** That I can see */ scenes: u64, favorite: bool, /** Mine */ rating: Option<i64> }
#[derive(Serialize, ToSchema)]
struct ChoicesFrom { /** Most scenes first */ all: Vec<Choosable>, /** Every two I picked between: the lower id, the other one, and the id of who I picked last, or 0 for both the same */ met: Vec<[i64; 3]>, /** Every two that are put off */ later: Vec<[i64; 2]> }
/// Everyone I can be asked about, so that a page can choose who meets whom
///
/// Those I can see a scene of, and that fit all that is asked. With what I picked between already.
#[utoipa::path(post, path = "/me/pairs/from", tag = "Me", request_body = ChooseFrom, responses((status = 200, body = ChoicesFrom)))]
async fn from(State(a): S, who: Who, Json(b): Json<ChooseFrom>) -> R<Json<ChoicesFrom>> {
    if b.performers.is_some() && b.kind != PickKind::Performer { return Err(Problem::field("performers", "Only for performers")); }
    blocking(move || {
        let k = b.kind.word();
        let people = if b.kind == PickKind::Performer { crate::performers::listed(&a, &who, b.performers.unwrap_or_default())? } else { vec![] };
        Ok(Json(a.db.read(|c| {
            let rows: Vec<(i64, String, Option<String>, u64)> = match b.kind {
                PickKind::Performer => people.into_iter().map(|p| (p.id, p.name, p.picture, p.scenes)).collect(),
                PickKind::Studio => a.index.studios(c, &who.viewer)?.into_iter().map(|s| (s.id, s.name, s.picture, s.own)).collect(),
                PickKind::Tag => a.index.tags(c, &who.viewer).into_iter().map(|t| (t.0, t.1, t.2, t.3)).collect(),
            };
            let ratings: HashMap<i64, i64> = c.prepare_cached("SELECT item,rating FROM ratings WHERE profile_id=?1 AND kind=?2")?.query_map(params![who.profile, k], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            let loved: HashSet<i64> = c.prepare_cached("SELECT item FROM favorites WHERE profile_id=?1 AND kind=?2")?.query_map(params![who.profile, k], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let least = b.scenes.unwrap_or(1).max(1);
            let mut all: Vec<Choosable> = rows.into_iter().map(|(id, name, picture, scenes)| Choosable { id, name, picture, scenes, favorite: loved.contains(&id), rating: ratings.get(&id).copied() })
                .filter(|x| x.scenes >= least && b.favorite.is_none_or(|w| w == x.favorite) && b.rated.is_none_or(|w| w == x.rating.is_some())).collect();
            all.sort_by(|x, y| y.scenes.cmp(&x.scenes).then(x.id.cmp(&y.id)));
            let mut met: std::collections::BTreeMap<(i64, i64), i64> = Default::default();
            for x in c.prepare_cached("SELECT left_id,right_id,CASE says WHEN 'left' THEN left_id WHEN 'right' THEN right_id ELSE 0 END FROM picks WHERE profile_id=?1 AND kind=?2 ORDER BY at,id")?.query_map(params![who.profile, k], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get(2)?)))? {
                let (l, r, w) = x?; met.insert((l.min(r), l.max(r)), w);
            }
            let later = c.prepare_cached("SELECT one,other FROM pairs_later WHERE profile_id=?1 AND kind=?2 AND until>?3")?.query_map(params![who.profile, k, now()], |r| Ok([r.get(0)?, r.get(1)?]))?.collect::<rusqlite::Result<_>>()?;
            Ok(ChoicesFrom { all, met: met.into_iter().map(|((a, b), w)| [a, b, w]).collect(), later })
        })?))
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"kind": "performer", "left": 1, "right": 2}))]
struct NotNow { kind: PickKind, left: i64, right: i64, /** Ask it again after all */ #[serde(default)] back: bool }
/// Not now: these two aren't asked for 30 days. It is no pick, and no plugin gets to know
#[utoipa::path(post, path = "/me/pairs/skip", tag = "Me", request_body = NotNow, responses((status = 204, description = "Put off, or back")))]
async fn later(State(a): S, who: Who, Json(b): Json<NotNow>) -> R<StatusCode> {
    if b.left == b.right { return Err(Problem::field("right", "They are the same")); }
    blocking(move || {
        found(a.db.read(|c| Ok([b.left, b.right].iter().all(|i| a.index.name(c, &who.viewer, b.kind.names(), *i).is_some())))?.then_some(()))?;
        let (one, other) = (b.left.min(b.right), b.left.max(b.right));
        a.db.write(|c| Ok(if b.back { c.execute("DELETE FROM pairs_later WHERE profile_id=?1 AND kind=?2 AND one=?3 AND other=?4", params![who.profile, b.kind.word(), one, other])? }
            else { c.execute("INSERT OR REPLACE INTO pairs_later VALUES(?1,?2,?3,?4,?5)", params![who.profile, b.kind.word(), one, other, now() + LATER])? }))?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}
