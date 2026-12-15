use super::emitter::Emitter;
use super::scene::SceneData;
use crate::model::EdgeMode;
use rayon::prelude::*;

const KERNEL_CORNER: f32 = 0.066;
const KERNEL_EDGE: f32 = 0.184;
const NEAR: f32 = 4.0 / 3.0;
const FAR: f32 = -1.0 / 12.0;
const CENTRE4: f32 = -5.0;
const NINE_POINT_LAMBDA_MAX: f32 = 1.5;
const FOURTH_ORDER_LAMBDA_MAX: f32 = 32.0 / 3.0;
const SUB_STEP_TARGET_LIMIT: f32 = 2.0;
const MUR_FACTOR: f32 = 0.56213877;

#[derive(Clone, Copy, Debug)]
pub struct EngineOptions {
    pub fourth_order: bool,
    pub time_decay: f64,
    pub intensity_scale: f64,
    pub source_frequency_scale: f64,
}

/// Number of sub-steps per step that keeps the explicit scheme stable for the largest c².
pub fn sub_steps(max_c2: f32, fourth_order: bool) -> u32 {
    let lambda = if fourth_order { FOURTH_ORDER_LAMBDA_MAX } else { NINE_POINT_LAMBDA_MAX };
    let n = (max_c2 * lambda / SUB_STEP_TARGET_LIMIT).max(0.0).sqrt().ceil();
    (n as u32).max(1)
}

pub struct WaveSimulator {
    scene: SceneData,
    opts: EngineOptions,
    emitters: Vec<Emitter>,
    sub: u32,
    u: Vec<f32>,
    p: Vec<f32>,
    s1: Vec<f32>,
    s2: Vec<f32>,
    d_sub: Vec<f32>,
    c2_sub: Vec<f32>,
    alpha: f32,
    step_no: u64,
}

impl WaveSimulator {
    pub fn new(scene: SceneData, opts: EngineOptions, emitters: Vec<Emitter>) -> WaveSimulator {
        let n = scene.stride * scene.rows;
        let sub = sub_steps(scene.max_c2(), opts.fourth_order);
        let d_sub = scene.damp.iter().map(|&d| d.max(0.0).powf(1.0 / sub as f32)).collect();
        let m = 1.0 / (sub as f32 * sub as f32);
        let c2_sub = scene.c2.iter().map(|&c| c * m).collect();
        let lowest_level = 100.0;
        let alpha = (-1.0 / (opts.time_decay * 100.0 / lowest_level).max(1.0)).exp() as f32;
        WaveSimulator {
            scene,
            opts,
            emitters,
            sub,
            u: vec![0.0; n],
            p: vec![0.0; n],
            s1: vec![0.0; n],
            s2: vec![0.0; n],
            d_sub,
            c2_sub,
            alpha,
            step_no: 0,
        }
    }

    pub fn scene(&self) -> &SceneData {
        &self.scene
    }
    pub fn steps_done(&self) -> u64 {
        self.step_no
    }
    pub fn sub_steps(&self) -> u32 {
        self.sub
    }
    pub fn width(&self) -> usize {
        self.scene.width
    }
    pub fn height(&self) -> usize {
        self.scene.height
    }

    pub fn reset(&mut self) {
        self.u.fill(0.0);
        self.p.fill(0.0);
        self.s1.fill(0.0);
        self.s2.fill(0.0);
        self.step_no = 0;
    }

    pub fn set_emitters(&mut self, e: Vec<Emitter>) {
        self.emitters = e;
    }

    pub fn field_at(&self, x: i32, y: i32) -> f32 {
        self.u[self.scene.index(x, y)]
    }

    /// The displayed intensity: the two exponential averages blended, times the scale.
    pub fn intensity_at(&self, x: i32, y: i32) -> f32 {
        let i = self.scene.index(x, y);
        (self.s1[i] * 0.5 + self.s2[i] * 0.5) * self.opts.intensity_scale as f32
    }

    /// Copies the canvas part of the field into `out` (row-major, width × height).
    pub fn copy_field(&self, out: &mut [f32]) {
        let (w, h) = (self.scene.width, self.scene.height);
        for y in 0..h {
            let a = self.scene.index(0, y as i32);
            out[y * w..(y + 1) * w].copy_from_slice(&self.u[a..a + w]);
        }
    }

    pub fn copy_intensity(&self, out: &mut [f32]) {
        let (w, h) = (self.scene.width, self.scene.height);
        let k = self.opts.intensity_scale as f32;
        for y in 0..h {
            let a = self.scene.index(0, y as i32);
            for x in 0..w {
                out[y * w + x] = (self.s1[a + x] * 0.5 + self.s2[a + x] * 0.5) * k;
            }
        }
    }

    pub fn field_plane(&self) -> &[f32] {
        &self.u
    }

    pub fn step(&mut self) {
        self.apply_sources();
        for s in 0..self.sub {
            self.advance();
            if s + 1 == self.sub {
                self.update_intensity();
            }
        }
        self.step_no += 1;
    }

    fn apply_sources(&mut self) {
        let t = self.step_no as f64;
        let scale = self.opts.source_frequency_scale;
        for e in &self.emitters {
            if let Some(v) = e.drive(t, scale) {
                let i = self.scene.index(e.x as i32, e.y as i32);
                self.u[i] = self.u[i] * 0.9 + v as f32 * 0.1;
            }
        }
        let t32 = t;
        for s in self.scene.image_sources() {
            let w = s.level as f64 / 255.0 * 0.5 * scale;
            let v = (w * t32).sin() * self.scene.image_scale.min(1.0).max(0.0).max(1e-9);
            let i = self.scene.index(s.x as i32, s.y as i32);
            self.u[i] = self.u[i] * 0.9 + v as f32 * 0.1;
        }
    }

    fn advance(&mut self) {
        let stride = self.scene.stride;
        let rows = self.scene.rows;
        let gw = stride - 2;
        let gh = rows - 2;
        let fourth = self.opts.fourth_order;
        let u = &self.u;
        let d = &self.d_sub;
        let c2 = &self.c2_sub;
        self.p
            .par_chunks_mut(stride)
            .enumerate()
            .skip(1)
            .take(gh)
            .for_each(|(y, prow)| {
                let base = y * stride;
                let use4_row = y >= 2 && y + 3 <= rows;
                for x in 1..=gw {
                    let i = base + x;
                    let c = u[i];
                    let lap = if fourth && use4_row && x >= 2 && x + 3 <= stride {
                        NEAR * (u[i - 1] + u[i + 1] + u[i - stride] + u[i + stride])
                            + FAR * (u[i - 2] + u[i + 2] + u[i - 2 * stride] + u[i + 2 * stride])
                            + CENTRE4 * c
                    } else {
                        KERNEL_CORNER * (u[i - stride - 1] + u[i - stride + 1] + u[i + stride - 1] + u[i + stride + 1])
                            + KERNEL_EDGE * (u[i - 1] + u[i + 1] + u[i - stride] + u[i + stride])
                            - c
                    };
                    prow[x] = c + (c - prow[x]) * d[i] + lap * c2[i];
                }
            });
        if self.scene.edges == EdgeMode::Open {
            self.absorb_ring(gw, gh);
        }
        std::mem::swap(&mut self.u, &mut self.p);
    }

    /// Mur's first-order absorbing condition on the one-cell ring.
    fn absorb_ring(&mut self, gw: usize, gh: usize) {
        let stride = self.scene.stride;
        let rows = self.scene.rows;
        let mut set = |rx: usize, ry: usize| {
            let ix = rx.clamp(1, gw);
            let iy = ry.clamp(1, gh);
            let inner = iy * stride + ix;
            let ring = ry * stride + rx;
            let s = (self.c2_sub[inner]).sqrt() * MUR_FACTOR;
            let k = (s - 1.0) / (s + 1.0);
            self.p[ring] = self.u[inner] + k * (self.p[inner] - self.u[ring]);
        };
        for x in 0..stride {
            set(x, 0);
            set(x, rows - 1);
        }
        for y in 1..rows - 1 {
            set(0, y);
            set(stride - 1, y);
        }
    }

    fn update_intensity(&mut self) {
        let a = self.alpha;
        let b = 1.0 - a;
        let u = &self.u;
        self.s1
            .par_iter_mut()
            .zip(self.s2.par_iter_mut())
            .zip(u.par_iter())
            .for_each(|((s1, s2), &v)| {
                *s1 = *s1 * a + v * v * b;
                *s2 = *s2 * a + *s1 * b;
            });
    }
}
