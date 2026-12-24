//! Files that are there more than once: exactly the same, or with pictures that look alike, and which of them to keep.
//! It only says so: no file is ever changed or removed.
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::problem::{Json, Problem, Query, R};
use crate::{App, scenes};
use anyhow::{Context, Result, ensure};
use axum::extract::State;
use axum::http::StatusCode;
use rayon::prelude::*;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(duplicates)).routes(routes!(leave)).routes(routes!(extra)) }

#[derive(Deserialize, Serialize, ToSchema, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Alike { /** The very same file */ Same, /** The pictures look alike and the length agrees */ Alike, /** The pictures look alike and the length doesn't agree, such as a cut version */ OtherLength }
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Which {
    /** Which groups */ #[param(inline)] kind: Alike,
    /** How many of the 64 bits of the fingerprints of their pictures may differ, at most 8. For `alike`, 0 also asks for the same length within 1.5 seconds */ #[serde(default = "four")] #[param(default = 4, maximum = 8)] differ: u32,
    /** Only groups that need more than this many to differ, to see just the less certain ones */ over: Option<u32>,
    #[serde(default)] offset: usize, /** At most 100 */ #[serde(default = "twenty")] #[param(default = 20)] limit: usize,
}
fn four() -> u32 { 4 }
fn twenty() -> usize { 20 }

#[derive(Serialize, ToSchema)]
struct Duplicates {
    /** Groups of each kind */ same: usize, alike: usize, other_length: usize,
    /** Files whose pictures have no fingerprint yet, or one that says nothing, so only the very same file is found */ unknown: usize,
    /** Pairs of files someone said to leave alone. They aren't in any group for that */ left: usize,
    /** The groups asked for, those with most to save first */ groups: Vec<Group>,
}
#[derive(Serialize, ToSchema)]
struct Group {
    /** Bytes of all but the one to keep, or the largest if there is none */ extra: i64,
    /** The file to keep. None for `other_length`, as those may be different videos */ keep: Option<i64>,
    /** The file the others are compared with: the one to keep, or the longest if there is none */ against: i64,
    /** The least `differ` that finds this group: 0 is certain, 8 is a guess */ needs: u32,
    /** What speaks for it, most telling first */ why: Vec<Why>,
    /** The scene to keep if these become one, for `/scenes/merge`: the one with the most filled in. None if they are one already or can't be */ into: Option<i64>,
    scenes: Vec<InGroup>,
}
#[derive(Serialize, ToSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
enum Why { /** The most lines of picture */ Resolution, /** More bits for the same picture, counting that newer codecs need fewer */ Quality, /** About as good, and smaller */ Smaller, /** Its scene has the most filled in */ Filled, /** Its scene plays it already */ Plays, /** It was here first */ First }
#[derive(Serialize, ToSchema)]
struct InGroup { scene: scenes::Card, /** Its files that are in this group, the one that plays first */ files: Vec<Copy1> }
#[derive(Serialize, ToSchema)]
#[schema(as = DuplicateFile)]
struct Copy1 {
    id: i64, /** Whether the scene plays this one */ plays: bool, name: String, /** The folder in the library it is in, empty for the library's own */ folder: String, library: String,
    size: i64, duration: Option<f64>, width: Option<i64>, height: Option<i64>, video_codec: Option<String>, audio_codec: Option<String>, frame_rate: Option<f64>, bit_rate: Option<i64>,
    /** Files with the same number are the very same */ same: usize,
    /** How many of the 64 bits of the fingerprint of its pictures differ from those of the group's `against`. None if either has no usable one */ apart: Option<u32>,
}

/// What is compared of one file.
struct Print { file: i64, scene: i64, library: i64, size: i64, long: Option<f64>, height: i64, /** Bits a second, as H.264 would need them */ rate: f64, plays: bool, exact: Vec<(&'static str, String)>, looks: Option<u64> }

/// The files someone can see that are there, each once. A file nobody told them about never shows, nor that it is a copy.
fn prints(a: &App, c: &Connection, who: &Who) -> Result<Vec<Print>> {
    let mut all: Vec<Print> = vec![];
    let mut q = c.prepare_cached("SELECT f.id,x.scene_id,f.size,f.duration,r.library_id,
        f.height,f.bit_rate,f.video_codec,s.file_id IS f.id,
        (SELECT value FROM fingerprints WHERE file_id=f.id AND type='oshash'),(SELECT value FROM fingerprints WHERE file_id=f.id AND type='md5'),(SELECT value FROM fingerprints WHERE file_id=f.id AND type='phash')
        FROM scene_files x JOIN scenes s ON s.id=x.scene_id JOIN files f ON f.id=x.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE f.missing_since IS NULL ORDER BY f.id")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        if !who.sees_library(r.get(4)?) { continue; }
        let exact = [("oshash", r.get::<_, Option<String>>(9)?), ("md5", r.get(10)?)].into_iter().filter_map(|(t, v)| Some((t, v.filter(|v| !v.is_empty())?.to_lowercase()))).collect();
        // One of a black or an even picture has hardly any bits, or nearly all, and looks like every other such video.
        let looks = r.get::<_, Option<String>>(11)?.and_then(|v| u64::from_str_radix(&v, 16).ok()).filter(|v| (8..=56).contains(&v.count_ones()));
        let (size, long): (i64, Option<f64>) = (r.get(2)?, r.get::<_, Option<f64>>(3)?.filter(|l| *l > 0.0));
        let bits = r.get::<_, Option<i64>>(6)?.filter(|b| *b > 0).map(|b| b as f64).or(long.map(|l| size as f64 * 8.0 / l)).unwrap_or(0.0);
        // Roughly how much more a newer codec makes of the same bits.
        let worth = match r.get::<_, Option<String>>(7)?.unwrap_or_default().to_lowercase().as_str() { "av1" => 2.0, "hevc" | "h265" | "vp9" => 1.6, "h264" | "" => 1.0, _ => 0.6 };
        all.push(Print { file: r.get(0)?, scene: r.get(1)?, library: r.get(4)?, size, long, height: r.get::<_, Option<i64>>(5)?.unwrap_or(0), rate: bits * worth, plays: r.get(8)?, exact, looks });
    }
    let seen: HashSet<i64> = a.index.seen(&who.viewer, all.iter().map(|p| p.scene).collect()).into_iter().collect();
    all.retain(|p| seen.contains(&p.scene));
    Ok(all)
}

/// Which belong together, by joining two at a time.
#[derive(Clone)]
struct Sets(Vec<usize>, /** By the first of a set: the most that two had to differ to be joined */ Vec<u32>);
impl Sets {
    fn new(n: usize) -> Self { Self((0..n).collect(), vec![0; n]) }
    fn of(&mut self, mut i: usize) -> usize { while self.0[i] != i { self.0[i] = self.0[self.0[i]]; i = self.0[i]; } i }
    /// The closest pairs have to come first, so that `needs` is the least that holds a set together.
    fn join(&mut self, a: usize, b: usize, apart: u32) { let (a, b) = (self.of(a), self.of(b)); if a != b { self.1[a.min(b)] = self.1[a].max(self.1[b]).max(apart); self.0[a.max(b)] = a.min(b); } }
    fn needs(&mut self, i: usize) -> u32 { let i = self.of(i); self.1[i] }
}
/// The same length, give or take what another way of packing it makes of it.
pub(crate) fn as_long(a: Option<f64>, b: Option<f64>) -> bool { a.zip(b).is_some_and(|(a, b)| (a - b).abs() <= (a.max(b) * 0.005).max(1.5)) }

/// Places in `all`, and the least `differ` that finds them.
type Found = (u32, Vec<usize>);
/// The groups of each kind; and for each file which are the very same.
fn groups(all: &[Print], differ: u32, left: &Left) -> ([Vec<Found>; 3], Vec<usize>) {
    let n = all.len();
    let mut same = Sets::new(n);
    let mut first: HashMap<(&str, &str, i64), usize> = HashMap::new();
    // Prints of one kind only say something about each other, and a file of another size is another file.
    for (i, p) in all.iter().enumerate() { for (kind, v) in &p.exact { match first.entry((kind, v, p.size)) { std::collections::hash_map::Entry::Occupied(e) => { if !left.has(&all[*e.get()], p) { same.join(*e.get(), i, 0) } } std::collections::hash_map::Entry::Vacant(e) => { e.insert(i); } } } }
    let (mut alike, mut near_long, mut any) = (same.clone(), same.clone(), same.clone());
    let same: Vec<usize> = (0..n).map(|i| same.of(i)).collect();
    // Every two different pictures are compared: a few instructions each, on all processors.
    let mut by: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for (i, p) in all.iter().enumerate() { if let Some(l) = p.looks { by.entry(l).or_default().push(i); } }
    let looks: Vec<u64> = by.keys().copied().collect();
    let mut near: Vec<(u64, u64)> = looks.par_iter().enumerate().flat_map_iter(|(i, a)| looks[i + 1..].iter().filter(move |b| (*a ^ **b).count_ones() <= differ).map(move |b| (*a, *b))).collect();
    near.extend(looks.iter().map(|l| (*l, *l)));
    near.sort_unstable_by_key(|(a, b)| ((a ^ b).count_ones(), *a, *b));
    let mut later = vec![];
    for (a, b) in &near {
        let apart = (a ^ b).count_ones();
        // The same pictures at a slightly other length are nearly as certain as one bit that differs.
        if apart > 0 { for (i, j) in later.drain(..) { alike.join(i, j, 1); } }
        for i in &by[a] { for j in &by[b] { if i != j && !left.has(&all[*i], &all[*j]) {
            let (x, y) = (all[*i].long, all[*j].long);
            any.join(*i, *j, apart);
            if !as_long(x, y) { continue; }
            near_long.join(*i, *j, apart);
            if apart > 0 || x.zip(y).is_some_and(|(x, y)| (x - y).abs() <= 1.5) { alike.join(*i, *j, apart); } else if differ > 0 { later.push((*i, *j)); }
        } } }
    }
    for (i, j) in later { alike.join(i, j, 1); }
    let gather = |of: &mut Sets| { let mut m: BTreeMap<usize, Vec<usize>> = BTreeMap::new(); for i in 0..n { m.entry(of.of(i)).or_default().push(i); } m.into_values().filter(|g| g.len() > 1).map(|g| (of.needs(g[0]), g)).collect::<Vec<Found>>() };
    let mut whole: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..n { whole.entry(same[i]).or_default().push(i); }
    let exact = whole.into_values().filter(|g| g.len() > 1).map(|g| (0, g)).collect();
    // A group is of the closest kind that says all of it, so none is there twice.
    let mut close = gather(&mut alike);
    close.retain(|(_, g)| g.iter().any(|i| same[*i] != same[g[0]]));
    let mut loose = gather(&mut any);
    loose.retain(|(_, g)| { let one = near_long.of(g[0]); g.iter().any(|i| near_long.of(*i) != one) });
    ([exact, close, loose], same)
}

/// How much is known of each of these files' scenes: tags, people, moments, links, and the fields that are filled in.
fn filled(c: &Connection, all: &[Print], g: &[usize]) -> Result<Vec<i64>> {
    let mut q = c.prepare_cached("SELECT (SELECT count(*) FROM scene_tags WHERE scene_id=s.id)+(SELECT count(*) FROM scene_performers WHERE scene_id=s.id)+(SELECT count(*) FROM markers WHERE scene_id=s.id)
        +(SELECT count(*) FROM external_ids WHERE kind='scene' AND item=s.id)+(s.title IS NOT NULL)+(s.date IS NOT NULL)+(s.details IS NOT NULL)+(s.studio_id IS NOT NULL)+3*s.organized FROM scenes s WHERE s.id=?1")?;
    g.iter().map(|i| Ok(q.query_row([all[*i].scene], |r| r.get(0))?)).collect()
}
/// Which of these to keep, and what spoke for it. Each question leaves out those that fall behind, until one is left.
fn best(all: &[Print], g: &[usize], filled: &[i64]) -> (usize, Vec<Why>) {
    let mut left: Vec<usize> = (0..g.len()).collect();
    let mut why = vec![];
    let of = |k: usize| &all[g[k]];
    for reason in [Why::Resolution, Why::Quality, Why::Smaller, Why::Filled, Why::Plays, Why::First] {
        if left.len() == 1 { break; }
        let n = left.len();
        match reason {
            Why::Resolution => { let top = left.iter().map(|k| of(*k).height).max().unwrap(); left.retain(|k| of(*k).height == top); }
            Why::Quality => { let top = left.iter().map(|k| of(*k).rate).fold(0.0, f64::max); left.retain(|k| of(*k).rate * 1.15 >= top); }
            Why::Smaller => { let least = left.iter().map(|k| of(*k).size).min().unwrap(); left.retain(|k| of(*k).size as f64 <= least as f64 * 1.05); }
            Why::Filled => { let top = left.iter().map(|k| filled[*k]).max().unwrap(); left.retain(|k| filled[*k] == top); }
            Why::Plays => { if left.iter().any(|k| of(*k).plays) { left.retain(|k| of(*k).plays); } }
            Why::First => { let first = left.iter().map(|k| of(*k).file).min().unwrap(); left.retain(|k| of(*k).file == first); }
        }
        if left.len() < n { why.push(reason); }
    }
    (g[left[0]], why)
}

/// The scene that stays when these become one: the one with the most filled in, then the one that was here first.
fn stays(all: &[Print], g: &[usize], filled: &[i64]) -> Option<i64> {
    let scenes: BTreeSet<i64> = g.iter().map(|i| all[*i].scene).collect();
    // Who sees one library may not see the other. And in a long chain the ends may differ more than two neighbours do.
    let fits = g.iter().all(|i| all[*i].library == all[g[0]].library && (as_long(all[*i].long, all[g[0]].long) || all[*i].long == all[g[0]].long));
    if scenes.len() < 2 || scenes.len() > 21 || !fits { return None; }
    g.iter().zip(filled).max_by_key(|(i, n)| (**n, std::cmp::Reverse(all[**i].scene))).map(|(i, _)| all[*i].scene)
}

/// Pairs of files that aren't to be called duplicates, by their fingerprints: that stays true when a file moves or is read again.
struct Left(BTreeSet<(String, String)>);
const LEFT: &str = "not_duplicates";
impl Left {
    fn read(c: &Connection) -> Result<Self> {
        Ok(Self(crate::db::setting_in(c, LEFT)?.unwrap_or_default()))
    }
    fn save(&self, c: &Connection) -> Result<()> { crate::db::set_setting(c, LEFT, &self.0) }
    fn pair(a: &Print, b: &Print) -> Option<(String, String)> { let (a, b) = (&a.exact.first()?.1, &b.exact.first()?.1); Some(if a <= b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) }) }
    fn has(&self, a: &Print, b: &Print) -> bool { !self.0.is_empty() && Self::pair(a, b).is_some_and(|p| self.0.contains(&p)) }
    /// Those of which both files are among these.
    fn those<'a>(&'a self, all: &'a [Print]) -> impl Iterator<Item = &'a (String, String)> {
        let mut n: HashMap<&str, usize> = HashMap::new();
        for p in all { if let Some(e) = p.exact.first() { *n.entry(&e.1).or_default() += 1; } }
        self.0.iter().filter(move |(a, b)| if a == b { n.get(a.as_str()).is_some_and(|n| *n > 1) } else { n.contains_key(a.as_str()) && n.contains_key(b.as_str()) })
    }
    fn here(&self, all: &[Print]) -> usize { self.those(all).count() }
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct Leave { /** Two to a hundred files, each pair of which is meant. Without it all that were left alone, to bring them back */ #[serde(default)] files: Option<Vec<i64>>, /** False brings them back */ leave: bool }
/// Leave files alone that look like duplicates but aren't, or that are wanted twice
///
/// Everyone's list of duplicates goes without them. No file is changed.
#[utoipa::path(post, path = "/duplicates/leave", tag = "Scenes", request_body = Leave, responses((status = 204)))]
async fn leave(State(a): S, who: Who, Json(b): Json<Leave>) -> R<StatusCode> {
    who.must_edit()?;
    if b.files.is_none() && b.leave || b.files.as_ref().is_some_and(|f| !(2..=100).contains(&f.len())) { return Err(Problem::field("files", "Two to a hundred files")); }
    blocking(move || {
        let all = a.db.read(|c| prints(&a, c, &who))?;
        let some = b.files.map(|f| f.iter().map(|i| all.iter().find(|p| p.file == *i)).collect::<Option<Vec<_>>>());
        let some = match some { Some(s) => Some(found(s)?), None => None };
        a.db.write(|c| {
            let mut left = Left::read(c)?;
            match &some {
                Some(some) => for (i, x) in some.iter().enumerate() { for y in &some[i + 1..] {
                    let pair = Left::pair(x, y).context("a file has no fingerprint yet")?;
                    if b.leave { left.0.insert(pair); } else { left.0.remove(&pair); }
                } },
                // Those of files someone can't see stay as they are.
                None => { let mine: Vec<_> = left.those(&all).cloned().collect(); for p in mine { left.0.remove(&p); } }
            }
            left.save(c)
        })?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}

/// Files that are there more than once
///
/// Only files you can see count, and only those that are there. `same` compares fingerprints of the file itself,
/// the other two those of its pictures.
#[utoipa::path(get, path = "/duplicates", tag = "Scenes", params(Which), responses((status = 200, body = Duplicates)))]
async fn duplicates(State(a): S, who: Who, Query(w): Query<Which>) -> R<Json<Duplicates>> {
    who.must_edit()?;
    blocking(move || {
        ensure!(w.differ <= 8, "differ is at most 8");
        ensure!(w.limit <= 100, "limit is at most 100");
        a.db.read(|c| {
            let all = prints(&a, c, &who)?;
            let left = Left::read(c)?;
            let (mut groups, same) = groups(&all, w.differ, &left);
            if let Some(over) = w.over { for g in &mut groups[1..] { g.retain(|(needs, _)| *needs > over); } }
            let [n_same, n_alike, n_other] = [0, 1, 2].map(|i| groups[i].len());
            let [exact, close, loose] = groups;
            let mut some: Vec<(i64, Option<(usize, Vec<Why>)>, Found)> = match w.kind { Alike::Same => exact, Alike::Alike => close, Alike::OtherLength => loose }.into_iter()
                .map(|(needs, g)| {
                    let keep = if w.kind == Alike::OtherLength { None } else { Some(best(&all, &g, &filled(c, &all, &g)?)) };
                    let stays = keep.as_ref().map_or_else(|| g.iter().map(|i| all[*i].size).max().unwrap_or(0), |k| all[k.0].size);
                    Ok((g.iter().map(|i| all[*i].size).sum::<i64>() - stays, keep, (needs, g)))
                }).collect::<Result<_>>()?;
            some.sort_by_key(|(extra, _, (_, g))| (-extra, all[g[0]].file));
            let groups = some.into_iter().skip(w.offset).take(w.limit).map(|(extra, keep, (needs, g))| {
                let against = keep.as_ref().map(|k| k.0).or_else(|| g.iter().copied().max_by(|i, j| all[*i].long.unwrap_or(0.0).total_cmp(&all[*j].long.unwrap_or(0.0)).then(j.cmp(i)))).context("a group has files")?;
                let into = if w.kind == Alike::OtherLength { None } else { stays(&all, &g, &filled(c, &all, &g)?) };
                let (keep, why) = keep.map_or((None, vec![]), |(i, why)| (Some(all[i].file), why));
                Ok(Group { extra, keep, against: all[against].file, needs, why, into, scenes: told(&a, c, &who, &all, &same, &g, against)? })
            }).collect::<Result<_>>()?;
            Ok(Json(Duplicates { same: n_same, alike: n_alike, other_length: n_other, unknown: all.iter().filter(|p| p.looks.is_none()).count(), left: left.here(&all), groups }))
        })
    }).await
}

#[derive(Serialize, ToSchema)]
struct Extra {
    /** Files that can go, the largest first */ files: Vec<ExtraFile>, /** How many bytes that would free */ size: i64,
}
#[derive(Serialize, ToSchema)]
struct ExtraFile { file: Copy1, scene: i64, title: String, /** Where it is on the server, for administrators */ path: Option<String>, /** The file of the same scene to keep instead */ keep: String }
/// Which files of a scene can go, and which of the same scene to keep instead, as places among all files.
type TooMany = (Vec<Print>, Vec<usize>, HashMap<usize, usize>);
fn too_many(a: &App, c: &Connection, who: &Who) -> Result<TooMany> {
    let all = prints(a, c, who)?;
    let (groups, same) = groups(&all, 4, &Left::read(c)?);
    let [exact, close, _] = groups;
    // Within a scene, among those that belong together. The closest kind comes last, as it holds the other.
    let mut keep: HashMap<usize, usize> = HashMap::new();
    for (_, g) in exact.iter().chain(&close) {
        let mut by: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
        for i in g { by.entry(all[*i].scene).or_default().push(*i); }
        for mine in by.into_values().filter(|m| m.len() > 1) {
            let (one, _) = best(&all, &mine, &filled(c, &all, &mine)?);
            for i in mine { if i == one { keep.remove(&i); } else { keep.insert(i, one); } }
        }
    }
    // One that is kept never goes itself.
    let stay: HashSet<usize> = keep.values().copied().collect();
    keep.retain(|i, _| !stay.contains(i));
    Ok((all, same, keep))
}
/// The same as files: one that can go, and the one to keep.
pub fn can_go(a: &App, c: &Connection, who: &Who) -> Result<Vec<(i64, i64)>> {
    let (all, _, keep) = too_many(a, c, who)?;
    Ok(keep.into_iter().map(|(i, one)| (all[i].file, all[one].file)).collect())
}
/// Files of scenes that have a better one, or the same one, and can be deleted
///
/// Only scenes that are one already: duplicates that are still scenes of their own would leave one without a file. Alcova
/// deletes nothing itself. One that is gone from the disk leaves this list with the next scan.
#[utoipa::path(get, path = "/duplicates/extra", tag = "Scenes", responses((status = 200, body = Extra)))]
async fn extra(State(a): S, who: Who) -> R<Json<Extra>> {
    who.must_edit()?;
    blocking(move || a.db.read(|c| {
        let (all, same, keep) = too_many(&a, c, &who)?;
        let mut files = vec![];
        for (i, one) in keep {
            for mut g in told(&a, c, &who, &all, &same, &[i, one], one)? {
                let place = g.files.iter().position(|f| f.id == all[i].file).context("a file of this scene")?;
                let file = g.files.swap_remove(place);
                let path = if who.admin { c.prepare_cached("SELECT r.path||'/'||iif(d.path='','',d.path||'/')||f.name FROM files f JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE f.id=?1")?.query_row([file.id], |r| r.get(0)).ok() } else { None };
                files.push(ExtraFile { file, scene: g.scene.id, title: g.scene.title, path, keep: g.files.pop().map(|f| f.name).unwrap_or_default() });
            }
        }
        files.sort_by_key(|f: &ExtraFile| (-f.file.size, f.file.id));
        Ok(Json(Extra { size: files.iter().map(|f| f.file.size).sum(), files }))
    })).await
}
fn told(a: &App, c: &Connection, who: &Who, all: &[Print], same: &[usize], g: &[usize], against: usize) -> Result<Vec<InGroup>> {
    let mut ids: Vec<i64> = vec![];
    for i in g { if !ids.contains(&all[*i].scene) { ids.push(all[*i].scene); } }
    scenes::cards(a, c, who, &ids)?.into_iter().map(|scene| {
        let mut files = g.iter().filter(|i| all[**i].scene == scene.id).map(|i| Ok(c.prepare_cached("SELECT f.id,s.file_id IS f.id,f.name,d.path,l.name,f.size,f.duration,f.width,f.height,f.video_codec,f.audio_codec,f.frame_rate,f.bit_rate
            FROM files f JOIN scene_files x ON x.file_id=f.id JOIN scenes s ON s.id=x.scene_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id JOIN libraries l ON l.id=r.library_id WHERE f.id=?1")?
            .query_row([all[*i].file], |r| Ok(Copy1 { id: r.get(0)?, plays: r.get(1)?, name: r.get(2)?, folder: r.get(3)?, library: r.get(4)?, size: r.get(5)?, duration: r.get(6)?, width: r.get(7)?, height: r.get(8)?, video_codec: r.get(9)?, audio_codec: r.get(10)?, frame_rate: r.get(11)?, bit_rate: r.get(12)?, same: same[*i], apart: all[*i].looks.zip(all[against].looks).map(|(x, y)| (x ^ y).count_ones()) }))?)).collect::<Result<Vec<_>>>()?;
        files.sort_by_key(|f| (!f.plays, f.id));
        Ok(InGroup { scene, files })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn print(file: i64, oshash: &str, looks: Option<u64>, long: f64) -> Print { Print { file, scene: file, library: 1, size: 10, long: Some(long), height: 720, rate: 1e6, plays: true, exact: if oshash.is_empty() { vec![] } else { vec![("oshash", oshash.into())] }, looks } }
    fn only(all: &[Print], differ: u32, left: &Left) -> [Vec<Vec<usize>>; 3] { groups(all, differ, left).0.map(|k| k.into_iter().map(|(_, g)| g).collect()) }
    const ONE: u64 = 0x0f0f_0f0f_0f0f_0f0f;

    #[test]
    fn each_group_is_of_the_closest_kind() {
        let far = !ONE;
        let all = [print(1, "a", Some(ONE), 600.0), print(2, "a", Some(ONE), 600.0), print(3, "b", Some(ONE ^ 0b111), 601.0), print(4, "c", Some(ONE ^ 0b111), 300.0),
            print(5, "d", Some(far), 60.0), print(6, "e", None, 60.0), print(7, "e", None, 60.0), print(8, "", Some(far ^ 0b11111), 60.0)];
        let ([same, alike, other], who) = (only(&all, 4, &Left(BTreeSet::new())), groups(&all, 4, &Left(BTreeSet::new())).1);
        assert_eq!((same, alike, other), (vec![vec![0, 1], vec![5, 6]], vec![vec![0, 1, 2]], vec![vec![0, 1, 2, 3]]));
        assert_eq!((who[0] == who[1], who[0] == who[2]), (true, false));
        // More may differ, and so more is found.
        assert_eq!(only(&all, 5, &Left(BTreeSet::new()))[1], [vec![0, 1, 2], vec![4, 7]]); assert_eq!(only(&all, 2, &Left(BTreeSet::new()))[1], Vec::<Vec<usize>>::new());
    }
    #[test]
    fn a_group_says_how_much_had_to_differ() {
        let none = Left(BTreeSet::new());
        // In a row: 0 and 3 are four apart, but no two neighbours more than two.
        let all = [print(1, "a", Some(ONE), 600.0), print(2, "b", Some(ONE ^ 0b11), 600.0), print(3, "c", Some(ONE ^ 0b1111), 600.0), print(4, "d", Some(!ONE), 600.0), print(5, "e", Some(!ONE), 601.0), print(6, "f", Some(!ONE), 603.0)];
        assert_eq!(groups(&all, 8, &none).0[1], [(2, vec![0, 1, 2]), (1, vec![3, 4, 5])]);
        // Strict is the same pictures and the same length. What is a little longer is no other length for that.
        assert_eq!(groups(&all, 0, &none).0, [vec![], vec![(0, vec![3, 4])], vec![]]);
    }
    #[test]
    fn a_print_of_another_kind_or_size_is_not_the_same_file() {
        let mut all = [print(1, "a", None, 60.0), print(2, "", None, 60.0), print(3, "a", None, 60.0)];
        all[1].exact = vec![("md5", "a".into())]; all[2].size = 11;
        assert!(only(&all, 8, &Left(BTreeSet::new())).iter().all(Vec::is_empty));
        all[0].exact.push(("md5", "a".into()));
        assert_eq!(only(&all, 8, &Left(BTreeSet::new()))[0], [vec![0, 1]]);
    }
    #[test]
    fn the_best_picture_is_kept_and_then_the_best_kept_scene() {
        let one = |file, height, rate, size| Print { height, rate, size, ..print(file, "", None, 60.0) };
        let all = [one(1, 720, 9e6, 90), one(2, 1080, 4e6, 50), one(3, 1080, 8e6, 100), one(4, 1080, 7.5e6, 60), one(5, 1080, 7.5e6, 61)];
        let pick = |g: &[usize], filled: &[i64]| { let (i, why) = best(&all, g, filled); (all[i].file, why) };
        assert_eq!(pick(&[0, 1], &[9, 0]), (2, vec![Why::Resolution]));
        assert_eq!(pick(&[1, 2], &[0, 0]), (3, vec![Why::Quality]));
        assert_eq!(pick(&[0, 1, 2, 3], &[0; 4]), (4, vec![Why::Resolution, Why::Quality, Why::Smaller]), "nearly as good, and much smaller");
        assert_eq!(pick(&[3, 4], &[1, 5]), (5, vec![Why::Filled]));
        assert_eq!(pick(&[4, 3], &[1, 1]), (4, vec![Why::First]));
        // Which scene stays is another question than which file.
        assert_eq!((stays(&all, &[0, 1], &[9, 0]), stays(&all, &[2, 1], &[3, 3]), stays(&all, &[1], &[0])), (Some(1), Some(2), None));
        let mut apart = [one(1, 720, 1e6, 9), one(2, 720, 1e6, 9)];
        apart[1].library = 2; assert_eq!(stays(&apart, &[0, 1], &[0, 0]), None);
        apart[1].library = 1; apart[1].long = Some(90.0); assert_eq!(stays(&apart, &[0, 1], &[0, 0]), None);
    }
    #[test]
    fn what_was_left_alone_is_no_group_but_another_copy_is() {
        let all = [print(1, "a", Some(ONE), 60.0), print(2, "b", Some(ONE), 60.0), print(3, "c", Some(ONE), 60.0), print(4, "d", None, 60.0), print(5, "d", None, 60.0)];
        let left = |p: &[(&str, &str)]| Left(p.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect());
        assert_eq!(only(&all, 0, &left(&[("d", "d"), ("a", "b"), ("a", "c")])), [vec![], vec![vec![1, 2]], vec![]]);
        assert_eq!(left(&[("d", "d"), ("a", "z"), ("b", "c"), ("c", "c")]).here(&all), 2);
    }
    #[test]
    fn lengths_agree_give_or_take_a_little() {
        assert!(as_long(Some(10.0), Some(11.4)) && as_long(Some(3600.0), Some(3615.0)) && !as_long(Some(3600.0), Some(3630.0)) && !as_long(Some(10.0), Some(12.0)) && !as_long(None, None));
    }
    /// How long comparing takes: cargo test how_long_comparing_takes -- --ignored --nocapture
    #[test]
    #[ignore]
    fn how_long_comparing_takes() {
        for n in [25_000i64, 100_000] {
            let all: Vec<Print> = (0..n).map(|i| print(i, &i.to_string(), Some(rand::random()), 60.0)).collect();
            let at = std::time::Instant::now();
            let g = groups(&all, 8, &Left(BTreeSet::new())).0;
            println!("{n} files: {:.0} ms, {} groups", at.elapsed().as_secs_f64() * 1000.0, g[1].len());
        }
    }
}
