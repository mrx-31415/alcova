//! Sharper photos and covers, made by a plugin (docs/v1/plugin-media.md). What it made is used right away, as a change like
//! any other, so it can be undone. The original stays where pictures are kept, and each can go back and forth between the two.
//!
//! They are in `plugin_media`: `photo` is the picture it was made from and `hash` the one made. An empty `hash` says
//! there is nothing to offer for that picture: the plugin had nothing, or someone threw it away.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::db::now;
use crate::index::Viewer;
use crate::performers::PeopleQuery;
use crate::plugins::{self, Fresh, Input, Prepared, folder, kind_plugin, plain_name, working};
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

/// `by` and `at`: who asked for it and when, which makes all that was asked for at once one change.
fn options(plugin: &str, of: Of, by: i64, at: i64, many: bool) -> Value { json!({"plugin": plugin, "kind": KIND, "of": of.name(), "by": by, "at": at, "many": many}) }
/// What the change is called that new pictures come in with by themselves.
const ITSELF: &str = "New pictures made sharper";
/// Those that come in within this time are one change.
const TOGETHER_S: i64 = 12 * 3600;
/// After all that anyone waits for. A new cover may be followed by a better one from a service, so it waits a moment.
const NEW: i64 = 5;
const SETTLED_S: i64 = 120;
/// Asks for the covers and photos that came or changed since this was turned on, and that nothing was made from yet.
pub fn by_itself(a: &App, plugin: &str, who: &Who, s: &plugins::Selection) -> Result<usize> {
    let mut asked = 0;
    for (of, which, since) in [(Of::Scene, s.covers, s.covers_since), (Of::Performer, s.photos, s.photos_since)] {
        let Some(since) = since.filter(|_| which != Fresh::No) else { continue };
        let (table, column, _) = of.table();
        // A picture whose size isn't known yet comes with a later pass, and so does one that is only just there.
        let least = if which == Fresh::Small { SMALL } else { i64::MAX };
        let ids: Vec<i64> = a.db.read(|c| {
            let ids: HashSet<i64> = c.prepare_cached(&format!("SELECT t.id FROM sources s JOIN {table} t ON t.id=s.item JOIN pictures x ON x.hash=t.{column}
                WHERE s.kind=?1 AND s.field='{column}' AND s.at BETWEEN ?2 AND ?3 AND x.width>0 AND max(x.width,x.height)<?4
                AND NOT EXISTS (SELECT 1 FROM plugin_media m WHERE m.item_kind=?1 AND m.item_id=t.id AND m.kind='{KIND}' AND t.{column} IN (m.photo,m.hash))
                AND NOT EXISTS (SELECT 1 FROM jobs j WHERE j.kind='plugin' AND j.item=t.id AND (j.state<>'failed' OR j.created_at>=s.at) AND json_extract(j.options,'$.kind')='{KIND}' AND json_extract(j.options,'$.of')=?1)"))?
                .query_map(params![of.name(), since, now() - SETTLED_S, least], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            Ok(of.seen(a, c, &who.viewer, &ids).into_iter().collect())
        })?;
        if ids.is_empty() { continue }
        let options = json!({"plugin": plugin, "kind": KIND, "of": of.name(), "by": who.id, "itself": true});
        a.db.write(|c| { for i in &ids { work::add(c, &work::NewJob { kind: "plugin", item: *i, options: options.clone(), priority: NEW, delay_s: 0 })?; } Ok(()) })?;
        asked += ids.len();
    }
    if asked > 0 { a.work.changed(); }
    Ok(asked)
}
fn of(options: &Value) -> Result<Of> { Ok(serde_json::from_value(options["of"].clone())?) }

pub fn job(a: &App, item: i64, options: &Value) -> Result<Option<Prepared>> {
    let (id, of) = (kind_plugin(options), of(options)?);
    let Some((m, base, settings)) = working(a, &id, KIND)? else { return Ok(None) };
    let (table, column, _) = of.table();
    // Made again, it is made from the original, never from what was made of it.
    let photo: Option<String> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT coalesce(m.photo,t.{column}) FROM {table} t LEFT JOIN plugin_media m ON m.item_kind=?2 AND m.item_id=t.id AND m.kind='{KIND}' AND m.hash=t.{column} WHERE t.id=?1"))?.query_row(params![item, of.name()], |r| r.get(0)).optional()?.flatten()))?;
    let Some(photo) = photo else { return Ok(None) };
    let Some(path) = pictures::original(a, &photo) else { return Ok(None) };
    let size = pictures::measure(&path)?;
    let bytes = std::fs::metadata(&path)?.len();
    let fields = json!({"kind": KIND, "picture_hash": photo}).as_object().cloned().unwrap_or_default();
    let files = vec![Input { name: "picture".into(), path, hash: photo.clone(), bytes }];
    Ok(Some(Prepared { plugin: id, m, fields, files, settings, ctx: json!({"photo": photo, "base": base, "of": of.name(), "size": [size.0, size.1], "by": options["by"], "at": options["at"], "many": options["many"], "itself": options["itself"]}) }))
}

pub fn result(a: &App, id: &str, item: i64, ctx: &Value, result: &Value, dir: &std::path::Path) -> Result<()> {
    let of = of(ctx)?;
    let (photo, base) = (ctx["photo"].as_str().unwrap_or_default(), ctx["base"].as_str().unwrap_or_default());
    let put = |hash: &str, kind: &str, bytes: u64, (w, h): (u32, u32)| a.db.write(|c| {
        c.execute("INSERT OR REPLACE INTO plugin_media VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,0,?12)", params![of.name(), item, id, KIND, photo, base, hash, kind, bytes as i64, w, h, now()])?;
        Ok(())
    });
    let (table, column, _) = of.table();
    // What was made of the same picture before, and whether that is in use.
    let old: Option<(String, String, bool)> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT m.plugin,m.hash,m.hash=t.{column} FROM plugin_media m JOIN {table} t ON t.id=m.item_id WHERE m.item_kind=?1 AND m.item_id=?2 AND m.kind='{KIND}' AND m.hash<>''"))?.query_row(params![of.name(), item], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?))?;
    if result["media"].is_null() { return if old.is_some_and(|o| o.2) { Ok(()) } else { put("", "", 0, (0, 0)) } }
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
    put(&hash, kind, bytes, (w, h))?;
    // It is used right away. The original stays, and comes back with one press.
    if let Some(by) = ctx["by"].as_i64() {
        let new = pictures::Kept::new(a, &made)?;
        let set = a.db.write(|c| {
            new.note(c)?;
            let now: Option<String> = c.query_row(&format!("SELECT {column} FROM {table} WHERE id=?1"), [item], |r| r.get(0)).optional()?.flatten();
            // Someone may have chosen another meanwhile: that stays.
            let ours = old.as_ref().is_some_and(|o| o.2 && now.as_deref() == Some(&o.1));
            if !ours && now.as_deref() != Some(photo) { return Ok(false) }
            // Undone, it goes back to the original and not to the one made before.
            if ours { c.execute(&format!("UPDATE {table} SET {column}=?2 WHERE id=?1"), params![item, photo])?; }
            Ok(true)
        })?;
        let (what, at) = if ctx["itself"] == true {
            let last: Option<i64> = a.db.read(|c| Ok(c.prepare_cached("SELECT at FROM runs WHERE person_id=?1 AND what=?2 AND undone_at IS NULL AND at>?3 ORDER BY id DESC LIMIT 1")?.query_row(params![by, ITSELF, now() - TOGETHER_S], |r| r.get(0)).optional()?))?;
            (ITSELF, Some(last.unwrap_or_else(now)))
        } else { (if ctx["many"] == true { "Sharper pictures" } else { "Sharper picture" }, ctx["at"].as_i64()) };
        if set { change(a, by, of, what, &[(item, new.hash.clone())], at)?; }
    }
    if let Some((plugin, before, _)) = old.filter(|o| o.1 != hash) && !a.db.read(|c| Ok(c.query_row("SELECT EXISTS(SELECT 1 FROM plugin_media WHERE plugin=?1 AND hash=?2)", [&plugin, &before], |r| r.get::<_, bool>(0))?))? { let _ = std::fs::remove_file(file_of(a, &plugin, &before)); }
    Ok(())
}
fn file_of(a: &App, plugin: &str, hash: &str) -> std::path::PathBuf { folder(a, plugin).join("media").join(&hash[..2]).join(format!("{hash}.picture")) }

/// The plugin that does this, if one is on.
fn maker(a: &App) -> Result<Option<plugins::Maker>> { Ok(plugins::makers(a)?.0.into_iter().find(|m| m.kind == KIND)) }

// Which are small ------------------------------------------------------------------------------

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

/// A picture that a sharper one was made of. One of the two is in use.
#[derive(Serialize, ToSchema)]
pub struct BetterPicture {
    pub id: i64, /** The performer's name or the scene's title */ pub name: Option<String>,
    /** The original, for `/pictures/{hash}` */ pub picture: String,
    /** The sharper one */ #[schema(example = "/api/v1/better-pictures/performer/12/9e107d9d372bb6826bd81d3542a419d6")] pub src: String,
    pub width: i64, pub height: i64, /** Whether the sharper one is in use */ pub used: bool,
}
/// The last made first.
fn all_made(a: &App, c: &Connection, who: &Viewer, of: Of) -> Result<Vec<BetterPicture>> {
    let (table, column, name) = of.table();
    let all: Vec<BetterPicture> = c.prepare_cached(&format!("SELECT t.id,t.{name},m.photo,m.hash,m.width,m.height,t.{column}=m.hash FROM plugin_media m JOIN {table} t ON t.id=m.item_id AND t.{column} IN (m.photo,m.hash)
        WHERE m.item_kind=?1 AND m.kind='{KIND}' AND m.hash<>'' ORDER BY m.made_at DESC,t.id DESC"))?.query_map([of.name()], |r| {
            let (id, hash): (i64, String) = (r.get(0)?, r.get(3)?);
            Ok(BetterPicture { id, name: r.get(1)?, picture: r.get(2)?, src: format!("/api/v1/better-pictures/{}/{id}/{hash}", of.name()), width: r.get(4)?, height: r.get(5)?, used: r.get(6)? })
        })?.collect::<rusqlite::Result<_>>()?;
    let seen = of.seen(a, c, who, &all.iter().map(|b| b.id).collect());
    Ok(all.into_iter().filter(|b| seen.contains(&b.id)).collect())
}

// Requests -------------------------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
pub struct BetterCounts { /** With a small picture, and nothing made from it yet */ pub small: i64, /** Being made, or waiting for it */ pub making: i64, /** A sharper one was made, whether it is in use or not */ pub made: i64 }
#[derive(Serialize, ToSchema)]
pub struct BetterOverview {
    /** The plugin that makes them. Without one that is on there is nothing to do */ pub by: Option<String>,
    pub performers: BetterCounts, pub scenes: BetterCounts,
    /** Pictures waiting for the background size check */ pub unknown: i64,
    /** What those being made wait for, if more than their turn */ pub waits: Option<String>,
}
/// How many photos and covers are small, being made sharper, and made sharper
#[utoipa::path(get, path = "/better-pictures", tag = "Better pictures", responses((status = 200, body = BetterOverview)))]
async fn overview(State(a): S, who: Who) -> R<Json<BetterOverview>> {
    who.must_edit()?;
    blocking(move || {
        let maker = maker(&a)?;
        let unknown = if maker.is_some() { pictures::unmeasured(&a)? } else { 0 };
        a.db.read(|c| {
            let count = |of: Of| -> Result<BetterCounts> {
                let now = queued(c, of)?;
                Ok(BetterCounts { small: small(&a, c, &who.viewer, of)?.iter().filter(|i| !now.contains(i)).count() as i64, making: of.seen(&a, c, &who.viewer, &now).len() as i64, made: all_made(&a, c, &who.viewer, of)?.len() as i64 })
            };
            let (performers, scenes) = (count(Of::Performer)?, count(Of::Scene)?);
            let waits = match &maker { Some(m) if performers.making + scenes.making > 0 => waits(c, &m.plugin)?, _ => None };
            Ok(Json(BetterOverview { by: maker.map(|m| m.name), performers, scenes, unknown, waits }))
        })
    }).await
}

#[derive(Deserialize, IntoParams)]
struct Most { /** At most this many, 1 to 200 */ limit: Option<usize>, /** Pass over this many */ offset: Option<usize> }
#[derive(Serialize, ToSchema)]
pub struct BetterList { pub items: Vec<BetterPicture>, pub total: usize }
/// The pictures that a sharper one was made of, the last made first
#[utoipa::path(get, path = "/better-pictures/{of}", tag = "Better pictures", params(("of" = inline(Of), Path), Most), responses((status = 200, body = BetterList)))]
async fn waiting(State(a): S, who: Who, Path(of): Path<Of>, Query(q): Query<Most>) -> R<Json<BetterList>> {
    who.must_edit()?;
    blocking(move || a.db.read(|c| {
        let items = all_made(&a, c, &who.viewer, of)?;
        let total = items.len();
        let items = items.into_iter().skip(q.offset.unwrap_or(0)).take(q.limit.unwrap_or(60).clamp(1, 200)).collect();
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
    /** Also those that were made before. What is in use stays until the new one is there */ #[serde(default)] pub again: bool,
    /** Of those that were made before, only the ones made with other settings or another version of the plugin */ #[serde(default)] pub changed: bool,
    /** Only say how many, and make nothing */ #[serde(default)] pub count: bool,
}
#[derive(Serialize, ToSchema)]
pub struct BetterQueued { /** How many are made, or would be */ pub queued: usize, /** How many of those are smaller than 700 pixels */ pub small: usize, /** How many were made before. Passed over, unless asked for again */ pub before: usize, /** How many of those with other settings or another version of the plugin */ pub changed: usize, /** Passed over: they have no picture */ pub without: usize }
/// Makes sharper pictures. Each is used as soon as it is made, and the original is kept: all asked for at once is one change that can be undone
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
        let base: String = a.db.read(|c| Ok(c.query_row("SELECT base FROM plugins WHERE id=?1", [&m.plugin], |r| r.get(0))?))?;
        // Of each with a picture: the longest side of its original, and whether something was made of it before, and with the same settings.
        type Fact = (i64, Option<bool>);
        let facts: HashMap<i64, Fact> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT t.id,coalesce(max(o.width,o.height),max(x.width,x.height),0),m.base=?2
            FROM {table} t JOIN pictures x ON x.hash=t.{column}
            LEFT JOIN plugin_media m ON m.item_kind=?1 AND m.item_id=t.id AND m.kind='{KIND}' AND t.{column} IN (m.photo,m.hash)
            LEFT JOIN pictures o ON o.hash=m.photo"))?
            .query_map([of.name(), &base], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?))?;
        let mut said = BetterQueued { queued: 0, small: 0, before: 0, changed: 0, without: 0 };
        let mut now = vec![];
        for i in ids {
            let Some((size, made)) = facts.get(&i) else { said.without += 1; continue };
            said.before += made.is_some() as usize;
            said.changed += (*made == Some(false)) as usize;
            if made.is_some_and(|same| !b.again && (same || !b.changed)) { continue }
            let tiny = (1..SMALL).contains(size);
            said.small += tiny as usize;
            if tiny || !b.small { now.push(i); }
        }
        said.queued = now.len();
        if b.count || now.is_empty() { return Ok(Json(said)) }
        // A few that someone waits for come before all others.
        let priority = if b.ids.is_some() && now.len() <= 20 { 70 } else { 20 };
        let options = options(&m.plugin, of, who.id, crate::db::now(), now.len() > 1);
        a.db.write(|c| {
            let waiting = queued(c, of)?;
            for i in &now {
                if waiting.contains(i) { c.prepare_cached("UPDATE jobs SET priority=max(priority,?4) WHERE kind='plugin' AND state='waiting' AND item=?1 AND json_extract(options,'$.kind')=?2 AND json_extract(options,'$.of')=?3")?.execute(params![i, KIND, of.name(), priority])?; continue }
                // What went wrong before is over: it is tried again.
                c.prepare_cached("DELETE FROM jobs WHERE kind='plugin' AND state='failed' AND item=?1 AND json_extract(options,'$.kind')=?2 AND json_extract(options,'$.of')=?3")?.execute(params![i, KIND, of.name()])?;
                work::add(c, &work::NewJob { kind: "plugin", item: *i, options: options.clone(), priority, delay_s: 0 })?;
            }
            Ok(())
        })?;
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
pub struct BetterAnswer { /** The sharper one becomes the photo or cover */ #[serde(default)] pub keep: Vec<i64>, /** The original stays, and the sharper one is thrown away */ #[serde(default)] pub leave: Vec<i64> }
#[derive(Serialize, ToSchema)]
pub struct BetterDone { /** To undo it, as with any change. None if nothing changed */ pub run: Option<i64>, pub kept: usize }
/// Uses sharper pictures that aren't in use, or throws them away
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
        Ok(Json(BetterDone { run: change(&a, who.id, of, if kept == 1 { "Sharper picture" } else { "Sharper pictures" }, &set, None)?, kept }))
    }).await
}
/// Gives each its picture, as one change. With `at`, it joins the change of that moment: what was asked for at once comes in one by one.
fn change(a: &App, who: i64, of: Of, what: &str, set: &[(i64, String)], at: Option<i64>) -> Result<Option<i64>> {
    if set.is_empty() { return Ok(None) }
    let (table, column, _) = of.table();
    let run = a.db.write(|c| {
        let who = c.query_row("SELECT id FROM people WHERE id=?1", [who], |r| r.get::<_, i64>(0)).optional()?;
        let joined = match at { Some(at) => c.query_row("SELECT id FROM runs WHERE person_id IS ?1 AND what=?2 AND at=?3 AND undone_at IS NULL", params![who, what, at], |r| r.get(0)).optional()?, None => None };
        let r = match joined { Some(r) => r, None => lookup::new_run(c, who, what)? };
        if let Some(at) = at { c.execute("UPDATE runs SET at=?2 WHERE id=?1", [r, at])?; }
        let from = format!("person {}", who.unwrap_or(0));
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
pub enum BetterState { /** It has no picture, or no plugin is on */ None, /** It is small, and can be made sharper */ Small, /** It is large enough, and can be made sharper all the same */ Fine, Making, /** Making it went wrong */ Failed, /** Made, and the original is in use */ Ready, /** Nothing better came of it, or it was thrown away */ Left, /** The sharper one is in use */ Kept }
#[derive(Serialize, ToSchema)]
pub struct BetterOne { pub state: BetterState, /** What it waits for, if more than its turn */ #[schema(example = "The computer that makes it is setting up the plugin. That takes a while the first time")] pub waits: Option<String>, /** What the plugin says it is doing */ #[schema(example = "Waiting for room on the graphics card")] pub note: Option<String>, /** The last try went wrong. What was made before is still there */ pub failed: bool, /** The sharper one, if there is one */ pub src: Option<String>, /** The original it was made from, for `/pictures/{hash}` */ pub original: Option<String>, /** The plugin or its settings changed since: made again, it could come out different */ pub changed: bool }
/// Where one performer's photo or scene's cover stands
#[utoipa::path(get, path = "/better-pictures/{of}/{id}", tag = "Better pictures", params(("of" = inline(Of), Path), ("id" = i64, Path)), responses((status = 200, body = BetterOne)))]
async fn one(State(a): S, who: Who, Path((of, id)): Path<(Of, i64)>) -> R<Json<BetterOne>> {
    who.must_edit()?;
    blocking(move || {
        let maker = maker(&a)?;
        let (table, column, _) = of.table();
        let now: Option<String> = a.db.read(|c| { of.sees(&a, c, &who.viewer, id)?; Ok(c.query_row(&format!("SELECT {column} FROM {table} WHERE id=?1"), [id], |r| r.get(0))?) })?;
        let Some(now) = now else { return Ok(Json(BetterOne { state: BetterState::None, waits: None, note: None, failed: false, src: None, original: None, changed: false })) };
        let size: Option<i64> = a.db.read(|c| Ok(c.query_row("SELECT max(width,height) FROM pictures WHERE hash=?1", [&now], |r| r.get(0)).optional()?.flatten()))?;
        let size = size.or_else(|| pictures::original(&a, &now).and_then(|p| pictures::measure(&p).ok()).map(|s| s.0.max(s.1) as i64)).unwrap_or(0);
        a.db.read(|c| {
            let row: Option<(String, String, bool)> = c.prepare_cached("SELECT m.photo,m.hash,p.base<>m.base FROM plugin_media m JOIN plugins p ON p.id=m.plugin WHERE m.item_kind=?1 AND m.item_id=?2 AND m.kind=?3 AND ?4 IN (m.photo,m.hash)")?.query_row(params![of.name(), id, KIND, now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
            let (job, at): (Option<String>, Option<i64>) = c.prepare_cached("SELECT state,id FROM jobs WHERE kind='plugin' AND item=?1 AND json_extract(options,'$.kind')=?2 AND json_extract(options,'$.of')=?3 ORDER BY state='failed' LIMIT 1")?.query_row(params![id, KIND, of.name()], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unzip();
            let state = match (&row, job.as_deref()) {
                (_, Some("waiting" | "running")) => BetterState::Making,
                (Some((_, hash, _)), _) if *hash == now => BetterState::Kept,
                (Some((_, hash, _)), _) if !hash.is_empty() => BetterState::Ready,
                _ if maker.is_none() => BetterState::None,
                (Some(_), _) => BetterState::Left,
                (None, Some("failed")) => BetterState::Failed,
                _ => if (1..SMALL).contains(&size) { BetterState::Small } else { BetterState::Fine },
            };
            let changed = maker.is_some() && row.as_ref().is_some_and(|r| r.2);
            let (original, src) = row.filter(|r| !r.1.is_empty()).map(|r| (r.0, format!("/api/v1/better-pictures/{}/{id}/{}", of.name(), r.1))).unzip();
            let waits = match &maker { Some(m) if job.as_deref() == Some("waiting") && state == BetterState::Making => waits(c, &m.plugin)?, _ => None };
            let note = at.filter(|_| state == BetterState::Making).and_then(|j| a.work.now.lock().unwrap().get(&j).and_then(|n| n.note.clone()));
            Ok(Json(BetterOne { state, waits, note, failed: job.as_deref() == Some("failed"), src, original, changed }))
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
        Ok(Json(BetterDone { run: change(&a, who.id, of, "Original picture", &[(id, found(photo)?)], None)?, kept: 0 }))
    }).await
}

/// A sharper picture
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
