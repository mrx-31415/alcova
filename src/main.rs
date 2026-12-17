mod api;
mod db;
mod edit;
mod import;
mod index;
mod jobs;
mod media;
mod pass;
mod play;
mod plugins;
mod phash;
mod query;
mod scan;
mod stashbox;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[derive(Parser)]
struct Cli {
    /// Holds config.toml, the database and the thumbnail cache.
    #[arg(long, default_value = "data", global = true)]
    data: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}
#[derive(Subcommand)]
enum Cmd {
    /// Build the library from a copy of a Stash database
    Import { source: PathBuf },
    /// Scan once and print what was found
    Scan { #[arg(value_enum, default_value = "quick")] mode: scan::Mode, #[arg(long, default_value = "")] path: String, #[arg(long)] force: bool },
    Serve { #[arg(long)] listen: Option<String> },
    /// Used by the server itself: decodes one file in a process of its own
    #[command(hide = true)]
    Play,
    #[command(hide = true)]
    Pass { file: PathBuf, duration: f64, hash: String, data: PathBuf, threads: usize },
    /// Treat files as just arrived, process them fully and print timings as JSON
    Ingest { files: Vec<String> },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Where the media is on this machine. Only ever read.
    pub library: PathBuf,
    /// What Stash called that same folder.
    pub stash_prefix: String,
    pub stash_generated: PathBuf,
    pub stash_blobs: PathBuf,
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Stash's config.yml. If set, new scenes are looked up on its first stash-box.
    pub stash_config: Option<PathBuf>,
    /// If set, only performers with these genders are added by lookups, e.g. ["FEMALE"].
    #[serde(default)]
    pub performer_genders: Vec<String>,
    #[serde(default = "listen")]
    pub listen: String,
    /// Make missing thumbnails in the background instead of only when they're first seen.
    #[serde(default = "yes")]
    pub thumbnails_ahead: bool,
    #[serde(default = "quick_every")]
    pub quick_scan_minutes: u64,
    #[serde(default = "full_every")]
    pub full_scan_hours: u64,
}
fn listen() -> String { "127.0.0.1:8590".into() }
fn yes() -> bool { true }
fn quick_every() -> u64 { 5 }
fn full_every() -> u64 { 24 }

pub struct App {
    pub db: Arc<db::Db>,
    pub queue: Arc<jobs::Queue>,
    pub index: index::Index,
    pub cache: query::Cache,
    pub helpers: play::Helpers,
    pub plugins: plugins::Plugins,
    pub runtime: tokio::runtime::Handle,
    pub config: Config,
    pub data: PathBuf,
    pub token: String,
    pub thumb_permits: Arc<tokio::sync::Semaphore>,
    pub slots: media::Slots,
    pub stashbox: Option<stashbox::StashBox>,
}

impl App {
    /// Call after committing changes to these scenes: updates the index and drops cached results.
    pub fn scenes_changed(&self, scenes: &[i64]) {
        if let Err(e) = self.index.refresh(&self.db, scenes) {
            tracing::error!("updating the index: {e:#}; loading it again");
            if let Err(e) = self.index.load(&self.db) { tracing::error!("loading the index: {e:#}"); }
        }
        self.plugins.forget(scenes);
        self.db.library_changed();
    }
}

pub fn scan_job(mode: scan::Mode, path: &str, force: bool, priority: i64) -> jobs::NewJob {
    let key = format!("{mode:?}:{path}:{force}");
    jobs::NewJob::core("scan", "scan", priority, key, json!({"mode": mode, "path": path, "force": force}))
}
fn options(c: &Config, mode: scan::Mode, path: String, force: bool) -> Result<scan::Options> {
    let exclude = c.exclude.iter().map(|e| Regex::new(&format!("(?i){e}")).with_context(|| format!("exclude pattern {e:?}"))).collect::<Result<_>>()?;
    Ok(scan::Options { root: c.library.clone(), exclude, mode, path, force, settle_s: 30 })
}

fn token(data: &Path) -> Result<String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let p = data.join("token");
    if let Ok(t) = std::fs::read_to_string(&p) && t.trim().len() >= 32 { return Ok(t.trim().into()); }
    let t = format!("{:032x}", rand::random::<u128>());
    std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(p)?.write_all(t.as_bytes())?;
    Ok(t)
}

fn main() -> Result<()> {
    tracing_subscriber::fmt().with_writer(std::io::stderr).init();
    let cli = Cli::parse();
    if matches!(cli.cmd, Cmd::Play) { return play::helper(); }
    if let Cmd::Pass { file, duration, hash, data, threads } = &cli.cmd { return pass::run(file, *duration, hash, data, *threads); }
    let conf = cli.data.join("config.toml");
    let config: Config = toml::from_str(&std::fs::read_to_string(&conf).with_context(|| format!("reading {}", conf.display()))?)?;
    let file = cli.data.join("library.db");
    match cli.cmd {
        Cmd::Import { source } => import::run(&source, &file, &config.stash_prefix),
        Cmd::Scan { mode, path, force } => {
            let (r, _) = scan::run(&db::Db::open(&file)?, &options(&config, mode, path, force)?, &|_, _| Ok(()))?;
            println!("{}", serde_json::to_string_pretty(&r)?);
            Ok(())
        }
        Cmd::Serve { listen } => serve(cli.data, config, &file, listen),
        Cmd::Ingest { files } => ingest(cli.data, config, &file, &files),
        Cmd::Pass { .. } | Cmd::Play => unreachable!(),
    }
}

/// Opens everything and registers what each kind of job does.
fn start(data: PathBuf, config: Config, file: &Path) -> Result<Arc<App>> {
    let db = Arc::new(db::Db::open(file)?);
    let cores = std::thread::available_parallelism()?.get();
    let queue = jobs::Queue::new(db.clone(), (cores as i64 / 2).max(1))?;
    options(&config, scan::Mode::Quick, String::new(), false)?; // report bad exclude patterns now
    let stashbox = config.stash_config.as_deref().map(stashbox::StashBox::from_stash_config).transpose()?;
    let app = Arc::new(App { token: token(&data)?, slots: media::Slots::new(cores), stashbox, db, queue, index: Default::default(), helpers: Default::default(), plugins: plugins::Plugins::load(&data)?, runtime: tokio::runtime::Handle::current(), cache: Default::default(), config, data, thumb_permits: Arc::new(tokio::sync::Semaphore::new((cores - 1).max(1))) });

    let t = std::time::Instant::now();
    app.index.load(&app.db)?;
    tracing::info!("loaded the index in {:?}", t.elapsed());

    let a = app.clone();
    app.queue.register("scan", false, move |ctx| {
        let p = &ctx.job.payload;
        let mode: scan::Mode = serde_json::from_value(p["mode"].clone())?;
        let o = options(&a.config, mode, p["path"].as_str().unwrap_or("").into(), p["force"].as_bool().unwrap_or(false))?;
        let (r, moved) = scan::run(&a.db, &o, &|n, total| ctx.progress((total > 0).then(|| (n as f64 / total as f64).min(1.0)), &format!("{n} folders")))?;
        a.scenes_changed(&moved);
        if r.settling > 0 {
            let mut again = scan_job(scan::Mode::Quick, "", false, jobs::NORMAL);
            again.delay_s = 45;
            again.dedupe = Some("settle".into());
            a.queue.enqueue(&again)?;
        }
        if r.added + r.changed + r.moved + r.missing + r.returned > 0 { let _ = a.queue.events.send(json!({"type": "library"})); }
        Ok(format!("{mode:?}: {} added, {} changed, {} moved, {} missing, {} folders listed in {} ms", r.added, r.changed, r.moved, r.missing, r.folders_listed, r.ms))
    });
    let int = |v: &Value, k: &str| v[k].as_i64().with_context(|| format!("the job has no {k}"));
    let a = app.clone();
    app.queue.register("probe", true, move |ctx| {
        a.scenes_changed(&media::probe(&a.db, &a.config.library, int(&ctx.job.payload, "file")?, a.stashbox.is_some())?);
        let _ = a.queue.events.send(json!({"type": "library"}));
        Ok(String::new())
    });
    let a = app.clone();
    app.queue.register("thumb", true, move |ctx| media::thumb(&a, int(&ctx.job.payload, "scene")?).map(|_| String::new()));

    let a = app.clone();
    app.queue.register("assets", true, move |ctx| media::assets(&a, ctx, int(&ctx.job.payload, "scene")?).map(|_| String::new()));
    let a = app.clone();
    app.queue.register("phash", true, move |ctx| media::phash(&a, ctx, int(&ctx.job.payload, "scene")?).map(|_| String::new()));
    let a = app.clone();
    app.queue.register("lookup", true, move |ctx| stashbox::lookup(&a, ctx));
    let a = app.clone();
    app.queue.register("sprite", true, move |ctx| media::sprite(&a, int(&ctx.job.payload, "scene")?).map(|_| String::new()));
    let a = app.clone();
    app.queue.register("preview", true, move |ctx| media::preview(&a, int(&ctx.job.payload, "scene")?).map(|_| String::new()));
    Ok(app)
}

/// Puts files into the library the way a scan would, then waits for all their jobs.
#[tokio::main]
async fn ingest(data: PathBuf, config: Config, file: &Path, files: &[String]) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let app = tokio::task::block_in_place(|| start(data, config, file))?;
    app.db.read(|c| { anyhow::ensure!(!c.prepare("SELECT 1 FROM jobs WHERE state IN ('queued','running')")?.exists([])?, "other jobs are waiting, so timings would be wrong"); Ok(()) })?;
    let found: Vec<_> = files.iter().map(|f| Ok((f, std::fs::metadata(app.config.library.join(f))?))).collect::<Result<_>>()?;
    let began = std::time::Instant::now();
    *app.queue.trace.lock().unwrap() = Some((began, vec![]));
    app.db.write(|c| {
        for (f, m) in &found {
            let (folder, name) = f.rsplit_once('/').unwrap_or(("", f));
            c.execute("INSERT OR IGNORE INTO folders(path) VALUES(?1)", [folder])?;
            let id: i64 = c.query_row("INSERT INTO files(folder_id,name,size,mtime_ns,inode) SELECT id,?2,?3,?4,?5 FROM folders WHERE path=?1 RETURNING id",
                rusqlite::params![folder, name, m.len() as i64, m.mtime() * 1_000_000_000 + m.mtime_nsec(), m.ino() as i64], |r| r.get(0))?;
            jobs::insert(c, &scan::probe(id))?;
        }
        Ok(())
    })?;
    tokio::spawn(app.queue.clone().run());
    loop {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if !app.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM jobs WHERE state IN ('queued','running')")?.exists([])?))? { break; }
    }
    let total = began.elapsed().as_secs_f64();
    let steps = app.queue.trace.lock().unwrap().take().unwrap().1;
    println!("{}", json!({"total": total, "steps": steps}));
    Ok(())
}

#[tokio::main]
async fn serve(data: PathBuf, config: Config, file: &Path, listen: Option<String>) -> Result<()> {
    let app = tokio::task::block_in_place(|| start(data, config, file))?;
    let listen = listen.unwrap_or(app.config.listen.clone());
    tokio::spawn(app.queue.clone().run());
    let a = app.clone();
    app.helpers.refill();
    plugins::Plugins::start(&app);
    tokio::task::spawn_blocking(move || match if a.config.thumbnails_ahead { media::backfill_thumbs(&a) } else { Ok(0) } {
        Ok(n) => tracing::info!("{n} thumbnails to make in the background"),
        Err(e) => tracing::error!("queueing thumbnails: {e:#}"),
    });
    for (mode, every) in [(scan::Mode::Quick, app.config.quick_scan_minutes * 60), (scan::Mode::Full, app.config.full_scan_hours * 3600)] {
        if every == 0 { continue; }
        let q = app.queue.clone();
        tokio::spawn(async move {
            let mut t = tokio::time::interval(Duration::from_secs(every));
            if mode == scan::Mode::Full { t.tick().await; } // not at every start
            loop {
                t.tick().await;
                let q = q.clone();
                let _ = tokio::task::spawn_blocking(move || q.enqueue(&scan_job(mode, "", false, jobs::NORMAL))).await;
            }
        });
    }

    let l = tokio::net::TcpListener::bind(&listen).await.with_context(|| format!("listening on {listen}"))?;
    println!("http://{listen}/?token={}", app.token);
    axum::serve(l, api::router(app)).await?;
    Ok(())
}
