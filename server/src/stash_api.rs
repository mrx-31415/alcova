//! Stash's library read through its web API, written in the shape of Stash's own tables. The copy then takes the same
//! steps as the move from Stash's database file: one mapping to Alcova's tables, and one comparison of every value.
use crate::stash_live::Stash;
use anyhow::{Context, Result, bail, ensure};
use md5::{Digest, Md5};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// The version of Stash's tables the snapshot has, as far as the move is concerned.
const TABLES: i64 = 86;
const PAGE: i64 = 250;
const ID: &str = "stash_ids{endpoint stash_id updated_at} custom_fields created_at updated_at";

/// What a library has, for the preview. Folders are where Stash looks for videos.
pub const LOOK: &str = "query AlcovaLook{stats{scene_count performer_count studio_count tag_count image_count gallery_count group_count}
    findSavedFilters{name mode} configuration{general{stashes{path excludeVideo}}}}";
fn scenes() -> String {
    format!("query AlcovaScenes($page:Int!,$per:Int!){{findScenes(filter:{{page:$page,per_page:$per,sort:\"id\",direction:ASC}}){{count scenes{{
    id title code details director urls date production_date rating100 organized resume_time play_duration play_history o_history studio{{id}} tags{{id}} performers{{id}} paths{{screenshot}} {ID}
    files{{id path size mod_time created_at zip_file_id duration video_codec audio_codec format width height frame_rate bit_rate fingerprints{{type value}} parent_folder{{id path}}}}
    scene_markers{{id title seconds end_seconds primary_tag{{id}} tags{{id}} created_at updated_at}}}}}}}}")
}
fn performers() -> String {
    format!("query AlcovaPerformers($page:Int!,$per:Int!){{findPerformers(filter:{{page:$page,per_page:$per,sort:\"id\",direction:ASC}}){{count performers{{
    id name disambiguation urls gender birthdate ethnicity country eye_color height_cm measurements fake_tits penis_length circumcised career_start career_end tattoos piercings
    alias_list favorite tags{{id}} image_path rating100 details death_date hair_color weight ignore_auto_tag {ID}}}}}}}")
}
fn studios() -> String {
    format!("query AlcovaStudios($page:Int!,$per:Int!){{findStudios(filter:{{page:$page,per_page:$per,sort:\"id\",direction:ASC}}){{count studios{{
    id name urls parent_studio{{id}} aliases details image_path rating100 favorite ignore_auto_tag organized {ID}}}}}}}")
}
fn tags() -> String {
    format!("query AlcovaTags($page:Int!,$per:Int!){{findTags(filter:{{page:$page,per_page:$per,sort:\"id\",direction:ASC}}){{count tags{{
    id name sort_name description aliases favorite image_path ignore_auto_tag parents{{id}} {ID}}}}}}}")
}
const FILTERS: &str = "query AlcovaFilters{findSavedFilters{id name mode find_filter{q sort direction page per_page} object_filter ui_options}}";

/// How far reading has come: what, how many done, of how many.
pub type Progress<'a> = &'a (dyn Fn(&'static str, usize, usize) + Sync);

/// Every row of one kind, page by page. Stash mustn't change while it is read: then the count changes.
fn all(s: &Stash, query: &str, field: &str, what: &'static str, progress: Progress) -> Result<Vec<Value>> {
    let mut rows: Vec<Value> = vec![];
    let mut total = None;
    for page in 1.. {
        let mut answer = s.ask(query, json!({"page": page, "per": PAGE}))?;
        let found = answer["data"][field].take();
        let count = found["count"].as_u64().context("Stash didn't say how many there are")? as usize;
        ensure!(*total.get_or_insert(count) == count, "Stash changed while it was read. Try again.");
        let Value::Array(more) = found[match field { "findScenes" => "scenes", "findPerformers" => "performers", "findStudios" => "studios", _ => "tags" }].clone() else { bail!("Stash didn't send a list") };
        ensure!(!more.is_empty() || rows.len() >= count, "Stash sent fewer than it said");
        rows.extend(more);
        progress(what, rows.len().min(count), count);
        if rows.len() >= count { break; }
    }
    let ids: BTreeSet<&str> = rows.iter().filter_map(|r| r["id"].as_str()).collect();
    ensure!(ids.len() == rows.len(), "Stash changed while it was read. Try again.");
    Ok(rows)
}

fn text(v: &Value) -> Option<String> { v.as_str().map(String::from) }
fn int(v: &Value) -> Option<i64> { v.as_i64().or_else(|| v.as_str()?.parse().ok()) }
fn id(v: &Value) -> Result<i64> { int(v).context("Stash sent something without a number") }
/// A date Stash knows only partly comes as `2020` or `2020-05`. Its tables keep a whole date and how much of it is known.
fn date(v: &Value) -> (Option<String>, Option<i64>) {
    match v.as_str().map(str::trim) {
        Some(d) if d.len() == 4 => (Some(format!("{d}-01-01")), Some(2)),
        Some(d) if d.len() == 7 => (Some(format!("{d}-01")), Some(1)),
        Some(d) if !d.is_empty() => (Some(d.into()), Some(0)),
        _ => (None, None),
    }
}
/// Stash keeps a phash as a signed number, and gives it out in hexadecimal.
fn print(kind: &str, value: &str) -> rusqlite::types::Value {
    use rusqlite::types::Value as V;
    match kind { "phash" => u64::from_str_radix(value, 16).map_or_else(|_| V::Text(value.into()), |n| V::Integer(n as i64)), _ => V::Text(value.into()) }
}
fn folder_of(path: &str) -> Option<(&str, &str)> { path.rfind(['/', '\\']).map(|i| (&path[..i], &path[i + 1..])) }

/// Pictures by their address in Stash, read in parallel. Each is kept under its MD5, as Stash does.
struct Pictures<'a> { s: &'a Stash, want: Vec<String>, got: Mutex<HashMap<String, Vec<u8>>> }
impl Pictures<'_> {
    fn add(&mut self, url: &Value) -> Option<String> {
        let u = url.as_str()?;
        // Stash names a picture it made up itself, for something without one.
        if u.contains("default=true") { return None; }
        self.want.push(u.into());
        Some(u.into())
    }
    fn load(&self, progress: Progress) -> Result<()> {
        let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let work = || -> Result<()> {
            while let Some(u) = self.want.get(next.fetch_add(1, Relaxed)) {
                if let Some(b) = self.s.picture(u)? { self.got.lock().unwrap().insert(u.clone(), b); }
                let n = done.fetch_add(1, Relaxed) + 1;
                if n % 50 == 0 || n == self.want.len() { progress("pictures", n, self.want.len()); }
            }
            Ok(())
        };
        std::thread::scope(|s| (0..6).map(|_| s.spawn(work)).collect::<Vec<_>>().into_iter().try_for_each(|t| t.join().unwrap()))
    }
    /// Puts the picture in, and answers its name.
    fn put(&self, c: &Connection, url: &Option<String>) -> Result<Option<String>> {
        let Some(b) = url.as_ref().and_then(|u| self.got.lock().unwrap().get(u).cloned()) else { return Ok(None) };
        let sum: String = Md5::digest(&b).iter().map(|x| format!("{x:02x}")).collect();
        c.execute("INSERT INTO blobs SELECT ?1,?2 WHERE NOT EXISTS(SELECT 1 FROM blobs WHERE checksum=?1)", params![sum, b])?;
        Ok(Some(sum))
    }
}

/// What Stash's own backup gave: its database, and its pictures when they are files.
pub struct Backup { pub database: std::path::PathBuf, pub pictures: Option<std::path::PathBuf> }

/// Asks Stash for a backup of its database and downloads it into `dir`, named after `name`. A Stash since 0.31 puts
/// its pictures in the same zip; for an older one they are read one by one. Pictures already in `have` aren't read again:
/// a sync then asks for the database alone. None if this Stash can't make one.
pub fn backup(s: &Stash, dir: &Path, name: &str, have: Option<&Path>, progress: Progress) -> Result<Option<Backup>> {
    const ASK: &str = "mutation AlcovaBackup($input: BackupDatabaseInput!) { backupDatabase(input: $input) }";
    progress("backing up", 0, 0);
    let first = if have.is_some() { json!({"input": {"download": true}}) } else { json!({"input": {"download": true, "includeBlobs": true}}) };
    let link = match s.ask_slowly(ASK, first) {
        Ok(r) => r,
        // Older than 0.31: the database alone.
        Err(e) if e.to_string().contains("includeBlobs") => match s.ask_slowly(ASK, json!({"input": {"download": true}})) { Ok(r) => r, Err(e) => return refused(e) },
        Err(e) => return refused(e),
    };
    let Some(at) = link["data"]["backupDatabase"].as_str() else { return Ok(None) };
    let file = dir.join(format!("{name}.download"));
    let got = s.download(at, &file, &|done, of| progress("downloading", done as usize, of as usize));
    let out = got.and_then(|()| unpack(s, &file, dir, name, have, progress));
    let _ = std::fs::remove_file(&file);
    if out.is_err() { let _ = std::fs::remove_file(dir.join(format!("{name}.sqlite"))); let _ = std::fs::remove_dir_all(dir.join(format!("{name}-blobs"))); }
    out.map(Some)
}
/// A Stash that won't make a backup is read through its web API instead, except when the key is wrong.
fn refused(e: anyhow::Error) -> Result<Option<Backup>> {
    if e.downcast_ref::<crate::problem::Problem>().is_some_and(|p| p.field == Some("key")) { return Err(e); }
    tracing::info!("Stash made no backup, so it is read through its web API: {e:#}");
    Ok(None)
}

fn unpack(s: &Stash, file: &Path, dir: &Path, name: &str, have: Option<&Path>, progress: Progress) -> Result<Backup> {
    let database = dir.join(format!("{name}.sqlite"));
    let mut head = [0u8; 4];
    std::io::Read::read_exact(&mut std::fs::File::open(file)?, &mut head).context("Stash's backup is empty")?;
    if head != *b"PK\x03\x04" {
        std::fs::rename(file, &database)?;
        let pictures = dir.join(format!("{name}-blobs"));
        fetch_pictures(s, &database, &pictures, have, progress)?;
        return Ok(Backup { database, pictures: Some(pictures) });
    }
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(file)?)).context("Stash's backup isn't a zip it can read")?;
    let pictures = dir.join(format!("{name}-blobs"));
    let (mut found, of) = (false, z.len());
    for i in 0..of {
        let mut e = z.by_index(i)?;
        if e.is_dir() { continue; }
        // Stash made on Windows writes its own separators.
        let n = e.name()?.replace('\\', "/");
        let parts: Vec<&str> = n.trim_start_matches('/').split('/').collect();
        let to = match parts.as_slice() {
            ["blobs", a, b, h] if a.len() == 2 && b.len() == 2 && h.len() == 32 && h.bytes().all(|x| x.is_ascii_hexdigit()) && h.starts_with(&format!("{a}{b}")) => {
                let d = pictures.join(a).join(b);
                std::fs::create_dir_all(&d)?;
                d.join(h)
            }
            [one] if !found && !one.is_empty() && !one.starts_with('.') => { found = true; database.clone() }
            _ => { tracing::info!("left out of Stash's backup: {n}"); continue; }
        };
        std::io::copy(&mut e, &mut std::fs::File::create(&to)?)?;
        if i % 200 == 0 { progress("unpacking", i + 1, of); }
    }
    ensure!(found, "Stash's backup has no database in it");
    // Pictures Stash keeps in its database aren't in the zip, and need nothing more.
    Ok(Backup { database, pictures: Some(pictures) })
}

/// Reads through the web API the pictures an older Stash keeps as files, beside its backup, as Stash lays them out.
/// One that isn't what its name says is left out, and the move says it is missing.
fn fetch_pictures(s: &Stash, database: &Path, to: &Path, have: Option<&Path>, progress: Progress) -> Result<()> {
    let c = crate::db::read_only(database)?;
    let (mut want, mut seen): (Vec<(String, String)>, std::collections::HashSet<String>) = (vec![], Default::default());
    for (kind, table, column, path) in [("scene", "scenes", "cover_blob", "screenshot"), ("performer", "performers", "image_blob", "image"), ("studio", "studios", "image_blob", "image"), ("tag", "tags", "image_blob", "image")] {
        let sql = format!("SELECT min(t.id),b.checksum FROM {table} t JOIN blobs b ON b.checksum=t.{column} WHERE b.blob IS NULL GROUP BY b.checksum");
        for r in c.prepare(&sql)?.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (id, h) = r?;
            if h.len() != 32 || !h.bytes().all(|b| b.is_ascii_hexdigit()) || have.is_some_and(|d| crate::stash::picture(d, &h).exists()) || !seen.insert(h.clone()) { continue; }
            want.push((format!("/{kind}/{id}/{path}"), h));
        }
    }
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let work = || -> Result<()> {
        while let Some((at, h)) = want.get(next.fetch_add(1, Relaxed)) {
            if let Some(b) = s.picture(at)? && Md5::digest(&b).iter().map(|x| format!("{x:02x}")).collect::<String>() == *h {
                let d = to.join(&h[..2]).join(&h[2..4]);
                std::fs::create_dir_all(&d)?;
                std::fs::write(d.join(h), b)?;
            }
            let n = done.fetch_add(1, Relaxed) + 1;
            if n % 50 == 0 || n == want.len() { progress("pictures", n, want.len()); }
        }
        Ok(())
    };
    std::thread::scope(|sc| (0..6).map(|_| sc.spawn(work)).collect::<Vec<_>>().into_iter().try_for_each(|t| t.join().unwrap()))
}

/// Reads all of Stash's library into a new database at `to`, laid out like Stash's own.
pub fn snapshot(s: &Stash, to: &Path, progress: Progress) -> Result<()> {
    let look = s.ask(LOOK, json!({}))?;
    let roots: Vec<String> = look["data"]["configuration"]["general"]["stashes"].as_array().into_iter().flatten()
        .filter(|f| f["excludeVideo"] != true).filter_map(|f| text(&f["path"])).map(|p| p.trim_end_matches(['/', '\\']).to_string()).collect();
    ensure!(!roots.is_empty(), "Stash didn't say which folders it has");
    let tags = all(s, &tags(), "findTags", "tags", progress)?;
    let studios = all(s, &studios(), "findStudios", "studios", progress)?;
    let performers = all(s, &performers(), "findPerformers", "performers", progress)?;
    let scenes = all(s, &scenes(), "findScenes", "scenes", progress)?;
    let filters = s.ask(FILTERS, json!({}))?["data"]["findSavedFilters"].take();

    let mut pics = Pictures { s, want: vec![], got: Mutex::new(HashMap::new()) };
    let covers: Vec<_> = scenes.iter().map(|r| pics.add(&r["paths"]["screenshot"])).collect();
    let faces: Vec<_> = performers.iter().map(|r| pics.add(&r["image_path"])).collect();
    let logos: Vec<_> = studios.iter().map(|r| pics.add(&r["image_path"])).collect();
    let marks: Vec<_> = tags.iter().map(|r| pics.add(&r["image_path"])).collect();
    pics.load(progress)?;

    let _ = std::fs::remove_file(to);
    let mut c = Connection::open(to)?;
    c.execute_batch(include_str!("../fixtures/stash.sql"))?;
    let tx = c.transaction()?;
    tx.execute("INSERT INTO schema_migrations VALUES(?1)", [TABLES])?;
    let extra = |kind: &str, item: i64, r: &Value| -> Result<()> {
        for (n, u) in r["urls"].as_array().into_iter().flatten().filter_map(|u| u.as_str()).enumerate() { tx.execute(&format!("INSERT INTO {kind}_urls VALUES(?1,?2,?3)"), params![item, n as i64, u])?; }
        for a in r[if kind == "performer" { "alias_list" } else { "aliases" }].as_array().into_iter().flatten().filter_map(|a| a.as_str()) { tx.execute(&format!("INSERT INTO {kind}_aliases VALUES(?1,?2)"), params![item, a])?; }
        for x in r["stash_ids"].as_array().into_iter().flatten() { tx.execute(&format!("INSERT INTO {kind}_stash_ids VALUES(?1,?2,?3,?4)"), params![item, text(&x["endpoint"]), text(&x["stash_id"]), text(&x["updated_at"])])?; }
        for (f, v) in r["custom_fields"].as_object().into_iter().flatten() {
            let v = match v { Value::Number(n) if n.is_i64() => rusqlite::types::Value::Integer(n.as_i64().unwrap()), Value::Number(n) => rusqlite::types::Value::Real(n.as_f64().unwrap_or_default()), Value::String(t) => rusqlite::types::Value::Text(t.clone()), Value::Bool(b) => rusqlite::types::Value::Integer(*b as i64), x => rusqlite::types::Value::Text(x.to_string()) };
            tx.execute(&format!("INSERT INTO {kind}_custom_fields VALUES(?1,?2,?3)"), params![item, f, v])?;
        }
        Ok(())
    };
    for (r, pic) in tags.iter().zip(&marks) {
        let i = id(&r["id"])?;
        tx.execute("INSERT INTO tags(id,name,created_at,updated_at,ignore_auto_tag,description,image_blob,favorite,sort_name) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![i, text(&r["name"]), text(&r["created_at"]), text(&r["updated_at"]), r["ignore_auto_tag"].as_bool(), text(&r["description"]), pics.put(&tx, pic)?, r["favorite"].as_bool(), text(&r["sort_name"])])?;
        for p in r["parents"].as_array().into_iter().flatten() { tx.execute("INSERT INTO tags_relations VALUES(?1,?2)", params![id(&p["id"])?, i])?; }
        extra("tag", i, r)?;
    }
    for (r, pic) in studios.iter().zip(&logos) {
        let i = id(&r["id"])?;
        tx.execute("INSERT INTO studios(id,name,parent_id,created_at,updated_at,details,rating,ignore_auto_tag,image_blob,favorite,organized) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![i, text(&r["name"]), int(&r["parent_studio"]["id"]), text(&r["created_at"]), text(&r["updated_at"]), text(&r["details"]), int(&r["rating100"]), r["ignore_auto_tag"].as_bool(), pics.put(&tx, pic)?, r["favorite"].as_bool(), r["organized"].as_bool()])?;
        extra("studio", i, r)?;
    }
    for (r, pic) in performers.iter().zip(&faces) {
        let i = id(&r["id"])?;
        let ((born, bp), (died, dp), (from, fp), (to, tp)) = (date(&r["birthdate"]), date(&r["death_date"]), date(&r["career_start"]), date(&r["career_end"]));
        tx.execute("INSERT INTO performers(id,name,disambiguation,gender,birthdate,birthdate_precision,ethnicity,country,eye_color,height,measurements,fake_tits,tattoos,piercings,favorite,created_at,updated_at,details,death_date,death_date_precision,hair_color,weight,rating,ignore_auto_tag,penis_length,circumcised,career_start,career_start_precision,career_end,career_end_precision,image_blob)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31)",
            params![i, text(&r["name"]), text(&r["disambiguation"]), text(&r["gender"]), born, bp, text(&r["ethnicity"]), text(&r["country"]), text(&r["eye_color"]), int(&r["height_cm"]), text(&r["measurements"]), text(&r["fake_tits"]), text(&r["tattoos"]), text(&r["piercings"]),
                r["favorite"].as_bool(), text(&r["created_at"]), text(&r["updated_at"]), text(&r["details"]), died, dp, text(&r["hair_color"]), int(&r["weight"]), int(&r["rating100"]), r["ignore_auto_tag"].as_bool(), r["penis_length"].as_f64(), text(&r["circumcised"]), from, fp, to, tp, pics.put(&tx, pic)?])?;
        for t in r["tags"].as_array().into_iter().flatten() { tx.execute("INSERT INTO performers_tags VALUES(?1,?2)", params![i, id(&t["id"])?])?; }
        extra("performer", i, r)?;
    }
    // Stash's folders, as far as its files tell. Folders with nothing in them don't matter to the move.
    let mut folders: BTreeMap<String, Option<i64>> = roots.iter().map(|r| (r.clone(), None)).collect();
    for f in scenes.iter().flat_map(|r| r["files"].as_array().into_iter().flatten()) {
        let path = text(&f["path"]).context("a file without a path")?;
        let (dir, _) = folder_of(&path).context("a file without a folder")?;
        folders.insert(dir.into(), int(&f["parent_folder"]["id"]));
    }
    let mut next = folders.values().flatten().max().copied().unwrap_or(0);
    let mut ids: BTreeMap<String, i64> = BTreeMap::new();
    let root_of = |p: &str| roots.iter().filter(|r| p == r.as_str() || p.starts_with(r.as_str()) && p[r.len()..].starts_with(['/', '\\'])).max_by_key(|r| r.len()).cloned();
    let known: Vec<String> = folders.keys().cloned().collect();
    for p in known {
        // Every folder between it and the folder of the library it is in.
        let root = root_of(&p).unwrap_or_else(|| p.clone());
        let mut at = p.as_str();
        while at.len() > root.len() { folders.entry(at.into()).or_insert(None); at = folder_of(at).map_or(root.as_str(), |x| x.0); }
        folders.entry(root).or_insert(None);
    }
    for (p, i) in &folders { ids.insert(p.clone(), i.unwrap_or_else(|| { next += 1; next })); }
    for (p, i) in &ids {
        let parent = if roots.contains(p) || root_of(p).is_none() { None } else { folder_of(p).and_then(|x| ids.get(x.0)).copied() };
        tx.execute("INSERT INTO folders(id,basename,path,parent_folder_id) VALUES(?1,?2,?3,?4)", params![i, folder_of(p).map_or(p.as_str(), |x| x.1), p, parent])?;
    }
    let mut files = BTreeSet::new();
    for (r, pic) in scenes.iter().zip(&covers) {
        let i = id(&r["id"])?;
        let (when, wp) = date(&r["date"]);
        let (made, mp) = date(&r["production_date"]);
        tx.execute("INSERT INTO scenes(id,title,details,date,rating,studio_id,organized,created_at,updated_at,code,director,resume_time,play_duration,cover_blob,date_precision,production_date,production_date_precision) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
            params![i, text(&r["title"]), text(&r["details"]), when, int(&r["rating100"]), int(&r["studio"]["id"]), r["organized"].as_bool(), text(&r["created_at"]), text(&r["updated_at"]), text(&r["code"]), text(&r["director"]), r["resume_time"].as_f64(), r["play_duration"].as_f64(), pics.put(&tx, pic)?, wp, made, mp])?;
        for (n, f) in r["files"].as_array().into_iter().flatten().enumerate() {
            let file = id(&f["id"])?;
            // A file can belong to more than one scene in Stash; its details are the same each time.
            if files.insert(file) {
                let path = text(&f["path"]).unwrap_or_default();
                let (dir, name) = folder_of(&path).context("a file without a folder")?;
                tx.execute("INSERT INTO files(id,basename,zip_file_id,parent_folder_id,size,mod_time,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?7)", params![file, name, int(&f["zip_file_id"]), ids[dir], int(&f["size"]), text(&f["mod_time"]), text(&f["created_at"])])?;
                tx.execute("INSERT INTO video_files(file_id,duration,video_codec,format,audio_codec,width,height,frame_rate,bit_rate) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                    params![file, f["duration"].as_f64(), text(&f["video_codec"]), text(&f["format"]), text(&f["audio_codec"]), int(&f["width"]), int(&f["height"]), f["frame_rate"].as_f64(), int(&f["bit_rate"])])?;
                for p in f["fingerprints"].as_array().into_iter().flatten() {
                    let (kind, value) = (p["type"].as_str().unwrap_or_default(), p["value"].as_str().unwrap_or_default());
                    tx.execute("INSERT INTO files_fingerprints VALUES(?1,?2,?3)", params![file, kind, print(kind, value)])?;
                }
            }
            tx.execute("INSERT INTO scenes_files VALUES(?1,?2,?3)", params![i, file, n == 0])?;
        }
        for t in r["tags"].as_array().into_iter().flatten() { tx.execute("INSERT INTO scenes_tags VALUES(?1,?2)", params![i, id(&t["id"])?])?; }
        for p in r["performers"].as_array().into_iter().flatten() { tx.execute("INSERT INTO performers_scenes VALUES(?1,?2)", params![id(&p["id"])?, i])?; }
        for at in r["play_history"].as_array().into_iter().flatten() { tx.execute("INSERT INTO scenes_view_dates VALUES(?1,?2)", params![i, at.as_str()])?; }
        for at in r["o_history"].as_array().into_iter().flatten() { tx.execute("INSERT INTO scenes_o_dates VALUES(?1,?2)", params![i, at.as_str()])?; }
        for m in r["scene_markers"].as_array().into_iter().flatten() {
            let mark = id(&m["id"])?;
            tx.execute("INSERT INTO scene_markers(id,title,seconds,primary_tag_id,scene_id,created_at,updated_at,end_seconds) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![mark, text(&m["title"]), m["seconds"].as_f64(), int(&m["primary_tag"]["id"]), i, text(&m["created_at"]), text(&m["updated_at"]), m["end_seconds"].as_f64()])?;
            for t in m["tags"].as_array().into_iter().flatten() { tx.execute("INSERT INTO scene_markers_tags VALUES(?1,?2)", params![mark, id(&t["id"])?])?; }
        }
        extra("scene", i, r)?;
    }
    for (n, f) in filters.as_array().into_iter().flatten().enumerate() {
        let object = match &f["object_filter"] { Value::Null => None, v => Some(v.to_string()) };
        tx.execute("INSERT INTO saved_filters(id,name,mode,find_filter,object_filter,ui_options) VALUES(?1,?2,?3,?4,?5,?6)",
            params![int(&f["id"]).unwrap_or(n as i64 + 1), text(&f["name"]), text(&f["mode"]), f["find_filter"].to_string(), object, f["ui_options"].to_string()])?;
    }
    // Kinds the move leaves in the archive: they only need to be counted.
    let stats = &look["data"]["stats"];
    for n in 1..=int(&stats["group_count"]).unwrap_or(0) { tx.execute("INSERT INTO groups VALUES(?1,'')", [n])?; }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_dates_and_fingerprints_read_as_stash_keeps_them() {
        assert_eq!(date(&json!("2020")), (Some("2020-01-01".into()), Some(2)));
        assert_eq!(date(&json!("2020-05")), (Some("2020-05-01".into()), Some(1)));
        assert_eq!(date(&json!("2020-05-06")), (Some("2020-05-06".into()), Some(0)));
        assert_eq!(date(&json!("")), (None, None));
        assert_eq!(print("phash", "fffffffffffffffe"), rusqlite::types::Value::Integer(-2));
        assert_eq!(print("phash", "nonsense"), rusqlite::types::Value::Text("nonsense".into()));
        assert_eq!(folder_of("C:\\videos\\a.mp4"), Some(("C:\\videos", "a.mp4")));
    }
}
