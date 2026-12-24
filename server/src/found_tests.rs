//! Moments a plugin finds: the same fake plugin program as in `plugin_tests`, playing one that looks at videos.
use crate::plugin_tests::{failures, install, run};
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

    // A no can be taken back.
    let r = one.ask("POST", "/scenes/1/found", Some(json!({"reopen": [id(1)]}))).await.json();
    assert_eq!((&r["run"], starts(&r["found"])), (&Value::Null, vec![10.0, 40.0, 90.0]));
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
