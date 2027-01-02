//! Finding details for many performers at once, at the databases with a key: as one run that can be undone, performer by performer.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::problem::{Json, Problem, R};
use crate::{App, lookup, performers::PeopleQuery, services, work};
use anyhow::{Result, ensure};
use axum::{extract::State, http::StatusCode};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(start, state, stop)) }

/// What they say about someone, field by field, in the groups people choose from.
const ABOUT: [&str; 8] = ["disambiguation", "gender", "birthdate", "death_date", "country", "ethnicity", "career_start", "career_end"];
const LOOKS: [&str; 7] = ["hair_color", "eye_color", "height_cm", "measurements", "breast_type", "tattoos", "piercings"];
pub const WHAT: &str = "Find performer details";

#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct WantPeople {
    /** `about` (birth, country and the like), `looks`, `aliases`, `links`, `photo`. All of them if left out */ #[serde(default = "every")] pub fields: Vec<String>,
    /** Also bring up to date what came from that database before. What someone typed always stays */ #[serde(default = "yes")] pub refresh: bool,
}
fn every() -> Vec<String> { ["about", "looks", "aliases", "links", "photo"].map(String::from).to_vec() }
fn yes() -> bool { true }
impl Default for WantPeople { fn default() -> Self { Self { fields: every(), refresh: true } } }
impl WantPeople { fn has(&self, f: &str) -> bool { self.fields.iter().any(|x| x == f) } }

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"performers": [1, 2], "want": {"fields": ["about", "looks", "photo"]}}))]
struct FindPeople {
    /** These performers. Or leave it out and give `query`, as for `/performers/query`, for all it lists */ #[serde(default)] performers: Option<Vec<i64>>,
    #[serde(default)] query: Option<PeopleQuery>,
    #[serde(default)] want: WantPeople,
}
#[derive(Serialize, ToSchema)]
pub struct HowManyPeople { /** Performers that will be asked about */ pub performers: usize }

#[derive(Serialize, Deserialize)]
struct Job { who: i64, performers: Vec<i64>, want: WantPeople }
/// How finding details for many performers goes.
#[derive(Serialize, ToSchema, Clone, Copy, Default)]
pub struct PeopleFinding { pub done: i64, pub of: i64, /** Performers filled in so far */ pub filled: i64, /** Not certain: the match waits in their editor */ pub suggested: i64 }
static FINDING: Mutex<Option<PeopleFinding>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);

/// Finds details for many performers in the background, as one run that can be undone. Only certain matches are used:
/// the entry they are linked to, or the only one with their name
#[utoipa::path(post, path = "/performers/find-details", tag = "Performers", request_body = FindPeople, responses((status = 202, body = HowManyPeople)))]
async fn start(State(a): S, who: Who, Json(b): Json<FindPeople>) -> R<(StatusCode, Json<HowManyPeople>)> {
    who.must_edit()?;
    blocking(move || {
        for f in &b.want.fields { if !every().contains(f) { return Err(Problem::field("want", format!("there is nothing called {f} to fill in")).into()); } }
        if services::clients(&a)?.is_empty() { return Err(Problem::new(StatusCode::CONFLICT, "no_service", "No database has a key yet. An administrator can add one under Settings, Metadata").into()); }
        if FINDING.lock().unwrap().is_some() { return Err(Problem::new(StatusCode::CONFLICT, "busy", "Details are being found for performers already: wait, or stop it").into()); }
        let all: Vec<i64> = match b.performers {
            // Who someone can't see isn't asked about, and isn't counted.
            Some(p) => a.db.read(|c| Ok(p.into_iter().filter(|i| a.index.name(c, &who.viewer, "performers", *i).is_some()).collect()))?,
            None => crate::performers::every(&a, &who, PeopleQuery { ..b.query.unwrap_or_default() })?,
        };
        let mut all = all; all.sort(); all.dedup();
        if !all.is_empty() {
            *FINDING.lock().unwrap() = Some(PeopleFinding { of: all.len() as i64, ..Default::default() });
            let o = Job { who: who.viewer.profile, performers: all.clone(), want: b.want };
            a.db.write(|c| work::add(c, &work::NewJob { kind: "people", item: 0, options: serde_json::to_value(&o)?, priority: 40, delay_s: 0 }))?;
            a.work.changed();
        }
        Ok((StatusCode::ACCEPTED, Json(HowManyPeople { performers: all.len() })))
    }).await
}

#[derive(Serialize, ToSchema)]
struct PeopleFindState { /** While it goes on */ now: Option<PeopleFinding>, /** The last time, if it can still be undone */ last: Option<LastPeople> }
#[derive(Serialize, ToSchema)]
struct LastPeople { run: i64, /** Asked about */ performers: i64, /** Of those, filled in and not undone */ filled: i64, at: i64 }
/// How finding details for many performers goes
#[utoipa::path(get, path = "/performers/find-details", tag = "Performers", responses((status = 200, body = PeopleFindState)))]
async fn state(State(a): S, who: Who) -> R<Json<PeopleFindState>> {
    who.must_edit()?;
    blocking(move || {
        let last = a.db.read(|c| {
            let Some((run, at)): Option<(i64, i64)> = c.query_row("SELECT id,at FROM runs WHERE what=?2 AND profile_id=?1 AND undone_at IS NULL ORDER BY id DESC LIMIT 1", params![who.viewer.profile, WHAT], |r| Ok((r.get(0)?, r.get(1)?))).optional()? else { return Ok(None) };
            let people: Vec<i64> = c.prepare_cached("SELECT performer_id FROM run_people WHERE run_id=?1")?.query_map([run], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let filled: i64 = c.query_row("SELECT count(DISTINCT item) FROM changes WHERE run_id=?1 AND kind='performer'", [run], |r| r.get(0))?;
            Ok((!people.is_empty() && people.iter().all(|p| a.index.name(c, &who.viewer, "performers", *p).is_some())).then_some(LastPeople { run, performers: people.len() as i64, filled, at }))
        })?;
        Ok(Json(PeopleFindState { now: *FINDING.lock().unwrap(), last }))
    }).await
}
/// Stops finding details for performers after the one being asked about now. What was filled in stays, and can be undone
#[utoipa::path(delete, path = "/performers/find-details", tag = "Performers", responses((status = 204, description = "It stops in a moment")))]
async fn stop(who: Who) -> R<StatusCode> { who.must_edit()?; STOP.store(true, Ordering::Relaxed); Ok(StatusCode::NO_CONTENT) }

/// The job: asks each database about each performer, and uses what is certain.
pub fn find(a: &Arc<App>, options: Value) -> Result<()> {
    let o: Job = serde_json::from_value(options)?;
    STOP.store(false, Ordering::Relaxed);
    let mut state = PeopleFinding { of: o.performers.len() as i64, ..Default::default() };
    *FINDING.lock().unwrap() = Some(state);
    let run = a.db.write(|c| lookup::new_run(c, Some(o.who), WHAT));
    let done = run.and_then(|run| these(a, &o, run, &mut state));
    *FINDING.lock().unwrap() = None;
    a.names_changed()?;
    let _ = a.work.events.send(work::Event::Work);
    done
}
struct Ours { name: String, aliases: Vec<String>, born: Option<String>, disambiguation: Option<String>, linked: Vec<(String, String)>, picture: Option<String> }
fn ours(c: &Connection, id: i64) -> Result<Option<Ours>> {
    let Some((name, born, disambiguation, picture)) = c.query_row("SELECT name,birthdate,disambiguation,picture FROM performers WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()? else { return Ok(None) };
    let aliases = c.prepare_cached("SELECT alias FROM aliases WHERE kind='performer' AND item=?1")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let linked = c.prepare_cached("SELECT service,id FROM external_ids WHERE kind='performer' AND item=?1")?.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    Ok(Some(Ours { name, aliases, born, disambiguation, linked, picture }))
}
/// Of what a search found, the one that is certainly them: the only one with their name, whose birthdate and
/// "to tell apart" don't say otherwise. Names are shared too often to take one of several.
fn certain<'a>(us: &Ours, found: &'a [services::PersonFound]) -> Option<&'a services::PersonFound> {
    let named = |f: &services::PersonFound| [&us.name].into_iter().chain(&us.aliases).any(|n| f.name.eq_ignore_ascii_case(n) || f.aliases.iter().any(|x| x.eq_ignore_ascii_case(n)));
    let same: Vec<&services::PersonFound> = found.iter().filter(|f| named(f)).collect();
    let [one] = same[..] else { return None };
    let agree = |a: &Option<String>, b: &Option<String>| a.as_ref().zip(b.as_ref()).is_none_or(|(a, b)| a.trim().eq_ignore_ascii_case(b.trim()));
    (agree(&us.born, &one.birthdate) && agree(&us.disambiguation, &one.disambiguation)).then_some(one)
}
fn these(a: &Arc<App>, o: &Job, run: i64, state: &mut PeopleFinding) -> Result<()> {
    let clients = services::clients(a)?;
    for (n, id) in o.performers.iter().enumerate() {
        if STOP.load(Ordering::Relaxed) { break; }
        let Some(us) = a.db.read(|c| ours(c, *id))? else { continue };
        // From each database the entry they are linked to, or else the one that is certainly them.
        let mut sure: Vec<(&services::Client, services::PersonFound)> = vec![];
        let mut maybe = false;
        for client in &clients {
            let linked: Vec<&String> = us.linked.iter().filter(|l| l.0 == client.endpoint).map(|l| &l.1).collect();
            if let Some(i) = linked.first() {
                if let Some(f) = client.person(i)? { sure.push((client, f)); }
                continue;
            }
            let found = client.people(&us.name)?;
            match certain(&us, &found) {
                Some(f) => sure.push((client, f.clone())),
                None => {
                    // Kept for their editor, where Find details shows them again.
                    let close: Vec<&services::PersonFound> = found.iter().filter(|f| f.name.eq_ignore_ascii_case(&us.name) || f.aliases.iter().any(|x| x.eq_ignore_ascii_case(&us.name))).collect();
                    maybe |= !close.is_empty();
                    a.db.write(|c| { for f in &close { keep(c, *id, &client.endpoint, f, 0.0)?; } Ok(()) })?;
                }
            }
        }
        // A photo comes from elsewhere, so it is loaded before anything changes.
        let mut photo = None;
        if o.want.has("photo") {
            let theirs = a.db.read(|c| Ok(us.picture.is_none() || lookup::source(c, "performer", *id, "picture")?.is_some_and(|s| o.want.refresh && sure.iter().any(|(cl, _)| cl.endpoint == s))))?;
            if let Some((cl, at)) = sure.iter().find_map(|(cl, f)| Some((cl, f.picture.as_ref()?))).filter(|_| theirs) {
                photo = cl.picture(at).ok().and_then(|b| crate::pictures::Kept::new(a, &b).ok()).map(|k| (cl.endpoint.clone(), k));
            }
        }
        let filled = a.db.write(|c| {
            for (cl, f) in &sure {
                keep(c, *id, &cl.endpoint, f, 1.0)?;
                let r = lookup::Run { c, id: run, from: &cl.endpoint };
                let v = serde_json::to_value(f)?;
                for field in ABOUT.iter().filter(|_| o.want.has("about")).chain(LOOKS.iter().filter(|_| o.want.has("looks"))) {
                    let Some(to) = v.get(*field).filter(|x| !x.is_null() && x.as_str() != Some("")) else { continue };
                    let now = lookup::get(c, "performer", *id, field)?;
                    let empty = now.is_null() || now.as_str() == Some("");
                    // The first database fills in, the next what is still empty; what came from one stays its own.
                    let theirs = o.want.refresh && lookup::source(c, "performer", *id, field)?.as_deref() == Some(&cl.endpoint);
                    if empty || theirs { r.set("performer", *id, field, to.clone())?; }
                }
                if o.want.has("aliases") {
                    let mut add: Vec<Value> = f.aliases.iter().chain([&f.name]).filter(|x| !x.eq_ignore_ascii_case(&us.name)).map(|x| json!(x)).collect();
                    let had = lookup::get(c, "performer", *id, "aliases")?;
                    add.retain(|x| !had.as_array().into_iter().flatten().any(|h| h.as_str().zip(x.as_str()).is_some_and(|(h, x)| h.eq_ignore_ascii_case(x))));
                    add.dedup_by(|x, y| x.as_str().zip(y.as_str()).is_some_and(|(x, y)| x.eq_ignore_ascii_case(y)));
                    if !add.is_empty() { r.more("performer", *id, "aliases", add)?; }
                }
                if o.want.has("links") && !f.links.is_empty() { r.more("performer", *id, "links", f.links.iter().map(|l| json!(l)).collect())?; }
                r.known_as("performer", *id, &f.id)?;
                c.execute("UPDATE matches SET state='applied' WHERE kind='performer' AND item=?1 AND service=?2 AND external_id=?3", params![id, cl.endpoint, f.id])?;
            }
            if let Some((from, k)) = &photo { k.note(c)?; lookup::Run { c, id: run, from }.set("performer", *id, "picture", json!(k.hash))?; }
            let changed = c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1 AND kind='performer' AND item=?2")?.exists(params![run, id])?;
            if changed {
                c.execute("UPDATE performers SET updated_at=?2 WHERE id=?1", params![id, crate::db::now()])?;
                if c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1 AND item=?2 AND kind='performer' AND field='aliases'")?.exists(params![run, id])? {
                    for s in c.prepare_cached("SELECT scene_id FROM scene_performers WHERE performer_id=?1")?.query_map([id], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()? { crate::scenes::words_changed(c, s)?; }
                }
            }
            let outcome = if changed { "filled" } else if !sure.is_empty() { "current" } else if maybe { "suggested" } else { "nothing" };
            c.execute("INSERT OR REPLACE INTO run_people VALUES(?1,?2,?3)", params![run, id, outcome])?;
            Ok(if sure.is_empty() { None } else { Some(changed) })
        })?;
        match filled { Some(true) => state.filled += 1, None if a.db.read(|c| Ok(c.query_row("SELECT outcome FROM run_people WHERE run_id=?1 AND performer_id=?2", [run, *id], |r| r.get::<_, String>(0))? == "suggested"))? => state.suggested += 1, _ => {} }
        state.done = n as i64 + 1;
        *FINDING.lock().unwrap() = Some(*state);
        if let Some(w) = a.work.now.lock().unwrap().values_mut().find(|w| w.kind == "people") { w.done = Some(state.done as f64 / state.of.max(1) as f64); }
        if n % 25 == 24 { a.names_changed()?; }
        let _ = a.work.events.send(work::Event::Work);
        if !cfg!(test) { std::thread::sleep(std::time::Duration::from_millis(250)); }
    }
    Ok(())
}
/// What a database said about someone, as their editor's Find details keeps it.
fn keep(c: &Connection, id: i64, service: &str, f: &services::PersonFound, score: f64) -> Result<()> {
    ensure!(!f.id.is_empty(), "a match without an id");
    c.execute("INSERT INTO matches(kind,item,service,external_id,score,data,at) VALUES('performer',?1,?2,?3,?4,?5,?6)
        ON CONFLICT(kind,item,service,external_id) DO UPDATE SET data=excluded.data,at=excluded.at,score=excluded.score", params![id, service, f.id, score, serde_json::to_string(f)?, crate::db::now()])?;
    Ok(())
}
