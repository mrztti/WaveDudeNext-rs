//! Object-source emitters, as the original engine drives them (`Emitter.cs`, `WaveSimulator.ApplySources`).

use crate::model::{ElementSpec, Project, PulseShape, SourceMode};
use crate::pcg32::{stable_hash, Pcg32};

/// Steps over which a detached emitter fades out linearly before it stops driving the field.
pub const DETACH_RAMP: f64 = 30.0;
/// Width in cycles of the smoothed square's edges.
const EDGE_WIDTH: f64 = 0.35;
/// Upper bound on the periods the randomised off-width advances at once.
const CYCLE_ADVANCE_GUARD: u32 = 1000;
/// Stream selector XORed onto the name hash so gap seeds differ from the jitter stream.
const GAP_STREAM: u64 = 0x4741_5053;

#[derive(Clone, Debug)]
pub struct Emitter {
    /// Canvas position; emitters outside the canvas are dropped by the engines.
    pub x: usize,
    pub y: usize,
    /// Frequency level 0..255 (`level / 255 × 0.5 × scale` radians per step).
    pub level: f64,
    /// 0..1
    pub amplitude: f64,
    pub phase_deg: f64,
    pub mode: SourceMode,
    pub pulse_shape: PulseShape,
    /// Burst length in cycles (an integer count in the original).
    pub pulse_width: f64,
    /// Gap before each burst in cycles, as rolled at generate time.
    pub off_width: f64,
    /// The source's un-jittered gap: the centre of every per-period redraw.
    pub off_base: f64,
    /// Spread of the per-period redraw; 0 keeps `off_width` for the whole run.
    pub randomize: f64,
    pub detach_after: i32,
    /// Non-zero start of the xorshift32 generator used for the redraws.
    pub seed: u32,
}

/// The runtime state of one pulsed emitter with a randomised off-width.
#[derive(Clone, Copy, Debug)]
pub struct EmitterState {
    pub anchor: f64,
    pub off_width: i32,
    pub rng: u32,
}

pub fn xorshift32(mut x: u32) -> u32 {
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x
}

impl Emitter {
    pub fn continuous(x: usize, y: usize, level: f64, amplitude: f64) -> Emitter {
        Emitter {
            x,
            y,
            level,
            amplitude,
            phase_deg: 0.0,
            mode: SourceMode::Continuous,
            pulse_shape: PulseShape::Gaussian,
            pulse_width: 10.0,
            off_width: 10.0,
            off_base: 10.0,
            randomize: 0.0,
            detach_after: -1,
            seed: 1,
        }
    }

    /// Angular frequency in radians per step, rounded to a float as the original does.
    pub fn omega(&self, freq_scale: f64) -> f64 {
        (self.level / 255.0 * 0.5 * freq_scale) as f32 as f64
    }

    pub fn initial_state(&self) -> EmitterState {
        EmitterState { anchor: 0.0, off_width: self.off_width as i32, rng: self.seed }
    }

    pub fn is_pulsed(&self) -> bool {
        self.mode != SourceMode::Continuous
    }

    /// Envelope (0..1) of a pulsed emitter at `pos` cycles into its off+on period.
    pub fn pulse_envelope(&self, pos: f64, off_width: i32, is_first_cycle: bool) -> f64 {
        let on = self.pulse_width as i32;
        let period = on + off_width;
        if period <= 0 {
            return 1.0;
        }
        let mut on_pos = pos - off_width as f64;
        match self.pulse_shape {
            PulseShape::Gaussian => {
                if on_pos < 0.0 {
                    return 0.0;
                }
                let centre = on as f64 / 2.0;
                let sigma = (on as f64 / 6.0).max(1e-6);
                let z = (on_pos - centre) / sigma;
                (-0.5 * z * z).exp()
            }
            PulseShape::SmoothedSquare => {
                if on_pos < -(off_width as f64) / 2.0 && !is_first_cycle {
                    on_pos += period as f64;
                }
                let pi = std::f64::consts::PI;
                let rise = 0.5 + (on_pos / EDGE_WIDTH).atan() / pi;
                let fall = 0.5 - ((on_pos - on as f64) / EDGE_WIDTH).atan() / pi;
                rise * fall
            }
        }
    }

    /// Position in the current period (cycles), advancing a randomised emitter's state.
    /// Returns (pos, off_width in effect, is_first_cycle).
    pub fn pulse_position(&self, st: &mut EmitterState, cycle_clock: f64) -> (f64, i32, bool) {
        let on = self.pulse_width as i32;
        let amount = self.randomize as i32;
        if amount <= 0 {
            let off = self.off_width as i32;
            let period = on + off;
            if period <= 0 {
                return (0.0, off, true);
            }
            let adjusted = cycle_clock + off as f64;
            let k = (adjusted / period as f64).floor();
            return (adjusted - period as f64 * k, off, k == 0.0);
        }
        let mut off = st.off_width;
        let mut period = on + off;
        if period <= 0 {
            return (0.0, off, true);
        }
        let mut since = cycle_clock - st.anchor;
        let mut guard = 0;
        while since >= period as f64 && guard < CYCLE_ADVANCE_GUARD {
            st.anchor += period as f64;
            since -= period as f64;
            st.rng = xorshift32(st.rng);
            off = (self.off_base as i32 + (st.rng % (2 * amount as u32 + 1)) as i32 - amount).max(1);
            st.off_width = off;
            period = on + off;
            guard += 1;
        }
        if since < 0.0 {
            since = 0.0;
        }
        (since, off, st.anchor == 0.0)
    }

    /// Envelope of a non-randomised emitter at `cycles` carrier cycles since the start.
    pub fn envelope(&self, cycles: f64) -> f64 {
        if !self.is_pulsed() {
            return 1.0;
        }
        let mut st = self.initial_state();
        let (pos, off, first) = self.pulse_position(&mut st, cycles);
        self.pulse_envelope(pos, off, first)
    }

    /// The value this emitter blends into the field at step `t`, or None once it has detached.
    /// Evaluated in double precision and rounded to a float, as the CPU engine does.
    pub fn drive(&self, st: &mut EmitterState, t: f64, freq_scale: f64) -> Option<f32> {
        let mut fade = 1.0f32;
        if self.detach_after >= 0 {
            let since = t - self.detach_after as f64;
            if since >= DETACH_RAMP {
                return None;
            }
            if since > 0.0 {
                fade = (1.0 - since / DETACH_RAMP) as f32;
            }
        }
        let freq = self.omega(freq_scale);
        let mut envelope = 1.0;
        if self.is_pulsed() {
            let cycle_clock = freq * t / (2.0 * std::f64::consts::PI);
            let (pos, off, first) = self.pulse_position(st, cycle_clock);
            envelope = self.pulse_envelope(pos, off, first);
        }
        let phase = self.phase_deg * std::f64::consts::PI / 180.0;
        Some(((phase + freq * t).sin() * self.amplitude * envelope) as f32 * fade)
    }
}

/// Emitters of all enabled sources of a project, in source order, element by element.
pub fn emitters_from_project(p: &Project) -> Vec<Emitter> {
    let mut out = Vec::new();
    if !p.scene.object_sources {
        return out;
    }
    for s in p.sources.iter().filter(|s| s.enabled) {
        let mut rng = Pcg32::new(p.seed as u32 as u64, stable_hash(&s.name) as u64 ^ GAP_STREAM);
        for e in s.elements(p.seed) {
            out.push(from_element(s, &e, &mut rng));
        }
    }
    out
}

fn from_element(s: &crate::model::Source, e: &ElementSpec, rng: &mut Pcg32) -> Emitter {
    let mut seed = rng.next_u32();
    if seed == 0 {
        seed = 1;
    }
    Emitter {
        x: e.x.max(0) as usize,
        y: e.y.max(0) as usize,
        level: e.frequency,
        amplitude: s.amplitude / 100.0,
        phase_deg: e.phase,
        mode: s.mode,
        pulse_shape: s.pulse_shape,
        pulse_width: s.pulse_width.floor(),
        off_width: e.off_width,
        off_base: s.off_width.floor(),
        randomize: s.array.random_off_width.floor(),
        detach_after: s.detach_after,
        seed,
    }
}
