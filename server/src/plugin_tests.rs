//! Worker plugins and the clips they make: a fake plugin, played by a test, makes clips with ffmpeg in every good and
//! bad shape, and misbehaves on request.
use crate::media::ClipFacts;
use crate::plugins::{self, Permissions, parse_manifest};
use crate::tests::{Client, library};
use crate::{App, work};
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
            "long" => result(make("clip.mp4", "testsrc2=size=512x342:rate=15:duration=8", &h264)),
            "wide" => result(make("clip.mp4", "testsrc2=size=512x256:rate=15:duration=3", &h264)),
            "small" => result(make("clip.mp4", "testsrc2=size=192x128:rate=15:duration=3", &h264)),
            "fast" => result(make("clip.mp4", "testsrc2=size=512x342:rate=60:duration=3", &h264)),
            "rgb" => result(make("clip.mp4", "testsrc2=size=512x342:rate=15:duration=3", &["-c:v", "libx264rgb", "-pix_fmt", "rgb24"])),
            "big" => { std::fs::write(out.join("clip.mp4"), vec![0u8; 500 << 10]).unwrap(); result(json!({"file": "clip.mp4"})) }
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

fn which(program: &str) -> String {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join(program)).find(|p| p.is_file()).expect("ffmpeg on the path").display().to_string()
}

fn manifest(id: &str, version: &str, extra: &str) -> String {
    format!("manifest = 1\nid = \"{id}\"\nname = \"Fake portraits\"\nversion = \"{version}\"\nprotocol = 1\ncommand = \"fake\"\nadds = [\"portrait-clip\"]\nreads = [\"performer.photo\"]\nstore = \"10 MB\"\n{extra}\n[settings]\nmode = \"good\"\nffmpeg = \"\"\n")
}
fn install(a: &App, id: &str, text: &str) {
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
fn run(a: &Arc<App>) { work::finish(a) }
fn failures(a: &App) -> Vec<String> {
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
    // Help says what a setting does, one short line each, and only for settings it has.
    let helped = |h: &str| parse_manifest(&format!("{ok}\n[help]\nmode = \"{h}\"\n"));
    assert_eq!(helped("How it behaves").unwrap().help["mode"], "How it behaves");
    assert!(helped(&"x".repeat(121)).unwrap_err().contains("120"));
    assert!(parse_manifest(&format!("{ok}\n[help]\ncolour = \"Red\"\n")).unwrap_err().contains("colour"));
    for (s, n) in [("2 KB", 2000), ("1.5 GB", 1_500_000_000), ("1 TB", 1_000_000_000_000)] {
        assert_eq!(parse_manifest(&ok.replace("10 MB", s)).unwrap().permissions.store, Some(n));
    }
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
                         ("big", "more than 400 KB"), ("junk", "couldn't be read"), ("absent", "isn't there"), ("escape", "named no file"), ("fails", "found nothing")] {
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
        let f = failures(&a);
        assert!(f.len() == 1 && f[0].contains(says), "{startup}: {f:?}");
        admin.ask("PUT", "/plugins/fake", Some(json!({"on": false}))).await;
    }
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
