mod api;
mod db;
mod import;
mod jobs;
mod media;
mod query;
mod scan;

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
    #[serde(default = "listen")]
    pub listen: String,
    #[serde(default = "quick_every")]
    pub quick_scan_minutes: u64,
    #[serde(default = "full_every")]
    pub full_scan_hours: u64,
}
fn listen() -> String { "127.0.0.1:8590".into() }
fn quick_every() -> u64 { 5 }
fn full_every() -> u64 { 24 }

pub struct App {
    pub db: Arc<db::Db>,
    pub queue: Arc<jobs::Queue>,
    pub cache: query::Cache,
    pub config: Config,
    pub data: PathBuf,
    pub token: String,
    pub thumb_permits: Arc<tokio::sync::Semaphore>,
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
    let conf = cli.data.join("config.toml");
    let config: Config = toml::from_str(&std::fs::read_to_string(&conf).with_context(|| format!("reading {}", conf.display()))?)?;
    let file = cli.data.join("library.db");
    match cli.cmd {
        Cmd::Import { source } => import::run(&source, &file, &config.stash_prefix),
        Cmd::Scan { mode, path, force } => {
            let r = scan::run(&db::Db::open(&file)?, &options(&config, mode, path, force)?, &|_, _| Ok(()))?;
            println!("{}", serde_json::to_string_pretty(&r)?);
            Ok(())
        }
        Cmd::Serve { listen } => serve(cli.data, config, &file, listen),
    }
}

#[tokio::main]
async fn serve(data: PathBuf, config: Config, file: &Path, listen: Option<String>) -> Result<()> {
    let db = Arc::new(db::Db::open(file)?);
    let cores = std::thread::available_parallelism()?.get();
    let queue = jobs::Queue::new(db.clone(), (cores as i64 / 2).max(1))?;
    let listen = listen.unwrap_or(config.listen.clone());
    options(&config, scan::Mode::Quick, String::new(), false)?; // report bad exclude patterns now
    let app = Arc::new(App { token: token(&data)?, db, queue, cache: Default::default(), config, data, thumb_permits: Arc::new(tokio::sync::Semaphore::new((cores - 1).max(1))) });

    let a = app.clone();
    app.queue.register("scan", false, move |ctx| {
        let p = &ctx.job.payload;
        let mode: scan::Mode = serde_json::from_value(p["mode"].clone())?;
        let o = options(&a.config, mode, p["path"].as_str().unwrap_or("").into(), p["force"].as_bool().unwrap_or(false))?;
        let r = scan::run(&a.db, &o, &|n, total| ctx.progress((total > 0).then(|| (n as f64 / total as f64).min(1.0)), &format!("{n} folders")))?;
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
        let r = media::probe(&a.db, &a.config.library, int(&ctx.job.payload, "file")?)?;
        let _ = a.queue.events.send(json!({"type": "library"}));
        Ok(r)
    });
    let a = app.clone();
    app.queue.register("thumb", true, move |ctx| media::thumb(&a, int(&ctx.job.payload, "scene")?).map(|_| String::new()));

    tokio::spawn(app.queue.clone().run());
    let a = app.clone();
    tokio::task::spawn_blocking(move || match media::backfill_thumbs(&a) {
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
