use super::*;
use crate::named_enum;
use crate::pcg32::{stable_hash, Pcg32};

named_enum!(SourceMode { Continuous, Pulsed });
named_enum!(PulseShape { Gaussian, SmoothedSquare });

/// One emitter generated from a source: a position and its drive parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct ElementSpec {
    pub x: i32,
    pub y: i32,
    pub frequency: f64,
    pub phase: f64,
    pub off_width: f64,
    pub index: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SourceArray {
    pub size_x: i32,
    pub size_y: i32,
    pub spacing_x: f64,
    pub spacing_y: f64,
    pub angle: f64,
    pub random_frequency: f64,
    pub random_phase: f64,
    pub random_off_width: f64,
    pub random_position: f64,
}

impl Default for SourceArray {
    fn default() -> Self {
        SourceArray {
            size_x: 1,
            size_y: 1,
            spacing_x: 10.0,
            spacing_y: 10.0,
            angle: 0.0,
            random_frequency: 0.0,
            random_phase: 0.0,
            random_off_width: 0.0,
            random_position: 0.0,
        }
    }
}

impl SourceArray {
    pub fn is_single(&self) -> bool {
        self.size_x == 1
            && self.size_y == 1
            && self.random_frequency == 0.0
            && self.random_phase == 0.0
            && self.random_off_width == 0.0
            && self.random_position == 0.0
    }
    pub fn normalize(&mut self) {
        self.size_x = self.size_x.clamp(1, 1000);
        self.size_y = self.size_y.clamp(1, 1000);
        self.spacing_x = self.spacing_x.clamp(0.0, 10000.0);
        self.spacing_y = self.spacing_y.clamp(0.0, 10000.0);
        self.angle = part::normalize_angle(self.angle);
        self.random_frequency = self.random_frequency.clamp(0.0, 255.0);
        self.random_phase = self.random_phase.clamp(0.0, 180.0);
        self.random_off_width = self.random_off_width.clamp(0.0, 10000.0);
        self.random_position = self.random_position.clamp(0.0, 10000.0);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub name: String,
    pub enabled: bool,
    pub x: i32,
    pub y: i32,
    pub frequency: f64,
    pub amplitude: f64,
    pub phase: f64,
    pub mode: SourceMode,
    pub pulse_shape: PulseShape,
    pub pulse_width: f64,
    pub off_width: f64,
    pub detach_after: i32,
    pub array: SourceArray,
}

impl Source {
    pub fn new(name: &str, x: i32, y: i32) -> Source {
        Source {
            name: name.to_string(),
            enabled: true,
            x,
            y,
            frequency: 100.0,
            amplitude: 100.0,
            phase: 0.0,
            mode: SourceMode::Continuous,
            pulse_shape: PulseShape::Gaussian,
            pulse_width: 10.0,
            off_width: 10.0,
            detach_after: -1,
            array: SourceArray::default(),
        }
    }

    pub fn normalize(&mut self) {
        self.x = self.x.max(0);
        self.y = self.y.max(0);
        self.frequency = self.frequency.clamp(0.01, 255.0);
        self.amplitude = self.amplitude.clamp(0.0, 100.0);
        self.phase = self.phase.clamp(-180.0, 180.0);
        self.pulse_width = self.pulse_width.max(1.0);
        self.off_width = self.off_width.max(1.0);
        self.detach_after = self.detach_after.max(-1);
        self.array.normalize();
    }

    pub fn to_xml(&self) -> Node {
        let d = Source::new("", 0, 0);
        let mut n = Node::new("Source");
        n.set("Name", self.name.clone());
        put_b(&mut n, "Enabled", self.enabled, true);
        n.set("X", self.x.to_string());
        n.set("Y", self.y.to_string());
        put_f(&mut n, "Frequency", self.frequency, d.frequency);
        put_f(&mut n, "Amplitude", self.amplitude, d.amplitude);
        put_f(&mut n, "Phase", self.phase, d.phase);
        if self.mode != d.mode {
            n.set("Mode", self.mode.name());
        }
        if self.pulse_shape != d.pulse_shape {
            n.set("PulseShape", self.pulse_shape.name());
        }
        put_f(&mut n, "PulseWidth", self.pulse_width, d.pulse_width);
        put_f(&mut n, "OffWidth", self.off_width, d.off_width);
        put_i(&mut n, "DetachAfter", self.detach_after, d.detach_after);
        let a = &self.array;
        let da = SourceArray::default();
        if *a != da {
            let mut c = Node::new("Array");
            put_i(&mut c, "SizeX", a.size_x, da.size_x);
            put_i(&mut c, "SizeY", a.size_y, da.size_y);
            put_f(&mut c, "SpacingX", a.spacing_x, da.spacing_x);
            put_f(&mut c, "SpacingY", a.spacing_y, da.spacing_y);
            put_f(&mut c, "Angle", a.angle, 0.0);
            put_f(&mut c, "RandomFrequency", a.random_frequency, 0.0);
            put_f(&mut c, "RandomPhase", a.random_phase, 0.0);
            put_f(&mut c, "RandomOffWidth", a.random_off_width, 0.0);
            put_f(&mut c, "RandomPosition", a.random_position, 0.0);
            n.children.push(c);
        }
        n
    }

    pub fn from_xml(n: &Node) -> Source {
        let mut s = Source::new(&get_s(n, "Name", "Source"), 0, 0);
        s.enabled = get_b(n, "Enabled", true);
        s.x = get_i(n, "X", 0);
        s.y = get_i(n, "Y", 0);
        s.frequency = get_f(n, "Frequency", s.frequency);
        s.amplitude = get_f(n, "Amplitude", s.amplitude);
        s.phase = get_f(n, "Phase", s.phase);
        s.mode = n.attr("Mode").and_then(SourceMode::parse).unwrap_or(s.mode);
        s.pulse_shape = n.attr("PulseShape").and_then(PulseShape::parse).unwrap_or(s.pulse_shape);
        s.pulse_width = get_f(n, "PulseWidth", s.pulse_width);
        s.off_width = get_f(n, "OffWidth", s.off_width);
        s.detach_after = get_i(n, "DetachAfter", s.detach_after);
        if let Some(a) = n.child("Array") {
            let d = SourceArray::default();
            s.array = SourceArray {
                size_x: get_i(a, "SizeX", d.size_x),
                size_y: get_i(a, "SizeY", d.size_y),
                spacing_x: get_f(a, "SpacingX", d.spacing_x),
                spacing_y: get_f(a, "SpacingY", d.spacing_y),
                angle: get_f(a, "Angle", 0.0),
                random_frequency: get_f(a, "RandomFrequency", 0.0),
                random_phase: get_f(a, "RandomPhase", 0.0),
                random_off_width: get_f(a, "RandomOffWidth", 0.0),
                random_position: get_f(a, "RandomPosition", 0.0),
            };
        }
        s.normalize();
        s
    }

    /// The emitters this source stands for. Randomness comes from the project seed and
    /// the source's name, so the same project always gives the same emitters.
    pub fn elements(&self, project_seed: i32) -> Vec<ElementSpec> {
        let a = &self.array;
        let mut rng = Pcg32::new(project_seed as u32 as u64, stable_hash(&self.name) as u64);
        let (sin, cos) = a.angle.to_radians().sin_cos();
        let mut out = Vec::with_capacity((a.size_x * a.size_y) as usize);
        let rp = a.random_position.round() as i32;
        let mut index = 0u32;
        for iy in 0..a.size_y {
            for ix in 0..a.size_x {
                let dx = (ix as f64 - (a.size_x - 1) as f64 / 2.0) * a.spacing_x;
                let dy = (iy as f64 - (a.size_y - 1) as f64 / 2.0) * a.spacing_y;
                let mut x = self.x + (dx * cos + dy * sin).round() as i32;
                let mut y = self.y + (dy * cos - dx * sin).round() as i32;
                if rp > 0 {
                    x += rng.next_range(-rp, rp);
                    y += rng.next_range(-rp, rp);
                }
                let mut f = self.frequency;
                if a.random_frequency > 0.0 {
                    f += (rng.next_f64() * 2.0 - 1.0) * a.random_frequency;
                }
                let mut ph = self.phase;
                if a.random_phase > 0.0 {
                    ph += (rng.next_f64() * 2.0 - 1.0) * a.random_phase;
                }
                let mut ow = self.off_width;
                if a.random_off_width > 0.0 {
                    ow += rng.next_f64() * a.random_off_width;
                }
                out.push(ElementSpec {
                    x: x.max(0),
                    y: y.max(0),
                    frequency: f.clamp(0.01, 255.0),
                    phase: ph,
                    off_width: ow.max(1.0),
                    index,
                });
                index += 1;
            }
        }
        out
    }
}
