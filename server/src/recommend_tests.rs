//! Lists a plugin makes for people who asked for them, played by the fake plugin program of `plugin_tests`.
use crate::plugin_tests::{failures, install, run};
use crate::tests::{Client, library};
use crate::{App, plugins, recommend};
use axum::http::StatusCode;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

const MANIFEST: &str = "manifest = 1\nid = \"lister\"\nname = \"Fake lister\"\nversion = \"1\"\nprotocol = 1\ncommand = \"fake\"\nstore = \"1 GB\"\nadds = [\"recommendations\"]\nreads = [\"person.library\"]\n[settings]\nmode = \"good\"\nlists = \"\"\n";
/// Scenes 5 and 10 are in a library the second person doesn't see. 11 and 12 aren't: the first eleven tags and people named hidden are only on those.
fn setup(t: &Path) -> Arc<App> {
    let a = library(t, 12);
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM jobs; DELETE FROM history; DELETE FROM ratings; DELETE FROM favorites; DELETE FROM markers; DELETE FROM scene_performers; DELETE FROM scene_tags; UPDATE scenes SET studio_id=1 WHERE id%5>0;
        INSERT INTO scene_performers VALUES(1,1),(2,2),(5,11),(10,1); INSERT INTO scene_tags VALUES(1,4),(5,11); INSERT INTO markers(id,scene_id,seconds,tag_id,created_at) VALUES(1,2,3,6,0),(2,5,3,11,0);
        INSERT INTO ratings VALUES(1,'scene',1,80),(2,'performer',2,30),(2,'performer',11,90); INSERT INTO favorites VALUES(1,'performer',1),(2,'tag',4),(2,'tag',11);
        INSERT INTO history(person_id,scene_id,what,at) VALUES(1,1,'play',5),(1,5,'o',6),(2,2,'play',7),(2,5,'play',8)")?)).unwrap();
    a.names_changed().unwrap();
    install(&a, "lister", MANIFEST);
    a
}
async fn says(c: &Client<'_>, mode: &str, lists: Value) {
    let r = c.ask("PUT", "/plugins/lister", Some(json!({"on": true, "settings": {"mode": mode, "lists": lists.to_string()}}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
}
async fn want(c: &Client<'_>, on: bool) -> Value { let r = c.ask("PUT", "/me/for-you", Some(json!({"on": on}))).await; assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body)); r.json() }
async fn get(c: &Client<'_>, q: &str) -> Value { let r = c.ask("GET", &format!("/me/for-you{q}"), None).await; assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body)); r.json() }
fn ids(v: &Value) -> Vec<i64> { v["items"].as_array().unwrap().iter().map(|x| x["scene"]["id"].as_i64().unwrap()).collect() }
fn jobs(a: &App) -> i64 { a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM jobs WHERE kind='plugin' AND state='waiting'", [], |r| r.get(0))?)).unwrap() }
/// As if everything about these lists had happened this much earlier.
fn earlier(a: &App, s: i64) { a.db.write(|c| Ok(c.execute("UPDATE plugin_people SET tried_at=tried_at-?1,made_at=made_at-?1", [s])?)).unwrap(); }
fn lists() -> Value {
    json!({"lanes": [
        {"id": "best", "name": " Best bets ", "about": "What you may like most", "scenes": [{"id": 5, "reasons": [{"why": "performer", "id": 11}]}, {"id": 1, "reasons": [{"why": "liked_before", "id": 1}]}, {"id": 3, "reasons": [{"why": "like_performer", "id": 11}, {"why": "studio", "id": 1}, {"why": "like_scene", "id": 5}, {"why": "tag", "id": 4}]}, {"id": 999}, {"id": 4}]},
        {"id": "empty", "name": "Nothing", "scenes": []}]})
}

#[test]
fn lists_keep_to_the_rules() {
    let ok = |v: Value| recommend::check(v.to_string().as_bytes()).map(|r| r.0);
    let all = ok(lists()).unwrap();
    assert_eq!((all[0].name.as_str(), all[0].scenes.len(), all[1].about.as_str()), ("Best bets", 5, ""));
    let lane = |change: Value| { let mut l = json!({"id": "x", "name": "X", "scenes": []}); for (k, v) in change.as_object().unwrap() { l[k] = v.clone(); } json!({"lanes": [l]}) };
    for (bad, why) in [
        (json!({"lanes": []}), "0 lists"), (json!({}), "missing field"), (json!({"lanes": [], "more": 1}), "unknown field"), (json!({"lanes": vec![json!({"id": "x", "name": "X", "scenes": []}); 2]}), "two lists called x"),
        (json!({"lanes": (0..13).map(|i| json!({"id": format!("x{i}"), "name": "X", "scenes": []})).collect::<Vec<_>>()}), "13 lists"),
        (lane(json!({"id": "A b"})), "lowercase"), (lane(json!({"name": " "})), "1 to 40"), (lane(json!({"name": "a\nb"})), "one line"), (lane(json!({"about": "x".repeat(141)})), "140"),
        (lane(json!({"scenes": [{"id": 1}, {"id": 1}]})), "twice"), (lane(json!({"scenes": (0..501).map(|i| json!({"id": i})).collect::<Vec<_>>()})), "501 scenes"),
        (lane(json!({"scenes": [{"id": 1, "reasons": vec![json!({"why": "tag", "id": 1}); 6]}]})), "6 reasons"), (lane(json!({"scenes": [{"id": 1, "reasons": [{"why": "magic", "id": 1}]}]})), "unknown variant"), (lane(json!({"scenes": [{"id": 1, "score": 3}]})), "unknown field"),
    ] {
        let e = ok(bad.clone()).unwrap_err().to_string();
        assert!(e.contains(why), "{bad}: {e}");
    }
    let e = plugins::parse_manifest(&MANIFEST.replace("person.library", "performer.photo")).unwrap_err();
    assert_eq!(e, "To add recommendations it has to ask to read person.library");
}

#[tokio::test]
async fn lists_are_only_made_for_who_asks_and_from_what_they_see() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    // Without a plugin there is nothing to say yes to.
    assert_eq!((&get(&one, "").await["by"], one.ask("PUT", "/me/for-you", Some(json!({"on": true}))).await.status), (&Value::Null, StatusCode::BAD_REQUEST));
    let simple = ids(&get(&two, "").await);
    says(&one, "good", lists()).await;
    recommend::passes(&a).unwrap(); run(&a);
    let store = a.data.join("plugins/lister/store");
    assert!(!store.join("person-1").exists() && !store.join("person-2").exists(), "turning the plugin on gives it nobody");
    let v = get(&two, "").await;
    assert_eq!((&v["by"]["state"], &v["by"]["name"], ids(&v)), (&json!("off"), &json!("Fake lister"), simple.clone()));
    // Someone's yes makes theirs at once, and until then the simple order stays.
    assert_eq!(want(&two, true).await["state"], "building");
    let v = get(&two, "").await;
    assert_eq!((&v["by"]["state"], ids(&v), &v["lane"]), (&json!("building"), simple.clone(), &Value::Null));
    run(&a);
    assert_eq!(failures(&a), Vec::<String>::new());
    assert!(!store.join("person-1").exists(), "another person's yes isn't mine");
    // What it got: the scenes this person sees, their own history and ratings, and no trace of the rest.
    let c = Connection::open(store.join("person-2/seen.sqlite")).unwrap();
    let list = |sql: &str| c.prepare(sql).unwrap().query_map([], |r| r.get::<_, String>(0)).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap().join(" ");
    assert_eq!(list("SELECT concat(id) FROM scenes ORDER BY id"), "1 2 3 4 6 7 8 9 11 12");
    assert_eq!(list("SELECT concat_ws(':',scene_id,what,at) FROM history"), "2:play:7");
    assert_eq!(list("SELECT concat_ws(':',id,coalesce(rating,'-'),favorite) FROM performers ORDER BY id"), "1:-:0 2:30:0");
    assert_eq!(list("SELECT concat_ws(':',id,favorite) FROM tags ORDER BY id"), "4:1 6:0");
    assert_eq!((list("SELECT concat(id) FROM studios"), list("SELECT concat_ws(':',id,tag_id) FROM moments"), list("SELECT concat_ws('>',tag_id,parent_id) FROM tag_parents")), ("1".into(), "1:6".into(), "6>4".into()));
    assert_eq!(list("SELECT coalesce(group_concat(rating),'none') FROM scenes"), "none", "someone else's rating");
    drop(c);
    let bytes = String::from_utf8_lossy(&std::fs::read(store.join("person-2/seen.sqlite")).unwrap()).into_owned();
    for no in ["hidden", ".mp4", "One", "Two"] { assert!(!bytes.contains(no), "{no}"); }
    // A hidden scene, one that never was, and reasons about hidden things aren't shown, nor counted.
    let v = get(&two, "").await;
    assert_eq!((ids(&v), &v["total"], &v["lane"], &v["by"]["state"]), (vec![1, 3, 4], &json!(3), &json!("best"), &json!("ready")));
    assert_eq!(v["lanes"], json!([{"id": "best", "name": "Best bets", "about": "What you may like most", "total": 3}, {"id": "empty", "name": "Nothing", "about": "", "total": 0}]));
    let why = |i: usize| v["items"][i]["reasons"].as_array().unwrap().iter().map(|r| format!("{} {}", r["why"].as_str().unwrap(), r["item"]["name"].as_str().unwrap())).collect::<Vec<_>>();
    assert_eq!((why(0)[0].starts_with("liked_before"), why(1), why(2).len()), (true, vec!["studio studio1".to_string(), "tag tag4".into()], 0));
    assert!(!v.to_string().contains("hidden") && !v.to_string().contains("person11"));
    assert_eq!((ids(&get(&two, "?lane=empty").await), ids(&get(&two, "?offset=1&limit=1").await)), (vec![], vec![3]));
    assert_eq!(two.ask("GET", "/me/for-you?lane=none", None).await.status, StatusCode::NOT_FOUND);
    // Played or gone since, a scene leaves the lists at once.
    two.ask("POST", "/me/plays", Some(json!({"scene": 3, "position": 90, "watched": 90, "started": true}))).await;
    assert_eq!(ids(&get(&two, "").await), [1, 4]);
    a.db.write(|c| Ok(c.execute("UPDATE files SET missing_since=1 WHERE id=4", [])?)).unwrap();
    a.library_changed(&[4]).unwrap();
    assert_eq!(ids(&get(&two, "").await), [1]);
    // So does one whose library is taken away, without a new list being made.
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO libraries(id,name,everyone) VALUES(3,'Other',0); UPDATE libraries SET everyone=0 WHERE id=1; INSERT INTO library_people VALUES(3,2)")?)).unwrap();
    a.names_changed().unwrap();
    let two = Client::signed_in(&a, "Two").await;
    assert_eq!((ids(&get(&two, "").await), jobs(&a)), (vec![], 0));
    // A no deletes the lists and what the plugin kept. The other person never had any.
    assert_eq!(want(&two, false).await["state"], "off");
    assert!(!store.join("person-2").exists());
    assert_eq!(get(&one, "").await["by"]["state"], "off");
}

#[tokio::test]
async fn empty_lists_leave_the_simple_order() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let one = Client::signed_in(&a, "One").await;
    let before = ids(&get(&one, "").await);
    assert!(!before.is_empty());
    says(&one, "good", json!({"lanes": [{"id": "best", "name": "Best bets", "scenes": []}, {"id": "again", "name": "Again", "scenes": []}]})).await;
    want(&one, true).await; run(&a);
    let v = get(&one, "").await;
    assert_eq!((ids(&v), v["lanes"].as_array().unwrap().len(), v["by"]["state"].as_str()), (before, 0, Some("ready")), "{v}");
    assert_eq!(one.ask("GET", "/me/for-you?lane=best", None).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn new_lists_wait_for_quiet_and_a_failure_keeps_the_old_ones() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let one = Client::signed_in(&a, "One").await;
    let now = crate::db::now();
    let pass = |after: i64| { recommend::pass(&a, "lister", now + after).unwrap(); jobs(&a) };
    says(&one, "good", lists()).await;
    want(&one, true).await; run(&a);
    assert_eq!((ids(&get(&one, "").await), pass(0), pass(9000)), (vec![5, 1, 3, 4], 0, 0));
    // A rating soon after: not before half an hour has passed, and once more things have been quiet for a while.
    one.ask("PUT", "/me/ratings/performer/2", Some(json!({"rating": 90}))).await;
    assert_eq!((pass(10), pass(1000)), (0, 0));
    earlier(&a, 1800);
    a.db.write(|c| Ok(c.execute("INSERT INTO history(person_id,scene_id,what,at) VALUES(1,2,'play',50)", [])?)).unwrap();
    assert_eq!((pass(1010), pass(1100), pass(1191)), (0, 0, 1), "three minutes after the last change");
    run(&a);
    assert_eq!((failures(&a).len(), pass(1200)), (0, 0));
    // Without any quiet it doesn't wait forever.
    earlier(&a, 4000);
    let mut at = 1300;
    let waited = loop {
        a.db.write(|c| Ok(c.execute("INSERT INTO history(person_id,scene_id,what,at) VALUES(1,2,'o',?1)", [at])?)).unwrap();
        if pass(at) > 0 { break at - 1300 }
        at += 100;
    };
    assert_eq!(waited, 1800);
    run(&a);
    // Wrong, failing, silent or no answers: the lists stay, and the person hears of it. Turning a setting makes new ones due.
    for (mode, said, why) in [("good", json!({"lanes": 3}), "can't be read"), ("fails", lists(), "not enough to go on"), ("no-file", lists(), "isn't there"), ("path", lists(), "named no file"), ("hangs", lists(), "stopped answering")] {
        says(&one, mode, said).await;
        a.db.write(|c| Ok(c.execute("UPDATE plugin_people SET tried_at=0", [])?)).unwrap();
        pass(at + 5000); assert_eq!(pass(at + 5200), 1, "{mode}");
        run(&a);
        assert!(failures(&a)[0].contains(why), "{mode}");
        let v = get(&one, "").await;
        assert_eq!((&v["by"]["state"], v["by"]["error"].as_str().unwrap().contains(why), ids(&v)), (&json!("ready"), true, vec![5, 1, 3, 4]), "{mode}");
        // The same isn't tried again and again.
        a.db.write(|c| Ok(c.execute("UPDATE plugin_people SET tried_at=?1", [now + at + 5201])?)).unwrap();
        assert_eq!((pass(at + 5400), pass(at + 9000), pass(at + 26_000)), (0, 0, 0), "{mode}");
        at += 30_000;
    }
    // The first ones failing says so, and the simple order stays.
    want(&one, false).await; want(&one, true).await; run(&a); failures(&a);
    let v = get(&one, "").await;
    assert_eq!((&v["by"]["state"], &v["lane"], v["total"].as_u64() > Some(0)), (&json!("failed"), &Value::Null, true));
    // Off, the plugin's lists are gone from the page but kept for when it is back.
    one.ask("PUT", "/plugins/lister", Some(json!({"on": false}))).await;
    assert_eq!(get(&one, "").await["by"], Value::Null);
}

#[tokio::test]
async fn what_people_watched_never_goes_to_a_worker_machine() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let one = Client::signed_in(&a, "One").await;
    says(&one, "good", lists()).await;
    for b in [json!({"place": "away"}), json!({"place": "either"}), json!({"workers": [1]})] { assert_eq!(one.ask("PUT", "/plugins/lister", Some(b)).await.status, StatusCode::BAD_REQUEST); }
    assert_eq!(one.ask("PUT", "/plugins/lister", Some(json!({"place": "here", "workers": []}))).await.status, StatusCode::OK);
}

fn page(blocks: Value) -> Value { json!({"id": "insights", "name": "Insights", "about": "What you like", "sections": [{"title": "Most", "blocks": blocks}]}) }
fn thing(kind: &str, id: i64) -> Value { json!({"kind": kind, "id": id}) }

#[tokio::test]
async fn what_someone_brings_is_theirs_and_used_at_once() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let (c, other) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let file = t.path().join("plugins/lister/store/person-1/brought.json");
    let bring = async |c: &Client<'_>, text: &str| c.text("PUT", "/me/for-you/brought", text).await;
    // It takes nothing: there is nothing to give.
    says(&c, "good", lists()).await; want(&c, true).await; run(&a);
    assert_eq!(bring(&c, r#"{"answers":1}"#).await.status, 404);
    install(&a, "lister", &MANIFEST.replace("[settings]", "[brings]\nname = \"Your answers\"\nabout = \"Save them there\"\nfield = \"answers\"\n[settings]"));
    let mut used = lists(); used["brought"] = json!({"used": 7, "missing": 2});
    says(&c, "good", used).await; want(&c, true).await; run(&a);
    // Only where things came from a Stash, as it goes by the numbers there.
    assert_eq!(get(&c, "").await["by"]["brings"], Value::Null);
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO stash_links(stash,kind,stash_id,item) VALUES('one','scene','71',1),('one','scene','75',5),('one','tag','74',4),('two','scene','9',1)")?)).unwrap();
    assert_eq!(get(&c, "").await["by"]["brings"], json!({"name": "Your answers", "about": "Save them there", "given": null}));
    for wrong in ["no", "[]", r#"{"other":1}"#] { let r = bring(&c, wrong).await; assert_eq!((r.status.as_u16(), r.json()["error"]["message"].as_str().unwrap().contains("isn't the file")), (400, true), "{wrong}"); }
    assert!(!file.exists() && jobs(&a) == 0);
    // Someone who didn't ask for lists can't give anything either.
    assert_eq!(bring(&other, r#"{"answers":1}"#).await.status, 400);
    let r = bring(&c, r#"{"answers":1}"#).await;
    assert_eq!((r.status.as_u16(), r.json()["brings"]["given"]["used"].clone(), jobs(&a)), (200, Value::Null, 1));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{"answers":1}"#);
    run(&a);
    let given = get(&c, "").await["by"]["brings"]["given"].clone();
    assert_eq!((&given["used"], &given["missing"]), (&json!(7), &json!(2)));
    // Nothing changed since, so no more lists; another file makes new ones.
    recommend::pass(&a, "lister", crate::db::now() + 90_000).unwrap(); assert_eq!(jobs(&a), 0);
    let r = c.ask("DELETE", "/me/for-you/brought", None).await;
    assert_eq!((r.status.as_u16(), r.json()["brings"]["given"].clone(), file.exists(), jobs(&a)), (200, Value::Null, false, 1));
    // The copy says what things were called there, for what this person sees, from the Stash most came from.
    let said = |who: i64| {
        let p = a.db.read(|c| crate::auth::person(c, who, crate::auth::Scope::Read, None)).unwrap().unwrap();
        let at = t.path().join(format!("copy-{who}")); recommend::snapshot(&a, &p.viewer, 1, &at).unwrap();
        Connection::open(at).unwrap().query_row("SELECT group_concat(kind||stash_id||'>'||item,' ' ORDER BY stash_id) FROM stash_ids", [], |r| r.get::<_, String>(0)).unwrap()
    };
    assert_eq!((said(1).as_str(), said(2).as_str()), ("scene71>1 tag74>4 scene75>5", "scene71>1 tag74>4"));
    // No also takes the file along.
    bring(&c, r#"{"answers":2}"#).await; run(&a); want(&c, false).await;
    assert!(!file.exists());
}

#[test]
fn pages_keep_to_the_rules() {
    let ok = |pages: Value| recommend::check(json!({"lanes": lists()["lanes"], "pages": pages}).to_string().as_bytes()).map(|r| r.1).map_err(|e| e.to_string());
    let one = |b: Value| ok(json!([page(json!([b]))]));
    let long = |n: usize| "x".repeat(n);
    for good in [
        json!({"block": "text", "text": "Two\nlines"}), json!({"block": "numbers", "numbers": [{"label": "Plays", "value": 12, "unit": "count"}, {"label": "Since", "value": 1700000000, "unit": "date"}]}),
        json!({"block": "bars", "unit": "share", "series": ["You", "Library"], "rows": [{"thing": thing("tag", 4), "values": [0.5, 0.1], "note": "5×"}, {"label": "Other", "values": [0, 1]}]}),
        json!({"block": "lines", "unit": "share", "points": ["a", "b"], "rows": [{"thing": thing("studio", 1), "values": [null, 0.2], "value": 0.4}]}),
        json!({"block": "changes", "unit": "count", "rows": [{"thing": thing("performer", 1), "from": 3, "to": 9}]}), json!({"block": "things", "title": "Not for you", "tone": "bad", "things": [{"thing": thing("tag", 4), "note": "2 plays"}]}),
        json!({"block": "scenes", "scenes": [{"id": 1, "note": "Came back"}]}),
    ] { one(good.clone()).unwrap_or_else(|e| panic!("{good}: {e}")); }
    let row = |r: Value| json!({"block": "bars", "unit": "share", "series": ["You"], "rows": [r]});
    for (bad, why) in [
        (json!({"block": "script", "text": "x"}), "unknown variant"), (json!({"block": "text", "text": " "}), "1 to 600"), (json!({"block": "text", "text": "x", "html": 1}), "unknown field"), (json!({"block": "numbers", "numbers": []}), "has 0"),
        (json!({"block": "numbers", "numbers": [{"label": "", "value": 1, "unit": "count"}]}), "label"), (json!({"block": "numbers", "numbers": [{"label": "x", "value": 1.5, "unit": "share"}]}), "0 to 1"),
        (row(json!({"values": [0.1]})), "a thing or a label"), (row(json!({"label": "x", "thing": thing("tag", 1), "values": [0.1]})), "not both"), (row(json!({"label": "x", "values": [0.1, 0.2]})), "2 bars for 1"), (row(json!({"label": "x", "values": [-1]})), "0 to 1"),
        (row(json!({"thing": {"kind": "tag", "id": 1, "name": "Mine"}, "values": [0.1]})), "Alcova's to give"), (row(json!({"thing": thing("file", 1), "values": [0.1]})), "unknown variant"), (row(json!({"label": "x", "values": [0.1], "note": long(81)})), "0 to 80"),
        (json!({"block": "bars", "unit": "count", "series": ["a", "b", "c"], "rows": [{"label": "x", "values": [1, 2, 3]}]}), "1 to 2"), (json!({"block": "bars", "unit": "date", "series": ["a"], "rows": [{"label": "x", "values": [1]}]}), "only for numbers"),
        (json!({"block": "lines", "unit": "count", "points": ["a"], "rows": [{"label": "x", "values": [1, 2]}]}), "2 values for 1"), (json!({"block": "scenes", "scenes": [{"id": 1}, {"id": 1}]}), "twice"), (json!({"block": "things", "things": vec![json!({"thing": thing("tag", 1)}); 61]}), "61"),
    ] {
        let e = one(bad.clone()).unwrap_err();
        assert!(e.contains(why), "{bad}: {e}");
    }
    let text = json!([{"block": "text", "text": "x"}]);
    let with = |k: &str, v: Value| { let mut p = page(text.clone()); p[k] = v; p };
    for (bad, why) in [(json!([with("id", json!("A"))]), "lowercase"), (json!([with("name", json!(" "))]), "name"), (json!([with("sections", json!([]))]), "sections"), (json!([page(text.clone()), page(text.clone())]), "two pages called insights"), (json!([page(json!([]))]), "blocks"),
        (json!((0..9).map(|i| with("id", json!(format!("p{i}")))).collect::<Vec<_>>()), "9 pages")] {
        let e = ok(bad.clone()).unwrap_err();
        assert!(e.contains(why), "{bad}: {e}");
    }
    let wide = json!({"block": "lines", "unit": "count", "points": vec![long(40); 60], "rows": (0..60).map(|_| json!({"label": long(60), "values": vec![123456.789; 60]})).collect::<Vec<_>>()});
    assert!(ok(json!([page(json!(vec![wide; 10]))])).unwrap_err().contains("larger than 256 KB"));
    let e = plugins::parse_manifest(&MANIFEST.replace("[\"recommendations\"]", "[\"pages\"]")).unwrap_err();
    assert!(e.starts_with("To add pages it has to add recommendations too"));
}

#[tokio::test]
async fn a_page_shows_only_to_its_person_and_only_what_they_see() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let blocks = json!([
        {"block": "bars", "unit": "count", "series": ["Plays"], "rows": [{"thing": thing("tag", 11), "values": [9]}, {"thing": thing("tag", 4), "values": [3]}, {"thing": thing("tag", 999), "values": [1]}, {"label": "Other", "values": [2]}]},
        {"block": "lines", "unit": "count", "points": ["a"], "rows": [{"thing": thing("performer", 11), "values": [9]}, {"thing": thing("performer", 1), "values": [1]}]},
        {"block": "changes", "unit": "count", "rows": [{"thing": thing("performer", 11), "from": 1, "to": 2}]},
        {"block": "things", "things": [{"thing": thing("studio", 1)}, {"thing": thing("performer", 11)}]},
        {"block": "scenes", "scenes": [{"id": 5, "note": "again"}, {"id": 1, "note": "again"}, {"id": 999}]}]);
    let mut all = lists();
    all["pages"] = json!([page(blocks), {"id": "more", "name": "More", "sections": [{"blocks": [{"block": "changes", "unit": "count", "rows": [{"thing": thing("performer", 11), "from": 1, "to": 2}]}]}]}]);
    // A plugin that didn't ask to add pages can't slip them in, and nothing of the answer counts.
    says(&one, "good", all.clone()).await;
    want(&two, true).await; run(&a);
    assert!(failures(&a)[0].contains("without asking to add them"));
    assert_eq!((&two.ask("GET", "/me", None).await.json()["pages"], &get(&two, "").await["by"]["state"]), (&json!([]), &json!("failed")));
    // Asking is a new permission, so an administrator says yes to it.
    install(&a, "lister", &MANIFEST.replace("[\"recommendations\"]", "[\"recommendations\", \"pages\"]").replace("version = \"1\"", "version = \"2\""));
    assert_eq!(one.ask("GET", "/plugins", None).await.json()[0]["state"], "waiting");
    says(&one, "good", all.clone()).await;
    want(&two, false).await; want(&two, true).await; want(&one, true).await; run(&a);
    assert_eq!(failures(&a), Vec::<String>::new());
    let mine = json!([{"plugin": "lister", "id": "insights", "name": "Insights"}, {"plugin": "lister", "id": "more", "name": "More"}]);
    assert_eq!(two.ask("GET", "/me", None).await.json()["pages"], mine);
    let show = async |c: &Client<'_>, id: &str| c.ask("GET", &format!("/me/pages/lister/{id}"), None).await;
    // The one who sees all gets all that is there. What never was, isn't.
    let v = show(&one, "insights").await.json();
    assert_eq!((v["by"].as_str(), v["scenes"].as_array().unwrap().len(), v["page"]["sections"][0]["blocks"][0]["rows"].as_array().unwrap().len()), (Some("Fake lister"), 2, 3));
    let v = show(&two, "insights").await.json();
    let b = &v["page"]["sections"][0]["blocks"];
    assert_eq!(b[0]["rows"], json!([{"thing": {"kind": "tag", "id": 4, "name": "tag4"}, "label": "", "values": [3.0], "note": ""}, {"thing": null, "label": "Other", "values": [2.0], "note": ""}]));
    assert_eq!((b.as_array().unwrap().iter().map(|x| x["block"].as_str().unwrap()).collect::<Vec<_>>(), b[1]["rows"].as_array().unwrap().len(), &b[2]["things"][0]["thing"]["name"]), (vec!["bars", "lines", "things", "scenes"], 1, &json!("studio1")));
    assert_eq!((&b[3]["scenes"], &v["scenes"][0]["id"], v["scenes"].as_array().unwrap().len()), (&json!([{"id": 1, "note": "again"}]), &json!(1), 1));
    assert!(!v.to_string().contains("hidden") && !v.to_string().contains("person11"));
    assert_eq!(show(&two, "more").await.json()["page"]["sections"], json!([]));
    assert_eq!(show(&two, "none").await.status, StatusCode::NOT_FOUND);
    // Off, the pages are away, and back with it.
    one.ask("PUT", "/plugins/lister", Some(json!({"on": false}))).await;
    assert_eq!((two.ask("GET", "/me", None).await.json()["pages"].clone(), show(&two, "insights").await.status), (json!([]), StatusCode::NOT_FOUND));
    one.ask("PUT", "/plugins/lister", Some(json!({"on": true}))).await;
    assert_eq!(show(&two, "insights").await.status, StatusCode::OK);
    // Its numbers count scenes of a library this person no longer sees, so it waits for new ones.
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO libraries(id,name,everyone) VALUES(3,'Other',0); UPDATE libraries SET everyone=0 WHERE id=1; INSERT INTO library_people VALUES(3,2)")?)).unwrap();
    a.names_changed().unwrap();
    let two = Client::signed_in(&a, "Two").await;
    assert_eq!((two.ask("GET", "/me", None).await.json()["pages"].clone(), show(&two, "insights").await.status), (json!([]), StatusCode::NOT_FOUND));
    // A no deletes them.
    want(&one, false).await;
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM plugin_pages WHERE person_id=1", [], |r| r.get::<_, i64>(0))?)).unwrap(), 0);
}
