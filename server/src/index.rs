//! Everything the scenes page filters and sorts on, kept in memory. SQLite stays the truth. Each scene has a slot (its
//! position), and each tag and performer a set of slots, so a filter is a few set operations instead of a join over
//! millions of rows. What belongs to one person (ratings, plays) is kept apart and can only be asked for by that person.
use crate::{body, db::Db};
use anyhow::{Result, anyhow, bail, ensure};
use rayon::prelude::*;
use roaring::{RoaringBitmap, RoaringTreemap};
use rusqlite::{Connection, Row};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard};

/// One bit per slot.
#[derive(Clone, PartialEq, Debug)]
pub struct Bits { words: Vec<u64>, len: usize }
impl Bits {
    fn new(len: usize, full: bool) -> Self { let mut b = Self { words: vec![if full { !0 } else { 0 }; len.div_ceil(64)], len }; b.trim(); b }
    fn trim(&mut self) { if self.len % 64 > 0 { *self.words.last_mut().unwrap() &= (1 << (self.len % 64)) - 1; } }
    fn set(&mut self, i: u32) { self.words[i as usize / 64] |= 1 << (i % 64); }
    fn has(&self, i: u32) -> bool { self.words[i as usize / 64] >> (i % 64) & 1 == 1 }
    fn and(mut self, o: &Self) -> Self { for (a, b) in self.words.iter_mut().zip(&o.words) { *a &= b; } self }
    fn or(mut self, o: &Self) -> Self { for (a, b) in self.words.iter_mut().zip(&o.words) { *a |= b; } self }
    fn not(mut self) -> Self { for w in &mut self.words { *w = !*w; } self.trim(); self }
    fn count(&self) -> usize { self.words.iter().map(|w| w.count_ones() as usize).sum() }
    fn filter(len: usize, f: impl Fn(usize) -> bool + Sync) -> Self {
        let word = |w: usize| (w * 64..(w * 64 + 64).min(len)).fold(0, |a, i| a | (f(i) as u64) << (i % 64));
        Self { words: (0..len.div_ceil(64)).into_par_iter().with_min_len(64).map(word).collect(), len }
    }
    fn slots(&self) -> impl Iterator<Item = u32> + '_ {
        self.words.iter().enumerate().flat_map(|(i, w)| { let mut w = *w; std::iter::from_fn(move || (w != 0).then(|| { let b = w.trailing_zeros(); w &= w - 1; i as u32 * 64 + b })) })
    }
}

/// Who asks: whose `my.` fields these are, and which libraries they may see. None means all of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Viewer { pub profile: i64, pub libraries: Option<Vec<i64>>, /** May change things, so also sees what waits for review */ pub edits: bool, /** Only these scenes, such as those that fit a mood */ pub within: Option<Arc<Within>> }
impl Viewer {
    /// Nothing is kept from them, so nothing has to be checked. Ask this, never whether `libraries` is empty.
    pub fn sees_all(&self) -> bool { self.libraries.is_none() && self.within.is_none() }
    fn sees(&self, library: i64, scene: i64) -> bool { self.libraries.as_ref().is_none_or(|l| l.contains(&library)) && self.within.as_ref().is_none_or(|w| w.scenes.contains(scene as u64)) }
}
/// Some scenes, by their ids. Answers are kept under what a viewer looks like, so two with other scenes look different.
pub struct Within { mark: u64, scenes: RoaringTreemap, /** Where they are in the index, as of a reading of it: nearly every list needs that, some several times */ at: Mutex<Option<(u64, Option<Vec<i64>>, Bits)>> }
impl Within {
    pub fn new(ids: impl IntoIterator<Item = i64>) -> Self {
        use std::hash::{Hash, Hasher};
        let scenes: RoaringTreemap = ids.into_iter().map(|i| i as u64).collect();
        let mut h = std::hash::DefaultHasher::new();
        scenes.iter().for_each(|i| i.hash(&mut h));
        Self { mark: h.finish(), scenes, at: Mutex::default() }
    }
    pub fn len(&self) -> u64 { self.scenes.len() }
}
impl PartialEq for Within { fn eq(&self, o: &Self) -> bool { self.mark == o.mark && self.scenes == o.scenes } }
impl std::fmt::Debug for Within { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { write!(f, "{}:{:x}", self.scenes.len(), self.mark) } }

pub const NUMBERS: [&str; 15] = ["date", "created_at", "updated_at", "duration", "height", "size", "moments", "organized", "width", "frame_rate", "bit_rate", "tag_count", "performer_count", "production_date", "cover_size"];
/// Those of them that are dates, kept as text and compared by day.
const DATES: [&str; 2] = ["date", "production_date"];
/// Short texts that are looked up in the database, as they are seldom asked for. Blank is the same as nothing.
const TEXTS: [&str; 2] = ["code", "director"];
/// What a file has one of, from a short list, such as its codec. Kept as numbers for the words, lower case.
pub const CHOICES: [&str; 4] = ["video_codec", "audio_codec", "container", "orientation"];
/// The sound of a file that was read and has none: that is known, unlike the sound of one that wasn't read.
pub const SILENT: &str = "none";
pub const MINE: [&str; 8] = ["my.rating", "my.favorite", "my.plays", "my.last_played", "my.sparks", "my.resume", "my.watched", "my.unfinished"];
/// How much of it someone watched, in hundredths of its length: worked out when it is asked for, as either can change.
pub const PART: &str = "my.watched_part";
/// How far looking up a scene got, at any service, or at one with its address after a colon.
pub const LOOKUP: &str = "lookup";
const LOOKED: [&str; 4] = ["waiting", "linked", "nothing", "unknown"];
const COLUMNS: &str = "SELECT s.id,s.date,s.created_at,s.updated_at,f.duration,f.height,f.size,(SELECT count(*) FROM markers WHERE scene_id=s.id),s.organized,f.width,f.frame_rate,f.bit_rate,
    (SELECT count(*) FROM scene_tags WHERE scene_id=s.id),(SELECT count(*) FROM scene_performers WHERE scene_id=s.id),s.production_date,
    s.studio_id,s.title,iif(d.path='','',d.path||'/')||f.name,r.library_id,s.details IS NOT NULL,s.cover IS NOT NULL,f.id IS NOT NULL AND f.missing_since IS NULL,trim(coalesce(s.code,''))<>'',trim(coalesce(s.director,''))<>'',
    f.video_codec,iif(trim(coalesce(f.audio_codec,''))='' AND trim(coalesce(f.video_codec,''))<>'','none',f.audio_codec),f.container,
    CASE WHEN f.width>0 AND f.height>0 THEN CASE WHEN f.width>f.height THEN 'landscape' WHEN f.width<f.height THEN 'portrait' ELSE 'square' END END,r.id,d.path,f.id,
    CASE WHEN pic.width>0 AND pic.height>0 THEN max(pic.width,pic.height) END
    FROM scenes s LEFT JOIN files f ON f.id=s.file_id LEFT JOIN folders d ON d.id=f.folder_id LEFT JOIN roots r ON r.id=d.root_id LEFT JOIN pictures pic ON pic.hash=s.cover";

/// Whether captions are beside the file that plays, as a scan saw it. Read when it is asked for.
const CAPTIONS: &str = "captions";
/// Whether visual search has frames of the file that plays, as it is now. Read when it is asked for.
const INDEXED: &str = "indexed";
/// Counted when it is asked for, as it is seldom: the files of a scene that someone can see, and the services it is linked to.
const COUNTED: [&str; 2] = ["file_count", "service_count"];
/// Whether someone who is a favourite of mine is in it.
const LIKED: &str = "my.favorite_performer";
/// Yes or no for the file that plays: whether someone can see a copy of it, and whether it has a fingerprint of itself and
/// of its pictures. Fingerprints are read when it is asked for.
const PRINTS: [&str; 3] = ["duplicate", "fingerprint", "looks"];

/// Slots in ascending order, then those without a value.
struct Order { sorted: Vec<u32>, empty: Vec<u32> }
pub struct Name { pub id: i64, pub name: String, pub picture: Option<String>, parent: Option<i64>, /** The name and other names, lower case. */ said: Vec<String>, also: Vec<String> }
/// A folder with something in it, itself or below it.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct FolderCount { /** For the condition `folder`: the number of the library's folder, then the path in it */ #[schema(example = "2/films/new")] pub id: String, #[schema(example = "new")] pub name: String, /** The folders it is in, from the library's own */ #[schema(example = "videos/films")] pub within: String, pub count: u64 }
/// One of the lists of the filter panel. `scene.tags` are the tags of the scenes moments are in.
#[derive(serde::Deserialize, utoipa::ToSchema, Clone, Copy, PartialEq, Debug)]
pub enum ListKind { #[serde(rename = "tags")] Tags, #[serde(rename = "scene.tags")] SceneTags, #[serde(rename = "performers")] Performers, #[serde(rename = "performers.tags")] PerformerTags, #[serde(rename = "studio")] Studio, #[serde(rename = "collections")] Collections, #[serde(rename = "folder")] Folder }
/// A folder is known by the number of its library's folder and the path in it, all else by a number.
#[derive(serde::Serialize, serde::Deserialize, utoipa::ToSchema, Clone, PartialEq, Debug)]
#[serde(untagged)]
pub enum ListId { Number(i64), Text(String) }
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ListWant {
    pub list: ListKind, /** At most this many, up to 100 */ #[schema(example = 7)] pub limit: usize,
    /** Only names with this in them, capitals or not */ #[serde(default)] pub find: String, /** After those, also the others */ #[serde(default)] pub fill: bool,
    /** Answered apart, in `kept`, and not counted: those that are chosen already */ #[serde(default)] pub keep: Vec<ListId>,
}
#[derive(serde::Serialize, utoipa::ToSchema, Debug)]
pub struct ListItem { pub id: ListId, /** Of a folder whose name others have too, also where it is */ pub name: String, pub count: u64 }
#[derive(serde::Serialize, utoipa::ToSchema, Debug)]
pub struct FilterList { /** Most scenes or moments first */ pub items: Vec<ListItem>, pub kept: Vec<ListItem>, /** How many fit `find`; all of them without it */ pub fits: usize, /** How many there are whatever they are called */ pub all: usize }
impl ListWant {
    fn cut<'a>(&self, l: impl Iterator<Item = (ListId, &'a str, u64)>) -> FilterList {
        let (find, most) = (self.find.trim().to_lowercase(), self.limit.min(100));
        let item = |(id, name, count): (ListId, &str, u64)| ListItem { id, name: name.into(), count };
        let (mut out, mut rest) = (FilterList { items: vec![], kept: vec![], fits: 0, all: 0 }, vec![]);
        for x in l {
            if self.keep.contains(&x.0) { out.kept.push(item(x)); continue }
            out.all += 1;
            if find.is_empty() || x.1.to_lowercase().contains(&find) { out.fits += 1; if out.items.len() < most { out.items.push(item(x)); } }
            else if self.fill && rest.len() < most { rest.push(item(x)); }
        }
        rest.truncate(most - out.items.len());
        out.items.extend(rest);
        out
    }
}
/// Folders by the names they are shown with. One name can be used in many places, such as "new", and those also say
/// where they are: the folder they are in, or the whole way there if that is not enough.
fn told_apart(all: Vec<FolderCount>) -> Vec<(String, String, u64)> {
    let near = |f: &FolderCount| if f.within.is_empty() { f.name.clone() } else { format!("{} in {}", f.name, f.within.rsplit('/').next().unwrap_or_default()) };
    let (mut same, mut still): (HashMap<String, usize>, HashMap<String, usize>) = Default::default();
    for f in &all { *same.entry(f.name.to_lowercase()).or_default() += 1; }
    let many = |f: &FolderCount| same[&f.name.to_lowercase()] > 1;
    for f in all.iter().filter(|f| many(f)) { *still.entry(near(f).to_lowercase()).or_default() += 1; }
    let names: Vec<String> = all.iter().map(|f| if !many(f) { f.name.clone() } else { let n = near(f); if still[&n.to_lowercase()] > 1 && !f.within.is_empty() { format!("{} in {}", f.name, f.within) } else { n } }).collect();
    all.into_iter().zip(names).map(|(f, n)| (f.id, n, f.count)).collect()
}
/// A studio in the list of all of them; `newest` are scene ids.
pub struct StudioRow { pub id: i64, pub name: String, pub picture: Option<String>, pub parent: Option<i64>, pub scenes: u64, pub own: u64, pub below: usize, pub newest: Vec<i64> }
/// A studio with those above it, top first, and those right below it: id, name, picture and scenes seen.
pub struct StudioTree { pub id: i64, pub name: String, pub picture: Option<String>, pub above: Vec<(i64, String)>, pub below: Vec<(i64, String, Option<String>, u64)>, pub scenes: u64, pub own: u64 }
/// What scenes can be filtered by about the people in them.
#[derive(Default)]
struct Person { born: Option<String>, cm: f64, cup: f64, hips: f64, facts: HashMap<&'static str, String> }
const FACTS: [&str; 6] = ["type", "hair", "breasts", "butt", "shape", "country"];
/// One person's own numbers, per slot.
type Mine = [Vec<f64>; 8];

#[derive(Default)]
struct Data {
    /** Another number each time anything in here was read, as scenes may have moved then */ reading: u64,
    ids: Vec<i64>,
    numbers: [Vec<f64>; NUMBERS.len()], // NaN = empty
    studio: Vec<i64>,       // 0 = none
    library: Vec<i64>,      // 0 = no file, so no library
    title: Vec<Box<str>>,   // lower case, or the path if there is no title
    has: Vec<[bool; 6]>,    // title, details, cover, file, code, director
    path: Vec<Box<str>>,    // lower case
    file: Vec<i64>,         // the one that plays, 0 = none
    folder: Vec<u32>,       // a place in `folders`, 0 = no file
    folders: Vec<(i64, Box<str>)>, // the folder of a library, and the path in it; the first is none
    folder_at: HashMap<(i64, Box<str>), u32>,
    choices: [Vec<u32>; CHOICES.len()], // a place in `said`, 0 = not known
    said: Vec<Box<str>>,
    dates: Vec<Option<Box<str>>>,
    people_of: Vec<Box<[i64]>>,
    tags: HashMap<i64, RoaringBitmap>,
    people: HashMap<i64, RoaringBitmap>,
    services: HashMap<String, RoaringBitmap>,
    tag_children: HashMap<i64, Vec<i64>>,
    studio_children: HashMap<i64, Vec<i64>>,
    names: HashMap<&'static str, Vec<Name>>,
    persons: HashMap<i64, Person>,
    orders: Mutex<HashMap<String, Arc<Order>>>,
    mine: RwLock<HashMap<i64, Arc<Mine>>>,
    /** In scene order, then by time */ moments: Vec<Moment>,
}
/// One moment of a scene, kept beside the scenes so that it is found the same way.
struct Moment { id: i64, slot: u32, seconds: f64, end: Option<f64>, created: i64, /** Lower case */ title: Option<Box<str>>, /** Its tag first, then the others */ tags: Box<[i64]> }
const MOMENTS: &str = "SELECT m.id,m.scene_id,m.seconds,m.created_at,m.title,m.tag_id,(SELECT group_concat(t.tag_id) FROM marker_tags t WHERE t.marker_id=m.id AND t.tag_id IS NOT m.tag_id),m.end_seconds FROM markers m";
fn read_moments(c: &Connection, scene: Option<i64>, ids: &[i64], into: &mut Vec<Moment>) -> Result<()> {
    let mut q = c.prepare_cached(&format!("{MOMENTS}{}", if scene.is_some() { " WHERE m.scene_id=?1" } else { " WHERE ?1 IS NULL" }))?;
    let mut rows = q.query([scene])?;
    while let Some(r) = rows.next()? {
        let Ok(slot) = ids.binary_search(&r.get(1)?) else { continue };
        let more: Option<String> = r.get(6)?;
        let tags: Vec<i64> = r.get::<_, Option<i64>>(5)?.into_iter().chain(more.iter().flat_map(|m| m.split(',').filter_map(|x| x.parse().ok()))).collect();
        into.push(Moment { id: r.get(0)?, slot: slot as u32, seconds: r.get(2)?, end: r.get(7)?, created: r.get(3)?, title: r.get::<_, Option<String>>(4)?.filter(|t| !t.is_empty()).map(|t| t.to_lowercase().into()), tags: tags.into() });
    }
    Ok(())
}
fn in_order(m: &mut [Moment]) { m.sort_by(|a, b| a.slot.cmp(&b.slot).then(a.seconds.total_cmp(&b.seconds)).then(a.id.cmp(&b.id))); }
#[derive(Default)]
pub struct Index { data: RwLock<Data>, /** One change at a time, so an older reading never replaces a newer one. */ changing: Mutex<()> }

/// The year and month of a moment in time, as 202103.
fn month(at: i64) -> i64 {
    // Days since March of the year 0, in turns of 400 years.
    let z = at.div_euclid(86400) + 719_468;
    let turn = z.rem_euclid(146_097);
    let year = (turn - turn / 1460 + turn / 36_524 - turn / 146_096) / 365;
    let m = (5 * (turn - (365 * year + year / 4 - year / 100)) + 2) / 153;
    let m = if m < 10 { m + 3 } else { m - 9 };
    (year + z.div_euclid(146_097) * 400 + (m <= 2) as i64) * 100 + m
}
/// "2024-05-01" as 20240501, so dates compare as numbers. What isn't known counts as 0, so 2019 comes before 2019-04.
pub fn day(s: &str) -> f64 {
    let d: String = s.chars().take(10).filter(char::is_ascii_digit).collect();
    format!("{d:0<8}").parse().unwrap_or(f64::NAN)
}
/// Someone's age at a date. Parts that aren't known count as the first.
pub fn age(born: &str, at: &str) -> Option<f64> {
    let p = |s: &str| { let mut i = s.get(..10).unwrap_or(s).split('-').map(|x| x.parse::<i64>().ok()); Some((i.next()??, i.next().flatten().unwrap_or(1), i.next().flatten().unwrap_or(1))) };
    let (b, a) = (p(born)?, p(at)?);
    Some((a.0 - b.0 - ((a.1, a.2) < (b.1, b.2)) as i64) as f64)
}
fn or_nan(v: Option<i64>) -> f64 { v.map_or(f64::NAN, |v| v as f64) }

impl Data {
    fn choice(&self, field: &str) -> Option<&[u32]> { CHOICES.iter().position(|f| *f == field).map(|i| &self.choices[i][..]) }
    /// For each field with a short list, how many of these slots have each value, most first.
    fn choices(&self, slots: impl Iterator<Item = u32>) -> Choices {
        let mut n = vec![[0u64; CHOICES.len()]; self.said.len().max(1)];
        let mut each = vec![0u64; self.ids.len()];
        for s in slots { each[s as usize] += 1; for (i, l) in self.choices.iter().enumerate() { n[l[s as usize] as usize][i] += 1; } }
        CHOICES.iter().enumerate().map(|(i, f)| {
            let mut v: Vec<(String, u64)> = self.said.iter().zip(&n).skip(1).filter(|(_, n)| n[i] > 0).map(|(w, n)| (w.to_string(), n[i])).collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            (*f, v)
        }).chain([{
            // The services are counted like them, though a scene can be linked to several.
            let mut v: Vec<(String, u64)> = self.services.iter().map(|(s, l)| (s.clone(), l.iter().map(|s| each[s as usize]).sum())).filter(|x| x.1 > 0).collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            ("services", v)
        }]).collect()
    }
    /// How often someone with each tag is in these slots. Two of them in one scene count once.
    fn people_tags(&self, c: &Connection, slots: impl Iterator<Item = u32>) -> Result<HashMap<i64, u64>> {
        let mut sets: HashMap<i64, RoaringBitmap> = HashMap::new();
        let mut q = c.prepare_cached("SELECT tag_id,performer_id FROM performer_tags")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? { if let Some(s) = self.people.get(&r.get(1)?) { *sets.entry(r.get(0)?).or_default() |= s; } }
        if sets.is_empty() { return Ok(HashMap::new()); }
        let mut each = vec![0u64; self.ids.len()];
        for s in slots { each[s as usize] += 1; }
        Ok(sets.into_iter().map(|(t, l)| (t, l.iter().map(|s| each[s as usize]).sum())).filter(|x| x.1 > 0).collect())
    }
    fn slot(&self, id: i64) -> Option<u32> { self.ids.binary_search(&id).ok().map(|i| i as u32) }

    fn load(c: &Connection) -> Result<Self> {
        let mut d = Self { reading: next_reading(), ..Self::default() };
        let mut q = c.prepare(&format!("{COLUMNS} ORDER BY s.id"))?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? { d.put(r)?; }
        let sets = |sql: &str, mut f: Box<dyn FnMut(u32, &Row) -> Result<()> + '_>, ids: &[i64]| -> Result<()> {
            let mut q = c.prepare(sql)?;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? { if let Ok(s) = ids.binary_search(&r.get(0)?) { f(s as u32, r)?; } }
            Ok(())
        };
        let mut people_of: Vec<Vec<i64>> = vec![vec![]; d.ids.len()];
        sets("SELECT scene_id,tag_id FROM scene_tags", Box::new(|s, r| { d.tags.entry(r.get(1)?).or_default().insert(s); Ok(()) }), &d.ids)?;
        sets("SELECT scene_id,performer_id FROM scene_performers", Box::new(|s, r| { let p = r.get(1)?; d.people.entry(p).or_default().insert(s); people_of[s as usize].push(p); Ok(()) }), &d.ids)?;
        sets("SELECT item,service FROM external_ids WHERE kind='scene'", Box::new(|s, r| { d.services.entry(r.get(1)?).or_default().insert(s); Ok(()) }), &d.ids)?;
        d.people_of = people_of.into_iter().map(Into::into).collect();
        let mut moments = vec![];
        read_moments(c, None, &d.ids, &mut moments)?;
        in_order(&mut moments);
        d.moments = moments;
        d.load_names(c)?;
        Ok(d)
    }
    fn put(&mut self, r: &Row) -> Result<()> {
        let title: Option<String> = r.get(16)?;
        let path = r.get::<_, Option<String>>(17)?.unwrap_or_default().to_lowercase().into_boxed_str();
        self.ids.push(r.get(0)?);
        let date: Option<String> = r.get(1)?;
        for (i, name) in NUMBERS.iter().enumerate() {
            // A date without a digit in it is no date.
            let v = if *name == "cover_size" { r.get(27 + CHOICES.len())? } else if DATES.contains(name) { r.get::<_, Option<String>>(i + 1)?.filter(|d| d.bytes().any(|b| b.is_ascii_digit())).map(|d| day(&d)) } else { r.get(i + 1)? };
            self.numbers[i].push(v.unwrap_or(f64::NAN));
        }
        self.dates.push(date.map(Into::into));
        self.studio.push(r.get::<_, Option<i64>>(15)?.unwrap_or(0));
        self.library.push(r.get::<_, Option<i64>>(18)?.unwrap_or(0));
        self.has.push([title.is_some(), r.get(19)?, r.get(20)?, r.get(21)?, r.get(22)?, r.get(23)?]);
        self.title.push(title.map_or_else(|| path.clone(), |t| t.to_lowercase().into()));
        self.path.push(path);
        self.file.push(r.get::<_, Option<i64>>(26 + CHOICES.len())?.unwrap_or(0));
        let at = match r.get::<_, Option<i64>>(24 + CHOICES.len())? {
            None => 0,
            Some(root) => {
                if self.folders.is_empty() { self.folders.push((0, "".into())); }
                let key = (root, r.get::<_, String>(25 + CHOICES.len())?.into_boxed_str());
                match self.folder_at.get(&key) { Some(i) => *i, None => { let i = self.folders.len() as u32; self.folders.push(key.clone()); self.folder_at.insert(key, i); i } }
            }
        };
        self.folder.push(at);
        for i in 0..CHOICES.len() {
            let word = r.get::<_, Option<String>>(24 + i)?.map(|w| w.trim().to_lowercase()).unwrap_or_default();
            let at = self.said.iter().position(|s| **s == *word).unwrap_or_else(|| { if self.said.is_empty() { self.said.push("".into()); } if !word.is_empty() { self.said.push(word.into()); } self.said.len() - 1 });
            self.choices[i].push(at as u32);
        }
        Ok(())
    }
    /// Reads some scenes again, also new ones. False if that can't be done in place, such as when one is gone.
    fn read_again(&mut self, c: &Connection, ids: &[i64]) -> Result<bool> {
        self.reading = next_reading();
        let mut ids = ids.to_vec();
        ids.sort(); ids.dedup();
        let ids_again = ids.clone();
        for id in ids {
            let mut q = c.prepare_cached(&format!("{COLUMNS} WHERE s.id=?1"))?;
            let mut rows = q.query([id])?;
            let Some(r) = rows.next()? else { if self.slot(id).is_some() { return Ok(false) } else { continue } };
            let s = match self.slot(id) {
                Some(s) => {
                    // Added at the end like a new one, then put in its old place.
                    self.put(r)?;
                    let i = s as usize;
                    self.ids.pop();
                    for n in &mut self.numbers { n.swap_remove(i); }
                    self.studio.swap_remove(i); self.library.swap_remove(i); self.title.swap_remove(i); self.has.swap_remove(i); self.path.swap_remove(i); self.file.swap_remove(i); self.folder.swap_remove(i); self.dates.swap_remove(i);
                    for l in &mut self.choices { l.swap_remove(i); }
                    for set in self.tags.values_mut().chain(self.people.values_mut()).chain(self.services.values_mut()) { set.remove(s); }
                    s
                }
                None if self.ids.last().is_none_or(|l| *l < id) => { self.put(r)?; self.people_of.push([].into()); self.ids.len() as u32 - 1 }
                None => return Ok(false),
            };
            let list = |sql: &str| -> Result<Vec<i64>> { Ok(c.prepare_cached(sql)?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?) };
            for t in list("SELECT tag_id FROM scene_tags WHERE scene_id=?1")? { self.tags.entry(t).or_default().insert(s); }
            let people = list("SELECT performer_id FROM scene_performers WHERE scene_id=?1")?;
            for p in &people { self.people.entry(*p).or_default().insert(s); }
            self.people_of[s as usize] = people.into();
            let mut q = c.prepare_cached("SELECT service FROM external_ids WHERE kind='scene' AND item=?1")?;
            let mut rows = q.query([id])?;
            while let Some(r) = rows.next()? { self.services.entry(r.get(0)?).or_default().insert(s); }
        }
        let slots: HashSet<u32> = ids_again.iter().filter_map(|i| self.slot(*i)).collect();
        self.moments.retain(|m| !slots.contains(&m.slot));
        let mut moments = std::mem::take(&mut self.moments);
        for id in &ids_again { read_moments(c, Some(*id), &self.ids, &mut moments)?; }
        in_order(&mut moments);
        self.moments = moments;
        // Those that became empty were there only through these scenes.
        self.tags.retain(|_, s| !s.is_empty()); self.people.retain(|_, s| !s.is_empty()); self.services.retain(|_, s| !s.is_empty());
        self.orders.get_mut().unwrap().clear();
        self.mine.get_mut().unwrap().clear();
        Ok(true)
    }
    fn load_names(&mut self, c: &Connection) -> Result<()> {
        for (kind, one, sql) in [("tags", "tag", "SELECT id,name,picture,NULL FROM tags"), ("performers", "performer", "SELECT id,name,picture,NULL FROM performers"), ("studio", "studio", "SELECT id,name,picture,parent_id FROM studios")] {
            let mut also: HashMap<i64, Vec<String>> = HashMap::new();
            let mut q = c.prepare("SELECT item,alias FROM aliases WHERE kind=?1 ORDER BY alias")?;
            let mut rows = q.query([one])?;
            while let Some(r) = rows.next()? { also.entry(r.get(0)?).or_default().push(r.get(1)?); }
            let list = c.prepare(sql)?.query_map([], |r| {
                let (id, name): (i64, String) = (r.get(0)?, r.get(1)?);
                let also = also.remove(&id).unwrap_or_default();
                Ok(Name { id, said: std::iter::once(&name).chain(&also).map(|n| n.to_lowercase()).collect(), name, picture: r.get(2)?, parent: r.get(3)?, also })
            })?.collect::<rusqlite::Result<_>>()?;
            self.names.insert(kind, list);
        }
        let mut q = c.prepare("SELECT parent_id,child_id FROM tag_parents")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? { self.tag_children.entry(r.get(0)?).or_default().push(r.get(1)?); }
        for n in &self.names["studio"] { if let Some(p) = n.parent { self.studio_children.entry(p).or_default().push(n.id); } }
        let mut q = c.prepare("SELECT id,birthdate,height_cm,bust,cup,waist,hips,breast_type,hair_color,country,gender FROM performers")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let (cm, hips): (Option<i64>, Option<i64>) = (r.get(2)?, r.get(6)?);
            let cup = r.get::<_, Option<String>>(4)?.and_then(|c| body::cup(&c));
            let b = body::body(r.get::<_, Option<String>>(10)?.as_deref(), cm, r.get(3)?, cup, r.get(5)?, hips);
            let facts = [("type", r.get::<_, Option<String>>(7)?), ("hair", r.get::<_, Option<String>>(8)?.map(|h| h.to_lowercase())), ("country", r.get(9)?), ("breasts", b.breasts.map(Into::into)), ("butt", b.butt.map(Into::into)), ("shape", b.shape.map(Into::into))];
            self.persons.insert(r.get(0)?, Person { born: r.get(1)?, cm: or_nan(cm), cup: or_nan(cup), hips: or_nan(hips), facts: facts.into_iter().filter_map(|(k, v)| Some((k, v?))).collect() });
        }
        Ok(())
    }

    /// The numbers of one person, read the first time they are needed.
    fn mine(&self, c: &Connection, person: i64) -> Result<Arc<Mine>> {
        if let Some(m) = self.mine.read().unwrap().get(&person) { return Ok(m.clone()); }
        // Held while reading, so a change made meanwhile isn't overwritten by what was read before it.
        let mut all = self.mine.write().unwrap();
        let m = Arc::new(self.read_mine(c, person, None)?);
        all.insert(person, m.clone());
        Ok(m)
    }
    fn read_mine(&self, c: &Connection, person: i64, only: Option<(i64, Mine)>) -> Result<Mine> {
        // Without a rating, a play or any watching there is nothing to know; the rest is none.
        const UNKNOWN: [usize; 3] = [0, 3, 6];
        let n = self.ids.len();
        let (scene, mut m) = match only { Some((s, m)) => (Some(s), m), None => (None, std::array::from_fn(|i| vec![if UNKNOWN.contains(&i) { f64::NAN } else { 0.0 }; n])) };
        if let Some(s) = scene.and_then(|s| self.slot(s)) { for (i, v) in m.iter_mut().enumerate() { v[s as usize] = if UNKNOWN.contains(&i) { f64::NAN } else { 0.0 }; } }
        let one = |col: &str| scene.map_or(String::new(), |s| format!(" AND {col}={s}"));
        for (sql, into) in [
            (format!("SELECT item,rating FROM ratings WHERE profile_id=?1 AND kind='scene'{}", one("item")), vec![0]),
            (format!("SELECT item,1 FROM favorites WHERE profile_id=?1 AND kind='scene'{}", one("item")), vec![1]),
            (format!("SELECT scene_id,count(*),max(at) FROM history WHERE profile_id=?1 AND what='play'{} GROUP BY 1", one("scene_id")), vec![2, 3]),
            (format!("SELECT scene_id,count(*) FROM ({}) WHERE 1{} GROUP BY 1", crate::sparks::OF_SCENES, one("scene_id")), vec![4]),
            (format!("SELECT scene_id,resume_at,watched,CAST(resume_at>0 AS REAL) FROM progress WHERE profile_id=?1{}", one("scene_id")), vec![5, 6, 7]),
        ] {
            let mut q = c.prepare_cached(&sql)?;
            let mut rows = q.query([person])?;
            while let Some(r) = rows.next()? { if let Some(s) = self.slot(r.get(0)?) { for (k, i) in into.iter().enumerate() { m[*i][s as usize] = r.get(k + 1)?; } } }
        }
        Ok(m)
    }

    /// The ids, plus everything below them if `children`.
    fn family(tree: &HashMap<i64, Vec<i64>>, ids: &[i64], children: bool) -> HashSet<i64> {
        let mut all: HashSet<i64> = ids.iter().copied().collect();
        let mut todo = if children { ids.to_vec() } else { vec![] };
        while let Some(i) = todo.pop() { for c in tree.get(&i).into_iter().flatten() { if all.insert(*c) { todo.push(*c); } } }
        all
    }
}

fn operation<'a>(o: &'a Map<String, Value>, default: &'a str) -> Result<&'a str> {
    match o.get("op") {
        Some(op) => op.as_str().ok_or_else(|| anyhow!("a condition's \"op\" must be text")),
        None => Ok(default),
    }
}

/// One question: the data, the person asking, and the database for the few things that aren't in memory.
fn next_reading() -> u64 { static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1 }
struct Ask<'a> { d: &'a Data, c: &'a Connection, who: &'a Viewer }
impl Ask<'_> {
    fn n(&self) -> usize { self.d.ids.len() }
    fn visible(&self) -> Bits {
        if self.who.sees_all() { return Bits::new(self.n(), true) }
        let look = || Bits::filter(self.n(), |i| self.who.sees(self.d.library[i], self.d.ids[i]));
        let Some(w) = &self.who.within else { return look() };
        if let Some((reading, libraries, b)) = &*w.at.lock().unwrap() && *reading == self.d.reading && *libraries == self.who.libraries { return b.clone() }
        let b = look();
        *w.at.lock().unwrap() = Some((self.d.reading, self.who.libraries.clone(), b.clone()));
        b
    }
    fn eval(&self, v: &Value, depth: usize) -> Result<Bits> {
        ensure!(depth < 20, "the filter is nested too deeply");
        let o = v.as_object().ok_or_else(|| anyhow!("a filter must be an object, got {v}"))?;
        for key in ["all", "any", "not", "performer"] {
            let Some(x) = o.get(key) else { continue };
            ensure!(o.len() == 1, "\"{key}\" can't be combined with other keys");
            match key {
                "not" => return Ok(self.eval(x, depth + 1)?.not()),
                "performer" => return self.performer(x),
                _ => {}
            }
            let mut out = Bits::new(self.n(), key == "all");
            for x in x.as_array().ok_or_else(|| anyhow!("\"{key}\" must be a list"))? {
                let b = self.eval(x, depth + 1)?;
                out = if key == "all" { out.and(&b) } else { out.or(&b) };
            }
            return Ok(out);
        }
        self.leaf(o)
    }
    fn from_sets<'b>(&self, sets: impl Iterator<Item = &'b RoaringBitmap>) -> Bits {
        let mut b = Bits::new(self.n(), false);
        for s in sets.flatten() { b.set(s); }
        b
    }
    /// Per slot, whether its file has a copy that can be seen, or a fingerprint. A copy has a fingerprint of the same kind with the
    /// same value, and the same size: the same value of another kind says nothing.
    fn prints(&self, field: &str) -> Result<Vec<f64>> {
        let mut some: HashSet<i64> = HashSet::new();
        if field == "duplicate" {
            let mut q = self.c.prepare_cached("SELECT p.file_id,p.type,lower(p.value),f.size,r.library_id FROM fingerprints p JOIN files f ON f.id=p.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id
                WHERE p.type IN ('oshash','md5') AND p.value<>'' AND f.missing_since IS NULL AND EXISTS(SELECT 1 FROM scene_files WHERE file_id=f.id)")?;
            let mut rows = q.query([])?;
            let mut first: HashMap<(bool, String, i64), i64> = HashMap::new();
            // A copy that only belongs to scenes they don't see is none to them.
            let of_seen: Option<HashSet<i64>> = self.who.within.as_ref().map(|w| -> Result<_> { Ok(self.c.prepare_cached("SELECT file_id,scene_id FROM scene_files")?.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<Vec<(i64, i64)>>>()?.into_iter().filter(|x| w.scenes.contains(x.1 as u64)).map(|x| x.0).collect()) }).transpose()?;
            while let Some(r) = rows.next()? {
                if let Some(f) = &of_seen && !f.contains(&r.get(0)?) { continue; }
                if self.who.libraries.as_ref().is_some_and(|l| !r.get(4).is_ok_and(|x| l.contains(&x))) { continue; }
                let file = r.get(0)?;
                if let Some(other) = first.insert((r.get::<_, String>(1)? == "md5", r.get(2)?, r.get(3)?), file) { some.extend([file, other]); }
            }
        } else {
            let mut q = self.c.prepare_cached("SELECT file_id FROM fingerprints WHERE value<>'' AND iif(?1,type='phash',type IN ('oshash','md5'))")?;
            let mut rows = q.query([field == "looks"])?;
            while let Some(r) = rows.next()? { some.insert(r.get(0)?); }
        }
        Ok(self.d.file.iter().map(|f| if *f == 0 { f64::NAN } else { some.contains(f) as i64 as f64 }).collect())
    }
    /// Scenes where one and the same performer fits everything, with the age they had then.
    fn performer(&self, v: &Value) -> Result<Bits> {
        let o = v.as_object().ok_or_else(|| anyhow!("\"performer\" must be an object"))?;
        let mut limits: HashMap<&str, (f64, f64)> = HashMap::new();
        let mut facts: Vec<(bool, &'static str, Vec<&str>)> = vec![];
        for (k, v) in o {
            match k.as_str() {
                k @ ("age" | "cm" | "cup" | "hips") => {
                    let a = v.as_array().filter(|a| a.len() == 2).ok_or_else(|| anyhow!("{k} needs [from, to]; leave one empty with null"))?;
                    // Forms send text, and an empty one for no limit.
                    let one = |v: &Value, none: f64| match v { Value::Null => Ok(none), Value::String(s) if s.is_empty() => Ok(none), Value::String(s) => s.parse().map_err(|_| anyhow!("{k} can't be {s:?}")), v => v.as_f64().ok_or_else(|| anyhow!("{k} can't be {v}")) };
                    let l = (one(&a[0], f64::NEG_INFINITY)?, one(&a[1], f64::INFINITY)?);
                    if l != (f64::NEG_INFINITY, f64::INFINITY) { limits.insert(k, l); }
                }
                k @ ("in" | "out") => for (f, v) in v.as_object().ok_or_else(|| anyhow!("{k} must be an object"))? {
                    let f = FACTS.iter().find(|x| *x == f).ok_or_else(|| anyhow!("unknown performer field {f:?}"))?;
                    facts.push((k == "in", f, v.as_array().ok_or_else(|| anyhow!("{f} needs a list"))?.iter().filter_map(Value::as_str).collect()));
                },
                k => bail!("unknown performer field {k:?}"),
            }
        }
        // A value that isn't known is within no limits.
        let within = |k: &str, v: f64| limits.get(k).is_none_or(|(a, b)| v >= *a && v <= *b);
        let fits: HashMap<i64, &Person> = self.d.persons.iter().filter(|(_, p)| within("cm", p.cm) && within("cup", p.cup) && within("hips", p.hips)
            && facts.iter().all(|(want, f, v)| p.facts.get(f).is_some_and(|x| v.contains(&x.as_str())) == *want)).map(|(i, p)| (*i, p)).collect();
        if !limits.contains_key("age") { return Ok(self.from_sets(fits.keys().filter_map(|i| self.d.people.get(i)))); }
        Ok(Bits::filter(self.n(), |s| self.d.dates[s].as_deref().is_some_and(|at| self.d.people_of[s].iter().any(|p| fits.get(p).and_then(|p| age(p.born.as_deref()?, at)).is_some_and(|a| within("age", a))))))
    }
    /// The scenes in any of these collections, or in one at all. Read as it is asked: collections change without the scenes being read again.
    fn collected(&self, which: Option<&[i64]>) -> Result<Bits> {
        let mut b = Bits::new(self.n(), false);
        let mut q = self.c.prepare_cached("SELECT DISTINCT scene_id FROM collection_scenes WHERE ?1 IS NULL OR collection_id IN (SELECT value FROM json_each(?1))")?;
        let mut rows = q.query([which.map(serde_json::to_string).transpose()?])?;
        while let Some(r) = rows.next()? { if let Some(s) = self.d.slot(r.get(0)?) { b.set(s); } }
        Ok(b)
    }
    /// How much each collection has, most first, where each scene weighs this much. Those with nothing aren't in it.
    fn collections(&self, weigh: impl Fn(u32) -> u64, limit: usize) -> Result<Vec<Count>> {
        let mut n: HashMap<i64, u64> = HashMap::new();
        let mut q = self.c.prepare_cached("SELECT collection_id,scene_id FROM collection_scenes")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? { let w = self.d.slot(r.get(1)?).map_or(0, &weigh); if w > 0 { *n.entry(r.get(0)?).or_default() += w; } }
        let mut out: Vec<Count> = self.c.prepare_cached("SELECT id,name FROM collections ORDER BY name")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<(i64, String)>>>()?
            .into_iter().filter_map(|(id, name)| Some(Count { id, name, count: *n.get(&id)? })).collect();
        out.sort_by_key(|x| std::cmp::Reverse(x.count));
        out.truncate(limit);
        Ok(out)
    }
    /// Folders with what is below them, most first. A scene that is given twice counts twice.
    fn folders(&self, slots: impl Iterator<Item = u32>) -> Result<Vec<FolderCount>> {
        let (d, c) = (self.d, self.c);
        let mut direct = vec![0u64; d.folders.len().max(1)];
        for s in slots { direct[d.folder[s as usize] as usize] += 1; }
        let mut all: HashMap<(i64, &str), u64> = HashMap::new();
        for ((root, path), n) in d.folders.iter().zip(&direct).skip(1).filter(|x| *x.1 > 0) {
            let mut p: &str = path;
            loop {
                *all.entry((*root, p)).or_default() += n;
                if p.is_empty() { break; }
                p = p.rsplit_once('/').map_or("", |x| x.0);
            }
        }
        // Of a library's folder only its own name is told, never where it is on the server.
        let roots: HashMap<i64, String> = c.prepare_cached("SELECT id,path FROM roots")?.query_map([], |r| { let (id, p): (i64, String) = (r.get(0)?, r.get(1)?); Ok((id, p.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("").to_string())) })?.collect::<rusqlite::Result<_>>()?;
        let mut out: Vec<FolderCount> = all.into_iter().map(|((root, path), count)| {
            let top = roots.get(&root).map_or("", |s| s.as_str());
            let (within, name) = match path.rsplit_once('/') { _ if path.is_empty() => (String::new(), top), Some((up, name)) => (format!("{top}/{up}"), name), None => (top.to_string(), path) };
            FolderCount { id: if path.is_empty() { root.to_string() } else { format!("{root}/{path}") }, name: name.to_string(), within, count }
        }).collect();
        out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| (&a.within, &a.name, &a.id).cmp(&(&b.within, &b.name, &b.id))));
        Ok(out)
    }
    fn leaf(&self, o: &Map<String, Value>) -> Result<Bits> {
        let (d, n) = (self.d, self.n());
        if let Some(k) = o.keys().find(|k| !["field", "op", "value", "children"].contains(&k.as_str())) { bail!("unknown key {k:?} in a condition"); }
        let field = o.get("field").and_then(Value::as_str).ok_or_else(|| anyhow!("a condition needs a \"field\""))?;
        let op = operation(o, "eq")?;
        let value = o.get("value").unwrap_or(&Value::Null);
        let children = o.get("children").and_then(Value::as_bool).unwrap_or(false);
        // One of someone's own, by its name. Nobody having it is no mistake: the last one may just have gone.
        if let Some(own) = field.strip_prefix(crate::custom::MARK) { let f = crate::custom::fits(self.c, "scene", own, op, value)?; return Ok(Bits::filter(n, |i| f.has(d.ids[i]))); }
        let ids = || -> Result<Vec<i64>> {
            let a = value.as_array().ok_or_else(|| anyhow!("{field} needs a list of ids"))?.iter().map(|v| v.as_i64().ok_or_else(|| anyhow!("{field} needs ids, not {v}"))).collect::<Result<Vec<_>>>()?;
            ensure!(op == "any", "{field} supports \"any\" and \"is_null\", not {op:?}");
            ensure!(!a.is_empty(), "{field} needs at least one id");
            Ok(a)
        };
        if let Some(service) = field.strip_prefix(LOOKUP).and_then(|r| if r.is_empty() { Some(None) } else { r.strip_prefix(':').map(Some) }) {
            ensure!(self.who.edits, "only someone who may edit can filter by {LOOKUP:?}");
            let want = value.as_array().filter(|a| op == "any" && !a.is_empty() && a.iter().all(|v| v.as_str().is_some_and(|v| LOOKED.contains(&v)))).ok_or_else(|| anyhow!("{LOOKUP} supports \"any\" with a list of {}", LOOKED.join(", ")))?;
            return self.looked_up(service, |state| want.iter().any(|w| w == state));
        }
        if field == "cover_size" && matches!(op, "is_unknown" | "is_missing") {
            let v = self.numbers(field)?;
            return Ok(Bits::filter(n, |i| if op == "is_missing" { !d.has[i][2] } else { d.has[i][2] && v[i].is_nan() }));
        }
        if op == "is_null" {
            let flag = |k: usize| Bits::filter(n, |i| !d.has[i][k]);
            return Ok(match field {
                "studio" => Bits::filter(n, |i| d.studio[i] == 0),
                "folder" => Bits::filter(n, |i| d.folder[i] == 0),
                "collections" => self.collected(None)?.not(),
                f if CHOICES.contains(&f) => { let v = d.choice(f).unwrap(); Bits::filter(n, |i| v[i] == 0) }
                "performers" => Bits::filter(n, |i| d.people_of[i].is_empty()),
                "tags" => self.from_sets(d.tags.values()).not(),
                "services" => self.from_sets(d.services.values()).not(),
                "performers.tags" => self.people_tagged(None)?.not(),
                "links" => self.linked(None)?.not(),
                "title" => flag(0), "details" => flag(1), "cover" => flag(2), "file" => flag(3), "code" => flag(4), "director" => flag(5),
                _ => { let v = self.numbers(field)?; Bits::filter(n, |i| v[i].is_nan()) }
            });
        }
        match field {
            "studio" => { let set = Data::family(&d.studio_children, &ids()?, children); return Ok(Bits::filter(n, |i| set.contains(&d.studio[i]))); }
            "tags" => { let set = Data::family(&d.tag_children, &ids()?, children); return Ok(self.from_sets(set.iter().filter_map(|i| d.tags.get(i)))); }
            // The scene's own and those of its moments, and what plugins found that waits for an answer: see moods.rs.
            "tags.anywhere" => {
                let set = Data::family(&d.tag_children, &ids()?, children);
                let mut b = self.from_sets(set.iter().filter_map(|i| d.tags.get(i)));
                for m in d.moments.iter().filter(|m| m.tags.iter().any(|t| set.contains(t))) { b.set(m.slot); }
                return Ok(b);
            }
            "tags.found" => {
                ensure!(self.who.edits, "only someone who may edit can filter by {field:?}");
                return self.proposed(&Data::family(&d.tag_children, &ids()?, children));
            }
            "performers.tags" => return self.people_tagged(Some(&Data::family(&d.tag_children, &ids()?, children))),
            "performers" => return Ok(self.from_sets(ids()?.iter().collect::<HashSet<_>>().into_iter().filter_map(|i| d.people.get(i)))),
            "collections" => return self.collected(Some(&ids()?)),
            "id" => { let set: HashSet<i64> = ids()?.into_iter().collect(); return Ok(Bits::filter(n, |i| set.contains(&d.ids[i]))); }
            "services" => {
                ensure!(op == "any", "services supports \"any\" and \"is_null\", not {op:?}");
                let a = value.as_array().ok_or_else(|| anyhow!("services needs a list"))?;
                ensure!(a.iter().all(Value::is_string), "services needs a list of addresses");
                return Ok(self.from_sets(a.iter().filter_map(|s| d.services.get(s.as_str()?))));
            }
            "folder" => {
                ensure!(op == "any", "folder supports \"any\" and \"is_null\", not {op:?}");
                let a = value.as_array().filter(|a| !a.is_empty()).ok_or_else(|| anyhow!("folder needs a list of folders"))?;
                // The number of the library's folder, then the path in it: "2" or "2/films/new".
                let want = a.iter().map(|v| { let (root, path) = v.as_str().map(|s| s.split_once('/').unwrap_or((s, "")))?; Some((root.parse::<i64>().ok()?, path)) }).collect::<Option<Vec<_>>>().ok_or_else(|| anyhow!("a folder is written like \"2/films/new\""))?;
                let fits: Vec<bool> = d.folders.iter().map(|(root, path)| want.iter().any(|(r, p)| r == root && (**path == **p || children && (p.is_empty() || path.strip_prefix(p).is_some_and(|rest| rest.starts_with('/')))))).collect();
                return Ok(Bits::filter(n, |i| d.folder[i] != 0 && fits[d.folder[i] as usize]));
            }
            f if CHOICES.contains(&f) => {
                ensure!(op == "any", "{field} supports \"any\" and \"is_null\", not {op:?}");
                let a = value.as_array().filter(|a| !a.is_empty() && a.iter().all(Value::is_string)).ok_or_else(|| anyhow!("{field} needs a list of texts"))?;
                let want: Vec<u32> = a.iter().filter_map(|w| { let w = w.as_str()?.trim().to_lowercase(); d.said.iter().skip(1).position(|s| **s == *w).map(|i| i as u32 + 1) }).collect();
                let v = d.choice(f).unwrap();
                return Ok(Bits::filter(n, |i| want.contains(&v[i])));
            }
            "links" => {
                ensure!(op == "contains", "links supports \"contains\" and \"is_null\", not {op:?}");
                return self.linked(Some(value.as_str().map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| anyhow!("links needs text"))?));
            }
            "details" => {
                ensure!(op == "contains", "details supports \"contains\" and \"is_null\", not {op:?}");
                let text = value.as_str().ok_or_else(|| anyhow!("details needs text"))?;
                let mut b = Bits::new(n, false);
                let mut q = self.c.prepare_cached("SELECT id FROM scenes WHERE instr(lower(details),lower(?1))>0")?;
                let mut rows = q.query([text])?;
                while let Some(r) = rows.next()? { if let Some(s) = d.slot(r.get(0)?) { b.set(s); } }
                return Ok(b);
            }
            f if TEXTS.contains(&f) => {
                ensure!(["contains", "eq"].contains(&op), "{field} supports \"contains\", \"eq\" and \"is_null\", not {op:?}");
                let text = value.as_str().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).ok_or_else(|| anyhow!("{field} needs text"))?;
                let mut b = Bits::new(n, false);
                let mut q = self.c.prepare_cached(&format!("SELECT id,{f} FROM scenes WHERE {f} IS NOT NULL"))?;
                let mut rows = q.query([])?;
                while let Some(r) = rows.next()? {
                    let s = r.get::<_, String>(1)?.trim().to_lowercase();
                    if if op == "eq" { s == text } else { s.contains(&text) } { if let Some(s) = d.slot(r.get(0)?) { b.set(s); } }
                }
                return Ok(b);
            }
            "title" | "path" => {
                ensure!(["contains", "eq"].contains(&op), "{field} supports \"contains\", \"eq\" and \"is_null\", not {op:?}");
                let text = value.as_str().ok_or_else(|| anyhow!("{field} needs text"))?.to_lowercase();
                let fits = |s: &str| if op == "eq" { s == text } else { s.contains(&text) };
                return Ok(if field == "path" { Bits::filter(n, |i| fits(&d.path[i])) } else { Bits::filter(n, |i| d.has[i][0] && fits(&d.title[i])) });
            }
            _ => {}
        }
        // Everyone's age in a scene counts here, and one who fits is enough.
        let ages = field == "age_at_scene";
        let column = if ages { [][..].into() } else { self.numbers(field)? };
        let number = |v: &Value| match v {
            Value::Bool(b) => Ok(*b as i64 as f64),
            Value::Number(x) => Ok(x.as_f64().unwrap()),
            Value::String(s) if DATES.contains(&field) && s.chars().take(10).any(|c| c.is_ascii_digit()) => Ok(day(s)),
            _ => Err(anyhow!("{field} can't be compared with {v}")),
        };
        // Comparisons with NaN are false, so a scene without a value never fits.
        let test = |f: &(dyn Fn(f64) -> bool + Sync)| if ages { Bits::filter(n, |s| d.dates[s].as_deref().is_some_and(|at| d.people_of[s].iter().any(|p| d.persons.get(p).and_then(|p| age(p.born.as_deref()?, at)).is_some_and(f)))) } else { Bits::filter(n, |i| f(column[i])) };
        if op == "between" {
            let a = value.as_array().filter(|a| a.len() == 2).ok_or_else(|| anyhow!("between needs [from, to]"))?;
            let (from, to) = (number(&a[0])?, number(&a[1])?);
            return Ok(test(&|v| v >= from && v <= to));
        }
        ensure!(["eq", "gt", "gte", "lt", "lte"].contains(&op), "{field} supports eq, gt, gte, lt, lte, between and is_null, not {op:?}");
        let x = number(value)?;
        Ok(match op { "eq" => test(&|v| v == x), "gt" => test(&|v| v > x), "gte" => test(&|v| v >= x), "lt" => test(&|v| v < x), _ => test(&|v| v <= x) })
    }
    /// Scenes by how far looking them up got. It changes in the background and is seldom asked for, so it is read each time.
    fn looked_up(&self, service: Option<&str>, want: impl Fn(&str) -> bool) -> Result<Bits> {
        let (d, n) = (self.d, self.n());
        let read = |sql: &str| -> Result<Bits> {
            let mut b = Bits::new(n, false);
            let mut q = self.c.prepare_cached(sql)?;
            let mut rows = q.query([service])?;
            while let Some(r) = rows.next()? { if let Some(s) = d.slot(r.get(0)?) { b.set(s); } }
            Ok(b)
        };
        let tied = match service { Some(s) => self.from_sets(d.services.get(s).into_iter()), None => self.from_sets(d.services.values()) };
        // What a service suggests for a scene that is tied to it already isn't waiting for anyone.
        let waiting = read("SELECT DISTINCT m.item FROM matches m WHERE m.kind='scene' AND m.state='open' AND (?1 IS NULL OR m.service=?1)
            AND NOT EXISTS(SELECT 1 FROM external_ids e WHERE e.kind='scene' AND e.item=m.item AND e.service=m.service)")?;
        let nothing = read("SELECT DISTINCT scene_id FROM not_found WHERE ?1 IS NULL OR service=?1")?;
        // The first that fits counts, so every scene is in one of them.
        let (mut left, mut all) = (Bits::new(n, true), Bits::new(n, false));
        for (state, b) in LOOKED.iter().zip([waiting, tied, nothing, Bits::new(n, true)]) {
            if want(state) { all = all.or(&b.clone().and(&left)); }
            left = left.and(&b.not());
        }
        Ok(all)
    }
    fn numbers(&self, field: &str) -> Result<std::borrow::Cow<'_, [f64]>> {
        // Its name until 0.5, which scripts may still ask by.
        let field = if field == "my.o" { "my.sparks" } else { field };
        if let Some(i) = NUMBERS.iter().position(|f| *f == field) { return Ok((&self.d.numbers[i][..]).into()); }
        if let Some(i) = MINE.iter().position(|f| *f == field) { return Ok(self.d.mine(self.c, self.who.profile)?[i].clone().into()); }
        if PRINTS.contains(&field) { return Ok(self.prints(field)?.into()); }
        if field == PART {
            let (seen, long) = (self.d.mine(self.c, self.who.profile)?, self.numbers("duration")?);
            return Ok(seen[6].iter().zip(long.iter()).map(|(w, l)| if *l > 0.0 { w * 100.0 / l } else { f64::NAN }).collect::<Vec<_>>().into());
        }
        if field == CAPTIONS || field == INDEXED {
            let mut b = Bits::new(self.n(), false);
            let mut q = self.c.prepare_cached(if field == CAPTIONS { "SELECT s.id FROM files f JOIN scenes s ON s.file_id=f.id WHERE f.captions=1" } else {
                "SELECT DISTINCT s.id FROM visual_sets v JOIN files f ON f.id=v.file_id AND f.size=v.size AND f.mtime_ns=v.mtime_ns AND f.missing_since IS NULL JOIN scenes s ON s.file_id=f.id" })?;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? { if let Some(s) = self.d.slot(r.get(0)?) { b.set(s); } }
            return Ok((0..self.n() as u32).map(|i| b.has(i) as i64 as f64).collect::<Vec<_>>().into());
        }
        if COUNTED.contains(&field) { return Ok(self.counted(field)?.into()); }
        if field == LIKED {
            let who: Vec<i64> = self.c.prepare_cached("SELECT item FROM favorites WHERE profile_id=?1 AND kind='performer'")?.query_map([self.who.profile], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let b = self.from_sets(who.iter().filter_map(|p| self.d.people.get(p)));
            return Ok((0..self.n() as u32).map(|i| b.has(i) as i64 as f64).collect::<Vec<_>>().into());
        }
        bail!("unknown field {field:?}")
    }
    /// How many of these each scene has. Files that someone can't see aren't counted for them.
    fn counted(&self, field: &str) -> Result<Vec<f64>> {
        let mut n = vec![0.0; self.n()];
        let mut q = self.c.prepare_cached(if field == "file_count" { "SELECT x.scene_id,r.library_id FROM scene_files x JOIN files f ON f.id=x.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id" }
            else { "SELECT item,NULL FROM (SELECT DISTINCT item,service FROM external_ids WHERE kind='scene')" })?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            if field == "file_count" && self.who.libraries.as_ref().is_some_and(|l| !r.get(1).is_ok_and(|x| l.contains(&x))) { continue; }
            if let Some(s) = self.d.slot(r.get(0)?) { n[s as usize] += 1.0; }
        }
        Ok(n)
    }
    /// The scenes with someone in them who has any of these tags, or any tag at all.
    fn people_tagged(&self, tags: Option<&HashSet<i64>>) -> Result<Bits> {
        let mut who: HashSet<i64> = HashSet::new();
        let mut q = self.c.prepare_cached("SELECT performer_id,tag_id FROM performer_tags")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? { if match tags { Some(t) => t.contains(&r.get(1)?), None => true } { who.insert(r.get(0)?); } }
        Ok(self.from_sets(who.iter().filter_map(|p| self.d.people.get(p))))
    }
    /// The scenes a plugin found any of these tags in, where nobody answered yet.
    fn proposed(&self, tags: &HashSet<i64>) -> Result<Bits> {
        let mut b = Bits::new(self.n(), false);
        let mut q = self.c.prepare_cached("WITH w(plugin,label) AS MATERIALIZED (SELECT plugin,label FROM plugin_labels WHERE tag_id IN (SELECT value FROM json_each(?1)))
            SELECT scene_id FROM plugin_found f WHERE state='open' AND ((plugin,label) IN w OR EXISTS(SELECT 1 FROM json_each(f.more) m WHERE (f.plugin,m.value) IN w))
            UNION SELECT scene_id FROM plugin_scene_tags WHERE state='open' AND (plugin,label) IN w")?;
        let mut rows = q.query([serde_json::to_string(tags)?])?;
        while let Some(r) = rows.next()? { if let Some(s) = self.d.slot(r.get(0)?) { b.set(s); } }
        Ok(b)
    }
    /// The scenes with a web link that has this in it, or with any.
    fn linked(&self, text: Option<&str>) -> Result<Bits> {
        let mut b = Bits::new(self.n(), false);
        let mut q = self.c.prepare_cached("SELECT item FROM links WHERE kind='scene' AND trim(url)<>'' AND (?1 IS NULL OR instr(lower(url),lower(?1))>0)")?;
        let mut rows = q.query([text])?;
        while let Some(r) = rows.next()? { if let Some(s) = self.d.slot(r.get(0)?) { b.set(s); } }
        Ok(b)
    }
    fn order(&self, field: &str) -> Result<Arc<Order>> {
        let shared = !field.starts_with("my.") && !PRINTS.contains(&field) && !COUNTED.contains(&field) && field != CAPTIONS && field != INDEXED;
        if let (true, Some(o)) = (shared, self.d.orders.lock().unwrap().get(field)) { return Ok(o.clone()); }
        let all = 0..self.n() as u32;
        let o = Arc::new(if let "title" | "path" = field {
            let key = if field == "title" { &self.d.title } else { &self.d.path };
            let mut sorted: Vec<u32> = all.collect();
            sorted.par_sort_unstable_by(|a, b| key[*a as usize].cmp(&key[*b as usize]).then(a.cmp(b)));
            Order { sorted, empty: vec![] }
        } else {
            let v = self.numbers(field).map_err(|_| anyhow!("can't sort by {field:?}"))?;
            let (mut sorted, empty): (Vec<u32>, Vec<u32>) = all.partition(|i| !v[*i as usize].is_nan());
            sorted.par_sort_unstable_by(|a, b| v[*a as usize].total_cmp(&v[*b as usize]).then(a.cmp(b)));
            Order { sorted, empty }
        });
        if shared { self.d.orders.lock().unwrap().insert(field.into(), o.clone()); }
        Ok(o)
    }
    /// The moments of these scenes.
    fn moments_of(&self, scenes: &Bits) -> Bits { let m = &self.d.moments; Bits::filter(m.len(), |i| scenes.has(m[i].slot)) }
    /// Like `eval`, for moments: tags are the moment's own, `scene.tags` those of its scene, and everything else is its scene's.
    fn eval_moments(&self, v: &Value, depth: usize) -> Result<Bits> {
        ensure!(depth < 20, "the filter is nested too deeply");
        let o = v.as_object().ok_or_else(|| anyhow!("a filter must be an object, got {v}"))?;
        let m = &self.d.moments;
        for key in ["all", "any", "not"] {
            let Some(x) = o.get(key) else { continue };
            ensure!(o.len() == 1, "\"{key}\" can't be combined with other keys");
            if key == "not" { return Ok(self.eval_moments(x, depth + 1)?.not()); }
            let mut out = Bits::new(m.len(), key == "all");
            for x in x.as_array().ok_or_else(|| anyhow!("\"{key}\" must be a list"))? {
                let b = self.eval_moments(x, depth + 1)?;
                out = if key == "all" { out.and(&b) } else { out.or(&b) };
            }
            return Ok(out);
        }
        let field = o.get("field").and_then(Value::as_str).unwrap_or("");
        // The tags of the scene it is in, which can be others than its own.
        if field == "scene.tags" { let mut own = o.clone(); own.insert("field".into(), "tags".into()); return Ok(self.moments_of(&self.leaf(&own)?)); }
        if field != "tags" && !field.starts_with("moment.") { return Ok(self.moments_of(&self.eval(v, depth)?)); }
        if let Some(k) = o.keys().find(|k| !["field", "op", "value", "children"].contains(&k.as_str())) { bail!("unknown key {k:?} in a condition"); }
        // The moment's own: where it is in the scene, how long it lasts, its title.
        if let Some(own) = field.strip_prefix("moment.") {
            let op = operation(o, "eq")?;
            let value = o.get("value").unwrap_or(&Value::Null);
            if own == "title" {
                return match op {
                    "is_null" => Ok(Bits::filter(m.len(), |i| m[i].title.is_none())),
                    "contains" => { let t = value.as_str().ok_or_else(|| anyhow!("{field} needs text"))?.to_lowercase(); Ok(Bits::filter(m.len(), |i| m[i].title.as_deref().is_some_and(|x| x.contains(&t)))) }
                    op => bail!("{field} supports \"contains\" and \"is_null\", not {op:?}"),
                };
            }
            let of: fn(&Moment) -> Option<f64> = match own { "seconds" => |x| Some(x.seconds), "length" => |x| Some(x.end? - x.seconds), "created_at" => |x| Some(x.created as f64), _ => bail!("unknown field {field:?}") };
            if op == "is_null" { return Ok(Bits::filter(m.len(), |i| of(&m[i]).is_none())); }
            let num = |v: &Value| v.as_f64().ok_or_else(|| anyhow!("{field} can't be compared with {v}"));
            let test = |f: &(dyn Fn(f64) -> bool + Sync)| Bits::filter(m.len(), |i| of(&m[i]).is_some_and(f));
            if op == "between" {
                let a = value.as_array().filter(|a| a.len() == 2).ok_or_else(|| anyhow!("between needs [from, to]"))?;
                let (from, to) = (num(&a[0])?, num(&a[1])?);
                return Ok(test(&|v| v >= from && v <= to));
            }
            let x = num(value)?;
            return Ok(match op { "eq" => test(&|v| v == x), "gt" => test(&|v| v > x), "gte" => test(&|v| v >= x), "lt" => test(&|v| v < x), "lte" => test(&|v| v <= x), op => bail!("{field} supports eq, gt, gte, lt, lte, between and is_null, not {op:?}") });
        }
        match operation(o, "any")? {
            "is_null" => Ok(Bits::filter(m.len(), |i| m[i].tags.is_empty())),
            "any" => {
                let ids = o.get("value").and_then(Value::as_array).ok_or_else(|| anyhow!("tags needs a list of ids"))?.iter().map(|v| v.as_i64().ok_or_else(|| anyhow!("tags needs ids, not {v}"))).collect::<Result<Vec<_>>>()?;
                let set = Data::family(&self.d.tag_children, &ids, o.get("children").and_then(Value::as_bool).unwrap_or(false));
                Ok(Bits::filter(m.len(), |i| m[i].tags.iter().any(|t| set.contains(t))))
            }
            op => bail!("tags supports \"any\" and \"is_null\", not {op:?}"),
        }
    }
    /// Moments that fit, in scenes this person can see. The words are in the scene, or in the moment's title or tags.
    fn matching_moments(&self, filter: Option<&Value>, q: &str) -> Result<Bits> {
        let seen = self.moments_of(&self.visible());
        let b = match filter { Some(f) if !f.is_null() => self.eval_moments(f, 0)?.and(&seen), _ => seen };
        let words: Vec<String> = q.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
        if words.is_empty() { return Ok(b); }
        let in_scene = self.moments_of(&self.matching(None, &crate::scenes::words(q))?);
        let names: HashMap<i64, &str> = self.d.names["tags"].iter().map(|n| (n.id, n.said[0].as_str())).collect();
        let m = &self.d.moments;
        let own = Bits::filter(m.len(), |i| words.iter().all(|w| m[i].title.as_deref().is_some_and(|t| t.contains(w.as_str())) || m[i].tags.iter().any(|t| names.get(t).is_some_and(|n| n.contains(w.as_str())))));
        Ok(b.and(&in_scene.or(&own)))
    }
    fn matching(&self, filter: Option<&Value>, words: &str) -> Result<Bits> {
        let b = match filter { Some(f) if !f.is_null() => self.eval(f, 0)?.and(&self.visible()), _ => self.visible() };
        if words.is_empty() { return Ok(b); }
        let mut hits = Bits::new(self.n(), false);
        let mut q = self.c.prepare_cached("SELECT rowid FROM scenes_fts WHERE scenes_fts MATCH ?1")?;
        let mut rows = q.query([words])?;
        while let Some(r) = rows.next()? { if let Some(s) = self.d.slot(r.get(0)?) { hits.set(s); } }
        Ok(b.and(&hits))
    }
}

/// How many scenes the person can see of a tag, a studio (both with what is below them) or a performer. Make one for all that
/// have to be counted: the scenes are gone through once then, not for each of them.
struct Uses<'a> { d: &'a Data, /** None for someone who sees every scene */ seen: Option<RoaringBitmap>, studios: std::cell::OnceCell<HashMap<i64, u64>> }
impl<'a> Uses<'a> {
    fn new(a: &Ask<'a>) -> Self { Self { d: a.d, seen: (!a.who.sees_all()).then(|| a.visible().slots().collect()), studios: Default::default() } }
    fn count(&self, s: &RoaringBitmap) -> u64 { self.seen.as_ref().map_or(s.len(), |seen| s.intersection_len(seen)) }
    fn of(&self, kind: &str, id: i64) -> u64 {
        let d = self.d;
        match kind {
            "performers" => d.people.get(&id).map_or(0, |s| self.count(s)),
            // Most have none below them.
            "tags" if !d.tag_children.contains_key(&id) => d.tags.get(&id).map_or(0, |s| self.count(s)),
            "tags" => { let mut all = RoaringBitmap::new(); for t in Data::family(&d.tag_children, &[id], true) { if let Some(s) = d.tags.get(&t) { all |= s; } } self.count(&all) }
            _ => {
                let each = self.studios.get_or_init(|| {
                    let mut n: HashMap<i64, u64> = HashMap::new();
                    let mut add = |s: u32| *n.entry(d.studio[s as usize]).or_default() += 1;
                    match &self.seen { Some(l) => l.iter().for_each(&mut add), None => (0..d.ids.len() as u32).for_each(&mut add) }
                    n
                });
                Data::family(&d.studio_children, &[id], true).iter().filter_map(|s| each.get(s)).sum()
            }
        }
    }
}

/// Per field, its values and how many have each.
pub type Choices = Vec<(&'static str, Vec<(String, u64)>)>;
pub struct Count { pub id: i64, pub name: String, pub count: u64 }
pub struct Hit { pub id: i64, pub name: String, pub also: Option<String>, pub picture: Option<String>, pub scenes: u64 }

impl Index {
    pub fn load(&self, db: &Db) -> Result<()> { let _one = self.changing.lock().unwrap(); self.load_all(db) }
    fn load_all(&self, db: &Db) -> Result<()> { let d = db.read(Data::load)?; *self.data.write().unwrap() = d; Ok(()) }
    fn data(&self) -> RwLockReadGuard<'_, Data> { self.data.read().unwrap() }
    /// Call it after a change to these scenes was saved.
    pub fn changed(&self, db: &Db, scenes: &[i64]) -> Result<()> {
        let _one = self.changing.lock().unwrap();
        // Nobody can filter while scenes are changed in place, so with many it's better to read everything beside it.
        let done = scenes.len() <= 200 && db.read(|c| self.data.write().unwrap().read_again(c, scenes))?;
        if done { Ok(()) } else { self.load_all(db) }
    }

    /// Ids of the matching scenes, in order.
    pub fn query(&self, c: &Connection, who: &Viewer, filter: Option<&Value>, words: &str, sort: &str, desc: bool) -> Result<Vec<i64>> {
        let d = self.data();
        let ask = Ask { d: &d, c, who };
        let b = ask.matching(filter, words)?;
        if sort == "id" { return Ok(b.slots().map(|s| d.ids[s as usize]).collect()); }
        let o = ask.order(sort)?;
        let mut out = Vec::with_capacity(b.count());
        for part in [&o.sorted, &o.empty] {
            let mut add = |s: &u32| if b.has(*s) { out.push(d.ids[*s as usize]) };
            if desc { part.iter().rev().for_each(&mut add) } else { part.iter().for_each(&mut add) }
        }
        Ok(out)
    }

    /// Where each month, letter, rating or ten minutes begins in a list sorted by this, as its first place there. What has no
    /// value comes as an empty name. Nothing for an order without such parts.
    pub fn places(&self, c: &Connection, who: &Viewer, ids: &[i64], sort: &str) -> Result<Vec<(String, usize)>> {
        let d = self.data();
        let ask = Ask { d: &d, c, who };
        // A name is only written where it changes, so a long list costs little.
        let mut out: Vec<(String, usize)> = vec![];
        if sort == "title" {
            let mut last = None;
            for (i, id) in ids.iter().enumerate() {
                let Some(s) = d.slot(*id) else { continue };
                let k = d.title[s as usize].chars().next().filter(|c| c.is_alphabetic());
                if last != Some(k) { last = Some(k); out.push((k.map_or("#".into(), |c| c.to_uppercase().collect()), i)); }
            }
            return Ok(out);
        }
        // What each value belongs to, as a number, and how that is written.
        let (part, name): (fn(f64) -> i64, fn(i64) -> String) = match sort {
            "date" | "production_date" => (|v| v as i64 / 100, |k| if k % 100 == 0 { format!("{:04}", k / 100) } else { format!("{:04}-{:02}", k / 100, k % 100) }),
            "" | "created_at" | "updated_at" | "my.last_played" => (|v| month(v as i64), |k| format!("{:04}-{:02}", k / 100, k % 100)),
            "duration" => (|v| v as i64 / 600 * 600, |k| k.to_string()),
            "my.rating" => (|v| v as i64, |k| k.to_string()),
            _ => return Ok(out),
        };
        let v = ask.numbers(if sort.is_empty() { "created_at" } else { sort })?;
        let mut last = None;
        for (i, id) in ids.iter().enumerate() {
            let Some(s) = d.slot(*id) else { continue };
            let k = Some(v[s as usize]).filter(|v| !v.is_nan()).map(part);
            if last != Some(k) { last = Some(k); out.push((k.map(name).unwrap_or_default(), i)); }
        }
        Ok(out)
    }

    /// Everyone who is in at least one matching scene.
    pub fn in_scenes(&self, c: &Connection, who: &Viewer, filter: &Value) -> Result<std::collections::HashSet<i64>> {
        let d = self.data();
        let b = Ask { d: &d, c, who }.matching(Some(filter), "")?;
        Ok(b.slots().flat_map(|s| d.people_of[s as usize].iter().copied()).collect())
    }

    /// How many matching scenes each tag, performer, studio and collection has, most first.
    pub fn facets(&self, c: &Connection, who: &Viewer, filter: Option<&Value>, words: &str, limit: usize) -> Result<(usize, [Vec<Count>; 5], Choices)> {
        let d = self.data();
        let ask = Ask { d: &d, c, who };
        let b = ask.matching(filter, words)?;
        let total = b.count();
        let set: Option<RoaringBitmap> = (total < d.ids.len()).then(|| b.slots().collect());
        let count = |sets: &HashMap<i64, RoaringBitmap>| -> HashMap<i64, u64> { sets.par_iter().map(|(id, s)| (*id, set.as_ref().map_or(s.len(), |set| s.intersection_len(set)))).filter(|x| x.1 > 0).collect() };
        let mut studios: HashMap<i64, u64> = HashMap::new();
        for s in b.slots().map(|s| d.studio[s as usize]).filter(|s| *s != 0) { *studios.entry(s).or_default() += 1; }
        let top = |kind: &str, n: HashMap<i64, u64>| {
            let mut v: Vec<(&Name, u64)> = d.names[kind].iter().filter_map(|x| Some((x, *n.get(&x.id)?))).collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.said[0].cmp(&b.0.said[0])));
            v.iter().take(limit).map(|(x, n)| Count { id: x.id, name: x.name.clone(), count: *n }).collect()
        };
        Ok((total, [top("tags", count(&d.tags)), top("performers", count(&d.people)), top("studio", studios), ask.collections(|s| b.has(s) as u64, limit)?, top("tags", d.people_tags(c, b.slots())?)], d.choices(b.slots())))
    }

    /// How many matching scenes, or moments, each folder has with what is below it, most first. Only folders with something
    /// this person can see are in it, as all others count for nothing.
    pub fn folders(&self, c: &Connection, who: &Viewer, filter: Option<&Value>, words: &str, moments: bool, limit: usize) -> Result<Vec<FolderCount>> {
        let d = self.data();
        let ask = Ask { d: &d, c, who };
        let mut out = if moments { ask.folders(ask.matching_moments(filter, words)?.slots().map(|m| d.moments[m as usize].slot))? } else { ask.folders(ask.matching(filter, words)?.slots())? };
        out.truncate(limit);
        Ok(out)
    }

    /// The lists of the filter panel: of each the first few, how many there are, and those chosen in it with their numbers.
    /// With words, only names that have them, and then the others too if `fill`. In a large library a list has thousands,
    /// and a few of them are shown.
    pub fn lists(&self, c: &Connection, who: &Viewer, filter: Option<&Value>, words: &str, moments: bool, want: &[ListWant]) -> Result<Vec<FilterList>> {
        let d = self.data();
        let ask = Ask { d: &d, c, who };
        // How often each scene counts: once, or as often as it has a moment that fits.
        let (scenes, found) = if moments { (None, ask.matching_moments(filter, words)?) } else { (Some(ask.matching(filter, words)?), Bits::new(0, false)) };
        let mut each = vec![0u32; d.ids.len()];
        match &scenes { Some(b) => for s in b.slots() { each[s as usize] = 1; }, None => for m in found.slots() { each[d.moments[m as usize].slot as usize] += 1; } }
        let each = &each[..];
        let slots = || (0..each.len() as u32).filter(|s| each[*s as usize] > 0);
        let set: Option<RoaringBitmap> = scenes.as_ref().map(|b| b.slots().collect());
        let sum = |sets: &HashMap<i64, RoaringBitmap>| -> HashMap<i64, u64> { sets.par_iter().map(|(id, s)| (*id, match &set { Some(set) => s.intersection_len(set), None => s.iter().map(|s| u64::from(each[s as usize])).sum() })).filter(|x| x.1 > 0).collect() };
        let named = |kind: &str, n: HashMap<i64, u64>, w: &ListWant| {
            let mut v: Vec<(&Name, u64)> = d.names[kind].iter().filter_map(|x| Some((x, *n.get(&x.id)?))).collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.said[0].cmp(&b.0.said[0])));
            w.cut(v.into_iter().map(|(x, n)| (ListId::Number(x.id), x.name.as_str(), n)))
        };
        want.iter().map(|w| Ok(match w.list {
            ListKind::Tags if moments => { let mut n = HashMap::new(); for m in found.slots() { for t in d.moments[m as usize].tags.iter() { *n.entry(*t).or_default() += 1; } } named("tags", n, w) }
            ListKind::Tags | ListKind::SceneTags => named("tags", sum(&d.tags), w),
            ListKind::Performers => named("performers", sum(&d.people), w),
            ListKind::PerformerTags => named("tags", d.people_tags(c, slots().flat_map(|s| std::iter::repeat_n(s, each[s as usize] as usize)))?, w),
            ListKind::Studio => { let mut n = HashMap::new(); for s in slots() { let i = d.studio[s as usize]; if i != 0 { *n.entry(i).or_default() += u64::from(each[s as usize]); } } named("studio", n, w) }
            ListKind::Collections => { let l = ask.collections(|s| u64::from(each[s as usize]), usize::MAX)?; w.cut(l.iter().map(|x| (ListId::Number(x.id), x.name.as_str(), x.count))) }
            ListKind::Folder => { let l = told_apart(ask.folders(slots().flat_map(|s| std::iter::repeat_n(s, each[s as usize] as usize)))?); w.cut(l.iter().map(|x| (ListId::Text(x.0.clone()), x.1.as_str(), x.2))) }
        })).collect()
    }

    /// Ids of the matching moments, in order: `created_at` (when added), `date` and `title` of the scene, `seconds` into it,
    /// or `name`, the moment's title or tag.
    pub fn moments(&self, c: &Connection, who: &Viewer, filter: Option<&Value>, q: &str, sort: &str, desc: bool) -> Result<Vec<i64>> {
        let d = self.data();
        let ask = Ask { d: &d, c, who };
        let b = ask.matching_moments(filter, q)?;
        let m = &d.moments;
        let mut out: Vec<usize> = b.slots().map(|s| s as usize).collect();
        match sort {
            "date" | "title" | "cover_size" => {
                // The scenes' own order, and the moments of one scene by time.
                let o = ask.order(sort)?;
                let mut rank = vec![u32::MAX; d.ids.len()];
                for (i, s) in o.sorted.iter().chain(&o.empty).enumerate() { rank[*s as usize] = i as u32; }
                let empty = o.sorted.len() as u32;
                out.sort_by(|a, b| { let (x, y) = (rank[m[*a].slot as usize], rank[m[*b].slot as usize]); (x >= empty).cmp(&(y >= empty)).then(if desc && x < empty && y < empty { y.cmp(&x) } else { x.cmp(&y) }).then(m[*a].seconds.total_cmp(&m[*b].seconds)) });
                return Ok(out.into_iter().map(|i| m[i].id).collect());
            }
            "seconds" => out.sort_by(|a, b| m[*a].seconds.total_cmp(&m[*b].seconds)),
            "name" => {
                let names: HashMap<i64, &str> = d.names["tags"].iter().map(|n| (n.id, n.said[0].as_str())).collect();
                let key = |i: usize| m[i].title.as_deref().or_else(|| m[i].tags.first().and_then(|t| names.get(t).copied())).unwrap_or("~");
                out.sort_by(|a, b| key(*a).cmp(key(*b)));
            }
            "created_at" | "" => out.sort_by_key(|i| (m[*i].created, m[*i].id)),
            s => bail!("moments can't be sorted by {s:?}"),
        }
        if desc { out.reverse(); }
        Ok(out.into_iter().map(|i| m[i].id).collect())
    }
    /// How many matching moments each tag (their own), performer and studio has, most first.
    pub fn moment_facets(&self, c: &Connection, who: &Viewer, filter: Option<&Value>, q: &str, limit: usize) -> Result<(usize, [Vec<Count>; 6], Choices)> {
        let d = self.data();
        let ask = Ask { d: &d, c, who };
        let b = ask.matching_moments(filter, q)?;
        let (mut tags, mut people, mut studios, mut scenes): (HashMap<i64, u64>, HashMap<i64, u64>, HashMap<i64, u64>, HashMap<u32, u64>) = Default::default();
        for i in b.slots() {
            let m = &d.moments[i as usize];
            *scenes.entry(m.slot).or_default() += 1;
            for t in m.tags.iter() { *tags.entry(*t).or_default() += 1; }
            for p in d.people_of[m.slot as usize].iter() { *people.entry(*p).or_default() += 1; }
            let s = d.studio[m.slot as usize];
            if s != 0 { *studios.entry(s).or_default() += 1; }
        }
        let top = |kind: &str, n: HashMap<i64, u64>| {
            let mut v: Vec<(&Name, u64)> = d.names[kind].iter().filter_map(|x| Some((x, *n.get(&x.id)?))).collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.said[0].cmp(&b.0.said[0])));
            v.iter().take(limit).map(|(x, n)| Count { id: x.id, name: x.name.clone(), count: *n }).collect()
        };
        let of_scenes: HashMap<i64, u64> = d.tags.par_iter().map(|(t, s)| (*t, s.iter().map(|s| scenes.get(&s).copied().unwrap_or(0)).sum())).filter(|x| x.1 > 0).collect();
        Ok((b.count(), [top("tags", tags), top("performers", people), top("studio", studios), ask.collections(|s| scenes.get(&s).copied().unwrap_or(0), limit)?, top("tags", d.people_tags(c, b.slots().map(|i| d.moments[i as usize].slot))?), top("tags", of_scenes)], d.choices(b.slots().map(|i| d.moments[i as usize].slot))))
    }
    /// The scene of a moment, if this person can see it.
    pub fn moment_scene(&self, who: &Viewer, moment: i64) -> Option<i64> {
        let d = self.data();
        let m = d.moments.iter().find(|m| m.id == moment)?;
        let scene = d.ids[m.slot as usize];
        who.sees(d.library[m.slot as usize], scene).then_some(scene)
    }

    /// Every studio this person sees scenes of (every studio for someone who sees every library), with how many, counting
    /// those below it, and up to three of its newest scenes with a cover.
    pub fn studios(&self, c: &Connection, who: &Viewer) -> Result<Vec<StudioRow>> {
        let d = self.data();
        let seen = Ask { d: &d, c, who }.visible();
        let (mut own, mut newest): (HashMap<i64, u64>, HashMap<i64, Vec<(&str, u32)>>) = Default::default();
        for s in seen.slots() {
            let (st, i) = (d.studio[s as usize], s as usize);
            if st == 0 { continue; }
            *own.entry(st).or_default() += 1;
            if d.has[i][2] { let l = newest.entry(st).or_default(); l.push((d.dates[i].as_deref().unwrap_or(""), s)); if l.len() > 6 { l.sort_by(|a, b| b.cmp(a)); l.truncate(3); } }
        }
        for l in newest.values_mut() { l.sort_by(|a, b| b.cmp(a)); l.truncate(3); }
        let mut out = vec![];
        for n in &d.names["studio"] {
            // Most have none below them.
            if !d.studio_children.contains_key(&n.id) {
                let own = own.get(&n.id).copied().unwrap_or(0);
                if !who.sees_all() && own == 0 { continue; }
                out.push(StudioRow { id: n.id, name: n.name.clone(), picture: n.picture.clone(), parent: n.parent, scenes: own, own, below: 0, newest: newest.get(&n.id).into_iter().flatten().map(|x| d.ids[x.1 as usize]).collect() });
                continue;
            }
            let family = Data::family(&d.studio_children, &[n.id], true);
            let scenes: u64 = family.iter().filter_map(|f| own.get(f)).sum();
            if !who.sees_all() && scenes == 0 { continue; }
            let mut l: Vec<(&str, u32)> = family.iter().filter_map(|f| newest.get(f)).flatten().copied().collect();
            l.sort_by(|a, b| b.cmp(a));
            let below = d.studio_children.get(&n.id).map_or(0, |k| k.iter().filter(|k| who.sees_all() || Data::family(&d.studio_children, &[**k], true).iter().any(|f| own.contains_key(f))).count());
            out.push(StudioRow { id: n.id, name: n.name.clone(), picture: n.picture.clone(), parent: n.parent, scenes, own: own.get(&n.id).copied().unwrap_or(0), below, newest: l.iter().take(3).map(|x| d.ids[x.1 as usize]).collect() });
        }
        Ok(out)
    }
    /// A studio, those above it and those right below it, with how many scenes this person sees in each, counting what is
    /// below them too. Someone who sees none of its scenes, and doesn't see every library, gets nothing.
    pub fn studio(&self, c: &Connection, who: &Viewer, id: i64) -> Result<Option<StudioTree>> {
        let d = self.data();
        let by: HashMap<i64, &Name> = d.names["studio"].iter().map(|n| (n.id, n)).collect();
        let Some(me) = by.get(&id) else { return Ok(None) };
        let ask = Ask { d: &d, c, who };
        let (seen, uses) = (ask.visible(), Uses::new(&ask));
        let scenes = uses.of("studio", id);
        if !who.sees_all() && scenes == 0 { return Ok(None); }
        let own = seen.slots().filter(|s| d.studio[*s as usize] == id).count() as u64;
        let (mut above, mut at, mut been) = (vec![], me.parent, HashSet::from([id]));
        while let Some(p) = at.filter(|p| been.insert(*p)) {
            let Some(n) = by.get(&p) else { break };
            if !who.sees_all() && uses.of("studio", p) == 0 { break; }
            above.push((p, n.name.clone()));
            at = n.parent;
        }
        above.reverse();
        let mut below: Vec<(i64, String, Option<String>, u64)> = d.studio_children.get(&id).into_iter().flatten().filter_map(|i| { let n = by.get(i)?; Some((*i, n.name.clone(), n.picture.clone(), uses.of("studio", *i))) })
            .filter(|x| x.3 > 0 || who.sees_all()).collect();
        below.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
        Ok(Some(StudioTree { id, name: me.name.clone(), picture: me.picture.clone(), above, below, scenes, own }))
    }
    /// Names that contain the text: the same name first, then those that start with it, then words that do.
    pub fn find(&self, c: &Connection, who: &Viewer, text: &str, limit: usize) -> Result<[Vec<Hit>; 3]> {
        let (d, text) = (self.data(), text.trim().to_lowercase());
        let uses = Uses::new(&Ask { d: &d, c, who });
        let one = |kind: &str| -> Vec<Hit> {
            if text.is_empty() { return vec![]; }
            let word = format!(" {text}");
            let mut v: Vec<(u8, &Name, usize)> = d.names[kind].iter().filter_map(|n| {
                let best = n.said.iter().enumerate().filter(|(_, s)| s.contains(&text)).map(|(k, s)| ((if *s == text { 0 } else if s.starts_with(&text) { 2 } else if s.contains(&word) { 4 } else { 6 }) + if k > 0 { 3 } else { 0 }, k)).min()?;
                Some((best.0, n, best.1))
            }).collect();
            v.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.said[0].cmp(&b.1.said[0])));
            // Counting takes time, so only the best few of each rank compete on how much they are used.
            v.truncate(200);
            let mut v: Vec<(u8, u64, &Name, usize)> = v.into_iter().map(|(r, n, k)| (r, uses.of(kind, n.id), n, k)).filter(|x| who.sees_all() || x.1 > 0).collect();
            v.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
            v.into_iter().take(limit).map(|(_, scenes, n, k)| Hit { id: n.id, name: n.name.clone(), also: (k > 0).then(|| n.also[k - 1].clone()), picture: n.picture.clone(), scenes }).collect()
        };
        Ok([one("performers"), one("tags"), one("studio")])
    }
    /// The name of one thing, if this person can see it.
    /// Every performer this person may know of, with how many of their scenes they see, and whether the words fit.
    /// Someone limited to some libraries only hears of those who are in them.
    pub fn performers(&self, c: &Connection, who: &Viewer, words: &str) -> Vec<(i64, String, Option<String>, u64, Option<String>)> {
        let d = self.data();
        // Everyone is counted in one go through the scenes: comparing each one's scenes with those seen takes far longer.
        let seen = (!who.sees_all()).then(|| {
            let mut n: HashMap<i64, u64> = HashMap::new();
            for s in (Ask { d: &d, c, who }).visible().slots() { for p in d.people_of[s as usize].iter() { *n.entry(*p).or_default() += 1; } }
            n
        });
        let words = words.trim().to_lowercase();
        d.names["performers"].iter().filter_map(|n| {
            let also = if words.is_empty() { None } else { let k = n.said.iter().position(|s| s.contains(&words))?; (k > 0).then(|| n.also[k - 1].clone()) };
            let scenes = match &seen { Some(s) => s.get(&n.id).copied().unwrap_or(0), None => d.people.get(&n.id).map_or(0, RoaringBitmap::len) };
            (who.sees_all() || scenes > 0).then(|| (n.id, n.name.clone(), n.picture.clone(), scenes, also))
        }).collect()
    }
    /// How many moments and performers each tag has, of what this person can see.
    pub fn tag_uses(&self, c: &Connection, who: &Viewer) -> Result<(HashMap<i64, u64>, HashMap<i64, u64>)> {
        let d = self.data();
        let seen = Ask { d: &d, c, who }.visible();
        let (mut moments, mut people): (HashMap<i64, u64>, HashMap<i64, u64>) = Default::default();
        for m in d.moments.iter().filter(|m| seen.has(m.slot)) { for t in m.tags.iter() { *moments.entry(*t).or_default() += 1; } }
        let mut known: HashMap<i64, bool> = HashMap::new();
        let mut q = c.prepare_cached("SELECT performer_id,tag_id FROM performer_tags")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let p = r.get(0)?;
            if who.sees_all() || *known.entry(p).or_insert_with(|| d.people.get(&p).is_some_and(|s| s.iter().any(|s| seen.has(s)))) { *people.entry(r.get(1)?).or_default() += 1; }
        }
        Ok((moments, people))
    }
    /// Every tag this person may know of, with its scenes they see: those with it, and those with it or a tag below it.
    /// Someone limited to some libraries only hears of tags that have scenes in them.
    pub fn tags(&self, c: &Connection, who: &Viewer) -> Vec<(i64, String, Option<String>, u64, u64)> {
        let d = self.data();
        let seen: Option<RoaringBitmap> = (!who.sees_all()).then(|| Ask { d: &d, c, who }.visible().slots().collect());
        let mine = |b: &RoaringBitmap| seen.as_ref().map_or(b.len(), |s| b.intersection_len(s));
        // Below first, once each: a tag's scenes and all below it. A loop counts what it has met once.
        let mut below: HashMap<i64, RoaringBitmap> = HashMap::new();
        fn fill(id: i64, d: &Data, below: &mut HashMap<i64, RoaringBitmap>, path: &mut Vec<i64>) -> RoaringBitmap {
            if let Some(b) = below.get(&id) { return b.clone(); }
            let mut all = d.tags.get(&id).cloned().unwrap_or_default();
            if path.contains(&id) { return all; }
            path.push(id);
            for c in d.tag_children.get(&id).into_iter().flatten() {
                if d.tag_children.contains_key(c) { all |= fill(*c, d, below, path); } else if let Some(s) = d.tags.get(c) { all |= s; }
            }
            path.pop();
            below.insert(id, all.clone());
            all
        }
        d.names["tags"].iter().filter_map(|n| {
            let own = d.tags.get(&n.id).map_or(0, &mine);
            let total = if d.tag_children.contains_key(&n.id) { mine(&fill(n.id, &d, &mut below, &mut vec![])) } else { own };
            (who.sees_all() || total > 0).then(|| (n.id, n.name.clone(), n.picture.clone(), own, total))
        }).collect()
    }
    pub fn name(&self, c: &Connection, who: &Viewer, kind: &str, id: i64) -> Option<String> {
        let d = self.data();
        let n = d.names.get(kind)?.iter().find(|n| n.id == id)?;
        (who.sees_all() || Uses::new(&Ask { d: &d, c, who }).of(kind, id) > 0).then(|| n.name.clone())
    }
    /// Those of these performers, studios or tags this person sees, asked at once.
    pub fn known(&self, c: &Connection, who: &Viewer, kind: &str, ids: &std::collections::HashSet<i64>) -> std::collections::HashSet<i64> {
        let d = self.data();
        let uses = Uses::new(&Ask { d: &d, c, who });
        ids.iter().filter(|i| uses.of(kind, **i) > 0).copied().collect()
    }
    /// For each tag: the name of the outermost tag above it, and how many scenes it has.
    pub fn uses_tags(&self, c: &Connection, who: &Viewer, tags: &[i64]) -> Vec<(Option<String>, u64)> {
        let d = self.data();
        let uses = Uses::new(&Ask { d: &d, c, who });
        let mut above: HashMap<i64, i64> = HashMap::new();
        for (p, l) in &d.tag_children { for t in l { let a = above.entry(*t).or_insert(*p); *a = (*a).min(*p); } }
        tags.iter().map(|t| {
            let (mut top, mut been) = (*t, HashSet::from([*t]));
            while let Some(p) = above.get(&top).filter(|p| been.insert(**p)) { top = *p; }
            (if top == *t { None } else { d.names["tags"].iter().find(|n| n.id == top).map(|n| n.name.clone()) }, uses.of("tags", *t))
        }).collect()
    }
    /// Those of these scenes this person sees, in the same order.
    pub fn seen(&self, who: &Viewer, scenes: Vec<i64>) -> Vec<i64> {
        let d = self.data();
        scenes.into_iter().filter(|s| d.slot(*s).is_some_and(|s| who.sees(d.library[s as usize], d.ids[s as usize]))).collect()
    }
    /// The addresses of the services that scenes this person sees are linked to.
    pub fn services(&self, c: &Connection, who: &Viewer) -> Vec<String> {
        let d = self.data();
        let seen: RoaringBitmap = Ask { d: &d, c, who }.visible().slots().collect();
        let mut l: Vec<String> = d.services.iter().filter(|(_, s)| !s.is_disjoint(&seen)).map(|(e, _)| e.clone()).collect();
        l.sort();
        l
    }
    pub fn can_see(&self, who: &Viewer, scene: i64) -> bool {
        let d = self.data();
        d.slot(scene).is_some_and(|s| who.sees(d.library[s as usize], scene))
    }
    /// Reads one person's numbers for a scene again. Call it after the change was saved.
    pub fn changed_mine(&self, db: &Db, person: i64, scene: i64) -> Result<()> {
        let d = self.data();
        let mut all = d.mine.write().unwrap();
        if let Some(m) = all.remove(&person) {
            let m = Arc::try_unwrap(m).unwrap_or_else(|m| (*m).clone());
            all.insert(person, Arc::new(db.read(|c| d.read_mine(c, person, Some((scene, m))))?));
        }
        Ok(())
    }
}
