//! Covers and photos of a connected Stash, `fixtures/stash_fake.py`: shown from its folder without a copy, fetched when
//! that can't be read, and kept when Alcova moves for good. Also stopping a copy, and what happens after one.
use crate::stash_copy_tests::{fake, fake_backing_up, fresh, stash_with_everything};
use crate::tests::Client;
use crate::{App, stash, work};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A Stash with one picture in its folder, for a scene and a performer: a real one, so it can be made small.
struct Made { _t: tempfile::TempDir, dir: PathBuf, database: PathBuf, blobs: PathBuf, hash: String }
fn made() -> Made {
    use md5::Digest;
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().to_path_buf();
    let o = stash_with_everything(&dir);
    let mut b = std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(64, 48).write_to(&mut b, image::ImageFormat::Png).unwrap();
    let b = b.into_inner();
    let hash: String = md5::Md5::digest(&b).iter().map(|x| format!("{x:02x}")).collect();
    let blobs = o.pictures.unwrap();
    let file = crate::stash_pictures::in_blobs(&blobs, &hash);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, b).unwrap();
    let c = rusqlite::Connection::open(&o.database).unwrap();
    c.execute("INSERT INTO blobs VALUES(?1,NULL)", [&hash]).unwrap();
    c.execute("UPDATE performers SET image_blob=?1", [&hash]).unwrap();
    c.execute("UPDATE scenes SET cover_blob=?1", [&hash]).unwrap();
    c.execute("DELETE FROM blobs WHERE blob IS NULL AND checksum<>?1", [&hash]).unwrap();
    Made { _t: t, dir, database: o.database, blobs, hash }
}
async fn start(one: &Client<'_>, m: &Made, at: &str, more: Value) -> Value {
    assert_eq!(one.ask("PUT", "/stash", Some(json!({"address": at, "key": "made-up-key"}))).await.status, 200);
    let mut b = json!({"folders": [{"stash": "/data", "here": m.dir.join("videos").display().to_string()}], "library": "Stash"});
    b.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let r = one.ask("POST", "/stash/copy", Some(b)).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    r.json()
}
fn own(a: &App, m: &Made) -> bool { stash::picture(&a.folders.path("pictures"), &m.hash).is_file() }
fn count(a: &App, sql: &str) -> i64 { a.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap() }
fn files(d: &Path) -> usize { std::fs::read_dir(d).map_or(0, |l| l.flatten().map(|e| if e.path().is_dir() { files(&e.path()) } else { 1 }).sum()) }

#[tokio::test(flavor = "multi_thread")]
async fn pictures_are_shown_from_stashs_folder_and_kept_when_moving_for_good() {
    let m = made();
    let f = fake(&m.database, Some(&m.blobs), "made-up-key");
    let a = fresh(&m.dir.join("app"));
    let one = Client::signed_in(&a, "One").await;
    assert_eq!(one.ask("PUT", "/stash", Some(json!({"address": f.at, "key": "made-up-key"}))).await.status, 200);
    // The right folder is told from another by pictures Stash has now; the folder it is in will do too.
    let look = async |folder: &Path| one.ask("POST", "/stash/pictures", Some(json!({"folder": folder.display().to_string()}))).await.json();
    std::fs::create_dir_all(m.dir.join("other/ab/cd")).unwrap();
    let (right, inside, wrong) = (look(&m.blobs).await, look(&m.dir).await, look(&m.dir.join("other")).await);
    assert_eq!((&right["apart"], &right["folder"], &right["in_stash"]), (&json!(true), &json!(m.blobs.display().to_string()), &json!("/blobs")), "{right}");
    assert_eq!(inside["folder"], right["folder"]);
    assert_eq!((&wrong["folder"], &wrong["found"]), (&Value::Null, &json!(0)), "{wrong}");

    let before = files(&m.blobs);
    start(&one, &m, &f.at, json!({"pictures": m.blobs.display().to_string(), "then": "follow", "every_minutes": 30})).await;
    work::finish_kind(&a, "stash");
    let s = one.ask("GET", "/stash", None).await.json();
    assert_eq!((&s["copy"]["state"], &s["sync"]["every_minutes"], &s["sync"]["on"], &s["sync"]["send"]["on"]), (&json!("done"), &json!(30), &json!(true), &json!(false)), "{s}");
    assert_eq!((&s["own"]["there"], &s["own"]["own"], &s["own"]["waiting"]), (&json!(true), &json!(false), &json!(0)), "{s}");
    assert!(!own(&a, &m), "nothing is copied");
    let picture = format!("/pictures/{}?w=480", m.hash);
    let r = one.ask("GET", &picture, None).await;
    assert_eq!(r.status, 200);
    assert_eq!(&r.body[8..12], b"WEBP");
    // A sync doesn't ask for them either.
    assert_eq!(one.ask("POST", "/stash/sync", None).await.status, 200);
    work::finish_kind(&a, "stash");
    assert!(!own(&a, &m));

    // While that folder can't be read, moving for good stops, and nothing ends.
    let look = one.ask("GET", "/stash/leave", None).await.json();
    assert_eq!((&look["pictures"], look["picture_bytes"].as_u64().unwrap() > 0), (&json!(1), true), "{look}");
    std::fs::rename(&m.blobs, m.dir.join("away")).unwrap();
    one.ask("POST", "/stash/leave", Some(json!({"files": true}))).await;
    work::finish_kind(&a, "stash");
    let s = one.ask("GET", "/stash", None).await.json();
    assert!(s["leaving"]["error"].as_str().unwrap().contains("Is its disk on?") && s["left"].is_null(), "{s}");
    std::fs::rename(m.dir.join("away"), &m.blobs).unwrap();
    one.ask("POST", "/stash/leave", Some(json!({"files": false}))).await;
    work::finish_kind(&a, "stash");
    assert!(one.ask("GET", "/stash", None).await.json()["left"].is_object());
    assert!(own(&a, &m), "covers and photos always come along");
    assert_eq!(files(&m.blobs), before, "Stash's folder is only read");
    std::fs::remove_dir_all(&m.blobs).unwrap();
    std::fs::remove_dir_all(a.folders.path("cache/pictures")).unwrap();
    assert_eq!(one.ask("GET", &picture, None).await.status, 200, "Alcova doesn't need Stash's folder any more");
}

#[tokio::test(flavor = "multi_thread")]
async fn pictures_are_fetched_after_the_copy_when_there_is_no_folder_and_copied_when_asked() {
    let m = made();
    let f = fake(&m.database, Some(&m.blobs), "made-up-key");
    let a = fresh(&m.dir.join("app"));
    let one = Client::signed_in(&a, "One").await;
    start(&one, &m, &f.at, json!({"then": "both"})).await;
    // The library is there before its pictures are.
    assert!(work::once(&a, "stash").unwrap());
    let s = one.ask("GET", "/stash", None).await.json();
    assert_eq!((&s["copy"]["state"], &s["own"]["waiting"], &s["own"]["folder"], &s["sync"]["send"]["on"]), (&json!("done"), &json!(1), &Value::Null, &json!(true)), "{s}");
    assert!(!own(&a, &m));
    work::finish_kind(&a, "stash");
    assert!(own(&a, &m));
    assert_eq!(count(&a, "SELECT count(*) FROM pictures WHERE bytes IS NULL"), 0);

    // With the folder, but someone wants copies.
    let b = fresh(&m.dir.join("second"));
    let one = Client::signed_in(&b, "One").await;
    start(&one, &m, &f.at, json!({"pictures": m.blobs.display().to_string(), "own_pictures": true})).await;
    assert!(work::once(&b, "stash").unwrap());
    assert!(!own(&b, &m), "the library comes first");
    work::finish_kind(&b, "stash");
    assert!(own(&b, &m));

    // On its own from the start: the connection ends by itself, with everything here.
    let c = fresh(&m.dir.join("third"));
    let one = Client::signed_in(&c, "One").await;
    start(&one, &m, &f.at, json!({"then": "move"})).await;
    work::finish_kind(&c, "stash");
    let s = one.ask("GET", "/stash", None).await.json();
    assert!(s["left"].is_object() && s["has_key"] == json!(false), "{s}");
    assert!(own(&c, &m));

    // Into a library that has scenes, sending is only turned on after its dry run.
    std::fs::create_dir_all(m.dir.join("fourth")).unwrap();
    let two = crate::tests::library(&m.dir.join("fourth"), 20);
    let one = Client::signed_in(&two, "One").await;
    assert_eq!(one.ask("PUT", "/stash", Some(json!({"address": f.at, "key": "made-up-key"}))).await.status, 200);
    let r = one.ask("POST", "/stash/copy", Some(json!({"folders": [], "library": "Stash", "then": "both"}))).await;
    assert_eq!(r.json()["error"]["field"], "then");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_can_be_stopped_while_stash_makes_its_backup() {
    let m = made();
    let f = fake_backing_up(&m.database, Some(&m.blobs), "made-up-key", "slow");
    let a: Arc<App> = fresh(&m.dir.join("app"));
    let one = Client::signed_in(&a, "One").await;
    // One that waits just goes.
    start(&one, &m, &f.at, json!({})).await;
    assert_eq!(one.ask("DELETE", "/stash/copy", None).await.status, 204);
    assert_eq!((one.ask("GET", "/stash", None).await.json()["copy"].clone(), count(&a, "SELECT count(*) FROM jobs")), (Value::Null, 0));
    // One that runs stops long before Stash answers.
    start(&one, &m, &f.at, json!({})).await;
    let b = a.clone();
    let run = std::thread::spawn(move || work::once(&b, "stash").unwrap());
    let began = Instant::now();
    let phase = loop {
        let s = one.ask("GET", "/stash", None).await.json();
        if s["copy"]["phase"] == "backing up" { break s; }
        assert!(began.elapsed() < Duration::from_secs(20), "{s}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!(phase["copy"]["since"].as_i64().unwrap() > 0, "since when it waits is told");
    let asked = Instant::now();
    assert_eq!(one.ask("DELETE", "/stash/copy", None).await.status, 204);
    tokio::task::spawn_blocking(move || run.join().unwrap()).await.unwrap();
    assert!(asked.elapsed() < Duration::from_secs(10), "it doesn't wait for Stash");
    let s = one.ask("GET", "/stash", None).await.json();
    assert_eq!((&s["copy"], &s["copied"], &s["address"]), (&Value::Null, &Value::Null, &json!(f.at)), "{s}");
    assert_eq!(count(&a, "SELECT (SELECT count(*) FROM scenes)+(SELECT count(*) FROM jobs)"), 0);
    assert_eq!(files(&a.data.join("archive")), 0, "nothing of it is left");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_stash_skips_is_not_new_here() {
    let m = made();
    let f = fake(&m.database, Some(&m.blobs), "made-up-key");
    let a = fresh(&m.dir.join("app"));
    let one = Client::signed_in(&a, "One").await;
    let videos = m.dir.join("videos");
    for p in ["extra~Orig.MP4", "private/hidden.mp4", "a/private/shown.mp4", "really new.mp4"] { let p = videos.join(p); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, p_bytes()).unwrap(); }
    start(&one, &m, &f.at, json!({"pictures": m.blobs.display().to_string()})).await;
    work::finish_kind(&a, "stash");
    assert_eq!(one.ask("GET", "/stash", None).await.json()["copy"]["state"], "done");
    let set = one.ask("GET", "/settings", None).await.json();
    assert_eq!((&set["skip"], &set["skip_patterns"]), (&json!("*~Orig.mp4, *~Orig.mkv"), &json!(["^/data/private/", "^/stash/private/"])), "names where they say the same; one it can't read is left out");
    assert_eq!(one.ask("PATCH", "/settings", Some(json!({"skip_patterns": ["(?!no)thing"]}))).await.status, 400);
    let o = crate::scan::Options { mode: crate::scan::Mode::Full, path: None, skip: crate::scan::skips(set["skip"].as_str().unwrap()), force: true, settle_s: 0,
        patterns: crate::scan::Patterns { all: set["skip_patterns"].as_array().unwrap().iter().filter_map(|p| crate::scan::pattern(p.as_str().unwrap())).collect(), named: vec![(videos.display().to_string(), "/data".into())] } };
    crate::scan::run(&a.db, &o, &|_, _| {}).unwrap();
    let here = |n: &str| count(&a, &format!("SELECT count(*) FROM files WHERE name='{n}'"));
    assert_eq!((here("extra~Orig.MP4"), here("hidden.mp4"), here("shown.mp4"), here("really new.mp4")), (0, 0, 1, 1), "by Stash's own names for its folders");
}
#[test]
fn a_pattern_becomes_names_only_if_they_say_the_same() {
    let names = |p: &str| crate::scan::as_names(p).map(|n| n.join(", "));
    for (p, n) in [(r"~Orig.(?:mp4|avi)$", "*~Orig.mp4, *~Orig.avi"), (".part$", "*.part"), (r"-sample\.mp4$", "*-sample.mp4"), (r"^.*\.(ts|m2ts)$", "*.ts, *.m2ts"), ("sample", "*sample*"), ("/private/", "private"), (r"/\.trash", ".trash*"), (r"/Thumbs\.db$", "Thumbs.db"), (".*trailer.*", "*trailer*")] {
        assert_eq!(names(p).as_deref(), Some(n), "{p}");
    }
    for p in ["^/data/private/", "a/b", "a.b", "a+", r"\d+", "[ab]", "a|b", "$", "", ".*", "/", "(a|b)?c", "a,b", r"a\*b", "((a)b)", "a{2}", "x $", "foo.*bar", r"\bsample\b", "(a|b", "(?i)a", "/$"] {
        assert_eq!(names(p), None, "{p}");
    }
    // Whatever it says, the names leave out what the pattern does.
    let left = |p: &str, name: &str| crate::scan::skips(&names(p).unwrap()).iter().any(|r| r.is_match(name));
    for (p, name) in [(r"~Orig.(?:mp4|avi)$", "One~ORIG.avi"), (r"~Orig.(?:mp4|avi)$", "One.avi"), ("sample", "A Sample.mp4"), (".part$", "one.mp4.part"), (".part$", "party.mp4")] {
        assert_eq!(left(p, name), crate::scan::pattern(p).unwrap().is_match(&format!("/data/{name}")), "{p} {name}");
    }
}
fn p_bytes() -> &'static [u8] { b"not really a video" }

#[tokio::test(flavor = "multi_thread")]
async fn what_stash_made_is_used_and_only_the_rest_is_made() {
    let m = made();
    let f = fake(&m.database, Some(&m.blobs), "made-up-key");
    let a = fresh(&m.dir.join("app"));
    let one = Client::signed_in(&a, "One").await;
    assert_eq!(one.ask("PUT", "/stash", Some(json!({"address": f.at, "key": "made-up-key"}))).await.status, 200);
    // One scene has everything, with a hash as Stash names them.
    let c = rusqlite::Connection::open(&m.database).unwrap();
    let hash = "0123456789abcdef";
    c.execute_batch(&format!("DELETE FROM files_fingerprints; INSERT INTO files_fingerprints VALUES(2,'oshash','{hash}'),(2,'phash',-2),(3,'oshash','fedcba9876543210'),(3,'phash',-3); DELETE FROM scene_markers_tags; DELETE FROM scene_markers; UPDATE scenes SET cover_blob='{}' WHERE id=1;", m.hash)).unwrap();
    let look = async |b: Value| one.ask("POST", "/stash/pictures", Some(b)).await.json();
    let none = look(json!({"folder": m.blobs.display().to_string()})).await;
    assert_eq!((&none["generated"], &none["generated_in_stash"]), (&Value::Null, &json!("/generated")), "{none}");
    let g = m.blobs.parent().unwrap().join("generated");
    for (d, f) in [("screenshots", format!("{hash}.mp4")), ("vtt", format!("{hash}_sprite.jpg"))] { std::fs::create_dir_all(g.join(d)).unwrap(); std::fs::write(g.join(d).join(f), "x").unwrap(); }
    // Beside the pictures it is found by itself; the folder it is in will do too, and another one won't.
    for b in [json!({"folder": m.blobs.display().to_string()}), json!({"generated": m.dir.display().to_string()}), json!({"generated": g.display().to_string()})] {
        assert_eq!(look(b.clone()).await["generated"], json!(g.display().to_string()), "{b}");
    }
    assert_eq!(look(json!({"generated": m.blobs.display().to_string()})).await["generated"], Value::Null);

    start(&one, &m, &f.at, json!({"pictures": m.blobs.display().to_string(), "generated": g.display().to_string()})).await;
    work::finish_kind(&a, "stash");
    let s = one.ask("GET", "/stash", None).await.json();
    assert_eq!((&s["copy"]["state"], &s["generated"]), (&json!("done"), &json!(g.display().to_string())), "{s}");
    let scene = |h: &str| count(&a, &format!("SELECT s.id FROM scenes s JOIN fingerprints p ON p.file_id=s.file_id AND p.type='oshash' AND p.value='{h}'"));
    let queued = |i: i64| count(&a, &format!("SELECT count(*) FROM jobs WHERE kind='pictures' AND item={i}"));
    assert_eq!((queued(scene(hash)), queued(scene("fedcba9876543210"))), (0, 1), "only what is missing is made");
    assert!(crate::scenes::sprite_file(&a, hash).unwrap().starts_with(&g));
    // Stash names what it makes of a moment by the whole second. It counts for one that starts in between if it came from Stash and is alone there.
    std::fs::create_dir_all(g.join("markers").join(hash)).unwrap();
    for f in ["12.jpg", "12.mp4", "20.jpg", "20.mp4", "30.jpg", "30.mp4"] { std::fs::write(g.join("markers").join(hash).join(f), "x").unwrap(); }
    let s1 = scene(hash);
    a.db.write(|c| Ok(c.execute_batch(&format!("INSERT INTO markers(id,scene_id,seconds,created_at) VALUES(801,{s1},12.4,1),(802,{s1},20.4,1),(803,{s1},30.2,1),(804,{s1},30.7,1);
        INSERT INTO stash_links(stash,kind,stash_id,item) SELECT DISTINCT stash,'moment',m.id,m.id FROM stash_links, markers m WHERE m.id IN (801,803,804)"))?)).unwrap();
    let lacks: Vec<f64> = a.db.read(|c| crate::moments::lacking(&a, c, s1, hash)).unwrap().iter().filter(|m| m.picture.is_some() && m.clip.is_some()).map(|m| m.at).collect();
    assert_eq!(lacks, [20.4, 30.2, 30.7], "one made here, and two in the same second, get their own");
    let picture = |i: i64| crate::moments::files_of(&a, &rusqlite::Connection::open(a.data.join("alcova.db")).unwrap(), s1, hash, [12.4, 20.4][i as usize]).0;
    assert!(picture(0).is_some_and(|p| p.ends_with("12.jpg")) && picture(1).is_none());
    // The same after a restart, when nothing was listed yet.
    drop(one);
    let dir = a.data.clone();
    drop(a);
    let a = App::open(&dir, Default::default(), false).unwrap();
    assert_eq!(a.generated(), Some(g));
    assert!(crate::scenes::preview_file(&a, hash).is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_read_ahead_is_used_by_a_copy_with_the_same_choices_only() {
    let m = made();
    let f = fake(&m.database, Some(&m.blobs), "made-up-key");
    let a = fresh(&m.dir.join("app"));
    let one = Client::signed_in(&a, "One").await;
    assert_eq!(one.ask("PUT", "/stash", Some(json!({"address": f.at, "key": "made-up-key"}))).await.status, 200);
    let archive = a.folders.path("archive");
    let with = |here: &str| json!({"folders": [{"stash": "/data", "here": here}], "pictures": m.blobs.display().to_string()});
    let videos = m.dir.join("videos").display().to_string();
    let jobs = || count(&a, "SELECT count(*) FROM jobs WHERE kind='stash'");
    // Asked twice it is read once, and nothing of it is in the library.
    for _ in 0..2 { assert_eq!(one.ask("POST", "/stash/read", Some(with(&videos))).await.status, 204); }
    assert_eq!(jobs(), 1);
    work::finish_kind(&a, "stash");
    assert_eq!(one.ask("POST", "/stash/read", Some(with(&videos))).await.status, 204);
    assert_eq!((jobs(), count(&a, "SELECT count(*) FROM scenes"), files(&archive) > 1), (0, 0, true));
    assert_eq!(one.ask("GET", "/stash", None).await.json()["copy"], Value::Null, "no copy was asked for");
    // Another folder: what was read before is thrown away, and so is all of it when the copy is called off.
    assert_eq!(one.ask("POST", "/stash/read", Some(with("/somewhere"))).await.status, 204);
    assert_eq!((jobs(), files(&archive)), (1, 0));
    work::finish_kind(&a, "stash");
    assert_eq!(one.ask("DELETE", "/stash/copy", None).await.status, 204);
    assert_eq!((jobs(), files(&archive)), (0, 0));

    // The copy adds what was read, though Stash can't be reached any more, and only what is kept stays.
    assert_eq!(one.ask("POST", "/stash/read", Some(with(&videos))).await.status, 204);
    work::finish_kind(&a, "stash");
    let mut b = with(&videos);
    b.as_object_mut().unwrap().extend(json!({"library": "Stash"}).as_object().unwrap().clone());
    let read = std::fs::read_dir(&archive).unwrap().flatten().find(|e| e.file_name().to_string_lossy().ends_with(".sqlite")).unwrap().file_name();
    assert_eq!(one.ask("POST", "/stash/copy", Some(b)).await.status, 200);
    assert!(work::once(&a, "stash").unwrap());
    let s = one.ask("GET", "/stash", None).await.json();
    assert_eq!((&s["copy"]["state"], &s["copy"]["route"], &s["then"]), (&json!("done"), &json!("download"), &Value::Null), "{s}");
    assert!(count(&a, "SELECT count(*) FROM scenes") > 0);
    assert_eq!(std::fs::read_dir(&archive).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>(), [read], "the same reading");

    // What happens next is chosen afterwards, more than once if someone goes back.
    let then = async |t: &str| one.ask("PUT", "/stash/then", Some(json!({"then": t, "every_minutes": 30}))).await;
    let s = then("both").await.json();
    assert_eq!((&s["then"], &s["sync"]["send"]["on"], &s["sync"]["every_minutes"]), (&json!("both"), &json!(true), &json!(30)), "{s}");
    let s = then("follow").await.json();
    assert_eq!((&s["sync"]["on"], &s["sync"]["send"]["on"]), (&json!(true), &json!(false)), "{s}");
    assert!(!own(&a, &m));
    assert_eq!(then("move").await.status, 200);
    assert_ne!(then("follow").await.status, 200, "not while it moves");
    work::finish_kind(&a, "stash");
    let s = one.ask("GET", "/stash", None).await.json();
    assert!(s["left"].is_object() && own(&a, &m), "{s}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_choice_made_before_the_copy_is_done_is_kept_and_a_server_that_stopped_leaves_nothing() {
    let m = made();
    let f = fake(&m.database, Some(&m.blobs), "made-up-key");
    let a = fresh(&m.dir.join("app"));
    let one = Client::signed_in(&a, "One").await;
    start(&one, &m, &f.at, json!({"pictures": m.blobs.display().to_string()})).await;
    assert_eq!(one.ask("PUT", "/stash/then", Some(json!({"then": "both"}))).await.status, 200);
    assert_eq!(one.ask("GET", "/stash", None).await.json()["copy"]["state"], "waiting", "it changes nothing yet");
    let archive = a.folders.path("archive");
    std::fs::create_dir_all(&archive).unwrap();
    for n in ["stash-5.alcova.part", "stash-5.alcova.part-wal", "stash-5.sqlite", "stash-4.sqlite"] { std::fs::write(archive.join(n), "x").unwrap(); }
    crate::stash_copy::tidy(&a).unwrap();
    assert_eq!(std::fs::read_dir(&archive).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>(), ["stash-4.sqlite"], "an older copy's record stays");
    work::finish_kind(&a, "stash");
    let s = one.ask("GET", "/stash", None).await.json();
    assert_eq!((&s["copy"]["state"], &s["sync"]["send"]["on"]), (&json!("done"), &json!(true)), "{s}");
}

#[tokio::test(flavor = "multi_thread")]
async fn reading_ahead_that_fails_leaves_it_to_the_copy_to_say_so() {
    let m = made();
    let f = fake(&m.database, Some(&m.blobs), "made-up-key");
    let a = fresh(&m.dir.join("app"));
    let one = Client::signed_in(&a, "One").await;
    assert_eq!(one.ask("PUT", "/stash", Some(json!({"address": f.at, "key": "made-up-key"}))).await.status, 200);
    let b = json!({"folders": [{"stash": "/data", "here": m.dir.join("videos").display().to_string()}]});
    crate::services::set_stash_key(&a, Some("another")).unwrap();
    assert_eq!(one.ask("POST", "/stash/read", Some(b.clone())).await.status, 204);
    work::finish_kind(&a, "stash");
    assert_eq!((&one.ask("GET", "/stash", None).await.json()["copy"], count(&a, "SELECT count(*) FROM jobs WHERE kind='stash'")), (&Value::Null, 0));
    // While it is read for a copy that was asked for, the copy says how far that is; calling it off ends both.
    crate::services::set_stash_key(&a, Some("made-up-key")).unwrap();
    assert_eq!(one.ask("POST", "/stash/read", Some(b.clone())).await.status, 204);
    let mut c = b;
    c["library"] = json!("Stash");
    assert_eq!(one.ask("POST", "/stash/copy", Some(c)).await.json()["copy"]["state"], "waiting");
    assert_eq!(one.ask("DELETE", "/stash/copy", None).await.status, 204);
    work::finish_kind(&a, "stash");
    assert_eq!((count(&a, "SELECT count(*) FROM scenes"), files(&a.folders.path("archive"))), (0, 0));
    for (b, why) in [(json!({"then": "both", "every_minutes": 1}), "too often")] { assert_ne!(one.ask("PUT", "/stash/then", Some(b)).await.status, 200, "{why}"); }
    // With scenes that didn't come from Stash, sending needs its dry run first.
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO scenes(title,created_at,updated_at) VALUES('Mine',1,1)")?)).unwrap();
    assert_ne!(one.ask("PUT", "/stash/then", Some(json!({"then": "both"}))).await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn stash_s_keys_for_databases_are_tried_and_kept_in_its_order_and_never_told() {
    let m = made();
    let f = fake(&m.database, Some(&m.blobs), "made-up-key");
    let a = fresh(&m.dir.join("app"));
    let one = Client::signed_in(&a, "One").await;
    assert_ne!(one.ask("GET", "/stash/services", None).await.status, 200, "no Stash yet");
    let ((_, first), (_, second)) = (crate::lookup_tests::made_up(false).await, crate::lookup_tests::made_up(false).await);
    let at = |h: &str| format!("{h}/graphql");
    let of = |name: &str, at: &str, key: &str| json!({"name": name, "endpoint": at, "api_key": key});
    let boxes = json!([of("Two", &at(&second), "good-key"), of("One", &at(&first), "good-key"), of("StashDB", "http://127.0.0.1:1/graphql", "good-key"), of("Old", "http://example.com/graphql", "secret-key"), of("Empty", "https://example.com/graphql", "")]);
    ureq::post(format!("http://{}/_control", f.at.trim_start_matches("http://"))).send_json(json!({"boxes": boxes})).unwrap();
    assert_eq!(one.ask("PUT", "/stash", Some(json!({"address": f.at, "key": "made-up-key"}))).await.status, 200);
    one.ask("PUT", "/services", Some(json!({"endpoint": at(&first), "key": "good-key"}))).await;
    let r = one.ask("GET", "/stash/services", None).await;
    assert!(!String::from_utf8_lossy(&r.body).contains("key\":\"") && !String::from_utf8_lossy(&r.body).contains("good-key"));
    let all = r.json();
    assert_eq!(all.as_array().unwrap().iter().map(|s| (s["name"].as_str().unwrap(), s["here"].as_bool().unwrap())).collect::<Vec<_>>(), [("Two", false), ("One", true), ("StashDB", false), ("Old", false)]);
    // Only those asked for, and one that doesn't work leaves the others.
    let every: Vec<Value> = all.as_array().unwrap().iter().map(|s| s["endpoint"].clone()).collect();
    let got = one.ask("POST", "/stash/services", Some(json!({"endpoints": every}))).await.json();
    let errors: Vec<bool> = got.as_array().unwrap().iter().map(|g| g["error"].is_null()).collect();
    assert_eq!(errors, [true, false, false], "{got}");
    assert!(!got.to_string().contains("secret-key"));
    let kept: Vec<String> = crate::services::clients(&a).unwrap().into_iter().map(|c| c.endpoint).collect();
    assert_eq!(kept, [at(&first), at(&second)], "what was here already stays first");
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_asked_for_details_before_the_setup_asked_what_to_do_with_them() {
    let t = tempfile::tempdir().unwrap();
    let a = fresh(t.path());
    let one = Client::signed_in(&a, "One").await;
    let (_, host) = crate::lookup_tests::made_up(false).await;
    a.db.write(|c| { crate::db::set_setting(c, "setup_step", &Some("arrivals"))?; crate::guide::tell(&a.work, c) }).unwrap();
    assert_eq!(one.ask("PUT", "/services", Some(json!({"endpoint": format!("{host}/graphql"), "key": "good-key"}))).await.status, 200);
    a.db.write(|c| { c.execute("INSERT INTO scenes(id,created_at,updated_at) VALUES(901,0,0),(902,0,0)", [])?; crate::lookup::found_new(c, 901, work::NewFiles::Auto)?; crate::lookup::found_new(c, 902, work::NewFiles::Auto) }).unwrap();
    let at = || a.db.read(|c| Ok(c.query_row("SELECT group_concat(state||fill),(SELECT count(*) FROM jobs WHERE kind='lookup') FROM new_scenes", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?)).unwrap();
    assert_eq!(one.ask("PUT", "/server/setup", Some(json!({"step": "details"}))).await.status, 204);
    assert!(!work::once(&a, "lookup").unwrap());
    assert_eq!(at(), ("asked1,asked1".into(), 1));
    assert_eq!(one.ask("PATCH", "/settings", Some(json!({"new_files": "ask"}))).await.status, 200);
    assert_eq!(one.ask("PUT", "/server/setup", Some(json!({"step": "files"}))).await.status, 204);
    assert_eq!(at().0, "asked0,asked0", "looked up, and then a person decides");
    assert!(work::once(&a, "lookup").unwrap());
}
