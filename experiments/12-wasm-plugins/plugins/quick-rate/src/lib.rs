//! Quick rate, from examples/plugins/quick-rate, as a WebAssembly component: rates a scene from a few questions.
wit_bindgen::generate!({ path: "../../wit", world: "plugin" });

use alcova::plugin::host;
use alcova::plugin::types::{Action, Answer, Edit, Kind, Outcome, Question, Tone};
use exports::alcova::plugin::guest::Guest;

struct QuickRate;

impl Guest for QuickRate {
    fn actions() -> Vec<Action> { vec![Action { id: "rate".into(), label: "Rate with questions".into() }] }

    fn act(action: String, scene: i64, answers: Option<Vec<(String, Answer)>>) -> Outcome {
        let say = |message: String, tone| Outcome { message, tone, form: vec![], edit: None };
        if action != "rate" { return say(format!("No action {action}"), Tone::Bad); }
        let Some(s) = host::get_scene(scene) else { return say("That scene is gone".into(), Tone::Bad) };
        let Some(answers) = answers else {
            let q = |key: &str, label: &str, kind| Question { key: key.into(), label: label.into(), kind };
            return Outcome {
                message: format!("Rate “{}”", s.title.as_deref().unwrap_or("this scene")), tone: Tone::Plain, edit: None,
                form: vec![q("picture", "Picture quality", Kind::Number((1, 5, 3))), q("story", "Scene itself", Kind::Number((1, 5, 3))), q("again", "Would watch again", Kind::Toggle(false))],
            };
        };
        let num = |k: &str| answers.iter().find_map(|(key, a)| match a { Answer::Number(n) if key == k => Some(*n as f64), _ => None }).unwrap_or(3.0);
        let again = answers.iter().any(|(k, a)| k == "again" && matches!(a, Answer::Toggle(true)));
        let mut score = (num("picture") + 2.0 * num("story")) / 3.0 + if again { 0.5 } else { 0.0 };
        score += match host::setting("strict").as_deref() { Some("Generous") => 0.5, Some("Strict") => -0.5, _ => 0.0 };
        let rating = (score.clamp(1.0, 5.0) * 20.0).round() as u8;
        host::log(&format!("rated scene {scene}: {rating}"));
        Outcome { message: format!("Rated {:.1} out of 5", rating as f64 / 20.0), tone: Tone::Good, form: vec![], edit: Some(Edit { rating: Some(rating), add_tags: vec![] }) }
    }
}

export!(QuickRate);
