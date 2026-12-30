//! Custom fields: names and values of someone's own on a scene or performer, such as those that came along from Stash.
//! A value keeps the type it has: a number is a number, and "5" typed as text stays text.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::lookup::{Run, new_run};
use crate::problem::{Json, Path, Problem, R};
use crate::App;
use anyhow::{Result, anyhow, bail};
use axum::{extract::State, response::{IntoResponse, Response}};
use rusqlite::{Connection, OptionalExtension, params, types::ValueRef};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(names, describe)).routes(routes!(removed, remove)).routes(routes!(read, change)) }

/// Before the name of a custom field where changes are kept, so that it is never taken for one of the item's own.
pub(crate) const MARK: &str = "custom:";
const LONGEST_NAME: usize = 64;
const LONGEST: usize = 20_000;

#[derive(Deserialize, ToSchema, Clone, Copy, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Has { Scene, Performer }
impl Has {
    fn word(self) -> &'static str { match self { Has::Scene => "scene", Has::Performer => "performer" } }
    fn seen(self, a: &App, c: &Connection, who: &Who, id: i64) -> bool {
        match self { Has::Scene => a.index.can_see(&who.viewer, id), Has::Performer => a.index.name(c, &who.viewer, "performers", id).is_some() }
    }
}

/// Those that have this field and can be seen. Administrators too can be kept out of a library, and what is in there isn't theirs to change.
fn having(a: &App, c: &Connection, who: &Who, kind: Has, table: &str, field: &str) -> Result<Vec<i64>> {
    let all: HashSet<i64> = c.prepare_cached(&format!("SELECT item FROM {table} WHERE kind=?1 AND field=?2"))?.query_map([kind.word(), field], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(match kind { Has::Scene => all.into_iter().filter(|id| a.index.can_see(&who.viewer, *id)).collect(), Has::Performer => a.index.known(c, &who.viewer, "performers", &all).into_iter().collect() })
}

pub(crate) fn value(c: &Connection, kind: &str, item: i64, field: &str) -> Result<Value> {
    Ok(c.prepare_cached("SELECT value FROM custom_fields WHERE kind=?1 AND item=?2 AND field=?3")?.query_row(params![kind, item, field], |r| Ok(json_of(r.get_ref(0)?))).optional()?.unwrap_or(Value::Null))
}
fn json_of(v: ValueRef) -> Value {
    match v { ValueRef::Null | ValueRef::Blob(_) => Value::Null, ValueRef::Integer(i) => json!(i), ValueRef::Real(x) => json!(x), ValueRef::Text(t) => json!(String::from_utf8_lossy(t)) }
}
/// The scenes or performers whose field fits. Text is compared without capitals, and a number also by how it is written;
/// what is larger or smaller is only asked of numbers. For `is_null` these are the ones that have nothing there.
pub(crate) enum Fits { These(HashSet<i64>), AllBut(HashSet<i64>) }
pub(crate) fn fits(c: &Connection, kind: &str, field: &str, op: &str, value: &Value) -> Result<Fits> {
    let number = |v: &Value| v.as_f64().ok_or_else(|| anyhow!("{field} can't be compared with {v}"));
    enum Test { Any, Has(String), Is(String), From(f64, bool, f64, bool) }
    let test = match op {
        "is_null" => Test::Any,
        "contains" => Test::Has(value.as_str().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).ok_or_else(|| anyhow!("{field} needs text"))?),
        "eq" if value.is_string() => Test::Is(value.as_str().unwrap_or_default().trim().to_lowercase()),
        "eq" => { let x = number(value)?; Test::From(x, true, x, true) }
        "gt" | "gte" => Test::From(number(value)?, op == "gte", f64::INFINITY, true),
        "lt" | "lte" => Test::From(f64::NEG_INFINITY, true, number(value)?, op == "lte"),
        "between" => { let a = value.as_array().filter(|a| a.len() == 2).ok_or_else(|| anyhow!("between needs [from, to]"))?; Test::From(number(&a[0])?, true, number(&a[1])?, true) }
        _ => bail!("{field} supports contains, eq, gt, gte, lt, lte, between and is_null, not {op:?}"),
    };
    let mut q = c.prepare_cached("SELECT item,value FROM custom_fields WHERE kind=?1 AND field=?2 AND value IS NOT NULL")?;
    let mut rows = q.query([kind, field])?;
    let mut out = HashSet::new();
    while let Some(r) = rows.next()? {
        let v = r.get_ref(1)?;
        let x = match v { ValueRef::Integer(i) => Some(i as f64), ValueRef::Real(x) => Some(x), _ => None };
        let text = || match v { ValueRef::Integer(i) => i.to_string(), ValueRef::Real(x) => x.to_string(), ValueRef::Text(t) => String::from_utf8_lossy(t).trim().to_lowercase(), _ => String::new() };
        if match &test { Test::Any => true, Test::Has(t) => text().contains(t), Test::Is(t) => text() == *t, Test::From(a, with_a, b, with_b) => x.is_some_and(|x| (x > *a || *with_a && x == *a) && (x < *b || *with_b && x == *b)) } { out.insert(r.get(0)?); }
    }
    Ok(if op == "is_null" { Fits::AllBut(out) } else { Fits::These(out) })
}
impl Fits { pub(crate) fn has(&self, id: i64) -> bool { match self { Fits::These(s) => s.contains(&id), Fits::AllBut(s) => !s.contains(&id) } } }

/// Nothing takes the field away.
pub(crate) fn put(c: &Connection, kind: &str, item: i64, field: &str, v: rusqlite::types::Value) -> Result<()> {
    if v == rusqlite::types::Value::Null { c.execute("DELETE FROM custom_fields WHERE kind=?1 AND item=?2 AND field=?3", params![kind, item, field])?; }
    else { c.execute("INSERT OR REPLACE INTO custom_fields(kind,item,field,value) VALUES(?1,?2,?3,?4)", params![kind, item, field, v])?; }
    if kind == "scene" { c.execute("UPDATE scenes SET updated_at=?2 WHERE id=?1", [item, crate::db::now()])?; }
    Ok(())
}

/// What a field holds.
#[derive(ToSchema)]
#[schema(as = CustomValue)]
#[serde(untagged)]
#[allow(dead_code)]
pub enum CustomValue { Number(f64), Text(String) }
/// What a field is compared with.
#[derive(ToSchema)]
#[serde(untagged)]
#[allow(dead_code)]
pub enum CustomWant { Number(f64), Text(String), Between(Vec<f64>) }
#[derive(Serialize, ToSchema)]
pub struct CustomField { #[schema(example = "shelf")] pub field: String, /** A number or text; nothing if it is empty */ #[schema(value_type = Option<CustomValue>)] pub value: Value, #[serde(flatten)] pub is: CustomMeaning }
/// What an administrator said about a field.
#[derive(Serialize, ToSchema, Default, Clone)]
pub struct CustomMeaning {
    /** What it is called instead of its own name */ #[serde(skip_serializing_if = "Option::is_none")] #[schema(example = "Shelf in the attic")] pub label: Option<String>, /** What it is for */ #[serde(skip_serializing_if = "Option::is_none")] pub about: Option<String>,
    /** It is only shown to those who ask for hidden ones */ #[serde(default, skip_serializing_if = "std::ops::Not::not")] pub hidden: bool,
}
fn meaning(r: &rusqlite::Row, at: usize) -> rusqlite::Result<CustomMeaning> { Ok(CustomMeaning { label: r.get(at)?, about: r.get(at + 1)?, hidden: r.get::<_, Option<bool>>(at + 2)?.unwrap_or_default() }) }
fn all(c: &Connection, kind: Has, id: i64) -> Result<Vec<CustomField>> {
    Ok(c.prepare_cached("SELECT f.field,f.value,n.label,n.about,n.hidden FROM custom_fields f LEFT JOIN custom_names n ON n.kind=f.kind AND n.field=f.field WHERE f.kind=?1 AND f.item=?2 ORDER BY coalesce(n.label,f.field) COLLATE NOCASE,f.field")?.query_map(params![kind.word(), id], |r| Ok(CustomField { field: r.get(0)?, value: json_of(r.get_ref(1)?), is: meaning(r, 2)? }))?.collect::<rusqlite::Result<_>>()?)
}
/// The custom fields of a scene or performer, by name
#[utoipa::path(get, path = "/custom/{kind}/{id}", tag = "Custom fields", params(("kind" = inline(Has), Path), ("id" = i64, Path)), responses((status = 200, body = Vec<CustomField>)))]
async fn read(State(a): S, who: Who, Path((kind, id)): Path<(Has, i64)>) -> R<Json<Vec<CustomField>>> {
    blocking(move || a.db.read(|c| { found(kind.seen(&a, c, &who, id).then_some(()))?; Ok(Json(all(c, kind, id)?)) })).await
}

#[derive(Serialize, ToSchema)]
pub struct CustomName { #[schema(example = "shelf")] pub field: String, /** How many have it, of those you can see */ pub count: u64, /** It holds nothing but numbers there, so more and less can be asked */ pub numbers: bool,
    /** What one of them has, shortened */ #[serde(skip_serializing_if = "Option::is_none")] pub example: Option<String>, #[serde(flatten)] pub is: CustomMeaning }
/// The names in use as of a revision of the library, by who sees the same.
pub(crate) type Names = std::sync::Mutex<(u64, HashMap<(Option<Vec<i64>>, Has), Arc<Vec<CustomName>>>)>;
/// The names in use on scenes or performers you can see, most used first
#[utoipa::path(get, path = "/custom/{kind}", tag = "Custom fields", params(("kind" = inline(Has), Path)), responses((status = 200, body = Vec<CustomName>)))]
async fn names(State(a): S, who: Who, Path(kind): Path<Has>) -> R<Response> {
    // Every value is looked at, and there can be several for each scene. So the answer is kept until the library changes.
    let (now, key) = (a.revision.load(Relaxed), (who.viewer.libraries.clone(), kind));
    let kept = { let l = a.custom_names.lock().unwrap(); if l.0 == now { l.1.get(&key).cloned() } else { None } };
    if let Some(n) = kept { return Ok(axum::Json(&*n).into_response()); }
    let all = blocking(move || {
        let all = Arc::new(a.db.read(|c| in_use(&a, c, &who, kind))?);
        let mut l = a.custom_names.lock().unwrap();
        if l.0 < now { *l = (now, HashMap::new()); }
        if l.0 == now { l.1.insert(key, all.clone()); }
        Ok(all)
    }).await?;
    Ok(axum::Json(&*all).into_response())
}
fn in_use(a: &App, c: &Connection, who: &Who, kind: Has) -> Result<Vec<CustomName>> {
    let mut n: BTreeMap<String, (u64, bool, i64)> = BTreeMap::new();
    let mut q = c.prepare_cached("SELECT item,field,typeof(value)<>'text' FROM custom_fields WHERE kind=?1 ORDER BY item")?;
    let mut rows = q.query([kind.word()])?;
    // One after another of the same item, so each is looked up once.
    let mut last = (0, false);
    while let Some(r) = rows.next()? {
        let item: i64 = r.get(0)?;
        if last.0 != item { last = (item, kind.seen(a, c, who, item)); }
        if !last.1 { continue }
        let (field, number) = (r.get_ref(1)?.as_str().map_err(rusqlite::Error::from)?, r.get::<_, bool>(2)?);
        match n.get_mut(field) { Some(e) => { e.0 += 1; e.1 &= number; } None => { n.insert(field.into(), (1, number, item)); } }
    }
    let mut out = n.into_iter().map(|(field, (count, numbers, item))| {
        let example = match value(c, kind.word(), item, &field)? { Value::String(t) => Some(t), Value::Null => None, v => Some(v.to_string()) }.map(|t| { let t = t.split_whitespace().collect::<Vec<_>>().join(" "); if t.chars().count() > 60 { t.chars().take(60).collect::<String>() + "…" } else { t } });
        let is = c.prepare_cached("SELECT label,about,hidden FROM custom_names WHERE kind=?1 AND field=?2")?.query_row([kind.word(), &field], |r| meaning(r, 0)).optional()?.unwrap_or_default();
        Ok(CustomName { field, count, numbers, example, is })
    }).collect::<Result<Vec<_>>>()?;
    out.sort_by_key(|x| std::cmp::Reverse(x.count));
    Ok(out)
}

const LONGEST_ABOUT: usize = 500;
/// Left out stays, `null` or nothing written takes it away.
fn left<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> { Option::<String>::deserialize(d).map(Some) }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"field": "shelf", "label": "Shelf in the attic", "about": "Counted from the left"}))]
struct CustomDescribe {
    field: String, /** What to call it. `null` goes back to its own name */ #[serde(default, deserialize_with = "left")] #[schema(value_type = Option<String>)] label: Option<Option<String>>,
    /** What it is for */ #[serde(default, deserialize_with = "left")] #[schema(value_type = Option<String>)] about: Option<Option<String>>, #[serde(default)] hidden: Option<bool>,
}
/// Says what a field is called and means, or hides it, for everyone. Its own name stays, so filters go on working
#[utoipa::path(patch, path = "/custom/{kind}", tag = "Custom fields", params(("kind" = inline(Has), Path)), request_body = CustomDescribe, responses((status = 200, body = CustomMeaning)))]
async fn describe(State(a): S, who: Who, Path(kind): Path<Has>, Json(b): Json<CustomDescribe>) -> R<Json<CustomMeaning>> {
    who.must_administer()?;
    let tidy = |what: &'static str, t: Option<Option<String>>, most: usize| -> Result<Option<Option<String>>, Problem> {
        let t = t.map(|t| t.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()));
        if let Some(Some(t)) = &t && (t.chars().count() > most || t.chars().any(|c| c.is_control() && c != '\n')) { return Err(Problem::field(what, format!("At most {most} characters"))); }
        Ok(t)
    };
    let (label, about) = (tidy("label", b.label, LONGEST_NAME)?, tidy("about", b.about, LONGEST_ABOUT)?);
    blocking(move || {
        found(a.db.read(|c| Ok(!having(&a, c, &who, kind, "custom_fields", &b.field)?.is_empty()))?.then_some(()))?;
        let is = a.db.write(|c| {
            c.execute("INSERT OR IGNORE INTO custom_names(kind,field) VALUES(?1,?2)", [kind.word(), &b.field])?;
            if let Some(t) = label { c.execute("UPDATE custom_names SET label=?3 WHERE kind=?1 AND field=?2", params![kind.word(), b.field, t.filter(|t| *t != b.field)])?; }
            if let Some(t) = about { c.execute("UPDATE custom_names SET about=?3 WHERE kind=?1 AND field=?2", params![kind.word(), b.field, t])?; }
            if let Some(h) = b.hidden { c.execute("UPDATE custom_names SET hidden=?3 WHERE kind=?1 AND field=?2", params![kind.word(), b.field, h])?; }
            Ok(c.query_row("SELECT label,about,hidden FROM custom_names WHERE kind=?1 AND field=?2", [kind.word(), &b.field], |r| meaning(r, 0))?)
        })?;
        a.library_changed(&[])?;
        Ok(Json(is))
    }).await
}

#[derive(Serialize, ToSchema)]
struct CustomRemoved { field: String, /** How many had it */ count: i64, /** When it was removed */ at: Option<i64>, #[serde(skip_serializing_if = "Option::is_none")] label: Option<String> }
/// The fields removed everywhere whose values are still kept, newest first
#[utoipa::path(get, path = "/custom/{kind}/removed", tag = "Custom fields", params(("kind" = inline(Has), Path)), responses((status = 200, body = Vec<CustomRemoved>)))]
async fn removed(State(a): S, who: Who, Path(kind): Path<Has>) -> R<Json<Vec<CustomRemoved>>> {
    who.must_administer()?;
    blocking(move || a.db.read(|c| Ok(Json(kept(&a, c, &who, kind)?)))).await
}
fn kept(a: &App, c: &Connection, who: &Who, kind: Has) -> Result<Vec<CustomRemoved>> {
    let all: Vec<(String, Option<i64>, Option<String>)> = c.prepare_cached("SELECT r.field,n.removed_at,n.label FROM (SELECT DISTINCT field FROM custom_removed WHERE kind=?1) r LEFT JOIN custom_names n ON n.kind=?1 AND n.field=r.field ORDER BY n.removed_at DESC,r.field COLLATE NOCASE")?
        .query_map([kind.word()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut out = vec![];
    for (field, at, label) in all { let count = having(a, c, who, kind, "custom_removed", &field)?.len() as i64; if count > 0 { out.push(CustomRemoved { field, count, at, label }); } }
    Ok(out)
}

#[derive(Deserialize, ToSchema, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum CustomFate { /** Takes them off everything. The values are kept aside */ Remove, /** Puts them back, except where there is a newer value */ Restore, /** Deletes the values kept aside. This can't be undone */ Forget }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"fields": ["shelf"], "do": "remove"}))]
struct CustomRemove { fields: Vec<String>, r#do: CustomFate }
/// Removes fields from everything that has them, puts them back, or deletes for good what was removed. Nothing changes in
/// Stash, and a copy or sync from there doesn't bring a removed field back
#[utoipa::path(post, path = "/custom/{kind}/removed", tag = "Custom fields", params(("kind" = inline(Has), Path)), request_body = CustomRemove, responses((status = 200, body = Vec<CustomRemoved>)))]
async fn remove(State(a): S, who: Who, Path(kind): Path<Has>, Json(b): Json<CustomRemove>) -> R<Json<Vec<CustomRemoved>>> {
    who.must_administer()?;
    if b.fields.is_empty() || b.fields.len() > 200 { return Err(Problem::field("fields", "Between 1 and 200 at once")); }
    blocking(move || {
        let k = kind.word();
        let all = a.db.write(|c| {
            for f in &b.fields {
                let from = if b.r#do == CustomFate::Remove { "custom_fields" } else { "custom_removed" };
                let items = having(&a, c, &who, kind, from, f)?;
                if items.is_empty() { continue }
                // What was kept from a removal before gives way to what is there now, and putting back never replaces anything.
                let mut copy = match b.r#do {
                    CustomFate::Remove => Some(c.prepare_cached("INSERT OR REPLACE INTO custom_removed(kind,item,field,value) SELECT kind,item,field,value FROM custom_fields WHERE kind=?1 AND item=?2 AND field=?3")?),
                    CustomFate::Restore => Some(c.prepare_cached("INSERT OR IGNORE INTO custom_fields(kind,item,field,value) SELECT kind,item,field,value FROM custom_removed WHERE kind=?1 AND item=?2 AND field=?3")?),
                    CustomFate::Forget => None,
                };
                let mut drop = c.prepare_cached(&format!("DELETE FROM {from} WHERE kind=?1 AND item=?2 AND field=?3"))?;
                for id in items { if let Some(q) = &mut copy { q.execute(params![k, id, f])?; } drop.execute(params![k, id, f])?; }
                match b.r#do {
                    // Where it is still in use, in a library someone else sees, a sync goes on bringing it.
                    CustomFate::Remove => { c.execute("INSERT INTO custom_names(kind,field,removed_at) SELECT ?1,?2,?3 WHERE NOT EXISTS(SELECT 1 FROM custom_fields WHERE kind=?1 AND field=?2) ON CONFLICT DO UPDATE SET removed_at=excluded.removed_at", params![k, f, crate::db::now()])?; }
                    CustomFate::Restore => { c.execute("UPDATE custom_names SET removed_at=NULL WHERE kind=?1 AND field=?2", [k, f])?; }
                    CustomFate::Forget => {}
                }
            }
            kept(&a, c, &who, kind)
        })?;
        if b.r#do != CustomFate::Forget { a.library_changed(&[])?; }
        Ok(Json(all))
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"fields": {"shelf": 4, "lent to": "Edda", "old": null}}))]
struct CustomEdit { /** By name: a number or text, and `null` takes the field away. What is left out stays */ #[schema(value_type = BTreeMap<String, CustomValue>)] fields: BTreeMap<String, Value> }
#[derive(Serialize, ToSchema)]
struct CustomChanged { /** For `/runs/{id}/undo`. Nothing if nothing changed */ run: Option<i64>, fields: Vec<CustomField> }
fn checked(field: &str, v: Value) -> Result<(String, Value), Problem> {
    let name = field.trim();
    if name.is_empty() || name.chars().count() > LONGEST_NAME || name.chars().any(char::is_control) { return Err(Problem::field("fields", format!("A name has 1 to {LONGEST_NAME} characters"))); }
    let v = match v {
        Value::String(t) if t.trim().is_empty() => Value::Null,
        Value::String(t) if t.chars().count() > LONGEST => return Err(Problem::field("fields", format!("{name}: at most {LONGEST} characters"))),
        // Larger than the database keeps exactly: sent as text it stays as it is.
        Value::Number(x) if x.as_i64().is_none() && !x.is_f64() => return Err(Problem::field("fields", format!("{name}: too large for a number"))),
        Value::Null | Value::String(_) | Value::Number(_) => v,
        _ => return Err(Problem::field("fields", format!("{name}: a number or text"))),
    };
    Ok((name.into(), v))
}
/// Sets custom fields of a scene or performer. All of it can be undone at once. It stays here: nothing is sent to Stash
#[utoipa::path(patch, path = "/custom/{kind}/{id}", tag = "Custom fields", params(("kind" = inline(Has), Path), ("id" = i64, Path)), request_body = CustomEdit, responses((status = 200, body = CustomChanged)))]
async fn change(State(a): S, who: Who, Path((kind, id)): Path<(Has, i64)>, Json(b): Json<CustomEdit>) -> R<Json<CustomChanged>> {
    who.must_edit()?;
    if b.fields.len() > 200 { return Err(Problem::field("fields", "At most 200 at once")); }
    let set = b.fields.into_iter().map(|(f, v)| checked(&f, v)).collect::<Result<Vec<_>, _>>()?;
    blocking(move || {
        found(a.db.read(|c| Ok(kind.seen(&a, c, &who, id)))?.then_some(()))?;
        let run = a.db.write(|c| {
            let run = new_run(c, Some(who.id), "Custom fields")?;
            let you = format!("person {}", who.id);
            let r = Run { c, id: run, from: &you };
            for (f, v) in set {
                // Someone wants it again, so it isn't a removed one any more.
                if !v.is_null() { c.prepare_cached("UPDATE custom_names SET removed_at=NULL WHERE kind=?1 AND field=?2 AND removed_at IS NOT NULL")?.execute([kind.word(), &f])?; }
                r.set(kind.word(), id, &format!("{MARK}{f}"), v)?;
            }
            if !c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1")?.exists([run])? { c.execute("DELETE FROM runs WHERE id=?1", [run])?; return Ok(None); }
            if kind == Has::Performer { c.execute("INSERT OR IGNORE INTO run_people VALUES(?1,?2,'filled')", [run, id])?; }
            Ok(Some(run))
        })?;
        if run.is_some() { a.library_changed(if kind == Has::Scene { std::slice::from_ref(&id) } else { &[] })?; }
        Ok(Json(CustomChanged { run, fields: a.db.read(|c| all(c, kind, id))? }))
    }).await
}
