use crate::model::{ElementSpec, Project, PulseShape, SourceMode};
use crate::pcg32::{stable_hash, Pcg32};

/// Length of the fade when a source detaches, in steps.
pub const DETACH_RAMP: f64 = 30.0;
const EDGE_WIDTH: f64 = 0.35;

#[derive(Clone, Debug)]
pub struct Emitter {
    pub x: usize,
    pub y: usize,
    /// Frequency level 0..255.
    pub level: f64,
    /// 0..1
    pub amplitude: f64,
    pub phase_deg: f64,
    pub mode: SourceMode,
    pub pulse_shape: PulseShape,
    /// Burst length in carrier cycles.
    pub pulse_width: f64,
    pub off_width: f64,
    pub detach_after: i32,
    pub seed: u32,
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
            detach_after: -1,
            seed: 1,
        }
    }

    /// Angular frequency in radians per step.
    pub fn omega(&self, freq_scale: f64) -> f64 {
        self.level / 255.0 * 0.5 * freq_scale
    }

    /// Pulse envelope at `cycles` carrier cycles since the start.
    pub fn envelope(&self, cycles: f64) -> f64 {
        if self.mode == SourceMode::Continuous {
            return 1.0;
        }
        let on = self.pulse_width.max(1.0);
        let off = self.off_width.max(1.0);
        let period = on + off;
        let pos = cycles.rem_euclid(period);
        match self.pulse_shape {
            PulseShape::Gaussian => {
                let sigma = (on / 6.0).max(1e-6);
                let z = (pos - on / 2.0) / sigma;
                (-0.5 * z * z).exp()
            }
            PulseShape::SmoothedSquare => {
                let mut p = pos;
                if p > on + off / 2.0 {
                    p -= period; // belongs to the next burst's rising edge
                }
                let pi = std::f64::consts::PI;
                let rise = 0.5 + (p / EDGE_WIDTH).atan() / pi;
                let fall = 0.5 + ((on - p) / EDGE_WIDTH).atan() / pi;
                (rise * fall).clamp(0.0, 1.0)
            }
        }
    }

    /// The value this emitter drives at step `t`, or None once it has detached.
    pub fn drive(&self, t: f64, freq_scale: f64) -> Option<f64> {
        let mut fade = 1.0;
        if self.detach_after >= 0 {
            let past = t - self.detach_after as f64;
            if past > 0.0 {
                fade = 1.0 - past / DETACH_RAMP;
                if fade <= 0.0 {
                    return None;
                }
            }
        }
        let w = self.omega(freq_scale);
        let carrier = (self.phase_deg.to_radians() + w * t).sin();
        let cycles = t * w / (2.0 * std::f64::consts::PI);
        Some(carrier * self.amplitude * self.envelope(cycles) * fade)
    }
}

/// Emitters of all enabled sources of a project, in source order, element by element.
pub fn emitters_from_project(p: &Project) -> Vec<Emitter> {
    let mut out = Vec::new();
    if !p.scene.object_sources {
        return out;
    }
    for s in p.sources.iter().filter(|s| s.enabled) {
        let mut rng = Pcg32::new(p.seed as u32 as u64, (stable_hash(&s.name) ^ 0x47415053) as u64);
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
        pulse_width: s.pulse_width,
        off_width: e.off_width,
        detach_after: s.detach_after,
        seed,
    }
}
