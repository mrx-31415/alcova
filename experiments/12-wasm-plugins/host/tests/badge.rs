//! The acceptance table of the badge contract, one test per row. Needs the guests built first:
//! cargo build --release --target wasm32-wasip2 -p badge-length -p badge-misbehave -p badge-greedy
use host::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

fn root() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf() }
fn components() -> PathBuf {
    let dir = root().join("target/wasm32-wasip2/release");
    assert!(dir.join("badge_misbehave.wasm").exists(), "build the guests first (see the top of this file)");
    dir
}
fn fixture(name: &str) -> String { std::fs::read_to_string(root().join("fixtures").join(name)).unwrap() }

fn host_with(names: &[&str]) -> Host {
    let texts: Vec<_> = names.iter().map(|n| (*n, fixture(n))).collect();
    let refs: Vec<_> = texts.iter().map(|(n, t)| (*n, t.as_str())).collect();
    Host::new(&components(), &refs, BADGE_TICKS).unwrap()
}
fn host() -> Host {
    let h = host_with(&["length.toml", "misbehave.toml"]);
    assert!(h.rejected.is_empty(), "{:?}", h.rejected);
    h
}

fn scene(id: i64, tags: &[&str]) -> Scene {
    Scene { id, title: Some(format!("Made-up scene {id}")), duration: Some(1260.0), tags: tags.iter().map(|t| t.to_string()).collect(),
        path: format!("/fixtures/{id}.mp4"), ratings: BTreeMap::from([("ann".into(), 80)]) }
}
fn library() -> BTreeMap<i64, Scene> {
    let modes = ["fine", "panic", "loop", "memory", "oversize", "newline", "invisible", "empty", "nothing", "count", "echo"];
    let mut l: BTreeMap<i64, Scene> = modes.iter().enumerate().map(|(i, m)| (i as i64 + 1, scene(i as i64 + 1, &[m]))).collect();
    l.insert(50, scene(50, &["hidden"]));
    l
}
fn reads(r: &[Read]) -> BTreeSet<Read> { r.iter().copied().collect() }
fn account(name: &str, provider: &str, granted: &[Read]) -> Account {
    Account { name: name.into(), visible: (1..=11).collect(), provider: Some(provider.into()), grants: BTreeMap::from([(provider.into(), reads(granted))]) }
}
fn misbehaver() -> Account { account("ann", "badge-misbehave", &[Read::Tags, Read::Duration]) }
fn calls(h: &Host) -> (u64, u64) { (h.instances.load(Ordering::Relaxed), h.calls.load(Ordering::Relaxed)) }
fn shown(label: &str, tone: Tone) -> Answer { Answer { shown: Shown::Plugin { label: label.into(), tone }, why: Why::Shown } }
fn builtin(why: Why) -> Answer { Answer { shown: Shown::Builtin, why } }

#[test]
fn visible_selected_and_granted_shows_the_label_once() {
    let h = host();
    let a = h.badge(&account("ann", "scene-length", &[Read::Duration]), &library(), 1);
    assert_eq!(a, shown("21 min", Tone::Good));
    assert_eq!(calls(&h), (1, 1));
}

#[test]
fn missing_and_hidden_scenes_look_the_same_and_call_nothing() {
    let h = host();
    let ann = account("ann", "scene-length", &[Read::Duration]);
    let hidden = h.badge(&ann, &library(), 50);
    let missing = h.badge(&ann, &library(), 999);
    assert_eq!(hidden, missing);
    assert_eq!(hidden, builtin(Why::NoTarget));
    assert_eq!(calls(&h), (0, 0));
}

#[test]
fn no_provider_or_a_denied_grant_gives_the_builtin_without_instantiating() {
    let h = host();
    let mut off = account("ann", "scene-length", &[Read::Duration]);
    off.provider = None;
    assert_eq!(h.badge(&off, &library(), 1), builtin(Why::NoProvider));
    assert_eq!(h.badge(&account("ann", "scene-length", &[]), &library(), 1), builtin(Why::NotGranted));
    // Granting part of what it reads is not enough: it would run on data it says it needs and doesn't have.
    assert_eq!(h.badge(&account("ann", "badge-misbehave", &[Read::Tags]), &library(), 1), builtin(Why::NotGranted));
    // A grant for another plugin is not a grant for this one.
    let mut other = account("ann", "scene-length", &[]);
    other.grants.insert("badge-misbehave".into(), reads(&[Read::Duration, Read::Tags, Read::Title]));
    assert_eq!(h.badge(&other, &library(), 1), builtin(Why::NotGranted));
    assert_eq!(calls(&h), (0, 0));
}

#[test]
fn bad_manifests_are_refused_before_compiling() {
    let h = host_with(&["length.toml", "duplicate.toml", "incompatible.toml", "unknown-read.toml", "selects-itself.toml", "path.toml"]);
    let why: BTreeMap<_, _> = h.rejected.iter().cloned().collect();
    assert!(why["duplicate.toml"].contains("used by another plugin"));
    // Both of a pair go: which one runs must not depend on the order of installing.
    assert!(why["length.toml"].contains("used by another plugin"));
    assert!(why["incompatible.toml"].contains("not compatible"));
    assert!(why["unknown-read.toml"].contains("scene.rating is unknown"));
    assert!(why["selects-itself.toml"].contains("unknown field"), "{}", why["selects-itself.toml"]);
    assert!(why["path.toml"].contains("file name"));
    for id in ["scene-length", "badge-future", "badge-rating", "badge-pushy", "badge-path"] {
        assert!(h.plugin(id).is_none());
        let mut a = account("ann", id, &[Read::Duration]);
        a.grants.insert(id.into(), reads(&[Read::Duration, Read::Tags, Read::Title]));
        assert_eq!(h.badge(&a, &library(), 1), builtin(Why::NotLoaded));
    }
    assert_eq!(calls(&h), (0, 0));
}

#[test]
fn manifest_rules() {
    let ok = fixture("length.toml");
    assert!(parse_manifest(&ok).is_ok());
    let with = |from: &str, to: &str| parse_manifest(&ok.replace(from, to));
    assert!(with("manifest = 1", "manifest = 2").unwrap_err().contains("format"));
    assert!(with("\"scene-length\"", "\"Scene_Length\"").is_err());
    assert!(with("version = \"0.1.0\"", "version = \"1.0\"").is_err());
    assert!(with("alcova:badge@0.1.0", "alcova:plugin@0.1.0").is_err());
    assert!(with("alcova:badge@0.1.0", "alcova:badge@0.1.1").is_err(), "newer than the host");
    assert!(with("alcova:badge@0.1.0", "alcova:badge@0.0.9").is_err(), "a 0.x minor breaks");
    assert!(with("alcova:badge@0.1.0", "alcova:badge").is_err());
    assert!(with("\"scene-badge\"", "\"scene-cover\"").is_err());
    assert!(with("slots = [\"scene-badge\"]", "slots = []").is_err());
    assert!(with("badge_length.wasm", "C:badge.wasm").is_err());
    assert!(with("badge_length.wasm", ".hidden.wasm").is_err());
}

#[test]
fn a_component_that_imports_more_than_a_badge_is_refused_before_running() {
    let h = host_with(&["length.toml", "greedy.toml"]);
    let why: BTreeMap<_, _> = h.rejected.iter().cloned().collect();
    let reason = &why["greedy.toml"];
    assert!(reason.contains("alcova:plugin/host"), "{reason}");
    assert!(reason.contains("wasi:sockets/"), "{reason}");
    let a = account("ann", "badge-greedy", &[Read::Title]);
    assert_eq!(h.badge(&a, &library(), 1), builtin(Why::NotLoaded));
    assert_eq!(calls(&h), (0, 0));
    // Without the allowlist the linker still has nothing to give it: no other scene, fetch or log.
    let c = wasmtime::component::Component::from_file(&h.engine, components().join("badge_greedy.wasm")).unwrap();
    let err = linker(&h.engine).unwrap().instantiate_pre(&c).err().expect("links");
    assert!(err.to_string().contains("alcova:plugin/host"), "{err}");
    // And the well-behaved badge needs nothing but the basics.
    let ok = wasmtime::component::Component::from_file(&h.engine, components().join("badge_length.wasm")).unwrap();
    assert_eq!(check_imports(&h.engine, &ok), Ok(()));
}

#[test]
fn the_plugin_sees_only_what_it_asked_for_and_was_granted() {
    let h = host();
    // The scene has a title, a path and a rating; the plugin asked for tags and duration and sees only those.
    assert_eq!(h.badge(&misbehaver(), &library(), 11), shown("dg", Tone::Bad));
    let s = scene(1, &["a"]);
    let v = project(&s, &reads(&[Read::Title]));
    assert_eq!((v.title.as_deref(), v.duration, v.tags), (Some("Made-up scene 1"), None, None));
}

fn assert_contained(h: &Host, scene: i64, failure: Failure) {
    assert_eq!(h.badge(&misbehaver(), &library(), scene), builtin(Why::Failed(failure)));
    // A fresh store: the same plugin answers properly right after.
    assert_eq!(h.badge(&misbehaver(), &library(), 1), shown("fine", Tone::Bad));
    assert_eq!(h.badge(&account("ann", "scene-length", &[Read::Duration]), &library(), 1), shown("21 min", Tone::Good));
}

#[test]
fn a_trap_is_contained() {
    let h = host();
    let a = h.badge(&misbehaver(), &library(), 2);
    assert!(matches!(a.why, Why::Failed(Failure::Trap(_))), "{a:?}");
    assert_eq!(a.shown, Shown::Builtin);
    assert_eq!(h.badge(&misbehaver(), &library(), 1), shown("fine", Tone::Bad));
}

#[test]
fn an_endless_loop_is_stopped_in_time() {
    let h = host();
    let t = std::time::Instant::now();
    assert_contained(&h, 3, Failure::Timeout);
    assert!(t.elapsed() < std::time::Duration::from_millis(500), "{:?}", t.elapsed());
}

#[test]
fn memory_hunger_is_stopped_at_the_limit() { assert_contained(&host(), 4, Failure::Memory) }

#[test]
fn bad_labels_give_the_builtin_badge() {
    let h = host();
    assert_contained(&h, 5, Failure::Label("too long"));
    assert_contained(&h, 6, Failure::Label("control or invisible characters"));
    assert_contained(&h, 7, Failure::Label("control or invisible characters"));
    assert_contained(&h, 8, Failure::Label("empty"));
    assert_eq!(h.badge(&misbehaver(), &library(), 9), builtin(Why::Declined));
}

#[test]
fn label_rules() {
    assert_eq!(check_label("21 min"), Ok(()));
    assert_eq!(check_label(&"é".repeat(MAX_LABEL_CHARS)), Ok(()));
    assert_eq!(check_label(&"é".repeat(MAX_LABEL_CHARS + 1)), Err("too long"));
    assert_eq!(check_label(" padded"), Err("spaces at either end"));
    assert_eq!(check_label("zero\u{200b}width"), Err("control or invisible characters"));
    assert_eq!(check_label("<b>bold</b>"), Ok(()), "markup is just text: clients never interpret it");
}

#[test]
fn two_accounts_share_nothing_between_calls() {
    let h = host();
    let ann = misbehaver();
    let mut bob = account("bob", "badge-misbehave", &[]);
    bob.visible = BTreeSet::from([10]);
    // Each call starts from a new instance: its own counter never passes one.
    assert_eq!(h.badge(&ann, &library(), 10), shown("call 1", Tone::Bad));
    assert_eq!(h.badge(&ann, &library(), 10), shown("call 1", Tone::Bad));
    // Ann's grant does not carry over to Bob, and Ann's scenes are not Bob's.
    assert_eq!(h.badge(&bob, &library(), 10), builtin(Why::NotGranted));
    assert_eq!(h.badge(&bob, &library(), 11), builtin(Why::NoTarget));
    bob.grants.insert("badge-misbehave".into(), reads(&[Read::Tags, Read::Duration]));
    assert_eq!(h.badge(&bob, &library(), 10), shown("call 1", Tone::Bad));
    assert_eq!(h.badge(&ann, &library(), 10), shown("call 1", Tone::Bad));
    assert_eq!(calls(&h), (4, 4));
}
