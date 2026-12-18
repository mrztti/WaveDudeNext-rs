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
    Amplifier,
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
pub const EXTRA_KINDS: [PartKind; 3] = [PartKind::Absorber, PartKind::KerrRing, PartKind::Amplifier];

impl PartKind {
    /// Everything the program knows about this kind.
    pub fn def(self) -> &'static dyn crate::parts::PartDef {
        crate::parts::def(self)
    }
    /// XML element name (also the C# class name without "Part").
    pub fn element(self) -> &'static str {
        self.def().element()
    }
    /// Stem of a new part's name ("Rectangle" gives "Rectangle 1").
    pub fn stem(self) -> &'static str {
        self.def().stem()
    }
    pub fn from_element(s: &str) -> Option<PartKind> {
        ALL_KINDS.iter().chain(&EXTRA_KINDS).copied().find(|k| k.element() == s)
    }
    pub fn is_gate(self) -> bool {
        matches!(self, PartKind::XorGate | PartKind::AndGate | PartKind::OrGate)
    }
    pub fn spec(self) -> &'static [ParamDef] {
        static S: OnceLock<Vec<Vec<ParamDef>>> = OnceLock::new();
        &S.get_or_init(|| ALL_KINDS.iter().chain(&EXTRA_KINDS).map(|k| k.def().params()).collect())[self as usize]
    }
}

pub use crate::parts::{ParamDef, ParamType};

pub const MAX_COATING: f64 = 50.0;
pub const MAX_ABSORPTION: f64 = 255.0;
pub const MIN_INDEX: f64 = 1.0;
pub const MAX_INDEX: f64 = 2.55;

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
        kind.def().init(&mut p);
        p
    }

    fn idx(&self, name: &str) -> Option<usize> {
        self.kind.spec().iter().position(|d| d.name == name)
    }

    /// Turns the part a quarter turn clockwise on the screen about its own position.
    pub fn rotate_90(&mut self) {
        self.angle = normalize_angle(self.angle + 90.0);
    }

    /// Puts a new node on the curve between node `k` and the next, splitting the Bézier segment where it is half way, so
    /// that the fibre keeps exactly its shape. False when there is no such segment.
    pub fn insert_node_after(&mut self, k: usize) -> bool {
        let (Some(a), Some(b)) = (self.nodes.get(k).cloned(), self.nodes.get(k + 1).cloned()) else { return false };
        let p0 = (a.x, a.y);
        let p1 = (a.x + a.out_x, a.y + a.out_y);
        let p2 = (b.x + b.in_x, b.y + b.in_y);
        let p3 = (b.x, b.y);
        let mix = |w: [f64; 4]| ((w[0] * p0.0 + w[1] * p1.0 + w[2] * p2.0 + w[3] * p3.0), (w[0] * p0.1 + w[1] * p1.1 + w[2] * p2.1 + w[3] * p3.1));
        // de Casteljau at t = 1/2
        let mid = mix([0.125, 0.375, 0.375, 0.125]);
        let left = mix([0.25, 0.5, 0.25, 0.0]);
        let right = mix([0.0, 0.25, 0.5, 0.25]);
        self.nodes[k].out_x = (p1.0 - p0.0) / 2.0;
        self.nodes[k].out_y = (p1.1 - p0.1) / 2.0;
        self.nodes[k + 1].in_x = (p2.0 - p3.0) / 2.0;
        self.nodes[k + 1].in_y = (p2.1 - p3.1) / 2.0;
        self.nodes.insert(k + 1, FiberNode { x: mid.0, y: mid.1, in_x: left.0 - mid.0, in_y: left.1 - mid.1, out_x: right.0 - mid.0, out_y: right.1 - mid.1 });
        true
    }

    /// Removes node `k`, never leaving fewer than two. False when nothing was removed.
    pub fn remove_node(&mut self, k: usize) -> bool {
        if self.nodes.len() <= 2 || k >= self.nodes.len() {
            return false;
        }
        self.nodes.remove(k);
        true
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
        self.kind.def().mirror(self);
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
            // a block being built may hold its parts left of its origin for a moment; only values are clamped here
            let at = (self.x, self.y);
            self.normalize();
            (self.x, self.y) = at;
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
        p.points.clear();
        p.nodes.clear();
        p.layers.clear();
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
