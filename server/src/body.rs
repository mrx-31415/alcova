//! Groups worked out from height and measurements, so that people can be found by build.
use serde::Serialize;
use utoipa::ToSchema;

/// Cup sizes as steps of about an inch. Letters only British sizes have are read as British, the rest as American.
pub fn cup(letters: &str) -> Option<i64> {
    Some(match letters { "AA" => 0, "A" => 1, "B" => 2, "C" => 3, "D" => 4, "DD" | "E" => 5, "DDD" | "EE" | "F" => 6, "G" => 7, "H" | "FF" => 8, "I" => 9, "J" | "GG" => 10, "K" => 11, "L" | "HH" => 12, "M" => 13, "JJ" => 14, _ => return None })
}

#[derive(Serialize, ToSchema, Default, Debug, PartialEq, Clone)]
pub struct Body {
    #[schema(value_type = Option<String>, example = "Average")] pub height: Option<&'static str>,
    #[schema(value_type = Option<String>, example = "Medium")] pub breasts: Option<&'static str>,
    #[schema(value_type = Option<String>, example = "Large")] pub butt: Option<&'static str>,
    #[schema(value_type = Option<String>, example = "Hourglass")] pub shape: Option<&'static str>,
}
/// Height groups as StashDB has them, by gender: women and anyone else on one scale, men on another.
fn height(gender: Option<&str>, cm: i64) -> &'static str {
    if matches!(gender, Some("MALE" | "TRANSGENDER_MALE")) { return if cm < 170 { "Short" } else if cm < 182 { "Average" } else { "Tall" }; }
    if cm < 155 { "Tiny" } else if cm < 165 { "Short" } else if cm < 175 { "Average" } else { "Tall" }
}
/// The Female Figure Identification Technique for Apparel (FFIT), in inches. It also uses the high hip, which measurements
/// don't have: Bottom hourglass and Spoon are told apart by it, so those that fit both are taken as Bottom hourglass.
pub fn ffit(bust: f64, waist: f64, hips: f64) -> Option<&'static str> {
    let (bh, hb, bw, hw) = (bust - hips, hips - bust, bust - waist, hips - waist);
    Some(if bh <= 1.0 && hb < 3.6 && (bw >= 9.0 || hw >= 10.0) { "Hourglass" }
        else if (3.6..10.0).contains(&hb) && hw >= 9.0 { "Bottom hourglass" }
        else if bh > 1.0 && bh < 10.0 && bw >= 9.0 { "Top hourglass" }
        else if hb > 2.0 && hw >= 7.0 { "Spoon" }
        else if hb >= 3.6 && hw < 9.0 { "Triangle" }
        else if bh >= 3.6 && bw < 9.0 { "Inverted triangle" }
        else if hb < 3.6 && bh < 3.6 && bw < 9.0 && hw < 10.0 { "Rectangle" }
        else { return None })
}
pub fn body(gender: Option<&str>, cm: Option<i64>, bust: Option<i64>, cup_step: Option<i64>, waist: Option<i64>, hips: Option<i64>) -> Body {
    let group = |v: Option<f64>, names: &[&'static str], limits: &[f64]| v.map(|v| names[limits.iter().filter(|l| v >= **l).count()]);
    const SIZES: [&str; 4] = ["Small", "Medium", "Large", "Very large"];
    // A cup is about an inch more around the bust than the band.
    let shape = match (bust, cup_step, waist, hips) { (Some(b), Some(c), Some(w), Some(h)) => ffit((b + c) as f64, w as f64, h as f64), _ => None };
    Body {
        height: cm.map(|c| height(gender, c)),
        // A wider band with the same letter holds more: 36C is as large as 34D.
        breasts: group(bust.zip(cup_step).map(|(b, c)| c as f64 + (b - 34) as f64 / 2.0), &SIZES, &[2.0, 4.0, 6.0]),
        butt: group(hips.map(|h| h as f64), &SIZES, &[34.0, 36.0, 39.0]),
        shape,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups() {
        let b = |h, m: &str| { let m = crate::measure::read(m).unwrap(); body(Some("FEMALE"), h, m.bust, m.cup.as_deref().and_then(cup), m.waist, m.hips) };
        assert_eq!(b(Some(170), "34C-25-36"), Body { height: Some("Average"), breasts: Some("Medium"), butt: Some("Large"), shape: Some("Hourglass") });
        assert_eq!(b(Some(157), "36C-30-34"), Body { height: Some("Short"), breasts: Some("Large"), butt: Some("Medium"), shape: Some("Top hourglass") });
        assert_eq!(body(Some("MALE"), Some(175), None, None, None, None).height, Some("Average"));
        assert_eq!([150, 155, 165, 175].map(|c| height(None, c)), ["Tiny", "Short", "Average", "Tall"], "the lower end is in the group");
        assert_eq!([169, 170, 182].map(|c| height(Some("MALE"), c)), ["Short", "Average", "Tall"]);
        assert_eq!(b(None, "34D"), Body { breasts: Some("Large"), ..Default::default() });
        assert_eq!(b(None, "36-24-36").shape, None, "no cup");
        // bust, waist, hips: one of each, and one FFIT has no name for.
        for (m, s) in [((36, 26, 36), Some("Hourglass")), ((34, 26, 40), Some("Bottom hourglass")), ((40, 28, 36), Some("Top hourglass")), ((34, 30, 37), Some("Spoon")),
            ((34, 32, 38), Some("Triangle")), ((40, 33, 36), Some("Inverted triangle")), ((34, 30, 35), Some("Rectangle")), ((45, 30, 34), None)] {
            assert_eq!(ffit(m.0 as f64, m.1 as f64, m.2 as f64), s, "{m:?}");
        }
    }
}
