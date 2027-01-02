//! Tracks: what a plugin saw over a whole video, as named rows of blocks and scores below the player, and from them where
//! to skip to. They come with the moments a plugin finds, belong to the scene, and are read apart from its page.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::problem::{Json, Path, Problem, R};
use crate::scenes::Ref;
use crate::{App, found};
use anyhow::{Result, anyhow, ensure};
use axum::extract::State;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

/// The most rows, blocks in a row, and scores in all. That is 60 rows of a five-hour video with a score every ten seconds.
const ROWS: usize = 60;
const BLOCKS: usize = 500;
const SCORES: usize = 108_000;
/// An intro shorter than this isn't worth a button.
const SHORT: f64 = 5.0;
/// One arrives this long before it, which is a smoother way in.
const LEAD: f64 = 3.0;

/// One row, as a plugin says it and as it is kept.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub label: String,
    #[serde(default)] pub blocks: Vec<(f64, f64)>,
    /// From 0 to 100 every `spacing` seconds from the start, or -1 where it couldn't tell
    #[serde(default)] pub scores: Vec<i8>,
    /// When it is first clearly seen
    #[serde(default)] pub first: Option<f64>,
    /// Whether this counts as the start of the video, unless a person chose otherwise
    #[serde(default)] pub start: bool,
    /// Its colour, as `#rrggbb`
    #[serde(default, skip_serializing_if = "Option::is_none")] pub color: Option<String>,
    /// Something seen beside what happens, such as clothes. Between its blocks it may be there as well
    #[serde(default, skip_serializing_if = "std::ops::Not::not")] pub detail: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Said {
    pub spacing: f64, pub rows: Vec<Row>,
    /// How far into the video it has looked, while it still does. A result has none
    #[serde(default, skip_serializing_if = "Option::is_none")] pub upto: Option<f64>,
}

/// The tracks in a plugin's result, if it has any and all of them keep to the rules.
pub fn check(result: &Value, length: f64) -> Result<Option<Said>> {
    let Some(v) = result.get("tracks").filter(|v| !v.is_null()) else { return Ok(None) };
    let mut t: Said = serde_json::from_value(v.clone()).map_err(|e| anyhow!("Its tracks aren't tracks: {e}"))?;
    ensure!((1.0..=600.0).contains(&t.spacing), "Its tracks need 1 to 600 seconds between scores");
    ensure!(t.rows.len() <= ROWS, "It has {} tracks, more than {ROWS}", t.rows.len());
    ensure!(t.rows.iter().map(|r| r.scores.len()).sum::<usize>() <= SCORES, "Its tracks have more than {SCORES} scores");
    let within = |t: f64| t.is_finite() && (0.0..=length + 0.5).contains(&t);
    ensure!(t.upto.is_none_or(within), "Its tracks go up to after the video");
    let mut labels = std::collections::HashSet::new();
    for r in &mut t.rows {
        r.label = found::label(&r.label)?;
        ensure!(labels.insert(r.label.clone()), "It has two tracks called {}", r.label);
        ensure!(r.blocks.len() <= BLOCKS, "A track has more than {BLOCKS} blocks");
        ensure!(r.blocks.iter().all(|&(a, b)| within(a) && within(b) && a < b) && r.blocks.windows(2).all(|w| w[0].1 <= w[1].0), "The blocks of {} must be within the video, in order and apart", r.label);
        ensure!(r.scores.iter().all(|s| (-1..=100).contains(s)), "The scores of {} must be from 0 to 100", r.label);
        ensure!(r.scores.len().saturating_sub(1) as f64 * t.spacing <= length + 0.5, "The scores of {} go on after the video", r.label);
        ensure!(r.color.as_ref().is_none_or(|c| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())), "The color of {} isn't like #ff8800", r.label);
        ensure!(r.first.is_none_or(within), "{} starts outside the video", r.label);
    }
    Ok(Some(t))
}
/// What a job saw so far, for whoever has the scene's page open. It is only in memory, and gone when the job ends. One
/// that breaks the rules is left out, and the job goes on.
pub fn so_far(a: &App, job: i64, scene: i64, said: &Value) {
    let read = || -> Result<Option<Said>> {
        let Some(v) = a.db.read(|c| found::video(c, scene))? else { return Ok(None) };
        check(&serde_json::json!({"tracks": said}), v.length)
    };
    match read() {
        Ok(Some(t)) if t.upto.is_some() => if let Some(n) = a.work.now.lock().unwrap().get_mut(&job) { n.tracks = Some(Arc::new(t)) },
        Ok(_) => {}
        Err(e) => tracing::info!("what a plugin saw so far wasn't used: {e:#}"),
    }
}
/// Keeps them instead of the ones before. A plugin that has none now leaves none.
pub fn keep(c: &rusqlite::Connection, plugin: &str, scene: i64, file: &str, tracks: Option<&Said>) -> Result<()> {
    match tracks.filter(|t| !t.rows.is_empty()) {
        Some(t) => {
            let t = &Said { upto: None, ..t.clone() };
            for r in &t.rows { found::tag_of(c, plugin, &r.label)?; }
            c.prepare_cached("INSERT OR REPLACE INTO plugin_tracks VALUES(?1,?2,?3,?4)")?.execute(params![scene, plugin, file, serde_json::to_string(t)?])?;
        }
        None => { c.prepare_cached("DELETE FROM plugin_tracks WHERE scene_id=?1 AND plugin=?2")?.execute(params![scene, plugin])?; }
    }
    Ok(())
}

/// One line for the whole video, as `lib/acts.ts` makes it for the scene's page: the row there is most of at each time.
/// It stays with a row while that lasts, and goes to another once that one was surer for half a minute.
pub fn mostly(t: &Said, length: f64) -> Vec<(usize, f64, f64)> {
    let mut out: Vec<(usize, f64, f64)> = vec![];
    let step = t.spacing;
    if step <= 0.0 { return out }
    let need = ((length / 20.0).min(30.0) / step).round().max(1.0) as usize;
    // In the order they come, as on the scene's page: that decides between two that are as sure.
    let mut order: Vec<usize> = (0..t.rows.len()).filter(|&k| !t.rows[k].detail).collect();
    order.sort_by(|&x, &y| { let f = |k: usize| t.rows[k].first.or(t.rows[k].blocks.first().map(|b| b.0)).unwrap_or(f64::MAX); f(x).total_cmp(&f(y)) });
    let on = |r: &Row, t: f64| r.blocks.iter().any(|&(a, b)| t >= a && t < b);
    let score = |r: &Row, i: usize| r.scores.get(i.min(r.scores.len().saturating_sub(1))).copied().unwrap_or(-1);
    let (mut now, mut rival, mut since, mut lead) = (None, None, 0.0, 0);
    for i in 0.. {
        let at = i as f64 * step;
        if at >= length { break }
        let mid = length.min(at + step / 2.0);
        let mut best: Option<usize> = None;
        for &k in &order { let r = &t.rows[k]; if on(r, mid) && best.is_none_or(|b| score(r, i) > score(&t.rows[b], i)) { best = Some(k); } }
        let Some(b) = best else { now = None; rival = None; continue };
        let mut from = at;
        match now {
            Some(n) if on(&t.rows[n], mid) => {
                if b == n { rival = None } else {
                    if rival != Some(b) { rival = Some(b); since = at; lead = 0; }
                    lead += 1;
                    if lead >= need {
                        now = Some(b); rival = None; from = since;
                        if let Some(l) = out.last_mut() { l.2 = l.2.min(from); if l.2 <= l.1 { out.pop(); } }
                    }
                }
            }
            _ => { now = Some(b); rival = None; }
        }
        let (row, to) = (now.unwrap_or(b), length.min(at + step));
        match out.last_mut() { Some(l) if l.0 == row && l.2 >= from => l.2 = to, _ => out.push((row, from, to)) }
    }
    out
}

#[derive(Serialize, ToSchema)]
struct Track {
    /** The plugin's own word for it */ label: String, /** The tag it stands for */ tag: Option<Ref>,
    /** Start and end of each stretch, in seconds */ blocks: Vec<(f64, f64)>,
    /** From 0 to 100 every `spacing` seconds from the start, or -1 where it couldn't tell */ scores: Vec<i8>,
    /** When it is first clearly seen */ first: Option<f64>, /** Whether you skip to it */ skip_to: bool,
    /** Its colour, as `#rrggbb` */ color: Option<String>,
    /** Something seen beside what happens, such as clothes. Between its blocks it may be there as well */ detail: bool,
}
#[derive(Serialize, ToSchema)]
struct Tracks {
    /** The plugin they are from. None while no such plugin is on */ plugin: Option<String>, /** Seconds between two scores */ spacing: f64,
    /** Where to skip the intro to, if it has one: a little before it ends */ skip: Option<f64>, /** Someone said where it ends, or that it has none */ by_hand: bool, rows: Vec<Track>,
    /** How far into the video it has looked, while it is looking and shows what it has. Then `skip` is none */ upto: Option<f64>,
}
/// What a plugin saw over a scene's video, and where its intro ends
///
/// Which tracks count as the start is the person's own setting `skip_to`, a list of labels. Without it, the plugin's own choice counts.
#[utoipa::path(get, path = "/scenes/{id}/tracks", tag = "Moments", params(("id" = i64, Path)), responses((status = 200, body = Tracks)))]
async fn tracks(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<Tracks>> {
    blocking(move || {
        if !a.index.can_see(&who.viewer, id) { return Err(Problem::not_found().into()); }
        let mut t = Tracks { plugin: None, spacing: 0.0, skip: None, by_hand: false, rows: vec![], upto: None };
        let Some((plugin, name, _)) = found::finder(&a)? else { return Ok(Json(t)) };
        t.plugin = Some(name);
        // What it sees right now goes before what it saw the last time.
        let live = a.work.now.lock().unwrap().values().find(|n| n.kind == "plugin" && n.item == id && n.tracks.is_some()).and_then(|n| n.tracks.clone());
        let read = a.db.read(|c| {
            let Some(v) = found::video(c, id)? else { return Ok(None) };
            let said: Said = match &live {
                Some(t) => t.as_ref().clone(),
                None => { let Some(data): Option<String> = c.prepare_cached("SELECT data FROM plugin_tracks WHERE scene_id=?1 AND plugin=?2 AND file=?3")?.query_row(params![id, plugin, v.id], |r| r.get(0)).optional()? else { return Ok(None) }; serde_json::from_str(&data)? }
            };
            let own: Option<String> = c.prepare_cached("SELECT settings->'$.skip_to' FROM profiles WHERE id=?1")?.query_row([who.profile], |r| r.get(0))?;
            let mut tags = std::collections::HashMap::new();
            for r in c.prepare_cached("SELECT label,tag_id FROM plugin_labels WHERE plugin=?1 AND tag_id IS NOT NULL")?.query_map([&plugin], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
                let (label, tag) = r?;
                if let Some(name) = a.index.name(c, &who.viewer, "tags", tag) { tags.insert(label, Ref { id: tag, name }); }
            }
            let hand: Option<f64> = c.prepare_cached("SELECT intro FROM scenes WHERE id=?1")?.query_row([id], |r| r.get(0))?;
            Ok(Some((said, own, tags, hand)))
        })?;
        let Some((said, own, mut tags, hand)) = read else { return Ok(Json(t)) };
        // Whatever a client wrote there: anything but a list of words is as if nothing was chosen.
        let own: Option<Vec<String>> = own.and_then(|o| serde_json::from_str(&o).ok());
        t.spacing = said.spacing; t.upto = said.upto;
        t.rows = said.rows.into_iter().map(|r| Track { skip_to: own.as_ref().map_or(r.start, |o| o.contains(&r.label)), tag: tags.remove(&r.label), first: r.first.or(r.blocks.first().map(|b| b.0)), label: r.label, color: r.color, detail: r.detail, blocks: r.blocks, scores: r.scores }).collect();
        t.by_hand = hand.is_some();
        if t.upto.is_none() {
            t.skip = match hand {
                Some(h) => (h > 0.0).then_some(h),
                None => t.rows.iter().filter(|r| r.skip_to).filter_map(|r| r.first).min_by(f64::total_cmp).filter(|&s| s >= SHORT).map(|s| s - LEAD),
            };
        }
        Ok(Json(t))
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct Intro { /** Where it ends, in seconds. 0 is no intro, and `null` leaves it to the plugin again */ seconds: Option<f64> }
/// Say where a scene's intro ends, for everyone. That stays when a plugin looks again
#[utoipa::path(put, path = "/scenes/{id}/intro", tag = "Moments", params(("id" = i64, Path)), request_body(content = Intro, example = json!({"seconds": 95.5})), responses((status = 204)))]
async fn set_intro(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<Intro>) -> R<axum::http::StatusCode> {
    who.must_edit()?;
    blocking(move || {
        if !a.index.can_see(&who.viewer, id) { return Err(Problem::not_found().into()); }
        let length: Option<f64> = a.db.read(|c| Ok(c.query_row("SELECT f.duration FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id=?1", [id], |r| r.get(0)).optional()?.flatten()))?;
        if b.seconds.is_some_and(|s| !s.is_finite() || s < 0.0 || length.is_some_and(|l| s >= l)) { return Err(Problem::field("seconds", "within the scene").into()); }
        a.db.write(|c| Ok(c.execute("UPDATE scenes SET intro=?2 WHERE id=?1", params![id, b.seconds])?))?;
        Ok(axum::http::StatusCode::NO_CONTENT)
    }).await
}
#[derive(Serialize, ToSchema)]
struct Word { /** The plugin's own word */ label: String, /** The tag it stands for */ tag: Option<Ref> }
/// The words the plugin that finds moments has used so far, to choose which of them end the intro
#[utoipa::path(get, path = "/moments/words", tag = "Moments", responses((status = 200, body = Vec<Word>)))]
async fn words(State(a): S, who: Who) -> R<Json<Vec<Word>>> {
    blocking(move || {
        let Some((plugin, ..)) = found::finder(&a)? else { return Ok(Json(vec![])) };
        Ok(Json(a.db.read(|c| {
            let all: Vec<(String, Option<i64>)> = c.prepare_cached("SELECT label,tag_id FROM plugin_labels WHERE plugin=?1 ORDER BY label COLLATE NOCASE")?.query_map([&plugin], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            // One whose tag is only on what someone can't see isn't named.
            all.into_iter().filter_map(|(label, t)| match t { None => Some(Ok(Word { label, tag: None })), Some(t) => a.index.name(c, &who.viewer, "tags", t).map(|name| Ok(Word { label, tag: Some(Ref { id: t, name }) })) }).collect()
        })?))
    }).await
}

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(tracks)).routes(routes!(set_intro)).routes(routes!(words)) }
