//! Performers: a list to browse, and everything about one.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::problem::{Json, Path, Query, R};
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

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(list)).routes(routes!(one)) }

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
}
/// Everything about one performer
#[utoipa::path(get, path = "/performers/{id}", tag = "Performers", params(("id" = i64, Path)), responses((status = 200, body = Performer)))]
async fn one(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<Performer>> {
    blocking(move || a.db.read(|c| {
        let Some((_, _, _, scenes, _)) = a.index.performers(c, &who.viewer, "").into_iter().find(|p| p.0 == id) else { return Ok(found(None)?) };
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
                    breast_type: t(19)?, tattoos: t(20)?, piercings: t(21)?, details: t(22)?, links: vec![], tags: vec![], services: vec![], scenes, my: MyPerson::default(),
                })
            }).optional()?;
        let Some(mut p) = p else { return Ok(found(None)?) };
        p.aliases = c.prepare_cached("SELECT alias FROM aliases WHERE kind='performer' AND item=?1 ORDER BY alias")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        p.links = c.prepare_cached("SELECT url FROM links WHERE kind='performer' AND item=?1 ORDER BY position")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        p.tags = c.prepare_cached("SELECT t.id,t.name FROM performer_tags x JOIN tags t ON t.id=x.tag_id WHERE x.performer_id=?1 ORDER BY t.name")?.query_map([id], |r| Ok(Ref { id: r.get(0)?, name: r.get(1)? }))?.collect::<rusqlite::Result<_>>()?;
        p.services = c.prepare_cached("SELECT service,id FROM external_ids WHERE kind='performer' AND item=?1 ORDER BY service")?.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter().map(|(s, i)| crate::scenes::Service { name: services::name(&s), page: services::person_page(&s, &i), service: s, id: i }).collect();
        p.my = mine(c, who.viewer.person)?.remove(&id).unwrap_or_default();
        Ok(Json(p))
    })).await
}
