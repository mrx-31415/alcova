//! Playing files a device can't play as they are. Only what it can't handle is converted: often
//! just the sound, or nothing but the container. The work happens in a helper process that was
//! started in advance, so pressing play doesn't wait for one, and a bad file can't hurt the server.
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::ffi::{CString, c_char, c_int};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};
use utoipa::ToSchema;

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

/// What a device can play beyond H.264 and AAC, which everything can.
#[derive(Deserialize, ToSchema, Debug)]
#[serde(default, deny_unknown_fields)]
#[schema(example = json!({"hevc": true, "ac3": false}))]
pub struct Can {
    /// H.265 video
    pub hevc: bool,
    /// Dolby Digital sound
    pub ac3: bool,
    /// The most lines of picture it wants; 0 for as many as there are
    pub height: i32,
    /// False if playing the file itself failed and it should come in pieces instead
    pub direct: bool,
}
impl Default for Can { fn default() -> Self { Self { hevc: false, ac3: false, height: 0, direct: true } } }

#[derive(Serialize, ToSchema, Debug, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum How {
    /// The file as it is
    Direct,
    /// Only another container
    Repack,
    /// Only the sound is converted
    Audio,
    /// The picture is converted
    Convert,
}
#[derive(Clone, Debug)]
pub struct Plan { pub how: How, pub copy_video: bool, pub copy_audio: bool, pub height: i32, pub mime: String }

/// The least work that makes this file playable.
pub fn plan(file: &str, video: &str, audio: Option<&str>, picture: i64, can: &Can) -> Plan {
    let mp4 = Path::new(file).extension().is_some_and(|e| ["mp4", "m4v", "mov"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    let shrink = can.height > 0 && picture > can.height as i64;
    let v = !shrink && (video == "h264" || video == "hevc" && can.hevc);
    let plain = matches!(audio, None | Some("aac" | "mp3"));
    let a = plain || matches!(audio, Some("ac3" | "eac3")) && can.ac3;
    let how = match (v, a) { (true, true) if mp4 && can.direct => How::Direct, (true, true) => How::Repack, (true, false) => How::Audio, _ => How::Convert };
    let copy_audio = audio == Some("aac") || a && !plain;
    let vc = if !v || video == "h264" { "avc1.640033" } else { "hvc1.1.6.L153.B0" };
    let mime = if audio.is_none() { format!("video/mp4; codecs=\"{vc}\"") } else { format!("video/mp4; codecs=\"{vc},{}\"", if copy_audio && audio != Some("aac") { "ac-3" } else { "mp4a.40.2" }) };
    Plan { how, copy_video: v, copy_audio, height: if shrink { can.height } else { 0 }, mime }
}

pub async fn start(helpers: &Helpers, path: PathBuf, plan: &Plan, at: f64) -> Result<Child> {
    let j = Job { path, start: if at.is_finite() { at.max(0.0) } else { 0.0 }, copy_video: plan.copy_video, copy_audio: plan.copy_audio, height: plan.height, threads: threads(), x264: x264() };
    let c = helpers.start(&j).await;
    helpers.refill();
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn converts_only_what_is_needed() {
        let how = |f: &str, v: &str, a: Option<&str>, can: Can| { let p = plan(f, v, a, 1080, &can); (p.how, p.copy_video, p.copy_audio) };
        let hevc = || Can { hevc: true, ..Default::default() };
        assert_eq!(how("a.mp4", "h264", Some("aac"), Can::default()).0, How::Direct);
        assert_eq!(how("a.MP4", "h264", None, Can::default()).0, How::Direct);
        assert_eq!(how("a.mp4", "h264", Some("aac"), Can { direct: false, ..Default::default() }), (How::Repack, true, true));
        assert_eq!(how("a.mkv", "h264", Some("aac"), Can::default()), (How::Repack, true, true));
        assert_eq!(how("a.mkv", "hevc", Some("ac3"), hevc()), (How::Audio, true, false));
        assert_eq!(how("a.mp4", "hevc", Some("aac"), hevc()).0, How::Direct);
        assert_eq!(how("a.mp4", "hevc", Some("aac"), Can::default()), (How::Convert, false, true));
        assert_eq!(how("a.mp4", "wmv3", Some("wmav2"), hevc()), (How::Convert, false, false));
        assert_eq!(how("a.mp4", "h264", Some("aac"), Can { height: 720, ..Default::default() }).0, How::Convert);
    }
}
