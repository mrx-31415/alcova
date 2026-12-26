//! Vectors of videos: the same fake plugin program as in `plugin_tests`, playing one that makes them.
use crate::plugin_tests::{claim, failures, install, new_worker, run};
use crate::tests::{Client, library};
use crate::visual::{self, Missed, Profile, Said};
use crate::{App, plugins, work};
use axum::http::StatusCode;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::Arc;

const DIMS: usize = 16;
fn profile(weights: char) -> Profile { Profile { model: "made-up".into(), weights: weights.to_string().repeat(64), preparation: "whole, 224".into(), dims: DIMS } }
fn sha(b: &[u8]) -> String { Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect() }
/// Where a frame is within its window, in a stream of a thousand steps a second.
fn pts(w: u32, spacing: i64) -> i64 { w as i64 * spacing * 1000 + 40 }
fn vector(name: &str, w: u32) -> Vec<u8> { Sha256::digest(format!("{name} {w}")).iter().take(DIMS).map(|b| b | 1).collect() }
fn file(name: &str, windows: impl Iterator<Item = u32>, spacing: i64) -> Vec<u8> {
    windows.flat_map(|w| [w.to_le_bytes().to_vec(), pts(w, spacing).to_le_bytes().to_vec(), vector(name, w)].concat()).collect()
}
fn said(bytes: &[u8], p: &Value) -> Value { json!({"file": "frames.bin", "count": bytes.len() / (12 + DIMS), "sha256": sha(bytes), "profile": p, "stream": 0, "time_base": [1, 1000]}) }

/// The plugin's part, in a program of its own.
pub(crate) fn plays(input: &Value, settings: &Value, out: &Path) -> Result<Value, String> {
    let keys: Vec<&String> = input.as_object().map(|o| o.keys().collect()).unwrap_or_default();
    if keys != ["kind", "length", "out", "profile", "spacing", "store", "video"] { return Err(format!("unexpected input {keys:?}")) }
    let video = Path::new(input["video"].as_str().unwrap_or(""));
    if !video.is_file() { return Err("can't read the video".into()) }
    let name = video.file_name().unwrap().to_string_lossy();
    let spacing = input["spacing"].as_i64().unwrap();
    let windows = (input["length"].as_f64().unwrap() / spacing as f64).ceil() as u32;
    let bytes = file(&name, 0..windows, spacing);
    let mut frames = said(&bytes, &input["profile"]);
    match settings["mode"].as_str().unwrap_or_default() {
        // A machine that still has the version before.
        "old" => frames["profile"]["weights"] = json!("0".repeat(64)),
        "escape" => frames["file"] = json!("../frames.bin"),
        "absent" => return Ok(json!({"frames": frames})),
        "large" => { std::fs::File::create(out.join("frames.bin")).unwrap().set_len(visual::MOST_BYTES + 1).unwrap(); return Ok(json!({"frames": frames})) }
        _ => {}
    }
    std::fs::write(out.join("frames.bin"), bytes).unwrap();
    Ok(json!({"frames": frames}))
}

fn manifest(id: &str, weights: char) -> String {
    let p = profile(weights);
    format!("manifest = 1\nid = \"{id}\"\nname = \"Fake eyes\"\nversion = \"0.1.{}\"\nprotocol = 1\ncommand = \"fake\"\nadds = [\"frame-embeddings\"]\nreads = [\"scene.video\"]\n[settings]\nmode = \"\"\n[profile]\nmodel = \"{}\"\nweights = \"{}\"\npreparation = \"{}\"\ndims = {}\n", weights as u32, p.model, p.weights, p.preparation, p.dims)
}
/// Scenes 1 and 3 last 95 seconds and have a file each.
async fn setup(t: &Path) -> Arc<App> {
    let a = library(t, 5);
    sql(&a, "UPDATE files SET duration=95 WHERE id IN (1,3); UPDATE files SET duration=NULL WHERE id=2; DELETE FROM jobs");
    install(&a, "eyes", &manifest("eyes", 'a'));
    a
}
fn sql(a: &App, q: &str) { a.db.write(|c| Ok(c.execute_batch(q)?)).unwrap() }
fn count(a: &App, q: &str) -> i64 { a.db.read(|c| Ok(c.query_row(q, [], |r| r.get(0))?)).unwrap() }
async fn turn(c: &Client<'_>, id: &str, mode: &str) {
    let r = c.ask("PUT", &format!("/plugins/{id}"), Some(json!({"on": true, "settings": {"mode": mode}}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
}
fn ask(a: &App, plugin: &str, scene: i64, spacing: i64) { a.db.write(|c| work::add(c, &work::NewJob { kind: "plugin", item: scene, options: visual::options(plugin, spacing), priority: 20, delay_s: 0 })).unwrap(); }
fn look(a: &Arc<App>, plugin: &str, scene: i64, spacing: i64) -> Vec<String> { ask(a, plugin, scene, spacing); run(a); failures(a) }
fn name_of(a: &App, scene: i64) -> String { a.db.read(|c| Ok(c.query_row("SELECT f.name FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id=?1", [scene], |r| r.get(0))?)).unwrap() }
/// What is kept is what the plugin made of this video, for the profile with these weights.
fn fits(a: &App, scene: i64, weights: char, spacing: i64) -> i64 {
    let p = count(a, &format!("SELECT id FROM visual_profiles WHERE weights='{}'", weights.to_string().repeat(64)));
    let (id, f) = visual::read(a, scene, p).unwrap().expect("vectors");
    let windows: Vec<u32> = (0..(95 + spacing - 1) as u32 / spacing as u32).collect();
    assert_eq!(f.times, windows.iter().map(|w| (*w, pts(*w, spacing))).collect::<Vec<_>>());
    let name = name_of(a, scene);
    assert_eq!(f.vectors, windows.iter().flat_map(|w| vector(&name, *w)).collect::<Vec<_>>());
    id
}
fn on_disk(a: &App, profile: i64) -> Vec<(String, u64)> {
    let mut l: Vec<(String, u64)> = std::fs::read_dir(a.data.join(format!("visual/{profile}"))).into_iter().flatten().flatten().map(|e| (e.file_name().to_string_lossy().into(), e.metadata().unwrap().len())).collect();
    l.sort();
    l
}

#[test]
fn a_plugin_that_makes_vectors_says_of_which_model() {
    let ok = manifest("eyes", 'a');
    assert_eq!(plugins::parse_manifest(&ok).unwrap().profile, Some(profile('a')));
    let with = |from: &str, to: &str| plugins::parse_manifest(&ok.replace(from, to)).unwrap_err();
    assert_eq!(with("scene.video", "performer.photo"), "To add frame-embeddings it has to ask to read scene.video");
    assert!(with("\"frame-embeddings\"", "\"moments\"").contains("no other has one"));
    assert!(plugins::parse_manifest(ok.split("[profile]").next().unwrap()).unwrap_err().contains("which profile"));
    assert!(with("dims = 16", "dims = 8").contains("16 to 4096"));
    assert!(with(&"a".repeat(64), &"A".repeat(64)).contains("SHA-256"));
    assert!(with("whole, 224", "").contains("preparation"));
    assert!(with("dims = 16", "dims = 16\nsize = 2").contains("unknown field"));
}

#[test]
fn what_a_plugin_may_hand_over() {
    let p = profile('a');
    let all = file("v", 0..10, 10);
    let say = |b: &[u8]| serde_json::from_value::<Said>(said(b, &json!(p))).unwrap();
    let try_ = |s: &Said, b: &[u8]| visual::check(s, b, &p, 95.0, 10).map(|f| f.times.len()).map_err(|e| e.to_string());
    assert_eq!(try_(&say(&all), &all), Ok(10));
    // Windows it has nothing for are named, each once.
    let some = [file("v", 0..3, 10), file("v", 5..9, 10)].concat();
    let missed = |l: &[(u32, u32)]| Said { missed: l.iter().map(|(from, to)| Missed { from: *from, to: *to, why: "no picture".into() }).collect(), ..say(&some) };
    assert_eq!(try_(&missed(&[(3, 4), (9, 9)]), &some), Ok(7));
    let no = |s: &Said, b: &[u8], why: &str| { let e = try_(s, b).unwrap_err(); assert!(e.contains(why), "{e}, not {why}") };
    no(&missed(&[(3, 4)]), &some, "what became of window 9");
    no(&missed(&[(3, 5), (9, 9)]), &some, "window 5 twice");
    no(&missed(&[(3, 4), (9, 10)]), &some, "the video has 10");
    no(&missed(&[(4, 3), (9, 9)]), &some, "missed windows 4 to 3");
    no(&Said { missed: vec![Missed { from: 9, to: 9, why: "a\nb".into() }], ..say(&all) }, &all, "one line");
    no(&Said { count: 9, ..say(&all) }, &all, "isn't 9 frames");
    no(&Said { count: usize::MAX, ..say(&all) }, &all, "isn't");
    no(&say(&[]), &[], "no frame");
    no(&Said { sha256: sha(b"other"), ..say(&all) }, &all, "hash differs");
    no(&Said { profile: profile('b'), ..say(&all) }, &all, "other weights");
    no(&Said { time_base: (1, 0), ..say(&all) }, &all, "time base");
    // The same steps read as 90,000 a second are other times.
    no(&Said { time_base: (1, 90_000), ..say(&all) }, &all, "isn't in window 1");
    no(&Said { start_us: 60_000, ..say(&all) }, &all, "isn't in window 0");
    let swapped = [file("v", 1..2, 10), file("v", 0..1, 10), file("v", 2..10, 10)].concat();
    no(&say(&swapped), &swapped, "in order");
    let beyond = file("v", 0..11, 10);
    no(&say(&beyond), &beyond, "speaks of window 10");
    let mut zeros = all.clone(); zeros[12..12 + DIMS].fill(0);
    no(&say(&zeros), &zeros, "all zeros");
    // Times are counted from the start of the file, and a plugin that rounds to a thousandth is fine.
    assert_eq!(try_(&Said { start_us: 41_000, ..say(&all) }, &all), Ok(10));
    assert_eq!(visual::time_us(-90, (1, 90_000), 500), -1500);
    let short = file("v", 0..1, 10);
    assert!(visual::check(&say(&short), &short, &p, 0.5, 10).is_ok(), "a video shorter than a window has one");
}

#[tokio::test]
async fn vectors_are_kept_for_the_video_they_are_of() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    turn(&one, "eyes", "").await;
    assert_eq!(look(&a, "eyes", 1, 10), Vec::<String>::new());
    assert_eq!(look(&a, "eyes", 3, 10), Vec::<String>::new());
    let (first, _) = (fits(&a, 1, 'a', 10), fits(&a, 3, 'a', 10));
    let size = on_disk(&a, 1);
    assert_eq!(size.len(), 1);
    // Asked again, or with another setting, there is nothing to do: the vectors would be the same.
    turn(&one, "eyes", "absent").await;
    assert_eq!(look(&a, "eyes", 1, 10), Vec::<String>::new());
    assert_eq!((fits(&a, 1, 'a', 10), on_disk(&a, 1)), (first, size.clone()));
    // What doesn't work leaves the old ones and no bytes.
    for (mode, why) in [("absent", "isn't there"), ("escape", "no file in its folder"), ("large", "more than"), ("old", "other weights")] {
        turn(&one, "eyes", mode).await;
        let f = look(&a, "eyes", 1, 5);
        assert!(f.len() == 1 && f[0].contains(why), "{mode}: {f:?}");
        assert_eq!((fits(&a, 1, 'a', 10), on_disk(&a, 1)), (first, size.clone()), "{mode}");
    }
    assert!(look(&a, "eyes", 2, 10)[0].contains("no video"));
    assert!(look(&a, "eyes", 1, 0)[0].contains("1 to 600"));
    // Looked at more closely: the new ones take their place, under a number of their own.
    turn(&one, "eyes", "").await;
    assert_eq!(look(&a, "eyes", 1, 5), Vec::<String>::new());
    let second = fits(&a, 1, 'a', 5);
    assert!(second > first);
    // Another file in its place: they are gone at once, and don't come back under their old number.
    sql(&a, "UPDATE files SET size=size+1 WHERE id=(SELECT file_id FROM scenes WHERE id=1)");
    assert!(visual::read(&a, 1, 1).unwrap().is_none());
    assert_eq!(look(&a, "eyes", 1, 10), Vec::<String>::new());
    assert!(fits(&a, 1, 'a', 10) > second);
    // Gone for now, such as a disk that is off.
    sql(&a, "UPDATE files SET missing_since=1");
    assert!(visual::read(&a, 3, 1).unwrap().is_none());
    sql(&a, "UPDATE files SET missing_since=NULL");
    fits(&a, 3, 'a', 10);
}

#[tokio::test]
async fn a_new_model_goes_beside_the_old_one() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    turn(&one, "eyes", "").await;
    look(&a, "eyes", 1, 10); look(&a, "eyes", 3, 10);
    let old = fits(&a, 1, 'a', 10);
    // The plugin's next version has other weights: what the old ones saw stays as it is until everything is made again.
    install(&a, "eyes", &manifest("eyes", 'b'));
    assert_eq!(look(&a, "eyes", 1, 10), Vec::<String>::new());
    assert_eq!(fits(&a, 1, 'a', 10), old);
    assert_ne!(fits(&a, 1, 'b', 10), old);
    assert!(visual::read(&a, 3, 2).unwrap().is_none(), "and nothing of one is taken for the other");
    // Another plugin with a model of its own may be on as well.
    install(&a, "ears", &manifest("ears", 'c'));
    turn(&one, "ears", "").await;
    assert_eq!(look(&a, "ears", 1, 10), Vec::<String>::new());
    fits(&a, 1, 'c', 10);
    let l = one.ask("GET", "/plugins", None).await.json();
    assert_eq!((&l[1]["id"], &l[1]["media"]), (&json!("eyes"), &json!(3)));
    assert_eq!(l[1]["media_bytes"].as_i64().unwrap(), count(&a, "SELECT sum(bytes) FROM visual_sets WHERE profile_id<3"));
    // Freeing its space takes everything it made, and nothing of the other.
    assert_eq!(one.ask("DELETE", "/plugins/eyes/media", None).await.status, StatusCode::OK);
    assert_eq!((count(&a, "SELECT count(*) FROM visual_profiles"), on_disk(&a, 1).len() + on_disk(&a, 2).len(), on_disk(&a, 3).len()), (1, 0, 1));
    fits(&a, 1, 'c', 10);
    one.ask("PUT", "/plugins/ears", Some(json!({"on": false}))).await;
    fits(&a, 1, 'c', 10);
    assert_eq!(one.ask("DELETE", "/plugins/ears", None).await.status, StatusCode::NO_CONTENT);
    assert_eq!((count(&a, "SELECT count(*) FROM visual_sets"), on_disk(&a, 3).len()), (0, 0));
}

#[tokio::test]
async fn whatever_stopped_it_nothing_half_done_counts() {
    use std::io::Write;
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    turn(&one, "eyes", "").await;
    look(&a, "eyes", 1, 10);
    let segment = |n: i64| a.data.join(format!("visual/1/{n}.vec"));
    // Stopped after some bytes and before the row: they are passed over.
    std::fs::OpenOptions::new().append(true).open(segment(1)).unwrap().write_all(b"half").unwrap();
    visual::tidy(&a).unwrap();
    look(&a, "eyes", 3, 10);
    fits(&a, 1, 'a', 10); fits(&a, 3, 'a', 10);
    // A full file isn't added to, and goes once nothing in it is used.
    std::fs::OpenOptions::new().write(true).open(segment(1)).unwrap().set_len(64 << 20).unwrap();
    look(&a, "eyes", 1, 5);
    assert_eq!(on_disk(&a, 1).iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["1.vec", "2.vec"]);
    fits(&a, 1, 'a', 5); fits(&a, 3, 'a', 10);
    look(&a, "eyes", 3, 5);
    assert_eq!(on_disk(&a, 1).iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["2.vec"]);
    fits(&a, 3, 'a', 5);
    // A disk that failed: damage is noticed. And a file cut short, as after an old backup: only what isn't there is made again.
    let end = std::fs::metadata(segment(2)).unwrap().len();
    let f = std::fs::OpenOptions::new().write(true).open(segment(2)).unwrap();
    f.set_len(end - 1).unwrap(); f.set_len(end).unwrap();
    assert!(visual::read(&a, 3, 1).err().unwrap().to_string().contains("damaged"));
    f.set_len(end - 1).unwrap();
    std::fs::create_dir_all(a.data.join("visual/99")).unwrap();
    std::fs::create_dir_all(a.data.join("visual/mine")).unwrap();
    visual::tidy(&a).unwrap();
    assert!(visual::read(&a, 3, 1).unwrap().is_none());
    fits(&a, 1, 'a', 5);
    assert_eq!((a.data.join("visual/99").exists(), a.data.join("visual/mine").exists()), (false, true), "only its own folders go");
    assert_eq!(look(&a, "eyes", 3, 5), Vec::<String>::new());
    fits(&a, 3, 'a', 5);
}

#[cfg(unix)]
#[tokio::test]
async fn a_disk_that_is_away_is_not_one_without_vectors() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    turn(&one, "eyes", "").await;
    look(&a, "eyes", 1, 10);
    // Kept on a larger disk, which isn't there when Alcova starts.
    let (here, there) = (a.data.join("visual"), t.path().join("disk"));
    std::fs::rename(&here, &there).unwrap();
    std::os::unix::fs::symlink(&there, &here).unwrap();
    std::fs::rename(&there, t.path().join("away")).unwrap();
    assert!(visual::tidy(&a).unwrap_err().to_string().contains("can't be read"));
    std::fs::rename(t.path().join("away"), &there).unwrap();
    visual::tidy(&a).unwrap();
    fits(&a, 1, 'a', 10);
}

#[tokio::test]
async fn a_worker_elsewhere_hands_over_a_large_file() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    // A picture every second of ten hours is far more than a request usually takes.
    sql(&a, "UPDATE files SET duration=100000 WHERE id=1");
    one.ask("PUT", "/plugins/eyes", Some(json!({"place": "away"}))).await;
    turn(&one, "eyes", "").await;
    let key = new_worker(&one, "eyes", "Box").await;
    let w = Client::new(&a);
    ask(&a, "eyes", 1, 1);
    let job = claim(&w, &key).await;
    assert_eq!((&job["kind"], &job["input"]["spacing"], &job["input"]["profile"], &job["most_bytes"]), (&json!("frame-embeddings"), &json!(1), &json!(profile('a')), &json!(visual::MOST_BYTES)));
    assert_eq!(job["input"].as_object().unwrap().len(), 4, "nothing else about the video");
    let lease = format!("/work/{}", job["lease"].as_str().unwrap());
    let bytes = file("far", 0..100_000, 1);
    assert!(bytes.len() > 2 << 20);
    assert_eq!(w.as_worker("wrong", "PUT", &format!("{lease}/files/frames.bin"), Some(bytes.clone())).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(w.as_worker(&key, "PUT", &format!("{lease}/files/frames.bin"), Some(bytes.clone())).await.status, StatusCode::NO_CONTENT);
    let result = json!({"frames": said(&bytes, &job["input"]["profile"])}).to_string().into_bytes();
    let r = w.as_worker(&key, "POST", &format!("{lease}/result"), Some(result.clone())).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(visual::read(&a, 1, 1).unwrap().unwrap().1.times.len(), 100_000);
    // Handed over a second time, it is too late and nothing doubles.
    assert_eq!(w.as_worker(&key, "POST", &format!("{lease}/result"), Some(result)).await.status, StatusCode::GONE);
    assert_eq!(count(&a, "SELECT count(*) FROM visual_sets"), 1);
    // Replaced while the machine had it: what it says is about another video.
    ask(&a, "eyes", 3, 10);
    let job = claim(&w, &key).await;
    let lease = format!("/work/{}", job["lease"].as_str().unwrap());
    sql(&a, "UPDATE files SET mtime_ns=mtime_ns+1 WHERE id=(SELECT file_id FROM scenes WHERE id=3)");
    let bytes = file("late", 0..10, 10);
    w.as_worker(&key, "PUT", &format!("{lease}/files/frames.bin"), Some(bytes.clone())).await;
    w.as_worker(&key, "POST", &format!("{lease}/result"), Some(json!({"frames": said(&bytes, &job["input"]["profile"])}).to_string().into_bytes())).await;
    assert!(failures(&a)[0].contains("The file changed"));
    assert_eq!(count(&a, "SELECT count(*) FROM visual_sets"), 1);
    // Too much ends the job.
    ask(&a, "eyes", 3, 10);
    let job = claim(&w, &key).await;
    let r = w.as_worker(&key, "PUT", &format!("/work/{}/files/frames.bin", job["lease"].as_str().unwrap()), Some(vec![1; visual::MOST_BYTES as usize + 1])).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(failures(&a)[0].contains("more than 32768 KB"));
}
