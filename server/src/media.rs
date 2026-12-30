//! Looking at a video file: what is in it, and the pictures made from it. It happens in a helper process, so a file that
//! crashes or hangs the decoder can't take the server with it. The helper gets one question and answers line by line.
use crate::{phash, system};
use anyhow::{Context, Result, anyhow, bail, ensure};
use image::RgbImage;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_int};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

pub const VIDEO: [&str; 18] = ["mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "asf", "mpg", "mpeg", "m2ts", "mts", "ts", "flv", "ogv", "3gp", "rm", "rmvb"];
pub const SPRITES: usize = 81;
const CLIPS: usize = 12;
const CLIP_SECONDS: f64 = 0.75;
const PREVIEW_WIDTH: u32 = 640;
const COVER_WIDTH: u32 = 1440;

// The libraries -------------------------------------------------------------------------------

#[repr(C)]
struct RawVideo { _p: [u8; 0] }
#[repr(C)]
struct RawClip { _p: [u8; 0] }
#[repr(C)]
struct RawAbout { duration: f64, fps: f64, bit_rate: i64, width: c_int, height: c_int, container: [c_char; 64], video: [c_char; 32], audio: [c_char; 32] }
#[repr(C)]
struct RawClipAbout {
    container: [c_char; 16], codec: [c_char; 16],
    streams: c_int, profile: c_int, level: c_int, depth: c_int, is420: c_int, width: c_int, height: c_int, frames: c_int, written: c_int,
    duration: f64, fps: f64, avcc: [u8; 3],
}
unsafe extern "C" {
    fn video_open(path: *const c_char, out: *mut *mut RawVideo, w: *mut c_int, h: *mut c_int, rotated: *mut c_int, threads: c_int) -> c_int;
    fn video_turn(v: *mut RawVideo, w: *mut c_int, h: *mut c_int) -> c_int;
    fn video_close(v: *mut RawVideo);
    fn video_at(v: *mut RawVideo, us: i64, keyframes_only: c_int) -> c_int;
    fn video_on(v: *mut RawVideo, us: i64) -> c_int;
    fn video_toward(v: *mut RawVideo, us: i64, within: i64) -> c_int;
    fn video_exactly(v: *mut RawVideo, stream: c_int, num: i64, den: i64, pts: i64) -> c_int;
    fn video_next(v: *mut RawVideo, keyframes_only: c_int) -> c_int;
    fn video_time(v: *mut RawVideo) -> f64;
    fn video_fps(v: *mut RawVideo) -> f64;
    fn video_colorspace(v: *mut RawVideo) -> c_int;
    fn video_scale(v: *mut RawVideo, yuv: c_int, w: c_int, h: c_int, out: *mut u8) -> c_int;
    fn video_error(code: c_int, buf: *mut c_char, n: usize);
    fn video_about(path: *const c_char, out: *mut RawAbout) -> c_int;
    fn clip_check(path: *const c_char, out: *const c_char, most_frames: c_int, about: *mut RawClipAbout) -> c_int;
    fn clip_open(path: *const c_char, w: c_int, h: c_int, fps: f64, colorspace: c_int, out: *mut *mut RawClip) -> c_int;
    fn clip_put(c: *mut RawClip, yuv: *const u8) -> c_int;
    fn clip_finish(c: *mut RawClip) -> c_int;
    fn clip_close(c: *mut RawClip);
}
fn check(code: c_int) -> Result<()> {
    if code >= 0 { return Ok(()); }
    let mut buf = [0 as c_char; 128];
    unsafe { video_error(code, buf.as_mut_ptr(), buf.len()); }
    match text(&buf).unwrap_or_default().as_str() {
        "Invalid data found when processing input" | "End of file" => bail!("it is damaged, or not a video"),
        "Stream not found" => bail!("there is no video in it"),
        m => bail!("{m}"),
    }
}
fn text(b: &[c_char]) -> Option<String> { Some(unsafe { CStr::from_ptr(b.as_ptr()) }.to_string_lossy().into_owned()).filter(|s| !s.is_empty()) }

struct Video { raw: *mut RawVideo, width: u32, height: u32, jumps: bool }
impl Video {
    /// `jumps` is false for files whose index is missing or wrong: those are read from the start.
    fn open(path: &Path, jumps: bool) -> Result<Self> { Self::with(path, jumps, 1) }
    fn with(path: &Path, jumps: bool, threads: usize) -> Result<Self> {
        let p = system::c_path(path)?;
        let (mut raw, mut w, mut h, mut turned) = (std::ptr::null_mut(), 0, 0, 0);
        check(unsafe { video_open(p.as_ptr(), &mut raw, &mut w, &mut h, &mut turned, threads as c_int) })?;
        let mut v = Self { raw, width: 0, height: 0, jumps };
        check(unsafe { video_turn(raw, &mut w, &mut h) })?;
        ensure!(w > 0 && h > 0, "the video has no size");
        (v.width, v.height) = (w as u32, h as u32);
        Ok(v)
    }
    fn at(&mut self, t: f64, keyframe: bool) -> Result<()> {
        let us = (t * 1e6) as i64;
        check(unsafe { if self.jumps { video_at(self.raw, us, keyframe as c_int) } else { video_on(self.raw, us) } }).with_context(|| format!("picture at {t:.1} s"))
    }
    /// Like `at`, but goes on from where it is when that is shorter, and only as far as it comes `within` that time.
    fn toward(&mut self, t: f64, within: Option<Duration>) -> Result<()> {
        check(unsafe { video_toward(self.raw, (t * 1e6) as i64, within.map_or(0, |d| (d.as_micros() as i64).max(1))) }).with_context(|| format!("picture at {t:.1} s"))
    }
    /// The frame with exactly this time, or an error.
    fn exactly(&mut self, e: &Exact) -> Result<()> { check(unsafe { video_exactly(self.raw, e.stream, e.time_base.0, e.time_base.1, e.pts) }).with_context(|| format!("frame {} of stream {}", e.pts, e.stream)) }
    fn time(&self) -> f64 { unsafe { video_time(self.raw) } }
    fn rgb(&mut self, w: u32, h: u32) -> Result<RgbImage> {
        let mut b = vec![0; (w * h * 3) as usize];
        check(unsafe { video_scale(self.raw, 0, w as c_int, h as c_int, b.as_mut_ptr()) })?;
        for p in b.chunks_exact_mut(3) { p.swap(0, 2); }
        Ok(RgbImage::from_raw(w, h, b).unwrap())
    }
    /// The other side of a picture scaled to `to`, kept even like ffmpeg's `scale=to:-2`.
    fn other(to: u32, side: u32, other: u32) -> u32 { (((to as u64 * other as u64 + side as u64) / (side as u64 * 2)) * 2).max(2) as u32 }
}
impl Drop for Video { fn drop(&mut self) { unsafe { video_close(self.raw) } } }

struct Part { frames: Vec<u8>, height: u32, fps: f64, colorspace: c_int }
/// Continues from the picture just decoded and collects the next seconds at a constant frame rate.
fn part(v: &mut Video, seconds: f64) -> Result<Part> {
    let mut c = Cut::new(v);
    let count = c.frames(seconds);
    c.next(v, count)
}
/// A stretch of a video, taken a piece at a time: its frames as they are would fill the memory.
struct Cut { fps: f64, height: u32, colorspace: c_int, start: f64, given: usize, last: Vec<u8> }
impl Cut {
    /// From the picture the video is at.
    fn new(v: &Video) -> Self {
        let fps = match unsafe { video_fps(v.raw) } { f if f.is_finite() && f >= 1.0 => if f > 31.0 { if f / 2.0 <= 31.0 { f / 2.0 } else { 30.0 } } else { f }, _ => 30.0 };
        Self { fps, height: Video::other(PREVIEW_WIDTH, v.width, v.height), colorspace: unsafe { video_colorspace(v.raw) }, start: unsafe { video_time(v.raw) }, given: 0, last: vec![] }
    }
    fn frames(&self, seconds: f64) -> usize { (seconds * self.fps).round().max(1.0) as usize }
    fn next(&mut self, v: &mut Video, count: usize) -> Result<Part> {
        let size = (PREVIEW_WIDTH * self.height * 3 / 2) as usize;
        let mut frames = vec![0; size * count];
        let mut shown = 0;
        while shown < count {
            let due = (((unsafe { video_time(v.raw) } - self.start) * self.fps + 0.5).floor().max(0.0) as usize + 1).saturating_sub(self.given).min(count);
            if due > shown {
                check(unsafe { video_scale(v.raw, 1, PREVIEW_WIDTH as c_int, self.height as c_int, frames[(due - 1) * size..].as_mut_ptr()) })?;
                // Where the source skipped a beat, hold the new picture.
                for i in shown..due - 1 { frames.copy_within((due - 1) * size..due * size, i * size); }
                shown = due;
            }
            if shown < count && unsafe { video_next(v.raw, 0) } < 0 {
                // The video is over: its last picture stays, which may be from the piece before.
                for i in shown..count { if shown == 0 { frames[i * size..(i + 1) * size].copy_from_slice(&self.last); } else { frames.copy_within((shown - 1) * size..shown * size, i * size); } }
                shown = count;
            }
        }
        self.given += count;
        self.last = frames[(count - 1) * size..].to_vec();
        Ok(Part { frames, height: self.height, fps: self.fps, colorspace: self.colorspace })
    }
}
struct Writer(*mut RawClip);
impl Drop for Writer { fn drop(&mut self) { unsafe { clip_close(self.0) } } }
/// Writes the parts in order, as they become available.
fn write_preview(parts: mpsc::Receiver<(usize, Part)>, count: usize, dest: &Path) -> Result<()> {
    let part_name = dest.with_extension("part");
    let path = system::c_path(&part_name)?;
    let (mut waiting, mut next, mut out) = (std::collections::HashMap::new(), 0, None);
    for (i, p) in parts {
        waiting.insert(i, p);
        while let Some(p) = waiting.remove(&next) {
            if out.is_none() {
                let mut raw = std::ptr::null_mut();
                check(unsafe { clip_open(path.as_ptr(), PREVIEW_WIDTH as c_int, p.height as c_int, p.fps, p.colorspace, &mut raw) }).context("starting the preview")?;
                out = Some(Writer(raw));
            }
            let Some(Writer(raw)) = out else { unreachable!() };
            for f in p.frames.chunks_exact((PREVIEW_WIDTH * p.height * 3 / 2) as usize) { check(unsafe { clip_put(raw, f.as_ptr()) })?; }
            next += 1;
        }
    }
    ensure!(next == count, "only {next} of {count} parts of the preview could be read");
    if let Some(w) = out { check(unsafe { clip_finish(w.0) }).context("finishing the preview")?; }
    Ok(std::fs::rename(part_name, dest)?)
}

// The helper ----------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Debug)]
pub enum Question { About { path: PathBuf }, Pictures(Wanted), /** A clip a plugin made: what is in it, and a clean copy at `out` */ Clip { path: PathBuf, out: PathBuf, most_frames: usize } }
/// Where to put what. Anything left out isn't made.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Wanted { pub path: PathBuf, pub duration: f64, pub threads: usize, pub phash: bool, pub sprites: Option<PathBuf>, pub preview: Option<PathBuf>, pub cover: Option<PathBuf>, #[serde(default)] pub moments: Vec<MomentWanted> }
/// A picture and a short clip from one moment, where they are wanted.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MomentWanted { pub at: f64, /** How long the clip is */ #[serde(default = "moment_seconds")] pub seconds: f64, pub picture: Option<PathBuf>, pub clip: Option<PathBuf> }
#[derive(Serialize, Deserialize, Debug, Default, PartialEq)]
pub struct About { pub duration: Option<f64>, pub frame_rate: Option<f64>, pub bit_rate: Option<i64>, pub width: i64, pub height: i64, pub container: String, pub video: String, pub audio: Option<String>, pub oshash: Option<String> }
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub enum Made { Phash(String), Sprites, Preview, Cover, /** The moment at this place in the list */ Moment(usize) }

pub fn helper() -> Result<()> {
    system::step_back();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    // The server keeps this open as long as it lives, so if it's gone nobody waits for an answer.
    std::thread::spawn(|| { let _ = std::io::stdin().read_to_end(&mut vec![]); std::process::exit(1) });
    let say = |v: String| -> Result<()> { let mut o = std::io::stdout().lock(); writeln!(o, "{v}")?; Ok(o.flush()?) };
    match serde_json::from_str(&line)? {
        Question::About { path } => say(serde_json::to_string(&about(&path)?)?),
        Question::Pictures(w) => pictures(&w, &|m| say(serde_json::to_string(&m)?)),
        Question::Clip { path, out, most_frames } => say(serde_json::to_string(&clip(&path, &out, most_frames)?)?),
    }
}

/// Asks a helper, and gives each answer as it comes. An error is what the helper said last.
pub fn ask<T: DeserializeOwned>(q: &Question, limit: Duration, mut each: impl FnMut(T) -> Result<()>) -> Result<()> {
    let mut child = command()?.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().context("starting a helper")?;
    let (mut to, out, mut err) = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || for l in BufReader::new(out).lines().map_while(Result::ok) { if tx.send(l).is_err() { return; } });
    let errors = std::thread::spawn(move || { let mut b = vec![]; let _ = err.read_to_end(&mut b); String::from_utf8_lossy(&b).trim().to_string() });
    let sent = writeln!(to, "{}", serde_json::to_string(q)?);
    let began = Instant::now();
    let result = loop {
        match rx.recv_timeout(limit.saturating_sub(began.elapsed())) {
            Ok(line) if cfg!(test) && !line.starts_with(['{', '"']) => {}
            Ok(line) => if let Err(e) = serde_json::from_str(&line).map_err(Into::into).and_then(&mut each) { break Err(e) },
            Err(mpsc::RecvTimeoutError::Disconnected) => break Ok(()),
            Err(_) => break Err(anyhow!("it took longer than {} seconds", limit.as_secs())),
        }
    };
    if result.is_err() { let _ = child.kill(); }
    let status = child.wait()?;
    result?;
    let said = errors.join().unwrap_or_default();
    ensure!(status.success(), "{}", said.strip_prefix("Error: ").filter(|s| !s.is_empty()).unwrap_or("the file crashed the decoder").lines().next().unwrap_or_default());
    Ok(sent?)
}
#[cfg(not(test))]
fn command() -> Result<Command> { let mut c = Command::new(std::env::current_exe()?); c.arg("look"); Ok(c) }
/// Tests run inside a program of their own, where one of the tests plays the helper.
#[cfg(test)]
fn command() -> Result<Command> { let mut c = Command::new(std::env::current_exe()?); c.args(["tests::the_helper", "--exact", "--ignored", "--nocapture", "-q"]); Ok(c) }

/// What is in a clip a plugin made. Whether that is allowed is for the plugin's rules to say.
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, Default)]
pub struct ClipFacts {
    /// `mp4`, `webm`, or empty for anything else
    pub container: String, pub codec: String, pub streams: i64, pub profile: i64, pub level: i64, pub depth: i64, pub is420: bool,
    pub width: i64, pub height: i64, pub frames: i64, pub duration: f64, pub fps: f64, pub avcc: [u8; 3],
    /// Whether the copy without metadata was written
    pub written: bool,
}
/// Decodes every frame, so a clip that would fail to play fails here instead.
fn clip(path: &Path, out: &Path, most_frames: usize) -> Result<ClipFacts> {
    let (p, o) = (system::c_path(path)?, system::c_path(out)?);
    let mut a: RawClipAbout = unsafe { std::mem::zeroed() };
    check(unsafe { clip_check(p.as_ptr(), o.as_ptr(), most_frames.min(c_int::MAX as usize) as c_int, &mut a) })?;
    Ok(ClipFacts {
        container: text(&a.container).unwrap_or_default(), codec: text(&a.codec).unwrap_or_default(), streams: a.streams.into(), profile: a.profile.into(),
        level: a.level.into(), depth: a.depth.into(), is420: a.is420 != 0, width: a.width.into(), height: a.height.into(), frames: a.frames.into(),
        duration: a.duration, fps: a.fps, avcc: a.avcc, written: a.written != 0,
    })
}

fn about(path: &Path) -> Result<About> {
    let p = system::c_path(path)?;
    let mut a: RawAbout = unsafe { std::mem::zeroed() };
    check(unsafe { video_about(p.as_ptr(), &mut a) })?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let container = match text(&a.container).unwrap_or_default().split(',').next().unwrap_or("") { "mov" => "mp4".into(), "matroska" if ext == "webm" => ext, c => c.into() };
    Ok(About {
        duration: (a.duration > 0.0).then(|| (a.duration * 100.0).round() / 100.0), frame_rate: (a.fps > 0.0).then_some(a.fps), bit_rate: (a.bit_rate > 0).then_some(a.bit_rate),
        width: a.width as i64, height: a.height as i64, container, video: text(&a.video).unwrap_or_default(), audio: text(&a.audio), oshash: oshash(path).ok(),
    })
}

/// OpenSubtitles' hash, which shared databases know files by: the size plus the first and last 64 KiB.
pub fn oshash(path: &Path) -> Result<String> {
    use std::io::{Seek, SeekFrom};
    const N: usize = 65536;
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    ensure!(size >= N as u64, "too small to hash");
    let mut buf = vec![0u8; N * 2];
    f.read_exact(&mut buf[..N])?;
    f.seek(SeekFrom::End(-(N as i64)))?;
    f.read_exact(&mut buf[N..])?;
    Ok(format!("{:016x}", buf.chunks_exact(8).fold(size, |a, b| a.wrapping_add(u64::from_le_bytes(b.try_into().unwrap())))))
}

/// One pass over the file for everything: one reader per thread, which share the jumping around.
fn pictures(w: &Wanted, say: &(dyn Fn(Made) -> Result<()> + Sync)) -> Result<()> {
    ensure!(w.duration > 0.0, "its length isn't known");
    let main = Wanted { moments: vec![], ..w.clone() };
    if main.phash || main.sprites.is_some() || main.preview.is_some() || main.cover.is_some() {
        if let Err(first) = pass(&main, true, say) {
            // Some files can't be jumped around in. Reading them from the start is slow, and gives everything but the preview.
            let slow = Wanted { threads: 1, preview: None, ..main };
            pass(&slow, false, say).map_err(|_| first)?;
        }
    }
    if w.moments.is_empty() { Ok(()) } else { moments(w, say) }
}
const MOMENT_WIDTH: u32 = 640;
/// How long an MP4 file is by its own header, which takes a few small reads. None if it can't be told.
pub fn clip_seconds(path: &Path) -> Option<f64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let mut at = 0u64;
    loop {
        f.seek(SeekFrom::Start(at)).ok()?;
        let mut b = vec![];
        (&mut f).take(48).read_to_end(&mut b).ok()?;
        let four = |i: usize| b.get(i..i + 4).map(|x| u32::from_be_bytes(x.try_into().unwrap()));
        let eight = |i: usize| Some(u64::from(four(i)?) << 32 | u64::from(four(i + 4)?));
        let size = match four(0)? { 1 => eight(8)?, n => u64::from(n) };
        match b.get(4..8)? {
            // What is inside comes right after its name.
            b"moov" => at += 8,
            b"mvhd" => {
                let (scale, long) = if *b.get(8)? == 0 { (four(20)?, u64::from(four(24)?)) } else { (four(28)?, eight(32)?) };
                return (scale > 0).then(|| long as f64 / f64::from(scale));
            }
            _ if size < 8 => return None,
            _ => at = at.checked_add(size)?,
        }
    }
}
/// How long a moment's clip is, unless it is set.
pub const MOMENT_SECONDS: f64 = 10.0;
fn moment_seconds() -> f64 { MOMENT_SECONDS }
/// One past the end is taken from the end.
fn clip_start(at: f64, duration: f64) -> f64 { at.clamp(0.0, (duration - 0.5).max(0.0)) }
/// How long a clip comes out, as it can't last longer than the video.
pub fn clip_length(at: f64, seconds: f64, duration: f64) -> f64 { seconds.min(duration - clip_start(at, duration)).max(0.5) }
/// A picture and a few seconds from each moment. One that can't be made doesn't stop the others.
fn moments(w: &Wanted, say: &(dyn Fn(Made) -> Result<()> + Sync)) -> Result<()> {
    let mut v = Video::open(&w.path, true)?;
    let mut first = None;
    for (i, m) in w.moments.iter().enumerate() {
        let t = clip_start(m.at, w.duration);
        let one = |v: &mut Video| -> Result<()> {
            v.at(t, false)?;
            if let Some(dest) = &m.picture { let width = v.width.min(MOMENT_WIDTH).max(2) & !1; save_jpeg(&v.rgb(width, Video::other(width, v.width, v.height))?, dest, 85)?; }
            if let Some(dest) = &m.clip {
                let mut c = Cut::new(v);
                let (all, piece) = (c.frames(clip_length(m.at, m.seconds, w.duration)), c.frames(1.0));
                // Written while the next second is read, so that no more than a few seconds are in memory.
                let (tx, rx) = mpsc::sync_channel(1);
                std::thread::scope(|s| -> Result<()> {
                    let writer = s.spawn(move || write_preview(rx, all.div_ceil(piece), dest));
                    let read = (0..all.div_ceil(piece)).try_for_each(|i| { let p = c.next(v, piece.min(all - i * piece))?; tx.send((i, p)).context("the clip couldn't be written") });
                    drop(tx);
                    // Why writing failed says more than that it did.
                    writer.join().map_err(|_| anyhow!("writing the clip failed"))??;
                    read
                })?;
            }
            say(Made::Moment(i))
        };
        if let Err(e) = one(&mut v) { first.get_or_insert(e); }
    }
    first.map_or(Ok(()), Err)
}
fn pass(w: &Wanted, jumps: bool, say: &(dyn Fn(Made) -> Result<()> + Sync)) -> Result<()> {
    #[derive(Clone, Copy)]
    enum Task { Exact(usize), Key(usize) }
    let times = phash::times(w.duration);
    let sprite_at = |i: usize| i as f64 * w.duration / SPRITES as f64;
    // A video too short for twelve parts is shown as it is.
    let (clips, seconds) = if w.duration < CLIPS as f64 * CLIP_SECONDS { (1, w.duration) } else { (CLIPS, CLIP_SECONDS) };
    let mut tasks: Vec<Task> = vec![];
    // The exact pictures come first: finding out what a scene is depends on them, and every other one starts a part of the preview.
    if w.phash || w.preview.is_some() || w.cover.is_some() { tasks.extend((0..phash::FRAMES).map(Task::Exact)); }
    if w.sprites.is_some() { tasks.extend((0..SPRITES).map(Task::Key)); }
    let at = |t: &Task| match *t { Task::Exact(i) => times[i], Task::Key(i) => sprite_at(i) };
    if !jumps { tasks.sort_by(|a, b| at(a).total_cmp(&at(b))); }
    let next = AtomicUsize::new(0);
    let failed: Mutex<Option<anyhow::Error>> = Mutex::new(None);
    let sheets: [Mutex<Vec<Option<RgbImage>>>; 2] = [Mutex::new(vec![None; phash::FRAMES]), Mutex::new(vec![None; SPRITES])];
    let put = |which: usize, i: usize, p: RgbImage| { let mut s = sheets[which].lock().unwrap(); s[i] = Some(p); s.iter().all(Option::is_some).then(|| s.iter().flatten().cloned().collect::<Vec<_>>()) };
    let (tx, rx) = mpsc::channel();
    std::thread::scope(|s| -> Result<()> {
        let writer = w.preview.as_ref().map(|dest| s.spawn(move || { write_preview(rx, clips, dest)?; say(Made::Preview) }));
        for _ in 0..w.threads.max(1) {
            let (tx, next, failed, tasks, times, put) = (tx.clone(), &next, &failed, &tasks, &times, &put);
            s.spawn(move || {
                let work = || -> Result<()> {
                    let mut v = Video::open(&w.path, jumps)?;
                    while let Some(task) = tasks.get(next.fetch_add(1, Relaxed)).filter(|_| failed.lock().unwrap().is_none()) {
                        match *task {
                            Task::Exact(i) => {
                                v.at(times[i], false)?;
                                let small = v.rgb(160, Video::other(160, v.width, v.height))?;
                                if let Some(all) = put(0, i, small) {
                                    if w.phash { say(Made::Phash(format!("{:016x}", phash::hash(&phash::sheet(&all, 5)))))?; }
                                    if let Some(dest) = &w.cover { cover(w, jumps, times[best(&all)], dest, say)?; }
                                }
                                if w.preview.is_some() && clips > 1 && i % 2 == 0 && i / 2 < clips { let _ = tx.send((i / 2, part(&mut v, seconds)?)); }
                                if w.preview.is_some() && clips == 1 && i == 0 { v.at(0.0, false)?; let _ = tx.send((0, part(&mut v, seconds)?)); }
                            }
                            Task::Key(i) => {
                                v.at(sprite_at(i), true)?;
                                let (pw, ph) = if v.height > v.width { (Video::other(160, v.height, v.width), 160) } else { (160, Video::other(160, v.width, v.height)) };
                                let small = v.rgb(pw, ph)?;
                                if let Some(all) = put(1, i, small) { save_jpeg(&phash::sheet(&all, 9), w.sprites.as_ref().unwrap(), 80)?; say(Made::Sprites)?; }
                            }
                        }
                    }
                    Ok(())
                };
                if let Err(e) = work() { failed.lock().unwrap().get_or_insert(e); }
            });
        }
        drop(tx);
        let written = writer.map_or(Ok(()), |t| t.join().map_err(|_| anyhow!("writing the preview failed"))?);
        match failed.lock().unwrap().take() { Some(e) => Err(e), None => written }
    })
}
/// Which of the pictures says most: not black, not a fade, not blurred, and not from the very start or end.
fn best(all: &[RgbImage]) -> usize {
    let score = |p: &RgbImage| {
        let (w, l) = (p.width() as usize, p.pixels().map(|p| 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64).collect::<Vec<_>>());
        let mean = l.iter().sum::<f64>() / l.len() as f64;
        let spread = (l.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / l.len() as f64).sqrt();
        let detail = l.chunks_exact(w).flat_map(|r| r.windows(2)).map(|x| (x[0] - x[1]).abs()).sum::<f64>() / l.len() as f64;
        // Very dark and very bright pictures lose.
        spread.min(60.0) * (detail + 1.0).ln() * (1.0 - ((mean - 115.0) / 140.0).powi(2)).max(0.05)
    };
    (2..all.len() * 2 / 3).max_by(|a, b| score(&all[*a]).total_cmp(&score(&all[*b]))).unwrap_or(0)
}
fn cover(w: &Wanted, jumps: bool, t: f64, dest: &Path, say: &(dyn Fn(Made) -> Result<()> + Sync)) -> Result<()> {
    let mut v = Video::open(&w.path, jumps)?;
    v.at(t, false)?;
    let width = v.width.min(COVER_WIDTH) & !1;
    let p = v.rgb(width.max(2), Video::other(width.max(2), v.width, v.height))?;
    save_jpeg(&p, dest, 90)?;
    say(Made::Cover)
}
/// Frames of one video, asked for one after another: the file stays open between them. Each question is a line, each answer
/// four bytes with its length and then a JPEG, or no bytes when there is none.
/// A frame as a decoder names it: its stream, the steps its times are in, and its time.
#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct Exact { pub stream: i32, pub time_base: (i64, i64), pub pts: i64 }
#[derive(Serialize, Deserialize, Default)]
pub struct Frame { pub at: f64, /** Else the nearest one before that stands by itself, which is far quicker to get */ pub exact: bool, /** As close as it comes in a moment */ #[serde(default)] pub near: bool, pub width: u32, /** This one and no other, with `width` for its longest side */ #[serde(default)] pub pts: Option<Exact>, /** Only this part: left, top, right and bottom, each from 0 to 1 */ #[serde(default)] pub part: Option<[f64; 4]> }
/// How long it looks for a near one, how close is close enough, and how far apart and how many of those it passed are kept.
const LOOK: Duration = Duration::from_millis(150);
const CLOSE: f64 = 0.3;
const APART: f64 = 0.5;
const KEPT: usize = 60;
/// A video that is looked around in. Going back means decoding a stretch again, so some pictures of it are kept on the way.
struct Around { v: Video, kept: VecDeque<(f64, RgbImage)> }
impl Around {
    /// Someone waits for these pictures, and one between two keyframes can need seconds of video decoded: worth a few cores.
    fn open(path: &Path) -> Result<Self> { Ok(Self { v: Video::with(path, true, std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4))?, kept: VecDeque::new() }) }
    fn keep(&mut self, w: u32, h: u32) -> Result<f64> {
        let t = self.v.time();
        if !self.kept.iter().any(|k| (k.0 - t).abs() < APART * 0.8) {
            let p = self.v.rgb(w, h)?;
            self.kept.push_back((t, p));
            if self.kept.len() > KEPT { self.kept.pop_front(); }
        }
        Ok(t)
    }
    fn nearest(&self, at: f64) -> Option<&(f64, RgbImage)> { self.kept.iter().min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs())) }
    fn near(&mut self, at: f64, w: u32, h: u32, look: Duration) -> Result<RgbImage> {
        if self.kept.front().is_some_and(|k| k.1.dimensions() != (w, h)) { self.kept.clear(); }
        if let Some(k) = self.nearest(at).filter(|k| (k.0 - at).abs() <= CLOSE) { return Ok(k.1.clone()); }
        let end = Instant::now() + look;
        // The first picture from where it starts, then on in steps.
        self.v.toward(at, Some(Duration::ZERO))?;
        let mut t = self.keep(w, h)?;
        while t < at {
            let left = end.saturating_duration_since(Instant::now());
            // Past the last picture there is nothing to come to.
            if left.is_zero() || self.v.toward(at.min(t + APART), Some(left)).is_err() { break; }
            t = self.keep(w, h)?;
        }
        if t >= at { return self.v.rgb(w, h); }
        Ok(self.nearest(at).context("no picture")?.1.clone())
    }
}
pub fn frames() -> Result<()> {
    let (mut lines, mut out) = (std::io::stdin().lock().lines(), std::io::stdout().lock());
    let Some(path) = lines.next() else { return Ok(()) };
    let path: PathBuf = serde_json::from_str(&path?)?;
    let mut v: Option<Around> = None;
    for l in lines {
        let q: Frame = serde_json::from_str(&l?)?;
        let jpeg = frame(&mut v, &path, &q).unwrap_or_default();
        out.write_all(&(jpeg.len() as u32).to_le_bytes())?;
        out.write_all(&jpeg)?;
        out.flush()?;
    }
    Ok(())
}
fn frame(open: &mut Option<Around>, path: &Path, q: &Frame) -> Result<Vec<u8>> {
    let v = match open { Some(v) => v, None => open.insert(Around::open(path)?) };
    if let Some(e) = &q.pts {
        v.v.exactly(e)?;
        let (w, h) = (v.v.width, v.v.height);
        let width = if w >= h { w.min(q.width) } else { (w as u64 * h.min(q.width) as u64 / h as u64) as u32 }.max(2) & !1;
        return jpeg(&v.v.rgb(width, Video::other(width, w, h))?, 85);
    }
    let (at, width) = (q.at.max(0.0), v.v.width.min(q.width).max(2) & !1);
    let height = Video::other(width, v.v.width, v.v.height);
    let p = if q.near && !q.exact { v.near(at, width, height, LOOK)? } else {
        if q.exact { v.v.toward(at, None)?; } else { v.v.at(at, true)?; }
        if let Some(b) = &q.part { return jpeg(&cut_out(&v.v.rgb(v.v.width & !1, v.v.height & !1)?, b, q.width), 85); }
        v.v.rgb(width, height)?
    };
    jpeg(&p, 72)
}
/// Cut from the whole picture before it is made smaller, so a small part is as sharp as the video has it.
fn cut_out(p: &RgbImage, [left, top, right, bottom]: &[f64; 4], most: u32) -> RgbImage {
    let at = |f: &f64, of: u32| ((f * of as f64).round() as u32).min(of);
    let (x, y) = (at(left, p.width()).min(p.width() - 1), at(top, p.height()).min(p.height() - 1));
    let (w, h) = (at(right, p.width()).max(x + 1) - x, at(bottom, p.height()).max(y + 1) - y);
    let cut = image::imageops::crop_imm(p, x, y, w, h).to_image();
    if w <= most { return cut }
    image::imageops::resize(&cut, most, (h as u64 * most as u64 / w as u64).max(1) as u32, image::imageops::FilterType::Triangle)
}
fn jpeg(img: &RgbImage, quality: u8) -> Result<Vec<u8>> {
    let mut buf = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality).encode_image(img)?;
    Ok(buf)
}
fn save_jpeg(img: &RgbImage, dest: &Path, quality: u8) -> Result<()> {
    let buf = jpeg(img, quality)?;
    let part = dest.with_extension("part");
    std::fs::write(&part, buf)?;
    Ok(std::fs::rename(part, dest)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::ffmpeg;

    /// The phash must come out the same as from ffmpeg's own pictures, or shared databases won't know the file.
    /// Also when the picture lies on its side.
    #[test]
    fn the_same_pictures_as_ffmpeg_also_when_turned() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("v.mp4");
        ffmpeg(&["-f", "lavfi", "-i", "testsrc2=s=1280x718:r=25:d=40,noise=alls=12:allf=t:all_seed=1", "-c:v", "libx264", "-preset", "veryfast", "-g", "120", "-bf", "3", "-pix_fmt", "yuv420p", f.to_str().unwrap()]);
        for turn in [0, 90, 180, 270] {
            let g = t.path().join(format!("{turn}.mp4"));
            ffmpeg(&["-display_rotation", &turn.to_string(), "-i", f.to_str().unwrap(), "-c", "copy", g.to_str().unwrap()]);
            let mut v = Video::open(&g, true).unwrap();
            assert_eq!((v.width, v.height), if turn % 180 == 0 { (1280, 718) } else { (718, 1280) });
            let h = Video::other(160, v.width, v.height);
            for at in phash::times(40.0).into_iter().step_by(if turn == 0 { 1 } else { 6 }) {
                let out = Command::new("ffmpeg").args(["-v", "error", "-ss", &at.to_string(), "-i"]).arg(&g).args(["-frames:v", "1", "-vf", "scale=160:-2", "-c:v", "bmp", "-f", "rawvideo", "-"]).output().unwrap().stdout;
                let want = image::load_from_memory_with_format(&out, image::ImageFormat::Bmp).unwrap().to_rgb8();
                v.at(at, false).unwrap();
                assert!(v.rgb(160, h).unwrap() == want, "turned {turn}, at {at}");
            }
            let a = about(&g).unwrap();
            assert_eq!((a.width as u32, a.height as u32, a.duration, a.video.as_str(), a.audio, a.container.as_str()), (v.width, v.height, Some(40.0), "h264", None, "mp4"));
        }
    }

    /// The quick one is the last that stands by itself, the exact one is the one asked for, and one file answers many times.
    #[test]
    fn frames_quick_and_exact() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("v.mp4");
        ffmpeg(&["-f", "lavfi", "-i", "testsrc2=s=640x360:r=10:d=20", "-c:v", "libx264", "-g", "50", "-sc_threshold", "0", "-pix_fmt", "yuv420p", f.to_str().unwrap()]);
        let mut open = None;
        let mut get = |at: f64, exact: bool| frame(&mut open, &f, &Frame { at, exact, width: 320, ..Frame::default() }).unwrap();
        assert_eq!(image::load_from_memory(&get(7.0, true)).unwrap().to_rgb8().dimensions(), (320, 180));
        assert!(get(7.0, false) == get(5.0, true) && get(7.0, true) != get(5.0, true) && get(7.0, true) == get(7.0, true));
        // A part is cut from the whole picture, and only made smaller when it is larger than was asked for.
        let mut some = |part: [f64; 4], width: u32| image::load_from_memory(&frame(&mut open, &f, &Frame { at: 7.0, exact: true, width, part: Some(part), ..Frame::default() }).unwrap()).unwrap().to_rgb8();
        let (whole, right) = (some([0.0, 0.0, 1.0, 1.0], 640), some([0.5, 0.25, 0.75, 0.75], 480));
        assert_eq!((whole.dimensions(), right.dimensions(), some([0.0, 0.0, 1.0, 0.5], 320).dimensions()), ((640, 360), (160, 180), (320, 90)));
        let off = |x: u32, y: u32| (0..3).map(|c| (right[(x, y)][c] as i32 - whole[(x + 320, y + 90)][c] as i32).abs()).max().unwrap();
        assert!((0..160).step_by(20).all(|x| off(x, 100) < 40), "it is another part");
        assert!(frame(&mut None, &t.path().join("none.mp4"), &Frame { at: 1.0, width: 320, ..Frame::default() }).is_err());
    }

    /// One certain picture is the same however it is come to: a keyframe, one right after it, and one that shows before the
    /// keyframe it is stored after, which needs the pictures before that.
    #[test]
    fn certain_frames_are_the_same_as_reading_on() {
        let t = tempfile::tempdir().unwrap();
        for (name, more) in [("closed", "scenecut=0"), ("open", "scenecut=0:open-gop=1")] {
            let f = t.path().join(format!("{name}.mp4"));
            ffmpeg(&["-f", "lavfi", "-i", "testsrc2=s=640x360:r=10:d=9", "-c:v", "libx264", "-g", "30", "-bf", "3", "-x264-params", more, "-pix_fmt", "yuv420p", "-video_track_timescale", "10240", f.to_str().unwrap()]);
            let (mut a, mut b) = (Around::open(&f).unwrap(), Video::open(&f, false).unwrap());
            let all: Vec<RgbImage> = (0..90).map(|i| { b.at(i as f64 / 10.0, false).unwrap(); b.rgb(320, 180).unwrap() }).collect();
            for i in (0..90).rev().chain([30, 31, 29, 60, 58, 0]) {
                a.v.exactly(&Exact { stream: 0, time_base: (1, 10240), pts: i as i64 * 1024 }).unwrap_or_else(|e| panic!("{name} {i}: {e:#}"));
                assert!(a.v.rgb(320, 180).unwrap() == all[i], "{name}, picture {i}");
            }
            assert!(a.v.exactly(&Exact { stream: 0, time_base: (1, 10240), pts: 30 * 1024 + 1 }).is_err());
        }
    }

    /// Going on from where it is ends at the same picture as jumping there, in any order. One that stopped halfway goes on.
    #[test]
    fn frames_near_and_onwards() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("v.mp4");
        ffmpeg(&["-f", "lavfi", "-i", "testsrc2=s=640x360:r=10:d=20", "-c:v", "libx264", "-g", "100", "-bf", "2", "-sc_threshold", "0", "-pix_fmt", "yuv420p", f.to_str().unwrap()]);
        let (mut a, mut b) = (Around::open(&f).unwrap(), Video::open(&f, true).unwrap());
        let mut there = |at: f64| { b.at(at, false).unwrap(); b.rgb(320, 180).unwrap() };
        for at in [3.0, 3.1, 3.1, 4.55, 9.9, 10.0, 12.3, 12.0, 2.0, 19.0] {
            a.v.toward(at, None).unwrap();
            assert!(a.v.rgb(320, 180).unwrap() == there(at), "at {at}");
        }
        // With no time at all it is the first picture of the stretch, and never one from further on than asked for.
        assert!(a.near(7.0, 320, 180, Duration::ZERO).unwrap() == there(0.0));
        let long = Duration::from_secs(60);
        assert!(a.near(7.0, 320, 180, long).unwrap() == there(7.0));
        // Going back finds those it passed, without decoding again.
        let was = a.v.time();
        for at in [6.4, 5.2, 3.3, 1.1] { a.near(at, 320, 180, Duration::ZERO).unwrap(); assert!((a.nearest(at).unwrap().0 - at).abs() <= CLOSE, "at {at}"); }
        assert_eq!(a.v.time(), was);
        // Past the end it is the last one it came to.
        a.near(30.0, 320, 180, long).unwrap();
        assert!(a.nearest(30.0).unwrap().0 > 19.0);
    }

    /// Reading from the start finds the same pictures as jumping, and past the end there is still one.
    #[test]
    fn files_that_cannot_jump() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("v.mkv");
        ffmpeg(&["-f", "lavfi", "-i", "testsrc2=s=320x180:r=10:d=12", "-c:v", "libx264", "-bf", "2", f.to_str().unwrap()]);
        let (mut a, mut b) = (Video::open(&f, true).unwrap(), Video::open(&f, false).unwrap());
        for at in phash::times(12.0) { a.at(at, false).unwrap(); b.at(at, false).unwrap(); assert!(a.rgb(160, 90).unwrap() == b.rgb(160, 90).unwrap(), "at {at}"); }
        b.at(99.0, false).unwrap();
        assert_eq!(b.rgb(160, 90).unwrap().dimensions(), (160, 90));
        // A length that is far too long makes jumping fail, so it falls back, without a preview.
        let w = Wanted { path: f, duration: 500.0, threads: 2, phash: true, sprites: Some(t.path().join("s.jpg")), preview: Some(t.path().join("p.mp4")), cover: Some(t.path().join("c.jpg")), moments: vec![] };
        let made = Mutex::new(vec![]);
        pictures(&w, &|m| { made.lock().unwrap().push(m); Ok(()) }).unwrap();
        assert!(t.path().join("s.jpg").exists() && t.path().join("c.jpg").exists() && !t.path().join("p.mp4").exists(), "{made:?}");
    }

    /// A picture and a few seconds of each moment; one past the end is taken from the end, and one that can't be made
    /// doesn't stop the others.
    #[test]
    fn moments_get_a_picture_and_a_clip() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("v.mp4");
        ffmpeg(&["-f", "lavfi", "-i", "testsrc2=s=320x180:r=10:d=12", "-c:v", "libx264", f.to_str().unwrap()]);
        let p = |n: &str| Some(t.path().join(n));
        let moments = vec![MomentWanted { at: 3.0, seconds: 6.0, picture: p("a.jpg"), clip: p("a.mp4") }, MomentWanted { at: 9.5, seconds: 20.0, picture: None, clip: p("end.mp4") }, MomentWanted { at: 50.0, seconds: 6.0, picture: p("b.jpg"), clip: None }, MomentWanted { at: 5.0, seconds: 6.0, picture: p("nowhere/c.jpg"), clip: None }];
        let w = Wanted { path: f, duration: 12.0, threads: 1, phash: false, sprites: None, preview: None, cover: None, moments };
        let made = Mutex::new(vec![]);
        assert!(pictures(&w, &|m| { made.lock().unwrap().push(m); Ok(()) }).is_err(), "the one it couldn't write");
        assert_eq!(*made.lock().unwrap(), vec![Made::Moment(0), Made::Moment(1), Made::Moment(2)]);
        assert_eq!(image::open(t.path().join("a.jpg")).unwrap().width(), 320);
        let clip = about(&t.path().join("a.mp4")).unwrap();
        assert!((clip.duration.unwrap() - 6.0).abs() < 0.3 && clip.width == 640, "{clip:?}");
        let end = about(&t.path().join("end.mp4")).unwrap().duration.unwrap();
        assert!((end - 2.5).abs() < 0.3, "it stops where the video does, not after {end} s");
        assert!(t.path().join("b.jpg").exists());
        // Told from the header alone, also when that comes last, as in the video itself.
        for (n, long) in [("a.mp4", clip.duration.unwrap()), ("end.mp4", end), ("v.mp4", 12.0)] { let s = clip_seconds(&t.path().join(n)).unwrap(); assert!((s - long).abs() < 0.05, "{n} {s}"); }
        for b in [&b""[..], b"text", &[0; 100], &[255; 100]] { std::fs::write(t.path().join("x.mp4"), b).unwrap(); assert_eq!(clip_seconds(&t.path().join("x.mp4")), None); }
    }

    #[test]
    fn a_cover_is_neither_black_nor_empty() {
        let plain = |c: u8| RgbImage::from_pixel(160, 90, image::Rgb([c; 3]));
        let mut all = vec![plain(0); 25];
        (all[3], all[5]) = (plain(255), plain(120));
        all[7] = RgbImage::from_fn(160, 90, |x, y| image::Rgb([(x * 3 % 200) as u8, (y * 2) as u8, 90]));
        assert_eq!(best(&all), 7);
    }
}
