//! Looks scenes up on a stash-box server (StashDB) by fingerprint and fills in what's empty.
//! Only ever queries: it sends oshashes and phashes, nothing else about the library.
use crate::App;
use crate::db::{now, refresh_scene};
use crate::jobs::{Ctx, NORMAL};
use anyhow::{Context, Result, anyhow, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

pub struct StashBox { pub endpoint: String, key: String, http: reqwest::blocking::Client, turn: Mutex<()> }

const QUERY: &str = "query($f:[[FingerprintQueryInput!]!]!){findScenesBySceneFingerprints(fingerprints:$f){
  id title code details date duration images{id url width height} studio{id name parent{id name}} tags{id name}
  performers{performer{id name disambiguation gender aliases}} fingerprints{algorithm hash duration}}}";
const BATCH: usize = 40;

impl StashBox {
    /// Takes the first stash-box from Stash's own config, so the key stays in one place.
    pub fn from_stash_config(path: &Path) -> Result<Self> {
        let v: serde_yaml_ng::Value = serde_yaml_ng::from_str(&std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?)?;
        let b = v.get("stash_boxes").and_then(|b| b.get(0)).ok_or_else(|| anyhow!("Stash's config has no stash_boxes"))?;
        let text = |k: &str| b.get(k).and_then(|v| v.as_str()).map(String::from).ok_or_else(|| anyhow!("the stash-box in Stash's config has no {k}"));
        let endpoint = text("endpoint")?;
        ensure!(endpoint.starts_with("https://"), "refusing to send the API key to a stash-box without https");
        let http = reqwest::blocking::Client::builder().user_agent("stash-next/0.1").timeout(Duration::from_secs(60)).https_only(true).build()?;
        Ok(Self { endpoint, key: text("apikey")?, http, turn: Mutex::new(()) })
    }

    fn find(&self, prints: &Value) -> Result<Vec<Vec<Value>>> {
        let r = self.http.post(&self.endpoint).header("ApiKey", &self.key).json(&json!({"query": QUERY, "variables": {"f": prints}})).send()?.error_for_status()?;
        let mut v: Value = r.json()?;
        if let Some(e) = v["errors"].get(0) { return Err(anyhow!("the stash-box answered: {}", e["message"])); }
        Ok(serde_json::from_value(v["data"]["findScenesBySceneFingerprints"].take())?)
    }

    /// Images live on a CDN, so this request doesn't carry the key.
    fn image(&self, url: &str) -> Result<Vec<u8>> {
        let mut buf = vec![];
        self.http.get(url).send()?.error_for_status()?.take(20_000_001).read_to_end(&mut buf)?;
        ensure!(buf.len() <= 20_000_000, "the cover is over 20 MB");
        image::load_from_memory(&buf).context("decoding the cover")?;
        Ok(buf)
    }
}

/// How sure we are that `found` is our file. An exact file hash settles it. A phash also has to be
/// close and the running time has to agree, since compilations and trailers share frames.
pub fn judge(oshash: Option<&str>, phash: Option<i64>, duration: Option<f64>, found: &Value) -> (bool, String) {
    let (mut best, mut exact) = (u32::MAX, false);
    for f in found["fingerprints"].as_array().into_iter().flatten() {
        let hash = f["hash"].as_str().unwrap_or("");
        match f["algorithm"].as_str() {
            Some("OSHASH") => exact |= oshash == Some(hash),
            Some("PHASH") => if let (Some(p), Ok(h)) = (phash, u64::from_str_radix(hash, 16)) {
                let close = match (duration, f["duration"].as_f64()) { (Some(a), Some(b)) => (a - b).abs() <= (a * 0.02).max(5.0), _ => false };
                if close { best = best.min((p as u64 ^ h).count_ones()); }
            },
            _ => {}
        }
    }
    if exact { return (true, "file hash".into()); }
    if best == u32::MAX { return (false, "no fingerprint with a similar running time".into()); }
    (best <= 4, format!("phash distance {best}"))
}

/// Works through everything pending, in batches. Files arriving while a request is under way end up
/// together in the next one.
pub fn lookup(app: &App, ctx: &Ctx) -> Result<String> {
    let Some(b) = &app.stashbox else { return Ok(String::new()) };
    let _turn = b.turn.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        type Row = (i64, Option<String>, Option<i64>, Option<f64>);
        let rows: Vec<Row> = app.db.read(|c| Ok(c.prepare_cached("SELECT l.scene_id,f.oshash,f.phash,f.duration FROM lookups l JOIN scenes s ON s.id=l.scene_id JOIN files f ON f.id=s.file_id
                WHERE l.state='pending' AND (f.oshash IS NOT NULL OR f.phash IS NOT NULL) ORDER BY l.scene_id LIMIT ?1")?
            .query_map([BATCH as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?))?;
        if rows.is_empty() { return Ok(String::new()); }
        let prints: Vec<Vec<Value>> = rows.iter().map(|(_, o, p, _)| {
            o.iter().map(|h| json!({"algorithm": "OSHASH", "hash": h})).chain(p.iter().map(|h| json!({"algorithm": "PHASH", "hash": format!("{:x}", *h as u64)}))).collect()
        }).collect();
        ctx.step("stashdb request", rows.len() as i64, || b.find(&json!(prints))).and_then(|found| {
            ensure!(found.len() == rows.len(), "the stash-box answered for {} scenes instead of {}", found.len(), rows.len());
            for ((scene, oshash, phash, duration), candidates) in rows.iter().zip(&found) {
                let judged: Vec<_> = candidates.iter().map(|c| (judge(oshash.as_deref(), *phash, *duration, c), c)).collect();
                let sure: Vec<_> = judged.iter().filter(|j| j.0.0).collect();
                match sure.as_slice() {
                    [(why, m)] => {
                        // The picture first, outside the transaction; a failed download isn't worth losing the match.
                        let cover = ctx.step("cover download", *scene, || fetch_cover(app, b, m)).unwrap_or_else(|e| { tracing::warn!("cover for scene {scene}: {e:#}"); None });
                        ctx.step("apply match", *scene, || app.db.write(|c| apply(c, &b.endpoint, *scene, m, &why.1, cover.as_deref(), &app.config.performer_genders)))?;
                        if cover.is_some() { app.queue.enqueue(&crate::media::thumb_job(*scene, NORMAL + 10))?; }
                    }
                    _ => {
                        let (state, note) = if candidates.is_empty() { ("none", String::new()) } else if sure.len() > 1 { ("unsure", format!("{} scenes match equally well", sure.len())) } else { ("unsure", judged[0].0.1.clone()) };
                        let id = candidates.first().and_then(|c| c["id"].as_str());
                        app.db.write(|c| 
                            // If the phash arrived while we were asking without it, stay pending and ask again.
                            Ok(c.execute("UPDATE lookups SET state=?2,ext_id=?3,note=?4,at=?5 WHERE scene_id=?1 AND (?6 OR NOT EXISTS(
                                SELECT 1 FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id=?1 AND f.phash IS NOT NULL))", params![scene, state, id, note, now(), phash.is_some()])?))?;
                    }
                }
            }
            app.scenes_changed(&rows.iter().map(|r| r.0).collect::<Vec<_>>());
            let _ = app.queue.events.send(json!({"type": "library"}));
            Ok(())
        })?;
    }
}

/// Saves the widest landscape picture and returns the name to store as the scene's cover.
fn fetch_cover(app: &App, b: &StashBox, m: &Value) -> Result<Option<String>> {
    let n = |i: &Value, k: &str| i[k].as_i64().unwrap_or(0);
    let Some(i) = m["images"].as_array().into_iter().flatten().max_by_key(|i| (n(i, "width") >= n(i, "height"), n(i, "width"))) else { return Ok(None) };
    let (id, url) = (i["id"].as_str().unwrap_or("").replace('-', ""), i["url"].as_str().unwrap_or(""));
    ensure!(id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()), "odd image id");
    let data = b.image(url)?;
    let dir = app.data.join("covers");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(format!("{id}.tmp")), data)?;
    std::fs::rename(dir.join(format!("{id}.tmp")), dir.join(&id))?;
    Ok(Some(id))
}

/// The local record for a site's record: by its id there, else by name, else a new one if allowed.
fn resolve(c: &Connection, kind: &str, endpoint: &str, v: &Value, create: bool) -> Result<Option<i64>> {
    let (table, name, ext) = (match kind { "performer" => "performers", "studio" => "studios", _ => "tags" }, v["name"].as_str().unwrap_or("").trim(), v["id"].as_str().unwrap_or(""));
    if name.is_empty() || ext.is_empty() { return Ok(None); }
    if let Some(id) = c.prepare_cached(&format!("SELECT local_id FROM external_ids JOIN {table} ON id=local_id WHERE kind=?1 AND endpoint=?2 AND ext_id=?3"))?.query_row([kind, endpoint, ext], |r| r.get(0)).optional()? {
        return Ok(Some(id));
    }
    // A namesake already tied to another record on this site is somebody else.
    let mut same: Vec<i64> = c.prepare_cached(&format!("SELECT id FROM {table} t WHERE name=?1 COLLATE NOCASE AND NOT EXISTS(SELECT 1 FROM external_ids WHERE kind=?2 AND endpoint=?3 AND local_id=t.id)"))?
        .query_map([name, kind, endpoint], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    if same.is_empty() && kind == "tag" {
        same = c.prepare_cached("SELECT tag_id FROM tag_aliases WHERE alias=?1")?.query_map([name], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    }
    let id = match same.as_slice() {
        [one] => *one,
        [] if create => match kind {
            "performer" => c.query_row("INSERT INTO performers(name,disambiguation,gender) VALUES(?1,?2,?3) RETURNING id", params![name, v["disambiguation"].as_str().filter(|d| !d.is_empty()), v["gender"].as_str()], |r| r.get(0))?,
            _ => {
                let parent = if v["parent"].is_object() { resolve(c, kind, endpoint, &v["parent"], true)? } else { None };
                c.query_row("INSERT INTO studios(name,parent_id) VALUES(?1,?2) RETURNING id", params![name, parent], |r| r.get(0))?
            }
        },
        _ => return Ok(None),
    };
    c.execute("INSERT OR IGNORE INTO external_ids VALUES(?1,?2,?3,?4)", params![kind, endpoint, ext, id])?;
    Ok(Some(id))
}

fn apply(c: &Connection, endpoint: &str, scene: i64, m: &Value, why: &str, cover: Option<&str>, genders: &[String]) -> Result<()> {
    let source = |field: &str| -> Result<()> { c.execute("INSERT OR REPLACE INTO scene_sources VALUES(?1,?2,?3)", params![scene, field, endpoint])?; Ok(()) };
    let studio = if m["studio"].is_object() { resolve(c, "studio", endpoint, &m["studio"], true)? } else { None };
    for (field, value) in [("title", m["title"].as_str()), ("date", m["date"].as_str()), ("cover", cover)] {
        if let Some(v) = value.filter(|v| !v.is_empty()) && c.execute(&format!("UPDATE scenes SET {field}=?2 WHERE id=?1 AND {field} IS NULL"), params![scene, v])? > 0 { source(field)?; }
    }
    if let Some(s) = studio && c.execute("UPDATE scenes SET studio_id=?2 WHERE id=?1 AND studio_id IS NULL", [scene, s])? > 0 { source("studio")?; }
    if let Some(d) = m["details"].as_str().filter(|d| !d.is_empty()) && c.execute("INSERT OR IGNORE INTO scene_details VALUES(?1,?2)", params![scene, d])? > 0 { source("details")?; }
    let empty = |table: &str| -> Result<bool> { Ok(!c.prepare(&format!("SELECT 1 FROM {table} WHERE scene_id=?1"))?.exists([scene])?) };
    if empty("scene_performers")? {
        for p in m["performers"].as_array().into_iter().flatten() {
            if !genders.is_empty() && !genders.iter().any(|g| p["performer"]["gender"] == g.as_str()) { continue; }
            if let Some(id) = resolve(c, "performer", endpoint, &p["performer"], true)? { c.execute("INSERT OR IGNORE INTO scene_performers VALUES(?1,?2)", [scene, id])?; source("performers")?; }
        }
    }
    let mut unknown = 0;
    if empty("scene_tags")? {
        // The tag list is the user's own vocabulary, so tags they don't have are counted, not created.
        for t in m["tags"].as_array().into_iter().flatten() {
            match resolve(c, "tag", endpoint, t, false)? { Some(id) => { c.execute("INSERT OR IGNORE INTO scene_tags VALUES(?1,?2)", [scene, id])?; source("tags")?; } None => unknown += 1 }
        }
    }
    let note = if unknown > 0 { format!("{why}; {unknown} tags not in this library") } else { why.into() };
    let ext = m["id"].as_str().unwrap_or("");
    c.execute("INSERT OR IGNORE INTO external_ids VALUES('scene',?1,?2,?3)", params![endpoint, ext, scene])?;
    c.execute("UPDATE lookups SET state='matched',ext_id=?2,note=?3,at=?4 WHERE scene_id=?1", params![scene, ext, note, now()])?;
    refresh_scene(c, scene)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn found() -> Value {
        json!({"id": "s1", "title": "New title", "date": "2020-01-02", "details": "Text", "studio": {"id": "st1", "name": "Studio", "parent": null},
            "tags": [{"id": "t1", "name": "known"}, {"id": "t2", "name": "other name"}, {"id": "t3", "name": "new"}],
            "performers": [{"performer": {"id": "p1", "name": "Same Name", "disambiguation": "", "gender": "FEMALE"}}],
            "fingerprints": [{"algorithm": "PHASH", "hash": "ff", "duration": 600}, {"algorithm": "OSHASH", "hash": "abc", "duration": 10}]})
    }

    #[test]
    fn certainty() {
        let j = |o: Option<&str>, p: Option<i64>, d: f64| judge(o, p, Some(d), &found()).0;
        assert!(j(Some("abc"), None, 99.0));
        assert!(j(None, Some(0xfe), 604.0));
        assert!(!j(None, Some(0xff), 700.0), "same pictures, different length");
        assert!(!j(None, Some(0), 600.0));
    }

    #[test]
    fn applying_fills_gaps_and_keeps_namesakes_apart() {
        let t = tempfile::tempdir().unwrap();
        let db = crate::db::Db::open(&t.path().join("b.db")).unwrap();
        db.write(|c| {
            c.execute_batch("INSERT INTO scenes(id,title,created_at) VALUES(1,'Mine',1); INSERT INTO lookups VALUES(1,'pending',NULL,NULL,0);
                INSERT INTO tags(id,name) VALUES(1,'Known'),(2,'Second'); INSERT INTO tag_aliases VALUES('Other Name',2);
                INSERT INTO performers(id,name) VALUES(5,'Same Name'); INSERT INTO external_ids VALUES('performer','e','someone-else',5);")?;
            apply(c, "e", 1, &found(), "x", None, &[])?;
            apply(c, "e", 1, &found(), "x", None, &[])?; // a retry after a crash changes nothing
            let one = |q: &str| c.query_row(q, [], |r| r.get::<_, String>(0)).unwrap();
            assert_eq!(one("SELECT title||'|'||date FROM scenes"), "Mine|2020-01-02");
            assert_eq!(one("SELECT group_concat(field) FROM (SELECT field FROM scene_sources ORDER BY 1)"), "date,details,performers,studio,tags");
            assert_eq!(one("SELECT group_concat(tag_id) FROM scene_tags"), "1,2");
            assert_eq!(one("SELECT count(*)||'' FROM performers"), "2");
            assert_eq!(one("SELECT (performer_id<>5)||'' FROM scene_performers"), "1");
            Ok(())
        }).unwrap();
    }
}
