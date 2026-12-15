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
