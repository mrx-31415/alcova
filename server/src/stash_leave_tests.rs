//! Moving for good from a connected Stash, `fixtures/stash_fake.py`: what was shown from Stash's folder is copied, the
//! connection ends only after that, and the same Stash can be connected again.
use crate::stash_copy_tests::{copy, fake, fresh, stash_with_everything};
use crate::tests::Client;
use crate::{App, db, scenes, serve, work};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const HASH: &str = "0123456789abcdef";
/// A copied Stash whose `generated` folder has a preview, a timeline, and the picture and clip of one moment.
async fn connected(dir: &Path, connect: Value) -> (Arc<App>, PathBuf) {
    let g = dir.join("generated");
    for (d, f) in [("screenshots", format!("{HASH}.mp4")), ("vtt", format!("{HASH}_sprite.jpg")), (&*format!("markers/{HASH}"), "3.jpg".into()), (&*format!("markers/{HASH}"), "3.mp4".into())] {
        std::fs::create_dir_all(g.join(d)).unwrap();
        std::fs::write(g.join(d).join(&f), format!("{d}/{f}")).unwrap();
    }
    drop(fresh(&dir.join("app")));
    let a = App::open(&dir.join("app"), serve::Config { stash_generated: Some(g.clone()), ..Default::default() }, false).unwrap();
    copy(&a, connect, &dir.join("videos")).await;
    a.db.write(|c| Ok(c.execute_batch(&format!("DELETE FROM fingerprints WHERE type='oshash'; INSERT INTO fingerprints SELECT file_id,'oshash','{HASH}' FROM scenes WHERE file_id IS NOT NULL;
        UPDATE markers SET seconds=3 WHERE scene_id IN (SELECT id FROM scenes WHERE file_id IS NOT NULL)"))?)).unwrap();
    (a, g)
}
fn shown(a: &App) -> Vec<PathBuf> {
    let (picture, clip) = crate::moments::files(a, HASH, 3.0);
    [scenes::preview_file(a, HASH), scenes::sprite_file(a, HASH), picture, clip].into_iter().flatten().collect()
}
async fn leave(a: &Arc<App>, one: &Client<'_>, files: bool) -> Value { leave_with(a, one, json!({"files": files, "clips": "copy"})).await }
async fn leave_with(a: &Arc<App>, one: &Client<'_>, b: Value) -> Value {
    let r = one.ask("POST", "/stash/leave", Some(b)).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    work::finish_kind(a, "stash");
    one.ask("GET", "/stash", None).await.json()
}
fn one_value(a: &App, sql: &str) -> i64 { a.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap() }

#[tokio::test(flavor = "multi_thread")]
async fn moving_for_good_copies_what_stash_made_ends_the_connection_and_can_be_connected_again() {
    let t = tempfile::tempdir().unwrap();
    let o = stash_with_everything(t.path());
    let f = fake(&o.database, o.pictures.as_deref(), "made-up-key");
    let connect = json!({"address": f.at, "key": "made-up-key"});
    let (a, g) = connected(t.path(), connect.clone()).await;
    scenes::list_made(&a);
    let one = Client::signed_in(&a, "One").await;
    let (before, links) = (shown(&a), one_value(&a, "SELECT count(*) FROM stash_links"));
    assert!(before.len() == 4 && before.iter().all(|p| p.starts_with(&g)), "{before:?}");
    let look = one.ask("GET", "/stash/leave", None).await.json();
    let bytes: u64 = before.iter().map(|p| p.metadata().unwrap().len()).sum();
    assert_eq!((&look["files"], &look["bytes"]), (&json!(4), &json!(bytes)), "{look}");
    assert_eq!((&look["clips"], &look["clip_bytes"], look["new_clip_bytes"].as_u64().unwrap() > 0), (&json!(1), &json!(before[3].metadata().unwrap().len()), true), "{look}");

    let words: Vec<Vec<u8>> = before.iter().map(|p| std::fs::read(p).unwrap()).collect();
    let s = leave(&a, &one, true).await;
    assert_eq!((&s["left"]["files"], &s["left"]["skipped"], &s["has_key"], &s["sync"], &s["leaving"]), (&json!(4), &json!(0), &json!(false), &Value::Null, &Value::Null), "{s}");
    assert_eq!(before.iter().map(|p| std::fs::read(p).unwrap()).collect::<Vec<_>>(), words, "Stash's folder is only read");
    std::fs::remove_dir_all(&g).unwrap();
    let after = shown(&a);
    assert!(after.iter().all(|p| p.starts_with(&a.data)), "{after:?}");
    assert_eq!(after.iter().map(|p| std::fs::read(p).unwrap()).collect::<Vec<_>>(), words);

    // Nothing goes on by itself, also after a restart, and nothing can be asked of Stash.
    crate::stash_sync::resume(&a).unwrap();
    assert_eq!(one_value(&a, "SELECT count(*) FROM jobs WHERE kind='stash'"), 0);
    for (how, at, body) in [("POST", "/stash/sync", None), ("GET", "/stash/choices", None), ("GET", "/stash/leave", None), ("PUT", "/stash/send", Some(json!({"on": true})))] { assert_eq!(one.ask(how, at, body).await.status, 404, "{at}"); }
    assert_eq!(one.ask("POST", "/stash/preview", Some(json!({}))).await.status, 400);
    assert_eq!(one_value(&a, "SELECT count(*) FROM stash_links"), links, "what each thing is called in Stash is kept");

    // The same Stash again: it knows what is what, and waits for someone to turn syncing on.
    rusqlite::Connection::open(&o.database).unwrap().execute_batch("UPDATE tags SET name='Kept' WHERE id=1").unwrap();
    let s = one.ask("PUT", "/stash", Some(connect)).await.json();
    assert_eq!((&s["left"], &s["sync"]["on"], &s["sync"]["next_at"]), (&Value::Null, &json!(false), &Value::Null), "{s}");
    assert_eq!(one.ask("POST", "/stash/sync", None).await.status, 200);
    work::finish_kind(&a, "stash");
    let s = one.ask("GET", "/stash", None).await.json();
    assert_eq!((&s["sync"]["last"]["ok"], &s["sync"]["last"]["synced"]["updated"]), (&json!(true), &json!(1)), "{s}");

    // Moved for good and the copy undone: connecting again starts like the first time.
    let s = leave(&a, &one, false).await;
    assert_eq!(s["left"]["files"], 0);
    assert_eq!(one.ask("POST", &format!("/runs/{}/undo", s["copied"]), Some(json!({}))).await.status, 200);
    let s = one.ask("PUT", "/stash", Some(json!({"address": f.at, "key": "made-up-key"}))).await.json();
    assert_eq!((&s["left"], &s["copied"]), (&Value::Null, &Value::Null), "{s}");
    assert!(a.db.setting::<crate::stash_live::Saved>("stash").unwrap().unwrap().sync.on);
}

#[tokio::test(flavor = "multi_thread")]
async fn moving_for_good_that_goes_wrong_or_is_stopped_leaves_the_connection() {
    let t = tempfile::tempdir().unwrap();
    let o = stash_with_everything(t.path());
    let (a, g) = connected(t.path(), json!({"database": o.database, "pictures": o.pictures})).await;
    scenes::list_made(&a);
    let one = Client::signed_in(&a, "One").await;
    let still = |s: &Value| assert!(s["left"].is_null() && s["sync"]["on"] == true && !s["sync"]["next_at"].is_null(), "{s}");

    // Its disk is off: everything would seem gone.
    let away = t.path().join("away");
    std::fs::rename(&g, &away).unwrap();
    let s = leave(&a, &one, true).await;
    still(&s);
    assert_eq!(s["leaving"]["state"], "failed", "{s}");
    assert!(s["leaving"]["error"].as_str().unwrap().contains("Is its disk on?"), "{s}");
    std::fs::rename(&away, &g).unwrap();

    // Stopped before it began, while the connection can't be changed. The message is gone too.
    assert_eq!(one.ask("POST", "/stash/leave", Some(json!({"files": true}))).await.status, 200);
    assert_eq!(one.ask("POST", "/stash/leave", Some(json!({"files": true}))).await.json()["leaving"]["state"], "waiting");
    assert_eq!(one.ask("PUT", "/stash", Some(json!({"database": o.database}))).await.status, 400);
    assert_eq!(one.ask("DELETE", "/stash/leave", None).await.status, 204);
    let s = one.ask("GET", "/stash", None).await.json();
    still(&s);
    assert!(s["leaving"].is_null(), "{s}");

    // Stopped while it runs: a running job is told to stop, and ends without a word.
    crate::stash_leave::start(&a, true, crate::stash_leave::Clips::Copy).unwrap();
    let id = one_value(&a, "SELECT id FROM jobs WHERE json_extract(options,'$.leave')");
    a.db.write(|c| Ok(c.execute("UPDATE jobs SET state='running' WHERE id=?1", [id])?)).unwrap();
    assert_eq!(one.ask("DELETE", "/stash/leave", None).await.status, 204);
    crate::stash_leave::work(&a, id, true, false).unwrap();
    a.db.write(|c| Ok(c.execute("DELETE FROM jobs WHERE id=?1", [id])?)).unwrap();
    a.work.stops.lock().unwrap().clear();
    let s = one.ask("GET", "/stash", None).await.json();
    still(&s);
    assert!(s["leaving"].is_null() && shown(&a).iter().all(|p| p.starts_with(&g)), "{s}");

    // One file deleted since the list was made is only left out.
    std::fs::remove_file(g.join(format!("vtt/{HASH}_sprite.jpg"))).unwrap();
    let s = leave(&a, &one, true).await;
    assert_eq!((&s["left"]["files"], &s["left"]["skipped"]), (&json!(3), &json!(1)), "{s}");
    assert!(!work::made_file(&a, "sprites", HASH, "part").exists());
    assert!(s["left"]["at"].as_i64().unwrap() <= db::now());
}

/// Unless they are to be copied, Alcova makes its own clips of moments, and shows Stash's until then.
#[tokio::test(flavor = "multi_thread")]
async fn moving_for_good_makes_new_clips_of_moments() {
    let t = tempfile::tempdir().unwrap();
    let o = stash_with_everything(t.path());
    let (a, g) = connected(t.path(), json!({"database": o.database, "pictures": o.pictures})).await;
    let one = Client::signed_in(&a, "One").await;
    // Without previews there is nothing to make them, so they are copied unless that is asked for.
    assert_eq!(one.ask("PATCH", "/settings", Some(json!({"previews": false}))).await.status, 200);
    assert_eq!(one.ask("GET", "/stash/leave", None).await.json()["new_clip_bytes"], Value::Null);
    assert_eq!(one.ask("POST", "/stash/leave", Some(json!({"files": true, "clips": "make"}))).await.json()["error"]["field"], "clips");
    assert_eq!(one.ask("PATCH", "/settings", Some(json!({"previews": true}))).await.status, 200);
    a.db.write(|c| Ok(c.execute("DELETE FROM jobs", [])?)).unwrap();
    let s = leave_with(&a, &one, json!({"files": true})).await;
    assert_eq!((&s["left"]["files"], &s["left"]["clips"]), (&json!(3), &json!(1)), "{s}");
    let now = shown(&a);
    assert!(now[..3].iter().all(|p| p.starts_with(&a.data)) && now[3].starts_with(&g), "{now:?}");
    let scene = one_value(&a, "SELECT item FROM jobs WHERE json_extract(options,'$.only')='clips'");
    assert_eq!(one_value(&a, "SELECT count(*) FROM jobs WHERE json_extract(options,'$.only')='clips' AND json_extract(options,'$.stash')"), 1);
    let todo = |stash| a.db.read(|c| crate::moments::to_remake(&a, c, scene, HASH, Some(60.0), stash)).unwrap();
    assert_eq!((todo(true).len(), todo(true)[0].seconds, todo(false).len()), (1, 10.0, 0), "Stash's own are only replaced when leaving");
    std::fs::write(crate::moments::own_file(&a, HASH, 3.0, "mp4"), "ours").unwrap();
    assert!(todo(true).is_empty() && shown(&a).iter().all(|p| p.starts_with(&a.data)));
}

/// More than the disk has room for isn't begun.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn moving_for_good_needs_room() {
    let t = tempfile::tempdir().unwrap();
    let o = stash_with_everything(t.path());
    let (a, g) = connected(t.path(), json!({"database": o.database, "pictures": o.pictures})).await;
    // The copy lists Stash's files on the side. Finished here, so it can't bring back the old size below.
    scenes::list_made(&a);
    // Far more than there is, as other programs may make room meanwhile. The file itself takes none.
    std::fs::File::options().write(true).open(g.join(format!("screenshots/{HASH}.mp4"))).unwrap().set_len(crate::disk::free(t.path()).unwrap() + (1 << 40)).unwrap();
    *a.made.write().unwrap() = Default::default();
    let one = Client::signed_in(&a, "One").await;
    let s = leave(&a, &one, true).await;
    assert!(s["left"].is_null() && s["leaving"]["error"].as_str().unwrap().starts_with("There isn’t enough room"), "{s}");
    assert!(shown(&a).iter().all(|p| p.starts_with(&g)));
}

/// A library moved from Stash's database file was never connected, and still shows Stash's folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_library_that_was_never_connected_can_leave_stash_s_folder_too() {
    let t = tempfile::tempdir().unwrap();
    let (dir, g) = (t.path().join("app"), t.path().join("generated"));
    std::fs::create_dir_all(&dir).unwrap();
    let a = crate::tests::library(&dir, 5);
    assert_eq!(Client::signed_in(&a, "One").await.ask("GET", "/stash/leave", None).await.status, 404, "nothing to leave");
    drop(a);
    std::fs::create_dir_all(g.join("vtt")).unwrap();
    std::fs::write(g.join(format!("vtt/{HASH}_sprite.jpg")), "sheet").unwrap();
    let a = App::open(&dir, serve::Config { stash_generated: Some(g.clone()), ..Default::default() }, false).unwrap();
    a.db.write(|c| Ok(c.execute_batch(&format!("DELETE FROM fingerprints; INSERT INTO fingerprints SELECT file_id,'oshash','{HASH}' FROM scenes WHERE file_id IS NOT NULL LIMIT 2"))?)).unwrap();
    let one = Client::signed_in(&a, "One").await;
    let s = one.ask("GET", "/stash", None).await.json();
    assert_eq!((&s["uses_folder"], &s["sync"], &s["copied"]), (&json!(true), &Value::Null, &Value::Null), "{s}");
    assert_eq!(one.ask("GET", "/stash/leave", None).await.json()["files"], 1, "a file two scenes share is one file");
    let s = leave(&a, &one, true).await;
    assert_eq!(s["left"]["files"], 1, "{s}");
    std::fs::remove_dir_all(&g).unwrap();
    assert_eq!(std::fs::read(scenes::sprite_file(&a, HASH).unwrap()).unwrap(), b"sheet");
}
