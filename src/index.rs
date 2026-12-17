//! An in-memory copy of everything the grid filters and sorts on. SQLite stays the truth: after a
//! change commits, the scenes involved are read again from there. Each scene has a slot (its
//! position), and each tag and performer a compressed set of slots, so a filter is a few set
//! operations instead of a join over millions of rows.
use crate::db::Db;
use anyhow::{Result, anyhow, bail, ensure};
use rayon::prelude::*;
use roaring::RoaringBitmap;
use rusqlite::{Connection, Row};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard};

/// One bit per slot.
#[derive(Clone, PartialEq, Debug)]
pub struct Bits {
    words: Vec<u64>,
    len: usize,
}
impl Bits {
    fn new(len: usize, full: bool) -> Self {
        let mut b = Self { words: vec![if full { !0 } else { 0 }; len.div_ceil(64)], len };
        b.trim();
        b
    }
    fn trim(&mut self) {
        if self.len % 64 > 0 {
            *self.words.last_mut().unwrap() &= (1 << (self.len % 64)) - 1;
        }
    }
    fn set(&mut self, i: u32) {
        self.words[i as usize / 64] |= 1 << (i % 64);
    }
    fn has(&self, i: u32) -> bool {
        self.words[i as usize / 64] >> (i % 64) & 1 == 1
    }
    fn zip(mut self, o: &Self, f: impl Fn(u64, u64) -> u64) -> Self {
        for (a, b) in self.words.iter_mut().zip(&o.words) {
            *a = f(*a, *b);
        }
        self
    }
    fn not(mut self) -> Self {
        for w in &mut self.words {
            *w = !*w;
        }
        self.trim();
        self
    }
    fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }
    fn filter(len: usize, f: impl Fn(usize) -> bool + Sync) -> Self {
        let word = |w: usize| (w * 64..(w * 64 + 64).min(len)).fold(0, |a, i| a | (f(i) as u64) << (i % 64));
        Self { words: (0..len.div_ceil(64)).into_par_iter().with_min_len(64).map(word).collect(), len }
    }
    fn slots(&self) -> impl Iterator<Item = u32> + '_ {
        self.words.iter().enumerate().flat_map(|(i, w)| {
            let mut w = *w;
            std::iter::from_fn(move || {
                (w != 0).then(|| {
                    let b = w.trailing_zeros();
                    w &= w - 1;
                    i as u32 * 64 + b
                })
            })
        })
    }
}

const NUMBERS: [&str; 11] = ["rating", "date", "created_at", "duration", "height", "size", "play_count", "last_played", "o_count", "marker_count", "organized"];
const COLUMNS: &str = "SELECT id,rating,date,created_at,duration,height,size,play_count,last_played,o_count,marker_count,organized,studio_id,title,path FROM scenes";

/// Slots in ascending order, then those without a value.
struct Order {
    sorted: Vec<u32>,
    empty: Vec<u32>,
}
struct Name {
    id: i64,
    name: String,
    lower: String,
    parent: Option<i64>,
}

#[derive(Default)]
struct Data {
    ids: Vec<i64>,
    numbers: [Vec<f64>; 11], // NaN = empty
    studio: Vec<i64>,        // 0 = none
    title: Vec<Box<str>>,    // lower case, or the path if there is no title
    has_title: Vec<bool>,
    path: Vec<Box<str>>, // lower case
    tags_of: Vec<Box<[i64]>>,
    people_of: Vec<Box<[i64]>>,
    tags: HashMap<i64, RoaringBitmap>,
    people: HashMap<i64, RoaringBitmap>,
    tag_children: HashMap<i64, Vec<i64>>,
    studio_children: HashMap<i64, Vec<i64>>,
    names: HashMap<&'static str, Vec<Name>>,
    orders: Mutex<HashMap<String, Arc<Order>>>,
}
#[derive(Default)]
pub struct Index(RwLock<Data>);

/// "2024-05-01" as 20240501, so dates compare as numbers. Partial dates sort before full ones.
fn day(s: &str) -> f64 {
    let d: String = s.chars().take(10).filter(char::is_ascii_digit).collect();
    format!("{d:0<8}").parse().unwrap_or(f64::NAN)
}

impl Data {
    fn slot(&self, id: i64) -> Option<u32> {
        self.ids.binary_search(&id).ok().map(|i| i as u32)
    }

    /// Adds or overwrites one scene's columns, returning its slot.
    fn put(&mut self, r: &Row) -> rusqlite::Result<u32> {
        let id: i64 = r.get(0)?;
        let title: Option<String> = r.get(13)?;
        let path = r.get::<_, Option<String>>(14)?.unwrap_or_default().to_lowercase().into_boxed_str();
        let key = title.as_ref().map(|t| t.to_lowercase().into_boxed_str()).unwrap_or_else(|| path.clone());
        let s = match self.slot(id) {
            Some(s) => s as usize,
            None => {
                self.ids.push(id);
                for n in &mut self.numbers {
                    n.push(f64::NAN);
                }
                self.studio.push(0);
                self.title.push("".into());
                self.has_title.push(false);
                self.path.push("".into());
                self.tags_of.push([].into());
                self.people_of.push([].into());
                self.ids.len() - 1
            }
        };
        for (i, f) in NUMBERS.iter().enumerate() {
            let v = if *f == "date" { r.get::<_, Option<String>>(i + 1)?.map(|d| day(&d)) } else { r.get::<_, Option<f64>>(i + 1)? };
            self.numbers[i][s] = v.unwrap_or(f64::NAN);
        }
        self.studio[s] = r.get::<_, Option<i64>>(12)?.unwrap_or(0);
        self.has_title[s] = title.is_some();
        self.title[s] = key;
        self.path[s] = path;
        Ok(s as u32)
    }

    fn load(c: &Connection) -> Result<Self> {
        let mut d = Self::default();
        let mut q = c.prepare(&format!("{COLUMNS} ORDER BY id"))?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            d.put(r)?;
        }
        for (table, column) in [("scene_tags", "tag_id"), ("scene_performers", "performer_id")] {
            let (of, sets) = if table == "scene_tags" { (&mut d.tags_of, &mut d.tags) } else { (&mut d.people_of, &mut d.people) };
            let mut q = c.prepare(&format!("SELECT scene_id,{column} FROM {table} ORDER BY scene_id"))?;
            let mut rows = q.query([])?;
            let mut next = rows.next()?.map(|r| Ok::<(i64, i64), rusqlite::Error>((r.get(0)?, r.get(1)?))).transpose()?;
            for (s, id) in d.ids.iter().enumerate() {
                let mut list = vec![];
                while let Some((scene, v)) = next.filter(|n| n.0 <= *id) {
                    if scene == *id {
                        list.push(v);
                        sets.entry(v).or_default().insert(s as u32);
                    }
                    next = rows.next()?.map(|r| Ok::<(i64, i64), rusqlite::Error>((r.get(0)?, r.get(1)?))).transpose()?;
                }
                of[s] = list.into();
            }
        }
        d.load_names(c)?;
        Ok(d)
    }

    fn load_names(&mut self, c: &Connection) -> Result<()> {
        for (kind, sql) in [("tags", "SELECT id,name,NULL FROM tags"), ("performers", "SELECT id,name,NULL FROM performers"), ("studio", "SELECT id,name,parent_id FROM studios")] {
            let name = |r: &Row| {
                let name: String = r.get(1)?;
                Ok(Name { id: r.get(0)?, lower: name.to_lowercase(), name, parent: r.get(2)? })
            };
            self.names.insert(kind, c.prepare(sql)?.query_map([], name)?.collect::<rusqlite::Result<_>>()?);
        }
        self.tag_children.clear();
        let mut q = c.prepare("SELECT parent_id,child_id FROM tag_parents")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            self.tag_children.entry(r.get(0)?).or_default().push(r.get(1)?);
        }
        self.studio_children.clear();
        for n in &self.names["studio"] {
            if let Some(p) = n.parent {
                self.studio_children.entry(p).or_default().push(n.id);
            }
        }
        Ok(())
    }

    /// The ids, plus everything below them if `children`.
    fn family(tree: &HashMap<i64, Vec<i64>>, ids: &[i64], children: bool) -> HashSet<i64> {
        let mut all: HashSet<i64> = ids.iter().copied().collect();
        let mut todo = if children { ids.to_vec() } else { vec![] };
        while let Some(i) = todo.pop() {
            for c in tree.get(&i).into_iter().flatten() {
                if all.insert(*c) {
                    todo.push(*c);
                }
            }
        }
        all
    }

    fn eval(&self, c: &Connection, v: &Value, depth: usize) -> Result<Bits> {
        ensure!(depth < 20, "the filter is nested too deeply");
        let o = v.as_object().ok_or_else(|| anyhow!("a filter must be an object, got {v}"))?;
        for (key, all) in [("all", true), ("any", false)] {
            if let Some(list) = o.get(key) {
                ensure!(o.len() == 1, "\"{key}\" can't be combined with other keys");
                let list = list.as_array().ok_or_else(|| anyhow!("\"{key}\" must be a list"))?;
                let mut out = Bits::new(self.ids.len(), all);
                for x in list {
                    let b = self.eval(c, x, depth + 1)?;
                    out = if all { out.zip(&b, |a, b| a & b) } else { out.zip(&b, |a, b| a | b) };
                }
                return Ok(out);
            }
        }
        if let Some(x) = o.get("not") {
            ensure!(o.len() == 1, "\"not\" can't be combined with other keys");
            return Ok(self.eval(c, x, depth + 1)?.not());
        }
        self.leaf(c, o)
    }

    fn leaf(&self, c: &Connection, o: &Map<String, Value>) -> Result<Bits> {
        let n = self.ids.len();
        let field = o.get("field").and_then(Value::as_str).ok_or_else(|| anyhow!("a condition needs a \"field\""))?;
        let op = o.get("op").and_then(Value::as_str).unwrap_or("eq");
        let value = o.get("value").unwrap_or(&Value::Null);
        let children = o.get("children").and_then(Value::as_bool).unwrap_or(false);

        if let "tags" | "performers" | "studio" = field {
            if op == "is_null" {
                return Ok(match field {
                    "studio" => Bits::filter(n, |i| self.studio[i] == 0),
                    "tags" => Bits::filter(n, |i| self.tags_of[i].is_empty()),
                    _ => Bits::filter(n, |i| self.people_of[i].is_empty()),
                });
            }
            let ids: Vec<i64> = match value {
                Value::Array(a) => a.iter().filter_map(Value::as_i64).collect(),
                v => v.as_i64().into_iter().collect(),
            };
            ensure!(!ids.is_empty(), "{field} needs at least one id");
            let groups: Vec<Vec<i64>> = match op {
                "any" | "eq" => vec![ids],
                "all" => ids.into_iter().map(|i| vec![i]).collect(),
                _ => bail!("{field} supports any, all and is_null, not {op:?}"),
            };
            let mut out = Bits::new(n, true);
            for g in groups {
                let b = if field == "studio" {
                    let set = Self::family(&self.studio_children, &g, children);
                    Bits::filter(n, |i| self.studio[i] != 0 && set.contains(&self.studio[i]))
                } else {
                    let (sets, children) = if field == "tags" { (&self.tags, children) } else { (&self.people, false) };
                    let mut b = Bits::new(n, false);
                    for id in Self::family(&self.tag_children, &g, children) {
                        for s in sets.get(&id).into_iter().flatten() {
                            b.set(s);
                        }
                    }
                    b
                };
                out = out.zip(&b, |a, b| a & b);
            }
            return Ok(out);
        }
        if field == "id" {
            let ids: std::collections::HashSet<i64> = value.as_array().ok_or_else(|| anyhow!("id needs a list"))?.iter().filter_map(Value::as_i64).collect();
            return Ok(Bits::filter(n, |i| ids.contains(&self.ids[i])));
        }
        if let "title" | "path" = field {
            let text = value.as_str().ok_or_else(|| anyhow!("{field} needs text"))?.to_lowercase();
            ensure!(op == "contains", "{field} supports contains, not {op:?}");
            return Ok(if field == "path" { Bits::filter(n, |i| self.path[i].contains(&text)) } else { Bits::filter(n, |i| self.has_title[i] && self.title[i].contains(&text)) });
        }
        if field == "missing" {
            let missing = self.select(c, "SELECT s.id FROM scenes s JOIN files f ON f.id=s.file_id WHERE f.missing_since IS NOT NULL", [])?;
            return Ok(if value.as_bool().unwrap_or(true) { missing } else { missing.not() });
        }
        let column = &self.numbers[NUMBERS.iter().position(|f| *f == field).ok_or_else(|| anyhow!("unknown field {field:?}"))?];
        if op == "is_null" {
            return Ok(Bits::filter(n, |i| column[i].is_nan()));
        }
        let number = |v: &Value| match v {
            Value::Bool(b) => Ok(*b as i64 as f64),
            Value::Number(x) => Ok(x.as_f64().unwrap()),
            Value::String(s) if field == "date" => Ok(day(s)),
            _ => Err(anyhow!("{field} can't be compared with {v}")),
        };
        if op == "between" {
            let a = value.as_array().filter(|a| a.len() == 2).ok_or_else(|| anyhow!("between needs [from, to]"))?;
            let (from, to) = (number(&a[0])?, number(&a[1])?);
            return Ok(Bits::filter(n, |i| column[i] >= from && column[i] <= to));
        }
        let x = number(value)?;
        // Comparisons with NaN are false, so scenes without a value never match.
        Ok(match op {
            "eq" => Bits::filter(n, |i| column[i] == x),
            "gt" => Bits::filter(n, |i| column[i] > x),
            "gte" => Bits::filter(n, |i| column[i] >= x),
            "lt" => Bits::filter(n, |i| column[i] < x),
            "lte" => Bits::filter(n, |i| column[i] <= x),
            _ => bail!("unknown op {op:?}"),
        })
    }

    /// The scenes whose ids a statement returns.
    fn select(&self, c: &Connection, sql: &str, p: impl rusqlite::Params) -> Result<Bits> {
        let mut b = Bits::new(self.ids.len(), false);
        let mut q = c.prepare_cached(sql)?;
        let mut rows = q.query(p)?;
        while let Some(r) = rows.next()? {
            if let Some(s) = self.slot(r.get(0)?) {
                b.set(s);
            }
        }
        Ok(b)
    }

    fn order(&self, field: &str) -> Result<Arc<Order>> {
        if let Some(o) = self.orders.lock().unwrap().get(field) {
            return Ok(o.clone());
        }
        let all = 0..self.ids.len() as u32;
        let o = Arc::new(match field {
            "title" | "path" => {
                let key = if field == "title" { &self.title } else { &self.path };
                let mut sorted: Vec<u32> = all.collect();
                sorted.par_sort_unstable_by(|a, b| key[*a as usize].cmp(&key[*b as usize]).then(a.cmp(b)));
                Order { sorted, empty: vec![] }
            }
            _ => {
                let v = &self.numbers[NUMBERS.iter().position(|f| *f == field).ok_or_else(|| anyhow!("unknown sort {field:?}"))?];
                let (mut sorted, empty): (Vec<u32>, Vec<u32>) = all.partition(|i| !v[*i as usize].is_nan());
                sorted.par_sort_unstable_by(|a, b| v[*a as usize].total_cmp(&v[*b as usize]).then(a.cmp(b)));
                Order { sorted, empty }
            }
        });
        self.orders.lock().unwrap().insert(field.into(), o.clone());
        Ok(o)
    }

    fn matching(&self, c: &Connection, filter: Option<&Value>, words: &str) -> Result<Bits> {
        let b = match filter {
            Some(f) if !f.is_null() => self.eval(c, f, 0)?,
            _ => Bits::new(self.ids.len(), true),
        };
        if words.is_empty() {
            return Ok(b);
        }
        Ok(b.zip(&self.select(c, "SELECT rowid FROM scenes_fts WHERE scenes_fts MATCH ?1", [words])?, |a, b| a & b))
    }
}

impl Index {
    pub fn load(&self, db: &Db) -> Result<()> {
        let d = db.read(Data::load)?;
        *self.0.write().unwrap() = d;
        Ok(())
    }
    fn data(&self) -> RwLockReadGuard<'_, Data> {
        self.0.read().unwrap()
    }

    /// Ids of the matching scenes, in order.
    pub fn query(&self, c: &Connection, filter: Option<&Value>, words: &str, sort: &str, desc: bool) -> Result<Vec<i64>> {
        let d = self.data();
        let b = d.matching(c, filter, words)?;
        if sort == "id" {
            return Ok(b.slots().map(|s| d.ids[s as usize]).collect());
        }
        let o = d.order(sort)?;
        let mut out = Vec::with_capacity(b.count());
        for part in [&o.sorted, &o.empty] {
            let mut add = |s: &u32| if b.has(*s) { out.push(d.ids[*s as usize]) };
            if desc { part.iter().rev().for_each(&mut add) } else { part.iter().for_each(&mut add) }
        }
        Ok(out)
    }

    /// How many matching scenes each tag, performer and studio has, most common first.
    pub fn facets(&self, c: &Connection, filter: Option<&Value>, words: &str, limit: usize) -> Result<Value> {
        let d = self.data();
        let b = d.matching(c, filter, words)?;
        let total = b.count();
        let everything = total == d.ids.len();
        let set: RoaringBitmap = b.slots().collect();
        let count = |sets: &HashMap<i64, RoaringBitmap>| -> HashMap<i64, u64> {
            sets.par_iter().map(|(id, s)| (*id, if everything { s.len() } else { s.intersection_len(&set) })).filter(|x| x.1 > 0).collect()
        };
        let mut studios: HashMap<i64, u64> = HashMap::new();
        for s in b.slots().map(|s| d.studio[s as usize]).filter(|s| *s != 0) {
            *studios.entry(s).or_default() += 1;
        }
        let top = |kind: &str, counts: HashMap<i64, u64>| -> Value {
            let mut v: Vec<(&Name, u64)> = d.names[kind].iter().filter_map(|n| Some((n, *counts.get(&n.id)?))).collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.lower.cmp(&b.0.lower)));
            v.iter().take(limit).map(|(n, c)| json!({"id": n.id, "name": n.name, "count": c})).collect()
        };
        Ok(json!({"total": total, "tags": top("tags", count(&d.tags)), "performers": top("performers", count(&d.people)), "studio": top("studio", studios)}))
    }

    /// Names containing the text, from all kinds: those starting with it first, then most used.
    pub fn suggest(&self, text: &str, limit: usize) -> Value {
        let (d, text) = (self.data(), text.trim().to_lowercase());
        let mut studios: HashMap<i64, u64> = HashMap::new();
        for s in d.studio.iter().filter(|s| **s != 0) {
            *studios.entry(*s).or_default() += 1;
        }
        let uses = |kind: &str, id: i64| match kind {
            "tags" => d.tags.get(&id).map_or(0, RoaringBitmap::len),
            "performers" => d.people.get(&id).map_or(0, RoaringBitmap::len),
            _ => studios.get(&id).copied().unwrap_or(0),
        };
        let mut out = vec![];
        for kind in ["performers", "tags", "studio"] {
            let mut v: Vec<(bool, u64, &Name)> = d.names[kind].iter().filter_map(|n| n.lower.find(&text).map(|at| (at > 0, uses(kind, n.id), n))).collect();
            v.sort_by_key(|(later, n, _)| (*later, std::cmp::Reverse(*n)));
            out.extend(v.iter().take(limit).map(|(_, c, n)| json!({"kind": kind, "id": n.id, "name": n.name, "count": c})));
        }
        out.into()
    }

    /// Reads these scenes again. Call it after the change has been committed.
    pub fn refresh(&self, db: &Db, scenes: &[i64]) -> Result<()> {
        if scenes.is_empty() {
            return Ok(());
        }
        // Holding the lock while reading keeps two refreshes from finishing in the wrong order.
        let mut guard = self.0.write().unwrap();
        let d = &mut *guard;
        if db.read(|c| d.reread(c, scenes))? {
            *d = db.read(Data::load)?;
        }
        d.orders.lock().unwrap().clear();
        Ok(())
    }
}

impl Data {
    /// Updates these scenes in place. Returns true if that isn't possible and all must be loaded.
    fn reread(&mut self, c: &Connection, scenes: &[i64]) -> Result<bool> {
        let arg = serde_json::to_string(scenes)?;
        let mut lists: [HashMap<i64, Vec<i64>>; 2] = Default::default();
        for (list, (table, column)) in lists.iter_mut().zip([("scene_tags", "tag_id"), ("scene_performers", "performer_id")]) {
            let mut q = c.prepare_cached(&format!("SELECT scene_id,{column} FROM {table} WHERE scene_id IN (SELECT value FROM json_each(?1))"))?;
            let mut rows = q.query([&arg])?;
            while let Some(r) = rows.next()? {
                list.entry(r.get(0)?).or_default().push(r.get(1)?);
            }
        }
        let mut found = 0;
        let mut q = c.prepare_cached(&format!("{COLUMNS} WHERE id IN (SELECT value FROM json_each(?1)) ORDER BY id"))?;
        let mut rows = q.query([&arg])?;
        while let Some(r) = rows.next()? {
            let id: i64 = r.get(0)?;
            // Slots are in id order, so a new scene has to come last.
            if self.slot(id).is_none() && self.ids.last().is_some_and(|l| *l > id) {
                return Ok(true);
            }
            let s = self.put(r)?;
            found += 1;
            for (list, (of, sets)) in lists.iter_mut().zip([(&mut self.tags_of, &mut self.tags), (&mut self.people_of, &mut self.people)]) {
                let new: Box<[i64]> = list.remove(&id).unwrap_or_default().into();
                for t in of[s as usize].iter().filter(|t| !new.contains(t)) {
                    if let Some(b) = sets.get_mut(t) {
                        b.remove(s);
                    }
                }
                for t in new.iter() {
                    sets.entry(*t).or_default().insert(s);
                }
                of[s as usize] = new;
            }
        }
        let names: usize = self.names.values().map(Vec::len).sum();
        let now: i64 = c.prepare_cached("SELECT (SELECT count(*) FROM tags)+(SELECT count(*) FROM performers)+(SELECT count(*) FROM studios)")?.query_row([], |r| r.get(0))?;
        if names as i64 != now {
            self.load_names(c)?;
        }
        Ok(found != scenes.iter().collect::<HashSet<_>>().len()) // some were deleted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{Query, ids_by_sql};
    use rand::{RngExt, SeedableRng, rngs::StdRng};

    fn pick<'a>(r: &mut StdRng, v: &[&'a str]) -> &'a str {
        v[r.random_range(0..v.len())]
    }
    fn filter(r: &mut StdRng, depth: usize) -> Value {
        if depth < 3 && r.random_bool(0.45) {
            let parts: Vec<Value> = (0..r.random_range(0..4)).map(|_| filter(r, depth + 1)).collect();
            return match r.random_range(0..3) {
                0 => json!({"all": parts}),
                1 => json!({"any": parts}),
                _ => json!({"not": filter(r, depth + 1)}),
            };
        }
        let ids: Vec<i64> = (0..r.random_range(1..4)).map(|_| r.random_range(1..12)).collect();
        let cmp = pick(r, &["eq", "gt", "gte", "lt", "lte", "is_null"]);
        match r.random_range(0..9) {
            7 => json!({"field": "id", "op": "any", "value": ids}),
            0 | 1 => json!({"field": "tags", "op": pick(r, &["any", "all", "is_null"]), "value": ids, "children": r.random_bool(0.5)}),
            2 => json!({"field": "performers", "op": pick(r, &["any", "all", "is_null"]), "value": ids}),
            3 => json!({"field": "studio", "op": pick(r, &["any", "is_null"]), "value": ids, "children": r.random_bool(0.5)}),
            4 => json!({"field": "date", "op": cmp, "value": format!("202{}-0{}-1{}", r.random_range(0..4), r.random_range(1..9), r.random_range(0..9))}),
            5 => json!({"field": pick(r, &["title", "path"]), "op": "contains", "value": pick(r, &["A", "b1", "x"])}),
            6 => json!({"field": "duration", "op": "between", "value": [r.random_range(0..50), r.random_range(30..100)]}),
            _ => json!({"field": pick(r, &["rating", "duration", "play_count", "organized", "height"]), "op": cmp, "value": r.random_range(0..100)}),
        }
    }
    fn random_scene(c: &Connection, r: &mut StdRng, id: i64) -> Result<()> {
        let maybe = |r: &mut StdRng, n: i64| r.random_bool(0.7).then(|| r.random_range(0..n));
        let title = maybe(r, 30).map(|x| format!("{}b{x}", ["a", "A", "z"][x as usize % 3]));
        let date = maybe(r, 28).map(|x| format!("202{}-0{}-{:02}", x % 4, x % 8 + 1, x + 1));
        c.execute(
            "INSERT INTO scenes(id,title,date,rating,studio_id,organized,created_at,play_count,duration,height,path) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(id) DO UPDATE SET title=excluded.title,date=excluded.date,rating=excluded.rating,studio_id=excluded.studio_id,
               organized=excluded.organized,play_count=excluded.play_count,duration=excluded.duration,height=excluded.height",
            rusqlite::params![id, title, date, maybe(r, 100), maybe(r, 11).map(|x| x + 1), r.random_range(0..2), r.random_range(0..50), r.random_range(0..4), maybe(r, 100).map(|x| x as f64), maybe(r, 100), format!("p/{id}x")],
        )?;
        c.execute("DELETE FROM scene_tags WHERE scene_id=?1", [id])?;
        c.execute("DELETE FROM scene_performers WHERE scene_id=?1", [id])?;
        for _ in 0..r.random_range(0..5) {
            c.execute("INSERT OR IGNORE INTO scene_tags VALUES(?1,?2)", [id, r.random_range(1..12)])?;
        }
        for _ in 0..r.random_range(0..3) {
            c.execute("INSERT OR IGNORE INTO scene_performers VALUES(?1,?2)", [id, r.random_range(1..12)])?;
        }
        Ok(())
    }

    /// The index must always agree with SQLite, whatever the filter and after any edits.
    #[test]
    fn agrees_with_sql_through_random_edits() {
        let t = tempfile::tempdir().unwrap();
        let db = Db::open(&t.path().join("i.db")).unwrap();
        let r = &mut StdRng::seed_from_u64(1);
        db.write(|c| {
            for i in 1..12i64 {
                c.execute("INSERT INTO tags(id,name) VALUES(?1,'t'||?1)", [i])?;
                c.execute("INSERT INTO performers(id,name) VALUES(?1,'p'||?1)", [i])?;
                c.execute("INSERT INTO studios(id,name,parent_id) VALUES(?1,'s'||?1,?2)", [Some(i), (i > 6).then_some(i - 5)])?;
            }
            c.execute_batch("INSERT INTO tag_parents VALUES(1,2),(2,3),(3,1),(4,5),(4,6)")?; // with a loop
            (1..200).try_for_each(|i| random_scene(c, r, i))
        })
        .unwrap();
        let index = Index::default();
        index.load(&db).unwrap();
        for round in 0..1500 {
            if round % 3 == 0 {
                let edited: HashSet<i64> = (0..r.random_range(1..6)).map(|_| r.random_range(1..200 + round / 10)).collect();
                let edited: Vec<i64> = edited.into_iter().collect();
                db.write(|c| edited.iter().try_for_each(|i| random_scene(c, r, *i))).unwrap();
                index.refresh(&db, &edited).unwrap();
            }
            if round % 100 == 50 {
                let gone: i64 = db.read(|c| Ok(c.query_row("SELECT id FROM scenes ORDER BY id LIMIT 1 OFFSET 20", [], |r| r.get(0))?)).unwrap();
                db.write(|c| {
                    for (table, column) in [("scene_tags", "scene_id"), ("scene_performers", "scene_id"), ("scenes", "id")] {
                        c.execute(&format!("DELETE FROM {table} WHERE {column}=?1"), [gone])?;
                    }
                    Ok(())
                })
                .unwrap();
                index.refresh(&db, &[gone]).unwrap();
            }
            let f = filter(r, 0);
            let sort = pick(r, &["created_at", "date", "title", "rating", "duration", "play_count", "path"]);
            let q = Query { filter: Some(f.clone()), sort: sort.into(), desc: r.random_bool(0.5), ..Default::default() };
            db.read(|c| {
                let (sql, ours) = (ids_by_sql(c, &q)?, index.query(c, q.filter.as_ref(), "", sort, q.desc)?);
                assert_eq!(ours, sql, "round {round}, sort {sort} desc {}, {f}", q.desc);
                let facets = index.facets(c, q.filter.as_ref(), "", 99)?;
                assert_eq!(facets["total"], sql.len());
                let want: i64 = c.query_row("SELECT count(*) FROM scene_tags WHERE scene_id IN (SELECT value FROM json_each(?1))", [serde_json::to_string(&sql)?], |r| r.get(0))?;
                assert_eq!(facets["tags"].as_array().unwrap().iter().map(|t| t["count"].as_i64().unwrap()).sum::<i64>(), want);
                Ok(())
            })
            .unwrap();
        }
    }
}
