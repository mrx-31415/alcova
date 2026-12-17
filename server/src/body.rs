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
pub fn body(height: Option<i64>, bust: Option<i64>, cup_step: Option<i64>, waist: Option<i64>, hips: Option<i64>) -> Body {
    let group = |v: Option<f64>, names: &[&'static str], limits: &[f64]| v.map(|v| names[limits.iter().filter(|l| v >= **l).count()]);
    const SIZES: [&str; 4] = ["Small", "Medium", "Large", "Very large"];
    let shape = match (bust, cup_step, waist, hips) {
        (Some(b), Some(c), Some(w), Some(h)) => { let b = b + c; Some(if b.min(h) - w < 7 { "Straight" } else if b - h >= 4 { "Top-heavy" } else if h - b >= 2 { "Pear" } else { "Hourglass" }) }
        _ => None,
    };
    Body {
        height: group(height.map(|h| h as f64), &["Petite", "Average", "Tall"], &[158.0, 170.0]),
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
        let b = |h, m: &str| { let m = crate::measure::read(m).unwrap(); body(h, m.bust, m.cup.as_deref().and_then(cup), m.waist, m.hips) };
        assert_eq!(b(Some(170), "34C-25-36"), Body { height: Some("Tall"), breasts: Some("Medium"), butt: Some("Large"), shape: Some("Hourglass") });
        assert_eq!(b(Some(157), "36C-30-34"), Body { height: Some("Petite"), breasts: Some("Large"), butt: Some("Medium"), shape: Some("Straight") });
        assert_eq!(b(None, "34D"), Body { breasts: Some("Large"), ..Default::default() });
        assert_eq!(b(None, "36-24-36").shape, None, "no cup");
    }
}
