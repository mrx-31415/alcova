//! Moments: marked times in scenes, listed and filtered like scenes, each with a picture and a few seconds to play.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::media::MomentWanted;
use crate::problem::{Json, Path, Problem, Query, R};
use crate::scenes::{self, Card, Facets, Ref, SceneQuery};
use crate::{App, work};
use anyhow::{Result, ensure};
use axum::extract::{Request, State};
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(query)).routes(routes!(facets)).routes(routes!(folders)).routes(routes!(filter_lists)).routes(routes!(add)).routes(routes!(one, change, remove)).routes(routes!(look_at_clips, remake_clips)) }
pub fn media() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(picture)).routes(routes!(clip)) }

/// Stash names them by the scene's hash and the whole second.
fn stash_file(a: &App, hash: &str, second: i64, end: &str) -> Option<PathBuf> {
    let name = format!("{hash}/{second}.{end}");
    let p = a.generated()?.join("markers").join(&name);
    let known = a.made().contains_key(&format!("markers/{name}"));
    (known || crate::scenes::usable(&p)).then_some(p)
}
pub(crate) fn own_file(a: &App, hash: &str, seconds: f64, end: &str) -> PathBuf {
    // Old whole-second names may contain a different frame, even at an exact second.
    work::made_file(a, "moments", &format!("{hash}-{:016x}", seconds.to_bits()), end)
}
/// A moment's picture and clip, Alcova's own or else Stash's.
#[cfg(test)]
pub fn files(a: &App, hash: &str, seconds: f64) -> (Option<PathBuf>, Option<PathBuf>) { files_at(a, hash, seconds, || false) }
/// The same for a moment of this scene. Stash's name says the whole second only, so for a start in between, its files are
/// used if the moment came from Stash and no other starts within that second: then they were made for this one.
pub fn files_of(a: &App, c: &Connection, scene: i64, hash: &str, seconds: f64) -> (Option<PathBuf>, Option<PathBuf>) {
    files_at(a, hash, seconds, || c.prepare_cached("SELECT count(DISTINCT m.seconds)=1 AND max(m.seconds=?3 AND EXISTS(SELECT 1 FROM stash_links l WHERE l.kind='moment' AND l.item=m.id)) FROM markers m WHERE m.scene_id=?1 AND m.seconds>=?2 AND m.seconds<?2+1")
        .and_then(|mut q| q.query_row(rusqlite::params![scene, seconds.floor(), seconds], |r| r.get(0))).unwrap_or(false))
}
fn files_at(a: &App, hash: &str, seconds: f64, for_this: impl Fn() -> bool) -> (Option<PathBuf>, Option<PathBuf>) {
    if hash.len() != 16 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) { return (None, None); }
    let find = |end| {
        let p = own_file(a, hash, seconds, end);
        if p.is_file() { Some(p) } else if seconds.fract() == 0.0 || for_this() { stash_file(a, hash, seconds as i64, end) } else { None }
    };
    (find("jpg"), find("mp4"))
}
/// The pictures of a scene's moments that still lack the widths cards ask for.
pub fn without_card_sizes(a: &App, c: &Connection, scene: i64, hash: &str) -> Result<Vec<PathBuf>> {
    let all: Vec<f64> = c.prepare_cached("SELECT DISTINCT seconds FROM markers WHERE scene_id=?1 ORDER BY seconds")?.query_map([scene], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(all.into_iter().filter_map(|t| files_of(a, c, scene, hash, t).0).filter(|p| crate::pictures::lacks_card_sizes(a, p)).collect())
}
/// Where a scene's moments and sparks start, and how long the clip there is. Moments that start together share the longest.
fn clips(c: &Connection, s: &work::Settings, scene: i64) -> Result<Vec<(f64, f64)>> {
    let most = f64::from(s.moment_seconds);
    let mut out: Vec<(f64, f64)> = vec![];
    for r in c.prepare_cached("SELECT seconds,end_seconds FROM markers WHERE scene_id=?1 ORDER BY seconds")?.query_map([scene], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, Option<f64>>(1)?)))? {
        let (t, end) = r?;
        // An end before the start says nothing.
        let long = match end.map(|e| e - t).filter(|l| *l > 0.0) { None => most, Some(l) if s.whole_moments => l, Some(l) => l.min(most) };
        match out.last_mut().filter(|x| x.0 == t) { Some(x) => x.1 = x.1.max(long), None => out.push((t, long)) }
    }
    // Where sparks are is shown the same way.
    for t in crate::sparks::starts(c, scene)? { if let Err(i) = out.binary_search_by(|x| x.0.total_cmp(&t)) { out.insert(i, (t, most)); } }
    Ok(out)
}
/// What the moments of a scene lack: a picture always, a clip if previews are made.
pub fn lacking(a: &App, c: &Connection, scene: i64, hash: &str) -> Result<Vec<MomentWanted>> {
    let s = a.work.settings();
    let mut out = vec![];
    for (t, seconds) in clips(c, &s, scene)? {
        let (p, k) = files_of(a, c, scene, hash, t);
        let place = |end| own_file(a, hash, t, end);
        let want = MomentWanted { at: t, seconds, picture: p.is_none().then(|| place("jpg")), clip: (s.previews && k.is_none()).then(|| place("mp4")) };
        if want.picture.is_some() || want.clip.is_some() { out.push(want); }
    }
    Ok(out)
}

// Clips made before the settings were what they are now ------------------------------------------

/// About how much a second of a clip takes.
pub const CLIP_BYTES: f64 = 60_000.0;
/// Shorter than this isn't another length: a clip ends with a whole frame.
const SAME: f64 = 0.3;
/// Where a scene's moments start, and how long the clip there comes out in a video this long.
pub fn lengths(a: &App, c: &Connection, scene: i64, duration: Option<f64>) -> Result<Vec<(f64, f64)>> {
    Ok(clips(c, &a.work.settings(), scene)?.into_iter().map(|(t, s)| (t, crate::media::clip_length(t, s, duration.unwrap_or(0.0)))).collect())
}
/// How long Alcova's own clip is, if it has one and it should be another length.
fn wrong_length(own: &std::path::Path, to: f64) -> Option<f64> { crate::media::clip_seconds(own).filter(|from| (from - to).abs() > SAME) }
/// The clips of a scene to make again: Alcova's own of another length, and with `stash` also those only Stash has.
pub fn to_remake(a: &App, c: &Connection, scene: i64, hash: &str, duration: Option<f64>, stash: bool) -> Result<Vec<MomentWanted>> {
    if !a.work.settings().previews { return Ok(vec![]); }
    Ok(lengths(a, c, scene, duration)?.into_iter().filter_map(|(at, seconds)| {
        let own = own_file(a, hash, at, "mp4");
        let wanted = if own.is_file() { wrong_length(&own, seconds).is_some() } else { stash && files_of(a, c, scene, hash, at).1.is_some() };
        wanted.then_some(MomentWanted { at, seconds, picture: None, clip: Some(own) })
    }).collect())
}
/// Clips are made after what scenes lack. `stash` as in `to_remake`.
pub fn queue_clips(a: &App, scenes: &[i64], stash: bool) -> Result<()> {
    if scenes.is_empty() { return Ok(()); }
    let options = if stash { serde_json::json!({"only": "clips", "stash": true}) } else { serde_json::json!({"only": "clips"}) };
    a.db.write(|c| scenes.iter().try_for_each(|s| work::add(c, &work::NewJob { kind: "pictures", item: *s, options: options.clone(), priority: 8, delay_s: 0 }).map(drop)))?;
    a.work.changed();
    Ok(())
}
struct OldClip { at: f64, from: f64, to: f64, bytes: u64 }
/// Every scene with clips of another length than the settings ask for, the newest first.
fn old_clips(a: &App) -> Result<Vec<(i64, Vec<OldClip>)>> {
    if !a.work.settings().previews { return Ok(vec![]); }
    // On a disk that is off there would seem to be none.
    let _reading = a.folders.hold(crate::folders::Kind::Previews)?;
    let all: Vec<(i64, String, Vec<(f64, f64)>)> = a.db.read(|c| {
        let scenes: Vec<(i64, String, Option<f64>)> = c.prepare("SELECT s.id,p.value,f.duration FROM scenes s JOIN files f ON f.id=s.file_id JOIN fingerprints p ON p.file_id=f.id AND p.type='oshash' WHERE f.missing_since IS NULL AND EXISTS(SELECT 1 FROM markers WHERE scene_id=s.id) ORDER BY s.id DESC")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        // Two scenes can have the same file, and so the same clips.
        let mut seen = std::collections::HashSet::new();
        scenes.into_iter().filter(|(_, h, _)| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit())).map(|(id, h, long)| {
            let l = lengths(a, c, id, long)?.into_iter().filter(|x| seen.insert((h.clone(), x.0.to_bits()))).collect();
            Ok((id, h, l))
        }).collect()
    })?;
    // Most of the time goes to waiting for the disk, which may be another computer's.
    let look = |(id, hash, all): &(i64, String, Vec<(f64, f64)>)| {
        let old: Vec<OldClip> = all.iter().filter_map(|&(at, to)| {
            let own = own_file(a, hash, at, "mp4");
            Some(OldClip { at, from: wrong_length(&own, to)?, to, bytes: own.metadata().map_or(0, |m| m.len()) })
        }).collect();
        (!old.is_empty()).then_some((*id, old))
    };
    std::thread::scope(|s| {
        let parts: Vec<_> = all.chunks(all.len().div_ceil(8).max(1)).map(|p| s.spawn(move || p.iter().filter_map(look).collect::<Vec<_>>())).collect();
        parts.into_iter().map(|p| p.join().map_err(|_| anyhow::anyhow!("looking at clips failed"))).collect::<Result<Vec<_>>>().map(|v| v.into_iter().flatten().collect())
    })
}
#[derive(Serialize, ToSchema)]
struct LengthChange { /** Whole seconds */ from: i64, to: i64, clips: usize }
#[derive(Serialize, ToSchema)]
struct ClipChange { /** Where the moment starts, in seconds */ at: f64, /** Its title, or else its tag's name */ title: String, /** How long the clip is now, in seconds */ from: f64, /** How long it will be */ to: f64 }
#[derive(Serialize, ToSchema)]
struct ClipScene { scene: Card, clips: Vec<ClipChange> }
/// What making clips again would do.
#[derive(Serialize, ToSchema)]
struct ClipsToRemake {
    /** Clips are made at all. If not, nothing is made again */ previews: bool,
    scenes: usize, clips: usize, /** Bytes they take now */ bytes: u64, /** About how many they take after */ bytes_after: u64,
    /** How many go from which length to which, the most first */ changes: Vec<LengthChange>,
    /** Some of the scenes, the newest first */ items: Vec<ClipScene>, /** Scenes among the ones asked for that you don't see */ hidden: usize,
}
#[derive(Deserialize, utoipa::IntoParams)]
struct Part { #[serde(default)] offset: usize, /** 20 if left out, at most 100 */ limit: Option<usize> }
/// See which clips would be made again
///
/// Those Alcova made with another length than the settings and the moment's end ask for now. Clips in Stash's folder aren't
/// among them. For administrators.
#[utoipa::path(get, path = "/moments/clips/remake", tag = "Moments", params(Part), responses((status = 200, body = ClipsToRemake)))]
async fn look_at_clips(State(a): S, who: Who, Query(q): Query<Part>) -> R<Json<ClipsToRemake>> {
    who.must_administer()?;
    let limit = q.limit.unwrap_or(20);
    if limit > 100 { return Err(Problem::field("limit", "at most 100")); }
    blocking(move || {
        let all = old_clips(&a)?;
        let each = || all.iter().flat_map(|s| &s.1);
        let mut changes: HashMap<(i64, i64), usize> = HashMap::new();
        for x in each() { *changes.entry((x.from.round() as i64, x.to.round() as i64)).or_default() += 1; }
        let mut changes: Vec<LengthChange> = changes.into_iter().map(|((from, to), clips)| LengthChange { from, to, clips }).collect();
        changes.sort_by_key(|x| (std::cmp::Reverse(x.clips), x.from, x.to));
        let some: Vec<&(i64, Vec<OldClip>)> = all.iter().skip(q.offset).take(limit).collect();
        let items: Vec<ClipScene> = a.db.read(|c| {
            let mut cards: HashMap<i64, Card> = scenes::cards(&a, c, &who, &some.iter().map(|s| s.0).filter(|s| a.index.can_see(&who.viewer, *s)).collect::<Vec<_>>())?.into_iter().map(|x| (x.id, x)).collect();
            let mut named = c.prepare_cached("SELECT title,tag_id FROM markers WHERE scene_id=?1 AND seconds=?2 ORDER BY id LIMIT 1")?;
            let mut out = vec![];
            for (id, old) in &some {
                let Some(scene) = cards.remove(id) else { continue };
                let mut clips = vec![];
                for x in old {
                    let (title, tag): (Option<String>, Option<i64>) = named.query_row(params![id, x.at], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unwrap_or_default();
                    let title = title.filter(|t| !t.trim().is_empty()).or_else(|| tag.and_then(|t| a.index.name(c, &who.viewer, "tags", t))).unwrap_or_default();
                    clips.push(ClipChange { at: x.at, title, from: x.from, to: x.to });
                }
                out.push(ClipScene { scene, clips });
            }
            Ok(out)
        })?;
        Ok(Json(ClipsToRemake { previews: a.work.settings().previews, scenes: all.len(), clips: each().count(), bytes: each().map(|x| x.bytes).sum(), bytes_after: (each().map(|x| x.to).sum::<f64>() * CLIP_BYTES) as u64, changes, hidden: some.len() - items.len(), items }))
    }).await
}
#[derive(Serialize, ToSchema)]
struct Remaking { scenes: usize, clips: usize }
/// Make clips of another length again
///
/// In the background, after what scenes lack. The old clip plays until the new one is ready. A clip that has the right
/// length by then is left alone. For administrators.
#[utoipa::path(post, path = "/moments/clips/remake", tag = "Moments", responses((status = 200, body = Remaking)))]
async fn remake_clips(State(a): S, who: Who) -> R<Json<Remaking>> {
    who.must_administer()?;
    blocking(move || {
        let all = old_clips(&a)?;
        queue_clips(&a, &all.iter().map(|s| s.0).collect::<Vec<_>>(), false)?;
        Ok(Json(Remaking { scenes: all.len(), clips: all.iter().map(|s| s.1.len()).sum() }))
    }).await
}

#[derive(Serialize, ToSchema)]
pub struct MomentCard {
    pub id: i64, pub seconds: f64, pub end: Option<f64>, /** Its title, or else its tag's name */ pub title: String, /** Its tag first */ pub tags: Vec<Ref>,
    /** The scene it is in */ pub scene: Card,
}
#[derive(Serialize, ToSchema)]
pub struct MomentPage { pub total: usize, pub offset: usize, /** If this changes while scrolling, reload what is visible */ pub revision: u64, pub items: Vec<MomentCard> }

pub(crate) fn ids(a: &App, c: &Connection, who: &Who, q: &SceneQuery) -> Result<Arc<Vec<i64>>> {
    let key = format!("moments|{:?}|{}|{}|{}", who.viewer, a.revision.load(Relaxed), a.mine_revision(who.profile), serde_json::to_string(q)?);
    let keep = crate::scenes::keeps(q.filter.as_ref());
    if keep { let mut l = a.cache.lock().unwrap(); if let Some(i) = l.iter().position(|e| e.0 == key) { let e = l.remove(i); let v = e.1.clone(); l.push(e); return Ok(v); } }
    let (sort, desc) = match q.sort.as_str() { "" => ("created_at", true), "random" => ("created_at", false), s => (s, q.desc) };
    let mut v = a.index.moments(c, &who.viewer, q.filter.as_ref(), &q.q, sort, desc)?;
    if q.sort == "random" { use rand::{SeedableRng, seq::SliceRandom}; v.shuffle(&mut rand::rngs::StdRng::seed_from_u64(q.seed)); }
    let v = Arc::new(v);
    if !keep { return Ok(v); }
    let mut l = a.cache.lock().unwrap();
    if l.len() >= 32 { l.remove(0); }
    l.push((key, v.clone()));
    Ok(v)
}
fn page(a: &App, who: &Who, q: &SceneQuery) -> Result<MomentPage> {
    let limit = q.limit.unwrap_or(60);
    ensure!(limit <= 500, "limit is at most 500");
    a.db.read(|c| {
        let revision = a.revision.load(Relaxed);
        let all = ids(a, c, who, q)?;
        let some: Vec<i64> = all.iter().skip(q.offset).take(limit).copied().collect();
        Ok(MomentPage { total: all.len(), offset: q.offset, revision, items: cards_of(a, c, who, &some)? })
    })
}
fn cards_of(a: &App, c: &Connection, who: &Who, some: &[i64]) -> Result<Vec<MomentCard>> {
        let mut rows: Vec<(i64, i64, f64, Option<f64>, Option<String>, Vec<Ref>)> = vec![];
        let mut q1 = c.prepare_cached("SELECT m.scene_id,m.seconds,m.end_seconds,m.title FROM markers m WHERE m.id=?1")?;
        let mut q2 = c.prepare_cached("SELECT t.id,t.name FROM tags t WHERE t.id=(SELECT tag_id FROM markers WHERE id=?1) UNION ALL SELECT * FROM (SELECT t.id,t.name FROM marker_tags x JOIN tags t ON t.id=x.tag_id WHERE x.marker_id=?1 AND t.id IS NOT (SELECT tag_id FROM markers WHERE id=?1) ORDER BY t.name)")?;
        for id in some {
            let Some((s, t, e, title)) = q1.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()? else { continue };
            let tags = q2.query_map([id], |r| Ok(Ref { id: r.get(0)?, name: r.get(1)? }))?.collect::<rusqlite::Result<_>>()?;
            rows.push((*id, s, t, e, title, tags));
        }
        let mut scenes: Vec<i64> = rows.iter().map(|r| r.1).collect();
        scenes.sort(); scenes.dedup();
        let cards: HashMap<i64, Card> = scenes::cards(a, c, who, &scenes)?.into_iter().map(|x| (x.id, x)).collect();
        let items = rows.into_iter().filter_map(|(id, s, seconds, end, title, tags)| {
            let title = title.filter(|t| !t.trim().is_empty()).or_else(|| tags.first().map(|t: &Ref| t.name.clone())).unwrap_or_default();
            Some(MomentCard { id, seconds, end, title, tags, scene: cards.get(&s)?.clone() })
        }).collect();
        Ok(items)
}

/// Find moments
///
/// The same filters as `/scenes/query`, except that a condition on `tags` means the moment's own tags. Everything else, such as
/// performers, studio or a performer who fits, is about the scene it is in. Words are found in the scene and in the moment's title
/// and tags. Sort by `created_at` (the default, newest first), `date` or `title` of the scene, `seconds`, `name` or `random`.
#[utoipa::path(post, path = "/moments/query", tag = "Moments", request_body(content = SceneQuery, example = json!({"filter": {"field": "tags", "op": "any", "value": [3], "children": true}, "sort": "date", "desc": true, "limit": 10})), responses((status = 200, body = MomentPage)))]
async fn query(State(a): S, who: Who, Json(q): Json<SceneQuery>) -> R<Json<MomentPage>> { blocking(move || page(&a, &who, &q)).await.map(Json) }

/// Count tags (the moments' own), performers, studios and collections within a filter of moments
#[utoipa::path(post, path = "/moments/facets", tag = "Moments", request_body = SceneQuery, responses((status = 200, body = Facets)))]
async fn facets(State(a): S, who: Who, Json(q): Json<SceneQuery>) -> R<Json<Facets>> {
    blocking(move || a.db.read(|c| {
        Ok(Json(Facets::of_moments(a.index.moment_facets(c, &who.viewer, q.filter.as_ref(), &q.q, q.limit.unwrap_or(60).min(10_000))?)))
    })).await
}

/// Count the folders of the scenes the moments are in, within a filter of moments
#[utoipa::path(post, path = "/moments/folders", tag = "Moments", request_body = SceneQuery, responses((status = 200, body = Vec<crate::index::FolderCount>)))]
async fn folders(State(a): S, who: Who, Json(q): Json<SceneQuery>) -> R<Json<Vec<crate::index::FolderCount>>> { blocking(move || scenes::folders(&a, &who, &q, true)).await.map(Json) }

/// Start of the lists to filter moments by, with how many moments each thing in them is on
#[utoipa::path(post, path = "/moments/filter-lists", tag = "Moments", request_body = scenes::ListQuery, responses((status = 200, description = "One for each list asked for, in that order", body = Vec<crate::index::FilterList>)))]
async fn filter_lists(State(a): S, who: Who, Json(q): Json<scenes::ListQuery>) -> R<Json<Vec<crate::index::FilterList>>> { blocking(move || scenes::lists(&a, &who, &q, true)).await.map(Json) }

fn file_of(a: &App, who: &Who, id: i64, clip: bool) -> Result<PathBuf> {
    let scene = a.index.moment_scene(&who.viewer, id).ok_or_else(Problem::not_found)?;
    let found = a.db.read(|c| {
        let (hash, seconds) = (scenes::oshash(c, scene)?, c.query_row("SELECT seconds FROM markers WHERE id=?1", [id], |r| r.get::<_, f64>(0)).optional()?);
        Ok(hash.zip(seconds).map(|(h, t)| files_of(a, c, scene, &h, t)))
    })?;
    let Some((p, k)) = found else { return Err(Problem::not_found().into()) };
    Ok(if clip { k } else { p }.ok_or_else(Problem::not_found)?)
}
/// A picture of the moment, if one was made
#[utoipa::path(get, path = "/moments/{id}/picture", tag = "Moments", params(("id" = i64, Path), crate::api::MaybeWidth), responses((status = 200, description = "The picture, as JPEG, or WebP when a width is given", content_type = "image/jpeg")))]
async fn picture(State(a): S, who: Who, Path(id): Path<i64>, Query(w): Query<crate::api::MaybeWidth>, req: Request) -> R<Response> { send_picture(a, w, req, move |a| file_of(a, &who, id, false)).await }
/// Sends the picture that `find` finds, made small first where a width is asked for.
pub(crate) async fn send_picture(a: Arc<App>, w: crate::api::MaybeWidth, req: Request, find: impl FnOnce(&App) -> Result<PathBuf> + Send + 'static) -> R<Response> {
    let Some(w) = w.w else {
        let p = blocking(move || find(&a)).await?;
        return crate::api::send(p, Some("image/jpeg"), req, "private, max-age=86400").await;
    };
    if !crate::pictures::WIDTHS.contains(&w) { return Err(Problem::field("w", "The width is 480, 960 or 1440")); }
    let b = a.clone();
    let (f, ready) = blocking(move || { let f = find(&b)?; let r = crate::pictures::sized_ready(&b, &f, w)?; Ok((f, r)) }).await?;
    if let Some(p) = ready { return crate::api::send(p.path, Some(p.kind), req, "private, max-age=86400").await; }
    // Made small one at a time, like covers. Scrolled past, the request is dropped while it waits.
    let turn = crate::timing::turn(a.drawing.clone().acquire_owned()).await.map_err(anyhow::Error::from)?;
    let p = blocking(move || { let _turn = turn; crate::pictures::sized(&a, &f, w) }).await?;
    crate::api::send(p.path, Some(p.kind), req, "private, max-age=86400").await
}
/// A few silent seconds from the moment, if they were made
#[utoipa::path(get, path = "/moments/{id}/clip", tag = "Moments", params(("id" = i64, Path)), responses((status = 200, description = "The clip", content_type = "video/mp4")))]
async fn clip(State(a): S, who: Who, Path(id): Path<i64>, req: Request) -> R<Response> {
    let p = blocking(move || file_of(&a, &who, id, true)).await?;
    // It can be made again, so it is asked about each time.
    crate::api::send(p, None, req, "private, no-cache").await
}

/// A moment as it is saved: also what a removed one was, to put it back.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"scene": 12, "seconds": 64.5, "end": 80.5, "title": "", "tags": [3, 9]}))]
pub struct MomentEdit {
    /** The scene it is in: needed to add one, and can't change */ #[serde(default)] pub scene: Option<i64>,
    /** Where it starts, in seconds */ pub seconds: f64,
    /** Where it ends, if it has an end */ #[serde(default)] pub end: Option<f64>,
    /** Empty uses its tag's name */ #[serde(default)] pub title: Option<String>,
    /** Its tag first, then any others */ #[serde(default)] pub tags: Vec<i64>,
}
fn field(f: &'static str, m: impl Into<String>) -> anyhow::Error { Problem::field(f, m).into() }
/// Checks a moment against its scene. The answer is its title, if it has one, and its tags, each once.
pub(crate) fn checked<'b>(a: &App, who: &Who, scene: i64, b: &'b MomentEdit) -> Result<(Option<&'b str>, Vec<i64>)> {
    if !a.index.can_see(&who.viewer, scene) { return Err(Problem::not_found().into()); }
    let length: Option<f64> = a.db.read(|c| Ok(c.query_row("SELECT f.duration FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id=?1", [scene], |r| r.get(0)).optional()?.flatten()))?;
    let within = |t: f64| t.is_finite() && t >= 0.0 && length.is_none_or(|l| t <= l + 0.5);
    if !within(b.seconds) { return Err(field("seconds", "within the scene")); }
    if let Some(e) = b.end { if !within(e) || e <= b.seconds { return Err(field("end", "after the start, within the scene")); } }
    let title = b.title.as_deref().map(str::trim).filter(|t| !t.is_empty());
    if title.is_some_and(|t| t.chars().count() > 200) { return Err(field("title", "at most 200 characters")); }
    let mut tags: Vec<i64> = vec![];
    for t in &b.tags { if !tags.contains(t) { tags.push(*t); } }
    // Nobody learns what is hidden by sending its id.
    if a.db.read(|c| Ok(tags.iter().any(|t| a.index.name(c, &who.viewer, "tags", *t).is_none())))? { return Err(field("tags", "no such tag")); }
    Ok((title, tags))
}
/// Saves a moment: a new one without `id`.
fn save(a: &App, who: &Who, id: Option<i64>, b: &MomentEdit) -> Result<i64> {
    let scene = b.scene.ok_or_else(|| field("scene", "which scene it is in"))?;
    let (title, tags) = checked(a, who, scene, b)?;
    let set = a.work.settings();
    let before = a.db.read(|c| clips(c, &set, scene))?;
    let id = a.db.write(|c| {
        let at = crate::db::now();
        let tags_changed = if let Some(id) = id {
            let old: Option<i64> = c.query_row("SELECT tag_id FROM markers WHERE id=?1 AND scene_id=?2", [id, scene], |r| r.get(0)).optional()?.ok_or_else(Problem::not_found)?;
            let others = c.prepare_cached("SELECT tag_id FROM marker_tags WHERE marker_id=?1 AND tag_id IS NOT ?2")?
                .query_map(params![id, old], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?;
            old.as_ref() != tags.first() || others.len() != tags.len().saturating_sub(1) || others.iter().any(|t| !tags.contains(t))
        } else { true };
        let id = match id {
            Some(id) => { c.execute("UPDATE markers SET seconds=?2,end_seconds=?3,title=?4,tag_id=?5 WHERE id=?1", params![id, b.seconds, b.end, title, tags.first()])?; id }
            None => { c.execute("INSERT INTO markers(scene_id,seconds,end_seconds,title,tag_id,created_at) VALUES(?1,?2,?3,?4,?5,?6)", params![scene, b.seconds, b.end, title, tags.first(), at])?; c.last_insert_rowid() }
        };
        if tags_changed {
            c.execute("UPDATE markers SET tags_after_run=(SELECT coalesce(max(id),0) FROM runs) WHERE id=?1", [id])?;
            c.execute("DELETE FROM marker_tags WHERE marker_id=?1", [id])?;
            for t in tags.iter().skip(1) { c.execute("INSERT INTO marker_tags VALUES(?1,?2)", [id, *t])?; }
        }
        // Its picture and clip are made where it is now.
        work::add(c, &work::pictures(scene, 20))?;
        Ok(id)
    })?;
    // With another end, its clip is another. Stash's own are left as they are.
    if set.previews {
        let hash: Option<String> = a.db.read(|c| Ok(c.query_row("SELECT p.value FROM scenes s JOIN fingerprints p ON p.file_id=s.file_id AND p.type='oshash' WHERE s.id=?1", [scene], |r| r.get(0)).optional()?))?;
        for (t, long) in a.db.read(|c| clips(c, &set, scene))? {
            if let Some(h) = &hash && before.iter().any(|b| b.0 == t && b.1 != long) { let _ = std::fs::remove_file(own_file(a, h, t, "mp4")); }
        }
    }
    a.work.changed();
    a.library_changed(&[scene])?;
    Ok(id)
}
fn read(a: &App, who: &Who, id: i64) -> Result<(MomentEdit, MomentCard)> {
    let scene = a.index.moment_scene(&who.viewer, id).ok_or_else(Problem::not_found)?;
    a.db.read(|c| {
        let (seconds, end, title): (f64, Option<f64>, Option<String>) = c.query_row("SELECT seconds,end_seconds,title FROM markers WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let card = cards_of(a, c, who, &[id])?.pop().ok_or_else(Problem::not_found)?;
        Ok((MomentEdit { scene: Some(scene), seconds, end, title, tags: card.tags.iter().map(|t| t.id).collect() }, card))
    })
}
#[derive(Serialize, ToSchema)]
pub struct MomentSaved { pub moment: MomentCard, /** As it was saved, to change it */ pub saved: MomentEdit }

/// One moment
#[utoipa::path(get, path = "/moments/{id}", tag = "Moments", params(("id" = i64, Path)), responses((status = 200, body = MomentSaved)))]
async fn one(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<MomentSaved>> {
    blocking(move || { let (saved, moment) = read(&a, &who, id)?; Ok(Json(MomentSaved { moment, saved })) }).await
}
/// Add a moment to a scene. Its picture and clip are made soon after
#[utoipa::path(post, path = "/moments", tag = "Moments", request_body = MomentEdit, responses((status = 201, body = MomentSaved)))]
async fn add(State(a): S, who: Who, Json(b): Json<MomentEdit>) -> R<(axum::http::StatusCode, Json<MomentSaved>)> {
    who.must_edit()?;
    blocking(move || { let id = save(&a, &who, None, &b)?; let (saved, moment) = read(&a, &who, id)?; Ok((axum::http::StatusCode::CREATED, Json(MomentSaved { moment, saved }))) }).await
}
/// Change a moment: everything is sent, and the scene stays the same
#[utoipa::path(put, path = "/moments/{id}", tag = "Moments", params(("id" = i64, Path)), request_body = MomentEdit, responses((status = 200, body = MomentSaved)))]
async fn change(State(a): S, who: Who, Path(id): Path<i64>, Json(mut b): Json<MomentEdit>) -> R<Json<MomentSaved>> {
    who.must_edit()?;
    blocking(move || {
        let scene = a.index.moment_scene(&who.viewer, id).ok_or_else(Problem::not_found)?;
        if b.scene.is_some_and(|s| s != scene) { return Err(field("scene", "a moment stays in its scene").into()); }
        b.scene = Some(scene);
        save(&a, &who, Some(id), &b)?;
        let (saved, moment) = read(&a, &who, id)?;
        Ok(Json(MomentSaved { moment, saved }))
    }).await
}
/// Remove a moment. The answer is what it was: sending that to `POST /moments` puts it back
#[utoipa::path(delete, path = "/moments/{id}", tag = "Moments", params(("id" = i64, Path)), responses((status = 200, body = MomentEdit)))]
async fn remove(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<MomentEdit>> {
    who.must_edit()?;
    blocking(move || {
        let (was, _) = read(&a, &who, id)?;
        a.db.write(|c| Ok(c.execute("DELETE FROM markers WHERE id=?1", [id])?))?;
        a.library_changed(&[was.scene.unwrap_or_default()])?;
        Ok(Json(was))
    }).await
}
