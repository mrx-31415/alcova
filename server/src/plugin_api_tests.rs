//! Requests plugins answer themselves: the example in fixtures/apis as it is, and one played by a test that does all wrong.
use crate::auth;
use crate::plugins;
use crate::tests::{Client, library};
use crate::{App, plugin_api};
use axum::http::StatusCode;
use serde_json::{Value, json};
use std::time::Duration;

/// Plays the program: what it does is in the question.
#[test]
#[ignore = "started by the tests below"]
fn plays_a_plugin() {
    use std::io::{BufRead, Write};
    let say = |v: &str| { let mut o = std::io::stdout().lock(); let _ = writeln!(o, "{v}"); let _ = o.flush(); };
    match std::fs::read_to_string("startup").unwrap_or_default().trim() {
        "old" => say(r#"{"type":"ready","protocol":7}"#), "chatter" => say(r#"{"type":"missing","id":"r-1"}"#), "ends" => std::process::exit(3),
        _ => say(r#"{"type":"ready","protocol":1}"#),
    }
    let (mut start, mut told, mut open) = (json!({}), json!(null), json!(null));
    for l in std::io::stdin().lock().lines().map_while(Result::ok) {
        let m: Value = serde_json::from_str(&l).unwrap();
        if m["type"] == "serve" { start = m; continue }
        // What Alcova says goes to who asked for it, or is kept for whoever asks what was told.
        if m["type"] == "told" { if m["id"] == "late" { told = m; } else { say(&json!({"type": "answer", "id": open, "output": {"said": m.to_string()}}).to_string()); } continue }
        let answer = |v: Value| json!({"type": "answer", "id": m["id"], "output": v}).to_string();
        match m["input"]["do"].as_str().unwrap_or("") {
            "who" => say(&answer(json!({"said": m["person"]}))),
            "strength" => say(&answer(json!({"said": start["settings"]["strength"].to_string()}))),
            "scenes" => say(&answer(json!({"scenes": m["input"]["list"]}))),
            "one" => say(&answer(json!({"one": m["input"]["list"][0]}))),
            "wrong" => say(&answer(json!({"said": 5}))),
            "more" => say(&answer(json!({"said": "x", "extra": 1}))),
            "twice" => { say(&answer(json!({"said": "first"}))); say(&answer(json!({"said": "second"}))); }
            "slow" => { let (a, id) = (answer(json!({"said": "slow"})), m["id"].clone()); std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(400)); let _ = id; println!("{a}"); let _ = std::io::stdout().flush(); }); }
            "ask" => { open = m["id"].clone(); say(&json!({"type": "ask", "id": "now", "for": m["id"], "of": m["input"]["of"], "input": m["input"]["with"]}).to_string()); }
            // Asks for someone it has answered already.
            "learn" => { say(&answer(json!({"said": "yes"}))); say(&json!({"type": "ask", "id": "late", "for": m["id"], "of": "visual.now"}).to_string()); }
            "told" => say(&answer(json!({"said": told.to_string()}))),
            "other" => { open = m["id"].clone(); say(&json!({"type": "ask", "id": "now", "for": "r-9999", "of": "visual.now"}).to_string()); }
            "nonsense" => say("hello"),
            "ends" => { eprintln!("the disk is full"); std::process::exit(1) }
            "huge" => say(&answer(json!({"said": "x".repeat(5 << 20)}))),
            // Hangs: it doesn't even read what comes next.
            "hangs" => std::thread::sleep(Duration::from_secs(60)),
            // Says nothing about this one, and goes on with others.
            _ => {}
        }
    }
    std::fs::write("ended", "well").unwrap();
}

fn put(a: &App, id: &str, name: &str, text: &str) { let d = a.data.join("plugins").join(id); std::fs::create_dir_all(&d).unwrap(); std::fs::write(d.join(name), text).unwrap(); }
pub(crate) fn played(a: &App) {
    put(a, "played", "plugin.toml", "manifest = 1\nid = \"played\"\nname = \"Played\"\nversion = \"1.0.0\"\nprotocol = 1\nadds = [\"api\"]\nreads = [\"visual.frames\", \"tags\", \"vision.answers\", \"scene.groups\"]\napi = \"api.json\"\nserve = \"played\"\n[settings]\nstrength = 1\n");
    let out = json!({"type": "object", "properties": {"said": {"type": "string"}, "one": {"type": "integer", "format": "scene"}, "scenes": {"type": "array", "items": {"type": "integer", "format": "scene"}}}});
    let into = json!({"type": "object", "required": ["do"], "properties": {"do": {"type": "string"}, "list": {"type": "array", "items": {"type": "integer"}}, "of": {"type": "string"}, "with": {"type": "object", "additionalProperties": true}}});
    put(a, "played", "api.json", &json!({
        "do": {"summary": "Do something", "for": "everyone", "in": into, "out": out},
        "look": {"summary": "Look at something", "for": "everyone", "reads": true, "in": into, "out": out},
        "edit": {"summary": "For editors", "for": "editors", "in": into, "out": out},
        "manage": {"summary": "For administrators", "for": "administrators", "in": into, "out": out},
    }).to_string());
}
async fn turn(c: &Client<'_>, id: &str, change: Value) { let r = c.ask("PUT", &format!("/plugins/{id}"), Some(change)).await; assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body)); }
async fn ask(c: &Client<'_>, at: &str, input: Value) -> (u16, Value) { let r = c.ask("POST", &format!("/plugins/{at}"), Some(input)).await; (r.status.as_u16(), r.json()) }
async fn said(c: &Client<'_>, input: Value) -> (u16, Value) { let (s, v) = ask(c, "played/api/do", input).await; (s, if s == 200 { v["said"].clone() } else { v["error"]["code"].clone() }) }

#[tokio::test]
async fn answers_are_checked_and_a_program_that_fails_harms_nobody() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 10);
    played(&a);
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    // Off, it isn't there, for anyone.
    assert_eq!(said(&one, json!({"do": "who"})).await.0, 404);
    turn(&one, "played", json!({"on": true})).await;
    // Each person has a name of their own here, that stays.
    let (x, y) = (said(&one, json!({"do": "who"})).await.1, said(&two, json!({"do": "who"})).await.1);
    assert!(x != y && x == said(&one, json!({"do": "who"})).await.1 && x.as_str().unwrap().starts_with("p-"));
    // Someone new who gets the number of someone who is gone isn't taken for them.
    a.db.write(|c| Ok(c.execute("UPDATE profiles SET created_at=created_at+9 WHERE name='Two'", [])?)).unwrap();
    assert_ne!(said(&two, json!({"do": "who"})).await.1, y);
    // What goes in.
    for bad in [json!({}), json!({"do": 5}), json!({"do": "who", "else": 1}), json!({"do": "who", "list": ["a"]}), json!({"do": "who", "list": [1.5]})] { assert_eq!(said(&one, bad.clone()).await, (400, json!("invalid")), "{bad}"); }
    assert_eq!(ask(&one, "played/api/none", json!({"do": "who"})).await.0, 404);
    // What comes out.
    assert_eq!(said(&one, json!({"do": "wrong"})).await, (502, json!("plugin_failed")));
    assert_eq!(said(&one, json!({"do": "more"})).await, (502, json!("plugin_failed")));
    assert_eq!(said(&one, json!({"do": "twice"})).await, (200, json!("first")));
    // The second answer went to nobody, and the program runs on.
    assert_eq!((said(&one, json!({"do": "who"})).await.1, a.serving.running()), (x.clone(), 1));
    // Several at once, and a slow one keeps nobody waiting.
    let first = std::sync::Mutex::new(vec![]);
    let (slow, quick) = tokio::join!(async { let r = said(&one, json!({"do": "slow"})).await; first.lock().unwrap().push("slow"); r }, async { let r = said(&one, json!({"do": "who"})).await; first.lock().unwrap().push("quick"); r });
    assert!(slow == (200, json!("slow")) && quick.0 == 200, "{slow:?} {quick:?}");
    assert_eq!(*first.lock().unwrap(), ["quick", "slow"]);
    // One that isn't answered ends by itself, and the next starts the program again if it says nothing at all.
    assert_eq!(said(&one, json!({"do": "nothing"})).await, (504, json!("too_slow")));
    assert_eq!(said(&one, json!({"do": "who"})).await.1, x);
    assert_eq!(said(&one, json!({"do": "hangs"})).await.0, 504);
    for (what, code) in [("nonsense", 502), ("who", 200)] { assert_eq!(said(&one, json!({"do": what})).await.0, code, "{what}"); }
    // After four starts in a minute it rests.
    assert_eq!(said(&one, json!({"do": "ends"})).await.0, 502);
    let r = ask(&one, "played/api/do", json!({"do": "who"})).await;
    assert!(r.0 == 502 && r.1["error"]["message"].as_str().unwrap().contains("rests"), "{r:?}");
}

#[tokio::test]
async fn what_someone_cannot_see_is_neither_asked_nor_told() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 10);
    played(&a);
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    turn(&one, "played", json!({"on": true, "settings": {"strength": 3}})).await;
    // Every fifth scene is in a library that only One sees, and 99 is nobody's.
    let list = json!({"do": "scenes", "list": [1, 5, 2, 10, 99]});
    assert_eq!((ask(&one, "played/api/do", list.clone()).await, ask(&two, "played/api/do", list).await), ((200, json!({"scenes": [1, 5, 2, 10]})), (200, json!({"scenes": [1, 2]}))));
    assert_eq!((ask(&one, "played/api/do", json!({"do": "one", "list": [5]})).await.0, ask(&two, "played/api/do", json!({"do": "one", "list": [5]})).await.0), (200, 404));
    // Who may ask what.
    a.db.write(|c| Ok(c.execute("UPDATE people SET can_edit=0 WHERE name='Two'", [])?)).unwrap();
    let who = json!({"do": "who"});
    for (r, w, code) in [("edit", &one, 200), ("manage", &one, 200), ("edit", &two, 403), ("manage", &two, 403), ("look", &two, 200)] { assert_eq!(ask(w, &format!("played/api/{r}"), who.clone()).await.0, code, "{r}"); }
    // A key that only reads may ask what changes nothing.
    a.db.write(|c| Ok(c.execute("INSERT INTO api_keys(person_id,name,scope,hash,created_at) VALUES(1,'k','read',?1,0)", [auth::hash("made-up")])?)).unwrap();
    let key = Client { key: Some("made-up".into()), ..Client::new(&a) };
    assert_eq!((ask(&key, "played/api/look", who.clone()).await.0, ask(&key, "played/api/do", who.clone()).await.0, key.ask("PUT", "/plugins/played", Some(json!({"on": false}))).await.status.as_u16()), (200, 403, 403));
    // The description: each person's own, and nothing about plugins for a stranger.
    let paths = |v: Value| -> Vec<String> { v["paths"].as_object().unwrap().keys().filter_map(|k| Some(k.strip_prefix("/api/v1/plugins/played/api/")?.to_string())).collect() };
    let (mine, theirs, stranger) = (one.ask("GET", "/openapi.json", None).await.json(), two.ask("GET", "/openapi.json", None).await.json(), Client::new(&a).ask("GET", "/openapi.json", None).await.json());
    let op = &mine["paths"]["/api/v1/plugins/played/api/do"]["post"];
    assert_eq!((&op["tags"], &op["summary"], &op["requestBody"]["content"]["application/json"]["schema"]["additionalProperties"]), (&json!(["Played"]), &json!("Do something"), &json!(false)));
    assert_eq!((paths(mine), paths(theirs), paths(stranger.clone())), (["do", "edit", "look", "manage"].map(String::from).to_vec(), ["do", "look"].map(String::from).to_vec(), vec![]));
    assert_eq!(stranger, serde_json::from_str::<Value>(&crate::serve::description()).unwrap());
    // Another setting starts it again, and off ends it without killing it.
    assert_eq!(ask(&one, "played/api/do", json!({"do": "strength"})).await.1["said"], "3");
    turn(&one, "played", json!({"settings": {"strength": 4}})).await;
    assert_eq!(ask(&one, "played/api/do", json!({"do": "strength"})).await.1["said"], "4");
    let ended = plugins::folder(&a, "played").join("ended");
    std::fs::remove_file(&ended).unwrap();
    turn(&one, "played", json!({"on": false})).await;
    assert!(ended.exists() && a.serving.running() == 0);
    assert_eq!((ask(&one, "played/api/do", who).await.0, paths(one.ask("GET", "/openapi.json", None).await.json()).len()), (404, 0));
}

#[tokio::test]
async fn one_that_starts_wrongly_says_so_and_an_idle_one_rests() {
    let t = tempfile::tempdir().unwrap();
    drop(library(t.path(), 5));
    let a = App::open(t.path(), crate::serve::Config { timings: true, ..Default::default() }, false).unwrap();
    played(&a);
    let one = Client::signed_in(&a, "One").await;
    turn(&one, "played", json!({"on": true})).await;
    for (how, why) in [("old", "speaks protocol 7"), ("chatter", "didn't start by saying"), ("ends", "stopped before it was ready")] {
        put(&a, "played", "startup", how);
        let r = ask(&one, "played/api/do", json!({"do": "who"})).await;
        assert!(r.0 == 502 && r.1["error"]["message"].as_str().unwrap().contains(why), "{how}: {r:?}");
    }
    put(&a, "played", "startup", "");
    // Started for a page that may come, it is the one that answers, and starting it again changes nothing.
    let start = async |id: &str| one.ask("POST", &format!("/plugins/{id}/start"), None).await.status.as_u16();
    assert_eq!((start("played").await, a.serving.running()), (204, 1));
    assert_eq!((start("played").await, start("none").await, a.serving.running()), (204, 204, 1));
    assert_eq!(said(&one, json!({"do": "who"})).await.0, 200);
    let took = one.ask("GET", "/server/timings", None).await.json().to_string();
    assert!(took.contains("POST /plugins/played/api/do") && !took.contains("{request}"), "{took}");
    a.serving.rest_after(Duration::from_secs(60)); assert_eq!(a.serving.running(), 1);
    a.serving.rest_after(Duration::ZERO); assert_eq!(a.serving.running(), 0);
}

#[test]
fn requests_that_make_no_sense_are_refused_with_a_reason() {
    let t = tempfile::tempdir().unwrap();
    let manifest = |more: &str| plugins::parse_manifest(&format!("manifest = 1\nid = \"p\"\nname = \"P\"\nversion = \"1\"\nprotocol = 1\n{}{more}", if more.contains("reads") { "" } else { "reads = []\n" }));
    let m = manifest("adds = [\"api\"]\napi = \"a.json\"\nserve = \"s\"").unwrap();
    for (bad, why) in [("adds = [\"api\"]", "names two files"), ("adds = [\"api\"]\napi = \"../a.json\"\nserve = \"s\"", "names two files"), ("adds = [\"api\"]\napi = \"a.json\"\nserve = \"s\"\ncommand = \"c\"", "has no command"), ("adds = [\"moments\"]\ncommand = \"c\"\nreads = [\"scene.video\", \"visual.frames\"]", "Only a plugin that adds an api can read"), ("adds = [\"screens\"]\nscreens = [\"x\"]\nserve = \"s\"", "Only a plugin that adds an api")] {
        let e = manifest(bad).unwrap_err(); assert!(e.contains(why), "{bad}: {e}");
    }
    let read = |v: Value| { std::fs::write(t.path().join("a.json"), v.to_string()).unwrap(); plugin_api::read(t.path(), &m) };
    let with = |s: Value| json!({"x": {"summary": "X", "for": "everyone", "in": {"type": "object", "properties": {"v": s}}}});
    assert!(plugin_api::read(t.path(), &m).unwrap_err().contains("isn't there"));
    for (v, why) in [(json!({}), "1 to 40"), (json!({"Not This": {"summary": "X", "for": "everyone"}}), "lowercase"), (json!({"x": {"summary": "", "for": "everyone"}}), "one line"), (json!({"x": {"summary": "X", "for": "everyone", "out": {"type": "string"}}}), "out must be of type object"),
        (with(json!({})), "in.v needs a type"), (with(json!({"type": "date"})), "needs a type"), (with(json!({"type": "string", "pattern": "a"})), "pattern, which Alcova doesn't know"), (with(json!({"type": "string", "minimum": 1})), "minimum doesn't make sense"),
        (with(json!({"type": "array"})), "doesn't say of what"), (with(json!({"type": "integer", "format": "performer"})), "format doesn't make sense"), (with(json!({"type": "object", "required": ["a"]})), "required doesn't make sense"), (with(json!(5)), "must be an object")] {
        let e = read(v.clone()).unwrap_err(); assert!(e.contains(why), "{v}: {e}");
    }
    let mut deep = json!({"type": "string"}); for _ in 0..13 { deep = json!({"type": "array", "items": deep}); }
    assert!(read(with(deep)).unwrap_err().contains("too deep"));
    assert!(read(with(json!({"type": ["string", "null"], "maxLength": 5, "enum": ["a", null], "description": "V", "example": "a"}))).is_ok());
}
#[test]
fn a_file_of_requests_is_checked_once_and_again_when_it_says_something_else() {
    let t = tempfile::tempdir().unwrap();
    let m = plugins::parse_manifest("manifest = 1\nid = \"p\"\nname = \"P\"\nversion = \"1\"\nprotocol = 1\nreads = []\nadds = [\"api\"]\napi = \"a.json\"\nserve = \"s\"").unwrap();
    let (file, read) = (t.path().join("a.json"), || plugin_api::read(t.path(), &m));
    let says = |name: &str| std::fs::write(&file, json!({name: {"summary": "X", "for": "everyone"}}).to_string()).unwrap();
    says("one");
    let first = read().unwrap();
    assert!(std::sync::Arc::ptr_eq(&first, &read().unwrap()), "the same file was checked again");
    // As long as before and saved in the same moment, so neither its size nor its time tells.
    let at = std::fs::metadata(&file).unwrap().modified().unwrap();
    says("two");
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(at).unwrap();
    assert_eq!(read().unwrap().keys().collect::<Vec<_>>(), ["two"]);
    std::fs::write(&file, "{").unwrap();
    assert!(read().is_err());
    says("two"); assert!(read().is_ok());
    std::fs::remove_file(&file).unwrap();
    assert!(read().unwrap_err().contains("isn't there"));
}

/// The example, as someone would write it.
#[cfg(unix)]
#[tokio::test]
async fn the_example_keeps_notes_and_a_copy_of_them_outlives_it() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 10);
    let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/apis/scene-notes");
    let to = plugins::folder(&a, "scene-notes");
    std::fs::create_dir_all(&to).unwrap();
    for f in std::fs::read_dir(from).unwrap().flatten() { std::fs::copy(f.path(), to.join(f.file_name())).unwrap(); }
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    turn(&one, "scene-notes", json!({"on": true})).await;
    let add = |request: &str, scene: i64, text: &str| json!({"request": request, "scene": scene, "text": text});
    let first = ask(&two, "scene-notes/api/add-note", add("a", 2, "The kite scene")).await;
    assert_eq!(first, (200, json!({"note": 1})));
    // The same request again changes nothing, and the other person's word for one is their own.
    assert_eq!(ask(&two, "scene-notes/api/add-note", add("a", 2, "The kite scene")).await, first);
    let theirs = ask(&one, "scene-notes/api/add-note", add("a", 5, "Hidden from Two")).await.1;
    assert_ne!(theirs, first.1);
    assert_eq!((ask(&two, "scene-notes/api/add-note", add("b", 5, "x")).await.0, ask(&two, "scene-notes/api/add-note", add("b", 2, "  ")).await), (404, (409, json!({"error": {"code": "refused", "message": "A note needs words", "field": null}}))));
    let notes = |v: Value| v["notes"].as_array().unwrap().len();
    assert_eq!((notes(ask(&two, "scene-notes/api/notes", json!({})).await.1), notes(ask(&two, "scene-notes/api/notes", json!({"scene": 3})).await.1)), (1, 0));
    assert_eq!(ask(&two, "scene-notes/api/remove-note", theirs).await.0, 404);
    // Off and on again, all is there. A day later there is a copy, and one more only when something changed.
    turn(&one, "scene-notes", json!({"on": false})).await; turn(&one, "scene-notes", json!({"on": true})).await;
    assert_eq!(notes(ask(&two, "scene-notes/api/notes", json!({})).await.1), 1);
    let copies = || { let mut l: Vec<_> = std::fs::read_dir(plugin_api::copies(&a, "scene-notes")).into_iter().flatten().flatten().map(|e| e.path()).collect(); l.sort(); l };
    assert_eq!(copies().len(), 1);
    ask(&two, "scene-notes/api/add-note", add("c", 1, "Later")).await;
    turn(&one, "scene-notes", json!({"on": false})).await;
    assert!(plugin_api::copy(&a, "scene-notes", "0.1.0", false).unwrap().is_none(), "one a day");
    assert!(plugin_api::copy(&a, "scene-notes", "0.2.0", false).unwrap().is_some(), "another version comes");
    assert!(plugin_api::copy(&a, "scene-notes", "0.3.0", true).unwrap().is_none(), "nothing changed");
    for i in 0..6 { std::fs::write(to.join("store/more"), "x".repeat(i + 1)).unwrap(); assert!(plugin_api::copy(&a, "scene-notes", "0.2.0", true).unwrap().is_some()); }
    assert_eq!(copies().len(), 5);
    // Removed, the last copy has it all.
    std::fs::remove_file(to.join("store/more")).unwrap();
    assert_eq!(one.ask("DELETE", "/plugins/scene-notes", None).await.status, StatusCode::NO_CONTENT);
    assert!(!to.exists());
    let last = rusqlite::Connection::open(copies().last().unwrap().join("notes.sqlite")).unwrap();
    assert_eq!(last.query_row("SELECT count(*) FROM notes", [], |r| r.get::<_, i64>(0)).unwrap(), 3);
}

/// While it answers someone, and shortly after, a program gets what that person would get.
#[tokio::test]
async fn a_program_asks_alcova_as_the_person_it_answers() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    a.db.write(|c| Ok(c.execute_batch("UPDATE files SET duration=95,missing_since=NULL; DELETE FROM jobs")?)).unwrap();
    a.index.load(&a.db).unwrap();
    crate::plugin_tests::install(&a, "eyes", &crate::visual_tests::manifest("eyes", 'a'));
    played(&a);
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    for p in ["eyes", "played"] { turn(&one, p, json!({"on": true})).await; }
    let asks = async |c: &Client<'_>, of: &str, with: Value| -> Value { let (s, v) = said(c, json!({"do": "ask", "of": of, "with": with})).await; assert_eq!(s, 200, "{v}"); let v: Value = serde_json::from_str(v.as_str().unwrap()).unwrap(); if v["error"].is_null() { v["output"].clone() } else { v["error"].clone() } };
    // Nothing is indexed yet.
    assert_eq!(asks(&one, "visual.now", json!({})).await["profile"], Value::Null);
    assert_eq!(one.ask("POST", "/visual/indexing", Some(json!({"plugin": "eyes", "query": {}}))).await.status, StatusCode::OK);
    crate::plugin_tests::run(&a);
    let (now, theirs) = (asks(&one, "visual.now", json!({})).await, asks(&two, "visual.now", json!({})).await);
    let p = now["profile"].as_i64().unwrap();
    assert!(theirs["profile"] == p && now["scope"] != theirs["scope"] && now == asks(&one, "visual.now", json!({})).await);
    // A first sample: every fifth scene is hidden from Two, and what is left out stays out.
    let scenes = |v: &Value| { let mut l: Vec<i64> = v["scenes"].as_array().unwrap_or_else(|| panic!("{v}")).iter().map(|s| s["scene"].as_i64().unwrap()).collect(); l.sort(); l };
    let all = asks(&two, "visual.sample", json!({"profile": p, "exclude": [1, 2], "limit": 100, "views": 2})).await;
    assert_eq!(scenes(&all), (3..=20).filter(|s| s % 5 != 0).collect::<Vec<_>>());
    assert_eq!((scenes(&asks(&one, "visual.sample", json!({"profile": p, "limit": 100})).await).len(), asks(&one, "visual.sample", json!({"profile": p, "limit": 3})).await["scenes"].as_array().unwrap().len()), (20, 3));
    // Only those that fit, and it says so. Nobody learns of a hidden scene that way.
    let few = json!({"field": "tags", "op": "any", "value": [4, 11], "children": true});
    let of = async |c: &Client<'_>| { let mut l: Vec<i64> = c.ask("POST", "/scenes/query", Some(json!({"filter": few, "limit": 100}))).await.json()["items"].as_array().unwrap().iter().map(|s| s["id"].as_i64().unwrap()).collect(); l.sort(); l };
    for c in [&one, &two] { let s = asks(c, "visual.sample", json!({"profile": p, "filter": few, "limit": 100})).await; assert_eq!((scenes(&s), &s["filtered"]), (of(c).await, &json!(true))); }
    assert!(all.get("filtered").is_none());
    let frames = all["scenes"][0]["frames"].as_array().unwrap(); assert!(frames.len() == 2 && frames[0]["seconds"].as_f64() < frames[1]["seconds"].as_f64());
    // A frame it was shown is found again at its own second. One nearby says how far off it is.
    let (scene, at) = (all["scenes"][0]["scene"].as_i64().unwrap(), frames[0]["seconds"].as_f64().unwrap());
    let near = asks(&two, "visual.at", json!({"profile": p, "times": [{"scene": scene, "at": at}, {"scene": scene, "at": at + 0.2}, {"scene": 5, "at": at}, {"scene": 999, "at": 1}]})).await["frames"].clone();
    assert!(near[0]["id"] == frames[0]["id"] && near[0]["seconds"] == at && near[1]["seconds"] == at && near[0]["vector"].as_str().unwrap().len() > 8, "{near}");
    assert_eq!((&near[2], &near[3]), (&Value::Null, &Value::Null));
    // An exact second is made when it is first asked for, and is there from then on. A hidden scene has none.
    use base64::Engine;
    let name = |s: i64| -> String { a.db.read(|c| Ok(c.query_row("SELECT f.name FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id=?1", [s], |r| r.get(0))?)).unwrap() };
    let want = json!({"profile": p, "times": [{"scene": scene, "at": 3.25}, {"scene": 5, "at": 3.25}, {"scene": scene, "at": 91}, {"scene": 999, "at": 1}]});
    assert_eq!(asks(&two, "visual.now", json!({})).await["exact"], 0);
    // Only looking makes none, and doesn't bring back what was stopped.
    let look = json!({"profile": p, "make": false, "times": want["times"]});
    let waiting = || a.db.read(|c| Ok(c.query_row("SELECT (SELECT count(*) FROM jobs)+(SELECT count(*) FROM visual_points)", [], |r| r.get::<_, i64>(0))?)).unwrap();
    let before = waiting();
    assert_eq!(asks(&two, "visual.exact", look.clone()).await, json!({"offered": true, "pending": 0, "frames": [null, null, null, null]}));
    assert_eq!(waiting(), before);
    for _ in 0..2 { assert_eq!(asks(&two, "visual.exact", want.clone()).await, json!({"offered": true, "pending": 2, "frames": [{"pending": true}, null, {"pending": true}, null]})); }
    // Its job may go while it waits, as when a run is stopped, and asking again brings it back.
    a.db.write(|c| Ok(c.execute("DELETE FROM jobs", [])?)).unwrap();
    let before = waiting(); asks(&two, "visual.exact", look.clone()).await; assert_eq!(waiting(), before);
    asks(&two, "visual.exact", want.clone()).await;
    crate::plugin_tests::run(&a);
    let made = asks(&two, "visual.exact", want.clone()).await;
    let made_as = |s: i64, us: u32| base64::engine::general_purpose::STANDARD.encode(crate::visual_tests::vector(&name(s), us));
    assert_eq!(made, json!({"offered": true, "pending": 0, "frames": [{"seconds": 3.0, "vector": made_as(scene, 3_250_000)}, null, {"problem": "no_frame"}, null]}));
    assert_eq!(asks(&two, "visual.exact", look).await, made, "what is there is given all the same");
    assert_eq!((asks(&two, "visual.now", json!({})).await["exact"].clone(), asks(&one, "visual.exact", want).await["frames"][1].clone()), (json!(1), json!({"pending": true})));
    // More than one job takes. Then another file is there, so they are made again.
    let many = json!({"profile": p, "times": (0..280).map(|i| json!({"scene": scene, "at": i as f64 / 4.0 + 0.1})).collect::<Vec<_>>()});
    assert_eq!(asks(&two, "visual.exact", many.clone()).await["pending"], 280);
    // The Work page counts them apart from going through videos.
    assert_eq!(one.ask("GET", "/jobs", None).await.json()["waiting"][0]["by"]["task"], "exact-moments");
    crate::plugin_tests::run(&a);
    assert_eq!(asks(&two, "visual.exact", many).await["pending"], 0);
    let few = json!({"profile": p, "times": [{"scene": scene, "at": 3.25}]});
    a.db.write(|c| Ok(c.execute("UPDATE files SET mtime_ns=mtime_ns+1 WHERE id=(SELECT file_id FROM scenes WHERE id=?1)", [scene])?)).unwrap();
    assert_eq!(asks(&two, "visual.exact", few.clone()).await["pending"], 1); crate::plugin_tests::run(&a);
    assert_eq!(asks(&two, "visual.exact", few).await["frames"][0]["seconds"], 3.0);
    assert!(asks(&two, "visual.exact", json!({"profile": p, "times": (0..100).map(|i| json!({"scene": 3, "at": i})).collect::<Vec<_>>()})).await["message"].is_string());
    assert_eq!(asks(&two, "visual.exact", json!({"profile": 999, "times": [{"scene": scene, "at": 1}]})).await, json!({"offered": false, "pending": 0, "frames": [null]}));
    a.db.write(|c| Ok(c.execute("UPDATE files SET mtime_ns=mtime_ns-1 WHERE id=(SELECT file_id FROM scenes WHERE id=?1)", [scene])?)).unwrap();
    // A search is the same as by the person themselves.
    let q = json!({"profile": p, "queries": [{"name": "a", "frame": frames[0]["id"]}], "limit": 50});
    assert_eq!(asks(&two, "visual.search", q.clone()).await, two.ask("POST", "/visual/search", Some(q)).await.json());
    // What makes no sense, or isn't offered, is answered with why.
    for (of, with, code) in [("visual.search", json!({"profile": p}), "invalid"), ("visual.search", json!({"profile": p, "queries": []}), "invalid"), ("visual.sample", json!({"profile": p, "limit": 0}), "invalid"), ("visual.at", json!({"profile": p, "times": [{"scene": 1, "at": -1}]}), "invalid"), ("people", json!({}), "unknown")] { assert_eq!(asks(&one, of, with.clone()).await["code"], code, "{of} {with}"); }
    // Just after its answer it may still ask for that person, and never for a request there wasn't.
    assert_eq!(said(&two, json!({"do": "learn"})).await.1, "yes");
    let mut late = Value::Null;
    for _ in 0..50 { late = serde_json::from_str(said(&two, json!({"do": "told"})).await.1.as_str().unwrap()).unwrap(); if !late.is_null() { break } tokio::time::sleep(Duration::from_millis(20)).await; }
    assert_eq!(late["output"], { let mut t = theirs.clone(); t["exact"] = late["output"]["exact"].clone(); t });
    let r = said(&one, json!({"do": "other"})).await.1; assert!(r.as_str().unwrap().contains("too_late"), "{r}");
    // Scenes by studio family, checked with plain SQL: those this person sees, each once, and no names.
    for (c, person) in [(&one, 1), (&two, 2)] {
        let g = asks(c, "scene.groups", json!({})).await;
        let mut got: Vec<(i64, Option<i64>)> = g["groups"].as_array().unwrap().iter().flat_map(|x| x["scenes"].as_array().unwrap().iter().map(|s| (s.as_i64().unwrap(), x["group"].as_i64()))).chain(g["without"].as_array().unwrap().iter().map(|s| (s.as_i64().unwrap(), None))).collect();
        got.sort_unstable();
        let who = a.db.read(|c| crate::auth::person(c, person, auth::Scope::Read, None)).unwrap().unwrap();
        let mut want: Vec<(i64, Option<i64>)> = a.db.read(|c| Ok(c.prepare("SELECT s.id,coalesce(p.id,t.id) FROM scenes s LEFT JOIN studios t ON t.id=s.studio_id LEFT JOIN studios p ON p.id=t.parent_id ORDER BY s.id")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)).unwrap();
        want.retain(|x| a.index.can_see(&who.viewer, x.0));
        assert!(got == want && !g["groups"].as_array().unwrap().is_empty(), "{g}");
    }
    assert_eq!(asks(&one, "scene.groups", json!({"names": true})).await["code"], "invalid");
    // The tags as this person sees them: no more than on their own page, and with a mark that follows changes.
    let (tags, theirs) = (asks(&one, "tags.tree", json!({})).await, asks(&two, "tags.tree", json!({})).await);
    for (c, t) in [(&one, &tags), (&two, &theirs)] {
        let page = c.ask("GET", "/tags", None).await.json();
        let sorted = |l: &Value| { let mut l: Vec<(i64, String, Vec<i64>)> = l["tags"].as_array().unwrap().iter().map(|t| { let mut p: Vec<i64> = t["parents"].as_array().unwrap().iter().map(|p| p.as_i64().unwrap()).collect(); p.sort(); (t["id"].as_i64().unwrap(), t["name"].as_str().unwrap().into(), p) }).collect(); l.sort(); l };
        assert!(sorted(t) == sorted(&page) && !sorted(t).is_empty(), "{t}");
    }
    assert_eq!(tags["mark"], asks(&one, "tags.tree", json!({})).await["mark"]);
    let (x, y) = (tags["tags"][0]["id"].as_i64().unwrap(), tags["tags"][1]["id"].as_i64().unwrap());
    a.db.write(|c| Ok(c.execute("DELETE FROM tag_parents", []).and_then(|_| c.execute("INSERT INTO tag_parents(parent_id,child_id) VALUES(?1,?2)", [x, y]))?)).unwrap();
    let after = asks(&one, "tags.tree", json!({})).await;
    assert!(after["tags"][1]["parents"] == json!([x]) && after["mark"] != tags["mark"], "{after}");
    // What was merged into a tag is said with it, also through another one, until that is undone. Its id is nobody else's meanwhile.
    let last = one.ask("POST", "/tags", Some(json!({"name": "Made last"}))).await.json()["id"].as_i64().unwrap();
    one.ask("POST", "/tags/merge", Some(json!({"into": x, "tags": [last]}))).await;
    let run = one.ask("POST", "/tags/merge", Some(json!({"into": y, "tags": [x]}))).await.json()["run"].clone();
    let was = async |id: i64| { let t = asks(&one, "tags.tree", json!({})).await; t["tags"].as_array().unwrap().iter().find(|t| t["id"] == id).map(|t| t["was"].clone()) };
    assert_eq!((was(y).await, was(x).await), (Some(json!([x, last])), None));
    assert!(one.ask("POST", "/tags", Some(json!({"name": "Made after"}))).await.json()["id"].as_i64().unwrap() > last);
    one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await;
    assert_eq!((was(y).await, was(x).await), (Some(Value::Null), Some(json!([last]))));
    // Without the permission it is off until someone allows it again.
    a.db.write(|c| Ok(c.execute("UPDATE plugins SET granted=json_set(granted,'$.reads',json('[]')) WHERE id='played'", [])?)).unwrap();
    assert_eq!(said(&one, json!({"do": "ask", "of": "visual.now", "with": {}})).await.0, 404);
}
