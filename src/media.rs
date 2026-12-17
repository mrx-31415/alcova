//! Work on individual files: probing new ones and making grid thumbnails.
use crate::db::{Db, now, refresh_scene};
use crate::jobs::{Ctx, NORMAL, NewJob, insert};
use crate::{App, pass, phash, scan};
use anyhow::{Context, Result, anyhow, ensure};
use image::RgbImage;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

const THUMB_WIDTH: u32 = 480;

/// Limits how many ffmpeg threads run at once, whichever jobs they belong to.
pub struct Slots { free: Mutex<usize>, total: usize, changed: Condvar }
impl Slots {
    pub fn new(total: usize) -> Self { Self { free: Mutex::new(total), total, changed: Condvar::new() } }
    fn take(&self, want: usize, playing: impl Fn() -> bool) -> Taken<'_> {
        let want = want.min(self.total);
        let mut free = self.free.lock().unwrap();
        loop {
            // While something is playing, leave three quarters of the machine alone.
            let keep = if playing() { (self.total * 3 / 4).min(self.total - want) } else { 0 };
            if *free >= want + keep { *free -= want; return Taken(self, want); }
            free = self.changed.wait_timeout(free, Duration::from_secs(2)).unwrap().0;
        }
    }
}
struct Taken<'a>(&'a Slots, usize);
impl Drop for Taken<'_> { fn drop(&mut self) { *self.0.free.lock().unwrap() += self.1; self.0.changed.notify_all(); } }

/// ffmpeg at low priority, so the UI and playback stay responsive.
fn ffmpeg(app: &App, threads: usize, args: &[String]) -> Result<Vec<u8>> {
    let _slot = app.slots.take(threads, || app.queue.playing());
    output(Command::new("nice").args(["-n", "10", "ffmpeg", "-v", "error", "-nostdin", "-y"]).args(args), Duration::from_secs(300))
}

/// Grabs frames in parallel. `exact` decodes up to the precise moment; otherwise the nearest
/// keyframe before it is good enough, which is several times cheaper.
fn frames(app: &App, file: &Path, times: &[f64], exact: bool, scale: &str) -> Result<Vec<RgbImage>> {
    let grab = |t: f64| -> Result<RgbImage> {
        let run = |before: &[&str], after: bool| -> Result<RgbImage> {
            let (seek, input) = (["-ss".to_string(), format!("{t}")], ["-i".to_string(), file.to_string_lossy().into_owned()]);
            let mut a: Vec<String> = ["-threads", "1"].iter().chain(before).map(|s| s.to_string()).collect();
            if after { a.extend(input); a.extend(seek) } else { a.extend(seek); a.extend(input) }
            a.extend(["-frames:v", "1", "-vf", scale, "-c:v", "bmp", "-f", "rawvideo", "-"].map(String::from));
            Ok(image::load_from_memory_with_format(&ffmpeg(app, 1, &a)?, image::ImageFormat::Bmp).context("ffmpeg returned no frame")?.to_rgb8())
        };
        // Some files can't seek well; fall back to more careful (and much slower) ways.
        if !exact && let Ok(i) = run(&["-skip_frame", "nokey", "-noaccurate_seek"], false) { return Ok(i); }
        run(&[], false).or_else(|_| run(&[], true)).with_context(|| format!("frame at {t:.1} s"))
    };
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<RgbImage>>> = Mutex::new(vec![None; times.len()]);
    let failed: Mutex<Option<anyhow::Error>> = Mutex::new(None);
    std::thread::scope(|s| for _ in 0..app.slots.total { s.spawn(|| loop {
        let i = next.fetch_add(1, Relaxed);
        if i >= times.len() || failed.lock().unwrap().is_some() { return; }
        match grab(times[i]) { Ok(f) => out.lock().unwrap()[i] = Some(f), Err(e) => *failed.lock().unwrap() = Some(e) }
    }); });
    if let Some(e) = failed.into_inner().unwrap() { return Err(e); }
    let frames: Vec<RgbImage> = out.into_inner().unwrap().into_iter().flatten().collect();
    ensure!(frames.iter().all(|f| f.dimensions() == frames[0].dimensions()), "the picture size changes during the video");
    Ok(frames)
}

struct Source { file: i64, path: PathBuf, duration: f64, hash: String, portrait: bool }
fn source(app: &App, scene: i64) -> Result<Source> {
    app.db.read(|c| Ok(c.prepare_cached("SELECT f.id,s.path,f.duration,f.oshash,f.height>f.width FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id=?1")?
        .query_row([scene], |r| Ok(Source { file: r.get(0)?, path: app.config.library.join(r.get::<_, String>(1)?), duration: r.get::<_, Option<f64>>(2)?.unwrap_or(0.0), hash: r.get::<_, Option<String>>(3)?.unwrap_or_default(), portrait: r.get::<_, Option<bool>>(4)?.unwrap_or(false) }))?))
        .and_then(|s| { ensure!(s.duration > 0.0 && s.hash.len() == 16, "the file has no known length or hash"); Ok(s) })
}

/// Makes the phash, sprites and preview in one pass over the file. That happens in a child process,
/// so a file that crashes or hangs the decoder can't take the server with it. Whatever it doesn't
/// manage is left to the separate, slower jobs, which use the ffmpeg command.
pub fn assets(app: &App, ctx: &Ctx, scene: i64) -> Result<()> {
    use std::io::{BufRead, BufReader};
    let s = source(app, scene)?;
    let mut left = vec!["phash", "sprite", "preview"];
    let threads = if app.queue.playing() { (app.slots.total / 4).max(1) } else { app.slots.total };
    let result = (|| -> Result<()> {
        let _slots = app.slots.take(threads, || false);
        let mut child = Command::new("nice").args(["-n", "10"]).arg(std::env::current_exe()?).arg("pass").arg(&s.path).arg(s.duration.to_string()).arg(&s.hash).arg(&app.data).arg(threads.to_string())
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0).spawn()?;
        let (tx, rx) = std::sync::mpsc::channel();
        let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
        std::thread::spawn(move || for l in BufReader::new(out).lines().map_while(Result::ok) { let _ = tx.send(l); });
        let errors = std::thread::spawn(move || BufReader::new(err).lines().map_while(Result::ok).last().unwrap_or_default());
        let (began, limit) = (Instant::now(), Duration::from_secs(120));
        loop {
            match rx.recv_timeout(limit.saturating_sub(began.elapsed())) {
                Ok(line) => {
                    let (what, value) = line.split_once(' ').unwrap_or((&line, ""));
                    ctx.mark(what, scene, began);
                    if what == "phash" { save_phash(app, scene, s.file, u64::from_str_radix(value, 16)? as i64)?; }
                    left.retain(|l| *l != what);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {
                    // The whole group, so its encoder goes too.
                    unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL); }
                    let _ = child.wait();
                    return Err(anyhow!("took longer than {limit:?}"));
                }
            }
        }
        let status = child.wait()?;
        ensure!(status.success(), "{status}: {}", errors.join().unwrap_or_default());
        Ok(())
    })();
    if let Err(e) = result {
        ensure!(!left.is_empty(), e);
        tracing::info!("scene {scene}: falling back to ffmpeg for {left:?}: {e:#}");
        for kind in left { app.queue.enqueue(&NewJob::core(kind, "cpu", if kind == "phash" { NORMAL + 5 } else { NORMAL - 5 }, scene.to_string(), json!({"scene": scene})))?; }
    }
    Ok(())
}

/// Asks the stash-box about a scene, unless it's already matched. Done once with the file hash,
/// which is instant, and again when the phash is known.
fn ask(c: &rusqlite::Connection, scene: i64) -> Result<()> {
    c.execute("INSERT INTO lookups(scene_id,state,at) VALUES(?1,'pending',?2) ON CONFLICT DO UPDATE SET state='pending',at=excluded.at WHERE state<>'matched'", [scene, now()])?;
    let mut j = NewJob::core("lookup", "net", NORMAL + 10, String::new(), json!({"scene": scene}));
    j.dedupe = None; // one may be finishing right now without having seen this scene
    insert(c, &j).map(drop)
}

pub fn phash(app: &App, ctx: &Ctx, scene: i64) -> Result<()> {
    let s = source(app, scene)?;
    let f = ctx.step("phash frames", scene, || frames(app, &s.path, &phash::times(s.duration), true, "scale=160:-2"))?;
    let h = phash::hash(&phash::sheet(&f, 5)) as i64;
    save_phash(app, scene, s.file, h)
}

fn save_phash(app: &App, scene: i64, file: i64, h: i64) -> Result<()> {
    app.db.write(|c| {
        c.execute("UPDATE files SET phash=?2 WHERE id=?1", [file, h])?;
        if app.stashbox.is_some() {
            ask(c, scene)?;
        }
        Ok(())
    })?;
    app.queue.changed();
    Ok(())
}

/// A sheet of small pictures for the player's timeline, with a WebVTT index.
pub fn sprite(app: &App, scene: i64) -> Result<()> {
    const N: usize = pass::SPRITES;
    let s = source(app, scene)?;
    let dir = app.data.join("sprites");
    let image = dir.join(format!("{}.jpg", s.hash));
    if image.exists() { return Ok(()); }
    std::fs::create_dir_all(&dir)?;
    let step = s.duration / N as f64;
    let f = frames(app, &s.path, &(0..N).map(|i| i as f64 * step).collect::<Vec<_>>(), false, if s.portrait { "scale=-2:160" } else { "scale=160:-2" })?;
    write_sprite(&dir, &s.hash, s.duration, &f)
}

pub fn write_sprite(dir: &Path, hash: &str, duration: f64, f: &[RgbImage]) -> Result<()> {
    let (w, h) = f[0].dimensions();
    let step = duration / f.len() as f64;
    let time = |t: f64| format!("{:02}:{:02}:{:06.3}", t as u64 / 3600, t as u64 / 60 % 60, t % 60.0);
    let vtt: String = (0..f.len()).map(|i| format!("{} --> {}\n{hash}.jpg#xywh={},{},{w},{h}\n\n", time(i as f64 * step), time((i + 1) as f64 * step), i as u32 % 9 * w, i as u32 / 9 * h)).collect();
    std::fs::write(dir.join(format!("{hash}.vtt")), format!("WEBVTT\n\n{vtt}"))?;
    save_jpeg(&phash::sheet(f, 9), &dir.join(format!("{hash}.jpg")), 80)
}

/// Twelve short clips from across the video, cut and encoded by one ffmpeg.
pub fn preview(app: &App, scene: i64) -> Result<()> {
    const N: usize = 12;
    let s = source(app, scene)?;
    let dest = app.data.join(format!("previews/{}.mp4", s.hash));
    if dest.exists() { return Ok(()); }
    std::fs::create_dir_all(dest.parent().unwrap())?;
    let (n, len) = if s.duration < N as f64 * 0.75 { (1, s.duration) } else { (N, 0.75) };
    let mut a: Vec<String> = vec![];
    for i in 0..n { a.extend(["-threads".into(), "1".into(), "-ss".into(), format!("{}", i as f64 * s.duration / n as f64), "-t".into(), format!("{len}"), "-i".into(), s.path.to_string_lossy().into_owned()]); }
    let mut graph: String = (0..n).map(|i| format!("[{i}:v:0]scale=640:-2,fps=30,setsar=1,format=yuv420p[v{i}];")).collect();
    graph += &(0..n).map(|i| format!("[v{i}]")).collect::<String>();
    graph += &format!("concat=n={n}:v=1[o]");
    let tmp = dest.with_extension("tmp");
    a.extend(["-filter_complex", &graph, "-map", "[o]", "-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-an", "-movflags", "+faststart", "-f", "mp4", &tmp.to_string_lossy()].map(String::from));
    ffmpeg(app, 4, &a)?;
    std::fs::rename(tmp, dest)?;
    Ok(())
}

fn save_jpeg(img: &RgbImage, dest: &Path, quality: u8) -> Result<()> {
    static N: AtomicUsize = AtomicUsize::new(0);
    let tmp = dest.with_extension(format!("{}.tmp", N.fetch_add(1, Relaxed)));
    let mut buf = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality).encode_image(img)?;
    std::fs::write(&tmp, buf)?;
    std::fs::rename(&tmp, dest)?;
    Ok(())
}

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
pub fn probe(db: &Db, root: &Path, file: i64, lookups: bool) -> Result<Vec<i64>> {
    let rel: Option<String> = db.read(|c| Ok(c.query_row("SELECT CASE WHEN d.path='' THEN f.name ELSE d.path||'/'||f.name END FROM files f JOIN folders d ON d.id=f.folder_id WHERE f.id=?1", [file], |r| r.get(0)).optional()?))?;
    let Some(rel) = rel else { return Ok(vec![]) };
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
            params![file, num(&v["format"]["duration"]).map(|d| (d * 100.0).round() / 100.0), video["codec_name"].as_str(), audio["codec_name"].as_str(), video["width"].as_i64(), video["height"].as_i64(), fps, num(&v["format"]["bit_rate"]).map(|b| b as i64), hash])?;
        let mut scenes: Vec<i64> = c.prepare("SELECT scene_id FROM scene_files WHERE file_id=?1")?.query_map([file], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        if scenes.is_empty() {
            let id = c.query_row("INSERT INTO scenes(created_at,file_id) VALUES(?1,?2) RETURNING id", [now(), file], |r| r.get(0))?;
            c.execute("INSERT INTO scene_files VALUES(?1,?2)", [id, file])?;
            scenes.push(id);
        }
        if lookups {
            for s in &scenes { ask(c, *s)?; }
        }
        // Identify everything first; what only makes browsing nicer comes after.
        for &s in &scenes {
            refresh_scene(c, s)?;
            insert(c, &thumb_job(s, NORMAL + 10))?;
            insert(c, &NewJob::core("assets", "video", NORMAL + 5, s.to_string(), json!({"scene": s})))?;
        }
        Ok(scenes)
    })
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
    let tag = crate::plugins::cover_tag();
    let theirs = dest.with_extension(format!("{}.jpg", &tag[..]));
    if !tag.is_empty() && theirs.exists() { return Ok(theirs); }
    std::fs::create_dir_all(dest.parent().unwrap())?;
    if !tag.is_empty() && let Some(b) = crate::plugins::Plugins::cover(app, scene) {
        save_thumb(&b, &theirs)?;
        return Ok(theirs);
    }
    if dest.exists() { return Ok(dest); }
    let source = match &cover {
        Some(c) if c.len() > 4 && c.is_ascii() => std::fs::read(app.data.join("covers").join(c)).or_else(|_| std::fs::read(app.config.stash_blobs.join(&c[..2]).join(&c[2..4]).join(c))).with_context(|| format!("reading the cover of scene {scene}"))?,
        _ => {
            let file = file.ok_or_else(|| anyhow!("scene {scene} has neither cover nor file"))?;
            output(Command::new("ffmpeg").args(["-v", "error", "-ss", &format!("{:.1}", duration.unwrap_or(0.0) * 0.2), "-i"]).arg(app.config.library.join(file))
                .args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "mjpeg", "-q:v", "3", "-"]), Duration::from_secs(60))?
        }
    };
    save_thumb(&source, &dest)?;
    Ok(dest)
}
fn save_thumb(source: &[u8], dest: &Path) -> Result<()> {
    let img = image::load_from_memory(source).context("decoding the cover")?;
    let img = if img.width() > THUMB_WIDTH { img.resize(THUMB_WIDTH, u32::MAX, image::imageops::FilterType::Triangle) } else { img };
    save_jpeg(&img.to_rgb8(), dest, 82)
}

/// Queues thumbnails that don't exist yet, newest scenes first.
pub fn backfill_thumbs(app: &App) -> Result<usize> {
    let all: Vec<(i64, Option<String>)> = app.db.read(|c| Ok(c.prepare("SELECT id,cover FROM scenes ORDER BY created_at DESC,id DESC")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?))?;
    let jobs: Vec<NewJob> = all.iter().filter(|(id, c)| !thumb_path(app, *id, c.as_deref()).exists()).map(|(id, _)| thumb_job(*id, crate::jobs::BACKFILL)).collect();
    if !jobs.is_empty() { app.queue.enqueue_many(&jobs)?; }
    Ok(jobs.len())
}
