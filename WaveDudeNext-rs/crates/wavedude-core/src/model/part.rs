//! Optical parts. The 21 kinds of the C# program share one data-driven struct:
//! a kind owns a table of parameter definitions (name, type, default, range) from which
//! XML I/O, clamping and the property forms of the UI are all derived.

use crate::model::put_i;
use crate::xml::Node;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartKind {
    Lens,
    Polygon,
    Rectangle,
    Ellipse,
    Triangle,
    Outline,
    Fiber,
    BraggReflector,
    GrinLens,
    XorGate,
    AndGate,
    OrGate,
    ZonePlate,
    Diffuser,
    InterferenceFilter,
    SimpleGrating,
    FacettedGrating,
    MetaLens,
    MetaPrism,
    MetaAxicon,
    FresnelLens,
    Absorber,
    KerrRing,
}

pub const ALL_KINDS: [PartKind; 21] = [
    PartKind::Lens,
    PartKind::Polygon,
    PartKind::Rectangle,
    PartKind::Ellipse,
    PartKind::Triangle,
    PartKind::Outline,
    PartKind::Fiber,
    PartKind::BraggReflector,
    PartKind::GrinLens,
    PartKind::XorGate,
    PartKind::AndGate,
    PartKind::OrGate,
    PartKind::ZonePlate,
    PartKind::Diffuser,
    PartKind::InterferenceFilter,
    PartKind::SimpleGrating,
    PartKind::FacettedGrating,
    PartKind::MetaLens,
    PartKind::MetaPrism,
    PartKind::MetaAxicon,
    PartKind::FresnelLens,
];

/// Kinds added by the Rust port, not part of the C# program.
pub const EXTRA_KINDS: [PartKind; 2] = [PartKind::Absorber, PartKind::KerrRing];

impl PartKind {
    /// XML element name (also the C# class name without "Part").
    pub fn element(self) -> &'static str {
        use PartKind::*;
        match self {
            Lens => "Lens",
            Polygon => "Polygon",
            Rectangle => "Rectangle",
            Ellipse => "Ellipse",
            Triangle => "Triangle",
            Outline => "Outline",
            Fiber => "Fiber",
            BraggReflector => "BraggReflector",
            GrinLens => "GrinLens",
            XorGate => "XorGate",
            AndGate => "AndGate",
            OrGate => "OrGate",
            ZonePlate => "ZonePlate",
            Diffuser => "Diffuser",
            InterferenceFilter => "InterferenceFilter",
            SimpleGrating => "SimpleGrating",
            FacettedGrating => "FacettedGrating",
            MetaLens => "MetaLens",
            MetaPrism => "MetaPrism",
            MetaAxicon => "MetaAxicon",
            FresnelLens => "FresnelLens",
            Absorber => "Absorber",
            KerrRing => "KerrRing",
        }
    }
    /// Stem of a new part's name ("Rectangle" gives "Rectangle 1").
    pub fn stem(self) -> &'static str {
        use PartKind::*;
        match self {
            BraggReflector => "Bragg reflector",
            GrinLens => "GRIN lens",
            XorGate => "XOR gate",
            AndGate => "AND gate",
            OrGate => "OR gate",
            ZonePlate => "Zone plate",
            InterferenceFilter => "Interference filter",
            SimpleGrating => "Simple grating",
            FacettedGrating => "Facetted grating",
            MetaLens => "Meta lens",
            MetaPrism => "Meta prism",
            MetaAxicon => "Meta axicon",
            FresnelLens => "Fresnel lens",
            KerrRing => "Kerr ring",
            k => k.element(),
        }
    }
    pub fn from_element(s: &str) -> Option<PartKind> {
        ALL_KINDS.iter().chain(&EXTRA_KINDS).copied().find(|k| k.element() == s)
    }
    pub fn is_gate(self) -> bool {
        matches!(self, PartKind::XorGate | PartKind::AndGate | PartKind::OrGate)
    }
    pub fn spec(self) -> &'static [ParamDef] {
        &specs()[self as usize]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ParamType {
    Int,
    Float,
    Bool,
    Enum(&'static [&'static str]),
}

#[derive(Clone, Debug)]
pub struct ParamDef {
    pub name: &'static str,
    pub ty: ParamType,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    pub category: &'static str,
}

fn f(name: &'static str, default: f64, min: f64, max: f64) -> ParamDef {
    ParamDef { name, ty: ParamType::Float, default, min, max, category: "Shape" }
}
fn i(name: &'static str, default: f64, min: f64, max: f64) -> ParamDef {
    ParamDef { name, ty: ParamType::Int, default, min, max, category: "Shape" }
}
fn b(name: &'static str, default: bool) -> ParamDef {
    ParamDef { name, ty: ParamType::Bool, default: default as i32 as f64, min: 0.0, max: 1.0, category: "Shape" }
}
fn e(name: &'static str, names: &'static [&'static str], default: usize) -> ParamDef {
    ParamDef { name, ty: ParamType::Enum(names), default: default as f64, min: 0.0, max: (names.len() - 1) as f64, category: "Shape" }
}
fn cat(mut d: ParamDef, c: &'static str) -> ParamDef {
    d.category = c;
    d
}

pub const MAX_COATING: f64 = 50.0;
pub const MAX_ABSORPTION: f64 = 255.0;
pub const MIN_INDEX: f64 = 1.0;
pub const MAX_INDEX: f64 = 2.55;
const DIM: f64 = 16384.0;

fn coating() -> Vec<ParamDef> {
    vec![
        cat(i("Coating", 0.0, 0.0, MAX_COATING), "Coating"),
        cat(e("CoatingProfile", &["Layer", "Graded"], 0), "Coating"),
        cat(b("FrontCoated", true), "Coating"),
        cat(b("BackCoated", true), "Coating"),
        cat(b("SidesCoated", true), "Coating"),
    ]
}

fn material() -> Vec<ParamDef> {
    vec![
        cat(b("Mirror", false), "Material"),
        cat(f("RefractiveIndex", 1.5, MIN_INDEX, MAX_INDEX), "Material"),
        cat(i("Absorption", 0.0, 0.0, MAX_ABSORPTION), "Material"),
        cat(i("AbsorptionRamp", 40.0, 1.0, 400.0), "Material"),
    ]
}

fn specs() -> &'static Vec<Vec<ParamDef>> {
    static S: OnceLock<Vec<Vec<ParamDef>>> = OnceLock::new();
    S.get_or_init(|| {
        use PartKind::*;
        ALL_KINDS
            .iter()
            .chain(&EXTRA_KINDS)
            .map(|&k| {
                let mut v: Vec<ParamDef> = Vec::new();
                match k {
                    Lens => {
                        v.push(f("Diameter", 200.0, 1.0, DIM));
                        v.push(f("R1", 300.0, -100000.0, 100000.0));
                        v.push(f("R2", -300.0, -100000.0, 100000.0));
                        v.push(f("Thickness", 40.0, 0.0, DIM));
                        v.extend(material());
                        v.extend(coating());
                    }
                    FresnelLens => {
                        v.push(f("Diameter", 500.0, 1.0, DIM));
                        v.push(f("R1", 1500.0, -100000.0, 100000.0));
                        v.push(f("R2", -1500.0, -100000.0, 100000.0));
                        v.push(f("Thickness", 20.0, 0.0, DIM));
                        v.push(i("Zones", 4.0, 1.0, 100.0));
                        v.push(e("Division", &["EqualWidth", "EqualDepth"], 0));
                        v.extend(material());
                        v.extend(coating());
                    }
                    Polygon => {
                        v.push(i("Sides", 6.0, 3.0, 64.0));
                        v.push(f("Side", 60.0, 1.0, DIM));
                        v.extend(material());
                        v.extend(coating());
                    }
                    Rectangle | Ellipse => {
                        v.push(f("Length", 60.0, 1.0, DIM));
                        v.push(f("Width", 60.0, 1.0, DIM));
                        v.push(b("Linked", false));
                        v.extend(material());
                        v.extend(coating());
                    }
                    Triangle => {
                        v.push(f("Base", 60.0, 1.0, DIM));
                        v.push(e("Type", &["Equilateral", "Isosceles", "Scalene"], 0));
                        v.push(f("AngleA", 60.0, 1.0, 178.0));
                        v.push(f("AngleB", 60.0, 1.0, 178.0));
                        v.extend(material());
                        v.extend(coating());
                    }
                    Outline => {
                        v.extend(material());
                        v.extend(coating());
                    }
                    Fiber => {
                        v.push(f("CoreIndex", 1.5, MIN_INDEX, MAX_INDEX));
                        v.push(f("CoreDiameter", 20.0, 1.0, DIM));
                        v.push(f("CladdingIndex", 1.45, MIN_INDEX, MAX_INDEX));
                        v.push(f("CladdingThickness", 10.0, 0.0, DIM));
                        v.push(i("Absorption", 0.0, 0.0, MAX_ABSORPTION));
                        v.push(i("AbsorptionRamp", 10.0, 1.0, 400.0));
                        v.push(e("Ends", &["Flat", "Round"], 0));
                        v.extend(coating());
                    }
                    BraggReflector => {
                        v.push(i("Pairs", 10.0, 1.0, 1000.0));
                        v.push(f("Thickness1", 10.0, 1.0, DIM));
                        v.push(f("Thickness2", 10.0, 1.0, DIM));
                        v.push(f("Index1", 1.5, MIN_INDEX, MAX_INDEX));
                        v.push(f("Index2", 2.0, MIN_INDEX, MAX_INDEX));
                        v.push(f("Width", 200.0, 1.0, DIM));
                    }
                    GrinLens => {
                        v.push(f("Length", 100.0, 1.0, DIM));
                        v.push(f("Diameter", 100.0, 1.0, DIM));
                        v.push(f("CentreIndex", 1.8, MIN_INDEX, MAX_INDEX));
                        v.push(f("EdgeIndex", 1.5, MIN_INDEX, MAX_INDEX));
                        v.extend(coating());
                    }
                    XorGate | AndGate | OrGate => {
                        v.push(f("DesignFrequency", 50.0, 0.01, 255.0));
                        v.push(i("Coating", 6.0, 0.0, MAX_COATING));
                        v.push(f("CoreIndex", 2.55, MIN_INDEX, MAX_INDEX));
                        v.push(f("CladdingIndex", 1.45, MIN_INDEX, MAX_INDEX));
                        v.push(f("PortSpacing", 2.0, 0.5, 20.0));
                        v.push(b("InputCoated", true));
                        v.push(b("OutputCoated", true));
                    }
                    ZonePlate => {
                        v.push(f("Diameter", 800.0, 1.0, DIM));
                        v.push(f("Thickness", 32.0, 1.0, DIM));
                        v.push(f("DesignFrequency", 50.0, 0.01, 255.0));
                        v.push(f("FocalLength", 600.0, 1.0, 100000.0));
                        v.push(b("Inverse", false));
                        v.push(b("Mount", false));
                        v.push(f("MountWidth", 200.0, 1.0, DIM));
                        v.push(cat(i("Coating", 0.0, 0.0, MAX_COATING), "Coating"));
                    }
                    Diffuser => {
                        v.push(f("Length", 50.0, 1.0, DIM));
                        v.push(f("Width", 500.0, 1.0, DIM));
                        v.push(f("CenterWavelength", 16.0, 2.0, 1000.0));
                        v.push(f("Amplitude", 1.0, 0.0, 100.0));
                        v.push(f("Sigma", 6.0, 0.5, 200.0));
                        v.extend(material());
                        v.extend(coating());
                    }
                    InterferenceFilter => {
                        v.push(f("Length", 50.0, 1.0, DIM));
                        v.push(f("Width", 500.0, 1.0, DIM));
                        v.push(f("RefractiveIndex", 1.5, MIN_INDEX, MAX_INDEX));
                        v.extend(coating());
                    }
                    SimpleGrating => {
                        v.push(i("Columns", 1.0, 1.0, 1000.0));
                        v.push(i("Rows", 31.0, 1.0, 5000.0));
                        v.push(f("ColumnSpacing", 16.0, 1.0, DIM));
                        v.push(f("RowSpacing", 16.0, 1.0, DIM));
                        v.push(f("Diameter", 2.0, 1.0, DIM));
                        v.push(b("Mirror", true));
                        v.push(f("RefractiveIndex", 1.5, MIN_INDEX, MAX_INDEX));
                    }
                    FacettedGrating => {
                        v.push(f("Length", 50.0, 1.0, DIM));
                        v.push(f("Width", 500.0, 1.0, DIM));
                        v.push(f("Pitch", 32.0, 2.0, DIM));
                        v.push(f("Amplitude", 4.0, 0.0, 1000.0));
                        v.push(e("Pattern", &["Sawtooth", "SquareWave", "Sinusoidal"], 0));
                        v.push(b("Mirror", true));
                        v.push(f("RefractiveIndex", 1.5, MIN_INDEX, MAX_INDEX));
                        v.extend(coating());
                    }
                    MetaLens | MetaPrism | MetaAxicon => {
                        v.push(f("Length", 50.0, 1.0, DIM));
                        v.push(f("Width", 500.0, 1.0, DIM));
                        v.push(f("DesignFrequency", 50.0, 0.01, 255.0));
                        v.push(f("Pitch", 4.0, 1.0, 1000.0));
                        v.push(f("Height", 32.0, 1.0, DIM));
                        v.push(f("PatternIndex", 2.0, MIN_INDEX, MAX_INDEX));
                        v.push(f("RefractiveIndex", 1.5, MIN_INDEX, MAX_INDEX));
                        match k {
                            MetaLens => {
                                v.push(f("FocalLength", 600.0, 1.0, 100000.0));
                                v.push(b("Diverging", false));
                            }
                            MetaPrism => v.push(f("Deflection", 10.0, -60.0, 60.0)),
                            _ => v.push(f("ConeAngle", 10.0, 0.1, 60.0)),
                        }
                        v.extend(coating());
                    }
                    Absorber => {
                        v.push(f("Length", 120.0, 1.0, DIM));
                        v.push(f("Width", 60.0, 1.0, DIM));
                        v.push(cat(i("Strength", 128.0, 0.0, 255.0), "Material"));
                        v.push(cat(f("Ramp", 2.0, 0.5, 6.0), "Material"));
                    }
                    KerrRing => {
                        v.push(f("Radius", 60.0, 5.0, DIM));
                        v.push(f("CoreWidth", 8.0, 1.0, 500.0));
                        v.push(f("CladdingThickness", 6.0, 0.0, 500.0));
                        v.push(f("Gap", 1.0, 0.0, 500.0));
                        v.push(f("BusLength", 260.0, 0.0, DIM));
                        v.push(b("DropBus", true));
                        v.push(cat(f("CoreIndex", 2.0, MIN_INDEX, MAX_INDEX), "Material"));
                        v.push(cat(f("CladdingIndex", 1.45, MIN_INDEX, MAX_INDEX), "Material"));
                        v.push(cat(i("Loss", 0.0, 0.0, 64.0), "Material"));
                        v.push(cat(f("Nonlinearity", 0.05, 0.0, 100.0), "Kerr"));
                        v.push(cat(f("ResponseTime", 0.0, 0.0, 10000.0), "Kerr"));
                        v.push(cat(b("NonlinearBus", false), "Kerr"));
                    }
                }
                v
            })
            .collect()
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct PartPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FiberNode {
    pub x: f64,
    pub y: f64,
    pub in_x: f64,
    pub in_y: f64,
    pub out_x: f64,
    pub out_y: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FilterLayer {
    pub thickness: f64,
    pub index: f64,
}

#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    /// Group id (0 = none): members of a group move and duplicate together.
    pub group: i32,
    pub kind: PartKind,
    pub enabled: bool,
    pub x: i32,
    pub y: i32,
    pub angle: f64,
    pub values: Vec<f64>,
    pub points: Vec<PartPoint>,
    pub nodes: Vec<FiberNode>,
    pub layers: Vec<FilterLayer>,
    /// Seed handed in by the project (diffuser ripples).
    pub seed: i32,
}

pub fn normalize_angle(a: f64) -> f64 {
    if !a.is_finite() {
        return 0.0;
    }
    let mut r = a % 360.0;
    if r > 180.0 {
        r -= 360.0;
    }
    if r <= -180.0 {
        r += 360.0;
    }
    r
}

/// Rounds an index to two decimals and clamps it to [1, 2.55].
pub fn normalize_index(v: f64) -> f64 {
    if !v.is_finite() {
        return 1.0;
    }
    ((v * 100.0).round() / 100.0).clamp(MIN_INDEX, MAX_INDEX)
}

impl Part {
    pub fn new(kind: PartKind, name: &str, x: i32, y: i32) -> Part {
        let mut p = Part {
            name: name.to_string(),
            group: 0,
            kind,
            enabled: true,
            x,
            y,
            angle: 0.0,
            values: kind.spec().iter().map(|d| d.default).collect(),
            points: Vec::new(),
            nodes: Vec::new(),
            layers: Vec::new(),
            seed: 0,
        };
        match kind {
            PartKind::Outline => {
                p.points = vec![
                    PartPoint { x: -40.0, y: -30.0 },
                    PartPoint { x: 40.0, y: -30.0 },
                    PartPoint { x: 0.0, y: 40.0 },
                ];
            }
            PartKind::Fiber => {
                p.nodes = vec![
                    FiberNode { x: -150.0, y: 0.0, in_x: -50.0, in_y: 0.0, out_x: 50.0, out_y: 0.0 },
                    FiberNode { x: 150.0, y: 0.0, in_x: -50.0, in_y: 0.0, out_x: 50.0, out_y: 0.0 },
                ];
            }
            PartKind::InterferenceFilter => {
                p.layers = vec![FilterLayer { thickness: 2.0, index: 1.5 }; 2];
            }
            _ => {}
        }
        p
    }

    fn idx(&self, name: &str) -> Option<usize> {
        self.kind.spec().iter().position(|d| d.name == name)
    }

    /// Turns the part a quarter turn clockwise on the screen about its own position.
    pub fn rotate_90(&mut self) {
        self.angle = normalize_angle(self.angle + 90.0);
    }

    /// Mirrors the part left to right about the vertical line through its position.
    pub fn flip_horizontal(&mut self) {
        self.mirror_local_v();
        self.angle = normalize_angle(180.0 - self.angle);
    }

    /// Mirrors the part top to bottom about the horizontal line through its position.
    pub fn flip_vertical(&mut self) {
        self.mirror_local_v();
        self.angle = normalize_angle(-self.angle);
    }

    /// Mirrors what is not symmetric about the part's own u axis, in the part's own frame. A world mirror is this
    /// followed by a change of angle: `M · R(a) = R(-a) · M` for a mirror in y, and a mirror in x is that turned by 180°.
    fn mirror_local_v(&mut self) {
        match self.kind {
            PartKind::Outline => {
                for p in &mut self.points {
                    p.y = -p.y;
                }
            }
            PartKind::Fiber => {
                for n in &mut self.nodes {
                    n.y = -n.y;
                    n.in_y = -n.in_y;
                    n.out_y = -n.out_y;
                }
            }
            // a scalene triangle's apex leans towards the other end of its base
            PartKind::Triangle => {
                let (a, b) = (self.num("AngleA"), self.num("AngleB"));
                self.set_num("AngleA", b);
                self.set_num("AngleB", a);
            }
            PartKind::MetaPrism => {
                let d = self.num("Deflection");
                self.set_num("Deflection", -d);
            }
            _ => {}
        }
    }

    /// Value of a parameter (0 when the kind has none of that name).
    pub fn num(&self, name: &str) -> f64 {
        self.idx(name).map(|i| self.values[i]).unwrap_or(0.0)
    }
    pub fn flag(&self, name: &str) -> bool {
        self.num(name) != 0.0
    }
    pub fn has(&self, name: &str) -> bool {
        self.idx(name).is_some()
    }
    pub fn set_num(&mut self, name: &str, v: f64) {
        if let Some(i) = self.idx(name) {
            self.values[i] = v;
            self.normalize();
        }
    }

    /// Clamps everything to its range.
    pub fn normalize(&mut self) {
        self.x = self.x.max(0);
        self.y = self.y.max(0);
        self.angle = normalize_angle(self.angle);
        let spec = self.kind.spec();
        for (i, d) in spec.iter().enumerate() {
            let mut v = self.values[i];
            if !v.is_finite() {
                v = d.default;
            }
            v = match d.ty {
                ParamType::Int | ParamType::Enum(_) => v.round().clamp(d.min, d.max),
                ParamType::Bool => (v != 0.0) as i32 as f64,
                ParamType::Float => {
                    if d.min >= MIN_INDEX && d.max <= MAX_INDEX && d.name.contains("Index") {
                        normalize_index(v)
                    } else {
                        v.clamp(d.min, d.max)
                    }
                }
            };
            self.values[i] = v;
        }
        // Linked rectangles/ellipses keep Width = Length.
        if matches!(self.kind, PartKind::Rectangle | PartKind::Ellipse) && self.flag("Linked") {
            let l = self.num("Length");
            let wi = self.idx("Width").unwrap();
            self.values[wi] = l;
        }
        for l in &mut self.layers {
            l.thickness = l.thickness.clamp(0.1, 1000.0);
            l.index = normalize_index(l.index);
        }
    }

    pub fn to_xml(&self) -> Node {
        let mut n = Node::new(self.kind.element());
        n.set("Name", self.name.clone());
        if !self.enabled {
            n.set("Enabled", "false");
        }
        put_i(&mut n, "Group", self.group, 0);
        n.set("X", self.x.to_string());
        n.set("Y", self.y.to_string());
        if self.angle != 0.0 {
            n.set("Angle", fmt_num(self.angle));
        }
        for (i, d) in self.kind.spec().iter().enumerate() {
            let v = self.values[i];
            if (v - d.default).abs() < 1e-12 {
                continue;
            }
            let s = match &d.ty {
                ParamType::Bool => (v != 0.0).to_string(),
                ParamType::Enum(names) => names[v as usize].to_string(),
                ParamType::Int => (v as i64).to_string(),
                ParamType::Float => fmt_num(v),
            };
            n.set(d.name, s);
        }
        for p in &self.points {
            let mut c = Node::new("Point");
            c.set("X", fmt_num(p.x));
            c.set("Y", fmt_num(p.y));
            n.children.push(c);
        }
        for nd in &self.nodes {
            let mut c = Node::new("Node");
            c.set("X", fmt_num(nd.x));
            c.set("Y", fmt_num(nd.y));
            for (k, v) in [("InX", nd.in_x), ("InY", nd.in_y), ("OutX", nd.out_x), ("OutY", nd.out_y)] {
                c.set(k, fmt_num(v));
            }
            n.children.push(c);
        }
        for l in &self.layers {
            let mut c = Node::new("Layer");
            c.set("Thickness", fmt_num(l.thickness));
            c.set("RefractiveIndex", fmt_num(l.index));
            n.children.push(c);
        }
        n
    }

    /// `version` is the file's version; older files get the older defaults for some parts.
    pub fn from_xml(n: &Node, version: i32) -> Option<Part> {
        let kind = PartKind::from_element(&n.name)?;
        let mut p = Part::new(kind, n.attr("Name").unwrap_or(kind.stem()), 0, 0);
        if kind == PartKind::ZonePlate && version < 4 {
            p.set_raw("Thickness", 64.0);
            p.set_raw("Coating", 32.0);
        }
        p.enabled = n.attr("Enabled").map(parse_bool).unwrap_or(true);
        p.group = n.attr("Group").and_then(|s| s.parse::<i32>().ok()).unwrap_or(0).max(0);
        p.x = n.attr("X").and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0).round() as i32;
        p.y = n.attr("Y").and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0).round() as i32;
        p.angle = n.attr("Angle").and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let spec = kind.spec();
        for (i, d) in spec.iter().enumerate() {
            if let Some(s) = n.attr(d.name) {
                let v = match &d.ty {
                    ParamType::Bool => Some(parse_bool(s) as i32 as f64),
                    ParamType::Enum(names) => names
                        .iter()
                        .position(|x| x.eq_ignore_ascii_case(s))
                        .map(|k| k as f64)
                        .or_else(|| s.parse::<f64>().ok()),
                    _ => s.parse::<f64>().ok(),
                };
                if let Some(v) = v {
                    p.values[i] = v;
                }
            }
        }
        if kind == PartKind::Outline {
            p.points.clear();
        }
        if kind == PartKind::Fiber {
            p.nodes.clear();
        }
        if kind == PartKind::InterferenceFilter {
            p.layers.clear();
        }
        let num = |c: &Node, k: &str| c.attr(k).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
        for c in &n.children {
            match c.name.as_str() {
                "Point" => p.points.push(PartPoint { x: num(c, "X"), y: num(c, "Y") }),
                "Node" => p.nodes.push(FiberNode {
                    x: num(c, "X"),
                    y: num(c, "Y"),
                    in_x: num(c, "InX"),
                    in_y: num(c, "InY"),
                    out_x: num(c, "OutX"),
                    out_y: num(c, "OutY"),
                }),
                "Layer" => p.layers.push(FilterLayer {
                    thickness: c.attr("Thickness").and_then(|s| s.parse().ok()).unwrap_or(2.0),
                    index: c.attr("RefractiveIndex").and_then(|s| s.parse().ok()).unwrap_or(1.5),
                }),
                _ => {}
            }
        }
        p.normalize();
        Some(p)
    }

    fn set_raw(&mut self, name: &str, v: f64) {
        if let Some(i) = self.idx(name) {
            self.values[i] = v;
        }
    }
}

pub fn parse_bool(s: &str) -> bool {
    s.eq_ignore_ascii_case("true") || s == "1"
}

/// Shortest round-trip formatting with an invariant decimal point.
pub fn fmt_num(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{}", v)
    }
}
