//! Tests of the whole server: the index against plain SQL, and who may see what on every endpoint.
use crate::{App, auth, db, index::{Viewer, age, day}, serve, work};
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use rand::{RngExt, SeedableRng, rngs::StdRng};
use rusqlite::{Connection, params, types::Value as Sql};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

/// Plays the helper process when a test needs one: see media.rs.
#[test]
#[ignore = "started by other tests"]
fn the_helper() {
    println!();
    if let Err(e) = crate::media::helper() { eprintln!("Error: {e:#}"); std::process::exit(1); }
    std::process::exit(0);
}
pub fn ffmpeg(args: &[&str]) { assert!(std::process::Command::new("ffmpeg").args(["-v", "error", "-y"]).args(args).stdin(std::process::Stdio::null()).status().unwrap().success(), "{args:?}"); }

pub(crate) const PIC: [&str; 2] = ["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"];

/// Two libraries, the second only for person 1. Everything that is only in there is called "hidden".
pub(crate) fn library(dir: &std::path::Path, scenes: i64) -> Arc<App> {
    let mut c = Connection::open(dir.join("alcova.db")).unwrap();
    db::upgrade(&mut c, None).unwrap();
    let hash = auth::password_hash("password 1").unwrap();
    let r = &mut StdRng::seed_from_u64(1);
    c.execute_batch(&format!("UPDATE sqlite_sequence SET seq=10 WHERE name='profiles'; INSERT INTO people(id,name,password,role,can_edit,created_at) VALUES(1,'One','{hash}','admin',1,0),(2,'Two','{hash}','member',0,0);
        INSERT INTO server_settings VALUES('sign_in','true');
        INSERT INTO libraries(id,name,everyone) VALUES(1,'All',1),(2,'hidden',0); INSERT INTO library_people VALUES(2,1);
        INSERT INTO roots VALUES(1,1,'{0}/a'),(2,2,'{0}/hidden'); INSERT INTO folders VALUES(1,1,'',NULL),(2,2,'x',NULL);
        INSERT INTO pictures VALUES('{1}',1,1,1),('{2}',1,1,1);", dir.display(), PIC[0], PIC[1])).unwrap();
    for (i, p) in PIC.iter().enumerate() {
        let f = crate::stash::picture(&dir.join("pictures"), p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        image::DynamicImage::new_rgb8(600, 400 + i as u32).save_with_format(f, image::ImageFormat::Png).unwrap();
    }
    for f in ["a", "hidden/x"] { std::fs::create_dir_all(dir.join(f)).unwrap(); }
    for i in 1..12i64 {
        let name = |k: &str| if i == 11 { format!("hidden {k}") } else { format!("{k}{i}") };
        c.execute("INSERT INTO tags(id,name,picture,created_at,updated_at) VALUES(?1,?2,?3,0,0)", params![i, name("tag"), (i == 11).then_some(PIC[1])]).unwrap();
        c.execute("INSERT INTO aliases VALUES('tag',?1,?2)", params![i, name("other")]).unwrap();
        c.execute("INSERT INTO performers(id,name,birthdate,height_cm,bust,cup,waist,hips,breast_type,picture,created_at,updated_at) VALUES(?1,?2,?3,?4,34,?5,25,?6,?7,?8,0,0)",
            params![i, name("person"), (i % 4 > 0).then(|| format!("19{}-0{}-15", 80 + i, i % 9 + 1)), (i % 3 > 0).then_some(150 + 3 * i), ["A", "C", "DD"][i as usize % 3], 30 + i, ["Fake", "Natural"][i as usize % 2], (i == 11).then_some(PIC[1])]).unwrap();
        c.execute("INSERT INTO studios(id,name,parent_id,created_at,updated_at) VALUES(?1,?2,?3,0,0)", params![i, name("studio"), (i > 6 && i < 11).then(|| i - 5)]).unwrap();
    }
    c.execute_batch("INSERT INTO tag_parents VALUES(1,2),(2,3),(3,1),(4,5),(4,6)").unwrap(); // with a loop
    // All at once: on a real disk each commit waits for it, and thousands of scenes would take minutes.
    c.execute_batch("BEGIN").unwrap();
    for i in 1..=scenes {
        let own = i % 5 == 0; // in the hidden library
        let maybe = |r: &mut StdRng, n: i64| r.random_bool(0.7).then(|| r.random_range(0..n));
        let title = if own { Some(format!("hidden {i}")) } else { maybe(r, 30).map(|x| format!("{}b{x}", ["a", "A", "z"][x as usize % 3])) };
        let date = maybe(r, 28).map(|x| if x == 3 { "2020".into() } else { format!("20{}-0{}-{:02}", 10 + x % 4, x % 8 + 1, x + 1) });
        c.execute("INSERT INTO files(id,folder_id,name,size,mtime_ns,added_at,duration,height,video_codec,audio_codec) VALUES(?1,?2,?3,?1,0,0,?4,?5,'h264','aac')", params![i, if own { 2 } else { 1 }, format!("{i}x.mp4"), maybe(r, 100).map(|x| x as f64), maybe(r, 100)]).unwrap();
        std::fs::write(dir.join(if own { "hidden/x" } else { "a" }).join(format!("{i}x.mp4")), "video").unwrap();
        c.execute("INSERT INTO scenes(id,title,date,studio_id,organized,created_at,updated_at,file_id,cover) VALUES(?1,?2,?3,?4,?5,?6,0,?1,?7)", params![i, title, date, if own { Some(11) } else { maybe(r, 10).map(|x| x + 1) }, r.random_range(0..2), r.random_range(0..50), if own { PIC[1] } else { PIC[0] }]).unwrap();
        // Moment i*10, and always one in the hidden scene 5 for the test of who sees what.
        c.execute("INSERT INTO markers(id,scene_id,seconds,tag_id,created_at) SELECT ?1*10,?1,1,1,0 WHERE ?2 OR ?1=5", params![i, r.random_bool(0.4)]).unwrap();
        for (t, s) in [("scene_tags", 5), ("scene_performers", 3)] {
            for _ in 0..r.random_range(0..s) { c.execute(&format!("INSERT OR IGNORE INTO {t} VALUES(?1,?2)"), [i, r.random_range(1..11)]).unwrap(); }
            if own { c.execute(&format!("INSERT INTO {t} VALUES(?1,11)"), [i]).unwrap(); }
        }
        for p in 11..=12 {
            if let Some(x) = maybe(r, 99) { c.execute("INSERT INTO ratings VALUES(?1,'scene',?2,?3)", [p, i, x + 1]).unwrap(); }
            for _ in 0..r.random_range(0..3) { c.execute("INSERT INTO history(profile_id,scene_id,what,at) VALUES(?1,?2,'play',?3)", [p, i, r.random_range(0..99)]).unwrap(); }
            c.execute("INSERT INTO progress VALUES(?1,?2,20,30,0)", [p, i]).unwrap();
        }
        c.execute("INSERT INTO scenes_fts(rowid,title,performers,studio,path,details) VALUES(?1,?2,'','','','')", params![i, title.unwrap_or_default()]).unwrap();
    }
    for i in [1, 5] {
        let name = if i == 5 { "hidden match" } else { "match" };
        c.execute("INSERT INTO new_scenes(scene_id,state,at) VALUES(?1,'looked',0)", [i]).unwrap();
        c.execute("INSERT INTO matches(id,kind,item,service,external_id,score,data,at) VALUES(?1,'scene',?1,'https://example.com/graphql','x',1,?2,0)", params![i, json!({"id": "x", "title": name, "performers": [{"id": "p", "name": name}]}).to_string()]).unwrap();
    }
    c.execute_batch("COMMIT").unwrap();
    drop(c);
    App::open(dir, serve::Config::default(), false).unwrap()
}

// The index against SQL -------------------------------------------------------------------------

/// What a filter means, written as SQL. Slower and simpler than the index, and made without looking at it.
/// For moments (`m`), tags are the moment's own and everything else is its scene's.
pub(crate) fn sql(v: &Value, person: i64, m: bool, args: &mut Vec<Sql>) -> String {
    let mut arg = |x: Sql| { args.push(x); format!("?{}", args.len()) };
    if let Some(l) = v["all"].as_array() { return format!("(1{})", l.iter().map(|x| format!(" AND {}", sql(x, person, m, args))).collect::<String>()); }
    if let Some(l) = v["any"].as_array() { return format!("(0{})", l.iter().map(|x| format!(" OR {}", sql(x, person, m, args))).collect::<String>()); }
    if !v["not"].is_null() { return format!("NOT coalesce({},0)", sql(&v["not"], person, m, args)); }
    let years = "(CAST(substr(s.date,1,4) AS INT)-CAST(substr(p.birthdate,1,4) AS INT)-(substr(iif(length(s.date)=4,s.date||'-01-01',s.date),6)<substr(p.birthdate,6)))";
    if let Some(p) = v["performer"].as_object() {
        let cups = "CASE p.cup WHEN 'A' THEN 1 WHEN 'C' THEN 3 WHEN 'DD' THEN 5 END";
        let mut t = String::new();
        for (k, col) in [("age", years), ("cm", "p.height_cm"), ("cup", cups), ("hips", "p.hips")] { if let Some(r) = p.get(k) { for (x, op) in [(&r[0], ">="), (&r[1], "<=")] { if let Some(x) = x.as_f64() { t += &format!(" AND {col}{op}{x}"); } } } }
        for (k, not) in [("in", ""), ("out", "NOT ")] { for (_, l) in p.get(k).and_then(Value::as_object).into_iter().flatten() { t += &format!(" AND coalesce(p.breast_type,'') {not}IN ({})", l.as_array().unwrap().iter().map(|x| format!("'{}'", x.as_str().unwrap())).collect::<Vec<_>>().join(",")); } }
        return format!("EXISTS(SELECT 1 FROM scene_performers x JOIN performers p ON p.id=x.performer_id WHERE x.scene_id=s.id{t})");
    }
    let (f, op, x) = (v["field"].as_str().unwrap(), v["op"].as_str().unwrap(), &v["value"]);
    if let "tags" | "scene.tags" | "performers" | "studio" | "performers.tags" = f {
        let (own, tree) = match f { "tags" if m => ("SELECT m.tag_id WHERE m.tag_id IS NOT NULL UNION SELECT tag_id FROM marker_tags WHERE marker_id=m.id", "SELECT child_id FROM tag_parents JOIN t ON parent_id=i"), "tags" | "scene.tags" => ("SELECT tag_id FROM scene_tags WHERE scene_id=s.id", "SELECT child_id FROM tag_parents JOIN t ON parent_id=i"), "performers" => ("SELECT performer_id FROM scene_performers WHERE scene_id=s.id", "SELECT i FROM t WHERE 0"), "performers.tags" => ("SELECT t.tag_id FROM scene_performers x JOIN performer_tags t USING(performer_id) WHERE x.scene_id=s.id", "SELECT child_id FROM tag_parents JOIN t ON parent_id=i"), _ => ("SELECT s.studio_id WHERE s.studio_id IS NOT NULL", "SELECT id FROM studios JOIN t ON parent_id=i") };
        if op == "is_null" { return format!("NOT EXISTS({own})"); }
        let set = format!("SELECT value FROM json_each({})", arg(x.to_string().into()));
        return if v["children"] == true { format!("EXISTS({own} INTERSECT SELECT i FROM (WITH RECURSIVE t(i) AS ({set} UNION {tree}) SELECT i FROM t))") } else { format!("EXISTS({own} INTERSECT {set})") };
    }
    if f == "services" { let own = "SELECT service FROM external_ids WHERE kind='scene' AND item=s.id"; return if op == "is_null" { format!("NOT EXISTS({own})") } else { format!("EXISTS({own} INTERSECT SELECT value FROM json_each({}))", arg(x.to_string().into())) }; }
    if f == "links" { return if op == "is_null" { "NOT EXISTS(SELECT 1 FROM links WHERE kind='scene' AND item=s.id AND trim(url)<>'')".into() } else { format!("EXISTS(SELECT 1 FROM links WHERE kind='scene' AND item=s.id AND instr(lower(url),lower({}))>0)", arg(x.as_str().unwrap().to_string().into())) }; }
    if CHOICES.contains(&f) {
        let col = choice(f);
        return if op == "is_null" { format!("{col} IS NULL") } else { format!("coalesce({col} IN (SELECT lower(value) FROM json_each({})),0)", arg(x.to_string().into())) };
    }
    if let "code" | "director" = f {
        let col = format!("nullif(lower(trim(coalesce(s.{f},''))),'')");
        return if op == "is_null" { format!("{col} IS NULL") } else { let x = arg(x.as_str().unwrap().to_string().into()); if op == "eq" { format!("coalesce({col}=lower({x}),0)") } else { format!("coalesce(instr({col},lower({x}))>0,0)") } };
    }
    if let "title" | "details" | "path" | "moment.title" = f {
        let col = match f { "path" => "(iif(d.path='','',d.path||'/')||f.name)", "moment.title" => "nullif(m.title,'')", "title" => "s.title", _ => "s.details" };
        return match op { "is_null" => format!("{col} IS NULL"), "eq" => format!("coalesce(lower({col})=lower({}),0)", arg(x.as_str().unwrap().to_string().into())), _ => format!("coalesce(instr(lower({col}),lower({}))>0,0)", arg(x.as_str().unwrap().to_string().into())) };
    }
    if f == "folder" {
        let (at, set) = ("(d.root_id||iif(d.path='','','/'||d.path))", arg(x.to_string().into()));
        return format!("EXISTS(SELECT 1 FROM json_each({set}) w WHERE {at}=w.value{})", if v["children"] == true { format!(" OR substr({at},1,length(w.value)+1)=w.value||'/'") } else { String::new() });
    }
    if f == "id" { return format!("s.id IN (SELECT value FROM json_each({}))", arg(x.to_string().into())); }
    if f == "cover" { return "s.cover IS NULL".into(); }
    if f == "file" { return "f.missing_since IS NOT NULL".into(); }
    let col = match f {
        "date" => "CAST(substr(replace(s.date,'-','')||'0000',1,8) AS INT)".into(), "production_date" => "CAST(substr(replace(nullif(s.production_date,''),'-','')||'0000',1,8) AS INT)".into(),
        "tag_count" => "(SELECT count(DISTINCT tag_id) FROM scene_tags WHERE scene_id=s.id)".into(), "performer_count" => "(SELECT count(DISTINCT performer_id) FROM scene_performers WHERE scene_id=s.id)".into(), "duration" | "height" | "size" | "width" | "frame_rate" | "bit_rate" => format!("f.{f}"), "moments" => "(SELECT count(*) FROM markers WHERE scene_id=s.id)".into(),
        "my.favorite_performer" => format!("EXISTS(SELECT 1 FROM scene_performers x JOIN favorites v ON v.kind='performer' AND v.item=x.performer_id AND v.profile_id={person} WHERE x.scene_id=s.id)"),
        "service_count" => "(SELECT count(DISTINCT service) FROM external_ids WHERE kind='scene' AND item=s.id)".into(),
        "file_count" => format!("(SELECT count(*) FROM scene_files x JOIN files g ON g.id=x.file_id JOIN folders gd ON gd.id=g.folder_id WHERE x.scene_id=s.id{})", if person == 12 { " AND gd.root_id=1" } else { "" }),
        "my.rating" => format!("(SELECT rating FROM ratings WHERE kind='scene' AND item=s.id AND profile_id={person})"),
        "my.plays" => format!("(SELECT count(*) FROM history WHERE what='play' AND scene_id=s.id AND profile_id={person})"),
        "my.last_played" => format!("(SELECT max(at) FROM history WHERE what='play' AND scene_id=s.id AND profile_id={person})"),
        "my.favorite" => format!("EXISTS(SELECT 1 FROM favorites WHERE kind='scene' AND item=s.id AND profile_id={person})"),
        "my.sparks" => format!("((SELECT count(*) FROM history WHERE what='o' AND scene_id=s.id AND profile_id={person})+(SELECT count(*) FROM sparks WHERE scene_id=s.id AND profile_id={person}))"),
        "my.resume" => format!("coalesce((SELECT resume_at FROM progress WHERE scene_id=s.id AND profile_id={person}),0)"),
        "duplicate" | "fingerprint" | "looks" => print(f, person),
        "my.unfinished" => format!("EXISTS(SELECT 1 FROM progress WHERE scene_id=s.id AND profile_id={person} AND resume_at>0)"),
        "my.watched" => format!("(SELECT watched FROM progress WHERE scene_id=s.id AND profile_id={person})"),
        "my.watched_part" => format!("(SELECT watched*100/nullif(f.duration,0) FROM progress WHERE scene_id=s.id AND profile_id={person})"),
        "age_at_scene" => years.into(), "moment.seconds" => "m.seconds".into(), "moment.length" => "(m.end_seconds-m.seconds)".into(), "moment.created_at" => "m.created_at".into(),
        _ => format!("s.{f}"),
    };
    let one = |x: &Value| x.as_str().map_or_else(|| x.as_bool().map_or_else(|| x.as_f64().unwrap(), |b| b as i64 as f64), day);
    let test = match op { "is_null" => format!("{col} IS NULL"), "between" => format!("{col} BETWEEN {} AND {}", one(&x[0]), one(&x[1])), _ => format!("{col}{}{}", match op { "eq" => "=", "gt" => ">", "gte" => ">=", "lt" => "<", _ => "<=" }, one(x)) };
    if f == "age_at_scene" { format!("EXISTS(SELECT 1 FROM scene_performers x JOIN performers p ON p.id=x.performer_id WHERE x.scene_id=s.id AND {test})") } else { test }
}
/// Whether a file has a fingerprint, or a copy someone can see: the same kind, value and size.
fn print(f: &str, person: i64) -> String {
    match f {
        "duplicate" => format!("EXISTS(SELECT 1 FROM fingerprints p JOIN fingerprints q ON q.type=p.type AND lower(q.value)=lower(p.value) AND q.file_id<>p.file_id JOIN files g ON g.id=q.file_id JOIN folders gd ON gd.id=g.folder_id
            WHERE p.file_id=f.id AND f.missing_since IS NULL AND p.type<>'phash' AND p.value<>'' AND g.size=f.size AND g.missing_since IS NULL AND EXISTS(SELECT 1 FROM scene_files WHERE file_id=g.id){})", if person == 12 { " AND gd.root_id=1" } else { "" }),
        f => format!("EXISTS(SELECT 1 FROM fingerprints p WHERE p.file_id=f.id AND p.value<>'' AND p.type{}'phash')", if f == "looks" { "=" } else { "<>" }),
    }
}
const CODECS: [&str; 9] = ["h264", "HEVC", "av1", "never seen", "aac", "none", "mp4", "portrait", "square"];
const CHOICES: [&str; 4] = ["video_codec", "audio_codec", "container", "orientation"];
/// Such a field in SQL: lower case, null if it isn't known. A file that was read and has no sound says so.
fn choice(f: &str) -> String {
    if f == "orientation" { return "(CASE sign(nullif(f.width,0)-nullif(f.height,0)) WHEN 1 THEN 'landscape' WHEN 0 THEN 'square' WHEN -1 THEN 'portrait' END)".into(); }
    let own = format!("nullif(lower(trim(coalesce(f.{f},''))),'')");
    if f == "audio_codec" { format!("coalesce({own},iif({},'none',NULL))", choice("video_codec") + " IS NOT NULL") } else { own }
}
pub(crate) fn filter(r: &mut StdRng, depth: usize, m: bool) -> Value {
    if depth < 3 && r.random_bool(0.45) {
        let parts: Vec<Value> = (0..r.random_range(0..4)).map(|_| filter(r, depth + 1, m)).collect();
        return match r.random_range(0..3) { 0 => json!({"all": parts}), 1 => json!({"any": parts}), _ => json!({"not": filter(r, depth + 1, m)}) };
    }
    let ids: Vec<i64> = (0..r.random_range(1..4)).map(|_| r.random_range(1..12)).collect();
    let pick = |r: &mut StdRng, v: &[&'static str]| v[r.random_range(0..v.len())];
    let op = pick(r, &["eq", "gt", "gte", "lt", "lte", "is_null"]);
    let some = pick(r, &["any", "any", "is_null"]);
    if m && r.random_bool(0.4) {
        let field = pick(r, &["moment.seconds", "moment.length", "moment.created_at"]);
        return match r.random_range(0..4) {
            0 => json!({"field": "moment.title", "op": pick(r, &["contains", "is_null"]), "value": pick(r, &["KITE", "e 1", "zz"])}),
            1 => json!({"field": field, "op": "between", "value": [r.random_range(-1..30), r.random_range(0..40)]}),
            _ => json!({"field": field, "op": op, "value": r.random_range(-1..40)}),
        };
    }
    match r.random_range(0..18) {
        17 => json!({"field": pick(r, &["duplicate", "fingerprint", "looks"]), "op": "eq", "value": r.random_bool(0.5)}),
        11 => json!({"field": "folder", "op": "any", "value": [pick(r, &["1", "1/films", "1/films/new", "2", "2/x", "1/none"]), pick(r, &["1/filmsx", "1/films", "9"])], "children": r.random_bool(0.5)}),
        12 => { let f = pick(r, &["path", "details", "title"]); json!({"field": f, "op": pick(r, if f == "details" { &["contains", "is_null"] } else { &["contains", "eq"] }), "value": pick(r, &["Films/", "1x.MP4", "3x.mp4", "a%b", "KITE", "ab1", "films_"])}) }
        13 => json!({"field": pick(r, &["cover", "file"]), "op": "is_null"}),
        14 => if r.random_bool(0.4) { json!({"field": "id", "op": "any", "value": [r.random_range(0..320), r.random_range(0..320), 5]}) } else { json!({"field": "age_at_scene", "op": pick(r, &["eq", "gt", "gte", "lt", "lte"]), "value": r.random_range(15..45)}) },
        15 => { let f = pick(r, &["services", "links", "performers.tags"]); match f {
            "services" => json!({"field": f, "op": some, "value": [pick(r, &["https://a.example", "https://b.example", "https://none.example"])]}),
            "links" => json!({"field": f, "op": pick(r, &["contains", "contains", "is_null"]), "value": pick(r, &["A.Example", "/1", "nowhere"])}),
            _ => json!({"field": f, "op": some, "value": ids, "children": r.random_bool(0.5)}),
        } }
        16 => json!({"field": pick(r, &["file_count", "service_count", "my.favorite_performer"]), "op": op, "value": r.random_range(0..3)}),
        9 => json!({"field": pick(r, &["code", "director"]), "op": pick(r, &["contains", "eq", "is_null"]), "value": pick(r, &["Ab", "ab 1", "zz"])}),
        10 => json!({"field": "production_date", "op": op, "value": pick(r, &["2011", "2012-03-01", "2013-05"])}),
        8 => { let some: Vec<&str> = (0..r.random_range(1..3)).map(|_| pick(r, &CODECS)).collect(); json!({"field": pick(r, &CHOICES), "op": pick(r, &["any", "any", "is_null"]), "value": some}) }
        0 | 1 => json!({"field": if m && r.random_bool(0.5) { "scene.tags" } else { "tags" }, "op": some, "value": ids, "children": r.random_bool(0.5)}),
        2 => json!({"field": pick(r, &["performers", "studio"]), "op": some, "value": ids, "children": true}),
        3 => json!({"field": "date", "op": op, "value": pick(r, &["2011", "2012-03-01", "2020", "2013-05"])}),
        4 => json!({"field": "title", "op": "contains", "value": pick(r, &["A", "b1", "hid"])}),
        5 => { let mut p = json!({"in": {"type": [pick(r, &["Fake", "Natural"])]}}); for (k, a, b) in [("age", 15, 35), ("cm", 150, 185), ("cup", 0, 6), ("hips", 30, 42)] { if r.random_bool(0.4) { let x = r.random_range(a..b); p[k] = if r.random_bool(0.5) { json!([x, null]) } else { json!([x, x + 4]) }; } } if r.random_bool(0.3) { let v = p["in"].take(); p.as_object_mut().unwrap().remove("in"); p["out"] = v; } json!({"performer": p}) }
        6 => json!({"field": pick(r, &["duration", "my.rating"]), "op": "between", "value": [r.random_range(-1..50), r.random_range(30..100)]}),
        _ => json!({"field": pick(r, &["my.rating", "duration", "my.plays", "my.last_played", "organized", "height", "moments", "size", "width", "frame_rate", "bit_rate", "tag_count", "performer_count", "created_at", "updated_at", "my.favorite", "my.sparks", "my.resume", "my.unfinished", "my.watched", "my.watched_part"]), "op": op, "value": if r.random_bool(0.4) { r.random_range(-1..3) } else { r.random_range(0..60) }}),
    }
}

/// The made-up library with values missing here and there, and some that nearly fit: other spelling, a folder with a similar name.
pub(crate) fn uneven(dir: &std::path::Path) -> Arc<App> {
    let a = library(dir, 300);
    a.db.write(|c| Ok(c.execute_batch("UPDATE files SET video_codec=CASE id%6 WHEN 0 THEN 'HEVC' WHEN 1 THEN 'hevc ' WHEN 2 THEN NULL WHEN 3 THEN '' WHEN 4 THEN 'av1' ELSE 'h264' END,
        audio_codec=CASE id%4 WHEN 0 THEN NULL WHEN 1 THEN ' ' WHEN 2 THEN 'AAC' ELSE 'opus' END,container=iif(id%3,'mp4',NULL),width=nullif(id%60,7),frame_rate=nullif(id%50,3)+0.5*(id%2),bit_rate=nullif(id%40,5);
        UPDATE scenes SET code=CASE id%5 WHEN 0 THEN NULL WHEN 1 THEN '' WHEN 2 THEN ' AB 1 ' WHEN 3 THEN 'xab' ELSE 'c' END,director=iif(id%3,NULL,'Ab '||id%4),production_date=CASE id%6 WHEN 0 THEN NULL WHEN 1 THEN '' WHEN 2 THEN '2011' WHEN 3 THEN '2012-03' ELSE '2013-05-0'||(id%9+1) END,
        details=CASE id%4 WHEN 0 THEN 'A paper kite' WHEN 1 THEN 'a%b' END,updated_at=id%40,cover=iif(id%7,cover,NULL);
        INSERT INTO folders VALUES(3,1,'films',NULL),(4,1,'films/new',NULL),(5,1,'filmsx',NULL); UPDATE files SET folder_id=1+id%5 WHERE folder_id=1 AND id%5>1; UPDATE files SET missing_since=9 WHERE id%11=0;
        INSERT INTO favorites SELECT 11+id%2,'scene',id FROM scenes WHERE id%3=0; INSERT INTO history(profile_id,scene_id,what,at) SELECT 11+id%2,id,'o',7 FROM scenes WHERE id%4=0; INSERT INTO sparks(profile_id,scene_id,seconds,at,request) SELECT 11+id%2,id,id,7,'s'||id FROM scenes WHERE id%6=0; UPDATE progress SET resume_at=(scene_id*profile_id)%4*(scene_id%13),watched=(scene_id*7)%90; DELETE FROM progress WHERE scene_id%6=0;
        INSERT INTO markers(id,scene_id,seconds,end_seconds,title,tag_id,created_at) SELECT 10000+id,id,id%30,iif(id%3,id%30+id%20,NULL),CASE id%6 WHEN 1 THEN 'Kite '||id WHEN 3 THEN '' END,iif(id%5,1+id%11,NULL),id%35 FROM scenes WHERE id%2;
        INSERT INTO marker_tags SELECT id,1+id%7 FROM markers WHERE id%3=0;
        INSERT OR IGNORE INTO scene_files SELECT file_id,id FROM scenes WHERE file_id IS NOT NULL;
        INSERT INTO files(id,folder_id,name,size,duration,height,mtime_ns,added_at,video_codec,container,missing_since) SELECT 900000+id,iif(id%4,1+id%5,2),'other '||id||'.mkv',id%9,id%50,id%60,0,0,iif(id%3,'av1','h264'),iif(id%2,'mkv','mp4'),iif(id%7,NULL,9) FROM scenes WHERE id%3<2;
        INSERT INTO scene_files SELECT 900000+id,id FROM scenes WHERE id%3<2; UPDATE files SET size=id%9;
        DELETE FROM fingerprints; INSERT INTO fingerprints SELECT id,'oshash',iif(id%2,'K','k')||(id%37) FROM files WHERE id%5; INSERT INTO fingerprints SELECT id,'md5','k'||(id%41) FROM files WHERE id%3=0; INSERT INTO fingerprints SELECT id,'phash','k'||(id%7) FROM files WHERE id%4;
        DELETE FROM external_ids WHERE kind='scene'; DELETE FROM links WHERE kind='scene';
        INSERT INTO external_ids(kind,item,service,id) SELECT 'scene',id,'https://a.example','x'||id FROM scenes WHERE id%3 UNION ALL SELECT 'scene',id,'https://b.example','y'||id FROM scenes WHERE id%4=0 UNION ALL SELECT 'scene',id,'https://b.example','z'||id FROM scenes WHERE id%8=0;
        INSERT INTO links(kind,item,position,url) SELECT 'scene',id,0,iif(id%5,'https://A.example/'||id,' ') FROM scenes WHERE id%2 UNION ALL SELECT 'scene',id,1,'https://c.example/' FROM scenes WHERE id%7=0;
        DELETE FROM performer_tags; INSERT INTO performer_tags SELECT id,1+id%5 FROM performers WHERE id%4 UNION SELECT id,9 FROM performers WHERE id%3=0; INSERT INTO favorites SELECT 11+id%2,'performer',id FROM performers WHERE id%3")?)).unwrap();
    a.index.load(&a.db).unwrap();
    a
}

#[test]
fn the_index_agrees_with_sql_for_two_people() {
    let t = tempfile::tempdir().unwrap();
    let a = uneven(t.path());
    let r = &mut StdRng::seed_from_u64(2);
    let (mut some, mut performers) = (0, 0);
    for round in 0..2000 {
        let person = 11 + round % 2;
        let who = Viewer { profile: person, libraries: (person == 12).then(|| vec![1]), edits: false, within: None };
        if round % 25 == 5 {
            // Scenes that change and new ones, read again in place.
            let s = r.random_range(1..300);
            let new: i64 = a.db.write(|c| {
                c.execute("UPDATE scenes SET title=?2,date=?3,studio_id=?4 WHERE id=?1", params![s, format!("Ab{round}"), "2012-03-04", r.random_range(1..11)])?;
                // Its file turned out to be something else.
                c.execute("UPDATE files SET video_codec=?2 WHERE id=(SELECT file_id FROM scenes WHERE id=?1)", params![s, [Some("vp9"), Some("AV1"), None][round as usize / 25 % 3]])?;
                c.execute("DELETE FROM scene_tags WHERE scene_id=?1", [s])?;
                c.execute("INSERT INTO scene_tags VALUES(?1,?2)", [s, r.random_range(1..11)])?;
                c.execute("INSERT OR IGNORE INTO scene_performers VALUES(?1,?2)", [s, r.random_range(1..11)])?;
                c.execute("INSERT INTO files(folder_id,name,size,mtime_ns,added_at,duration) VALUES(?1,?2,9,0,0,30)", params![r.random_range(1..3), format!("new{round}.mp4")])?;
                c.execute("INSERT INTO scenes(created_at,updated_at,file_id) VALUES(0,0,?1)", [c.last_insert_rowid()])?;
                let new = c.last_insert_rowid();
                c.execute("INSERT INTO scene_tags VALUES(?1,3)", [new])?;
                Ok(new)
            }).unwrap();
            a.library_changed(&[new, s]).unwrap();
        }
        if round % 500 == 499 { let s = 301 + round as i64 / 100; assert_eq!(a.db.write(|c| Ok(c.execute("DELETE FROM scenes WHERE id=?1", [s])?)).unwrap(), 1); a.library_changed(&[s]).unwrap(); }
        if round % 10 == 0 {
            let s = r.random_range(1..300);
            a.db.write(|c| { c.execute("INSERT INTO ratings VALUES(?1,'scene',?2,?3) ON CONFLICT DO UPDATE SET rating=excluded.rating", [person, s, r.random_range(1..100)])?; c.execute("INSERT INTO history(profile_id,scene_id,what,at) VALUES(?1,?2,'play',50)", [person, s])?; Ok(()) }).unwrap();
            a.changed_mine(person, s).unwrap();
        }
        let f = filter(r, 0, false);
        a.db.read(|c| {
            let mut args = vec![];
            let text = format!("SELECT s.id FROM scenes s JOIN files f ON f.id=s.file_id JOIN folders d ON d.id=f.folder_id WHERE (d.root_id=1 OR {person}=11) AND {} ORDER BY s.id", sql(&f, person, false, &mut args));
            let want: Vec<i64> = c.prepare(&text)?.query_map(rusqlite::params_from_iter(args), |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let got = a.index.query(c, &who, Some(&f), "", "id", false)?;
            assert_eq!(got, want, "round {round}, {f}\n{text}");
            // Performers are found by the scenes they are in with the same filters.
            let mut cast: Vec<i64> = a.index.in_scenes(c, &who, &f)?.into_iter().collect(); cast.sort();
            let there: Vec<i64> = c.prepare_cached("SELECT DISTINCT performer_id FROM scene_performers WHERE scene_id IN (SELECT value FROM json_each(?1)) ORDER BY 1")?.query_map([serde_json::to_string(&want)?], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            assert_eq!(cast, there, "round {round}, {f}");
            let sort = ["date", "my.rating", "my.plays", "title", "duration"][round as usize % 5];
            let mut sorted = a.index.query(c, &who, Some(&f), "", sort, round % 3 == 0)?;
            sorted.sort();
            assert_eq!(sorted, want);
            let (n, [tags, .., theirs], choices) = a.index.facets(c, &who, Some(&f), "", 99)?;
            let of_people: Vec<(i64, u64)> = c.prepare("SELECT t.tag_id,count(DISTINCT x.scene_id) FROM scene_performers x JOIN performer_tags t USING(performer_id) WHERE x.scene_id IN (SELECT value FROM json_each(?1)) GROUP BY 1 ORDER BY 1")?.query_map([serde_json::to_string(&want)?], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?.collect::<rusqlite::Result<_>>()?;
            let mut theirs: Vec<(i64, u64)> = theirs.iter().map(|t| (t.id, t.count)).collect(); theirs.sort();
            assert_eq!(theirs, of_people);
            assert_eq!(n, want.len());
            for (field, got) in choices {
                if field == "services" {
                    let want: Vec<(String, u64)> = c.prepare("SELECT service,count(DISTINCT item) FROM external_ids WHERE kind='scene' AND item IN (SELECT value FROM json_each(?1)) GROUP BY 1 ORDER BY 2 DESC,1")?.query_map([serde_json::to_string(&want)?], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?.collect::<rusqlite::Result<_>>()?;
                    assert_eq!(got, want); continue;
                }
                let want: Vec<(String, u64)> = c.prepare(&format!("SELECT {0} w,count(*) FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id IN (SELECT value FROM json_each(?1)) AND {0} IS NOT NULL GROUP BY 1 ORDER BY 2 DESC,1", choice(field)))?.query_map([serde_json::to_string(&want)?], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?.collect::<rusqlite::Result<_>>()?;
                assert_eq!(got, want, "{field}");
            }
            let all: i64 = c.query_row("SELECT count(*) FROM scene_tags WHERE scene_id IN (SELECT value FROM json_each(?1))", [serde_json::to_string(&want)?], |r| r.get(0))?;
            assert_eq!(tags.iter().map(|t| t.count as i64).sum::<i64>(), all);
            some += (!want.is_empty() && want.len() < 200) as i32;
            performers += (f.to_string().contains("performer\"") && !want.is_empty()) as i32;
            Ok(())
        }).unwrap();
    }
    assert!(some > 500 && performers > 100, "the filters have to find something for this to mean anything: {some}, {performers}");
}

/// The same for moments, and every page of a list together is the whole list.
#[tokio::test]
async fn moments_and_pages_agree_with_sql_for_two_people() {
    let t = tempfile::tempdir().unwrap();
    let a = uneven(t.path());
    let r = &mut StdRng::seed_from_u64(3);
    let mut some = 0;
    for round in 0..1000 {
        let person = 11 + round % 2;
        let who = Viewer { profile: person, libraries: (person == 12).then(|| vec![1]), edits: false, within: None };
        let f = filter(r, 0, true);
        a.db.read(|c| {
            let mut args = vec![];
            let text = format!("SELECT m.id FROM markers m JOIN scenes s ON s.id=m.scene_id JOIN files f ON f.id=s.file_id JOIN folders d ON d.id=f.folder_id WHERE (d.root_id=1 OR {person}=11) AND {} ORDER BY m.id", sql(&f, person, true, &mut args));
            let want: Vec<i64> = c.prepare(&text)?.query_map(rusqlite::params_from_iter(args), |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let mut got = a.index.moments(c, &who, Some(&f), "", ["created_at", "seconds", "name", "date", "title"][round as usize % 5], round % 3 == 0)?;
            got.sort();
            assert_eq!(got, want, "round {round}, {f}\n{text}");
            some += (!want.is_empty() && want.len() < 150) as i32;
            Ok(())
        }).unwrap();
    }
    assert!(some > 300, "the filters have to find something for this to mean anything: {some}");
    let two = Client::signed_in(&a, "Two").await;
    let ids = |v: &Value| v["items"].as_array().unwrap().iter().map(|i| i["id"].as_i64().unwrap()).collect::<Vec<_>>();
    for round in 0..24 {
        // Sorted by something many share, where a page could repeat or skip one.
        let (path, sort) = [("/scenes/query", "my.plays"), ("/moments/query", "seconds"), ("/scenes/query", "organized"), ("/moments/query", "date")][round % 4];
        let ask = json!({"filter": filter(r, 1, round % 2 == 1), "sort": sort, "desc": round % 3 == 0});
        let page = |offset: usize, limit: usize| { let mut q = ask.clone(); q["offset"] = offset.into(); q["limit"] = limit.into(); two.ask("POST", path, Some(q)) };
        let whole = page(0, 500).await.json();
        let mut all = vec![];
        for n in 0..whole["total"].as_u64().unwrap() as usize / 17 + 1 { let p = page(n * 17, 17).await.json(); assert_eq!(p["total"], whole["total"]); all.extend(ids(&p)); }
        assert_eq!(all, ids(&whole), "{path} {ask}");
    }
}

/// How long filters take in a library of 24,000 scenes, broad and narrow. Run it by hand, see docs/development.md.
#[test]
#[ignore = "measures, by hand"]
fn how_long_filters_take() {
    let t = tempfile::tempdir().unwrap();
    let a = uneven(t.path());
    a.db.write(|c| Ok(c.execute_batch("CREATE TEMP TABLE n AS WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<79) SELECT i*1000 AS k FROM n;
        INSERT INTO files(id,folder_id,name,size,mtime_ns,added_at,duration,height,width,video_codec,audio_codec) SELECT id+k,folder_id,k||name,size+k%977,0,0,duration,height,width,video_codec,audio_codec FROM files,n WHERE id<=300;
        INSERT INTO scenes(id,title,date,studio_id,organized,created_at,updated_at,file_id,cover,details) SELECT id+k,title,date,studio_id,organized,created_at,updated_at,id+k,cover,details FROM scenes,n WHERE id<=300;
        INSERT INTO scene_files SELECT id+k,id+k FROM scenes,n WHERE id<=300; INSERT INTO fingerprints SELECT file_id+k,type,value||'-'||k FROM fingerprints,n WHERE file_id<=300;
        INSERT INTO scene_tags SELECT scene_id+k,tag_id FROM scene_tags,n WHERE scene_id<=300; INSERT INTO scene_performers SELECT scene_id+k,performer_id FROM scene_performers,n WHERE scene_id<=300;
        INSERT INTO history(profile_id,scene_id,what,at) SELECT profile_id,scene_id+k,what,at FROM history,n WHERE scene_id<=300;
        INSERT INTO markers(scene_id,seconds,end_seconds,title,tag_id,created_at) SELECT scene_id+k,seconds,end_seconds,title,tag_id,created_at FROM markers,n WHERE scene_id<=300")?)).unwrap();
    a.index.load(&a.db).unwrap();
    let who = Viewer { profile: 12, libraries: Some(vec![1]), edits: false, within: None };
    let is = |field: &str, op: &str, value: Value| json!({"field": field, "op": op, "value": value});
    let mut slow = json!([]); for i in 0..12 { slow.as_array_mut().unwrap().push(json!({"any": [is("duration", "gt", json!(i * 7)), {"not": is("tags", "any", json!([i + 1]))}, {"performer": {"age": [20 + i, null]}}]})); }
    println!("{:<34}{:>8}{:>10}{:>10}  (ms)", "", "found", "median", "slowest");
    a.db.read(|c| {
        for (name, moments, f) in [
            ("everything", false, Value::Null), ("broad: longer than 1 s", false, is("duration", "gt", json!(1))), ("narrow: one size", false, is("size", "eq", json!(12))),
            ("a tag and those below", false, json!({"field": "tags", "op": "any", "value": [1], "children": true})), ("a folder and those below", false, json!({"field": "folder", "op": "any", "value": ["1/films"], "children": true})),
            ("same performer: age and cup", false, json!({"performer": {"age": [25, 30], "cup": [1, 3]}})), ("my plays", false, is("my.plays", "gte", json!(2))), ("files there twice", false, is("duplicate", "eq", json!(true))), ("text in the details", false, is("details", "contains", json!("kite"))),
            ("12 groups of 3", false, json!({"all": slow})), ("moments: longer than 5 s", true, is("moment.length", "gt", json!(5))), ("moments: scene and title", true, json!({"all": [is("duration", "gt", json!(20)), is("moment.title", "contains", json!("kite"))]})),
        ] {
            let f = (!f.is_null()).then_some(&f);
            let (mut took, mut n) = (vec![], 0);
            for _ in 0..41 { let at = std::time::Instant::now(); n = if moments { a.index.moments(c, &who, f, "", "seconds", true)? } else { a.index.query(c, &who, f, "", "date", true)? }.len(); took.push(at.elapsed().as_secs_f64() * 1e3); }
            took.remove(0); took.sort_by(f64::total_cmp);
            println!("{name:<34}{n:>8}{:>10.2}{:>10.2}", took[20], took[39]);
        }
        Ok(())
    }).unwrap();
}

#[test]
fn ages_and_orders() {
    assert_eq!((age("1990-05-10", "2020-05-09"), age("1990-05-10", "2020-05-10"), age("1990", "2020-02"), age("", "2020")), (Some(29.0), Some(30.0), Some(30.0), None));
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 60);
    let who = Viewer { profile: 11, libraries: None, edits: false, within: None };
    a.db.read(|c| {
        for (sort, col) in [("date", "s.date"), ("my.rating", "(SELECT rating FROM ratings WHERE kind='scene' AND item=s.id AND profile_id=11)"), ("title", "lower(coalesce(s.title,f.name))")] {
            for desc in [false, true] {
                let d = if desc { "DESC" } else { "ASC" };
                let want: Vec<i64> = c.prepare(&format!("SELECT s.id FROM scenes s JOIN files f ON f.id=s.file_id ORDER BY {col} {d} NULLS LAST,s.id {d}"))?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                assert_eq!(a.index.query(c, &who, None, "", sort, desc)?, want, "{sort} {d}");
            }
        }
        Ok(())
    }).unwrap();
}

/// Every condition Stash can save that we have a place for, with what it has to become. Null means it can't be moved.
#[test]
fn stash_conditions_become_the_same_question() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 60);
    let who = Viewer { profile: 11, libraries: None, edits: false, within: None };
    let is = |f: &str, op: &str, v: Value| json!({"field": f, "op": op, "value": v});
    let none = |f: &str| json!({"field": f, "op": "is_null"});
    let not = |v: Value| json!({"not": v});
    let any = |f: &str, v: Value, children: bool| json!({"field": f, "op": "any", "value": v, "children": children});
    let any0 = |f: &str, w: &str| json!({"field": f, "op": "any", "value": [w]});
    let list = |m: &str, items: Value, depth: i64| json!({"modifier": m, "value": {"items": items, "excluded": [], "depth": depth}});
    let m = |m: &str, v: Value| json!({"modifier": m, "value": v});
    let (one, two, at) = (json!([{"id": "1"}]), json!([{"id": "1"}, {"id": 2}]), "https://example.com/graphql");
    let table = [
        ("SCENES", "performers", list("INCLUDES", two.clone(), 0), any("performers", json!([1, 2]), false)), ("SCENES", "performers", m("INCLUDES", json!(["1"])), any("performers", json!([1]), false)),
        ("SCENES", "studios", list("INCLUDES", one.clone(), -1), any("studio", json!([1]), true)), ("SCENES", "studios", m("IS_NULL", Value::Null), none("studio")), ("SCENES", "tags", m("NOT_NULL", Value::Null), not(none("tags"))),
        ("SCENES", "tags", list("EXCLUDES", one.clone(), 0), not(any("tags", json!([1]), false))), ("SCENES", "tags", list("EQUALS", one.clone(), 0), Value::Null), ("SCENES", "tags", m("INCLUDES", json!([{"label": "no id"}])), Value::Null),
        ("MARKERS", "tags", list("INCLUDES", one.clone(), 0), Value::Null), ("SCENE_MARKERS", "scene_tags", list("INCLUDES", one.clone(), 0), any("scene.tags", json!([1]), false)), ("SCENE_MARKERS", "performers", list("INCLUDES", one.clone(), 0), any("scene.performers", json!([1]), false)),
        ("TAGS", "parents", list("INCLUDES", one.clone(), 0), any("parents", json!([1]), false)), ("TAGS", "children", list("INCLUDES", one.clone(), 0), any("children", json!([1]), false)), ("STUDIOS", "parents", list("INCLUDES", one.clone(), 0), any("parents", json!([1]), false)),
        ("SCENES", "organized", m("EQUALS", json!(true)), is("organized", "eq", json!(true))), ("SCENES", "organized", m("EQUALS", json!("maybe")), Value::Null), ("PERFORMERS", "filter_favorites", m("EQUALS", json!("true")), is("my.favorite", "eq", json!(true))), ("TAGS", "favorite", m("EQUALS", json!(false)), is("my.favorite", "eq", json!(false))),
        ("SCENES", "video_codec", m("EQUALS", json!("HEVC")), is("video_codec", "any", json!(["hevc"]))), ("SCENES", "video_codec", m("IS_NULL", json!("")), none("video_codec")), ("SCENES", "video_codec", m("INCLUDES", json!("26")), Value::Null), ("SCENES", "video_codec", m("EQUALS", json!(" ")), Value::Null),
        ("SCENES", "audio_codec", m("IS_NULL", json!("")), json!({"any": [none("audio_codec"), any0("audio_codec", "none")]})), ("SCENES", "audio_codec", m("NOT_EQUALS", json!("aac")), not(any0("audio_codec", "aac"))), ("SCENES", "tag_count", m("LESS_THAN", json!({"value": 3})), is("tag_count", "lt", json!(3))), ("PERFORMERS", "tag_count", m("LESS_THAN", json!({"value": 3})), Value::Null), ("SCENES", "code", m("INCLUDES", json!("AB")), is("code", "contains", json!("AB"))), ("SCENES", "director", m("IS_NULL", json!("")), none("director")),
        ("SCENES", "production_date", m("GREATER_THAN", json!({"value": "2012-01-01"})), is("production_date", "gt", json!("2012-01-01"))), ("SCENES", "is_missing", m("EQUALS", json!("director")), none("director")), ("SCENES", "bitrate", m("GREATER_THAN", json!({"value": 5000000})), is("bit_rate", "gt", json!(5000000))),
        ("SCENES", "stash_id_endpoint", m("IS_NULL", json!({"endpoint": at, "stashID": ""})), not(is("services", "any", json!([at])))), ("SCENES", "stash_id_endpoint", m("NOT_NULL", json!({"endpoint": at})), is("services", "any", json!([at]))),
        ("SCENES", "stash_id_endpoint", m("EQUALS", json!({"endpoint": at})), Value::Null), ("SCENES", "stash_id_endpoint", m("NOT_NULL", json!({"endpoint": at, "stashID": "abc"})), Value::Null),
        ("SCENES", "is_missing", m("EQUALS", json!("date")), none("date")), ("SCENES", "is_missing", json!("cover"), none("cover")), ("PERFORMERS", "is_missing", m("EQUALS", json!("image")), none("picture")), ("PERFORMERS", "is_missing", m("EQUALS", json!("height")), none("height_cm")), ("SCENES", "is_missing", m("EQUALS", json!("url")), Value::Null),
        ("SCENES", "rating100", m("BETWEEN", json!({"value": 20, "value2": 60})), is("my.rating", "between", json!([20, 60]))), ("SCENES", "rating100", m("NOT_BETWEEN", json!({"value": 20, "value2": 60})), not(is("my.rating", "between", json!([20, 60])))), ("SCENES", "rating100", m("BETWEEN", json!({"value": 20})), Value::Null),
        ("SCENES", "rating100", m("IS_NULL", json!({"value": 0})), none("my.rating")), ("SCENES", "play_count", m("NOT_EQUALS", json!({"value": 0})), not(is("my.plays", "eq", json!(0)))), ("SCENES", "o_counter", m("LESS_THAN", json!({"value": 3})), is("my.sparks", "lt", json!(3))),
        ("SCENES", "last_played_at", m("NOT_NULL", Value::Null), not(none("my.last_played"))), ("SCENES", "performer_age", m("LESS_THAN", json!({"value": 30})), is("age_at_scene", "lt", json!(30))), ("SCENES", "duration", m("GREATER_THAN", json!({"value": 600})), is("duration", "gt", json!(600))),
        ("SCENES", "date", m("GREATER_THAN", json!({"value": "2012-01-01"})), is("date", "gt", json!("2012-01-01"))), ("SCENES", "title", m("EQUALS", json!("ab1")), is("title", "eq", json!("ab1"))), ("SCENES", "path", m("INCLUDES", json!("1x")), is("path", "contains", json!("1x"))),
        ("SCENES", "details", m("EXCLUDES", json!("x")), not(is("details", "contains", json!("x")))), ("SCENES", "title", m("MATCHES_REGEX", json!("a.*")), Value::Null), ("SCENES", "title", m("EQUALS", json!([1])), Value::Null), ("SCENES", "phash_distance", m("EQUALS", json!(1)), Value::Null),
        ("PERFORMERS", "age", m("GREATER_THAN", json!({"value": 30})), is("age", "gt", json!(30))), ("PERFORMERS", "height_cm", m("GREATER_THAN", json!({"value": 170})), is("height_cm", "gt", json!(170))), ("PERFORMERS", "gender", m("EQUALS", json!("FEMALE")), is("gender", "eq", json!("FEMALE"))), ("TAGS", "scene_count", m("EQUALS", json!({"value": 0})), is("scenes", "eq", json!(0))),
    ];
    let translate = |mode: &str, find: Value, o: Value| crate::filters::translate(mode, &find, &o, &Default::default()).map(|r| r.1);
    a.db.read(|c| {
        for (mode, name, condition, want) in &table {
            let got = translate(mode, json!({}), json!({*name: condition}));
            if want.is_null() { assert!(got.is_err(), "{mode} {name} {condition} can't be kept exactly, but gave {got:?}"); continue; }
            let got = got.unwrap_or_else(|e| panic!("{mode} {name} {condition}: {e}"));
            assert_eq!(got["filter"]["all"], json!([want]), "{mode} {name} {condition}");
            if *mode == "SCENES" { a.index.query(c, &who, Some(&got["filter"]), "", got["sort"].as_str().unwrap(), true).unwrap_or_else(|e| panic!("the index refuses {want}: {e}")); }
        }
        for (theirs, ours) in [("", "date"), ("rating", "my.rating"), ("play_count", "my.plays"), ("last_played_at", "my.last_played"), ("o_counter", "my.sparks"), ("random", "random"), ("title", "title"), ("duration", "duration"), ("created_at", "created_at")] {
            let q = translate("SCENES", json!({"sort": theirs}), json!({})).unwrap();
            assert_eq!(q["sort"], ours);
            if ours != "random" { a.index.query(c, &who, None, "", ours, false)?; }
        }
        for (mode, sort) in [("TAGS", "name"), ("SCENE_MARKERS", "created_at")] { assert_eq!(translate(mode, json!({}), json!({})).unwrap()["sort"], sort); }
        assert_eq!(translate("TAGS", json!({"sort": "scenes_count"}), json!({})).unwrap()["sort"], "scenes");
        Ok(())
    }).unwrap();
}

#[test]
fn text_services_ages_and_what_is_missing() {
    let t = tempfile::tempdir().unwrap();
    library(t.path(), 120);
    let c = Connection::open(t.path().join("alcova.db")).unwrap();
    c.execute_batch("UPDATE scenes SET details='A Long day' WHERE id%7=0; UPDATE scenes SET title='Ab1' WHERE id%13=0; UPDATE scenes SET cover=NULL WHERE id%11=0; UPDATE files SET missing_since=5 WHERE id%17=0;
        INSERT INTO external_ids(kind,item,service,id) SELECT 'scene',id,iif(id%2,'https://one.example','https://two.example'),'x'||id FROM scenes WHERE id%3=0;").unwrap();
    drop(c);
    let a = App::open(t.path(), serve::Config::default(), false).unwrap();
    let who = Viewer { profile: 11, libraries: None, edits: false, within: None };
    let year = "CAST(substr(s.date,1,4) AS INT)-CAST(substr(p.birthdate,1,4) AS INT)-(substr(iif(length(s.date)=4,s.date||'-01-01',s.date),6)<substr(p.birthdate,6))";
    let aged = |w: &str| format!("EXISTS(SELECT 1 FROM scene_performers x JOIN performers p ON p.id=x.performer_id WHERE x.scene_id=s.id AND {year} {w})");
    let table = [
        (json!({"field": "title", "op": "eq", "value": "AB1"}), "lower(s.title)='ab1'".into()), (json!({"field": "path", "op": "contains", "value": "1X.MP4"}), "f.name LIKE '%1x.mp4'".into()),
        (json!({"field": "details", "op": "contains", "value": "long"}), "s.details LIKE '%long%'".into()), (json!({"field": "details", "op": "is_null"}), "s.details IS NULL".into()), (json!({"field": "cover", "op": "is_null"}), "s.cover IS NULL".into()), (json!({"field": "title", "op": "is_null"}), "s.title IS NULL".into()), (json!({"field": "file", "op": "is_null"}), "f.missing_since IS NOT NULL".into()),
        (json!({"field": "services", "op": "any", "value": ["https://one.example"]}), "s.id%6=3".into()), (json!({"field": "services", "op": "is_null"}), "s.id%3>0".into()), (json!({"field": "id", "op": "any", "value": [3, 4, 999]}), "s.id IN (3,4)".into()),
        (json!({"field": "age_at_scene", "op": "lt", "value": 24}), aged("<24")), (json!({"field": "age_at_scene", "op": "between", "value": [22, 25]}), aged("BETWEEN 22 AND 25")), (json!({"performer": {"age": ["", "24"], "cup": [null, null]}}), aged("<=24")),
    ];
    a.db.read(|c| {
        for (f, w) in &table {
            let mut got = a.index.query(c, &who, Some(f), "", "date", false).unwrap_or_else(|e| panic!("{f}: {e}"));
            got.sort();
            let want: Vec<i64> = c.prepare(&format!("SELECT s.id FROM scenes s JOIN files f ON f.id=s.file_id WHERE {w} ORDER BY s.id"))?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            assert!(!want.is_empty() && want.len() < 120, "{w} has to choose some for this to mean anything");
            assert_eq!(got, want, "{f}");
        }
        // Something misspelt is refused, as ignoring it would show the wrong scenes.
        for f in [json!({"field": "nope", "value": 1}), json!({"value": 1}), json!({"field": "tags", "op": "any", "value": []}), json!({"field": "tags", "op": "any", "value": "1"}), json!({"field": "tags", "op": "any", "value": ["1"]}), json!({"field": "tags", "op": "eq", "value": [1]}), json!({"field": "tags", "op": "any", "value": [1], "child": true}),
            json!({"field": "title", "op": "gt", "value": "a"}), json!({"field": "title", "op": "eq", "value": 1}), json!({"field": "details", "op": "eq", "value": "a"}), json!({"field": "services", "op": "any", "value": "x"}), json!({"field": "date", "op": "between", "value": ["2020"]}), json!({"field": "duration", "op": "eq", "value": "ten"}), json!({"field": "duration", "op": "like", "value": 1}),
            json!({"performer": 1}), json!({"performer": {"shoe": [1, 2]}}), json!({"performer": {"age": [1]}}), json!({"performer": {"age": ["x", null]}}), json!({"performer": {"age": [[], null]}}), json!({"performer": {"in": {"shoe": ["a"]}}}), json!({"performer": {"in": 1}}), json!({"performer": {"in": {"type": "Fake"}}}), json!([1]), json!({"all": 1})] {
            assert!(a.index.query(c, &who, Some(&f), "", "date", false).is_err(), "{f} was accepted");
        }
        assert!(a.index.query(c, &who, None, "", "nope", false).is_err());
        Ok(())
    }).unwrap();
}

// Requests --------------------------------------------------------------------------------------

pub struct Client<'a> { pub app: &'a Arc<App>, pub cookie: Option<String>, pub key: Option<String> }
pub struct Answer { pub status: StatusCode, pub headers: axum::http::HeaderMap, pub cookie: Option<String>, pub body: Vec<u8> }
impl Answer {
    pub fn json(&self) -> Value { serde_json::from_slice(&self.body).unwrap_or(Value::Null) }
    pub fn code(&self) -> String { self.json()["error"]["code"].as_str().unwrap_or("").into() }
}
impl Client<'_> {
    pub fn new(app: &Arc<App>) -> Client<'_> { Client { app, cookie: None, key: None } }
    async fn raw(&self, method: &str, path: &str, body: Option<Value>, headers: &[(&str, &str)]) -> Answer { self.send(method, path, body.map(|b| b.to_string().into_bytes()), headers).await }
    /// Sends text as it is, such as a settings file.
    pub async fn text(&self, method: &str, path: &str, body: &str) -> Answer { self.send(method, &format!("/api/v1{path}"), Some(body.as_bytes().to_vec()), &[]).await }
    pub(crate) async fn send(&self, method: &str, path: &str, body: Option<Vec<u8>>, headers: &[(&str, &str)]) -> Answer {
        let mut r = Request::builder().method(method).uri(path);
        if !headers.iter().any(|h| h.0 == "host") { r = r.header("host", "localhost:8600"); }
        if let Some(c) = &self.cookie { r = r.header("cookie", c); }
        if let Some(k) = &self.key { r = r.header("authorization", format!("Bearer {k}")); } else if !headers.iter().any(|h| h.0 == "origin") { r = r.header("origin", "http://localhost:8600"); }
        for (k, v) in headers.iter().filter(|h| !h.1.is_empty()) { r = r.header(*k, *v); }
        let b = body.map_or(Body::empty(), Body::from);
        let x = serve::router(self.app.clone()).oneshot(r.header("content-type", "application/json").body(b).unwrap()).await.unwrap();
        let cookie = x.headers().get("set-cookie").map(|c| c.to_str().unwrap().split(';').next().unwrap().to_string());
        // This one never ends, so its first event has to do.
        if path.ends_with("/events") && x.status().is_success() { return Answer { status: x.status(), headers: x.headers().clone(), cookie, body: futures_util::StreamExt::next(&mut x.into_body().into_data_stream()).await.unwrap().unwrap().to_vec() }; }
        Answer { status: x.status(), headers: x.headers().clone(), cookie, body: to_bytes(x.into_body(), 1 << 24).await.unwrap_or_default().to_vec() }
    }
    pub async fn ask(&self, method: &str, path: &str, body: Option<Value>) -> Answer { self.raw(method, &format!("/api/v1{path}"), body, &[]).await }
    /// As a worker on another computer, with its key.
    pub async fn as_worker(&self, key: &str, method: &str, path: &str, body: Option<Vec<u8>>) -> Answer { self.send(method, &format!("/api/v1{path}"), body, &[("authorization", &format!("Worker {key}"))]).await }
    pub(crate) async fn signed_in<'a>(app: &'a Arc<App>, name: &str) -> Client<'a> {
        let mut c = Client::new(app);
        let r = c.ask("POST", "/sessions", Some(json!({"name": name, "password": "password 1"}))).await;
        assert_eq!(r.status, 204);
        c.cookie = r.cookie;
        c
    }
}

/// One call for every operation in the description. `S` becomes a scene, `P` a picture, `X` the number of something.
pub(crate) const CALLS: &[(&str, &str, &str, &str)] = &[
    ("post", "/tags/{id}/look-up", "/tags/X/look-up", "{}"),
    ("get", "/status", "", ""), ("post", "/setup", "", r#"{"code":"no","name":"x"}"#), ("post", "/sessions", "", r#"{"name":"x","password":"y"}"#), ("get", "/sessions", "", ""), ("delete", "/sessions/{id}", "/sessions/none", ""),
    ("post", "/sessions/app", "", r#"{"name":"x","password":"y","device":"TV"}"#), ("post", "/pairings", "", r#"{"device":"TV"}"#), ("post", "/pairings/claim", "", r#"{"secret":"none"}"#), ("get", "/pairings/{code}", "/pairings/none", ""), ("post", "/pairings/{code}/confirm", "/pairings/none/confirm", ""),
    ("put", "/me/for-you", "", r#"{"on":false}"#), ("get", "/me/for-you", "", ""), ("get", "/me/pages/{plugin}/{page}", "/me/pages/lister/none", ""), ("post", "/screens/{plugin}/{screen}/query", "/screens/none/none/query", "{}"), ("post", "/screens/{plugin}/{screen}/learn", "/screens/none/none/learn", r#"{"run":1}"#), ("get", "/me", "", ""), ("patch", "/me", "", r#"{"settings":{"a":1}}"#), ("get", "/me/keys", "", ""), ("post", "/me/keys", "", r#"{"name":"k","scope":"read"}"#), ("delete", "/me/keys/{id}", "/me/keys/999", ""),
    ("put", "/me/ratings/{kind}/{id}", "/me/ratings/scene/S", r#"{"rating":50}"#), ("delete", "/me/ratings/{kind}/{id}", "/me/ratings/tag/X", ""), ("put", "/me/favorites/{kind}/{id}", "/me/favorites/performer/X", ""), ("delete", "/me/favorites/{kind}/{id}", "/me/favorites/studio/X", ""),
    ("get", "/me/sparks", "/me/sparks?scene=S", ""), ("post", "/me/sparks", "", r#"{"request":"a","scene":S}"#), ("get", "/me/sparks/places", "/me/sparks/places?scene=S", ""), ("get", "/me/sparks/{id}/picture", "/me/sparks/999/picture", ""), ("get", "/me/sparks/{id}/clip", "/me/sparks/999/clip", ""), ("put", "/me/sparks/whose", "", r#"{"sparks":[999],"performer":null}"#), ("delete", "/me/sparks/{id}", "/me/sparks/999", ""),
    ("get", "/me/picks", "", ""), ("get", "/me/ladder/record", "/me/ladder/record?kind=tag&id=X", ""), ("post", "/me/picks", "", r#"{"request":"a","kind":"tag","left":X,"right":2,"says":"left"}"#), ("delete", "/me/picks", "/me/picks?kind=studio", ""), ("delete", "/me/picks/{id}", "/me/picks/999", ""), ("get", "/me/pairs", "/me/pairs?kind=tag", ""), ("post", "/me/pairs/from", "", r#"{"kind":"tag"}"#), ("post", "/me/pairs/show", "", r#"{"kind":"tag","pairs":[[X,2]]}"#), ("post", "/me/pairs/skip", "", r#"{"kind":"tag","left":X,"right":2}"#), ("get", "/me/ladder", "/me/ladder?kind=tag", ""), ("get", "/me/ladder/ratings", "/me/ladder/ratings?kind=tag", ""), ("post", "/me/ladder/ratings", "", r#"{"kind":"tag","changes":[{"id":X,"now":null,"rating":50}]}"#), ("delete", "/me/ladder/ratings", "/me/ladder/ratings?kind=tag", ""), ("put", "/me/ladder/follow", "", r#"{"kind":"tag","on":true}"#),
    ("post", "/me/plays", "", r#"{"scene":S,"position":30,"watched":5}"#), ("get", "/me/continue", "/me/continue?limit=100", ""), ("get", "/me/history", "/me/history?limit=100", ""),
    ("get", "/me/filters", "", ""), ("post", "/me/filters", "", r#"{"page":"scenes","name":"f","query":{"sort":"date"}}"#), ("delete", "/me/filters/{id}", "/me/filters/999", ""),
    ("get", "/me/moods", "", ""), ("post", "/me/moods", "", r#"{"name":"m","filter":{"field":"organized","op":"eq","value":true}}"#), ("patch", "/me/moods/{id}", "/me/moods/999", "{}"), ("delete", "/me/moods/{id}", "/me/moods/999", ""), ("post", "/me/moods/count", "", r#"{"filter":{"field":"id","op":"any","value":[1]}}"#), ("put", "/me/mood", "", r#"{"id":null}"#),
    ("get", "/me/profiles", "", ""), ("post", "/me/profiles", "", r#"{"name":"p"}"#), ("patch", "/me/profiles/{id}", "/me/profiles/999", "{}"), ("delete", "/me/profiles/{id}", "/me/profiles/999", ""), ("put", "/me/profile", "", r#"{"id":999}"#),
    ("post", "/scenes/query", "", r#"{"limit":500}"#), ("post", "/scenes/facets", "", r#"{"limit":500}"#), ("post", "/scenes/places", "", r#"{"sort":"date"}"#), ("post", "/scenes/folders", "", r#"{"limit":500}"#), ("post", "/scenes/filter-lists", "", r#"{"lists":[{"list":"tags","limit":7}]}"#), ("post", "/moments/filter-lists", "", r#"{"lists":[{"list":"folder","limit":7}]}"#), ("post", "/moments/folders", "", r#"{"limit":500}"#), ("get", "/scenes/{id}", "/scenes/S", ""), ("patch", "/scenes/{id}", "/scenes/S", r#"{"title":"x"}"#), ("post", "/scenes/find-details", "/scenes/find-details", r#"{"scenes":[1]}"#), ("get", "/scenes/find-details", "/scenes/find-details", ""), ("get", "/log", "/log", ""), ("get", "/runs", "/runs", ""), ("get", "/runs/{id}", "/runs/1", ""), ("get", "/performers", "/performers", ""), ("get", "/performers/{id}", "/performers/1", ""), ("patch", "/performers/{id}", "/performers/1", ""), ("put", "/performers/{id}/picture", "/performers/1/picture", ""), ("post", "/performers/{id}/look-up", "/performers/1/look-up", "{}"), ("post", "/performers/query", "/performers/query", "{}"), ("get", "/config", "", ""), ("get", "/tags", "", ""), ("get", "/tags/{id}", "/tags/X", ""), ("get", "/studios", "", ""), ("get", "/studios/{id}", "/studios/X", ""), ("patch", "/tags/{id}", "/tags/X", r#"{"details":"x"}"#), ("delete", "/tags/{id}", "/tags/X", ""), ("post", "/tags/merge", "", r#"{"into":1,"tags":[2]}"#), ("post", "/tags/merge-many", "", r#"{"merges":[{"into":1,"tags":[2]}]}"#), ("post", "/tags/change", "", r#"{"tags":[1],"category":"c"}"#), ("get", "/tags/tidy", "", ""), ("post", "/moments/query", "", "{}"), ("post", "/moments/facets", "", "{}"), ("get", "/moments/{id}/picture", "/moments/M/picture", ""), ("get", "/moments/{id}/clip", "/moments/M/clip", ""), ("post", "/moments", "", "{\"scene\": S, \"seconds\": 1}"), ("get", "/moments/{id}", "/moments/M", ""), ("put", "/moments/{id}", "/moments/M", "{\"seconds\": 1}"), ("delete", "/moments/{id}", "/moments/M", ""), ("post", "/tags/link", "", r#"{"links":[{"tag":1,"endpoint":"x","id":"y"}]}"#), ("put", "/config", "", ""), ("get", "/config/file", "", ""), ("post", "/performers/find-details", "/performers/find-details", "{}"), ("get", "/performers/find-details", "/performers/find-details", ""), ("delete", "/performers/find-details", "/performers/find-details", ""), ("get", "/performers/facets", "/performers/facets", ""), ("delete", "/scenes/find-details", "/scenes/find-details", ""), ("get", "/fields", "", ""),
    ("get", "/collections", "", ""), ("post", "/collections", "", r#"{"name":"kept","scenes":[S]}"#), ("get", "/collections/{id}", "/collections/X", ""), ("get", "/collections/{id}/scenes", "/collections/X/scenes", ""),
    ("patch", "/collections/{id}", "/collections/X", r#"{"details":"b"}"#), ("post", "/collections/{id}/add", "/collections/X/add", r#"{"scenes":[S]}"#), ("post", "/collections/{id}/remove", "/collections/X/remove", r#"{"scenes":[S]}"#), ("post", "/collections/{id}/move", "/collections/X/move", r#"{"scene":S,"to":1}"#), ("delete", "/collections/{id}", "/collections/X", ""),
    ("get", "/custom/{kind}", "/custom/scene", ""), ("patch", "/custom/{kind}", "/custom/scene", r#"{"field":"shelf"}"#), ("get", "/custom/{kind}/removed", "/custom/scene/removed", ""), ("post", "/custom/{kind}/removed", "/custom/scene/removed", r#"{"fields":["shelf"],"do":"remove"}"#), ("get", "/custom/{kind}/{id}", "/custom/scene/S", ""), ("patch", "/custom/{kind}/{id}", "/custom/performer/X", r#"{"fields":{"shelf":1}}"#),
    ("get", "/search", "/search?q=hidden&limit=50", ""), ("post", "/names", "", r#"{"tags":[X],"performers":[X],"studios":[X]}"#), ("post", "/scenes/{id}/playback", "/scenes/S/playback", "{}"),
    ("get", "/scenes/{id}/captions", "/scenes/S/captions", ""), ("get", "/scenes/{id}/captions/{file}", "/scenes/S/captions/none.srt", ""),
    ("get", "/scenes/{id}/frame", "/scenes/S/frame?at=1", ""),
    ("get", "/media/{ticket}", "/media/none", ""), ("get", "/pictures/{hash}", "/pictures/P", ""), ("get", "/scenes/{id}/preview", "/scenes/S/preview", ""), ("get", "/scenes/{id}/sprites", "/scenes/S/sprites", ""),
    ("put", "/server/sign-in", "", r#"{"required":true}"#),
    ("get", "/stash", "", ""), ("put", "/stash", "", r#"{"address":"127.0.0.1:1","key":"hidden"}"#), ("delete", "/stash/key", "", ""), ("post", "/stash/preview", "", "{}"), ("post", "/stash/pictures", "", "{}"), ("delete", "/stash/copy", "", ""),
    ("post", "/stash/find", "", "{}"), ("post", "/stash/files", "", ""), ("get", "/stash/services", "", ""), ("post", "/stash/services", "", r#"{"endpoints":["https://example.com/graphql"]}"#), ("post", "/stash/read", "", r#"{"folders":[{"stash":"/hidden","here":"/hidden"}]}"#), ("put", "/stash/then", "", r#"{"then":"follow"}"#),
    ("post", "/stash/copy", "", r#"{"folders":[{"stash":"/hidden","here":"/hidden"}],"library":"hidden"}"#),
    ("put", "/stash/sync", "", r#"{"on":true,"every_minutes":60}"#), ("post", "/stash/sync", "", ""), ("get", "/stash/choices", "", ""),
    ("post", "/stash/choices", "", r#"{"kind":"scene","item":1,"field":"title","keep":"stash"}"#), ("get", "/stash/gone", "", ""), ("get", "/stash/leave", "", ""), ("post", "/stash/leave", "", r#"{"files":false}"#), ("delete", "/stash/leave", "", ""), ("get", "/stash/send", "", ""), ("put", "/stash/send", "", r#"{"on":false}"#),
    ("get", "/libraries", "", ""), ("post", "/libraries", "", r#"{"name":"hidden"}"#), ("patch", "/libraries/{id}", "/libraries/2", r#"{"name":"b"}"#), ("delete", "/libraries/{id}", "/libraries/2", ""), ("post", "/libraries/{id}/folders", "/libraries/2/folders", r#"{"path":"/"}"#), ("delete", "/folders/{id}", "/folders/2", ""),
    ("get", "/server/folders", "", ""), ("get", "/scans/try", "", ""), ("get", "/scans/tree", "", ""), ("post", "/scans/try", "", r#"{"folders":["/hidden"]}"#), ("put", "/server/setup", "", r#"{"step":null}"#), ("get", "/folders", "", ""), ("put", "/folders", "", r#"{"all":"/hidden"}"#), ("delete", "/folders", "", ""), ("get", "/folders/sizes", "", ""), ("post", "/folders/without", "", ""), ("get", "/scans", "", ""), ("post", "/scans", "", "{}"), ("get", "/jobs", "", ""), ("get", "/jobs/{id}/glimpse", "/jobs/1/glimpse", ""), ("post", "/jobs/retry", "", ""), ("delete", "/jobs/failed", "", ""), ("post", "/scenes/make-pictures", "", ""), ("post", "/scenes/forget-missing", "", ""),
    ("get", "/new-scenes", "", ""), ("get", "/new-scenes/count", "", ""), ("post", "/new-scenes/look-up", "", r#"{"scenes":[S]}"#), ("post", "/new-scenes/{id}/search", "/new-scenes/S/search", r#"{"words":"golden"}"#),
    ("post", "/new-scenes/add", "", r#"{"scenes":[{"scene":S}]}"#), ("post", "/new-scenes/leave", "", r#"{"scenes":[S]}"#), ("post", "/runs/{id}/undo", "/runs/1/undo", r#"{"scenes":[S]}"#), ("get", "/matches/{id}/picture", "/matches/S/picture", ""),
    ("get", "/tags/{id}/examples", "/tags/X/examples", ""), ("post", "/tags/{id}/examples", "/tags/X/examples", r#"{"scene":S,"seconds":1}"#), ("put", "/tags/{id}/examples", "/tags/X/examples", ""), ("patch", "/tag-examples/{id}", "/tag-examples/1", r#"{"shows":true}"#), ("delete", "/tag-examples/{id}", "/tag-examples/1", ""),
    ("post", "/tags", "", r#"{"name":"Made here"}"#), ("get", "/tags/categories", "", ""), ("post", "/tags/categories", "", ""), ("get", "/link-icon", "/link-icon?host=example.com", ""), ("get", "/shared-themes", "", ""), ("post", "/scenes/{id}/look-up", "/scenes/S/look-up", "{}"), ("post", "/scenes/{id}/use", "/scenes/S/use", r#"{"match":S}"#),
    ("get", "/duplicates", "/duplicates?kind=same", ""), ("post", "/duplicates/leave", "", r#"{"files":[1,2],"leave":true}"#),
    ("get", "/duplicates/extra", "", ""), ("get", "/files/unreadable", "", ""), ("post", "/files/unreadable/retry", "", r#"{"files":[S]}"#),
    ("get", "/trash", "", ""), ("post", "/trash", "", r#"{"files":[1]}"#), ("post", "/trash/unreadable", "", r#"{"files":[1]}"#), ("post", "/trash/restore", "", r#"{"files":[1]}"#), ("post", "/trash/empty", "", r#"{"files":[1]}"#),
    ("post", "/scenes/merge", "", r#"{"into":S,"scenes":[2],"play":0}"#),
    ("get", "/performers/doubles", "", ""), ("post", "/performers/doubles/leave", "", r#"{"performers":[X,2],"leave":true}"#), ("post", "/performers/merge", "", r#"{"into":X,"performers":[X,2]}"#),
    ("get", "/services", "", ""), ("put", "/services", "", r#"{"endpoint":"http://127.0.0.1:1/graphql","key":"k"}"#), ("delete", "/services", "/services?endpoint=x", ""), ("put", "/services/order", "", r#"{"endpoints":[]}"#), ("post", "/services/link", "", r#"{"endpoint":"x"}"#),
    ("get", "/moments/clips/remake", "", ""), ("post", "/moments/clips/remake", "", ""), ("get", "/settings", "", ""), ("patch", "/settings", "", r#"{"paused":true}"#), ("get", "/events", "", ""),
    ("get", "/visual/indexing", "", ""), ("post", "/visual/indexing", "", r#"{"plugin":"none","scenes":[1],"count":true}"#), ("delete", "/visual/indexing", "/visual/indexing?plugin=none", ""), ("delete", "/visual/profiles/{id}", "/visual/profiles/99", ""),
    ("get", "/visual/profiles", "", ""), ("get", "/visual/scenes/{id}/frames", "/visual/scenes/S/frames?profile=1", ""), ("get", "/visual/frames/{id}/picture", "/visual/frames/S-0/picture", ""), ("post", "/visual/vectors", "", r#"{"frames":["1-0"]}"#), ("post", "/visual/search", "", r#"{"profile":1,"queries":[{"name":"a","frame":"1-0"}]}"#),
    ("get", "/moments/found", "", ""), ("get", "/moments/words", "", ""), ("get", "/moments/results", "", ""), ("get", "/moments/found/unsure", "", ""), ("delete", "/scenes/{id}/found/look", "/scenes/S/found/look", ""), ("put", "/scenes/{id}/intro", "/scenes/S/intro", r#"{"seconds":null}"#), ("post", "/moments/found/tags", "", r#"{"words":{},"count":true}"#), ("get", "/moments/scan", "", ""), ("post", "/moments/scan", "", r#"{"scenes":[1],"count":true}"#), ("delete", "/moments/scan", "", ""), ("get", "/scenes/{id}/found", "/scenes/S/found", ""), ("post", "/scenes/{id}/found", "/scenes/S/found", r#"{"refuse":[1]}"#), ("post", "/scenes/{id}/found/look", "/scenes/S/found/look", ""), ("get", "/scenes/{id}/tracks", "/scenes/S/tracks", ""), ("get", "/plugins/{id}/labels", "/plugins/none/labels", ""), ("put", "/plugins/{id}/labels", "/plugins/none/labels", r#"{"x":null}"#),
    ("post", "/plugins/{id}/api/{request}", "/plugins/none/api/none", "{}"), ("post", "/plugins/{id}/start", "/plugins/none/start", ""),
    ("get", "/plugins", "", ""), ("get", "/plugins/{id}/trial", "/plugins/none/trial", ""), ("post", "/plugins/{id}/trial", "/plugins/none/trial", ""), ("post", "/plugins/{id}/try", "/plugins/none/try", ""), ("delete", "/plugins/{id}/trial", "/plugins/none/trial", ""), ("get", "/plugin-sources", "", ""), ("post", "/plugin-sources/look", "", ""), ("post", "/plugins/{id}/install", "/plugins/none/install", r#"{"source":"none","version":"1"}"#), ("post", "/plugins/{id}/back", "/plugins/none/back", ""), ("put", "/plugins/{id}", "/plugins/none", r#"{"on":true}"#), ("delete", "/plugins/{id}/media", "/plugins/none/media", ""), ("delete", "/plugins/{id}", "/plugins/none", ""),
    ("get", "/performers/{id}/clip/{hash}", "/performers/X/clip/P", ""),
    ("get", "/better-pictures", "", ""), ("get", "/better-pictures/{of}", "/better-pictures/performer", ""), ("post", "/better-pictures/{of}", "/better-pictures/performer", r#"{"ids":[X]}"#), ("delete", "/better-pictures/{of}", "/better-pictures/scene", ""),
    ("post", "/better-pictures/{of}/answer", "/better-pictures/scene/answer", r#"{"keep":[S]}"#), ("get", "/better-pictures/{of}/{id}", "/better-pictures/performer/X", ""), ("post", "/better-pictures/{of}/{id}/original", "/better-pictures/scene/S/original", ""), ("get", "/better-pictures/{of}/{id}/{hash}", "/better-pictures/scene/S/P", ""),
    ("get", "/speed/suites", "", ""), ("post", "/speed/suites", "", r#"{"name":"Mine","requests":[{"method":"GET","path":"/tags"}]}"#), ("put", "/speed/suites/{id}", "/speed/suites/99", r#"{"name":"Mine","requests":[{"method":"GET","path":"/tags"}]}"#), ("delete", "/speed/suites/{id}", "/speed/suites/99", ""), ("post", "/speed/suites/{id}/run", "/speed/suites/99/run", r#"{"times":10}"#),
    ("get", "/speed/now", "", ""), ("delete", "/speed/now", "", ""), ("get", "/speed/runs", "", ""), ("get", "/speed/history", "/speed/history?suite=0", ""), ("get", "/speed/runs/{id}", "/speed/runs/99", ""), ("delete", "/speed/runs/{id}", "/speed/runs/99", ""),
    ("get", "/server/timings", "", ""), ("delete", "/server/timings", "", ""), ("get", "/server/timings/recordings", "", ""), ("get", "/server/timings/recordings/{n}", "/server/timings/recordings/1", ""), ("post", "/server/timings/pages", "", r#"{"page":"scenes","first_ms":1,"done_ms":2}"#),
    ("get", "/server/load", "", ""), ("post", "/work/load", "", r#"{"cpu":0,"memory_used":0,"memory_total":0}"#), ("get", "/workers", "", ""), ("post", "/workers", "", r#"{"name":"b"}"#), ("delete", "/workers/{id}", "/workers/0", ""), ("post", "/workers/{id}/join", "/workers/0/join", ""),
    ("get", "/work/join/{code}", "/work/join/none", ""), ("get", "/work/program", "", ""), ("post", "/work/join", "", r#"{"code":"none","system":{"os":"linux","arch":"x86_64","cpus":1}}"#),
    ("post", "/work/hello", "", r#"{"system":{"os":"linux","arch":"x86_64","cpus":1},"state":"Ready"}"#), ("get", "/work/plugins/{id}", "/work/plugins/none", ""),
    ("post", "/work/claim", "", ""), ("get", "/work/{lease}/files/{name}", "/work/none/files/photo", ""), ("put", "/work/{lease}/files/{name}", "/work/none/files/a", ""),
    ("post", "/work/{lease}/progress", "/work/none/progress", r#"{"done":0.5}"#), ("post", "/work/{lease}/result", "/work/none/result", "{}"),
    ("post", "/work/{lease}/error", "/work/none/error", r#"{"message":"x"}"#),
];
pub(crate) fn call(c: &(&str, &str, &str, &str), scene: i64) -> (String, Option<Value>) {
    let fill = |s: &str| s.replace('S', &scene.to_string()).replace('P', PIC[(scene % 5 == 0) as usize]).replace('X', if scene % 5 == 0 { "11" } else { "1" }).replace('M', &(scene * 10).to_string());
    (fill(if c.2.is_empty() { c.1 } else { c.2 }), (!c.3.is_empty()).then(|| serde_json::from_str(&fill(c.3)).unwrap()))
}

#[tokio::test]
async fn advertised_filter_operations_match_sql_on_scenes_and_moments() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 5);
    a.db.write(|c| Ok(c.execute_batch("
        UPDATE scenes SET title='Paper kite', details='A paper kite', date='2020', production_date='2019-05', code='pk-1', director='Ada Fern', updated_at=12, organized=1 WHERE id IN (2,5);
        INSERT INTO pictures(hash) VALUES('unknown');
        UPDATE scenes SET cover=CASE id WHEN 2 THEN NULL WHEN 3 THEN 'unknown' ELSE cover END;
        UPDATE pictures SET width=480,height=270 WHERE width=1;
        UPDATE files SET height=720, duration=12, missing_since=1, video_codec='hevc', audio_codec='opus', container='mp4', width=1280, frame_rate=24, bit_rate=5000 WHERE id IN (2,5);
        DELETE FROM scene_performers;
        INSERT INTO scene_performers VALUES(2,1),(5,1);
        INSERT OR IGNORE INTO scene_tags VALUES(2,7),(5,7);
        INSERT OR REPLACE INTO ratings VALUES(12,'scene',2,50),(12,'scene',5,50);
        UPDATE files SET captions=id%2 WHERE id<9;
        INSERT INTO visual_profiles(id,plugin,model,weights,preparation,dims,made_at) VALUES(1,'eyes','a','w','p',16,1),(2,'eyes','b','w','p',16,1);
        INSERT INTO visual_sets(profile_id,file_id,size,mtime_ns,spacing,stream,tb_num,tb_den,start_us,frames,missed,segment,at_byte,bytes,hash,made_at)
            SELECT p.id,f.id,f.size+(f.id%4=0),f.mtime_ns,10,0,1,1000,0,1,'[]',1,0,28,'x',1 FROM files f, visual_profiles p WHERE f.id<11 AND f.id%(p.id+1)=0;
        INSERT INTO favorites VALUES(12,'scene',2),(12,'scene',5);
        INSERT INTO history(profile_id,scene_id,what,at) VALUES(12,2,'o',12),(12,5,'o',12);
        INSERT INTO collections VALUES(1,'kites',NULL,NULL,0,0); INSERT INTO collection_scenes VALUES(1,2,0),(1,5,1);
        INSERT INTO external_ids(kind,item,service,id) VALUES('scene',2,'https://one.example','x'),('scene',5,'https://one.example','y');
        INSERT INTO links(kind,item,position,url) VALUES('scene',2,0,'https://one.example/2'),('scene',5,0,'https://two.example/5');
        INSERT OR IGNORE INTO performer_tags SELECT performer_id,7 FROM scene_performers WHERE scene_id=2; INSERT INTO favorites SELECT 12,'performer',performer_id FROM scene_performers WHERE scene_id=5;
        INSERT INTO markers(id,scene_id,seconds,end_seconds,title,tag_id,created_at)
        VALUES(900,2,12,24,'Kite flies',7,12),(901,5,12,24,'Kite flies',7,12),(902,2,5,NULL,NULL,NULL,8);
    ")?)).unwrap();
    a.names_changed().unwrap();
    let two = Client::signed_in(&a, "Two").await;
    let catalog = two.ask("GET", "/fields", None).await;
    assert_eq!(catalog.status, StatusCode::OK);
    let catalog = catalog.json();
    let mut fields = catalog.as_array().unwrap().clone();
    for (field, ops) in [("details", json!(["contains", "is_null"])), ("path", json!(["contains", "eq"]))] {
        assert_eq!(fields.iter().find(|f| f["field"] == field).unwrap()["ops"], ops);
    }
    for field in ["moment.seconds", "moment.length", "moment.created_at"] {
        fields.push(json!({"field": field, "ops": ["eq", "gt", "gte", "lt", "lte", "between", "is_null"]}));
    }
    fields.push(json!({"field": "moment.title", "ops": ["contains", "is_null"]}));
    fields.push(json!({"field": "scene.tags", "ops": ["any", "is_null"]}));

    let prints = ["duplicate", "fingerprint", "looks"].map(|f| (f, print(f, 2)));
    for spec in fields {
        let field = spec["field"].as_str().unwrap();
        for moments in [false, true] {
            if (field.starts_with("moment.") || field == "scene.tags") && !moments { continue; }
            let path = if moments { "/moments/query" } else { "/scenes/query" };
            let (expr, value) = match field {
                "title" => ("s.title", json!("PAPER KITE")),
                "code" => ("nullif(trim(s.code),'')", json!("PK-1")),
                "director" => ("nullif(trim(s.director),'')", json!("ADA FERN")),
                "production_date" => ("CAST(substr(replace(s.production_date,'-','')||'0000',1,8) AS INT)", json!("2019-05")),
                "tag_count" => ("(SELECT count(*) FROM scene_tags WHERE scene_id=s.id)", json!(1)),
                "performer_count" => ("(SELECT count(*) FROM scene_performers WHERE scene_id=s.id)", json!(1)),
                "details" => ("s.details", json!("PAPER")),
                "path" => ("iif(d.path='', '', d.path||'/')||f.name", json!("2X.MP4")),
                "folder" => ("(d.root_id||iif(d.path='','','/'||d.path))", json!(["1"])),
                "collections" => ("(SELECT collection_id FROM collection_scenes WHERE scene_id=s.id)", json!([1])),
                "cover" => ("s.cover", Value::Null),
                "cover_size" => ("(SELECT CASE WHEN min(width,height)>0 THEN max(height,width) END FROM pictures WHERE hash=s.cover)", json!(480)),
                "file" => ("CASE WHEN f.missing_since IS NULL THEN f.id END", Value::Null),
                "captions" => ("coalesce(f.captions,0)", json!(true)),
                "indexed" => ("(f.missing_since IS NULL AND (SELECT count(*) FROM visual_sets v WHERE v.file_id=f.id AND v.size=f.size AND v.mtime_ns=f.mtime_ns)>0)", json!(true)),
                "date" => ("CAST(substr(replace(s.date,'-','')||'0000',1,8) AS INT)", json!("2020")),
                "organized" => ("s.organized", json!(true)),
                "created_at" => ("s.created_at", json!(12)),
                "updated_at" => ("s.updated_at", json!(12)),
                "duration" => ("f.duration", json!(12)),
                "height" => ("f.height", json!(720)),
                "size" => ("f.size", json!(2)),
                "video_codec" => ("f.video_codec", json!(["hevc"])),
                "audio_codec" => ("f.audio_codec", json!(["opus"])),
                "container" => ("f.container", json!(["mp4"])),
                "width" => ("f.width", json!(1280)),
                "frame_rate" => ("f.frame_rate", json!(24)),
                "bit_rate" => ("f.bit_rate", json!(5000)),
                "moments" => ("(SELECT count(*) FROM markers WHERE scene_id=s.id)", json!(2)),
                "id" => ("s.id", json!([2,5])),
                "tags" if moments => ("m.tag_id", json!([7])),
                "tags" | "scene.tags" => ("(SELECT tag_id FROM scene_tags WHERE scene_id=s.id ORDER BY tag_id=7 DESC LIMIT 1)", json!([7])),
                "performers" => ("(SELECT performer_id FROM scene_performers WHERE scene_id=s.id)", json!([1])),
                "studio" => ("s.studio_id", json!([1,11])),
                "services" => ("(SELECT service FROM external_ids WHERE kind='scene' AND item=s.id)", json!(["https://one.example"])),
                "service_count" => ("(SELECT count(*) FROM external_ids WHERE kind='scene' AND item=s.id)", json!(1)),
                "links" => ("(SELECT url FROM links WHERE kind='scene' AND item=s.id)", json!("ONE.example")),
                "performers.tags" => ("(SELECT t.tag_id FROM performer_tags t JOIN scene_performers x USING(performer_id) WHERE x.scene_id=s.id ORDER BY t.tag_id=7 DESC LIMIT 1)", json!([7])),
                "orientation" => ("CASE WHEN f.width>f.height THEN 'landscape' WHEN f.width<f.height THEN 'portrait' WHEN f.width=f.height THEN 'square' END", json!(["landscape"])),
                "file_count" => ("(SELECT count(*) FROM scene_files WHERE scene_id=s.id)", json!(1)),
                "my.favorite_performer" => ("EXISTS(SELECT 1 FROM scene_performers x JOIN favorites v ON v.kind='performer' AND v.item=x.performer_id WHERE v.profile_id=12 AND x.scene_id=s.id)", json!(true)),
                "age_at_scene" => ("(SELECT CAST(substr(s.date,1,4) AS INT)-1981-1 FROM scene_performers WHERE scene_id=s.id)", json!(38)),
                "my.rating" => ("(SELECT rating FROM ratings WHERE profile_id=12 AND kind='scene' AND item=s.id)", json!(50)),
                "my.favorite" => ("EXISTS(SELECT 1 FROM favorites WHERE profile_id=12 AND kind='scene' AND item=s.id)", json!(true)),
                "my.plays" => ("(SELECT count(*) FROM history WHERE profile_id=12 AND scene_id=s.id AND what='play')", json!(1)),
                "my.last_played" => ("(SELECT max(at) FROM history WHERE profile_id=12 AND scene_id=s.id AND what='play')", json!(12)),
                "my.sparks" => ("((SELECT count(*) FROM history WHERE profile_id=12 AND scene_id=s.id AND what='o')+(SELECT count(*) FROM sparks WHERE profile_id=12 AND scene_id=s.id))", json!(1)),
                "my.unfinished" => ("coalesce((SELECT resume_at>0 FROM progress WHERE profile_id=12 AND scene_id=s.id),0)", json!(true)),
                "my.watched" => ("(SELECT watched FROM progress WHERE profile_id=12 AND scene_id=s.id)", json!(30)),
                "my.watched_part" => ("(SELECT watched*100.0/nullif(f.duration,0) FROM progress WHERE profile_id=12 AND scene_id=s.id)", json!(250)),
                "my.resume" => ("(SELECT resume_at FROM progress WHERE profile_id=12 AND scene_id=s.id)", json!(20)),
                "duplicate" | "fingerprint" | "looks" => (prints.iter().find(|p| p.0 == field).unwrap().1.as_str(), json!(true)),
                "moment.seconds" => ("m.seconds", json!(12)),
                "moment.length" => ("m.end_seconds-m.seconds", json!(12)),
                "moment.created_at" => ("m.created_at", json!(12)),
                "moment.title" => ("nullif(m.title,'')", json!("KITE")),
                _ => panic!("missing SQL case for {field}"),
            };
            for op in spec["ops"].as_array().unwrap().iter().map(|op| op.as_str().unwrap()) {
                let v = if op == "between" { json!([value, value]) } else { value.clone() };
                let filter = json!({"field": field, "op": op, "value": v});
                let text = spec["kind"] == "text" || field == "moment.title";
                let scalar = match field {
                    "date" => json!(20200000),
                    "production_date" => json!(20190500),
                    "organized" | "my.favorite" | "my.favorite_performer" | "my.unfinished" | "captions" | "indexed" => json!(1),
                    _ => value.clone(),
                };
                let cmp = match op {
                    "any" => "v IN (SELECT value FROM json_each(?1))",
                    "contains" => "instr(lower(v),lower(json_extract(?1,'$')))>0",
                    "eq" if text => "lower(v)=lower(json_extract(?1,'$'))",
                    "eq" => "v=json_extract(?1,'$')",
                    "gt" => "v>json_extract(?1,'$')",
                    "gte" => "v>=json_extract(?1,'$')",
                    "lt" => "v<json_extract(?1,'$')",
                    "lte" => "v<=json_extract(?1,'$')",
                    "between" => "v BETWEEN json_extract(?1,'$') AND json_extract(?1,'$')",
                    "is_null" => "v IS NULL AND ?1 IS NOT NULL",
                    "is_unknown" => "cover IS NOT NULL AND v IS NULL AND ?1 IS NOT NULL",
                    "is_missing" => "cover IS NULL AND ?1 IS NOT NULL",
                    _ => panic!("missing SQL operation for {filter}"),
                };
                let (join, id) = if moments { ("JOIN markers m ON m.scene_id=s.id", "m.id") } else { ("", "s.id") };
                let want = a.db.read(|c| {
                    let mut q = c.prepare(&format!("SELECT id FROM (
                        SELECT {id} AS id,{expr} AS v,s.cover FROM scenes s {join} JOIN files f ON f.id=s.file_id
                        JOIN folders d ON d.id=f.folder_id WHERE d.root_id=1
                    ) WHERE {cmp} ORDER BY id"))?;
                    Ok(q.query_map([scalar.to_string()], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?)
                }).unwrap();
                let answer = two.ask("POST", path, Some(json!({"filter": filter}))).await;
                let page = answer.json();
                assert_eq!(answer.status, StatusCode::OK, "{path} {filter}: {page}");
                let mut got: Vec<_> = page["items"].as_array().unwrap().iter().map(|i| i["id"].as_i64().unwrap()).collect();
                got.sort();
                assert_eq!(got, want, "{path} {filter}");
                assert_eq!(page["total"], json!(want.len()), "{path} {filter}");
                if !op.starts_with("is_") {
                    let bad = json!({"field": field, "op": op, "value": {}});
                    assert_eq!(two.ask("POST", path, Some(json!({"filter": bad}))).await.status, StatusCode::BAD_REQUEST, "{path} {bad}");
                }
            }
            for op in [json!("unknown"), json!(42)] {
                let bad = json!({"field": field, "op": op, "value": value});
                assert_eq!(two.ask("POST", path, Some(json!({"filter": {"not": bad}}))).await.status, StatusCode::BAD_REQUEST, "{path} {bad}");
            }
        }
    }
    for bad in [
        json!({"field": "details", "op": "eq", "value": "A paper kite"}),
        json!({"field": "path", "op": "is_null"}),
        json!({"field": "services", "op": "any", "value": ["https://one.example", 1]}),
        json!({"field": "date", "op": "eq", "value": "unknown"}),
    ] {
        for path in ["/scenes/query", "/moments/query"] {
            assert_eq!(two.ask("POST", path, Some(json!({"filter": bad}))).await.status, StatusCode::BAD_REQUEST, "{path} {bad}");
        }
    }
    for bad in [
        json!({"field": "tags", "op": "any", "value": [7], "child": true}),
        json!({"field": "moment.title", "op": "contains", "value": "kite", "unknown": true}),
    ] {
        assert_eq!(two.ask("POST", "/moments/query", Some(json!({"filter": bad}))).await.status, StatusCode::BAD_REQUEST, "{bad}");
    }
}
/// What search says of how many scenes something has is what the list of scenes finds, for someone who sees all and someone who doesn't.
#[tokio::test]
async fn search_counts_what_the_list_finds() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 300);
    for who in ["One", "Two"] {
        let c = Client::signed_in(&a, who).await;
        for (q, kind, field) in [("person", "performers", "performers"), ("tag", "tags", "tags"), ("studio", "studios", "studio")] {
            let hits = c.ask("GET", &format!("/search?q={q}&limit=50"), None).await.json();
            let hits = hits[kind].as_array().unwrap().clone();
            assert!(hits.len() >= 10, "{who} {kind}: {hits:?}");
            for h in hits {
                let mut f = json!({"field": field, "op": "any", "value": [h["id"]]});
                if kind != "performers" { f["children"] = json!(true); }
                let list = c.ask("POST", "/scenes/query", Some(json!({"filter": f, "limit": 1}))).await.json();
                assert_eq!(h["scenes"], list["total"], "{who} {kind} {h}");
            }
        }
    }
}

#[tokio::test]
async fn every_endpoint_is_in_this_list() {
    let d: Value = serde_json::from_str(&serve::description()).unwrap();
    let mut have: Vec<String> = d["paths"].as_object().unwrap().iter().flat_map(|(p, o)| o.as_object().unwrap().keys().map(move |m| format!("{m} {}", p.strip_prefix("/api/v1").unwrap()))).collect();
    let mut want: Vec<String> = CALLS.iter().map(|c| format!("{} {}", c.0, c.1)).collect();
    (have.sort(), want.sort());
    assert_eq!(have, want, "add new endpoints to CALLS, so the tests below cover them");
    assert_eq!(d["info"]["title"], "Alcova");
    // Every type that is mentioned has to be there, or the explorer and the tools that make clients fail.
    fn refs<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
        match v { Value::Object(o) => { if let Some(r) = o.get("$ref").and_then(Value::as_str) { out.push(r); } o.values().for_each(|v| refs(v, out)); } Value::Array(a) => a.iter().for_each(|v| refs(v, out)), _ => {} }
    }
    let mut all = vec![];
    refs(&d, &mut all);
    for r in all { assert!(d.pointer(r.trim_start_matches('#')).is_some(), "{r} is mentioned but not described"); }
    // What clients rely on. After a change on purpose: cargo run -- openapi > docs/v1/openapi.json
    let kept = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/v1/openapi.json")).unwrap_or_default();
    assert!(kept.trim() == serve::description().trim(), "docs/v1/openapi.json is out of date: alcova openapi > docs/v1/openapi.json");
    // release-please writes the file again with the new version, and turns 80.0 into 80. The two then differ, but only in a release.
    let whole = kept.lines().find(|l| l.trim_end_matches(',').ends_with(".0"));
    assert_eq!(whole, None, "give this example a number with decimals, such as 80.5, or a whole one");
}

#[tokio::test]
async fn work_snapshot_hides_jobs_in_other_libraries() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 5);
    a.db.write(|c| Ok(c.execute_batch("
        INSERT INTO jobs(id,kind,item,state,created_at,error) VALUES
        (9101,'pictures',1,'running',0,NULL),(9105,'pictures',5,'running',0,NULL),
        (9201,'pictures',1,'waiting',0,NULL),(9205,'pictures',5,'waiting',0,NULL),
        (9301,'pictures',1,'failed',0,'visible reason'),(9305,'pictures',5,'failed',0,'hidden reason');
    ")?)).unwrap();
    for (id, item, library) in [(9101, 1, 1), (9105, 5, 2)] {
        a.work.now.lock().unwrap().insert(id, work::Now {
            pictures: Some(work::PictureProgress { moments_made: 1, moments_total: 3 }), ..work::Now::new("pictures", None, item) });
        crate::log::done(crate::log::Done { id: id + 300, library: Some(library), kind: "pictures".into(),
            item, seconds: 1.0, ok: library == 1, ..Default::default() });
    }
    let member = Client::signed_in(&a, "Two").await;
    assert_eq!(member.ask("GET", "/jobs", None).await.status, StatusCode::FORBIDDEN);
    let admin = Client::signed_in(&a, "One").await;
    let all = admin.ask("GET", "/jobs", None).await.json();
    assert_eq!(all["running"].as_array().unwrap().len(), 2);
    assert_eq!(all["waiting"], json!([{"kind": "pictures", "only": null, "count": 2, "done": 0}]));
    assert_eq!(all["failed_total"], 2);
    a.db.write(|c| Ok(c.execute("DELETE FROM library_people WHERE library_id=2 AND person_id=1", [])?)).unwrap();
    let visible = admin.ask("GET", "/jobs", None).await.json();
    assert_eq!(visible["running"].as_array().unwrap().len(), 1);
    assert_eq!(visible["running"][0]["id"], 9101);
    assert_eq!(visible["running"][0]["done"], Value::Null);
    assert_eq!(visible["running"][0]["pictures"], json!({"moments_made": 1, "moments_total": 3}));
    let (title, cover) = a.db.read(|c| Ok(c.query_row("SELECT nullif(trim(title),''),cover FROM scenes WHERE id=1", [], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?)))?)).unwrap();
    assert_eq!((&visible["running"][0]["title"], &visible["running"][0]["cover"]), (&json!(title), &json!(cover)), "its scene's own title and cover");
    assert_eq!(visible["waiting"], json!([{"kind": "pictures", "only": null, "count": 1, "done": 0}]));
    // What has ended counts towards its batch; a batch with only running ones left still shows.
    a.work.batches.lock().unwrap().extend([(("pictures".to_string(), None), 7), (("pictures".to_string(), Some("cards".to_string())), 3)]);
    let more = admin.ask("GET", "/jobs", None).await.json();
    assert_eq!(more["waiting"], json!([{"kind": "pictures", "only": null, "count": 1, "done": 7}, {"kind": "pictures", "only": "cards", "count": 0, "done": 3}]));
    a.work.batches.lock().unwrap().clear();
    assert_eq!(visible["failed_total"], 1);
    assert_eq!(visible["failed"][0]["id"], 9301);
    let recent = visible["recent"].as_array().unwrap();
    assert!(recent.iter().any(|d| d["id"] == 9401 && d["ok"] == true));
    assert!(!recent.iter().any(|d| d["id"] == 9405));
}

#[tokio::test]
async fn strangers_get_nothing() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    // A worker machine joins with the one-time code of its setup line, before it has a key.
    let open = ["get /status", "post /setup", "post /sessions", "post /sessions/app", "post /pairings", "post /pairings/claim", "get /media/{ticket}", "get /work/join/{code}", "post /work/join"];
    for c in CALLS {
        let (path, body) = call(c, 1);
        let m = c.0.to_uppercase();
        let r = Client::new(&a).ask(&m, &path, body.clone()).await;
        if !open.contains(&format!("{} {}", c.0, c.1).as_str()) { assert_eq!((r.status, r.code().as_str()), (StatusCode::UNAUTHORIZED, "sign_in"), "{m} {path}"); }
        let wrong = Client { key: Some("alc_wrong".into()), ..Client::new(&a) }.ask(&m, &path, body).await;
        assert!(!wrong.status.is_success() || ["/status", "/pairings"].contains(&c.1), "{m} {path} with a wrong key");
        assert!(!String::from_utf8_lossy(&r.body).contains("hidden"));
    }
}

#[tokio::test]
async fn nobody_sees_anything_from_a_library_that_is_not_theirs() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 60);
    // Also someone who may change things.
    a.db.write(|c| Ok(c.execute_batch("UPDATE people SET can_edit=1 WHERE id=2;
        INSERT INTO collections VALUES(1,'kites',NULL,NULL,0,0),(11,'hidden collection','hidden',NULL,0,0); INSERT INTO collection_scenes VALUES(1,1,0),(1,5,1),(11,5,0)")?)).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "two").await);
    for c in CALLS.iter().filter(|c| c.1 != "/setup" && c.1 != "/sessions") {
        let m = c.0.to_uppercase();
        // Asking for what is hidden: the answer is as if it didn't exist.
        let (path, body) = call(c, 5);
        let r = two.ask(&m, &path, body).await;
        let mut text = String::from_utf8_lossy(&r.body).to_string();
        assert!(!text.contains("hidden") && !text.contains(PIC[1]), "{m} {path} tells: {text}");
        if c.2.contains(['S', 'P', 'X', 'M']) || c.3.contains('S') { assert_eq!((r.status, r.code().as_str()), (StatusCode::NOT_FOUND, "not_found"), "{m} {path}"); }
        // Asking for what isn't: nothing hidden may be in it either.
        let (path, body) = call(c, 1);
        text = String::from_utf8_lossy(&two.ask(&m, &path, body).await.body).to_string();
        assert!(!text.contains("hidden") && !text.contains(PIC[1]), "{m} {path} tells: {text}");
    }
    let total = |r: Answer| r.json()["total"].as_i64().unwrap();
    assert_eq!((total(one.ask("POST", "/scenes/query", Some(json!({}))).await), total(two.ask("POST", "/scenes/query", Some(json!({}))).await)), (60, 48));
    assert!(one.ask("GET", "/search?q=hidden", None).await.json()["tags"][0]["name"] == "hidden tag", "person one does see it");
    let merge = two.ask("PATCH", "/tags/1", Some(json!({"name": "hidden tag", "merge_into": 11}))).await;
    assert_eq!((merge.status, merge.code().as_str()), (StatusCode::NOT_FOUND, "not_found"));
    assert_eq!(one.ask("GET", "/scenes/5", None).await.status, 200);
    assert_eq!(one.ask("GET", &format!("/pictures/{}", PIC[1]), None).await.status, 200);
    assert_eq!(two.ask("GET", &format!("/pictures/{}", PIC[0]), None).await.status, 200);
    assert_eq!(two.ask("PUT", "/server/sign-in", Some(json!({"required": false}))).await.code(), "forbidden");
}

#[tokio::test]
async fn reversed_performer_age_survives_saving_and_pagination() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    a.db.write(|c| Ok(c.execute_batch("UPDATE performers SET birthdate = '1980-01-01' WHERE id IN (1,2);
        UPDATE performers SET birthdate = '1990-01-01' WHERE id = 3;")?)).unwrap();
    let one = Client::signed_in(&a, "One").await;
    let query = json!({"q": "person", "sort": "age", "desc": true});
    assert_eq!(one.ask("POST", "/me/filters", Some(json!({"page": "performers", "name": "Older first", "query": query}))).await.status, 201);
    let mut saved = one.ask("GET", "/me/filters", None).await.json()[0]["query"].clone();
    assert_eq!(saved, query);
    let full = one.ask("POST", "/performers/query", Some(saved.clone())).await.json();
    let ids = |r: Value| r["items"].as_array().unwrap().iter().map(|p| p["id"].as_i64().unwrap()).collect::<Vec<_>>();
    saved["limit"] = json!(1);
    saved["offset"] = json!(0);
    let first = one.ask("POST", "/performers/query", Some(saved.clone())).await.json();
    saved["offset"] = json!(1);
    let second = one.ask("POST", "/performers/query", Some(saved.clone())).await.json();
    assert_eq!([ids(first), ids(second)].concat(), ids(full.clone())[..2]);
    assert_eq!(ids(full.clone())[..2], [1, 2]);
    assert!(full["items"].as_array().unwrap().last().unwrap()["age"].is_null());
    saved["desc"] = json!("true");
    assert_eq!(one.ask("POST", "/performers/query", Some(saved.clone())).await.status, 422);
    assert_eq!(one.ask("POST", "/me/filters", Some(json!({"page": "performers", "name": "Invalid", "query": saved}))).await.status, 400);
}

#[tokio::test]
async fn places_in_a_long_list() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    a.db.write(|c| Ok(c.execute_batch("UPDATE scenes SET date='2020-03-05'; UPDATE scenes SET date='2021' WHERE id<4; UPDATE scenes SET date='2021-07-01' WHERE id=4; UPDATE scenes SET date=NULL WHERE id IN (5,6);
        UPDATE scenes SET title='beta'; UPDATE scenes SET title='Alpha' WHERE id<3; UPDATE scenes SET title='7 kites' WHERE id=9; UPDATE scenes SET title='émile' WHERE id=10;
        UPDATE scenes SET created_at=1614556799; UPDATE scenes SET created_at=1614556800 WHERE id=1; UPDATE scenes SET created_at=951782400 WHERE id=2;")?)).unwrap();
    a.index.load(&a.db).unwrap(); a.revision.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let ask = async |who: &Client, q: Value| { let r = who.ask("POST", "/scenes/places", Some(q)).await; assert_eq!(r.status, 200); let j = r.json(); (j["total"].as_u64().unwrap(), j["places"].as_array().unwrap().iter().map(|p| (p["name"].as_str().unwrap().to_owned(), p["first"].as_u64().unwrap())).collect::<Vec<_>>()) };
    let l = |x: &[(&str, u64)]| x.iter().map(|(n, i)| (n.to_string(), *i)).collect::<Vec<_>>();
    // Those without a date come last either way, and a year alone comes before its months.
    assert_eq!(ask(&one, json!({"sort": "date", "desc": true})).await, (20, l(&[("2021-07", 0), ("2021", 1), ("2020-03", 4), ("", 18)])));
    assert_eq!(ask(&one, json!({"sort": "date"})).await.1, l(&[("2020-03", 0), ("2021", 14), ("2021-07", 17), ("", 18)]));
    assert_eq!(ask(&one, json!({"sort": "title"})).await.1, l(&[("#", 0), ("A", 1), ("B", 3), ("É", 19)]));
    // Months are those of UTC, also around the end of a February.
    assert_eq!(ask(&one, json!({"sort": "created_at", "desc": true})).await.1, l(&[("2021-03", 0), ("2021-02", 1), ("2000-02", 19)]));
    assert!(ask(&one, json!({"sort": "random", "seed": 4})).await.1.is_empty()); assert!(ask(&one, json!({"sort": "size"})).await.1.is_empty());
    // A filter counts, and so does what someone may see.
    assert_eq!(ask(&one, json!({"sort": "date", "filter": {"field": "date", "op": "is_null"}})).await, (2, l(&[("", 0)])));
    let (n, places) = ask(&two, json!({"sort": "title"})).await; assert!(n < 20 && places.iter().all(|p| p.1 < n));
    // Each place is where the list says it is.
    let list = one.ask("POST", "/scenes/query", Some(json!({"sort": "date", "desc": true, "offset": 4, "limit": 1}))).await.json(); assert_eq!(list["items"][0]["date"], "2020-03-05");
}

#[tokio::test]
async fn what_is_mine_stays_mine() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let rating = |r: Answer| r.json()["my"]["rating"].as_i64();
    let before = rating(two.ask("GET", "/scenes/1", None).await);
    assert_eq!(one.ask("PUT", "/me/ratings/scene/1", Some(json!({"rating": 100}))).await.status, 204);
    assert_eq!((rating(one.ask("GET", "/scenes/1", None).await), rating(two.ask("GET", "/scenes/1", None).await)), (Some(100), before));
    let top = one.ask("POST", "/scenes/query", Some(json!({"filter": {"field": "my.rating", "op": "eq", "value": 100}}))).await.json();
    assert!(top["items"].as_array().unwrap().iter().any(|s| s["id"] == 1), "the index knows at once");
    assert_eq!(one.ask("PUT", "/me/ratings/scene/1", Some(json!({"rating": 0}))).await.json()["error"]["field"], "rating");
    // A play counts once, after a tenth of a short video.
    let plays = |r: Answer| r.json()["my"]["plays"].as_i64().unwrap();
    a.db.write(|c| Ok(c.execute("UPDATE files SET duration=100 WHERE id=1", [])?)).unwrap();
    let n = plays(one.ask("GET", "/scenes/1", None).await);
    for (started, want) in [(true, false), (false, true), (false, true)] {
        let r = one.ask("POST", "/me/plays", Some(json!({"scene": 1, "position": 40, "watched": 6, "started": started}))).await;
        assert_eq!(r.json()["counted"], want);
    }
    let s = one.ask("GET", "/scenes/1", None).await.json();
    assert_eq!((s["my"]["plays"].as_i64().unwrap(), s["my"]["resume_at"].as_f64().unwrap()), (n + 1, 40.0));
    one.ask("POST", "/me/plays", Some(json!({"scene": 1, "position": 98}))).await;
    assert_eq!(one.ask("GET", "/scenes/1", None).await.json()["my"]["resume_at"], 0.0, "the end means start over");
    let stash = Some(json!({"address":"https://user:secret@example.invalid"}));
    assert_eq!(two.ask("PUT", "/stash", stash.clone()).await.status, 403);
    let refused = one.ask("PUT", "/stash", stash).await;
    assert_eq!(refused.status, 400);
    assert!(!String::from_utf8_lossy(&refused.body).contains("secret"));
    for address in ["http://[::1]:9999", "http://localhost:9999"] {
        let r = one.ask("PUT", "/stash", Some(json!({"address":address,"key":"bad key"}))).await;
        assert_eq!(r.json()["error"]["field"], "key");
    }
    assert_eq!(one.ask("POST", "/me/filters", Some(json!({"page":"scenes","name":"Missing query"}))).await.json()["error"]["field"], "query");
    // Filters of one person can't be removed by another.
    let id = one.ask("POST", "/me/filters", Some(json!({"page": "scenes", "name": "a", "query": {}}))).await.json()["id"].as_i64().unwrap();
    let rename = json!({"page":"scenes","id":id,"name":"Weekend","query":{},"editor":{"sets":[]}});
    assert_eq!(two.ask("POST", "/me/filters", Some(rename.clone())).await.status, 404);
    assert_eq!(one.ask("POST", "/me/filters", Some(rename)).await.json()["id"], id);
    assert_eq!(one.ask("POST", "/me/filters", Some(json!({"page":"scenes","name":"weekend","create_only":true,"query":{}}))).await.status, 400);
    let renamed = one.ask("POST", "/me/filters", Some(json!({"page":"scenes","id":id,"name":"Later"}))).await.json();
    assert_eq!(renamed["editor"], json!({"sets":[]}));
    assert_eq!(one.ask("GET", "/me/filters", None).await.json()[0], renamed);
    for (page, query) in [("markers", json!({"filter":{"field":"moment.bad"}})), ("performers", json!({"age":"bad"}))] {
        assert_eq!(one.ask("POST", "/me/filters", Some(json!({"page":page,"name":"Test","query":query}))).await.status, 400);
    }
    assert_eq!(two.ask("DELETE", &format!("/me/filters/{id}"), None).await.status, 404);
    assert_eq!(one.ask("POST", "/me/filters", Some(json!({"page": "scenes", "name": "a", "query": {"filter": {"field": "nonsense"}}}))).await.status, 400);
}

#[tokio::test]
async fn keys_sessions_and_other_websites() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    let one = Client::signed_in(&a, "One").await;
    let made = one.ask("POST", "/me/keys", Some(json!({"name": "s", "scope": "read"}))).await.json();
    let key = Client { key: Some(made["key"].as_str().unwrap().into()), ..Client::new(&a) };
    // Counting folders only reads, but adding one to a library doesn't.
    for path in ["/scenes/folders", "/moments/folders"] { assert_eq!(key.ask("POST", path, Some(json!({}))).await.status, StatusCode::OK, "{path}"); }
    for path in ["/scenes/filter-lists", "/moments/filter-lists"] { assert_eq!(key.ask("POST", path, Some(json!({"lists": [{"list": "tags", "limit": 7}]}))).await.status, StatusCode::OK, "{path}"); }
    assert_eq!(key.ask("POST", "/libraries/1/folders", Some(json!({"path": t.path().join("a")}))).await.code(), "forbidden");
    assert_eq!(key.ask("POST", "/scenes/query", Some(json!({}))).await.status, 200);
    for (m, p, b) in [("PUT", "/me/ratings/scene/1", json!({"rating": 5})), ("POST", "/me/keys", json!({"name": "x", "scope": "admin"})), ("PATCH", "/me", json!({"name": "x"}))] { assert_eq!(key.ask(m, p, Some(b)).await.code(), "forbidden", "{m} {p}"); }
    let edit = one.ask("POST", "/me/keys", Some(json!({"name": "e", "scope": "edit"}))).await.json()["key"].as_str().unwrap().to_string();
    let edit = Client { key: Some(edit), ..Client::new(&a) };
    assert_eq!(edit.ask("POST", "/me/keys", Some(json!({"name": "x", "scope": "admin"}))).await.code(), "forbidden", "no better key than itself");
    assert_eq!(edit.ask("PATCH", "/me", Some(json!({"password": "new password"}))).await.code(), "forbidden");
    let stored: i64 = a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM api_keys WHERE instr(hash,?1)>0 OR name LIKE '%alc_%'", [made["key"].as_str().unwrap()], |r| r.get(0))?)).unwrap();
    assert_eq!(stored, 0, "only a hash is kept");
    assert_eq!(one.ask("DELETE", &format!("/me/keys/{}", made["id"]), None).await.status, 204);
    assert_eq!(key.ask("GET", "/me", None).await.status, 401);
    // Another website can send the cookie along, but not our origin; and a made-up name gets nothing at all.
    let rate = Some(json!({"rating": 5}));
    for origin in ["http://evil.example", "null", ""] { assert_eq!(one.raw("PUT", "/api/v1/me/ratings/scene/1", rate.clone(), &[("origin", origin)]).await.code(), "forbidden", "origin {origin:?}"); }
    assert_eq!(one.raw("GET", "/api/v1/me", None, &[("host", "evil.example")]).await.code(), "unknown_host");
    for host in ["192.168.1.5:8600", "[::1]:8600", "localhost"] { assert_eq!(one.raw("GET", "/api/v1/me", None, &[("host", host)]).await.status, 200, "{host}"); }
    // A ticket works without signing in, and ends with the session it came from.
    let url = one.ask("POST", "/scenes/1/playback", Some(json!({}))).await.json()["url"].as_str().unwrap().to_string();
    let r = Client::new(&a).raw("GET", &url, None, &[("range", "bytes=1-2")]).await;
    assert_eq!((r.status, r.body.as_slice()), (StatusCode::PARTIAL_CONTENT, b"id".as_slice()));
    // A new password ends the other sessions.
    let other = Client::signed_in(&a, "One").await;
    assert_eq!(one.ask("PATCH", "/me", Some(json!({"password": "password 2", "old_password": "wrong"}))).await.json()["error"]["field"], "old_password");
    assert_eq!(one.ask("PATCH", "/me", Some(json!({"password": "password 2", "old_password": "password 1"}))).await.status, 204);
    assert_eq!((one.ask("GET", "/me", None).await.status.as_u16(), other.ask("GET", "/me", None).await.status.as_u16()), (200, 401));
    assert_eq!(one.ask("DELETE", "/sessions/current", None).await.status, 204);
    assert_eq!(one.ask("GET", "/me", None).await.status, 401);
    assert_eq!(Client::new(&a).raw("GET", &url, None, &[]).await.status, 404);
    for i in 0..7 { let r = Client::new(&a).ask("POST", "/sessions", Some(json!({"name": "One", "password": "guess"}))).await; assert_eq!(r.code(), if i < 5 { "wrong_password" } else { "wait" }); }
}

#[tokio::test]
async fn apps_sign_in_with_a_password_or_a_code() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    let (one, two, app) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "two").await, Client::new(&a));
    let with = |token: &Value| Client { key: Some(token.as_str().unwrap().into()), ..Client::new(&a) };
    // An app has no website it comes from. Another website does, and stays out.
    let (phone, tv) = (json!({"name": "One", "password": "password 1", "device": "Phone"}), json!({"device": " Living room TV "}));
    for (p, b) in [("/sessions/app", &phone), ("/pairings", &tv), ("/pairings/claim", &json!({"secret": "x"}))] {
        for origin in ["http://evil.example", "null"] { assert_eq!(app.raw("POST", &format!("/api/v1{p}"), Some(b.clone()), &[("origin", origin)]).await.code(), "forbidden", "{p} {origin}"); }
        assert_ne!(app.raw("POST", &format!("/api/v1{p}"), Some(b.clone()), &[("origin", "")]).await.code(), "forbidden", "{p}");
    }
    assert_eq!(app.raw("POST", "/api/v1/sessions", Some(json!({"name": "One", "password": "password 1"})), &[("origin", "")]).await.code(), "forbidden", "a cookie is only for our own pages");
    // With a password.
    let r = app.ask("POST", "/sessions/app", Some(phone)).await;
    assert!(r.cookie.is_none());
    let phone = with(&r.json()["token"]);
    assert_eq!(phone.ask("PUT", "/me/ratings/scene/1", Some(json!({"rating": 80}))).await.status, 204);
    assert_eq!(app.ask("POST", "/sessions/app", Some(json!({"name": "One", "password": "no", "device": "x"}))).await.code(), "wrong_password");
    for device in ["", " ", "a\nb", &"x".repeat(61)] { assert_eq!(app.ask("POST", "/pairings", Some(json!({"device": device}))).await.json()["error"]["field"], "device", "{device:?}"); }
    // With a code: nothing until someone confirms it, and then a token, once.
    let made = app.ask("POST", "/pairings", Some(tv)).await.json();
    let (code, secret) = (made["code"].as_str().unwrap(), json!({"secret": made["secret"]}));
    assert_eq!((made["expires_in"].as_i64(), made["link"].as_str().unwrap().ends_with(code)), (Some(600), true));
    assert_eq!(app.ask("POST", "/pairings/claim", Some(secret.clone())).await.json(), json!({"token": null}));
    let typed = format!("{}-{}", code[..3].to_lowercase(), &code[3..]);
    assert_eq!(two.ask("GET", &format!("/pairings/{typed}"), None).await.json()["device"], "Living room TV");
    let edit = one.ask("POST", "/me/keys", Some(json!({"name": "e", "scope": "edit"}))).await.json();
    assert_eq!(with(&edit["key"]).ask("POST", &format!("/pairings/{code}/confirm"), None).await.code(), "forbidden", "a key can't hand out more than it has");
    assert_eq!(two.ask("POST", &format!("/pairings/{typed}/confirm"), None).await.status, 204);
    assert_eq!(one.ask("POST", &format!("/pairings/{code}/confirm"), None).await.status, 404, "nobody else can take it over");
    let tv = with(&app.ask("POST", "/pairings/claim", Some(secret.clone())).await.json()["token"]);
    assert_eq!(app.ask("POST", "/pairings/claim", Some(secret)).await.status, 404);
    assert_eq!(tv.ask("GET", "/me", None).await.json()["id"], 2);
    assert_eq!(tv.ask("GET", "/scenes/5", None).await.status, 404, "it sees what that person sees");
    // It is a device like any other, and what it plays ends with it.
    let list = two.ask("GET", "/sessions", None).await.json();
    let row = list.as_array().unwrap().iter().find(|s| s["device"] == "Living room TV").unwrap().clone();
    let url = tv.ask("POST", "/scenes/1/playback", Some(json!({}))).await.json()["url"].as_str().unwrap().to_string();
    assert_eq!(app.raw("GET", &url, None, &[]).await.status, 200);
    assert_eq!(two.ask("DELETE", &format!("/sessions/{}", row["id"].as_str().unwrap()), None).await.status, 204);
    assert_eq!((tv.ask("GET", "/me", None).await.status.as_u16(), app.raw("GET", &url, None, &[]).await.status.as_u16()), (401, 404));
    assert_eq!(phone.ask("DELETE", "/sessions/current", None).await.status, 204);
    assert_eq!(phone.ask("GET", "/me", None).await.status, 401);
    // The browser's own secret isn't a key, so it can't be used as one if it leaks.
    let cookie = json!(one.cookie.as_ref().unwrap().split_once('=').unwrap().1);
    assert_eq!(with(&cookie).ask("GET", "/me", None).await.status, 401);
}

#[tokio::test]
async fn setting_up_with_and_without_a_password() {
    let t = tempfile::tempdir().unwrap();
    drop(library(t.path(), 10));
    let db = Connection::open(t.path().join("alcova.db")).unwrap();
    db.execute_batch("DELETE FROM server_settings; DELETE FROM people WHERE id=2").unwrap();
    drop(db);
    let a = App::open(t.path(), Default::default(), false).unwrap();
    let c = Client::new(&a);
    assert_eq!(c.ask("GET", "/me", None).await.status, 401, "nobody gets in before it is set up");
    assert_eq!(c.ask("POST", "/setup", Some(json!({"code": "guess", "name": "Me"}))).await.json()["error"]["field"], "code");
    let code = a.setup.lock().unwrap().clone().unwrap();
    assert_eq!(c.ask("POST", "/setup", Some(json!({"code": code, "name": "Me"}))).await.status, 204);
    assert_eq!(c.ask("GET", "/me", None).await.json()["name"], "Me", "without a password everyone is that person");
    assert_eq!(c.raw("PUT", "/api/v1/me/ratings/scene/1", Some(json!({"rating": 5})), &[("origin", "http://evil.example")]).await.code(), "forbidden", "other websites still get nothing");
    assert_eq!(c.ask("POST", "/setup", Some(json!({"code": code, "name": "Thief", "password": "long enough"}))).await.json()["error"]["field"], "code", "the code works once");
    assert_eq!(c.ask("PUT", "/server/sign-in", Some(json!({"required": true}))).await.json()["error"]["field"], "required", "nobody could sign in");
    // Forgotten it all: a new link, this time with a password.
    drop(a);
    let a = App::open(t.path(), Default::default(), true).unwrap();
    let code = a.setup.lock().unwrap().clone().unwrap();
    let r = Client::new(&a).ask("POST", "/setup", Some(json!({"code": code, "name": "Me", "password": "long enough"}))).await;
    assert!(r.cookie.is_some());
    assert_eq!(Client::new(&a).ask("GET", "/me", None).await.status, 401);
    assert_eq!(Client { cookie: r.cookie, ..Client::new(&a) }.ask("GET", "/me", None).await.status, 200);
}

#[tokio::test]
async fn a_guided_setup_goes_on_where_it_was_and_pictures_wait_for_it() {
    let t = tempfile::tempdir().unwrap();
    let open = |reset| App::open(&t.path().join("data"), Default::default(), reset).unwrap();
    let start = async |a: &Arc<App>| {
        let code = a.setup.lock().unwrap().clone().unwrap();
        assert_eq!(Client::new(a).ask("POST", "/setup", Some(json!({"code": code, "name": "Me", "guided": true}))).await.status, 204);
    };
    let step = async |a: &Arc<App>| Client::new(a).ask("GET", "/me", None).await.json()["setup"].clone();
    let go = async |a: &Arc<App>, s: Value| Client::new(a).ask("PUT", "/server/setup", Some(json!({"step": s}))).await.status;
    let holds = |a: &App| a.work.choosing.load(std::sync::atomic::Ordering::Relaxed);
    let a = open(false);
    start(&a).await;
    assert_eq!((step(&a).await, holds(&a)), (json!("library"), true));
    // A picture that could be made waits, and so it does after a restart.
    std::fs::create_dir(t.path().join("videos")).unwrap();
    let id = Client::new(&a).ask("POST", "/libraries", Some(json!({"name": "Videos"}))).await.json()["id"].clone();
    assert_eq!(Client::new(&a).ask("POST", &format!("/libraries/{id}/folders"), Some(json!({"path": t.path().join("videos")}))).await.status, 201);
    a.db.write(|c| { c.execute("INSERT INTO scenes(created_at,updated_at) VALUES(0,0)", [])?; crate::work::add(c, &crate::work::pictures(1, 1)) }).unwrap();
    crate::work::finish(&a);
    let waits = |a: &App| a.db.read(|c| Ok(c.query_row("SELECT group_concat(kind) FROM jobs WHERE state='waiting'", [], |r| r.get::<_, Option<String>>(0))?)).unwrap();
    assert_eq!(waits(&a).as_deref(), Some("pictures"), "the folder was looked at, and no picture was made");
    assert_eq!(go(&a, json!("files")).await, 204);
    assert_eq!(go(&a, json!("arrivals")).await, 204);
    drop(a);
    let a = open(false);
    assert_eq!((step(&a).await, holds(&a)), (json!("files"), true), "it never goes back");
    // The pictures begin as soon as it was chosen what is made. A plugin to help is asked for after that.
    go(&a, json!("plugins")).await;
    assert_eq!((step(&a).await, holds(&a)), (json!("plugins"), false));
    go(&a, json!("look")).await;
    assert_eq!((step(&a).await, holds(&a)), (json!("look"), false));
    go(&a, Value::Null).await;
    go(&a, json!("ready")).await;
    assert_eq!(step(&a).await, Value::Null, "once done it stays done");
    crate::work::finish(&a);
    assert_eq!(waits(&a), None);
    // Someone who only forgot their password isn't taken through it again.
    drop(a);
    let a = open(true);
    start(&a).await;
    assert_eq!((step(&a).await, holds(&a)), (Value::Null, false));
}

#[tokio::test]
async fn a_new_server_with_a_library_is_not_asked_for_folders() {
    let t = tempfile::tempdir().unwrap();
    drop(library(t.path(), 10));
    let db = Connection::open(t.path().join("alcova.db")).unwrap();
    db.execute_batch("DELETE FROM server_settings; DELETE FROM people WHERE id=2").unwrap();
    drop(db);
    let a = App::open(t.path(), Default::default(), false).unwrap();
    let code = a.setup.lock().unwrap().clone().unwrap();
    let me = Client::new(&a);
    me.ask("POST", "/setup", Some(json!({"code": code, "name": "Me", "guided": true}))).await;
    assert_eq!(me.ask("GET", "/me", None).await.json()["setup"], "arrivals");
}

#[tokio::test]
async fn refusals_say_what_is_wrong_and_nothing_about_this_computer() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 10);
    let one = Client::signed_in(&a, "One").await;
    for (method, path, body, field) in [
        ("PATCH", "/me", json!({"name": "two"}), "name"), ("PATCH", "/me", json!({"password": "long enough", "old_password": "wrong"}), "old_password"),
        ("PUT", "/server/sign-in", json!({"required": false}), "required"), ("POST", "/me/filters", json!({"page": "scenes", "name": "f", "query": {"sort": 1}}), "query"),
    ] {
        let r = one.ask(method, path, Some(body)).await;
        assert_eq!((r.status.as_u16(), r.json()["error"]["field"].as_str()), (400, Some(field)), "{method} {path}");
    }
    assert_eq!(one.ask("PATCH", "/me", Some(json!({"name": "New name"}))).await.status, 204);
    assert_eq!(one.ask("GET", "/me", None).await.json()["name"], "New name");
    assert_eq!(one.ask("GET", "/me/continue", None).await.status, 200, "without saying how many");
    for (path, body) in [("/scenes/query", json!({"filter": {"field": "nope"}})), ("/scenes/query", json!({"nope": 1})), ("/scenes/query", json!([]))] { assert_eq!(one.ask("POST", path, Some(body.clone())).await.code(), "invalid", "{body}"); }
    for path in ["/scenes/abc", "/search?limit=x"] { assert_eq!(one.ask("GET", path, None).await.code(), "invalid", "{path}"); }
    // Trouble of our own is logged, not told.
    a.db.write(|c| Ok(c.execute_batch("ALTER TABLE saved_filters RENAME TO elsewhere")?)).unwrap();
    let r = one.ask("GET", "/me/filters", None).await;
    assert_eq!((r.status.as_u16(), r.code().as_str()), (500, "server_error"));
    assert!(!String::from_utf8_lossy(&r.body).contains("saved_filters"));
}

#[tokio::test]
async fn sign_in_can_only_be_required_when_everyone_can() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 5);
    let one = Client::signed_in(&a, "One").await;
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM people WHERE id=2; UPDATE people SET password=NULL")?)).unwrap();
    assert_eq!(one.ask("PUT", "/server/sign-in", Some(json!({"required": true}))).await.json()["error"]["field"], "required");
    assert_eq!(one.ask("PUT", "/server/sign-in", Some(json!({"required": false}))).await.status, 204);
    assert_eq!(Client::new(&a).ask("GET", "/me", None).await.json()["name"], "One", "nobody has to sign in now");
}

#[tokio::test]
async fn pictures_that_cannot_be_made_smaller_are_sent_as_they_are() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 5);
    let one = Client::signed_in(&a, "One").await;
    let f = crate::stash::picture(&t.path().join("pictures"), PIC[0]);
    for content in [&b"<?xml version='1.0'?><svg xmlns='http://www.w3.org/2000/svg'/>"[..], b"\0\0\0\x1cftypavif....", b"something else"] {
        std::fs::write(&f, content).unwrap();
        let r = one.ask("GET", &format!("/pictures/{}?w=480", PIC[0]), None).await;
        assert_eq!((r.status.as_u16(), &r.body[..]), (200, content));
    }
    std::fs::remove_file(&f).unwrap();
    assert_eq!(one.ask("GET", &format!("/pictures/{}?w=480", PIC[0]), None).await.status, 404);
}

#[tokio::test]
async fn the_settings_are_a_file_that_can_be_edited_anywhere() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 5);
    let file = t.path().join("config.toml");
    let text = || std::fs::read_to_string(&file).unwrap();
    // Made at start, with every setting and what it is.
    assert!(text().contains("[settings]") && text().contains("# How often to look for new files") && text().contains("check = \"often\""), "{}", text());
    let me = Client::signed_in(&a, "One").await;
    // A change in Alcova is written to it, and what someone wrote in it stays.
    std::fs::write(&file, text().replace("[settings]", "# mine, kept\n[settings]")).unwrap();
    assert_eq!(me.ask("PATCH", "/settings", Some(json!({"check": "nightly", "leave_out": ["MALE"]}))).await.status, 200);
    assert!(text().contains("check = \"nightly\"") && text().contains("leave_out = [\"MALE\"]") && text().contains("# mine, kept") && text().contains("# How often"), "{}", text());
    // A change in the file is used.
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&file, text().replace("\"nightly\"", "\"hourly\"")).unwrap();
    crate::config::check(&a);
    assert_eq!(me.ask("GET", "/settings", None).await.json()["check"], "hourly");
    // One with a mistake leaves them as they were, says where it is, and isn't written over.
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&file, text().replace("check = \"hourly\"", "check = \"weekly\"\npaused = maybe")).unwrap();
    let shown = me.ask("GET", "/config", None).await.json();
    assert!(shown["problem"].as_str().unwrap().contains("line"), "{shown}");
    assert_eq!(me.ask("GET", "/settings", None).await.json()["check"], "hourly");
    let r = me.ask("PATCH", "/settings", Some(json!({"paused": true}))).await;
    assert!(r.status == 400 && r.json()["error"]["message"].as_str().unwrap().contains("Config file"), "{}", text());
    // A whole file is read before it is kept: what is wrong is refused.
    for bad in ["check = \"x\"", "[settings]\ncheck = \"weekly\"", "[settings]\ncolour = 1", "listen = 5", "settings = 1"] {
        let r = me.text("PUT", "/config", bad).await;
        assert_eq!((r.status, &r.json()["error"]["field"]), (StatusCode::BAD_REQUEST, &json!("text")), "{bad}");
    }
    let good = "listen = \"127.0.0.1:9999\"\n[settings]\nprevious = 1\n";
    assert_eq!(me.text("PUT", "/config", good).await.status, StatusCode::BAD_REQUEST);
    let good = "# by hand\nlisten = \"127.0.0.1:9999\"\n[settings]\npaused = true\n";
    let r = me.text("PUT", "/config", good).await.json();
    assert_eq!((&r["problem"], &r["restart"], &r["text"]), (&Value::Null, &json!(true), &json!(good)), "a new address waits for a new start");
    assert_eq!(me.ask("GET", "/settings", None).await.json()["paused"], true);
    let d = me.ask("GET", "/config/file", None).await;
    assert_eq!(String::from_utf8(d.body).unwrap(), good);
    assert_eq!(Client::new(&a).ask("GET", "/config", None).await.status, 401);
    // Someone who isn't an administrator doesn't see it.
    me.ask("POST", "/people", Some(json!({"name": "Two", "password": "password 1"}))).await;
    assert_eq!(Client::signed_in(&a, "Two").await.ask("GET", "/config", None).await.status, 403);
}

#[test]
fn numbers_and_lists_are_written_as_toml_has_them() {
    let v = |x: Value| crate::config::value(&x).to_string().trim().to_string();
    assert_eq!((v(json!(3)), v(json!(1.5)), v(json!(["A", true])), v(json!("a \"b\""))), ("3".into(), "1.5".into(), "[\"A\", true]".into(), "'a \"b\"'".into()));
}

#[tokio::test]
async fn collections_keep_their_order_and_can_be_undone() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    let one = Client::signed_in(&a, "One").await;
    let order = async |id: i64| one.ask("GET", &format!("/collections/{id}/scenes"), None).await.json()["items"].as_array().map(|l| l.iter().map(|s| s["id"].as_i64().unwrap()).collect::<Vec<_>>());
    let undo = async |run: &Value| one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status;
    let r = one.ask("POST", "/collections", Some(json!({"name": " Paper kites ", "scenes": [7, 3, 9, 3]}))).await;
    assert_eq!((r.status, &r.json()["scenes"]), (StatusCode::CREATED, &json!(3)), "a scene is in it once");
    let (made, id) = (r.json()["run"].clone(), r.json()["id"].as_i64().unwrap());
    assert_eq!(order(id).await.unwrap(), [7, 3, 9]);
    assert_eq!(one.ask("GET", "/scenes/3", None).await.json()["collections"], json!([{"id": id, "name": "Paper kites", "part": 2, "of": 3, "previous": 7, "next": 9}]));
    let ends = async |scene: i64| { let k = one.ask("GET", &format!("/scenes/{scene}"), None).await.json()["collections"][0].clone(); (k["previous"].clone(), k["next"].clone()) };
    assert_eq!((ends(7).await, ends(9).await), ((Value::Null, json!(3)), (json!(3), Value::Null)), "the first and the last");
    // Names are told apart without looking at capitals, and have to be there.
    for name in ["paper KITES", "  "] { assert_eq!(one.ask("POST", "/collections", Some(json!({"name": name}))).await.json()["error"]["field"], "name", "{name}"); }
    // Adding goes to the end, and says how many were new.
    let first = one.ask("POST", &format!("/collections/{id}/add"), Some(json!({"scenes": [3, 1]}))).await.json();
    assert_eq!(first["scenes"], 1);
    assert_eq!(one.ask("POST", &format!("/collections/{id}/add"), Some(json!({"scenes": [1]}))).await.json()["run"], Value::Null, "nothing changed");
    one.ask("POST", &format!("/collections/{id}/add"), Some(json!({"scenes": [2]}))).await;
    assert_eq!(order(id).await.unwrap(), [7, 3, 9, 1, 2]);
    // Undoing the first leaves what came after it.
    assert_eq!(undo(&first["run"]).await, 200);
    assert_eq!(undo(&first["run"]).await, 404, "once");
    assert_eq!(order(id).await.unwrap(), [7, 3, 9, 2]);
    let out = one.ask("POST", &format!("/collections/{id}/remove"), Some(json!({"scenes": [3]}))).await.json();
    assert_eq!(order(id).await.unwrap(), [7, 9, 2]);
    let said = one.ask("GET", &format!("/runs/{}", out["run"]), None).await.json();
    assert_eq!((&said["run"]["counts"]["changed"], &said["collections"][0]["removed"], &said["collections"][0]["name"]), (&json!(1), &json!(1), &json!("Paper kites")), "{said}");
    undo(&out["run"]).await;
    assert_eq!(order(id).await.unwrap(), [7, 3, 9, 2], "back in its place");
    // A question's scenes come in its order.
    let q = json!({"sort": "duration", "desc": true});
    let shown: Vec<i64> = one.ask("POST", "/scenes/query", Some(q.clone())).await.json()["items"].as_array().unwrap().iter().map(|s| s["id"].as_i64().unwrap()).collect();
    let all = one.ask("POST", "/collections", Some(json!({"name": "All", "query": q}))).await.json();
    assert_eq!(order(all["id"].as_i64().unwrap()).await.unwrap(), shown);
    // Its name and description.
    assert_eq!(one.ask("PATCH", &format!("/collections/{id}"), Some(json!({"name": "ALL"}))).await.json()["error"]["field"], "name");
    let named = one.ask("PATCH", &format!("/collections/{id}"), Some(json!({"name": "paper kites", "details": "All of them"}))).await.json();
    let k = one.ask("GET", &format!("/collections/{id}"), None).await.json();
    assert_eq!((&k["name"], &k["details"], &k["scenes"], &k["first"]), (&json!("paper kites"), &json!("All of them"), &json!(4), &json!(7)));
    assert_eq!(one.ask("PATCH", &format!("/collections/{id}"), Some(json!({"name": "paper kites"}))).await.json()["run"], Value::Null);
    undo(&named["run"]).await;
    let k = one.ask("GET", &format!("/collections/{id}"), None).await.json();
    assert_eq!((&k["name"], &k["details"]), (&json!("Paper kites"), &Value::Null));
    // Another order, one scene at a time, and back.
    let first = one.ask("POST", &format!("/collections/{id}/move"), Some(json!({"scene": 2, "to": 1}))).await.json();
    assert_eq!(order(id).await.unwrap(), [2, 7, 3, 9]);
    assert_eq!(one.ask("GET", &format!("/runs/{}", first["run"]), None).await.json()["collections"][0]["moved"], true);
    assert_eq!(one.ask("POST", &format!("/collections/{id}/move"), Some(json!({"scene": 2, "to": 1}))).await.json()["run"], Value::Null, "it is there already");
    undo(&first["run"]).await;
    assert_eq!(order(id).await.unwrap(), [7, 3, 9, 2]);
    assert_eq!((one.ask("POST", &format!("/collections/{id}/move"), Some(json!({"scene": 5, "to": 1}))).await.status, one.ask("POST", &format!("/collections/{id}/move"), Some(json!({"scene": 7, "to": 0}))).await.status), (StatusCode::NOT_FOUND, StatusCode::BAD_REQUEST));
    // A picture of its own: the cover of a scene in it, as long as that is one.
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO pictures(hash) SELECT 'h'||value FROM json_each('[3,7,8]') WHERE true ON CONFLICT DO NOTHING; UPDATE scenes SET cover='h'||id WHERE id IN (3,7,8)")?)).unwrap();
    let look = async || { let k = one.ask("GET", &format!("/collections/{id}"), None).await.json(); (k["picture"].as_str().unwrap_or("").to_string(), k["picture_chosen"].as_bool().unwrap()) };
    let choose = async |p: &str| one.ask("PATCH", &format!("/collections/{id}"), Some(json!({"picture": p}))).await;
    assert_eq!(look().await, ("h7".into(), false));
    assert_eq!(choose("h8").await.json()["error"]["field"], "picture", "8 isn't in it");
    let chosen = choose("h3").await.json();
    assert_eq!(look().await, ("h3".into(), true));
    choose("").await;
    assert_eq!(look().await, ("h7".into(), false));
    undo(&chosen["run"]).await;
    choose("h3").await;
    one.ask("POST", &format!("/collections/{id}/remove"), Some(json!({"scenes": [3]}))).await;
    assert_eq!(look().await, ("h7".into(), false), "taken out, its cover goes too");
    one.ask("POST", &format!("/collections/{id}/move"), Some(json!({"scene": 7, "to": 1}))).await;
    one.ask("PATCH", &format!("/collections/{id}"), Some(json!({"picture": ""}))).await;
    a.db.write(|c| Ok(c.execute_batch(&format!("DELETE FROM collection_scenes WHERE collection_id={id}; INSERT INTO collection_scenes VALUES({id},7,0),({id},3,1),({id},9,2),({id},2,3)"))?)).unwrap();
    // Deleting leaves the scenes, and undoing brings it back, beside a new one of the same name.
    let gone = one.ask("DELETE", &format!("/collections/{id}"), None).await.json();
    assert_eq!((one.ask("GET", &format!("/collections/{id}"), None).await.status, one.ask("GET", "/scenes/7", None).await.status), (StatusCode::NOT_FOUND, StatusCode::OK));
    assert_eq!(one.ask("GET", &format!("/runs/{}", gone["run"]), None).await.json()["collections"][0]["state"], "deleted");
    one.ask("POST", "/collections", Some(json!({"name": "Paper kites"}))).await;
    assert_eq!(undo(&gone["run"]).await, 200);
    assert_eq!((order(id).await.unwrap(), &one.ask("GET", &format!("/collections/{id}"), None).await.json()["name"]), (vec![7, 3, 9, 2], &json!("Paper kites (back)")));
    // Undoing that it was made takes out what it was made with. What was added since keeps it.
    undo(&made).await;
    assert_eq!(order(id).await.unwrap(), [2]);
    undo(&all["run"]).await;
    assert_eq!(one.ask("GET", &format!("/collections/{}", all["id"]), None).await.status, 404);
    // One made after the last was deleted is another: its number isn't used again, so undoing brings the first back beside it.
    let make = async |name: &str| one.ask("POST", "/collections", Some(json!({"name": name, "scenes": [4]}))).await.json();
    let last = make("Last").await;
    let gone = one.ask("DELETE", &format!("/collections/{}", last["id"]), None).await.json();
    let newer = make("Newer").await;
    assert_ne!(newer["id"], last["id"]);
    assert_eq!(undo(&gone["run"]).await, 200);
    for (k, name) in [(&last, "Last"), (&newer, "Newer")] { assert_eq!(one.ask("GET", &format!("/collections/{}", k["id"]), None).await.json()["name"], name); }
}

#[tokio::test]
async fn a_collection_shows_only_scenes_you_see_and_where_you_go_on() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    a.db.write(|c| Ok(c.execute_batch("UPDATE people SET can_edit=1 WHERE id=2; DELETE FROM progress; DELETE FROM history; UPDATE files SET duration=100")?)).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let make = async |name: &str, scenes: Value| one.ask("POST", "/collections", Some(json!({"name": name, "scenes": scenes}))).await.json();
    let (mixed, theirs, empty) = (make("Mixed", json!([5, 1, 2, 10])).await, make("hidden ones", json!([5, 10])).await, make("Empty", json!([])).await);
    let at = |k: &Value| format!("/collections/{}", k["id"]);
    // 5 and 10 are in a library person two doesn't have. An empty one is there for whoever may fill it.
    let list = two.ask("GET", "/collections", None).await.json();
    assert_eq!(list.as_array().unwrap().iter().map(|k| (k["name"].as_str().unwrap(), k["scenes"].as_u64().unwrap())).collect::<Vec<_>>(), [("Empty", 0), ("Mixed", 2)]);
    let k = two.ask("GET", &at(&mixed), None).await.json();
    assert_eq!((&k["scenes"], &k["first"], &k["duration"], &k["next"]), (&json!(2), &json!(1), &json!(200.0), &Value::Null));
    assert_eq!(two.ask("GET", &at(&theirs), None).await.status, 404);
    // The picture chosen by who sees everything isn't shown to who doesn't see its scene.
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO pictures(hash) VALUES('hid') ON CONFLICT DO NOTHING; UPDATE scenes SET cover='hid' WHERE id=5; UPDATE scenes SET cover=NULL WHERE id IN (1,2,10)")?)).unwrap();
    one.ask("PATCH", &at(&mixed), Some(json!({"picture": "hid"}))).await;
    assert_eq!((one.ask("GET", &at(&mixed), None).await.json()["picture"].clone(), two.ask("GET", &at(&mixed), None).await.json()["picture"].clone()), (json!("hid"), Value::Null));
    assert!(!String::from_utf8_lossy(&two.ask("GET", "/collections", None).await.body).contains("hid\""));
    assert_eq!(two.ask("PATCH", &at(&mixed), Some(json!({"picture": "hid"}))).await.json()["error"]["field"], "picture");
    // Before and after a scene come those this person sees: 5 is skipped for two, and there is nothing after 2.
    let around = async |who: &Client<'_>, scene: i64| { let k = who.ask("GET", &format!("/scenes/{scene}"), None).await.json()["collections"][0].clone(); json!([k["part"], k["of"], k["previous"], k["next"]]) };
    assert_eq!((around(&one, 1).await, around(&two, 1).await), (json!([2, 4, 5, 2]), json!([1, 2, null, 2])));
    assert_eq!((around(&one, 2).await, around(&two, 2).await), (json!([3, 4, 1, 10]), json!([2, 2, 1, null])));
    // As a filter: found and counted by what each may see. Scenes 1 and 2 have moments of their own.
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM markers; INSERT INTO markers(id,scene_id,seconds,created_at) VALUES(900,1,5,0),(901,1,9,0),(902,5,5,0),(903,3,5,0)")?)).unwrap();
    a.names_changed().unwrap();
    let find = async |who: &Client<'_>, path: &str, filter: Value| { let mut v: Vec<i64> = who.ask("POST", path, Some(json!({"filter": filter, "limit": 500}))).await.json()["items"].as_array().unwrap().iter().map(|s| s["id"].as_i64().unwrap()).collect(); v.sort(); v };
    let within = |k: &[&Value]| json!({"field": "collections", "op": "any", "value": k.iter().map(|k| k["id"].clone()).collect::<Vec<_>>()});
    assert_eq!((find(&one, "/scenes/query", within(&[&mixed])).await, find(&two, "/scenes/query", within(&[&mixed, &theirs])).await), (vec![1, 2, 5, 10], vec![1, 2]));
    assert_eq!((find(&two, "/scenes/query", within(&[&theirs])).await, find(&two, "/scenes/query", within(&[&empty])).await), (vec![], vec![]));
    assert_eq!((find(&one, "/moments/query", within(&[&mixed])).await, find(&two, "/moments/query", within(&[&mixed])).await), (vec![900, 901, 902], vec![900, 901]));
    let none = find(&one, "/scenes/query", json!({"field": "collections", "op": "is_null"})).await;
    assert!(none.contains(&3) && [1, 2, 5, 10].iter().all(|s| !none.contains(s)));
    let counts = async |who: &Client<'_>, path: &str, filter: Value| who.ask("POST", path, Some(json!({"filter": filter}))).await.json()["collections"].as_array().unwrap().iter().map(|k| (k["name"].as_str().unwrap().to_string(), k["count"].as_u64().unwrap())).collect::<Vec<_>>();
    let is = |l: &[(&str, u64)]| l.iter().map(|(n, c)| (n.to_string(), *c)).collect::<Vec<_>>();
    assert_eq!(counts(&one, "/scenes/facets", Value::Null).await, is(&[("Mixed", 4), ("hidden ones", 2)]));
    assert_eq!(counts(&two, "/scenes/facets", Value::Null).await, is(&[("Mixed", 2)]));
    assert_eq!(counts(&one, "/scenes/facets", json!({"field": "id", "op": "any", "value": [1, 3]})).await, is(&[("Mixed", 1)]));
    assert_eq!((counts(&one, "/moments/facets", Value::Null).await, counts(&two, "/moments/facets", Value::Null).await), (is(&[("Mixed", 3), ("hidden ones", 1)]), is(&[("Mixed", 2)])));
    // Changing it leaves the scenes they don't see, and they can't delete it or undo what they don't see.
    assert_eq!(two.ask("POST", &format!("{}/add", at(&mixed)), Some(json!({"scenes": [5]}))).await.status, 404);
    assert_eq!(two.ask("POST", &format!("{}/remove", at(&mixed)), Some(json!({"scenes": [1]}))).await.json()["scenes"], 1);
    assert_eq!(one.ask("GET", &at(&mixed), None).await.json()["scenes"], 3);
    assert_eq!(find(&two, "/scenes/query", within(&[&mixed])).await, [2], "taken out, it is no longer found");
    assert_eq!(two.ask("DELETE", &at(&mixed), None).await.code(), "forbidden");
    for k in [&mixed, &theirs] {
        assert_eq!(two.ask("POST", &format!("/runs/{}/undo", k["run"]), Some(json!({}))).await.status, 404);
        assert_eq!(two.ask("GET", &format!("/runs/{}", k["run"]), None).await.status, 404);
    }
    assert!(!String::from_utf8_lossy(&two.ask("GET", "/runs", None).await.body).contains("hidden"));
    a.db.write(|c| Ok(c.execute("UPDATE people SET can_edit=0 WHERE id=2", [])?)).unwrap();
    assert_eq!((two.ask("GET", &at(&empty), None).await.status, two.ask("POST", "/collections", Some(json!({"name": "x"}))).await.status), (StatusCode::NOT_FOUND, StatusCode::FORBIDDEN));
    // Where someone goes on: in the middle of a part, else at the next one. It is each person's own.
    let kept = make("Watched", json!([1, 2, 3])).await;
    let next = async |who: &Client<'_>| who.ask("GET", &at(&kept), None).await.json()["next"].clone();
    let watch = async |scene: i64, position: i64, when: i64| {
        one.ask("POST", "/me/plays", Some(json!({"scene": scene, "position": position, "watched": 20}))).await;
        a.db.write(|c| Ok(c.execute("UPDATE progress SET updated_at=?2 WHERE scene_id=?1", params![scene, when])?)).unwrap();
    };
    watch(1, 40, 10).await;
    assert_eq!((next(&one).await, next(&two).await), (json!({"scene": 1, "part": 1, "at": 40.0}), Value::Null));
    watch(1, 99, 20).await;
    assert_eq!(next(&one).await, json!({"scene": 2, "part": 2, "at": 0.0}));
    watch(3, 99, 30).await;
    assert_eq!(next(&one).await, Value::Null, "seen to the end");
}

#[tokio::test]
async fn a_studio_counts_what_is_below_it_and_hides_what_is_not_yours() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 60);
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let top = two.ask("GET", "/studios/2", None).await.json();
    let below = top["children"].as_array().unwrap();
    assert_eq!(below.iter().map(|c| c["id"].as_i64().unwrap()).collect::<Vec<_>>(), [7], "{top}");
    assert_eq!(top["scenes"].as_u64().unwrap(), top["own"].as_u64().unwrap() + below[0]["scenes"].as_u64().unwrap(), "{top}");
    let seven = two.ask("GET", "/studios/7", None).await.json();
    assert_eq!((&seven["path"], &seven["children"]), (&json!([{"id": 2, "name": "studio2"}]), &json!([])));
    // Its scenes are all in a library that isn't theirs.
    assert_eq!(two.ask("GET", "/studios/11", None).await.status, 404);
    assert_eq!(one.ask("GET", "/studios/11", None).await.json()["name"], "hidden studio");
    assert_eq!(one.ask("GET", "/studios/99", None).await.status, 404);
    // The list: what is below counts, and a studio only in a library that isn't yours isn't there.
    let all = two.ask("GET", "/studios", None).await.json();
    let card = |id: i64| all.as_array().unwrap().iter().find(|c| c["id"] == id).cloned().unwrap_or(Value::Null);
    assert_eq!((&card(2)["scenes"], &card(2)["below"], &card(7)["parent"]), (&top["scenes"], &json!(1), &json!(2)), "{all}");
    assert!(card(2)["covers"].as_array().is_some_and(|c| !c.is_empty() && c.len() <= 3), "{all}");
    assert_eq!(card(11), Value::Null);
    // What a studio lacks can be told from the list: a link, a description and other names.
    assert_eq!((&card(2)["linked"], &card(2)["described"], &card(2)["aliases"]), (&json!(false), &json!(false), &json!([])));
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO external_ids VALUES('studio',2,'https://box.example/graphql','x',NULL),('performer',7,'https://box.example/graphql','y',NULL); INSERT INTO aliases VALUES('studio',2,'Second'),('tag',7,'Not a studio'); UPDATE studios SET details='About it' WHERE id=2; UPDATE studios SET details='  ' WHERE id=7;")?)).unwrap();
    let all = two.ask("GET", "/studios", None).await.json();
    let card = |id: i64| all.as_array().unwrap().iter().find(|c| c["id"] == id).cloned().unwrap();
    assert_eq!((&card(2)["linked"], &card(2)["described"], &card(2)["aliases"]), (&json!(true), &json!(true), &json!(["Second"])));
    assert_eq!((&card(7)["linked"], &card(7)["described"], &card(7)["aliases"]), (&json!(false), &json!(false), &json!([])));
    assert!(one.ask("GET", "/studios", None).await.json().as_array().unwrap().iter().any(|c| c["id"] == 11));
}

#[tokio::test]
async fn tags_are_a_tree_that_can_be_tidied_and_put_back() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 60);
    let me = Client::signed_in(&a, "One").await;
    let all = me.ask("GET", "/tags", None).await.json();
    let tag = |all: &Value, id: i64| all["tags"].as_array().unwrap().iter().find(|t| t["id"] == id).cloned().unwrap_or(Value::Null);
    let four = tag(&all, 4);
    assert_eq!((&four["children"], &four["aliases"]), (&json!([5, 6]), &json!(["other4"])));
    assert!(four["total"].as_u64() >= four["scenes"].as_u64() && tag(&all, 1)["moments"].as_u64() > Some(0), "{four}");
    let five = me.ask("GET", "/tags/5", None).await.json();
    assert_eq!((&five["path"], &five["parent_names"][0]["name"], &five["can_edit"]), (&json!([{"id": 4, "name": "tag4"}]), &json!("tag4"), &json!(true)));
    assert_eq!(me.ask("GET", "/tags/99", None).await.status, 404);
    // One of their own, which nothing has yet, and which goes again.
    let made = me.ask("POST", "/tags", Some(json!({"name": " Paper kites "}))).await.json();
    assert_eq!((&tag(&made["tags"], made["id"].as_i64().unwrap())["name"], &tag(&made["tags"], made["id"].as_i64().unwrap())["total"]), (&json!("Paper kites"), &json!(0)), "{made}");
    for n in ["paper KITES", " ", "TAG4"] { assert_eq!(me.ask("POST", "/tags", Some(json!({"name": n}))).await.json()["error"]["field"], "name"); }
    assert_eq!(me.ask("POST", &format!("/runs/{}/undo", made["run"]), Some(json!({}))).await.status, 200);
    assert_eq!(me.ask("GET", &format!("/tags/{}", made["id"]), None).await.status, 404);
    // Changes that would break it are refused, and say where.
    for (b, field) in [(json!({"name": "TAG4"}), "name"), (json!({"name": " "}), "name"), (json!({"parents": [5]}), "parents"), (json!({"parents": [99]}), "parents"), (json!({"children": [4]}), "children"), (json!({"category": "x".repeat(101)}), "category")] {
        let r = me.ask("PATCH", "/tags/5", Some(json!({"parents": [4]}).as_object().unwrap().clone().into_iter().chain(b.as_object().unwrap().clone()).collect::<serde_json::Map<_, _>>().into())).await;
        if field == "parents" && b["parents"] == json!([4]) { continue; }
        assert_eq!((r.status, &r.json()["error"]["field"]), (StatusCode::BAD_REQUEST, &json!(field)), "{b}");
    }
    assert_eq!(me.ask("PATCH", "/tags/4", Some(json!({"parents": [5]}))).await.json()["error"]["field"], "parents", "below itself");
    let r = me.ask("PATCH", "/tags/7", Some(json!({"name": "Seven", "aliases": ["7", "seven", " "], "category": "Mine", "parents": [4], "details": "a number"}))).await.json();
    assert!(r["run"].is_i64(), "{r}");
    let seven = me.ask("GET", "/tags/7", None).await.json();
    assert_eq!((&seven["name"], &seven["aliases"], &seven["category"], &seven["path"][0]["id"], &seven["details"]), (&json!("Seven"), &json!(["7"]), &json!("Mine"), &json!(4), &json!("a number")));
    assert_eq!(me.ask("PATCH", "/tags/7", Some(json!({"name": "Seven"}))).await.json()["run"], Value::Null, "nothing changed");
    let r = me.ask("PATCH", "/tags/10", Some(json!({"children": [9, 9]}))).await.json();
    assert_eq!(tag(&r["tags"], 10)["children"], json!([9]), "{r}");
    me.ask("POST", &format!("/runs/{}/undo", r["run"]), Some(json!({}))).await;
    // Many at once.
    let r = me.ask("POST", "/tags/change", Some(json!({"tags": [8, 9], "parent": 4, "category": "Mine"}))).await.json();
    assert_eq!((tag(&r["tags"], 8)["parents"].clone(), tag(&r["tags"], 9)["category"].clone()), (json!([4]), json!("Mine")));
    let r = me.ask("POST", "/tags/change", Some(json!({"tags": [9], "leave": 4, "category": null}))).await.json();
    assert_eq!((tag(&r["tags"], 9)["parents"].clone(), tag(&r["tags"], 9)["category"].clone()), (json!([]), Value::Null));
    assert_eq!(me.ask("POST", "/tags/change", Some(json!({"tags": [99], "parent": 4}))).await.status, 404);
    // A merge moves everything to the one that stays, and undoing it puts it back.
    let scenes = |id: i64| a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM scene_tags WHERE tag_id=?1", [id], |r| r.get::<_, i64>(0))?)).unwrap();
    let (s4, s7) = (scenes(4), scenes(7));
    let m = me.ask("POST", "/tags/merge", Some(json!({"into": 4, "tags": [7, 4]}))).await.json();
    assert!(tag(&m["tags"], 7).is_null() && tag(&m["tags"], 4)["aliases"].as_array().unwrap().contains(&json!("Seven")), "{m}");
    assert!(scenes(4) >= s4.max(s7) && scenes(4) <= s4 + s7);
    let run = m["run"].as_i64().unwrap();
    let report = me.ask("GET", &format!("/runs/{run}"), None).await.json();
    assert_eq!((&report["run"]["name"], &report["tags"][0]["state"], &report["tags"][0]["into"], &report["run"]["counts"]["changed"]), (&json!("Merged tags"), &json!("merged"), &json!("tag4"), &json!(1)), "{report}");
    assert!(me.ask("GET", "/runs", None).await.json().as_array().unwrap().iter().any(|r| r["id"] == run));
    assert_eq!(me.ask("POST", "/tags/merge", Some(json!({"into": 4, "tags": [4]}))).await.status, 400);
    assert_eq!(me.ask("POST", "/tags/merge", Some(json!({"into": 4, "tags": [99]}))).await.status, 404);
    me.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await;
    let back = me.ask("GET", "/tags/7", None).await.json();
    assert_eq!((&back["name"], &back["path"][0]["id"], &back["category"], scenes(4), scenes(7)), (&json!("Seven"), &json!(4), &json!("Mine"), s4, s7), "{back}");
    assert!(!tag(&me.ask("GET", "/tags", None).await.json(), 4)["aliases"].as_array().unwrap().contains(&json!("Seven")));
    assert_eq!(me.ask("GET", &format!("/runs/{run}"), None).await.json()["tags"][0]["state"], "undone");
    // Deleting is the same without the one that stays.
    let d = me.ask("DELETE", "/tags/5", None).await.json();
    assert!(tag(&d["tags"], 5).is_null() && !tag(&d["tags"], 4)["children"].as_array().unwrap().contains(&json!(5)));
    assert_eq!(me.ask("GET", &format!("/runs/{}", d["run"]), None).await.json()["tags"][0]["state"], "deleted");
    a.db.write(|c| Ok(c.execute("INSERT INTO tags(name,created_at,updated_at) VALUES('tag5',0,0)", [])?)).unwrap();
    me.ask("POST", &format!("/runs/{}/undo", d["run"]), Some(json!({}))).await;
    assert_eq!(me.ask("GET", "/tags/5", None).await.json()["name"], "tag5 (back)", "a new one of that name keeps it");
    // What may need tidying.
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO tags(name,created_at,updated_at) VALUES('Beaches',0,0),('beach',0,0),('Lonely',0,0); INSERT INTO aliases VALUES('tag',2,'tag3');")?)).unwrap();
    a.names_changed().unwrap();
    let tidy = me.ask("GET", "/tidy", None).await;
    assert_eq!(tidy.status, 404);
    let tidy = me.ask("GET", "/tags/tidy", None).await.json()["found"].clone();
    let kinds: Vec<&str> = tidy.as_array().unwrap().iter().map(|x| x["kind"].as_str().unwrap()).collect();
    for k in ["same", "alias", "unused", "loop", "loose", "uncategorized"] { assert!(kinds.contains(&k), "{k}: {tidy}"); }
    let looped = tidy.as_array().unwrap().iter().find(|x| x["kind"] == "loop").unwrap();
    assert_eq!(looped["tags"], json!([1, 2, 3]));
}

#[tokio::test]
async fn undo_keeps_later_moment_tags() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 60);
    let me = Client::signed_in(&a, "One").await;
    let mut paths = vec![];
    for tags in [vec![7], vec![1, 7], vec![7], vec![7]] {
        let v = me.ask("POST", "/moments", Some(json!({"scene": 2, "seconds": 1, "tags": tags}))).await.json();
        paths.push(format!("/moments/{}", v["moment"]["id"].as_i64().unwrap()));
    }
    let merge = me.ask("POST", "/tags/merge", Some(json!({"into": 4, "tags": [7]}))).await.json();
    for (path, tags) in paths.iter().zip([vec![6], vec![1, 6], vec![4]]) {
        assert_eq!(me.ask("PUT", path, Some(json!({"seconds": 1, "title": "Changed", "tags": tags}))).await.status, StatusCode::OK);
    }
    me.ask("DELETE", &paths[3], None).await;
    let new = me.ask("POST", "/moments", Some(json!({"scene": 2, "seconds": 2, "tags": [4]}))).await.json();
    paths[3] = format!("/moments/{}", new["moment"]["id"]);
    me.ask("POST", &format!("/runs/{}/undo", merge["run"]), Some(json!({}))).await;
    for (path, tags) in paths.iter().zip([vec![6], vec![1, 6], vec![7], vec![4]]) {
        assert_eq!(me.ask("GET", path, None).await.json()["saved"]["tags"], json!(tags));
    }
}

#[tokio::test]
async fn moments_are_found_like_scenes_but_by_their_own_tags() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 60);
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO markers(id,scene_id,seconds,title,tag_id,created_at) VALUES(900,2,30.5,'Kite flies',7,5),(901,2,10,NULL,NULL,6);
        INSERT INTO marker_tags VALUES(900,8),(900,7); INSERT INTO fingerprints VALUES(2,'oshash','0123456789abcdef');")?)).unwrap();
    a.names_changed().unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let n = |sql: &str| a.db.read(|c| Ok(c.query_row(sql, [], |r| r.get::<_, i64>(0))?)).unwrap();
    let ask = async |who: &Client, b: Value| who.ask("POST", "/moments/query", Some(b)).await.json();
    let ids = |v: &Value| v["items"].as_array().unwrap().iter().map(|m| m["id"].as_i64().unwrap()).collect::<Vec<_>>();
    assert_eq!(ask(&one, json!({})).await["total"], n("SELECT count(*) FROM markers"));
    assert_eq!(ask(&two, json!({})).await["total"], n("SELECT count(*) FROM markers WHERE scene_id%5<>0"), "not in a library they can't see");
    let k = ask(&one, json!({"filter": {"field": "tags", "op": "any", "value": [8]}})).await;
    assert_eq!((ids(&k), &k["items"][0]["title"], &k["items"][0]["tags"][1]["name"], &k["items"][0]["scene"]["id"]), (vec![900], &json!("Kite flies"), &json!("tag8"), &json!(2)), "{k}");
    assert_eq!(ask(&one, json!({"filter": {"field": "tags", "op": "any", "value": [1], "children": true}})).await["total"], n("SELECT count(*) FROM markers WHERE tag_id IN (1,2,3)"), "with those below");
    assert_eq!(ask(&one, json!({"filter": {"field": "performers", "op": "any", "value": [3]}})).await["total"], n("SELECT count(*) FROM markers WHERE scene_id IN (SELECT scene_id FROM scene_performers WHERE performer_id=3)"), "the scene's");
    assert_eq!(ask(&one, json!({"filter": {"not": {"field": "tags", "op": "is_null"}}})).await["total"], n("SELECT count(*) FROM markers WHERE tag_id IS NOT NULL"));
    assert_eq!(ids(&ask(&one, json!({"q": "kite"})).await), vec![900], "in its title");
    assert_eq!(ids(&ask(&one, json!({"q": "tag8"})).await), vec![900], "in its tags");
    assert_eq!(ids(&ask(&one, json!({"sort": "seconds", "desc": true, "limit": 1})).await), vec![900]);
    assert_eq!(ids(&ask(&one, json!({"sort": "name", "limit": 1})).await), vec![900], "kite before tag1");
    let by_date = ids(&ask(&one, json!({"sort": "date", "desc": true, "limit": 500})).await);
    assert_eq!(by_date.len() as i64, n("SELECT count(*) FROM markers"));
    let (x, y) = (by_date.iter().position(|i| *i == 901).unwrap(), by_date.iter().position(|i| *i == 900).unwrap());
    assert_eq!(y, x + 1, "one scene's moments together, by time");
    let shuffled = ask(&one, json!({"sort": "random", "seed": 4, "limit": 500})).await;
    assert_eq!(ids(&shuffled), ids(&ask(&one, json!({"sort": "random", "seed": 4, "limit": 500})).await));
    assert_eq!(one.ask("POST", "/moments/query", Some(json!({"sort": "duration"}))).await.status, StatusCode::BAD_REQUEST);
    let f = one.ask("POST", "/moments/facets", Some(json!({"filter": {"field": "tags", "op": "any", "value": [8]}}))).await.json();
    assert_eq!((&f["total"], &f["tags"][0]["count"], f["studios"].as_array().unwrap().len() <= 1), (&json!(1), &json!(1), true), "{f}");
    // Pictures and clips: none yet, then one of Alcova's own.
    assert_eq!(one.ask("GET", "/moments/900/picture", None).await.status, StatusCode::NOT_FOUND);
    let lacks = a.db.read(|c| crate::moments::lacking(&a, c, 2, "0123456789abcdef")).unwrap();
    assert_eq!((lacks.len(), lacks[1].at, lacks[1].clip.is_some()), (2, 30.5, true));
    let clip = lacks[1].clip.as_ref().unwrap();
    let made = lacks[1].picture.as_ref().unwrap();
    std::fs::create_dir_all(made.parent().unwrap()).unwrap();
    std::fs::write(made, "a picture").unwrap();
    assert_eq!(one.ask("GET", "/moments/900/picture", None).await.status, StatusCode::OK);
    // Asked at a width, a picture that can't be read is sent as it is, and one that can is made small, then again when it is made anew.
    assert_eq!(one.ask("GET", "/moments/900/picture?w=480", None).await.body, b"a picture");
    assert_eq!(one.ask("GET", "/moments/900/picture?w=500", None).await.status, StatusCode::BAD_REQUEST);
    image::DynamicImage::new_rgb8(1920, 1080).save_with_format(made, image::ImageFormat::Jpeg).unwrap();
    let small = one.ask("GET", "/moments/900/picture?w=480", None).await.body;
    assert_eq!((&small[..4], &small[8..12]), (&b"RIFF"[..], &b"WEBP"[..]));
    assert_eq!(image::load_from_memory(&small).unwrap().width(), 480);
    std::thread::sleep(std::time::Duration::from_millis(20));
    image::DynamicImage::new_rgb8(800, 450).save_with_format(made, image::ImageFormat::Jpeg).unwrap();
    assert_eq!(image::load_from_memory(&one.ask("GET", "/moments/900/picture?w=960", None).await.body).unwrap().width(), 800, "never larger");
    assert_eq!(image::load_from_memory(&one.ask("GET", "/moments/900/picture?w=480", None).await.body).unwrap().width(), 480);
    // Made ahead by the background work: a new picture lacks the card sizes until they are made, then the scene lacks nothing.
    std::thread::sleep(std::time::Duration::from_millis(20));
    image::DynamicImage::new_rgb8(1280, 720).save_with_format(made, image::ImageFormat::Jpeg).unwrap();
    let scene = a.db.read(|c| Ok(c.query_row("SELECT scene_id FROM markers WHERE id=900", [], |r| r.get::<_, i64>(0))?)).unwrap();
    let lacks = || a.db.read(|c| crate::moments::without_card_sizes(&a, c, scene, "0123456789abcdef")).unwrap();
    assert_eq!(lacks(), vec![made.clone()]);
    // At start such a scene gets a job for only that, whatever else it lacks.
    assert!(crate::work::make_moment_cards(&a).unwrap() >= 1);
    let only = |c: &rusqlite::Connection| Ok(c.query_row("SELECT count(*) FROM jobs WHERE kind='pictures' AND item=?1 AND options='{\"only\":\"cards\"}' AND state='waiting'", [scene], |r| r.get::<_, i64>(0))?);
    assert_eq!(a.db.read(only).unwrap(), 1);
    crate::work::make_moment_cards(&a).unwrap();
    assert_eq!(a.db.read(only).unwrap(), 1, "asked twice, still one");
    a.db.write(|c| { c.execute("DELETE FROM jobs WHERE options='{\"only\":\"cards\"}'", [])?; Ok(()) }).unwrap();
    assert!(crate::pictures::make_card_sizes(&a, made).unwrap());
    assert!(lacks().is_empty());
    assert!(!crate::pictures::make_card_sizes(&a, made).unwrap(), "made once");
    std::fs::write(made, "a picture").unwrap();
    assert_eq!(a.db.read(|c| crate::moments::lacking(&a, c, 2, "0123456789abcdef")).unwrap()[1].picture, None);

    std::fs::write(clip, "a clip").unwrap();
    assert_eq!(crate::moments::files(&a, "0123456789abcdef", 30.6), (None, None));
    let hidden = n("SELECT min(id) FROM markers WHERE scene_id%5=0");
    assert_eq!(two.ask("GET", &format!("/moments/{hidden}/clip"), None).await.status, StatusCode::NOT_FOUND);

    // Its clip stops where a moment does. A longer one is cut, unless all of it is wanted, and its clip is made again with another end.
    let long = |t: f64| a.db.read(|c| crate::moments::lacking(&a, c, 7, "00000000000000aa")).unwrap().iter().find(|m| m.at == t).map(|m| (m.seconds, m.clip.clone()));
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM markers WHERE scene_id=7; UPDATE files SET duration=600 WHERE id=(SELECT file_id FROM scenes WHERE id=7);
        INSERT OR REPLACE INTO fingerprints SELECT file_id,'oshash','00000000000000aa' FROM scenes WHERE id=7;
        INSERT INTO markers(scene_id,seconds,end_seconds,created_at) VALUES(7,1,NULL,0),(7,2,6,0),(7,3,103,0),(7,4,2,0),(7,5,6,0),(7,5,9,0)")?)).unwrap();
    a.index.load(&a.db).unwrap();
    let all = || [1.0, 2.0, 3.0, 4.0, 5.0].map(|t| long(t).unwrap().0);
    assert_eq!(all(), [10.0, 4.0, 10.0, 10.0, 4.0]);
    one.ask("PATCH", "/settings", Some(json!({"moment_seconds": 3}))).await;
    assert_eq!(all(), [3.0; 5]);
    one.ask("PATCH", "/settings", Some(json!({"whole_moments": true}))).await;
    assert_eq!(all(), [3.0, 4.0, 100.0, 3.0, 4.0]);
    let clip = long(2.0).unwrap().1.unwrap();
    std::fs::create_dir_all(clip.parent().unwrap()).unwrap();
    std::fs::write(&clip, "a clip").unwrap();
    let id = n("SELECT id FROM markers WHERE scene_id=7 AND seconds=2");
    let edit = async |b: Value| assert_eq!(one.ask("PUT", &format!("/moments/{id}"), Some(b)).await.status, 200);
    edit(json!({"seconds": 2, "end": 6, "title": "Named"})).await;
    assert!(clip.exists(), "only its name changed");
    edit(json!({"seconds": 2, "end": 8})).await;
    assert!(!clip.exists() && long(2.0).unwrap().0 == 6.0);
    assert_eq!(one.ask("PATCH", "/settings", Some(json!({"moment_seconds": 301}))).await.status, 400);
    a.db.write(|c| Ok(c.execute("DELETE FROM markers WHERE scene_id=7", [])?)).unwrap();
    a.index.load(&a.db).unwrap();

    // Added, changed, found by its own length and place, removed and put back.
    a.db.write(|c| Ok(c.execute("UPDATE files SET duration=600 WHERE id=(SELECT file_id FROM scenes WHERE id=2)", [])?)).unwrap();
    let new = async |b: Value| one.ask("POST", "/moments", Some(b)).await;
    assert_eq!(two.ask("POST", "/moments", Some(json!({"scene": 2, "seconds": 3}))).await.status, StatusCode::FORBIDDEN);
    assert_eq!(new(json!({"scene": 5, "seconds": 3})).await.status, StatusCode::CREATED, "one's own library");
    for (b, f) in [(json!({"scene": 2, "seconds": -1}), "seconds"), (json!({"scene": 2, "seconds": 9, "end": 8}), "end"), (json!({"scene": 2, "seconds": 9, "end": 900}), "end"), (json!({"scene": 2, "seconds": 1, "title": "x".repeat(201)}), "title"), (json!({"seconds": 1}), "scene")] {
        assert_eq!(two.ask("POST", "/moments", Some(b.clone())).await.status, StatusCode::FORBIDDEN);
        assert_eq!(new(b).await.json()["error"]["field"], f);
    }
    assert_eq!(new(json!({"scene": 2, "seconds": 1, "tags": [99]})).await.json()["error"]["field"], "tags", "no such tag");
    let made = new(json!({"scene": 2, "seconds": 40, "end": 52.5, "title": " Long jump ", "tags": [5, 6, 5]})).await.json();
    let id = made["moment"]["id"].as_i64().unwrap_or_else(|| panic!("{made}"));
    assert_eq!((&made["saved"]["title"], &made["saved"]["tags"], &made["moment"]["title"]), (&json!("Long jump"), &json!([5, 6]), &json!("Long jump")), "{made}");
    assert_eq!(n("SELECT count(*) FROM jobs WHERE kind='pictures' AND item=2"), 1, "its picture is made");
    let long = |from: f64| json!({"filter": {"field": "moment.length", "op": "gte", "value": from}});
    assert_eq!(ids(&ask(&one, long(10.0)).await), vec![id]);
    assert_eq!(ask(&one, json!({"filter": {"field": "moment.length", "op": "is_null"}})).await["total"], n("SELECT count(*) FROM markers WHERE end_seconds IS NULL"));
    assert_eq!(ask(&one, json!({"filter": {"field": "moment.seconds", "op": "between", "value": [39, 41]}})).await["total"], n("SELECT count(*) FROM markers WHERE seconds BETWEEN 39 AND 41"));
    assert_eq!(ids(&ask(&one, json!({"filter": {"field": "moment.title", "op": "contains", "value": "JUMP"}})).await), vec![id]);
    assert_eq!(ask(&one, json!({"filter": {"field": "moment.title", "op": "is_null"}})).await["total"], n("SELECT count(*) FROM markers WHERE coalesce(title,'')=''"));
    assert_eq!(ask(&one, json!({"filter": {"all": [{"field": "moment.created_at", "op": "gt", "value": 100}, {"field": "tags", "op": "any", "value": [6]}]}})).await["total"], 1);
    // The tags of the scene are another matter than the moment's own, counted apart, and follow a change of the scene.
    let inside = |tag: i64| json!({"filter": {"all": [{"field": "id", "op": "any", "value": [2]}, {"field": "scene.tags", "op": "any", "value": [tag]}]}});
    let of_scene = n("SELECT count(*) FROM markers WHERE scene_id=2");
    assert_eq!(one.ask("PATCH", "/scenes/2", Some(json!({"tags": [7]}))).await.status, StatusCode::OK);
    assert_eq!((ask(&one, inside(7)).await["total"].as_i64(), ask(&one, inside(6)).await["total"].as_i64()), (Some(of_scene), Some(0)));
    let counts = one.ask("POST", "/moments/facets", Some(inside(7))).await.json();
    assert_eq!((&counts["scene_tags"][0]["id"], counts["scene_tags"][0]["count"].as_i64(), counts["tags"].as_array().unwrap().iter().find(|t| t["id"] == 7).and_then(|t| t["count"].as_i64())), (&json!(7), Some(of_scene), Some(1)), "{counts}");
    assert_eq!(one.ask("PATCH", "/scenes/2", Some(json!({"tags": [6]}))).await.status, StatusCode::OK);
    assert_eq!((ask(&one, inside(7)).await["total"].as_i64(), ask(&one, inside(6)).await["total"].as_i64()), (Some(0), Some(of_scene)));
    assert_eq!(one.ask("POST", "/scenes/query", Some(json!({"filter": {"field": "scene.tags", "op": "any", "value": [6]}}))).await.status, StatusCode::BAD_REQUEST);
    for bad in [json!({"field": "moment.nothing", "op": "eq", "value": 1}), json!({"field": "moment.length", "op": "eq", "value": "x"}), json!({"field": "moment.length", "op": "near", "value": 1}), json!({"field": "moment.title", "op": "eq", "value": "x"}), json!({"field": "moment.seconds", "op": "between", "value": [1]})] {
        assert_eq!(one.ask("POST", "/moments/query", Some(json!({"filter": bad}))).await.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    let changed = one.ask("PUT", &format!("/moments/{id}"), Some(json!({"seconds": 42, "end": null, "title": "", "tags": [6]}))).await.json();
    assert_eq!((&changed["moment"]["title"], &changed["moment"]["end"], &changed["saved"]["tags"]), (&json!("tag6"), &Value::Null, &json!([6])), "{changed}");
    assert_eq!(ask(&one, long(10.0)).await["total"], 0);
    assert_eq!(one.ask("PUT", &format!("/moments/{id}"), Some(json!({"scene": 3, "seconds": 1}))).await.json()["error"]["field"], "scene");
    assert_eq!(two.ask("GET", &format!("/moments/{id}"), None).await.json()["saved"]["seconds"], json!(42.0));
    let was = one.ask("DELETE", &format!("/moments/{id}"), None).await.json();
    assert_eq!((one.ask("GET", &format!("/moments/{id}"), None).await.status, ask(&one, json!({"q": "tag6"})).await["total"].as_i64()), (StatusCode::NOT_FOUND, Some(n("SELECT count(*) FROM markers WHERE id IN (SELECT marker_id FROM marker_tags WHERE tag_id=6) OR tag_id=6"))));
    let back = new(was).await.json();
    assert_eq!((&back["saved"]["seconds"], &back["moment"]["scene"]["id"]), (&json!(42.0), &json!(2)), "put back");
    assert_eq!(one.ask("GET", "/scenes/2", None).await.json()["moments_list"].as_array().unwrap().len() as i64, n("SELECT count(*) FROM markers WHERE scene_id=2"));
}

/// Stash's files that this program may not read count as missing, in the list made at start and when asked one by one.
#[cfg(unix)]
#[test]
fn stash_files_it_may_not_read_are_missing() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    drop(library(t.path(), 5));
    let g = t.path().join("generated");
    let a = App::open(t.path(), serve::Config { stash_generated: Some(g.clone()), ..Default::default() }, false).unwrap();
    let d = g.join("markers/0123456789abcdef");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::create_dir_all(g.join("screenshots")).unwrap();
    for (f, mode) in [("30.jpg", 0o644), ("30.mp4", 0o000), ("40.mp4", 0o600)] { std::fs::write(d.join(f), "x").unwrap(); std::fs::set_permissions(d.join(f), std::fs::Permissions::from_mode(mode)).unwrap(); }
    std::fs::write(g.join("screenshots/0123456789abcdef.mp4"), "x").unwrap();
    let root = unsafe { libc::geteuid() } == 0;
    assert_eq!(crate::moments::files(&a, "0123456789abcdef", 30.2), (None, None));
    let ask = || (crate::moments::files(&a, "0123456789abcdef", 30.0), crate::moments::files(&a, "0123456789abcdef", 40.0).1.is_some());
    let check = || { let ((p, k), own) = ask(); assert_eq!((p.is_some(), k.is_some() || root, own), (true, root, true)); };
    check();
    crate::scenes::list_made(&a);
    assert!(a.made().contains_key("markers/0123456789abcdef/30.jpg"));
    assert_eq!(a.made().contains_key("markers/0123456789abcdef/30.mp4"), root);
    check();
    assert!(crate::scenes::preview_file(&a, "0123456789abcdef").is_some());
}

/// Performers by the scenes they are in: one scene has to fit all of it, and only scenes the person sees count.
#[tokio::test(flavor = "multi_thread")]
async fn performers_in_scenes_that_fit() {
    let dir = tempfile::tempdir().unwrap();
    let a = library(dir.path(), 60);
    // Person 1 is in a scene of studio 2 and in another with tag 9, person 2 in one with both. Person 3 is only in a hidden one.
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM scene_performers; DELETE FROM scene_tags; UPDATE scenes SET studio_id=NULL; UPDATE scenes SET studio_id=2 WHERE id IN (1,3,5); UPDATE scenes SET studio_id=7 WHERE id=4;
        INSERT INTO scene_tags VALUES(2,9),(3,9),(5,9); INSERT INTO scene_performers VALUES(1,1),(2,1),(3,2),(5,3),(4,4)")?)).unwrap();
    a.index.load(&a.db).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let studio = json!({"field": "studio", "op": "any", "value": [2]}); let tag = json!({"field": "tags", "op": "any", "value": [9]});
    let of = |v: Value| { let mut i: Vec<i64> = v["items"].as_array().unwrap().iter().map(|p| p["id"].as_i64().unwrap()).collect(); i.sort(); assert_eq!(v["total"], i.len()); i };
    for (filter, first, second) in [(studio.clone(), vec![1, 2, 3], vec![1, 2]), (tag.clone(), vec![1, 2, 3], vec![1, 2]), (json!({"all": [studio, tag]}), vec![2, 3], vec![2]),
        // A studio below it counts if asked, as among scenes.
        (json!({"field": "studio", "op": "any", "value": [2], "children": true}), vec![1, 2, 3, 4], vec![1, 2, 4])] {
        let ask = json!({"in_scenes": filter, "limit": 500});
        assert_eq!((of(one.ask("POST", "/performers/query", Some(ask.clone())).await.json()), of(two.ask("POST", "/performers/query", Some(ask)).await.json())), (first, second), "{filter}");
    }
    // Together with the rest, and in a saved filter. One that makes no sense is refused in both.
    assert_eq!(of(one.ask("POST", "/performers/query", Some(json!({"in_scenes": {"field": "tags", "op": "any", "value": [9]}, "q": "person2"}))).await.json()), vec![2]);
    let bad = json!({"in_scenes": {"field": "shoes", "op": "eq", "value": 1}});
    assert_eq!(one.ask("POST", "/performers/query", Some(bad.clone())).await.status, 400);
    let save = |q: &Value| json!({"page": "performers", "name": "By scenes", "query": q});
    assert_eq!(one.ask("POST", "/me/filters", Some(save(&bad))).await.status, 400);
    assert_eq!(one.ask("POST", "/me/filters", Some(save(&json!({"in_scenes": {"field": "studio", "op": "any", "value": [2]}})))).await.status, 201);
}

#[tokio::test]
async fn picture_sizes_filter_and_order_scene_covers_and_performer_photos() {
    let dir = tempfile::tempdir().unwrap();
    let a = library(dir.path(), 6);
    let hashes: Vec<_> = [(480, 270), (720, 1280), (1920, 1080), (0, 0)].into_iter().enumerate().map(|(i, (w, h))| {
        let hash = format!("{:032x}", i + 1);
        let path = crate::stash::picture(&dir.path().join("pictures"), &hash);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        if w == 0 { std::fs::write(path, "unreadable").unwrap(); }
        else { image::RgbImage::new(w, h).save_with_format(path, image::ImageFormat::Jpeg).unwrap(); }
        hash
    }).collect();
    a.db.write(|c| {
        c.execute("DELETE FROM scene_performers", [])?;
        for (i, h) in hashes.iter().enumerate() {
            let id = (i + 1) as i64;
            c.execute("INSERT INTO pictures(hash) VALUES(?1)", [h])?;
            c.execute("UPDATE scenes SET cover=?2 WHERE id=?1", params![id, h])?;
            c.execute("UPDATE performers SET picture=?2 WHERE id=?1", params![id, h])?;
            c.execute("INSERT INTO scene_performers VALUES(?1,?1)", [id])?;
        }
        c.execute_batch("UPDATE scenes SET cover=(SELECT picture FROM performers WHERE id=1) WHERE id=5;
            UPDATE performers SET picture=(SELECT picture FROM performers WHERE id=1) WHERE id=11;
            INSERT INTO scene_performers VALUES(5,11);
            UPDATE scenes SET cover=NULL WHERE id=6;
            INSERT INTO scene_performers VALUES(6,6);
            INSERT OR IGNORE INTO markers(id,scene_id,seconds,tag_id,created_at) VALUES(10,1,1,1,0);")?;
        Ok(())
    }).unwrap();
    a.names_changed().unwrap();
    let two = Client::signed_in(&a, "Two").await;
    let ids = |page: Value| page["items"].as_array().unwrap().iter().map(|p| p["id"].as_i64().unwrap()).collect::<Vec<_>>();
    let small = json!({"field": "cover_size", "op": "lte", "value": 700});
    let scenes = |filter: Value| json!({"filter": filter, "sort": "cover_size", "desc": false});
    assert!(ids(two.ask("POST", "/scenes/query", Some(scenes(small.clone()))).await.json()).is_empty());
    assert_eq!(crate::pictures::fill_sizes(&a).unwrap(), 3);
    assert_eq!(crate::pictures::unmeasured(&a).unwrap(), 0);
    assert_eq!(crate::pictures::fill_sizes(&a).unwrap(), 0);
    for (filter, pred) in [
        (small.clone(), "size<=700"),
        (json!({"not": small}), "NOT coalesce(size<=700,0)"),
        (json!({"field": "cover_size", "op": "is_unknown"}), "cover IS NOT NULL AND size IS NULL"),
        (json!({"field": "cover_size", "op": "is_missing"}), "cover IS NULL"),
    ] {
        let want = a.db.read(|c| Ok(c.prepare(&format!("SELECT id FROM (
            SELECT s.id,s.cover,(SELECT CASE WHEN min(width,height)>0 THEN max(height,width) END
            FROM pictures WHERE hash=s.cover) AS size FROM scenes s WHERE id<>5
        ) WHERE {pred} ORDER BY size IS NULL,size,id"))?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?)).unwrap();
        let body = scenes(filter);
        let got = ids(two.ask("POST", "/scenes/query", Some(body.clone())).await.json());
        assert_eq!(got, want, "{body}");
    }
    assert_eq!(ids(two.ask("POST", "/moments/query", Some(scenes(small.clone()))).await.json()), [10]);

    let me = a.db.read(|c| crate::auth::person(c, 2, crate::auth::Scope::Read, None)).unwrap().unwrap();
    for (mut body, pred) in [
        (json!({"photo_size": {"to": 700}}), "size<=700"),
        (json!({"photo_size": {"from": 700, "to": 1500}}), "size BETWEEN 700 AND 1500"),
        (json!({"photo_size": {"from": 1280}}), "size>=1280"),
        (json!({"photo_size_unknown": true}), "picture IS NOT NULL AND size IS NULL"),
        (json!({"photo": false}), "picture IS NULL"),
    ] {
        body["sort"] = json!("photo_size");
        body["desc"] = json!(false);
        let want = a.db.read(|c| Ok(c.prepare(&format!("SELECT id FROM (
            SELECT p.id,p.picture,(SELECT CASE WHEN min(width,height)>0 THEN max(height,width) END
            FROM pictures WHERE hash=p.picture) AS size FROM performers p
            WHERE EXISTS (SELECT 1 FROM scene_performers sp WHERE sp.performer_id=p.id AND sp.scene_id<>5)
        ) WHERE {pred} ORDER BY size IS NULL,size,id"))?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?)).unwrap();
        assert_eq!(ids(two.ask("POST", "/performers/query", Some(body.clone())).await.json()), want, "{body}");
        assert_eq!(crate::performers::every(&a, &me, serde_json::from_value(body.clone()).unwrap()).unwrap(), want);
        let saved = json!({"page": "performers", "name": pred, "query": body});
        assert_eq!(two.ask("POST", "/me/filters", Some(saved)).await.status, StatusCode::CREATED);
    }
    assert_eq!(two.ask("POST", "/me/filters", Some(json!({"page": "scenes", "name": "Small covers", "query": scenes(small.clone())}))).await.status, StatusCode::CREATED);
    a.db.write(|c| Ok(c.execute("UPDATE scenes SET cover=?1 WHERE id=1", [&hashes[2]])?)).unwrap();
    a.library_changed(&[1]).unwrap();
    assert!(ids(two.ask("POST", "/scenes/query", Some(scenes(small))).await.json()).is_empty());
}

/// Performers who lack something, compared with plain SQL, for someone who sees everything and someone who doesn't.
#[tokio::test(flavor = "multi_thread")]
async fn performers_who_lack_something() {
    let dir = tempfile::tempdir().unwrap();
    let a = library(dir.path(), 60);
    a.db.write(|c| Ok(c.execute_batch("UPDATE performers SET picture=(SELECT picture FROM performers WHERE id=11) WHERE id IN (1,4,6);
        INSERT INTO external_ids(kind,item,service,id,updated_at) VALUES('performer',1,'https://db.example/graphql','x',0),('performer',4,'https://db.example/graphql','y',0),('performer',11,'https://db.example/graphql','z',0),('scene',2,'https://db.example/graphql','s',0);")?)).unwrap();
    a.names_changed().unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let ids = |v: &Value| { let mut i: Vec<i64> = v["items"].as_array().unwrap().iter().map(|p| p["id"].as_i64().unwrap()).collect(); i.sort(); i };
    let sql = [("photo", "picture IS NULL"), ("birthdate", "birthdate IS NULL"), ("database", "NOT EXISTS(SELECT 1 FROM external_ids e WHERE e.kind='performer' AND e.item=performers.id)")];
    for who in [&one, &two] {
        let everyone = ids(&who.ask("POST", "/performers/query", Some(json!({"limit": 500}))).await.json());
        assert_eq!(everyone.contains(&11), std::ptr::eq(who, &one), "only One sees who is only in the hidden library");
        for pick in 1..8usize {
            let some: Vec<_> = sql.iter().enumerate().filter(|(i, _)| pick & (1 << i) != 0).map(|(_, s)| *s).collect();
            let want: Vec<i64> = a.db.read(|c| Ok(c.prepare(&format!("SELECT id FROM performers WHERE {} ORDER BY id", some.iter().map(|s| s.1).collect::<Vec<_>>().join(" OR ")))?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?)).unwrap().into_iter().filter(|i| everyone.contains(i)).collect();
            let lacking: Vec<_> = some.iter().map(|s| s.0).collect();
            let got = who.ask("POST", "/performers/query", Some(json!({"missing": lacking, "limit": 500}))).await.json();
            assert_eq!((ids(&got), &got["total"]), (want.clone(), &json!(want.len())), "{lacking:?}");
            // Finding details for all of them takes the same ones as the list.
            let person = if std::ptr::eq(who, &one) { 1 } else { 2 };
            let me = a.db.read(|c| crate::auth::person(c, person, crate::auth::Scope::Read, None)).unwrap().unwrap();
            let mut all = crate::performers::every(&a, &me, serde_json::from_value(json!({"missing": lacking, "limit": 1, "offset": 1})).unwrap()).unwrap(); all.sort();
            assert_eq!(all, want, "{lacking:?}");
        }
    }
    // None chosen is everyone, it goes together with the rest, and something unknown is refused, also in a saved filter.
    assert_eq!(one.ask("POST", "/performers/query", Some(json!({"missing": []}))).await.json()["total"], 11);
    assert_eq!(ids(&one.ask("POST", "/performers/query", Some(json!({"missing": ["birthdate"], "photo": true}))).await.json()), vec![4]);
    assert_eq!(one.ask("POST", "/performers/query", Some(json!({"missing": ["shoes"]}))).await.status, 422);
    let saved = |m: &str| json!({"page": "performers", "name": m, "query": {"missing": [m]}});
    assert_eq!((one.ask("POST", "/me/filters", Some(saved("photo"))).await.status, one.ask("POST", "/me/filters", Some(saved("shoes"))).await.status), (StatusCode::CREATED, StatusCode::BAD_REQUEST));
    // Filled in, they leave the list.
    assert_eq!(one.ask("PATCH", "/performers/4", Some(json!({"birthdate": "1991"}))).await.status, 200);
    assert!(!ids(&one.ask("POST", "/performers/query", Some(json!({"missing": ["birthdate"], "limit": 500}))).await.json()).contains(&4));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tag_that_cant_be_seen_is_nowhere_in_the_tree() {
    let dir = tempfile::tempdir().unwrap();
    let a = library(dir.path(), 60);
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO tag_parents VALUES(4,11);")?)).unwrap();
    a.names_changed().unwrap();
    for (name, sees) in [("One", true), ("Two", false)] {
        let v = Client::signed_in(&a, name).await.ask("GET", "/tags", None).await.json();
        let has = |t: &Value, k: &str| t[k].as_array().unwrap().contains(&json!(11));
        let tags = v["tags"].as_array().unwrap();
        assert_eq!((tags.iter().any(|t| t["id"] == 11), tags.iter().any(|t| has(t, "children"))), (sees, sees), "{name}");
    }
}

/// How often tags are used, and which studios have what, against plain SQL, for who sees everything and who doesn't.
#[tokio::test(flavor = "multi_thread")]
async fn tags_and_studios_count_what_one_can_see() {
    let dir = tempfile::tempdir().unwrap();
    let a = library(dir.path(), 60);
    a.db.write(|c| Ok(c.execute_batch("INSERT OR IGNORE INTO performer_tags SELECT p.id,t.id FROM performers p JOIN tags t ON t.id%4=p.id%4;
        INSERT INTO markers(scene_id,seconds,tag_id,created_at) SELECT id,1,1+id%5,0 FROM scenes; INSERT INTO markers(scene_id,seconds,title,created_at) SELECT id,2,'No first tag',0 FROM scenes WHERE id%3=0;
        INSERT OR IGNORE INTO marker_tags SELECT id,3 FROM markers; UPDATE scenes SET date='2020-01-'||printf('%02d',1+id%28)")?)).unwrap();
    a.names_changed().unwrap();
    for name in ["One", "Two"] {
        let who = Client::signed_in(&a, name).await;
        let ids: Vec<String> = who.ask("POST", "/scenes/query", Some(json!({"limit": 500}))).await.json()["items"].as_array().unwrap().iter().map(|s| s["id"].to_string()).collect();
        let seen = format!("({})", ids.join(","));
        assert_eq!(ids.len() < 60, name == "Two");
        let (tags, studios) = (who.ask("GET", "/tags", None).await.json(), who.ask("GET", "/studios", None).await.json());
        let count = |sql: &str, id: &Value| a.db.read(|c| Ok(c.query_row(&sql.replace("SEEN", &seen), [id.as_i64()], |r| r.get::<_, i64>(0))?)).unwrap();
        assert!(tags["tags"].as_array().unwrap().iter().any(|t| t["moments"] != 0 && t["performers"] != 0));
        for t in tags["tags"].as_array().unwrap() {
            let id = &t["id"];
            assert_eq!((&t["moments"], &t["performers"], &t["scenes"]), (
                &json!(count("SELECT count(*) FROM markers m WHERE scene_id IN SEEN AND (tag_id=?1 OR EXISTS(SELECT 1 FROM marker_tags WHERE marker_id=m.id AND tag_id=?1))", id)),
                &json!(count(if name == "One" { "SELECT count(*) FROM performer_tags WHERE tag_id=?1" } else { "SELECT count(*) FROM performer_tags t WHERE tag_id=?1 AND EXISTS(SELECT 1 FROM scene_performers p WHERE p.performer_id=t.performer_id AND p.scene_id IN SEEN)" }, id)),
                &json!(count("SELECT count(*) FROM scene_tags WHERE tag_id=?1 AND scene_id IN SEEN", id))), "{name} {t}");
        }
        for s in studios.as_array().unwrap() {
            assert_eq!(s["own"], count("SELECT count(*) FROM scenes WHERE studio_id=?1 AND id IN SEEN", &s["id"]), "{name} {s}");
            if s["below"] == 0 {
                let newest: Vec<String> = a.db.read(|c| Ok(c.prepare(&format!("SELECT s.cover FROM scenes s WHERE s.studio_id=?1 AND s.cover IS NOT NULL AND s.id IN {seen} ORDER BY s.date DESC,s.id DESC LIMIT 3"))?.query_map([s["id"].as_i64()], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)).unwrap();
                assert_eq!(s["covers"], json!(newest), "{name} {s}");
            }
        }
    }
}

/// Gaps in scenes, before and after someone fills them, merges tags and puts it all back.
#[tokio::test(flavor = "multi_thread")]
async fn gaps_in_scenes_follow_every_change() {
    let dir = tempfile::tempdir().unwrap();
    let a = library(dir.path(), 8);
    a.db.write(|c| Ok(c.execute_batch("UPDATE scenes SET organized=id IN (1,2,3),date='2020-01-02',production_date=NULL,code=NULL,director=NULL; UPDATE scenes SET director='Ada Fern',production_date='2019' WHERE id=1; UPDATE scenes SET director='  ',code='X-1' WHERE id=2;
        DELETE FROM scene_performers; INSERT INTO scene_performers VALUES(1,1),(1,2),(2,1); DELETE FROM scene_tags; INSERT INTO scene_tags VALUES(1,4),(1,5),(1,6),(2,4),(2,5),(3,6);")?)).unwrap();
    a.names_changed().unwrap(); a.index.load(&a.db).unwrap();
    let one = Client::signed_in(&a, "One").await;
    let ask = async |f: Value| { let r = one.ask("POST", "/scenes/query", Some(json!({"filter": f}))).await.json(); let mut i: Vec<i64> = r["items"].as_array().unwrap_or_else(|| panic!("{r}")).iter().map(|x| x["id"].as_i64().unwrap()).collect(); i.sort(); i };
    let is = |f: &str, op: &str, v: Value| json!({"field": f, "op": op, "value": v});
    let done = |f: Value| json!({"all": [is("organized", "eq", json!(true)), f]});
    // Blank is nothing, and nobody is a number.
    assert_eq!((ask(done(is("director", "is_null", Value::Null))).await, ask(done(is("performer_count", "eq", json!(0)))).await, ask(done(is("code", "is_null", Value::Null))).await), (vec![2, 3], vec![3], vec![1, 3]));
    // The two dates are apart, and a year alone counts as its start.
    assert_eq!((ask(is("production_date", "lt", json!("2019-01-01"))).await, ask(is("date", "lt", json!("2020-01-01"))).await, ask(is("production_date", "gte", json!("2020"))).await), (vec![1], vec![], vec![]));
    // Tags 5 and 6 are below 4: what a scene gets from there isn't counted.
    let few = is("tag_count", "lte", json!(1));
    assert_eq!((ask(done(few.clone())).await, ask(is("tag_count", "eq", json!(3))).await), (vec![3], vec![1]));
    let edit = one.ask("PATCH", "/scenes/2", Some(json!({"director": "Bo Reed", "code": ""}))).await; assert_eq!(edit.status, 200);
    assert_eq!((ask(done(is("director", "is_null", Value::Null))).await, ask(is("director", "eq", json!("bo reed"))).await, ask(done(is("code", "is_null", Value::Null))).await), (vec![3], vec![2], vec![1, 2, 3]));
    let merge = one.ask("POST", "/tags/merge", Some(json!({"into": 4, "tags": [5]}))).await; assert_eq!(merge.status, 200, "{}", merge.json());
    assert_eq!((ask(done(few.clone())).await, ask(is("tag_count", "eq", json!(2))).await), (vec![2, 3], vec![1]));
    for run in [merge.json()["run"].clone(), edit.json()["run"].clone()] { assert!(one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status.is_success(), "{run}"); }
    assert_eq!((ask(done(few)).await, ask(is("tag_count", "eq", json!(3))).await, ask(is("code", "eq", json!("x-1"))).await), (vec![3], vec![1], vec![2]));
}

/// What is nearly the same, and what looks like nothing, stay apart. A rescan is followed.
#[tokio::test(flavor = "multi_thread")]
async fn facts_about_the_file_that_plays() {
    let dir = tempfile::tempdir().unwrap();
    let a = library(dir.path(), 8);
    a.db.write(|c| Ok(c.execute_batch("UPDATE files SET video_codec=NULL,audio_codec=NULL,frame_rate=NULL,bit_rate=NULL,width=NULL,container=NULL;
        UPDATE files SET video_codec='h264',audio_codec='aac',container='mp4',width=1920,frame_rate=24000.0/1001,bit_rate=5000000 WHERE id=1; UPDATE files SET video_codec='h264',audio_codec='',container='matroska',width=1920,frame_rate=24,bit_rate=0 WHERE id=2;
        UPDATE files SET video_codec='av1',container='webm',width=0,frame_rate=23.98 WHERE id=3;")?)).unwrap();
    a.index.load(&a.db).unwrap();
    let one = Client::signed_in(&a, "One").await;
    let ask = async |f: Value| { let r = one.ask("POST", "/scenes/query", Some(json!({"filter": f, "sort": "id"}))).await.json(); let mut i: Vec<i64> = r["items"].as_array().unwrap_or_else(|| panic!("{r}")).iter().map(|x| x["id"].as_i64().unwrap()).collect(); i.sort(); i };
    let is = |f: &str, op: &str, v: Value| json!({"field": f, "op": op, "value": v});
    // As the web app asks for "exactly 23.976" and "exactly 24".
    assert_eq!((ask(is("frame_rate", "between", json!([23.971, 23.981]))).await, ask(is("frame_rate", "between", json!([23.995, 24.005]))).await, ask(is("frame_rate", "eq", json!(24))).await), (vec![1, 3], vec![2], vec![2]));
    // Silent, not read, and something.
    assert_eq!((ask(is("audio_codec", "any", json!(["none"]))).await, ask(is("audio_codec", "is_null", Value::Null)).await, ask(is("audio_codec", "any", json!(["AAC"]))).await), (vec![2, 3], vec![4, 5, 6, 7, 8], vec![1]));
    // Zero is known.
    assert_eq!((ask(is("bit_rate", "eq", json!(0))).await, ask(is("bit_rate", "is_null", Value::Null)).await, ask(is("width", "lte", json!(0))).await), (vec![2], vec![3, 4, 5, 6, 7, 8], vec![3]));
    assert_eq!(ask(json!({"all": [is("container", "any", json!(["mp4", "webm"])), is("width", "gte", json!(1280))]})).await, vec![1]);
    a.db.write(|c| Ok(c.execute("UPDATE files SET audio_codec='opus',bit_rate=900,frame_rate=60 WHERE id=2", [])?)).unwrap();
    a.library_changed(&[2]).unwrap();
    assert_eq!((ask(is("audio_codec", "any", json!(["none"]))).await, ask(is("bit_rate", "eq", json!(0))).await, ask(is("frame_rate", "gt", json!(50))).await), (vec![3], vec![], vec![2]));
}

/// The file that plays decides, on scenes and moments, and only for who may see it.
#[tokio::test(flavor = "multi_thread")]
async fn the_codec_of_the_file_that_plays() {
    let dir = tempfile::tempdir().unwrap();
    let a = library(dir.path(), 20);
    a.db.write(|c| Ok(c.execute_batch("UPDATE files SET video_codec=NULL; UPDATE files SET video_codec='hevc' WHERE id=5; UPDATE files SET video_codec='av1' WHERE id=1;
        INSERT INTO files(id,folder_id,name,size,mtime_ns,added_at,video_codec) VALUES(900,1,'other.mkv',9,0,0,'VP9'); INSERT OR REPLACE INTO scene_files VALUES(900,1);")?)).unwrap();
    a.index.load(&a.db).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let is = |w: Value| json!({"filter": {"field": "video_codec", "op": "any", "value": w}, "limit": 50});
    async fn total(who: &Client<'_>, path: &str, q: Value) -> Value { let r = who.ask("POST", path, Some(q)).await; assert_eq!(r.status, 200, "{}", r.json()); r.json()["total"].clone() }
    let values = |v: Value| v["choices"]["video_codec"].clone();
    // Scene 5 is in the hidden library, and has a moment.
    assert_eq!((total(&one, "/scenes/query", is(json!(["HEVC"]))).await, total(&two, "/scenes/query", is(json!(["hevc"]))).await), (json!(1), json!(0)));
    assert!(total(&one, "/moments/query", is(json!(["hevc"]))).await.as_u64().unwrap() >= 1);
    assert_eq!(total(&two, "/moments/query", is(json!(["hevc"]))).await, 0);
    assert_eq!(values(one.ask("POST", "/scenes/facets", Some(json!({}))).await.json()), json!([{"value": "av1", "count": 1}, {"value": "hevc", "count": 1}]));
    for path in ["/scenes/facets", "/moments/facets"] { assert!(!values(two.ask("POST", path, Some(json!({}))).await.json()).to_string().contains("hevc"), "{path} says nothing of what is hidden"); }
    assert_eq!(total(&one, "/scenes/query", json!({"filter": {"field": "video_codec", "op": "is_null"}})).await, 18);
    // Another of its files plays from now on; the one that doesn't play never counted.
    assert_eq!(total(&one, "/scenes/query", is(json!(["vp9"]))).await, 0);
    a.db.write(|c| Ok(c.execute("UPDATE scenes SET file_id=900 WHERE id=1", [])?)).unwrap();
    a.library_changed(&[1]).unwrap();
    assert_eq!((total(&one, "/scenes/query", is(json!(["vp9"]))).await, total(&one, "/scenes/query", is(json!(["av1"]))).await), (json!(1), json!(0)));
    for bad in [json!([]), json!("hevc"), json!([1])] { assert_eq!(one.ask("POST", "/scenes/query", Some(is(bad))).await.status, 400); }
    assert_eq!(one.ask("POST", "/scenes/query", Some(json!({"filter": {"field": "video_codec", "op": "contains", "value": "h"}}))).await.status, 400);
}

#[tokio::test(flavor = "multi_thread")]
async fn folders_with_what_is_below_them() {
    let dir = tempfile::tempdir().unwrap();
    let a = library(dir.path(), 20);
    // 1 to 4 one below another, 6 beside them under a name that begins the same, the rest right in the library's folder.
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO folders VALUES(10,1,'films',NULL),(11,1,'films/new',NULL),(12,1,'films/new/a',NULL),(13,1,'films old',NULL),(14,1,'more/new',NULL);
        UPDATE files SET folder_id=10 WHERE id=1; UPDATE files SET folder_id=11 WHERE id IN (2,3); UPDATE files SET folder_id=12 WHERE id=4; UPDATE files SET folder_id=13 WHERE id=6; UPDATE files SET folder_id=14 WHERE id=7;")?)).unwrap();
    a.index.load(&a.db).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let find = async |who: &Client, filter: Value| { let mut v: Vec<i64> = who.ask("POST", "/scenes/query", Some(json!({"filter": filter, "limit": 500}))).await.json()["items"].as_array().unwrap().iter().map(|s| s["id"].as_i64().unwrap()).collect(); v.sort(); v };
    let within = |f: &[&str], children: bool| json!({"field": "folder", "op": "any", "value": f, "children": children});
    assert_eq!(find(&one, within(&["1/films"], true)).await, [1, 2, 3, 4]);
    assert_eq!(find(&one, within(&["1/films"], false)).await, [1]);
    assert_eq!(find(&one, within(&["1/films/new", "1/films old"], true)).await, [2, 3, 4, 6]);
    assert_eq!(find(&one, within(&["1"], true)).await.len(), 16);
    assert_eq!(find(&one, within(&["1"], false)).await.len(), 10);
    assert_eq!(find(&one, within(&["1/gone", "9"], true)).await, [0i64; 0]);
    assert_eq!(find(&one, json!({"field": "folder", "op": "is_null"})).await, [0i64; 0]);
    for bad in [json!([]), json!([1]), json!(["films"]), json!("1")] { assert_eq!(one.ask("POST", "/scenes/query", Some(json!({"filter": {"field": "folder", "op": "any", "value": bad}}))).await.status, StatusCode::BAD_REQUEST); }
    // Each counts what is below it, also one with nothing right in it.
    let list = one.ask("POST", "/scenes/folders", Some(json!({"limit": 500}))).await.json();
    let row = |l: &Value, id: &str| l.as_array().unwrap().iter().find(|f| f["id"] == id).cloned().unwrap_or_default();
    assert_eq!(row(&list, "1"), json!({"id": "1", "name": "a", "within": "", "count": 16}));
    assert_eq!(row(&list, "1/films"), json!({"id": "1/films", "name": "films", "within": "a", "count": 4}));
    assert_eq!(row(&list, "1/films/new"), json!({"id": "1/films/new", "name": "new", "within": "a/films", "count": 3}));
    assert_eq!(row(&list, "1/more")["count"], 1);
    assert_eq!(row(&list, "2/x"), json!({"id": "2/x", "name": "x", "within": "hidden", "count": 4}));
    for f in list.as_array().unwrap() { assert_eq!(find(&one, within(&[f["id"].as_str().unwrap()], true)).await.len() as u64, f["count"].as_u64().unwrap(), "{f}"); }
    assert!(!list.to_string().contains(dir.path().to_str().unwrap()), "not where it is on the server");
    // Someone who can't see a library doesn't hear of its folders, and can't find out by asking for one.
    for path in ["/scenes/folders", "/moments/folders"] { let l = two.ask("POST", path, Some(json!({"limit": 500}))).await.json(); assert!(!l.as_array().unwrap().is_empty()); assert!(l.as_array().unwrap().iter().all(|f| f["id"].as_str().unwrap().split('/').next() == Some("1")), "{l}"); }
    assert_eq!(find(&two, within(&["2"], true)).await, find(&two, within(&["3"], true)).await);
    assert_eq!(find(&two, json!({"not": within(&["2"], true)})).await.len(), 16);
    // Moments count by the folder of their scene, and a file that moves takes its scene along.
    let moments = one.ask("POST", "/moments/folders", Some(json!({"limit": 500}))).await.json();
    let n = one.ask("POST", "/moments/query", Some(json!({"filter": within(&["1"], true), "limit": 1}))).await.json()["total"].clone();
    assert_eq!(row(&moments, "1")["count"], n);
    a.db.write(|c| Ok(c.execute("UPDATE files SET folder_id=13 WHERE id=1", [])?)).unwrap();
    a.library_changed(&[1]).unwrap();
    assert_eq!((find(&one, within(&["1/films"], true)).await, find(&one, within(&["1/films old"], true)).await), (vec![2, 3, 4], vec![1, 6]));
}

/// The filter panel gets the start of the same lists that are answered whole elsewhere, for scenes and moments, whoever asks.
#[tokio::test]
async fn filter_lists_are_the_start_of_the_whole_lists() {
    let dir = tempfile::tempdir().unwrap();
    let a = library(dir.path(), 40);
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO folders VALUES(10,1,'films',NULL),(11,1,'films/new',NULL),(12,1,'Films/more',NULL),(13,1,'more/new',NULL),(14,1,'old/more/new',NULL),(15,1,'odd',NULL);
        UPDATE files SET folder_id=9+id WHERE id BETWEEN 1 AND 4; UPDATE files SET folder_id=14 WHERE id=6; UPDATE files SET folder_id=15 WHERE id=7;
        INSERT INTO collections(id,name,created_at,updated_at) VALUES(70,'Mixed',0,0); INSERT INTO collection_scenes(collection_id,scene_id,place) SELECT 70,id,id FROM scenes WHERE id<12; INSERT OR IGNORE INTO performer_tags SELECT id,1+id%3 FROM performers")?)).unwrap();
    a.names_changed().unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    const LISTS: [(&str, &str); 6] = [("tags", "tags"), ("performers", "performers"), ("performers.tags", "performer_tags"), ("studio", "studios"), ("collections", "collections"), ("scene.tags", "scene_tags")];
    for who in [&one, &two] { for of in ["scenes", "moments"] { for filter in [Value::Null, json!({"field": "id", "op": "any", "value": (1..15).collect::<Vec<_>>()})] {
        let ask = async |lists: Value| { let r = who.ask("POST", &format!("/{of}/filter-lists"), Some(json!({"filter": filter, "lists": lists}))).await; assert_eq!(r.status, 200, "{}", r.json()); r.json() };
        let whole = who.ask("POST", &format!("/{of}/facets"), Some(json!({"filter": filter, "limit": 500}))).await.json();
        let l = ask(LISTS.iter().map(|(l, _)| json!({"list": l, "limit": 100})).collect()).await;
        for (i, (_, k)) in LISTS.iter().enumerate() {
            // Scenes have no tags of the scene they are in: there it is the same as their tags.
            let all = whole.get(k).unwrap_or(&whole["tags"]);
            assert_eq!((&l[i]["items"], &l[i]["fits"], &l[i]["all"]), (all, &json!(all.as_array().unwrap().len()), &json!(all.as_array().unwrap().len())), "{of} {k} {filter}");
        }
        let folders = who.ask("POST", &format!("/{of}/folders"), Some(json!({"filter": filter, "limit": 500}))).await.json();
        let l = ask(json!([{"list": "folder", "limit": 100}])).await;
        let ids = |v: &Value| v.as_array().unwrap().iter().map(|f| (f["id"].clone(), f["count"].clone())).collect::<Vec<_>>();
        assert_eq!(ids(&l[0]["items"]), ids(&folders), "{of} {filter}");
    } } }
    let ask = async |lists: Value| one.ask("POST", "/scenes/filter-lists", Some(json!({"lists": lists}))).await;
    // A folder says where it is only if another has the same name, and all the way only if that isn't enough.
    let l = ask(json!([{"list": "folder", "limit": 100, "find": " NEW"}, {"list": "folder", "limit": 100, "find": "odd"}])).await.json();
    let mut names: Vec<&str> = l[0]["items"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect(); names.sort();
    assert_eq!((names, &l[1]["items"][0]["name"]), (vec!["new in a/more", "new in a/old/more", "new in films"], &json!("odd")));
    // Found by name, filled up with the others, and what is chosen apart.
    let all = ask(json!([{"list": "tags", "limit": 100}])).await.json()[0]["items"].as_array().unwrap().clone();
    let (last, name) = (all.last().unwrap(), all.last().unwrap()["name"].as_str().unwrap().to_uppercase());
    let l = ask(json!([{"list": "tags", "limit": 1, "find": name}, {"list": "tags", "limit": 3, "find": name, "fill": true}, {"list": "tags", "limit": 2, "keep": [last["id"], 9999]}])).await.json();
    assert_eq!((&l[0]["items"][0], l[0]["items"].as_array().unwrap().len(), &l[0]["all"]), (last, 1, &json!(all.len())));
    assert_eq!((l[1]["items"].as_array().unwrap().len(), &l[1]["items"][0]), (3, last));
    assert_eq!((&l[2]["kept"], &l[2]["fits"], &l[2]["items"]), (&json!([last]), &json!(all.len() - 1), &json!(all[..2])));
    for bad in [json!([{"list": "nothing", "limit": 1}]), Value::Array(vec![json!({"list": "tags", "limit": 1}); 21])] { assert!(ask(bad).await.status.is_client_error()); }
}

/// Copies are found among what someone sees and what is there, and what they don't see never makes another a copy.
#[tokio::test]
async fn files_that_are_there_twice_are_found_among_what_is_seen() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 30);
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM fingerprints; UPDATE files SET missing_since=NULL,size=1000+id,duration=600,height=720,bit_rate=NULL,video_codec=NULL;
        INSERT INTO scene_files SELECT f.id,s.id FROM scenes s JOIN files f ON f.id=s.file_id WHERE NOT EXISTS(SELECT 1 FROM scene_files WHERE file_id=f.id)")?)).unwrap();
    // Two files of scenes in the library both see, and one in the other.
    let of = |library: &str| a.db.read(|c| Ok(c.prepare(&format!("SELECT s.id,f.id FROM scenes s JOIN files f ON f.id=s.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE r.library_id{library} ORDER BY s.id"))?.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?)).unwrap();
    let (seen, hidden) = (of("=1"), of("<>1"));
    let print = |file: i64, kind: &str, v: &str| a.db.write(|c| Ok(c.execute("INSERT OR REPLACE INTO fingerprints(file_id,type,value) VALUES(?1,?2,?3)", (file, kind, v))?)).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    a.db.write(|c| Ok(c.execute("UPDATE people SET can_edit=1 WHERE id=2", [])?)).unwrap();
    let ask = async |who: &Client, kind: &str| { let r = who.ask("GET", &format!("/duplicates?kind={kind}"), None).await; assert_eq!(r.status, StatusCode::OK); r.json() };
    let ids = |v: &Value| v["groups"].as_array().unwrap().iter().map(|g| { let mut l: Vec<i64> = g["scenes"].as_array().unwrap().iter().map(|s| s["scene"]["id"].as_i64().unwrap()).collect(); l.sort(); l }).collect::<Vec<_>>();
    // The same as one that only the first person sees: nobody else hears of it.
    for (_, f) in [seen[0], hidden[0]] { print(f, "oshash", "aa"); print(f, "phash", "0f0f0f0f0f0f0f0f"); a.db.write(|c| Ok(c.execute("UPDATE files SET size=5000 WHERE id=?1", [f])?)).unwrap(); }
    let mut both = vec![seen[0].0, hidden[0].0]; both.sort();
    assert_eq!((ids(&ask(&one, "same").await), ids(&ask(&two, "same").await)), (vec![both.clone()], vec![]));
    let v = ask(&two, "alike").await;
    assert_eq!((&v["same"], &v["alike"], &v["other_length"], v["unknown"].as_i64().unwrap()), (&json!(0), &json!(0), &json!(0), seen.len() as i64 - 1));
    // Another file whose pictures look alike, and one that is shorter too.
    print(seen[1].1, "phash", "0f0f0f0f0f0f0f0e"); print(seen[2].1, "phash", "0f0f0f0f0f0f0f0d");
    a.db.write(|c| Ok(c.execute("UPDATE files SET duration=60 WHERE id=?1", [seen[2].1])?)).unwrap();
    let mut pair = vec![seen[0].0, seen[1].0]; pair.sort();
    let mut three = vec![seen[0].0, seen[1].0, seen[2].0]; three.sort();
    assert_eq!((ids(&ask(&two, "alike").await), ids(&ask(&two, "other_length").await)), (vec![pair], vec![three]));
    let g = ask(&two, "alike").await["groups"][0].clone();
    assert_eq!(g["extra"], 1000 + seen[1].1, "all but the one to keep");
    assert!(g["scenes"].as_array().unwrap().iter().all(|s| s["files"][0]["plays"] == true && s["files"][0]["library"].is_string()));
    assert_eq!((&g["keep"], &g["why"]), (&json!(seen[0].1), &json!(["quality"])), "{g}");
    // How much each differs from the one the others are compared with, and only those that need more than so much.
    let apart = |g: &Value| { let mut l: Vec<i64> = g["scenes"].as_array().unwrap().iter().map(|s| s["files"][0]["apart"].as_i64().unwrap()).collect(); l.sort(); l };
    assert_eq!((&g["against"], &g["needs"], apart(&g)), (&g["keep"], &json!(1), vec![0, 1]));
    let long = ask(&two, "other_length").await["groups"][0].clone();
    assert_eq!((&long["keep"], &long["needs"], long["against"] == seen[2].1), (&Value::Null, &json!(1), false), "the longest is what the others are held against");
    assert_eq!((ask(&two, "alike&over=0").await["alike"].clone(), ask(&two, "alike&over=1").await["alike"].clone(), ask(&two, "alike&differ=0").await["alike"].clone()), (json!(1), json!(0), json!(0)));
    // Left alone it is gone for everyone, until it is brought back. A file someone doesn't see can't be named.
    let leave = async |who: &Client, b: Value| who.ask("POST", "/duplicates/leave", Some(b)).await.status;
    assert_eq!(leave(&two, json!({"files": [seen[0].1, hidden[0].1], "leave": true})).await, StatusCode::NOT_FOUND);
    for bad in [json!({"files": [seen[0].1], "leave": true}), json!({"leave": true})] { assert_eq!(leave(&two, bad).await, StatusCode::BAD_REQUEST); }
    print(seen[1].1, "oshash", "bb");
    assert_eq!(leave(&two, json!({"files": [seen[1].1, seen[0].1], "leave": true})).await, StatusCode::NO_CONTENT);
    assert_eq!(leave(&one, json!({"files": [hidden[0].1, seen[0].1], "leave": true})).await, StatusCode::NO_CONTENT);
    assert_eq!((ids(&ask(&two, "alike").await).len(), ids(&ask(&one, "same").await).len(), &ask(&two, "same").await["left"], &ask(&one, "same").await["left"]), (0, 0, &json!(1), &json!(2)));
    assert_eq!(leave(&two, json!({"leave": false})).await, StatusCode::NO_CONTENT);
    assert_eq!((ids(&ask(&two, "alike").await).len(), ids(&ask(&one, "same").await).len()), (1, 0), "what they can't see stays left alone");
    assert_eq!(leave(&one, json!({"files": [hidden[0].1, seen[0].1], "leave": false})).await, StatusCode::NO_CONTENT);
    // One that isn't there any more isn't a copy, and pages go on where the last ended.
    a.db.write(|c| Ok(c.execute("UPDATE files SET missing_since=1 WHERE id=?1", [seen[1].1])?)).unwrap();
    assert!(ids(&ask(&two, "alike").await).is_empty());
    let r = one.ask("GET", "/duplicates?kind=same&offset=1", None).await.json();
    assert_eq!((&r["same"], r["groups"].as_array().unwrap().len()), (&json!(1), 0));
    for bad in ["kind=same&differ=9", "kind=same&limit=101", "kind=else"] { assert_eq!(one.ask("GET", &format!("/duplicates?{bad}"), None).await.status, StatusCode::BAD_REQUEST, "{bad}"); }
    a.db.write(|c| Ok(c.execute("UPDATE people SET can_edit=0 WHERE id=2", [])?)).unwrap();
    assert_eq!(two.ask("GET", "/duplicates?kind=same", None).await.status, StatusCode::FORBIDDEN);
}

/// Every row there is, table by table, apart from what says that something was done.
fn everything(a: &App) -> std::collections::BTreeMap<String, Vec<String>> {
    a.db.read(|c| {
        let tables: Vec<String> = c.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'scenes_fts%' AND name NOT IN ('runs','changes','jobs','sessions','api_keys')")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        tables.into_iter().map(|t| {
            let mut q = c.prepare(&format!("SELECT * FROM {t}"))?;
            let names: Vec<String> = q.column_names().into_iter().map(String::from).collect();
            let mut l = q.query_map([], |r| names.iter().enumerate().filter(|(_, n)| *n != "updated_at" || t != "scenes").map(|(i, n)| Ok(format!("{n}={:?}", r.get_ref(i)?))).collect::<rusqlite::Result<Vec<_>>>())?.map(|r| Ok(r?.join(" "))).collect::<anyhow::Result<Vec<_>>>()?;
            l.sort();
            Ok((t, l))
        }).collect()
    }).unwrap()
}
#[tokio::test]
async fn scenes_become_one_and_come_back_exactly_as_they_were() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 30);
    let seen: Vec<i64> = a.db.read(|c| Ok(c.prepare("SELECT s.id FROM scenes s JOIN files f ON f.id=s.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE r.library_id=1 ORDER BY s.id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)).unwrap();
    let [x, y, z, lone] = seen[..4] else { panic!() };
    let file = |s: i64| a.db.read(|c| Ok(c.query_row("SELECT file_id FROM scenes WHERE id=?1", [s], |r| r.get::<_, i64>(0))?)).unwrap();
    let (fx, fy) = (file(x), file(y));
    a.db.write(|c| Ok(c.execute_batch(&format!("DELETE FROM progress; DELETE FROM history; DELETE FROM ratings; DELETE FROM favorites; DELETE FROM markers; DELETE FROM run_scenes; UPDATE people SET can_edit=1 WHERE id=2;
        UPDATE files SET missing_since=NULL,duration=600; UPDATE files SET duration=60 WHERE id=(SELECT file_id FROM scenes WHERE id={lone});
        INSERT OR IGNORE INTO scene_files SELECT f.id,s.id FROM scenes s JOIN files f ON f.id=s.file_id;
        UPDATE scenes SET title='Kept',date=NULL,details=NULL,director='Me' WHERE id={x}; UPDATE scenes SET title='Other',date='2020-01-02',details='Long story',director='Them' WHERE id={y};
        DELETE FROM scene_tags WHERE scene_id IN ({x},{y},{z}); INSERT INTO scene_tags VALUES({x},1),({y},1),({y},2),({z},3);
        DELETE FROM fingerprints; INSERT INTO fingerprints SELECT file_id,'oshash','one' FROM scenes WHERE id IN ({x},{y},{z}); UPDATE files SET size=1000 WHERE id IN (SELECT file_id FROM scenes WHERE id IN ({x},{y},{z}));
        INSERT INTO sources VALUES('scene',{y},'date','https://box.example/graphql',5); INSERT OR IGNORE INTO external_ids(kind,item,service,id) VALUES('scene',{y},'https://box.example/graphql','abc');
        INSERT INTO ratings VALUES(11,'scene',{x},80),(11,'scene',{y},20),(12,'scene',{y},60); INSERT INTO favorites VALUES(12,'scene',{y});
        INSERT INTO history(profile_id,scene_id,what,at) VALUES(11,{x},'play',10),(11,{y},'play',20),(12,{y},'o',30); INSERT INTO progress VALUES(11,{x},5,100,10),(11,{y},50,30,20),(12,{y},7,9,30);
        INSERT INTO markers(id,scene_id,seconds,title,tag_id,created_at) VALUES(901,{x},10,'Start',1,0),(902,{y},10.4,'Start',1,0),(903,{y},99,'Later',2,0); INSERT INTO marker_tags VALUES(902,3),(903,3);
        UPDATE scenes SET intro=12.5 WHERE id={y}; INSERT INTO custom_fields VALUES('scene',{x},'shelf',1),('scene',{y},'shelf',2),('scene',{y},'weight',1.5); INSERT INTO collections(id,name,created_at,updated_at) VALUES(5,'Kites',0,0),(6,'Boats',0,0); INSERT INTO collection_scenes VALUES(5,{x},1),(5,{y},2),(6,{y},1);
        INSERT INTO stash_links(stash,kind,stash_id,item) VALUES('s','scene','71',{y}),('s','moment','72',902),('s','moment','73',903); INSERT INTO stash_agreed(stash,kind,item,field,value) VALUES('s','scene',{y},'title','\"Other\"')"))?)).unwrap();
    a.index.load(&a.db).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let before = everything(&a);
    let n = |sql: String| a.db.read(|c| Ok(c.query_row(&sql, [], |r| r.get::<_, i64>(0))?)).unwrap();
    let r = one.ask("POST", "/scenes/merge", Some(json!({"into": x, "scenes": [y, z], "play": fy}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    let run = r.json()["run"].as_i64().unwrap();
    // What it says itself stays, what was empty is filled, and lists take in both.
    let s = one.ask("GET", &format!("/scenes/{x}"), None).await.json();
    assert_eq!((&s["title"], &s["director"], &s["details"], &s["date"]), (&json!("Kept"), &json!("Me"), &json!("Long story"), &json!("2020-01-02")), "{s}");
    assert_eq!((n(format!("SELECT count(*) FROM scene_tags WHERE scene_id={x}")), n(format!("SELECT count(*) FROM scene_files WHERE scene_id={x}")), file(x)), (3, 3, fy));
    assert_eq!((one.ask("GET", &format!("/scenes/{y}"), None).await.status, n(format!("SELECT count(*) FROM markers WHERE scene_id={x}")), n(format!("SELECT count(*) FROM collection_scenes WHERE scene_id={x}"))), (StatusCode::NOT_FOUND, 2, 2));
    // Where an intro ends is about the other video.
    assert_eq!(n(format!("SELECT count(*) FROM scenes WHERE id={x} AND intro IS NULL")), 1);
    // Each person keeps their own.
    assert_eq!((n(format!("SELECT rating FROM ratings WHERE profile_id=11 AND item={x}")), n(format!("SELECT rating FROM ratings WHERE profile_id=12 AND item={x}")), n(format!("SELECT count(*) FROM history WHERE scene_id={x}"))), (80, 60, 3));
    assert_eq!((n(format!("SELECT CAST(watched AS INTEGER) FROM progress WHERE profile_id=11 AND scene_id={x}")), n(format!("SELECT CAST(resume_at AS INTEGER) FROM progress WHERE profile_id=11 AND scene_id={x}"))), (130, 50));
    // Nothing new is ever taken for what a connected Stash called it.
    assert_eq!((n("SELECT count(*) FROM stash_links WHERE item<0".into()), n("SELECT item FROM stash_links WHERE stash_id='73'".into())), (2, 903));
    // Of the three files of it now, those that are the same as the one to keep can go. Nobody else hears where they are.
    let extra = one.ask("GET", "/duplicates/extra", None).await.json();
    assert_eq!((extra["files"].as_array().unwrap().iter().filter(|f| f["scene"] == json!(x)).count(), &extra["files"][0]["path"].is_string()), (2, &true), "{extra}");
    assert!(two.ask("GET", "/duplicates/extra", None).await.json()["files"].as_array().unwrap().iter().all(|f| f["path"].is_null()));
    let said = one.ask("GET", &format!("/runs/{run}"), None).await.json();
    assert_eq!((&said["run"]["name"], said["scenes"][0]["changes"].as_array().unwrap().iter().find(|c| c["field"] == "merged").unwrap()["added"].as_array().unwrap().len()), (&json!("Merged scenes"), 2), "{said}");
    assert!(!said["scenes"][0]["changes"].to_string().contains("rating"), "nobody hears what someone else thinks of it");
    // All of it comes back as it was.
    assert_eq!(one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status, StatusCode::OK);
    let mut after = everything(&a);
    after.insert("run_scenes".into(), before["run_scenes"].clone());
    for (table, rows) in &before { assert_eq!(&after[table], rows, "{table}"); }
    assert_eq!(one.ask("GET", &format!("/scenes/{y}"), None).await.json()["title"], "Other");
    // An older change of a scene that is part of another one now still shows, and undoing it does the rest.
    let run = a.db.write(|c| { let r = crate::lookup::Run { c, id: crate::lookup::new_run(c, Some(11), "Edit")?, from: "you" }; for s in [x, y] { r.set("scene", s, "code", json!("K-1"))?; } Ok(r.id) }).unwrap();
    let merged = one.ask("POST", "/scenes/merge", Some(json!({"into": x, "scenes": [y]}))).await.json()["run"].as_i64().unwrap();
    assert_eq!(one.ask("GET", &format!("/runs/{run}"), None).await.json()["total"], 1);
    assert_eq!(one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status, StatusCode::OK);
    assert_eq!(n(format!("SELECT code IS NULL FROM scenes WHERE id={x}")), 1);
    assert_eq!(one.ask("POST", &format!("/runs/{merged}/undo"), Some(json!({}))).await.status, StatusCode::OK);
    // What was done to it since stays, also when its number was taken meanwhile.
    let last = *seen.last().unwrap();
    let run = one.ask("POST", "/scenes/merge", Some(json!({"into": x, "scenes": [last]}))).await.json()["run"].as_i64().unwrap();
    a.db.write(|c| Ok(c.execute_batch(&format!("INSERT OR IGNORE INTO scenes(id,title,created_at,updated_at) VALUES({last},'New',0,0); UPDATE scenes SET details='Changed' WHERE id={x}; DELETE FROM tags WHERE id=3"))?)).unwrap();
    assert_eq!((one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status, file(x)), (StatusCode::OK, fx));
    assert_eq!((n(format!("SELECT count(*) FROM scenes WHERE id={last} AND title='New'")), n(format!("SELECT count(*) FROM scenes WHERE id={x} AND details='Changed'")), n(format!("SELECT count(*) FROM scene_files WHERE scene_id={x}"))), (1, 1, 1));
    assert_eq!(n("SELECT count(*) FROM scenes".into()), before["scenes"].len() as i64 + 1);
    // Refused: another length, another library, hidden, itself, a file of another scene.
    let hidden = n(format!("SELECT min(id) FROM scenes WHERE id NOT IN ({})", seen.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(",")));
    for (b, want) in [(json!({"into": x, "scenes": [lone]}), 400), (json!({"into": x, "scenes": [hidden]}), 400), (json!({"into": x, "scenes": [x]}), 400), (json!({"into": x, "scenes": []}), 400), (json!({"into": x, "scenes": [y], "play": file(z)}), 400)] { assert_eq!(one.ask("POST", "/scenes/merge", Some(b.clone())).await.status.as_u16(), want, "{b}"); }
    assert_eq!(two.ask("POST", "/scenes/merge", Some(json!({"into": x, "scenes": [hidden]}))).await.status, StatusCode::NOT_FOUND);
    a.db.write(|c| Ok(c.execute("UPDATE people SET can_edit=0 WHERE id=2", [])?)).unwrap();
    assert_eq!(two.ask("POST", "/scenes/merge", Some(json!({"into": x, "scenes": [y]}))).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn performers_become_one_and_come_back_exactly_as_they_were() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 30);
    // 1 and 2 are the same person, 3 went into 1 before, and 11 is only in scenes the second person can't see.
    a.db.write(|c| Ok(c.execute_batch(&format!("DELETE FROM scene_performers; DELETE FROM ratings; DELETE FROM favorites; DELETE FROM run_people; UPDATE people SET can_edit=1 WHERE id=2; UPDATE performers SET birthdate=NULL;
        INSERT INTO scene_performers VALUES(1,1),(2,1),(2,2),(3,2),(4,2),(6,3),(7,4),(5,11),(5,2);
        UPDATE performers SET name='Ada Birch',birthdate='1990-05-10',country='SE',eye_color=NULL,measurements=NULL,bust=NULL,cup=NULL,picture=NULL WHERE id=1;
        UPDATE performers SET name='ada birch',birthdate='1990-05-10',country='NO',eye_color='Green',measurements='34C-25-36',bust=34,cup='C',picture='{p}' WHERE id=2;
        DELETE FROM aliases WHERE kind='performer'; INSERT INTO aliases VALUES('performer',1,'A. Birch'),('performer',2,'a. birch'),('performer',2,'Birdie');
        INSERT INTO sources VALUES('performer',2,'eye_color','https://box.example/graphql',5); INSERT INTO links VALUES('performer',1,0,'https://one.example'),('performer',2,0,'https://two.example'),('performer',2,1,'https://one.example');
        INSERT INTO external_ids(kind,item,service,id,updated_at) VALUES('performer',1,'https://box.example/graphql','a',NULL),('performer',2,'https://box.example/graphql','b',7);
        INSERT OR IGNORE INTO performer_tags VALUES(1,1),(2,1),(2,2);
        INSERT INTO ratings VALUES(11,'performer',1,80),(11,'performer',2,20),(12,'performer',2,60); INSERT INTO favorites VALUES(12,'performer',2);
        INSERT INTO custom_fields VALUES('performer',1,'shelf',1),('performer',2,'shelf',2),('performer',2,'weight',1.5);
        INSERT INTO matches(id,kind,item,service,external_id,score,data,at) VALUES(70,'performer',2,'https://box.example/graphql','c',0,'{{}}',1);
        INSERT INTO stash_links(stash,kind,stash_id,item,made) VALUES('s','performer','71',1,1),('s','performer','72',2,1),('z','performer','73',2,1),('s','performer','74',-1,1);
        INSERT INTO stash_agreed(stash,kind,item,field,value) VALUES('s','performer',1,'country','\"SE\"'),('s','performer',2,'country','\"NO\"'),('z','performer',2,'country','\"NO\"'),('z','performer',2,'eye_color','\"Green\"'),('s','performer',-1,'into','2'),
            ('s','scene',2,'performers','[1,2]'),('s','scene',3,'performers','[2]'),('s','scene',7,'performers','[4]');
        INSERT INTO stash_choices VALUES('s','scene',4,'performers','[2]','[2,4]',1)", p = PIC[0]))?)).unwrap();
    a.names_changed().unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let n = |sql: &str| a.db.read(|c| Ok(c.query_row(sql, [], |r| r.get::<_, i64>(0))?)).unwrap();
    let words = |sql: &str| a.db.read(|c| Ok(c.query_row(sql, [], |r| r.get::<_, String>(0))?)).unwrap();
    let list = async |who: &Client<'_>| who.ask("GET", "/performers/doubles", None).await.json();

    // The one in most scenes would stay, counted by what someone sees; a scene with both speaks against it.
    let l = list(&one).await;
    assert_eq!((&l["total"], &l["pairs"][0]["why"], &l["pairs"][0]["into"], &l["pairs"][0]["together"]), (&json!(1), &json!("birthday"), &json!(2), &json!(1)), "{l}");
    assert_eq!((&l["pairs"][0]["people"][0]["scenes"], &list(&two).await["pairs"][0]["people"][0]["scenes"]), (&json!(4), &json!(3)), "one of them is hidden");
    assert_eq!(l["pairs"][0]["people"][1]["services"][0]["page"], "https://box.example/performers/a");

    let before = everything(&a);
    let r = one.ask("POST", "/performers/merge", Some(json!({"into": 1, "performers": [2]}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    let run = r.json()["run"].as_i64().unwrap();
    let p = one.ask("GET", "/performers/1", None).await.json();
    assert_eq!((&p["name"], &p["country"], &p["eye_color"], &p["picture"], &p["measurements"]), (&json!("Ada Birch"), &json!("SE"), &json!("Green"), &json!(PIC[0]), &json!("34C-25-36")), "{p}");
    assert_eq!((&p["aliases"], p["links"].as_array().unwrap().len(), n("SELECT count(*) FROM performer_tags WHERE performer_id=1")), (&json!(["A. Birch", "Birdie"]), 2, 2), "a name is there once, however it is written");
    assert_eq!((n("SELECT count(*) FROM scene_performers WHERE performer_id=1"), n("SELECT bust FROM performers WHERE id=1"), words("SELECT source FROM sources WHERE kind='performer' AND item=1 AND field='eye_color'")), (5, 34, "https://box.example/graphql".into()));
    assert_eq!((n("SELECT rating FROM ratings WHERE profile_id=11 AND item=1"), n("SELECT rating FROM ratings WHERE profile_id=12 AND item=1"), n("SELECT count(*) FROM favorites WHERE item=1"), n("SELECT count(*) FROM custom_fields WHERE item=1")), (80, 60, 1, 2));
    assert_eq!((one.ask("GET", "/performers/2", None).await.status, &list(&one).await["total"]), (StatusCode::NOT_FOUND, &json!(0)));
    assert_eq!(n("SELECT count(*) FROM scenes_fts WHERE rowid=3 AND performers='Ada Birch'"), 1, "scenes are found by the one that stays");
    // A Stash that knows both goes on with the one that stays; the other's own details are nobody's. One that knew only the
    // other knows this one now, and keeps what it has. No scene has a performer who is gone, here or there.
    let aside = n("SELECT item FROM stash_links WHERE stash_id='72'");
    assert_eq!((aside < -1, words(&format!("SELECT value FROM stash_agreed WHERE item={aside} AND field='into'")), words("SELECT value FROM stash_agreed WHERE item=-1")), (true, "1".into(), "1".into()));
    assert_eq!((n("SELECT item FROM stash_links WHERE stash_id='73'"), n("SELECT made FROM stash_links WHERE stash_id='73'"), words("SELECT kept FROM stash_agreed WHERE stash='z' AND field='country'"), n("SELECT count(*) FROM stash_agreed WHERE stash='z' AND kept IS NOT NULL")), (1, 0, "\"SE\"".into(), 1));
    assert_eq!((words("SELECT value FROM stash_agreed WHERE kind='scene' AND item=2"), words("SELECT value FROM stash_agreed WHERE kind='scene' AND item=3"), words("SELECT ours||theirs FROM stash_choices")), ("[1]".into(), "[1]".into(), "[1][1,4]".into()));
    let said = one.ask("GET", &format!("/runs/{run}"), None).await.json();
    assert_eq!((&said["run"]["name"], &said["people"][0]["changes"].as_array().unwrap().iter().find(|c| c["field"] == "merged").unwrap()["added"]), (&json!("Merged performers"), &json!(["ada birch"])), "{said}");
    assert!(!said.to_string().contains("rating"), "nobody hears what someone else thinks of them");

    // Undone as a whole or for the one person, all of it comes back as it was.
    let same = |what: &str| {
        // When a link was written last isn't part of it.
        a.db.write(|c| Ok(c.execute("UPDATE external_ids SET updated_at=NULL WHERE item=1", [])?)).unwrap();
        let mut after = everything(&a); for t in ["run_people", "performers"] { after.insert(t.into(), before[t].clone()); } for (table, rows) in &before { assert_eq!(&after[table], rows, "{table}, {what}"); }
    };
    let people = "SELECT group_concat(id||name||coalesce(country,'')||coalesce(eye_color,'')||coalesce(bust,'')||coalesce(picture,'')||created_at,' ') FROM performers";
    let were = "1Ada BirchSE0 2ada birchNOGreen34".to_string() + PIC[0] + "0";
    for (body, what) in [(json!({}), "whole"), (json!({"performers": [1]}), "one person")] {
        let run = if what == "whole" { run } else { one.ask("POST", "/performers/merge", Some(json!({"into": 1, "performers": [2]}))).await.json()["run"].as_i64().unwrap() };
        assert_eq!(one.ask("POST", &format!("/runs/{run}/undo"), Some(body)).await.status, StatusCode::OK);
        same(what);
        assert!(words(people).starts_with(&were), "{}", words(people));
        assert_eq!((one.ask("GET", "/performers/2", None).await.json()["name"].clone(), &one.ask("GET", &format!("/runs/{run}"), None).await.json()["run"]["undone"]), (json!("ada birch"), &json!(true)));
    }
    // One after the other: the first can only be undone once the one it went into is back. An older change of someone who
    // is part of another one now doesn't stop the rest of its run from being undone.
    let older = a.db.write(|c| { let r = crate::lookup::Run { c, id: crate::lookup::new_run(c, Some(11), "Find performer details")?, from: "you" }; for p in [2, 4] { r.set("performer", p, "details", json!("Long story"))?; c.execute("INSERT INTO run_people VALUES(?1,?2,'filled')", [r.id, p])?; } Ok(r.id) }).unwrap();
    let mut runs = vec![];
    for (into, from) in [(2, 3), (1, 2)] { runs.push(one.ask("POST", "/performers/merge", Some(json!({"into": into, "performers": [from]}))).await.json()["run"].as_i64().unwrap()); }
    assert_eq!(n("SELECT count(*) FROM scene_performers WHERE performer_id=1"), 6);
    assert_eq!(one.ask("POST", &format!("/runs/{older}/undo"), Some(json!({}))).await.status, StatusCode::OK);
    assert_eq!(n("SELECT count(*) FROM performers WHERE id=4 AND details IS NULL"), 1);
    assert!(!one.ask("POST", &format!("/runs/{}/undo", runs[0]), Some(json!({}))).await.status.is_success());
    for r in runs.iter().rev() { let x = one.ask("POST", &format!("/runs/{r}/undo"), Some(json!({}))).await; assert_eq!(x.status, StatusCode::OK, "{}", String::from_utf8_lossy(&x.body)); }
    assert_eq!((n("SELECT count(*) FROM scene_performers WHERE performer_id=1"), n("SELECT count(*) FROM scene_performers WHERE performer_id=2"), n("SELECT count(*) FROM scene_performers WHERE performer_id=3")), (2, 4, 1));
    // What was done since stays, also when someone new has the number.
    let run = one.ask("POST", "/performers/merge", Some(json!({"into": 1, "performers": [2]}))).await.json()["run"].as_i64().unwrap();
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO performers(id,name,created_at,updated_at) VALUES(2,'New',9,9); UPDATE performers SET eye_color='Blue' WHERE id=1; UPDATE ratings SET rating=99 WHERE profile_id=12 AND item=1")?)).unwrap();
    assert_eq!(one.ask("POST", &format!("/runs/{run}/undo"), Some(json!({}))).await.status, StatusCode::OK);
    assert_eq!((words("SELECT name FROM performers WHERE id=2"), words("SELECT eye_color FROM performers WHERE id=1"), n("SELECT rating FROM ratings WHERE profile_id=12 AND item=1"), n("SELECT count(*) FROM performers WHERE name='ada birch' COLLATE BINARY AND id<>2")), ("New".into(), "Blue".into(), 99, 1));

    // Refused: themselves, nobody, someone hidden, and by someone who may not edit.
    for b in [json!({"into": 1, "performers": [1]}), json!({"into": 1, "performers": []}), json!({"into": 1, "performers": [4, 4]})] { assert_eq!(one.ask("POST", "/performers/merge", Some(b.clone())).await.status, StatusCode::BAD_REQUEST, "{b}"); }
    assert_eq!(two.ask("POST", "/performers/merge", Some(json!({"into": 1, "performers": [11]}))).await.status, StatusCode::NOT_FOUND);
    assert_eq!(two.ask("POST", "/performers/doubles/leave", Some(json!({"performers": [1, 11], "leave": true}))).await.status, StatusCode::NOT_FOUND);
    a.db.write(|c| Ok(c.execute("UPDATE people SET can_edit=0 WHERE id=2", [])?)).unwrap();
    for (m, p, b) in [("GET", "/performers/doubles", None), ("POST", "/performers/merge", Some(json!({"into": 1, "performers": [4]}))), ("POST", "/performers/doubles/leave", Some(json!({"leave": false})))] { assert_eq!(two.ask(m, p, b).await.status, StatusCode::FORBIDDEN, "{p}"); }
}

#[tokio::test]
async fn likely_doubles_are_found_and_can_be_left_alone() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 10);
    let set = |sql: &str| { a.db.write(|c| Ok(c.execute_batch(sql)?)).unwrap(); a.names_changed().unwrap(); };
    set("DELETE FROM scene_performers; UPDATE performers SET birthdate=NULL; INSERT INTO scene_performers VALUES(1,1),(1,3),(2,4),(5,11);
        UPDATE performers SET name='Bea Linden',birthdate='1991-02-03' WHERE id IN (1,11); UPDATE performers SET name='B. Linden',birthdate='1991-02-03' WHERE id=2; INSERT INTO aliases VALUES('performer',2,'bea linden');
        UPDATE performers SET name='Nora Field' WHERE id IN (3,4); UPDATE performers SET birthdate='1988-01-01' WHERE id=4;
        UPDATE performers SET name='Cleo' WHERE id IN (5,6); UPDATE performers SET name='Iris Vale',birthdate='1992' WHERE id IN (7,8);
        INSERT INTO external_ids(kind,item,service,id) VALUES('performer',9,'https://box.example/graphql','x'),('performer',10,'https://box.example/graphql','x')");
    let one = Client::signed_in(&a, "One").await;
    let pairs = async |who: &Client<'_>, q: &str| { let l = who.ask("GET", &format!("/performers/doubles{q}"), None).await.json(); (l["pairs"].as_array().unwrap().iter().map(|p| { let mut i: Vec<i64> = p["people"].as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect(); i.sort(); (p["why"].as_str().unwrap().to_string(), i[0], i[1]) }).collect::<Vec<_>>(), l["total"].as_i64().unwrap(), l["left"].as_i64().unwrap()) };
    let w = |s: &str, x, y| (s.to_string(), x, y);
    // One name alone says too little, and so does only the year.
    let all = vec![w("entry", 9, 10), w("birthday", 1, 2), w("birthday", 1, 11), w("birthday", 2, 11), w("name", 3, 4)];
    let (mut got, total, left) = pairs(&one, "").await;
    got.sort_by_key(|p| (["entry", "birthday", "name"].iter().position(|w| *w == p.0), p.1, p.2));
    assert_eq!((got, total, left), (all, 5, 0));
    assert_eq!((pairs(&one, "?limit=1&offset=1").await.0.len(), pairs(&one, "?limit=0").await.1), (1, 5));
    assert_eq!(one.ask("GET", "/performers/doubles?limit=101", None).await.status, StatusCode::BAD_REQUEST);
    // Two people a database has under a page of their own aren't one for having the same name.
    set("INSERT INTO external_ids(kind,item,service,id) VALUES('performer',3,'https://box.example/graphql','n'),('performer',4,'https://box.example/graphql','m')");
    assert_eq!(pairs(&one, "").await.1, 4);
    // Nor are those who only share another name, as sisters who go by one, or who have each other's name but a page each.
    set("INSERT INTO performers(id,name,birthdate,created_at,updated_at) VALUES(101,'Una Twin','1990-01-01',0,0),(102,'Ida Twin','1990-01-01',0,0),(103,'Oda','1980-01-01',0,0),(104,'Eva Rowe','1981-01-01',0,0); INSERT INTO scene_performers VALUES(6,101),(6,102),(7,103),(7,104);
        INSERT INTO aliases VALUES('performer',101,'The Twins'),('performer',102,'The Twins'),('performer',101,'Ida Twin');
        INSERT INTO external_ids(kind,item,service,id) VALUES('performer',101,'https://box.example/graphql','t1'),('performer',102,'https://box.example/graphql','t2')");
    assert_eq!(pairs(&one, "").await.1, 4);
    // An entry both are tied to is a slip, when another database has a page for each and they were born on other days.
    set("INSERT INTO external_ids(kind,item,service,id) VALUES('performer',103,'https://box.example/graphql','same'),('performer',104,'https://box.example/graphql','same'),('performer',103,'https://other.example/graphql','a'),('performer',104,'https://other.example/graphql','b')");
    assert_eq!(pairs(&one, "").await.1, 4);
    set("UPDATE performers SET birthdate=NULL WHERE id=104");
    assert_eq!(pairs(&one, "").await.1, 5);
    set("DELETE FROM performers WHERE id>100");
    let leave = async |who: &Client<'_>, b: Value| who.ask("POST", "/performers/doubles/leave", Some(b)).await.status;
    for p in [[2, 1], [1, 11]] { assert_eq!(leave(&one, json!({"performers": p, "leave": true})).await, StatusCode::NO_CONTENT); }
    let (got, total, left) = pairs(&one, "").await;
    assert_eq!((got.contains(&w("birthday", 1, 2)), total, left), (false, 2, 2));
    // Someone who can't see one of them hears nothing of it, and bringing theirs back leaves it as it is.
    set("UPDATE people SET can_edit=1 WHERE id=2; INSERT INTO scene_performers VALUES(3,2)");
    let two = Client::signed_in(&a, "Two").await;
    assert_eq!(pairs(&two, "").await, (vec![], 0, 1));
    assert_eq!((leave(&two, json!({"leave": false})).await, pairs(&two, "").await.1, pairs(&one, "").await.2), (StatusCode::NO_CONTENT, 1, 1));
    assert_eq!((leave(&one, json!({"performers": [11, 1], "leave": false})).await, pairs(&one, "").await.2), (StatusCode::NO_CONTENT, 0));
    for b in [json!({"leave": true}), json!({"performers": [1, 1], "leave": true})] { assert_eq!(leave(&one, b).await, StatusCode::BAD_REQUEST); }
    // Someone new with the number of someone who is gone isn't them, and genders someone hides aren't listed.
    leave(&one, json!({"performers": [9, 10], "leave": true})).await;
    set("UPDATE performers SET created_at=5 WHERE id=10");
    assert!(pairs(&one, "").await.0.contains(&w("entry", 9, 10)));
    set("UPDATE performers SET gender='MALE' WHERE id=10; UPDATE profiles SET settings='{\"hide_genders\":[\"MALE\"]}' WHERE id=11");
    assert!(!pairs(&one, "").await.0.contains(&w("entry", 9, 10)));
}

#[tokio::test]
async fn custom_fields_keep_their_type_and_stay_with_what_is_seen() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    a.db.write(|c| Ok(c.execute_batch("UPDATE people SET can_edit=1 WHERE id=2; INSERT INTO custom_fields VALUES('scene',1,'shelf',4),('scene',1,'Lent to','Edda'),('scene',1,'weight',1.5),('scene',1,'code','5'),('scene',5,'secret','hidden'),('scene',2,'shelf',NULL)")?)).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let of = async |scene: i64| one.ask("GET", &format!("/custom/scene/{scene}"), None).await.json();
    let start = json!([{"field": "code", "value": "5"}, {"field": "Lent to", "value": "Edda"}, {"field": "shelf", "value": 4}, {"field": "weight", "value": 1.5}]);
    assert_eq!((of(1).await, of(2).await, of(3).await), (start.clone(), json!([{"field": "shelf", "value": null}]), json!([])));
    // Names only of what someone sees. 5 is in a library person two doesn't have.
    assert_eq!(one.ask("GET", "/custom/scene", None).await.json().as_array().unwrap().iter().map(|n| (n["field"].as_str().unwrap().to_string(), n["count"].as_u64().unwrap())).collect::<Vec<_>>()[0], ("shelf".into(), 2));
    assert!(!String::from_utf8_lossy(&two.ask("GET", "/custom/scene", None).await.body).contains("secret"));
    for m in ["GET", "PATCH"] { assert_eq!(two.ask(m, "/custom/scene/5", (m == "PATCH").then(|| json!({"fields": {"a": 1}}))).await.status, 404, "{m}"); }
    // Changed, added and taken away in one go, each with its type, and back.
    let r = one.ask("PATCH", "/custom/scene/1", Some(json!({"fields": {"shelf": "4", "weight": 2, " place ": "attic", "code": null, "Lent to": "Edda"}}))).await.json();
    assert_eq!(r["fields"], json!([{"field": "Lent to", "value": "Edda"}, {"field": "place", "value": "attic"}, {"field": "shelf", "value": "4"}, {"field": "weight", "value": 2}]));
    let said = one.ask("GET", &format!("/runs/{}", r["run"]), None).await.json();
    assert_eq!((said["scenes"][0]["changes"].as_array().unwrap().len(), &said["run"]["name"]), (4, &json!("Changed custom fields")), "{said}");
    // Changed again since: that one stays when the first is undone.
    one.ask("PATCH", "/custom/scene/1", Some(json!({"fields": {"place": "cellar"}}))).await;
    assert_eq!(one.ask("POST", &format!("/runs/{}/undo", r["run"]), Some(json!({}))).await.status, 200);
    assert_eq!(of(1).await, json!([{"field": "code", "value": "5"}, {"field": "Lent to", "value": "Edda"}, {"field": "place", "value": "cellar"}, {"field": "shelf", "value": 4}, {"field": "weight", "value": 1.5}]));
    assert_eq!(one.ask("PATCH", "/custom/scene/1", Some(json!({"fields": {"shelf": 4}}))).await.json()["run"], Value::Null, "nothing changed");
    for bad in [json!({"": 1}), json!({"x": [1]}), json!({"x": true}), json!({"x": 18446744073709551615u64}), json!({"n".repeat(65): 1})] { assert_eq!(one.ask("PATCH", "/custom/scene/1", Some(json!({"fields": bad}))).await.json()["error"]["field"], "fields"); }
    // The same for a performer, whose change is listed as theirs.
    let r = one.ask("PATCH", "/custom/performer/1", Some(json!({"fields": {"agent": "Birch"}}))).await.json();
    let said = one.ask("GET", &format!("/runs/{}", r["run"]), None).await.json();
    assert_eq!((&said["people"][0]["changes"][0]["field"], &said["people"][0]["changes"][0]["after"]), (&json!("custom:agent"), &json!("Birch")), "{said}");
    assert_eq!(one.ask("POST", &format!("/runs/{}/undo", r["run"]), Some(json!({}))).await.status, 200);
    assert_eq!(one.ask("GET", "/custom/performer/1", None).await.json(), json!([]));
    a.db.write(|c| Ok(c.execute("UPDATE people SET can_edit=0 WHERE id=2", [])?)).unwrap();
    assert_eq!((two.ask("PATCH", "/custom/scene/1", Some(json!({"fields": {"a": 1}}))).await.status, two.ask("GET", "/custom/scene/1", None).await.status), (StatusCode::FORBIDDEN, StatusCode::OK));
}

/// An administrator names, hides and removes a field for everyone, and a removed one can come back.
#[tokio::test]
async fn custom_fields_are_managed_for_everyone() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    a.db.write(|c| Ok(c.execute_batch("UPDATE people SET can_edit=1 WHERE id=2; INSERT INTO custom_fields SELECT 'scene',id,'shelf',id FROM scenes; INSERT INTO custom_fields VALUES('scene',1,'code','a  long\ntext'),('performer',1,'shelf','other')")?)).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let n = |sql: &str| a.db.read(|c| Ok(c.query_row(sql, [], |r| r.get::<_, i64>(0))?)).unwrap();
    let all = n("SELECT count(*) FROM scenes");
    let of = async |scene: i64| one.ask("GET", &format!("/custom/scene/{scene}"), None).await.json();
    // Its name, what it means and whether it shows. What is left out stays, and the name it is asked by too.
    assert_eq!(one.ask("PATCH", "/custom/scene", Some(json!({"field": "shelf", "label": " Attic shelf ", "about": "From the left"}))).await.json(), json!({"label": "Attic shelf", "about": "From the left"}));
    assert_eq!(one.ask("PATCH", "/custom/scene", Some(json!({"field": "shelf", "hidden": true, "about": ""}))).await.json(), json!({"label": "Attic shelf", "hidden": true}));
    assert_eq!(of(1).await, json!([{"field": "shelf", "value": 1, "label": "Attic shelf", "hidden": true}, {"field": "code", "value": "a  long\ntext"}]));
    let names = one.ask("GET", "/custom/scene", None).await.json();
    assert_eq!((&names[0]["field"], &names[0]["label"], &names[0]["count"], &names[1]["example"]), (&json!("shelf"), &json!("Attic shelf"), &json!(all), &json!("a long text")), "{names}");
    assert_eq!(one.ask("GET", "/custom/performer", None).await.json()[0]["label"], Value::Null, "a field of performers is another one");
    assert_eq!(one.ask("PATCH", "/custom/scene", Some(json!({"field": "shelf", "label": null, "hidden": false}))).await.json(), json!({}));
    // Gone from everything, kept aside, and back except where someone wrote something newer.
    let r = one.ask("POST", "/custom/scene/removed", Some(json!({"fields": ["shelf", "not one"], "do": "remove"}))).await.json();
    assert_eq!((r.as_array().unwrap().len(), &r[0]["field"], &r[0]["count"]), (1, &json!("shelf"), &json!(all)));
    assert_eq!((n("SELECT count(*) FROM custom_fields WHERE kind='scene' AND field='shelf'"), n("SELECT count(*) FROM custom_fields WHERE kind='performer'"), n("SELECT count(*) FROM custom_names WHERE removed_at IS NOT NULL")), (0, 1, 1));
    one.ask("PATCH", "/custom/scene/2", Some(json!({"fields": {"shelf": "new"}}))).await;
    assert_eq!(n("SELECT count(*) FROM custom_names WHERE removed_at IS NOT NULL"), 0, "it is wanted again");
    a.db.write(|c| Ok(c.execute("DELETE FROM scenes WHERE id=3", [])?)).unwrap();
    assert_eq!(one.ask("POST", "/custom/scene/removed", Some(json!({"fields": ["shelf"], "do": "restore"}))).await.json(), json!([]));
    assert_eq!((of(1).await[1]["value"].clone(), of(2).await[0]["value"].clone(), n("SELECT count(*) FROM custom_fields WHERE kind='scene' AND item=3")), (json!(1), json!("new"), 0));
    // For good. A sync still knows that nobody wants it.
    for what in ["remove", "forget"] { one.ask("POST", "/custom/scene/removed", Some(json!({"fields": ["shelf"], "do": what}))).await; }
    assert_eq!(one.ask("GET", "/custom/scene/removed", None).await.json(), json!([]));
    assert_eq!((n("SELECT count(*) FROM custom_removed"), n("SELECT count(*) FROM custom_names WHERE removed_at IS NOT NULL")), (0, 1));
    // Merging scenes keeps what was removed from either, and undoing it too.
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO custom_removed VALUES('scene',2,'old',7)")?)).unwrap();
    let old = |id: i64| n(&format!("SELECT count(*) FROM custom_removed WHERE item={id} AND field='old' AND value=7"));
    let r = one.ask("POST", "/scenes/merge", Some(json!({"into": 1, "scenes": [2]}))).await.json();
    assert_eq!((old(1), old(2)), (1, 0), "{r}");
    assert_eq!(one.ask("POST", &format!("/runs/{}/undo", r["run"]), Some(json!({}))).await.status, 200);
    assert_eq!((old(1), old(2)), (0, 1));
    // Not for others, and nothing that isn't there.
    for (m, path, b) in [("PATCH", "/custom/scene", Some(json!({"field": "code", "label": "x"}))), ("POST", "/custom/scene/removed", Some(json!({"fields": ["code"], "do": "remove"}))), ("GET", "/custom/scene/removed", None)] { assert_eq!(two.ask(m, path, b).await.status, StatusCode::FORBIDDEN, "{m} {path}"); }
    assert_eq!(one.ask("PATCH", "/custom/scene", Some(json!({"field": "none", "label": "x"}))).await.status, StatusCode::NOT_FOUND);
    assert_eq!(one.ask("PATCH", "/custom/scene", Some(json!({"field": "code", "label": "x".repeat(65)}))).await.json()["error"]["field"], "label");
    // An administrator kept out of a library neither sees nor changes what is in there.
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM custom_removed; UPDATE people SET role='admin' WHERE id=2; INSERT INTO custom_fields SELECT 'scene',id,'rack',id FROM scenes; INSERT INTO custom_fields VALUES('scene',5,'secret','hidden')")?)).unwrap();
    let all = n("SELECT count(*) FROM scenes");
    assert_eq!(two.ask("PATCH", "/custom/scene", Some(json!({"field": "secret", "label": "x"}))).await.status, StatusCode::NOT_FOUND);
    let r = two.ask("POST", "/custom/scene/removed", Some(json!({"fields": ["rack", "secret"], "do": "remove"}))).await.json();
    let left = n("SELECT count(*) FROM custom_fields WHERE field='rack'");
    assert!(left > 0 && left < all && r.as_array().unwrap().len() == 1 && r[0]["count"] == all - left, "{left} of {all}: {r}");
    assert_eq!((n("SELECT count(*) FROM custom_fields WHERE field='secret'"), n("SELECT count(*) FROM custom_names WHERE field='rack' AND removed_at IS NOT NULL")), (1, 0));
    one.ask("POST", "/custom/scene/removed", Some(json!({"fields": ["rack"], "do": "remove"}))).await;
    assert_eq!(two.ask("GET", "/custom/scene/removed", None).await.json()[0]["count"], all - left);
    two.ask("POST", "/custom/scene/removed", Some(json!({"fields": ["rack"], "do": "forget"}))).await;
    assert_eq!(n("SELECT count(*) FROM custom_removed WHERE field='rack'"), left);
}

/// Covers and photos are made small before someone looks, those that can't be are left alone, and ready ones wait for nobody.
#[tokio::test]
async fn covers_are_made_small_ahead() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 10);
    let mut png = std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(1920, 1080).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let k = crate::pictures::Kept::new(&a, png.get_ref()).unwrap();
    let broken = "0123456789abcdef0123456789abcdef";
    let file = crate::stash::picture(&a.folders.path("pictures"), broken);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "not a picture").unwrap();
    a.db.write(|c| { k.note(c)?; c.execute("INSERT INTO pictures(hash) VALUES(?1)", [broken])?; c.execute("DELETE FROM jobs", [])?; c.execute("UPDATE scenes SET cover=iif(id=1,?1,?2)", [k.hash.as_str(), broken])?; Ok(c.execute("UPDATE performers SET picture=NULL", [])?) }).unwrap();
    let jobs = || a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM jobs WHERE kind='pictures'", [], |r| r.get::<_, i64>(0))?)).unwrap();
    assert!(crate::work::make_covers(&a).unwrap() >= 2);
    assert_eq!((crate::work::make_covers(&a).unwrap(), jobs()), (0, 1), "asked twice, still one");
    assert!(crate::pictures::ready(&a, &k.hash, 480).is_none());
    assert!(crate::work::one(&a, "pictures"));
    assert_eq!((jobs(), crate::work::make_covers(&a).unwrap()), (0, 0), "what can't be read isn't tried again");
    assert_eq!([480, 960, 1440].map(|w| crate::pictures::ready(&a, &k.hash, w).is_some()), [true, true, false]);
    // One that is ready doesn't wait for those being made.
    let one = Client::signed_in(&a, "One").await;
    let _all = a.drawing.clone().acquire_many_owned(a.drawing.available_permits() as u32).await.unwrap();
    let r = tokio::time::timeout(std::time::Duration::from_secs(5), one.ask("GET", &format!("/pictures/{}?w=480", k.hash), None)).await.expect("it waited");
    assert_eq!(image::load_from_memory(&r.body).unwrap().width(), 480);
    // For a large window it is the file itself, which waits for nobody either.
    let r = tokio::time::timeout(std::time::Duration::from_secs(5), one.ask("GET", &format!("/pictures/{}?w=2560", k.hash), None)).await.expect("it waited");
    assert!(r.body == *png.get_ref(), "without any loss");
    drop(_all);
    assert_eq!(one.ask("GET", &format!("/pictures/{}?w=1920", k.hash), None).await.status, 400);
    // One that is larger than that is made smaller.
    let mut png = std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(3000, 1000).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let k = crate::pictures::Kept::new(&a, png.get_ref()).unwrap();
    a.db.write(|c| { k.note(c)?; Ok(c.execute("UPDATE scenes SET cover=?1 WHERE id=1", [k.hash.as_str()])?) }).unwrap();
    let r = one.ask("GET", &format!("/pictures/{}?w=2560", k.hash), None).await;
    assert_eq!((image::guess_format(&r.body).unwrap(), image::load_from_memory(&r.body).unwrap().width()), (image::ImageFormat::WebP, 2560));
}

/// Custom fields as conditions on scenes, moments and performers: text without capitals, numbers as numbers, and only what is seen.
#[tokio::test]
async fn custom_fields_can_be_filtered_on() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 40);
    a.db.write(|c| Ok(c.execute_batch("INSERT INTO custom_fields SELECT 'scene',id,'shelf',CASE id%6 WHEN 0 THEN NULL WHEN 1 THEN id ELSE id%4+0.5 END FROM scenes WHERE id%3; INSERT INTO custom_fields SELECT 'scene',id,'Lent to',CASE id%4 WHEN 0 THEN 'Edda' WHEN 1 THEN ' edda b' WHEN 2 THEN 7 ELSE 'x' END FROM scenes WHERE id%2 OR id%4=0 OR id%5=1;
        INSERT INTO custom_fields SELECT 'performer',id,'agent',iif(id%2,'Birch '||id,'Alder') FROM performers WHERE id%4; INSERT INTO custom_fields SELECT 'performer',id,'fans',id*10 FROM performers WHERE id%3; INSERT INTO custom_fields VALUES('performer',3,'shelf',1)")?)).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let of = |f: &str| format!("(SELECT value FROM custom_fields WHERE kind='scene' AND item=s.id AND field='{f}')");
    let (shelf, lent) = (of("shelf"), of("Lent to"));
    let number = |test: &str| format!("coalesce(typeof({shelf}) IN ('integer','real') AND {shelf}{test},0)");
    let ids = |v: &Value| { let mut l: Vec<i64> = v["items"].as_array().unwrap_or_else(|| panic!("{v}")).iter().map(|i| i["id"].as_i64().unwrap()).collect(); l.sort(); l };
    for (who, all) in [(&one, 1), (&two, 0)] {
        for (f, want) in [
            (json!({"field": "custom:shelf", "op": "gte", "value": 2.5}), number(">=2.5")), (json!({"field": "custom:shelf", "op": "gt", "value": 2.5}), number(">2.5")), (json!({"field": "custom:shelf", "op": "lt", "value": 7}), number("<7")), (json!({"field": "custom:shelf", "op": "lte", "value": 7}), number("<=7")),
            (json!({"field": "custom:shelf", "op": "between", "value": [1.5, 7]}), number(" BETWEEN 1.5 AND 7")), (json!({"field": "custom:shelf", "op": "eq", "value": 3.5}), number("=3.5")), (json!({"field": "custom:shelf", "op": "is_null"}), format!("{shelf} IS NULL")),
            (json!({"field": "custom:Lent to", "op": "eq", "value": "EDDA"}), format!("coalesce(lower(trim({lent}))='edda',0)")), (json!({"field": "custom:Lent to", "op": "contains", "value": "Edda"}), format!("coalesce(instr(lower({lent}),'edda')>0,0)")), (json!({"field": "custom:Lent to", "op": "eq", "value": "7"}), format!("coalesce({lent}=7,0)")),
            (json!({"field": "custom:Lent to", "op": "gte", "value": 1}), format!("coalesce(typeof({lent})='integer',0)")), (json!({"not": {"field": "custom:Lent to", "op": "is_null"}}), format!("{lent} IS NOT NULL")), (json!({"field": "custom:nobody", "op": "contains", "value": "a"}), "0".into()), (json!({"field": "custom:nobody", "op": "is_null"}), "1".into()),
        ] {
            for (path, from, id) in [("/scenes/query", "scenes s", "s.id"), ("/moments/query", "scenes s JOIN markers m ON m.scene_id=s.id", "m.id")] {
                let want: Vec<i64> = a.db.read(|c| Ok(c.prepare(&format!("SELECT {id} FROM {from} WHERE ({all} OR s.id%5) AND {want} ORDER BY 1"))?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)).unwrap();
                assert_eq!(ids(&who.ask("POST", path, Some(json!({"filter": f, "limit": 500}))).await.json()), want, "{path} {f}");
            }
        }
    }
    let people = async |custom: Value| ids(&one.ask("POST", "/performers/query", Some(json!({"custom": custom, "gender": []}))).await.json());
    assert_eq!(people(json!([{"field": "agent", "op": "contains", "value": "birch"}])).await, [1, 3, 5, 7, 9, 11]);
    assert_eq!(people(json!([{"field": "agent", "op": "contains", "value": "birch"}, {"field": "fans", "op": "gte", "value": 50}])).await, [5, 7, 11]);
    assert_eq!(people(json!([{"field": "agent", "op": "contains", "value": "birch", "not": true}])).await, [2, 4, 6, 8, 10]);
    assert_eq!((people(json!([{"field": "agent", "op": "is_null"}])).await, people(json!([{"field": "fans", "op": "is_null", "not": true}])).await), (vec![4, 8], vec![1, 2, 4, 5, 7, 8, 10, 11]));
    // Someone else sees no more of it than before.
    assert_eq!(ids(&two.ask("POST", "/performers/query", Some(json!({"custom": [{"field": "agent", "op": "eq", "value": "Birch 11"}], "gender": []}))).await.json()), [0i64; 0]);
    for (field, op, value) in [("shelf", "contains", json!(5)), ("shelf", "contains", json!(" ")), ("shelf", "gte", json!("5")), ("shelf", "between", json!([1])), ("shelf", "near", json!(1)), ("shelf", "eq", json!([1]))] {
        assert_eq!(one.ask("POST", "/scenes/query", Some(json!({"filter": {"field": format!("custom:{field}"), "op": op, "value": value}}))).await.status, StatusCode::BAD_REQUEST, "{op} {value}");
        assert_eq!(one.ask("POST", "/performers/query", Some(json!({"custom": [{"field": field, "op": op, "value": value}]}))).await.status, StatusCode::BAD_REQUEST, "{op} {value}");
    }
    let names = one.ask("GET", "/custom/scene", None).await.json();
    assert_eq!(names.as_array().unwrap().iter().map(|n| (n["field"].as_str().unwrap(), n["numbers"].as_bool().unwrap())).collect::<std::collections::BTreeMap<_, _>>(), [("Lent to", false), ("shelf", true)].into());
}

#[tokio::test]
async fn copies_and_fingerprints_are_found_among_the_files_someone_can_see() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 12);
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    // 901 is another file of scene 1. Folder 2 is of a library Two doesn't have, and 902 is in it.
    let hidden: i64 = a.db.read(|c| Ok(c.query_row("SELECT id FROM folders WHERE root_id<>1 LIMIT 1", [], |r| r.get(0))?)).unwrap();
    a.db.write(|c| Ok(c.execute_batch(&format!("INSERT OR IGNORE INTO scene_files SELECT file_id,id FROM scenes; DELETE FROM fingerprints; UPDATE files SET missing_since=NULL,size=id; UPDATE files SET folder_id=1 WHERE id<4; UPDATE files SET size=9 WHERE id IN (2,3);
        INSERT INTO files(id,folder_id,name,size,mtime_ns,added_at) VALUES(901,1,'b.mkv',9,0,0),(902,{hidden},'c.mp4',9,0,0); INSERT INTO scene_files VALUES(901,1),(902,1);
        INSERT INTO fingerprints VALUES(1,'oshash','a'),(2,'oshash','b'),(3,'md5','b'),(901,'oshash','c'),(902,'oshash','b')"))?)).unwrap();
    a.names_changed().unwrap();
    let files = |sql: &str| { a.db.write(|c| Ok(c.execute_batch(sql)?)).unwrap(); a.library_changed(&[1]).unwrap(); };
    async fn found(c: &Client<'_>, field: &str) -> Vec<i64> { let r = c.ask("POST", "/scenes/query", Some(json!({"filter": {"field": field, "op": "eq", "value": true}, "sort": "id"}))).await; assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body)); let mut l: Vec<i64> = r.json()["items"].as_array().unwrap().iter().map(|s| s["id"].as_i64().unwrap()).collect(); l.sort(); l }
    // A copy has the same value of the same kind. One in a library someone doesn't see says nothing to them, nor does one that is gone.
    assert_eq!((found(&one, "duplicate").await, found(&two, "duplicate").await), (vec![2], vec![]));
    files("UPDATE files SET missing_since=1 WHERE id=902");
    assert_eq!(found(&one, "duplicate").await, Vec::<i64>::new());
    files("INSERT INTO fingerprints VALUES(3,'oshash','b')");
    assert_eq!(found(&two, "duplicate").await, [2, 3]);
    assert_eq!((found(&two, "fingerprint").await, found(&two, "looks").await), (vec![1, 2, 3], vec![]));
    // On Moments it is about the scene a moment is in.
    let n: i64 = a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM markers WHERE scene_id IN (2,3)", [], |r| r.get(0))?)).unwrap();
    assert_eq!(one.ask("POST", "/moments/query", Some(json!({"filter": {"field": "duplicate", "op": "eq", "value": true}}))).await.json()["total"], json!(n));
}

/// What someone watched is found by them at once, and by nobody else. Never opened isn't the same as watched for no time.
#[tokio::test]
async fn watching_is_filtered_on_as_it_happens() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 20);
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM progress; DELETE FROM history; UPDATE files SET duration=100; UPDATE files SET duration=NULL WHERE id=4")?)).unwrap();
    a.index.load(&a.db).unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let found = async |who: &Client, f: Value| { let mut l: Vec<i64> = who.ask("POST", "/scenes/query", Some(json!({"filter": f, "sort": "my.watched"}))).await.json()["items"].as_array().unwrap().iter().map(|i| i["id"].as_i64().unwrap()).collect(); l.sort(); l };
    let is = |f: &str, op: &str, v: Value| json!({"field": f, "op": op, "value": v});
    assert_eq!(found(&two, json!({"not": is("my.watched", "is_null", Value::Null)})).await, [0i64; 0]);
    let watch = async |scene: i64, position: f64, watched: f64| assert_eq!(two.ask("POST", "/me/plays", Some(json!({"scene": scene, "position": position, "watched": watched}))).await.status, StatusCode::OK);
    watch(1, 5.0, 0.0).await; watch(2, 50.0, 6.0).await; watch(3, 99.0, 100.0).await; watch(3, 99.0, 100.0).await; watch(3, 30.0, 10.0).await; watch(4, 40.0, 5.0).await;
    // Moments follow along, also when the same was asked right before.
    let moments = async || two.ask("POST", "/moments/query", Some(json!({"filter": is("my.watched", "is_null", Value::Null)}))).await.json();
    let before = moments().await;
    let scene = before["items"][0]["scene"]["id"].as_i64().unwrap();
    watch(scene, 0.0, 0.0).await;
    assert!(moments().await["total"].as_i64() < before["total"].as_i64(), "{scene} is still not opened");
    a.db.write(|c| Ok(c.execute("DELETE FROM progress WHERE scene_id=?1", [scene])?)).unwrap(); a.changed_mine(12, scene).unwrap();
    // Longer than it lasts, in every way it can be asked.
    assert_eq!((found(&two, is("my.watched_part", "gt", json!(100))).await, found(&two, is("my.watched", "gt", json!(200))).await), (vec![3], vec![3]));
    // Stopped part-way without it counting as a play.
    assert_eq!(found(&two, json!({"all": [is("my.unfinished", "eq", json!(true)), is("my.plays", "eq", json!(0))]})).await, [2, 4]);
    assert_eq!((found(&two, is("my.watched", "eq", json!(0))).await, found(&two, is("my.watched_part", "eq", json!(0))).await), (vec![1], vec![1]));
    // Of a file whose length isn't known, only the time is.
    assert_eq!((found(&two, is("my.watched", "between", json!([5, 6]))).await, found(&two, is("my.watched_part", "between", json!([5, 6]))).await), (vec![2, 4], vec![2]));
    assert_eq!((found(&one, json!({"not": is("my.watched", "is_null", Value::Null)})).await, found(&one, is("my.unfinished", "eq", json!(true))).await), (vec![], vec![]));
}

#[tokio::test]
async fn captions_beside_a_video_are_served_and_nothing_else_is() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 10);
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    std::fs::write(t.path().join("a/1x.en.srt"), "1\n00:00:01,000 --> 00:00:02,000\nHello\n").unwrap();
    std::fs::write(t.path().join("a/secret.srt"), "no").unwrap();
    std::fs::write(t.path().join("hidden/x/5x.srt"), "1\n00:00:01,000 --> 00:00:02,000\nHidden\n").unwrap();
    assert_eq!(two.ask("GET", "/scenes/1/captions", None).await.json(), json!([{"file": "1x.en.srt", "language": "en", "note": null}]));
    assert_eq!(two.ask("GET", "/scenes/2/captions", None).await.json(), json!([]));
    let r = two.ask("GET", "/scenes/1/captions/1x.en.srt", None).await;
    assert_eq!((r.status.as_u16(), String::from_utf8(r.body.to_vec()).unwrap().as_str()), (200, "WEBVTT\n\n1\n00:00:01.000 --> 00:00:02.000\nHello\n"));
    for no in ["secret.srt", "1x.mp4", "..%2Fsecret.srt", "..%2Fhidden%2Fx%2F5x.srt"] { assert_eq!(one.ask("GET", &format!("/scenes/1/captions/{no}"), None).await.status, 404, "{no}"); }
    assert_eq!((one.ask("GET", "/scenes/5/captions/5x.srt", None).await.status, two.ask("GET", "/scenes/5/captions", None).await.status, two.ask("GET", "/scenes/5/captions/5x.srt", None).await.status), (StatusCode::OK, StatusCode::NOT_FOUND, StatusCode::NOT_FOUND));
}

#[tokio::test]
async fn for_you_is_unwatched_scenes_in_the_order_of_ones_own_favourites_and_ratings() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 12);
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM history; DELETE FROM ratings; DELETE FROM favorites; DELETE FROM scene_performers; DELETE FROM scene_tags; UPDATE scenes SET studio_id=NULL, created_at=id;
        INSERT INTO scene_performers VALUES(1,1),(2,2),(3,1),(4,3),(5,1),(6,1),(7,1); INSERT INTO scene_tags VALUES(2,4),(8,4),(9,5); UPDATE scenes SET studio_id=2 WHERE id IN (3,9);
        INSERT INTO favorites VALUES(11,'performer',1),(11,'studio',2),(12,'tag',4),(11,'scene',11),(12,'performer',11); INSERT INTO ratings VALUES(11,'performer',2,90),(11,'performer',3,10),(11,'tag',4,50),(11,'performer',1,100);
        INSERT INTO history(profile_id,scene_id,what,at) VALUES(11,6,'play',1),(12,12,'play',1),(11,11,'o',1); UPDATE files SET missing_since=1 WHERE id=7")?)).unwrap();
    a.names_changed().unwrap();
    let (one, two) = (Client::signed_in(&a, "One").await, Client::signed_in(&a, "Two").await);
    let get = async |c: &Client<'_>, q: &str| { let r = c.ask("GET", &format!("/me/for-you{q}"), None).await; assert_eq!(r.status, StatusCode::OK); r.json() };
    let ids = |v: &Value| v["items"].as_array().unwrap().iter().map(|x| x["scene"]["id"].as_i64().unwrap()).collect::<Vec<_>>();
    // A favourite in a favourite studio, favourites, a good rating, the studio alone, then the rest newest first, and what was rated low last.
    let v = get(&one, "").await;
    assert_eq!((ids(&v), &v["total"]), (vec![3, 5, 1, 2, 9, 12, 11, 10, 8, 4], &json!(10)), "without the watched 6 and the missing 7");
    let why = |i: usize| v["items"][i]["reasons"].as_array().unwrap().iter().map(|r| format!("{} {} {}", r["why"].as_str().unwrap(), r["item"]["name"].as_str().unwrap(), r["rating"])).collect::<Vec<_>>();
    assert_eq!((why(0), why(3), why(5), why(9)), (vec!["favorite_performer person1 100".to_string(), "favorite_studio studio2 null".into()], vec!["rated_performer person2 90".into()], vec![], vec![]));
    // The other person has their own, without the scenes of a library that isn't theirs, nor a count of them.
    let v = get(&two, "").await;
    assert_eq!((ids(&v), &v["total"]), (vec![8, 2, 11, 9, 6, 4, 3, 1], &json!(8)));
    assert!(!v.to_string().contains("hidden") && !v.to_string().contains("person11"));
    // The same order has the same number, and another one another.
    let was = get(&one, "").await["revision"].clone();
    assert_eq!(get(&one, "?offset=4&limit=1").await["revision"], was);
    one.ask("PUT", "/me/favorites/scene/1", None).await;
    assert_eq!(get(&one, "").await["revision"], was);
    one.ask("PUT", "/me/favorites/tag/5", None).await;
    assert_ne!(get(&one, "").await["revision"], was);
    one.ask("DELETE", "/me/favorites/tag/5", None).await;
    // What is kept is never out of date: a new favourite, a play and a change of the library each show at once.
    one.ask("PUT", "/me/favorites/tag/5", None).await;
    assert_eq!(ids(&get(&one, "").await)[..5], [3, 5, 1, 9, 2]);
    one.ask("DELETE", "/me/favorites/tag/5", None).await;
    assert_eq!(ids(&get(&one, "").await)[..5], [3, 5, 1, 2, 9]);
    one.ask("POST", "/me/plays", Some(json!({"scene": 3, "position": 90, "watched": 90, "started": true}))).await;
    assert_eq!(ids(&get(&one, "").await)[..2], [5, 1]);
    a.db.write(|c| Ok(c.execute_batch("DELETE FROM history WHERE scene_id=3; UPDATE files SET missing_since=NULL WHERE id=7")?)).unwrap();
    a.library_changed(&[3, 7]).unwrap();
    assert_eq!(ids(&get(&one, "").await)[..4], [3, 7, 5, 1]);
    a.db.write(|c| Ok(c.execute("UPDATE files SET missing_since=1 WHERE id=7", [])?)).unwrap();
    a.library_changed(&[7]).unwrap();
    // In parts.
    let v = get(&one, "?offset=8&limit=5").await;
    assert_eq!((ids(&v), &v["offset"], &v["total"]), (vec![8, 4], &json!(8), &json!(10)));
    assert_eq!(ids(&get(&one, "?offset=50").await), Vec::<i64>::new());
}

#[tokio::test]
async fn a_look_can_be_tried_before_its_folders_are_in_a_library() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 5);
    let videos = t.path().join("videos");
    std::fs::create_dir_all(videos.join("one/two")).unwrap();
    for f in ["a.mp4", "one/b.MKV", "one/two/c.webm", "one/two/notes.txt", "one/.hidden.mp4"] { std::fs::write(videos.join(f), "x").unwrap(); }
    let one = Client::signed_in(&a, "One").await;
    let noted = || a.db.read(|c| Ok(c.query_row("SELECT (SELECT count(*) FROM files)+(SELECT count(*) FROM scans)+(SELECT count(*) FROM jobs)", [], |r| r.get::<_, i64>(0))?)).unwrap();
    let before = noted();
    let r = one.ask("POST", "/scans/try", Some(json!({"folders": [videos]}))).await.json();
    assert_eq!((&r["videos"], &r["whole"]), (&json!(3), &json!(true)), "{r}");
    assert_eq!(one.ask("POST", "/scans/try", Some(json!({"folders": [videos.join("gone")]}))).await.json()["error"]["field"], "folders");
    assert_eq!(one.ask("POST", "/scans/try", Some(json!({}))).await.status, 200);
    assert_eq!(before, noted(), "nothing is noted");
    // Where they are can be drawn, also afterwards.
    let tree = one.ask("GET", "/scans/tree", None).await.json();
    let mine = tree.as_array().unwrap().iter().find(|t| t["path"] == videos.to_str().unwrap()).unwrap();
    assert_eq!((&mine["done"], &mine["tree"]["videos"], &mine["tree"]["folders"][0]["name"], &mine["tree"]["folders"][0]["videos"], &mine["tree"]["folders"][0]["folders"][0]["videos"]), (&json!(true), &json!(3), &json!("one"), &json!(2), &json!(1)), "{tree}");
    assert_eq!((&r["folders"], one.ask("GET", "/scans/try", None).await.json()), (&json!(3), Value::Null));
    assert!(!crate::scan::try_out(&[videos], &[], std::time::Duration::ZERO, &Default::default(), &Default::default()).unwrap(), "stopped before the end");
}

/// What someone presses is saved before what was waiting to be written in the background.
#[tokio::test(flavor = "multi_thread")]
async fn a_press_is_saved_before_background_work() {
    let t = tempfile::tempdir().unwrap();
    let a = library(t.path(), 10);
    let one = Client::signed_in(&a, "One").await;
    let liked = |c: &Connection| c.query_row("SELECT EXISTS(SELECT 1 FROM favorites WHERE kind='scene' AND item=1)", [], |r| r.get::<_, bool>(0)).unwrap();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let (began, begins) = std::sync::mpsc::channel();
    let b = a.clone();
    let writes = std::thread::spawn(move || b.db.write(|_| { began.send(()).unwrap(); wait.recv()?; Ok(()) }).unwrap());
    begins.recv().unwrap();
    let b = a.clone();
    // It was there first, and still finds what was pressed after it.
    let background = std::thread::spawn(move || b.db.write(|c| Ok(liked(c))).unwrap());
    let pause = || tokio::time::sleep(std::time::Duration::from_millis(100));
    let press = async { pause().await; one.ask("PUT", "/me/favorites/scene/1", None).await.status };
    let free = async { while a.db.people_in_line() == 0 { pause().await; } go.send(()).unwrap(); };
    assert_eq!(tokio::join!(press, free).0, 204);
    writes.join().unwrap();
    assert!(background.join().unwrap());
}
