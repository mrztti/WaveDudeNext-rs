//! The CPU wave engine, operation for operation the original `WaveSimulator` (leapfrog on a padded grid,
//! 9-point or 4th-order Laplacian with sub-stepping, soft sources, two cascaded intensity averages, Mur edges).
//! It is the reference the GPU engine is checked against.

use super::api::{CaptureParams, Frame, ProbeSamples, WaveEngine};
use super::emitter::{Emitter, EmitterState};
use crate::rendering::{field_index_frame, intensity_index_frame};
use super::scene::SceneData;
use crate::model::EdgeMode;
use rayon::prelude::*;

pub const KERNEL_CORNER: f32 = 0.066;
pub const KERNEL_EDGE: f32 = 0.184;
pub const FOURTH_NEAR: f32 = 4.0 / 3.0;
pub const FOURTH_FAR: f32 = -1.0 / 12.0;
pub const FOURTH_CENTRE: f32 = -5.0;
pub const FOURTH_LAMBDA_MAX: f32 = 32.0 / 3.0;
pub const SUB_STEP_TARGET_LIMIT: f32 = 2.0;
/// Weight of the old field value when a source value is blended in.
pub const SOURCE_OPACITY: f32 = 0.9;
/// The nominal source level the intensity's time constant is calibrated against.
pub const NOMINAL_DECAY_LEVEL: f64 = 100.0;
/// Weight of the second intensity stage in the displayed blend.
pub const INTENSITY_BLEND: f32 = 0.5;
/// Phase speed of the 9-point stencil for c² = 1 (the open edge is tuned to it).
pub const MUR_FACTOR: f32 = 0.56213877;

#[derive(Clone, Copy, Debug)]
pub struct EngineOptions {
    pub fourth_order: bool,
    pub time_decay: f64,
    pub intensity_scale: f64,
    pub source_frequency_scale: f64,
}

/// Number of sub-steps per step: 1 for the 9-point stencil; for the 4th-order stencil the smallest n with
/// c²·λmax/n² ≤ 2.
pub fn sub_steps(max_c2: f32, fourth_order: bool) -> u32 {
    if !fourth_order || max_c2 <= 0.0 {
        return 1;
    }
    let n = (max_c2 as f64 * FOURTH_LAMBDA_MAX as f64 / SUB_STEP_TARGET_LIMIT as f64).sqrt().ceil();
    (n as u32).max(1)
}

/// How much of a cell's index change survives a sub-step, for a response time in steps (0 = instantaneous).
pub fn kerr_retention(response_time: f32, sub: u32) -> f32 {
    if response_time > 0.0 {
        (-1.0 / (response_time as f64 * sub as f64)).exp() as f32
    } else {
        0.0
    }
}

/// The relative index change of a Kerr cell after a sub-step: it relaxes towards chi·u² (the kernel does the same).
pub fn kerr_response(shift: f32, chi: f32, u: f32, retention: f32) -> f32 {
    shift * retention + chi * u * u * (1.0 - retention)
}

/// Newton steps of `kerr_solve`; started from the last field it converges to float precision in fewer.
const KERR_ITERATIONS: usize = 4;

/// The field u whose displacement (1 + shift(u))² u is `displacement`, shift(u) being `kerr_response` of u. The
/// function rises monotonically in u, so Newton from the previous field finds the one root.
pub fn kerr_solve(displacement: f32, shift: f32, chi: f32, retention: f32, guess: f32) -> f32 {
    let (base, gain) = (1.0 + shift * retention, chi * (1.0 - retention));
    let mut u = guess;
    for _ in 0..KERR_ITERATIONS {
        let n = base + gain * u * u;
        u -= (n * n * u - displacement) / (n * (n + 4.0 * gain * u * u));
    }
    u
}

/// The stencil at cell `i`: 4th-order where it fits, else 9-point.
#[inline(always)]
fn laplacian(u: &[f32], i: usize, stride: usize, fourth: bool) -> f32 {
    let c = u[i];
    if fourth {
        FOURTH_FAR * (u[i - 2] + u[i + 2] + u[i - 2 * stride] + u[i + 2 * stride])
            + FOURTH_NEAR * (u[i - 1] + u[i + 1] + u[i - stride] + u[i + stride])
            + FOURTH_CENTRE * c
    } else {
        KERNEL_CORNER * (u[i - stride - 1] + u[i - stride + 1] + u[i + stride - 1] + u[i + stride + 1])
            + KERNEL_EDGE * (u[i - 1] + u[i + 1] + u[i - stride] + u[i + stride])
            - c
    }
}

/// The lowest source level in use (image levels first, then emitters), or the nominal level.
pub fn lowest_source_level(levels_used: &[bool; 256], emitters: &[Emitter]) -> f64 {
    let mut min_level = 0.0;
    for (level, used) in levels_used.iter().enumerate().skip(1) {
        if *used {
            min_level = level as f64;
            break;
        }
    }
    for e in emitters {
        if e.level > 0.0 && (min_level == 0.0 || e.level < min_level) {
            min_level = e.level;
        }
    }
    if min_level == 0.0 {
        NOMINAL_DECAY_LEVEL
    } else {
        min_level
    }
}

/// Retention factor of the intensity averages per step.
pub fn intensity_retention(time_decay: f64, lowest_level: f64) -> f32 {
    let tau = (time_decay * NOMINAL_DECAY_LEVEL / lowest_level).max(1.0);
    (-1.0 / tau).exp() as f32
}

/// Per-sub-step damping and c² multiplier for a scene (shared with the GPU engine).
/// A cell's damping per sub-step: the n-th root of the per-step factor, in double precision.
pub fn sub_step_damping(d: f32, sub: u32) -> f32 {
    if sub > 1 {
        (d as f64).powf(1.0 / sub as f64) as f32
    } else {
        d
    }
}

/// The c² multiplier of a sub-step.
pub fn sub_step_mult(sub: u32) -> f32 {
    if sub > 1 {
        1.0 / (sub * sub) as f32
    } else {
        1.0
    }
}

/// Per-sub-step damping and c² multiplier for a scene.
pub fn sub_step_tables(scene: &SceneData, sub: u32) -> (Vec<f32>, f32) {
    (scene.damp.iter().map(|&d| sub_step_damping(d, sub)).collect(), sub_step_mult(sub))
}

pub struct WaveSimulator {
    scene: SceneData,
    opts: EngineOptions,
    emitters: Vec<Emitter>,
    states: Vec<EmitterState>,
    sub: u32,
    u: Vec<f32>,
    p: Vec<f32>,
    s1: Vec<f32>,
    s2: Vec<f32>,
    d_sub: Vec<f32>,
    mult: f32,
    /// Nonlinear scenes only: each cell's relative index change (now and one sub-step ago) and its retention.
    index_shift: Vec<[f32; 2]>,
    retention: Vec<f32>,
    alpha: f32,
    levels_used: [bool; 256],
    step_no: u64,
    track: bool,
    probe_cells: Vec<usize>,
    rec_field: Vec<f32>,
    rec_intensity: Vec<f32>,
    rec_steps: usize,
}

impl WaveSimulator {
    pub fn new(scene: SceneData, opts: EngineOptions, emitters: Vec<Emitter>) -> WaveSimulator {
        let n = scene.stride * scene.rows;
        let sub = sub_steps(scene.max_c2(), opts.fourth_order);
        let (d_sub, mult) = sub_step_tables(&scene, sub);
        let mut levels_used = [false; 256];
        for s in scene.image_sources() {
            levels_used[s.level as usize] = true;
        }
        let retention: Vec<f32> = scene.kerr.iter().map(|k| kerr_retention(k[1], sub)).collect();
        let index_shift = vec![[0.0; 2]; retention.len()];
        let mut sim = WaveSimulator {
            scene,
            opts,
            emitters: vec![],
            states: vec![],
            sub,
            u: vec![0.0; n],
            p: vec![0.0; n],
            s1: vec![0.0; n],
            s2: vec![0.0; n],
            d_sub,
            mult,
            index_shift,
            retention,
            alpha: 0.0,
            levels_used,
            step_no: 0,
            track: true,
            probe_cells: Vec::new(),
            rec_field: Vec::new(),
            rec_intensity: Vec::new(),
            rec_steps: 0,
        };
        sim.set_emitters(emitters);
        sim
    }

    pub fn scene(&self) -> &SceneData {
        &self.scene
    }
    pub fn options(&self) -> EngineOptions {
        self.opts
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
    pub fn intensity_alpha(&self) -> f32 {
        self.alpha
    }
    pub fn emitters(&self) -> &[Emitter] {
        &self.emitters
    }

    pub fn reset(&mut self) {
        self.u.fill(0.0);
        self.p.fill(0.0);
        self.s1.fill(0.0);
        self.s2.fill(0.0);
        self.index_shift.fill([0.0; 2]);
        self.states = self.emitters.iter().map(|e| e.initial_state()).collect();
        self.step_no = 0;
    }

    /// Installs the emitters (those outside the canvas are dropped) and re-derives the intensity constant.
    pub fn set_emitters(&mut self, e: Vec<Emitter>) {
        let (w, h) = (self.scene.width, self.scene.height);
        self.emitters = e.into_iter().filter(|e| e.x < w && e.y < h).collect();
        self.states = self.emitters.iter().map(|e| e.initial_state()).collect();
        self.alpha = intensity_retention(self.opts.time_decay, lowest_source_level(&self.levels_used, &self.emitters));
    }

    pub fn field_at(&self, x: i32, y: i32) -> f32 {
        self.u[self.scene.index(x, y)]
    }

    /// The displayed intensity: the two exponential averages blended, times the scale.
    pub fn intensity_at(&self, x: i32, y: i32) -> f32 {
        let i = self.scene.index(x, y);
        (self.s1[i] * (1.0 - INTENSITY_BLEND) + self.s2[i] * INTENSITY_BLEND) * self.opts.intensity_scale as f32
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
                out[y * w + x] = (self.s1[a + x] * (1.0 - INTENSITY_BLEND) + self.s2[a + x] * INTENSITY_BLEND) * k;
            }
        }
    }

    pub fn field_plane(&self) -> &[f32] {
        &self.u
    }

    pub fn step(&mut self) {
        self.apply_sources();
        for s in 1..=self.sub {
            self.advance(s == self.sub);
        }
        self.step_no += 1;
        self.record_probes();
    }

    fn apply_sources(&mut self) {
        let t = self.step_no as f64;
        let scale = self.opts.source_frequency_scale;
        let blend = 1.0 - SOURCE_OPACITY;
        if !self.scene.image_sources().is_empty() {
            let mut level_value = [0f32; 256];
            for level in 1..256 {
                if self.levels_used[level] {
                    let f = level as f64 / 255.0 * 0.5 * scale;
                    level_value[level] = ((f * t).sin() * self.scene.image_scale) as f32;
                }
            }
            for s in self.scene.image_sources() {
                let i = self.scene.index(s.x as i32, s.y as i32);
                self.u[i] = self.u[i] * SOURCE_OPACITY + level_value[s.level as usize] * blend;
            }
        }
        for (e, st) in self.emitters.iter().zip(self.states.iter_mut()) {
            if let Some(v) = e.drive(st, t, scale) {
                let i = self.scene.index(e.x as i32, e.y as i32);
                let keep = if e.additive { 1.0 } else { SOURCE_OPACITY };
                self.u[i] = self.u[i] * keep + v * blend;
            }
        }
    }

    fn advance(&mut self, last: bool) {
        if !self.retention.is_empty() {
            return self.advance_kerr(last);
        }
        let stride = self.scene.stride;
        let rows = self.scene.rows;
        let gw = stride - 2;
        let gh = rows - 2;
        let fourth = self.opts.fourth_order;
        let (u, d, c2, mult) = (&self.u, &self.d_sub, &self.scene.c2, self.mult);
        let alpha = self.alpha;
        let beta = 1.0 - alpha;
        let track = self.track;
        self.p
            .par_chunks_mut(stride)
            .zip(self.s1.par_chunks_mut(stride))
            .zip(self.s2.par_chunks_mut(stride))
            .enumerate()
            .skip(1)
            .take(gh)
            .for_each(|(y, ((prow, s1row), s2row))| {
                let base = y * stride;
                let row_allows4 = fourth && y >= 2 && y + 3 <= rows;
                for x in 1..=gw {
                    let i = base + x;
                    let c = u[i];
                    let lap = laplacian(u, i, stride, row_allows4 && x >= 2 && x + 3 <= stride);
                    let next = c + (c - prow[x]) * d[i] + lap * c2[i] * mult;
                    prow[x] = next;
                    if last && track {
                        let a = s1row[x] * alpha + next * next * beta;
                        s1row[x] = a;
                        s2row[x] = s2row[x] * alpha + a * beta;
                    }
                }
            });
        if self.scene.edges == EdgeMode::Open {
            self.absorb_ring(gw, gh);
        }
        std::mem::swap(&mut self.u, &mut self.p);
    }

    /// `advance` for a nonlinear scene. A Kerr cell has the index n0 (1 + shift), so the leapfrog runs on the
    /// displacement D = (1 + shift)² u and the field is solved back from it; that form conserves energy, which
    /// merely varying c² with the field does not. With no shift it is the linear update.
    fn advance_kerr(&mut self, last: bool) {
        let stride = self.scene.stride;
        let rows = self.scene.rows;
        let gw = stride - 2;
        let gh = rows - 2;
        let fourth = self.opts.fourth_order;
        let (u, d, c2, mult) = (&self.u, &self.d_sub, &self.scene.c2, self.mult);
        let (kerr, retention) = (&self.scene.kerr, &self.retention);
        let alpha = self.alpha;
        let beta = 1.0 - alpha;
        let track = self.track;
        self.p
            .par_chunks_mut(stride)
            .zip(self.s1.par_chunks_mut(stride))
            .zip(self.s2.par_chunks_mut(stride))
            .zip(self.index_shift.par_chunks_mut(stride))
            .enumerate()
            .skip(1)
            .take(gh)
            .for_each(|(y, (((prow, s1row), s2row), shifts))| {
                let base = y * stride;
                let row_allows4 = fourth && y >= 2 && y + 3 <= rows;
                for x in 1..=gw {
                    let i = base + x;
                    let c = u[i];
                    let lap = laplacian(u, i, stride, row_allows4 && x >= 2 && x + 3 <= stride);
                    let chi = kerr[i][0];
                    let next = if chi > 0.0 {
                        let [now, before] = shifts[x];
                        let (held, held_before) = ((1.0 + now) * (1.0 + now) * c, (1.0 + before) * (1.0 + before) * prow[x]);
                        let displacement = held + (held - held_before) * d[i] + lap * c2[i] * mult;
                        let next = kerr_solve(displacement, now, chi, retention[i], c);
                        shifts[x] = [kerr_response(now, chi, next, retention[i]), now];
                        next
                    } else {
                        c + (c - prow[x]) * d[i] + lap * c2[i] * mult
                    };
                    prow[x] = next;
                    if last && track {
                        let a = s1row[x] * alpha + next * next * beta;
                        s1row[x] = a;
                        s2row[x] = s2row[x] * alpha + a * beta;
                    }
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
        let mult = self.mult;
        let (c2, u) = (&self.scene.c2, &self.u);
        let p = &mut self.p;
        let mut set = |ring: usize, inner: usize| {
            let s = (c2[inner] * mult).sqrt() * MUR_FACTOR;
            let k = (s - 1.0) / (s + 1.0);
            p[ring] = u[inner] + k * (p[inner] - u[ring]);
        };
        for x in 0..=gw + 1 {
            let ix = x.clamp(1, gw);
            set(x, stride + ix);
            set((gh + 1) * stride + x, gh * stride + ix);
        }
        for y in 1..=gh {
            set(y * stride, y * stride + 1);
            set(y * stride + gw + 1, y * stride + gw);
        }
    }
}

impl WaveSimulator {
    /// Switches the intensity averages on or off (they are only needed for intensity pictures and probes).
    pub fn set_track_intensity(&mut self, track: bool) {
        self.track = track;
    }

    fn record_probes(&mut self) {
        if self.probe_cells.is_empty() {
            return;
        }
        let k = self.opts.intensity_scale as f32;
        for &i in &self.probe_cells {
            self.rec_field.push(self.u[i]);
        }
        if self.track {
            for &i in &self.probe_cells {
                self.rec_intensity.push((self.s1[i] * (1.0 - INTENSITY_BLEND) + self.s2[i] * INTENSITY_BLEND) * k);
            }
        }
        self.rec_steps += 1;
    }
}

impl WaveEngine for WaveSimulator {
    fn describe(&self) -> String {
        format!("CPU ({} threads)", rayon::current_num_threads())
    }
    fn step(&mut self) {
        WaveSimulator::step(self);
    }
    fn steps_done(&self) -> u64 {
        self.step_no
    }
    fn set_probe_pixels(&mut self, pixels: &[(i32, i32)]) {
        self.probe_cells = pixels.iter().map(|&(x, y)| self.scene.index(x, y)).collect();
        self.rec_field.clear();
        self.rec_intensity.clear();
        self.rec_steps = 0;
    }
    fn drain_probes(&mut self) -> ProbeSamples {
        let s = ProbeSamples {
            pixels: self.probe_cells.len(),
            steps: self.rec_steps,
            field: std::mem::take(&mut self.rec_field),
            intensity: std::mem::take(&mut self.rec_intensity),
        };
        self.rec_steps = 0;
        s
    }
    fn copy_planes(&mut self, field: Option<&mut [f32]>, intensity: Option<&mut [f32]>) {
        if let Some(f) = field {
            self.copy_field(f);
        }
        if let Some(i) = intensity {
            self.copy_intensity(i);
        }
    }
    fn capture(&mut self, p: &CaptureParams) -> Frame {
        let (w, h) = (self.scene.width, self.scene.height);
        let d = p.divisor.max(1);
        let (ow, oh) = ((w + d - 1) / d, (h + d - 1) / d);
        let mut f = vec![0.0f32; w * h];
        self.copy_field(&mut f);
        let mut field = vec![0u8; ow * oh];
        let fb = p.field_brightness;
        reduce(&f, w, h, d, ow, &mut field, |v| field_index_frame(v, fb));
        let intensity = (p.with_intensity && self.track).then(|| {
            let mut i = vec![0.0f32; w * h];
            self.copy_intensity(&mut i);
            let mut out = vec![0u8; ow * oh];
            let ib = p.intensity_brightness;
            reduce(&i, w, h, d, ow, &mut out, |v| intensity_index_frame(v, ib));
            out
        });
        Frame { step: self.step_no.saturating_sub(1) as usize, field, intensity }
    }
}

/// Block means (clipped at the right and bottom edges) of a plane, each converted to a palette index.
fn reduce(src: &[f32], w: usize, h: usize, d: usize, ow: usize, out: &mut [u8], index: impl Fn(f32) -> u8 + Sync) {
    out.par_chunks_mut(ow).enumerate().for_each(|(oy, row)| {
        for (ox, o) in row.iter_mut().enumerate() {
            let v = if d == 1 {
                src[oy * w + ox]
            } else {
                let (y0, y1) = (oy * d, (oy * d + d).min(h));
                let (x0, x1) = (ox * d, (ox * d + d).min(w));
                let mut s = 0.0f32;
                for cy in y0..y1 {
                    for cx in x0..x1 {
                        s += src[cy * w + cx];
                    }
                }
                s / ((y1 - y0) * (x1 - x0)) as f32
            };
            *o = index(v);
        }
    });
}
