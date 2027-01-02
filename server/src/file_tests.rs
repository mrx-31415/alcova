//! Real files in a folder of their own: finding them, reading them, and what happens when they move or disappear.
use crate::scan::{self, Found, Mode};
use crate::tests::{Client, ffmpeg};
use crate::{App, serve::Config, work};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

struct T { _t: tempfile::TempDir, a: Arc<App>, lib: PathBuf }
/// An empty Alcova that one person uses without signing in, with one library.
fn setup() -> T {
    let t = tempfile::tempdir().unwrap();
    let a = App::open(&t.path().join("data/new"), Config::default(), false).unwrap();
    *a.setup.lock().unwrap() = None;
    a.sign_in.store(false, std::sync::atomic::Ordering::Relaxed);
    let lib = t.path().join("lib");
    fs::create_dir_all(&lib).unwrap();
    a.db.write(|c| Ok(c.execute_batch("UPDATE sqlite_sequence SET seq=10 WHERE name='profiles'; INSERT INTO people(id,name,role,created_at) VALUES(1,'One','admin',0); INSERT INTO libraries(id,name) VALUES(1,'All')")?)).unwrap();
    let x = T { _t: t, a, lib };
    x.root(1, &x.lib);
    x
}
impl T {
    fn root(&self, library: i64, p: &Path) { self.a.db.write(|c| Ok(c.execute("INSERT INTO roots(library_id,path) VALUES(?1,?2)", (library, p.to_str().unwrap()))?)).unwrap(); }
    fn put_aged(&self, p: &str, seed: u8, age: u64) {
        let p = self.lib.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, vec![seed; 70_000 + seed as usize / 100 * 8]).unwrap();
        fs::File::options().write(true).open(&p).unwrap().set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
    }
    fn put(&self, p: &str, seed: u8) { self.put_aged(p, seed, 1000) }
    /// As if the changes to the folders were made a while ago.
    fn age(&self, secs: u64) {
        fn go(p: &Path, t: SystemTime) { for e in fs::read_dir(p).unwrap().flatten() { if e.file_type().unwrap().is_dir() { go(&e.path(), t) } } let _ = fs::File::open(p).unwrap().set_modified(t); }
        go(&self.lib, SystemTime::now() - Duration::from_secs(secs));
    }
    fn options(&self, mode: Mode) -> scan::Options { scan::Options { mode, path: None, skip: scan::skips("*~Orig.*, unwanted*"), patterns: Default::default(), force: false, settle_s: 30 } }
    fn scan(&self, mode: Mode) -> Found { self.with(self.options(mode)).unwrap() }
    fn with(&self, o: scan::Options) -> anyhow::Result<Found> { let (f, s) = scan::run(&self.a.db, &o, &|_, _| {})?; self.a.library_changed(&s)?; Ok(f) }
    fn n(&self, sql: &str) -> i64 { self.a.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap() }
    /// What reading would do, for files that aren't really videos.
    fn pretend(&self) { self.a.db.write(|c| Ok(c.execute_batch("INSERT INTO scenes(created_at,updated_at,file_id) SELECT 0,0,id FROM files WHERE id NOT IN (SELECT file_id FROM scene_files) ORDER BY id; INSERT INTO scene_files SELECT file_id,id FROM scenes WHERE file_id NOT IN (SELECT file_id FROM scene_files); DELETE FROM jobs")?)).unwrap(); self.a.index.load(&self.a.db).unwrap(); }
    fn hashes(&self) { for (id, p) in self.a.db.read(|c| Ok(c.prepare("SELECT f.id,iif(d.path='','',d.path||'/')||f.name FROM files f JOIN folders d ON d.id=f.folder_id")?.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?)).unwrap() { if let Ok(h) = crate::media::oshash(&self.lib.join(p)) { self.a.db.write(|c| Ok(c.execute("INSERT OR REPLACE INTO fingerprints VALUES(?1,'oshash',?2)", (id, h))?)).unwrap(); } } }
}
fn counts(f: &Found) -> [usize; 5] { [f.added, f.changed, f.moved, f.missing, f.returned] }

#[test]
fn looks_at_everything_are_drawn_and_quick_ones_are_not() {
    let t = setup();
    t.put("a.mp4", 1);
    let trees = crate::tree::Trees::default();
    let look = |mode| { scan::run_shown(&t.a.db, &t.options(mode), &|_, _| {}, Some(&trees)).unwrap(); crate::tree::show(&trees).into_iter().map(|t| (t.done, t.tree.videos)).collect::<Vec<_>>() };
    // The first one is quick by name, but nothing is known yet.
    let first = look(Mode::Quick);
    assert_eq!(first, [(true, 1)]);
    t.put("later/x.mp4", 2);
    t.put("later/on/y.mp4", 3);
    assert_eq!(look(Mode::Quick), first, "what is drawn stays");
    assert_eq!(look(Mode::Full), [(true, 3)]);
}
#[test]
fn an_unchanged_library_costs_next_to_nothing() {
    let t = setup();
    for (p, s) in [("a/1.mp4", 1), ("a/b/2.MKV", 2), ("a/3~orig.mp4", 3), ("@eaDir/x.mp4", 4), ("a/note.txt", 5), ("Unwanted things/y.mp4", 6), ("a/.hidden.mp4", 7)] { t.put(p, s); }
    t.age(500);
    assert_eq!(t.scan(Mode::Quick).added, 2);
    let f = t.scan(Mode::Quick);
    assert_eq!((f.files, counts(&f)), (0, [0; 5]), "nothing is even listed");
    assert_eq!(t.n("SELECT count(*) FROM jobs WHERE kind='read'"), 2);
    assert_eq!((t.scan(Mode::Full).files, counts(&t.scan(Mode::Full))), (2, [0; 5]));
}

#[test]
fn captions_beside_a_video_are_noted() {
    let t = setup();
    for (p, s) in [("a/1.mp4", 1), ("a/2.mp4", 2), ("b/3.mp4", 3)] { t.put(p, s); }
    let with = || t.n("SELECT coalesce(sum(captions*CAST(name AS INT)),-1) FROM files");
    t.put("a/1.en.srt", 9); t.age(500);
    t.scan(Mode::Quick); t.pretend();
    assert_eq!((with(), t.n("SELECT count(*) FROM files WHERE captions IS NULL")), (1, 0));
    // Put there later, and taken away: only the folder changed, and the scene is shown again.
    t.put("a/2.VTT", 9); fs::remove_file(t.lib.join("a/1.en.srt")).unwrap(); t.age(400);
    let (f, scenes) = scan::run(&t.a.db, &t.options(Mode::Quick), &|_, _| {}).unwrap();
    assert_eq!((counts(&f), scenes.len(), with()), ([0; 5], 2, 2));
    // From before captions were looked for: a quick scan lists those folders once, and then no more.
    t.a.db.write(|c| Ok(c.execute("UPDATE files SET captions=NULL", [])?)).unwrap();
    assert_eq!((t.scan(Mode::Quick).files, with(), t.scan(Mode::Quick).files), (3, 2, 0));
    // A renamed video no longer has the captions of its old name.
    t.hashes(); fs::rename(t.lib.join("a/2.mp4"), t.lib.join("b/4.mp4")).unwrap(); t.age(300);
    assert_eq!((t.scan(Mode::Quick).moved, with()), (1, 0));
}

#[test]
fn added_moved_rewritten_deleted_and_back() {
    let t = setup();
    for i in 1..=4 { t.put(&format!("a/{i}.mp4"), i); }
    t.age(500);
    t.scan(Mode::Quick); t.pretend(); t.hashes();
    let id = |name: &str| t.n(&format!("SELECT id FROM files WHERE name='{name}'"));
    let (one, two) = (id("1.mp4"), t.n("SELECT s.id FROM scenes s JOIN files f ON f.id=s.file_id WHERE f.name='2.mp4'"));
    // Moved and renamed at once, deleted, and a new one of the same size as the one that moved.
    fs::create_dir(t.lib.join("c")).unwrap();
    fs::rename(t.lib.join("a/1.mp4"), t.lib.join("c/one.mp4")).unwrap();
    fs::remove_file(t.lib.join("a/2.mp4")).unwrap();
    t.put("c/new.mp4", 9);
    assert_eq!(counts(&t.scan(Mode::Quick)), [1, 0, 1, 1, 0]);
    assert_eq!(t.n("SELECT f.id FROM files f JOIN folders d ON d.id=f.folder_id WHERE d.path='c' AND f.name='one.mp4'"), one, "it keeps everything known about it");
    assert_eq!(t.n("SELECT count(*) FROM scenes_fts WHERE scenes_fts MATCH 'one'"), 1, "and is found by its new name");
    let who = crate::index::Viewer { profile: 11, libraries: None, edits: false, within: None };
    let gone = |t: &T| t.a.db.read(|c| t.a.index.query(c, &who, Some(&json!({"field": "file", "op": "is_null"})), "", "id", false)).unwrap();
    assert_eq!(gone(&t), [two]);
    // Back again, and another one rewritten in place, which only a full scan sees.
    t.put("a/2.mp4", 2); t.age(400);
    assert_eq!(counts(&t.scan(Mode::Quick)), [0, 1, 0, 0, 1], "back, with another time than before");
    assert!(gone(&t).is_empty());
    t.put_aged("a/3.mp4", 33, 200);
    assert_eq!(counts(&t.scan(Mode::Quick)), [0; 5]);
    assert_eq!(counts(&t.scan(Mode::Full)), [0, 1, 0, 0, 0]);
    // A whole folder that is gone.
    fs::remove_dir_all(t.lib.join("c")).unwrap();
    assert_eq!(counts(&t.scan(Mode::Quick)), [0, 0, 0, 2, 0]);
    assert_eq!(counts(&t.scan(Mode::Quick)), [0; 5], "said once");
}

#[test]
fn files_still_being_written_wait() {
    let t = setup();
    t.put_aged("a.mp4", 1, 5);
    assert_eq!((t.scan(Mode::Quick).waiting, t.scan(Mode::Quick).added), (1, 0));
    t.put_aged("a.mp4", 1, 60);
    assert_eq!(t.scan(Mode::Quick).added, 1);
    // Whoever asks for one folder knows that it's finished.
    t.put_aged("new/b.mp4", 2, 0); t.put_aged("c.mp4", 3, 60);
    let only = |p: &str, settle_s| t.with(scan::Options { path: Some(t.lib.join(p)), settle_s, ..t.options(Mode::Path) });
    assert_eq!(only("new", 0).unwrap().added, 1);
    assert!(t.with(scan::Options { path: Some("/elsewhere".into()), ..t.options(Mode::Path) }).is_err());
    fs::remove_dir_all(t.lib.join("new")).unwrap();
    assert_eq!(counts(&only("new", 0).unwrap()), [0, 0, 0, 1, 0]);
}

#[test]
fn a_disk_that_is_off_is_not_an_empty_one() {
    let t = setup();
    let other = t.lib.parent().unwrap().join("other");
    fs::create_dir(&other).unwrap();
    t.root(1, &other);
    for i in 0..80 { t.put(&format!("a/{i}.mp4"), i); }
    t.put("../other/x.mp4", 99);
    assert_eq!(t.scan(Mode::Quick).added, 81);
    t.pretend(); t.hashes();
    // Unmounted: the place is there and empty, or not there at all. The other folder is still looked at.
    let away = t.lib.with_extension("away");
    fs::rename(&t.lib, &away).unwrap();
    for empty in [false, true] {
        if empty { fs::create_dir(&t.lib).unwrap(); }
        let f = t.scan(Mode::Full);
        assert_eq!((f.offline, f.files, counts(&f)), (1, 1, [0; 5]));
    }
    // Much is gone while something is there: that needs a person to say so.
    fs::write(t.lib.join("readme.txt"), "x").unwrap();
    assert!(t.with(t.options(Mode::Full)).unwrap_err().to_string().contains("80 of 80"));
    assert_eq!(t.n("SELECT count(*) FROM files WHERE missing_since IS NOT NULL"), 0);
    assert_eq!(t.with(scan::Options { force: true, ..t.options(Mode::Full) }).unwrap().missing, 80);
    // Moving everything to the other folder is no loss, and needs no force.
    fs::rename(&away, other.join("all")).unwrap();
    assert_eq!(counts(&t.scan(Mode::Full)), [0, 0, 80, 0, 0]);
}

#[cfg(unix)]
#[test]
fn links_are_followed_but_not_in_circles() {
    use std::os::unix::fs::symlink;
    let t = setup();
    let other = t.lib.parent().unwrap().join("other");
    t.put("a/1.mp4", 1); t.put("../other/2.mp4", 2); t.put("../3.mp4", 3);
    symlink(&other, t.lib.join("a/other")).unwrap(); symlink(&t.lib, t.lib.join("a/around")).unwrap(); symlink(t.lib.join("../3.mp4"), t.lib.join("3.mp4")).unwrap(); symlink("/nowhere", t.lib.join("4.mp4")).unwrap();
    assert_eq!(t.scan(Mode::Quick).added, 3);
    // A folder that can't be opened isn't an empty one. Not by its permissions, as these tests run as root on GitHub, who may open all:
    // what a link leads to is away, or the link leads to itself.
    fs::rename(t.lib.join("a"), t.lib.join("../kept")).unwrap();
    for to in ["../away", "a"] {
        symlink(to, t.lib.join("a")).unwrap();
        for mode in [Mode::Quick, Mode::Full] { let f = t.scan(mode); assert_eq!((f.unreadable, f.missing), (1, 0), "{to}: {f:?}"); }
        fs::remove_file(t.lib.join("a")).unwrap();
    }
    fs::rename(t.lib.join("../kept"), t.lib.join("a")).unwrap();
    assert_eq!((t.scan(Mode::Full).unreadable, t.n("SELECT count(*) FROM files WHERE missing_since IS NOT NULL")), (0, 0));
}

const X264: [&str; 6] = ["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"];
fn video(to: &Path, size: &str, seconds: u32, more: &[&str]) {
    let (pic, snd) = (format!("testsrc2=s={size}:r=25:d={seconds}"), format!("sine=d={seconds}"));
    ffmpeg(&[&["-f", "lavfi", "-i", &pic, "-f", "lavfi", "-i", &snd], more, &[to.to_str().unwrap()]].concat());
}

/// From nothing to a scene that can be found and looks good, through the same requests the app makes.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_library_from_its_folder() {
    let t = setup();
    t.a.db.write(|c| Ok(c.execute_batch("DELETE FROM roots; DELETE FROM libraries")?)).unwrap();
    let me = Client::new(&t.a);
    let post = async |p: &str, b: Value| me.ask("POST", p, Some(b)).await;
    let id = post("/libraries", json!({"name": "Mine"})).await.json()["id"].as_i64().unwrap();
    for (p, f) in [("relative", "whole address"), ("/nowhere/at/all", "no such folder"), (t.a.data.to_str().unwrap(), "own files")] { let r = post(&format!("/libraries/{id}/folders"), json!({"path": p})).await; assert!(r.json()["error"]["message"].as_str().unwrap().contains(f), "{p}"); }
    fs::create_dir_all(t.lib.join("new")).unwrap();
    video(&t.lib.join("new/Long walk.mp4"), "1920x1080", 22, &[&X264[..], &["-c:a", "aac"]].concat());
    video(&t.lib.join("new/upright.mkv"), "360x640", 12, &[&X264[..], &["-r", "5"]].concat());
    video(&t.lib.join("short.webm"), "320x180", 3, &["-c:v", "libvpx", "-b:v", "300k"]);
    fs::copy(t.lib.join("new/Long walk.mp4"), t.lib.join("new/the same.mp4")).unwrap();
    fs::write(t.lib.join("broken.mp4"), vec![7; 100_000]).unwrap();
    ffmpeg(&["-f", "lavfi", "-i", "sine=d=30", "-c:a", "aac", t.lib.join("song.mp4").to_str().unwrap()]);
    let inside = me.ask("GET", &format!("/server/folders?path={}", t.lib.display()), None).await.json();
    assert_eq!((inside["videos"].as_i64(), inside["folders"][0].as_str().unwrap().ends_with("new"), inside["up"].as_str()), (Some(3), true, t.lib.parent().unwrap().to_str()));
    assert!(me.ask("GET", "/server/folders", None).await.json()["folders"].as_array().is_some());
    let made = post(&format!("/libraries/{id}/folders"), json!({"path": t.lib})).await;
    assert_eq!(made.status, 201, "{:?}", made.json());
    for p in [t.lib.join("new"), t.lib.parent().unwrap().into()] { assert_eq!(post(&format!("/libraries/{id}/folders"), json!({"path": p})).await.json()["error"]["field"], "path", "no folder twice"); }
    let mut events = t.a.work.events.subscribe();
    let a = t.a.clone();
    let finish = async || { let a = t.a.clone(); tokio::task::spawn_blocking(move || { a.db.write(|c| Ok(c.execute("UPDATE jobs SET run_after=0", [])?)).unwrap(); work::finish(&a); }).await.unwrap() };
    for _ in 0..3 { finish().await; }
    let mut heard = (false, false);
    while let Ok(e) = events.try_recv() { match e { work::Event::Library(_) => heard.0 = true, work::Event::Work => heard.1 = true } }
    assert_eq!(heard, (true, true));

    let all = post("/scenes/query", json!({"sort": "title"})).await.json();
    let titles: Vec<&str> = all["items"].as_array().unwrap().iter().map(|s| s["title"].as_str().unwrap()).collect();
    assert_eq!(titles.len(), 3, "the same file twice is one scene: {titles:?}");
    for s in all["items"].as_array().unwrap() {
        assert!(s["cover"].is_string() && s["has_preview"] == true, "{s}");
        let i = s["id"].as_i64().unwrap();
        let full = me.ask("GET", &format!("/scenes/{i}"), None).await.json();
        assert!(full["sprites"].is_string());
        assert_eq!(&me.ask("GET", &format!("/pictures/{}?w=480", s["cover"].as_str().unwrap()), None).await.body[8..12], b"WEBP");
        let sheet = image::load_from_memory(&me.ask("GET", &format!("/scenes/{i}/sprites"), None).await.body).unwrap();
        let (w, h) = (sheet.width() / 9, sheet.height() / 9);
        assert_eq!(w.max(h), 160);
        assert_eq!(h > w, s["title"] == "upright");
        // Twelve parts of 0.75 s, each of whole pictures: with five a second that makes 0.8.
        let preview = t._t.path().join("p.mp4");
        fs::write(&preview, me.ask("GET", &format!("/scenes/{i}/preview"), None).await.body).unwrap();
        let long = String::from_utf8(std::process::Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(&preview).output().unwrap().stdout).unwrap().trim().parse::<f64>().unwrap();
        assert!((long - match s["title"].as_str().unwrap() { "short" => 3.0, "upright" => 9.6, _ => 9.0 }).abs() < 0.3, "{long} {s}");
    }
    let walk = post("/scenes/query", json!({"filter": {"field": "duration", "op": "gte", "value": 21}})).await.json();
    let (walk, file) = (walk["items"][0]["id"].as_i64().unwrap(), &walk["items"][0]);
    let mut two = ["Long walk", "the same"];
    if file["title"] == "the same" { two.reverse(); }
    assert_eq!(post("/scenes/query", json!({"q": two[0]})).await.json()["total"], 1);
    assert_eq!((file["height"].as_i64(), t.n("SELECT count(*) FROM fingerprints WHERE type='phash'"), t.n("SELECT count(*) FROM fingerprints WHERE type='oshash'")), (Some(1080), 3, 4));
    assert_eq!(post(&format!("/scenes/{walk}/playback"), json!({})).await.json()["how"], "direct");
    // A moment marked afterwards gets its picture and clip from what makes the missing pictures.
    t.a.db.write(|c| Ok(c.execute("INSERT INTO markers(id,scene_id,seconds,created_at) VALUES(70,?1,5.5,0)", [walk])?)).unwrap();
    t.a.names_changed().unwrap();
    assert_eq!(me.ask("GET", "/moments/70/clip", None).await.status, 404);
    assert_eq!(post("/scenes/make-pictures", json!({})).await.json()["scenes"], 1);
    finish().await;
    assert!(image::load_from_memory(&me.ask("GET", "/moments/70/picture", None).await.body).is_ok());
    assert_eq!(me.ask("GET", "/moments/70/clip", None).await.status, 200);
    // A preview by itself is news as well: a list that is open shows it without being opened again.
    let hash: String = t.a.db.read(|c| Ok(c.query_row("SELECT p.value FROM scenes s JOIN fingerprints p ON p.file_id=s.file_id AND p.type='oshash' WHERE s.id=?1", [walk], |r| r.get(0))?)).unwrap();
    fs::remove_file(work::made_file(&t.a, "previews", &hash, "mp4")).unwrap();
    let mut events = t.a.work.events.subscribe();
    assert_eq!(post("/scenes/make-pictures", json!({})).await.json()["scenes"], 1);
    finish().await;
    assert_eq!(me.ask("GET", &format!("/scenes/{walk}/preview"), None).await.status, 200);
    assert!(std::iter::from_fn(|| events.try_recv().ok()).any(|e| matches!(e, work::Event::Library(_))));
    let jobs = me.ask("GET", "/jobs", None).await.json();
    assert!(jobs["recent"].as_array().unwrap().iter().flat_map(|j| j["parts"].as_array().unwrap()).any(|p| p["name"] == "moments" && p["note"] == "1 of 1"), "{jobs}");

    // What didn't work is listed with a reason people understand, and can be tried again or forgotten.
    let failed = |j: Value| { let mut v: Vec<(String, String)> = j["failed"].as_array().unwrap().iter().map(|f| (f["name"].as_str().unwrap().into(), f["error"].as_str().unwrap().into())).collect(); v.sort(); v };
    let f = failed(me.ask("GET", "/jobs", None).await.json());
    assert_eq!((f.len(), f[0].0.as_str(), f[1].1.as_str()), (2, "broken.mp4", "there is no video in it"), "{f:?}");
    assert!(!f[0].1.contains(t.lib.to_str().unwrap()), "no addresses in messages");
    assert_eq!(post("/jobs/retry", json!({})).await.status, 204);
    assert_eq!(me.ask("GET", "/jobs", None).await.json()["waiting"], json!([{"kind": "read", "only": null, "count": 2, "done": 0}]));
    for _ in 0..3 { finish().await; }
    assert_eq!(me.ask("DELETE", "/jobs/failed", None).await.status, 204);
    assert_eq!(me.ask("GET", "/jobs", None).await.json()["failed_total"], 0);
    // Forgetting the work doesn't make them whole.
    let u = me.ask("GET", "/files/unreadable", None).await.json();
    let mut why: Vec<(&str, &str)> = u["files"].as_array().unwrap().iter().map(|f| (f["name"].as_str().unwrap(), f["reason"].as_str().unwrap())).collect(); why.sort();
    assert_eq!((&u["total"], why), (&json!(2), vec![("broken.mp4", "unknown"), ("song.mp4", "no_video")]), "{u}");

    // The one that is played goes; the same file elsewhere takes over. Then that goes too.
    for (gone, missing) in [(two[0], false), (two[1], true)] {
        fs::remove_file(t.lib.join(format!("new/{gone}.mp4"))).unwrap();
        assert_eq!(post("/scans", json!({"path": t.lib.join("new")})).await.status, 202);
        finish().await;
        assert_eq!(me.ask("GET", &format!("/scenes/{walk}"), None).await.json()["missing"], missing, "{gone}");
    }
    let l = &me.ask("GET", "/libraries", None).await.json()[0];
    assert_eq!((l["scenes"].as_i64(), l["missing"].as_i64(), l["folders"][0]["connected"].as_bool()), (Some(3), Some(1), Some(true)));
    assert_eq!(post("/scenes/forget-missing", json!({})).await.json()["scenes"], 1);
    assert_eq!(post("/scenes/forget-missing", json!({})).await.json()["scenes"], 0);
    // Pictures someone deleted are made again; those that are there stay.
    fs::remove_dir_all(a.data.join("cache/previews")).unwrap();
    assert_eq!(post("/scenes/make-pictures", json!({})).await.json()["scenes"], 2);
    finish().await;
    assert_eq!(post("/scenes/make-pictures", json!({})).await.json()["scenes"], 0);
    // A file that is rewritten gets new pictures.
    let cover = async || post("/scenes/query", json!({"q": "short"})).await.json()["items"][0].clone();
    let before = cover().await;
    video(&t.lib.join("short.webm"), "640x480", 5, &["-c:v", "libvpx", "-b:v", "300k"]);
    post("/scans", json!({"path": t.lib.join("short.webm")})).await;
    finish().await;
    let after = cover().await;
    assert!(before["id"] == after["id"] && before["cover"] != after["cover"] && after["cover"].is_string() && after["height"] == 480, "{after}");
    let s = me.ask("GET", "/scans", None).await.json();
    assert!(s.as_array().unwrap().iter().any(|s| s["found"]["changed"] == 1 && s["mode"] == "path"), "{s}");

    // Taking the folder away takes its scenes away, and leaves the files.
    assert_eq!(me.ask("DELETE", &format!("/libraries/{id}"), None).await.json()["error"]["message"], "Remove its folders first");
    assert_eq!(me.ask("DELETE", &format!("/folders/{}", made.json()["id"]), None).await.status, 204);
    assert_eq!(post("/scenes/query", json!({})).await.json()["total"], 0);
    assert!(t.lib.join("short.webm").exists());
    assert_eq!(me.ask("DELETE", &format!("/libraries/{id}"), None).await.status, 204);
}

#[tokio::test]
async fn private_libraries_stay_private() {
    let t = setup();
    t.a.db.write(|c| Ok(c.execute_batch("INSERT INTO people(id,name,role,can_edit,created_at) VALUES(2,'Two','admin',1,0)")?)).unwrap();
    let me = Client::new(&t.a);
    let id = me.ask("POST", "/libraries", Some(json!({"name": "Private", "everyone": false}))).await.json()["id"].as_i64().unwrap();
    assert_eq!(me.ask("POST", "/libraries", Some(json!({"name": "private"}))).await.json()["error"]["field"], "name");
    let p = t.lib.parent().unwrap().join("private");
    fs::create_dir(&p).unwrap();
    t.root(id, &p);
    // The same file in both: not one scene, or one library would tell about the other.
    for f in [p.join("a.mp4"), t.lib.join("b.mp4")] { video(&f, "320x180", 10, &X264); }
    fs::write(p.join("bad secret.mp4"), [1; 70_000]).unwrap();
    for _ in 0..4 { t.a.db.write(|c| { if c.query_row("SELECT count(*) FROM files", [], |r| r.get::<_, i64>(0))? == 0 { work::add(c, &work::scan(&work::Scan { mode: Mode::Path, path: Some(p.clone()), force: false }, 0)?)?; work::add(c, &work::scan(&work::Scan { mode: Mode::Path, path: Some(t.lib.clone()), force: false }, 0)?)?; } Ok(c.execute("UPDATE jobs SET run_after=0", [])?) }).unwrap(); let a = t.a.clone(); tokio::task::spawn_blocking(move || work::finish(&a)).await.unwrap(); }
    assert_eq!(t.n("SELECT count(*) FROM scenes"), 2);
    assert_eq!(me.ask("GET", "/jobs", None).await.json()["failed"][0]["name"], "bad secret.mp4");
    // Also an administrator only sees what they were let into.
    let key = |scope: &str, person: i64| { let k = format!("alc_{scope}{person}"); t.a.db.write(|c| Ok(c.execute("INSERT INTO api_keys(person_id,name,hash,scope,created_at) VALUES(?1,'k',?2,?3,0)", (person, crate::auth::hash(&k), scope))?)).unwrap(); Client { key: Some(k), ..Client::new(&t.a) } };
    let two = key("admin", 2);
    let jobs = two.ask("GET", "/jobs", None).await.json();
    assert_eq!(jobs["failed"], json!([]));
    assert_eq!(jobs["failed_total"], 0);
    // Nor what a plugin does with videos there, whichever kind of work that is.
    for kind in ["moments", "frame-embeddings", "picture-answers"] {
        t.a.db.write(|c| Ok(c.execute("INSERT INTO jobs(kind,item,options,state,error,created_at) SELECT 'plugin',s.id,json_object('plugin','eyes','kind',?1),x.value,'no',0 FROM scenes s JOIN files f ON f.id=s.file_id JOIN json_each('[\"failed\",\"waiting\"]') x WHERE f.name='a.mp4'", [kind])?)).unwrap();
        let (all, some) = (me.ask("GET", "/jobs", None).await.json(), two.ask("GET", "/jobs", None).await.json());
        let mine = |j: &Value| j["waiting"].as_array().unwrap().iter().filter(|w| w["kind"] == "plugin").count();
        assert_eq!((&all["failed_total"], mine(&all), &some["failed_total"], &some["failed"], mine(&some)), (&json!(2), 1, &json!(0), &json!([]), 0), "{kind}");
        t.a.db.write(|c| Ok(c.execute("DELETE FROM jobs WHERE kind='plugin'", [])?)).unwrap();
    }
    assert_eq!(two.ask("GET", "/libraries", None).await.json().as_array().unwrap().len(), 1);
    for (m, at, b) in [("PATCH", format!("/libraries/{id}"), json!({"everyone": true})), ("POST", format!("/libraries/{id}/folders"), json!({"path": "/"})), ("DELETE", format!("/libraries/{id}"), json!({})), ("DELETE", "/folders/2".into(), json!({}))] { assert_eq!(two.ask(m, &at, Some(b)).await.status, 404, "{m} {at}"); }
    let (here, nowhere) = (two.ask("POST", "/scans", Some(json!({"path": p}))).await, two.ask("POST", "/scans", Some(json!({"path": "/nowhere"}))).await);
    assert_eq!((here.status.as_u16(), here.body), (400, nowhere.body));
    // What keys may do.
    assert_eq!(key("read", 1).ask("POST", "/scans", Some(json!({}))).await.code(), "forbidden");
    let edit = key("edit", 1);
    assert_eq!(edit.ask("POST", "/scans", Some(json!({"path": t.lib}))).await.status, 202, "a download tool needs no more than this");
    assert_eq!(edit.ask("PATCH", "/settings", Some(json!({"paused": true}))).await.code(), "forbidden");
    // Hidden from the others, but not from whoever did it.
    assert_eq!(me.ask("PATCH", "/libraries/1", Some(json!({"everyone": false, "name": "Both"}))).await.status, 204);
    assert_eq!((me.ask("GET", "/libraries", None).await.json().as_array().unwrap().len(), two.ask("GET", "/libraries", None).await.json().as_array().unwrap().len()), (2, 0));
}

#[tokio::test]
async fn settings_decide_when_and_what() {
    let t = setup();
    let me = Client::new(&t.a);
    let set = async |b: Value| me.ask("PATCH", "/settings", Some(b)).await;
    assert_eq!(me.ask("GET", "/settings", None).await.json()["check"], "often");
    for wrong in [json!({"check": "sometimes"}), json!({"nope": 1}), json!({"skip": "x".repeat(3000)})] { assert_eq!(set(wrong.clone()).await.status, 400, "{wrong}"); }
    let waiting = || t.n("SELECT count(*) FROM jobs WHERE kind='scan' AND state='waiting'");
    set(json!({"check": "never"})).await; work::is_time(&t.a);
    assert_eq!(waiting(), 0);
    let roots = t.a.db.write(|c| { let p: String = c.query_row("SELECT path FROM roots", [], |r| r.get(0))?; c.execute("DELETE FROM roots", [])?; Ok(p) }).unwrap();
    set(json!({"check": "often"})).await; work::is_time(&t.a);
    assert_eq!(waiting(), 0, "nowhere to look");
    t.root(1, Path::new(&roots));
    set(json!({"check": "often", "skip": "*.part, b*"})).await; work::is_time(&t.a); work::is_time(&t.a);
    assert_eq!((waiting(), t.n("SELECT options LIKE '%full%' FROM jobs")), (1, 1), "the first time it looks at everything, and once is enough");
    t.put("a.mp4", 1); t.put("b.mp4", 2); t.put_aged("new.mp4", 3, 1);
    set(json!({"paused": true})).await; work::finish(&t.a);
    assert_eq!((waiting(), me.ask("GET", "/jobs", None).await.json()["paused"].as_bool()), (1, Some(true)));
    set(json!({"check": "nightly"})).await;
    set(json!({"paused": false, "check": "hourly"})).await; work::finish(&t.a); work::is_time(&t.a);
    assert_eq!((t.n("SELECT count(*) FROM files"), t.n("SELECT group_concat(options) LIKE '%quick%' AND min(run_after)>0 FROM jobs WHERE kind='scan'")), (1, 1), "b is skipped, and the one being written is looked at again soon");
    assert_eq!(me.ask("GET", "/scans", None).await.json()[0]["found"]["waiting"], 1);
    assert!(!me.ask("GET", "/jobs", None).await.json()["waiting"].to_string().contains("scan"), "nobody has to wait for that");
    // It's all still so after a restart, also for work that was cut off.
    t.a.db.write(|c| Ok(c.execute_batch("DELETE FROM jobs; INSERT INTO jobs(kind,item,state,attempts,created_at) VALUES('read',1,'running',1,0),('read',2,'running',3,0); UPDATE scans SET started_at=started_at-4000")?)).unwrap();
    let a = App::open(&t.a.data, Config::default(), false).unwrap();
    assert_eq!((t.n("SELECT count(*) FROM jobs WHERE state='waiting'"), t.n("SELECT count(*) FROM jobs WHERE state='failed'")), (1, 1));
    work::is_time(&a);
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM jobs WHERE kind='scan'", [], |r| r.get::<_, i64>(0))?)).unwrap(), 1, "an hour has passed");
    *a.setup.lock().unwrap() = None;
    a.sign_in.store(false, std::sync::atomic::Ordering::Relaxed);
    let s = Client::new(&a).ask("GET", "/settings", None).await.json();
    assert_eq!((s["skip"].as_str(), s["check"].as_str()), (Some("*.part, b*"), Some("hourly")));
}

/// Clips of another length than the settings ask for are shown first, then made again. The others are left alone.
#[tokio::test(flavor = "multi_thread")]
async fn clips_are_made_again_when_their_length_is_set_to_another() {
    let t = setup();
    video(&t.lib.join("walk.mp4"), "320x180", 14, &X264);
    fs::File::options().write(true).open(t.lib.join("walk.mp4")).unwrap().set_modified(SystemTime::now() - Duration::from_secs(1000)).unwrap();
    let me = Client::new(&t.a);
    let finish = async || { let a = t.a.clone(); tokio::task::spawn_blocking(move || { a.db.write(|c| Ok(c.execute("UPDATE jobs SET run_after=0", [])?)).unwrap(); work::finish(&a); }).await.unwrap() };
    t.scan(Mode::Full);
    finish().await;
    let scene = t.n("SELECT id FROM scenes");
    // One with no end, one that stops sooner, and one the video stops.
    for m in [json!({"scene": scene, "seconds": 1, "title": "Kite"}), json!({"scene": scene, "seconds": 2, "end": 4}), json!({"scene": scene, "seconds": 11.5})] { assert_eq!(me.ask("POST", "/moments", Some(m)).await.status, 201); }
    finish().await;
    let look = async |p: &str| me.ask("GET", &format!("/moments/clips/remake{p}"), None).await.json();
    let l = look("").await;
    assert_eq!((&l["previews"], &l["clips"], &l["scenes"], &l["items"]), (&json!(true), &json!(0), &json!(0), &json!([])), "all as they should be: {l}");
    let set = async |b: Value| assert_eq!(me.ask("PATCH", "/settings", Some(b)).await.status, 200);
    set(json!({"moment_seconds": 5})).await;
    let l = look("").await;
    assert_eq!((&l["clips"], &l["scenes"], &l["changes"], &l["hidden"]), (&json!(1), &json!(1), &json!([{"from": 10, "to": 5, "clips": 1}]), &json!(0)), "{l}");
    let c = &l["items"][0]["clips"][0];
    assert_eq!((&l["items"][0]["scene"]["id"], &c["title"], &c["at"], &c["to"], l["bytes"].as_u64().unwrap() > 1000, &l["bytes_after"]), (&json!(scene), &json!("Kite"), &json!(1.0), &json!(5.0), true, &json!(300_000)), "{l}");
    assert!((c["from"].as_f64().unwrap() - 10.0).abs() < 0.3);
    assert_eq!(look("?offset=1").await["items"], json!([]));
    assert_eq!(me.ask("GET", "/moments/clips/remake?limit=101", None).await.status, 400);
    // What makes missing pictures leaves them alone. Asked twice is asked once.
    assert_eq!(me.ask("POST", "/scenes/make-pictures", None).await.json()["scenes"], 0);
    let own = |at: f64| crate::moments::own_file(&t.a, &t.a.db.read(|c| crate::scenes::oshash(c, scene)).unwrap().unwrap(), at, "mp4");
    let (long, before) = (|at: f64| crate::media::clip_seconds(&own(at)).unwrap(), fs::read(own(2.0)).unwrap());
    for _ in 0..2 { assert_eq!(me.ask("POST", "/moments/clips/remake", None).await.json(), json!({"scenes": 1, "clips": 1})); }
    assert_eq!(t.n("SELECT count(*) FROM jobs WHERE kind='pictures'"), 1);
    assert!((long(1.0) - 10.0).abs() < 0.3, "the old one plays until then");
    finish().await;
    assert!((long(1.0) - 5.0).abs() < 0.3 && (long(2.0) - 2.0).abs() < 0.3 && (long(11.5) - 2.5).abs() < 0.3);
    assert_eq!((fs::read(own(2.0)).unwrap(), &look("").await["clips"]), (before, &json!(0)));
    // A length that was set back before its turn came changes nothing, and without previews there are no clips to make.
    set(json!({"moment_seconds": 3})).await;
    me.ask("POST", "/moments/clips/remake", None).await;
    set(json!({"moment_seconds": 5})).await;
    finish().await;
    assert!((long(1.0) - 5.0).abs() < 0.3);
    set(json!({"moment_seconds": 3, "previews": false})).await;
    let l = look("").await;
    assert_eq!((&l["previews"], &l["clips"]), (&json!(false), &json!(0)));
}

/// Every reason a file can't be read, what counts as one, who sees it, and that a file which reads again leaves the list.
#[tokio::test(flavor = "multi_thread")]
async fn files_that_cant_be_read_say_why_until_they_read_again() {
    let t = setup();
    let me = Client::new(&t.a);
    let good = t.lib.join("good.mp4");
    video(&good, "320x180", 6, &X264);
    let whole = fs::read(&good).unwrap();
    for (n, b) in [("cut.mp4", &whole[..whole.len() * 2 / 3]), ("empty.mp4", &[][..]), ("notes.mp4", b"Milk, eggs and a lighthouse.")] { fs::write(t.lib.join(n), b).unwrap(); }
    fs::write(t.lib.join("shut.mp4"), &whole[..whole.len() - 1]).unwrap();
    // Someone who may do everything opens it all the same, as in a container.
    #[cfg(unix)] let shut = { use std::os::unix::fs::PermissionsExt; fs::set_permissions(t.lib.join("shut.mp4"), fs::Permissions::from_mode(0)).unwrap(); fs::File::open(t.lib.join("shut.mp4")).is_err() };
    #[cfg(not(unix))] let shut = false;
    let finish = async || for _ in 0..4 { t.a.db.write(|c| Ok(c.execute("UPDATE jobs SET run_after=0", [])?)).unwrap(); let a = t.a.clone(); tokio::task::spawn_blocking(move || work::finish(&a)).await.unwrap(); };
    let post = async |p: &str, b: Value| me.ask("POST", p, Some(b)).await.status.as_u16();
    let list = async |c: &Client<'_>| c.ask("GET", "/files/unreadable", None).await.json();
    let reasons = |u: &Value| { let mut l: Vec<(String, String)> = u["files"].as_array().unwrap().iter().map(|f| (f["name"].as_str().unwrap().into(), f["reason"].as_str().unwrap().into())).filter(|(n, _): &(String, String)| n != "shut.mp4").collect(); l.sort(); l };
    let own = |l: &[(&str, &str)]| l.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    assert_eq!(post("/scans", json!({"path": t.lib})).await, 202);
    finish().await;
    let u = list(&me).await;
    assert_eq!(reasons(&u), own(&[("cut.mp4", "cut_off"), ("empty.mp4", "empty"), ("notes.mp4", "unknown")]), "{u}");
    if shut { assert!(u["files"].as_array().unwrap().iter().any(|f| f["name"] == "shut.mp4" && f["reason"] == "not_allowed"), "{u}"); }
    assert!(!u.to_string().contains(t.lib.to_str().unwrap()), "no addresses");
    let id = |n: &str| t.n(&format!("SELECT id FROM files WHERE name='{n}'"));

    // A plugin or a picture that failed says nothing about the file.
    t.a.db.write(|c| Ok(c.execute("INSERT INTO jobs(kind,item,options,state,error,created_at) SELECT value,?1,'{}','failed','no',0 FROM json_each('[\"plugin\",\"pictures\"]')", [id("good.mp4")])?)).unwrap();
    assert_eq!(list(&me).await["total"], u["total"]);

    // Trying again keeps it in the list meanwhile, and one that was repaired leaves it.
    assert_eq!((post("/files/unreadable/retry", json!({"files": [id("empty.mp4"), 999_999]})).await, post("/files/unreadable/retry", json!({"files": [id("good.mp4")]})).await), (404, 404));
    video(&t.lib.join("cut.mp4"), "320x180", 3, &X264);
    assert_eq!(post("/files/unreadable/retry", json!({"files": [id("cut.mp4")]})).await, 204);
    let trying = list(&me).await;
    assert!(trying["files"].as_array().unwrap().iter().all(|f| f["trying"] == json!(f["name"] == "cut.mp4")), "{trying}");
    finish().await;
    assert_eq!(reasons(&list(&me).await), own(&[("empty.mp4", "empty"), ("notes.mp4", "unknown")]));
    // One that may be opened now is found by a scan, though nothing about it changed.
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; fs::set_permissions(t.lib.join("shut.mp4"), fs::Permissions::from_mode(0o644)).unwrap(); }
    assert_eq!(post("/scans", json!({"path": t.lib})).await, 202);
    finish().await;
    assert!(!list(&me).await.to_string().contains("not_allowed"));
    let left = list(&me).await["total"].clone();
    assert_eq!(post("/files/unreadable/retry", json!({})).await, 204);
    assert_eq!(t.n("SELECT count(*) FROM jobs WHERE kind='read' AND state='waiting'"), left.as_i64().unwrap());
    finish().await;
    assert_eq!(list(&me).await["total"], left);

    // Someone who doesn't see the library hears of none, and can't have them tried.
    let two = { let k = "alc_admin2"; t.a.db.write(|c| { c.execute("INSERT INTO people(id,name,role,created_at) VALUES(2,'Two','admin',0)", [])?; c.execute("INSERT INTO api_keys(person_id,name,hash,scope,created_at) VALUES(2,'k',?1,'admin',0)", [crate::auth::hash(k)])?; Ok(c.execute("UPDATE libraries SET everyone=0", [])?) }).unwrap(); Client { key: Some(k.into()), ..Client::new(&t.a) } };
    assert_eq!(list(&two).await, json!({"total": 0, "files": [], "away": []}));
    assert_eq!(two.ask("POST", "/files/unreadable/retry", Some(json!({"files": [id("empty.mp4")]}))).await.status, 404);

    // A disk that is off is one line, whichever way it is off.
    t.a.db.write(|c| Ok(c.execute("UPDATE libraries SET everyone=1", [])?)).unwrap();
    let kept = t.lib.with_extension("off");
    fs::rename(&t.lib, &kept).unwrap();
    for _ in 0..2 {
        let u = list(&me).await;
        assert_eq!((&u["total"], &u["files"], u["away"].as_array().unwrap().len(), &u["away"][0]["files"]), (&json!(0), &json!([]), 1, &left), "{u}");
        let _ = fs::create_dir(&t.lib);
    }
    // Tried while it was off, and again by itself once it is back.
    assert_eq!(post("/files/unreadable/retry", json!({"files": [id("empty.mp4")]})).await, 204);
    finish().await;
    fs::remove_dir(&t.lib).unwrap(); fs::rename(&kept, &t.lib).unwrap();
    assert!(reasons(&list(&me).await).contains(&("empty.mp4".into(), "gone".into())));
    assert_eq!(post("/scans", json!({"path": t.lib})).await, 202);
    finish().await;
    assert!(reasons(&list(&me).await).contains(&("empty.mp4".into(), "empty".into())));
}

/// Files that can't be read may go to the trash, but each is tried again first, and nothing goes that Alcova can't tell about.
#[tokio::test(flavor = "multi_thread")]
async fn only_files_that_still_cant_be_read_go_to_the_trash() {
    let t = setup();
    let me = Client::new(&t.a);
    let finish = async || for _ in 0..4 { t.a.db.write(|c| Ok(c.execute("UPDATE jobs SET run_after=0", [])?)).unwrap(); let a = t.a.clone(); tokio::task::spawn_blocking(move || work::finish(&a)).await.unwrap(); };
    let post = async |p: &str, files: &[i64]| me.ask("POST", p, Some(json!({"files": files}))).await;
    let why = |r: &Value| r["failed"][0]["why"].as_str().unwrap_or_default().to_string();
    let (film, notes) = (t.lib.join("film.mp4"), t.lib.join("notes.mp4"));
    video(&film, "320x180", 6, &X264);
    let whole = fs::read(&film).unwrap();
    fs::write(&notes, b"Milk, eggs and a lighthouse.").unwrap();
    let scan = async || { assert_eq!(me.ask("POST", "/scans", Some(json!({"path": t.lib}))).await.status, 202); finish().await; };
    scan().await;
    // A film that was fine until something cut it off is the only file of its scene.
    fs::write(&film, &whole[..whole.len() / 2]).unwrap();
    scan().await;
    let id = |n: &str| t.n(&format!("SELECT id FROM files WHERE name='{n}'"));
    let (f, n) = (id("film.mp4"), id("notes.mp4"));
    let list = async || me.ask("GET", "/files/unreadable", None).await.json();
    assert_eq!(list().await["total"], 2);

    assert_eq!(post("/trash/unreadable", &[f]).await.status, 400, "the trash is off");
    assert_eq!(me.ask("PATCH", "/settings", Some(json!({"trash": true}))).await.status, 200);
    // The way for duplicates doesn't take them, and this one takes nothing else.
    assert_eq!(post("/trash", &[f]).await.json()["files"], json!([]));
    video(&t.lib.join("good.mp4"), "320x180", 5, &X264);
    scan().await;
    let r = post("/trash/unreadable", &[id("good.mp4"), 12345]).await.json();
    assert_eq!((&r["files"], r["failed"].as_array().unwrap().len()), (&json!([]), 2), "{r}");

    // Repaired behind Alcova's back: it stays, and is read again.
    fs::write(&film, &whole).unwrap();
    let r = post("/trash/unreadable", &[f]).await.json();
    assert!(why(&r).contains("can be read after all") && film.exists(), "{r}");
    finish().await;
    assert_eq!(list().await["total"], 1);
    fs::write(&film, &whole[..whole.len() / 2]).unwrap();
    scan().await;

    // Without permission, or without its disk, nothing can be said about it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let may = |m: u32| fs::set_permissions(&notes, fs::Permissions::from_mode(m)).unwrap();
        may(0);
        if fs::File::open(&notes).is_err() { let r = post("/trash/unreadable", &[n]).await.json(); assert!(why(&r).contains("may not open it") && notes.exists(), "{r}"); }
        may(0o644);
    }
    let off = t.lib.with_extension("off");
    fs::rename(&t.lib, &off).unwrap(); fs::create_dir(&t.lib).unwrap();
    let r = post("/trash/unreadable", &[n]).await.json();
    assert!(why(&r).contains("can’t be reached"), "{r}");
    fs::remove_dir(&t.lib).unwrap(); fs::rename(&off, &t.lib).unwrap();

    // Both go, with the reason. The scene stays without a video, and comes back with it.
    let r = post("/trash/unreadable", &[f, n]).await.json();
    assert_eq!((r["files"].as_array().unwrap().len(), film.exists(), notes.exists()), (2, false, false), "{r}");
    let trash = me.ask("GET", "/trash", None).await.json();
    let of = |i: i64| trash["files"].as_array().unwrap().iter().find(|x| x["id"] == i).unwrap().clone();
    assert_eq!((&of(f)["reason"], &of(f)["last"], &of(n)["reason"], &of(n)["last"], &of(n)["scene"]), (&json!("cut_off"), &json!(true), &json!("unknown"), &json!(false), &Value::Null), "{trash}");
    let scene = of(f)["scene"].as_i64().unwrap();
    assert_eq!((list().await["total"].clone(), me.ask("GET", &format!("/scenes/{scene}"), None).await.status.as_u16()), (json!(0), 200));
    assert_eq!(post("/trash/restore", &[f, n]).await.json()["files"].as_array().unwrap().len(), 2);
    assert_eq!((fs::read(&film).unwrap().len(), notes.exists(), list().await["total"].clone()), (whole.len() / 2, true, json!(2)));

    // For good. What was known about the film stays, ready for when it comes back.
    post("/trash/unreadable", &[f, n]).await;
    assert_eq!(post("/trash/empty", &[f, n]).await.json()["files"].as_array().unwrap().len(), 2);
    assert!(!film.exists() && !notes.exists());
    assert_eq!(me.ask("GET", "/trash", None).await.json()["files"], json!([]));
    assert_eq!((me.ask("GET", &format!("/scenes/{scene}"), None).await.status.as_u16(), t.n(&format!("SELECT count(*) FROM files WHERE id={f} AND missing_since IS NOT NULL")), t.n(&format!("SELECT count(*) FROM files WHERE id={n}"))), (200, 1, 0));
    fs::write(&film, &whole).unwrap();
    scan().await;
    assert_eq!((t.n("SELECT count(*) FROM scenes"), t.n(&format!("SELECT file_id FROM scenes WHERE id={scene}"))), (2, f));
}
