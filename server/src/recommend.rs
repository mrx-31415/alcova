//! Lists of scenes a plugin makes for a person who asked for them (docs/v1/plugin-recommendations.md). The plugin gets a
//! copy of what that person sees and did, works on it in the background, and hands back whole lists. Pages show the last
//! good ones: no page ever waits for the plugin, and access is checked again each time they are shown.
use crate::auth::{Scope, person};
use crate::db::now;
use crate::for_you::SuggestedFor;
use crate::pages::{self, Page};
use crate::plugins::{self, Prepared};
use crate::{App, index::Viewer, work};
use anyhow::{Context, Result, anyhow, bail, ensure};
use rusqlite::types::Value as Cell;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};

pub const KIND: &str = "recommendations";
pub const LIBRARY: &str = "person.library";
/// The version of the copy a plugin gets.
const FORMAT: i64 = 1;
/// Nothing may have changed for this long before lists are made again, so an evening of rating makes them once.
const QUIET: i64 = 180;
/// From one time to the next, at least. A change waits no longer than this for quiet, either.
const EVERY: i64 = 1800;
/// After it went wrong, with nothing new to try it with.
const REST: i64 = 6 * 3600;
const MOST_BYTES: u64 = 8 << 20;
const MOST_LANES: usize = 12;
const MOST_SCENES: usize = 500;
const MOST_REASONS: usize = 5;

/// What is remembered between looks: whether something changed, and the lists as they are shown.
#[derive(Default)]
pub struct State { changed: Mutex<HashMap<i64, Changed>>, library: Mutex<(u64, String)>, shown: Mutex<HashMap<i64, Arc<Shown>>> }
struct Changed { from: String, /** When it was first seen to differ from what the lists were made from */ since: i64, /** When it last changed */ last: i64 }

// Whose lists --------------------------------------------------------------------------------------

/// The plugin that is on and makes lists, with its name and fingerprint. Only reads, as pages ask for it.
pub fn maker(a: &App) -> Result<Option<(String, String, String)>> {
    let row: Option<(String, String)> = a.db.read(|c| Ok(c.prepare_cached("SELECT id,base FROM plugins WHERE state='on' AND EXISTS(SELECT 1 FROM json_each(granted,'$.adds') WHERE value=?1)")?.query_row([KIND], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))?;
    let Some((id, base)) = row else { return Ok(None) };
    let name = plugins::called(a, &id);
    Ok(Some((id, name, base)))
}
fn options(plugin: &str) -> Value { json!({"plugin": plugin, "kind": KIND}) }
pub fn agreed(a: &App, plugin: &str, who: i64) -> bool {
    a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM plugin_people WHERE person_id=?1 AND plugin=?2")?.exists(params![who, plugin])?)).unwrap_or(false)
}
/// A person's yes, or their no, which also deletes all that was made.
pub fn agree(a: &App, plugin: &str, who: i64, yes: bool) -> Result<()> {
    a.db.write(|c| {
        if yes { c.execute("INSERT OR IGNORE INTO plugin_people(person_id,plugin,since) VALUES(?1,?2,?3)", params![who, plugin, now()])?; return Ok(()) }
        c.execute("DELETE FROM plugin_people WHERE person_id=?1 AND plugin=?2", params![who, plugin])?;
        c.execute("DELETE FROM jobs WHERE kind='plugin' AND item=?1 AND options=?2 AND state<>'running'", params![who, options(plugin).to_string()])?;
        Ok(())
    })?;
    a.recommend.shown.lock().unwrap().remove(&who);
    a.recommend.changed.lock().unwrap().remove(&who);
    if yes { pass(a, plugin, now()) } else { tidy(a, plugin) }
}
pub fn store(a: &App, plugin: &str, who: i64) -> std::path::PathBuf { plugins::folder(a, plugin).join("store").join(format!("person-{who}")) }
/// What this person brought the plugin, as it lies in their folder for it, and Alcova's own note beside it.
const BROUGHT: (&str, &str) = ("brought.json", "brought.about.json");
pub const MOST_BROUGHT: usize = 20 << 20;
#[derive(Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct GivenFile { /** When it was given */ pub at: i64, /** How many answers in it the plugin could use. None until it looked */ pub used: Option<u64>, /** How many are about things that aren't here */ pub missing: Option<u64>, /** Tells one file from another */ mark: String }
pub fn brought(a: &App, plugin: &str, who: i64) -> Option<GivenFile> { serde_json::from_slice(&std::fs::read(store(a, plugin, who).join(BROUGHT.1)).ok()?).ok() }
/// Written aside and then put in place, so the plugin never reads half a file.
fn put(dir: &Path, name: &str, text: &[u8]) -> Result<()> {
    let part = dir.join(format!(".{name}.part"));
    if part.symlink_metadata().is_ok() { std::fs::remove_file(&part)?; }
    std::fs::OpenOptions::new().write(true).create_new(true).open(&part).and_then(|mut f| std::io::Write::write_all(&mut f, text))?;
    Ok(std::fs::rename(&part, dir.join(name))?)
}
/// Keeps what a person brought, or with nothing takes it back. New lists are made from it at once.
pub fn bring(a: &App, plugin: &str, who: i64, text: Option<&[u8]>) -> Result<()> {
    let dir = store(a, plugin, who);
    match text {
        Some(text) => {
            std::fs::create_dir_all(&dir)?;
            put(&dir, BROUGHT.0, text)?;
            put(&dir, BROUGHT.1, &serde_json::to_vec(&GivenFile { at: now(), used: None, missing: None, mark: format!("{}.{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos(), text.len()) })?)?;
        }
        None => for name in [BROUGHT.0, BROUGHT.1] { match std::fs::remove_file(dir.join(name)) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()), _ => {} } },
    }
    a.db.write(|c| work::add(c, &work::NewJob { kind: "plugin", item: who, options: options(plugin), priority: 20, delay_s: 0 }))?;
    a.work.changed();
    Ok(())
}
/// Deletes what a plugin kept about people who no longer want it. A job still running is stopped first, so this looks again later.
fn tidy(a: &App, plugin: &str) -> Result<()> {
    let Ok(all) = std::fs::read_dir(plugins::folder(a, plugin).join("store")) else { return Ok(()) };
    for e in all.flatten() {
        let Some(who) = e.file_name().to_str().and_then(|n| n.strip_prefix("person-")?.parse::<i64>().ok()) else { continue };
        let busy = || a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM jobs WHERE kind='plugin' AND item=?1 AND options=?2 AND state='running'")?.exists(params![who, options(plugin).to_string()])?));
        if !agreed(a, plugin, who) && !busy()? { std::fs::remove_dir_all(e.path())?; }
    }
    Ok(())
}

// When ---------------------------------------------------------------------------------------------

/// What lists are made from, as numbers that differ when it does.
fn made_from(a: &App, c: &Connection, who: &Viewer, base: &str, brought: Option<&GivenFile>) -> Result<String> {
    let one = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> Result<String> { Ok(c.prepare_cached(sql)?.query_row(p, |r| r.get(0))?) };
    let at = a.revision.load(Relaxed);
    let mut library = a.recommend.library.lock().unwrap();
    // Counting the library's rows takes a moment, and it says when it changed.
    if library.0 != at || library.1.is_empty() {
        *library = (at, one("SELECT concat_ws('.',(SELECT concat_ws('.',count(*),max(id),max(updated_at),sum(organized)) FROM scenes),(SELECT count(*) FROM scene_tags),(SELECT count(*) FROM scene_performers),(SELECT concat_ws('.',count(*),max(updated_at)) FROM performers),
            (SELECT concat_ws('.',count(*),max(updated_at)) FROM tags),(SELECT count(*) FROM tag_parents),(SELECT concat_ws('.',count(*),max(updated_at)) FROM studios),(SELECT concat_ws('.',count(*),max(id)) FROM markers),(SELECT concat_ws('.',count(*),count(missing_since),count(duration)) FROM files))", &[])?);
    }
    let mine = one("SELECT concat_ws('.',(SELECT concat_ws('.',count(*),max(id)) FROM history WHERE person_id=?1),(SELECT concat_ws('.',count(*),sum(rating*(item%9973+7)*(length(kind)+3))) FROM ratings WHERE person_id=?1),
        (SELECT concat_ws('.',count(*),sum((item%99991+7)*(length(kind)+3))) FROM favorites WHERE person_id=?1),(SELECT max(updated_at) FROM progress WHERE person_id=?1))", &[&who.person])?;
    Ok(format!("{base}{}{}/{mine}{}", pages::access(who), library.1, brought.map(|b| format!("/{}", b.mark)).unwrap_or_default()))
}
/// Queues new lists for those whose taste or library changed, once it is quiet.
pub fn pass(a: &App, plugin: &str, now: i64) -> Result<()> {
    tidy(a, plugin)?;
    let Some((id, _, base)) = maker(a)?.filter(|m| m.0 == plugin) else { return Ok(()) };
    type Row = (i64, Option<i64>, Option<String>, Option<String>);
    let all: Vec<Row> = a.db.read(|c| Ok(c.prepare_cached("SELECT person_id,tried_at,made_from,error FROM plugin_people WHERE plugin=?1")?.query_map([&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?))?;
    for (who, tried, made, error) in all {
        let Some(p) = a.db.read(|c| person(c, who, Scope::Read, None))? else { continue };
        let from = a.db.read(|c| made_from(a, c, &p.viewer, &base, brought(a, &id, who).as_ref()))?;
        let due = {
            let mut all = a.recommend.changed.lock().unwrap();
            if made.as_ref() == Some(&from) && error.is_none() { all.remove(&who); continue }
            let known = all.contains_key(&who);
            let e = all.entry(who).or_insert_with(|| Changed { from: from.clone(), since: now, last: now });
            if e.from != from { e.from = from; e.last = now; }
            let waited = tried.is_none_or(|t| now - t >= if error.is_some() && e.last <= t { REST } else { EVERY });
            tried.is_none() || known && waited && (now - e.last >= QUIET && !work::playing(a) || now - e.since >= EVERY)
        };
        if due { a.db.write(|c| work::add(c, &work::NewJob { kind: "plugin", item: who, options: options(&id), priority: 20, delay_s: 0 }))?; a.work.changed(); }
    }
    Ok(())
}
/// Now and then, for the plugin that makes lists. One that is off keeps nothing of those who took their yes back.
pub fn passes(a: &App) -> Result<()> { match maker(a)? { Some((id, ..)) => pass(a, &id, now()), None => Ok(()) } }

// The job ------------------------------------------------------------------------------------------

pub fn job(a: &App, who: i64, options: &Value) -> Result<Option<Prepared>> {
    let id = plugins::kind_plugin(options);
    let Some((m, base, settings)) = plugins::working(a, &id, KIND)? else { return Ok(None) };
    if !agreed(a, &id, who) { return Ok(None) }
    let Some(p) = a.db.read(|c| person(c, who, Scope::Read, None))? else { return Ok(None) };
    let at = now();
    // Read before the copy is made: a change meanwhile makes the lists older, never newer, than they say.
    let given = brought(a, &id, who);
    let from = a.db.read(|c| made_from(a, c, &p.viewer, &base, given.as_ref()))?;
    a.db.write(|c| Ok(c.execute("UPDATE plugin_people SET tried_at=?3,error=NULL WHERE person_id=?1 AND plugin=?2", params![who, id, at])?))?;
    let fields = json!({"kind": KIND, "at": at}).as_object().cloned().unwrap_or_default();
    Ok(Some(Prepared { plugin: id, m, fields, files: vec![], settings, ctx: json!({"at": at, "from": from, "brought": given.map(|b| b.mark)}) }))
}

const TABLES: &str = "PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF;
CREATE TABLE about(format INTEGER NOT NULL, at INTEGER NOT NULL);
CREATE TABLE studios(id INTEGER PRIMARY KEY, name TEXT, parent_id INTEGER, rating INTEGER, favorite INTEGER);
CREATE TABLE tags(id INTEGER PRIMARY KEY, name TEXT, category TEXT, category_group TEXT, category_service TEXT, category_id TEXT, rating INTEGER, favorite INTEGER);
CREATE TABLE tag_parents(tag_id INTEGER, parent_id INTEGER);
CREATE TABLE tag_ids(tag_id INTEGER, service TEXT, id TEXT);
CREATE TABLE stash_ids(kind TEXT, stash_id TEXT, item INTEGER);
CREATE TABLE performers(id INTEGER PRIMARY KEY, name TEXT, gender TEXT, birthdate TEXT, country TEXT, ethnicity TEXT, eye_color TEXT, hair_color TEXT, height_cm INTEGER, weight_kg INTEGER, measurements TEXT, breast_type TEXT, tattoos TEXT, piercings TEXT, rating INTEGER, favorite INTEGER);
CREATE TABLE scenes(id INTEGER PRIMARY KEY, title TEXT, details TEXT, date TEXT, studio_id INTEGER, organized INTEGER, created_at INTEGER, playable INTEGER, duration REAL, width INTEGER, height INTEGER, bit_rate INTEGER, rating INTEGER, favorite INTEGER, watched REAL);
CREATE TABLE scene_performers(scene_id INTEGER, performer_id INTEGER);
CREATE TABLE scene_tags(scene_id INTEGER, tag_id INTEGER);
CREATE TABLE moments(id INTEGER PRIMARY KEY, scene_id INTEGER, seconds REAL, end_seconds REAL, tag_id INTEGER);
CREATE TABLE moment_tags(moment_id INTEGER, tag_id INTEGER);
CREATE TABLE history(scene_id INTEGER, what TEXT, at INTEGER);
BEGIN;";
/// Copies rows that `keep` lets through, changed or not.
fn copy(c: &Connection, to: &Connection, table: &str, sql: &str, with: &[&dyn rusqlite::ToSql], mut keep: impl FnMut(&mut [Cell]) -> bool) -> Result<()> {
    let mut q = c.prepare(sql)?;
    let n = q.column_count();
    let mut add = to.prepare(&format!("INSERT INTO {table} VALUES({})", vec!["?"; n].join(",")))?;
    let mut rows = q.query(with)?;
    while let Some(r) = rows.next()? {
        let mut row = (0..n).map(|i| r.get::<_, Cell>(i)).collect::<rusqlite::Result<Vec<_>>>()?;
        if keep(&mut row) { add.execute(rusqlite::params_from_iter(row))?; }
    }
    Ok(())
}
fn id(c: &Cell) -> i64 { if let Cell::Integer(i) = c { *i } else { 0 } }
/// What a person sees and did, as a small database of its own. Nothing of scenes that are hidden from them, nothing about
/// anyone else, and no files, folders or paths.
pub fn snapshot(a: &App, who: &Viewer, at: i64, file: &Path) -> Result<()> {
    let to = Connection::open(file)?;
    to.execute_batch(TABLES)?;
    to.execute("INSERT INTO about VALUES(?1,?2)", [FORMAT, at])?;
    a.db.read(|c| {
        let all: Vec<i64> = c.prepare("SELECT id FROM scenes")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let seen: HashSet<i64> = a.index.seen(who, all).into_iter().collect();
        let (mut performers, mut tags, mut studios, mut moments) = (HashSet::new(), HashSet::new(), HashSet::new(), HashSet::new());
        let me: &[&dyn rusqlite::ToSql] = &[&who.person];
        copy(c, &to, "scenes", "SELECT s.id,s.title,s.details,s.date,s.studio_id,s.organized,s.created_at,f.id IS NOT NULL AND f.missing_since IS NULL,f.duration,f.width,f.height,f.bit_rate,
            (SELECT rating FROM ratings WHERE person_id=?1 AND kind='scene' AND item=s.id),EXISTS(SELECT 1 FROM favorites WHERE person_id=?1 AND kind='scene' AND item=s.id),(SELECT watched FROM progress WHERE person_id=?1 AND scene_id=s.id)
            FROM scenes s LEFT JOIN files f ON f.id=s.file_id", me, |r| { let k = seen.contains(&id(&r[0])); if k { studios.insert(id(&r[4])); } k })?;
        copy(c, &to, "scene_performers", "SELECT scene_id,performer_id FROM scene_performers", &[], |r| { let k = seen.contains(&id(&r[0])); if k { performers.insert(id(&r[1])); } k })?;
        copy(c, &to, "scene_tags", "SELECT scene_id,tag_id FROM scene_tags", &[], |r| { let k = seen.contains(&id(&r[0])); if k { tags.insert(id(&r[1])); } k })?;
        copy(c, &to, "moments", "SELECT id,scene_id,seconds,end_seconds,tag_id FROM markers", &[], |r| { let k = seen.contains(&id(&r[1])); if k { moments.insert(id(&r[0])); tags.insert(id(&r[4])); } k })?;
        copy(c, &to, "moment_tags", "SELECT marker_id,tag_id FROM marker_tags", &[], |r| { let k = moments.contains(&id(&r[0])); if k { tags.insert(id(&r[1])); } k })?;
        // Someone who sees everything also has the tags and studios that only hold others.
        let everything = who.libraries.is_none();
        copy(c, &to, "studios", "SELECT id,name,parent_id,(SELECT rating FROM ratings WHERE person_id=?1 AND kind='studio' AND item=s.id),EXISTS(SELECT 1 FROM favorites WHERE person_id=?1 AND kind='studio' AND item=s.id) FROM studios s", me,
            |r| { if !everything && !studios.contains(&id(&r[2])) { r[2] = Cell::Null; } everything || studios.contains(&id(&r[0])) })?;
        copy(c, &to, "tags", "SELECT t.id,t.name,k.name,k.grp,k.service,k.external_id,(SELECT rating FROM ratings WHERE person_id=?1 AND kind='tag' AND item=t.id),EXISTS(SELECT 1 FROM favorites WHERE person_id=?1 AND kind='tag' AND item=t.id) FROM tags t LEFT JOIN tag_categories k ON k.id=t.category_id", me, |r| everything || tags.contains(&id(&r[0])))?;
        copy(c, &to, "tag_parents", "SELECT child_id,parent_id FROM tag_parents", &[], |r| everything || tags.contains(&id(&r[0])) && tags.contains(&id(&r[1])))?;
        copy(c, &to, "tag_ids", "SELECT item,service,id FROM external_ids WHERE kind='tag'", &[], |r| everything || tags.contains(&id(&r[0])))?;
        copy(c, &to, "performers", "SELECT id,name,gender,birthdate,country,ethnicity,eye_color,hair_color,height_cm,weight_kg,measurements,breast_type,tattoos,piercings,(SELECT rating FROM ratings WHERE person_id=?1 AND kind='performer' AND item=p.id),EXISTS(SELECT 1 FROM favorites WHERE person_id=?1 AND kind='performer' AND item=p.id) FROM performers p", me, |r| performers.contains(&id(&r[0])))?;
        // What things were called in the Stash they came from: the one most came from, as numbers of two would mix.
        copy(c, &to, "stash_ids", "SELECT kind,stash_id,item FROM stash_links WHERE kind<>'moment' AND stash=(SELECT stash FROM stash_links GROUP BY stash ORDER BY count(*) DESC,stash LIMIT 1)", &[],
            |r| { let i = id(&r[2]); match &r[0] { Cell::Text(k) if k == "scene" => seen.contains(&i), Cell::Text(k) if k == "performer" => performers.contains(&i) || everything, Cell::Text(k) if k == "studio" => everything || studios.contains(&i), _ => everything || tags.contains(&i) } })?;
        copy(c, &to, "history", "SELECT scene_id,what,at FROM history WHERE person_id=?1 ORDER BY at", me, |r| seen.contains(&id(&r[0])))?;
        Ok(())
    })?;
    to.execute_batch("COMMIT")?;
    Ok(())
}

// What comes back ----------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Why { /** Someone in it */ Performer, /** Someone in it is like this one */ LikePerformer, Studio, Tag, /** It is like this scene */ LikeScene, /** The person liked it before */ LikedBefore }
impl Why {
    pub fn told(self) -> SuggestedFor { match self { Self::Performer => SuggestedFor::Performer, Self::LikePerformer => SuggestedFor::LikePerformer, Self::Studio => SuggestedFor::Studio, Self::Tag => SuggestedFor::Tag, Self::LikeScene => SuggestedFor::LikeScene, Self::LikedBefore => SuggestedFor::LikedBefore } }
    pub fn kind(self) -> &'static str { match self { Self::Performer | Self::LikePerformer => "performers", Self::Studio => "studios", Self::Tag => "tags", Self::LikeScene | Self::LikedBefore => "scenes" } }
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Reason { pub why: Why, pub id: i64 }
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Pick { pub id: i64, #[serde(default)] pub reasons: Vec<Reason> }
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Lane { pub id: String, pub name: String, #[serde(default)] pub about: String, pub scenes: Vec<Pick> }

/// What became of what the person brought.
#[derive(Debug, Deserialize)] #[serde(deny_unknown_fields)] pub struct Used { used: u64, missing: u64 }
/// The lists, if all of them keep to the rules.
pub fn check(text: &[u8]) -> Result<(Vec<Lane>, Vec<Page>, Option<Used>)> {
    #[derive(Deserialize)] #[serde(deny_unknown_fields)] struct Edition { lanes: Vec<Lane>, #[serde(default)] pages: Vec<Page>, #[serde(default)] brought: Option<Used> }
    let Edition { mut lanes, pages, brought } = serde_json::from_slice(text).map_err(|e| anyhow!("Its lists can't be read: {e}"))?;
    ensure!((1..=MOST_LANES).contains(&lanes.len()), "It made {} lists, not 1 to {MOST_LANES}", lanes.len());
    let mut ids = HashSet::new();
    let line = |s: &str, most: usize| s.chars().count() <= most && !s.chars().any(char::is_control);
    for l in &mut lanes {
        (l.name, l.about) = (l.name.trim().into(), l.about.trim().into());
        ensure!((1..=40).contains(&l.id.len()) && l.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "A list's id must be 1 to 40 lowercase letters, digits and dashes");
        ensure!(ids.insert(l.id.clone()), "It made two lists called {}", l.id);
        ensure!(!l.name.is_empty() && line(&l.name, 40), "The name of {} must be one line of 1 to 40 characters", l.id);
        ensure!(line(&l.about, 140), "What {} is about must be one line of at most 140 characters", l.id);
        ensure!(l.scenes.len() <= MOST_SCENES, "{} has {} scenes, more than {MOST_SCENES}", l.id, l.scenes.len());
        let mut had = HashSet::new();
        for s in &l.scenes {
            ensure!(had.insert(s.id), "{} has a scene twice", l.id);
            ensure!(s.reasons.len() <= MOST_REASONS, "A scene in {} has {} reasons, more than {MOST_REASONS}", l.id, s.reasons.len());
        }
    }
    pages::check(&pages)?;
    Ok((lanes, pages, brought))
}
pub fn result(a: &App, plugin: &str, who: i64, ctx: &Value, result: &Value, dir: &Path) -> Result<()> {
    let name = result["file"].as_str().filter(|n| plugins::plain_name(n)).ok_or_else(|| anyhow!("Its result named no file in its folder"))?;
    let file = dir.join(name);
    let about = std::fs::symlink_metadata(&file).map_err(|_| anyhow!("The file {name} it named isn't there"))?;
    ensure!(about.is_file(), "{name} isn't a file");
    if about.len() > MOST_BYTES { bail!("Its lists take {} MB, more than {}", about.len() >> 20, MOST_BYTES >> 20) }
    let (lanes, pages, used) = check(&std::fs::read(&file).context("reading its lists")?)?;
    // Someone who said no meanwhile has no row, and gets nothing.
    ensure!(pages.is_empty() || plugins::working(a, plugin, pages::KIND)?.is_some(), "It made pages without asking to add them");
    a.db.write(|c| {
        if c.execute("UPDATE plugin_people SET lanes=?3,made_from=?4,made_at=?5,error=NULL WHERE person_id=?1 AND plugin=?2", params![who, plugin, serde_json::to_string(&lanes)?, ctx["from"].as_str(), ctx["at"].as_i64()])? > 0 { pages::keep(c, plugin, who, &pages)?; }
        Ok(())
    })?;
    // Said of the file that was read, unless there is another by now.
    if let Some(u) = used && let Some(b) = brought(a, plugin, who).filter(|b| ctx["brought"] == b.mark) { put(&store(a, plugin, who), BROUGHT.1, &serde_json::to_vec(&GivenFile { used: Some(u.used), missing: Some(u.missing), ..b })?)?; }
    let _ = a.work.events.send(work::Event::Library(a.revision.load(Relaxed)));
    Ok(())
}
/// What went wrong is told to the person, and the lists they have stay.
pub fn failed(a: &App, plugin: &str, who: i64, why: &str) -> Result<()> {
    a.db.write(|c| Ok(c.execute("UPDATE plugin_people SET error=?3 WHERE person_id=?1 AND plugin=?2", params![who, plugin, why])?)).map(drop)
}

// Showing ------------------------------------------------------------------------------------------

/// A person's lists with only what they may see now, and only what can be played.
pub struct Shown { key: (Viewer, u64, u64, String, i64), pub lanes: Vec<Lane> }
#[derive(Default)]
pub struct Standing { pub agreed: bool, pub made_at: Option<i64>, pub error: Option<String> }
pub fn standing(c: &Connection, plugin: &str, who: i64) -> Result<Standing> {
    let row = |r: &Row| Ok(Standing { agreed: true, made_at: r.get(0)?, error: r.get(1)? });
    Ok(c.prepare_cached("SELECT made_at,error FROM plugin_people WHERE person_id=?1 AND plugin=?2")?.query_row(params![who, plugin], row).optional()?.unwrap_or_default())
}
/// How far the plugin is with this person's lists: None when it isn't at them.
pub fn progress(a: &App, c: &Connection, plugin: &str, who: i64) -> Result<Option<f64>> {
    let job: Option<i64> = c.prepare_cached("SELECT id FROM jobs WHERE kind='plugin' AND item=?1 AND options=?2 AND state IN ('waiting','running') ORDER BY state LIMIT 1")?.query_row(params![who, options(plugin).to_string()], |r| r.get(0)).optional()?;
    Ok(job.map(|j| a.work.now.lock().unwrap().get(&j).and_then(|n| n.done).unwrap_or(0.0)))
}
pub fn shown(a: &App, c: &Connection, plugin: &str, who: &Viewer, made_at: i64) -> Result<Arc<Shown>> {
    let key = (who.clone(), a.revision.load(Relaxed), a.mine_revision(who.person), plugin.to_string(), made_at);
    if let Some(s) = a.recommend.shown.lock().unwrap().get(&who.person) && s.key == key { return Ok(s.clone()) }
    let text: Option<String> = c.prepare_cached("SELECT lanes FROM plugin_people WHERE person_id=?1 AND plugin=?2")?.query_row(params![who.person, plugin], |r| r.get(0)).optional()?.flatten();
    let mut lanes: Vec<Lane> = text.map(|t| serde_json::from_str(&t)).transpose()?.unwrap_or_default();
    // Playable, and not played since the lists were made: they say what to watch next.
    let mut good = c.prepare_cached("SELECT 1 FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id=?1 AND f.missing_since IS NULL AND NOT EXISTS(SELECT 1 FROM history WHERE person_id=?2 AND scene_id=s.id AND what='play' AND at>=?3)")?;
    let mut fine: HashMap<i64, bool> = HashMap::new();
    // Names on scenes this person doesn't see are hidden from them too.
    let mut known: HashMap<&str, HashSet<i64>> = HashMap::new();
    if who.libraries.is_some() {
        for r in lanes.iter().flat_map(|l| &l.scenes).flat_map(|s| &s.reasons) { known.entry(r.why.kind()).or_default().insert(r.id); }
        for (kind, ids) in &mut known { *ids = if *kind == "scenes" { a.index.seen(who, ids.iter().copied().collect()).into_iter().collect() } else { a.index.known(c, who, kind, ids) }; }
    }
    for l in &mut lanes {
        let may: HashSet<i64> = a.index.seen(who, l.scenes.iter().map(|s| s.id).collect()).into_iter().collect();
        let mut kept = vec![];
        for mut s in std::mem::take(&mut l.scenes) {
            if !may.contains(&s.id) || !match fine.get(&s.id) { Some(f) => *f, None => { let f = good.exists(params![s.id, who.person, made_at])?; fine.insert(s.id, f); f } } { continue }
            if who.libraries.is_some() { s.reasons.retain(|r| known.get(r.why.kind()).is_some_and(|k| k.contains(&r.id))); }
            kept.push(s);
        }
        l.scenes = kept;
    }
    let s = Arc::new(Shown { key, lanes });
    a.recommend.shown.lock().unwrap().insert(who.person, s.clone());
    Ok(s)
}
