//! Connecting to Stash: a copy through its web API or from its database file is the same as the move, it fits into a
//! library in use, and undo takes it away again. Stash is a made-up one, `fixtures/stash_fake.py`.
use crate::stash::tests::{small, with_pictures};
use crate::tests::{Client, library};
use crate::{App, auth, db, serve, stash, work};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::io::BufRead;
use std::path::Path;
use std::sync::Arc;

pub(crate) struct Fake { child: std::process::Child, pub(crate) at: String }
impl Drop for Fake { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }
pub(crate) fn fake(database: &Path, blobs: Option<&Path>, key: &str) -> Fake { fake_backing_up(database, blobs, key, "sqlite") }
/// `backup` is how it makes a backup: `sqlite`, `slow` or `none`.
pub(crate) fn fake_backing_up(database: &Path, blobs: Option<&Path>, key: &str, backup: &str) -> Fake { fake_on(0, database, blobs, key, backup) }
/// On a given port, to start it again where it was.
pub(crate) fn fake_on(port: u16, database: &Path, blobs: Option<&Path>, key: &str, backup: &str) -> Fake {
    let mut child = std::process::Command::new("python3").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/stash_fake.py")).arg(port.to_string()).arg(database)
        .arg(blobs.map(|b| b.as_os_str().to_owned()).unwrap_or_default()).arg(key).arg(backup).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    Fake { child, at: format!("http://127.0.0.1:{}", line.trim()) }
}
/// A new Alcova with nothing in it but its administrator.
pub(crate) fn fresh(dir: &Path) -> Arc<App> {
    std::fs::create_dir_all(dir).unwrap();
    let mut c = Connection::open(dir.join("alcova.db")).unwrap();
    db::upgrade(&mut c, None).unwrap();
    c.execute("UPDATE sqlite_sequence SET seq=10 WHERE name='profiles'", []).unwrap(); c.execute("INSERT INTO people(id,name,password,role,can_edit,created_at) VALUES(1,'One',?1,'admin',1,0)", [auth::password_hash("password 1").unwrap()]).unwrap();
    c.execute_batch("INSERT INTO server_settings VALUES('sign_in','true')").unwrap();
    drop(c);
    App::open(dir, serve::Config::default(), false).unwrap()
}

/// What a library holds, in an order and shape that doesn't depend on where folders and people got their numbers.
fn contents(path: &Path) -> Vec<(String, Vec<String>)> {
    let c = db::read_only(path).unwrap();
    let qs = ["SELECT id,title,date,production_date,code,director,details,studio_id,organized,cover,file_id,created_at,updated_at FROM scenes", "SELECT * FROM performers", "SELECT * FROM studios",
        "SELECT id,name,sort_name,details,picture,created_at,updated_at FROM tags", "SELECT * FROM tag_parents", "SELECT * FROM scene_tags", "SELECT * FROM scene_performers", "SELECT * FROM performer_tags",
        "SELECT * FROM markers", "SELECT * FROM marker_tags", "SELECT * FROM aliases", "SELECT * FROM links", "SELECT * FROM external_ids", "SELECT kind,item,field,value,typeof(value) FROM custom_fields",
        "SELECT hash,bytes FROM pictures WHERE bytes>0", "SELECT * FROM fingerprints", "SELECT * FROM scene_files",
        "SELECT f.id,r.path||'/'||iif(d.path='','',d.path||'/')||f.name,f.size,f.mtime_ns,f.added_at,f.duration,f.container,f.video_codec,f.audio_codec,f.width,f.height,f.frame_rate,f.bit_rate FROM files f JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id",
        "SELECT scene_id,what,at FROM history", "SELECT scene_id,resume_at,watched,updated_at FROM progress", "SELECT kind,item,rating FROM ratings", "SELECT kind,item FROM favorites",
        "SELECT page,name,query FROM saved_filters", "SELECT kind,item,field,source FROM sources", "SELECT rowid,title,performers,studio,path,details FROM scenes_fts"];
    qs.iter().map(|q| {
        let mut s = c.prepare(q).unwrap();
        let n = s.column_count();
        let mut rows: Vec<String> = s.query_map([], |r| Ok((0..n).map(|i| format!("{:?}", r.get::<_, rusqlite::types::Value>(i).unwrap())).collect::<Vec<_>>().join("|"))).unwrap().map(Result::unwrap).collect();
        rows.sort();
        (q.to_string(), rows)
    }).collect()
}
fn same(a: &Path, b: &Path) {
    let (x, y) = (contents(a), contents(b));
    for ((q, l), (_, r)) in x.iter().zip(&y) {
        let must = ["FROM scenes", "FROM performers", "FROM studios", "FROM files", "FROM markers", "FROM history", "FROM saved_filters", "FROM external_ids", "FROM aliases", "FROM links", "FROM ratings", "FROM pictures", "FROM progress"];
        assert!(!l.is_empty() || !must.iter().any(|m| q.ends_with(m) || q.contains(&format!("{m} "))), "nothing to compare in {q}");
        assert_eq!(l, r, "{q}");
    }
}
/// A Stash with the oddities of the move's own test, and a scene for the file there that has none.
pub(crate) fn stash_with_everything(dir: &Path) -> stash::Options {
    let mut o = small(dir);
    with_pictures(dir, &mut o);
    let c = Connection::open(&o.database).unwrap();
    c.execute_batch("INSERT INTO scenes(id,title,organized,created_at,updated_at) VALUES(3,'Three',0,'2024-01-01T00:00:00Z','2024-01-01T00:00:00Z'); INSERT INTO scenes_files VALUES(3,3,1);").unwrap();
    o
}
pub(crate) async fn copy(a: &Arc<App>, connect: Value, videos: &Path) -> Value {
    let one = Client::signed_in(a, "One").await;
    let r = one.ask("PUT", "/stash", Some(connect)).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let folders = json!([{"stash": "/data", "here": videos.display().to_string()}, {"stash": "/data2", "here": "/data2"}]);
    let p = one.ask("POST", "/stash/preview", Some(json!({"folders": folders, "leave": ["managed by: some"]}))).await.json();
    let r = one.ask("POST", "/stash/copy", Some(json!({"folders": folders, "library": "From Stash", "leave": ["managed by: some"]}))).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    work::finish_kind(a, "stash");
    let state = one.ask("GET", "/stash", None).await.json();
    assert_eq!(state["copy"]["state"], "done", "{state}");
    json!({"preview": p, "state": state})
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_by_backup_through_the_api_or_from_the_file_is_the_same_as_the_move() {
    let t = tempfile::tempdir().unwrap();
    let o = stash_with_everything(t.path());
    let before = std::fs::read(&o.database).unwrap();
    stash::run(&o, &t.path().join("moved"), &|_| ()).unwrap();
    let videos = t.path().join("videos");

    // Stash's own backup, with its pictures shown from their folder; or, from a Stash that makes none, everything through the web API.
    for (backup, route) in [("sqlite", "download")] {
        let f = fake_backing_up(&o.database, o.pictures.as_deref(), "made-up-key", backup);
        let dir = t.path().join(backup);
        let a = fresh(&dir);
        let v = copy(&a, json!({"address": f.at, "key": "made-up-key", "pictures": o.pictures}), &videos).await;
        assert_eq!((&v["preview"]["route"], &v["state"]["copy"]["route"]), (&json!("download"), &json!(route)), "{backup}: {v}");
        assert_eq!(v["state"]["copy"]["counts"]["scenes"], json!({"new": 3, "existing": 0, "skipped": 0}));
        same(&t.path().join("moved/alcova.db"), &dir.join("alcova.db"));
        let kept: Vec<String> = std::fs::read_dir(dir.join("archive")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(kept.len() == 1 && kept[0].ends_with(".sqlite"), "only Stash's database is kept, as from the file: {kept:?}");
        assert_eq!(std::fs::read(&o.database).unwrap(), before, "Stash is only read");
    }
    let f = fake_backing_up(&o.database, o.pictures.as_deref(), "made-up-key", "none");
    let api = fresh(&t.path().join("api"));
    let v = copy(&api, json!({"address": f.at, "key": "made-up-key"}), &videos).await;
    let p = &v["preview"];
    assert_eq!(p["route"], "download");
    assert_eq!(p["counts"][0], json!({"what": "Scenes", "count": 3}));
    assert_eq!(p["plugin_tags"], json!([{"plugin": "Some Plugin", "tags": 1}]));
    assert_eq!((&p["folders"][0]["stash"], &p["folders"][0]["found"], &p["folders"][0]["tried"]), (&json!("/data"), &json!(1), &json!(2)), "{p}");
    let left = p["left_out"].to_string();
    assert!(left.contains("1 groups") && left.contains("“G”") && left.contains("“W”"), "{left}");
    let state = &v["state"];
    assert_eq!(state["copy"]["route"], "api");
    let queued: i64 = api.db.read(|c| Ok(c.query_row("SELECT count(*) FROM jobs WHERE kind='pictures' AND state='waiting'", [], |r| r.get(0))?)).unwrap();
    assert_eq!(queued, 2, "pictures are made for the new scenes with a file, and only those");
    assert_eq!(state["copy"]["counts"]["scenes"], json!({"new": 3, "existing": 0, "skipped": 0}));
    assert!(state["copy"]["left_out"].to_string().contains("1 tags made by plugins"), "{state}");
    assert!(!state.to_string().contains("made-up-key"), "the key is never told");
    same(&t.path().join("moved/alcova.db"), &t.path().join("api/alcova.db"));

    let file = fresh(&t.path().join("file"));
    let v = copy(&file, json!({"database": o.database, "pictures": o.pictures}), &videos).await;
    assert_eq!((&v["preview"]["route"], &v["state"]["copy"]["route"]), (&json!("file"), &json!("file")));
    assert!(v["state"]["copy"]["checks"].as_u64().unwrap() > 20, "{}", v["state"]);
    same(&t.path().join("moved/alcova.db"), &t.path().join("file/alcova.db"));
    assert_eq!(std::fs::read(&o.database).unwrap(), before, "Stash is only read");

    // Every scene, performer, studio, tag and moment knows what it is called in Stash.
    let links: Vec<(String, i64)> = file.db.read(|c| Ok(c.prepare("SELECT kind,count(*) FROM stash_links GROUP BY 1 ORDER BY 1")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)).unwrap();
    assert_eq!(links, [("moment".into(), 1), ("performer".into(), 2), ("scene".into(), 3), ("studio".into(), 2), ("tag".into(), 1)]);
}

/// A small Stash beside a library in use: one scene at a file that is here, one known by its oshash, one new.
fn beside(dir: &Path) -> std::path::PathBuf {
    let db = dir.join("stash.sqlite");
    let c = Connection::open(&db).unwrap();
    c.execute_batch(include_str!("../fixtures/stash.sql")).unwrap();
    let t = "'2024-01-01T00:00:00Z'";
    c.execute_batch(&format!("INSERT INTO schema_migrations VALUES(86);
        INSERT INTO folders(id,path,parent_folder_id) VALUES(1,'/s',NULL),(2,'/s/new',1);
        INSERT INTO files VALUES(1,'1x.mp4',NULL,1,1,{t},{t},{t}),(2,'elsewhere.mp4',NULL,1,2,{t},{t},{t}),(3,'n.mp4',NULL,2,9,{t},{t},{t});
        INSERT INTO video_files(file_id,duration,video_codec,format,audio_codec,width,height,frame_rate,bit_rate) VALUES(1,10,'h264','mp4','aac',1,1,1,1),(2,0,'h264','mp4','aac',1,1,1,1),(3,30,'h264','mp4','aac',1,1,1,1);
        INSERT INTO files_fingerprints VALUES(2,'oshash','00000000000000aa'),(3,'oshash','00000000000000bb');
        INSERT INTO tags(id,name,created_at,updated_at,description,favorite) VALUES(1,'tag1',{t},{t},'from Stash',0),(2,'Fresh',{t},{t},'',1);
        INSERT INTO tags_relations VALUES(2,1);
        INSERT INTO studios(id,name,created_at,updated_at,favorite) VALUES(1,'studio1',{t},{t},0),(2,'New studio',{t},{t},0);
        INSERT INTO performers(id,name,favorite,created_at,updated_at,country) VALUES(1,'person1',0,{t},{t},'SE'),(2,'Newbie',1,{t},{t},NULL);
        INSERT INTO scenes(id,title,details,studio_id,organized,created_at,updated_at,rating,resume_time,play_duration) VALUES(1,'Filled','From Stash',2,0,{t},{t},70,4,8),(2,'By print',NULL,1,0,{t},{t},NULL,0,0),(3,'Brand new','x',2,1,{t},{t},40,0,0);
        INSERT INTO scenes_files VALUES(1,1,1),(2,2,1),(3,3,1);
        INSERT INTO scenes_tags VALUES(1,1),(1,2),(3,2);
        INSERT INTO performers_scenes VALUES(1,1),(2,1),(2,3);
        INSERT INTO scene_markers VALUES(1,'',2,2,1,{t},{t},NULL),(2,'kept',1,1,1,{t},{t},NULL);
        INSERT INTO scenes_view_dates VALUES(1,'2024-05-01T10:00:00Z'),(3,'2024-05-02T10:00:00Z');
        INSERT INTO scenes_o_dates VALUES(1,'2024-05-03T10:00:00Z');
        INSERT INTO scene_stash_ids VALUES(1,'https://stashdb.example/graphql','abc',{t});
        INSERT INTO performer_aliases VALUES(1,'Alias from Stash');
        INSERT INTO saved_filters VALUES(1,'Fresh ones','SCENES','{{\"sort\":\"date\"}}','{{\"tags\":{{\"modifier\":\"INCLUDES\",\"value\":[\"2\"]}}}}',NULL);")).unwrap();
    db
}
/// Everything in a library except the record of what was done to it.
fn dump(a: &App) -> Vec<String> {
    a.db.read(|c| {
        let tables: Vec<String> = c.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'scenes_fts%' AND name NOT IN ('runs','changes','run_scenes','run_people','stash_links','stash_added','jobs','server_settings','scans','sessions','people')")?
            .query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut out = vec![];
        for t in tables {
            // Undoing something is a change too: when doesn't matter here.
            let cols: Vec<String> = c.prepare(&format!("SELECT name FROM pragma_table_info('{t}') WHERE name<>'updated_at'"))?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let mut s = c.prepare(&format!("SELECT {} FROM \"{t}\"", cols.join(",")))?;
            let n = s.column_count();
            let mut rows: Vec<String> = s.query_map([], |r| Ok((0..n).map(|i| format!("{:?}", r.get::<_, rusqlite::types::Value>(i).unwrap())).collect::<Vec<_>>().join("|")))?.collect::<rusqlite::Result<_>>()?;
            rows.sort();
            out.extend(rows.into_iter().map(|r| format!("{t}: {r}")));
        }
        Ok(out)
    }).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_fits_into_a_library_in_use_and_undo_takes_all_of_it_away() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    // Scene 1 has no title, and scene 2's file is known to Stash by its oshash, somewhere else.
    a.db.write(|c| Ok(c.execute_batch("UPDATE scenes SET title=NULL,details=NULL,studio_id=NULL WHERE id=1; DELETE FROM scene_tags WHERE scene_id=1; INSERT INTO fingerprints VALUES(2,'oshash','00000000000000aa'); UPDATE files SET duration=0 WHERE id=2; INSERT OR IGNORE INTO scene_files SELECT file_id,id FROM scenes;
        DELETE FROM history WHERE scene_id=1; DELETE FROM progress WHERE scene_id=1; DELETE FROM ratings WHERE item=1 AND kind='scene'")?)).unwrap();
    std::fs::create_dir_all(t.path().join("a/new")).unwrap();
    let stash = beside(t.path());
    let before = dump(&a);
    let one = Client::signed_in(&a, "One").await;
    assert_eq!(one.ask("PUT", "/stash", Some(json!({"database": stash}))).await.status, 200);
    let folders = json!([{"stash": "/s", "here": t.path().join("a").display().to_string()}]);
    let p = one.ask("POST", "/stash/preview", Some(json!({"folders": folders}))).await.json();
    assert_eq!(p["copied"], Value::Null);
    assert_eq!(one.ask("POST", "/stash/copy", Some(json!({"folders": folders, "library": "Stash"}))).await.status, 200);
    work::finish_kind(&a, "stash");
    let s = one.ask("GET", "/stash", None).await.json();
    let n = &s["copy"]["counts"];
    assert_eq!((&n["scenes"], &n["tags"], &n["performers"], &n["studios"]), (&json!({"new": 1, "existing": 2, "skipped": 0}), &json!({"new": 1, "existing": 1, "skipped": 0}), &json!({"new": 1, "existing": 1, "skipped": 0}), &json!({"new": 1, "existing": 1, "skipped": 0})), "{s}");
    let run = s["copied"].as_i64().unwrap();
    let q = |sql: &str| a.db.read(|c| Ok(c.query_row(&format!("SELECT coalesce(({sql}),'-')||''"), [], |r| r.get::<_, String>(0))?)).unwrap();
    for (sql, want) in [
        ("SELECT title||'/'||details||'/'||(SELECT name FROM studios WHERE id=studio_id) FROM scenes WHERE id=1", "Filled/From Stash/New studio"),
        ("SELECT title FROM scenes WHERE id=2", &q("SELECT title FROM scenes WHERE id=2")),
        ("SELECT group_concat(t.name) FROM scene_tags x JOIN tags t ON t.id=x.tag_id WHERE x.scene_id=1 ORDER BY 1", "tag1,Fresh"),
        ("SELECT count(*) FROM tags WHERE name='tag1'", "1"),
        ("SELECT details FROM tags WHERE name='tag1'", "from Stash"),
        ("SELECT country FROM performers WHERE name='person1'", "SE"),
        ("SELECT count(*) FROM aliases WHERE alias='Alias from Stash'", "1"),
        ("SELECT count(*) FROM scenes WHERE title='Brand new'", "1"),
        ("SELECT r.path=(SELECT path FROM roots WHERE id=1) FROM scenes s JOIN files f ON f.id=s.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE s.title='Brand new'", "1"),
        ("SELECT count(*) FROM libraries", "2"),
        ("SELECT count(*) FROM files WHERE name='elsewhere.mp4'", "0"),
        ("SELECT group_concat(what ORDER BY what) FROM history WHERE scene_id=1 AND profile_id=11", "o,play"),
        ("SELECT rating FROM ratings WHERE kind='scene' AND item=1 AND profile_id=11", "70"),
        ("SELECT count(*) FROM markers WHERE scene_id=1", "2"),
        ("SELECT name FROM saved_filters WHERE profile_id=11", "Fresh ones"),
        ("SELECT count(*) FROM stash_links WHERE kind='scene' AND made=0", "2"),
    ] { assert_eq!(q(sql), want, "{sql}"); }
    // The saved filter's tag is the tag's number here.
    let query: Value = serde_json::from_str(&q("SELECT query FROM saved_filters WHERE profile_id=11")).unwrap();
    assert_eq!(query["filter"]["all"][0]["value"], json!([q("SELECT id FROM tags WHERE name='Fresh'").parse::<i64>().unwrap()]));
    // Only an administrator sees the copy under Changes, and undoes it, as a whole.
    a.db.write(|c| Ok(c.execute("UPDATE people SET can_edit=1 WHERE id=2", [])?)).unwrap();
    let two = Client::signed_in(&a, "Two").await;
    assert_eq!(two.ask("GET", &format!("/runs/{run}"), None).await.status, 404);
    assert!(!two.ask("GET", "/runs", None).await.json().to_string().contains("Copied from Stash"));
    assert_eq!(two.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status, 403);
    let listed = one.ask("GET", "/runs", None).await.json();
    assert_eq!(listed[0]["name"], "Copied from Stash");
    assert_eq!(listed[0]["copy"]["scenes"]["new"], 1);
    assert_eq!(one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({"scenes": [1]}))).await.json()["error"]["field"], "scenes");
    assert_eq!(one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status, 200);
    let after = dump(&a);
    let (gone, extra): (Vec<_>, Vec<_>) = (before.iter().filter(|x| !after.contains(x)).collect(), after.iter().filter(|x| !before.contains(x)).collect());
    assert!(gone.is_empty() && extra.is_empty(), "all of it is gone, and what was filled in is as it was: missing {gone:?}, left {extra:?}");
    assert_eq!(one.ask("GET", "/runs", None).await.json()[0]["undone"], true);
    assert_eq!(one.ask("GET", "/stash", None).await.json()["copied"], Value::Null, "so it can be copied again");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_copy_at_a_time_and_the_key_stays_on_the_server() {
    let t = tempfile::tempdir().unwrap();
    let o = stash_with_everything(t.path());
    let f = fake(&o.database, o.pictures.as_deref(), "made-up-key");
    let a = fresh(&t.path().join("app"));
    let one = Client::signed_in(&a, "One").await;
    let wrong = one.ask("PUT", "/stash", Some(json!({"address": f.at, "key": "wrong-key"}))).await;
    assert_eq!(wrong.json()["error"]["field"], "key");
    assert!(!a.data.join("secrets.toml").exists(), "a key that doesn't work isn't kept");
    assert_eq!(one.ask("PUT", "/stash", Some(json!({"address": f.at, "key": "made-up-key"}))).await.json()["has_key"], true);
    let kept = std::fs::read_to_string(a.data.join("secrets.toml")).unwrap();
    assert!(kept.contains("made-up-key"));
    #[cfg(unix)]
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(a.data.join("secrets.toml")).unwrap().permissions()) & 0o777, 0o600);
    // Changing the address alone keeps the key.
    assert_eq!(one.ask("PUT", "/stash", Some(json!({"address": f.at}))).await.json()["has_key"], true);
    let start = json!({"folders": [{"stash": "/data", "here": t.path().join("videos").display().to_string()}], "library": "Stash"});
    // Leaving and coming back, or pressing the button twice, finds the same copy.
    for _ in 0..3 { assert_eq!(one.ask("POST", "/stash/copy", Some(start.clone())).await.json()["copy"]["state"], "waiting"); }
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM jobs WHERE kind='stash'", [], |r| r.get::<_, i64>(0))?)).unwrap(), 1);
    assert_eq!(one.ask("PUT", "/stash", Some(json!({"address": f.at}))).await.json()["error"]["field"], "address", "not while it copies");
    work::finish_kind(&a, "stash");
    let s = one.ask("GET", "/stash", None).await;
    assert!(!String::from_utf8_lossy(&s.body).contains("made-up-key"));
    assert_eq!(s.json()["copy"]["state"], "done");
    assert_eq!(one.ask("POST", "/stash/copy", Some(start.clone())).await.json()["error"]["field"], "folders", "copied already");
    assert_eq!(one.ask("POST", "/stash/copy", Some(json!({"folders": [], "library": ""}))).await.json()["error"]["field"], "folders");
    assert_eq!(one.ask("DELETE", "/stash/key", None).await.status, 204);
    assert_eq!(one.ask("GET", "/stash", None).await.json()["has_key"], false);
    assert!(!std::fs::read_to_string(a.data.join("secrets.toml")).unwrap().contains("made-up-key"));
    // Without a key, this Stash says no; the copy says why and keeps nothing.
    let run = one.ask("GET", "/stash", None).await.json()["copied"].as_i64().unwrap();
    assert_eq!(one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status, 200);
    assert_eq!(one.ask("POST", "/stash/copy", Some(start)).await.status, 200);
    work::finish_kind(&a, "stash");
    let s = one.ask("GET", "/stash", None).await.json();
    assert_eq!(s["copy"]["state"], "failed");
    assert!(s["copy"]["error"].as_str().unwrap().contains("API key"), "{s}");
    assert_eq!(a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM scenes", [], |r| r.get::<_, i64>(0))?)).unwrap(), 0);
    let _ = params![1];
}
