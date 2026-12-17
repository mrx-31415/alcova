//! Changes to many scenes at once.
use crate::App;
use crate::query::{self, Query};
use anyhow::{Result, ensure};
use rusqlite::{Connection, ToSql, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashSet};
use std::time::Instant;

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Edit {
    /// Which scenes: a list of ids, or everything a query matches, apart from `except`.
    pub ids: Option<Vec<i64>>,
    pub query: Option<Query>,
    pub except: Vec<i64>,
    pub set: Map<String, Value>,
    pub add_tags: Vec<i64>,
    pub remove_tags: Vec<i64>,
    pub add_performers: Vec<i64>,
    pub remove_performers: Vec<i64>,
}

const IN: &str = "IN (SELECT value FROM json_each(?1))";

fn check(e: &Edit) -> Result<()> {
    for (k, v) in &e.set {
        let ok = match k.as_str() {
            "rating" => v.is_null() || v.as_i64().is_some_and(|r| (0..=100).contains(&r)),
            "organized" => v.is_boolean(),
            "studio_id" => v.is_null() || v.is_i64(),
            _ => false,
        };
        ensure!(ok, "can't set {k} to {v}");
    }
    Ok(())
}

/// Makes the change and returns the scenes that are different because of it, in id order.
/// Scenes that already were as asked are left alone.
fn apply(c: &Connection, ids: &[i64], e: &Edit) -> Result<Vec<i64>> {
    let list = serde_json::to_string(ids)?;
    let changed = |sql: &str, p: &[&dyn ToSql]| -> Result<Vec<i64>> { Ok(c.prepare_cached(sql)?.query_map(p, |r| r.get(0))?.collect::<rusqlite::Result<_>>()?) };
    let (mut all, mut text) = (BTreeSet::<i64>::new(), BTreeSet::<i64>::new()); // text: their searchable text changed
    for (k, v) in &e.set {
        let v: Option<i64> = v.as_i64().or(v.as_bool().map(i64::from));
        let rows = changed(&format!("UPDATE scenes SET {k}=?2 WHERE id {IN} AND {k} IS NOT ?2 RETURNING id"), params![list, v])?;
        c.execute(&format!("INSERT OR REPLACE INTO scene_sources SELECT id,?2,'user' FROM scenes WHERE id {IN}"), [&list, k])?;
        if k == "studio_id" { text.extend(&rows); }
        all.extend(rows);
    }
    for (kind, add, remove) in [("tag", &e.add_tags, &e.remove_tags), ("performer", &e.add_performers, &e.remove_performers)] {
        let mut rows: Vec<i64> = vec![];
        for id in add {
            ensure!(c.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {kind}s WHERE id=?1)"), [id], |r| r.get::<_, bool>(0))?, "there is no {kind} {id}");
            rows.extend(changed(&format!("INSERT OR IGNORE INTO scene_{kind}s(scene_id,{kind}_id) SELECT id,?2 FROM scenes WHERE id {IN} RETURNING scene_id"), params![list, id])?);
        }
        for id in remove { rows.extend(changed(&format!("DELETE FROM scene_{kind}s WHERE {kind}_id=?2 AND scene_id {IN} RETURNING scene_id"), params![list, id])?); }
        if kind == "performer" { text.extend(&rows); }
        all.extend(rows);
    }
    if !text.is_empty() {
        let list = serde_json::to_string(&text)?;
        c.execute(&format!("DELETE FROM scenes_fts WHERE rowid {IN}"), [&list])?;
        c.execute(&format!("{} WHERE s.id {IN}", crate::db::FTS_FILL), [&list])?;
    }
    Ok(all.into_iter().collect())
}

pub fn run(app: &App, e: &Edit) -> Result<Value> {
    check(e)?;
    let mut ids = match (&e.ids, &e.query) {
        (Some(i), None) => i.clone(),
        (None, Some(q)) => app.db.read(|c| query::ids(&app.index, c, q))?,
        _ => anyhow::bail!("give either ids or a query"),
    };
    let except: HashSet<i64> = e.except.iter().copied().collect();
    ids.retain(|i| !except.contains(i));
    let t = Instant::now();
    let changed = app.db.write(|c| apply(c, &ids, e))?;
    let saved = t.elapsed();
    if !changed.is_empty() {
        app.scenes_changed(&changed);
        let _ = app.queue.events.send(json!({"type": "library"}));
    }
    // With the changed ids, a client can undo exactly what this did.
    Ok(json!({"matched": ids.len(), "changed": changed, "save_ms": saved.as_secs_f64() * 1e3, "index_ms": (t.elapsed() - saved).as_secs_f64() * 1e3}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Db, index::Index};

    #[test]
    fn reports_only_what_changed_and_keeps_search_and_index_right() {
        let t = tempfile::tempdir().unwrap();
        let db = Db::open(&t.path().join("e.db")).unwrap();
        db.write(|c| Ok(c.execute_batch("INSERT INTO tags(id,name) VALUES(1,'t'); INSERT INTO performers(id,name) VALUES(1,'Alpha'),(2,'Beta');
            INSERT INTO scenes(id,created_at) VALUES(1,0),(2,0),(3,0); INSERT INTO scene_tags VALUES(2,1);")?)).unwrap();
        let index = Index::default();
        index.load(&db).unwrap();
        let edit = |ids: &[i64], e: Edit| { let r = db.write(|c| apply(c, ids, &e)); if let Ok(x) = &r { index.refresh(&db, x).unwrap(); } r };
        let find = |f: Value, words: &str| db.read(|c| index.query(c, Some(&f), words, "id", false)).unwrap();
        let tag = json!({"field": "tags", "op": "any", "value": [1]});

        assert_eq!(edit(&[1, 2, 99], Edit { add_tags: vec![1], ..Default::default() }).unwrap(), [1], "2 had it, 99 doesn't exist");
        assert_eq!(find(tag.clone(), ""), [1, 2]);
        assert_eq!(edit(&[1], Edit { remove_tags: vec![1], ..Default::default() }).unwrap(), [1]);
        assert_eq!(find(tag, ""), [2]);

        assert_eq!(edit(&[1, 2, 3], Edit { add_performers: vec![1, 2], ..Default::default() }).unwrap(), [1, 2, 3]);
        assert_eq!(find(json!({"all": []}), "alpha"), [1, 2, 3]);
        assert_eq!(edit(&[1, 3], Edit { remove_performers: vec![1], ..Default::default() }).unwrap(), [1, 3]);
        assert_eq!(find(json!({"all": []}), "alpha"), [2]);
        assert_eq!(find(json!({"all": []}), "beta"), [1, 2, 3]);
        assert_eq!(find(json!({"field": "performers", "op": "any", "value": [1]}), ""), [2]);
        assert!(edit(&[1], Edit { add_performers: vec![9], ..Default::default() }).is_err(), "unknown performer");
        assert_eq!(edit(&[1, 2], Edit { set: json!({"organized": true}).as_object().unwrap().clone(), ..Default::default() }).unwrap(), [1, 2]);
        assert!(edit(&[1, 2], Edit { set: json!({"organized": true}).as_object().unwrap().clone(), ..Default::default() }).unwrap().is_empty());
    }
}
