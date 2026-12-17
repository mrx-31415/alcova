use crate::{App, jobs, media, query, scan};
use anyhow::Result;
use axum::body::Body;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use crate::plugins::Plugins;
use futures_util::StreamExt;
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use tower::ServiceExt;
use tower_http::compression::CompressionLayer;
use tower_http::services::ServeFile;

type S = State<Arc<App>>;
pub struct Error(StatusCode, String);
impl From<anyhow::Error> for Error {
    fn from(e: anyhow::Error) -> Self {
        // Database and disk trouble is ours; everything else is something the caller can fix.
        let ours = e.chain().any(|c| c.is::<rusqlite::Error>() || c.is::<std::io::Error>());
        if ours { tracing::error!("{e:#}"); }
        Self(if ours { StatusCode::INTERNAL_SERVER_ERROR } else { StatusCode::BAD_REQUEST }, format!("{e:#}"))
    }
}
impl IntoResponse for Error { fn into_response(self) -> Response { (self.0, Json(json!({"error": self.1}))).into_response() } }
fn not_found() -> Error { Error(StatusCode::NOT_FOUND, "not found".into()) }
type R<T = Json<Value>> = std::result::Result<T, Error>;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> R<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| Error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?.map_err(Into::into)
}

pub fn router(app: Arc<App>) -> Router {
    let api = Router::new()
        .route("/stats", get(stats))
        .route("/scenes/query", post(scenes_query))
        .route("/scenes/{id}", get(scene))
        .route("/scenes/facets", post(facets))
        .route("/scenes/edit", post(scenes_edit))
        .route("/suggest", get(suggest))
        .route("/plugins", get(|State(a): S| async move { blocking(move || Ok(a.plugins.list())).await.map(Json) }))
        .route("/badges", post(|State(a): S, Json(ids): Json<Vec<i64>>| async move { blocking(move || { anyhow::ensure!(ids.len() <= 500, "too many scenes"); Ok(Plugins::badges(&a, &ids)) }).await.map(Json) }))
        .route("/slots/covers", post(|State(a): S, Json(id): Json<Option<String>>| async move { blocking(move || Plugins::choose_covers(&a, id)).await.map(|_| StatusCode::NO_CONTENT) }))
        .route("/plugins/{id}", post(plugin_change))
        .route("/plugins/{id}/actions/{action}", post(plugin_act))
        .route("/names", post(names))
        .route("/scans", post(start_scan))
        .route("/jobs", get(|State(a): S| async move { blocking(move || a.queue.overview()).await.map(Json) }).post(enqueue))
        .route("/jobs/claim", post(claim))
        .route("/jobs/{id}/heartbeat", post(heartbeat))
        .route("/jobs/{id}/complete", post(complete))
        .route("/jobs/{id}/fail", post(fail))
        .route("/jobs/{id}/cancel", post(|State(a): S, Path(id): Path<i64>| async move { blocking(move || a.queue.cancel(id)).await.map(|_| StatusCode::NO_CONTENT) }))
        .route("/jobs/{id}/retry", post(|State(a): S, Path(id): Path<i64>| async move { blocking(move || a.queue.retry(id)).await.map(|_| StatusCode::NO_CONTENT) }))
        .route("/jobs/kinds/{kind}/{action}", post(pause))
        .layer(CompressionLayer::new())
        // Not compressed: media, and the event stream, which compression would hold back.
        .route("/scenes/{id}/thumb", get(thumb))
        .route("/scenes/{id}/preview", get(preview))
        .route("/scenes/{id}/stream", get(stream))
        .route("/scenes/{id}/playback", get(playback))
        .route("/scenes/{id}/convert", get(convert))
        .route("/events", get(events));
    Router::new().nest("/api/v1", api).fallback(web)
        .layer(middleware::from_fn_with_state(app.clone(), auth)).with_state(app)
}

/// One shared token for now: `Authorization: Bearer` for scripts, or a cookie set by opening /?token=.
async fn auth(State(app): S, req: Request, next: Next) -> Response {
    let same = |t: &str| t.len() == app.token.len() && t.bytes().zip(app.token.bytes()).fold(0, |a, (x, y)| a | (x ^ y)) == 0;
    let h = req.headers();
    let text = |n| h.get_all(n).iter().filter_map(|v: &HeaderValue| v.to_str().ok());
    let ok = text(header::AUTHORIZATION).filter_map(|v| v.strip_prefix("Bearer ")).any(same)
        || text(header::COOKIE).flat_map(|v| v.split("; ")).filter_map(|c| c.strip_prefix("stashnext=")).any(same);
    if ok { return next.run(req).await; }
    if req.uri().path() == "/" && req.uri().query().and_then(|q| q.strip_prefix("token=")).is_some_and(same) {
        let cookie = format!("stashnext={}; HttpOnly; SameSite=Lax; Path=/; Max-Age=31536000", app.token);
        return ([(header::SET_COOKIE, cookie)], Redirect::to("/")).into_response();
    }
    (StatusCode::UNAUTHORIZED, "Open the link with ?token=… that the server printed when it started.\n").into_response()
}

#[derive(Deserialize)]
struct PluginChange { enabled: Option<bool>, settings: Option<serde_json::Map<String, Value>> }
async fn plugin_change(State(a): S, Path(id): Path<String>, Json(c): Json<PluginChange>) -> R<StatusCode> { blocking(move || Plugins::change(&a, &id, c.enabled, c.settings.as_ref())).await.map(|_| StatusCode::NO_CONTENT) }
#[derive(Deserialize)]
struct PluginAct { scene: i64, #[serde(default)] form: Value }
async fn plugin_act(State(a): S, Path((id, action)): Path<(String, String)>, Json(b): Json<PluginAct>) -> R { Ok(Json(json!(Plugins::act(&a, &id, &action, b.scene, b.form).await?))) }

async fn stats(State(a): S) -> R {
    blocking(move || a.db.read(|c| Ok(c.query_row(
        "SELECT (SELECT count(*) FROM scenes),(SELECT count(*) FROM files WHERE missing_since IS NULL),(SELECT count(*) FROM files WHERE missing_since IS NOT NULL),(SELECT coalesce(sum(size),0) FROM files WHERE missing_since IS NULL)",
        [], |r| Ok(json!({"scenes": r.get::<_, i64>(0)?, "files": r.get::<_, i64>(1)?, "missing": r.get::<_, i64>(2)?, "bytes": r.get::<_, i64>(3)?})))?))).await.map(Json)
}

async fn scenes_query(State(a): S, Json(q): Json<query::Query>) -> R { blocking(move || query::run(&a.db, &a.index, &a.cache, &q)).await.map(Json) }

async fn scene(State(a): S, Path(id): Path<i64>) -> R {
    blocking(move || a.db.read(|c| {
        let list = |sql: &str| -> Result<Vec<Value>> { Ok(c.prepare_cached(sql)?.query_map([id], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?})))?.collect::<rusqlite::Result<_>>()?) };
        let Some(mut v) = c.prepare_cached("SELECT s.title,s.date,s.rating,s.path,s.duration,s.play_count,s.o_count,t.id,t.name,(SELECT details FROM scene_details WHERE scene_id=s.id),f.width,f.height,f.video_codec,f.audio_codec,f.size,f.frame_rate,f.missing_since IS NOT NULL
              FROM scenes s LEFT JOIN studios t ON t.id=s.studio_id LEFT JOIN files f ON f.id=s.file_id WHERE s.id=?1")?
            .query_row([id], |r| {
                let path: Option<String> = r.get(3)?;
                let name = path.as_deref().and_then(|p| p.rsplit('/').next()).map(String::from);
                Ok(json!({"id": id, "title": r.get::<_, Option<String>>(0)?.or(name), "date": r.get::<_, Option<String>>(1)?, "rating": r.get::<_, Option<i64>>(2)?, "path": path,
                    "duration": r.get::<_, Option<f64>>(4)?, "play_count": r.get::<_, i64>(5)?, "o_count": r.get::<_, i64>(6)?,
                    "studio": r.get::<_, Option<String>>(8)?.map(|n| json!({"id": r.get::<_, i64>(7).unwrap_or(0), "name": n})), "details": r.get::<_, Option<String>>(9)?,
                    "file": {"width": r.get::<_, Option<i64>>(10)?, "height": r.get::<_, Option<i64>>(11)?, "video_codec": r.get::<_, Option<String>>(12)?, "audio_codec": r.get::<_, Option<String>>(13)?,
                        "size": r.get::<_, Option<i64>>(14)?, "frame_rate": r.get::<_, Option<f64>>(15)?, "missing": r.get::<_, Option<bool>>(16)?}}))
            }).optional()? else { return Ok(None) };
        v["tags"] = list("SELECT t.id,t.name FROM scene_tags x JOIN tags t ON t.id=x.tag_id WHERE x.scene_id=?1 ORDER BY t.name COLLATE NOCASE")?.into();
        v["performers"] = list("SELECT p.id,p.name FROM scene_performers x JOIN performers p ON p.id=x.performer_id WHERE x.scene_id=?1 ORDER BY p.gender='MALE',p.name")?.into();
        v["markers"] = c.prepare_cached("SELECT m.id,coalesce(nullif(m.title,''),t.name,''),m.seconds,m.end_seconds FROM markers m LEFT JOIN tags t ON t.id=m.tag_id WHERE m.scene_id=?1 ORDER BY m.seconds")?
            .query_map([id], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "seconds": r.get::<_, f64>(2)?, "end_seconds": r.get::<_, Option<f64>>(3)?})))?.collect::<rusqlite::Result<Vec<_>>>()?.into();
        Ok(Some(v))
    })).await?.map(Json).ok_or_else(not_found)
}

fn table(kind: &str) -> Result<(&'static str, &'static str)> {
    Ok(match kind {
        "tags" => ("tags", "(SELECT count(*) FROM scene_tags WHERE tag_id=x.id)"),
        "performers" => ("performers", "(SELECT count(*) FROM scene_performers WHERE performer_id=x.id)"),
        "studio" => ("studios", "(SELECT count(*) FROM scenes WHERE studio_id=x.id)"),
        _ => anyhow::bail!("unknown kind {kind:?}"),
    })
}
#[derive(Deserialize)]
struct Suggest { #[serde(default)] q: String }
async fn suggest(State(a): S, Query(s): Query<Suggest>) -> R { blocking(move || Ok(a.index.suggest(&s.q, 6))).await.map(Json) }
/// Every tag, performer and studio with its number of scenes, within a query or the whole library.
async fn facets(State(a): S, Json(q): Json<query::Query>) -> R {
    blocking(move || a.db.read(|c| a.index.facets(c, q.filter.as_ref(), &query::fts(&q.q), q.limit.unwrap_or(30)))).await.map(Json)
}
async fn scenes_edit(State(a): S, Json(e): Json<crate::edit::Edit>) -> R { blocking(move || crate::edit::run(&a, &e)).await.map(Json) }
/// Looks up names for ids, so a bookmarked filter can show them.
async fn names(State(a): S, Json(ask): Json<Vec<(String, i64)>>) -> R {
    blocking(move || a.db.read(|c| {
        let mut out = vec![];
        for (kind, id) in ask.iter().take(200) {
            let name: Option<String> = c.prepare_cached(&format!("SELECT name FROM {} WHERE id=?1", table(kind)?.0))?.query_row([id], |r| r.get(0)).optional()?;
            out.push(json!({"kind": kind, "id": id, "name": name}));
        }
        Ok(Value::from(out))
    })).await.map(Json)
}

#[derive(Deserialize)]
struct StartScan { mode: Option<scan::Mode>, path: Option<String>, #[serde(default)] force: bool }
async fn start_scan(State(a): S, Json(s): Json<StartScan>) -> R {
    blocking(move || {
        let mode = s.mode.unwrap_or(if s.path.is_some() { scan::Mode::Path } else { scan::Mode::Quick });
        Ok(json!({"job": a.queue.enqueue(&crate::scan_job(mode, s.path.as_deref().unwrap_or("").trim_matches('/'), s.force, jobs::VISIBLE))?}))
    }).await.map(Json)
}

async fn enqueue(State(a): S, Json(j): Json<jobs::NewJob>) -> R {
    blocking(move || {
        anyhow::ensure!(j.owner != "core", "set \"owner\" to your plugin's name; core jobs are started through their own endpoints");
        Ok(json!({"id": a.queue.enqueue(&j)?}))
    }).await.map(Json)
}
#[derive(Deserialize)]
struct Claim { owner: String, worker: String, kinds: Option<Vec<String>>, lanes: Option<Vec<String>>, #[serde(default = "lease")] lease_s: i64 }
fn lease() -> i64 { 60 }
async fn claim(State(a): S, Json(r): Json<Claim>) -> R {
    blocking(move || {
        anyhow::ensure!(r.owner != "core", "core jobs run in the server");
        let lanes: Vec<&str> = r.lanes.as_ref().map(|l| l.iter().map(String::as_str).collect()).unwrap_or(jobs::LANES.to_vec());
        let job = a.queue.claim(&r.owner, r.kinds.as_deref(), &lanes, Some((r.lease_s.clamp(5, 3600), &r.worker)))?;
        if job.is_some() { a.queue.changed(); }
        Ok(json!({"job": job}))
    }).await.map(Json)
}
#[derive(Deserialize)]
struct Beat { worker: String, #[serde(default = "lease")] lease_s: i64, progress: Option<f64>, message: Option<String>, checkpoint: Option<Value> }
async fn heartbeat(State(a): S, Path(id): Path<i64>, Json(b): Json<Beat>) -> R {
    blocking(move || Ok(json!({"stop": a.queue.heartbeat(id, Some(&b.worker), b.lease_s.clamp(5, 3600), b.progress, b.message.as_deref(), b.checkpoint.as_ref())?}))).await.map(Json)
}
#[derive(Deserialize)]
struct Finish { worker: String, #[serde(default)] message: String }
async fn complete(State(a): S, Path(id): Path<i64>, Json(f): Json<Finish>) -> R<StatusCode> { blocking(move || a.queue.finish(id, Some(&f.worker), Ok(f.message))).await.map(|_| StatusCode::NO_CONTENT) }
async fn fail(State(a): S, Path(id): Path<i64>, Json(f): Json<Finish>) -> R<StatusCode> { blocking(move || a.queue.finish(id, Some(&f.worker), Err(f.message))).await.map(|_| StatusCode::NO_CONTENT) }
async fn pause(State(a): S, Path((kind, action)): Path<(String, String)>) -> R<StatusCode> {
    let paused = match action.as_str() { "pause" => true, "resume" => false, "retry" => return blocking(move || a.queue.retry_kind(&kind)).await.map(|_| StatusCode::NO_CONTENT), _ => return Err(not_found()) };
    blocking(move || a.queue.pause(&kind, paused)).await.map(|_| StatusCode::NO_CONTENT)
}

async fn events(State(a): S) -> impl IntoResponse {
    let s = tokio_stream::wrappers::BroadcastStream::new(a.queue.events.subscribe())
        .filter_map(|e| async move { e.ok() }).map(|v| Event::default().json_data(v));
    Sse::new(s).keep_alive(KeepAlive::default())
}

async fn send(path: PathBuf, req: Request, cache: Option<&'static str>) -> R<Response> {
    let mut res = ServeFile::new(path).oneshot(req).await.unwrap_or_else(|e| match e {}).map(Body::new);
    if let (Some(c), true) = (cache, res.status().is_success()) { res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(c)); }
    Ok(res)
}
async fn thumb(State(a): S, Path(id): Path<i64>, req: Request) -> R<Response> {
    let b = a.clone();
    let cached = blocking(move || {
        let cover: Option<Option<String>> = b.db.read(|c| Ok(c.prepare_cached("SELECT cover FROM scenes WHERE id=?1")?.query_row([id], |r| r.get(0)).optional()?))?;
        Ok(cover.map(|c| media::thumb_path(&b, id, c.as_deref())).map(|p| (p.exists(), p)))
    }).await?.ok_or_else(not_found)?;
    let tag = crate::plugins::cover_tag();
    let path = if cached.0 && tag.is_empty() { cached.1 } else {
        // Someone is looking at it: make it now, but only a few at a time. If they scroll away, the
        // browser drops the request and this is cancelled while still waiting for a permit.
        let permit = a.thumb_permits.clone().acquire_owned().await.map_err(|e| anyhow::anyhow!(e))?;
        blocking(move || { let _p = permit; media::thumb(&a, id) }).await?
    };
    // The plugin that should have made this one couldn't, so ask again before long.
    if !tag.is_empty() && !path.to_string_lossy().contains(&tag) { return send(path, req, Some("private, max-age=60")).await; }
    send(path, req, Some("private, max-age=31536000, immutable")).await
}
async fn preview(State(a): S, Path(id): Path<i64>, req: Request) -> R<Response> {
    let b = a.clone();
    let hash: Option<Option<String>> = blocking(move || b.db.read(|c| Ok(c.prepare_cached("SELECT f.oshash FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id=?1")?.query_row([id], |r| r.get(0)).optional()?))).await?;
    let hash = hash.flatten().filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit())).ok_or_else(not_found)?;
    let ours = a.data.join("previews").join(format!("{hash}.mp4"));
    let path = if tokio::fs::try_exists(&ours).await.unwrap_or(false) { ours } else { a.config.stash_generated.join("screenshots").join(format!("{hash}.mp4")) };
    send(path, req, Some("private, max-age=86400")).await
}
async fn playback(State(a): S, Path(id): Path<i64>, Query(can): Query<crate::play::Can>) -> R { blocking(move || crate::play::plan_for(&a, id, &can)).await?.map(Json).ok_or_else(not_found) }
async fn convert(State(a): S, Path(id): Path<i64>, Query(f): Query<crate::play::From>) -> R<Response> {
    a.queue.playback_active();
    let b = a.clone();
    let path = blocking(move || crate::play::file(&b, id)).await?.ok_or_else(not_found)?;
    let mut child = crate::play::start(&a, id, &f, path).await?;
    let out = child.stdout.take().ok_or_else(|| anyhow::anyhow!("no output"))?;
    // When the player goes away this is dropped, which ends the helper.
    // If the helper failed, so does the download: otherwise it would look like the end of the video.
    let end = futures_util::stream::once(async move {
        match child.wait().await { Ok(s) if s.success() => Ok(Default::default()), Ok(s) => Err(std::io::Error::other(format!("the playback helper stopped: {s}"))), Err(e) => Err(e) }
    });
    let body = tokio_util::io::ReaderStream::with_capacity(out, 1 << 16).chain(end).inspect(move |_| a.queue.playback_active());
    Ok(([(axum::http::header::CONTENT_TYPE, "video/mp4")], Body::from_stream(body)).into_response())
}
async fn stream(State(a): S, Path(id): Path<i64>, req: Request) -> R<Response> {
    a.queue.playback_active();
    let b = a.clone();
    let path = blocking(move || media::file_path(&b, id)).await?.ok_or_else(not_found)?;
    let res = send(path, req, None).await?;
    // Keep background work low for as long as data is flowing, not only when a request starts.
    Ok(res.map(|body| Body::from_stream(body.into_data_stream().inspect(move |_| a.queue.playback_active()))))
}

#[derive(rust_embed::RustEmbed)]
#[folder = "web/dist"]
#[allow_missing = true]
struct Web;
async fn web(req: Request) -> Response {
    let path = req.uri().path().trim_start_matches('/');
    if path.starts_with("api/") { return not_found().into_response(); }
    let name = if Web::get(path).is_some() { path } else { "index.html" };
    match Web::get(name) {
        Some(f) => {
            let cache = if name.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
            ([(header::CONTENT_TYPE, f.metadata.mimetype().to_string()), (header::CACHE_CONTROL, cache.into())], f.data.into_owned()).into_response()
        }
        None => (StatusCode::NOT_FOUND, "The web app isn't built: run `npm ci && npm run build` in web/, then build the server again.").into_response(),
    }
}
