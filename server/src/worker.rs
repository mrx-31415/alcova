//! A worker plugin's program, started and watched by the server: JSON lines on stdin and stdout, one job at a time,
//! and nothing it says trusted (experiments/13-supervised-worker, docs/findings.md section 15).
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PROTOCOL: u32 = 1;
/// A program that had no job for this long is stopped. It keeps its models loaded for the next one, which takes memory and the
/// graphics card from everything else on the computer, and may keep it from going to sleep.
pub const REST: Duration = Duration::from_secs(300);

/// How long the next job may wait to be told to a program that works on another.
const LOOK: Duration = Duration::from_millis(200);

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
    /// After a pause, how long it has to save what it learned.
    pub save: Duration,
    pub max_line: usize,
    pub max_messages: usize,
    /// Starts allowed within `window`; past that the worker is left off until the window has passed.
    pub starts: usize,
    pub window: Duration,
}
impl Default for Limits {
    fn default() -> Limits {
        Limits { ready: Duration::from_secs(10), idle: Duration::from_secs(60), deadline: Duration::from_secs(600), grace: Duration::from_secs(2), save: Duration::from_secs(120),
            max_line: 64 << 10, max_messages: 10_000, starts: 4, window: Duration::from_secs(60) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// What the result said, besides its type and job, for the caller to check.
    Done(Value),
    /// The worker said it failed, or broke a rule and was stopped.
    Failed(String),
    Cancelled,
    TimedOut(&'static str),
    /// The worker couldn't be started, or started too often lately.
    Unavailable(String),
}

/// One progress line: how far, and what the worker says it is doing and shows of it.
pub struct Step<'a> { pub done: f64, pub note: Option<&'a str>, pub picture: Option<&'a str>, /** What it saw so far, for a job that ends with tracks */ pub tracks: Option<&'a Value> }

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum Message {
    Ready { protocol: u32 },
    Progress { job: String, done: f64, #[serde(default)] note: Option<String>, #[serde(default)] picture: Option<String>, #[serde(default)] tracks: Option<Value> },
    Result { job: String },
    Error { job: String, message: String },
    Cancelled { job: String },
}
impl Message {
    fn job(&self) -> Option<&str> {
        match self { Message::Ready { .. } => None, Message::Progress { job, .. } | Message::Result { job } | Message::Error { job, .. } | Message::Cancelled { job } => Some(job) }
    }
}

enum Event { Line(String), TooLong, Closed }

struct Running { child: Child, stdin: ChildStdin, rx: Receiver<Event>, /** Stops whatever it started when this goes */ #[cfg(windows)] _together: Option<crate::system::Together> }

pub struct Worker {
    program: PathBuf,
    args: Vec<String>,
    dir: PathBuf,
    pub limits: Limits,
    running: Option<Running>,
    next: u64,
    /// Jobs that are over, so their late lines are told apart from lines about jobs that never were.
    ended: VecDeque<String>,
    started: VecDeque<Instant>,
    /// Reads its stderr, until the program is gone.
    hears: Option<std::thread::JoinHandle<()>>,
    /// The last lines of its stderr, cut short, for the log.
    pub stderr: Arc<Mutex<VecDeque<String>>>,
    pub starts: usize,
    /// When its last job ended.
    used: Instant,
    /// The job after the one it works on, for a program that likes to read ahead. Said once, as soon as it is here.
    pub coming: Arc<Mutex<Option<Value>>>,
    /// Set while a job runs to have it save, and answer that there is more to do. Looked at after each progress line.
    pub pause: Arc<AtomicBool>,
}

fn cut(s: &str, n: usize) -> String { s.chars().take(n).collect() }

/// Reads bytes into lines, never keeping more than `max` bytes of one line: a longer one comes cut, marked too long.
fn lines(mut from: impl Read, max: usize, mut each: impl FnMut(Vec<u8>, bool) -> bool) {
    let (mut buf, mut cur, mut over) = ([0u8; 8192], Vec::new(), false);
    while let Ok(n) = from.read(&mut buf) {
        if n == 0 { break }
        for &b in &buf[..n] {
            if b == b'\n' {
                if !each(std::mem::take(&mut cur), std::mem::take(&mut over)) { return }
            } else if cur.len() < max { cur.push(b) } else { over = true }
        }
    }
}

impl Worker {
    /// `dir` is where the program starts. It gets no environment and no arguments but `args`.
    pub fn new(program: &Path, args: &[String], dir: &Path, limits: Limits) -> Worker {
        Worker { program: program.into(), args: args.to_vec(), dir: dir.into(), limits, running: None, next: 1, ended: VecDeque::new(), started: VecDeque::new(), hears: None,
            stderr: Default::default(), starts: 0, used: Instant::now(), coming: Default::default(), pause: Default::default() }
    }

    /// Stops the program and whatever it started.
    pub fn stop(&mut self, why: &str) {
        let Some(mut w) = self.running.take() else { return };
        #[cfg(unix)]
        unsafe { libc::killpg(w.child.id() as i32, libc::SIGKILL); }
        let _ = w.child.kill();
        let _ = w.child.wait();
        // Its own words on stderr usually say why, such as a missing model file.
        let said: Vec<String> = { let s = self.stderr.lock().unwrap(); s.iter().rev().take(3).rev().cloned().collect() };
        if said.is_empty() { tracing::info!("stopped the worker {} ({why})", self.program.display()); }
        else { tracing::info!("stopped the worker {} ({why}); it last said: {}", self.program.display(), said.join(" / ")); }
    }

    /// Stops the program until its next job, so another plugin has the machine's memory and graphics card to itself.
    /// It did nothing wrong, so starting it again doesn't count towards the limit.
    pub fn rest(&mut self, why: &str) {
        self.stop(why);
        self.started.clear();
    }
    /// Rests if it had nothing to do for this long.
    pub fn rest_after(&mut self, idle: Duration) { if self.running.is_some() && self.used.elapsed() >= idle { self.rest("it had nothing to do") } }

    /// The last thing the program said on stderr since it started last.
    pub fn last_words(&self) -> Option<String> {
        // It may be gone before its last words were read.
        for _ in 0..50 { if self.running.is_some() || self.hears.as_ref().is_none_or(|h| h.is_finished()) { break } std::thread::sleep(Duration::from_millis(10)); }
        self.stderr.lock().unwrap().iter().rev().map(|l| l.trim()).find(|l| !l.is_empty()).map(Into::into)
    }

    #[cfg(test)]
    pub(crate) fn is_running(&self) -> bool { self.running.is_some() }

    fn spawn(&mut self) -> Result<(), String> {
        let now = Instant::now();
        while self.started.front().is_some_and(|t| now.duration_since(*t) > self.limits.window) { self.started.pop_front(); }
        if self.started.len() >= self.limits.starts { return Err(format!("It started {} times in a minute, so it rests for now", self.started.len())) }
        self.started.push_back(now);
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args).env_clear().current_dir(&self.dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // Programs on Windows can't start without these.
        #[cfg(windows)]
        for k in ["SystemRoot", "SystemDrive", "TEMP", "TMP", "COMSPEC", "PATHEXT", "NUMBER_OF_PROCESSORS", "PROCESSOR_ARCHITECTURE"] { if let Some(v) = std::env::var_os(k) { cmd.env(k, v); } }
        // Its own process group, so stopping it reaches whatever it started too.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        let mut child = cmd.spawn().map_err(|e| format!("It couldn't start: {e}"))?;
        self.starts += 1;
        let (stdin, out, err) = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let (tx, rx) = channel();
        let max = self.limits.max_line;
        std::thread::spawn(move || {
            lines(out, max, |l, over| if over { let _ = tx.send(Event::TooLong); false } else { tx.send(Event::Line(String::from_utf8_lossy(&l).into_owned())).is_ok() });
            let _ = tx.send(Event::Closed);
        });
        self.stderr.lock().unwrap().clear();
        let stderr = self.stderr.clone();
        self.hears = Some(std::thread::spawn(move || lines(err, 1200, |l, _| {
            let mut s = stderr.lock().unwrap();
            if s.len() >= 50 { s.pop_front(); }
            s.push_back(cut(&String::from_utf8_lossy(&l), 300));
            true
        })));
        #[cfg(windows)] let _together = crate::system::Together::with(&child);
        self.running = Some(Running { child, stdin, rx, #[cfg(windows)] _together });
        let until = now + self.limits.ready;
        let rx = &self.running.as_ref().unwrap().rx;
        let mut first = rx.recv_timeout(self.limits.ready);
        // Tests run the worker inside the test program, which says a word of its own first.
        while cfg!(test) && matches!(&first, Ok(Event::Line(l)) if !l.starts_with('{')) { first = rx.recv_timeout(until.saturating_duration_since(Instant::now())); }
        let ready = match first {
            Ok(Event::Line(l)) => match serde_json::from_str::<Message>(&l) {
                Ok(Message::Ready { protocol: PROTOCOL }) => Ok(()),
                Ok(Message::Ready { protocol }) => Err(format!("It speaks protocol {protocol}, and Alcova speaks {PROTOCOL}")),
                _ => Err("It didn't start by saying it was ready".to_string()),
            },
            Ok(_) | Err(RecvTimeoutError::Disconnected) => Err("It stopped before it was ready".into()),
            Err(RecvTimeoutError::Timeout) => Err("It wasn't ready in time".into()),
        };
        if let Err(e) = &ready { self.stop(e) }
        ready
    }

    fn alive(&mut self) -> bool {
        let Some(w) = self.running.as_mut() else { return false };
        if matches!(w.child.try_wait(), Ok(None)) { return true }
        self.running = None;
        false
    }

    fn send(&mut self, v: Value) -> bool {
        let Some(w) = self.running.as_mut() else { return false };
        writeln!(w.stdin, "{v}").and_then(|_| w.stdin.flush()).is_ok()
    }

    /// The ID the next job will get, such as for the folder it may write in.
    pub fn next_job(&self) -> String { format!("job-{}", self.next) }

    /// Runs one job. `progress` hears each step and returns false to cancel.
    pub fn run(&mut self, input: Value, settings: &Value, progress: &mut dyn FnMut(&Step) -> bool) -> Status {
        let id = self.next_job();
        self.next += 1;
        // What was coming is this job, or won't come at all.
        *self.coming.lock().unwrap() = None;
        self.pause.store(false, Relaxed);
        let status = self.work(&id, input, settings, progress);
        if self.ended.len() >= 1000 { self.ended.pop_front(); }
        self.ended.push_back(id);
        self.used = Instant::now();
        status
    }

    fn work(&mut self, id: &str, input: Value, settings: &Value, progress: &mut dyn FnMut(&Step) -> bool) -> Status {
        if !self.alive() { if let Err(e) = self.spawn() { return Status::Unavailable(e) } }
        if !self.send(json!({"type": "start", "job": id, "input": input, "settings": settings})) {
            self.stop("it stopped reading");
            return Status::Failed("It stopped".into());
        }
        let l = self.limits.clone();
        let (began, mut heard, mut messages, mut last) = (Instant::now(), Instant::now(), 0, 0.0);
        // Set once a cancel is sent: why, and until when the worker may answer.
        let mut cancelling: Option<(Status, Instant)> = None;
        // Set once a pause is sent: until when it may save.
        let mut pausing: Option<Instant> = None;
        loop {
            let until = match &cancelling { Some((_, until)) => *until, None => (heard + l.idle).min(began + l.deadline).min(pausing.unwrap_or(began + l.deadline)) };
            let coming = self.coming.lock().unwrap().take().filter(|_| cancelling.is_none());
            if let Some(Value::Object(mut soon)) = coming {
                soon.insert("type".into(), "soon".into());
                soon.insert("job".into(), self.next_job().into());
                self.send(Value::Object(soon));
            }
            // In short turns, to notice the next job while the program is quiet.
            let left = until.saturating_duration_since(Instant::now());
            let event = self.running.as_ref().unwrap().rx.recv_timeout(left.min(LOOK));
            if left > LOOK && matches!(event, Err(RecvTimeoutError::Timeout)) { continue }
            let broke = |s: &mut Self, why: String| { s.stop(&why); Status::Failed(format!("It broke the rules: {why}")) };
            let line = match event {
                Err(RecvTimeoutError::Timeout) => match cancelling.take() {
                    Some((why, _)) => { self.stop("it didn't stop when cancelled"); return why }
                    None => {
                        let why = if Instant::now() >= began + l.deadline { "It took too long" } else if pausing.is_some_and(|p| Instant::now() >= p) { "It didn't pause in time" } else { "It stopped answering" };
                        self.send(json!({"type": "cancel", "job": id}));
                        cancelling = Some((Status::TimedOut(why), Instant::now() + l.grace));
                        continue
                    }
                },
                Err(RecvTimeoutError::Disconnected) | Ok(Event::Closed) => {
                    self.stop("it closed its output");
                    return cancelling.map_or(Status::Failed("It stopped".into()), |c| c.0);
                }
                Ok(Event::TooLong) => return broke(self, format!("a line longer than {} bytes", l.max_line)),
                Ok(Event::Line(line)) => line,
            };
            heard = Instant::now();
            messages += 1;
            if messages > l.max_messages { return broke(self, format!("more than {} messages in one job", l.max_messages)) }
            let Ok(msg) = serde_json::from_str::<Message>(&line) else { return broke(self, format!("not a message: {}", cut(&line, 80))) };
            let Some(about) = msg.job() else { return broke(self, "ready again in the middle of a job".into()) };
            if about != id {
                if self.ended.iter().any(|e| e == about) { tracing::info!("a worker's late line about {about} was left out"); continue }
                return broke(self, format!("a line about {}, a job it wasn't given", cut(about, 40)));
            }
            match msg {
                Message::Progress { done, note, picture, tracks, .. } => {
                    if cancelling.is_some() { continue }
                    if !(0.0..=1.0).contains(&done) || done < last { return broke(self, format!("progress {done}")) }
                    last = done;
                    if !progress(&Step { done, note: note.as_deref(), picture: picture.as_deref(), tracks: tracks.as_ref() }) {
                        self.send(json!({"type": "cancel", "job": id}));
                        cancelling = Some((Status::Cancelled, Instant::now() + l.grace));
                    } else if pausing.is_none() && self.pause.load(Relaxed) {
                        self.send(json!({"type": "pause", "job": id}));
                        pausing = Some(Instant::now() + l.save);
                    }
                }
                Message::Result { .. } => {
                    if cancelling.is_some() { continue }
                    let mut v: Value = serde_json::from_str(&line).unwrap_or_default();
                    if let Some(o) = v.as_object_mut() { o.remove("type"); o.remove("job"); }
                    return Status::Done(v);
                }
                Message::Error { message, .. } => return cancelling.map_or(Status::Failed(cut(&message, 200)), |c| c.0),
                Message::Cancelled { .. } => match cancelling {
                    Some((why, _)) => return why,
                    None => return broke(self, "cancelled a job nobody cancelled".into()),
                },
                Message::Ready { .. } => unreachable!(),
            }
        }
    }
}

impl Drop for Worker { fn drop(&mut self) { self.stop("the server is going") } }
