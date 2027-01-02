//! Looking up new scenes, with a made-up service that remembers everything it was asked.
use crate::lookup::{self, Ours, Tie};
use crate::services::{Print, SceneFound};
use crate::tests::Client;
use crate::work::{self, ByName, Gender, NewFiles};
use crate::{App, serve::Config};
use axum::{Router, extract::State, http::{HeaderMap, StatusCode}, response::{IntoResponse, Response}, routing::{get, post}};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub(crate) struct Told { questions: Vec<Value>, pictures_with_key: usize, pictures: usize, broken: bool, no_categories: bool, /** Knows the same scenes under other ids, a little differently */ other: bool }
pub(crate) type Box1 = Arc<Mutex<Told>>;
struct T { _t: tempfile::TempDir, a: Arc<App>, told: Box1, at: String, host: String }

fn person(id: &str, name: &str, gender: &str) -> Value {
    json!({"as": null, "performer": {"id": id, "name": name, "gender": gender, "birth_date": "1990-05-10", "height": 170, "measurements": {"band_size": 34, "cup_size": "C", "waist": 25, "hip": 36}, "breast_type": "NATURAL", "country": "SE",
        "aliases": [format!("{name} Other")], "urls": [{"url": "https://people.example/1"}], "images": if id == "p2" { json!([{"url": "HOST/picture?90", "width": 90, "height": 60}, {"url": "HOST/picture?70", "width": 70, "height": 100}, {"url": "HOST/picture?90", "width": 90, "height": 60}]) } else { json!([{"url": "HOST/picture", "width": 30, "height": 40}]) }, "merged_ids": ["old-".to_string() + id]}})
}
fn scenes() -> Vec<Value> {
    let s = |id: &str, title: &str, prints: Value, duration: i64, people: Vec<Value>| json!({"id": id, "title": title, "date": "2024-03-02", "details": "A day out", "duration": duration, "fingerprints": prints, "performers": people,
        "studio": {"id": "st1", "name": "Paper Kite", "aliases": [], "parent": {"id": "st0", "name": "Kites", "aliases": []}}, "tags": [{"id": "t1", "name": "Beach"}, {"id": "t2", "name": "Never heard of"}],
        "urls": [{"url": format!("https://scenes.example/{id}")}], "images": [{"url": "HOST/picture", "width": 400, "height": 300}]});
    let os = |h: &str, d: i64| json!([{"algorithm": "OSHASH", "hash": h, "duration": d}]);
    let ph = |h: &str, d: i64| json!([{"algorithm": "PHASH", "hash": h, "duration": d}]);
    vec![
        s("one", "Golden Morning", os("00000000000000a1", 100), 100, vec![person("p1", "Ada Birch", "FEMALE"), person("p2", "Nora Field", "FEMALE"), person("p3", "Felix Moor", "MALE")]),
        s("two-a", "Windy Road", ph("ff00000000000000", 200), 200, vec![]), s("two-b", "Windy Road again", ph("ff00000000000001", 201), 201, vec![person("p4", "Cleo", "FEMALE")]),
        s("named", "Quiet Harbour Letters", json!([]), 300, vec![person("p5", "Bea Linden", "FEMALE")]),
        s("late", "Late Train", ph("0f0f0f0f0f0f0f0f", 400), 400, vec![]),
    ]
}
async fn answer(State(b): State<Box1>, h: HeaderMap, q: axum::Json<Value>) -> Response {
    if h.get("apikey").is_none_or(|k| k != "good-key") { return (StatusCode::OK, axum::Json(json!({"errors": [{"message": "not authorized"}], "data": null}))).into_response(); }
    let mut told = b.lock().unwrap();
    if told.broken { return StatusCode::BAD_GATEWAY.into_response(); }
    told.questions.push(q.0["variables"].clone());
    let (text, v) = (q.0["query"].as_str().unwrap(), &q.0["variables"]);
    let at = format!("http://{}", h["host"].to_str().unwrap());
    let other = told.other;
    let give = |l: Vec<Value>| -> Value {
        let mut l: Value = serde_json::from_str(&Value::from(l).to_string().replace("HOST", &at)).unwrap();
        for s in l.as_array_mut().unwrap().iter_mut().filter(|_| other) {
            s["id"] = json!(format!("b-{}", s["id"].as_str().unwrap()));
            s["title"] = json!(format!("{} (b)", s["title"].as_str().unwrap()));
            s["code"] = json!("GM-1");
            for p in s["performers"].as_array_mut().unwrap() { p["performer"]["id"] = json!(format!("b-{}", p["performer"]["id"].as_str().unwrap())); p["performer"]["eye_color"] = json!("GREEN"); }
        }
        l
    };
    let near = |a: &str, b: &str| (u64::from_str_radix(a, 16).unwrap() ^ u64::from_str_radix(b, 16).unwrap()).count_ones() <= 8;
    let data = if text.contains("me{") { json!({"me": {"name": "x"}}) }
        else if text.contains("findScenesBySceneFingerprints") { json!({"findScenesBySceneFingerprints": v["f"].as_array().unwrap().iter().map(|f| give(scenes().into_iter().filter(|s| f.as_array().unwrap().iter().any(|p| s["fingerprints"].as_array().unwrap().iter().any(|x| x["algorithm"] == p["algorithm"] && (x["hash"] == p["hash"] || p["algorithm"] == "PHASH" && near(x["hash"].as_str().unwrap(), p["hash"].as_str().unwrap()))))).collect())).collect::<Vec<_>>()}) }
        else if text.contains("queryTags") {
            // A hundred and fifty tags, so it takes two pages; the one with a category is on the second.
            let mut all: Vec<Value> = (0..150).map(|i| match i {
                120 => json!({"id": "t1", "name": "Beach", "aliases": ["Seaside", "Shore"], "description": "Where the sand meets the water.", "category": {"id": "c1", "name": "Place", "group": "SCENE", "description": null}}),
                7 => json!({"id": "x7", "name": "Goth", "aliases": ["Gothic"], "category": {"id": "c2", "name": "Style", "group": "PEOPLE", "description": null}}),
                _ => json!({"id": format!("x{i}"), "name": format!("Made-up {i}"), "aliases": [], "category": null}) }).collect();
            if told.no_categories { for tag in &mut all { tag["category"] = Value::Null; } }
            let p = v["p"].as_u64().unwrap() as usize;
            json!({"queryTags": {"count": 150, "tags": all.iter().skip((p - 1) * 100).take(100).collect::<Vec<_>>()}})
        }
        else if text.contains("searchScene") { let w = v["t"].as_str().unwrap().to_lowercase(); json!({"searchScene": give(scenes().into_iter().filter(|s| w.split(' ').any(|w| w.len() > 4 && s["title"].as_str().unwrap().to_lowercase().contains(w))).collect())}) }
        else if text.contains("findPerformer") || text.contains("searchPerformer") {
            let all: Vec<Value> = scenes().into_iter().flat_map(|s| s["performers"].as_array().unwrap().clone()).map(|p| p["performer"].clone()).collect();
            let all: Vec<Value> = serde_json::from_str(&Value::from(all).to_string().replace("HOST", &at)).unwrap();
            let mut seen = std::collections::HashSet::new();
            let all: Vec<Value> = all.into_iter().filter(|p| seen.insert(p["id"].as_str().unwrap().to_string())).collect();
            if text.contains("findPerformer") { json!({"findPerformer": all.into_iter().find(|p| p["id"] == v["i"])}) }
            else { let w = v["t"].as_str().unwrap().to_lowercase(); json!({"searchPerformer": all.into_iter().filter(|p| p["name"].as_str().unwrap().to_lowercase().contains(&w)).collect::<Vec<_>>()}) }
        }
        else if text.contains("s0:findScene") {
            let one = |i: &str| scenes().into_iter().find(|s| s["id"] == i.trim_start_matches("b-")).map(|s| give(vec![s])[0].clone());
            Value::Object(v.as_object().unwrap().iter().map(|(k, i)| (format!("s{}", &k[1..]), json!(one(i.as_str().unwrap())))).collect())
        }
        else { json!({"findScene": scenes().into_iter().find(|s| s["id"] == v["i"].as_str().unwrap().trim_start_matches("b-")).map(|s| give(vec![s])[0].clone())}) };
    axum::Json(json!({"data": data})).into_response()
}
async fn picture(State(b): State<Box1>, axum::extract::RawQuery(wide): axum::extract::RawQuery, h: HeaderMap) -> Vec<u8> {
    let mut t = b.lock().unwrap();
    t.pictures += 1; t.pictures_with_key += h.contains_key("apikey") as usize;
    let mut out = std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(wide.map_or(600, |w| w.parse().unwrap()), 400).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// Six new scenes, of which the last is in a library that asks nobody.
async fn setup() -> T {
    let t = tempfile::tempdir().unwrap();
    let a = App::open(&t.path().join("data"), Config::default(), false).unwrap();
    *a.setup.lock().unwrap() = None;
    a.sign_in.store(false, std::sync::atomic::Ordering::Relaxed);
    a.db.write(|c| Ok(c.execute_batch("UPDATE sqlite_sequence SET seq=10 WHERE name='profiles'; INSERT INTO people(id,name,role,can_edit,created_at) VALUES(1,'One','admin',1,0),(2,'Two','member',1,0);
        INSERT INTO api_keys(person_id,name,hash,scope,created_at) SELECT 2,'k',x'00','edit',0;
        INSERT INTO libraries(id,name,lookups,everyone) VALUES(1,'All',1,1),(2,'Private',0,0); INSERT INTO library_people VALUES(2,1); INSERT INTO roots VALUES(1,1,'/a'),(2,2,'/b'); INSERT INTO folders VALUES(1,1,'',NULL),(2,2,'',NULL);
        INSERT INTO tags(id,name,created_at,updated_at) VALUES(1,'Beach',0,0); INSERT INTO performers(id,name,created_at,updated_at) VALUES(1,'Ada Birch',0,0),(2,'Cleo',0,0),(3,'Secret Person',0,0);")?)).unwrap();
    for (i, (name, d, oshash, phash)) in [("a.mp4", 100.0, "00000000000000a1", None), ("b.mp4", 200.0, "00000000000000b2", Some("ff00000000000000")), ("Bea Linden - Quiet Harbour Letters 1080p.mp4", 302.0, "00000000000000c3", Some("1234123412341234")),
        ("holiday.mp4", 50.0, "00000000000000d4", Some("5555555555555555")), ("e.mp4", 400.0, "00000000000000e5", None), ("secret.mp4", 100.0, "00000000000000a1", None)].into_iter().enumerate() {
        let i = i as i64 + 1;
        a.db.write(|c| {
            c.execute("INSERT INTO files(id,folder_id,name,size,mtime_ns,added_at,duration,height) VALUES(?1,?2,?3,1,0,0,?4,720)", (i, if i == 6 { 2 } else { 1 }, name, d))?;
            c.execute("INSERT INTO fingerprints(file_id,type,value) SELECT ?1,'oshash',?2 UNION ALL SELECT ?1,'phash',?3 WHERE ?3 IS NOT NULL", (i, oshash, phash))?;
            c.execute("INSERT INTO scenes(id,file_id,created_at,updated_at) VALUES(?1,?1,0,0)", [i])?;
            c.execute("INSERT INTO scene_files(scene_id,file_id) VALUES(?1,?1)", [i])?;
            lookup::found_new(c, i, NewFiles::No)
        }).unwrap();
    }
    a.names_changed().unwrap();
    let (told, host) = made_up(false).await;
    T { _t: t, a, told, at: format!("{host}/graphql"), host }
}
pub(crate) async fn made_up(other: bool) -> (Box1, String) {
    let told = Box1::new(Mutex::new(Told { other, ..Default::default() }));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", l.local_addr().unwrap());
    let r = Router::new().route("/graphql", post(answer)).route("/picture", get(picture)).route("/favicon.ico", get(picture)).with_state(told.clone());
    tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    (told, host)
}
impl T {
    async fn ask(&self, m: &str, p: &str, b: Value) -> (StatusCode, Value) { let r = Client::new(&self.a).ask(m, p, (m != "GET").then_some(b)).await; (r.status, if r.body.is_empty() { Value::Null } else { serde_json::from_slice(&r.body).unwrap_or_default() }) }
    async fn ok(&self, m: &str, p: &str, b: Value) -> Value { let (s, v) = self.ask(m, p, b).await; assert!(s.is_success(), "{m} {p}: {s} {v}"); v }
    async fn key(&self) { self.ok("PUT", "/services", json!({"endpoint": self.at, "key": "good-key"})).await; }
    async fn finish(&self) { let a = self.a.clone(); tokio::task::spawn_blocking(move || work::finish(&a)).await.unwrap(); }
    async fn look(&self, l: Value) -> Value { self.ok("POST", "/new-scenes/look-up", json!({"scenes": l})).await; self.finish().await; self.ok("GET", "/new-scenes", json!(null)).await }
    fn n(&self, sql: &str) -> i64 { self.a.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap() }
    fn sql(&self, sql: &str) { self.a.db.write(|c| Ok(c.execute_batch(sql)?)).unwrap(); }
}
fn of(v: &Value, id: i64) -> &Value { v["scenes"].as_array().unwrap().iter().find(|s| s["scene"]["id"] == id).unwrap_or(&Value::Null) }

#[tokio::test(flavor = "multi_thread")]
async fn keys_are_tried_and_never_told() {
    let t = setup().await;
    assert_eq!(t.ask("POST", "/new-scenes/look-up", json!({"scenes": [1]})).await.1["error"]["code"], "no_service");
    for (at, key, says) in [(t.at.as_str(), "bad-key", "doesn't accept the key"), ("http://stashdb.org/graphql", "good-key", "https://"), (&t.at, "two words", "isn't a key"), ("http://127.0.0.1:1/graphql", "good-key", "can't be reached")] {
        let (s, v) = t.ask("PUT", "/services", json!({"endpoint": at, "key": key})).await;
        assert!(s == 400 && v["error"]["field"] == "key" && v["error"]["message"].as_str().unwrap().contains(says), "{at} {v}");
    }
    assert!(!t.a.data.join("secrets.toml").exists(), "only a key that works is kept");
    t.key().await; t.key().await;
    let all = t.ok("GET", "/services", json!(null)).await;
    assert_eq!((all.as_array().unwrap().len(), &all[0]["has_key"], &all[1]["name"], &all[1]["has_key"]), (4, &json!(true), &json!("StashDB"), &json!(false)));
    assert!(!all.to_string().contains("good-key") && t.n("SELECT count(*) FROM server_settings WHERE value LIKE '%good-key%'") == 0);
    #[cfg(unix)]
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(t.a.data.join("secrets.toml")).unwrap().permissions()) & 0o777, 0o600, "nobody else here reads it");
    let left = t.ok("DELETE", &format!("/services?endpoint={}", t.at), json!(null)).await;
    assert_eq!(left.as_array().unwrap().len(), 3);
    t.ok("DELETE", "/services?endpoint=x", json!(null)).await;
    std::fs::write(t.a.data.join("secrets.toml"), "service = good-key").unwrap();
    let (s, v) = t.ask("GET", "/services", json!(null)).await;
    assert!(!s.is_success() && !v.to_string().contains("good-key"), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn certain_ones_are_filled_in_and_can_be_undone() {
    let t = setup().await;
    t.key().await;
    assert_eq!(t.ok("GET", "/new-scenes/count", json!(null)).await["scenes"], 6);
    // The automatic cover may go; a title someone wrote may not.
    t.sql("INSERT INTO pictures VALUES('aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',1,1,1); UPDATE scenes SET cover='aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',director='Me' WHERE id=1; INSERT INTO sources VALUES('scene',1,'cover','file',0)");
    let v = t.look(json!([1, 2, 3, 4, 5, 6])).await;
    let states: Vec<&str> = (1..=6).map(|i| of(&v, i)["state"].as_str().unwrap()).collect();
    assert_eq!(states, ["done", "choice", "done", "nothing", "nothing", "new"], "{v}");
    let said = |i: i64| of(&v, i)["services"].as_array().unwrap().iter().map(|x| x["state"].as_str().unwrap().to_string()).collect::<Vec<_>>().join(" ");
    assert_eq!((said(1), said(2), said(4), said(6)), ("used".into(), "found".into(), "nothing".into(), String::new()), "what each service did");
    assert_eq!(of(&v, 1)["services"][0]["page"], json!(format!("{}/scenes/one", t.host)));
    assert_eq!(t.ok("GET", "/scenes/1", json!(null)).await["services"][0]["page"], json!(format!("{}/scenes/one", t.host)));
    assert_eq!((of(&v, 6)["askable"].as_bool(), &v["last"]["scenes"], &v["last"]["performers"]), (Some(false), &json!(2), &json!(["Bea Linden", "Nora Field", "Felix Moor"])));
    {
        let told = t.told.lock().unwrap();
        // Fingerprints, and cleaned up names for what they didn't find. Nothing about the library that asks nobody.
        let asked = told.questions.iter().map(|q| q.to_string()).collect::<Vec<_>>().join("\n");
        assert!(asked.contains("Bea Linden Quiet Harbour Letters") && !asked.contains("1080p") && !asked.contains("secret") && !asked.contains("/a"), "{asked}");
        assert_eq!(asked.matches("00000000000000a1").count(), 1, "{asked}");
        assert!(told.pictures >= 4 && told.pictures_with_key == 0, "the key only goes to the service itself");
    }
    let s = t.ok("GET", "/scenes/1", json!(null)).await;
    assert_eq!((&s["title"], &s["date"], &s["studio"]["name"], s["cast"].as_array().map(Vec::len)), (&json!("Golden Morning"), &json!("2024-03-02"), &json!("Paper Kite"), Some(3)), "{s}");
    assert_eq!(t.n("SELECT count(*) FROM performers WHERE name='Ada Birch' AND birthdate='1990-05-10' AND cup='C' AND picture IS NOT NULL"), 1, "someone with the same name who isn't tied to anyone else is the same, and gets what was empty");
    assert_eq!(t.n("SELECT count(*) FROM scenes WHERE id=1 AND cover<>'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' AND director='Me'"), 1);
    assert_eq!(t.n("SELECT count(*) FROM performers WHERE name='Nora Field' AND bust=34 AND cup='C' AND breast_type='Natural' AND picture IS NOT NULL AND birthdate='1990-05-10'"), 1);
    assert_eq!((t.n("SELECT count(*) FROM tags"), t.n("SELECT count(*) FROM scene_tags WHERE scene_id=1"), t.n("SELECT count(*) FROM studios WHERE parent_id IS NOT NULL")), (1, 1, 1), "unknown tags aren't added");
    assert_eq!(t.ok("GET", "/search?q=nora", json!(null)).await["scenes"]["total"], 1, "and it is found at once");
    let run = v["last"]["run"].as_i64().unwrap();
    // One of them, after someone gave it another title: that stays.
    t.sql("UPDATE scenes SET title='Mine' WHERE id=1");
    assert_eq!(t.ok("POST", &format!("/runs/{run}/undo"), json!({"scenes": [1]})).await["scenes"], 1);
    let s = t.ok("GET", "/scenes/1", json!(null)).await;
    assert_eq!((&s["title"], &s["studio"], s["cast"].as_array().map(Vec::len), &s["cover"]), (&json!("Mine"), &json!(null), Some(0), &json!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")), "{s}");
    assert_eq!((t.n("SELECT count(*) FROM performers WHERE name IN ('Nora Field','Felix Moor')"), t.n("SELECT count(*) FROM performers WHERE name='Bea Linden'"), t.n("SELECT count(*) FROM studios")), (0, 1, 2), "what the other scene uses stays");
    let v = t.ok("GET", "/new-scenes", json!(null)).await;
    assert_eq!((&of(&v, 1)["state"], &of(&v, 3)["state"]), (&json!("ready"), &json!("done")));
    // Then all of it, as if it never happened.
    t.ok("POST", &format!("/runs/{run}/undo"), json!({})).await;
    assert_eq!(t.n("SELECT count(*) FROM performers WHERE birthdate IS NULL AND cup IS NULL AND picture IS NULL"), 3);
    assert_eq!((t.n("SELECT count(*) FROM performers"), t.n("SELECT count(*) FROM studios"), t.n("SELECT count(*) FROM external_ids"), t.n("SELECT count(*) FROM links"), t.n("SELECT count(*) FROM runs WHERE undone_at IS NULL")), (3, 0, 0, 0, 0));
    assert_eq!(t.ask("POST", &format!("/runs/{run}/undo"), json!({})).await.0, 404);
    assert_eq!(t.ok("GET", "/new-scenes", json!(null)).await["last"], json!(null));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_decides_what_is_unclear() {
    let t = setup().await;
    t.key().await;
    let v = t.look(json!([2, 4])).await;
    let m = of(&v, 2)["matches"].clone();
    let b = m.as_array().unwrap().iter().find(|m| m["title"] == "Windy Road again").unwrap().clone();
    assert_eq!((m.as_array().unwrap().len(), &b["why"], &b["sure"], &b["performers"][0]["state"], &b["performers"][0]["here"][0]["name"], &b["tags"], &b["other_tags"]), (2, &json!("the same pictures and length"), &json!(false), &json!("unclear"), &json!("Cleo"), &json!(["Beach"]), &json!(1)), "{m}");
    let pic = async |q: &str| Client::new(&t.a).ask("GET", &format!("/matches/{}/picture{q}", b["id"]), None).await;
    for q in ["", "?person=p4", "?person=p4"] { assert_eq!(&pic(q).await.body[8..12], b"WEBP"); }
    assert_eq!((pic("?person=nobody").await.status, t.told.lock().unwrap().pictures), (StatusCode::NOT_FOUND, 1), "the same picture is loaded once");
    // Without saying who it is nothing happens.
    let add = async |x: Value| { t.ok("POST", "/new-scenes/add", json!({"scenes": [x]})).await; t.finish().await; t.ok("GET", "/new-scenes", json!(null)).await };
    assert_eq!(of(&add(json!({"scene": 2})).await, 2)["note"], "choose which one it is");
    assert_eq!(of(&add(json!({"scene": 2, "match": b["id"]})).await, 2)["note"], "Say who Cleo is");
    assert_eq!(of(&add(json!({"scene": 2, "match": b["id"], "people": {"p4": "x"}})).await, 2)["note"], "an id, new or no");
    assert_eq!(t.ask("POST", "/new-scenes/add", json!({"scenes": [{"scene": 2, "people": {"p4": "99"}}]})).await.0, 404);
    let v = add(json!({"scene": 2, "match": b["id"], "people": {"p4": "2"}})).await;
    assert_eq!((&of(&v, 2)["state"], &of(&v, 2)["note"]), (&json!("done"), &json!("Chosen by you")));
    assert_eq!(t.n("SELECT performer_id FROM scene_performers WHERE scene_id=2"), 2);
    // Known by the service from now on, also under an id that was merged.
    t.sql("UPDATE external_ids SET id='old-p4' WHERE kind='performer'");
    let found = |id: &str, name: &str, gender: &str| crate::services::PersonFound { id: id.into(), merged: vec![format!("old-{id}")], name: name.into(), gender: Some(gender.into()), ..Default::default() };
    let whom = |p: &crate::services::PersonFound, leave: &[Gender]| t.a.db.read(|c| lookup::whom(c, &t.at, p, leave)).unwrap();
    use lookup::Whom::*;
    assert_eq!((whom(&found("p4", "Someone", "FEMALE"), &[]), whom(&found("p9", "Cleo", "FEMALE"), &[])), (Here(2), New), "a namesake who is tied to another record is someone else");
    // A service can have one person twice: with the same day of birth too, someone says whether it is them.
    let born = |id: &str, name: &str, day: &str| crate::services::PersonFound { birthdate: Some(day.into()), ..found(id, name, "FEMALE") };
    t.sql("UPDATE performers SET birthdate='1990-05-10' WHERE id=2");
    assert_eq!((whom(&born("p9", "Cleo", "1990-05-10"), &[]), whom(&born("p9", "Cleo", "1990"), &[]), whom(&born("p9", "Cleo", "1991-05-10"), &[]), whom(&born("p9", "Cleo Fern", "1990-05-10"), &[])), (Unclear(vec![2]), New, New, New));
    t.sql("INSERT INTO aliases VALUES('performer',2,'Cleo Fern')");
    assert_eq!(whom(&born("p9", "Cleo Fern", "1990-05-10"), &[]), New, "a sister whose name is another name of someone here");
    t.sql("DELETE FROM aliases WHERE item=2 AND alias='Cleo Fern'");
    let men = [Gender::Male, Gender::NonBinary];
    assert_eq!((whom(&found("m", "Some Man", "MALE"), &men), whom(&found("m", "Some One", "NON_BINARY"), &men), whom(&found("m", "Some Man", "MALE"), &[]), whom(&found("a", "Ada Birch", "FEMALE"), &[Gender::Female]), whom(&found("p4", "Someone", "FEMALE"), &[Gender::Female])), (Left, Left, New, Left, Left), "also someone who is here already");

    // Other words, a link, and words that find nothing.
    let search = async |w: &str| t.ask("POST", "/new-scenes/4/search", json!({"words": w})).await;
    let (_, l) = search("golden").await;
    assert_eq!((l.as_array().unwrap().len(), &l[0]["sure"], &l[0]["why"]), (1, &json!(false), &json!("50 seconds longer than yours")), "{l}");
    assert_eq!(search(&format!("{}/scenes/late", t.host)).await.1[0]["title"], "Late Train");
    assert_eq!(search(&format!("{}/scenes/none", t.host)).await.1, json!([]));
    for (w, says) in [("https://elsewhere.example/scenes/1", "isn't a link to a service"), (&format!("{}/performers/1", t.host), "isn't a link to a scene"), ("x", "a few words")] { let (s, v) = search(w).await; assert!(s == 400 && v["error"]["message"].as_str().unwrap().contains(says), "{v}"); }
    search("zzzzzz").await;
    assert_eq!(of(&t.ok("GET", "/new-scenes", json!(null)).await, 4)["note"], "Nothing found for those words");
    for on in [true, false] { t.ok("PATCH", "/libraries/2", json!({"lookups": on})).await; assert_eq!(of(&t.ok("GET", "/new-scenes", json!(null)).await, 6)["askable"], on); }
    assert!(t.ask("POST", "/new-scenes/6/search", json!({"words": "golden"})).await.1["error"]["message"].as_str().unwrap().contains("doesn't ask"));
    // The first suggestion for everything, if someone says so.
    search("golden").await;
    t.ok("POST", "/new-scenes/add", json!({"scenes": [{"scene": 4, "people": {"p2": "no"}}], "first": true})).await;
    t.finish().await;
    assert_eq!((t.n("SELECT count(*) FROM scenes WHERE id=4 AND title='Golden Morning'"), t.n("SELECT count(*) FROM performers WHERE name='Nora Field'")), (1, 0));
    t.ok("POST", "/new-scenes/leave", json!({"scenes": [1, 3, 5]})).await;
    assert_eq!((t.ok("GET", "/new-scenes/count", json!(null)).await["scenes"].as_i64(), t.n("SELECT count(*) FROM scenes")), (Some(1), 6));
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_scan_as_the_settings_say() {
    let t = setup().await;
    let again = |then: NewFiles| t.a.db.write(|c| { c.execute_batch("DELETE FROM new_scenes; DELETE FROM matches")?; for i in 1..=6 { lookup::found_new(c, i, then)?; } Ok(()) }).unwrap();
    // No service: nothing fails, they just wait.
    again(NewFiles::Auto); t.finish().await;
    assert_eq!((t.n("SELECT count(*) FROM new_scenes WHERE state='new'"), t.n("SELECT count(*) FROM jobs")), (6, 0));
    t.key().await;
    t.finish().await; // its list of tags
    t.told.lock().unwrap().questions.clear();
    again(NewFiles::No); t.finish().await;
    assert!(t.told.lock().unwrap().questions.is_empty(), "nobody is asked unless someone wants that");
    again(NewFiles::Ask); t.finish().await;
    let v = t.ok("GET", "/new-scenes", json!(null)).await;
    assert_eq!((&of(&v, 1)["state"], t.n("SELECT count(*) FROM scenes WHERE title IS NOT NULL")), (&json!("ready"), 0), "looked up, not filled in");
    // While its pictures still have to be made, a scene is asked once by its file, and again after.
    t.sql("INSERT INTO jobs(kind,item,created_at,run_after) VALUES('pictures',5,0,99999999999)");
    again(NewFiles::Auto); t.finish().await;
    let v = t.ok("GET", "/new-scenes", json!(null)).await;
    assert!(of(&v, 5)["state"] == "asked" && of(&v, 5)["note"].as_str().unwrap().contains("asked again") && of(&v, 1)["state"] == "done", "{v}");
    t.sql("DELETE FROM jobs; INSERT INTO fingerprints(file_id,type,value) VALUES(5,'phash','0f0f0f0f0f0f0f0f')");
    lookup::pictures_done(&t.a, 5).unwrap(); t.finish().await;
    assert_eq!(t.n("SELECT count(*) FROM scenes WHERE id=5 AND title='Late Train'"), 1);
    lookup::pictures_done(&t.a, 5).unwrap();
    assert_eq!(t.n("SELECT count(*) FROM jobs"), 0);
    // Only suggesting by name, or not at all.
    for (names, state) in [(ByName::Ask, "choice"), (ByName::No, "nothing")] { t.a.work.settings.lock().unwrap().names = names; again(NewFiles::Auto); t.sql("UPDATE scenes SET title=NULL"); t.finish().await; assert_eq!(of(&t.ok("GET", "/new-scenes", json!(null)).await, 3)["state"], state); }
    // A service that is down: it's said, and tried again later.
    t.told.lock().unwrap().broken = true;
    t.ok("POST", "/new-scenes/look-up", json!({"scenes": [2, 4]})).await; t.finish().await;
    let v = t.ok("GET", "/new-scenes", json!(null)).await;
    assert!(v["trouble"].as_str().unwrap().contains("error 502") && of(&v, 2)["state"] == "asked", "{v}");
    t.told.lock().unwrap().broken = false;
    t.sql("UPDATE jobs SET run_after=0"); t.finish().await;
    let v = t.ok("GET", "/new-scenes", json!(null)).await;
    assert_eq!((&v["trouble"], &of(&v, 2)["state"]), (&json!(null), &json!("choice")));
}

#[tokio::test(flavor = "multi_thread")]
async fn others_learn_nothing_about_what_is_hidden() {
    let t = setup().await;
    t.key().await;
    t.sql("INSERT INTO scene_performers VALUES(6,2)");
    t.a.names_changed().unwrap();
    t.look(json!([1, 2])).await;
    t.a.db.write(|c| Ok(c.execute("UPDATE api_keys SET hash=?1", [crate::auth::hash("alc_two")])?)).unwrap();
    let two = Client { key: Some("alc_two".into()), ..Client::new(&t.a) };
    let v: Value = two.ask("GET", "/new-scenes", None).await.json();
    assert!(of(&v, 6).is_null());
    let p = of(&v, 2)["matches"].as_array().unwrap().iter().flat_map(|m| m["performers"].as_array().unwrap()).next().unwrap().clone();
    assert_eq!(p["here"], json!([]), "Cleo is only in a library they can't see");
    assert_eq!(two.ask("POST", "/new-scenes/add", Some(json!({"scenes": [{"scene": 2, "people": {"p4": "3"}}]}))).await.status, 404);
    assert_eq!(two.ask("PUT", "/services", Some(json!({"endpoint": t.at, "key": "good-key"}))).await.status, 403);
    // A run that also changed what they can't see isn't theirs to undo.
    let run = v["last"]["run"].as_i64().unwrap();
    t.sql(&format!("INSERT INTO changes VALUES({run},'scene',6,'title','null',NULL,'\"x\"')"));
    assert_eq!((two.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status, two.ask("GET", "/new-scenes", None).await.json()["last"].clone()), (StatusCode::NOT_FOUND, json!(null)));
}

#[test]
fn what_is_certain() {
    let ours = |name: &str| Ours { oshash: Some("a1".into()), phash: Some("ff".into()), duration: Some(100.0), name: name.into() };
    let scene = |d: f64, prints: &[(&str, &str, f64)]| SceneFound { id: "x".into(), duration: Some(d), prints: prints.iter().map(|p| Print { algorithm: p.0.into(), hash: p.1.into(), duration: Some(p.2) }).collect(), ..Default::default() };
    for (d, print, want) in [(100.0, ("OSHASH", "A1", 100.4), Tie::File), (100.0, ("OSHASH", "a1", 103.0), Tie::None), (103.0, ("PHASH", "fe", 104.0), Tie::Pictures), (100.0, ("PHASH", "fe", 106.0), Tie::None), (100.0, ("PHASH", "ff00000000000000", 100.0), Tie::None),
        (1900.0, ("PHASH", "ff", 100.0), Tie::None), (100.0, ("MD5", "a1", 100.0), Tie::None), (100.0, ("PHASH", "odd", 100.0), Tie::None)] { assert_eq!(lookup::by_prints(&ours("x"), &scene(d, &[print])), want, "{d} {print:?}"); }
    let mut s = scene(102.0, &[]);
    (s.title, s.date) = (Some("The Windy Road to Town".into()), Some("2024-03-02".into()));
    s.studio = Some(crate::services::Named { name: "Paper Kite".into(), ..Default::default() });
    s.performers = vec![crate::services::PersonFound { name: "Zoë Vale".into(), ..Default::default() }];
    for (name, want) in [("paperkite.24.03.02.zoe.vale.mp4", true), ("PaperKite - 02.03.24 - Windy Road Town.mkv", true), ("Zoe Vale - Windy Road to Town.mp4", true), ("Zoe Vale.mp4", false), ("PaperKite 2024-03-02.mp4", false), ("windy road town.mp4", false), ("paperkite.23.03.02.zoe.vale.mp4", false)] { assert_eq!(lookup::by_name(&ours(name), &s), want, "{name}"); }
    s.duration = Some(110.0);
    assert!(!lookup::by_name(&ours("Zoe Vale - Windy Road to Town.mp4"), &s), "another length is another scene");
    assert_eq!(lookup::search_words("[site] Zoe.Vale_Windy.Road.XXX.1080p.x265-GRP.mp4"), "Zoe Vale Windy Road GRP");
}

#[tokio::test(flavor = "multi_thread")]
async fn several_services_in_the_order_given() {
    let t = setup().await;
    let (_, other) = made_up(true).await;
    let other = format!("{other}/graphql");
    t.key().await;
    t.ok("PUT", "/services", json!({"endpoint": other, "key": "good-key"})).await;
    // The first fills in, the other only what is still empty, also about people.
    let v = t.look(json!([1])).await;
    assert!(of(&v, 1)["note"].as_str().unwrap().contains(", more from "), "{v}");
    let s = t.ok("GET", "/scenes/1", json!(null)).await;
    assert_eq!((&s["title"], &s["code"]), (&json!("Golden Morning"), &json!("GM-1")), "{s}");
    assert_eq!((t.n("SELECT count(*) FROM performers WHERE eye_color='Green'"), t.n("SELECT count(*) FROM performers"), t.n("SELECT count(*) FROM external_ids WHERE kind='scene'")), (3, 5, 2));
    // The other first, from now on.
    let all = t.ok("PUT", "/services/order", json!({"endpoints": [other]})).await;
    assert_eq!((&all[0]["endpoint"], &all[1]["endpoint"]), (&json!(other), &json!(t.at)));
    t.ok("POST", &format!("/runs/{}/undo", v["last"]["run"]), json!({})).await;
    assert_eq!(t.n("SELECT count(*) FROM performers WHERE eye_color IS NOT NULL"), 0);
    t.look(json!([1])).await;
    assert_eq!(t.ok("GET", "/scenes/1", json!(null)).await["title"], "Golden Morning (b)");
    // A new key goes last.
    t.ok("DELETE", &format!("/services?endpoint={}", t.at), json!(null)).await; t.key().await;
    assert_eq!(t.ok("GET", "/services", json!(null)).await[1]["endpoint"], json!(t.at));
}

/// A run over many scenes has nobody to ask, so someone with the same name and day of birth is the one who is here.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_makes_nobody_twice() {
    let t = setup().await;
    t.key().await;
    t.sql("DELETE FROM new_scenes");
    t.ok("POST", "/services/link", json!({"endpoint": t.at})).await;
    t.finish().await;
    let (people, in_it) = (t.n("SELECT count(*) FROM performers"), t.n("SELECT count(*) FROM scene_performers WHERE scene_id=1"));
    assert!(in_it > 1);
    // The same scene and people, all under other ids at the same service.
    t.told.lock().unwrap().other = true;
    t.sql("DELETE FROM scene_performers WHERE scene_id=1; DELETE FROM external_ids WHERE kind='scene'");
    t.ok("POST", "/services/link", json!({"endpoint": t.at})).await;
    t.finish().await;
    assert_eq!((t.n("SELECT count(*) FROM performers"), t.n("SELECT count(*) FROM scene_performers WHERE scene_id=1"), t.n("SELECT count(*) FROM external_ids WHERE kind='performer' AND id='b-p1'")), (people, in_it, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rest_of_the_library_is_linked() {
    let t = setup().await;
    assert_eq!(t.ask("POST", "/services/link", json!({"endpoint": t.at})).await.0, 409);
    t.key().await;
    // New scenes wait on their own page; the others are what was there before.
    t.sql("DELETE FROM new_scenes WHERE scene_id<>5");
    assert_eq!(t.ok("GET", "/services", json!(null)).await[0]["unlinked"], 4);
    let v = t.ok("POST", "/services/link", json!({"endpoint": t.at})).await;
    assert_eq!(v[0]["linking"], json!(null), "it waits for its turn");
    t.finish().await;
    let v = t.ok("GET", "/services", json!(null)).await;
    assert_eq!((&v[0]["unlinked"], &v[0]["linked"]["scenes"]), (&json!(3), &json!(1)), "{v}");
    assert!(!t.told.lock().unwrap().questions.iter().any(|q| q.get("t").is_some()), "never by name");
    let s = t.ok("GET", "/scenes/1", json!(null)).await;
    assert_eq!((&s["title"], &s["services"][0]["name"]), (&json!("Golden Morning"), &json!("127.0.0.1")));
    t.ok("POST", &format!("/runs/{}/undo", v[0]["linked"]["run"]), json!({})).await;
    let v = t.ok("GET", "/services", json!(null)).await;
    assert_eq!((&v[0]["unlinked"], &v[0]["linked"]), (&json!(4), &json!(null)));
    // Someone who can't see a scene doesn't hear of it, and a key that is gone ends it quietly.
    let mut all = crate::services::all(&t.a).unwrap();
    lookup::link_state(&t.a, &crate::index::Viewer { profile: 12, libraries: Some(vec![2]), edits: false, within: None }, &mut all).unwrap();
    assert_eq!(all[0].unlinked, 0);
    t.ok("POST", "/services/link", json!({"endpoint": t.at})).await;
    t.ok("DELETE", &format!("/services?endpoint={}", t.at), json!(null)).await;
    t.finish().await;
    assert_eq!(t.n("SELECT count(*) FROM external_ids"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scene_is_looked_up_from_its_page() {
    let t = setup().await;
    assert_eq!((t.ask("POST", "/scenes/1/look-up", json!({})).await.0, &t.ok("GET", "/scenes/1", json!(null)).await["unknown_to"]), (StatusCode::CONFLICT, &json!([])));
    t.key().await;
    // Scenes that were there before, not new ones.
    t.sql("DELETE FROM new_scenes");
    assert_eq!(t.ok("GET", "/scenes/1", json!(null)).await["unknown_to"], json!(["127.0.0.1"]));
    let v = t.ok("POST", "/scenes/1/look-up", json!({})).await;
    assert!(v["run"].is_i64() && v["matches"] == json!([]), "{v}");
    assert_eq!(v["services"], json!([{"name": "127.0.0.1", "state": "used", "page": format!("{}/scenes/one", t.host)}]));
    let s = t.ok("GET", "/scenes/1", json!(null)).await;
    assert_eq!((&s["title"], &s["unknown_to"]), (&json!("Golden Morning"), &json!([])));
    assert_eq!(t.ok("POST", "/scenes/1/look-up", json!({})).await["services"], json!([]), "nobody is left to ask");
    assert_eq!(t.ok("GET", "/new-scenes", json!(null)).await["last"], json!(null), "it isn't a new scene");
    // Two that could be it: someone chooses.
    let v = t.ok("POST", "/scenes/2/look-up", json!({})).await;
    assert_eq!((&v["run"], v["matches"].as_array().unwrap().len(), &v["services"][0]["state"]), (&json!(null), 2, &json!("found")), "{v}");
    let road = v["matches"].as_array().unwrap().iter().find(|m| m["title"] == "Windy Road").unwrap()["id"].clone();
    assert_eq!(t.ask("POST", "/scenes/2/use", json!({"match": 999})).await.0, 404);
    assert_eq!(t.ask("POST", "/scenes/1/use", json!({"match": road})).await.0, 404, "a match of another scene");
    let v = t.ok("POST", "/scenes/2/use", json!({"match": road})).await;
    assert_eq!((&v["services"][0]["state"], t.n("SELECT count(*) FROM matches WHERE item=2 AND state='open'")), (&json!("used"), 0));
    assert_eq!(t.ok("GET", "/scenes/2", json!(null)).await["title"], "Windy Road");
    t.ok("POST", &format!("/runs/{}/undo", v["run"]), json!({"scenes": [2]})).await;
    let s = t.ok("GET", "/scenes/2", json!(null)).await;
    assert_eq!((&s["title"], &s["unknown_to"]), (&json!("b"), &json!(["127.0.0.1"])));
    // Other words, and a library that asks nobody.
    let v = t.ok("POST", "/scenes/4/look-up", json!({"words": "golden"})).await;
    assert_eq!((&v["matches"][0]["title"], &v["matches"][0]["sure"], &v["run"]), (&json!("Golden Morning"), &json!(false), &json!(null)));
    assert!(t.ask("POST", "/scenes/6/look-up", json!({})).await.1["error"]["message"].as_str().unwrap().contains("doesn't ask"));
    assert_eq!(t.ok("GET", "/scenes/6", json!(null)).await["unknown_to"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn icons_of_linked_sites_only_when_allowed() {
    let t = setup().await;
    let host = t.host.trim_start_matches("http://").to_string();
    t.sql(&format!("INSERT INTO links(kind,item,position,url) VALUES('scene',1,0,'http://{host}/scenes/one'),('scene',6,0,'https://hidden.example/x')"));
    let icon = async |h: &str| Client::new(&t.a).ask("GET", &format!("/link-icon?host={h}"), None).await;
    t.ok("PATCH", "/settings", json!({"link_icons": false})).await;
    assert_eq!(icon(&host).await.status, StatusCode::NOT_FOUND, "not when the settings say no");
    t.ok("PATCH", "/settings", json!({"link_icons": true})).await;
    for _ in 0..2 { let r = icon(&host).await; assert_eq!(r.status, StatusCode::OK); assert_eq!(image::load_from_memory(&r.body).unwrap().width(), 32); }
    assert_eq!(t.told.lock().unwrap().pictures, 1, "asked once");
    assert_eq!(icon("nowhere.example").await.status, StatusCode::NOT_FOUND, "no scene links there");
    let hidden = crate::icons::of(&t.a, &crate::index::Viewer { profile: 12, libraries: Some(vec![1]), edits: false, within: None }, "hidden.example").unwrap();
    assert!(hidden.is_none(), "someone who can't see the scene");
    // A site without favicon.ico: the icon its front page names; and one that names none has none.
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbaImage::new(16, 16).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let png = png.into_inner();
    let site = Router::new().route("/", get(|| async { axum::response::Html("<html><head><LINK href='/i/me.png' rel=\"icon\"></head></html>") }))
        .route("/i/me.png", get(move || async move { png }));
    let plain = Router::new().route("/", get(|| async { "nothing here" }));
    let mut hosts = vec![];
    for r in [site, plain] {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        hosts.push(l.local_addr().unwrap().to_string());
        tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    }
    t.sql(&format!("INSERT INTO links(kind,item,position,url) VALUES('scene',1,1,'http://{}/a'),('scene',1,2,'http://{}/b')", hosts[0], hosts[1]));
    let r = icon(&hosts[0]).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(image::load_from_memory(&r.body).unwrap().width(), 32);
    let r = icon(&hosts[1]).await;
    assert_eq!((r.status, r.headers["cache-control"].to_str().unwrap()), (StatusCode::NOT_FOUND, "private, max-age=86400"), "the browser needn't ask at every visit");
}

#[tokio::test(flavor = "multi_thread")]
async fn tags_get_their_categories() {
    let t = setup().await;
    assert_eq!(t.ask("POST", "/tags/categories", json!(null)).await.0, StatusCode::CONFLICT);
    t.key().await;
    t.sql(&format!("INSERT INTO tags(id,name,created_at,updated_at) VALUES(2,'Sunny',0,0); INSERT INTO external_ids(kind,item,service,id) VALUES('tag',1,'{0}','t1'),('tag',2,'{0}','t2'); INSERT INTO scene_tags(scene_id,tag_id) VALUES(1,1),(1,2)", t.at));
    assert_eq!(t.ok("GET", "/tags/categories", json!(null)).await, json!({"tags": 2, "sorted": 0, "categories": 0, "working": false}));
    // Tags a service knows are asked about by themselves, once.
    lookup::sort_new_tags(&t.a).unwrap();
    t.finish().await;
    assert_eq!(t.ok("GET", "/tags/categories", json!(null)).await, json!({"tags": 2, "sorted": 1, "categories": 1, "working": false}));
    let asked = || t.told.lock().unwrap().questions.len();
    let before = asked();
    lookup::sort_new_tags(&t.a).unwrap();
    t.finish().await;
    assert_eq!(asked(), before, "not again, also for the one without a category");
    t.ok("POST", "/tags/categories", json!(null)).await;
    t.finish().await;
    assert_eq!(asked(), before + 2, "unless someone asks");
    let s = t.ok("GET", "/scenes/1", json!(null)).await;
    assert_eq!((&s["tags"][0]["category"], &s["tags"][0]["category_group"], &s["tags"][1]["category"]), (&json!("Place"), &json!("SCENE"), &Value::Null), "{s}");
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_keeps_a_tag_used_only_as_a_secondary_moment_tag() {
    let t = setup().await;
    let v = t.ok("PATCH", "/scenes/1", json!({"tags": [{"name": "Fresh tag"}]})).await;
    let tag = t.n("SELECT id FROM tags WHERE name='Fresh tag'");
    t.ok("POST", "/moments", json!({"scene": 1, "seconds": 1, "tags": [1, tag]})).await;
    t.ok("POST", &format!("/runs/{}/undo", v["run"]), json!({})).await;
    assert_eq!(t.n("SELECT count(*) FROM marker_tags JOIN tags ON tags.id=tag_id WHERE name='Fresh tag'"), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scene_is_changed_by_hand() {
    let t = setup().await;
    let edit = async |id: i64, b: Value| t.ask("PATCH", &format!("/scenes/{id}"), b).await;
    let (s, v) = edit(1, json!({"title": " Mine ", "date": "2024-05", "details": "About it", "tags": [1, {"name": "Fresh tag"}], "performers": [1, {"name": "New Person"}, {"name": "cleo"}], "studio": {"name": "Own Studio"}, "links": ["https://a.example/x", "https://a.example/x"], "organized": true})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let names = |l: &Value| l.as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let sc = &v["scene"];
    assert_eq!((&sc["title"], &sc["date"], &sc["studio"]["name"], &sc["links"], &sc["organized"]), (&json!("Mine"), &json!("2024-05"), &json!("Own Studio"), &json!(["https://a.example/x"]), &json!(true)));
    assert_eq!((names(&sc["tags"]), names(&sc["cast"])), (vec!["Beach".to_string(), "Fresh tag".into()], vec!["Ada Birch".to_string(), "Cleo".into(), "New Person".into()]), "someone of that name is meant, not a second one");
    assert_eq!(t.n("SELECT count(*) FROM sources WHERE kind='scene' AND item=1 AND field='title' AND source='person 1'"), 1);
    assert_eq!(edit(1, json!({"title": "Mine"})).await.1["run"], Value::Null, "nothing changed");
    for (b, field) in [(json!({"date": "May 2024"}), "date"), (json!({"links": ["ftp://x"]}), "links"), (json!({"tags": [{"name": ""}]}), "tags"), (json!({"studio": {"found": "st1"}}), "studio")] {
        let (s, v) = edit(1, b).await; assert_eq!((s, &v["error"]["field"]), (StatusCode::BAD_REQUEST, &json!(field)), "{v}");
    }
    assert_eq!(edit(1, json!({"performers": [999]})).await.0, StatusCode::NOT_FOUND);
    let own = t.n("SELECT id FROM studios WHERE name='Own Studio'");
    assert_eq!(edit(2, json!({"studio": own})).await.1["scene"]["studio"]["name"], "Own Studio", "one that is here, by its id");
    t.ok("POST", &format!("/runs/{}/undo", t.n("SELECT max(id) FROM runs")), json!({})).await;
    assert_eq!(edit(99, json!({"title": "x"})).await.0, StatusCode::NOT_FOUND);
    // All of it goes back at once, with what it made.
    t.ok("POST", &format!("/runs/{}/undo", v["run"]), json!({})).await;
    let sc = t.ok("GET", "/scenes/1", json!(null)).await;
    assert_eq!((&sc["title"], &sc["studio"], sc["cast"].as_array().unwrap().len(), sc["tags"].as_array().unwrap().len()), (&json!("a"), &Value::Null, 0, 0), "{sc}");
    assert_eq!(t.n("SELECT count(*) FROM tags WHERE name='Fresh tag'") + t.n("SELECT count(*) FROM performers WHERE name='New Person'") + t.n("SELECT count(*) FROM studios WHERE name='Own Studio'"), 0);

    // From a match: suggested only, then taken with its people, studio, tags and picture.
    t.key().await;
    let l = t.ok("POST", "/scenes/2/look-up", json!({"apply": false})).await;
    assert_eq!((&l["run"], l["matches"].as_array().unwrap().len()), (&Value::Null, 2), "{l}");
    let m = l["matches"].as_array().unwrap().iter().find(|m| m["title"] == "Windy Road again").unwrap();
    assert_eq!((&m["more"]["details"], &m["more"]["studio"]["id"], &m["more"]["tags"][0]["here"]["name"], &m["more"]["tags"][1]["here"]), (&json!("A day out"), &json!("st1"), &json!("Beach"), &Value::Null), "{m}");
    let (s, v) = edit(2, json!({"match": m["id"], "title": "Windy Road again", "details": "My own words", "performers": [{"found": "p4"}], "tags": [{"found": "t1"}, {"found": "t2"}], "studio": {"found": "st1"}, "cover_from_match": true})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let sc = &v["scene"];
    assert_eq!((&sc["studio"]["name"], names(&sc["tags"]), sc["cast"][0]["picture"].is_string(), sc["cover"].is_string(), &sc["services"][0]["id"]), (&json!("Paper Kite"), vec!["Beach".to_string(), "Never heard of".into()], true, true, &json!("two-b")), "{sc}");
    assert_eq!((t.n(&format!("SELECT count(*) FROM sources WHERE kind='scene' AND item=2 AND field='title' AND source='{}'", t.at)), t.n("SELECT count(*) FROM sources WHERE kind='scene' AND item=2 AND field='details' AND source='person 1'")), (1, 1), "what came from it is marked as its");
    // Once linked, the editor asks for it by its id.
    let l = t.ok("POST", "/scenes/2/look-up", json!({"apply": false})).await;
    assert_eq!((&l["matches"][0]["why"], &l["matches"][0]["sure"], &l["services"][0]["state"]), (&json!("linked to it already"), &json!(true), &json!("used")), "{l}");
    assert_eq!(edit(2, json!({"match": 999})).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn details_are_found_for_many_scenes() {
    let t = setup().await;
    assert_eq!(t.ask("POST", "/scenes/find-details", json!({"scenes": [1]})).await.0, StatusCode::BAD_REQUEST, "no key yet");
    t.key().await;
    // New scenes wait on their own page; the others were there before. One is linked already, and one has a title someone typed.
    t.sql("DELETE FROM new_scenes WHERE scene_id<>5;");
    t.a.db.write(|c| Ok(c.execute("INSERT INTO external_ids(kind,item,service,id) VALUES('scene',3,?1,'named')", [&t.at])?)).unwrap();
    t.ok("PATCH", "/scenes/1", json!({"title": "Mine"})).await;
    assert_eq!(t.ask("POST", "/scenes/find-details", json!({"scenes": [1], "want": {"fields": ["colour"]}})).await.0, StatusCode::BAD_REQUEST);
    let v = t.ok("POST", "/scenes/find-details", json!({"scenes": [1, 2, 3, 4, 5, 6], "want": {"fields": ["title", "date", "studio", "performers", "links"], "people": "name"}})).await;
    assert_eq!(v["scenes"], 4, "not the new one, nor one in a library that doesn't ask");
    assert_eq!(t.ok("GET", "/scenes/find-details", json!(null)).await["now"]["of"], 4);
    t.finish().await;
    let f = t.ok("GET", "/scenes/find-details", json!(null)).await;
    assert_eq!((&f["now"], &f["last"]["scenes"], &f["last"]["filled"]), (&Value::Null, &json!(4), &json!(2)), "{f}");
    let one = t.ok("GET", "/scenes/1", json!(null)).await;
    let names = |s: &Value| s["cast"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!((&one["title"], &one["studio"]["name"], names(&one), one["tags"].as_array().unwrap().len(), one["cover"].is_string()), (&json!("Mine"), &json!("Paper Kite"), vec!["Ada Birch".to_string(), "Nora Field".into(), "Felix Moor".into()], 0, false), "what someone typed stays, and only what was chosen is filled in: {one}");
    assert_eq!(t.n("SELECT count(*) FROM performers WHERE name='Nora Field' AND picture IS NULL AND birthdate IS NULL"), 1, "a name only");
    assert_eq!(t.ok("GET", "/scenes/3", json!(null)).await["title"], "Quiet Harbour Letters", "asked by its id");
    let q = t.told.lock().unwrap().questions.clone();
    assert!(q.iter().any(|q| q.get("i0") == Some(&json!("named"))) && !q.iter().any(|q| q.get("t").is_some()), "by id, and never by name: {q:?}");
    assert_eq!(t.n("SELECT count(*) FROM matches WHERE item=2 AND state='open'"), 2, "unclear ones are suggestions on its page");
    // Its page of results says what became of each scene, and one can be undone by itself.
    let run = f["last"]["run"].as_i64().unwrap();
    let r = t.ok("GET", &format!("/runs/{run}"), json!(null)).await;
    assert_eq!((&r["run"]["name"], &r["run"]["counts"], &r["total"]), (&json!("Found details"), &json!({"changed": 2, "suggested": 1, "nothing": 1, "undone": 0, "current": 0}), &json!(4)), "{r}");
    let one = r["scenes"].as_array().unwrap().iter().find(|s| s["scene"]["id"] == 1).unwrap();
    let field = |f: &str| one["changes"].as_array().unwrap().iter().find(|c| c["field"] == f).cloned().unwrap_or(Value::Null);
    assert_eq!((&field("studio")["after"], &field("studio")["from"], &field("performers")["added"], &field("title"), &one["matched"][0]["service"]), (&json!("Paper Kite"), &json!("127.0.0.1"), &json!(["Ada Birch", "Nora Field", "Felix Moor"]), &Value::Null, &json!("127.0.0.1")), "{one}");
    assert!(r["made"].as_array().unwrap().iter().any(|m| m["name"] == "Nora Field"));
    let only = t.ok("GET", &format!("/runs/{run}?state=suggested"), json!(null)).await;
    assert_eq!((&only["total"], &only["scenes"][0]["scene"]["id"]), (&json!(1), &json!(2)));
    t.ok("POST", &format!("/runs/{run}/undo"), json!({"scenes": [3]})).await;
    assert_eq!(t.ok("GET", &format!("/runs/{run}?state=undone"), json!(null)).await["scenes"][0]["scene"]["id"], 3);
    assert_eq!(t.ok("GET", "/runs", json!(null)).await[0]["id"], run);
    assert_eq!(t.ask("GET", "/runs/999", json!(null)).await.0, StatusCode::NOT_FOUND);
    // An edit that was undone stays listed, as undone.
    t.ok("PATCH", "/scenes/5", json!({"title": "Briefly"})).await;
    let e = t.n("SELECT max(id) FROM runs");
    t.ok("POST", &format!("/runs/{e}/undo"), json!({})).await;
    let r = t.ok("GET", &format!("/runs/{e}"), json!(null)).await;
    assert_eq!((&r["run"]["undone"], &r["run"]["counts"]["undone"], &r["scenes"][0]["state"]), (&json!(true), &json!(1), &json!("undone")), "{r}");
    // All of it can be undone, and a filter chooses as the list does.
    t.ok("POST", &format!("/runs/{}/undo", f["last"]["run"]), json!({})).await;
    assert_eq!(t.n("SELECT count(*) FROM external_ids WHERE kind='scene' AND item=1"), 0, "no longer linked");
    assert_eq!((t.n("SELECT count(*) FROM performers WHERE name='Nora Field'"), t.ok("GET", "/scenes/find-details", json!(null)).await["last"].clone()), (0, Value::Null));
    assert_eq!(t.ok("POST", "/scenes/find-details", json!({"filter": {"field": "duration", "op": "gte", "value": 300}})).await["scenes"], 1, "of three that long, one isn't new and is in a library that asks");
    assert_eq!(t.ask("DELETE", "/scenes/find-details", json!(null)).await.0, StatusCode::NO_CONTENT);
    t.finish().await;
    assert_eq!(t.ok("GET", "/scenes/find-details", json!(null)).await["now"], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_log_can_be_read_and_filtered() {
    let t = setup().await;
    crate::log::init();
    tracing::info!("a line about kites");
    tracing::warn!("a warning about kites");
    let all = t.ok("GET", "/log?q=KITES%20about", json!(null)).await;
    let texts = |v: &Value| v["lines"].as_array().unwrap().iter().map(|l| l["text"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(texts(&all), vec!["a line about kites", "a warning about kites"], "oldest first, any case and order");
    assert_eq!(texts(&t.ok("GET", "/log?q=kites&level=warn", json!(null)).await), vec!["a warning about kites"]);
    assert!(texts(&t.ok("GET", "/log?q=kites&level=error", json!(null)).await).is_empty());
    assert!(texts(&t.ok("GET", &format!("/log?q=kites&after={}", all["last"]), json!(null)).await).is_empty(), "only what is newer");
    // Work that ends says how long it took, and asking a service is logged with its time.
    t.key().await;
    t.look(json!([1])).await;
    let jobs = t.ok("GET", "/jobs", json!(null)).await;
    assert!(jobs["recent"].as_array().unwrap().iter().any(|d| d["kind"] == "lookup" && d["ok"] == true && d["seconds"].is_number()), "{jobs}");
    assert!(texts(&t.ok("GET", "/log?q=127.0.0.1%20findScenesBySceneFingerprints", json!(null)).await).iter().any(|l| l.ends_with(" s")));
}

#[tokio::test(flavor = "multi_thread")]
async fn performers_are_listed_and_shown() {
    let t = setup().await;
    t.sql("UPDATE performers SET birthdate='1990-05-10',height_cm=170,measurements='34C-25-36',bust=34,cup='C',waist=25,hips=36,country='SE',gender='FEMALE' WHERE id=1;
        UPDATE performers SET gender='FEMALE',death_date='2020-01-01',birthdate='1980-01-01' WHERE id=2;
        INSERT INTO scene_performers(scene_id,performer_id) VALUES(1,1),(2,1),(3,2),(6,3);
        INSERT INTO aliases VALUES('performer',1,'Ada B');
        INSERT INTO links VALUES('performer',1,0,'https://people.example/ada');");
    t.a.names_changed().unwrap();
    t.ok("PUT", "/me/ratings/performer/2", json!({"rating": 80})).await;
    let names = |v: &Value| v["items"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let all = t.ok("GET", "/performers", json!(null)).await;
    assert_eq!((names(&all), &all["total"], &all["items"][0]["scenes"]), (vec!["Ada Birch".to_string(), "Cleo".into(), "Secret Person".into()], &json!(3), &json!(2)), "most scenes first: {all}");
    assert_eq!(names(&t.ok("GET", "/performers?sort=rating", json!(null)).await)[0], "Cleo");
    assert_eq!(names(&t.ok("GET", "/performers?sort=age", json!(null)).await)[0], "Ada Birch", "the youngest first, and unknown ages last");
    let found = t.ok("GET", "/performers?q=ada%20b", json!(null)).await;
    assert_eq!((names(&found), &found["items"][0]["also"]), (vec!["Ada Birch".to_string()], &Value::Null));
    assert_eq!(names(&t.ok("GET", "/performers?gender=male", json!(null)).await), vec!["Secret Person".to_string()], "whose gender isn't known is still shown");
    t.ok("PATCH", "/me", json!({"settings": {"hide_genders": ["FEMALE"]}})).await;
    assert_eq!(names(&t.ok("GET", "/performers", json!(null)).await), vec!["Secret Person".to_string()], "hidden by my settings; no gender is shown");
    assert_eq!(t.ok("GET", "/performers?gender=all", json!(null)).await["total"], 3);
    t.ok("PATCH", "/me", json!({"settings": {"hide_genders": null}})).await;
    // Filtered by anything about them.
    t.sql("UPDATE performers SET hair_color='Red',breast_type='Natural',tattoos='Left arm, a bird',career_start='2012' WHERE id=1; INSERT INTO performer_tags VALUES(2,1); INSERT INTO external_ids(kind,item,service,id,updated_at) VALUES('performer',1,'https://db.example/graphql','x',0);");
    let ask = |b: Value| { let t = &t; async move { names(&t.ok("POST", "/performers/query", b).await) } };
    let ada = vec!["Ada Birch".to_string()];
    for b in [json!({"height_cm": {"from": 165}}), json!({"cup": {"from": 3, "to": 3}}), json!({"bust": {"to": 34}, "waist": {"from": 25}, "hips": {"from": 36, "to": 36}}), json!({"hair": ["red"]}), json!({"breasts": ["Medium"], "butt": ["Large"], "shape": ["Hourglass"], "build": ["Average"]}),
        json!({"country": ["SE"]}), json!({"breast_type": ["Natural"]}), json!({"tattoos": true}), json!({"linked": true}), json!({"active": {"from": 2015, "to": 2030}}), json!({"age": {"from": 30, "to": 37}}), json!({"scenes": {"from": 2}})] {
        assert_eq!(ask(b.clone()).await, ada, "{b}");
    }
    assert_eq!(ask(json!({"age": {"from": 39}, "alive": false, "tags": [1]})).await, vec!["Cleo".to_string()]);
    assert_eq!(ask(json!({"linked": false, "tattoos": false})).await, vec!["Cleo".to_string(), "Secret Person".into()]);
    assert_eq!(ask(json!({"photo": true})).await, Vec::<String>::new());
    assert_eq!(ask(json!({"sort": "height", "gender": []})).await[0], "Ada Birch", "known heights first, and an empty list is everyone");
    t.sql("UPDATE performers SET created_at=id");
    assert_eq!(ask(json!({"sort": "added", "gender": []})).await.last().unwrap(), "Ada Birch", "the newest first");
    assert_eq!(t.ask("POST", "/performers/query", json!({"tall": true})).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    let f = t.ok("GET", "/performers/facets", json!(null)).await;
    assert_eq!((&f["hair"], &f["country"][0]["value"], &f["tags"][0]["name"]), (&json!([{"value": "Red", "count": 1}]), &json!("SE"), &json!("Beach")), "{f}");
    assert_eq!(t.ok("GET", "/performers?limit=1&offset=1", json!(null)).await["items"][0]["name"], "Cleo");
    let p = t.ok("GET", "/performers/1", json!(null)).await;
    assert_eq!((&p["aliases"], &p["body"]["breasts"], &p["body"]["butt"], &p["body"]["shape"], &p["links"], &p["scenes"]), (&json!(["Ada B"]), &json!("Medium"), &json!("Large"), &json!("Hourglass"), &json!(["https://people.example/ada"]), &json!(2)), "{p}");
    assert!(p["age"].as_i64().unwrap() >= 36);
    assert_eq!(t.ok("GET", "/performers/2", json!(null)).await["age"], 40, "at their death");
    // Changing someone by hand, and undoing it.
    let e = t.ok("PATCH", "/performers/1", json!({"name": " Ada Fern ", "aliases": ["Ada B", "Fern", "fern", ""], "measurements": "36DD-26-38", "breast_type": "fake", "country": "no", "height_cm": 180, "gender": "female", "tags": [1, 1], "links": ["https://people.example/ada", "https://people.example/fern"], "birthdate": "1991"})).await;
    let p = &e["performer"];
    assert_eq!((&p["name"], &p["aliases"], &p["cup"], &p["body"]["breasts"], &p["breast_type"], &p["country"], &p["gender"], &p["tags"][0]["name"], &p["links"][1], &p["birthdate"]), (&json!("Ada Fern"), &json!(["Ada B", "Fern"]), &json!("DD"), &json!("Very large"), &json!("Fake"), &json!("NO"), &json!("FEMALE"), &json!("Beach"), &json!("https://people.example/fern"), &json!("1991")), "{p}");
    assert_eq!(names(&t.ok("GET", "/performers?q=fern", json!(null)).await), vec!["Ada Fern".to_string()], "found by the new name at once");
    assert!(t.n("SELECT count(*) FROM scenes_fts WHERE scenes_fts MATCH 'performers:fern'") > 0, "and the scenes with her too");
    assert_eq!(t.ok("PATCH", "/performers/1", json!({"name": "Ada Fern"})).await["run"], Value::Null, "nothing changed");
    for (b, field) in [(json!({"name": " "}), "name"), (json!({"gender": "robot"}), "gender"), (json!({"birthdate": "May 1990"}), "birthdate"), (json!({"height_cm": 900}), "height_cm"), (json!({"links": ["nope"]}), "links"), (json!({"breast_type": "big"}), "breast_type")] {
        let (s, v) = t.ask("PATCH", "/performers/1", b).await;
        assert_eq!((s, v["error"]["field"].as_str()), (StatusCode::BAD_REQUEST, Some(field)), "{v}");
    }
    assert_eq!(t.ask("PATCH", "/performers/1", json!({"tags": [999]})).await.0, StatusCode::NOT_FOUND);
    let mut png = std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(30, 40).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let send = |b: Vec<u8>| { let r = axum::http::Request::builder().method("PUT").uri("/api/v1/performers/1/picture").header("host", "localhost:8600").header("origin", "http://localhost:8600").header("content-type", "image/png").body(axum::body::Body::from(b)).unwrap(); tower::ServiceExt::oneshot(crate::serve::router(t.a.clone()), r) };
    assert_eq!(send(b"not a picture".to_vec()).await.unwrap().status(), StatusCode::BAD_REQUEST);
    let r = send(png.into_inner()).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let pic: Value = serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap()).unwrap();
    assert!(pic["performer"]["picture"].is_string());
    t.ok("POST", &format!("/runs/{}/undo", pic["run"]), json!({})).await;
    t.ok("POST", &format!("/runs/{}/undo", e["run"]), json!({})).await;
    let p = t.ok("GET", "/performers/1", json!(null)).await;
    assert_eq!((&p["name"], &p["aliases"], &p["cup"], &p["picture"], &p["tags"]), (&json!("Ada Birch"), &json!(["Ada B"]), &json!("C"), &Value::Null, &json!([])), "all put back: {p}");
    assert_eq!(t.ask("PATCH", "/performers/99", json!({"name": "X"})).await.0, StatusCode::NOT_FOUND);
    assert_eq!(t.ask("GET", "/performers/99", json!(null)).await.0, StatusCode::NOT_FOUND);
    // Someone who only sees one library only hears of the people in it.
    let few = crate::index::Viewer { profile: 12, libraries: Some(vec![2]), edits: false, within: None };
    let seen: Vec<i64> = t.a.db.read(|c| Ok(t.a.index.performers(c, &few, "").into_iter().map(|p| p.0).collect::<Vec<_>>())).unwrap();
    assert_eq!(seen, vec![3]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_performer_is_found_and_filled_in_from_a_match() {
    let t = setup().await;
    t.key().await;
    let m = t.ok("POST", "/performers/1/look-up", json!({})).await;
    let first = &m[0];
    assert_eq!((&first["found"]["name"], &first["linked"], &first["has_picture"], &first["found"]["measurements"]), (&json!("Ada Birch"), &json!(false), &json!(true), &json!("34C-25-36")), "asked by name: {m}");
    assert!(first["page"].as_str().unwrap().ends_with("/performers/p1"));
    let id = first["id"].as_i64().unwrap();
    assert_eq!(Client::new(&t.a).ask("GET", &format!("/matches/{id}/picture"), None).await.status, StatusCode::OK);
    // Saving what was taken from it: tied to it there, its photo, and what is the same marked as its.
    let e = t.ok("PATCH", "/performers/1", json!({"birthdate": "1990-05-10", "height_cm": 171, "match": id, "photo_from_match": true})).await;
    let p = &e["performer"];
    assert!(p["picture"].is_string(), "{p}");
    assert_eq!((&p["services"][0]["id"], &p["birthdate"], &p["height_cm"]), (&json!("p1"), &json!("1990-05-10"), &json!(171)));
    let from = |f: &str| t.a.db.read(|c| Ok(crate::lookup::source(c, "performer", 1, f)?)).unwrap();
    assert_eq!((from("birthdate"), from("height_cm")), (Some(t.at.clone()), Some("person 1".into())), "the date is the service's, the height one's own");
    // Next time it is asked by the id it has there, and a link to their page there works too.
    let again = t.ok("POST", "/performers/1/look-up", json!({})).await;
    assert_eq!((&again[0]["linked"], &t.told.lock().unwrap().questions.last().unwrap()["i"]), (&json!(true), &json!("p1")));
    let page = first["page"].as_str().unwrap().to_string();
    assert_eq!(t.ok("POST", "/performers/2/look-up", json!({"words": page})).await[0]["found"]["id"], "p1");
    assert_eq!(t.ok("POST", "/performers/2/look-up", json!({"words": "nora"})).await[0]["found"]["name"], "Nora Field");
    assert_eq!(t.ok("POST", "/performers/2/look-up", json!({"words": "https://elsewhere.example/x"})).await, json!([]));
    assert_eq!(t.ask("PATCH", "/performers/2", json!({"match": id})).await.0, StatusCode::NOT_FOUND, "a match of someone else");
    assert_eq!(t.ask("POST", "/performers/99/look-up", json!({})).await.0, StatusCode::NOT_FOUND);
    t.ok("POST", &format!("/runs/{}/undo", e["run"]), json!({})).await;
    let p = t.ok("GET", "/performers/1", json!(null)).await;
    assert_eq!((&p["picture"], &p["services"], &p["birthdate"]), (&Value::Null, &json!([]), &Value::Null), "all put back: {p}");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_of_several_pictures_of_a_match_can_be_chosen() {
    let t = setup().await;
    t.key().await;
    let m = t.ok("POST", "/performers/2/look-up", json!({"words": "nora"})).await[0].clone();
    let all = m["pictures"].as_array().unwrap();
    assert_eq!(all.iter().map(|p| (&p["width"], &p["height"])).collect::<Vec<_>>(), [(&json!(70), &json!(100)), (&json!(90), &json!(60))], "the upright one first, each once: {m}");
    assert!(m["found"].get("pictures").is_none(), "their addresses aren't given: {m}");
    let (id, wide) = (&m["id"], &all[1]["id"]);
    let look = async |q: &str| { let r = Client::new(&t.a).ask("GET", &format!("/matches/{id}/picture{q}"), None).await; (r.status, r.body) };
    let (best, other) = (look("").await, look(&format!("?image={}", wide.as_str().unwrap())).await);
    assert_eq!((best.0, other.0, look("?image=nothing").await.0), (StatusCode::OK, StatusCode::OK, StatusCode::NOT_FOUND));
    assert!(best.1 != other.1);
    assert_eq!(t.ask("PATCH", "/performers/2", json!({"match": id, "photo_from_match": true, "match_picture": "nothing"})).await.0, StatusCode::BAD_REQUEST);
    let width = |of: &str| t.n(&format!("SELECT width FROM pictures WHERE hash=({of})"));
    t.ok("PATCH", "/performers/2", json!({"match": id, "photo_from_match": true, "match_picture": wide})).await;
    assert_eq!(width("SELECT picture FROM performers WHERE id=2"), 90);
    t.ok("PATCH", "/performers/2", json!({"match": id, "photo_from_match": true})).await;
    assert_eq!(width("SELECT picture FROM performers WHERE id=2"), 70, "the best one, when none is named");

    // The same for the cover of a scene.
    t.look(json!([2])).await;
    let (m, data): (i64, String) = t.a.db.read(|c| Ok(c.query_row("SELECT id,data FROM matches WHERE kind='scene' AND item=2 ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap();
    let mut data: Value = serde_json::from_str(&data).unwrap();
    let another = data["cover"].as_str().unwrap().to_string() + "?50";
    data["pictures"].as_array_mut().unwrap().push(json!({"url": another, "width": 50, "height": 40}));
    t.a.db.write(|c| Ok(c.execute("UPDATE matches SET data=?2 WHERE id=?1", rusqlite::params![m, data.to_string()])?)).unwrap();
    let v = t.ok("GET", "/new-scenes", json!(null)).await;
    let shown = of(&v, 2)["matches"].as_array().unwrap().iter().find(|x| x["id"] == m).unwrap()["pictures"].clone();
    assert_eq!((shown.as_array().unwrap().len(), &shown[1]["width"]), (2, &json!(50)));
    assert_eq!(t.ask("PATCH", "/scenes/2", json!({"match": m, "cover_from_match": true, "match_picture": "nothing"})).await.0, StatusCode::BAD_REQUEST);
    t.ok("PATCH", "/scenes/2", json!({"match": m, "cover_from_match": true, "match_picture": shown[1]["id"]})).await;
    assert_eq!(width("SELECT cover FROM scenes WHERE id=2"), 50);
}

#[tokio::test]
async fn many_performers_are_filled_in_and_undone_one_by_one() {
    let t = setup().await;
    assert_eq!(t.ask("POST", "/performers/find-details", json!({})).await.1["error"]["code"], "no_service");
    t.key().await;
    assert_eq!(t.ask("POST", "/performers/find-details", json!({"want": {"fields": ["colour"]}})).await.0, StatusCode::BAD_REQUEST);
    // Ada is the only one there with her name; nobody else is known there.
    t.sql("UPDATE performers SET hair_color='Black' WHERE id=1");
    let v = t.ok("POST", "/performers/find-details", json!({"query": {}})).await;
    let asked = v["performers"].as_u64().unwrap();
    assert!(asked >= 2, "{v}");
    t.finish().await;
    let f = t.ok("GET", "/performers/find-details", json!(null)).await;
    assert_eq!((&f["now"], &f["last"]["performers"], &f["last"]["filled"]), (&Value::Null, &json!(asked), &json!(2)), "Ada and Cleo: {f}");
    let p = t.ok("GET", "/performers/1", json!(null)).await;
    assert_eq!((&p["services"][0]["id"], &p["hair_color"], p["picture"].is_string()), (&json!("p1"), &json!("Black"), true), "what she had stays, the photo comes: {p}");
    let from = |f: &str| t.a.db.read(|c| Ok(crate::lookup::source(c, "performer", 1, f)?)).unwrap();
    assert_eq!(from("country"), Some(t.at.clone()));
    // Its page of results lists each, and undoes one at a time.
    let run = f["last"]["run"].as_i64().unwrap();
    let r = t.ok("GET", &format!("/runs/{run}"), json!(null)).await;
    assert_eq!((&r["run"]["name"], &r["people_total"], &r["run"]["counts"]["changed"]), (&json!("Found performer details"), &json!(asked), &json!(2)), "{r}");
    let ada = r["people"].as_array().unwrap().iter().find(|x| x["id"] == 1).unwrap().clone();
    assert_eq!(ada["state"], "changed");
    assert!(ada["changes"].as_array().unwrap().iter().any(|c| c["field"] == "country" && c["from"].is_string()), "{ada}");
    assert_eq!(ada["matched"][0]["page"].as_str().map(|p| p.ends_with("/performers/p1")), Some(true));
    assert!(t.ok("GET", "/runs", json!(null)).await.as_array().unwrap().iter().any(|x| x["id"] == run));
    t.ok("POST", &format!("/runs/{run}/undo"), json!({"performers": [1]})).await;
    let p = t.ok("GET", "/performers/1", json!(null)).await;
    assert_eq!((&p["services"], &p["picture"], &p["country"], &p["hair_color"]), (&json!([]), &Value::Null, &Value::Null, &json!("Black")), "{p}");
    assert_eq!(t.ok("GET", &format!("/runs/{run}?state=undone"), json!(null)).await["people"][0]["id"], 1);
    assert_eq!(t.ok("GET", "/performers/find-details", json!(null)).await["last"]["filled"], 1, "Cleo is still filled in");
    // Again, for her only: what came from there is brought up to date, what was typed stays.
    t.ok("POST", "/performers/find-details", json!({"performers": [1, 99], "want": {"fields": ["about", "looks"]}})).await;
    t.finish().await;
    t.sql("UPDATE performers SET country='NO' WHERE id=1");
    t.ok("PATCH", "/performers/1", json!({"height_cm": 150})).await;
    t.ok("POST", "/performers/find-details", json!({"performers": [1]})).await;
    t.finish().await;
    let p = t.ok("GET", "/performers/1", json!(null)).await;
    assert_eq!(p["country"], "SE", "its own value comes back: {p}");
    assert_eq!(p["height_cm"], 150);
    let last = t.ok("GET", "/performers/find-details", json!(null)).await["last"]["run"].clone();
    t.ok("POST", &format!("/runs/{last}/undo"), json!({})).await;
    assert_eq!(t.ok("GET", "/performers/1", json!(null)).await["country"], "NO", "the whole run undone");
    assert_eq!(t.ask("POST", "/runs/1/undo", json!({"performers": [99]})).await.0, StatusCode::NOT_FOUND);
    assert_eq!(t.ask("DELETE", "/performers/find-details", json!(null)).await.0, StatusCode::NO_CONTENT);
}

#[tokio::test(flavor = "multi_thread")]
async fn tags_are_matched_with_a_services_own_and_linked() {
    let t = setup().await;
    assert_eq!(t.ok("GET", "/tags/tidy", json!(null)).await["services"], json!([]), "no key, nothing to compare with");
    t.key().await;
    t.sql("INSERT INTO tags(id,name,created_at,updated_at) VALUES(2,'Seaside',0,0),(3,'Goth Girl',0,0),(4,'gothic',0,0),(5,'made-up 3',0,0),(6,'Goth',0,0); INSERT INTO scene_tags VALUES(1,2),(1,6)");
    t.a.names_changed().unwrap();
    // Having a key is asking: its list is read by itself, once.
    lookup::sort_new_tags(&t.a).unwrap();
    t.finish().await;
    let tidy = t.ok("GET", "/tags/tidy", json!(null)).await;
    assert_eq!((&tidy["services"][0]["tags"], &tidy["working"]), (&json!(150), &json!(false)), "{tidy}");
    let of = |k: &str| tidy["found"].as_array().unwrap().iter().filter(|x| x["kind"] == k).map(|x| (x["tags"].clone(), x["to"]["name"].clone())).collect::<Vec<_>>();
    assert_eq!(of("theirs"), vec![(json!([1, 2]), json!("Beach")), (json!([6, 4]), json!("Goth"))], "{tidy}");
    assert_eq!(of("maybe"), vec![(json!([6, 3]), Value::Null)]);
    assert_eq!(of("link").len(), 5);
    assert!(of("link").contains(&(json!([5]), json!("Made-up 3"))));
    let to = |tag: i64, id: &str| json!({"tag": tag, "endpoint": t.at, "id": id});
    assert_eq!(t.ask("POST", "/tags/link", json!({"links": [to(5, "nothing")]})).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(t.ask("POST", "/tags/link", json!({"links": [to(99, "x3")]})).await.0, StatusCode::NOT_FOUND);
    let r = t.ok("POST", "/tags/link", json!({"links": [to(5, "x3"), to(2, "t1"), to(4, "x7")], "names": true})).await;
    let card = |id: i64| r["tags"]["tags"].as_array().unwrap().iter().find(|x| x["id"] == id).unwrap().clone();
    assert_eq!((&card(5)["name"], &card(5)["aliases"]), (&json!("Made-up 3"), &json!([])), "the same name in other letters isn't another name");
    assert_eq!((&card(2)["name"], &card(2)["category"], &card(2)["group"]), (&json!("Seaside"), &json!("Place"), &json!("SCENE")), "Beach is another tag's name");
    assert_eq!((&card(4)["name"], &card(4)["category"]), (&json!("gothic"), &json!("Style")), "Goth is another tag's name too");
    assert_eq!(t.n("SELECT count(*) FROM external_ids WHERE kind='tag' AND item IN (2,4,5)"), 3);
    assert_eq!(t.ok("GET", "/tags/5", json!(null)).await["links"][0]["page"], json!(format!("{}tags/x3", t.at.trim_end_matches("graphql"))));
    let tidy = t.ok("GET", "/tags/tidy", json!(null)).await;
    assert!(tidy["found"].as_array().unwrap().iter().any(|x| x["kind"] == "theirs" && x["tags"] == json!([4, 6])), "the linked one first: {tidy}");
    let run = r["run"].as_i64().unwrap();
    assert_eq!(t.ok("GET", &format!("/runs/{run}"), json!(null)).await["run"]["name"], "Linked tags");
    // Many at once are one run; a tag an earlier merge took is left out of a later one.
    let m = t.ok("POST", "/tags/merge-many", json!({"merges": [{"into": 1, "tags": [2]}, {"into": 2, "tags": [5]}, {"into": 6, "tags": [4]}]})).await;
    assert_eq!(t.n("SELECT count(*) FROM tags WHERE id IN (2,4)") + t.n("SELECT count(*) FROM tags WHERE id IN (1,5,6)"), 3, "{m}");
    assert_eq!(t.ask("POST", "/tags/merge-many", json!({"merges": []})).await.0, StatusCode::BAD_REQUEST);
    t.ok("POST", &format!("/runs/{}/undo", m["run"]), json!({})).await;
    assert_eq!(t.n("SELECT count(*) FROM tags WHERE id IN (1,2,4,5,6)"), 5);
    // Merging what is one tag there links the one that stays, and gives it that name.
    let m = t.ok("POST", "/tags/merge", json!({"into": 6, "tags": [3], "link": {"endpoint": t.at, "id": "x7"}})).await;
    assert_eq!(t.n("SELECT count(*) FROM external_ids WHERE kind='tag' AND item=6 AND id='x7'"), 1, "{m}");
    t.ok("POST", &format!("/runs/{}/undo", m["run"]), json!({})).await;
    assert_eq!(t.n("SELECT count(*) FROM external_ids WHERE kind='tag' AND item=6") + t.n("SELECT count(*) FROM tags WHERE id=3"), 1);
    t.ok("POST", &format!("/runs/{run}/undo"), json!({})).await;
    assert_eq!(t.n("SELECT count(*) FROM tags WHERE name IN ('made-up 3','gothic') AND category_id IS NULL"), 2);
    assert_eq!(t.n("SELECT count(*) FROM external_ids WHERE kind='tag' AND item IN (2,4,5)"), 0);
    // A service whose tags have no categories is only linked to: it neither merges nor names.
    t.sql("UPDATE service_tags SET category_id=NULL");
    let tidy = t.ok("GET", "/tags/tidy", json!(null)).await;
    let of = |k: &str| tidy["found"].as_array().unwrap().iter().filter(|x| x["kind"] == k).map(|x| (x["tags"].clone(), x["to"]["name"].clone())).collect::<Vec<_>>();
    assert_eq!((of("theirs"), of("renamed")), (vec![], vec![]), "{tidy}");
    assert!(of("also").contains(&(json!([5]), json!("Made-up 3"))) && of("also").contains(&(json!([6]), json!("Goth"))) && of("link").is_empty(), "{tidy}");
    t.ok("POST", "/tags/link", json!({"links": [to(5, "x3")], "names": true})).await;
    assert_eq!(t.n("SELECT count(*) FROM tags WHERE id=5 AND name='made-up 3'"), 1);
    assert!(!t.ok("GET", "/tags/tidy", json!(null)).await["found"].as_array().unwrap().iter().any(|x| x["tags"] == json!([5]) && x["kind"] == "also"), "linked once");
}

#[tokio::test(flavor = "multi_thread")]
async fn tag_details_use_links_or_other_names_and_undo_selected_changes() {
    let t = setup().await;
    t.sql("INSERT INTO tags(id,name,created_at,updated_at) VALUES(2,'Waterfront',0,0),(3,'Outdoors',0,0);
        INSERT INTO aliases VALUES('tag',2,'Seaside'),('tag',2,'Gothic');
        INSERT INTO tag_parents VALUES(3,2); INSERT INTO scene_tags VALUES(1,2)");
    t.a.names_changed().unwrap();
    let look = "/tags/2/look-up";
    assert_eq!(t.ask("POST", look, json!({})).await.1["error"]["code"], "no_service");
    t.key().await;
    t.finish().await;
    let before = t.ok("GET", "/tags/2", Value::Null).await;
    let questions = t.told.lock().unwrap().questions.len();
    let matches = t.ok("POST", look, json!({})).await;
    assert_eq!(matches.as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Beach", "Goth"]);
    assert_eq!(t.told.lock().unwrap().questions.len(), questions, "used the cached list");

    let hit = &matches[0];
    let changed = t.ok("PATCH", "/tags/2", json!({"details": hit["description"], "aliases": ["Seaside", "Gothic", hit["aliases"][1]]})).await;
    let after = t.ok("GET", "/tags/2", Value::Null).await;
    for field in ["name", "category", "parents", "children"] { assert_eq!(after[field], before[field], "{field}"); }
    assert_eq!(after["details"], hit["description"]);
    assert_eq!(after["aliases"], json!(["Gothic", "Seaside", "Shore"]));
    t.ok("POST", &format!("/runs/{}/undo", changed["run"]), json!({})).await;
    assert_eq!(t.ok("GET", "/tags/2", Value::Null).await, before);

    let hit = &matches[1];
    let renamed = t.ok("PATCH", "/tags/2", json!({"name": hit["name"], "keep_old_name": true})).await;
    let after = t.ok("GET", "/tags/2", Value::Null).await;
    assert_eq!(after["name"], "Goth");
    assert_eq!(after["aliases"], json!(["Gothic", "Seaside", "Waterfront"]));
    assert_eq!(after["parents"], before["parents"]);
    t.ok("POST", &format!("/runs/{}/undo", renamed["run"]), json!({})).await;
    assert_eq!(t.ok("GET", "/tags/2", Value::Null).await, before);

    assert_eq!(t.ask("PATCH", "/tags/2", json!({"name": "Beach", "merge_into": 3})).await.0, StatusCode::BAD_REQUEST);
    let beach = t.ok("GET", "/tags/1", Value::Null).await;
    let merged = t.ok("PATCH", "/tags/2", json!({"name": "Beach", "merge_into": 1, "aliases": ["Shore"], "details": matches[0]["description"], "category": matches[0]["category"]})).await;
    let after = t.ok("GET", "/tags/1", Value::Null).await;
    assert_eq!(after["aliases"], json!(["Gothic", "Seaside", "Shore", "Waterfront"]));
    assert_eq!(after["category"], "Place");
    assert_eq!(after["details"], matches[0]["description"]);
    assert_eq!(after["parents"], before["parents"]);
    assert_eq!(t.ask("GET", "/tags/2", Value::Null).await.0, StatusCode::NOT_FOUND);
    t.ok("POST", &format!("/runs/{}/undo", merged["run"]), json!({})).await;
    assert_eq!(t.ok("GET", "/tags/1", Value::Null).await, beach);
    assert_eq!(t.ok("GET", "/tags/2", Value::Null).await, before);

    t.ok("POST", "/tags/link", json!({"links": [{"tag": 2, "endpoint": t.at, "id": "t1"}]})).await;
    t.told.lock().unwrap().no_categories = true;
    t.sql("DELETE FROM service_tags; DELETE FROM service_lists");
    let linked = t.ok("POST", look, json!({})).await;
    assert_eq!(linked.as_array().unwrap().len(), 1);
    assert_eq!(linked[0]["id"], "t1");
    assert_eq!(linked[0]["category"], Value::Null);
    assert_eq!(linked[0]["description"], matches[0]["description"]);
    assert_eq!(t.ok("POST", look, json!({"words": "gothic"})).await[0]["name"], "Goth");
    let many = t.ok("POST", look, json!({"words": "a"})).await;
    assert!((2..=50).contains(&many.as_array().unwrap().len()), "{}", many.as_array().unwrap().len());
    assert_eq!(t.ok("POST", look, json!({"words": "SHORE"})).await[0]["name"], "Beach");
    t.sql("INSERT INTO external_ids(kind,item,service,id) SELECT kind,item,service,'x4' FROM external_ids WHERE kind='tag' AND item=2");
    let linked = t.ok("POST", look, json!({})).await;
    assert_eq!(linked.as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap()).collect::<Vec<_>>(), ["t1", "x4"]);
}

/// How far looking up got can be filtered on, per service, without asking anyone, and only by those who may edit.
#[tokio::test(flavor = "multi_thread")]
async fn how_far_looking_up_got_can_be_filtered_on() {
    let t = setup().await;
    t.key().await;
    let here = format!("lookup:{}", t.at);
    let found = async |field: &str, want: Value| { let mut l: Vec<i64> = t.ok("POST", "/scenes/query", json!({"filter": {"field": field, "op": "any", "value": want}})).await["items"].as_array().unwrap().iter().map(|i| i["id"].as_i64().unwrap()).collect(); l.sort(); l };
    let states = async |field: &str| { let mut all = vec![]; for s in ["waiting", "linked", "nothing", "unknown"] { all.push(found(field, json!([s])).await); } all };
    let everything = found(&here, json!(["waiting", "linked", "nothing", "unknown"])).await;
    assert_eq!(states(&here).await, [vec![], vec![], vec![], everything.clone()], "nothing was looked up yet");
    let v = t.look(json!(everything)).await;
    let asked = t.told.lock().unwrap().questions.len();
    let now = states(&here).await;
    // Each scene is in one of them, and it is what its own page says.
    let mut all = now.concat(); all.sort(); assert_eq!(all, everything);
    for s in v["scenes"].as_array().unwrap() {
        let id = s["scene"]["id"].as_i64().unwrap();
        let want = match s["state"].as_str().unwrap() { "ready" | "choice" => 0, "done" => 1, "nothing" => 2, _ => 3 };
        assert!(now[want].contains(&id), "{id} is {}: {now:?}", s["state"]);
    }
    assert!(!now[0].is_empty() && !now[2].is_empty(), "{now:?}");
    assert_eq!(states("lookup").await, now);
    // At a service that was never asked nothing is known.
    assert_eq!(states("lookup:https://other.example/graphql").await, [vec![], vec![], vec![], everything.clone()]);
    // Tied by hand it is linked, and without the link it is known again to wait.
    let one = now[0][0];
    t.sql(&format!("INSERT INTO external_ids(kind,item,service,id) VALUES('scene',{one},'{}','x')", t.at)); t.a.names_changed().unwrap();
    assert!(found(&here, json!(["linked"])).await.contains(&one) && !found(&here, json!(["waiting"])).await.contains(&one));
    assert!(found("lookup:https://other.example/graphql", json!(["unknown"])).await.contains(&one));
    t.sql(&format!("DELETE FROM external_ids WHERE item={one}")); t.a.names_changed().unwrap();
    assert_eq!(states(&here).await, now);
    // Turned down, it is neither waiting nor not found.
    t.ok("POST", "/new-scenes/leave", json!({"scenes": [one]})).await;
    assert!(found(&here, json!(["unknown"])).await.contains(&one), "{one}: {:?} was {now:?}, open {}, not found {}", states(&here).await, t.n(&format!("SELECT count(*) FROM matches WHERE item={one} AND state='open'")), t.n(&format!("SELECT count(*) FROM not_found WHERE scene_id={one}")));
    assert_eq!(t.told.lock().unwrap().questions.len(), asked, "filtering asks nobody");
    // The fields say which there are, and what can't be asked is refused.
    let names = |v: &Value| v.as_array().unwrap().iter().filter(|f| f["kind"] == "lookup").map(|f| f["field"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&t.ok("GET", "/fields", json!(null)).await), ["lookup".to_string(), here.clone()]);
    for f in [json!({"field": here, "op": "any", "value": []}), json!({"field": here, "op": "any", "value": ["failed"]}), json!({"field": here, "op": "is_null"}), json!({"field": "lookups", "op": "any", "value": ["waiting"]})] { assert_eq!(t.ask("POST", "/scenes/query", json!({"filter": f})).await.0, 400, "{f}"); }
    // Someone who only looks doesn't hear of it, in any way of asking.
    t.a.db.write(|c| Ok(c.execute("UPDATE api_keys SET hash=?1", [crate::auth::hash("alc_two")])?)).unwrap();
    let two = Client { key: Some("alc_two".into()), ..Client::new(&t.a) };
    assert_eq!(two.ask("POST", "/scenes/query", Some(json!({"filter": {"field": here, "op": "any", "value": ["linked"]}}))).await.status, 200);
    t.sql("UPDATE people SET can_edit=0 WHERE id=2");
    let f = json!({"filter": {"not": {"field": here, "op": "any", "value": ["waiting"]}}});
    for p in ["/scenes/query", "/scenes/facets", "/moments/query"] { assert_eq!(two.ask("POST", p, Some(f.clone())).await.status, 400, "{p}"); }
    assert!(names(&two.ask("GET", "/fields", None).await.json()).is_empty());
}

/// Linking a library remembers what a service didn't know, and undoing it doesn't make that of what it did know.
#[tokio::test(flavor = "multi_thread")]
async fn linking_remembers_what_was_not_found() {
    let t = setup().await;
    t.key().await;
    t.sql("DELETE FROM new_scenes");
    t.ok("POST", "/services/link", json!({"endpoint": t.at})).await;
    t.finish().await;
    let linked = t.n("SELECT item FROM external_ids WHERE kind='scene'");
    assert_eq!(t.n(&format!("SELECT count(*) FROM not_found WHERE scene_id={linked}")), 0);
    let nothing = t.n("SELECT count(*) FROM not_found");
    assert!(nothing > 0);
    let run = t.ok("GET", "/services", json!(null)).await[0]["linked"]["run"].clone();
    t.ok("POST", &format!("/runs/{run}/undo"), json!({})).await;
    let q = |s: &str| json!({"filter": {"field": "lookup", "op": "any", "value": [s]}});
    let v = t.ok("POST", "/scenes/query", q("unknown")).await;
    assert!(v["items"].as_array().unwrap().iter().any(|i| i["id"] == linked));
    assert_eq!(t.ok("POST", "/scenes/query", q("nothing")).await["total"], nothing);
}

#[tokio::test(flavor = "multi_thread")]
async fn tags_that_are_missing_are_added_if_that_was_chosen_and_go_again_with_an_undo() {
    let t = setup().await;
    t.key().await;
    t.ok("PATCH", "/settings", json!({"new_tags": true})).await;
    let v = t.look(json!([2])).await;
    let m = &of(&v, 2)["matches"][0];
    assert_eq!(m["new_tags"].as_array().map(Vec::len), m["other_tags"].as_u64().map(|n| n as usize), "what will be added is told before: {m}");
    assert!(m["other_tags"].as_u64().unwrap() > 0, "{m}");
    let v = t.look(json!([1])).await;
    let (tags, on) = (t.n("SELECT count(*) FROM tags"), t.n("SELECT count(*) FROM scene_tags WHERE scene_id=1"));
    assert!(tags > 1 && on > 1, "{tags} {on}");
    assert_eq!(t.n("SELECT count(*) FROM tags g WHERE g.id>1 AND NOT EXISTS(SELECT 1 FROM external_ids WHERE kind='tag' AND item=g.id)"), 0, "each is tied to the service, so it is known again");
    let name = t.a.db.read(|c| Ok(c.query_row("SELECT name FROM tags WHERE id>1 LIMIT 1", [], |r| r.get::<_, String>(0))?)).unwrap();
    t.ok("POST", &format!("/runs/{}/undo", v["last"]["run"]), json!({})).await;
    assert_eq!((t.n("SELECT count(*) FROM tags"), t.n("SELECT count(*) FROM scene_tags")), (1, 0), "the library is as it was");
    // Two tags here go by that name: nobody knows which it is, so neither is used and none is made.
    let q = name.replace('\'', "''");
    t.sql(&format!("INSERT INTO tags(id,name,created_at,updated_at) VALUES(50,'One',0,0),(51,'Other',0,0); INSERT INTO aliases(kind,item,alias) VALUES('tag',50,'{q}'),('tag',51,'{q}')"));
    t.look(json!([1])).await;
    assert_eq!(t.n(&format!("SELECT count(*) FROM tags WHERE name='{q}'")) + t.n("SELECT count(*) FROM scene_tags WHERE tag_id IN (50,51)"), 0);
}
