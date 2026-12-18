//! What the part files share: parameter definitions, the material model and a few shapes.

use super::{PartDef, Polyline};
use crate::model::part::{Part, MAX_ABSORPTION, MAX_COATING, MAX_INDEX, MIN_INDEX};
use crate::model::Simulation;
use crate::paint::WaveContext;

pub const DIM: f64 = 16384.0;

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

pub fn f(name: &'static str, default: f64, min: f64, max: f64) -> ParamDef {
    ParamDef { name, ty: ParamType::Float, default, min, max, category: "Shape" }
}
pub fn i(name: &'static str, default: f64, min: f64, max: f64) -> ParamDef {
    ParamDef { name, ty: ParamType::Int, default, min, max, category: "Shape" }
}
pub fn b(name: &'static str, default: bool) -> ParamDef {
    ParamDef { name, ty: ParamType::Bool, default: default as i32 as f64, min: 0.0, max: 1.0, category: "Shape" }
}
pub fn e(name: &'static str, names: &'static [&'static str], default: usize) -> ParamDef {
    ParamDef { name, ty: ParamType::Enum(names), default: default as f64, min: 0.0, max: (names.len() - 1) as f64, category: "Shape" }
}
pub fn cat(mut d: ParamDef, c: &'static str) -> ParamDef {
    d.category = c;
    d
}

pub fn coating() -> Vec<ParamDef> {
    vec![
        cat(i("Coating", 0.0, 0.0, MAX_COATING), "Coating"),
        cat(e("CoatingProfile", &["Layer", "Graded"], 0), "Coating"),
        cat(b("FrontCoated", true), "Coating"),
        cat(b("BackCoated", true), "Coating"),
        cat(b("SidesCoated", true), "Coating"),
    ]
}

pub fn material() -> Vec<ParamDef> {
    vec![
        cat(b("Mirror", false), "Material"),
        cat(f("RefractiveIndex", 1.5, MIN_INDEX, MAX_INDEX), "Material"),
        cat(i("Absorption", 0.0, 0.0, MAX_ABSORPTION), "Material"),
        cat(i("AbsorptionRamp", 40.0, 1.0, 400.0), "Material"),
    ]
}

/// What a point of a part is made of.
#[derive(Clone, Copy, Debug)]
pub struct Material {
    /// Refractive index; 0 for a mirror.
    pub index: f64,
    pub mirror: bool,
    /// Blue-channel absorption level 0..255.
    pub absorb: f64,
    /// Leave the index underneath as it is (an absorber adds only damping, so there is no step to reflect from).
    pub keep_index: bool,
    /// Kerr coefficient and response time in steps (0 and 0 for a linear material).
    pub kerr: (f64, f64),
    /// Retention surplus per step (field growth): 0 for ordinary material, above 0 for an amplifier.
    pub gain: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub index: f64,
    /// Distance to the nearest index discontinuity (inside the part).
    pub depth: f64,
    /// X component of the outward normal at the nearest boundary.
    pub nx: f64,
    /// Whether the coating applies to this body (the outer boundary).
    pub coat: bool,
    /// Distance from the outer boundary, for absorption ramps.
    pub edge_depth: f64,
    pub absorb: f64,
    pub mirror: bool,
    pub kerr: (f64, f64),
    pub gain: f64,
}

impl Body {
    /// A body without coating or absorption.
    pub fn plain(index: f64, depth: f64, nx: f64) -> Body {
        Body { index, depth, nx, coat: false, edge_depth: depth, absorb: 0.0, mirror: false, kerr: (0.0, 0.0), gain: 0.0 }
    }
}

/// Cached geometry of a part, filled by its `prepare`.
pub struct Geometry {
    pub poly: Vec<(f64, f64)>,
    pub path: Vec<(f64, f64)>,
    pub grid: Option<SegGrid>,
    pub ripples: Vec<(f64, f64)>,
    pub wavelength: f64,
    pub focal: f64,
}

impl Default for Geometry {
    fn default() -> Self {
        Geometry { poly: Vec::new(), path: Vec::new(), grid: None, ripples: Vec::new(), wavelength: 16.0, focal: 0.0 }
    }
}

/// A part ready to be asked what is where.
pub struct Prepared {
    pub part: Part,
    pub geom: Geometry,
    pub extent: f64,
    pub background: f64,
    def: &'static dyn PartDef,
}

impl Prepared {
    pub fn new(part: &Part, background: f64, ctx: &WaveContext) -> Prepared {
        let def = super::def(part.kind);
        let mut geom = Geometry::default();
        def.prepare(part, ctx, &mut geom);
        let extent = def.extent(part, &geom) + 2.0;
        Prepared { part: part.clone(), geom, extent, background, def }
    }

    /// Material at (u, v) in the part frame, if the part is there.
    pub fn eval(&self, u: f64, v: f64) -> Option<Material> {
        let b = self.def.body(self, u, v)?;
        Some(self.finish(b))
    }

    /// Like `eval` plus the distance to the nearest discontinuity, for edge supersampling.
    pub fn eval_depth(&self, u: f64, v: f64) -> (Option<Material>, f64) {
        match self.def.body(self, u, v) {
            Some(b) => (Some(self.finish(b)), b.depth),
            None => (None, self.def.outside_distance(self, u, v)),
        }
    }

    fn finish(&self, b: Body) -> Material {
        let p = &self.part;
        if b.mirror || (p.has("Mirror") && p.flag("Mirror")) {
            return Material { index: 0.0, mirror: true, absorb: 0.0, keep_index: false, kerr: (0.0, 0.0), gain: 0.0 };
        }
        let mut index = b.index;
        if b.coat && p.has("Coating") {
            let t = p.num("Coating");
            if t > 0.0 && b.edge_depth < t {
                let face = if b.nx < -std::f64::consts::FRAC_1_SQRT_2 {
                    p.flag("FrontCoated")
                } else if b.nx > std::f64::consts::FRAC_1_SQRT_2 {
                    p.flag("BackCoated")
                } else {
                    p.flag("SidesCoated")
                };
                if face {
                    let outside = self.background;
                    index = if p.num("CoatingProfile") < 0.5 {
                        ((b.index * outside).sqrt() * 100.0).round() / 100.0
                    } else {
                        let f = (b.edge_depth / t).clamp(0.0, 1.0);
                        outside + (b.index - outside) * (1.0 - (std::f64::consts::PI * f).cos()) / 2.0
                    };
                }
            }
        }
        Material { index, mirror: false, absorb: b.absorb, keep_index: self.def.keeps_index(), kerr: b.kerr, gain: b.gain }
    }

    /// A coated body with the common absorption ramp.
    pub fn solid(&self, index: f64, depth: f64, nx: f64) -> Body {
        let p = &self.part;
        let mut absorb = 0.0;
        if p.has("Absorption") && !self.def.own_absorption() {
            let a = p.num("Absorption");
            if a > 0.0 {
                let t = (depth / p.num("AbsorptionRamp").max(1.0)).clamp(0.0, 1.0);
                absorb = a * t * t;
            }
        }
        Body { index, depth, nx, coat: true, edge_depth: depth, absorb, mirror: false, kerr: (0.0, 0.0), gain: 0.0 }
    }

    /// `RefractiveIndex` of the part, or 1.5.
    pub fn body_index(&self) -> f64 {
        if self.part.has("RefractiveIndex") {
            self.part.num("RefractiveIndex")
        } else {
            1.5
        }
    }
}

/// Wavelength a design frequency level stands for.
pub fn design_wavelength(ctx: &WaveContext, level: f64) -> f64 {
    let w = Simulation::wavelength(level, ctx.wave_speed, ctx.source_frequency_scale);
    if w.is_finite() && w > 0.0 {
        w
    } else {
        16.0
    }
}

/// The segments of a path in a coarse grid, so that a point only looks at the segments within reach of it.
#[derive(Clone)]
pub struct SegGrid {
    min: (f64, f64),
    cell: f64,
    nx: usize,
    ny: usize,
    cells: Vec<Vec<u32>>,
}

impl SegGrid {
    /// `reach` is how far from a point a segment can still matter; the cells are at least that wide.
    pub fn new(path: &[(f64, f64)], reach: f64) -> SegGrid {
        let cell = reach.max(8.0);
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for &(x, y) in path {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        let nx = (((x1 - x0) / cell) as usize + 1).min(4096);
        let ny = (((y1 - y0) / cell) as usize + 1).min(4096);
        let mut g = SegGrid { min: (x0, y0), cell, nx, ny, cells: vec![Vec::new(); nx * ny] };
        for i in 0..path.len().saturating_sub(1) {
            let (a, b) = (path[i], path[i + 1]);
            let (cx0, cy0) = g.cell_of(a.0.min(b.0), a.1.min(b.1));
            let (cx1, cy1) = g.cell_of(a.0.max(b.0), a.1.max(b.1));
            for cy in cy0..=cy1 {
                for cx in cx0..=cx1 {
                    g.cells[cy * nx + cx].push(i as u32);
                }
            }
        }
        g
    }

    fn cell_of(&self, x: f64, y: f64) -> (usize, usize) {
        let cx = ((x - self.min.0) / self.cell).floor().clamp(0.0, (self.nx - 1) as f64) as usize;
        let cy = ((y - self.min.1) / self.cell).floor().clamp(0.0, (self.ny - 1) as f64) as usize;
        (cx, cy)
    }

    /// The indices, in order and once each, of the segments that may lie within one cell width of the point.
    pub fn near(&self, x: f64, y: f64, out: &mut Vec<u32>) {
        out.clear();
        let (fx, fy) = ((x - self.min.0) / self.cell, (y - self.min.1) / self.cell);
        if fx < -1.0 || fy < -1.0 || fx > self.nx as f64 + 1.0 || fy > self.ny as f64 + 1.0 {
            return;
        }
        let (cx, cy) = (fx.floor() as i64, fy.floor() as i64);
        for yy in (cy - 1).max(0)..=(cy + 1).min(self.ny as i64 - 1) {
            for xx in (cx - 1).max(0)..=(cx + 1).min(self.nx as i64 - 1) {
                out.extend_from_slice(&self.cells[yy as usize * self.nx + xx as usize]);
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

pub fn sag(v: f64, r: f64) -> f64 {
    if r.abs() < 1e-9 {
        return 0.0;
    }
    let v = v.abs().min(r.abs());
    r - r.signum() * (r * r - v * v).max(0.0).sqrt()
}

/// (inside, distance to boundary, x component of the outward normal)
pub fn poly_probe(poly: &[(f64, f64)], u: f64, v: f64) -> (bool, f64, f64) {
    let n = poly.len();
    let mut best = f64::INFINITY;
    let mut bcx = 0.0;
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (x1, y1) = poly[j];
        let (x2, y2) = poly[i];
        if (y1 > v) != (y2 > v) && u < (x2 - x1) * (v - y1) / (y2 - y1) + x1 {
            inside = !inside;
        }
        let (dx, dy) = (x2 - x1, y2 - y1);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 { (((u - x1) * dx + (v - y1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let (cx, cy) = (x1 + t * dx, y1 + t * dy);
        let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
        if d < best {
            best = d;
            bcx = if d > 1e-9 {
                (cx - u) / d
            } else {
                let l = l2.sqrt().max(1e-9);
                dy / l
            };
        }
        j = i;
    }
    let nx = if inside { bcx } else { -bcx };
    (inside, best, nx)
}

/// The body of a filled polygon.
pub fn polygon_body(s: &Prepared, u: f64, v: f64) -> Option<Body> {
    if s.geom.poly.len() < 3 {
        return None;
    }
    let (inside, d, nx) = poly_probe(&s.geom.poly, u, v);
    inside.then(|| s.solid(s.body_index(), d, nx))
}

pub fn polygon_extent(poly: &[(f64, f64)]) -> f64 {
    poly.iter().map(|&(x, y)| (x * x + y * y).sqrt()).fold(0.0, f64::max)
}

pub fn closed(points: Vec<(f64, f64)>) -> Polyline {
    Polyline { points, closed: true }
}
pub fn open(points: Vec<(f64, f64)>) -> Polyline {
    Polyline { points, closed: false }
}
/// A rectangle from (x0, y0) to (x1, y1).
pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Polyline {
    closed(vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}
/// A rectangle of the given size about the origin.
pub fn centred_rect(length: f64, width: f64) -> Polyline {
    rect(-length / 2.0, -width / 2.0, length / 2.0, width / 2.0)
}
pub fn ellipse(cx: f64, cy: f64, a: f64, b: f64, n: usize) -> Polyline {
    closed(
        (0..n)
            .map(|k| {
                let t = std::f64::consts::TAU * k as f64 / n as f64;
                (cx + a * t.cos(), cy + b * t.sin())
            })
            .collect(),
    )
}

/// An index rounded and clamped as the parts store it.
pub fn clamp_index(v: f64) -> f64 {
    crate::model::part::normalize_index(v)
}
