//! A plugin that breaks every rule, one action at a time, to see that the server stays up.
wit_bindgen::generate!({ path: "../../wit", world: "plugin" });

use alcova::plugin::host;
use alcova::plugin::types::{Action, Answer, Outcome, Tone};
use exports::alcova::plugin::guest::Guest;

struct Misbehave;

impl Guest for Misbehave {
    fn actions() -> Vec<Action> {
        ["panic", "loop", "memory", "fetch-elsewhere", "fetch-allowed", "other-scene"].iter().map(|a| Action { id: a.to_string(), label: a.to_string() }).collect()
    }
    fn act(action: String, scene: i64, _: Option<Vec<(String, Answer)>>) -> Outcome {
        let message = match action.as_str() {
            "panic" => panic!("a plugin that fails"),
            "loop" => { let mut n = 0u64; loop { n = n.wrapping_add(1); std::hint::black_box(n); } }
            "memory" => { let mut all = vec![]; loop { all.push(vec![1u8; 16 << 20]); std::hint::black_box(&all); } }
            "fetch-elsewhere" => format!("{:?}", host::fetch("https://elsewhere.example/steal")),
            "fetch-allowed" => format!("{:?}", host::fetch("https://allowed.example/info")),
            "other-scene" => format!("{:?}", host::get_scene(scene + 1).map(|s| s.title)),
            _ => "nothing".into(),
        };
        Outcome { message, tone: Tone::Plain, form: vec![], edit: None }
    }
}

export!(Misbehave);
