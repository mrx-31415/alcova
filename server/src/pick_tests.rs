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
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO picks(profile_id,kind,left_id,right_id,says,scene_id,at,request) VALUES(12,'tag',1,11,'left',5,1,'a'),(12,'tag',1,2,'left',5,1,'b'),(12,'performer',11,2,'left',NULL,1,'c'),(12,'studio',1,11,'left',NULL,1,'d')")?)).unwrap();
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

/// Left and right of each pair in the order they come, the lower id first.
async fn next(c: &Client<'_>, kind: &str) -> Value {
    let r = c.ask("GET", &format!("/me/pairs?kind={kind}&limit=20"), None).await.json();
    r["pairs"].as_array().unwrap_or_else(|| panic!("{r}")).iter().map(|p| { let (l, r) = (p["left"]["id"].as_i64().unwrap(), p["right"]["id"].as_i64().unwrap()); json!([l.min(r), l.max(r)]) }).collect()
}
#[tokio::test]
async fn pairs_come_from_plugins_in_turn_until_they_are_answered() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO plugins(id,state,version,base,changed_at) VALUES('ask','on','1','a',0),('learn','on','1','a',0),('gone','off','1','a',0); UPDATE files SET missing_since=NULL; UPDATE scenes SET cover=(SELECT hash FROM pictures LIMIT 1);
        INSERT INTO pairs VALUES(11,'ask','performer',1,2,2,0.9,5),(11,'ask','performer',3,4,NULL,0.2,5),(11,'ask','performer',5,6,NULL,0.5,5),(11,'learn','performer',7,8,NULL,0.01,5),(11,'learn','performer',2,1,NULL,0.005,5),(11,'gone','performer',9,10,NULL,1,5),
            (12,'ask','performer',1,11,NULL,0.9,5),(12,'ask','performer',1,2,5,0.8,5),(12,'ask','performer',3,4,NULL,0.7,5)")?)).unwrap();
    a.index.load(&a.db).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    // The best of each plugin first, the same two once, and none of a plugin that is off.
    assert_eq!(next(&one, "performer").await, json!([[1, 2], [7, 8], [5, 6], [3, 4]]));
    // Nothing about someone or a scene in a library that isn't theirs.
    assert_eq!((next(&two, "performer").await, next(&two, "studio").await), (json!([[3, 4]]), json!([])));
    let r = one.ask("GET", "/me/pairs?kind=performer&limit=1", None).await.json();
    let p = &r["pairs"][0];
    assert_eq!((&r["total"], &r["picked"], &p["scene"]["id"], p["left"]["name"].is_string()), (&json!(4), &json!(0), &json!(2), true), "{r}");
    for s in ["left", "right"] {
        let scenes = p[s]["scenes"].as_array().unwrap();
        assert!((1..=4).contains(&scenes.len()) && scenes.iter().all(|c| c["performers"].as_array().unwrap().iter().any(|x| x["id"] == p[s]["id"])), "{p}");
    }
    // Answered on either side it is done, for both plugins. A pick from before the pair was made isn't an answer to it.
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO picks(profile_id,kind,left_id,right_id,says,at,request) VALUES(11,'performer',7,8,'tie',4,'old')")?)).unwrap();
    pick(&one, "a", "performer", 2, 1, Some(2)).await;
    assert_eq!(next(&one, "performer").await, json!([[5, 6], [7, 8], [3, 4]]));
    // Not now is for this person and no pick, and can be taken back.
    let skip = |left: i64, right: i64, back: bool| json!({"kind": "performer", "left": left, "right": right, "back": back});
    assert_eq!(one.ask("POST", "/me/pairs/skip", Some(skip(8, 7, false))).await.status, StatusCode::NO_CONTENT);
    assert_eq!((next(&one, "performer").await, all(&one, "performer").await.as_array().unwrap().len()), (json!([[5, 6], [3, 4]]), 2));
    assert_eq!(one.ask("POST", "/me/pairs/skip", Some(skip(7, 8, true))).await.status, StatusCode::NO_CONTENT);
    assert_eq!(next(&one, "performer").await, json!([[5, 6], [7, 8], [3, 4]]));
    one.ask("POST", "/me/pairs/skip", Some(skip(7, 8, false))).await;
    a.db.write(|c| Ok(c.execute("UPDATE pairs_later SET until=5", [])?)).unwrap();
    assert_eq!(next(&one, "performer").await[1], json!([7, 8]), "it comes back after a while");
    assert_eq!((two.ask("POST", "/me/pairs/skip", Some(skip(1, 11, false))).await.status, one.ask("POST", "/me/pairs/skip", Some(skip(1, 1, false))).await.status, one.ask("GET", "/me/pairs?kind=tag&limit=21", None).await.status), (StatusCode::NOT_FOUND, StatusCode::BAD_REQUEST, StatusCode::BAD_REQUEST));
    // The other kinds have their scenes too: of a tag first those without the other.
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO pairs SELECT 11,'ask','studio',min(studio_id),max(studio_id),NULL,1,5 FROM scenes HAVING min(studio_id)<max(studio_id);
        DELETE FROM scene_tags; INSERT INTO scene_tags(scene_id,tag_id) SELECT id,1 FROM scenes WHERE id<=6; INSERT INTO scene_tags(scene_id,tag_id) SELECT id,2 FROM scenes WHERE id BETWEEN 6 AND 10; INSERT INTO pairs VALUES(11,'ask','tag',1,2,NULL,1,5)")?)).unwrap();
    for kind in ["studio", "tag"] {
        let r = one.ask("GET", &format!("/me/pairs?kind={kind}"), None).await.json();
        for s in ["left", "right"] {
            let n = r["pairs"][0][s]["scenes"].as_array().unwrap_or_else(|| panic!("{r}"));
            assert!(!n.is_empty() && (kind == "studio" || n.len() == 4 && n.iter().all(|c| c["id"] != 6)), "{r}");
        }
    }
    // What goes takes its pairs along.
    a.db.write(|c| Ok(c.execute("DELETE FROM performers WHERE id IN (3,8)", [])?)).unwrap();
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT (SELECT count(*) FROM pairs WHERE profile_id=11 AND kind='performer')*10+(SELECT count(*) FROM pairs_later)", [], |r| r.get::<_, i64>(0))?)).unwrap(), 40);
}

#[tokio::test]
async fn the_ladder_gives_ratings_when_asked_and_takes_them_back() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM ratings WHERE kind='performer'; INSERT INTO ratings VALUES(11,'performer',2,33)")?)).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    for (i, (l, r)) in [(3, 2), (2, 1), (3, 1), (3, 4)].iter().enumerate() { pick(&one, &format!("p{i}"), "performer", *l, *r, None).await; }
    let ladder = async || one.ask("GET", "/me/ladder?kind=performer", None).await.json();
    let l = ladder().await;
    let ids: Vec<i64> = l["rungs"].as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect();
    assert_eq!((ids[0], ids[1], &l["rungs"][0]["last"], &l["rungs"][0]["won"], &l["rungs"][1]["rating"], &l["rated"]), (3, 2, &json!("www"), &json!(3), &json!(33), &json!(0)), "{l}");
    assert!(l["of"].as_u64().unwrap() > 4);
    assert_eq!(two.ask("GET", "/me/ladder?kind=performer", None).await.json()["rungs"], json!([]), "it is only mine");
    // Picking changed no rating, and nor does looking.
    let plan = async |more: &str| one.ask("GET", &format!("/me/ladder/ratings?kind=performer{more}"), None).await.json();
    let p = plan("").await;
    assert_eq!((p["changes"].as_array().unwrap().len(), &p["changes"][0]["rating"], &p["changes"][0]["place"], &p["changes"][2]["rating"], &p["kept"], &p["to_stash"]), (3, &json!(100), &json!(1), &json!(20), &json!(1), &json!(false)), "{p}");
    assert_eq!((&plan("&least=3").await["few"], plan("&all=true").await["changes"].as_array().unwrap().len()), (&json!(3), 4));
    let ratings = || a.db.read(|c| Ok(c.prepare("SELECT item,rating FROM ratings WHERE profile_id=11 AND kind='performer' ORDER BY item")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<(i64, i64)>>>()?)).unwrap();
    assert_eq!(ratings(), [(2, 33)]);
    let set = async |p: &Value| { let changes: Vec<Value> = p["changes"].as_array().unwrap().iter().map(|c| json!({"id": c["id"], "now": c["now"], "rating": c["rating"]})).collect(); one.ask("POST", "/me/ladder/ratings", Some(json!({"kind": "performer", "changes": changes}))).await.status };
    assert_eq!(set(&p).await, StatusCode::NO_CONTENT);
    assert_eq!((ratings().len(), ratings()[1], ratings()[2], &ladder().await["rated"]), (4, (2, 33), (3, 100), &json!(3)));
    // Shown before something changed: none is set.
    assert_eq!(set(&p).await, StatusCode::CONFLICT);
    // After more picks the ladder's own are updated, and the one from before is still what they go back to.
    for i in 0..4 { pick(&one, &format!("q{i}"), "performer", 1, 3, None).await; }
    let q = plan("&all=true").await;
    assert_eq!((&q["changes"][0]["id"], set(&q).await), (&json!(1), StatusCode::NO_CONTENT));
    assert_eq!(one.ask("PUT", "/me/ratings/performer/4", Some(json!({"rating": 77}))).await.status, StatusCode::NO_CONTENT);
    let back = one.ask("DELETE", "/me/ladder/ratings?kind=performer", None).await.json();
    assert_eq!((ratings(), &back["kept"]), (vec![(2, 33), (4, 77)], &json!(1)), "one changed by hand since stays");
    assert_eq!(one.ask("POST", "/me/ladder/ratings", Some(json!({"kind": "performer", "changes": [{"id": 9, "now": null, "rating": 50}]}))).await.status, StatusCode::NOT_FOUND, "nobody without a pick");
}

#[tokio::test]
async fn a_page_can_choose_from_everyone_who_fits() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO ratings VALUES(11,'performer',2,80),(12,'performer',3,80); INSERT INTO favorites(profile_id,kind,item) VALUES(11,'performer',1),(11,'performer',2),(11,'studio',2)")?)).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let from = async |c: &Client<'_>, b: Value| { let r = c.ask("POST", "/me/pairs/from", Some(b)).await; assert_eq!(r.status, StatusCode::OK, "{}", r.json()); r.json() };
    let ids = |r: &Value| -> Vec<i64> { let mut l: Vec<i64> = r["all"].as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect(); l.sort(); l };
    let all = from(&one, json!({"kind": "performer"})).await;
    assert!(ids(&all).contains(&11) && all["all"].as_array().unwrap().windows(2).all(|w| w[0]["scenes"].as_u64() >= w[1]["scenes"].as_u64()));
    assert!(!ids(&from(&two, json!({"kind": "performer"})).await).contains(&11), "in a library they don't see");
    for (ask, want) in [(json!({"favorite": true}), vec![1, 2]), (json!({"favorite": true, "rated": false}), vec![1]), (json!({"rated": true}), vec![2]), (json!({"favorite": true, "performers": {"rating": {"from": 50}}}), vec![2]), (json!({"scenes": 1000}), vec![])] {
        let mut b = ask.clone(); b["kind"] = json!("performer");
        assert_eq!(ids(&from(&one, b).await), want, "{ask}");
    }
    assert!(!ids(&from(&one, json!({"kind": "performer", "favorite": false})).await).contains(&1));
    assert_eq!(ids(&from(&one, json!({"kind": "studio", "favorite": true})).await), [2]);
    assert!(!ids(&from(&one, json!({"kind": "tag"})).await).is_empty());
    assert_eq!(one.ask("POST", "/me/pairs/from", Some(json!({"kind": "tag", "performers": {}}))).await.json()["error"]["field"], "performers");
    // What was picked last counts, whichever side it was on.
    pick(&one, "a", "performer", 4, 3, None).await;
    pick(&one, "b", "performer", 3, 4, None).await;
    one.ask("POST", "/me/pairs/skip", Some(json!({"kind": "performer", "left": 6, "right": 5}))).await;
    let r = from(&one, json!({"kind": "performer"})).await;
    assert_eq!((&r["met"], &r["later"]), (&json!([[3, 4, 3]]), &json!([[5, 6]])));
    let show = async |c: &Client<'_>, pairs: Value| c.ask("POST", "/me/pairs/show", Some(json!({"kind": "performer", "pairs": pairs}))).await;
    let r = show(&one, json!([[4, 1], [2, 11], [1, 99999]])).await.json();
    assert_eq!(r.as_array().unwrap().iter().map(|p| (p["left"]["id"].as_i64().unwrap(), p["right"]["id"].as_i64().unwrap())).collect::<Vec<_>>(), [(4, 1), (2, 11)]);
    assert!(!r[0]["left"]["scenes"].as_array().unwrap().is_empty());
    assert_eq!(show(&two, json!([[2, 11]])).await.json(), json!([]));
    assert_eq!(show(&one, json!([[2, 2]])).await.json()["error"]["field"], "pairs");
}

#[tokio::test]
async fn a_record_says_how_each_meeting_went() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    // 1 wins twice from 2, once from either side, loses from 3, and is as good as 4.
    for (i, (l, r, says)) in [(1, 2, "left"), (2, 1, "right"), (3, 1, "left"), (1, 4, "tie"), (2, 3, "left"), (1, 11, "left")].into_iter().enumerate() {
        assert_eq!(one.ask("POST", "/me/picks", Some(json!({"request": format!("r{i}"), "kind": "performer", "left": l, "right": r, "says": says}))).await.status, StatusCode::OK);
    }
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO favorites(profile_id,kind,item) VALUES(11,'performer',2); INSERT INTO picks(profile_id,kind,left_id,right_id,says,scene_id,at,request) VALUES(12,'performer',1,11,'left',NULL,1,'c')")?)).unwrap();
    let of = |v: Value| v.as_array().unwrap().iter().map(|m| json!([m["id"], m["won"], m["lost"], m["same"]])).collect::<Value>();
    assert_eq!(of(one.ask("GET", "/me/ladder/record?kind=performer&id=1", None).await.json()), json!([[2, 2, 0, 0], [3, 0, 1, 0], [4, 0, 0, 1], [11, 1, 0, 0]]));
    // Who isn't seen is left out, and nobody can be asked about who can't be seen.
    assert_eq!(of(two.ask("GET", "/me/ladder/record?kind=performer&id=1", None).await.json()), json!([]));
    assert_eq!(two.ask("GET", "/me/ladder/record?kind=performer&id=11", None).await.status, StatusCode::NOT_FOUND);
    let l = one.ask("GET", "/me/ladder?kind=performer", None).await.json();
    assert_eq!(l["rungs"].as_array().unwrap().iter().filter(|r| r["favorite"] == true).map(|r| r["id"].as_i64().unwrap()).collect::<Vec<_>>(), [2]);
}
#[tokio::test]
async fn who_wins_a_final_gets_a_trophy() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let c = Client::signed_in(&a, "One").await;
    let mut n = 0;
    let mut say = async |l: i64, r: i64, says: &str, cup: Value| { n += 1; c.ask("POST", "/me/picks", Some(json!({"request": format!("r{n}"), "kind": "tag", "left": l, "right": r, "says": says, "cup": cup}))).await };
    for cup in [json!(1), json!(0), json!(-8), json!(1025)] { assert_eq!(say(1, 2, "left", cup).await.status, StatusCode::BAD_REQUEST); }
    say(1, 2, "left", Value::Null).await;
    let won = say(1, 3, "right", json!(8)).await.json()["id"].as_i64().unwrap();
    say(3, 4, "tie", json!(16)).await; say(5, 1, "left", json!(8)).await;
    let cups = async || { let l = c.ask("GET", "/me/ladder?kind=tag", None).await.json(); let mut v: Vec<(i64, i64)> = l["rungs"].as_array().unwrap().iter().map(|r| (r["id"].as_i64().unwrap(), r["cups"].as_i64().unwrap())).filter(|r| r.1 > 0).collect(); v.sort(); v };
    assert_eq!(cups().await, [(3, 2), (4, 1), (5, 1)]);
    // It is where the pick is: with who a tag was merged into, and back again after an undo.
    let run = a.db.write(|c| crate::picks::goes(c, "tag", 5, Some(6))).unwrap();
    assert_eq!(cups().await, [(3, 2), (4, 1), (6, 1)]);
    a.db.write(|c| crate::picks::back(c, "tag", 5, Some(6), &run)).unwrap();
    assert_eq!(cups().await, [(3, 2), (4, 1), (5, 1)]);
    let gone = a.db.write(|c| { let g = crate::picks::goes(c, "tag", 4, None)?; c.execute("DELETE FROM picks WHERE kind='tag' AND 4 IN (left_id,right_id)", [])?; Ok(g) }).unwrap();
    assert_eq!(cups().await, [(3, 1), (5, 1)]);
    a.db.write(|c| crate::picks::back(c, "tag", 4, None, &gone)).unwrap();
    assert_eq!(cups().await, [(3, 2), (4, 1), (5, 1)]);
    // Taking the final back takes the trophy back, and what was kept before there were any reads as none.
    assert_eq!(c.ask("DELETE", &format!("/me/picks/{won}"), None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(cups().await, [(3, 1), (4, 1), (5, 1)]);
    let old: crate::picks::Was = serde_json::from_value(json!({"id": 1, "person": 1, "left": 1, "right": 2, "says": "left", "scene": null, "at": 1, "request": "x"})).unwrap();
    a.db.write(|c| crate::picks::back(c, "tag", 1, None, &[old])).unwrap();
}
#[tokio::test]
async fn ratings_follow_the_ladder_until_that_is_turned_off() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM ratings WHERE kind='tag'; INSERT INTO ratings VALUES(11,'tag',1,33),(12,'tag',1,44)")?)).unwrap();
    let c = Client::signed_in(&a, "One").await;
    let ratings = || a.db.read(|c| Ok(c.prepare("SELECT item,rating FROM ratings WHERE profile_id=11 AND kind='tag' ORDER BY item")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<std::collections::BTreeMap<i64, i64>>>()?)).unwrap();
    // Lower numbers win. In a circle each meets three others, so all ten have a place with the last pick.
    let mut last = 0;
    let all: Vec<(i64, i64)> = (1..=10).flat_map(|i| [1, 2].map(|d| (i, (i + d - 1) % 10 + 1))).collect();
    for (n, (l, r)) in all.iter().enumerate() {
        assert_eq!(ratings(), [(1, 33)].into(), "too few have a place before pick {n}");
        last = pick(&c, &format!("f{n}"), "tag", *l.min(r), *l.max(r), None).await;
        if ratings().len() > 1 { break; }
    }
    let r = ratings();
    assert_eq!((r.len(), r.values().max(), r.values().min(), r[&1]), (10, Some(&100), Some(&20), 100), "{r:?}");
    let ladder = async || c.ask("GET", "/me/ladder?kind=tag", None).await.json();
    let l = ladder().await; assert_eq!((&l["rated"], &l["follows"]), (&json!(10), &json!(true)));
    // Taking that pick back takes a place away, and that rating with it.
    assert_eq!(c.ask("DELETE", &format!("/me/picks/{last}"), None).await.status, StatusCode::NO_CONTENT);
    assert!(ratings().len() < 10, "{:?}", ratings());
    for n in 0..3 { pick(&c, &format!("g{n}"), "tag", 9, 10, None).await; }
    assert_eq!(ratings().len(), 10);
    // By hand stays, whatever is picked. So does one that was taken away.
    assert_eq!(c.ask("PUT", "/me/ratings/tag/2", Some(json!({"rating": 7}))).await.status, StatusCode::NO_CONTENT);
    assert_eq!(c.ask("DELETE", "/me/ratings/tag/3", None).await.status, StatusCode::NO_CONTENT);
    for n in 0..6 { pick(&c, &format!("h{n}"), "tag", 10, 1, None).await; }
    let r = ratings();
    assert_eq!((r[&2], r.get(&3), r[&10] > r[&1], ladder().await["rated"].clone()), (7, None, true, json!(8)), "{r:?}");
    // Nobody else's change, and the one from before comes back, by hand or not. Then it is off.
    let back = c.ask("DELETE", "/me/ladder/ratings?kind=tag", None).await.json();
    assert_eq!((ratings(), back), ([(1, 33), (2, 7)].into(), json!({"back": 8, "kept": 2})));
    pick(&c, "i", "tag", 1, 2, None).await;
    assert_eq!((ratings().len(), ladder().await["follows"].clone()), (2, json!(false)));
    assert_eq!(c.ask("PUT", "/me/ladder/follow", Some(json!({"kind": "tag", "on": true}))).await.status, StatusCode::NO_CONTENT);
    let r = ratings();
    assert_eq!((r.len(), r[&2], r.get(&3), ladder().await["follows"].clone()), (9, 7, None, json!(true)), "{r:?}");
    // Off for one kind says nothing about another, and starting over leaves ratings.
    assert_eq!(c.ask("PUT", "/me/ladder/follow", Some(json!({"kind": "tag", "on": false}))).await.status, StatusCode::NO_CONTENT);
    assert_eq!((ratings(), c.ask("GET", "/me/ladder?kind=studio", None).await.json()["follows"].clone()), (r.clone(), json!(true)));
    c.ask("DELETE", "/me/picks?kind=tag", None).await;
    assert_eq!(ratings(), r);
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT rating FROM ratings WHERE profile_id=12 AND kind='tag' AND item=1", [], |r| r.get::<_, i64>(0))?)).unwrap(), 44);
}
