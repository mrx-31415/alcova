//! Studios: one studio's page, with those above and below it.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::problem::{Json, Path, R};
use crate::tags::Named;
use crate::App;
use axum::extract::State;
use serde::Serialize;
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(one)) }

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
