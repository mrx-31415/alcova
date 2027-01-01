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
pub const IDLE: Duration = Duration::from_secs(20);
const OPEN: usize = 3;
/// A frame that takes longer than this is no use any more.
const LONGEST: Duration = Duration::from_secs(8);

#[cfg(not(test))]
const HELPER: [&str; 1] = ["frames"];
#[cfg(test)]
const HELPER: [&str; 5] = ["frames::the_helper", "--exact", "--ignored", "--nocapture", "-q"];
#[cfg(test)]
const READY: &[u8] = b"<frames>";
#[cfg(test)]
#[test]
#[ignore = "what the server starts in tests"]
fn the_helper() { use std::io::Write; std::io::stdout().write_all(READY).unwrap(); std::io::stdout().flush().unwrap(); crate::media::frames().unwrap(); }

type Stamp = (u64, Option<std::time::SystemTime>);
struct Reader { path: String, /** The file as it was when it was opened, where that counts */ stamp: Option<Stamp>, _child: Child, to: ChildStdin, from: ChildStdout, used: Instant }
pub struct Frames { open: Mutex<Vec<Reader>>, turn: Semaphore }
impl Default for Frames { fn default() -> Self { Self { open: Default::default(), turn: Semaphore::new(OPEN) } } }
impl Frames {
    async fn start(path: &str, stamp: Option<Stamp>) -> Result<Reader> {
        let mut child = Command::new(std::env::current_exe()?).args(HELPER).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn().context("starting a frame helper")?;
        let (mut to, mut from) = (child.stdin.take().context("no stdin")?, child.stdout.take().context("no stdout")?);
        // Tests run inside a program of their own, which says a word before the helper does.
        #[cfg(test)]
        { let mut said = vec![]; while !said.ends_with(READY) { said.push(from.read_u8().await?); } }
        #[cfg(not(test))]
        let _ = &mut from;
        to.write_all((serde_json::to_string(path)? + "\n").as_bytes()).await?;
        Ok(Reader { path: path.into(), stamp, _child: child, to, from, used: Instant::now() })
    }
    async fn ask(r: &mut Reader, q: &Frame) -> Result<Vec<u8>> {
        r.to.write_all((serde_json::to_string(q)? + "\n").as_bytes()).await?;
        let mut jpeg = vec![0; r.from.read_u32_le().await? as usize];
        r.from.read_exact(&mut jpeg).await?;
        r.used = Instant::now();
        Ok(jpeg)
    }
    /// Nothing when the file has no frame there, or can't be jumped around in.
    pub async fn get(&self, path: &str, q: &Frame) -> Result<Option<Vec<u8>>> {
        let _turn = self.turn.acquire().await?;
        // A video that was replaced stays open under its name, and one certain frame has to be from the one that is there.
        let stamp = match &q.pts { Some(_) => { let m = tokio::fs::metadata(path).await?; Some((m.len(), m.modified().ok())) } None => None };
        let ready = { let mut l = self.open.lock().unwrap(); l.iter().position(|r| r.path == path).map(|i| l.remove(i)) };
        let mut r = match ready { Some(r) if r.stamp == stamp => r, _ => Self::start(path, stamp).await? };
        // One that fails, or whose question nobody waits for any more, is dropped with its helper: its answers would be out of step.
        let jpeg = tokio::time::timeout(LONGEST, Self::ask(&mut r, q)).await.context("the frame took too long")??;
        let mut l = self.open.lock().unwrap();
        l.push(r);
        if l.len() > OPEN { l.remove(0); }
        Ok((!jpeg.is_empty()).then_some(jpeg))
    }
    pub fn close_idle(&self) { self.open.lock().unwrap().retain(|r| r.used.elapsed() < IDLE); }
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
    /// Wide enough to look at closely. It takes longer
    #[serde(default)] large: bool,
    /// Only this part of the exact frame, cut before it is made smaller: left, top, right and bottom from 0 to 1, with commas between
    #[param(example = "0.25,0.1,0.75,0.6")] part: Option<String>,
}
/// A part has some width and height, and lies in the picture.
fn part(s: &str) -> Option<[f64; 4]> {
    let l: [f64; 4] = s.split(',').map(|n| n.trim().parse().ok()).collect::<Option<Vec<f64>>>()?.try_into().ok()?;
    (l.iter().all(|n| (0.0..=1.0).contains(n)) && l[2] - l[0] >= 0.01 && l[3] - l[1] >= 0.01).then_some(l)
}
/// A small picture of the video at some time, for looking ahead. Made when asked for, so ask for one at a time
#[utoipa::path(get, path = "/scenes/{id}/frame", tag = "Playing", params(("id" = i64, Path), Where), responses((status = 200, description = "The frame", content_type = "image/jpeg")))]
async fn frame(State(a): S, who: Who, Path(id): Path<i64>, Query(q): Query<Where>) -> R<impl IntoResponse> {
    if !q.at.is_finite() || q.at < 0.0 { return Err(Problem::field("at", "A time in seconds")); }
    let part = match &q.part { Some(p) => Some(part(p).filter(|_| q.exact).ok_or_else(|| Problem::field("part", "Left, top, right and bottom of an exact frame, from 0 to 1"))?), None => None };
    let b = a.clone();
    let path: String = blocking(move || {
        found(b.index.can_see(&who.viewer, id).then_some(()))?;
        found(b.db.read(|c| Ok(c.prepare_cached(&format!("SELECT {} {}", scenes::PATH, scenes::FILE))?.query_row([id], |r| r.get(0)).optional()?))?)
    }).await?;
    // Finished also when nobody waits for it any more, so that the file stays open for the next one.
    let b = a.clone();
    let jpeg = crate::timing::outside(crate::timing::Busy::Frame, tokio::spawn(async move { b.frames.get(&path, &Frame { at: q.at, exact: q.exact, near: q.near, width: if q.large { 1280 } else { 480 }, pts: None, part }).await })).await.ok().and_then(Result::ok).flatten().ok_or_else(Problem::not_found)?;
    let b = a.clone();
    tokio::spawn(async move { tokio::time::sleep(IDLE + Duration::from_secs(1)).await; b.frames.close_idle(); });
    Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=600")], jpeg))
}

#[cfg(test)]
#[test]
fn a_part_lies_in_the_picture() {
    assert_eq!(part("0.25, 0,1,0.5"), Some([0.25, 0.0, 1.0, 0.5]));
    for s in ["", "0,0,1", "0,0,1,1,1", "0,0,1.1,1", "0.5,0,0.5,1", "0.6,0,0.5,1", "0,NaN,1,1", "a,b,c,d"] { assert_eq!(part(s), None, "{s}"); }
}
