//! Sending what changed in Alcova back to a connected Stash, as `docs/findings.md` (section 17) decided. Stash has no
//! conditional writes, so each change is checked here: the item is read from Stash just before it is written, and
//! written only while Stash still has the value both sides last agreed on. Each write is journaled before it goes,
//! and counts as sent only once Stash reads back the new value; only then does the agreed value move. An answer that
//! never came is checked the same way on the next turn, so nothing is sent twice. Sending runs after each sync.
use crate::lookup;
use crate::stash_live::{Failure, Saved, Stash};
use crate::{App, db, stash_live};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use utoipa::ToSchema;

pub const SENT: &str = "Sent to Stash";

/// Whether changes go to Stash, and since when.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug, Default, PartialEq)]
pub struct Sending { pub on: bool, /** Plays and Os newer than this go to Stash: from when sending was turned on */ pub since: Option<i64> }

/// How the last turn of sending went.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug, Default)]
pub struct LastSend {
    pub at: i64, pub seconds: f64,
    /** Fields written and read back */ pub sent: i64, /** Plays and Os added */ pub plays: i64,
    /** Changes Stash had already */ pub already: i64,
    /** Changes waiting for the next turn: Stash's answer was lost, or it couldn't be reached */ pub waiting: i64,
    /** Changes Stash refused, or that refer to something it doesn't have */ pub refused: i64,
    /** Changed in Stash too, or no longer there: not sent */ pub skipped: i64,
    /** For `/runs/{id}/undo`: undoing puts the old values back here, and the next turn sends them */ pub run: Option<i64>,
    /** Why it stopped, if it did */ pub error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum How { Text, Int, Real, Bool, Favorite, Ref(&'static str), Refs(&'static str), Texts, Aliases }

/// What is sent, kind by kind: the field here, Stash's name when it reads it and when it writes it, and how.
fn fields(kind: &str) -> &'static [(&'static str, &'static str, &'static str, How)] {
    use How::*;
    match kind {
        "scene" => &[("title", "title", "title", Text), ("code", "code", "code", Text), ("director", "director", "director", Text), ("details", "details", "details", Text), ("date", "date", "date", Text),
            ("studio_id", "studio", "studio_id", Ref("studio")), ("organized", "organized", "organized", Bool), ("tags", "tags", "tag_ids", Refs("tag")), ("performers", "performers", "performer_ids", Refs("performer")),
            ("links", "urls", "urls", Texts), ("rating@", "rating100", "rating100", Int)],
        "performer" => &[("name", "name", "name", Text), ("disambiguation", "disambiguation", "disambiguation", Text), ("details", "details", "details", Text), ("birthdate", "birthdate", "birthdate", Text),
            ("death_date", "death_date", "death_date", Text), ("country", "country", "country", Text), ("ethnicity", "ethnicity", "ethnicity", Text), ("eye_color", "eye_color", "eye_color", Text),
            ("hair_color", "hair_color", "hair_color", Text), ("height_cm", "height_cm", "height_cm", Int), ("weight_kg", "weight", "weight", Int), ("measurements", "measurements", "measurements", Text),
            ("tattoos", "tattoos", "tattoos", Text), ("piercings", "piercings", "piercings", Text), ("aliases", "alias_list", "alias_list", Aliases), ("links", "urls", "urls", Texts),
            ("tags", "tags", "tag_ids", Refs("tag")), ("rating@", "rating100", "rating100", Int), ("favorite@", "favorite", "favorite", Favorite)],
        "studio" => &[("name", "name", "name", Text), ("details", "details", "details", Text), ("parent_id", "parent_studio", "parent_id", Ref("studio")), ("aliases", "aliases", "aliases", Aliases),
            ("rating@", "rating100", "rating100", Int), ("favorite@", "favorite", "favorite", Favorite)],
        "tag" => &[("name", "name", "name", Text), ("details", "description", "description", Text), ("parents", "parents", "parent_ids", Refs("tag")), ("aliases", "aliases", "aliases", Aliases),
            ("favorite@", "favorite", "favorite", Favorite)],
        "moment" => &[("title", "title", "title", Text), ("seconds", "seconds", "seconds", Real), ("end_seconds", "end_seconds", "end_seconds", Real), ("tag_id", "primary_tag", "primary_tag_id", Ref("tag")),
            ("tags", "tags", "tag_ids", Refs("tag"))],
        _ => &[],
    }
}
fn field(kind: &str, f: &str) -> Option<(&'static str, &'static str, How)> {
    let plain = f.split_once('@').map_or(f, |(x, _)| x);
    fields(kind).iter().find(|(x, ..)| x.trim_end_matches('@') == plain && (x.ends_with('@') == f.contains('@'))).map(|(_, r, w, h)| (*r, *w, *h))
}
const READ: &[(&str, &str)] = &[
    ("tag", "query AlcovaOneTag($id: ID!) { findTag(id: $id) { id name description favorite created_at aliases parents { id } } }"),
    ("studio", "query AlcovaOneStudio($id: ID!) { findStudio(id: $id) { id name details rating100 favorite created_at aliases parent_studio { id } } }"),
    ("performer", "query AlcovaOnePerformer($id: ID!) { findPerformer(id: $id) { id name disambiguation details birthdate death_date country ethnicity eye_color hair_color height_cm weight measurements tattoos piercings rating100 favorite created_at alias_list urls tags { id } } }"),
    ("scene", "query AlcovaOneScene($id: ID!) { findScene(id: $id) { id title code director details date organized rating100 created_at urls play_history o_history studio { id } tags { id } performers { id } scene_markers { id title seconds end_seconds created_at primary_tag { id } tags { id } } } }"),
];
const WRITE: &[(&str, &str)] = &[
    ("tag", "mutation AlcovaSendTag($input: TagUpdateInput!) { tagUpdate(input: $input) { id } }"),
    ("studio", "mutation AlcovaSendStudio($input: StudioUpdateInput!) { studioUpdate(input: $input) { id } }"),
    ("performer", "mutation AlcovaSendPerformer($input: PerformerUpdateInput!) { performerUpdate(input: $input) { id } }"),
    ("scene", "mutation AlcovaSendScene($input: SceneUpdateInput!) { sceneUpdate(input: $input) { id } }"),
    ("moment", "mutation AlcovaSendMoment($input: SceneMarkerUpdateInput!) { sceneMarkerUpdate(input: $input) { id } }"),
];
fn query(list: &[(&str, &'static str)], kind: &str) -> &'static str { list.iter().find(|(k, _)| *k == kind).map(|(_, q)| *q).unwrap_or_default() }

/// One change to send: a field, or a play or an O (`after` is then its time).
#[derive(Clone, Debug)]
pub(crate) struct Change { pub kind: String, pub item: i64, pub stash_id: String, pub field: String, pub before: Value, pub after: Value, born: Option<i64>, scene: Option<String>, journal: Option<i64> }
impl Change { fn event(&self) -> bool { matches!(self.field.as_str(), "play" | "o") } }

/// Which item here each Stash id is, and back.
struct Links { here: HashMap<(String, String), i64>, there: HashMap<(String, i64), String> }
impl Links {
    fn load(c: &Connection, stash: &str) -> Result<Links> {
        let mut l = Links { here: HashMap::new(), there: HashMap::new() };
        for r in c.prepare(&format!("SELECT l.kind,l.stash_id,l.item,{} FROM stash_links l WHERE l.stash=?1 AND l.gone_at IS NULL", crate::doubles::ALSO))?.query_map([stash], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, Option<i64>>(3)?)))? {
            let (k, s, i, also) = r?;
            // Stash's other one of somebody: it is them here, and they are sent as the one that stayed.
            if let Some(i) = also { l.here.insert((k, s), i); continue; }
            l.here.insert((k.clone(), s.clone()), i);
            l.there.insert((k, i), s);
        }
        Ok(l)
    }
}

/// What changed here since both sides agreed and isn't waiting for a choice, and the owner's plays and Os since
/// sending was turned on. What was deleted here isn't sent. A change Stash refused, or that refers to something it lacks, isn't tried again until it
/// changes once more.
pub(crate) fn plan(c: &Connection, stash: &str, owner: i64, since: i64) -> Result<Vec<Change>> { plan_of(c, stash, owner, since, None) }
/// Like `plan`, or with `edited` only for items edited from then on and the owner's ratings and favourites that differ:
/// what a status can ask often, without comparing every field of a whole library.
fn plan_of(c: &Connection, stash: &str, owner: i64, since: i64, edited: Option<i64>) -> Result<Vec<Change>> {
    let rows: Vec<(String, i64, String, String, String, Option<i64>, Option<String>)> = c.prepare("SELECT l.kind,l.item,l.stash_id,a.field,a.value,l.stash_created,a.kept FROM stash_links l JOIN stash_agreed a ON a.stash=l.stash AND a.kind=l.kind AND a.item=l.item
        WHERE l.stash=?1 AND l.gone_at IS NULL AND CASE l.kind WHEN 'scene' THEN EXISTS(SELECT 1 FROM scenes WHERE id=l.item) WHEN 'moment' THEN EXISTS(SELECT 1 FROM markers WHERE id=l.item) WHEN 'tag' THEN EXISTS(SELECT 1 FROM tags WHERE id=l.item)
            WHEN 'studio' THEN EXISTS(SELECT 1 FROM studios WHERE id=l.item) ELSE EXISTS(SELECT 1 FROM performers WHERE id=l.item) END
        AND NOT EXISTS (SELECT 1 FROM stash_choices x WHERE x.stash=a.stash AND x.kind=a.kind AND x.item=a.item AND x.field=a.field)
        AND (?2 IS NULL OR EXISTS (SELECT 1 FROM changes ch JOIN runs r ON r.id=ch.run_id WHERE ch.kind=l.kind AND ch.item=l.item AND (r.at>=?2 OR r.undone_at>=?2))
            OR a.field='rating@'||?3 AND a.value IS NOT coalesce((SELECT CAST(rating AS TEXT) FROM ratings WHERE profile_id=?3 AND kind=l.kind AND item=l.item),'null')
            OR a.field='favorite@'||?3 AND (a.value='1') IS NOT EXISTS (SELECT 1 FROM favorites WHERE profile_id=?3 AND kind=l.kind AND item=l.item))
        ORDER BY l.kind,l.item,a.field")?
        .query_map(params![stash, edited, owner], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut last = c.prepare("SELECT state,after FROM stash_sends WHERE stash=?1 AND kind=?2 AND item=?3 AND field=?4 ORDER BY id DESC LIMIT 1")?;
    let mut out = vec![];
    for (kind, item, stash_id, f, value, born, kept) in rows {
        if field(&kind, &f).is_none() || f.split_once('@').is_some_and(|(_, p)| p != owner.to_string()) { continue; }
        let (before, after): (Value, Value) = (serde_json::from_str(&value)?, lookup::get(c, &kind, item, &f)?);
        if before == after || kept.map(|k| serde_json::from_str::<Value>(&k)).transpose()?.is_some_and(|k| k == after) { continue; }
        let tried: Option<(String, Option<String>)> = last.query_row(params![stash, kind, item, f], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        if let Some((state, Some(was))) = &tried && matches!(state.as_str(), "refused" | "reused" | "missing") && serde_json::from_str::<Value>(was)? == after { continue; }
        let scene = if kind == "moment" { c.query_row("SELECT l.stash_id FROM markers m JOIN stash_links l ON l.kind='scene' AND l.item=m.scene_id AND l.stash=?2 WHERE m.id=?1", params![item, stash], |r| r.get(0)).optional()? } else { None };
        out.push(Change { kind, item, stash_id, field: f, before, after, born, scene, journal: None });
    }
    let events: Vec<(i64, String, Option<i64>, String, i64)> = c.prepare("SELECT l.item,l.stash_id,l.stash_created,h.what,h.at FROM history h JOIN stash_links l ON l.stash=?1 AND l.kind='scene' AND l.item=h.scene_id AND l.gone_at IS NULL
        WHERE h.profile_id=?2 AND h.at>?3 AND NOT EXISTS (SELECT 1 FROM stash_sends s WHERE s.stash=?1 AND s.kind='scene' AND s.item=h.scene_id AND s.field=h.what AND s.after=h.at) ORDER BY h.at,h.id")?
        .query_map(params![stash, owner, since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<_>>()?;
    for (item, stash_id, born, what, at) in events { out.push(Change { kind: "scene".into(), item, stash_id, field: what, before: Value::Null, after: json!(at), born, scene: None, journal: None }); }
    Ok(out)
}

/// What sending a change would do now.
#[derive(Debug, PartialEq)]
enum Verdict { Send(Value), Already, Changed(Value), Gone, Reused, Missing(String) }

fn seconds(c: &Connection, at: &Value) -> Result<Option<i64>> { Ok(match at.as_str() { Some(s) => c.query_row("SELECT unixepoch(?1)", [s], |r| r.get(0))?, None => None }) }
/// A field as Stash has it, in Alcova's terms: what it refers to by the numbers it has here. A reference to something
/// not linked here is kept as Stash's id, so it never equals a value here.
fn theirs(links: &Links, how: How, v: &Value) -> Value {
    let id = |x: &Value| x["id"].as_str().map(String::from).or_else(|| x["id"].as_i64().map(|n| n.to_string()));
    match how {
        How::Text => match v { Value::String(s) if s.is_empty() => Value::Null, v => v.clone() },
        How::Int => match v.as_i64() { Some(0) | None => Value::Null, Some(n) => json!(n) },
        How::Real => v.as_f64().map_or(Value::Null, |x| json!(x)),
        How::Bool => json!(v.as_bool().unwrap_or(false) as i64),
        How::Favorite => if v.as_bool() == Some(true) { json!(1) } else { Value::Null },
        How::Ref(k) => match id(v) { None => Value::Null, Some(s) => links.here.get(&(k.into(), s.clone())).map_or_else(|| json!(format!("stash {s}")), |i| json!(i)) },
        How::Refs(k) => { let mut l: Vec<i64> = v.as_array().into_iter().flatten().filter_map(|x| links.here.get(&(k.into(), id(x)?)).copied()).collect(); l.sort(); l.dedup(); json!(l) }
        How::Texts => json!(v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).filter(|x| !x.is_empty()).collect::<Vec<_>>()),
        // As the copy keeps them: none empty, one of those that differ only in ASCII case (the first in order), in order.
        How::Aliases => {
            let mut one: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
            for x in v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).filter(|x| !x.is_empty()) {
                let e = one.entry(x.to_ascii_lowercase()).or_insert_with(|| x.to_string());
                if x < e.as_str() { *e = x.to_string(); }
            }
            let mut l: Vec<String> = one.into_values().collect();
            l.sort();
            json!(l)
        }
    }
}
/// The value to write. A list keeps what Stash has that Alcova doesn't link, such as tags left behind at the copy.
fn input(c: &Connection, links: &Links, how: How, ours: &Value, raw: &Value) -> Result<Result<Value, String>> {
    let there = |k: &str, i: i64| -> Result<Result<String, String>> {
        Ok(match links.there.get(&(k.to_string(), i)) { Some(s) => Ok(s.clone()), None => Err(format!("{} {} isn’t in Stash", k, crate::stash_sync::name_of(c, k, i)?)) })
    };
    Ok(Ok(match how {
        How::Bool => json!(ours.as_i64() == Some(1)),
        How::Favorite => json!(!ours.is_null()),
        How::Ref(k) => match ours.as_i64() { None => Value::Null, Some(i) => match there(k, i)? { Ok(s) => json!(s), Err(e) => return Ok(Err(e)) } },
        How::Refs(k) => {
            let mut out: Vec<String> = raw.as_array().into_iter().flatten().filter_map(|x| x["id"].as_str()).filter(|s| !links.here.contains_key(&(k.to_string(), s.to_string()))).map(String::from).collect();
            for i in ours.as_array().into_iter().flatten().filter_map(Value::as_i64) { match there(k, i)? { Ok(s) => out.push(s), Err(e) => return Ok(Err(e)) } }
            json!(out)
        }
        _ => ours.clone(),
    }))
}
fn ask(stash: &Stash, kind: &str, id: &str) -> Result<Value, Failure> {
    let k = if kind == "moment" { "scene" } else { kind };
    let name = format!("find{}{}", k[..1].to_uppercase(), &k[1..]);
    Ok(stash.try_ask(query(READ, k), json!({"id": id}))?[name].clone())
}
/// Reads the item from Stash and says what sending would do.
fn look(c: &Connection, stash: &Stash, links: &Links, x: &Change) -> Result<Result<Verdict, Failure>> {
    let found = match ask(stash, &x.kind, x.scene.as_deref().unwrap_or(&x.stash_id)) { Ok(v) => v, Err(e) => return Ok(Err(e)) };
    let found = if x.kind == "moment" { found["scene_markers"].as_array().into_iter().flatten().find(|m| m["id"].as_str() == Some(&x.stash_id)).cloned().unwrap_or(Value::Null) } else { found };
    if found.is_null() { return Ok(Ok(Verdict::Gone)); }
    if let (Some(born), Some(now)) = (x.born, seconds(c, &found["created_at"])?) && born != now { return Ok(Ok(Verdict::Reused)); }
    if x.event() {
        let at = x.after.as_i64().unwrap_or_default();
        let list = &found[if x.field == "play" { "play_history" } else { "o_history" }];
        for t in list.as_array().into_iter().flatten() { if seconds(c, t)? == Some(at) { return Ok(Ok(Verdict::Already)); } }
        return Ok(Ok(Verdict::Send(Value::Null)));
    }
    let (read, _, how) = field(&x.kind, &x.field).context("not a field that is sent")?;
    let now = theirs(links, how, &found[read]);
    Ok(Ok(if now == x.after { Verdict::Already } else if now != x.before { Verdict::Changed(now) } else {
        match input(c, links, how, &x.after, &found[read])? { Ok(v) => Verdict::Send(v), Err(why) => Verdict::Missing(why) }
    }))
}
fn write(stash: &Stash, x: &Change, value: Value) -> Result<(), Failure> {
    if x.event() {
        let (name, at) = (if x.field == "play" { "sceneAddPlay" } else { "sceneAddO" }, x.after.as_i64().unwrap_or_default());
        let when = chrono_free(at);
        return stash.try_ask(&format!("mutation AlcovaSendEvent($id: ID!, $times: [Timestamp!]) {{ {name}(id: $id, times: $times) {{ count }} }}"), json!({"id": x.stash_id, "times": [when]})).map(drop);
    }
    let (_, name, _) = field(&x.kind, &x.field).expect("planned fields are sent fields");
    stash.try_ask(query(WRITE, &x.kind), json!({"input": {"id": x.stash_id, name: value}})).map(drop)
}
/// A Unix time as Stash writes times, without a date library.
fn chrono_free(at: i64) -> String {
    let (days, secs) = (at.div_euclid(86_400), at.rem_euclid(86_400));
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", secs / 3600, secs % 3600 / 60, secs % 60)
}

/// One item of a dry run, in words.
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct Planned {
    /** `scene`, `performer`, `studio`, `tag` or `moment` */ pub kind: String, pub item: i64, pub name: String,
    /** A field, or `play` or `o` */ pub field: String,
    /** What Stash has now, and what it would get, in words */ pub stash: String, pub alcova: String,
    /** `send`, `already` (Stash has it), `changed` (Stash changed it too: a choice), `gone`, `reused` (the id names something else now) or `missing` (it refers to something Stash lacks) */ pub then: String,
    pub note: Option<String>,
}
/// What sending would do now, without writing anything. The first `most` changes are checked with Stash.
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct DryRun { pub changes: Vec<Planned>, /** All there is to send, also beyond those checked */ pub total: i64 }

fn when_words(v: &Value) -> String { v.as_i64().map(chrono_free).map(|s| s.replace('T', " ").trim_end_matches('Z').to_string()).unwrap_or_default() }
pub fn dry_run(a: &App, saved: &Saved, owner: i64, most: usize) -> Result<DryRun> {
    let stash = stash_live::connect(a, saved)?;
    let since = saved.send.since.unwrap_or_else(db::now);
    let (changes, links) = a.db.read(|c| Ok((plan(c, &saved.id, owner, since)?, Links::load(c, &saved.id)?)))?;
    let total = changes.len() as i64;
    let mut out = vec![];
    for x in changes.into_iter().take(most) {
        let verdict = a.db.read(|c| look(c, &stash, &links, &x))?.map_err(|e| anyhow::anyhow!("{e}"))?;
        out.push(a.db.read(|c| {
            let (then, theirs, note) = match verdict {
                Verdict::Send(_) => ("send", x.before.clone(), None), Verdict::Already => ("already", x.after.clone(), None), Verdict::Changed(v) => ("changed", v, None),
                Verdict::Gone => ("gone", Value::Null, None), Verdict::Reused => ("reused", Value::Null, None), Verdict::Missing(why) => ("missing", x.before.clone(), Some(why)),
            };
            let say = |v: &Value| -> Result<String> { if x.event() { Ok(when_words(v)) } else { crate::stash_sync::words(c, &x.kind, &x.field, v) } };
            Ok(Planned { name: crate::stash_sync::name_of(c, &x.kind, x.item)?, stash: if x.event() { String::new() } else { say(&theirs)? }, alcova: say(&x.after)?, field: x.field.split('@').next().unwrap_or_default().into(),
                kind: x.kind.clone(), item: x.item, then: then.into(), note })
        })?);
    }
    Ok(DryRun { changes: out, total })
}

/// What is unsure or waiting from before, then what changed since: checked, journaled, written, read back. Stops at
/// a refused key, a lost answer or a server error; what was sent stays sent.
pub fn send(a: &App, saved: &Saved, owner: i64) -> Result<LastSend> {
    let took = std::time::Instant::now();
    let mut last = LastSend { at: db::now(), ..Default::default() };
    let stash = stash_live::connect(a, saved)?;
    let since = saved.send.since.unwrap_or_else(db::now);
    let (mut todo, links) = a.db.read(|c| {
        let mut again: Vec<Change> = vec![];
        let rows: Vec<(i64, String, i64, String, String, Option<String>, Option<String>)> = c.prepare("SELECT id,kind,item,stash_id,field,before,after FROM stash_sends WHERE stash=?1 AND state IN ('sending','unsure','waiting') ORDER BY id")?
            .query_map([&saved.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect::<rusqlite::Result<_>>()?;
        for (id, kind, item, stash_id, field, before, after) in rows {
            let born = c.query_row("SELECT stash_created FROM stash_links WHERE stash=?1 AND kind=?2 AND stash_id=?3", params![saved.id, kind, stash_id], |r| r.get(0)).optional()?.flatten();
            let scene = if kind == "moment" { c.query_row("SELECT l.stash_id FROM markers m JOIN stash_links l ON l.kind='scene' AND l.item=m.scene_id AND l.stash=?2 WHERE m.id=?1", params![item, saved.id], |r| r.get(0)).optional()? } else { None };
            let parse = |v: Option<String>| -> Result<Value> { Ok(v.map(|v| serde_json::from_str(&v)).transpose()?.unwrap_or(Value::Null)) };
            again.push(Change { kind, item, stash_id, field, before: parse(before)?, after: parse(after)?, born, scene, journal: Some(id) });
        }
        let waiting: Vec<(String, i64, String)> = again.iter().map(|x| (x.kind.clone(), x.item, x.field.clone())).collect();
        again.extend(plan(c, &saved.id, owner, since)?.into_iter().filter(|x| !waiting.contains(&(x.kind.clone(), x.item, x.field.clone()))));
        Ok((again, Links::load(c, &saved.id)?))
    })?;
    let mut run: Option<i64> = None;
    let journal = |c: &Connection, x: &Change, state: &str, note: Option<&str>, tried: bool| -> Result<i64> {
        let after = x.after.to_string();
        let before = if x.event() { None } else { Some(x.before.to_string()) };
        Ok(match x.journal {
            Some(id) => { c.execute("UPDATE stash_sends SET state=?2,note=?3,at=?4,attempts=attempts+?5 WHERE id=?1", params![id, state, note, db::now(), tried as i64])?; id }
            None => { c.execute("INSERT INTO stash_sends(stash,kind,item,stash_id,field,before,after,state,attempts,note,at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)", params![saved.id, x.kind, x.item, x.stash_id, x.field, before, after, state, tried as i64, note, db::now()])?; c.last_insert_rowid() }
        })
    };
    for x in todo.iter_mut() {
        let verdict = match a.db.read(|c| look(c, &stash, &links, x))? {
            Ok(v) => v,
            Err(e) => { if x.journal.is_some() { a.db.write(|c| journal(c, x, "waiting", Some(&e.to_string()), false).map(drop))?; } last.waiting += 1; last.error = Some(e.to_string()); break; }
        };
        let value = match verdict {
            Verdict::Send(v) => v,
            Verdict::Already => { a.db.write(|c| { journal(c, x, "sent", Some("Stash had it already"), false)?; agree(c, &saved.id, x) })?; last.already += 1; continue; }
            Verdict::Changed(_) | Verdict::Gone | Verdict::Reused => {
                let state = match verdict { Verdict::Gone => "gone", Verdict::Reused => "reused", _ => "changed" };
                a.db.write(|c| journal(c, x, state, None, false).map(drop))?; last.skipped += 1; continue;
            }
            Verdict::Missing(why) => { a.db.write(|c| journal(c, x, "missing", Some(&why), false).map(drop))?; last.refused += 1; continue; }
        };
        let id = a.db.write(|c| journal(c, x, "sending", None, true))?;
        x.journal = Some(id);
        match write(&stash, x, value) {
            Ok(()) => {}
            Err(Failure::Refused(m)) => { a.db.write(|c| journal(c, x, "refused", Some(&m), false).map(drop))?; last.refused += 1; continue; }
            Err(e) => { let state = if e == Failure::Key { "waiting" } else { "unsure" }; a.db.write(|c| journal(c, x, state, Some(&e.to_string()), false).map(drop))?; last.waiting += 1; last.error = Some(e.to_string()); break; }
        }
        // Only what Stash reads back counts.
        match a.db.read(|c| look(c, &stash, &links, x))? {
            Ok(Verdict::Already) => {
                let r = a.db.write(|c| {
                    journal(c, x, "sent", None, false)?;
                    agree(c, &saved.id, x)?;
                    if x.event() { return Ok(run); }
                    let r = match run { Some(r) => r, None => lookup::new_run(c, Some(owner), SENT)? };
                    c.execute("UPDATE stash_sends SET run_id=?2 WHERE id=?1", params![id, r])?;
                    c.execute("INSERT OR REPLACE INTO changes(run_id,kind,item,field,before,after) VALUES(?1,?2,?3,?4,?5,?6)", params![r, x.kind, x.item, x.field, x.before.to_string(), x.after.to_string()])?;
                    Ok(Some(r))
                })?;
                run = r;
                if x.event() { last.plays += 1 } else { last.sent += 1 }
            }
            other => {
                let why = match other { Ok(v) => format!("read back: {v:?}"), Err(e) => e.to_string() };
                a.db.write(|c| journal(c, x, "unsure", Some(&why), false).map(drop))?;
                last.waiting += 1; last.error = Some(why); break;
            }
        }
    }
    last.run = run;
    last.seconds = took.elapsed().as_secs_f64();
    Ok(last)
}
/// Both sides have it now. Plays and Os have no agreed value: Stash having one is enough.
fn agree(c: &Connection, stash: &str, x: &Change) -> Result<()> {
    if !x.event() { c.execute("UPDATE stash_agreed SET value=?5,kept=NULL WHERE stash=?1 AND kind=?2 AND item=?3 AND field=?4", params![stash, x.kind, x.item, x.field, x.after.to_string()])?; }
    Ok(())
}

/// A change that didn't go, for the list under the sync.
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct NotSent { pub kind: String, pub item: i64, pub name: String, pub field: String, /** `refused`, `missing`, `unsure` or `waiting` */ pub state: String, pub note: Option<String>, pub at: i64 }
pub fn not_sent(c: &Connection, stash: &str) -> Result<Vec<NotSent>> {
    let rows: Vec<(String, i64, String, String, Option<String>, i64)> = c.prepare("SELECT kind,item,field,state,note,at FROM stash_sends s WHERE stash=?1 AND state IN ('refused','missing','unsure','waiting')
        AND id=(SELECT max(id) FROM stash_sends t WHERE t.stash=s.stash AND t.kind=s.kind AND t.item=s.item AND t.field=s.field AND (s.field NOT IN ('play','o') OR t.after=s.after)) ORDER BY at DESC LIMIT 100")?
        .query_map([stash], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<rusqlite::Result<_>>()?;
    rows.into_iter().map(|(kind, item, field, state, note, at)| Ok(NotSent { name: crate::stash_sync::name_of(c, &kind, item)?, field: field.split('@').next().unwrap_or_default().into(), kind, item, state, note, at })).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn times_are_written_as_stash_writes_them() {
        assert_eq!(super::chrono_free(0), "1970-01-01T00:00:00Z");
        assert_eq!(super::chrono_free(1_767_261_600), "2026-01-01T10:00:00Z");
        assert_eq!(super::chrono_free(951_782_400), "2000-02-29T00:00:00Z");
    }
}

/// How many changes here Stash doesn't have yet: edited since `edited`, the owner's ratings and favourites, and with
/// sending on, plays and Os since it was turned on. Without a choice or a refusal, the next turn sends them.
pub fn waiting(c: &Connection, stash: &str, owner: i64, sending: &Sending, edited: i64) -> Result<usize> {
    let since = if sending.on { sending.since.unwrap_or(i64::MAX) } else { i64::MAX };
    Ok(plan_of(c, stash, owner, since, Some(edited))?.len())
}
