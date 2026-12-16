//! Builds our database from a copy of a Stash database. The result is written to a temporary file
//! and renamed into place, so an interrupted import never leaves a half-filled library.
use crate::db::{FTS_FILL, SCHEMA};
use anyhow::{Result, bail, ensure};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

pub fn run(source: &Path, dest: &Path, prefix: &str) -> Result<()> {
    if dest.exists() {
        bail!("{} already exists; move it away to import again", dest.display());
    }
    // Opening read-only also makes a wrong path an error instead of an empty new database.
    let src = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let version: i64 = src.query_row("SELECT version FROM schema_migrations", [], |r| r.get(0))?;
    ensure!(version >= 75, "Stash schema {version} is older than this importer understands");
    drop(src);

    let tmp = dest.with_extension("importing");
    let _ = std::fs::remove_file(&tmp);
    let mut c = Connection::open(&tmp)?;
    c.execute_batch("PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF; PRAGMA cache_size=-200000;")?;
    c.execute("ATTACH ?1 AS s", [format!("{}", source.display())])?;
    c.execute_batch(SCHEMA)?;
    let prefix = prefix.trim_end_matches('/');
    let tx = c.transaction()?;
    tx.execute(
        "INSERT INTO folders(id,path) SELECT id, ltrim(substr(path, length(?1)+1),'/') FROM s.folders
         WHERE (path=?1 OR substr(path,1,length(?1)+1)=?1||'/') AND zip_file_id IS NULL",
        [prefix],
    )?;
    tx.execute_batch(&format!(
        "INSERT INTO files(id,folder_id,name,size,mtime_ns,duration,video_codec,audio_codec,width,height,frame_rate,bit_rate,oshash,phash)
           SELECT f.id,f.parent_folder_id,f.basename,f.size,unixepoch(f.mod_time)*1000000000,
             v.duration,v.video_codec,v.audio_codec,v.width,v.height,v.frame_rate,v.bit_rate,
             (SELECT fingerprint FROM s.files_fingerprints WHERE file_id=f.id AND type='oshash'),
             (SELECT fingerprint FROM s.files_fingerprints WHERE file_id=f.id AND type='phash')
           FROM s.files f JOIN s.video_files v ON v.file_id=f.id JOIN main.folders d ON d.id=f.parent_folder_id
           WHERE f.zip_file_id IS NULL;
         INSERT INTO studios SELECT id,name,parent_id FROM s.studios;
         INSERT INTO performers SELECT id,name,disambiguation,gender,favorite,rating FROM s.performers;
         INSERT INTO tags SELECT id,name,favorite FROM s.tags;
         INSERT INTO tag_parents SELECT parent_id,child_id FROM s.tags_relations;
         INSERT INTO scene_files SELECT scene_id,file_id FROM s.scenes_files WHERE file_id IN (SELECT id FROM main.files);
         INSERT INTO scene_tags SELECT scene_id,tag_id FROM s.scenes_tags ORDER BY 1,2;
         INSERT INTO scene_performers SELECT scene_id,performer_id FROM s.performers_scenes ORDER BY 1,2;
         INSERT INTO markers SELECT id,scene_id,title,seconds,end_seconds,primary_tag_id FROM s.scene_markers;
         INSERT INTO scene_details SELECT id,details FROM s.scenes WHERE coalesce(details,'')<>'';
         INSERT INTO scenes(id,title,date,rating,studio_id,organized,created_at,play_count,last_played,o_count,file_id,cover)
           SELECT id,nullif(title,''),date,rating,studio_id,organized,unixepoch(created_at),
             (SELECT count(*) FROM s.scenes_view_dates WHERE scene_id=x.id),
             (SELECT unixepoch(max(view_date)) FROM s.scenes_view_dates WHERE scene_id=x.id),
             (SELECT count(*) FROM s.scenes_o_dates WHERE scene_id=x.id),
             (SELECT file_id FROM s.scenes_files WHERE scene_id=x.id AND file_id IN (SELECT id FROM main.files) ORDER BY \"primary\" DESC LIMIT 1),
             cover_blob FROM s.scenes x;
         UPDATE scenes SET (duration,height,size,path)=(SELECT f.duration,f.height,f.size,
             CASE WHEN d.path='' THEN f.name ELSE d.path||'/'||f.name END
             FROM files f JOIN folders d ON d.id=f.folder_id WHERE f.id=scenes.file_id),
           marker_count=(SELECT count(*) FROM main.markers WHERE scene_id=scenes.id);
         INSERT OR IGNORE INTO external_ids SELECT 'scene',endpoint,stash_id,scene_id FROM s.scene_stash_ids;
         INSERT OR IGNORE INTO external_ids SELECT 'performer',endpoint,stash_id,performer_id FROM s.performer_stash_ids;
         INSERT OR IGNORE INTO external_ids SELECT 'studio',endpoint,stash_id,studio_id FROM s.studio_stash_ids;
         INSERT OR IGNORE INTO external_ids SELECT 'tag',endpoint,stash_id,tag_id FROM s.tag_stash_ids;
         INSERT OR IGNORE INTO tag_aliases SELECT alias,tag_id FROM s.tag_aliases;
         {FTS_FILL};"
    ))?;
    tx.commit()?;
    let count = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0));
    let (ours, theirs) = (count("SELECT count(*) FROM main.scenes")?, count("SELECT count(*) FROM s.scenes")?);
    ensure!(ours == theirs, "imported {ours} of {theirs} scenes");
    println!(
        "imported {ours} scenes, {} files, {} tag links, {} markers",
        count("SELECT count(*) FROM main.files")?,
        count("SELECT count(*) FROM main.scene_tags")?,
        count("SELECT count(*) FROM main.markers")?
    );
    c.execute_batch("DETACH s; ANALYZE;")?;
    c.close().map_err(|(_, e)| e)?;
    std::fs::rename(&tmp, dest)?;
    Ok(())
}
