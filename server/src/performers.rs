//! Performers: a list to browse, and everything about one.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::problem::{Json, Path, Problem, Query, R};
use crate::scenes::Ref;
use crate::{App, body, index, services};
use anyhow::Result;
use axum::extract::State;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> {
    OpenApiRouter::new().routes(routes!(list)).routes(routes!(one, edit))
        .merge(OpenApiRouter::new().routes(routes!(photo)).layer(axum::extract::DefaultBodyLimit::max(PHOTO_MOST)))
}
const PHOTO_MOST: usize = 30 << 20;

#[derive(Serialize, ToSchema)]
pub struct PersonCard {
    pub id: i64, pub name: String, /** For `/pictures/{hash}` */ pub picture: Option<String>, pub gender: Option<String>,
    /** Now, or when they died */ pub age: Option<i64>, pub died: bool, /** Scenes with them that you can see */ pub scenes: u64,
    /** The other name the words fit, when it wasn't the name */ pub also: Option<String>, pub my: MyPerson,
}
#[derive(Serialize, ToSchema, Default)]
pub struct MyPerson { #[schema(example = 80)] pub rating: Option<i64>, pub favorite: bool }
#[derive(Serialize, ToSchema)]
pub struct People { pub items: Vec<PersonCard>, pub total: usize }

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Look {
    /** Words in a name or another name */ #[serde(default)] q: String,
    /** `scenes` (the default), `name`, `age`, `added` or `rating` */ #[serde(default)] sort: Option<String>, #[serde(default)] desc: Option<bool>,
    /** Only these genders, such as `FEMALE,TRANSGENDER_FEMALE`. Left out, those not hidden in my settings (`hide_genders`); `all` for everyone */ #[serde(default)] gender: Option<String>,
    /** Only favourites */ #[serde(default)] favorites: bool,
    #[serde(default)] offset: usize, /** 60 if left out, at most 500 */ #[serde(default)] limit: Option<usize>,
}
struct Row { born: Option<String>, died: Option<String>, gender: Option<String>, added: i64 }
fn rows(c: &Connection) -> Result<HashMap<i64, Row>> {
    Ok(c.prepare_cached("SELECT id,birthdate,death_date,gender,created_at FROM performers")?.query_map([], |r| Ok((r.get(0)?, Row { born: r.get(1)?, died: r.get(2)?, gender: r.get(3)?, added: r.get(4)? })))?.collect::<rusqlite::Result<_>>()?)
}
fn mine(c: &Connection, who: i64) -> Result<HashMap<i64, MyPerson>> {
    let mut m: HashMap<i64, MyPerson> = HashMap::new();
    for (i, r) in c.prepare_cached("SELECT item,rating FROM ratings WHERE person_id=?1 AND kind='performer'")?.query_map([who], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()? { m.entry(i).or_default().rating = Some(r); }
    for i in c.prepare_cached("SELECT item FROM favorites WHERE person_id=?1 AND kind='performer'")?.query_map([who], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()? { m.entry(i).or_default().favorite = true; }
    Ok(m)
}
/// Today's date as `YYYY-MM-DD`, in UTC: a day either way doesn't change an age much.
fn today() -> String { let d = crate::db::now() / 86_400; let (y, m, dd) = civil(d); format!("{y:04}-{m:02}-{dd:02}") }
/// Days since 1970 as a date (Howard Hinnant's algorithm).
fn civil(z: i64) -> (i64, i64, i64) { let z = z + 719_468; let era = z.div_euclid(146_097); let doe = z - era * 146_097; let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153; let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 }; (yoe + era * 400 + (m <= 2) as i64, m, d) }
fn age_of(r: &Row) -> Option<i64> { r.born.as_deref().and_then(|b| index::age(b, r.died.as_deref().unwrap_or(&today()))).map(|a| a as i64) }

/// Performers, with how many scenes you can see with each
#[utoipa::path(get, path = "/performers", tag = "Performers", params(Look), responses((status = 200, body = People)))]
async fn list(State(a): S, who: Who, Query(q): Query<Look>) -> R<Json<People>> {
    blocking(move || a.db.read(|c| {
        let (rows, my) = (rows(c)?, mine(c, who.viewer.person)?);
        let genders: Option<Vec<String>> = q.gender.as_ref().filter(|g| *g != "all").map(|g| g.split(',').map(|x| x.trim().to_uppercase()).filter(|x| !x.is_empty()).collect());
        // Someone who hides some genders doesn't see them listed, unless they ask for them. Unknown genders stay.
        let hidden: Vec<String> = if q.gender.is_some() { vec![] } else {
            let s: String = c.query_row("SELECT coalesce(json_extract(settings,'$.hide_genders'),'[]') FROM people WHERE id=?1", [who.viewer.person], |r| r.get(0))?;
            serde_json::from_str(&s).unwrap_or_default()
        };
        let mut all: Vec<PersonCard> = a.index.performers(c, &who.viewer, &q.q).into_iter().filter_map(|(id, name, picture, scenes, also)| {
            let r = rows.get(&id)?;
            if genders.as_ref().is_some_and(|g| !g.iter().any(|x| Some(x) == r.gender.as_ref())) { return None; }
            if r.gender.as_ref().is_some_and(|g| hidden.contains(g)) { return None; }
            let my = my.get(&id).map(|m| MyPerson { rating: m.rating, favorite: m.favorite }).unwrap_or_default();
            if q.favorites && !my.favorite { return None; }
            Some(PersonCard { id, name, picture, gender: r.gender.clone(), age: age_of(r), died: r.died.is_some(), scenes, also, my })
        }).collect();
        let sort = q.sort.as_deref().unwrap_or("scenes");
        let added = |p: &PersonCard| rows.get(&p.id).map_or(0, |r| r.added);
        // Most first unless asked otherwise, except for names and ages, which read upwards. Unknown ages and ratings go last either way.
        let desc = q.desc.unwrap_or(!matches!(sort, "name" | "age"));
        all.sort_by(|x, y| {
            let o = match sort {
                "name" => x.name.to_lowercase().cmp(&y.name.to_lowercase()),
                "age" => return x.age.is_none().cmp(&y.age.is_none()).then(if desc { y.age.cmp(&x.age) } else { x.age.cmp(&y.age) }),
                "added" => added(x).cmp(&added(y)),
                "rating" => return x.my.rating.is_none().cmp(&y.my.rating.is_none()).then(if desc { y.my.rating.cmp(&x.my.rating) } else { x.my.rating.cmp(&y.my.rating) }).then(y.scenes.cmp(&x.scenes)),
                _ => x.scenes.cmp(&y.scenes),
            };
            (if desc { o.reverse() } else { o }).then_with(|| x.name.to_lowercase().cmp(&y.name.to_lowercase()))
        });
        let total = all.len();
        let items = all.into_iter().skip(q.offset).take(q.limit.unwrap_or(60).min(500)).collect();
        Ok(Json(People { items, total }))
    })).await
}

#[derive(Serialize, ToSchema)]
pub struct Performer {
    pub id: i64, pub name: String, pub disambiguation: Option<String>, /** Other names */ pub aliases: Vec<String>, pub picture: Option<String>,
    pub gender: Option<String>, pub birthdate: Option<String>, pub death_date: Option<String>, /** Now, or when they died */ pub age: Option<i64>,
    pub career_start: Option<String>, pub career_end: Option<String>, /** Two letters, such as `SE` */ pub country: Option<String>, pub ethnicity: Option<String>,
    pub eye_color: Option<String>, pub hair_color: Option<String>, pub height_cm: Option<i64>, pub weight_kg: Option<i64>,
    /** As given */ pub measurements: Option<String>, pub bust: Option<i64>, pub cup: Option<String>, pub waist: Option<i64>, pub hips: Option<i64>,
    pub breast_type: Option<String>, pub tattoos: Option<String>, pub piercings: Option<String>, pub details: Option<String>,
    /** Worked out from height and measurements */ pub body: body::Body,
    pub links: Vec<String>, pub tags: Vec<Ref>, /** At StashDB and the others */ pub services: Vec<crate::scenes::Service>,
    /** Scenes with them that you can see */ pub scenes: u64, pub my: MyPerson,
    /** Whether to show the icons of linked sites, from `/link-icon` */ pub link_icons: bool,
}
/// Everything about one performer
#[utoipa::path(get, path = "/performers/{id}", tag = "Performers", params(("id" = i64, Path)), responses((status = 200, body = Performer)))]
async fn one(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<Performer>> {
    blocking(move || Ok(Json(found(load(&a, &who, id)?)?))).await
}
fn load(a: &App, who: &Who, id: i64) -> Result<Option<Performer>> {
    a.db.read(|c| {
        let Some((_, _, _, scenes, _)) = a.index.performers(c, &who.viewer, "").into_iter().find(|p| p.0 == id) else { return Ok(None) };
        type Text = Option<String>;
        let p = c.prepare_cached("SELECT name,disambiguation,picture,gender,birthdate,death_date,career_start,career_end,country,ethnicity,eye_color,hair_color,height_cm,weight_kg,measurements,bust,cup,waist,hips,breast_type,tattoos,piercings,details FROM performers WHERE id=?1")?
            .query_row([id], |r| {
                let t = |i: usize| r.get::<_, Text>(i);
                let n = |i: usize| r.get::<_, Option<i64>>(i);
                let (birthdate, death_date) = (t(4)?, t(5)?);
                let row = Row { born: birthdate.clone(), died: death_date.clone(), gender: None, added: 0 };
                let (height_cm, bust, cup, waist, hips) = (n(12)?, n(15)?, t(16)?, n(17)?, n(18)?);
                Ok(Performer {
                    id, name: r.get(0)?, disambiguation: t(1)?, aliases: vec![], picture: t(2)?, gender: t(3)?, age: age_of(&row), birthdate, death_date, career_start: t(6)?, career_end: t(7)?,
                    country: t(8)?, ethnicity: t(9)?, eye_color: t(10)?, hair_color: t(11)?, height_cm, weight_kg: n(13)?, measurements: t(14)?,
                    body: body::body(height_cm, bust, cup.as_deref().and_then(body::cup), waist, hips), bust, cup, waist, hips,
                    breast_type: t(19)?, tattoos: t(20)?, piercings: t(21)?, details: t(22)?, links: vec![], tags: vec![], services: vec![], scenes, my: MyPerson::default(), link_icons: false,
                })
            }).optional()?;
        let Some(mut p) = p else { return Ok(None) };
        p.aliases = c.prepare_cached("SELECT alias FROM aliases WHERE kind='performer' AND item=?1 ORDER BY alias")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        p.links = c.prepare_cached("SELECT url FROM links WHERE kind='performer' AND item=?1 ORDER BY position")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        p.tags = c.prepare_cached("SELECT t.id,t.name FROM performer_tags x JOIN tags t ON t.id=x.tag_id WHERE x.performer_id=?1 ORDER BY t.name")?.query_map([id], |r| Ok(Ref { id: r.get(0)?, name: r.get(1)? }))?.collect::<rusqlite::Result<_>>()?;
        p.services = c.prepare_cached("SELECT service,id FROM external_ids WHERE kind='performer' AND item=?1 ORDER BY service")?.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter().map(|(s, i)| crate::scenes::Service { name: services::name(&s), page: services::person_page(&s, &i), service: s, id: i }).collect();
        p.my = mine(c, who.viewer.person)?.remove(&id).unwrap_or_default();
        p.link_icons = a.work.settings().link_icons;
        Ok(Some(p))
    })
}

/// Left out: unchanged. `null`: emptied.
fn given<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> { Option::<T>::deserialize(d).map(Some) }
pub const GENDERS: [&str; 6] = ["FEMALE", "MALE", "TRANSGENDER_FEMALE", "TRANSGENDER_MALE", "INTERSEX", "NON_BINARY"];

#[derive(Deserialize, ToSchema, Default)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"name": "Ada Birch", "aliases": ["Ada B"], "height_cm": 172}))]
pub struct PerformerEdit {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub disambiguation: Option<Option<String>>,
    /** All their other names: the list replaces the one there is */ #[serde(default)] pub aliases: Option<Vec<String>>,
    /** One of `FEMALE`, `MALE`, `TRANSGENDER_FEMALE`, `TRANSGENDER_MALE`, `INTERSEX`, `NON_BINARY` */ #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub gender: Option<Option<String>>,
    /** `YYYY-MM-DD`, or only the year or month */ #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub birthdate: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub death_date: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub career_start: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub career_end: Option<Option<String>>,
    /** Two letters, such as `SE` */ #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub country: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub ethnicity: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub eye_color: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub hair_color: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<i64>)] pub height_cm: Option<Option<i64>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<i64>)] pub weight_kg: Option<Option<i64>>,
    /** Such as `34C-25-36`; bust, cup, waist and hips are read from it */ #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub measurements: Option<Option<String>>,
    /** `Natural` or `Fake` */ #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub breast_type: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub tattoos: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub piercings: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")] #[schema(value_type = Option<String>)] pub details: Option<Option<String>>,
    #[serde(default)] pub links: Option<Vec<String>>,
    /** Tags that are here, by id */ #[serde(default)] pub tags: Option<Vec<i64>>,
}
#[derive(Serialize, ToSchema)]
pub struct PerformerEdited { /** To undo it with `/runs/{id}/undo`. None when nothing changed */ pub run: Option<i64>, pub performer: Performer }

fn bad(field: &str, m: impl Into<String>) -> Problem {
    const ALL: [&str; 24] = ["name", "disambiguation", "aliases", "gender", "birthdate", "death_date", "career_start", "career_end", "country", "ethnicity", "eye_color", "hair_color", "height_cm", "weight_kg", "measurements", "breast_type", "tattoos", "piercings", "details", "links", "tags", "picture", "performer", "photo"];
    Problem::field(ALL.into_iter().find(|f| *f == field).unwrap_or("performer"), m)
}
fn words(field: &str, v: Option<String>, most: usize) -> Result<serde_json::Value, Problem> {
    let v = v.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    if let Some(t) = &v { if t.chars().count() > most { return Err(bad(field, format!("at most {most} characters"))); } }
    Ok(v.map_or(serde_json::Value::Null, Into::into))
}
fn date(field: &str, v: Option<String>) -> Result<serde_json::Value, Problem> {
    let v = words(field, v, 10)?;
    if let Some(t) = v.as_str() {
        let ok = [4, 7, 10].contains(&t.len()) && t.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() });
        if !ok { return Err(bad(field, "a date like 1990-05-31, or only the year or month")); }
    }
    Ok(v)
}
fn number(field: &str, v: Option<i64>, least: i64, most: i64) -> Result<serde_json::Value, Problem> {
    match v { Some(n) if !(least..=most).contains(&n) => Err(bad(field, format!("between {least} and {most}"))), Some(n) => Ok(n.into()), None => Ok(serde_json::Value::Null) }
}

/// Changes a performer. Only what is sent changes; all of it can be undone at once
#[utoipa::path(patch, path = "/performers/{id}", tag = "Performers", params(("id" = i64, Path)), request_body = PerformerEdit, responses((status = 200, body = PerformerEdited)))]
async fn edit(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<PerformerEdit>) -> R<Json<PerformerEdited>> {
    who.must_edit()?;
    blocking(move || {
        found(load(&a, &who, id)?)?;
        // Nobody learns what is hidden by sending its id.
        found(a.db.read(|c| Ok(b.tags.iter().flatten().all(|t| a.index.name(c, &who.viewer, "tags", *t).is_some())))?.then_some(()))?;
        let mut set: Vec<(&str, serde_json::Value)> = vec![];
        if let Some(n) = b.name { let n = words("name", Some(n), 200)?; if n.is_null() { return Err(bad("name", "a performer needs a name").into()); } set.push(("name", n)); }
        for (f, v, most) in [("disambiguation", b.disambiguation, 200), ("ethnicity", b.ethnicity, 60), ("eye_color", b.eye_color, 60), ("hair_color", b.hair_color, 60), ("measurements", b.measurements, 40), ("tattoos", b.tattoos, 2000), ("piercings", b.piercings, 2000), ("details", b.details, 20_000)] {
            if let Some(v) = v { set.push((f, words(f, v, most)?)); }
        }
        for (f, v) in [("birthdate", b.birthdate), ("death_date", b.death_date), ("career_start", b.career_start), ("career_end", b.career_end)] { if let Some(v) = v { set.push((f, date(f, v)?)); } }
        if let Some(g) = b.gender {
            let g = words("gender", g, 30)?.as_str().map(str::to_uppercase);
            if g.as_deref().is_some_and(|g| !GENDERS.contains(&g)) { return Err(bad("gender", format!("one of {}", GENDERS.join(", "))).into()); }
            set.push(("gender", g.map_or(serde_json::Value::Null, Into::into)));
        }
        if let Some(t) = b.breast_type {
            let t = words("breast_type", t, 20)?.as_str().map(|t| { let t = t.to_lowercase(); t[..1].to_uppercase() + &t[1..] });
            if t.as_deref().is_some_and(|t| !["Natural", "Fake", "Na"].contains(&t)) { return Err(bad("breast_type", "Natural or Fake").into()); }
            set.push(("breast_type", t.filter(|t| t != "Na").map_or(serde_json::Value::Null, Into::into)));
        }
        if let Some(c) = b.country { let c = words("country", c, 60)?; set.push(("country", c.as_str().map(|c| if c.len() == 2 { c.to_uppercase() } else { c.to_string() }).map_or(serde_json::Value::Null, Into::into))); }
        if let Some(h) = b.height_cm { set.push(("height_cm", number("height_cm", h, 50, 260)?)); }
        if let Some(w) = b.weight_kg { set.push(("weight_kg", number("weight_kg", w, 20, 400)?)); }
        if let Some(l) = b.aliases {
            if l.len() > 200 { return Err(bad("aliases", "at most 200").into()); }
            let mut all: Vec<String> = vec![];
            for x in l { if let serde_json::Value::String(x) = words("aliases", Some(x), 200)? { if !all.iter().any(|y| y.eq_ignore_ascii_case(&x)) { all.push(x); } } }
            all.sort_by_key(|x| x.to_lowercase());
            set.push(("aliases", all.into()));
        }
        if let Some(l) = b.links {
            if l.len() > 50 { return Err(bad("links", "at most 50").into()); }
            let mut all: Vec<String> = vec![];
            for x in l.iter().map(|x| x.trim()).filter(|x| !x.is_empty()) {
                if !(x.starts_with("https://") || x.starts_with("http://")) || x.len() > 2000 || url::Url::parse(x).is_err() { return Err(bad("links", format!("{x} isn't a link")).into()); }
                if !all.iter().any(|y| y == x) { all.push(x.into()); }
            }
            set.push(("links", all.into()));
        }
        if let Some(mut t) = b.tags { if t.len() > 500 { return Err(bad("tags", "at most 500").into()); } t.sort(); t.dedup(); set.push(("tags", t.into())); }
        let run = save(&a, who.id, id, set)?;
        Ok(Json(PerformerEdited { run, performer: found(load(&a, &who, id)?)? }))
    }).await
}
/// Changes what was sent as one run, marked as the person's own. Search words of their scenes follow a new name.
fn save(a: &App, who: i64, id: i64, set: Vec<(&str, serde_json::Value)>) -> Result<Option<i64>> {
    let run = a.db.write(|c| {
        let r = crate::lookup::new_run(c, Some(who), "Edit performer")?;
        let you = format!("person {who}");
        let mine = crate::lookup::Run { c, id: r, from: &you };
        for (f, v) in set { mine.set("performer", id, f, v)?; }
        if !c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1")?.exists([r])? { c.execute("DELETE FROM runs WHERE id=?1", [r])?; return Ok(None); }
        c.execute("UPDATE performers SET updated_at=?2 WHERE id=?1", [id, crate::db::now()])?;
        if c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1 AND field IN ('name','aliases')")?.exists([r])? {
            for s in c.prepare("SELECT scene_id FROM scene_performers WHERE performer_id=?1")?.query_map([id], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()? { crate::scenes::words_changed(c, s)?; }
        }
        Ok(Some(r))
    })?;
    if run.is_some() { a.names_changed()?; }
    Ok(run)
}

/// A new photo, sent as the picture itself (JPEG, PNG, WebP or GIF, at most 30 MB). It can be undone like any change
#[utoipa::path(put, path = "/performers/{id}/picture", tag = "Performers", params(("id" = i64, Path)), request_body(content = Vec<u8>, content_type = "image/*"), responses((status = 200, body = PerformerEdited)))]
async fn photo(State(a): S, who: Who, Path(id): Path<i64>, body: axum::body::Bytes) -> R<Json<PerformerEdited>> {
    who.must_edit()?;
    blocking(move || {
        found(load(&a, &who, id)?)?;
        let kept = crate::pictures::Kept::new(&a, &body).map_err(|_| bad("picture", "This isn't a picture Alcova can read"))?;
        a.db.write(|c| kept.note(c))?;
        let run = save(&a, who.id, id, vec![("picture", kept.hash.clone().into())])?;
        Ok(Json(PerformerEdited { run, performer: found(load(&a, &who, id)?)? }))
    }).await
}
