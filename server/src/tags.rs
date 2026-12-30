//! Tags: all of them with what they are used for, each one's page, and tidying them: changing, merging, moving and deleting,
//! each as a run that can be undone.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::lookup::{self, Run};
use crate::problem::{Json, Path, Problem, R};
use crate::services;
use crate::App;
use anyhow::Result;
use axum::extract::State;
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> {
    OpenApiRouter::new().routes(routes!(list, add)).routes(routes!(one, edit, remove)).routes(routes!(look_up_tag)).routes(routes!(merge)).routes(routes!(merge_many)).routes(routes!(change_many)).routes(routes!(tidy)).routes(routes!(link))
}

#[derive(Serialize, ToSchema)]
pub struct TagCard {
    pub id: i64, pub name: String, /** For `/pictures/{hash}` */ pub picture: Option<String>, /** Other names */ pub aliases: Vec<String>,
    pub category: Option<String>, /** The category's group: `PEOPLE`, `SCENE` or `ACTION` on StashDB; none for your own */ pub group: Option<String>, /** Scenes you can see with it */ pub scenes: u64, /** Scenes with it or a tag below it */ pub total: u64,
    /** Moments with it, in scenes you can see */ pub moments: u64, pub performers: u64, /** Tags right above it */ pub parents: Vec<i64>, /** Tags right below it */ pub children: Vec<i64>,
}
#[derive(Serialize, ToSchema)]
pub struct Category { pub id: i64, pub name: String, pub group: Option<String>, /** Tags in it */ pub count: u64 }
#[derive(Serialize, ToSchema)]
pub struct Tags { pub tags: Vec<TagCard>, pub categories: Vec<Category> }

struct Rows { aliases: HashMap<i64, Vec<String>>, parents: HashMap<i64, Vec<i64>>, children: HashMap<i64, Vec<i64>>, category: HashMap<i64, i64>, categories: HashMap<i64, (String, Option<String>)> }
fn rows(c: &Connection) -> Result<Rows> {
    let mut r = Rows { aliases: HashMap::new(), parents: HashMap::new(), children: HashMap::new(), category: HashMap::new(), categories: HashMap::new() };
    for (i, a) in c.prepare_cached("SELECT item,alias FROM aliases WHERE kind='tag' ORDER BY alias")?.query_map([], |x| Ok((x.get::<_, i64>(0)?, x.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()? { r.aliases.entry(i).or_default().push(a); }
    for (p, ch) in c.prepare_cached("SELECT parent_id,child_id FROM tag_parents")?.query_map([], |x| Ok((x.get::<_, i64>(0)?, x.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()? {
        r.parents.entry(ch).or_default().push(p); r.children.entry(p).or_default().push(ch);
    }
    for (t, k) in c.prepare_cached("SELECT id,category_id FROM tags WHERE category_id IS NOT NULL")?.query_map([], |x| Ok((x.get::<_, i64>(0)?, x.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()? { r.category.insert(t, k); }
    for (k, n, g) in c.prepare_cached("SELECT id,name,grp FROM tag_categories")?.query_map([], |x| Ok((x.get::<_, i64>(0)?, x.get::<_, String>(1)?, x.get::<_, Option<String>>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()? { r.categories.insert(k, (n, g)); }
    Ok(r)
}
fn cards(a: &App, c: &Connection, who: &Who) -> Result<Tags> {
    let mut r = rows(c)?;
    let (moments, people) = a.index.tag_uses(c, &who.viewer)?;
    let all = a.index.tags(c, &who.viewer);
    // A tag this person can't see isn't below anything either.
    let seen: HashSet<i64> = all.iter().map(|t| t.0).collect();
    let near = |m: &HashMap<i64, Vec<i64>>, id: i64| m.get(&id).map(|x| x.iter().copied().filter(|i| seen.contains(i)).collect()).unwrap_or_default();
    let tags: Vec<TagCard> = all.into_iter().map(|(id, name, picture, scenes, total)| TagCard {
        aliases: r.aliases.remove(&id).unwrap_or_default(), category: r.category.get(&id).and_then(|k| r.categories.get(k).map(|x| x.0.clone())), group: r.category.get(&id).and_then(|k| r.categories.get(k).and_then(|x| x.1.clone())), moments: moments.get(&id).copied().unwrap_or(0),
        performers: people.get(&id).copied().unwrap_or(0), parents: near(&r.parents, id), children: near(&r.children, id), id, name, picture, scenes, total,
    }).collect();
    let mut n: HashMap<i64, u64> = HashMap::new();
    for t in &tags { if let Some(k) = r.category.get(&t.id) { *n.entry(*k).or_default() += 1; } }
    let mut categories: Vec<Category> = r.categories.into_iter().filter(|(id, _)| n.contains_key(id)).map(|(id, (name, group))| Category { count: n.get(&id).copied().unwrap_or(0), id, name, group }).collect();
    categories.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    Ok(Tags { tags, categories })
}

/// The permission of a plugin to ask for the tags, as the person it answers, and the question itself.
pub const READ: &str = "tags";
/// A new tag. Its id was never that of another one, also not of one that is gone: plugins keep things by it, and undoing brings a tag back with its own.
pub fn insert(c: &Connection, name: &str) -> Result<i64> {
    let id: i64 = c.prepare_cached("SELECT 1+max(ifnull((SELECT max(id) FROM tags),0),ifnull((SELECT max(item) FROM changes WHERE kind='tag' AND field='gone'),0))")?.query_row([], |r| r.get(0))?;
    c.prepare_cached("INSERT INTO tags(id,name,created_at,updated_at) VALUES(?1,?2,?3,?3)")?.execute(params![id, name, crate::db::now()])?;
    Ok(id)
}
/// What each tag that is gone was merged into. What was undone since doesn't count.
fn merged(c: &Connection) -> Result<HashMap<i64, i64>> {
    Ok(c.prepare_cached("SELECT x.item,x.after->>'into' FROM changes x JOIN runs r ON r.id=x.run_id WHERE x.kind='tag' AND x.field='gone' AND r.undone_at IS NULL AND NOT EXISTS(SELECT 1 FROM tags WHERE id=x.item) ORDER BY x.run_id")?
        .query_map([], |r| Ok((r.get(0)?, r.get::<_, Option<i64>>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?.into_iter().filter_map(|(a, b)| Some((a, b?))).collect())
}
pub const TREE: &str = "tags.tree";
/// The tags this person can see and what each is right under. The mark changes when any of it does.
pub fn tree(a: &App, who: &Who) -> Result<Value> {
    use sha2::{Digest, Sha256};
    let tags = a.db.read(|c| {
        let r = rows(c)?;
        let all = a.index.tags(c, &who.viewer);
        let seen: HashSet<i64> = all.iter().map(|t| t.0).collect();
        // Merged more than once: under the one that is left.
        let into = merged(c)?;
        let mut was: HashMap<i64, Vec<i64>> = HashMap::new();
        for from in into.keys() {
            let (mut at, mut steps) = (*from, 0);
            while let Some(n) = into.get(&at).filter(|_| steps < into.len()) { at = *n; steps += 1; }
            was.entry(at).or_default().push(*from);
        }
        let mut l: Vec<(i64, String, Vec<i64>, Vec<i64>)> = all.into_iter().map(|t| { let mut p: Vec<i64> = r.parents.get(&t.0).into_iter().flatten().copied().filter(|p| seen.contains(p)).collect(); p.sort_unstable(); let mut w = was.remove(&t.0).unwrap_or_default(); w.sort_unstable(); (t.0, t.1, p, w) }).collect();
        l.sort_unstable_by_key(|t| t.0);
        Ok(l)
    })?;
    let mark: String = Sha256::digest(serde_json::to_vec(&tags)?).iter().take(8).map(|b| format!("{b:02x}")).collect();
    Ok(json!({"mark": mark, "tags": tags.into_iter().map(|(id, name, parents, was)| { let mut t = json!({"id": id, "name": name, "parents": parents}); if !was.is_empty() { t["was"] = json!(was); } t }).collect::<Vec<_>>()}))
}

/// Every tag you can see, with how it is used and where it is in the tree. The list is sent whole: a library has a few thousand at most
#[utoipa::path(get, path = "/tags", tag = "Tags", responses((status = 200, body = Tags)))]
async fn list(State(a): S, who: Who) -> R<Json<Tags>> { blocking(move || Ok(Json(a.db.read(|c| cards(&a, c, &who))?))).await }

#[derive(Serialize, ToSchema)]
pub struct Named { pub id: i64, pub name: String }
#[derive(Serialize, ToSchema)]
pub struct Tag {
    #[serde(flatten)] pub card: TagCard, pub details: Option<String>, /** From the top of the tree down to it, along the first parent */ pub path: Vec<Named>,
    pub parent_names: Vec<Named>, pub child_names: Vec<Named>, pub can_edit: bool, /** The same tag on services it is linked to */ pub links: Vec<crate::runs::Matched>,
}
fn load(a: &App, who: &Who, id: i64) -> Result<Option<Tag>> {
    a.db.read(|c| {
        let all = cards(a, c, who)?;
        let names: HashMap<i64, &str> = all.tags.iter().map(|t| (t.id, t.name.as_str())).collect();
        let Some(card) = all.tags.iter().position(|t| t.id == id) else { return Ok(None) };
        let named = |l: &[i64]| -> Vec<Named> { let mut v: Vec<Named> = l.iter().filter_map(|i| Some(Named { id: *i, name: names.get(i)?.to_string() })).collect(); v.sort_by_key(|n| n.name.to_lowercase()); v };
        let by: HashMap<i64, &TagCard> = all.tags.iter().map(|t| (t.id, t)).collect();
        let mut path = vec![];
        let mut at = id;
        let mut been = HashSet::from([id]);
        while let Some(p) = by.get(&at).and_then(|t| t.parents.iter().min()).filter(|p| been.insert(**p)) { path.push(Named { id: *p, name: names.get(p).map(|x| x.to_string()).unwrap_or_default() }); at = *p; }
        path.reverse();
        let details: Option<String> = c.query_row("SELECT details FROM tags WHERE id=?1", [id], |r| r.get(0))?;
        let links = c.prepare_cached("SELECT service,id FROM external_ids WHERE kind='tag' AND item=?1 ORDER BY service")?.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?.into_iter().map(|(e, i)| crate::runs::Matched { service: crate::services::name(&e), page: crate::services::tag_page(&e, &i) }).collect();
        let (parent_names, child_names) = (named(&all.tags[card].parents), named(&all.tags[card].children));
        drop(by); drop(names);
        let mut cards = all.tags;
        let card = cards.swap_remove(card);
        Ok(Some(Tag { parent_names, child_names, details, path, can_edit: who.can_edit, links, card }))
    })
}
/// One tag: what it is, where it is in the tree, and how much it is used
#[utoipa::path(get, path = "/tags/{id}", tag = "Tags", params(("id" = i64, Path)), responses((status = 200, body = Tag)))]
async fn one(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<Tag>> { blocking(move || Ok(Json(found(load(&a, &who, id)?)?))).await }

fn double<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> { Ok(Some(Option::deserialize(d)?)) }
#[derive(Deserialize, ToSchema, Default)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"name": "Beach", "aliases": ["Seaside"], "parents": [3], "category": "Place"}))]
pub struct TagEdit {
    #[serde(default)] pub name: Option<String>, #[serde(default)] pub aliases: Option<Vec<String>>,
    /** Keep the previous name among the other names when renaming */ #[serde(default)] pub keep_old_name: bool,
    /** Confirm a merge into this tag if it has the proposed name. The other edits apply to that tag in the same run */ #[serde(default)] pub merge_into: Option<i64>,
    #[serde(default, deserialize_with = "double")] #[schema(value_type = Option<String>)] pub details: Option<Option<String>>,
    /** A category's name; a new name makes a category of your own. `null` takes it away */ #[serde(default, deserialize_with = "double")] #[schema(value_type = Option<String>)] pub category: Option<Option<String>>,
    /** Tags right above it */ #[serde(default)] pub parents: Option<Vec<i64>>, /** Tags right below it */ #[serde(default)] pub children: Option<Vec<i64>>,
}
#[derive(Serialize, ToSchema)]
pub struct TagsChanged { /** To undo it with `/runs/{id}/undo`; none if nothing changed */ pub run: Option<i64>, pub tags: Tags }

fn bad(field: &'static str, m: impl Into<String>) -> Problem { Problem::field(field, m) }
/// Tags below this one, at any depth.
fn below(c: &Connection, id: i64) -> Result<HashSet<i64>> {
    let mut all = HashSet::new();
    let mut todo = vec![id];
    let mut q = c.prepare_cached("SELECT child_id FROM tag_parents WHERE parent_id=?1")?;
    while let Some(t) = todo.pop() { for ch in q.query_map([t], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()? { if all.insert(ch) { todo.push(ch); } } }
    Ok(all)
}
fn exists(c: &Connection, id: i64) -> Result<bool> { Ok(c.prepare_cached("SELECT 1 FROM tags WHERE id=?1")?.exists([id])?) }
/// The category of that name, made if there is none: one of your own.
fn category(c: &Connection, name: &str) -> Result<i64> {
    if let Some(i) = c.query_row("SELECT id FROM tag_categories WHERE name=?1 COLLATE NOCASE ORDER BY service='own' LIMIT 1", [name], |r| r.get(0)).optional()? { return Ok(i); }
    c.execute("INSERT INTO tag_categories(service,external_id,name) VALUES('own',?1,?2)", params![name.to_lowercase(), name])?;
    Ok(c.last_insert_rowid())
}
/// Starts a run of tag changes as this person, and ends it: a run that changed nothing is not kept.
fn run_of(a: &App, who: &Who, what: &str, f: impl FnOnce(&Run) -> Result<()>) -> Result<Option<i64>> {
    let run = a.db.write(|c| {
        let id = lookup::new_run(c, Some(who.viewer.person), what)?;
        let me = format!("person {}", who.viewer.person);
        f(&Run { c, id, from: &me })?;
        if !c.prepare_cached("SELECT 1 FROM changes WHERE run_id=?1")?.exists([id])? { c.execute("DELETE FROM runs WHERE id=?1", [id])?; return Ok(None); }
        // Tag names are words scenes are found by.
        for s in c.prepare_cached("SELECT DISTINCT s.scene_id FROM changes x JOIN scene_tags s ON s.tag_id=x.item WHERE x.run_id=?1 AND x.kind='tag' AND x.field IN ('name','aliases')")?.query_map([id], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()? { crate::scenes::words_changed(c, s)?; }
        Ok(Some(id))
    })?;
    if run.is_some() { a.names_changed()?; }
    Ok(run)
}
fn edit_one(r: &Run, id: i64, b: TagEdit) -> Result<()> {
    let c = r.c;
    if let Some(n) = &b.name {
        let n = n.trim();
        if n.is_empty() || n.chars().count() > 200 { return Err(bad("name", "A name, of at most 200 characters").into()); }
        if c.prepare_cached("SELECT 1 FROM tags WHERE name=?1 COLLATE NOCASE AND id<>?2")?.exists(params![n, id])? { return Err(bad("name", "Another tag has this name. Merge them instead").into()); }
        r.set("tag", id, "name", json!(n))?;
    }
    if let Some(l) = b.aliases {
        if l.len() > 200 { return Err(bad("aliases", "at most 200").into()); }
        let name: String = c.query_row("SELECT name FROM tags WHERE id=?1", [id], |x| x.get(0))?;
        let mut all: Vec<String> = vec![];
        for x in l.iter().map(|x| x.trim()).filter(|x| !x.is_empty() && !x.eq_ignore_ascii_case(&name)) { if !all.iter().any(|y| y.eq_ignore_ascii_case(x)) { all.push(x.into()); } }
        all.sort_by_key(|x| x.to_lowercase());
        r.set("tag", id, "aliases", json!(all))?;
    }
    if let Some(d) = b.details { r.set("tag", id, "details", d.map(|d| d.trim().to_string()).filter(|d| !d.is_empty()).map_or(Value::Null, Value::from))?; }
    if let Some(k) = b.category {
        let k = match k.as_deref().map(str::trim).filter(|k| !k.is_empty()) { Some(k) if k.chars().count() > 100 => return Err(bad("category", "at most 100 characters").into()), Some(k) => json!(category(c, k)?), None => Value::Null };
        r.set("tag", id, "category_id", k)?;
    }
    // The tree stays a tree: nothing goes above what it is under, and nothing under what is above it.
    let mut under = below(c, id)?;
    if let Some(p) = b.parents {
        for x in &p { if *x == id || under.contains(x) { return Err(bad("parents", "A tag can't be above itself").into()); } if !exists(c, *x)? { return Err(bad("parents", "There is no such tag").into()); } }
        let mut p = p; p.sort(); p.dedup();
        r.set("tag", id, "parents", json!(p))?;
        under = below(c, id)?;
    }
    if let Some(ch) = b.children {
        let mut above: HashSet<i64> = HashSet::new();
        let mut todo = vec![id];
        let mut q = c.prepare_cached("SELECT parent_id FROM tag_parents WHERE child_id=?1")?;
        while let Some(t) = todo.pop() { for p in q.query_map([t], |x| x.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()? { if above.insert(p) { todo.push(p); } } }
        for x in &ch { if *x == id || above.contains(x) { return Err(bad("children", "A tag can't be below itself").into()); } if !exists(c, *x)? { return Err(bad("children", "There is no such tag").into()); } }
        let mut ch = ch; ch.sort(); ch.dedup();
        r.set("tag", id, "children", json!(ch))?;
    }
    let _ = under;
    Ok(())
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"name": "Beach"}))]
pub struct NewTag { pub name: String }
#[derive(Serialize, ToSchema)]
pub struct TagMade { pub id: i64, #[serde(flatten)] pub changed: TagsChanged }
/// Makes a tag that nothing has yet. It can be undone while nothing uses it
#[utoipa::path(post, path = "/tags", tag = "Tags", request_body = NewTag, responses((status = 200, body = TagMade)))]
async fn add(State(a): S, who: Who, Json(b): Json<NewTag>) -> R<Json<TagMade>> {
    who.must_edit()?;
    // They only know of tags that scenes in their libraries have, so it would be gone for them at once.
    if who.viewer.libraries.is_some() { return Err(Problem::forbidden("Someone who sees every library has to make a tag that no scene has yet")); }
    blocking(move || {
        let mut id = 0;
        let run = run_of(&a, &who, "New tag", |r| {
            if b.name.trim().is_empty() || b.name.trim().chars().count() > 200 { return Err(bad("name", "A name, of at most 200 characters").into()); }
            if r.c.prepare_cached("SELECT 1 FROM tags WHERE name=?1 COLLATE NOCASE")?.exists([b.name.trim()])? { return Err(bad("name", "There is a tag of this name already").into()); }
            id = crate::edit::by_name(r, "tags", &b.name)?;
            Ok(())
        })?;
        Ok(Json(TagMade { id, changed: TagsChanged { run, tags: a.db.read(|c| cards(&a, c, &who))? } }))
    }).await
}
/// Changes a tag: its name, other names, description, category and place in the tree. It can be undone
#[utoipa::path(patch, path = "/tags/{id}", tag = "Tags", params(("id" = i64, Path)), request_body = TagEdit, responses((status = 200, body = TagsChanged)))]
async fn edit(State(a): S, who: Who, Path(id): Path<i64>, Json(mut b): Json<TagEdit>) -> R<Json<TagsChanged>> {
    who.must_edit()?;
    blocking(move || {
        found(load(&a, &who, id)?)?;
        let run = run_of(&a, &who, if b.merge_into.is_some() { "Merge tags" } else { "Edit tag" }, |r| {
            let target = if let Some(into) = b.merge_into {
                if into == id || !a.index.tags(r.c, &who.viewer).iter().any(|t| t.0 == into) || !exists(r.c, id)? {
                    return Err(Problem::not_found().into());
                }
                if !r.c.prepare_cached("SELECT 1 FROM tags WHERE id=?1 AND name=?2 COLLATE NOCASE")?.exists(params![into, b.name.as_deref().map(str::trim)])? {
                    return Err(bad("name", "The other tag's name changed. Compare again").into());
                }
                take(r, id, Some(into))?;
                b.name = None;
                if let Some(aliases) = &mut b.aliases {
                    let existing: Vec<String> = serde_json::from_value(lookup::get(r.c, "tag", into, "aliases")?)?;
                    aliases.extend(existing.into_iter().filter(|x| !aliases.iter().any(|y| x.eq_ignore_ascii_case(y))).collect::<Vec<_>>());
                }
                into
            } else {
                if b.keep_old_name && b.name.is_some() {
                    let old = r.c.query_row("SELECT name FROM tags WHERE id=?1", [id], |x| x.get::<_, String>(0)).optional()?;
                    let old = found(old)?;
                    if b.aliases.is_none() { b.aliases = Some(serde_json::from_value(lookup::get(r.c, "tag", id, "aliases")?)?); }
                    let aliases = b.aliases.as_mut().unwrap();
                    if !aliases.iter().any(|x| x.eq_ignore_ascii_case(&old)) { aliases.push(old); }
                }
                id
            };
            edit_one(r, target, b)
        })?;
        Ok(Json(TagsChanged { run, tags: a.db.read(|c| cards(&a, c, &who))? }))
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"tags": [4, 5], "parent": 2}))]
pub struct ChangeMany {
    pub tags: Vec<i64>, /** Put them all under this tag as well */ #[serde(default)] pub parent: Option<i64>, /** Take them from under this tag */ #[serde(default)] pub leave: Option<i64>,
    /** Give them all this category; `null` takes it away */ #[serde(default, deserialize_with = "double")] #[schema(value_type = Option<String>)] pub category: Option<Option<String>>,
}
/// Changes many tags at once: puts them under a tag, takes them from under one, or gives them a category. One run, which can be undone
#[utoipa::path(post, path = "/tags/change", tag = "Tags", request_body = ChangeMany, responses((status = 200, body = TagsChanged)))]
async fn change_many(State(a): S, who: Who, Json(b): Json<ChangeMany>) -> R<Json<TagsChanged>> {
    who.must_edit()?;
    blocking(move || {
        let seen: HashSet<i64> = a.db.read(|c| Ok(a.index.tags(c, &who.viewer).into_iter().map(|t| t.0).collect()))?;
        if b.tags.is_empty() || b.tags.len() > 5000 || b.tags.iter().chain(&b.parent).chain(&b.leave).any(|t| !seen.contains(t)) { return Err(Problem::not_found().into()); }
        let run = run_of(&a, &who, "Edit tags", |r| {
            for t in &b.tags {
                let now: Vec<i64> = lookup::get(r.c, "tag", *t, "parents")?.as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
                let parents = (b.parent.is_some() || b.leave.is_some()).then(|| now.iter().copied().filter(|p| Some(*p) != b.leave).chain(b.parent).collect::<BTreeSet<i64>>().into_iter().collect());
                edit_one(r, *t, TagEdit { parents, category: b.category.clone(), ..Default::default() })?;
            }
            Ok(())
        })?;
        Ok(Json(TagsChanged { run, tags: a.db.read(|c| cards(&a, c, &who))? }))
    }).await
}

/// Everything about a tag that goes when it does, so that undoing it puts all of it back.
#[derive(Serialize, Deserialize, Default)]
struct Gone {
    name: String, sort_name: Option<String>, details: Option<String>, picture: Option<String>, category_id: Option<i64>, category_at: Option<i64>, created_at: i64, updated_at: i64,
    aliases: Vec<String>, parents: Vec<i64>, children: Vec<i64>, scenes: Vec<i64>, performers: Vec<i64>, marker_tags: Vec<i64>, markers: Vec<i64>, external: Vec<(String, String)>,
    /** Merged into it */ into: Option<i64>, /** What the one it went into got from it, and didn't have */ got_scenes: Vec<i64>, got_performers: Vec<i64>, got_marker_tags: Vec<i64>, got_children: Vec<i64>, got_parents: Vec<i64>,
    /** Its examples, whole: they go with it, or to the one it went into */ #[serde(default)] examples: Vec<crate::merge::Row>,
    /** What people picked between it and another tag */ #[serde(default)] picks: Vec<crate::picks::Was>,
}
fn ids(c: &Connection, sql: &str, id: i64) -> Result<Vec<i64>> { Ok(c.prepare_cached(sql)?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?) }
/// Takes a tag away, into another one or not, and notes all of it in the run.
fn take(r: &Run, id: i64, into: Option<i64>) -> Result<String> {
    let c = r.c;
    let mut g: Gone = c.query_row("SELECT name,sort_name,details,picture,category_id,category_at,created_at,updated_at FROM tags WHERE id=?1", [id], |x| Ok(Gone {
        name: x.get(0)?, sort_name: x.get(1)?, details: x.get(2)?, picture: x.get(3)?, category_id: x.get(4)?, category_at: x.get(5)?, created_at: x.get(6)?, updated_at: x.get(7)?, ..Default::default() }))?;
    g.aliases = c.prepare_cached("SELECT alias FROM aliases WHERE kind='tag' AND item=?1")?.query_map([id], |x| x.get(0))?.collect::<rusqlite::Result<_>>()?;
    g.parents = ids(c, "SELECT parent_id FROM tag_parents WHERE child_id=?1", id)?;
    g.children = ids(c, "SELECT child_id FROM tag_parents WHERE parent_id=?1", id)?;
    g.scenes = ids(c, "SELECT scene_id FROM scene_tags WHERE tag_id=?1", id)?;
    g.performers = ids(c, "SELECT performer_id FROM performer_tags WHERE tag_id=?1", id)?;
    g.marker_tags = ids(c, "SELECT marker_id FROM marker_tags WHERE tag_id=?1", id)?;
    g.markers = ids(c, "SELECT id FROM markers WHERE tag_id=?1", id)?;
    g.external = c.prepare_cached("SELECT service,id FROM external_ids WHERE kind='tag' AND item=?1")?.query_map([id], |x| Ok((x.get(0)?, x.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    g.examples = crate::merge::rows(c, "SELECT * FROM tag_examples WHERE tag_id=?1", id)?;
    g.picks = crate::picks::goes(c, "tag", id, into)?;
    if let Some(t) = into {
        g.into = Some(t);
        // A picture both have stays as the one that stays has it.
        c.execute("DELETE FROM tag_examples WHERE tag_id=?2 AND gone_at IS NOT NULL AND picture IN (SELECT picture FROM tag_examples WHERE tag_id=?1 AND gone_at IS NULL)", [id, t])?;
        c.execute("UPDATE OR IGNORE tag_examples SET tag_id=?2 WHERE tag_id=?1", [id, t])?;
        let have = |sql: &str| -> Result<HashSet<i64>> { Ok(ids(c, sql, t)?.into_iter().collect()) };
        let (s, p, m) = (have("SELECT scene_id FROM scene_tags WHERE tag_id=?1")?, have("SELECT performer_id FROM performer_tags WHERE tag_id=?1")?, have("SELECT marker_id FROM marker_tags WHERE tag_id=?1")?);
        let (ch, pa) = (have("SELECT child_id FROM tag_parents WHERE parent_id=?1")?, have("SELECT parent_id FROM tag_parents WHERE child_id=?1")?);
        g.got_scenes = g.scenes.iter().copied().filter(|x| !s.contains(x)).collect();
        g.got_performers = g.performers.iter().copied().filter(|x| !p.contains(x)).collect();
        g.got_marker_tags = g.marker_tags.iter().copied().filter(|x| !m.contains(x)).collect();
        // What is below the one taken away comes below the one it goes into, unless that would make a loop.
        let up = { let mut u: HashSet<i64> = HashSet::from([t]); let mut todo = vec![t]; while let Some(x) = todo.pop() { for p in ids(c, "SELECT parent_id FROM tag_parents WHERE child_id=?1", x)? { if u.insert(p) { todo.push(p); } } } u };
        let down = below(c, t)?;
        g.got_children = g.children.iter().copied().filter(|x| !ch.contains(x) && !up.contains(x)).collect();
        g.got_parents = g.parents.iter().copied().filter(|x| !pa.contains(x) && *x != t && !down.contains(x)).collect();
        for x in &g.got_scenes { c.execute("INSERT OR IGNORE INTO scene_tags VALUES(?1,?2)", [*x, t])?; }
        for x in &g.got_performers { c.execute("INSERT OR IGNORE INTO performer_tags VALUES(?1,?2)", [*x, t])?; }
        for x in &g.got_marker_tags { c.execute("INSERT OR IGNORE INTO marker_tags VALUES(?1,?2)", [*x, t])?; }
        for x in &g.got_children { c.execute("INSERT OR IGNORE INTO tag_parents VALUES(?1,?2)", [t, *x])?; }
        for x in &g.got_parents { c.execute("INSERT OR IGNORE INTO tag_parents VALUES(?1,?2)", [*x, t])?; }
        c.execute("UPDATE markers SET tag_id=?2 WHERE tag_id=?1", [id, t])?;
        // Its names find the one it went into.
        let mut add: Vec<Value> = std::iter::once(&g.name).chain(&g.aliases).map(|x| json!(x)).collect();
        add.dedup();
        r.more("tag", t, "aliases", add)?;
        for (s, x) in &g.external { c.execute("INSERT OR IGNORE INTO external_ids(kind,item,service,id) VALUES('tag',?1,?2,?3)", params![t, s, x])?; }
    }
    let name = g.name.clone();
    r.note("tag", id, "gone", &serde_json::to_value(&g)?, &json!({"into": into}))?;
    c.execute("DELETE FROM aliases WHERE kind='tag' AND item=?1", [id])?;
    c.execute("DELETE FROM external_ids WHERE kind='tag' AND item=?1", [id])?;
    c.execute("DELETE FROM sources WHERE kind='tag' AND item=?1", [id])?;
    c.execute("DELETE FROM tags WHERE id=?1", [id])?;
    Ok(name)
}
/// Undoing a tag that was taken away: it comes back as it was, and what the one it went into got from it goes.
pub fn restore(c: &Connection, run: i64, id: i64, before: &str) -> Result<()> {
    let g: Gone = serde_json::from_str(before)?;
    // A new tag of the same name since then keeps it; this one comes back with a mark.
    let free = !c.prepare_cached("SELECT 1 FROM tags WHERE name=?1 COLLATE NOCASE")?.exists([&g.name])?;
    let name = if free { g.name.clone() } else { format!("{} (back)", g.name) };
    let cat = match g.category_id { Some(k) if c.prepare_cached("SELECT 1 FROM tag_categories WHERE id=?1")?.exists([k])? => Some(k), _ => None };
    c.execute("INSERT INTO tags(id,name,sort_name,details,picture,category_id,category_at,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![id, name, g.sort_name, g.details, g.picture, cat, g.category_at, g.created_at, g.updated_at])?;
    for x in &g.aliases { c.execute("INSERT OR IGNORE INTO aliases VALUES('tag',?1,?2)", params![id, x])?; }
    for x in &g.parents { c.execute("INSERT OR IGNORE INTO tag_parents SELECT ?1,?2 WHERE EXISTS(SELECT 1 FROM tags WHERE id=?1)", [*x, id])?; }
    for x in &g.children { c.execute("INSERT OR IGNORE INTO tag_parents SELECT ?1,?2 WHERE EXISTS(SELECT 1 FROM tags WHERE id=?2)", [id, *x])?; }
    for x in &g.scenes { c.execute("INSERT OR IGNORE INTO scene_tags SELECT ?1,?2 WHERE EXISTS(SELECT 1 FROM scenes WHERE id=?1)", [*x, id])?; }
    for x in &g.performers { c.execute("INSERT OR IGNORE INTO performer_tags SELECT ?1,?2 WHERE EXISTS(SELECT 1 FROM performers WHERE id=?1)", [*x, id])?; }
    for x in &g.marker_tags { c.execute("INSERT OR IGNORE INTO marker_tags SELECT ?1,?2 WHERE EXISTS(SELECT 1 FROM markers WHERE id=?1 AND tags_after_run<?3)", [*x, id, run])?; }
    for x in &g.markers { c.execute("UPDATE markers SET tag_id=?2 WHERE id=?1 AND tag_id IS ?3 AND tags_after_run<?4", params![x, id, g.into, run])?; }
    for (s, x) in &g.external { c.execute("INSERT OR IGNORE INTO external_ids(kind,item,service,id) VALUES('tag',?1,?2,?3)", params![id, s, x])?; }
    if let Some(t) = g.into {
        for x in &g.got_scenes { c.execute("DELETE FROM scene_tags WHERE scene_id=?1 AND tag_id=?2", [*x, t])?; }
        for x in &g.got_performers { c.execute("DELETE FROM performer_tags WHERE performer_id=?1 AND tag_id=?2", [*x, t])?; }
        for x in &g.got_marker_tags { c.execute("DELETE FROM marker_tags WHERE marker_id=?1 AND tag_id=?2 AND EXISTS(SELECT 1 FROM markers WHERE id=?1 AND tags_after_run<?3)", [*x, t, run])?; }
        for x in &g.got_children { c.execute("DELETE FROM tag_parents WHERE parent_id=?1 AND child_id=?2", [t, *x])?; }
        for x in &g.got_parents { c.execute("DELETE FROM tag_parents WHERE parent_id=?1 AND child_id=?2", [*x, t])?; }
        for (s, x) in &g.external { c.execute("DELETE FROM external_ids WHERE kind='tag' AND item=?1 AND service=?2 AND id=?3", params![t, s, x])?; }
    }
    for e in &g.examples {
        c.execute("DELETE FROM tag_examples WHERE id=?1 AND tag_id IS ?2", params![e["id"].as_i64(), g.into])?;
        crate::merge::insert(c, "tag_examples", e)?;
    }
    crate::picks::back(c, "tag", id, g.into, &g.picks)?;
    for s in &g.scenes { crate::scenes::words_changed(c, *s)?; }
    Ok(())
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"into": 2, "tags": [7, 9]}))]
pub struct Merge {
    /** The tag that stays */ pub into: i64, /** Those that go into it */ pub tags: Vec<i64>,
    /** Also link the one that stays to this tag on a service, and give it that name */ #[serde(default)] pub link: Option<LinkTo>,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkTo { pub endpoint: String, pub id: String }
/// Merges tags into one: their scenes, moments, performers and place in the tree go to the one that stays, and their names
/// become its other names. It can be undone
#[utoipa::path(post, path = "/tags/merge", tag = "Tags", request_body = Merge, responses((status = 200, body = TagsChanged)))]
async fn merge(State(a): S, who: Who, Json(b): Json<Merge>) -> R<Json<TagsChanged>> { merge_all(a, who, vec![b]).await }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Merges { pub merges: Vec<Merge> }
/// Many merges at once, in the order given, as one run that can be undone. A tag an earlier one took away is left out
#[utoipa::path(post, path = "/tags/merge-many", tag = "Tags", request_body = Merges, responses((status = 200, body = TagsChanged)))]
async fn merge_many(State(a): S, who: Who, Json(b): Json<Merges>) -> R<Json<TagsChanged>> { merge_all(a, who, b.merges).await }
async fn merge_all(a: Arc<App>, who: Who, merges: Vec<Merge>) -> R<Json<TagsChanged>> {
    who.must_edit()?;
    blocking(move || {
        let seen: HashSet<i64> = a.db.read(|c| Ok(a.index.tags(c, &who.viewer).into_iter().map(|t| t.0).collect()))?;
        if merges.is_empty() || merges.len() > 1000 { return Err(bad("merges", "From one to a thousand").into()); }
        let mut all = vec![];
        for b in merges {
            let mut from: Vec<i64> = b.tags.into_iter().filter(|t| *t != b.into).collect();
            from.sort(); from.dedup();
            if from.is_empty() || from.len() > 500 { return Err(bad("tags", "Choose other tags than the one that stays").into()); }
            if !seen.contains(&b.into) || from.iter().any(|t| !seen.contains(t)) { return Err(Problem::not_found().into()); }
            all.push((b.into, from, b.link));
        }
        let run = run_of(&a, &who, "Merge tags", |r| {
            for (into, from, link) in &all {
                if !exists(r.c, *into)? { continue; }
                for t in from { if exists(r.c, *t)? { take(r, *t, Some(*into))?; } }
                if let Some(l) = link { link_one(r, &Link { tag: *into, endpoint: l.endpoint.clone(), id: l.id.clone() }, true)?; }
            }
            Ok(())
        })?;
        Ok(Json(TagsChanged { run, tags: a.db.read(|c| cards(&a, c, &who))? }))
    }).await
}
/// Deletes a tag. Scenes, moments and performers lose it; the tags below it stay. It can be undone
#[utoipa::path(delete, path = "/tags/{id}", tag = "Tags", params(("id" = i64, Path)), responses((status = 200, body = TagsChanged)))]
async fn remove(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<TagsChanged>> {
    who.must_edit()?;
    blocking(move || {
        found(load(&a, &who, id)?)?;
        let run = run_of(&a, &who, "Delete tag", |r| take(r, id, None).map(|_| ()))?;
        Ok(Json(TagsChanged { run, tags: a.db.read(|c| cards(&a, c, &who))? }))
    }).await
}

/// A tag as a service has it.
#[derive(Serialize, ToSchema, Clone)]
pub struct TheirTag { #[schema(example = "StashDB")] pub service: String, /** Its address, to link to it */ pub endpoint: String, pub id: String, pub name: String, pub category: Option<String>, pub description: Option<String>, /** Its page there */ pub page: Option<String> }
/// Tags that may need tidying, in groups of the same kind.
#[derive(Serialize, ToSchema)]
pub struct Untidy {
    /** `same`: these look like one tag · `theirs`: the service has these as one tag · `maybe`: one is the other with a word
    such as girl or sex · `alias`: another tag's other name is this one's name · `link`: the service has it, by its name or an
    other name, and it isn't linked · `renamed`: linked, but named otherwise there · `unused` · `once`: one scene · `loop`:
    above themselves · `loose`: nothing above or below · `uncategorized` · `also`: a service without categories, such as
    ThePornDB, has a tag of this name, and it isn't linked there. Those are only linked, never merged or renamed. The tag to keep comes first */ pub kind: String,
    pub tags: Vec<i64>, /** For `theirs`, `link`, `renamed` and `also`: the tag on the service */ pub to: Option<TheirTag>,
}
/// A service's list of tags, as read.
#[derive(Serialize, ToSchema)]
pub struct Listed { pub service: String, /** Tags it has */ pub tags: u64, /** When it was read, in seconds since 1970 */ pub at: Option<i64> }
#[derive(Serialize, ToSchema)]
pub struct Tidy { pub found: Vec<Untidy>, /** The services with a key, whose tags are compared with yours */ pub services: Vec<Listed>, /** Their lists are being read */ pub working: bool }
/// A name as it is compared: lower case, without spaces or marks, and without an s at the end.
fn key(name: &str) -> String {
    let k: String = name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    if let Some(x) = k.strip_suffix("ies").filter(|x| x.len() > 2) { return format!("{x}y"); }
    if let Some(x) = k.strip_suffix("es").filter(|x| ["ch", "sh", "x", "z", "ss"].iter().any(|e| x.ends_with(e))) { return x.to_string(); }
    match k.strip_suffix('s') { Some(x) if x.len() > 2 && !x.ends_with('s') => x.to_string(), _ => k }
}
/// Words that often make a second tag for the same thing: Goth Girl is Goth.
const FILLER: [&str; 18] = ["girl", "girls", "woman", "women", "guy", "guys", "man", "men", "boy", "boys", "sex", "scene", "scenes", "play", "porn", "fetish", "action", "style"];
fn core(name: &str) -> Option<String> {
    let words: Vec<String> = name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
    let left: Vec<&String> = words.iter().filter(|w| !FILLER.contains(&w.as_str())).collect();
    (left.len() < words.len() && !left.is_empty()).then(|| key(&left.into_iter().cloned().collect::<String>()))
}
/// A service's tag. Only services whose tags have categories, such as StashDB, shape names and merges; the others are only linked to.
struct Known { shapes: bool, endpoint: String, service: String, id: String, name: String, aliases: Vec<String>, category: Option<String>, description: Option<String> }
impl Known { fn theirs(&self) -> TheirTag { TheirTag { service: self.service.clone(), endpoint: self.endpoint.clone(), id: self.id.clone(), name: self.name.clone(), category: self.category.clone(), description: self.description.clone(), page: crate::services::tag_page(&self.endpoint, &self.id) } } }
/// The tags of the services with a key, in their order.
fn known(a: &App, clients: &[services::Client]) -> Result<(Vec<Known>, Vec<Listed>)> {
    a.db.read(|c| {
        let mut all = vec![];
        let mut listed = vec![];
        for client in clients {
            let e = &client.endpoint;
            let l: Vec<Known> = c.prepare_cached("SELECT s.id,s.name,s.aliases,k.name,s.description FROM service_tags s LEFT JOIN tag_categories k ON k.id=s.category_id WHERE s.service=?1")?.query_map([e], |r| Ok(Known {
                shapes: false, endpoint: e.clone(), service: crate::services::name(e).to_string(), id: r.get(0)?, name: r.get(1)?, aliases: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(), category: r.get(3)?, description: r.get(4)? }))?.collect::<rusqlite::Result<_>>()?;
            let at = c.prepare_cached("SELECT at FROM service_lists WHERE service=?1 AND what='tags'")?.query_row([e], |r| r.get(0)).optional()?;
            let shapes = l.iter().any(|k| k.category.is_some());
            let l: Vec<Known> = l.into_iter().map(|k| Known { shapes, ..k }).collect();
            listed.push(Listed { service: crate::services::name(e).to_string(), tags: l.len() as u64, at });
            all.extend(l);
        }
        Ok((all, listed))
    })
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct TagLookUp { /** Other words to search for. By default uses links, then the tag's names */ words: Option<String> }

#[derive(Serialize, ToSchema)]
struct TagMatch {
    #[serde(flatten)] tag: TheirTag,
    aliases: Vec<String>,
}

/// Finds entries for one tag using the service's cached tag list, reading it if needed. At most 50
#[utoipa::path(post, path = "/tags/{id}/look-up", tag = "Tags", params(("id" = i64, Path)), request_body = TagLookUp, responses((status = 200, body = Vec<TagMatch>)))]
async fn look_up_tag(State(a): S, who: Who, Path(id): Path<i64>, Json(b): Json<TagLookUp>) -> R<Json<Vec<TagMatch>>> {
    who.must_edit()?;
    blocking(move || {
        let tag = found(load(&a, &who, id)?)?;
        let words = b.words.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_lowercase);
        if words.as_ref().is_some_and(|s| s.chars().count() > 300) { return Err(bad("words", "At most 300 characters").into()); }
        let mut clients = services::clients(&a)?;
        if clients.is_empty() { return Err(Problem::new(StatusCode::CONFLICT, "no_service", "No service has a key yet. An administrator can add one under Settings, Metadata").into()); }
        let links: Vec<(String, String)> = a.db.read(|c| Ok(c.prepare_cached("SELECT service,id FROM external_ids WHERE kind='tag' AND item=?1")?
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?))?;
        let has_link = |c: &services::Client| links.iter().any(|(endpoint, _)| endpoint == &c.endpoint);
        let linked = words.is_none() && clients.iter().any(has_link);
        if linked { clients.retain(has_link); }
        let (mut entries, lists) = known(&a, &clients)?;
        if lists.iter().any(|l| l.at.is_none()) {
            let mut error = None;
            for (client, _) in clients.iter().zip(lists).filter(|(_, l)| l.at.is_none()) {
                if let Err(e) = lookup::read_tags(&a, client) { error = Some(e); }
            }
            (entries, _) = known(&a, &clients)?;
            if let Some(e) = error.filter(|_| entries.is_empty()) {
                return Err(Problem::new(StatusCode::BAD_GATEWAY, "service_down", e.to_string()).into());
            }
        }
        let names: HashSet<String> = std::iter::once(&tag.card.name).chain(&tag.card.aliases).map(|s| key(s)).filter(|s| !s.is_empty()).collect();
        let mut hits: Vec<_> = entries.into_iter().filter(|e| {
            if linked { return links.iter().any(|(endpoint, id)| endpoint == &e.endpoint && id == &e.id); }
            std::iter::once(&e.name).chain(&e.aliases).any(|s| match &words {
                Some(w) => s.to_lowercase().contains(w),
                None => names.contains(&key(s)),
            })
        }).collect();
        // A short word is in very many names. Those that are just that word come first.
        hits.sort_by_key(|e| words.as_ref().is_some_and(|w| !std::iter::once(&e.name).chain(&e.aliases).any(|s| s.to_lowercase() == *w)));
        hits.truncate(50);
        Ok(Json(hits.into_iter().map(|e| TagMatch { tag: e.theirs(), aliases: e.aliases }).collect()))
    }).await
}
/// What may need tidying: tags that look the same or are one tag on StashDB, tags to link to it, unused ones, loops in the
/// tree and the like. Only what you can see
#[utoipa::path(get, path = "/tags/tidy", tag = "Tags", responses((status = 200, body = Tidy)))]
async fn tidy(State(a): S, who: Who) -> R<Json<Tidy>> {
    who.must_edit()?;
    blocking(move || {
        let all = a.db.read(|c| cards(&a, c, &who))?.tags;
        let (theirs, services) = known(&a, &services::clients(&a)?)?;
        let working = a.work.now.lock().unwrap().values().any(|n| n.kind == "categories");
        let by: HashMap<i64, &TagCard> = all.iter().map(|t| (t.id, t)).collect();
        // Their tags by name first, then by other names: a name says more.
        let mut named: HashMap<String, usize> = HashMap::new();
        for (i, t) in theirs.iter().enumerate().filter(|(_, t)| t.shapes) { named.entry(key(&t.name)).or_insert(i); }
        let mut aka: HashMap<String, usize> = HashMap::new();
        for (i, t) in theirs.iter().enumerate().filter(|(_, t)| t.shapes) { for x in &t.aliases { aka.entry(key(x)).or_insert(i); } }
        let at: HashMap<(&str, &str), usize> = theirs.iter().enumerate().map(|(i, t)| ((t.endpoint.as_str(), t.id.as_str()), i)).collect();
        let linked: Vec<(i64, String, String)> = a.db.read(|c| Ok(c.prepare("SELECT item,service,id FROM external_ids WHERE kind='tag'")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?))?;
        let mut link_of: HashMap<i64, usize> = HashMap::new();
        for (t, e, id) in &linked { if let Some(i) = at.get(&(e.as_str(), id.as_str())).filter(|i| theirs[**i].shapes) { link_of.entry(*t).or_insert(*i); } }
        let linked_any: HashSet<i64> = linked.iter().filter(|(_, e, _)| theirs.iter().any(|k| k.shapes && &k.endpoint == e)).map(|x| x.0).collect();
        // Services that only link: a tag of the same name there, for tags not linked to it yet.
        let mut plain: HashMap<(&str, String), usize> = HashMap::new();
        for (i, t) in theirs.iter().enumerate().filter(|(_, t)| !t.shapes) { plain.entry((t.endpoint.as_str(), key(&t.name))).or_insert(i); }
        let ends: Vec<&str> = { let mut v: Vec<&str> = theirs.iter().filter(|t| !t.shapes).map(|t| t.endpoint.as_str()).collect(); v.dedup(); v };
        let on: HashSet<(i64, &str)> = linked.iter().map(|(t, e, _)| (*t, e.as_str())).collect();
        let mut only_links = vec![];
        for t in &all { for e in &ends {
            if on.contains(&(t.id, *e)) { continue; }
            if let Some(i) = std::iter::once(&t.name).chain(&t.aliases).find_map(|x| plain.get(&(*e, key(x)))) { only_links.push((t.id, *i)); }
        } }
        // What each tag is there: what it is linked to, or else what has its name.
        let mut target: HashMap<i64, usize> = HashMap::new();
        let mut out = vec![];
        let mut links = vec![];
        for t in &all {
            if let Some(i) = link_of.get(&t.id) { target.insert(t.id, *i); continue; }
            if linked_any.contains(&t.id) { continue; }
            let keys: Vec<String> = std::iter::once(&t.name).chain(&t.aliases).map(|x| key(x)).collect();
            if let Some(i) = keys.iter().find_map(|k| named.get(k)).or_else(|| keys.iter().find_map(|k| aka.get(k))) { target.insert(t.id, *i); links.push((t.id, *i)); }
        }
        let mut grouped: Vec<BTreeSet<i64>> = vec![];
        let keep_first = |l: &mut Vec<i64>, name: Option<&str>| l.sort_by_key(|i| { let t = by[i]; (!link_of.contains_key(i), Some(t.name.as_str()) != name, std::cmp::Reverse(t.scenes), t.id) });
        let mut by_key: HashMap<String, Vec<i64>> = HashMap::new();
        for t in &all { by_key.entry(key(&t.name)).or_default().push(t.id); }
        let mut same: Vec<Vec<i64>> = by_key.values().filter(|l| l.len() > 1).cloned().collect();
        for l in &mut same { keep_first(l, None); grouped.push(l.iter().copied().collect()); }
        same.sort_by_key(|l| (std::cmp::Reverse(l.iter().map(|i| by[i].scenes).sum::<u64>()), l[0]));
        out.extend(same.into_iter().map(|tags| Untidy { kind: "same".into(), tags, to: None }));
        let mut one: HashMap<usize, Vec<i64>> = HashMap::new();
        for (t, i) in &target { one.entry(*i).or_default().push(*t); }
        let mut theirs_l: Vec<(usize, Vec<i64>)> = one.into_iter().filter(|(_, l)| l.len() > 1).collect();
        theirs_l.retain(|(_, l)| { let s: BTreeSet<i64> = l.iter().copied().collect(); !grouped.contains(&s) });
        for (i, l) in &mut theirs_l { keep_first(l, Some(&theirs[*i].name)); grouped.push(l.iter().copied().collect()); }
        theirs_l.sort_by_key(|(_, l)| (std::cmp::Reverse(l.iter().map(|i| by[i].scenes).sum::<u64>()), l[0]));
        out.extend(theirs_l.into_iter().map(|(i, tags)| Untidy { kind: "theirs".into(), tags, to: Some(theirs[i].theirs()) }));
        let keyed: HashMap<String, i64> = all.iter().map(|t| (key(&t.name), t.id)).collect();
        let mut maybe: Vec<Vec<i64>> = vec![];
        for t in &all {
            let Some(o) = core(&t.name).and_then(|k| keyed.get(&k)).filter(|o| **o != t.id) else { continue };
            let pair: BTreeSet<i64> = [*o, t.id].into();
            if grouped.iter().any(|g| pair.is_subset(g)) || target.get(o).is_some_and(|x| target.get(&t.id) == Some(x)) { continue; }
            maybe.push(vec![*o, t.id]);
        }
        maybe.sort_by_key(|l| (std::cmp::Reverse(by[&l[0]].scenes + by[&l[1]].scenes), l[0], l[1]));
        out.extend(maybe.into_iter().map(|tags| Untidy { kind: "maybe".into(), tags, to: None }));
        let names: HashMap<String, i64> = all.iter().map(|t| (t.name.to_lowercase(), t.id)).collect();
        for t in &all { for x in &t.aliases { if let Some(o) = names.get(&x.to_lowercase()).filter(|o| **o != t.id) { out.push(Untidy { kind: "alias".into(), tags: vec![t.id, *o], to: None }); } } }
        links.sort_by_key(|(t, _)| (std::cmp::Reverse(by[t].scenes), *t));
        out.extend(links.iter().map(|(t, i)| Untidy { kind: "link".into(), tags: vec![*t], to: Some(theirs[*i].theirs()) }));
        only_links.sort_by_key(|(t, _)| (std::cmp::Reverse(by[t].scenes), *t));
        out.extend(only_links.iter().map(|(t, i)| Untidy { kind: "also".into(), tags: vec![*t], to: Some(theirs[*i].theirs()) }));
        let mut renamed: Vec<(i64, usize)> = link_of.iter().filter(|(t, i)| by.get(t).is_some_and(|x| x.name != theirs[**i].name)).map(|(t, i)| (*t, *i)).collect();
        renamed.sort_by_key(|(t, _)| (std::cmp::Reverse(by[t].scenes), *t));
        out.extend(renamed.into_iter().map(|(t, i)| Untidy { kind: "renamed".into(), tags: vec![t], to: Some(theirs[i].theirs()) }));
        let one = |k: &str, f: &dyn Fn(&TagCard) -> bool| -> Option<Untidy> { let l: Vec<i64> = all.iter().filter(|t| f(t)).map(|t| t.id).collect(); (!l.is_empty()).then(|| Untidy { kind: k.into(), tags: l, to: None }) };
        let kids: HashMap<i64, &Vec<i64>> = all.iter().map(|t| (t.id, &t.children)).collect();
        let looped = |t: &TagCard| { let mut seen = HashSet::new(); let mut todo = t.children.clone(); while let Some(x) = todo.pop() { if x == t.id { return true; } if seen.insert(x) { todo.extend(kids.get(&x).into_iter().flat_map(|v| v.iter())); } } false };
        out.extend([
            one("unused", &|t| t.total == 0 && t.moments == 0 && t.performers == 0 && t.children.is_empty()),
            one("once", &|t| t.scenes == 1 && t.total == 1),
            one("loop", &looped),
            one("loose", &|t| t.parents.is_empty() && t.children.is_empty()),
            one("uncategorized", &|t| t.category.is_none()),
        ].into_iter().flatten());
        Ok(Json(Tidy { found: out, services, working }))
    }).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Link { pub tag: i64, /** The service's address */ pub endpoint: String, /** The tag's id there */ pub id: String }
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"links": [{"tag": 4, "endpoint": "https://stashdb.org/graphql", "id": "x1"}], "names": true}))]
pub struct Links { pub links: Vec<Link>, /** Also take the name it has there; its own becomes an other name */ #[serde(default)] pub names: bool }
/// Links tags to the same tags on a service whose list was read, and gives them its category, and with `names` its name.
/// One run, which can be undone
#[utoipa::path(post, path = "/tags/link", tag = "Tags", request_body = Links, responses((status = 200, body = TagsChanged)))]
async fn link(State(a): S, who: Who, Json(b): Json<Links>) -> R<Json<TagsChanged>> {
    who.must_edit()?;
    blocking(move || {
        let seen: HashSet<i64> = a.db.read(|c| Ok(a.index.tags(c, &who.viewer).into_iter().map(|t| t.0).collect()))?;
        if b.links.is_empty() || b.links.len() > 5000 || b.links.iter().any(|l| !seen.contains(&l.tag)) { return Err(Problem::not_found().into()); }
        let run = run_of(&a, &who, "Link tags", |r| { for l in &b.links { link_one(r, l, b.names)?; } Ok(()) })?;
        Ok(Json(TagsChanged { run, tags: a.db.read(|c| cards(&a, c, &who))? }))
    }).await
}
fn link_one(r: &Run, l: &Link, names: bool) -> Result<()> {
    let Some((name, cat)) = r.c.prepare_cached("SELECT name,category_id FROM service_tags WHERE service=?1 AND id=?2")?.query_row(params![l.endpoint, l.id], |x| Ok((x.get::<_, String>(0)?, x.get::<_, Option<i64>>(1)?))).optional()? else { return Err(bad("links", "That service has no such tag").into()) };
    let now: Vec<String> = lookup::get(r.c, "tag", l.tag, "services")?.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
    let mut ids: Vec<String> = now.into_iter().filter(|x| !x.starts_with(&format!("{} ", l.endpoint))).chain([format!("{} {}", l.endpoint, l.id)]).collect();
    ids.sort();
    r.set("tag", l.tag, "services", json!(ids))?;
    if let Some(k) = cat { r.set("tag", l.tag, "category_id", json!(k))?; }
    let was: String = r.c.query_row("SELECT name FROM tags WHERE id=?1", [l.tag], |x| x.get(0))?;
    // Another tag of that name keeps it: those are merged, not renamed. A service without categories names nothing.
    let shapes = r.c.prepare_cached("SELECT 1 FROM service_tags WHERE service=?1 AND category_id IS NOT NULL")?.exists([&l.endpoint])?;
    if names && shapes && was != name && !r.c.prepare_cached("SELECT 1 FROM tags WHERE name=?1 COLLATE NOCASE AND id<>?2")?.exists(params![name, l.tag])? {
        let aka: Vec<Value> = lookup::get(r.c, "tag", l.tag, "aliases")?.as_array().cloned().unwrap_or_default();
        let mut aka: Vec<String> = aka.iter().filter_map(|x| x.as_str().map(String::from)).filter(|x| !x.eq_ignore_ascii_case(&name)).collect();
        if !was.eq_ignore_ascii_case(&name) { aka.push(was); }
        aka.sort_by_key(|x| x.to_lowercase());
        r.set("tag", l.tag, "name", json!(name))?;
        r.set("tag", l.tag, "aliases", json!(aka))?;
    }
    Ok(())
}
