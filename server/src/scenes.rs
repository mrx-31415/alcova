//! What is told about scenes, in lists and one by one.
use crate::{App, auth::Who, index, index::LOOKUP, services, stash};
use anyhow::{Result, ensure};
use rand::{SeedableRng, seq::SliceRandom};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, atomic::Ordering::Relaxed};
use utoipa::ToSchema;

/// What doesn't change the order found stays out of the key it is kept under. `skip_serializing` would also hide it from the API description.
fn not_in_key<T>(_: &T) -> bool { true }
#[derive(Deserialize, Serialize, ToSchema, Clone, Default)]
#[serde(default, deny_unknown_fields)]
pub struct SceneQuery {
    /// A condition, or a tree of them. Leave it out for everything
    #[schema(value_type = Option<Object>)] pub filter: Option<Value>,
    /// Words in the title, names, studio, details or file name. The start of a word is enough
    pub q: String,
    /// `date`, `created_at`, `title`, `duration`, `size`, `my.rating`, `my.last_played`, `random` and more: see `/fields`
    #[schema(example = "date")] pub sort: String,
    pub desc: bool,
    /// With `random`: the same number gives the same order, so pages fit together
    pub seed: u64,
    /// How many to pass over
    #[serde(skip_serializing_if = "not_in_key")] pub offset: usize,
    /// At most 500; 60 if left out
    #[serde(skip_serializing_if = "not_in_key")] #[schema(example = 10)] pub limit: Option<usize>,
}
#[derive(Serialize, ToSchema)]
pub struct Page { pub total: usize, pub offset: usize, /** If this changes while scrolling, reload what is visible */ pub revision: u64, pub items: Vec<Card> }
#[derive(Serialize, ToSchema, Clone)]
pub struct Ref { pub id: i64, pub name: String }
#[derive(Serialize, ToSchema, Clone)]
pub struct Card {
    pub id: i64, /** The file name if it has no title */ pub title: String, /** As much as is known: 2019, 2019-04 or 2019-04-30 */ #[schema(example = "2019-04-30")] pub date: Option<String>,
    pub duration: Option<f64>, /** Lines of picture */ #[schema(example = 1080)] pub height: Option<i64>, /** For `/pictures/{hash}` */ pub cover: Option<String>,
    pub studio: Option<Ref>, pub performers: Vec<Ref>, pub moments: i64, pub has_preview: bool, /** The file isn't there */ pub missing: bool,
    pub my: Mine,
}
/// What is the asking person's own
#[derive(Serialize, ToSchema, Clone, Default)]
pub struct Mine { #[schema(example = 80)] pub rating: Option<i64>, pub favorite: bool, pub plays: i64, pub last_played: Option<i64>, /** Sparks I gave it, with those counted in Stash before */ pub sparks: i64, /** Where to go on, in seconds */ pub resume_at: f64 }
#[derive(Serialize, ToSchema)]
pub struct Facets { pub total: usize, pub tags: Vec<Facet>, pub performers: Vec<Facet>, pub studios: Vec<Facet>, /** Only those with a scene the person may see */ pub collections: Vec<Facet>, /** Tags of the performers in them */ pub performer_tags: Vec<Facet>,
    /** For moments: the tags of the scenes they are in, where `tags` are their own */ #[serde(skip_serializing_if = "Option::is_none")] pub scene_tags: Option<Vec<Facet>>,
    /** For each field of the kind `choice` in `/fields`: the values found, lower case. Files it isn't known of are in none */ pub choices: BTreeMap<String, Vec<ChoiceCount>> }
#[derive(Serialize, ToSchema)]
pub struct ChoiceCount { #[schema(example = "hevc")] pub value: String, pub count: u64 }
impl Facets {
    pub fn new((total, [tags, performers, studios, collections, performer_tags], choices): (usize, [Vec<index::Count>; 5], index::Choices)) -> Self {
        let f = |l: Vec<index::Count>| l.into_iter().map(|x| Facet { id: x.id, name: x.name, count: x.count }).collect();
        let choices = choices.into_iter().map(|(field, l)| (field.into(), l.into_iter().map(|(value, count)| ChoiceCount { value, count }).collect())).collect();
        Self { total, tags: f(tags), performers: f(performers), studios: f(studios), collections: f(collections), performer_tags: f(performer_tags), scene_tags: None, choices }
    }
    pub fn of_moments((total, [tags, performers, studios, collections, performer_tags, of_scenes], choices): (usize, [Vec<index::Count>; 6], index::Choices)) -> Self {
        let scene_tags = Some(of_scenes.into_iter().map(|x| Facet { id: x.id, name: x.name, count: x.count }).collect());
        Self { scene_tags, ..Self::new((total, [tags, performers, studios, collections, performer_tags], choices)) }
    }
}
#[derive(Serialize, ToSchema)]
pub struct Facet { pub id: i64, pub name: String, pub count: u64 }
#[derive(Serialize, ToSchema)]
pub struct Scene {
    #[serde(flatten)] pub card: Card,
    pub code: Option<String>, pub director: Option<String>, pub details: Option<String>, pub organized: bool, pub created_at: i64,
    pub cast: Vec<Cast>, pub tags: Vec<SceneTag>, pub moments_list: Vec<Moment>, pub links: Vec<String>,
    /// The collections it is in, by name, and what comes before and after it there
    pub collections: Vec<crate::collections::In>,
    /// Where else this scene is known, such as StashDB
    pub services: Vec<Service>,
    /// Whether `/link-icon` has icons for the sites in `links`
    pub link_icons: bool,
    /// Services with a key that don't know it yet, by name. Only for someone who may change it, and only where its library asks others
    pub unknown_to: Vec<String>,
    pub file: Option<File>, /** Address of a sheet of 9 by 9 pictures from the whole video */ pub sprites: Option<String>,
}
#[derive(Serialize, ToSchema)]
pub struct Cast { pub id: i64, pub name: String, pub picture: Option<String>, pub gender: Option<String>, /** When this was made */ pub age: Option<i64> }
#[derive(Serialize, ToSchema)]
pub struct SceneTag { pub id: i64, pub name: String, /** The outermost tag above it */ pub group: Option<String>, pub scenes: u64, /** Its kind, from a service, such as "Hair color" */ pub category: Option<String>, /** What the category is about: `PEOPLE`, `SCENE` or `ACTION` */ pub category_group: Option<String> }
#[derive(Serialize, ToSchema)]
pub struct Moment { pub id: i64, pub title: String, pub seconds: f64, pub end_seconds: Option<f64> }
#[derive(Serialize, ToSchema)]
pub struct Service { /** Its address */ pub service: String, pub id: String, #[schema(example = "StashDB")] pub name: String, /** The scene there */ pub page: Option<String> }
#[derive(Serialize, ToSchema)]
pub struct File { pub path: String, pub size: i64, pub width: Option<i64>, pub height: Option<i64>, pub video_codec: Option<String>, pub audio_codec: Option<String>, pub frame_rate: Option<f64>, pub bit_rate: Option<i64> }
#[derive(Serialize, ToSchema)]
pub struct Field { pub field: String, pub label: String, /** Operand kind: `lookup` (how far looking up got: `waiting`, `linked`, `nothing`, `unknown`), `number`, `date`, `time`, `text`, `choice` (one of a short list, see `/scenes/facets`), `yesno`, `picture`, or what the ids are of */ pub kind: &'static str, pub ops: Vec<&'static str>, pub sortable: bool }

pub fn fields() -> Vec<Field> {
    [("title", "Title", "text", true), ("date", "Release date", "date", true), ("production_date", "Production date", "date", true), ("code", "Code", "text", false), ("director", "Director", "text", false),
     ("tag_count", "Number of tags on the scene itself", "number", true), ("performer_count", "Number of performers", "number", true), ("created_at", "Added", "time", true), ("updated_at", "Changed", "time", true), ("duration", "Length in seconds", "number", true), ("height", "Lines of picture", "number", true),
     ("size", "File size in bytes", "number", true), ("video_codec", "Video codec", "choice", false), ("audio_codec", "Audio codec, `none` for a file without sound", "choice", false), ("container", "Container", "choice", false), ("orientation", "`landscape`, `portrait` or `square`", "choice", false), ("file_count", "Number of files", "number", true),
     ("width", "Width of the picture", "number", true), ("frame_rate", "Frames a second", "number", true), ("bit_rate", "Bits a second", "number", true), ("moments", "Number of moments", "number", true), ("organized", "Organized", "yesno", true), ("tags", "Tags", "tags", false), ("performers", "Performers", "performers", false), ("studio", "Studio", "studios", false),
     ("age_at_scene", "Age of someone in it, at the time", "number", false), ("services", "Known to a service, by its address", "choice", false), ("service_count", "Number of services that know it", "number", true), ("links", "Web links", "text", false), ("performers.tags", "Tags of the performers", "tags", false), ("folder", "Folder, with those below it if `children`", "folders", false), ("collections", "Collections", "collections", false), ("captions", "Captions beside the file, as of the last scan", "yesno", false), ("indexed", "Visual search has frames of the file", "yesno", false), ("path", "File", "text", true), ("details", "Details", "text", false), ("cover", "Cover", "picture", false), ("cover_size", "Cover size, longest side in pixels", "number", true), ("file", "The file itself", "picture", false), ("duplicate", "Exactly the same file is there more than once", "yesno", false), ("fingerprint", "The file has a fingerprint", "yesno", false), ("looks", "Its pictures have a fingerprint", "yesno", false), ("id", "Scene", "scenes", false),
     ("my.rating", "My rating", "number", true), ("my.favorite", "My favourites", "yesno", true), ("my.favorite_performer", "Someone who is a favourite of mine", "yesno", true), ("my.plays", "Times I watched it", "number", true), ("my.last_played", "When I last watched it", "time", true), ("my.sparks", "Sparks I gave it", "number", true), ("my.resume", "Where I stopped", "number", true), ("my.unfinished", "Stopped part-way, so there is somewhere to go on", "yesno", true),
     ("my.watched", "Seconds I watched it, all times together", "number", true), ("my.watched_part", "The same in percent of its length: 200 is twice", "number", true)]
        .into_iter().map(|(field, label, kind, sortable)| Field { field: field.into(), label: label.into(), kind, sortable, ops: match kind {
            _ if field == "details" => vec!["contains", "is_null"],
            _ if field == "path" => vec!["contains", "eq"],
            _ if field == "links" => vec!["contains", "is_null"],
            "text" => vec!["contains", "eq", "is_null"], "picture" => vec!["is_null"], "scenes" => vec!["any"], "tags" | "performers" | "studios" | "folders" | "collections" | "choice" => vec!["any", "is_null"],
            _ if field == "cover_size" => vec!["eq", "gt", "gte", "lt", "lte", "between", "is_null", "is_unknown", "is_missing"],
            _ if field == "age_at_scene" => vec!["eq", "gt", "gte", "lt", "lte", "between"], _ => vec!["eq", "gt", "gte", "lt", "lte", "between", "is_null"],
        } }).collect()
}
/// The fields only those who may edit can ask about: how far looking up got, at any service and at each of these.
pub fn lookups(at: &[String]) -> Vec<Field> {
    let of = |field: String, label: String| Field { field, label, kind: "lookup", ops: vec!["any"], sortable: false };
    std::iter::once(of(LOOKUP.into(), "Looked up".into())).chain(at.iter().map(|e| of(format!("{LOOKUP}:{e}"), services::name(e)))).collect()
}

/// Every word must be the start of some word in the title, names, studio, file or details.
pub fn words(q: &str) -> String { q.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| format!("\"{w}\"*")).collect::<Vec<_>>().join(" ") }

/// Whether an answer stays right until something is said to have changed. Looking up goes on in the background.
pub fn keeps(filter: Option<&Value>) -> bool { !filter.is_some_and(|f| f.to_string().contains(&format!("\"{LOOKUP}"))) }
pub type Cache = Mutex<Vec<(String, Arc<Vec<i64>>)>>;
pub fn ids(a: &App, c: &Connection, who: &Who, q: &SceneQuery) -> Result<Arc<Vec<i64>>> {
    // Each person has their own, since ratings, plays and libraries differ.
    let key = format!("{:?}|{}|{}|{}", who.viewer, a.revision.load(Relaxed), a.mine_revision(who.profile), serde_json::to_string(q)?);
    let keep = keeps(q.filter.as_ref());
    if keep { let mut l = a.cache.lock().unwrap(); if let Some(i) = l.iter().position(|e| e.0 == key) { let e = l.remove(i); let v = e.1.clone(); l.push(e); return Ok(v); } }
    let (sort, desc) = match q.sort.as_str() { "" => ("created_at", true), "random" => ("id", false), s => (s, q.desc) };
    let mut v = a.index.query(c, &who.viewer, q.filter.as_ref(), &words(&q.q), sort, desc)?;
    if q.sort == "random" { v.shuffle(&mut rand::rngs::StdRng::seed_from_u64(q.seed)); }
    let v = Arc::new(v);
    if !keep { return Ok(v); }
    let mut l = a.cache.lock().unwrap();
    if l.len() >= 32 { l.remove(0); }
    l.push((key, v.clone()));
    Ok(v)
}
pub fn page(a: &App, who: &Who, q: &SceneQuery) -> Result<Page> {
    let limit = q.limit.unwrap_or(60);
    ensure!(limit <= 500, "limit is at most 500");
    a.db.read(|c| {
        let revision = a.revision.load(Relaxed);
        let all = ids(a, c, who, q)?;
        let some: Vec<i64> = all.iter().skip(q.offset).take(limit).copied().collect();
        Ok(Page { total: all.len(), offset: q.offset, revision, items: cards(a, c, who, &some)? })
    })
}
#[derive(Serialize, ToSchema)]
pub struct Places { pub total: usize, /** As with the list itself */ pub revision: u64, /** In the order of the list */ pub places: Vec<ListPlace> }
#[derive(Serialize, ToSchema)]
pub struct ListPlace { /** A month such as 2021-03, a letter or # for anything else, a rating, or the seconds that ten minutes begin at. Empty for those without */ #[schema(example = "2021-03")] pub name: String, /** Its first scene, counted from 0 */ pub first: usize }
pub fn places(a: &App, who: &Who, q: &SceneQuery) -> Result<Places> {
    a.db.read(|c| {
        let revision = a.revision.load(Relaxed);
        let all = ids(a, c, who, q)?;
        let places = a.index.places(c, &who.viewer, &all, &q.sort)?.into_iter().map(|(name, first)| ListPlace { name, first }).collect();
        Ok(Places { total: all.len(), revision, places })
    })
}
pub fn facets(a: &App, who: &Who, q: &SceneQuery) -> Result<Facets> {
    a.db.read(|c| {
        Ok(Facets::new(a.index.facets(c, &who.viewer, q.filter.as_ref(), &words(&q.q), q.limit.unwrap_or(60).min(10_000))?))
    })
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ListQuery {
    /** As for `/scenes/query`, or `/moments/query` for moments */ #[serde(default)] #[schema(value_type = Option<Object>)] pub filter: Option<Value>,
    /** Words, as there */ #[serde(default)] pub q: String,
    /** At most 20 */ pub lists: Vec<index::ListWant>,
}
pub fn lists(a: &App, who: &Who, q: &ListQuery, moments: bool) -> Result<Vec<index::FilterList>> {
    if q.lists.len() > 20 { return Err(crate::problem::Problem::field("lists", "At most 20 at once").into()); }
    let said = if moments { q.q.clone() } else { words(&q.q).to_string() };
    a.db.read(|c| a.index.lists(c, &who.viewer, q.filter.as_ref(), &said, moments, &q.lists))
}

pub fn folders(a: &App, who: &Who, q: &SceneQuery, moments: bool) -> Result<Vec<index::FolderCount>> {
    let said = if moments { q.q.clone() } else { words(&q.q).to_string() };
    a.db.read(|c| a.index.folders(c, &who.viewer, q.filter.as_ref(), &said, moments, q.limit.unwrap_or(60).min(10_000)))
}

/// Cards for these scenes, in this order. The caller has checked that the person may see them.
pub fn cards(a: &App, c: &Connection, who: &Who, ids: &[i64]) -> Result<Vec<Card>> {
    let arg = serde_json::to_string(ids)?;
    let mut people: HashMap<i64, Vec<Ref>> = HashMap::new();
    let mut q = c.prepare_cached("SELECT x.scene_id,p.id,p.name FROM scene_performers x JOIN performers p ON p.id=x.performer_id WHERE x.scene_id IN (SELECT value FROM json_each(?1)) ORDER BY p.gender='MALE',p.name")?;
    let mut rows = q.query([&arg])?;
    while let Some(r) = rows.next()? { people.entry(r.get(0)?).or_default().push(Ref { id: r.get(1)?, name: r.get(2)? }); }
    let mut by_id: HashMap<i64, Card> = c.prepare_cached(
        "SELECT s.id,s.title,s.date,f.duration,f.height,s.cover,t.id,t.name,(SELECT count(*) FROM markers WHERE scene_id=s.id),(SELECT value FROM fingerprints WHERE file_id=f.id AND type='oshash'),f.id IS NULL OR f.missing_since IS NOT NULL,f.name,
            (SELECT rating FROM ratings WHERE profile_id=?2 AND kind='scene' AND item=s.id),EXISTS(SELECT 1 FROM favorites WHERE profile_id=?2 AND kind='scene' AND item=s.id),
            (SELECT count(*) FROM history WHERE profile_id=?2 AND scene_id=s.id AND what='play'),(SELECT max(at) FROM history WHERE profile_id=?2 AND scene_id=s.id AND what='play'),
            (SELECT count(*) FROM history WHERE profile_id=?2 AND scene_id=s.id AND what='o')+(SELECT count(*) FROM sparks WHERE profile_id=?2 AND scene_id=s.id),coalesce((SELECT resume_at FROM progress WHERE profile_id=?2 AND scene_id=s.id),0)
         FROM scenes s LEFT JOIN files f ON f.id=s.file_id LEFT JOIN studios t ON t.id=s.studio_id WHERE s.id IN (SELECT value FROM json_each(?1))")?
        .query_map((&arg, who.profile), |r| {
            let (id, name): (i64, Option<String>) = (r.get(0)?, r.get(11)?);
            let title = r.get::<_, Option<String>>(1)?.or_else(|| name.map(|n| n.rsplit_once('.').map_or(n.clone(), |x| x.0.into()))).unwrap_or_else(|| "Untitled".into());
            let hash: Option<String> = r.get(9)?;
            Ok((id, Card { id, title, date: r.get(2)?, duration: r.get(3)?, height: r.get(4)?, cover: r.get(5)?, studio: r.get::<_, Option<i64>>(6)?.map(|i| Ok::<_, rusqlite::Error>(Ref { id: i, name: r.get(7)? })).transpose()?,
                performers: vec![], moments: r.get(8)?, has_preview: hash.is_some_and(|h| preview_file(a, &h).is_some()), missing: r.get(10)?,
                my: Mine { rating: r.get(12)?, favorite: r.get(13)?, plays: r.get(14)?, last_played: r.get(15)?, sparks: r.get(16)?, resume_at: r.get(17)? } }))
        })?.collect::<rusqlite::Result<_>>()?;
    Ok(ids.iter().filter_map(|i| { let mut c = by_id.remove(i)?; c.performers = people.remove(i).unwrap_or_default(); Some(c) }).collect())
}

pub const FILE: &str = "FROM scenes s JOIN files f ON f.id=s.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE s.id=?1";
pub const PATH: &str = "r.path||iif(d.path='','','/'||d.path)||'/'||f.name";

pub fn one(a: &App, who: &Who, id: i64) -> Result<Option<Scene>> {
    if !a.index.can_see(&who.viewer, id) { return Ok(None); }
    a.db.read(|c| {
        let Some(card) = cards(a, c, who, &[id])?.pop() else { return Ok(None) };
        let cast = c.prepare_cached("SELECT p.id,p.name,p.picture,p.gender,p.birthdate FROM scene_performers x JOIN performers p ON p.id=x.performer_id WHERE x.scene_id=?1 ORDER BY p.gender='MALE',p.name")?
            .query_map([id], |r| { let born: Option<String> = r.get(4)?; Ok(Cast { id: r.get(0)?, name: r.get(1)?, picture: r.get(2)?, gender: r.get(3)?, age: born.zip(card.date.clone()).and_then(|(b, d)| index::age(&b, &d)).map(|a| a as i64) }) })?.collect::<rusqlite::Result<_>>()?;
        type Kind = (Option<String>, Option<String>);
        let tags: Vec<(Ref, Kind)> = c.prepare_cached("SELECT t.id,t.name,k.name,k.grp FROM scene_tags x JOIN tags t ON t.id=x.tag_id LEFT JOIN tag_categories k ON k.id=t.category_id WHERE x.scene_id=?1 ORDER BY t.name")?
            .query_map([id], |r| Ok((Ref { id: r.get(0)?, name: r.get(1)? }, (r.get(2)?, r.get(3)?))))?.collect::<rusqlite::Result<_>>()?;
        let uses = a.index.uses_tags(c, &who.viewer, &tags.iter().map(|t| t.0.id).collect::<Vec<_>>());
        let tags = tags.into_iter().zip(uses).map(|((t, (category, category_group)), (group, scenes))| SceneTag { id: t.id, name: t.name, group, scenes, category, category_group }).collect();
        let moments_list = c.prepare_cached("SELECT m.id,coalesce(m.title,t.name,''),m.seconds,m.end_seconds FROM markers m LEFT JOIN tags t ON t.id=m.tag_id WHERE m.scene_id=?1 ORDER BY m.seconds")?
            .query_map([id], |r| Ok(Moment { id: r.get(0)?, title: r.get(1)?, seconds: r.get(2)?, end_seconds: r.get(3)? }))?.collect::<rusqlite::Result<_>>()?;
        let links = c.prepare_cached("SELECT url FROM links WHERE kind='scene' AND item=?1 ORDER BY position")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let collections = crate::collections::of_scene(a, c, who, id)?;
        let services: Vec<Service> = c.prepare_cached("SELECT service,id FROM external_ids WHERE kind='scene' AND item=?1 ORDER BY service")?.query_map([id], |r| { let (service, id): (String, String) = (r.get(0)?, r.get(1)?); Ok(Service { name: crate::services::name(&service), page: crate::services::page(&service, &id), service, id }) })?.collect::<rusqlite::Result<_>>()?;
        let file = c.prepare_cached(&format!("SELECT {PATH},f.size,f.width,f.height,f.video_codec,f.audio_codec,f.frame_rate,f.bit_rate {FILE}"))?
            .query_row([id], |r| Ok(File { path: r.get(0)?, size: r.get(1)?, width: r.get(2)?, height: r.get(3)?, video_codec: r.get(4)?, audio_codec: r.get(5)?, frame_rate: r.get(6)?, bit_rate: r.get(7)? })).optional()?;
        let sprites = oshash(c, id)?.and_then(|h| sprite_file(a, &h)).map(|_| format!("/api/v1/scenes/{id}/sprites"));
        let unknown_to = if who.must_edit().is_ok() && crate::lookup::askable(c, id)? { crate::services::clients(a)?.into_iter().filter(|k| !services.iter().any(|s| s.service == k.endpoint)).map(|k| crate::services::name(&k.endpoint)).collect() } else { vec![] };
        Ok(Some(c.prepare_cached("SELECT code,director,details,organized,created_at FROM scenes WHERE id=?1")?.query_row([id], |r| Ok(Scene { code: r.get(0)?, director: r.get(1)?, details: r.get(2)?, organized: r.get(3)?, created_at: r.get(4)?, card, cast, tags, moments_list, links, collections, services, link_icons: a.work.settings().link_icons, unknown_to, file, sprites }))?))
    })
}

pub fn oshash(c: &Connection, scene: i64) -> Result<Option<String>> {
    Ok(c.prepare_cached("SELECT p.value FROM scenes s JOIN fingerprints p ON p.file_id=s.file_id AND p.type='oshash' WHERE s.id=?1")?.query_row([scene], |r| r.get(0)).optional()?)
}
/// The names of everything Stash has made, listed once in the background.
pub fn list_made(a: &App) {
    use rayon::prelude::*;
    let mut listed = a.listed.lock().unwrap_or_else(|e| e.into_inner());
    let Some(g) = a.generated().filter(|g| listed.as_ref() != Some(g)) else { return };
    let started = std::time::Instant::now();
    // A file this program may not read is as good as missing: it is made again instead.
    let look = |folder: std::path::PathBuf, wanted: &(dyn Fn(&str) -> bool + Sync), prefix: &str| -> Vec<(String, Option<u64>)> {
        let all: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|e| Some((e.file_name().into_string().ok().filter(|n| wanted(n))?, e))).collect();
        all.into_par_iter().map(|(n, e)| (format!("{prefix}{n}"), e.metadata().ok().filter(crate::system::readable).map(|m| m.len()))).collect()
    };
    let of_scene = |n: &str| n.ends_with(".mp4") || n.ends_with("_sprite.jpg");
    let work = || {
        let mut all = look(g.join("screenshots"), &of_scene, "");
        all.extend(look(g.join("vtt"), &of_scene, ""));
        // Moments are in a folder for each scene.
        let dirs: Vec<String> = std::fs::read_dir(g.join("markers")).into_iter().flatten().filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
        all.par_extend(dirs.into_par_iter().flat_map(|d| look(g.join("markers").join(&d), &|n| n.ends_with(".jpg") || n.ends_with(".mp4"), &format!("markers/{d}/"))));
        all
    };
    // On a network disk this is mostly waiting, so many at once.
    let all = match rayon::ThreadPoolBuilder::new().num_threads(32).build() { Ok(p) => p.install(work), Err(_) => work() };
    let locked = all.iter().filter(|x| x.1.is_none()).count();
    let all: std::collections::HashMap<String, u64> = all.into_iter().filter_map(|(n, size)| Some((n, size?))).collect();
    let took = started.elapsed().as_secs_f64();
    if locked > 0 { tracing::warn!("Stash's files: {} found, {locked} that this program may not read, which are made again ({took:.1} s)", all.len()); }
    else { tracing::info!("Stash's files: {} found ({took:.1} s)", all.len()); }
    // Another folder may have been chosen meanwhile.
    if a.generated().as_ref() == Some(&g) { *a.made.write().unwrap() = std::sync::Arc::new(all); *listed = Some(g); }
}
/// How large a file Stash made is, from the list made at start if it is in there.
pub fn made_size(a: &App, p: &std::path::Path) -> u64 {
    let listed = || {
        let parts: Vec<&str> = p.strip_prefix(a.generated()?).ok()?.iter().filter_map(|x| x.to_str()).collect();
        a.made().get(&if parts[0] == "markers" { parts.join("/") } else { parts[parts.len() - 1].to_string() }).copied()
    };
    listed().unwrap_or_else(|| std::fs::metadata(p).map_or(0, |m| m.len()))
}
/// Whether a file Stash made is there, and may be read.
pub fn usable(p: &std::path::Path) -> bool { std::fs::metadata(p).is_ok_and(|m| m.is_file() && crate::system::readable(&m)) }
/// Keeps the words a scene is found by up to date.
pub const WORDS: &str = "INSERT INTO scenes_fts(rowid,title,performers,studio,path,details) SELECT s.id,coalesce(s.title,''),
        coalesce((SELECT group_concat(p.name,' ') FROM scene_performers x JOIN performers p ON p.id=x.performer_id WHERE x.scene_id=s.id),''),
        coalesce((SELECT name FROM studios WHERE id=s.studio_id),''),
        coalesce((SELECT iif(d.path='','',d.path||'/')||f.name FROM files f JOIN folders d ON d.id=f.folder_id WHERE f.id=s.file_id),''),coalesce(s.details,'') FROM scenes s";
pub fn words_changed(c: &Connection, scene: i64) -> Result<()> {
    c.prepare_cached("DELETE FROM scenes_fts WHERE rowid=?1")?.execute([scene])?;
    c.prepare_cached(&format!("{WORDS} WHERE s.id=?1"))?.execute([scene])?;
    Ok(())
}

/// Previews and timeline pictures Stash made earlier, read from where it keeps them.
fn from_stash(a: &App, hash: &str, folder: &str, end: &str) -> Option<PathBuf> {
    if !hash.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let name = format!("{hash}{end}");
    let path = a.generated()?.join(folder).join(&name);
    // Asking a network disk about every card in a list is slow, so what is known to be there isn't asked again.
    let known = a.made().contains_key(&name);
    (known || usable(&path)).then_some(path)
}
fn our_own(a: &App, what: &str, hash: &str, end: &str) -> Option<PathBuf> { if hash.len() < 2 || !hash.is_ascii() { return None; } Some(crate::work::made_file(a, what, hash, end)).filter(|p| p.is_file()) }
pub fn preview_file(a: &App, hash: &str) -> Option<PathBuf> { our_own(a, "previews", hash, "mp4").or_else(|| from_stash(a, hash, "screenshots", ".mp4")) }
pub fn sprite_file(a: &App, hash: &str) -> Option<PathBuf> { our_own(a, "sprites", hash, "jpg").or_else(|| from_stash(a, hash, "vtt", "_sprite.jpg")) }

/// Pictures have no owner of their own: someone sees one if they see something that uses it.
pub fn sees_picture(a: &App, who: &Who, hash: &str) -> Result<bool> {
    if who.viewer.sees_all() { return Ok(stash::picture(&a.folders.path("pictures"), hash).exists() || a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM pictures WHERE hash=?1")?.exists([hash])?))?); }
    a.db.read(|c| {
        let mut q = c.prepare_cached("SELECT 'scene',id FROM scenes WHERE cover=?1 UNION ALL SELECT 'performers',id FROM performers WHERE picture=?1 UNION ALL SELECT 'studio',id FROM studios WHERE picture=?1 UNION ALL SELECT 'tags',id FROM tags WHERE picture=?1")?;
        let mut used: Vec<(String, i64)> = q.query_map([hash], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        // The other of the two, where a plugin made a sharper one: whoever may choose between them sees both.
        if used.is_empty() && who.must_edit().is_ok() {
            used = c.prepare_cached("SELECT CASE item_kind WHEN 'performer' THEN 'performers' ELSE item_kind END,item_id FROM plugin_media WHERE kind='better-picture' AND ?1 IN (photo,hash)")?.query_map([hash], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        }
        if used.iter().any(|(kind, id)| if kind == "scene" { a.index.can_see(&who.viewer, *id) } else { a.index.name(c, &who.viewer, kind, *id).is_some() }) { return Ok(true) }
        crate::examples::sees(a, c, who, hash)
    })
}
