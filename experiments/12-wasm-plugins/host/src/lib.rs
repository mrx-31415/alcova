//! Badge plugins, least privilege: a plugin sees one projected scene and returns a short label, or the card keeps
//! its built-in badge. Everything that can be refused is refused before the plugin runs.
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use wasmtime::component::{Component, Linker, ResourceTable};
use wasmtime::{Config, Engine, ResourceLimiter, Store, StoreLimits, StoreLimitsBuilder, Trap};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

mod bindings {
    wasmtime::component::bindgen!({ path: "../wit-badge", world: "badge" });
}
pub use bindings::BadgePre;
pub use bindings::alcova::badge::types::{SceneView, Tone};

/// The badge interface this host speaks. A 0.x minor is a breaking change; a newer patch than ours isn't known yet.
pub const INTERFACE: &str = "alcova:badge";
pub const INTERFACE_VERSION: (u64, u64, u64) = (0, 1, 0);
pub const MANIFEST_FORMAT: u32 = 1;
pub const MAX_LABEL_CHARS: usize = 24;
pub const MEMORY: usize = 64 << 20;
pub const TICK: Duration = Duration::from_millis(10);
/// A badge is drawn on every card of a list: it gets 40–50 ms, not the second an action gets.
pub const BADGE_TICKS: u64 = 5;
const SLOTS: &[&str] = &["scene-badge"];
/// What a component may import: the WASI basics Rust's own library expects, granted nothing (no folders, no
/// environment, no arguments, output thrown away), and the badge types, which hold no functions. Sockets, HTTP and
/// Alcova's action host are not among them.
const IMPORTS: &[&str] = &["alcova:badge/types@", "wasi:cli/", "wasi:io/", "wasi:clocks/", "wasi:random/", "wasi:filesystem/"];

/// A field of a scene a badge plugin may ask for. There is no capability for anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Read { Title, Duration, Tags }

impl Read {
    pub fn parse(s: &str) -> Option<Read> {
        Some(match s { "scene.title" => Read::Title, "scene.duration" => Read::Duration, "scene.tags" => Read::Tags, _ => return None })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest { manifest: u32, id: String, version: String, interface: String, component: String, slots: Vec<String>, reads: Vec<String> }

#[derive(Clone, Debug)]
pub struct Manifest { pub id: String, pub version: String, pub component: String, pub reads: BTreeSet<Read> }

fn semver(v: &str) -> Option<(u64, u64, u64)> {
    let mut p = v.split('.').map(|n| if n.is_empty() || (n.len() > 1 && n.starts_with('0')) { None } else { n.parse().ok() });
    let v = (p.next()??, p.next()??, p.next()??);
    p.next().is_none().then_some(v)
}

/// Same package; same major (and minor, under 1.0); no newer than this host.
fn compatible(interface: &str) -> Result<(), String> {
    let (package, version) = interface.split_once('@').ok_or("interface has no version")?;
    if package != INTERFACE { return Err(format!("interface {package} is not {INTERFACE}")) }
    let v = semver(version).ok_or("interface version is not x.y.z")?;
    let ours = INTERFACE_VERSION;
    let same = if ours.0 == 0 { v.0 == 0 && v.1 == ours.1 } else { v.0 == ours.0 };
    if same && v <= ours { Ok(()) } else { Err(format!("interface {version} is not compatible with {}.{}.{}", ours.0, ours.1, ours.2)) }
}

pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let m: RawManifest = toml::from_str(text).map_err(|e| e.message().to_string())?;
    if m.manifest != MANIFEST_FORMAT { return Err(format!("manifest format {} is unknown", m.manifest)) }
    let id_ok = (1..=40).contains(&m.id.len()) && m.id.starts_with(|c: char| c.is_ascii_lowercase())
        && m.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !id_ok { return Err("id must be 1–40 lowercase letters, digits and dashes".into()) }
    semver(&m.version).ok_or("version is not x.y.z")?;
    compatible(&m.interface)?;
    let file_ok = m.component.ends_with(".wasm") && !m.component.starts_with('.') && !m.component.contains(['/', '\\', ':']);
    if !file_ok { return Err("component must be a file name, not a path".into()) }
    if m.slots.is_empty() { return Err("no slots".into()) }
    if let Some(s) = m.slots.iter().find(|s| !SLOTS.contains(&s.as_str())) { return Err(format!("slot {s} is unknown")) }
    let reads = m.reads.iter().map(|r| Read::parse(r).ok_or_else(|| format!("read {r} is unknown"))).collect::<Result<_, _>>()?;
    Ok(Manifest { id: m.id, version: m.version, component: m.component, reads })
}

/// The second layer: even if the allowlist let something through, this linker only knows WASI with no grants and
/// the badge export, so any other import fails to link.
pub fn linker(engine: &Engine) -> wasmtime::Result<Linker<Call>> {
    let mut l = Linker::new(engine);
    wasmtime_wasi::p2::add_to_linker_sync(&mut l)?;
    Ok(l)
}

pub fn check_imports(engine: &Engine, component: &Component) -> Result<(), String> {
    let refused: Vec<String> = component.component_type().imports(engine)
        .map(|(name, _)| name.to_string()).filter(|n| !IMPORTS.iter().any(|p| n.starts_with(p))).collect();
    if refused.is_empty() { Ok(()) } else { Err(format!("imports what a badge isn't offered: {}", refused.join(", "))) }
}

/// The limits of one call, and whether it ran into the memory limit.
pub struct Limits { inner: StoreLimits, pub hit_memory: bool }
impl ResourceLimiter for Limits {
    fn memory_growing(&mut self, current: usize, desired: usize, maximum: Option<usize>) -> wasmtime::Result<bool> {
        let ok = self.inner.memory_growing(current, desired, maximum)?;
        self.hit_memory |= !ok;
        Ok(ok)
    }
    fn table_growing(&mut self, current: usize, desired: usize, maximum: Option<usize>) -> wasmtime::Result<bool> {
        self.inner.table_growing(current, desired, maximum)
    }
    fn instances(&self) -> usize { self.inner.instances() }
    fn tables(&self) -> usize { self.inner.tables() }
    fn memories(&self) -> usize { self.inner.memories() }
}

/// Everything one call holds. Made fresh for each call and dropped after it, so nothing carries over.
pub struct Call { pub limits: Limits, wasi: WasiCtx, table: ResourceTable }
impl WasiView for Call { fn ctx(&mut self) -> WasiCtxView<'_> { WasiCtxView { ctx: &mut self.wasi, table: &mut self.table } } }

/// A scene as the made-up library holds it, with what no badge may see: its file and everyone's ratings.
#[derive(Clone, Debug)]
pub struct Scene { pub id: i64, pub title: Option<String>, pub duration: Option<f64>, pub tags: Vec<String>, pub path: String, pub ratings: BTreeMap<String, u8> }

/// The person asking: what they can see, the badge provider they chose and what they granted each plugin.
/// Passed with every call; the host keeps none of it.
#[derive(Clone, Debug, Default)]
pub struct Account { pub name: String, pub visible: BTreeSet<i64>, pub provider: Option<String>, pub grants: BTreeMap<String, BTreeSet<Read>> }

#[derive(Clone, Debug, PartialEq)]
pub enum Shown { Builtin, Plugin { label: String, tone: Tone } }

/// Why the card shows what it shows: for the log and the tests, never for the card.
#[derive(Clone, Debug, PartialEq)]
pub enum Why { NoTarget, NoProvider, NotLoaded, NotGranted, Declined, Shown, Failed(Failure) }

#[derive(Clone, Debug, PartialEq)]
pub enum Failure { Trap(String), Timeout, Memory, Label(&'static str) }

#[derive(Clone, Debug, PartialEq)]
pub struct Answer { pub shown: Shown, pub why: Why }

const INVISIBLE: &[(char, char)] = &[('\u{ad}', '\u{ad}'), ('\u{600}', '\u{605}'), ('\u{61c}', '\u{61c}'), ('\u{6dd}', '\u{6dd}'), ('\u{70f}', '\u{70f}'),
    ('\u{180e}', '\u{180e}'), ('\u{200b}', '\u{200f}'), ('\u{202a}', '\u{202e}'), ('\u{2060}', '\u{206f}'), ('\u{feff}', '\u{feff}'), ('\u{fff9}', '\u{fffb}')];

pub fn check_label(label: &str) -> Result<(), &'static str> {
    if label.is_empty() { return Err("empty") }
    if label.len() > MAX_LABEL_CHARS * 4 || label.chars().count() > MAX_LABEL_CHARS { return Err("too long") }
    if label.chars().any(|c| c.is_control() || INVISIBLE.iter().any(|(a, b)| (*a..=*b).contains(&c))) { return Err("control or invisible characters") }
    if label.trim() != label { return Err("spaces at either end") }
    Ok(())
}

/// Only the fields asked for and granted; nothing else about the scene leaves the host.
pub fn project(scene: &Scene, reads: &BTreeSet<Read>) -> SceneView {
    SceneView {
        title: if reads.contains(&Read::Title) { scene.title.clone() } else { None },
        duration: if reads.contains(&Read::Duration) { scene.duration } else { None },
        tags: reads.contains(&Read::Tags).then(|| scene.tags.clone()),
    }
}

pub struct Plugin { pub manifest: Manifest, pre: BadgePre<Call>, pub compiled_in: Duration }

pub struct Host {
    pub engine: Engine,
    plugins: BTreeMap<String, Plugin>,
    /// Manifests and components refused at load, with the reason.
    pub rejected: Vec<(String, String)>,
    ticks: u64,
    pub instances: AtomicU64,
    pub calls: AtomicU64,
    stop: Arc<AtomicBool>,
}

impl Drop for Host { fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed) } }

impl Host {
    /// Loads the given manifests (name, text) and their components from one folder. Nothing is run here.
    pub fn new(components: &Path, manifests: &[(&str, &str)], ticks: u64) -> wasmtime::Result<Host> {
        let mut config = Config::new();
        config.epoch_interruption(true);
        let engine = Engine::new(&config)?;
        let stop = Arc::new(AtomicBool::new(false));
        // One clock for all plugins: each call gets a number of ticks.
        { let (e, stop) = (engine.clone(), stop.clone()); std::thread::spawn(move || while !stop.load(Ordering::Relaxed) { std::thread::sleep(TICK); e.increment_epoch(); }); }
        let linker = linker(&engine)?;
        let mut rejected = vec![];
        let mut parsed = vec![];
        for (name, text) in manifests {
            match parse_manifest(text) { Ok(m) => parsed.push((name.to_string(), m)), Err(e) => rejected.push((name.to_string(), e)) }
        }
        // Two plugins with one id: neither, so the order of installing never decides which one runs.
        let mut count = BTreeMap::<String, usize>::new();
        for (_, m) in &parsed { *count.entry(m.id.clone()).or_default() += 1 }
        let mut plugins = BTreeMap::new();
        for (name, m) in parsed {
            if count[&m.id] > 1 { rejected.push((name, format!("id {} is used by another plugin", m.id))); continue }
            let t = Instant::now();
            let loaded = Component::from_file(&engine, components.join(&m.component)).map_err(|e| e.to_string())
                .and_then(|c| { check_imports(&engine, &c)?; Ok(c) })
                .and_then(|c| linker.instantiate_pre(&c).and_then(BadgePre::new).map_err(|e| e.to_string()));
            match loaded {
                Ok(pre) => { plugins.insert(m.id.clone(), Plugin { manifest: m, pre, compiled_in: t.elapsed() }); }
                Err(e) => rejected.push((name, e)),
            }
        }
        Ok(Host { engine, plugins, rejected, ticks, instances: AtomicU64::new(0), calls: AtomicU64::new(0), stop })
    }

    pub fn plugin(&self, id: &str) -> Option<&Plugin> { self.plugins.get(id) }

    fn store(&self) -> Store<Call> {
        let limits = Limits { inner: StoreLimitsBuilder::new().memory_size(MEMORY).instances(20).build(), hit_memory: false };
        let mut s = Store::new(&self.engine, Call { limits, wasi: WasiCtx::builder().build(), table: ResourceTable::new() });
        s.limiter(|c| &mut c.limits);
        s.set_epoch_deadline(self.ticks);
        s
    }

    /// The badge for one scene card, as `account` would see it.
    pub fn badge(&self, account: &Account, library: &BTreeMap<i64, Scene>, scene: i64) -> Answer {
        let builtin = |why| Answer { shown: Shown::Builtin, why };
        // A hidden scene and a missing one take the same path: the host never learns which it was.
        let Some(scene) = library.get(&scene).filter(|s| account.visible.contains(&s.id)) else { return builtin(Why::NoTarget) };
        let Some(id) = &account.provider else { return builtin(Why::NoProvider) };
        let Some(plugin) = self.plugins.get(id) else { return builtin(Why::NotLoaded) };
        let granted = account.grants.get(id);
        if !granted.is_some_and(|g| plugin.manifest.reads.is_subset(g)) { return builtin(Why::NotGranted) }
        let view = project(scene, &plugin.manifest.reads);
        let mut store = self.store();
        self.instances.fetch_add(1, Ordering::Relaxed);
        let result = plugin.pre.instantiate(&mut store).and_then(|p| {
            self.calls.fetch_add(1, Ordering::Relaxed);
            p.alcova_badge_guest().call_show(&mut store, &view)
        });
        match result {
            Ok(None) => builtin(Why::Declined),
            Ok(Some(b)) => match check_label(&b.label) {
                Ok(()) => Answer { shown: Shown::Plugin { label: b.label, tone: b.tone }, why: Why::Shown },
                Err(e) => builtin(Why::Failed(Failure::Label(e))),
            },
            Err(e) if e.downcast_ref::<Trap>() == Some(&Trap::Interrupt) => builtin(Why::Failed(Failure::Timeout)),
            Err(_) if store.data().limits.hit_memory => builtin(Why::Failed(Failure::Memory)),
            Err(e) => builtin(Why::Failed(Failure::Trap(e.root_cause().to_string().lines().next().unwrap_or("").to_string()))),
        }
    }
}
