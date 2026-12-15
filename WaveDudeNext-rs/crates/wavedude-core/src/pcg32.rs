//! PCG32 (O'Neill) exactly as in the C# `Pcg32`, plus the FNV-1a name hash.
//! All randomness of a project goes through here so that results match the original.

const MULT: u64 = 6364136223846793005;

#[derive(Clone, Debug)]
pub struct Pcg32 {
    state: u64,
    inc: u64,
}

impl Pcg32 {
    pub fn new(seed: u64, stream: u64) -> Self {
        let mut r = Pcg32 { state: 0, inc: (stream << 1) | 1 };
        r.next_u32();
        r.state = r.state.wrapping_add(seed);
        r.next_u32();
        r
    }

    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old.wrapping_mul(MULT).wrapping_add(self.inc);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        (xorshifted >> rot) | (xorshifted << ((rot.wrapping_neg()) & 31))
    }

    /// Uniform integer in `[min, max]` (both inclusive), by rejection sampling.
    pub fn next_range(&mut self, min: i32, max: i32) -> i32 {
        if max <= min {
            return min;
        }
        let range = (max as i64 - min as i64 + 1) as u64;
        let limit = (1u64 << 32) - ((1u64 << 32) % range);
        loop {
            let v = self.next_u32() as u64;
            if v < limit {
                return (min as i64 + (v % range) as i64) as i32;
            }
        }
    }

    /// Uniform double in `[0, 1)` with 24 bits of resolution.
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u32() >> 8) as f64 * (1.0 / 16_777_216.0)
    }
}

/// FNV-1a over the UTF-16 code units of `s`.
pub fn stable_hash(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for c in s.encode_utf16() {
        h ^= c as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}
