//! For you: scenes a person hasn't watched, in the order they may like them, each with its reasons. This is Alcova's own
//! plain order, from favourites and ratings. A plugin that ranks (docs/v1/plugin-split.md) can later take its place.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::problem::{Json, Query, R};
use crate::scenes::{Card, Ref, cards};
use crate::{App, index::Viewer};
use anyhow::Result;
use axum::extract::State;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, atomic::Ordering::Relaxed};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

/// The list ends here: further down, the order says little.
const MOST: usize = 500;
/// Reasons shown with a scene.
const REASONS: usize = 3;

/// Why a scene is in the list. Clients write the sentence, so it is in their language and links to the item.
#[derive(Serialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum SuggestedFor { FavoritePerformer, RatedPerformer, FavoriteStudio, RatedStudio, FavoriteTag, RatedTag }
#[derive(Serialize, ToSchema, Clone)]
pub struct SuggestionReason { pub why: SuggestedFor, /** The performer, studio or tag it is about */ pub item: Ref, /** Your rating of it */ pub rating: Option<i64> }
#[derive(Serialize, ToSchema)]
pub struct Suggestion { pub scene: Card, /** The strongest first. None for a scene that is only here because it is new to you */ pub reasons: Vec<SuggestionReason> }
#[derive(Serialize, ToSchema)]
struct Suggestions { total: usize, offset: usize, /** Another one means another order: parts read before don't fit this one */ revision: u32, items: Vec<Suggestion> }
#[derive(Deserialize, IntoParams)]
struct Part { #[serde(default)] offset: usize, /** At most 100 */ #[serde(default = "few")] limit: usize }
fn few() -> usize { 40 }

/// One person's order as it was worked out, with what it was made from.
pub struct Ranked { key: (Viewer, u64, u64), points: Vec<Point>, /** Each scene with what counted for it, as places in `points` */ scenes: Vec<(i64, Vec<usize>)>, /** The same for the same order */ revision: u32 }
/// The order as it is now. Working it out takes a while in a large library, so it is kept until it can differ.
fn ranked(a: &App, c: &Connection, who: &Viewer) -> Result<Arc<Ranked>> {
    // Read before the points, so a change meanwhile makes it older, never newer, than it says.
    let key = (who.clone(), a.revision.load(Relaxed), a.mine_revision(who.person));
    let points = points(c, who.person)?;
    if let Some(r) = a.for_you.lock().unwrap().get(&who.person) && r.key == key && r.points == points { return Ok(r.clone()) }
    let scenes = order(a, c, who, &points)?;
    let revision = mark(scenes.iter().map(|s| s.0));
    let r = Arc::new(Ranked { key, points, scenes, revision });
    a.for_you.lock().unwrap().insert(who.person, r.clone());
    Ok(r)
}

fn mark(ids: impl Iterator<Item = i64>) -> u32 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    ids.for_each(|i| i.hash(&mut h));
    h.finish() as u32
}

/// What counts for a scene: a favourite performer most, a rating as far as it is from the middle, a studio less, a tag least.
#[derive(PartialEq)]
pub struct Point { kind: String, item: i64, favorite: bool, rating: Option<i64>, points: f64 }
/// Everything the person said about performers, studios and tags, each with what it adds to a scene.
fn points(c: &Connection, person: i64) -> Result<Vec<Point>> {
    let mut all: HashMap<(String, i64), (bool, Option<i64>)> = HashMap::new();
    for r in c.prepare_cached("SELECT kind,item FROM favorites WHERE person_id=?1 AND kind IN ('performer','studio','tag')")?.query_map([person], |r| Ok((r.get(0)?, r.get(1)?)))? { all.entry(r?).or_default().0 = true; }
    for r in c.prepare_cached("SELECT kind,item,rating FROM ratings WHERE person_id=?1 AND kind IN ('performer','studio','tag')")?.query_map([person], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))? { let (k, v) = r?; all.entry(k).or_default().1 = Some(v); }
    let mut all: Vec<Point> = all.into_iter().map(|((kind, item), (favorite, rating))| {
        let weight = match kind.as_str() { "performer" => 1.0, "studio" => 0.5, _ => 0.35 };
        let points = weight * (if favorite { 3.0 } else { 0.0 } + rating.map_or(0.0, |r| (r - 50) as f64 / 25.0));
        Point { kind, item, favorite, rating, points }
    }).filter(|p| p.points != 0.0).collect();
    all.sort_by(|x, y| x.kind.cmp(&y.kind).then(x.item.cmp(&y.item)));
    Ok(all)
}

/// The scenes in order, each with what counted for it.
fn order(a: &App, c: &Connection, who: &Viewer, points: &[Point]) -> Result<Vec<(i64, Vec<usize>)>> {
    let mut found: HashMap<i64, (f64, Vec<usize>)> = HashMap::new();
    for (i, p) in points.iter().enumerate() {
        let sql = match p.kind.as_str() { "performer" => "SELECT scene_id FROM scene_performers WHERE performer_id=?1", "studio" => "SELECT id FROM scenes WHERE studio_id=?1", _ => "SELECT scene_id FROM scene_tags WHERE tag_id=?1" };
        for s in c.prepare_cached(sql)?.query_map([p.item], |r| r.get(0))? { let e = found.entry(s?).or_default(); e.0 += p.points; e.1.push(i); }
    }
    // Watched ones aren't new. Those without a file can't be played.
    let watched: std::collections::HashSet<i64> = c.prepare_cached("SELECT DISTINCT scene_id FROM history WHERE person_id=?1 AND what='play'")?.query_map([who.person], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut newest = c.prepare_cached("SELECT s.id FROM scenes s JOIN files f ON f.id=s.file_id WHERE f.missing_since IS NULL ORDER BY s.created_at DESC,s.id DESC")?;
    let there: Vec<i64> = newest.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut all: Vec<(i64, f64, Vec<usize>)> = a.index.seen(who, there).into_iter().filter(|s| !watched.contains(s)).map(|s| { let (n, why) = found.remove(&s).unwrap_or_default(); (s, n, why) }).collect();
    // The sort keeps the newest first among equals. Those that count against the person's taste come last.
    all.sort_by(|x, y| y.1.total_cmp(&x.1));
    all.truncate(MOST);
    Ok(all.into_iter().map(|(s, _, why)| (s, why)).collect())
}

/// Scenes you haven't watched, best first, with reasons
///
/// The order comes from your own favourites and ratings of performers, studios and tags. Scenes nothing is known about
/// follow, the newest first. Nobody else sees your list.
#[utoipa::path(get, path = "/me/for-you", tag = "Me", params(Part), responses((status = 200, body = Suggestions)))]
async fn for_you(State(a): S, who: Who, Query(p): Query<Part>) -> R<Json<Suggestions>> {
    blocking(move || a.db.read(|c| {
        let r = ranked(&a, c, &who.viewer)?;
        let (points, all) = (&r.points, &r.scenes);
        let part: Vec<_> = all.iter().skip(p.offset).take(p.limit.min(100)).collect();
        let mut shown: HashMap<i64, Card> = cards(&a, c, &who, &part.iter().map(|x| x.0).collect::<Vec<_>>())?.into_iter().map(|s| (s.id, s)).collect();
        let mut names: HashMap<(&str, i64), Option<String>> = HashMap::new();
        let items = part.into_iter().filter_map(|(id, why)| {
            let mut why: Vec<&Point> = why.iter().map(|&i| &points[i]).filter(|p| p.points > 0.0).collect();
            why.sort_by(|x, y| y.points.total_cmp(&x.points).then(x.item.cmp(&y.item)));
            let reasons = why.into_iter().filter_map(|p| {
                let (sql, liked, rated) = match p.kind.as_str() { "performer" => ("SELECT name FROM performers WHERE id=?1", SuggestedFor::FavoritePerformer, SuggestedFor::RatedPerformer), "studio" => ("SELECT name FROM studios WHERE id=?1", SuggestedFor::FavoriteStudio, SuggestedFor::RatedStudio), _ => ("SELECT name FROM tags WHERE id=?1", SuggestedFor::FavoriteTag, SuggestedFor::RatedTag) };
                // It is on a scene this person sees, so its name is theirs to see too.
                let name = names.entry((p.kind.as_str(), p.item)).or_insert_with(|| c.prepare_cached(sql).and_then(|mut q| q.query_row([p.item], |r| r.get::<_, String>(0))).ok()).clone()?;
                Some(SuggestionReason { why: if p.favorite { liked } else { rated }, item: Ref { id: p.item, name }, rating: p.rating })
            }).take(REASONS).collect();
            Some(Suggestion { scene: shown.remove(id)?, reasons })
        }).collect();
        Ok(Suggestions { total: all.len(), offset: p.offset, revision: r.revision, items })
    })).await.map(Json)
}
pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(for_you)) }
