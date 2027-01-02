//! The move from Stash. It only reads from Stash, fills an empty Alcova, compares every value afterwards, and puts
//! the result in place only if nothing differs.
use crate::{db, filters, measure};
use anyhow::{Context, Result, bail, ensure};
use md5::{Digest, Md5};
use rusqlite::{Connection, OptionalExtension, functions::FunctionFlags, params};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

/// The version of Stash's tables this was written for and tested with.
pub const STASH_TABLES: i64 = 86;

pub struct Options {
    pub database: PathBuf,
    /// Stash's `blobs` folder, unless it keeps pictures in its database.
    pub pictures: Option<PathBuf>,
    /// Whether they are copied.
    pub keep: Keep,
    /// Pictures that are known to be there, with their size. 0 for one Stash turned out not to have.
    pub known: std::collections::HashMap<String, i64>,
    /// Where folders are called something else here than in Stash, as when one of them runs in a container.
    pub map: Vec<(String, String)>,
    /// Tags whose description contains one of these are left behind.
    pub leave: Vec<String>,
    /// Who gets the ratings, favourites, history and filters.
    pub owner: String,
}

/// What happens to pictures that Stash keeps in a folder. Those in its database are always copied.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Keep { #[default] Copy, /** They stay in Stash's folder and are shown from there */ There, /** The same, but only a few are looked for now. The rest have no size yet, and get one from `stash_pictures::bring` */ Trust, /** They come later, from Stash's web address */ Later }

#[derive(Serialize, Debug, Default)]
pub struct Look {
    pub counts: BTreeMap<&'static str, i64>,
    pub folders: Vec<Folder>,
    /// Tags that say a plugin made them, by what they say.
    pub plugin_tags: BTreeMap<String, i64>,
    pub warnings: Vec<String>,
}
#[derive(Serialize, Debug)]
pub struct Folder { pub in_stash: String, pub here: String, pub tried: usize, pub found: usize }

#[derive(Serialize, Debug, Default)]
pub struct Report {
    pub moved: BTreeMap<String, i64>,
    pub checks: usize,
    pub left_behind: BTreeMap<String, Vec<String>>,
    /// Tables that have no place yet, with their rows. They stay in the archive.
    pub archived: BTreeMap<String, i64>,
    pub archive: String,
}

fn one<T: rusqlite::types::FromSql>(c: &Connection, sql: &str) -> Result<T> {
    c.query_row(sql, [], |r| r.get(0)).with_context(|| sql.to_string())
}
fn list(c: &Connection, sql: &str) -> Result<Vec<String>> {
    Ok(c.prepare(sql).with_context(|| sql.to_string())?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}
pub fn here(map: &[(String, String)], path: &str) -> String {
    let fits = |from: &str| path == from || path.strip_prefix(from).is_some_and(|r| r.starts_with('/'));
    match map.iter().filter(|(from, _)| fits(from)).max_by_key(|(from, _)| from.len()) {
        Some((from, to)) => format!("{to}{}", &path[from.len()..]),
        None => path.into(),
    }
}
const ROOTS: &str = "SELECT path FROM folders WHERE parent_folder_id IS NULL AND zip_file_id IS NULL ORDER BY path";

/// Stash's own folders, each with a few files from all over it: their paths there and their sizes.
pub fn some_files(c: &Connection) -> Result<Vec<(String, Vec<(String, i64)>)>> {
    list(c, ROOTS)?.into_iter().map(|root| {
        let some = c.prepare("SELECT d.path||'/'||f.basename,f.size FROM files f JOIN video_files v ON v.file_id=f.id JOIN folders d ON d.id=f.parent_folder_id
            WHERE f.zip_file_id IS NULL AND (d.path=?1 OR substr(d.path,1,length(?1)+1)=?1||'/') ORDER BY (f.id*7919)%10007 LIMIT 100")?
            .query_map([&root], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok((root, some))
    }).collect()
}

/// What is there and what would go wrong. Changes nothing.
pub fn look(o: &Options) -> Result<Look> {
    let c = db::read_only(&o.database)?;
    let version: i64 = one(&c, "SELECT version FROM schema_migrations").context("this isn't a Stash database")?;
    ensure!(version >= STASH_TABLES, "this database is from an older Stash (tables {version}, {STASH_TABLES} needed): update Stash and start it once, then try again");
    let mut l = Look::default();
    if version > STASH_TABLES {
        l.warnings.push(format!("Stash is newer (tables {version}) than this was tested with ({STASH_TABLES}). Every value is still compared after the move."));
    }
    for (what, sql) in [("scenes", "scenes"), ("performers", "performers"), ("studios", "studios"), ("tags", "tags"), ("markers", "scene_markers"), ("files", "video_files"), ("pictures", "blobs"), ("saved filters", "saved_filters"), ("plays", "scenes_view_dates")] {
        l.counts.insert(what, one(&c, &format!("SELECT count(*) FROM {sql}"))?);
    }
    // A few files from all over a folder tell whether it is the right one.
    for (root, some) in some_files(&c)? {
        let to = here(&o.map, &root);
        let found = some.iter().filter(|(p, size)| std::fs::metadata(here(&o.map, p)).is_ok_and(|m| m.len() as i64 == *size)).count();
        if found * 10 < some.len() * 9 {
            l.warnings.push(format!("Only {found} of {} files tried are in {to}. If the folder has another name here, say so with --map {root}=/its/name/here", some.len()));
        }
        l.folders.push(Folder { in_stash: root, here: to, tried: some.len(), found });
    }
    let made = regex::Regex::new(r"(?i)\[managed by:\s*([^\]\n]+)\]")?;
    for d in list(&c, "SELECT description FROM tags WHERE description LIKE '%[managed by:%'")? {
        if let Some(g) = made.captures(&d) { *l.plugin_tags.entry(g[1].trim().into()).or_default() += 1; }
    }
    let outside: i64 = one(&c, "SELECT count(*) FROM blobs WHERE blob IS NULL")?;
    match &o.pictures {
        None if outside > 0 => l.warnings.push(format!("{outside} pictures are in Stash's blobs folder: say where that is with --pictures")),
        Some(p) if !p.is_dir() => l.warnings.push(format!("there is no folder {}", p.display())),
        _ => {}
    }
    Ok(l)
}

/// Moves everything into `data`, which must not have a database yet.
pub fn run(o: &Options, data: &Path, say: &(dyn Fn(String) + Sync)) -> Result<Report> {
    let dest = data.join("alcova.db");
    ensure!(!dest.exists(), "{} already exists, and the move needs an Alcova without a library. Give it another folder with --data, or remove that file if there is nothing in it yet", dest.display());
    look(o)?;
    std::fs::create_dir_all(data.join("archive"))?;
    // Work from a complete copy, so a running Stash can't change things halfway.
    say("Copying Stash's database".into());
    let archive = data.join("archive").join(format!("stash-{}.sqlite", db::now()));
    db::copy(&db::read_only(&o.database)?, &archive)?;
    let made = fill(o, data, &archive, &dest, say);
    if made.is_err() {
        // The pictures may stay: they are complete, and a second try skips them.
        let _ = std::fs::remove_file(&archive);
    }
    made
}

fn fill(o: &Options, data: &Path, archive: &Path, dest: &Path, say: &(dyn Fn(String) + Sync)) -> Result<Report> {
    let part = data.join("alcova.db.part");
    let report = stage(o, &data.join("pictures"), archive, &part, say)?;
    std::fs::write(archive.with_extension("report.json"), serde_json::to_string_pretty(&report)?)?;
    std::fs::rename(&part, dest)?;
    Ok(report)
}

/// Makes a whole Alcova database at `part` from a copy of Stash's, with Stash's numbers, and compares every value with
/// it. The move puts it in place; connecting to Stash copies it into a library that is in use.
pub fn stage(o: &Options, pictures_in: &Path, archive: &Path, part: &Path, say: &(dyn Fn(String) + Sync)) -> Result<Report> {
    let _ = std::fs::remove_file(part);
    let mut c = Connection::open(part)?;
    c.execute_batch("PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF; PRAGMA cache_size=-200000;")?;
    db::upgrade(&mut c, None)?;
    attach(&c, archive)?;
    functions(&c, &o.map)?;
    let mut report = Report { archive: archive.display().to_string(), ..Default::default() };
    c.execute_batch("CREATE TEMP TABLE gone(id INTEGER PRIMARY KEY)")?;
    for text in &o.leave {
        ensure!(!text.trim().is_empty(), "leaving tags behind needs some text to look for");
        c.execute("INSERT OR IGNORE INTO gone SELECT id FROM s.tags WHERE instr(lower(description),lower(?1))>0", [text])?;
    }
    report.left_behind.insert("tags".into(), list(&c, "SELECT name FROM s.tags WHERE id IN gone ORDER BY name")?);

    let lost = pictures(o, &c, pictures_in, say)?;
    say("Moving the library".into());
    let tx = c.transaction()?;
    tx.execute_batch("CREATE TEMP TABLE lost(hash TEXT PRIMARY KEY)")?;
    for h in &lost { tx.execute("INSERT INTO lost VALUES(?1)", [h])?; }
    tx.execute("INSERT INTO people(id,name,role,can_edit,created_at) VALUES(1,?1,'admin',1,?2)", params![o.owner, db::now()])?;
    tx.execute_batch(&statements()).context("moving the library")?;
    report.left_behind.insert("pictures missing in Stash".into(), lost);
    report.left_behind.insert("saved filters".into(), saved_filters(&tx)?);
    report.left_behind.insert("measurements kept as text only".into(), list(&tx, "SELECT measurements FROM main.performers WHERE measurements IS NOT NULL AND bust IS NULL")?);
    tx.commit()?;

    say("Comparing with Stash".into());
    report.checks = compare(&c)?;
    for t in ["scenes", "performers", "studios", "tags", "markers", "files", "pictures", "history", "saved_filters", "external_ids", "links"] {
        report.moved.insert(t.into(), one(&c, &format!("SELECT count(*) FROM main.{t}"))?);
    }
    for t in list(&c, "SELECT name FROM s.sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY 1")? {
        let n: i64 = one(&c, &format!("SELECT count(*) FROM s.\"{t}\""))?;
        if n > 0 && !MOVED.contains(&t.as_str()) { report.archived.insert(t, n); }
    }
    c.execute_batch("DETACH s; ANALYZE main; PRAGMA main.journal_mode=WAL;")?;
    c.close().map_err(|(_, e)| e)?;
    // Windows only does this for a file opened for writing.
    std::fs::OpenOptions::new().write(true).open(part)?.sync_all()?;
    Ok(report)
}

/// Stash's tables with rows that have no place here yet, with how many.
pub fn archived(c: &Connection) -> Result<BTreeMap<String, i64>> {
    let mut out = BTreeMap::new();
    for t in list(c, "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY 1")? {
        if MOVED.contains(&t.as_str()) { continue; }
        let n: i64 = one(c, &format!("SELECT count(*) FROM \"{t}\""))?;
        if n > 0 { out.insert(t, n); }
    }
    Ok(out)
}

/// Beside our database, the copy of Stash's, in a way that can't write to it.
fn attach(c: &Connection, archive: &Path) -> Result<()> {
    let path = crate::system::in_address(archive.to_str().context("the data folder's name isn't readable text")?);
    c.execute("ATTACH ?1 AS s", [format!("file:{path}?mode=ro")])?;
    Ok(())
}

fn functions(c: &Connection, map: &[(String, String)]) -> Result<()> {
    let pure = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    // Stash keeps a full date and beside it how much of that is known: 0 the day, 1 the month, 2 the year.
    c.create_scalar_function("known", 2, pure, |x| {
        let keep = match x.get::<Option<i64>>(1)? { Some(2) => 4, Some(1) => 7, _ => 10 };
        Ok(x.get::<Option<String>>(0)?.filter(|d| !d.is_empty()).map(|d| d.chars().take(keep).collect::<String>()))
    })?;
    c.create_scalar_function("measure", 2, pure, |x| {
        let m = x.get::<Option<String>>(0)?.and_then(|t| measure::read(&t)).unwrap_or_default();
        use rusqlite::types::Value as V;
        let n = |v: Option<i64>| v.map_or(V::Null, V::Integer);
        Ok(match x.get::<i64>(1)? { 0 => n(m.bust), 1 => m.cup.map_or(V::Null, V::Text), 2 => n(m.waist), _ => n(m.hips) })
    })?;
    let map = map.to_vec();
    c.create_scalar_function("here", 1, pure, move |x| Ok(here(&map, &x.get::<String>(0)?)))?;
    Ok(())
}

const MOVED: &[&str] = &["blobs", "files", "files_fingerprints", "folders", "video_files", "performers", "performers_scenes", "performers_tags", "performer_aliases", "performer_custom_fields",
    "performer_stash_ids", "performer_urls", "saved_filters", "scene_custom_fields", "scene_markers", "scene_markers_tags", "scene_stash_ids", "scene_urls", "scenes", "scenes_files", "scenes_o_dates",
    "scenes_tags", "scenes_view_dates", "schema_migrations", "studio_aliases", "studio_custom_fields", "studio_stash_ids", "studio_urls", "studios", "tag_aliases", "tag_custom_fields", "tag_stash_ids", "tags", "tags_relations"];
/// The tables every kind has, and how many values of a name Stash has for them.
const KINDS: [&str; 4] = ["scene", "performer", "studio", "tag"];

/// Fields by where they come from: ours, then Stash's. They are used to move and again to compare.
const SCENE: &[(&str, &str)] = &[("title", "nullif(title,'')"), ("date", "known(date,date_precision)"), ("production_date", "known(production_date,production_date_precision)"), ("code", "nullif(code,'')"), ("director", "nullif(director,'')"),
    ("details", "nullif(details,'')"), ("studio_id", "studio_id"), ("organized", "organized"), ("cover", "iif(cover_blob IN lost,NULL,cover_blob)"), ("created_at", "unixepoch(created_at)"), ("updated_at", "unixepoch(updated_at)")];
const PERFORMER: &[(&str, &str)] = &[("name", "name"), ("disambiguation", "nullif(disambiguation,'')"), ("gender", "nullif(gender,'')"), ("birthdate", "known(birthdate,birthdate_precision)"), ("death_date", "known(death_date,death_date_precision)"),
    ("career_start", "known(career_start,career_start_precision)"), ("career_end", "known(career_end,career_end_precision)"), ("country", "nullif(country,'')"), ("ethnicity", "nullif(ethnicity,'')"), ("eye_color", "nullif(eye_color,'')"),
    ("hair_color", "nullif(hair_color,'')"), ("height_cm", "nullif(height,0)"), ("weight_kg", "nullif(weight,0)"), ("measurements", "nullif(measurements,'')"), ("bust", "measure(measurements,0)"), ("cup", "measure(measurements,1)"),
    ("waist", "measure(measurements,2)"), ("hips", "measure(measurements,3)"), ("breast_type", "nullif(fake_tits,'')"), ("penis_length_cm", "penis_length"), ("circumcised", "nullif(circumcised,'')"), ("tattoos", "nullif(tattoos,'')"),
    ("piercings", "nullif(piercings,'')"), ("details", "nullif(details,'')"), ("picture", "iif(image_blob IN lost,NULL,image_blob)"), ("created_at", "unixepoch(created_at)"), ("updated_at", "unixepoch(updated_at)")];
const STUDIO: &[(&str, &str)] = &[("name", "name"), ("parent_id", "parent_id"), ("details", "nullif(details,'')"), ("picture", "iif(image_blob IN lost,NULL,image_blob)"), ("created_at", "unixepoch(created_at)"), ("updated_at", "unixepoch(updated_at)")];
const TAG: &[(&str, &str)] = &[("name", "name"), ("sort_name", "nullif(sort_name,'')"), ("details", "nullif(description,'')"), ("picture", "iif(image_blob IN lost,NULL,image_blob)"), ("created_at", "unixepoch(created_at)"), ("updated_at", "unixepoch(updated_at)")];
const FILE: &[(&str, &str)] = &[("folder_id", "f.parent_folder_id"), ("name", "f.basename"), ("size", "f.size"), ("mtime_ns", "unixepoch(f.mod_time)*1000000000"), ("added_at", "unixepoch(f.created_at)"), ("duration", "v.duration"),
    ("container", "v.format"), ("video_codec", "v.video_codec"), ("audio_codec", "v.audio_codec"), ("width", "v.width"), ("height", "v.height"), ("frame_rate", "v.frame_rate"), ("bit_rate", "v.bit_rate")];
const FILES: &str = "s.files f JOIN s.video_files v ON v.file_id=f.id WHERE f.zip_file_id IS NULL";
const ROOT_OF: &str = "(SELECT r.id FROM main.roots r WHERE f.path=r.was OR substr(f.path,1,length(r.was)+1)=r.was||'/' ORDER BY length(r.was) DESC LIMIT 1)";

fn fields(f: &[(&str, &str)]) -> (String, String) {
    (f.iter().map(|x| x.0).collect::<Vec<_>>().join(","), f.iter().map(|x| x.1).collect::<Vec<_>>().join(","))
}

/// Pairs of what we have and what Stash has, for everything that is copied row by row.
fn rows() -> Vec<(String, String, String)> {
    let mut v: Vec<(String, String, String)> = vec![];
    let mut add = |table: &str, ours: &str, theirs: String| v.push((table.into(), ours.into(), theirs));
    let (o, t) = fields(FILE);
    add("files", &format!("id,{o}"), format!("SELECT f.id,{t} FROM {FILES}"));
    add("fingerprints", "file_id,type,value", format!("SELECT file_id,type,iif(type='phash',printf('%016x',fingerprint),CAST(fingerprint AS TEXT)) FROM s.files_fingerprints WHERE file_id IN (SELECT f.id FROM {FILES})"));
    for (table, f, rest) in [("studios", STUDIO, ""), ("tags", TAG, " WHERE id NOT IN gone"), ("performers", PERFORMER, ""), ("scenes", SCENE, "")] {
        let (o, t) = fields(f);
        add(table, &format!("id,{o}"), format!("SELECT id,{t} FROM s.{table}{rest}"));
    }
    add("tag_parents", "parent_id,child_id", "SELECT parent_id,child_id FROM s.tags_relations WHERE parent_id NOT IN gone AND child_id NOT IN gone".into());
    add("scene_files", "file_id,scene_id", format!("SELECT file_id,scene_id FROM s.scenes_files WHERE file_id IN (SELECT f.id FROM {FILES})"));
    add("scene_tags", "scene_id,tag_id", "SELECT scene_id,tag_id FROM s.scenes_tags WHERE tag_id NOT IN gone ORDER BY 1,2".into());
    add("scene_performers", "scene_id,performer_id", "SELECT scene_id,performer_id FROM s.performers_scenes ORDER BY 1,2".into());
    add("performer_tags", "performer_id,tag_id", "SELECT performer_id,tag_id FROM s.performers_tags WHERE tag_id NOT IN gone ORDER BY 1,2".into());
    add("markers", "id,scene_id,seconds,end_seconds,title,tag_id,created_at", "SELECT id,scene_id,seconds,end_seconds,nullif(title,''),iif(primary_tag_id IN gone,NULL,primary_tag_id),unixepoch(created_at) FROM s.scene_markers".into());
    add("marker_tags", "marker_id,tag_id", "SELECT DISTINCT scene_marker_id,tag_id FROM s.scene_markers_tags WHERE tag_id NOT IN gone".into());
    add("history", "profile_id,scene_id,what,at", "SELECT 1,scene_id,'play',unixepoch(view_date) FROM s.scenes_view_dates UNION ALL SELECT 1,scene_id,'o',unixepoch(o_date) FROM s.scenes_o_dates".into());
    add("progress", "profile_id,scene_id,resume_at,watched,updated_at", "SELECT 1,id,coalesce(resume_time,0),coalesce(play_duration,0),unixepoch(updated_at) FROM s.scenes WHERE coalesce(resume_time,0)>0 OR coalesce(play_duration,0)>0".into());
    for k in KINDS {
        let keep = if k == "tag" { " AND tag_id NOT IN gone" } else { "" };
        // Other names that only differ in capitals are the same name to us.
        if k != "scene" { add("aliases", "kind,item,alias", format!("SELECT '{k}',{k}_id,min(alias) FROM s.{k}_aliases WHERE alias<>''{keep} GROUP BY {k}_id,alias COLLATE NOCASE")); }
        if k != "tag" { add("links", "kind,item,position,url", format!("SELECT '{k}',{k}_id,row_number() OVER (PARTITION BY {k}_id ORDER BY position,url)-1,url FROM s.{k}_urls WHERE url<>''")); }
        add("external_ids", "kind,item,service,id,updated_at", format!("SELECT '{k}',{k}_id,endpoint,stash_id,unixepoch(updated_at) FROM s.{k}_stash_ids WHERE 1{keep}"));
        add("custom_fields", "kind,item,field,value", format!("SELECT '{k}',{k}_id,field,value FROM s.{k}_custom_fields WHERE 1{keep}"));
        let table = format!("{k}s");
        if k != "tag" { add("ratings", "profile_id,kind,item,rating", format!("SELECT 1,'{k}',id,rating FROM s.{table} WHERE rating BETWEEN 1 AND 100")); }
        if k != "scene" { add("favorites", "profile_id,kind,item", format!("SELECT 1,'{k}',id FROM s.{table} WHERE favorite{}", if k == "tag" { " AND id NOT IN gone" } else { "" })); }
    }
    v
}

fn statements() -> String {
    let mut s = String::from("INSERT INTO libraries(id,name) VALUES(1,'Main'); ALTER TABLE main.roots ADD COLUMN was TEXT;
        INSERT INTO main.roots(library_id,path,was) SELECT 1,here(path),path FROM s.folders WHERE parent_folder_id IS NULL AND zip_file_id IS NULL ORDER BY path;");
    s += &format!("INSERT INTO main.folders(id,root_id,path) SELECT f.id,r.id,ltrim(substr(f.path,length(r.was)+1),'/') FROM s.folders f JOIN main.roots r ON r.id={ROOT_OF} WHERE f.zip_file_id IS NULL;");
    for (table, ours, theirs) in rows() { s += &format!("INSERT INTO main.{table}({ours}) {theirs};\n"); }
    // Of several files, the one Stash plays.
    s += "UPDATE main.scenes SET file_id=(SELECT x.file_id FROM s.scenes_files x JOIN main.files f ON f.id=x.file_id WHERE x.scene_id=scenes.id ORDER BY x.\"primary\" DESC,x.file_id LIMIT 1);
        ALTER TABLE main.roots DROP COLUMN was;";
    // Nobody can tell which of Stash's values were typed, so lookups leave them alone. Empty fields have no source and stay open.
    for (kind, table, f) in [("scene", "scenes", SCENE), ("performer", "performers", PERFORMER), ("studio", "studios", STUDIO), ("tag", "tags", TAG)] {
        for (name, _) in f.iter().filter(|x| !["created_at", "updated_at", "bust", "cup", "waist", "hips", "organized"].contains(&x.0)) {
            s += &format!("INSERT INTO main.sources SELECT '{kind}',id,'{name}','stash',unixepoch() FROM main.{table} WHERE {name} IS NOT NULL;");
        }
    }
    for x in ["performers", "tags"] { s += &format!("INSERT INTO main.sources SELECT DISTINCT 'scene',scene_id,'{x}','stash',unixepoch() FROM main.scene_{x};"); }
    // The folders of a moved library are only looked through once someone has seen what to skip.
    s + "INSERT INTO main.server_settings VALUES('check','\"never\"');" + crate::scenes::WORDS + ";"
}

fn saved_filters(c: &Connection) -> Result<Vec<String>> {
    let gone: HashSet<i64> = c.prepare("SELECT id FROM gone")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut left = vec![];
    let mut q = c.prepare("SELECT name,mode,CAST(find_filter AS TEXT),CAST(object_filter AS TEXT) FROM s.saved_filters ORDER BY id")?;
    let rows: Vec<(String, String, Option<String>, Option<String>)> = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
    for (name, mode, find, object) in rows {
        let json = |t: &Option<String>| t.as_deref().filter(|t| !t.is_empty()).map_or(Ok(Value::Null), serde_json::from_str);
        match json(&find).map_err(Into::into).and_then(|f| filters::translate(&mode, &f, &json(&object)?, &gone)) {
            Ok((page, query)) => {
                // Stash allows the same name twice.
                let mut n = 1;
                let free = loop {
                    let t = if n == 1 { name.clone() } else { format!("{name} ({n})") };
                    if c.query_row("SELECT 1 FROM main.saved_filters WHERE page=?1 AND name=?2", [page, &t], |_| Ok(())).optional()?.is_none() { break t; }
                    n += 1;
                };
                c.execute("INSERT INTO main.saved_filters(profile_id,page,name,query) VALUES(1,?1,?2,?3)", params![page, free, query.to_string()])?;
            }
            Err(e) => left.push(format!("{name}: {e}")),
        }
    }
    Ok(left)
}

/// Compares every row both ways, not just how many there are. Answers the number of comparisons.
fn compare(c: &Connection) -> Result<usize> {
    let mut wrong = vec![];
    let mut by_table: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for (table, ours, theirs) in rows() { by_table.entry((table, ours)).or_default().push(theirs); }
    let mut checks = 0;
    for ((table, ours), theirs) in &by_table {
        let parts: Vec<String> = theirs.iter().map(|t| format!("SELECT * FROM ({t})")).collect();
        let (a, b) = (format!("SELECT {ours} FROM main.{table}"), parts.join(" UNION ALL "));
        let counts: (i64, i64) = (one(c, &format!("SELECT count(*) FROM ({a})"))?, one(c, &format!("SELECT count(*) FROM ({b})"))?);
        let differ: i64 = one::<i64>(c, &format!("SELECT count(*) FROM (SELECT * FROM ({a}) EXCEPT SELECT * FROM ({b}))"))? + one::<i64>(c, &format!("SELECT count(*) FROM (SELECT * FROM ({b}) EXCEPT SELECT * FROM ({a}))"))?;
        if counts.0 != counts.1 || differ > 0 { wrong.push(format!("{table}: {} here, {} in Stash, {differ} different", counts.0, counts.1)); }
        checks += 1;
    }
    for (what, sql) in [
        ("folders that belong to no library", "SELECT count(*) FROM s.folders WHERE zip_file_id IS NULL AND id NOT IN (SELECT id FROM main.folders)"),
        ("files that have another path", "SELECT count(*) FROM main.files f JOIN main.folders d ON d.id=f.folder_id JOIN main.roots r ON r.id=d.root_id JOIN s.files x ON x.id=f.id JOIN s.folders y ON y.id=x.parent_folder_id WHERE r.path||iif(d.path='','','/'||d.path)||'/'||f.name<>here(y.path||'/'||x.basename)"),
        ("scenes without the file Stash plays", "SELECT count(*) FROM s.scenes_files x JOIN main.files f ON f.id=x.file_id JOIN main.scenes s ON s.id=x.scene_id WHERE x.\"primary\" AND s.file_id IS NOT x.file_id"),
        ("pictures without a file", "SELECT count(*) FROM s.blobs WHERE checksum NOT IN (SELECT hash FROM main.pictures) AND checksum NOT IN lost"),
        ("scenes that can't be searched", "SELECT count(*) FROM main.scenes WHERE id NOT IN (SELECT rowid FROM main.scenes_fts)"),
    ] {
        let n: i64 = one(c, sql)?;
        if n > 0 { wrong.push(format!("{n} {what}")); }
        checks += 1;
    }
    let broken = c.prepare("PRAGMA main.foreign_key_check")?.query_map([], |_| Ok(()))?.count();
    if broken > 0 { wrong.push(format!("{broken} broken references")); }
    let sound: String = one(c, "PRAGMA main.quick_check")?;
    if sound != "ok" { wrong.push(sound); }
    if !wrong.is_empty() { bail!("the copy differs from Stash, so it wasn't put in place:\n  {}", wrong.join("\n  ")); }
    Ok(checks + 2)
}

/// Copies every picture under its hash, checking it on the way. Answers those Stash doesn't have itself.
fn pictures(o: &Options, c: &Connection, to: &Path, say: &(dyn Fn(String) + Sync)) -> Result<Vec<String>> {
    let hashes = list(c, "SELECT checksum FROM s.blobs ORDER BY 1")?;
    ensure!(hashes.iter().all(|h| h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit())), "a picture in Stash has an odd name");
    let inside: HashSet<String> = list(c, "SELECT checksum FROM s.blobs WHERE blob IS NOT NULL")?.into_iter().collect();
    for a in 0..256 { std::fs::create_dir_all(to.join(format!("{a:02x}")))?; }
    let (next, bytes, done) = (AtomicUsize::new(0), AtomicU64::new(0), AtomicUsize::new(0));
    if o.keep == Keep::Trust && let Some(p) = &o.pictures {
        // Asking a network disk about every one can take a minute. A few say whether this is the right folder.
        let some: Vec<&String> = hashes.iter().filter(|h| !inside.contains(*h)).step_by((hashes.len() / 64).max(1)).collect();
        let there = some.iter().filter(|h| crate::stash_pictures::in_blobs(p, h).is_file()).count();
        ensure!(there * 2 >= some.len() || hashes.len() < 20, "{} of {} pictures tried aren't there: is it the right folder?", some.len() - there, some.len());
    }
    let put = |h: &str, b: &[u8]| -> Result<()> {
        let sum: String = Md5::digest(b).iter().map(|x| format!("{x:02x}")).collect();
        ensure!(sum == h, "the picture {h} is damaged");
        let (file, part) = (picture(to, h), to.join(&h[..2]).join(format!("{h}.part")));
        std::fs::write(&part, b)?;
        Ok(std::fs::rename(part, file)?)
    };
    for h in &inside {
        put(h, &c.query_row("SELECT blob FROM s.blobs WHERE checksum=?1", [h], |r| r.get::<_, Vec<u8>>(0))?)?;
    }
    type Found = (Vec<(String, Option<i64>)>, Vec<String>);
    let work = || -> Result<Found> {
        let (mut have, mut lost) = (vec![], vec![]);
        while let Some(h) = hashes.get(next.fetch_add(1, Relaxed)) {
            match o.known.get(h) {
                Some(0) if o.keep == Keep::Later => { lost.push(h.clone()); continue; }
                Some(n) if *n > 0 => { have.push((h.clone(), Some(*n))); continue; }
                _ => {}
            }
            let file = picture(to, h);
            let size = match std::fs::metadata(&file) {
                Ok(m) => Some(m.len()),
                Err(_) if o.keep == Keep::There => o.pictures.as_ref().and_then(|p| std::fs::metadata(crate::stash_pictures::in_blobs(p, h)).ok()).map(|m| m.len()),
                Err(_) if o.keep == Keep::Trust => None,
                Err(_) => match o.pictures.as_ref().map(|p| std::fs::read(p.join(&h[..2]).join(&h[2..4]).join(h))) {
                    Some(Ok(b)) => { put(h, &b)?; Some(b.len() as u64) }
                    Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => return Err(e).with_context(|| format!("reading the picture {h}")),
                    _ => None,
                },
            };
            match size { Some(n) => { bytes.fetch_add(n, Relaxed); have.push((h.clone(), Some(n as i64))); } None if matches!(o.keep, Keep::Later | Keep::Trust) => have.push((h.clone(), None)), None => lost.push(h.clone()) }
            let n = done.fetch_add(1, Relaxed) + 1;
            if n % 5000 == 0 { say(format!("Copying pictures: {n} of {}, {} MB", hashes.len(), bytes.load(Relaxed) >> 20)); }
        }
        Ok((have, lost))
    };
    // Asking a network disk whether something is there is mostly waiting. Reading and writing them all isn't.
    let at_once = if o.keep == Keep::There { 32 } else { 8 };
    let all: Vec<Found> = std::thread::scope(|s| (0..at_once).map(|_| s.spawn(work)).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap()).collect::<Result<_>>())?;
    let mut lost = vec![];
    let mut add = c.prepare("INSERT INTO main.pictures(hash,bytes) VALUES(?1,?2)")?;
    for (have, l) in all {
        for (h, n) in have { add.execute(params![h, n])?; }
        lost.extend(l);
    }
    // One or two can be missing; a whole folder of them means it's the wrong folder.
    ensure!(lost.len() * 20 <= hashes.len() || hashes.len() < 20, "{} of {} pictures aren't there: is --pictures right?", lost.len(), hashes.len());
    lost.sort();
    Ok(lost)
}

pub fn picture(folder: &Path, hash: &str) -> PathBuf {
    folder.join(&hash[..2]).join(hash)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small Stash: only the columns we read, with something odd in most of them.
    const SMALL: &str = "
         INSERT INTO schema_migrations VALUES(86);
        INSERT INTO folders(id,path,parent_folder_id) VALUES(1,'/data',NULL),(2,'/data/a',1),(3,'/data2',NULL);
        INSERT INTO files VALUES(1,'one.mp4',NULL,2,3,'2024-01-02T03:04:05+01:00','2024-01-02T03:04:05Z','x'),(2,'two.mp4',NULL,1,4,'2024-01-02T03:04:05Z','2024-01-02T03:04:05Z','x'),(3,'three.mp4',NULL,3,5,'2024-01-02T03:04:05Z','2024-01-02T03:04:05Z','x'),(4,'p.jpg',NULL,1,6,'2024-01-02T03:04:05Z','2024-01-02T03:04:05Z','x');
        INSERT INTO video_files VALUES(1,60.5,'h264','mp4','aac',1920,1080,25.0,1,0,NULL),(2,61.0,'h264','mp4','aac',1920,1080,25.0,1,0,NULL),(3,62.0,'h264','mp4','',1920,1080,25.0,1,0,NULL);
         INSERT INTO files_fingerprints VALUES(1,'oshash','abc'),(1,'phash',-2),(4,'md5','x');
        INSERT INTO studios VALUES(1,'Child',2,'2024-01-01T00:00:00Z','2024-01-01T00:00:00Z','',NULL,0,NULL,1,0),(2,'Parent',NULL,'2024-01-01T00:00:00Z','2024-01-01T00:00:00Z','d',80,0,NULL,0,0);
        INSERT INTO tags VALUES(1,'Keep','2024-01-01T00:00:00Z','2024-01-01T00:00:00Z',0,'',NULL,1,''),(2,'Made','2024-01-01T00:00:00Z','2024-01-01T00:00:00Z',0,'[Managed By: Some Plugin]',NULL,1,'');
         INSERT INTO tags_relations VALUES(1,2);
        INSERT INTO performers(id,name,birthdate,birthdate_precision,measurements,height,favorite,created_at,updated_at,rating,career_start,career_start_precision) VALUES(1,'P','1990-01-01',2,'34c-25-36',170,1,'2024-01-01T00:00:00Z','2024-01-01T00:00:00Z',90,'2010-05-01',1),(2,'Q',NULL,NULL,'tall',0,0,'2024-01-01T00:00:00Z','2024-01-01T00:00:00Z',NULL,NULL,NULL);
        INSERT INTO scenes VALUES(1,'','d','2020-02-03',60,1,1,'2024-01-01T00:00:00Z','2024-01-01T00:00:00Z','','',5.0,10.0,NULL,NULL,NULL,NULL),(2,'No file',NULL,NULL,NULL,NULL,0,'2024-01-01T00:00:00Z','2024-01-01T00:00:00Z',NULL,NULL,0,0,NULL,NULL,NULL,NULL);
         INSERT INTO scenes_files VALUES(1,1,0),(1,2,1);
         INSERT INTO scenes_tags VALUES(1,1),(1,2);
         INSERT INTO performers_scenes VALUES(1,1);
         INSERT INTO performers_tags VALUES(1,2);
         INSERT INTO scene_markers VALUES(1,'',3.5,2,1,'2024-01-01T00:00:00Z','x',NULL);
         INSERT INTO scene_markers_tags VALUES(1,1),(1,1);
         INSERT INTO scenes_view_dates VALUES(1,'2024-05-01T10:00:00Z'),(1,'2024-05-01T10:00:00Z');
         INSERT INTO scenes_o_dates VALUES(1,'2024-05-01T10:00:00Z');
        INSERT INTO saved_filters VALUES(1,'F','SCENES','{\"sort\":\"date\"}','{}',NULL),(2,'F','SCENES','{\"sort\":\"date\"}','',NULL),(3,'G','GROUPS','{}','{}',NULL),(4,'W','SCENES','{}','[{\"title\":{\"modifier\":\"EQUALS\",\"value\":\"a\"}}]',NULL);
         INSERT INTO groups VALUES(1,'G');";

    pub(crate) fn small(dir: &Path) -> Options {
        let c = Connection::open(dir.join("stash.sqlite")).unwrap();
        c.execute_batch(include_str!("../fixtures/stash.sql")).unwrap();
        c.execute_batch(SMALL).unwrap();
        for k in KINDS {
            c.execute_batch(&format!("INSERT INTO {k}_aliases VALUES(1,'Other'),(1,'other'),(1,''); INSERT INTO {k}_urls VALUES(1,0,'b'),(1,0,'a'); INSERT INTO {k}_stash_ids VALUES(1,'e','i','2024-01-01T00:00:00Z'); INSERT INTO {k}_custom_fields VALUES(1,'f',1.5);")).unwrap();
        }
        std::fs::create_dir_all(dir.join("videos/a")).unwrap();
        std::fs::write(dir.join("videos/a/one.mp4"), "123").unwrap();
        Options { database: dir.join("stash.sqlite"), pictures: None, map: vec![("/data".into(), format!("{}/videos", dir.display()))], keep: Keep::Copy, known: Default::default(), leave: vec!["managed by: some".into()], owner: "Me".into() }
    }
    /// Three pictures: in the folder, in the database, and lost.
    pub(crate) fn with_pictures(dir: &Path, o: &mut Options) {
        let c = Connection::open(&o.database).unwrap();
        let sum = |b: &[u8]| Md5::digest(b).iter().map(|x| format!("{x:02x}")).collect::<String>();
        let (a, b, gone) = (sum(b"folder"), sum(b"inside"), sum(b"lost"));
        let at = dir.join("blobs").join(&a[..2]).join(&a[2..4]);
        std::fs::create_dir_all(&at).unwrap();
        std::fs::write(at.join(&a), "folder").unwrap();
        c.execute("INSERT INTO blobs VALUES(?1,NULL),(?2,?3),(?4,NULL)", params![a, b, b"inside", gone]).unwrap();
        c.execute("UPDATE scenes SET cover_blob=iif(id=1,?1,?2)", [&a, &gone]).unwrap();
        c.execute("UPDATE performers SET image_blob=?1 WHERE id=1", [&b]).unwrap();
        o.pictures = Some(dir.join("blobs"));
    }

    #[test]
    fn everything_arrives_and_stash_stays_as_it_was() {
        let t = tempfile::tempdir().unwrap();
        let (d, data) = (t.path(), t.path().join("data"));
        let mut o = small(d);
        with_pictures(d, &mut o);
        let before = std::fs::read(&o.database).unwrap();
        let l = look(&o).unwrap();
        assert_eq!((l.folders[0].tried, l.folders[0].found, l.plugin_tags["Some Plugin"]), (2, 1, 1));
        assert!(l.warnings[0].contains("Only 1 of 2"), "{:?}", l.warnings);
        let r = run(&o, &data, &|_| ()).unwrap();
        assert_eq!(std::fs::read(&o.database).unwrap(), before);
        let c = db::read_only(&data.join("alcova.db")).unwrap();
        let q = |sql: &str| one::<String>(&c, &format!("SELECT coalesce(({sql}),'-')||''")).unwrap();
        let videos = d.join("videos").display().to_string();
        for (sql, want) in [
            ("SELECT group_concat(r.path||':'||d.path||':'||f.name ORDER BY f.id) FROM files f JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id", format!("{videos}:a:one.mp4,{videos}::two.mp4,/data2::three.mp4").as_str()),
            ("SELECT mtime_ns FROM files WHERE id=1", "1704161045000000000"),
            ("SELECT value FROM fingerprints WHERE type='phash'", "fffffffffffffffe"),
            ("SELECT file_id FROM scenes WHERE id=1", "2"),
            ("SELECT title FROM scenes WHERE id=1", "-"),
            ("SELECT birthdate||career_start||bust||cup||waist||hips FROM performers WHERE id=1", "19902010-0534C2536"),
            ("SELECT measurements||coalesce(bust,'')||coalesce(height_cm,'') FROM performers WHERE id=2", "tall"),
            ("SELECT group_concat(name) FROM tags", "Keep"),
            ("SELECT count(*) FROM markers WHERE tag_id IS NULL", "1"),
            ("SELECT count(*) FROM aliases", "3"),
            ("SELECT group_concat(position||url) FROM links WHERE kind='scene'", "0a,1b"),
            ("SELECT typeof(value)||value FROM custom_fields LIMIT 1", "real1.5"),
            ("SELECT group_concat(what) FROM history", "play,play,o"),
            ("SELECT group_concat(name) FROM saved_filters", "F,F (2)"),
            ("SELECT count(*) FROM pictures", "2"),
            ("SELECT cover FROM scenes WHERE id=2", "-"),
            ("SELECT count(*) FROM sources WHERE kind='scene' AND field='title'", "1"),
            ("SELECT name FROM people", "Me"),
            ("SELECT count(*) FROM pragma_table_info('roots') WHERE name='was'", "0"),
        ] { assert_eq!(q(sql), want, "{sql}"); }
        let hash = q("SELECT cover FROM scenes WHERE id=1");
        assert_eq!(std::fs::read(picture(&data.join("pictures"), &hash)).unwrap(), b"folder");
        assert_eq!((r.left_behind["tags"].len(), r.left_behind["pictures missing in Stash"].len(), r.left_behind["measurements kept as text only"].len()), (1, 1, 1));
        assert!(r.left_behind["saved filters"][0].starts_with("G: there is no page"), "{:?}", r.left_behind);
        assert_eq!(r.left_behind["saved filters"][1], "W: its conditions have an unexpected shape");
        assert_eq!(r.archived.get("groups"), Some(&1));
        assert!(run(&o, &data, &|_| ()).is_err(), "a second move into the same place");
    }

    #[test]
    fn the_comparison_notices_one_changed_value() {
        let t = tempfile::tempdir().unwrap();
        let (o, data) = (small(t.path()), t.path().join("data"));
        let r = run(&o, &data, &|_| ()).unwrap();
        let c = Connection::open(data.join("alcova.db")).unwrap();
        attach(&c, Path::new(&r.archive)).unwrap();
        functions(&c, &o.map).unwrap();
        c.execute_batch("CREATE TEMP TABLE gone(id INTEGER PRIMARY KEY); INSERT INTO gone VALUES(2); CREATE TEMP TABLE lost(hash TEXT PRIMARY KEY)").unwrap();
        compare(&c).unwrap();
        assert!(c.execute("DELETE FROM s.scenes", []).is_err(), "Stash's copy can't be written to");
        for harm in ["UPDATE main.performers SET height_cm=171 WHERE id=1", "DELETE FROM main.history WHERE id=1", "UPDATE main.scenes SET file_id=1 WHERE id=1", "UPDATE main.folders SET path='b' WHERE id=2", "DELETE FROM main.scenes_fts WHERE rowid=1"] {
            c.execute_batch(&format!("BEGIN; {harm}")).unwrap();
            assert!(compare(&c).is_err(), "{harm}");
            c.execute_batch("ROLLBACK").unwrap();
        }
    }

    #[test]
    fn a_failed_move_leaves_no_database() {
        let t = tempfile::tempdir().unwrap();
        let (mut o, data) = (small(t.path()), t.path().join("data"));
        with_pictures(t.path(), &mut o);
        let hash: String = one(&db::read_only(&o.database).unwrap(), "SELECT cover_blob FROM scenes WHERE id=1").unwrap();
        let file = t.path().join("blobs").join(&hash[..2]).join(&hash[2..4]).join(&hash);
        std::fs::write(&file, "damaged").unwrap();
        assert!(run(&o, &data, &|_| ()).unwrap_err().to_string().contains("damaged"));
        assert!(!data.join("alcova.db").exists() && std::fs::read_dir(data.join("archive")).unwrap().next().is_none());
        std::fs::write(&file, "folder").unwrap();
        run(&o, &data, &|_| ()).unwrap();
    }
}
