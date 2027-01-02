//! Pages a plugin makes (docs/v1/plugin-pages.md). A plugin hands over blocks of data, never code, and Alcova draws them.
//! Things are named by ID, so their names, links and who may see them are Alcova's own, looked up each time a page is shown.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::problem::{Json, Path, Problem, R};
use crate::scenes::{Card, cards};
use crate::{App, index::Viewer};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use axum::extract::State;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub const KIND: &str = "pages";
const MOST_PAGES: usize = 8;
const MOST_SECTIONS: usize = 20;
const MOST_BLOCKS: usize = 10;
const MOST_ROWS: usize = 60;
const MOST_POINTS: usize = 60;
const MOST_BYTES: usize = 256 << 10;

/// A page of a plugin's
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PluginPage)]
pub struct Page { #[schema(example = "insights")] pub id: String, #[schema(example = "Insights")] pub name: String, #[serde(default)] pub about: String, pub sections: Vec<Section> }
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PageSection)]
pub struct Section { #[serde(default)] pub title: String, #[serde(default)] pub about: String, pub blocks: Vec<Block> }
/// How a number is written
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
#[schema(as = PageUnit)]
pub enum Unit { Count, /** 0 to 1, shown as a percentage */ Share, /** Seconds since 1970. Only in `numbers` */ Date }
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "snake_case")]
#[schema(as = PageThingKind)]
pub enum Kind { Performer, Studio, Tag }
impl Kind { fn plural(self) -> &'static str { match self { Self::Performer => "performers", Self::Studio => "studios", Self::Tag => "tags" } } }
/// Something in the library. Its name is Alcova's
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PageThing)]
pub struct Thing { pub kind: Kind, pub id: i64, /** Never the plugin's to say */ #[serde(default, skip_serializing_if = "String::is_empty")] pub name: String }
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
#[schema(as = PageTone)]
pub enum Tone { Good, Bad }

/// One part of a page
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
#[serde(tag = "block", rename_all = "snake_case", deny_unknown_fields)]
#[schema(as = PageBlock)]
pub enum Block {
    Text { text: String },
    /// Single numbers, each with a word
    Numbers { numbers: Vec<Number> },
    /// A bar per row, or one for each of two series, on one scale
    Bars { unit: Unit, /** What the bars are, one or two */ series: Vec<String>, rows: Vec<BarRow> },
    /// A small line per row, on one scale
    Lines { unit: Unit, /** What each point is, such as a quarter */ points: Vec<String>, rows: Vec<LineRow> },
    /// From one number to another
    Changes { unit: Unit, rows: Vec<ChangeRow> },
    /// Names beside each other
    Things { #[serde(default)] title: String, #[serde(default)] tone: Option<Tone>, things: Vec<ThingRow> },
    /// Cards of scenes
    Scenes { scenes: Vec<SceneRow> },
}
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PageNumber)]
pub struct Number { #[schema(example = "Plays")] pub label: String, pub value: f64, pub unit: Unit }
/// A row is about a `thing` or has a `label`, never both
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PageBarRow)]
pub struct BarRow { #[serde(default)] pub thing: Option<Thing>, #[serde(default)] pub label: String, /** One for each of the series */ pub values: Vec<f64>, #[serde(default)] pub note: String }
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PageLineRow)]
pub struct LineRow { #[serde(default)] pub thing: Option<Thing>, #[serde(default)] pub label: String, /** One for each of the points. Null where it can't tell */ pub values: Vec<Option<f64>>, /** The number beside the line */ #[serde(default)] pub value: Option<f64>, #[serde(default)] pub note: String }
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PageChangeRow)]
pub struct ChangeRow { #[serde(default)] pub thing: Option<Thing>, #[serde(default)] pub label: String, pub from: f64, pub to: f64 }
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PageThingRow)]
pub struct ThingRow { pub thing: Thing, #[serde(default)] pub note: String }
#[derive(Serialize, Deserialize, ToSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PageSceneRow)]
pub struct SceneRow { pub id: i64, #[serde(default)] pub note: String }

// What comes in ------------------------------------------------------------------------------------

fn line(what: &str, s: &str, least: usize, most: usize) -> Result<()> {
    let n = s.trim().chars().count();
    ensure!(n >= least && s.chars().count() <= most && !s.chars().any(char::is_control), "{what} must be one line of {least} to {most} characters");
    Ok(())
}
fn some(what: &str, n: usize, most: usize) -> Result<()> { ensure!((1..=most).contains(&n), "{what} has {n}, not 1 to {most}"); Ok(()) }
fn number(unit: Unit, v: f64) -> Result<()> {
    let most = match unit { Unit::Count => 1e12, Unit::Share => 1.0, Unit::Date => 1e11 };
    ensure!(v.is_finite() && (0.0..=most).contains(&v), "{v} isn't a number from 0 to {most}");
    Ok(())
}
fn unnamed(t: &Thing) -> Result<()> { ensure!(t.name.is_empty(), "A thing's name is Alcova's to give"); Ok(()) }
fn named(thing: &Option<Thing>, label: &str) -> Result<()> {
    if let Some(t) = thing { unnamed(t)?; }
    ensure!(thing.is_some() == label.is_empty(), "A row needs a thing or a label, not both");
    line("A row's label", label, 0, 60)
}
fn block(b: &Block) -> Result<()> {
    let undated = |u: Unit| -> Result<()> { ensure!(u != Unit::Date, "Dates are only for numbers"); Ok(()) };
    match b {
        Block::Text { text } => ensure!((1..=600).contains(&text.trim().chars().count()) && !text.chars().any(|c| c.is_control() && c != '\n'), "A text must be 1 to 600 characters"),
        Block::Numbers { numbers } => { some("A block of numbers", numbers.len(), 12)?; for n in numbers { line("A number's label", &n.label, 1, 40)?; number(n.unit, n.value)?; } }
        Block::Bars { unit, series, rows } => {
            undated(*unit)?; some("A block of bars", rows.len(), MOST_ROWS)?; some("The series of bars", series.len(), 2)?;
            for s in series { line("A series", s, 1, 40)?; }
            for r in rows { named(&r.thing, &r.label)?; line("A note", &r.note, 0, 80)?; ensure!(r.values.len() == series.len(), "A row has {} bars for {} series", r.values.len(), series.len()); for v in &r.values { number(*unit, *v)?; } }
        }
        Block::Lines { unit, points, rows } => {
            undated(*unit)?; some("A block of lines", rows.len(), MOST_ROWS)?; some("The points of lines", points.len(), MOST_POINTS)?;
            for p in points { line("A point", p, 1, 40)?; }
            for r in rows { named(&r.thing, &r.label)?; line("A note", &r.note, 0, 80)?; ensure!(r.values.len() == points.len(), "A line has {} values for {} points", r.values.len(), points.len()); for v in r.values.iter().flatten().chain(&r.value) { number(*unit, *v)?; } }
        }
        Block::Changes { unit, rows } => { undated(*unit)?; some("A block of changes", rows.len(), MOST_ROWS)?; for r in rows { named(&r.thing, &r.label)?; number(*unit, r.from)?; number(*unit, r.to)?; } }
        Block::Things { title, things, .. } => { line("A block's title", title, 0, 60)?; some("A block of things", things.len(), MOST_ROWS)?; for t in things { unnamed(&t.thing)?; line("A note", &t.note, 0, 80)?; } }
        Block::Scenes { scenes } => {
            some("A block of scenes", scenes.len(), MOST_ROWS)?;
            let mut had = HashSet::new();
            for s in scenes { ensure!(had.insert(s.id), "A block has a scene twice"); line("A note", &s.note, 0, 80)?; }
        }
    }
    Ok(())
}
/// Whether all pages keep to the rules.
pub fn check(pages: &[Page]) -> Result<()> {
    ensure!(pages.len() <= MOST_PAGES, "It made {} pages, more than {MOST_PAGES}", pages.len());
    let mut ids = HashSet::new();
    for p in pages {
        ensure!((1..=40).contains(&p.id.len()) && p.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "A page's id must be 1 to 40 lowercase letters, digits and dashes");
        ensure!(ids.insert(&p.id), "It made two pages called {}", p.id);
        let here = |e: anyhow::Error| anyhow::anyhow!("The page {}: {e}", p.id);
        line("Its name", &p.name, 1, 40).map_err(here)?;
        line("What it is about", &p.about, 0, 300).map_err(here)?;
        some("The list of sections", p.sections.len(), MOST_SECTIONS).map_err(here)?;
        for s in &p.sections {
            line("A section's title", &s.title, 0, 60).map_err(here)?;
            line("What a section is about", &s.about, 0, 300).map_err(here)?;
            some("A section's list of blocks", s.blocks.len(), MOST_BLOCKS).map_err(here)?;
            for b in &s.blocks { block(b).map_err(here)?; }
        }
        ensure!(serde_json::to_string(p)?.len() <= MOST_BYTES, "The page {} is larger than {} KB", p.id, MOST_BYTES >> 10);
    }
    Ok(())
}
/// Takes the place of all pages the plugin made for this person before.
pub fn keep(c: &Connection, plugin: &str, who: i64, pages: &[Page]) -> Result<()> {
    c.execute("DELETE FROM plugin_pages WHERE profile_id=?1 AND plugin=?2", params![who, plugin])?;
    for (i, p) in pages.iter().enumerate() {
        c.execute("INSERT INTO plugin_pages(profile_id,plugin,id,place,name,body) VALUES(?1,?2,?3,?4,?5,?6)", params![who, plugin, p.id, i as i64, p.name.trim(), serde_json::to_string(p)?])?;
    }
    Ok(())
}

// What goes out ------------------------------------------------------------------------------------

/// A page a plugin made for you
#[derive(Serialize, ToSchema, Debug, PartialEq)]
pub struct MyPage { #[schema(example = "curator")] pub plugin: String, #[schema(example = "insights")] pub id: String, #[schema(example = "Insights")] pub name: String }
// Counts and shares can't be taken apart by scene. So pages made when a person saw other libraries don't show at all.
const MINE: &str = "FROM plugin_pages g JOIN plugin_people p USING(profile_id,plugin) JOIN plugins l ON l.id=g.plugin WHERE g.profile_id=?1 AND l.state='on' AND instr(p.made_from,?2)>0 AND EXISTS(SELECT 1 FROM json_each(l.granted,'$.adds') WHERE value='pages')";
/// How what a plugin's work was made from says which libraries the person saw.
pub fn access(who: &Viewer) -> String { format!("/{:?}/", who.libraries) }
pub fn mine(c: &Connection, who: &Viewer) -> Result<Vec<MyPage>> {
    Ok(c.prepare_cached(&format!("SELECT g.plugin,g.id,g.name {MINE} ORDER BY g.plugin,g.place"))?.query_map(params![who.profile, access(who)], |r| Ok(MyPage { plugin: r.get(0)?, id: r.get(1)?, name: r.get(2)? }))?.collect::<rusqlite::Result<_>>()?)
}
/// Keeps the rows about things this person sees, and gives those their names.
struct Names(HashMap<(Kind, i64), String>);
impl Names {
    fn of(a: &App, c: &Connection, who: &Viewer, p: &Page) -> Result<Self> {
        let mut want: HashMap<Kind, HashSet<i64>> = HashMap::new();
        let mut add = |t: &Thing| { want.entry(t.kind).or_default().insert(t.id); };
        for b in p.sections.iter().flat_map(|s| &s.blocks) {
            match b {
                Block::Bars { rows, .. } => rows.iter().filter_map(|r| r.thing.as_ref()).for_each(&mut add),
                Block::Lines { rows, .. } => rows.iter().filter_map(|r| r.thing.as_ref()).for_each(&mut add),
                Block::Changes { rows, .. } => rows.iter().filter_map(|r| r.thing.as_ref()).for_each(&mut add),
                Block::Things { things, .. } => things.iter().map(|r| &r.thing).for_each(&mut add),
                Block::Text { .. } | Block::Numbers { .. } | Block::Scenes { .. } => {}
            }
        }
        let mut names = HashMap::new();
        for (kind, mut ids) in want {
            if !who.sees_all() { ids = a.index.known(c, who, kind.plural(), &ids); }
            let mut q = c.prepare_cached(match kind { Kind::Performer => "SELECT name FROM performers WHERE id=?1", Kind::Studio => "SELECT name FROM studios WHERE id=?1", Kind::Tag => "SELECT name FROM tags WHERE id=?1" })?;
            for id in ids { if let Some(n) = q.query_row([id], |r| r.get(0)).optional()? { names.insert((kind, id), n); } }
        }
        Ok(Self(names))
    }
    fn give(&self, t: &mut Thing) -> bool { match self.0.get(&(t.kind, t.id)) { Some(n) => { t.name.clone_from(n); true } None => false } }
    fn row(&self, t: &mut Option<Thing>) -> bool { t.as_mut().is_none_or(|t| self.give(t)) }
}
#[derive(Serialize, ToSchema)]
struct ShownPage { page: Page, /** The plugin's name */ #[schema(example = "Curator")] by: String, /** When what it is made from was read */ at: i64, /** The cards its blocks name by ID */ scenes: Vec<Card> }
/// A page a plugin made for you
///
/// It is a list of sections, each with blocks to draw: text, numbers, bars, lines, changes, names and scenes. What you can't
/// see is left out, and the names are the library's. Only you get your pages. `GET /me` lists them.
#[utoipa::path(get, path = "/me/pages/{plugin}/{page}", tag = "Me", params(("plugin" = String, Path), ("page" = String, Path)), responses((status = 200, body = ShownPage), (status = 404, description = "It isn't there")))]
async fn page(State(a): S, who: Who, Path((plugin, id)): Path<(String, String)>) -> R<Json<ShownPage>> {
    blocking(move || {
        let row: Option<(String, i64)> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT g.body,p.made_at {MINE} AND g.plugin=?3 AND g.id=?4"))?.query_row(params![who.profile, access(&who.viewer), plugin, id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))?;
        let Some((body, at)) = row else { return Err(Problem::not_found().into()) };
        let mut page: Page = serde_json::from_str(&body)?;
        let by = crate::plugins::called(&a, &plugin);
        a.db.read(|c| {
            let names = Names::of(&a, c, &who.viewer, &page)?;
            let ids: Vec<i64> = page.sections.iter().flat_map(|s| &s.blocks).flat_map(|b| if let Block::Scenes { scenes } = b { scenes.iter().map(|s| s.id).collect() } else { vec![] }).collect::<HashSet<_>>().into_iter().collect();
            let may = a.index.seen(&who.viewer, ids);
            let scenes = cards(&a, c, &who, &may)?;
            let may: HashSet<i64> = scenes.iter().map(|s| s.id).collect();
            for s in &mut page.sections {
                s.blocks.retain_mut(|b| match b {
                    Block::Text { .. } | Block::Numbers { .. } => true,
                    Block::Bars { rows, .. } => { rows.retain_mut(|r| names.row(&mut r.thing)); !rows.is_empty() }
                    Block::Lines { rows, .. } => { rows.retain_mut(|r| names.row(&mut r.thing)); !rows.is_empty() }
                    Block::Changes { rows, .. } => { rows.retain_mut(|r| names.row(&mut r.thing)); !rows.is_empty() }
                    Block::Things { things, .. } => { things.retain_mut(|r| names.give(&mut r.thing)); !things.is_empty() }
                    Block::Scenes { scenes } => { scenes.retain(|s| may.contains(&s.id)); !scenes.is_empty() }
                });
            }
            page.sections.retain(|s| !s.blocks.is_empty());
            Ok(ShownPage { page, by, at, scenes })
        })
    }).await.map(Json)
}
pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(page)) }
