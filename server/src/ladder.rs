//! Where everyone stands by someone's picks, best first, and ratings made of that when they ask for it (docs/v1/plugin-picks.md).
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::db::now;
use crate::picks::PickKind;
use crate::problem::{Json, Problem, Query, R};
use crate::{App, stash_sync};
use anyhow::Result;
use axum::extract::State;
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

/// The best gets 10 out of 10, the last 2, and the others go evenly between.
const TOP: f64 = 100.0;
const BOTTOM: f64 = 20.0;
/// From this many picks someone has a place, and ratings follow by themselves once this many have one: with fewer each pick would move them a lot.
const PLACED: u32 = 3;
const ENOUGH: usize = 10;
/// Results shown for each.
const LAST: usize = 10;

pub fn routes() -> OpenApiRouter<std::sync::Arc<App>> { OpenApiRouter::new().routes(routes!(ladder)).routes(routes!(record)).routes(routes!(plan, rate, unrate)).routes(routes!(follows)) }

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
struct LadderOf { /** Whose ladder */ kind: PickKind }
/// One place on the ladder
#[derive(Serialize, ToSchema)]
struct LadderRung { id: i64, name: String, /** For `/pictures/{hash}` */ picture: Option<String>, won: u32, lost: u32, same: u32, /** The latest results, the newest last: `w`, `l` or `s` for the same */ #[schema(example = "wwls")] last: String, /** Mine */ rating: Option<i64>, /** One of my favourites */ favorite: bool, /** Tournaments won. A final that ended the same counts for both */ cups: u32 }
#[derive(Serialize, ToSchema)]
struct Ladder { /** Best first */ rungs: Vec<LadderRung>, /** How many there are to place in all */ of: usize, /** How many have a rating that was set from here */ rated: usize, /** Ratings follow after each pick */ follows: bool }

/// Where everyone stands by my picks
///
/// All picks count at once: winning from someone high counts for more than from someone low, and those with few picks stay near the middle.
#[utoipa::path(get, path = "/me/ladder", tag = "Me", params(LadderOf), responses((status = 200, body = Ladder)))]
async fn ladder(State(a): S, who: Who, Query(q): Query<LadderOf>) -> R<Json<Ladder>> {
    blocking(move || Ok(Json(a.db.read(|c| {
        let (rungs, k) = (rungs(&a, c, &who, q.kind)?, q.kind.word());
        let from = match q.kind { PickKind::Studio => "SELECT DISTINCT studio_id FROM scenes WHERE studio_id IS NOT NULL".into(), _ => format!("SELECT DISTINCT {k}_id FROM scene_{k}s") };
        let all: HashSet<i64> = c.prepare_cached(&from)?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let of = if !who.viewer.sees_all() { a.index.known(c, &who.viewer, q.kind.names(), &all).len() } else { all.len() };
        let ours = ours(c, who.profile, q.kind)?;
        let rated = rungs.iter().filter(|r| r.rating.is_some() && ours.get(&r.id).map(|o| o.1) == r.rating).count();
        Ok(Ladder { of: of.max(rungs.len()), rungs, rated, follows: is_on(c, who.profile, q.kind)? })
    })?))).await
}

/// Everyone with a pick whom the person can see, best first.
fn rungs(a: &App, c: &Connection, who: &Who, kind: PickKind) -> Result<Vec<LadderRung>> {
    let k = kind.word();
    let mut cups: HashMap<i64, u32> = HashMap::new();
    for x in c.prepare_cached("SELECT left_id,right_id,says FROM picks WHERE profile_id=?1 AND kind=?2 AND cup IS NOT NULL")?.query_map(params![who.profile, k], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))? {
        let (l, r, says) = x?;
        if says != "right" { *cups.entry(l).or_default() += 1; }
        if says != "left" { *cups.entry(r).or_default() += 1; }
    }
    let picks: Vec<(i64, i64, f64)> = c.prepare_cached("SELECT left_id,right_id,CASE says WHEN 'left' THEN 1.0 WHEN 'right' THEN 0.0 ELSE 0.5 END FROM picks WHERE profile_id=?1 AND kind=?2 ORDER BY at,id")?
        .query_map(params![who.profile, k], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    let at = strengths(&picks);
    let mut results: HashMap<i64, (u32, u32, u32, String)> = HashMap::new();
    for (l, r, s) in &picks {
        for (id, s) in [(l, *s), (r, 1.0 - s)] {
            let e = results.entry(*id).or_default();
            e.3.push(if s == 1.0 { e.0 += 1; 'w' } else if s == 0.0 { e.1 += 1; 'l' } else { e.2 += 1; 's' });
        }
    }
    let ids: HashSet<i64> = at.keys().copied().collect();
    let seen = if !who.viewer.sees_all() { a.index.known(c, &who.viewer, kind.names(), &ids) } else { ids };
    let mut q = c.prepare_cached(&format!("SELECT x.name,x.picture,r.rating,EXISTS(SELECT 1 FROM favorites f WHERE f.profile_id=?2 AND f.kind=?3 AND f.item=x.id) FROM {k}s x LEFT JOIN ratings r ON r.profile_id=?2 AND r.kind=?3 AND r.item=x.id WHERE x.id=?1"))?;
    let mut all = vec![];
    for id in seen {
        let Some((won, lost, same, last)) = results.remove(&id) else { continue };
        let last = last[last.len().saturating_sub(LAST)..].to_string();
        if let Some(r) = q.query_row(params![id, who.profile, k], |r| Ok(LadderRung { id, name: r.get(0)?, picture: r.get(1)?, won, lost, same, last, rating: r.get(2)?, favorite: r.get(3)?, cups: cups.get(&id).copied().unwrap_or(0) })).optional()? { all.push(r); }
    }
    all.sort_by(|x, y| at[&y.id].total_cmp(&at[&x.id]).then(y.won.cmp(&x.won)).then(x.lost.cmp(&y.lost)).then(x.id.cmp(&y.id)));
    Ok(all)
}
#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
struct RecordOf { /** Whose ladder */ kind: PickKind, id: i64 }
/// Someone they were picked against
#[derive(Serialize, ToSchema)]
struct Met { id: i64, name: String, /** For `/pictures/{hash}` */ picture: Option<String>, /** How often the one asked about won */ won: u32, lost: u32, same: u32 }
/// Everyone one was picked against, and how that went
///
/// Who they met most comes first. Those I can't see now are left out.
#[utoipa::path(get, path = "/me/ladder/record", tag = "Me", params(RecordOf), responses((status = 200, body = Vec<Met>)))]
async fn record(State(a): S, who: Who, Query(q): Query<RecordOf>) -> R<Json<Vec<Met>>> {
    blocking(move || {
        let all = a.db.read(|c| {
            let k = q.kind.word();
            if a.index.name(c, &who.viewer, q.kind.names(), q.id).is_none() { return Ok(None) }
            let mut of: std::collections::BTreeMap<i64, (u32, u32, u32)> = Default::default();
            for x in c.prepare_cached("SELECT CASE WHEN left_id=?3 THEN right_id ELSE left_id END,CASE WHEN says='tie' THEN 0 WHEN (says='left')=(left_id=?3) THEN 1 ELSE -1 END FROM picks WHERE profile_id=?1 AND kind=?2 AND ?3 IN (left_id,right_id)")?.query_map(params![who.profile, k, q.id], |r| Ok((r.get(0)?, r.get::<_, i64>(1)?)))? {
                let (other, won) = x?;
                let e = of.entry(other).or_default();
                match won { 1 => e.0 += 1, 0 => e.2 += 1, _ => e.1 += 1 }
            }
            let known = a.index.known(c, &who.viewer, q.kind.names(), &of.keys().copied().collect());
            let mut one = c.prepare_cached(&format!("SELECT name,picture FROM {k}s WHERE id=?1"))?;
            let mut all = vec![];
            for (id, (won, lost, same)) in of { if known.contains(&id) && let Some(m) = one.query_row([id], |r| Ok(Met { id, name: r.get(0)?, picture: r.get(1)?, won, lost, same })).optional()? { all.push(m); } }
            all.sort_by_key(|m| std::cmp::Reverse(m.won + m.lost + m.same));
            Ok(Some(all))
        })?;
        Ok(Json(crate::api::found(all)?))
    }).await
}
/// How strong each is, so that the one stronger by 1 is expected to win 73 of 100 (Bradley and Terry). Each is pulled to 0 a little: nobody is far
/// up after one pick, and two groups that never met can still be put in one order. One top, so going through them again and again gets there.
fn strengths(picks: &[(i64, i64, f64)]) -> HashMap<i64, f64> {
    let mut of: std::collections::BTreeMap<i64, Vec<(i64, f64)>> = Default::default();
    for (l, r, s) in picks { of.entry(*l).or_default().push((*r, *s)); of.entry(*r).or_default().push((*l, 1.0 - s)); }
    let mut at: HashMap<i64, f64> = of.keys().map(|i| (*i, 0.0)).collect();
    for _ in 0..200 {
        let mut most = 0f64;
        for (id, met) in &of {
            let me = at[id];
            let (mut up, mut bend) = (-me, 1.0);
            for (other, won) in met { let p = 1.0 / (1.0 + (at[other] - me).exp()); up += won - p; bend += p * (1.0 - p); }
            at.insert(*id, me + up / bend); most = most.max((up / bend).abs());
        }
        if most < 1e-6 { break; }
    }
    at
}
/// The rating from before and the one set from the ladder, of each.
fn ours(c: &Connection, person: i64, kind: PickKind) -> Result<HashMap<i64, (Option<i64>, i64)>> {
    Ok(c.prepare_cached("SELECT item,before,rating FROM picks_rated WHERE profile_id=?1 AND kind=?2 AND own=0")?.query_map(params![person, kind.word()], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?)
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
struct RatingsAsk { /** Whose ladder */ kind: PickKind, /** Only those with this many picks or more; 1 if left out */ least: Option<u32>, /** Also change ratings that weren't set from here */ #[serde(default)] all: bool }
/// A rating that would change
#[derive(Serialize, ToSchema)]
struct LadderRating { id: i64, name: String, /** From 1 */ place: usize, now: Option<i64>, rating: i64 }
#[derive(Serialize, ToSchema)]
struct LadderRatings { changes: Vec<LadderRating>, /** How many keep a rating that wasn't set from here */ kept: usize, /** How many have too few picks */ few: usize, /** Ratings go on to Stash with the next sync */ to_stash: bool }

/// Which ratings my ladder would give
///
/// The first gets 100, the last 20, and the others go evenly between. Nothing is changed: `POST` the ones to set.
#[utoipa::path(get, path = "/me/ladder/ratings", tag = "Me", params(RatingsAsk), responses((status = 200, body = LadderRatings)))]
async fn plan(State(a): S, who: Who, Query(q): Query<RatingsAsk>) -> R<Json<LadderRatings>> {
    blocking(move || {
        let (all, ours) = a.db.read(|c| Ok((rungs(&a, c, &who, q.kind)?, ours(c, who.profile, q.kind)?)))?;
        let total = all.len();
        let on: Vec<LadderRung> = all.into_iter().filter(|r| r.won + r.lost + r.same >= q.least.unwrap_or(1)).collect();
        let (n, mut kept, mut changes) = (on.len(), 0, vec![]);
        for (i, r) in on.into_iter().enumerate() {
            let rating = rating_at(i, n);
            if r.rating == Some(rating) { continue; }
            if !q.all && r.rating.is_some() && ours.get(&r.id).map(|o| o.1) != r.rating { kept += 1; continue; }
            changes.push(LadderRating { id: r.id, name: r.name, place: i + 1, now: r.rating, rating });
        }
        Ok(Json(LadderRatings { changes, kept, few: total - n, to_stash: to_stash(&a, who.profile)? }))
    }).await
}
fn to_stash(a: &App, person: i64) -> Result<bool> {
    let Some(s) = a.db.setting::<crate::stash_live::Saved>("stash")? else { return Ok(false) };
    Ok(s.left.is_none() && s.sync.on && s.send.on && s.address.is_some() && stash_sync::owner(a, &s).is_ok_and(|o| o == person))
}

fn rating_at(i: usize, of: usize) -> i64 { if of < 2 { TOP as i64 } else { (TOP - (TOP - BOTTOM) * i as f64 / (of - 1) as f64).round() as i64 } }
/// Sets one from the ladder. Set from here before and still that: the one from before stays the one to go back to.
fn put(c: &Connection, person: i64, kind: &str, id: i64, is: Option<i64>, rating: i64) -> Result<()> {
    c.prepare_cached("INSERT INTO picks_rated(profile_id,kind,item,before,rating,at) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT DO UPDATE SET before=CASE WHEN rating IS excluded.before THEN before ELSE excluded.before END,rating=excluded.rating,at=excluded.at,own=0")?
        .execute(params![person, kind, id, is, rating, now()])?;
    c.prepare_cached("INSERT INTO ratings VALUES(?1,?2,?3,?4) ON CONFLICT DO UPDATE SET rating=excluded.rating")?.execute(params![person, kind, id, rating])?;
    Ok(())
}
/// Someone rated it themselves, or took the rating away. The ladder leaves that as it is.
pub fn by_hand(c: &Connection, (person, kind, id, rating): (i64, &str, i64, Option<i64>)) -> Result<()> {
    if kind == "scene" { return Ok(()) }
    c.prepare_cached("INSERT INTO picks_rated VALUES(?1,?2,?3,?4,coalesce(?4,0),?5,1) ON CONFLICT DO UPDATE SET before=excluded.before,rating=excluded.rating,at=excluded.at,own=iif(own=1,1,2)")?.execute(params![person, kind, id, rating, now()])?;
    Ok(())
}
/// Whether ratings follow by themselves. They do until someone turns it off, for each kind.
fn is_on(c: &Connection, person: i64, kind: PickKind) -> Result<bool> {
    Ok(!c.prepare_cached("SELECT EXISTS(SELECT 1 FROM profiles p,json_each(p.settings,'$.ladder_off') j WHERE p.id=?1 AND j.value=?2)")?.query_row(params![person, kind.word()], |r| r.get::<_, bool>(0))?)
}
fn turn(c: &Connection, person: i64, kind: PickKind, on: bool) -> Result<()> {
    let mut off: Vec<String> = c.prepare("SELECT j.value FROM profiles p,json_each(p.settings,'$.ladder_off') j WHERE p.id=?1 AND j.value<>?2")?.query_map(params![person, kind.word()], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    if !on { off.push(kind.word().into()); }
    c.execute("UPDATE profiles SET settings=json_set(settings,'$.ladder_off',json(?2)) WHERE id=?1", params![person, serde_json::to_string(&off)?])?;
    Ok(())
}
/// Ratings follow the ladder after a pick, or after one between `undone` was taken back. The pick is kept whether this works or not.
pub fn follow(a: &App, who: &Who, kind: PickKind, undone: &[i64]) { if let Err(e) = follow_now(a, who, kind, undone) { tracing::warn!("Ratings didn't follow a pick: {e:#}"); } }
fn follow_now(a: &App, who: &Who, kind: PickKind, undone: &[i64]) -> Result<()> {
    let k = kind.word();
    let Some((placed, ours, own)) = a.db.read(|c| {
        if !is_on(c, who.profile, kind)? { return Ok(None) }
        let placed: Vec<LadderRung> = rungs(a, c, who, kind)?.into_iter().filter(|r| r.won + r.lost + r.same >= PLACED).collect();
        let own: HashSet<i64> = c.prepare_cached("SELECT item FROM picks_rated WHERE profile_id=?1 AND kind=?2 AND own<>0")?.query_map(params![who.profile, k], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(Some((placed, ours(c, who.profile, kind)?, own)))
    })? else { return Ok(()) };
    // Someone who has no place any more, as the pick that gave it was taken back, gets the rating from before.
    let back: Vec<i64> = undone.iter().copied().filter(|i| ours.contains_key(i) && !placed.iter().any(|r| r.id == *i)).collect();
    let mut set = vec![];
    if placed.len() >= ENOUGH {
        for (i, r) in placed.iter().enumerate() {
            let rating = rating_at(i, placed.len());
            // Changed elsewhere since, such as in Stash: that counts as by hand.
            if own.contains(&r.id) || r.rating == Some(rating) || ours.get(&r.id).is_some_and(|o| Some(o.1) != r.rating) { continue; }
            set.push((r.id, r.rating, rating));
        }
    }
    if set.is_empty() && back.is_empty() { return Ok(()) }
    a.db.write(|c| {
        let mut is = c.prepare_cached("SELECT rating FROM ratings WHERE profile_id=?1 AND kind=?2 AND item=?3")?;
        let mut is = |id: i64| is.query_row(params![who.profile, k, id], |r| r.get::<_, i64>(0)).optional();
        for (id, was, rating) in &set { if is(*id)? == *was { put(c, who.profile, k, *id, *was, *rating)?; } }
        for id in &back {
            let (before, rating) = ours[id];
            if is(*id)? != Some(rating) { continue; }
            match before {
                Some(b) => c.execute("UPDATE ratings SET rating=?4 WHERE profile_id=?1 AND kind=?2 AND item=?3", params![who.profile, k, id, b])?,
                None => c.execute("DELETE FROM ratings WHERE profile_id=?1 AND kind=?2 AND item=?3", params![who.profile, k, id])?,
            };
            c.execute("DELETE FROM picks_rated WHERE profile_id=?1 AND kind=?2 AND item=?3 AND own=0", params![who.profile, k, id])?;
        }
        Ok(())
    })?;
    if kind == PickKind::Performer { a.mine_moved(who.profile); }
    Ok(())
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"kind": "performer", "on": true}))]
struct Follows { kind: PickKind, on: bool }
/// Let ratings follow my ladder, or not
///
/// On until it is turned off. After each pick everyone with three picks or more is rated by their place, once ten have one. A rating given by hand
/// from then on stays. Turning it on sets them at once, and turning it off leaves them as they are.
#[utoipa::path(put, path = "/me/ladder/follow", tag = "Me", request_body = Follows, responses((status = 204, description = "Changed")))]
async fn follows(State(a): S, who: Who, Json(b): Json<Follows>) -> R<StatusCode> {
    blocking(move || { a.db.write(|c| turn(c, who.profile, b.kind, b.on))?; if b.on { follow_now(&a, &who, b.kind, &[])?; } Ok(StatusCode::NO_CONTENT) }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct SetRating { id: i64, /** What it was when it was shown. If it isn't that any more, nothing is changed */ now: Option<i64>, #[schema(minimum = 1, maximum = 100)] rating: i64 }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"kind": "performer", "changes": [{"id": 1, "now": null, "rating": 100}]}))]
struct SetRatings { kind: PickKind, changes: Vec<SetRating> }
/// Set ratings from my ladder
///
/// All of them or none. What they were is kept, so that `DELETE` can put them back.
#[utoipa::path(post, path = "/me/ladder/ratings", tag = "Me", request_body = SetRatings, responses((status = 204, description = "Set"), (status = 409, description = "One was changed meanwhile")))]
async fn rate(State(a): S, who: Who, Json(b): Json<SetRatings>) -> R<StatusCode> {
    if b.changes.iter().any(|x| !(1..=100).contains(&x.rating)) { return Err(Problem::field("rating", "A rating is 1 to 100")); }
    blocking(move || {
        let k = b.kind.word();
        a.db.write(|c| {
            let on: HashSet<i64> = rungs(&a, c, &who, b.kind)?.into_iter().map(|r| r.id).collect();
            let mut had = HashSet::new();
            for x in &b.changes {
                if !on.contains(&x.id) || !had.insert(x.id) { return Err(Problem::not_found().into()); }
                let is: Option<i64> = c.prepare_cached("SELECT rating FROM ratings WHERE profile_id=?1 AND kind=?2 AND item=?3")?.query_row(params![who.profile, k, x.id], |r| r.get(0)).optional()?;
                if is != x.now { return Err(Problem::new(StatusCode::CONFLICT, "changed", "A rating was changed meanwhile. Look at the changes again").into()); }
                put(c, who.profile, k, x.id, is, x.rating)?;
            }
            Ok(())
        })?;
        if b.kind == PickKind::Performer { a.mine_moved(who.profile); }
        Ok(StatusCode::NO_CONTENT)
    }).await
}
#[derive(Serialize, ToSchema)]
struct RatingsBack { /** As they were before */ back: usize, /** Changed since, so they stay */ kept: usize }
/// Put the ratings from before my ladder back
///
/// They stay so: ratings don't follow this ladder by themselves any more until that is turned on again.
#[utoipa::path(delete, path = "/me/ladder/ratings", tag = "Me", params(LadderOf), responses((status = 200, body = RatingsBack)))]
async fn unrate(State(a): S, who: Who, Query(q): Query<LadderOf>) -> R<Json<RatingsBack>> {
    blocking(move || {
        let k = q.kind.word();
        let r = a.db.write(|c| {
            let still = "own=0 AND EXISTS(SELECT 1 FROM ratings r WHERE r.profile_id=o.profile_id AND r.kind=o.kind AND r.item=o.item AND r.rating=o.rating)";
            let all: Vec<(i64, Option<i64>, bool)> = c.prepare_cached(&format!("SELECT item,before,{still} FROM picks_rated o WHERE profile_id=?1 AND kind=?2 AND own<>1"))?.query_map(params![who.profile, k], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
            for (item, before, _) in all.iter().filter(|x| x.2) {
                match before {
                    Some(b) => c.execute("UPDATE ratings SET rating=?4 WHERE profile_id=?1 AND kind=?2 AND item=?3", params![who.profile, k, item, b])?,
                    None => c.execute("DELETE FROM ratings WHERE profile_id=?1 AND kind=?2 AND item=?3", params![who.profile, k, item])?,
                };
            }
            c.execute("DELETE FROM picks_rated WHERE profile_id=?1 AND kind=?2 AND own=0", params![who.profile, k])?;
            c.execute("UPDATE picks_rated SET own=1 WHERE profile_id=?1 AND kind=?2 AND own=2", params![who.profile, k])?;
            turn(c, who.profile, q.kind, false)?;
            let back = all.iter().filter(|x| x.2).count();
            Ok(RatingsBack { back, kept: all.len() - back })
        })?;
        if q.kind == PickKind::Performer { a.mine_moved(who.profile); }
        Ok(Json(r))
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stronger_ones_come_first_and_few_picks_stay_near_the_middle() {
        let s = strengths(&[(1, 2, 1.0), (2, 3, 1.0), (1, 3, 1.0), (4, 5, 0.5)]);
        assert!(s[&1] > s[&2] && s[&2] > s[&3] && s[&2].abs() < 1e-3 && s[&4].abs() < 1e-3 && s[&1] < 1.5, "{s:?}");
        // Winning from the best counts for more than from the last.
        let from = |other| { let mut p = vec![(1, 2, 1.0), (1, 3, 1.0), (2, 3, 1.0)]; p.push((9, other, 1.0)); strengths(&p)[&9] };
        assert!(from(1) > from(3));
        assert!(strengths(&[]).is_empty());
    }
}
