//! Files that are there more than once: exactly the same, or with pictures that look alike. Nothing here changes anything.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::problem::{Json, Query, R};
use crate::{App, scenes};
use anyhow::{Result, ensure};
use axum::extract::State;
use rayon::prelude::*;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(duplicates)) }

#[derive(Deserialize, Serialize, ToSchema, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Alike { /** The very same file */ Same, /** The pictures look alike and the length agrees */ Alike, /** The pictures look alike and the length doesn't agree, such as a cut version */ OtherLength }
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Which {
    /** Which groups */ #[param(inline)] kind: Alike,
    /** How many of the 64 bits of the fingerprints of their pictures may differ, at most 8 */ #[serde(default = "four")] #[param(default = 4, maximum = 8)] differ: u32,
    #[serde(default)] offset: usize, /** At most 100 */ #[serde(default = "twenty")] #[param(default = 20)] limit: usize,
}
fn four() -> u32 { 4 }
fn twenty() -> usize { 20 }

#[derive(Serialize, ToSchema)]
struct Duplicates {
    /** Groups of each kind */ same: usize, alike: usize, other_length: usize,
    /** Files whose pictures have no fingerprint yet, or one that says nothing, so only the very same file is found */ unknown: usize,
    /** The groups asked for, those with most to save first */ groups: Vec<Group>,
}
#[derive(Serialize, ToSchema)]
struct Group { /** Bytes of all but the largest file */ extra: i64, scenes: Vec<InGroup> }
#[derive(Serialize, ToSchema)]
struct InGroup { scene: scenes::Card, /** Its files that are in this group, the one that plays first */ files: Vec<Copy1> }
#[derive(Serialize, ToSchema)]
#[schema(as = DuplicateFile)]
struct Copy1 {
    id: i64, /** Whether the scene plays this one */ plays: bool, name: String, /** The folder in the library it is in, empty for the library's own */ folder: String, library: String,
    size: i64, duration: Option<f64>, width: Option<i64>, height: Option<i64>, video_codec: Option<String>, audio_codec: Option<String>, frame_rate: Option<f64>, bit_rate: Option<i64>,
    /** Files with the same number are the very same */ same: usize,
}

/// What is compared of one file.
struct Print { file: i64, scene: i64, size: i64, long: Option<f64>, exact: Vec<(&'static str, String)>, looks: Option<u64> }

/// The files someone can see that are there, each once. A file nobody told them about never shows, nor that it is a copy.
fn prints(a: &App, c: &Connection, who: &Who) -> Result<Vec<Print>> {
    let mut all: Vec<Print> = vec![];
    let mut q = c.prepare_cached("SELECT f.id,x.scene_id,f.size,f.duration,r.library_id,
        (SELECT value FROM fingerprints WHERE file_id=f.id AND type='oshash'),(SELECT value FROM fingerprints WHERE file_id=f.id AND type='md5'),(SELECT value FROM fingerprints WHERE file_id=f.id AND type='phash')
        FROM scene_files x JOIN files f ON f.id=x.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE f.missing_since IS NULL ORDER BY f.id")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        if !who.sees_library(r.get(4)?) { continue; }
        let exact = [("oshash", r.get::<_, Option<String>>(5)?), ("md5", r.get(6)?)].into_iter().filter_map(|(t, v)| Some((t, v.filter(|v| !v.is_empty())?.to_lowercase()))).collect();
        // One of a black or an even picture has hardly any bits, or nearly all, and looks like every other such video.
        let looks = r.get::<_, Option<String>>(7)?.and_then(|v| u64::from_str_radix(&v, 16).ok()).filter(|v| (8..=56).contains(&v.count_ones()));
        all.push(Print { file: r.get(0)?, scene: r.get(1)?, size: r.get(2)?, long: r.get::<_, Option<f64>>(3)?.filter(|l| *l > 0.0), exact, looks });
    }
    let seen: HashSet<i64> = a.index.seen(&who.viewer, all.iter().map(|p| p.scene).collect()).into_iter().collect();
    all.retain(|p| seen.contains(&p.scene));
    Ok(all)
}

/// Which belong together, by joining two at a time.
struct Sets(Vec<usize>);
impl Sets {
    fn new(n: usize) -> Self { Self((0..n).collect()) }
    fn of(&mut self, mut i: usize) -> usize { while self.0[i] != i { self.0[i] = self.0[self.0[i]]; i = self.0[i]; } i }
    fn join(&mut self, a: usize, b: usize) { let (a, b) = (self.of(a), self.of(b)); self.0[a.max(b)] = a.min(b); }
}
/// The same length, give or take what another way of packing it makes of it.
fn as_long(a: Option<f64>, b: Option<f64>) -> bool { a.zip(b).is_some_and(|(a, b)| (a - b).abs() <= (a.max(b) * 0.005).max(1.5)) }

/// The groups of each kind, as places in `all`; and for each file which are the very same.
fn groups(all: &[Print], differ: u32) -> ([Vec<Vec<usize>>; 3], Vec<usize>) {
    let n = all.len();
    let mut same = Sets::new(n);
    let mut first: HashMap<(&str, &str, i64), usize> = HashMap::new();
    // Prints of one kind only say something about each other, and a file of another size is another file.
    for (i, p) in all.iter().enumerate() { for (kind, v) in &p.exact { match first.entry((kind, v, p.size)) { std::collections::hash_map::Entry::Occupied(e) => same.join(*e.get(), i), std::collections::hash_map::Entry::Vacant(e) => { e.insert(i); } } } }
    let same: Vec<usize> = (0..n).map(|i| same.of(i)).collect();
    // Every two different pictures are compared: a few instructions each, on all processors.
    let mut by: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for (i, p) in all.iter().enumerate() { if let Some(l) = p.looks { by.entry(l).or_default().push(i); } }
    let looks: Vec<u64> = by.keys().copied().collect();
    let mut near: Vec<(u64, u64)> = looks.par_iter().enumerate().flat_map_iter(|(i, a)| looks[i + 1..].iter().filter(move |b| (*a ^ **b).count_ones() <= differ).map(move |b| (*a, *b))).collect();
    near.extend(looks.iter().map(|l| (*l, *l)));
    near.sort_unstable();
    let (mut alike, mut any) = (Sets(same.clone()), Sets(same.clone()));
    for (a, b) in &near { for i in &by[a] { for j in &by[b] { if i != j { any.join(*i, *j); if as_long(all[*i].long, all[*j].long) { alike.join(*i, *j); } } } } }
    let gather = |of: &mut dyn FnMut(usize) -> usize| { let mut m: BTreeMap<usize, Vec<usize>> = BTreeMap::new(); for i in 0..n { m.entry(of(i)).or_default().push(i); } m.into_values().filter(|g| g.len() > 1).collect::<Vec<_>>() };
    let exact = gather(&mut |i| same[i]);
    // A group is of the closest kind that says all of it, so none is there twice.
    let mut close = gather(&mut |i| alike.of(i));
    close.retain(|g| g.iter().any(|i| same[*i] != same[g[0]]));
    let mut loose = gather(&mut |i| any.of(i));
    loose.retain(|g| { let one = alike.of(g[0]); g.iter().any(|i| alike.of(*i) != one) });
    ([exact, close, loose], same)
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
            let (groups, same) = groups(&all, w.differ);
            let [n_same, n_alike, n_other] = [0, 1, 2].map(|i| groups[i].len());
            let [exact, close, loose] = groups;
            let mut some: Vec<(i64, Vec<usize>)> = match w.kind { Alike::Same => exact, Alike::Alike => close, Alike::OtherLength => loose }.into_iter()
                .map(|g| (g.iter().map(|i| all[*i].size).sum::<i64>() - g.iter().map(|i| all[*i].size).max().unwrap_or(0), g)).collect();
            some.sort_by_key(|(extra, g)| (-extra, all[g[0]].file));
            let groups = some.into_iter().skip(w.offset).take(w.limit).map(|(extra, g)| Ok(Group { extra, scenes: told(&a, c, &who, &all, &same, &g)? })).collect::<Result<_>>()?;
            Ok(Json(Duplicates { same: n_same, alike: n_alike, other_length: n_other, unknown: all.iter().filter(|p| p.looks.is_none()).count(), groups }))
        })
    }).await
}
fn told(a: &App, c: &Connection, who: &Who, all: &[Print], same: &[usize], g: &[usize]) -> Result<Vec<InGroup>> {
    let mut ids: Vec<i64> = vec![];
    for i in g { if !ids.contains(&all[*i].scene) { ids.push(all[*i].scene); } }
    scenes::cards(a, c, who, &ids)?.into_iter().map(|scene| {
        let mut files = g.iter().filter(|i| all[**i].scene == scene.id).map(|i| Ok(c.prepare_cached("SELECT f.id,s.file_id IS f.id,f.name,d.path,l.name,f.size,f.duration,f.width,f.height,f.video_codec,f.audio_codec,f.frame_rate,f.bit_rate
            FROM files f JOIN scene_files x ON x.file_id=f.id JOIN scenes s ON s.id=x.scene_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id JOIN libraries l ON l.id=r.library_id WHERE f.id=?1")?
            .query_row([all[*i].file], |r| Ok(Copy1 { id: r.get(0)?, plays: r.get(1)?, name: r.get(2)?, folder: r.get(3)?, library: r.get(4)?, size: r.get(5)?, duration: r.get(6)?, width: r.get(7)?, height: r.get(8)?, video_codec: r.get(9)?, audio_codec: r.get(10)?, frame_rate: r.get(11)?, bit_rate: r.get(12)?, same: same[*i] }))?)).collect::<Result<Vec<_>>>()?;
        files.sort_by_key(|f| (!f.plays, f.id));
        Ok(InGroup { scene, files })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn print(file: i64, oshash: &str, looks: Option<u64>, long: f64) -> Print { Print { file, scene: file, size: 10, long: Some(long), exact: if oshash.is_empty() { vec![] } else { vec![("oshash", oshash.into())] }, looks } }
    const ONE: u64 = 0x0f0f_0f0f_0f0f_0f0f;

    #[test]
    fn each_group_is_of_the_closest_kind() {
        let far = !ONE;
        let all = [print(1, "a", Some(ONE), 600.0), print(2, "a", Some(ONE), 600.0), print(3, "b", Some(ONE ^ 0b111), 601.0), print(4, "c", Some(ONE ^ 0b111), 300.0),
            print(5, "d", Some(far), 60.0), print(6, "e", None, 60.0), print(7, "e", None, 60.0), print(8, "", Some(far ^ 0b11111), 60.0)];
        let ([same, alike, other], who) = groups(&all, 4);
        assert_eq!((same, alike, other), (vec![vec![0, 1], vec![5, 6]], vec![vec![0, 1, 2]], vec![vec![0, 1, 2, 3]]));
        assert_eq!((who[0] == who[1], who[0] == who[2]), (true, false));
        // More may differ, and so more is found.
        assert_eq!(groups(&all, 5).0[1], [vec![0, 1, 2], vec![4, 7]]); assert_eq!(groups(&all, 2).0[1], Vec::<Vec<usize>>::new());
    }
    #[test]
    fn a_print_of_another_kind_or_size_is_not_the_same_file() {
        let mut all = [print(1, "a", None, 60.0), print(2, "", None, 60.0), print(3, "a", None, 60.0)];
        all[1].exact = vec![("md5", "a".into())]; all[2].size = 11;
        assert!(groups(&all, 8).0.iter().all(Vec::is_empty));
        all[0].exact.push(("md5", "a".into()));
        assert_eq!(groups(&all, 8).0[0], [vec![0, 1]]);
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
            let g = groups(&all, 8).0;
            println!("{n} files: {:.0} ms, {} groups", at.elapsed().as_secs_f64() * 1000.0, g[1].len());
        }
    }
}
