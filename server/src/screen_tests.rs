//! Interactive pages, with the two plugins in fixtures/screens: one that uses the vectors of videos, and one that has nothing to
//! do with them. Neither has a program.
use crate::plugin_tests::{install, run};
use crate::tests::{Client, library};
use crate::{App, plugins};
use axum::http::StatusCode;
use serde_json::{Value, json};
use std::sync::Arc;

fn fixture(id: &str) -> std::path::PathBuf { std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/screens").join(id) }
fn put(a: &App, id: &str) { for f in std::fs::read_dir(fixture(id)).unwrap().flatten() { let to = a.data.join("plugins").join(id); std::fs::create_dir_all(&to).unwrap(); std::fs::copy(f.path(), to.join(f.file_name())).unwrap(); } }
fn sql(a: &App, q: &str) { a.db.write(|c| Ok(c.execute_batch(q)?)).unwrap() }
async fn turn(c: &Client<'_>, id: &str, on: bool) { let r = c.ask("PUT", &format!("/plugins/{id}"), Some(json!({"on": on}))).await; assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body)); }
async fn page(c: &Client<'_>, at: &str, body: Value) -> Value { let r = c.ask("POST", &format!("/screens/{at}/query"), Some(body)).await; assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body)); r.json() }
fn ids(b: &Value) -> Vec<i64> { b["things"].as_array().unwrap().iter().map(|t| t["scene"]["id"].as_i64().unwrap()).collect() }
const ALIKE: &str = "more-like-this/alike";
const OLD: &str = "not-seen-for-long/old";

/// Twenty scenes with vectors, of which every fifth is in a library only One sees.
async fn seen(t: &std::path::Path) -> Arc<App> {
    let a = library(t, 20);
    sql(&a, "UPDATE files SET duration=95,missing_since=NULL; DELETE FROM jobs");
    a.index.load(&a.db).unwrap();
    sql(&a, "DELETE FROM history; INSERT INTO history(person_id,scene_id,what,at) SELECT 2,id,'play',unixepoch()-3600*(10-id) FROM scenes WHERE id<4");
    install(&a, "eyes", &crate::visual_tests::manifest("eyes", 'a'));
    put(&a, "more-like-this"); put(&a, "not-seen-for-long");
    a
}
async fn index(a: &Arc<App>, one: &Client<'_>) {
    turn(one, "eyes", true).await;
    let r = one.ask("POST", "/visual/indexing", Some(json!({"plugin": "eyes", "query": {}}))).await;
    assert_eq!(r.status, StatusCode::OK);
    run(a);
}

#[tokio::test]
async fn a_page_follows_what_is_pressed() {
    let t = tempfile::tempdir().unwrap();
    let a = seen(t.path()).await;
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    // Off, it isn't there, for anyone.
    assert_eq!(one.ask("POST", &format!("/screens/{ALIKE}/query"), Some(json!({}))).await.status, StatusCode::NOT_FOUND);
    assert_eq!(one.ask("GET", "/me", None).await.json()["screens"], json!([]));
    turn(&one, "more-like-this", true).await;
    let mine = two.ask("GET", "/me", None).await.json()["screens"].clone();
    assert_eq!(mine, json!([{"plugin": "more-like-this", "id": "alike", "name": "More like this", "icon": "alike", "offers": [{"name": "More like this", "places": ["player", "moment"], "set": "like"}]}]));
    // Before anything is chosen it says how to begin.
    let r = page(&two, ALIKE, json!({})).await;
    assert_eq!((&r["main"][0]["block"], &r["shape"], &r["by"], &r["values"]), (&json!("text"), &json!("explore"), &json!("More like this"), &json!({})));
    // And with what this person watched lately, the last first.
    assert_eq!((&r["main"][1]["block"], ids(&r["main"][1])), (&json!("scenes"), vec![3, 2, 1]));
    // Before anything is indexed it says so in the block, and the rest of the page is there.
    let start = json!({"like": [{"scene": 1, "at": 42.0}]});
    let r = page(&two, ALIKE, json!({"values": start})).await;
    assert!(r["main"][0]["problem"].as_str().unwrap().contains("indexed"), "{r}");
    assert_eq!(r["controls"][0]["times"][0]["problem"], json!(crate::visual_api::NOT_YET));

    index(&a, &one).await;
    let r = page(&two, ALIKE, json!({"values": start})).await;
    let found = &r["main"][0];
    assert_eq!((&found["block"], &found["problem"], &found["actions"], &found["next"]), (&json!("moments"), &Value::Null, &json!([{"name": "More", "icon": "plus"}, {"name": "Less", "icon": "minus"}]), &Value::Null));
    let all = ids(found);
    assert!(all.len() > 5 && !all.contains(&1) && all.iter().all(|i| i % 5 > 0), "not where it is from, nor what is hidden: {all:?}");
    assert_eq!((&r["controls"][0]["times"][0]["problem"], &r["controls"][0]["times"][0]["picture"]), (&Value::Null, &json!("/api/v1/scenes/1/frame?at=42")));
    let first = &found["things"][0];
    assert!(first["at"].as_f64().unwrap() < 95.0 && first["picture"].as_str().unwrap().starts_with("/api/v1/visual/frames/"));
    // The same as the search itself says.
    let frame = two.ask("GET", "/visual/scenes/1/frames?profile=1", None).await.json()["frames"][4]["id"].clone();
    let s = two.ask("POST", "/visual/search", Some(json!({"profile": 1, "queries": [{"name": "x", "frame": frame}], "exclude": [1]}))).await.json();
    assert_eq!(all, s["results"][0]["scenes"].as_array().unwrap().iter().map(|s| s["scene"].as_i64().unwrap()).collect::<Vec<_>>());

    // Less like the first: it goes to that list, leaves the results, and changes their order.
    let thing = json!({"scene": first["scene"]["id"], "at": first["at"]});
    let r = page(&two, ALIKE, json!({"values": r["values"], "press": {"block": "main.0", "action": 1, "thing": thing}})).await;
    assert_eq!((&r["values"]["unlike"], &r["values"]["like"]), (&json!([thing]), &start["like"]));
    let less = ids(&r["main"][0]);
    assert!(less.len() + 1 == all.len() && !less.contains(&all[0]) && less != all[1..], "{less:?} after {all:?}");
    // Then more like it after all: never in both.
    let r = page(&two, ALIKE, json!({"values": r["values"], "press": {"block": "main.0", "action": 0, "thing": thing}})).await;
    assert_eq!((r["values"]["like"].as_array().unwrap().len(), &r["values"]["unlike"]), (2, &Value::Null));
    // And taken out again.
    let r = page(&two, ALIKE, json!({"values": r["values"], "press": {"block": "controls.0", "thing": thing}})).await;
    assert_eq!((&r["values"], ids(&r["main"][0])), (&start, all.clone()));

    // A filter narrows it, and one that makes no sense is a problem of that block alone.
    let with = |f: Value| json!({"values": {"like": start["like"], "filter": {"name": "Mine", "filter": f}}});
    let r = page(&two, ALIKE, with(json!({"field": "id", "op": "lt", "value": 0}))).await;
    assert!(ids(&r["main"][0]).is_empty() || r["main"][0]["problem"].is_string());
    let r = page(&two, ALIKE, with(json!({"field": "nonsense", "op": "is", "value": 1}))).await;
    assert!(r["main"][0]["problem"].is_string() && r["controls"][2]["now"]["name"] == "Mine", "{r}");
    // A stretch counts as all its frames. A scene someone can't see is as if it wasn't there.
    let r = page(&two, ALIKE, json!({"values": {"like": [{"scene": 1, "at": 0, "to": 50}, {"scene": 5, "at": 1}]}})).await;
    assert_eq!((&r["values"]["like"], r["main"][0]["things"].as_array().unwrap().is_empty()), (&json!([{"scene": 1, "at": 0.0, "to": 50.0}]), false));
    assert!(!r.to_string().contains("hidden"));
    let r = page(&two, ALIKE, json!({"values": {"like": [{"scene": 5, "at": 1}]}})).await;
    assert_eq!((&r["values"], &r["main"][0]["block"]), (&json!({}), &json!("text")));

    // An app that doesn't know a block gets a simpler one, with the same things and actions.
    let r = page(&two, ALIKE, json!({"values": start, "draws": ["text", "scenes"]})).await;
    assert_eq!((&r["main"][0]["block"], ids(&r["main"][0]), &r["main"][0]["actions"][0]["name"], &r["controls"]), (&json!("scenes"), all, &json!("More"), &json!([])));
    assert_eq!(r["values"], start, "and what it can't draw is still chosen");
    // A key that only reads can look, and so can nobody without one.
    let bad = |b: Value| { let two = &two; async move { two.ask("POST", &format!("/screens/{ALIKE}/query"), Some(b)).await.status } };
    for b in [json!({"values": {"other": 1}}), json!({"values": {"like": [{"scene": 1, "at": -1}]}}), json!({"values": {"like": [{"scene": 1, "at": 5, "to": 1}]}}), json!({"values": {"like": "x"}}), json!({"values": {"filter": 3}}),
        json!({"press": {"block": "main.7", "action": 0, "thing": {"scene": 1, "at": 1}}}), json!({"press": {"block": "main.0", "action": 9, "thing": {"scene": 1, "at": 1}}}), json!({"press": {"block": "main", "thing": {"scene": 1, "at": 1}}}), json!({"press": {"block": "controls.2", "thing": {"scene": 1, "at": 1}}})] {
        assert_eq!(bad(b.clone()).await, StatusCode::BAD_REQUEST, "{b}");
    }
    turn(&one, "more-like-this", false).await;
    assert_eq!(bad(json!({})).await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_page_that_has_nothing_to_do_with_pictures() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 60);
    put(&a, "not-seen-for-long");
    sql(&a, "DELETE FROM history; INSERT INTO history(person_id,scene_id,what,at) SELECT 2,id,'play',unixepoch()-86400*20*id FROM scenes");
    a.index.load(&a.db).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    turn(&one, "not-seen-for-long", true).await;
    let want = |days: i64| (1..=60i64).rev().filter(|i| i % 5 > 0 && 20 * i > days).collect::<Vec<_>>();
    // It begins with a year. The longest ago comes first, and it goes on from where it was.
    let r = page(&two, OLD, json!({})).await;
    let (all, b) = (want(365), &r["main"][0]);
    assert_eq!((&r["values"], &r["controls"][0]["now"], &r["controls"][0]["of"]), (&json!({"age": "A year"}), &json!("A year"), &json!(["A month", "Half a year", "A year", "Two years"])));
    assert_eq!((ids(b), &b["next"]), (all[..24].to_vec(), &json!(24)));
    let r = page(&two, OLD, json!({"values": r["values"], "more": {"block": "main.0", "offset": 24}})).await;
    assert_eq!((ids(&r["main"][0]), &r["main"][0]["next"], &r["controls"]), (all[24..].to_vec(), &Value::Null, &json!([])));
    let r = page(&two, OLD, json!({"values": {"age": "Two years"}})).await;
    assert_eq!(ids(&r["main"][0]), want(730)[..want(730).len().min(24)]);
    // An old address with a choice that is gone shows the first one again. Someone who never watched anything gets none.
    assert_eq!(page(&two, OLD, json!({"values": {"age": "Forever"}})).await["values"]["age"], "A year");
    let r = page(&one, OLD, json!({})).await;
    assert_eq!((ids(&r["main"][0]).len(), &r["main"][0]["problem"]), (0, &Value::Null));
}

#[test]
fn mistakes_in_a_page_are_found_when_the_plugin_is() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 5);
    put(&a, "more-like-this");
    let dir = a.data.join("plugins/more-like-this");
    let (toml, ok) = (std::fs::read_to_string(dir.join("plugin.toml")).unwrap(), std::fs::read_to_string(dir.join("alike.json")).unwrap());
    let found = || plugins::sync(&a).unwrap().remove(0).1.map(|m| m.screens);
    assert_eq!(found(), Ok(vec!["alike.json".into()]));
    for (from, to, why) in [
        ("\"$like\", \"unlike\"", "\"$filter\", \"unlike\"", "doesn't hold times"), ("\"@found\"", "\"@lost\"", "no source @lost"), ("\"visual.search\"", "\"sql\"", "unknown variant"), ("\"explore\"", "\"read\"", "no controls"),
        ("\"most\": 16", "\"most\": 1600", "1 to 32"), ("\"id\": \"alike\"", "\"id\": \"A page\"", "lowercase"), ("\"do\": \"add\"", "\"do\": \"run\"", "unknown variant"), ("{\"like\": \"here\"}", "{\"filter\": \"here\"}", "doesn't hold times"),
        ("\"block\": \"moments\"", "\"block\": \"html\"", "unknown variant"), ("\"about\"", "\"script\"", "unknown field"),
    ] {
        assert!(ok.contains(from), "{from}");
        std::fs::write(dir.join("alike.json"), ok.replace(from, to)).unwrap();
        let e = found().unwrap_err();
        assert!(e.starts_with("The page alike.json: ") && e.contains(why), "{e}, not {why}");
    }
    std::fs::write(dir.join("alike.json"), &ok).unwrap();
    for (from, to, why) in [("[\"alike.json\"]", "[\"../alike.json\"]", "file in its folder"), ("[\"alike.json\"]", "[\"none.json\"]", "isn't there"), ("[\"alike.json\"]", "[\"alike.json\", \"alike.json\"]", "Another page"), ("[\"alike.json\"]", "[]", "names their files"), ("adds", "command = \"run\"\nadds", "has no command"), ("[\"screens\"]", "[\"moments\"]", "needs one")] {
        std::fs::write(dir.join("plugin.toml"), toml.replace(from, to)).unwrap();
        let e = found().unwrap_err();
        assert!(e.contains(why), "{e}, not {why}");
    }
}

/// A page to answer about pictures: the client asks the plugin itself, and the page says which requests are for what.
#[cfg(unix)]
#[tokio::test]
async fn a_review_asks_its_plugin_and_shows_nothing_hidden() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    put(&a, "picture-review");
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    turn(&one, "picture-review", true).await;
    // Its requests are for editors.
    assert_eq!(two.ask("POST", "/plugins/picture-review/api/kinds", Some(json!({}))).await.status, StatusCode::FORBIDDEN);
    sql(&a, "UPDATE people SET can_edit=1 WHERE name='Two'");
    let p = page(&two, "picture-review/sort", json!({})).await;
    assert_eq!((&p["shape"], &p["controls"][0]["from"]["ask"], &p["controls"][0]["now"], &p["main"][0]["waits"]), (&json!("review"), &json!("kinds"), &Value::Null, &json!(true)));
    let p = page(&two, "picture-review/sort", json!({"values": {"kind": "toys"}})).await;
    assert_eq!((&p["main"][0]["waits"], &p["main"][0]["with"], &p["main"][0]["ask"]["save"], &p["values"]), (&json!(false), &json!({"kind": "toys"}), &json!("save"), &json!({"kind": "toys", "order": "First to last"})));
    // Where it begins, until something was learned. An example page without it has none.
    assert_eq!((&p["main"][0]["start"]["first"], &p["main"][0]["start"]["tags"]), (&json!(["tags", "any"]), &json!("tags")));
    // Another order goes with the question for what is next, as the value it stands for.
    assert_eq!(p["main"][0]["next_with"], json!({"last": false}));
    let turned = page(&two, "picture-review/sort", json!({"values": {"kind": "toys", "order": "Last to first"}})).await;
    assert_eq!((&turned["main"][0]["next_with"], &turned["main"][0]["with"]), (&json!({"last": true}), &json!({"kind": "toys"})));
    let cuts = page(&two, "picture-review/cuts", json!({})).await;
    assert_eq!((&cuts["main"][0]["waits"], &cuts["main"][0]["ask"]), (&json!(false), &json!({"next": "next-cut", "choices": "cut-choices", "save": "save-cut"})));
    // Half an answer would be a wrong one, so an app that can't draw it says so.
    assert_eq!(page(&two, "picture-review/cuts", json!({"draws": ["text"]})).await["main"][0]["block"], "text");
    assert_eq!(two.ask("POST", "/screens/picture-review/sort/query", Some(json!({"values": {"kind": 5}}))).await.status, StatusCode::BAD_REQUEST);
    let ask = async |c: &Client<'_>, name: &str, input: Value| c.ask("POST", &format!("/plugins/picture-review/api/{name}"), Some(input)).await;
    let scenes = |v: Value| -> Vec<i64> { v["items"].as_array().unwrap_or_else(|| panic!("{v}")).iter().filter_map(|i| i["views"][0]["scene"].as_i64()).collect() };
    // Every fifth scene is hidden from Two: its pictures are left out.
    let next = json!({"kind": "toys", "count": 6, "waiting": []});
    assert_eq!((scenes(ask(&one, "next", next.clone()).await.json()), scenes(ask(&two, "next", next.clone()).await.json())), (vec![1, 2, 3, 4, 5, 6], vec![1, 2, 3, 4, 6]));
    let save = json!({"request": "a", "kind": "toys", "scene": 1, "at": 10.5, "says": {"kite": "yes"}});
    for _ in 0..2 { assert_eq!(ask(&two, "save", save.clone()).await.json()["receipt"], "a"); }
    assert_eq!(ask(&two, "save", json!({"request": "b", "kind": "toys", "scene": 5, "at": 10.5, "says": {"kite": "yes"}})).await.status, StatusCode::NOT_FOUND);
    assert_eq!((scenes(ask(&one, "next", next.clone()).await.json())[0], scenes(ask(&two, "next", next.clone()).await.json())[0]), (1, 2));
    assert_eq!(ask(&two, "undo", json!({"request": "c", "receipt": "a"})).await.status, StatusCode::OK);
    assert_eq!(scenes(ask(&two, "next", next.clone()).await.json())[0], 1);
    // Before a yes it says where it looks: under the tags of the kind, or the ones someone chose, and after one it goes by the answers.
    let mode = async |v: Value| { let r = ask(&two, "next", v).await.json(); (r["mode"].as_str().unwrap().to_owned(), r["tags"].clone()) };
    assert_eq!(mode(next.clone()).await, ("any".into(), json!([])));
    assert_eq!(mode(json!({"kind": "toys", "tags": [2]})).await, ("tags".into(), json!([2])));
    assert_eq!(ask(&two, "save", json!({"request": "y", "kind": "colours", "scene": 1, "at": 10.5, "says": {"kite": "yes"}})).await.status, StatusCode::OK);
    assert_eq!(mode(json!({"kind": "colours", "tags": [2]})).await.0, "alike");
    // The picture someone puts on a button is theirs, can't be of a scene they don't see, and goes again.
    let button = async |c: &Client<'_>| { let r = ask(c, "next", next.clone()).await.json(); r["items"][0]["views"][0]["likely"].as_array().unwrap().iter().find(|l| l["name"] == "Red ball").unwrap()["pictures"].clone() };
    let (dress, own) = (|scene: i64| json!({"request": "d", "button": ["red-ball"], "picture": {"scene": scene, "at": 3, "part": [0, 0, 0.5, 0.5]}}), button(&two).await);
    assert_eq!((ask(&two, "dress", dress(5)).await.status, ask(&two, "dress", dress(7)).await.status), (StatusCode::NOT_FOUND, StatusCode::OK));
    assert_eq!((button(&two).await, button(&one).await), (json!([{"scene": 7, "at": 3, "part": [0, 0, 0.5, 0.5]}]), own.clone()));
    assert_eq!(ask(&two, "dress", json!({"request": "e", "button": ["red-ball"], "picture": null})).await.status, StatusCode::OK);
    assert_eq!(button(&two).await, own);
    // In the middle of it, the plugin goes off.
    // What someone adds is in the list from then on, once, also if it was sent twice.
    for _ in 0..2 { assert_eq!(ask(&two, "add-kind", json!({"request": "k1", "name": "Hats"})).await.status, StatusCode::OK); }
    let kinds = ask(&two, "kinds", json!({})).await.json();
    assert_eq!(ask(&two, "link-kind", json!({"request": "l1", "id": "k1", "tag": 1})).await.status, StatusCode::OK);
    assert_eq!(ask(&two, "kinds", json!({})).await.json()["kinds"].as_array().unwrap().iter().map(|k| k["tag"].clone()).collect::<Vec<_>>(), [Value::Null, Value::Null, json!(1)]);
    // One that someone wants without a tag says so, until it gets one.
    let alone = async |v: Value| { ask(&two, "link-kind", v).await; ask(&two, "kinds", json!({})).await.json()["kinds"][0]["alone"].clone() };
    assert_eq!((alone(json!({"request": "l2", "id": "toys", "tag": null, "alone": true})).await, alone(json!({"request": "l3", "id": "toys", "tag": 2})).await), (json!(true), json!(false)));
    // How far it is comes with each answer, and what is hidden from Two isn't on a button either.
    let r = ask(&two, "save", json!({"request": "t", "kind": "toys", "scene": 1, "at": 10.5, "says": {"kite": "yes"}})).await.json();
    assert_eq!((&r["tally"]["counts"][0], &p["main"][0]["tally"]), (&json!({"name": "Yes", "n": 1, "of": 10}), &json!("tally")));
    assert_eq!(ask(&two, "undo", json!({"request": "u", "receipt": "t"})).await.json()["tally"]["counts"][0]["n"], 0);
    // A switch of the list's own says something about one of them.
    let part = async |on: bool| { ask(&two, "mark-kind", json!({"request": format!("m{on}"), "id": "toys", "part": on})).await; ask(&two, "kinds", json!({})).await.json()["kinds"][0]["part"].clone() };
    assert_eq!((&p["controls"][0]["from"]["marks"][0]["field"], part(true).await, part(false).await), (&json!("part"), json!(true), json!(false)));
    assert_eq!((p["controls"][0]["from"]["new"].as_str(), kinds["kinds"].as_array().unwrap().iter().filter(|k| k["name"] == "Hats").count()), (Some("add-kind"), 1));
    turn(&one, "picture-review", false).await;
    assert_eq!((ask(&two, "save", save).await.status, two.ask("POST", "/screens/picture-review/sort/query", Some(json!({}))).await.status), (StatusCode::NOT_FOUND, StatusCode::NOT_FOUND));
}

/// A page to look through a list, change what is in it, and go over what was answered.
#[cfg(unix)]
#[tokio::test]
async fn what_was_answered_is_shown_and_can_be_changed() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    put(&a, "picture-review");
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    turn(&one, "picture-review", true).await;
    sql(&a, "UPDATE people SET can_edit=1 WHERE name='Two'");
    let p = page(&two, "picture-review/things", json!({})).await;
    assert_eq!((&p["main"][0]["block"], &p["main"][0]["now"], &p["main"][0]["from"]["edit"], &p["main"][1]["waits"]), (&json!("list"), &Value::Null, &json!("save-thing"), &json!(true)));
    let p = page(&two, "picture-review/things", json!({"values": {"thing": "kite", "order": "First first"}})).await;
    assert_eq!((&p["main"][0]["now"], &p["main"][1]["waits"], &p["main"][1]["with"], &p["main"][1]["order"]), (&json!("kite"), &json!(false), &json!({"choice": "kite"}), &json!({"value": "order", "of": ["Last first", "First first"], "now": "First first", "order": "first"})));
    // An app that knows neither says so, and one that can choose from a list isn't given a page to change it.
    assert_eq!(page(&two, "picture-review/things", json!({"draws": ["text", "pick"]})).await["main"].as_array().unwrap().iter().map(|b| b["block"].clone()).collect::<Vec<_>>(), ["text", "text"]);
    let ask = async |c: &Client<'_>, name: &str, input: Value| { let r = c.ask("POST", &format!("/plugins/picture-review/api/{name}"), Some(input)).await; assert_eq!(r.status, StatusCode::OK, "{name}"); r.json() };
    for (c, scenes) in [(&one, 1..=6), (&two, 1..=3)] { for n in scenes { ask(c, "save", json!({"request": format!("s{n}"), "kind": "toys", "scene": n, "at": 10.5, "says": {"kite": "yes", "red-ball": "no"}})).await; } }
    let given = async |c: &Client<'_>, more: Value| { let mut q = json!({"choice": "kite", "says": "yes"}); q.as_object_mut().unwrap().extend(more.as_object().unwrap().clone()); let r = ask(c, "given", q).await; (r["given"].as_array().unwrap().iter().map(|g| g["scene"].as_i64().unwrap()).collect::<Vec<_>>(), r["more"].clone()) };
    // Only their own, some at a time.
    assert_eq!(given(&two, json!({})).await, (vec![3, 2, 1], Value::Null));
    let (first, more) = given(&one, json!({"count": 4})).await;
    assert_eq!((first, given(&one, json!({"count": 4, "after": more})).await), (vec![6, 5, 4, 3], (vec![2, 1], Value::Null)));
    let r = ask(&two, "change", json!({"request": "c1", "choice": "kite", "scene": 2, "at": 10.5, "says": {"kite": "no"}, "revision": 1})).await;
    assert_eq!((&r["receipt"], &r["rating"]), (&json!("c1"), &json!({"says": {"kite": "no", "red-ball": "no"}, "revision": 2})));
    let r = ask(&two, "change", json!({"request": "c2", "choice": "kite", "scene": 3, "at": 10.5, "says": {}, "clear": ["kite"], "revision": 1})).await;
    assert_eq!(r["rating"]["says"], json!({"red-ball": "no"}));
    let counts = async || ask(&two, "things", json!({})).await["things"][0]["counts"].clone();
    assert_eq!((given(&two, json!({})).await.0, counts().await), (vec![1], json!({"yes": 1, "no": 1, "unsure": 0})));
    for r in ["c2", "c1"] { ask(&two, "undo", json!({"request": format!("u{r}"), "receipt": r})).await; }
    assert_eq!((given(&two, json!({"order": "first"})).await.0, counts().await), (vec![1, 2, 3], json!({"yes": 3, "no": 0, "unsure": 0})));
    // Its name and description, and away and back.
    ask(&two, "save-thing", json!({"request": "e", "choice": "kite", "name": "Kites", "about": "On a string", "revision": 0})).await;
    ask(&two, "retire-thing", json!({"request": "f", "choice": "red-ball", "away": true, "revision": 0})).await;
    let names = async |away: bool| ask(&two, "things", json!({"away": away})).await["things"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!((names(false).await, names(true).await.len()), (vec!["Kites".into(), "Red kite".into(), "Blue kite".into(), "Blue ball".into()], 5));
    // Two that a picture can't show at once: said of one, both have it.
    let apart = async || ask(&two, "things", json!({})).await["things"].as_array().unwrap().iter().filter(|t| t["apart"] != json!([])).map(|t| (t["choice"].clone(), t["apart"].clone())).collect::<Vec<_>>();
    ask(&two, "keep-apart", json!({"request": "g", "choice": "red-kite", "with": ["blue-kite"], "revision": 0})).await;
    assert_eq!(apart().await, vec![(json!("red-kite"), json!(["blue-kite"])), (json!("blue-kite"), json!(["red-kite"]))]);
    ask(&two, "keep-apart", json!({"request": "h", "choice": "blue-kite", "with": []})).await;
    assert_eq!(apart().await, vec![]);
    // Two become one, and two again.
    let pair = json!({"from": "red-ball", "into": "kite", "fromRevision": 1, "intoRevision": 1});
    assert_eq!(ask(&two, "preview-join", pair).await, json!({"moved": 0, "disagree": 3}));
}

/// It learns while someone's page asks for it, and people say what is in pictures without hearing what it thinks.
#[cfg(unix)]
#[tokio::test]
async fn a_plugin_learns_and_is_examined() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 30);
    put(&a, "picture-review");
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    turn(&one, "picture-review", true).await;
    let p = page(&one, "picture-review/exam", json!({})).await;
    assert_eq!((&p["shape"], &p["main"][0]["block"], &p["main"][0]["waits"]), (&json!("review"), &json!("exam"), &json!(true)));
    let p = page(&one, "picture-review/exam", json!({"values": {"kind": "toys"}})).await;
    assert_eq!((&p["main"][0]["waits"], &p["main"][0]["with"], &p["main"][0]["ask"]["draw"]), (&json!(false), &json!({"kind": "toys"}), &json!("exam")));
    assert_eq!(page(&one, "picture-review/exam", json!({"draws": ["text", "pick"]})).await["main"][0]["block"], "text");
    let ask = async |name: &str, input: Value| { let r = one.ask("POST", &format!("/plugins/picture-review/api/{name}"), Some(input)).await; assert_eq!(r.status, StatusCode::OK, "{name}"); r.json() };
    assert_eq!(ask("learn", json!({"request": "a", "kind": "toys"})).await["answers"]["short"], "both");
    for (n, says) in [(1, "yes"), (2, "no")] { ask("save", json!({"request": format!("s{n}"), "kind": "toys", "scene": n, "at": 10.5, "says": {"kite": says}})).await; }
    let run = ask("learn", json!({"request": "b", "kind": "toys"})).await;
    assert_eq!((&run["state"], ask("learn", json!({"request": "b", "kind": "toys"})).await["run"] == run["run"]), (&json!("sample"), true));
    for n in 0..5 { ask("learn-on", json!({"request": format!("g{n}"), "run": run["run"]})).await; }
    assert_eq!(ask("learned", json!({"kind": "toys"})).await["runs"][1]["state"], "ready");
    let round = ask("exam", json!({"request": "c", "run": run["run"]})).await["round"].clone();
    assert_eq!(ask("exam", json!({"request": "d", "run": run["run"]})).await["round"], round);
    // Nothing about what it thinks goes along.
    let next = ask("exam-next", json!({"round": round})).await;
    assert_eq!(next["items"][0], json!({"item": 1, "scene": 21, "at": 10.5}));
    for n in 1..=6 { for _ in 0..2 { assert_eq!(ask("exam-answer", json!({"request": format!("n{n}"), "round": round, "item": n, "answer": "yes"})).await["done"], n); } if n == 3 { assert_eq!(ask("exam-undo", json!({"request": "u", "round": round, "done": 3})).await["done"], 2); ask("exam-answer", json!({"request": "again", "round": round, "item": 3, "answer": "no"})).await; } }
    let r = ask("exam-result", json!({"round": round})).await;
    assert_eq!((&r["verdict"], &r["bands"][0]["yes"], &r["bands"][0]["no"]), (&json!("fail"), &json!(3), &json!(1)));
    // Two things that look alike, told apart by someone who isn't told why a picture is there.
    let run = &run["run"];
    let p = ask("compare", json!({"request": "p", "run": run, "peer": "red-ball", "signs": {"target": "A string", "peer": "It is round"}})).await;
    assert_eq!((&p["done"], &p["total"], &p["signs"]["target"]), (&json!(0), &json!(4), &json!("A string")));
    for n in 1..=4 { assert_eq!(ask("compare-answer", json!({"request": format!("q{n}"), "run": run, "item": n, "answer": "target"})).await["done"], n); if n == 2 { ask("compare-undo", json!({"request": "v", "run": run, "done": 2})).await; assert_eq!(ask("compare-next", json!({"run": run})).await["items"][0], json!({"item": 2, "scene": 12, "at": 10.5})); ask("compare-answer", json!({"request": "w", "run": run, "item": 2, "answer": "peer"})).await; } }
    let r = ask("compare-result", json!({"run": run})).await;
    assert_eq!((&r["groups"][0]["cells"], &r["groups"][1]["cells"]), (&json!([{"answer": "peer", "n": 1}, {"answer": "target", "n": 1}]), &json!([{"answer": "target", "n": 2}])));
    // A short round about two things that get mixed up.
    let p = ask("pairs", json!({"kind": "toys"})).await; assert_eq!((&p["round"], &p["peers"][0]["class"]), (&Value::Null, &json!("red-ball")));
    let p = ask("pair", json!({"request": "pa", "kind": "toys", "peer": "red-ball"})).await["round"].clone();
    for n in 1..=3 { ask("pair-answer", json!({"request": format!("pn{n}"), "round": p, "item": n, "answer": "neither"})).await; }
    assert_eq!(ask("pair-undo", json!({"request": "pu", "round": p, "done": 3})).await["state"], "open");
    assert_eq!(ask("pair-next", json!({"round": p})).await["items"], json!([{"item": 3, "scene": 17, "at": 10.5}]));
    ask("pair-answer", json!({"request": "pv", "round": p, "item": 3, "answer": "peer"})).await;
    assert_eq!(ask("pair-result", json!({"round": p})).await, json!({"target": 0, "peer": 1, "both": 0, "neither": 2, "unsure": 0})); assert_eq!(ask("pairs", json!({"kind": "toys"})).await["more"], true);
    // Someone who may not change things has no use for it.
    assert_eq!(two.ask("POST", "/plugins/picture-review/api/learned", Some(json!({"kind": "toys"}))).await.status, StatusCode::FORBIDDEN);
}

/// It suggests scenes for a tag. Who looks at them puts the tag on, as their own change, and can take it back.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_suggests_scenes_for_a_tag() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 40);
    put(&a, "picture-review");
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    turn(&one, "picture-review", true).await;
    let p = page(&one, "picture-review/find", json!({})).await;
    assert_eq!((&p["shape"], &p["main"][0]["block"], &p["main"][0]["waits"]), (&json!("review"), &json!("suggest"), &json!(true)));
    let p = page(&one, "picture-review/find", json!({"values": {"kind": "toys"}})).await;
    assert_eq!((&p["main"][0]["waits"], &p["main"][0]["with"], &p["main"][0]["ask"]["decide"]), (&json!(false), &json!({"kind": "toys"}), &json!("find-decide")));
    assert_eq!(page(&one, "picture-review/find", json!({"draws": ["text", "pick"]})).await["main"][0]["block"], "text");
    let ask = async |name: &str, input: Value| { let r = one.ask("POST", &format!("/plugins/picture-review/api/{name}"), Some(input)).await; assert_eq!(r.status, StatusCode::OK, "{name}"); r.json() };
    let f = ask("find", json!({"request": "a", "kind": "toys"})).await;
    let (find, tag) = (&f["find"], &f["tag"]);
    // It goes on without a page, and the Work page says what it is.
    let goes = async |c: &Client<'_>| c.ask("POST", "/screens/picture-review/find/learn", Some(json!({"run": find}))).await.status;
    assert_eq!((goes(&one).await, goes(&two).await), (StatusCode::OK, StatusCode::FORBIDDEN));
    assert_eq!(one.ask("GET", "/jobs", None).await.json()["waiting"][0]["by"]["task"], "suggestions");
    let b = a.clone();
    tokio::task::spawn_blocking(move || crate::work::finish_kind(&b, "learn")).await.unwrap();
    assert_eq!(ask("finds", json!({"kind": "toys"})).await["find"]["state"], "ready");
    let i = ask("find-next", json!({"find": find, "limit": 2})).await["items"][0].clone();
    // The tag goes beside those that are there, and whoever added it can take it back.
    let scene = format!("/scenes/{}", i["scene"]);
    let tags = async || one.ask("GET", &scene, None).await.json()["tags"].as_array().unwrap().iter().map(|t| t["id"].clone()).collect::<Vec<_>>();
    let other = if *tag == 2 { 3 } else { 2 };
    assert_eq!(one.ask("PATCH", &scene, Some(json!({"tags": [other]}))).await.status, StatusCode::OK);
    let add = async |c: &Client<'_>, all: Value| c.ask("PATCH", &scene, Some(json!({"add_tags": all}))).await;
    let done = add(&one, json!([tag])).await.json();
    let mut both = tags().await; both.sort_by_key(Value::as_i64);
    let mut want = vec![json!(other), tag.clone()]; want.sort_by_key(Value::as_i64);
    assert_eq!((both, add(&one, json!([tag])).await.json()["run"].clone()), (want, Value::Null));
    assert_eq!((add(&one, json!([999999])).await.status, add(&two, json!([tag])).await.status), (StatusCode::NOT_FOUND, StatusCode::FORBIDDEN));
    let said = ask("find-decide", json!({"request": "b", "find": find, "item": i["item"], "revision": i["revision"], "answer": "added"})).await;
    assert_eq!((&said["counts"]["added"], &said["counts"]["open"]), (&json!(1), &json!(4)));
    assert_eq!(one.ask("POST", &format!("/runs/{}/undo", done["run"]), Some(json!({}))).await.status, StatusCode::OK);
    assert_eq!(tags().await, vec![json!(other)]);
    assert_eq!(ask("find-undo", json!({"request": "c", "find": find, "item": i["item"], "revision": said["revision"]})).await["counts"]["open"], 5);
    // A second look at those that got it, and more once all were looked at.
    for n in 1..=5 { let i = ask("find-next", json!({"find": find, "limit": 1})).await["items"][0].clone(); ask("find-decide", json!({"request": format!("d{n}"), "find": find, "item": i["item"], "revision": i["revision"], "answer": if n < 3 { "added" } else { "rejected" }})).await; }
    assert_eq!(ask("find-added", json!({"find": find})).await["items"].as_array().unwrap().len(), 2);
    assert_eq!(ask("finds", json!({"kind": "toys"})).await["find"]["more"], true);
    let f = ask("find-more", json!({"request": "e", "find": find})).await;
    assert_eq!((&f["state"], &f["counts"]["open"], &f["counts"]["added"], &f["more"]), (&json!("check"), &json!(2), &json!(2), &json!(false)));
}

/// Learning goes on when nobody has the page open, as the person who began it, and is stopped by asking the plugin.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn learning_goes_on_without_a_page() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 30);
    put(&a, "picture-review");
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    turn(&one, "picture-review", true).await;
    let ask = async |name: &str, input: Value| { let r = one.ask("POST", &format!("/plugins/picture-review/api/{name}"), Some(input)).await; assert_eq!(r.status, StatusCode::OK, "{name}"); r.json() };
    for (n, says) in [(1, "yes"), (2, "no")] { ask("save", json!({"request": format!("s{n}"), "kind": "toys", "scene": n, "at": 10.5, "says": {"kite": says}})).await; }
    let goes = async |c: &Client<'_>, page: &str, b: Value| { let r = c.ask("POST", &format!("/screens/picture-review/{page}/learn"), Some(b)).await; (r.status, if r.status == StatusCode::OK { r.json()["paused"].clone() } else { Value::Null }) };
    let work = async || { let b = a.clone(); tokio::task::spawn_blocking(move || crate::work::finish_kind(&b, "learn")).await.unwrap() };
    let jobs = || a.db.read(|c| Ok(c.query_row("SELECT count(*),coalesce(max(state),''),coalesce(max(error),'') FROM jobs WHERE kind='learn'", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?)).unwrap();
    let run = ask("learn", json!({"request": "a", "kind": "toys"})).await["run"].clone();
    // Asked twice, it goes on once.
    for _ in 0..2 { assert_eq!(goes(&one, "exam", json!({"run": run})).await, (StatusCode::OK, json!(false))); }
    assert_eq!(jobs(), (1, "waiting".into(), String::new()));
    let r = one.ask("GET", "/jobs", None).await.json();
    assert_eq!((&r["waiting"][0]["kind"], &r["waiting"][0]["by"]["task"], &r["waiting"][0]["by"]["plugin"]), (&json!("learn"), &json!("learning"), &json!("picture-review")));
    work().await;
    assert_eq!((ask("learned", json!({"kind": "toys"})).await["runs"][0]["state"].clone(), jobs().0), (json!("ready"), 0));
    assert_eq!(goes(&one, "exam", json!({"run": run, "draw": true})).await.0, StatusCode::OK);
    work().await;
    assert_eq!((ask("learned", json!({"kind": "toys"})).await["rounds"][0]["state"].clone(), jobs().0), (json!("open"), 0));
    // One that was stopped ends too.
    let run = ask("learn", json!({"request": "b", "kind": "toys"})).await["run"].clone();
    ask("learn-stop", json!({"request": "c", "run": run})).await;
    goes(&one, "exam", json!({"run": run})).await;
    work().await;
    assert_eq!((ask("learned", json!({"kind": "toys"})).await["runs"][1]["state"].clone(), jobs().0), (json!("cancelled"), 0));
    // Only on a page with an exam, for someone who may ask its plugin, and while that is on.
    assert_eq!((goes(&one, "sort", json!({"run": 1})).await.0, goes(&one, "none", json!({"run": 1})).await.0, goes(&two, "exam", json!({"run": 1})).await.0), (StatusCode::NOT_FOUND, StatusCode::NOT_FOUND, StatusCode::FORBIDDEN));
    let run = ask("learn", json!({"request": "d", "kind": "toys"})).await["run"].clone();
    goes(&one, "exam", json!({"run": run})).await;
    turn(&one, "picture-review", false).await;
    work().await;
    let (n, state, error) = jobs();
    assert_eq!((n, state.as_str(), error.as_str()), (1, "waiting", "The plugin is off"));
}

/// What a page asks its plugin is checked when the plugin is found.
#[test]
fn a_review_that_its_plugin_cannot_answer_is_refused() {
    let t = tempfile::tempdir().unwrap();
    for f in std::fs::read_dir(fixture("picture-review")).unwrap().flatten() { std::fs::copy(f.path(), t.path().join(f.file_name())).unwrap(); }
    let m = plugins::parse_manifest(&std::fs::read_to_string(t.path().join("plugin.toml")).unwrap()).unwrap();
    let (page, api) = (std::fs::read_to_string(t.path().join("sort.json")).unwrap(), std::fs::read_to_string(t.path().join("api.json")).unwrap());
    let read = |p: &str, a: &str| { std::fs::write(t.path().join("sort.json"), p).unwrap(); std::fs::write(t.path().join("api.json"), a).unwrap(); crate::screens::read(t.path(), &m).map(|l| l.len()) };
    assert_eq!(read(&page, &api), Ok(5));
    let without = |r: &str, part: &str, f: &str| { let mut v: Value = serde_json::from_str(&api).unwrap(); v[r][part]["properties"].as_object_mut().unwrap().remove(f); if let Some(l) = v[r][part]["required"].as_array_mut() { l.retain(|x| x != f); } v.to_string() };
    for (p, a, why) in [(page.replace("\"save\": \"save\"", "\"save\": \"store\""), api.clone(), "no request store"), (page.clone(), without("save", "in", "says"), "save doesn't take says"), (page.clone(), without("next", "out", "items"), "next doesn't always give"), (page.clone(), without("link-kind", "in", "alone"), "link-kind doesn't take alone"), (page.clone(), without("mark-kind", "in", "part"), "mark-kind doesn't take part"), (page.replace("\"mark\": \"mark-kind\", ", ""), api.clone(), "needs mark"), (page.clone(), without("undo", "out", "tally"), "undo doesn't give tally"), (page.replace("\"note\": \"note\"", "\"note\": \"words\""), api.clone(), "doesn't give kinds[].words"), (page.replace("Only a part of something else", " "), api.clone(), "at most 4 marks"), (page.clone(), without("next", "in", "tags"), "next doesn't take tags"), (page.clone(), without("next", "out", "mode"), "mode"), (page.replace("\"any\": \"All scenes\", ", ""), api.clone(), "no name for any"),
        (page.clone(), without("skip", "out", "receipt"), "skip doesn't always give receipt"), (page.replace("\"with\": {\"kind\": \"$kind\"},", ""), api.clone(), "needs kind, which the page doesn't send"), (page.replace("{\"last\": \"$order\"}", "{\"most\": \"$order\"}"), api.clone(), "doesn't take most"), (page.replace("{\"last\": \"$order\"}", "{\"last\": \"$kind\"}"), api.clone(), "$kind isn't a choice"), (page.replace("add-kind", "skip"), api.clone(), "The request skip"), (page.replace("\"tag\": \"tag\"", "\"tag\": \"mark\""), api.clone(), "doesn't take mark"), (page.replace("\"tag\": \"tag\", ", ""), api.clone(), "says where its tag is"), (page.replace("\"parents\": \"parents\"", "\"parents\": \"above\""), api.clone(), "doesn't give kinds[].above"), (page.replace("\"list\": \"kinds\"", "\"list\": \"all\""), api.clone(), "kinds doesn't always give all[].id"),
        (page.replace("\"with\"", "\"key\": \"class\", \"with\""), api.clone(), "groups[].choices[].class"), (page.replace("\"review\",\n", "\"explore\",\n"), api.clone(), "of the shape review"), (page.replace("{\"kind\": \"$kind\"}", "{\"kind\": \"$other\"}"), api.clone(), "There is no value $other")] {
        let e = read(&p, &a).unwrap_err(); assert!(e.contains(why), "{why}: {e}");
    }
    // One order can be a short round, of one thing or another that it can't be together with.
    let with = |a: Value| { let mut p: Value = serde_json::from_str(&page).unwrap(); p["main"][0]["against"] = a; p.to_string() };
    let a = json!({"by": "last", "is": true, "ask": "things", "list": "things", "id": "choice", "name": "name", "field": "apart", "parents": "under", "tag": "tag", "draw": "round", "send": "against", "tags": "tags"});
    let edit = |f: &dyn Fn(&mut Value)| { let mut v: Value = serde_json::from_str(&api).unwrap(); f(if v["requests"].is_object() { &mut v["requests"] } else { &mut v }); v.to_string() };
    let full = |q: &mut Value| {
        q["round"] = json!({"summary": "One short round", "for": "editors", "reads": true, "in": {"type": "object", "required": ["kind", "against", "tags"], "properties": {"kind": {"type": "string", "maxLength": 64}, "against": {"type": "string", "maxLength": 64}, "tags": {"type": "array", "maxItems": 2, "items": {"type": "integer"}}}},
            "out": {"type": "object", "required": ["items"], "properties": {"items": {"type": "array", "maxItems": 12, "items": {"type": "object", "required": ["scene", "at"], "properties": {"scene": {"type": "integer", "format": "scene"}, "at": {"type": "number", "minimum": 0}}}}}}});
        let of = &mut q["things"]["out"]["properties"]["things"]["items"]["properties"]; of["under"] = json!({"type": "array", "maxItems": 9, "items": {"type": "string", "maxLength": 64}}); of["tag"] = json!({"type": "integer"});
    };
    let (has, short) = (edit(&full), edit(&|q| { full(q); q["round"]["in"]["properties"].as_object_mut().unwrap().remove("tags"); q["round"]["in"]["required"] = json!(["kind", "against"]); }));
    assert_eq!(read(&with(a.clone()), &has), Ok(5));
    let other = |k: &str, v: Value| { let mut b = a.clone(); b[k] = v; with(b) };
    for (p, api, why) in [(with(a.clone()), &api, "no request round"), (with(a.clone()), &short, "round doesn't take tags"), (other("by", json!("kind")), &has, "kind doesn't go with next"), (other("is", json!("odd")), &has, "none of the choices"), (other("send", json!("kind")), &has, "for the round only"), (other("field", json!("none")), &has, "things"), (other("ask", json!("halt")), &has, "no request halt")] {
        let e = read(&p, api).unwrap_err(); assert!(e.contains(why), "{why}: {e}");
    }
    // The same for a page of an exam.
    let exam = std::fs::read_to_string(t.path().join("exam.json")).unwrap();
    std::fs::write(t.path().join("sort.json"), &page).unwrap();
    let read_exam = |p: &str, a: &str| { std::fs::write(t.path().join("exam.json"), p).unwrap(); std::fs::write(t.path().join("api.json"), a).unwrap(); crate::screens::read(t.path(), &m).map(|l| l.len()) };
    for (p, a, why) in [(exam.clone(), without("exam-next", "out", "items"), "exam-next doesn't always give"), (exam.clone(), without("exam-answer", "in", "item"), "exam-answer doesn't take item"), (exam.clone(), without("learned", "out", "rounds"), "learned doesn't always give"), (exam.clone(), without("exam-result", "out", "verdict"), "exam-result doesn't always give"), (exam.clone(), without("compare-answer", "in", "answer"), "compare-answer doesn't take answer"), (exam.clone(), without("learned", "out", "runs"), "learned"),
        (exam.replace("\"learn-stop\"", "\"halt\""), api.clone(), "no request halt"), (exam.replace("\"key\": \"kind\", ", ""), api.clone(), "which with has as choice")] {
        let e = read_exam(&p, &a).unwrap_err(); assert!(e.contains(why), "{why}: {e}");
    }
    assert_eq!(read_exam(&exam, &api), Ok(5));
    // The same for a page with a list and answers.
    let things = std::fs::read_to_string(t.path().join("things.json")).unwrap();
    std::fs::write(t.path().join("sort.json"), &page).unwrap();
    let read = |p: &str, a: &str| { std::fs::write(t.path().join("things.json"), p).unwrap(); std::fs::write(t.path().join("api.json"), a).unwrap(); crate::screens::read(t.path(), &m).map(|l| l.len()) };
    let opens = |screen: &str, value: &str| things.replace("\"title\": \"Things\", ", &format!("\"title\": \"Things\", \"opens\": {{\"name\": \"Sort by it\", \"screen\": \"{screen}\", \"value\": \"{value}\"}}, "));
    assert_eq!((read(&things, &api), read(&opens("sort", "kind"), &api)), (Ok(5), Ok(5)));
    for (p, a, why) in [(things.clone(), without("change", "in", "clear"), "change doesn't take clear"), (things.clone(), without("given", "in", "order"), "given doesn't take order"), (things.clone(), without("given", "out", "given"), "given doesn't always give given[].scene"), (things.clone(), without("save-thing", "in", "about"), "save-thing doesn't take about"),
        (things.clone(), without("things", "in", "away"), "things doesn't take away"), (things.clone(), without("keep-apart", "in", "with"), "keep-apart doesn't take with"), (things.clone(), without("join-things", "in", "intoRevision"), "join-things doesn't take intoRevision"), (things.clone(), without("preview-join", "out", "moved"), "preview-join doesn't always give moved"), (things.replace("\"key\": \"choice\", ", "\"key\": \"thing\", "), api.clone(), "which with has as thing"),
        (things.replace("\"unsure\"]", "\"no\"]"), api.clone(), "different words"), (things.replace("\"order\": \"$order\"", "\"order\": \"$thing\""), api.clone(), "$thing isn't a choice"), (opens("elsewhere", "kind"), api.clone(), "no page elsewhere"), (opens("sort", "order"), api.clone(), "no page sort where order")] {
        let e = read(&p, &a).unwrap_err(); assert!(e.contains(why), "{why}: {e}");
    }
}
