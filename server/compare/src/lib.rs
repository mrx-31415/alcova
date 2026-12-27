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
