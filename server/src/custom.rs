//! Custom fields: names and values of someone's own on a scene or performer, such as those that came along from Stash.
//! A value keeps the type it has: a number is a number, and "5" typed as text stays text.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::lookup::{Run, new_run};
use crate::problem::{Json, Path, Problem, R};
use crate::App;
use anyhow::{Result, anyhow, bail};
use axum::extract::State;
use rusqlite::{Connection, OptionalExtension, params, types::ValueRef};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(names)).routes(routes!(read, change)) }

/// Before the name of a custom field where changes are kept, so that it is never taken for one of the item's own.
pub(crate) const MARK: &str = "custom:";
const LONGEST_NAME: usize = 64;
const LONGEST: usize = 20_000;

#[derive(Deserialize, ToSchema, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Has { Scene, Performer }
impl Has {
    fn word(self) -> &'static str { match self { Has::Scene => "scene", Has::Performer => "performer" } }
    fn seen(self, a: &App, c: &Connection, who: &Who, id: i64) -> bool {
        match self { Has::Scene => a.index.can_see(&who.viewer, id), Has::Performer => a.index.name(c, &who.viewer, "performers", id).is_some() }
    }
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
pub struct CustomField { #[schema(example = "shelf")] pub field: String, /** A number or text; nothing if it is empty */ #[schema(value_type = Option<CustomValue>)] pub value: Value }
fn all(c: &Connection, kind: Has, id: i64) -> Result<Vec<CustomField>> {
    Ok(c.prepare_cached("SELECT field,value FROM custom_fields WHERE kind=?1 AND item=?2 ORDER BY field COLLATE NOCASE,field")?.query_map(params![kind.word(), id], |r| Ok(CustomField { field: r.get(0)?, value: json_of(r.get_ref(1)?) }))?.collect::<rusqlite::Result<_>>()?)
}
/// The custom fields of a scene or performer, by name
#[utoipa::path(get, path = "/custom/{kind}/{id}", tag = "Custom fields", params(("kind" = inline(Has), Path), ("id" = i64, Path)), responses((status = 200, body = Vec<CustomField>)))]
async fn read(State(a): S, who: Who, Path((kind, id)): Path<(Has, i64)>) -> R<Json<Vec<CustomField>>> {
    blocking(move || a.db.read(|c| { found(kind.seen(&a, c, &who, id).then_some(()))?; Ok(Json(all(c, kind, id)?)) })).await
}

#[derive(Serialize, ToSchema)]
pub struct CustomName { #[schema(example = "shelf")] pub field: String, /** How many have it, of those you can see */ pub count: u64, /** It holds nothing but numbers there, so more and less can be asked */ pub numbers: bool }
/// The names in use on scenes or performers you can see, most used first
#[utoipa::path(get, path = "/custom/{kind}", tag = "Custom fields", params(("kind" = inline(Has), Path)), responses((status = 200, body = Vec<CustomName>)))]
async fn names(State(a): S, who: Who, Path(kind): Path<Has>) -> R<Json<Vec<CustomName>>> {
    blocking(move || a.db.read(|c| {
        let mut n: BTreeMap<String, (u64, bool)> = BTreeMap::new();
        let mut q = c.prepare_cached("SELECT item,field,typeof(value)<>'text' FROM custom_fields WHERE kind=?1 ORDER BY item")?;
        let mut rows = q.query([kind.word()])?;
        // One after another of the same item, so each is looked up once.
        let mut last = (0, false);
        while let Some(r) = rows.next()? {
            let item: i64 = r.get(0)?;
            if last.0 != item { last = (item, kind.seen(&a, c, &who, item)); }
            if last.1 { let e = n.entry(r.get(1)?).or_insert((0, true)); e.0 += 1; e.1 &= r.get::<_, bool>(2)?; }
        }
        let mut out: Vec<CustomName> = n.into_iter().map(|(field, (count, numbers))| CustomName { field, count, numbers }).collect();
        out.sort_by_key(|x| std::cmp::Reverse(x.count));
        Ok(Json(out))
    })).await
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
            for (f, v) in set { r.set(kind.word(), id, &format!("{MARK}{f}"), v)?; }
            if !c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1")?.exists([run])? { c.execute("DELETE FROM runs WHERE id=?1", [run])?; return Ok(None); }
            if kind == Has::Performer { c.execute("INSERT OR IGNORE INTO run_people VALUES(?1,?2,'filled')", [run, id])?; }
            Ok(Some(run))
        })?;
        if run.is_some() { a.library_changed(if kind == Has::Scene { std::slice::from_ref(&id) } else { &[] })?; }
        Ok(Json(CustomChanged { run, fields: a.db.read(|c| all(c, kind, id))? }))
    }).await
}
