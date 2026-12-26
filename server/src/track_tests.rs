//! Tracks below the player: what a plugin may say, who sees it, and where a person skips to.
use crate::plugin_tests::{install, new_worker, run, served};
use crate::tests::{Client, library};
use crate::{App, tracks};
use axum::http::StatusCode;
use serde_json::{Value, json};
use std::sync::Arc;

const MANIFEST: &str = "manifest = 1\nid = \"finder\"\nname = \"Fake finder\"\nversion = \"1\"\nprotocol = 1\ncommand = \"fake\"\nadds = [\"moments\"]\nreads = [\"scene.video\"]\n[settings]\nmoments = \"\"\n";
async fn says(a: &Arc<App>, c: &Client<'_>, said: Value) {
    let r = c.ask("PUT", "/plugins/finder", Some(json!({"on": true, "settings": {"moments": said.to_string()}}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(c.ask("POST", "/scenes/1/found/look", None).await.status, StatusCode::OK);
    run(a);
}
fn labels(t: &Value) -> Vec<&str> { t["rows"].as_array().unwrap().iter().map(|r| r["label"].as_str().unwrap()).collect() }

#[test]
fn what_tracks_a_plugin_may_have() {
    let ok = |t: Value| tracks::check(&json!({"moments": [], "tracks": t}), 100.0);
    assert_eq!(ok(Value::Null).unwrap(), None);
    assert!(tracks::check(&json!({"moments": []}), 100.0).unwrap().is_none());
    let t = ok(json!({"spacing": 10, "rows": [{"label": " Run ", "blocks": [[0, 10], [10, 100.4]], "scores": [0, 100, -1], "first": 3, "start": true}, {"label": "Jump"}]})).unwrap().unwrap();
    assert_eq!((t.rows[0].label.as_str(), t.rows[0].blocks.len(), t.rows[1].start), ("Run", 2, false));
    let row = |r: Value| json!({"spacing": 10, "rows": [r]});
    for (bad, why) in [
        (json!({"spacing": 0, "rows": []}), "between scores"), (json!({"rows": []}), "missing field"), (json!([]), "aren't tracks"),
        (json!({"spacing": 10, "rows": vec![json!({"label": "x"}); 2]}), "two tracks"), (json!({"spacing": 10, "rows": (0..61).map(|i| json!({"label": format!("x{i}")})).collect::<Vec<_>>()}), "more than 60"),
        (row(json!({"label": ""})), "label"), (row(json!({"label": "x", "colour": "red"})), "unknown field"), (row(json!({"label": "x", "first": 200})), "outside"),
        (row(json!({"label": "x", "color": "red"})), "#ff8800"), (row(json!({"label": "x", "color": "#ff88é"})), "#ff8800"), (json!({"spacing": 10, "rows": [], "upto": 101}), "after the video"),
        (row(json!({"label": "x", "blocks": [[5, 5]]})), "blocks"), (row(json!({"label": "x", "blocks": [[10, 20], [15, 30]]})), "blocks"), (row(json!({"label": "x", "blocks": [[90, 120]]})), "blocks"),
        (row(json!({"label": "x", "blocks": vec![[1, 2]; 501]})), "more than 500"), (row(json!({"label": "x", "scores": [101]})), "from 0 to 100"), (row(json!({"label": "x", "scores": [-2]})), "from 0 to 100"),
        (row(json!({"label": "x", "scores": vec![1; 12]})), "after the video"),
    ] { let e = ok(bad.clone()).unwrap_err().to_string(); assert!(e.contains(why), "{bad}: {e}"); }
    // A long video with many rows, each within its length.
    let many = json!({"moments": [], "tracks": {"spacing": 10, "rows": (0..60).map(|i| json!({"label": format!("x{i}"), "scores": vec![1; 1801]})).collect::<Vec<_>>()}});
    assert!(tracks::check(&many, 18010.0).unwrap_err().to_string().contains("108000 scores"));
}

#[tokio::test]
async fn tracks_are_for_everyone_who_sees_the_scene_and_each_person_skips_to_their_own() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 5);
    a.db.write(|c| Ok(c.execute_batch("UPDATE files SET duration=100; DELETE FROM markers; DELETE FROM jobs")?)).unwrap();
    install(&a, "finder", MANIFEST);
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let none = json!({"plugin": null, "spacing": 0.0, "skip": null, "by_hand": false, "rows": [], "upto": null});
    assert_eq!(one.ask("GET", "/scenes/1/tracks", None).await.json(), none);
    says(&a, &one, json!({"moments": [{"label": "tag3", "start": 30}], "tracks": {"spacing": 10, "rows": [
        {"label": "tag3", "blocks": [[30, 60]], "scores": [0, 5, 20, 95, 97, 90, 3, 0, 0, 0], "first": 27.5, "start": true}, {"label": "Walk", "blocks": [[8, 30]]}, {"label": "Unseen", "start": true}]}})).await;
    let r = two.ask("GET", "/scenes/1/tracks", None).await.json();
    assert_eq!((&r["plugin"], &r["spacing"], &r["skip"], labels(&r)), (&json!("Fake finder"), &json!(10.0), &json!(24.5), vec!["tag3", "Walk", "Unseen"]), "someone who may not edit sees them too");
    assert_eq!((&r["rows"][0]["tag"]["id"], &r["rows"][0]["scores"][4], &r["rows"][1]["tag"], &r["rows"][1]["first"]), (&json!(3), &json!(97), &Value::Null, &json!(8.0)));
    assert_eq!(two.ask("GET", "/scenes/5/tracks", None).await.status, StatusCode::NOT_FOUND);
    // Their own choice, which changes nothing for the other person. What isn't a list counts as no choice.
    for (own, skip) in [(json!(["Walk", "tag3"]), json!(5.0)), (json!([]), Value::Null), (json!(["Gone"]), Value::Null), (json!("Walk"), json!(24.5)), (json!([1]), json!(24.5)), (json!(7), json!(24.5)), (Value::Null, json!(24.5))] {
        assert_eq!(two.ask("PATCH", "/me", Some(json!({"settings": {"skip_to": own}}))).await.status, StatusCode::NO_CONTENT);
        assert_eq!(two.ask("GET", "/scenes/1/tracks", None).await.json()["skip"], skip, "{own}");
        assert_eq!(one.ask("GET", "/scenes/1/tracks", None).await.json()["skip"], json!(24.5));
    }
    // Someone who may edit says where it ends in this scene, for everyone, or that it has none. A new look keeps that.
    async fn intro(who: &Client<'_>, s: Value) -> StatusCode { who.ask("PUT", "/scenes/1/intro", Some(json!({"seconds": s}))).await.status }
    assert_eq!(intro(&two, json!(50)).await, StatusCode::FORBIDDEN);
    for bad in [json!(-1), json!(100)] { assert_eq!(intro(&one, bad).await, StatusCode::BAD_REQUEST); }
    for (s, skip, hand) in [(json!(2.5), json!(2.5), true), (json!(0), Value::Null, true), (Value::Null, json!(24.5), false), (json!(50), json!(50.0), true)] {
        assert_eq!(intro(&one, s).await, StatusCode::NO_CONTENT);
        let t = two.ask("GET", "/scenes/1/tracks", None).await.json(); assert_eq!((&t["skip"], &t["by_hand"]), (&skip, &json!(hand)));
    }
    says(&a, &one, json!({"moments": [], "tracks": {"spacing": 10, "rows": [{"label": "tag3", "first": 20, "start": true}]}})).await;
    assert_eq!(two.ask("GET", "/scenes/1/tracks", None).await.json()["skip"], json!(50.0));
    intro(&one, Value::Null).await; assert_eq!(two.ask("GET", "/scenes/1/tracks", None).await.json()["skip"], json!(17.0));
    says(&a, &one, json!({"moments": [], "tracks": {"spacing": 10, "rows": [{"label": "tag3", "first": 27.5, "start": true}, {"label": "Walk", "blocks": [[8, 30]]}, {"label": "Unseen"}]}})).await;
    // All words it used so far can be chosen from.
    assert_eq!(two.ask("GET", "/moments/words", None).await.json().as_array().unwrap().iter().map(|w| w["label"].as_str().unwrap().to_owned()).collect::<Vec<_>>(), ["tag3", "Unseen", "Walk"]);
    // Wrong tracks fail the whole look, and those before stay. An intro of a few seconds isn't skipped.
    says(&a, &one, json!({"moments": [], "tracks": {"spacing": 10, "rows": [{"label": "x", "blocks": [[90, 300]]}]}})).await;
    assert_eq!(labels(&one.ask("GET", "/scenes/1/tracks", None).await.json()).len(), 3);
    says(&a, &one, json!({"moments": [], "tracks": {"spacing": 10, "rows": [{"label": "tag3", "first": 4, "start": true}]}})).await;
    let r = one.ask("GET", "/scenes/1/tracks", None).await.json();
    assert_eq!((labels(&r), &r["skip"]), (vec!["tag3"], &Value::Null));
    // They are about that file: another one has none. Nor are they shown while the plugin is off, or kept when it has none.
    a.db.write(|c| Ok(c.execute("UPDATE files SET size=size+1 WHERE id=1", [])?)).unwrap();
    assert_eq!(labels(&one.ask("GET", "/scenes/1/tracks", None).await.json()), Vec::<&str>::new());
    a.db.write(|c| Ok(c.execute("UPDATE files SET size=size-1 WHERE id=1", [])?)).unwrap();
    says(&a, &one, json!([])).await;
    assert_eq!(labels(&one.ask("GET", "/scenes/1/tracks", None).await.json()), Vec::<&str>::new());
    one.ask("PUT", "/plugins/finder", Some(json!({"on": false}))).await;
    assert_eq!(one.ask("GET", "/scenes/1/tracks", None).await.json(), none);
}

#[tokio::test]
async fn what_a_scan_has_so_far_shows_while_it_looks_and_goes_when_it_ends() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 5);
    a.db.write(|c| Ok(c.execute_batch("UPDATE files SET duration=100; DELETE FROM markers; DELETE FROM jobs")?)).unwrap();
    install(&a, "finder", MANIFEST);
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let row = |blocks: Value| json!({"label": "Walk", "color": "#ff8800", "blocks": blocks, "scores": [0, 90, 95], "first": 10, "start": true});
    // The last one breaks the rules: it is left out, and the job goes on.
    let said = json!({"moments": [], "tracks": {"spacing": 10, "rows": [row(json!([[10, 60]]))]},
        "so_far": [{"spacing": 10, "rows": [row(json!([[10, 30]]))], "upto": 30}, {"spacing": 10, "rows": [row(json!([[10, 900]]))], "upto": 40}]});
    one.ask("PUT", "/plugins/finder", Some(json!({"on": true, "settings": {"moments": said.to_string()}}))).await;
    one.ask("POST", "/scenes/1/found/look", None).await;
    let b = a.clone();
    let works = std::thread::spawn(move || run(&b));
    let mut r = Value::Null;
    for _ in 0..200 {
        r = two.ask("GET", "/scenes/1/tracks", None).await.json();
        if !r["upto"].is_null() { break }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!((&r["upto"], &r["skip"], &r["rows"][0]["blocks"], &r["rows"][0]["color"]), (&json!(30.0), &Value::Null, &json!([[10.0, 30.0]]), &json!("#ff8800")));
    assert_eq!(labels(&two.ask("GET", "/scenes/2/tracks", None).await.json()), Vec::<&str>::new(), "only the scene it looks at");
    std::fs::write(crate::plugins::folder(&a, "finder").join("store/go-on"), "").unwrap();
    works.join().unwrap();
    let r = two.ask("GET", "/scenes/1/tracks", None).await.json();
    assert_eq!((&r["upto"], &r["skip"], &r["rows"][0]["blocks"], &r["rows"][0]["color"]), (&Value::Null, &json!(7.0), &json!([[10.0, 60.0]]), &json!("#ff8800")));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_scan_on_a_worker_machine_has_so_far_shows_too() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 5);
    a.db.write(|c| Ok(c.execute_batch("UPDATE files SET duration=100; DELETE FROM markers; DELETE FROM jobs")?)).unwrap();
    install(&a, "finder", MANIFEST);
    let one = Client::signed_in(&a, "One").await;
    let tracks = |upto: Value| json!({"spacing": 10, "rows": [{"label": "Walk", "color": "#ff8800", "blocks": [[10, 30]]}], "upto": upto});
    let said = json!({"moments": [], "tracks": tracks(Value::Null), "so_far": [tracks(json!(30))]});
    one.ask("PUT", "/plugins/finder", Some(json!({"on": true, "place": "away", "settings": {"moments": said.to_string()}}))).await;
    let key = new_worker(&one, "finder", "Upstairs").await;
    let (base, home) = (served(&a).await, t.path().join("machine"));
    assert_eq!(one.ask("POST", "/scenes/1/found/look", None).await.status, StatusCode::OK);
    let h = home.clone();
    let works = tokio::task::spawn_blocking(move || crate::machine::Machine::new(&h, crate::machine::Server::new(&base, &key)).round(Some(1)).unwrap());
    let mut r = Value::Null;
    for _ in 0..400 {
        r = one.ask("GET", "/scenes/1/tracks", None).await.json();
        if !r["upto"].is_null() { break }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!((&r["upto"], &r["rows"][0]["color"]), (&json!(30.0), &json!("#ff8800")));
    std::fs::write(home.join("plugins/finder/store/go-on"), "").unwrap();
    assert_eq!(works.await.unwrap(), 1);
    let r = one.ask("GET", "/scenes/1/tracks", None).await.json();
    assert_eq!((&r["upto"], labels(&r)), (&Value::Null, vec!["Walk"]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_machine_fetches_the_next_video_while_it_works_on_one() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 5);
    a.db.write(|c| Ok(c.execute_batch("UPDATE files SET duration=100; DELETE FROM markers; DELETE FROM jobs")?)).unwrap();
    install(&a, "finder", MANIFEST);
    let one = Client::signed_in(&a, "One").await;
    let tracks = json!({"spacing": 10, "rows": [{"label": "Walk", "blocks": [[10, 30]]}]});
    let said = json!({"moments": [], "tracks": tracks, "so_far": [tracks]});
    one.ask("PUT", "/plugins/finder", Some(json!({"on": true, "place": "away", "settings": {"moments": said.to_string()}}))).await;
    let key = new_worker(&one, "finder", "Upstairs").await;
    let (base, home) = (served(&a).await, t.path().join("machine"));
    for s in [1, 3, 4] { assert_eq!(one.ask("POST", &format!("/scenes/{s}/found/look"), None).await.status, StatusCode::OK); }
    let (h, b, k) = (home.clone(), base.clone(), key.clone());
    let works = tokio::task::spawn_blocking(move || crate::machine::Machine::new(&h, crate::machine::Server::new(&b, &k)).round(Some(2)).unwrap());
    // The first is worked on until it is told to go on. By then the second is here and waits, and the third isn't taken.
    let mut running = Value::Null;
    for _ in 0..400 {
        running = one.ask("GET", "/jobs", None).await.json()["running"].clone();
        if running.as_array().unwrap().iter().any(|r| r["note"] == "Waiting for the one before it") && running.as_array().unwrap().iter().any(|r| r["done"] == 0.6) { break }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let running = running.as_array().unwrap();
    assert_eq!(running.len(), 2, "{running:?}");
    let second = running.iter().find(|r| r["note"] == "Waiting for the one before it").unwrap();
    assert_eq!((&second["done"], &second["left"], &second["machine"]), (&Value::Null, &Value::Null, &json!("Upstairs")));
    // It is one machine all the same, working on the first.
    let machines = one.ask("GET", "/workers", None).await.json();
    assert_eq!((machines.as_array().unwrap().len(), machines[0]["job"].is_i64()), (1, true));
    std::fs::write(home.join("plugins/finder/store/go-on"), "").unwrap();
    assert_eq!(works.await.unwrap(), 2);
    for s in [1, 3] { assert_eq!(labels(&one.ask("GET", &format!("/scenes/{s}/tracks"), None).await.json()), ["Walk"], "scene {s}"); }
    let jobs = one.ask("GET", "/jobs", None).await.json();
    assert_eq!((jobs["running"].as_array().unwrap().len(), jobs["waiting"][0]["count"].as_i64(), jobs["failed_total"].as_i64()), (0, Some(1), Some(0)));
    // The videos aren't kept there.
    assert_eq!(std::fs::read_dir(home.join("cache/files")).unwrap().count(), 0);

    // It says what it holds, and gets one more, never a third. What it doesn't name it gave up.
    for s in [1, 3] { one.ask("POST", &format!("/scenes/{s}/found/look"), None).await; }
    let w = Client::new(&a);
    let claim = |holding: Vec<String>| { let (w, key) = (&w, &key); async move { let r = w.as_worker(key, "POST", "/work/claim", Some(json!({"holding": holding}).to_string().into_bytes())).await; if r.status == 204 { None } else { Some(r.json()["lease"].as_str().unwrap().to_string()) } } };
    let first = claim(vec![]).await.unwrap();
    let next = claim(vec![first.clone()]).await.unwrap();
    assert!(claim(vec![first.clone(), next.clone()]).await.is_none());
    let third = claim(vec![next.clone()]).await.unwrap();
    let says = |l: String| { let (w, key) = (&w, &key); async move { w.as_worker(key, "POST", &format!("/work/{l}/progress"), Some(b"{\"done\":0.1}".to_vec())).await.status.as_u16() } };
    assert_eq!([says(first).await, says(next).await, says(third).await], [410, 200, 200]);
    // Removing the machine gives back both.
    let id = machines[0]["id"].as_i64().unwrap();
    assert_eq!(one.ask("DELETE", &format!("/workers/{id}"), None).await.status, StatusCode::NO_CONTENT);
    assert!(one.ask("GET", "/jobs", None).await.json()["running"].as_array().unwrap().is_empty());
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM jobs WHERE kind='plugin' AND state='waiting'", [], |r| r.get::<_, i64>(0))?)).unwrap(), 2);
}

#[test]
fn the_line_of_a_scene_is_the_one_its_page_shows() {
    // The same as in lib/acts.test.ts.
    let row = |label: &str, blocks: Value, scores: Vec<i64>| json!({"label": label, "blocks": blocks, "scores": scores});
    let line = |rows: Vec<Value>, length: f64| tracks::mostly(&serde_json::from_value(json!({"spacing": 10, "rows": rows})).unwrap(), length);
    let a = row("a", json!([[0, 100]]), vec![90, 90, 90, 80, 90, 90, 60, 60, 60, 60]);
    let b = row("b", json!([[30, 200]]), [vec![0, 0, 0, 95, 0, 0], vec![90; 14]].concat());
    assert_eq!(line(vec![a.clone(), b.clone()], 600.0), [(0, 0.0, 60.0), (1, 60.0, 200.0)]);
    assert_eq!(line(vec![b.clone(), a], 600.0), [(1, 0.0, 60.0), (0, 60.0, 200.0)], "whatever order they were said in");
    assert_eq!(line(vec![row("a", json!([[0, 20], [50, 70]]), vec![90, 90, 0, 0, 0, 90, 90])], 600.0), [(0, 0.0, 20.0), (0, 50.0, 70.0)]);
    assert_eq!(line(vec![b], 60.0), [(0, 30.0, 60.0)]);
    assert_eq!(line(vec![], 60.0), []);
}

#[test]
fn details_are_not_part_of_the_one_line() {
    let t: tracks::Said = serde_json::from_value(json!({"spacing": 10, "rows": [{"label": "Hat", "blocks": [[0, 60]], "detail": true}, {"label": "Run", "blocks": [[20, 40]], "scores": [0, 0, 90, 90]}]})).unwrap();
    assert_eq!(tracks::mostly(&t, 60.0), [(1, 20.0, 40.0)]);
    let kept = serde_json::to_value(&t).unwrap();
    assert_eq!((&kept["rows"][0]["detail"], kept["rows"][1].get("detail")), (&json!(true), None));
}
