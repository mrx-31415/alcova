//! What each run did: every change that can be undone, scene by scene, and what a run only suggested or didn't find.
use crate::api::{S, blocking, found};
use axum::extract::State;
use crate::auth::Who;
use crate::problem::{Json, Path, Query, R};
use crate::scenes::{self, Card};
use crate::{App, lookup, services};
use anyhow::Result;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(runs)).routes(routes!(run)) }

#[derive(Serialize, ToSchema)]
pub struct RunInfo {
    pub id: i64, /** `Find details`, `Edit`, `New scenes`, `Scene`, `Link …` */ pub what: String, /** For people */ pub name: String,
    /** Who started it, if a person did */ pub by: Option<String>, pub at: i64, /** All of it was undone */ pub undone: bool, pub counts: Counts,
    /** For a copy from Stash: what it brought, kind by kind */ pub copy: Option<crate::stash_copy::Brought>,
}
#[derive(Serialize, ToSchema, Default)]
pub struct Counts { pub changed: i64, pub suggested: i64, pub nothing: i64, /** Changed, then undone */ pub undone: i64, /** Found, and already as it says */ pub current: i64 }
#[derive(Serialize, ToSchema)]
pub struct RunScene {
    pub scene: Card, /** `changed`, `suggested`, `nothing` or `undone` */ pub state: String,
    pub changes: Vec<FieldChange>, /** The databases it was tied to in this run */ pub matched: Vec<Matched>,
}
/// One field of a scene, before and after, as names rather than ids.
#[derive(Serialize, ToSchema)]
pub struct FieldChange {
    /** `title`, `date`, `studio`, `performers`, `tags`, `links`, `cover`… */ pub field: String,
    /** For one value: what it was and is */ pub before: Option<String>, pub after: Option<String>,
    /** For lists */ pub added: Vec<String>, pub removed: Vec<String>,
    /** The database it came from, while it is still the value */ pub from: Option<String>,
}
#[derive(Serialize, ToSchema)]
pub struct Matched { pub service: String, pub page: Option<String> }
/// What a run did with one tag.
#[derive(Serialize, ToSchema)]
pub struct RunTag { pub id: i64, pub name: String, /** `changed`, `merged`, `deleted` or `undone` */ pub state: String, /** For a merge: the tag it went into */ pub into: Option<String>, pub changes: Vec<FieldChange>, /** Services it was linked to */ pub matched: Vec<Matched> }
/// What a run did with one collection.
#[derive(Serialize, ToSchema)]
pub struct RunCollection {
    pub id: i64, pub name: String, /** `made`, `changed`, `deleted` or `undone` */ pub state: String,
    /** Scenes it put in */ pub added: usize, /** Scenes it took out */ pub removed: usize, /** The same scenes, in another order */ pub moved: bool, /** Its name, description and `scenes`, by title: at most twenty each way */ pub changes: Vec<FieldChange>,
}
/// What a run did with one performer.
#[derive(Serialize, ToSchema)]
pub struct RunPerson { pub id: i64, pub name: String, /** For `/pictures/{hash}` */ pub picture: Option<String>, /** `changed`, `suggested`, `nothing` or `undone` */ pub state: String, pub changes: Vec<FieldChange>, pub matched: Vec<Matched> }
#[derive(Serialize, ToSchema)]
pub struct Report { pub run: RunInfo, /** Of the state asked for, newest scene first */ pub scenes: Vec<RunScene>, /** How many of that state there are */ pub total: usize,
    /** Performers it looked at, of the state asked for, by name: the same offset and limit page them */ pub people: Vec<RunPerson>, /** How many of those there are */ pub people_total: usize,
    /** Tags it changed, merged or deleted */ pub tags: Vec<RunTag>, /** Collections it made, changed or deleted */ pub collections: Vec<RunCollection>, /** Performers, studios and tags it made, that are still there */ pub made: Vec<Made> }
#[derive(Serialize, ToSchema)]
pub struct Made { pub kind: String, pub id: i64, pub name: String }

fn name_of(what: &str) -> String {
    match what {
        crate::stash_copy::WHAT => "Copied from Stash".into(), crate::stash_copy::SYNC => "Synced with Stash".into(), crate::stash_send::SENT => "Sent to Stash".into(), "Find details" => "Found details".into(), crate::merge::WHAT => "Merged scenes".into(), crate::doubles::WHAT => "Merged performers".into(), crate::people_find::WHAT => "Found performer details".into(), "Edit performer" => "Edited a performer".into(), "New collection" => "Made a collection".into(), "Add to collection" => "Added to a collection".into(), "Take out of collection" => "Took scenes out of a collection".into(), "Edit collection" => "Edited a collection".into(), "Move in collection" => "Changed the order of a collection".into(), "Delete collection" => "Deleted a collection".into(), "Custom fields" => "Changed custom fields".into(), "Edit tag" => "Edited a tag".into(), "Edit tags" => "Edited tags".into(), "Merge tags" => "Merged tags".into(), "Delete tag" => "Deleted a tag".into(), "Link tags" => "Linked tags".into(), "Edit" => "Edited".into(), "New scenes" => "Filled in new scenes".into(), crate::found::WHAT => "Added found moments".into(), "Scene" => "Looked up a scene".into(),
        w => match w.strip_prefix("Link ") { Some(e) => format!("Linked at {}", services::name(e)), None => w.into() },
    }
}
/// Every scene a run touched, with what became of it. Asked as `item IN (SELECT id FROM scenes)`, the database went
/// through all scenes for every run, however little it changed.
fn states(c: &Connection, run: i64) -> Result<BTreeMap<i64, &'static str>> {
    let mut all: BTreeMap<i64, &'static str> = BTreeMap::new();
    for (s, o) in c.prepare_cached("SELECT scene_id,outcome FROM run_scenes WHERE run_id=?1")?.query_map([run], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()? {
        all.insert(s, match o.as_str() { "filled" => "undone", "suggested" => "suggested", _ => "nothing" });
    }
    for s in c.prepare_cached("SELECT DISTINCT item FROM changes WHERE run_id=?1 AND kind='scene' AND EXISTS(SELECT 1 FROM scenes WHERE id=item)")?.query_map([run], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()? { all.insert(s, "changed"); }
    for s in crate::found::scenes_of(c, run)? { all.insert(s, "changed"); }
    Ok(all)
}
/// Every performer a run listed, with what became of them.
fn people_states(c: &Connection, run: i64) -> Result<BTreeMap<i64, &'static str>> {
    let mut all: BTreeMap<i64, &'static str> = BTreeMap::new();
    for (p, o) in c.prepare_cached("SELECT performer_id,outcome FROM run_people WHERE run_id=?1")?.query_map([run], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()? {
        all.insert(p, match o.as_str() { "filled" => "undone", "current" => "current", "suggested" => "suggested", _ => "nothing" });
    }
    for p in c.prepare_cached("SELECT DISTINCT c.item FROM changes c JOIN run_people r ON r.run_id=c.run_id AND r.performer_id=c.item WHERE c.run_id=?1 AND c.kind='performer' AND c.field<>'made'")?.query_map([run], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()? { all.insert(p, "changed"); }
    Ok(all)
}
type States = BTreeMap<i64, &'static str>;
fn info(a: &App, c: &Connection, who: &Who, run: i64) -> Result<Option<(RunInfo, States, States)>> {
    let Some((what, by, at, undone)): Option<(String, Option<String>, i64, Option<i64>)> = rusqlite::OptionalExtension::optional(c.query_row("SELECT r.what,p.name,r.at,r.undone_at FROM runs r LEFT JOIN people p ON p.id=r.person_id WHERE r.id=?1", [run], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))))? else { return Ok(None) };
    // A copy is all of Stash's library, which only an administrator oversees.
    let copy = if what == crate::stash_copy::WHAT || what == crate::stash_copy::SYNC { if !who.admin { return Ok(None); } Some(crate::stash_copy::tally(c, run)?) } else { None };
    let all = states(c, run)?;
    let people = people_states(c, run)?;
    let tags: i64 = c.query_row("SELECT count(DISTINCT item) FROM changes WHERE run_id=?1 AND kind='tag' AND NOT (field='aliases' AND EXISTS(SELECT 1 FROM changes g WHERE g.run_id=?1 AND g.kind='tag' AND g.field='gone'))", [run], |r| r.get(0))?;
    let kept = crate::collections::did(c, run)?;
    if !crate::collections::theirs(a, c, who, &kept)? { return Ok(None); }
    let tags = tags + kept.iter().map(|d| d.id).collect::<std::collections::BTreeSet<_>>().len() as i64;
    // A run with a scene or performer someone can't see isn't theirs to look at.
    if (all.is_empty() && people.is_empty() && tags == 0 && copy.is_none()) || !all.keys().all(|s| a.index.can_see(&who.viewer, *s)) || !people.keys().all(|p| a.index.name(c, &who.viewer, "performers", *p).is_some()) { return Ok(None); }
    let mut n = Counts::default();
    for s in all.values().chain(people.values()) { match *s { "changed" => n.changed += 1, "suggested" => n.suggested += 1, "nothing" => n.nothing += 1, "current" => n.current += 1, _ => n.undone += 1 } }
    if all.is_empty() && people.is_empty() { if undone.is_some() { n.undone += tags } else { n.changed += tags } }
    if let Some(k) = &copy { let s = k.scenes.new + k.scenes.existing; if undone.is_some() { n.undone = n.undone.max(s) } else { n.changed = n.changed.max(s) } }
    Ok(Some((RunInfo { id: run, name: name_of(&what), what, by, at, undone: undone.is_some(), counts: n, copy }, all, people)))
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Some50 { /** At most this many, newest first. 50 if left out */ #[serde(default)] limit: Option<usize> }
/// Recent runs that changed scenes or looked them up, newest first: each can be undone, all of it or scene by scene
#[utoipa::path(get, path = "/runs", tag = "New scenes", params(Some50), responses((status = 200, body = Vec<RunInfo>)))]
async fn runs(State(a): S, who: Who, Query(q): Query<Some50>) -> R<Json<Vec<RunInfo>>> {
    who.must_edit()?;
    blocking(move || a.db.read(|c| {
        let ids: Vec<i64> = c.prepare_cached("SELECT id FROM runs ORDER BY id DESC LIMIT 500")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut all = vec![];
        for i in ids { if let Some((r, ..)) = info(&a, c, &who, i)? { all.push(r); if all.len() >= q.limit.unwrap_or(50).min(200) { break; } } }
        Ok(Json(all))
    })).await
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Part { /** Only scenes and performers in this state: `changed`, `suggested`, `nothing`, `undone` or `current` */ #[serde(default)] state: Option<String>, #[serde(default)] offset: usize, /** 60 if left out */ #[serde(default)] limit: Option<usize> }
/// What one run did, scene by scene
#[utoipa::path(get, path = "/runs/{id}", tag = "New scenes", params(("id" = i64, Path), Part), responses((status = 200, body = Report)))]
async fn run(State(a): S, who: Who, Path(id): Path<i64>, Query(q): Query<Part>) -> R<Json<Report>> {
    who.must_edit()?;
    blocking(move || a.db.read(|c| {
        let (info, all, people) = found(info(&a, c, &who, id)?)?;
        let chosen: Vec<i64> = all.iter().rev().filter(|(_, s)| q.state.as_deref().is_none_or(|w| w == **s)).map(|x| *x.0).collect();
        let page: Vec<i64> = chosen.iter().skip(q.offset).take(q.limit.unwrap_or(60).min(200)).copied().collect();
        let cards = scenes::cards(&a, c, &who, &page)?;
        let mut out = vec![];
        for card in cards {
            let (changes, matched) = changes(&a, c, &who, id, "scene", card.id)?;
            out.push(RunScene { state: all[&card.id].into(), changes, matched, scene: card });
        }
        let made = c.prepare_cached("SELECT kind,item FROM changes WHERE run_id=?1 AND field='made' AND kind<>'collection'")?.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter().filter_map(|(k, i)| { let list = match k.as_str() { "performer" => "performers", "studio" => "studio", _ => "tags" }; Some(Made { name: a.index.name(c, &who.viewer, list, i)?, kind: k, id: i }) }).collect();
        let mut them: Vec<(i64, String, Option<String>)> = people.iter().filter(|(_, s)| q.state.as_deref().is_none_or(|w| w == **s))
            .filter_map(|(p, _)| c.query_row("SELECT name,picture FROM performers WHERE id=?1", [p], |r| Ok((*p, r.get(0)?, r.get(1)?))).ok()).collect();
        them.sort_by_key(|x| x.1.to_lowercase());
        let people_total = them.len();
        let mut listed = vec![];
        for (p, name, picture) in them.into_iter().skip(q.offset).take(q.limit.unwrap_or(60).min(200)) {
            let (changes, matched) = changes(&a, c, &who, id, "performer", p)?;
            listed.push(RunPerson { state: people[&p].into(), id: p, name, picture, changes, matched });
        }
        // Tags: those taken away by their snapshot, the others as they are.
        let mut tags = vec![];
        let merged = c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1 AND kind='tag' AND field='gone'")?.exists([id])?;
        let rows: Vec<(i64, String, String)> = c.prepare_cached("SELECT item,field,coalesce(before,'null') FROM changes WHERE run_id=?1 AND kind='tag' ORDER BY item")?.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        let undone = info.undone;
        let name = |t: i64| -> Option<String> { c.query_row("SELECT name FROM tags WHERE id=?1", [t], |r| r.get(0)).ok() };
        for (t, field, before) in &rows {
            if field == "gone" {
                let g: Value = serde_json::from_str(before)?;
                let into = g["into"].as_i64().and_then(name);
                tags.push(RunTag { id: *t, name: g["name"].as_str().unwrap_or_default().into(), state: if undone { "undone" } else if into.is_some() { "merged" } else { "deleted" }.into(), into, changes: vec![], matched: vec![] });
            } else if !(merged && field == "aliases") && !tags.iter().any(|x: &RunTag| x.id == *t) {
                let (changes, matched) = changes(&a, c, &who, id, "tag", *t)?;
                tags.push(RunTag { id: *t, name: name(*t).unwrap_or_default(), state: if undone { "undone" } else { "changed" }.into(), into: None, changes, matched });
            }
        }
        let collections = collections(c, id, undone)?;
        Ok(Json(Report { run: info, total: chosen.len(), scenes: out, made, people: listed, people_total, tags, collections }))
    })).await
}

fn collections(c: &Connection, run: i64, undone: bool) -> Result<Vec<RunCollection>> {
    use crate::collections::list_of;
    let mut title = c.prepare_cached("SELECT coalesce(s.title,f.name,'Untitled') FROM scenes s LEFT JOIN files f ON f.id=s.file_id WHERE s.id=?1")?;
    let mut out: Vec<RunCollection> = vec![];
    for d in crate::collections::did(c, run)? {
        if out.last().is_none_or(|x| x.id != d.id) { out.push(RunCollection { id: d.id, name: d.name.clone(), state: "changed".into(), added: 0, removed: 0, moved: false, changes: vec![] }); }
        let x = out.last_mut().unwrap();
        let text = |v: &Value| v.as_str().map(String::from);
        match d.field.as_str() {
            "made" => x.state = "made".into(),
            "gone" => x.state = "deleted".into(),
            "scenes" => {
                let (b, f) = (list_of(&d.before), list_of(&d.after));
                let (was, is): (std::collections::HashSet<i64>, std::collections::HashSet<i64>) = (b.iter().copied().collect(), f.iter().copied().collect());
                let (more, less): (Vec<i64>, Vec<i64>) = (f.into_iter().filter(|s| !was.contains(s)).collect(), b.into_iter().filter(|s| !is.contains(s)).collect());
                let mut titles = |l: &[i64]| -> Vec<String> { l.iter().take(20).filter_map(|s| title.query_row([s], |r| r.get(0)).ok()).collect() };
                x.changes.push(FieldChange { field: "scenes".into(), before: None, after: None, added: titles(&more), removed: titles(&less), from: None });
                (x.added, x.removed, x.moved) = (more.len(), less.len(), more.is_empty() && less.is_empty());
            }
            _ => x.changes.push(FieldChange { before: text(&d.before), after: text(&d.after), field: d.field, added: vec![], removed: vec![], from: None }),
        }
    }
    if undone { for x in &mut out { x.state = "undone".into(); } }
    Ok(out)
}

/// A scene's changes in a run, as people read them.
fn changes(a: &App, c: &Connection, who: &Who, run: i64, kind: &str, scene: i64) -> Result<(Vec<FieldChange>, Vec<Matched>)> {
    let rows: Vec<(String, String, String)> = c.prepare_cached("SELECT field,coalesce(before,'null'),coalesce(after,'null') FROM changes WHERE run_id=?1 AND kind=?3 AND item=?2 AND field<>'made'")?
        .query_map(params![run, scene, kind], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    const ORDER: [&str; 37] = ["title", "date", "production_date", "studio_id", "performers", "picture", "name", "disambiguation", "aliases", "gender", "birthdate", "death_date", "country", "ethnicity", "career_start", "career_end",
        "hair_color", "eye_color", "height_cm", "weight_kg", "measurements", "breast_type", "tattoos", "piercings", "category_id", "parents", "children", "tags", "details", "code", "director", "cover", "links", "organized", "favorite", "rating", "services"];
    let mut out = vec![];
    let mut matched = vec![];
    let mut rows = rows;
    rows.sort_by_key(|r| ORDER.iter().position(|f| *f == r.0).unwrap_or(99));
    for (field, before, after) in rows {
        let (b, f): (Value, Value) = (serde_json::from_str(&before)?, serde_json::from_str(&after)?);
        if field.starts_with(crate::merge::FIELD) {
            // All of them in one line.
            if !out.iter().any(|c: &FieldChange| c.field == "merged") { out.push(FieldChange { field: "merged".into(), before: None, after: None, added: vec![], removed: vec![], from: None }); }
            if let Some(c) = out.iter_mut().find(|c| c.field == "merged") { c.added.extend(f.as_str().map(String::from)); }
            continue;
        }
        if field == "services" {
            let had: Vec<String> = b.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
            for s in f.as_array().into_iter().flatten().filter_map(Value::as_str).filter(|s| !had.iter().any(|h| h == s)) {
                let (endpoint, id) = s.split_once(' ').unwrap_or((s, ""));
                matched.push(Matched { service: services::name(endpoint), page: match kind { "performer" => services::person_page(endpoint, id), "tag" => services::tag_page(endpoint, id), _ => services::page(endpoint, id) } });
            }
            continue;
        }
        let now = lookup::get(c, kind, scene, &field)?;
        let from = if now == f { lookup::source(c, kind, scene, &field)?.filter(|s| s.contains("://")).map(|s| services::name(&s)) } else { None };
        let names = |v: &Value| -> Vec<String> {
            let list = match field.as_str() { "performers" => Some("performers"), "tags" | "parents" | "children" => Some("tags"), "studio_id" => Some("studio"), _ => None };
            let each = |x: &Value| match (list, x) { (Some(l), Value::Number(n)) => n.as_i64().and_then(|i| a.index.name(c, &who.viewer, l, i)),
                (_, Value::Number(n)) if field == "category_id" => c.query_row("SELECT name FROM tag_categories WHERE id=?1", [n.as_i64()], |r| r.get(0)).ok(), (_, Value::String(s)) => Some(s.clone()), (_, Value::Null) => None, (_, Value::Bool(b)) => Some(if *b { "Yes" } else { "No" }.into()), (_, x) => Some(x.to_string()) };
            match v { Value::Array(l) => l.iter().filter_map(each).collect(), x => each(x).into_iter().collect() }
        };
        let field_name = match field.as_str() { "studio_id" => "studio".to_string(), "category_id" => "category".into(), "organized" => "organized".into(), f => f.into() };
        if b.is_array() || f.is_array() {
            let (was, is) = (names(&b), names(&f));
            out.push(FieldChange { field: field_name, before: None, after: None, added: is.iter().filter(|x| !was.contains(x)).cloned().collect(), removed: was.iter().filter(|x| !is.contains(x)).cloned().collect(), from });
        } else if field == "organized" {
            out.push(FieldChange { field: field_name, before: Some(if b.as_i64() == Some(1) { "Yes" } else { "No" }.into()), after: Some(if f.as_i64() == Some(1) { "Yes" } else { "No" }.into()), added: vec![], removed: vec![], from });
        } else {
            // A custom value can be a whole page of text.
            let short = |v: Option<String>| v.map(|t| if field.starts_with(crate::custom::MARK) && t.chars().count() > 300 { t.chars().take(300).collect::<String>() + "…" } else { t });
            out.push(FieldChange { field: field_name, before: short(names(&b).pop()), after: short(names(&f).pop()), added: vec![], removed: vec![], from });
        }
    }
    if kind == "scene" {
        let added = crate::found::names_of(c, run, scene)?;
        if !added.is_empty() { out.push(FieldChange { field: "moments".into(), before: None, after: None, added, removed: vec![], from: None }); }
    }
    Ok((out, matched))
}
