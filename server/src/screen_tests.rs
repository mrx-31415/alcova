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
