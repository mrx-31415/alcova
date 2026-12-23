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
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Said { pub spacing: f64, pub rows: Vec<Row> }

/// The tracks in a plugin's result, if it has any and all of them keep to the rules.
pub fn check(result: &Value, length: f64) -> Result<Option<Said>> {
    let Some(v) = result.get("tracks").filter(|v| !v.is_null()) else { return Ok(None) };
    let mut t: Said = serde_json::from_value(v.clone()).map_err(|e| anyhow!("Its tracks aren't tracks: {e}"))?;
    ensure!((1.0..=600.0).contains(&t.spacing), "Its tracks need 1 to 600 seconds between scores");
    ensure!(t.rows.len() <= ROWS, "It has {} tracks, more than {ROWS}", t.rows.len());
    ensure!(t.rows.iter().map(|r| r.scores.len()).sum::<usize>() <= SCORES, "Its tracks have more than {SCORES} scores");
    let within = |t: f64| t.is_finite() && (0.0..=length + 0.5).contains(&t);
    let mut labels = std::collections::HashSet::new();
    for r in &mut t.rows {
        r.label = found::label(&r.label)?;
        ensure!(labels.insert(r.label.clone()), "It has two tracks called {}", r.label);
        ensure!(r.blocks.len() <= BLOCKS, "A track has more than {BLOCKS} blocks");
        ensure!(r.blocks.iter().all(|&(a, b)| within(a) && within(b) && a < b) && r.blocks.windows(2).all(|w| w[0].1 <= w[1].0), "The blocks of {} must be within the video, in order and apart", r.label);
        ensure!(r.scores.iter().all(|s| (-1..=100).contains(s)), "The scores of {} must be from 0 to 100", r.label);
        ensure!(r.scores.len().saturating_sub(1) as f64 * t.spacing <= length + 0.5, "The scores of {} go on after the video", r.label);
        ensure!(r.first.is_none_or(within), "{} starts outside the video", r.label);
    }
    Ok(Some(t))
}
/// Keeps them instead of the ones before. A plugin that has none now leaves none.
pub fn keep(c: &rusqlite::Connection, plugin: &str, scene: i64, file: &str, tracks: Option<&Said>) -> Result<()> {
    match tracks.filter(|t| !t.rows.is_empty()) {
        Some(t) => {
            for r in &t.rows { found::tag_of(c, plugin, &r.label)?; }
            c.prepare_cached("INSERT OR REPLACE INTO plugin_tracks VALUES(?1,?2,?3,?4)")?.execute(params![scene, plugin, file, serde_json::to_string(t)?])?;
        }
        None => { c.prepare_cached("DELETE FROM plugin_tracks WHERE scene_id=?1 AND plugin=?2")?.execute(params![scene, plugin])?; }
    }
    Ok(())
}

#[derive(Serialize, ToSchema)]
struct Track {
    /** The plugin's own word for it */ label: String, /** The tag it stands for */ tag: Option<Ref>,
    /** Start and end of each stretch, in seconds */ blocks: Vec<(f64, f64)>,
    /** From 0 to 100 every `spacing` seconds from the start, or -1 where it couldn't tell */ scores: Vec<i8>,
    /** When it is first clearly seen */ first: Option<f64>, /** Whether you skip to it */ skip_to: bool,
}
#[derive(Serialize, ToSchema)]
struct Tracks {
    /** The plugin they are from. None while no such plugin is on */ plugin: Option<String>, /** Seconds between two scores */ spacing: f64,
    /** Where the intro ends, if it has one */ skip: Option<f64>, rows: Vec<Track>,
}
/// What a plugin saw over a scene's video, and where its intro ends
///
/// Which tracks count as the start is the person's own setting `skip_to`, a list of labels. Without it, the plugin's own choice counts.
#[utoipa::path(get, path = "/scenes/{id}/tracks", tag = "Moments", params(("id" = i64, Path)), responses((status = 200, body = Tracks)))]
async fn tracks(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<Tracks>> {
    blocking(move || {
        if !a.index.can_see(&who.viewer, id) { return Err(Problem::not_found().into()); }
        let mut t = Tracks { plugin: None, spacing: 0.0, skip: None, rows: vec![] };
        let Some((plugin, name, _)) = found::finder(&a)? else { return Ok(Json(t)) };
        t.plugin = Some(name);
        let read = a.db.read(|c| {
            let Some(v) = found::video(c, id)? else { return Ok(None) };
            let Some(data): Option<String> = c.prepare_cached("SELECT data FROM plugin_tracks WHERE scene_id=?1 AND plugin=?2 AND file=?3")?.query_row(params![id, plugin, v.id], |r| r.get(0)).optional()? else { return Ok(None) };
            let own: Option<String> = c.prepare_cached("SELECT settings->'$.skip_to' FROM people WHERE id=?1")?.query_row([who.id], |r| r.get(0))?;
            let mut tags = std::collections::HashMap::new();
            for r in c.prepare_cached("SELECT label,tag_id FROM plugin_labels WHERE plugin=?1 AND tag_id IS NOT NULL")?.query_map([&plugin], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
                let (label, tag) = r?;
                if let Some(name) = a.index.name(c, &who.viewer, "tags", tag) { tags.insert(label, Ref { id: tag, name }); }
            }
            Ok(Some((data, own, tags)))
        })?;
        let Some((data, own, mut tags)) = read else { return Ok(Json(t)) };
        let said: Said = serde_json::from_str(&data)?;
        // Whatever a client wrote there: anything but a list of words is as if nothing was chosen.
        let own: Option<Vec<String>> = own.and_then(|o| serde_json::from_str(&o).ok());
        t.spacing = said.spacing;
        t.rows = said.rows.into_iter().map(|r| Track { skip_to: own.as_ref().map_or(r.start, |o| o.contains(&r.label)), tag: tags.remove(&r.label), first: r.first.or(r.blocks.first().map(|b| b.0)), label: r.label, blocks: r.blocks, scores: r.scores }).collect();
        t.skip = t.rows.iter().filter(|r| r.skip_to).filter_map(|r| r.first).min_by(f64::total_cmp).filter(|&s| s >= SHORT);
        Ok(Json(t))
    }).await
}

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(tracks)) }
