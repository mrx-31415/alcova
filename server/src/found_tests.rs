//! Moments a plugin finds: the same fake plugin program as in `plugin_tests`, playing one that looks at videos.
use crate::plugin_tests::{claim, failures, install, new_worker, run, served};
use crate::tests::{Client, library};
use crate::{App, found, plugins};
use axum::http::StatusCode;
use serde_json::{Value, json};
use std::sync::Arc;

fn manifest(version: &str) -> String {
    format!("manifest = 1\nid = \"finder\"\nname = \"Fake finder\"\nversion = \"{version}\"\nprotocol = 1\ncommand = \"fake\"\nadds = [\"moments\"]\nreads = [\"scene.video\"]\n[settings]\nmoments = \"\"\n")
}
/// Scenes 1 and 5 last 100 seconds, and 5 is hidden from the second person. The first may administer.
async fn setup(t: &std::path::Path) -> Arc<App> {
    let a = library(t, 5);
    a.db.write(|c| Ok(c.execute_batch("UPDATE files SET duration=100 WHERE id IN (1,5); UPDATE files SET duration=NULL WHERE id=2; DELETE FROM markers; DELETE FROM jobs")?)).unwrap();
    install(&a, "finder", &manifest("0.1.0"));
    a
}
async fn says(c: &Client<'_>, moments: Value) {
    let r = c.ask("PUT", "/plugins/finder", Some(json!({"on": true, "settings": {"moments": moments.to_string()}}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
}
async fn look(a: &Arc<App>, c: &Client<'_>, scene: i64) -> Value {
    let r = c.ask("POST", &format!("/scenes/{scene}/found/look"), None).await;
    assert_eq!((r.status, r.json()["looking"].clone()), (StatusCode::OK, json!("waiting")));
    run(a);
    c.ask("GET", &format!("/scenes/{scene}/found"), None).await.json()
}
fn starts(f: &Value) -> Vec<f64> { f["moments"].as_array().unwrap().iter().map(|m| m["seconds"].as_f64().unwrap()).collect() }
fn count(a: &App, sql: &str) -> i64 { a.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap() }

#[test]
fn what_a_plugin_may_say_it_found() {
    let ok = |m: Value| found::check(&json!({"moments": m}), 100.0);
    assert_eq!(ok(json!([])).unwrap(), []);
    let all = ok(json!([{"label": " Jump ", "start": 0, "end": 100.4, "sure": 1}, {"label": "Run", "start": 100}])).unwrap();
    assert_eq!((all[0].label.as_str(), all[1].end, all[1].sure), ("Jump", None, None));
    for (bad, why) in [
        (json!([{"label": "x", "start": -1}]), "outside"), (json!([{"label": "x", "start": 101}]), "outside"), (json!([{"label": "x", "start": 5, "end": 5}]), "before it starts"),
        (json!([{"label": "x", "start": 5, "end": 102}]), "after the video"), (json!([{"label": "", "start": 5}]), "label"), (json!([{"label": "a\nb", "start": 5}]), "label"),
        (json!([{"label": "x".repeat(61), "start": 5}]), "label"), (json!([{"label": "x", "start": 5, "sure": 1.1}]), "between 0 and 1"), (json!([{"label": "x", "start": 5, "scene": 2}]), "unknown field"),
        (json!([{"label": "x"}]), "missing field"), (json!(vec![json!({"label": "x", "start": 5}); 1001]), "more than 1000"), (json!(null), "no list"),
    ] {
        let e = ok(bad.clone()).unwrap_err().to_string();
        assert!(e.contains(why), "{bad}: {e}");
    }
}

#[test]
fn a_plugin_that_finds_moments_has_to_ask_for_the_video() {
    assert!(plugins::parse_manifest(&manifest("1")).is_ok());
    let e = plugins::parse_manifest(&manifest("1").replace("scene.video", "performer.photo")).unwrap_err();
    assert_eq!(e, "To add moments it has to ask to read scene.video");
}

#[tokio::test]
async fn found_moments_wait_are_added_once_and_can_be_undone() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    // Nothing to ask while no plugin is on.
    let none = one.ask("GET", "/scenes/1/found", None).await.json();
    assert_eq!((&none["plugin"], &none["looking"]), (&Value::Null, &json!("no")));
    assert_eq!(one.ask("POST", "/scenes/1/found/look", None).await.status, StatusCode::BAD_REQUEST);
    // Two labels that are tags by name or another name, and one that isn't.
    says(&one, json!([{"label": "TAG3", "start": 10, "end": 20, "sure": 0.9}, {"label": "other4", "start": 40}, {"label": "Somersault", "start": 70, "sure": 0.5}])).await;
    run(&a);
    assert_eq!(count(&a, "SELECT count(*) FROM plugin_looks"), 0, "nothing is looked at unasked");
    let f = look(&a, &one, 1).await;
    assert_eq!(failures(&a), Vec::<String>::new());
    assert_eq!((&f["plugin"], &f["looking"], starts(&f)), (&json!("Fake finder"), &json!("done"), vec![10.0, 40.0, 70.0]));
    assert_eq!((&f["moments"][0]["tag"]["id"], &f["moments"][1]["tag"]["id"], &f["moments"][2]["tag"]), (&json!(3), &json!(4), &Value::Null));
    assert_eq!(count(&a, "SELECT count(*) FROM markers"), 0, "nothing is added by itself");
    // Someone who may not edit doesn't see them, and a hidden scene isn't there.
    for (m, p) in [("GET", "/scenes/1/found"), ("POST", "/scenes/1/found/look")] { assert_eq!(two.ask(m, p, None).await.status, StatusCode::FORBIDDEN, "{m} {p}"); }
    a.db.write(|c| Ok(c.execute("UPDATE people SET can_edit=1 WHERE id=2", [])?)).unwrap();
    assert_eq!(two.ask("GET", "/scenes/1/found", None).await.status, StatusCode::OK);
    for (m, p, b) in [("GET", "/scenes/5/found", None), ("POST", "/scenes/5/found/look", None), ("POST", "/scenes/5/found", Some(json!({"add": [1]})))] { assert_eq!(two.ask(m, p, b).await.status, StatusCode::NOT_FOUND, "{m} {p}"); }

    // What waits is listed, only on scenes someone sees.
    let wait = one.ask("GET", "/moments/found", None).await.json();
    assert_eq!((&wait["plugin"], &wait["total"], &wait["moments"], &wait["scenes"][0]["scene"]["id"], &wait["scenes"][0]["found"]), (&json!("Fake finder"), &json!(1), &json!(3), &json!(1), &json!(3)));
    assert_eq!(starts(&look(&a, &one, 5).await).len(), 3);
    assert_eq!((one.ask("GET", "/moments/found?limit=1", None).await.json()["total"].clone(), two.ask("GET", "/moments/found", None).await.json()["moments"].clone()), (json!(2), json!(3)));

    let id = |i: usize| f["moments"][i]["id"].clone();
    // Another scene's address can't answer for this one.
    assert_eq!(one.ask("POST", "/scenes/5/found", Some(json!({"add": [id(0)]}))).await.status, StatusCode::BAD_REQUEST);
    let r = one.ask("POST", "/scenes/1/found", Some(json!({"add": [id(0), id(0), id(2)], "refuse": [id(1)]}))).await.json();
    assert_eq!((&r["added"], starts(&r["found"])), (&json!(2), vec![]));
    let s = one.ask("GET", "/scenes/1", None).await.json();
    let titles: Vec<&str> = s["moments_list"].as_array().unwrap().iter().map(|m| m["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["tag3", "Somersault"]);
    assert_eq!(one.ask("POST", "/scenes/1/found", Some(json!({"add": [id(0)]}))).await.status, StatusCode::BAD_REQUEST, "it was answered");

    // It looks again and says the same a little later: what was answered stays answered.
    says(&one, json!([{"label": "TAG3", "start": 12}, {"label": "other4", "start": 41}, {"label": "Somersault", "start": 70}, {"label": "other4", "start": 90}])).await;
    let again = look(&a, &one, 1).await;
    assert_eq!(starts(&again), [90.0]);

    // The run says what it did, and undoing proposes them again, except one that someone changed since.
    let run_id = r["run"].as_i64().unwrap();
    let report = one.ask("GET", &format!("/runs/{run_id}"), None).await.json();
    assert_eq!((&report["run"]["name"], &report["run"]["counts"]["changed"]), (&json!("Added found moments"), &json!(1)), "{report}");
    assert_eq!(report["scenes"][0]["changes"][0]["added"], json!(["tag3 at 0:10", "Somersault at 1:10"]));
    let mine = s["moments_list"][1]["id"].as_i64().unwrap();
    assert_eq!(one.ask("PUT", &format!("/moments/{mine}"), Some(json!({"seconds": 71, "title": "Mine", "tags": []}))).await.status, StatusCode::OK);
    assert_eq!(one.ask("POST", &format!("/runs/{run_id}/undo"), Some(json!({}))).await.status, StatusCode::OK);
    let s = one.ask("GET", "/scenes/1", None).await.json();
    assert_eq!((s["moments_list"].as_array().unwrap().len(), &s["moments_list"][0]["title"]), (1, &json!("Mine")));
    assert_eq!(starts(&one.ask("GET", "/scenes/1/found", None).await.json()), [10.0, 90.0]);
    let report = one.ask("GET", &format!("/runs/{run_id}"), None).await.json();
    assert_eq!((&report["run"]["undone"], &report["scenes"][0]["state"]), (&json!(true), &json!("undone")));

    // Someone who takes back their answer gets it to answer again also if they changed or removed the moment meanwhile.
    for gone in [false, true] {
        let r = one.ask("POST", "/scenes/1/found", Some(json!({"add": [id(0)]}))).await.json();
        let s = one.ask("GET", "/scenes/1", None).await.json();
        let at = format!("/moments/{}", s["moments_list"].as_array().unwrap().iter().find(|m| m["title"] != "Mine").unwrap()["id"]);
        if gone { assert_eq!(one.ask("DELETE", &at, None).await.status, StatusCode::OK); } else { assert_eq!(one.ask("PUT", &at, Some(json!({"seconds": 11.5, "title": "Moved", "tags": []}))).await.status, StatusCode::OK); }
        assert_eq!(one.ask("POST", &format!("/runs/{}/undo", r["run"]), Some(json!({"scenes": [1], "changed": true}))).await.status, StatusCode::OK);
        assert_eq!((starts(&one.ask("GET", "/scenes/1/found", None).await.json()), count(&a, "SELECT count(*) FROM markers")), (vec![10.0, 90.0], 1));
    }

    // A no can be taken back.
    let r = one.ask("POST", "/scenes/1/found", Some(json!({"reopen": [id(1)]}))).await.json();
    assert_eq!((&r["run"], starts(&r["found"])), (&Value::Null, vec![10.0, 40.0, 90.0]));
}

/// Merging scenes knows what plugins said about them.
#[tokio::test]
async fn found_moments_come_back_when_a_merge_of_scenes_is_undone() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    a.db.write(|c| Ok(c.execute("UPDATE files SET duration=100 WHERE id=3", [])?)).unwrap();
    says(&one, json!([{"label": "TAG3", "start": 10}, {"label": "other4", "start": 40}])).await;
    let f = look(&a, &one, 3).await;
    let added = one.ask("POST", "/scenes/3/found", Some(json!({"add": [f["moments"][0]["id"]]}))).await.json()["run"].as_i64().unwrap();
    let tracks = "INSERT INTO plugin_tracks SELECT scene_id,plugin,file,'{}' FROM plugin_looks WHERE scene_id=3";
    a.db.write(|c| Ok(c.execute(tracks, [])?)).unwrap();
    let r = one.ask("POST", "/scenes/merge", Some(json!({"into": 1, "scenes": [3]}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    let merged = r.json()["run"].as_i64().unwrap();
    assert_eq!(one.ask("GET", "/scenes/1", None).await.json()["moments_list"].as_array().unwrap().len(), 1, "the moment went along");
    // Another scene's look takes the numbers that came free.
    look(&a, &one, 1).await;
    // While it is part of another scene, what was added to it stays, and asking breaks nothing.
    assert_eq!(one.ask("GET", &format!("/runs/{added}"), None).await.status, StatusCode::NOT_FOUND, "all of it is part of another scene");
    let s = one.ask("POST", &format!("/runs/{added}/undo"), Some(json!({}))).await.status;
    assert!(!s.is_server_error(), "{s}");
    assert_eq!(count(&a, "SELECT count(*) FROM markers"), 1);

    assert_eq!(one.ask("POST", &format!("/runs/{merged}/undo"), Some(json!({}))).await.status, StatusCode::OK);
    let back = one.ask("GET", "/scenes/3/found", None).await.json();
    assert_eq!((&back["looking"], starts(&back)), (&json!("done"), vec![40.0]), "{back}");
    assert_eq!(count(&a, "SELECT count(*) FROM plugin_tracks WHERE scene_id=3"), 1);
    assert_eq!(count(&a, "SELECT count(*) FROM markers WHERE scene_id=3"), 1);
    assert_eq!(one.ask("POST", &format!("/runs/{added}/undo"), Some(json!({}))).await.status, StatusCode::OK);
    assert_eq!(count(&a, "SELECT count(*) FROM markers"), 0);
}

#[tokio::test]
async fn a_moment_that_is_there_already_isnt_proposed() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    one.ask("POST", "/moments", Some(json!({"scene": 1, "seconds": 20, "tags": [7, 3]}))).await;
    says(&one, json!([{"label": "tag3", "start": 10}, {"label": "tag7", "start": 34}, {"label": "tag7", "start": 36}, {"label": "Unknown", "start": 20}])).await;
    assert_eq!(starts(&look(&a, &one, 1).await), [20.0, 36.0]);
}

#[tokio::test]
async fn what_was_found_goes_with_its_file_and_a_wrong_answer_changes_nothing() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    says(&one, json!([{"label": "tag3", "start": 10}])).await;
    assert_eq!(starts(&look(&a, &one, 1).await), [10.0]);
    // A bad answer is an error, and what was found before stays.
    says(&one, json!([{"label": "tag3", "start": 50}, {"label": "tag3", "start": 500}])).await;
    let f = look(&a, &one, 1).await;
    assert_eq!((&f["looking"], starts(&f)), (&json!("failed"), vec![10.0]));
    assert!(f["error"].as_str().unwrap().contains("outside the video"), "{f}");
    // Another file: what was found was about the old one.
    a.db.write(|c| Ok(c.execute("UPDATE files SET size=size+1 WHERE id=1", [])?)).unwrap();
    assert_eq!(starts(&one.ask("GET", "/scenes/1/found", None).await.json()), Vec::<f64>::new());
    // A file whose length isn't known, and one that is gone, can't be looked at.
    assert_eq!(one.ask("POST", "/scenes/2/found/look", None).await.status, StatusCode::BAD_REQUEST);
    a.db.write(|c| Ok(c.execute("UPDATE files SET missing_since=1 WHERE id=1", [])?)).unwrap();
    assert_eq!(one.ask("POST", "/scenes/1/found/look", None).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_administrator_chooses_what_a_label_means() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    says(&one, json!([{"label": "Somersault", "start": 10}, {"label": "tag3", "start": 60}])).await;
    look(&a, &one, 1).await;
    assert_eq!(two.ask("GET", "/plugins/finder/labels", None).await.status, StatusCode::FORBIDDEN);
    assert_eq!(one.ask("GET", "/plugins/other/labels", None).await.status, StatusCode::NOT_FOUND);
    assert_eq!(one.ask("GET", "/plugins/finder/labels", None).await.json(), json!([{"label": "Somersault", "tag": null}, {"label": "tag3", "tag": {"id": 3, "name": "tag3"}}]));
    for bad in [json!({"Cartwheel": 3}), json!({"Somersault": 999})] { assert_eq!(one.ask("PUT", "/plugins/finder/labels", Some(bad)).await.status, StatusCode::BAD_REQUEST); }
    let l = one.ask("PUT", "/plugins/finder/labels", Some(json!({"Somersault": 6, "tag3": null}))).await.json();
    assert_eq!((&l[0]["tag"]["id"], &l[1]["tag"]), (&json!(6), &Value::Null));
    let f = one.ask("GET", "/scenes/1/found", None).await.json();
    assert_eq!((&f["moments"][0]["tag"]["id"], &f["moments"][1]["tag"]), (&json!(6), &Value::Null));
    one.ask("POST", "/scenes/1/found", Some(json!({"add": [f["moments"][0]["id"]]}))).await;
    assert_eq!(count(&a, "SELECT tag_id FROM markers"), 6);
}

fn labels_of(f: &Value) -> Vec<&str> { f["tags"].as_array().unwrap().iter().map(|t| t["label"].as_str().unwrap()).collect() }
fn tags_on(a: &App, scene: i64) -> Vec<i64> { a.db.read(|c| Ok(c.prepare("SELECT tag_id FROM scene_tags WHERE scene_id=?1 ORDER BY 1")?.query_map([scene], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)).unwrap() }

#[test]
fn what_tags_a_plugin_may_propose() {
    let ok = |t: Value| found::check_tags(&json!({"moments": [], "tags": t}));
    assert_eq!((ok(Value::Null).unwrap().len(), ok(json!([])).unwrap().len(), ok(json!([{"label": " Beach ", "sure": 0.7}])).unwrap()[0].label.as_str()), (0, 0, "Beach"));
    for (bad, why) in [
        (json!("Beach"), "aren't tags"), (json!([{"label": "x", "id": 3}]), "unknown field"), (json!([{"label": ""}]), "label"), (json!([{"label": "x"}, {"label": " x"}]), "twice"),
        (json!([{"label": "x", "sure": 2}]), "between 0 and 1"), (json!((0..101).map(|i| json!({"label": i.to_string()})).collect::<Vec<_>>()), "more than 100"),
    ] { let e = ok(bad.clone()).unwrap_err().to_string(); assert!(e.contains(why), "{bad}: {e}"); }
}

#[tokio::test]
async fn tags_for_a_scene_wait_are_added_with_the_moments_and_can_be_undone() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM scene_tags WHERE scene_id=1; INSERT INTO scene_tags(scene_id,tag_id) VALUES(1,2)")?)).unwrap(); a.library_changed(&[1]).unwrap();
    let said = json!({"moments": [{"label": "tag3", "start": 10}], "tags": [{"label": "tag2"}, {"label": "Other4", "sure": 0.8}, {"label": "Lantern room"}, {"label": "tag5"}]});
    says(&one, said.clone()).await;
    let f = look(&a, &one, 1).await;
    // One the scene has already isn't proposed.
    assert_eq!((labels_of(&f), &f["tags"][1]["tag"]["id"], &f["tags"][0]["tag"]), (vec!["Lantern room", "Other4", "tag5"], &json!(4), &Value::Null));
    let r = one.ask("POST", "/scenes/1/found", Some(json!({"add": [f["moments"][0]["id"]], "add_tags": ["Other4", "Lantern room"], "refuse_tags": ["tag5"]}))).await.json();
    assert_eq!((&r["added"], &r["tags"], labels_of(&r["found"])), (&json!(1), &json!(2), vec![]));
    let made = count(&a, "SELECT id FROM tags WHERE name='Lantern room'");
    assert_eq!(tags_on(&a, 1), [2, 4, made]);
    assert_eq!(count(&a, "SELECT count(DISTINCT run_id) FROM changes WHERE field IN ('found','tags')"), 1, "one run for all of it");
    // A scene where only tags wait is listed as well.
    says(&one, json!({"moments": [], "tags": [{"label": "Lighthouse"}]})).await; look(&a, &one, 5).await;
    let wait = one.ask("GET", "/moments/found?limit=0&ids=true", None).await.json();
    assert_eq!((&wait["total"], &wait["moments"], &wait["tags"], &wait["ids"], &wait["scenes"], wait["at"].is_i64()), (&json!(1), &json!(0), &json!(1), &json!([5]), &json!([]), true));
    assert_eq!(one.ask("GET", "/moments/found", None).await.json()["ids"], Value::Null);
    // Going through several scenes is one run, of which one scene can be undone.
    let go = |b: Value| { let one = &one; async move { one.ask("POST", "/scenes/5/found", Some(b)).await.json()["run"].clone() } };
    assert_eq!(go(json!({"add_tags": ["Lighthouse"], "run": r["run"]})).await, r["run"]);
    assert!(one.ask("POST", &format!("/runs/{}/undo", r["run"]), Some(json!({"scenes": [5]}))).await.status.is_success());
    assert_eq!((count(&a, "SELECT count(*) FROM runs WHERE undone_at IS NULL AND what='Add found moments'"), tags_on(&a, 1)), (1, vec![2, 4, made]));
    // Nobody adds to a run that isn't theirs.
    a.db.write(|c| Ok(c.execute("UPDATE runs SET person_id=2", [])?)).unwrap(); let other = go(json!({"add_tags": ["Lighthouse"], "run": r["run"]})).await; assert_ne!(other, r["run"]);
    a.db.write(|c| Ok(c.execute("UPDATE runs SET person_id=1", [])?)).unwrap(); assert!(one.ask("POST", &format!("/runs/{other}/undo"), Some(json!({}))).await.status.is_success());
    says(&one, said).await;
    // Not waiting any more, so not a second time; and what was answered isn't proposed again.
    assert_eq!(one.ask("POST", "/scenes/1/found", Some(json!({"add_tags": ["Other4"]}))).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(labels_of(&look(&a, &one, 1).await), Vec::<&str>::new());
    assert_eq!(labels_of(&one.ask("POST", "/scenes/1/found", Some(json!({"reopen_tags": ["tag5"]}))).await.json()["found"]), ["tag5"]);
    // Undone: they are off the scene and wait again, and the tag made for it is gone.
    assert!(one.ask("POST", &format!("/runs/{}/undo", r["run"]), Some(json!({}))).await.status.is_success());
    assert_eq!((tags_on(&a, 1), count(&a, "SELECT count(*) FROM tags WHERE name='Lantern room'"), count(&a, "SELECT count(*) FROM markers")), (vec![2], 0, 0));
    let f = one.ask("GET", "/scenes/1/found", None).await.json();
    assert_eq!((labels_of(&f), starts(&f)), (vec!["Lantern room", "Other4", "tag5"], vec![10.0]));
}

#[tokio::test]
async fn what_was_found_is_corrected_as_it_is_added_and_its_words_get_tags() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    says(&one, json!([{"label": "tag3", "start": 10, "end": 20}, {"label": "Somersault", "start": 40}, {"label": "Somersault", "start": 70}])).await;
    let f = look(&a, &one, 1).await; let id = |i: usize| f["moments"][i]["id"].to_string();
    let answer = |b: Value| { let one = &one; async move { one.ask("POST", "/scenes/1/found", Some(b)).await } };
    // A correction follows the same rules as a moment made by hand, and nothing is added when it breaks them.
    for bad in [json!({"seconds": -1}), json!({"seconds": 9, "end": 5}), json!({"seconds": 9, "tags": [999]})] { assert_eq!(answer(json!({"add": [f["moments"][0]["id"]], "change": {id(0): bad}})).await.status, StatusCode::BAD_REQUEST); }
    assert_eq!(count(&a, "SELECT count(*) FROM markers"), 0);
    let r = answer(json!({"add": [f["moments"][0]["id"], f["moments"][1]["id"]], "change": {id(0): {"seconds": 12.5, "end": 18, "tags": [4, 5]}}})).await.json();
    let saved = |sql: &str| a.db.read(|c| Ok(c.query_row(sql, [], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, Option<f64>>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<i64>>(3)?)))?)).unwrap();
    assert_eq!(saved("SELECT seconds,end_seconds,title,tag_id FROM markers ORDER BY seconds LIMIT 1"), (12.5, Some(18.0), None, Some(4)));
    assert_eq!((count(&a, "SELECT tag_id FROM marker_tags"), &r["added"]), (5, &json!(2)));
    // A word without a tag gets one, also on what was added before. Only those who may edit, and only words without one.
    let give = |b: Value| { let one = &one; async move { one.ask("POST", "/moments/found/tags", Some(b)).await } };
    assert_eq!(two.ask("POST", "/moments/found/tags", Some(json!({"words": {"Somersault": null}}))).await.status, StatusCode::FORBIDDEN);
    for bad in [json!({"words": {"tag3": 4}}), json!({"words": {"never said": null}}), json!({"words": {"Somersault": 999}})] { assert_eq!(give(bad).await.status, StatusCode::BAD_REQUEST); }
    assert_eq!(give(json!({"words": {"Somersault": null}, "count": true})).await.json(), json!({"run": null, "before": 1}));
    assert_eq!(count(&a, "SELECT count(*) FROM tags WHERE name='Somersault'"), 0, "counting makes nothing");
    let g = give(json!({"words": {"Somersault": null}, "added": true})).await.json(); let made = count(&a, "SELECT id FROM tags WHERE name='Somersault'");
    assert_eq!((&g["before"], g["run"].is_i64(), saved("SELECT seconds,end_seconds,title,tag_id FROM markers ORDER BY seconds DESC LIMIT 1")), (&json!(1), true, (40.0, None, None, Some(made))));
    assert_eq!(one.ask("GET", "/scenes/1/found", None).await.json()["moments"][0]["tag"]["id"], json!(made));
    // Undone, both are gone and wait again as they were found.
    assert!(one.ask("POST", &format!("/runs/{}/undo", r["run"]), Some(json!({}))).await.status.is_success());
    assert_eq!((count(&a, "SELECT count(*) FROM markers"), starts(&one.ask("GET", "/scenes/1/found", None).await.json())), (0, vec![10.0, 40.0, 70.0]));
}

#[tokio::test]
async fn what_it_finds_can_be_added_by_itself() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM scene_tags WHERE scene_id IN (1,5)")?)).unwrap(); a.library_changed(&[1, 5]).unwrap();
    says(&one, json!({"moments": [{"label": "tag3", "start": 10, "sure": 0.9}, {"label": "tag3", "start": 60, "sure": 0.3}, {"label": "tag4", "start": 80}], "tags": [{"label": "tag5"}, {"label": "tag6", "sure": 0.2}, {"label": "Lantern room"}]})).await;
    let put = |v: Value| { let one = &one; async move { let r = one.ask("PUT", "/plugins/finder", Some(json!({"scans": v}))).await; (r.status, r.json()["scans"].clone()) } };
    assert_eq!(put(json!({"keep": "sure"})).await, (StatusCode::OK, json!({"new_scenes": false, "keep": "sure"})));
    // What it isn't sure of waits, and so does a tag that would have to be made.
    let f = look(&a, &one, 1).await;
    assert_eq!((starts(&f), labels_of(&f), tags_on(&a, 1), count(&a, "SELECT count(*) FROM markers")), (vec![60.0], vec!["Lantern room", "tag6"], vec![5], 2));
    // The next scene goes in the same run, which nobody in particular did, and one of them can be taken back alone.
    put(json!({"keep": "all"})).await;
    let f = look(&a, &one, 5).await;
    assert_eq!((starts(&f), labels_of(&f), tags_on(&a, 5), count(&a, "SELECT count(*) FROM markers")), (vec![], vec!["Lantern room"], vec![5, 6], 5));
    assert_eq!((count(&a, "SELECT count(*) FROM runs WHERE what='Add found moments'"), count(&a, "SELECT count(*) FROM runs WHERE what='Add found moments' AND person_id IS NULL")), (1, 1));
    let run = count(&a, "SELECT max(id) FROM runs");
    assert_eq!(one.ask("GET", &format!("/runs/{run}"), None).await.json()["total"], 2);
    assert!(one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({"scenes": [1]}))).await.status.is_success());
    assert_eq!((tags_on(&a, 1), tags_on(&a, 5), count(&a, "SELECT count(*) FROM markers")), (vec![], vec![5, 6], 3));
    assert!(one.ask("PUT", "/plugins/finder", Some(json!({"scans": {"keep": "often"}}))).await.status.is_client_error());
}

#[tokio::test]
async fn many_scenes_are_scanned_after_each_other_and_the_rest_can_be_taken_back() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    assert_eq!(one.ask("GET", "/moments/scan", None).await.json()["plugin"], Value::Null);
    assert_eq!(one.ask("POST", "/moments/scan", Some(json!({"scenes": [1]}))).await.status, StatusCode::BAD_REQUEST);
    says(&one, json!([{"label": "tag3", "start": 10}])).await;
    a.db.write(|c| Ok(c.execute_batch("UPDATE files SET duration=100 WHERE id IN (3,4); INSERT INTO collections(id,name,created_at,updated_at) VALUES(9,'Ferries',0,0); INSERT INTO collection_scenes VALUES(9,4,0),(9,3,1),(9,2,2)")?)).unwrap();
    for (m, b) in [("GET", None), ("POST", Some(json!({"scenes": [1]}))), ("DELETE", None)] { assert_eq!(two.ask(m, "/moments/scan", b).await.status, StatusCode::FORBIDDEN); }
    look(&a, &one, 1).await;
    let ask = |b: Value| { let one = &one; async move { let r = one.ask("POST", "/moments/scan", Some(b)).await; assert_eq!(r.status, StatusCode::OK); let j = r.json(); ["queued", "scanned", "without", "left"].map(|k| j[k].as_i64().unwrap()) } };
    // Counting starts nothing. Scene 1 was scanned, and 2 has no video of a known length.
    assert_eq!(ask(json!({"scenes": [1, 2, 3, 4, 5], "count": true})).await, [3, 1, 1, 0]);
    assert_eq!(ask(json!({"scenes": [1, 2, 3, 4, 5], "count": true, "again": true})).await, [4, 1, 1, 0]);
    assert_eq!(ask(json!({"query": {}, "count": true})).await, [3, 1, 1, 0]);
    assert_eq!(ask(json!({"collection": 9})).await, [2, 0, 1, 2]);
    // So many at a time goes on after the ones that wait already.
    one.ask("DELETE", "/moments/scan", None).await;
    assert_eq!(ask(json!({"scenes": [1, 2, 3, 4, 5], "limit": 2, "count": true})).await, [2, 1, 1, 0]);
    assert_eq!(ask(json!({"scenes": [1, 2, 3, 4, 5], "limit": 2})).await, [2, 1, 1, 2]);
    assert_eq!(ask(json!({"scenes": [1, 2, 3, 4, 5], "limit": 2})).await, [1, 1, 1, 3]);
    assert_eq!(ask(json!({"scenes": [1, 2, 3, 4, 5], "limit": 2})).await, [0, 1, 1, 3]);
    one.ask("DELETE", "/moments/scan", None).await; ask(json!({"collection": 9})).await;
    // In the order of the collection, and after what someone asks for on a scene's own page.
    let next = "SELECT item FROM jobs WHERE kind='plugin' AND state='waiting' ORDER BY priority DESC,id LIMIT 1";
    assert_eq!(count(&a, next), 4);
    one.ask("POST", "/scenes/5/found/look", None).await; assert_eq!(count(&a, next), 5);
    assert_eq!(one.ask("DELETE", "/moments/scan", None).await.json()["left"], 0);
    assert_eq!(ask(json!({"query": {}, "again": true})).await, [4, 1, 1, 4]);
    run(&a);
    assert_eq!((failures(&a), count(&a, "SELECT count(*) FROM plugin_looks WHERE base<>''")), (vec![], 4));
    assert_eq!(ask(json!({"query": {}})).await, [0, 4, 1, 0]);
}

#[tokio::test]
async fn new_scenes_are_scanned_only_when_that_was_chosen() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    says(&one, json!([{"label": "tag3", "start": 10}])).await;
    let came = |s: i64| { a.db.write(|c| found::new_scene(c, s)).unwrap(); count(&a, "SELECT count(*) FROM jobs WHERE kind='plugin'") };
    assert_eq!(came(1), 0);
    one.ask("PUT", "/plugins/finder", Some(json!({"scans": {"new_scenes": true}}))).await;
    assert_eq!((came(1), count(&a, "SELECT priority FROM jobs WHERE kind='plugin'")), (1, 5));
    one.ask("PUT", "/plugins/finder", Some(json!({"on": false}))).await;
    assert_eq!(came(5), 1);
    // A plugin that doesn't look at videos has nothing to choose there.
    install(&a, "painter", &manifest("1").replace("finder", "painter").replace("\"moments\"]", "\"portrait-clip\"]").replace("scene.video", "performer.photo"));
    assert_eq!(one.ask("PUT", "/plugins/painter", Some(json!({"scans": {}}))).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn background_work_says_which_plugin_did_what_and_what_came_of_it() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM scene_tags WHERE scene_id=5; UPDATE files SET duration=100 WHERE id=3")?)).unwrap(); a.library_changed(&[5]).unwrap();
    says(&one, json!({"moments": [{"label": "tag3", "start": 10}, {"label": "tag4", "start": 30}], "tags": [{"label": "tag5"}]})).await;
    one.ask("POST", "/moments/scan", Some(json!({"scenes": [5, 3]}))).await;
    let j = one.ask("GET", "/jobs", None).await.json();
    let by = json!({"plugin": "finder", "name": "Fake finder", "task": "moments"});
    let w = j["waiting"].as_array().unwrap().iter().find(|w| w["kind"] == "plugin").unwrap();
    assert_eq!((&w["only"], &w["count"], &w["by"], &w["held"]), (&json!("finder:moments"), &json!(2), &by, &Value::Null));
    // Why it doesn't go on.
    let why = |set: &'static str| { a.db.write(|c| Ok(c.execute_batch(set)?)).unwrap(); let one = &one; async move { one.ask("GET", "/jobs", None).await.json()["waiting"].as_array().unwrap().iter().find(|w| w["kind"] == "plugin").unwrap()["held"].clone() } };
    assert_eq!(why("UPDATE plugins SET place='away'").await, "no_machine");
    assert_eq!(why("INSERT INTO workers(id,name,created_at,seen_at) VALUES(1,'Attic',0,1); INSERT INTO plugin_workers VALUES('finder',1)").await, "asleep");
    assert_eq!(why("UPDATE workers SET seen_at=unixepoch()").await, Value::Null);
    assert_eq!(why("UPDATE plugins SET state='off'").await, "off");
    assert_eq!(why("UPDATE plugins SET state='on',place='here'; DELETE FROM workers").await, Value::Null);
    run(&a);
    let j = one.ask("GET", "/jobs", None).await.json();
    // Other tests' work is in the same list, so look for what only this one has.
    let d = j["recent"].as_array().unwrap().iter().find(|d| d["by"] == by && d["scene"] == 5 && d["result"] == "found 2 moments and 1 tag").unwrap_or_else(|| panic!("{}", j["recent"]));
    assert!(d["name"].is_string() && d["ok"] == json!(true), "{d}");
    // One that didn't work says the same.
    says(&one, json!([{"label": "tag3", "start": 500}])).await;
    one.ask("POST", "/scenes/5/found/look", None).await; run(&a);
    let f = one.ask("GET", "/jobs", None).await.json()["failed"][0].clone();
    assert_eq!((&f["by"], &f["scene"]), (&by, &json!(5))); assert!(f["error"].as_str().unwrap().contains("outside the video"));
    // Nor does it name a scene of a library someone doesn't see, though they run the server.
    a.db.write(|c| Ok(c.execute("DELETE FROM library_people WHERE library_id=2 AND person_id=1", [])?)).unwrap();
    let j = one.ask("GET", "/jobs", None).await.json();
    assert_eq!((j["failed"].as_array().unwrap().len(), j["recent"].as_array().unwrap().iter().any(|d| d["scene"] == 5)), (0, false), "{j}");
}

#[test]
fn what_a_plugin_says_becomes_steps_and_counting_on_is_one_step() {
    let mut n = crate::work::Now::new("plugin", Some("finder:moments".into()), 1);
    for x in ["Loading", "Frame 1 of 90", "Frame 2 of 90", "Frame 90 of 90", "Saving"] { n.say(x); }
    assert_eq!((n.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), n.note.as_deref()), (vec!["Loading", "Frame 90 of 90"], Some("Saving")));
    assert_eq!(n.left(), None);
    // Copying took a minute; since it began, a quarter took 20 seconds.
    n.since -= 80; n.far(0.0); n.far(0.25); n.began.as_mut().unwrap().0 -= std::time::Duration::from_secs(20);
    assert!((60..=62).contains(&n.left().unwrap()));
}

#[tokio::test]
async fn a_scene_says_why_it_waits_can_be_stopped_and_knows_when_the_plugin_changed() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM jobs; UPDATE files SET duration=100 WHERE id IN (1,3)")?)).unwrap();
    says(&one, json!([{"label": "tag3", "start": 10}])).await;
    // The first of two is next; the other waits after it.
    for s in [1, 3] { one.ask("POST", &format!("/scenes/{s}/found/look"), None).await; }
    let of = async |s: i64| one.ask("GET", &format!("/scenes/{s}/found"), None).await.json();
    assert_eq!((of(1).await["ahead"].clone(), of(3).await["ahead"].clone(), of(3).await["held"].clone()), (json!(0), json!(1), Value::Null));
    a.db.write(|c| Ok(c.execute("UPDATE plugins SET place='away'", [])?)).unwrap();
    assert_eq!(of(1).await["held"], "no_machine");
    a.db.write(|c| Ok(c.execute("UPDATE plugins SET place='here'", [])?)).unwrap();
    a.work.settings.lock().unwrap().paused = true; assert_eq!(of(1).await["paused"], true); a.work.settings.lock().unwrap().paused = false;
    // Only who may edit stops it, and only that scene.
    assert_eq!(two.ask("DELETE", "/scenes/1/found/look", None).await.status, StatusCode::FORBIDDEN);
    assert_eq!(one.ask("DELETE", "/scenes/1/found/look", None).await.status, StatusCode::NO_CONTENT);
    assert_eq!((of(1).await["looking"].clone(), of(3).await["looking"].clone(), of(3).await["ahead"].clone()), (json!("no"), json!("waiting"), json!(0)));
    run(&a);
    let f = of(3).await; assert_eq!((&f["looking"], &f["changed"]), (&json!("done"), &json!(false)));
    // A second look that is stopped keeps what was found, and isn't a change of the plugin. Other settings are.
    one.ask("POST", "/scenes/3/found/look", None).await; one.ask("DELETE", "/scenes/3/found/look", None).await;
    let f = of(3).await; assert_eq!((&f["looking"], &f["changed"], f["at"].is_i64(), starts(&f)), (&json!("no"), &json!(false), true, vec![10.0]));
    look(&a, &one, 3).await; says(&one, json!([{"label": "tag3", "start": 20}])).await;
    let f = of(3).await; assert_eq!((&f["looking"], &f["changed"]), (&json!("no"), &json!(true)));
}

#[tokio::test]
async fn results_list_every_scene_it_went_through_with_what_came_of_it() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let get = async |q: &str| one.ask("GET", &format!("/moments/results{q}"), None).await.json();
    assert_eq!((get("").await["plugin"].clone(), get("").await["total"].clone()), (Value::Null, json!(0)));
    a.db.write(|c| Ok(c.execute_batch("UPDATE files SET duration=100 WHERE id=3; DELETE FROM scene_tags WHERE scene_id IN (1,3,5)")?)).unwrap(); a.library_changed(&[1, 3, 5]).unwrap();
    let ids = |r: &Value| { let mut v: Vec<i64> = r["items"].as_array().unwrap().iter().map(|i| i["scene"]["id"].as_i64().unwrap()).collect(); v.sort(); v };
    // One with something, one with nothing, and one that didn't work.
    says(&one, json!({"moments": [{"label": "tag3", "start": 10, "sure": 0.9}, {"label": "tag3", "start": 30}, {"label": "Leap", "start": 60, "sure": 0.2}], "tags": [{"label": "tag5"}], "tracks": {"spacing": 10, "rows": [{"label": "tag3", "blocks": [[10, 40]], "color": "#ff8800"}]}})).await;
    look(&a, &one, 1).await;
    says(&one, json!([])).await; look(&a, &one, 5).await;
    says(&one, json!([{"label": "x", "start": -1}])).await; look(&a, &one, 3).await;
    let r = get("").await;
    assert_eq!((ids(&r), &r["scenes"]), (vec![1, 3, 5], &json!({"all": 3, "waiting": 1, "added": 0, "nothing": 1, "failed": 1})), "{r}");
    let of = |r: &Value, id: i64| r["items"].as_array().unwrap().iter().find(|i| i["scene"]["id"] == id).unwrap().clone();
    let s = of(&r, 1);
    assert_eq!((&s["moments"], &s["tags"]["open"], s["sure"].as_array().unwrap().len(), s["unsure"].as_array().unwrap().len(), &s["sure_tags"]), (&json!({"open": 3, "added": 0, "refused": 0}), &json!(1), 2, 1, &json!(["tag5"])));
    assert_eq!((&s["line"], &s["words"][0]["n"], &s["words"][0]["tag"]["id"]), (&json!([{"from": 10.0, "to": 40.0, "name": "tag3", "color": "#ff8800"}]), &json!(2), &json!(3)));
    assert!(of(&r, 3)["error"].as_str().unwrap().contains("outside the video"), "{r}");
    for (q, want) in [("?show=waiting", vec![1]), ("?show=nothing", vec![5]), ("?show=failed", vec![3]), ("?show=added", vec![]), ("?label=Leap", vec![1]), ("?label=Gone", vec![])] { assert_eq!(ids(&get(q).await), want, "{q}"); }
    assert_eq!((ids(&get("?limit=1").await).len(), ids(&get("?offset=2").await).len(), get("?limit=1").await["total"].clone()), (1, 1, json!(3)));
    // What was added knows its run, and undoing that leaves it waiting again.
    let run = one.ask("POST", "/scenes/1/found", Some(json!({"add": s["sure"], "refuse": s["unsure"], "add_tags": ["tag5"]}))).await.json()["run"].clone();
    let r = get("?show=added").await;
    assert_eq!((&of(&r, 1)["run"], &of(&r, 1)["moments"], &r["words"].as_array().unwrap().iter().any(|w| w["label"] == "Leap")), (&run, &json!({"open": 0, "added": 2, "refused": 1}), &false));
    one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({"scenes": [1]}))).await;
    assert_eq!((ids(&get("?show=waiting").await), ids(&get("?show=added").await)), (vec![1], vec![]));
    assert_eq!(two.ask("GET", "/moments/results", None).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_moment_gets_the_tags_of_its_further_words_and_keeps_them_through_a_merge() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    a.db.write(|c| Ok(c.execute("UPDATE files SET duration=100 WHERE id=3", [])?)).unwrap();
    // One that is a tag with two kinds, of which one is a tag, and one that isn't a tag but whose kind is.
    says(&one, json!([{"label": "tag3", "start": 10, "more": ["tag4", "Unheard of"]}, {"label": "Leap", "start": 40, "more": ["tag5"]}])).await;
    let f = look(&a, &one, 3).await;
    assert_eq!(failures(&a), Vec::<String>::new());
    let more = |f: &Value, i: usize| f["moments"][i]["more"].as_array().unwrap().iter().map(|m| (m["label"].as_str().unwrap().to_string(), m["tag"]["id"].as_i64())).collect::<Vec<_>>();
    let want = [("tag4".to_string(), Some(4)), ("Unheard of".to_string(), None)];
    assert_eq!((more(&f, 0), more(&f, 1)), (want.to_vec(), vec![("tag5".to_string(), Some(5))]));
    // Part of another scene and back: what waits still knows its further words.
    let merged = one.ask("POST", "/scenes/merge", Some(json!({"into": 1, "scenes": [3]}))).await.json()["run"].as_i64().unwrap();
    assert_eq!(one.ask("POST", &format!("/runs/{merged}/undo"), Some(json!({}))).await.status, StatusCode::OK);
    let f = one.ask("GET", "/scenes/3/found", None).await.json();
    assert_eq!(more(&f, 0), want);
    let run = one.ask("POST", "/scenes/3/found", Some(json!({"add": [f["moments"][0]["id"], f["moments"][1]["id"]]}))).await.json()["run"].clone();
    let rows: String = a.db.read(|c| Ok(c.query_row("SELECT json_group_array(json_array(tag_id,title,(SELECT group_concat(tag_id) FROM marker_tags WHERE marker_id=m.id))) FROM (SELECT * FROM markers ORDER BY seconds) m", [], |r| r.get(0))?)).unwrap();
    assert_eq!(rows, r#"[[3,null,"4"],[5,"Leap",null]]"#);
    one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await;
    assert_eq!((more(&one.ask("GET", "/scenes/3/found", None).await.json(), 0), count(&a, "SELECT count(*) FROM markers")), (want.to_vec(), 0));
    for (bad, why) in [(json!(["tag3"]), "twice"), (json!(["a", "a"]), "twice"), (json!([""]), "label"), (json!(["a", "b", "c", "d", "e", "f"]), "more than 5")] {
        let e = found::check(&json!({"moments": [{"label": "tag3", "start": 5, "more": bad}]}), 100.0).unwrap_err().to_string(); assert!(e.contains(why), "{e}");
    }
}

#[tokio::test]
async fn a_look_on_a_worker_machine_stops_at_once() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    says(&one, json!([{"label": "tag3", "start": 10}])).await;
    look(&a, &one, 1).await;
    let key = new_worker(&one, "finder", "box").await;
    assert_eq!(one.ask("PUT", "/plugins/finder", Some(json!({"place": "away"}))).await.status, StatusCode::OK);
    let of = async || one.ask("GET", "/scenes/1/found", None).await.json();
    let w = Client::new(&a);
    let say = async |job: &Value, what: &str, b: Value| w.as_worker(&key, "POST", &format!("/work/{}/{what}", job["lease"].as_str().unwrap()), Some(b.to_string().into_bytes())).await.status;
    one.ask("POST", "/scenes/1/found/look", None).await;
    let job = claim(&w, &key).await;
    assert_eq!((say(&job, "progress", json!({"done": 0.4})).await, of().await["looking"].clone()), (StatusCode::OK, json!("working")));
    // The page needn't wait for the machine's next word, and what was found before stays.
    assert_eq!(one.ask("DELETE", "/scenes/1/found/look", None).await.status, StatusCode::NO_CONTENT);
    let f = of().await; assert_eq!((&f["looking"], starts(&f), count(&a, "SELECT count(*) FROM jobs")), (&json!("no"), vec![10.0], 0));
    // The machine hears that the job is gone, also if it was done just then: that result isn't kept.
    assert_eq!(say(&job, "progress", json!({"done": 0.5})).await, StatusCode::GONE);
    assert_eq!(say(&job, "result", json!({"moments": [{"label": "tag3", "start": 50}]})).await, StatusCode::GONE);
    assert_eq!((starts(&of().await), failures(&a)), (vec![10.0], vec![]));
    // Asked again, it runs again: the stop was for that one only.
    one.ask("POST", "/scenes/1/found/look", None).await;
    let job = claim(&w, &key).await;
    assert_eq!(say(&job, "result", json!({"moments": [{"label": "tag3", "start": 50}]})).await, StatusCode::NO_CONTENT);
    assert_eq!((of().await["looking"].clone(), starts(&of().await)), (json!("done"), vec![50.0]));
}

#[tokio::test]
async fn a_look_that_is_stopped_as_it_begins_does_not_run() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    says(&one, json!([{"label": "tag3", "start": 10}])).await;
    one.ask("POST", "/scenes/1/found/look", None).await;
    // Taken from the queue, and not among what is being done yet.
    let (id, options): (i64, String) = a.db.write(|c| Ok(c.query_row("UPDATE jobs SET state='running' RETURNING id,options", [], |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap();
    assert!(a.work.now.lock().unwrap().is_empty());
    assert_eq!(one.ask("DELETE", "/scenes/1/found/look", None).await.status, StatusCode::NO_CONTENT);
    let options: Value = serde_json::from_str(&options).unwrap();
    plugins::make(&a, id, 1, &options).unwrap();
    assert_eq!(count(&a, "SELECT count(*) FROM plugin_looks"), 0);
    crate::work::close_taken(&a, crate::work::Taken { id, item: 1, options, attempts: 1 }, 0.0, Ok(())).unwrap();
    assert!(!plugins::stopped(&a, id) && failures(&a).is_empty());
    assert_eq!(starts(&look(&a, &one, 1).await), [10.0]);
}

#[tokio::test]
async fn a_plugin_tries_how_fast_it_is_where_it_runs() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let get = async || one.ask("GET", "/plugins/finder/trial", None).await.json();
    let start = async || one.ask("POST", "/plugins/finder/trial", None).await;
    // One that can't be tried has none.
    assert_eq!((start().await.status, one.ask("GET", "/plugins", None).await.json()[0]["trial"].clone()), (StatusCode::NOT_FOUND, json!(false)));
    let can = manifest("0.1.0").replace("[settings]", "trial = true\n[settings]\nmodel = \"Fast\"") + "[choices]\nmodel = [\"Fast\", \"Large\"]\n";
    let e = plugins::parse_manifest(&can.replace("[choices]\nmodel = [\"Fast\", \"Large\"]\n", "")).unwrap_err();
    assert_eq!(e, "To try its speed it needs choices, and has to ask to read scene.video");
    install(&a, "finder", &can);
    assert_eq!(start().await.json()["error"]["message"], "Turn it on first");
    let choice = |model: &str, seconds: f64| json!({"settings": {"model": model}, "seconds": seconds});
    let good = json!({"with": "the processor", "options": [choice("Fast", 30.0), choice("Large", 95.5)], "suggested": 1});
    says(&one, good.clone()).await;
    // Nobody else sees or starts it, and nothing is tried by itself.
    assert_eq!(two.ask("POST", "/plugins/finder/trial", None).await.status, StatusCode::FORBIDDEN);
    run(&a);
    assert_eq!(get().await, json!({"state": "no", "done": null, "note": null, "held": null, "error": null, "tried": []}));
    assert_eq!(start().await.json()["state"], "waiting");
    assert_eq!(start().await.status, StatusCode::OK);
    assert_eq!(count(&a, "SELECT count(*) FROM jobs"), 1, "asked twice is one try");
    run(&a);
    let got = get().await;
    assert_eq!((failures(&a), got["state"].as_str(), got["tried"].as_array().map(Vec::len)), (vec![], Some("no"), Some(1)));
    assert_eq!((&got["tried"][0]["machine"], &got["tried"][0]["options"][1], &got["tried"][0]["suggested"]), (&Value::Null, &choice("Large", 95.5), &json!(1)));
    assert_eq!(count(&a, "SELECT (SELECT count(*) FROM plugin_looks)+(SELECT count(*) FROM plugin_found)"), 0, "it says nothing about the video");
    // One that doesn't work says why, and what was measured before stays. Asking again forgets it.
    says(&one, json!([])).await;
    start().await; run(&a);
    let got = get().await;
    assert_eq!((got["error"].as_str(), got["tried"].as_array().map(Vec::len)), (Some("no card"), Some(1)));
    assert_eq!(start().await.json()["error"], Value::Null);
    assert_eq!(one.ask("DELETE", "/plugins/finder/trial", None).await.status, StatusCode::NO_CONTENT);
    assert_eq!((get().await["state"].clone(), count(&a, "SELECT count(*) FROM jobs")), (json!("no"), 0));
    // On a worker machine it gets the video there, and its times are kept beside those of this server.
    let key = new_worker(&one, "finder", "Box").await;
    assert_eq!(one.ask("PUT", "/plugins/finder", Some(json!({"place": "away"}))).await.status, StatusCode::OK);
    start().await;
    let w = Client::new(&a);
    let job = claim(&w, &key).await;
    assert_eq!((&job["kind"], &job["input"]["kind"], job["files"]["video"]["bytes"].as_u64().is_some_and(|b| b > 0)), (&json!("trial"), &json!("trial"), true));
    assert_eq!(get().await["state"], "running");
    let lease = job["lease"].as_str().unwrap();
    assert_eq!(w.as_worker(&key, "POST", &format!("/work/{lease}/result"), Some(good.to_string().into_bytes())).await.status, StatusCode::NO_CONTENT);
    let got = get().await;
    let on: Vec<&Value> = got["tried"].as_array().unwrap().iter().map(|x| &x["machine"]).collect();
    assert!(on.len() == 2 && on.contains(&&json!("Box")) && on.contains(&&Value::Null), "{on:?}");
    // Without a video there is nothing to try it with.
    a.db.write(|c| Ok(c.execute_batch("UPDATE files SET duration=30")?)).unwrap();
    assert_eq!(start().await.json()["error"]["message"], "The library has no video of at least a minute to try it with");
    // It goes with the plugin.
    one.ask("PUT", "/plugins/finder", Some(json!({"on": false}))).await;
    assert_eq!(one.ask("DELETE", "/plugins/finder", None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(count(&a, "SELECT count(*) FROM plugin_trials"), 0);
}

#[test]
fn what_a_plugin_may_say_it_measured() {
    let m = plugins::parse_manifest(&(manifest("1").replace("[settings]", "trial = true\n[settings]\nmodel = \"Fast\"\nfree = \"\"") + "[choices]\nmodel = [\"Fast\", \"Large\"]\n")).unwrap();
    let one = |k: &str, v: &str, s: f64| json!({"with": "the processor", "options": [{"settings": {k: v}, "seconds": s}], "suggested": 0});
    assert!(crate::trial::check(&m, &one("model", "Large", 5.0)).is_ok());
    let changed = |k: &str, v: Value| { let mut r = one("model", "Fast", 5.0); r[k] = v; r };
    for (bad, why) in [
        (one("model", "Huge", 5.0), "isn't one of its choices"), (one("free", "x", 5.0), "isn't one of its choices"), (one("other", "x", 5.0), "isn't one of its choices"),
        (one("model", "Fast", 0.0), "can't be right"), (changed("suggested", json!(1)), "isn't there"), (changed("options", json!([])), "0 choices"), (changed("with", json!("a\nb")), "one line"),
        (changed("options", json!([{"settings": {}, "seconds": 1}])), "without settings"), (changed("options", json!([{"settings": {"model": "Fast"}, "seconds": 1, "scene": 2}])), "can't be read"),
    ] {
        let e = crate::trial::check(&m, &bad).unwrap_err().to_string();
        assert!(e.contains(why), "{bad}: {e}");
    }
}

#[tokio::test]
async fn unsure_ones_come_word_by_word_and_a_single_yes_is_taken_back() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    assert_eq!(one.ask("GET", "/moments/found/unsure", None).await.json()["plugin"], Value::Null);
    says(&one, json!([{"label": "Leap", "start": 10, "end": 20, "sure": 0.3}, {"label": "TAG3", "start": 30, "sure": 0.2}, {"label": "Leap", "start": 50, "end": 60, "sure": 0.4}, {"label": "TAG3", "start": 70, "sure": 0.9}, {"label": "Leap", "start": 80}])).await;
    look(&a, &one, 1).await; look(&a, &one, 5).await;
    let list = async |q: &str| {
        let j = one.ask("GET", &format!("/moments/found/unsure{q}"), None).await.json();
        let m: Vec<(String, i64, f64)> = j["moments"].as_array().unwrap().iter().map(|m| (m["moment"]["label"].as_str().unwrap().into(), m["scene"]["id"].as_i64().unwrap(), m["moment"]["seconds"].as_f64().unwrap())).collect();
        (j["total"].as_u64().unwrap(), m, j)
    };
    let l = |s: &str, scene: i64, at: f64| (s.to_owned(), scene, at);
    // The word found most often first, then scene by scene. What it is sure of, or says nothing about, isn't there.
    let (n, m, j) = list("").await;
    assert_eq!((n, m), (6, vec![l("Leap", 5, 10.0), l("Leap", 5, 50.0), l("Leap", 1, 10.0), l("Leap", 1, 50.0), l("TAG3", 5, 30.0), l("TAG3", 1, 30.0)]));
    assert_eq!((&j["words"][0]["n"], &j["words"][1]["n"], &j["words"][1]["tag"]["id"], &j["moments"][4]["moment"]["tag"]["id"]), (&json!(4), &json!(2), &json!(3), &json!(3)));
    assert_eq!(one.ask("GET", "/moments/results", None).await.json()["unsure"], 6);
    let (n, m, j) = list("?label=TAG3").await;
    assert_eq!((n, m, j["words"].as_array().unwrap().len()), (2, vec![l("TAG3", 5, 30.0), l("TAG3", 1, 30.0)], 2));
    assert_eq!(list("?scene=1&offset=1&limit=1").await.1, [l("Leap", 1, 50.0)]);
    assert_eq!(two.ask("GET", "/moments/found/unsure", None).await.status, StatusCode::FORBIDDEN);
    // Two of a scene are added in one run, and only one of them is taken back, also after someone changed it.
    let ids: Vec<i64> = list("?scene=1").await.2["moments"].as_array().unwrap().iter().map(|m| m["moment"]["id"].as_i64().unwrap()).collect();
    let say = async |b: Value| { let r = one.ask("POST", "/scenes/1/found", Some(b)).await; assert_eq!(r.status, StatusCode::OK); r.json() };
    let run = say(json!({"add": [ids[0]]})).await["run"].clone();
    assert_eq!(say(json!({"add": [ids[1]], "run": run})).await["run"], run);
    a.db.write(|c| Ok(c.execute("UPDATE markers SET title='Mine' WHERE seconds=50", [])?)).unwrap();
    // Without the run, or with one of someone else, nothing happens.
    say(json!({"take_back": [ids[1]]})).await; say(json!({"take_back": [ids[1]], "run": 999})).await;
    assert_eq!(count(&a, "SELECT count(*) FROM markers"), 2);
    say(json!({"take_back": [ids[1]], "run": run})).await;
    assert_eq!((count(&a, "SELECT count(*) FROM markers WHERE seconds=10"), count(&a, "SELECT count(*) FROM markers")), (1, 1));
    assert_eq!(list("?scene=1").await.1, [l("Leap", 1, 50.0), l("TAG3", 1, 30.0)]);
    assert_eq!(count(&a, "SELECT count(*) FROM runs WHERE undone_at IS NOT NULL"), 0);
    // The last one taken back leaves nothing to undo, and the next yes starts anew.
    say(json!({"take_back": [ids[0]], "run": run})).await;
    assert_eq!((count(&a, "SELECT count(*) FROM markers"), count(&a, "SELECT count(*) FROM runs WHERE undone_at IS NOT NULL")), (0, 1));
    assert_ne!(say(json!({"add": [ids[0]], "run": run})).await["run"], run);
    // Another file: what was found in the one before isn't about it.
    a.db.write(|c| Ok(c.execute("UPDATE files SET size=size+1 WHERE id=5", [])?)).unwrap();
    assert_eq!(list("?scene=5").await.0, 0);
}

#[tokio::test]
async fn training_makes_way_for_other_work_and_goes_on_after_it() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let ask = async |how: &str| one.ask(how, "/plugins/finder/training", None).await;
    // One that has nothing to train has none.
    assert_eq!(ask("POST").await.status, StatusCode::NOT_FOUND);
    install(&a, "finder", &manifest("0.1.0").replace("adds = [", "adds = [\"training\", "));
    assert_eq!(ask("POST").await.json()["error"]["message"], "Turn it on first");
    let steps = async |n: &str| { let r = one.ask("PUT", "/plugins/finder", Some(json!({"on": true, "settings": {"moments": n}}))).await; assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body)); };
    steps("3").await;
    assert_eq!(two.ask("POST", "/plugins/finder/training", None).await.status, StatusCode::FORBIDDEN);
    // With nothing else to do it learns everything in one turn.
    assert_eq!(ask("POST").await.json()["state"], "waiting");
    assert_eq!((ask("POST").await.status, count(&a, "SELECT count(*) FROM jobs")), (StatusCode::OK, 1), "asked twice is one training");
    run(&a);
    assert_eq!((failures(&a), ask("GET").await.json()["state"].clone()), (vec![], json!("no")));
    // Something else waits: it saves after a step, and is after it in the queue. That isn't a try that failed.
    steps("100000").await;
    ask("POST").await;
    assert_eq!(one.ask("POST", "/scenes/1/found/look", None).await.status, StatusCode::OK);
    a.db.write(|c| Ok(c.execute("UPDATE jobs SET priority=0 WHERE json_extract(options,'$.kind')='moments'", [])?)).unwrap();
    assert!(crate::work::one(&a, "plugin"));
    let got = ask("GET").await.json();
    assert_eq!((&got["state"], got["done"].as_f64().is_some_and(|d| d > 0.0), &got["error"]), (&json!("waiting"), true, &Value::Null));
    assert_eq!(count(&a, "SELECT attempts FROM jobs WHERE json_extract(options,'$.kind')='training'"), 0);
    a.db.write(|c| Ok(c.execute("UPDATE jobs SET priority=60 WHERE json_extract(options,'$.kind')='moments'", [])?)).unwrap();
    assert!(crate::work::one(&a, "plugin"));
    assert_eq!(count(&a, "SELECT count(*) FROM jobs WHERE json_extract(options,'$.kind')='moments' AND state='waiting'"), 0, "the other work goes first");
    // It goes on where it was, and someone who stops it has it stopped.
    let saved: u64 = std::fs::read_to_string(plugins::folder(&a, "finder").join("store/step")).unwrap().parse().unwrap();
    assert!(saved >= 1);
    assert_eq!(ask("DELETE").await.status, StatusCode::NO_CONTENT);
    assert_eq!((ask("GET").await.json()["state"].clone(), count(&a, "SELECT count(*) FROM jobs WHERE json_extract(options,'$.kind')='training'")), (json!("no"), 0));
    // What goes wrong is said, and gone when it is started again.
    steps("0").await;
    ask("POST").await; run(&a);
    assert_eq!(ask("GET").await.json()["error"], "nothing to learn from");
    assert_eq!(ask("POST").await.json()["error"], Value::Null);
}

#[tokio::test]
async fn a_worker_machine_is_told_to_pause_training_once_it_took_something_else() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    install(&a, "finder", &manifest("0.1.0").replace("adds = [", "adds = [\"training\", "));
    says(&one, json!([])).await;
    let key = new_worker(&one, "finder", "Box").await;
    assert_eq!(one.ask("PUT", "/plugins/finder", Some(json!({"place": "away"}))).await.status, StatusCode::OK);
    let w = Client::new(&a);
    let post = async |path: &str, body: Value| w.as_worker(&key, "POST", path, Some(body.to_string().into_bytes())).await;
    one.ask("POST", "/plugins/finder/training", None).await;
    let job = claim(&w, &key).await;
    assert_eq!((&job["kind"], &job["input"]), (&json!("training"), &json!({"kind": "training"})));
    let lease = job["lease"].as_str().unwrap().to_string();
    let far = async |done: f64| post(&format!("/work/{lease}/progress"), json!({"done": done, "note": "Learning"})).await.json()["pause"].clone();
    assert_eq!(far(0.1).await, false);
    assert_eq!(one.ask("GET", "/plugins/finder/training", None).await.json()["machine"], "Box");
    // Waiting isn't enough, as this machine may not be able to do it: it has to have taken it.
    look(&a, &one, 1).await;
    assert_eq!(far(0.2).await, false);
    let next = post("/work/claim", json!({"holding": [lease]})).await.json();
    assert_eq!((&next["kind"], far(0.3).await), (&json!("moments"), json!(true)));
    assert_eq!(post(&format!("/work/{lease}/result"), json!({"more": true})).await.status, StatusCode::NO_CONTENT);
    let got = one.ask("GET", "/plugins/finder/training", None).await.json();
    assert_eq!((&got["state"], &got["done"]), (&json!("waiting"), &json!(0.3)));
    // While the machine does that, training isn't what it gets ready for.
    let other = next["lease"].as_str().unwrap().to_string();
    assert_eq!(post("/work/claim", json!({"holding": [other]})).await.status, StatusCode::NO_CONTENT);
    post(&format!("/work/{other}/result"), json!({"moments": []})).await;
    let job = claim(&w, &key).await;
    assert_eq!(job["kind"], "training");
    // All work in the background is paused, and that is a reason too.
    let lease = job["lease"].as_str().unwrap().to_string();
    assert_eq!(one.ask("PATCH", "/settings", Some(json!({"paused": true}))).await.status, StatusCode::OK);
    assert_eq!(post(&format!("/work/{lease}/progress"), json!({"done": 0.4})).await.json()["pause"], true);
    // One that doesn't say whether there is more broke the rules.
    assert_eq!(post(&format!("/work/{lease}/result"), json!({})).await.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_machine_has_its_plugin_save_and_does_the_other_job() {
    use crate::machine::{Machine, Server};
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    install(&a, "finder", &manifest("0.1.0").replace("adds = [", "adds = [\"training\", "));
    assert_eq!(one.ask("PUT", "/plugins/finder", Some(json!({"on": true, "settings": {"moments": "100000"}}))).await.status, StatusCode::OK);
    let key = new_worker(&one, "finder", "Box").await;
    assert_eq!(one.ask("PUT", "/plugins/finder", Some(json!({"place": "away"}))).await.status, StatusCode::OK);
    one.ask("POST", "/plugins/finder/training", None).await;
    let (base, home) = (served(&a).await, t.path().join("machine"));
    let machine = { let home = home.clone(); tokio::task::spawn_blocking(move || Machine::new(&home, Server::new(&base, &key)).round(Some(2)).unwrap()) };
    let training = async || one.ask("GET", "/plugins/finder/training", None).await.json();
    while training().await["note"] != "Learning" { assert!(!machine.is_finished()); tokio::time::sleep(std::time::Duration::from_millis(50)).await; }
    assert_eq!(one.ask("POST", "/scenes/1/found/look", None).await.status, StatusCode::OK);
    assert_eq!(machine.await.unwrap(), 2);
    let got = training().await;
    assert_eq!((&got["state"], got["done"].as_f64().is_some_and(|d| d > 0.0)), (&json!("waiting"), true), "{got}");
    assert_eq!(count(&a, "SELECT count(*) FROM jobs WHERE json_extract(options,'$.kind')='moments' AND state IN ('waiting','running')"), 0);
    assert!(home.join("plugins/finder/store/step").is_file(), "it saved on the machine");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_machine_trains_with_the_plugin_as_it_is_now() {
    use crate::machine::{Machine, Server};
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    install(&a, "finder", &manifest("0.1.0").replace("adds = [", "adds = [\"training\", "));
    assert_eq!(one.ask("PUT", "/plugins/finder", Some(json!({"on": true, "settings": {"moments": "3"}}))).await.status, StatusCode::OK);
    let key = new_worker(&one, "finder", "Box").await;
    assert_eq!(one.ask("PUT", "/plugins/finder", Some(json!({"place": "away"}))).await.status, StatusCode::OK);
    let (base, home) = (served(&a).await, t.path().join("machine"));
    let machine = { let home = home.clone(); tokio::task::spawn_blocking(move || Machine::new(&home, Server::new(&base, &key)).round(Some(1)).unwrap()) };
    // It is set up and asks for work. Its next hello is half a minute away.
    let state = || a.db.read(|c| Ok(c.query_row("SELECT state FROM workers", [], |r| r.get::<_, String>(0))?)).unwrap();
    while !home.join("plugins/finder/.package").is_file() || state() != "Ready" { assert!(!machine.is_finished()); tokio::time::sleep(std::time::Duration::from_millis(50)).await; }
    std::fs::write(crate::plugins::folder(&a, "finder").join("recipe.txt"), "new").unwrap();
    assert_eq!(one.ask("POST", "/plugins/finder/training", None).await.status, StatusCode::OK);
    assert_eq!(machine.await.unwrap(), 1);
    assert_eq!(std::fs::read_to_string(home.join("plugins/finder/recipe.txt")).unwrap_or_default(), "new", "it had it before it began");
    assert_eq!((one.ask("GET", "/plugins/finder/training", None).await.json()["error"].clone(), state()), (Value::Null, "Ready".into()));
}

#[tokio::test]
async fn a_plugin_that_does_not_pause_is_stopped() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    install(&a, "finder", &manifest("0.1.0").replace("adds = [", "adds = [\"training\", ").replace("moments = \"\"", "moments = \"100000\"\nmode = \"deaf\""));
    assert_eq!(one.ask("PUT", "/plugins/finder", Some(json!({"on": true}))).await.status, StatusCode::OK);
    one.ask("POST", "/plugins/finder/training", None).await;
    one.ask("POST", "/scenes/1/found/look", None).await;
    a.db.write(|c| Ok(c.execute("UPDATE jobs SET priority=0 WHERE json_extract(options,'$.kind')='moments'", [])?)).unwrap();
    assert!(crate::work::one(&a, "plugin"));
    assert_eq!(one.ask("GET", "/plugins/finder/training", None).await.json()["error"], "It didn't pause in time");
}
