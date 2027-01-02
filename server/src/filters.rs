//! Turns filters saved in Stash into ours. One that can't be translated completely isn't translated at all: a filter
//! that quietly shows something else is worse than one that is listed as not moved.
use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};
use std::collections::HashSet;

/// `gone` are tags that weren't moved.
pub fn translate(mode: &str, find: &Value, object: &Value, gone: &HashSet<i64>) -> Result<(&'static str, Value)> {
    let page = match mode {
        "SCENES" => "scenes",
        "PERFORMERS" => "performers",
        "STUDIOS" => "studios",
        "TAGS" => "tags",
        "SCENE_MARKERS" => "markers",
        _ => bail!("there is no page for {} yet", mode.to_lowercase()),
    };
    // Anything but an object would give no conditions, so the filter would quietly find everything.
    ensure!(object.is_null() || object.is_object(), "its conditions have an unexpected shape");
    ensure!(find.is_null() || find.is_object(), "its sort and search have an unexpected shape");
    let mut all = vec![];
    for (name, c) in object.as_object().into_iter().flatten() {
        condition(page, name, c, gone, &mut all)?;
    }
    let sort = find["sort"].as_str().unwrap_or("");
    let mut out = json!({"filter": {"all": all}, "q": find["q"].as_str().unwrap_or(""), "desc": find["direction"].as_str() == Some("DESC")});
    out["sort"] = match sort {
        "" => json!(if page == "scenes" { "date" } else if page == "markers" { "created_at" } else { "name" }),
        "date" | "created_at" | "updated_at" | "title" | "name" | "duration" | "birthdate" | "height" | "path" | "seconds" => json!(sort),
        "rating" => json!("my.rating"),
        "play_count" => json!("my.plays"),
        "last_played_at" => json!("my.last_played"),
        "o_counter" => json!("my.sparks"),
        "scenes_count" => json!("scenes"),
        s if s == "random" || s.starts_with("random_") => {
            // The number keeps the order the same while paging.
            out["seed"] = json!(s.strip_prefix("random_").and_then(|n| n.parse::<i64>().ok()).unwrap_or(0));
            json!("random")
        }
        s => bail!("sorting by {s}"),
    };
    Ok((page, out))
}

fn condition(page: &str, name: &str, c: &Value, gone: &HashSet<i64>, all: &mut Vec<Value>) -> Result<()> {
    let modifier = c["modifier"].as_str().unwrap_or("EQUALS");
    let not = |v: Value| json!({"not": v});
    let null = |f: &str| json!({"field": f, "op": "is_null"});
    let boolean = || match &c["value"] {
        Value::Bool(b) => Ok(*b),
        Value::String(s) if s == "true" || s == "false" => Ok(s == "true"),
        v => bail!("{name} has the value {v}"),
    };
    let field = match (page, name) {
        (_, "tags") => "tags",
        ("scenes", "performers") => "performers",
        ("scenes", "studios") => "studio",
        ("markers", "scene_tags") => "scene.tags",
        ("markers", "performers") => "scene.performers",
        ("tags" | "studios", "parents") => "parents",
        ("tags", "children") => "children",
        ("scenes", "organized") => { all.push(json!({"field": "organized", "op": "eq", "value": boolean()?})); return Ok(()); }
        (_, "filter_favorites" | "favorite") => { all.push(json!({"field": "my.favorite", "op": "eq", "value": boolean()?})); return Ok(()); }
        ("scenes", "video_codec" | "audio_codec") => {
            // Ours are whole words from a short list, so only a whole word can be kept exactly.
            let is = || match c["value"].as_str() { Some(w) if !w.trim().is_empty() => Ok(json!({"field": name, "op": "any", "value": [w.trim().to_lowercase()]})), _ => bail!("{name} has the value {}", c["value"]) };
            // Stash has nothing for a silent file, as for one that wasn't read. Here those are two things.
            let nothing = || if name == "audio_codec" { let unknown = null(name); json!({"any": [unknown, {"field": name, "op": "any", "value": [crate::index::SILENT]}]}) } else { null(name) };
            all.push(match modifier { "IS_NULL" => nothing(), "NOT_NULL" => not(nothing()), "EQUALS" => is()?, "NOT_EQUALS" => not(is()?), m => bail!("{name} {m}") });
            return Ok(());
        }
        (_, "stash_id_endpoint") => {
            let (at, id) = (c["value"]["endpoint"].as_str().unwrap_or(""), c["value"]["stashID"].as_str().unwrap_or(""));
            ensure!(id.is_empty() && !at.is_empty(), "{name} with a certain id");
            let has = json!({"field": "services", "op": "any", "value": [at]});
            all.push(match modifier { "IS_NULL" => not(has), "NOT_NULL" => has, m => bail!("{name} {m}") });
            return Ok(());
        }
        ("scenes", "is_missing") | ("performers", "is_missing") => {
            let f = match c["value"].as_str().or(c.as_str()).unwrap_or("") { f @ ("title" | "date" | "studio" | "performers" | "tags" | "cover" | "details" | "code" | "director" | "production_date" | "birthdate" | "country" | "height" | "measurements" | "image") => f, v => bail!("is_missing {v}") };
            all.push(null(match f { "image" => "picture", "height" => "height_cm", f => f }));
            return Ok(());
        }
        (p, "tag_count" | "performer_count" | "production_date" | "code" | "director") if p != "scenes" => bail!("{name}"),
        _ => return compare(name, modifier, &c["value"], all),
    };
    match modifier { "IS_NULL" => { all.push(null(field)); return Ok(()); } "NOT_NULL" => { all.push(not(null(field))); return Ok(()); } _ => {} }
    let v = &c["value"];
    let children = match v["depth"].as_i64().unwrap_or(0) { 0 => false, -1 => true, n => bail!("{name} down to {n} levels") };
    let ids = |v: &Value| -> Result<Vec<i64>> {
        ensure!(v.is_null() || v.is_array(), "{name} has items that aren't a list");
        v.as_array().into_iter().flatten().map(|x| {
            let id = x["id"].as_i64().or_else(|| x["id"].as_str().or(x.as_str()).and_then(|s| s.parse().ok()));
            let id = id.ok_or_else(|| anyhow::anyhow!("{name} has a value without an id"))?;
            ensure!(field != "tags" && field != "scene.tags" && field != "parents" || !gone.contains(&id), "it uses a tag that was left behind");
            Ok(id)
        }).collect()
    };
    let one = |ids: Vec<i64>| json!({"field": field, "op": "any", "value": ids, "children": children});
    let items = ids(if v.is_array() { v } else { &v["items"] })?;
    match modifier {
        "INCLUDES" if !items.is_empty() => all.push(one(items)),
        "INCLUDES_ALL" => all.extend(items.into_iter().map(|i| one(vec![i]))),
        "EXCLUDES" => all.extend(items.into_iter().map(|i| not(one(vec![i])))),
        "INCLUDES" => {}
        m => bail!("{name} {m}"),
    }
    all.extend(ids(&v["excluded"])?.into_iter().map(|i| not(one(vec![i]))));
    Ok(())
}

fn compare(name: &str, modifier: &str, value: &Value, all: &mut Vec<Value>) -> Result<()> {
    let (field, text) = match name {
        "rating100" => ("my.rating", false),
        "play_count" => ("my.plays", false),
        "o_counter" => ("my.sparks", false),
        "last_played_at" => ("my.last_played", false),
        "scene_count" => ("scenes", false),
        "height_cm" => ("height_cm", false),
        "age" => ("age", false),
        "performer_age" => ("age_at_scene", false),
        "duration" => ("duration", false),
        "bitrate" => ("bit_rate", false),
        "tag_count" | "performer_count" | "production_date" => (name, false),
        "code" | "director" => (name, true),
        "date" | "birthdate" | "death_date" | "created_at" | "updated_at" => (name, false),
        "title" | "name" | "details" | "path" | "country" | "gender" => (name, true),
        _ => bail!("{name}"),
    };
    // Some values come wrapped: {"value": {"value": 57, "value2": 60}}.
    let (a, b) = if value.is_object() { (&value["value"], &value["value2"]) } else { (value, &Value::Null) };
    let is = |op: &str, v: &Value| json!({"field": field, "op": op, "value": v});
    ensure!(matches!(modifier, "IS_NULL" | "NOT_NULL") || a.is_string() || a.is_number(), "{name} has the value {a}");
    all.push(match (modifier, text) {
        ("IS_NULL", _) => json!({"field": field, "op": "is_null"}),
        ("NOT_NULL", _) => json!({"not": {"field": field, "op": "is_null"}}),
        ("EQUALS", _) => is("eq", a),
        ("NOT_EQUALS", _) => json!({"not": is("eq", a)}),
        ("INCLUDES", true) => is("contains", a),
        ("EXCLUDES", true) => json!({"not": is("contains", a)}),
        ("GREATER_THAN", false) => is("gt", a),
        ("LESS_THAN", false) => is("lt", a),
        ("BETWEEN", false) if !b.is_null() => is("between", &json!([a, b])),
        ("NOT_BETWEEN", false) if !b.is_null() => json!({"not": is("between", &json!([a, b]))}),
        (m, _) => bail!("{name} {m}"),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_exactly_or_not_at_all() {
        let t = |mode: &str, f: Value, o: Value| translate(mode, &f, &o, &HashSet::from([9])).map(|(p, v)| (p, v["filter"]["all"].clone(), v["sort"].clone()));
        let tags = |m: &str, items: Value, out: Value, depth: i64| json!({"tags": {"modifier": m, "value": {"items": items, "excluded": out, "depth": depth}}});
        let (page, all, sort) = t("SCENES", json!({"sort": "random_42", "direction": "DESC"}), tags("INCLUDES_ALL", json!([{"id": "1", "label": "a"}, {"id": "2"}]), json!([{"id": "3"}]), -1)).unwrap();
        let any = |i: i64| json!({"field": "tags", "op": "any", "value": [i], "children": true});
        assert_eq!((page, sort), ("scenes", json!("random")));
        assert_eq!(all, json!([any(1), any(2), {"not": any(3)}]));
        assert_eq!(t("PERFORMERS", json!({"sort": "rating"}), json!({"rating100": {"modifier": "GREATER_THAN", "value": {"value": 57}}})).unwrap().1, json!([{"field": "my.rating", "op": "gt", "value": 57}]));
        assert_eq!(t("SCENES", json!({}), json!({"organized": {"modifier": "EQUALS", "value": "false"}})).unwrap().1, json!([{"field": "organized", "op": "eq", "value": false}]));
        assert!(t("SCENES", json!({}), tags("INCLUDES", json!([{"id": "9"}]), json!([]), 0)).is_err(), "a tag that is gone");
        assert!(t("SCENES", json!({}), tags("INCLUDES", json!([{"id": "1"}]), json!([]), 2)).is_err(), "some levels only");
        assert!(t("SCENES", json!({}), json!({"OR": {"title": {}}})).is_err());
        assert!(t("SCENES", json!({"sort": "bitrate"}), json!({})).is_err());
        assert!(t("IMAGES", json!({}), json!({})).is_err());
        assert!(t("SCENES", json!({}), json!([{"title": {"modifier": "EQUALS", "value": "a"}}])).is_err(), "conditions in a list");
        assert!(t("SCENES", json!(["date"]), json!({})).is_err(), "sort in a list");
        assert_eq!(t("SCENES", Value::Null, Value::Null).unwrap().1, json!([]), "nothing saved finds everything");
        assert!(t("SCENES", json!({}), tags("INCLUDES", json!({"id": "1"}), json!([]), 0)).is_err(), "items not in a list");
        assert!(t("SCENES", json!({}), tags("INCLUDES", json!([{"id": "1"}]), json!("3"), 0)).is_err(), "excluded not in a list");
    }
}
