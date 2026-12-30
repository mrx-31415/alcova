//! Where plugins come from: the lists of Alcova's own plugins, those that `plugins.toml` beside the database names, and what Alcova installs from them
//! (docs/v1/plugin-sources.md). A plugin is a program with the server's own rights, so the app can't add a source: only
//! someone who can change files on the server can. A package is checked in full before anything of the plugin that runs
//! is touched, and the version before is kept, to go back to.
use crate::App;
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::plugins::{self, Permissions, Plugin, RawPermissions, folder};
use crate::problem::{Json, Path, Problem, R};
use anyhow::{Context, Result, bail, ensure};
use axum::extract::State;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path as File, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(sources)).routes(routes!(look)).routes(routes!(install)).routes(routes!(back)) }

/// What belongs to the plugin on this server and stays when its program is replaced.
const KEPT: [&str; 5] = ["store", "media", "work", "venv", "models"];
const MOST_LIST: u64 = 2 << 20;
const MOST_PACKAGE: u64 = 1 << 30;
const MOST_UNPACKED: u64 = 4 << 30;
const MOST_FILES: usize = 20_000;

// The lists --------------------------------------------------------------------------------------

/// The lists of Alcova's own plugins, one for each, which every release of the plugin writes anew. Nobody else can add to
/// them, and what they offer is installed only when an administrator says so. Tests ask nobody but themselves.
const OURS: &[&str] = if cfg!(test) { &[] } else { &[
    "https://github.com/mrx-31415/stash-auto-seek/releases/latest/download/auto-seek-alcova.toml",
    "https://github.com/mrx-31415/alcova-sharper-pictures/releases/latest/download/sharper-pictures-alcova.toml",
] };

/// `plugins.toml`, which only someone on the server can change.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Named { sources: Vec<String>, /** Whether Alcova's own are there too */ built_in: bool }
impl Default for Named { fn default() -> Named { Named { sources: vec![], built_in: true } } }
/// Those the server names come first, so a plugin that both have is theirs.
fn all_of(n: Named, ours: &[&str]) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for s in n.sources.into_iter().chain(ours.iter().filter(|_| n.built_in).map(|s| s.to_string())) { if !all.contains(&s) { all.push(s); } }
    all
}
fn file(a: &App) -> PathBuf { a.data.join("plugins.toml") }
fn named(a: &App) -> Result<Vec<String>> {
    let n = match std::fs::read_to_string(file(a)) {
        Ok(t) => toml::from_str(&t).map_err(|e| anyhow::anyhow!("plugins.toml: {}", e.message()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Named::default(),
        Err(e) => bail!("plugins.toml can't be read: {}", e.kind()),
    };
    Ok(all_of(n, OURS))
}

#[derive(Deserialize)]
struct RawSource { source: u32, name: String, #[serde(default)] plugin: Vec<toml::Value> }
#[derive(Deserialize)]
struct RawListed {
    id: String, name: String, version: String, needs: u32, file: String, sha256: String,
    #[serde(default)] kind: Option<String>, #[serde(default)] about: String, #[serde(default)] page: Option<String>, #[serde(default)] changes: String,
    #[serde(default)] systems: Vec<String>, #[serde(default)] withdrawn: Vec<String>, #[serde(default)] why: String,
    #[serde(flatten)] asks: RawPermissions,
}

#[derive(Serialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Offer { /** It isn't installed */ Install, /** A newer version than the one installed */ Update, /** The one installed is as new */ Same, /** It can't be installed: `cant` says why */ No }

/// A plugin in a source's list
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct Offered {
    pub id: String, pub name: String, pub version: String,
    /// What it does, in the words of the source
    pub about: String,
    /// Where to read more
    pub page: Option<String>,
    /// What is new in this version
    pub changes: String,
    /// What this version may do once it is on
    pub asks: Permissions,
    pub offer: Offer,
    /// Why it can't be installed here
    pub cant: Option<String>,
    /// The version that is installed was withdrawn by the source, for this reason. It keeps running until someone decides
    pub withdrawn: Option<String>,
    /// Whether the package is for the system the server runs on
    #[serde(skip)] fits: bool,
    #[serde(skip)] file: String,
    #[serde(skip)] sha256: String,
    #[serde(skip)] gone: Vec<String>,
}
#[derive(Serialize, ToSchema)]
pub struct PluginSource {
    /// Its address, or a file on the server
    #[schema(example = "https://plugins.example.org/alcova.toml")] pub address: String,
    pub name: Option<String>,
    /// It comes with Alcova, for its own plugins. `built_in = false` in the file leaves these out
    pub built_in: bool,
    /// When its list was read last, in Unix time
    pub read_at: Option<i64>,
    /// What went wrong the last time. The list read before still counts
    pub problem: Option<String>,
    pub plugins: Vec<Offered>,
}
#[derive(Serialize, ToSchema)]
pub struct PluginSources {
    /// The file on the server that names them
    pub file: String,
    /// What is wrong with that file
    pub problem: Option<String>,
    pub sources: Vec<PluginSource>,
}

/// Whether version `a` comes after `b`: number by number, and a version with a word behind it comes before the one without.
fn newer(a: &str, b: &str) -> bool {
    fn parts(v: &str) -> (Vec<u64>, String) {
        let v = v.trim_start_matches('v').split('+').next().unwrap_or_default();
        let (n, word) = v.split_once('-').unwrap_or((v, ""));
        let mut n: Vec<u64> = n.split('.').map(|x| x.parse().unwrap_or(0)).collect();
        while n.last() == Some(&0) { n.pop(); }
        (n, word.into())
    }
    let ((a, x), (b, y)) = (parts(a), parts(b));
    a.cmp(&b).then_with(|| x.is_empty().cmp(&y.is_empty())).then_with(|| x.cmp(&y)).is_gt()
}
fn system() -> String { format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH) }
fn web(at: &str) -> bool { at.starts_with("https://") || at.starts_with("http://") }

/// One plugin of a list. One that is written wrongly is left out, and the others stay.
fn listed(address: &str, v: &toml::Value) -> Option<Offered> {
    let l: RawListed = v.clone().try_into().ok()?;
    let short = |s: &str, n: usize| s.chars().filter(|c| !c.is_control()).take(n).collect::<String>();
    if !plugins::id_fits(&l.id) || l.name.trim().is_empty() || l.version.is_empty() || l.version.len() > 40 || l.version.chars().any(|c| c.is_control() || c == '/' || c == '\\') || l.sha256.len() != 64 { return None }
    // The file may be named from where the list is.
    let file = if web(address) { url::Url::parse(address).ok()?.join(&l.file).ok()?.to_string() } else { File::new(address).parent()?.join(&l.file).to_string_lossy().into_owned() };
    // A list from elsewhere can't point at a file on this server.
    if web(address) != web(&file) && web(address) { return None }
    let asks = l.asks.read();
    let fits = l.systems.is_empty() || l.systems.contains(&system());
    let cant = if l.kind.as_deref().is_some_and(|k| k != "program") { Some("It is of a kind this Alcova can't run yet".to_string()) }
        else if l.needs != crate::worker::PROTOCOL { Some(if l.needs > crate::worker::PROTOCOL { "It needs a newer Alcova" } else { "It is for an older Alcova" }.into()) }
        else if !fits { Some(format!("It isn't made for this system ({})", system())) }
        else if l.withdrawn.contains(&l.version) { Some(if l.why.is_empty() { "This version was withdrawn".into() } else { format!("This version was withdrawn: {}", short(&l.why, 200)) }) }
        else { asks.as_ref().err().cloned() };
    Some(Offered {
        name: short(&l.name, 60), version: l.version, about: short(&l.about, 300), page: l.page.filter(|p| p.starts_with("https://")), changes: short(&l.changes, 600),
        offer: if cant.is_some() { Offer::No } else { Offer::Install }, cant, asks: asks.unwrap_or_default(),
        withdrawn: (!l.withdrawn.is_empty()).then(|| short(&l.why, 200)), id: l.id, fits, file, sha256: l.sha256.to_ascii_lowercase(), gone: l.withdrawn,
    })
}
fn read_list(address: &str, text: &str) -> Result<(String, Vec<Offered>)> {
    let s: RawSource = toml::from_str(text).map_err(|e| anyhow::anyhow!("The list makes no sense: {}", e.message()))?;
    ensure!(s.source == 1, "The list is for a newer Alcova");
    let mut all: Vec<Offered> = vec![];
    // A plugin can have a package for each system, one after the other: the one for this system counts, or else the first.
    for l in s.plugin.iter().take(500).filter_map(|v| listed(address, v)) {
        match all.iter_mut().find(|x| x.id == l.id) { None => all.push(l), Some(x) => if l.fits && !x.fits { *x = l } }
    }
    Ok((s.name.chars().filter(|c| !c.is_control()).take(60).collect(), all))
}

fn agent(wait: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(wait)).max_redirects(5).https_only(true).user_agent(format!("alcova/{}", env!("CARGO_PKG_VERSION"))).build().new_agent()
}
/// Opens an address or a file on the server. Only https, or this very computer, where nobody is in between.
pub(crate) fn open(at: &str, wait: Duration) -> Result<Box<dyn Read>> {
    if !web(at) { return Ok(Box::new(std::fs::File::open(at).map_err(|e| anyhow::anyhow!("{at} can't be read: {}", e.kind()))?)) }
    let u = url::Url::parse(at).context("That isn't an address")?;
    let here = u.scheme() == "http" && matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    ensure!(here || u.scheme() == "https", "Only addresses with https are used");
    let http = if here { ureq::Agent::config_builder().timeout_global(Some(wait)).max_redirects(0).build().new_agent() } else { agent(wait) };
    let r = http.get(at).call().map_err(|e| match e { ureq::Error::StatusCode(n) => anyhow::anyhow!("{} answered {n}", u.host_str().unwrap_or_default()), _ => anyhow::anyhow!("{} can't be reached", u.host_str().unwrap_or_default()) })?;
    ensure!(r.status().is_success(), "{} answered {}", u.host_str().unwrap_or_default(), r.status().as_u16());
    Ok(Box::new(r.into_body().into_reader()))
}

/// Where the list that was read last is kept, and beside it what went wrong since.
fn kept(a: &App, address: &str) -> PathBuf {
    let h: String = Sha256::digest(address.as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect();
    a.data.join("cache").join("plugin-sources").join(format!("{h}.toml"))
}
fn seconds(p: &File) -> Option<i64> { Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64) }

fn fetch(a: &App, address: &str) {
    let at = kept(a, address);
    let done = || -> Result<()> {
        let mut b = String::new();
        open(address, Duration::from_secs(15))?.take(MOST_LIST).read_to_string(&mut b).map_err(|_| anyhow::anyhow!("The list isn't text"))?;
        read_list(address, &b)?;
        std::fs::create_dir_all(at.parent().unwrap())?;
        crate::config::write(&at, &b)
    }();
    let bad = at.with_extension("problem");
    let _ = match done { Ok(()) => std::fs::remove_file(bad), Err(e) => std::fs::create_dir_all(at.parent().unwrap()).and_then(|_| std::fs::write(bad, format!("{e:#}"))) };
}

fn shown(a: &App) -> Result<PluginSources> {
    let (names, problem) = match named(a) { Ok(n) => (n, None), Err(e) => (vec![], Some(e.to_string())) };
    let have: Vec<(String, Option<String>)> = plugins::sync(a)?.into_iter().map(|(id, m)| (id, m.ok().map(|m| m.version))).collect();
    let sources = names.into_iter().map(|address| {
        let at = kept(a, &address);
        let mut problem = std::fs::read_to_string(at.with_extension("problem")).ok();
        let (name, mut plugins) = match std::fs::read_to_string(&at) {
            Ok(t) => match read_list(&address, &t) { Ok((n, l)) => (Some(n), l), Err(e) => { problem = Some(e.to_string()); (None, vec![]) } },
            Err(_) => (None, vec![]),
        };
        for l in &mut plugins {
            let had = have.iter().find(|h| h.0 == l.id);
            let from = origin(a, &l.id);
            let version = had.and_then(|h| h.1.as_deref());
            let ours = from.as_ref().is_none_or(|f| f.source == address);
            // A version is only withdrawn by the source it came from.
            l.withdrawn = l.withdrawn.take().filter(|_| from.is_some() && ours && version.is_some_and(|v| l.gone.iter().any(|g| g == v)));
            if l.offer == Offer::No { continue }
            if had.is_some() {
                l.offer = if !ours { l.cant = Some("The one installed is from another source".into()); Offer::No } else if version.is_none_or(|v| newer(&l.version, v)) || l.withdrawn.is_some() { Offer::Update } else { Offer::Same };
            }
        }
        PluginSource { built_in: OURS.contains(&address.as_str()), read_at: seconds(&at), name, problem, plugins, address }
    }).collect();
    Ok(PluginSources { file: file(a).display().to_string(), problem, sources })
}

/// Where plugins come from, and what is there. Nothing is asked for: this is what was read last
#[utoipa::path(get, path = "/plugin-sources", tag = "Plugins", responses((status = 200, body = PluginSources)))]
async fn sources(State(a): S, who: Who) -> R<Json<PluginSources>> { who.must_administer()?; blocking(move || Ok(Json(shown(&a)?))).await }

/// Read the lists again, to see what is new
#[utoipa::path(post, path = "/plugin-sources/look", tag = "Plugins", responses((status = 200, body = PluginSources)))]
async fn look(State(a): S, who: Who) -> R<Json<PluginSources>> {
    who.must_administer()?;
    blocking(move || {
        std::thread::scope(|s| for n in named(&a).unwrap_or_default() { let a = &a; s.spawn(move || fetch(a, &n)); });
        Ok(Json(shown(&a)?))
    }).await
}

// Installing -------------------------------------------------------------------------------------

/// What Alcova keeps about a plugin it installed: where it is from, and the version before.
fn room(a: &App, id: &str) -> PathBuf { a.data.join("plugin-packages").join(id) }
#[derive(Serialize, Deserialize)]
struct Origin { source: String, version: String }
/// The source of the version that is there now. One put there by hand since has none.
fn origin(a: &App, id: &str) -> Option<Origin> {
    let o: Origin = serde_json::from_slice(&std::fs::read(room(a, id).join("from.json")).ok()?).ok()?;
    (version_in(&folder(a, id))? == o.version).then_some(o)
}
fn version_in(dir: &File) -> Option<String> { plugins::parse_manifest(&std::fs::read_to_string(dir.join("plugin.toml")).ok()?).ok().map(|m| m.version) }
/// The source a plugin came from, and the version to go back to
pub fn history(a: &App, id: &str) -> (Option<String>, Option<String>) { (origin(a, id).map(|o| o.source), version_in(&room(a, id).join("before"))) }
/// Its packages go with the plugin.
pub fn forget(a: &App, id: &str) { let _ = std::fs::remove_dir_all(room(a, id)); }

/// One at a time: two would take each other's files.
fn alone(a: &App) -> Result<std::sync::MutexGuard<'_, ()>> {
    match a.plugins.installing.try_lock() {
        Ok(g) => Ok(g), Err(std::sync::TryLockError::Poisoned(p)) => Ok(p.into_inner()),
        Err(_) => Err(Problem::new(axum::http::StatusCode::CONFLICT, "busy", "Another plugin is being installed. Try again in a moment").into()),
    }
}

/// Gets the package, and stops as soon as it is longer than it may be. Only the file that was listed is any good.
pub(crate) fn download(at: &str, sha256: &str, to: &File) -> Result<()> {
    let (mut from, mut out, mut h, mut n, mut b) = (open(at, Duration::from_secs(1800))?, std::fs::File::create(to)?, Sha256::new(), 0u64, vec![0u8; 1 << 16]);
    loop {
        let k = match from.read(&mut b) { Ok(k) => k, Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue, Err(_) => bail!("The download broke off. Nothing was changed") };
        if k == 0 { break }
        n += k as u64;
        ensure!(n <= MOST_PACKAGE, "The package is larger than 1 GB");
        h.update(&b[..k]);
        out.write_all(&b[..k])?;
    }
    out.flush()?;
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    ensure!(got == sha256, "The package isn't the one the source lists: its checksum differs. Nothing was changed");
    Ok(())
}

/// Unpacks into an empty folder, and only plain files with plain names inside it.
fn unpack(package: &File, to: &File) -> Result<()> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(package)?).ok().context("The package isn't a zip")?;
    ensure!(z.len() <= MOST_FILES, "The package has too many files");
    // Either the plugin itself, or one folder with it, as many tools pack it.
    let names: Vec<String> = z.file_names().map(|n| n.map(|n| n.into_owned())).collect::<Result<_, _>>().ok().context("The package is damaged")?;
    let top = if names.iter().any(|n| n == "plugin.toml") { String::new() } else {
        names.iter().find(|n| n.ends_with("/plugin.toml") && n.matches('/').count() == 1).map(|n| n.trim_end_matches("plugin.toml").to_string()).filter(|t| names.iter().all(|n| n.starts_with(t.as_str()))).context("The package has no plugin.toml")?
    };
    let mut left = MOST_UNPACKED;
    for i in 0..z.len() {
        let f = z.by_index(i).ok().context("The package is damaged")?;
        let full = f.name().ok().context("The package is damaged")?.into_owned();
        let odd = || format!("The package has a file with a name that isn't plain: {}", full.chars().filter(|c| !c.is_control()).take(80).collect::<String>());
        ensure!(!f.is_symlink() && !full.contains(['\\', ':']) && f.enclosed_name().is_some(), odd());
        let name = full.strip_prefix(top.as_str()).unwrap_or_default().to_string();
        if name.is_empty() { continue }
        // An empty part would make it start at the root of the disk.
        ensure!(name.trim_end_matches('/').split('/').all(|p| !p.is_empty() && p != "." && p != ".."), odd());
        ensure!(!KEPT.contains(&name.split('/').next().unwrap_or_default()), "The package has a folder that belongs to the server: {}", name.split('/').next().unwrap_or_default());
        let at = to.join(&name);
        if f.is_dir() { std::fs::create_dir_all(&at)?; continue }
        std::fs::create_dir_all(at.parent().unwrap())?;
        #[cfg(unix)] let runs = f.unix_mode().is_some_and(|m| m & 0o111 != 0);
        let mut out = std::fs::File::options().write(true).create_new(true).open(&at).ok().with_context(|| format!("The package has {name} twice"))?;
        // What it says about its size isn't believed.
        let n = std::io::copy(&mut f.take(left + 1), &mut out).ok().context("The package is damaged")?;
        ensure!(n <= left, "The package unpacks to more than 4 GB");
        left -= n;
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(&at, std::fs::Permissions::from_mode(if runs { 0o755 } else { 0o644 }))?; }
    }
    Ok(())
}

fn entries(dir: &File) -> Result<Vec<(String, PathBuf)>> {
    if !dir.exists() { return Ok(vec![]) }
    Ok(std::fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?.into_iter().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path())).filter(|(n, _)| !KEPT.contains(&n.as_str())).collect())
}
/// Puts back what was there when a change was broken off: `out` is the old program half taken out, `old` all of it.
fn mend(live: &File, room: &File) -> Result<()> {
    let (out, old) = (room.join("out"), room.join("old"));
    if old.exists() { for (_, p) in entries(live)? { if p.is_dir() { std::fs::remove_dir_all(p)? } else { std::fs::remove_file(p)? } } }
    for from in [old, out] {
        for (n, p) in entries(&from)? { std::fs::rename(p, live.join(n))?; }
        if from.exists() { std::fs::remove_dir_all(&from)?; }
    }
    // A plugin that was never all there isn't one.
    if live.exists() && !live.join("plugin.toml").exists() && std::fs::read_dir(live)?.next().is_none() { std::fs::remove_dir(live)?; }
    Ok(())
}
/// Exchanges the program in `live` for the one in `new`. What the plugin keeps stays where it is; the old program ends
/// up in `before`. Only names change, so it takes no time, and each step can be undone.
fn swap(live: &File, room: &File, new: &File) -> Result<()> {
    let (out, old, before) = (room.join("out"), room.join("old"), room.join("before"));
    mend(live, room)?;
    std::fs::create_dir_all(live)?;
    std::fs::create_dir_all(&out)?;
    let go = || -> Result<()> {
        for (n, p) in entries(live)? { std::fs::rename(p, out.join(n))?; }
        std::fs::rename(&out, &old)?;
        // The manifest comes last: without it there is no plugin.
        let mut all = entries(new)?;
        all.sort_by_key(|e| e.0 == "plugin.toml");
        for (n, p) in all { std::fs::rename(p, live.join(n))?; }
        Ok(())
    };
    if let Err(e) = go() { mend(live, room)?; return Err(e) }
    // From here on the new one counts.
    if before.exists() { std::fs::remove_dir_all(&before)?; }
    if old.join("plugin.toml").exists() { std::fs::rename(&old, &before)?; } else { std::fs::remove_dir_all(&old)?; }
    let _ = std::fs::remove_dir_all(new);
    Ok(())
}
/// After a start: finishes nothing, but undoes what was broken off.
pub fn tidy(a: &App) {
    let Ok(all) = std::fs::read_dir(a.data.join("plugin-packages")) else { return };
    for e in all.flatten() {
        let id = e.file_name().to_string_lossy().into_owned();
        if let Err(e) = mend(&folder(a, &id), &e.path()) { tracing::error!("putting back plugin {id}: {e:#}"); }
        for left in ["new", "package.zip"] { let p = e.path().join(left); let _ = if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }; }
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"source": "https://plugins.example.org/alcova.toml", "version": "1.2.0"}))]
struct Install {
    /// The source's address, as in the list of sources
    source: String,
    /// The version that was shown, so that nothing else is installed than what was agreed to
    version: String,
    /// Agree to what this version asks for beyond what was allowed. Without it, such an update of a plugin that is on is
    /// refused, and the one that runs stays
    #[serde(default)] allow: bool,
}

/// Install a plugin from a source, or update it. A new one is off until it is turned on; one that is on stays on
#[utoipa::path(post, path = "/plugins/{id}/install", tag = "Plugins", params(("id" = String, Path)), request_body = Install, responses((status = 200, body = Plugin)))]
async fn install(State(a): S, who: Who, Path(id): Path<String>, Json(b): Json<Install>) -> R<Json<Plugin>> {
    who.must_administer()?;
    blocking(move || {
        let _one = alone(&a)?;
        let all = shown(&a)?;
        let l = all.sources.iter().find(|s| s.address == b.source).and_then(|s| s.plugins.iter().find(|p| p.id == id)).ok_or_else(Problem::not_found)?;
        if let Some(c) = &l.cant { return Err(Problem::field("id", c.clone()).into()) }
        if l.version != b.version { return Err(Problem::field("version", format!("The source has {} now. Look at it again first", l.version)).into()) }
        plugins::may_grow(&a, &id, &l.asks, b.allow)?;
        let room = room(&a, &id);
        std::fs::create_dir_all(&room)?;
        let (package, new) = (room.join("package.zip"), room.join("new"));
        let _ = std::fs::remove_dir_all(&new);
        std::fs::create_dir_all(&new)?;
        let ready = || -> Result<()> {
            download(&l.file, &l.sha256, &package)?;
            unpack(&package, &new)?;
            let m = plugins::parse_manifest(&std::fs::read_to_string(new.join("plugin.toml"))?).map_err(|e| anyhow::anyhow!("Its manifest has a problem: {e}"))?;
            ensure!(m.id == l.id && m.version == l.version && m.permissions.same(&l.asks), "The package isn't what the source says: its name, version or what it asks for differ. Nothing was changed");
            // On whichever system: a worker machine may have another one than this server.
            ensure!(m.command.is_empty() || [true, false].iter().any(|w| plugins::program_in(&new, &m.command, *w).is_some()), "The package lacks its program, {}", m.command);
            Ok(())
        }();
        let _ = std::fs::remove_file(&package);
        if let Err(e) = ready { let _ = std::fs::remove_dir_all(&new); return Err(e) }
        a.plugins.while_stopped(&id, || a.serving.while_stopped(&id, || { swap(&folder(&a, &id), &room, &new)?; Ok(std::fs::write(room.join("from.json"), serde_json::to_vec(&Origin { source: b.source.clone(), version: b.version.clone() })?)?) }))?;
        tracing::info!("plugin {id} {} was installed", l.version);
        plugins::settle(&a, &id, b.allow).map(Json)
    }).await
}

/// Go back to the version before the last update. The newer one goes
#[utoipa::path(post, path = "/plugins/{id}/back", tag = "Plugins", params(("id" = String, Path)), responses((status = 200, body = Plugin)))]
async fn back(State(a): S, who: Who, Path(id): Path<String>) -> R<Json<Plugin>> {
    who.must_administer()?;
    blocking(move || {
        let _one = alone(&a)?;
        if !plugins::id_fits(&id) { return Err(Problem::not_found().into()) }
        let (room, live) = (room(&a, &id), folder(&a, &id));
        let Some(version) = version_in(&room.join("before")).filter(|_| live.exists()) else { return Err(Problem::not_found().into()) };
        if shown(&a)?.sources.iter().any(|s| s.plugins.iter().any(|p| p.id == id && p.gone.contains(&version))) { return Err(Problem::field("id", format!("Version {version} was withdrawn")).into()) }
        let from = origin(&a, &id).map(|o| o.source);
        let new = room.join("new");
        let _ = std::fs::remove_dir_all(&new);
        a.plugins.while_stopped(&id, || a.serving.while_stopped(&id, || {
            std::fs::rename(room.join("before"), &new)?;
            if let Err(e) = swap(&live, &room, &new) { if new.exists() { std::fs::rename(&new, room.join("before"))?; } return Err(e) }
            let _ = std::fs::remove_dir_all(room.join("before"));
            if let Some(source) = from { std::fs::write(room.join("from.json"), serde_json::to_vec(&Origin { source, version: version.clone() })?)?; }
            Ok(())
        }))?;
        tracing::info!("plugin {id} is back at {version}");
        plugins::settle(&a, &id, false).map(Json)
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn its_own_lists_are_there_unless_the_file_says_no() {
        let of = |t: &str| all_of(toml::from_str(t).unwrap(), &["ours"]);
        assert_eq!(all_of(Named::default(), &["ours"]), ["ours"]);
        assert_eq!((of(""), of("sources = [\"theirs\", \"theirs\"]")), (vec!["ours".to_string()], vec!["theirs".to_string(), "ours".into()]));
        assert_eq!(of("sources = [\"ours\", \"theirs\"]"), ["ours", "theirs"], "each is there once");
        assert!(of("built_in = false").is_empty() && toml::from_str::<Named>("builtin = false").is_err());
        // Tests ask nobody on the internet.
        assert!(OURS.is_empty());
    }
}
