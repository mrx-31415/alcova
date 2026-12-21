//! Supervises a plugin's worker: a separate program the server starts and watches, talking JSON lines on stdin
//! and stdout. One job at a time. Everything the worker says is checked; proposed moments are only proposals.
use serde::Deserialize;
use serde_json::json;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PROTOCOL: u32 = 1;

#[derive(Clone, Debug)]
pub struct Limits {
    /// From starting the program to its `ready`.
    pub ready: Duration,
    /// Silence during a job before it counts as hung.
    pub idle: Duration,
    /// The longest a job may take.
    pub deadline: Duration,
    /// After a cancel, how long the worker has to say `cancelled` before it is killed.
    pub grace: Duration,
    pub max_line: usize,
    pub max_messages: usize,
    pub max_proposals: usize,
    pub max_label: usize,
    pub stderr_lines: usize,
    pub stderr_line: usize,
    /// Starts allowed within `window`; past that the worker is left off until the window has passed.
    pub starts: usize,
    pub window: Duration,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { ready: Duration::from_secs(5), idle: Duration::from_secs(10), deadline: Duration::from_secs(600), grace: Duration::from_secs(2),
            max_line: 256 << 10, max_messages: 10_000, max_proposals: 1000, max_label: 40, stderr_lines: 50, stderr_line: 300,
            starts: 4, window: Duration::from_secs(60) }
    }
}

/// What a job gets: the clip it is about and its length as the server measured it, and the plugin's settings.
#[derive(Clone, Debug)]
pub struct Job { pub clip: PathBuf, pub duration: f64, pub settings: serde_json::Value }

#[derive(Clone, Debug, PartialEq)]
pub struct Proposal { pub start: f64, pub end: Option<f64>, pub label: String }

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Done { proposals: Vec<Proposal>, refused: Vec<String> },
    /// The worker said it failed, or broke a rule and was stopped.
    Failed(String),
    Cancelled,
    TimedOut(String),
    /// The worker couldn't be started, or started too often lately.
    Unavailable(String),
}

#[derive(Clone, Debug)]
pub struct Outcome { pub job: String, pub status: Status, pub progress: Vec<f64>, pub took: Duration }

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum Message {
    Ready { protocol: u32 },
    Progress { job: String, done: f64 },
    Result { job: String, proposals: Vec<RawProposal> },
    Error { job: String, message: String },
    Cancelled { job: String },
}

#[derive(Deserialize)]
struct RawProposal { start: f64, end: Option<f64>, label: String }

enum Event { Line(String), TooLong, Closed }

#[derive(Default)]
pub struct Stderr { pub lines: VecDeque<String>, pub seen: u64 }

struct Worker { child: Child, stdin: ChildStdin, rx: Receiver<Event> }

pub struct Supervisor {
    program: PathBuf,
    args: Vec<String>,
    dir: PathBuf,
    pub limits: Limits,
    worker: Option<Worker>,
    next: u64,
    /// Jobs that are over, so their late lines are told apart from lines about jobs that never were.
    ended: VecDeque<String>,
    started: VecDeque<Instant>,
    /// What happened besides the outcomes: late and repeated answers, restarts, kills. Bounded like stderr.
    pub log: VecDeque<String>,
    pub stderr: Arc<Mutex<Stderr>>,
    pub starts: usize,
}

fn cut(s: &str, n: usize) -> String { s.chars().take(n).collect() }

/// Reads bytes into lines, never keeping more than `max` bytes of one line: a longer one comes cut, marked too long.
fn lines(mut from: impl Read, max: usize, mut each: impl FnMut(Vec<u8>, bool) -> bool) {
    let (mut buf, mut cur, mut over) = ([0u8; 8192], Vec::new(), false);
    while let Ok(n) = from.read(&mut buf) {
        if n == 0 { break }
        for &b in &buf[..n] {
            if b == b'\n' {
                let line = std::mem::take(&mut cur);
                if !each(line, std::mem::take(&mut over)) { return }
            } else if cur.len() < max { cur.push(b) } else { over = true }
        }
    }
}

impl Supervisor {
    /// `dir` is the worker's own folder, and where it starts. It gets no environment and no arguments but `args`.
    pub fn new(program: &Path, args: &[&str], dir: &Path, limits: Limits) -> Supervisor {
        Supervisor { program: program.into(), args: args.iter().map(|a| a.to_string()).collect(), dir: dir.into(), limits, worker: None, next: 1,
            ended: VecDeque::new(), started: VecDeque::new(), log: VecDeque::new(), stderr: Default::default(), starts: 0 }
    }

    fn note(&mut self, s: String) { if self.log.len() >= 200 { self.log.pop_front(); } self.log.push_back(s) }

    pub fn pid(&self) -> Option<u32> { self.worker.as_ref().map(|w| w.child.id()) }

    /// Stops the worker and everything it started.
    pub fn kill(&mut self, why: &str) {
        let Some(mut w) = self.worker.take() else { return };
        #[cfg(unix)]
        unsafe { libc::killpg(w.child.id() as i32, libc::SIGKILL); }
        let _ = w.child.kill();
        let status = w.child.wait();
        self.note(format!("stopped the worker ({why}): {status:?}"));
    }

    fn spawn(&mut self) -> Result<(), String> {
        let now = Instant::now();
        while self.started.front().is_some_and(|t| now.duration_since(*t) > self.limits.window) { self.started.pop_front(); }
        if self.started.len() >= self.limits.starts { return Err(format!("started {} times in {:?}; left off for now", self.started.len(), self.limits.window)) }
        self.started.push_back(now);
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args).env_clear().current_dir(&self.dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // Its own process group, so a kill reaches whatever it started too.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        let mut child = cmd.spawn().map_err(|e| format!("can't start the worker: {e}"))?;
        self.starts += 1;
        let (stdin, out, err) = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let (tx, rx) = channel();
        let max = self.limits.max_line;
        std::thread::spawn(move || {
            lines(out, max, |l, over| if over { let _ = tx.send(Event::TooLong); false } else { tx.send(Event::Line(String::from_utf8_lossy(&l).into_owned())).is_ok() });
            let _ = tx.send(Event::Closed);
        });
        let (keep, width, stderr) = (self.limits.stderr_lines, self.limits.stderr_line, self.stderr.clone());
        std::thread::spawn(move || lines(err, width * 4, |l, _| {
            let mut s = stderr.lock().unwrap();
            s.seen += 1;
            if s.lines.len() >= keep { s.lines.pop_front(); }
            s.lines.push_back(cut(&String::from_utf8_lossy(&l), width));
            true
        }));
        self.worker = Some(Worker { child, stdin, rx });
        let ready = match self.worker.as_ref().unwrap().rx.recv_timeout(self.limits.ready) {
            Ok(Event::Line(l)) => match serde_json::from_str::<Message>(&l) {
                Ok(Message::Ready { protocol: PROTOCOL }) => Ok(()),
                Ok(Message::Ready { protocol }) => Err(format!("the worker speaks protocol {protocol}, not {PROTOCOL}")),
                _ => Err("the worker didn't start with ready".to_string()),
            },
            Ok(_) | Err(RecvTimeoutError::Disconnected) => Err("the worker stopped before it was ready".into()),
            Err(RecvTimeoutError::Timeout) => Err("the worker wasn't ready in time".into()),
        };
        if let Err(e) = &ready { self.kill(e) }
        ready
    }

    fn alive(&mut self) -> bool {
        let Some(w) = self.worker.as_mut() else { return false };
        match w.child.try_wait() {
            Ok(None) => true,
            other => { let s = format!("the worker had stopped: {other:?}"); self.worker = None; self.note(s); false }
        }
    }

    fn send(&mut self, v: serde_json::Value) -> bool {
        let Some(w) = self.worker.as_mut() else { return false };
        writeln!(w.stdin, "{v}").and_then(|_| w.stdin.flush()).is_ok()
    }

    fn end(&mut self, job: &str) { if self.ended.len() >= 1000 { self.ended.pop_front(); } self.ended.push_back(job.to_string()) }

    /// Runs one job. `progress` hears each step and returns false to cancel.
    pub fn run(&mut self, job: &Job, progress: &mut dyn FnMut(f64) -> bool) -> Outcome {
        let began = Instant::now();
        let id = format!("job-{}", self.next);
        self.next += 1;
        let mut seen = vec![];
        let status = self.work(&id, job, &mut seen, progress);
        self.end(&id);
        Outcome { job: id, status, progress: seen, took: began.elapsed() }
    }

    fn work(&mut self, id: &str, job: &Job, seen: &mut Vec<f64>, progress: &mut dyn FnMut(f64) -> bool) -> Status {
        if !self.alive() { if let Err(e) = self.spawn() { return Status::Unavailable(e) } }
        // The worker starts in its own folder: a path relative to the server's would point elsewhere.
        let clip = std::path::absolute(&job.clip).unwrap_or_else(|_| job.clip.clone());
        if !self.send(json!({"type": "start", "job": id, "input": {"clip": clip, "duration": job.duration}, "settings": job.settings})) {
            self.kill("it stopped reading");
            return Status::Failed("the worker stopped".into());
        }
        let l = self.limits.clone();
        let began = Instant::now();
        let mut heard = Instant::now();
        let mut messages = 0;
        // Set once a cancel is sent: why, and until when the worker may answer.
        let mut cancelling: Option<(Status, Instant)> = None;
        loop {
            let wait_until = match &cancelling { Some((_, until)) => *until, None => (heard + l.idle).min(began + l.deadline) };
            let event = self.worker.as_ref().unwrap().rx.recv_timeout(wait_until.saturating_duration_since(Instant::now()));
            let broke = |s: &mut Self, why: String| { s.kill(&why); Status::Failed(format!("the worker broke the rules: {why}")) };
            match event {
                Err(RecvTimeoutError::Timeout) => match cancelling.take() {
                    Some((why, _)) => { self.kill("it didn't stop when cancelled"); return why }
                    None => {
                        let why = if Instant::now() >= began + l.deadline { "took too long" } else { "stopped answering" };
                        self.send(json!({"type": "cancel", "job": id}));
                        cancelling = Some((Status::TimedOut(why.into()), Instant::now() + l.grace));
                    }
                },
                Err(RecvTimeoutError::Disconnected) | Ok(Event::Closed) => {
                    self.kill("it closed its output");
                    return match cancelling { Some((why, _)) => why, None => Status::Failed("the worker stopped".into()) };
                }
                Ok(Event::TooLong) => return broke(self, format!("a line longer than {} bytes", l.max_line)),
                Ok(Event::Line(line)) => {
                    heard = Instant::now();
                    messages += 1;
                    if messages > l.max_messages { return broke(self, format!("more than {} messages in one job", l.max_messages)) }
                    let Ok(msg) = serde_json::from_str::<Message>(&line) else { return broke(self, format!("not a message: {}", cut(&line, 80))) };
                    let about = match &msg {
                        Message::Ready { .. } => return broke(self, "ready again in the middle of a job".into()),
                        Message::Progress { job, .. } | Message::Result { job, .. } | Message::Error { job, .. } | Message::Cancelled { job } => job.clone(),
                    };
                    if about != id {
                        if self.ended.contains(&about) { self.note(format!("ignored a late line about {about}, which was over")); continue }
                        return broke(self, format!("a line about {}, a job it wasn't given", cut(&about, 40)));
                    }
                    match msg {
                        Message::Progress { done, .. } => {
                            if cancelling.is_some() { continue }
                            if !(0.0..=1.0).contains(&done) || seen.last().is_some_and(|&p| done < p) { return broke(self, format!("progress {done}")) }
                            seen.push(done);
                            if !progress(done) {
                                self.send(json!({"type": "cancel", "job": id}));
                                cancelling = Some((Status::Cancelled, Instant::now() + l.grace));
                            }
                        }
                        Message::Result { proposals, .. } => {
                            if cancelling.is_some() { self.note(format!("ignored a result for {id} after it was cancelled")); continue }
                            return self.check(proposals, job.duration);
                        }
                        Message::Error { message, .. } => {
                            if let Some((why, _)) = cancelling { return why }
                            return Status::Failed(cut(&message, 200));
                        }
                        Message::Cancelled { .. } => match cancelling {
                            Some((why, _)) => return why,
                            None => return broke(self, "cancelled a job nobody cancelled".into()),
                        },
                        Message::Ready { .. } => unreachable!(),
                    }
                }
            }
        }
    }

    /// Times are proposals: each is checked against the clip's length as the server measured it.
    fn check(&mut self, raw: Vec<RawProposal>, duration: f64) -> Status {
        if raw.len() > self.limits.max_proposals { return Status::Failed(format!("{} proposals, more than {}", raw.len(), self.limits.max_proposals)) }
        let (mut proposals, mut refused) = (Vec::<Proposal>::new(), vec![]);
        for p in raw {
            let why = if !(p.start.is_finite() && (0.0..=duration).contains(&p.start)) { Some("starts outside the video") }
                else if p.end.is_some_and(|e| !(e.is_finite() && e > p.start)) { Some("ends before it starts") }
                else if p.end.is_some_and(|e| e > duration) { Some("ends after the video") }
                else if p.label.is_empty() || p.label.chars().count() > self.limits.max_label { Some("label is empty or too long") }
                else if p.label.chars().any(char::is_control) { Some("label has control characters") }
                else { None };
            match why {
                Some(w) => refused.push(format!("{}: {w}", cut(&p.label, 40))),
                None => {
                    let p = Proposal { start: p.start, end: p.end, label: p.label };
                    if proposals.iter().any(|q| same(q, &p)) { refused.push(format!("{}: the same twice", p.label)) } else { proposals.push(p) }
                }
            }
        }
        Status::Done { proposals, refused }
    }
}

impl Drop for Supervisor { fn drop(&mut self) { self.kill("the server is going") } }

/// Two proposals are the same when they agree to the millisecond.
fn same(a: &Proposal, b: &Proposal) -> bool {
    let ms = |t: f64| (t * 1000.0).round() as i64;
    ms(a.start) == ms(b.start) && a.end.map(ms) == b.end.map(ms) && a.label == b.label
}

/// Proposed moments waiting for a person. Nothing here is a moment until someone confirms it, and then it is
/// handed back for the server's own edit path to write, with its undo.
#[derive(Default)]
pub struct Review { pending: Vec<(i64, String, Proposal)> }

impl Review {
    /// Adds what isn't waiting already, so a job run twice proposes each moment once. Returns how many were new.
    pub fn add(&mut self, scene: i64, plugin: &str, proposals: &[Proposal]) -> usize {
        let before = self.pending.len();
        for p in proposals {
            if !self.pending.iter().any(|(s, g, q)| *s == scene && g == plugin && same(q, p)) { self.pending.push((scene, plugin.into(), p.clone())) }
        }
        self.pending.len() - before
    }
    pub fn pending(&self, scene: i64) -> Vec<&Proposal> { self.pending.iter().filter(|(s, _, _)| *s == scene).map(|(_, _, p)| p).collect() }
    pub fn confirm(&mut self, scene: i64, index: usize) -> Option<Proposal> {
        let i = self.pending.iter().enumerate().filter(|(_, (s, _, _))| *s == scene).nth(index)?.0;
        Some(self.pending.remove(i).2)
    }
}

/// A made-up clip for the trial: ffmpeg's test pattern, measured with ffprobe as the server's helper would.
pub fn make_clip(dir: &Path, seconds: u32) -> Result<(PathBuf, f64), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let clip = dir.join("clip.mp4");
    let ok = Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", &format!("testsrc=duration={seconds}:size=160x120:rate=10"), "-pix_fmt", "yuv420p"])
        .arg(&clip).status().map_err(|e| format!("ffmpeg: {e}"))?.success();
    if !ok { return Err("ffmpeg failed".into()) }
    let out = Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(&clip).output().map_err(|e| format!("ffprobe: {e}"))?;
    let duration = String::from_utf8_lossy(&out.stdout).trim().parse().map_err(|_| "ffprobe gave no length".to_string())?;
    Ok((clip, duration))
}
