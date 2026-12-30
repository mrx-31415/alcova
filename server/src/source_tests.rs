//! Sources, packages and what goes wrong with them: made-up lists on this computer, and nothing from the internet.
use crate::App;
use crate::plugin_tests::{install as by_hand, run};
use crate::sources::tidy;
use crate::tests::{Client, library};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;

fn manifest(version: &str, extra: &str) -> String {
    format!("manifest = 1\nid = \"fake\"\nname = \"Fake portraits\"\nversion = \"{version}\"\nprotocol = 1\ncommand = \"fake\"\nadds = [\"portrait-clip\"]\nreads = [\"performer.photo\"]\n{extra}\n[settings]\nmode = \"good\"\n")
}
fn zipped(files: &[(&str, &str)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (n, text) in files { z.start_file(*n, zip::write::SimpleFileOptions::default().unix_permissions(if n.ends_with("fake") { 0o4777 } else { 0o600 })).unwrap(); z.write_all(text.as_bytes()).unwrap(); }
    z.finish().unwrap().into_inner()
}
fn sha(b: &[u8]) -> String { Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect() }
fn entry(version: &str, sha: &str, extra: &str) -> String {
    format!("\n[[plugin]]\nid = \"fake\"\nname = \"Fake portraits\"\nabout = \"Moves\"\nversion = \"{version}\"\nneeds = 1\nfile = \"fake-{version}.zip\"\nsha256 = \"{sha}\"\nadds = [\"portrait-clip\"]\nreads = [\"performer.photo\"]\n{extra}\n")
}
/// A source in a folder, with one package.
struct Shop(tempfile::TempDir);
impl Shop {
    fn new(a: &App) -> Self { let s = Self(tempfile::tempdir().unwrap()); std::fs::write(a.data.join("plugins.toml"), format!("sources = [{:?}]", s.at())).unwrap(); s }
    fn at(&self) -> String { self.0.path().join("list.toml").display().to_string() }
    fn list(&self, entries: &str) { std::fs::write(self.at(), format!("source = 1\nname = \"Made up\"\n{entries}")).unwrap(); }
    fn sell(&self, version: &str, asks: &str, more: &str) {
        let z = zipped(&[("fake-x/plugin.toml", &manifest(version, asks)), ("fake-x/fake", version), (&format!("fake-x/lib/only-{version}.txt"), "x")]);
        std::fs::write(self.0.path().join(format!("fake-{version}.zip")), &z).unwrap();
        self.list(&entry(version, &sha(&z), &format!("{asks}\n{more}")));
    }
}
async fn look(c: &Client<'_>) -> Value { let r = c.ask("POST", "/plugin-sources/look", None).await; assert_eq!(r.status, 200); r.json() }
async fn get(c: &Client<'_>, s: &Shop, version: &str, allow: bool) -> (u16, Value) {
    let r = c.ask("POST", "/plugins/fake/install", Some(json!({"source": s.at(), "version": version, "allow": allow}))).await; (r.status.as_u16(), r.json())
}
fn said(v: &Value) -> &str { v["error"]["message"].as_str().unwrap_or_default() }
fn live(a: &App, f: &str) -> Option<String> { std::fs::read_to_string(a.data.join("plugins/fake").join(f)).ok() }

#[tokio::test]
async fn a_plugin_is_installed_updated_taken_back_and_removed() {
    let t = tempfile::tempdir().unwrap();
    let a: Arc<App> = library(t.path(), 5);
    let (c, member) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    // No file: nothing, and where to write it. One with a mistake says so.
    let l = c.ask("GET", "/plugin-sources", None).await.json();
    assert!(l["file"].as_str().unwrap().ends_with("plugins.toml") && l["sources"].as_array().unwrap().is_empty() && l["problem"].is_null(), "{l}");
    std::fs::write(a.data.join("plugins.toml"), "sourcez = []").unwrap();
    assert!(look(&c).await["problem"].as_str().unwrap().contains("sourcez"));
    let s = Shop::new(&a);
    s.sell("1.0.0", "", "changes = \"First\"\npage = \"https://example.org/fake\"");
    for (m, p, b) in [("GET", "/plugin-sources", None), ("POST", "/plugin-sources/look", None), ("POST", "/plugins/fake/install", Some(json!({"source": s.at(), "version": "1.0.0"}))), ("POST", "/plugins/fake/back", None)] {
        assert_eq!(member.ask(m, p, b).await.status, 403, "{m} {p}");
    }
    assert!(c.ask("GET", "/plugin-sources", None).await.json()["sources"][0]["read_at"].is_null(), "looking at the page asks nobody");
    let l = look(&c).await; let p = &l["sources"][0]["plugins"][0];
    assert_eq!((p["offer"].as_str(), p["changes"].as_str(), p["page"].as_str(), l["sources"][0]["name"].as_str()), (Some("install"), Some("First"), Some("https://example.org/fake"), Some("Made up")), "{l}");
    // Installed, it is off; what runs may run, and nothing more than that.
    let (n, p) = get(&c, &s, "1.0.0", false).await;
    assert_eq!((n, p["state"].as_str(), p["version"].as_str(), p["source"].as_str(), p["before"].is_null()), (200, Some("off"), Some("1.0.0"), Some(s.at().as_str()), true), "{p}");
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let mode = |f: &str| a.data.join("plugins/fake").join(f).metadata().unwrap().permissions().mode() & 0o7777; assert_eq!((mode("fake"), mode("plugin.toml")), (0o755, 0o644)); }
    assert_eq!(look(&c).await["sources"][0]["plugins"][0]["offer"], "same");
    assert_eq!(c.ask("POST", "/plugins/fake/back", None).await.status, 404);
    // On, with a setting and something of its own. An update keeps all that, and takes the old program away.
    assert_eq!(c.ask("PUT", "/plugins/fake", Some(json!({"on": true, "settings": {"mode": "other"}}))).await.status, 200);
    let kept = a.data.join("plugins/fake/store"); std::fs::create_dir_all(&kept).unwrap(); std::fs::write(kept.join("mine"), "kept").unwrap();
    s.sell("1.10.0", "", "");
    assert_eq!(look(&c).await["sources"][0]["plugins"][0]["offer"], "update");
    let (n, p) = get(&c, &s, "1.10.0", false).await;
    assert_eq!((n, p["state"].as_str(), p["before"].as_str(), p["settings"]["mode"].as_str()), (200, Some("on"), Some("1.0.0"), Some("other")), "{p}");
    assert_eq!((live(&a, "fake").as_deref(), live(&a, "lib/only-1.0.0.txt"), live(&a, "store/mine").as_deref()), (Some("1.10.0"), None, Some("kept")));
    // One that asks for more needs a yes first. Until then the one that runs stays on.
    s.sell("1.11.0", "gpu = true", ""); look(&c).await;
    let (n, p) = get(&c, &s, "1.11.0", false).await;
    assert_eq!((n, p["error"]["field"].as_str()), (400, Some("allow")), "{p}");
    assert_eq!((live(&a, "fake").as_deref(), c.ask("GET", "/plugins", None).await.json()[0]["state"].as_str()), (Some("1.10.0"), Some("on")));
    let (n, p) = get(&c, &s, "1.11.0", true).await;
    assert_eq!((n, p["state"].as_str(), p["granted"]["gpu"].as_bool()), (200, Some("on"), Some(true)), "{p}");
    // Back to the one before, which stays on, and once only.
    let r = c.ask("POST", "/plugins/fake/back", None).await; let p = r.json();
    assert_eq!((r.status.as_u16(), p["version"].as_str(), p["state"].as_str(), p["before"].is_null(), p["source"].as_str()), (200, Some("1.10.0"), Some("on"), true, Some(s.at().as_str())), "{p}");
    assert_eq!((live(&a, "fake").as_deref(), live(&a, "store/mine").as_deref()), (Some("1.10.0"), Some("kept")));
    assert_eq!(c.ask("POST", "/plugins/fake/back", None).await.status, 404);
    // Removed, nothing of it is left.
    assert_eq!(c.ask("PUT", "/plugins/fake", Some(json!({"on": false}))).await.status, 200);
    assert_eq!(c.ask("DELETE", "/plugins/fake", None).await.status, 204);
    assert!(!a.data.join("plugins/fake").exists() && !a.data.join("plugin-packages/fake").exists());
    run(&a);
}

#[tokio::test]
async fn a_package_that_is_not_what_was_listed_changes_nothing() {
    let t = tempfile::tempdir().unwrap();
    let a: Arc<App> = library(t.path(), 5);
    let c = Client::signed_in(&a, "One").await;
    let s = Shop::new(&a);
    s.sell("1.0.0", "", ""); look(&c).await;
    assert_eq!(get(&c, &s, "1.0.0", false).await.0, 200);
    let m = manifest("2.0.0", "");
    let good = [("plugin.toml", m.as_str()), ("fake", "x")];
    let with = |more: &[(&'static str, &'static str)]| zipped(&good.iter().copied().chain(more.iter().copied()).collect::<Vec<_>>());
    let cases: Vec<(Vec<u8>, &str)> = vec![
        (b"not a zip".to_vec(), "isn't a zip"), (zipped(&[("fake", "x")]), "no plugin.toml"), (zipped(&[("plugin.toml", "manifest = 1"), ("fake", "x")]), "Its manifest has a problem"),
        (zipped(&[("plugin.toml", &manifest("2.0.1", "")), ("fake", "x")]), "isn't what the source says"), (zipped(&[("plugin.toml", &manifest("2.0.0", "gpu = true")), ("fake", "x")]), "isn't what the source says"),
        (zipped(&[("plugin.toml", &m)]), "lacks its program"), (with(&[("../out", "x")]), "isn't plain"), (with(&[("a/../../out", "x")]), "isn't plain"), (with(&[("/out", "x")]), "isn't plain"), (with(&[("c:x", "x")]), "isn't plain"), (with(&[("store/mine", "x")]), "belongs to the server"),
    ];
    for (z, why) in cases {
        std::fs::write(s.0.path().join("fake-2.0.0.zip"), &z).unwrap(); s.list(&entry("2.0.0", &sha(&z), "")); look(&c).await;
        let (n, p) = get(&c, &s, "2.0.0", false).await;
        assert!(n == 400 && said(&p).contains(why), "{why}: {n} {p}");
        assert_eq!(live(&a, "fake").as_deref(), Some("1.0.0"), "{why}");
        assert!(!a.data.join("plugin-packages/fake/new").exists() && !a.data.join("plugin-packages/fake/package.zip").exists() && !a.data.join("plugins/out").exists());
    }
    // A link in the package.
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![])); for (n, x) in good { z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(x.as_bytes()).unwrap(); }
    z.add_symlink("out", "/etc", zip::write::SimpleFileOptions::default()).unwrap(); let z = z.finish().unwrap().into_inner();
    std::fs::write(s.0.path().join("fake-2.0.0.zip"), &z).unwrap(); s.list(&entry("2.0.0", &sha(&z), "")); look(&c).await;
    assert!(said(&get(&c, &s, "2.0.0", false).await.1).contains("isn't plain"));
    // Changed after it was listed, or gone.
    s.sell("2.0.0", "", ""); look(&c).await;
    std::fs::write(s.0.path().join("fake-2.0.0.zip"), with(&[])).unwrap();
    assert!(said(&get(&c, &s, "2.0.0", false).await.1).contains("checksum differs"));
    std::fs::remove_file(s.0.path().join("fake-2.0.0.zip")).unwrap();
    assert!(said(&get(&c, &s, "2.0.0", false).await.1).contains("can't be read"));
    // Another version than the one that was shown, from a source nobody named, or something that isn't there.
    assert!(said(&get(&c, &s, "1.9.0", false).await.1).contains("has 2.0.0 now"));
    assert_eq!(c.ask("POST", "/plugins/fake/install", Some(json!({"source": "https://example.org/x", "version": "2.0.0"}))).await.status, 404);
    assert_eq!(c.ask("POST", "/plugins/..%2Fx/back", None).await.status, 404);
}

#[tokio::test]
async fn what_a_source_says_is_checked_and_old_lists_stay() {
    let t = tempfile::tempdir().unwrap();
    let a: Arc<App> = library(t.path(), 5);
    let c = Client::signed_in(&a, "One").await;
    let s = Shop::new(&a);
    let z = "0".repeat(64);
    let other = |id: &str, more: &str| entry("1.0.0", &z, more).replace("id = \"fake\"", &format!("id = \"{id}\""));
    s.list(&[entry("1.0.0", &z, "withdrawn = [\"1.0.0\"]\nwhy = \"It breaks\""), other("wasm", "kind = \"component\""), other("later", "").replace("needs = 1", "needs = 9"), other("elsewhere", "systems = [\"plan9-mips\"]"),
        other("reader", "").replace("performer.photo", "the.moon"), other("../up", ""), other("short", "").replace(&z, "00"), "\n[[plugin]]\nid = \"half\"\n".into(), other("fine", "systems = [\"plan9-mips\", \"SYSTEM\"]").replace("SYSTEM", &format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH))].concat());
    let l = look(&c).await;
    let l: Vec<(&str, &str, &str)> = l["sources"][0]["plugins"].as_array().unwrap().iter().map(|p| (p["id"].as_str().unwrap(), p["offer"].as_str().unwrap(), p["cant"].as_str().unwrap_or_default())).collect();
    assert_eq!(l.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), [("fake", "no"), ("wasm", "no"), ("later", "no"), ("elsewhere", "no"), ("reader", "no"), ("fine", "install")], "one that is written wrongly is left out");
    for (i, why) in ["withdrawn: It breaks", "of a kind", "needs a newer Alcova", "isn't made for this system", "the.moon"].iter().enumerate() { assert!(l[i].2.contains(why), "{:?}", l[i]); }
    assert!(said(&get(&c, &s, "1.0.0", true).await.1).contains("withdrawn"));
    // A list that can't be read any more, or not at all: the one before stays, and says so.
    for (bad, why) in [("source = 2\nname = \"x\"", "newer Alcova"), ("what", "makes no sense")] {
        std::fs::write(s.at(), bad).unwrap(); let l = look(&c).await;
        assert!(l["sources"][0]["problem"].as_str().unwrap().contains(why) && l["sources"][0]["plugins"].as_array().unwrap().len() == 6, "{l}");
    }
    // A plugin that is installed and withdrawn keeps running, and says why. The way back is closed when that was withdrawn too.
    s.sell("1.0.0", "", ""); assert!(look(&c).await["sources"][0]["problem"].is_null()); get(&c, &s, "1.0.0", false).await;
    s.sell("1.1.0", "", ""); look(&c).await; get(&c, &s, "1.1.0", false).await;
    s.sell("1.0.9", "", "withdrawn = [\"1.1.0\", \"1.0.0\"]\nwhy = \"It breaks\""); let l = look(&c).await; let p = &l["sources"][0]["plugins"][0];
    assert_eq!((p["withdrawn"].as_str(), p["offer"].as_str()), (Some("It breaks"), Some("update")), "an older one is offered instead: {p}");
    assert_eq!(live(&a, "fake").as_deref(), Some("1.1.0"));
    assert!(said(&c.ask("POST", "/plugins/fake/back", None).await.json()).contains("was withdrawn"));
    // Another source with the same plugin doesn't take it over. One put there by hand is from no source, so any may.
    let second = Shop(tempfile::tempdir().unwrap()); second.sell("3.0.0", "", "");
    std::fs::write(a.data.join("plugins.toml"), format!("sources = [{:?}, {:?}, {0:?}]", s.at(), second.at())).unwrap(); let l = look(&c).await;
    assert_eq!(l["sources"].as_array().unwrap().len(), 2);
    assert_eq!((l["sources"][1]["plugins"][0]["offer"].as_str(), l["sources"][1]["plugins"][0]["withdrawn"].is_null()), (Some("no"), true), "{l}");
    assert!(said(&get(&c, &second, "3.0.0", false).await.1).contains("another source"));
    by_hand(&a, "fake", &manifest("2.5.0", ""));
    let l = look(&c).await; assert_eq!((l["sources"][0]["plugins"][0]["offer"].as_str(), l["sources"][1]["plugins"][0]["offer"].as_str()), (Some("same"), Some("update")), "{l}");
    assert!(c.ask("GET", "/plugins", None).await.json()[0]["source"].is_null());
    assert_eq!(get(&c, &second, "3.0.0", false).await.0, 200);
}

#[tokio::test]
async fn of_a_package_for_each_system_the_one_for_this_system_is_installed() {
    let t = tempfile::tempdir().unwrap();
    let a: Arc<App> = library(t.path(), 5);
    let c = Client::signed_in(&a, "One").await;
    let s = Shop::new(&a);
    let z = zipped(&[("plugin.toml", &manifest("1.0.0", "")), ("fake", "for this system")]);
    std::fs::write(s.0.path().join("here.zip"), &z).unwrap();
    let here = format!("systems = [\"{}-{}\"]", std::env::consts::OS, std::env::consts::ARCH);
    let away = entry("1.0.0", &"0".repeat(64), "systems = [\"plan9-mips\"]");
    let ours = entry("1.0.0", &sha(&z), &here).replace("fake-1.0.0.zip", "here.zip");
    for list in [[&away, &ours, &away].map(String::as_str).concat(), [&ours, &away].map(|x| x.as_str()).concat()] {
        s.list(&list);
        let l = look(&c).await;
        assert_eq!((l["sources"][0]["plugins"].as_array().unwrap().len(), l["sources"][0]["plugins"][0]["offer"].as_str()), (1, Some("install")), "{l}");
    }
    let (status, said) = get(&c, &s, "1.0.0", true).await;
    assert_eq!((status, live(&a, "fake").as_deref()), (200, Some("for this system")), "{said}");
    // None for this system: it is still listed, once, and says why it can't be installed.
    s.list(&[&away, &away].map(|x| x.as_str()).concat());
    let l = look(&c).await;
    assert!(l["sources"][0]["plugins"].as_array().unwrap().len() == 1 && l["sources"][0]["plugins"][0]["cant"].as_str().unwrap().contains("made for this system"), "{l}");
}

#[tokio::test]
async fn a_source_on_the_web_is_read_over_https_only_and_cannot_name_files_here() {
    let t = tempfile::tempdir().unwrap();
    let a: Arc<App> = library(t.path(), 5);
    let c = Client::signed_in(&a, "One").await;
    let z = zipped(&[("plugin.toml", &manifest("1.0.0", "")), ("fake", "web")]);
    let body = format!("source = 1\nname = \"Web\"\n{}{}", entry("1.0.0", &sha(&z), ""), entry("1.0.0", &sha(&z), "").replace("id = \"fake\"", "id = \"thief\"").replace("file = \"fake-1.0.0.zip\"", "file = \"file:///etc/passwd\""));
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let at = format!("http://{}/shop/list.toml", l.local_addr().unwrap());
    std::thread::spawn(move || for _ in 0..2 {
        let (mut s, _) = l.accept().unwrap(); let mut b = [0; 2000]; let n = s.read(&mut b).unwrap(); let ask = String::from_utf8_lossy(&b[..n]).to_string();
        let what: &[u8] = if ask.starts_with("GET /shop/list.toml") { body.as_bytes() } else if ask.starts_with("GET /shop/fake-1.0.0.zip") { &z } else { b"" };
        let _ = write!(s, "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", what.len()); let _ = s.write_all(what);
    });
    std::fs::write(a.data.join("plugins.toml"), format!("sources = [{at:?}, \"http://plugins.example.org/list.toml\", \"https://127.0.0.1:1/list.toml\"]")).unwrap();
    let l = look(&c).await;
    assert_eq!(l["sources"][0]["plugins"].as_array().unwrap().len(), 1, "{l}");
    assert!(l["sources"][1]["problem"].as_str().unwrap().contains("https"), "{l}");
    assert!(l["sources"][2]["problem"].as_str().unwrap().contains("can't be reached"), "{l}");
    let r = c.ask("POST", "/plugins/fake/install", Some(json!({"source": at, "version": "1.0.0"}))).await;
    assert_eq!((r.status.as_u16(), live(&a, "fake").as_deref()), (200, Some("web")), "{}", String::from_utf8_lossy(&r.body));
}

#[tokio::test]
async fn an_update_that_was_broken_off_is_undone_at_the_next_start() {
    let t = tempfile::tempdir().unwrap();
    let a: Arc<App> = library(t.path(), 5);
    let put = |p: &Path, text: &str| { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, text).unwrap(); };
    let (live_at, room) = (a.data.join("plugins/fake"), a.data.join("plugin-packages/fake"));
    let all = |v: &str| { assert_eq!((live(&a, "fake").as_deref(), live(&a, "store/mine").as_deref()), (Some(v), Some("kept"))); assert!(live(&a, "plugin.toml").is_some() && !live_at.join("new-only").exists() && !room.join("out").exists() && !room.join("old").exists() && !room.join("new").exists()); };
    put(&live_at.join("store/mine"), "kept");
    // Half of the old one is out.
    put(&live_at.join("plugin.toml"), &manifest("1.0.0", "")); put(&room.join("out/fake"), "old"); put(&room.join("new/fake"), "new");
    tidy(&a); all("old");
    // All of the old one is out, and half of the new one in.
    std::fs::rename(live_at.join("plugin.toml"), a.data.join("m")).unwrap(); put(&room.join("old/plugin.toml"), &manifest("1.0.0", "")); std::fs::remove_file(live_at.join("fake")).unwrap(); put(&room.join("old/fake"), "old");
    put(&live_at.join("fake"), "new"); put(&live_at.join("new-only/x"), "new"); put(&room.join("package.zip"), "half");
    tidy(&a); all("old"); assert!(!room.join("package.zip").exists());
    // Nothing to undo is fine too.
    tidy(&a); all("old");
}

/// The fake plugin of the other tests takes its time in this mode, so the update comes in the middle of a job.
#[tokio::test]
async fn a_job_that_an_update_interrupts_starts_again_with_the_new_version() {
    let t = tempfile::tempdir().unwrap();
    let a: Arc<App> = library(t.path(), 5);
    a.db.write(|c| Ok(c.execute_batch("UPDATE pictures SET width=600,height=400; UPDATE performers SET picture=(SELECT hash FROM pictures LIMIT 1) WHERE id=1; UPDATE performers SET picture=NULL WHERE id<>1;")?)).unwrap();
    let c = Client::signed_in(&a, "One").await;
    let s = Shop::new(&a);
    s.sell("1.0.0", "", ""); look(&c).await; get(&c, &s, "1.0.0", false).await;
    assert_eq!(c.ask("PUT", "/plugins/fake", Some(json!({"on": true, "settings": {"mode": "slow"}}))).await.status, 200);
    let b = a.clone(); let working = std::thread::spawn(move || run(&b));
    let busy = || a.work.now.lock().unwrap().values().any(|n| n.done.is_some());
    for _ in 0..200 { if busy() { break } tokio::time::sleep(std::time::Duration::from_millis(20)).await; }
    assert!(busy(), "the job runs");
    s.sell("1.1.0", "", ""); look(&c).await;
    let at = std::time::Instant::now();
    let (n, p) = get(&c, &s, "1.1.0", false).await;
    assert_eq!((n, p["version"].as_str(), p["state"].as_str()), (200, Some("1.1.0"), Some("on")), "{p}");
    assert!(at.elapsed().as_secs() < 10, "it doesn't wait for the job to be done");
    assert_eq!(c.ask("PUT", "/plugins/fake", Some(json!({"settings": {"mode": "good"}}))).await.status, 200);
    let failed: i64 = a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM jobs WHERE state='failed'", [], |r| r.get(0))?)).unwrap();
    assert_eq!(failed, 0, "the job isn't lost");
    assert_eq!(c.ask("PUT", "/plugins/fake", Some(json!({"on": false}))).await.status, 200);
    working.join().unwrap();
}
