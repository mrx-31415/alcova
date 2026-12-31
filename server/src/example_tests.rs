//! Pictures that show what a tag means: who sees them, and what becomes of them.
use crate::App;
use crate::tests::{Client, library};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn video(to: &Path, size: &str) {
    let ok = std::process::Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", &format!("testsrc2=s={size}:r=25:d=4"), "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"]).arg(to).status().unwrap();
    assert!(ok.success());
}
/// Scenes 1, 2 and 3 are for everyone, 5 only for the first person. Each has a video. Tag 1 is on 1 to 3, and tag 2 on 1.
fn setup(t: &Path) -> Arc<App> {
    let a = library(t, 5);
    for (f, s) in [("a/1x", "320x180"), ("a/2x", "320x240"), ("hidden/x/5x", "240x180")] { video(&t.join(f).with_extension("mp4"), s); }
    a.db.write(|c| Ok(c.execute_batch("INSERT OR IGNORE INTO scene_tags VALUES(1,1),(2,1),(3,1),(1,2); DELETE FROM collection_scenes")?)).unwrap();
    a.library_changed(&[1, 2, 3]).unwrap();
    a
}
fn png(shade: u8) -> Vec<u8> {
    let mut b = std::io::Cursor::new(vec![]);
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(64, 48, image::Rgb([shade, 9, 9]))).write_to(&mut b, image::ImageFormat::Png).unwrap();
    b.into_inner()
}
fn facts(v: &Value) -> Vec<(Value, Value, Value)> { v["examples"].as_array().unwrap().iter().map(|e| (e["scene"].clone(), e["seconds"].clone(), e["shows"].clone())).collect() }

#[tokio::test(flavor = "multi_thread")]
async fn an_example_is_seen_by_who_sees_its_scene() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let add = async |tag: i64, b: Value| one.ask("POST", &format!("/tags/{tag}/examples"), Some(b)).await;
    let r = add(1, json!({"scene": 1, "seconds": 2.0, "note": " On the left "})).await;
    assert_eq!((r.status.as_u16(), r.json()["examples"][0]["note"].clone()), (201, json!("On the left")), "{}", r.json());
    let hidden = add(1, json!({"scene": 5, "seconds": 1.0})).await.json();
    assert_eq!(facts(&hidden), [(json!(1), json!(2.0), json!(true)), (json!(5), json!(1.0), json!(true))]);
    let given = one.send("PUT", "/api/v1/tags/1/examples?shows=false", Some(png(1)), &[]).await.json();
    assert_eq!(facts(&given).last().unwrap(), &(Value::Null, Value::Null, json!(false)));

    // The other person sees two of the three, and only the pictures of those.
    let theirs = two.ask("GET", "/tags/1/examples", None).await.json();
    assert_eq!(facts(&theirs).iter().map(|f| f.0.clone()).collect::<Vec<_>>(), [json!(1), Value::Null]);
    for e in given["examples"].as_array().unwrap() {
        let url = format!("/pictures/{}?w=480", e["picture"].as_str().unwrap());
        assert_eq!(one.ask("GET", &url, None).await.status, 200);
        assert_eq!(two.ask("GET", &url, None).await.status, if e["scene"] == 5 { 404 } else { 200 });
    }
    assert_eq!(two.ask("GET", "/tags/11/examples", None).await.status, 404);
    assert_eq!(crate::examples::asked(&a, &who(&a, 2), json!({"tags": [1, 11, 999]})).unwrap(), json!({"tags": [{"id": 1, "examples": theirs["examples"]}]}));
    // Only someone who may edit changes them.
    assert_eq!(two.ask("POST", "/tags/1/examples", Some(json!({"scene": 1, "seconds": 1}))).await.status, 403);
    assert_eq!(two.ask("DELETE", &format!("/tag-examples/{}", theirs["examples"][0]["id"]), None).await.status, 403);

    for (tag, b, code) in [(999, json!({"scene": 1, "seconds": 1}), 404), (1, json!({"scene": 999, "seconds": 1}), 404), (1, json!({"scene": 1, "seconds": -1}), 400), (1, json!({"scene": 1, "seconds": 1, "note": "a\nb"}), 400), (1, json!({"scene": 3, "seconds": 1}), 400)] {
        assert_eq!(add(tag, b.clone()).await.status.as_u16(), code, "{tag} {b}");
    }
    assert_eq!(one.send("PUT", "/api/v1/tags/1/examples", Some(b"no picture".to_vec()), &[]).await.status, 400);
}
fn who(a: &App, id: i64) -> crate::auth::Who { a.db.read(|c| crate::auth::person(c, id, crate::auth::Scope::Read, None)).unwrap().unwrap() }

#[tokio::test(flavor = "multi_thread")]
async fn an_example_can_be_changed_taken_away_and_put_back() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let one = Client::signed_in(&a, "One").await;
    let first = one.ask("POST", "/tags/1/examples", Some(json!({"scene": 1, "seconds": 2.0, "note": "Left"}))).await.json();
    let url = format!("/tag-examples/{}", first["examples"][0]["id"]);
    // The same picture again is the same example, with what was said about it last.
    let again = one.ask("POST", "/tags/1/examples", Some(json!({"scene": 1, "seconds": 2.0, "shows": false}))).await.json();
    assert_eq!((again["examples"].as_array().unwrap().len(), &again["examples"][0]["shows"], &again["examples"][0]["note"]), (1, &json!(false), &json!("Left")));
    let e = one.ask("PATCH", &url, Some(json!({"shows": true, "note": ""}))).await.json();
    assert_eq!((&e["examples"][0]["shows"], &e["examples"][0]["note"]), (&json!(true), &Value::Null));
    assert_eq!(one.ask("DELETE", &url, None).await.json()["examples"], json!([]));
    assert_eq!(one.ask("PATCH", &url, Some(json!({"gone": false}))).await.json()["examples"], e["examples"]);
    // Nobody finds one that went long ago, and there is an end to how many a tag has.
    one.ask("DELETE", &url, None).await;
    a.db.write(|c| Ok(c.execute("UPDATE tag_examples SET gone_at=1", [])?)).unwrap();
    for i in 0..60 { assert_eq!(one.send("PUT", "/api/v1/tags/1/examples", Some(png(i)), &[]).await.status, 200, "{i}"); }
    assert_eq!(one.ask("PATCH", &url, Some(json!({"gone": false}))).await.status, 404);
    assert_eq!(one.send("PUT", "/api/v1/tags/1/examples", Some(png(99)), &[]).await.status, 400);
    let full = one.ask("GET", "/tags/1/examples", None).await.json();
    assert_eq!(full["examples"].as_array().unwrap().len(), 60);
    // Also not by putting one back.
    let last = format!("/tag-examples/{}", full["examples"][59]["id"]);
    one.ask("DELETE", &last, None).await;
    assert_eq!(one.send("PUT", "/api/v1/tags/1/examples", Some(png(99)), &[]).await.status, 200);
    assert_eq!(one.ask("PATCH", &last, Some(json!({"gone": false}))).await.status, 400);
}

#[tokio::test(flavor = "multi_thread")]
async fn examples_go_along_when_tags_or_scenes_are_merged_and_come_back() {
    let t = tempfile::tempdir().unwrap();
    let a = setup(t.path());
    let one = Client::signed_in(&a, "One").await;
    let of = async |tag: i64| facts(&one.ask("GET", &format!("/tags/{tag}/examples"), None).await.json());
    for (tag, scene, shows) in [(1, 1, true), (2, 1, false), (2, 2, true)] { assert_eq!(one.ask("POST", &format!("/tags/{tag}/examples"), Some(json!({"scene": scene, "seconds": 1.0, "shows": shows}))).await.status, 201); }
    let before = (of(1).await, of(2).await);
    let undo = async |run: &Value| assert_eq!(one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status, 200);

    let r = one.ask("POST", "/tags/merge", Some(json!({"into": 1, "tags": [2]}))).await.json();
    // The picture both had is there once, as the one that stays had it.
    assert_eq!(of(1).await, [(json!(1), json!(1.0), json!(true)), (json!(2), json!(1.0), json!(true))]);
    undo(&r["run"]).await;
    assert_eq!((of(1).await, of(2).await), before);

    let r = one.ask("DELETE", "/tags/2", None).await.json();
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM tag_examples", [], |r| r.get::<_, i64>(0))?)).unwrap(), 1);
    undo(&r["run"]).await;
    assert_eq!((of(1).await, of(2).await), before);

    let r = one.ask("POST", "/scenes/merge", Some(json!({"into": 1, "scenes": [2]}))).await.json();
    assert_eq!(of(2).await.iter().map(|e| e.0.clone()).collect::<Vec<_>>(), [json!(1), json!(1)]);
    undo(&r["run"]).await;
    assert_eq!((of(1).await, of(2).await), before);
}
