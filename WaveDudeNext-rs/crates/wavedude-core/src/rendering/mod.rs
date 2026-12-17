//! Colour schemes, palettes and the mapping from field/intensity values to colours.

pub mod scheme;

pub use scheme::{ColorScheme, Stop};
use rayon::prelude::*;

/// Palette entries of an 8-bit frame.
pub const PALETTE: usize = 255;

/// Palette index of a field value at brightness `b` (0 = most negative, 127 = zero, 254 = most positive).
pub fn field_index(v: f32, b: f64) -> u8 {
    let x = (v as f64 * b).clamp(-1.0, 1.0);
    (x * 127.0 + 127.0) as i32 as u8
}

/// Palette index of an intensity (the colouring uses its square root).
pub fn intensity_index(i: f32, b: f64) -> u8 {
    let root = (i.max(0.0) as f64).sqrt();
    if root > 0.0 {
        ((root * b).min(1.0) * 254.0) as i32 as u8
    } else {
        0
    }
}

/// Gradient position in [0,1] of a field value (float colouring, used by exports).
pub fn field_position(v: f32, b: f64) -> f64 {
    ((v as f64 * b).clamp(-1.0, 1.0) + 1.0) / 2.0
}

pub fn intensity_position(i: f32, b: f64) -> f64 {
    let x = ((i.max(0.0) as f64).sqrt() * b).clamp(0.0, 1.0);
    // Round away the f32 representation error of the input (1e-7 is far below a LUT step).
    (x * 1e7).round() / 1e7
}

fn level(c: u8, black: f64) -> u8 {
    let l = (c as f64 / 255.0 * (1.0 - black) + black).clamp(0.0, 1.0);
    (l * 255.0).round() as u8
}

/// Applies the layer's black level to a colour.
pub fn with_black_level(c: [u8; 3], black: f64) -> [u8; 3] {
    [level(c[0], black), level(c[1], black), level(c[2], black)]
}

#[derive(Clone, Debug)]
pub struct ColorLut {
    pub colors: Vec<[u8; 3]>,
}

impl ColorLut {
    pub fn new(scheme: &ColorScheme, black_level: f64) -> ColorLut {
        let colors = (0..PALETTE).map(|i| with_black_level(scheme.evaluate(i as f64 / (PALETTE - 1) as f64), black_level)).collect();
        ColorLut { colors }
    }

    /// BGRA pixel for a palette index.
    pub fn bgra(&self, idx: u8) -> [u8; 4] {
        let c = self.colors[(idx as usize).min(PALETTE - 1)];
        [c[2], c[1], c[0], 255]
    }

    /// Colours a plane of palette indices into a BGRA buffer.
    pub fn render_indexed(&self, indices: &[u8], out: &mut [u8]) {
        let table: Vec<[u8; 4]> = (0..PALETTE).map(|i| self.bgra(i as u8)).collect();
        out.par_chunks_mut(4 * 4096).zip(indices.par_chunks(4096)).for_each(|(o, i)| {
            for (px, &idx) in o.chunks_exact_mut(4).zip(i) {
                px.copy_from_slice(&table[(idx as usize).min(PALETTE - 1)]);
            }
        });
    }
}

/// Rounds a float to the nearest half-precision value (ties to even), returned as a float: what a 16-bit frame
/// stores, which the 8-bit index is computed from. Bit-level, as the original's capture kernel does it.
pub fn round_to_half(f: f32) -> f32 {
    let u = f.to_bits();
    let sign = u & 0x8000_0000;
    let a = u & 0x7FFF_FFFF;
    if a >= 0x7F80_0000 {
        return f; // inf or nan
    }
    if a >= 0x477F_F000 {
        return f32::from_bits(sign | 0x7F80_0000); // 65520 and up round to infinity
    }
    if a < 0x3880_0000 {
        // below 2^-14: a subnormal half, a multiple of 2^-24
        let q = (f32::from_bits(a) * 16777216.0).round_ties_even() * 5.960_464_5e-8;
        return f32::from_bits(sign | q.to_bits());
    }
    let rest = a & 0x1FFF;
    let mut kept = a & !0x1FFF;
    if rest > 0x1000 || (rest == 0x1000 && (kept & 0x2000) != 0) {
        kept += 0x2000;
    }
    f32::from_bits(sign | kept)
}

/// The palette index of a field sample in an 8-bit frame: the half a 16-bit frame stores, scaled, in single precision.
pub fn field_index_frame(v: f32, brightness: f32) -> u8 {
    let scaled = round_to_half(v) * brightness;
    if scaled.is_nan() {
        return 127;
    }
    (scaled.clamp(-1.0, 1.0) * 127.0 + 127.0) as i32 as u8
}

/// The palette index of an intensity sample (block mean of the blended, scaled intensity) in an 8-bit frame:
/// rooted, rounded to a half, then scaled.
pub fn intensity_index_frame(mean: f32, brightness: f32) -> u8 {
    let root = round_to_half(mean.sqrt());
    if root > 0.0 {
        ((root * brightness).min(1.0) * 254.0) as i32 as u8
    } else {
        0
    }
}
