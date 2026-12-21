//! A badge plugin that breaks the rules on purpose. The scene's first tag says how, so the host's tests choose.
wit_bindgen::generate!({ path: "../../wit-badge", world: "badge" });

use alcova::badge::types::{Badge, SceneView, Tone};
use exports::alcova::badge::guest::Guest;
use std::sync::atomic::{AtomicU32, Ordering};

struct Misbehave;

/// Lives as long as the instance: shows whether the host kept one between calls.
static CALLS: AtomicU32 = AtomicU32::new(0);

impl Guest for Misbehave {
    fn show(scene: SceneView) -> Option<Badge> {
        let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
        let mode = scene.tags.as_ref().and_then(|t| t.first().cloned()).unwrap_or_default();
        let label = match mode.as_str() {
            "panic" => panic!("a badge that fails"),
            "loop" => { let mut n = 0u64; loop { n = n.wrapping_add(1); std::hint::black_box(n); } }
            "memory" => { let mut all = vec![]; loop { all.push(vec![1u8; 16 << 20]); std::hint::black_box(&all); } }
            "oversize" => "x".repeat(4 << 20),
            "newline" => "two\nlines".into(),
            "invisible" => "hidden\u{202e}txet".into(),
            "empty" => String::new(),
            "nothing" => return None,
            "count" => format!("call {calls}"),
            // What reached the plugin: t, d and g for title, duration and tags.
            "echo" => [("t", scene.title.is_some()), ("d", scene.duration.is_some()), ("g", scene.tags.is_some())]
                .iter().filter(|(_, has)| *has).map(|(k, _)| *k).collect::<String>(),
            _ => "fine".into(),
        };
        Some(Badge { label, tone: Tone::Bad })
    }
}

export!(Misbehave);
