//! Loads plugins as WebAssembly components into this process, and shows what they can and can't do:
//! speed, and that a plugin which fails, hangs, eats memory or reaches outside what it was allowed stops alone.
use wasmtime::Result;
use std::time::{Duration, Instant};
use wasmtime::component::{Component, HasSelf, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

wasmtime::component::bindgen!({ path: "../wit", world: "plugin" });
use alcova::plugin::types::{Answer, Scene};

/// What one call of a plugin may see and do: the scene it was asked about, its settings and allowed sites.
struct Call { scene: i64, allowed: Vec<&'static str>, settings: Vec<(&'static str, &'static str)>, logged: Vec<String>, limits: StoreLimits, wasi: WasiCtx, table: ResourceTable }
impl WasiView for Call { fn ctx(&mut self) -> WasiCtxView<'_> { WasiCtxView { ctx: &mut self.wasi, table: &mut self.table } } }
impl alcova::plugin::types::Host for Call {}
impl alcova::plugin::host::Host for Call {
    fn get_scene(&mut self, id: i64) -> Option<Scene> {
        // Only the scene it was asked about: a plugin learns nothing else by trying other ids.
        (id == self.scene).then(|| Scene { id, title: Some("Quiet Harbour 12".into()), duration: Some(1260.0), tags: vec!["Beach".into()], rating: None })
    }
    fn setting(&mut self, key: String) -> Option<String> { self.settings.iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string()) }
    fn log(&mut self, message: String) { self.logged.push(message) }
    fn fetch(&mut self, url: String) -> Result<String, String> {
        let host = url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or("");
        // Not sent anywhere in this trial: the point is who decides.
        if self.allowed.contains(&host) { Ok(format!("(would fetch {url})")) } else { Err(format!("{host} isn't one of this plugin's sites")) }
    }
}

const MEMORY: usize = 64 << 20;
const TICK: Duration = Duration::from_millis(10);
const TICKS: u64 = 100; // a call may take a second

fn store(engine: &Engine, scene: i64) -> Store<Call> {
    // No files, no network, no environment, no arguments: WASI only for what Rust's own library expects.
    let wasi = WasiCtx::builder().build();
    let call = Call { scene, allowed: vec!["allowed.example"], settings: vec![("strict", "Strict")], logged: vec![], limits: StoreLimitsBuilder::new().memory_size(MEMORY).instances(20).build(), wasi, table: ResourceTable::new() };
    let mut s = Store::new(engine, call);
    s.limiter(|c| &mut c.limits);
    s.set_epoch_deadline(TICKS);
    s
}

fn main() -> Result<()> {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "target/wasm32-wasip2/release".into());
    let mut config = Config::new();
    config.epoch_interruption(true);
    let engine = Engine::new(&config)?;
    // One clock for all plugins: each call gets a number of ticks.
    { let e = engine.clone(); std::thread::spawn(move || loop { std::thread::sleep(TICK); e.increment_epoch(); }); }
    let mut linker: Linker<Call> = Linker::new(&engine);
    wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
    Plugin::add_to_linker::<_, HasSelf<_>>(&mut linker, |c| c)?;

    let ms = |d: Duration| format!("{:.2} ms", d.as_secs_f64() * 1000.0);
    let us = |d: Duration, n: u32| format!("{:.1} µs", d.as_secs_f64() * 1e6 / n as f64);
    let load = |name: &str| -> Result<_> {
        let file = format!("{dir}/{name}.wasm");
        let t = Instant::now(); let c = Component::from_file(&engine, &file)?; let compiled = t.elapsed();
        // Compiled once and kept, as the server would: loading that is what each start costs.
        let bytes = engine.precompile_component(&std::fs::read(&file)?)?;
        let t = Instant::now(); let c2 = unsafe { Component::deserialize(&engine, &bytes)? }; let kept = t.elapsed();
        drop(c2);
        let pre = PluginPre::new(linker.instantiate_pre(&c)?)?;
        println!("{name}: {} KB, compiled in {}, loaded compiled in {}", std::fs::metadata(&file)?.len() / 1024, ms(compiled), ms(kept));
        Ok(pre)
    };
    let rate = load("quick_rate")?;
    let bad = load("misbehave")?;

    // Speed: a new instance for each call keeps calls apart; one kept instance is faster still.
    let n = 2000u32;
    let t = Instant::now();
    for _ in 0..n { let mut s = store(&engine, 12); let p = rate.instantiate(&mut s)?; p.alcova_plugin_guest().call_actions(&mut s)?; }
    println!("new instance and one call: {}", us(t.elapsed(), n));
    let mut s = store(&engine, 12);
    let p = rate.instantiate(&mut s)?;
    let t = Instant::now();
    for _ in 0..n { s.set_epoch_deadline(TICKS); p.alcova_plugin_guest().call_act(&mut s, "rate", 12, None)?; }
    println!("one call to a kept instance, with a form back: {}", us(t.elapsed(), n));

    // What it does: a form, then answers, then the change the server would make.
    let g = p.alcova_plugin_guest();
    let form = g.call_act(&mut s, "rate", 12, None)?;
    println!("form: {} with {} questions", form.message, form.form.len());
    assert_eq!(form.form.len(), 3);
    let answers = vec![("picture".to_string(), Answer::Number(4)), ("story".into(), Answer::Number(5)), ("again".into(), Answer::Toggle(true))];
    let done = g.call_act(&mut s, "rate", 12, Some(&answers))?;
    println!("answered: {} → {:?}, logged {:?}", done.message, done.edit.as_ref().map(|e| e.rating), s.data().logged);
    assert_eq!(done.edit.and_then(|e| e.rating), Some(93));
    assert_eq!(s.data().logged, ["rated scene 12: 93"]);

    // Each way of misbehaving stops that call alone; the server and the other plugin go on.
    for a in ["panic", "loop", "memory", "fetch-elsewhere", "fetch-allowed", "other-scene"] {
        let mut s = store(&engine, 12);
        let t = Instant::now();
        let r = bad.instantiate(&mut s).and_then(|p| p.alcova_plugin_guest().call_act(&mut s, a, 12, None));
        let said = match &r { Ok(o) => format!("answered {}", o.message), Err(e) => format!("stopped: {}", e.root_cause().to_string().lines().next().unwrap_or("")) };
        let mut s2 = store(&engine, 12);
        let still = rate.instantiate(&mut s2)?.alcova_plugin_guest().call_actions(&mut s2)?.len();
        println!("{a}: {said} after {}; quick-rate still answers ({still} action)", ms(t.elapsed()));
        let message = r.as_ref().map(|o| o.message.as_str());
        match a {
            "panic" | "loop" | "memory" => assert!(r.is_err(), "{a} was not stopped"),
            "fetch-elsewhere" => assert!(message.is_ok_and(|m| m.contains("isn't one of this plugin's sites")), "{said}"),
            "fetch-allowed" => assert!(message.is_ok_and(|m| m.contains("would fetch")), "{said}"),
            _ => assert_eq!(message.ok(), Some("None"), "{said}"),
        }
        assert_eq!(still, 1);
    }
    badges(&ms, &us)?;
    println!("all checks passed");
    Ok(())
}

/// The badge contract (wit-badge/badge.wit): what loading and each call cost, and the fallbacks it relies on.
/// tests/badge.rs holds the full acceptance table; this repeats the main rows beside the numbers.
fn badges(ms: &dyn Fn(Duration) -> String, us: &dyn Fn(Duration, u32) -> String) -> Result<()> {
    use host::{Account, Answer, BADGE_TICKS, Failure, Read, Scene, Shown, Tone, Why};
    use std::collections::BTreeMap;
    use std::sync::atomic::Ordering;
    let dir = std::path::Path::new("target/wasm32-wasip2/release");
    let names = ["length.toml", "misbehave.toml", "greedy.toml", "incompatible.toml", "unknown-read.toml", "selects-itself.toml", "path.toml"];
    let texts: Vec<_> = names.iter().map(|n| Ok((*n, std::fs::read_to_string(format!("fixtures/{n}"))?))).collect::<std::io::Result<_>>()?;
    let refs: Vec<_> = texts.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let t = Instant::now();
    let h = host::Host::new(dir, &refs, BADGE_TICKS)?;
    let loaded = t.elapsed();
    for id in ["scene-length", "badge-misbehave"] {
        let file = dir.join(&h.plugin(id).expect("loads").manifest.component);
        println!("{id}: {} KB, compiled and checked in {}", std::fs::metadata(file)?.len() / 1024, ms(h.plugin(id).unwrap().compiled_in));
    }
    println!("{} manifests read, 2 loaded, {} refused, in {}:", names.len(), h.rejected.len(), ms(loaded));
    for (n, why) in &h.rejected { println!("  {n}: {why}") }
    assert_eq!(h.rejected.len(), 5);

    let scene = |id, tag: &str| (id, Scene { id, title: Some(format!("Made-up scene {id}")), duration: Some(1260.0), tags: vec![tag.into()], path: format!("/fixtures/{id}.mp4"), ratings: BTreeMap::new() });
    let library = BTreeMap::from([scene(1, "fine"), scene(2, "panic"), scene(3, "loop"), scene(4, "memory"), scene(5, "oversize"), scene(9, "hidden")]);
    let ann = |provider: &str, reads: &[Read]| Account { name: "ann".into(), visible: (1..=5).collect(), provider: Some(provider.into()), grants: BTreeMap::from([(provider.into(), reads.iter().copied().collect())]) };
    let length = ann("scene-length", &[Read::Duration]);
    let shown = |label: &str, tone| Answer { shown: Shown::Plugin { label: label.into(), tone }, why: Why::Shown };

    let n = 2000u32;
    let t = Instant::now();
    for _ in 0..n { assert_eq!(h.badge(&length, &library, 1), shown("21 min", Tone::Good)) }
    println!("badge with a new instance per call, projection and label check: {}", us(t.elapsed(), n));
    let calls = h.calls.load(Ordering::Relaxed);
    let t = Instant::now();
    for _ in 0..n { assert_eq!(h.badge(&length, &library, 9).why, Why::NoTarget) }
    println!("hidden scene, refused before the plugin: {:.0} ns", t.elapsed().as_secs_f64() * 1e9 / n as f64);
    assert_eq!(h.calls.load(Ordering::Relaxed), calls, "the plugin was called for a hidden scene");

    let bad = ann("badge-misbehave", &[Read::Tags, Read::Duration]);
    for (scene, expect) in [(2, None), (3, Some(Failure::Timeout)), (4, Some(Failure::Memory)), (5, Some(Failure::Label("too long")))] {
        let t = Instant::now();
        let a = h.badge(&bad, &library, scene);
        let took = t.elapsed();
        assert_eq!(a.shown, Shown::Builtin);
        match (&a.why, expect) { (Why::Failed(Failure::Trap(_)), None) => {}, (Why::Failed(f), Some(e)) if *f == e => {}, (w, _) => panic!("scene {scene}: {w:?}") }
        assert_eq!(h.badge(&bad, &library, 1), shown("fine", Tone::Bad));
        println!("{}: built-in badge after {}; the next call works", library[&scene].tags[0], ms(took));
    }
    Ok(())
}
