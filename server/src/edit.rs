//! Changing a scene by hand. Each save is a run that can be undone, and what a person typed is never replaced by a
//! lookup: those only fill what is empty.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::db::now;
use crate::lookup::{self, Answers, Run};
use crate::problem::{Json, Path, Problem, R};
use axum::extract::State;
use crate::scenes::{self, Scene};
use crate::{App, services};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(edit_scene)) }

/// Left out: unchanged. `null`: emptied.
fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> { Option::<T>::deserialize(d).map(Some) }

/// Someone or something to put on a scene: one that is here, a new one by name, or one from the match being used.
#[derive(Deserialize, ToSchema, Clone, Debug)]
#[serde(untagged)]
pub enum Pick { Here(i64), New { name: String }, Found { found: String } }

#[derive(Deserialize, ToSchema, Default)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"title": "Golden Morning", "tags": [1, {"name": "Beach"}]}))]
pub struct SceneEdit {
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub title: Option<Option<String>>,
    /** `YYYY-MM-DD`, or only the year or month */ #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub date: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub code: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub director: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub details: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<Pick>)] pub studio: Option<Option<Pick>>,
    /** Everyone in it: the list replaces the one there is */ #[serde(default)] pub performers: Option<Vec<Pick>>,
    #[serde(default)] pub tags: Option<Vec<Pick>>,
    /// Tags to put on it beside those it has, whatever someone else changed meanwhile
    #[serde(default)] pub add_tags: Vec<i64>,
    #[serde(default)] pub links: Option<Vec<String>>,
    #[serde(default)] pub organized: Option<bool>,
    /// The match from `/scenes/{id}/look-up` these come from, if any. The scene is then tied to it, and `found` picks come from it
    #[serde(default)] pub r#match: Option<i64>,
    /// Use the match's picture as the cover
    #[serde(default)] pub cover_from_match: bool,
    /// Which of its pictures, by an id in the match's `pictures`. The best one if left out
    #[serde(default)] pub match_picture: Option<String>,
}
#[derive(Serialize, ToSchema)]
pub struct Edited { /** To undo it with `/runs/{id}/undo`. None when nothing changed */ pub run: Option<i64>, pub scene: Scene }

/// Changes a scene. Only what is sent changes; all of it can be undone at once
#[utoipa::path(patch, path = "/scenes/{id}", tag = "Scenes", params(("id" = i64, Path)), request_body = SceneEdit, responses((status = 200, body = Edited)))]
async fn edit_scene(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<SceneEdit>) -> R<Json<Edited>> {
    who.must_edit()?;
    blocking(move || {
        found(a.index.can_see(&who.viewer, id).then_some(()))?;
        // Nobody learns what is hidden by sending its id.
        let seen = |kind: &str, p: &[Pick]| a.db.read(|c| Ok(p.iter().all(|x| !matches!(x, Pick::Here(i) if a.index.name(c, &who.viewer, kind, *i).is_none()))));
        found((seen("performers", b.performers.as_deref().unwrap_or_default())? && seen("tags", b.tags.as_deref().unwrap_or_default())? && seen("tags", &b.add_tags.iter().map(|i| Pick::Here(*i)).collect::<Vec<_>>())? && seen("studio", b.studio.clone().flatten().as_slice())?).then_some(()))?;
        if let Some(m) = b.r#match { found(a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM matches WHERE id=?1 AND kind='scene' AND item=?2")?.exists(params![m, id])?))?.then_some(()))?; }
        let run = save(&a, who.id, id, b)?;
        Ok(Json(Edited { run, scene: found(scenes::one(&a, &who, id)?)? }))
    }).await
}

pub(crate) fn text(field: &str, v: Option<String>, most: usize) -> Result<Value> {
    let v = v.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    if let Some(t) = &v { if t.chars().count() > most { return Err(bad(field, format!("at most {most} characters")).into()); } }
    if field == "date" && let Some(t) = &v {
        let ok = [4, 7, 10].contains(&t.len()) && t.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() });
        if !ok { return Err(bad("date", "a date like 2024-05-31, or only the year or month").into()); }
    }
    Ok(v.map_or(Value::Null, Value::from))
}

/// Changes what was sent, as one run. What came from the match is marked as its, the rest as the person's own.
pub fn save(a: &App, who: i64, scene: i64, b: SceneEdit) -> Result<Option<i64>> {
    let m = match b.r#match {
        Some(m) => {
            let (service, data): (String, String) = a.db.read(|c| Ok(c.query_row("SELECT service,data FROM matches WHERE id=?1", [m], |r| Ok((r.get(0)?, r.get(1)?)))?))?;
            let mut s: services::SceneFound = serde_json::from_str(&data)?;
            if b.match_picture.is_some() { s.cover = Some(services::chosen(&s.pictures, s.cover.as_deref(), b.match_picture.as_deref()).ok_or_else(|| bad("match_picture", "That picture isn't there now. Look again"))?.to_string()); }
            Some((m, service, s))
        }
        None => None,
    };
    // Pictures come from elsewhere, so they are loaded before anything changes.
    let picked: Vec<String> = b.performers.iter().flatten().filter_map(|p| if let Pick::Found { found } = p { Some(found.clone()) } else { None }).collect();
    let said: Answers = picked.iter().map(|p| (p.clone(), "new".to_string())).collect();
    let pics = match &m {
        Some((_, service, s)) => {
            let clients = services::clients(a)?;
            // Only those picked; the others in the match are none of this scene's business.
            let only = services::SceneFound { performers: s.performers.iter().filter(|p| picked.contains(&p.id)).cloned().collect(), ..s.clone() };
            let here: Answers = a.db.read(|c| only.performers.iter().filter_map(|p| match lookup::whom(c, service, p, &[]) { Ok(lookup::Whom::Here(i)) => Some(Ok((p.id.clone(), i.to_string()))), Ok(_) => None, Err(e) => Some(Err(e)) }).collect::<Result<_>>())?;
            let said: Answers = said.iter().map(|(k, v)| (k.clone(), here.get(k).cloned().unwrap_or_else(|| v.clone()))).collect();
            lookup::load(a, clients.iter().find(|c| &c.endpoint == service), service, &only, &said, b.cover_from_match)?
        }
        None => Default::default(),
    };
    let run = a.db.write(|c| {
        let r = lookup::new_run(c, Some(who), "Edit")?;
        let you = format!("person {who}");
        let mine = Run { c, id: r, from: &you };
        let theirs = m.as_ref().map(|(_, service, _)| Run { c, id: r, from: service });
        // A value the match gave is marked as the match's, so the editor can say where it came from.
        let by = |field: &str, v: &Value| -> &Run {
            let from_match = m.as_ref().is_some_and(|(_, _, s)| match field {
                "title" => s.title.as_deref(), "date" => s.date.as_deref(), "code" => s.code.as_deref(), "director" => s.director.as_deref(), "details" => s.details.as_deref(), _ => None,
            }.is_some_and(|x| v.as_str() == Some(x.trim())));
            if from_match { theirs.as_ref().unwrap() } else { &mine }
        };
        for (field, v, most) in [("title", b.title, 500), ("date", b.date, 10), ("code", b.code, 100), ("director", b.director, 200), ("details", b.details, 20_000)] {
            if let Some(v) = v { let v = text(field, v, most)?; by(field, &v).set("scene", scene, field, v)?; }
        }
        if let Some(o) = b.organized { mine.set("scene", scene, "organized", json!(o as i64))?; }
        if let Some(s) = b.studio {
            let v = match s { None => Value::Null, Some(p) => json!(pick(c, &mine, theirs.as_ref(), m.as_ref().map(|x| &x.2), "studio", &p, &pics)?) };
            mine.set("scene", scene, "studio_id", v)?;
        }
        for (field, list) in [("performers", b.performers), ("tags", b.tags)] {
            let Some(list) = list else { continue };
            ensure_size(field, list.len(), 500)?;
            let mut ids: Vec<i64> = vec![];
            for p in &list { let i = pick(c, &mine, theirs.as_ref(), m.as_ref().map(|x| &x.2), field, p, &pics)?; if !ids.contains(&i) { ids.push(i); } }
            ids.sort();
            mine.set("scene", scene, field, json!(ids))?;
        }
        if !b.add_tags.is_empty() {
            ensure_size("add_tags", b.add_tags.len(), 50)?;
            let mut all: std::collections::BTreeSet<i64> = c.prepare_cached("SELECT tag_id FROM scene_tags WHERE scene_id=?1")?.query_map([scene], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let had = all.len();
            all.extend(&b.add_tags);
            if all.len() > had { mine.set("scene", scene, "tags", json!(all))?; }
        }
        if let Some(links) = b.links {
            ensure_size("links", links.len(), 50)?;
            let mut all: Vec<String> = vec![];
            for l in links.iter().map(|l| l.trim()).filter(|l| !l.is_empty()) {
                if !(l.starts_with("https://") || l.starts_with("http://")) || l.len() > 2000 || url::Url::parse(l).is_err() { return Err(bad("links", format!("{l} isn't a link")).into()); }
                if !all.iter().any(|x| x == l) { all.push(l.into()); }
            }
            mine.set("scene", scene, "links", json!(all))?;
        }
        if let (Some(t), Some(k)) = (&theirs, &pics.cover) { k.note(c)?; t.set("scene", scene, "cover", json!(k.hash))?; }
        if let (Some(t), Some((id, _, s))) = (&theirs, &m) { t.known_as("scene", scene, &s.id)?; c.execute("UPDATE matches SET state='applied' WHERE id=?1", [id])?; }
        if !c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1")?.exists([r])? { c.execute("DELETE FROM runs WHERE id=?1", [r])?; return Ok(None); }
        scenes::words_changed(c, scene)?;
        // A new scene that someone filled in by hand needs nothing more.
        c.execute("UPDATE new_scenes SET state='done',note='Changed by you',run_id=?2,at=unixepoch() WHERE scene_id=?1 AND state<>'done'", params![scene, r])?;
        let names = c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1 AND kind<>'scene'")?.exists([r])?;
        Ok(Some((r, names)))
    })?;
    let Some((run, names)) = run else { return Ok(None) };
    // Only this scene is read again, unless people, studios or tags were made or changed: a few milliseconds instead of a second.
    if names { a.names_changed()?; lookup::sort_new_tags(a)?; } else { a.library_changed(&[scene])?; }
    Ok(Some(run))
}
/// The field's name lives as long as the answer needs it to.
fn bad(field: &str, m: impl Into<String>) -> Problem {
    const ALL: [&str; 11] = ["title", "date", "code", "director", "details", "studio", "performers", "tags", "links", "organized", "match"];
    Problem::field(ALL.into_iter().find(|f| *f == field).unwrap_or("scene"), m)
}
fn ensure_size(field: &str, n: usize, most: usize) -> Result<()> { if n > most { return Err(bad(field, format!("at most {most}")).into()); } Ok(()) }

pub(crate) fn by_name(mine: &Run, field: &str, name: &str) -> Result<i64> {
    let c = mine.c;
    let (table, kind) = match field { "performers" => ("performers", "performer"), "tags" => ("tags", "tag"), _ => ("studios", "studio") };
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 200 { return Err(bad(field, "a name of 1 to 200 characters").into()); }
    // Someone of that name who is here already is meant, rather than a second one.
    if let Some(i) = c.prepare_cached(&format!("SELECT id FROM {table} WHERE name=?1 ORDER BY id LIMIT 1"))?.query_row([name], |r| r.get(0)).optional()? { return Ok(i); }
    let i = if kind == "tag" { crate::tags::insert(c, name)? } else { c.execute(&format!("INSERT INTO {table}(name,created_at,updated_at) VALUES(?1,?2,?2)"), params![name, now()])?; c.last_insert_rowid() };
    mine.note(kind, i, "made", &Value::Null, &json!(name))?;
    Ok(i)
}

/// The id of what was picked, making it first if it is new.
fn pick(c: &Connection, mine: &Run, theirs: Option<&Run>, s: Option<&services::SceneFound>, field: &str, p: &Pick, pics: &lookup::Loaded) -> Result<i64> {
    match p {
        Pick::Here(i) => Ok(*i),
        Pick::New { name } => by_name(mine, field, name),
        Pick::Found { found } => {
            let (t, s) = theirs.zip(s).context(bad(field, "found only goes with a match"))?;
            match field {
                "performers" => {
                    let p = s.performers.iter().find(|p| &p.id == found).context(bad(field, "no such performer in the match"))?;
                    match lookup::whom(c, t.from, p, &[])? {
                        lookup::Whom::Here(i) => { t.known_as("performer", i, &p.id)?; t.fill_person(i, p, pics.people.get(&p.id))?; Ok(i) }
                        _ => t.person(p, pics.people.get(&p.id)),
                    }
                }
                "tags" => {
                    let n = s.tags.iter().find(|n| &n.id == found).context(bad(field, "no such tag in the match"))?;
                    if let Some(i) = lookup::same(c, "tag", t.from, n)? { t.known_as("tag", i, &n.id)?; return Ok(i); }
                    let i = match c.prepare_cached("SELECT id FROM tags WHERE name=?1")?.query_row([&n.name], |r| r.get(0)).optional()? {
                        Some(i) => i,
                        None => { let i = crate::tags::insert(c, &n.name)?; t.note("tag", i, "made", &Value::Null, &json!(n.name))?; i }
                    };
                    t.known_as("tag", i, &n.id)?;
                    Ok(i)
                }
                _ => { let n = s.studio.as_ref().filter(|n| &n.id == found).context(bad(field, "not the studio of the match"))?; t.studio(n) }
            }
        }
    }
}
