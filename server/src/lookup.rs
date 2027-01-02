//! New scenes: asking services about them, deciding what is certain, and filling in details in a way that can be undone.
use crate::db::now;
use crate::services::{self, Client, Named, PersonFound, SceneFound};
use crate::{App, index::Viewer, measure, pictures::Kept, scenes::{self, Ref}, work::{self, ByName, Gender, NewFiles}};
use anyhow::{Context, Result, ensure};
use regex::Regex;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

// What is certain --------------------------------------------------------------------------------

/// How strongly a service's scene is tied to our file. The order matters: only the strongest are compared.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Tie { None, Name, Pictures, File }
pub struct Ours { pub oshash: Option<String>, pub phash: Option<String>, pub duration: Option<f64>, pub name: String }

fn apart(a: Option<f64>, b: Option<f64>) -> Option<f64> { Some((a.filter(|a| *a > 0.0)? - b?).abs()) }
/// The oshash only covers the ends of a file, so it also needs the same length. Similar pictures need a length within
/// 5 seconds, both where the fingerprint was reported and on the scene itself: people have reported fingerprints for the
/// wrong scene. (The limits are those of Stash's tagger.)
pub fn by_prints(o: &Ours, s: &SceneFound) -> Tie {
    let elsewhere = apart(o.duration, s.duration).is_some_and(|d| d > 5.0);
    let number = |h: &str| u64::from_str_radix(h, 16).ok();
    s.prints.iter().map(|p| {
        let off = apart(o.duration, p.duration).unwrap_or(f64::INFINITY);
        match p.algorithm.as_str() {
            "OSHASH" if off <= 1.0 && o.oshash.as_ref().is_some_and(|h| h.eq_ignore_ascii_case(&p.hash)) => Tie::File,
            "PHASH" if off <= 5.0 && !elsewhere && o.phash.as_deref().and_then(number).zip(number(&p.hash)).is_some_and(|(a, b)| (a ^ b).count_ones() <= 8) => Tie::Pictures,
            _ => Tie::None,
        }
    }).max().unwrap_or(Tie::None)
}

fn fold(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| !matches!(c, '\'' | '’')).map(|c| match c { 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a', 'é' | 'è' | 'ê' | 'ë' => 'e', 'í' | 'ì' | 'î' | 'ï' => 'i', 'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o', 'ú' | 'ù' | 'û' | 'ü' => 'u', 'ñ' => 'n', 'ç' => 'c', c => c }).collect()
}
fn words(s: &str) -> Vec<String> { fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(Into::into).collect() }
const SMALL: [&str; 24] = ["the", "a", "an", "and", "of", "to", "in", "on", "with", "for", "my", "her", "his", "is", "at", "it", "you", "i", "me", "xxx", "mp4", "1080p", "720p", "2160p"];
fn dates(name: &str) -> BTreeSet<String> {
    static D: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|\D)((?:19|20)?\d\d)[ ._-](\d\d)[ ._-](\d\d)(?:\D|$)").unwrap());
    let mut out = BTreeSet::new();
    for g in D.captures_iter(name) {
        // Year first, or day first when the year is short.
        for (y, m, d) in [(&g[1], &g[2], &g[3]), (&g[3], &g[2], &g[1])].into_iter().take(if g[1].len() == 2 { 2 } else { 1 }) {
            if (1..=12).contains(&m.parse().unwrap_or(0)) && (1..=31).contains(&d.parse().unwrap_or(0)) { out.insert(format!("{}{y}-{m}-{d}", if y.len() == 2 { "20" } else { "" })); }
        }
    }
    out
}
/// Whether the name of a file says enough to be this scene. The length has to agree as well: without it, a performer and a
/// title were wrong 224 times in 23,000 (docs/findings.md, 11).
pub fn by_name(o: &Ours, s: &SceneFound) -> bool {
    let stem = stem(&o.name);
    let (all, glued) = (words(stem).into_iter().collect::<BTreeSet<_>>(), words(stem).concat());
    let has = |n: &str, least: usize| { let w = words(n); w.len() >= least && w.concat().len() > 2 && glued.contains(&w.concat()) };
    let studio = s.studio.as_ref().is_some_and(|t| has(&t.name, 1) || t.parent.as_ref().is_some_and(|p| has(&p.name, 1)));
    let person = s.performers.iter().any(|p| has(&p.name, 2) || p.credited.as_ref().is_some_and(|n| has(n, 2)));
    let title: Vec<String> = s.title.iter().flat_map(|t| words(t)).filter(|w| !SMALL.contains(&w.as_str())).collect();
    let title = title.len() >= 2 && title.iter().filter(|w| all.contains(*w)).count() * 5 >= title.len() * 4;
    let date = s.date.as_ref().is_some_and(|d| dates(stem).contains(d));
    apart(o.duration, s.duration).is_some_and(|d| d <= 5.0) && (studio && date && (person || title) || person && title)
}
fn stem(name: &str) -> &str { name.rsplit_once('.').map_or(name, |x| x.0) }
/// What to search for when only the name of the file is known.
pub fn search_words(name: &str) -> String {
    static JUNK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\[[^\]]*\]|\b(?:\d{3,4}p|[48]k|uhd|fhd|hd|sd|xxx|web-?(?:dl|rip)?|x26[45]|h\.?26[45]|hevc|av1|aac|mp4|mkv|wmv|fps|60fps)\b").unwrap());
    let w = JUNK.replace_all(stem(name), " ").split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>().join(" ");
    w.chars().take(120).collect()
}

struct Judged { service: String, scene: SceneFound, sure: bool, why: String, score: f64 }
/// Puts what one service found in order, and says which one it certainly is, if any. How many people reported a
/// fingerprint doesn't settle a tie.
fn judge(service: &str, o: &Ours, found: Vec<SceneFound>, names: ByName) -> Vec<Judged> {
    // A service may answer with the same scene more than once, each with some of its fingerprints.
    let mut by_id: BTreeMap<String, (SceneFound, Tie)> = BTreeMap::new();
    for s in found {
        let mut t = by_prints(o, &s);
        if t == Tie::None && by_name(o, &s) { t = Tie::Name; }
        by_id.entry(s.id.clone()).and_modify(|x| x.1 = x.1.max(t)).or_insert((s, t));
    }
    let best = by_id.values().map(|x| x.1).max().unwrap_or(Tie::None);
    let one = by_id.values().filter(|x| x.1 == best).count() == 1;
    let mut out: Vec<Judged> = by_id.into_values().map(|(scene, tie)| {
        let sure = tie == best && one && (tie > Tie::Name || tie == Tie::Name && names == ByName::Add);
        let off = apart(o.duration, scene.duration);
        let why = match (tie, off) {
            (Tie::File, _) => "the same file".to_string(), (Tie::Pictures, _) => "the same pictures and length".into(), (Tie::Name, _) => "the name of the file and the length agree".into(),
            (_, Some(d)) if d <= 5.0 => "only the length agrees".into(),
            (_, Some(d)) => format!("{} {}", if d < 90.0 { format!("{d:.0} seconds") } else { format!("{:.0} minutes", d / 60.0) }, if o.duration > scene.duration { "shorter than yours" } else { "longer than yours" }),
            _ => "its length isn't known".into(),
        };
        Judged { service: service.into(), sure, why, score: tie as u8 as f64 * 100.0 - off.unwrap_or(900.0).min(900.0) / 10.0, scene }
    }).collect();
    out.sort_by(|a, b| b.sure.cmp(&a.sure).then(b.score.total_cmp(&a.score)));
    out.truncate(6);
    out
}

// Who is who -------------------------------------------------------------------------------------

/// Somebody a service names, seen from this library.
#[derive(Debug, PartialEq)]
pub enum Whom { Here(i64), New, /** One of these, or someone new */ Unclear(Vec<i64>), /** Of a gender that isn't added, or left out by someone */ Left }
pub fn whom(c: &Connection, service: &str, p: &PersonFound, leave: &[Gender]) -> Result<Whom> {
    // Also someone who is in the library already: they aren't put on scenes, nor filled in.
    if leave.iter().any(|g| p.gender.as_deref() == Some(g.word())) { return Ok(Whom::Left); }
    for id in std::iter::once(&p.id).chain(&p.merged) {
        if let Some(i) = c.prepare_cached("SELECT item FROM external_ids WHERE kind='performer' AND service=?1 AND id=?2")?.query_row([service, id], |r| r.get(0)).optional()? { return Ok(Whom::Here(i)); }
    }
    // A namesake that is tied to another record there is somebody else.
    let like: Vec<(i64, bool)> = c.prepare_cached("SELECT id,name=?1 FROM performers p WHERE (name=?1 OR id IN (SELECT item FROM aliases WHERE kind='performer' AND alias=?1)) AND NOT EXISTS(SELECT 1 FROM external_ids WHERE kind='performer' AND service=?2 AND item=p.id) ORDER BY id LIMIT 6")?
        .query_map([&p.name, service], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    // Unless they were born on the same day too: a database can have one person twice, so that is asked.
    let twins = twins(c, p)?;
    if twins.iter().any(|i| !like.iter().any(|l| l.0 == *i)) {
        let all: BTreeSet<i64> = like.iter().map(|l| l.0).chain(twins).collect();
        return Ok(Whom::Unclear(all.into_iter().collect()));
    }
    Ok(match like.as_slice() {
        [] => Whom::New,
        // Many people share a first name, so one alone says too little.
        [(i, true)] if p.name.contains(' ') && p.disambiguation.is_none() => Whom::Here(*i),
        _ => Whom::Unclear(like.into_iter().map(|x| x.0).collect()),
    })
}
/// Those here with this very name who were born on the very same day. Another name isn't enough: sisters born together
/// can have each other's, or one they go by as two.
fn twins(c: &Connection, p: &PersonFound) -> Result<Vec<i64>> {
    let Some(born) = p.birthdate.as_deref().filter(|b| b.len() == 10) else { return Ok(vec![]) };
    Ok(c.prepare_cached("SELECT id FROM performers WHERE birthdate=?2 AND name=?1 ORDER BY id LIMIT 6")?.query_map([&p.name, born], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}
/// The studio or tag here that a service means.
pub fn same(c: &Connection, kind: &str, service: &str, n: &Named) -> Result<Option<i64>> {
    let table = if kind == "studio" { "studios" } else { "tags" };
    if let Some(i) = c.prepare_cached("SELECT item FROM external_ids WHERE kind=?1 AND service=?2 AND id=?3")?.query_row([kind, service, &n.id], |r| r.get(0)).optional()? { return Ok(Some(i)); }
    if let Some(i) = c.prepare_cached(&format!("SELECT id FROM {table} WHERE name=?1"))?.query_row([&n.name], |r| r.get(0)).optional()? { return Ok(Some(i)); }
    let all: Vec<i64> = c.prepare_cached("SELECT DISTINCT item FROM aliases WHERE kind=?1 AND alias=?2 LIMIT 2")?.query_map([kind, &n.name], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(match all.as_slice() { [one] => Some(*one), _ => None })
}

// Filling in -------------------------------------------------------------------------------------

const COLUMNS: [&str; 9] = ["title", "date", "production_date", "code", "director", "details", "studio_id", "cover", "organized"];
pub(crate) const TAG: [&str; 4] = ["name", "details", "picture", "category_id"];
const STUDIO: [&str; 4] = ["name", "parent_id", "details", "picture"];
const COLLECTION: [&str; 3] = ["name", "details", "picture"];
const MOMENT: [&str; 4] = ["title", "seconds", "end_seconds", "tag_id"];
const PERSON: [&str; 19] = ["name", "disambiguation", "weight_kg", "details", "gender", "birthdate", "death_date", "career_start", "career_end", "country", "ethnicity", "eye_color", "hair_color", "height_cm", "measurements", "breast_type", "tattoos", "piercings", "picture"];
pub(crate) fn one(c: &Connection, sql: &str, item: i64) -> Result<Value> {
    Ok(c.prepare_cached(sql)?.query_row([item], |r| Ok(match r.get_ref(0)? { rusqlite::types::ValueRef::Null => Value::Null, rusqlite::types::ValueRef::Integer(i) => json!(i), rusqlite::types::ValueRef::Real(x) => json!(x), _ => json!(r.get::<_, String>(0)?) }))?)
}
/// A value as SQLite takes it.
fn param(v: &Value) -> rusqlite::types::Value {
    match v { Value::Null => rusqlite::types::Value::Null, Value::Bool(b) => (*b as i64).into(), Value::Number(n) => n.as_i64().map(Into::into).unwrap_or_else(|| n.as_f64().unwrap_or_default().into()), Value::String(s) => s.clone().into(), x => x.to_string().into() }
}
/// Someone's own rating or favourite, as `rating@3`: the person they belong to after the `@`.
fn whose<'a>(field: &'a str) -> Option<(&'a str, i64)> { let (f, p) = field.split_once('@')?; Some((f, p.parse().ok()?)).filter(|(f, _)| matches!(*f, "rating" | "favorite")) }
/// What a field holds now, as JSON. Lists are in a fixed order, so they can be compared.
pub(crate) fn get(c: &Connection, kind: &str, item: i64, field: &str) -> Result<Value> {
    let many = |sql: &str| -> Result<Value> { Ok(c.prepare_cached(sql)?.query_map([item], |r| Ok(match r.get_ref(0)? { rusqlite::types::ValueRef::Integer(i) => json!(i), _ => json!(r.get::<_, String>(0)?) }))?.collect::<rusqlite::Result<Vec<_>>>()?.into()) };
    if let Some(f) = field.strip_prefix(crate::custom::MARK) { return crate::custom::value(c, kind, item, f); }
    match (kind, field) {
        ("scene", "performers") => many("SELECT performer_id FROM scene_performers WHERE scene_id=?1 ORDER BY 1"),
        ("scene", "tags") => many("SELECT tag_id FROM scene_tags WHERE scene_id=?1 ORDER BY 1"),
        (_, "links") => many(&format!("SELECT url FROM links WHERE kind='{kind}' AND item=?1 ORDER BY position")),
        (_, "aliases") => many(&format!("SELECT alias FROM aliases WHERE kind='{kind}' AND item=?1 ORDER BY 1")),
        ("performer", "tags") => many("SELECT tag_id FROM performer_tags WHERE performer_id=?1 ORDER BY 1"),
        ("tag", "parents") => many("SELECT parent_id FROM tag_parents WHERE child_id=?1 ORDER BY 1"),
        ("tag", "children") => many("SELECT child_id FROM tag_parents WHERE parent_id=?1 ORDER BY 1"),
        ("tag", f) if TAG.contains(&f) => one(c, &format!("SELECT {f} FROM tags WHERE id=?1"), item),
        (_, "services") => many(&format!("SELECT service||' '||id FROM external_ids WHERE kind='{kind}' AND item=?1 ORDER BY 1")),
        ("scene", f) if COLUMNS.contains(&f) => one(c, &format!("SELECT {f} FROM scenes WHERE id=?1"), item),
        ("performer", f) if PERSON.contains(&f) => one(c, &format!("SELECT {f} FROM performers WHERE id=?1"), item),
        ("studio", f) if STUDIO.contains(&f) => one(c, &format!("SELECT {f} FROM studios WHERE id=?1"), item),
        ("collection", f) if COLLECTION.contains(&f) => one(c, &format!("SELECT {f} FROM collections WHERE id=?1"), item),
        ("moment", "tags") => many("SELECT tag_id FROM marker_tags WHERE marker_id=?1 ORDER BY 1"),
        ("moment", f) if MOMENT.contains(&f) => one(c, &format!("SELECT {f} FROM markers WHERE id=?1"), item),
        (_, f) if let Some((what, person)) = whose(f) => one(c, &if what == "rating" { format!("SELECT (SELECT rating FROM ratings WHERE profile_id={person} AND kind='{kind}' AND item=?1)") }
            else { format!("SELECT iif(EXISTS(SELECT 1 FROM favorites WHERE profile_id={person} AND kind='{kind}' AND item=?1),1,NULL)") }, item),
        _ => anyhow::bail!("no field {kind}.{field}"),
    }
}
pub(crate) fn put(c: &Connection, kind: &str, item: i64, field: &str, v: &Value) -> Result<()> {
    let each = |clear: &str, add: &str| -> Result<()> { c.execute(clear, [item])?; for (i, x) in v.as_array().into_iter().flatten().enumerate() { match x.as_i64() { Some(n) => c.execute(add, params![item, n, i as i64])?, None => c.execute(add, params![item, x.as_str(), i as i64])? }; } Ok(()) };
    if let Some(f) = field.strip_prefix(crate::custom::MARK) { return crate::custom::put(c, kind, item, f, param(v)); }
    match (kind, field) {
        // Someone may have removed the person or tag since; then it simply isn't put back.
        ("scene", "performers") => each("DELETE FROM scene_performers WHERE scene_id=?1", "INSERT OR IGNORE INTO scene_performers SELECT ?1,id FROM performers WHERE id=?2 AND ?3>=0"),
        ("scene", "tags") => each("DELETE FROM scene_tags WHERE scene_id=?1", "INSERT OR IGNORE INTO scene_tags SELECT ?1,id FROM tags WHERE id=?2 AND ?3>=0"),
        (_, "links") => each(&format!("DELETE FROM links WHERE kind='{kind}' AND item=?1"), &format!("INSERT INTO links VALUES('{kind}',?1,?3,?2)")),
        (_, "aliases") => each(&format!("DELETE FROM aliases WHERE kind='{kind}' AND item=?1"), &format!("INSERT OR IGNORE INTO aliases SELECT '{kind}',?1,?2 WHERE ?3>=0")),
        ("performer", "tags") => each("DELETE FROM performer_tags WHERE performer_id=?1", "INSERT OR IGNORE INTO performer_tags SELECT ?1,id FROM tags WHERE id=?2 AND ?3>=0"),
        ("tag", "parents") => each("DELETE FROM tag_parents WHERE child_id=?1", "INSERT OR IGNORE INTO tag_parents SELECT id,?1 FROM tags WHERE id=?2 AND id<>?1 AND ?3>=0"),
        ("tag", "children") => each("DELETE FROM tag_parents WHERE parent_id=?1", "INSERT OR IGNORE INTO tag_parents SELECT ?1,id FROM tags WHERE id=?2 AND id<>?1 AND ?3>=0"),
        ("tag", f) if TAG.contains(&f) => {
            let sql = format!("UPDATE tags SET {f}=?2,updated_at=?3 WHERE id=?1");
            match v.as_i64() { Some(n) => c.execute(&sql, params![item, n, now()])?, None => c.execute(&sql, params![item, v.as_str(), now()])? };
            Ok(())
        }
        (_, "services") => each(&format!("DELETE FROM external_ids WHERE kind='{kind}' AND item=?1"), &format!("INSERT INTO external_ids(kind,item,service,id,updated_at) SELECT '{kind}',?1,substr(?2,1,instr(?2,' ')-1),substr(?2,instr(?2,' ')+1),unixepoch() WHERE ?3>=0")),
        ("scene", f) if COLUMNS.contains(&f) => { let sql = format!("UPDATE scenes SET {f}=?2,updated_at=?3 WHERE id=?1"); match v.as_i64() { Some(n) => c.execute(&sql, params![item, n, now()])?, None => c.execute(&sql, params![item, v.as_str(), now()])? }; Ok(()) }
        ("studio", f) if STUDIO.contains(&f) => { c.execute(&format!("UPDATE studios SET {f}=?2,updated_at=?3 WHERE id=?1"), params![item, param(v), now()])?; Ok(()) }
        ("collection", f) if COLLECTION.contains(&f) => { c.execute(&format!("UPDATE collections SET {f}=?2,updated_at=?3 WHERE id=?1"), params![item, param(v), now()])?; Ok(()) }
        ("moment", "tags") => each("DELETE FROM marker_tags WHERE marker_id=?1", "INSERT OR IGNORE INTO marker_tags SELECT ?1,id FROM tags WHERE id=?2 AND ?3>=0"),
        ("moment", f) if MOMENT.contains(&f) => { c.execute(&format!("UPDATE markers SET {f}=?2 WHERE id=?1"), params![item, param(v)])?; Ok(()) }
        (_, f) if let Some((what, person)) = whose(f) => {
            if what == "rating" && !v.is_null() { c.execute(&format!("INSERT OR REPLACE INTO ratings(profile_id,kind,item,rating) VALUES({person},'{kind}',?1,?2)"), params![item, param(v)])?; }
            else if what == "rating" { c.execute(&format!("DELETE FROM ratings WHERE profile_id={person} AND kind='{kind}' AND item=?1"), [item])?; }
            else if v.is_null() { c.execute(&format!("DELETE FROM favorites WHERE profile_id={person} AND kind='{kind}' AND item=?1"), [item])?; }
            else { c.execute(&format!("INSERT OR IGNORE INTO favorites(profile_id,kind,item) VALUES({person},'{kind}',?1)"), [item])?; }
            Ok(())
        }
        // When someone last changed a person is left to Run, which knows whether it made them.
        ("performer", f) if PERSON.contains(&f) => {
            let sql = format!("UPDATE performers SET {f}=?2 WHERE id=?1");
            match v.as_i64() { Some(n) => c.execute(&sql, params![item, n])?, None => c.execute(&sql, params![item, v.as_str()])? };
            if f == "measurements" { let m = v.as_str().and_then(measure::read).unwrap_or_default(); c.execute("UPDATE performers SET bust=?2,cup=?3,waist=?4,hips=?5 WHERE id=?1", params![item, m.bust, m.cup, m.waist, m.hips])?; }
            Ok(())
        }
        _ => anyhow::bail!("no field {kind}.{field}"),
    }
}
pub(crate) fn empty(v: &Value) -> bool { v.is_null() || v.as_str() == Some("") || v.as_array().is_some_and(Vec::is_empty) }
pub(crate) fn source(c: &Connection, kind: &str, item: i64, field: &str) -> Result<Option<String>> { Ok(c.prepare_cached("SELECT source FROM sources WHERE kind=?1 AND item=?2 AND field=?3")?.query_row(params![kind, item, field], |r| r.get(0)).optional()?) }
pub(crate) fn set_source(c: &Connection, kind: &str, item: i64, field: &str, from: Option<&str>) -> Result<()> {
    match from { Some(s) => c.execute("INSERT OR REPLACE INTO sources VALUES(?1,?2,?3,?4,?5)", params![kind, item, field, s, now()])?, None => c.execute("DELETE FROM sources WHERE kind=?1 AND item=?2 AND field=?3", params![kind, item, field])? };
    Ok(())
}

/// Several changes that belong together and can be undone.
pub(crate) struct Run<'a> { pub c: &'a Connection, pub id: i64, pub from: &'a str }
impl Run<'_> {
    pub(crate) fn set(&self, kind: &str, item: i64, field: &str, to: Value) -> Result<()> {
        let before = get(self.c, kind, item, field)?;
        if before == to { return Ok(()); }
        self.note(kind, item, field, &before, &to)?;
        put(self.c, kind, item, field, &to)?;
        // Someone made in this run is still untouched, so undoing it can take them away again.
        if kind == "performer" && !self.c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1 AND kind='performer' AND item=?2 AND field='made'")?.exists(params![self.id, item])? { self.c.execute("UPDATE performers SET updated_at=?2 WHERE id=?1", params![item, now()])?; }
        set_source(self.c, kind, item, field, Some(self.from))
    }
    pub(crate) fn note(&self, kind: &str, item: i64, field: &str, before: &Value, after: &Value) -> Result<()> {
        // Changed twice in one run: what was there at first is what comes back.
        self.c.prepare_cached("INSERT INTO changes VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT DO UPDATE SET after=excluded.after")?.execute(params![self.id, kind, item, field, before.to_string(), source(self.c, kind, item, field)?, after.to_string()])?;
        Ok(())
    }
    /// Adds to a list what isn't in it yet.
    pub(crate) fn more(&self, kind: &str, item: i64, field: &str, add: Vec<Value>) -> Result<()> {
        let mut all = get(self.c, kind, item, field)?.as_array().cloned().unwrap_or_default();
        for x in add { if !all.contains(&x) { all.push(x); } }
        // In the order the database gives them back, so that undo can tell they weren't changed since: names ignore case.
        if field != "links" { all.sort_by(|a, b| a.as_i64().cmp(&b.as_i64()).then_with(|| a.as_str().map(str::to_lowercase).cmp(&b.as_str().map(str::to_lowercase)))); }
        self.set(kind, item, field, all.into())
    }
    pub(crate) fn known_as(&self, kind: &str, item: i64, id: &str) -> Result<()> { self.more(kind, item, "services", vec![json!(format!("{} {id}", self.from))]) }
    pub(crate) fn studio(&self, n: &Named) -> Result<i64> {
        let i = match same(self.c, "studio", self.from, n)? {
            Some(i) => i,
            None => {
                let parent = n.parent.as_ref().map(|p| self.studio(p)).transpose()?;
                self.c.execute("INSERT INTO studios(name,parent_id,created_at,updated_at) VALUES(?1,?2,?3,?3)", params![n.name, parent, now()])?;
                let i = self.c.last_insert_rowid();
                self.note("studio", i, "made", &Value::Null, &json!(n.name))?;
                i
            }
        };
        self.known_as("studio", i, &n.id)?;
        Ok(i)
    }
    /// The tag here that a service means, or a new one. None if several here go by that name.
    pub(crate) fn tag(&self, n: &Named) -> Result<Option<i64>> {
        if let Some(i) = same(self.c, "tag", self.from, n)? { return Ok(Some(i)); }
        if n.name.trim().is_empty() || self.c.prepare_cached("SELECT 1 FROM aliases WHERE kind='tag' AND alias=?1")?.exists([&n.name])? { return Ok(None); }
        self.c.execute("INSERT INTO tags(name,created_at,updated_at) VALUES(?1,?2,?2)", params![n.name, now()])?;
        let i = self.c.last_insert_rowid();
        self.note("tag", i, "made", &Value::Null, &json!(n.name))?;
        self.known_as("tag", i, &n.id)?;
        Ok(Some(i))
    }
    /// Somebody new, with everything the service knows.
    pub(crate) fn person(&self, p: &PersonFound, picture: Option<&Kept>) -> Result<i64> {
        let m = p.measurements.as_deref().and_then(measure::read).unwrap_or_default();
        if let Some(k) = picture { k.note(self.c)?; }
        self.c.execute("INSERT INTO performers(name,disambiguation,gender,birthdate,death_date,career_start,career_end,country,ethnicity,eye_color,hair_color,height_cm,measurements,bust,cup,waist,hips,breast_type,tattoos,piercings,picture,created_at,updated_at)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?22)", params![p.name, p.disambiguation, p.gender, p.birthdate, p.death_date, p.career_start, p.career_end, p.country, p.ethnicity, p.eye_color, p.hair_color, p.height_cm, p.measurements, m.bust, m.cup, m.waist, m.hips, p.breast_type, p.tattoos, p.piercings, picture.map(|k| &k.hash), now()])?;
        let i = self.c.last_insert_rowid();
        for (f, has) in [("name", true), ("gender", p.gender.is_some()), ("birthdate", p.birthdate.is_some()), ("country", p.country.is_some()), ("ethnicity", p.ethnicity.is_some()), ("eye_color", p.eye_color.is_some()), ("hair_color", p.hair_color.is_some()), ("height_cm", p.height_cm.is_some()),
            ("measurements", p.measurements.is_some()), ("breast_type", p.breast_type.is_some()), ("tattoos", p.tattoos.is_some()), ("piercings", p.piercings.is_some()), ("picture", picture.is_some())] { if has { set_source(self.c, "performer", i, f, Some(self.from))?; } }
        for a in p.aliases.iter().filter(|a| !a.eq_ignore_ascii_case(&p.name)) { self.c.execute("INSERT OR IGNORE INTO aliases VALUES('performer',?1,?2)", params![i, a])?; }
        self.note("performer", i, "made", &Value::Null, &json!(p.name))?;
        self.known_as("performer", i, &p.id)?;
        self.more("performer", i, "links", p.links.iter().map(|l| json!(l)).collect())?;
        Ok(i)
    }
}

impl Run<'_> {
    /// What is empty about somebody who is here, from what the service knows.
    pub(crate) fn fill_person(&self, i: i64, p: &PersonFound, picture: Option<&Kept>) -> Result<()> {
        let has = [("gender", p.gender.as_ref().map(|v| json!(v))), ("birthdate", p.birthdate.as_ref().map(|v| json!(v))), ("death_date", p.death_date.as_ref().map(|v| json!(v))), ("career_start", p.career_start.as_ref().map(|v| json!(v))),
            ("career_end", p.career_end.as_ref().map(|v| json!(v))), ("country", p.country.as_ref().map(|v| json!(v))), ("ethnicity", p.ethnicity.as_ref().map(|v| json!(v))), ("eye_color", p.eye_color.as_ref().map(|v| json!(v))),
            ("hair_color", p.hair_color.as_ref().map(|v| json!(v))), ("height_cm", p.height_cm.map(|v| json!(v))), ("measurements", p.measurements.as_ref().map(|v| json!(v))), ("breast_type", p.breast_type.as_ref().map(|v| json!(v))),
            ("tattoos", p.tattoos.as_ref().map(|v| json!(v))), ("piercings", p.piercings.as_ref().map(|v| json!(v))), ("picture", picture.map(|k| json!(k.hash)))];
        for (f, v) in has {
            let Some(v) = v.filter(|v| !empty(v)) else { continue };
            if !empty(&get(self.c, "performer", i, f)?) { continue; }
            if f == "picture" && let Some(k) = picture { k.note(self.c)?; }
            self.set("performer", i, f, v)?;
        }
        self.more("performer", i, "links", p.links.iter().map(|l| json!(l)).collect())
    }
}

/// What someone said about a person a service named: the id of somebody here, `new` or `no`.
pub type Answers = BTreeMap<String, String>;
/// Pictures for a scene and its new performers, loaded before anything is changed.
#[derive(Default)]
pub(crate) struct Loaded { pub cover: Option<Kept>, pub people: HashMap<String, Kept> }
pub(crate) fn decide(c: &Connection, service: &str, p: &PersonFound, leave: &[Gender], said: &Answers) -> Result<Whom> {
    Ok(match said.get(&p.id).map(String::as_str) { Some("new") => Whom::New, Some("no") => Whom::Left, Some(i) => Whom::Here(i.parse().ok().context("an id, new or no")?), None => whom(c, service, p, leave)? })
}
pub(crate) fn load(a: &App, client: Option<&Client>, service: &str, s: &SceneFound, said: &Answers, cover: bool) -> Result<Loaded> {
    let Some(client) = client else { return Ok(Loaded::default()) };
    // One that can't be loaded isn't worth losing the details.
    let one = |at: &Option<String>| at.as_ref().and_then(|u| client.picture(u).and_then(|b| Kept::new(a, &b)).inspect_err(|e| tracing::warn!("a picture from {}: {e:#}", services::name(service))).ok());
    let men = a.work.settings().leave_out;
    let bare = |c: &Connection, i: i64| -> Result<bool> { Ok(c.prepare_cached("SELECT 1 FROM performers WHERE id=?1 AND picture IS NULL")?.exists([i])?) };
    let new = a.db.read(|c| s.performers.iter().filter_map(|p| match decide(c, service, p, &men, said) { Ok(Whom::New) => Some(Ok(p)), Ok(Whom::Here(i)) => bare(c, i).map(|b| b.then_some(p)).transpose(), Ok(_) => None, Err(e) => Some(Err(e)) }).collect::<Result<Vec<_>>>())?;
    Ok(Loaded { cover: if cover { one(&s.cover) } else { None }, people: new.into_iter().filter_map(|p| Some((p.id.clone(), one(&p.picture)?))).collect() })
}
/// Fills in what is empty. What is there already stays, except a cover that was only a moment from the file.
/// What to fill in from a match, when someone chose.
#[derive(Serialize, Deserialize, utoipa::ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Want {
    /// Of `title`, `date`, `details`, `code`, `director`, `studio`, `performers`, `tags`, `cover` and `links`. All if left out
    #[serde(default = "every")] pub fields: Vec<String>,
    /// Performers who aren't here yet
    #[serde(default)] pub people: NewPeople,
}
#[derive(Serialize, Deserialize, utoipa::ToSchema, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum NewPeople { /** With all the service knows about them */ #[default] Full, /** Only their name */ Name, /** Not at all */ No }
pub const FIELDS: [&str; 10] = ["title", "date", "details", "code", "director", "studio", "performers", "tags", "cover", "links"];
fn every() -> Vec<String> { FIELDS.map(String::from).to_vec() }
impl Default for Want { fn default() -> Self { Want { fields: every(), people: NewPeople::Full } } }
impl Want { fn has(&self, f: &str) -> bool { self.fields.iter().any(|x| x == f) } }

/// What the settings say about who and what is added.
struct Adds { /** Genders that aren't */ leave: Vec<Gender>, /** Whether tags are that aren't here yet */ tags: bool }
fn adds(a: &App) -> Adds { let s = a.work.settings(); Adds { leave: s.leave_out, tags: s.new_tags } }
#[allow(clippy::too_many_arguments)]
fn apply(c: &Connection, run: i64, service: &str, scene: i64, s: &SceneFound, pics: &Loaded, adds: &Adds, said: &Answers, want: &Want) -> Result<()> {
    let r = Run { c, id: run, from: service };
    let fill = |field: &str, v: Option<Value>| -> Result<()> {
        let Some(v) = v.filter(|v| !empty(v)) else { return Ok(()) };
        if !want.has(match field { "production_date" => "date", "studio_id" => "studio", f => f }) { return Ok(()); }
        if empty(&get(c, "scene", scene, field)?) || field == "cover" && source(c, "scene", scene, "cover")?.as_deref() == Some("file") { r.set("scene", scene, field, v)?; }
        Ok(())
    };
    if let Some(k) = &pics.cover { k.note(c)?; }
    for (f, v) in [("title", &s.title), ("date", &s.date), ("production_date", &s.production_date), ("code", &s.code), ("director", &s.director), ("details", &s.details)] { fill(f, v.as_ref().map(|v| json!(v)))?; }
    fill("cover", pics.cover.as_ref().map(|k| json!(k.hash)))?;
    if let Some(n) = &s.studio && want.has("studio") && empty(&get(c, "scene", scene, "studio_id")?) { fill("studio_id", Some(json!(r.studio(n)?)))?; }
    // Who is in it comes from one service; what they know about each person fills in what is empty.
    let none = empty(&get(c, "scene", scene, "performers")?);
    let mut all = vec![];
    for p in s.performers.iter().filter(|_| want.has("performers")) {
        let who = match decide(c, service, p, &adds.leave, said)? {
            // Nobody is there to ask in a run over many scenes, and leaving them off the scene would go unseen.
            Whom::Unclear(l) => match twins(c, p)?.as_slice() { [one] => Whom::Here(*one), _ => Whom::Unclear(l) },
            w => w,
        };
        match who {
            Whom::Here(i) => {
                ensure!(c.prepare_cached("SELECT 1 FROM performers WHERE id=?1")?.exists([i])?, "there is no such performer");
                r.known_as("performer", i, &p.id)?;
                r.fill_person(i, p, pics.people.get(&p.id))?;
                all.push(json!(i));
            }
            Whom::New if none && want.people == NewPeople::Full => all.push(json!(r.person(p, pics.people.get(&p.id))?)),
            Whom::New if none && want.people == NewPeople::Name => all.push(json!(r.person(&PersonFound { id: p.id.clone(), name: p.name.clone(), gender: p.gender.clone(), ..Default::default() }, None)?)),
            _ => {}
        }
    }
    if none && want.has("performers") { r.more("scene", scene, "performers", all)?; }
    // The tags are the library's own words, so those it doesn't have are only added if that was chosen.
    if want.has("tags") && empty(&get(c, "scene", scene, "tags")?) { let all = s.tags.iter().filter_map(|t| if adds.tags { r.tag(t) } else { same(c, "tag", service, t) }.transpose()).collect::<Result<BTreeSet<_>>>()?; r.more("scene", scene, "tags", all.into_iter().map(|i| json!(i)).collect())?; }
    if want.has("links") { r.more("scene", scene, "links", s.links.iter().map(|l| json!(l)).collect())?; }
    r.known_as("scene", scene, &s.id)?;
    scenes::words_changed(c, scene)
}
/// Who a value comes from, when it was typed in: the person, in whichever of their profiles.
pub(crate) fn typed(c: &Connection, profile: i64) -> Result<String> { Ok(format!("person {}", c.prepare_cached("SELECT person_id FROM profiles WHERE id=?1")?.query_row([profile], |r| r.get::<_, i64>(0)).optional()?.unwrap_or(0))) }
/// `who` is a profile.
pub(crate) fn new_run(c: &Connection, who: Option<i64>, what: &str) -> Result<i64> { c.execute("INSERT INTO runs(person_id,profile_id,what,at) VALUES((SELECT person_id FROM profiles WHERE id=?1),?1,?2,?3)", params![who, what, now()])?; Ok(c.last_insert_rowid()) }

/// Whether what a change is about is still here. Only scenes and performers can go into another one.
fn there(c: &Connection, kind: &str, item: i64) -> Result<bool> {
    Ok(match kind { "scene" => c.prepare_cached("SELECT 1 FROM scenes WHERE id=?1")?.exists([item])?, "performer" => c.prepare_cached("SELECT 1 FROM performers WHERE id=?1")?.exists([item])?, _ => true })
}
/// Puts back what a run changed, for all its scenes or some, except where it was changed again since.
/// With `people`, only those performers' changes; else the scenes in `only`, or the whole run.
pub fn undo(a: &App, run: i64, only: Option<&[i64]>, people: Option<&[i64]>, changed: bool) -> Result<usize> {
    let touched = a.db.write(|c| {
        type Row = (String, i64, String, String, Option<String>, String);
        let all: Vec<Row> = c.prepare("SELECT kind,item,field,before,before_source,after FROM changes WHERE run_id=?1 AND NOT (kind='moment' AND field='found') ORDER BY kind<>'scene',item DESC")?.query_map([run], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<rusqlite::Result<_>>()?;
        let (mut touched, mut merged) = (BTreeSet::new(), false);
        // A scene that itself went into another since can't give anything back.
        for (kind, item, field, ..) in &all { if field.starts_with(crate::merge::FIELD) && !there(c, kind, *item)? { anyhow::bail!("these {kind}s went into another one since: undo that first"); } }
        // A run of performers lists each, and keeps where each value came from, so it is undone person by person.
        let by_person = c.prepare_cached("SELECT 1 FROM run_people WHERE run_id=?1")?.exists([run])?;
        if let Some(p) = people {
            let mut n = 0;
            for (kind, item, field, before, before_source, after) in all.iter().filter(|r| r.0 == "performer" && r.2 != "made" && p.contains(&r.1)) {
                if field.starts_with(crate::merge::FIELD) { crate::doubles::undo(c, *item, field, before)?; }
                else if there(c, kind, *item)? && get(c, kind, *item, field)? == serde_json::from_str::<Value>(after)? { put(c, kind, *item, field, &serde_json::from_str(before)?)?; set_source(c, kind, *item, field, before_source.as_deref())?; }
                c.execute("DELETE FROM changes WHERE run_id=?1 AND kind=?2 AND item=?3 AND field=?4", params![run, kind, item, field])?;
                c.execute("INSERT OR IGNORE INTO run_people(run_id,performer_id,outcome) SELECT ?1,id,'filled' FROM performers WHERE id=?2", [run, *item])?;
                c.execute("UPDATE matches SET state='open' WHERE kind='performer' AND item=?1 AND state='applied'", [item])?;
                n += 1;
            }
            if !c.prepare("SELECT 1 FROM changes WHERE run_id=?1")?.exists([run])? { c.execute("UPDATE runs SET undone_at=?2 WHERE id=?1", [run, now()])?; }
            return Ok((touched, n > 0));
        }
        for (kind, item, field, before, before_source, after) in all.iter().filter(|r| r.0 == "scene" && only.is_none_or(|o| o.contains(&r.1))) {
            // Gone since, or part of another scene: there is nothing to put it back on.
            if !c.prepare_cached("SELECT 1 FROM scenes WHERE id=?1")?.exists([*item])? { c.execute("DELETE FROM changes WHERE run_id=?1 AND kind=?2 AND item=?3 AND field=?4", params![run, kind, item, field])?; continue; }
            if field.starts_with(crate::merge::FIELD) { touched.insert(crate::merge::undo(c, *item, field, before)?); merged = true; }
            else if get(c, kind, *item, field)? == serde_json::from_str::<Value>(after)? { put(c, kind, *item, field, &serde_json::from_str(before)?)?; set_source(c, kind, *item, field, before_source.as_deref())?; }
            c.execute("DELETE FROM changes WHERE run_id=?1 AND kind=?2 AND item=?3 AND field=?4", params![run, kind, item, field])?;
            // So its page of results still lists it, as undone.
            c.execute("INSERT OR IGNORE INTO run_scenes(run_id,scene_id,outcome) VALUES(?1,?2,'filled')", [run, *item])?;
            if field == "tags" { crate::found::tags_back(c, *item)?; }
            touched.insert(*item);
        }
        let moments = crate::found::undo(c, run, only, changed)?;
        let whole = !c.prepare("SELECT 1 FROM changes WHERE run_id=?1 AND (kind='scene' OR kind='moment' AND field='found')")?.exists([run])?;
        let names = merged || whole && all.iter().any(|r| r.0 != "scene" && r.0 != "collection");
        // Someone who was here already was only tied to the service.
        for (kind, item, field, before, before_source, after) in all.iter().filter(|r| whole && r.0 != "scene" && r.2 != "made") {
            // Its scenes come back or go before the collection itself can go, below.
            if kind == "collection" { crate::collections::undo(c, *item, field, &serde_json::from_str(before)?, &serde_json::from_str(after)?)?; continue; }
            if field == "gone" { crate::tags::restore(c, run, *item, before)?; continue; }
            if field.starts_with(crate::merge::FIELD) { crate::doubles::undo(c, *item, field, before)?; }
            // One who went into another since has nothing left to put it back on.
            else if there(c, kind, *item)? && get(c, kind, *item, field)? == serde_json::from_str::<Value>(after)? {
                put(c, kind, *item, field, &serde_json::from_str(before)?)?;
                if by_person { set_source(c, kind, *item, field, before_source.as_deref())?; }
            }
            if by_person && kind == "performer" {
                c.execute("DELETE FROM changes WHERE run_id=?1 AND kind=?2 AND item=?3 AND field=?4", params![run, kind, item, field])?;
                c.execute("INSERT OR IGNORE INTO run_people(run_id,performer_id,outcome) SELECT ?1,id,'filled' FROM performers WHERE id=?2", [run, *item])?;
                c.execute("UPDATE matches SET state='open' WHERE kind='performer' AND item=?1 AND state='applied'", [item])?;
            }
        }
        // Who and what was added for these scenes goes as well, unless something uses it or someone worked on it since.
        // A studio goes before the one above it, which was made first.
        for (kind, item, ..) in all.iter().filter(|r| r.2 == "made") {
            if kind == "collection" { crate::collections::undo(c, *item, "made", &Value::Null, &Value::Null)?; continue; }
            let free = if kind == "performer" { "DELETE FROM performers WHERE id=?1 AND updated_at=created_at AND NOT EXISTS(SELECT 1 FROM scene_performers WHERE performer_id=?1) AND NOT EXISTS(SELECT 1 FROM ratings WHERE kind='performer' AND item=?1) AND NOT EXISTS(SELECT 1 FROM favorites WHERE kind='performer' AND item=?1) AND NOT EXISTS(SELECT 1 FROM sparks WHERE performer_id=?1) AND NOT EXISTS(SELECT 1 FROM picks WHERE kind='performer' AND ?1 IN (left_id,right_id))" }
                else if kind == "tag" { "DELETE FROM tags WHERE id=?1 AND updated_at=created_at AND NOT EXISTS(SELECT 1 FROM scene_tags WHERE tag_id=?1) AND NOT EXISTS(SELECT 1 FROM performer_tags WHERE tag_id=?1) AND NOT EXISTS(SELECT 1 FROM markers WHERE tag_id=?1) AND NOT EXISTS(SELECT 1 FROM marker_tags WHERE tag_id=?1) AND NOT EXISTS(SELECT 1 FROM tag_examples WHERE tag_id=?1) AND NOT EXISTS(SELECT 1 FROM tag_parents WHERE ?1 IN (parent_id,child_id)) AND NOT EXISTS(SELECT 1 FROM picks WHERE kind='tag' AND ?1 IN (left_id,right_id))" }
                else { "DELETE FROM studios WHERE id=?1 AND updated_at=created_at AND NOT EXISTS(SELECT 1 FROM scenes WHERE studio_id=?1) AND NOT EXISTS(SELECT 1 FROM studios WHERE parent_id=?1) AND NOT EXISTS(SELECT 1 FROM picks WHERE kind='studio' AND ?1 IN (left_id,right_id))" };
            if c.execute(free, [item])? > 0 { c.execute("DELETE FROM changes WHERE run_id=?1 AND kind=?2 AND item=?3", params![run, kind, item])?; }
        }
        for s in &touched {
            scenes::words_changed(c, *s)?;
            c.execute("UPDATE new_scenes SET state='looked',run_id=NULL,note=NULL WHERE scene_id=?1 AND run_id=?2", [*s, run])?;
            c.execute("UPDATE matches SET state='open' WHERE kind='scene' AND item=?1 AND state='applied'", [s])?;
        }
        if whole { c.execute("UPDATE runs SET undone_at=?2 WHERE id=?1", [run, now()])?; }
        touched.extend(moments);
        Ok((touched, names))
    })?;
    let (touched, names) = touched;
    // Only changed scenes are read again, unless people, studios or tags changed too: a few milliseconds instead of a second.
    if names { a.names_changed()?; } else { a.library_changed(&touched.iter().copied().collect::<Vec<_>>())?; }
    Ok(touched.len())
}

// Work -------------------------------------------------------------------------------------------

const BATCH: usize = 40;
fn job() -> work::NewJob { work::NewJob { kind: "lookup", item: 0, options: json!({}), priority: 50, delay_s: 0 } }
/// A scan made a scene for a new file.
pub fn found_new(c: &Connection, scene: i64, then: NewFiles) -> Result<()> {
    c.execute("INSERT INTO new_scenes(scene_id,state,fill,at) VALUES(?1,?2,?3,?4)", params![scene, if then == NewFiles::No { "new" } else { "asked" }, then == NewFiles::Auto, now()])?;
    if then != NewFiles::No { work::add(c, &job())?; }
    Ok(())
}
/// What happens with new files was chosen after these were found, and before anyone was asked about them.
pub fn chosen(c: &Connection, then: NewFiles) -> Result<()> {
    let n = c.execute("UPDATE new_scenes SET state=?1,fill=?2 WHERE state IN ('new','asked')", params![if then == NewFiles::No { "new" } else { "asked" }, then == NewFiles::Auto])?;
    if n > 0 && then != NewFiles::No { work::add(c, &job())?; }
    Ok(())
}
pub fn pictures_done(a: &App, scene: i64) -> Result<()> {
    if !a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM new_scenes WHERE scene_id=?1 AND state='asked'")?.exists([scene])?))? { return Ok(()); }
    a.db.write(|c| { work::add(c, &job()) })?;
    a.work.changed();
    Ok(())
}
/// Asks to look these up. What is certain is then filled in.
pub fn ask(a: &App, scenes: &[i64]) -> Result<usize> {
    let n = a.db.write(|c| {
        let mut n = 0;
        for s in scenes { if askable(c, *s)? { n += c.execute("UPDATE new_scenes SET state='asked',fill=1,early=0,note=NULL WHERE scene_id=?1 AND state IN ('new','looked')", [s])?; } }
        work::add(c, &job())?;
        Ok(n)
    })?;
    a.work.changed();
    Ok(n)
}
/// Scenes in libraries whose settings allow asking others.
const ASKABLE: &str = "scenes s JOIN files f ON f.id=s.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id JOIN libraries l ON l.id=r.library_id AND l.lookups=1";
pub fn askable(c: &Connection, scene: i64) -> Result<bool> { Ok(c.prepare_cached(&format!("SELECT 1 FROM {ASKABLE} WHERE s.id=?1"))?.exists([scene])?) }
const PRINT: &str = "(SELECT value FROM fingerprints WHERE file_id=f.id AND type=";
fn ours(c: &Connection, scene: i64) -> Result<Ours> {
    Ok(c.prepare_cached(&format!("SELECT {PRINT}'oshash'),{PRINT}'phash'),f.duration,f.name FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id=?1"))?.query_row([scene], |r| Ok(Ours { oshash: r.get(0)?, phash: r.get(1)?, duration: r.get(2)?, name: r.get(3)? }))?)
}
fn keep(c: &Connection, scene: i64, found: &[Judged]) -> Result<()> {
    c.execute("DELETE FROM matches WHERE kind='scene' AND item=?1 AND state='open'", [scene])?;
    for j in found {
        c.execute("INSERT INTO matches(kind,item,service,external_id,score,data,at,why,sure) VALUES('scene',?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT DO UPDATE SET score=excluded.score,data=excluded.data,why=excluded.why,sure=excluded.sure,state='open'",
            params![scene, j.service, j.scene.id, j.score, serde_json::to_string(&j.scene)?, now(), j.why, j.sure])?;
        c.execute("DELETE FROM not_found WHERE scene_id=?1 AND service=?2", params![scene, j.service])?;
    }
    Ok(())
}
/// Remembers which of the services that were asked about this file knew nothing of it.
fn knew_nothing<'a>(c: &Connection, scene: i64, o: &Ours, asked: impl IntoIterator<Item = &'a str>, found: &[Judged]) -> Result<()> {
    if o.oshash.is_none() && o.phash.is_none() { return Ok(()); }
    for s in asked { if !found.iter().any(|j| j.service == s) { c.prepare_cached("INSERT OR REPLACE INTO not_found VALUES(?1,?2,?3)")?.execute(params![scene, s, now()])?; } }
    Ok(())
}

/// Looks up everything that was asked for, some at a time.
pub fn work(a: &Arc<App>) -> Result<()> {
    let clients = services::clients(a)?;
    // Where nobody may be asked, they go back to waiting for a person.
    a.db.write(|c| Ok(c.execute(&format!("UPDATE new_scenes SET state='new' WHERE state='asked' AND (?1 OR scene_id NOT IN (SELECT s.id FROM {ASKABLE}))"), [clients.is_empty()])?))?;
    if clients.is_empty() { return Ok(()); }
    let mut run = None;
    let done = look_up(a, &clients, &mut run);
    if run.is_some() { a.names_changed()?; sort_new_tags(a)?; }
    done
}
fn look_up(a: &Arc<App>, clients: &[Client], run: &mut Option<i64>) -> Result<()> {
    loop {
        // Without a fingerprint of its pictures yet it is asked once early, as the file itself is often known.
        let all: Vec<(i64, Ours, bool)> = a.db.read(|c| {
            let pictures = "EXISTS(SELECT 1 FROM jobs WHERE kind='pictures' AND item=n.scene_id AND state<>'failed')";
            let ids: Vec<(i64, bool)> = c.prepare_cached(&format!("SELECT n.scene_id,{PRINT}'phash') IS NULL AND {pictures} FROM new_scenes n JOIN {ASKABLE}
                WHERE s.id=n.scene_id AND n.state='asked' AND (n.early=0 OR {PRINT}'phash') IS NOT NULL OR NOT {pictures}) ORDER BY n.scene_id DESC LIMIT {BATCH}"))?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            ids.into_iter().map(|(i, early)| Ok((i, ours(c, i)?, early))).collect()
        })?;
        if all.is_empty() { return Ok(()); }
        let prints: Vec<Vec<(String, String)>> = all.iter().map(|(_, o, _)| o.oshash.iter().map(|h| ("OSHASH".into(), h.clone())).chain(o.phash.iter().map(|h| ("PHASH".into(), h.clone()))).collect()).collect();
        let names = a.work.settings().names;
        let asked = json!(clients.iter().map(|c| &c.endpoint).collect::<Vec<_>>()).to_string();
        let mut found: Vec<Vec<Judged>> = all.iter().map(|_| vec![]).collect();
        for s in clients { for ((f, o), l) in found.iter_mut().zip(&all).zip(s.by_prints(&prints)?) { f.extend(judge(&s.endpoint, &o.1, l, names)); } }
        for ((scene, o, early), mut f) in all.into_iter().zip(found) {
            if f.is_empty() && !early && names != ByName::No {
                let w = search_words(&o.name);
                for s in clients {
                    if w.len() < 5 || f.iter().any(|j: &Judged| j.sure) { break; }
                    f.extend(judge(&s.endpoint, &o, s.by_words(&w)?, names));
                    // They are kind enough to answer, so there is no hurry.
                    std::thread::sleep(Duration::from_millis(if cfg!(test) { 0 } else { 250 }));
                }
            }
            if early && !f.iter().any(|j| j.sure) { a.db.write(|c| Ok(c.execute("UPDATE new_scenes SET early=1 WHERE scene_id=?1", [scene])?))?; continue; }
            let fill = a.db.write(|c| {
                keep(c, scene, &f)?;
                knew_nothing(c, scene, &o, clients.iter().map(|c| &c.endpoint[..]), &f)?;
                // Someone may have said meanwhile that it's fine as it is.
                Ok(c.query_row("UPDATE new_scenes SET state='looked',note=NULL,asked=?2 WHERE scene_id=?1 AND state='asked' RETURNING fill", params![scene, asked], |r| r.get::<_, bool>(0)).optional()?.unwrap_or(false))
            })?;
            if fill && f.iter().any(|j| j.sure) && let Err(e) = add_one(a, clients, run, None, &Choice { scene, r#match: None, people: Answers::new() }, false, "New scenes") { tracing::warn!("filling in scene {scene}: {e:#}"); }
            let _ = a.work.events.send(work::Event::Work);
        }
    }
}

#[derive(Serialize, Deserialize, utoipa::ToSchema, Clone)]
#[serde(deny_unknown_fields)]
pub struct Choice { pub scene: i64, /** Which of the matches. The certain one if left out */ #[serde(default)] pub r#match: Option<i64>, /** For performers that aren't clear, by their id at the service: the id of someone here, `new` or `no` */ #[serde(default)] pub people: Answers }
#[derive(Serialize, Deserialize)]
struct Fill { who: i64, scenes: Vec<Choice>, first: bool }
pub fn add(a: &App, who: i64, scenes: Vec<Choice>, first: bool) -> Result<usize> {
    let n = a.db.write(|c| {
        let mut n = 0;
        for s in &scenes { n += c.execute("UPDATE new_scenes SET state='adding',note=NULL WHERE scene_id=?1 AND state='looked'", [s.scene])?; }
        work::add(c, &work::NewJob { kind: "fill", item: 0, options: serde_json::to_value(Fill { who, scenes, first })?, priority: 50, delay_s: 0 })?;
        Ok(n)
    })?;
    a.work.changed();
    Ok(n)
}
/// Fills in the scenes someone chose.
pub fn fill(a: &Arc<App>, options: Value) -> Result<()> {
    let f: Fill = serde_json::from_value(options)?;
    let clients = services::clients(a)?;
    let mut run = None;
    for (i, s) in f.scenes.iter().enumerate() {
        if !a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM new_scenes WHERE scene_id=?1 AND state='adding'")?.exists([s.scene])?))? { continue; }
        if let Err(e) = add_one(a, &clients, &mut run, Some(f.who), s, f.first, "New scenes") { a.db.write(|c| Ok(c.execute("UPDATE new_scenes SET state='looked',note=?2 WHERE scene_id=?1", params![s.scene, format!("{e:#}")])?))?; }
        if let Some(n) = a.work.now.lock().unwrap().values_mut().find(|n| n.kind == "fill") { n.done = Some((i + 1) as f64 / f.scenes.len() as f64); }
        if i % 10 == 9 { a.names_changed()?; }
        let _ = a.work.events.send(work::Event::Work);
    }
    a.names_changed()?;
    sort_new_tags(a)
}
type Match = (i64, String, SceneFound, String, bool);
fn add_one(a: &App, clients: &[Client], run: &mut Option<i64>, who: Option<i64>, x: &Choice, first: bool, what: &str) -> Result<()> {
    let mut all: Vec<Match> = a.db.read(|c| c.prepare_cached("SELECT id,service,data,why,sure FROM matches WHERE kind='scene' AND item=?1 AND state='open' ORDER BY id")?.query_map([x.scene], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get(3)?, r.get(4)?)))?.map(|r| { let r = r?; Ok((r.0, r.1, serde_json::from_str(&r.2)?, r.3, r.4)) }).collect())?;
    // In the order the services were put in.
    let rank = |m: &Match| clients.iter().position(|c| c.endpoint == m.1).unwrap_or(usize::MAX);
    all.sort_by_key(|m| (rank(m), m.0));
    let m = match x.r#match { Some(i) => all.iter().find(|m| m.0 == i), None => all.iter().find(|m| m.4).or_else(|| all.first().filter(|_| first)) }.context("choose which one it is")?;
    let (id, service, s, why, sure) = m;
    let adds = adds(a);
    let unclear = a.db.read(|c| s.performers.iter().filter_map(|p| match decide(c, service, p, &adds.leave, &x.people) { Ok(Whom::Unclear(_)) => Some(Ok(p.name.as_str())), Ok(_) => None, Err(e) => Some(Err(e)) }).collect::<Result<Vec<_>>>())?;
    if !unclear.is_empty() { a.db.write(|c| Ok(c.execute("UPDATE new_scenes SET state='looked',note=?2 WHERE scene_id=?1 AND state<>'done'", params![x.scene, format!("Say who {} is", unclear.join(" and "))])?))?; return Ok(()); }
    let client = |s: &str| clients.iter().find(|c| c.endpoint == s);
    let pics = load(a, client(service), service, s, &x.people, true)?;
    // Other services that are certain of the same scene fill in what this one leaves empty, but only of a certain one:
    // a scene someone picked against them may well be another.
    let mut cover = pics.cover.is_none();
    let mut more = vec![];
    for o in all.iter().filter(|o| *sure && o.4 && o.1 != *service) {
        let p = load(a, client(&o.1), &o.1, &o.2, &Answers::new(), cover)?;
        cover &= p.cover.is_none();
        more.push((o, p));
    }
    a.db.write(|c| {
        let r = match *run { Some(r) => r, None => new_run(c, who, what)? };
        apply(c, r, service, x.scene, s, &pics, &adds, &x.people, &Want::default())?;
        for (o, p) in &more { apply(c, r, &o.1, x.scene, &o.2, p, &adds, &Answers::new(), &Want::default())?; c.execute("UPDATE matches SET state='applied' WHERE id=?1", [o.0])?; }
        c.execute("UPDATE matches SET state='applied' WHERE id=?1", [id])?;
        let mut how = if who.is_some() { "Chosen by you".to_string() } else { format!("{}: {why}", services::name(service)) };
        if !more.is_empty() { how += &format!(", more from {}", more.iter().map(|(o, _)| services::name(&o.1)).collect::<Vec<_>>().join(" and ")); }
        c.execute("UPDATE new_scenes SET state='done',note=?2,run_id=?3,at=unixepoch() WHERE scene_id=?1 AND state<>'done'", params![x.scene, how, r])?;
        *run = Some(r);
        Ok(())
    })
}

/// Words to search the services for, or a link to a scene at one of them. Words go to `some`, a link to whichever it points at.
fn by_words(some: &[&Client], all: &[Client], o: &Ours, words: &str, names: ByName) -> Result<Vec<Judged>> {
    let link = url::Url::parse(words.trim()).ok().filter(|u| u.scheme() == "https" || u.scheme() == "http");
    let mut found = vec![];
    if let Some(u) = link {
        let id = u.path_segments().and_then(|mut p| { p.find(|x| *x == "scenes")?; p.next() }).filter(|i| !i.is_empty());
        let s = all.iter().find(|s| url::Url::parse(&s.endpoint).is_ok_and(|e| e.host_str() == u.host_str() && e.port() == u.port())).context("that isn't a link to a service with a key")?;
        if let Some(f) = s.by_id(id.context("that isn't a link to a scene")?)? { found = judge(&s.endpoint, o, vec![f], names); }
    } else {
        ensure!(words.trim().len() > 1 && words.len() < 300, "write a few words, or paste a link");
        for s in some { if found.is_empty() { found = judge(&s.endpoint, o, s.by_words(words.trim())?, names); } }
    }
    Ok(found)
}

/// Looks for other words, or opens a link to a scene at a service. What was found before is replaced.
pub fn search(a: &App, scene: i64, words: &str) -> Result<()> {
    let clients = services::clients(a)?;
    ensure!(!clients.is_empty(), "no service has a key yet: see Settings, Metadata");
    ensure!(a.db.read(|c| askable(c, scene))?, "this library doesn't ask other services");
    let o = a.db.read(|c| ours(c, scene))?;
    let found = by_words(&clients.iter().collect::<Vec<_>>(), &clients, &o, words, a.work.settings().names)?;
    a.db.write(|c| { keep(c, scene, &found)?; c.execute("UPDATE new_scenes SET state='looked',note=?2 WHERE scene_id=?1 AND state IN ('new','asked','looked')", params![scene, if found.is_empty() { Some("Nothing found for those words") } else { None }])?; Ok(()) })
}

/// What asking from a scene's own page found.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Looked { /** The services asked, and what each said */ pub services: Vec<Asked>, /** To choose from */ pub matches: Vec<Candidate>, /** What filled it in, to undo */ pub run: Option<i64> }
fn prints(o: &Ours) -> Vec<(String, String)> { o.oshash.iter().map(|h| ("OSHASH".into(), h.clone())).chain(o.phash.iter().map(|h| ("PHASH".into(), h.clone()))).collect() }
/// Asks the services that don't know a scene yet, by its file, or by words or a link. A certain match fills in what is empty at once.
pub fn look_up_scene(a: &App, who: &Viewer, scene: i64, words: Option<&str>, apply: bool) -> Result<Looked> {
    let clients = services::clients(a)?;
    ensure!(!clients.is_empty(), "no service has a key yet: see Settings, Metadata");
    ensure!(a.db.read(|c| askable(c, scene))?, "this library doesn't ask other services");
    let (o, known) = a.db.read(|c| Ok((ours(c, scene)?, tied(c, scene)?)))?;
    let mut some: Vec<&Client> = clients.iter().filter(|c| !known.iter().any(|k| k.0 == c.endpoint)).collect();
    let names = a.work.settings().names;
    let mut found = vec![];
    // For the editor, a service that knows the scene already is asked for it by its id.
    let mut linked: Vec<String> = vec![];
    if !apply && words.is_none() {
        for c in clients.iter().filter(|c| !some.iter().any(|s| s.endpoint == c.endpoint)) {
            let Some((_, id)) = known.iter().find(|k| k.0 == c.endpoint) else { continue };
            if let Some(s) = c.by_id(id)? { found.push(Judged { service: c.endpoint.clone(), score: 1000.0, sure: true, why: "linked to it already".into(), scene: s }); linked.push(c.endpoint.clone()); }
        }
        if !found.is_empty() { some.clear(); }
    }
    if let Some(w) = words { found = by_words(&some, &clients, &o, w, names)?; } else {
        let p = vec![prints(&o)];
        if !p[0].is_empty() { for s in &some { found.extend(judge(&s.endpoint, &o, s.by_prints(&p)?.pop().unwrap_or_default(), names)); } }
        let w = search_words(&o.name);
        for s in &some { if !found.is_empty() || names == ByName::No || w.len() < 5 { break; } found.extend(judge(&s.endpoint, &o, s.by_words(&w)?, names)); }
    }
    a.db.write(|c| { keep(c, scene, &found)?; if words.is_none() { knew_nothing(c, scene, &o, some.iter().map(|c| &c.endpoint[..]), &found)?; } Ok(()) })?;
    let mut run = None;
    if apply && found.iter().any(|j| j.sure) { add_one(a, &clients, &mut run, Some(who.profile), &Choice { scene, r#match: None, people: Answers::new() }, false, "Scene")?; }
    let asked: Vec<String> = linked.into_iter().chain(some.iter().map(|c| c.endpoint.clone())).chain(found.iter().map(|j| j.service.clone())).collect();
    done_here(a, who, scene, &asked, run)
}
/// Fills in a scene from the match someone chose on its page.
pub fn use_here(a: &App, who: &Viewer, x: &Choice) -> Result<Looked> {
    let clients = services::clients(a)?;
    let service: String = a.db.read(|c| Ok(c.query_row("SELECT service FROM matches WHERE id=?1", [x.r#match.context("choose which one it is")?], |r| r.get(0))?))?;
    let mut run = None;
    add_one(a, &clients, &mut run, Some(who.profile), x, false, "Scene")?;
    done_here(a, who, x.scene, &[service], run)
}
pub(crate) fn tied(c: &Connection, scene: i64) -> Result<Vec<(String, String)>> { Ok(c.prepare_cached("SELECT service,id FROM external_ids WHERE kind='scene' AND item=?1")?.query_map([scene], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?) }
fn done_here(a: &App, who: &Viewer, scene: i64, asked: &[String], run: Option<i64>) -> Result<Looked> {
    if run.is_some() {
        // What wasn't chosen has no list to wait on here.
        a.db.write(|c| Ok(c.execute("DELETE FROM matches WHERE kind='scene' AND item=?1 AND state='open' AND NOT EXISTS(SELECT 1 FROM new_scenes WHERE scene_id=?1 AND state<>'done')", [scene])?))?;
        a.names_changed()?;
        sort_new_tags(a)?;
    }
    a.db.read(|c| {
        let ids = tied(c, scene)?;
        let open: Vec<String> = c.prepare_cached("SELECT service FROM matches WHERE kind='scene' AND item=?1 AND state='open'")?.query_map([scene], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut seen = vec![];
        let services = asked.iter().filter(|e| { let new = !seen.contains(e); seen.push(e); new }).map(|e| {
            let id = ids.iter().find(|x| &x.0 == e);
            Asked { name: services::name(e), state: if id.is_some() { "used" } else if open.contains(e) { "found" } else { "nothing" }, page: id.and_then(|x| services::page(e, &x.1)) }
        }).collect();
        Ok(Looked { services, matches: if run.is_some() { vec![] } else { candidates(a, c, who, scene)? }, run })
    })
}

// Kinds of tags ----------------------------------------------------------------------------------

/// How many tags a service knows, and how many of those have a category.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Sorted { /** Tags tied to a service with a key */ pub tags: i64, /** Those with a category */ pub sorted: i64, pub categories: i64, /** Getting them now */ pub working: bool }
pub fn sorted(a: &App) -> Result<Sorted> {
    let keyed: Vec<String> = services::clients(a)?.into_iter().map(|c| c.endpoint).collect();
    let working = a.work.now.lock().unwrap().values().any(|n| n.kind == "categories");
    a.db.read(|c| {
        let tags: i64 = c.query_row("SELECT count(DISTINCT item) FROM external_ids WHERE kind='tag' AND service IN (SELECT value FROM json_each(?1))", [json!(keyed).to_string()], |r| r.get(0))?;
        let (sorted, categories) = c.query_row("SELECT count(*),count(DISTINCT category_id) FROM tags WHERE category_id IS NOT NULL", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(Sorted { tags, sorted, categories, working })
    })
}
/// Asks again about every tag, also those asked before.
pub fn sort_tags(a: &App) -> Result<()> { a.db.write(|c| work::add(c, &work::NewJob { kind: "categories", item: 0, options: json!({"all": true}), priority: 40, delay_s: 0 }))?; a.work.changed(); Ok(()) }
/// Tags a service with a key knows but was never asked about get their category by themselves: having a key is asking.
pub fn sort_new_tags(a: &App) -> Result<()> {
    let keyed: Vec<String> = services::clients(a)?.into_iter().map(|c| c.endpoint).collect();
    if keyed.is_empty() { return Ok(()); }
    let any = a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM external_ids e JOIN tags t ON t.id=e.item WHERE e.kind='tag' AND t.category_at IS NULL AND e.service IN (SELECT value FROM json_each(?1)) LIMIT 1")?.exists([json!(keyed).to_string()])?))?;
    let unread = keyed.iter().map(|k| listed(a, k)).collect::<Result<Vec<_>>>()?.contains(&false);
    if any || unread { a.db.write(|c| work::add(c, &work::NewJob { kind: "categories", item: 0, options: json!({"all": false}), priority: 30, delay_s: 0 }))?; a.work.changed(); }
    Ok(())
}
/// Reads each service's whole list of tags, unless it was read in the last week and nobody asked, and gives the tags linked
/// to it their category there. The first service in order that has one decides.
pub fn categories(a: &Arc<App>, options: Value) -> Result<()> {
    let all = options["all"].as_bool().unwrap_or(true);
    let clients = services::clients(a)?;
    let mut decided = std::collections::HashSet::new();
    let mut asked = std::collections::HashSet::new();
    for client in &clients {
        let ids: Vec<(i64, String)> = a.db.read(|c| Ok(c.prepare("SELECT e.item,e.id FROM external_ids e JOIN tags t ON t.id=e.item WHERE e.kind='tag' AND e.service=?1 AND (?2 OR t.category_at IS NULL) ORDER BY e.item")?.query_map(params![client.endpoint, all], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?))?;
        let ids: Vec<(i64, String)> = ids.into_iter().filter(|x| !decided.contains(&x.0)).collect();
        asked.extend(ids.iter().map(|x| x.0));
        if all || !listed(a, &client.endpoint)? { if let Err(e) = read_tags(a, client) { tracing::warn!("tags from {}: {e:#}", services::name(&client.endpoint)); } }
        a.db.write(|c| {
            for (t, id) in &ids {
                let Some(k) = c.prepare_cached("SELECT category_id FROM service_tags WHERE service=?1 AND id=?2 AND category_id IS NOT NULL")?.query_row(params![client.endpoint, id], |r| r.get::<_, i64>(0)).optional()? else { continue };
                c.execute("UPDATE tags SET category_id=?2 WHERE id=?1", params![t, k])?;
                decided.insert(*t);
            }
            Ok(())
        })?;
    }
    // Also those no service had a category for, or it would be asked after every look-up.
    a.db.write(|c| {
        for t in &asked { c.execute("UPDATE tags SET category_at=unixepoch() WHERE id=?1", [t])?; }
        Ok(c.execute("DELETE FROM tag_categories WHERE service<>'own' AND id NOT IN (SELECT category_id FROM tags WHERE category_id IS NOT NULL UNION SELECT category_id FROM service_tags WHERE category_id IS NOT NULL)", [])?)
    })?;
    let _ = a.work.events.send(work::Event::Work);
    Ok(())
}
/// Whether a service's list of tags was read in the last week.
pub(crate) fn listed(a: &App, service: &str) -> Result<bool> { a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM service_lists WHERE service=?1 AND what='tags' AND at>unixepoch()-7*86400")?.exists([service])?)) }
/// Reads every tag a service knows, a page at a time, and keeps them in place of those read before.
pub(crate) fn read_tags(a: &App, client: &services::Client) -> Result<()> {
    let mut all = vec![];
    for page in 1..=300 {
        let (count, l) = client.tags(page)?;
        let n = l.len();
        all.extend(l);
        // ThePornDB's count isn't the number of tags: a page that isn't full is the last.
        if n < 100 || (page * 100 >= count && count > 100) { break; }
        if !cfg!(test) { std::thread::sleep(Duration::from_millis(250)); }
    }
    a.db.write(|c| {
        c.execute("DELETE FROM service_tags WHERE service=?1", [&client.endpoint])?;
        for t in &all {
            let cat: Option<i64> = match &t.category { Some(k) => Some(c.query_row("INSERT INTO tag_categories(service,external_id,name,grp,description) VALUES(?1,?2,?3,?4,?5) ON CONFLICT DO UPDATE SET name=excluded.name,grp=excluded.grp,description=excluded.description RETURNING id",
                params![client.endpoint, k.id, k.name, k.group, k.description], |r| r.get(0))?), None => None };
            c.execute("INSERT OR REPLACE INTO service_tags(service,id,name,aliases,category_id,description) VALUES(?1,?2,?3,?4,?5,?6)", params![client.endpoint, t.id, t.name, json!(t.aliases).to_string(), cat, t.description])?;
        }
        c.execute("INSERT OR REPLACE INTO service_lists VALUES(?1,'tags',unixepoch())", [&client.endpoint])?;
        Ok(())
    })
}

// What is shown ----------------------------------------------------------------------------------

#[derive(Serialize, utoipa::ToSchema)]
pub struct Candidate {
    pub id: i64, #[schema(example = "StashDB")] pub service: String, /** The scene there */ pub page: Option<String>, /** Why it was found */ pub why: String, pub sure: bool, pub title: Option<String>, pub studio: Option<String>, pub date: Option<String>, pub duration: Option<f64>, /** See `/matches/{id}/picture` */ pub has_picture: bool, /** All it has, the best first */ pub pictures: Vec<MatchPicture>,
    pub performers: Vec<Somebody>, /** Tags this library has too */ pub tags: Vec<String>, /** How many it doesn't have */ pub other_tags: usize, /** Those of them that are added when this match is used */ pub new_tags: Vec<String>,
    /// Everything else it knows, for the editor
    pub more: More,
}
/// A picture to choose, for `image` at `/matches/{id}/picture` and `match_picture` when saving. The size is the original's, 0 if the service doesn't say.
#[derive(Serialize, utoipa::ToSchema)]
pub struct MatchPicture { pub id: String, pub width: i64, pub height: i64 }
pub fn offered(all: &[services::Image]) -> Vec<MatchPicture> { all.iter().map(|i| MatchPicture { id: i.id(), width: i.width, height: i.height }).collect() }
/// What a match knows beyond what is shown on its card. `here` is the same thing in this library, if it has it.
#[derive(Serialize, utoipa::ToSchema)]
pub struct More { pub code: Option<String>, pub director: Option<String>, pub details: Option<String>, pub links: Vec<String>, pub studio: Option<Theirs>, pub tags: Vec<Theirs> }
#[derive(Serialize, utoipa::ToSchema)]
pub struct Theirs { /** At the service */ pub id: String, pub name: String, pub here: Option<Ref> }
#[derive(Serialize, utoipa::ToSchema)]
pub struct Somebody {
    /// At the service
    pub id: String, pub name: String, /** `here`, `new`, `unclear` or `left` */ pub state: &'static str, /** Who it is, or may be, in this library */ pub here: Vec<Ref>,
    pub has_picture: bool, pub birthdate: Option<String>, pub country: Option<String>, pub height_cm: Option<i64>, pub measurements: Option<String>, pub breast_type: Option<String>,
}
pub fn candidates(a: &App, c: &Connection, who: &Viewer, scene: i64) -> Result<Vec<Candidate>> {
    let Adds { leave: men, tags: grow } = adds(a);
    let rows: Vec<(i64, String, String, String, bool)> = c.prepare_cached("SELECT id,service,data,why,sure FROM matches WHERE kind='scene' AND item=?1 AND state='open' ORDER BY id")?.query_map([scene], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<_>>()?;
    rows.into_iter().map(|(id, service, data, why, sure)| {
        let s: SceneFound = serde_json::from_str(&data)?;
        // Who is only in a library this person can't see isn't here, as far as they can tell.
        let refs = |ids: &[i64]| -> Vec<Ref> { ids.iter().filter_map(|i| Some(Ref { id: *i, name: a.index.name(c, who, "performers", *i)? })).collect() };
        let performers = s.performers.iter().map(|p| {
            let (state, here) = match whom(c, &service, p, &men)? { Whom::Here(i) => { let r = refs(&[i]); (if r.is_empty() { "new" } else { "here" }, r) } Whom::New => ("new", vec![]), Whom::Unclear(l) => ("unclear", refs(&l)), Whom::Left => ("left", vec![]) };
            Ok(Somebody { id: p.id.clone(), name: p.name.clone(), state, here, has_picture: p.picture.is_some(), birthdate: p.birthdate.clone(), country: p.country.clone(), height_cm: p.height_cm, measurements: p.measurements.clone(), breast_type: p.breast_type.clone() })
        }).collect::<Result<_>>()?;
        let known = |kind: &str, list: &str, n: &crate::services::Named| -> Result<Theirs> { Ok(Theirs { id: n.id.clone(), name: n.name.clone(), here: same(c, kind, &service, n)?.and_then(|i| Some(Ref { id: i, name: a.index.name(c, who, list, i)? })) }) };
        let more = More { code: s.code.clone(), director: s.director.clone(), details: s.details.clone(), links: s.links.clone(), studio: s.studio.as_ref().map(|n| known("studio", "studio", n)).transpose()?, tags: s.tags.iter().map(|n| known("tag", "tags", n)).collect::<Result<_>>()? };
        let tags: Vec<String> = more.tags.iter().filter_map(|t| t.here.as_ref().map(|h| h.name.clone())).collect();
        Ok(Candidate { id, page: services::page(&service, &s.id), service: services::name(&service), why, sure, title: s.title, studio: s.studio.map(|t| t.name), date: s.date, duration: s.duration, has_picture: s.cover.is_some(), pictures: offered(&s.pictures), performers, other_tags: s.tags.len() - tags.len(), new_tags: if grow { more.tags.iter().filter(|t| t.here.is_none()).map(|t| t.name.clone()).collect() } else { vec![] }, tags, more })
    }).collect()
}
/// A picture of a match, or of someone in it, made small and kept for a while. The best one, or the one asked for.
pub fn picture(a: &App, id: i64, person: Option<&str>, image: Option<&str>) -> Result<Option<std::path::PathBuf>> {
    let Some((service, data, kind)): Option<(String, String, String)> = a.db.read(|c| Ok(c.prepare_cached("SELECT service,data,kind FROM matches WHERE id=?1")?.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?))? else { return Ok(None) };
    let at = if kind == "performer" { let p: services::PersonFound = serde_json::from_str(&data)?; services::chosen(&p.pictures, p.picture.as_deref(), image).map(str::to_string) } else {
        let s: SceneFound = serde_json::from_str(&data)?;
        match person { Some(p) => s.performers.into_iter().find(|x| x.id == p).and_then(|x| x.picture), None => services::chosen(&s.pictures, s.cover.as_deref(), image).map(str::to_string) }
    };
    let Some(at) = at else { return Ok(None) };
    let to = a.data.join("cache/found").join(format!("{}.webp", services::picture_id(&at)));
    if !to.exists() {
        let Some(client) = services::clients(a)?.into_iter().find(|c| c.endpoint == service) else { return Ok(None) };
        let Ok(b) = client.picture(&at) else { return Ok(None) };
        if crate::pictures::preview(&b, &to).is_err() { return Ok(None); }
    }
    Ok(Some(to))
}

/// What one service did for a new scene.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Asked {
    #[schema(example = "StashDB")] pub name: String,
    /// `used`: it filled in details. `found`: it suggests something. `nothing`: it was asked and knew nothing. `linked`: the scene was tied to it already
    pub state: &'static str,
    /** The scene there */ pub page: Option<String>,
}
pub fn asked(c: &Connection, clients: &[Client], scene: i64) -> Result<Vec<Asked>> {
    let ids: Vec<(String, String)> = c.prepare_cached("SELECT service,id FROM external_ids WHERE kind='scene' AND item=?1")?.query_map([scene], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let found: Vec<(String, String)> = c.prepare_cached("SELECT service,state FROM matches WHERE kind='scene' AND item=?1 AND state IN ('open','applied')")?.query_map([scene], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let asked: Vec<String> = serde_json::from_str(&c.prepare_cached("SELECT asked FROM new_scenes WHERE scene_id=?1")?.query_row([scene], |r| r.get::<_, String>(0)).optional()?.unwrap_or_else(|| "[]".into()))?;
    // Those with a key in their order, then any others it heard from once.
    let mut all: Vec<&str> = clients.iter().map(|c| c.endpoint.as_str()).collect();
    for e in asked.iter().chain(ids.iter().map(|x| &x.0)).chain(found.iter().map(|x| &x.0)) { if !all.contains(&e.as_str()) { all.push(e); } }
    Ok(all.into_iter().filter_map(|e| {
        let has = |st: &str| found.iter().any(|f| f.0 == e && f.1 == st);
        let id = ids.iter().find(|x| x.0 == e);
        let state = if has("applied") { "used" } else if has("open") { "found" } else if id.is_some() { "linked" } else if asked.iter().any(|x| x == e) { "nothing" } else { return None };
        Some(Asked { name: services::name(e), state, page: id.and_then(|x| services::page(e, &x.1)) })
    }).collect())
}

// Linking the library ----------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct Link { endpoint: String, who: i64, libraries: Option<Vec<i64>> }
static LINKING: LazyLock<Mutex<HashMap<String, services::Progress>>> = LazyLock::new(Default::default);
/// Scenes this person can see that a service doesn't know yet. New scenes wait on their own page.
fn unlinked(a: &App, c: &Connection, who: &Viewer, endpoint: &str) -> Result<Vec<i64>> {
    let all: Vec<i64> = c.prepare_cached(&format!("SELECT s.id FROM {ASKABLE} WHERE NOT EXISTS(SELECT 1 FROM external_ids e WHERE e.kind='scene' AND e.item=s.id AND e.service=?1)
        AND NOT EXISTS(SELECT 1 FROM new_scenes n WHERE n.scene_id=s.id AND n.state<>'done') AND EXISTS(SELECT 1 FROM fingerprints p WHERE p.file_id=f.id AND p.type IN ('oshash','phash')) ORDER BY s.id"))?
        .query_map([endpoint], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(all.into_iter().filter(|i| a.index.can_see(who, *i)).collect())
}
/// How linking to each service goes, for someone who may change it.
pub fn link_state(a: &App, who: &Viewer, all: &mut [services::Known]) -> Result<()> {
    a.db.read(|c| {
        for k in all.iter_mut().filter(|k| k.has_key) {
            k.unlinked = unlinked(a, c, who, &k.endpoint)?.len() as i64;
            k.linking = LINKING.lock().unwrap().get(&k.endpoint).copied();
            let last: Option<(i64, i64)> = c.query_row("SELECT id,at FROM runs WHERE what=?1 AND undone_at IS NULL ORDER BY id DESC LIMIT 1", [format!("Link {}", k.endpoint)], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            if let Some((run, at)) = last {
                let scenes: Vec<i64> = c.prepare_cached("SELECT DISTINCT item FROM changes WHERE run_id=?1 AND kind='scene'")?.query_map([run], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                if !scenes.is_empty() && scenes.iter().all(|s| a.index.can_see(who, *s)) { k.linked = Some(services::Linked { run, scenes: scenes.len() as i64, at }); }
            }
        }
        Ok(())
    })
}
/// Asks a service about every scene it doesn't know yet. What it is certain of is tied to it, and fills in what is empty.
pub fn link_all(a: &App, who: &Viewer, endpoint: &str) -> Result<()> {
    ensure!(services::clients(a)?.iter().any(|c| c.endpoint == endpoint), "that service has no key");
    let o = Link { endpoint: endpoint.into(), who: who.profile, libraries: who.libraries.clone() };
    a.db.write(|c| work::add(c, &work::NewJob { kind: "link", item: 0, options: serde_json::to_value(&o)?, priority: 40, delay_s: 0 }))?;
    a.work.changed();
    Ok(())
}
pub fn link(a: &Arc<App>, options: Value) -> Result<()> {
    let o: Link = serde_json::from_value(options)?;
    let Some(client) = services::clients(a)?.into_iter().find(|c| c.endpoint == o.endpoint) else { return Ok(()) };
    let who = Viewer { profile: o.who, libraries: o.libraries, edits: false, within: None };
    let all = a.db.read(|c| unlinked(a, c, &who, &o.endpoint))?;
    let of = all.len() as i64;
    let progress = |done: i64| {
        LINKING.lock().unwrap().insert(o.endpoint.clone(), services::Progress { done, of });
        if let Some(n) = a.work.now.lock().unwrap().values_mut().find(|n| n.kind == "link") { n.done = Some(done as f64 / of.max(1) as f64); }
        let _ = a.work.events.send(work::Event::Work);
    };
    progress(0);
    let done = (|| -> Result<()> {
        let mut run = None;
        let adds = adds(a);
        for (n, batch) in all.chunks(BATCH).enumerate() {
            let ours: Vec<Ours> = a.db.read(|c| batch.iter().map(|i| ours(c, *i)).collect())?;
            let prints: Vec<Vec<(String, String)>> = ours.iter().map(|o| o.oshash.iter().map(|h| ("OSHASH".into(), h.clone())).chain(o.phash.iter().map(|h| ("PHASH".into(), h.clone()))).collect()).collect();
            for ((scene, o), l) in batch.iter().zip(&ours).zip(client.by_prints(&prints)?) {
                // Only fingerprints: a name says too little about a scene that is already filled in.
                let found = judge(&client.endpoint, o, l, ByName::No);
                a.db.write(|c| knew_nothing(c, *scene, o, [&client.endpoint[..]], &found))?;
                let Some(m) = found.into_iter().find(|j| j.sure) else { continue };
                let cover = a.db.read(|c| Ok(empty(&get(c, "scene", *scene, "cover")?) || source(c, "scene", *scene, "cover")?.as_deref() == Some("file")))?;
                let pics = load(a, Some(&client), &client.endpoint, &m.scene, &Answers::new(), cover)?;
                a.db.write(|c| {
                    let r = match run { Some(r) => r, None => new_run(c, Some(who.profile), &format!("Link {}", client.endpoint))? };
                    run = Some(r);
                    apply(c, r, &client.endpoint, *scene, &m.scene, &pics, &adds, &Answers::new(), &Want::default())
                })?;
            }
            progress(((n + 1) * BATCH).min(all.len()) as i64);
            if n % 10 == 9 { a.names_changed()?; }
            if !cfg!(test) { std::thread::sleep(Duration::from_millis(250)); }
        }
        if run.is_some() { a.names_changed()?; sort_new_tags(a)?; }
        Ok(())
    })();
    LINKING.lock().unwrap().remove(&o.endpoint);
    done
}

// Finding details for many scenes at once -----------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct Find { who: i64, libraries: Option<Vec<i64>>, scenes: Vec<i64>, want: Want }
/// How finding details for many scenes goes.
#[derive(Serialize, utoipa::ToSchema, Clone, Copy, Default)]
pub struct Finding { pub done: i64, pub of: i64, /** Scenes filled in so far */ pub filled: i64, /** Scenes with only suggestions, on their own page */ pub suggested: i64 }
static FINDING: Mutex<Option<Finding>> = Mutex::new(None);
static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn finding() -> Option<Finding> { *FINDING.lock().unwrap() }
pub fn stop_finding() { STOP.store(true, std::sync::atomic::Ordering::Relaxed) }

/// Of these scenes, those that can be asked about. New scenes wait on their own page.
pub fn findable(a: &App, c: &Connection, who: &Viewer, scenes: &[i64]) -> Result<Vec<i64>> {
    let mut q = c.prepare_cached(&format!("SELECT 1 FROM {ASKABLE} WHERE s.id=?1 AND NOT EXISTS(SELECT 1 FROM new_scenes n WHERE n.scene_id=s.id AND n.state<>'done')"))?;
    let mut all = vec![];
    for s in scenes { if a.index.can_see(who, *s) && q.exists([s])? { all.push(*s); } }
    Ok(all)
}
pub fn find_many(a: &App, who: &Viewer, scenes: Vec<i64>, want: Want) -> Result<usize> {
    ensure!(!services::clients(a)?.is_empty(), "no service has a key yet: see Settings, Metadata");
    ensure!(finding().is_none(), "details are being found already: wait, or stop it");
    for f in &want.fields { ensure!(FIELDS.contains(&f.as_str()), "there is no field {f} to fill in"); }
    let all = a.db.read(|c| findable(a, c, who, &scenes))?;
    if all.is_empty() { return Ok(0); }
    let n = all.len();
    *FINDING.lock().unwrap() = Some(Finding { of: n as i64, ..Default::default() });
    let o = Find { who: who.profile, libraries: who.libraries.clone(), scenes: all, want };
    a.db.write(|c| work::add(c, &work::NewJob { kind: "find", item: 0, options: serde_json::to_value(&o)?, priority: 40, delay_s: 0 }))?;
    a.work.changed();
    Ok(n)
}
/// Asks every service about the scenes: by its id where it knows one already, by the file where it doesn't. Only
/// certain matches fill in, and only what is empty; the others wait as suggestions on the scene's page.
pub fn find(a: &Arc<App>, options: Value) -> Result<()> {
    let o: Find = serde_json::from_value(options)?;
    STOP.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut state = Finding { of: o.scenes.len() as i64, ..Default::default() };
    *FINDING.lock().unwrap() = Some(state);
    // Made at once, so that what found nothing is on its page of results too.
    let run = a.db.write(|c| new_run(c, Some(o.who), "Find details"))?;
    let done = find_these(a, &o, run, &mut state);
    *FINDING.lock().unwrap() = None;
    a.names_changed()?;
    sort_new_tags(a)?;
    let _ = a.work.events.send(work::Event::Work);
    done
}
fn find_these(a: &Arc<App>, o: &Find, run: i64, state: &mut Finding) -> Result<()> {
    let clients = services::clients(a)?;
    let adds = adds(a);
    for (n, batch) in o.scenes.chunks(BATCH).enumerate() {
        if STOP.load(std::sync::atomic::Ordering::Relaxed) { break; }
        let (ours, known): (Vec<Ours>, Vec<Vec<(String, String)>>) = a.db.read(|c| batch.iter().map(|i| Ok((ours(c, *i)?, tied(c, *i)?))).collect::<Result<Vec<_>>>())?.into_iter().unzip();
        let mut found: Vec<Vec<Judged>> = batch.iter().map(|_| vec![]).collect();
        for client in &clients {
            let id_of = |k: &Vec<(String, String)>| k.iter().find(|x| x.0 == client.endpoint).map(|x| x.1.clone());
            // Those it knows, by their id.
            let linked: Vec<(usize, String)> = known.iter().enumerate().filter_map(|(i, k)| Some((i, id_of(k)?))).collect();
            for (s, (i, _)) in client.by_ids(&linked.iter().map(|x| x.1.clone()).collect::<Vec<_>>())?.into_iter().zip(&linked) {
                if let Some(s) = s { found[*i].push(Judged { service: client.endpoint.clone(), score: 1000.0, sure: true, why: "linked to it already".into(), scene: s }); }
            }
            // The others by their file; a name says too little about a scene that may be filled in already.
            let rest: Vec<usize> = (0..batch.len()).filter(|i| id_of(&known[*i]).is_none() && (ours[*i].oshash.is_some() || ours[*i].phash.is_some())).collect();
            let prints: Vec<Vec<(String, String)>> = rest.iter().map(|i| { let o = &ours[*i]; o.oshash.iter().map(|h| ("OSHASH".into(), h.clone())).chain(o.phash.iter().map(|h| ("PHASH".into(), h.clone()))).collect() }).collect();
            if !prints.is_empty() { for (i, l) in rest.iter().zip(client.by_prints(&prints)?) { found[*i].extend(judge(&client.endpoint, &ours[*i], l, ByName::No)); } }
        }
        for ((scene, f), (file, known)) in batch.iter().zip(found).zip(ours.iter().zip(&known)) {
            a.db.write(|c| knew_nothing(c, *scene, file, clients.iter().map(|c| &c.endpoint[..]).filter(|e| !known.iter().any(|k| k.0 == *e)), &f))?;
            let sure: Vec<&Judged> = f.iter().filter(|j| j.sure).collect();
            let outcome = |c: &Connection, o: &str| -> Result<()> { c.execute("INSERT OR REPLACE INTO run_scenes VALUES(?1,?2,?3)", params![run, scene, o])?; Ok(()) };
            if sure.is_empty() {
                a.db.write(|c| { if !f.is_empty() { keep(c, *scene, &f)?; } outcome(c, if f.is_empty() { "nothing" } else { "suggested" }) })?;
                if !f.is_empty() { state.suggested += 1; }
                continue;
            }
            let client = |j: &Judged| clients.iter().find(|c| c.endpoint == j.service);
            let mut pics = vec![];
            for j in &sure {
                let cover = o.want.has("cover") && pics.is_empty() && a.db.read(|c| Ok(empty(&get(c, "scene", *scene, "cover")?) || source(c, "scene", *scene, "cover")?.as_deref() == Some("file")))?;
                pics.push(load(a, client(j), &j.service, &j.scene, &Answers::new(), cover)?);
            }
            a.db.write(|c| {
                keep(c, *scene, &f)?;
                let r = run;
                // In the order the services were put in: the first fills in most, the next what is still empty.
                for (j, p) in sure.iter().zip(&pics) {
                    apply(c, r, &j.service, *scene, &j.scene, p, &adds, &Answers::new(), &o.want)?;
                    c.execute("UPDATE matches SET state='applied' WHERE kind='scene' AND item=?1 AND service=?2 AND external_id=?3", params![scene, j.service, j.scene.id])?;
                }
                outcome(c, "filled")
            })?;
            state.filled += 1;
        }
        state.done = ((n + 1) * BATCH).min(o.scenes.len()) as i64;
        *FINDING.lock().unwrap() = Some(*state);
        if let Some(w) = a.work.now.lock().unwrap().values_mut().find(|w| w.kind == "find") { w.done = Some(state.done as f64 / state.of.max(1) as f64); }
        if n % 10 == 9 { a.names_changed()?; }
        let _ = a.work.events.send(work::Event::Work);
        if !cfg!(test) { std::thread::sleep(Duration::from_millis(250)); }
    }
    Ok(())
}
