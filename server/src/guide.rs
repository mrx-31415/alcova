//! Where the guided setup of a new server is. The server keeps it, so closing the page loses nothing: whoever comes back
//! goes on at the same step, on any device, and what a step started is not started again.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::{App, db, problem::R};
use anyhow::Result;
use axum::{Json, extract::State, http::StatusCode};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, PartialOrd, Debug)]
#[serde(rename_all = "lowercase")]
pub enum SetupStep { /** Where the videos are */ Library, /** How often to look for new ones */ Arrivals, /** What Alcova makes, and where it is kept */ Files, /** Colours */ Look, /** All of it once more */ Ready }
impl SetupStep {
    /// Previews wait until it was chosen whether to make them, and where they go. Looking for videos doesn't.
    fn holds(self) -> bool { self < SetupStep::Look }
}
const NAME: &str = "setup_step";

pub fn now(c: &Connection) -> Result<Option<SetupStep>> { Ok(db::setting_in::<Option<SetupStep>>(c, NAME)?.flatten()) }
pub fn holds(c: &Connection) -> Result<bool> { Ok(now(c)?.is_some_and(SetupStep::holds)) }
/// Begins it on a server that was never set up. One with a library already, such as from Stash, isn't asked for folders.
pub fn begin(c: &Connection) -> Result<()> {
    if db::setting_in::<bool>(c, "sign_in")?.is_some() { return Ok(()); }
    let has: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM roots)", [], |r| r.get(0))?;
    db::set_setting(c, NAME, &Some(if has { SetupStep::Arrivals } else { SetupStep::Library }))
}

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(go_on)) }

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct SetupAt { /** Null when it is done, or skipped */ step: Option<SetupStep> }
/// Go on with the guided setup of a new server
///
/// It only goes forward: an earlier step, or any after it is done, changes nothing. `GET /me` says where it is.
#[utoipa::path(put, path = "/server/setup", tag = "Server", request_body = SetupAt, responses((status = 204, description = "Kept")))]
async fn go_on(State(a): S, who: Who, Json(b): Json<SetupAt>) -> R<StatusCode> {
    who.must_administer()?;
    blocking(move || {
        let holds = a.db.write(|c| {
            if let Some(at) = now(c)? && b.step.is_none_or(|s| s > at) { db::set_setting(c, NAME, &b.step)?; }
            holds(c)
        })?;
        a.work.choosing.store(holds, Relaxed);
        a.work.changed();
        Ok(StatusCode::NO_CONTENT)
    }).await
}
