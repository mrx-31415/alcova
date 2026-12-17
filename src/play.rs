//! Playing files a device can't play as they are. Only what it can't handle is converted: often
//! just the sound, or nothing but the container. The work happens in a helper process that was
//! started in advance, so pressing play doesn't wait for one, and a bad file can't hurt the server.
use crate::{App, media};
use anyhow::{Context, Result, anyhow};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::ffi::{CString, c_char, c_int};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};

unsafe extern "C" {
    fn stream_run(path: *const c_char, start: f64, copy_video: c_int, copy_audio: c_int, height: c_int, threads: c_int, x264: *const c_char, fd: c_int) -> c_int;
}

#[derive(Serialize, Deserialize)]
pub struct Job {
    pub path: PathBuf,
    #[serde(default)]
    pub start: f64,
    pub copy_video: bool,
    pub copy_audio: bool,
    /// Shrink to this height; 0 keeps the size.
    #[serde(default)]
    pub height: i32,
    #[serde(default = "threads")]
    pub threads: i32,
    #[serde(default = "x264")]
    pub x264: String,
}
pub fn threads() -> i32 { 4 }
/// Less looking ahead than usual: the first picture comes sooner, for slightly larger video.
pub fn x264() -> String { "rc-lookahead=10:sync-lookahead=0:bframes=2:scenecut=0".into() }

/// The helper: waits for one job on stdin and writes the video to stdout.
pub fn helper() -> Result<()> {
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line)? == 0 { return Ok(()); }
    let j: Job = serde_json::from_str(&line)?;
    use std::os::unix::ffi::OsStrExt;
    let (path, x264) = (CString::new(j.path.as_os_str().as_bytes())?, CString::new(j.x264)?);
    let r = unsafe { stream_run(path.as_ptr(), j.start, j.copy_video as c_int, j.copy_audio as c_int, j.height, j.threads, x264.as_ptr(), 1) };
    // Done in the middle of a write is normal: the person stopped watching or jumped elsewhere.
    if r < 0 && r != -32 { anyhow::bail!("couldn't play the file (libav error {r})"); }
    Ok(())
}

#[derive(Default)]
pub struct Helpers(Mutex<Vec<Child>>);
impl Helpers {
    fn spawn() -> Result<Child> {
        Command::new(std::env::current_exe()?).arg("play").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).kill_on_drop(true).spawn().context("starting a playback helper")
    }
    /// Keeps a few waiting. They use next to nothing until they get a file.
    pub fn refill(&self) {
        let mut l = self.0.lock().unwrap();
        while l.len() < 3 {
            match Self::spawn() { Ok(c) => l.push(c), Err(e) => { tracing::error!("{e:#}"); return; } }
        }
    }
    pub async fn start(&self, j: &Job) -> Result<Child> {
        loop {
            let ready = self.0.lock().unwrap().pop();
            let fresh = ready.is_none();
            let mut c = match ready { Some(c) => c, None => Self::spawn()? };
            let line = serde_json::to_string(j)? + "\n";
            let sent = c.stdin.take().context("no stdin")?.write_all(line.as_bytes()).await;
            // One that died while waiting is simply replaced.
            if sent.is_ok() || fresh { sent?; return Ok(c); }
        }
    }
}

/// What a device says it can play, beyond H.264 and AAC, which everything can.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Can { pub hevc: bool, pub ac3: bool, pub height: i32 }

/// The least work that makes this file playable.
pub fn plan(file: &str, video: &str, audio: Option<&str>, picture: i64, can: &Can) -> Value {
    let mp4 = Path::new(file).extension().is_some_and(|e| ["mp4", "m4v", "mov"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    let shrink = can.height > 0 && picture > can.height as i64;
    let v = !shrink && (video == "h264" || video == "hevc" && can.hevc);
    let plain = matches!(audio, None | Some("aac" | "mp3"));
    let a = plain || matches!(audio, Some("ac3" | "eac3")) && can.ac3;
    let how = match (v, a) { (true, true) if mp4 => "direct", (true, true) => "repack", (true, false) => "audio", _ => "convert" };
    let copy_audio = audio == Some("aac") || a && !plain;
    let vc = if !v || video == "h264" { "avc1.640033" } else { "hvc1.1.6.L153.B0" };
    let mime = if audio.is_none() { format!("video/mp4; codecs=\"{vc}\"") } else { format!("video/mp4; codecs=\"{vc},{}\"", if copy_audio && audio != Some("aac") { "ac-3" } else { "mp4a.40.2" }) };
    json!({"how": how, "copy_video": v, "copy_audio": copy_audio, "mime": mime})
}
pub fn plan_for(app: &App, scene: i64, can: &Can) -> Result<Option<Value>> {
    let f = app.db.read(|c| Ok(c.prepare_cached("SELECT f.name,f.video_codec,f.audio_codec,f.height,f.duration FROM scenes s JOIN files f ON f.id=s.file_id WHERE s.id=?1")?
        .query_row([scene], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<i64>>(3)?, r.get::<_, Option<f64>>(4)?))).optional()?))?;
    let Some((name, v, a, h, d)) = f else { return Ok(None) };
    let mut p = plan(&name, v.as_deref().unwrap_or(""), a.as_deref(), h.unwrap_or(0), can);
    p["duration"] = json!(d);
    Ok(Some(p))
}

#[derive(Deserialize)]
pub struct From { #[serde(default)] pub start: f64, pub copy_video: bool, pub copy_audio: bool, #[serde(default)] pub height: i32 }
pub async fn start(app: &App, scene: i64, f: &From, path: PathBuf) -> Result<Child> {
    let j = Job { path, start: f.start.max(0.0), copy_video: f.copy_video, copy_audio: f.copy_audio, height: f.height, threads: threads(), x264: x264() };
    let c = app.helpers.start(&j).await.map_err(|e| anyhow!("scene {scene}: {e:#}"));
    app.helpers.refill();
    c
}
pub fn file(app: &App, scene: i64) -> Result<Option<PathBuf>> { media::file_path(app, scene) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn converts_only_what_is_needed() {
        let how = |f: &str, v: &str, a: Option<&str>, can: Can| { let p = plan(f, v, a, 1080, &can); (p["how"].as_str().unwrap().to_string(), p["copy_video"] == true, p["copy_audio"] == true) };
        let hevc = || Can { hevc: true, ..Default::default() };
        assert_eq!(how("a.mp4", "h264", Some("aac"), Can::default()).0, "direct");
        assert_eq!(how("a.MP4", "h264", None, Can::default()).0, "direct");
        assert_eq!(how("a.mkv", "h264", Some("aac"), Can::default()), ("repack".into(), true, true));
        assert_eq!(how("a.mkv", "hevc", Some("ac3"), hevc()), ("audio".into(), true, false));
        assert_eq!(how("a.mp4", "hevc", Some("aac"), hevc()).0, "direct");
        assert_eq!(how("a.mp4", "hevc", Some("aac"), Can::default()), ("convert".into(), false, true));
        assert_eq!(how("a.mp4", "wmv3", Some("wmav2"), hevc()), ("convert".into(), false, false));
        assert_eq!(how("a.mp4", "h264", Some("aac"), Can { height: 720, ..Default::default() }).0, "convert");
    }
}
