//! Studios: one studio's page, with those above and below it.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::problem::{Json, Path, R};
use crate::tags::Named;
use crate::App;
use anyhow::Result;
use axum::extract::State;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(list)).routes(routes!(one)) }

#[derive(Serialize, ToSchema)]
pub struct StudioCard {
    pub id: i64, pub name: String, pub picture: Option<String>, /** The one right above it, if you see it */ pub parent: Option<i64>,
    /** Scenes you can see, with those of the studios below it */ pub scenes: u64, /** Only its own */ pub own: u64, /** Studios right below it */ pub below: usize,
    /** Covers of up to three of its newest scenes */ pub covers: Vec<String>,
    /** Its other names */ pub aliases: Vec<String>, /** Tied to an entry at a database */ pub linked: bool, /** Whether it has a description */ pub described: bool,
}
/// Every studio you see scenes of, most scenes first. The list is sent whole: a library has a few thousand at most
#[utoipa::path(get, path = "/studios", tag = "Studios", responses((status = 200, body = Vec<StudioCard>)))]
async fn list(State(a): S, who: Who) -> R<Json<Vec<StudioCard>>> {
    blocking(move || {
        let mut l = a.db.read(|c| {
            let rows = a.index.studios(c, &who.viewer)?;
            let ids: HashSet<i64> = rows.iter().map(|r| r.id).collect();
            // Each of these asked once for all of them: a question for each studio adds up with a thousand.
            let covers: HashMap<i64, String> = c.prepare_cached("SELECT s.id,s.cover FROM json_each(?1) j JOIN scenes s ON s.id=j.value WHERE s.cover IS NOT NULL")?
                .query_map([serde_json::to_string(&rows.iter().flat_map(|r| &r.newest).collect::<Vec<_>>())?], |x| Ok((x.get(0)?, x.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            let mut aliases: HashMap<i64, Vec<String>> = HashMap::new();
            for x in c.prepare_cached("SELECT item,alias FROM aliases WHERE kind='studio' ORDER BY item,alias")?.query_map([], |x| Ok((x.get(0)?, x.get(1)?)))? { let (i, a) = x?; aliases.entry(i).or_default().push(a); }
            let all = |sql: &str| -> Result<HashSet<i64>> { Ok(c.prepare_cached(sql)?.query_map([], |x| x.get(0))?.collect::<rusqlite::Result<_>>()?) };
            let linked = all("SELECT item FROM external_ids WHERE kind='studio'")?;
            let described = all("SELECT id FROM studios WHERE trim(coalesce(details,''))<>''")?;
            let out: Vec<StudioCard> = rows.into_iter().map(|r| StudioCard { covers: r.newest.iter().filter_map(|s| covers.get(s).cloned()).collect(), aliases: aliases.remove(&r.id).unwrap_or_default(), linked: linked.contains(&r.id), described: described.contains(&r.id),
                id: r.id, name: r.name, picture: r.picture, parent: r.parent.filter(|p| ids.contains(p)), scenes: r.scenes, own: r.own, below: r.below }).collect();
            Ok(out)
        })?;
        l.sort_by_cached_key(|s| (std::cmp::Reverse(s.scenes), s.name.to_lowercase()));
        Ok(Json(l))
    }).await
}

#[derive(Serialize, ToSchema)]
pub struct SubStudio { pub id: i64, pub name: String, pub picture: Option<String>, /** With those below it */ pub scenes: u64 }
#[derive(Serialize, ToSchema)]
pub struct Studio {
    pub id: i64, pub name: String, pub picture: Option<String>, pub details: Option<String>, pub aliases: Vec<String>,
    /** From the top down to the one right above it */ pub path: Vec<Named>, /** Right below it, most scenes first */ pub children: Vec<SubStudio>,
    /** Scenes you can see, with those of the studios below it */ pub scenes: u64, /** Only its own */ pub own: u64,
}
/// One studio: where it is among the others, and how many scenes it and those below it have
#[utoipa::path(get, path = "/studios/{id}", tag = "Studios", params(("id" = i64, Path)), responses((status = 200, body = Studio)))]
async fn one(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<Studio>> {
    blocking(move || {
        let s = a.db.read(|c| {
            let Some(t) = a.index.studio(c, &who.viewer, id)? else { return Ok(None) };
            let details: Option<String> = c.query_row("SELECT details FROM studios WHERE id=?1", [id], |r| r.get(0))?;
            let aliases = c.prepare_cached("SELECT alias FROM aliases WHERE kind='studio' AND item=?1 ORDER BY alias")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
            Ok(Some(Studio {
                id, name: t.name, picture: t.picture, details, aliases, scenes: t.scenes, own: t.own,
                path: t.above.into_iter().map(|(id, name)| Named { id, name }).collect(),
                children: t.below.into_iter().map(|(id, name, picture, scenes)| SubStudio { id, name, picture, scenes }).collect(),
            }))
        })?;
        Ok(Json(found(s)?))
    }).await
}
