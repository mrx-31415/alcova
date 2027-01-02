//! The running server: what it keeps in memory, and starting it.
use crate::{api, auth, db, index::Index, play, problem::Problem, scenes, work};
use anyhow::{Context, Result};
use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderName, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::serve::{Listener, ListenerExt, TapIo};
use serde::Deserialize;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::Semaphore;

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub listen: SocketAddr,
    /// Names this server is reached by, besides plain addresses and localhost.
    pub hosts: Vec<String>,
    /// Stash's `generated` folder, to use the previews and timeline pictures it has made. Only read.
    pub stash_generated: Option<PathBuf>,
    /// Where the files Alcova makes are kept, if not in the data folder.
    pub folders: crate::folders::Places,
    /// Tell the network that Alcova is here, for the apps: see announce.rs.
    pub announce: bool,
    /// Keep where the time of each request goes from the start, whatever the setting says: see timing.rs.
    pub timings: bool,
}
impl Default for Config { fn default() -> Self { Self { listen: ([127, 0, 0, 1], 8600).into(), hosts: vec![], stash_generated: None, folders: Default::default(), announce: true, timings: false } } }

/// Lets a player have one file, without the player knowing who it is for.
pub struct Ticket { pub path: PathBuf, pub plan: play::Plan, pub session: Option<Vec<u8>>, pub until: Instant }
pub struct Play { pub watched: f64, pub counted: bool, pub at: Instant }

pub struct App {
    pub data: PathBuf,
    pub config: Config,
    /// config.toml, which the settings are kept in.
    pub config_file: crate::config::File,
    pub db: db::Db,
    /// Where the files it makes are.
    pub folders: crate::folders::Folders,
    /// Stash's folder with pictures, while Alcova shows them from there.
    pub stash_pictures: std::sync::RwLock<Option<PathBuf>>,
    pub index: Index,
    pub cache: scenes::Cache,
    /// Names of custom fields in use, until the library changes.
    pub custom_names: crate::custom::Names,
    /// The scenes that fit the moods people are in.
    pub moods: crate::moods::Kept,
    /// What the next requests are limited to, as a mood would but everywhere: for the test of who sees what.
    #[cfg(test)] pub only: Mutex<Option<serde_json::Value>>,
    /// Goes up when the library changes.
    pub revision: AtomicU64,
    mine: Mutex<HashMap<i64, u64>>,
    /// Each person's list of suggestions, until something it is made from changes
    pub for_you: Mutex<HashMap<i64, Arc<crate::for_you::Ranked>>>,
    /// Lists plugins make for people
    pub recommend: crate::recommend::State,
    pub sign_in: AtomicBool,
    pub setup: Mutex<Option<String>>,
    pub guesses: auth::Guesses,
    /// Devices that show a code to sign in with.
    pub pairings: crate::pairing::Pairings,
    pub passwords: Semaphore,
    pub tickets: Mutex<HashMap<String, Ticket>>,
    pub plays: Mutex<HashMap<(i64, i64), Play>>,
    pub helpers: play::Helpers,
    pub frames: crate::frames::Frames,
    pub converting: Arc<Semaphore>,
    pub drawing: Arc<Semaphore>,
    /// Stash's folder of previews and timeline pictures, from `config.toml` or the connection.
    pub generated: std::sync::RwLock<Option<PathBuf>>,
    /// Files Stash made, by name, with their size. Empty until they were listed.
    pub made: std::sync::RwLock<Arc<HashMap<String, u64>>>,
    /// The folder they were listed from. Held while listing, so whoever needs them can wait for it.
    pub listed: Mutex<Option<PathBuf>>,
    pub work: work::Work,
    /// The files with the vectors of videos.
    pub visual: crate::visual::Store,
    /// What people wait for a vision model to say.
    pub vision: crate::vision::Asking,
    /// The worker plugins that are running.
    pub plugins: crate::plugins::Running,
    pub serving: crate::plugin_api::Serving,
    /// Sleeping worker machines that were woken, and how that went.
    pub waking: crate::wake::Tries,
    /// What the worker machines said last that isn't worth keeping over a restart, by their ids.
    pub machines: Mutex<HashMap<i64, crate::remote::Said>>,
    /// Alcova's program for worker machines of other systems.
    pub programs: crate::programs::Programs,
    /// How busy this server is.
    pub load: Mutex<Option<crate::load::MachineLoad>>,
    /// Where the time of requests went, if that is kept.
    pub timings: crate::timing::Timings,
    /// The speed test that runs, if any.
    pub speed: crate::speed::Going,
}
impl App {
    pub fn open(data: &Path, config: Config, set_up_again: bool) -> Result<Arc<Self>> {
        let path = data.join("alcova.db");
        if !path.exists() {
            // Everything in here is private, so nobody else on this computer gets to read it.
            std::fs::create_dir_all(data).with_context(|| format!("making {}", data.display()))?;
            crate::system::only_for_me(data)?;
        }
        let db = db::Db::open(&path)?;
        let work = work::Work::new(&db)?;
        let (config_file, settings) = crate::config::open(data, &db)?;
        let timed = config.timings || settings.timings;
        *work.settings.lock().unwrap() = settings;
        let sign_in: Option<bool> = db.setting("sign_in")?;
        let setup = (sign_in.is_none() || set_up_again).then(auth::secret);
        let folders = crate::folders::Folders::open(data, &db)?;
        let index = Index::default();
        index.load(&db)?;
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        // Until it is set up nobody gets in, so sign-in counts as on.
        let app = Arc::new(Self { data: data.into(), config, config_file, db, folders, stash_pictures: Default::default(), index, cache: Default::default(), moods: Default::default(), #[cfg(test)] only: Default::default(), revision: AtomicU64::new(1), mine: Default::default(), for_you: Default::default(), recommend: Default::default(), sign_in: AtomicBool::new(sign_in.unwrap_or(true)), setup: Mutex::new(setup), guesses: Default::default(),
            passwords: Semaphore::new(2), pairings: Default::default(), vision: Default::default(), tickets: Default::default(), machines: Default::default(), load: Default::default(), timings: Default::default(), speed: Default::default(), programs: Default::default(), plays: Default::default(), helpers: Default::default(), frames: Default::default(), converting: Arc::new(Semaphore::new(8)), drawing: Arc::new(Semaphore::new(cores)), generated: Default::default(), made: Default::default(), listed: Default::default(), custom_names: Default::default(), work, visual: Default::default(), plugins: Default::default(), serving: Default::default(), waking: Default::default() });
        app.timings.switch(&app, timed);
        crate::stash_pictures::changed(&app)?;
        Ok(app)
    }
    pub fn generated(&self) -> Option<PathBuf> { self.generated.read().unwrap().clone() }
    pub fn made(&self) -> Arc<HashMap<String, u64>> { self.made.read().unwrap().clone() }
    /// Call it after a change to these scenes was saved.
    pub fn library_changed(&self, scenes: &[i64]) -> Result<()> {
        self.index.changed(&self.db, scenes)?;
        let r = self.revision.fetch_add(1, Relaxed) + 1;
        let _ = self.work.events.send(work::Event::Library(r));
        Ok(())
    }
    /// Call it instead when performers, studios or tags were added, changed or removed.
    pub fn names_changed(&self) -> Result<()> { self.index.load(&self.db)?; self.library_changed(&[]) }
    pub fn mine_revision(&self, person: i64) -> u64 { self.mine.lock().unwrap().get(&person).copied().unwrap_or(0) }
    pub fn changed_mine(&self, person: i64, scene: i64) -> Result<()> {
        self.index.changed_mine(&self.db, person, scene)?;
        self.mine_moved(person);
        Ok(())
    }
    /// Answers kept for this person may not be right any more.
    pub fn mine_moved(&self, person: i64) { *self.mine.lock().unwrap().entry(person).or_default() += 1; }
}

pub fn description() -> String { serde_json::to_string_pretty(&api::routes().1).unwrap() }

pub fn router(app: Arc<App>) -> Router {
    let (api, description) = api::routes();
    let text: Arc<str> = serde_json::to_string(&description).unwrap().into();
    // With the requests of plugins, for someone who is signed in.
    let whole = move |axum::extract::State(a): axum::extract::State<Arc<App>>, who: Option<axum::Extension<auth::Who>>| async move {
        let Some(axum::Extension(who)) = who else { return ([(header::CONTENT_TYPE, "application/json")], text.to_string()) };
        let own = text.clone();
        let more = api::blocking(move || { let mut all: serde_json::Value = serde_json::from_str(&own)?; crate::plugin_api::describe(&a, &who, &mut all)?; Ok(all.to_string()) }).await;
        ([(header::CONTENT_TYPE, "application/json")], more.unwrap_or_else(|_| text.to_string()))
    };
    let r = api.route("/api/v1/openapi.json", axum::routing::get(whole))
        .fallback_service(Router::new().fallback(web).layer(tower_http::compression::CompressionLayer::new()))
        .layer(axum::middleware::from_fn_with_state(app.clone(), auth::gate))
        .layer(axum::middleware::map_response(|mut r: Response| async move {
            for (k, v) in [(header::X_CONTENT_TYPE_OPTIONS, "nosniff"), (header::REFERRER_POLICY, "no-referrer"), (header::X_FRAME_OPTIONS, "DENY"), (HeaderName::from_static("cross-origin-resource-policy"), "same-origin")] { r.headers_mut().insert(k, HeaderValue::from_static(v)); }
            r
        }));
    // Around everything else, so waiting to be let in counts too.
    let r = r.layer(axum::middleware::from_fn_with_state(app.clone(), crate::timing::follow));
    r.with_state(app)
}

#[derive(rust_embed::RustEmbed)]
#[folder = "web/dist"]
#[allow_missing = true]
struct Web;
/// Whether this browser takes files packed this way.
fn takes(h: &axum::http::HeaderMap, how: &str) -> bool {
    h.get_all(header::ACCEPT_ENCODING).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).any(|x| {
        let mut x = x.split(';').map(str::trim);
        x.next().is_some_and(|n| n.eq_ignore_ascii_case(how)) && !x.any(|q| q.strip_prefix("q=").is_some_and(|q| q.parse() == Ok(0f32)))
    })
}
async fn web(req: Request) -> Response {
    let path = req.uri().path().trim_start_matches('/');
    if path.starts_with("api/v1") { return Problem::not_found().into_response(); }
    let name = match path { "api" | "api/" => "api.html", p if Web::get(p).is_some() => p, _ => "index.html" };
    // Packed when the web app was built, smallest first.
    let packed = [("br", ".br"), ("gzip", ".gz")].into_iter().filter(|(how, _)| takes(req.headers(), how)).find_map(|(how, end)| Some((how, Web::get(&format!("{name}{end}"))?)));
    let Some(f) = Web::get(name) else { return "The web app isn't built: run `npm ci && npm run build` in server/web, then build the server again.".into_response() };
    let cache = if name.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    // Nothing is ever loaded from or sent to another site.
    let rules = "default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";
    let about = [(header::CONTENT_TYPE, f.metadata.mimetype().to_string()), (header::CACHE_CONTROL, cache.into()), (header::CONTENT_SECURITY_POLICY, rules.into())];
    match packed {
        Some((how, p)) => (about, [(header::CONTENT_ENCODING, how), (header::VARY, "accept-encoding")], p.data.into_owned()).into_response(),
        None => (about, f.data.into_owned()).into_response(),
    }
}

fn at_once(s: &mut tokio::net::TcpStream) { let _ = s.set_nodelay(true); }
/// Sends what there is at once. Otherwise the system keeps the last bit of a picture back until the browser has said it got the
/// first, which takes the browser 40 ms.
async fn listen_at(at: SocketAddr) -> Result<TapIo<tokio::net::TcpListener, fn(&mut tokio::net::TcpStream)>> {
    let l = tokio::net::TcpListener::bind(at).await.with_context(|| format!("listening on {at}"))?;
    Ok(l.tap_io(at_once as fn(&mut tokio::net::TcpStream)))
}
pub fn run(data: &Path, listen: Option<SocketAddr>, set_up_again: bool, timings: bool, announce_port: Option<u16>) -> Result<()> {
    crate::log::init();
    let file = data.join("config.toml");
    let mut config: Config = match std::fs::read_to_string(&file) { Ok(t) => crate::config::read(&t).with_context(|| format!("reading {}", file.display()))?.0, Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(), Err(e) => return Err(e.into()) };
    if let Some(l) = listen { config.listen = l; }
    config.timings |= timings;
    if config.timings { tracing::info!("Keeping where the time of each request goes: see Settings, System, Speed"); }
    let t = Instant::now();
    crate::system::give_memory_back();
    let app = App::open(data, config, set_up_again)?;
    crate::sources::tidy(&app);
    if let Err(e) = crate::stash_copy::tidy(&app) { tracing::warn!("tidying what was read from Stash: {e:#}"); }
    if let Err(e) = crate::visual::tidy(&app) { tracing::warn!("tidying the vectors of videos: {e:#}"); }
    tokio::runtime::Runtime::new()?.block_on(async move {
        let l = listen_at(app.config.listen).await?;
        app.helpers.refill();
        let a = app.clone();
        std::thread::spawn(move || {
            crate::pictures::fill_sizes_logged(&a, None);
            scenes::list_made(&a);
            // After Stash's files are known, so it doesn't look for each one.
            match work::make_moment_cards(&a) { Ok(0) => {}, Ok(n) => tracing::info!("{n} scenes get their moment pictures made small for cards"), Err(e) => tracing::warn!("making moment cards: {e:#}") }
            match work::make_covers(&a) { Ok(0) => {}, Ok(n) => tracing::info!("{n} covers and photos are made small ahead"), Err(e) => tracing::warn!("making covers small: {e:#}") }
            if let Err(e) = crate::stash_sync::resume(&a) { tracing::warn!("planning the next sync with Stash: {e:#}"); }
        });
        if let Err(e) = crate::folders::follow(&app) { tracing::warn!("moving files to the folders in config.toml: {e:#}"); }
        work::start(&app);
        crate::config::watch(app.clone());
        crate::wake::watch(app.clone());
        { let a = app.clone(); crate::load::watch(move |l| { *a.load.lock().unwrap() = Some(l); true }); }
        let at = l.local_addr()?;
        println!("Alcova is ready after {:.1} s on port {}", t.elapsed().as_secs_f32(), at.port());
        if let Some(code) = app.setup.lock().unwrap().as_ref() { println!("Set it up by opening http://{}/#/setup/{code}", if at.ip().is_unspecified() { format!("localhost:{}", at.port()) } else { at.to_string() }); }
        if !app.sign_in.load(Relaxed) && !at.ip().is_loopback() { println!("Signing in is off: everyone who can reach this address can use it."); }
        // Nothing else waits for it: without it the address can still be typed.
        let announced = if app.config.announce { crate::announce::start(at, announce_port).unwrap_or_else(|e| { tracing::warn!("telling the network that Alcova is here: {e}"); None }) } else { None };
        let (stop, stopping) = tokio::sync::oneshot::channel::<()>();
        let serving = axum::serve(l, router(app.clone()).into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(async { let _ = stopping.await; }).into_future();
        tokio::pin!(serving);
        tokio::select! { r = &mut serving => return Ok(r?), _ = crate::system::asked_to_stop() => {} }
        let _ = stop.send(());
        if let Some(a) = announced { a.stop(); }
        // Whoever is watching would otherwise keep it running until the video ends.
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), serving).await;
        Ok(())
    })
}

#[cfg(test)]
#[tokio::test]
async fn what_is_sent_goes_at_once() {
    let mut l = listen_at(SocketAddr::from(([127, 0, 0, 1], 0))).await.unwrap();
    let _browser = tokio::net::TcpStream::connect(l.local_addr().unwrap()).await.unwrap();
    assert!(l.accept().await.0.nodelay().unwrap());
}

#[cfg(test)]
mod tests {
    #[test]
    fn files_are_sent_packed_only_to_who_takes_them() {
        let asks = |v: &str, how: &str| super::takes(&[(axum::http::header::ACCEPT_ENCODING, v.parse().unwrap())].into_iter().collect(), how);
        assert!(asks("gzip, deflate, br, zstd", "br") && asks("GZIP;q=0.5", "gzip"));
        assert!(!asks("gzip, deflate", "br") && !asks("br;q=0, gzip", "br") && !asks("br; q=0.000", "br") && !asks("", "gzip") && !asks("brown", "br"));
        assert!(!super::takes(&Default::default(), "gzip"));
    }
}
