//! Sending changes made here back to a connected Stash: a dry run that writes nothing, then each change checked,
//! journaled, written and read back, and every way that can go wrong. Stash is the made-up one, which can be written
//! to and told to fail (`fixtures/stash_fake.py`).
use crate::stash_copy_tests::{Fake, copy, fake_on, fresh, stash_with_everything};
use crate::stash_live::Saved;
use crate::tests::Client;
use crate::{App, db, stash_send, stash_sync, work};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::sync::Arc;

const KEY: &str = "made-up-key";

struct Setup { a: Arc<App>, fake: Fake, db: std::path::PathBuf, _t: tempfile::TempDir }
async fn set_up() -> Setup {
    let t = tempfile::tempdir().unwrap();
    let o = stash_with_everything(t.path());
    let fake = fake_on(0, &o.database, o.pictures.as_deref(), KEY, "sqlite");
    let a = fresh(&t.path().join("app"));
    copy(&a, json!({"address": fake.at, "key": KEY}), &t.path().join("videos")).await;
    Setup { a, fake, db: o.database.clone(), _t: t }
}
impl Setup {
    fn stash(&self, sql: &str) { Connection::open(&self.db).unwrap().execute_batch(sql).unwrap(); }
    fn there(&self, sql: &str) -> Value { value(&Connection::open(&self.db).unwrap(), sql) }
    fn here(&self, sql: &str) -> Value { self.a.db.read(|c| Ok(value(c, sql))).unwrap() }
    fn item(&self, kind: &str, stash_id: &str) -> i64 { self.here(&format!("SELECT item FROM stash_links WHERE kind='{kind}' AND stash_id='{stash_id}'")).as_i64().unwrap() }
    fn control(&self, body: Value) { ureq::post(format!("{}/_control", self.fake.at)).send_json(body).unwrap(); }
    fn writes(&self) -> i64 { ureq::get(format!("{}/_control", self.fake.at)).call().unwrap().body_mut().read_json::<Value>().unwrap()["writes"].as_i64().unwrap() }
    fn hash(&self) -> Vec<u8> { std::fs::read(&self.db).unwrap() }
    fn saved(&self) -> Saved { self.a.db.setting("stash").unwrap().unwrap() }
    /// One turn of sending, without a sync first.
    fn send(&self) -> stash_send::LastSend { let s = self.saved(); stash_send::send(&self.a, &s, stash_sync::owner(&self.a, &s).unwrap()).unwrap() }
    fn states(&self) -> Vec<String> {
        self.a.db.read(|c| Ok(c.prepare("SELECT field||' '||state FROM stash_sends ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)).unwrap()
    }
    fn agreed(&self, kind: &str, item: i64, field: &str) -> Value {
        serde_json::from_str(self.here(&format!("SELECT value FROM stash_agreed WHERE kind='{kind}' AND item={item} AND field='{field}'")).as_str().unwrap()).unwrap()
    }
    fn turn_on(&self) { let mut s = self.saved(); s.send = stash_send::Sending { on: true, since: Some(db::now() - 5) }; self.a.db.write(|c| db::set_setting(c, "stash", &s)).unwrap(); }
}
fn value(c: &Connection, sql: &str) -> Value {
    c.query_row(sql, [], |r| Ok(match r.get::<_, rusqlite::types::Value>(0)? { rusqlite::types::Value::Integer(i) => json!(i), rusqlite::types::Value::Text(t) => json!(t), rusqlite::types::Value::Real(x) => json!(x), _ => Value::Null })).unwrap()
}
async fn sync_now(a: &Arc<App>, one: &Client<'_>) -> Value {
    assert_eq!(one.ask("POST", "/stash/sync", None).await.status, 200);
    work::finish_kind(a, "stash");
    one.ask("GET", "/stash", None).await.json()["sync"].clone()
}
async fn ok(one: &Client<'_>, method: &str, path: &str, body: Value) {
    let r = one.ask(method, path, Some(body)).await;
    assert!(r.status.as_u16() < 300, "{method} {path}: {} {}", r.status, String::from_utf8_lossy(&r.body));
}

#[tokio::test(flavor = "multi_thread")]
async fn changes_here_go_to_stash_after_a_dry_run_and_come_back_with_undo() {
    let s = set_up().await;
    let one = Client::signed_in(&s.a, "One").await;
    let (tag, scene, studio) = (s.item("tag", "1"), s.item("scene", "1"), s.item("studio", "2"));
    let state = one.ask("GET", "/stash", None).await.json();
    assert_eq!(state["sync"]["send"]["on"], false, "sending starts off: {state}");
    assert!(s.here("SELECT count(*) FROM stash_links WHERE stash_created IS NULL").as_i64() == Some(0), "every link knows when Stash made the item");

    ok(&one, "PATCH", &format!("/tags/{tag}"), json!({"name": "Kept here"})).await;
    ok(&one, "PATCH", &format!("/scenes/{scene}"), json!({"title": "Mine"})).await;
    ok(&one, "PUT", &format!("/me/ratings/scene/{scene}"), json!({"rating": 90})).await;
    // Changed on both sides: a choice, never sent.
    s.a.db.write(|c| Ok(c.execute("UPDATE studios SET details='Ours' WHERE id=?1", [studio])?)).unwrap();
    s.stash("UPDATE studios SET details='Theirs' WHERE id=2");

    let before = s.hash();
    let dry = one.ask("GET", "/stash/send", None).await;
    assert_eq!(dry.status, 200, "{}", String::from_utf8_lossy(&dry.body));
    let dry = dry.json();
    let rows: Vec<(String, String, String, String)> = dry["changes"].as_array().unwrap().iter().map(|x| (x["kind"].as_str().unwrap().into(), x["field"].as_str().unwrap().into(), x["alcova"].as_str().unwrap().into(), x["then"].as_str().unwrap().into())).collect();
    assert!(rows.contains(&("tag".into(), "name".into(), "Kept here".into(), "send".into())), "{dry}");
    assert!(rows.contains(&("scene".into(), "title".into(), "Mine".into(), "send".into())), "{dry}");
    assert!(rows.contains(&("scene".into(), "rating".into(), "90".into(), "send".into())), "{dry}");
    assert!(rows.contains(&("studio".into(), "details".into(), "Ours".into(), "changed".into())), "{dry}");
    assert_eq!((s.hash() == before, s.writes()), (true, 0), "a dry run writes nothing");

    let r = one.ask("PUT", "/stash/send", Some(json!({"on": true}))).await.json();
    assert_eq!(r["send"]["on"], true, "{r}");
    work::finish_kind(&s.a, "stash");
    let st = one.ask("GET", "/stash", None).await.json()["sync"].clone();
    let last = &st["last_send"];
    assert_eq!((&last["sent"], &last["error"]), (&json!(3), &Value::Null), "{st}");
    assert_eq!(s.there("SELECT name FROM tags WHERE id=1"), "Kept here");
    assert_eq!(s.there("SELECT title FROM scenes WHERE id=1"), "Mine");
    assert_eq!(s.there("SELECT rating FROM scenes WHERE id=1"), 90);
    assert_eq!(s.there("SELECT details FROM studios WHERE id=2"), "Theirs", "a choice isn't sent");
    assert_eq!(st["choices"], 1, "{st}");
    assert_eq!(s.agreed("tag", tag, "name"), "Kept here");
    let writes = s.writes();

    // Nothing new: the next sync brings nothing back and sends nothing.
    let st = sync_now(&s.a, &one).await;
    assert_eq!((&st["last"]["run"], &st["last_send"]["sent"], s.writes()), (&Value::Null, &json!(0), writes), "{st}");

    // A play here goes to Stash once.
    let owner = stash_sync::owner(&s.a, &s.saved()).unwrap();
    s.a.db.write(|c| Ok(c.execute("INSERT INTO history(profile_id,scene_id,what,at) VALUES(?1,?2,'play',?3)", [owner, scene, db::now() + 60])?)).unwrap();
    let plays = s.there("SELECT count(*) FROM scenes_view_dates WHERE scene_id=1").as_i64().unwrap();
    assert_eq!(sync_now(&s.a, &one).await["last_send"]["plays"], 1);
    sync_now(&s.a, &one).await;
    assert_eq!(s.there("SELECT count(*) FROM scenes_view_dates WHERE scene_id=1").as_i64().unwrap(), plays + 1);

    // Undoing what was sent puts the old values back here, and the next turn sends them.
    let run = last["run"].as_i64().unwrap();
    assert_eq!(s.here(&format!("SELECT what FROM runs WHERE id={run}")), stash_send::SENT);
    ok(&one, "POST", &format!("/runs/{run}/undo"), json!({})).await;
    assert_eq!(s.here(&format!("SELECT name FROM tags WHERE id={tag}")), "Keep");
    sync_now(&s.a, &one).await;
    assert_eq!((s.there("SELECT name FROM tags WHERE id=1"), s.there("SELECT title FROM scenes WHERE id=1"), s.there("SELECT rating FROM scenes WHERE id=1")), (json!("Keep"), Value::Null, json!(60)), "as they were before");

    // Off: nothing goes any more.
    ok(&one, "PUT", "/stash/send", json!({"on": false})).await;
    ok(&one, "PATCH", &format!("/tags/{tag}"), json!({"name": "Not sent"})).await;
    sync_now(&s.a, &one).await;
    assert_eq!(s.there("SELECT name FROM tags WHERE id=1"), "Keep");

    // Undoing the copy forgets what was sent, and sending starts off again.
    let copied = one.ask("GET", "/stash", None).await.json()["copied"].as_i64().unwrap();
    ok(&one, "POST", &format!("/runs/{copied}/undo"), json!({})).await;
    assert_eq!(s.here("SELECT count(*) FROM stash_sends"), 0);
    assert_eq!(s.saved().send.on, false);
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_keep_what_alcova_left_behind_and_what_stash_lacks_is_not_sent() {
    let s = set_up().await;
    let one = Client::signed_in(&s.a, "One").await;
    s.turn_on();
    let scene = s.item("scene", "1");
    // Stash's scene has the tag "Keep" and a tag a plugin made, which the copy left behind.
    assert_eq!(s.there("SELECT group_concat(tag_id) FROM (SELECT tag_id FROM scenes_tags WHERE scene_id=1 ORDER BY 1)"), "1,2");
    ok(&one, "PATCH", &format!("/scenes/{scene}"), json!({"tags": []})).await;
    assert_eq!(s.send().sent, 1);
    assert_eq!(s.there("SELECT group_concat(tag_id) FROM scenes_tags WHERE scene_id=1"), "2", "only the linked tag was taken off");

    // A tag made here isn't in Stash: the change waits, with why, and isn't tried again until it changes.
    ok(&one, "PATCH", &format!("/scenes/{scene}"), json!({"tags": [{"name": "Only here"}]})).await;
    let last = s.send();
    assert_eq!((last.refused, last.sent), (1, 0));
    let st = one.ask("GET", "/stash", None).await.json()["sync"].clone();
    assert_eq!(st["not_sent"][0]["state"], "missing", "{st}");
    assert!(st["not_sent"][0]["note"].as_str().unwrap().contains("Only here"), "{st}");
    assert_eq!((s.send().refused, s.writes()), (0, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn every_way_a_send_can_fail_leaves_stash_right_and_sends_nothing_twice() {
    let s = set_up().await;
    let one = Client::signed_in(&s.a, "One").await;
    s.turn_on();
    let (tag, performer) = (s.item("tag", "1"), s.item("performer", "1"));
    let rename = |name: &str| s.a.db.write(|c| Ok(c.execute("UPDATE tags SET name=?2 WHERE id=?1", rusqlite::params![tag, name])?)).unwrap();

    // The answer is lost, but the write was made: the next turn finds it there and doesn't write again.
    rename("One");
    s.control(json!({"fault": "timeout_after"}));
    let last = s.send();
    assert_eq!((last.waiting, s.writes(), s.states()), (1, 1, vec!["name unsure".to_string()]));
    assert_eq!(s.agreed("tag", tag, "name"), "Keep", "not agreed until Stash reads it back");
    assert_eq!(s.send().already, 1);
    assert_eq!((s.writes(), s.agreed("tag", tag, "name")), (1, json!("One")));

    // The answer is lost, and the write wasn't made: the next turn makes it, under the same journal entry.
    rename("Two");
    s.control(json!({"fault": "timeout_before"}));
    s.send();
    assert_eq!(s.writes(), 1);
    assert_eq!(s.send().sent, 1);
    assert_eq!((s.writes(), s.there("SELECT name FROM tags WHERE id=1")), (2, json!("Two")));
    assert_eq!(s.here("SELECT attempts FROM stash_sends ORDER BY id DESC LIMIT 1"), 2);

    // Stash changes the value between the dry run and sending: not written, and the sync makes it a choice.
    rename("Three");
    assert_eq!(one.ask("GET", "/stash/send", None).await.json()["changes"][0]["then"], "send");
    s.stash("UPDATE tags SET name='Seaside' WHERE id=1");
    assert_eq!((s.send().skipped, s.writes()), (1, 2));
    assert_eq!(s.there("SELECT name FROM tags WHERE id=1"), "Seaside");
    assert_eq!(sync_now(&s.a, &one).await["choices"], 1);

    // Keeping Alcova's value in the choice sends it.
    ok(&one, "POST", "/stash/choices", json!({"kind": "tag", "item": tag, "field": "name", "keep": "alcova"})).await;
    assert_eq!(s.send().sent, 1);
    assert_eq!(s.there("SELECT name FROM tags WHERE id=1"), "Three");

    // Stash refuses a value: kept with its reason, the others go, and it isn't tried again until it changes.
    rename("Three again");
    ok(&one, "PATCH", &format!("/performers/{performer}"), json!({"details": "Refused here"})).await;
    s.control(json!({"fault": "refuse"}));
    let last = s.send();
    assert_eq!((last.refused, last.sent), (1, 1), "{last:?}");
    assert_eq!((s.there("SELECT details FROM performers WHERE id=1"), s.there("SELECT name FROM tags WHERE id=1")), (Value::Null, json!("Three again")));
    let last = s.send();
    assert_eq!((last.refused, last.sent), (0, 0));

    // The key stops working: everything waits, nothing counts as sent, and it all goes once the key works again.
    rename("Four");
    s.control(json!({"key": "a-new-key"}));
    let last = s.send();
    assert!(last.error.as_deref().unwrap().contains("key"), "{last:?}");
    s.control(json!({"key": KEY}));
    assert_eq!(s.send().sent, 1);
    assert_eq!(s.there("SELECT name FROM tags WHERE id=1"), "Four");

    // A batch that fails halfway keeps what was sent; the rest goes later, none twice.
    let before = s.writes();
    for (field, v) in [("country", "Here"), ("ethnicity", "There"), ("measurements", "1-2-3")] { ok(&one, "PATCH", &format!("/performers/{performer}"), json!({field: v})).await; }
    s.control(json!({"fault": "fail_after", "n": 1}));
    let last = s.send();
    assert_eq!((last.sent, last.waiting), (1, 1), "{last:?}");
    s.control(json!({"clear": true}));
    assert_eq!(s.send().sent + 1, 3);
    assert_eq!(s.writes() - before, 3);

    // An id that names another item now (Stash restored from an old backup) is never written to.
    rename("Five");
    s.stash("DELETE FROM tags WHERE id=1; INSERT INTO tags(id,name,created_at,updated_at,ignore_auto_tag,favorite) VALUES(1,'Four','2026-06-01T00:00:00Z','2026-06-01T00:00:00Z',0,0);");
    let writes = s.writes();
    assert_eq!((s.send().skipped, s.writes()), (1, writes));
    assert_eq!(s.states().last().unwrap(), "name reused");
    assert_eq!(s.there("SELECT name FROM tags WHERE id=1"), "Four");
    // Something deleted in Stash isn't written to either.
    s.stash("DELETE FROM performers WHERE id=1");
    ok(&one, "PATCH", &format!("/performers/{performer}"), json!({"details": "Gone"})).await;
    assert_eq!((s.send().skipped, s.writes()), (1, writes));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_alcova_had_before_the_copy_is_not_sent_until_it_changes_here() {
    let t = tempfile::tempdir().unwrap();
    let o = stash_with_everything(t.path());
    let fake = fake_on(0, &o.database, o.pictures.as_deref(), KEY, "sqlite");
    let a = fresh(&t.path().join("app"));
    // A library in use already has the tag, with a description of its own: the copy links it by name.
    a.db.write(|c| Ok(c.execute("INSERT INTO tags(name,details,created_at,updated_at) VALUES('Keep','Ours from before',0,0)", [])?)).unwrap();
    copy(&a, json!({"address": fake.at, "key": KEY}), &t.path().join("videos")).await;
    let s = Setup { a, fake, db: o.database.clone(), _t: t };
    let one = Client::signed_in(&s.a, "One").await;
    let tag = s.item("tag", "1");
    assert_eq!(s.here(&format!("SELECT details FROM tags WHERE id={tag}")), "Ours from before");
    assert_eq!(one.ask("GET", "/stash/send", None).await.json()["total"], 0, "nothing changed here since the copy");
    ok(&one, "PATCH", &format!("/tags/{tag}"), json!({"details": "Changed here"})).await;
    let dry = one.ask("GET", "/stash/send", None).await.json();
    assert_eq!((&dry["total"], &dry["changes"][0]["field"], &dry["changes"][0]["then"]), (&json!(1), &json!("details"), &json!("send")), "{dry}");
}

#[tokio::test(flavor = "multi_thread")]
async fn moments_references_other_names_and_favourites_go_too() {
    let s = set_up().await;
    let one = Client::signed_in(&s.a, "One").await;
    s.turn_on();
    let owner = stash_sync::owner(&s.a, &s.saved()).unwrap();
    let (moment, studio, performer, scene, tag) = (s.item("moment", "1"), s.item("studio", "1"), s.item("performer", "1"), s.item("scene", "1"), s.item("tag", "1"));
    let (parent, organized) = (s.item("studio", "2"), s.there("SELECT organized FROM scenes WHERE id=1").as_i64().unwrap());
    s.a.db.write(|c| {
        c.execute_batch(&format!("UPDATE markers SET title='Moment here', seconds=4.5 WHERE id={moment};
            UPDATE studios SET parent_id=NULL WHERE id={studio};
            INSERT INTO aliases VALUES('performer',{performer},'Called here');
            DELETE FROM scene_performers WHERE scene_id={scene};
            DELETE FROM favorites WHERE profile_id={owner} AND kind='tag' AND item={tag};
            UPDATE scenes SET organized=1-organized, studio_id={parent} WHERE id={scene};
            DELETE FROM links WHERE kind='scene' AND item={scene}; INSERT INTO links VALUES('scene',{scene},0,'https://example.com/here');"))?;
        Ok(())
    }).unwrap();
    // Stash has one of them already: nothing to write for it.
    s.stash("UPDATE studios SET parent_id=NULL WHERE id=1");
    let dry = one.ask("GET", "/stash/send", None).await.json();
    let then = |kind: &str, field: &str| dry["changes"].as_array().unwrap().iter().find(|x| x["kind"] == kind && x["field"] == field).map(|x| x["then"].clone()).unwrap_or_else(|| panic!("{kind} {field}: {dry}"));
    assert_eq!((then("studio", "parent_id"), then("moment", "title"), then("moment", "seconds"), then("tag", "favorite")), (json!("already"), json!("send"), json!("send"), json!("send")));
    let last = s.send();
    assert_eq!((last.sent, last.already, last.error.clone()), (8, 1, None), "{last:?} {:?}", s.states());
    assert_eq!((s.there("SELECT title FROM scene_markers WHERE id=1"), s.there("SELECT seconds FROM scene_markers WHERE id=1")), (json!("Moment here"), json!(4.5)));
    assert_eq!(s.there("SELECT count(*) FROM performers_scenes WHERE scene_id=1"), 0);
    assert_eq!((s.there("SELECT organized FROM scenes WHERE id=1"), s.there("SELECT studio_id FROM scenes WHERE id=1")), (json!(1 - organized), json!(2)));
    assert_eq!(s.there("SELECT group_concat(url) FROM scene_urls WHERE scene_id=1"), "https://example.com/here");
    assert_eq!(s.there("SELECT favorite FROM tags WHERE id=1"), 0);
    assert!(s.there("SELECT group_concat(alias) FROM performer_aliases WHERE performer_id=1").as_str().unwrap().contains("Called here"));
    assert_eq!(s.send().sent, 0, "and once only");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_status_counts_what_stash_doesnt_have_yet() {
    let s = set_up().await;
    let one = Client::signed_in(&s.a, "One").await;
    let waiting = || async { one.ask("GET", "/stash", None).await.json()["sync"]["waiting"].clone() };
    assert_eq!(waiting().await, 0, "right after the copy");
    let (tag, scene) = (s.item("tag", "1"), s.item("scene", "1"));
    ok(&one, "PATCH", &format!("/tags/{tag}"), json!({"name": "Counted"})).await;
    assert_eq!(waiting().await, 1);
    ok(&one, "PUT", &format!("/me/ratings/scene/{scene}"), json!({"rating": 37})).await;
    assert_eq!(waiting().await, 2, "a rating makes no run, and counts too");
    s.turn_on();
    let last = s.send();
    s.a.db.write(|c| db::set_setting(c, "stash_send", &last)).unwrap();
    assert_eq!((last.sent, waiting().await), (2, json!(0)));
    ok(&one, "POST", &format!("/runs/{}/undo", last.run.unwrap()), json!({})).await;
    assert_eq!(waiting().await, 2, "undone after it was sent: the old name and rating go next");
}

/// What was deleted here isn't sent, and doesn't hold up the rest.
#[tokio::test(flavor = "multi_thread")]
async fn something_deleted_here_does_not_stop_the_rest_from_being_sent() {
    let s = set_up().await;
    let (scene, tag) = (s.item("scene", "1"), s.item("tag", "1"));
    s.turn_on();
    let there = s.there("SELECT count(*) FROM tags");
    s.a.db.write(|c| Ok(c.execute_batch(&format!("DELETE FROM markers; DELETE FROM tags WHERE id={tag}; UPDATE scenes SET title='Sent anyway' WHERE id={scene}"))?)).unwrap();
    let last = s.send();
    assert_eq!((last.error, s.there("SELECT title FROM scenes WHERE id=1")), (None, json!("Sent anyway")));
    assert_eq!(s.there("SELECT count(*) FROM tags"), there);
}

/// A scene that went into another keeps what it has in Stash, and its plays aren't counted there twice.
#[tokio::test(flavor = "multi_thread")]
async fn a_scene_that_went_into_another_is_left_alone_in_stash() {
    let s = set_up().await;
    let one = Client::signed_in(&s.a, "One").await;
    let all: Vec<(i64, String)> = s.a.db.read(|c| Ok(c.prepare("SELECT l.item,l.stash_id FROM stash_links l JOIN scenes x ON x.id=l.item WHERE l.kind='scene' ORDER BY l.item LIMIT 2")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)).unwrap();
    let [(x, xs), (y, ys)] = &all[..] else { panic!("two scenes from Stash") };
    let owner = stash_sync::owner(&s.a, &s.saved()).unwrap();
    s.turn_on();
    s.a.db.write(|c| Ok(c.execute_batch(&format!("UPDATE files SET duration=600; UPDATE scenes SET details=NULL WHERE id={x}; UPDATE scenes SET title='Hers',details='From the other' WHERE id={y}; INSERT INTO history(profile_id,scene_id,what,at) VALUES({owner},{y},'play',{})", db::now()))?)).unwrap();
    s.send();
    let row = |id: &str| s.there(&format!("SELECT json_object('title',coalesce(title,''),'details',details,'tags',(SELECT json_group_array(tag_id) FROM scenes_tags WHERE scene_id=scenes.id),'plays',(SELECT count(*) FROM scenes_view_dates WHERE scene_id=scenes.id)) FROM scenes WHERE id={id}"));
    let (kept, gone) = (row(xs), row(ys));
    let r = one.ask("POST", "/scenes/merge", Some(json!({"into": x, "scenes": [y]}))).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(s.send().error, None);
    let plays = |v: &Value| serde_json::from_str::<Value>(v.as_str().unwrap()).unwrap()["plays"].clone();
    assert_eq!((row(ys), plays(&row(xs))), (gone.clone(), plays(&kept)));
    assert_eq!(s.there(&format!("SELECT details FROM scenes WHERE id={xs}")), json!("From the other"), "what the one that stays got is a change like any other");
    // A sync doesn't bring it back as a new scene, and undoing leaves both as they were there.
    let n = s.here("SELECT count(*) FROM scenes");
    sync_now(&s.a, &one).await;
    assert_eq!(s.here("SELECT count(*) FROM scenes"), n);
    ok(&one, "POST", &format!("/runs/{}/undo", r.json()["run"]), json!({})).await;
    assert_eq!(s.send().error, None);
    assert_eq!((row(ys), row(xs)), (gone, kept));
}

/// Two performers of Stash who are one here: a sync leaves the scenes alone and brings nobody back, and nothing of the
/// one that went is sent.
#[tokio::test(flavor = "multi_thread")]
async fn a_performer_who_went_into_another_is_both_of_them_in_stash() {
    let s = set_up().await;
    let one = Client::signed_in(&s.a, "One").await;
    s.stash("UPDATE performers SET country='SE',updated_at='2029-01-01T00:00:00Z' WHERE id=1; INSERT INTO performers_scenes(performer_id,scene_id) VALUES(2,1),(2,3); UPDATE scenes SET updated_at='2029-01-01T00:00:00Z' WHERE id IN (1,3)");
    sync_now(&s.a, &one).await;
    let (x, y) = (s.item("performer", "1"), s.item("performer", "2"));
    let of = |p: i64| s.here(&format!("SELECT (SELECT json_group_array(scene_id) FROM (SELECT scene_id FROM scene_performers WHERE performer_id={p} ORDER BY 1))"));
    let there = || (s.there("SELECT json_group_array(performer_id||'-'||scene_id) FROM (SELECT * FROM performers_scenes ORDER BY 1,2)"), s.there("SELECT name||coalesce(country,'') FROM performers WHERE id=1"), s.there("SELECT name||coalesce(country,'') FROM performers WHERE id=2"));
    let (people, was) = (s.here("SELECT count(*) FROM performers"), there());
    s.turn_on();
    let r = one.ask("POST", "/performers/merge", Some(json!({"into": x, "performers": [y]}))).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let both = of(x);
    assert_eq!(both, json!(json!([s.item("scene", "1"), s.item("scene", "3")]).to_string()));
    let after = sync_now(&s.a, &one).await;
    assert_eq!((s.send().error, of(x), s.here("SELECT count(*) FROM performers").as_i64(), &after["choices"]), (None, both.clone(), people.as_i64().map(|n| n - 1), &json!(0)), "{after}");
    assert_eq!((there().0, there().2), (was.0.clone(), was.2.clone()), "Stash keeps both, each in their own scenes");
    // What Stash changes about the other one is no longer anyone's here. A new scene there with either is one with them.
    s.stash("UPDATE performers SET country='NO',updated_at='2030-01-01T00:00:00Z' WHERE id=2; UPDATE performers SET ethnicity='Made up',updated_at='2030-01-01T00:00:00Z' WHERE id=1; DELETE FROM performers_scenes WHERE performer_id=1 AND scene_id=1; UPDATE scenes SET updated_at='2030-01-01T00:00:00Z' WHERE id=1");
    sync_now(&s.a, &one).await;
    assert_eq!((s.here(&format!("SELECT coalesce(country,'')||ethnicity FROM performers WHERE id={x}")), of(x)), (json!("SEMade up"), both), "still in it as the other one");
    // Performers of a scene that is changed here are sent as the one that stayed.
    let scene = s.item("scene", "3");
    ok(&one, "PATCH", &format!("/scenes/{scene}"), json!({"performers": []})).await;
    assert_eq!((s.send().error, s.there("SELECT count(*) FROM performers_scenes WHERE scene_id=3")), (None, json!(0)));
    ok(&one, "PATCH", &format!("/scenes/{scene}"), json!({"performers": [x]})).await;
    assert_eq!((s.send().error, s.there("SELECT group_concat(performer_id) FROM performers_scenes WHERE scene_id=3")), (None, json!("1")));
    // Undone, a sync knows both again.
    ok(&one, "POST", &format!("/runs/{}/undo", r.json()["run"]), json!({})).await;
    sync_now(&s.a, &one).await;
    assert_eq!((s.item("performer", "2"), s.here("SELECT count(*) FROM performers"), s.here("SELECT count(*) FROM stash_agreed WHERE field='into'")), (y, people, json!(0)));
    assert_eq!(s.here(&format!("SELECT country FROM performers WHERE id={y}")), json!("NO"));
}
