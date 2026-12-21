//! A stand-in for AutoSeek: a separate program that speaks the worker protocol and "detects" two events in any
//! clip, without a model. A job's `mode` setting makes it misbehave, so the supervisor's tests can choose how.
//! Shares no code with the supervisor on purpose: it is another program, as a real plugin would be.
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::time::Duration;

fn say(v: Value) { let mut o = std::io::stdout().lock(); let _ = writeln!(o, "{v}"); let _ = o.flush(); }
fn raw(s: &str) { let mut o = std::io::stdout().lock(); let _ = writeln!(o, "{s}"); let _ = o.flush(); }

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--sleep") { std::thread::sleep(Duration::from_secs(60)); return }
    let protocol = if std::env::args().nth(1).as_deref() == Some("--protocol-2") { 2 } else { 1 };
    say(json!({"type": "ready", "protocol": protocol}));
    // Each start or cancel arrives on stdin; the job runs on this thread and looks at cancels between steps.
    let (tx, rx) = std::sync::mpsc::channel::<Value>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Ok(v) = serde_json::from_str::<Value>(&line) { if tx.send(v).is_err() { break } }
        }
        // The rule for every worker: when the server goes, so does the worker.
        std::process::exit(0);
    });
    while let Ok(msg) = rx.recv() {
        if msg["type"] != "start" { continue }
        let job = msg["job"].as_str().unwrap_or("").to_string();
        let duration = msg["input"]["duration"].as_f64().unwrap_or(0.0);
        let clip = msg["input"]["clip"].as_str().unwrap_or("");
        let mode = msg["settings"]["mode"].as_str().unwrap_or("normal").to_string();
        let step_ms = msg["settings"]["step_ms"].as_u64().unwrap_or(5);
        let readable = std::fs::metadata(clip).map(|m| m.len() > 0).unwrap_or(false);
        if !readable { say(json!({"type": "error", "job": job, "message": "can't read the clip"})); continue }
        let proposals = |extra: Vec<Value>| {
            let mut p = vec![json!({"start": duration * 0.25, "end": duration * 0.25 + 0.5, "label": "event"}), json!({"start": duration * 0.625, "label": "event"})];
            p.extend(extra);
            json!({"type": "result", "job": job, "proposals": p})
        };
        let mut cancelled = false;
        for step in 1..=4 {
            match (mode.as_str(), step) {
                ("crash", 2) => std::process::exit(3),
                ("hang", 2) => loop { std::thread::sleep(Duration::from_secs(60)) },
                ("spawn", 2) => {
                    let child = std::process::Command::new(std::env::current_exe().unwrap()).arg("--sleep").spawn().unwrap();
                    eprintln!("child {}", child.id());
                    say(json!({"type": "progress", "job": job, "done": 0.5, "note": format!("child {}", child.id())}));
                    loop { std::thread::sleep(Duration::from_secs(60)) }
                }
                ("garbage", 2) => raw("this is not json"),
                ("flood", 2) => raw(&format!("{{\"type\":\"progress\",\"job\":\"{job}\",\"done\":0.5,\"note\":\"{}\"}}", "x".repeat(1 << 20))),
                ("chatty", 2) => for _ in 0..100_000 { say(json!({"type": "progress", "job": job, "done": 0.5})) },
                ("stderr", 2) => { let line = "noise ".repeat(100); for _ in 0..20_000 { eprintln!("{line}") } }
                ("backwards", 3) => say(json!({"type": "progress", "job": job, "done": 1.5})),
                ("other-job", 2) => say(json!({"type": "result", "job": "someone-else", "proposals": []})),
                _ => {}
            }
            std::thread::sleep(Duration::from_millis(step_ms));
            if let Ok(m) = rx.try_recv() { if m["type"] == "cancel" && m["job"] == job.as_str() { cancelled = true } }
            if cancelled {
                // A worker that is late: it finishes and answers anyway, then admits it was cancelled.
                if mode == "late" { say(proposals(vec![])); say(json!({"type": "cancelled", "job": job})) }
                else if mode == "deaf" { loop { std::thread::sleep(Duration::from_secs(60)) } }
                else { say(json!({"type": "cancelled", "job": job})) }
                break
            }
            say(json!({"type": "progress", "job": job, "done": step as f64 / 4.0}));
        }
        if cancelled { continue }
        match mode.as_str() {
            "env" => say(json!({"type": "error", "job": job, "message": format!("{} variables", std::env::vars().count())})),
            "fails" => say(json!({"type": "error", "job": job, "message": "the model found nothing it could read"})),
            "twice" => { say(proposals(vec![])); say(proposals(vec![])); say(json!({"type": "error", "job": job, "message": "and an error too"})) }
            "out-of-range" => say(proposals(vec![
                json!({"start": -1.0, "label": "before"}), json!({"start": duration + 5.0, "label": "after"}),
                json!({"start": 3.0, "end": 2.0, "label": "backwards"}), json!({"start": 1.0, "end": duration + 1.0, "label": "past the end"}),
                json!({"start": 1.0, "label": ""}), json!({"start": 1.0, "label": "line\nbreak"}),
                json!({"start": duration * 0.25, "end": duration * 0.25 + 0.5, "label": "event"}),
            ])),
            "many" => say(json!({"type": "result", "job": job, "proposals": (0..2000).map(|i| json!({"start": i as f64 * 0.001, "label": "event"})).collect::<Vec<_>>()})),
            _ => say(proposals(vec![])),
        }
    }
}
