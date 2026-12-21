//! A badge plugin that behaves: the scene's length, good when it is long. Reads only the duration.
wit_bindgen::generate!({ path: "../../wit-badge", world: "badge" });

use alcova::badge::types::{Badge, SceneView, Tone};
use exports::alcova::badge::guest::Guest;

struct Length;

impl Guest for Length {
    fn show(scene: SceneView) -> Option<Badge> {
        let minutes = (scene.duration? / 60.0).round() as u32;
        Some(Badge { label: format!("{minutes} min"), tone: if minutes >= 20 { Tone::Good } else { Tone::Plain } })
    }
}

export!(Length);
