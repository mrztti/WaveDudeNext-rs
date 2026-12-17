//! Geometry of the optical parts: for a point in the part's frame (x' forward, y' sideways,
//! origin at the part's position) a shape tells the material there.

use crate::model::part::{normalize_index, Part, PartKind};
use crate::model::Simulation;
use crate::pcg32::{stable_hash, Pcg32};

/// Wave parameters the painter needs to turn design frequencies into wavelengths.
#[derive(Clone, Copy, Debug)]
pub struct WaveContext {
    pub wave_speed: f64,
    pub source_frequency_scale: f64,
}

impl Default for WaveContext {
    fn default() -> Self {
        WaveContext { wave_speed: 1.0, source_frequency_scale: 2.0 }
    }
}

impl WaveContext {
    pub fn wavelength(&self, level: f64) -> f64 {
        let w = Simulation::wavelength(level, self.wave_speed, self.source_frequency_scale);
        if w.is_finite() && w > 0.0 {
            w
        } else {
            16.0
        }
    }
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
}

#[derive(Clone, Copy, Debug)]
struct Body {
    index: f64,
    /// Distance to the nearest index discontinuity (inside the part).
    depth: f64,
    /// X component of the outward normal at the nearest boundary.
    nx: f64,
    /// Whether the coating applies to this body (the outer boundary).
    coat: bool,
    /// Distance from the outer boundary, for absorption ramps.
    edge_depth: f64,
    absorb: f64,
    mirror: bool,
    kerr: (f64, f64),
}

/// The segments of a fibre's path in a coarse grid, so that a point only looks at the segments within reach of it.
#[derive(Clone)]
struct SegGrid {
    min: (f64, f64),
    cell: f64,
    nx: usize,
    ny: usize,
    cells: Vec<Vec<u32>>,
}

impl SegGrid {
    /// `reach` is how far from a point a segment can still matter; the cells are at least that wide.
    fn new(path: &[(f64, f64)], reach: f64) -> SegGrid {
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
    fn near(&self, x: f64, y: f64, out: &mut Vec<u32>) {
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

pub struct Prepared {
    pub part: Part,
    poly: Vec<(f64, f64)>,
    path: Vec<(f64, f64)>,
    grid: Option<SegGrid>,
    ripples: Vec<(f64, f64)>,
    wavelength: f64,
    focal: f64,
    pub extent: f64,
    pub background: f64,
}

fn sag(v: f64, r: f64) -> f64 {
    if r.abs() < 1e-9 {
        return 0.0;
    }
    let v = v.abs().min(r.abs());
    r - r.signum() * (r * r - v * v).max(0.0).sqrt()
}

/// (inside, distance to boundary, x component of the outward normal)
fn poly_probe(poly: &[(f64, f64)], u: f64, v: f64) -> (bool, f64, f64) {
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

fn regular_polygon(sides: usize, side: f64) -> Vec<(f64, f64)> {
    let r = side / (2.0 * (std::f64::consts::PI / sides as f64).sin());
    (0..sides)
        .map(|k| {
            let a = 2.0 * std::f64::consts::PI * k as f64 / sides as f64;
            (r * a.cos(), r * a.sin())
        })
        .collect()
}

fn triangle(p: &Part) -> Vec<(f64, f64)> {
    let base = p.num("Base");
    let (a, b) = (p.num("AngleA").to_radians(), p.num("AngleB").to_radians());
    let ty = p.num("Type") as i32;
    let (h, d1) = match ty {
        0 => (base * 3f64.sqrt() / 2.0, base / 2.0),
        1 => (base / 2.0 * a.tan(), base / 2.0),
        _ => {
            let h = base / (1.0 / a.tan() + 1.0 / b.tan());
            (h, h / a.tan())
        }
    };
    let pts = [(0.0, -base / 2.0), (0.0, base / 2.0), (h, -base / 2.0 + d1)];
    let cx = (pts[0].0 + pts[1].0 + pts[2].0) / 3.0;
    let cy = (pts[0].1 + pts[1].1 + pts[2].1) / 3.0;
    pts.iter().map(|&(x, y)| (x - cx, y - cy)).collect()
}

fn bezier(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), t: f64) -> (f64, f64) {
    let m = 1.0 - t;
    let (a, b, c, d) = (m * m * m, 3.0 * m * m * t, 3.0 * m * t * t, t * t * t);
    (a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0, a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1)
}

pub fn fiber_path(p: &Part) -> Vec<(f64, f64)> {
    let n = &p.nodes;
    let mut pts = Vec::new();
    if n.len() < 2 {
        return pts;
    }
    for w in n.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let p0 = (a.x, a.y);
        let p1 = (a.x + a.out_x, a.y + a.out_y);
        let p2 = (b.x + b.in_x, b.y + b.in_y);
        let p3 = (b.x, b.y);
        let len = ((p3.0 - p0.0).powi(2) + (p3.1 - p0.1).powi(2)).sqrt() + 1.0;
        let steps = ((len / 2.0) as usize).clamp(8, 400);
        for k in 0..steps {
            pts.push(bezier(p0, p1, p2, p3, k as f64 / steps as f64));
        }
    }
    let l = n.last().unwrap();
    pts.push((l.x, l.y));
    pts
}

impl Prepared {
    pub fn new(part: &Part, background: f64, ctx: &WaveContext) -> Prepared {
        let mut poly = Vec::new();
        let mut path = Vec::new();
        let mut ripples = Vec::new();
        let mut wavelength = 16.0;
        let mut focal = 0.0;
        let k = part.kind;
        match k {
            PartKind::Polygon => poly = regular_polygon(part.num("Sides") as usize, part.num("Side")),
            PartKind::Triangle => poly = triangle(part),
            PartKind::Outline => poly = part.points.iter().map(|p| (p.x, p.y)).collect(),
            PartKind::Fiber => path = fiber_path(part),
            PartKind::Diffuser => {
                let cw = part.num("CenterWavelength");
                let sigma = part.num("Sigma");
                let mut rng = Pcg32::new(part.seed as u32 as u64, (stable_hash(&part.name) ^ 0x44494646) as u64);
                for _ in 0..32 {
                    let l = (cw + (rng.next_f64() * 2.0 - 1.0) * sigma).max(2.0);
                    let ph = rng.next_f64() * 2.0 * std::f64::consts::PI;
                    ripples.push((l, ph));
                }
            }
            PartKind::ZonePlate | PartKind::MetaLens | PartKind::MetaPrism | PartKind::MetaAxicon => {
                wavelength = ctx.wavelength(part.num(if part.has("DesignFrequency") { "DesignFrequency" } else { "Coating" }));
                focal = part.num("FocalLength");
            }
            _ => {}
        }
        let extent = extent_of(part, &poly, &path);
        let grid = (k == PartKind::Fiber && path.len() >= 2).then(|| {
            let ro = part.num("CoreDiameter") / 2.0 + part.num("CladdingThickness");
            SegGrid::new(&path, ro + 3.0)
        });
        Prepared { part: part.clone(), poly, path, grid, ripples, wavelength, focal, extent, background }
    }

    /// Material at (u, v) in the part frame, if the part is there.
    pub fn eval(&self, u: f64, v: f64) -> Option<Material> {
        let b = self.body(u, v)?;
        Some(self.finish(b))
    }

    /// Like `eval` plus the distance to the nearest discontinuity, for edge supersampling.
    pub fn eval_depth(&self, u: f64, v: f64) -> (Option<Material>, f64) {
        match self.body(u, v) {
            Some(b) => (Some(self.finish(b)), b.depth),
            None => (None, self.outside_distance(u, v)),
        }
    }

    /// The path segments that can matter at (u, v), in path order: all of them without a grid.
    fn near_segments(&self, u: f64, v: f64) -> Vec<usize> {
        match &self.grid {
            Some(g) => {
                thread_local! {
                    static SCRATCH: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
                }
                SCRATCH.with(|s| {
                    let mut s = s.borrow_mut();
                    g.near(u, v, &mut s);
                    s.iter().map(|&i| i as usize).collect()
                })
            }
            None => (0..self.path.len().saturating_sub(1)).collect(),
        }
    }

    /// How far outside the part's footprint a point certainly is (0 when it may be at an edge), so that the painter
    /// can skip the supersampling of pixels far from the part.
    fn outside_distance(&self, u: f64, v: f64) -> f64 {
        match self.part.kind {
            PartKind::Fiber if self.grid.is_some() => {
                let ro = self.part.num("CoreDiameter") / 2.0 + self.part.num("CladdingThickness");
                let mut best = f64::INFINITY;
                for i in self.near_segments(u, v) {
                    let ((x1, y1), (x2, y2)) = (self.path[i], self.path[i + 1]);
                    let (dx, dy) = (x2 - x1, y2 - y1);
                    let l2 = dx * dx + dy * dy;
                    let t = if l2 < 1e-12 { 0.0 } else { (((u - x1) * dx + (v - y1) * dy) / l2).clamp(0.0, 1.0) };
                    best = best.min(((u - x1 - t * dx).powi(2) + (v - y1 - t * dy).powi(2)).sqrt());
                }
                (best - ro).max(0.0)
            }
            _ => 0.0,
        }
    }

    fn finish(&self, b: Body) -> Material {
        let p = &self.part;
        if b.mirror || (p.has("Mirror") && p.flag("Mirror") && !matches!(p.kind, PartKind::InterferenceFilter)) {
            return Material { index: 0.0, mirror: true, absorb: 0.0, keep_index: false, kerr: (0.0, 0.0) };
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
        Material { index, mirror: false, absorb: b.absorb, keep_index: p.kind == PartKind::Absorber, kerr: b.kerr }
    }

    fn solid(&self, index: f64, depth: f64, nx: f64) -> Body {
        let p = &self.part;
        let mut absorb = 0.0;
        if p.has("Absorption") && p.kind != PartKind::Fiber {
            let a = p.num("Absorption");
            if a > 0.0 {
                let t = (depth / p.num("AbsorptionRamp").max(1.0)).clamp(0.0, 1.0);
                absorb = a * t * t;
            }
        }
        Body { index, depth, nx, coat: true, edge_depth: depth, absorb, mirror: false, kerr: (0.0, 0.0) }
    }

    fn plain(&self, index: f64, depth: f64, nx: f64) -> Body {
        Body { index, depth, nx, coat: false, edge_depth: depth, absorb: 0.0, mirror: false, kerr: (0.0, 0.0) }
    }

    fn body(&self, u: f64, v: f64) -> Option<Body> {
        let p = &self.part;
        let n = |name: &str| p.num(name);
        let body_index = if p.has("RefractiveIndex") { n("RefractiveIndex") } else { 1.5 };
        match p.kind {
            PartKind::Rectangle => {
                let (hl, hw) = (n("Length") / 2.0, n("Width") / 2.0);
                let (dl, dw) = (hl - u.abs(), hw - v.abs());
                if dl < 0.0 || dw < 0.0 {
                    return None;
                }
                let nx = if dl < dw { u.signum() } else { 0.0 };
                Some(self.solid(body_index, dl.min(dw), nx))
            }
            PartKind::Ellipse => {
                let (a, b) = (n("Length") / 2.0, n("Width") / 2.0);
                let r2 = (u / a).powi(2) + (v / b).powi(2);
                if r2 > 1.0 {
                    return None;
                }
                let r = r2.sqrt();
                let gx = u / (a * a);
                let gy = v / (b * b);
                let g = (gx * gx + gy * gy).sqrt();
                let (depth, nx) = if g < 1e-12 { (a.min(b), 0.0) } else { ((1.0 - r) * r / g, gx / g) };
                Some(self.solid(body_index, depth.max(0.0), nx))
            }
            PartKind::Polygon | PartKind::Triangle | PartKind::Outline => {
                if self.poly.len() < 3 {
                    return None;
                }
                let (inside, d, nx) = poly_probe(&self.poly, u, v);
                inside.then(|| self.solid(body_index, d, nx))
            }
            PartKind::Lens | PartKind::FresnelLens => self.lens(u, v, body_index),
            PartKind::Fiber => self.fiber(u, v),
            PartKind::BraggReflector => {
                let (t1, t2) = (n("Thickness1"), n("Thickness2"));
                let pairs = n("Pairs") as usize;
                let total = pairs as f64 * (t1 + t2);
                let hw = n("Width") / 2.0;
                let x = u + total / 2.0;
                if x < 0.0 || x >= total || v.abs() > hw {
                    return None;
                }
                let m = x % (t1 + t2);
                let (idx, edge) = if m < t1 { (n("Index1"), m.min(t1 - m)) } else { (n("Index2"), (m - t1).min(t1 + t2 - m)) };
                let d = edge.min(hw - v.abs()).min(x).min(total - x);
                let nx = if x < 0.5 { -1.0 } else if total - x < 0.5 { 1.0 } else { 0.0 };
                Some(self.plain(idx, d, nx))
            }
            PartKind::GrinLens => {
                let (hl, hd) = (n("Length") / 2.0, n("Diameter") / 2.0);
                let (dl, dw) = (hl - u.abs(), hd - v.abs());
                if dl < 0.0 || dw < 0.0 {
                    return None;
                }
                let f = (v / hd).powi(2);
                let idx = n("CentreIndex") + (n("EdgeIndex") - n("CentreIndex")) * f;
                let nx = if dl < dw { u.signum() } else { 0.0 };
                let mut b = self.plain(idx, dl.min(dw).max(0.0), nx);
                b.coat = true;
                Some(b)
            }
            PartKind::XorGate | PartKind::AndGate | PartKind::OrGate => {
                // Simplified body: a core slab in cladding (the C# program draws the designed
                // waveguide network; see the port notes).
                let (hl, hw) = (80.0, 20.0);
                let c = n("Coating");
                let (dl, dw) = (hl - u.abs(), hw - v.abs());
                if dl < 0.0 || dw < 0.0 {
                    return None;
                }
                let d = dl.min(dw);
                let idx = if d < c { n("CladdingIndex") } else { n("CoreIndex") };
                Some(self.plain(idx, (d - c).abs().min(d), if dl < dw { u.signum() } else { 0.0 }))
            }
            PartKind::ZonePlate => self.zone_plate(u, v),
            PartKind::Diffuser => {
                let (l, w) = (n("Length"), n("Width"));
                let hw = w / 2.0;
                if v.abs() > hw {
                    return None;
                }
                let amp = n("Amplitude");
                let k = self.ripples.len() as f64;
                let mut h = 0.0;
                for &(lam, ph) in &self.ripples {
                    h += (2.0 * std::f64::consts::PI * v / lam + ph).cos();
                }
                h *= amp * (2.0 / k).sqrt();
                let xf = -l / 2.0 + h;
                let xb = l / 2.0;
                if u < xf || u > xb {
                    return None;
                }
                let d = (u - xf).min(xb - u).min(hw - v.abs());
                let nx = if u - xf < xb - u { -1.0 } else { 1.0 };
                Some(self.solid(body_index, d, nx))
            }
            PartKind::InterferenceFilter => {
                let (l, w) = (n("Length"), n("Width"));
                let hw = w / 2.0;
                if v.abs() > hw {
                    return None;
                }
                let stack: f64 = p.layers.iter().map(|l| l.thickness).sum();
                // plate
                if u >= -l / 2.0 && u <= l / 2.0 {
                    let d = (u + l / 2.0).min(l / 2.0 - u).min(hw - v.abs());
                    let nx = if l / 2.0 - u < 0.5 { 1.0 } else { 0.0 };
                    return Some(self.solid(body_index, d, nx));
                }
                // layers in front, first one outermost
                let x = -l / 2.0 - u;
                if x > 0.0 && x <= stack {
                    let mut from_plate = 0.0;
                    for layer in p.layers.iter().rev() {
                        if x <= from_plate + layer.thickness {
                            let d = (x - from_plate).min(from_plate + layer.thickness - x).min(hw - v.abs());
                            return Some(self.plain(layer.index, d, 0.0));
                        }
                        from_plate += layer.thickness;
                    }
                }
                None
            }
            PartKind::SimpleGrating => {
                let (cols, rows) = (n("Columns") as i32, n("Rows") as i32);
                let (sx, sy) = (n("ColumnSpacing"), n("RowSpacing"));
                let r = n("Diameter") / 2.0;
                let ox = u + (cols - 1) as f64 * sx / 2.0;
                let oy = v + (rows - 1) as f64 * sy / 2.0;
                let ci = (ox / sx).round().clamp(0.0, (cols - 1) as f64);
                let ri = (oy / sy).round().clamp(0.0, (rows - 1) as f64);
                let (dx, dy) = (ox - ci * sx, oy - ri * sy);
                let d = (dx * dx + dy * dy).sqrt();
                if d > r {
                    return None;
                }
                let nx = if d > 1e-9 { dx / d } else { 0.0 };
                Some(Body { index: body_index, depth: r - d, nx, coat: false, edge_depth: r - d, absorb: 0.0, mirror: false, kerr: (0.0, 0.0) })
            }
            PartKind::FacettedGrating => {
                let (l, w) = (n("Length"), n("Width"));
                let hw = w / 2.0;
                if v.abs() > hw {
                    return None;
                }
                let pitch = n("Pitch");
                let a = n("Amplitude");
                let frac = (v / pitch).rem_euclid(1.0);
                let h = match n("Pattern") as i32 {
                    0 => a * frac,
                    1 => if frac < 0.5 { a } else { 0.0 },
                    _ => a / 2.0 * (1.0 + (2.0 * std::f64::consts::PI * frac).sin()),
                };
                let xf = -l / 2.0 + h;
                let xb = l / 2.0;
                if u < xf || u > xb {
                    return None;
                }
                let d = (u - xf).min(xb - u).min(hw - v.abs());
                let nx = if u - xf < xb - u { -1.0 } else { 1.0 };
                Some(self.solid(body_index, d, nx))
            }
            PartKind::MetaLens | PartKind::MetaPrism | PartKind::MetaAxicon => self.meta(u, v, body_index),
            PartKind::Absorber => self.absorber(u, v),
            PartKind::KerrRing => self.kerr_ring(u, v),
        }
    }

    /// Damping that grows from nothing at the entrance (-x') to full strength at the far end, fading in at the sides.
    fn absorber(&self, u: f64, v: f64) -> Option<Body> {
        let p = &self.part;
        let (l, w) = (p.num("Length"), p.num("Width"));
        let (dl, dw) = (l / 2.0 - u.abs(), w / 2.0 - v.abs());
        if dl < 0.0 || dw < 0.0 {
            return None;
        }
        let along = ((u + l / 2.0) / l).clamp(0.0, 1.0);
        let side = (dw / 6.0).clamp(0.0, 1.0);
        let mut b = self.plain(1.0, dl.min(dw), 0.0);
        b.absorb = p.num("Strength") * along.powf(p.num("Ramp")) * side;
        Some(b)
    }

    /// A ring waveguide between one or two straight bus waveguides running along x'.
    fn kerr_ring(&self, u: f64, v: f64) -> Option<Body> {
        let p = &self.part;
        let (radius, core, clad) = (p.num("Radius"), p.num("CoreWidth"), p.num("CladdingThickness"));
        let (half, outer) = (core / 2.0, core / 2.0 + clad);
        let half_bus = p.num("BusLength") / 2.0;
        let offset = radius + core + p.num("Gap");
        // distance to the centre line of the ring, and of the nearest bus (buses end flat)
        let ring = (u.hypot(v) - radius).abs();
        let mut bus = f64::INFINITY;
        if u.abs() <= half_bus {
            bus = (v - offset).abs();
            if p.flag("DropBus") {
                bus = bus.min((v + offset).abs());
            }
        }
        let d = ring.min(bus);
        if d > outer {
            return None;
        }
        let in_core = d <= half;
        let mut edge = (d - half).abs().min(outer - d);
        if bus < ring {
            edge = edge.min(half_bus - u.abs());
        }
        let index = p.num(if in_core { "CoreIndex" } else { "CladdingIndex" });
        let mut b = self.plain(index, edge.max(0.0), 0.0);
        let ring_core = in_core && ring <= half;
        if ring_core {
            b.absorb = p.num("Loss");
        }
        if ring_core || (in_core && p.flag("NonlinearBus")) {
            b.kerr = (p.num("Nonlinearity"), p.num("ResponseTime"));
        }
        Some(b)
    }

    fn lens(&self, u: f64, v: f64, body_index: f64) -> Option<Body> {
        let p = &self.part;
        let (d, r1, r2, t) = (p.num("Diameter"), p.num("R1"), p.num("R2"), p.num("Thickness"));
        let hd = d / 2.0;
        if v.abs() > hd {
            return None;
        }
        let zones = if p.kind == PartKind::FresnelLens { p.num("Zones") as usize } else { 1 };
        let zoned = |r: f64| -> f64 {
            if zones <= 1 {
                return sag(v, r);
            }
            let av = v.abs();
            let (lo, _hi) = if p.num("Division") < 0.5 {
                let w = hd / zones as f64;
                let k = (av / w).floor().min(zones as f64 - 1.0);
                (k * w, (k + 1.0) * w)
            } else {
                // equal depth: zone boundaries where the sag passes multiples of max/zones
                let max = sag(hd, r).abs().max(1e-9);
                let step = max / zones as f64;
                let k = (sag(av, r).abs() / step).floor().min(zones as f64 - 1.0);
                // radius where |sag| = k*step
                let target = k * step;
                let rr = r.abs();
                let vlo = if rr < 1e-9 { 0.0 } else { (rr * rr - (rr - target).powi(2)).max(0.0).sqrt() };
                (vlo, hd)
            };
            sag(v, r) - sag(lo, r)
        };
        let xf = -t / 2.0 + zoned(r1);
        let xb = t / 2.0 + zoned(r2);
        if u < xf || u > xb {
            return None;
        }
        let (df, db, ds) = (u - xf, xb - u, hd - v.abs());
        let depth = df.min(db).min(ds);
        let nx = if ds < df && ds < db {
            0.0
        } else if df < db {
            -1.0
        } else {
            1.0
        };
        Some(self.solid(body_index, depth, nx))
    }

    fn fiber(&self, u: f64, v: f64) -> Option<Body> {
        let p = &self.part;
        if self.path.len() < 2 {
            return None;
        }
        let rc = p.num("CoreDiameter") / 2.0;
        let ct = p.num("CladdingThickness");
        let ro = rc + ct;
        let round = p.num("Ends") > 0.5;
        let last = self.path.len() - 2;
        let mut best = f64::INFINITY;
        let mut bt = 0.0;
        let mut bi = 0;
        let mut bnx = 0.0;
        for i in self.near_segments(u, v) {
            let (x1, y1) = self.path[i];
            let (x2, y2) = self.path[i + 1];
            let (dx, dy) = (x2 - x1, y2 - y1);
            let l2 = dx * dx + dy * dy;
            if l2 < 1e-12 {
                continue;
            }
            let t = ((u - x1) * dx + (v - y1) * dy) / l2;
            let tc = t.clamp(0.0, 1.0);
            let (cx, cy) = (x1 + tc * dx, y1 + tc * dy);
            let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
            if d < best {
                best = d;
                bt = t;
                bi = i;
                bnx = if d > 1e-9 { (u - cx) / d } else { 0.0 };
            }
        }
        if best > ro {
            return None;
        }
        let at_start = bi == 0 && bt < 0.0;
        let at_end = bi == last && bt > 1.0;
        let mut face_nx = bnx;
        let mut end_depth = f64::INFINITY;
        if at_start || at_end {
            if round {
                // rounded end: the distance to the endpoint already is `best`
            } else {
                // flat end: cut by the perpendicular plane; the projection beyond the end is outside
                return None;
            }
        } else if !round {
            // distance to the end planes, for the flat-end faces
            let (x1, y1) = self.path[0];
            let (x2, y2) = self.path[1];
            let l = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt().max(1e-9);
            let s0 = ((u - x1) * (x2 - x1) + (v - y1) * (y2 - y1)) / l;
            let (xa, ya) = self.path[last];
            let (xb, yb) = self.path[last + 1];
            let l2 = ((xb - xa).powi(2) + (yb - ya).powi(2)).sqrt().max(1e-9);
            let s1 = -((u - xb) * (xb - xa) + (v - yb) * (yb - ya)) / l2;
            if s0 < s1 {
                end_depth = s0;
                if s0 < 1.0 {
                    face_nx = -1.0;
                }
            } else {
                end_depth = s1;
                if s1 < 1.0 {
                    face_nx = 1.0;
                }
            }
        }
        let edge_depth = (ro - best).min(end_depth.max(0.0));
        let in_core = best <= rc;
        let idx = if in_core { p.num("CoreIndex") } else { p.num("CladdingIndex") };
        let boundary = if in_core { (rc - best).min(ro - best) } else { (best - rc).min(ro - best) };
        let mut absorb = 0.0;
        let a = p.num("Absorption");
        if a > 0.0 && !in_core {
            let ramp = p.num("AbsorptionRamp").max(1.0);
            let t = ((best - (ro - ramp)) / ramp).clamp(0.0, 1.0);
            absorb = a * t * t;
        }
        Some(Body { index: idx, depth: boundary.min(end_depth.max(0.0)), nx: face_nx, coat: !in_core || ct <= 0.0, edge_depth, absorb, mirror: false, kerr: (0.0, 0.0) })
    }

    fn zone_plate(&self, u: f64, v: f64) -> Option<Body> {
        let p = &self.part;
        let t = p.num("Thickness");
        if u.abs() > t / 2.0 {
            return None;
        }
        let hd = p.num("Diameter") / 2.0;
        let inverse = p.flag("Inverse");
        let av = v.abs();
        let lam = self.wavelength;
        let f = self.focal.max(1.0);
        let mount = p.flag("Mount");
        let mw = p.num("MountWidth") / 2.0;
        let opaque_at = |r: f64| -> (bool, f64) {
            // zone k spans radii r_k..r_{k+1}, r_k = sqrt(k*lam*f + (k*lam/2)^2)
            let k = ((-f * lam + (f * f * lam * lam + lam * lam * r * r).max(0.0).sqrt()) / (lam * lam / 2.0)).floor().max(0.0);
            let rk = |k: f64| (k * lam * f + (k * lam / 2.0).powi(2)).sqrt();
            let (a, b) = (rk(k), rk(k + 1.0));
            let odd = (k as i64) % 2 == 1;
            (odd != inverse, (r - a).min(b - r))
        };
        if av <= hd {
            let (opaque, edge) = opaque_at(av);
            if opaque {
                let mut b = self.plain(0.0, edge.min(t / 2.0 - u.abs()), 0.0);
                b.mirror = true;
                return Some(b);
            }
            return None;
        }
        if mount && av <= hd + mw {
            let mut b = self.plain(0.0, (av - hd).min(hd + mw - av), 0.0);
            b.mirror = true;
            return Some(b);
        }
        None
    }

    fn meta(&self, u: f64, v: f64, body_index: f64) -> Option<Body> {
        let p = &self.part;
        let (l, w, h) = (p.num("Length"), p.num("Width"), p.num("Height"));
        let hw = w / 2.0;
        if v.abs() > hw {
            return None;
        }
        // plate
        if u >= -l / 2.0 && u <= l / 2.0 {
            let d = (u + l / 2.0).min(l / 2.0 - u).min(hw - v.abs());
            return Some(self.solid(body_index, d, if l / 2.0 - u < 0.5 { 1.0 } else { 0.0 }));
        }
        // ridges in front of the plate
        let x = -l / 2.0 - u;
        if x <= 0.0 || x > h {
            return None;
        }
        let pitch = p.num("Pitch");
        let cell = (v / pitch).floor();
        let vc = (cell + 0.5) * pitch;
        let lam = self.wavelength;
        let tau = 2.0 * std::f64::consts::PI;
        let phase = match p.kind {
            PartKind::MetaLens => {
                let f = self.focal.max(1.0);
                let s = if p.flag("Diverging") { 1.0 } else { -1.0 };
                s * tau / lam * ((vc * vc + f * f).sqrt() - f)
            }
            PartKind::MetaPrism => tau / lam * vc * p.num("Deflection").to_radians().sin(),
            _ => tau / lam * vc.abs() * p.num("ConeAngle").to_radians().sin(),
        };
        let frac = (phase / tau).rem_euclid(1.0);
        let fill = 0.1 + 0.8 * frac;
        let dv = (v - vc).abs();
        if dv > fill * pitch / 2.0 {
            return None;
        }
        Some(self.plain(p.num("PatternIndex"), (fill * pitch / 2.0 - dv).min(h - x), 0.0))
    }
}

fn extent_of(p: &Part, poly: &[(f64, f64)], path: &[(f64, f64)]) -> f64 {
    let n = |s: &str| p.num(s);
    let r = match p.kind {
        PartKind::Rectangle | PartKind::Ellipse => (n("Length").powi(2) + n("Width").powi(2)).sqrt() / 2.0,
        PartKind::Polygon | PartKind::Triangle | PartKind::Outline => poly.iter().map(|&(x, y)| (x * x + y * y).sqrt()).fold(0.0, f64::max),
        PartKind::Lens | PartKind::FresnelLens => (n("Diameter").powi(2) + (n("Thickness") + 2.0 * sag(n("Diameter") / 2.0, n("R1")).abs().max(sag(n("Diameter") / 2.0, n("R2")).abs())).powi(2)).sqrt() / 2.0 + 2.0,
        PartKind::Fiber => path.iter().map(|&(x, y)| (x * x + y * y).sqrt()).fold(0.0, f64::max) + n("CoreDiameter") / 2.0 + n("CladdingThickness") + 2.0,
        PartKind::BraggReflector => {
            let total = n("Pairs") * (n("Thickness1") + n("Thickness2"));
            (total * total + n("Width") * n("Width")).sqrt() / 2.0
        }
        PartKind::GrinLens => (n("Length").powi(2) + n("Diameter").powi(2)).sqrt() / 2.0,
        PartKind::XorGate | PartKind::AndGate | PartKind::OrGate => 90.0,
        PartKind::ZonePlate => {
            let t = n("Thickness");
            let w = n("Diameter") / 2.0 + if p.flag("Mount") { n("MountWidth") / 2.0 } else { 0.0 };
            (t * t / 4.0 + w * w).sqrt()
        }
        PartKind::Diffuser | PartKind::FacettedGrating => ((n("Length") + n("Amplitude") + 4.0).powi(2) + n("Width").powi(2)).sqrt() / 2.0,
        PartKind::InterferenceFilter => {
            let s: f64 = p.layers.iter().map(|l| l.thickness).sum();
            ((n("Length") + 2.0 * s).powi(2) + n("Width").powi(2)).sqrt() / 2.0 + 2.0
        }
        PartKind::SimpleGrating => {
            let (w, h) = ((n("Columns") - 1.0) * n("ColumnSpacing"), (n("Rows") - 1.0) * n("RowSpacing"));
            ((w * w + h * h).sqrt() + n("Diameter")) / 2.0 + 1.0
        }
        PartKind::MetaLens | PartKind::MetaPrism | PartKind::MetaAxicon => ((n("Length") + 2.0 * n("Height")).powi(2) + n("Width").powi(2)).sqrt() / 2.0 + 2.0,
        PartKind::Absorber => n("Length").hypot(n("Width")) / 2.0 + 1.0,
        PartKind::KerrRing => {
            let offset = n("Radius") + n("CoreWidth") + n("Gap");
            let y = offset + n("CoreWidth") / 2.0 + n("CladdingThickness");
            let x = (n("BusLength") / 2.0).max(n("Radius") + n("CoreWidth") / 2.0 + n("CladdingThickness"));
            x.hypot(y) + 1.0
        }
    };
    r + 2.0
}

pub fn clamp_index(v: f64) -> f64 {
    normalize_index(v)
}
