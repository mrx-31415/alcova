//! Work on individual files: probing new ones and making grid thumbnails.
use crate::db::{Db, now, refresh_scene};
use crate::jobs::{NORMAL, NewJob, insert};
use crate::{App, scan};
use anyhow::{Context, Result, anyhow, ensure};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const THUMB_WIDTH: u32 = 480;

pub fn file_path(app: &App, scene: i64) -> Result<Option<PathBuf>> {
    let p: Option<Option<String>> = app.db.read(|c| Ok(c.prepare_cached("SELECT path FROM scenes WHERE id=?1")?.query_row([scene], |r| r.get(0)).optional()?))?;
    Ok(p.flatten().map(|p| app.config.library.join(p)))
}

/// Runs a command with a time limit, so one broken file can't hold a slot forever.
fn output(cmd: &mut Command, limit: Duration) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().with_context(|| format!("starting {:?}", cmd.get_program()))?;
    let (mut so, mut se) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let out = std::thread::spawn(move || { let mut b = vec![]; let _ = so.read_to_end(&mut b); b });
    let err = std::thread::spawn(move || { let mut b = vec![]; let _ = se.read_to_end(&mut b); b });
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? { break s; }
        if start.elapsed() > limit { let _ = child.kill(); let _ = child.wait(); return Err(anyhow!("{:?} took longer than {limit:?}", cmd.get_program())); }
        std::thread::sleep(Duration::from_millis(10));
    };
    let (out, err) = (out.join().unwrap(), err.join().unwrap());
    ensure!(status.success(), "{:?} failed: {}", cmd.get_program(), String::from_utf8_lossy(&err).lines().last().unwrap_or(""));
    Ok(out)
}

/// Reads a new or changed file's metadata, and creates a scene for it if it has none.
pub fn probe(db: &Db, root: &Path, file: i64) -> Result<String> {
    let rel: Option<String> = db.read(|c| Ok(c.query_row("SELECT CASE WHEN d.path='' THEN f.name ELSE d.path||'/'||f.name END FROM files f JOIN folders d ON d.id=f.folder_id WHERE f.id=?1", [file], |r| r.get(0)).optional()?))?;
    let Some(rel) = rel else { return Ok("the file is no longer known".into()) };
    let path = root.join(&rel);
    let raw = output(Command::new("ffprobe").args(["-v", "error", "-of", "json", "-show_format", "-show_streams"]).arg(&path), Duration::from_secs(60))?;
    let v: Value = serde_json::from_slice(&raw)?;
    let stream = |kind: &str| v["streams"].as_array().and_then(|s| s.iter().find(|s| s["codec_type"] == kind && s["disposition"]["attached_pic"] != 1)).cloned().unwrap_or(Value::Null);
    let (video, audio) = (stream("video"), stream("audio"));
    ensure!(video.is_object(), "it has no video stream");
    let num = |v: &Value| v.as_str().and_then(|s| s.parse::<f64>().ok());
    let fps = video["avg_frame_rate"].as_str().and_then(|s| { let (a, b) = s.split_once('/')?; let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?); (b > 0.0).then(|| a / b) });
    let hash = scan::oshash(&path).ok();
    db.write(|c| {
        c.execute("UPDATE files SET duration=?2,video_codec=?3,audio_codec=?4,width=?5,height=?6,frame_rate=?7,bit_rate=?8,oshash=?9,phash=NULL WHERE id=?1",
            params![file, num(&v["format"]["duration"]), video["codec_name"].as_str(), audio["codec_name"].as_str(), video["width"].as_i64(), video["height"].as_i64(), fps, num(&v["format"]["bit_rate"]).map(|b| b as i64), hash])?;
        let mut scenes: Vec<i64> = c.prepare("SELECT scene_id FROM scene_files WHERE file_id=?1")?.query_map([file], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        if scenes.is_empty() {
            let id = c.query_row("INSERT INTO scenes(created_at,file_id) VALUES(?1,?2) RETURNING id", [now(), file], |r| r.get(0))?;
            c.execute("INSERT INTO scene_files VALUES(?1,?2)", [id, file])?;
            scenes.push(id);
        }
        for s in scenes { refresh_scene(c, s)?; insert(c, &thumb_job(s, NORMAL))?; }
        Ok(())
    })?;
    db.library_changed();
    Ok(String::new())
}

pub fn thumb_job(scene: i64, priority: i64) -> NewJob { NewJob::core("thumb", "cpu", priority, scene.to_string(), json!({"scene": scene})) }

pub fn thumb_path(app: &App, scene: i64, cover: Option<&str>) -> PathBuf {
    let v = cover.map(|c| &c[..c.len().min(8)]).unwrap_or("0");
    app.data.join(format!("thumbs/{:02x}/{scene}-{v}.jpg", scene & 0xff))
}

/// Returns the path of the scene's thumbnail, making it first if needed.
pub fn thumb(app: &App, scene: i64) -> Result<PathBuf> {
    let (cover, file, duration): (Option<String>, Option<String>, Option<f64>) = app.db.read(|c| Ok(c.prepare_cached("SELECT cover,path,duration FROM scenes WHERE id=?1")?
        .query_row([scene], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?))?.ok_or_else(|| anyhow!("no scene {scene}"))?;
    let dest = thumb_path(app, scene, cover.as_deref());
    if dest.exists() { return Ok(dest); }
    std::fs::create_dir_all(dest.parent().unwrap())?;
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = dest.with_extension(format!("{}.tmp", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let source = match &cover {
        Some(c) if c.len() > 4 && c.is_ascii() => std::fs::read(app.config.stash_blobs.join(&c[..2]).join(&c[2..4]).join(c)).with_context(|| format!("reading the cover of scene {scene}"))?,
        _ => {
            let file = file.ok_or_else(|| anyhow!("scene {scene} has neither cover nor file"))?;
            output(Command::new("ffmpeg").args(["-v", "error", "-ss", &format!("{:.1}", duration.unwrap_or(0.0) * 0.2), "-i"]).arg(app.config.library.join(file))
                .args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "mjpeg", "-q:v", "3", "-"]), Duration::from_secs(60))?
        }
    };
    let img = image::load_from_memory(&source).context("decoding the cover")?;
    let img = if img.width() > THUMB_WIDTH { img.resize(THUMB_WIDTH, u32::MAX, image::imageops::FilterType::Triangle) } else { img };
    let mut buf = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 82).encode_image(&img.to_rgb8())?;
    std::fs::write(&tmp, buf)?;
    std::fs::rename(&tmp, &dest)?;
    Ok(dest)
}

/// Queues thumbnails that don't exist yet, newest scenes first.
pub fn backfill_thumbs(app: &App) -> Result<usize> {
    let all: Vec<(i64, Option<String>)> = app.db.read(|c| Ok(c.prepare("SELECT id,cover FROM scenes ORDER BY created_at DESC,id DESC")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?))?;
    let jobs: Vec<NewJob> = all.iter().filter(|(id, c)| !thumb_path(app, *id, c.as_deref()).exists()).map(|(id, _)| thumb_job(*id, crate::jobs::BACKFILL)).collect();
    if !jobs.is_empty() { app.queue.enqueue_many(&jobs)?; }
    Ok(jobs.len())
}
