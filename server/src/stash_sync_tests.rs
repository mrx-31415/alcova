//! Keeping in step with a connected Stash after the copy: what changed in Stash comes, what changed on both sides
//! waits for a choice, what is gone is marked, a sync with nothing new writes nothing, and one that stops halfway
//! or can't reach Stash leaves everything as it was. Stash is a made-up one, `fixtures/stash_fake.py`.
use crate::stash_copy_tests::{copy, fake_on, fresh, stash_with_everything};
use crate::tests::Client;
use crate::{App, db, work};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// Everything in the library, except how work and syncs went.
fn dump(path: &Path) -> Vec<String> {
    let c = db::read_only(path).unwrap();
    let tables: Vec<String> = c.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT IN ('jobs','server_settings','sessions','scans') AND sql NOT LIKE 'CREATE VIRTUAL%' ORDER BY 1").unwrap()
        .query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    let mut out = vec![];
    for t in tables {
        let mut s = c.prepare(&format!("SELECT * FROM \"{t}\"")).unwrap();
        let n = s.column_count();
        let mut rows: Vec<String> = s.query_map([], |r| Ok((0..n).map(|i| format!("{:?}", r.get::<_, rusqlite::types::Value>(i).unwrap())).collect::<Vec<_>>().join("|"))).unwrap().map(Result::unwrap).collect();
        rows.sort();
        out.extend(rows.into_iter().map(|r| format!("{t}: {r}")));
    }
    out
}
async fn sync(a: &Arc<App>, one: &Client<'_>) -> Value {
    let r = one.ask("POST", "/stash/sync", None).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    work::finish_kind(a, "stash");
    let s = one.ask("GET", "/stash", None).await.json();
    s["sync"].clone()
}
fn stash(o: &crate::stash::Options, sql: &str) { Connection::open(&o.database).unwrap().execute_batch(sql).unwrap(); }
fn value(a: &App, sql: &str) -> Value {
    a.db.read(|c| Ok(c.query_row(sql, [], |r| Ok(match r.get::<_, rusqlite::types::Value>(0)? { rusqlite::types::Value::Integer(i) => json!(i), rusqlite::types::Value::Text(t) => json!(t), rusqlite::types::Value::Real(x) => json!(x), _ => Value::Null }))?)).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sync_brings_what_changed_in_stash_asks_about_what_changed_on_both_sides_and_can_be_undone() {
    let t = tempfile::tempdir().unwrap();
    let o = stash_with_everything(t.path());
    let a = fresh(&t.path().join("app"));
    copy(&a, json!({"database": o.database, "pictures": o.pictures}), &t.path().join("videos")).await;
    let one = Client::signed_in(&a, "One").await;
    let state = one.ask("GET", "/stash", None).await.json();
    assert_eq!((&state["sync"]["on"], &state["sync"]["every_minutes"]), (&json!(true), &json!(60)), "syncing starts by itself after the copy: {state}");
    assert!(state["sync"]["next_at"].as_i64().unwrap() > db::now() + 3000, "the next one in an hour: {state}");
    // A server that starts again plans the next one soon, and still only one.
    crate::stash_sync::resume(&a).unwrap();
    assert_eq!(value(&a, "SELECT count(*) FROM jobs WHERE kind='stash' AND state='waiting'"), 1);
    assert!(value(&a, "SELECT run_after FROM jobs WHERE kind='stash' AND state='waiting'").as_i64().unwrap() <= db::now() + 60);

    // Nothing changed since the copy: nothing is written.
    let before = dump(&a.data.join("alcova.db"));
    let s = sync(&a, &one).await;
    let why: Vec<String> = a.db.read(|c| Ok(c.prepare("SELECT what||' '||key FROM stash_added")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)).unwrap();
    assert_eq!((&s["last"]["ok"], &s["last"]["run"]), (&json!(true), &Value::Null), "{s} {why:?}");
    assert_eq!(dump(&a.data.join("alcova.db")), before, "a sync with nothing new writes nothing");

    // In Stash: a tag renamed, a scene added, a performer deleted, a scene rated and retitled, and a play.
    // Here: the same scene retitled differently, and a play of its own.
    let tag = value(&a, "SELECT item FROM stash_links WHERE kind='tag' AND stash_id='1'");
    let performer = value(&a, "SELECT item FROM stash_links WHERE kind='performer' AND stash_id='1'");
    let (scene1, scene2) = (value(&a, "SELECT item FROM stash_links WHERE kind='scene' AND stash_id='1'"), value(&a, "SELECT item FROM stash_links WHERE kind='scene' AND stash_id='2'"));
    stash(&o, "UPDATE tags SET name='Kept' WHERE id=1; INSERT INTO scenes(id,title,organized,created_at,updated_at) VALUES(4,'Four',0,'2025-01-01T00:00:00Z','2025-01-01T00:00:00Z');
        DELETE FROM performers_scenes WHERE performer_id=1; DELETE FROM performers_tags WHERE performer_id=1; DELETE FROM performer_aliases WHERE performer_id=1; DELETE FROM performer_urls WHERE performer_id=1;
        DELETE FROM performer_stash_ids WHERE performer_id=1; DELETE FROM performer_custom_fields WHERE performer_id=1; DELETE FROM performers WHERE id=1;
        UPDATE scenes SET rating=80 WHERE id=1; UPDATE scenes SET title='From Stash' WHERE id=2; INSERT INTO scenes_view_dates VALUES(1,'2025-02-01T10:00:00Z');");
    let r = one.ask("PATCH", &format!("/scenes/{scene2}"), Some(json!({"title": "From Alcova"}))).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    a.db.write(|c| Ok(c.execute("INSERT INTO history(profile_id,scene_id,what,at) VALUES(11,?1,'play',1750000000)", [scene1.as_i64()])?)).unwrap();
    let plays = |a: &App| value(a, &format!("SELECT count(*) FROM history WHERE scene_id={scene1}"));
    let plays_before = plays(&a).as_i64().unwrap();

    let s = sync(&a, &one).await;
    let last = &s["last"];
    assert_eq!(last["ok"], true, "{s}");
    assert_eq!(last["brought"]["scenes"]["new"], 1, "{s}");
    assert_eq!((&last["synced"]["gone"], &last["synced"]["choices"], &last["synced"]["plays"]), (&json!(1), &json!(1), &json!(1)), "{s}");
    assert!(last["synced"]["updated"].as_i64().unwrap() >= 2, "the rename and the rating: {s}");
    let run = last["run"].as_i64().unwrap();
    // A rename changes the same tag; a second one isn't made.
    assert_eq!(value(&a, &format!("SELECT name FROM tags WHERE id={tag}")), "Kept");
    assert_eq!(value(&a, "SELECT count(*) FROM tags WHERE name IN ('Keep','Kept')"), 1);
    assert_eq!(value(&a, "SELECT count(*) FROM scenes WHERE title='Four'"), 1);
    assert_eq!(value(&a, &format!("SELECT rating FROM ratings WHERE profile_id=11 AND kind='scene' AND item={scene1}")), 80);
    // Deleted in Stash: marked, and still here.
    assert_eq!(value(&a, &format!("SELECT count(*) FROM performers WHERE id={performer}")), 1);
    let gone = one.ask("GET", "/stash/gone", None).await.json();
    assert_eq!(gone, json!([{"kind": "performer", "item": performer, "name": "P", "at": gone[0]["at"]}]));
    // Both changed the title: neither is overwritten.
    assert_eq!(value(&a, &format!("SELECT title FROM scenes WHERE id={scene2}")), "From Alcova");
    let choices = one.ask("GET", "/stash/choices", None).await.json();
    assert_eq!((&choices[0]["field"], &choices[0]["ours"], &choices[0]["theirs"]), (&json!("title"), &json!("From Alcova"), &json!("From Stash")), "{choices}");
    // Plays are events: Stash's new one comes, the one here stays, and none comes twice.
    assert_eq!(plays(&a), plays_before + 1);

    // The same again changes nothing.
    let before = dump(&a.data.join("alcova.db"));
    let s = sync(&a, &one).await;
    assert_eq!(s["last"]["run"], Value::Null, "{s}");
    assert_eq!(dump(&a.data.join("alcova.db")), before);
    assert_eq!(s["choices"], 1);

    // Choosing Stash's brings it, and it isn't asked about again.
    let r = one.ask("POST", "/stash/choices", Some(json!({"kind": "scene", "item": scene2, "field": "title", "keep": "stash"}))).await;
    assert_eq!(r.status, 204, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(value(&a, &format!("SELECT title FROM scenes WHERE id={scene2}")), "From Stash");
    assert_eq!(one.ask("GET", "/stash/choices", None).await.json(), json!([]));
    assert_eq!(one.ask("POST", "/stash/choices", Some(json!({"kind": "scene", "item": scene2, "field": "title", "keep": "stash"}))).await.status, 404);
    assert_eq!(sync(&a, &one).await["last"]["run"], Value::Null);

    // Undoing the sync puts back what it brought, and what it marked.
    let r = one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(value(&a, &format!("SELECT name FROM tags WHERE id={tag}")), "Keep");
    assert_eq!(value(&a, "SELECT count(*) FROM scenes WHERE title='Four'"), 0);
    assert_eq!(value(&a, &format!("SELECT rating FROM ratings WHERE profile_id=11 AND kind='scene' AND item={scene1}")), 60);
    assert_eq!(one.ask("GET", "/stash/gone", None).await.json(), json!([]));
    assert_eq!(plays(&a), plays_before);

    // Off: nothing starts by itself, everything stays, and Sync now still works.
    let s = one.ask("PUT", "/stash/sync", Some(json!({"on": false, "every_minutes": 60}))).await.json();
    assert_eq!((&s["on"], &s["next_at"]), (&json!(false), &Value::Null), "{s}");
    assert_eq!(one.ask("PUT", "/stash/sync", Some(json!({"on": true, "every_minutes": 1}))).await.status, 400);
    let s = sync(&a, &one).await;
    assert_eq!(value(&a, &format!("SELECT name FROM tags WHERE id={tag}")), "Kept", "the undone sync's changes are still in Stash: {s}");
    assert_eq!(s["next_at"], Value::Null, "and still none starts by itself");

    // Undoing the copy takes the syncs after it along.
    let copied = one.ask("GET", "/stash", None).await.json()["copied"].as_i64().unwrap();
    assert_eq!(one.ask("POST", &format!("/runs/{copied}/undo"), Some(json!({}))).await.status, 200);
    assert_eq!(value(&a, "SELECT count(*) FROM scenes"), 0);
    assert_eq!(value(&a, "SELECT count(*) FROM stash_agreed"), 0);
    assert_eq!(one.ask("GET", "/stash", None).await.json()["sync"], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_stash_or_a_sync_stopped_halfway_leaves_everything_as_it_was() {
    let t = tempfile::tempdir().unwrap();
    let o = stash_with_everything(t.path());
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let f = fake_on(port, &o.database, o.pictures.as_deref(), "made-up-key", "sqlite");
    let a = fresh(&t.path().join("app"));
    copy(&a, json!({"address": f.at, "key": "made-up-key"}), &t.path().join("videos")).await;
    let one = Client::signed_in(&a, "One").await;
    stash(&o, "UPDATE tags SET name='Kept' WHERE id=1; UPDATE studios SET details='New details' WHERE id=2;");
    let before = dump(&a.data.join("alcova.db"));

    drop(f);
    let s = sync(&a, &one).await;
    assert_eq!(s["last"]["ok"], false, "{s}");
    assert!(s["last"]["error"].as_str().unwrap().contains("reach Stash"), "{s}");
    assert!(s["next_at"].as_i64().is_some(), "the next one is planned all the same: {s}");
    assert_eq!(dump(&a.data.join("alcova.db")), before);

    let _f = fake_on(port, &o.database, o.pictures.as_deref(), "made-up-key", "sqlite");
    *crate::stash_sync::HALFWAY.lock().unwrap() = Some(a.data.clone());
    let s = sync(&a, &one).await;
    assert_eq!((&s["last"]["ok"], &s["last"]["error"]), (&json!(false), &json!("stopped halfway")), "{s}");
    assert_eq!(dump(&a.data.join("alcova.db")), before, "nothing of a sync that stopped halfway stays");

    // The next one carries on: everything that changed comes.
    let s = sync(&a, &one).await;
    assert_eq!(s["last"]["ok"], true, "{s}");
    assert_eq!(value(&a, "SELECT name FROM tags WHERE id=(SELECT item FROM stash_links WHERE kind='tag' AND stash_id='1')"), "Kept");
    assert_eq!(value(&a, "SELECT details FROM studios WHERE id=(SELECT item FROM stash_links WHERE kind='studio' AND stash_id='2')"), "New details");
    assert_eq!(sync(&a, &one).await["last"]["run"], Value::Null, "and only once");

    // Gone from Stash, then back: the mark comes and goes, and undoing the return marks it gone again.
    let related = ["performers_scenes", "performers_tags", "performer_aliases", "performer_urls", "performer_stash_ids", "performer_custom_fields"];
    let mut keep = String::from("CREATE TABLE k_performers AS SELECT * FROM performers WHERE id=1; DELETE FROM performers WHERE id=1;");
    for t in related { keep += &format!("CREATE TABLE k_{t} AS SELECT * FROM {t} WHERE performer_id=1; DELETE FROM {t} WHERE performer_id=1;"); }
    stash(&o, &keep);
    assert_eq!(sync(&a, &one).await["gone"], 1);
    let mut back = String::from("INSERT INTO performers SELECT * FROM k_performers; DROP TABLE k_performers;");
    for t in related { back += &format!("INSERT INTO {t} SELECT * FROM k_{t}; DROP TABLE k_{t};"); }
    stash(&o, &back);
    let s = sync(&a, &one).await;
    assert_eq!((&s["gone"], &s["last"]["synced"]["back"]), (&json!(0), &json!(1)), "{s}");
    assert_eq!(one.ask("POST", &format!("/runs/{}/undo", s["last"]["run"]), Some(json!({}))).await.status, 200);
    assert_eq!(one.ask("GET", "/stash", None).await.json()["sync"]["gone"], 1);
    assert_eq!(sync(&a, &one).await["gone"], 0);

    // A moment changed on both sides waits for a choice, which goes away when Stash changes it back.
    let moment = value(&a, "SELECT item FROM stash_links WHERE kind='moment' AND stash_id='1'");
    a.db.write(|c| Ok(c.execute("UPDATE markers SET title='Here' WHERE id=?1", [moment.as_i64()])?)).unwrap();
    stash(&o, "UPDATE scene_markers SET title='There' WHERE id=1");
    assert_eq!(sync(&a, &one).await["choices"], 1);
    let choices = one.ask("GET", "/stash/choices", None).await.json();
    assert_eq!((&choices[0]["kind"], &choices[0]["field"], &choices[0]["ours"], &choices[0]["theirs"]), (&json!("moment"), &json!("title"), &json!("Here"), &json!("There")), "{choices}");
    assert!(choices[0]["name"].as_str().unwrap().starts_with("Here"), "{choices}");
    stash(&o, "UPDATE scene_markers SET title='' WHERE id=1");
    assert_eq!(sync(&a, &one).await["choices"], 0);
    assert_eq!(value(&a, &format!("SELECT title FROM markers WHERE id={moment}")), "Here");

    // A folder Stash has since the copy goes in the library made for Stash's folders.
    stash(&o, "INSERT INTO folders(id,path,parent_folder_id) VALUES(9,'/data3',NULL);
        INSERT INTO files VALUES(9,'nine.mp4',NULL,9,9,'2025-01-02T03:04:05Z','2025-01-02T03:04:05Z','x'); INSERT INTO video_files VALUES(9,60.0,'h264','mp4','aac',1920,1080,25.0,1,0,NULL);
        INSERT INTO scenes(id,title,organized,created_at,updated_at) VALUES(9,'Nine',0,'2025-01-01T00:00:00Z','2025-01-01T00:00:00Z'); INSERT INTO scenes_files VALUES(9,9,1);");
    let s = sync(&a, &one).await;
    assert_eq!(s["last"]["brought"]["scenes"]["new"], 1, "{s}");
    assert_eq!(value(&a, "SELECT l.name FROM roots r JOIN libraries l ON l.id=r.library_id WHERE r.path='/data3'"), "From Stash");

    // A scene deleted here isn't brought back by the next sync.
    let nine = value(&a, "SELECT item FROM stash_links WHERE kind='scene' AND stash_id='9'");
    a.db.write(|c| Ok(c.execute("DELETE FROM scenes WHERE id=?1", [nine.as_i64()])?)).unwrap();
    stash(&o, "UPDATE scenes SET details='Changed' WHERE id=9");
    assert_eq!(sync(&a, &one).await["last"]["run"], Value::Null);
    assert_eq!(value(&a, &format!("SELECT count(*) FROM scenes WHERE id={nine}")), 0);
    let kept: Vec<String> = std::fs::read_dir(a.data.join("stash-sync")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(kept.is_empty(), "a sync keeps nothing it read: {kept:?}");
}

/// A field removed here stays away when Stash still has it, also on what is new there.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_custom_field_is_not_brought_back_by_a_sync() {
    let t = tempfile::tempdir().unwrap();
    let o = stash_with_everything(t.path());
    stash(&o, "INSERT INTO scene_custom_fields VALUES(2,'shelf',4),(2,'kept',5)");
    let a = fresh(&t.path().join("app"));
    copy(&a, json!({"database": o.database, "pictures": o.pictures}), &t.path().join("videos")).await;
    let one = Client::signed_in(&a, "One").await;
    let n = |f: &str| value(&a, &format!("SELECT count(*) FROM custom_fields WHERE kind='scene' AND field='{f}'"));
    assert_eq!((n("shelf"), n("kept")), (json!(1), json!(1)));
    assert_eq!(one.ask("POST", "/custom/scene/removed", Some(json!({"fields": ["shelf"], "do": "remove"}))).await.status, 200);
    stash(&o, "INSERT INTO scenes(id,title,organized,created_at,updated_at) VALUES(4,'Four',0,'2025-01-01T00:00:00Z','2025-01-01T00:00:00Z'); INSERT INTO scene_custom_fields VALUES(4,'shelf',6),(4,'kept',7)");
    let s = sync(&a, &one).await;
    assert_eq!((&s["last"]["ok"], &s["last"]["brought"]["scenes"]["new"]), (&json!(true), &json!(1)), "{s}");
    assert_eq!((n("shelf"), n("kept")), (json!(0), json!(2)));
}
