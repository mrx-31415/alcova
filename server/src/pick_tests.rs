//! Picks between two (docs/v1/plugin-picks.md): whose they are, and what becomes of them when what they are about changes.
use crate::App;
use crate::tests::{Client, library};
use axum::http::StatusCode;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// Every tag and performer up to 10 is on scene 1, 11 is only in the library the second person doesn't see.
fn setup(t: &Path) -> Arc<App> {
    let a = library(t, 12);
    a.db.write(|c| Ok(c.execute_batch("UPDATE people SET can_edit=1 WHERE id=2;
        INSERT OR IGNORE INTO scene_tags SELECT 1,id FROM tags WHERE id<11; INSERT OR IGNORE INTO scene_performers SELECT 1,id FROM performers WHERE id<11;
        UPDATE scenes SET studio_id=1 WHERE id=1; UPDATE scenes SET studio_id=2 WHERE id=2; INSERT OR IGNORE INTO scene_performers VALUES(2,1),(2,2)")?)).unwrap();
    a.index.load(&a.db).unwrap();
    a
}
async fn pick(c: &Client<'_>, request: &str, kind: &str, left: i64, right: i64, scene: Option<i64>) -> i64 {
    let r = c.ask("POST", "/me/picks", Some(json!({"request": request, "kind": kind, "left": left, "right": right, "says": "left", "scene": scene}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.json());
    r.json()["id"].as_i64().unwrap()
}
/// Left, right and scene of each, newest first.
async fn all(c: &Client<'_>, kind: &str) -> Value {
    let r = c.ask("GET", &format!("/me/picks?kind={kind}"), None).await.json();
    assert_eq!(r["total"].as_u64().unwrap() as usize, r["picks"].as_array().unwrap().len());
    r["picks"].as_array().unwrap().iter().map(|p| json!([p["left"], p["right"], p["scene"]])).collect()
}
async fn undo(c: &Client<'_>, run: &Value) { assert_eq!(c.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status, StatusCode::OK); }

#[tokio::test]
async fn picks_are_ones_own_and_count_once() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let first = pick(&one, "a", "performer", 1, 2, Some(1)).await;
    assert_eq!(pick(&one, "a", "performer", 1, 2, Some(1)).await, first, "sent again after a lost answer");
    let again = pick(&one, "b", "performer", 1, 2, None).await;
    assert!(again > first, "the same two can be picked again");
    pick(&two, "a", "performer", 3, 4, None).await;
    pick(&one, "c", "studio", 1, 2, None).await;
    assert_eq!((all(&one, "performer").await, all(&two, "performer").await, all(&one, "tag").await), (json!([[1, 2, null], [1, 2, 1]]), json!([[3, 4, null]]), json!([])));
    let page = one.ask("GET", "/me/picks?offset=1&limit=1", None).await.json();
    assert_eq!((&page["total"], &page["picks"][0]["id"], &page["picks"][0]["says"]), (&json!(3), &json!(again), &json!("left")));
    // It is no rating.
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM ratings WHERE kind='performer'", [], |r| r.get::<_, i64>(0))?)).unwrap(), 0);
    for (field, b) in [("right", json!({"request": "x", "kind": "tag", "left": 1, "right": 1, "says": "tie"})), ("request", json!({"request": "", "kind": "tag", "left": 1, "right": 2, "says": "tie"})),
        ("scene", json!({"request": "x", "kind": "studio", "left": 1, "right": 2, "says": "tie", "scene": 1})), ("scene", json!({"request": "x", "kind": "performer", "left": 1, "right": 11, "says": "tie", "scene": 1}))] {
        let r = one.ask("POST", "/me/picks", Some(b.clone())).await;
        assert_eq!((r.status, &r.json()["error"]["field"]), (StatusCode::BAD_REQUEST, &json!(field)), "{b}");
    }
    assert_eq!(one.ask("GET", "/me/picks?limit=501", None).await.json()["error"]["field"], "limit");
    // Nobody takes back what is someone else's.
    assert_eq!((two.ask("DELETE", &format!("/me/picks/{first}"), None).await.status, one.ask("DELETE", &format!("/me/picks/{first}"), None).await.status), (StatusCode::NOT_FOUND, StatusCode::NO_CONTENT));
    assert_eq!(one.ask("DELETE", "/me/picks?kind=performer", None).await.status, StatusCode::NO_CONTENT);
    assert_eq!((all(&one, "performer").await, all(&one, "studio").await, all(&two, "performer").await), (json!([]), json!([[1, 2, null]]), json!([[3, 4, null]])));
    // They go with the person.
    a.db.write(|c| Ok(c.execute("DELETE FROM people WHERE id=2", [])?)).unwrap();
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM picks", [], |r| r.get::<_, i64>(0))?)).unwrap(), 1);
}

#[tokio::test]
async fn picks_about_what_someone_cannot_see_wait_until_they_can() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let two = Client::signed_in(&a, "Two").await;
    for b in [json!({"request": "x", "kind": "tag", "left": 1, "right": 11, "says": "tie"}), json!({"request": "x", "kind": "tag", "left": 1, "right": 2, "says": "tie", "scene": 5}), json!({"request": "x", "kind": "studio", "left": 11, "right": 1, "says": "tie"})] {
        assert_eq!(two.ask("POST", "/me/picks", Some(b)).await.status, StatusCode::NOT_FOUND);
    }
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO picks(person_id,kind,left_id,right_id,says,scene_id,at,request) VALUES(2,'tag',1,11,'left',5,1,'a'),(2,'tag',1,2,'left',5,1,'b'),(2,'performer',11,2,'left',NULL,1,'c'),(2,'studio',1,11,'left',NULL,1,'d')")?)).unwrap();
    assert_eq!((all(&two, "tag").await, all(&two, "performer").await, all(&two, "studio").await), (json!([[1, 2, null]]), json!([]), json!([])));
    a.db.write(|c| Ok(c.execute_batch("INSERT OR IGNORE INTO scene_tags VALUES(1,11)")?)).unwrap();
    a.index.load(&a.db).unwrap();
    assert_eq!(all(&two, "tag").await, json!([[1, 2, null], [1, 11, null]]));
}

#[tokio::test]
async fn picks_follow_tags_that_are_merged_or_deleted_and_come_back() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let me = Client::signed_in(&a, "One").await;
    pick(&me, "a", "tag", 7, 8, Some(1)).await;
    pick(&me, "b", "tag", 9, 7, None).await;
    let taken = pick(&me, "c", "tag", 7, 9, None).await;
    pick(&me, "d", "tag", 7, 4, None).await;
    pick(&me, "e", "performer", 7, 8, None).await;
    let before = all(&me, "tag").await;
    // Merged: they are about the one that stays, and one between those two says nothing any more.
    let run = me.ask("POST", "/tags/merge", Some(json!({"into": 4, "tags": [7]}))).await.json()["run"].clone();
    assert_eq!(all(&me, "tag").await, json!([[4, 9, null], [9, 4, null], [4, 8, 1]]));
    let later = pick(&me, "f", "tag", 4, 10, None).await;
    undo(&me, &run).await;
    assert_eq!(all(&me, "tag").await, json!([[4, 10, null], [7, 4, null], [7, 9, null], [9, 7, null], [7, 8, 1]]), "one made since stays with the one it was about");
    me.ask("DELETE", &format!("/me/picks/{later}"), None).await;
    // Merged twice, and undone the other way round.
    let first = me.ask("POST", "/tags/merge", Some(json!({"into": 4, "tags": [7]}))).await.json()["run"].clone();
    let second = me.ask("POST", "/tags/merge", Some(json!({"into": 10, "tags": [4]}))).await.json()["run"].clone();
    undo(&me, &second).await;
    undo(&me, &first).await;
    assert_eq!(all(&me, "tag").await, before);
    // One taken back meanwhile stays taken back.
    let run = me.ask("POST", "/tags/merge", Some(json!({"into": 4, "tags": [7]}))).await.json()["run"].clone();
    assert_eq!(me.ask("DELETE", &format!("/me/picks/{taken}"), None).await.status, StatusCode::NO_CONTENT);
    undo(&me, &run).await;
    assert_eq!(all(&me, "tag").await, json!([[7, 4, null], [9, 7, null], [7, 8, 1]]));
    let run = me.ask("DELETE", "/tags/7", None).await.json()["run"].clone();
    assert_eq!((all(&me, "tag").await, all(&me, "performer").await), (json!([]), json!([[7, 8, null]])));
    undo(&me, &run).await;
    assert_eq!(all(&me, "tag").await, json!([[7, 4, null], [9, 7, null], [7, 8, 1]]));
    // Both tags of a pick gone: undone the other way round, all of it is back.
    let before = all(&me, "tag").await;
    let (x, y) = (me.ask("DELETE", "/tags/7", None).await.json()["run"].clone(), me.ask("DELETE", "/tags/9", None).await.json()["run"].clone());
    undo(&me, &y).await;
    undo(&me, &x).await;
    assert_eq!(all(&me, "tag").await, before);
}

#[tokio::test]
async fn picks_stay_when_their_scene_goes_and_follow_it_into_another() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let me = Client::signed_in(&a, "One").await;
    pick(&me, "a", "performer", 1, 2, Some(2)).await;
    a.db.write(|c| Ok(c.execute_batch("INSERT OR IGNORE INTO scene_files SELECT file_id,id FROM scenes")?)).unwrap();
    let r = me.ask("POST", "/scenes/merge", Some(json!({"into": 1, "scenes": [2]}))).await;
    assert_eq!((r.status, all(&me, "performer").await), (StatusCode::OK, json!([[1, 2, 1]])), "{}", r.json());
    undo(&me, &r.json()["run"]).await;
    assert_eq!(all(&me, "performer").await, json!([[1, 2, 2]]));
    a.db.write(|c| Ok(c.execute("DELETE FROM scenes WHERE id=2", [])?)).unwrap();
    assert_eq!(all(&me, "performer").await, json!([[1, 2, null]]));
    for (table, kind) in [("performers", "performer"), ("studios", "studio")] {
        if kind == "studio" { pick(&me, "s", "studio", 1, 3, None).await; }
        a.db.write(|c| Ok(c.execute(&format!("DELETE FROM {table} WHERE id=1"), [])?)).unwrap();
        assert_eq!(all(&me, kind).await, json!([]));
    }
}
