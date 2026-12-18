//! Scene data: per-cell wave speed (c²) and damping (retention per step) on the padded grid.
//!
//! Grid layout: the simulated area is the canvas plus `rim` cells on every side, surrounded by
//! a one-cell ring that holds the absorbing (Mur) or reflecting boundary. `stride = width + 2*rim + 2`.

use crate::model::EdgeMode;

/// Scene pixels in BGRA order: red is the refractive index × 100 (0 = mirror), green marks
/// image sources, blue is absorption.
#[derive(Clone, Debug)]
pub struct ScenePixels {
    pub width: usize,
    pub height: usize,
    pub bgra: Vec<u8>,
    /// Kerr coefficient and response time per pixel; empty unless a part is nonlinear.
    pub kerr: Vec<[f32; 2]>,
    /// Retention surplus per pixel (amplifiers); empty unless a part amplifies.
    pub gain: Vec<f32>,
    /// Coverage of absorber parts (they change no index, so the outline needs its own mask); empty without one.
    pub dump: Vec<u8>,
}

impl ScenePixels {
    pub fn blank(width: usize, height: usize, red: u8) -> ScenePixels {
        let mut bgra = vec![0u8; width * height * 4];
        for px in bgra.chunks_exact_mut(4) {
            px[2] = red;
            px[3] = 255;
        }
        ScenePixels { width, height, bgra, kerr: Vec::new(), gain: Vec::new(), dump: Vec::new() }
    }
    pub fn set_bgra(&mut self, x: usize, y: usize, v: [u8; 4]) {
        let i = (y * self.width + x) * 4;
        self.bgra[i..i + 4].copy_from_slice(&v);
    }
    pub fn get_bgra(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.width + x) * 4;
        [self.bgra[i], self.bgra[i + 1], self.bgra[i + 2], self.bgra[i + 3]]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SceneSettings {
    /// Cells of rim outside the canvas (0 for none).
    pub rim: i32,
    /// The scene's damping edge: negative = rim, positive = band inside the canvas.
    pub damping_edge: i32,
    pub edges: EdgeMode,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageSource {
    pub x: usize,
    pub y: usize,
    pub level: u8,
}

/// Index of a mirror pixel (red 0) as the C# engine reads it.
pub const MIRROR_INDEX: f32 = 1000.0;

#[derive(Clone, Debug)]
pub struct SceneData {
    pub width: usize,
    pub height: usize,
    rim: usize,
    pub stride: usize,
    pub rows: usize,
    pub edges: EdgeMode,
    pub c2: Vec<f32>,
    pub damp: Vec<f32>,
    max_c2: f32,
    image_sources: Vec<ImageSource>,
    pub image_scale: f64,
    /// Kerr coefficient and response time on the padded grid; empty for a linear scene.
    pub kerr: Vec<[f32; 2]>,
}

impl SceneData {
    /// Builds the padded maps exactly as `SceneData.FromBgra` + `WithRim` do: c² and damping from the canvas pixels
    /// in double precision then rounded to floats, the rim (or border) rings overwriting the damping, a ring of
    /// zeros around the grid.
    pub fn new(p: &ScenePixels, s: &SceneSettings) -> SceneData {
        let (w, h) = (p.width, p.height);
        let rim = (-(s.damping_edge)).max(0) as usize;
        let gw = w + 2 * rim;
        let gh = h + 2 * rim;
        let stride = gw + 2;
        let rows = gh + 2;
        // canvas maps
        let mut cc = vec![0f32; w * h];
        let mut cd = vec![0f32; w * h];
        let mut image_sources = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let [b, g, r, _a] = p.get_bgra(x, y);
                let n = if r == 0 { MIRROR_INDEX as f64 } else { (r as f64 / 100.0).clamp(1.0, 10.0) };
                let speed = 1.0 / n;
                cc[y * w + x] = (speed * speed) as f32;
                let surplus = p.gain.get(y * w + x).copied().unwrap_or(0.0) as f64;
                cd[y * w + x] = (1.0 - b as f64 / 255.0 + surplus) as f32;
                if g > 0 {
                    image_sources.push(ImageSource { x, y, level: g });
                }
            }
        }
        // the grid (canvas grown by the rim, edge values repeated)
        let mut gc = vec![0f32; gw * gh];
        let mut gd = vec![0f32; gw * gh];
        for gy in 0..gh {
            let y = (gy as i64 - rim as i64).clamp(0, h as i64 - 1) as usize;
            for gx in 0..gw {
                let x = (gx as i64 - rim as i64).clamp(0, w as i64 - 1) as usize;
                gc[gy * gw + gx] = cc[y * w + x];
                gd[gy * gw + gx] = cd[y * w + x];
            }
        }
        if rim > 0 {
            for i in 0..rim {
                let into = (rim - i) as f64 / rim as f64;
                let f = (1.0 - 0.5 * into * into) as f32;
                ring(&mut gd, gw, gh, i, f);
            }
        } else {
            let border = (s.damping_edge.max(0) as usize).min(w.min(h) / 2);
            for i in 0..border {
                ring(&mut gd, gw, gh, i, (i as f64 / border as f64).sqrt() as f32);
            }
        }
        // padded layout with a zero ring
        let mut c2 = vec![0f32; stride * rows];
        let mut damp = vec![0f32; stride * rows];
        let mut max_c2 = 0f32;
        for y in 0..gh {
            let a = (y + 1) * stride + 1;
            c2[a..a + gw].copy_from_slice(&gc[y * gw..(y + 1) * gw]);
            damp[a..a + gw].copy_from_slice(&gd[y * gw..(y + 1) * gw]);
        }
        for &v in &c2 {
            if v > max_c2 {
                max_c2 = v;
            }
        }
        // the nonlinearity follows the material into the rim; the ring around the grid stays linear
        let mut kerr = Vec::new();
        if p.kerr.iter().any(|k| k[0] > 0.0) {
            kerr = vec![[0.0f32; 2]; stride * rows];
            for gy in 0..gh {
                let y = (gy as i64 - rim as i64).clamp(0, h as i64 - 1) as usize;
                for gx in 0..gw {
                    let x = (gx as i64 - rim as i64).clamp(0, w as i64 - 1) as usize;
                    kerr[(gy + 1) * stride + gx + 1] = p.kerr[y * w + x];
                }
            }
        }
        SceneData { width: w, height: h, rim, stride, rows, edges: s.edges, c2, damp, max_c2, image_sources, image_scale: 1.0, kerr }
    }

    pub fn rim(&self) -> usize {
        self.rim
    }
    pub fn max_c2(&self) -> f32 {
        self.max_c2
    }
    pub fn image_sources(&self) -> &[ImageSource] {
        &self.image_sources
    }
    pub fn clear_image_sources(&mut self) {
        self.image_sources.clear();
    }
    /// Index into the padded arrays for canvas coordinates (negative = inside the rim).
    pub fn index(&self, x: i32, y: i32) -> usize {
        let px = (x as i64 + 1 + self.rim as i64).clamp(0, self.stride as i64 - 1) as usize;
        let py = (y as i64 + 1 + self.rim as i64).clamp(0, self.rows as i64 - 1) as usize;
        py * self.stride + px
    }
    pub fn c2_at(&self, x: i32, y: i32) -> f32 {
        self.c2[self.index(x, y)]
    }
    pub fn damping_at(&self, x: i32, y: i32) -> f32 {
        self.damp[self.index(x, y)]
    }
}

/// Sets every cell of ring `i` (counted from the grid's outer edge) to `f`.
fn ring(d: &mut [f32], w: usize, h: usize, i: usize, f: f32) {
    for x in i..w - i {
        d[i * w + x] = f;
        d[(h - 1 - i) * w + x] = f;
    }
    for y in i..h - i {
        d[y * w + i] = f;
        d[y * w + w - 1 - i] = f;
    }
}
