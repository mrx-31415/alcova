//! Which scenes come from the same studio family, by number only. A plugin that learns from pictures checks itself on studios
//! it didn't learn from: otherwise it learns how a studio's videos look, and seems better than it is.
use crate::App;
use crate::auth::Who;
use crate::problem::Problem;
use anyhow::Result;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The permission of a plugin to ask for them, as the person it answers, and the question itself.
pub const READ: &str = "scene.groups";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

/// The one at the top. In a circle, which nothing forbids, the lowest number of it, so all of it are one family.
fn top(up: &HashMap<i64, i64>, studio: i64) -> i64 {
    let (mut at, mut seen) = (studio, HashSet::from([studio]));
    while let Some(p) = up.get(&at) {
        at = *p;
        if !seen.insert(at) {
            let (mut low, mut on) = (at, up[&at]);
            while on != at { low = low.min(on); on = up[&on]; }
            return low;
        }
    }
    at
}

pub fn asked(a: &App, who: &Who, input: Value) -> Result<Value> {
    let Nothing {} = serde_json::from_value(input).map_err(|e| Problem::field("input", e.to_string()))?;
    let (up, all): (HashMap<i64, i64>, Vec<(i64, Option<i64>)>) = a.db.read(|c| Ok((
        c.prepare_cached("SELECT id,parent_id FROM studios WHERE parent_id IS NOT NULL")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?,
        c.prepare_cached("SELECT id,studio_id FROM scenes ORDER BY id")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?,
    )))?;
    let (mut groups, mut without) = (BTreeMap::<i64, Vec<i64>>::new(), vec![]);
    for (scene, studio) in all {
        if !a.index.can_see(&who.viewer, scene) { continue }
        match studio { Some(s) => groups.entry(top(&up, s)).or_default().push(scene), None => without.push(scene) }
    }
    Ok(json!({"groups": groups.into_iter().map(|(group, scenes)| json!({"group": group, "scenes": scenes})).collect::<Vec<_>>(), "without": without}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_family_has_one_number_also_in_a_circle() {
        let up = HashMap::from([(3, 2), (2, 1), (7, 6), (6, 5), (5, 6)]);
        assert_eq!([1, 2, 3, 4].map(|s| top(&up, s)), [1, 1, 1, 4]);
        assert_eq!([5, 6, 7].map(|s| top(&up, s)), [5, 5, 5]);
    }
}
