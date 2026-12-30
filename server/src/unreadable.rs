//! Files that couldn't be read, and why. Failed work can be forgotten; this stays with the file until it reads again.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::problem::{Json, Problem, R};
use crate::{App, db, scenes, work};
use anyhow::Result;
use axum::extract::State;
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(list)).routes(routes!(again)) }

/// The most that are listed. The total still counts all.
const MOST: usize = 1000;

#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Reason { /** It isn't there */ Gone, /** Alcova may not open it */ NotAllowed, Empty, /** The end is missing */ CutOff, /** A kind of file that can hold a video, but broken */ Damaged, /** Sound only, for example */ NoVideo, /** Not a video, or a kind that isn't known */ Unknown, /** It took too long */ Slow, /** The program that reads it stopped, which may not be the file's fault */ Crashed, /** Something else, which may not be the file's fault */ Other }

/// Why a file couldn't be read. `said` is what the helper said about it; the file itself tells more.
pub fn why(path: &Path, said: &str) -> Reason {
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(e) => return match e.kind() { ErrorKind::NotFound => Reason::Gone, ErrorKind::PermissionDenied => Reason::NotAllowed, _ => Reason::Other },
    };
    let Ok(size) = f.metadata().map(|m| m.len()) else { return Reason::Other };
    if size == 0 { return Reason::Empty; }
    match said {
        "there is no video in it" => Reason::NoVideo,
        "it is damaged, or not a video" => broken(&mut f, size).unwrap_or(Reason::Other),
        "the file crashed the decoder" => Reason::Crashed,
        s if s.starts_with("it took longer than") => Reason::Slow,
        _ => Reason::Other,
    }
}
/// What the first bytes promise, held against what is there.
fn broken(f: &mut File, size: u64) -> std::io::Result<Reason> {
    let mut b = vec![];
    f.by_ref().take(189).read_to_end(&mut b)?;
    let is = |at: usize, m: &[u8]| b.get(at..at + m.len()) == Some(m);
    if [b"ftyp", b"moov", b"mdat", b"wide", b"skip"].iter().any(|k| is(4, *k)) { return boxes(f, size); }
    if is(0, b"RIFF") && is(8, b"AVI ") { return Ok(if u64::from(u32::from_le_bytes(b[4..8].try_into().unwrap())) + 8 > size { Reason::CutOff } else { Reason::Damaged }); }
    // Matroska and WebM, Windows Media, Flash, Ogg, MPEG, and a file that was given its size but never filled.
    let known: [&[u8]; 6] = [b"\x1a\x45\xdf\xa3", b"\x30\x26\xb2\x75", b"FLV\x01", b"OggS", b"\0\0\x01\xba", b"\0\0\x01\xb3"];
    Ok(if known.iter().any(|m| is(0, m)) || (is(0, b"\x47") && is(188, b"\x47")) || b.iter().all(|x| *x == 0) { Reason::Damaged } else { Reason::Unknown })
}
/// An MP4 is a row of boxes that say how long they are. One of them says where the pictures are, and often comes last.
fn boxes(f: &mut File, size: u64) -> std::io::Result<Reason> {
    let (mut at, mut index) = (0u64, false);
    for _ in 0..10_000 {
        if at == size { break; }
        if size - at < 8 { return Ok(Reason::CutOff); }
        let mut h = [0; 16];
        f.seek(SeekFrom::Start(at))?;
        f.read_exact(&mut h[..8])?;
        index |= &h[4..8] == b"moov";
        let long = match u32::from_be_bytes(h[..4].try_into().unwrap()) {
            0 => size - at,
            1 if size - at < 16 => return Ok(Reason::CutOff),
            1 => { f.read_exact(&mut h[8..])?; u64::from_be_bytes(h[8..].try_into().unwrap()) }
            n => n.into(),
        };
        if long < 8 { return Ok(Reason::Damaged); }
        if long > size - at { return Ok(Reason::CutOff); }
        at += long;
    }
    Ok(if index { Reason::Damaged } else { Reason::CutOff })
}

const FROM: &str = "FROM unreadable u JOIN files f ON f.id=u.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id JOIN libraries l ON l.id=r.library_id WHERE f.missing_since IS NULL";

/// Looks at a file that couldn't be read. Not while the database is being written: its disk may be slow.
pub fn look(a: &App, file: i64, said: &str) -> Result<Option<Reason>> {
    let path: Option<String> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT {} FROM files f JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE f.id=?1", scenes::PATH))?.query_row([file], |r| r.get(0)).optional()?))?;
    Ok(path.map(|p| why(Path::new(&p), said)))
}
pub fn note(c: &Connection, file: i64, reason: Reason, said: &str) -> Result<()> {
    c.prepare_cached("INSERT INTO unreadable SELECT id,?2,?3,?4 FROM files WHERE id=?1 ON CONFLICT DO UPDATE SET reason=excluded.reason,said=excluded.said,tried_at=excluded.tried_at")?.execute(params![file, serde_json::to_value(reason)?.as_str(), said, db::now()])?;
    Ok(())
}
pub fn reads(c: &Connection, file: i64) -> Result<()> { c.prepare_cached("DELETE FROM unreadable WHERE file_id=?1")?.execute([file])?; Ok(()) }

/// After a scan: a disk that is back, or a file that may be opened now, changes nothing a scan would notice.
pub fn back(a: &App) -> Result<()> {
    let shut: Vec<(i64, String)> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT f.id,{} {FROM} AND u.reason IN ('gone','not_allowed')", scenes::PATH))?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?))?;
    let open: Vec<i64> = shut.into_iter().filter(|(_, p)| File::open(p).is_ok()).map(|x| x.0).collect();
    if open.is_empty() { return Ok(()); }
    a.db.write(|c| open.iter().try_for_each(|f| work::add(c, &work::read(*f)).map(|_| ())))?;
    a.work.changed();
    Ok(())
}

#[derive(Serialize, ToSchema)]
struct Unreadable { total: usize, /** At most a thousand, those tried last first */ files: Vec<UnreadableFile>, /** Folders of libraries that can't be reached, such as on a disk that is off. Their files are neither listed nor counted */ away: Vec<Away> }
#[derive(Serialize, ToSchema)]
struct UnreadableFile { id: i64, name: String, /** Inside the folder of the library */ folder: String, library: String, size: i64, reason: Reason, /** The message itself */ said: String, tried_at: i64, /** Whether it is being tried again, or waits for that */ trying: bool, /** Its scene, if it had one before */ scene: Option<i64> }
#[derive(Serialize, ToSchema)]
struct Away { library: String, /** Files in it that couldn't be read before */ files: usize }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"files": [7]}))]
struct TryAgain { /** All of them, if left out */ files: Option<Vec<i64>> }

/// Those this person sees, also on a disk that is off.
pub fn known(a: &App, who: &Who) -> Result<Vec<i64>> {
    let all: Vec<(i64, i64)> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT f.id,r.library_id {FROM}"))?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?))?;
    Ok(all.into_iter().filter(|x| who.sees_library(x.1)).map(|x| x.0).collect())
}
/// The same as a scan does: a disk that is off can also look like an empty folder.
pub fn reached(root: impl AsRef<Path>) -> bool { std::fs::read_dir(root).is_ok_and(|mut d| d.next().is_some()) }

/// The files that can't be read, and why
///
/// Only for those who may change things. A file leaves the list once it reads again. Files that are gone aren't here: a scan found those out.
#[utoipa::path(get, path = "/files/unreadable", tag = "Server", responses((status = 200, body = Unreadable)))]
async fn list(State(a): S, who: Who) -> R<Json<Unreadable>> {
    who.must_edit()?;
    blocking(move || {
        let all: Vec<(String, UnreadableFile)> = a.db.read(|c| {
            let mut q = c.prepare_cached(&format!("SELECT r.path,r.library_id,f.id,f.name,d.path,l.name,f.size,u.reason,u.said,u.tried_at,EXISTS(SELECT 1 FROM jobs j WHERE j.kind='read' AND j.item=f.id AND j.state<>'failed'),(SELECT scene_id FROM scene_files WHERE file_id=f.id) {FROM} ORDER BY u.tried_at DESC,f.id"))?;
            let (mut rows, mut all) = (q.query([])?, vec![]);
            while let Some(r) = rows.next()? {
                if !who.sees_library(r.get(1)?) { continue; }
                let reason = serde_json::from_value(r.get::<_, String>(7)?.into()).unwrap_or(Reason::Other);
                all.push((r.get(0)?, UnreadableFile { id: r.get(2)?, name: r.get(3)?, folder: r.get(4)?, library: r.get(5)?, size: r.get(6)?, reason, said: r.get(8)?, tried_at: r.get(9)?, trying: r.get(10)?, scene: r.get(11)? }));
            }
            Ok(all)
        })?;
        let (mut there, mut off, mut files) = (HashMap::<String, bool>::new(), Vec::<(String, Away)>::new(), vec![]);
        for (root, f) in all {
            if *there.entry(root.clone()).or_insert_with(|| reached(&root)) { files.push(f); continue; }
            match off.iter_mut().find(|x| x.0 == root) { Some(x) => x.1.files += 1, None => off.push((root, Away { library: f.library, files: 1 })) }
        }
        let total = files.len();
        files.truncate(MOST);
        Ok(Json(Unreadable { total, files, away: off.into_iter().map(|x| x.1).collect() }))
    }).await
}
/// Try to read files again that couldn't be read
///
/// They stay in the list until they read.
#[utoipa::path(post, path = "/files/unreadable/retry", tag = "Server", request_body = TryAgain, responses((status = 204, description = "They wait for their turn"), (status = 404, description = "One of them isn't in the list")))]
async fn again(State(a): S, who: Who, Json(b): Json<TryAgain>) -> R<StatusCode> {
    who.must_edit()?;
    blocking(move || {
        let mut all = known(&a, &who)?;
        if let Some(want) = b.files {
            let want: HashSet<i64> = want.into_iter().collect();
            all.retain(|f| want.contains(f));
            if all.len() < want.len() { return Err(Problem::not_found().into()); }
        }
        // Someone is waiting for the answer, so before files that are new.
        a.db.write(|c| all.iter().try_for_each(|f| work::add(c, &work::NewJob { priority: 70, ..work::read(*f) }).map(|_| ())))?;
        a.work.changed();
        Ok(StatusCode::NO_CONTENT)
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_first_bytes_say_what_is_wrong() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("f");
        let of = |b: &[u8], said: &str| { fs::write(&p, b).unwrap(); why(&p, said) };
        let bad = "it is damaged, or not a video";
        let one = |long: u32, kind: &[u8], more: usize| [&long.to_be_bytes()[..], kind, &vec![9; more][..]].concat();
        let start = one(16, b"ftyp", 8);
        assert_eq!(why(&t.path().join("none"), bad), Reason::Gone);
        assert_eq!(of(b"", bad), Reason::Empty);
        assert_eq!(of(b"Dear diary, this is no video.", bad), Reason::Unknown);
        assert_eq!(of(&[0; 500], bad), Reason::Damaged);
        for (what, b, is) in [
            ("ends inside a box", one(900, b"mdat", 50), Reason::CutOff), ("without the index", one(58, b"mdat", 50), Reason::CutOff), ("all there", one(58, b"moov", 50), Reason::Damaged),
            ("to the end", one(0, b"moov", 50), Reason::Damaged), ("no box is this short", one(3, b"moov", 50), Reason::Damaged), ("part of a box's name", vec![0, 0, 1], Reason::CutOff),
            ("a long box", [&one(1, b"mdat", 0)[..], &900u64.to_be_bytes()].concat(), Reason::CutOff), ("a long box without its length", one(1, b"mdat", 3), Reason::CutOff),
        ] { assert_eq!(of(&[&start[..], &b].concat(), bad), is, "{what}"); }
        for (long, is) in [(500u32, Reason::CutOff), (12, Reason::Damaged)] { assert_eq!(of(&[b"RIFF", &long.to_le_bytes()[..], b"AVI LIST", &[1; 4]].concat(), bad), is); }
        assert_eq!(of(b"\x1a\x45\xdf\xa3 and nothing that makes sense", bad), Reason::Damaged);
        for (said, is) in [("there is no video in it", Reason::NoVideo), ("the file crashed the decoder", Reason::Crashed), ("it took longer than 90 seconds", Reason::Slow), ("starting a helper", Reason::Other)] { assert_eq!(of(&start, said), is, "{said}"); }
    }
}
