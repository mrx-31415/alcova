//! Vectors of videos: the same fake plugin program as in `plugin_tests`, playing one that makes them.
use crate::plugin_tests::{claim, install, new_worker, run, which};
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
pub(crate) fn vector(name: &str, w: u32) -> Vec<u8> { Sha256::digest(format!("{name} {w}")).iter().take(DIMS).map(|b| b | 1).collect() }
fn file(name: &str, windows: impl Iterator<Item = u32>, spacing: i64) -> Vec<u8> {
    windows.flat_map(|w| [w.to_le_bytes().to_vec(), pts(w, spacing).to_le_bytes().to_vec(), vector(name, w)].concat()).collect()
}
fn said(bytes: &[u8], p: &Value) -> Value { json!({"file": "frames.bin", "count": bytes.len() / (12 + DIMS), "sha256": sha(bytes), "profile": p, "stream": 0, "time_base": [1, 1000]}) }

/// The plugin's part, in a program of its own.
pub(crate) fn plays(input: &Value, settings: &Value, out: &Path) -> Result<Value, String> {
    if input["kind"] == "points" { return exact(input, out) }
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
        "sees" => return sees(video, input, settings["ffmpeg"].as_str().unwrap(), out),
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

/// The vector of a moment says which it was. Its picture begins at the whole second, and after 90 seconds there is none.
fn exact(input: &Value, out: &Path) -> Result<Value, String> {
    let name = Path::new(input["video"].as_str().unwrap()).file_name().unwrap().to_string_lossy().into_owned();
    let (mut bytes, mut items) = (vec![], vec![]);
    for t in input["times"].as_array().unwrap() {
        let us = t["us"].as_i64().unwrap();
        let mut i = json!({"source": "video", "id": t["id"], "us": us, "version": "1"});
        if us > 90_000_000 { i["error"] = json!("no_frame"); } else {
            for (k, v) in [("row", json!(bytes.len() / DIMS)), ("time_base", json!([1, 1000])), ("start_us", json!(0)), ("pts", json!(us / 1_000_000 * 1000))] { i[k] = v; }
            bytes.extend(vector(&name, us as u32));
        }
        items.push(i);
    }
    std::fs::write(out.join("points.bin"), &bytes).unwrap();
    Ok(json!({"points": {"file": "points.bin", "sha256": sha(&bytes), "profile": input["profile"], "count": bytes.len() / DIMS, "items": items}}))
}

/// Really looks: the first picture of each window, made four by four, is its vector.
fn sees(video: &Path, input: &Value, ffmpeg: &str, out: &Path) -> Result<Value, String> {
    let ask = |program: &str, args: &[&str]| std::process::Command::new(program).args(["-v", "error"]).args(args).output().unwrap().stdout;
    let v = video.to_str().unwrap();
    let about: Value = serde_json::from_slice(&ask(&ffmpeg.replace("ffmpeg", "ffprobe"), &["-select_streams", "v:0", "-show_entries", "frame=pts:stream=index,time_base:format=start_time", "-of", "json", v])).unwrap();
    let small = ask(ffmpeg, &["-i", v, "-map", "0:v:0", "-fps_mode", "passthrough", "-vf", "scale=4:4", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"]);
    let (n, d) = about["streams"][0]["time_base"].as_str().unwrap().split_once('/').unwrap();
    let (base, start) = ((n.parse::<i64>().unwrap(), d.parse::<i64>().unwrap()), (about["format"]["start_time"].as_str().unwrap().parse::<f64>().unwrap() * 1e6).round() as i64);
    let (mut bytes, mut next) = (vec![], 0u32);
    for (f, rgb) in about["frames"].as_array().unwrap().iter().zip(small.chunks_exact(48)) {
        let pts = f["pts"].as_i64().unwrap();
        let w = (visual::time_us(pts, base, start) / (input["spacing"].as_i64().unwrap() as i128 * 1_000_000)) as u32;
        if w < next { continue }
        bytes.extend([w.to_le_bytes().to_vec(), pts.to_le_bytes().to_vec(), rgb.iter().map(|b| b.wrapping_sub(128)).collect()].concat());
        next = w + 1;
    }
    std::fs::write(out.join("frames.bin"), &bytes).unwrap();
    Ok(json!({"frames": {"file": "frames.bin", "count": bytes.len() / 60, "sha256": sha(&bytes), "profile": input["profile"], "stream": about["streams"][0]["index"], "time_base": [base.0, base.1], "start_us": start}}))
}

pub(crate) fn manifest(id: &str, weights: char) -> String {
    let p = profile(weights);
    format!("manifest = 1\nid = \"{id}\"\nname = \"Fake eyes\"\nversion = \"0.1.{}\"\nprotocol = 1\ncommand = \"fake\"\nadds = [\"frame-embeddings\"]\nreads = [\"scene.video\"]\npoints = true\n[settings]\nmode = \"\"\nffmpeg = \"\"\n[profile]\nmodel = \"{}\"\nweights = \"{}\"\npreparation = \"{}\"\ndims = {}\n", weights as u32, p.model, p.weights, p.preparation, p.dims)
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
/// Also of those that will be tried again.
fn failures(a: &App) -> Vec<String> { a.db.write(|c| { let v = c.prepare("SELECT error FROM jobs WHERE error IS NOT NULL")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; c.execute("DELETE FROM jobs WHERE kind='plugin'", [])?; Ok(v) }).unwrap() }
fn ask(a: &App, plugin: &str, scene: i64, spacing: i64) { a.db.write(|c| work::add(c, &work::NewJob { kind: "plugin", item: scene, options: visual::options(plugin, spacing, true), priority: 20, delay_s: 0 })).unwrap(); }
fn look(a: &Arc<App>, plugin: &str, scene: i64, spacing: i64) -> Vec<String> { ask(a, plugin, scene, spacing); run(a); failures(a) }
fn name_of(a: &App, scene: i64) -> String { a.db.read(|c| Ok(c.query_row("SELECT f.name FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id=?1", [scene], |r| r.get(0))?)).unwrap() }
/// What is kept is what the plugin made of this video, for the profile with these weights.
fn fits(a: &App, scene: i64, weights: char, spacing: i64) -> i64 {
    let p = count(a, &format!("SELECT id FROM visual_profiles WHERE weights='{}'", weights.to_string().repeat(64)));
    let (id, f) = read(a, scene, p).unwrap().expect("vectors");
    let windows: Vec<u32> = (0..(95 + spacing - 1) as u32 / spacing as u32).collect();
    assert_eq!(f.times, windows.iter().map(|w| (*w, pts(*w, spacing))).collect::<Vec<_>>());
    let name = name_of(a, scene);
    assert_eq!(f.vectors, windows.iter().flat_map(|w| vector(&name, *w)).collect::<Vec<_>>());
    id
}
fn read(a: &App, scene: i64, profile: i64) -> anyhow::Result<Option<(i64, visual::Frames)>> { a.db.read(|c| visual::set_of(c, scene, profile))?.map(|s| Ok((s.id, visual::open(a, &s)?))).transpose() }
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
    assert!(read(&a, 1, 1).unwrap().is_none());
    assert_eq!(look(&a, "eyes", 1, 10), Vec::<String>::new());
    assert!(fits(&a, 1, 'a', 10) > second);
    // Gone for now, such as a disk that is off.
    sql(&a, "UPDATE files SET missing_since=1");
    assert!(read(&a, 3, 1).unwrap().is_none());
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
    assert!(read(&a, 3, 2).unwrap().is_none(), "and nothing of one is taken for the other");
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
    // A full file isn't added to. What little of it is still used moves to the next, and it goes.
    std::fs::OpenOptions::new().write(true).open(segment(1)).unwrap().set_len(64 << 20).unwrap();
    look(&a, "eyes", 1, 5);
    assert_eq!(on_disk(&a, 1).iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["2.vec"]);
    fits(&a, 1, 'a', 5); fits(&a, 3, 'a', 10);
    look(&a, "eyes", 3, 5);
    assert_eq!(on_disk(&a, 1).iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["2.vec"]);
    fits(&a, 3, 'a', 5);
    // A disk that failed: damage is noticed. And a file cut short, as after an old backup: only what isn't there is made again.
    let end = std::fs::metadata(segment(2)).unwrap().len();
    let f = std::fs::OpenOptions::new().write(true).open(segment(2)).unwrap();
    f.set_len(end - 1).unwrap(); f.set_len(end).unwrap();
    assert!(read(&a, 3, 1).err().unwrap().to_string().contains("damaged"));
    f.set_len(end - 1).unwrap();
    std::fs::create_dir_all(a.data.join("visual/99")).unwrap();
    std::fs::create_dir_all(a.data.join("visual/mine")).unwrap();
    visual::tidy(&a).unwrap();
    assert!(read(&a, 3, 1).unwrap().is_none());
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
    assert_eq!(read(&a, 1, 1).unwrap().unwrap().1.times.len(), 100_000);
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

// From a video to a search ------------------------------------------------------------------------

/// Ten seconds of each colour.
fn paint(to: &Path, size: &str, colours: &[&str]) {
    let mut c = std::process::Command::new(which("ffmpeg"));
    c.args(["-v", "error", "-y"]);
    for x in colours { c.args(["-f", "lavfi", "-i", &format!("color={x}:s={size}:r=5:d=10")]); }
    let part = to.with_extension("part");
    assert!(c.args(["-filter_complex", &format!("concat=n={}", colours.len()), "-c:v", "libx264", "-preset", "ultrafast", "-g", "17", "-bf", "2", "-pix_fmt", "yuv420p", "-f", "mpegts"]).arg(&part).status().unwrap().success());
    std::fs::rename(part, to).unwrap();
}
/// Puts a video where a scene's file is, and lets the scan know.
pub(crate) fn place(a: &App, scene: i64, size: &str, colours: &[&str]) {
    let (id, path): (i64, String) = a.db.read(|c| Ok(c.query_row(&format!("SELECT f.id,{} FROM scenes s JOIN files f ON f.id=s.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE s.id=?1", crate::scenes::PATH), [scene], |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap();
    paint(Path::new(&path), size, colours);
    let bytes = std::fs::metadata(&path).unwrap().len() as i64;
    a.db.write(|c| Ok(c.execute("UPDATE files SET size=?2,mtime_ns=mtime_ns+1,duration=?3 WHERE id=?1", rusqlite::params![id, bytes, colours.len() as f64 * 10.0])?)).unwrap();
    a.library_changed(&[scene]).unwrap();
}
async fn get(c: &Client<'_>, path: &str) -> Value { let r = c.ask("GET", path, None).await; assert_eq!(r.status, StatusCode::OK, "{path}: {}", String::from_utf8_lossy(&r.body)); r.json() }
async fn find(c: &Client<'_>, body: Value) -> Value { let r = c.ask("POST", "/visual/search", Some(body)).await; assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body)); r.json() }
fn scenes(r: &Value, query: usize) -> Vec<i64> { r["results"][query]["scenes"].as_array().unwrap().iter().map(|s| s["scene"].as_i64().unwrap()).collect() }
async fn ids(c: &Client<'_>, scene: i64) -> Vec<String> { get(c, &format!("/visual/scenes/{scene}/frames?profile=1")).await["frames"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap().to_string()).collect() }
/// Its size, and the colour in its middle.
async fn shows(c: &Client<'_>, frame: &str, size: &str) -> ((u32, u32), [u8; 3]) {
    let r = c.ask("GET", &format!("/visual/frames/{frame}/picture?size={size}"), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    let p = image::load_from_memory(&r.body).unwrap().to_rgb8();
    (p.dimensions(), p.get_pixel(p.width() / 2, p.height() / 2).0)
}
fn near(a: [u8; 3], b: [u8; 3]) -> bool { a.iter().zip(b).all(|(x, y)| x.abs_diff(y) < 20) }

#[tokio::test]
async fn from_two_videos_to_a_frame_like_another() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    place(&a, 1, "320x180", &["red", "lime", "blue"]);
    place(&a, 3, "360x1600", &["blue", "yellow", "red", "red"]);
    // In a library the second person doesn't see, with what is most like everything.
    place(&a, 5, "320x180", &["red", "lime", "blue", "yellow"]);
    install(&a, "eyes", &manifest("eyes", 'a').replace("dims = 16", "dims = 48"));
    assert_eq!(get(&one, "/visual/profiles").await, json!([]));
    assert_eq!(one.ask("PUT", "/plugins/eyes", Some(json!({"on": true, "settings": {"mode": "sees", "ffmpeg": which("ffmpeg")}}))).await.status, StatusCode::OK);
    // The hidden one first: until there is more, nobody else hears that there is anything.
    assert_eq!(look(&a, "eyes", 5, 10), Vec::<String>::new());
    assert_eq!((get(&one, "/visual/profiles").await[0]["scenes"].clone(), get(&two, "/visual/profiles").await), (json!(1), json!([])));
    let any = |v: Vec<f32>| json!({"profile": 1, "queries": [{"name": "x", "vector": v}]});
    assert_eq!(two.ask("POST", "/visual/search", Some(any(vec![1.0; 48]))).await.status, StatusCode::NOT_FOUND);
    // One here, one on a worker machine that fetches the video.
    assert_eq!(look(&a, "eyes", 1, 10), Vec::<String>::new());
    one.ask("PUT", "/plugins/eyes", Some(json!({"place": "away"}))).await;
    let key = new_worker(&one, "eyes", "Box").await;
    let w = Client::new(&a);
    ask(&a, "eyes", 3, 10);
    let far = async || {
        let job = claim(&w, &key).await;
        let there = tempfile::tempdir().unwrap();
        std::fs::write(there.path().join("video"), w.as_worker(&key, "GET", job["files"]["video"]["url"].as_str().unwrap().trim_start_matches("/api/v1"), None).await.body).unwrap();
        let r = sees(&there.path().join("video"), &job["input"], &which("ffmpeg"), there.path()).unwrap();
        let lease = format!("/work/{}", job["lease"].as_str().unwrap());
        assert_eq!(w.as_worker(&key, "PUT", &format!("{lease}/files/frames.bin"), Some(std::fs::read(there.path().join("frames.bin")).unwrap())).await.status, StatusCode::NO_CONTENT);
        let r = w.as_worker(&key, "POST", &format!("{lease}/result"), Some(r.to_string().into_bytes())).await;
        assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", String::from_utf8_lossy(&r.body));
    };
    far().await;
    let p = get(&two, "/visual/profiles").await;
    assert_eq!((&p[0]["model"], &p[0]["dims"], &p[0]["current"], &p[0]["scenes"], &p[0]["frames"]), (&json!("made-up"), &json!(48), &json!(true), &json!(2), &json!(7)));

    // Its frames, with the time the video gives them, counted from where it starts.
    let f = get(&two, "/visual/scenes/1/frames?profile=1").await;
    assert_eq!((&f["spacing"], &f["missed"]), (&json!(10), &json!([])));
    assert_eq!(f["frames"].as_array().unwrap().iter().map(|x| x["seconds"].as_f64().unwrap()).collect::<Vec<_>>(), [0.0, 10.0, 20.0]);
    let (first, third, hidden) = (ids(&two, 1).await, ids(&two, 3).await, ids(&one, 5).await);
    // Like the red one: the red ones of the other. The second red is ten seconds on, so it only counts when that is enough.
    let red = |more: Value| { let mut q = json!({"profile": 1, "queries": [{"name": "red", "frame": first[0]}]}); q.as_object_mut().unwrap().extend(more.as_object().unwrap().clone()); q };
    let r = find(&two, red(json!({"exclude": [1], "views": 2}))).await;
    assert_eq!((&r["compared"], scenes(&r, 0)), (&json!(1), vec![3]));
    let l = &r["results"][0]["scenes"][0]["frames"];
    assert_eq!((l.as_array().unwrap().len(), &l[0]["id"], &l[0]["seconds"]), (1, &json!(third[2]), &json!(20.0)));
    assert!(l[0]["score"].as_f64().unwrap() > 0.99);
    let r = find(&two, red(json!({"exclude": [1], "views": 3, "apart": 5}))).await;
    assert_eq!(r["results"][0]["scenes"][0]["frames"].as_array().unwrap().iter().map(|x| x["seconds"].as_f64().unwrap()).collect::<Vec<_>>(), [20.0, 30.0, 10.0]);
    // Several at once, a direction of one's own, a part of the video, other conditions, and further down the list.
    let vector = two.ask("POST", "/visual/vectors", Some(json!({"frames": [third[1]]}))).await.json()["vectors"][0].clone();
    let r = find(&two, json!({"profile": 1, "queries": [{"name": "a", "frame": first[2]}, {"name": "b", "vector": vector}]})).await;
    assert_eq!((scenes(&r, 0), &r["results"][1]["name"], &r["results"][1]["scenes"][0]["frames"][0]["id"]), (vec![1, 3], &json!("b"), &json!(third[1])));
    let r = find(&two, red(json!({"scenes": [3], "from": 0, "to": 20}))).await;
    assert!(r["results"][0]["scenes"][0]["frames"][0]["seconds"].as_f64().unwrap() < 20.0);
    assert_eq!(find(&two, red(json!({"from": 25}))).await["compared"], 1);
    assert_eq!(scenes(&find(&two, red(json!({"filter": {"field": "duration", "op": "gt", "value": 35}}))).await, 0), [3]);
    assert_eq!(scenes(&find(&two, red(json!({"offset": 1, "limit": 1}))).await, 0), [3]);
    // What is hidden isn't there: not in lists, counts or as an example, and it takes nobody's place.
    let green = json!({"profile": 1, "queries": [{"name": "green", "frame": first[1]}], "limit": 2});
    assert_eq!(scenes(&find(&one, green.clone()).await, 0), [1, 5], "it is more like it than what the other person sees");
    let r = find(&two, green).await;
    assert_eq!((scenes(&r, 0), &r["compared"]), (vec![1, 3], &json!(2)));
    assert_eq!(scenes(&find(&two, red(json!({"scenes": [5]}))).await, 0), Vec::<i64>::new());
    assert_eq!(two.ask("POST", "/visual/search", Some(json!({"profile": 1, "queries": [{"name": "x", "frame": hidden[0]}]}))).await.status, StatusCode::NOT_FOUND);
    for path in [format!("/visual/frames/{}/picture", hidden[0]), "/visual/scenes/5/frames?profile=1".into(), "/visual/scenes/1/frames?profile=2".into(), format!("/visual/frames/{}/picture", first[0].replace("-0", "-7"))] { assert_eq!(two.ask("GET", &path, None).await.status, StatusCode::NOT_FOUND, "{path}"); }
    let v = two.ask("POST", "/visual/vectors", Some(json!({"frames": [third[2], hidden[0], "7-7", first[0], "x"], "as": "base64"}))).await.json();
    assert_eq!((v["vectors"][0].as_str().unwrap().len(), v["vectors"].as_array().unwrap().iter().map(Value::is_null).collect::<Vec<_>>()), (64, vec![false, true, true, false, true]));
    let v = two.ask("POST", "/visual/vectors", Some(json!({"frames": [hidden[0]]}))).await.json();
    assert_eq!(v, json!({"profile": null, "vectors": [null]}));

    // Exactly the frame, small and large, lying and standing.
    assert_eq!(shows(&two, &first[1], "preview").await.0, (320, 180));
    assert!(near(shows(&two, &first[1], "preview").await.1, [0, 255, 0]));
    assert_eq!((shows(&two, &third[1], "preview").await.0, shows(&two, &third[1], "review").await.0), ((108, 480), (288, 1280)));
    assert!(near(shows(&two, &third[1], "review").await.1, [255, 255, 0]) && near(shows(&two, &third[2], "review").await.1, [255, 0, 0]));
    let r = two.ask("GET", &format!("/visual/frames/{}/picture", first[1]), None).await;
    assert_eq!(r.headers["x-frame-seconds"], "10.000000");

    // A key that only reads can do all of it.
    let key = two.ask("POST", "/me/keys", Some(json!({"name": "studio", "scope": "read"}))).await.json()["key"].as_str().unwrap().to_string();
    for (path, body) in [("/visual/search", red(json!({}))), ("/visual/vectors", json!({"frames": [first[0]]}))] {
        assert_eq!(w.send("POST", &format!("/api/v1{path}"), Some(body.to_string().into_bytes()), &[("authorization", &format!("Bearer {key}")), ("content-type", "application/json")]).await.status, StatusCode::OK, "{path}");
    }
    // Taken out of the library everyone sees: gone at once, also a picture that was just shown.
    sql(&a, "UPDATE roots SET library_id=2 WHERE id=1"); a.names_changed().unwrap();
    assert_eq!(two.ask("GET", &format!("/visual/frames/{}/picture", first[1]), None).await.status, StatusCode::NOT_FOUND);
    sql(&a, "UPDATE roots SET library_id=1 WHERE id=1"); a.names_changed().unwrap();

    // Another video in its place: nothing of the old one is found or shown, and then what is new is.
    place(&a, 3, "320x180", &["yellow", "lime"]);
    assert_eq!(scenes(&find(&two, red(json!({}))).await, 0), [1]);
    assert_eq!(two.ask("GET", &format!("/visual/frames/{}/picture?size=review", third[2]), None).await.status, StatusCode::NOT_FOUND);
    ask(&a, "eyes", 3, 10);
    far().await;
    let new = ids(&two, 3).await;
    assert!(new.len() == 2 && !third.contains(&new[0]));
    let r = find(&two, json!({"profile": 1, "queries": [{"name": "green", "frame": first[1]}], "exclude": [1]})).await;
    assert_eq!(r["results"][0]["scenes"][0]["frames"][0]["id"], json!(new[1]));
    // Rewritten, and the scan hasn't seen it: a frame that isn't in there is none, not one beside it.
    let path = a.db.read(|c| visual::set_of(c, 3, 1)).unwrap().unwrap().path;
    let was = (std::fs::read(&path).unwrap(), std::fs::metadata(&path).unwrap().len() as usize);
    paint(Path::new(&path), "320x180", &["red"]);
    assert_eq!(two.ask("GET", &format!("/visual/frames/{}/picture", new[0]), None).await.code(), "no_frame", "another file");
    // Even one that is as long: its times aren't these.
    let mut other = std::fs::read(&path).unwrap(); other.resize(was.1, 0); std::fs::write(&path, other).unwrap();
    assert_eq!(two.ask("GET", &format!("/visual/frames/{}/picture", new[1]), None).await.code(), "no_frame");
    std::fs::write(&path, was.0).unwrap();
    assert!(near(shows(&two, &new[1], "preview").await.1, [0, 255, 0]), "and it is tried again");
}

#[tokio::test]
async fn a_search_says_what_is_wrong_with_it() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    turn(&one, "eyes", "").await;
    look(&a, "eyes", 1, 10);
    install(&a, "ears", &manifest("ears", 'c'));
    turn(&one, "ears", "").await;
    look(&a, "ears", 1, 10);
    let v = vec![1.0; DIMS];
    let ok = json!({"profile": 1, "queries": [{"name": "a", "vector": v}]});
    find(&one, ok.clone()).await;
    for (key, value, field) in [
        ("queries", json!([]), "queries"), ("queries", json!(vec![json!({"name": "a", "vector": v}); 2]), "queries"), ("queries", json!([{"name": "a"}]), "queries"), ("queries", json!([{"name": "a", "frame": "1-0", "vector": v}]), "queries"),
        ("queries", json!([{"name": "a", "vector": [1.0]}]), "queries"), ("queries", json!([{"name": "a", "vector": vec![0.0; DIMS]}]), "queries"), ("queries", json!([{"name": "a", "frame": "2-0"}]), "queries"),
        ("limit", json!(0), "limit"), ("limit", json!(101), "limit"), ("views", json!(6), "views"), ("apart", json!(-1), "apart"), ("offset", json!(100_001), "offset"),
    ] {
        let mut b = ok.clone(); b[key] = value.clone();
        let r = one.ask("POST", "/visual/search", Some(b)).await;
        assert_eq!((r.status, r.json()["error"]["field"].as_str()), (StatusCode::BAD_REQUEST, Some(field)), "{key} {value}");
    }
    for (f, status) in [(json!(["1-0", "2-0"]), 400), (json!([]), 400), (json!(vec!["1-0"; 1001]), 400), (json!(vec!["1-0"; 1000]), 200)] { assert_eq!(one.ask("POST", "/visual/vectors", Some(json!({"frames": f}))).await.status, status); }
    let mut b = ok.clone(); b["profile"] = json!(9);
    assert_eq!(one.ask("POST", "/visual/search", Some(b)).await.status, StatusCode::NOT_FOUND);
    // After the plugin's model changed, what it made before says so.
    install(&a, "eyes", &manifest("eyes", 'b'));
    let p = get(&one, "/visual/profiles").await;
    assert_eq!((&p[0]["current"], &p[1]["current"]), (&json!(false), &json!(true)));
}

// Many --------------------------------------------------------------------------------------------

async fn index(c: &Client<'_>, more: Value) -> Value {
    let mut b = json!({"plugin": "eyes"}); b.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let r = c.ask("POST", "/visual/indexing", Some(b)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    r.json()
}
fn numbers(r: &Value) -> [i64; 4] { ["queued", "indexed", "without", "far"].map(|k| r[k].as_i64().unwrap()) }
async fn far_off(c: &Client<'_>) -> Value { get(c, "/visual/indexing").await[0].clone() }
/// Everything that rests is due.
fn later(a: &App) { sql(a, "UPDATE jobs SET run_after=0") }

#[tokio::test]
async fn many_scenes_are_gone_through_and_stopped_and_gone_on_with() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    sql(&a, "UPDATE files SET duration=95 WHERE id IN (4,5)");
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    assert_eq!(get(&one, "/visual/indexing").await, json!([]));
    assert_eq!(one.ask("POST", "/visual/indexing", Some(json!({"plugin": "eyes", "scenes": [1]}))).await.json()["error"]["field"], "plugin");
    turn(&one, "eyes", "").await;
    for (m, p, b) in [("GET", "/visual/indexing", None), ("POST", "/visual/indexing", Some(json!({"plugin": "eyes", "scenes": [1]}))), ("DELETE", "/visual/indexing?plugin=eyes", None)] { assert_eq!(two.ask(m, p, b).await.status, StatusCode::FORBIDDEN); }
    for bad in [json!({"plugin": "../eyes", "scenes": [1]}), json!({"plugin": "eyes", "scenes": [1], "spacing": 0}), json!({"plugin": "eyes", "scenes": [1], "spacing": 601})] { assert_eq!(one.ask("POST", "/visual/indexing", Some(bad)).await.status, StatusCode::BAD_REQUEST); }

    // Only counting starts nothing. Ten frames of 28 bytes for each video, and the second has none.
    let all = json!({"scenes": [4, 1, 2, 3, 5, 1]});
    let mut asked = all.clone(); asked["count"] = json!(true);
    let r = index(&one, asked).await;
    assert_eq!((numbers(&r), &r["bytes"], &r["now"]["left"]), ([4, 0, 1, 0], &json!(4 * 280), &json!(0)));
    // The first two, then the next two: those that wait are passed over.
    let mut some = all.clone(); some["limit"] = json!(2);
    assert_eq!(numbers(&index(&one, some.clone()).await)[0], 2);
    assert_eq!(index(&one, some).await["now"]["left"], 4);
    // It is the last thing to do, and nothing begins while someone watches.
    a.plays.lock().unwrap().insert((1, 1), crate::serve::Play { watched: 0.0, counted: false, at: std::time::Instant::now() });
    run(&a);
    let s = far_off(&one).await;
    assert_eq!((&s["left"], &s["playing"], &s["name"]), (&json!(4), &json!(true), &json!("Fake eyes")));
    a.plays.lock().unwrap().clear();
    // One done, then stopped.
    assert!(work::one(&a, "plugin"));
    let r = one.ask("DELETE", "/visual/indexing?plugin=eyes", None).await.json();
    assert_eq!((&r["left"], count(&a, "SELECT count(*) FROM visual_sets")), (&json!(0), 1));
    run(&a);
    assert_eq!(count(&a, "SELECT count(*) FROM visual_sets"), 1);
    fits(&a, 4, 'a', 10);
    // Going on passes over what is there.
    assert_eq!(numbers(&index(&one, all.clone()).await), [3, 1, 1, 0]);
    run(&a);
    assert_eq!(numbers(&index(&one, all).await), [0, 4, 1, 0]);
    assert_eq!(numbers(&index(&one, json!({"query": {}})).await), [0, 4, 1, 0], "also what a question finds");
    // Another spacing makes them again, and leaves nothing of the first way in the queue.
    index(&one, json!({"scenes": [1, 3], "spacing": 5})).await;
    index(&one, json!({"scenes": [1, 3], "spacing": 7})).await;
    assert_eq!(count(&a, "SELECT count(*) FROM jobs"), 2);
    run(&a);
    fits(&a, 1, 'a', 7);

    // Someone who can edit, and doesn't see the hidden library, neither hears of it nor stops it.
    sql(&a, "UPDATE people SET can_edit=1");
    index(&one, json!({"scenes": [1, 5], "spacing": 9})).await;
    assert_eq!(far_off(&two).await["left"], 1);
    assert_eq!(two.ask("POST", "/visual/indexing", Some(json!({"plugin": "eyes", "scenes": [5]}))).await.status, StatusCode::NOT_FOUND);
    two.ask("DELETE", "/visual/indexing?plugin=eyes", None).await;
    assert_eq!(far_off(&one).await["left"], 1);
}

#[tokio::test]
async fn a_whole_library_can_be_asked_for() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 5200);
    sql(&a, "UPDATE files SET duration=95");
    install(&a, "eyes", &manifest("eyes", 'a'));
    let one = Client::signed_in(&a, "One").await;
    turn(&one, "eyes", "").await;
    assert_eq!(numbers(&index(&one, json!({"query": {}, "count": true})).await)[0], 5200);
    assert_eq!(numbers(&index(&one, json!({"query": {}, "limit": 7})).await)[0], 7);
}

#[tokio::test]
async fn it_tries_again_and_rests_when_nothing_works() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    sql(&a, "UPDATE files SET duration=95");
    let one = Client::signed_in(&a, "One").await;
    turn(&one, "eyes", "absent").await;
    index(&one, json!({"scenes": [1, 3]})).await;
    // Each three times, and then it is said to have failed. After five in a row it waits a while.
    run(&a);
    let s = far_off(&one).await;
    assert_eq!((&s["left"], &s["failed"]), (&json!(2), &json!(0)));
    assert!(s["error"].as_str().unwrap().contains("isn't there") && s["rests_until"].as_i64().unwrap() <= crate::db::now() + 60, "{s}");
    later(&a); run(&a);
    index(&one, json!({"scenes": [2, 4, 5]})).await;
    sql(&a, "UPDATE jobs SET run_after=unixepoch()+20 WHERE item IN (4,5)");
    later(&a);
    a.visual.failed.lock().unwrap().insert("eyes".into(), 4);
    assert!(work::one(&a, "plugin"));
    let s = far_off(&one).await;
    assert!(s["rests_until"].as_i64().unwrap() > crate::db::now() + 600, "{s}");
    run(&a);
    assert_eq!(count(&a, "SELECT max(attempts) FROM jobs WHERE item IN (2,4,5)"), 0, "nothing is tried meanwhile");
    // The tries come to an end.
    for _ in 0..4 { later(&a); run(&a); }
    let s = far_off(&one).await;
    assert_eq!((&s["left"], &s["failed"], &s["rests_until"]), (&json!(0), &json!(5), &Value::Null));
    // It was put right: asking again takes those too, at once.
    turn(&one, "eyes", "").await;
    assert_eq!(numbers(&index(&one, json!({"scenes": [1, 2, 3, 4, 5]})).await)[0], 5);
    run(&a);
    let s = far_off(&one).await;
    assert_eq!((&s["left"], &s["failed"], &s["error"]), (&json!(0), &json!(0), &Value::Null));
    assert_eq!(count(&a, "SELECT count(*) FROM visual_sets"), 5);

    // Room is kept for everything else.
    index(&one, json!({"scenes": [1], "spacing": 5})).await;
    a.visual.spare.store(u64::MAX / 2, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(one.ask("POST", "/visual/indexing", Some(json!({"plugin": "eyes", "scenes": [3], "spacing": 5}))).await.json()["error"]["field"], "scenes");
    run(&a);
    assert!(far_off(&one).await["error"].as_str().unwrap().contains("room"));
}

#[tokio::test]
async fn a_video_is_only_copied_to_a_machine_when_that_was_said() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    sql(&a, "UPDATE files SET duration=95 WHERE id=5");
    let one = Client::signed_in(&a, "One").await;
    turn(&one, "eyes", "").await;
    let key = new_worker(&one, "eyes", "Box").await;
    let w = Client::new(&a);
    one.ask("PUT", "/plugins/eyes", Some(json!({"place": "away"}))).await;
    assert_eq!(numbers(&index(&one, json!({"scenes": [1, 3, 5]})).await), [0, 0, 0, 3]);
    let r = index(&one, json!({"scenes": [1, 3], "copy": true, "count": true})).await;
    assert_eq!((numbers(&r), &r["copied"]), ([2, 0, 0, 0], &json!(count(&a, "SELECT sum(size) FROM files WHERE id IN (1,3)"))));
    // It reads the folder of the first library only.
    let here: String = a.db.read(|c| Ok(c.query_row("SELECT path FROM roots WHERE id=1", [], |r| r.get(0))?)).unwrap();
    std::fs::write(a.data.join("workers.toml"), format!("[Box.folders]\n{} = \"/there\"\n", json!(here))).unwrap();
    let r = index(&one, json!({"scenes": [5, 1, 3]})).await;
    assert_eq!((numbers(&r), &r["copied"]), ([2, 0, 0, 1], &json!(0)));
    // One that is put first and that it can't read is passed over.
    a.db.write(|c| work::add(c, &work::NewJob { kind: "plugin", item: 5, options: visual::options("eyes", 10, false), priority: 90, delay_s: 0 })).unwrap();
    let job = claim(&w, &key).await;
    assert!(job["files"]["video"]["at"]["path"].as_str().unwrap().starts_with("/there/"), "{job}");
    // It doesn't find it there after all: then it isn't given, and the machine has to say so.
    let r = w.as_worker(&key, "GET", job["files"]["video"]["url"].as_str().unwrap().trim_start_matches("/api/v1"), None).await;
    assert_eq!((r.status, r.code().as_str()), (StatusCode::CONFLICT, "not_copied"));
    // Once it said it hasn't the folder, it isn't asked.
    w.as_worker(&key, "POST", "/work/hello", Some(json!({"system": {"os": "linux", "arch": "x86_64", "cpus": 4}, "state": "", "folders": {"/there": false}}).to_string().into_bytes())).await;
    assert_eq!(a.machines.lock().unwrap().values().next().unwrap().folders["/there"], false);
    assert_eq!(numbers(&index(&one, json!({"scenes": [3]})).await), [0, 0, 0, 1]);
    // Where the server may do it too, it does those itself.
    sql(&a, "DELETE FROM job_leases; DELETE FROM jobs");
    one.ask("PUT", "/plugins/eyes", Some(json!({"place": "either"}))).await;
    assert_eq!(numbers(&index(&one, json!({"scenes": [5]})).await), [1, 0, 0, 0]);
    run(&a);
    fits(&a, 5, 'a', 10);
}

#[tokio::test]
async fn holes_are_closed_and_one_model_can_be_deleted() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    sql(&a, "UPDATE files SET duration=95 WHERE id=4");
    let one = Client::signed_in(&a, "One").await;
    turn(&one, "eyes", "").await;
    for s in [1, 3, 4] { look(&a, "eyes", s, 10); }
    for s in [1, 3] { look(&a, "eyes", s, 5); }
    // Two of five are of no use. A file that is still added to is left alone.
    let full = on_disk(&a, 1);
    visual::compact(&a, 1, 1).unwrap();
    assert_eq!(on_disk(&a, 1), full);
    let before = a.db.read(|c| visual::set_of(c, 1, 1)).unwrap().unwrap();
    let ids: Vec<i64> = [1, 3, 4].map(|s| a.db.read(|c| visual::set_of(c, s, 1)).unwrap().unwrap().id).to_vec();
    std::fs::write(a.data.join("visual/1/2.vec"), "").unwrap();
    visual::compact(&a, 1, 2).unwrap();
    // 19 frames twice, and ten.
    assert_eq!(on_disk(&a, 1), [("2.vec".to_string(), 48 * 28)]);
    assert_eq!([fits(&a, 1, 'a', 5), fits(&a, 3, 'a', 5), fits(&a, 4, 'a', 10)].to_vec(), ids, "under the same numbers");
    assert_eq!(visual::load(&a, &before).unwrap().vectors.len(), 19 * DIMS, "also for who asked before they moved");
    // Damaged ones aren't taken along, and are made again when asked for.
    let mut b = std::fs::read(a.data.join("visual/1/2.vec")).unwrap(); b[400] ^= 1; std::fs::write(a.data.join("visual/1/2.vec"), b).unwrap();
    let bad = [1, 3, 4].into_iter().find(|s| read(&a, *s, 1).is_err()).unwrap();
    assert!(read(&a, bad, 1).unwrap().is_none());
    assert_eq!(numbers(&index(&one, json!({"scenes": [bad]})).await)[0], 1);
    run(&a);

    // The old model goes, and the new one stays.
    install(&a, "eyes", &manifest("eyes", 'b'));
    look(&a, "eyes", 1, 10);
    sql(&a, "UPDATE people SET can_edit=1");
    assert_eq!(Client::signed_in(&a, "Two").await.ask("DELETE", "/visual/profiles/1", None).await.status, StatusCode::FORBIDDEN);
    assert_eq!(one.ask("DELETE", "/visual/profiles/1", None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(one.ask("DELETE", "/visual/profiles/1", None).await.status, StatusCode::NOT_FOUND);
    assert!(!a.data.join("visual/1").exists());
    fits(&a, 1, 'b', 10);
}

#[tokio::test]
async fn the_quick_way_finds_the_same() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 40);
    sql(&a, "UPDATE files SET duration=95; DELETE FROM jobs");
    install(&a, "eyes", &manifest("eyes", 'a'));
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    turn(&one, "eyes", "").await;
    index(&one, json!({"scenes": (1..=30).collect::<Vec<_>>(), "spacing": 20})).await;
    run(&a);
    // The first file is full from here on, and the rest goes into the next. That one has no codes.
    std::fs::write(a.data.join("visual/1/2.vec"), "").unwrap();
    index(&one, json!({"scenes": (31..=40).collect::<Vec<_>>(), "spacing": 20})).await;
    run(&a);
    a.visual.few.store(1, std::sync::atomic::Ordering::Relaxed);
    // One that both see.
    let first = scenes(&find(&two, json!({"profile": 1, "queries": [{"name": "x", "vector": vec![1.0; DIMS]}], "limit": 1})).await, 0)[0];
    let frame = json!(ids(&two, first).await[2]);
    let same = async |c: &Client<'_>, more: Value| {
        let mut b = json!({"profile": 1, "queries": [{"name": "a", "frame": frame}, {"name": "b", "vector": (0..DIMS).map(|i| (i as f32 - 6.0).sin()).collect::<Vec<_>>()}], "limit": 15, "views": 2, "apart": 20});
        b.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let quick = find(c, b.clone()).await;
        b["exact"] = json!(true);
        let all = find(c, b).await;
        assert_eq!((&quick["exact"], &all["exact"]), (&json!(false), &json!(true)));
        assert_eq!(quick["results"], all["results"], "{more}");
        assert!(!scenes(&all, 0).is_empty());
        all
    };
    let r = same(&one, json!({})).await;
    assert_eq!(scenes(&r, 0)[0], first);
    assert!(a.data.join("visual/1/1.codes").exists() && !a.data.join("visual/1/2.codes").exists());
    let (mine, all) = (same(&two, json!({"limit": 100})).await, same(&one, json!({"limit": 100})).await);
    assert!(mine["compared"].as_i64() < all["compared"].as_i64() && scenes(&mine, 0).len() < scenes(&all, 0).len(), "nor does it find what is hidden");
    same(&one, json!({"from": 30, "to": 70})).await;
    same(&one, json!({"offset": 20, "exclude": [first]})).await;
    // Codes are only a help: cut short or deleted they are made again.
    let codes = a.data.join("visual/1/1.codes");
    let whole = std::fs::read(&codes).unwrap();
    std::fs::write(&codes, &whole[..9]).unwrap();
    same(&one, json!({})).await;
    assert_eq!(std::fs::read(&codes).unwrap(), whole);
    // Or before anyone searches, and those that are there are left alone.
    std::fs::remove_file(&codes).unwrap();
    crate::visual_fast::prepare(&a, 1, DIMS).unwrap();
    assert_eq!(std::fs::read(&codes).unwrap(), whole);
    let at = std::fs::metadata(&codes).unwrap().modified().unwrap();
    crate::visual_fast::prepare(&a, 1, DIMS).unwrap();
    assert_eq!(std::fs::metadata(&codes).unwrap().modified().unwrap(), at);
    std::fs::remove_file(a.data.join("visual/1/average")).unwrap();
    same(&one, json!({})).await;
    // Vectors that move take theirs along.
    index(&one, json!({"scenes": (1..=20).collect::<Vec<_>>(), "spacing": 30})).await;
    run(&a);
    same(&one, json!({})).await;
    std::fs::write(a.data.join("visual/1/3.vec"), "").unwrap();
    visual::compact(&a, 1, 3).unwrap();
    assert!(!codes.exists() && !a.data.join("visual/1/1.vec").exists());
    same(&one, json!({})).await;
}
