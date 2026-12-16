//! One pass over a video for everything we make from it: the phash, the timeline sprites and the
//! hover preview. Opening the file once per core and sharing seeks is what makes this fast.
use crate::{media, phash};
use anyhow::{Context, Result, anyhow, bail, ensure};
use image::RgbImage;
use std::ffi::{CString, c_char, c_int};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, mpsc};

pub const SPRITES: usize = 81;
const CLIPS: usize = 12;
const CLIP_SECONDS: f64 = 0.75;
const PREVIEW_WIDTH: u32 = 640;

#[repr(C)]
struct Raw { _p: [u8; 0] }
unsafe extern "C" {
    fn video_open(path: *const c_char, out: *mut *mut Raw, w: *mut c_int, h: *mut c_int, rotated: *mut c_int) -> c_int;
    fn video_close(v: *mut Raw);
    fn video_at(v: *mut Raw, us: i64, keyframes_only: c_int) -> c_int;
    fn video_next(v: *mut Raw, keyframes_only: c_int) -> c_int;
    fn video_time(v: *mut Raw) -> f64;
    fn video_fps(v: *mut Raw) -> f64;
    fn video_colorspace(v: *mut Raw) -> c_int;
    fn video_scale(v: *mut Raw, yuv: c_int, w: c_int, h: c_int, out: *mut u8) -> c_int;
    fn video_error(code: c_int, buf: *mut c_char, n: usize);
}

struct Video { raw: *mut Raw, width: u32, height: u32 }
fn check(code: c_int) -> Result<()> {
    if code >= 0 { return Ok(()); }
    let mut buf = [0u8; 128];
    unsafe { video_error(code, buf.as_mut_ptr().cast(), buf.len()) };
    bail!("{}", String::from_utf8_lossy(buf.split(|b| *b == 0).next().unwrap_or(&[])))
}
impl Video {
    fn open(path: &Path) -> Result<Self> {
        let p = CString::new(path.as_os_str().as_bytes())?;
        let (mut raw, mut w, mut h, mut rotated) = (std::ptr::null_mut(), 0, 0, 0);
        check(unsafe { video_open(p.as_ptr(), &mut raw, &mut w, &mut h, &mut rotated) }).context("opening the video")?;
        let v = Self { raw, width: w as u32, height: h as u32 };
        // ffmpeg turns these upright by itself, so leave them to it.
        ensure!(rotated == 0, "the video is rotated");
        ensure!(w > 0 && h > 0, "the video has no size");
        Ok(v)
    }
    fn at(&mut self, t: f64, keyframe: bool) -> Result<()> { check(unsafe { video_at(self.raw, (t * 1e6) as i64, keyframe as c_int) }).with_context(|| format!("picture at {t:.1} s")) }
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

struct Clip { frames: Vec<u8>, height: u32, fps: f64, colorspace: c_int }

/// Continues from the picture just decoded and collects the clip at a constant frame rate.
fn clip(v: &mut Video) -> Result<Clip> {
    let fps = match unsafe { video_fps(v.raw) } { f if f.is_finite() && f >= 1.0 => if f > 31.0 { if f / 2.0 <= 31.0 { f / 2.0 } else { 30.0 } } else { f }, _ => 30.0 };
    let height = Video::other(PREVIEW_WIDTH, v.width, v.height);
    let (size, count) = ((PREVIEW_WIDTH * height * 3 / 2) as usize, (CLIP_SECONDS * fps).round().max(1.0) as usize);
    let colorspace = unsafe { video_colorspace(v.raw) };
    let mut frames = vec![0; size * count];
    let start = unsafe { video_time(v.raw) };
    let mut shown = 0;
    while shown < count {
        let due = (((unsafe { video_time(v.raw) } - start) * fps + 0.5).floor().max(0.0) as usize + 1).min(count);
        if due > shown {
            check(unsafe { video_scale(v.raw, 1, PREVIEW_WIDTH as c_int, height as c_int, frames[(due - 1) * size..].as_mut_ptr()) })?;
            // Where the source skipped a beat, hold the new picture.
            for i in shown..due - 1 { frames.copy_within((due - 1) * size..due * size, i * size); }
            shown = due;
        }
        if shown < count && unsafe { video_next(v.raw, 0) } < 0 {
            for i in shown..count { frames.copy_within((shown - 1) * size..shown * size, i * size); }
            shown = count;
        }
    }
    Ok(Clip { frames, height, fps, colorspace })
}

/// Encodes the clips in order, as they become available.
fn encode(clips: mpsc::Receiver<(usize, Clip)>, dest: &Path) -> Result<()> {
    let tmp = dest.with_extension("tmp");
    let (mut waiting, mut next, mut child) = (std::collections::HashMap::new(), 0, None);
    for (i, c) in clips {
        waiting.insert(i, c);
        while let Some(c) = waiting.remove(&next) {
            if child.is_none() {
                let mut cmd = Command::new("ffmpeg");
                cmd.args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "yuv420p", "-s", &format!("{PREVIEW_WIDTH}x{}", c.height), "-r", &c.fps.to_string(), "-i", "-", "-c:v", "libx264", "-preset", "fast", "-crf", "21"]);
                if c.colorspace == 1 { cmd.args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"]); }
                child = Some(cmd.args(["-movflags", "+faststart", "-f", "mp4"]).arg(&tmp).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().context("starting ffmpeg")?);
            }
            child.as_mut().unwrap().stdin.as_mut().unwrap().write_all(&c.frames)?;
            next += 1;
        }
    }
    let mut child = child.ok_or_else(|| anyhow!("no clips"))?;
    drop(child.stdin.take());
    ensure!(child.wait()?.success() && next == CLIPS, "encoding the preview failed");
    std::fs::rename(tmp, dest)?;
    Ok(())
}

/// Prints `phash <hex>`, `sprite` and `preview` as each is finished.
pub fn run(file: &Path, duration: f64, hash: &str, data: &Path, threads: usize) -> Result<()> {
    ensure!(duration >= 20.0, "too short for shared seeks");
    let (sprites, previews) = (data.join("sprites"), data.join("previews"));
    std::fs::create_dir_all(&sprites)?;
    std::fs::create_dir_all(&previews)?;
    let say = |s: String| -> Result<()> { let mut o = std::io::stdout().lock(); writeln!(o, "{s}")?; Ok(o.flush()?) };
    let times = phash::times(duration);
    let next = AtomicUsize::new(0);
    let failed: Mutex<Option<anyhow::Error>> = Mutex::new(None);
    let sheets: Mutex<(Vec<Option<RgbImage>>, Vec<Option<RgbImage>>)> = Mutex::new((vec![None; phash::FRAMES], vec![None; SPRITES]));
    let (tx, rx) = mpsc::channel();
    let done = |v: &[Option<RgbImage>]| v.iter().all(Option::is_some);

    std::thread::scope(|s| -> Result<()> {
        let encoder = s.spawn(|| -> Result<()> { encode(rx, &previews.join(format!("{hash}.mp4")))?; say("preview".into()) });
        for _ in 0..threads {
            let (tx, next, failed, sheets, times, say, sprites) = (tx.clone(), &next, &failed, &sheets, &times, &say, &sprites);
            s.spawn(move || {
                let work = || -> Result<()> {
                    let mut v = Video::open(file)?;
                    loop {
                        // First the exact pictures for the phash, every other one opening a preview clip...
                        let i = next.fetch_add(1, Relaxed);
                        if i >= phash::FRAMES + SPRITES || failed.lock().unwrap().is_some() { return Ok(()); }
                        if i < phash::FRAMES {
                            v.at(times[i], false)?;
                            let picture = v.rgb(160, Video::other(160, v.width, v.height))?;
                            let ready = { let mut s = sheets.lock().unwrap(); s.0[i] = Some(picture); done(&s.0).then(|| s.0.iter().flatten().cloned().collect::<Vec<_>>()) };
                            if let Some(all) = ready { say(format!("phash {:016x}", phash::hash(&phash::sheet(&all, 5))))?; }
                            if i % 2 == 0 && i / 2 < CLIPS { let _ = tx.send((i / 2, clip(&mut v)?)); }
                            continue;
                        }
                        // ...then keyframes for the sprites.
                        let i = i - phash::FRAMES;
                        v.at(i as f64 * duration / SPRITES as f64, true)?;
                        let (w, h) = if v.height > v.width { (Video::other(160, v.height, v.width), 160) } else { (160, Video::other(160, v.width, v.height)) };
                        let picture = v.rgb(w, h)?;
                        let ready = { let mut s = sheets.lock().unwrap(); s.1[i] = Some(picture); done(&s.1).then(|| s.1.iter().flatten().cloned().collect::<Vec<_>>()) };
                        if let Some(all) = ready { media::write_sprite(sprites, hash, duration, &all)?; say("sprite".into())?; }
                    }
                };
                if let Err(e) = work() { failed.lock().unwrap().get_or_insert(e); }
            });
        }
        drop(tx);
        let encoded = encoder.join().map_err(|_| anyhow!("the encoder thread panicked"))?;
        match failed.lock().unwrap().take() { Some(e) => Err(e), None => encoded }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phash must come out the same as from ffmpeg's own pictures, or nothing will match it.
    #[test]
    fn one_pass_gives_the_same_pictures_as_ffmpeg() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("v.mp4");
        let ok = Command::new("ffmpeg").args(["-v", "error", "-f", "lavfi", "-i", "testsrc2=s=1280x718:r=25:d=40,noise=alls=12:allf=t:all_seed=1", "-c:v", "libx264", "-preset", "veryfast", "-g", "120", "-bf", "3", "-pix_fmt", "yuv420p"]).arg(&f).status().unwrap().success();
        assert!(ok);
        let mut v = Video::open(&f).unwrap();
        let h = Video::other(160, 1280, 718);
        for t in phash::times(40.0) {
            let out = Command::new("ffmpeg").args(["-v", "error", "-ss", &t.to_string(), "-i"]).arg(&f).args(["-frames:v", "1", "-vf", "scale=160:-2", "-c:v", "bmp", "-f", "rawvideo", "-"]).output().unwrap().stdout;
            let want = image::load_from_memory_with_format(&out, image::ImageFormat::Bmp).unwrap().to_rgb8();
            v.at(t, false).unwrap();
            assert!(v.rgb(160, h).unwrap() == want, "at {t}");
        }
        // Another size from the same reader, as portrait sprites need.
        assert_eq!(v.rgb(90, 50).unwrap().dimensions(), (90, 50));
        run(&f, 40.0, "0123", t.path(), 3).unwrap();
        assert_eq!(image::open(t.path().join("sprites/0123.jpg")).unwrap().width(), 9 * 160);
        let len = Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(t.path().join("previews/0123.mp4")).output().unwrap().stdout;
        let len: f64 = String::from_utf8(len).unwrap().trim().parse().unwrap();
        assert!((len - 9.0).abs() < 0.5, "{len}");
    }
}
