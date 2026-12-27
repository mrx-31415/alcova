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
