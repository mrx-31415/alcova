//! Sparks: whose they are, who they count for, and what becomes of them when what they are about changes.
use crate::App;
use crate::tests::{Client, library};
use axum::http::StatusCode;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

/// Performers 1 and 2 are in scenes 1 and 2, 3 only in scene 1. Nothing was counted in Stash, and the last one is hidden.
fn setup(t: &Path) -> Arc<App> {
    let a = library(t, 12);
    a.db.write(|c| Ok(c.execute_batch("UPDATE people SET can_edit=1 WHERE id=2; DELETE FROM history; DELETE FROM scene_performers;
        INSERT INTO scene_performers VALUES(1,1),(1,2),(1,3),(2,1),(2,2)")?)).unwrap();
    a.index.load(&a.db).unwrap();
    a
}
async fn give(c: &Client<'_>, body: Value) -> i64 {
    let r = c.ask("POST", "/me/sparks", Some(body)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.json());
    r.json()["id"].as_i64().unwrap()
}
/// Performer and time of each in a scene.
async fn of(c: &Client<'_>, scene: i64) -> Value { c.ask("GET", &format!("/me/sparks?scene={scene}"), None).await.json().as_array().unwrap().iter().map(|s| json!([s["performer"], s["seconds"]])).collect() }
async fn scene(c: &Client<'_>, id: i64) -> Value { c.ask("GET", &format!("/scenes/{id}"), None).await.json()["my"]["sparks"].clone() }
/// How many the first three performers have.
async fn people(c: &Client<'_>) -> Vec<i64> { let mut l = vec![]; for i in 1..4 { l.push(c.ask("GET", &format!("/performers/{i}"), None).await.json()["my"]["sparks"].as_i64().unwrap()); } l }
async fn undo(c: &Client<'_>, run: &Value) { assert_eq!(c.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status, StatusCode::OK); }

#[tokio::test]
async fn sparks_are_ones_own_and_each_press_counts_once() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let first = give(&one, json!({"request": "a", "scene": 1, "seconds": 12.5})).await;
    assert_eq!(give(&one, json!({"request": "a", "scene": 1, "seconds": 12.5})).await, first, "sent again");
    let second = give(&one, json!({"request": "b", "scene": 1, "seconds": 80.0})).await;
    give(&two, json!({"request": "a", "scene": 2})).await;
    assert_eq!((of(&one, 1).await, of(&two, 1).await, of(&two, 2).await), (json!([[null, 12.5], [null, 80.0]]), json!([]), json!([[null, null]])));
    assert_eq!((scene(&one, 1).await, scene(&two, 1).await), (json!(2), json!(0)));
    // For everyone in it until someone is named, and then for them alone.
    assert_eq!((people(&one).await, people(&two).await), (vec![2, 2, 2], vec![1, 1, 0]));
    assert_eq!(one.ask("PUT", "/me/sparks/whose", Some(json!({"sparks": [second], "performer": 3}))).await.status, StatusCode::NO_CONTENT);
    assert_eq!((people(&one).await, of(&one, 1).await), (vec![1, 1, 2], json!([[null, 12.5], [3, 80.0]])));
    give(&one, json!({"request": "c", "performer": 2})).await;
    assert_eq!((people(&one).await, scene(&one, 1).await), (vec![1, 2, 2], json!(2)));
    // By their number, as a list and as a filter, also by the name the field had before.
    let sorted = one.ask("POST", "/performers/query", Some(json!({"sort": "sparks", "sparks": {"from": 2}}))).await.json();
    assert_eq!(sorted["items"].as_array().unwrap().iter().map(|p| json!([p["id"], p["my"]["sparks"]])).collect::<Value>(), json!([[2, 2], [3, 2]]));
    for f in ["my.sparks", "my.o"] { assert_eq!(one.ask("POST", "/scenes/query", Some(json!({"filter": {"field": f, "op": "gte", "value": 1}}))).await.json()["total"], 1); }
    // Undone is exactly that press, and only by who gave it. Nothing else of theirs changed.
    assert_eq!(two.ask("DELETE", &format!("/me/sparks/{first}"), None).await.status, StatusCode::NOT_FOUND);
    assert_eq!(two.ask("PUT", "/me/sparks/whose", Some(json!({"sparks": [first], "performer": 1}))).await.status, StatusCode::NOT_FOUND);
    assert_eq!(one.ask("DELETE", &format!("/me/sparks/{first}"), None).await.status, StatusCode::NO_CONTENT);
    assert_eq!((of(&one, 1).await, scene(&one, 1).await, people(&one).await), (json!([[3, 80.0]]), json!(1), vec![0, 1, 1]));
    let my = one.ask("GET", "/scenes/1", None).await.json()["my"].clone();
    assert_eq!(my["plays"], 0);
    assert!(one.ask("GET", "/me/history", None).await.json().as_array().unwrap().is_empty());
}
#[tokio::test]
async fn a_spark_has_to_make_sense_and_be_about_something_one_sees() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    for (b, field) in [(json!({"request": "", "scene": 1}), "request"), (json!({"request": "x".repeat(65), "scene": 1}), "request"), (json!({"request": "a", "scene": 1, "seconds": -1}), "seconds"), (json!({"request": "a"}), "scene"),
        (json!({"request": "a", "performer": 1, "seconds": 3}), "seconds"), (json!({"request": "a", "scene": 2, "performer": 3}), "performer")] {
        let r = one.ask("POST", "/me/sparks", Some(b.clone())).await;
        assert_eq!((r.status, &r.json()["error"]["field"]), (StatusCode::BAD_REQUEST, &json!(field)), "{b}");
    }
    let id = give(&one, json!({"request": "a", "scene": 2})).await;
    assert_eq!(one.ask("PUT", "/me/sparks/whose", Some(json!({"sparks": [id], "performer": 3}))).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(one.ask("PUT", "/me/sparks/whose", Some(json!({"sparks": [], "performer": 1}))).await.status, StatusCode::BAD_REQUEST);
    // A scene in a library someone doesn't see.
    let hidden: i64 = a.db.write(|c| { let s = c.query_row("SELECT s.id FROM scenes s JOIN files f ON f.id=s.file_id WHERE f.folder_id=2 LIMIT 1", [], |r| r.get(0))?; c.execute("INSERT INTO scene_performers VALUES(?1,1)", [s])?; c.execute("INSERT INTO sparks(profile_id,scene_id,at,request) VALUES(12,?1,0,'old')", [s])?; Ok(s) }).unwrap();
    a.index.load(&a.db).unwrap();
    assert_eq!(two.ask("POST", "/me/sparks", Some(json!({"request": "a", "scene": hidden}))).await.status, StatusCode::NOT_FOUND);
    assert_eq!(two.ask("GET", &format!("/me/sparks?scene={hidden}"), None).await.status, StatusCode::NOT_FOUND);
    assert_eq!(people(&two).await, [0, 0, 0], "it isn't counted either");
}
#[tokio::test]
async fn sparks_follow_what_is_merged_and_come_back() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let me = Client::signed_in(&a, "One").await;
    give(&me, json!({"request": "a", "scene": 2, "seconds": 5})).await;
    give(&me, json!({"request": "b", "scene": 1, "performer": 3})).await;
    give(&me, json!({"request": "c", "performer": 3})).await;
    // What Stash counted before counts too, without a place in the video.
    a.db.write(|c| Ok(c.execute("INSERT INTO history(profile_id,scene_id,what,at) VALUES(11,2,'o',1)", [])?)).unwrap();
    a.index.load(&a.db).unwrap();
    assert_eq!((scene(&me, 2).await, people(&me).await), (json!(2), vec![2, 2, 2]));
    let run = me.ask("POST", "/performers/merge", Some(json!({"into": 1, "performers": [3]}))).await.json()["run"].clone();
    assert_eq!((of(&me, 1).await, me.ask("GET", "/performers/1", None).await.json()["my"]["sparks"].clone()), (json!([[1, null]]), json!(4)));
    undo(&me, &run).await;
    assert_eq!((of(&me, 1).await, people(&me).await), (json!([[3, null]]), vec![2, 2, 2]));
    a.db.write(|c| Ok(c.execute_batch("INSERT OR IGNORE INTO scene_files SELECT file_id,id FROM scenes")?)).unwrap();
    let r = me.ask("POST", "/scenes/merge", Some(json!({"into": 1, "scenes": [2]}))).await.json();
    assert_eq!((of(&me, 1).await, scene(&me, 1).await), (json!([[null, 5.0], [3, null]]), json!(3)), "{r}");
    undo(&me, &r["run"]).await;
    assert_eq!((of(&me, 1).await, of(&me, 2).await, scene(&me, 2).await), (json!([[3, null]]), json!([[null, 5.0]]), json!(2)));
    // Someone who goes takes their own along. One of a scene stays, for everyone in it.
    a.db.write(|c| Ok(c.execute("DELETE FROM performers WHERE id=3", [])?)).unwrap();
    assert_eq!(of(&me, 1).await, json!([[null, null]]));
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM sparks", [], |r| r.get::<_, i64>(0))?)).unwrap(), 2);
}
#[test]
fn what_was_saved_by_the_old_name_still_works() {
    let sql = include_str!("../migrations/043.sql");
    let c = rusqlite::Connection::open_in_memory().unwrap();
    c.execute_batch("CREATE TABLE people(id INTEGER PRIMARY KEY); CREATE TABLE scenes(id INTEGER PRIMARY KEY); CREATE TABLE performers(id INTEGER PRIMARY KEY);
        CREATE TABLE saved_filters(query TEXT); CREATE TABLE moods(filter TEXT, editor TEXT);
        INSERT INTO saved_filters VALUES('{\"filter\":{\"field\":\"my.o\",\"op\":\"gte\",\"value\":1},\"sort\":\"my.o\"}'),('{\"q\":\"my.o\\\"\"}'); INSERT INTO moods VALUES('{\"field\":\"my.o\"}',NULL)").unwrap();
    c.execute_batch(sql).unwrap();
    let all: String = c.query_row("SELECT (SELECT group_concat(query) FROM saved_filters)||(SELECT filter FROM moods)", [], |r| r.get(0)).unwrap();
    assert_eq!(all, "{\"filter\":{\"field\":\"my.sparks\",\"op\":\"gte\",\"value\":1},\"sort\":\"my.sparks\"},{\"q\":\"my.o\\\"\"}{\"field\":\"my.sparks\"}");
}

#[tokio::test]
async fn sparks_close_together_are_one_place_with_a_picture_and_a_clip() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    // Given in any order: 10, 11 and 13 are near enough to each other, 2 and 60 are elsewhere.
    let mut ids = vec![];
    for (i, s) in [13.0, 60.0, 10.0, 2.0, 11.0].iter().enumerate() { ids.push(give(&one, json!({"request": i.to_string(), "scene": 1, "seconds": s})).await); }
    give(&one, json!({"request": "x", "scene": 2, "seconds": 20})).await;
    give(&one, json!({"request": "y", "scene": 2})).await;
    give(&two, json!({"request": "a", "scene": 1, "seconds": 8})).await;
    assert_eq!(one.ask("PUT", "/me/sparks/whose", Some(json!({"sparks": [ids[4]], "performer": 3}))).await.status, StatusCode::NO_CONTENT);
    let places = async |c: &Client<'_>, q: &str| { let r = c.ask("GET", &format!("/me/sparks/places?{q}"), None).await.json(); (r["total"].clone(), r["items"].as_array().unwrap().iter().map(|p| json!([p["id"], p["scene"]["id"], p["seconds"], p["from"], p["sparks"], p["performers"]])).collect::<Value>()) };
    assert_eq!(places(&one, "scene=1").await, (json!(3), json!([[ids[3], 1, 2.0, 0.0, 1, []], [ids[2], 1, 10.0, 7.0, 3, [3]], [ids[1], 1, 60.0, 57.0, 1, []]])));
    // For one performer the place stays the same, and what was for someone else isn't counted.
    let of = async |p: i64| places(&one, &format!("performer={p}")).await.1.as_array().unwrap().iter().map(|p| json!([p[1], p[2], p[4]])).collect::<HashSet<_>>();
    assert_eq!(of(1).await, HashSet::from([json!([1, 2.0, 1]), json!([1, 10.0, 2]), json!([1, 60.0, 1]), json!([2, 20.0, 1])]));
    assert_eq!(of(3).await, HashSet::from([json!([1, 2.0, 1]), json!([1, 10.0, 3]), json!([1, 60.0, 1])]));
    let some = one.ask("GET", "/me/sparks/places?performer=1&limit=1&offset=1", None).await.json();
    assert_eq!((some["total"].as_i64(), some["items"].as_array().unwrap().len()), (Some(4), 1));
    for q in ["", "scene=1&performer=1", "scene=1&limit=501"] { assert_eq!(one.ask("GET", &format!("/me/sparks/places?{q}"), None).await.status, StatusCode::BAD_REQUEST, "{q}"); }
    assert_eq!(one.ask("GET", "/me/sparks/places?scene=999", None).await.status, StatusCode::NOT_FOUND);
    // What is made is for everyone's places, and each sees their own only.
    assert_eq!(a.db.read(|c| crate::sparks::starts(c, 1)).unwrap(), [0.0, 5.0, 7.0, 57.0]);
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM jobs WHERE kind='pictures' AND item IN (1,2)", [], |r| r.get::<_, i64>(0))?)).unwrap(), 2);
    a.db.write(|c| Ok(c.execute("INSERT OR REPLACE INTO fingerprints SELECT file_id,'oshash','00000000000000aa' FROM scenes WHERE id=1", [])?)).unwrap();
    let url = format!("/me/sparks/{}", ids[2]);
    assert_eq!(one.ask("GET", &format!("{url}/picture"), None).await.status, StatusCode::NOT_FOUND);
    for end in ["jpg", "mp4"] { let f = crate::moments::own_file(&a, "00000000000000aa", 7.0, end); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, end).unwrap(); }
    for (what, body) in [("picture", "jpg"), ("clip", "mp4")] {
        let r = one.ask("GET", &format!("{url}/{what}"), None).await;
        assert_eq!((r.status, &r.body[..]), (StatusCode::OK, body.as_bytes()));
        assert_eq!(two.ask("GET", &format!("{url}/{what}"), None).await.status, StatusCode::NOT_FOUND);
    }
}
