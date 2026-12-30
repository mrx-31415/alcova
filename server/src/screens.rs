//! Interactive pages plugins describe (docs/v1/plugin-screens.md): what someone can choose, which questions Alcova answers
//! from that, and what shows. A plugin gives no code and isn't asked anything: all of it is worked out here, as the person
//! who asks, so a client only draws and says what was pressed.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::plugin_api::{self, Requests};
use crate::plugins::{self, Manifest, plain_name};
use crate::problem::{Json, Path, Problem, R};
use crate::scenes::{self, Card, SceneQuery};
use crate::{App, visual_api as visual};
use anyhow::{Context, Result, bail, ensure};
use axum::extract::State;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub const KIND: &str = "screens";
const MOST_SCREENS: usize = 8;
const MOST_BYTES: u64 = 64 << 10;
const MOST_TIMES: usize = 32;
/// Things a block shows at a time.
const SHOWN: usize = 24;
/// How far it goes on.
const DEEPEST: usize = 100_000;

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(show)).routes(routes!(learn)) }

// What a plugin writes ----------------------------------------------------------------------------

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    pub id: String, pub name: String, #[serde(default)] pub about: String, shape: Shape,
    /// How it is drawn in the menu, and where it is offered
    #[serde(default)] icon: Option<Icon>,
    #[serde(default)] values: BTreeMap<String, Kind>, #[serde(default)] sources: BTreeMap<String, Source>,
    /// Instead of `main` while a source has nothing to go by
    #[serde(default)] start: Vec<Block>, #[serde(default)] controls: Vec<Block>, main: Vec<Block>,
    #[serde(default)] offers: Vec<Offer>,
}
/// What kind of page it is. A client decides how that looks on its screen
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
#[schema(as = ScreenShape)]
pub enum Shape { /** Only `main` */ Read, /** Controls, and results that follow them */ Explore, /** One thing after another to answer about. Its few controls stay small, above it */ Review }
/// A picture a page or an action goes with, for each client to draw in its own way
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
#[schema(as = ScreenIcon)]
pub enum Icon { /** What two things share */ Alike, /** A tag that was looked at */ Label, History, Heart, Moment, Scene, Person, Tag, Studio, Collection, Search, Chart, Plus, Minus }
#[derive(Deserialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Kind {
    /// Times in scenes, each a moment or a stretch
    Times { #[serde(default = "sixteen")] most: usize },
    SceneFilter,
    Choice { of: Vec<Choice>, /** The first of them if left out */ #[serde(default)] first: Option<String> },
    /// One of what a request of the plugin lists, kept by its id
    Listed(Listed),
}
/// Where a list to choose from is: a request of the plugin that needs no input, the list in its answer, and in each its id and name.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PluginList)]
pub struct Listed { /** The plugin's request, asked with `{}` */ #[schema(example = "classes")] ask: String, /** The list in the answer */ #[schema(example = "classes")] list: String, /** What to keep of each */ #[schema(example = "class")] id: String, /** What to show of each */ #[schema(example = "name")] name: String,
    /** The request that adds one, with `request` and what it is called under `name` */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "save-class")] new: Option<String>,
    /** Where each says which of Alcova's tags it stands for, if any. People then choose from the tags too, and `new` also gets this */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "tag")] tag: Option<String>,
    /** Where each says what it is under, by id */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "parents")] parents: Option<String>,
    /** The request that says which tag one stands for, with `request`, the id and the tag, or null for none */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "link-class")] link: Option<String>,
    /** Where each says that someone chose it to stand for no tag. `link` takes it too, with null for the tag */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "alone")] alone: Option<String>,
    /** Where each has a few words about it, to show beside its name */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "note")] note: Option<String>,
    /** The request that says whether one of `marks` is so, with `request`, the id and the field of the mark */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "mark-class")] mark: Option<String>,
    /** What can be said of each with a yes or a no, at most 4 */ #[serde(default, skip_serializing_if = "Vec::is_empty")] marks: Vec<Mark>,
    /** Where each has its version, which goes with every change to it */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "revision")] revision: Option<String>,
    /** Where each has how much was said of it, as numbers by word */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "counts")] counts: Option<String>,
    /** Where each has its description */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "about")] about: Option<String>,
    /** The request that changes the name and the description, with `request`, the id, both of them and the version */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "save-class")] edit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] away: Option<Away>, #[serde(default, skip_serializing_if = "Option::is_none")] join: Option<Join>,
    #[serde(default, skip_serializing_if = "Option::is_none")] apart: Option<Apart> }
/// How one is put away without losing what was said of it.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PluginAway)]
struct Away { /** The request, with `request`, the id, the version and `field` as yes or no */ #[schema(example = "retire-class")] ask: String, /** Where each says that it is away. The list also gives those when it gets this as yes */ #[schema(example = "retired")] field: String }
/// Which of a list can't be so at the same time, so that a yes to one is a no to the other.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PluginApart)]
struct Apart { /** The request, with `request`, the id, the version and `with`, the ids of all it can't be together with */ #[schema(example = "keep-apart")] ask: String, /** Where each has those ids. The plugin sees to it that both say so */ #[schema(example = "apart")] field: String }
/// How two become one. Each request gets the ids as `from` and `into`, and with a version `fromRevision` and `intoRevision`.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PluginJoin)]
struct Join { /** Says what would happen: how many answers are `moved`, and on how many pictures the two `disagree` */ #[schema(example = "preview-join")] preview: String, /** Does it, also with `request`, and gives a `receipt` */ #[schema(example = "join-classes")] ask: String, /** Takes it back, with `request` and `receipt` */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "undo")] undo: Option<String> }
/// The requests of a plugin for what someone answered before.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = AnswerRequests)]
struct Given { /** What was answered, some at a time */ list: String, /** What can be said, for the names */ choices: String, save: String, /** Takes a change back */ #[serde(default, skip_serializing_if = "Option::is_none")] undo: Option<String> }
/// Another page of the same plugin, opened with one thing of a list chosen.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = ScreenOpens)]
struct Opens { #[schema(example = "Train it")] name: String, /** The page's id */ #[schema(example = "train")] screen: String, /** Its value to set */ #[schema(example = "class")] value: String }
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PluginMark)]
struct Mark { /** Where each says whether it is so */ #[schema(example = "detail")] field: String, /** The switch's name */ #[schema(example = "A detail of something else")] name: String }
/// The requests of a plugin that a review uses. docs/v1/plugin-screens.md says what each takes and gives.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = ReviewRequests)]
struct Asks { /** What to show, a few at a time */ next: String, /** What can be said about each */ choices: String, save: String, /** Not now */ #[serde(default, skip_serializing_if = "Option::is_none")] skip: Option<String>, #[serde(default, skip_serializing_if = "Option::is_none")] undo: Option<String>, /** Puts a part of what is shown on a button of what is likely */ #[serde(default, skip_serializing_if = "Option::is_none")] picture: Option<String> }
/// The requests of a plugin that learns from answers and is examined on what it learned. docs/v1/plugin-screens.md says what each takes and gives.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = ExamRequests)]
struct Exams { /** Every time it learned, and every exam */ list: String, /** Begins to learn */ start: String, /** Goes on for a moment */ step: String, stop: String, /** Chooses the pictures of an exam */ draw: String, /** The next pictures of it */ next: String, answer: String, undo: String, result: String,
    /** For two things that look alike: people say which it is in pictures the plugin chose, to find out where it goes wrong */ #[serde(default, skip_serializing_if = "Option::is_none")] compare: Option<Compares>,
    /** A short round about two things that get mixed up. It learns from these answers */ #[serde(default, skip_serializing_if = "Option::is_none")] pair: Option<Pairs> }
/// The requests of a plugin that finds scenes for a tag, for someone to say about each whether it gets the tag. The plugin only suggests: Alcova
/// puts the tag on as the change of whoever said so. docs/v1/plugin-screens.md says what each takes and gives.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = SuggestRequests)]
struct Suggests { /** How far it is, and which tag it is for */ list: String, /** Begins to look */ start: String, /** Goes on for a moment */ step: String, stop: String, /** The next scenes */ next: String, /** Told after the tag was put on, or when it won't be */ decide: String, undo: String,
    /** Those that got the tag, for a second look at which of the tags below it fits */ #[serde(default, skip_serializing_if = "Option::is_none")] added: Option<String>,
    /** Looks for more after all were looked at. A find says in `more` whether it can */ #[serde(default, skip_serializing_if = "Option::is_none")] more: Option<String> }
/// The requests for one comparison of two things that look alike. A run says in `answers.apart` which others it can be compared with.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = CompareRequests)]
struct Compares { /** Chooses the pictures, or gives the comparison that was begun */ start: String, next: String, answer: String, undo: String, result: String }
/// The requests for a short round of pictures about two things that get mixed up, whose answers count as those of the person for both.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = PairRequests)]
struct Pairs { /** The newest round, which others it can be about, and whether there can be one more */ list: String, /** Chooses the pictures, or gives the round that was begun */ start: String, next: String, answer: String, undo: String, result: String }
/// A choice of a review that is one short round instead of picture after picture: it looks under two tags for one thing or another that it can't be
/// together with, shows what came once, and ends.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = ReviewAgainst)]
struct Against { /** What of `next_with` it goes with */ #[schema(example = "order")] by: String, /** And at which value */ #[schema(value_type = String, example = "round")] is: Value, /** The request for the list, asked with `{}` */ #[schema(example = "classes")] ask: String, #[schema(example = "classes")] list: String, #[schema(example = "class")] id: String, #[schema(example = "name")] name: String, /** Where each has the ids of those it can't be together with */ #[schema(example = "apart")] field: String,
    /** Where each has the ids of what it is under. The tags of those are where it looks, unless someone chooses others */ #[schema(example = "parents")] parents: String, #[schema(example = "tag")] tag: String,
    /** The request that chooses the pictures, once */ #[schema(example = "draw-round")] draw: String, /** Where it takes the other one */ #[schema(example = "against")] send: String, /** Where it takes the two tags */ #[schema(example = "tags")] tags: String }
/// How a review says where its pictures come from, for a plugin that has little to go by at first and learns from the answers.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = ReviewStart)]
struct Start {
    /** Where `next` says how it found what it gives */ #[schema(example = "mode")] mode: String,
    /** What to call each way */ #[schema(example = json!({"tags": "Tagged scenes", "alike": "Similar pictures"}))] names: BTreeMap<String, String>,
    /** The ways from before anything was learned. After a yes the client asks again, and what waited goes when there is better */ #[schema(example = json!(["tags"]))] first: Vec<String>,
    /** The ways that say something better comes in a moment */ #[serde(default)] soon: Vec<String>,
    /** Where `next` takes the ids of tags to look under first, and says which it used. Left out it chooses itself, and `[]` is none */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "tags")] tags: Option<String>,
    /** What to do, shown until something was learned */ #[serde(default, skip_serializing_if = "Option::is_none")] #[schema(example = "Find one clear example")] say: Option<String>,
}
fn sixteen() -> usize { 16 }
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Choice { name: String, value: Value }
#[derive(Deserialize, Clone, Debug)]
#[serde(tag = "ask", deny_unknown_fields)]
enum Source {
    #[serde(rename = "visual.search")] Visual { like: String, #[serde(default)] unlike: Option<String>, #[serde(default)] filter: Option<String> },
    #[serde(rename = "scenes")] Scenes { /** What someone chose */ #[serde(default)] filter: Option<String>, /** What always counts, with choices in it */ #[serde(default, rename = "where")] always: Option<Value>, #[serde(default)] sort: Option<String>, #[serde(default)] desc: bool },
}
#[derive(Deserialize, Clone, Debug)]
#[serde(tag = "block", rename_all = "snake_case", deny_unknown_fields)]
enum Block {
    Text { text: String },
    Chosen { title: String, of: String },
    Filter { title: String, of: String },
    Choice { title: String, of: String },
    Moments { of: String, #[serde(default)] more: Vec<Action> },
    Scenes { of: String },
    Pick { title: String, of: String },
    Review { ask: Asks, /** How a choice's id is called in `choices` */ #[serde(default = "choice")] key: String, /** What goes with every request, from the page's values */ #[serde(default)] with: BTreeMap<String, String>, /** Choices that only go with `next`, such as an order */ #[serde(default)] next_with: BTreeMap<String, String>, #[serde(default)] against: Option<Against>, #[serde(default)] start: Option<Start>, /** Where `choices`, `save`, `skip` and `undo` say how far it is */ #[serde(default)] tally: Option<String> },
    List { title: String, of: String, #[serde(default)] opens: Option<Opens> },
    Exam { ask: Exams, #[serde(default = "choice")] key: String, with: BTreeMap<String, String> },
    Suggest { ask: Suggests, #[serde(default = "choice")] key: String, with: BTreeMap<String, String> },
    Answers { ask: Given, #[serde(default = "choice")] key: String, with: BTreeMap<String, String>, /** Where the answer to `list` has them */ at: String, /** The words to look at, one at a time */ says: Vec<String>, /** Goes with `list` as `order` */ #[serde(default)] order: Option<String> },
}
fn choice() -> String { "choice".into() }
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Action { name: String, #[serde(default)] icon: Option<Icon>, r#do: Do, to: String }
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Do { Add }
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Offer { r#in: Vec<Place>, name: String, /** The value that starts with what it was pressed on */ set: BTreeMap<String, Here> }
/// Where a plugin's action is offered
#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
#[schema(as = OfferPlace)]
pub enum Place { /** With the time it is at */ Player, /** With its start and end */ Moment }
#[derive(Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "snake_case")]
enum Here { Here }

fn line(what: &str, s: &str, least: usize, most: usize) -> Result<()> {
    ensure!(s.trim().chars().count() >= least && s.chars().count() <= most && !s.chars().any(char::is_control), "{what} must be one line of {least} to {most} characters");
    Ok(())
}
/// Every text in a condition that stands for a value, such as `$age`.
fn stands(v: &Value, out: &mut Vec<String>) {
    match v { Value::String(s) if s.starts_with('$') => out.push(s.clone()), Value::Array(l) => l.iter().for_each(|v| stands(v, out)), Value::Object(o) => o.values().for_each(|v| stands(v, out)), _ => {} }
}
impl Screen {
    fn kind(&self, of: &str) -> Result<&Kind> { of.strip_prefix('$').and_then(|n| self.values.get(n)).with_context(|| format!("There is no value {of}")) }
    fn times(&self, of: &str) -> Result<()> { ensure!(matches!(self.kind(of)?, Kind::Times { .. }), "{of} doesn't hold times"); Ok(()) }
    fn filter(&self, of: &str) -> Result<()> { ensure!(matches!(self.kind(of)?, Kind::SceneFilter), "{of} isn't a filter"); Ok(()) }
    fn source(&self, of: &str) -> Result<&Source> { of.strip_prefix('@').and_then(|n| self.sources.get(n)).with_context(|| format!("There is no source {of}")) }
    fn asks_visual(&self) -> bool { self.sources.values().any(|s| matches!(s, Source::Visual { .. })) }
    /// Everything that is written is checked when the plugin is found, so a mistake shows there and not on the page.
    fn check(&self) -> Result<()> {
        ensure!(plugins::id_fits(&self.id), "Its id must be 1 to 40 lowercase letters, digits and dashes");
        line("Its name", &self.name, 1, 40)?; line("What it is about", &self.about, 0, 300)?;
        ensure!(self.values.len() <= 10 && self.sources.len() <= 4, "It has more than 10 values or 4 sources");
        for (n, v) in &self.values {
            ensure!((1..=20).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'), "The value {n} must be 1 to 20 lowercase letters");
            match v {
                Kind::Times { most } => ensure!((1..=MOST_TIMES).contains(most), "{n} can hold 1 to {MOST_TIMES} times"),
                Kind::Choice { of, first } => {
                    ensure!((2..=20).contains(&of.len()) && of.iter().map(|c| &c.name).collect::<HashSet<_>>().len() == of.len(), "{n} must have 2 to 20 different choices");
                    for c in of { line("A choice", &c.name, 1, 40)?; }
                    ensure!(first.as_ref().is_none_or(|f| of.iter().any(|c| &c.name == f)), "What {n} starts with isn't one of its choices");
                }
                Kind::SceneFilter | Kind::Listed(_) => {}
            }
        }
        for s in self.sources.values() {
            match s {
                Source::Visual { like, unlike, filter } => { self.times(like)?; if let Some(u) = unlike { self.times(u)?; } if let Some(f) = filter { self.filter(f)?; } }
                Source::Scenes { filter, always, .. } => {
                    if let Some(f) = filter { self.filter(f)?; }
                    let mut l = vec![]; if let Some(a) = always { stands(a, &mut l); }
                    for v in l { ensure!(matches!(self.kind(&v)?, Kind::Choice { .. }), "{v} isn't a choice"); }
                }
            }
        }
        ensure!(self.shape != Shape::Read || self.controls.is_empty(), "A page to read has no controls");
        ensure!((1..=10).contains(&self.main.len()) && self.controls.len() <= 10 && self.start.len() <= 10, "Each part can have 10 blocks, and main needs one");
        for b in self.start.iter().chain(&self.controls).chain(&self.main) {
            match b {
                Block::Text { text } => ensure!((1..=600).contains(&text.trim().chars().count()) && !text.chars().any(|c| c.is_control() && c != '\n'), "A text must be 1 to 600 characters"),
                Block::Chosen { title, of } => { line("A title", title, 1, 40)?; self.times(of)?; }
                Block::Filter { title, of } => { line("A title", title, 1, 40)?; self.filter(of)?; }
                Block::Choice { title, of } => { line("A title", title, 1, 40)?; ensure!(matches!(self.kind(of)?, Kind::Choice { .. }), "{of} isn't a choice"); }
                Block::Moments { of, more } => {
                    ensure!(matches!(self.source(of)?, Source::Visual { .. }), "{of} doesn't give moments");
                    ensure!(more.len() <= 4, "A block can have 4 actions");
                    for a in more { line("An action", &a.name, 1, 30)?; self.times(&a.to)?; }
                }
                Block::Scenes { of } => { self.source(of)?; }
                Block::Pick { title, of } => { line("A title", title, 1, 40)?; ensure!(matches!(self.kind(of)?, Kind::Listed(_)), "{of} isn't chosen from a list"); }
                Block::List { title, of, opens } => {
                    line("A title", title, 1, 40)?; ensure!(matches!(self.kind(of)?, Kind::Listed(_)), "{of} isn't chosen from a list");
                    if let Some(o) = opens { line("An action", &o.name, 1, 30)?; }
                }
                Block::Exam { with, key, .. } | Block::Suggest { with, key, .. } => {
                    ensure!(with.contains_key(key), "It is about one thing, which with has as {key}");
                    for v in with.values() { ensure!(matches!(self.kind(v)?, Kind::Listed(_)), "{v} isn't chosen from a list"); }
                    ensure!(self.shape == Shape::Review && self.main.len() == 1, "An exam and suggestions are pages of their own, of the shape review");
                }
                Block::Answers { with, says, order, key, .. } => {
                    ensure!(with.contains_key(key), "Answers are about one thing, which with has as {key}");
                    for v in with.values() { ensure!(matches!(self.kind(v)?, Kind::Listed(_)), "{v} isn't chosen from a list"); }
                    ensure!((1..=5).contains(&says.len()) && says.iter().collect::<HashSet<_>>().len() == says.len(), "Answers are looked at by 1 to 5 different words");
                    for w in says { line("A word", w, 1, 20)?; }
                    if let Some(o) = order { ensure!(matches!(self.kind(o)?, Kind::Choice { .. }), "{o} isn't a choice"); }
                }
                Block::Review { with, next_with, start, against, .. } => {
                    if let Some(s) = start {
                        let short = |t: &String| !t.trim().is_empty() && t.chars().count() <= 90 && !t.chars().any(char::is_control);
                        ensure!(!s.first.is_empty() && s.names.len() <= 10 && s.names.values().chain(&s.say).all(short), "The start of a review needs names of one short line, and which come first");
                        if let Some(m) = s.first.iter().chain(&s.soon).find(|m| !s.names.contains_key(*m)) { bail!("The start of a review has no name for {m}") }
                        if let Some(t) = &s.tags { ensure!(!with.contains_key(t) && !next_with.contains_key(t), "{t} goes with next already"); }
                    }
                    ensure!(self.shape == Shape::Review && self.main.len() == 1, "A review is a page of its own, of the shape review");
                    for v in with.values() { ensure!(matches!(self.kind(v)?, Kind::Listed(_)), "{v} isn't chosen from a list"); }
                    for (k, v) in next_with { ensure!(matches!(self.kind(v)?, Kind::Choice { .. }), "{v} isn't a choice"); ensure!(!with.contains_key(k), "{k} goes with every request already"); }
                    if let Some(a) = against {
                        let all = match next_with.get(&a.by).map(|v| self.kind(v)).transpose()? { Some(Kind::Choice { of, .. }) => of, _ => bail!("{} doesn't go with next", a.by) };
                        ensure!(all.iter().any(|c| c.value == a.is), "{} is none of the choices of {}", a.is, a.by);
                        ensure!(!with.contains_key(&a.send) && !with.contains_key(&a.tags), "{} and {} are for the round only", a.send, a.tags);
                    }
                }
            }
        }
        ensure!(self.shape != Shape::Review || matches!(self.main[0], Block::Review { .. } | Block::Exam { .. } | Block::Suggest { .. }), "A page of the shape review has one in main");
        ensure!(self.offers.len() <= 4, "It can offer 4 actions");
        for o in &self.offers {
            line("An action", &o.name, 1, 30)?;
            ensure!(!o.r#in.is_empty() && o.set.len() == 1, "An action offered elsewhere needs a place, and one value to set");
            for v in o.set.keys() { self.times(&format!("${v}"))?; }
        }
        Ok(())
    }
}
impl Screen {
    /// Whether the plugin answers what this page asks it, with the fields a client goes by.
    fn asks(&self, all: &Requests) -> Result<()> {
        let get = |n: &str| all.get(n).with_context(|| format!("The plugin has no request {n}"));
        let has = |n: &str, r: Result<(), String>| r.map_err(|e| anyhow::anyhow!("The request {n} {e}"));
        for v in self.values.values() {
            let Kind::Listed(l) = v else { continue };
            let r = get(&l.ask)?;
            ensure!(l.link.is_none() || l.tag.is_some(), "A list with link says where its tag is");
            ensure!(l.alone.is_none() || l.link.is_some(), "A list with alone needs link, which is what says it");
            if let Some(n) = &l.new { has(n, get(n)?.takes(&["request", &l.name].into_iter().chain(l.tag.as_deref()).collect::<Vec<_>>()))?; }
            if let (Some(n), Some(t)) = (&l.link, &l.tag) { has(n, get(n)?.takes(&["request", &l.id, t].into_iter().chain(l.alone.as_deref()).collect::<Vec<_>>()))?; }
            ensure!(l.marks.is_empty() == l.mark.is_none(), "A list with marks needs mark, which is what says them");
            ensure!(l.marks.len() <= 4 && l.marks.iter().all(|m| !m.name.trim().is_empty() && m.name.chars().count() <= 80), "A list has at most 4 marks, each with a name of up to 80 letters");
            if let Some(n) = &l.mark { for m in &l.marks { has(n, get(n)?.takes(&["request", &l.id, &m.field]))?; } }
            let version: Vec<&str> = l.revision.as_deref().into_iter().collect();
            if let Some(n) = &l.edit { let about = l.about.as_deref().context("A list with edit says where the description is")?; has(n, get(n)?.takes(&[&["request", &l.id, &l.name, about], &version[..]].concat()))?; }
            if let Some(w) = &l.away { has(&w.ask, get(&w.ask)?.takes(&[&["request", &l.id, &w.field], &version[..]].concat()))?; has(&l.ask, r.takes(&[&w.field]))?; }
            if let Some(x) = &l.apart { has(&x.ask, get(&x.ask)?.takes(&[&["request", &l.id, "with"], &version[..]].concat()))?; }
            if let Some(j) = &l.join {
                let two: &[&str] = if version.is_empty() { &["from", "into"] } else { &["from", "into", "fromRevision", "intoRevision"] };
                has(&j.preview, get(&j.preview)?.takes(two))?; has(&j.preview, get(&j.preview)?.gives(&["moved", "disagree"]))?;
                has(&j.ask, get(&j.ask)?.takes(&[&["request"], two].concat()))?;
                if let Some(u) = &j.undo { has(&j.ask, get(&j.ask)?.gives(&["receipt"]))?; has(u, get(u)?.takes(&["request", "receipt"]))?; }
            }
            has(&l.ask, r.takes(&[]))?; has(&l.ask, r.gives(&[&format!("{}[].{}", l.list, l.id), &format!("{}[].{}", l.list, l.name)]))?;
            for f in l.tag.iter().chain(&l.parents).chain(&l.alone).chain(&l.note).chain(&l.revision).chain(&l.counts).chain(&l.about).chain(l.away.iter().map(|w| &w.field)).chain(l.apart.iter().map(|x| &x.field)).chain(l.marks.iter().map(|m| &m.field)) { has(&l.ask, get(&l.ask)?.may_give(&[&format!("{}[].{f}", l.list)]))?; }
        }
        for b in &self.main {
            if let Block::Answers { ask, key, with, at, order, .. } = b {
                let also: Vec<&str> = with.keys().map(String::as_str).collect();
                let takes = |n: &str, own: &[&str]| has(n, get(n)?.takes(&[own, &also[..]].concat()));
                takes(&ask.list, &[&["says", "count", "after"][..], if order.is_some() { &["order"] } else { &[] }].concat())?;
                has(&ask.list, get(&ask.list)?.gives(&["scene", "at", "says", "revision"].map(|f| format!("{at}[].{f}")).each_ref().map(String::as_str)))?; has(&ask.list, get(&ask.list)?.may_give(&["more"]))?;
                takes(&ask.choices, &[])?; has(&ask.choices, get(&ask.choices)?.gives(&[&format!("groups[].choices[].{key}"), "groups[].choices[].name"]))?;
                takes(&ask.save, &["request", "scene", "at", "says", "clear", "revision"])?; has(&ask.save, get(&ask.save)?.may_give(&["rating.says", "rating.revision"]))?;
                if let Some(u) = &ask.undo { has(u, get(u)?.takes(&["request", "receipt"]))?; has(&ask.save, get(&ask.save)?.gives(&["receipt"]))?; }
                continue
            }
            if let Block::Suggest { ask, with, .. } = b {
                let also: Vec<&str> = with.keys().map(String::as_str).collect();
                let find = ["find", "state", "done", "total", "note", "counts.open", "counts.later", "counts.added", "counts.rejected"];
                has(&ask.list, get(&ask.list)?.takes(&also))?;
                has(&ask.list, get(&ask.list)?.may_give(&["tag", "why"]))?;
                has(&ask.list, get(&ask.list)?.may_give(&find.map(|f| format!("find.{f}")).each_ref().map(String::as_str)))?;
                has(&ask.start, get(&ask.start)?.takes(&[&["request"], &also[..]].concat()))?;
                for (n, takes, gives) in [(&ask.start, &[][..], &find[..]), (&ask.step, &["request", "find"][..], &find[..]), (&ask.stop, &["request", "find"], &find), (&ask.next, &["find", "later", "limit", "after"], &["items[].item", "items[].revision", "items[].scene", "items[].at", "after", "counts.open"]),
                    (&ask.decide, &["request", "find", "item", "revision", "answer"], &["item", "revision", "counts.open"]), (&ask.undo, &["request", "find", "item", "revision"], &["item", "revision", "counts.open"])] {
                    if !takes.is_empty() { has(n, get(n)?.takes(takes))?; }
                    has(n, get(n)?.may_give(gives))?;
                }
                if let Some(n) = &ask.added { has(n, get(n)?.takes(&["find", "limit", "after"]))?; has(n, get(n)?.may_give(&["items[].item", "items[].revision", "items[].scene", "items[].at", "after"]))?; }
                if let Some(n) = &ask.more { has(n, get(n)?.takes(&["request", "find"]))?; has(n, get(n)?.may_give(&find))?; has(&ask.list, get(&ask.list)?.may_give(&["find.more"]))?; }
                continue
            }
            if let Block::Exam { ask, with, .. } = b {
                let also: Vec<&str> = with.keys().map(String::as_str).collect();
                let (run, round) = (["run", "state", "done", "total", "note"], ["round", "run", "state", "done", "total"]);
                has(&ask.list, get(&ask.list)?.takes(&also))?;
                has(&ask.list, get(&ask.list)?.gives(&run.map(|f| format!("runs[].{f}")).iter().chain(&round.map(|f| format!("rounds[].{f}"))).map(String::as_str).collect::<Vec<_>>()))?;
                has(&ask.start, get(&ask.start)?.takes(&[&["request"], &also[..]].concat()))?;
                for (n, takes, gives) in [(&ask.start, &[][..], &run[..]), (&ask.step, &["request", "run"][..], &run[..]), (&ask.stop, &["request", "run"], &run), (&ask.draw, &["request", "run"], &round), (&ask.next, &["round"], &["done", "total", "items[].item", "items[].scene", "items[].at"]),
                    (&ask.answer, &["request", "round", "item", "answer"], &round), (&ask.undo, &["request", "round", "done"], &round), (&ask.result, &["round"], &["verdict", "judged", "low", "high", "bands[].band", "bands[].yes", "bands[].no", "bands[].unsure"])] {
                    if !takes.is_empty() { has(n, get(n)?.takes(takes))?; }
                    has(n, get(n)?.gives(gives))?;
                }
                if let Some(c) = &ask.compare {
                    let panel = ["run", "peer", "done", "total", "state"];
                    has(&ask.list, get(&ask.list)?.may_give(&["runs[].panel.state", "runs[].answers.apart[].class", "runs[].answers.apart[].name", "runs[].answers.apart[].pair"]))?;
                    for (n, takes, gives) in [(&c.start, &["request", "run", "peer", "signs"][..], &panel[..]), (&c.next, &["run"], &["done", "total", "items[].item", "items[].scene", "items[].at"]), (&c.answer, &["request", "run", "item", "answer"], &panel),
                        (&c.undo, &["request", "run", "done"], &panel), (&c.result, &["run"], &["groups[].part", "groups[].pool", "groups[].studios", "groups[].cells[].answer", "groups[].cells[].n"])] {
                        has(n, get(n)?.takes(takes))?; has(n, get(n)?.gives(gives))?;
                    }
                }
                if let Some(p) = &ask.pair {
                    let round = ["round", "peer", "done", "total", "state"];
                    has(&p.list, get(&p.list)?.takes(&also))?; has(&p.list, get(&p.list)?.gives(&["peers[].class", "peers[].name", "more"]))?;
                    has(&p.list, get(&p.list)?.may_give(&round.map(|f| format!("round.{f}")).iter().map(String::as_str).collect::<Vec<_>>()))?;
                    has(&p.start, get(&p.start)?.takes(&[&["request", "peer"], &also[..]].concat()))?;
                    for (n, takes, gives) in [(&p.start, &[][..], &round[..]), (&p.next, &["round"][..], &["items[].item", "items[].scene", "items[].at"][..]), (&p.answer, &["request", "round", "item", "answer"], &round),
                        (&p.undo, &["request", "round", "done"], &round), (&p.result, &["round"], &["target", "peer", "both", "neither", "unsure"])] {
                        if !takes.is_empty() { has(n, get(n)?.takes(takes))?; }
                        has(n, get(n)?.gives(gives))?;
                    }
                }
                continue
            }
            let Block::Review { ask, key, with, next_with, start, tally, against } = b else { continue };
            let also: Vec<&str> = with.keys().map(String::as_str).collect();
            let takes = |n: &str, own: &[&str]| has(n, get(n)?.takes(&[own, &also[..]].concat()));
            takes(&ask.next, &[&["count", "waiting"], &next_with.keys().chain(start.iter().filter_map(|s| s.tags.as_ref())).map(String::as_str).collect::<Vec<_>>()[..]].concat())?;
            if let Some(s) = start { has(&ask.next, get(&ask.next)?.may_give(&std::iter::once(&s.mode).chain(&s.tags).map(String::as_str).collect::<Vec<_>>()))?; } has(&ask.next, get(&ask.next)?.gives(&["items[].views[].scene", "items[].views[].at"]))?;
            if let Some(a) = against {
                takes(&a.draw, &[&a.send, &a.tags])?; has(&a.draw, get(&a.draw)?.gives(&["items[].scene", "items[].at"]))?; has(&a.ask, get(&a.ask)?.takes(&[]))?;
                has(&a.ask, get(&a.ask)?.gives(&[&a.id, &a.name].map(|f| format!("{}[].{f}", a.list)).iter().map(String::as_str).collect::<Vec<_>>()))?;
                has(&a.ask, get(&a.ask)?.may_give(&[&a.field, &a.parents, &a.tag].map(|f| format!("{}[].{f}", a.list)).iter().map(String::as_str).collect::<Vec<_>>()))?;
            }
            takes(&ask.choices, &[])?; has(&ask.choices, get(&ask.choices)?.gives(&[&format!("groups[].choices[].{key}"), "groups[].choices[].name", "groups[].name", "sets[].name", "sets[].says"]))?;
            takes(&ask.save, &["request", "scene", "at", "says", "revision"])?;
            if let Some(t) = tally {
                for n in [&ask.choices, &ask.save].into_iter().chain(&ask.skip).chain(&ask.undo) { has(n, get(n)?.may_give(&[&format!("{t}.counts[].name"), &format!("{t}.counts[].n")]))?; }
            }
            if let Some(p) = &ask.picture { has(p, get(p)?.takes(&["request", "button", "picture"]))?; }
            if let Some(s) = &ask.skip { takes(s, &["request", "scene", "at"])?; }
            if let Some(u) = &ask.undo {
                has(u, get(u)?.takes(&["request", "receipt"]))?;
                for n in std::iter::once(&ask.save).chain(&ask.skip) { has(n, get(n)?.gives(&["receipt"]))?; }
            }
        }
        Ok(())
    }
}
/// The pages a plugin describes in the files its manifest names.
pub fn read(folder: &std::path::Path, m: &Manifest) -> Result<Vec<Screen>, String> {
    let mut all: Vec<Screen> = vec![];
    let asked = if m.screens.is_empty() { Requests::new() } else { plugin_api::read(folder, m)? };
    for f in &m.screens {
        let one = || -> Result<Screen> {
            ensure!(plain_name(f), "It must be a file in its folder");
            let path = folder.join(f);
            ensure!(std::fs::metadata(&path).context("It isn't there")?.len() <= MOST_BYTES, "It is larger than {} KB", MOST_BYTES >> 10);
            let s: Screen = serde_json::from_str(&std::fs::read_to_string(&path).context("It can't be read")?)?;
            s.check()?; s.asks(&asked)?;
            ensure!(all.iter().all(|o| o.id != s.id), "Another page is called {} too", s.id);
            Ok(s)
        }().map_err(|e| format!("The page {f}: {e}"))?;
        all.push(one);
    }
    // One page can open another, whichever comes first.
    for s in &all {
        for b in s.main.iter().chain(&s.controls) {
            let Block::List { opens: Some(o), .. } = b else { continue };
            if !all.iter().any(|t| t.id == o.screen && matches!(t.values.get(&o.value), Some(Kind::Listed(_)))) { return Err(format!("The page {}: there is no page {} where {} is chosen from a list", s.id, o.screen, o.value)) }
        }
    }
    Ok(all)
}
/// For the manifest: whether what it says about pages makes sense.
pub fn named(files: &[String], asked: bool) -> Result<(), String> {
    if files.is_empty() == asked { return Err("A plugin that adds screens names their files, and no other does".into()) }
    if files.len() > MOST_SCREENS { return Err(format!("It has more than {MOST_SCREENS} screens")) }
    Ok(())
}

/// An interactive page of a plugin that is on
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq)]
pub struct MyScreen { #[schema(example = "more-like-this")] pub plugin: String, #[schema(example = "alike")] pub id: String, #[schema(example = "More like this")] pub name: String, /** None if the plugin named none */ pub icon: Option<Icon>, /** What the plugin offers elsewhere, that opens this page */ pub offers: Vec<Offered> }
/// An action of a plugin in a place of Alcova's. It opens the page with one value set to what it was pressed on
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq)]
#[schema(as = ScreenOffer)]
pub struct Offered { #[schema(example = "More like this")] pub name: String, pub places: Vec<Place>, /** The value to set, to a list with one time */ #[schema(example = "like")] pub set: String }

pub fn mine(a: &App, found: &[(String, Result<Manifest, String>)], on: &[String]) -> Vec<MyScreen> {
    found.iter().filter(|(id, _)| on.contains(id)).filter_map(|(id, m)| Some((id, m.as_ref().ok()?))).filter(|(_, m)| !m.screens.is_empty()).flat_map(|(id, m)| {
        read(&plugins::folder(a, id), m).unwrap_or_default().into_iter().map(move |s| MyScreen {
            plugin: id.clone(), offers: s.offers.iter().map(|o| Offered { name: o.name.clone(), places: o.r#in.clone(), set: o.set.keys().next().cloned().unwrap_or_default() }).collect(), id: s.id, name: s.name, icon: s.icon })
    }).collect()
}

// What a client sends -------------------------------------------------------------------------------

/// A time in a scene, or a stretch of it
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
#[schema(as = SceneTime)]
pub struct Time { pub scene: i64, #[schema(example = 453.5)] pub at: f64, #[serde(default, skip_serializing_if = "Option::is_none")] pub to: Option<f64> }
impl Time {
    pub fn fits(&self) -> bool { self.at.is_finite() && self.at >= 0.0 && self.to.is_none_or(|t| t.is_finite() && t >= self.at) }
}
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schema(as = NamedFilter)]
struct Named { /** How it is called here */ name: String, /** As in `/scenes/query` */ #[schema(value_type = Object)] filter: Value }
#[derive(Serialize, Deserialize, ToSchema, Clone)]
#[serde(deny_unknown_fields)]
#[schema(as = ScreenPress)]
struct Press { /** The block it is in */ #[schema(example = "main.0")] block: String, /** Which of the block's actions. Leave it out to take something out of a `chosen` block */ #[serde(default)] action: Option<usize>, thing: Time }
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ScreenMore)]
struct GoOn { #[schema(example = "main.0")] block: String, /** What the block gave as `next` */ offset: usize }
/// What to show
#[derive(Deserialize, ToSchema, Default)]
#[serde(default, deny_unknown_fields)]
#[schema(example = json!({"values": {"like": [{"scene": 812, "at": 453.5}]}}))]
struct AskScreen {
    /** What was chosen so far, as the last answer gave it, with what changed. The server keeps none of it */ #[schema(value_type = Object)] values: Map<String, Value>,
    /** What was pressed, if anything */ press: Option<Press>,
    /** Only this block, from here on */ more: Option<GoOn>,
    /** The blocks this client can draw. What it doesn't know becomes something simpler, or is left out. All of them if left out */ #[schema(example = json!(["text", "moments", "scenes", "chosen", "filter", "choice", "pick", "review", "list", "answers"]))] draws: Option<Vec<String>>,
}

// What it gets ------------------------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
struct ShownScreen {
    id: String, name: String, about: String, /** The plugin's name */ by: String, shape: Shape,
    /** For the next request, and to keep in the page's address */ #[schema(value_type = Object)] values: Value,
    controls: Vec<ShownBlock>, main: Vec<ShownBlock>,
}
/// One part of a page. `id` is for `press` and `more`
#[derive(Serialize, ToSchema)]
#[serde(tag = "block", rename_all = "snake_case")]
#[schema(as = ScreenBlock)]
enum ShownBlock {
    Text { id: String, text: String },
    /// Times someone chose, each to take out again
    Chosen { id: String, title: String, times: Vec<ChosenTime> },
    /// A filter of scenes to choose. It goes in `values` under `value`
    Filter { id: String, title: String, value: String, now: Option<Named> },
    /// One of a few. Its name goes in `values` under `value`
    Choice { id: String, title: String, value: String, of: Vec<String>, now: String },
    /// Pictures of moments that play from there
    Moments(Things),
    /// Cards of scenes. With `at` they play from there
    Scenes(Things),
    /// One of what the plugin lists, asked at `/plugins/{plugin}/api/{ask}`. Its id goes in `values` under `value`
    Pick { id: String, title: String, value: String, from: Listed, now: Option<String> },
    /// All that the plugin lists, to look through, and one of them to change once its id is in `values` under `value`
    List { id: String, title: String, value: String, from: Listed, now: Option<String>, #[serde(skip_serializing_if = "Option::is_none")] opens: Option<Opens> },
    /// Learning from the answers about one thing, and an exam on what was learned. The client asks the plugin itself
    Exam { id: String, ask: Exams, /** How a choice's id is called */ #[schema(example = "class")] key: String, /** Goes with `list` and `start` */ with: BTreeMap<String, String>, /** Nothing was chosen yet */ waits: bool },
    /// Scenes a plugin found for a tag. The client asks the plugin itself, and puts the tag on with `PATCH /scenes/{id}` and `add_tags`
    Suggest { id: String, ask: Suggests, /** How a choice's id is called */ #[schema(example = "class")] key: String, /** Goes with `list` and `start` */ with: BTreeMap<String, String>, /** Nothing was chosen yet */ waits: bool },
    /// What someone answered before about one thing, as pictures. The client asks the plugin itself
    Answers { id: String, ask: Given, /** How a choice's id is called */ #[schema(example = "class")] key: String, /** Goes with every request but `undo` */ with: BTreeMap<String, String>, /** Where the answer to `list` has them */ #[schema(example = "ratings")] at: String, /** The words to look at, one at a time */ #[schema(example = json!(["yes", "no"]))] says: Vec<String>, #[serde(skip_serializing_if = "Option::is_none")] order: Option<Ordered>, /** Nothing was chosen yet, so there is nothing to show */ waits: bool },
    /// Pictures to answer about, one after another. The client asks the plugin itself, at `/plugins/{plugin}/api/…`
    Review { id: String, /** Where `choices`, `save`, `skip` and `undo` say how far it is */ #[serde(skip_serializing_if = "Option::is_none")] #[schema(example = "tally")] tally: Option<String>, ask: Asks, /** How a choice's id is called in `choices` */ #[schema(example = "class")] key: String, /** Goes with every request but `undo` */ with: BTreeMap<String, String>, /** Goes with `next` only. Another value means other pictures */ #[schema(value_type = Object)] next_with: BTreeMap<String, Value>, /** Something has to be chosen above first */ waits: bool, #[serde(skip_serializing_if = "Option::is_none")] start: Option<Start>, /** With what is chosen now it is one short round, and `next` isn't asked */ #[serde(skip_serializing_if = "Option::is_none")] against: Option<Against> },
}
/// The order of a list: a choice, of which `value` in `values` is the name, and what goes with the question as `order`
#[derive(Serialize, ToSchema)]
#[schema(as = ScreenOrder)]
struct Ordered { value: String, of: Vec<String>, now: String, #[schema(value_type = Object)] order: Value }
#[derive(Serialize, ToSchema)]
#[schema(as = ScreenTime)]
struct ChosenTime { #[serde(flatten)] time: Time, title: String, #[schema(example = "/api/v1/scenes/812/frame?at=453.5")] picture: String, /** Why it doesn't count yet, if it doesn't */ problem: Option<String> }
#[derive(Serialize, ToSchema)]
#[schema(as = ScreenThings)]
struct Things { id: String, things: Vec<Thing>, /** What else can be done with each. Its place in this list is the `action` of a press */ actions: Vec<ShownAction>, /** For `more`, if there is more */ next: Option<usize>, /** Why there is nothing, if something is wrong */ problem: Option<String> }
#[derive(Serialize, ToSchema)]
#[schema(as = ScreenAction)]
struct ShownAction { #[schema(example = "More")] name: String, icon: Option<Icon> }
#[derive(Serialize, ToSchema)]
#[schema(as = ScreenThing)]
struct Thing { scene: Card, #[schema(example = 124.5)] at: Option<f64>, #[schema(example = "/api/v1/visual/frames/812-45/picture")] picture: Option<String> }

/// What is wrong, for the block it is about. The rest of the page stays.
fn why(e: anyhow::Error) -> String { Problem::from(e).message }

struct Chosen { times: HashMap<String, Vec<Time>>, filters: HashMap<String, Named>, picks: HashMap<String, usize>, listed: HashMap<String, String> }
impl Chosen {
    /// What of it fits this page. Scenes that person can't see are passed over like ones that are gone.
    fn read(a: &App, who: &Who, s: &Screen, mut from: Map<String, Value>) -> Result<Self> {
        let mut c = Self { times: HashMap::new(), filters: HashMap::new(), picks: HashMap::new(), listed: HashMap::new() };
        for (n, k) in &s.values {
            let v = from.remove(n).filter(|v| !v.is_null());
            let bad = |e: serde_json::Error| Problem::field("values", format!("{n}: {e}"));
            match k {
                Kind::Times { most } => {
                    let l: Vec<Time> = v.map(serde_json::from_value).transpose().map_err(bad)?.unwrap_or_default();
                    if l.len() > *most || !l.iter().all(Time::fits) { return Err(Problem::field("values", format!("{n} takes {most} times, each from 0 on")).into()) }
                    c.times.insert(n.clone(), l.into_iter().filter(|t| a.index.can_see(&who.viewer, t.scene)).collect());
                }
                Kind::SceneFilter => if let Some(v) = v { let f: Named = serde_json::from_value(v).map_err(bad)?; line("A filter's name", &f.name, 1, 200)?; c.filters.insert(n.clone(), f); },
                Kind::Listed(_) => match v { Some(Value::String(x)) if (1..=40).contains(&x.len()) => { c.listed.insert(n.clone(), x); } None => {} _ => return Err(Problem::field("values", format!("{n} is an id")).into()) },
                Kind::Choice { of, first } => {
                    let name = match v { Some(Value::String(s)) => Some(s), None => first.clone(), _ => return Err(Problem::field("values", format!("{n} is a name")).into()) };
                    // One an older address has, and the page no longer: the first.
                    c.picks.insert(n.clone(), name.and_then(|x| of.iter().position(|o| o.name == x)).or_else(|| first.as_ref().and_then(|f| of.iter().position(|o| &o.name == f))).unwrap_or(0));
                }
            }
        }
        if let Some(n) = from.keys().next() { return Err(Problem::field("values", format!("This page has no value {n}")).into()) }
        Ok(c)
    }
    fn press(&mut self, s: &Screen, p: Press) -> Result<()> {
        let no = || Problem::field("press", "There is nothing like that on this page");
        let (part, i) = p.block.split_once('.').ok_or_else(no)?;
        let b = match part { "main" => &s.main, "controls" => &s.controls, _ => return Err(no().into()) }.get(i.parse::<usize>().map_err(|_| no())?).ok_or_else(no)?;
        match (b, p.action) {
            (Block::Chosen { of, .. }, None) => { if let Some(l) = self.times.get_mut(&of[1..]) { l.retain(|t| *t != p.thing); } }
            (Block::Moments { more, .. }, Some(i)) => {
                let act = more.get(i).ok_or_else(no)?;
                if !p.thing.fits() { return Err(no().into()) }
                let Do::Add = act.r#do;
                // It can't be in two lists that say the opposite.
                for l in self.times.values_mut() { l.retain(|t| *t != p.thing); }
                let Kind::Times { most } = s.kind(&act.to)? else { bail!("not a list of times") };
                let l = self.times.entry(act.to[1..].into()).or_default();
                l.push(p.thing);
                // The oldest make room, so going on never stops.
                if l.len() > *most { l.drain(..l.len() - most); }
            }
            _ => return Err(no().into()),
        }
        Ok(())
    }
    fn times(&self, of: &str) -> &[Time] { self.times.get(&of[1..]).map_or(&[], |l| l) }
    fn filter(&self, of: &Option<String>) -> Option<&Value> { self.filters.get(&of.as_ref()?[1..]).map(|f| &f.filter) }
    /// A condition with the choices put in. `{"days_ago": 30}` becomes that time.
    fn put(&self, s: &Screen, v: &Value) -> Value {
        match v {
            Value::String(x) if x.starts_with('$') => match (s.values.get(&x[1..]), self.picks.get(&x[1..])) { (Some(Kind::Choice { of, .. }), Some(i)) => self.put(s, &of[*i].value), _ => Value::Null },
            Value::Object(o) if o.len() == 1 && let Some(d) = o.get("days_ago").and_then(Value::as_i64) => json!(crate::db::now() - d.clamp(0, 100_000) * 86_400),
            Value::Array(l) => l.iter().map(|v| self.put(s, v)).collect(),
            Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), self.put(s, v))).collect::<Map<_, _>>().into(),
            v => v.clone(),
        }
    }
    fn values(&self, s: &Screen) -> Value {
        let mut m = Map::new();
        for (n, k) in &s.values {
            match k {
                Kind::Times { .. } => if let Some(l) = self.times.get(n).filter(|l| !l.is_empty()) { m.insert(n.clone(), json!(l)); },
                Kind::SceneFilter => if let Some(f) = self.filters.get(n) { m.insert(n.clone(), json!(f)); },
                Kind::Choice { of, .. } => if let Some(i) = self.picks.get(n) { m.insert(n.clone(), json!(of[*i].name)); },
                Kind::Listed(_) => if let Some(x) = self.listed.get(n) { m.insert(n.clone(), json!(x)); },
            }
        }
        m.into()
    }
}

/// What a source gives from here on, and where it goes on.
fn answer(a: &App, who: &Who, s: &Screen, c: &Chosen, source: &Source, offset: usize) -> Result<(Vec<Thing>, Option<usize>)> {
    match source {
        Source::Visual { like, unlike, filter } => {
            let r = visual::alike(a, who, c.times(like), unlike.as_ref().map_or(&[], |u| c.times(u)), c.filter(filter), offset, SHOWN)?;
            let next = (r.len() == SHOWN).then_some(offset + SHOWN);
            let ids: Vec<i64> = r.iter().map(|x| x.0).collect();
            let mut cards: HashMap<i64, Card> = a.db.read(|db| scenes::cards(a, db, who, &ids))?.into_iter().map(|c| (c.id, c)).collect();
            Ok((r.into_iter().filter_map(|(id, frame, at)| Some(Thing { scene: cards.remove(&id)?, at: Some(at), picture: Some(format!("/api/v1/visual/frames/{frame}/picture")) })).collect(), next))
        }
        Source::Scenes { filter, always, sort, desc } => {
            let all: Vec<Value> = c.filter(filter).cloned().into_iter().chain(always.as_ref().map(|v| c.put(s, v))).collect();
            let q = SceneQuery { filter: (!all.is_empty()).then(|| json!({"all": all})), sort: sort.clone().unwrap_or_default(), desc: *desc, offset, limit: Some(SHOWN), ..Default::default() };
            let p = scenes::page(a, who, &q)?;
            let next = (offset + SHOWN < p.total).then_some(offset + SHOWN);
            Ok((p.items.into_iter().map(|scene| Thing { scene, at: None, picture: None }).collect(), next))
        }
    }
}

/// What to go on with
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = LearnOn)]
struct LearnOn { /** As the plugin gave it when it began: a run, or what looks for scenes */ run: i64, /** Go on choosing the pictures of its exam instead */ #[serde(default)] draw: bool }
#[derive(Serialize, ToSchema)]
struct GoesOn { /** Background work is paused, so it waits until that is over */ paused: bool }
/// Go on with what a plugin learns, with choosing the pictures of its exam, or with looking for scenes, also when nobody has the page open
///
/// It is done as the person who asks, and shown with the background work. Asking again while it goes on changes nothing. It ends by itself, or
/// when the plugin is asked to stop.
#[utoipa::path(post, path = "/screens/{plugin}/{screen}/learn", tag = "Plugins", params(("plugin" = String, Path), ("screen" = String, Path)), request_body = LearnOn, responses((status = 200, body = GoesOn), (status = 404, description = "There is no such page with an exam or suggestions, or its plugin is off")))]
async fn learn(State(a): S, who: Who, Path((plugin, id)): Path<(String, String)>, Json(b): Json<LearnOn>) -> R<Json<GoesOn>> {
    blocking(move || {
        let on = plugins::adds(&a, &plugin, KIND)?;
        let m = on.then(|| plugins::manifest(&a, &plugin)).transpose()?.flatten().ok_or_else(Problem::not_found)?;
        let folder = plugins::folder(&a, &plugin);
        let s = read(&folder, &m).unwrap_or_default().into_iter().find(|s| s.id == id).ok_or_else(Problem::not_found)?;
        let (step, task, key) = s.main.iter().find_map(|x| match x {
            Block::Exam { ask, .. } if b.draw => Some((&ask.draw, crate::learn::DRAWING, crate::learn::run())),
            Block::Exam { ask, .. } => Some((&ask.step, crate::learn::LEARNING, crate::learn::run())),
            Block::Suggest { ask, .. } => Some((&ask.step, crate::learn::FINDING, "find".into())),
            _ => None,
        }).ok_or_else(Problem::not_found)?;
        if !plugin_api::read(&folder, &m).unwrap_or_default().get(step).is_some_and(|r| r.may(&who)) { return Err(Problem::forbidden("This isn't for you to ask").into()) }
        crate::learn::add(&a, who.id, &crate::learn::Learn { only: format!("{plugin}:{task}"), step: step.clone(), run: b.run, admin: who.scope == crate::auth::Scope::Admin, key })?;
        Ok(Json(GoesOn { paused: a.work.settings().paused }))
    }).await
}

/// Show an interactive page of a plugin
///
/// The client sends what was chosen so far and, if something was pressed, what. It gets the page as it is then. A client only
/// draws the blocks: what a press does and what someone may see is worked out here. `GET /me` lists the pages.
#[utoipa::path(post, path = "/screens/{plugin}/{screen}/query", tag = "Plugins", params(("plugin" = String, Path), ("screen" = String, Path)), request_body = AskScreen, responses((status = 200, body = ShownScreen), (status = 404, description = "There is no such page, or its plugin is off")))]
async fn show(State(a): S, who: Who, Path((plugin, id)): Path<(String, String)>, Json(b): Json<AskScreen>) -> R<Json<ShownScreen>> {
    let (app, name) = (a.clone(), plugin.clone());
    let (s, by) = blocking(move || {
        let on = plugins::adds(&app, &name, KIND)?;
        let m = on.then(|| plugins::manifest(&app, &name)).transpose()?.flatten().ok_or_else(Problem::not_found)?;
        let s = read(&plugins::folder(&app, &name), &m).unwrap_or_default().into_iter().find(|s| s.id == id).ok_or_else(Problem::not_found)?;
        Ok((s, m.name))
    }).await?;
    let _turn = if s.asks_visual() { Some(visual::turn(&a).await?) } else { None };
    let a = a.clone();
    blocking(move || {
        let mut c = Chosen::read(&a, &who, &s, b.values)?;
        if let Some(p) = b.press { c.press(&s, p)?; }
        if b.more.as_ref().is_some_and(|m| m.offset > DEEPEST) { return Err(Problem::field("more", format!("At most {DEEPEST}")).into()) }
        let lacking = s.sources.values().any(|x| matches!(x, Source::Visual { like, .. } if c.times(like).is_empty()));
        let draws = |k: &str| b.draws.as_ref().is_none_or(|d| d.iter().any(|x| x == k));
        let part = |name: &str, blocks: &[Block]| -> Result<Vec<ShownBlock>> {
            let mut out = vec![];
            for (i, k) in blocks.iter().enumerate() {
                let id = format!("{name}.{i}");
                if b.more.as_ref().is_some_and(|m| m.block != id) { continue }
                let offset = b.more.as_ref().map_or(0, |m| m.offset);
                let things = |id: String, of: &str, more: &[Action]| -> Result<Things> {
                    let (things, next, problem) = match answer(&a, &who, &s, &c, s.source(of)?, offset) { Ok((t, n)) => (t, n, None), Err(e) => (vec![], None, Some(why(e))) };
                    Ok(Things { id, things, actions: more.iter().map(|a| ShownAction { name: a.name.clone(), icon: a.icon }).collect(), next, problem })
                };
                out.push(match k {
                    Block::Text { text } => ShownBlock::Text { id, text: text.clone() },
                    Block::Chosen { title, of } if draws("chosen") => {
                        let l = c.times(of);
                        let known = visual::known(&a, &who, l)?;
                        let cards: HashMap<i64, String> = a.db.read(|db| scenes::cards(&a, db, &who, &l.iter().map(|t| t.scene).collect::<Vec<_>>()))?.into_iter().map(|c| (c.id, c.title)).collect();
                        ShownBlock::Chosen { id, title: title.clone(), times: l.iter().zip(known).filter_map(|(t, k)| Some(ChosenTime { title: cards.get(&t.scene)?.clone(), picture: format!("/api/v1/scenes/{}/frame?at={}", t.scene, t.at), problem: (!k).then(|| visual::NOT_YET.into()), time: t.clone() })).collect() }
                    }
                    Block::Filter { title, of } if draws("filter") => ShownBlock::Filter { id, title: title.clone(), value: of[1..].into(), now: c.filters.get(&of[1..]).cloned() },
                    Block::Choice { title, of } if draws("choice") => {
                        let Kind::Choice { of: all, .. } = s.kind(of)? else { bail!("{of} isn't a choice") };
                        ShownBlock::Choice { id, title: title.clone(), value: of[1..].into(), of: all.iter().map(|o| o.name.clone()).collect(), now: all[c.picks[&of[1..]]].name.clone() }
                    }
                    Block::Moments { of, more } if draws("moments") => ShownBlock::Moments(things(id, of, more)?),
                    Block::Moments { of, more } if draws("scenes") => ShownBlock::Scenes(things(id, of, more)?),
                    Block::Scenes { of } if draws("scenes") => ShownBlock::Scenes(things(id, of, &[])?),
                    Block::Pick { title, of } if draws("pick") => { let Kind::Listed(l) = s.kind(of)? else { bail!("{of} isn't chosen from a list") }; ShownBlock::Pick { id, title: title.clone(), value: of[1..].into(), from: l.clone(), now: c.listed.get(&of[1..]).cloned() } }
                    Block::Review { ask, key, with, next_with, start, tally, against } if draws("review") => {
                        let with: BTreeMap<String, Option<String>> = with.iter().map(|(k, v)| (k.clone(), c.listed.get(&v[1..]).cloned())).collect();
                        let next_with = next_with.iter().map(|(k, v)| Ok((k.clone(), match s.kind(v)? { Kind::Choice { of, .. } => of[c.picks[&v[1..]]].value.clone(), _ => bail!("{v} isn't a choice") }))).collect::<Result<BTreeMap<_, _>>>()?;
                        ShownBlock::Review { id, against: against.clone().filter(|a| next_with.get(&a.by) == Some(&a.is)), next_with, tally: tally.clone(), start: start.clone(), ask: ask.clone(), key: key.clone(), waits: with.values().any(Option::is_none), with: with.into_iter().filter_map(|(k, v)| Some((k, v?))).collect() }
                    }
                    Block::List { title, of, opens } if draws("list") => { let Kind::Listed(l) = s.kind(of)? else { bail!("{of} isn't chosen from a list") }; ShownBlock::List { id, title: title.clone(), value: of[1..].into(), from: l.clone(), now: c.listed.get(&of[1..]).cloned(), opens: opens.clone() } }
                    Block::Exam { ask, key, with } if draws("exam") => {
                        let with: BTreeMap<String, Option<String>> = with.iter().map(|(k, v)| (k.clone(), c.listed.get(&v[1..]).cloned())).collect();
                        ShownBlock::Exam { id, ask: ask.clone(), key: key.clone(), waits: with.values().any(Option::is_none), with: with.into_iter().filter_map(|(k, v)| Some((k, v?))).collect() }
                    }
                    Block::Suggest { ask, key, with } if draws("suggest") => {
                        let with: BTreeMap<String, Option<String>> = with.iter().map(|(k, v)| (k.clone(), c.listed.get(&v[1..]).cloned())).collect();
                        ShownBlock::Suggest { id, ask: ask.clone(), key: key.clone(), waits: with.values().any(Option::is_none), with: with.into_iter().filter_map(|(k, v)| Some((k, v?))).collect() }
                    }
                    Block::Answers { ask, key, with, at, says, order } if draws("answers") => {
                        let with: BTreeMap<String, Option<String>> = with.iter().map(|(k, v)| (k.clone(), c.listed.get(&v[1..]).cloned())).collect();
                        let order = order.as_ref().map(|o| { let Kind::Choice { of, .. } = s.kind(o)? else { bail!("{o} isn't a choice") }; let i = c.picks[&o[1..]]; Ok(Ordered { value: o[1..].into(), of: of.iter().map(|x| x.name.clone()).collect(), now: of[i].name.clone(), order: of[i].value.clone() }) }).transpose()?;
                        ShownBlock::Answers { id, ask: ask.clone(), key: key.clone(), at: at.clone(), says: says.clone(), order, waits: with.values().any(Option::is_none), with: with.into_iter().filter_map(|(k, v)| Some((k, v?))).collect() }
                    }
                    Block::List { .. } | Block::Answers { .. } => ShownBlock::Text { id, text: "This app can't show this part yet. Open it in a browser.".into() },
                    // Half an answer would be a wrong one, so it isn't made simpler.
                    Block::Review { .. } | Block::Exam { .. } | Block::Suggest { .. } => ShownBlock::Text { id, text: "This app can't show this page yet. Open it in a browser.".into() },
                    _ => continue,
                });
            }
            Ok(out)
        };
        let controls = part("controls", &s.controls)?;
        let main = if lacking && !s.start.is_empty() { part("start", &s.start)? } else { part("main", &s.main)? };
        Ok(Json(ShownScreen { values: c.values(&s), id: s.id.clone(), name: s.name.clone(), about: s.about.clone(), by, shape: s.shape, controls, main }))
    }).await
}
