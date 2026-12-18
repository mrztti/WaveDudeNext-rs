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

/// A directional beam: a line of phased emitters with a Gaussian profile. A Rust addition (not in the C# program).
#[derive(Clone, Debug, PartialEq)]
pub struct Laser {
    /// Beam direction in degrees, clockwise on the screen from pointing right.
    pub angle: f64,
    /// Waist diameter of the Gaussian profile, in cells.
    pub width: f64,
    /// Distance to the focus in cells (0 = collimated).
    pub focus: f64,
    /// Emit forwards only (a second row a quarter wave ahead cancels the backward wave).
    pub one_way: bool,
    /// Multiplies the source amplitude; above 1 drives nonlinear materials harder than amplitude 100 % can.
    pub power: f64,
}

impl Default for Laser {
    fn default() -> Self {
        Laser { angle: 0.0, width: 48.0, focus: 0.0, one_way: true, power: 1.0 }
    }
}

impl Laser {
    pub fn normalize(&mut self) {
        self.angle = part::normalize_angle(self.angle);
        self.width = self.width.clamp(1.0, 2000.0);
        self.focus = self.focus.clamp(0.0, 100000.0);
        self.power = self.power.clamp(0.0, 100.0);
    }

    /// Unit vector of the beam on the canvas.
    pub fn direction(&self) -> (f64, f64) {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        (cos, sin)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub name: String,
    /// Group id (0 = none): members of a group move and duplicate together.
    pub group: i32,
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
    /// Steps during which the source is on, as `from-to` ranges (`0-3000,4000-`); empty means always. A Rust addition.
    pub schedule: String,
    pub array: SourceArray,
    /// Present for a laser; the source array is then unused.
    pub laser: Option<Laser>,
}

impl Source {
    pub fn new(name: &str, x: i32, y: i32) -> Source {
        Source {
            name: name.to_string(),
            group: 0,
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
            schedule: String::new(),
            array: SourceArray::default(),
            laser: None,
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
        if let Some(l) = &mut self.laser {
            l.normalize();
        }
    }

    pub fn to_xml(&self) -> Node {
        let d = Source::new("", 0, 0);
        let mut n = Node::new("Source");
        n.set("Name", self.name.clone());
        put_b(&mut n, "Enabled", self.enabled, true);
        put_i(&mut n, "Group", self.group, 0);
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
        if !self.schedule.is_empty() {
            n.set("Schedule", self.schedule.clone());
        }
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
        if let Some(l) = &self.laser {
            let dl = Laser::default();
            let mut c = Node::new("Laser");
            put_f(&mut c, "Angle", l.angle, dl.angle);
            put_f(&mut c, "Width", l.width, dl.width);
            put_f(&mut c, "Focus", l.focus, dl.focus);
            put_b(&mut c, "OneWay", l.one_way, dl.one_way);
            put_f(&mut c, "Power", l.power, dl.power);
            n.children.push(c);
        }
        n
    }

    pub fn from_xml(n: &Node) -> Source {
        let mut s = Source::new(&get_s(n, "Name", "Source"), 0, 0);
        s.enabled = get_b(n, "Enabled", true);
        s.group = get_i(n, "Group", 0).max(0);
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
        s.schedule = get_s(n, "Schedule", "");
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
        if let Some(c) = n.child("Laser") {
            let d = Laser::default();
            s.laser = Some(Laser {
                angle: get_f(c, "Angle", d.angle),
                width: get_f(c, "Width", d.width),
                focus: get_f(c, "Focus", d.focus),
                one_way: get_b(c, "OneWay", d.one_way),
                power: get_f(c, "Power", d.power),
            });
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
        let jitter = |rng: &mut Pcg32, amount: f64| -> i32 {
            let n = amount as i32;
            if n <= 0 { 0 } else { rng.next_range(-n, n) }
        };
        let mut index = 0u32;
        for iy in 0..a.size_y {
            for ix in 0..a.size_x {
                let dx = (ix as f64 - (a.size_x - 1) as f64 / 2.0) * a.spacing_x;
                let dy = (iy as f64 - (a.size_y - 1) as f64 / 2.0) * a.spacing_y;
                let x = self.x + (dx * cos + dy * sin).round_ties_even() as i32;
                let y = self.y + (dy * cos - dx * sin).round_ties_even() as i32;
                // the original draws x, y, level, phase, off width in this order, each only when its amount is positive
                let jx = jitter(&mut rng, a.random_position);
                let jy = jitter(&mut rng, a.random_position);
                let jf = jitter(&mut rng, a.random_frequency);
                let jp = jitter(&mut rng, a.random_phase);
                let jo = jitter(&mut rng, a.random_off_width);
                out.push(ElementSpec {
                    x: x + jx,
                    y: y + jy,
                    frequency: (self.frequency + jf as f64).clamp(0.01, 255.0),
                    phase: (self.phase + jp as f64).clamp(-180.0, 180.0),
                    off_width: (self.off_width.floor() + jo as f64).max(1.0),
                    index,
                });
                index += 1;
            }
        }
        out
    }
}

/// Reads a schedule: comma separated `from-to` step ranges, either side of the dash optional. Unreadable ranges are
/// left out.
pub fn parse_schedule(s: &str) -> Vec<(f64, f64)> {
    s.split([',', ';'])
        .filter_map(|r| {
            let (a, b) = r.trim().split_once('-')?;
            let side = |t: &str, open: f64| if t.trim().is_empty() { Some(open) } else { t.trim().parse::<f64>().ok() };
            let (a, b) = (side(a, 0.0)?, side(b, f64::INFINITY)?);
            (b > a).then_some((a, b))
        })
        .collect()
}
