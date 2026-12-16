//! Stash-compatible video phash: 25 frames in a 5x5 sheet, then goimagehash's PerceptionHash.
//! Matching against shared databases needs the same bits, so this follows the Go code's integer
//! rounding, its bilinear resizer (nfnt/resize) and even its approximate median.
use image::RgbImage;
use std::f64::consts::PI;

pub const FRAMES: usize = 25;
pub fn times(duration: f64) -> Vec<f64> {
    let step = (0.9 * duration) / FRAMES as f64;
    (0..FRAMES).map(|i| 0.05 * duration + i as f64 * step).collect()
}

pub fn sheet(frames: &[RgbImage], columns: u32) -> RgbImage {
    let (w, h) = frames[0].dimensions();
    let mut out = RgbImage::new(w * columns, h * (frames.len() as u32).div_ceil(columns));
    for (i, f) in frames.iter().enumerate() {
        image::imageops::replace(&mut out, f, (i as u32 % columns * w) as i64, (i as u32 / columns * h) as i64);
    }
    out
}

/// Resizes rows to `to` pixels and transposes, so running it twice resizes both directions.
fn pass(src: &[[u8; 3]], w: usize, h: usize, to: usize) -> Vec<[u8; 3]> {
    let scale = w as f64 / to as f64;
    let len = 2 * scale.ceil().max(1.0) as usize;
    let factor = (1.0 / scale).min(1.0);
    let mut out = vec![[0; 3]; to * h];
    for y in 0..to {
        let mut x = scale * (y as f64 + 0.5) - 0.5;
        let start = x as i64 - len as i64 / 2 + 1;
        x -= start as f64;
        let weights: Vec<i32> = (0..len).map(|i| (((1.0 - ((x - i as f64) * factor).abs()).max(0.0)) * 256.0) as i32).collect();
        let sum: i32 = weights.iter().sum();
        for row in 0..h {
            let mut acc = [0i32; 3];
            for (i, c) in weights.iter().enumerate().filter(|(_, c)| **c != 0) {
                let p = src[row * w + (start + i as i64).clamp(0, w as i64 - 1) as usize];
                for k in 0..3 { acc[k] += c * p[k] as i32; }
            }
            out[y * h + row] = acc.map(|a| (a / sum).clamp(0, 255) as u8);
        }
    }
    out
}

fn dct(v: &[f64; 64]) -> [f64; 64] {
    std::array::from_fn(|k| v.iter().enumerate().map(|(n, x)| x * (PI * (n as f64 + 0.5) * k as f64 / 64.0).cos()).sum())
}

/// goimagehash's median. Element k-1 is whatever its quickselect left there, which isn't always the
/// true neighbour, so the algorithm has to be the same.
fn median(mut s: [f64; 64]) -> f64 {
    let (mut low, mut hi, k) = (0, 63, 32);
    while low < hi {
        let pivot = low / 2 + hi / 2;
        let value = s[pivot];
        let mut store = low;
        s.swap(pivot, hi);
        for i in low..hi {
            if s[i] < value { s.swap(store, i); store += 1; }
        }
        s.swap(hi, store);
        if k <= store { hi = store } else { low = store + 1 }
    }
    s[k - 1] / 2.0 + s[k] / 2.0
}

pub fn hash(img: &RgbImage) -> u64 {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let src: Vec<[u8; 3]> = img.pixels().map(|p| p.0).collect();
    let small = pass(&pass(&src, w, h, 64), h, 64, 64);
    let mut grid: Vec<[f64; 64]> = (0..64).map(|y| dct(&std::array::from_fn(|x| {
        let [r, g, b] = small[y * 64 + x];
        0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64
    }))).collect();
    for x in 0..64 {
        let col = dct(&std::array::from_fn(|y| grid[y][x]));
        for y in 0..64 { grid[y][x] = col[y]; }
    }
    let low: [f64; 64] = std::array::from_fn(|i| grid[i / 8][i % 8]);
    let m = median(low);
    low.iter().enumerate().fold(0, |a, (i, v)| if *v > m { a | 1 << (63 - i) } else { a })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Expected values come from goimagehash v1.1.0 itself, on the same generated pictures.
    #[test]
    fn same_bits_as_the_go_library() {
        for (w, h, want) in [(800, 450, 0x801f7c71676c49dau64), (800, 1420, 0x80011f1f3f3f3c78), (810, 333, 0x811c71666d5bf6a8), (800, 600, 0x801f3f787167664c)] {
            let img = RgbImage::from_fn(w, h, |x, y| image::Rgb([((x * x / 90 + y * 3) & 255) as u8, ((x * 2 + y * y / 70) & 255) as u8, ((x * y / 300) & 255) as u8]));
            assert_eq!(format!("{:016x}", hash(&img)), format!("{want:016x}"), "{w}x{h}");
        }
    }
}
