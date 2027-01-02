//! Moods: which scenes one leaves, that nothing else shows in any list, and what isn't touched by it.
use crate::index::Viewer;
use crate::moods::{Reach, reach, within};
use crate::tests::{CALLS, Client, PIC, call, filter, library, sql, uneven};
use axum::http::{Method, StatusCode};
use rand::{RngExt, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

/// What a mood means, written again in SQL: a tag that is left out counts wherever it is, one that is asked for only where it is sure.
fn meant(f: &Value, out: bool, person: i64, args: &mut Vec<rusqlite::types::Value>) -> String {
    if let Some(l) = f["all"].as_array() { return format!("(1{})", l.iter().map(|x| format!(" AND {}", meant(x, out, person, args))).collect::<String>()) }
    if let Some(l) = f["any"].as_array() { return format!("(0{})", l.iter().map(|x| format!(" OR {}", meant(x, out, person, args))).collect::<String>()) }
    if !f["not"].is_null() { return format!("NOT coalesce({},0)", meant(&f["not"], !out, person, args)) }
    if f["field"] != "tags" || f["op"] != "any" { return sql(f, person, false, args) }
    args.push(f["value"].to_string().into());
    let set = format!("SELECT value FROM json_each(?{})", args.len());
    let set = if f["children"] == true { format!("SELECT i FROM (WITH RECURSIVE t(i) AS ({set} UNION SELECT child_id FROM tag_parents JOIN t ON parent_id=i) SELECT i FROM t)") } else { set };
    let mut at = vec!["SELECT tag_id FROM scene_tags WHERE scene_id=s.id", "SELECT tag_id FROM markers WHERE scene_id=s.id", "SELECT x.tag_id FROM marker_tags x JOIN markers m ON m.id=x.marker_id WHERE m.scene_id=s.id"];
    if out {
        at.extend(["SELECT t.tag_id FROM performer_tags t JOIN scene_performers p USING(performer_id) WHERE p.scene_id=s.id",
            "SELECT l.tag_id FROM plugin_found f JOIN plugin_labels l ON l.plugin=f.plugin AND (l.label=f.label OR l.label IN (SELECT value FROM json_each(f.more))) WHERE f.scene_id=s.id AND f.state='open'",
            "SELECT l.tag_id FROM plugin_scene_tags f JOIN plugin_labels l USING(plugin,label) WHERE f.scene_id=s.id AND f.state='open'"]);
    }
    format!("EXISTS(SELECT 1 FROM ({}) WHERE tag_id IN ({set}))", at.join(" UNION "))
}

#[test]
fn a_mood_agrees_with_sql_for_two_people() {
    let t = tempfile::tempdir().unwrap();
    let a = uneven(t.path());
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO plugin_labels VALUES('finder','kite',3),('finder','ball',7),('finder','none',NULL);
        INSERT INTO plugin_found(scene_id,plugin,label,seconds,state,at,more) SELECT id,'finder',iif(id%2,'kite','none'),1,CASE id%3 WHEN 0 THEN 'open' WHEN 1 THEN 'refused' ELSE 'added' END,0,iif(id%4=0,'[\"ball\"]','[]') FROM scenes WHERE id%7<3;
        INSERT INTO plugin_scene_tags(scene_id,plugin,label,state,at) SELECT id,'finder','ball',iif(id%2,'open','refused'),0 FROM scenes WHERE id%11=0;")?)).unwrap();
    a.index.load(&a.db).unwrap();
    let r = &mut StdRng::seed_from_u64(7);
    let (mut some, mut tags) = (0, 0);
    for round in 0..1200 {
        let person = 11 + round % 2;
        let who = Viewer { profile: person, libraries: (person == 12).then(|| vec![1]), edits: false, within: None };
        // Half of them are about tags for sure, as most of what is special is about those.
        let tag = |r: &mut StdRng| json!({"field": "tags", "op": "any", "value": [r.random_range(1..12)], "children": r.random_bool(0.5)});
        let f = match round % 4 { 0 => json!({"all": [filter(r, 1, false), {"not": tag(r)}]}), 1 => json!({"any": [tag(r), {"not": {"all": [tag(r), {"not": tag(r)}]}}]}), _ => filter(r, 0, false) };
        let w = within(&a, &who, &f, true).unwrap();
        a.db.read(|c| {
            let mut args = vec![];
            let text = format!("SELECT s.id FROM scenes s JOIN files f ON f.id=s.file_id JOIN folders d ON d.id=f.folder_id WHERE (d.root_id=1 OR {person}=11) AND {} ORDER BY s.id", meant(&f, false, person, &mut args));
            let want: Vec<i64> = c.prepare(&text)?.query_map(rusqlite::params_from_iter(args), |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let limited = Viewer { within: Some(w.clone()), ..who.clone() };
            assert_eq!(a.index.query(c, &limited, None, "", "id", false)?, want, "round {round}, {f}\n{text}");
            assert_eq!(w.len(), want.len() as u64);
            // Each way of asking gives the same answer.
            let all: Vec<i64> = (1..=300).collect();
            assert_eq!(a.index.seen(&limited, all.clone()), want);
            assert_eq!(all.into_iter().filter(|s| a.index.can_see(&limited, *s)).collect::<Vec<_>>(), want);
            let moments: Vec<i64> = c.prepare_cached("SELECT id FROM markers WHERE scene_id IN (SELECT value FROM json_each(?1)) ORDER BY id")?.query_map([json!(want).to_string()], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let mut got = a.index.moments(c, &limited, None, "", "created_at", false)?; got.sort();
            assert_eq!(got, moments);
            // Only tags, performers and studios that still have a scene are known.
            for (kind, table, at) in [("tags", "scene_tags", "tag_id"), ("performers", "scene_performers", "performer_id")] {
                let there: std::collections::HashSet<i64> = c.prepare(&format!("SELECT DISTINCT {at} FROM {table} WHERE scene_id IN (SELECT value FROM json_each(?1))"))?.query_map([json!(want).to_string()], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                let known = a.index.known(c, &limited, kind, &(1..12).collect());
                if kind == "performers" { assert_eq!(known, there); } else { assert!(known.is_superset(&there)); }
            }
            let counts: Vec<(i64, i64)> = c.prepare_cached("SELECT performer_id,count(*) FROM scene_performers WHERE scene_id IN (SELECT value FROM json_each(?1)) GROUP BY 1 ORDER BY 1")?.query_map([json!(want).to_string()], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            let mut got: Vec<(i64, i64)> = a.index.performers(c, &limited, "").into_iter().map(|p| (p.0, p.3 as i64)).collect(); got.sort();
            assert_eq!(got, counts);
            some += (!want.is_empty() && want.len() < 240) as i32;
            tags += (f.to_string().contains("\"tags\"") && !want.is_empty()) as i32;
            Ok(())
        }).unwrap();
    }
    assert!(some > 300 && tags > 300, "the moods have to leave something for this to mean anything: {some}, {tags}");
}

const NOT_HIDDEN: &str = r#"{"all":[{"not":{"field":"studio","op":"any","value":[11]}},{"not":{"field":"tags","op":"any","value":[11]}}]}"#;

#[tokio::test]
async fn nothing_outside_a_limit_shows_when_asked_for() { walk(5).await }
#[tokio::test]
async fn nothing_outside_a_limit_shows_beside_the_rest() { walk(1).await }
/// As the test with a library that isn't theirs, for someone who may see every library but is limited to some scenes. Scene 5
/// is outside the limit and 1 is within it.
async fn walk(scene: i64) {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 60);
    a.db.write(|c| Ok(c.execute_batch("UPDATE people SET can_edit=1 WHERE id=2; INSERT INTO library_people VALUES(2,2); UPDATE libraries SET name='Other' WHERE id=2;
        INSERT INTO collections VALUES(1,'kites',NULL,NULL,0,0),(11,'hidden collection','hidden',NULL,0,0); INSERT INTO collection_scenes VALUES(1,1,0),(1,5,1),(11,5,0)")?)).unwrap();
    let two = Client::signed_in(&a, "Two").await;
    assert_eq!(two.ask("GET", "/scenes/5", None).await.status, 200, "without a limit it is there");
    // The device is in it, and not just in the only one there is: some of these calls make another.
    a.db.write(|c| { c.execute("UPDATE profiles SET filter=?1 WHERE person_id=2", [NOT_HIDDEN])?; Ok(c.execute("UPDATE sessions SET profile_id=(SELECT id FROM profiles WHERE person_id=2) WHERE person_id=2", [])?) }).unwrap();
    let mut tells = vec![];
    for c in CALLS.iter().filter(|c| !["/setup", "/sessions"].contains(&c.1)) {
        let m = c.0.to_uppercase();
        let (path, body) = call(c, scene);
        let r = two.ask(&m, &path, body).await;
        let text = String::from_utf8_lossy(&r.body);
        if text.contains("hidden") || text.contains(PIC[1]) { tells.push(format!("{m} {path} tells: {}", text.chars().take(300).collect::<String>())); }
        if scene == 5 && (c.2.contains(['S', 'P', 'X', 'M']) || c.3.contains('S')) && r.status != StatusCode::NOT_FOUND { tells.push(format!("{m} {path}: {}", r.status)); }
    }
    assert!(tells.is_empty(), "{}", tells.join("\n"));
}

#[tokio::test]
async fn a_mood_applies_to_lists_on_its_device() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 60);
    let (one, other, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let filter: Value = serde_json::from_str(NOT_HIDDEN).unwrap();
    let made = one.ask("POST", "/me/moods", Some(json!({"name": " Light ", "filter": filter}))).await;
    assert_eq!((made.status, made.json()["name"].as_str(), made.json()["scenes"].as_u64(), &made.json()["guesses"]), (StatusCode::CREATED, Some("Light"), Some(48), &json!(true)));
    let id = made.json()["id"].as_i64().unwrap();
    let total = async |c: &Client| c.ask("POST", "/scenes/query", Some(json!({}))).await.json()["total"].as_u64().unwrap();
    assert_eq!(total(&one).await, 60, "made, not chosen");
    assert_eq!(two.ask("PUT", "/me/mood", Some(json!({"id": id}))).await.status, 404, "someone else's");
    assert_eq!(one.ask("PUT", "/me/mood", Some(json!({"id": id}))).await.status, 204);
    assert_eq!((total(&one).await, total(&other).await, total(&two).await), (48, 60, 48), "two never sees the other library");
    assert_eq!((&one.ask("GET", "/me/moods", None).await.json()["current"], &other.ask("GET", "/me/moods", None).await.json()["current"]), (&json!(id), &Value::Null));
    // Nothing of it in what is listed or searched.
    for (m, path, body) in [("GET", "/search?q=hidden", None), ("GET", "/tags", None), ("GET", "/performers", None), ("GET", "/studios", None), ("GET", "/me/continue?limit=100", None), ("GET", "/me/history?limit=100", None),
        ("POST", "/scenes/facets", Some(json!({}))), ("POST", "/moments/query", Some(json!({"limit": 500})))] {
        let r = one.ask(m, path, body).await;
        assert!(r.status.is_success() && !String::from_utf8_lossy(&r.body).replace("\"q\":\"hidden\"", "").contains("hidden "), "{path}: {}", String::from_utf8_lossy(&r.body));
    }
    // One thing that is asked for is there, and says that it isn't in the mood.
    for (path, outside) in [("/scenes/5", true), ("/scenes/1", false), ("/tags/11", true), ("/performers/11", true), ("/studios/11", true)] {
        let r = one.ask("GET", path, None).await;
        assert_eq!((r.status.as_u16(), r.headers.contains_key(crate::moods::HEADER)), (200, outside), "{path}");
    }
    let none = one.ask("GET", "/scenes/999", None).await;
    assert_eq!((none.status.as_u16(), none.headers.contains_key(crate::moods::HEADER)), (404, false));
    // The page that makes moods asks for everything.
    let all = one.send("POST", "/api/v1/scenes/query", Some(b"{}".to_vec()), &[("alcova-mood", "none")]).await;
    assert_eq!(all.json()["total"], 60);
    assert_eq!(one.ask("POST", "/me/moods/count", Some(json!({"filter": filter}))).await.json()["scenes"], 48);
    // What changes something works for it too: it may be playing since before the mood was chosen.
    assert_eq!(one.ask("PUT", "/me/ratings/scene/5", Some(json!({"rating": 90}))).await.status, 204);
    assert!(one.ask("POST", "/me/plays", Some(json!({"scene": 5, "position": 30, "watched": 5}))).await.status.is_success());
    // Another filter counts from the next request on, and so does none.
    assert_eq!(one.ask("PATCH", &format!("/me/moods/{id}"), Some(json!({"filter": {"field": "my.rating", "op": "eq", "value": 90}, "name": "Best"}))).await.json()["name"], "Best");
    let best = total(&one).await;
    assert!(best >= 1);
    one.ask("PUT", "/me/ratings/scene/5", Some(json!({"rating": 89}))).await;
    assert_eq!(total(&one).await, best - 1, "it follows what the person does");
    assert_eq!(one.ask("DELETE", &format!("/me/moods/{id}"), None).await.status, 204);
    assert_eq!((total(&one).await, &one.ask("GET", "/me/moods", None).await.json()), (60, &json!({"current": null, "until": null, "moods": []})));
}

#[tokio::test]
async fn what_a_mood_refuses() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let works = json!({"field": "organized", "op": "eq", "value": true});
    let make = async |c: &Client, name: &str, filter: Value| c.ask("POST", "/me/moods", Some(json!({"name": name, "filter": filter}))).await;
    let first = make(&one, "Calm", works.clone()).await.json()["id"].as_i64().unwrap();
    let second = make(&one, "Loud", works.clone()).await.json()["id"].as_i64().unwrap();
    for (name, filter) in [("calm", works.clone()), (" ", works.clone()), ("x", json!({"field": "nope", "value": 1})), ("x", json!([])), ("x", json!({"field": "tags", "op": "any", "value": []}))] {
        assert_eq!(make(&one, name, filter.clone()).await.status, 400, "{name} {filter}");
    }
    assert_eq!(make(&two, "Calm", works.clone()).await.status, 201, "names are each person's own");
    assert_eq!(make(&two, "x", json!({"field": "lookup", "op": "any", "value": ["nothing"]})).await.status, 400, "only for those who may edit");
    assert_eq!(make(&two, "x", json!({"field": "tags.found", "op": "any", "value": [1]})).await.status, 400, "only for those who may edit");
    assert_eq!(one.ask("PATCH", &format!("/me/moods/{second}"), Some(json!({"name": "CALM"}))).await.status, 400);
    assert_eq!(one.ask("PATCH", &format!("/me/moods/{first}"), Some(json!({"name": "CALM", "guesses": false}))).await.json()["guesses"], false);
    for (m, body) in [("PATCH", Some(json!({}))), ("DELETE", None)] { assert_eq!(two.ask(m, &format!("/me/moods/{first}"), body).await.status, 404); }
    let key = one.ask("POST", "/me/keys", Some(json!({"name": "k", "scope": "admin"}))).await.json()["key"].as_str().unwrap().to_string();
    assert_eq!(Client { app: &a, cookie: None, key: Some(key) }.ask("PUT", "/me/mood", Some(json!({"id": first}))).await.status, 400, "a key has no device");
}

/// Without sign-in there is no session, so the browser keeps it.
#[tokio::test]
async fn a_mood_without_sign_in() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    a.sign_in.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut c = Client::new(&a);
    let id = c.ask("POST", "/me/moods", Some(json!({"name": "m", "filter": {"field": "id", "op": "any", "value": [1, 2, 5]}}))).await.json()["id"].as_i64().unwrap();
    c.cookie = c.ask("PUT", "/me/mood", Some(json!({"id": id}))).await.cookie;
    let total = async |c: &Client| c.ask("POST", "/scenes/query", Some(json!({}))).await.json()["total"].as_u64().unwrap();
    assert_eq!((total(&c).await, total(&Client::new(&a)).await), (3, 20));
    let r = c.ask("PUT", "/me/mood", Some(json!({"id": null}))).await;
    assert!(r.headers["set-cookie"].to_str().unwrap().contains("Max-Age=0"));
    c.cookie = Some("alcova_mood=999".into());
    assert_eq!(total(&c).await, 20, "one that was removed is none");
}

/// A find that is answered with no stops leaving the scene out, without anything else in the library changing.
#[tokio::test]
async fn finds_that_wait_leave_a_scene_out() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM scene_tags; DELETE FROM markers; DELETE FROM performer_tags; INSERT INTO plugin_labels VALUES('finder','kite',3);
        INSERT INTO plugin_found(scene_id,plugin,label,seconds,at) VALUES(1,'finder','kite',5,0)")?)).unwrap();
    a.index.load(&a.db).unwrap();
    let who = Viewer { profile: 11, libraries: None, edits: false, within: None };
    let (kite, never) = (json!({"field": "tags", "op": "any", "value": [3]}), json!({"not": {"field": "tags", "op": "any", "value": [3]}}));
    let n = |f: &Value, guesses: bool| within(&a, &who, f, guesses).unwrap().len();
    assert_eq!((n(&never, true), n(&never, false), n(&kite, true)), (19, 20, 0), "a guess hides a scene and never lets one in");
    a.db.write(|c| Ok(c.execute("UPDATE plugin_found SET state='refused'", [])?)).unwrap();
    assert_eq!(n(&never, true), 19, "kept until it is told");
    a.moods.found();
    assert_eq!(n(&never, true), 20);
}

#[test]
fn where_a_mood_reaches() {
    let (get, post) = (Method::GET, Method::POST);
    for (m, path, want) in [
        (&get, "scenes/5", Reach::One), (&get, "tags/5", Reach::One), (&get, "collections/5/scenes", Reach::One), (&get, "scenes/5/preview", Reach::Whole), (&get, "performers", Reach::Lists), (&get, "search", Reach::Lists),
        (&get, "me/continue", Reach::Lists), (&get, "me/pages/lister/insights", Reach::Lists), (&get, "a-new-list", Reach::Lists), (&get, "me", Reach::Whole), (&get, "me/moods", Reach::Whole), (&get, "me/mood-board", Reach::Lists),
        (&get, "duplicates/extra", Reach::Whole), (&get, "stash/gone", Reach::Whole), (&get, "plugins", Reach::Whole), (&get, "pictures/12345", Reach::Whole), (&get, "events", Reach::Whole),
        (&post, "scenes/query", Reach::Lists), (&post, "moments/filter-lists", Reach::Lists), (&post, "screens/a/b/query", Reach::Lists), (&post, "plugins/a/api/find", Reach::Lists), (&post, "plugins/a/install", Reach::Whole),
        (&post, "tags/merge", Reach::Whole), (&post, "names", Reach::Whole), (&post, "me/plays", Reach::Whole), (&Method::DELETE, "tags/5", Reach::Whole), (&Method::PATCH, "scenes/5", Reach::Whole),
    ] { assert_eq!(reach(m, path), want, "{m} {path}"); }
}

/// Where a mood's scenes are in the index is kept. That must not outlast a library that was read again with other scenes in it.
#[test]
fn a_kept_mood_follows_scenes_that_move() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    let who = Viewer { profile: 11, libraries: None, edits: false, within: None };
    let limited = Viewer { within: Some(within(&a, &who, &json!({"field": "id", "op": "any", "value": [4, 9]}), true).unwrap()), ..who };
    let all = || a.db.read(|c| a.index.query(c, &limited, None, "", "id", false)).unwrap();
    assert_eq!(all(), [4, 9]);
    a.db.write(|c| Ok(c.execute("DELETE FROM scenes WHERE id IN (2,4)", [])?)).unwrap();
    a.index.changed(&a.db, &[2, 4]).unwrap();
    assert_eq!(all(), [9]);
}

/// A mood is for now: a device leaves it by itself when its time is over, with a session and with a cookie.
#[tokio::test]
async fn a_mood_ends_by_itself() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    let one = Client::signed_in(&a, "One").await;
    let editor = json!({"only": ["as the page had it"]});
    let made = one.ask("POST", "/me/moods", Some(json!({"name": "m", "filter": {"field": "id", "op": "any", "value": [1, 2]}, "editor": editor}))).await.json();
    assert_eq!(made["editor"], editor);
    let (id, later) = (made["id"].as_i64().unwrap(), crate::db::now() + 3600);
    assert_eq!(one.ask("PUT", "/me/mood", Some(json!({"id": id, "until": 5}))).await.status, 400);
    assert_eq!(one.ask("PUT", "/me/mood", Some(json!({"id": id, "until": later}))).await.status, 204);
    let now = one.ask("GET", "/me/moods", None).await.json();
    assert_eq!((&now["current"], &now["until"]), (&json!(id), &json!(later)));
    let total = async |c: &Client| c.ask("POST", "/scenes/query", Some(json!({}))).await.json()["total"].as_u64().unwrap();
    assert_eq!(total(&one).await, 2);
    a.db.write(|c| Ok(c.execute("UPDATE sessions SET mood_until=1", [])?)).unwrap();
    assert_eq!((total(&one).await, &one.ask("GET", "/me/moods", None).await.json()["current"]), (20, &Value::Null));
    // A filter from somewhere else has no choices of this page, so the old ones go with the old filter.
    let path = format!("/me/moods/{id}");
    assert_eq!(one.ask("PATCH", &path, Some(json!({"name": "n"}))).await.json()["editor"], editor);
    assert_eq!(one.ask("PATCH", &path, Some(json!({"filter": {"field": "id", "op": "any", "value": [3]}}))).await.json()["editor"], Value::Null);
    a.sign_in.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut c = Client::new(&a);
    let r = c.ask("PUT", "/me/mood", Some(json!({"id": id, "until": later}))).await;
    assert!(!r.headers["set-cookie"].to_str().unwrap().contains("Max-Age=0"));
    c.cookie = r.cookie;
    assert_eq!((total(&c).await, &c.ask("GET", "/me/moods", None).await.json()["until"]), (1, &json!(later)));
    for (cookie, want) in [(format!("{id}.5"), 20), (format!("{id}.x"), 20), ("x".into(), 20), (id.to_string(), 1)] { c.cookie = Some(format!("alcova_mood={cookie}")); assert_eq!(total(&c).await, want, "{cookie}"); }
}

#[tokio::test]
async fn a_mood_has_an_icon_of_its_own() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    let one = Client::signed_in(&a, "One").await;
    let new = |name: &str, icon: Value| json!({"name": name, "filter": {"field": "id", "op": "any", "value": [1]}, "icon": icon});
    let made = one.ask("POST", "/me/moods", Some(new("m", json!("sun")))).await.json();
    assert_eq!(made["icon"], "sun");
    let path = format!("/me/moods/{}", made["id"]);
    for (change, want) in [(json!({"name": "n"}), json!("sun")), (json!({"icon": "leaf"}), json!("leaf")), (json!({"icon": null}), Value::Null)] {
        assert_eq!(one.ask("PATCH", &path, Some(change.clone())).await.json()["icon"], want, "{change}");
    }
    for bad in ["", "Sun", "a b", "<svg>", "averyveryverylongname"] {
        assert_eq!(one.ask("POST", "/me/moods", Some(new("x", json!(bad)))).await.status, 400, "{bad}");
        assert_eq!(one.ask("PATCH", &path, Some(json!({"icon": bad}))).await.status, 400, "{bad}");
    }
    assert_eq!(one.ask("GET", "/me/moods", None).await.json()["moods"][0]["icon"], Value::Null);
}

/// A second profile starts empty, keeps its own, and has the sign-in, keys and libraries of its person.
#[tokio::test]
async fn what_is_personal_goes_by_profile_and_the_rest_by_person() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 12);
    let set = |sql: &str| a.db.write(|c| Ok(c.execute_batch(sql)?)).unwrap();
    set("DELETE FROM ratings; DELETE FROM history; DELETE FROM progress; DELETE FROM sessions WHERE person_id=1; INSERT INTO profiles(id,person_id,name,created_at) VALUES(21,1,'Other',0)");
    let own = &Client::signed_in(&a, "One").await;
    set("UPDATE sessions SET profile_id=11 WHERE person_id=1");
    let other = &Client::signed_in(&a, "One").await;
    set("UPDATE sessions SET profile_id=21 WHERE person_id=1 AND profile_id IS NULL");
    assert_eq!(own.ask("PATCH", "/me", Some(json!({"settings": {"mark": 1}}))).await.status, 204);
    assert_eq!((own.ask("GET", "/me", None).await.json()["settings"].clone(), other.ask("GET", "/me", None).await.json()["settings"].clone()), (json!({"mark": 1}), json!({})));
    assert_eq!(other.ask("GET", "/sessions", None).await.json().as_array().unwrap().len(), 2, "both are devices of the same person");
    // What they do.
    let make = async |c: &Client, scene: i64| c.ask("POST", "/me/moods", Some(json!({"name": "Calm", "filter": {"field": "id", "op": "any", "value": [scene]}}))).await.status;
    for (path, b) in [("/me/ratings/scene/1", json!({"rating": 80})), ("/me/favorites/performer/1", json!({}))] { assert!(own.ask("PUT", path, Some(b)).await.status.is_success(), "{path}"); }
    assert_eq!(make(own, 1).await, 201);
    assert_eq!(make(other, 2).await, 201, "names are each profile's own");
    let rated = json!({"filter": {"field": "my.rating", "op": "eq", "value": 80}});
    let total = async |c: &Client| c.ask("POST", "/scenes/query", Some(rated.clone())).await.json()["total"].clone();
    assert_eq!((total(own).await, total(other).await), (json!(1), json!(0)));
    assert_eq!(other.ask("GET", "/me/moods", None).await.json()["moods"].as_array().unwrap().len(), 1);
    assert!(own.ask("POST", "/me/sparks", Some(json!({"request": "a", "scene": 1, "performer": null, "seconds": 3.0}))).await.status.is_success());
    assert!(own.ask("POST", "/me/sparks", Some(json!({"request": "b", "performer": 1}))).await.status.is_success());
    for (c, n) in [(own, 1), (other, 0)] { assert_eq!((c.ask("GET", "/me/sparks?scene=1", None).await.json().as_array().unwrap().len(), c.ask("GET", "/performers/1", None).await.json()["my"]["sparks"].clone()), (n, json!(n))); }
    // What is the person's.
    assert!(own.ask("POST", "/me/keys", Some(json!({"name": "Backup", "scope": "read"}))).await.status.is_success());
    for c in [own, other] {
        let me = c.ask("GET", "/me", None).await.json();
        assert_eq!((&me["id"], &me["name"]), (&json!(1), &json!("One")));
        assert_eq!(c.ask("GET", "/me/keys", None).await.json()[0]["name"], "Backup");
        assert_eq!(c.ask("GET", "/scenes/5", None).await.status, 200, "the library that only they have");
    }
    // A change says who made it, whichever profile they were in.
    assert!(other.ask("PATCH", "/scenes/1", Some(json!({"title": "Changed"}))).await.status.is_success());
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT source FROM sources WHERE kind='scene' AND item=1 AND field='title'", [], |r| r.get::<_, String>(0))?)).unwrap(), "person 1");
}

#[tokio::test]
async fn a_profile_has_only_what_is_within_its_limit() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 60);
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM ratings; DELETE FROM favorites; DELETE FROM history; INSERT INTO ratings VALUES(11,'scene',1,90),(11,'scene',5,80),(11,'tag',11,70); INSERT INTO favorites VALUES(11,'performer',11),(11,'performer',1);
        INSERT INTO picks(profile_id,kind,left_id,right_id,says,scene_id,at,request) VALUES(11,'performer',1,2,'left',5,1,'a'),(11,'performer',1,11,'left',NULL,1,'b')")?)).unwrap();
    let (own, tv, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let filter: Value = serde_json::from_str(NOT_HIDDEN).unwrap();
    own.ask("PATCH", "/me", Some(json!({"settings": {"theme": "dusk"}}))).await;
    let made = own.ask("POST", "/me/profiles", Some(json!({"name": " Living room ", "icon": "sofa", "filter": filter, "edits": false, "copy": true}))).await;
    let v = made.json();
    assert_eq!((made.status, &v["name"], &v["limit"]["scenes"], &v["edits"]), (StatusCode::CREATED, &json!("Living room"), &json!(48), &json!(false)));
    let id = v["id"].as_i64().unwrap();
    assert_eq!(two.ask("PUT", "/me/profile", Some(json!({"id": id}))).await.status, 404, "someone else's");
    assert_eq!(tv.ask("PUT", "/me/profile", Some(json!({"id": id}))).await.status, 204);
    let total = async |c: &Client| c.ask("POST", "/scenes/query", Some(json!({}))).await.json()["total"].as_u64().unwrap();
    assert_eq!((total(&own).await, total(&tv).await), (60, 48));
    // What is outside isn't there, also when it is asked for by its number or without a mood.
    for path in ["/scenes/5", "/tags/11", "/performers/11", "/studios/11"] { let r = tv.ask("GET", path, None).await; assert_eq!((r.status.as_u16(), r.headers.contains_key(crate::moods::HEADER)), (404, false), "{path}"); }
    assert_eq!(tv.send("POST", "/api/v1/scenes/query", Some(b"{}".to_vec()), &[("alcova-mood", "none")]).await.json()["total"], 48);
    // A mood in it only narrows, and says nothing of what the limit leaves out.
    let all = tv.ask("POST", "/me/moods", Some(json!({"name": "All", "filter": {"field": "id", "op": "any", "value": [1, 5]}}))).await.json();
    assert_eq!(all["scenes"], 1);
    assert_eq!(tv.ask("PUT", "/me/mood", Some(json!({"id": all["id"]}))).await.status, 204);
    assert_eq!(total(&tv).await, 1);
    let outside = |r: &crate::tests::Answer| (r.status.as_u16(), r.headers.contains_key(crate::moods::HEADER));
    assert_eq!((outside(&tv.ask("GET", "/scenes/2", None).await), outside(&tv.ask("GET", "/scenes/5", None).await)), ((200, true), (404, false)));
    // Nothing there tells that it has a limit, and looking after the library is elsewhere.
    let me = tv.ask("GET", "/me", None).await.json();
    assert_eq!((&me["profile"], &me["administrator"], &me["can_edit"], &me["settings"]), (&json!(id), &json!(false), &json!(false), &json!({"theme": "dusk"})));
    let list = tv.ask("GET", "/me/profiles", None).await.json();
    assert_eq!((&list["current"], &list["limits"], &list["profiles"][1]), (&json!(id), &json!(false), &json!({"id": id, "name": "Living room", "icon": "sofa", "limit": null, "edits": false})));
    for (m, path, b) in [("PATCH", "/scenes/1", json!({"title": "x"})), ("GET", "/libraries/1/folders", Value::Null)] {
        let r = tv.ask(m, path, (!b.is_null()).then_some(b)).await; assert!([403, 404, 405].contains(&r.status.as_u16()), "{m} {path}: {}", r.status);
    }
    // What one shows is chosen where everything is there to choose from, and that one stays.
    for (m, path, b, field) in [("POST", "/me/profiles".to_string(), json!({"name": "x", "filter": filter}), "filter"), ("PATCH", format!("/me/profiles/{id}"), json!({"filter": null}), "filter"), ("PATCH", "/me/profiles/11".into(), json!({"guesses": false}), "filter"), ("DELETE", "/me/profiles/11".into(), Value::Null, "id"), ("DELETE", format!("/me/profiles/{id}"), Value::Null, "id")] {
        let r = tv.ask(m, &path, (!b.is_null()).then_some(b)).await; assert_eq!((r.status.as_u16(), &r.json()["error"]["field"]), (400, &json!(field)), "{m} {path}");
    }
    // The rest is done from any of them: the account is the person's.
    let other = tv.ask("POST", "/me/profiles", Some(json!({"name": "Other"}))).await.json();
    assert_eq!((&other["limit"], &other["edits"]), (&Value::Null, &json!(true)));
    assert_eq!(own.ask("GET", "/me/profiles", None).await.json()["profiles"][2]["name"], "Other");
    assert_eq!(tv.ask("PATCH", "/me/profiles/11", Some(json!({"icon": "leaf"}))).await.json()["icon"], "leaf");
    assert_eq!(tv.ask("DELETE", &format!("/me/profiles/{}", other["id"]), None).await.status, 204);
    assert_eq!(tv.ask("POST", "/me/keys", Some(json!({"name": "k", "scope": "read"}))).await.status, 201);
    assert_eq!(tv.ask("GET", "/me/keys", None).await.json().as_array().unwrap().len(), 1);
    assert_eq!(tv.ask("GET", "/sessions", None).await.json().as_array().unwrap().len(), 2);
    // The copy has what is within, and goes its own way.
    let rows = |sql: &str| a.db.read(|c| Ok(c.query_row(sql, [id], |r| r.get::<_, Option<String>>(0))?)).unwrap().unwrap_or_default();
    assert_eq!(rows("SELECT group_concat(kind||item||':'||rating) FROM ratings WHERE profile_id=?1"), "scene1:90");
    assert_eq!(rows("SELECT group_concat(kind||item) FROM favorites WHERE profile_id=?1"), "performer1");
    assert_eq!(rows("SELECT group_concat(left_id||'-'||right_id||coalesce(scene_id,'')) FROM picks WHERE profile_id=?1"), "1-2");
    assert_eq!(tv.ask("PUT", "/me/ratings/scene/1", Some(json!({"rating": 10}))).await.status, 204);
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT rating FROM ratings WHERE profile_id=11 AND item=1", [], |r| r.get::<_, i64>(0))?)).unwrap(), 90);
    // With editing, the scenes within can be changed, but looking after the library stays out.
    assert_eq!(own.ask("PATCH", &format!("/me/profiles/{id}"), Some(json!({"edits": true}))).await.json()["edits"], true);
    assert!(tv.ask("PATCH", "/scenes/1", Some(json!({"title": "x"}))).await.status.is_success());
    assert_eq!((tv.ask("PATCH", "/scenes/5", Some(json!({"title": "x"}))).await.status.as_u16(), tv.ask("GET", "/me", None).await.json()["administrator"].clone()), (404, json!(false)));
    // A plugin is asked with the limit as well.
    let p = crate::auth::of_profile(&a, id, crate::auth::Scope::Read).unwrap().unwrap();
    assert_eq!(p.viewer.within.unwrap().len(), 48);
    // One that stopped working shows nothing, never everything, and can still be left.
    a.db.write(|c| Ok(c.execute("UPDATE profiles SET filter='{\"field\":\"gone\",\"op\":\"eq\",\"value\":1}' WHERE id=?1", [id])?)).unwrap();
    assert_eq!(total(&tv).await, 0);
    assert_eq!(own.ask("GET", "/me/profiles", None).await.json()["profiles"][1]["limit"]["scenes"], Value::Null);
    assert_eq!(tv.ask("PUT", "/me/profile", Some(json!({"id": 11}))).await.status, 204);
    assert_eq!((total(&tv).await, &tv.ask("GET", "/me/moods", None).await.json()["current"]), (60, &Value::Null));
}

#[tokio::test]
async fn what_profiles_refuse_and_how_they_go() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 12);
    let (own, tv) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "One").await);
    let make = async |b: Value| own.ask("POST", "/me/profiles", Some(b)).await;
    let id = make(json!({"name": "Guests"})).await.json()["id"].as_i64().unwrap();
    for (b, field) in [(json!({"name": "guests"}), "name"), (json!({"name": " "}), "name"), (json!({"name": "x", "icon": "A b"}), "icon"), (json!({"name": "x", "filter": {"field": "nope"}}), "filter")] { assert_eq!(make(b.clone()).await.json()["error"]["field"], field, "{b}"); }
    // The first one goes by the person's name until it has its own.
    let first = async || own.ask("GET", "/me/profiles", None).await.json()["profiles"][0]["name"].clone();
    for (path, name, then) in [("/me", "Robin", "Robin"), ("/me/profiles/11", "Me", "Me"), ("/me", "One", "Me")] { assert!(own.ask("PATCH", path, Some(json!({"name": name}))).await.status.is_success()); assert_eq!(first().await, then); }
    // There is always one left that has everything.
    assert_eq!(own.ask("DELETE", "/me/profiles/11", None).await.json()["error"]["field"], "id");
    assert_eq!(own.ask("PATCH", "/me/profiles/11", Some(json!({"filter": {"field": "id", "op": "any", "value": [1]}}))).await.status, 400);
    // Changing things is turned off and on again in the same one.
    for on in [false, true] { assert_eq!(own.ask("PATCH", "/me/profiles/11", Some(json!({"edits": on}))).await.json()["edits"], on); let me = own.ask("GET", "/me", None).await.json(); assert_eq!((&me["administrator"], &me["profile"]), (&json!(on), &json!(11)), "still in the same one"); }
    assert_eq!(own.ask("PATCH", "/me/profiles/12", Some(json!({"name": "Mine"}))).await.status, 404, "someone else's");
    // A new one may change things unless it is told not to, and is asked for limits as it has none.
    tv.ask("PUT", "/me/profile", Some(json!({"id": id}))).await;
    assert_eq!((tv.ask("GET", "/me/profiles", None).await.json()["limits"].clone(), tv.ask("GET", "/me", None).await.json()["can_edit"].clone(), tv.ask("GET", "/scenes/5", None).await.status.as_u16()), (json!(true), json!(true), 200));
    let v = own.ask("PATCH", &format!("/me/profiles/{id}"), Some(json!({"name": "Den", "filter": {"field": "id", "op": "any", "value": [1]}, "editor": {"a": 1}}))).await.json();
    assert_eq!((&v["name"], &v["limit"]["scenes"], &v["limit"]["editor"]), (&json!("Den"), &json!(1), &json!({"a": 1})));
    assert_eq!(tv.ask("GET", "/scenes/5", None).await.status, 404, "with the next request");
    assert_eq!(own.ask("PATCH", &format!("/me/profiles/{id}"), Some(json!({"filter": null}))).await.json()["limit"], Value::Null);
    // Keys belong to the person, and to no device.
    let key = own.ask("POST", "/me/keys", Some(json!({"name": "k", "scope": "edit"}))).await.json()["key"].as_str().unwrap().to_string();
    let bearer = format!("Bearer {key}"); let h = [("authorization", bearer.as_str())];
    assert_eq!(own.send("PUT", "/api/v1/me/profile", Some(json!({"id": id}).to_string().into_bytes()), &h).await.status, 400);
    // Removed, with what was its own.
    tv.ask("PUT", "/me/ratings/scene/1", Some(json!({"rating": 33}))).await;
    assert_eq!(own.ask("DELETE", &format!("/me/profiles/{id}"), None).await.status, 204);
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM ratings WHERE rating=33", [], |r| r.get::<_, i64>(0))?)).unwrap(), 0);
    assert_eq!(tv.ask("GET", "/me", None).await.json()["profile"], 11);
}

#[tokio::test]
async fn a_profile_without_sign_in() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 12);
    let one = Client::signed_in(&a, "One").await;
    let id = one.ask("POST", "/me/profiles", Some(json!({"name": "Den", "filter": {"field": "id", "op": "any", "value": [1, 2]}}))).await.json()["id"].clone();
    a.sign_in.store(false, std::sync::atomic::Ordering::Relaxed);
    let none = Client::new(&a);
    let r = none.ask("PUT", "/me/profile", Some(json!({"id": id}))).await;
    let cookies: Vec<&str> = r.headers.get_all("set-cookie").iter().map(|v| v.to_str().unwrap()).collect();
    assert_eq!((r.status.as_u16(), cookies.len()), (204, 2));
    assert!(cookies[0].starts_with(&format!("alcova_profile={id}; HttpOnly")) && cookies[1].contains("Max-Age=0"), "{cookies:?}");
    let total = async |cookie: &str| none.send("POST", "/api/v1/scenes/query", Some(b"{}".to_vec()), &[("cookie", cookie)]).await.json()["total"].as_u64().unwrap();
    // Someone else's, or one that is gone, is as none.
    assert_eq!((total(&format!("alcova_profile={id}")).await, total("").await, total("alcova_profile=12").await, total("alcova_profile=x").await), (2, 12, 12, 12));
}
