//! Finding the scenes worth comparing without reading every vector. A frame's code has one bit for each number, whether
//! it is above the average, and one number for how far off those bits are. Codes are an eighth of the size and quick to
//! compare, but only roughly right, so they pick scenes, and then all vectors of those decide. Codes are made from the
//! vectors, in a file beside each that is full, and may be deleted at any time.
use crate::App;
use alcova_compare::code;
use crate::visual::{self, SetRow};
use anyhow::{Context, Result};
use rayon::prelude::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::Path;

/// Below this many frames all are compared: that is quick enough, and misses nothing.
pub const MANY: i64 = 400_000;
/// Scenes the codes pick, at least, and for each one asked for. Measured with 4.5 million frames that are much alike: with
/// 2,000 the best 24 were all there, and of the best 100 at least 99.
const PICKED: usize = 2_000;
const TIMES: usize = 20;
/// How many scenes the codes should pick for this many results.
pub fn picked(wanted: usize) -> usize { PICKED.max(wanted * TIMES) }

/// A frame's bits, and after them the number.
fn words(dims: usize) -> usize { dims.div_ceil(64) + 1 }
/// A direction to compare codes with: each of its numbers in 4 bits, one plane for each bit.
pub struct Asked { planes: [Vec<u64>; 4], total: i32, step: f32, middle: f32 }
impl Asked {
    /// `q` has length 1.
    pub fn new(q: &[f32], mean: &[f32]) -> Asked {
        let most = q.iter().fold(0f32, |m, x| m.max(x.abs()));
        let mut planes = [(); 4].map(|_| vec![0u64; q.len().div_ceil(64)]);
        let mut total = 0;
        for (i, x) in q.iter().enumerate() {
            let n = (x / most * 7.0).round() as i32;
            total += n;
            for (p, plane) in planes.iter_mut().enumerate() { plane[i / 64] |= (((n + 7) >> p & 1) as u64) << (i % 64); }
        }
        Asked { planes, total, step: most / 7.0, middle: q.iter().zip(mean).map(|(x, m)| x * m).sum() }
    }
    /// About how alike the best of these frames is.
    pub fn best(&self, codes: &[u64], may: Option<&[bool]>) -> Option<f32> {
        #[inline(always)]
        fn all(q: &Asked, codes: &[u64], may: Option<&[bool]>) -> Option<f32> {
            let n = q.planes[0].len();
            let [a, b, c, d] = [0, 1, 2, 3].map(|p| &q.planes[p][..n]);
            let mut best = None;
            for (k, row) in codes.chunks_exact(n + 1).enumerate() {
                if may.is_some_and(|m| !m[k]) { continue }
                let (mut sum, mut ups) = (0u32, 0u32);
                for (i, x) in row[..n].iter().enumerate() {
                    ups += x.count_ones();
                    sum += (x & a[i]).count_ones() + 2 * (x & b[i]).count_ones() + 4 * (x & c[i]).count_ones() + 8 * (x & d[i]).count_ones();
                }
                let along = 2 * (sum as i32 - 7 * ups as i32) - q.total;
                let near = f32::from_bits(row[n] as u32) * q.step * along as f32 + q.middle;
                if best.is_none_or(|b| near > b) { best = Some(near); }
            }
            best
        }
        // Asked of the processor: most count bits in one step, but not all x86 ones have to.
        #[cfg(target_arch = "x86_64")]
        {
            #[target_feature(enable = "popcnt,avx2")]
            unsafe fn quick(q: &Asked, codes: &[u64], may: Option<&[bool]>) -> Option<f32> { all(q, codes, may) }
            if is_x86_feature_detected!("popcnt") && is_x86_feature_detected!("avx2") { return unsafe { quick(self, codes, may) } }
        }
        all(self, codes, may)
    }
}

// The average -------------------------------------------------------------------------------------

/// The average of the first full file's vectors, each of length 1. It stays the same, as codes made with another one
/// can't be compared.
pub fn average(a: &App, profile: i64, dims: usize) -> Result<Vec<f32>> {
    let file = visual::folder(a, profile).join("average");
    if let Ok(b) = std::fs::read(&file) && b.len() == dims * 4 { return Ok(b.chunks_exact(4).map(|x| f32::from_le_bytes(x.try_into().unwrap())).collect()) }
    let first = *visual::full(a, profile).first().context("no file is full")?;
    let sets = a.db.read(|c| visual::sets_in(c, profile, first))?;
    let sums: Vec<(Vec<f64>, usize)> = sets.par_iter().map(|s| {
        let f = visual::load(a, s)?;
        let mut sum = vec![0f64; dims];
        for v in f.vectors.chunks_exact(dims) { let n = visual::length(v) as f64; for (t, x) in sum.iter_mut().zip(v) { *t += *x as i8 as f64 / n; } }
        Ok((sum, f.times.len()))
    }).collect::<Result<_>>()?;
    let n = sums.iter().map(|s| s.1).sum::<usize>().max(1) as f64;
    let mean: Vec<f32> = (0..dims).map(|i| (sums.iter().map(|s| s.0[i]).sum::<f64>() / n) as f32).collect();
    // Codes made with another average would stay otherwise.
    for n in visual::full(a, profile) { let _ = std::fs::remove_file(visual::codes(a, profile, n)); }
    save(&file, &mean.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>())?;
    Ok(mean)
}
/// Under another name first, so that a file is whole or not there.
fn save(file: &Path, data: &[u8]) -> Result<()> {
    let part = file.with_extension(format!("{}.part", crate::auth::secret()));
    std::fs::File::create(&part)?.write_all(data)?;
    std::fs::rename(&part, file)?;
    Ok(())
}

// Codes -------------------------------------------------------------------------------------------

/// The codes of a full file, into `all`. A set's begin at the row its vectors begin in, so nothing else has to say where.
fn read(a: &App, profile: i64, n: i64, dims: usize, mean: &[f32], all: &mut Vec<u64>) -> Result<()> {
    let file = visual::codes(a, profile, n);
    let (rows, w) = (visual::rows_in(a, profile, n, dims)?, words(dims));
    all.resize(rows * w, 0);
    if let Ok(mut f) = std::fs::File::open(&file) && f.metadata()?.len() as usize == all.len() * 8 {
        // Read where they are used: a copy of half a gigabyte would take longer than comparing it.
        f.read_exact(unsafe { std::slice::from_raw_parts_mut(all.as_mut_ptr().cast::<u8>(), all.len() * 8) })?;
        if cfg!(target_endian = "big") { for x in all.iter_mut() { *x = u64::from_le(*x); } }
        return Ok(())
    }
    all.fill(0);
    for s in a.db.read(|c| visual::sets_in(c, profile, n))? {
        let f = visual::load(a, &s)?;
        // Moved to another file meanwhile.
        if s.place().0 != n || s.first(dims) + f.times.len() > rows { continue }
        for (v, to) in f.vectors.chunks_exact(dims).zip(all[s.first(dims) * w..].chunks_exact_mut(w)) { code(v, mean, to); }
    }
    save(&file, &all.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>())
}

/// Makes the codes that aren't there yet, so that no search has to wait for them: 64 MB of vectors for each file.
pub fn prepare(a: &App, profile: i64, dims: usize) -> Result<()> {
    let mean = average(a, profile, dims)?;
    let mut all = vec![];
    for n in visual::full(a, profile) {
        let there = std::fs::metadata(visual::codes(a, profile, n)).is_ok_and(|m| visual::rows_in(a, profile, n, dims).is_ok_and(|rows| m.len() as usize == rows * words(dims) * 8));
        if !there { read(a, profile, n, dims, &mean, &mut all)?; }
    }
    Ok(())
}

/// The sets worth comparing whole, by their places in `sets`: the most promising for each query, and all in the file that is
/// still added to, which has no codes. `within` says which frames of a set count.
pub fn pick(a: &App, profile: i64, dims: usize, sets: &[SetRow], queries: &[&[f32]], most: usize, within: &(dyn Fn(&SetRow) -> Result<Option<Vec<bool>>> + Sync)) -> Result<Vec<usize>> {
    let full = visual::full(a, profile);
    let mean = average(a, profile, dims)?;
    let asked: Vec<Asked> = queries.iter().map(|q| Asked::new(q, &mean)).collect();
    let mut by: HashMap<i64, Vec<usize>> = HashMap::new();
    for (i, s) in sets.iter().enumerate() { by.entry(s.place().0).or_default().push(i); }
    let w = words(dims);
    // For each set how near it is to each query, or nothing if it has no codes.
    let found: Vec<(usize, Option<Vec<Option<f32>>>)> = by.into_par_iter().map(|(n, mine)| {
        if !full.contains(&n) { return Ok(mine.into_iter().map(|i| (i, None)).collect()) }
        thread_local! { static CODES: RefCell<Vec<u64>> = const { RefCell::new(vec![]) } }
        CODES.with_borrow_mut(|all| {
            // The whole file went since: its sets are in another by now.
            if let Err(e) = read(a, profile, n, dims, &mean, all) { return if visual::rows_in(a, profile, n, dims).is_err() { Ok(mine.into_iter().map(|i| (i, None)).collect()) } else { Err(e) } }
            mine.into_iter().map(|i| {
                let s = &sets[i];
                let Some(part) = all.get(s.first(dims) * w..(s.first(dims) + s.frames as usize) * w) else { return Ok((i, None)) };
                let may = within(s)?;
                Ok((i, Some(asked.iter().map(|q| q.best(part, may.as_deref())).collect())))
            }).collect::<Result<Vec<_>>>()
        })
    }).collect::<Result<Vec<_>>>()?.into_iter().flatten().collect();
    let mut out: HashSet<usize> = found.iter().filter(|f| f.1.is_none()).map(|f| f.0).collect();
    for q in 0..queries.len() {
        let mut l: Vec<(f32, usize)> = found.iter().filter_map(|(i, near)| Some((near.as_ref()?[q]?, *i))).collect();
        l.sort_unstable_by(|x, y| y.0.total_cmp(&x.0).then(sets[x.1].scene.cmp(&sets[y.1].scene)));
        out.extend(l.into_iter().take(most).map(|x| x.1));
    }
    let mut out: Vec<usize> = out.into_iter().collect();
    // As they are in the files.
    out.sort_unstable();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codes_are_about_right() {
        use rand::{RngExt, SeedableRng};
        let r = &mut rand::rngs::StdRng::seed_from_u64(4);
        for dims in [100, 1024] {
            let unit = |r: &mut rand::rngs::StdRng| { let v: Vec<f32> = (0..dims).map(|_| r.random::<f32>() - 0.5).collect(); let l = v.iter().map(|x| x * x).sum::<f32>().sqrt(); v.into_iter().map(|x| x / l).collect::<Vec<_>>() };
            let (mean, q) = (unit(r).iter().map(|x| x * 0.4).collect::<Vec<_>>(), unit(r));
            let asked = Asked::new(&q, &mean);
            for part in [0.0f32, 0.5, 2.0] {
                let v: Vec<f32> = unit(r).iter().zip(&q).map(|(x, y)| x + y * part).collect();
                let most = v.iter().fold(0f32, |m, x| m.max(x.abs()));
                let v: Vec<u8> = v.iter().map(|x| (x / most * 127.0).round() as i8 as u8).collect();
                let mut c = vec![0; words(dims)];
                code(&v, &mean, &mut c);
                let right = v.iter().zip(&q).map(|(x, y)| *x as i8 as f32 * y).sum::<f32>() / visual::length(&v);
                let near = asked.best(&c, None).unwrap();
                assert!((near - right).abs() < 3.0 / (dims as f32).sqrt(), "{dims} {part}: {near} for {right}");
                assert_eq!(asked.best(&c, Some(&[false])), None);
            }
        }
    }
}
