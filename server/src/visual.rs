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
use std::io::{Seek, SeekFrom, Write};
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
pub struct Store { writing: Mutex<()> }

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

/// Until there is a request that asks for it.
#[cfg(test)]
pub fn options(plugin: &str, spacing: i64) -> Value { json!({"plugin": plugin, "kind": KIND, "spacing": spacing}) }

pub fn job(a: &App, scene: i64, options: &Value) -> Result<Option<Prepared>> {
    let id = plugins::kind_plugin(options);
    let Some((m, _, settings)) = plugins::working(a, &id, KIND)? else { return Ok(None) };
    let profile = m.profile.clone().context("Its manifest has no profile")?;
    let spacing = options["spacing"].as_i64().unwrap_or(SPACING);
    ensure!((1..=600).contains(&spacing), "A frame every {spacing} seconds isn't 1 to 600");
    let Some(v) = a.db.read(|c| found::video(c, scene))? else { bail!("The scene has no video to look at") };
    // Settings of a plugin don't count: what changes its vectors changes its profile.
    let same = a.db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM visual_sets s JOIN visual_profiles p ON p.id=s.profile_id WHERE p.plugin=?1 AND p.model=?2 AND p.weights=?3 AND p.preparation=?4 AND p.dims=?5 AND s.file_id=?6 AND s.size=?7 AND s.mtime_ns=?8 AND s.spacing=?9")?
        .exists(params![id, profile.model, profile.weights, profile.preparation, profile.dims as i64, v.file, v.bytes() as i64, v.mtime_ns, spacing])?))?;
    if same { return Ok(None) }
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

fn home(a: &App) -> PathBuf { a.data.join("visual") }
fn segment(a: &App, profile: i64, n: i64) -> PathBuf { home(a).join(profile.to_string()).join(format!("{n}.vec")) }
/// The numbers of the files in a profile's folder.
fn segments(dir: &Path) -> Vec<i64> {
    let mut all: Vec<i64> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.strip_suffix(".vec")?.parse().ok()).collect();
    all.sort_unstable();
    all
}
fn still(c: &Connection, scene: i64, file: &str) -> Result<found::Video> {
    found::video(c, scene)?.filter(|v| v.id == file).ok_or_else(|| anyhow!("The file changed while the plugin looked at it"))
}

#[allow(clippy::too_many_arguments)]
fn keep(a: &App, plugin: &str, scene: i64, file: &str, p: &Profile, spacing: i64, said: &Said, frames: &Frames) -> Result<()> {
    let _one = a.visual.writing.lock().unwrap_or_else(|e| e.into_inner());
    let profile: i64 = a.db.write(|c| {
        still(c, scene, file)?;
        let is = params![plugin, p.model, p.weights, p.preparation, p.dims as i64];
        let known = c.prepare_cached("SELECT id FROM visual_profiles WHERE plugin=?1 AND model=?2 AND weights=?3 AND preparation=?4 AND dims=?5")?.query_row(is, |r| r.get(0)).optional()?;
        if let Some(id) = known { return Ok(id) }
        c.execute("INSERT INTO visual_profiles(plugin,model,weights,preparation,dims,made_at) VALUES(?1,?2,?3,?4,?5,?6)", params![plugin, p.model, p.weights, p.preparation, p.dims as i64, now()])?;
        Ok(c.last_insert_rowid())
    })?;
    // Times first, then the vectors one after another, as they are searched.
    let mut data = Vec::with_capacity(frames.times.len() * HEAD + frames.vectors.len());
    for (w, pts) in &frames.times { data.extend_from_slice(&w.to_le_bytes()); data.extend_from_slice(&pts.to_le_bytes()); }
    data.extend_from_slice(&frames.vectors);
    let dir = home(a).join(profile.to_string());
    std::fs::create_dir_all(&dir)?;
    let last = segments(&dir).last().copied();
    let n = match last { Some(n) if std::fs::metadata(segment(a, profile, n))?.len() < SEGMENT => n, Some(n) => n + 1, None => 1 };
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(segment(a, profile, n)).context("opening the file for vectors")?;
    let at = f.seek(SeekFrom::End(0))?;
    let kept = f.write_all(&data).and_then(|_| f.sync_all()).context("writing the vectors").and_then(|_| { if last != Some(n) { settled(&dir)?; settled(&home(a))?; settled(&a.data)?; } Ok(()) }).and_then(|_| a.db.write(|c| {
        // Replaced while they were written: these are another video's.
        let v = still(c, scene, file)?;
        c.prepare_cached("DELETE FROM visual_sets WHERE profile_id=?1 AND file_id=?2")?.execute([profile, v.file])?;
        c.prepare_cached("INSERT INTO visual_sets(profile_id,file_id,size,mtime_ns,spacing,stream,tb_num,tb_den,start_us,frames,missed,segment,at_byte,bytes,hash,made_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)")?
            .execute(params![profile, v.file, v.bytes() as i64, v.mtime_ns, spacing, said.stream, said.time_base.0, said.time_base.1, said.start_us, frames.times.len() as i64, serde_json::to_string(&said.missed)?, n, at as i64, data.len() as i64, sha(&data), now()])?;
        Ok(())
    }));
    // Nothing points at them, so they can go again.
    if kept.is_err() { let _ = f.set_len(at); }
    kept?;
    drop(f);
    unused(a, profile, n)
}
/// New names in a folder outlast a power cut too.
fn settled(dir: &Path) -> Result<()> { if cfg!(unix) { std::fs::File::open(dir)?.sync_all()?; } Ok(()) }
/// Deletes the files of a profile below `below` that nothing is in any more.
fn unused(a: &App, profile: i64, below: i64) -> Result<()> {
    let used: HashSet<i64> = a.db.read(|c| Ok(c.prepare_cached("SELECT DISTINCT segment FROM visual_sets WHERE profile_id=?1")?.query_map([profile], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    for n in segments(&home(a).join(profile.to_string())) { if n < below && !used.contains(&n) { std::fs::remove_file(segment(a, profile, n))?; } }
    Ok(())
}

/// Brings files and rows together when the server starts, such as after a backup of only one of them was put back.
pub fn tidy(a: &App) -> Result<()> {
    let _one = a.visual.writing.lock().unwrap_or_else(|e| e.into_inner());
    let (profiles, ends) = a.db.read(|c| Ok((
        c.prepare("SELECT id FROM visual_profiles")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<HashSet<i64>>>()?,
        c.prepare("SELECT id,profile_id,segment,at_byte+bytes FROM visual_sets")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<Vec<(i64, i64, i64, i64)>>>()?)))?;
    // A disk that is away or can't be read isn't one without vectors: nothing is forgotten because of it.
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
/// Deletes everything a plugin made, of every version of its model.
pub fn forget(a: &App, plugin: &str) -> Result<()> {
    let _one = a.visual.writing.lock().unwrap_or_else(|e| e.into_inner());
    let gone: Vec<i64> = a.db.write(|c| Ok(c.prepare("DELETE FROM visual_profiles WHERE plugin=?1 RETURNING id")?.query_map([plugin], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    for p in gone { let dir = home(a).join(p.to_string()); if dir.exists() { std::fs::remove_dir_all(&dir).with_context(|| format!("deleting {}", dir.display()))?; } }
    Ok(())
}

/// The frames of a scene's video as it is now, checked against what was written.
#[cfg(test)]
pub fn read(a: &App, scene: i64, profile: i64) -> Result<Option<(i64, Frames)>> {
    use std::io::Read;
    let row: Option<(i64, i64, i64, i64, i64, String)> = a.db.read(|c| {
        let Some(v) = found::video(c, scene)? else { return Ok(None) };
        Ok(c.prepare_cached("SELECT id,segment,at_byte,bytes,frames,hash FROM visual_sets WHERE profile_id=?1 AND file_id=?2 AND size=?3 AND mtime_ns=?4")?
            .query_row(params![profile, v.file, v.bytes() as i64, v.mtime_ns], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).optional()?)
    })?;
    let Some((id, n, at, bytes, frames, hash)) = row else { return Ok(None) };
    let mut f = std::fs::File::open(segment(a, profile, n))?;
    f.seek(SeekFrom::Start(at as u64))?;
    let mut data = vec![0; bytes as usize];
    f.read_exact(&mut data)?;
    ensure!(sha(&data) == hash, "the vectors of scene {scene} were damaged");
    let vectors = data.split_off(frames as usize * HEAD);
    Ok(Some((id, Frames { times: data.chunks_exact(HEAD).map(|t| (u32::from_le_bytes(t[..4].try_into().unwrap()), i64::from_le_bytes(t[4..].try_into().unwrap()))).collect(), vectors })))
}
