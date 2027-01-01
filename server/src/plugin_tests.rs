//! Worker plugins and the clips they make: a fake plugin, played by a test, makes clips with ffmpeg in every good and
//! bad shape, and misbehaves on request.
use crate::media::ClipFacts;
use crate::plugins::{self, Permissions, parse_manifest};
use crate::tests::{Client, library};
use crate::{App, work};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Plays the plugin when a test needs one: see `plugins::command`. It gets no environment, so the test passes the
/// path of ffmpeg as a setting. A file `startup` in its folder makes it start wrongly.
#[test]
#[ignore = "started by the plugin tests"]
fn fake_portrait_plugin() {
    use std::io::{BufRead, Write};
    let say = |v: &str| { let mut o = std::io::stdout().lock(); let _ = writeln!(o, "{v}"); let _ = o.flush(); };
    // The test harness prints a line of its own first, which the worker must ignore: it isn't ready yet.
    match std::fs::read_to_string("startup").unwrap_or_default().trim() {
        "protocol-2" => say(r#"{"type":"ready","protocol":2}"#),
        "silent" => std::thread::sleep(std::time::Duration::from_secs(30)),
        "early-exit" => { eprintln!("the model file is missing"); std::process::exit(2) }
        "chatter" => say(r#"{"type":"progress","job":"x","done":0.1}"#),
        _ => say(r#"{"type":"ready","protocol":1}"#),
    }
    // Its own reader, so a job can look for a cancel without waiting for one.
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || { for l in std::io::stdin().lock().lines().map_while(Result::ok) { if tx.send(l).is_err() { break } } });
    while let Ok(line) = rx.recv() {
        let m: Value = serde_json::from_str(&line).unwrap_or_default();
        if m["type"] != "start" { continue }
        let job = m["job"].as_str().unwrap_or_default().to_string();
        let (input, settings) = (&m["input"], &m["settings"]);
        let mode = settings["mode"].as_str().unwrap_or("good").to_string();
        let ffmpeg = settings["ffmpeg"].as_str().unwrap_or("ffmpeg").to_string();
        let out = PathBuf::from(input["out"].as_str().unwrap_or("."));
        let store = PathBuf::from(input["store"].as_str().unwrap_or("."));
        let hash = input["photo_hash"].as_str().unwrap_or("none").to_string();
        let result = |media: Value| json!({"type": "result", "job": job, "media": media}).to_string();
        let error = |message: &str| json!({"type": "error", "job": job, "message": message}).to_string();
        // Notes what it hears, and gives the next job time to be announced.
        if mode == "listens" {
            let note = |m: &Value| { let mut f = std::fs::OpenOptions::new().create(true).append(true).open(store.join("heard")).unwrap(); let _ = writeln!(f, "{m}"); };
            note(&m);
            if let Ok(l) = rx.recv_timeout(std::time::Duration::from_millis(800)) { note(&serde_json::from_str(&l).unwrap()); }
            say(&result(Value::Null));
            continue
        }
        // Asked to look for moments: says what the setting tells it to, if it got the video and nothing else.
        if input["kind"] == "moments" {
            let keys: Vec<&String> = input.as_object().map(|o| o.keys().collect()).unwrap_or_default();
            if keys != ["kind", "length", "out", "store", "understands", "video"] || !Path::new(input["video"].as_str().unwrap_or("")).is_file() { say(&error(&format!("unexpected input {keys:?}"))); continue }
            let said: Value = serde_json::from_str(settings["moments"].as_str().unwrap_or("")).unwrap_or_default();
            // Shows what it has so far, and takes its time, so a test can look.
            if said["so_far"].is_array() {
                for t in said["so_far"].as_array().unwrap() { say(&json!({"type": "progress", "job": job, "done": 0.5, "tracks": t}).to_string()); }
                while !store.join("go-on").exists() { std::thread::sleep(std::time::Duration::from_millis(50)); say(&json!({"type": "progress", "job": job, "done": 0.6}).to_string()); }
            }
            let mut said = said; if let Some(o) = said.as_object_mut() { o.remove("so_far"); }
            let mut r = if said.is_object() { said } else { json!({"moments": said}) };
            r["type"] = json!("result"); r["job"] = json!(job);
            say(&r.to_string());
            continue
        }
        // Asked for the frames of a video as vectors: makes them up from the video's name, one for each window.
        if input["kind"] == "frame-embeddings" || input["kind"] == "points" { say(&crate::visual_tests::plays(input, settings, &out).map_or_else(|e| error(&e), |mut r| { r["type"] = json!("result"); r["job"] = json!(job); r.to_string() })); continue }
        // Asked about pictures: looks at their colour.
        if input["kind"] == "picture-answers" { say(&crate::vision_tests::plays(input, settings).map_or_else(|e| error(&e), |mut r| { r["type"] = json!("result"); r["job"] = json!(job); r.to_string() })); continue }
        // Asked for a sharper picture: the same three times as large, or what the setting says.
        if input["kind"] == "better-picture" {
            let from = image::ImageReader::open(input["picture"].as_str().unwrap_or("")).unwrap().with_guessed_format().unwrap().decode().unwrap();
            let (w, h) = (from.width(), from.height());
            let (w, h) = match mode.as_str() { "smaller" => (w / 2, h / 2), "square" => (w * 3, w * 3), _ => (w * 3, h * 3) };
            from.resize_exact(w, h, image::imageops::FilterType::Nearest).save(out.join("picture.png")).unwrap();
            say(&match mode.as_str() { "nothing" => result(Value::Null), "junk" => { std::fs::write(out.join("picture.png"), b"no picture").unwrap(); result(json!({"file": "picture.png"})) } _ => result(json!({"file": "picture.png"})) });
            continue
        }
        // Asked how fast it is: says what the setting tells it to, with a video and nothing else about it.
        if input["kind"] == "trial" {
            let keys: Vec<&String> = input.as_object().map(|o| o.keys().collect()).unwrap_or_default();
            if keys != ["kind", "length", "out", "store", "video"] || !Path::new(input["video"].as_str().unwrap_or("")).is_file() { say(&error(&format!("unexpected input {keys:?}"))); continue }
            let mut r: Value = serde_json::from_str(settings["moments"].as_str().unwrap_or("")).unwrap_or_default();
            if !r.is_object() { say(&error("no card")); continue }
            r["type"] = json!("result"); r["job"] = json!(job);
            say(&r.to_string());
            continue
        }
        // Asked to train: a step at a time, kept in its store, until it is asked to pause or has done as many as the setting says.
        if input["kind"] == "training" {
            let keys: Vec<&String> = input.as_object().map(|o| o.keys().collect()).unwrap_or_default();
            if keys != ["kind", "out", "store"] { say(&error(&format!("unexpected input {keys:?}"))); continue }
            let (at, all) = (store.join("step"), settings["moments"].as_str().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0));
            if all == 0 { say(&error("nothing to learn from")); continue }
            let mut step: u64 = std::fs::read_to_string(&at).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
            let end = loop {
                if step >= all { break json!({"type": "result", "job": job, "more": false}) }
                step += 1;
                say(&json!({"type": "progress", "job": job, "done": step as f64 / all as f64, "note": "Learning"}).to_string());
                let heard: Value = rx.recv_timeout(std::time::Duration::from_millis(20)).ok().and_then(|l| serde_json::from_str(&l).ok()).unwrap_or_default();
                if heard["type"] == "cancel" { break json!({"type": "cancelled", "job": job}) }
                if heard["type"] == "pause" && mode != "deaf" { std::fs::write(&at, step.to_string()).unwrap(); break json!({"type": "result", "job": job, "more": true}) }
            };
            say(&end.to_string());
            continue
        }
        // Asked for lists: notes who it was asked for, and hands back the file the setting describes.
        if input["kind"] == "recommendations" {
            let keys: Vec<&String> = input.as_object().map(|o| o.keys().collect()).unwrap_or_default();
            if keys != ["at", "kind", "library", "out", "store"] { say(&error(&format!("unexpected input {keys:?}"))); continue }
            std::fs::copy(input["library"].as_str().unwrap_or(""), store.join("seen.sqlite")).unwrap();
            if mode == "fails" { say(&error("not enough to go on")); continue }
            if mode == "hangs" { std::thread::sleep(std::time::Duration::from_secs(30)); continue }
            if mode != "no-file" { std::fs::write(out.join("lists.json"), settings["lists"].as_str().unwrap_or("")).unwrap(); }
            say(&json!({"type": "result", "job": job, "file": if mode == "path" { "../lists.json" } else { "lists.json" }}).to_string());
            continue
        }
        // A job gets the photo and its own folders, and nothing else of the library.
        let keys: Vec<&String> = input.as_object().map(|o| o.keys().collect()).unwrap_or_default();
        if keys != ["kind", "out", "photo", "photo_hash", "store"] { say(&error(&format!("unexpected input {keys:?}"))); continue }
        if !Path::new(input["photo"].as_str().unwrap_or("")).is_file() { say(&error("can't read the photo")); continue }
        let make = |name: &str, video: &str, extra: &[&str]| -> Value {
            let mut c = std::process::Command::new(&ffmpeg);
            c.args(["-v", "error", "-y", "-f", "lavfi", "-i", video]).args(extra).arg(out.join(name)).stdin(std::process::Stdio::null());
            // Says it is still working while ffmpeg does, as a plugin should, so a busy machine isn't taken for a stuck plugin.
            let mut child = c.spawn().unwrap();
            let status = loop {
                if let Some(s) = child.try_wait().unwrap() { break s }
                say(&json!({"type": "progress", "job": job, "done": 0.5}).to_string());
                std::thread::sleep(std::time::Duration::from_millis(250));
            };
            assert!(status.success(), "{video} {extra:?}");
            json!({"file": name})
        };
        let h264 = ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "35"];
        say(&json!({"type": "progress", "job": job, "done": 0.5}).to_string());
        let answer = match mode.as_str() {
            "good" => result(make("clip.mp4", "testsrc2=size=512x342:rate=15:duration=3", &h264)),
            "webm" => result(make("clip.webm", "testsrc2=size=512x342:rate=15:duration=2", &["-c:v", "libvpx-vp9", "-b:v", "150k", "-deadline", "realtime", "-cpu-used", "8", "-row-mt", "1", "-pix_fmt", "yuv420p"])),
            "sound" => result(make("clip.mp4", "testsrc2=size=512x342:rate=15:duration=3", &["-f", "lavfi", "-i", "anullsrc", "-shortest", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"])),
            "long" => result(make("clip.mp4", "testsrc2=size=512x342:rate=15:duration=21", &h264)),
            "wide" => result(make("clip.mp4", "testsrc2=size=512x256:rate=15:duration=3", &h264)),
            "small" => result(make("clip.mp4", "testsrc2=size=192x128:rate=15:duration=3", &h264)),
            "fast" => result(make("clip.mp4", "testsrc2=size=512x342:rate=60:duration=3", &h264)),
            "rgb" => result(make("clip.mp4", "testsrc2=size=512x342:rate=15:duration=3", &["-c:v", "libx264rgb", "-pix_fmt", "rgb24"])),
            "big" => { std::fs::write(out.join("clip.mp4"), vec![0u8; 1600 << 10]).unwrap(); result(json!({"file": "clip.mp4"})) }
            "junk" => { std::fs::write(out.join("clip.mp4"), b"not a video").unwrap(); result(json!({"file": "clip.mp4"})) }
            "absent" => result(json!({"file": "clip.mp4"})),
            "escape" => result(json!({"file": "../escape.mp4"})),
            // Remembers in its store that it found nothing in this photo, and answers from there next time.
            "nothing" => {
                let seen = store.join(&hash);
                let again = seen.exists();
                std::fs::write(&seen, "no face").unwrap();
                say(&json!({"type": "progress", "job": job, "done": if again { 1.0 } else { 0.9 }}).to_string());
                result(Value::Null)
            }
            "fails" => error("the model found nothing it could read"),
            "crash" => std::process::exit(3),
            "hang" => { std::thread::sleep(std::time::Duration::from_secs(30)); continue }
            // Works on, saying so, until it is cancelled.
            "busy" => loop {
                if rx.recv_timeout(std::time::Duration::from_millis(100)).is_ok_and(|l| l.contains("\"cancel\"")) { break json!({"type": "cancelled", "job": job}).to_string() }
                say(&json!({"type": "progress", "job": job, "done": 0.5}).to_string());
            },
            "garbage" => "this is not json".into(),
            "flood" => format!("{{\"type\":\"progress\",\"job\":\"{job}\",\"done\":0.6,\"note\":\"{}\"}}", "x".repeat(70 << 10)),
            "chatty" => { for _ in 0..1100 { say(&json!({"type": "progress", "job": job, "done": 0.5}).to_string()) } result(Value::Null) }
            "backwards" => json!({"type": "progress", "job": job, "done": 0.1}).to_string(),
            "other-job" => json!({"type": "result", "job": "someone-else", "media": null}).to_string(),
            "ready-again" => r#"{"type":"ready","protocol":1}"#.into(),
            "unasked-cancel" => json!({"type": "cancelled", "job": job}).to_string(),
            // Takes its time, so the test can turn the plugin off meanwhile; answers a cancel late, with a result first.
            "slow" => {
                let mut cancelled = false;
                for i in 6..=9 {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    say(&json!({"type": "progress", "job": job, "done": i as f64 / 10.0}).to_string());
                    if rx.try_recv().is_ok_and(|l| l.contains("\"cancel\"")) { cancelled = true; break }
                }
                if cancelled { say(&result(Value::Null)); json!({"type": "cancelled", "job": job}).to_string() } else { result(Value::Null) }
            }
            // Shows pictures of its work: three it shouldn't, then one that is fine, then works on until cancelled.
            "shows" => {
                std::fs::write(out.join("junk.png"), b"not a picture").unwrap();
                std::fs::write(out.join("huge.png"), vec![0u8; 9 << 20]).unwrap();
                make("step.png", "testsrc2=size=640x480", &["-frames:v", "1"]);
                for (note, picture) in [("Looking", "../escape.png"), ("Looking", "junk.png"), ("Looking", "huge.png"), ("Painting\u{7}the background", "step.png")] {
                    say(&json!({"type": "progress", "job": job, "done": 0.5, "note": note, "picture": picture}).to_string());
                    std::thread::sleep(std::time::Duration::from_millis(350));
                }
                let mut cancelled = false;
                for _ in 0..100 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    say(&json!({"type": "progress", "job": job, "done": 0.6}).to_string());
                    if rx.try_recv().is_ok_and(|l| l.contains("\"cancel\"")) { cancelled = true; break }
                }
                if cancelled { json!({"type": "cancelled", "job": job}).to_string() } else { result(Value::Null) }
            }
            m => error(&format!("no mode {m}")),
        };
        say(&answer);
    }
}

pub(crate) fn which(program: &str) -> String {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join(program)).find(|p| p.is_file()).expect("ffmpeg on the path").display().to_string()
}

fn manifest(id: &str, version: &str, extra: &str) -> String {
    format!("manifest = 1\nid = \"{id}\"\nname = \"Fake portraits\"\nversion = \"{version}\"\nprotocol = 1\ncommand = \"fake\"\nadds = [\"portrait-clip\"]\nreads = [\"performer.photo\"]\nstore = \"10 MB\"\n{extra}\n[settings]\nmode = \"good\"\nffmpeg = \"\"\n")
}
pub(crate) fn install(a: &App, id: &str, text: &str) {
    let dir = a.data.join("plugins").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plugin.toml"), text).unwrap();
}

/// The made-up library, with a photo of known size for performer 1, and a fake plugin installed but off.
async fn setup(t: &Path) -> Arc<App> {
    let a = library(t, 5);
    a.db.write(|c| Ok(c.execute_batch(&format!("UPDATE pictures SET width=600,height=400 WHERE hash='{0}'; UPDATE pictures SET width=600,height=401 WHERE hash='{1}';
        UPDATE performers SET picture='{0}' WHERE id=1;", crate_pic(0), crate_pic(1)))?)).unwrap();
    install(&a, "fake", &manifest("fake", "0.1.0", ""));
    a
}
fn crate_pic(i: usize) -> &'static str { ["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"][i] }

async fn turn_on(c: &Client<'_>, settings: Value) -> Value {
    let r = c.ask("PUT", "/plugins/fake", Some(json!({"on": true, "settings": settings}))).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    r.json()
}
pub(crate) fn run(a: &Arc<App>) { work::finish(a) }
pub(crate) fn failures(a: &App) -> Vec<String> {
    a.db.write(|c| {
        let v = c.prepare("SELECT error FROM jobs WHERE kind='plugin' AND state='failed'")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        c.execute("DELETE FROM jobs WHERE kind='plugin'", [])?;
        Ok(v)
    }).unwrap()
}
async fn clip_of(c: &Client<'_>, performer: i64) -> Value { c.ask("GET", &format!("/performers/{performer}"), None).await.json()["clip"].clone() }

#[test]
fn manifest_rules() {
    let ok = manifest("fake", "0.1.0", "");
    let m = parse_manifest(&ok).unwrap();
    assert_eq!((m.permissions.store, m.permissions.adds.as_slice()), (Some(10_000_000), ["portrait-clip".to_string()].as_slice()));
    let with = |from: &str, to: &str| parse_manifest(&ok.replace(from, to)).unwrap_err();
    assert!(with("manifest = 1", "manifest = 2").contains("format"));
    assert!(with("id = \"fake\"", "id = \"Fake!\"").contains("id"));
    assert!(with("Fake portraits", "").contains("name"));
    assert!(with("protocol = 1", "protocol = 2").contains("protocol 2"));
    assert!(with("command = \"fake\"", "command = \"../fake\"").contains("file name"));
    assert!(with("[\"performer.photo\"]", "[\"performer.name\"]").contains("performer.name"));
    assert!(with("adds = [\"portrait-clip\"]", "adds = [\"scene-cover\"]").contains("scene-cover"));
    assert!(with("adds = [\"portrait-clip\"]", "adds = []").contains("adds nothing"));
    assert!(with("\"10 MB\"", "\"lots\"").contains("store size"));
    assert!(with("store = \"10 MB\"", "store = \"10 MB\"\nsites = [\"https://x.example\"]").contains("host name"));
    assert!(with("store = \"10 MB\"", "store = \"10 MB\"\nhome = true").contains("unknown field"));
    // What it is for, its icon and whether a TV shows it can be left out.
    assert_eq!((m.about, m.icon, m.tv), (None, None, true));
    let said = parse_manifest(&ok.replace("protocol = 1", "protocol = 1\nabout = \"Faces that move\"\nicon = \"person\"\ntv = false")).unwrap();
    assert_eq!((said.about.as_deref(), said.icon, said.tv), (Some("Faces that move"), Some(crate::screens::Icon::Person), false));
    assert!(with("protocol = 1", &format!("protocol = 1\nabout = \"{}\"", "x".repeat(81))).contains("80"));
    assert!(with("protocol = 1", "protocol = 1\nicon = \"rocket\"").contains("rocket"));
    // Help says what a setting does, one short line each, and only for settings it has.
    let helped = |h: &str| parse_manifest(&format!("{ok}\n[help]\nmode = \"{h}\"\n"));
    assert_eq!(helped("How it behaves").unwrap().help["mode"], "How it behaves");
    assert!(helped(&"x".repeat(121)).unwrap_err().contains("120"));
    assert!(parse_manifest(&format!("{ok}\n[help]\ncolour = \"Red\"\n")).unwrap_err().contains("colour"));
    // A setting that is one of a few: its default is one of them, and they differ.
    let picks = |c: &str| parse_manifest(&format!("{ok}\n[choices]\n{c}\n"));
    let word = m.settings["mode"].as_str().unwrap();
    assert_eq!(picks(&format!("mode = [\"{word}\", \"other\"]")).unwrap().choices["mode"], [word, "other"]);
    for (c, why) in [("mode = [\"other\", \"another\"]".to_string(), "default"), (format!("mode = [\"{word}\"]"), "2 to 20"), (format!("mode = [\"{word}\", \"{word}\"]"), "different"), ("colour = [\"Red\", \"Blue\"]".into(), "colour")] {
        let e = picks(&c).unwrap_err(); assert!(e.contains(why), "{c}: {e}");
    }
    for (s, n) in [("2 KB", 2000), ("1.5 GB", 1_500_000_000), ("1 TB", 1_000_000_000_000)] {
        assert_eq!(parse_manifest(&ok.replace("10 MB", s)).unwrap().permissions.store, Some(n));
    }
}

#[tokio::test]
async fn looking_at_a_plugin_waits_for_nobody_who_writes() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    install(&a, "other", &manifest("other", "1.0.0", ""));
    let version = |id: &str| a.db.read(|c| Ok(c.query_row("SELECT version FROM plugins WHERE id=?1", [id], |r| r.get::<_, String>(0)).optional()?)).unwrap();
    // One alone is noted without the others.
    assert_eq!(plugins::manifest(&a, "fake").unwrap().unwrap().version, "0.1.0");
    assert_eq!((version("fake").as_deref(), version("other")), (Some("0.1.0"), None));
    assert!(["..", "", "nobody", "../plugins/fake"].iter().all(|id| plugins::manifest(&a, id).unwrap().is_none()));
    assert_eq!(plugins::sync(&a).unwrap().len(), 2);
    let (say, hear) = std::sync::mpsc::channel();
    a.db.write(|_| {
        let b = a.clone();
        std::thread::spawn(move || say.send((plugins::manifest(&b, "fake").unwrap().is_some(), plugins::sync(&b).unwrap().len())).unwrap());
        assert_eq!(hear.recv_timeout(std::time::Duration::from_secs(20)).expect("it waited for the one who writes"), (true, 2));
        Ok(())
    }).unwrap();
    // What is new is noted at once, and one whose folder is gone is forgotten.
    install(&a, "fake", &manifest("fake", "0.2.0", ""));
    plugins::manifest(&a, "fake").unwrap();
    assert_eq!(version("fake").as_deref(), Some("0.2.0"));
    std::fs::remove_dir_all(a.data.join("plugins/other")).unwrap();
    plugins::sync(&a).unwrap();
    assert_eq!((version("fake").is_some(), version("other")), (true, None));
}

#[test]
fn what_a_grant_covers() {
    let p = |reads: &[&str], sites: &[&str], gpu: bool, store: Option<u64>| Permissions { reads: reads.iter().map(|x| x.to_string()).collect(), adds: vec![], store, sites: sites.iter().map(|x| x.to_string()).collect(), gpu };
    let granted = p(&["performer.photo"], &["a.example"], false, Some(100));
    assert!(granted.covers(&p(&["performer.photo"], &[], false, Some(50))));
    assert!(granted.covers(&p(&[], &["a.example"], false, None)));
    assert!(!granted.covers(&p(&[], &["b.example"], false, None)));
    assert!(!granted.covers(&p(&[], &[], true, None)));
    assert!(!granted.covers(&p(&[], &[], false, Some(200))));
    assert!(!p(&[], &[], false, None).covers(&p(&[], &[], false, Some(1))));
}

#[test]
fn clip_rules() {
    let good = ClipFacts { container: "mp4".into(), codec: "h264".into(), streams: 1, depth: 8, is420: true, width: 512, height: 342, frames: 45, duration: 3.0, fps: 15.0, written: true, avcc: [0x64, 0, 0x1e], ..Default::default() };
    let photo = (600, 400);
    assert_eq!(plugins::judge(&good, photo), Ok(()));
    let no = |f: ClipFacts, says: &str| { let e = plugins::judge(&f, photo).unwrap_err(); assert!(e.contains(says), "{e}") };
    no(ClipFacts { written: false, ..good.clone() }, "MP4 or WebM");
    no(ClipFacts { streams: 2, ..good.clone() }, "sound");
    no(ClipFacts { codec: "mpeg4".into(), ..good.clone() }, "codecs");
    no(ClipFacts { container: "webm".into(), ..good.clone() }, "h264 in webm");
    no(ClipFacts { depth: 12, ..good.clone() }, "4:2:0");
    no(ClipFacts { width: 513, ..good.clone() }, "even");
    no(ClipFacts { width: 1024, height: 684, ..good.clone() }, "longest side");
    no(ClipFacts { width: 342, height: 512, ..good.clone() }, "shape");
    no(ClipFacts { duration: 1.0, ..good.clone() }, "seconds long");
    no(ClipFacts { duration: 20.1, frames: 302, ..good.clone() }, "seconds long");
    // The longest and largest that may be: sixteen seconds of a 600×800 portrait is an ordinary one.
    assert_eq!(plugins::judge(&ClipFacts { width: 600, height: 800, frames: 400, duration: 16.0, fps: 25.0, ..good.clone() }, (900, 1200)), Ok(()));
    assert_eq!(plugins::judge(&ClipFacts { width: 800, height: 534, frames: 600, duration: 20.0, fps: 30.0, ..good.clone() }, photo), Ok(()));
    no(ClipFacts { fps: 60.0, ..good.clone() }, "frames a second");
    no(ClipFacts { frames: 10, ..good.clone() }, "frames couldn't be read");
    // A photo whose size isn't known doesn't decide the shape.
    assert_eq!(plugins::judge(&ClipFacts { width: 342, height: 512, ..good.clone() }, (0, 0)), Ok(()));
}

#[tokio::test]
async fn only_administrators_see_and_change_plugins() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (admin, member) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    for (m, p, b) in [("GET", "/plugins", None), ("PUT", "/plugins/fake", Some(json!({"on": true}))), ("DELETE", "/plugins/fake/media", None), ("DELETE", "/plugins/fake", None)] {
        assert_eq!(member.ask(m, p, b).await.status, 403, "{m} {p}");
    }
    let l = admin.ask("GET", "/plugins", None).await.json();
    assert_eq!((l[0]["id"].as_str(), l[0]["state"].as_str(), l[0]["asks"]["store"].as_u64()), (Some("fake"), Some("off"), Some(10_000_000)));
    assert!(l[0]["granted"].is_null());
    assert_eq!(admin.ask("PUT", "/plugins/none", Some(json!({"on": true}))).await.status, 404);
    assert_eq!(admin.ask("DELETE", "/plugins/none/media", None).await.status, 404);
    assert_eq!(admin.ask("DELETE", "/plugins/none", None).await.status, 404);
    assert_eq!(admin.ask("PUT", "/plugins/fake", Some(json!({"settings": {"colour": 1}}))).await.status, 400);
    // A manifest with a problem is listed with it, and can't be turned on.
    install(&a, "broken", "manifest = 1");
    install(&a, "named", &manifest("other", "0.1.0", ""));
    let l = admin.ask("GET", "/plugins", None).await.json();
    assert!(l[0]["problem"].as_str().unwrap().contains("missing field"), "{l}");
    assert!(l[2]["problem"].as_str().unwrap().contains("the manifest says other"), "{l}");
    install(&a, "named", &manifest("named", "0.1.0", "runtime = \"python-latest\""));
    let l = admin.ask("GET", "/plugins", None).await.json();
    assert!(l[2]["problem"].as_str().unwrap().contains("Runtime python-latest is unknown"), "{l}");
    assert_eq!(admin.ask("PUT", "/plugins/broken", Some(json!({"on": true}))).await.status, 400);
}

#[tokio::test]
async fn a_clip_is_made_kept_and_shown_like_the_photo() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (admin, member) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let p = turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    assert_eq!(p["state"], "on");
    assert_eq!(p["granted"], p["asks"]);
    run(&a);
    assert_eq!(failures(&a), Vec::<String>::new());
    // Performer 1 is in everyone's library; 11 only in the hidden one, which only the administrator sees.
    let clip = clip_of(&admin, 1).await;
    let src = clip["src"].as_str().expect("a clip").to_string();
    assert!(clip["type"].as_str().unwrap().starts_with("video/mp4; codecs=\"avc1."), "{clip}");
    assert_eq!(clip_of(&member, 1).await, clip);
    let hidden = clip_of(&admin, 11).await;
    assert!(hidden.is_object());
    let card = member.ask("GET", "/performers?q=person1", None).await.json();
    assert_eq!(card["items"][0]["clip"], clip);
    let got = member.ask("GET", src.trim_start_matches("/api/v1"), None).await;
    assert_eq!(got.status, 200);
    assert!(got.body.len() > 1000 && &got.body[4..8] == b"ftyp", "an MP4");
    // What someone can't see doesn't exist: the hidden performer's clip, and any hash that isn't a current clip.
    let hidden_src = hidden["src"].as_str().unwrap().trim_start_matches("/api/v1").to_string();
    assert_eq!(member.ask("GET", &hidden_src, None).await.status, 404);
    assert_eq!(admin.ask("GET", &hidden_src, None).await.status, 200);
    assert_eq!(member.ask("GET", "/performers/1/clip/0123456789abcdef0123456789abcdef", None).await.status, 404);
    assert_eq!(member.ask("GET", "/performers/1/clip/nothex", None).await.status, 404);
    let p = admin.ask("GET", "/plugins", None).await.json();
    assert_eq!(p[0]["media"], 2);
    assert!(p[0]["media_bytes"].as_u64().unwrap() > 1000);

    // A new photo: the old clip is stale at once, and never sent again.
    a.db.write(|c| Ok(c.execute("UPDATE performers SET picture=?1 WHERE id=1", [crate_pic(1)])?)).unwrap();
    assert!(clip_of(&member, 1).await.is_null());
    assert_eq!(member.ask("GET", src.trim_start_matches("/api/v1"), None).await.status, 404);
    plugins::passes(&a).unwrap();
    run(&a);
    let again = clip_of(&member, 1).await;
    assert!(again.is_object());
    // Its program stays for the next job, but not for long without one. Below it starts again.
    a.plugins.rest_after(crate::worker::REST); assert_eq!(a.plugins.running(), 1);
    a.plugins.rest_after(std::time::Duration::ZERO); assert_eq!(a.plugins.running(), 0);

    // Changed settings and a new version are stale too.
    admin.ask("PUT", "/plugins/fake", Some(json!({"settings": {"mode": "webm"}}))).await;
    assert!(clip_of(&member, 1).await.is_null());
    run(&a);
    assert_eq!(failures(&a), Vec::<String>::new());
    assert!(clip_of(&member, 1).await["type"].as_str().unwrap().starts_with("video/webm; codecs=\"vp09."));
    let webm = clip_of(&member, 1).await["src"].as_str().unwrap().trim_start_matches("/api/v1").to_string();
    assert_eq!(member.ask("GET", &webm, None).await.status, 200);
    install(&a, "fake", &manifest("fake", "0.2.0", ""));
    assert!(clip_of(&member, 1).await.is_object(), "until it is seen, the old version's clip stands");
    plugins::passes(&a).unwrap();
    assert!(clip_of(&member, 1).await.is_null());
    run(&a);
    assert!(clip_of(&member, 1).await.is_object());

    // Off hides them at once; on shows them again without making anything.
    admin.ask("PUT", "/plugins/fake", Some(json!({"on": false}))).await;
    assert!(clip_of(&member, 1).await.is_null());
    assert_eq!(member.ask("GET", &webm, None).await.status, 404);
    admin.ask("PUT", "/plugins/fake", Some(json!({"on": true}))).await;
    let queued: i64 = a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM jobs WHERE kind='plugin'", [], |r| r.get(0))?)).unwrap();
    assert_eq!(queued, 0);
    assert!(clip_of(&member, 1).await.is_object());

    // A new version that asks for more waits, and shows nothing, until the administrator agrees.
    install(&a, "fake", &manifest("fake", "0.3.0", "gpu = true"));
    let p = admin.ask("GET", "/plugins", None).await.json();
    assert_eq!((p[0]["state"].as_str(), p[0]["asks"]["gpu"].as_bool(), p[0]["granted"]["gpu"].as_bool()), (Some("waiting"), Some(true), Some(false)));
    assert!(clip_of(&member, 1).await.is_null());
    assert_eq!(turn_on(&admin, Value::Null).await["state"], "on");
    run(&a);
    assert!(clip_of(&member, 1).await.is_object());

    // Freeing the space deletes what it made, and it makes them again.
    let p = admin.ask("DELETE", "/plugins/fake/media", None).await.json();
    assert_eq!(p["media"], 0);
    assert!(clip_of(&member, 1).await.is_null());
    run(&a);
    assert!(clip_of(&member, 1).await.is_object());

    // Removing needs it off, and takes the whole folder.
    assert_eq!(admin.ask("DELETE", "/plugins/fake", None).await.status, 400);
    admin.ask("PUT", "/plugins/fake", Some(json!({"on": false}))).await;
    assert_eq!(admin.ask("DELETE", "/plugins/fake", None).await.status, 204);
    assert!(!a.data.join("plugins/fake").exists());
    assert_eq!(admin.ask("GET", "/plugins", None).await.json(), json!([]));
    assert!(clip_of(&member, 1).await.is_null());
}

#[tokio::test]
async fn which_performers_and_in_which_order() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"selection": {"query": {"sort": "name", "desc": true}, "limit": 1}}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    let jobs: Vec<i64> = a.db.read(|c| Ok(c.prepare("SELECT item FROM jobs WHERE kind='plugin'")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)).unwrap();
    assert_eq!(jobs, [1]);
    // Only one plugin per kind is on at a time.
    install(&a, "two", &manifest("two", "0.1.0", ""));
    let r = admin.ask("PUT", "/plugins/two", Some(json!({"on": true}))).await;
    assert_eq!((r.status.as_u16(), r.json()["error"]["message"].as_str().is_some_and(|m| m.contains("fake makes these"))), (400, true), "{}", String::from_utf8_lossy(&r.body));
    // Nothing is made for a performer without a photo, or for one whose photo file is gone.
    a.db.write(|c| Ok(c.execute("UPDATE performers SET picture=NULL WHERE id=1", [])?)).unwrap();
    run(&a);
    assert_eq!(failures(&a), Vec::<String>::new());
    assert!(clip_of(&admin, 1).await.is_null());
}

#[tokio::test]
async fn the_plugin_decides_what_to_try_again_from_its_store() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    run(&a);
    assert!(clip_of(&admin, 1).await.is_object());
    // It finds nothing now: the old clip goes, and it notes the photo's hash in its own store.
    admin.ask("PUT", "/plugins/fake", Some(json!({"settings": {"mode": "nothing"}}))).await;
    run(&a);
    assert_eq!(failures(&a), Vec::<String>::new());
    assert!(clip_of(&admin, 1).await.is_null());
    let store = a.data.join("plugins/fake/store");
    assert!(store.join(crate_pic(0)).exists() && store.join(crate_pic(1)).exists());
    assert!(admin.ask("GET", "/plugins", None).await.json()[0]["store_bytes"].as_u64().unwrap() > 0);
    // Asked again, it answers from its store; a new photo is new to it.
    assert_eq!(plugins::pass(&a, "fake").unwrap(), 2);
    run(&a);
    assert_eq!(failures(&a), Vec::<String>::new());
}

#[tokio::test]
async fn clips_that_break_the_rules_are_refused() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"selection": {"query": {"sort": "name", "desc": true}, "limit": 1}}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg"), "mode": "junk"})).await;
    for (mode, says) in [("sound", "such as sound"), ("long", "seconds long"), ("wide", "shape"), ("small", "longest side"), ("fast", "frames a second"), ("rgb", "4:2:0"),
                         ("big", "more than 1536 KB"), ("junk", "couldn't be read"), ("absent", "isn't there"), ("escape", "named no file"), ("fails", "found nothing")] {
        admin.ask("PUT", "/plugins/fake", Some(json!({"settings": {"mode": mode}}))).await;
        run(&a);
        let f = failures(&a);
        assert!(f.len() == 1 && f[0].contains(says), "{mode}: {f:?}");
        assert!(clip_of(&admin, 1).await.is_null(), "{mode}");
        assert!(!a.data.join("plugins/fake/media").exists(), "{mode} left a file");
    }
}

#[tokio::test]
async fn a_worker_that_misbehaves_is_stopped_and_the_next_job_works() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"selection": {"query": {"sort": "name", "desc": true}, "limit": 1}}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg"), "mode": "nothing"})).await;
    for (mode, says) in [("crash", "It stopped"), ("hang", "stopped answering"), ("garbage", "not a message"), ("flood", "a line longer"), ("chatty", "more than 1000 messages"),
                         ("backwards", "progress 0.1"), ("other-job", "a job it wasn't given"), ("ready-again", "ready again"), ("unasked-cancel", "nobody cancelled")] {
        admin.ask("PUT", "/plugins/fake", Some(json!({"settings": {"mode": mode}}))).await;
        run(&a);
        let f = failures(&a);
        assert!(f.len() == 1 && f[0].contains(says), "{mode}: {f:?}");
        admin.ask("PUT", "/plugins/fake", Some(json!({"settings": {"mode": "good"}}))).await;
        run(&a);
        assert_eq!(failures(&a), Vec::<String>::new(), "after {mode}");
        assert!(clip_of(&admin, 1).await.is_object(), "after {mode}");
    }
}

#[tokio::test]
async fn a_worker_that_starts_wrongly_is_not_used() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"selection": {"query": {"sort": "name", "desc": true}, "limit": 1}}))).await;
    std::fs::create_dir_all(a.data.join("plugins/fake/work")).unwrap();
    for (startup, says) in [("protocol-2", "speaks protocol 2"), ("silent", "wasn't ready in time"), ("early-exit", "stopped before it was ready"), ("chatter", "didn't start by saying it was ready")] {
        std::fs::write(a.data.join("plugins/fake/work/startup"), startup).unwrap();
        turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
        run(&a);
        // Its job waits again, untouched, and one message says why.
        let w = cant(&admin).await;
        assert!(w["count"] == 1 && w["held"] == "cant_start" && w["cant"]["why"].as_str().unwrap().contains(says) && w["cant"]["machine"].is_null(), "{startup}: {w}");
        assert_eq!(w["cant"]["last"], if startup == "early-exit" { json!("the model file is missing") } else { Value::Null }, "{startup}");
        assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT attempts FROM jobs WHERE kind='plugin'", [], |r| r.get::<_, i64>(0))?)).unwrap(), 0);
        assert_eq!(failures(&a), Vec::<String>::new());
        admin.ask("PUT", "/plugins/fake", Some(json!({"on": false}))).await;
    }
}

/// The waiting work of plugins, as the Work page gets it.
async fn cant(c: &Client<'_>) -> Value { c.ask("GET", "/jobs", None).await.json()["waiting"].as_array().unwrap().iter().find(|w| w["kind"] == "plugin").cloned().unwrap_or_default() }
#[tokio::test]
async fn work_waits_while_its_plugin_cannot_start_and_goes_on_by_itself() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    let startup = a.data.join("plugins/fake/work/startup");
    std::fs::create_dir_all(startup.parent().unwrap()).unwrap();
    std::fs::write(&startup, "early-exit").unwrap();
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    let n = cant(&admin).await["count"].as_i64().unwrap();
    assert!(n > 1, "{n}");
    // The first try holds all of them, and each later one waits longer.
    let mut waits = vec![];
    for _ in 0..8 {
        run(&a);
        let w = cant(&admin).await;
        assert_eq!((w["count"].as_i64().unwrap(), &w["held"]), (n, &json!("cant_start")), "{w}");
        waits.push((w["cant"]["next"].as_i64().unwrap() - crate::db::now() + 5) / 10 * 10);
        a.plugins.holds.pass();
    }
    assert_eq!(waits, [30, 60, 120, 300, 900, 1800, 1800, 1800]);
    run(&a);
    let j = admin.ask("GET", "/jobs", None).await.json();
    assert_eq!((&j["failed_total"], j["recent"].as_array().unwrap().iter().any(|d| d["by"]["plugin"] == "fake" && d["ok"] == json!(false) && d["error"].as_str().is_some_and(|e| e.contains("before it was ready")))), (&json!(0), false), "{j}");
    let p = admin.ask("GET", "/plugins", None).await.json()[0]["cant"].clone();
    assert_eq!((&p["last"], &p["missing"]), (&json!("the model file is missing"), &json!(false)), "its settings say the same: {p}");
    // The queue outlives the server, and what was running then isn't lost or doubled.
    a.db.write(|c| Ok(c.execute("UPDATE jobs SET state='running' WHERE id=(SELECT min(id) FROM jobs WHERE kind='plugin')", [])?)).unwrap();
    crate::work::Work::new(&a.db).unwrap();
    assert_eq!(cant(&admin).await["count"], n);
    // Repaired: Try now does all of it, without waiting for the pause.
    std::fs::remove_file(&startup).unwrap();
    run(&a);
    assert_eq!(cant(&admin).await["count"], n, "still in its pause");
    assert_eq!(admin.ask("POST", "/plugins/fake/try", None).await.status, 204);
    assert_eq!(cant(&admin).await["held"], Value::Null);
    run(&a);
    assert_eq!((cant(&admin).await, failures(&a)), (Value::Null, vec![]));
    assert!(clip_of(&admin, 1).await.is_object());
    // One that starts and then fails on a job fails only that job, and holds nothing up.
    admin.ask("PUT", "/plugins/fake", Some(json!({"settings": {"mode": "crash"}}))).await;
    run(&a);
    assert_eq!(failures(&a).len() as i64, n);
}
#[tokio::test]
async fn a_plugin_that_is_not_set_up_here_is_not_started() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    install(&a, "fake", &manifest("fake", "0.1.0", "runtime = \"python-3.12\"\nsetup = \"setup.sh\""));
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    run(&a);
    let w = cant(&admin).await;
    assert_eq!((&w["held"], &w["cant"]["missing"], &w["cant"]["why"], a.plugins.running()), (&json!("cant_start"), &json!(true), &json!("It needs Python 3.12, which isn't set up for it here"), 0), "{w}");
    // Another choice of where it runs is tried at once: nothing is known against that yet.
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away"}))).await;
    assert_eq!(cant(&admin).await["held"], "no_machine");
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "here"}))).await;
    std::fs::create_dir_all(a.data.join("plugins/fake/venv")).unwrap();
    run(&a);
    assert_eq!((cant(&admin).await, failures(&a)), (Value::Null, vec![]));
}
#[tokio::test(flavor = "multi_thread")]
async fn work_waits_while_its_plugin_cannot_start_on_a_worker_machine() {
    use crate::machine::{Machine, Server};
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away"}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    let key = new_worker(&admin, "fake", "Attic").await;
    let n = cant(&admin).await["count"].as_i64().unwrap();
    let base = served(&a).await;
    let home = t.path().join("machine");
    let startup = home.join("plugins/fake/work/startup");
    std::fs::create_dir_all(startup.parent().unwrap()).unwrap();
    std::fs::write(&startup, "early-exit").unwrap();
    let m = std::sync::Arc::new(std::sync::Mutex::new(Machine::new(&home, Server::new(&base, &key))));
    let round = |jobs: usize| { let m = m.clone(); tokio::task::spawn_blocking(move || m.lock().unwrap().round(Some(jobs)).unwrap()) };
    assert_eq!(round(1).await.unwrap(), 1);
    let w = cant(&admin).await;
    assert_eq!((&w["count"], &w["held"], &w["cant"]["machine"], &w["cant"]["last"]), (&json!(n), &json!("cant_start"), &json!("Attic"), &json!("the model file is missing")), "{w}");
    assert!(claim(&Client::new(&a), &key).await.is_null(), "it gets no more of them for now");
    // Asleep, the reason stays in sight until someone asks to try.
    a.db.write(|c| Ok(c.execute("UPDATE workers SET seen_at=1", [])?)).unwrap();
    let w = cant(&admin).await;
    assert_eq!((&w["held"], &w["cant"]["asleep"]), (&json!("cant_start"), &json!(true)), "{w}");
    admin.ask("POST", "/plugins/fake/try", None).await;
    assert_eq!(cant(&admin).await["held"], "asleep");
    // Repaired, it goes on.
    std::fs::remove_file(&startup).unwrap();
    a.plugins.holds.pass();
    assert_eq!(round(n as usize).await.unwrap(), n as usize);
    assert_eq!((cant(&admin).await, failures(&a)), (Value::Null, vec![]));
    // One that the machine can't set up: its work says so, until the machine managed.
    install(&a, "fake", &manifest("fake", "0.2.0", "runtime = \"python-3.12\""));
    a.db.write(|c| Ok(c.execute("DELETE FROM plugin_media", [])?)).unwrap(); plugins::passes(&a).unwrap();
    assert_eq!(round(0).await.unwrap(), 0);
    let w = cant(&admin).await;
    assert!(w["held"] == "cant_start" && w["cant"]["missing"] == json!(true) && w["cant"]["next"].is_null() && w["cant"]["last"].as_str().unwrap().contains("uv is missing"), "{w}");
    install(&a, "fake", &manifest("fake", "0.3.0", ""));
    assert_eq!(round(0).await.unwrap(), 0);
    assert_eq!(cant(&admin).await["held"], Value::Null);
}

#[tokio::test]
async fn turning_it_off_cancels_the_job_it_is_doing() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"selection": {"query": {"sort": "name", "desc": true}, "limit": 1}}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg"), "mode": "slow"})).await;
    let b = a.clone();
    let worker = std::thread::spawn(move || run(&b));
    std::thread::sleep(std::time::Duration::from_millis(400));
    a.db.write(|c| Ok(c.execute("UPDATE plugins SET state='off' WHERE id='fake'", [])?)).unwrap();
    worker.join().unwrap();
    let f = failures(&a);
    assert!(f.len() == 1 && f[0].contains("cancelled"), "{f:?}");
    assert!(clip_of(&admin, 1).await.is_null());
}

#[tokio::test]
async fn stopping_a_job_ends_it_without_a_failure() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"selection": {"query": {"sort": "name", "desc": true}, "limit": 1}}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg"), "mode": "slow"})).await;
    let b = a.clone();
    let worker = std::thread::spawn(move || run(&b));
    let mut told = false;
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        if let Some(n) = a.work.now.lock().unwrap().values_mut().find(|n| n.kind == "plugin") { n.stop = true; told = true; break }
    }
    worker.join().unwrap();
    assert!(told, "it never ran");
    assert_eq!(failures(&a), Vec::<String>::new());
    assert!(clip_of(&admin, 1).await.is_null());
}

#[tokio::test]
async fn a_running_job_shows_its_last_picture_and_note_to_administrators() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (admin, member) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    assert_eq!(member.ask("GET", "/me", None).await.json()["made_by"], json!([]));
    admin.ask("PUT", "/plugins/fake", Some(json!({"selection": {"query": {"sort": "name", "desc": true}, "limit": 1}}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg"), "mode": "shows"})).await;
    // Everyone learns what is on and makes what they see, so a setting can say where it comes from.
    assert_eq!(member.ask("GET", "/me", None).await.json()["made_by"], json!([{"kind": "portrait-clip", "plugin": "fake", "name": "Fake portraits"}]));
    let b = a.clone();
    let worker = std::thread::spawn(move || run(&b));
    let mut seen = Value::Null;
    for _ in 0..100 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let j = admin.ask("GET", "/jobs", None).await.json();
        if j["running"][0]["glimpse"].is_string() { seen = j["running"][0].clone(); break }
    }
    // The three it shouldn't have shown were left out; control characters are taken out of the note.
    assert_eq!(seen["note"], "Paintingthe background", "{seen}");
    let url = seen["glimpse"].as_str().unwrap().strip_prefix("/api/v1").unwrap().to_string();
    assert!(url.ends_with("?n=1"), "{url}");
    let r = admin.ask("GET", &url, None).await;
    assert_eq!(r.status, 200);
    assert_eq!(&r.body[8..12], b"WEBP");
    assert_eq!(image::load_from_memory(&r.body).unwrap().width(), 320);
    assert_eq!(member.ask("GET", &url, None).await.status, 403);
    a.db.write(|c| Ok(c.execute("UPDATE plugins SET state='off' WHERE id='fake'", [])?)).unwrap();
    worker.join().unwrap();
    // Gone with its job.
    assert_eq!(admin.ask("GET", &url, None).await.status, 404);
    assert_eq!(admin.ask("GET", "/me", None).await.json()["made_by"], json!([]));
}

#[test]
fn a_worker_that_keeps_crashing_rests_and_a_long_job_is_stopped() {
    use crate::worker::{Limits, Status, Worker};
    let t = tempfile::tempdir().unwrap();
    let photo = t.path().join("photo.png");
    std::fs::write(&photo, "a photo").unwrap();
    let args = ["plugin_tests::fake_portrait_plugin", "--exact", "--ignored", "--nocapture", "-q"].map(String::from);
    let limits = Limits { idle: std::time::Duration::from_secs(5), deadline: std::time::Duration::from_millis(500), grace: std::time::Duration::from_millis(200), starts: 2, ..Limits::default() };
    let mut w = Worker::new(&std::env::current_exe().unwrap(), &args, t.path(), limits);
    let input = json!({"kind": "portrait-clip", "out": t.path(), "photo": photo, "photo_hash": "h", "store": t.path()});
    let job = |w: &mut Worker, mode: &str| w.run(input.clone(), &json!({"mode": mode}), &mut |_| true);
    // Slow answers a cancel, so it is kept; a hang has to be killed.
    assert_eq!(job(&mut w, "slow"), Status::TimedOut("It took too long"));
    assert_eq!(job(&mut w, "nothing"), Status::Done(json!({"media": null})));
    // Two starts in a minute are allowed here: one more crash, and it rests.
    assert_eq!(job(&mut w, "crash"), Status::Failed("It stopped".into()));
    assert_eq!(job(&mut w, "crash"), Status::Failed("It stopped".into()));
    assert!(matches!(job(&mut w, "nothing"), Status::Unavailable(m) if m.contains("rests for now")));
    assert_eq!(w.starts, 2);
}

// Workers on other computers ---------------------------------------------------------------------

/// A clip as a worker would make it, for the photos of the made-up library.
fn a_clip(t: &Path, extra: &[&str]) -> Vec<u8> {
    let out = t.join(format!("made-{}.mp4", rand::random::<u32>()));
    let ok = std::process::Command::new(which("ffmpeg")).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=512x342:rate=15:duration=3"]).args(extra).arg(&out).status().unwrap();
    assert!(ok.success());
    std::fs::read(out).unwrap()
}
/// Adds a worker machine, lets the plugin pick it, and joins with its setup code as the machine would. Its key.
pub(crate) async fn new_worker(c: &Client<'_>, plugin: &str, name: &str) -> String {
    let r = c.ask("POST", "/workers", Some(json!({"name": name}))).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let made = r.json();
    let mut picked: Vec<Value> = c.ask("GET", "/plugins", None).await.json().as_array().unwrap().iter().find(|p| p["id"] == plugin).unwrap()["workers"].as_array().unwrap().clone();
    picked.push(made["id"].clone());
    assert_eq!(c.ask("PUT", &format!("/plugins/{plugin}"), Some(json!({"workers": picked}))).await.status, 200);
    join(c, made["code"].as_str().unwrap()).await
}
async fn join(c: &Client<'_>, code: &str) -> String {
    let r = Client::new(c.app).ask("POST", "/work/join", Some(json!({"code": code, "system": {"os": "linux", "arch": "x86_64", "cpus": 4}}))).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    r.json()["key"].as_str().unwrap().to_string()
}
fn worker_list(a: &App) -> Vec<(String, bool, Option<String>)> {
    a.db.read(|c| Ok(c.prepare("SELECT name,hash IS NOT NULL,state FROM workers ORDER BY id")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?)).unwrap()
}
pub(crate) async fn claim(c: &Client<'_>, key: &str) -> Value {
    let r = c.as_worker(key, "POST", "/work/claim", None).await;
    if r.status == 204 { return Value::Null }
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    r.json()
}
fn waiting(a: &App) -> Vec<(i64, String)> {
    a.db.read(|c| Ok(c.prepare("SELECT item,state FROM jobs WHERE kind='plugin' ORDER BY item")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)).unwrap()
}
/// Hands back a clip as the plugin's file and then its result, as a worker does. The status of the last answer.
async fn hand_back(w: &Client<'_>, key: &str, job: &Value, clip: Vec<u8>) -> (u16, String) {
    let lease = format!("/work/{}", job["lease"].as_str().unwrap());
    let r = w.as_worker(key, "PUT", &format!("{lease}/files/clip.mp4"), Some(clip)).await;
    if r.status != 204 { return (r.status.as_u16(), String::from_utf8_lossy(&r.body).into()) }
    let r = w.as_worker(key, "POST", &format!("{lease}/result"), Some(json!({"media": {"file": "clip.mp4"}}).to_string().into_bytes())).await;
    (r.status.as_u16(), String::from_utf8_lossy(&r.body).into())
}
fn performer_of(a: &App, lease: &Value) -> i64 {
    a.db.read(|c| Ok(c.query_row("SELECT j.item FROM job_leases l JOIN jobs j ON j.id=l.job_id WHERE l.token=?1", [lease["lease"].as_str().unwrap()], |r| r.get(0))?)).unwrap()
}

#[tokio::test]
async fn a_worker_elsewhere_takes_a_job_says_how_far_and_hands_back_a_clip() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away", "selection": {"query": {"sort": "name"}, "limit": 1}}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    // Only on its workers: nothing here takes it, and it waits.
    run(&a);
    assert_eq!(waiting(&a).iter().map(|w| w.1.as_str()).collect::<Vec<_>>(), ["waiting"]);
    let key = new_worker(&admin, "fake", "Graphics card box").await;
    let w = Client::new(&a);
    let job = claim(&w, &key).await;
    let performer = performer_of(&a, &job);
    // It gets its kind, the input, the settings and the files the job reads by name and hash: nothing else of the library.
    assert_eq!(job["kind"], "portrait-clip");
    assert_eq!(job["input"].as_object().unwrap().keys().collect::<Vec<_>>(), ["kind", "photo_hash"]);
    assert_eq!(job["settings"]["mode"], "good");
    assert_eq!(job["files"].as_object().unwrap().keys().collect::<Vec<_>>(), ["photo"]);
    let hash = job["input"]["photo_hash"].as_str().unwrap();
    assert_eq!(job["files"]["photo"]["hash"], hash);
    let original = std::fs::read(crate::stash::picture(&a.data.join("pictures"), hash)).unwrap();
    assert_eq!(job["files"]["photo"]["bytes"], original.len());
    let url = job["files"]["photo"]["url"].as_str().unwrap().to_string();
    let photo = w.as_worker(&key, "GET", url.trim_start_matches("/api/v1"), None).await;
    assert_eq!(photo.body, original);
    // A large file is fetched in parts.
    let auth = format!("Worker {key}");
    let part = w.send("GET", &url, None, &[("authorization", &auth), ("range", "bytes=10-19")]).await;
    assert_eq!((part.status.as_u16(), part.body.as_slice()), (206, &original[10..20]));
    assert_eq!(w.as_worker(&key, "GET", &format!("/work/{}/files/video", job["lease"].as_str().unwrap()), None).await.status, 404);
    let lease = format!("/work/{}", job["lease"].as_str().unwrap());
    // Its progress shows under Background work, with the worker's name.
    let running = admin.ask("GET", "/jobs", None).await.json()["running"][0].clone();
    assert_eq!((running["kind"].as_str(), running["machine"].as_str(), running["note"].as_str()), (Some("plugin"), Some("Graphics card box"), Some("Copying its files to Graphics card box")));
    let heard = w.as_worker(&key, "POST", &format!("{lease}/progress"), Some(json!({"done": 0.5, "note": "Painting"}).to_string().into_bytes())).await;
    assert_eq!(heard.json()["cancel"], false);
    assert_eq!(admin.ask("GET", "/jobs", None).await.json()["running"][0]["note"], "Painting");
    assert_eq!(admin.ask("GET", "/plugins", None).await.json()[0]["workers"].as_array().unwrap().len(), 1);
    let workers = admin.ask("GET", "/workers", None).await.json();
    assert_eq!((workers[0]["name"].as_str(), workers[0]["job"].is_i64(), workers[0]["seen_at"].is_i64()), (Some("Graphics card box"), true, true));
    // The clip is checked and kept as if it had been made here.
    let r = hand_back(&w, &key, &job, a_clip(t.path(), &["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "35"])).await;
    assert_eq!(r.0, 204, "{}", r.1);
    assert!(clip_of(&admin, performer).await["type"].as_str().unwrap().starts_with("video/mp4"));
    assert!(waiting(&a).is_empty());
    assert!(admin.ask("GET", "/jobs", None).await.json()["running"].as_array().unwrap().is_empty());
    // Handing it over twice, or taking it again: the job is done.
    assert_eq!(w.as_worker(&key, "POST", &format!("{lease}/result"), Some(b"{}".to_vec())).await.status, 410);
    assert!(claim(&w, &key).await.is_null());
}

#[tokio::test]
async fn a_worker_that_goes_away_loses_its_job_and_the_server_makes_it_itself() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "either", "selection": {"query": {"sort": "name"}, "limit": 1}}))).await;
    let (one, two) = (new_worker(&admin, "fake", "one").await, new_worker(&admin, "fake", "two").await);
    let w = Client::new(&a);
    // A worker that asked lately is about: the job waits for it rather than running here.
    assert!(claim(&w, &one).await.is_null());
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    run(&a);
    assert_eq!(waiting(&a).len(), 1);
    let first = claim(&w, &one).await;
    let performer = performer_of(&a, &first);
    // It sleeps: its lease runs out, and the job waits again for whoever comes next.
    a.db.write(|c| Ok(c.execute("UPDATE job_leases SET until=0", [])?)).unwrap();
    crate::remote::lapsed(&a).unwrap();
    assert_eq!(waiting(&a).iter().map(|w| w.1.as_str()).collect::<Vec<_>>(), ["waiting"]);
    let old = format!("/work/{}", first["lease"].as_str().unwrap());
    let second = claim(&w, &two).await;
    assert_ne!(second["lease"], first["lease"]);
    // The first wakes up and goes on: it hears that the job is no longer its own, whatever it says.
    let late = w.as_worker(&one, "POST", &format!("{old}/progress"), Some(json!({"done": 0.9}).to_string().into_bytes())).await;
    assert_eq!((late.status.as_u16(), late.code().as_str()), (410, "gone"));
    assert_eq!(hand_back(&w, &one, &first, a_clip(t.path(), &["-c:v", "libx264", "-pix_fmt", "yuv420p"])).await.0, 410);
    assert!(clip_of(&admin, performer).await.is_null());
    // The second is shut down mid-job too, and no worker has been about since: the server makes it itself.
    a.db.write(|c| Ok(c.execute_batch("UPDATE job_leases SET until=0; UPDATE workers SET seen_at=0")?)).unwrap();
    crate::remote::lapsed(&a).unwrap();
    run(&a);
    assert_eq!(failures(&a), Vec::<String>::new());
    assert!(clip_of(&admin, performer).await.is_object());
    // A worker removed while it holds a job gives the job back.
    a.db.write(|c| Ok(c.execute("DELETE FROM plugin_media", [])?)).unwrap();
    plugins::passes(&a).unwrap();
    let third = claim(&w, &one).await;
    assert!(third.is_object());
    let id = admin.ask("GET", "/workers", None).await.json()[0]["id"].as_i64().unwrap();
    assert_eq!(admin.ask("DELETE", &format!("/workers/{id}"), None).await.status, 204);
    assert_eq!(admin.ask("DELETE", &format!("/workers/{id}"), None).await.status, 404);
    assert_eq!(waiting(&a).iter().map(|w| w.1.as_str()).collect::<Vec<_>>(), ["waiting"]);
    assert_eq!(w.as_worker(&one, "POST", "/work/claim", None).await.status, 401);
}

#[tokio::test]
async fn a_sleeping_machine_is_woken_when_a_job_needs_it_and_says_how_that_went() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away", "selection": {"query": {"sort": "name"}, "limit": 1}}))).await;
    let key = new_worker(&admin, "fake", "Upstairs").await;
    new_worker(&admin, "fake", "Attic").await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    let file = a.data.join("workers.toml");
    let woken = || std::fs::read_to_string(a.data.join("woken")).unwrap_or_default().lines().count();
    let sql = |q: &str| a.db.write(|c| Ok(c.execute_batch(q)?)).unwrap();
    let look = || crate::wake::look(&a).unwrap();
    // A string in JSON is one in TOML too.
    let says = |then: &str| std::fs::write(&file, format!("[Upstairs]\nwake = {}\n", json!(format!("echo x>>\"{}\"{then}", a.data.join("woken").display())))).unwrap();
    let first = || async { admin.ask("GET", "/workers", None).await.json()[0].clone() };
    says("");
    // Awake, nothing is done, and the command isn't shown.
    look();
    let w = first().await;
    assert_eq!((woken(), &w["asleep"], &w["wakes"], &w["waking"]), (0, &json!(false), &json!(true), &Value::Null));
    assert!(!w.to_string().contains("woken"));
    // Another machine that is awake can take the job, so this one sleeps on.
    sql("UPDATE workers SET seen_at=1 WHERE name='Upstairs'");
    look();
    assert_eq!((woken(), &first().await["asleep"]), (0, &json!(true)));
    // Nor is it woken while work is paused, or for a job that may run here.
    sql("UPDATE workers SET seen_at=1");
    a.work.settings.lock().unwrap().paused = true;
    look();
    a.work.settings.lock().unwrap().paused = false;
    sql("UPDATE plugins SET place='either'");
    look();
    sql("UPDATE plugins SET place='away'");
    // Nor for a plugin that couldn't start there, until someone asks for that.
    for worker in [1, 2] { a.plugins.holds.note("fake", &crate::holds::CantStart { why: "It stopped before it was ready".into(), last: None, missing: false, worker: Some(worker) }); }
    look();
    assert_eq!(woken(), 0);
    assert_eq!(admin.ask("POST", "/plugins/fake/try", None).await.status, 204);
    // The job needs it: it is woken once, and has a while to answer.
    look(); look();
    assert_eq!((woken(), first().await["waking"].as_str()), (1, Some("Waking it")));
    // It answers, so all is well. Asleep again later, it is woken again.
    Client::new(&a).as_worker(&key, "POST", "/work/claim", Some(json!({"plugins": ["none"]}).to_string().into_bytes())).await;
    look();
    assert_eq!((&first().await["waking"], a.waking.lock().unwrap().len()), (&Value::Null, 0));
    sql("UPDATE workers SET seen_at=1");
    look();
    assert_eq!(woken(), 2);
    // A changed command is tried at once. One that fails says why, and isn't tried again right away.
    says("&& echo no answer&& exit 1");
    look(); look();
    assert_eq!((woken(), first().await["waking"].as_str()), (3, Some("Couldn't wake it: no answer")));
    // Failing to wake it isn't the job's fault.
    assert_eq!(waiting(&a).iter().map(|w| w.1.as_str()).collect::<Vec<_>>(), ["waiting"]);
    // A mistake in the file is said where the machine is shown.
    std::fs::write(&file, "[Upstairs]\nwoke = 1\n").unwrap();
    assert!(crate::wake::look(&a).is_err());
    let w = first().await;
    assert!(w["waking"].as_str().unwrap().contains("workers.toml has a mistake") && w["wakes"] == false, "{w}");
    // Without the file, nothing happens.
    std::fs::remove_file(&file).unwrap();
    look();
    assert_eq!((woken(), failures(&a)), (3, vec![]));
}

#[tokio::test]
async fn what_a_worker_returns_is_checked_like_what_a_plugin_here_makes() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away", "selection": {"query": {"sort": "name"}, "limit": 1}}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    let key = new_worker(&admin, "fake", "box").await;
    let w = Client::new(&a);
    let h264 = ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "35"];
    let again = |a: &Arc<App>| { a.db.write(|c| Ok(c.execute("UPDATE jobs SET state='waiting',attempts=0 WHERE kind='plugin'", [])?)).unwrap(); };
    for (what, body, status, why) in [
        ("too large", vec![0u8; 1600 << 10], 413, "more than 1536 KB"),
        ("not a file it made", vec![], 422, "no file"),
        ("not a clip", b"not a video".to_vec(), 422, "couldn't be read"),
        ("with sound", a_clip(t.path(), &["-f", "lavfi", "-i", "anullsrc", "-shortest", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"]), 422, "sound"),
    ] {
        let job = claim(&w, &key).await;
        let r = if body.is_empty() {
            let r = w.as_worker(&key, "POST", &format!("/work/{}/result", job["lease"].as_str().unwrap()), Some(json!({"media": {"file": "../elsewhere.mp4"}}).to_string().into_bytes())).await;
            (r.status.as_u16(), String::from_utf8_lossy(&r.body).into())
        } else { hand_back(&w, &key, &job, body).await };
        assert_eq!(r.0, status, "{what}: {}", r.1);
        let f = failures(&a);
        assert!(f.len() == 1 && f[0].contains(why), "{what}: {f:?}");
        again(&a);
        plugins::passes(&a).unwrap();
    }
    // Progress that goes back breaks the rules; an error ends it with the reason; "nothing" ends it well.
    let job = claim(&w, &key).await;
    let lease = format!("/work/{}", job["lease"].as_str().unwrap());
    w.as_worker(&key, "POST", &format!("{lease}/progress"), Some(json!({"done": 0.6}).to_string().into_bytes())).await;
    assert_eq!(w.as_worker(&key, "POST", &format!("{lease}/progress"), Some(json!({"done": 0.2}).to_string().into_bytes())).await.status, 400);
    assert!(failures(&a)[0].contains("progress 0.2"));
    plugins::passes(&a).unwrap();
    let job = claim(&w, &key).await;
    w.as_worker(&key, "POST", &format!("/work/{}/error", job["lease"].as_str().unwrap()), Some(json!({"message": "out of graphics memory\u{7}"}).to_string().into_bytes())).await;
    assert_eq!(failures(&a), ["out of graphics memory"]);
    plugins::passes(&a).unwrap();
    let job = claim(&w, &key).await;
    let nothing = json!({"media": null}).to_string().into_bytes();
    assert_eq!(w.as_worker(&key, "POST", &format!("/work/{}/result", job["lease"].as_str().unwrap()), Some(nothing)).await.status, 204);
    assert_eq!(failures(&a), Vec::<String>::new());
    assert!(waiting(&a).is_empty());
    // A clip that is fine still counts after all that.
    a.db.write(|c| Ok(c.execute("DELETE FROM plugin_media", [])?)).unwrap();
    plugins::passes(&a).unwrap();
    let job = claim(&w, &key).await;
    assert_eq!(hand_back(&w, &key, &job, a_clip(t.path(), &h264)).await.0, 204);
}

#[tokio::test]
async fn a_worker_key_is_good_for_its_plugins_jobs_and_nothing_else() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    install(&a, "other", &manifest("other", "0.1.0", "").replace("adds = [\"portrait-clip\"]", "adds = [\"portrait-clip\"]"));
    let admin = Client::signed_in(&a, "One").await;
    let member = Client::signed_in(&a, "Two").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away", "selection": {"query": {"sort": "name"}, "limit": 1}}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    let (key, theirs) = (new_worker(&admin, "fake", "box").await, new_worker(&admin, "other", "theirs").await);
    assert_eq!(member.ask("POST", "/workers", Some(json!({"name": "mine"}))).await.status, 403);
    assert_eq!(member.ask("GET", "/workers", None).await.status, 403);
    assert_eq!(admin.ask("PUT", "/plugins/fake", Some(json!({"workers": [99]}))).await.status, 400);
    let w = Client::new(&a);
    // Not a key for anything else: not as an API key, and not with its own scheme either.
    let bearer = Client { key: Some(key.clone()), ..Client::new(&a) };
    assert_eq!(bearer.ask("GET", "/plugins", None).await.status, 401);
    assert_eq!(w.as_worker(&key, "GET", "/plugins", None).await.status, 401);
    assert_eq!(w.as_worker(&key, "GET", "/performers/1", None).await.status, 401);
    assert_eq!(w.as_worker("alcova-worker-wrong", "POST", "/work/claim", None).await.status, 401);
    // Another plugin's worker gets none of this plugin's jobs, and nothing with this worker's lease.
    assert!(claim(&w, &theirs).await.is_null());
    let job = claim(&w, &key).await;
    let lease = format!("/work/{}", job["lease"].as_str().unwrap());
    assert_eq!(w.as_worker(&theirs, "GET", &format!("{lease}/files/photo"), None).await.status, 410);
    assert_eq!(w.as_worker(&theirs, "POST", &format!("{lease}/result"), Some(b"{}".to_vec())).await.status, 410);
    // The plugin no longer picks this machine: it hears to stop at its next word.
    assert_eq!(job["plugin"], "fake");
    let mine: Vec<Value> = admin.ask("GET", "/plugins", None).await.json().as_array().unwrap().iter().find(|p| p["id"] == "fake").unwrap()["workers"].as_array().unwrap().clone();
    admin.ask("PUT", "/plugins/fake", Some(json!({"workers": []}))).await;
    let heard = w.as_worker(&key, "POST", &format!("{lease}/progress"), Some(json!({"done": 0.5}).to_string().into_bytes())).await;
    assert_eq!(heard.json()["cancel"], true);
    assert!(failures(&a)[0].contains("cancelled"));
    plugins::passes(&a).unwrap();
    assert!(claim(&w, &key).await.is_null());
    // Picked again, but it says it has only other plugins: it gets none of these.
    admin.ask("PUT", "/plugins/fake", Some(json!({"workers": mine}))).await;
    let only_other = json!({"plugins": ["other"]}).to_string().into_bytes();
    assert_eq!(w.as_worker(&key, "POST", "/work/claim", Some(only_other)).await.status, 204);
    let job = claim(&w, &key).await;
    let lease = format!("/work/{}", job["lease"].as_str().unwrap());
    // Back to running here only: it hears to stop too.
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "here"}))).await;
    let heard = w.as_worker(&key, "POST", &format!("{lease}/progress"), Some(json!({"done": 0.5}).to_string().into_bytes())).await;
    assert_eq!(heard.json()["cancel"], true);
    // Someone stopped it: it hears that too, and that is no failure.
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away", "workers": mine}))).await;
    a.db.write(|c| Ok(c.execute("DELETE FROM jobs", [])?)).unwrap(); plugins::passes(&a).unwrap();
    let job = claim(&w, &key).await;
    let lease = format!("/work/{}", job["lease"].as_str().unwrap());
    for n in a.work.now.lock().unwrap().values_mut() { n.stop = true; }
    let heard = w.as_worker(&key, "POST", &format!("{lease}/progress"), Some(json!({"done": 0.5}).to_string().into_bytes())).await;
    assert_eq!((heard.json()["cancel"].clone(), failures(&a)), (json!(true), vec![]));
}

#[tokio::test]
async fn a_worker_machine_joins_once_with_its_setup_line_and_gets_only_its_plugins() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    install(&a, "other", &manifest("other", "0.1.0", ""));
    let admin = Client::signed_in(&a, "One").await;
    let member = Client::signed_in(&a, "Two").await;
    let made = admin.ask("POST", "/workers", Some(json!({"name": "Upstairs"}))).await.json();
    let (id, code) = (made["id"].as_i64().unwrap(), made["code"].as_str().unwrap().to_string());
    assert_eq!(made["path"], format!("/api/v1/work/join/{code}"));
    assert_eq!(worker_list(&a), [("Upstairs".into(), false, None)]);
    // The setup line's script points back at the address it was fetched from, with the code.
    let w = Client::new(&a);
    let script = w.send("GET", &format!("/api/v1/work/join/{code}"), None, &[("host", "localhost:8600")]).await;
    let text = String::from_utf8(script.body.clone()).unwrap();
    assert!(text.starts_with("#!/bin/sh") && text.contains("SERVER='http://localhost:8600'") && text.contains(&format!("CODE='{code}'")), "{text}");
    assert_eq!(w.send("GET", "/api/v1/work/join/wrong", None, &[]).await.status, 410);
    // Windows gets one for its PowerShell.
    let script = w.send("GET", &format!("/api/v1/work/join/{code}?on=windows"), None, &[("host", "localhost:8600")]).await;
    let text = String::from_utf8(script.body.clone()).unwrap();
    assert!(text.contains("$server = 'http://localhost:8600'") && text.contains(&format!("$code = '{code}'")) && !text.contains("#!/bin/sh"), "{text}");
    // The program comes with the code. One for another system is one put there by hand, or a released one.
    let (os, file) = if cfg!(windows) { ("linux", "alcova") } else { ("windows", "alcova.exe") };
    let other = format!("/api/v1/work/program?code={code}&os={os}&arch=x86_64");
    assert_eq!(w.send("GET", &other, None, &[]).await.status, 502);
    let by_hand = a.data.join(format!("programs/{os}-x86_64")).join(file);
    std::fs::create_dir_all(by_hand.parent().unwrap()).unwrap();
    std::fs::write(&by_hand, "for another system").unwrap();
    assert_eq!(w.send("GET", &other, None, &[]).await.body, b"for another system");
    let program = format!("/api/v1/work/program?code={code}&os={}&arch={}", std::env::consts::OS, std::env::consts::ARCH);
    let head = w.send("GET", &program, None, &[("range", "bytes=0-3")]).await;
    assert_eq!((head.status.as_u16(), head.body.as_slice()), (206, &std::fs::read(std::env::current_exe().unwrap()).unwrap()[..4]));
    assert_eq!(w.send("GET", &format!("/api/v1/work/program?code={code}&os=plan9"), None, &[]).await.status, 422);
    assert_eq!(w.send("GET", "/api/v1/work/program", None, &[]).await.status, 401);
    assert_eq!(w.send("GET", "/api/v1/work/program?code=wrong", None, &[]).await.status, 410);
    // The code works once.
    let key = join(&admin, &code).await;
    assert_eq!(w.ask("POST", "/work/join", Some(json!({"code": code, "system": {"os": "linux", "arch": "x86_64", "cpus": 4}}))).await.status, 410);
    assert_eq!(worker_list(&a), [("Upstairs".into(), true, Some("Joined".into()))]);
    let listed = admin.ask("GET", "/workers", None).await.json();
    assert_eq!((listed[0]["joined"].as_bool(), listed[0]["system"]["cpus"].as_i64()), (Some(true), Some(4)));
    // Until a plugin picks it and is on, it has nothing to set up.
    let hi = |key: String, state: &'static str| { let w = Client::new(&a); async move { w.as_worker(&key, "POST", "/work/hello", Some(json!({"system": {"os": "linux", "arch": "x86_64", "cpus": 4, "gpu": "Made-up card"}, "state": state}).to_string().into_bytes())).await } };
    let welcome = hi(key.clone(), "Ready").await.json();
    assert_eq!((welcome["plugins"].as_array().unwrap().len(), welcome["program"].as_str().unwrap().len()), (0, 32));
    assert_eq!(worker_list(&a)[0].2.as_deref(), Some("Ready"));
    // Each hears of the program for its own system, and gets that one with its key.
    let of = |os: &'static str| { let (w, key) = (Client::new(&a), key.clone()); async move { w.as_worker(&key, "POST", "/work/hello", Some(json!({"system": {"os": os, "arch": "x86_64", "cpus": 4}, "state": "Ready"}).to_string().into_bytes())).await.json()["program"].as_str().unwrap().to_string() } };
    assert_eq!(of(os).await, crate::programs::hash_of(&by_hand).unwrap());
    assert_eq!(w.as_worker(&key, "GET", "/work/program", None).await.body, b"for another system");
    // For one there is no program for, that isn't known, and the list says so.
    assert_eq!(of("plan9").await, "");
    assert_eq!(worker_list(&a)[0].2.as_deref(), Some("Needs attention: this version of Alcova couldn't be fetched for it (there is no Alcova for plan9 x86_64)"));
    admin.ask("PUT", "/plugins/fake", Some(json!({"workers": [id], "place": "away"}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    let dir = a.data.join("plugins/fake");
    for (f, body) in [("venv/bin/python", "x"), ("models/m.onnx", "x"), ("work/job-1/out", "x"), ("store/kept", "x"), ("media/ab/made.mp4", "x"), (".hidden", "x"), ("sub/keep.txt", "one"), ("sub/a.part", "x")] {
        std::fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
        std::fs::write(dir.join(f), body).unwrap();
    }
    #[cfg(unix)] std::os::unix::fs::symlink(t.path(), dir.join("linked")).unwrap();
    let wanted = hi(key.clone(), "Ready").await.json()["plugins"].clone();
    assert_eq!((wanted[0]["id"].as_str(), wanted[0]["version"].as_str(), wanted[0]["runtime"].is_null()), (Some("fake"), Some("0.1.0"), true));
    // Its package is the plugin's own files: not its environment, models, work, store, media, hidden files or links.
    let zip = w.as_worker(&key, "GET", "/work/plugins/fake", None).await;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip.body)).unwrap();
    assert_eq!(z.file_names().map(|n| n.unwrap().to_string()).collect::<std::collections::BTreeSet<_>>(), ["plugin.toml", "sub/keep.txt"].map(String::from).into());
    assert_eq!(std::io::read_to_string(z.by_name("sub/keep.txt").unwrap()).unwrap(), "one");
    std::fs::write(dir.join("sub/keep.txt"), "two").unwrap();
    assert_ne!(hi(key.clone(), "Ready").await.json()["plugins"][0]["hash"], wanted[0]["hash"]);
    assert_eq!(w.as_worker(&key, "GET", "/work/plugins/other", None).await.status, 404);
    // Set up again: the old key works until the machine joins with the new line, and then never again.
    assert_eq!(member.ask("POST", &format!("/workers/{id}/join"), None).await.status, 403);
    assert_eq!(admin.ask("POST", "/workers/99/join", None).await.status, 404);
    let again = admin.ask("POST", &format!("/workers/{id}/join"), None).await.json();
    assert_eq!(hi(key.clone(), "Ready").await.status, 200);
    let new = join(&admin, again["code"].as_str().unwrap()).await;
    assert_eq!(hi(key, "Ready").await.status, 401);
    assert_eq!(hi(new, "Ready").await.status, 200);
    // A line that is too old doesn't work.
    let late = admin.ask("POST", &format!("/workers/{id}/join"), None).await.json();
    a.db.write(|c| Ok(c.execute("UPDATE workers SET join_until=0", [])?)).unwrap();
    assert_eq!(w.ask("POST", "/work/join", Some(json!({"code": late["code"], "system": {"os": "linux", "arch": "x86_64", "cpus": 4}}))).await.status, 410);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_machine_sets_up_its_plugin_and_does_its_jobs_with_the_servers_own_supervisor() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    install(&a, "fake", &manifest("fake", "0.1.0", "setup = \"setup.sh\""));
    let dir = a.data.join("plugins/fake");
    let script = |body: &str| {
        std::fs::write(dir.join("setup.sh"), format!("#!/bin/sh\n{body}\n")).unwrap();
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(dir.join("setup.sh"), std::fs::Permissions::from_mode(0o755)).unwrap(); }
    };
    script("echo downloading; echo 'no models here' >&2; exit 3");
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away", "selection": {"query": {"sort": "name"}, "limit": 1}}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    let key = new_worker(&admin, "fake", "Upstairs").await;
    let base = served(&a).await;
    let home = t.path().join("machine");
    let m = std::sync::Arc::new(std::sync::Mutex::new(crate::machine::Machine::new(&home, crate::machine::Server::new(&base, &key))));
    let round = |jobs: usize| { let m = m.clone(); tokio::task::spawn_blocking(move || m.lock().unwrap().round(Some(jobs)).unwrap()) };
    // Its setup fails: the machine says so in plain words, and takes no job of it.
    assert_eq!(round(0).await.unwrap(), 0);
    let state = worker_list(&a)[0].2.clone().unwrap();
    assert!(state.starts_with("Needs attention: fake couldn't be set up") && state.contains("no models here"), "{state}");
    assert_eq!(waiting(&a).iter().map(|w| w.1.as_str()).collect::<Vec<_>>(), ["waiting"]);
    // Mended on the server: the machine sees the new package, sets it up and does the job, kept as if made here.
    script("echo ready > prepared");
    assert_eq!(round(1).await.unwrap(), 1);
    let here = home.join("plugins/fake");
    assert!(here.join("prepared").exists() && here.join(".package").exists() && !here.join("venv").exists());
    assert_eq!(failures(&a), Vec::<String>::new());
    let made: i64 = a.db.read(|c| Ok(c.query_row("SELECT item_id FROM plugin_media WHERE plugin='fake'", [], |r| r.get(0))?)).unwrap();
    assert!(clip_of(&admin, made).await["type"].as_str().unwrap().starts_with("video/mp4"));
    assert_eq!(worker_list(&a)[0].2.as_deref(), Some("Ready"));
    // The photo it fetched is kept by its hash, so a second job of the same photo doesn't fetch it again.
    let photo: String = a.db.read(|c| Ok(c.query_row("SELECT photo FROM plugin_media WHERE plugin='fake'", [], |r| r.get(0))?)).unwrap();
    assert!(home.join(format!("cache/files/{photo}")).exists());
    // Off, or for a moment not to be seen on the server, its files stay. Uninstalled, they go after a while.
    m.lock().unwrap().keeps = std::time::Duration::ZERO;
    admin.ask("PUT", "/plugins/fake", Some(json!({"on": false}))).await;
    round(0).await.unwrap();
    assert!(here.join("prepared").exists());
    let (all, aside) = (a.data.join("plugins"), a.data.join("plugins-aside"));
    std::fs::rename(&all, &aside).unwrap(); round(0).await.unwrap(); std::fs::rename(&aside, &all).unwrap();
    assert!(here.join("prepared").exists(), "a folder that can't be read says nothing about what is installed");
    m.lock().unwrap().keeps = std::time::Duration::from_secs(600);
    assert_eq!(admin.ask("DELETE", "/plugins/fake", None).await.status, 204);
    round(0).await.unwrap();
    assert!(here.join("prepared").exists(), "not at once");
    m.lock().unwrap().keeps = std::time::Duration::ZERO;
    round(0).await.unwrap();
    assert!(!here.exists() && home.join("plugins").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_machine_runs_one_plugins_program_at_a_time() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    let key = new_worker(&admin, "fake", "Upstairs").await;
    let id = admin.ask("GET", "/workers", None).await.json()[0]["id"].clone();
    install(&a, "second", &manifest("second", "0.1.0", ""));
    for p in ["fake", "second"] {
        let r = admin.ask("PUT", &format!("/plugins/{p}"), Some(json!({"on": true, "place": "away", "workers": [id], "settings": {"ffmpeg": which("ffmpeg")}, "selection": {"query": {"sort": "name"}, "limit": 1}}))).await;
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
        // Alcova has one plugin make portraits; here two of the same kind stand in for two different ones.
        a.db.write(|c| Ok(c.execute("UPDATE plugins SET state='off'", [])?)).unwrap();
    }
    a.db.write(|c| Ok(c.execute("UPDATE plugins SET state='on'", [])?)).unwrap();
    let base = served(&a).await;
    let m = std::sync::Arc::new(std::sync::Mutex::new(crate::machine::Machine::new(&t.path().join("machine"), crate::machine::Server::new(&base, &key))));
    // In turns, and more often than a program that crashes may start: resting isn't crashing.
    for turn in 0..6 {
        let plugin = ["fake", "second"][turn % 2];
        for _ in 0..2 {
            a.db.write(|c| Ok(c.execute_batch("DELETE FROM jobs; DELETE FROM plugin_media")?)).unwrap();
            plugins::passes(&a).unwrap();
            a.db.write(|c| Ok(c.execute("DELETE FROM jobs WHERE json_extract(options,'$.plugin')<>?1", [plugin])?)).unwrap();
            let done = { let m = m.clone(); tokio::task::spawn_blocking(move || m.lock().unwrap().round(Some(1)).unwrap()).await.unwrap() };
            assert_eq!((done, failures(&a)), (1, vec![]));
            assert_eq!(m.lock().unwrap().running(), [plugin]);
        }
    }
    // Without a job it stays loaded for a while, and then lets go of the machine, also when Alcova is away.
    let round = |m: &std::sync::Arc<std::sync::Mutex<crate::machine::Machine>>, jobs| { let m = m.clone(); tokio::task::spawn_blocking(move || m.lock().unwrap().round(Some(jobs))) };
    round(&m, 0).await.unwrap().unwrap(); assert_eq!(m.lock().unwrap().running(), ["second"]);
    m.lock().unwrap().rest = std::time::Duration::ZERO;
    round(&m, 0).await.unwrap().unwrap(); assert!(m.lock().unwrap().running().is_empty());
    // The next job starts it again.
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM jobs; DELETE FROM plugin_media")?)).unwrap();
    plugins::passes(&a).unwrap();
    assert_eq!((round(&m, 1).await.unwrap().unwrap(), failures(&a), m.lock().unwrap().running().len()), (1, vec![], 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_that_reads_ahead_hears_of_the_next_job_and_others_do_not() {
    for (extra, wants) in [("ahead = true", true), ("", false)] {
        let t = tempfile::tempdir().unwrap();
        let a = setup(t.path()).await;
        install(&a, "fake", &manifest("fake", "0.3.0", extra));
        let admin = Client::signed_in(&a, "One").await;
        admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away", "selection": {"query": {"sort": "name"}, "limit": 2}}))).await;
        turn_on(&admin, json!({"ffmpeg": which("ffmpeg"), "mode": "listens"})).await;
        let key = new_worker(&admin, "fake", "Upstairs").await;
        let base = served(&a).await;
        let home = t.path().join("machine");
        let h = home.clone();
        let done = tokio::task::spawn_blocking(move || crate::machine::Machine::new(&h, crate::machine::Server::new(&base, &key)).round(Some(2)).unwrap()).await.unwrap();
        assert_eq!((done, failures(&a)), (2, vec![]));
        let mut heard: Vec<Value> = std::fs::read_to_string(home.join("plugins/fake/store/heard")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let types: Vec<&str> = heard.iter().map(|m| m["type"].as_str().unwrap()).collect();
        if !wants { assert_eq!(types, ["start", "start"]); continue }
        assert_eq!(types, ["start", "soon", "start"]);
        // Announced word for word, but for the folder to write in.
        assert!(heard[1]["input"].get("out").is_none());
        heard[2]["input"].as_object_mut().unwrap().remove("out");
        assert_ne!(heard[0]["input"]["photo"], heard[1]["input"]["photo"]);
        for what in ["job", "input", "settings"] { assert_eq!(heard[1][what], heard[2][what], "{what}"); }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_machine_reads_what_it_has_itself_and_copies_what_is_not_the_same() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away", "selection": {"query": {"sort": "name"}, "limit": 1}}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg")})).await;
    let key = new_worker(&admin, "fake", "Upstairs").await;
    // The server's pictures are on the machine too, in a folder of another name.
    let (here, there, home) = (a.data.join("pictures"), t.path().join("shared"), t.path().join("machine"));
    std::fs::write(a.data.join("workers.toml"), format!("[Upstairs.folders]\n{} = {}\n", json!(here), json!(there))).unwrap();
    let base = served(&a).await;
    let m = std::sync::Arc::new(std::sync::Mutex::new(crate::machine::Machine::new(&home, crate::machine::Server::new(&base, &key))));
    let round = |jobs: usize| { let m = m.clone(); tokio::task::spawn_blocking(move || m.lock().unwrap().round(Some(jobs)).unwrap()) };
    let folder = || async { admin.ask("GET", "/workers", None).await.json()[0]["folders"][0].clone() };
    assert_eq!(folder().await["found"], Value::Null);
    round(0).await.unwrap();
    assert_eq!(folder().await, json!({"here": here, "there": there, "found": false}));
    std::fs::create_dir_all(&there).unwrap();
    round(0).await.unwrap();
    assert_eq!(folder().await["found"], true);
    let photo: String = a.db.read(|c| Ok(c.query_row("SELECT p.picture FROM jobs j JOIN performers p ON p.id=j.item WHERE j.kind='plugin'", [], |r| r.get(0))?)).unwrap();
    let original = crate::stash::picture(&here, &photo);
    let copy = there.join(original.strip_prefix(&here).unwrap());
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    let fetched = home.join(format!("cache/files/{photo}"));
    let mut other = std::fs::read(&original).unwrap();
    *other.last_mut().unwrap() ^= 1;
    // The right file is used where it is and stays there. Another one of the same size, or none, means it is copied.
    for (content, copied) in [(Some(std::fs::read(&original).unwrap()), false), (Some(other), true), (None, true)] {
        a.db.write(|c| Ok(c.execute_batch("DELETE FROM jobs; DELETE FROM plugin_media")?)).unwrap();
        plugins::passes(&a).unwrap();
        let _ = (std::fs::remove_file(&fetched), std::fs::remove_file(&copy));
        if let Some(c) = &content { std::fs::write(&copy, c).unwrap(); }
        assert_eq!((round(1).await.unwrap(), failures(&a)), (1, vec![]));
        assert_eq!((fetched.exists(), copy.exists()), (copied, content.is_some()));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_machine_says_how_busy_it_is_as_long_as_it_is_awake() {
    use crate::{load::{CardLoad, MachineLoad}, machine::Server};
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    let key = new_worker(&admin, "fake", "Upstairs").await;
    let base = served(&a).await;
    let say = |key: &str| { let s = Server::new(&base, key); tokio::task::spawn_blocking(move || s.busy(&MachineLoad { cpu: 0.25, memory_used: 1 << 30, memory_total: 4 << 30, gpu: Some(CardLoad { busy: 2.0, memory_used: 5, memory_total: 8 }), at: 1 })) };
    let first = || async { admin.ask("GET", "/workers", None).await.json()[0]["load"].clone() };
    assert!(first().await.is_null());
    assert!(say(&key).await.unwrap());
    let l = first().await;
    // The time is the server's, and nothing is more than full.
    assert_eq!((&l["cpu"], &l["memory_total"], &l["gpu"]["busy"], l["at"].as_i64().unwrap() > 1), (&json!(0.25), &json!(4i64 << 30), &json!(1.0), true));
    // Asleep, or silent for a while, what it said last no longer counts.
    a.db.write(|c| Ok(c.execute("UPDATE workers SET seen_at=1", [])?)).unwrap();
    assert!(first().await.is_null());
    assert!(say(&key).await.unwrap() && first().await.is_object());
    a.machines.lock().unwrap().values_mut().for_each(|s| s.load.as_mut().unwrap().at = 1);
    assert!(first().await.is_null());
    // A machine that was removed stops saying it; a server that is away is tried again.
    assert!(!say("alcova-worker-wrong").await.unwrap());
    let away = Server::new("http://127.0.0.1:1", "x");
    assert!(tokio::task::spawn_blocking(move || away.busy(&MachineLoad::default())).await.unwrap());
    // The server says the same of itself.
    assert!(admin.ask("GET", "/server/load", None).await.json()["load"].is_null());
    *a.load.lock().unwrap() = Some(MachineLoad { cpu: 0.5, ..MachineLoad::default() }.sane());
    assert_eq!(admin.ask("GET", "/server/load", None).await.json()["load"]["cpu"], 0.5);
}

#[test]
fn a_file_is_found_in_the_closest_folder_the_way_that_machine_writes_paths() {
    let f = |all: &[(&str, &str)], file: &str| crate::wake::there(&all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), std::path::Path::new(file));
    let two = [("/mnt/videos", "/media/v/"), ("/mnt/videos/new", "/fast/new")];
    assert_eq!(f(&two, "/mnt/videos/a/Boat.mp4").as_deref(), Some("/media/v/a/Boat.mp4"));
    assert_eq!(f(&two, "/mnt/videos/new/Boat.mp4").as_deref(), Some("/fast/new/Boat.mp4"));
    assert_eq!(f(&two, "/mnt/videos2/Boat.mp4"), None);
    assert_eq!(f(&two, "/mnt/videos/../secret"), None);
    assert_eq!(f(&[("/mnt/videos", "V:")], "/mnt/videos/a/Boat.mp4").as_deref(), Some("V:\\a\\Boat.mp4"));
    assert_eq!(f(&[("/mnt/videos", "\\\\nas\\videos")], "/mnt/videos/a/Boat.mp4").as_deref(), Some("\\\\nas\\videos\\a\\Boat.mp4"));
}

/// The app on a port of its own, for the worker program, which speaks HTTP. Its address.
pub(crate) async fn served(a: &Arc<App>) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let r = crate::serve::router(a.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    base
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_machine_says_what_went_wrong_and_gives_back_what_it_cannot_finish() {
    use crate::machine::{Machine, Server};
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away", "selection": {"query": {"sort": "name"}, "limit": 1}}))).await;
    turn_on(&admin, json!({"ffmpeg": which("ffmpeg"), "mode": "fails"})).await;
    let base = served(&a).await;
    let home = t.path().join("machine");
    // Joining keeps the key in the machine's folder, for itself only; the code works once.
    let made = admin.ask("POST", "/workers", Some(json!({"name": "Upstairs"}))).await.json();
    admin.ask("PUT", "/plugins/fake", Some(json!({"workers": [made["id"]]}))).await;
    let code = made["code"].as_str().unwrap().to_string();
    let (h, b, c) = (home.clone(), base.clone(), code.clone());
    assert!(!tokio::task::spawn_blocking(move || crate::machine::join(&h, &b, &c, false).unwrap()).await.unwrap());
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; assert_eq!(std::fs::metadata(home.join("worker.json")).unwrap().permissions().mode() & 0o077, 0); }
    // An address that isn't Alcova says what it answered.
    let (h, b, c) = (t.path().join("elsewhere"), format!("{base}/api/v1/elsewhere"), code.clone());
    let elsewhere = tokio::task::spawn_blocking(move || crate::machine::join(&h, &b, &c, false).unwrap_err().to_string()).await.unwrap();
    assert!(elsewhere.starts_with("The server said 4"), "{elsewhere}");
    let (h, b) = (t.path().join("again"), base.clone());
    let again = tokio::task::spawn_blocking(move || crate::machine::join(&h, &b, &code, false).unwrap_err().to_string()).await.unwrap();
    assert!(again.contains("used or is too old"), "{again}");
    // A machine Alcova doesn't know is told so in words.
    let (h, b) = (t.path().join("stranger"), base.clone());
    let stranger = tokio::task::spawn_blocking(move || Machine::new(&h, Server::new(&b, "alcova-worker-wrong")).round(Some(0)).unwrap_err().to_string()).await.unwrap();
    assert!(stranger.contains("doesn't know this machine"), "{stranger}");
    // Working on, it stops then; while the server is away, it waits a little and tries again.
    let (h, b) = (t.path().join("stranger"), base.clone());
    assert!(!tokio::task::spawn_blocking(move || Machine::new(&h, Server::new(&b, "alcova-worker-wrong")).keep_on()).await.unwrap());
    let h = t.path().join("stranger");
    let began = std::time::Instant::now();
    assert!(tokio::task::spawn_blocking(move || Machine::new(&h, Server::new("http://127.0.0.1:1", "alcova-worker-wrong")).keep_on()).await.unwrap());
    assert!(began.elapsed() >= std::time::Duration::from_millis(200));
    let m = std::sync::Arc::new(std::sync::Mutex::new(Machine::of(&home).unwrap()));
    let round = |jobs: usize| { let m = m.clone(); tokio::task::spawn_blocking(move || m.lock().unwrap().round(Some(jobs)).unwrap()) };
    // The plugin fails: the job fails with its words.
    assert_eq!(round(1).await.unwrap(), 1);
    assert_eq!(failures(&a), ["the model found nothing it could read"]);
    // A job Alcova can't prepare fails there, and one with nothing to make is done: neither reaches the machine.
    let key = serde_json::from_str::<Value>(&std::fs::read_to_string(home.join("worker.json")).unwrap()).unwrap()["key"].as_str().unwrap().to_string();
    for (change, why) in [("UPDATE jobs SET options=json_set(options,'$.kind','other') WHERE kind='plugin'", Some("doesn't know the kind other")),
                          ("UPDATE jobs SET item=999999 WHERE kind='plugin'", None)] {
        plugins::passes(&a).unwrap();
        a.db.write(|c| Ok(c.execute(change, [])?)).unwrap();
        assert!(claim(&Client::new(&a), &key).await.is_null());
        let failed = failures(&a);
        assert!(failed.iter().any(|f| why.is_some_and(|w| f.contains(w))) == why.is_some(), "{failed:?}");
    }
    // Alcova refuses a clip it can't use, and one that goes silent is stopped: both fail, with their reasons.
    for (mode, why) in [("crash", "It stopped"), ("long", "21.0 seconds long"), ("hang", "stopped answering"), ("unasked-cancel", "cancelled")] {
        a.db.write(|c| Ok(c.execute("UPDATE plugins SET settings=json_set(settings,'$.mode',?1) WHERE id='fake'", [mode])?)).unwrap();
        plugins::passes(&a).unwrap();
        assert_eq!(round(1).await.unwrap(), 1);
        let failed = failures(&a);
        assert!(failed.len() == 1 && failed[0].contains(why), "{failed:?}");
    }
    // A job of a plugin it hasn't set up is handed back as failed, with the reason.
    let what = { let m = m.clone(); tokio::task::spawn_blocking(move || m.lock().unwrap().job(&json!({"lease": "none", "plugin": "elsewhere"}))).await.unwrap() };
    assert!(what.contains("elsewhere isn't set up here"), "{what}");
    // A long job: the plugin is set to run here only meanwhile, and the machine stops at the next word.
    let long = |a: &Arc<App>| { a.db.write(|c| Ok(c.execute("UPDATE plugins SET settings=json_set(settings,'$.mode','busy') WHERE id='fake'", [])?)).unwrap(); plugins::passes(a).unwrap(); };
    long(&a);
    let working = round(1);
    let held = || a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM job_leases", [], |r| r.get::<_, i64>(0))?)).unwrap();
    for _ in 0..600 { if held() == 1 { break } tokio::time::sleep(std::time::Duration::from_millis(50)).await; }
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "here"}))).await;
    assert_eq!(working.await.unwrap(), 1);
    let failed = failures(&a);
    assert!(failed.iter().any(|f| f.contains("cancelled")), "{failed:?} {:?}", waiting(&a));
    // Another long one, whose lease runs out meanwhile: what the machine says after is dropped, and the job waits again.
    admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away"}))).await;
    long(&a);
    let working = round(1);
    for _ in 0..600 { if held() == 1 { break } tokio::time::sleep(std::time::Duration::from_millis(50)).await; }
    a.db.write(|c| Ok(c.execute("UPDATE job_leases SET until=0", [])?)).unwrap();
    crate::remote::lapsed(&a).unwrap();
    assert_eq!(working.await.unwrap(), 1);
    assert_eq!(waiting(&a).iter().map(|w| w.1.as_str()).collect::<Vec<_>>(), ["waiting"]);
    assert!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM plugin_media", [], |r| r.get::<_, i64>(0))?)).unwrap() == 0);
    // A file comes in parts, and carries on from a part fetched before.
    let key = Machine::of(&home).map(|_| std::fs::read_to_string(home.join("worker.json")).unwrap()).unwrap();
    let key = serde_json::from_str::<Value>(&key).unwrap()["key"].as_str().unwrap().to_string();
    let job = claim(&Client::new(&a), &key).await;
    let f = job["files"]["photo"].clone();
    let original = std::fs::read(crate::stash::picture(&a.data.join("pictures"), f["hash"].as_str().unwrap())).unwrap();
    let cache = t.path().join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join(format!("{}.part", f["hash"].as_str().unwrap())), &original[..3]).unwrap();
    let (b, k, c2, f2) = (base.clone(), key.clone(), cache.clone(), f.clone());
    let got = tokio::task::spawn_blocking(move || crate::machine::fetch(&Server::new(&b, &k), &f2, &c2, 7).unwrap()).await.unwrap();
    assert_eq!(std::fs::read(&got).unwrap(), original);
    // Fetched once: asked again, it is there.
    let (b, k, c2) = (base.clone(), key.clone(), cache.clone());
    assert_eq!(tokio::task::spawn_blocking(move || crate::machine::fetch(&Server::new(&b, &k), &f, &c2, 7).unwrap()).await.unwrap(), got);
    // A plugin in Python needs uv, which the setup line brings: without it, the machine says so.
    install(&a, "fake", &manifest("fake", "0.1.0", "runtime = \"python-3.12\""));
    assert_eq!(round(0).await.unwrap(), 0);
    let state = worker_list(&a)[0].2.clone().unwrap();
    assert!(state.contains("uv is missing"), "{state}");
    // With uv, the plugin gets its Python and then runs its setup with that first on its path. A failing step is
    // shown in its own last words; a new version is tried again at once.
    #[cfg(unix)] {
        use std::os::unix::fs::PermissionsExt;
        let exe = |p: &Path, text: &str| { std::fs::write(p, text).unwrap(); std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap(); };
        std::fs::create_dir_all(home.join("uv")).unwrap();
        exe(&home.join("uv/uv"), "#!/bin/sh\n[ -e \"$(dirname \"$0\")/fail\" ] && { echo 'No Python 3.12 found' >&2; exit 1; }\nfor a; do v=$a; done\nmkdir -p \"$v/bin\"\n");
        std::fs::write(home.join("uv/fail"), "").unwrap();
        let plugin = a.data.join("plugins/fake");
        let version = |v: &str, setup: &str| {
            exe(&plugin.join("setup.sh"), setup);
            install(&a, "fake", &manifest("fake", v, "runtime = \"python-3.12\"\nsetup = \"setup.sh\""));
        };
        let state = || worker_list(&a)[0].2.clone().unwrap();
        version("0.1.1", "#!/bin/sh\n");
        assert_eq!(round(0).await.unwrap(), 0);
        assert!(state().contains("Python 3.12: No Python 3.12 found"), "{}", state());
        std::fs::remove_file(home.join("uv/fail")).unwrap();
        version("0.1.2", "#!/bin/sh\necho 'the models are missing'\nexit 1\n");
        assert_eq!(round(0).await.unwrap(), 0);
        assert!(state().contains("setup.sh: the models are missing"), "{}", state());
        version("0.1.3", "#!/bin/sh\ncase \"$PATH\" in \"$VIRTUAL_ENV/bin\":*) touch set-up;; *) exit 1;; esac\n");
        assert_eq!(round(0).await.unwrap(), 0);
        assert!(home.join("plugins/fake/set-up").exists(), "{}", state());
    }
    // A new program is fetched whole, ready to start.
    let program = { let m = m.clone(); tokio::task::spawn_blocking(move || m.lock().unwrap().fetch_program().unwrap()).await.unwrap() };
    assert_eq!(std::fs::metadata(&program).unwrap().len(), std::fs::metadata(std::env::current_exe().unwrap()).unwrap().len());
}

#[test]
fn a_worker_machine_keeps_its_folder_where_the_system_keeps_a_users_data() {
    use std::ffi::OsString;
    let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|p| p.0 == k).map(|p| OsString::from(p.1));
    let home = |pairs| crate::service::home_in(&env(pairs), false);
    assert_eq!(home(&[("ALCOVA_WORKER_HOME", "/w"), ("HOME", "/h")]).unwrap(), Path::new("/w"));
    assert_eq!(home(&[("XDG_DATA_HOME", "/d"), ("HOME", "/h")]).unwrap(), Path::new("/d/alcova-worker"));
    assert_eq!(home(&[("HOME", "/h")]).unwrap(), Path::new("/h/.local/share/alcova-worker"));
    assert!(home(&[]).is_err());
    let windows = |pairs| crate::service::home_in(&env(pairs), true);
    assert_eq!(windows(&[("LOCALAPPDATA", "/l"), ("HOME", "/h")]).unwrap(), Path::new("/l/alcova-worker"));
    assert!(windows(&[("HOME", "/h")]).is_err());
}

#[test]
fn a_plugin_starts_with_what_the_system_knows() {
    use crate::plugins::{program_in, start_of, venv_programs};
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let put = |n: &str| { std::fs::create_dir_all(d.join(n).parent().unwrap()).unwrap(); std::fs::write(d.join(n), "").unwrap(); };
    let is = |name: &str, windows: bool| program_in(d, name, windows).map(|p| p.file_name().unwrap().to_string_lossy().into_owned());
    // A script of the shell is nothing Windows can start.
    put("run"); put("setup.sh");
    assert_eq!((is("run", false).as_deref(), is("run", true), is("setup.sh", false).as_deref(), is("setup.sh", true)), (Some("run"), None, Some("setup.sh"), None));
    // Beside it, one in Python is, and it alone is enough for every system.
    put("run.py"); put("setup.py"); put("other.py");
    assert_eq!((is("run", false).as_deref(), is("run", true).as_deref(), is("setup.sh", true).as_deref()), (Some("run"), Some("run.py"), Some("setup.py")));
    assert_eq!((is("other", false).as_deref(), is("other", true).as_deref(), is("other.py", false).as_deref(), is("other.py", true).as_deref()), (Some("other.py"), Some("other.py"), Some("other.py"), Some("other.py")));
    put("run.exe");
    assert_eq!((is("run", true).as_deref(), is("run", false).as_deref(), is("none", true)), (Some("run.exe"), Some("run"), None));
    // One in Python starts with the plugin's own.
    assert_eq!(start_of(&d.join("run"), d).unwrap().1, Vec::<String>::new());
    let python = venv_programs(d).join(format!("python{}", std::env::consts::EXE_SUFFIX));
    std::fs::create_dir_all(python.parent().unwrap()).unwrap(); std::fs::write(&python, "").unwrap();
    let (program, args) = start_of(&d.join("run.py"), d).unwrap();
    assert!(program == python && args.last().unwrap().ends_with("run.py") && args.contains(&"utf8".into()), "{program:?} {args:?}");
}

#[test]
fn a_worker_machine_on_a_mac_starts_when_its_user_logs_in() {
    use crate::service::launchd;
    let t = tempfile::tempdir().unwrap();
    let (home, agents) = (t.path().join("a & b"), t.path().join("agents"));
    let said = std::sync::Mutex::new(vec![]);
    let mac = |fails: &'static str| { let said = &said; move |args: &[&str]| { said.lock().unwrap().push(args.join(" ")); !args.contains(&fails) } };
    // With nobody logged in it can't start now, but will.
    assert!(!launchd(&home, &agents, 501, &|_: &[&str]| false).unwrap());
    let file = agents.join("app.alcova.worker.plist");
    assert!(file.exists());
    assert!(launchd(&home, &agents, 501, &mac("bootout")).unwrap());
    assert_eq!(*said.lock().unwrap(), ["launchctl bootout gui/501/app.alcova.worker".to_string(), format!("launchctl bootstrap gui/501 {}", file.display())]);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("a &amp; b/alcova</string><string>worker</string><string>run</string>") && !text.contains("a & b"), "{text}");
}

#[test]
fn a_worker_machine_isnt_taken_over_by_another_server() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("worker.json");
    let is = r#"{"server": "http://one.example:8600", "key": "k", "name": "Upstairs"}"#;
    std::fs::write(&file, is).unwrap();
    let e = crate::machine::join(t.path(), "http://127.0.0.1:9", "CODE", true).unwrap_err().to_string();
    assert!(e.contains("already works for the Alcova at http://one.example:8600") && std::fs::read_to_string(&file).unwrap() == is, "{e}");
    // It notices when the same computer joined again, and only then.
    let m = crate::machine::Machine::of(t.path()).unwrap();
    assert!(!m.joined_again());
    std::fs::write(&file, is.replace("\"k\"", "\"new\"")).unwrap();
    assert!(m.joined_again());
}

#[tokio::test]
async fn a_machine_of_another_system_gets_the_program_released_for_it() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let key = new_worker(&Client::signed_in(&a, "One").await, "fake", "A Mac").await;
    let w = Client::new(&a);
    let (os, arch) = if cfg!(target_os = "macos") { ("linux", "aarch64") } else { ("macos", "aarch64") };
    let hello = || async { w.as_worker(&key, "POST", "/work/hello", Some(json!({"system": {"os": os, "arch": arch, "cpus": 4}, "state": "Ready"}).to_string().into_bytes())).await.json()["program"].as_str().unwrap().to_string() };
    let state = || worker_list(&a)[0].2.clone().unwrap();
    // It is fetched while the machine goes on. Not to be had: the list says so, and it isn't asked for at every word.
    assert_eq!((hello().await, state()), (String::new(), "Ready".into()));
    for _ in 0..200 { hello().await; if state() != "Ready" { break } tokio::time::sleep(std::time::Duration::from_millis(25)).await; }
    assert!(state().starts_with("Needs attention: this version of Alcova couldn't be fetched"), "{}", state());
    // There by now: whoever asks for the program itself gets it, and hears of it from then on.
    let end = if os == "macos" { "mac-arm64.tar.gz" } else { "linux-arm64.tar.gz" };
    crate::programs::tests::released_in(&a.data.join("releases"), end, &crate::programs::tests::tarred(&[("a/alcova", b"the released one")]), None);
    let old = a.data.join("cache/programs/0.0.1");
    std::fs::create_dir_all(&old).unwrap();
    assert_eq!(w.as_worker(&key, "GET", "/work/program", None).await.body, b"the released one");
    assert_eq!((hello().await.len(), state(), old.exists()), (32, "Ready".into(), false));
}

#[cfg(unix)]
#[test]
fn a_worker_that_stops_is_started_again_until_it_is_removed() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let home = t.path();
    // Stops by mistake, then has a new program, then was removed.
    std::fs::write(home.join("alcova"), "#!/bin/sh\ncd \"$ALCOVA_WORKER_HOME\"\necho \"$*\" >> ran\ncase $(wc -l < ran) in *1) exit 3 ;; *2) exit 75 ;; esac\n").unwrap();
    std::fs::set_permissions(home.join("alcova"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(home.join("alcova.old-1.exe"), "").unwrap();
    crate::service::keep(home).unwrap();
    let ran = || std::fs::read_to_string(home.join("ran")).unwrap_or_default();
    assert_eq!((ran().as_str(), home.join("alcova.old-1.exe").exists()), ("worker work\nworker work\nworker work\n", false));
    // While one is at it, another leaves it alone.
    let held = std::fs::File::create(home.join("keeper.lock")).unwrap();
    held.lock().unwrap();
    crate::service::keep(home).unwrap();
    assert_eq!(ran().lines().count(), 3);
    // By itself, what it says goes to a file that doesn't grow for ever.
    let log = std::fs::File::create(home.join("worker.log")).unwrap();
    log.set_len(6 << 20).unwrap();
    crate::service::start(home).unwrap();
    for _ in 0..200 { if ran().lines().count() == 4 { break } std::thread::sleep(std::time::Duration::from_millis(25)); }
    assert!(ran().ends_with("worker run\n") && std::fs::metadata(home.join("worker.log")).unwrap().len() < 1000);
}

#[test]
fn each_system_starts_the_worker_its_own_way_and_forgets_it_when_it_is_removed() {
    use crate::service::{PROGRAM, forget_on, install_on};
    let t = tempfile::tempdir().unwrap();
    let user = t.path().to_path_buf();
    let var = |k: &str| match k { "HOME" | "LOCALAPPDATA" => Some(user.clone().into_os_string()), "USER" => Some("someone".into()), _ => None };
    let said = std::sync::Mutex::new(vec![]);
    let run = |args: &[&str]| { said.lock().unwrap().push(args.join(" ")); args[1] != "bootout" };
    let heard = || std::mem::take(&mut *said.lock().unwrap());
    // Windows: a line for its login, and the program itself right away. Without the line, the caller works.
    let home = user.join("alcova-worker");
    std::fs::create_dir_all(&home).unwrap();
    let put = |home: &Path| { std::fs::write(home.join(PROGRAM), "#!/bin/sh\n").unwrap(); #[cfg(unix)] std::fs::set_permissions(home.join(PROGRAM), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap(); };
    assert!(!install_on("windows", &home, &var, &run).unwrap(), "there is no program to start");
    heard();
    #[cfg(unix)] {
        put(&home);
        assert!(install_on("windows", &home, &var, &run).unwrap() && !install_on("windows", &home, &var, &|_: &[&str]| false).unwrap());
        let line = heard().remove(0);
        assert!(line.starts_with(r"reg add HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v Alcova worker /t REG_SZ") && line.contains(&format!("\"{}\" worker start", home.join(PROGRAM).display())), "{line}");
    }
    forget_on("windows", &home, &var, &run);
    // A second one, in a folder of its own, leaves the first one's line alone.
    forget_on("windows", &user.join("second"), &var, &run);
    let lines = heard();
    assert!(lines[0].ends_with("/v Alcova worker /f") && lines[1].contains("/v Alcova worker ") && lines[0] != lines[1], "{lines:?}");
    // Mac: a login item, which goes when the machine was removed.
    let item = user.join("Library/LaunchAgents/app.alcova.worker.plist");
    assert!(install_on("macos", &home, &var, &run).unwrap() && item.exists());
    forget_on("macos", &home, &var, &run);
    assert!(!item.exists());
    // Linux: a service, which ends well when it was removed and so stays off.
    assert!(install_on("linux", &home, &var, &run).unwrap() && user.join(".config/systemd/user/alcova-worker.service").exists());
    assert!(heard().contains(&"loginctl enable-linger someone".into()));
    forget_on("linux", &home, &var, &run);
    // Elsewhere, or when someone wants none, nothing is installed.
    assert!(!install_on("plan9", &home, &var, &run).unwrap());
    let none = |k: &str| if k == "ALCOVA_WORKER_NO_SERVICE" { Some("1".into()) } else { var(k) };
    assert!(!install_on("linux", &home, &none, &run).unwrap() && heard().is_empty());
}

#[test]
fn a_new_program_takes_the_place_of_the_one_before() {
    let t = tempfile::tempdir().unwrap();
    for text in ["one", "two"] {
        std::fs::write(t.path().join("part"), text).unwrap();
        let p = crate::service::replace(t.path(), &t.path().join("part")).unwrap();
        assert_eq!((std::fs::read_to_string(&p).unwrap().as_str(), p.file_name().unwrap().to_str()), (text, Some(crate::service::PROGRAM)));
    }
}

#[test]
fn a_worker_machine_runs_as_a_users_service_that_starts_again() {
    use crate::service::systemd as service_in;
    let t = tempfile::tempdir().unwrap();
    let said = std::sync::Mutex::new(vec![]);
    let units = t.path().join("units");
    let system = |fails: &'static str| { let said = &said; move |args: &[&str]| { said.lock().unwrap().push(args.join(" ")); !args.contains(&fails) } };
    // Without a user's systemd it does nothing, and the caller works in the foreground.
    assert!(!service_in(t.path(), &units, "someone", &system("show-environment")).unwrap());
    assert!(!units.exists());
    assert!(!service_in(t.path(), &units, "someone", &system("restart")).unwrap());
    said.lock().unwrap().clear();
    assert!(service_in(t.path(), &units, "someone", &system("enable-linger")).unwrap());
    assert_eq!(*said.lock().unwrap(), ["systemctl --user show-environment", "systemctl --user daemon-reload", "systemctl --user enable alcova-worker.service",
        "systemctl --user restart alcova-worker.service", "loginctl enable-linger someone"]);
    let unit = std::fs::read_to_string(units.join("alcova-worker.service")).unwrap();
    assert!(unit.contains("worker run") && unit.contains("Restart=on-failure"), "{unit}");
    // Another worker of the same user gets a service of its own, and the first keeps its name.
    let second = t.path().join("second");
    said.lock().unwrap().clear();
    assert!(service_in(&second, &units, "someone", &system("")).unwrap() && service_in(t.path(), &units, "someone", &system("")).unwrap());
    assert_eq!(std::fs::read_to_string(units.join("alcova-worker.service")).unwrap(), unit);
    let restarted: Vec<String> = said.lock().unwrap().iter().filter(|s| s.contains("restart")).cloned().collect();
    assert!(restarted.len() == 2 && restarted[0].contains("alcova-worker-") && restarted[1].ends_with(" alcova-worker.service"), "{restarted:?}");
}

/// The made-up library with small photos and covers that are there, and a fake plugin that makes them sharper.
async fn sharper(t: &Path) -> Arc<App> {
    let a = library(t, 5);
    let put = |w: u32, h: u32, c: u8| {
        let mut b = std::io::Cursor::new(vec![]);
        image::RgbImage::from_pixel(w, h, image::Rgb([c, 90, 60])).write_to(&mut b, image::ImageFormat::Png).unwrap();
        let k = crate::pictures::Kept::new(&a, b.get_ref()).unwrap();
        a.db.write(|c| k.note(c)).unwrap();
        k.hash
    };
    let (small, large, cover) = (put(40, 60, 10), put(800, 600, 20), put(64, 36, 30));
    a.db.write(|c| {
        c.execute("UPDATE performers SET picture=CASE id WHEN 1 THEN ?1 WHEN 2 THEN ?2 END", [&small, &large])?;
        c.execute("UPDATE scenes SET cover=CASE WHEN id=(SELECT min(id) FROM scenes) THEN ?1 END", [&cover])?;
        // As from Stash, which doesn't say how large they are.
        c.execute("UPDATE pictures SET width=NULL,height=NULL", [])?;
        Ok(())
    }).unwrap();
    assert_eq!(crate::pictures::fill_sizes(&a).unwrap(), 3);
    install(&a, "fake", &manifest("fake", "0.1.0", "").replace("portrait-clip", "better-picture").replace("performer.photo", "picture"));
    a
}

#[tokio::test]
async fn a_sharper_picture_is_used_right_away_and_can_go_back() {
    let t = tempfile::tempdir().unwrap();
    let a = sharper(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    let before = admin.ask("GET", "/performers/1", None).await.json()["picture"].clone();
    // Nothing to do without a plugin.
    let o = admin.ask("GET", "/better-pictures", None).await.json();
    assert!(o["by"].is_null(), "{o}");
    assert_eq!(admin.ask("GET", "/better-pictures/performer/1", None).await.json()["state"], "none");
    assert_eq!(admin.ask("POST", "/better-pictures/performer", Some(json!({}))).await.status, 400);

    turn_on(&admin, json!({})).await;
    let o = admin.ask("GET", "/better-pictures", None).await.json();
    assert_eq!((&o["performers"]["small"], &o["scenes"]["small"], &o["unknown"]), (&json!(1), &json!(1), &json!(0)), "{o}");
    assert_eq!(admin.ask("GET", "/better-pictures/performer/1", None).await.json()["state"], "small");
    assert_eq!(admin.ask("GET", "/better-pictures/performer/2", None).await.json()["state"], "fine");
    // Chosen by hand it may be any size, and it says first how many. One without a photo is passed over.
    let many = async |b: Value| admin.ask("POST", "/better-pictures/performer", Some(b)).await.json();
    assert_eq!(many(json!({"ids": [1, 2], "count": true})).await, json!({"queued": 2, "small": 1, "before": 0, "changed": 0, "without": 0}));
    assert_eq!(many(json!({"ids": [1, 2], "count": true, "small": true})).await["queued"], 1);
    assert_eq!(many(json!({"performers": {}, "count": true})).await["queued"], 2);
    let o = admin.ask("POST", "/better-pictures/scene", Some(json!({"scenes": {}, "count": true}))).await.json();
    assert!(o["queued"] == 1 && o["without"].as_i64() > Some(0), "{o}");
    assert_eq!(admin.ask("POST", "/better-pictures/scene", Some(json!({"performers": {}}))).await.status, 400);
    assert_eq!(admin.ask("GET", "/better-pictures/performer/1", None).await.json()["state"], "small");
    // Stopped before it began, then asked again.
    assert_eq!(admin.ask("POST", "/better-pictures/performer", Some(json!({}))).await.json()["queued"], 1);
    assert_eq!(admin.ask("GET", "/better-pictures/performer/1", None).await.json()["state"], "making");
    assert_eq!(admin.ask("GET", "/better-pictures", None).await.json()["performers"], json!({"small": 0, "making": 1, "made": 0}));
    assert_eq!(admin.ask("DELETE", "/better-pictures/performer", None).await.status, 204);
    assert_eq!(admin.ask("GET", "/better-pictures/performer/1", None).await.json()["state"], "small");
    admin.ask("POST", "/better-pictures/performer", Some(json!({}))).await;
    run(&a);
    assert_eq!(failures(&a), Vec::<String>::new());

    // Made, and in use. Both are there to compare.
    let picture = async || admin.ask("GET", "/performers/1", None).await.json()["picture"].clone();
    let one = async || admin.ask("GET", "/better-pictures/performer/1", None).await.json();
    let now = picture().await;
    assert_ne!(now, before);
    let l = admin.ask("GET", "/better-pictures/performer", None).await.json();
    assert_eq!((&l["total"], &l["items"][0]["width"], &l["items"][0]["picture"], &l["items"][0]["used"]), (&json!(1), &json!(120), &before, &json!(true)), "{l}");
    assert_eq!(admin.ask("GET", "/better-pictures/performer?offset=1", None).await.json()["items"], json!([]));
    let src = l["items"][0]["src"].as_str().unwrap().trim_start_matches("/api/v1").to_string();
    assert_eq!(admin.ask("GET", &src, None).await.status, 200);
    assert_eq!(admin.ask("GET", "/better-pictures/performer/1/0123456789abcdef0123456789abcdef", None).await.status, 404);
    let o = one().await;
    assert_eq!((&o["state"], &o["original"], &o["changed"]), (&json!("kept"), &before, &json!(false)), "{o}");
    assert_eq!(admin.ask("GET", "/better-pictures", None).await.json()["performers"], json!({"small": 0, "making": 0, "made": 1}));

    // Back and forth, as often as one likes. Pressed twice, such as in two windows, nothing more happens.
    assert_eq!(admin.ask("POST", "/better-pictures/performer/1/original", None).await.status, 200);
    assert_eq!((picture().await, one().await["state"].clone()), (before.clone(), json!("ready")));
    assert_eq!(admin.ask("POST", "/better-pictures/performer/1/original", None).await.status, 404);
    assert_eq!(admin.ask("GET", "/better-pictures/performer", None).await.json()["items"][0]["used"], false);
    assert_eq!(admin.ask("POST", "/better-pictures/performer/answer", Some(json!({"keep": [1]}))).await.json()["kept"], 1);
    assert_eq!(picture().await, now);
    assert_eq!(admin.ask("POST", "/better-pictures/performer/answer", Some(json!({"keep": [1]}))).await.json(), json!({"run": null, "kept": 0}));

    // Asked for again it is passed over, until the plugin's settings are others. What is in use stays meanwhile.
    assert_eq!(many(json!({"ids": [1], "changed": true})).await, json!({"queued": 0, "small": 0, "before": 1, "changed": 0, "without": 0}));
    turn_on(&admin, json!({"mode": "good"})).await;
    a.db.write(|c| Ok(c.execute("UPDATE plugin_media SET base='of other settings'", [])?)).unwrap();
    assert_eq!(one().await["changed"], true);
    assert_eq!(many(json!({"ids": [1], "count": true})).await["queued"], 0);
    assert_eq!(many(json!({"ids": [1], "changed": true, "small": true})).await, json!({"queued": 1, "small": 1, "before": 1, "changed": 1, "without": 0}), "by the size of its original");
    assert_eq!((picture().await, one().await["state"].clone()), (now.clone(), json!("making")));
    // Asked twice, it is made once.
    many(json!({"ids": [1], "again": true})).await;
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM jobs WHERE kind='plugin'", [], |r| r.get::<_, i64>(0))?)).unwrap(), 1);
    run(&a);
    assert_eq!(failures(&a), Vec::<String>::new());
    let o = one().await;
    assert_eq!((&o["state"], &o["original"], &o["changed"]), (&json!("kept"), &before, &json!(false)), "made from the original, and not from itself: {o}");
    // Undone, that gives the original and not the one made before.
    let last: i64 = a.db.read(|c| Ok(c.query_row("SELECT max(id) FROM runs", [], |r| r.get(0))?)).unwrap();
    crate::lookup::undo(&a, last, None, None, false).unwrap();
    assert_eq!(picture().await, before);

    // Nothing better came of it this time: what was made before stays, in use or not.
    admin.ask("POST", "/better-pictures/performer/answer", Some(json!({"keep": [1]}))).await;
    turn_on(&admin, json!({"mode": "nothing"})).await;
    many(json!({"ids": [1], "again": true})).await;
    run(&a);
    assert_eq!((picture().await, one().await["state"].clone()), (now.clone(), json!("kept")));

    // Thrown away: it isn't made again with the others, but can still be asked for.
    turn_on(&admin, json!({"mode": "good"})).await;
    admin.ask("POST", "/better-pictures/performer/1/original", None).await;
    assert!(admin.ask("POST", "/better-pictures/performer/answer", Some(json!({"leave": [1]}))).await.json()["run"].is_null());
    assert_eq!(one().await["state"], "left");
    assert_eq!(admin.ask("GET", &src, None).await.status, 404);
    assert_eq!(admin.ask("POST", "/better-pictures/performer", Some(json!({}))).await.json()["queued"], 0);
    assert_eq!(many(json!({"ids": [1], "again": true})).await["queued"], 1);

    // Someone chose another photo while it was made: that one stays.
    a.db.write(|c| Ok(c.execute("UPDATE performers SET picture=(SELECT picture FROM performers WHERE id=2) WHERE id=1", [])?)).unwrap();
    let other = picture().await;
    a.db.write(|c| { let o: String = c.query_row("SELECT options FROM jobs WHERE kind='plugin'", [], |r| r.get(0))?; let ctx = json!({"photo": before, "base": "", "of": "performer", "size": [60, 80], "by": 1, "at": 1, "many": serde_json::from_str::<Value>(&o)?["many"]}); c.execute("DELETE FROM jobs", [])?; Ok(ctx) })
        .map(|ctx| { let d = t.path().join("made"); std::fs::create_dir_all(&d).unwrap(); image::RgbImage::from_pixel(120, 160, image::Rgb([9, 90, 200])).save(d.join("new.png")).unwrap(); crate::better::result(&a, "fake", 1, &ctx, &json!({"media": {"file": "new.png"}}), &d).unwrap() }).unwrap();
    assert_eq!(picture().await, other);
}

#[tokio::test]
async fn sharper_pictures_asked_for_at_once_are_one_change() {
    let t = tempfile::tempdir().unwrap();
    let a = sharper(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    turn_on(&admin, json!({})).await;
    let photos = || a.db.read(|c| Ok(c.prepare("SELECT picture FROM performers WHERE id IN (1,2) ORDER BY id")?.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?)).unwrap();
    let runs = || a.db.read(|c| Ok(c.prepare("SELECT id FROM runs WHERE what='Sharper pictures'")?.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?)).unwrap();
    let before = photos();
    assert_eq!(admin.ask("POST", "/better-pictures/performer", Some(json!({"ids": [1, 2]}))).await.json()["queued"], 2);
    assert_eq!(runs(), Vec::<i64>::new(), "nothing changed yet");
    run(&a);
    let after = photos();
    assert!(after[0] != before[0] && after[1] != before[1]);
    assert_eq!(runs().len(), 1);
    crate::lookup::undo(&a, runs()[0], None, None, false).unwrap();
    assert_eq!(photos(), before);
    // What was asked for before the server knew who: it is made, and changes nothing.
    a.db.write(|c| { c.execute("DELETE FROM plugin_media", [])?; crate::work::add(c, &crate::work::NewJob { kind: "plugin", item: 1, options: json!({"plugin": "fake", "kind": "better-picture", "of": "performer"}), priority: 50, delay_s: 0 }) }).unwrap();
    run(&a);
    assert_eq!((photos(), admin.ask("GET", "/better-pictures/performer/1", None).await.json()["state"].clone()), (before, json!("ready")));
}

#[tokio::test]
async fn a_sharper_cover_is_for_those_who_see_the_scene_and_bad_ones_are_refused() {
    let t = tempfile::tempdir().unwrap();
    let a = sharper(t.path()).await;
    let (admin, member) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    turn_on(&admin, json!({})).await;
    let s: i64 = a.db.read(|c| Ok(c.query_row("SELECT min(id) FROM scenes", [], |r| r.get(0))?)).unwrap();
    for (mode, why) in [("smaller", "is smaller than"), ("square", "another shape"), ("junk", "couldn't be read")] {
        turn_on(&admin, json!({"mode": mode})).await;
        admin.ask("POST", "/better-pictures/scene", Some(json!({"ids": [s]}))).await;
        a.db.write(|c| Ok(c.execute("UPDATE jobs SET attempts=9", [])?)).unwrap();
        run(&a);
        assert_eq!(admin.ask("GET", &format!("/better-pictures/scene/{s}"), None).await.json()["state"], "failed", "{mode}");
        let f = failures(&a);
        assert!(f.len() == 1 && f[0].contains(why), "{mode}: {f:?}");
    }
    turn_on(&admin, json!({"mode": "nothing"})).await;
    admin.ask("POST", "/better-pictures/scene", Some(json!({}))).await;
    run(&a);
    assert_eq!(admin.ask("GET", &format!("/better-pictures/scene/{s}"), None).await.json()["state"], "left");
    turn_on(&admin, json!({"mode": "good"})).await;
    assert_eq!(admin.ask("POST", "/better-pictures/scene", Some(json!({"ids": [s]}))).await.json()["before"], 1);
    admin.ask("POST", "/better-pictures/scene", Some(json!({"ids": [s], "again": true}))).await;
    run(&a);
    let cover = |a: &App| a.db.read(|c| Ok(c.query_row("SELECT cover FROM scenes WHERE id=?1", [s], |r| r.get::<_, String>(0))?)).unwrap();
    let sharp = cover(&a);
    assert_eq!(admin.ask("GET", &format!("/better-pictures/scene/{s}"), None).await.json()["state"], "kept");
    let last: i64 = a.db.read(|c| Ok(c.query_row("SELECT max(id) FROM runs", [], |r| r.get(0))?)).unwrap();
    crate::lookup::undo(&a, last, None, None, false).unwrap();
    assert_ne!(cover(&a), sharp);
    // Who can't edit gets nothing, and a scene that isn't there doesn't exist.
    assert_eq!(member.ask("GET", "/better-pictures", None).await.status, 403);
    assert_eq!(admin.ask("GET", "/better-pictures/scene/99999", None).await.status, 404);
    assert_eq!(admin.ask("POST", "/better-pictures/scene", Some(json!({"ids": [99999]}))).await.status, 404);
}

#[tokio::test]
async fn a_sharper_picture_says_what_it_waits_for() {
    let t = tempfile::tempdir().unwrap();
    let a = sharper(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    turn_on(&admin, json!({})).await;
    assert_eq!(admin.ask("PUT", "/plugins/fake", Some(json!({"place": "away"}))).await.status, 200);
    assert_eq!(admin.ask("POST", "/better-pictures/performer", Some(json!({"ids": [1]}))).await.json()["queued"], 1);
    let says = async || { let o = admin.ask("GET", "/better-pictures/performer/1", None).await.json(); assert_eq!(o["state"], "making"); assert_eq!(admin.ask("GET", "/better-pictures", None).await.json()["waits"], o["waits"]); o["waits"].as_str().unwrap_or("").to_string() };
    assert!(says().await.starts_with("No computer is chosen"));
    let worker = |id: i64, state: &str, seen: i64| a.db.write(|c| { c.execute("INSERT OR REPLACE INTO workers(id,name,created_at,state,seen_at,system) VALUES(?1,'Box',0,?2,?3,'{}')", rusqlite::params![id, state, seen])?; c.execute("INSERT OR IGNORE INTO plugin_workers(plugin,worker) VALUES('fake',?1)", [id])?; Ok(()) }).unwrap();
    let now = crate::db::now();
    worker(1, "Setting up fake", now);
    assert!(says().await.contains("is setting up the plugin"));
    worker(1, "Needs attention: other couldn't be set up (no); fake couldn't be set up (its disk is full)", now);
    assert!(says().await.starts_with("The disk of the computer"));
    worker(1, "Needs attention: fake couldn't be set up (setup.sh: no models here)", now);
    assert!(says().await.starts_with("The plugin couldn't be set up"));
    worker(1, "Ready", 1);
    assert!(says().await.contains("isn't answering"));
    // One that is ready is enough: then it is only its turn.
    worker(2, "Ready", now);
    assert_eq!(says().await, "");
    // Stopping another one's leaves it.
    admin.ask("DELETE", "/better-pictures/performer?id=2", None).await;
    assert_eq!(says().await, "");
    assert_eq!(admin.ask("DELETE", "/better-pictures/performer?id=1", None).await.status, 204);
    assert_eq!(admin.ask("GET", "/better-pictures/performer/1", None).await.json()["state"], "small");
}

#[tokio::test]
async fn new_pictures_are_made_sharper_by_themselves_only_when_that_was_chosen() {
    let t = tempfile::tempdir().unwrap();
    let a = sharper(t.path()).await;
    let admin = Client::signed_in(&a, "One").await;
    assert_eq!(admin.ask("PUT", "/plugins/fake", Some(json!({"on": true}))).await.status, 200);
    let waiting = || a.db.read(|c| Ok(c.prepare("SELECT json_extract(options,'$.of')||item FROM jobs WHERE kind='plugin' AND state='waiting' ORDER BY 1")?.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?)).unwrap();
    let sql = |s: &str| a.db.write(|c| Ok(c.execute_batch(s)?)).unwrap();
    let scene: i64 = a.db.read(|c| Ok(c.query_row("SELECT min(id) FROM scenes", [], |r| r.get(0))?)).unwrap();
    // All three came an hour ago. That nobody asked for it means that nothing is made.
    let came = |ago: i64| sql(&format!("INSERT OR REPLACE INTO sources VALUES('performer',1,'picture','x',unixepoch()-{ago}),('performer',2,'picture','x',unixepoch()-{ago}),('scene',{scene},'cover','file',unixepoch()-{ago})"));
    came(3600); plugins::passes(&a).unwrap(); assert_eq!(waiting(), Vec::<String>::new());

    // Turned on, it counts from now: what was there stays as it is. A client can't say another time.
    let set = async |s: Value| { let r = admin.ask("PUT", "/plugins/fake", Some(json!({"selection": s}))).await; assert_eq!(r.status, 200); r.json()["selection"].clone() };
    let s = set(json!({"covers": "all", "photos": "small", "covers_since": 5})).await;
    assert!(s["covers_since"].as_i64().unwrap() > 1000 && s["photos_since"].is_i64(), "{s}");
    plugins::passes(&a).unwrap(); assert_eq!(waiting(), Vec::<String>::new());
    // Only the small photo, and the cover. One that is only just there waits a moment, as a service may bring a better one.
    sql("UPDATE plugins SET selection=json_set(selection,'$.covers_since',unixepoch()-7200,'$.photos_since',unixepoch()-7200)");
    came(1); plugins::passes(&a).unwrap(); assert_eq!(waiting(), Vec::<String>::new());
    came(3600); plugins::passes(&a).unwrap(); plugins::passes(&a).unwrap();
    assert_eq!(waiting(), ["performer1".to_string(), format!("scene{scene}")]);
    // Chosen again, the time it counts from stays.
    let s = set(json!({"covers": "all", "photos": "all"})).await;
    assert!(s["covers_since"].as_i64().unwrap() < crate::db::now() - 7000, "{s}");
    run(&a); assert_eq!(failures(&a), Vec::<String>::new());
    plugins::passes(&a).unwrap(); run(&a); assert_eq!(failures(&a), Vec::<String>::new());

    // What came in by itself is one change. Taken back, it isn't made again.
    let runs: Vec<(i64, i64)> = a.db.read(|c| Ok(c.prepare("SELECT id,(SELECT count(*) FROM run_people WHERE run_id=r.id)+(SELECT count(*) FROM run_scenes WHERE run_id=r.id) FROM runs r WHERE what='New pictures made sharper'")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)).unwrap();
    assert_eq!(runs.iter().map(|r| r.1).collect::<Vec<_>>(), [3]);
    assert_eq!(admin.ask("POST", &format!("/runs/{}/undo", runs[0].0), Some(json!({}))).await.status, 200);
    came(1800); plugins::passes(&a).unwrap(); assert_eq!(waiting(), Vec::<String>::new());
    // Off again, nothing is kept of it.
    let s = set(json!({})).await; assert_eq!((&s["covers"], &s["covers_since"]), (&Value::Null, &Value::Null), "{s}");
}
