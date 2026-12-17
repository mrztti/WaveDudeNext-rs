//! Probes: sampling pixels of a running simulation into series and profiles.

use crate::engine::{ProbeSamples, WaveSimulator};
use crate::model::{Detector, Measurement, Probe, ProbeKind, ProbeLayer};
use crate::pcg32::{stable_hash, Pcg32};

/// Pixels along a line (Bresenham), in order from A to B, dropping those outside the canvas.
pub fn line_pixels(ax: i32, ay: i32, bx: i32, by: i32, width: i32, height: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let (mut x, mut y) = (ax, ay);
    let dx = (bx - ax).abs();
    let dy = -(by - ay).abs();
    let sx = if ax < bx { 1 } else { -1 };
    let sy = if ay < by { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        if x >= 0 && y >= 0 && x < width && y < height {
            out.push((x, y));
        }
        if x == bx && y == by {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
    out
}

/// A unit-rate Poisson process walked along a cumulative expectation: the count at a
/// position is Poisson-distributed, counts never fall, and asking once at the end gives
/// what asking frame by frame gives.
#[derive(Clone, Debug)]
pub struct PoissonProcess {
    rng: Pcg32,
    next: f64,
    count: u64,
}

const NORMAL_JUMP: f64 = 100_000.0;

impl PoissonProcess {
    pub fn new(seed: u32, stream: u64) -> Self {
        let mut rng = Pcg32::new(seed as u64, stream);
        let next = Self::gap(&mut rng);
        PoissonProcess { rng, next, count: 0 }
    }
    fn gap(rng: &mut Pcg32) -> f64 {
        -(1.0 - rng.next_f64()).ln()
    }
    /// Number of events with cumulative position up to `expected`.
    pub fn count_at(&mut self, expected: f64) -> u64 {
        if !(expected > 0.0) {
            return self.count;
        }
        if expected - self.next > NORMAL_JUMP {
            // far ahead: a normal approximation of the number of events in the stretch
            let span = expected - self.next;
            let (u1, u2) = (1.0 - self.rng.next_f64(), self.rng.next_f64());
            let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
            let n = (span + z * span.sqrt()).round().max(0.0);
            self.count += n as u64 + 1;
            self.next = expected + Self::gap(&mut self.rng);
            return self.count;
        }
        while self.next <= expected {
            self.count += 1;
            self.next += Self::gap(&mut self.rng);
        }
        self.count
    }
}

#[derive(Clone, Debug)]
pub struct ProbeTrace {
    pub name: String,
    pub kind: ProbeKind,
    pub detector: Detector,
    pub layer: ProbeLayer,
    pub measurement: Measurement,
    pub shows_profile: bool,
    /// Per step (point probes, counting detectors).
    pub series: Vec<f32>,
    /// Per frame, one value per pixel of the line (line probes, imaging detectors).
    pub profiles: Vec<Vec<f32>>,
    pub pixels: Vec<(i32, i32)>,
}

struct State {
    spec: Probe,
    offset: usize,
    pixels: Vec<(i32, i32)>,
    integ: Vec<f64>,
    processes: Vec<PoissonProcess>,
    line_process: Option<PoissonProcess>,
    last_count: u64,
    trace: ProbeTrace,
}

pub struct ProbeCollector {
    states: Vec<State>,
    every: u64,
    total: usize,
}

impl ProbeCollector {
    pub fn new(probes: &[Probe], width: usize, height: usize, steps: usize, every: usize, seed: i32) -> ProbeCollector {
        let mut states = Vec::new();
        let mut next_offset = 0usize;
        for p in probes.iter().filter(|p| p.active) {
            let pixels = match p.kind {
                ProbeKind::Point => {
                    if p.ax >= 0 && p.ay >= 0 && (p.ax as usize) < width && (p.ay as usize) < height {
                        vec![(p.ax, p.ay)]
                    } else {
                        Vec::new()
                    }
                }
                ProbeKind::Line => line_pixels(p.ax, p.ay, p.bx, p.by, width as i32, height as i32),
            };
            let nh = stable_hash(&p.name);
            let processes = if p.detector == Detector::Imaging {
                (0..pixels.len()).map(|i| PoissonProcess::new(seed as u32, ((nh as u64) << 24) ^ i as u64)).collect()
            } else {
                Vec::new()
            };
            let line_process = (p.detector == Detector::Counting).then(|| PoissonProcess::new(seed as u32, (nh as u64) << 24));
            let trace = ProbeTrace {
                name: p.name.clone(),
                kind: p.kind,
                detector: p.detector,
                layer: p.layer,
                measurement: p.measurement,
                shows_profile: p.shows_profile(),
                series: Vec::with_capacity(steps),
                profiles: Vec::new(),
                pixels: pixels.clone(),
            };
            let offset = next_offset;
            next_offset += pixels.len();
            states.push(State { spec: p.clone(), offset, integ: vec![0.0; pixels.len()], pixels, processes, line_process, last_count: 0, trace });
        }
        ProbeCollector { states, every: every.max(1) as u64, total: next_offset }
    }

    /// Every probe pixel in order, probe after probe: the pixels an engine is asked to record.
    pub fn pixels(&self) -> Vec<(i32, i32)> {
        self.states.iter().flat_map(|s| s.pixels.iter().copied()).collect()
    }

    /// Feeds the values an engine recorded, starting at step `first_step`.
    pub fn feed(&mut self, first_step: u64, s: &ProbeSamples) {
        debug_assert_eq!(s.pixels, self.total);
        for k in 0..s.steps {
            let r = k * s.pixels..(k + 1) * s.pixels;
            let inten: &[f32] = if s.intensity.is_empty() { &[] } else { &s.intensity[r.clone()] };
            self.step_values(first_step + k as u64, &s.field[r], inten);
        }
    }

    /// Called after step number `step` (0-based) has been made, reading the simulator directly.
    pub fn sample(&mut self, sim: &WaveSimulator, step: u64) {
        let px = self.pixels();
        let field: Vec<f32> = px.iter().map(|&(x, y)| sim.field_at(x, y)).collect();
        let inten: Vec<f32> = px.iter().map(|&(x, y)| sim.intensity_at(x, y)).collect();
        self.step_values(step, &field, &inten);
    }

    fn step_values(&mut self, step: u64, field: &[f32], inten: &[f32]) {
        let frame = step % self.every == 0;
        for s in &mut self.states {
            let at = |v: &[f32], i: usize| v.get(s.offset + i).copied().unwrap_or(0.0);
            let p = &s.spec;
            let integrated = p.measurement == Measurement::IntegratedValue;
            let counting = p.detector != Detector::Standard;
            if integrated && step >= p.start_after as u64 {
                for i in 0..s.pixels.len() {
                    s.integ[i] += at(inten, i) as f64;
                }
            }
            match (p.kind, p.detector) {
                (_, Detector::Counting) => {
                    let total: f64 = s.integ.iter().sum::<f64>() * p.sensitivity;
                    let c = s.line_process.as_mut().map(|pr| pr.count_at(total)).unwrap_or(0);
                    s.trace.series.push((c - s.last_count) as f32);
                    s.last_count = c;
                }
                (ProbeKind::Point, _) => {
                    let v = match s.pixels.first() {
                        None => 0.0,
                        Some(_) => {
                            if integrated {
                                s.integ[0] as f32
                            } else if p.measurement == Measurement::Value || p.layer == ProbeLayer::Intensity {
                                at(inten, 0)
                            } else {
                                at(field, 0)
                            }
                        }
                    };
                    s.trace.series.push(v);
                }
                (ProbeKind::Line, Detector::Imaging) => {
                    if frame {
                        let b = p.bin_size.max(1) as usize;
                        let counts: Vec<f64> = s
                            .processes
                            .iter_mut()
                            .zip(&s.integ)
                            .map(|(pr, &i)| pr.count_at(i * p.sensitivity) as f64)
                            .collect();
                        let mut prof = vec![0.0f32; counts.len()];
                        for (bi, chunk) in counts.chunks(b).enumerate() {
                            let sum: f64 = chunk.iter().sum();
                            for k in 0..chunk.len() {
                                prof[bi * b + k] = sum as f32;
                            }
                        }
                        s.trace.profiles.push(prof);
                    }
                }
                (ProbeKind::Line, _) => {
                    if frame {
                        let prof: Vec<f32> = s
                            .pixels
                            .iter()
                            .enumerate()
                            .map(|(i, _)| if integrated { s.integ[i] as f32 } else if p.layer == ProbeLayer::Field { at(field, i) } else { at(inten, i) })
                            .collect();
                        s.trace.profiles.push(prof);
                    }
                }
            }
            let _ = counting;
        }
    }

    pub fn traces(&self) -> Vec<ProbeTrace> {
        self.states.iter().map(|s| s.trace.clone()).collect()
    }
    pub fn into_traces(self) -> Vec<ProbeTrace> {
        self.states.into_iter().map(|s| s.trace).collect()
    }
}
