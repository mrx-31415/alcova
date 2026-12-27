//! The found moments a plugin isn't sure of, across scenes, for going through them one at a time.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::found::{self, FoundMoment};
use crate::problem::{Json, Query, R};
use crate::results::WordCount;
use crate::scenes::{Card, Ref, cards};
use crate::App;
use axum::extract::State;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

#[derive(Deserialize, IntoParams)]
struct Asked { /** Only this word of the plugin */ #[serde(default)] label: Option<String>, /** Only in this scene */ #[serde(default)] scene: Option<i64>, #[serde(default)] offset: usize, /** At most 60 */ #[serde(default = "part")] #[param(maximum = 60, default = 24)] limit: usize }
fn part() -> usize { 24 }
#[derive(Serialize, ToSchema)]
struct UnsureMoment { scene: Card, moment: FoundMoment }
#[derive(Serialize, ToSchema, Default)]
struct Unsure { /** The plugin that found them */ plugin: Option<String>, /** How many fit what was asked for */ total: usize, /** All words with some, in the order of the list, whichever word was asked for */ words: Vec<WordCount>, moments: Vec<UnsureMoment> }

/// Found moments that wait and that the plugin is less than half sure of, all of one word after each other
#[utoipa::path(get, path = "/moments/found/unsure", tag = "Moments", params(Asked), responses((status = 200, body = Unsure)))]
async fn unsure(State(a): S, who: Who, Query(q): Query<Asked>) -> R<Json<Unsure>> {
    who.must_edit()?;
    blocking(move || {
        let Some((plugin, name, _)) = found::finder(&a)? else { return Ok(Json(Unsure::default())) };
        a.db.read(|c| {
            // Only what was found in the file that is there now, as on the scene's own page.
            let all: Vec<(i64, i64, String)> = c.prepare_cached("SELECT f.id,f.scene_id,f.label FROM plugin_found f JOIN plugin_looks k ON k.scene_id=f.scene_id AND k.plugin=f.plugin JOIN scenes s ON s.id=f.scene_id JOIN files v ON v.id=s.file_id
                WHERE f.plugin=?1 AND f.state='open' AND f.sure<?2 AND (?3 IS NULL OR f.scene_id=?3) AND v.missing_since IS NULL AND k.file='file'||v.id||'x'||v.size||'x'||v.mtime_ns ORDER BY k.at DESC,f.scene_id DESC,f.seconds,f.id")?
                .query_map(params![plugin, found::SURE, q.scene], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
            let seen: HashSet<i64> = a.index.seen(&who.viewer, all.iter().map(|x| x.1).collect::<HashSet<_>>().into_iter().collect()).into_iter().collect();
            let mut waits: HashMap<&str, usize> = HashMap::new();
            for (_, s, l) in &all { if seen.contains(s) { *waits.entry(l).or_default() += 1; } }
            // By how often it was found at all: that stays the same while they are answered, so the order does too.
            let mut order: Vec<(i64, String)> = c.prepare_cached("SELECT count(*),label FROM plugin_found WHERE plugin=?1 GROUP BY label")?.query_map([&plugin], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            order.sort_unstable_by(|x, y| y.0.cmp(&x.0).then_with(|| x.1.cmp(&y.1)));
            let mut out = Unsure { plugin: Some(name), ..Default::default() };
            for (_, label) in &order {
                let Some(&n) = waits.get(label.as_str()) else { continue };
                let tag: Option<i64> = c.prepare_cached("SELECT tag_id FROM plugin_labels WHERE plugin=?1 AND label=?2")?.query_row([&plugin, label], |r| r.get(0)).optional()?.flatten();
                out.words.push(WordCount { tag: tag.and_then(|t| Some(Ref { id: t, name: a.index.name(c, &who.viewer, "tags", t)? })), label: label.clone(), n });
            }
            let place: HashMap<&str, usize> = order.iter().enumerate().map(|(i, o)| (o.1.as_str(), i)).collect();
            let mut fits: Vec<&(i64, i64, String)> = all.iter().filter(|x| seen.contains(&x.1) && q.label.as_ref().is_none_or(|l| *l == x.2)).collect();
            fits.sort_by_key(|x| place.get(x.2.as_str()));
            out.total = fits.len();
            for (id, scene, _) in fits.into_iter().skip(q.offset).take(q.limit.min(60)) {
                let (m, tag, more) = c.prepare_cached("SELECT f.id,f.seconds,f.end_seconds,f.label,f.sure,l.tag_id,f.more FROM plugin_found f LEFT JOIN plugin_labels l ON l.plugin=f.plugin AND l.label=f.label WHERE f.id=?1")?
                    .query_row([id], |r| Ok((FoundMoment { id: r.get(0)?, seconds: r.get(1)?, end: r.get(2)?, label: r.get(3)?, sure: r.get(4)?, tag: None, more: vec![] }, r.get::<_, Option<i64>>(5)?, r.get::<_, String>(6)?)))?;
                let Some(card) = cards(&a, c, &who, &[*scene])?.pop() else { continue };
                out.moments.push(UnsureMoment { scene: card, moment: found::with_tags(&a, c, &who, &plugin, m, tag, &more)? });
            }
            Ok(Json(out))
        })
    }).await
}

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(unsure)) }
