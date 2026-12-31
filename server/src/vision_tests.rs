//! Asking a vision model: the same fake plugin program as in `plugin_tests`, playing one that knows colours.
use crate::plugin_tests::{claim, failures, install, new_worker, run};
use crate::tests::{Client, library};
use crate::visual_tests::place;
use crate::{App, vision};
use axum::http::StatusCode;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// The plugin's part. A question is the name of a colour.
pub(crate) fn plays(input: &Value, settings: &Value) -> Result<Value, String> {
    let names: Vec<&str> = input["pictures"].as_array().unwrap().iter().map(|p| p.as_str().unwrap()).collect();
    let keys: Vec<&String> = input.as_object().unwrap().keys().filter(|k| !names.contains(&k.as_str()) && *k != "groups").collect();
    let groups: Vec<Vec<&str>> = match input["groups"].as_array() { Some(g) => g.iter().map(|g| g.as_array().unwrap().iter().map(|p| p.as_str().unwrap()).collect()).collect(), None => vec![names.clone()] };
    if groups.concat() != names { return Err("groups that aren't the pictures".into()) }
    let sure = input["scores"] == true;
    if keys != ["kind", "out", "pictures", "question", "scores", "store"].iter().filter(|k| sure || **k != "scores").collect::<Vec<_>>() { return Err(format!("unexpected input {keys:?}")) }
    let mut answers = vec![];
    for g in groups { for n in g {
        let p = image::open(input[n].as_str().unwrap()).map_err(|e| e.to_string())?.to_rgb8();
        let c = p.get_pixel(p.width() / 2, p.height() / 2).0.map(|x| x > 128);
        let is = match c { [true, false, false] => "red", [false, true, false] => "lime", [false, false, true] => "blue", [true, true, false] => "yellow", _ => "other" };
        let says = if settings["mode"] == "doubts" { "unsure" } else if input["question"] == is { "yes" } else { "no" };
        answers.push(json!({"picture": n, "says": says}));
        if sure && settings["mode"] != "old" { answers.last_mut().unwrap()["score"] = json!(if says == "yes" { 3.5 } else { -2.0 }); } else if says == "yes" { break }
    } }
    match settings["mode"].as_str().unwrap_or_default() {
        "fails" => return Err("no memory left".into()),
        "short" => { answers.truncate(1); answers[0]["says"] = json!("no"); }
        "mixed" => answers[0]["picture"] = json!("picture-9"),
        _ => {}
    }
    Ok(json!({"answers": answers}))
}

const MANIFEST: &str = "manifest = 1\nid = \"model\"\nname = \"Fake model\"\nversion = \"1.0.0\"\nprotocol = 1\ncommand = \"fake\"\nadds = [\"picture-answers\"]\nreads = [\"scene.pictures\"]\n[settings]\nmode = \"\"\n";
/// Scene 1 is red, lime and blue, 3 is blue, yellow and red, and 5 is red in a library the second person doesn't see.
async fn setup(t: &Path) -> Arc<App> {
    let a = library(t, 5);
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM jobs")?)).unwrap();
    place(&a, 1, "320x180", &["red", "lime", "blue"]);
    place(&a, 3, "320x180", &["blue", "yellow", "red"]);
    place(&a, 5, "320x180", &["red", "red", "red"]);
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM jobs")?)).unwrap();
    install(&a, "model", MANIFEST);
    // Who asks, which needs nobody's word here: only what it may read counts.
    crate::plugin_api_tests::played(&a);
    let r = Client::signed_in(&a, "One").await.ask("PUT", "/plugins/played", Some(json!({"on": true}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    a
}
async fn on(c: &Client<'_>, change: Value) { let r = c.ask("PUT", "/plugins/model", Some(change)).await; assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body)); }
fn ask(a: &App, person: i64, question: &str, scenes: &[i64]) -> Value { asks(a, person, json!({"question": question, "scenes": scenes.iter().map(|s| json!({"scene": s, "at": [5.0, 15.0, 25.0]})).collect::<Vec<_>>()})).unwrap() }
fn asks(a: &App, person: i64, input: Value) -> Result<Value, String> {
    let who = a.db.read(|c| crate::auth::person(c, person, crate::auth::Scope::Read, None)).unwrap().unwrap();
    let mut r = vision::asked(a, &who, "played", a.vision.turn(), input);
    // Which model it was is looked at in a test of its own.
    if let Ok(v) = &mut r && let Some(o) = v.as_object_mut() { o.remove("model"); }
    r.map_err(|e| e.downcast_ref::<crate::problem::Problem>().map_or(e.to_string(), |p| p.code.to_string()))
}
fn jobs(a: &App) -> Vec<(i64, String)> { a.db.read(|c| Ok(c.prepare("SELECT item,json_extract(options,'$.question') FROM jobs WHERE kind='plugin' ORDER BY id")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)).unwrap() }
fn states(v: &Value) -> Vec<&str> { v["scenes"].as_array().unwrap().iter().map(|s| s["state"].as_str().unwrap()).collect() }
fn left_over(a: &App) -> usize { std::fs::read_dir(a.data.join("plugins/model/work/pictures")).map_or(0, |d| d.count()) }

#[tokio::test]
async fn a_model_looks_at_pictures_once_and_only_while_someone_waits() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    assert!(asks(&a, 1, json!({"question": "red", "scenes": [{"scene": 1, "at": [5]}]})).unwrap_err().contains("no_model"));
    on(&one, json!({"on": true})).await;
    // At once what is known, and the rest when it was looked at. The first yes will do.
    let r = ask(&a, 1, "red", &[3, 1]);
    assert_eq!(r, json!({"scenes": [{"scene": 3, "state": "waiting"}, {"scene": 1, "state": "waiting"}], "left": 2, "moving": true}));
    assert!(a.vision.busy());
    assert_eq!(ask(&a, 1, "red", &[3, 1])["left"], 2);
    assert_eq!(jobs(&a).len(), 2);
    run(&a);
    assert_eq!(ask(&a, 1, "red", &[3, 1]), json!({"scenes": [{"scene": 3, "state": "yes", "at": 25.0}, {"scene": 1, "state": "yes", "at": 5.0}], "left": 0, "moving": true}));
    assert!(jobs(&a).is_empty() && !a.vision.busy() && left_over(&a) == 0);
    // The time comes back as it was asked, also with more digits than matter.
    let exact = 5.123456789012;
    let q = json!({"question": "red", "scenes": [{"scene": 1, "at": [exact]}]});
    asks(&a, 1, q.clone()).unwrap(); run(&a);
    assert_eq!(asks(&a, 1, q).unwrap()["scenes"][0]["at"], exact);
    ask(&a, 1, "yellow", &[1, 3]); run(&a);
    assert_eq!(states(&ask(&a, 1, "yellow", &[1, 3])), ["no", "yes"]);
    // What the second person can't see looks like a scene without a video, and nothing is looked at.
    assert_eq!(states(&ask(&a, 2, "red", &[1, 5, 999])), ["yes", "failed", "failed"]);
    assert_eq!(states(&asks(&a, 1, json!({"question": "red", "scenes": [{"scene": 1, "at": [500]}]})).unwrap()), ["failed"]);
    assert!(jobs(&a).is_empty());
    // The last question is all someone wants. Another person's stays.
    ask(&a, 1, "blue", &[1, 3]); ask(&a, 2, "blue", &[3]); ask(&a, 1, "lime", &[1]);
    assert_eq!(jobs(&a), [(3, "blue".into()), (1, "lime".into())]);
    assert_eq!(asks(&a, 1, json!({"scenes": []})).unwrap()["left"], 0);
    assert_eq!(jobs(&a), [(3, "blue".into())]);
    // Nobody asked for a minute: it isn't looked at, and goes.
    a.vision.a_minute_later();
    assert!(!a.vision.busy());
    vision::tidy(&a, true).unwrap();
    assert!(jobs(&a).is_empty());
    // Other settings may be another model, and a changed video is another video.
    on(&one, json!({"settings": {"mode": "doubts"}})).await;
    assert_eq!(states(&ask(&a, 1, "red", &[1])), ["waiting"]); run(&a);
    assert_eq!(states(&ask(&a, 1, "red", &[1])), ["unsure"]);
    on(&one, json!({"settings": {"mode": ""}})).await;
    assert_eq!(states(&ask(&a, 1, "red", &[1])), ["yes"]);
    place(&a, 1, "320x180", &["blue", "blue", "blue"]);
    ask(&a, 1, "red", &[1]); run(&a);
    assert_eq!(states(&ask(&a, 1, "red", &[1])), ["no"]);
    for bad in [json!({"question": " ", "scenes": [{"scene": 1, "at": [1]}]}), json!({"question": "red", "scenes": [{"scene": 1, "at": []}]}), json!({"question": "red", "scenes": [{"scene": 1, "at": [1, 2, 3, 4]}]}),
        json!({"question": "red", "scenes": [{"scene": 1, "at": [-1]}]}), json!({"question": "red", "scenes": [{"scene": 1, "at": [1]}, {"scene": 1, "at": [2]}]}), json!({"question": "red", "scenes": [{"scene": 1, "at": [1]}], "model": "x"})] {
        assert!(asks(&a, 1, bad.clone()).unwrap_err().contains("invalid"), "{bad}");
    }
}

#[tokio::test]
async fn what_a_model_gets_wrong_is_said_and_not_tried_again_at_once() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    on(&one, json!({"on": true})).await;
    for mode in ["fails", "short", "mixed"] {
        on(&one, json!({"settings": {"mode": mode}})).await;
        assert_eq!(states(&ask(&a, 1, "blue", &[1])), ["waiting"], "{mode}");
        run(&a);
        let r = ask(&a, 1, "blue", &[1]);
        assert_eq!((states(&r), &r["left"]), (vec!["failed"], &json!(0)), "{mode}");
        // Nothing for someone to clear away by hand.
        assert!(failures(&a).is_empty() && jobs(&a).is_empty());
    }
    // Put right, it is asked again without waiting.
    on(&one, json!({"settings": {"mode": ""}})).await;
    ask(&a, 1, "blue", &[1]); run(&a);
    assert_eq!(states(&ask(&a, 1, "blue", &[1])), ["yes"]);
}

/// Whoever wants to draw the line somewhere else hears how sure it was, also of what comes after a yes.
#[tokio::test]
async fn how_sure_it_is_comes_along_when_that_is_asked() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    on(&one, json!({"on": true})).await;
    let sure = |question: &str| asks(&a, 1, json!({"question": question, "scores": true, "scenes": [{"scene": 1, "at": [5, 15, 25]}]})).unwrap()["scenes"][0].clone();
    assert_eq!(sure("red"), json!({"scene": 1, "state": "waiting"}));
    run(&a);
    assert_eq!(sure("red"), json!({"scene": 1, "state": "yes", "at": 5.0, "scores": [3.5, -2.0, -2.0]}));
    sure("yellow"); run(&a);
    assert_eq!(sure("yellow"), json!({"scene": 1, "state": "no", "scores": [-2.0, -2.0, -2.0]}));
    // Which model said so: the same for every question, and another one with other settings.
    let model = |question: &str| { let who = a.db.read(|c| crate::auth::person(c, 1, crate::auth::Scope::Read, None)).unwrap().unwrap(); vision::asked(&a, &who, "played", a.vision.turn(), json!({"question": question, "scenes": [{"scene": 1, "at": [5]}]})).unwrap()["model"].as_str().unwrap().to_string() };
    let before = model("red");
    assert!(before.len() == 16 && before == model("blue"));
    asks(&a, 1, json!({"scenes": []})).unwrap();
    // Without asking for it nothing is different.
    assert_eq!(ask(&a, 1, "red", &[1])["scenes"][0], json!({"scene": 1, "state": "yes", "at": 5.0}));
    // One that knows nothing of it stops at the first yes, and that is an answer too.
    on(&one, json!({"settings": {"mode": "old"}})).await;
    assert_ne!(model("red"), before);
    asks(&a, 1, json!({"scenes": []})).unwrap();
    sure("lime"); run(&a);
    assert_eq!(sure("lime"), json!({"scene": 1, "state": "yes", "at": 15.0, "scores": [null, null, null]}));
}

/// A worker machine gets the pictures and never the video, and before any work that can wait.
#[tokio::test]
async fn a_worker_machine_answers_before_it_goes_on_indexing() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    install(&a, "eyes", &crate::visual_tests::manifest("eyes", 'a'));
    on(&one, json!({"on": true, "place": "away"})).await;
    assert_eq!(one.ask("PUT", "/plugins/eyes", Some(json!({"on": true, "place": "away"}))).await.status, StatusCode::OK);
    let key = new_worker(&one, "model", "Box").await;
    let box_id = one.ask("GET", "/workers", None).await.json()[0]["id"].clone();
    assert_eq!(one.ask("PUT", "/plugins/eyes", Some(json!({"workers": [box_id]}))).await.status, StatusCode::OK);
    a.db.write(|c| crate::work::add(c, &crate::work::NewJob { kind: "plugin", item: 1, options: { let mut o = crate::visual::options("eyes", 10, false); o["copy"] = json!(true); o }, priority: 3, delay_s: 0 })).unwrap();
    ask(&a, 1, "red", &[3]);
    let w = Client::new(&a);
    let job = claim(&w, &key).await;
    assert_eq!((&job["plugin"], &job["input"]["question"], &job["input"]["pictures"]), (&json!("model"), &json!("red"), &json!(["picture-0", "picture-1", "picture-2"])));
    let files = job["files"].as_object().unwrap();
    assert_eq!(files.keys().collect::<Vec<_>>(), ["picture-0", "picture-1", "picture-2"]);
    let r = w.as_worker(&key, "GET", files["picture-2"]["url"].as_str().unwrap().trim_start_matches("/api/v1"), None).await;
    assert!(r.status == StatusCode::OK && r.body.starts_with(&[0xff, 0xd8]));
    // Indexing waits as long as someone does.
    let held = json!({"holding": [job["lease"]]}).to_string().into_bytes();
    assert_eq!(w.as_worker(&key, "POST", "/work/claim", Some(held)).await.status, StatusCode::NO_CONTENT);
    let answers = json!({"answers": [{"picture": "picture-0", "says": "no"}, {"picture": "picture-1", "says": "no"}, {"picture": "picture-2", "says": "yes"}]});
    let r = w.as_worker(&key, "POST", &format!("/work/{}/result", job["lease"].as_str().unwrap()), Some(answers.to_string().into_bytes())).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(ask(&a, 1, "red", &[3]), json!({"scenes": [{"scene": 3, "state": "yes", "at": 25.0}], "left": 0, "moving": true}));
    assert_eq!(left_over(&a), 0);
    assert_eq!(claim(&w, &key).await["plugin"], "eyes");
}

/// What an older question, a changed right or a machine that is off must not do.
#[tokio::test]
async fn only_the_last_question_counts_and_only_for_who_may_see_it() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    on(&one, json!({"on": true, "place": "away"})).await;
    let key = new_worker(&one, "model", "Box").await;
    let w = Client::new(&a);
    // An older question that is finished after a stop doesn't bring it back.
    let who = a.db.read(|c| crate::auth::person(c, 1, crate::auth::Scope::Read, None)).unwrap().unwrap();
    let old = a.vision.turn();
    asks(&a, 1, json!({"scenes": []})).unwrap();
    vision::asked(&a, &who, "played", old, json!({"question": "red", "scenes": [{"scene": 1, "at": [5]}]})).unwrap();
    assert!(jobs(&a).is_empty() && !a.vision.busy());
    // Two questions about the same picture: one that is done leaves the other its files.
    let q = |s: &str| json!({"question": s, "scenes": [{"scene": 1, "at": [5]}]});
    asks(&a, 1, q("red")).unwrap(); asks(&a, 2, q("blue")).unwrap();
    let hold = |l: Vec<Value>| Some(json!({"holding": l}).to_string().into_bytes());
    let first = claim(&w, &key).await;
    let second = w.as_worker(&key, "POST", "/work/claim", hold(vec![first["lease"].clone()])).await.json();
    assert!(first["files"]["picture-0"]["hash"] == second["files"]["picture-0"]["hash"] && first["input"]["question"] != second["input"]["question"]);
    let done = async |j: &Value| w.as_worker(&key, "POST", &format!("/work/{}/result", j["lease"].as_str().unwrap()), Some(json!({"answers": [{"picture": "picture-0", "says": "no"}]}).to_string().into_bytes())).await.status;
    assert_eq!(done(&first).await, StatusCode::NO_CONTENT);
    assert_eq!(w.as_worker(&key, "GET", second["files"]["picture-0"]["url"].as_str().unwrap().trim_start_matches("/api/v1"), None).await.status, StatusCode::OK);
    assert_eq!(done(&second).await, StatusCode::NO_CONTENT);
    assert_eq!(left_over(&a), 0);
    // Someone who doesn't see the scene any more, or a plugin that may not ask any more: nobody looks at it.
    asks(&a, 2, q("lime")).unwrap();
    let before: String = a.db.read(|c| Ok(c.query_row("SELECT granted FROM plugins WHERE id='played'", [], |r| r.get(0))?)).unwrap();
    a.db.write(|c| Ok(c.execute("UPDATE plugins SET granted='{\"reads\":[],\"adds\":[]}' WHERE id='played'", [])?)).unwrap();
    assert_eq!(claim(&w, &key).await, Value::Null);
    a.db.write(|c| Ok(c.execute("UPDATE plugins SET granted=?1 WHERE id='played'", [before])?)).unwrap();
    // Another video by the time it is looked at.
    asks(&a, 1, q("lime")).unwrap();
    place(&a, 1, "320x180", &["lime"]);
    a.db.write(|c| Ok(c.execute("DELETE FROM jobs WHERE json_extract(options,'$.kind') IS NOT 'picture-answers'", [])?)).unwrap();
    assert_eq!(claim(&w, &key).await, Value::Null);
    // A machine that is off holds up nothing else for long, and whoever waits hears that nothing happens.
    asks(&a, 1, q("lime")).unwrap();
    assert!(a.vision.busy());
    a.vision.nothing_happened();
    assert!(!a.vision.busy());
    assert_eq!(asks(&a, 1, q("lime")).unwrap()["moving"], false);
    // One that failed isn't queued again by someone else's question.
    a.db.write(|c| Ok(c.execute("UPDATE jobs SET state='failed',attempts=3 WHERE kind='plugin'", [])?)).unwrap();
    ask(&a, 2, "red", &[3]);
    assert_eq!(jobs(&a), [(3, "red".into())]);
    assert_eq!(states(&asks(&a, 1, q("lime")).unwrap()), ["failed"]);
}

/// A long list for later shares jobs, stays beside what someone waits for, and is no reason for anything else to wait.
#[tokio::test]
async fn a_list_for_later_shares_jobs_and_goes_last() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    on(&one, json!({"on": true})).await;
    let later = |person: i64, question: &str, scores: bool| asks(&a, person, json!({"question": question, "background": true, "scores": scores, "scenes": [{"scene": 1, "at": [5, 15, 25]}, {"scene": 3, "at": [5, 15, 25]}, {"scene": 5, "at": [5]}]})).unwrap();
    let priorities = || -> Vec<i64> { a.db.read(|c| Ok(c.prepare("SELECT priority FROM jobs WHERE kind='plugin' ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)).unwrap() };
    let r = later(1, "red", false);
    assert_eq!((states(&r), &r["left"]), (vec!["waiting"; 3], &json!(3)));
    assert!(!a.vision.busy());
    // One job for all three. What someone waits for is another, before it, and doesn't take its place, nor does stopping that.
    ask(&a, 1, "blue", &[3]);
    assert_eq!((priorities(), a.vision.busy()), (vec![1, 90], true));
    asks(&a, 1, json!({"scenes": []})).unwrap();
    assert_eq!(priorities(), [1]);
    run(&a);
    // A first yes ends only its own scene.
    let r = later(1, "red", false);
    assert_eq!((states(&r), &r["left"]), (vec!["yes"; 3], &json!(0)));
    assert_eq!((&r["scenes"][0]["at"], &r["scenes"][1]["at"], left_over(&a)), (&json!(5.0), &json!(25.0), 0));
    later(1, "yellow", true); run(&a);
    let r = later(1, "yellow", true);
    assert_eq!(r["scenes"][1], json!({"scene": 3, "state": "yes", "at": 15.0, "scores": [-2.0, 3.5, -2.0]}));
    assert_eq!(states(&r), ["no", "yes", "no"]);
    // Who doesn't see a scene doesn't have it looked at.
    let r = later(2, "lime", false);
    assert_eq!((states(&r), &r["left"]), (vec!["waiting", "waiting", "failed"], &json!(2)));
    asks(&a, 2, json!({"scenes": [], "background": true})).unwrap();
    assert!(jobs(&a).is_empty());
    // A video that is broken fails alone, and what is known already isn't looked at again.
    ask(&a, 1, "lime", &[3]); run(&a);
    let path: String = a.db.read(|c| Ok(crate::found::video(c, 5)?.unwrap().path().to_str().unwrap().to_string())).unwrap();
    std::fs::write(&path, b"nothing").unwrap();
    later(1, "lime", false); run(&a);
    let r = later(1, "lime", false);
    assert_eq!((states(&r), &r["left"]), (vec!["yes", "no", "failed"], &json!(0)));
    assert!(jobs(&a).is_empty() && failures(&a).is_empty() && left_over(&a) == 0);
    // Answers that don't fit are nobody's.
    for mode in ["short", "mixed", "fails"] {
        on(&one, json!({"settings": {"mode": mode}})).await;
        later(1, "blue", false); run(&a);
        assert_eq!(states(&later(1, "blue", false)), ["failed"; 3], "{mode}");
    }
    // More than fit in one job, and more than may be asked.
    on(&one, json!({"settings": {"mode": ""}})).await;
    let many = |n: usize| json!({"question": "red", "background": n > 0, "scenes": (0..n).map(|i| json!({"scene": 1000 + i, "at": [1]})).collect::<Vec<_>>()});
    assert_eq!(asks(&a, 1, many(500)).unwrap()["left"], 0);
    assert!(asks(&a, 1, many(501)).unwrap_err().contains("invalid"));
}

/// While someone plays a video or waits for an answer, a machine isn't given what is for later.
#[tokio::test]
async fn a_worker_machine_looks_for_later_only_when_nobody_waits() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path()).await;
    let one = Client::signed_in(&a, "One").await;
    on(&one, json!({"on": true, "place": "away"})).await;
    let key = new_worker(&one, "model", "Box").await;
    asks(&a, 1, json!({"question": "red", "background": true, "scenes": [{"scene": 1, "at": [5]}, {"scene": 3, "at": [5, 25]}]})).unwrap();
    ask(&a, 1, "blue", &[3]);
    let w = Client::new(&a);
    let first = claim(&w, &key).await;
    assert_eq!((&first["input"]["question"], &first["input"]["groups"]), (&json!("blue"), &Value::Null));
    let held = json!({"holding": [first["lease"]]}).to_string().into_bytes();
    assert_eq!(w.as_worker(&key, "POST", "/work/claim", Some(held)).await.status, StatusCode::NO_CONTENT);
    let send = async |j: &Value, says: Value| w.as_worker(&key, "POST", &format!("/work/{}/result", j["lease"].as_str().unwrap()), Some(json!({"answers": says}).to_string().into_bytes())).await.status;
    assert_eq!(send(&first, json!([{"picture": "picture-0", "says": "yes"}])).await, StatusCode::NO_CONTENT);
    let next = claim(&w, &key).await;
    assert_eq!((&next["input"]["groups"], &next["input"]["pictures"]), (&json!([["picture-0"], ["picture-1", "picture-2"]]), &json!(["picture-0", "picture-1", "picture-2"])));
    assert_eq!(send(&next, json!([{"picture": "picture-0", "says": "yes"}, {"picture": "picture-1", "says": "yes"}])).await, StatusCode::NO_CONTENT);
    assert_eq!(states(&ask(&a, 1, "red", &[1])), ["yes"]);
}
