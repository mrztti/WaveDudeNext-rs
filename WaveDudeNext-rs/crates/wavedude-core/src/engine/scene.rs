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
}

impl ScenePixels {
    pub fn blank(width: usize, height: usize, red: u8) -> ScenePixels {
        let mut bgra = vec![0u8; width * height * 4];
        for px in bgra.chunks_exact_mut(4) {
            px[2] = red;
            px[3] = 255;
        }
        ScenePixels { width, height, bgra }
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
}

impl SceneData {
    pub fn new(p: &ScenePixels, s: &SceneSettings) -> SceneData {
        let (w, h) = (p.width, p.height);
        let rim = s.rim.max(0) as usize;
        let gw = w + 2 * rim;
        let gh = h + 2 * rim;
        let stride = gw + 2;
        let rows = gh + 2;
        let mut c2 = vec![1.0f32; stride * rows];
        let mut damp = vec![1.0f32; stride * rows];
        let band = if s.damping_edge > 0 { s.damping_edge as f32 } else { 0.0 };
        let mut max_c2 = 0.0f32;
        let mut image_sources = Vec::new();
        for py in 0..rows {
            for px in 0..stride {
                let ux = px as i64 - 1 - rim as i64;
                let uy = py as i64 - 1 - rim as i64;
                let cx = ux.clamp(0, w as i64 - 1) as usize;
                let cy = uy.clamp(0, h as i64 - 1) as usize;
                let [b, g, r, _a] = p.get_bgra(cx, cy);
                let n = if r == 0 { MIRROR_INDEX } else { r as f32 / 100.0 };
                let cc = 1.0 / (n * n);
                let mut d = 1.0 - b as f32 / 255.0;
                let dx = (-ux).max(ux - (w as i64 - 1)).max(0);
                let dy = (-uy).max(uy - (h as i64 - 1)).max(0);
                let depth = dx.max(dy);
                if depth > 0 && rim > 0 {
                    let into = (depth as f32 / rim as f32).min(1.0);
                    d *= 1.0 - 0.5 * into * into;
                } else if band > 0.0 && depth == 0 {
                    let edge = ux.min(w as i64 - 1 - ux).min(uy).min(h as i64 - 1 - uy) as f32;
                    if edge < band {
                        d *= (edge.max(0.0) / band).sqrt();
                    }
                }
                let i = py * stride + px;
                c2[i] = cc;
                damp[i] = d;
                if px >= 1 && px <= gw && py >= 1 && py <= gh && cc > max_c2 {
                    max_c2 = cc;
                }
                if g > 0 && depth == 0 && ux >= 0 && uy >= 0 && (ux as usize) < w && (uy as usize) < h {
                    image_sources.push(ImageSource { x: ux as usize, y: uy as usize, level: g });
                }
            }
        }
        SceneData { width: w, height: h, rim, stride, rows, edges: s.edges, c2, damp, max_c2, image_sources, image_scale: 1.0 }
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
