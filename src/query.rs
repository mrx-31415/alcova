//! Scene queries. A filter is a JSON tree of all/any/not groups and field conditions; it compiles to
//! one SQL statement that returns only ids. The id list is cached, so scrolling anywhere in the
//! result is a slice plus a lookup of the visible rows, and the total comes for free.
use crate::db::Db;
use crate::index::Index;
use anyhow::Result;
#[cfg(test)]
use anyhow::{anyhow, bail, ensure};
use rand::{SeedableRng, seq::SliceRandom};
use rusqlite::Connection;
#[cfg(test)]
use rusqlite::types::Value as Sql;
use serde::{Deserialize, Serialize};
#[cfg(test)]
use serde_json::Map;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Query {
    pub filter: Option<Value>,
    pub q: String,
    pub sort: String,
    pub desc: bool,
    pub seed: u64,
    #[serde(skip_serializing)]
    pub offset: usize,
    #[serde(skip_serializing)]
    pub limit: Option<usize>,
}

#[derive(Default)]
pub struct Cache(Mutex<Vec<(String, Arc<Vec<i64>>)>>);

#[cfg(test)]
struct Build { args: Vec<Sql> }
#[cfg(test)]
impl Build {
    fn arg(&mut self, v: impl Into<Sql>) -> String { self.args.push(v.into()); format!("?{}", self.args.len()) }

    fn node(&mut self, v: &Value, depth: usize) -> Result<String> {
        ensure!(depth < 20, "the filter is nested too deeply");
        let o = v.as_object().ok_or_else(|| anyhow!("a filter must be an object, got {v}"))?;
        for (key, sep, empty) in [("all", " AND ", "1"), ("any", " OR ", "0")] {
            if let Some(list) = o.get(key) {
                ensure!(o.len() == 1, "\"{key}\" can't be combined with other keys");
                let list = list.as_array().ok_or_else(|| anyhow!("\"{key}\" must be a list"))?;
                let parts = list.iter().map(|x| self.node(x, depth + 1)).collect::<Result<Vec<_>>>()?;
                return Ok(if parts.is_empty() { empty.into() } else { format!("({})", parts.join(sep)) });
            }
        }
        if let Some(x) = o.get("not") {
            ensure!(o.len() == 1, "\"not\" can't be combined with other keys");
            return Ok(format!("NOT coalesce({},0)", self.node(x, depth + 1)?));
        }
        self.leaf(o)
    }

    fn leaf(&mut self, o: &Map<String, Value>) -> Result<String> {
        let field = o.get("field").and_then(Value::as_str).ok_or_else(|| anyhow!("a condition needs a \"field\""))?;
        let op = o.get("op").and_then(Value::as_str).unwrap_or("eq");
        let value = o.get("value").unwrap_or(&Value::Null);
        let children = o.get("children").and_then(Value::as_bool).unwrap_or(false);
        match field {
            "tags" | "performers" | "studio" => {
                let ids: Vec<i64> = match value { Value::Array(a) => a.iter().filter_map(Value::as_i64).collect(), v => v.as_i64().into_iter().collect() };
                if op == "is_null" {
                    return Ok(match field { "studio" => "s.studio_id IS NULL".into(), "tags" => "NOT EXISTS(SELECT 1 FROM scene_tags WHERE scene_id=s.id)".into(), _ => "NOT EXISTS(SELECT 1 FROM scene_performers WHERE scene_id=s.id)".into() });
                }
                ensure!(!ids.is_empty(), "{field} needs at least one id");
                let groups: Vec<Vec<i64>> = match op { "any" | "eq" => vec![ids], "all" => ids.into_iter().map(|i| vec![i]).collect(), _ => bail!("{field} supports any, all and is_null, not {op:?}") };
                let parts: Vec<String> = groups.into_iter().map(|g| {
                    let mut set = format!("SELECT value FROM json_each({})", self.arg(serde_json::to_string(&g).unwrap()));
                    // UNION (not UNION ALL) also ends the recursion if the hierarchy has a loop.
                    if children && field == "tags" { set = format!("WITH RECURSIVE t(i) AS ({set} UNION SELECT child_id FROM tag_parents JOIN t ON parent_id=i) SELECT i FROM t"); }
                    if children && field == "studio" { set = format!("WITH RECURSIVE t(i) AS ({set} UNION SELECT id FROM studios JOIN t ON parent_id=i) SELECT i FROM t"); }
                    match field {
                        "tags" => format!("s.id IN (SELECT scene_id FROM scene_tags WHERE tag_id IN ({set}))"),
                        "performers" => format!("s.id IN (SELECT scene_id FROM scene_performers WHERE performer_id IN ({set}))"),
                        _ => format!("s.studio_id IN ({set})"),
                    }
                }).collect();
                Ok(format!("({})", parts.join(" AND ")))
            }
            "title" | "path" => {
                let text = value.as_str().ok_or_else(|| anyhow!("{field} needs text"))?;
                ensure!(op == "contains", "{field} supports contains, not {op:?}");
                Ok(format!("instr(lower(coalesce(s.{field},'')),lower({}))>0", self.arg(text.to_string())))
            }
            "id" => Ok(format!("s.id IN (SELECT value FROM json_each({}))", self.arg(value.to_string()))),
            "missing" => Ok(format!("EXISTS(SELECT 1 FROM files WHERE id=s.file_id AND missing_since IS NOT NULL)={}", value.as_bool().unwrap_or(true) as i32)),
            "rating" | "date" | "created_at" | "duration" | "height" | "size" | "play_count" | "last_played" | "o_count" | "marker_count" | "organized" => {
                if op == "is_null" { return Ok(format!("s.{field} IS NULL")); }
                let one = |b: &mut Self, v: &Value| -> Result<String> {
                    Ok(match v {
                        Value::Bool(x) => b.arg(*x as i64),
                        Value::Number(n) if n.is_i64() => b.arg(n.as_i64().unwrap()),
                        Value::Number(n) => b.arg(n.as_f64().unwrap()),
                        Value::String(x) => b.arg(x.clone()),
                        _ => bail!("{field} can't be compared with {v}"),
                    })
                };
                if op == "between" {
                    let a = value.as_array().filter(|a| a.len() == 2).ok_or_else(|| anyhow!("between needs [from, to]"))?;
                    let (x, y) = (one(self, &a[0])?, one(self, &a[1])?);
                    return Ok(format!("s.{field} BETWEEN {x} AND {y}"));
                }
                let sql = match op { "eq" => "=", "gt" => ">", "gte" => ">=", "lt" => "<", "lte" => "<=", _ => bail!("unknown op {op:?}") };
                Ok(format!("s.{field} {sql} {}", one(self, value)?))
            }
            _ => bail!("unknown field {field:?}"),
        }
    }
}

/// Every word must match the start of some word in the title, performers, studio, path or details.
pub fn fts(q: &str) -> String {
    q.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| format!("\"{w}\"*")).collect::<Vec<_>>().join(" ")
}

/// Answers from the index.
pub fn ids(index: &Index, c: &Connection, q: &Query) -> Result<Vec<i64>> {
    let (sort, desc) = match q.sort.as_str() { "" => ("created_at", true), "random" => ("id", false), s => (s, q.desc) };
    let mut ids = index.query(c, q.filter.as_ref(), &fts(&q.q), sort, desc)?;
    if q.sort == "random" { ids.shuffle(&mut rand::rngs::StdRng::seed_from_u64(q.seed)); }
    Ok(ids)
}

/// The same answer straight from SQLite. It defines what a filter means; tests hold the index to it.
#[cfg(test)]
pub fn ids_by_sql(c: &Connection, q: &Query) -> Result<Vec<i64>> {
    let mut b = Build { args: vec![] };
    let mut cond = match &q.filter { Some(f) if !f.is_null() => b.node(f, 0)?, _ => "1".into() };
    let words = fts(&q.q);
    if !words.is_empty() { cond = format!("{cond} AND s.id IN (SELECT rowid FROM scenes_fts WHERE scenes_fts MATCH {})", b.arg(words)); }
    let dir = if q.desc { "DESC" } else { "ASC" };
    let order = match q.sort.as_str() {
        "" => "s.created_at DESC, s.id DESC".into(),
        "random" => "s.id".into(),
        "title" => format!("lower(coalesce(s.title,s.path)) {dir}, s.id {dir}"),
        f @ ("created_at" | "date" | "duration" | "size" | "height" | "rating" | "play_count" | "last_played" | "o_count" | "marker_count" | "path") => format!("s.{f} {dir} NULLS LAST, s.id {dir}"),
        s => bail!("unknown sort {s:?}"),
    };
    let mut ids: Vec<i64> = c.prepare_cached(&format!("SELECT s.id FROM scenes s WHERE {cond} ORDER BY {order}"))?
        .query_map(rusqlite::params_from_iter(b.args), |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    if q.sort == "random" { ids.shuffle(&mut rand::rngs::StdRng::seed_from_u64(q.seed)); }
    Ok(ids)
}

pub fn run(db: &Db, index: &Index, cache: &Cache, q: &Query) -> Result<Value> {
    let t = Instant::now();
    let key = format!("{}|{}", db.version(), serde_json::to_string(q)?);
    let hit = { let mut c = cache.0.lock().unwrap(); c.iter().position(|e| e.0 == key).map(|i| { let e = c.remove(i); let v = e.1.clone(); c.push(e); v }) };
    let cached = hit.is_some();
    let list = match hit {
        Some(l) => l,
        None => {
            let l = Arc::new(db.read(|c| ids(index, c, q))?);
            let mut c = cache.0.lock().unwrap();
            if c.len() >= 32 { c.remove(0); }
            c.push((key, l.clone()));
            l
        }
    };
    let page: Vec<i64> = list.iter().skip(q.offset).take(q.limit.unwrap_or(60).min(500)).copied().collect();
    let items = db.read(|c| cards(c, &page))?;
    Ok(json!({"total": list.len(), "offset": q.offset, "cached": cached, "took_ms": t.elapsed().as_secs_f64() * 1000.0, "items": items}))
}

fn cards(c: &Connection, ids: &[i64]) -> Result<Vec<Value>> {
    let arg = serde_json::to_string(ids)?;
    let mut people: HashMap<i64, Vec<Value>> = HashMap::new();
    let mut q = c.prepare_cached("SELECT sp.scene_id,p.id,p.name FROM scene_performers sp JOIN performers p ON p.id=sp.performer_id
        WHERE sp.scene_id IN (SELECT value FROM json_each(?1)) ORDER BY p.gender='MALE', p.name")?;
    let mut rows = q.query([&arg])?;
    while let Some(r) = rows.next()? { people.entry(r.get(0)?).or_default().push(json!({"id": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)?})); }
    let mut by_id: HashMap<i64, Value> = c.prepare_cached(
        "SELECT s.id,s.title,s.date,s.rating,s.duration,s.height,s.play_count,s.marker_count,s.cover,s.studio_id,t.name,s.path,f.oshash,f.missing_since IS NOT NULL
         FROM scenes s LEFT JOIN studios t ON t.id=s.studio_id LEFT JOIN files f ON f.id=s.file_id WHERE s.id IN (SELECT value FROM json_each(?1))")?
        .query_map([&arg], |r| {
            let id: i64 = r.get(0)?;
            let path: Option<String> = r.get(11)?;
            let title = r.get::<_, Option<String>>(1)?.or_else(|| path.as_deref().and_then(|p| Some(p.rsplit('/').next()?.rsplit_once('.')?.0.to_string())));
            let cover: Option<String> = r.get(8)?;
            Ok((id, json!({"id": id, "title": title, "date": r.get::<_, Option<String>>(2)?, "rating": r.get::<_, Option<i64>>(3)?,
                "duration": r.get::<_, Option<f64>>(4)?, "height": r.get::<_, Option<i64>>(5)?, "play_count": r.get::<_, i64>(6)?, "marker_count": r.get::<_, i64>(7)?,
                "thumb": format!("/api/v1/scenes/{id}/thumb?v={}{}", cover.as_deref().map(|c| &c[..c.len().min(8)]).unwrap_or("0"), crate::plugins::cover_tag()),
                "has_preview": r.get::<_, Option<String>>(12)?.is_some(),
                "studio": r.get::<_, Option<String>>(10)?.map(|n| json!({"id": r.get::<_, i64>(9).unwrap_or(0), "name": n})),
                "missing": r.get::<_, bool>(13)?})))
        })?.collect::<rusqlite::Result<_>>()?;
    Ok(ids.iter().filter_map(|id| { let mut v = by_id.remove(id)?; v["performers"] = people.remove(id).unwrap_or_default().into(); Some(v) }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn db() -> (tempfile::TempDir, Db) {
        let t = tempfile::tempdir().unwrap();
        let db = Db::open(&t.path().join("q.db")).unwrap();
        db.write(|c| { c.execute_batch(
            "INSERT INTO tags(id,name) VALUES(1,'parent'),(2,'child'),(3,'other'); INSERT INTO tag_parents VALUES(1,2),(2,1);
             INSERT INTO scenes(id,title,rating,created_at,duration) VALUES(1,'Röd stuga',80,1,60),(2,'Blue',NULL,2,600),(3,'Green',20,3,6000);
             INSERT INTO scene_tags VALUES(1,1),(2,2),(2,3),(3,3);")?;
            for i in 1..=3 { crate::db::refresh_scene(c, i)?; }
            c.execute_batch("UPDATE scenes SET duration=id*100")?;
            Ok(()) }).unwrap();
        (t, db)
    }
    fn find(db: &Db, f: Value) -> Vec<i64> { let mut v = db.read(|c| ids_by_sql(c, &Query { filter: Some(f), ..Default::default() })).unwrap(); v.sort(); v }

    #[test]
    fn filters() {
        let (_t, db) = db();
        assert_eq!(find(&db, json!({"field":"tags","op":"any","value":[1]})), [1]);
        assert_eq!(find(&db, json!({"field":"tags","op":"any","value":[1],"children":true})), [1, 2]);
        assert_eq!(find(&db, json!({"field":"tags","op":"all","value":[2,3]})), [2]);
        assert_eq!(find(&db, json!({"all":[]})), [1, 2, 3]);
        // "not rated 50+" includes unrated scenes.
        assert_eq!(find(&db, json!({"not":{"field":"rating","op":"gte","value":50}})), [2, 3]);
        assert_eq!(find(&db, json!({"any":[{"field":"rating","op":"is_null"},{"field":"duration","op":"between","value":[250,350]}]})), [2, 3]);
        let bad = |f: Value| db.read(|c| ids_by_sql(c, &Query { filter: Some(f), ..Default::default() })).is_err();
        assert!(bad(json!({"field":"rating; DROP TABLE scenes","value":1})) && bad(json!({"field":"tags","op":"any","value":[]})));
    }

    #[test]
    fn search_ignores_accents_and_punctuation() {
        let (_t, db) = db();
        let s = |q: &str| db.read(|c| ids_by_sql(c, &Query { q: q.into(), ..Default::default() })).unwrap();
        assert_eq!(s("rod stu"), [1]);
        assert_eq!(s("\"blue\" -"), [2]);
        assert!(s("stuga blue").is_empty());
    }

    #[test]
    fn random_order_is_stable_per_seed_and_pages_add_up() {
        let (_t, db) = db();
        let (cache, index) = (Cache::default(), Index::default());
        index.load(&db).unwrap();
        let mut seen = vec![];
        for offset in 0..3 {
            let r = run(&db, &index, &cache, &Query { sort: "random".into(), seed: 7, offset, limit: Some(1), ..Default::default() }).unwrap();
            assert_eq!(r["cached"], offset > 0);
            seen.push(r["items"][0]["id"].as_i64().unwrap());
        }
        seen.sort();
        assert_eq!(seen, [1, 2, 3]);
    }
}
