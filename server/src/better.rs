//! Sharper photos and covers, made by a plugin from small ones (docs/v1/plugin-media.md). What it made waits until someone
//! keeps it. Keeping is a change like any other, so it can be undone, and the original stays where pictures are kept.
//!
//! They are in `plugin_media`: `photo` is the picture it was made from and `hash` the one made. An empty `hash` says
//! there is nothing to offer for that picture: the plugin had nothing, or someone left it out.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::db::now;
use crate::index::Viewer;
use crate::performers::PeopleQuery;
use crate::plugins::{self, Input, Prepared, folder, kind_plugin, plain_name, working};
use crate::problem::{Json, Path, Problem, Query, R};
use crate::scenes::SceneQuery;
use crate::{App, lookup, pictures, work};
use anyhow::{Result, anyhow, bail};
use axum::extract::{Request, State};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub const KIND: &str = "better-picture";
pub const READS: &str = "picture";
/// A picture whose longest side is below this is small: soft on a performer's page, and on any television.
const SMALL: i64 = 700;
pub const MOST_BYTES: u64 = 20 << 20;
/// How many pictures of unknown size are looked at in one request.
const MEASURE: i64 = 1500;

pub fn routes() -> OpenApiRouter<Arc<App>> {
    OpenApiRouter::new().routes(routes!(overview)).routes(routes!(waiting, make, stop)).routes(routes!(answer)).routes(routes!(one)).routes(routes!(original))
}
pub fn media() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(picture)) }

/// Whose picture it is
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Of { Performer, Scene }
impl Of {
    fn name(self) -> &'static str { match self { Of::Performer => "performer", Of::Scene => "scene" } }
    /// Its table, the column with the picture and the one with a name
    fn table(self) -> (&'static str, &'static str, &'static str) { match self { Of::Performer => ("performers", "picture", "name"), Of::Scene => ("scenes", "cover", "title") } }
    fn seen(self, a: &App, c: &Connection, who: &Viewer, ids: &HashSet<i64>) -> HashSet<i64> {
        match self { Of::Performer => a.index.known(c, who, "performers", ids), Of::Scene => ids.iter().copied().filter(|s| a.index.can_see(who, *s)).collect() }
    }
    fn sees(self, a: &App, c: &Connection, who: &Viewer, id: i64) -> Result<()> { found(self.seen(a, c, who, &HashSet::from([id])).contains(&id).then_some(())) }
}

// The plugin's side ---------------------------------------------------------------------------

fn options(plugin: &str, of: Of) -> Value { json!({"plugin": plugin, "kind": KIND, "of": of.name()}) }
fn of(options: &Value) -> Result<Of> { Ok(serde_json::from_value(options["of"].clone())?) }

pub fn job(a: &App, item: i64, options: &Value) -> Result<Option<Prepared>> {
    let (id, of) = (kind_plugin(options), of(options)?);
    let Some((m, base, settings)) = working(a, &id, KIND)? else { return Ok(None) };
    let (table, column, _) = of.table();
    let photo: Option<String> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT {column} FROM {table} WHERE id=?1"))?.query_row([item], |r| r.get(0)).optional()?.flatten()))?;
    let Some(photo) = photo else { return Ok(None) };
    if a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM plugin_media WHERE item_kind=?1 AND item_id=?2 AND kind=?3 AND photo=?4")?.exists(params![of.name(), item, KIND, photo])?))? { return Ok(None) }
    let Some(path) = pictures::original(a, &photo) else { return Ok(None) };
    let size = pictures::measure(&path)?;
    let bytes = std::fs::metadata(&path)?.len();
    let fields = json!({"kind": KIND, "picture_hash": photo}).as_object().cloned().unwrap_or_default();
    let files = vec![Input { name: "picture".into(), path, hash: photo.clone(), bytes }];
    Ok(Some(Prepared { plugin: id, m, fields, files, settings, ctx: json!({"photo": photo, "base": base, "of": of.name(), "size": [size.0, size.1]}) }))
}

pub fn result(a: &App, id: &str, item: i64, ctx: &Value, result: &Value, dir: &std::path::Path) -> Result<()> {
    let of = of(ctx)?;
    let (photo, base) = (ctx["photo"].as_str().unwrap_or_default(), ctx["base"].as_str().unwrap_or_default());
    let put = |hash: &str, kind: &str, bytes: u64, (w, h): (u32, u32)| a.db.write(|c| {
        c.execute("INSERT OR REPLACE INTO plugin_media VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,0,?12)", params![of.name(), item, id, KIND, photo, base, hash, kind, bytes as i64, w, h, now()])?;
        Ok(())
    });
    if result["media"].is_null() { return put("", "", 0, (0, 0)) }
    let name = result["media"]["file"].as_str().filter(|n| plain_name(n)).ok_or_else(|| anyhow!("Its result named no file in its folder"))?;
    let file = dir.join(name);
    let bytes = std::fs::metadata(&file).map_err(|_| anyhow!("The file {name} it named isn't there"))?.len();
    if bytes > MOST_BYTES { bail!("Its picture is {} MB, more than {} MB", bytes >> 20, MOST_BYTES >> 20) }
    let made = std::fs::read(&file)?;
    let (w, h, kind) = pictures::look(&made).map_err(|e| anyhow!("Its picture couldn't be read: {e:#}"))?;
    let (ow, oh) = (ctx["size"][0].as_u64().unwrap_or(0) as f64, ctx["size"][1].as_u64().unwrap_or(0) as f64);
    if (w as f64) < ow || (h as f64) < oh { bail!("Its picture was refused: {w}×{h} is smaller than the {ow}×{oh} it was made from") }
    if ((w as f64 / h as f64) / (ow / oh) - 1.0).abs() > 0.02 { bail!("Its picture was refused: it has another shape than the one it was made from") }
    let hash: String = { use md5::Digest; md5::Md5::digest(&made).iter().map(|b| format!("{b:02x}")).collect() };
    let to = file_of(a, id, &hash);
    std::fs::create_dir_all(to.parent().ok_or_else(|| anyhow!("no folder"))?)?;
    std::fs::write(to.with_extension("part"), &made)?;
    std::fs::rename(to.with_extension("part"), &to)?;
    put(&hash, kind, bytes, (w, h))
}
fn file_of(a: &App, plugin: &str, hash: &str) -> std::path::PathBuf { folder(a, plugin).join("media").join(&hash[..2]).join(format!("{hash}.picture")) }

/// The plugin that does this, if one is on.
fn maker(a: &App) -> Result<Option<plugins::Maker>> { Ok(plugins::makers(a)?.into_iter().find(|m| m.kind == KIND)) }

// Which are small ------------------------------------------------------------------------------

/// Notes the size of pictures in use whose size isn't known, some at a time. Gives how many are left.
fn measure(a: &App) -> Result<i64> {
    const UNKNOWN: &str = "FROM pictures x WHERE x.width IS NULL AND (EXISTS (SELECT 1 FROM performers WHERE picture=x.hash) OR x.hash IN (SELECT cover FROM scenes WHERE cover IS NOT NULL))";
    let some: Vec<String> = a.db.read(|c| Ok(c.prepare(&format!("SELECT x.hash {UNKNOWN} LIMIT {MEASURE}"))?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    if some.is_empty() { return Ok(0) }
    // One that can't be read gets 0, so it isn't tried each time.
    let sizes: Vec<(u32, u32)> = some.iter().map(|h| pictures::original(a, h).and_then(|p| pictures::measure(&p).ok()).unwrap_or((0, 0))).collect();
    a.db.write(|c| {
        let mut q = c.prepare_cached("UPDATE pictures SET width=?2,height=?3 WHERE hash=?1")?;
        for (h, (w, hh)) in some.iter().zip(&sizes) { q.execute(params![h, w, hh])?; }
        Ok(())
    })?;
    a.db.read(|c| Ok(c.query_row(&format!("SELECT count(*) {UNKNOWN}"), [], |r| r.get(0))?))
}
/// Those with a small picture that nothing was made from yet, as far as this person sees them.
fn small(a: &App, c: &Connection, who: &Viewer, of: Of) -> Result<Vec<i64>> {
    let (table, column, _) = of.table();
    let ids: Vec<i64> = c.prepare_cached(&format!("SELECT t.id FROM {table} t JOIN pictures x ON x.hash=t.{column} WHERE x.width>0 AND max(x.width,x.height)<{SMALL}
        AND NOT EXISTS (SELECT 1 FROM plugin_media m WHERE m.item_kind=?1 AND m.item_id=t.id AND m.kind='{KIND}' AND t.{column} IN (m.photo,m.hash)) ORDER BY t.id DESC"))?.query_map([of.name()], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let seen = of.seen(a, c, who, &ids.iter().copied().collect());
    Ok(ids.into_iter().filter(|i| seen.contains(i)).collect())
}
fn queued(c: &Connection, of: Of) -> Result<HashSet<i64>> {
    Ok(c.prepare_cached("SELECT item FROM jobs WHERE kind='plugin' AND state IN ('waiting','running') AND json_extract(options,'$.kind')=?1 AND json_extract(options,'$.of')=?2")?.query_map([KIND, of.name()], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}

/// A sharper picture that waits to be kept or left out.
#[derive(Serialize, ToSchema)]
pub struct BetterPicture {
    pub id: i64, /** The performer's name or the scene's title */ pub name: Option<String>,
    /** The picture now, for `/pictures/{hash}` */ pub picture: String,
    /** The sharper one */ #[schema(example = "/api/v1/better-pictures/performer/12/9e107d9d372bb6826bd81d3542a419d6")] pub src: String,
    pub width: i64, pub height: i64,
}
fn ready(a: &App, c: &Connection, who: &Viewer, of: Of) -> Result<Vec<BetterPicture>> {
    let (table, column, name) = of.table();
    let all: Vec<BetterPicture> = c.prepare_cached(&format!("SELECT t.id,t.{name},t.{column},m.hash,m.width,m.height FROM plugin_media m JOIN {table} t ON t.id=m.item_id AND t.{column}=m.photo
        WHERE m.item_kind=?1 AND m.kind='{KIND}' AND m.hash<>'' ORDER BY m.made_at,t.id"))?.query_map([of.name()], |r| {
            let (id, hash): (i64, String) = (r.get(0)?, r.get(3)?);
            Ok(BetterPicture { id, name: r.get(1)?, picture: r.get(2)?, src: format!("/api/v1/better-pictures/{}/{id}/{hash}", of.name()), width: r.get(4)?, height: r.get(5)? })
        })?.collect::<rusqlite::Result<_>>()?;
    let seen = of.seen(a, c, who, &all.iter().map(|b| b.id).collect());
    Ok(all.into_iter().filter(|b| seen.contains(&b.id)).collect())
}

// Requests -------------------------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
pub struct BetterCounts { /** With a small picture, and nothing made from it yet */ pub small: i64, /** Being made, or waiting for it */ pub making: i64, /** Made, and waiting to be kept or left out */ pub ready: i64 }
#[derive(Serialize, ToSchema)]
pub struct BetterOverview {
    /** The plugin that makes them. Without one that is on there is nothing to do */ pub by: Option<String>,
    pub performers: BetterCounts, pub scenes: BetterCounts,
    /** Pictures whose size isn't known yet. Asking again looks at more of them */ pub unknown: i64,
    /** What those being made wait for, if more than their turn */ pub waits: Option<String>,
}
/// How many photos and covers are small, being made sharper, and waiting for an answer
#[utoipa::path(get, path = "/better-pictures", tag = "Better pictures", responses((status = 200, body = BetterOverview)))]
async fn overview(State(a): S, who: Who) -> R<Json<BetterOverview>> {
    who.must_edit()?;
    blocking(move || {
        let maker = maker(&a)?;
        let unknown = if maker.is_some() { measure(&a)? } else { 0 };
        a.db.read(|c| {
            let count = |of: Of| -> Result<BetterCounts> {
                let now = queued(c, of)?;
                Ok(BetterCounts { small: small(&a, c, &who.viewer, of)?.iter().filter(|i| !now.contains(i)).count() as i64, making: of.seen(&a, c, &who.viewer, &now).len() as i64, ready: ready(&a, c, &who.viewer, of)?.len() as i64 })
            };
            let (performers, scenes) = (count(Of::Performer)?, count(Of::Scene)?);
            let waits = match &maker { Some(m) if performers.making + scenes.making > 0 => waits(c, &m.plugin)?, _ => None };
            Ok(Json(BetterOverview { by: maker.map(|m| m.name), performers, scenes, unknown, waits }))
        })
    }).await
}

#[derive(Deserialize, IntoParams)]
struct Most { /** At most this many, 1 to 200 */ limit: Option<usize> }
#[derive(Serialize, ToSchema)]
pub struct BetterList { pub items: Vec<BetterPicture>, pub total: usize }
/// The sharper pictures that wait to be kept or left out, the first made first
#[utoipa::path(get, path = "/better-pictures/{of}", tag = "Better pictures", params(("of" = inline(Of), Path), Most), responses((status = 200, body = BetterList)))]
async fn waiting(State(a): S, who: Who, Path(of): Path<Of>, Query(q): Query<Most>) -> R<Json<BetterList>> {
    who.must_edit()?;
    blocking(move || a.db.read(|c| {
        let mut items = ready(&a, c, &who.viewer, of)?;
        let total = items.len();
        items.truncate(q.limit.unwrap_or(60).clamp(1, 200));
        Ok(Json(BetterList { items, total }))
    })).await
}

/// Which to make sharper. Without `ids`, `scenes` and `performers`: all that are small
#[derive(Deserialize, ToSchema, Default)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"ids": [12]}))]
pub struct BetterAsk {
    /** These, of any size. At most 20,000 */ #[serde(default)] pub ids: Option<Vec<i64>>,
    /** For covers: everything this finds, as for `/scenes/query`. `offset` and `limit` don't count */ #[serde(default)] pub scenes: Option<SceneQuery>,
    /** For photos: everyone this lists, as for `/performers/query` */ #[serde(default)] pub performers: Option<PeopleQuery>,
    /** Only those smaller than 700 pixels */ #[serde(default)] pub small: bool,
    /** Also those that were made before. One that waits to be looked at is made anew, and one that was kept goes back to its original first, as a change that can be undone */ #[serde(default)] pub again: bool,
    /** Only say how many, and make nothing */ #[serde(default)] pub count: bool,
}
#[derive(Serialize, ToSchema)]
pub struct BetterQueued { /** How many are made, or would be */ pub queued: usize, /** How many of those are smaller than 700 pixels */ pub small: usize, /** How many were made before: kept, left out or waiting to be looked at. Passed over, unless asked for again */ pub before: usize, /** How many of those were kept */ pub kept: usize, /** Passed over: they have no picture */ pub without: usize }
/// Makes sharper pictures. They wait to be kept, and nothing changes until then
#[utoipa::path(post, path = "/better-pictures/{of}", tag = "Better pictures", params(("of" = inline(Of), Path)), request_body = BetterAsk, responses((status = 200, body = BetterQueued)))]
async fn make(State(a): S, who: Who, Path(of): Path<Of>, Json(b): Json<BetterAsk>) -> R<Json<BetterQueued>> {
    who.must_edit()?;
    if b.ids.as_ref().is_some_and(|i| i.len() > 20_000) { return Err(Problem::field("ids", "At most 20,000")) }
    if (b.scenes.is_some() && of != Of::Scene) || (b.performers.is_some() && of != Of::Performer) { return Err(Problem::field("of", "That question finds something else")) }
    blocking(move || {
        let Some(m) = maker(&a)? else { return Err(Problem::field("of", "No plugin that makes pictures sharper is on").into()) };
        let ids = match (&b.ids, b.scenes, b.performers) {
            (Some(ids), ..) => { a.db.read(|c| { for i in ids { of.sees(&a, c, &who.viewer, *i)?; } Ok(()) })?; ids.clone() }
            (_, Some(q), _) => a.db.read(|c| crate::scenes::ids(&a, c, &who, &q))?.to_vec(),
            (.., Some(q)) => crate::performers::every(&a, &who, q)?,
            _ => a.db.read(|c| small(&a, c, &who.viewer, of))?,
        };
        let (table, column, _) = of.table();
        // Of each with a picture: the longest side of its original, whether something was made of it before, and that original
        // if the sharper one is in use now.
        type Fact = (i64, bool, Option<String>);
        let facts: HashMap<i64, Fact> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT t.id,coalesce(max(o.width,o.height),max(x.width,x.height),0),m.photo IS NOT NULL,CASE WHEN m.hash=t.{column} THEN m.photo END
            FROM {table} t JOIN pictures x ON x.hash=t.{column}
            LEFT JOIN plugin_media m ON m.item_kind=?1 AND m.item_id=t.id AND m.kind='{KIND}' AND t.{column} IN (m.photo,m.hash)
            LEFT JOIN pictures o ON o.hash=m.photo"))?
            .query_map([of.name()], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?.collect::<rusqlite::Result<_>>()?))?;
        let mut said = BetterQueued { queued: 0, small: 0, before: 0, kept: 0, without: 0 };
        let (mut now, mut back) = (vec![], vec![]);
        for i in ids {
            let Some((size, made, first)) = facts.get(&i) else { said.without += 1; continue };
            said.before += *made as usize;
            said.kept += first.is_some() as usize;
            if *made && !b.again { continue }
            let tiny = (1..SMALL).contains(size);
            said.small += tiny as usize;
            if tiny || !b.small {
                now.push(i);
                if let Some(first) = first { back.push((i, first.clone())); }
            }
        }
        said.queued = now.len();
        if b.count || now.is_empty() { return Ok(Json(said)) }
        // Made from the original, never from what was made of it.
        change(&a, who.id, of, if back.len() == 1 { "Original picture" } else { "Original pictures" }, &back)?;
        // A few that someone waits for come before all others.
        let priority = if b.ids.is_some() && now.len() <= 20 { 70 } else { 20 };
        let gone = a.db.write(|c| {
            let mut gone = vec![];
            for i in &now {
                gone.extend(c.prepare_cached("DELETE FROM plugin_media WHERE item_kind=?1 AND item_id=?2 AND kind=?3 RETURNING plugin,hash")?.query_map(params![of.name(), i, KIND], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?);
                work::add(c, &work::NewJob { kind: "plugin", item: *i, options: options(&m.plugin, of), priority, delay_s: 0 })?;
            }
            // Two with the same picture share one file.
            gone.retain(|(_, h)| !h.is_empty());
            let mut used = c.prepare_cached("SELECT 1 FROM plugin_media WHERE plugin=?1 AND hash=?2")?;
            let mut alone = vec![];
            for g in gone { if !used.exists(params![g.0, g.1])? { alone.push(g); } }
            Ok(alone)
        })?;
        for (plugin, hash) in gone { let _ = std::fs::remove_file(file_of(&a, &plugin, &hash)); }
        a.work.changed();
        Ok(Json(said))
    }).await
}

/// What those that wait are waiting for, when it isn't only their turn. The computer isn't named: who may edit needn't know which there are.
fn waits(c: &Connection, plugin: &str) -> Result<Option<String>> {
    if c.query_row("SELECT place<>'away' FROM plugins WHERE id=?1", [plugin], |r| r.get(0))? { return Ok(None) }
    let all: Vec<(String, Option<i64>)> = c.prepare_cached("SELECT coalesce(w.state,''),w.seen_at FROM plugin_workers p JOIN workers w ON w.id=p.worker WHERE p.plugin=?1 ORDER BY w.id")?.query_map([plugin], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let says = |(state, seen): &(String, Option<i64>)| {
        if crate::wake::asleep(*seen) { return Some("The computer that makes it isn't answering. It starts when that is back".to_string()) }
        if state == &format!("Setting up {plugin}") { return Some("The computer that makes it is setting up the plugin. That takes a while the first time".into()) }
        let failed = state.strip_prefix("Needs attention: ")?.split_once(&format!("{plugin} couldn't be set up ("))?.1;
        Some(if failed.starts_with("its disk is full") { "The disk of the computer that makes it is full, so the plugin can't be set up there. It tries again every ten minutes".into() } else { "The plugin couldn't be set up on the computer that makes it. It tries again every ten minutes. Settings, Workers says more".into() })
    };
    if all.is_empty() { return Ok(Some("No computer is chosen to make it. Choose one in the plugin's settings".into())) }
    // One that is ready is enough.
    let said: Vec<Option<String>> = all.iter().map(says).collect();
    Ok(if said.iter().any(Option::is_none) { None } else { said.into_iter().flatten().next() })
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StopOnly { /** Only this performer's or scene's */ pub id: Option<i64> }
/// Makes no more of those that wait for their turn. What is made already stays to be judged
#[utoipa::path(delete, path = "/better-pictures/{of}", tag = "Better pictures", params(("of" = inline(Of), Path), StopOnly), responses((status = 204)))]
async fn stop(State(a): S, who: Who, Path(of): Path<Of>, Query(q): Query<StopOnly>) -> R<axum::http::StatusCode> {
    who.must_edit()?;
    blocking(move || {
        a.db.write(|c| Ok(c.execute("DELETE FROM jobs WHERE kind='plugin' AND state='waiting' AND json_extract(options,'$.kind')=?1 AND json_extract(options,'$.of')=?2 AND (?3 IS NULL OR item=?3)", params![KIND, of.name(), q.id])?))?;
        a.work.changed();
        Ok(axum::http::StatusCode::NO_CONTENT)
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BetterAnswer { /** These become the photo or cover */ #[serde(default)] pub keep: Vec<i64>, /** These stay as they are, and aren't offered again */ #[serde(default)] pub leave: Vec<i64> }
#[derive(Serialize, ToSchema)]
pub struct BetterDone { /** To undo it, as with any change. None if nothing changed */ pub run: Option<i64>, pub kept: usize }
/// Keeps sharper pictures, or leaves them out
#[utoipa::path(post, path = "/better-pictures/{of}/answer", tag = "Better pictures", params(("of" = inline(Of), Path)), request_body = BetterAnswer, responses((status = 200, body = BetterDone)))]
async fn answer(State(a): S, who: Who, Path(of): Path<Of>, Json(b): Json<BetterAnswer>) -> R<Json<BetterDone>> {
    who.must_edit()?;
    if b.keep.len() + b.leave.len() > 1000 { return Err(Problem::field("keep", "At most 1000")) }
    blocking(move || {
        let (table, column, _) = of.table();
        let made = |c: &Connection, id: i64| -> Result<Option<(String, String)>> {
            of.sees(&a, c, &who.viewer, id)?;
            Ok(c.prepare_cached(&format!("SELECT m.plugin,m.hash FROM plugin_media m JOIN {table} t ON t.id=m.item_id AND t.{column}=m.photo WHERE m.item_kind=?1 AND m.item_id=?2 AND m.kind='{KIND}' AND m.hash<>''"))?
                .query_row(params![of.name(), id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
        };
        let mut new = vec![];
        for id in &b.keep {
            // Its picture changed meanwhile, or it was answered elsewhere: nothing to keep.
            let Some((plugin, hash)) = a.db.read(|c| made(c, *id))? else { continue };
            new.push((*id, pictures::Kept::new(&a, &std::fs::read(file_of(&a, &plugin, &hash))?)?));
        }
        let left = a.db.write(|c| {
            let mut gone = vec![];
            for id in &b.leave {
                let Some((plugin, hash)) = made(c, *id)? else { continue };
                c.execute("UPDATE plugin_media SET hash='',type='',bytes=0 WHERE item_kind=?1 AND item_id=?2 AND kind=?3", params![of.name(), id, KIND])?;
                gone.push(file_of(&a, &plugin, &hash));
            }
            Ok(gone)
        })?;
        for f in left { let _ = std::fs::remove_file(f); }
        let kept = new.len();
        let set = new.iter().map(|(id, k)| (*id, k.hash.clone())).collect::<Vec<_>>();
        a.db.write(|c| { for (_, k) in &new { k.note(c)?; } Ok(()) })?;
        Ok(Json(BetterDone { run: change(&a, who.id, of, if kept == 1 { "Sharper picture" } else { "Sharper pictures" }, &set)?, kept }))
    }).await
}
/// Gives each its picture, as one change.
fn change(a: &App, who: i64, of: Of, what: &str, set: &[(i64, String)]) -> Result<Option<i64>> {
    if set.is_empty() { return Ok(None) }
    let (table, column, _) = of.table();
    let run = a.db.write(|c| {
        let r = lookup::new_run(c, Some(who), what)?;
        let from = format!("person {who}");
        let run = lookup::Run { c, id: r, from: &from };
        for (id, hash) in set {
            run.set(of.name(), *id, column, json!(hash))?;
            c.execute(&format!("UPDATE {table} SET updated_at=?2 WHERE id=?1"), params![id, now()])?;
            c.execute(match of { Of::Performer => "INSERT OR IGNORE INTO run_people VALUES(?1,?2,'filled')", Of::Scene => "INSERT OR IGNORE INTO run_scenes(run_id,scene_id,outcome) VALUES(?1,?2,'filled')" }, [r, *id])?;
        }
        Ok(r)
    })?;
    match of {
        Of::Performer => { a.names_changed()?; if let Err(e) = plugins::passes(a) { tracing::warn!("plugins: {e:#}"); } }
        Of::Scene => a.library_changed(&set.iter().map(|s| s.0).collect::<Vec<_>>())?,
    }
    Ok(Some(run))
}

#[derive(Serialize, ToSchema, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum BetterState { /** It has no picture, or no plugin is on */ None, /** It is small, and can be made sharper */ Small, /** It is large enough, and can be made sharper all the same */ Fine, Making, /** Making it went wrong */ Failed, /** Made, and waiting to be kept */ Ready, /** Left out before */ Left, /** The sharper one is in use */ Kept }
#[derive(Serialize, ToSchema)]
pub struct BetterOne { pub state: BetterState, /** What it waits for, if more than its turn */ #[schema(example = "The computer that makes it is setting up the plugin. That takes a while the first time")] pub waits: Option<String>, /** What the plugin says it is doing */ #[schema(example = "Waiting for room on the graphics card")] pub note: Option<String>, /** The sharper one, when it is ready */ pub src: Option<String> }
/// Where one performer's photo or scene's cover stands
#[utoipa::path(get, path = "/better-pictures/{of}/{id}", tag = "Better pictures", params(("of" = inline(Of), Path), ("id" = i64, Path)), responses((status = 200, body = BetterOne)))]
async fn one(State(a): S, who: Who, Path((of, id)): Path<(Of, i64)>) -> R<Json<BetterOne>> {
    who.must_edit()?;
    blocking(move || {
        let maker = maker(&a)?;
        let (table, column, _) = of.table();
        let now: Option<String> = a.db.read(|c| { of.sees(&a, c, &who.viewer, id)?; Ok(c.query_row(&format!("SELECT {column} FROM {table} WHERE id=?1"), [id], |r| r.get(0))?) })?;
        let Some(now) = now else { return Ok(Json(BetterOne { state: BetterState::None, waits: None, note: None, src: None })) };
        let size: Option<i64> = a.db.read(|c| Ok(c.query_row("SELECT max(width,height) FROM pictures WHERE hash=?1", [&now], |r| r.get(0)).optional()?.flatten()))?;
        let size = size.or_else(|| pictures::original(&a, &now).and_then(|p| pictures::measure(&p).ok()).map(|s| s.0.max(s.1) as i64)).unwrap_or(0);
        a.db.read(|c| {
            let row: Option<(String, String)> = c.prepare_cached("SELECT photo,hash FROM plugin_media WHERE item_kind=?1 AND item_id=?2 AND kind=?3 AND ?4 IN (photo,hash)")?.query_row(params![of.name(), id, KIND, now], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            let (job, at): (Option<String>, Option<i64>) = c.prepare_cached("SELECT state,id FROM jobs WHERE kind='plugin' AND item=?1 AND json_extract(options,'$.kind')=?2 AND json_extract(options,'$.of')=?3 ORDER BY state='failed' LIMIT 1")?.query_row(params![id, KIND, of.name()], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unzip();
            let state = match (&row, job.as_deref()) {
                (Some((_, hash)), _) if *hash == now => BetterState::Kept,
                (Some((_, hash)), _) if !hash.is_empty() => BetterState::Ready,
                (_, Some("waiting" | "running")) => BetterState::Making,
                _ if maker.is_none() => BetterState::None,
                (Some(_), _) => BetterState::Left,
                (None, Some("failed")) => BetterState::Failed,
                _ => if (1..SMALL).contains(&size) { BetterState::Small } else { BetterState::Fine },
            };
            let src = row.filter(|_| state == BetterState::Ready).map(|r| format!("/api/v1/better-pictures/{}/{id}/{}", of.name(), r.1));
            let waits = match &maker { Some(m) if job.as_deref() == Some("waiting") && state == BetterState::Making => waits(c, &m.plugin)?, _ => None };
            let note = at.filter(|_| state == BetterState::Making).and_then(|j| a.work.now.lock().unwrap().get(&j).and_then(|n| n.note.clone()));
            Ok(Json(BetterOne { state, waits, note, src }))
        })
    }).await
}

/// Puts back the picture a sharper one was made from
#[utoipa::path(post, path = "/better-pictures/{of}/{id}/original", tag = "Better pictures", params(("of" = inline(Of), Path), ("id" = i64, Path)), responses((status = 200, body = BetterDone)))]
async fn original(State(a): S, who: Who, Path((of, id)): Path<(Of, i64)>) -> R<Json<BetterDone>> {
    who.must_edit()?;
    blocking(move || {
        let (table, column, _) = of.table();
        let photo = a.db.read(|c| {
            of.sees(&a, c, &who.viewer, id)?;
            Ok(c.query_row(&format!("SELECT m.photo FROM plugin_media m JOIN {table} t ON t.id=m.item_id AND t.{column}=m.hash WHERE m.item_kind=?1 AND m.item_id=?2 AND m.kind='{KIND}'"), params![of.name(), id], |r| r.get::<_, String>(0)).optional()?)
        })?;
        Ok(Json(BetterDone { run: change(&a, who.id, of, "Original picture", &[(id, found(photo)?)])?, kept: 0 }))
    }).await
}

/// A sharper picture that waits for an answer
#[utoipa::path(get, path = "/better-pictures/{of}/{id}/{hash}", tag = "Better pictures", params(("of" = inline(Of), Path), ("id" = i64, Path), ("hash" = String, Path)), responses((status = 200, description = "The picture. It never changes, so keep it", content_type = "image/webp")))]
async fn picture(State(a): S, who: Who, Path((of, id, hash)): Path<(Of, i64, String)>, req: Request) -> R<axum::response::Response> {
    who.must_edit()?;
    let (file, kind) = blocking(move || a.db.read(|c| {
        of.sees(&a, c, &who.viewer, id)?;
        let row: Option<(String, String)> = c.query_row("SELECT plugin,type FROM plugin_media WHERE item_kind=?1 AND item_id=?2 AND kind=?3 AND hash=?4 AND length(hash)=32", params![of.name(), id, KIND, hash], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let (plugin, kind) = found(row)?;
        Ok((file_of(&a, &plugin, &hash), if kind == "image/png" { "image/png" } else if kind == "image/jpeg" { "image/jpeg" } else { "image/webp" }))
    })).await?;
    crate::api::send(file, Some(kind), req, "private, max-age=31536000, immutable").await
}
