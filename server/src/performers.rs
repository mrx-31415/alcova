//! Performers: a list to browse, and everything about one.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::problem::{Json, Path, Problem, Query, R};
use crate::scenes::Ref;
use crate::{App, body, index, index::Viewer, services};
use anyhow::Result;
use axum::extract::State;
use rusqlite::{Connection, OptionalExtension};
use serde_json::json;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> {
    OpenApiRouter::new().routes(routes!(list)).routes(routes!(one, edit)).routes(routes!(look_up)).routes(routes!(query)).routes(routes!(facets))
        .merge(OpenApiRouter::new().routes(routes!(photo)).layer(axum::extract::DefaultBodyLimit::max(PHOTO_MOST)))
}
const PHOTO_MOST: usize = 30 << 20;

#[derive(Serialize, ToSchema)]
pub struct PersonCard {
    pub id: i64, pub name: String, /** For `/pictures/{hash}` */ pub picture: Option<String>, pub gender: Option<String>,
    /** Now, or when they died */ pub age: Option<i64>, pub died: bool, /** Scenes with them that you can see */ pub scenes: u64,
    /** The other name the words fit, when it wasn't the name */ pub also: Option<String>, pub my: MyPerson,
    /** A moving portrait to play where the photo is, made by a plugin */ pub clip: Option<crate::plugins::Clip>,
}
#[derive(Serialize, ToSchema, Default)]
pub struct MyPerson { #[schema(example = 80)] pub rating: Option<i64>, pub favorite: bool, /** Sparks I gave them, with those of scenes they are in that were for nobody in particular */ pub sparks: i64 }
#[derive(Serialize, ToSchema)]
pub struct People { pub items: Vec<PersonCard>, pub total: usize }

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Look {
    /** Words in a name or another name */ #[serde(default)] q: String,
    /** `scenes` (the default), `name`, `age`, `added`, `rating`, `sparks` or `photo_size` */ #[serde(default)] sort: Option<String>, #[serde(default)] desc: Option<bool>,
    /** Only these genders, such as `FEMALE,TRANSGENDER_FEMALE`, and those whose gender isn't known. Left out, those not hidden in my settings (`hide_genders`); `all` for everyone */ #[serde(default)] gender: Option<String>,
    /** Only favourites */ #[serde(default)] favorites: bool,
    #[serde(default)] offset: usize, /** 60 if left out, at most 500 */ #[serde(default)] limit: Option<usize>,
}
/// What the list can be filtered and sorted by, about each performer.
struct Row {
    born: Option<String>, died: Option<String>, gender: Option<String>, added: i64, height: Option<i64>, weight: Option<i64>, bust: Option<i64>, cup: Option<i64>, waist: Option<i64>, hips: Option<i64>,
    kind: Option<String>, hair: Option<String>, eyes: Option<String>, ethnicity: Option<String>, country: Option<String>, tattoos: bool, piercings: bool, from: Option<i64>, until: Option<i64>, photo: bool, photo_size: Option<i64>, body: body::Body,
}
fn rows(c: &Connection) -> Result<HashMap<i64, Row>> {
    let year = |d: Option<String>| d.and_then(|d| d.get(..4).and_then(|y| y.parse().ok()));
    Ok(c.prepare_cached("SELECT p.id,birthdate,death_date,gender,created_at,height_cm,weight_kg,bust,cup,waist,hips,breast_type,hair_color,eye_color,ethnicity,country,tattoos,piercings,career_start,career_end,picture IS NOT NULL,
        CASE WHEN im.width>0 AND im.height>0 THEN max(im.width,im.height) END FROM performers p LEFT JOIN pictures im ON im.hash=p.picture")?
        .query_map([], |r| {
            let (height, bust, cup, waist, hips) = (r.get(5)?, r.get(7)?, r.get::<_, Option<String>>(8)?.and_then(|c| body::cup(&c)), r.get(9)?, r.get(10)?);
            let marked = |i: usize| -> rusqlite::Result<bool> { Ok(r.get::<_, Option<String>>(i)?.is_some_and(|t| !t.trim().is_empty() && !t.eq_ignore_ascii_case("none"))) };
            Ok((r.get(0)?, Row { born: r.get(1)?, died: r.get(2)?, gender: r.get(3)?, added: r.get(4)?, height, weight: r.get(6)?, bust, cup, waist, hips, kind: r.get(11)?, hair: r.get(12)?, eyes: r.get(13)?, ethnicity: r.get(14)?,
                country: r.get(15)?, tattoos: marked(16)?, piercings: marked(17)?, from: year(r.get(18)?), until: year(r.get(19)?), photo: r.get(20)?, photo_size: r.get(21)?, body: body::body(r.get::<_, Option<String>>(3)?.as_deref(), height, bust, cup, waist, hips) }))
        })?.collect::<rusqlite::Result<_>>()?)
}
fn mine(a: &App, c: &Connection, who: &Viewer) -> Result<HashMap<i64, MyPerson>> {
    let mut m: HashMap<i64, MyPerson> = HashMap::new();
    for (i, n) in crate::sparks::of_performers(a, c, who)? { m.entry(i).or_default().sparks = n; }
    let who = who.profile;
    for (i, r) in c.prepare_cached("SELECT item,rating FROM ratings WHERE profile_id=?1 AND kind='performer'")?.query_map([who], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()? { m.entry(i).or_default().rating = Some(r); }
    for i in c.prepare_cached("SELECT item FROM favorites WHERE profile_id=?1 AND kind='performer'")?.query_map([who], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()? { m.entry(i).or_default().favorite = true; }
    Ok(m)
}
/// Today's date as `YYYY-MM-DD`, in UTC: a day either way doesn't change an age much.
fn today() -> String { let d = crate::db::now() / 86_400; let (y, m, dd) = civil(d); format!("{y:04}-{m:02}-{dd:02}") }
/// Days since 1970 as a date (Howard Hinnant's algorithm).
fn civil(z: i64) -> (i64, i64, i64) { let z = z + 719_468; let era = z.div_euclid(146_097); let doe = z - era * 146_097; let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153; let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 }; (yoe + era * 400 + (m <= 2) as i64, m, d) }
fn age_of(r: &Row) -> Option<i64> { age(r.born.as_deref(), r.died.as_deref()) }
fn age(born: Option<&str>, died: Option<&str>) -> Option<i64> { born.and_then(|b| index::age(b, died.unwrap_or(&today()))).map(|a| a as i64) }

/// From and to, both included. Either can be left out.
#[derive(Serialize, Deserialize, ToSchema, Default, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Between { #[serde(default)] pub from: Option<f64>, #[serde(default)] pub to: Option<f64> }
impl Between {
    /// Someone of whom it isn't known doesn't fit a range that was asked for.
    fn fits(r: &Option<Self>, v: Option<f64>) -> bool { r.is_none_or(|r| (r.from.is_none() && r.to.is_none()) || v.is_some_and(|v| r.from.is_none_or(|f| v >= f) && r.to.is_none_or(|t| v <= t))) }
}
/// What can be missing about a performer.
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Lack { Photo, Birthdate, /** Not tied to an entry at any database */ Database }
/// Something asked of a custom field.
#[derive(Serialize, Deserialize, ToSchema, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CustomTest { #[schema(example = "agent")] pub field: String, /** `contains`, `eq`, `gt`, `gte`, `lt`, `lte`, `between` or `is_null` */ #[schema(example = "contains")] pub op: String, /** A number or text, or for `between` two numbers */ #[serde(default)] #[schema(value_type = Option<crate::custom::CustomWant>)] pub value: serde_json::Value, /** Those it doesn't fit */ #[serde(default)] pub not: bool }
/// What performers to list, and in what order. Everything left out lets everyone through.
#[derive(Serialize, Deserialize, ToSchema, Default, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"sort": "name", "age": {"from": 25, "to": 35}, "hair": ["Red"], "breast_type": ["Natural"]}))]
pub struct PeopleQuery {
    /** Words in a name or another name */ #[serde(default)] pub q: String,
    /** `scenes` (the default), `name`, `age`, `added`, `rating`, `height` or `photo_size` */ #[serde(default)] pub sort: Option<String>, #[serde(default)] pub desc: Option<bool>,
    /** Only these genders, and those whose gender isn't known. Left out, those not hidden in my settings (`hide_genders`) */ #[serde(default)] pub gender: Option<Vec<String>>,
    #[serde(default)] pub favorites: bool,
    /** Now, or when they died */ #[serde(default)] pub age: Option<Between>,
    #[serde(default)] pub height_cm: Option<Between>, #[serde(default)] pub weight_kg: Option<Between>,
    /** Longest side of the original photo, in pixels. A missing or unknown size does not match a bound. */ #[serde(default)] pub photo_size: Option<Between>,
    /** Whether there is a photo whose size is unknown */ #[serde(default)] pub photo_size_unknown: Option<bool>,
    /** Band, in inches */ #[serde(default)] pub bust: Option<Between>, /** In steps: 0 is AA, 1 A, 4 D, 5 DD or E */ #[serde(default)] pub cup: Option<Between>,
    #[serde(default)] pub waist: Option<Between>, #[serde(default)] pub hips: Option<Between>,
    /** `Natural`, `Fake` */ #[serde(default)] pub breast_type: Option<Vec<String>>,
    /** Worked out from measurements: `Small`, `Medium`, `Large`, `Very large` */ #[serde(default)] pub breasts: Option<Vec<String>>, #[serde(default)] pub butt: Option<Vec<String>>,
    /** By FFIT: `Hourglass`, `Bottom hourglass`, `Top hourglass`, `Spoon`, `Triangle`, `Inverted triangle`, `Rectangle` */ #[serde(default)] pub shape: Option<Vec<String>>, /** Height as StashDB groups it, by gender: `Tiny` (women), `Short`, `Average`, `Tall` */ #[serde(default)] pub build: Option<Vec<String>>,
    /** As `/performers/facets` lists them */ #[serde(default)] pub hair: Option<Vec<String>>, #[serde(default)] pub eyes: Option<Vec<String>>, #[serde(default)] pub ethnicity: Option<Vec<String>>, #[serde(default)] pub country: Option<Vec<String>>,
    /** Has any of these tags */ #[serde(default)] pub tags: Option<Vec<i64>>,
    #[serde(default)] pub tattoos: Option<bool>, #[serde(default)] pub piercings: Option<bool>, /** Alive as far as is known */ #[serde(default)] pub alive: Option<bool>,
    /** Tied to an entry at a database */ #[serde(default)] pub linked: Option<bool>, #[serde(default)] pub photo: Option<bool>,
    /** Lacks at least one of these */ #[serde(default, skip_serializing_if = "Option::is_none")] pub missing: Option<Vec<Lack>>,
    /** Scenes with them that you can see */ #[serde(default)] pub scenes: Option<Between>, /** Mine, 1 to 100 */ #[serde(default)] pub rating: Option<Between>, /** Sparks I gave them */ #[serde(default, skip_serializing_if = "Option::is_none")] pub sparks: Option<Between>,
    /** A filter as `/scenes/query` takes it: only those who are in a scene you can see that fits all of it */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(value_type = Option<Object>)] pub in_scenes: Option<serde_json::Value>,
    /** Active at some time in these years */ #[serde(default)] pub active: Option<Between>,
    /** All of these have to fit */ #[serde(default, skip_serializing_if = "Vec::is_empty")] pub custom: Vec<CustomTest>,
    #[serde(default)] pub offset: usize, /** 60 if left out, at most 500 */ #[serde(default)] pub limit: Option<usize>,
}
fn one_of(want: &Option<Vec<String>>, v: Option<&str>) -> bool { want.as_ref().is_none_or(|w| w.is_empty() || v.is_some_and(|v| w.iter().any(|x| x.eq_ignore_ascii_case(v)))) }
fn yes(want: Option<bool>, v: bool) -> bool { want.is_none_or(|w| w == v) }

/// Performers, with how many scenes you can see with each
#[utoipa::path(get, path = "/performers", tag = "Performers", params(Look), responses((status = 200, body = People)))]
async fn list(State(a): S, who: Who, Query(q): Query<Look>) -> R<Json<People>> {
    let gender = q.gender.map(|g| if g == "all" { vec![] } else { g.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect() });
    let q = PeopleQuery { q: q.q, sort: q.sort, desc: q.desc, gender, favorites: q.favorites, offset: q.offset, limit: q.limit, ..Default::default() };
    blocking(move || Ok(Json(find(&a, &who, q, 500)?))).await
}
/// Performers that fit everything asked, with how many scenes you can see with each
#[utoipa::path(post, path = "/performers/query", tag = "Performers", request_body = PeopleQuery, responses((status = 200, body = People)))]
async fn query(State(a): S, who: Who, Json(q): Json<PeopleQuery>) -> R<Json<People>> { blocking(move || Ok(Json(find(&a, &who, q, 500)?))).await }
/// Everyone the question lists, in its order.
pub fn every(a: &App, who: &Who, q: PeopleQuery) -> Result<Vec<i64>> { Ok(find(a, who, PeopleQuery { offset: 0, limit: Some(usize::MAX), ..q }, usize::MAX)?.items.into_iter().map(|p| p.id).collect()) }
/// The same, with what a card of each has.
pub fn listed(a: &App, who: &Who, q: PeopleQuery) -> Result<Vec<PersonCard>> { Ok(find(a, who, PeopleQuery { offset: 0, limit: Some(usize::MAX), ..q }, usize::MAX)?.items) }
fn find(a: &App, who: &Who, q: PeopleQuery, most: usize) -> Result<People> {
    a.db.read(|c| {
        let (rows, my) = (rows(c)?, mine(a, c, &who.viewer)?);
        // An empty list of genders is everyone.
        let genders: Option<Vec<String>> = q.gender.as_ref().filter(|g| !g.is_empty()).map(|g| g.iter().map(|x| x.to_uppercase()).collect());
        // Someone who hides some genders doesn't see them listed, unless they ask for them. Unknown genders stay.
        let hidden: Vec<String> = if q.gender.is_some() { vec![] } else {
            let s: String = c.query_row("SELECT coalesce(json_extract(settings,'$.hide_genders'),'[]') FROM profiles WHERE id=?1", [who.viewer.profile], |r| r.get(0))?;
            serde_json::from_str(&s).unwrap_or_default()
        };
        let tagged: Option<std::collections::HashSet<i64>> = match q.tags.as_ref().filter(|t| !t.is_empty()) {
            Some(t) => Some(c.prepare(&format!("SELECT performer_id FROM performer_tags WHERE tag_id IN ({})", t.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")))?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?),
            None => None,
        };
        let there = q.in_scenes.as_ref().map(|f| a.index.in_scenes(c, &who.viewer, f)).transpose()?;
        let lacks = q.missing.as_deref().unwrap_or_default();
        let linked: std::collections::HashSet<i64> = if q.linked.is_some() || lacks.contains(&Lack::Database) { c.prepare_cached("SELECT DISTINCT item FROM external_ids WHERE kind='performer'")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()? } else { Default::default() };
        let custom = q.custom.iter().map(|t| Ok((crate::custom::fits(c, "performer", &t.field, &t.op, &t.value)?, t.not))).collect::<Result<Vec<_>>>()?;
        let f = |v: Option<i64>| v.map(|v| v as f64);
        let mut all: Vec<(PersonCard, Option<i64>)> = a.index.performers(c, &who.viewer, &q.q).into_iter().filter_map(|(id, name, picture, scenes, also)| {
            let r = rows.get(&id)?;
            // Someone whose gender isn't known is always shown: leaving them out would hide them for good.
            if r.gender.as_ref().is_some_and(|x| genders.as_ref().is_some_and(|g| !g.contains(x))) { return None; }
            if r.gender.as_ref().is_some_and(|g| hidden.contains(g)) { return None; }
            let my = my.get(&id).map(|m| MyPerson { rating: m.rating, favorite: m.favorite, sparks: m.sparks }).unwrap_or_default();
            let age = age_of(r);
            let active = q.active.is_none_or(|w| r.from.is_some() && w.to.is_none_or(|t| r.from.unwrap() as f64 <= t) && w.from.is_none_or(|fr| r.until.is_none_or(|u| u as f64 >= fr)));
            let fits = (!q.favorites || my.favorite) && Between::fits(&q.age, f(age)) && Between::fits(&q.height_cm, f(r.height)) && Between::fits(&q.weight_kg, f(r.weight))
                && Between::fits(&q.photo_size, f(r.photo_size)) && yes(q.photo_size_unknown, r.photo && r.photo_size.is_none())
                && Between::fits(&q.bust, f(r.bust)) && Between::fits(&q.cup, f(r.cup)) && Between::fits(&q.waist, f(r.waist)) && Between::fits(&q.hips, f(r.hips))
                && Between::fits(&q.scenes, Some(scenes as f64)) && Between::fits(&q.rating, f(my.rating)) && Between::fits(&q.sparks, Some(my.sparks as f64)) && active
                && one_of(&q.breast_type, r.kind.as_deref()) && one_of(&q.breasts, r.body.breasts) && one_of(&q.butt, r.body.butt) && one_of(&q.shape, r.body.shape) && one_of(&q.build, r.body.height)
                && one_of(&q.hair, r.hair.as_deref()) && one_of(&q.eyes, r.eyes.as_deref()) && one_of(&q.ethnicity, r.ethnicity.as_deref()) && one_of(&q.country, r.country.as_deref())
                && there.as_ref().is_none_or(|t| t.contains(&id)) && tagged.as_ref().is_none_or(|t| t.contains(&id)) && yes(q.tattoos, r.tattoos) && yes(q.piercings, r.piercings) && yes(q.alive, r.died.is_none())
                && custom.iter().all(|(t, not)| t.has(id) != *not) && q.linked.is_none_or(|l| l == linked.contains(&id)) && yes(q.photo, r.photo)
                && (lacks.is_empty() || lacks.iter().any(|l| match l { Lack::Photo => !r.photo, Lack::Birthdate => r.born.is_none(), Lack::Database => !linked.contains(&id) }));
            fits.then(|| (PersonCard { id, name, picture, gender: r.gender.clone(), age, died: r.died.is_some(), scenes, also, my, clip: None }, r.height))
        }).collect();
        let sort = q.sort.as_deref().unwrap_or("scenes");
        let added = |p: &PersonCard| rows.get(&p.id).map_or(0, |r| r.added);
        // Most first unless asked otherwise, except for names and ages, which read upwards. Unknown values go last either way.
        let desc = q.desc.unwrap_or(!matches!(sort, "name" | "age"));
        let last = |x: Option<i64>, y: Option<i64>| x.is_none().cmp(&y.is_none()).then(if desc { y.cmp(&x) } else { x.cmp(&y) });
        all.sort_by(|(x, xh), (y, yh)| {
            let o = match sort {
                "name" => x.name.to_lowercase().cmp(&y.name.to_lowercase()),
                "age" => return last(x.age, y.age).then(x.id.cmp(&y.id)),
                "height" => return last(*xh, *yh).then(y.scenes.cmp(&x.scenes)),
                "photo_size" => return last(rows[&x.id].photo_size, rows[&y.id].photo_size).then(x.id.cmp(&y.id)),
                "added" => added(x).cmp(&added(y)),
                "sparks" => x.my.sparks.cmp(&y.my.sparks).then(x.scenes.cmp(&y.scenes)),
                "rating" => return last(x.my.rating, y.my.rating).then(y.scenes.cmp(&x.scenes)),
                _ => x.scenes.cmp(&y.scenes),
            };
            (if desc { o.reverse() } else { o }).then_with(|| x.name.to_lowercase().cmp(&y.name.to_lowercase()))
        });
        let total = all.len();
        let mut items: Vec<PersonCard> = all.into_iter().skip(q.offset).take(q.limit.unwrap_or(60).min(most)).map(|x| x.0).collect();
        // Only for a page: `every` wants the ids alone.
        if most != usize::MAX {
            let mut clips = crate::plugins::clips(c, &items.iter().map(|p| p.id).collect::<Vec<_>>())?;
            for p in &mut items { p.clip = clips.remove(&p.id); }
        }
        Ok(People { items, total })
    })
}

#[derive(Serialize, ToSchema)]
pub struct Value1 { pub value: String, pub count: u64 }
#[derive(Serialize, ToSchema)]
pub struct PeopleFacets { pub hair: Vec<Value1>, pub eyes: Vec<Value1>, pub ethnicity: Vec<Value1>, /** Two letters, such as `SE` */ pub country: Vec<Value1>, pub tags: Vec<crate::scenes::Facet> }
/// The values performers have, with how many have each, most first: to choose from in a filter
#[utoipa::path(get, path = "/performers/facets", tag = "Performers", responses((status = 200, body = PeopleFacets)))]
async fn facets(State(a): S, who: Who) -> R<Json<PeopleFacets>> {
    blocking(move || a.db.read(|c| {
        let rows = rows(c)?;
        let seen: Vec<i64> = a.index.performers(c, &who.viewer, "").into_iter().map(|p| p.0).collect();
        let count = |pick: &dyn Fn(&Row) -> Option<&String>| -> Vec<Value1> {
            // The same word written differently counts once, as it was first written.
            let mut n: HashMap<String, (String, u64)> = HashMap::new();
            for r in seen.iter().filter_map(|i| rows.get(i)) { if let Some(v) = pick(r).map(|v| v.trim()).filter(|v| !v.is_empty()) { n.entry(v.to_lowercase()).or_insert((v.to_string(), 0)).1 += 1; } }
            let mut v: Vec<Value1> = n.into_values().map(|(value, count)| Value1 { value, count }).collect();
            v.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.value.cmp(&b.value)));
            v
        };
        let ids: std::collections::HashSet<i64> = seen.iter().copied().collect();
        let mut tags: HashMap<i64, (String, u64)> = HashMap::new();
        for (p, t, name) in c.prepare_cached("SELECT x.performer_id,t.id,t.name FROM performer_tags x JOIN tags t ON t.id=x.tag_id")?.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()? {
            if ids.contains(&p) { tags.entry(t).or_insert((name, 0)).1 += 1; }
        }
        let mut tags: Vec<crate::scenes::Facet> = tags.into_iter().map(|(id, (name, count))| crate::scenes::Facet { id, name, count }).collect();
        tags.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
        Ok(Json(PeopleFacets { hair: count(&|r| r.hair.as_ref()), eyes: count(&|r| r.eyes.as_ref()), ethnicity: count(&|r| r.ethnicity.as_ref()), country: count(&|r| r.country.as_ref()), tags }))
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
    /** Whether any database has a key, to find their details */ pub can_look_up: bool,
    /** A moving portrait to play where the photo is, made by a plugin */ pub clip: Option<crate::plugins::Clip>,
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
                let (height_cm, bust, cup, waist, hips) = (n(12)?, n(15)?, t(16)?, n(17)?, n(18)?);
                Ok(Performer {
                    id, name: r.get(0)?, disambiguation: t(1)?, aliases: vec![], picture: t(2)?, gender: t(3)?, age: age(birthdate.as_deref(), death_date.as_deref()), birthdate, death_date, career_start: t(6)?, career_end: t(7)?,
                    country: t(8)?, ethnicity: t(9)?, eye_color: t(10)?, hair_color: t(11)?, height_cm, weight_kg: n(13)?, measurements: t(14)?,
                    body: body::body(r.get::<_, Option<String>>(3)?.as_deref(), height_cm, bust, cup.as_deref().and_then(body::cup), waist, hips), bust, cup, waist, hips,
                    breast_type: t(19)?, tattoos: t(20)?, piercings: t(21)?, details: t(22)?, links: vec![], tags: vec![], services: vec![], scenes, my: MyPerson::default(), link_icons: false, can_look_up: false, clip: None,
                })
            }).optional()?;
        let Some(mut p) = p else { return Ok(None) };
        p.aliases = c.prepare_cached("SELECT alias FROM aliases WHERE kind='performer' AND item=?1 ORDER BY alias")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        p.links = c.prepare_cached("SELECT url FROM links WHERE kind='performer' AND item=?1 ORDER BY position")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        p.tags = c.prepare_cached("SELECT t.id,t.name FROM performer_tags x JOIN tags t ON t.id=x.tag_id WHERE x.performer_id=?1 ORDER BY t.name")?.query_map([id], |r| Ok(Ref { id: r.get(0)?, name: r.get(1)? }))?.collect::<rusqlite::Result<_>>()?;
        p.services = c.prepare_cached("SELECT service,id FROM external_ids WHERE kind='performer' AND item=?1 ORDER BY service")?.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter().map(|(s, i)| crate::scenes::Service { name: services::name(&s), page: services::person_page(&s, &i), service: s, id: i }).collect();
        p.my = mine(a, c, &who.viewer)?.remove(&id).unwrap_or_default();
        p.link_icons = a.work.settings().link_icons;
        p.can_look_up = services::all(a)?.iter().any(|s| s.has_key);
        p.clip = crate::plugins::clips(c, &[id])?.remove(&id);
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
    /// The match from `/performers/{id}/look-up` these come from, if any. They are then tied to it there, and what is
    /// the same as it says is marked as its
    #[serde(default)] pub r#match: Option<i64>,
    /// Use the match's photo
    #[serde(default)] pub photo_from_match: bool,
    /// Which of its pictures, by an id in the match's `pictures`. The best one if left out
    #[serde(default)] pub match_picture: Option<String>,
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
        let from = match b.r#match {
            Some(m) => {
                let (service, external, data): (String, String, String) = found(a.db.read(|c| Ok(c.prepare_cached("SELECT service,external_id,data FROM matches WHERE id=?1 AND kind='performer' AND item=?2")?.query_row([m, id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?))?)?;
                let p: services::PersonFound = serde_json::from_str(&data)?;
                // The photo is loaded before anything changes, as it comes from elsewhere.
                let photo = match (b.photo_from_match, services::chosen(&p.pictures, p.picture.as_deref(), b.match_picture.as_deref())) {
                    (true, Some(at)) => {
                        let client = services::clients(&a)?.into_iter().find(|c| c.endpoint == service).ok_or_else(|| Problem::new(axum::http::StatusCode::CONFLICT, "no_service", "That database has no key now"))?;
                        Some(crate::pictures::Kept::new(&a, &client.picture(at)?)?)
                    }
                    (true, None) if b.match_picture.is_some() => return Err(bad("match_picture", "That picture isn't there now. Look again").into()),
                    _ => None,
                };
                Some(From { r#match: m, service, external, found: serde_json::to_value(&p)?, photo })
            }
            None => None,
        };
        let run = save_from(&a, who.profile, id, set, from.as_ref())?;
        Ok(Json(PerformerEdited { run, performer: found(load(&a, &who, id)?)? }))
    }).await
}
/// Changes what was sent as one run, marked as the person's own. Search words of their scenes follow a new name.
fn save(a: &App, who: i64, id: i64, set: Vec<(&str, serde_json::Value)>) -> Result<Option<i64>> { save_from(a, who, id, set, None) }
/// A match being used: where it is, and what it says.
struct From { r#match: i64, service: String, external: String, found: serde_json::Value, photo: Option<crate::pictures::Kept> }
fn save_from(a: &App, who: i64, id: i64, set: Vec<(&str, serde_json::Value)>, from: Option<&From>) -> Result<Option<i64>> {
    let run = a.db.write(|c| {
        let r = crate::lookup::new_run(c, Some(who), "Edit performer")?;
        let you = crate::lookup::typed(c, who)?;
        let mine = crate::lookup::Run { c, id: r, from: &you };
        let theirs = from.map(|f| crate::lookup::Run { c, id: r, from: &f.service });
        for (f, v) in set {
            // What is just as the match says is the match's, so it can say where it came from.
            let same = from.is_some_and(|m| !v.is_null() && match f { "aliases" | "links" | "tags" => false, _ => m.found.get(f).is_some_and(|x| x == &v || x.as_str().zip(v.as_str()).is_some_and(|(x, v)| x.eq_ignore_ascii_case(v))) });
            if same { theirs.as_ref().unwrap().set("performer", id, f, v)?; } else { mine.set("performer", id, f, v)?; }
        }
        if let (Some(t), Some(m)) = (&theirs, from) {
            if let Some(k) = &m.photo { k.note(c)?; t.set("performer", id, "picture", json!(k.hash))?; }
            t.known_as("performer", id, &m.external)?;
            c.execute("UPDATE matches SET state='applied' WHERE id=?1", [m.r#match])?;
        }
        if !c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1")?.exists([r])? { c.execute("DELETE FROM runs WHERE id=?1", [r])?; return Ok(None); }
        c.execute("UPDATE performers SET updated_at=?2 WHERE id=?1", [id, crate::db::now()])?;
        c.execute("INSERT OR IGNORE INTO run_people VALUES(?1,?2,'filled')", [r, id])?;
        if c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1 AND field IN ('name','aliases')")?.exists([r])? {
            for s in c.prepare("SELECT scene_id FROM scene_performers WHERE performer_id=?1")?.query_map([id], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()? { crate::scenes::words_changed(c, s)?; }
        }
        Ok(Some(r))
    })?;
    if run.is_some() { a.names_changed()?; }
    Ok(run)
}

#[derive(Deserialize, ToSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct LookUp { /** Other words than their name, or their page at a database */ #[serde(default)] pub words: Option<String> }
#[derive(Serialize, ToSchema)]
pub struct PersonMatch {
    /** For `/matches/{id}/picture`, and to save with */ pub id: i64, /** Its address */ pub service: String, #[schema(example = "StashDB")] pub service_name: String,
    /** Their page there */ pub page: Option<String>, /** Already tied to them there */ pub linked: bool, pub has_picture: bool, /** All it has, the best first */ pub pictures: Vec<crate::lookup::MatchPicture>, pub found: services::PersonFound,
}
/// Asks every database with a key about a performer: by the id they have there, or else by their name or the words given.
/// Nothing changes until it is saved with `match`
#[utoipa::path(post, path = "/performers/{id}/look-up", tag = "Performers", params(("id" = i64, Path)), request_body = LookUp, responses((status = 200, body = Vec<PersonMatch>)))]
async fn look_up(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<LookUp>) -> R<Json<Vec<PersonMatch>>> {
    who.must_edit()?;
    blocking(move || {
        let p = found(load(&a, &who, id)?)?;
        let words = b.words.map(|w| w.trim().to_string()).filter(|w| !w.is_empty());
        if words.as_ref().is_some_and(|w| w.chars().count() > 300) { return Err(bad("words", "at most 300 characters").into()); }
        let mut out = vec![];
        for client in services::clients(&a)? {
            // A link to their page there is their id.
            let page = words.as_deref().and_then(|w| w.strip_prefix(client.endpoint.trim_end_matches("graphql"))).and_then(|r| r.strip_prefix("performers/")).map(|i| i.trim_end_matches('/').to_string());
            let linked: Vec<String> = p.services.iter().filter(|s| s.service == client.endpoint).map(|s| s.id.clone()).collect();
            let all: Vec<(services::PersonFound, bool)> = match (&page, &words) {
                (Some(i), _) => client.person(i)?.into_iter().map(|x| (x, false)).collect(),
                (None, Some(w)) if !w.starts_with("http") => client.people(w)?.into_iter().map(|x| (x, false)).collect(),
                (None, Some(_)) => vec![],
                (None, None) if !linked.is_empty() => linked.iter().map(|i| client.person(i)).collect::<Result<Vec<_>>>()?.into_iter().flatten().map(|x| (x, true)).collect(),
                (None, None) => client.people(&p.name)?.into_iter().map(|x| (x, false)).collect(),
            };
            for (mut f, was) in all {
                let linked = was || linked.contains(&f.id);
                let m = a.db.write(|c| Ok(c.query_row("INSERT INTO matches(kind,item,service,external_id,score,data,at) VALUES('performer',?1,?2,?3,?4,?5,?6)
                    ON CONFLICT(kind,item,service,external_id) DO UPDATE SET data=excluded.data,at=excluded.at,score=excluded.score RETURNING id",
                    rusqlite::params![id, client.endpoint, f.id, if linked { 1.0 } else { 0.0 }, serde_json::to_string(&f)?, crate::db::now()], |r| r.get(0))?))?;
                out.push(PersonMatch { id: m, service_name: services::name(&client.endpoint), page: services::person_page(&client.endpoint, &f.id), linked, has_picture: f.picture.is_some(), pictures: crate::lookup::offered(&std::mem::take(&mut f.pictures)), service: client.endpoint.clone(), found: f });
            }
        }
        // Who is already tied comes first, then whose name is the same.
        let same = |m: &PersonMatch| m.found.name.eq_ignore_ascii_case(&p.name) || m.found.aliases.iter().any(|x| x.eq_ignore_ascii_case(&p.name));
        out.sort_by_key(|m| (!m.linked, !same(m)));
        Ok(Json(out))
    }).await
}

/// A new photo, sent as the picture itself (JPEG, PNG, WebP or GIF, at most 30 MB). It can be undone like any change
#[utoipa::path(put, path = "/performers/{id}/picture", tag = "Performers", params(("id" = i64, Path)), request_body(content = Vec<u8>, content_type = "image/*"), responses((status = 200, body = PerformerEdited)))]
async fn photo(State(a): S, who: Who, Path(id): Path<i64>, body: axum::body::Bytes) -> R<Json<PerformerEdited>> {
    who.must_edit()?;
    blocking(move || {
        found(load(&a, &who, id)?)?;
        let kept = crate::pictures::Kept::new(&a, &body).map_err(|_| bad("picture", "This isn't a picture Alcova can read"))?;
        a.db.write(|c| kept.note(c))?;
        let run = save(&a, who.profile, id, vec![("picture", kept.hash.clone().into())])?;
        // Its old moving portrait is stale now: plugins make a new one.
        if let Err(e) = crate::plugins::passes(&a) { tracing::warn!("plugins: {e:#}"); }
        Ok(Json(PerformerEdited { run, performer: found(load(&a, &who, id)?)? }))
    }).await
}
