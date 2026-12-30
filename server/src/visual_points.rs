//! Vectors of exact moments, for plugins that know the second something is at: the index has a picture every ten seconds, and
//! the one nearest may show something else. They are few and small, so they are in the database.
use crate::found::{self, Video};
use crate::plugins::{self, Input, Manifest, Prepared};
use crate::auth::Who;
use crate::visual::{self, KIND, Profile};
use crate::{App, visual_many, work};
use anyhow::{Context, Result, anyhow, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// The most in one job.
const AT_ONCE: usize = 256;
/// The most there can be, about 200 MB.
#[cfg(not(test))]
const MOST: i64 = 200_000;
#[cfg(test)]
const MOST: i64 = 300;
/// Before the videos of a long run, and after what someone waits for.
const PRIORITY: i64 = 4;

fn micros(at: f64) -> i64 { (at * 1e6).round() as i64 }
/// What the Work page calls it: it is counted apart from going through videos.
pub const TASK: &str = "exact-moments";
pub fn wanted(options: &Value) -> bool { options["points"] == true }

/// What a plugin that makes vectors is asked for one video: `times`, each with an `id` and `us`.
pub fn job(a: &App, id: String, m: Manifest, settings: Value, options: &Value, profile: Profile, v: Video) -> Result<Option<Prepared>> {
    ensure!(m.points, "It doesn't make vectors of exact moments");
    let times: Vec<(i64, i64)> = a.db.read(|c| Ok(match visual::profile_id(c, &id, &profile)? {
        None => vec![],
        Some(p) => c.prepare_cached("SELECT id,us FROM visual_points WHERE profile_id=?1 AND file_id=?2 AND size=?3 AND mtime_ns=?4 AND vector IS NULL AND problem IS NULL ORDER BY us LIMIT ?5")?
            .query_map(params![p, v.file, v.bytes() as i64, v.mtime_ns, AT_ONCE as i64], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?,
    }))?;
    if times.is_empty() { return Ok(None) }
    let fields = json!({"kind": "points", "length": v.length, "profile": profile, "times": times.iter().map(|(id, us)| json!({"id": id.to_string(), "us": us})).collect::<Vec<_>>()}).as_object().cloned().unwrap_or_default();
    let ctx = json!({"points": times, "file": v.id, "profile": profile, "options": options});
    Ok(Some(Prepared { plugin: id, m, fields, files: vec![Input { name: "video".into(), path: v.path().into(), hash: v.id.clone(), bytes: v.bytes() }], settings, ctx }))
}

#[derive(Deserialize)]
struct Said { file: String, sha256: String, profile: Profile, count: usize, items: Vec<Point> }
#[derive(Deserialize)]
struct Point { id: String, us: i64, #[serde(default)] row: Option<usize>, #[serde(default)] error: Option<String>, #[serde(default)] time_base: Option<(i64, i64)>, #[serde(default)] start_us: i64, #[serde(default)] pts: i64 }

pub fn result(a: &App, scene: i64, ctx: &Value, result: &Value, dir: &Path) -> Result<()> {
    let said: Said = serde_json::from_value(result["points"].clone()).map_err(|e| anyhow!("Its result doesn't say what it has for these moments: {e}"))?;
    let profile: Profile = serde_json::from_value(ctx["profile"].clone())?;
    let times: Vec<(i64, i64)> = serde_json::from_value(ctx["points"].clone())?;
    ensure!(said.profile == profile, "It used another profile than the one it was asked for");
    ensure!(plugins::plain_name(&said.file), "Its result named no file in its folder");
    ensure!(said.count <= times.len() && said.items.iter().map(|i| (i.id.as_str(), i.us)).eq(times.iter().map(|(id, us)| (id.to_string(), *us)).collect::<Vec<_>>().iter().map(|(id, us)| (id.as_str(), *us))), "Its result isn't about the moments it was asked for");
    let file = dir.join(&said.file);
    let size = std::fs::symlink_metadata(&file).ok().filter(|m| m.is_file()).ok_or_else(|| anyhow!("The file {} it named isn't there", said.file))?.len();
    ensure!(size == (said.count * profile.dims) as u64, "Its file has another size than its vectors take");
    let bytes = std::fs::read(&file)?;
    ensure!(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>() == said.sha256, "Its file isn't what it says it is");
    let mut rows = HashSet::new();
    let mut all = vec![];
    for ((id, _), i) in times.iter().zip(&said.items) {
        all.push((id, match (i.row, &i.error, i.time_base) {
            (Some(r), None, Some(base)) => {
                ensure!(r < said.count && rows.insert(r), "Its result names a vector twice, or one that isn't there");
                let v = &bytes[r * profile.dims..(r + 1) * profile.dims];
                ensure!(visual::length(v) > 0.0 && base.0 > 0 && base.1 > 0, "A vector or its time makes no sense");
                Ok((i64::try_from(visual::time_us(i.pts, base, i.start_us)).context("A time makes no sense")?.max(0), v))
            }
            (None, Some(e), _) => Err(e.chars().take(200).collect::<String>()),
            _ => return Err(anyhow!("A moment needs a vector and its time, or an error")),
        }));
    }
    ensure!(rows.len() == said.count, "Its file has vectors that belong to nothing");
    a.db.write(|c| {
        let v = visual::still(c, scene, ctx["file"].as_str().unwrap_or_default())?;
        let mut q = c.prepare_cached("UPDATE visual_points SET found_us=?2,vector=?3,problem=?4 WHERE id=?1 AND size=?5 AND mtime_ns=?6")?;
        for (id, r) in &all {
            let (at, vector, problem) = match r { Ok((at, v)) => (Some(*at), Some(*v), None), Err(e) => (None, None, Some(e)) };
            q.execute(params![id, at, vector, problem, v.bytes() as i64, v.mtime_ns])?;
        }
        // More than go in one job, or asked for meanwhile.
        if c.prepare_cached("SELECT 1 FROM visual_points p JOIN visual_points me ON me.id=?1 WHERE p.profile_id=me.profile_id AND p.file_id=me.file_id AND p.vector IS NULL AND p.problem IS NULL")?.exists([times.first().map(|t| t.0)])? { add(c, scene, &ctx["options"])?; }
        Ok(())
    })
}
fn add(c: &Connection, scene: i64, options: &Value) -> Result<()> { work::add(c, &work::NewJob { kind: "plugin", item: scene, options: options.clone(), priority: PRIORITY, delay_s: 0 }).map(drop) }

/// How many there are, which changes when more come. None if the plugin of these vectors doesn't make them.
pub fn made(a: &App, profile: i64) -> Result<Option<i64>> {
    if maker(a, profile)?.is_none() { return Ok(None) }
    a.db.read(|c| Ok(Some(c.prepare_cached("SELECT count(*) FROM visual_points WHERE profile_id=?1 AND vector IS NOT NULL")?.query_row([profile], |r| r.get(0))?)))
}
fn maker(a: &App, profile: i64) -> Result<Option<Manifest>> {
    let Some((_, plugin, p)) = a.db.read(visual::profiles)?.into_iter().find(|p| p.0 == profile) else { return Ok(None) };
    Ok(plugins::working(a, &plugin, KIND)?.map(|w| w.0).filter(|m| m.points && m.profile.as_ref() == Some(&p)))
}

/// The vectors at these moments, and asks for the ones there aren't yet. In the order of `times`, with nothing for a scene that
/// this person can't see or that has no video. Without `make` it asks for none, so that only looking doesn't bring back work
/// that someone stopped.
pub fn asked(a: &App, who: &Who, profile: i64, times: &[(i64, f64)], make: bool) -> Result<Value> {
    use base64::Engine;
    let Some(m) = maker(a, profile)? else { return Ok(json!({"offered": false, "frames": vec![Value::Null; times.len()], "pending": 0})) };
    let mut videos: HashMap<i64, Option<(Video, Option<Value>, bool)>> = HashMap::new();
    let place = visual_many::places(a, &m.id)?;
    a.db.read(|c| {
        for (s, _) in times {
            if videos.contains_key(s) { continue }
            let v = if a.index.can_see(&who.viewer, *s) { found::video(c, *s)? } else { None };
            videos.insert(*s, match v {
                None => None,
                Some(v) => {
                    let options = place.options(&m.id, visual::SPACING, &v).map(|mut o| { o["points"] = json!(true); o });
                    let failed = match &options { Some(o) => c.prepare_cached("SELECT 1 FROM jobs WHERE kind='plugin' AND item=?1 AND options=?2 AND state='failed'")?.exists(params![s, o.to_string()])?, None => false };
                    Some((v, options, failed))
                }
            });
        }
        Ok(())
    })?;
    let mut frames = Vec::with_capacity(times.len());
    let (mut missing, mut pending) = (vec![], 0);
    a.db.read(|c| {
        let mut q = c.prepare_cached("SELECT found_us,vector,problem FROM visual_points WHERE profile_id=?1 AND file_id=?2 AND us=?3 AND size=?4 AND mtime_ns=?5")?;
        for (s, at) in times {
            let Some((v, options, failed)) = &videos[s] else { frames.push(Value::Null); continue };
            let row: Option<(Option<i64>, Option<Vec<u8>>, Option<String>)> = q.query_row(params![profile, v.file, micros(*at), v.bytes() as i64, v.mtime_ns], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
            frames.push(match (row, options) {
                (Some((Some(us), Some(v), _)), _) => json!({"seconds": us as f64 / 1e6, "vector": base64::engine::general_purpose::STANDARD.encode(v)}),
                (Some((_, _, Some(p))), _) => json!({"problem": p}),
                (_, None) => json!({"problem": "No machine of the plugin reads this video from a folder of its own"}),
                _ if *failed => json!({"problem": "The plugin couldn't look at this video"}),
                _ if !make => Value::Null,
                _ => { missing.push((*s, micros(*at))); pending += 1; json!({"pending": true}) }
            });
        }
        Ok(())
    })?;
    if !missing.is_empty() {
        a.db.write(|c| {
            let there: i64 = c.query_row("SELECT count(*) FROM visual_points", [], |r| r.get(0))?;
            ensure!(there + missing.len() as i64 <= MOST, "There are too many vectors of single moments already");
            // One of the file as it was before is made again.
            let mut q = c.prepare_cached("INSERT INTO visual_points(profile_id,file_id,size,mtime_ns,us) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(profile_id,file_id,us) DO UPDATE SET size=excluded.size,mtime_ns=excluded.mtime_ns,found_us=NULL,vector=NULL,problem=NULL WHERE size<>excluded.size OR mtime_ns<>excluded.mtime_ns")?;
            for (s, us) in &missing { if let Some((v, ..)) = &videos[s] { q.execute(params![profile, v.file, v.bytes() as i64, v.mtime_ns, us])?; } }
            // Also again when they were wanted before: stopping a run takes its jobs away.
            for s in missing.iter().map(|m| m.0).collect::<HashSet<_>>() { if let Some((_, Some(o), _)) = &videos[&s] { add(c, s, o)?; } }
            Ok(())
        })?;
        a.work.changed();
    }
    Ok(json!({"offered": true, "frames": frames, "pending": pending}))
}
