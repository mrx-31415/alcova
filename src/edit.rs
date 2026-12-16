//! Changes to many scenes at once.
use crate::App;
use crate::query::{self, Query};
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Map, Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    /// Which scenes: a list of ids, or everything a query matches.
    pub ids: Option<Vec<i64>>,
    pub query: Option<Query>,
    #[serde(default)]
    pub set: Map<String, Value>,
    #[serde(default)]
    pub add_tags: Vec<i64>,
    #[serde(default)]
    pub remove_tags: Vec<i64>,
}

pub fn run(app: &App, e: &Edit) -> Result<Value> {
    let ids = match (&e.ids, &e.query) {
        (Some(i), None) => i.clone(),
        (None, Some(q)) => app.db.read(|c| query::ids(&app.index, c, q))?,
        _ => anyhow::bail!("give either ids or a query"),
    };
    for (k, v) in &e.set {
        let ok = match k.as_str() {
            "rating" => v.is_null() || v.as_i64().is_some_and(|r| (0..=100).contains(&r)),
            "organized" => v.is_boolean(),
            "studio_id" => v.is_null() || v.is_i64(),
            _ => false,
        };
        ensure!(ok, "can't set {k} to {v}");
    }
    let list = serde_json::to_string(&ids)?;
    app.db.write(|c| {
        for (k, v) in &e.set {
            let v: Option<i64> = v.as_i64().or(v.as_bool().map(i64::from));
            c.execute(&format!("UPDATE scenes SET {k}=?2 WHERE id IN (SELECT value FROM json_each(?1))"), rusqlite::params![list, v])?;
            c.execute("INSERT OR REPLACE INTO scene_sources SELECT id,?2,'user' FROM scenes WHERE id IN (SELECT value FROM json_each(?1))", [&list, k])?;
        }
        for t in &e.add_tags {
            c.execute("INSERT OR IGNORE INTO scene_tags SELECT s.id,t.id FROM json_each(?1) j JOIN scenes s ON s.id=j.value JOIN tags t ON t.id=?2", rusqlite::params![list, t])?;
        }
        for t in &e.remove_tags {
            c.execute("DELETE FROM scene_tags WHERE tag_id=?2 AND scene_id IN (SELECT value FROM json_each(?1))", rusqlite::params![list, t])?;
        }
        // Studio names are part of the searchable text.
        if e.set.contains_key("studio_id") {
            for i in &ids {
                crate::db::refresh_scene(c, *i)?;
            }
        }
        Ok(())
    })?;
    app.scenes_changed(&ids);
    let _ = app.queue.events.send(json!({"type": "library"}));
    Ok(json!({"edited": ids.len()}))
}
