//! What a supervised worker costs: starting one, a job's round trip, and how long each failure takes to handle.
//! Fails with an error status if an outcome isn't the expected one. Run from this folder after `cargo build --release`.
use serde_json::json;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use worker_trial::*;

fn main() {
    let exe = std::env::current_exe().unwrap();
    let detector = exe.with_file_name(format!("fake-detector{}", std::env::consts::EXE_SUFFIX));
    let dir = PathBuf::from("target/trial");
    let (clip, duration) = make_clip(&dir.join("input"), 8).expect("ffmpeg and ffprobe make the clip");
    std::fs::create_dir_all(dir.join("worker")).unwrap();
    let limits = Limits { idle: Duration::from_millis(300), grace: Duration::from_millis(200), ..Limits::default() };
    let new = |l: &Limits| Supervisor::new(&detector, &[], &dir.join("worker"), l.clone());
    let job = |mode: &str, step: u64| Job { clip: clip.clone(), duration, settings: json!({"mode": mode, "step_ms": step}) };
    let ms = |d: Duration| format!("{:.1} ms", d.as_secs_f64() * 1000.0);
    println!("clip: {duration:.2} s, made with ffmpeg and measured with ffprobe");

    let n = 20;
    let t = Instant::now();
    for _ in 0..n { let mut s = new(&limits); assert!(matches!(s.run(&job("normal", 0), &mut |_| true).status, Status::Done { .. })) }
    println!("start a worker, one job, stop it: {} each", ms(t.elapsed() / n));

    let mut s = new(&limits);
    s.run(&job("normal", 0), &mut |_| true);
    let n = 500;
    let t = Instant::now();
    for _ in 0..n { assert!(matches!(s.run(&job("normal", 0), &mut |_| true).status, Status::Done { .. })) }
    println!("one job on a running worker (start, 4 progress lines, result): {:.0} µs", t.elapsed().as_secs_f64() * 1e6 / n as f64);

    let o = s.run(&job("crash", 0), &mut |_| true);
    assert!(matches!(o.status, Status::Failed(_)));
    let t = Instant::now();
    assert!(matches!(s.run(&job("normal", 0), &mut |_| true).status, Status::Done { .. }));
    println!("crash noticed after {}; the next job, on a new worker, took {}", ms(o.took), ms(t.elapsed()));

    for (what, mode, cancel_at, expect) in [
        ("cancel, answered", "normal", 0.5, Status::Cancelled),
        ("cancel, answered with a late result first", "late", 0.5, Status::Cancelled),
        ("cancel, not answered: killed after the 200 ms grace", "deaf", 0.25, Status::Cancelled),
        ("hung: 300 ms of silence, then cancel and kill", "hang", 2.0, Status::TimedOut("stopped answering".into())),
    ] {
        let o = s.run(&job(mode, 5), &mut |p| p < cancel_at);
        assert_eq!(o.status, expect, "{what}");
        assert!(matches!(s.run(&job("normal", 0), &mut |_| true).status, Status::Done { .. }), "after {what}");
        println!("{what}: {}", ms(o.took));
    }
    println!("worker starts in all: {}; all checks passed", s.starts);
}
