//! Results: every scene the plugin that finds moments went through, with what is on when, what came of it, and what waits.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::problem::{Json, R};
use crate::scenes::{Card, Ref, cards};
use crate::{App, found, tracks};
use axum::extract::{Query, State};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

#[derive(Deserialize, ToSchema, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
enum Show { #[default] All, /** Something waits for an answer */ Waiting, /** Something was added */ Added, /** It found nothing */ Nothing, /** It didn't work the last time */ Failed }
#[derive(Deserialize, IntoParams)]
struct Asked { #[serde(default)] #[param(inline)] show: Show, /** Only scenes with this word of the plugin, unless someone said no to it there */ #[serde(default)] label: Option<String>, #[serde(default)] offset: usize, /** At most 60 */ #[serde(default = "part")] limit: usize }
fn part() -> usize { 24 }

#[derive(Serialize, ToSchema, Default, Clone, Copy)]
struct Outcome { /** Waiting for an answer */ open: usize, added: usize, refused: usize }
impl Outcome {
    fn count(&mut self, state: &str, n: usize) { match state { "open" => self.open += n, "added" => self.added += n, _ => self.refused += n } }
    fn all(&self) -> usize { self.open + self.added + self.refused }
}
/// How many scenes each choice of `show` has.
#[derive(Serialize, ToSchema, Default)]
struct ScenesBy { all: usize, waiting: usize, added: usize, nothing: usize, failed: usize }
/// A word of the plugin, and in how many scenes or how often it is.
#[derive(Serialize, ToSchema)]
pub struct WordCount { pub label: String, /** The tag it stands for */ pub tag: Option<Ref>, pub n: usize }
/// A stretch of a scene's line.
#[derive(Serialize, ToSchema)]
struct Stretch { from: f64, to: f64, /** The tag's name, or the plugin's word */ name: String, color: Option<String> }
#[derive(Serialize, ToSchema)]
struct SceneResult {
    scene: Card, /** When it last looked */ at: Option<i64>, /** Why it didn't work the last time */ error: Option<String>,
    moments: Outcome, tags: Outcome, /** What it found, most often first */ words: Vec<WordCount>, /** What there is most of at each time */ line: Vec<Stretch>,
    /** The moments that wait and that it is sure of, to add all of them */ sure: Vec<i64>, /** The others that wait */ unsure: Vec<i64>,
    /** The tags that wait and that it is sure of */ sure_tags: Vec<String>, /** The others that wait */ unsure_tags: Vec<String>,
    /** The last run that added something here, for `/runs/{id}/undo` */ run: Option<i64>,
}
#[derive(Serialize, ToSchema)]
struct Results { plugin: Option<String>, scenes: ScenesBy, moments: Outcome, tags: Outcome, /** Moments that wait and that it isn't sure of, for `/moments/found/unsure` */ unsure: usize, /** The words there are, those in most scenes first */ words: Vec<WordCount>, /** Scenes that fit what was asked for */ total: usize, items: Vec<SceneResult> }

#[derive(Default)]
struct Of { at: Option<i64>, error: Option<String>, moments: Outcome, tags: Outcome, words: BTreeMap<String, usize> }
impl Of {
    fn is(&self, s: Show) -> bool {
        match s { Show::All => true, Show::Waiting => self.moments.open + self.tags.open > 0, Show::Added => self.moments.added + self.tags.added > 0, Show::Nothing => self.at.is_some() && self.error.is_none() && self.moments.all() + self.tags.all() == 0, Show::Failed => self.error.is_some() }
    }
}

/// Every scene the plugin that finds moments went through, those it looked at last first, with what came of it
#[utoipa::path(get, path = "/moments/results", tag = "Moments", params(Asked), responses((status = 200, body = Results)))]
async fn results(State(a): S, who: Who, Query(q): Query<Asked>) -> R<Json<Results>> {
    who.must_edit()?;
    blocking(move || {
        let mut out = Results { plugin: None, scenes: ScenesBy::default(), moments: Outcome::default(), tags: Outcome::default(), unsure: 0, words: vec![], total: 0, items: vec![] };
        let Some((plugin, name, _)) = found::finder(&a)? else { return Ok(Json(out)) };
        out.plugin = Some(name);
        a.db.read(|c| {
            let mut all: HashMap<i64, Of> = HashMap::new();
            let mut rows = c.prepare_cached("SELECT scene_id,at FROM plugin_looks WHERE plugin=?1")?;
            for r in rows.query_map([&plugin], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?)))? { let (s, at) = r?; all.entry(s).or_default().at = Some(at); }
            let mut rows = c.prepare_cached("SELECT item,coalesce(error,'') FROM jobs WHERE kind='plugin' AND state='failed' AND options=?1")?;
            for r in rows.query_map([found::options(&plugin).to_string()], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?)))? { let (s, e) = r?; all.entry(s).or_default().error = Some(e); }
            let mut rows = c.prepare_cached("SELECT scene_id,label,state,count(*),1 FROM plugin_found WHERE plugin=?1 GROUP BY 1,2,3 UNION ALL SELECT scene_id,label,state,1,0 FROM plugin_scene_tags WHERE plugin=?1")?;
            let mut rows = rows.query([&plugin])?;
            while let Some(r) = rows.next()? {
                // What was found in a scene it didn't finish with again still counts.
                let (o, state, n) = (all.entry(r.get(0)?).or_default(), r.get_ref(2)?.as_str()?.to_owned(), r.get::<_, i64>(3)? as usize);
                if r.get(4)? { o.moments.count(&state, n) } else { o.tags.count(&state, n) }
                if state != "refused" { *o.words.entry(r.get(1)?).or_default() += n; }
            }
            let mut order: Vec<(i64, i64)> = all.iter().map(|(s, o)| (o.at.unwrap_or(i64::MAX), *s)).collect();
            order.sort_unstable_by(|x, y| y.cmp(x));
            let seen = a.index.seen(&who.viewer, order.into_iter().map(|x| x.1).collect());
            let mut names: HashMap<String, Option<Ref>> = HashMap::new();
            for r in c.prepare_cached("SELECT label,tag_id FROM plugin_labels WHERE plugin=?1")?.query_map([&plugin], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?)))? {
                let (label, tag) = r?;
                names.insert(label, tag.and_then(|t| Some(Ref { id: t, name: a.index.name(c, &who.viewer, "tags", t)? })));
            }
            let named = |l: &str| names.get(l).and_then(|t| t.as_ref()).map(|t| Ref { id: t.id, name: t.name.clone() });
            let ranked = |m: BTreeMap<String, usize>| { let mut v: Vec<WordCount> = m.into_iter().map(|(label, n)| WordCount { tag: named(&label), label, n }).collect(); v.sort_by(|x, y| y.n.cmp(&x.n)); v };
            let mut words: BTreeMap<String, usize> = BTreeMap::new();
            for o in seen.iter().map(|s| &all[s]) {
                for (on, n) in [(Show::All, &mut out.scenes.all), (Show::Waiting, &mut out.scenes.waiting), (Show::Added, &mut out.scenes.added), (Show::Nothing, &mut out.scenes.nothing), (Show::Failed, &mut out.scenes.failed)] { *n += o.is(on) as usize; }
                for (from, to) in [(&o.moments, &mut out.moments), (&o.tags, &mut out.tags)] { to.open += from.open; to.added += from.added; to.refused += from.refused; }
                for w in o.words.keys() { *words.entry(w.clone()).or_default() += 1; }
            }
            let mut rows = c.prepare_cached("SELECT scene_id,count(*) FROM plugin_found WHERE plugin=?1 AND state='open' AND sure<?2 GROUP BY 1")?;
            let unsure: HashMap<i64, usize> = rows.query_map(rusqlite::params![plugin, found::SURE], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))?.collect::<rusqlite::Result<_>>()?;
            out.unsure = seen.iter().filter_map(|s| unsure.get(s)).sum();
            out.words = ranked(words);
            let fits: Vec<i64> = seen.into_iter().filter(|s| all[s].is(q.show) && q.label.as_ref().is_none_or(|l| all[s].words.contains_key(l))).collect();
            out.total = fits.len();
            let here: Vec<i64> = fits.into_iter().skip(q.offset).take(q.limit.min(60)).collect();
            let runs = if here.iter().any(|s| all[s].is(Show::Added)) { found::runs_of(c)? } else { HashMap::new() };
            let mut shown: HashMap<i64, Card> = cards(&a, c, &who, &here)?.into_iter().map(|s| (s.id, s)).collect();
            for s in here {
                let (Some(scene), Some(o)) = (shown.remove(&s), all.remove(&s)) else { continue };
                let (mut sure, mut unsure, mut sure_tags, mut unsure_tags) = (vec![], vec![], vec![], vec![]);
                if o.is(Show::Waiting) {
                    for r in c.prepare_cached("SELECT id,coalesce(sure,1)>=0.5 FROM plugin_found WHERE scene_id=?1 AND plugin=?2 AND state='open' ORDER BY seconds,id")?.query_map(rusqlite::params![s, plugin], |r| Ok((r.get(0)?, r.get(1)?)))? { let (id, is) = r?; if is { sure.push(id) } else { unsure.push(id) } }
                    for r in c.prepare_cached("SELECT label,coalesce(sure,1)>=0.5 FROM plugin_scene_tags WHERE scene_id=?1 AND plugin=?2 AND state='open' ORDER BY label")?.query_map(rusqlite::params![s, plugin], |r| Ok((r.get(0)?, r.get(1)?)))? { let (l, is) = r?; if is { sure_tags.push(l) } else { unsure_tags.push(l) } }
                }
                let line = match found::video(c, s)? {
                    Some(v) => {
                        let said: Option<String> = c.prepare_cached("SELECT data FROM plugin_tracks WHERE scene_id=?1 AND plugin=?2 AND file=?3")?.query_row(rusqlite::params![s, plugin, v.id], |r| r.get(0)).optional()?;
                        match said { Some(d) => { let t: tracks::Said = serde_json::from_str(&d)?; tracks::mostly(&t, v.length).into_iter().map(|(i, from, to)| { let r = &t.rows[i]; Stretch { from, to, name: named(&r.label).map_or_else(|| r.label.clone(), |t| t.name), color: r.color.clone() } }).collect() }, None => vec![] }
                    }
                    None => vec![],
                };
                let run = o.is(Show::Added).then(|| runs.get(&s).copied()).flatten();
                out.items.push(SceneResult { scene, at: o.at, error: o.error, moments: o.moments, tags: o.tags, words: ranked(o.words), line, sure, unsure, sure_tags, unsure_tags, run });
            }
            Ok(Json(out))
        })
    }).await
}

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(results)) }
