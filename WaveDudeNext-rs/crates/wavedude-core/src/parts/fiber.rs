use super::*;
use crate::model::part::{MAX_ABSORPTION, MAX_INDEX, MIN_INDEX};
use crate::model::FiberNode;

/// A waveguide along a Bézier path: a core inside a cladding.
pub struct Fiber;

fn bezier(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), t: f64) -> (f64, f64) {
    let m = 1.0 - t;
    let (a, b, c, d) = (m * m * m, 3.0 * m * m * t, 3.0 * m * t * t, t * t * t);
    (a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0, a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1)
}

/// The centre line of a fibre, in its frame.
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

/// The path segments that can matter at (u, v), in path order: all of them without a grid.
fn near_segments(g: &Geometry, u: f64, v: f64) -> Vec<usize> {
    match &g.grid {
        Some(grid) => {
            thread_local! {
                static SCRATCH: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
            }
            SCRATCH.with(|s| {
                let mut s = s.borrow_mut();
                grid.near(u, v, &mut s);
                s.iter().map(|&i| i as usize).collect()
            })
        }
        None => (0..g.path.len().saturating_sub(1)).collect(),
    }
}

fn outer_radius(p: &Part) -> f64 {
    p.num("CoreDiameter") / 2.0 + p.num("CladdingThickness")
}

/// The path shifted sideways by `d`.
fn offset(path: &[(f64, f64)], d: f64) -> Vec<(f64, f64)> {
    let n = path.len();
    (0..n)
        .map(|i| {
            let a = path[i.saturating_sub(1)];
            let b = path[(i + 1).min(n - 1)];
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l = dx.hypot(dy).max(1e-9);
            (path[i].0 - dy / l * d, path[i].1 + dx / l * d)
        })
        .collect()
}

/// A tube of half width `r` around the path, closed across both ends.
fn tube(path: &[(f64, f64)], r: f64) -> Polyline {
    let mut pts = offset(path, r);
    pts.extend(offset(path, -r).into_iter().rev());
    closed(pts)
}

impl PartDef for Fiber {
    fn element(&self) -> &'static str {
        "Fiber"
    }
    fn params(&self) -> Vec<ParamDef> {
        [
            vec![
                f("CoreIndex", 1.5, MIN_INDEX, MAX_INDEX),
                f("CoreDiameter", 20.0, 1.0, DIM),
                f("CladdingIndex", 1.45, MIN_INDEX, MAX_INDEX),
                f("CladdingThickness", 10.0, 0.0, DIM),
                i("Absorption", 0.0, 0.0, MAX_ABSORPTION),
                i("AbsorptionRamp", 10.0, 1.0, 400.0),
                e("Ends", &["Flat", "Round"], 0),
            ],
            coating(),
        ]
        .concat()
    }
    fn init(&self, p: &mut Part) {
        let node = |x: f64| FiberNode { x, y: 0.0, in_x: -50.0, in_y: 0.0, out_x: 50.0, out_y: 0.0 };
        p.nodes = vec![node(-150.0), node(150.0)];
    }
    fn mirror(&self, p: &mut Part) {
        for n in &mut p.nodes {
            n.y = -n.y;
            n.in_y = -n.in_y;
            n.out_y = -n.out_y;
        }
    }
    fn prepare(&self, p: &Part, _ctx: &WaveContext, g: &mut Geometry) {
        g.path = fiber_path(p);
        if g.path.len() >= 2 {
            g.grid = Some(SegGrid::new(&g.path, outer_radius(p) + 3.0));
        }
    }
    fn extent(&self, p: &Part, g: &Geometry) -> f64 {
        polygon_extent(&g.path) + outer_radius(p) + 2.0
    }
    fn own_absorption(&self) -> bool {
        true
    }
    fn outside_distance(&self, s: &Prepared, u: f64, v: f64) -> f64 {
        if s.geom.grid.is_none() {
            return 0.0;
        }
        let mut best = f64::INFINITY;
        for i in near_segments(&s.geom, u, v) {
            let ((x1, y1), (x2, y2)) = (s.geom.path[i], s.geom.path[i + 1]);
            let (dx, dy) = (x2 - x1, y2 - y1);
            let l2 = dx * dx + dy * dy;
            let t = if l2 < 1e-12 { 0.0 } else { (((u - x1) * dx + (v - y1) * dy) / l2).clamp(0.0, 1.0) };
            best = best.min(((u - x1 - t * dx).powi(2) + (v - y1 - t * dy).powi(2)).sqrt());
        }
        (best - outer_radius(&s.part)).max(0.0)
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let p = &s.part;
        let path = &s.geom.path;
        if path.len() < 2 {
            return None;
        }
        let rc = p.num("CoreDiameter") / 2.0;
        let ct = p.num("CladdingThickness");
        let ro = rc + ct;
        let round = p.num("Ends") > 0.5;
        let last = path.len() - 2;
        let mut best = f64::INFINITY;
        let mut bt = 0.0;
        let mut bi = 0;
        let mut bnx = 0.0;
        for i in near_segments(&s.geom, u, v) {
            let (x1, y1) = path[i];
            let (x2, y2) = path[i + 1];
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
            if !round {
                // flat end: cut by the perpendicular plane; the projection beyond the end is outside
                return None;
            }
        } else if !round {
            // distance to the end planes, for the flat-end faces
            let (x1, y1) = path[0];
            let (x2, y2) = path[1];
            let l = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt().max(1e-9);
            let s0 = ((u - x1) * (x2 - x1) + (v - y1) * (y2 - y1)) / l;
            let (xa, ya) = path[last];
            let (xb, yb) = path[last + 1];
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
        Some(Body { index: idx, depth: boundary.min(end_depth.max(0.0)), nx: face_nx, coat: !in_core || ct <= 0.0, edge_depth, absorb, mirror: false, kerr: (0.0, 0.0), gain: 0.0 })
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        let path = fiber_path(p);
        if path.len() < 2 {
            return Vec::new();
        }
        let mut v = vec![tube(&path, p.num("CoreDiameter") / 2.0)];
        if p.num("CladdingThickness") > 0.0 {
            v.push(tube(&path, outer_radius(p)));
        }
        v
    }
    fn ports(&self, p: &Part) -> Vec<Port> {
        let path = fiber_path(p);
        let n = path.len();
        if n < 2 {
            return Vec::new();
        }
        let port = |name: &str, at: (f64, f64), from: (f64, f64)| Port::new(name, at.0, at.1, (at.1 - from.1).atan2(at.0 - from.0).to_degrees());
        vec![port("a", path[0], path[1]), port("b", path[n - 1], path[n - 2])]
    }
}
