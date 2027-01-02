//! Keeping Alcova in step with a connected Stash after the first copy. Each sync reads all of Stash the way the copy
//! does, checks it the same way, and compares each field of what is linked with the value both sides last agreed on:
//! what only Stash changed is brought here, what both changed waits for someone's choice, and what only Alcova changed
//! stays, for sending back later. New things come as in the copy; what is gone from Stash is marked, never deleted.
//! A sync that finds nothing writes nothing; one that does is a run under Changes that can be undone.
use crate::index::Viewer;
use crate::lookup::{self, Run};
use crate::stash_copy::{self, Brought, Copying, Mode, Synced, Unchanged};
use crate::stash_live::Saved;
use crate::{App, db, work};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params, functions::FunctionFlags};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use utoipa::ToSchema;

/// How often, and whether at all.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug, PartialEq)]
pub struct Every { pub on: bool, pub every_minutes: i64 }
impl Default for Every { fn default() -> Self { Every { on: true, every_minutes: 60 } } }

/// How the last sync went.
#[derive(Serialize, Deserialize, ToSchema, Clone, Default, Debug)]
pub struct LastSync {
    pub at: i64, pub seconds: f64,
    /** Whether Stash could be read. If not, `error` says why and the next sync carries on */ pub ok: bool, pub error: Option<String>,
    /** For `/runs/{id}/undo`. None when nothing changed */ pub run: Option<i64>,
    /** What came that is new, or newly matched here */ pub brought: Option<Brought>, pub synced: Option<Synced>,
    /** `file`, `download` or `api`, as for the copy */ pub route: Option<String>,
}
/// Keeping in step: whether, how often, how it goes and what waits.
#[derive(Serialize, ToSchema, Clone, Default, Debug)]
pub struct SyncState {
    #[serde(flatten)] pub every: Every,
    /** Sending what changes here back to Stash */ pub send: crate::stash_send::Sending,
    /** How the last turn of sending went */ pub last_send: Option<crate::stash_send::LastSend>,
    /** Changes that didn't go: refused, referring to something Stash lacks, or waiting */ pub not_sent: Vec<crate::stash_send::NotSent>,
    /** The sync that runs now */ pub now: Option<Copying>, pub last: Option<LastSync>,
    /** When the next one starts by itself */ pub next_at: Option<i64>,
    /** Fields waiting for someone's choice */ pub choices: i64,
    /** Things linked to Stash that are no longer there */ pub gone: i64,
    /** Changes here Stash doesn't have yet: with sending on, the next sync sends them */ pub waiting: usize,
}

/// The sync that runs now, by data folder: tests run several servers in one program.
static NOW: Mutex<BTreeMap<PathBuf, Copying>> = Mutex::new(BTreeMap::new());
fn show(a: &App, f: impl FnOnce(&mut Copying)) {
    let Some(share) = NOW.lock().unwrap().get_mut(&a.data).map(|n| { let was = n.phase.clone(); f(n); if n.phase != was { n.since = db::now(); } (n.of > 0).then(|| n.done as f64 / n.of as f64) }) else { return };
    for x in a.work.now.lock().unwrap().values_mut().filter(|x| x.kind == "stash") { x.done = share; }
    let _ = a.work.events.send(work::Event::Work);
}

/// Makes the next sync stop halfway, for tests: nothing it did may stay.
/// By data folder: tests run several servers in one program.
#[cfg(test)]
pub static HALFWAY: Mutex<Option<PathBuf>> = Mutex::new(None);
const JOB: fn() -> Value = || json!({"sync": true});
pub fn is_sync(options: &Value) -> bool { options["sync"] == json!(true) }

/// Starts a sync after `delay_s`, or sooner if one is waiting already: there is only ever one.
pub fn schedule(a: &App, delay_s: i64) -> Result<()> {
    a.db.write(|c| work::add(c, &work::NewJob { kind: "stash", item: 0, options: JOB(), priority: 40, delay_s }).map(drop))?;
    a.work.changed();
    Ok(())
}
/// One more sync before the connection ends, ahead of that.
pub fn last(a: &App) -> Result<()> {
    a.db.write(|c| work::add(c, &work::NewJob { kind: "stash", item: 0, options: JOB(), priority: 70, delay_s: 0 }).map(drop))
}
/// No sync starts by itself any more; what came stays.
pub fn stop(a: &App) -> Result<()> {
    a.db.write(|c| Ok(c.execute("DELETE FROM jobs WHERE kind='stash' AND state='waiting' AND json_extract(options,'$.sync')", [])?))?;
    Ok(())
}
/// At start: a sync that is on gets its next turn, a minute after starting so it doesn't slow that.
pub fn resume(a: &App) -> Result<()> {
    let s: Option<Saved> = a.db.setting("stash")?;
    let Some(s) = s.filter(|s| s.sync.on && s.left.is_none()) else { return Ok(()) };
    if a.db.read(|c| stash_copy::copied(c, &s.id))?.is_some() { schedule(a, 60)?; }
    Ok(())
}

pub fn state(a: &App, s: &Saved) -> Result<SyncState> {
    let (next_at, choices, gone) = a.db.read(|c| Ok((
        c.query_row("SELECT min(run_after) FROM jobs WHERE kind='stash' AND state='waiting' AND json_extract(options,'$.sync')", [], |r| r.get(0))?,
        c.query_row("SELECT count(*) FROM stash_choices WHERE stash=?1", [&s.id], |r| r.get(0))?,
        c.query_row("SELECT count(*) FROM stash_links WHERE stash=?1 AND gone_at IS NOT NULL", [&s.id], |r| r.get(0))?,
    )))?;
    let not_sent = a.db.read(|c| crate::stash_send::not_sent(c, &s.id))?;
    let last_send: Option<crate::stash_send::LastSend> = a.db.setting("stash_send")?;
    // Edits before the last turn of sending were sent, or are a choice or not sent; with sending off, all since the copy.
    let edited = match (&last_send, s.send.on) {
        (Some(l), true) => Some(l.at),
        _ => a.db.read(|c| Ok(c.query_row("SELECT max(r.at) FROM runs r WHERE r.id=?1", [stash_copy::copied(c, &s.id)?], |r| r.get::<_, Option<i64>>(0))?))?,
    };
    let waiting = match (edited, owner(a, s)) { (Some(e), Ok(o)) => a.db.read(|c| crate::stash_send::waiting(c, &s.id, o, &s.send, e))?, _ => 0 };
    Ok(SyncState { every: s.sync.clone(), send: s.send.clone(), last_send, not_sent, waiting, now: NOW.lock().unwrap().get(&a.data).cloned(), last: a.db.setting("stash_sync")?, next_at, choices, gone })
}

/// The job: one sync, then the next one is planned. A Stash that can't be read is only noted.
pub fn work(a: &Arc<App>, job: i64) -> Result<()> {
    let Some(saved) = a.db.setting::<Saved>("stash")?.filter(|s| s.left.is_none()) else { return Ok(()) };
    if a.db.read(|c| stash_copy::copied(c, &saved.id))?.is_none() { return Ok(()); }
    NOW.lock().unwrap().insert(a.data.clone(), Copying { state: "running".into(), phase: Some("reading".into()), at: db::now(), ..Default::default() });
    let took = std::time::Instant::now();
    let done = sync(a, job, &saved);
    let now = NOW.lock().unwrap().remove(&a.data).unwrap_or_default();
    let mut last = LastSync { at: db::now(), seconds: took.elapsed().as_secs_f64(), ok: true, route: now.route, ..Default::default() };
    match done {
        Ok(Some((run, brought, synced))) => { last.run = Some(run); last.brought = Some(brought); last.synced = Some(synced); }
        Ok(None) => {}
        Err(e) => { tracing::warn!("syncing with Stash: {e:#}"); last.ok = false; last.error = Some(format!("{e:#}")); }
    }
    let ok = last.ok;
    a.db.write(|c| db::set_setting(c, "stash_sync", &last))?;
    // After the sync, so what Stash changed too is a choice by now, and isn't sent.
    if ok && saved.send.on && saved.address.is_some() {
        show_sending(a);
        let sent = owner(a, &saved).and_then(|o| crate::stash_send::send(a, &saved, o)).unwrap_or_else(|e| crate::stash_send::LastSend { at: db::now(), error: Some(format!("{e:#}")), ..Default::default() });
        work::step(a, job, "sending to Stash", Some(sent.seconds), Some(&format!("{} fields and {} plays sent, {} waiting, {} refused", sent.sent, sent.plays, sent.waiting, sent.refused)));
        a.db.write(|c| db::set_setting(c, "stash_send", &sent))?;
        NOW.lock().unwrap().remove(&a.data);
    }
    if saved.sync.on { schedule(a, saved.sync.every_minutes.max(5) * 60)?; }
    let _ = a.work.events.send(work::Event::Work);
    Ok(())
}

fn show_sending(a: &App) {
    NOW.lock().unwrap().insert(a.data.clone(), Copying { state: "running".into(), phase: Some("sending".into()), at: db::now(), ..Default::default() });
    let _ = a.work.events.send(work::Event::Work);
}
/// Whose ratings, favourites and plays go both ways: whoever made the copy. Stash has one person.
pub(crate) fn owner(a: &App, saved: &Saved) -> Result<i64> {
    match saved.owner { Some(o) => Ok(o), None => a.db.read(|c| Ok(c.query_row("SELECT r.profile_id FROM runs r WHERE r.id=?1", [stash_copy::copied(c, &saved.id)?], |r| r.get::<_, Option<i64>>(0))?))?.context("nobody to sync for") }
}
fn sync(a: &Arc<App>, job: i64, saved: &Saved) -> Result<Option<(i64, Brought, Synced)>> {
    let owner = owner(a, saved)?;
    let who = Viewer { profile: owner, libraries: saved.libraries.clone(), edits: false, within: None };
    let say = |what: &'static str, done, of| show(a, |n| { n.phase = Some(what.into()); n.done = done; n.of = of; });
    let staged = stash_copy::read(a, job, saved, &a.data.join("stash-sync"), true, &|r| show(a, |n| n.route = Some(r.into())), &say)?;
    let took = std::time::Instant::now();
    say("saving", 0, 0);
    let skip: Vec<String> = saved.folders.iter().filter(|f| !f.copy).map(|f| f.here.clone()).collect();
    let upto: i64 = a.db.setting("stash_sync_upto")?.unwrap_or(i64::MIN);
    let merged = a.db.write_beside(&staged.part, |c| {
        let (run, brought, synced) = stash_copy::merge(c, a, &who, saved, &skip, &staged.part, &Mode::Sync { owner, upto })?;
        #[cfg(test)]
        { let mut h = HALFWAY.lock().unwrap(); anyhow::ensure!(h.as_ref() != Some(&a.data) || h.take().is_none(), "stopped halfway"); }
        if synced.upto != upto {
            c.execute("INSERT INTO stash_added VALUES(?1,'upto',?2)", params![run, json!({"before": upto, "after": synced.upto}).to_string()])?;
            db::set_setting(c, "stash_sync_upto", &synced.upto)?;
        }
        Ok((run, brought, synced))
    });
    staged.done(false);
    let (run, brought, synced) = match merged {
        Err(e) if e.downcast_ref::<Unchanged>().is_some() => { work::step(a, job, "comparing", Some(took.elapsed().as_secs_f64()), Some("nothing changed")); return Ok(None); }
        r => r?,
    };
    work::step(a, job, "bringing changes", Some(took.elapsed().as_secs_f64()), Some(&format!("{} fields, {} new scenes, {} gone, {} to choose", synced.updated, brought.scenes.new, synced.gone, synced.choices)));
    a.names_changed()?;
    crate::pictures::fill_sizes_logged(a, Some(job));
    let new = a.db.read(|c| {
        let new: std::collections::HashSet<i64> = c.prepare("SELECT item FROM stash_links WHERE run_id=?1 AND kind='scene' AND made ORDER BY item DESC")?.query_map([run], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(new)
    })?;
    work::make_for(a, &new)?;
    a.work.changed();
    if !saved.own_pictures { crate::stash_pictures::schedule(a)?; }
    Ok(Some((run, brought, synced)))
}

// Fields --------------------------------------------------------------------------------------

/// What is kept in step, kind by kind. `@` fields are the owner's own: Stash has a single user.
fn fields(kind: &str, owner: i64) -> Vec<String> {
    let base: &[&str] = match kind {
        "scene" => &["title", "date", "production_date", "code", "director", "details", "studio_id", "cover", "organized", "tags", "performers", "links", "services", "rating@"],
        "performer" => &["name", "disambiguation", "gender", "birthdate", "death_date", "career_start", "career_end", "country", "ethnicity", "eye_color", "hair_color", "height_cm", "weight_kg",
            "measurements", "breast_type", "tattoos", "piercings", "details", "picture", "aliases", "links", "tags", "services", "rating@", "favorite@"],
        "studio" => &["name", "parent_id", "details", "picture", "aliases", "links", "services", "rating@", "favorite@"],
        "tag" => &["name", "details", "picture", "parents", "aliases", "services", "favorite@"],
        _ => &["title", "seconds", "end_seconds", "tag_id", "tags"],
    };
    base.iter().map(|f| if f.ends_with('@') { format!("{f}{owner}") } else { f.to_string() }).collect()
}
/// What a field refers to, for fields that name other things.
fn refers(kind: &str, field: &str) -> Option<&'static str> {
    match (kind, field) {
        ("scene", "studio_id") | ("studio", "parent_id") => Some("studio"),
        ("scene", "performers") => Some("performer"),
        ("scene" | "performer" | "moment", "tags") | ("tag", "parents") | ("moment", "tag_id") => Some("tag"),
        _ => None,
    }
}
type Maps = HashMap<&'static str, HashMap<i64, i64>>;
/// A field as Stash has it, in Alcova's terms: what it refers to by the numbers it has here.
fn theirs(cs: &Connection, maps: &Maps, kind: &str, old: i64, field: &str) -> Result<Value> {
    let v = match field.split_once('@') {
        // The staged tables have Stash's single user as their owner.
        Some(("rating", _)) => lookup::one(cs, &format!("SELECT (SELECT rating FROM ratings WHERE kind='{kind}' AND item=?1 LIMIT 1)"), old)?,
        Some(("favorite", _)) => lookup::one(cs, &format!("SELECT iif(EXISTS(SELECT 1 FROM favorites WHERE kind='{kind}' AND item=?1),1,NULL)"), old)?,
        _ => lookup::get(cs, kind, old, field)?,
    };
    let Some(to) = refers(kind, field).map(|k| &maps[k]) else { return Ok(v) };
    Ok(match v {
        Value::Array(l) => { let mut l: Vec<i64> = l.iter().filter_map(|x| to.get(&x.as_i64()?).copied()).collect(); l.sort(); l.dedup(); json!(l) }
        Value::Number(n) => n.as_i64().and_then(|x| to.get(&x)).map_or(Value::Null, |x| json!(x)),
        v => v,
    })
}
fn agreed(c: &Connection, stash: &str, kind: &str, item: i64, field: &str) -> Result<Option<Value>> {
    Ok(c.prepare_cached("SELECT value FROM stash_agreed WHERE stash=?1 AND kind=?2 AND item=?3 AND field=?4")?.query_row(params![stash, kind, item, field], |r| r.get::<_, String>(0)).optional()?.map(|s| serde_json::from_str(&s)).transpose()?)
}
fn set_agreed(c: &Connection, stash: &str, kind: &str, item: i64, field: &str, v: &Value) -> Result<()> {
    c.prepare_cached("INSERT OR REPLACE INTO stash_agreed(stash,kind,item,field,value) VALUES(?1,?2,?3,?4,?5)")?.execute(params![stash, kind, item, field, v.to_string()])?;
    Ok(())
}
/// What both sides agree on about things that just came, all at once: they are as Stash has them, which `stash_copy::check`
/// makes sure of before anything is kept. Answers the fields this did; the others may differ here.
fn agree_on_new(c: &Connection, stash: &str, kind: &str, table: &str, map: &str, names: &[String]) -> Result<HashSet<String>> {
    let list = |t: &str, of: &str, get: &str| format!("(SELECT json_group_array({get}) FROM (SELECT {get} FROM main.{t} WHERE {of}=x.id ORDER BY 1))");
    let (mut done, mut each, mut values) = (HashSet::new(), String::new(), vec![]);
    for f in names {
        let get = match (kind, f.as_str()) {
            ("scene", "tags") => list("scene_tags", "scene_id", "tag_id"),
            ("scene", "performers") => list("scene_performers", "scene_id", "performer_id"),
            ("moment", "tags") => list("marker_tags", "marker_id", "tag_id"),
            (_, "tags" | "parents" | "links" | "services" | "aliases") => continue,
            (_, f) if f.contains('@') => continue,
            (_, f) => format!("as_json(x.{f})"),
        };
        each += &format!(" WHEN '{f}' THEN {get}");
        values.push(format!("('{f}')"));
        done.insert(f.clone());
    }
    c.create_scalar_function("as_json", 1, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |x| Ok(match x.get_raw(0) {
        rusqlite::types::ValueRef::Null => Value::Null, rusqlite::types::ValueRef::Integer(i) => json!(i), rusqlite::types::ValueRef::Real(r) => json!(r), v => json!(v.as_str()?),
    }.to_string()))?;
    // Sorted as the table keeps them, so each goes in behind the last.
    values.sort();
    c.execute(&format!("INSERT OR REPLACE INTO main.stash_agreed(stash,kind,item,field,value) SELECT ?1,'{kind}',x.id,f.column1,CASE f.column1{each} END
        FROM temp.{map} m CROSS JOIN main.{table} x ON x.id=m.new CROSS JOIN (VALUES {}) f WHERE m.made", values.join(",")), [stash])?;
    Ok(done)
}
type Choice = (String, String);
fn choice(c: &Connection, stash: &str, kind: &str, item: i64, field: &str) -> Result<Option<Choice>> {
    Ok(c.prepare_cached("SELECT ours,theirs FROM stash_choices WHERE stash=?1 AND kind=?2 AND item=?3 AND field=?4")?.query_row(params![stash, kind, item, field], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
}
fn note(c: &Connection, run: i64, what: &str, key: Value) -> Result<()> {
    c.prepare_cached("INSERT INTO stash_added VALUES(?1,?2,?3)")?.execute(params![run, what, key.to_string()])?;
    Ok(())
}

/// Each field of each thing from Stash. New and newly matched things start from what Stash has; for linked ones, only
/// what Stash changed since both agreed is brought, and what both changed waits for a choice.
#[allow(clippy::too_many_arguments)]
pub(crate) fn agree(c: &Connection, r: &Run, a: &App, who: &Viewer, stash: &str, part: &Path, owner: i64, out: &mut Synced) -> Result<()> {
    let cs = db::read_only(part)?;
    cs.set_prepared_statement_cache_capacity(128);
    let mut maps: Maps = HashMap::new();
    for (kind, map) in [("tag", "m_tag"), ("studio", "m_studio"), ("performer", "m_performer"), ("scene", "m_scene"), ("moment", "m_moment")] {
        maps.insert(kind, c.prepare(&format!("SELECT old,new FROM temp.{map} WHERE new IS NOT NULL"))?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?);
    }
    for (kind, map, table) in [("tag", "m_tag", "tags"), ("studio", "m_studio", "studios"), ("performer", "m_performer", "performers"), ("scene", "m_scene", "scenes"), ("moment", "m_moment", "markers")] {
        // Two of Stash can be one here. The one that went into the other only counts for the scenes it is in.
        let rows: Vec<(i64, i64, bool, bool)> = c.prepare(&format!("SELECT old,new,how IS 'link',made FROM temp.{map} WHERE new IS NOT NULL AND NOT EXISTS(SELECT 1 FROM main.stash_links WHERE stash=?1 AND kind='{kind}' AND stash_id=CAST(old AS TEXT) AND item<0)"))?.query_map([stash], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
        let names = fields(kind, owner);
        let done = if rows.iter().any(|r| r.3) { agree_on_new(c, stash, kind, table, map, &names)? } else { HashSet::new() };
        for (old, item, linked, made) in rows {
            // New scenes aren't in the index yet; ones found here were checked when they were found.
            if linked && kind == "scene" && !a.index.can_see(who, item) { continue; }
            for field in &names {
                if made && done.contains(field) { continue; }
                let theirs = theirs(&cs, &maps, kind, old, field)?;
                if !linked {
                    set_agreed(c, stash, kind, item, field, &theirs)?;
                    let ours = lookup::get(c, kind, item, field)?;
                    if ours != theirs { c.execute("UPDATE stash_agreed SET kept=?5 WHERE stash=?1 AND kind=?2 AND item=?3 AND field=?4", params![stash, kind, item, field, ours.to_string()])?; }
                    continue;
                }
                field_step(c, r, stash, kind, item, field, &theirs, out)?;
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn field_step(c: &Connection, r: &Run, stash: &str, kind: &str, item: i64, field: &str, theirs: &Value, out: &mut Synced) -> Result<()> {
    let ours = lookup::get(c, kind, item, field)?;
    let waiting = choice(c, stash, kind, item, field)?;
    let settle = |out: &mut Synced| -> Result<()> {
        if let Some((o, t)) = &waiting {
            note(c, r.id, "choice", json!({"kind": kind, "item": item, "field": field, "ours": o, "theirs": t}))?;
            c.execute("DELETE FROM stash_choices WHERE stash=?1 AND kind=?2 AND item=?3 AND field=?4", params![stash, kind, item, field])?;
            out.other += 1;
        }
        Ok(())
    };
    let agree_on = |v: &Value, before: &Option<Value>| -> Result<()> {
        note(c, r.id, "agreed", json!({"kind": kind, "item": item, "field": field, "before": before}))?;
        set_agreed(c, stash, kind, item, field, v)
    };
    let base = agreed(c, stash, kind, item, field)?;
    match &base {
        // Linked before both sides were kept: what differs here counts as Alcova's own.
        None => { agree_on(theirs, &base)?; out.other += 1; }
        Some(b) if b == theirs => if waiting.is_some() { settle(out)?; },
        Some(_) if ours == *theirs => { agree_on(theirs, &base)?; out.other += 1; settle(out)?; }
        Some(b) if ours == *b && !taken(c, kind, item, field, theirs)? => {
            r.set(kind, item, field, theirs.clone())?;
            agree_on(theirs, &base)?;
            out.updated += 1;
            settle(out)?;
        }
        Some(_) => {
            let now = (ours.to_string(), theirs.to_string());
            if waiting.as_ref() != Some(&now) {
                note(c, r.id, "choice", json!({"kind": kind, "item": item, "field": field, "ours": waiting.as_ref().map(|w| &w.0), "theirs": waiting.as_ref().map(|w| &w.1)}))?;
                c.execute("INSERT OR REPLACE INTO stash_choices VALUES(?1,?2,?3,?4,?5,?6,?7)", params![stash, kind, item, field, now.0, now.1, db::now()])?;
                out.choices += 1;
            }
        }
    }
    Ok(())
}
/// A name that something else here has already can't be given: someone chooses instead.
fn taken(c: &Connection, kind: &str, item: i64, field: &str, v: &Value) -> Result<bool> {
    let table = match (kind, field) { ("tag", "name") => "tags", ("studio", "name") => "studios", _ => return Ok(false) };
    Ok(c.prepare_cached(&format!("SELECT 1 FROM {table} WHERE name=?1 COLLATE NOCASE AND id<>?2"))?.exists(params![v.as_str(), item])?)
}

/// Marks what is no longer in Stash, and what is back. Nothing here is deleted.
pub(crate) fn gone(c: &Connection, run: i64, stash: &str, out: &mut Synced) -> Result<()> {
    for (kind, table) in [("tag", "tags"), ("studio", "studios"), ("performer", "performers"), ("scene", "scenes"), ("moment", "markers")] {
        let away: Vec<String> = c.prepare(&format!("SELECT stash_id FROM main.stash_links WHERE stash=?1 AND kind='{kind}' AND gone_at IS NULL AND CAST(stash_id AS INTEGER) NOT IN (SELECT id FROM n.{table})"))?
            .query_map([stash], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for id in away {
            c.execute("UPDATE main.stash_links SET gone_at=?4 WHERE stash=?1 AND kind=?2 AND stash_id=?3", params![stash, kind, id, db::now()])?;
            note(c, run, "gone", json!({"kind": kind, "stash_id": id}))?;
            out.gone += 1;
        }
        let back: Vec<(String, i64)> = c.prepare(&format!("SELECT stash_id,gone_at FROM main.stash_links WHERE stash=?1 AND kind='{kind}' AND gone_at IS NOT NULL AND CAST(stash_id AS INTEGER) IN (SELECT id FROM n.{table})"))?
            .query_map([stash], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        for (id, at) in back {
            c.execute("UPDATE main.stash_links SET gone_at=NULL WHERE stash=?1 AND kind=?2 AND stash_id=?3", params![stash, kind, id])?;
            note(c, run, "back", json!({"kind": kind, "stash_id": id, "at": at}))?;
            out.back += 1;
        }
    }
    Ok(())
}

/// Puts back how things stood before a sync, after its values were put back: what both sides agreed on, choices,
/// what was marked gone, and the newest play it had seen.
pub(crate) fn undo(c: &Connection, stash: &str, added: &[(String, Value)]) -> Result<()> {
    for (what, k) in added.iter().rev() {
        let (kind, item, field) = (k["kind"].as_str().unwrap_or_default(), k["item"].as_i64().unwrap_or_default(), k["field"].as_str().unwrap_or_default());
        match what.as_str() {
            "agreed" => match &k["before"] { Value::Null => { c.execute("DELETE FROM stash_agreed WHERE stash=?1 AND kind=?2 AND item=?3 AND field=?4", params![stash, kind, item, field])?; } v => set_agreed(c, stash, kind, item, field, v)? },
            "choice" => match (k["ours"].as_str(), k["theirs"].as_str()) {
                (Some(o), Some(t)) => { c.execute("INSERT OR REPLACE INTO stash_choices VALUES(?1,?2,?3,?4,?5,?6,?7)", params![stash, kind, item, field, o, t, db::now()])?; }
                _ => { c.execute("DELETE FROM stash_choices WHERE stash=?1 AND kind=?2 AND item=?3 AND field=?4", params![stash, kind, item, field])?; }
            },
            "gone" => { c.execute("UPDATE stash_links SET gone_at=NULL WHERE stash=?1 AND kind=?2 AND stash_id=?3", params![stash, kind, k["stash_id"].as_str()])?; }
            "back" => { c.execute("UPDATE stash_links SET gone_at=?4 WHERE stash=?1 AND kind=?2 AND stash_id=?3", params![stash, kind, k["stash_id"].as_str(), k["at"].as_i64()])?; }
            "upto" => {
                let now: Option<i64> = db::setting_in(c, "stash_sync_upto")?;
                if now == k["after"].as_i64() { db::set_setting(c, "stash_sync_upto", &k["before"])?; }
            }
            _ => {}
        }
    }
    Ok(())
}

// Choosing ------------------------------------------------------------------------------------

/// One field both sides changed.
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct StashChoice {
    /** `scene`, `performer`, `studio`, `tag` or `moment` */ pub kind: String, pub item: i64,
    /** What it is called here */ pub name: String, pub field: String,
    /** The value here and in Stash, in words */ pub ours: String, pub theirs: String,
    pub at: i64,
}
/// Something linked to Stash that isn't there any more.
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct StashGone { pub kind: String, pub item: i64, pub name: String, pub at: i64 }

pub(crate) fn name_of(c: &Connection, kind: &str, item: i64) -> Result<String> {
    let sql = match kind {
        "scene" => "SELECT coalesce(s.title,f.name) FROM scenes s LEFT JOIN files f ON f.id=s.file_id WHERE s.id=?1",
        "performer" => "SELECT name FROM performers WHERE id=?1", "studio" => "SELECT name FROM studios WHERE id=?1", "tag" => "SELECT name FROM tags WHERE id=?1",
        _ => "SELECT coalesce(m.title,(SELECT name FROM tags WHERE id=m.tag_id),'Moment')||' · '||coalesce(s.title,'') FROM markers m JOIN scenes s ON s.id=m.scene_id WHERE m.id=?1",
    };
    Ok(c.prepare_cached(sql)?.query_row([item], |r| r.get::<_, Option<String>>(0)).optional()?.flatten().unwrap_or_default())
}
/// A value in words: the names of what it refers to, and nothing for nothing.
pub(crate) fn words(c: &Connection, kind: &str, field: &str, v: &Value) -> Result<String> {
    let to = refers(kind, field);
    let one = |x: &Value| -> Result<String> { Ok(match (to, x) { (Some(k), Value::Number(n)) => name_of(c, k, n.as_i64().unwrap_or_default())?, (_, Value::String(s)) => s.clone(), (_, Value::Null) => String::new(), (_, x) => x.to_string() }) };
    Ok(match v { Value::Array(l) => l.iter().map(one).collect::<Result<Vec<_>>>()?.join(", "), v => one(v)? })
}
fn visible(a: &App, c: &Connection, who: &Viewer, kind: &str, item: i64) -> Result<bool> {
    Ok(match kind {
        "scene" => a.index.can_see(who, item),
        "moment" => c.prepare_cached("SELECT scene_id FROM markers WHERE id=?1")?.query_row([item], |r| r.get::<_, i64>(0)).optional()?.is_some_and(|s| a.index.can_see(who, s)),
        _ => true,
    })
}
pub fn waiting(a: &App, who: &Viewer, stash: &str) -> Result<Vec<StashChoice>> {
    a.db.read(|c| {
        let rows: Vec<(String, i64, String, String, String, i64)> = c.prepare("SELECT kind,item,field,ours,theirs,at FROM stash_choices WHERE stash=?1 ORDER BY at DESC,kind,item,field")?
            .query_map([stash], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut out = vec![];
        for (kind, item, field, ours, theirs, at) in rows {
            if !visible(a, c, who, &kind, item)? { continue; }
            let (o, t): (Value, Value) = (serde_json::from_str(&ours)?, serde_json::from_str(&theirs)?);
            out.push(StashChoice { name: name_of(c, &kind, item)?, ours: words(c, &kind, &field, &o)?, theirs: words(c, &kind, &field, &t)?, field: field.split('@').next().unwrap_or_default().into(), kind, item, at });
        }
        Ok(out)
    })
}
pub fn gone_list(a: &App, who: &Viewer, stash: &str) -> Result<Vec<StashGone>> {
    a.db.read(|c| {
        let rows: Vec<(String, i64, i64)> = c.prepare("SELECT kind,item,gone_at FROM stash_links WHERE stash=?1 AND gone_at IS NOT NULL ORDER BY gone_at DESC,kind,item")?.query_map([stash], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut out = vec![];
        for (kind, item, at) in rows { if visible(a, c, who, &kind, item)? { out.push(StashGone { name: name_of(c, &kind, item)?, kind, item, at }); } }
        Ok(out)
    })
}
/// Someone chose: Stash's value, which is brought here through a run that can be undone, or Alcova's, which then counts
/// as changed here. Either way, both sides agree on what Stash has, so the field isn't asked about again.
pub fn choose(a: &App, who: &Viewer, stash: &str, kind: &str, item: i64, field: &str, stash_side: bool) -> Result<bool> {
    let field_full = if matches!(field, "rating" | "favorite") { format!("{field}@{}", who.profile) } else { field.to_string() };
    let done = a.db.write(|c| {
        if !visible(a, c, who, kind, item)? { return Ok(false); }
        let Some((_, theirs)) = choice(c, stash, kind, item, &field_full)? else { return Ok(false) };
        let theirs: Value = serde_json::from_str(&theirs)?;
        let run = lookup::new_run(c, Some(who.profile), stash_copy::SYNC)?;
        let r = Run { c, id: run, from: "stash" };
        let before = agreed(c, stash, kind, item, &field_full)?;
        note(c, run, "agreed", json!({"kind": kind, "item": item, "field": field_full, "before": before}))?;
        set_agreed(c, stash, kind, item, &field_full, &theirs)?;
        let waiting = choice(c, stash, kind, item, &field_full)?;
        note(c, run, "choice", json!({"kind": kind, "item": item, "field": field_full, "ours": waiting.as_ref().map(|w| &w.0), "theirs": waiting.as_ref().map(|w| &w.1)}))?;
        c.execute("DELETE FROM stash_choices WHERE stash=?1 AND kind=?2 AND item=?3 AND field=?4", params![stash, kind, item, field_full])?;
        if stash_side && !taken(c, kind, item, &field_full, &theirs)? { r.set(kind, item, &field_full, theirs)?; }
        // Alcova's value was chosen: it goes to Stash once sending is on, even if it is one Alcova had from before.
        if !stash_side { c.execute("UPDATE stash_agreed SET kept=NULL WHERE stash=?1 AND kind=?2 AND item=?3 AND field=?4", params![stash, kind, item, field_full])?; }
        if kind == "scene" { crate::scenes::words_changed(c, item)?; }
        Ok(true)
    })?;
    if done { a.names_changed()?; }
    Ok(done)
}
