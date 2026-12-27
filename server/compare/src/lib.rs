//! What visual search does for every frame. The root `Cargo.toml` has it optimised in development builds too: there it
//! took most of a search's seconds, and optimising all of the server makes each build four times as long.

/// How far a vector of signed bytes goes in a direction, and its own length, squared.
pub fn sums(v: &[u8], q: &[i16]) -> (i32, i32) {
    #[inline(always)]
    fn all(v: &[u8], q: &[i16]) -> (i32, i32) { v.iter().zip(q).fold((0i32, 0i32), |(d, o), (x, q)| { let x = *x as i8 as i32; (d + x * *q as i32, o + x * x) }) }
    #[cfg(target_arch = "x86_64")]
    {
        #[target_feature(enable = "avx2")]
        unsafe fn wide(v: &[u8], q: &[i16]) -> (i32, i32) { all(v, q) }
        if is_x86_feature_detected!("avx2") { return unsafe { wide(v, q) } }
    }
    all(v, q)
}

/// A frame's bits, whether each number is above the average, and after them one number for how far off those bits are.
pub fn code(v: &[u8], mean: &[f32], to: &mut [u64]) {
    let len = (v.iter().map(|x| (*x as i8 as i32).pow(2)).sum::<i32>() as f32).sqrt();
    let (mut square, mut sum) = (0f32, 0f32);
    let last = to.len() - 1;
    to.fill(0);
    for (i, (x, m)) in v.iter().zip(mean).enumerate() {
        let d = *x as i8 as f32 / len - m;
        to[i / 64] |= ((d > 0.0) as u64) << (i % 64);
        square += d * d; sum += d.abs();
    }
    // What a step of the bits is worth, so that a frame far from the average isn't taken for one close by.
    to[last] = (if sum > 0.0 { square / sum } else { 0.0 }).to_bits() as u64;
}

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
