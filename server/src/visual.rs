//! Frames of videos as vectors, which plugins make and Alcova keeps (docs/v1/visual-index.md). SQLite says what there is; the
//! vectors are in files that only grow. New ones are written and synced first, and count from the moment their row is
//! there, so whatever stops Alcova in between leaves some unused bytes and nothing half done.
use crate::db::now;
use crate::plugins::{self, Input, Prepared};
use crate::{App, found};
use anyhow::{Context, Result, anyhow, bail, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const KIND: &str = "frame-embeddings";
/// The most one video's file may take: nine hours with a frame every second and 1,024 numbers for each.
pub const MOST_BYTES: u64 = 32 << 20;
/// A file isn't added to after this, so space can be freed in parts.
const SEGMENT: u64 = 64 << 20;
/// Seconds in a window, unless a job says otherwise.
pub const SPACING: i64 = 10;
/// Before each vector in a plugin's file: its window (u32) and its time in the stream (i64).
const HEAD: usize = 12;
/// How far off the edge of its window a frame may be, for plugins that count in seconds.
const EDGE_US: i128 = 1000;

/// Held while the files change.
#[derive(Default)]
pub struct Store { pub(crate) writing: Mutex<()>, pub asking: crate::visual_api::Asking, /** Failures in a row, by plugin */ pub failed: Mutex<HashMap<String, u32>>, /** Another reserve, for tests */ #[cfg(test)] pub spare: std::sync::atomic::AtomicU64, /** For tests: frames that are many, if not 0 */ #[cfg(test)] pub few: std::sync::atomic::AtomicU64 }
impl Store {
    /// From how many frames on a search takes the quicker way.
    pub fn many(&self) -> i64 {
        #[cfg(test)]
        if let n @ 1.. = self.few.load(std::sync::atomic::Ordering::Relaxed) { return n as i64 }
        crate::visual_fast::MANY
    }
    /// What stays free on the disk with Alcova's data: the database and pictures need room too.
    #[cfg(not(test))]
    pub fn reserve(&self) -> u64 { 5_000_000_000 }
    #[cfg(test)]
    pub fn reserve(&self) -> u64 { self.spare.load(std::sync::atomic::Ordering::Relaxed) }
}

/// Exactly which numbers a plugin makes. Vectors with another one of these can't be compared with them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Profile { pub model: String, /** SHA-256 of the model's weights */ pub weights: String, /** How a picture is cropped, scaled and coloured before the model sees it. New words for each change */ pub preparation: String, /** Numbers in a vector */ pub dims: usize }
impl Profile {
    pub fn check(&self) -> Result<(), String> {
        for (s, what) in [(&self.model, "model"), (&self.preparation, "preparation")] { found::label(s).ok().filter(|x| x == s).ok_or(format!("The profile's {what} must be one line of 1 to 60 characters"))?; }
        if self.weights.len() != 64 || !self.weights.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) { return Err("The profile's weights must be a SHA-256 in small letters".into()) }
        if !(16..=4096).contains(&self.dims) { return Err("The profile's dims must be 16 to 4096".into()) }
        Ok(())
    }
}

/// `copy`: the video may be copied to a machine that can't read it from a folder of its own.
pub fn options(plugin: &str, spacing: i64, copy: bool) -> Value { let mut o = json!({"plugin": plugin, "kind": KIND, "spacing": spacing}); if copy { o["copy"] = json!(true); } o }
/// Whether this video has its vectors. Settings of a plugin don't count: what changes its vectors changes its profile.
pub fn has(c: &Connection, plugin: &str, p: &Profile, v: &found::Video, spacing: i64) -> Result<bool> {
    Ok(c.prepare_cached("SELECT 1 FROM visual_sets s JOIN visual_profiles p ON p.id=s.profile_id WHERE p.plugin=?1 AND p.model=?2 AND p.weights=?3 AND p.preparation=?4 AND p.dims=?5 AND s.file_id=?6 AND s.size=?7 AND s.mtime_ns=?8 AND s.spacing=?9")?
        .exists(params![plugin, p.model, p.weights, p.preparation, p.dims as i64, v.file, v.bytes() as i64, v.mtime_ns, spacing])?)
}
/// About how many bytes a video's vectors take.
pub fn room(v: &found::Video, p: &Profile, spacing: i64) -> u64 { (v.length / spacing as f64).ceil() as u64 * (p.dims + HEAD) as u64 }

pub fn job(a: &App, scene: i64, options: &Value) -> Result<Option<Prepared>> {
    let id = plugins::kind_plugin(options);
    let Some((m, _, settings)) = plugins::working(a, &id, KIND)? else { return Ok(None) };
    let profile = m.profile.clone().context("Its manifest has no profile")?;
    let spacing = options["spacing"].as_i64().unwrap_or(SPACING);
    ensure!((1..=600).contains(&spacing), "A frame every {spacing} seconds isn't 1 to 600");
    let Some(v) = a.db.read(|c| found::video(c, scene))? else { bail!("The scene has no video to look at") };
    if crate::visual_points::wanted(options) { return crate::visual_points::job(a, id, m, settings, options, profile, v) }
    if a.db.read(|c| has(c, &id, &profile, &v, spacing))? { return Ok(None) }
    ensure!(crate::disk::free(&a.data)? >= a.visual.reserve() + room(&v, &profile, spacing), "There isn't enough room left where Alcova keeps its data");
    let fields = json!({"kind": KIND, "length": v.length, "spacing": spacing, "profile": profile}).as_object().cloned().unwrap_or_default();
    let ctx = json!({"file": v.id, "length": v.length, "spacing": spacing, "profile": profile});
    Ok(Some(Prepared { plugin: id, m, fields, files: vec![Input { name: "video".into(), path: v.path().into(), hash: v.id.clone(), bytes: v.bytes() }], settings, ctx }))
}

// What a plugin hands over ------------------------------------------------------------------------

/// Windows without a frame, from the first to the last of them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Missed { pub from: u32, pub to: u32, pub why: String }
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Said {
    pub file: String, pub count: usize, pub sha256: String,
    /// The one it used. A machine may still run the version before, whose vectors must not be taken for new ones
    pub profile: Profile,
    pub stream: u32,
    /// Seconds in one step of the stream's times, as a fraction
    pub time_base: (i64, i64),
    /// When the file starts, in millionths of a second: a frame's time in the video is counted from there
    #[serde(default)] pub start_us: i64,
    #[serde(default)] pub missed: Vec<Missed>,
}
/// Windows and times, and a vector for each, one after another.
pub struct Frames { pub times: Vec<(u32, i64)>, pub vectors: Vec<u8> }

/// A frame's time in the video, in millionths of a second.
pub fn time_us(pts: i64, base: (i64, i64), start_us: i64) -> i128 { (pts as i128 * base.0 as i128 * 1_000_000).div_euclid(base.1 as i128) - start_us as i128 }

/// The frames in a plugin's file, if all of it keeps to the rules.
pub fn check(said: &Said, bytes: &[u8], profile: &Profile, length: f64, spacing: i64) -> Result<Frames> {
    ensure!(said.profile == *profile, "It used {} with other weights or preparation than its manifest says", said.profile.model);
    let row = HEAD + profile.dims;
    ensure!(said.count > 0, "It has no frame of the video");
    ensure!(said.count.checked_mul(row) == Some(bytes.len()), "Its file has {} bytes, which isn't {} frames of {row}", bytes.len(), said.count);
    ensure!(sha(bytes) == said.sha256, "Its file isn't the one it wrote: the hash differs");
    ensure!([said.time_base.0, said.time_base.1].iter().all(|n| (1..=i32::MAX as i64).contains(n)), "Its time base isn't a fraction of a second");
    let windows = (length / spacing as f64).ceil().max(1.0) as usize;
    let mut had = vec![false; windows];
    let mut take = |w: u32| -> Result<()> {
        let h = had.get_mut(w as usize).ok_or_else(|| anyhow!("It speaks of window {w}, and the video has {windows}"))?;
        ensure!(!std::mem::replace(h, true), "It speaks of window {w} twice");
        Ok(())
    };
    let (mut times, mut vectors) = (Vec::<(u32, i64)>::with_capacity(said.count), Vec::with_capacity(said.count * profile.dims));
    let span = spacing as i128 * 1_000_000;
    for r in bytes.chunks_exact(row) {
        let (w, pts) = (u32::from_le_bytes(r[..4].try_into()?), i64::from_le_bytes(r[4..HEAD].try_into()?));
        ensure!(times.last().is_none_or(|l| w > l.0 && pts > l.1), "Its frames aren't in order at window {w}");
        take(w)?;
        let (at, from) = (time_us(pts, said.time_base, said.start_us), w as i128 * span);
        ensure!(at >= from - EDGE_US && at < from + span + EDGE_US && at <= ((length + 0.5) * 1e6) as i128, "Its frame at {:.3} seconds isn't in window {w}", at as f64 / 1e6);
        ensure!(r[HEAD..].iter().any(|b| *b != 0), "Its vector for window {w} is all zeros");
        times.push((w, pts));
        vectors.extend_from_slice(&r[HEAD..]);
    }
    for m in &said.missed {
        found::label(&m.why).map_err(|_| anyhow!("Why it has no frame must be one line of 1 to 60 characters"))?;
        ensure!(m.from <= m.to && (m.to as usize) < windows, "It missed windows {} to {}, and the video has {windows}", m.from, m.to);
        for w in m.from..=m.to { take(w)?; }
    }
    if let Some(w) = had.iter().position(|h| !h) { bail!("It doesn't say what became of window {w}") }
    Ok(Frames { times, vectors })
}
fn sha(b: &[u8]) -> String { Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect() }

pub fn result(a: &App, plugin: &str, scene: i64, ctx: &Value, result: &Value, dir: &Path) -> Result<()> {
    let said: Said = serde_json::from_value(result["frames"].clone()).map_err(|e| anyhow!("Its result doesn't say what frames it has: {e}"))?;
    ensure!(plugins::plain_name(&said.file), "Its result named no file in its folder");
    let file = dir.join(&said.file);
    let bytes = std::fs::symlink_metadata(&file).ok().filter(|m| m.is_file()).ok_or_else(|| anyhow!("The file {} it named isn't there", said.file))?.len();
    ensure!(bytes <= MOST_BYTES, "Its file is {} KB, more than {} KB", bytes / 1024, MOST_BYTES / 1024);
    let profile: Profile = serde_json::from_value(ctx["profile"].clone())?;
    let spacing = ctx["spacing"].as_i64().unwrap_or(SPACING);
    let frames = check(&said, &std::fs::read(&file)?, &profile, ctx["length"].as_f64().unwrap_or(0.0), spacing)?;
    keep(a, plugin, scene, ctx["file"].as_str().unwrap_or_default(), &profile, spacing, &said, &frames)
}

// Keeping -----------------------------------------------------------------------------------------

fn home(a: &App) -> PathBuf { a.folders.path("visual") }
pub fn folder(a: &App, profile: i64) -> PathBuf { home(a).join(profile.to_string()) }
/// Beside it, what makes searching it quicker: see visual_fast.rs.
pub fn codes(a: &App, profile: i64, n: i64) -> PathBuf { segment(a, profile, n).with_extension("codes") }
/// The files that nothing is added to any more.
pub fn full(a: &App, profile: i64) -> Vec<i64> { let mut l = segments(&folder(a, profile)); l.pop(); l }
/// How many vectors fit in a file as large as this one.
pub fn rows_in(a: &App, profile: i64, n: i64, dims: usize) -> Result<usize> { Ok(std::fs::metadata(segment(a, profile, n))?.len() as usize / (HEAD + dims)) }
fn segment(a: &App, profile: i64, n: i64) -> PathBuf { home(a).join(profile.to_string()).join(format!("{n}.vec")) }
/// The numbers of the files in a profile's folder.
fn segments(dir: &Path) -> Vec<i64> {
    let mut all: Vec<i64> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.strip_suffix(".vec")?.parse().ok()).collect();
    all.sort_unstable();
    all
}
pub fn still(c: &Connection, scene: i64, file: &str) -> Result<found::Video> {
    found::video(c, scene)?.filter(|v| v.id == file).ok_or_else(|| anyhow!("The file changed while the plugin looked at it"))
}

pub fn profile_id(c: &Connection, plugin: &str, p: &Profile) -> Result<Option<i64>> {
    Ok(c.prepare_cached("SELECT id FROM visual_profiles WHERE plugin=?1 AND model=?2 AND weights=?3 AND preparation=?4 AND dims=?5")?.query_row(params![plugin, p.model, p.weights, p.preparation, p.dims as i64], |r| r.get(0)).optional()?)
}
/// The file vectors are added to now. Its number, whether it is new, and where they go.
fn append(a: &App, profile: i64, data: &[u8]) -> Result<Added> {
    a.folders.usable(crate::folders::Kind::Vectors)?;
    let dir = home(a).join(profile.to_string());
    std::fs::create_dir_all(&dir)?;
    let last = segments(&dir).last().copied();
    let n = match last { Some(n) if std::fs::metadata(segment(a, profile, n))?.len() < SEGMENT => n, Some(n) => n + 1, None => 1 };
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(segment(a, profile, n)).context("opening the file for vectors")?;
    let at = file.seek(SeekFrom::End(0))?;
    let new = last != Some(n);
    let done = file.write_all(data).and_then(|_| file.sync_all()).context("writing the vectors").and_then(|_| { if new { settled(&dir)?; settled(&home(a))?; if let Some(p) = home(a).parent() { settled(p)?; } } Ok(()) });
    let w = Added { file, n, at, new };
    if done.is_err() { w.back(); }
    done.map(|_| w)
}
struct Added { file: std::fs::File, n: i64, at: u64, new: bool }
/// Nothing points at them, so they can go again.
impl Added { fn back(&self) { let _ = self.file.set_len(self.at); } }

#[allow(clippy::too_many_arguments)]
fn keep(a: &App, plugin: &str, scene: i64, file: &str, p: &Profile, spacing: i64, said: &Said, frames: &Frames) -> Result<()> {
    let _one = a.visual.writing.lock().unwrap_or_else(|e| e.into_inner());
    let profile: i64 = a.db.write(|c| {
        still(c, scene, file)?;
        if let Some(id) = profile_id(c, plugin, p)? { return Ok(id) }
        c.execute("INSERT INTO visual_profiles(plugin,model,weights,preparation,dims,made_at) VALUES(?1,?2,?3,?4,?5,?6)", params![plugin, p.model, p.weights, p.preparation, p.dims as i64, now()])?;
        Ok(c.last_insert_rowid())
    })?;
    // Times first, then the vectors one after another, as they are searched.
    let mut data = Vec::with_capacity(frames.times.len() * HEAD + frames.vectors.len());
    for (w, pts) in &frames.times { data.extend_from_slice(&w.to_le_bytes()); data.extend_from_slice(&pts.to_le_bytes()); }
    data.extend_from_slice(&frames.vectors);
    let w = append(a, profile, &data)?;
    let kept = a.db.write(|c| {
        // Replaced while they were written: these are another video's.
        let v = still(c, scene, file)?;
        c.prepare_cached("DELETE FROM visual_sets WHERE profile_id=?1 AND file_id=?2")?.execute([profile, v.file])?;
        c.prepare_cached("INSERT INTO visual_sets(profile_id,file_id,size,mtime_ns,spacing,stream,tb_num,tb_den,start_us,frames,missed,segment,at_byte,bytes,hash,made_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)")?
            .execute(params![profile, v.file, v.bytes() as i64, v.mtime_ns, spacing, said.stream, said.time_base.0, said.time_base.1, said.start_us, frames.times.len() as i64, serde_json::to_string(&said.missed)?, w.n, w.at as i64, data.len() as i64, sha(&data), now()])?;
        Ok(())
    });
    if kept.is_err() { w.back(); }
    kept?;
    unused(a, profile, w.n)?;
    // Now and then, and what is kept already stays kept if it doesn't work.
    if w.new && let Err(e) = compact(a, profile, w.n) { tracing::warn!("vectors couldn't be put closer together: {e:#}"); }
    // The file before it is full now. A search would make its codes too, but then someone waits for it.
    if w.new && w.n > 1 && let Err(e) = crate::visual_fast::prepare(a, profile, p.dims) { tracing::warn!("the quick search couldn't be prepared: {e:#}"); }
    Ok(())
}
/// Replaced and deleted videos leave holes in the files. Moves what is left of a file that is less than three quarters
/// used to the end, so the file can go. The caller holds `writing`.
pub fn compact(a: &App, profile: i64, below: i64) -> Result<()> {
    let used: Vec<(i64, i64)> = a.db.read(|c| Ok(c.prepare_cached("SELECT segment,sum(bytes) FROM visual_sets WHERE profile_id=?1 AND segment<?2 GROUP BY segment ORDER BY segment")?.query_map([profile, below], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?))?;
    for (n, bytes) in used {
        let size = std::fs::metadata(segment(a, profile, n))?.len();
        if bytes as u64 >= size / 4 * 3 { continue }
        let sets: Vec<(i64, i64, i64, String)> = a.db.read(|c| Ok(c.prepare_cached("SELECT id,at_byte,bytes,hash FROM visual_sets WHERE profile_id=?1 AND segment=?2 ORDER BY at_byte")?.query_map([profile, n], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?))?;
        let mut data = vec![];
        let mut to = vec![];
        for (id, at, bytes, hash) in sets {
            let one = part(a, profile, n, at, bytes as usize)?;
            // Damaged ones aren't carried along as if they were right.
            if sha(&one) == hash { to.push((id, Some(data.len() as i64))); data.extend(one); } else { to.push((id, None)); }
        }
        let w = append(a, profile, &data)?;
        let moved = a.db.write(|c| {
            for (id, at) in &to {
                match at { Some(x) => c.prepare_cached("UPDATE visual_sets SET segment=?2,at_byte=?3 WHERE id=?1")?.execute([*id, w.n, w.at as i64 + x])?, None => c.prepare_cached("DELETE FROM visual_sets WHERE id=?1")?.execute([id])? };
            }
            Ok(())
        });
        if moved.is_err() { w.back(); }
        moved?;
        unused(a, profile, w.n)?;
    }
    Ok(())
}
/// New names in a folder outlast a power cut too.
fn settled(dir: &Path) -> Result<()> { if cfg!(unix) { std::fs::File::open(dir)?.sync_all()?; } Ok(()) }
/// Deletes the files of a profile below `below` that nothing is in any more.
fn unused(a: &App, profile: i64, below: i64) -> Result<()> {
    let used: HashSet<i64> = a.db.read(|c| Ok(c.prepare_cached("SELECT DISTINCT segment FROM visual_sets WHERE profile_id=?1")?.query_map([profile], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    for n in segments(&home(a).join(profile.to_string())) { if n < below && !used.contains(&n) { std::fs::remove_file(segment(a, profile, n))?; let _ = std::fs::remove_file(codes(a, profile, n)); } }
    Ok(())
}

/// Brings files and rows together when the server starts, such as after a backup of only one of them was put back.
pub fn tidy(a: &App) -> Result<()> {
    let _one = a.visual.writing.lock().unwrap_or_else(|e| e.into_inner());
    let (profiles, ends) = a.db.read(|c| Ok((
        c.prepare("SELECT id FROM visual_profiles")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<HashSet<i64>>>()?,
        c.prepare("SELECT id,profile_id,segment,at_byte+bytes FROM visual_sets")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<Vec<(i64, i64, i64, i64)>>>()?)))?;
    // A disk that is away or can't be read isn't one without vectors: nothing is forgotten because of it.
    a.folders.usable(crate::folders::Kind::Vectors)?;
    if std::fs::symlink_metadata(home(a)).is_ok() { std::fs::read_dir(home(a)).context("the folder with the vectors can't be read")?; }
    let mut sizes: HashMap<(i64, i64), i64> = HashMap::new();
    for (_, p, n, _) in &ends {
        if sizes.contains_key(&(*p, *n)) { continue }
        let size = match std::fs::metadata(segment(a, *p, *n)) { Ok(m) => m.len() as i64, Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0, Err(e) => return Err(e).context("a file with vectors can't be read") };
        sizes.insert((*p, *n), size);
    }
    // What was added later would take the place of what isn't there, and be taken for it.
    let gone: Vec<i64> = ends.into_iter().filter(|(_, p, n, end)| *end > sizes[&(*p, *n)]).map(|s| s.0).collect();
    if !gone.is_empty() {
        tracing::warn!("the vectors of {} videos aren't there any more, so they have to be made again", gone.len());
        a.db.write(|c| { let mut q = c.prepare("DELETE FROM visual_sets WHERE id=?1")?; for s in &gone { q.execute([s])?; } Ok(()) })?;
    }
    for e in std::fs::read_dir(home(a)).into_iter().flatten().flatten() {
        // Only folders of ours: a number without a row.
        let Some(p) = e.file_name().to_str().and_then(|n| n.parse::<i64>().ok()) else { continue };
        if profiles.contains(&p) { unused(a, p, i64::MAX)?; } else { std::fs::remove_dir_all(e.path())?; }
    }
    Ok(())
}

/// How many videos a plugin made vectors of, and the space they take.
pub fn made(c: &Connection, plugin: &str) -> Result<(u64, u64)> {
    let (n, bytes): (i64, i64) = c.prepare_cached("SELECT count(*),coalesce(sum(s.bytes),0) FROM visual_sets s JOIN visual_profiles p ON p.id=s.profile_id WHERE p.plugin=?1")?.query_row([plugin], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok((n as u64, bytes as u64))
}
/// Deletes the vectors of one model, such as of the version before. False if there is none.
pub fn forget_one(a: &App, profile: i64) -> Result<bool> {
    let _one = a.visual.writing.lock().unwrap_or_else(|e| e.into_inner());
    if a.db.write(|c| Ok(c.execute("DELETE FROM visual_profiles WHERE id=?1", [profile])?))? == 0 { return Ok(false) }
    let dir = home(a).join(profile.to_string());
    if dir.exists() { std::fs::remove_dir_all(&dir).with_context(|| format!("deleting {}", dir.display()))?; }
    Ok(true)
}
/// Deletes everything a plugin made, of every version of its model.
pub fn forget(a: &App, plugin: &str) -> Result<()> {
    let _one = a.visual.writing.lock().unwrap_or_else(|e| e.into_inner());
    let gone: Vec<i64> = a.db.write(|c| Ok(c.prepare("DELETE FROM visual_profiles WHERE plugin=?1 RETURNING id")?.query_map([plugin], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    for p in gone { let dir = home(a).join(p.to_string()); if dir.exists() { std::fs::remove_dir_all(&dir).with_context(|| format!("deleting {}", dir.display()))?; } }
    Ok(())
}

// Reading -----------------------------------------------------------------------------------------

/// A set of frames whose file is there as it was, and the scene it is of.
#[derive(Clone, Debug)]
pub struct SetRow { pub id: i64, pub profile: i64, pub scene: i64, pub path: String, pub size: i64, pub spacing: i64, pub stream: i32, pub time_base: (i64, i64), pub start_us: i64, pub frames: i64, pub missed: String, segment: i64, at: i64, bytes: i64, hash: String }
fn rows(c: &Connection, which: &str, values: impl rusqlite::Params) -> Result<Vec<SetRow>> {
    Ok(c.prepare_cached(&format!("SELECT v.id,v.profile_id,s.id,{},v.spacing,v.stream,v.tb_num,v.tb_den,v.start_us,v.frames,v.missed,v.segment,v.at_byte,v.bytes,v.hash,v.size
        FROM visual_sets v JOIN files f ON f.id=v.file_id AND f.size=v.size AND f.mtime_ns=v.mtime_ns AND f.missing_since IS NULL JOIN scenes s ON s.file_id=f.id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE {which}", crate::scenes::PATH))?
        .query_map(values, |r| Ok(SetRow { id: r.get(0)?, profile: r.get(1)?, scene: r.get(2)?, path: r.get(3)?, spacing: r.get(4)?, stream: r.get(5)?, time_base: (r.get(6)?, r.get(7)?), start_us: r.get(8)?, frames: r.get(9)?, missed: r.get(10)?, segment: r.get(11)?, at: r.get(12)?, bytes: r.get(13)?, hash: r.get(14)?, size: r.get(15)? }))?.collect::<rusqlite::Result<_>>()?)
}
pub fn set(c: &Connection, id: i64) -> Result<Option<SetRow>> { Ok(rows(c, "v.id=?1", [id])?.pop()) }
pub fn set_of(c: &Connection, scene: i64, profile: i64) -> Result<Option<SetRow>> { Ok(rows(c, "s.id=?1 AND v.profile_id=?2", [scene, profile])?.pop()) }
pub fn sets_in(c: &Connection, profile: i64, segment: i64) -> Result<Vec<SetRow>> { rows(c, "v.profile_id=?1 AND v.segment=?2", [profile, segment]) }
pub fn sets(c: &Connection, profile: i64) -> Result<Vec<SetRow>> { rows(c, "v.profile_id=?1", [profile]) }
/// Every profile, with the plugin that made it.
pub fn profiles(c: &Connection) -> Result<Vec<(i64, String, Profile)>> {
    Ok(c.prepare_cached("SELECT id,plugin,model,weights,preparation,dims FROM visual_profiles ORDER BY id")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, Profile { model: r.get(2)?, weights: r.get(3)?, preparation: r.get(4)?, dims: r.get::<_, i64>(5)? as usize })))?.collect::<rusqlite::Result<_>>()?)
}

/// Where they are, in the order disks like to be read.
impl SetRow {
    pub fn place(&self) -> (i64, i64) { (self.segment, self.at) }
    /// The first of its file's rows that is its own. Two sets never share one, also with a few stray bytes between them.
    pub fn first(&self, dims: usize) -> usize { self.at as usize / (HEAD + dims) }
}
impl Frames {
    pub fn dims(&self) -> usize { self.vectors.len() / self.times.len().max(1) }
    /// The vector of the frame in this window.
    pub fn vector(&self, window: u32) -> Option<&[u8]> { let i = self.times.binary_search_by_key(&window, |t| t.0).ok()?; self.vectors.chunks_exact(self.dims()).nth(i) }
}
fn bytes(a: &App, s: &SetRow, most: usize) -> Result<Vec<u8>> {
    let gone = match part(a, s.profile, s.segment, s.at, most.min(s.bytes as usize)) { Err(e) if e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) => e, r => return r };
    // They were moved since its row was read.
    match a.db.read(|c| set(c, s.id))? { Some(s) => part(a, s.profile, s.segment, s.at, most.min(s.bytes as usize)), None => Err(gone) }
}
fn part(a: &App, profile: i64, n: i64, at: i64, bytes: usize) -> Result<Vec<u8>> {
    let mut f = std::fs::File::open(segment(a, profile, n))?;
    f.seek(SeekFrom::Start(at as u64))?;
    let mut data = vec![0; bytes];
    f.read_exact(&mut data)?;
    Ok(data)
}
fn heads(data: &[u8]) -> Vec<(u32, i64)> { data.chunks_exact(HEAD).map(|t| (u32::from_le_bytes(t[..4].try_into().unwrap()), i64::from_le_bytes(t[4..].try_into().unwrap()))).collect() }
fn split(s: &SetRow, mut data: Vec<u8>) -> Frames { let vectors = data.split_off(s.frames as usize * HEAD); Frames { times: heads(&data), vectors } }
/// Only when the frames are.
pub fn times(a: &App, s: &SetRow) -> Result<Vec<(u32, i64)>> { Ok(heads(&bytes(a, s, s.frames as usize * HEAD)?)) }
/// As it is on the disk, for comparing many.
pub fn load(a: &App, s: &SetRow) -> Result<Frames> { Ok(split(s, bytes(a, s, usize::MAX)?)) }
/// The length of a vector.
pub fn length(v: &[u8]) -> f32 { (v.iter().map(|x| (*x as i8 as i32).pow(2)).sum::<i32>() as f32).sqrt() }
/// Checked against what was written.
pub fn open(a: &App, s: &SetRow) -> Result<Frames> {
    let data = bytes(a, s, usize::MAX)?;
    if sha(&data) != s.hash {
        // Without its row it counts as not looked at, so the next time vectors are made, these are too.
        a.db.write(|c| Ok(c.execute("DELETE FROM visual_sets WHERE id=?1 AND hash=?2", params![s.id, s.hash])?))?;
        bail!("The vectors of scene {} were damaged on the disk. Let them be made again", s.scene);
    }
    Ok(split(s, data))
}
