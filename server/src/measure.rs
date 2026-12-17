//! Reads measurements such as "34C-25-36", also without a cup or with only the first part.
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Default, PartialEq)]
pub struct Measurements { pub bust: Option<i64>, pub cup: Option<String>, pub waist: Option<i64>, pub hips: Option<i64> }

/// None if the text has another form; it is then kept as it is, only not split up.
pub fn read(text: &str) -> Option<Measurements> {
    static FORM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(\d{2,3})\s*([A-Za-z]{0,4})\s*(?:-\s*(\d{2,3})\s*-\s*(\d{2,3}))?\s*$").unwrap());
    let g = FORM.captures(text)?;
    let n = |i: usize| g.get(i).and_then(|m| m.as_str().parse().ok()).filter(|n| *n > 0);
    Some(Measurements { bust: n(1), cup: Some(g[2].to_uppercase()).filter(|c| !c.is_empty()), waist: n(3), hips: n(4) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms() {
        let m = |b, c: &str, w, h| Some(Measurements { bust: b, cup: (!c.is_empty()).then(|| c.into()), waist: w, hips: h });
        assert_eq!(read("34C-25-36"), m(Some(34), "C", Some(25), Some(36)));
        assert_eq!(read(" 32dd - 24 - 35 "), m(Some(32), "DD", Some(24), Some(35)));
        assert_eq!(read("36-24-36"), m(Some(36), "", Some(24), Some(36)));
        assert_eq!(read("34B"), m(Some(34), "B", None, None));
        assert_eq!(read("34D-00-00"), m(Some(34), "D", None, None), "unknown, not zero");
        assert_eq!(read("about 34"), None);
        assert_eq!(read("34C-25"), None);
    }
}
