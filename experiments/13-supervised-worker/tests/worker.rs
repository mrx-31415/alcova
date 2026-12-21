//! The supervised worker, one test per thing that can go wrong. A made-up clip, a fake detector, no models.
use serde_json::json;
use std::path::PathBuf;
use std::time::Duration;
use worker_trial::*;

const DETECTOR: &str = env!("CARGO_BIN_EXE_fake-detector");

struct Setup { sup: Supervisor, clip: PathBuf, duration: f64 }

fn limits() -> Limits {
    Limits { ready: Duration::from_secs(2), idle: Duration::from_millis(300), deadline: Duration::from_secs(3), grace: Duration::from_millis(200), ..Limits::default() }
}
fn setup_with(name: &str, args: &[&str], limits: Limits) -> Setup {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let (clip, duration) = make_clip(&dir.join("input"), 8).expect("ffmpeg and ffprobe make the clip");
    std::fs::create_dir_all(dir.join("worker")).unwrap();
    Setup { sup: Supervisor::new(DETECTOR.as_ref(), args, &dir.join("worker"), limits), clip, duration }
}
fn setup(name: &str) -> Setup { setup_with(name, &[], limits()) }

impl Setup {
    fn job(&self, mode: &str) -> Job { Job { clip: self.clip.clone(), duration: self.duration, settings: json!({"mode": mode}) } }
    fn run(&mut self, mode: &str) -> Outcome { let j = self.job(mode); self.sup.run(&j, &mut |_| true) }
    fn cancel_at(&mut self, mode: &str, at: f64) -> Outcome { let j = self.job(mode); self.sup.run(&j, &mut |p| p < at) }
    fn expected(&self) -> Vec<Proposal> {
        vec![Proposal { start: self.duration * 0.25, end: Some(self.duration * 0.25 + 0.5), label: "event".into() },
             Proposal { start: self.duration * 0.625, end: None, label: "event".into() }]
    }
    fn healthy(&mut self) { let d = self.run("normal"); assert_eq!(d.status, Status::Done { proposals: self.expected(), refused: vec![] }, "{:?}", self.sup.log) }
    fn logged(&self, what: &str) -> bool { self.sup.log.iter().any(|l| l.contains(what)) }
}
fn failed(o: &Outcome, what: &str) { assert!(matches!(&o.status, Status::Failed(m) if m.contains(what)), "{:?}", o.status) }

#[test]
fn a_job_starts_reports_progress_and_proposes() {
    let mut s = setup("normal");
    assert!((s.duration - 8.0).abs() < 0.1, "{}", s.duration);
    let o = s.run("normal");
    assert_eq!(o.progress, [0.25, 0.5, 0.75, 1.0]);
    assert_eq!(o.status, Status::Done { proposals: s.expected(), refused: vec![] });
    // One process for many jobs.
    let pid = s.sup.pid();
    s.healthy();
    assert_eq!((s.sup.starts, s.sup.pid()), (1, pid));
}

#[test]
fn proposals_wait_for_a_person() {
    let mut s = setup("review");
    let Status::Done { proposals, .. } = s.run("normal").status else { panic!() };
    let mut review = Review::default();
    assert_eq!(review.add(7, "autoseek", &proposals), 2);
    // The same job again, or the same result twice, proposes nothing new.
    assert_eq!(review.add(7, "autoseek", &proposals), 0);
    assert_eq!(review.pending(7).len(), 2);
    assert!(review.pending(8).is_empty());
    // Confirming hands one back for the server to write; the rest still wait.
    assert_eq!(review.confirm(7, 1), Some(proposals[1].clone()));
    assert_eq!(review.pending(7), [&proposals[0]]);
    assert_eq!(review.confirm(7, 5), None);
}

#[test]
fn cancel_is_answered_and_the_worker_stays() {
    let mut s = setup("cancel");
    let o = s.cancel_at("normal", 0.5);
    assert_eq!(o.status, Status::Cancelled);
    assert_eq!(o.progress, [0.25, 0.5]);
    s.healthy();
    assert_eq!(s.sup.starts, 1);
}

#[test]
fn a_late_result_after_cancel_is_ignored() {
    let mut s = setup("late");
    let o = s.cancel_at("late", 0.5);
    assert_eq!(o.status, Status::Cancelled);
    assert!(s.logged(&format!("ignored a result for {} after it was cancelled", o.job)), "{:?}", s.sup.log);
    s.healthy();
}

#[test]
fn a_worker_that_ignores_cancel_is_killed() {
    let mut s = setup("deaf");
    let o = s.cancel_at("deaf", 0.25);
    assert_eq!(o.status, Status::Cancelled);
    assert!(o.took < Duration::from_millis(700), "{:?}", o.took);
    assert!(s.logged("didn't stop when cancelled"));
    s.healthy();
    assert_eq!(s.sup.starts, 2);
}

#[test]
fn a_hung_worker_times_out_and_is_replaced() {
    let mut s = setup("hang");
    let o = s.run("hang");
    assert_eq!(o.status, Status::TimedOut("stopped answering".into()));
    assert!(o.took < Duration::from_millis(900), "{:?}", o.took);
    s.healthy();
    assert_eq!(s.sup.starts, 2);
}

#[test]
fn a_job_past_its_deadline_is_cancelled() {
    let mut s = setup_with("deadline", &[], Limits { idle: Duration::from_secs(2), deadline: Duration::from_millis(600), ..limits() });
    let j = Job { settings: json!({"mode": "normal", "step_ms": 250}), ..s.job("normal") };
    let o = s.sup.run(&j, &mut |_| true);
    assert_eq!(o.status, Status::TimedOut("took too long".into()));
    // It answered the cancel, so it is kept.
    s.healthy();
    assert_eq!(s.sup.starts, 1);
}

#[test]
fn a_crash_fails_the_job_and_the_next_starts_a_new_worker() {
    let mut s = setup("crash");
    failed(&s.run("crash"), "the worker stopped");
    s.healthy();
    assert_eq!(s.sup.starts, 2);
}

#[test]
fn a_worker_that_keeps_crashing_is_left_off() {
    let mut s = setup_with("crash-loop", &[], Limits { starts: 3, ..limits() });
    for _ in 0..3 { failed(&s.run("crash"), "the worker stopped") }
    assert!(matches!(s.run("normal").status, Status::Unavailable(m) if m.contains("started 3 times")));
    assert_eq!(s.sup.starts, 3);
}

#[test]
fn rule_breaking_output_stops_the_worker() {
    let mut s = setup_with("rules", &[], Limits { max_messages: 1000, starts: 100, ..limits() });
    s.healthy();
    for (mode, why) in [("garbage", "not a message: this is not json"), ("flood", "a line longer than"), ("chatty", "more than 1000 messages"),
                        ("other-job", "a job it wasn't given"), ("backwards", "progress 1.5")] {
        let before = s.sup.starts;
        failed(&s.run(mode), why);
        assert!(s.sup.pid().is_none(), "{mode} left the worker running");
        s.healthy();
        assert_eq!(s.sup.starts, before + 1, "{mode}");
    }
}

#[test]
fn the_same_result_twice_counts_once() {
    let mut s = setup("twice");
    let first = s.run("twice");
    assert_eq!(first.status, Status::Done { proposals: s.expected(), refused: vec![] });
    s.healthy();
    // Its second result and the error after it came while the next job ran, and changed nothing.
    assert!(s.logged(&format!("ignored a late line about {}", first.job)), "{:?}", s.sup.log);
    assert_eq!(s.sup.starts, 1);
}

#[test]
fn times_outside_the_video_are_refused() {
    let mut s = setup("range");
    let Status::Done { proposals, refused } = s.run("out-of-range").status else { panic!() };
    assert_eq!(proposals, s.expected());
    assert_eq!(refused, ["before: starts outside the video", "after: starts outside the video", "backwards: ends before it starts",
        "past the end: ends after the video", ": label is empty or too long", "line\nbreak: label has control characters", "event: the same twice"]);
}

#[test]
fn too_many_proposals_fail_the_job_but_keep_the_worker() {
    let mut s = setup("many");
    failed(&s.run("many"), "2000 proposals, more than 1000");
    s.healthy();
    assert_eq!(s.sup.starts, 1);
}

#[test]
fn a_worker_error_is_reported() {
    let mut s = setup("fails");
    failed(&s.run("fails"), "the model found nothing");
    let gone = Job { clip: "nowhere.mp4".into(), ..s.job("normal") };
    failed(&s.sup.run(&gone, &mut |_| true), "can't read the clip");
    s.healthy();
    assert_eq!(s.sup.starts, 1);
}

#[test]
fn stderr_is_kept_short() {
    let mut s = setup("stderr");
    s.healthy();
    s.run("stderr");
    s.healthy();
    let e = s.sup.stderr.lock().unwrap();
    assert_eq!(e.seen, 20_000);
    assert_eq!(e.lines.len(), 50);
    assert!(e.lines.iter().all(|l| l.chars().count() <= 300));
}

#[test]
fn the_worker_gets_no_environment() {
    let mut s = setup("env");
    failed(&s.run("env"), "0 variables");
}

#[test]
fn a_worker_of_another_protocol_or_none_is_not_used() {
    let mut s = setup_with("protocol", &["--protocol-2"], limits());
    assert_eq!(s.run("normal").status, Status::Unavailable("the worker speaks protocol 2, not 1".into()));
    let mut s = setup_with("silent", &["--sleep"], Limits { ready: Duration::from_millis(300), ..limits() });
    assert_eq!(s.run("normal").status, Status::Unavailable("the worker wasn't ready in time".into()));
}

#[cfg(target_os = "linux")]
#[test]
fn what_a_worker_started_is_stopped_with_it() {
    let mut s = setup("spawn");
    assert_eq!(s.run("spawn").status, Status::TimedOut("stopped answering".into()));
    let line = s.sup.stderr.lock().unwrap().lines.iter().find_map(|l| l.strip_prefix("child ").map(str::to_string)).expect("the child's pid");
    let pid: u32 = line.trim().parse().unwrap();
    // Gone, or a zombie waiting for init to collect it: either way it no longer runs.
    let running = || std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.contains(") Z "));
    for _ in 0..50 { if !running() { break } std::thread::sleep(Duration::from_millis(20)) }
    assert!(!running(), "the worker's child {pid} still runs");
}
