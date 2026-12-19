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
    let answers = vec![("picture".to_string(), Answer::Number(4)), ("story".into(), Answer::Number(5)), ("again".into(), Answer::Toggle(true))];
    let done = g.call_act(&mut s, "rate", 12, Some(&answers))?;
    println!("answered: {} → {:?}, logged {:?}", done.message, done.edit.map(|e| e.rating), s.data().logged);

    // Each way of misbehaving stops that call alone; the server and the other plugin go on.
    for a in ["panic", "loop", "memory", "fetch-elsewhere", "fetch-allowed", "other-scene"] {
        let mut s = store(&engine, 12);
        let t = Instant::now();
        let r = bad.instantiate(&mut s).and_then(|p| p.alcova_plugin_guest().call_act(&mut s, a, 12, None));
        let said = match r { Ok(o) => format!("answered {}", o.message), Err(e) => format!("stopped: {}", e.root_cause().to_string().lines().next().unwrap_or("")) };
        let mut s2 = store(&engine, 12);
        let still = rate.instantiate(&mut s2)?.alcova_plugin_guest().call_actions(&mut s2)?.len();
        println!("{a}: {said} after {}; quick-rate still answers ({still} action)", ms(t.elapsed()));
    }
    Ok(())
}
