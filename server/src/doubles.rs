//! Performers who are here twice: likely pairs, making one of them, and leaving two alone who aren't the same. What the
//! other one had goes to the one that stays: nothing it says itself is replaced, and undoing it brings the other back.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::lookup::{self, Run};
use crate::merge::{FIELD, Row, free, insert, rows};
use crate::problem::{Json, Problem, Query, R};
use crate::{App, db, scenes, services};
use anyhow::Result;
use axum::extract::State;
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub const WHAT: &str = "Merge performers";
/// Who a link `l` to Stash is about, if it is about someone who went into another one that Stash knows as well. Such a
/// link is put aside under a number below zero, and what both sides agree on about that number says who.
pub const ALSO: &str = "(SELECT CAST(g.value AS INTEGER) FROM stash_agreed g WHERE l.item<0 AND g.stash=l.stash AND g.kind=l.kind AND g.item=l.item AND g.field='into')";
pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(doubles)).routes(routes!(leave)).routes(routes!(merge)) }

// Finding them -----------------------------------------------------------------------------------

#[derive(Serialize, ToSchema, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "snake_case")]
#[schema(as = DoubleWhy)]
enum Alike { /** Tied to the same entry at a database */ Entry, /** The same name, or the full name of one as another name of the other, and the same day of birth */ Birthday, /** The same full name, and of one the day of birth isn't known */ Name }
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Which { #[serde(default)] offset: usize, /** At most 100 */ #[serde(default = "twenty")] #[param(default = 20)] limit: usize }
fn twenty() -> usize { 20 }
#[derive(Serialize, ToSchema)]
struct Doubles { /** The pairs asked for, the most certain first */ pairs: Vec<Double>, /** All there are */ total: usize, /** Pairs someone said to leave alone */ left: usize }
#[derive(Serialize, ToSchema)]
struct Double {
    why: Alike, /** The one to keep, if they are the same: the one in most scenes, then the one with the most filled in */ into: i64,
    /** Scenes you can see that have both, which speaks against it */ together: usize, /** Two, the one to keep first */ people: Vec<DoublePerson>,
}
#[derive(Serialize, ToSchema)]
struct DoublePerson {
    id: i64, name: String, disambiguation: Option<String>, /** For `/pictures/{hash}` */ picture: Option<String>, birthdate: Option<String>, country: Option<String>,
    /** Other names */ aliases: Vec<String>, /** Scenes with them that you can see */ scenes: u64, /** Databases they are tied to */ services: Vec<DoubleEntry>,
    /** How much is filled in */ #[serde(skip)] filled: i64,
}
#[derive(Serialize, ToSchema)]
struct DoubleEntry { name: String, /** Their page there */ page: Option<String> }

/// Pairs that aren't the same person, each by number and when they were made: a number can be given out again.
type One = (i64, i64);
const LEFT: &str = "not_same_performers";
fn left(c: &Connection) -> Result<BTreeSet<(One, One)>> { Ok(db::setting_in(c, LEFT)?.unwrap_or_default()) }

struct Someone { name: String, born: Option<String>, made: i64, scenes: u64 }
/// Everyone this person sees, without the genders they hid.
fn everyone(a: &App, c: &Connection, who: &Who) -> Result<HashMap<i64, Someone>> {
    let hidden: String = c.query_row("SELECT coalesce(json_extract(settings,'$.hide_genders'),'[]') FROM profiles WHERE id=?1", [who.viewer.profile], |r| r.get(0))?;
    let hidden: Vec<String> = serde_json::from_str(&hidden).unwrap_or_default();
    let mut more: HashMap<i64, (Option<String>, i64, Option<String>)> = c.prepare_cached("SELECT id,birthdate,created_at,gender FROM performers")?.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?.collect::<rusqlite::Result<_>>()?;
    Ok(a.index.performers(c, &who.viewer, "").into_iter().filter_map(|(id, name, _, scenes, _)| {
        let (born, made, gender) = more.remove(&id)?;
        (!gender.is_some_and(|g| hidden.contains(&g))).then_some((id, Someone { name, born, made, scenes }))
    }).collect())
}
/// Every likely pair, the lower number first, with what speaks for it.
fn pairs(c: &Connection, all: &HashMap<i64, Someone>) -> Result<BTreeMap<(i64, i64), Alike>> {
    let mut out: BTreeMap<(i64, i64), Alike> = BTreeMap::new();
    let mut add = |x: i64, y: i64, why: Alike| { out.entry((x.min(y), x.max(y))).and_modify(|w| *w = why.min(*w)).or_insert(why); };
    let mut entries: HashMap<(String, String), BTreeSet<i64>> = HashMap::new();
    let mut tied: HashMap<i64, HashMap<String, HashSet<String>>> = HashMap::new();
    for r in c.prepare_cached("SELECT item,service,id FROM external_ids WHERE kind='performer'")?.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
        let (i, s, id) = r?;
        if !all.contains_key(&i) { continue; }
        tied.entry(i).or_default().entry(s.clone()).or_default().insert(id.clone());
        entries.entry((s, id)).or_default().insert(i);
    }
    // A database that has both, and each under a page of their own, says they are two.
    let two = |x: &i64, y: &i64| tied.get(x).zip(tied.get(y)).is_some_and(|(x, y)| x.iter().any(|(s, ids)| y.get(s).is_some_and(|o| ids.is_disjoint(o))));
    let born = |i: &i64| all[i].born.as_deref().filter(|b| b.len() == 10);
    let each = |ids: &BTreeSet<i64>| -> Vec<(i64, i64)> { ids.iter().flat_map(|x| ids.range(x + 1..).map(|y| (*x, *y))).collect() };
    for ids in entries.values() { for (x, y) in each(ids) {
        // One of the two is tied to the wrong entry, when everything else says they are two.
        if !(two(&x, &y) && born(&x).zip(born(&y)).is_some_and(|(x, y)| x != y)) { add(x, y, Alike::Entry); }
    } }
    let mut named: HashMap<String, BTreeSet<i64>> = HashMap::new();
    for (i, p) in all { named.entry(p.name.trim().to_lowercase()).or_default().insert(*i); }
    for (name, ids) in &named { for (x, y) in each(ids) {
        // A database can have one person twice, so the very same name and day are enough.
        if let Some((a, b)) = born(&x).zip(born(&y)) { if a == b { add(x, y, Alike::Birthday); } }
        // Many share a first name.
        else if name.contains(' ') && (all[&x].born.is_none() || all[&y].born.is_none()) && !two(&x, &y) { add(x, y, Alike::Name); }
    } }
    // The full name of one is another name of the other. What is another name of both says nothing: a first name, or one
    // that sisters go by as two.
    for r in c.prepare_cached("SELECT item,alias FROM aliases WHERE kind='performer'")?.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        let (x, name) = r?;
        let name = name.trim().to_lowercase();
        if !name.contains(' ') || !all.contains_key(&x) { continue; }
        for y in named.get(&name).into_iter().flatten().filter(|y| **y != x) { if born(&x).is_some() && born(&x) == born(y) && !two(&x, y) { add(x, *y, Alike::Birthday); } }
    }
    Ok(out)
}
fn pair(all: &HashMap<i64, Someone>, x: i64, y: i64) -> (One, One) { let (x, y) = (x.min(y), x.max(y)); ((x, all[&x].made), (y, all[&y].made)) }
fn person(c: &Connection, id: i64, scenes: u64) -> Result<DoublePerson> {
    let all = |sql: &str| -> Result<Vec<(String, String)>> { Ok(c.prepare_cached(sql)?.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?) };
    let services: Vec<DoubleEntry> = all("SELECT service,id FROM external_ids WHERE kind='performer' AND item=?1 ORDER BY 1,2")?.into_iter().map(|(s, i)| DoubleEntry { name: services::name(&s), page: services::person_page(&s, &i) }).collect();
    let aliases = all("SELECT alias,'' FROM aliases WHERE kind='performer' AND item=?1 ORDER BY 1")?.into_iter().map(|x| x.0).collect();
    Ok(c.prepare_cached("SELECT name,disambiguation,picture,birthdate,country,(picture IS NOT NULL)+(birthdate IS NOT NULL)+(country IS NOT NULL)+(gender IS NOT NULL)+(ethnicity IS NOT NULL)+(eye_color IS NOT NULL)+(hair_color IS NOT NULL)
        +(height_cm IS NOT NULL)+(measurements IS NOT NULL)+(details IS NOT NULL)+(career_start IS NOT NULL)+(SELECT count(*) FROM external_ids WHERE kind='performer' AND item=?1) FROM performers WHERE id=?1")?
        .query_row([id], |r| Ok(DoublePerson { id, name: r.get(0)?, disambiguation: r.get(1)?, picture: r.get(2)?, birthdate: r.get(3)?, country: r.get(4)?, filled: r.get(5)?, aliases, scenes, services }))?)
}

/// Performers who are probably here twice
///
/// By an entry at a database both are tied to, or by the full name and the day of birth. Nothing is changed.
#[utoipa::path(get, path = "/performers/doubles", tag = "Performers", params(Which), responses((status = 200, body = Doubles)))]
async fn doubles(State(a): S, who: Who, Query(w): Query<Which>) -> R<Json<Doubles>> {
    who.must_edit()?;
    if w.limit > 100 { return Err(Problem::field("limit", "At most 100")); }
    blocking(move || a.db.read(|c| {
        let (all, left) = (everyone(&a, c, &who)?, left(c)?);
        let (apart, mut some): (Vec<_>, Vec<_>) = pairs(c, &all)?.into_iter().partition(|((x, y), _)| left.contains(&pair(&all, *x, *y)));
        some.sort_by_key(|((x, y), why)| (*why, std::cmp::Reverse(all[x].scenes + all[y].scenes), *x, *y));
        let total = some.len();
        let mut q = c.prepare_cached("SELECT a.scene_id FROM scene_performers a JOIN scene_performers b ON b.scene_id=a.scene_id AND b.performer_id=?2 WHERE a.performer_id=?1")?;
        let pairs = some.into_iter().skip(w.offset).take(w.limit).map(|((x, y), why)| {
            let mut people = vec![person(c, x, all[&x].scenes)?, person(c, y, all[&y].scenes)?];
            people.sort_by_key(|p| std::cmp::Reverse((p.scenes, p.filled)));
            let both: Vec<i64> = q.query_map([x, y], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            Ok(Double { why, into: people[0].id, together: a.index.seen(&who.viewer, both).len(), people })
        }).collect::<Result<_>>()?;
        Ok(Json(Doubles { pairs, total, left: apart.len() }))
    })).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = LeavePerformers)]
struct Leave { /** Two who aren't the same person. Without it all pairs that were left alone, to bring them back */ #[serde(default)] performers: Option<[i64; 2]>, /** False brings them back */ leave: bool }
/// Say that two performers who look like one aren't
///
/// Everyone's list goes without them.
#[utoipa::path(post, path = "/performers/doubles/leave", tag = "Performers", request_body = Leave, responses((status = 204)))]
async fn leave(State(a): S, who: Who, Json(b): Json<Leave>) -> R<StatusCode> {
    who.must_edit()?;
    if b.performers.is_none() && b.leave || b.performers.is_some_and(|p| p[0] == p[1]) { return Err(Problem::field("performers", "Two different performers")); }
    blocking(move || {
        let all = a.db.read(|c| everyone(&a, c, &who))?;
        if let Some([x, y]) = b.performers { found((all.contains_key(&x) && all.contains_key(&y)).then_some(()))?; }
        a.db.write(|c| {
            let mut left = left(c)?;
            match b.performers {
                Some([x, y]) if b.leave => { left.insert(pair(&all, x, y)); }
                Some([x, y]) => { left.remove(&pair(&all, x, y)); }
                // Those of someone this person can't see stay as they are.
                None => left.retain(|(x, y)| !all.contains_key(&x.0) || !all.contains_key(&y.0)),
            }
            db::set_setting(c, LEFT, &left)
        })?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}

// Making one of them -----------------------------------------------------------------------------

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"into": 2, "performers": [7]}))]
struct MergePerformers { /** The one that stays */ into: i64, /** Those that go into it, at most twenty */ performers: Vec<i64> }
#[derive(Serialize, ToSchema)]
struct PerformersMerged { /** For `/runs/{id}/undo` */ run: i64 }

/// Tables with rows of a performer, by `performer_id`. All of them are kept, so that undoing puts them back.
const OF_PERFORMER: [&str; 3] = ["scene_performers", "performer_tags", "run_people"];
/// Tables with rows of anything, by `kind` and `item`.
const OF_ITEM: [&str; 10] = ["picks_rated", "sources", "links", "external_ids", "custom_fields", "custom_removed", "matches", "ratings", "favorites", "aliases"];
const OF_STASH: [&str; 4] = ["stash_links", "stash_agreed", "stash_choices", "stash_sends"];
/// What is filled in from the other one where it is empty.
const FILLED: [&str; 17] = ["gender", "birthdate", "death_date", "career_start", "career_end", "country", "ethnicity", "eye_color", "hair_color", "height_cm", "weight_kg", "measurements", "breast_type", "tattoos", "piercings", "details", "picture"];
#[derive(Serialize, Deserialize, Default)]
struct Gone {
    performer: Row, /** What people picked between them and another */ #[serde(default)] picks: Vec<crate::picks::Was>, /** Sparks that were for them */ #[serde(default)] sparks: Vec<i64>, rows: Vec<(String, Vec<Row>)>, /** What a plugin made of their photo */ media: Vec<Row>,
    /** What the one that stays got */ got: Vec<(String, Row)>, scenes: Vec<i64>, /** Of a photo that went along */ got_media: Vec<Row>,
    /** Known to a Stash that knows the one that stays as well: which Stash, and the number it is under meanwhile */ aside: Vec<(String, i64)>,
    /** Known to a Stash that didn't know the one that stays: its links and what both sides agreed on, as they were */ moved: Vec<(String, Vec<Row>, Vec<Row>)>,
    /** Those that had gone into this one, by the numbers they are under */ through: Vec<(String, i64)>,
    /** Lists of performers that both sides agreed on or that wait for a choice, before and after */ lists: Vec<(String, Row, Row)>,
}
fn text<'a>(r: &'a Row, k: &str) -> Option<&'a str> { r.get(k).and_then(Value::as_str) }
fn int(r: &Row, k: &str) -> Option<i64> { r.get(k).and_then(Value::as_i64) }

/// Puts one performer into another and notes all of it in the run.
fn take(r: &Run, id: i64, into: i64) -> Result<()> {
    let c = r.c;
    let mut g = Gone { performer: rows(c, "SELECT * FROM performers WHERE id=?1", id)?.pop().unwrap_or_default(), ..Default::default() };
    for t in OF_PERFORMER { g.rows.push((t.into(), rows(c, &format!("SELECT * FROM {t} WHERE performer_id=?1"), id)?)); }
    for t in OF_ITEM { g.rows.push((t.into(), rows(c, &format!("SELECT * FROM {t} WHERE kind='performer' AND item=?1"), id)?)); }
    g.media = rows(c, "SELECT * FROM plugin_media WHERE item_kind='performer' AND item_id=?1", id)?;
    let of = |g: &Gone, t: &str| g.rows.iter().find(|x| x.0 == t).map(|x| x.1.clone()).unwrap_or_default();

    for s in of(&g, "scene_performers").iter().filter_map(|s| int(s, "scene_id")) { if c.execute("INSERT OR IGNORE INTO scene_performers(scene_id,performer_id) VALUES(?1,?2)", [s, into])? > 0 { g.scenes.push(s); } }
    let theirs_goes = |f: &str| -> Result<bool> { Ok(!lookup::empty(&lookup::get(c, "performer", id, f)?) && lookup::empty(&lookup::get(c, "performer", into, f)?)) };
    if theirs_goes("picture")? {
        // The photo it was made from goes along, so that it can still be put back.
        for m in &g.media { let mut m = m.clone(); m.insert("item_id".into(), json!(into)); if insert(c, "plugin_media", &m)? { g.got_media.push(m); } }
    }
    for f in FILLED { if theirs_goes(f)? { r.set("performer", into, f, lookup::get(c, "performer", id, f)?)?; lookup::set_source(c, "performer", into, f, lookup::source(c, "performer", id, f)?.as_deref())?; } }
    for f in ["tags", "links", "services"] { r.more("performer", into, f, lookup::get(c, "performer", id, f)?.as_array().cloned().unwrap_or_default())?; }
    // Their names find the one that stays. Its own name isn't another name of it, however it is written.
    let (name, own) = (lookup::get(c, "performer", id, "name")?, lookup::get(c, "performer", into, "name")?);
    let mut known: HashSet<String> = lookup::get(c, "performer", into, "aliases")?.as_array().into_iter().flatten().chain([&own]).filter_map(Value::as_str).map(str::to_lowercase).collect();
    let names = std::iter::once(name.clone()).chain(lookup::get(c, "performer", id, "aliases")?.as_array().cloned().unwrap_or_default()).filter(|n| n.as_str().is_some_and(|n| known.insert(n.to_lowercase()))).collect();
    r.more("performer", into, "aliases", names)?;
    // Someone's own rating of the one that stays counts; without one they keep that of the other.
    for t in ["ratings", "picks_rated", "favorites", "custom_fields", "custom_removed"] {
        for mut row in of(&g, t) { row.insert("item".into(), json!(into)); if insert(c, t, &row)? { g.got.push((t.into(), row)); } }
    }
    stash(c, &mut g, id, into)?;
    g.picks = crate::picks::goes(c, "performer", id, Some(into))?;
    g.sparks = c.prepare_cached("UPDATE sparks SET performer_id=?2 WHERE performer_id=?1 RETURNING id")?.query_map([id, into], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    c.execute("DELETE FROM performers WHERE id=?1", [id])?;
    c.execute("DELETE FROM plugin_media WHERE item_kind='performer' AND item_id=?1", [id])?;
    c.execute("UPDATE performers SET updated_at=?2 WHERE id=?1", [into, db::now()])?;
    for s in of(&g, "scene_performers").iter().filter_map(|s| int(s, "scene_id")) { scenes::words_changed(c, s)?; }
    r.note("performer", into, &format!("{FIELD}{id}"), &serde_json::to_value(&g)?, &name)?;
    c.execute("INSERT OR IGNORE INTO run_people(run_id,performer_id,outcome) VALUES(?1,?2,'filled')", [r.id, into])?;
    Ok(())
}
/// What a connected Stash calls them is the one that stays from now on, so that a sync changes none of their scenes and
/// brings nobody back.
fn stash(c: &Connection, g: &mut Gone, id: i64, into: i64) -> Result<()> {
    let all: Vec<String> = c.prepare_cached("SELECT DISTINCT stash FROM stash_links WHERE kind='performer' AND item=?1")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    for s in all {
        if c.prepare_cached("SELECT 1 FROM stash_links WHERE stash=?1 AND kind='performer' AND item=?2")?.exists(params![s, into])? {
            let to = free(c)?;
            for t in OF_STASH { c.execute(&format!("UPDATE OR REPLACE {t} SET item=?3 WHERE stash=?1 AND kind='performer' AND item=?2"), params![s, id, to])?; }
            c.execute("INSERT INTO stash_agreed(stash,kind,item,field,value) VALUES(?1,'performer',?2,'into',?3)", params![s, to, into.to_string()])?;
            g.aside.push((s, to));
        } else {
            let mine = |sql: &str| -> Result<Vec<Row>> { Ok(rows(c, sql, id)?.into_iter().filter(|r| text(r, "stash") == Some(&s)).collect()) };
            let (links, agreed) = (mine("SELECT * FROM stash_links WHERE kind='performer' AND item=?1")?, mine("SELECT * FROM stash_agreed WHERE kind='performer' AND item=?1")?);
            for t in OF_STASH { c.execute(&format!("UPDATE OR REPLACE {t} SET item=?3 WHERE stash=?1 AND kind='performer' AND item=?2"), params![s, id, into])?; }
            // Undoing the copy that brought the other one mustn't take away the one that stays.
            c.execute("UPDATE stash_links SET made=0 WHERE stash=?1 AND kind='performer' AND item=?2", params![s, into])?;
            // Where the two differ, Stash keeps what it has until something is changed here.
            for f in agreed.iter().filter_map(|r| text(r, "field")) {
                let ours = lookup::get(c, "performer", into, f)?.to_string();
                c.execute("UPDATE stash_agreed SET kept=?4 WHERE stash=?1 AND kind='performer' AND item=?2 AND field=?3 AND value<>?4", params![s, into, f, ours])?;
            }
            g.moved.push((s, links, agreed));
        }
    }
    g.through = c.prepare_cached("SELECT stash,item FROM stash_agreed WHERE kind='performer' AND item<0 AND field='into' AND value=?1")?.query_map([id.to_string()], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    c.execute("UPDATE stash_agreed SET value=?2 WHERE kind='performer' AND item<0 AND field='into' AND value=?1", [id.to_string(), into.to_string()])?;
    // A scene had the one that went, on both sides. It is the other one now, on both sides.
    for (t, fields) in [("stash_agreed", ["value", "kept"]), ("stash_choices", ["ours", "theirs"])] {
        for before in rows(c, &format!("SELECT * FROM {t} WHERE kind='scene' AND field='performers' AND EXISTS(SELECT 1 FROM json_each('['||{t}.{}||','||coalesce({t}.{},'null')||']') l, json_each(iif(l.type='array',l.value,'[]')) WHERE json_each.value=?1)", fields[0], fields[1]), id)? {
            let mut after = before.clone();
            for f in fields { if let Some(l) = text(&before, f).and_then(|v| serde_json::from_str::<Vec<i64>>(v).ok()) { after.insert(f.into(), json!(json!(l.into_iter().map(|p| if p == id { into } else { p }).collect::<BTreeSet<_>>()).to_string())); } }
            set_list(c, t, fields, &before, &after)?;
            g.lists.push((t.into(), before, after));
        }
    }
    Ok(())
}
/// Changes one row to another, unless it was changed since.
fn set_list(c: &Connection, table: &str, [one, two]: [&str; 2], was: &Row, is: &Row) -> Result<()> {
    c.execute(&format!("UPDATE {table} SET {one}=?4,{two}=?5 WHERE stash=?1 AND kind='scene' AND item=?2 AND field=?3 AND {one} IS ?6 AND {two} IS ?7"),
        params![text(was, "stash"), int(was, "item"), text(was, "field"), text(is, one), text(is, two), text(was, one), text(was, two)])?;
    Ok(())
}

/// The one who went into this one comes back as they were, and what this one got from them goes.
pub fn undo(c: &Connection, into: i64, field: &str, before: &str) -> Result<()> {
    let mut g: Gone = serde_json::from_str(before)?;
    let was: i64 = field.strip_prefix(FIELD).unwrap_or_default().parse()?;
    // Someone new may have the number by now.
    if c.prepare_cached("SELECT 1 FROM performers WHERE id=?1")?.exists([was])? { g.performer.remove("id"); }
    if !c.prepare_cached("SELECT 1 FROM pictures WHERE hash=?1")?.exists([text(&g.performer, "picture")])? { g.performer.insert("picture".into(), Value::Null); }
    insert(c, "performers", &g.performer)?;
    let id = int(&g.performer, "id").unwrap_or_else(|| c.last_insert_rowid());
    for (t, all) in &g.rows { for row in all {
        let mut row = row.clone();
        row.insert(if OF_ITEM.contains(&t.as_str()) { "item" } else { "performer_id" }.into(), json!(id));
        // Another match may have its number by now.
        if !insert(c, t, &row)? && t == "matches" { row.remove("id"); insert(c, t, &row)?; }
    } }
    for m in &g.media { let mut m = m.clone(); m.insert("item_id".into(), json!(id)); insert(c, "plugin_media", &m)?; }
    for m in &g.got_media { c.execute("DELETE FROM plugin_media WHERE item_kind='performer' AND item_id=?1 AND plugin=?2 AND kind=?3 AND hash=?4", params![into, text(m, "plugin"), text(m, "kind"), text(m, "hash")])?; }
    for s in &g.scenes { c.execute("DELETE FROM scene_performers WHERE scene_id=?1 AND performer_id=?2", [*s, into])?; }
    for s in &g.sparks { c.execute("UPDATE sparks SET performer_id=?3 WHERE id=?1 AND performer_id=?2", [*s, into, id])?; }
    if id == was { crate::picks::back(c, "performer", id, Some(into), &g.picks)?; }
    crate::merge::give_back(c, "performer", into, &g.got)?;

    for (s, to) in &g.aside {
        c.execute("DELETE FROM stash_agreed WHERE stash=?1 AND kind='performer' AND item=?2 AND field='into'", params![s, to])?;
        for t in OF_STASH { c.execute(&format!("UPDATE OR REPLACE {t} SET item=?3 WHERE stash=?1 AND kind='performer' AND item=?2"), params![s, to, id])?; }
    }
    for (s, links, agreed) in &g.moved {
        for t in OF_STASH { c.execute(&format!("UPDATE OR REPLACE {t} SET item=?3 WHERE stash=?1 AND kind='performer' AND item=?2"), params![s, into, id])?; }
        for l in links { c.execute("UPDATE stash_links SET made=?3 WHERE stash=?1 AND kind='performer' AND stash_id=?2", params![s, text(l, "stash_id"), int(l, "made")])?; }
        for f in agreed { c.execute("UPDATE stash_agreed SET kept=?5 WHERE stash=?1 AND kind='performer' AND item=?2 AND field=?3 AND value=?4", params![s, id, text(f, "field"), text(f, "value"), text(f, "kept")])?; }
    }
    for (s, item) in &g.through { c.execute("UPDATE stash_agreed SET value=?3 WHERE stash=?1 AND kind='performer' AND item=?2 AND field='into'", params![s, item, id.to_string()])?; }
    // With another number the next sync finds out by itself what a scene has.
    if id == was { for (t, was, is) in &g.lists { set_list(c, t, if t == "stash_agreed" { ["value", "kept"] } else { ["ours", "theirs"] }, is, was)?; } }
    for s in g.rows.iter().filter(|x| x.0 == "scene_performers").flat_map(|x| &x.1).filter_map(|s| int(s, "scene_id")) { scenes::words_changed(c, s)?; }
    Ok(())
}

/// Make one performer of several who are the same person
///
/// Scenes, tags, links, names, databases and what is empty in the one that stays come from the others, and each person
/// keeps their rating. It can be undone.
#[utoipa::path(post, path = "/performers/merge", tag = "Performers", request_body = MergePerformers, responses((status = 200, body = PerformersMerged)))]
async fn merge(State(a): S, who: Who, Json(b): Json<MergePerformers>) -> R<Json<PerformersMerged>> {
    who.must_edit()?;
    let all: HashSet<i64> = b.performers.iter().copied().chain([b.into]).collect();
    if b.performers.is_empty() || b.performers.len() > 20 || all.len() != b.performers.len() + 1 { return Err(Problem::field("performers", "One to twenty others, each once")); }
    blocking(move || {
        found(a.db.read(|c| Ok(all.iter().all(|p| a.index.name(c, &who.viewer, "performers", *p).is_some())))?.then_some(()))?;
        let (run, photo) = a.db.write(|c| {
            let me = format!("person {}", who.id);
            let r = Run { c, id: lookup::new_run(c, Some(who.profile), WHAT)?, from: &me };
            for p in &b.performers { take(&r, *p, b.into)?; }
            Ok((r.id, c.query_row("SELECT 1 FROM changes WHERE run_id=?1 AND field='picture'", [r.id], |_| Ok(())).optional()?.is_some()))
        })?;
        a.names_changed()?;
        // A plugin may have something to make of the photo they got.
        if photo && let Err(e) = crate::plugins::passes(&a) { tracing::warn!("plugins: {e:#}"); }
        Ok(Json(PerformersMerged { run }))
    }).await
}

#[cfg(test)]
mod tests {
    /// What a plugin made of a photo goes along with the photo, and only then.
    #[test]
    fn what_was_made_of_a_photo_goes_with_it() {
        let t = tempfile::tempdir().unwrap();
        let db = crate::db::Db::open(&t.path().join("x.db")).unwrap();
        db.write(|c| {
            c.execute_batch("INSERT INTO pictures(hash) VALUES('old'),('new'); INSERT INTO plugins(id,version,base,changed_at) VALUES('sharp','1','x',0); INSERT INTO performers(id,name,picture,created_at,updated_at) VALUES(1,'Ada',NULL,0,0),(2,'Ada B','new',0,0),(3,'Ada C','old',0,0);
                INSERT INTO plugin_media VALUES('performer',2,'sharp','better','old','x','new','image/jpeg',1,1,1,0,1),('performer',3,'sharp','better','old','x','','',1,1,1,0,1)")?;
            let all = || -> anyhow::Result<Vec<String>> { Ok(c.prepare("SELECT item_id||hash FROM plugin_media ORDER BY 1")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?) };
            let r = crate::lookup::Run { c, id: crate::lookup::new_run(c, None, super::WHAT)?, from: "you" };
            for p in [2, 3] { super::take(&r, p, 1)?; }
            assert_eq!(all()?, ["1new"]);
            for p in [3, 2] {
                let field = format!("{}{p}", super::FIELD);
                super::undo(c, 1, &field, &c.query_row("SELECT before FROM changes WHERE field=?1", [&field], |r| r.get::<_, String>(0))?)?;
            }
            assert_eq!(all()?, ["2new", "3"]);
            Ok(())
        }).unwrap();
    }
    /// What was picked is about the one who stays, a pick between the two goes, and all of it comes back.
    #[test]
    fn picks_go_along_with_a_performer() {
        let t = tempfile::tempdir().unwrap();
        let db = crate::db::Db::open(&t.path().join("x.db")).unwrap();
        db.write(|c| {
            c.execute_batch("UPDATE sqlite_sequence SET seq=10 WHERE name='profiles'; INSERT INTO people(id,name,role,created_at) SELECT 1,'One','admin',0 WHERE NOT EXISTS(SELECT 1 FROM people WHERE id=1);
                INSERT INTO performers(id,name,created_at,updated_at) VALUES(1,'Ada',0,0),(2,'Ada B',0,0),(3,'Bea',0,0);
                INSERT INTO picks(id,profile_id,kind,left_id,right_id,says,at,request) VALUES(1,11,'performer',2,3,'left',1,'a'),(2,11,'performer',1,2,'right',2,'b'),(3,11,'performer',3,1,'left',3,'c')")?;
            let all = || -> anyhow::Result<Vec<String>> { Ok(c.prepare("SELECT id||':'||left_id||'-'||right_id FROM picks ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?) };
            let before = all()?;
            super::take(&crate::lookup::Run { c, id: crate::lookup::new_run(c, None, super::WHAT)?, from: "you" }, 2, 1)?;
            assert_eq!(all()?, ["1:1-3", "3:3-1"]);
            let field = format!("{}2", super::FIELD);
            super::undo(c, 1, &field, &c.query_row("SELECT before FROM changes WHERE field=?1", [&field], |r| r.get::<_, String>(0))?)?;
            assert_eq!(all()?, before);
            Ok(())
        }).unwrap();
    }
    /// A new table with something of a performer has to be thought of here, or merging loses it.
    #[test]
    fn every_table_with_something_of_a_performer_is_known() {
        let t = tempfile::tempdir().unwrap();
        let db = crate::db::Db::open(&t.path().join("x.db")).unwrap();
        let all: Vec<String> = db.read(|c| Ok(c.prepare("SELECT m.name FROM sqlite_master m WHERE m.type='table' AND (EXISTS(SELECT 1 FROM pragma_table_info(m.name) WHERE name IN ('performer_id','item_id','left_id')) OR (SELECT count(*) FROM pragma_table_info(m.name) WHERE name IN ('kind','item'))=2) ORDER BY 1")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)).unwrap();
        // Runs and jobs are the past.
        let mut known: Vec<&str> = super::OF_PERFORMER.iter().chain(&super::OF_ITEM).chain(&super::OF_STASH).copied().chain(["plugin_media", "picks", "sparks", "pairs", "changes", "jobs"]).collect();
        known.sort();
        assert_eq!(all, known);
    }
}
