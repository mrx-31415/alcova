//! Single frames of a video, for looking ahead while someone drags through it. The file of a video someone does this with stays
//! open for a little while, in a helper process: opening it is most of the work.
use crate::App;
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::media::Frame;
use crate::problem::{Path, Problem, Query, R};
use crate::scenes;
use anyhow::{Context, Result};
use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use rusqlite::OptionalExtension;
use serde::Deserialize;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Semaphore;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(frame)) }

/// How long a video stays open after the last frame, and how many do.
const IDLE: Duration = Duration::from_secs(20);
const OPEN: usize = 3;
/// A frame that takes longer than this is no use any more.
const LONGEST: Duration = Duration::from_secs(8);

struct Reader { path: String, _child: Child, to: ChildStdin, from: ChildStdout, used: Instant }
pub struct Frames { open: Mutex<Vec<Reader>>, turn: Semaphore }
impl Default for Frames { fn default() -> Self { Self { open: Default::default(), turn: Semaphore::new(OPEN) } } }
impl Frames {
    async fn start(path: &str) -> Result<Reader> {
        let mut child = Command::new(std::env::current_exe()?).arg("frames").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn().context("starting a frame helper")?;
        let (mut to, from) = (child.stdin.take().context("no stdin")?, child.stdout.take().context("no stdout")?);
        to.write_all((serde_json::to_string(path)? + "\n").as_bytes()).await?;
        Ok(Reader { path: path.into(), _child: child, to, from, used: Instant::now() })
    }
    async fn ask(r: &mut Reader, q: &Frame) -> Result<Vec<u8>> {
        r.to.write_all((serde_json::to_string(q)? + "\n").as_bytes()).await?;
        let mut jpeg = vec![0; r.from.read_u32_le().await? as usize];
        r.from.read_exact(&mut jpeg).await?;
        r.used = Instant::now();
        Ok(jpeg)
    }
    /// Nothing when the file has no frame there, or can't be jumped around in.
    async fn get(&self, path: &str, q: &Frame) -> Result<Option<Vec<u8>>> {
        let _turn = self.turn.acquire().await?;
        let ready = { let mut l = self.open.lock().unwrap(); l.iter().position(|r| r.path == path).map(|i| l.remove(i)) };
        let mut r = match ready { Some(r) => r, None => Self::start(path).await? };
        // One that fails, or whose question nobody waits for any more, is dropped with its helper: its answers would be out of step.
        let jpeg = tokio::time::timeout(LONGEST, Self::ask(&mut r, q)).await.context("the frame took too long")??;
        let mut l = self.open.lock().unwrap();
        l.push(r);
        if l.len() > OPEN { l.remove(0); }
        Ok((!jpeg.is_empty()).then_some(jpeg))
    }
    fn close_idle(&self) { self.open.lock().unwrap().retain(|r| r.used.elapsed() < IDLE); }
}

#[derive(Deserialize, IntoParams, ToSchema)]
#[into_params(parameter_in = Query)]
struct Where {
    /// In seconds
    at: f64,
    /// The frame at exactly that time. Else the nearest one before that is quick to get, usually a few seconds away at most
    #[serde(default)] exact: bool,
    /// Without `exact`: as close to that time as it comes in a moment, instead of the quickest one. Better for small steps
    #[serde(default)] near: bool,
}
/// A small picture of the video at some time, for looking ahead. Made when asked for, so ask for one at a time
#[utoipa::path(get, path = "/scenes/{id}/frame", tag = "Playing", params(("id" = i64, Path), Where), responses((status = 200, description = "The frame", content_type = "image/jpeg")))]
async fn frame(State(a): S, who: Who, Path(id): Path<i64>, Query(q): Query<Where>) -> R<impl IntoResponse> {
    if !q.at.is_finite() || q.at < 0.0 { return Err(Problem::field("at", "A time in seconds")); }
    let b = a.clone();
    let path: String = blocking(move || {
        found(b.index.can_see(&who.viewer, id).then_some(()))?;
        found(b.db.read(|c| Ok(c.prepare_cached(&format!("SELECT {} {}", scenes::PATH, scenes::FILE))?.query_row([id], |r| r.get(0)).optional()?))?)
    }).await?;
    // Finished also when nobody waits for it any more, so that the file stays open for the next one.
    let b = a.clone();
    let jpeg = tokio::spawn(async move { b.frames.get(&path, &Frame { at: q.at, exact: q.exact, near: q.near, width: 480 }).await }).await.ok().and_then(Result::ok).flatten().ok_or_else(Problem::not_found)?;
    let b = a.clone();
    tokio::spawn(async move { tokio::time::sleep(IDLE + Duration::from_secs(1)).await; b.frames.close_idle(); });
    Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=600")], jpeg))
}
