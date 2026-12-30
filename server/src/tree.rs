//! The folders a look goes through, as a tree with how many videos are where, to draw while it goes on. It is kept in memory
//! only, for each folder that was looked through as a whole. It counts beside the look and never holds it up.
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use utoipa::ToSchema;

/// Folders further down count for the one above them. A few levels are needed, as the first ones often hold one folder each.
const DEEP: usize = 5;
/// As many folders in one folder are told apart.
const WIDE: usize = 1000;
/// As many are shown in a folder, by how far down it is.
const SHOWN: [usize; 2] = [12, 7];

#[derive(Default)]
struct Branch { videos: AtomicUsize, /** How many threads are here */ here: AtomicUsize, unreadable: AtomicBool, next: Mutex<BTreeMap<String, Arc<Branch>>> }
/// One folder that is looked through, with everything in it.
#[derive(Default)]
pub struct Tree { top: Arc<Branch>, done: AtomicBool, now: Mutex<String> }
/// Where in the tree a thread is.
pub struct Spot { tree: Arc<Tree>, at: Arc<Branch>, path: String, deep: usize, /** The folder itself, and not one further down that counts for it */ own: bool }
impl Drop for Spot { fn drop(&mut self) { self.at.here.fetch_sub(1, Relaxed); } }
impl Tree {
    pub fn top(self: &Arc<Self>) -> Spot { self.top.here.fetch_add(1, Relaxed); Spot { tree: self.clone(), at: self.top.clone(), path: String::new(), deep: 0, own: true } }
    pub fn finish(&self) { self.done.store(true, Relaxed); }
}
impl Spot {
    pub fn enter(&self, name: &str) -> Spot {
        let next = if self.deep < DEEP { let mut n = self.at.next.lock().unwrap(); if n.len() < WIDE || n.contains_key(name) { Some(n.entry(name.into()).or_default().clone()) } else { None } } else { None };
        let own = next.is_some();
        let at = next.unwrap_or_else(|| self.at.clone());
        at.here.fetch_add(1, Relaxed);
        let path = if !own { self.path.clone() } else if self.path.is_empty() { name.into() } else { format!("{}/{name}", self.path) };
        Spot { tree: self.tree.clone(), at, path, deep: if own { self.deep + 1 } else { DEEP }, own }
    }
    /// This thread begins with the folder. If another is just saying the same, that one is told.
    pub fn begin(&self) { if let Ok(mut n) = self.tree.now.try_lock() { n.clone_from(&self.path); } }
    pub fn video(&self) { self.at.videos.fetch_add(1, Relaxed); }
    pub fn unreadable(&self) { if self.own { self.at.unreadable.store(true, Relaxed); } }
}

/// The trees of the last looks, by their folder.
pub type Trees = Mutex<BTreeMap<PathBuf, Arc<Tree>>>;
pub fn plant(all: &Trees, path: &Path) -> Arc<Tree> { let t = Arc::new(Tree::default()); all.lock().unwrap().insert(path.into(), t.clone()); t }

/// A folder that was looked into
#[derive(Serialize, ToSchema, Debug, PartialEq)]
#[schema(no_recursion)]
pub struct ScanBranch {
    /// Folders that hold nothing but one other folder are one, such as `archive/films`
    #[schema(example = "films")] pub name: String,
    /// Videos in it and everything below it
    pub videos: usize,
    /// It is being read now, or something below it is
    pub reading: bool,
    /// It couldn't be read
    pub unreadable: bool,
    /// The folders in it with the most videos, by name
    pub folders: Vec<ScanBranch>,
    /// How many more folders it has
    pub more: usize,
}
/// How a look through one folder goes, or how the last one went
#[derive(Serialize, ToSchema, Debug)]
pub struct ScanTree {
    #[schema(example = "/mnt/videos")] pub path: String,
    pub done: bool,
    /// The folder that was begun last, from `path`
    #[schema(example = "films/2024")] pub now: String,
    pub tree: ScanBranch,
}
fn sum(b: &Branch) -> (usize, bool) {
    b.next.lock().unwrap().values().map(|n| sum(n)).fold((b.videos.load(Relaxed), b.here.load(Relaxed) > 0), |a, x| (a.0 + x.0, a.1 || x.1))
}
fn shown(name: String, b: &Branch, deep: usize, done: bool) -> ScanBranch {
    let next: Vec<_> = b.next.lock().unwrap().iter().map(|(n, b)| (n.clone(), b.clone())).collect();
    let unreadable = b.unreadable.load(Relaxed);
    // A pole of folders in folders says nothing until it splits.
    if let [(n, only)] = &next[..] && b.videos.load(Relaxed) == 0 && !unreadable && !only.unreadable.load(Relaxed) { return shown(if name.is_empty() { n.clone() } else { format!("{name}/{n}") }, only, deep, done); }
    let (videos, reading) = sum(b);
    let most = SHOWN.get(deep).copied().unwrap_or(0);
    let mut all: Vec<_> = next.into_iter().map(|(n, b)| { let s = sum(&b); let bad = b.unreadable.load(Relaxed); (bad, s.0, n, b) }).collect();
    let more = all.len().saturating_sub(most);
    // What couldn't be read is worth knowing, also in a folder with many.
    all.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)).then_with(|| a.2.cmp(&b.2)));
    // Neither should two empty ones be crowded out of the first level: they may be a mistake, or a disk that is off.
    if done && deep == 0 && more > 0 { let empty: Vec<_> = all.split_off(most).into_iter().filter(|x| x.1 == 0).take(2).collect(); all.truncate(most - empty.len()); all.extend(empty); }
    all.truncate(most);
    all.sort_by(|a, b| a.2.cmp(&b.2));
    ScanBranch { name, videos, reading, unreadable, folders: all.into_iter().map(|(_, _, n, b)| shown(n, &b, deep + 1, done)).collect(), more }
}
pub fn show(all: &Trees) -> Vec<ScanTree> {
    let all: Vec<_> = all.lock().unwrap().iter().map(|(p, t)| (p.clone(), t.clone())).collect();
    all.into_iter().map(|(p, t)| { let done = t.done.load(Relaxed); ScanTree { path: p.to_string_lossy().into(), done, now: t.now.lock().unwrap().clone(), tree: shown(String::new(), &t.top, 0, done) } }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_tree_shows_the_largest_folders_and_joins_those_with_one_in_them() {
        let all = Trees::default();
        let t = plant(&all, Path::new("/v"));
        let top = t.top();
        let films = top.enter("archive").enter("films");
        films.enter("bare");
        for i in 0..20 { let f = films.enter(&format!("f{i:02}")); for _ in 0..i { f.video(); } }
        let deep = films.enter("f03").enter("a").enter("b").enter("c").enter("d");
        deep.begin(); deep.video(); deep.unreadable();
        films.enter("f00").unreadable();
        let s = &show(&all)[0];
        assert_eq!((s.path.as_str(), s.done, s.now.as_str(), s.tree.name.as_str(), s.tree.videos, s.tree.more), ("/v", false, "archive/films/f03/a/b", "archive/films", 191, 9));
        // Those with the most, by name, and one that can't be read although it is small.
        assert_eq!(s.tree.folders.iter().map(|f| (f.name.as_str(), f.videos)).take(3).collect::<Vec<_>>(), [("f00", 0), ("f09", 9), ("f10", 10)]);
        assert!(s.tree.reading && s.tree.folders[0].unreadable && !s.tree.folders[1].unreadable && s.tree.folders.len() == 12);
        drop((deep, films, top));
        t.finish();
        let s = &show(&all)[0];
        assert!(s.done && !s.tree.reading);
        // Now it is known to be empty.
        assert_eq!((s.tree.folders[0].name.as_str(), s.tree.folders[0].videos, s.tree.folders.len()), ("bare", 0, 12));
        // Another look starts over.
        plant(&all, Path::new("/v"));
        assert_eq!(show(&all)[0].tree.videos, 0);
    }
}
